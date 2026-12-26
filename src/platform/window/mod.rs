use crate::config::DisplayConfig;
use egui_sdl2::egui;
use sdl2::video::WindowBuilder;
use sdl2::{Sdl, VideoSubsystem};
use servo::RenderingContext;
use std::rc::Rc;
use std::time::Duration;

mod gl;
#[cfg(feature = "software")]
mod software;

use self::gl::GlBackend;
#[cfg(feature = "software")]
use self::software::SoftwareBackend;

/// Stands in where the driver reports no refresh rate: every panel here is 60 Hz.
const ASSUMED_PANEL_INTERVAL: Duration = Duration::from_micros(16_667);

/// What every renderer bundle offers the window — dispatch lives here, so the
/// rest of the app never spells a backend or a `cfg` again.
trait WindowBackend {
    fn window(&self) -> &sdl2::video::Window;
    fn rendering_ctx(&self) -> Rc<dyn RenderingContext>;
    fn egui_ctx(&self) -> &egui::Context;
    fn run_ui(&mut self, run_ui: &mut dyn FnMut(&egui::Context));
    #[cfg(target_os = "android")]
    fn sync_egui_window_size(&mut self);
    #[cfg(target_os = "android")]
    fn window_mut(&mut self) -> &mut sdl2::video::Window;
    fn paint(&mut self, page_at: (i32, i32), page_painted: bool);
    fn frame_interval(&self) -> Option<Duration>;
    fn software_webgl(&self) -> bool;
    /// Frees native resources before an exit that skips drops; the backend is dead after.
    fn destroy(&mut self);
    /// egui's handle to the page texture; `None` where the backend composites
    /// the page itself.
    fn browser_texture(&self) -> Option<egui::TextureId> {
        None
    }
}

/// The window, its renderer, and the egui drawing the chrome — one bundle,
/// because which renderer came up decides all three.
pub struct AppWindow {
    video_subsystem: VideoSubsystem,
    backend: Box<dyn WindowBackend>,
    /// The size the window opened at — what [`Self::remembered_size`] measures against.
    initial_size: (u32, u32),
}

impl AppWindow {
    /// Build the window with the renderer `config` asks for, the software one
    /// paced to `max_fps`, offering pages WebGL when `webgl` is set. `ctx_init`
    /// styles each [`egui::Context`] this window creates.
    pub fn new(
        sdl: &Sdl,
        config: &DisplayConfig,
        max_fps: u32,
        webgl: bool,
        ctx_init: fn(&egui::Context),
    ) -> Result<Self, String> {
        let video_subsystem = sdl.video()?;
        if !webgl {
            log::info!("gl: WebGL off in the config");
        }
        let backend = build_backend(&video_subsystem, config, max_fps, webgl, ctx_init)?;
        let mut window = Self {
            video_subsystem,
            backend,
            initial_size: (0, 0),
        };
        // Not the configured size: a driver that owns the screen opens at the panel.
        window.initial_size = window.size();
        Ok(window)
    }

    pub fn sdl2_window(&self) -> &sdl2::video::Window {
        self.backend.window()
    }

    /// The context Servo renders into: an FBO in our GL context, or swgl's CPU
    /// framebuffer.
    pub fn rendering_ctx(&self) -> Rc<dyn RenderingContext> {
        self.backend.rendering_ctx()
    }

    /// Whether WebGL renders on a CPU rasterizer.
    pub fn software_webgl(&self) -> bool {
        self.backend.software_webgl()
    }

    /// egui's handle to the page texture; `None` on the software backend, which
    /// composites the page itself.
    pub fn browser_texture(&self) -> Option<egui::TextureId> {
        self.backend.browser_texture()
    }

    pub fn egui_ctx(&self) -> &egui::Context {
        self.backend.egui_ctx()
    }

    /// Run the UI; [`Self::paint`] puts the result on screen.
    pub fn run_ui(&mut self, mut run_ui: impl FnMut(&egui::Context)) {
        self.backend.run_ui(&mut run_ui);
    }

