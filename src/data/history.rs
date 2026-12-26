//! Visit history: a capped, most-recent-first list of visited URLs (each with a
//! visit timestamp) persisted to `history.toml` in the user data dir. Recording
//! can be disabled and the cap configured via `[history]` in the config file (see
//! [`crate::config`]). [`crate::shell`] renders it; the
//! central router drives selection / open / delete / clear.

use crate::browser::HOME_URL;
use crate::config::HistoryConfig;
use crate::data::clock::now_unix;
use serde::{Deserialize, Serialize};

/// A visited page and when it was last visited (unix seconds, `0` if the device
/// clock was unavailable — common on handhelds without an RTC until NTP syncs).
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub url: String,
    #[serde(default)]
    pub time: u64,
    /// The title the page gave itself; empty until it does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// On-disk shape (a TOML table can't be a bare array, so wrap the list).
#[derive(Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    entries: Vec<Entry>,
}

pub struct History {
    /// Visited entries, most-recent first.
    entries: Vec<Entry>,
    /// Whether new visits are recorded (existing entries are still shown/cleared).
    enabled: bool,
    /// Cap on retained entries; oldest are dropped past this.
    max_entries: usize,
    /// Set by [`Self::record`], cleared by a successful [`Self::save`]. Lets the
    /// disk write be deferred and coalesced, instead of rewriting the whole file
    /// on every page load.
    dirty: bool,
}

impl History {
    /// Load the saved list, trimmed to the cap; a missing or invalid file yields none.
    pub fn load(cfg: &HistoryConfig) -> Self {
        let mut entries = super::DataDir::user().load::<Store>("history.toml").entries;
        entries.retain(|entry| entry.url != HOME_URL);
        // Honor a shrunk cap from the config right away.
        entries.truncate(cfg.max_entries);
        Self {
            entries,
            enabled: cfg.enabled,
            max_entries: cfg.max_entries,
            dirty: false,
        }
    }

    /// Best-effort persist; failures are logged, not fatal. Clears `dirty` only
    /// on a successful write, so a transient failure is retried by the next
    /// [`Self::flush`].
    fn save(&mut self) {
        let store = Store {
            entries: self.entries.clone(),
        };
        if super::DataDir::user().save("history.toml", &store, "history") {
            self.dirty = false;
        }
    }

    /// Write pending changes to disk if any. Called on Hub close, on a periodic
    /// throttle while the loop is already awake, and at shutdown (see
    /// [`crate::shell`]) — `record` itself only marks `dirty`.
    pub fn flush(&mut self) {
        if self.dirty {
            self.save();
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Record a visit: most-recent-first, de-duplicated (a revisit moves to the
    /// top and re-stamps its time), capped at `max_entries`. Only marks the store
    /// dirty; the disk write is deferred to [`Self::flush`].
    pub fn record(&mut self, url: &str) {
        // Home is no visit.
        if !self.enabled || url.is_empty() || url == HOME_URL {
            return;
        }
        // Already on top: keep the existing entry (avoids reordering the
        // list for the page we're currently on).
        if self.entries.first().is_some_and(|e| e.url == url) {
            return;
        }
        let title = match self.entries.iter().position(|e| e.url == url) {
            Some(i) => self.entries.remove(i).title,
            None => String::new(),
        };
        self.entries.insert(
            0,
            Entry {
                url: url.to_string(),
                time: now_unix(),
                title,
            },
        );
        self.entries.truncate(self.max_entries);
        self.dirty = true;
    }

    /// Name the entry of `url` by the `title` its page gave itself; marks the
    /// store dirty as [`Self::record`] does.
    pub fn set_title(&mut self, url: &str, title: &str) {
        let Some(entry) = self.entries.iter_mut().find(|e| e.url == url) else {
            return;
        };
        if entry.title != title {
            entry.title = title.to_string();
            self.dirty = true;
        }
    }

    /// Remove the entry at `index` (if in range); persists.
    pub fn remove(&mut self, index: usize) {
        if index < self.entries.len() {
            self.entries.remove(index);
            self.save();
        }
    }

    /// Drop every entry; persists.
    pub fn clear(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        self.entries.clear();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history() -> History {
        History {
            entries: Vec::new(),
            enabled: true,
            max_entries: 10,
            dirty: false,
        }
    }

    #[test]
    fn home_is_no_visit() {
        let mut history = history();
        history.record(HOME_URL);
        assert!(history.entries().is_empty());
    }

    #[test]
    fn a_revisit_keeps_the_title() {
        let mut history = history();
        history.record("https://a.example/");
        history.set_title("https://a.example/", "A");
        history.record("https://b.example/");
        history.record("https://a.example/");
        assert_eq!(history.entries()[0].title, "A");
    }

    #[test]
    fn a_title_names_only_its_page() {
        let mut history = history();
        history.record("https://a.example/");
        history.set_title("https://b.example/", "B");
        assert_eq!(history.entries()[0].title, "");
    }
}
