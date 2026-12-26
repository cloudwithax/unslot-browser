//! What fills the panel over a page: menus, lists and the page's own dialogs. What each
//! draws, and what each button does there.

use super::App;
use super::bar::Rect;
use super::painter::{Painter, Tex};
use super::prompt::{SelectRow, select_rows};
use super::shapes;
use crate::browser::{ABOUT_URL, BrowserCommand, HOME_URL, TabMode, host_key};
use crate::config::AppConfig;
use crate::data::clock;
use crate::data::downloads::{State, file_url, format_progress, format_size};
use servo::{EmbedderControl, SimpleDialog};
use slot_input::Btn;
use slot_ui::{
    ButtonLegend, Canvas, Draw, HINT_EDGE, Legend, ListPage, ListRow, MENU_PAD, MOUTH_H,
    QUICK_EDGE, QUICK_LABEL_X, QUICK_PITCH, QUICK_ROWS_MAX, TEXT_LINES, TexId, TextPage, UndoFace,
    draw_dev_tape, draw_empty_slot, draw_ground, draw_menu_ground, footer_ink, quick_caret_face,
    quick_legend_faces, quick_pointer_face, value_face, word_ink, wrap_text,
};
use std::time::Instant;

/// The pointer speeds the settings step through, in points a second.
const SPEEDS: [u32; 5] = [300, 450, 600, 900, 1300];

/// `slot-ui` keeps these to itself: the quick menu's spacing.
const POINTER_GAP: f32 = 14.0;
const POINTER_BLEED: f32 = 4.0;
const CARET_GAP: f32 = 14.0;
const ROW_DROP: f32 = 4.0;
const LEGEND_Y: f32 = 427.0;

/// The most characters a note at the bottom has room for.
const NOTE_MAX: usize = 48;

const ABOUT: &str = "unslot's own web browser. It is a modified version, \
    based on retsurf, and not the original.\n\n\
    Copyright (C) 2025-2026 Maxim Gorin (mxmgorin)\n\n\
    Pages are drawn by the Servo engine.\n\n\
    Free software under the GNU General Public License, version 3 or later, \
    with no warranty.";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MenuKind {
    Page,
    Home,
    More,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ListKind {
    Tabs,
    History,
    Downloads,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Setting {
    Search,
    Pointer,
    Pages,
    Ads,
    Images,
    Sites,
    Tabs,
}

/// What a row or an answer does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Home,
    Menu(MenuKind),
    List(ListKind),
    Bookmark,
    Reader,
    Zoom,
    Set(Setting),
    About,
    AskClear,
    Clear,
    Forget(String),
    Quit,
}

pub(super) enum Screen {
    Menu {
        kind: MenuKind,
        cursor: usize,
    },
    List {
        kind: ListKind,
        cursor: usize,
    },
    About,
    Confirm {
        title: String,
        text: String,
        act: Act,
    },
}

struct Row {
    label: &'static str,
    value: String,
    act: Act,
    /// Left and right change it.
    steps: bool,
}

fn row(label: &'static str, value: impl Into<String>, act: Act) -> Row {
    let steps = matches!(act, Act::Bookmark | Act::Reader | Act::Zoom | Act::Set(_));
    Row {
        label,
        value: value.into(),
        act,
        steps,
    }
}

fn wants_mobile(config: &AppConfig) -> bool {
    config.browser.user_agent == "mobile"
}

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// The ground of the start page: lighter than a menu's, and as calm.
pub(super) fn draw_page_ground(painter: &mut Painter, canvas: Canvas, out: &mut Vec<Draw>) {
    let ground = menu_ground(painter);
    draw_ground(canvas, Some(ground), out);
    let (w, h) = (canvas.w, canvas.h);
    out.push(Draw::Rect {
        x: 0.0,
        y: 0.0,
        w,
        h,
        colour: [0.0, 0.0, 0.0, 0.12],
    });
}

fn menu_ground(painter: &mut Painter) -> TexId {
    painter
        .face("blur", || ground_face(slot_ui::blur_background()))
        .0
}

fn ground_face(rgba: Option<&'static [u8]>) -> UndoFace {
    match rgba {
        Some(rgba) => UndoFace {
            rgba: rgba.to_vec(),
            w: slot_ui::OUT_W,
            h: slot_ui::OUT_H,
        },
        None => UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        },
    }
}

