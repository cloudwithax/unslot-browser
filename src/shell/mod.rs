//! unslot's interface around the engine: the main loop, what each button does,
//! and the stores behind it. [`bar`] is over every page, [`start`] the page shown
//! without a site, [`keys`] the keyboard, and [`screen`] what fills the panel.

mod bar;
mod frame_pacer;
mod keys;
mod memory_guard;
mod pad;
mod painter;
mod prompt;
mod screen;
mod shapes;
mod start;

use crate::browser::{AppBrowser, BrowserCommand, BrowserToast, HOME_URL, TabMode, TextInput};
use crate::config::{AppConfig, StickRole};
use crate::data::bookmarks::Bookmarks;
use crate::data::downloads::{Downloads, Finished};
use crate::data::history::History;
use crate::data::session::{Reopen, Session};
use crate::event::gamepad_api;
use crate::event::sdl2_servo::into_keyboard_event;
use crate::event::touch::PageTouches;
use crate::event::user::UserEventSender;
use crate::platform::clipboard::Clipboard;
use crate::platform::window::AppWindow;
use crate::platform::{cpufreq, heap};
use bar::{Bar, Button};
use egui_sdl2::egui;
use frame_pacer::FramePacer;
use keys::Keys;
use pad::{Pads, Repeat};
use painter::Painter;
use prompt::Prompt;
use screen::{Act, ListKind, MenuKind, Screen};
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use slot_input::Btn;
use slot_ui::{Canvas, Layout};
use start::Item;
use std::time::{Duration, Instant};

/// How long a pass waits for input while something on screen moves.
const ANIMATION_WAIT: u32 = 16;
/// How long it waits otherwise. Not forever: SDL's unbounded wait panics.
const IDLE_WAIT: u32 = 500;
/// How often the line under the bar moves while a page loads.
const LOADING_WAIT: u32 = 120;
/// How often the deferred stores are written, on passes that run anyway.
const FLUSH_INTERVAL: Duration = Duration::from_secs(5);
/// How soon the same page coming back in a download's place counts as a loop.
const DOWNLOAD_PAGE_LOOP: Duration = Duration::from_secs(60);
const TOAST: Duration = Duration::from_millis(2600);
/// The scroll of one wheel notch, in points.
const WHEEL_STEP: f32 = 60.0;
/// The share of the page L2 and R2 move it by.
const PAGE_STEP: f32 = 0.85;
/// A click on a field that already has the focus tells us nothing, so the
/// keyboard opens this long after one unless the page answers first.
const REFOCUS_WAIT: Duration = Duration::from_millis(150);
/// How soon after it opened a picker is taken back by the focus landing on its
/// field, and not by the page.
const PICKER_TAKEN: Duration = Duration::from_secs(1);
/// How often the battery and the clock are read.
const STATUS_INTERVAL: Duration = Duration::from_secs(20);

pub struct App {
    config: AppConfig,
    window: AppWindow,
    browser: AppBrowser,
    events: sdl2::EventPump,
    event_sender: UserEventSender,
    pads: Pads,
    repeat: Repeat,
    running: bool,

    painter: Painter,
    /// What is open over the page, the last on top.
    screens: Vec<Screen>,
    /// The keyboard along the bottom, while it is up.
    keys: Option<Keys>,
    /// How far the start page is scrolled.
    start_scroll: f32,
    /// Since when the page shown has been loading.
    loading: Option<Instant>,
    drawn: Instant,
    /// What the page was last sized to, in pixels.
    page_size: (u32, u32),
    prompt: Prompt,
    /// How far a dialog's text is scrolled.
    prompt_scroll: usize,
    toast: Option<(String, Instant)>,
    status: Status,
    /// Something changed that no page paint would show.
    dirty: bool,

    pointer: Pointer,
    touches: PageTouches,
    /// The last field stepped into, its text as we left it.
    field: Option<TextInput>,
    refocus: Option<Instant>,
    /// The page was pressed, and no picker has come of it yet.
    clicked: bool,
    /// The picker the last press opened, and when.
    picker: Option<(servo::EmbedderControlId, Instant)>,

    bookmarks: Bookmarks,
    history: History,
    downloads: Downloads,
    last_download_page: Option<(String, Instant)>,
    session: Session,
    config_dirty: bool,
    last_flush: Instant,

    heap_trim: heap::TrimTimer,
    memory_guard: memory_guard::Guard,
    cpu_boost: cpufreq::LoadBoost,
    pacer: FramePacer,
    /// Holds SDL's audio open for [`crate::media`].
    _audio: Option<sdl2::AudioSubsystem>,
}

/// The pointer, in canvas units over the whole panel.
struct Pointer {
    at: (f32, f32),
    /// Hidden while a finger does the pointing.
    shown: bool,
    /// The A button holds the page's mouse button down.
    pressed: bool,
    over_link: bool,
    moved: Instant,
    /// The page has not been told of it yet.
    unsaid: bool,
    /// The page it was last over, by address.
    page: String,
}

