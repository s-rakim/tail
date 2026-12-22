//! Knows which windows are open, which one is in front, and tells the UI.

use super::{apps, com, hwnd, lights, raw, taskbar};
use crate::{emit, shared};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::*};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Win {
    pub hwnd: isize,
    pub app: String,
    pub name: String,
    pub title: String,
    pub minimized: bool,
    pub focused: bool,
}

static DIRTY: AtomicBool = AtomicBool::new(true);
/// The last window in front that wasn't one of ours. Menu commands go there.
static FRONT: AtomicIsize = AtomicIsize::new(0);
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static KNOWN: RefCell<HashMap<isize, (u32, String, String)>> = RefCell::default();
    /// Every window met so far, for as long as it exists. `None` before the first look.
    static MET: RefCell<Option<HashSet<isize>>> = RefCell::default();
}

pub fn front() -> HWND {
    hwnd(FRONT.load(SeqCst))
}


pub fn start() {
    std::thread::spawn(|| unsafe {
        com();
        lights::create();
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(from, to, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        SetTimer(None, 0, 100, None);
        let (mut msg, mut ticks) = (MSG::default(), 0u32);
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.hwnd.is_invalid() {
                ticks = ticks.wrapping_add(1);
                if DIRTY.swap(false, SeqCst) || ticks % 30 == 0 {
                    scan();
                }
                if ticks % 3 == 0 {
                    lights::sync(true);
                }
                crate::views::hold_places();
                if ticks % 10 == 0 {
                    taskbar::enforce();
                }
            }
            DispatchMessageW(&msg);
        }
    });
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
        return;
    }
    match event {
        EVENT_OBJECT_LOCATIONCHANGE => {
            if raw(h) == FRONT.load(SeqCst) {
                lights::sync(false);
                DIRTY.store(true, SeqCst);
            }
        }
        EVENT_SYSTEM_FOREGROUND => {
            note_front(h);
            lights::sync(true);
            DIRTY.store(true, SeqCst);
        }
        _ => DIRTY.store(true, SeqCst),
    }
}

fn note_front(h: HWND) {
    if pid(h) != std::process::id() && !matches!(class(h).as_str(), "Shell_TrayWnd" | "ForegroundStaging" | "OrchardLights") {
        FRONT.store(raw(h), SeqCst);
    }
}

pub fn pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

pub fn class(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Same test Alt+Tab uses, near enough.
fn belongs_in_dock(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || (owned && !ex.contains(WS_EX_APPWINDOW)) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        cloaked == 0 && GetWindowTextLengthW(h) > 0 && !matches!(class(h).as_str(), "Progman" | "WorkerW")
    }
}

unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
    (*(out.0 as *mut Vec<HWND>)).push(h);
    true.into()
}

/// Every window that deserves a dock icon, front to back, except ours.
pub fn dock_windows() -> Vec<HWND> {
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)) };
    let me = std::process::id();
    all.retain(|h| pid(*h) != me && belongs_in_dock(*h));
    all
}

fn scan() {
    let active = unsafe { GetForegroundWindow() };
    if !active.is_invalid() {
        note_front(active);
    }
    let front = FRONT.load(SeqCst);
    let open = dock_windows();
    fill_new(&open);
    let mut list: Vec<Win> = open
        .into_iter()
        .map(|h| {
            let (app, name) = identify(h);
            Win {
                hwnd: raw(h),
                app,
                name,
                title: title(h),
                minimized: unsafe { IsIconic(h) }.as_bool(),
                focused: raw(h) == front,
            }
        })
        .collect();
    KNOWN.with_borrow_mut(|k| k.retain(|h, _| list.iter().any(|w| w.hwnd == *h)));
    // Oldest first, so dock icons don't shuffle every time focus moves.
    list.sort_by_key(|w| w.hwnd);
    check_fullscreen(active);
    let mut current = shared().windows.lock().unwrap();
    if *current != list {
        *current = list.clone();
        drop(current);
        emit("windows", list);
    }
}

/// Opens apps at full size. Only a window's first appearance counts, so shrinking
/// one, or coming back to its desktop, leaves it as it was.
fn fill_new(open: &[HWND]) {
    let on = shared().settings.lock().unwrap().full_size;
    MET.with_borrow_mut(|met| {
        // Windows that were here before us keep the size they have.
        let Some(met) = met else {
            *met = Some(open.iter().map(|h| raw(*h)).collect());
            return;
        };
        met.retain(|h| unsafe { IsWindow(Some(hwnd(*h))) }.as_bool());
        for h in open {
            if met.insert(raw(*h)) && on && can_fill(*h) {
                let _ = unsafe { ShowWindowAsync(*h, SW_MAXIMIZE) };
            }
        }
    });
}

/// Whether a window is an app's main one, and not a dialog or a fixed little tool.
fn can_fill(h: HWND) -> bool {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        style.contains(WS_MAXIMIZEBOX | WS_THICKFRAME) && !owned && !IsZoomed(h).as_bool() && !IsIconic(h).as_bool()
    }
}

