//! Hidden apps: the ones that live in the Windows tray.
//!
//! Apps talk to the tray by sending messages to whichever `Shell_TrayWnd`
//! window comes first. We put up our own in front, note what's said, and pass
//! every message on, so Windows' tray stays correct and takes over seamlessly
//! when Orchard quits.

use super::{apps, com, hwnd, raw, tracker, wide};
use crate::{emit, shared};
use orchard_core::tray::{callback, is_built_in, parse, Action, Notice};
use serde::Serialize;
use std::sync::atomic::{AtomicIsize, Ordering::*};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Extra {
    /// Unique while the app is running.
    pub id: String,
    /// The program's path in lower case. This is what "keep in menu bar" remembers.
    pub exe: String,
    pub name: String,
    pub tip: String,
    pub icon: Option<String>,
    #[serde(skip)]
    hwnd: isize,
    #[serde(skip)]
    uid: u32,
    #[serde(skip)]
    guid: Option<[u8; 16]>,
    #[serde(skip)]
    callback: u32,
    #[serde(skip)]
    version: u32,
    #[serde(skip)]
    hidden: bool,
}

static EXTRAS: Mutex<Vec<Extra>> = Mutex::new(vec![]);
static OURS: AtomicIsize = AtomicIsize::new(0);

pub fn now() -> Vec<Extra> {
    EXTRAS.lock().unwrap().iter().filter(|e| !e.hidden && e.callback != 0).cloned().collect()
}

