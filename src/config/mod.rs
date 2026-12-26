//! Application configuration: the `config.toml` schema and its file I/O.
//!
//! [`AppConfig`] is the top-level aggregate, one field per `[section]` of the
//! TOML file; each section lives in its own submodule here. The settings
//! screen ([`crate::shell`]) edits an `AppConfig` and writes it back
//! through [`AppConfig::save`]. Path/scale resolution shared across the crate
//! ([`data_dir`], [`device_scale`], …) lives in [`paths`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod adblock;
mod audio;
pub mod bounds;
mod browser;
mod controls;
mod data_saving;
mod debug;
mod display;
mod downloads;
mod experimental;
mod history;
pub mod js_preset;
mod paths;
mod performance;
mod privacy;
mod search;
pub(crate) mod token_enum;
mod video;

pub use adblock::AdblockConfig;
pub use audio::AudioConfig;
pub use browser::{BrowserConfig, PageTheme};
pub use controls::{ControlsConfig, StickRole};
pub use data_saving::DataSavingConfig;
pub use debug::{DebugConfig, LogLevel};
pub use display::DisplayConfig;
pub use downloads::DownloadsConfig;
pub use experimental::ExperimentalConfig;
pub use history::HistoryConfig;
pub use paths::{cache_dir, data_dir, device_scale, servo_data_dir};
pub use performance::{MemoryProfile, PerformanceConfig, TabCap};
pub use privacy::PrivacyConfig;
pub use search::QUERY_MARK;
pub use video::VideoConfig;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
/// Fields follow the settings screen's tabs and sub-headers, so the written
/// file reads in the order the screen shows it.
pub struct AppConfig {
    pub browser: BrowserConfig,
    pub experimental: ExperimentalConfig,
    pub controls: ControlsConfig,
    pub history: HistoryConfig,
    pub adblock: AdblockConfig,
    pub privacy: PrivacyConfig,
    pub data_saving: DataSavingConfig,
    pub audio: AudioConfig,
    pub video: VideoConfig,
    pub performance: PerformanceConfig,
    /// The user's JS engine presets, by id (see [`js_preset`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub js_presets: BTreeMap<String, js_preset::JsPreset>,
    pub display: DisplayConfig,
    pub downloads: DownloadsConfig,
    pub debug: DebugConfig,
}

/// A boolean `RETSURF_*` toggle: `None` when unset, otherwise any value but
/// `"0"` is on.
pub(crate) fn env_flag(name: &str) -> Option<bool> {
    std::env::var(name).ok().map(|v| v != "0")
}

