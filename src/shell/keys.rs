//! The keyboard along the bottom. What it types goes into the bar's address,
//! into a page's field as it is typed, or into what a page's `prompt()` asks.

use super::bar::{Entry, draw_entry, text};
use super::painter::Painter;
use super::screen::{glass, put};
use super::{App, shapes};
use crate::browser::TextInput;
use crate::event::sdl2_servo::named_keyboard_event;
use keyboard_types::{Code, NamedKey};
use servo::{EmbedderControl, EmbedderControlId, InputMethodType, SimpleDialog};
use slot_input::Btn;
use slot_ui::{
    Canvas, Draw, HINT_EDGE, KeyLayout, Keyboard, TexId, Typed, UndoFace, hint_face, key_rect,
    keyboard_cap_faces,
};
use std::time::{Duration, Instant};

/// How long a field may be without the focus before its keyboard closes: a page
/// that rebuilds its field takes it away and gives it back.
const UNFOCUSED: Duration = Duration::from_millis(400);
const PAD: f32 = 7.0;
/// The room over the keys for what a page asks.
const ASK_H: f32 = 84.0;

/// What the keyboard's text is for.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Address,
    Field { search: bool, multiline: bool },
    Prompt(EmbedderControlId, String),
}

pub(super) struct Keys {
    pub board: Keyboard,
    target: Target,
    faces: Option<Faces>,
    /// Since when the page's field has not had the focus.
    unfocused: Option<Instant>,
}

/// The caps on the GPU, each plain and chosen, and what they were drawn for.
struct Faces {
    caps: Vec<Vec<[TexId; 2]>>,
    drawn: (bool, bool, f32),
}

impl Keys {
    fn new(board: Keyboard, target: Target) -> Self {
        Self {
            board,
            target,
            faces: None,
            unfocused: None,
        }
    }

    pub(super) fn for_address(&self) -> bool {
        self.target == Target::Address
    }

    fn height(&self, canvas: Canvas) -> f32 {
        let ask = match self.target {
            Target::Prompt(..) => ASK_H,
            _ => 0.0,
        };
        self.board.rows().len() as f32 * pitch(canvas) + 2.0 * PAD + ask
    }

    fn draw(&mut self, canvas: Canvas, painter: &mut Painter, out: &mut Vec<Draw>) {
        let h = self.height(canvas);
        let top = canvas.h - h;
        glass(painter, canvas, [0.0, top, canvas.w, h], out);
        let board = &self.board;
        let mut y = top + PAD;
        if let Target::Prompt(_, message) = &self.target {
            let room = canvas.w - 48.0;
            let message = text(painter, &shapes::fitted(message, 17.0, room), 17.0);
            put(out, message, 24.0, y, 1.0);
            let typed: Vec<char> = board.text().chars().collect();
            let entry = Entry {
                text: &typed,
                cursor: board.cursor(),
                hint: "",
            };
            draw_entry(painter, [24.0, y + 32.0, room, 40.0], entry, out);
            y += ASK_H;
        }
        let want = (board.shift(), board.symbols(), canvas.w);
        if self.faces.as_ref().is_none_or(|f| f.drawn != want) {
            free(self.faces.take(), painter);
            let caps = keyboard_cap_faces(board, canvas);
            let mut keep = |cap: &[UndoFace; 2]| [painter.keep(&cap[0]), painter.keep(&cap[1])];
            let caps = (caps.iter())
                .map(|row| row.iter().map(&mut keep).collect())
                .collect();
            self.faces = Some(Faces { caps, drawn: want });
        }
        for (r, row) in self.faces.iter().flat_map(|f| f.caps.iter().enumerate()) {
            for (c, pair) in row.iter().enumerate() {
                let chosen = (r, c) == (board.row(), board.col());
                let [x, _, w, h] = key_rect(canvas, board.layout(), r, c);
                let tex = (pair[usize::from(chosen)], w as u32, h as u32);
                put(out, tex, x, y + r as f32 * pitch(canvas), 1.0);
            }
        }
        // Beside the space bar, which leaves the last row's ends free.
        let cancel = painter.face("hint close", || hint_face("Y", "CLOSE"));
        let go = painter.face("hint go", || hint_face("START", "GO"));
        let y = canvas.h - PAD - pitch(canvas) + (44.0 - cancel.2 as f32) / 2.0;
        put(out, cancel, 24.0, y, 1.0);
        let right = canvas.w - 24.0 - (go.1 - HINT_EDGE) as f32;
        put(out, go, right, y, 1.0);
    }
}