/// What the pointer is on.
enum Spot {
    Page,
    Bar(Button),
    Start(Item),
    Nothing,
}

/// The clock and the battery.
struct Status {
    power: slot_power::DevicePlatform,
    battery: Option<slot_power::Battery>,
    clock: String,
    read: Option<Instant>,
}

impl Status {
    fn refresh(&mut self, now: Instant) -> bool {
        use slot_power::Platform;
        if self.read.is_some_and(|at| now - at < STATUS_INTERVAL) {
            return false;
        }
        self.read = Some(now);
        let battery = self.power.battery();
        let (hour, minute) = crate::data::clock::local_time(crate::data::clock::now_unix());
        let clock = format!("{hour:02}:{minute:02}");
        let changed = battery != self.battery || clock != self.clock;
        (self.battery, self.clock) = (battery, clock);
        changed
    }
}

impl App {
    pub fn new(sdl: &mut sdl2::Sdl, config: AppConfig) -> Result<Self, String> {
        log::info!("init: creating window");
        let mut window = AppWindow::new(
            sdl,
            &config.display,
            config.performance.max_fps,
            config.performance.webgl,
            |_| {},
        )?;
        sdl.mouse().show_cursor(false);
        let mut painter = Painter::new(window.egui_ctx().clone());
        // The engine's startup blocks this thread, so the ground goes up first.
        let canvas = canvas_of(&window);
        let mut splash = Vec::new();
        screen::draw_page_ground(&mut painter, canvas, &mut splash);
        window.run_ui(|ctx| paint_draws(ctx, &painter, canvas, &splash));
        window.paint((0, 0), false);

        // Before the browser: whichever media backend lands first is the one that sticks.
        let audio = crate::media::init(sdl, &config.audio, &config.video);
        log::info!("init: window ready; creating browser");
        let event_sender = UserEventSender::new();
        let clipboard = Clipboard::new(sdl.video()?.clipboard());
        let browser = AppBrowser::new(
            window.rendering_ctx(),
            event_sender.clone(),
            clipboard,
            config
                .performance
                .webgl_texture_units(window.software_webgl()),
            &config,
        )?;
        // After the engine's threads exist: a thread inherits its creator's nice.
        crate::platform::priority::prioritize_main();
        let bookmarks = Bookmarks::load();
        let memory_guard = memory_guard::Guard::start(
            event_sender.clone(),
            config.performance.memory_guard_floor_mb,
            config.performance.memory_guard_pressure,
        );
        let user_agent = crate::browser::effective_user_agent(&config.browser);
        let now = Instant::now();
        Ok(Self {
            events: sdl.event_pump()?,
            pads: Pads::new(sdl)?,
            repeat: Repeat::default(),
            running: false,
            painter,
            screens: Vec::new(),
            keys: None,
            start_scroll: 0.0,
            loading: None,
            drawn: now,
            page_size: (0, 0),
            prompt: Prompt::new(),
            prompt_scroll: 0,
            toast: None,
            status: Status {
                power: slot_power::DevicePlatform::new("/".into()),
                battery: None,
                clock: String::new(),
                read: None,
            },
            dirty: true,
            pointer: Pointer {
                at: (0.0, 0.0),
                shown: true,
                pressed: false,
                over_link: false,
                moved: now,
                unsaid: true,
                page: String::new(),
            },
            touches: PageTouches::default(),
            field: None,
            refocus: None,
            clicked: false,
            picker: None,
            bookmarks,
            history: History::load(&config.history),
            downloads: Downloads::load(&config.downloads, user_agent),
            last_download_page: None,
            session: Session::load(),
            config_dirty: false,
            last_flush: now,
            heap_trim: heap::TrimTimer::default(),
            memory_guard,
            cpu_boost: cpufreq::LoadBoost::new(config.performance.cpu_boost_on_load),
            pacer: FramePacer::new(),
            _audio: audio,
            event_sender,
            config,
            window,
            browser,
        })
    }

    pub fn run(mut self) -> ! {
        self.start();
        while self.running {
            self.pass();
        }
        self.finish()
    }

    fn start(&mut self) {
        // Before the first tab: a page reads its scale and `screen` while it parses.
        self.sync_screen();
        self.size_page();
        let canvas = canvas_of(&self.window);
        self.pointer.at = (canvas.w / 2.0, canvas.h / 2.0);
        // A pad plugged in before we started sends no connect event of its own.
        for (id, name) in self.pads.names() {
            self.browser.pad_connected(id, name);
        }
        let browser = &mut self.browser;
        let reopen = self
            .session
            .reopen(self.config.browser.restore_tabs, |saved| {
                browser.restore_tabs(saved)
            });
        if reopen == Reopen::Skipped {
            self.toast("Tabs not reopened: the browser closed while loading them");
        }
        if reopen != Reopen::Restored {
            self.browser.open_tab(HOME_URL);
        }
        self.running = true;
    }

