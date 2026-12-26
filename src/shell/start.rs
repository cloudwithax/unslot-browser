//! The start page: the bookmarks as tiles, and the pages visited last under them.

use super::App;
use super::bar::{Rect, centre, holds, icon, text};
use super::painter::undo;
use super::screen::{draw_page_ground, draw_tape, put};
use super::shapes;
use crate::browser::host_key;
use crate::data::bookmarks::Bookmark;
use crate::data::history::Entry;
use slot_ui::{
    BOLT_PX, Canvas, Draw, GAUGE_H, Gauge, HINT_EDGE, Icon, Printed, UndoFace, draw_gauge,
    hint_face, icon_face, label_colour, text as type_, word_ink,
};

const COLUMNS: usize = 5;
/// How many of the last pages show.
const RECENT: usize = 8;
const HEAD_H: f32 = 48.0;
const ROW_H: f32 = 42.0;
const NAME_PX: f32 = 15.0;
const HEAD_PX: f32 = 20.0;

/// What a click on the start page opens, by its place in its store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Item {
    Site(usize),
    Page(usize),
}

/// Where everything is, down from the top of the page.
struct Plan {
    margin: f32,
    tile: f32,
    items: Vec<(Item, Rect)>,
    /// Where the heading over the last pages is, if there are any.
    recent: Option<f32>,
    height: f32,
}

fn plan(canvas: Canvas, sites: usize, pages: &[usize]) -> Plan {
    let short = canvas.h < 600.0;
    let margin = if short { 24.0 } else { 32.0 };
    let tile = if short { 72.0 } else { 88.0 };
    let (cell_w, cell_h) = ((canvas.w - 2.0 * margin) / COLUMNS as f32, tile + 40.0);
    let mut items: Vec<_> = (0..sites)
        .map(|i| {
            let (row, col) = ((i / COLUMNS) as f32, (i % COLUMNS) as f32);
            let (x, y) = (margin + col * cell_w, HEAD_H + row * cell_h);
            (Item::Site(i), [x, y, cell_w, cell_h])
        })
        .collect();
    // With none the space of a row says how to make one.
    let mut y = HEAD_H + sites.div_ceil(COLUMNS).max(1) as f32 * cell_h;
    let recent = (!pages.is_empty()).then_some(y);
    if recent.is_some() {
        y += HEAD_H;
        for page in pages {
            let rect = [margin, y, canvas.w - 2.0 * margin, ROW_H];
            items.push((Item::Page(*page), rect));
            y += ROW_H;
        }
    }
    Plan {
        margin,
        tile,
        items,
        recent,
        // Room under the last row for the hint and the tape.
        height: y + 44.0,
    }
}

/// The last pages that are no bookmarks, by their place in the history.
fn recent(history: &[Entry], sites: &[Bookmark]) -> Vec<usize> {
    let new = |e: &Entry| !sites.iter().any(|b| b.url == e.url);
    let pages = history.iter().enumerate().filter(|(_, e)| new(e));
    pages.map(|(i, _)| i).take(RECENT).collect()
}

fn title_of(entry: &Entry) -> String {
    match entry.title.is_empty() {
        true => host_key(&entry.url).unwrap_or_else(|| entry.url.clone()),
        false => entry.title.clone(),
    }
}

/// A site's tile: its colour, lit from above, and the first letter of its name.
fn tile_face(host: &str, name: &str, side: f32) -> UndoFace {
    let [r, g, b] = label_colour(host);
    let rim = Some((1.0, [0xff, 0xff, 0xff, 0x50]));
    let mut face = shapes::rounded(side, side, side * 0.23, [r, g, b, 0xff], rim);
    let n = face.w as usize;
    for (i, px) in face.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let shade = 1.08 - 0.36 * (i / n) as f32 / n as f32;
        for c in &mut px[..3] {
            *c = (f32::from(*c) * shade).min(255.0) as u8;
        }
    }
    let letter = name.chars().find(|c| c.is_alphanumeric());
    let letter: String = letter.into_iter().flat_map(char::to_uppercase).collect();
    let layout = type_::Layout {
        lines: vec![letter],
        px: side * 0.55,
        tracking: 0.0,
    };
    type_::draw_centred(&mut face.rgba, face.w, face.h, &layout, [0xff; 3]);
    face
}

