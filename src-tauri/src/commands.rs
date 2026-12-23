//! Everything the UI can ask for.

use crate::icons::Icon;
use crate::os::{apps, audio, curtain, display, hwnd, input, media, system, taskbar, tracker, tray};
use crate::{apply, emit, files, shared, views, wallpaper, weather};
use orchard_core::{calc, search::score, terminal};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::ipc::Invoke;
use tauri_plugin_dialog::DialogExt;

type Done = Result<(), String>;

pub fn handler() -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        state, ready, backdrop, settings_patch, icon, file_icon, launch, open, reveal, window_do, app_do, media_do, volume, mute,
        brightness, set_brightness, radios, set_radio, keep_awake, power, empty_trash, about, search, menu_do, peek_taskbar, tray_click,
        set_hits, popover_open, popover_show, view_close, view_toggle, settings_open, pick_picture, pick_wallpaper,
        find_places, refresh_weather, chime, quit,
        #[cfg(target_os = "linux")]
        live::wifi_list,
        #[cfg(target_os = "linux")]
        live::wifi_join,
        #[cfg(target_os = "linux")]
        live::sandbox,
        #[cfg(target_os = "linux")]
        live::spaces,
        #[cfg(target_os = "linux")]
        live::space_go,
        #[cfg(target_os = "linux")]
        live::sandbox_set,
        #[cfg(target_os = "linux")]
        live::shots,
        #[cfg(target_os = "linux")]
        live::tray_pick
    ]
}

/// Calls into the system can take a while, and must not hold up the UI thread.
async fn away<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn state() -> Value {
    let s = shared();
    let settings = s.settings.lock().unwrap().clone();
    let screen = views::screen();
    json!({
        "dark": settings.is_dark(system::hour()),
        "settings": settings,
        "apps": *s.apps.lock().unwrap(),
        "windows": *s.windows.lock().unwrap(),
        "media": media::now(),
        "audio": audio::now(),
        "system": system::now(),
        "weather": weather::now(),
        "tray": tray::now(),
        "user": crate::os::user(),
        "os": std::env::consts::OS,
        "keeps": crate::os::keeps(),
        "finder": apps::FINDER,
        "screen": { "w": screen.w as f64 / screen.scale, "h": screen.h as f64 / screen.scale },
    })
}

/// The dock and menu bar each say when they've drawn themselves.
#[tauri::command]
async fn ready(view: String) {
    static WAITING: std::sync::Mutex<[&str; 2]> = std::sync::Mutex::new(["dock", "menubar"]);
    let mut waiting = WAITING.lock().unwrap();
    waiting.iter_mut().filter(|w| **w == view).for_each(|w| *w = "");
    if waiting.iter().all(|w| w.is_empty()) {
        curtain::lift();
    }
}

#[tauri::command]
async fn backdrop() -> Result<Option<wallpaper::Backdrop>, String> {
    let s = views::screen();
    away(move || wallpaper::backdrop((s.w, s.h))).await
}

#[tauri::command]
async fn settings_patch(patch: Value) -> Done {
    away(move || {
        let s = shared();
        let (old, new) = {
            let mut now = s.settings.lock().unwrap();
            let new = now.patched(&patch)?;
            (std::mem::replace(&mut *now, new.clone()), new)
        };
        crate::save(&s.dir, &new)?;
        emit("settings", json!({ "settings": new, "dark": new.is_dark(system::hour()) }));
        if old.launch_at_login != new.launch_at_login {
            system::set_launch_at_login(new.launch_at_login)?;
        }
        if old.dock != new.dock {
            views::layout();
        }
        if old.island.enabled != new.island.enabled {
            views::set_bars_visible(true);
        }
        if old.weather.places != new.weather.places || old.weather.fahrenheit != new.weather.fahrenheit {
            weather::refresh();
        }
        apply(&new);
        if let Some(name) = new.wallpaper.as_ref().filter(|_| old.wallpaper != new.wallpaper) {
            wallpaper::follow_theme(name, new.is_dark(system::hour()), true);
        }
        Ok(())
    })
    .await?
}

#[tauri::command]
async fn icon(id: String) -> Result<Option<Icon>, String> {
    away(move || apps::icon(&shared().dir, &id)).await
}

#[tauri::command]
async fn file_icon(path: String) -> Result<Option<Icon>, String> {
    away(move || apps::file_icon(&path)).await
}