/// Works out which installed app a window belongs to.
fn identify(h: HWND) -> (String, String) {
    let p = pid(h);
    if let Some((_, id, name)) = KNOWN.with_borrow(|k| k.get(&raw(h)).filter(|e| e.0 == p).cloned()) {
        return (id, name);
    }
    let found = resolve(h, p);
    KNOWN.with_borrow_mut(|k| k.insert(raw(h), (p, found.0.clone(), found.1.clone())));
    found
}

fn resolve(h: HWND, p: u32) -> (String, String) {
    let exe = exe_path(p).unwrap_or_default();
    let model = window_model(h).or_else(|| process_model(p));
    let installed = shared().apps.lock().unwrap();
    let explorer = matches!(class(h).as_str(), "CabinetWClass" | "ExploreWClass").then(|| apps::EXPLORER.to_string());
    let by_id = |id: &str| installed.iter().find(|a| a.id.eq_ignore_ascii_case(id));
    let hit = explorer.as_deref().or(model.as_deref()).and_then(by_id).or_else(|| {
        let exe = exe.to_lowercase();
        installed.iter().filter(|a| a.target.as_deref() == Some(&exe)).min_by_key(|a| a.name.len())
    });
    if let Some(app) = hit {
        return (app.id.clone(), app.name.clone());
    }
    let name = if exe.is_empty() { title(h) } else { name_from_path(&exe) };
    (format!("exe:{exe}"), name)
}

/// "C:\\Tools\\syncer.exe" reads as "Syncer".
pub fn name_from_path(exe: &str) -> String {
    let file = exe.rsplit('\\').next().unwrap_or(exe);
    let stem = file.rsplit_once('.').map_or(file, |s| s.0);
    let mut letters = stem.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

pub fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok().map(|_| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub fn is_terminal(h: HWND) -> bool {
    orchard_core::terminal::is_terminal(&class(h), &exe_name(h).unwrap_or_default())
}

pub fn exe_name(h: HWND) -> Option<String> {
    exe_path(pid(h))?.rsplit('\\').next().map(str::to_lowercase)
}

fn window_model(h: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        (!value.is_empty()).then_some(value)
    }
}

fn process_model(pid: u32) -> Option<String> {
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len) = ([0u16; 256], 256u32);
        let r = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(process);
        (r.is_ok() && len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
    }
}

/// Steps out of the way of games and full-screen video.
fn check_fullscreen(h: HWND) {
    let full = unsafe {
        let mut r = RECT::default();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let style = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
        !h.is_invalid()
            && pid(h) != std::process::id()
            && !matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow")
            && !style.contains(WS_CAPTION)
            && GetWindowRect(h, &mut r).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m).as_bool()
            && m.dwFlags & 1 == 1
            && r.left <= m.rcMonitor.left
            && r.top <= m.rcMonitor.top
            && r.right >= m.rcMonitor.right
            && r.bottom >= m.rcMonitor.bottom
    };
    if FULLSCREEN.swap(full, SeqCst) != full {
        crate::views::set_bars_visible(!full);
    }
}

pub fn is_fullscreen() -> bool {
    FULLSCREEN.load(SeqCst)
}

/// Windows only lets the process that had the last input take the foreground,
/// and ours lives in a WebView child process. An empty input event fixes that.
pub fn activate(h: HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
    unsafe {
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

/// Lets another app bring its own window or menu to the front.
pub fn lend_foreground(h: HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
    unsafe {
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
        let _ = AllowSetForegroundWindow(pid(h));
    }
}

pub fn minimize(h: HWND) {
    let _ = unsafe { ShowWindowAsync(h, SW_MINIMIZE) };
}

pub fn system_command(h: HWND, command: u32) {
    let _ = unsafe { PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0)) };
}

pub fn close(h: HWND) {
    system_command(h, SC_CLOSE);
}

pub fn toggle_zoom(h: HWND) {
    system_command(h, if unsafe { IsZoomed(h) }.as_bool() { SC_RESTORE } else { SC_MAXIMIZE });
}

/// Snaps a window to one half of the work area.
pub fn tile(h: HWND, left: bool) {
    unsafe {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m).as_bool() {
            return;
        }
        let _ = ShowWindow(h, SW_RESTORE);
        // Windows have an invisible resize border; push past it so edges meet.
        let (outer, inner) = lights::frame(h);
        let w = (m.rcWork.right - m.rcWork.left) / 2;
        let x = if left { m.rcWork.left } else { m.rcWork.left + w };
        let _ = SetWindowPos(
            h,
            None,
            x - (inner.left - outer.left),
            m.rcWork.top - (inner.top - outer.top),
            w + (inner.left - outer.left) + (outer.right - inner.right),
            m.rcWork.bottom - m.rcWork.top + (inner.top - outer.top) + (outer.bottom - inner.bottom),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
