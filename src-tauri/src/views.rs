//! Our own windows: where they sit, when they show, which parts take clicks.

use crate::os::{self, input, raw, taskbar, tracker};
use crate::{app, emit_to, shared};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MENUBAR: f64 = 32.0;
const ISLAND: (f64, f64) = (620.0, 260.0);
/// Mostly empty windows that float over other apps.
pub const FLOATING: [&str; 2] = ["dock", "island"];
const BARS: [&str; 3] = ["menubar", "dock", "island"];
/// Windows that close as soon as you click somewhere else.
pub const FLEETING: [&str; 4] = ["popover", "spotlight", "launchpad", "mission"];

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f64,
}

#[derive(Default)]
struct Place {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    hits: Vec<[f64; 4]>,
}

static BARS_ON: AtomicBool = AtomicBool::new(false);
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
static PLACES: Mutex<Option<HashMap<String, Place>>> = Mutex::new(None);
static CLOSED: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// Each window's handle, noted on the main thread as it's made.
static HANDLES: Mutex<Vec<(&str, isize)>> = Mutex::new(vec![]);

pub fn screen() -> Screen {
    SCREEN.lock().unwrap().unwrap_or(Screen { w: 1920, h: 1080, scale: 1.0, ..Default::default() })
}

fn window(label: &str) -> Option<WebviewWindow> {
    app().get_webview_window(label)
}

fn handle(label: &str) -> Option<isize> {
    HANDLES.lock().unwrap().iter().find(|h| h.0 == label).map(|h| h.1)
}

/// Lets the smoke test look inside the pages. Not compiled into real builds.
/// What every window of ours has in common: it only ever shows our own pages, even
/// if someone drops a link on it.
fn guarded<'a>(b: WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle>) -> WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle> {
    let b = b.on_navigation(|to| to.scheme() == "tauri" || matches!(to.host_str(), Some("tauri.localhost" | "localhost")));
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("ORCHARD_INSPECT_PORT") {
        return b.additional_browser_args(&format!("--remote-debugging-port={port}"));
    }
    b
}

/// System Settings is an ordinary window, so its text can grow with the rest.
#[cfg(target_os = "linux")]
pub fn zoom_settings(percent: u32) {
    if let Some(w) = app().get_webview_window("settings") {
        let _ = w.set_zoom(percent as f64 / 100.0);
    }
}

pub fn create() -> tauri::Result<()> {
    for label in BARS.into_iter().chain(FLEETING) {
        // Windows has its own Mission Control.
        if label == "mission" && cfg!(windows) {
            continue;
        }
        let bar = BARS.contains(&label);
        let w = guarded(WebviewWindowBuilder::new(app(), label, WebviewUrl::App(format!("{label}.html").into())))
            .title("Orchard")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .focused(false)
            .focusable(!bar)
            .build()?;
        if let Some(h) = os::adopt(&w) {
            HANDLES.lock().unwrap().push((label, h));
        }
    }
    Ok(())
}

/// Places everything for the current screen and settings.
pub fn layout() {
    let Some(monitor) = window("menubar").and_then(|w| w.primary_monitor().ok().flatten()) else { return };
    let (at, size, scale) = (monitor.position(), monitor.size(), monitor.scale_factor());
    let s = Screen { x: at.x, y: at.y, w: size.width, h: size.height, scale };
    *SCREEN.lock().unwrap() = Some(s);
    let settings = shared().settings.lock().unwrap().clone();
    let px = |v: f64| (v * scale).round() as i32;
    let dock_h = px(settings.dock.magnified.max(settings.dock.size) as f64 + 96.0);
    place("menubar", s.x, s.y, s.w as i32, px(MENUBAR));
    place("dock", s.x, s.y + s.h as i32 - dock_h, s.w as i32, dock_h);
    place("island", s.x + (s.w as i32 - px(ISLAND.0)) / 2, s.y, px(ISLAND.0), px(ISLAND.1));
    place("launchpad", s.x, s.y, s.w as i32, s.h as i32);
    place("mission", s.x, s.y, s.w as i32, s.h as i32);
    let (sw, sh) = (px(760.0), px(560.0));
    place("spotlight", s.x + (s.w as i32 - sw) / 2, s.y + (s.h as f64 * 0.16) as i32, sw, sh);

    if let Some(h) = handle("menubar") {
        taskbar::reserve(h, true, &s, px(MENUBAR));
    }
    // The dock floats over apps and never claims room of its own, so windows reach
    // the bottom of the screen. This lets go of any an earlier version had.
    if let Some(h) = handle("dock") {
        taskbar::release(h);
    }
    crate::emit("screen", json!({ "w": s.w as f64 / scale, "h": s.h as f64 / scale }));
}

