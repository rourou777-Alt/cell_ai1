//! Small RON persistence layer: atomic saves and size-bounded loads.

use serde::{de::DeserializeOwned, Serialize};
use std::{
    fmt, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

/// Suffix appended to the target file name while a save is in flight.
const TEMPORARY_FILE_SUFFIX: &str = ".tmp";

/// Errors produced while saving or loading a persisted value.
#[derive(Debug)]
pub enum PersistenceError {
    /// Underlying filesystem failure.
    Io(io::Error),
    /// The file is bigger than the allowed limit.
    TooLarge { limit_bytes: u64 },
    /// The file content is not valid UTF-8 RON for the requested type.
    Parse(String),
    /// The value could not be serialized.
    Serialize(String),
}

impl fmt::Display for PersistenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "I/O error: {error}"),
            Self::TooLarge { limit_bytes } => {
                write!(
                    formatter,
                    "file is larger than the {limit_bytes} byte limit"
                )
            }
            Self::Parse(message) => write!(formatter, "parse error: {message}"),
            Self::Serialize(message) => write!(formatter, "serialization error: {message}"),
        }
    }
}

impl std::error::Error for PersistenceError {}

impl From<io::Error> for PersistenceError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Builds the sibling temporary path used for atomic writes (`file.ron` -> `file.ron.tmp`).
fn temporary_path_for(path: &Path) -> PathBuf {
    let mut file_name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    file_name.push(TEMPORARY_FILE_SUFFIX);
    path.with_file_name(file_name)
}

/// Writes `serialized` to a temporary sibling of `path`, flushes it to disk, then renames it.
fn write_then_rename(path: &Path, temporary_path: &Path, serialized: &str) -> io::Result<()> {
    let mut file = fs::File::create(temporary_path)?;
    file.write_all(serialized.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary_path, path)
}

/// Serializes `value` as RON and writes it atomically: the content goes to a temporary
/// sibling file which is flushed to disk and then renamed over `path`, so readers never
/// observe a partially written file.
pub fn save<T: Serialize>(path: impl AsRef<Path>, value: &T) -> Result<(), PersistenceError> {
    let path = path.as_ref();
    let serialized =
        ron::to_string(value).map_err(|error| PersistenceError::Serialize(error.to_string()))?;
    let temporary_path = temporary_path_for(path);

    if let Err(error) = write_then_rename(path, &temporary_path, &serialized) {
        // Best effort cleanup: the original error is the one worth reporting.
        let _ = fs::remove_file(&temporary_path);
        return Err(error.into());
    }
    Ok(())
}

/// Reads at most `max_bytes` from `path` and returns its content as UTF-8 text.
/// Files larger than the limit are rejected without being fully read.
pub fn read_text_bounded(
    path: impl AsRef<Path>,
    max_bytes: u64,
) -> Result<String, PersistenceError> {
    let file = fs::File::open(path)?;
    let mut contents = String::new();
    // Read one byte beyond the limit so an oversized file is detected.
    file.take(max_bytes.saturating_add(1))
        .read_to_string(&mut contents)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::InvalidData {
                PersistenceError::Parse("file is not valid UTF-8".into())
            } else {
                PersistenceError::Io(error)
            }
        })?;
    if contents.len() as u64 > max_bytes {
        return Err(PersistenceError::TooLarge {
            limit_bytes: max_bytes,
        });
    }
    Ok(contents)
}

/// Loads a RON value from `path`, refusing files larger than `max_bytes`.
pub fn load<T: DeserializeOwned>(
    path: impl AsRef<Path>,
    max_bytes: u64,
) -> Result<T, PersistenceError> {
    let contents = read_text_bounded(path, max_bytes)?;
    ron::from_str(&contents).map_err(|error| PersistenceError::Parse(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Sample {
        name: String,
        value: f32,
    }

    fn unique_test_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("cell_ai_{label}_{}.ron", std::process::id()))
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temporary_file() {
        let path = unique_test_path("round_trip");
        let sample = Sample {
            name: "alpha".into(),
            value: 1.5,
        };

        save(&path, &sample).expect("save should succeed");

        assert!(
            !temporary_path_for(&path).exists(),
            "temporary file must be renamed away"
        );
        let loaded: Sample = load(&path, 1024).expect("load should succeed");
        assert_eq!(loaded, sample);
        fs::remove_file(&path).expect("cleanup");
    }

    #[test]
    fn save_replaces_existing_file_atomically() {
        let path = unique_test_path("replace");
        save(
            &path,
            &Sample {
                name: "old".into(),
                value: 1.0,
            },
        )
        .expect("first save");
        save(
            &path,
            &Sample {
                name: "new".into(),
                value: 2.0,
            },
        )
        .expect("second save");

        let loaded: Sample = load(&path, 1024).expect("load");
        assert_eq!(loaded.name, "new");
        assert!(!temporary_path_for(&path).exists());
        fs::remove_file(&path).expect("cleanup");
    }

    #[test]
    fn failed_save_keeps_original_file_intact() {
        let path = unique_test_path("failed_save");
        save(
            &path,
            &Sample {
                name: "original".into(),
                value: 1.0,
            },
        )
        .expect("initial save");

        // A directory squatting on the temporary path makes the next save fail before rename.
        let temporary_path = temporary_path_for(&path);
        fs::create_dir(&temporary_path).expect("create blocking directory");
        let result = save(
            &path,
            &Sample {
                name: "broken".into(),
                value: 2.0,
            },
        );
        fs::remove_dir(&temporary_path).expect("remove blocking directory");

        assert!(result.is_err());
        let loaded: Sample = load(&path, 1024).expect("original must survive");
        assert_eq!(loaded.name, "original");
        fs::remove_file(&path).expect("cleanup");
    }

    #[test]
    fn load_rejects_files_over_the_size_limit() {
        let path = unique_test_path("too_large");
        fs::write(&path, "x".repeat(2048)).expect("write oversized file");

        let result: Result<Sample, _> = load(&path, 100);

        assert!(matches!(
            result,
            Err(PersistenceError::TooLarge { limit_bytes: 100 })
        ));
        fs::remove_file(&path).expect("cleanup");
    }

    #[test]
    fn load_reports_parse_errors() {
        let path = unique_test_path("garbage");
        fs::write(&path, "not ron at all {{{").expect("write garbage");

        let result: Result<Sample, _> = load(&path, 1024);

        assert!(matches!(result, Err(PersistenceError::Parse(_))));
        fs::remove_file(&path).expect("cleanup");
    }
}
