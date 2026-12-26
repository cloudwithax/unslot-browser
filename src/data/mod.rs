//! User data stores, all shaped alike: an in-memory list, persisted as TOML in the user data dir (see
//! [`crate::config::data_dir`]). [`crate::shell`] owns one of each.

pub mod bookmarks;
pub mod clock;
pub mod downloads;
pub mod history;
pub mod list;
pub mod session;

use crate::config;
use serde::{Serialize, de::DeserializeOwned};

/// A directory of data files, held with its trailing separator.
struct DataDir(String);

impl DataDir {
    /// The user data dir.
    fn user() -> Self {
        Self(config::data_dir())
    }

    /// Full path of `file` in this dir.
    fn path(&self, file: &str) -> String {
        format!("{}{file}", self.0)
    }

    /// Load a TOML store from `<file>` in this dir, falling back to
    /// `T::default()` if the file is missing or unparseable (graceful degradation of
    /// a hand-edited file). Each store passes its own typed `Store` wrapper as `T`.
    fn load<T: DeserializeOwned + Default>(&self, file: &str) -> T {
        std::fs::read_to_string(self.path(file))
            .ok()
            .and_then(|text| toml::from_str::<T>(&text).ok())
            .unwrap_or_default()
    }

    /// Write `val` to `<file>` in this dir as TOML, logging a failure under the
    /// label `what`; returns whether the write succeeded.
    fn save<T: Serialize>(&self, file: &str, val: &T, what: &str) -> bool {
        let text = match toml::to_string_pretty(val) {
            Ok(text) => text,
            Err(e) => {
                log::warn!("could not serialize {what}: {e}");
                return false;
            }
        };
        match write_atomic(&self.path(file), &text) {
            Ok(()) => true,
            Err(e) => {
                log::warn!("could not write {what}: {e}");
                false
            }
        }
    }

    /// Best-effort delete of a data file (a store whose feature was turned off); a
    /// missing file counts as done, other failures are logged as `what`.
    fn remove(&self, file: &str, what: &str) {
        match std::fs::remove_file(self.path(file)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("could not remove {what}: {e}"),
        }
    }
}

/// Write `text` to `path` through a temp file and a rename, so a crash or a
/// full card mid-write leaves the old file whole.
pub(crate) fn write_atomic(path: &str, text: &str) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}
