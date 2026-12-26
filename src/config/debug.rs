use crate::config::token_enum::token_enum;
use log::LevelFilter;
use serde::{Deserialize, Serialize};

token_enum! {
    /// The most detailed lines the log keeps.
    pub enum LogLevel {
        default Info;
        Error => "error", "Errors",
        Warn => "warn", "Warnings",
        Info => "info", "Info",
        /// The browser's own debug lines; the engine stays at info.
        Debug => "debug", "Debug",
    }
}

impl LogLevel {
    pub fn filter(self) -> LevelFilter {
        match self {
            LogLevel::Error => LevelFilter::Error,
            LogLevel::Warn => LevelFilter::Warn,
            LogLevel::Info => LevelFilter::Info,
            LogLevel::Debug => LevelFilter::Debug,
        }
    }
}

/// Developer/diagnostic toggles (`[debug]` in the config). Off by default and
/// not surfaced in the settings screen — these are hand-edited in `config.toml`
/// for on-device profiling.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DebugConfig {
    pub log_level: LogLevel,
}
