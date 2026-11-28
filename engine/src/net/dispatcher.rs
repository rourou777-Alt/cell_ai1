//! Fan-out of serialized events to every connected client.

use bevy::log::warn;
use crossbeam_channel::{Receiver, Sender, TrySendError};
use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

/// One connected client as seen by the dispatcher.
pub struct ClientHandle {
    /// Unique identifier used to unregister the client.
    pub id: u64,
    /// Bounded queue feeding the client's writer thread.
    pub sender: Sender<Arc<str>>,
    /// Clone of the client socket, used to force-close it on eviction.
    pub stream: TcpStream,
}

impl ClientHandle {
    /// Closes both directions of the socket, which wakes up the reader and writer threads.
    pub fn disconnect(&self) {
        // The peer may already be gone; there is nothing useful to do with the error.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Shared list of connected clients.
pub type ClientRegistry = Arc<Mutex<Vec<ClientHandle>>>;

/// Locks the registry, recovering the data if another thread panicked while holding the lock.
pub fn lock_registry(registry: &ClientRegistry) -> MutexGuard<'_, Vec<ClientHandle>> {
    registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Removes a client from the registry (if still present) and closes its socket.
pub fn remove_client(registry: &ClientRegistry, client_id: u64) {
    lock_registry(registry).retain(|client| {
        let keep = client.id != client_id;
        if !keep {
            client.disconnect();
        }
        keep
    });
}

/// Tries to queue `event` for `client`. Returns `false` when the client must be dropped:
/// it is gone, or too slow and its bounded queue is full.
fn deliver(client: &ClientHandle, event: &Arc<str>) -> bool {
    match client.sender.try_send(Arc::clone(event)) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => {
            warn!("client {} is too slow, disconnecting it", client.id);
            client.disconnect();
            false
        }
        Err(TrySendError::Disconnected(_)) => {
            client.disconnect();
            false
        }
    }
}

/// Spawns the thread that forwards every event of `events` to all registered clients.
/// Each event is serialized once by the engine and shared between clients as an `Arc<str>`.
/// The thread never blocks on a client: slow clients are disconnected instead.
pub fn start_dispatcher(
    events: Receiver<Arc<str>>,
    clients: ClientRegistry,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("cell-dispatcher".into())
        .spawn(move || {
            for event in events {
                lock_registry(&clients).retain(|client| deliver(client, &event));
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel::bounded;
    use std::net::TcpListener;
    use std::time::Duration;

    /// Returns a connected (client side, server side) socket pair on loopback.
    fn socket_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let client = TcpStream::connect(listener.local_addr().expect("addr")).expect("connect");
        let (server_side, _) = listener.accept().expect("accept");
        (client, server_side)
    }

    fn register(registry: &ClientRegistry, id: u64, capacity: usize) -> Receiver<Arc<str>> {
        let (client_socket, server_socket) = socket_pair();
        // Keep the peer socket alive for the duration of the test.
        std::mem::forget(client_socket);
        let (sender, receiver) = bounded(capacity);
        lock_registry(registry).push(ClientHandle {
            id,
            sender,
            stream: server_socket,
        });
        receiver
    }

    #[test]
    fn every_client_gets_the_same_shared_event_and_slow_client_is_evicted() {
        let registry: ClientRegistry = Arc::new(Mutex::new(Vec::new()));
        let fast_receiver = register(&registry, 1, 16);
        let slow_receiver = register(&registry, 2, 1);
        let (event_sender, event_receiver) = bounded(16);
        let dispatcher = start_dispatcher(event_receiver, Arc::clone(&registry)).expect("spawn");

        let shared: Arc<str> = Arc::from("{\"event\":\"x\"}\n");
        for _ in 0..3 {
            event_sender.send(Arc::clone(&shared)).expect("send");
        }
        drop(event_sender);
        dispatcher.join().expect("dispatcher must not panic");

        let received: Vec<_> = fast_receiver.try_iter().collect();
        assert_eq!(received.len(), 3);
        assert!(received
            .iter()
            .all(|line| Arc::ptr_eq(line, &shared) || **line == *shared));
        assert_eq!(
            slow_receiver.try_iter().count(),
            1,
            "slow client only got what fit"
        );
        let remaining: Vec<u64> = lock_registry(&registry)
            .iter()
            .map(|client| client.id)
            .collect();
        assert_eq!(remaining, vec![1], "slow client must have been evicted");
    }

    #[test]
    fn poisoned_registry_lock_does_not_panic() {
        let registry: ClientRegistry = Arc::new(Mutex::new(Vec::new()));
        let poisoner = Arc::clone(&registry);
        let _ = thread::spawn(move || {
            let _guard = poisoner.lock().expect("lock");
            panic!("poison the mutex on purpose");
        })
        .join();
        assert!(registry.is_poisoned());

        remove_client(&registry, 1);
        assert!(lock_registry(&registry).is_empty());
        thread::sleep(Duration::from_millis(1));
    }
}