impl AppConfig {
    /// Load configuration from a TOML file: `RETSURF_CONFIG` when set, otherwise
    /// `config.toml` in [`data_dir`]. Any missing or malformed part falls back.
    pub fn load() -> Self {
        let path = paths::config_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(mut config) => {
                    config.sanitize();
                    log::info!("loaded config from `{path}`");
                    config
                }
                Err(e) => {
                    log::error!("invalid config `{path}`: {e}; using defaults");
                    Self::default()
                }
            },
            Err(_) => {
                let config = Self::default();
                config.write_template(&path);
                config
            }
        }
    }

    /// Best-effort write of the default config so the user has a file to edit.
    /// Failures (e.g. a read-only filesystem on the handheld) are non-fatal.
    fn write_template(&self, path: &str) {
        self.write_to(path, "default config");
    }

    /// Persist the current config, as the settings screen does when it closes.
    /// Best-effort like [`Self::write_template`], so a read-only SD card degrades
    /// to in-memory-only changes.
    pub fn save(&self) {
        self.write_to(&paths::config_path(), "config");
    }

    fn write_to(&self, path: &str, what: &str) {
        match toml::to_string_pretty(self) {
            Ok(text) => match std::fs::write(path, text) {
                Ok(()) => log::info!("wrote {what} to `{path}`"),
                Err(e) => log::warn!("could not write {what} `{path}`: {e}"),
            },
            Err(e) => log::warn!("could not serialize {what}: {e}"),
        }
    }

    /// Clamp hand-editable values to the ranges the Settings GUI enforces: a
    /// hand-edited file bypasses them, and an out-of-range value (`page_zoom = 0`,
    /// a NaN) breaks rendering or input. Logs its corrections.
    pub(crate) fn sanitize(&mut self) {
        use bounds as b;

        fix_f32(
            "browser.page_zoom",
            &mut self.browser.page_zoom,
            b::PAGE_ZOOM,
        );
        fix_u32(
            "browser.page_font_size",
            &mut self.browser.page_font_size,
            b::PAGE_FONT_SIZE,
        );

        fix_u32("display.width", &mut self.display.width, b::WIDTH);
        fix_u32("display.height", &mut self.display.height, b::HEIGHT);
        if let TabCap::Count(count) = &mut self.performance.max_tabs {
            fix_u32("performance.max_tabs", count, b::MAX_TABS);
        }
        fix_u32(
            "performance.max_fps",
            &mut self.performance.max_fps,
            b::MAX_FPS,
        );

        let i = &mut self.controls;
        fix_f32("controls.deadzone", &mut i.deadzone, b::DEADZONE);
        fix_f32(
            "controls.cursor_speed",
            &mut i.cursor_speed,
            b::CURSOR_SPEED,
        );
        fix_f32(
            "controls.cursor_curve",
            &mut i.cursor_curve,
            b::CURSOR_CURVE,
        );
        fix_f32(
            "controls.scroll_speed",
            &mut i.scroll_speed,
            b::SCROLL_SPEED,
        );
        fix_f32(
            "controls.trigger_threshold",
            &mut i.trigger_threshold,
            b::TRIGGER_THRESHOLD,
        );
        fix_f32(
            "controls.nav_threshold",
            &mut i.nav_threshold,
            b::NAV_THRESHOLD,
        );
        fix_u64(
            "controls.nav_initial_delay_ms",
            &mut i.nav_initial_delay_ms,
            b::NAV_INITIAL_DELAY_MS,
        );
        fix_u64(
            "controls.nav_repeat_ms",
            &mut i.nav_repeat_ms,
            b::NAV_REPEAT_MS,
        );

        fix_usize(
            "history.max_entries",
            &mut self.history.max_entries,
            b::HISTORY_MAX,
        );
        fix_usize(
            "data_saving.max_images_per_page",
            &mut self.data_saving.max_images_per_page,
            b::IMAGES_PER_PAGE,
        );
        fix_u64(
            "adblock.update_days",
            &mut self.adblock.update_days,
            b::ADBLOCK_UPDATE_DAYS,
        );
        fix_u32(
            "audio.max_decode_seconds",
            &mut self.audio.max_decode_seconds,
            b::DECODE_SECONDS,
        );
        fix_u32(
            "performance.layout_threads",
            &mut self.performance.layout_threads,
            b::LAYOUT_THREADS,
        );
        fix_u32(
            "performance.worker_pool_max",
            &mut self.performance.worker_pool_max,
            b::WORKER_POOL_MAX,
        );
        fix_u32(
            "performance.memory_guard_floor_mb",
            &mut self.performance.memory_guard_floor_mb,
            b::MEMORY_GUARD_FLOOR_MB,
        );
        fix_u32(
            "performance.memory_guard_pressure",
            &mut self.performance.memory_guard_pressure,
            b::MEMORY_GUARD_PRESSURE,
        );
        fix_u32(
            "performance.http_disk_cache_mb",
            &mut self.performance.http_disk_cache_mb,
            b::HTTP_DISK_CACHE_MB,
        );

        self.browser.sanitize_search();

        let preset = &mut self.performance.js_preset;
        if !js_preset::exists(&self.js_presets, preset) {
            log::warn!("config: performance.js_preset = {preset} unknown; using auto");
            *preset = js_preset::AUTO.to_string();
        }
    }
}

/// Clamp a float field into the bounds' range, replacing a non-finite value with
/// the bounds' default. Logs when it changes the stored value.
fn fix_f32(name: &str, v: &mut f32, b: bounds::FloatBounds) {
    let before = *v;
    *v = if v.is_finite() {
        v.clamp(b.min as f32, b.max as f32)
    } else {
        b.default as f32
    };
    if before.to_bits() != v.to_bits() {
        log::warn!("config: {name} = {before} out of range; using {}", *v);
    }
}

/// Clamp an ordered field into `[min, max]`. Logs when it changes the value.
fn fix_ord<T: PartialOrd + Copy + std::fmt::Display>(name: &str, v: &mut T, min: T, max: T) {
    let before = *v;
    if *v < min {
        *v = min;
    } else if *v > max {
        *v = max;
    }
    if *v != before {
        log::warn!("config: {name} = {before} out of range; using {}", *v);
    }
}

// Wrappers over `fix_ord` casting the shared `i64` bounds to the field's own
// width; the bounds are small and non-negative, so the cast is exact.
fn fix_u32(name: &str, v: &mut u32, b: bounds::IntBounds) {
    fix_ord(name, v, b.min as u32, b.max as u32);
}

fn fix_u64(name: &str, v: &mut u64, b: bounds::IntBounds) {
    fix_ord(name, v, b.min as u64, b.max as u64);
}

fn fix_usize(name: &str, v: &mut usize, b: bounds::IntBounds) {
    fix_ord(name, v, b.min as usize, b.max as usize);
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, MemoryProfile, PageTheme, StickRole};

    // Per-variant round-trips live in each `token_enum!` invocation's own
    // generated test; this only covers what the macro cannot know.
    #[test]
    fn from_value_is_lenient() {
        // Case- and whitespace-insensitive, unified across all the enums.
        assert_eq!(StickRole::from_value("  SCROLL "), StickRole::Scroll);
        assert_eq!(
            MemoryProfile::from_value(" Embedded"),
            MemoryProfile::Embedded
        );
    }

    /// A value of another type costs only its own key.
    #[test]
    fn a_non_string_enum_value_falls_back_alone() {
        let text = "[browser]\npage_zoom = 1.5\npage_theme = true\n";
        let config: AppConfig = toml::from_str(text).expect("one bad key keeps the parse");
        assert_eq!(config.browser.page_theme, PageTheme::Light);
        assert_eq!(config.browser.page_zoom, 1.5);
    }
}
