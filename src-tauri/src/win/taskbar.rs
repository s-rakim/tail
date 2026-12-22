//! Hides the Windows taskbar, keeps screen space free for ours, and makes sure
//! everything comes back if Orchard goes away.

use super::{hwnd, wide};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static HIDDEN: AtomicBool = AtomicBool::new(false);
static PEEKING: AtomicBool = AtomicBool::new(false);
/// Taskbar state before we touched it, plus one. Zero means not saved.
static ORIGINAL: AtomicU32 = AtomicU32::new(0);
static BARS: Mutex<Vec<isize>> = Mutex::new(vec![]);

fn data() -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() }
}

/// Explorer's own taskbar. Other docks put up stand-ins like ours, and passing
/// messages to one that passes them back would go round forever.
pub fn main_taskbar() -> Option<HWND> {
    let mut after = None;
    while let Ok(next) = unsafe { FindWindowExW(None, after, wide("Shell_TrayWnd").ptr(), None) } {
        if super::tracker::exe_name(next).as_deref() == Some("explorer.exe") {
            return Some(next);
        }
        after = Some(next);
    }
    None
}

/// App bar requests go to whichever taskbar window comes first, and only
/// Explorer's can act on them. So put it first for the moment that takes.
unsafe fn app_bar(message: u32, data: *mut APPBARDATA) -> usize {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let first = |w: HWND| {
        let _ = SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    };
    let ours = super::tray::window();
    if let Some(real) = main_taskbar() {
        first(real);
    }
    let answer = SHAppBarMessage(message, data);
    if ours != 0 {
        first(hwnd(ours));
    }
    answer
}

fn taskbars() -> Vec<HWND> {
    let mut found: Vec<HWND> = main_taskbar().into_iter().collect();
    unsafe {
        let mut after = None;
        while let Ok(next) = FindWindowExW(None, after, wide("Shell_SecondaryTrayWnd").ptr(), None) {
            found.push(next);
            after = Some(next);
        }
    }
    found
}

fn set_state(state: u32) {
    let mut d = data();
    d.hWnd = taskbars().first().copied().unwrap_or_default();
    d.lParam = LPARAM(state as isize);
    unsafe { app_bar(ABM_SETSTATE, &mut d) };
}

/// Notes how the taskbar was set up, before anything of ours changes it.
pub fn remember() {
    let state = unsafe { app_bar(ABM_GETSTATE, &mut data()) } as u32;
    ORIGINAL.store(state + 1, SeqCst);
}

pub fn hide() {
    HIDDEN.store(true, SeqCst);
    PEEKING.store(false, SeqCst);
    // Auto-hide first, otherwise Windows keeps the strip of screen reserved.
    set_state(ABS_AUTOHIDE);
    enforce();
}

/// Explorer brings its taskbar back when it restarts, so this runs on a timer.
pub fn enforce() {
    if HIDDEN.load(SeqCst) && !PEEKING.load(SeqCst) {
        for bar in taskbars() {
            unsafe {
                if IsWindowVisible(bar).as_bool() {
                    let _ = ShowWindow(bar, SW_HIDE);
                }
            }
        }
    }
}

fn reveal() {
    for bar in taskbars() {
        let _ = unsafe { ShowWindow(bar, SW_SHOWNOACTIVATE) };
    }
}

pub fn show() {
    if HIDDEN.swap(false, SeqCst) {
        reveal();
        set_state(ORIGINAL.load(SeqCst).saturating_sub(1));
    }
}

/// Shows or hides the shortcuts on the Windows desktop. Only the view is hidden;
/// the files stay put.
pub fn set_desktop_icons(visible: bool) {
    unsafe {
        let holder = |parent: HWND| FindWindowExW(Some(parent), None, wide("SHELLDLL_DefView").ptr(), None).ok();
        // They hang off Progman, or off a WorkerW once a wallpaper has faded in.
        let mut view = FindWindowW(wide("Progman").ptr(), None).ok().and_then(holder);
        let mut after = None;
        while view.is_none() {
            let Ok(next) = FindWindowExW(None, after, wide("WorkerW").ptr(), None) else { break };
            view = holder(next);
            after = Some(next);
        }
        if let Some(list) = view.and_then(|v| FindWindowExW(Some(v), None, wide("SysListView32").ptr(), None).ok()) {
            if IsWindowVisible(list).as_bool() != visible {
                let _ = ShowWindow(list, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
}

/// Shows or re-hides the Windows taskbar, for when its tray icons are needed.
pub fn peek() -> bool {
    if !HIDDEN.load(SeqCst) {
        return false;
    }
    let on = !PEEKING.fetch_xor(true, SeqCst);
    if on {
        set_state(ABS_ALWAYSONTOP);
        reveal();
    } else {
        set_state(ABS_AUTOHIDE);
        enforce();
    }
    on
}

/// Reserves a strip along the top or bottom so maximised windows stay clear.
pub fn reserve(window: isize, top: bool, s: &crate::views::Screen, thickness: i32) {
    let screen = RECT { left: s.x, top: s.y, right: s.x + s.w as i32, bottom: s.y + s.h as i32 };
    let mut bars = BARS.lock().unwrap();
    let mut d = data();
    d.hWnd = hwnd(window);
    unsafe {
        if !bars.contains(&window) {
            d.uCallbackMessage = WM_APP + 77;
            if app_bar(ABM_NEW, &mut d) == 0 {
                return;
            }
            bars.push(window);
        }
        d.uEdge = if top { ABE_TOP } else { ABE_BOTTOM };
        d.rc = screen;
        if top {
            d.rc.bottom = screen.top + thickness;
        } else {
            d.rc.top = screen.bottom - thickness;
        }
        app_bar(ABM_SETPOS, &mut d);
    }
}

pub fn release(window: isize) {
    let mut bars = BARS.lock().unwrap();
    if let Some(i) = bars.iter().position(|b| *b == window) {
        bars.remove(i);
        let mut d = data();
        d.hWnd = hwnd(window);
        unsafe { app_bar(ABM_REMOVE, &mut d) };
    }
}

pub fn release_all() {
    let bars = BARS.lock().unwrap().clone();
    bars.into_iter().for_each(release);
}

/// A second copy of Orchard that waits for the first to end, however it ends,
/// and puts the taskbar back.
pub fn start_guard() {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return };
    let state = ORIGINAL.load(SeqCst).saturating_sub(1);
    let _ = std::process::Command::new(exe)
        .args(["--guard", &std::process::id().to_string(), &state.to_string()])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
}

pub fn guard(pid: u32, state: u32) {
    unsafe {
        if let Ok(parent) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(parent, INFINITE);
        }
    }
    reveal();
    set_desktop_icons(true);
    set_state(state);
}