    /// Refresh egui's cached window size from the live window, for the platforms
    /// where SDL doesn't deliver a size-changed event (as on Android).
    #[cfg(target_os = "android")]
    pub fn sync_egui_window_size(&mut self) {
        self.backend.sync_egui_window_size();
    }

    /// Hide the status and navigation bars, idempotently: SDL gives a fullscreen
    /// window immersive-sticky decor. A real change blocks this thread until the
    /// surface resizes (up to 500 ms).
    #[cfg(target_os = "android")]
    pub fn hold_system_fullscreen(&mut self) {
        use sdl2::video::FullscreenType;
        let window = self.backend.window_mut();
        if window.fullscreen_state() == FullscreenType::Desktop {
            return;
        }
        if let Err(e) = window.set_fullscreen(FullscreenType::Desktop) {
            log::warn!("system fullscreen: {e}");
        }
    }

    /// Paint the last [`Self::run_ui`] and present it. `page_at` is the web
    /// view's top-left in physical pixels; the software backend blits the page
    /// there when `page_painted`.
    pub fn paint(&mut self, page_at: (i32, i32), page_painted: bool) {
        self.backend.paint(page_at, page_painted)
    }

    /// Shortest time between two presents: the panel's period on GL, the frame
    /// cap on software (`None` there means uncapped, which is what `max_fps = 0`
    /// asks for).
    pub fn frame_interval(&self) -> Option<Duration> {
        self.backend.frame_interval()
    }

    pub fn destroy(&mut self) {
        self.backend.destroy();
    }

    /// Logical window size (matches SDL mouse-event coordinates).
    pub fn size(&self) -> (u32, u32) {
        self.sdl2_window().size()
    }

    /// Physical (drawable) size in pixels — what the framebuffer and the
    /// browser's rendering context are sized in.
    pub fn drawable_size(&self) -> (u32, u32) {
        self.sdl2_window().drawable_size()
    }

    /// The panel this window is on, in device pixels, and the window's own rect
    /// within it — what the page reads as `screen` and `outerWidth`. SDL reports
    /// display bounds in logical units, so they take the window's own ratio.
    pub fn screen_geometry(&self) -> ((u32, u32), (i32, i32, u32, u32)) {
        let window = self.sdl2_window();
        let (logical_w, logical_h) = window.size();
        let (drawable_w, drawable_h) = window.drawable_size();
        let ratio = |logical: u32, drawable: u32, value: i32| match logical {
            0 => value,
            _ => (value as f64 * drawable as f64 / logical as f64).round() as i32,
        };
        let screen = window
            .display_index()
            .and_then(|index| self.video_subsystem.display_bounds(index))
            .map(|bounds| {
                (
                    ratio(logical_w, drawable_w, bounds.width() as i32).max(1) as u32,
                    ratio(logical_h, drawable_h, bounds.height() as i32).max(1) as u32,
                )
            })
            .unwrap_or((drawable_w, drawable_h));
        let (x, y) = window.position();
        (
            screen,
            (
                ratio(logical_w, drawable_w, x),
                ratio(logical_h, drawable_h, y),
                drawable_w,
                drawable_h,
            ),
        )
    }

    /// The size to reopen at: `None` unless the user resized the window — a
    /// panel-sized or maximized one is not a size to open at.
    pub fn remembered_size(&self) -> Option<(u32, u32)> {
        let window = self.sdl2_window();
        let held =
            window.is_maximized() || window.fullscreen_state() != sdl2::video::FullscreenType::Off;
        let size = window.size();
        (!held && size != self.initial_size).then_some(size)
    }
}

/// Feathering tessellates extra edge triangles — cheap on a GPU, costly in
/// software, so the default follows the renderer. Glyphs antialias regardless.
/// `RETSURF_FEATHERING=0|1` overrides.
fn apply_feathering(ctx: &egui::Context, software: bool) {
    let on = crate::config::env_flag("RETSURF_FEATHERING").unwrap_or(!software);
    ctx.tessellation_options_mut(|o| o.feathering = on);
    log::info!("egui feathering: {on}");
}

