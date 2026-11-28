use crate::{
    config::Config,
    net::{
        dispatcher::{self, ClientHandle, ClientRegistry},
        protocol::{parse_command, Command, MAX_LINE_BYTES},
    },
};
use bevy::log::warn;
use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};
use std::{
    io::{self, BufRead, BufReader, BufWriter, ErrorKind, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const MAX_CLIENT_ERRORS: usize = 3;
const CLIENT_COMMAND_CAPACITY: usize = 128;
const CLIENT_EVENT_CAPACITY: usize = 256;
const NETWORK_EVENT_CAPACITY: usize = 1024;
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// TCP server resources shared with the simulation.
pub struct Network {
    pub commands: Receiver<Command>,
    pub events: Sender<Arc<str>>,
    clients: ClientRegistry,
    local_addr: SocketAddr,
    running: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl Network {
    pub fn client_count(&self) -> usize {
        dispatcher::lock_registry(&self.clients).len()
    }

    /// The actual address selected by the OS, useful when the configured port is zero.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(thread) = self.accept_thread.take() {
            if thread.join().is_err() {
                warn!("network accept thread panicked");
            }
        }
        for client in dispatcher::lock_registry(&self.clients).iter() {
            client.disconnect();
        }
    }
}

/// Resolves an address and refuses non-loopback interfaces unless explicitly allowed.
pub fn resolve_listen_addr(address: &str, allow_remote: bool) -> Result<SocketAddr, String> {
    let resolved: Vec<_> = address
        .to_socket_addrs()
        .map_err(|error| format!("invalid listen_addr {address:?}: {error}"))?
        .collect();
    if resolved.is_empty() {
        return Err(format!("listen_addr {address:?} resolved to no addresses"));
    }

    if allow_remote {
        return Ok(resolved[0]);
    }

    resolved
        .into_iter()
        .find(|addr| addr.ip().to_canonical().is_loopback())
        .ok_or_else(|| {
            format!("listen_addr {address:?} is not loopback; set allow_remote=true to permit it")
        })
}

/// Binds a listener after applying the configured remote-interface policy.
pub fn bind(address: &str, allow_remote: bool) -> io::Result<TcpListener> {
    let address = resolve_listen_addr(address, allow_remote)
        .map_err(|reason| io::Error::new(ErrorKind::InvalidInput, reason))?;
    TcpListener::bind(address)
}

/// Reads one bounded JSON-line command. Blank lines are ignored and oversized lines rejected.
pub fn read_command(reader: &mut impl BufRead) -> io::Result<Option<Command>> {
    loop {
        let mut line = Vec::new();
        let bytes_read = (&mut *reader)
            .take((MAX_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if bytes_read == 0 {
            return Ok(None);
        }
        if line.len() > MAX_LINE_BYTES {
            return Err(io::Error::new(
                ErrorKind::FileTooLarge,
                format!("command line exceeds {MAX_LINE_BYTES} bytes"),
            ));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        return parse_command(&line)
            .map(Some)
            .map_err(|error| io::Error::new(ErrorKind::InvalidData, error));
    }
}

/// Starts the accept loop and event dispatcher for the configured TCP endpoint.
pub fn start_network(config: &Config) -> io::Result<Network> {
    config
        .validate()
        .map_err(|error| io::Error::new(ErrorKind::InvalidInput, error))?;
    let listener = bind(&config.listen_addr, config.allow_remote)?;
    listener.set_nonblocking(true)?;
    let local_addr = listener.local_addr()?;
    let (command_sender, commands) = bounded(CLIENT_COMMAND_CAPACITY);
    let (events, event_receiver) = bounded(NETWORK_EVENT_CAPACITY);
    let clients: ClientRegistry = Arc::new(Mutex::new(Vec::new()));
    let _dispatcher = dispatcher::start_dispatcher(event_receiver, Arc::clone(&clients))?;
    let running = Arc::new(AtomicBool::new(true));
    let client_ids = Arc::new(AtomicU64::new(1));
    let max_clients = config.max_clients;
    let idle_timeout = Duration::from_secs(config.client_idle_timeout_secs);
    let accept_running = Arc::clone(&running);
    let accept_clients = Arc::clone(&clients);

    let accept_thread = thread::Builder::new()
        .name("cell-accept".into())
        .spawn(move || {
            accept_loop(
                listener,
                command_sender,
                accept_clients,
                accept_running,
                client_ids,
                max_clients,
                idle_timeout,
            );
        })?;

    Ok(Network {
        commands,
        events,
        clients,
        local_addr,
        running,
        accept_thread: Some(accept_thread),
    })
}

fn accept_loop(
    listener: TcpListener,
    commands: Sender<Command>,
    clients: ClientRegistry,
    running: Arc<AtomicBool>,
    client_ids: Arc<AtomicU64>,
    max_clients: usize,
    idle_timeout: Duration,
) {
    while running.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                if dispatcher::lock_registry(&clients).len() >= max_clients {
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    continue;
                }
                let id = client_ids.fetch_add(1, Ordering::Relaxed);
                if let Err(error) = start_client(
                    stream,
                    id,
                    commands.clone(),
                    Arc::clone(&clients),
                    idle_timeout,
                ) {
                    warn!("cannot initialize client {id}: {error}");
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL_INTERVAL);
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                warn!("network accept failed: {error}");
                thread::sleep(ACCEPT_POLL_INTERVAL);
            }
        }
    }
}

fn start_client(
    stream: TcpStream,
    id: u64,
    commands: Sender<Command>,
    clients: ClientRegistry,
    idle_timeout: Duration,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(idle_timeout))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;

    let reader_stream = stream.try_clone()?;
    let writer_stream = stream.try_clone()?;
    let registry_stream = stream.try_clone()?;
    let (event_sender, event_receiver) = bounded(CLIENT_EVENT_CAPACITY);
    let errors = Arc::new(AtomicUsize::new(0));
    let client = ClientHandle {
        id,
        sender: event_sender,
        stream: registry_stream,
    };
    dispatcher::lock_registry(&clients).push(client);

    let writer_errors = Arc::clone(&errors);
    let writer_clients = Arc::clone(&clients);
    let writer_thread = thread::Builder::new()
        .name(format!("cell-writer-{id}"))
        .spawn(move || {
            client_writer(
                writer_stream,
                event_receiver,
                writer_errors,
                writer_clients,
                id,
            );
        });
    if let Err(error) = writer_thread {
        dispatcher::remove_client(&clients, id);
        return Err(error);
    }

    let reader_clients = Arc::clone(&clients);
    let reader_errors = Arc::clone(&errors);
    if let Err(error) = thread::Builder::new()
        .name(format!("cell-reader-{id}"))
        .spawn(move || {
            client_reader(reader_stream, commands, reader_errors, reader_clients, id);
        })
    {
        dispatcher::remove_client(&clients, id);
        return Err(error);
    }
    Ok(())
}