    /// One pass of the loop: take in what the engine and the workers sent, wait
    /// on input, and draw.
    fn pass(&mut self) {
        self.browser.pump_event_loop();
        self.drain_page_events();
        // A closed document leaves its memory with the allocator, not the kernel.
        self.heap_trim.poll();
        self.flush_due();
        self.poll_memory_guard();
        let loading = self.browser.any_loading();
        // The governor's linger needs a frame to fall on to be dropped.
        self.dirty |= self.cpu_boost.follow(loading);

        let waited = self.wait();

        self.drain_downloads();
        self.drain_haptics();
        self.drain_page_controls();
        self.sync_field();
        self.size_page();
        let now = Instant::now();
        self.dirty |= self.status.refresh(now) && self.at_home();
        if self.toast.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.toast = None;
            self.dirty = true;
        }
        // A page that just loaded knows nothing of a pointer that did not move.
        let page = self.browser.state().page_url().to_owned();
        if self.pointer.page != page {
            self.pointer.page = page;
            self.pointer.unsaid = true;
        }
        if loading {
            self.pointer.unsaid = true;
        } else if self.pointer.unsaid && self.pointer.shown && self.pointing() {
            self.pointer.unsaid = false;
            self.move_pointer(self.pointer.at);
        }
        let link = match self.spot() {
            Spot::Page => !self.pointer.unsaid && self.browser.points_at_link(),
            Spot::Bar(_) | Spot::Start(_) => true,
            Spot::Nothing => false,
        };
        self.dirty |= link != self.pointer.over_link;
        self.pointer.over_link = link;
        if self.browser.state().is_loading() {
            self.loading.get_or_insert(now);
            self.dirty |= now - self.drawn >= Duration::from_millis(LOADING_WAIT.into());
        } else {
            self.dirty |= self.loading.take().is_some();
        }