impl App {
    fn start_plan(&self, canvas: Canvas) -> Plan {
        let sites = self.bookmarks.all();
        plan(canvas, sites.len(), &recent(self.history.entries(), sites))
    }

    /// What of the start page is under `at`.
    pub(super) fn start_item(&self, canvas: Canvas, at: (f32, f32)) -> Option<Item> {
        let at = (at.0, at.1 - self.bar_h(canvas) + self.start_scroll);
        let plan = self.start_plan(canvas);
        let hit = plan.items.iter().find(|(_, rect)| holds(*rect, at));
        hit.map(|(item, _)| *item)
    }

    pub(super) fn open_item(&mut self, item: Item) {
        let url = match item {
            Item::Site(i) => self.bookmarks.all().get(i).map(|b| b.url.clone()),
            Item::Page(i) => self.history.entries().get(i).map(|e| e.url.clone()),
        };
        if let Some(url) = url {
            self.load(&url);
        }
    }

    pub(super) fn scroll_start(&mut self, by: f32) {
        let canvas = super::canvas_of(&self.window);
        let room = canvas.h - self.bar_h(canvas);
        let end = (self.start_plan(canvas).height - room).max(0.0);
        let to = (self.start_scroll + by).clamp(0.0, end);
        self.dirty |= to != self.start_scroll;
        self.start_scroll = to;
    }

