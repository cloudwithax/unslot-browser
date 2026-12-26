//! Search engines (`[browser] search_engines`): where typed text that is no
//! address goes. The list is the user's whole set, seeded from [`DEFAULTS`],
//! and `search_engine` names the one in use. Once sanitized the list is never
//! empty and the edits here keep names unique, so a name always resolves.

use super::BrowserConfig;
use serde::{Deserialize, Serialize};

/// Where the query goes in an engine's URL.
pub const QUERY_MARK: &str = "%s";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SearchEngine {
    pub name: String,
    /// The results page, with [`QUERY_MARK`] standing for the query.
    pub url: String,
}

/// `(name, url)` per engine a fresh config lists; the first is in use.
const DEFAULTS: &[(&str, &str)] = &[
    ("DuckDuckGo Lite", "https://lite.duckduckgo.com/lite/?q=%s"),
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Google", "https://www.google.com/search?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Brave", "https://search.brave.com/search?q=%s"),
    ("Startpage", "https://www.startpage.com/do/search?q=%s"),
    ("Ecosia", "https://www.ecosia.org/search?q=%s"),
    ("Qwant", "https://lite.qwant.com/?q=%s"),
    ("Mojeek", "https://www.mojeek.com/search?q=%s"),
    (
        "Wikipedia",
        "https://en.m.wikipedia.org/w/index.php?search=%s",
    ),
];

pub(super) fn defaults() -> Vec<SearchEngine> {
    DEFAULTS
        .iter()
        .map(|(name, url)| SearchEngine {
            name: name.to_string(),
            url: url.to_string(),
        })
        .collect()
}

pub(super) fn default_name() -> String {
    DEFAULTS[0].0.to_string()
}

impl BrowserConfig {
    /// The index of the engine in use: the one `search_engine` names, else the
    /// first; `None` only for an empty list.
    pub fn search_index(&self) -> Option<usize> {
        let named = self
            .search_engines
            .iter()
            .position(|e| e.name == self.search_engine);
        named.or((!self.search_engines.is_empty()).then_some(0))
    }

    /// The URL searches go to, [`QUERY_MARK`] standing for the query.
    pub fn search_url(&self) -> &str {
        self.search_index()
            .map_or(DEFAULTS[0].1, |i| &self.search_engines[i].url)
    }

    /// Fill an empty list with the defaults and point `search_engine` at an
    /// engine it lists, logging either repair.
    pub(super) fn sanitize_search(&mut self) {
        if self.search_engines.is_empty() {
            log::warn!("config: browser.search_engines is empty; using the defaults");
            self.search_engines = defaults();
        }
        let name = &self.search_engine;
        if !self.search_engines.iter().any(|e| e.name == *name) {
            let first = self.search_engines[0].name.clone();
            log::warn!("config: browser.search_engine = {name} unknown; using {first}");
            self.search_engine = first;
        }
    }

    pub fn use_search_engine(&mut self, i: usize) {
        if let Some(engine) = self.search_engines.get(i) {
            self.search_engine = engine.name.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> BrowserConfig {
        BrowserConfig::default()
    }

    #[test]
    fn the_default_is_the_first_engine() {
        let c = config();
        assert_eq!(c.search_index(), Some(0));
        assert_eq!(c.search_url(), DEFAULTS[0].1);
    }

    #[test]
    fn an_unknown_name_falls_back_to_the_first_engine() {
        let mut c = config();
        c.search_engine = "Nope".to_string();
        assert_eq!(c.search_url(), DEFAULTS[0].1);
        c.sanitize_search();
        assert_eq!(c.search_engine, DEFAULTS[0].0);
    }

    #[test]
    fn an_empty_list_is_refilled() {
        let mut c = config();
        c.search_engines.clear();
        assert_eq!(c.search_url(), DEFAULTS[0].1);
        c.sanitize_search();
        assert_eq!(c.search_engines, defaults());
    }
}
