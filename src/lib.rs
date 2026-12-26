mod browser;
mod config;
mod data;
mod event;
mod logging;
mod media;
mod platform;
mod shell;

/// Build identity for the startup log: the version, plus the `HEAD` short hash
/// and its committer date stamped in by `build.rs`. Both fall back to `unknown`
/// when built without a git checkout.
const BUILD_ID: &str = concat!(
    env!("RETSURF_VERSION"),
    " (",
    env!("RETSURF_GIT_HASH"),
    ", ",
    env!("RETSURF_BUILD_DATE"),
    ")"
);

/// Shared startup for the desktop and Android entry points. Everything
/// platform-specific is `cfg`-gated here.
pub fn run_app() {
    // The guard is this binary under a hidden flag, and must not become a browser.
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    platform::swap_guard::run_if_guard();

    logging::init();
    // As soon as the log runs, so a panic reaches it.
    install_panic_hook();
    log::info!("Init main: unslot browser {BUILD_ID}");

    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("Error initializing crypto provider");
    let mut app_config = config::AppConfig::load();
    logging::set_level(app_config.debug.log_level);
    platform::startup::prepare(&mut app_config);
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    platform::swap_guard::start(app_config.performance.swap_tuning, &config::data_dir());

    // Before SDL and Servo allocate anything: the knobs only bind what comes after.
    platform::heap::tune(browser::memory::resolve(
        app_config.performance.memory_profile,
    ));

    let mut sdl = sdl2::init().expect("Error initializing SDL");
    shell::App::new(&mut sdl, app_config)
        .expect("Error initializing app")
        .run();
}

/// Logs each panic with its backtrace, then hands it to the default hook.
fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // The governor is machine-wide; leaving it raised costs battery until
        // the next reboot.
        platform::cpufreq::restore();
        let backtrace = std::backtrace::Backtrace::force_capture();
        // Android has no stderr, so a panic in a Servo thread would otherwise
        // vanish silently; the logger reaches logcat.
        log::error!("{info}\n\nbacktrace:\n{backtrace}");
        default(info);
    }));
}
