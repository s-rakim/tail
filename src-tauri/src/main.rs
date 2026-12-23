#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("Orchard runs on Windows, and on Linux as part of Orchard Live.");

mod commands;
mod files;
mod icons;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod startup;
#[cfg(all(test, windows))]
mod tests;
mod views;
mod wallpaper;
mod weather;
#[cfg(windows)]
mod win;

// Both offer the same functions, so everything else just asks `os`.
#[cfg(target_os = "linux")]
use linux::{self as os, startup};
#[cfg(windows)]
use win as os;

use orchard_core::settings::Settings;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use os::{apps, audio, curtain, display, input, media, system, taskbar, theme, tracker, tray};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

pub struct Shared {
    pub dir: PathBuf,
    pub settings: Mutex<Settings>,
    pub apps: Mutex<Vec<apps::App>>,
    pub windows: Mutex<Vec<tracker::Win>>,
    pub popover: Mutex<Option<String>>,
}

impl Shared {
    fn new(dir: PathBuf, settings: Settings, apps: Vec<apps::App>) -> Self {
        Self { dir, settings: Mutex::new(settings), apps: Mutex::new(apps), windows: Mutex::default(), popover: Mutex::default() }
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static SHARED: OnceLock<Shared> = OnceLock::new();

pub fn app() -> &'static AppHandle {
    APP.get().expect("set in setup")
}

#[cfg(all(test, windows))]
pub fn share_for_tests() {
    let _ = SHARED.set(Shared::new(std::env::temp_dir(), Settings::default(), vec![]));
}

pub fn shared() -> &'static Shared {
    SHARED.get().expect("set in setup")
}

pub fn emit(event: &str, payload: impl Serialize + Clone) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload);
    }
}

pub fn emit_to(label: &str, event: &str, payload: impl Serialize + Clone) {
    let _ = app().emit_to(label, event, payload);
}

/// True when Windows started us as part of signing in.
fn at_login(args: &[String]) -> bool {
    args.iter().any(|a| a == "--login")
}

/// Writes beside the old file, then swaps, so a crash can't leave half of one.
pub fn save(dir: &std::path::Path, s: &Settings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    let (file, part) = (dir.join("settings.json"), dir.join("settings.part"));
    std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &file)).map_err(|e| format!("Couldn’t save settings: {e}"))
}

/// Makes the machine match the settings. Safe to call as often as you like.
pub fn apply(s: &Settings) {
    use std::sync::atomic::Ordering::Relaxed;
    input::VOLUME_KEYS.store(s.volume_keys, Relaxed);
    input::SPOTLIGHT_KEY.store(s.spotlight_key, Relaxed);
    input::MAC_KEYS.store(s.mac_shortcuts, Relaxed);
    if s.hide_taskbar {
        taskbar::hide();
    } else {
        taskbar::show();
    }
    taskbar::set_desktop_icons(!s.hide_desktop_icons);
    if s.color_windows {
        theme::apply(&shared().dir, s.is_dark(system::hour()), &s.accent);
    } else {
        theme::restore(&shared().dir);
    }
    #[cfg(target_os = "linux")]
    {
        theme::text(&s.font, s.text_size);
        theme::motion(s.motion);
        views::zoom_settings(s.text_size);
    }
    if let Some(name) = &s.wallpaper {
        wallpaper::follow_theme(name, s.is_dark(system::hour()), false);
    }
}

fn setup(handle: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    startup::step("reading settings");
    let _ = APP.set(handle.clone());
    let dir = handle.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let mut settings = std::fs::read_to_string(dir.join("settings.json")).map(|t| Settings::parse(&t)).unwrap_or_default();
    startup::step("listing apps");
    let installed = apps::installed();
    if settings.dock.pinned.is_empty() {
        settings.dock.pinned = apps::starter_dock(&installed);
    }
    // Windows always has a picture up already. Here it's up to us.
    #[cfg(target_os = "linux")]
    let bare = settings.wallpaper.is_none() && theme::wallpaper().is_none();
    #[cfg(target_os = "linux")]
    if bare {
        settings.wallpaper = Some("ribbon".into());
    }
    let welcome = settings.greet(at_login(&std::env::args().collect::<Vec<_>>()));
    #[cfg(windows)]
    let bare = false;
    if welcome || bare {
        save(&dir, &settings)?;
    }
    let _ = SHARED.set(Shared::new(dir, settings.clone(), installed));

    // Windows first: if the web view can't start, the taskbar stays untouched.
    #[cfg(target_os = "linux")]
    theme::pin_own_text();
    startup::step("opening windows");
    views::create()?;
    startup::step("taking over the taskbar");
    taskbar::remember();
    apply(&settings);
    #[cfg(target_os = "linux")]
    if bare {
        wallpaper::follow_theme("ribbon", settings.is_dark(system::hour()), true);
    }
    taskbar::start_guard();
    #[cfg(target_os = "linux")]
    os::ghost::start();
    startup::step("placing the dock and menu bar");
    views::layout();
    for label in views::FLOATING {
        views::click_through(label, true);
    }
    views::set_bars_visible(true);

    startup::step("starting services");
    audio::start();
    media::start();
    display::start();
    system::start();
    weather::start();
    tracker::start();
    tray::start();
    input::start();
    let p = handle.path();
    files::start([p.desktop_dir(), p.document_dir(), p.download_dir(), p.picture_dir(), p.audio_dir(), p.video_dir()].into_iter().flatten().collect());
    std::thread::spawn(housekeeping);

    #[cfg(windows)]
    {
        startup::step("adding the tray icon");
        tray_icon(handle)?;
    }
    if welcome {
        views::open_settings("welcome");
    }
    startup::done();
    Ok(())
}