/// `text` cut to `max` characters.
fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// `lines` with room between them and the title.
fn spaced(lines: impl IntoIterator<Item = String>) -> Vec<String> {
    [String::new()].into_iter().chain(lines).collect()
}

fn step_speed(speed: u32, delta: i32) -> u32 {
    let nearest = (0..SPEEDS.len())
        .min_by_key(|&i| SPEEDS[i].abs_diff(speed))
        .unwrap_or(0);
    SPEEDS[(nearest as i32 + delta).rem_euclid(SPEEDS.len() as i32) as usize]
}

/// How long ago `then` was, as a list says it.
fn ago(then: u64, now: u64) -> String {
    match now.saturating_sub(then) / 60 {
        0 => "Now".into(),
        m @ 1..60 => format!("{m} min"),
        m @ 60..1440 => format!("{} h", m / 60),
        m => format!("{} d", m / 1440),
    }
}

impl App {
    // --- what the buttons do ---

    pub(super) fn act(&mut self, act: Act) {
        match act {
            Act::Home => {
                self.close_all();
                self.execute(BrowserCommand::Home);
            }
            Act::Menu(kind) => self.open_menu(kind),
            Act::List(kind) => {
                let cursor = match kind {
                    ListKind::Tabs => self
                        .browser
                        .tabs()
                        .iter()
                        .position(|t| t.active)
                        .unwrap_or(0),
                    _ => 0,
                };
                self.screens.push(Screen::List { kind, cursor });
            }
            Act::Bookmark => self.toggle_bookmark(),
            Act::Reader => {
                self.close_all();
                self.execute(BrowserCommand::Reader);
            }
            Act::Zoom | Act::Set(_) => self.step(&act, 1),
            Act::About => self.screens.push(Screen::About),
            Act::AskClear => self.screens.push(Screen::Confirm {
                title: "Clear data".into(),
                text: "Clear the history, the cookies and everything else sites have kept? \
                       You will be signed out everywhere."
                    .into(),
                act: Act::Clear,
            }),
            Act::Clear => {
                self.browser.clear_site_data();
                self.history.clear();
                self.toast("Data cleared");
            }
            Act::Forget(url) => {
                if self.bookmarks.has(&url) {
                    self.bookmarks.toggle(&url, "");
                }
            }
            Act::Quit => self.shutdown(),
        }
    }

    /// Change the row that does `act` by one, up or down.
    fn step(&mut self, act: &Act, delta: i32) {
        let setting = match act {
            Act::Bookmark => return self.toggle_bookmark(),
            Act::Reader => return self.act(Act::Reader),
            Act::Zoom => return self.execute(BrowserCommand::Zoom(delta)),
            Act::Set(setting) => *setting,
            _ => return,
        };
        let config = &mut self.config;
        match setting {
            Setting::Search => {
                let count = config.browser.search_engines.len() as i32;
                if let Some(at) = config.browser.search_index() {
                    let next = (at as i32 + delta).rem_euclid(count);
                    config.browser.use_search_engine(next as usize);
                }
            }
            Setting::Pointer => {
                config.controls.cursor_speed =
                    step_speed(config.controls.cursor_speed as u32, delta) as _;
            }
            Setting::Pages => config.browser.page_theme = config.browser.page_theme.step(delta),
            Setting::Ads => config.adblock.enabled ^= true,
            Setting::Images => config.data_saving.block_images ^= true,
            Setting::Sites => {
                let to = if wants_mobile(config) {
                    "desktop"
                } else {
                    "mobile"
                };
                config.browser.user_agent = to.into();
            }
            Setting::Tabs => config.browser.restore_tabs ^= true,
        }
        self.browser.apply_config(&self.config);
        self.config_dirty = true;
    }

