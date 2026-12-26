//! Home's *backing* URL, `unslot:home`. Home UI
//! itself is drawn by [`crate::shell`] so it's navigable with the gamepad like the
//! other screens; this module only keeps `unslot:home` a real, navigable URL so the
//! tab list, address bar, and back/forward keep working. A navigation here is
//! intercepted by the `load_web_resource` delegate hook (see [`crate::browser::delegate`])
//! and answered with a blank dark page — never fetched — over which the
//! screen is drawn.

/// The internal URL Home lives at. Navigations here are intercepted, never fetched, and
/// [`crate::browser::AppBrowser::on_home_page`] matches on it.
pub const HOME_URL: &str = "unslot:home";

/// What a tab on Home is called: it has no document to title it.
pub const HOME_TITLE: &str = "Home";

/// Whether `url` is the Home sentinel.
pub fn is_home(url: &url::Url) -> bool {
    url.as_str() == HOME_URL
}

/// The blank dark page served behind the Home screen (so there's no
/// white flash and no network request).
pub fn render() -> String {
    include_str!("assets/home.html").to_string()
}