fn increment_error(errors: &AtomicUsize) -> bool {
    errors.fetch_add(1, Ordering::Relaxed) + 1 >= MAX_CLIENT_ERRORS
}

fn client_reader(
    stream: TcpStream,
    commands: Sender<Command>,
    errors: Arc<AtomicUsize>,
    clients: ClientRegistry,
    id: u64,
) {
    let mut reader = BufReader::new(stream);
    loop {
        match read_command(&mut reader) {
            Ok(Some(command)) => match commands.try_send(command) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    warn!("command queue is full for client {id}");
                    if increment_error(&errors) {
                        break;
                    }
                }
                Err(TrySendError::Disconnected(_)) => break,
            },
            Ok(None) => break,
            Err(error) if error.kind() == ErrorKind::FileTooLarge => {
                warn!("closing client {id}: {error}");
                break;
            }
            Err(error) if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                break;
            }
            Err(error) => {
                warn!("invalid input from client {id}: {error}");
                if increment_error(&errors) {
                    break;
                }
            }
        }
    }
    dispatcher::remove_client(&clients, id);
}

fn client_writer(
    stream: TcpStream,
    events: Receiver<Arc<str>>,
    errors: Arc<AtomicUsize>,
    clients: ClientRegistry,
    id: u64,
) {
    let mut writer = BufWriter::new(stream);
    for event in events {
        let result = writer
            .write_all(event.as_bytes())
            .and_then(|()| writer.flush());
        if let Err(error) = result {
            warn!("write to client {id} failed: {error}");
            if increment_error(&errors) {
                dispatcher::remove_client(&clients, id);
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Cursor},
        net::TcpStream,
        time::Instant,
    };

    #[test]
    fn resolves_and_restricts_listen_addresses() {
        assert!(resolve_listen_addr("127.0.0.1:0", false)
            .unwrap()
            .ip()
            .is_loopback());
        assert!(resolve_listen_addr("0.0.0.0:0", false).is_err());
        assert!(resolve_listen_addr("0.0.0.0:0", true).is_ok());
    }

    #[test]
    fn reads_blank_lines_and_bounded_commands() {
        let mut reader = Cursor::new(b"\n \r\n{\"cmd\":\"activate\",\"cell_id\":4}\n".to_vec());
        assert_eq!(
            read_command(&mut reader).unwrap(),
            Some(Command::Activate { cell_id: 4 })
        );
        assert_eq!(read_command(&mut reader).unwrap(), None);
    }

    #[test]
    fn closes_oversized_command_line_without_reading_unbounded_input() {
        let mut reader = Cursor::new(vec![b'x'; MAX_LINE_BYTES + 32]);
        let error = read_command(&mut reader).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::FileTooLarge);
        assert_eq!(reader.position(), (MAX_LINE_BYTES + 1) as u64);
    }

    #[test]
    fn starts_headless_loopback_server_and_accepts_a_command() {
        let config = Config {
            listen_addr: "127.0.0.1:0".into(),
            ..Config::default()
        };
        let network = start_network(&config).expect("start network");
        let mut client = TcpStream::connect(network.local_addr()).expect("connect");
        client
            .write_all(b"{\"cmd\":\"activate\",\"cell_id\":2}\n")
            .expect("write command");

        assert_eq!(
            network
                .commands
                .recv_timeout(Duration::from_secs(2))
                .expect("command"),
            Command::Activate { cell_id: 2 }
        );
        assert_eq!(network.client_count(), 1);
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("set read timeout");
        network
            .events
            .send(
                crate::net::protocol::encode_event(
                    &crate::net::protocol::CellEvent::CellActivated { id: 2 },
                )
                .expect("encode event"),
            )
            .expect("send event");
        let mut reader = BufReader::new(client.try_clone().expect("clone client socket"));
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .expect("receive broadcast event");
        assert_eq!(line, "{\"event\":\"cell_activated\",\"id\":2}\n");
        drop(client);
    }

    #[test]
    fn disconnects_a_client_after_repeated_invalid_commands() {
        let config = Config {
            listen_addr: "127.0.0.1:0".into(),
            ..Config::default()
        };
        let network = start_network(&config).expect("start network");
        let mut client = TcpStream::connect(network.local_addr()).expect("connect");
        client
            .write_all(b"{\"cmd\":\"activate\",\"cell_id\":1}\n")
            .expect("write valid command");
        assert_eq!(
            network
                .commands
                .recv_timeout(Duration::from_secs(2))
                .expect("valid command"),
            Command::Activate { cell_id: 1 }
        );
        assert_eq!(network.client_count(), 1);

        client
            .write_all(b"invalid\ninvalid\ninvalid\n")
            .expect("write invalid commands");
        let deadline = Instant::now() + Duration::from_secs(2);
        while network.client_count() != 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(network.client_count(), 0);
    }
}