#[tauri::command]
async fn launch(id: String) -> Done {
    away(move || apps::launch(&id)).await?
}

#[tauri::command]
async fn open(what: String) -> Done {
    away(move || apps::open(&what)).await?
}

#[tauri::command]
async fn reveal(path: String) -> Done {
    apps::reveal(&path)
}

#[tauri::command]
async fn window_do(window: isize, action: String) {
    let h = hwnd(window);
    match action.as_str() {
        "focus" => tracker::activate(h),
        "minimize" => tracker::minimize(h),
        "close" => tracker::close(h),
        _ => {}
    }
}

/// Acts on every window an app has open.
#[tauri::command]
async fn app_do(app: String, action: String) {
    let windows = shared().windows.lock().unwrap().clone();
    let mine: Vec<_> = windows.into_iter().filter(|w| w.app == app).collect();
    match action.as_str() {
        "show" => {
            let focused = mine.iter().position(|w| w.focused && !w.minimized);
            // Clicking the app you're already in moves on to its next window.
            let next = match focused {
                Some(i) => mine.get((i + 1) % mine.len()),
                None => mine.iter().find(|w| !w.minimized).or(mine.first()),
            };
            if let Some(w) = next {
                tracker::activate(hwnd(w.hwnd));
            }
        }
        "hide" => mine.iter().for_each(|w| tracker::minimize(hwnd(w.hwnd))),
        "quit" => mine.iter().for_each(|w| tracker::close(hwnd(w.hwnd))),
        _ => {}
    }
}

#[tauri::command]
async fn media_do(action: String, value: Option<f64>) -> Done {
    away(move || media::control(&action, value.unwrap_or(0.0)).map_err(|e| e.message())).await?
}

#[tauri::command]
async fn volume(level: f32) {
    audio::ask(audio::Ask::Level(level));
}

#[tauri::command]
async fn mute(on: bool) {
    audio::ask(audio::Ask::Muted(on));
}

#[tauri::command]
async fn brightness() -> Result<Option<f32>, String> {
    away(display::get).await
}

#[tauri::command]
async fn set_brightness(level: f32) {
    display::set(level);
}

#[tauri::command]
async fn radios() -> Result<system::Radios, String> {
    away(system::radios).await
}

#[tauri::command]
async fn set_radio(wifi: bool, on: bool) -> Done {
    away(move || system::set_radio(wifi, on).map_err(|e| e.message())).await?
}

#[tauri::command]
async fn keep_awake(on: bool) -> Done {
    away(move || system::keep_awake(on)).await
}

#[tauri::command]
async fn power(action: String) -> Done {
    views::close("popover");
    system::power(&action)
}

#[tauri::command]
async fn empty_trash() -> Done {
    away(system::empty_trash).await?
}

#[tauri::command]
async fn about() -> Result<system::About, String> {
    away(system::about).await
}

#[derive(Serialize)]
struct Found {
    sum: Option<String>,
    apps: Vec<String>,
    files: Vec<files::Hit>,
}

#[tauri::command]
async fn search(query: String) -> Result<Found, String> {
    away(move || {
        let looks = shared().settings.lock().unwrap().apps.clone();
        let apps = shared().apps.lock().unwrap();
        let mut hits: Vec<(i32, &apps::App)> = apps
            .iter()
            .filter_map(|a| {
                let renamed = looks.get(&a.id).and_then(|l| l.name.as_deref()).and_then(|n| score(&query, n));
                Some((renamed.max(score(&query, &a.name))?, a))
            })
            .collect();
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        Found {
            sum: calc::evaluate(&query).map(calc::display),
            apps: hits.iter().take(6).map(|h| h.1.id.clone()).collect(),
            files: if query.trim().chars().count() > 1 { files::search(&query, 6) } else { vec![] },
        }
    })
    .await
}

/// Runs a menu bar command in the app that was in front.
#[tauri::command]
async fn menu_do(action: String) -> Done {
    away(move || {
        let front = tracker::front();
        views::close("popover");
        match action.as_str() {
            "minimize" => return tracker::minimize(front),
            "zoom" => return tracker::toggle_zoom(front),
            "close" => return tracker::close(front),
            "left" => return tracker::tile(front, true),
            "right" => return tracker::tile(front, false),
            _ => {}
        }
        let action = match tracker::is_terminal(front).then(|| terminal::chord(&action)) {
            Some(None) => return,
            Some(Some(safe)) => safe.to_string(),
            None => action,
        };
        if !action.starts_with("win+") {
            tracker::activate(front);
            std::thread::sleep(Duration::from_millis(80));
        }
        input::chord(&action);
    })
    .await
}