/// Orchard's own icon in the Windows tray, for when the menu bar is out of reach.
#[cfg(windows)]
fn tray_icon(handle: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::with_items(
        handle,
        &[&MenuItem::with_id(handle, "settings", "Settings…", true, None::<&str>)?, &MenuItem::with_id(handle, "quit", "Quit Orchard", true, None::<&str>)?],
    )?;
    let mut tray = tauri::tray::TrayIconBuilder::new().tooltip("Orchard").menu(&menu).on_menu_event(|app, e| match e.id.as_ref() {
        "quit" => app.exit(0),
        _ => views::open_settings("appearance"),
    });
    if let Some(icon) = handle.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(handle)?;
    Ok(())
}

/// Slow checks: new wallpaper, changed resolution, dusk and dawn, new apps.
fn housekeeping() {
    let mut round = 0u32;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        round += 1;
        // Explorer redraws its desktop now and then, icons and all.
        if shared().settings.lock().unwrap().hide_desktop_icons {
            taskbar::set_desktop_icons(false);
        }
        let s = views::screen();
        if wallpaper::changed((s.w, s.h)) {
            emit("backdrop", wallpaper::backdrop((s.w, s.h)));
        }
        views::follow_screen();
        if round % 15 == 0 {
            let settings = shared().settings.lock().unwrap().clone();
            if settings.appearance == orchard_core::settings::Appearance::Auto {
                apply(&settings);
                emit("dark", settings.is_dark(system::hour()));
            }
        }
        if round % apps::RECHECK == 0 {
            let found = apps::installed();
            let mut known = shared().apps.lock().unwrap();
            if !found.is_empty() && *known != found {
                *known = found.clone();
                drop(known);
                emit("apps", found);
            }
        }
    }
}

fn tidy_up() {
    tray::stop();
    taskbar::set_desktop_icons(true);
    taskbar::release_all();
    taskbar::show();
    theme::restore(&shared().dir);
}

/// Where settings live, for the few moments that come before Tauri can say.
fn early_dir() -> Option<PathBuf> {
    Some(os::data_dir()?.join("app.orchard.desktop"))
}

fn wants_startup_screen() -> bool {
    let text = early_dir().and_then(|d| std::fs::read_to_string(d.join("settings.json")).ok()).unwrap_or_default();
    Settings::parse(&text).startup_screen
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, pid, state] = args.as_slice() {
        if flag == "--guard" {
            return taskbar::guard(pid.parse().unwrap_or(0), state.parse().unwrap_or(0));
        }
    }
    if args.iter().any(|a| a == "--restore") {
        let _ = system::set_launch_at_login(false);
        if let Some(dir) = early_dir() {
            theme::restore(&dir);
            // The announcement goes out on its own thread; let it.
            std::thread::sleep(Duration::from_millis(400));
        }
        return;
    }
    if startup::make_way() {
        startup::begin();
        startup::step("starting the web view");
    }
    if at_login(&args) && wants_startup_screen() {
        curtain::raise();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_, args, _| {
            // Opening Orchard again means "show me something", unless it's Windows doing it.
            if !at_login(&args) {
                views::open_settings("appearance");
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(commands::handler())
        .setup(|app| setup(app.handle()))
        .on_window_event(|w, e| {
            if let WindowEvent::Focused(false) = e {
                if views::FLEETING.contains(&w.label()) {
                    views::close(w.label());
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Orchard couldn’t start")
        .run(|_, e| {
            if let RunEvent::Exit = e {
                tidy_up();
            }
        });
}
