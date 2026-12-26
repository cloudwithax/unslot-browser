//! What passes between SDL and the page: key and pad translation, touch
//! gestures, and the user-event wakes. [`crate::shell`] pumps the events.

pub mod gamepad_api;
pub(crate) mod sdl2_servo;
pub mod touch;
pub mod user;