/// GL unless the config asks for software; a GL failure falls back, so a device
/// with no driver at all (the Miyoo Mini) lands there without config.
#[cfg(feature = "software")]
fn build_backend(
    video: &VideoSubsystem,
    config: &DisplayConfig,
    max_fps: u32,
    webgl: bool,
    ctx_init: fn(&egui::Context),
) -> Result<Box<dyn WindowBackend>, String> {
    if config.software_render {
        return Ok(Box::new(SoftwareBackend::new(
            video, config, max_fps, webgl, ctx_init,
        )?));
    }
    match GlBackend::new(video, config, webgl, ctx_init) {
        Ok(backend) => Ok(Box::new(backend)),
        Err(e) => {
            log::warn!("GL unavailable ({e}); falling back to software rendering");
            Ok(Box::new(SoftwareBackend::new(
                video, config, max_fps, webgl, ctx_init,
            )?))
        }
    }
}

#[cfg(not(feature = "software"))]
fn build_backend(
    video: &VideoSubsystem,
    config: &DisplayConfig,
    _max_fps: u32,
    webgl: bool,
    ctx_init: fn(&egui::Context),
) -> Result<Box<dyn WindowBackend>, String> {
    Ok(Box::new(GlBackend::new(video, config, webgl, ctx_init)?))
}

fn build_window(
    video_subsystem: &VideoSubsystem,
    config: &DisplayConfig,
    gl: bool,
    size: Option<(u32, u32)>,
) -> Result<sdl2::video::Window, String> {
    let (w, h) = size
        .or_else(|| panel_size(video_subsystem))
        .unwrap_or((config.width, config.height));
    let mut builder: WindowBuilder = video_subsystem.window("unslot browser", w, h);
    if gl {
        builder.opengl();
    }
    builder
        .resizable()
        .build()
        .map_err(|e| format!("failed to build window: {e}"))
}

/// The panel's own size on drivers that own the whole screen: Miyoo's, where a
/// smaller window is drawn centred with a black border (the Flip is 752x560, not
/// the configured 640x480), and the H700's `mali`, which stretches one to the
/// panel's width. `None` elsewhere, where the configured size is a real choice.
fn panel_size(video_subsystem: &VideoSubsystem) -> Option<(u32, u32)> {
    if !matches!(
        video_subsystem.current_video_driver(),
        "Mini" | "mmiyoo" | "mali"
    ) {
        return None;
    }
    // Older builds of this driver leave the mode zeroed; treat an implausibly
    // small one as no answer.
    let mode = video_subsystem.desktop_display_mode(0).ok()?;
    let (w, h) = (u32::try_from(mode.w).ok()?, u32::try_from(mode.h).ok()?);
    (w >= 320 && h >= 240).then(|| {
        log::info!("panel: {w}x{h} from the video driver");
        (w, h)
    })
}

/// Match SDL's text-input state to `active`, idempotently. On Android this
/// raises/hides the soft keyboard and gates `SDL_TEXTINPUT` delivery; the sdl2
/// crate doesn't wrap the calls. Desktop keeps SDL's default and never calls it.
#[allow(dead_code)] // only called on Android; still type-checked on desktop
pub fn set_text_input(active: bool) {
    let cur = text_input_active();
    if active && !cur {
        unsafe { sdl2::sys::SDL_StartTextInput() };
    } else if !active && cur {
        unsafe { sdl2::sys::SDL_StopTextInput() };
    }
}

/// Whether SDL's text input is on; Android's Back can switch it off.
pub fn text_input_active() -> bool {
    let active = unsafe { sdl2::sys::SDL_IsTextInputActive() };
    active == sdl2::sys::SDL_bool::SDL_TRUE
}