    fn rows(&self, kind: MenuKind) -> Vec<Row> {
        let config = &self.config;
        let tabs = self.browser.tab_count().to_string();
        match kind {
            MenuKind::Page => {
                let state = self.browser.state();
                let zoom = self
                    .browser
                    .zoom_chip()
                    .unwrap_or_else(|| (config.browser.page_zoom * 100.0).round() as u16);
                vec![
                    row("Home", "", Act::Home),
                    row("Tabs", tabs, Act::List(ListKind::Tabs)),
                    row(
                        "Bookmark",
                        on_off(self.bookmarks.has(state.page_url())),
                        Act::Bookmark,
                    ),
                    row(
                        "Reader",
                        on_off(self.browser.mode() == TabMode::Reader),
                        Act::Reader,
                    ),
                    row("Zoom", format!("{zoom}%"), Act::Zoom),
                    row("More", "", Act::Menu(MenuKind::More)),
                ]
            }
            MenuKind::Home => vec![
                row("Tabs", tabs, Act::List(ListKind::Tabs)),
                row("History", "", Act::List(ListKind::History)),
                row("Downloads", "", Act::List(ListKind::Downloads)),
                row("Settings", "", Act::Menu(MenuKind::Settings)),
                row("About", "", Act::About),
                row("Quit", "", Act::Quit),
            ],
            MenuKind::More => vec![
                row("History", "", Act::List(ListKind::History)),
                row("Downloads", "", Act::List(ListKind::Downloads)),
                row("Settings", "", Act::Menu(MenuKind::Settings)),
                row("About", "", Act::About),
                row("Quit", "", Act::Quit),
            ],
            MenuKind::Settings => {
                let engine = config
                    .browser
                    .search_index()
                    .map_or("", |i| &config.browser.search_engines[i].name);
                let speed = step_speed(config.controls.cursor_speed as u32, 0);
                let level = SPEEDS.iter().position(|&s| s == speed).unwrap_or(0) + 1;
                vec![
                    row("Search", engine, Act::Set(Setting::Search)),
                    row(
                        "Pointer speed",
                        level.to_string(),
                        Act::Set(Setting::Pointer),
                    ),
                    row(
                        "Pages",
                        config.browser.page_theme.label(),
                        Act::Set(Setting::Pages),
                    ),
                    row(
                        "Block ads",
                        on_off(config.adblock.enabled),
                        Act::Set(Setting::Ads),
                    ),
                    row(
                        "Images",
                        on_off(!config.data_saving.block_images),
                        Act::Set(Setting::Images),
                    ),
                    row(
                        "Sites",
                        if wants_mobile(config) {
                            "Mobile"
                        } else {
                            "Desktop"
                        },
                        Act::Set(Setting::Sites),
                    ),
                    row(
                        "Reopen tabs",
                        on_off(config.browser.restore_tabs),
                        Act::Set(Setting::Tabs),
                    ),
                    row("Clear data", "", Act::AskClear),
                ]
            }
        }
    }

    pub(super) fn press_screen(&mut self, btn: Btn) {
        // A page's dialog comes before whatever else is open.
        if self.prompt.visible() && !self.prompt.has_text_field() {
            return self.press_prompt(btn);
        }
        match self.screens.last_mut() {
            Some(Screen::Menu { kind, cursor }) => {
                let (kind, at) = (*kind, *cursor);
                let rows = self.rows(kind);
                match btn {
                    Btn::Up | Btn::Down => {
                        let delta = if btn == Btn::Up { rows.len() - 1 } else { 1 };
                        if let Some(Screen::Menu { cursor, .. }) = self.screens.last_mut() {
                            *cursor = (at + delta) % rows.len();
                        }
                    }
                    Btn::Left | Btn::Right if rows[at].steps => {
                        self.step(&rows[at].act, if btn == Btn::Left { -1 } else { 1 });
                    }
                    Btn::A => self.act(rows[at].act.clone()),
                    Btn::B => self.close(),
                    Btn::Menu | Btn::Start => self.close_all(),
                    _ => {}
                }
            }
            Some(Screen::List { kind, cursor }) => {
                let (kind, at) = (*kind, *cursor);
                self.press_list(kind, at, btn);
            }
            Some(Screen::About) => match btn {
                Btn::A => {
                    self.close_all();
                    self.browser.load_page(ABOUT_URL);
                }
                Btn::B => self.close(),
                Btn::Menu | Btn::Start => self.close_all(),
                _ => {}
            },
            Some(Screen::Confirm { act, .. }) => match btn {
                Btn::A => {
                    let act = act.clone();
                    self.close();
                    self.act(act);
                }
                Btn::B | Btn::Menu | Btn::Start => self.close(),
                _ => {}
            },
            None => {}
        }
    }

