//! The built-in `unslot:` pages: [`home`], [`about`] and [`unloaded`].

pub mod about;
pub mod home;
pub mod unloaded;

/// `text` safe to place in HTML text or a quoted attribute.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
