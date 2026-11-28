//! Wire protocol: line-delimited JSON commands (client to engine) and events (engine to clients).

use serde::{Deserialize, Serialize};
use std::fmt;

/// Longest accepted command line, newline included.
pub const MAX_LINE_BYTES: usize = 4096;
/// Longest accepted broadcast `message`, in bytes.
pub const MAX_MESSAGE_BYTES: usize = 1024;
/// Largest accepted `weight` of an `assign_task` command.
pub const MAX_TASK_WEIGHT: f32 = 1000.0;

/// A command sent by a client.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Activate { cell_id: u32 },
    Deactivate { cell_id: u32 },
    Terminate { cell_id: u32 },
    AssignTask { cell_id: u32, weight: f32 },
    Duplicate { cell_id: u32 },
    Broadcast { from: u32, message: String },
}

/// An event broadcast to every connected client.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CellEvent {
    CellSpawned { id: u32, parent: Option<u32> },
    CellActivated { id: u32 },
    CellDeactivated { id: u32 },
    CellTerminated { id: u32 },
    TaskDone { id: u32, progress_added: f32 },
    MissionComplete { total_progress: f32 },
    MessageReceived { from: u32, to: u32, message: String },
}

/// Reasons a received line is not an acceptable command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// The line is not valid UTF-8.
    InvalidUtf8,
    /// The line is not a well-formed command (JSON syntax, unknown `cmd`, missing field...).
    Malformed(String),
    /// `weight` is NaN, infinite, negative or above [`MAX_TASK_WEIGHT`].
    WeightOutOfRange,
    /// `message` is longer than [`MAX_MESSAGE_BYTES`].
    MessageTooLong,
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 => write!(formatter, "line is not valid UTF-8"),
            Self::Malformed(reason) => write!(formatter, "malformed command: {reason}"),
            Self::WeightOutOfRange => {
                write!(
                    formatter,
                    "weight must be finite and within [0, {MAX_TASK_WEIGHT}]"
                )
            }
            Self::MessageTooLong => {
                write!(formatter, "message exceeds {MAX_MESSAGE_BYTES} bytes")
            }
        }
    }
}

impl std::error::Error for CommandError {}

impl Command {
    /// Checks the value ranges that can be verified without engine state.
    /// Cell existence is verified later, when the engine applies the command.
    pub fn validate(&self) -> Result<(), CommandError> {
        match self {
            Self::AssignTask { weight, .. }
                if !(weight.is_finite() && (0.0..=MAX_TASK_WEIGHT).contains(weight)) =>
            {
                Err(CommandError::WeightOutOfRange)
            }
            Self::Broadcast { message, .. } if message.len() > MAX_MESSAGE_BYTES => {
                Err(CommandError::MessageTooLong)
            }
            _ => Ok(()),
        }
    }
}

/// Parses one raw line (without requiring a trailing newline) into a validated [`Command`].
pub fn parse_command(line: &[u8]) -> Result<Command, CommandError> {
    let text = std::str::from_utf8(line).map_err(|_| CommandError::InvalidUtf8)?;
    let command: Command = serde_json::from_str(text.trim())
        .map_err(|error| CommandError::Malformed(error.to_string()))?;
    command.validate()?;
    Ok(command)
}

/// Serializes an event once into the newline-terminated line shared by all clients.
/// Returns `None` only if serialization fails, which cannot happen for these types.
pub fn encode_event(event: &CellEvent) -> Option<std::sync::Arc<str>> {
    let mut line = serde_json::to_string(event).ok()?;
    line.push('\n');
    Some(line.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_command_of_the_python_client() {
        let cases = [
            (
                r#"{"cmd":"activate","cell_id":0}"#,
                Command::Activate { cell_id: 0 },
            ),
            (
                r#"{"cmd":"deactivate","cell_id":4}"#,
                Command::Deactivate { cell_id: 4 },
            ),
            (
                r#"{"cmd":"terminate","cell_id":2}"#,
                Command::Terminate { cell_id: 2 },
            ),
            (
                r#"{"cmd":"assign_task","cell_id":1,"weight":9.0}"#,
                Command::AssignTask {
                    cell_id: 1,
                    weight: 9.0,
                },
            ),
            (
                r#"{"cmd":"duplicate","cell_id":3}"#,
                Command::Duplicate { cell_id: 3 },
            ),
            (
                r#"{"cmd":"broadcast","from":2,"message":"hi"}"#,
                Command::Broadcast {
                    from: 2,
                    message: "hi".into(),
                },
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_command(line.as_bytes()), Ok(expected), "line: {line}");
        }
    }

    #[test]
    fn rejects_invalid_weights() {
        for weight in ["-1.0", "1001.0", "1e999"] {
            let line = format!(r#"{{"cmd":"assign_task","cell_id":0,"weight":{weight}}}"#);
            assert!(
                parse_command(line.as_bytes()).is_err(),
                "weight {weight} must be rejected"
            );
        }
        let infinite = Command::AssignTask {
            cell_id: 0,
            weight: f32::INFINITY,
        };
        assert_eq!(infinite.validate(), Err(CommandError::WeightOutOfRange));
        let not_a_number = Command::AssignTask {
            cell_id: 0,
            weight: f32::NAN,
        };
        assert_eq!(not_a_number.validate(), Err(CommandError::WeightOutOfRange));
    }

    #[test]
    fn accepts_weight_bounds() {
        for weight in ["0.0", "1000.0"] {
            let line = format!(r#"{{"cmd":"assign_task","cell_id":0,"weight":{weight}}}"#);
            assert!(
                parse_command(line.as_bytes()).is_ok(),
                "weight {weight} must be accepted"
            );
        }
    }

    #[test]
    fn rejects_oversized_message() {
        let message = "a".repeat(MAX_MESSAGE_BYTES + 1);
        let line = format!(r#"{{"cmd":"broadcast","from":0,"message":"{message}"}}"#);
        assert_eq!(
            parse_command(line.as_bytes()),
            Err(CommandError::MessageTooLong)
        );

        let message = "a".repeat(MAX_MESSAGE_BYTES);
        let line = format!(r#"{{"cmd":"broadcast","from":0,"message":"{message}"}}"#);
        assert!(parse_command(line.as_bytes()).is_ok());
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        assert_eq!(parse_command(&[0xff, 0xfe]), Err(CommandError::InvalidUtf8));
        for line in [
            "",
            "not json",
            "{}",
            r#"{"cmd":"explode"}"#,
            r#"{"cmd":"activate"}"#,
        ] {
            assert!(
                matches!(
                    parse_command(line.as_bytes()),
                    Err(CommandError::Malformed(_))
                ),
                "line {line:?} must be malformed"
            );
        }
    }

    #[test]
    fn events_are_encoded_as_single_newline_terminated_lines() {
        let line = encode_event(&CellEvent::CellSpawned {
            id: 5,
            parent: None,
        })
        .expect("encode");
        assert_eq!(
            &*line,
            "{\"event\":\"cell_spawned\",\"id\":5,\"parent\":null}\n"
        );
    }
}