fn place(label: &str, x: i32, y: i32, w: i32, h: i32) {
    // Written down before the move. The other way round, `hold_places` could look
    // in between and put the window back where it was.
    {
        let mut places = PLACES.lock().unwrap();
        let p = places.get_or_insert_default().entry(label.into()).or_default();
        (p.x, p.y, p.w, p.h) = (x, y, w, h);
    }
    if let Some(win) = window(label) {
        os::set_place(&win, (x, y), (w.max(1) as u32, h.max(1) as u32));
    }
}

/// Windows nudges every window when the usable screen area changes, ours too,
/// even though we're the reason it changed. This puts them back.
#[cfg(windows)]
pub fn hold_places() {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    if BARS_ON.load(SeqCst) {
        for label in ["menubar", "dock"] {
            if handle(label).is_some_and(|h| !unsafe { IsWindowVisible(os::hwnd(h)) }.as_bool()) {
                set_bars_visible(true);
            }
        }
    }
    let places: Vec<(String, RECT)> = {
        let all = PLACES.lock().unwrap();
        let Some(all) = all.as_ref() else { return };
        all.iter().map(|(l, p)| (l.clone(), RECT { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h })).collect()
    };
    for (label, want) in places {
        let Some(h) = handle(&label) else { continue };
        let mut now = RECT::default();
        unsafe {
            if want.right > want.left && GetWindowRect(os::hwnd(h), &mut now).is_ok() && now != want {
                let (w, h2) = (want.right - want.left, want.bottom - want.top);
                let _ = SetWindowPos(os::hwnd(h), None, want.left, want.top, w, h2, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
}

/// Lays everything out again if the resolution or scaling changed.
pub fn follow_screen() {
    let Some(m) = window("menubar").and_then(|w| w.primary_monitor().ok().flatten()) else { return };
    let now = Screen { x: m.position().x, y: m.position().y, w: m.size().width, h: m.size().height, scale: m.scale_factor() };
    if now != screen() {
        layout();
    }
}

pub fn set_bars_visible(on: bool) {
    BARS_ON.store(on, SeqCst);
    let island = shared().settings.lock().unwrap().island.enabled;
    for label in BARS {
        let show = on && (label != "island" || island);
        if let (Some(w), Some(h)) = (window(label), handle(label)) {
            os::show_quietly(&w, h, show);
        }
    }
}

pub fn set_hits(label: &str, rects: Vec<[f64; 4]>) {
    #[cfg(target_os = "linux")]
    if let Some(h) = handle(label) {
        os::x::shape(h, &rects, screen().scale);
    }
    PLACES.lock().unwrap().get_or_insert_default().entry(label.into()).or_default().hits = rects;
}

#[cfg(windows)]
pub fn hits(label: &str, x: i32, y: i32) -> bool {
    let scale = screen().scale;
    let places = PLACES.lock().unwrap();
    let Some(p) = places.as_ref().and_then(|p| p.get(label)) else { return false };
    let (x, y) = ((x - p.x) as f64 / scale, (y - p.y) as f64 / scale);
    p.hits.iter().any(|[l, t, w, h]| x >= *l && x < l + w && y >= *t && y < t + h)
}

/// A screen position as the page inside that window would measure it.
#[cfg(windows)]
pub fn inside(label: &str, x: i32) -> f64 {
    let left = PLACES.lock().unwrap().as_ref().and_then(|p| p.get(label)).map_or(0, |p| p.x);
    (x - left) as f64 / screen().scale
}

pub fn click_through(label: &str, on: bool) {
    #[cfg(windows)]
    if let Some(h) = handle(label) {
        os::pass_clicks(h, on);
    }
    // X11 lets clicks through by shape, which `set_hits` fills in.
    #[cfg(target_os = "linux")]
    if on {
        set_hits(label, vec![]);
    }
    if on {
        // The page never sees the pointer leave once clicks pass through it.
        emit_to(label, "leave", ());
    }
}

/// 0 top left, 1 top right, 2 bottom left, 3 bottom right.
pub fn corner_at(x: i32, y: i32) -> Option<usize> {
    let s = screen();
    let (l, r) = (x <= s.x + 1, x >= s.x + s.w as i32 - 2);
    let (t, b) = (y <= s.y + 1, y >= s.y + s.h as i32 - 2);
    match (l, r, t, b) {
        (true, _, true, _) => Some(0),
        (_, true, true, _) => Some(1),
        (true, _, _, true) => Some(2),
        (_, true, _, true) => Some(3),
        _ => None,
    }
}

pub fn run_corner(action: &str) {
    match action {
        "mission" => input::chord("win+tab"),
        "desktop" => input::chord("win+d"),
        "launchpad" => toggle("launchpad"),
        "lock" => drop(os::system::power("lock")),
        _ => {}
    }
}

/// Asks the popover page to draw something. It measures itself, then calls
/// `popover_show` with the size it needs.
pub fn open_popover(kind: String, anchor: Value) {
    let just_closed = CLOSED.lock().unwrap().take().is_some_and(|(k, at)| k == kind && at.elapsed() < Duration::from_millis(250));
    let same = shared().popover.lock().unwrap().as_ref() == Some(&kind);
    if just_closed || same {
        return close("popover");
    }
    *shared().popover.lock().unwrap() = Some(kind.clone());
    crate::emit("popover", json!({ "kind": kind, "anchor": anchor }));
}

pub fn show_popover(x: f64, y: f64, w: f64, h: f64) {
    if shared().popover.lock().unwrap().is_none() {
        return;
    }
    let s = screen();
    let px = |v: f64| (v * s.scale).round() as i32;
    let left = px(x).clamp(0, (s.w as i32 - px(w)).max(0));
    place("popover", s.x + left, s.y + px(y).max(0), px(w), px(h));
    show("popover");
}

pub fn show(label: &str) {
    if label == "spotlight" {
        crate::files::refresh();
    }
    if let Some(w) = window(label) {
        let _ = w.show();
        if let Some(h) = handle(label) {
            os::take_keyboard(h);
        }
        let _ = w.set_focus();
        emit_to(label, "shown", ());
    }
}

pub fn close(label: &str) {
    if label == "popover" {
        if let Some(kind) = shared().popover.lock().unwrap().take() {
            *CLOSED.lock().unwrap() = Some((kind, Instant::now()));
            crate::emit("popover-closed", ());
        }
    }
    if let Some(w) = window(label) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            emit_to(label, "hidden", ());
        }
    }
}

/// Closes and hands the keyboard back to whatever app was in use.
pub fn dismiss(label: &str) {
    close(label);
    let front = tracker::front();
    if raw(front) != 0 {
        tracker::activate(front);
    }
}

pub fn toggle(label: &str) {
    if window(label).is_some_and(|w| w.is_visible().unwrap_or(false)) {
        dismiss(label);
    } else {
        show(label);
    }
}

pub fn open_settings(pane: &str) {
    if let Some(w) = window("settings") {
        emit_to("settings", "pane", pane);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Asked twice in a row, a second window would be built over the first.
    static BUILDING: AtomicBool = AtomicBool::new(false);
    if BUILDING.swap(true, SeqCst) {
        return;
    }
    let pane = pane.to_string();
    // Building a window from a command would deadlock the event loop on Windows.
    std::thread::spawn(move || {
        // Fit between the menu bar and the dock, however small the screen is.
        let s = screen();
        let dock = shared().settings.lock().unwrap().dock.clone();
        let below = if dock.autohide { 0.0 } else { dock.size as f64 + 26.0 };
        let (free_w, free_h) = (s.w as f64 / s.scale, s.h as f64 / s.scale - MENUBAR - below);
        #[cfg(target_os = "linux")]
        let grow = shared().settings.lock().unwrap().text_size as f64 / 100.0;
        #[cfg(windows)]
        let grow = 1f64;
        let (w, h) = ((860.0 * grow).min(free_w - 40.0), (640.0 * grow).min(free_h - 32.0));
        let url = WebviewUrl::App(format!("settings.html#{pane}").into());
        let built = guarded(WebviewWindowBuilder::new(app(), "settings", url))
            .title("System Settings")
            .decorations(false)
            .transparent(true)
            .shadow(true)
            .inner_size(w, h)
            .min_inner_size(w.min(720.0), h.min(480.0))
            .position(s.x as f64 / s.scale + (free_w - w) / 2.0, s.y as f64 / s.scale + MENUBAR + (free_h - h) / 2.0)
            .build();
        BUILDING.store(false, SeqCst);
        if let Ok(w) = built {
            #[cfg(target_os = "linux")]
            os::log_page(&w);
            #[cfg(target_os = "linux")]
            zoom_settings(shared().settings.lock().unwrap().text_size);
            let _ = w.set_focus();
        }
    });
}
