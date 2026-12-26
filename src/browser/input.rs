//! Driving the page on [`AppBrowser`]: pointer/scroll input, and the evaluated
//! scripts that ask the page for what the embedder API cannot (clearing a field,
//! scrolling the focused element clear of the keyboard).

use super::AppBrowser;

impl AppBrowser {
    /// A web-view point in the pixels the page is rendered and hit-tested in.
    #[inline]
    fn page_px(&self, x: f32, y: f32) -> (f32, f32) {
        let scale = self.inner.hidpi.get();
        (x * scale, y * scale)
    }

    /// Point the page at `(x, y)` (web-view points), so `:hover` and JS follow.
    pub fn mouse_move(&self, x: f32, y: f32) {
        let (x, y) = self.page_px(x, y);
        self.handle_input(servo::InputEvent::MouseMove(
            crate::event::sdl2_servo::into_mouse_move_event(x, y),
        ));
    }

    /// Press or release `button` at `(x, y)` (web-view points).
    pub fn mouse_button(&self, button: sdl2::mouse::MouseButton, x: f32, y: f32, down: bool) {
        let (x, y) = self.page_px(x, y);
        self.handle_input(servo::InputEvent::MouseButton(
            crate::event::sdl2_servo::into_mouse_button_event(button, x, y, down),
        ));
    }

    /// The DOM `wheel` event at `(x, y)` (web-view points). Fires handlers only —
    /// [`Self::scroll`] is what moves the page.
    pub fn wheel(&self, dx: i32, dy: i32, x: f32, y: f32) {
        let (x, y) = self.page_px(x, y);
        self.handle_input(servo::InputEvent::Wheel(
            crate::event::sdl2_servo::into_wheel_event(dx, dy, x, y),
        ));
    }

    /// A touch point of `finger` at `(x, y)` (web-view points). The engine pans,
    /// flings, pinches and clicks with these.
    pub fn touch(&self, kind: servo::TouchEventType, finger: i64, x: f32, y: f32) {
        let (x, y) = self.page_px(x, y);
        self.handle_input(servo::InputEvent::Touch(servo::TouchEvent::new(
            kind,
            servo::TouchId(finger as i32),
            servo::DevicePoint::new(x, y).into(),
            servo::TouchPointerType::Touch,
        )));
    }

    /// Take focus off the page's text field, as a closed keyboard does.
    pub fn dismiss_text_input(&self) {
        // Cleared now, or the keyboard rises again before the page's blur lands.
        if self.inner.ime_control.take().is_some() {
            self.handle_input(servo::InputEvent::Ime(servo::ImeEvent::Dismissed));
        }
    }

    /// Type `text` into the page, one key press per character; control
    /// characters are dropped.
    pub fn type_text(&self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            for down in [true, false] {
                self.handle_input(servo::InputEvent::Keyboard(
                    crate::event::sdl2_servo::char_keyboard_event(c, false, down),
                ));
            }
        }
    }

    pub fn handle_input(&self, event: servo::InputEvent) {
        let Some(tab) = self.inner.active_webview() else {
            return;
        };

        tab.notify_input_event(event.clone());

        if let servo::InputEvent::MouseButton(be) = event
            && be.action == servo::MouseButtonAction::Down
        {
            match be.button {
                servo::MouseButton::Back => _ = tab.go_back(1),
                servo::MouseButton::Forward => _ = tab.go_forward(1),
                _ => {}
            }
        }
    }

    /// Scroll the active page by a delta at `(x, y)`, both in web-view points.
    /// Positive `dy` reveals content lower on the page. This is the native
    /// compositor scroll (`InputEvent::Wheel` only fires the DOM event).
    pub fn scroll(&self, dx: f32, dy: f32, x: f32, y: f32) {
        let Some(tab) = self.inner.active_webview() else {
            return;
        };
        let (dx, dy) = self.page_px(dx, dy);
        let (x, y) = self.page_px(x, y);
        let delta = servo::Scroll::Delta(servo::DeviceVector2D::new(dx, dy).into());
        let point = servo::DevicePoint::new(x, y).into();
        tab.notify_scroll_event(delta, point);
    }
}