    pub(super) fn draw_start(&mut self, canvas: Canvas, out: &mut Vec<Draw>) {
        // What was taken off may have been all there was to scroll to.
        self.scroll_start(0.0);
        let plan = self.start_plan(canvas);
        let hovered = match self.pointer.shown && self.keys.is_none() {
            true => self.start_item(canvas, self.pointer.at),
            false => None,
        };
        let top = self.bar_h(canvas) - self.start_scroll;
        let painter = &mut self.painter;
        draw_page_ground(painter, canvas, out);

        let head = |painter: &mut _, label: &str, y: f32, out: &mut Vec<Draw>| {
            let face = text(painter, label, HEAD_PX);
            put(
                out,
                face,
                plan.margin + 6.0,
                y + (HEAD_H - face.2 as f32) / 2.0,
                1.0,
            );
        };
        head(painter, "BOOKMARKS", top, out);
        if let Some(y) = plan.recent {
            // The rows need a darker ground than the picture gives them.
            let rows = plan.items.iter().filter(|i| matches!(i.0, Item::Page(_)));
            let h = rows.count() as f32 * ROW_H;
            let w = canvas.w - 2.0 * plan.margin;
            let panel = painter.face(&format!("panel {w} {h}"), || {
                shapes::rounded(w, h, 12.0, [0x12, 0x12, 0x14, 0x9c], None)
            });
            put(out, panel, plan.margin, top + y + HEAD_H, 1.0);
            head(painter, "RECENTLY VISITED", top + y, out);
        }
        if self.bookmarks.all().is_empty() {
            let line = "Press the star in the bar to keep a site here.";
            let line = text(painter, line, 17.0);
            put(out, line, plan.margin + 6.0, top + HEAD_H + 8.0, 0.8);
        }

        for (item, [x, y, w, h]) in &plan.items {
            let (x, y, w, h) = (*x, top + y, *w, *h);
            if y > canvas.h || y + h < 0.0 {
                continue;
            }
            if hovered == Some(*item) {
                let face = painter.face(&format!("hover {w} {h}"), || {
                    shapes::rounded(w, h, 12.0, [0xff, 0xff, 0xff, 0x2c], None)
                });
                put(out, face, x, y, 1.0);
            }
            match item {
                Item::Site(i) => {
                    let site = &self.bookmarks.all()[*i];
                    let host = host_key(&site.url).unwrap_or_else(|| site.url.clone());
                    let name = match site.name.is_empty() {
                        true => &host,
                        false => &site.name,
                    };
                    let face = painter.face(&format!("tile {} {host} {name}", plan.tile), || {
                        tile_face(&host, name, plan.tile)
                    });
                    put(out, face, x + (w - plan.tile) / 2.0, y + 6.0, 1.0);
                    let name = shapes::fitted(name, NAME_PX, w - 12.0);
                    let name = text(painter, &name, NAME_PX);
                    let below = y + plan.tile + 6.0;
                    centre(out, name, [x, below, w, h - plan.tile - 6.0], 1.0);
                }
                Item::Page(i) => {
                    let entry = &self.history.entries()[*i];
                    let mark = icon(painter, shapes::WEB, 20.0);
                    centre(out, mark, [x + 6.0, y, 32.0, h], 0.6);
                    let host = host_key(&entry.url).unwrap_or_default();
                    let host = shapes::fitted(&host, NAME_PX, w * 0.3);
                    let host = text(painter, &host, NAME_PX);
                    let right = x + w - 14.0 - host.1 as f32;
                    let title = shapes::fitted(&title_of(entry), 17.0, right - x - 60.0);
                    let title = text(painter, &title, 17.0);
                    put(out, title, x + 44.0, y + (h - title.2 as f32) / 2.0, 1.0);
                    put(out, host, right, y + (h - host.2 as f32) / 2.0, 0.55);
                }
            }
        }

        // The clock and the battery, at the right of the first heading.
        let mut printed = |line: &str| {
            let face = painter.face(&format!("status {line}"), || {
                word_ink(line, super::bar::INK)
            });
            Printed::new(face.0, face.1)
        };
        let gauge = Gauge {
            battery: self.status.battery,
            percent: match self.status.battery {
                Some(battery) => printed(&format!("{}%", battery.percent)),
                None => Printed::default(),
            },
            display: Default::default(),
        };
        let clock = painter.face(&format!("status {}", self.status.clock), || {
            word_ink(&self.status.clock, super::bar::INK)
        });
        let bolt = painter.face("bolt", || {
            undo(icon_face(Icon::Charging, BOLT_PX, super::bar::INK))
        });
        let mut right = canvas.w - plan.margin - 6.0 - clock.1 as f32;
        put(
            out,
            clock,
            right,
            top + (HEAD_H - clock.2 as f32) / 2.0,
            1.0,
        );
        if gauge.battery.is_some() {
            right -= gauge.row_w() + 14.0;
            let y = top + (HEAD_H - GAUGE_H) / 2.0;
            draw_gauge(right, y, gauge, Some(bolt.0), super::bar::INK, out);
        }

        draw_tape(painter, canvas, out);
        if matches!(hovered, Some(Item::Site(_))) {
            let face = painter.face("hint remove", || hint_face("Y", "REMOVE"));
            let w = face.1 - HINT_EDGE;
            let x = canvas.w - plan.margin - w as f32;
            let y = canvas.h - 48.0;
            let back = painter.face("hint back", || {
                shapes::rounded(w as f32 + 24.0, 32.0, 16.0, [0x12, 0x12, 0x14, 0xc8], None)
            });
            put(out, back, x - 12.0, y - 4.0, 1.0);
            put(out, face, x, y, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_on_the_start_page_overlaps() {
        for (w, h) in [(720.0, 720.0), (720.0, 480.0), (720.0, 540.0)] {
            let plan = plan(Canvas { w, h }, 7, &[0, 3]);
            assert_eq!(plan.items.len(), 9);
            for (i, (_, a)) in plan.items.iter().enumerate() {
                assert!(a[0] >= 0.0 && a[0] + a[2] <= w + 0.01);
                assert!(a[1] + a[3] <= plan.height);
                for (_, b) in &plan.items[..i] {
                    let apart = a[0] + 0.01 >= b[0] + b[2]
                        || b[0] + 0.01 >= a[0] + a[2]
                        || a[1] + 0.01 >= b[1] + b[3];
                    assert!(apart, "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_bookmark_is_not_shown_twice() {
        let entry = |url: &str| Entry {
            url: url.into(),
            time: 0,
            title: String::new(),
        };
        let sites = [Bookmark {
            url: "https://a.test/".into(),
            name: "A".into(),
        }];
        let history = [entry("https://a.test/"), entry("https://b.test/")];
        assert_eq!(recent(&history, &sites), [1]);
        assert_eq!(title_of(&history[1]), "b.test");
    }
}