    fn list_len(&self, kind: ListKind) -> usize {
        match kind {
            // The last row opens a new one.
            ListKind::Tabs => self.browser.tab_count() + 1,
            ListKind::History => self.history.entries().len(),
            ListKind::Downloads => self.downloads.items().len(),
        }
    }

    fn press_list(&mut self, kind: ListKind, at: usize, btn: Btn) {
        let len = self.list_len(kind);
        let at = at.min(len.saturating_sub(1));
        let mut to = at;
        match btn {
            Btn::Up if len > 0 => to = (at + len - 1) % len,
            Btn::Down if len > 0 => to = (at + 1) % len,
            Btn::Left | Btn::L1 => to = at.saturating_sub(slot_ui::LIST_ROWS),
            Btn::Right | Btn::R1 => to = (at + slot_ui::LIST_ROWS).min(len.saturating_sub(1)),
            Btn::B => return self.close(),
            Btn::Menu | Btn::Start => return self.close_all(),
            Btn::A => return self.open_row(kind, at),
            Btn::X => match kind {
                ListKind::Tabs if at + 1 < len => self.browser.close_tab(at, HOME_URL),
                ListKind::Tabs => {}
                ListKind::History => self.history.remove(at),
                ListKind::Downloads => self.downloads.remove(at),
            },
            _ => return,
        }
        let last = self.list_len(kind).saturating_sub(1);
        if let Some(Screen::List { cursor, .. }) = self.screens.last_mut() {
            *cursor = to.min(last);
        }
    }

    fn open_row(&mut self, kind: ListKind, at: usize) {
        match kind {
            ListKind::Tabs => {
                self.close_all();
                if at < self.browser.tab_count() {
                    self.browser.switch_to(at);
                } else {
                    self.browser.open_tab(HOME_URL);
                }
            }
            ListKind::History => {
                if let Some(entry) = self.history.entries().get(at) {
                    let url = entry.url.clone();
                    self.close_all();
                    self.browser.load_page(&url);
                }
            }
            ListKind::Downloads => {
                if let Some(url) = self.downloads.failed_url(at).map(str::to_string) {
                    self.browser.download(&url);
                } else if let Some(url) = self.downloads.saved_path(at).and_then(file_url) {
                    self.close_all();
                    self.browser.load_page(&url);
                }
            }
        }
    }

    fn press_prompt(&mut self, btn: Btn) {
        let select = matches!(self.prompt.front(), Some(EmbedderControl::SelectElement(_)));
        match btn {
            Btn::Up if select => self.prompt.move_sel(0, -1),
            Btn::Down if select => self.prompt.move_sel(0, 1),
            Btn::Left | Btn::L1 if select => {
                (0..slot_ui::LIST_ROWS).for_each(|_| self.prompt.move_sel(0, -1))
            }
            Btn::Right | Btn::R1 if select => {
                (0..slot_ui::LIST_ROWS).for_each(|_| self.prompt.move_sel(0, 1))
            }
            // How far the text goes is known where it is drawn.
            Btn::Up => self.prompt_scroll = self.prompt_scroll.saturating_sub(1),
            Btn::Down => self.prompt_scroll += 1,
            Btn::A => {
                self.prompt.activate();
                self.prompt_scroll = 0;
            }
            Btn::B => {
                self.prompt.cancel();
                self.prompt_scroll = 0;
            }
            _ => {}
        }
    }

    fn close(&mut self) {
        self.screens.pop();
        self.dirty = true;
    }

    fn close_all(&mut self) {
        self.screens.clear();
        self.dirty = true;
    }

    // --- what it looks like ---