/// From one row of keys to the next: closer where the panel is short.
fn pitch(canvas: Canvas) -> f32 {
    if canvas.h < 600.0 { 47.0 } else { 50.0 }
}

fn free(faces: Option<Faces>, painter: &mut Painter) {
    for tex in faces.into_iter().flat_map(|f| f.caps).flatten().flatten() {
        painter.free(tex);
    }
}

/// How far up the page moves so that a field from `top` to `bottom`, both down
/// from the top of the page, shows in the `room` the keyboard leaves.
fn lift((top, bottom): (f32, f32), room: f32) -> f32 {
    (bottom + 12.0 - room).min(top - 8.0).max(0.0)
}

impl App {
    fn open_keys(&mut self, keys: Keys) {
        self.close_keys();
        self.let_go();
        self.repeat.swallow(self.held(), Instant::now());
        self.keys = Some(keys);
        self.dirty = true;
    }

    pub(super) fn close_keys(&mut self) {
        if let Some(keys) = self.keys.take() {
            free(keys.faces, &mut self.painter);
            self.dirty = true;
        }
    }

    pub(super) fn edit_address(&mut self) {
        let board = Keyboard::new(KeyLayout::General, "", None, "");
        self.open_keys(Keys::new(board, Target::Address));
    }

    /// Put the keyboard away without what it was opened for.
    pub(super) fn leave_keys(&mut self) {
        let target = self.keys.as_ref().map(|k| k.target.clone());
        self.close_keys();
        match target {
            Some(Target::Field { .. }) => self.browser.dismiss_text_input(),
            Some(Target::Prompt(..)) => self.prompt.cancel(),
            _ => {}
        }
    }

    pub(super) fn press_keys(&mut self, btn: Btn) {
        // The board's own help is a screen for a keyboard that fills one.
        let btn = if btn == Btn::Menu { Btn::Y } else { btn };
        let Some(keys) = &mut self.keys else {
            return;
        };
        if let Target::Field { search, multiline } = keys.target {
            return self.press_field(btn, search, multiline);
        }
        match keys.board.press(btn) {
            Typed::Done(text) => {
                let target = keys.target.clone();
                self.close_keys();
                match target {
                    Target::Prompt(..) => {
                        *self.prompt.input_mut() = text;
                        self.prompt.set_selected(0);
                        self.prompt.activate();
                    }
                    _ if text.trim().is_empty() => {}
                    _ => self.load(text.trim()),
                }
            }
            Typed::Cancelled => self.leave_keys(),
            _ => {}
        }
    }

    /// A button over a page's field, which gets each key as it is typed. The
    /// board's own text only tells what a press typed.
    fn press_field(&mut self, btn: Btn, search: bool, multiline: bool) {
        let Some(Keys { board, .. }) = &mut self.keys else {
            return;
        };
        let had = board.text().chars().count();
        let erases = btn == Btn::B || (btn == Btn::A && board.on_delete());
        let did = board.press(btn);
        let text: Vec<char> = board.text().chars().collect();
        if text.len() > had {
            let typed = text[board.cursor() - 1];
            return self.browser.type_text(typed.encode_utf8(&mut [0; 4]));
        }
        match (did, btn) {
            (Typed::Done(_), Btn::A) if multiline => self.tap(NamedKey::Enter, Code::Enter),
            (Typed::Done(_), _) => {
                // The key is done with this field, START with the form.
                if !multiline && (search || btn == Btn::Start) {
                    self.tap(NamedKey::Enter, Code::Enter);
                }
                self.leave_keys();
            }
            (Typed::Cancelled, _) => self.leave_keys(),
            _ if erases => self.tap(NamedKey::Backspace, Code::Backspace),
            (_, Btn::L1) => self.tap(NamedKey::ArrowLeft, Code::ArrowLeft),
            (_, Btn::R1) => self.tap(NamedKey::ArrowRight, Code::ArrowRight),
            _ => {}
        }
    }

    fn tap(&self, key: NamedKey, code: Code) {
        for down in [true, false] {
            let event = named_keyboard_event(key, code, down);
            self.browser
                .handle_input(servo::InputEvent::Keyboard(event));
        }
    }

    // --- a page's fields ---

