use serde::{Deserialize, Serialize};

/// Servo experimental web-platform features (`[experimental]`), which the browser
/// turns on after startup: Servo ships them off, but the modern web needs them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExperimentalConfig {
    /// WebGL 2.0 (`dom_webgl2_enabled`) — GLES 3.0-class 3D.
    pub webgl2: bool,
    /// WebGPU (`dom_webgpu_enabled`) — next-gen GPU API.
    pub webgpu: bool,
    /// OffscreenCanvas (`dom_offscreen_canvas_enabled`) — canvas off the main thread.
    pub offscreen_canvas: bool,
    /// CSS multi-column (`layout_css_columns_enabled`).
    pub columns: bool,
    /// CSS container queries (`layout_css_container_queries_enabled`).
    pub container_queries: bool,
    /// Web fonts (`dom_fontface_enabled`) — `@font-face` / FontFace API.
    pub fontface: bool,
    /// IntersectionObserver (`dom_intersection_observer_enabled`) — lazy-load / infinite scroll.
    pub intersection_observer: bool,
    /// IndexedDB (`dom_indexeddb_enabled`) — the store web apps and games keep
    /// their assets and saves in. Off in Servo, and absent rather than failing,
    /// so a page that needs it dies at startup.
    pub indexeddb: bool,
    /// `navigator.storage` (`dom_storage_manager_api_enabled`) — quota and
    /// persistence. Libraries probe `estimate()` to tell private mode from
    /// normal, so its absence sends them down the wrong branch.
    pub storage_manager: bool,
    /// `adoptedStyleSheets` (`dom_adoptedstylesheet_enabled`). Servo exposes the
    /// `CSSStyleSheet` constructor either way, so a page that tests for it then
    /// fails to adopt the sheet.
    pub adopted_stylesheets: bool,
    /// Web Notifications (`dom_notification_enabled`).
    pub notification: bool,
    /// Async Clipboard API (`dom_async_clipboard_enabled`).
    pub async_clipboard: bool,
    /// Permissions API (`dom_permissions_enabled`).
    pub permissions: bool,
}

/// What the modern web cannot do without, and the graphics a handheld can run.
/// WebGPU is immature; notifications, permissions and the clipboard gain
/// little here.
impl Default for ExperimentalConfig {
    fn default() -> Self {
        Self {
            webgl2: true,
            webgpu: false,
            offscreen_canvas: true,
            columns: true,
            container_queries: true,
            fontface: true,
            intersection_observer: true,
            indexeddb: true,
            storage_manager: true,
            adopted_stylesheets: true,
            notification: false,
            async_clipboard: false,
            permissions: false,
        }
    }
}