        let page_painted = self.browser.paint();
        let drew = page_painted || self.dirty;
        if drew {
            self.dirty = false;
            self.drawn = now;
            self.draw(page_painted, now);
        }
        self.pacer.pace(drew, waited, self.window.frame_interval());
    }

    /// Write what the exit must not lose, tear down, and leave the process.
    fn finish(mut self) -> ! {
        if let Some((width, height)) = self.window.remembered_size() {
            (self.config.display.width, self.config.display.height) = (width, height);
            self.config.sanitize();
            self.config_dirty = true;
        }
        self.flush_user_data();
        self.session.end_restore();
        self.downloads.discard_partials();
        // `process::exit` below skips every `Drop`, and the governor is machine-wide.
        cpufreq::restore();
        self.window.destroy();
        // Cookies and local storage are written here.
        self.browser.shutdown();
        // Servo's software context panics in its destructor, so leave before it.
        std::process::exit(0)
    }

    fn shutdown(&mut self) {
        self.running = false;
    }

    // --- what is on screen ---

    fn at_home(&self) -> bool {
        self.browser.on_home_page()
    }

    /// Whether the pointer is out: nothing of ours fills the panel or waits for
    /// text.
    fn pointing(&self) -> bool {
        self.screens.is_empty() && !self.prompt.visible() && self.keys.is_none()
    }

    /// Whether it is out over a page of the web.
    fn on_page(&self) -> bool {
        self.pointing() && !self.at_home()
    }

    fn spot(&self) -> Spot {
        let canvas = canvas_of(&self.window);
        let at = self.pointer.at;
        if at.1 < self.bar_h(canvas) {
            Bar::of(canvas).at(at).map_or(Spot::Nothing, Spot::Bar)
        } else if self.at_home() {
            (self.start_item(canvas, at)).map_or(Spot::Nothing, Spot::Start)
        } else {
            Spot::Page
        }
    }

    fn draw(&mut self, page_painted: bool, now: Instant) {
        let canvas = canvas_of(&self.window);
        let mut draws = Vec::new();
        self.build(canvas, now, &mut draws);
        self.painter.sweep();
        let (width, height) = self.window.drawable_size();
        let px = width as f32 / canvas.w;
        let top = ((self.bar_h(canvas) - self.page_lift(canvas)) * px).round();
        let below = height as f32 - (self.bar_h(canvas) * px).round();
        let page = self.window.browser_texture().filter(|_| !self.at_home());
        let painter = &self.painter;
        self.window.run_ui(|ctx| {
            if let Some(texture) = page {
                // GL's rows run bottom to top.
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 1.0), egui::pos2(1.0, 0.0));
                let pt = ctx.viewport_rect().width() / width as f32;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(0.0, top * pt),
                    egui::vec2(width as f32 * pt, below * pt),
                );
                let on = ctx.layer_painter(egui::LayerId::background());
                on.image(texture, rect, uv, egui::Color32::WHITE);
            }
            paint_draws(ctx, painter, canvas, &draws);
        });
        self.window.paint((0, top as i32), page_painted);
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now() + TOAST));
        self.dirty = true;
    }

    /// Pixels of the panel to a point of the page.
    fn page_scale(&self) -> f32 {
        crate::config::device_scale().unwrap_or_else(|| self.window_scale())
    }

    /// Pixels of the panel to a unit of the window's coordinates.
    fn window_scale(&self) -> f32 {
        self.window.drawable_size().0 as f32 / self.window.size().0.max(1) as f32
    }

    /// Points of the page to a unit of the canvas.
    fn points(&self, canvas: Canvas) -> f32 {
        self.window.drawable_size().0 as f32 / self.page_scale() / canvas.w
    }

    /// Give the page what the bar leaves of the panel.
    fn size_page(&mut self) {
        let (w, h) = self.window.drawable_size();
        let canvas = canvas_of(&self.window);
        let bar = (self.bar_h(canvas) * w as f32 / canvas.w).round() as u32;
        let size = (w, h.saturating_sub(bar));
        if size != self.page_size {
            self.page_size = size;
            self.browser.resize(size.0, size.1);
            self.dirty = true;
        }
    }

    fn sync_screen(&self) {
        let (screen, window) = self.window.screen_geometry();
        self.browser.set_screen_geometry(screen, window);
        self.browser.set_hidpi(self.page_scale());
    }

    // --- input ---

    /// Wait for input and act on it. Reports whether it waited, which a pass
    /// that must keep moving the pointer does not.
    fn wait(&mut self) -> bool {
        let pointing = self.pointing();
        let pushed = pointing && {
            let push = |role| self.pads.push(role, &self.config.controls);
            push(StickRole::Cursor) != (0.0, 0.0) || push(StickRole::Scroll) != (0.0, 0.0)
        };
        let first = if pushed {
            None
        } else {
            let busy = self.browser.is_animating()
                || self.refocus.is_some()
                || self.losing_field()
                || (!pointing && self.held().is_some());
            let wait = match (busy, self.loading) {
                (true, _) => ANIMATION_WAIT,
                (false, Some(_)) => LOADING_WAIT,
                (false, None) => IDLE_WAIT,
            };
            self.events.wait_event_timeout(wait)
        };
        let events: Vec<Event> = first.into_iter().chain(self.events.poll_iter()).collect();
        for event in events {
            self.event(event);
        }
        // What the pointer was held with must not move a cursor in what opened.
        let now = Instant::now();
        if pointing && !self.pointing() {
            self.let_go();
            self.repeat.swallow(self.held(), now);
        }
        match self.pointing() {
            true => self.push_pointer(now),
            false => self.repeat_held(now),
        }
        !pushed
    }

    fn held(&self) -> Option<Btn> {
        self.pads.direction(self.config.controls.nav_threshold)
    }

    fn repeat_held(&mut self, now: Instant) {
        if let Some(btn) = self.repeat.tick(self.held(), now, &self.config.controls) {
            self.press(btn);
        }
    }

    fn event(&mut self, event: Event) {
        let canvas = canvas_of(&self.window);
        let unit = canvas.w / self.window.size().0.max(1) as f32;
        let point = |x: i32, y: i32| (x as f32 * unit, y as f32 * unit);
        // Fingers come as shares of the window, and go to the page in its points.
        let k = self.points(canvas);
        let touch = |x: f32, y: f32| (x * canvas.w * k, y * canvas.h * k);
        match event {
            Event::Quit { .. } => self.shutdown(),
            Event::Window { win_event, .. } => match win_event {
                WindowEvent::Close => self.shutdown(),
                WindowEvent::Resized(..) | WindowEvent::SizeChanged(..) => {
                    self.sync_screen();
                    self.size_page();
                    self.dirty = true;
                }
                WindowEvent::Exposed => self.dirty = true,
                _ => {}
            },
            Event::ControllerDeviceAdded { which, .. } => {
                if let Some((id, name)) = self.pads.connect(which) {
                    self.browser.pad_connected(id, name);
                }
            }
            Event::ControllerDeviceRemoved { which, .. } => {
                self.pads.disconnect(which);
                self.browser.pad_disconnected(which);
            }
            Event::ControllerButtonDown { which, button, .. } => {
                self.pad_button(which, button, true)
            }
            Event::ControllerButtonUp { which, button, .. } => {
                self.pad_button(which, button, false)
            }
            Event::ControllerAxisMotion {
                which, axis, value, ..
            } => {
                if self.on_page()
                    && let Some(event) = self
                        .browser
                        .pad_slot(which)
                        .and_then(|slot| gamepad_api::axis(slot, axis, value))
                {
                    self.browser.handle_input(servo::InputEvent::Gamepad(event));
                }
                if let Some(btn) = self.pads.axis(axis, value, &self.config.controls) {
                    self.press(btn);
                }
            }
            Event::KeyDown {
                keycode: Some(key),
                scancode: Some(scan),
                keymod,
                repeat,
                ..
            } => self.key(key, scan, keymod, true, repeat),
            Event::KeyUp {
                keycode: Some(key),
                scancode: Some(scan),
                keymod,
                repeat,
                ..
            } => self.key(key, scan, keymod, false, repeat),
            Event::MouseMotion { x, y, which, .. } if which != TOUCH_MOUSE && self.pointing() => {
                self.move_pointer(point(x, y));
            }
            Event::MouseButtonDown {
                mouse_btn,
                x,
                y,
                which,
                ..
            } if which != TOUCH_MOUSE => {
                if self.keys.is_some() {
                    self.leave_keys();
                } else if self.pointing() {
                    self.pointer.at = point(x, y);
                    match mouse_btn {
                        MouseButton::Left => self.click(),
                        _ => self.mouse(mouse_btn, true),
                    }
                }
            }
            Event::MouseButtonUp {
                mouse_btn, which, ..
            } if which != TOUCH_MOUSE => match mouse_btn {
                MouseButton::Left => self.let_go(),
                _ => self.mouse(mouse_btn, false),
            },
            Event::MouseWheel { x, y, which, .. } if which != TOUCH_MOUSE && self.pointing() => {
                if self.at_home() {
                    return self.scroll_start(-y as f32 * WHEEL_STEP);
                }
                let (px, py) = self.page_point();
                self.browser.wheel(x, y, px, py);
                self.browser
                    .scroll(x as f32 * WHEEL_STEP, -y as f32 * WHEEL_STEP, px, py);
            }
            Event::FingerDown { .. } if self.keys.is_some() => self.leave_keys(),
            Event::FingerDown {
                finger_id, x, y, ..
            } if self.pointing() => {
                self.pointer.shown = false;
                self.dirty = true;
                self.pointer.at = (x * canvas.w, y * canvas.h);
                if !matches!(self.spot(), Spot::Page) {
                    return self.click();
                }
                let origin = (0.0, self.bar_h(canvas) * k);
                let (x, y) = self.touches.down(finger_id, touch(x, y), origin);
                self.note_press();
                self.browser
                    .touch(servo::TouchEventType::Down, finger_id, x, y);
            }
            Event::FingerMotion {
                finger_id, x, y, ..
            } => {
                if let Some((x, y)) = self.touches.motion(finger_id, touch(x, y)) {
                    self.browser
                        .touch(servo::TouchEventType::Move, finger_id, x, y);
                }
            }
            Event::FingerUp {
                finger_id, x, y, ..
            } => {
                if let Some((x, y)) = self.touches.up(finger_id, touch(x, y)) {
                    self.browser
                        .touch(servo::TouchEventType::Up, finger_id, x, y);
                }
            }
            _ => {}
        }
    }

    fn pad_button(&mut self, which: u32, button: sdl2::controller::Button, down: bool) {
        // A release always reaches the page, or it would hold the button forever.
        if (self.on_page() || !down)
            && let Some(event) = self
                .browser
                .pad_slot(which)
                .and_then(|slot| gamepad_api::button(slot, button, down))
        {
            self.browser.handle_input(servo::InputEvent::Gamepad(event));
        }
        let swap = self.config.controls.swap_face_buttons;
        let Some(btn) = self.pads.button(button, down, swap) else {
            return;
        };
        match btn {
            // Held ones repeat, and one pressed and let go within a pass still counts.
            Btn::Up | Btn::Down | Btn::Left | Btn::Right => {
                if !self.pointing() {
                    self.repeat_held(Instant::now());
                }
            }
            Btn::A if !down => self.let_go(),
            _ if down => self.press(btn),
            _ => {}
        }
    }

    /// A key: the page's while it is on screen, but for Escape. Over our own
    /// screens the keys stand in for the buttons.
    fn key(
        &mut self,
        key: Keycode,
        scan: sdl2::keyboard::Scancode,
        keymod: sdl2::keyboard::Mod,
        down: bool,
        repeat: bool,
    ) {
        if self.on_page() && key != Keycode::Escape {
            let event = into_keyboard_event(key, scan, keymod, down, repeat);
            self.browser
                .handle_input(servo::InputEvent::Keyboard(event));
            return;
        }
        if !down {
            return;
        }
        let btn = match key {
            Keycode::Up => Btn::Up,
            Keycode::Down => Btn::Down,
            Keycode::Left => Btn::Left,
            Keycode::Right => Btn::Right,
            _ if repeat => return,
            Keycode::Return => Btn::A,
            Keycode::Backspace => Btn::B,
            Keycode::X => Btn::X,
            Keycode::Y => Btn::Y,
            Keycode::S => Btn::Start,
            Keycode::Tab => Btn::Select,
            Keycode::Q => Btn::L1,
            Keycode::E => Btn::R1,
            Keycode::Escape => Btn::Menu,
            _ => return,
        };
        self.press(btn);
    }

    fn press(&mut self, btn: Btn) {
        self.dirty = true;
        if !self.screens.is_empty() || (self.prompt.visible() && !self.prompt.has_text_field()) {
            self.press_screen(btn);
        } else if self.keys.is_some() {
            self.press_keys(btn);
        } else if self.at_home() {
            self.press_home(btn);
        } else {
            self.press_page(btn);
        }
    }

    fn press_home(&mut self, btn: Btn) {
        match btn {
            Btn::A => {
                self.pointer.shown = true;
                self.click();
            }
            Btn::B if self.browser.history_steps().0 => self.execute(BrowserCommand::Back),
            Btn::X => self.edit_address(),
            Btn::Y => {
                if let Spot::Start(Item::Site(at)) = self.spot() {
                    let site = &self.bookmarks.all()[at];
                    self.screens.push(Screen::Confirm {
                        title: "Remove bookmark".into(),
                        text: format!("Remove {} from the bookmarks?", site.name),
                        act: Act::Forget(site.url.clone()),
                    });
                }
            }
            Btn::L1 => self.cycle_tab(-1),
            Btn::R1 => self.cycle_tab(1),
            Btn::L2 => self.scroll_page(-1.0),
            Btn::R2 => self.scroll_page(1.0),
            Btn::Start | Btn::Menu => self.open_menu(MenuKind::Home),
            _ => {}
        }
    }

    fn press_bar(&mut self, button: Button) {
        let (back, forward) = self.browser.history_steps();
        match button {
            Button::Back if back => self.execute(BrowserCommand::Back),
            Button::Forward if forward => self.execute(BrowserCommand::Forward),
            Button::Back | Button::Forward => {}
            // Without a site there is nothing to load again.
            Button::Reload if !self.at_home() => self.execute(BrowserCommand::Reload),
            Button::Address | Button::Reload => self.edit_address(),
            Button::Star if self.at_home() => {}
            Button::Star => self.toggle_bookmark(),
            Button::Tabs => self.act(Act::List(ListKind::Tabs)),
            Button::Menu if self.at_home() => self.open_menu(MenuKind::Home),
            Button::Menu => self.open_menu(MenuKind::Page),
        }
    }

    fn press_page(&mut self, btn: Btn) {
        match btn {
            Btn::A => {
                self.pointer.shown = true;
                self.click();
            }
            Btn::B => {
                if self.browser.is_fullscreen() {
                    self.execute(BrowserCommand::ExitFullscreen);
                } else if self.browser.mode() == TabMode::Reader {
                    self.execute(BrowserCommand::Reader);
                } else if self.browser.history_steps().0 {
                    self.execute(BrowserCommand::Back);
                } else {
                    self.execute(BrowserCommand::Home);
                }
            }
            Btn::X => self.edit_address(),
            Btn::Y => self.execute(BrowserCommand::Reload),
            Btn::L1 => self.cycle_tab(-1),
            Btn::R1 => self.cycle_tab(1),
            Btn::L2 => self.scroll_page(-1.0),
            Btn::R2 => self.scroll_page(1.0),
            Btn::Start | Btn::Menu => self.open_menu(MenuKind::Page),
            _ => {}
        }
    }

    fn open_menu(&mut self, kind: MenuKind) {
        self.screens.push(Screen::Menu { kind, cursor: 0 });
    }

    fn cycle_tab(&mut self, delta: i32) {
        if self.browser.tab_count() < 2 {
            return;
        }
        self.browser.cycle_tab(delta);
        let title = self.browser.tabs().into_iter().find(|t| t.active);
        self.toast(title.map_or_else(String::new, |t| match t.url == HOME_URL {
            true => "Home".to_string(),
            false => t.title,
        }));
    }

    fn execute(&mut self, command: BrowserCommand) {
        self.browser.execute_command(&command, &self.config);
        self.dirty = true;
    }

    /// Load an address, or search for it.
    fn load(&mut self, text: &str) {
        *self.browser.get_state_mut().draft_mut() = text.to_string();
        self.execute(BrowserCommand::Load);
    }

    // --- the pointer ---

    /// The pointer in the web view, in the page's points.
    fn page_point(&self) -> (f32, f32) {
        let canvas = canvas_of(&self.window);
        let (k, (x, y)) = (self.points(canvas), self.pointer.at);
        (x * k, (y - self.bar_h(canvas)) * k)
    }

    fn move_pointer(&mut self, at: (f32, f32)) {
        self.pointer.at = at;
        self.pointer.shown = true;
        self.dirty = true;
        if matches!(self.spot(), Spot::Page) {
            let (x, y) = self.page_point();
            self.browser.mouse_move(x, y);
        }
    }

    fn mouse(&self, button: MouseButton, down: bool) {
        // A release always reaches the page, or it would hold the button forever.
        if !down || matches!(self.spot(), Spot::Page) {
            let (x, y) = self.page_point();
            self.browser.mouse_button(button, x, y, down);
        }
    }

    fn click(&mut self) {
        self.dirty = true;
        match self.spot() {
            Spot::Page => {
                self.note_press();
                self.pointer.pressed = true;
                self.mouse(MouseButton::Left, true);
            }
            Spot::Bar(button) => self.press_bar(button),
            Spot::Start(item) => self.open_item(item),
            Spot::Nothing => {}
        }
    }

    fn let_go(&mut self) {
        if std::mem::take(&mut self.pointer.pressed) {
            self.mouse(MouseButton::Left, false);
        }
    }

    /// Before a press on the page: open the keyboard on the field that has the
    /// focus, unless the press moves it.
    fn note_press(&mut self) {
        self.clicked = true;
        let again = self.browser.text_input_focused() && self.browser.points_at_text();
        self.refocus = again.then(|| Instant::now() + REFOCUS_WAIT);
    }

    /// Move the pointer and scroll by what the sticks and the D-pad push.
    fn push_pointer(&mut self, now: Instant) {
        // Nothing for the time asleep, and no leap after a slow frame.
        let gap = now.saturating_duration_since(self.pointer.moved);
        self.pointer.moved = now;
        let dt = match gap > Duration::from_millis(100) {
            true => 0.0,
            false => gap.as_secs_f32().min(0.05),
        };
        let controls = &self.config.controls;
        let (cx, cy) = self.pads.push(StickRole::Cursor, controls);
        let (sx, sy) = self.pads.push(StickRole::Scroll, controls);
        let (cursor, scroll) = (controls.cursor_speed * dt, controls.scroll_speed * dt);
        let canvas = canvas_of(&self.window);
        // The speeds are in the page's points.
        let k = self.points(canvas);
        if (cx, cy) != (0.0, 0.0) {
            let (x, y) = self.pointer.at;
            let aim = (x + cx * cursor / k, y + cy * cursor / k);
            let at = (
                aim.0.clamp(0.0, canvas.w - 1.0),
                aim.1.clamp(0.0, canvas.h - 1.0),
            );
            if controls.edge_scroll && aim.1 != at.1 {
                self.scroll_by(0.0, cy * scroll);
            }
            if at != self.pointer.at || !self.pointer.shown {
                self.move_pointer(at);
            }
        }
        if (sx, sy) != (0.0, 0.0) {
            self.scroll_by(sx * scroll, sy * scroll);
        }
    }

    /// Scroll what is under the pointer, or the page while that is on the bar
    /// or at an edge.
    fn scroll_by(&mut self, dx: f32, dy: f32) {
        let canvas = canvas_of(&self.window);
        if self.at_home() {
            return self.scroll_start(dy / self.points(canvas));
        }
        let (mut x, mut y) = self.page_point();
        if y < 0.0 || self.pointer.at.1 >= canvas.h - 1.0 {
            (x, y) = self.page_middle();
        }
        self.browser.scroll(dx, dy, x, y);
    }

    fn page_middle(&self) -> (f32, f32) {
        let scale = self.page_scale();
        let (w, h) = self.page_size;
        (w as f32 / scale / 2.0, h as f32 / scale / 2.0)
    }

    fn scroll_page(&mut self, pages: f32) {
        let (x, y) = self.page_middle();
        let step = pages * PAGE_STEP * 2.0 * y;
        if self.at_home() {
            return self.scroll_start(step / self.points(canvas_of(&self.window)));
        }
        self.browser.scroll(0.0, step, x, y);
    }

    // --- what the engine and the workers send ---

    fn drain_page_events(&mut self) {
        for url in self.browser.take_visited() {
            self.history.record(&url);
            self.heap_trim.schedule();
            self.dirty = true;
        }
        for (url, title) in self.browser.take_titles() {
            self.history.set_title(&url, &title);
        }
        for toast in self.browser.take_toasts() {
            self.toast(match toast {
                BrowserToast::UnusedTabClosed { cap } => {
                    format!("Only {cap} tabs fit: the oldest was closed")
                }
                BrowserToast::PopupRefused { cap } => {
                    format!("Only {cap} tabs fit: a new one was refused")
                }
            });
        }
    }

    /// Page controls: pickers and dialogs, and the ones the page took back.
    fn drain_page_controls(&mut self) {
        for control in self.browser.take_embedder_controls() {
            if matches!(control, servo::EmbedderControl::SelectElement(_))
                && std::mem::take(&mut self.clicked)
            {
                self.picker = Some((control.id(), Instant::now()));
            }
            self.prompt.push(control);
            self.dirty = true;
        }
        for id in self.browser.take_dismissed_controls() {
            self.prompt.dismiss(id);
            self.dirty = true;
            // Servo opens a picker on the press, then takes it back as the press
            // focuses the field. Focused already, it keeps the next one.
            if self
                .picker
                .take_if(|(picker, at)| *picker == id && at.elapsed() < PICKER_TAKEN)
                .is_some()
            {
                self.mouse(MouseButton::Left, true);
                self.mouse(MouseButton::Left, false);
            }
        }
        self.sync_prompt_keys();
    }

    fn drain_haptics(&mut self) {
        use servo::{GamepadHapticEffectRequestType, GamepadHapticEffectType};
        for request in self.browser.take_haptic_requests() {
            if let Some(pad) = self.browser.pad_instance(request.gamepad_index()) {
                let (strong, weak, ms) = match request.request_type() {
                    GamepadHapticEffectRequestType::Play(GamepadHapticEffectType::DualRumble(
                        p,
                    )) => (p.strong_magnitude, p.weak_magnitude, p.duration),
                    GamepadHapticEffectRequestType::Stop => (0.0, 0.0, 0.0),
                };
                self.pads.rumble(pad, strong, weak, ms);
            }
            // Always a success: the engine leaves the page's promise hanging otherwise.
            request.succeeded();
        }
    }

    fn drain_downloads(&mut self) {
        for finished in self.downloads.poll() {
            match &finished.page {
                Some(page) => self.open_download_page(page),
                None => self.toast_finished(&finished),
            }
        }
        for request in self.browser.take_download_requests() {
            match self.downloads.start(request, &self.event_sender) {
                Some(failed) => self.toast_finished(&failed),
                None => self.toast("Download started"),
            }
        }
        // Files a page built itself: ask for them, then save what came back.
        self.browser.poll_blob_downloads();
        for item in self.browser.take_blob_downloads() {
            let finished = self.downloads.save_captured(item);
            self.toast_finished(&finished);
        }
        // The list shows how far each one is.
        self.dirty |= !self.screens.is_empty() && self.downloads.progress().is_some();
    }

    fn toast_finished(&mut self, finished: &Finished) {
        self.toast(match &finished.error {
            Some(error) => format!("{}: {error}", finished.filename),
            None => format!("Saved {}", finished.filename),
        });
    }

    /// Open the page a site sent where a file was expected, such as a sign-in;
    /// not the same one twice in a row, which would loop.
    fn open_download_page(&mut self, url: &str) {
        let looping = self
            .last_download_page
            .as_ref()
            .is_some_and(|(last, at)| last == url && at.elapsed() < DOWNLOAD_PAGE_LOOP);
        if looping {
            self.toast("The site sent a page again instead of the file");
            return;
        }
        self.last_download_page = Some((url.to_string(), Instant::now()));
        self.browser.load_page(url);
        self.toast("The site sent a page instead of the file");
    }

    // --- stores ---

    /// Keep the page shown as a bookmark, or drop it.
    fn toggle_bookmark(&mut self) {
        let url = self.browser.state().page_url().to_string();
        let name = self.browser.tabs().into_iter().find(|t| t.active);
        let name = name.map_or_else(|| url.clone(), |t| t.title);
        let kept = self.bookmarks.toggle(&url, &name);
        self.toast(match kept {
            true => "Bookmarked",
            false => "Bookmark removed",
        });
    }

    fn flush_due(&mut self) {
        if self.last_flush.elapsed() >= FLUSH_INTERVAL {
            self.flush_user_data();
            self.last_flush = Instant::now();
            self.session.settle_restore(self.last_flush);
        }
    }

    fn flush_user_data(&mut self) {
        self.history.flush();
        self.save_session();
        if std::mem::take(&mut self.config_dirty) {
            self.config.save();
        }
    }

    fn save_session(&mut self) {
        if self.config.browser.restore_tabs {
            self.session.record(&self.browser.tabs());
        }
    }
}

/// The `which` of a mouse event SDL made up from a touch.
const TOUCH_MOUSE: u32 = u32::MAX;

fn canvas_of(window: &AppWindow) -> Canvas {
    Canvas::of(Layout::Native, window.drawable_size())
}

fn paint_draws(ctx: &egui::Context, painter: &Painter, canvas: Canvas, draws: &[slot_ui::Draw]) {
    let on = ctx.layer_painter(egui::LayerId::background());
    painter.paint(&on, draws, ctx.viewport_rect().width() / canvas.w);
}
