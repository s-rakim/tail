//! Knows which windows are open, which one is in front, and tells the UI.

use super::x::{connect, x, Link};
use super::{apps, Handle};
use crate::{emit, shared};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::xproto::*;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Win {
    pub hwnd: isize,
    pub app: String,
    pub name: String,
    pub title: String,
    pub minimized: bool,
    pub focused: bool,
}

/// The window in front, unless it's one of ours. Menu commands go there.
static FRONT: AtomicU32 = AtomicU32::new(0);
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

pub fn front() -> Handle {
    FRONT.load(SeqCst)
}

pub fn is_fullscreen() -> bool {
    FULLSCREEN.load(SeqCst)
}

pub fn start() {
    std::thread::spawn(|| {
        let Some(l) = connect() else { return };
        let watch = |w: Window| {
            let _ = l.c.change_window_attributes(w, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE));
        };
        watch(l.root);
        let mut known = HashMap::new();
        loop {
            scan(&l, &mut known, watch);
            let _ = l.c.flush();
            if l.c.wait_for_event().is_err() {
                return;
            }
            // Changes come in bursts. Let one finish, then look once.
            std::thread::sleep(Duration::from_millis(40));
            while let Ok(Some(_)) = l.c.poll_for_event() {}
        }
    });
}

pub fn class(l: &Link, w: Window) -> (String, String) {
    let both = l.text(w, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into()).unwrap_or_default();
    let mut parts = both.split('\0');
    let instance = parts.next().unwrap_or_default().to_string();
    let class = parts.next().filter(|c| !c.is_empty()).unwrap_or(&instance).to_string();
    (instance, class)
}

fn is_ours(l: &Link, w: Window) -> bool {
    l.numbers(w, l.a._NET_WM_PID, AtomEnum::CARDINAL).first() == Some(&std::process::id())
}

fn is_desktop(l: &Link, w: Window) -> bool {
    l.numbers(w, l.a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM).contains(&l.a._NET_WM_WINDOW_TYPE_DESKTOP)
}

fn title(l: &Link, w: Window) -> String {
    l.text(w, l.a._NET_WM_NAME, l.a.UTF8_STRING).or_else(|| l.text(w, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())).unwrap_or_default()
}