    /// The frame, all but the page.
    pub(super) fn build(&mut self, canvas: Canvas, now: Instant, out: &mut Vec<Draw>) {
        if self.prompt.visible() && !self.prompt.has_text_field() {
            self.draw_prompt(canvas, out);
        } else if let Some(screen) = self.screens.last() {
            match screen {
                Screen::Menu { kind, cursor } => {
                    let rows = self.rows(*kind);
                    let cursor = *cursor;
                    draw_menu(&mut self.painter, canvas, &rows, cursor, out);
                }
                Screen::List { kind, cursor } => {
                    let page = self.list_page(*kind, *cursor);
                    draw_list(&mut self.painter, canvas, &page, out);
                }
                Screen::About => {
                    let page = TextPage {
                        title: "unslot browser".into(),
                        status: format!("Version {}", env!("CARGO_PKG_VERSION")),
                        lines: spaced(wrap_text(ABOUT)),
                        legends: vec![
                            Legend::new(ButtonLegend::B, "Back"),
                            Legend::new(ButtonLegend::A, "Read more"),
                        ],
                    };
                    draw_text(&mut self.painter, canvas, &page, out);
                }
                Screen::Confirm { title, text, .. } => {
                    let page = TextPage {
                        title: title.clone(),
                        status: String::new(),
                        lines: spaced(wrap_text(text)),
                        legends: vec![
                            Legend::new(ButtonLegend::B, "Cancel"),
                            Legend::new(ButtonLegend::A, "OK"),
                        ],
                    };
                    draw_text(&mut self.painter, canvas, &page, out);
                }
            }
        } else {
            if self.at_home() {
                self.draw_start(canvas, out);
            }
            self.draw_bar(canvas, now, out);
            self.draw_keys(canvas, out);
            if self.keys.is_none() {
                self.draw_pointer(out);
            }
        }
        self.draw_note(canvas, out);
    }

    fn draw_pointer(&mut self, out: &mut Vec<Draw>) {
        if !self.pointer.shown {
            return;
        }
        let (art, key, tip) = match self.pointer.over_link {
            true => (HAND, "hand", (5, 0)),
            false => (ARROW, "arrow", (0, 0)),
        };
        let tex = self.painter.face(key, || art_face(art));
        let (x, y) = self.pointer.at;
        let tip = (tip.0 * ART_SCALE, tip.1 * ART_SCALE);
        put(out, tex, x - tip.0 as f32, y - tip.1 as f32, 1.0);
    }

    /// A line at the bottom: what just happened.
    fn draw_note(&mut self, canvas: Canvas, out: &mut Vec<Draw>) {
        let Some((text, _)) = &self.toast else {
            return;
        };
        let text = cut(text, NOTE_MAX);
        let face = self
            .painter
            .face(&format!("note {text}"), || word_ink(&text, NOTE_INK));
        let (w, h) = (face.1 as f32 + 32.0, face.2 as f32 + 12.0);
        let back = self.painter.face(&format!("note back {w} {h}"), || {
            shapes::rounded(w, h, h / 2.0, [0x12, 0x12, 0x14, 0xe0], None)
        });
        let (x, y) = (canvas.centred(w), self.floor(canvas) - h - 14.0);
        put(out, back, x, y, 1.0);
        put(out, face, x + 16.0, y + 6.0, 1.0);
    }

    fn list_page(&self, kind: ListKind, cursor: usize) -> ListPage {
        let plain = |label: String, detail: String| ListRow {
            label,
            detail,
            bars: None,
            icon: None,
        };
        let now = clock::now_unix();
        let (title, empty, verbs) = match kind {
            ListKind::Tabs => ("Tabs", "", ("Open", "Close")),
            ListKind::History => ("History", "Nothing here yet", ("Open", "Remove")),
            ListKind::Downloads => ("Downloads", "Nothing here yet", ("Open", "Remove")),
        };
        let rows: Vec<ListRow> = match kind {
            ListKind::Tabs => {
                let tabs = self.browser.tabs();
                let named = tabs.into_iter().map(|t| {
                    let label = match t.url == HOME_URL {
                        true => "Home".to_string(),
                        false => t.title,
                    };
                    plain(
                        label,
                        if t.active {
                            "Open".into()
                        } else {
                            String::new()
                        },
                    )
                });
                named
                    .chain([plain("New tab".into(), String::new())])
                    .collect()
            }
            ListKind::History => self
                .history
                .entries()
                .iter()
                .map(|e| {
                    let label = match e.title.is_empty() {
                        true => host_key(&e.url).unwrap_or_else(|| e.url.clone()),
                        false => e.title.clone(),
                    };
                    plain(label, ago(e.time, now))
                })
                .collect(),
            ListKind::Downloads => self
                .downloads
                .items()
                .iter()
                .map(|d| {
                    let detail = match &d.state {
                        State::Active => format_progress(d.received, d.total),
                        State::Done => format_size(d.received),
                        State::Failed(_) => "Failed".into(),
                    };
                    plain(d.filename.clone(), detail)
                })
                .collect(),
        };
        let cursor = cursor.min(rows.len().saturating_sub(1));
        let mut legends = vec![Legend::new(ButtonLegend::B, "Back")];
        let mut status = String::new();
        if rows.is_empty() {
            status = empty.into();
        } else {
            let mut open = verbs.0;
            if kind == ListKind::Downloads {
                match &self.downloads.items()[cursor].state {
                    State::Failed(why) => {
                        status = cut(why, 60);
                        open = "Try again";
                    }
                    State::Active => open = "",
                    State::Done => {}
                }
            }
            if !open.is_empty() {
                legends.push(Legend::new(ButtonLegend::A, open));
            }
            if kind != ListKind::Tabs || cursor + 1 < rows.len() {
                legends.push(Legend::new(ButtonLegend::X, verbs.1));
            }
        }
        ListPage {
            title: title.into(),
            status,
            rows,
            cursor,
            legends,
        }
    }

