//! The bar over every page: back, forward, the address, a star, the tabs and
//! the menu. The pointer presses them.

use super::App;
use super::painter::{Painter, Tex};
use super::screen::{glass, put};
use super::shapes;
use crate::browser::{HOME_URL, host_key};
use slot_ui::{Canvas, Draw};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Button {
    Back,
    Forward,
    Address,
    Reload,
    Star,
    Tabs,
    Menu,
}

pub(super) type Rect = [f32; 4];

pub(super) fn holds([x, y, w, h]: Rect, at: (f32, f32)) -> bool {
    (x..x + w).contains(&at.0) && (y..y + h).contains(&at.1)
}

/// Where the bar's parts are, in canvas units.
pub(super) struct Bar {
    pub h: f32,
    spots: [(Button, Rect); 7],
}

const EDGE: f32 = 6.0;
const GAP: f32 = 4.0;
/// How far the picture of a button is in from its edge.
const INSET: f32 = 8.0;

pub(super) const INK: [u8; 3] = [0xf4, 0xef, 0xe6];
const DARK: [u8; 3] = [0x18, 0x18, 0x1a];
/// What cannot be pressed now is this faint.
const FAINT: f32 = 0.32;

impl Bar {
    pub(super) fn of(canvas: Canvas) -> Self {
        let h = if canvas.h < 600.0 { 48.0 } else { 56.0 };
        let side = h - 2.0 * GAP;
        let button = |x: f32| [x, GAP, side, side];
        let right = |n: f32| button(canvas.w - EDGE - n * side - (n - 1.0) * GAP);
        let (forward, star) = (button(EDGE + side), right(3.0));
        let x = forward[0] + side + EDGE;
        let pill = [x, EDGE, star[0] - EDGE - x, h - 2.0 * EDGE];
        let reload = [pill[0] + pill[2] - pill[3], EDGE, pill[3], pill[3]];
        Self {
            h,
            // The one inside another comes first.
            spots: [
                (Button::Reload, reload),
                (Button::Back, button(EDGE)),
                (Button::Forward, forward),
                (Button::Address, pill),
                (Button::Star, star),
                (Button::Tabs, right(2.0)),
                (Button::Menu, right(1.0)),
            ],
        }
    }

    pub(super) fn at(&self, at: (f32, f32)) -> Option<Button> {
        let hit = self.spots.iter().find(|(_, rect)| holds(*rect, at));
        hit.map(|(button, _)| *button)
    }

    fn rect(&self, button: Button) -> Rect {
        let spot = self.spots.iter().find(|(b, _)| *b == button);
        spot.expect("every button has its place").1
    }
}

/// A box to type in or to read: its text, or `hint` while there is none.
pub(super) struct Entry<'a> {
    pub text: &'a [char],
    pub cursor: usize,
    pub hint: &'a str,
}

/// The lit box the keyboard types into.
pub(super) fn draw_entry(painter: &mut Painter, rect: Rect, entry: Entry, out: &mut Vec<Draw>) {
    let [x, y, w, h] = rect;
    let lit = painter.face(&format!("entry {w} {h}"), || {
        shapes::rounded(w, h, h / 2.0, [0xf0, 0xf0, 0xee, 0xff], None)
    });
    put(out, lit, x, y, 1.0);
    let px = (h * 0.45).round();
    let (left, room) = (x + h * 0.45, w - h * 0.9 - 4.0);
    let (seen, caret) = shapes::around(entry.text, entry.cursor, px, room);
    let (shown, alpha) = match entry.text.is_empty() {
        true => (shapes::fitted(entry.hint, px, room), 0.45),
        false => (seen, 1.0),
    };
    let text = painter.face(&format!("entry {px} {shown}"), || {
        shapes::line(&shown, px, DARK)
    });
    put(out, text, left, y + (h - text.2 as f32) / 2.0, alpha);
    out.push(Draw::Rect {
        x: (left + caret).round(),
        y: y + h * 0.22,
        w: 2.0,
        h: h * 0.56,
        colour: [0.16, 0.42, 0.86, 1.0],
    });
}

impl App {
    /// The bar's height now: none over a page that took the whole screen.
    pub(super) fn bar_h(&self, canvas: Canvas) -> f32 {
        match self.browser.is_fullscreen() {
            true => 0.0,
            false => Bar::of(canvas).h,
        }
    }