/// Every window that deserves a dock icon, oldest first, except ours.
pub fn dock_windows(l: &Link) -> Vec<Window> {
    let mut all = l.numbers(l.root, l.a._NET_CLIENT_LIST, AtomEnum::WINDOW);
    all.retain(|w| {
        let kind = l.numbers(*w, l.a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        let part = kind.contains(&l.a._NET_WM_WINDOW_TYPE_DESKTOP) || kind.contains(&l.a._NET_WM_WINDOW_TYPE_DOCK);
        !part && !l.has_state(*w, l.a._NET_WM_STATE_SKIP_TASKBAR) && !is_ours(l, *w)
    });
    all
}

/// Whether a window is an app's main one, and not a question or a fixed little tool.
fn can_fill(l: &Link, w: Window) -> bool {
    let kind = l.numbers(w, l.a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
    let belongs = l.numbers(w, AtomEnum::WM_TRANSIENT_FOR.into(), AtomEnum::WINDOW).first().is_some_and(|o| *o != 0);
    let hints = WmSizeHints::get_normal_hints(&l.c, w).ok().and_then(|h| h.reply().ok()).flatten();
    let fixed = hints.is_some_and(|h| h.min_size.is_some() && h.min_size == h.max_size);
    (kind.is_empty() || kind.contains(&l.a._NET_WM_WINDOW_TYPE_NORMAL)) && !belongs && !fixed
}

fn scan(l: &Link, known: &mut HashMap<Window, (String, String)>, watch: impl Fn(Window)) {
    let active = l.active();
    let open = dock_windows(l);
    // A Save window or a question belongs to the app that's behind it, so that app
    // stays in front as far as the menu bar is concerned.
    if open.contains(&active) {
        FRONT.store(active, SeqCst);
    } else if active == 0 || is_desktop(l, active) || !open.contains(&front()) {
        FRONT.store(0, SeqCst);
    }
    let front = front();
    known.retain(|w, _| open.contains(w));
    // Windows that were here before us keep the size they have.
    static BEGUN: AtomicBool = AtomicBool::new(false);
    if BEGUN.swap(true, SeqCst) && shared().settings.lock().unwrap().full_size {
        open.iter().filter(|w| !known.contains_key(w) && can_fill(l, **w)).for_each(|w| zoom(l, *w, 1));
    }
    let list: Vec<Win> = open
        .into_iter()
        .map(|w| {
            let (app, name) = known
                .entry(w)
                .or_insert_with(|| {
                    watch(w);
                    identify(l, w)
                })
                .clone();
            Win { hwnd: w as isize, app, name, title: title(l, w), minimized: l.has_state(w, l.a._NET_WM_STATE_HIDDEN), focused: w == front }
        })
        .collect();
    let full = active != 0 && !is_ours(l, active) && l.has_state(active, l.a._NET_WM_STATE_FULLSCREEN);
    if FULLSCREEN.swap(full, SeqCst) != full {
        crate::views::set_bars_visible(!full);
    }
    let mut current = shared().windows.lock().unwrap();
    if *current != list {
        *current = list.clone();
        drop(current);
        emit("windows", list);
    }
}

/// Works out which installed app a window belongs to.
fn identify(l: &Link, w: Window) -> (String, String) {
    let (instance, class) = class(l, w);
    let pid = l.numbers(w, l.a._NET_WM_PID, AtomEnum::CARDINAL).first().copied().unwrap_or(0);
    if let Some(app) = apps::owner(&shared().apps.lock().unwrap(), &instance, &class) {
        return (app.id.clone(), app.name.clone());
    }
    let path = program(pid, &class).unwrap_or_else(|| class.clone());
    // Open and Save windows belong to a helper whose name means nothing to anyone.
    let nameless = class.is_empty() || class.to_lowercase().starts_with("xdg-desktop-portal");
    let name = if nameless { title(l, w) } else { name_from_path(&class) };
    (format!("exe:{path}"), name)
}

pub fn is_terminal(w: Handle) -> bool {
    let Some(l) = x().filter(|_| w != 0) else { return false };
    let (instance, class) = class(l, w);
    orchard_core::terminal::is_terminal(&class, &instance)
}

/// The file someone would open to start this program again.
fn program(pid: u32, class: &str) -> Option<String> {
    let proc = Path::new("/proc").join(pid.to_string());
    if class.to_lowercase().ends_with(".exe") {
        // Wine keeps the Windows path as the first thing on the command line.
        let line = std::fs::read(proc.join("cmdline")).ok()?;
        return line.split(|b| *b == 0).map(|a| String::from_utf8_lossy(a).into_owned()).find(|a| a.to_lowercase().ends_with(".exe"));
    }
    // An AppImage runs from a folder that's gone once it quits.
    let around = std::fs::read(proc.join("environ")).unwrap_or_default();
    let image = around.split(|b| *b == 0).find_map(|v| v.strip_prefix(b"APPIMAGE=")).map(|v| String::from_utf8_lossy(v).into_owned());
    image.or_else(|| Some(std::fs::read_link(proc.join("exe")).ok()?.to_string_lossy().into_owned()))
}

/// "C:\\Tools\\syncer.exe" and "/opt/syncer" both read as "Syncer".
pub fn name_from_path(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file.rsplit_once('.').filter(|s| !s.0.is_empty() && s.1.len() < 9).map_or(file, |s| if s.1.eq_ignore_ascii_case("exe") || s.1 == "AppImage" { s.0 } else { file });
    let mut letters = stem.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

/// One of our own windows is asking, so the window manager treats it as if the
/// user had clicked.
const PAGER: u32 = 2;

pub fn activate(w: Handle) {
    super::spaces::follow(w);
    if let Some(l) = x().filter(|_| w != 0) {
        l.tell(w, l.a._NET_ACTIVE_WINDOW, [PAGER, 0, 0, 0, 0]);
    }
}

pub fn minimize(w: Handle) {
    if let Some(l) = x().filter(|_| w != 0) {
        l.tell(w, l.a.WM_CHANGE_STATE, [3, 0, 0, 0, 0]);
    }
}

pub fn close(w: Handle) {
    if let Some(l) = x().filter(|_| w != 0) {
        l.tell(w, l.a._NET_CLOSE_WINDOW, [0, PAGER, 0, 0, 0]);
    }
}

fn zoom(l: &Link, w: Handle, how: u32) {
    l.tell(w, l.a._NET_WM_STATE, [how, l.a._NET_WM_STATE_MAXIMIZED_VERT, l.a._NET_WM_STATE_MAXIMIZED_HORZ, PAGER, 0]);
}

pub fn toggle_zoom(w: Handle) {
    if let Some(l) = x().filter(|_| w != 0) {
        zoom(l, w, 2);
    }
}

/// Snaps a window to one half of the work area.
pub fn tile(w: Handle, left: bool) {
    let Some(l) = x().filter(|_| w != 0) else { return };
    let area = l.numbers(l.root, l.a._NET_WORKAREA, AtomEnum::CARDINAL);
    let [ax, ay, aw, ah] = area.get(..4).and_then(|a| a.try_into().ok()).unwrap_or([0u32; 4]);
    if aw == 0 {
        return;
    }
    zoom(l, w, 0);
    let sides = |prop| -> [i32; 4] { l.numbers(w, prop, AtomEnum::CARDINAL).get(..4).map_or([0; 4], |v| [v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32]) };
    // Frames add to a window; the shadow some apps draw themselves takes away.
    let (frame, shadow) = (sides(l.a._NET_FRAME_EXTENTS), sides(l.a._GTK_FRAME_EXTENTS));
    let half = aw as i32 / 2;
    let x0 = ax as i32 + if left { 0 } else { half } - shadow[0];
    let wide = half - frame[0] - frame[1] + shadow[0] + shadow[1];
    let tall = ah as i32 - frame[2] - frame[3] + shadow[2] + shadow[3];
    // Every field below is present, and the request comes from the user.
    let flags = 1 | 0xf << 8 | PAGER << 12;
    l.tell(w, l.a._NET_MOVERESIZE_WINDOW, [flags, x0 as u32, (ay as i32 - shadow[2]) as u32, wide.max(1) as u32, tall.max(1) as u32]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_programs_from_either_kind_of_path() {
        assert_eq!(name_from_path("C:\\Tools\\syncer.exe"), "Syncer");
        assert_eq!(name_from_path("/home/me/Apps/notes.AppImage"), "Notes");
        assert_eq!(name_from_path("org.gnome.Maps"), "Org.gnome.Maps");
        assert_eq!(name_from_path(""), "");
    }
}