    fn draw_prompt(&mut self, canvas: Canvas, out: &mut Vec<Draw>) {
        match self.prompt.front() {
            Some(EmbedderControl::SelectElement(select)) => {
                let multiple = select.allow_select_multiple();
                let at = self.prompt.selected_slot();
                let (mut rows, mut cursor, mut slots) = (Vec::new(), 0, 0);
                for entry in select_rows(select) {
                    let (label, detail) = match entry {
                        SelectRow::Group(label) => (label.to_uppercase(), ""),
                        SelectRow::Option { option, slot } => {
                            if let Some(slot) = slot {
                                slots = slot + 1;
                                if slot == at {
                                    cursor = rows.len();
                                }
                            }
                            let detail = match (slot, self.prompt.is_chosen(option.id)) {
                                (_, true) => "Chosen",
                                (None, _) => "Unavailable",
                                _ => "",
                            };
                            (option.label.trim().to_string(), detail)
                        }
                    };
                    rows.push(ListRow {
                        label,
                        detail: detail.into(),
                        bars: None,
                        icon: None,
                    });
                }
                if multiple {
                    if at == slots {
                        cursor = rows.len();
                    }
                    rows.push(ListRow {
                        label: "Done".into(),
                        ..Default::default()
                    });
                }
                let page = ListPage {
                    title: "Choose".into(),
                    status: String::new(),
                    rows,
                    cursor,
                    legends: vec![
                        Legend::new(ButtonLegend::B, "Cancel"),
                        Legend::new(ButtonLegend::A, "Choose"),
                    ],
                };
                draw_list(&mut self.painter, canvas, &page, out);
            }
            Some(EmbedderControl::SimpleDialog(dialog)) => {
                let lines = wrap_text(dialog.message());
                let last = lines.len().saturating_sub(TEXT_LINES - 1);
                self.prompt_scroll = self.prompt_scroll.min(last);
                let from = self.prompt_scroll;
                let mut legends = vec![Legend::new(ButtonLegend::A, "OK")];
                if !matches!(dialog, SimpleDialog::Alert(_)) {
                    legends.insert(0, Legend::new(ButtonLegend::B, "Cancel"));
                }
                let site = host_key(self.browser.state().page_url()).unwrap_or_default();
                let page = TextPage {
                    title: site,
                    status: match last {
                        0 => String::new(),
                        _ => format!("{} / {}", from + 1, last + 1),
                    },
                    lines: spaced(lines.into_iter().skip(from).take(TEXT_LINES - 1)),
                    legends,
                };
                draw_text(&mut self.painter, canvas, &page, out);
            }
            _ => {}
        }
    }
}

/// `tex` as it is, on whole pixels.
pub(super) fn put(out: &mut Vec<Draw>, tex: Tex, x: f32, y: f32, alpha: f32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: tex.1 as f32,
        h: tex.2 as f32,
        tex: tex.0,
        alpha,
    });
}