    /// Open the keyboard on a field the user stepped into, and close it once
    /// the page takes the focus away.
    pub(super) fn sync_field(&mut self) {
        let clear = self.screens.is_empty()
            && !self.prompt.visible()
            && !self.at_home()
            && !self.keys.as_ref().is_some_and(Keys::for_address);
        if let Some(field) = self.browser.take_text_input() {
            self.refocus = None;
            if clear {
                self.open_field(field);
            }
        } else if self.refocus.is_some_and(|at| Instant::now() >= at) {
            self.refocus = None;
            if clear
                && self.browser.text_input_focused()
                && let Some(field) = self.field.clone()
            {
                self.open_field(field);
            }
        }
        let focused = self.browser.text_input_focused();
        if let Some(keys) = &mut self.keys
            && matches!(keys.target, Target::Field { .. })
        {
            match focused {
                true => keys.unfocused = None,
                false => {
                    let since = *keys.unfocused.get_or_insert_with(Instant::now);
                    if since.elapsed() >= UNFOCUSED {
                        self.close_keys();
                    }
                }
            }
        }
    }

    /// Whether the keyboard is about to close on a field that lost the focus.
    pub(super) fn losing_field(&self) -> bool {
        self.keys.as_ref().is_some_and(|k| k.unfocused.is_some())
    }

    fn open_field(&mut self, field: TextInput) {
        let layout = match field.kind {
            InputMethodType::Number | InputMethodType::Tel => KeyLayout::Numeric,
            _ => KeyLayout::General,
        };
        let target = Target::Field {
            search: matches!(field.kind, InputMethodType::Search),
            multiline: field.multiline,
        };
        let board = Keyboard::new(layout, "", None, &field.text);
        self.field = Some(field);
        self.open_keys(Keys::new(board, target));
    }

    /// How far up the page is moved to show the field typed into.
    pub(super) fn page_lift(&self, canvas: Canvas) -> f32 {
        let (Some(keys), Some(field)) = (&self.keys, &self.field) else {
            return 0.0;
        };
        if !matches!(keys.target, Target::Field { .. }) {
            return 0.0;
        }
        let k = 1.0 / self.points(canvas);
        let room = canvas.h - self.bar_h(canvas) - keys.height(canvas);
        lift((field.span.0 * k, field.span.1 * k), room)
    }

    /// A page's `prompt()` is the keyboard itself: open it for the one asked,
    /// and put it away once the page takes the question back.
    pub(super) fn sync_prompt_keys(&mut self) {
        let asked = match self.prompt.front() {
            Some(control @ EmbedderControl::SimpleDialog(SimpleDialog::Prompt(dialog))) => {
                Some((control.id(), dialog.message().to_string()))
            }
            _ => None,
        };
        let open = match self.keys.as_ref().map(|k| &k.target) {
            Some(Target::Prompt(id, _)) => Some(*id),
            _ => None,
        };
        if open == asked.as_ref().map(|(id, _)| *id) {
            return;
        }
        self.close_keys();
        if let Some((id, message)) = asked {
            let text = self.prompt.input_mut().clone();
            let board = Keyboard::new(KeyLayout::General, "", None, &text);
            self.open_keys(Keys::new(board, Target::Prompt(id, message)));
        }
    }

    pub(super) fn draw_keys(&mut self, canvas: Canvas, out: &mut Vec<Draw>) {
        if let Some(keys) = &mut self.keys {
            keys.draw(canvas, &mut self.painter, out);
        }
    }

    /// Where the keyboard, or without one the panel, ends the page.
    pub(super) fn floor(&self, canvas: Canvas) -> f32 {
        canvas.h - self.keys.as_ref().map_or(0.0, |k| k.height(canvas))
    }
}

#[cfg(test)]
mod tests {
    use super::super::bar::Bar;
    use super::*;

    #[test]
    fn the_page_is_lifted_only_as_far_as_its_field_needs() {
        assert_eq!(lift((40.0, 80.0), 200.0), 0.0);
        assert_eq!(lift((300.0, 340.0), 200.0), 152.0);
        // A field taller than the room shows from its top.
        assert_eq!(lift((100.0, 600.0), 200.0), 92.0);
    }

    #[test]
    fn the_keyboard_leaves_a_third_of_the_panel_to_the_page() {
        for (w, h) in [(720.0, 720.0), (720.0, 480.0), (720.0, 540.0)] {
            let canvas = Canvas { w, h };
            let board = Keyboard::new(KeyLayout::General, "", None, "");
            let keys = Keys::new(board, Target::Address);
            let left = h - Bar::of(canvas).h - keys.height(canvas);
            assert!(left >= h / 3.0, "{left} of {h}");
        }
    }
}
