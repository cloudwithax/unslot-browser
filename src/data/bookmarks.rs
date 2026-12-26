//! Bookmarks: an address and a name each, newest first, kept in
//! `bookmarks.toml` in the user data dir.

use serde::{Deserialize, Serialize};

const FILE: &str = "bookmarks.toml";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    pub name: String,
}

/// On-disk shape (a TOML table can't be a bare array, so wrap the list).
#[derive(Default, Serialize, Deserialize)]
pub struct Bookmarks {
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
}

impl Bookmarks {
    pub fn load() -> Self {
        super::DataDir::user().load(FILE)
    }

    pub fn all(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    pub fn has(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Bookmark `url`, or take its bookmark away; returns whether it has one now.
    pub fn toggle(&mut self, url: &str, name: &str) -> bool {
        let had = self.has(url);
        match had {
            true => self.bookmarks.retain(|b| b.url != url),
            false => self.bookmarks.insert(
                0,
                Bookmark {
                    url: url.to_string(),
                    name: name.to_string(),
                },
            ),
        }
        super::DataDir::user().save(FILE, self, "bookmarks");
        !had
    }
}
