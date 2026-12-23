//! Orchard as a desktop of its own, for the live USB system. Offers the same
//! functions as `win`, on top of X11, D-Bus and the usual Linux tools.

pub mod apps;
pub mod audio;
pub mod display;
pub mod input;
pub mod media;
pub mod mission;
pub mod sandbox;
pub mod ghost;
pub mod spaces;
pub mod system;
pub mod theme;
pub mod tracker;
pub mod tray;
pub mod x;

use gtk::prelude::*;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// A window's id on the X server. Zero means none.
pub type Handle = u32;

pub fn hwnd(raw: isize) -> Handle {
    raw as Handle
}

pub fn raw(h: Handle) -> isize {
    h as isize
}

/// What went wrong, in words.
#[derive(Debug)]
pub struct Fault(String);

impl Fault {
    pub fn message(&self) -> String {
        self.0.clone()
    }
}

impl<E: std::error::Error> From<E> for Fault {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

/// Whether what happens in this session is still there after a restart.
pub fn keeps() -> bool {
    std::fs::read_to_string("/run/tail/mode").is_ok_and(|m| m.trim() == "keep")
}

pub fn user() -> String {
    std::env::var("USER").unwrap_or_default()
}

pub fn data_dir() -> Option<PathBuf> {
    Some(std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from))
}

/// Runs a tool and hands back what it printed, or its complaint.
pub fn run(tool: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(tool).args(args).env("LC_ALL", "C.UTF-8").output().map_err(|e| format!("{tool}: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if said.is_empty() { format!("{tool} didn’t work") } else { said })
}

/// Starts a program and forgets about it, without leaving a zombie behind.
pub fn spawn(tool: &str, args: &[&str]) -> Result<(), String> {
    let mut child = Command::new(tool).args(args).current_dir(home()).spawn().map_err(|e| format!("Couldn’t start {tool}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Downloads a small page of text.
pub fn fetch(url: &str) -> Result<String, String> {
    run("curl", &["-fsSL", "--max-time", "15", "--proto", "=https", url])
}

pub fn session_bus() -> Result<&'static zbus::blocking::Connection, Fault> {
    static BUS: OnceLock<zbus::blocking::Connection> = OnceLock::new();
    if let Some(b) = BUS.get() {
        return Ok(b);
    }
    let bus = zbus::blocking::Connection::session()?;
    Ok(BUS.get_or_init(|| bus))
}

pub fn system_bus() -> Result<&'static zbus::blocking::Connection, Fault> {
    static BUS: OnceLock<zbus::blocking::Connection> = OnceLock::new();
    if let Some(b) = BUS.get() {
        return Ok(b);
    }
    let bus = zbus::blocking::Connection::system()?;
    Ok(BUS.get_or_init(|| bus))
}

/// Puts anything that goes wrong in a window's page in the system log.
pub fn log_page(w: &tauri::WebviewWindow) {
    let _ = w.with_webview(|v| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(s) = WebViewExt::settings(&v.inner()) {
            s.set_enable_write_console_messages_to_stdout(true);
        }
    });
}

/// Tells the window manager our windows are parts of the desktop, which keeps
/// them on top, undecorated and out of Alt Tab. Main thread only.
pub fn adopt(w: &tauri::WebviewWindow) -> Option<isize> {
    log_page(w);
    let win = w.gtk_window().ok()?;
    win.set_type_hint(gtk::gdk::WindowTypeHint::Dock);
    win.stick();
    win.realize();
    let xid = win.window()?.downcast::<gdkx11::X11Window>().ok()?.xid();
    Some(xid as isize)
}

/// Moves and sizes one of our own windows. GTK never makes a fixed window smaller
/// than what it asked for at first, so that has to change along with it.
pub fn set_place(w: &tauri::WebviewWindow, at: (i32, i32), size: (u32, u32)) {
    let own = w.clone();
    let _ = w.run_on_main_thread(move || {
        let Ok(win) = own.gtk_window() else { return };
        let scale = win.scale_factor().max(1);
        let (wide, tall) = (size.0 as i32 / scale, size.1 as i32 / scale);
        win.set_size_request(wide, tall);
        win.resize(wide, tall);
        win.move_(at.0 / scale, at.1 / scale);
    });
}

/// Shows or hides a window without taking the keyboard from anyone.
pub fn show_quietly(w: &tauri::WebviewWindow, _: isize, on: bool) {
    let _ = if on { w.show() } else { w.hide() };
}

/// Points the keyboard at one of our own windows. Window managers don't expect
/// parts of the desktop to want it, so this asks the X server directly.
pub fn take_keyboard(h: isize) {
    std::thread::spawn(move || {
        for _ in 0..40 {
            if x::focus(h as Handle) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    });
}

/// Notes how far starting up got, in the system's own log. The session starts us
/// again if we fail, so there's nobody to tell and no stuck copy to replace.
pub mod startup {
    pub fn make_way() -> bool {
        true
    }
    pub fn begin() {}
    pub fn step(name: &str) {
        eprintln!("{name}");
    }
    pub fn done() {
        eprintln!("up");
    }
}

/// The boot splash covers loading here, so there's nothing to raise or lift.
pub mod curtain {
    pub fn raise() {}
    pub fn lift() {}
}

/// Orchard is the only taskbar on this system, which leaves just the job of
/// keeping maximized windows clear of the dock and menu bar.
pub mod taskbar {
    use super::{run, x};
    use crate::views::Screen;

    pub fn remember() {}
    pub fn hide() {}
    pub fn show() {}
    pub fn release_all() {}
    pub fn start_guard() {}
    pub fn guard(_: u32, _: u32) {}

    pub fn peek() -> bool {
        false
    }

    pub fn set_desktop_icons(visible: bool) {
        use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
        static LAST: AtomicU8 = AtomicU8::new(2);
        if LAST.swap(visible as u8, SeqCst) != visible as u8 {
            let style = if visible { "2" } else { "0" };
            let _ = run("xfconf-query", &["-c", "xfce4-desktop", "-p", "/desktop-icons/style", "-n", "-t", "int", "-s", style]);
        }
    }

    pub fn reserve(window: isize, top: bool, s: &Screen, thickness: i32) {
        x::set_strut(window as u32, top, s, thickness as u32);
    }

    pub fn release(window: isize) {
        x::clear_strut(window as u32);
    }
}