/// A pane over `rect` through which the ground shows blurred and darker.
pub(super) fn glass(painter: &mut Painter, canvas: Canvas, rect: Rect, out: &mut Vec<Draw>) {
    let [x, y, w, h] = rect;
    let [left, top, wide, high] = canvas.cover(slot_ui::OUT_W as f32);
    out.push(Draw::Part {
        x,
        y,
        w,
        h,
        tex: menu_ground(painter),
        alpha: 1.0,
        uv: [
            left + x / canvas.w * wide,
            top + y / canvas.h * high,
            w / canvas.w * wide,
            h / canvas.h * high,
        ],
    });
    let mut fill = |y: f32, h: f32, colour: [f32; 4]| out.push(Draw::Rect { x, y, w, h, colour });
    fill(y, h, [0.0, 0.0, 0.0, 0.42]);
    // Its edge towards the page.
    let edge = if y > 0.0 { y } else { y + h - 1.0 };
    fill(edge, 1.0, [1.0, 1.0, 1.0, 0.16]);
}

const NOTE_INK: [u8; 3] = [0xf2, 0xec, 0xe0];

/// The quick menu's page: big rows, the chosen one lit and pointed at.
fn draw_menu(
    painter: &mut Painter,
    canvas: Canvas,
    rows: &[Row],
    chosen: usize,
    out: &mut Vec<Draw>,
) {
    let ground = menu_ground(painter);
    draw_menu_ground(canvas, Some(ground), out);
    let mut put = |tex: super::painter::Tex, x: f32, y: f32| {
        out.push(Draw::Tex {
            x: x.round(),
            y: y.round(),
            w: tex.1 as f32,
            h: tex.2 as f32,
            tex: tex.0,
            alpha: 1.0,
        });
    };
    let pad = MENU_PAD as f32;
    let seen = rows.len().min(QUICK_ROWS_MAX);
    let first = chosen
        .saturating_sub(QUICK_ROWS_MAX / 2)
        .min(rows.len() - seen);
    let top = (LEGEND_Y - QUICK_PITCH * seen as f32) / 2.0 + canvas.extra() / 2.0;
    let right = canvas.w - QUICK_EDGE;
    for (i, row) in rows.iter().enumerate().skip(first).take(seen) {
        let lit = i == chosen;
        let y = top + QUICK_PITCH * (i - first) as f32 + ROW_DROP;
        let mut text =
            |text: &str| painter.face(&format!("menu {lit} {text}"), || value_face(text, lit));
        let label = text(row.label);
        let value = (!row.value.is_empty()).then(|| text(&row.value));
        let x = QUICK_LABEL_X - pad;
        put(label, x, y);
        if lit {
            let pointer = painter.face("menu pointer", quick_pointer_face);
            let at = x + pad - POINTER_GAP - pointer.1 as f32;
            put(pointer, at, y - POINTER_BLEED);
        }
        let Some(value) = value else { continue };
        if lit && row.steps {
            let more = painter.face("caret right", || quick_caret_face(true));
            let less = painter.face("caret left", || quick_caret_face(false));
            let more_x = right - more.1 as f32;
            let value_x = more_x - CARET_GAP + pad - value.1 as f32;
            put(more, more_x, y);
            put(value, value_x, y);
            put(less, value_x + pad - CARET_GAP - less.1 as f32, y);
        } else {
            put(value, right + pad - value.1 as f32, y);
        }
    }
    let mut slot = |key: &str, art: fn() -> &'static [u8]| {
        let (w, h) = (slot_ui::SLOT_W, slot_ui::SLOT_H);
        let rgba = || art().to_vec();
        painter.face(key, || UndoFace { rgba: rgba(), w, h }).0
    };
    let slot = (
        slot("slot back", slot_ui::slot_back),
        slot("slot front", slot_ui::slot_front),
    );
    draw_empty_slot(canvas, Some(slot), out);
    draw_tape(painter, canvas, out);
    let ink = footer_ink(false);
    let mut legend = |which: usize| {
        painter.face(&format!("legend {which}"), || {
            let [back, change, open, ..] = quick_legend_faces(ink);
            [back, change, open]
                .into_iter()
                .nth(which)
                .expect("one of the three")
        })
    };
    let back = legend(0);
    let does = legend(if rows[chosen].steps { 1 } else { 2 });
    let right = canvas.w - does.1.saturating_sub(HINT_EDGE) as f32;
    for ((tex, w, h), x) in [(back, 0.0), (does, right)] {
        out.push(Draw::Tex {
            x: x.round(),
            y: canvas.h - MOUTH_H,
            w: w as f32,
            h: h as f32,
            tex,
            alpha: 1.0,
        });
    }
}