pub fn window() -> isize {
    OURS.load(SeqCst)
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        com();
        let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let class = wide("Shell_TrayWnd");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: class.ptr(), ..Default::default() });
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let Ok(w) = CreateWindowExW(ex, class.ptr(), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None) else { return };
        OURS.store(raw(w), SeqCst);
        stay_first(w);
        // Apps answer this by adding their icons again, as if Explorer restarted.
        let hello = RegisterWindowMessageW(windows::core::w!("TaskbarCreated"));
        let _ = SendNotifyMessageW(HWND_BROADCAST, hello, WPARAM(0), LPARAM(0));
        SetTimer(Some(w), 1, 500, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

unsafe fn stay_first(w: HWND) {
    if FindWindowW(windows::core::w!("Shell_TrayWnd"), None).is_ok_and(|f| f != w) {
        let _ = SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

unsafe extern "system" fn on_message(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            let data = &*(lp.0 as *const COPYDATASTRUCT);
            // 1 is a tray icon, 0 an app bar, 3 "where is my icon?".
            let heard = data.dwData == 1
                && !data.lpData.is_null()
                && parse(std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)).is_some_and(hear);
            let answer = pass_on(msg, wp, lp);
            if heard {
                LRESULT(1)
            } else {
                answer
            }
        }
        WM_TIMER => {
            stay_first(w);
            // Apps that crash never say goodbye.
            forget(|e| !IsWindow(Some(hwnd(e.hwnd))).as_bool());
            LRESULT(0)
        }
        WM_CREATE | WM_NCCREATE | WM_NCDESTROY | WM_DESTROY | WM_CLOSE => DefWindowProcW(w, msg, wp, lp),
        // Some apps send the taskbar private requests. Those aren't for us. Higher
        // numbers are system-wide broadcasts, which Explorer gets by itself.
        m if (WM_USER..0xC000).contains(&m) => pass_on(msg, wp, lp),
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}

unsafe fn pass_on(msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(real) = super::taskbar::main_taskbar() else { return LRESULT(0) };
    let mut answer = 0usize;
    SendMessageTimeoutW(real, msg, wp, lp, SMTO_ABORTIFHUNG, 3000, Some(&mut answer));
    LRESULT(answer as isize)
}

fn forget(gone: impl Fn(&Extra) -> bool) {
    let mut all = EXTRAS.lock().unwrap();
    let before = all.len();
    all.retain(|e| !gone(e));
    if all.len() != before {
        drop(all);
        emit("tray", now());
    }
}

/// Updates our list. Returns false for icons we don't handle.
fn hear(n: Notice) -> bool {
    let owner = hwnd(n.hwnd as isize);
    if tracker::pid(owner) == std::process::id() || n.guid.as_ref().is_some_and(is_built_in) {
        return false;
    }
    let same = |e: &Extra| match n.guid {
        Some(g) => e.guid == Some(g),
        None => e.hwnd == n.hwnd as isize && e.uid == n.id,
    };
    if n.action == Action::Delete {
        forget(same);
        return true;
    }
    let mut all = EXTRAS.lock().unwrap();
    let at = match all.iter().position(same) {
        Some(i) => i,
        // A change to an icon added before we started listening counts as new.
        None if n.action != Action::SetVersion && unsafe { IsWindow(Some(owner)) }.as_bool() => {
            let exe = tracker::exe_path(tracker::pid(owner)).unwrap_or_default();
            all.push(Extra {
                id: format!("{:x}-{:x}", n.hwnd, n.id),
                name: name_of(&exe),
                exe: exe.to_lowercase(),
                tip: String::new(),
                icon: None,
                hwnd: n.hwnd as isize,
                uid: n.id,
                guid: n.guid,
                callback: 0,
                version: 0,
                hidden: false,
            });
            all.len() - 1
        }
        None => return false,
    };
    let e = &mut all[at];
    let before = e.clone();
    if n.action == Action::SetVersion {
        e.version = n.version;
        return true;
    }
    // Apps that restart keep their GUID but get a new window.
    (e.hwnd, e.uid) = (n.hwnd as isize, n.id);
    e.callback = n.callback.unwrap_or(e.callback);
    e.hidden = n.hidden.unwrap_or(e.hidden);
    if let Some(tip) = n.tip {
        e.tip = tip;
    }
    if let Some(icon) = n.icon {
        // If the picture can't be read, the program's own icon is close enough.
        let own = || apps::icon(&shared().dir, &format!("exe:{}", e.exe)).map(|i| i.src);
        e.icon = apps::icon_handle(icon as isize).or_else(own);
    }
    if *e != before {
        drop(all);
        emit("tray", now());
    }
    true
}

fn name_of(exe: &str) -> String {
    let low = exe.to_lowercase();
    let installed = shared().apps.lock().unwrap();
    installed.iter().filter(|a| a.target.as_deref() == Some(&low)).map(|a| a.name.clone()).min_by_key(String::len).unwrap_or_else(|| tracker::name_from_path(exe))
}

/// Clicks a hidden app's icon on the user's behalf. What happens next, a menu
/// or a window, is up to the app.
pub fn click(id: &str, right: bool) {
    let Some(e) = EXTRAS.lock().unwrap().iter().find(|e| e.id == id).cloned() else { return };
    let owner = hwnd(e.hwnd);
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    // Without this its menu could open behind everything, or not close again.
    super::tracker::lend_foreground(owner);
    let send = |event: u32| {
        let (w, l) = callback(e.version, e.uid, event, p.x, p.y);
        let _ = unsafe { SendNotifyMessageW(owner, e.callback, WPARAM(w), LPARAM(l)) };
    };
    const NIN_SELECT: u32 = WM_USER;
    send(if right { WM_RBUTTONDOWN } else { WM_LBUTTONDOWN });
    std::thread::sleep(Duration::from_millis(20));
    send(if right { WM_RBUTTONUP } else { WM_LBUTTONUP });
    if e.version >= 3 {
        send(if right { WM_CONTEXTMENU } else { NIN_SELECT });
    }
}

/// Many apps only open their window on a double click.
pub fn double_click(id: &str) {
    let Some(e) = EXTRAS.lock().unwrap().iter().find(|e| e.id == id).cloned() else { return };
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    super::tracker::lend_foreground(hwnd(e.hwnd));
    let (w, l) = callback(e.version, e.uid, WM_LBUTTONDBLCLK, p.x, p.y);
    let _ = unsafe { SendNotifyMessageW(hwnd(e.hwnd), e.callback, WPARAM(w), LPARAM(l)) };
}

pub fn stop() {
    let w = OURS.swap(0, SeqCst);
    if w != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(w)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}