    pub(super) fn draw_bar(&mut self, canvas: Canvas, now: Instant, out: &mut Vec<Draw>) {
        if self.browser.is_fullscreen() {
            return;
        }
        let bar = Bar::of(canvas);
        let hovered = match self.keys.is_none() && self.pointer.shown {
            true => bar.at(self.pointer.at),
            false => None,
        };
        let (home, tabs) = (self.at_home(), self.browser.tab_count());
        let (back, forward) = self.browser.history_steps();
        let state = self.browser.state();
        // An address on its way in shows before its page does.
        let site = Some(state.site_url().to_string()).filter(|url| url != HOME_URL);
        let kept = !home && self.bookmarks.has(state.page_url());

        let painter = &mut self.painter;
        glass(painter, canvas, [0.0, 0.0, canvas.w, bar.h], out);

        for (button, on) in [
            (Button::Back, back),
            (Button::Forward, forward),
            (Button::Star, !home),
            (Button::Tabs, true),
            (Button::Menu, true),
        ] {
            let [x, y, side, _] = bar.rect(button);
            if hovered == Some(button) && on {
                put(out, lit_square(painter, side), x, y, 1.0);
            }
            let size = side - 2.0 * INSET;
            let picture = match button {
                Button::Back => icon(painter, shapes::BACK, size + 8.0),
                Button::Forward => icon(painter, shapes::FORWARD, size + 8.0),
                Button::Star if kept => icon(painter, shapes::STAR, size),
                Button::Star => icon(painter, shapes::STAR_OUTLINE, size),
                Button::Tabs => painter.face(&format!("tabs {size}"), || {
                    let ring = [INK[0], INK[1], INK[2], 0xff];
                    shapes::rounded(size - 4.0, size - 4.0, 6.0, [0; 4], Some((2.0, ring)))
                }),
                _ => icon(painter, shapes::MENU, size),
            };
            let alpha = if on { 1.0 } else { FAINT };
            centre(out, picture, [x, y, side, side], alpha);
            if button == Button::Tabs {
                let count = text(painter, &tabs.to_string(), 15.0);
                centre(out, count, [x, y, side, side], 1.0);
            }
        }

        let [x, y, w, h] = bar.rect(Button::Address);
        let hint = match &site {
            Some(url) => url.as_str(),
            None => "Search or enter address",
        };
        if let Some(keys) = self.keys.as_ref().filter(|k| k.for_address()) {
            let typed: Vec<char> = keys.board.text().chars().collect();
            let entry = Entry {
                text: &typed,
                cursor: keys.board.cursor(),
                hint,
            };
            draw_entry(painter, [x, y, w, h], entry, out);
        } else {
            let lit = matches!(hovered, Some(Button::Address | Button::Reload));
            let fill = if lit { 0x48 } else { 0x26 };
            let pill = painter.face(&format!("pill {w} {h} {fill}"), || {
                let rim = Some((1.0, [0xff, 0xff, 0xff, 0x30]));
                shapes::rounded(w, h, h / 2.0, [0xff, 0xff, 0xff, fill], rim)
            });
            put(out, pill, x, y, 1.0);
            let px = (h * 0.45).round();
            let label = match &site {
                Some(url) => host_key(url).unwrap_or_else(|| url.clone()),
                None => hint.to_string(),
            };
            let label = shapes::fitted(&label, px, w - 3.2 * h);
            let label = text(painter, &label, px);
            let mark = match &site {
                None => shapes::FIND,
                Some(url) if url.starts_with("https:") => shapes::LOCK,
                Some(_) => shapes::WEB,
            };
            let mark = icon(painter, mark, px);
            let alpha = if site.is_some() { 1.0 } else { 0.62 };
            let run = mark.1 as f32 + 6.0 + label.1 as f32;
            let left = x + (w - run) / 2.0;
            centre(out, mark, [left, y, mark.1 as f32, h], alpha * 0.8);
            let after = left + mark.1 as f32 + 6.0;
            put(out, label, after, y + (h - label.2 as f32) / 2.0, alpha);
            if site.is_some() {
                let rect = bar.rect(Button::Reload);
                if hovered == Some(Button::Reload) {
                    let round = painter.face(&format!("round {h}"), || {
                        shapes::rounded(h, h, h / 2.0, [0xff, 0xff, 0xff, 0x40], None)
                    });
                    put(out, round, rect[0], rect[1], 1.0);
                }
                centre(out, icon(painter, shapes::RELOAD, h * 0.56), rect, 0.9);
            }
        }

        // How far a load is nobody says, so the line slows as it nears the end.
        if let Some(since) = self.loading {
            let run = now.saturating_duration_since(since).as_secs_f32();
            out.push(Draw::Rect {
                x: 0.0,
                y: bar.h - 3.0,
                w: (canvas.w * (1.0 - 0.9 * (-run / 5.0).exp())).round(),
                h: 3.0,
                colour: [0.33, 0.62, 1.0, 1.0],
            });
        }
    }
}

pub(super) fn icon(painter: &mut Painter, what: char, size: f32) -> Tex {
    painter.face(&format!("icon {what} {size}"), || {
        shapes::icon(what, size, INK)
    })
}

pub(super) fn text(painter: &mut Painter, line: &str, px: f32) -> Tex {
    painter.face(&format!("line {px} {line}"), || shapes::line(line, px, INK))
}

fn lit_square(painter: &mut Painter, side: f32) -> Tex {
    painter.face(&format!("lit {side}"), || {
        shapes::rounded(side, side, 10.0, [0xff, 0xff, 0xff, 0x30], None)
    })
}

/// `tex` in the middle of `rect`.
pub(super) fn centre(out: &mut Vec<Draw>, tex: Tex, [x, y, w, h]: Rect, alpha: f32) {
    let (tw, th) = (tex.1 as f32, tex.2 as f32);
    put(out, tex, x + (w - tw) / 2.0, y + (h - th) / 2.0, alpha);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_the_bar_keep_clear_of_each_other_on_every_panel() {
        for (w, h) in [(720.0, 720.0), (720.0, 480.0), (720.0, 540.0)] {
            let bar = Bar::of(Canvas { w, h });
            let mut parts: Vec<Rect> = (bar.spots.iter())
                .filter(|(b, _)| *b != Button::Reload)
                .map(|(_, rect)| *rect)
                .collect();
            parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
            for pair in parts.windows(2) {
                assert!(pair[0][0] + pair[0][2] <= pair[1][0], "{pair:?}");
            }
            let last = parts.last().expect("parts");
            assert!(last[0] + last[2] <= w && last[1] + last[3] <= bar.h);
            assert!(bar.rect(Button::Address)[2] > w / 2.0);
        }
    }

    #[test]
    fn reload_is_pressed_inside_the_address() {
        let bar = Bar::of(Canvas { w: 720.0, h: 720.0 });
        let [x, y, w, h] = bar.rect(Button::Address);
        assert_eq!(bar.at((x + 20.0, y + h / 2.0)), Some(Button::Address));
        assert_eq!(bar.at((x + w - 10.0, y + h / 2.0)), Some(Button::Reload));
        assert_eq!(bar.at((x, bar.h + 1.0)), None);
    }
}