fn draw_list(painter: &mut Painter, canvas: Canvas, page: &ListPage, out: &mut Vec<Draw>) {
    draw_page(painter, canvas, format!("{page:?}"), || page.face(), out);
}

fn draw_text(painter: &mut Painter, canvas: Canvas, page: &TextPage, out: &mut Vec<Draw>) {
    draw_page(painter, canvas, format!("{page:?}"), || page.face(), out);
}

fn draw_page(
    painter: &mut Painter,
    canvas: Canvas,
    key: String,
    face: impl FnOnce() -> UndoFace,
    out: &mut Vec<Draw>,
) {
    let ground = menu_ground(painter);
    draw_menu_ground(canvas, Some(ground), out);
    let (tex, w, h) = painter.face(&key, face);
    let (w, h) = (w as f32, h as f32);
    out.push(Draw::Tex {
        x: canvas.centred(w).round(),
        y: ((canvas.h - h) / 2.0).floor(),
        w,
        h,
        tex,
        alpha: 1.0,
    });
}

/// The tape a development build wears.
pub(super) fn draw_tape(painter: &mut Painter, canvas: Canvas, out: &mut Vec<Draw>) {
    if option_env!("UNSLOT_DEV").is_none() {
        return;
    }
    let tape = painter.face("tape", || {
        slot_ui::dev_tape_face(&format!("DEV BUILD {}", env!("CARGO_PKG_VERSION")))
    });
    draw_dev_tape(canvas, tape.0, out);
}

// The pointer, a pixel a letter: `#` the outline, `o` the inside.

const ART_SCALE: usize = 2;

const ARROW: &[&str] = &[
    "##         ",
    "#o#        ",
    "#oo#       ",
    "#ooo#      ",
    "#oooo#     ",
    "#ooooo#    ",
    "#oooooo#   ",
    "#ooooooo#  ",
    "#oooooooo# ",
    "#ooooo#####",
    "#oo#oo#    ",
    "#o# #oo#   ",
    "##  #oo#   ",
    "     ##    ",
];

const HAND: &[&str] = &[
    "    ##       ",
    "   #oo#      ",
    "   #oo#      ",
    "   #oo#      ",
    "   #oo###    ",
    "   #oo#oo### ",
    " ###oo#oo#oo#",
    "#oo#oooooooo#",
    "#ooooooooooo#",
    " #oooooooooo#",
    "  #ooooooooo#",
    "  #oooooooo# ",
    "   #ooooooo# ",
    "   ######### ",
];

fn art_face(art: &[&str]) -> UndoFace {
    let (w, h) = (art[0].len() * ART_SCALE, art.len() * ART_SCALE);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            rgba.extend(match art[y / ART_SCALE].as_bytes()[x / ART_SCALE] {
                b'#' => [0x18, 0x14, 0x12, 0xff],
                b'o' => [0xf6, 0xf0, 0xe2, 0xff],
                _ => [0; 4],
            });
        }
    }
    UndoFace {
        rgba,
        w: w as u32,
        h: h as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointers_are_even() {
        for art in [ARROW, HAND] {
            assert!(art.iter().all(|line| line.len() == art[0].len()));
        }
    }

    #[test]
    fn a_long_line_is_cut_where_it_ends() {
        assert_eq!(cut("short", 5), "short");
        assert_eq!(cut("one two three", 8), "one two…");
        assert_eq!(cut("ééééé", 3), "éé…");
    }

    #[test]
    fn the_speeds_go_round_from_the_nearest() {
        assert_eq!(step_speed(600, 1), 900);
        assert_eq!(step_speed(1300, 1), 300);
        assert_eq!(step_speed(300, -1), 1300);
        assert_eq!(step_speed(640, 0), 600);
    }
}