#[tauri::command]
async fn peek_taskbar() -> bool {
    views::close("popover");
    taskbar::peek()
}

/// `how` is "left", "right" or "double".
#[tauri::command]
async fn tray_click(id: String, how: String) -> Done {
    away(move || {
        views::close("popover");
        // Let our panel go first, or its closing would close the app's menu too.
        std::thread::sleep(Duration::from_millis(60));
        match how.as_str() {
            "double" => tray::double_click(&id),
            how => tray::click(&id, how == "right"),
        }
    })
    .await
}

#[tauri::command]
async fn set_hits(view: String, rects: Vec<[f64; 4]>) {
    views::set_hits(&view, rects);
}

#[tauri::command]
async fn popover_open(kind: String, anchor: Value) {
    views::open_popover(kind, anchor);
}

#[tauri::command]
async fn popover_show(x: f64, y: f64, w: f64, h: f64) {
    views::show_popover(x, y, w, h);
}

#[tauri::command]
async fn view_close(view: String) {
    views::dismiss(&view);
}

#[tauri::command]
async fn view_toggle(view: String) {
    if views::FLEETING.contains(&view.as_str()) {
        views::toggle(&view);
    }
}

#[tauri::command]
async fn settings_open(pane: String) {
    views::close("popover");
    views::open_settings(&pane);
}

async fn pick(title: &'static str) -> Result<Option<std::path::PathBuf>, String> {
    away(move || {
        let kinds = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "ico"];
        let picked = crate::app().dialog().file().set_title(title).add_filter("Pictures", &kinds).blocking_pick_file();
        picked.and_then(|f| f.into_path().ok())
    })
    .await
}

#[tauri::command]
async fn pick_picture() -> Result<Option<String>, String> {
    let Some(path) = pick("Choose an icon").await? else { return Ok(None) };
    let bytes = std::fs::read(&path).map_err(|e| format!("Couldn’t read that picture: {e}"))?;
    wallpaper::thumbnail(&bytes, 256).map(Some).ok_or("That file isn’t a picture Orchard can read".into())
}

#[tauri::command]
async fn pick_wallpaper() -> Result<bool, String> {
    let Some(path) = pick("Choose a wallpaper").await? else { return Ok(false) };
    away(move || wallpaper::use_file(&path)).await?;
    Ok(true)
}

#[tauri::command]
async fn find_places(query: String) -> Result<Vec<orchard_core::settings::Place>, String> {
    away(move || weather::find(&query)).await?
}

#[tauri::command]
async fn refresh_weather() {
    weather::refresh();
}

#[tauri::command]
async fn chime() {
    system::beep();
}

#[tauri::command]
async fn quit() {
    crate::app().exit(0);
}

/// Extras for when Orchard is the whole desktop and Windows isn't there to help.
#[cfg(target_os = "linux")]
mod live {
    use super::{away, Done};
    use crate::os::{mission, sandbox as stick, spaces as desktops, system, tray};
    use crate::views;

    #[tauri::command]
    pub async fn wifi_list() -> Result<Vec<system::Wifi>, String> {
        away(system::wifi_list).await
    }

    #[tauri::command]
    pub async fn wifi_join(name: String, password: Option<String>) -> Done {
        away(move || system::wifi_join(&name, password.as_deref())).await?
    }

    #[tauri::command]
    pub async fn spaces() -> Option<desktops::Spaces> {
        desktops::all()
    }

    #[tauri::command]
    pub async fn space_go(to: u32) {
        desktops::go(to);
    }

    #[tauri::command]
    pub async fn sandbox() -> Result<stick::Sandbox, String> {
        away(stick::now).await
    }

    #[tauri::command]
    pub async fn sandbox_set(what: String, value: String) -> Done {
        away(move || stick::set(&what, &value)).await?
    }

    #[tauri::command]
    pub async fn shots() -> Result<Vec<mission::Shot>, String> {
        away(mission::shots).await
    }

    #[tauri::command]
    pub async fn tray_pick(id: String, row: i32) -> Done {
        views::close("popover");
        away(move || tray::pick(&id, row)).await?
    }
}
