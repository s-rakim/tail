//! Checks the native side against a live Windows desktop. These open Notepad,
//! so they run one at a time and only when asked for: `cargo test -- --ignored`.

use crate::win::{apps, curtain, hwnd, input, system, taskbar, tracker, tray};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::*;

fn wait_for<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn notepad() -> (std::process::Child, HWND) {
    let child = std::process::Command::new("notepad.exe").spawn().unwrap();
    let h = wait_for("Notepad", || {
        tracker::dock_windows().into_iter().find(|h| tracker::exe_name(*h).is_some_and(|n| n.contains("notepad")))
    });
    (child, h)
}

#[test]
#[ignore]
fn drives_a_real_window() {
    let (mut child, h) = notepad();
    tracker::activate(h);
    wait_for("focus", || (unsafe { GetForegroundWindow() } == h).then_some(()));

    tracker::minimize(h);
    wait_for("minimize", || unsafe { IsIconic(h) }.as_bool().then_some(()));
    tracker::activate(h);
    wait_for("restore", || (!unsafe { IsIconic(h) }.as_bool()).then_some(()));

    tracker::toggle_zoom(h);
    wait_for("zoom", || unsafe { IsZoomed(h) }.as_bool().then_some(()));
    tracker::toggle_zoom(h);
    wait_for("unzoom", || (!unsafe { IsZoomed(h) }.as_bool()).then_some(()));

    tracker::tile(h, true);
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).unwrap() };
    let screen = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    assert!(r.left.abs() < 20 && (r.right - screen / 2).abs() < 20, "{r:?} on a {screen} wide screen");

    tracker::close(h);
    wait_for("close", || (!unsafe { IsWindow(Some(h)) }.as_bool()).then_some(()));
    let _ = child.kill();
}

#[test]
#[ignore]
fn reads_icons_from_programs() {
    let windir = std::env::var("WINDIR").unwrap();
    let icon = apps::file_icon(&format!("{windir}\\notepad.exe")).expect("an icon for Notepad");
    assert!(icon.src.starts_with("data:image/png;base64,") && icon.src.len() > 500, "{} bytes, {}", icon.src.len(), icon.color);
}

/// Needs real Windows: Wine accepts the request but never moves the work area.
#[test]
#[ignore]
fn reserves_and_releases_screen_space() {
    let work = || {
        let mut r = RECT::default();
        unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut _ as *mut _), Default::default()).unwrap() };
        r
    };
    // Our stand-in taskbar is up in real life, and mustn't get in the way.
    crate::share_for_tests();
    tray::start();
    wait_for("our tray window", || (tray::window() != 0).then_some(()));
    let before = work();
    let (mut child, h) = notepad();
    let id = h.0 as isize;
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN) as u32, GetSystemMetrics(SM_CYSCREEN) as u32) };
    taskbar::reserve(id, true, &crate::views::Screen { w, h, scale: 1.0, ..Default::default() }, 32);
    wait_for("the reserved strip", || (work().top == 32).then_some(()));
    taskbar::release(id);
    wait_for("the strip to come back", || (work() == before).then_some(()));
    tray::stop();
    tracker::close(hwnd(id));
    let _ = child.kill();
}

#[test]
fn shortcut_names_are_all_known() {
    for chord in ["win+tab", "win+d", "ctrl+shift+s", "ctrl+plus", "ctrl+minus", "ctrl+0", "f1", "f11"] {
        assert_eq!(input::codes(chord).len(), chord.split('+').count(), "{chord}");
    }
}

/* Hidden apps. The test plays Orchard; a second copy of it plays the app. */

const CALLBACK: u32 = WM_APP + 1;
const ROLE: &str = "ORCHARD_TEST_TRAY_LOG";

fn on_wine() -> bool {
    unsafe { GetProcAddress(GetModuleHandleW(windows::core::w!("ntdll.dll")).unwrap(), windows::core::s!("wine_get_version")) }.is_some()
}

fn log_file() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("orchard-tray-{}.txt", std::process::id()))
}

unsafe extern "system" fn note(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == CALLBACK {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(std::env::var(ROLE).unwrap()).unwrap();
        writeln!(f, "{} {:x}", wp.0, lp.0).unwrap();
        return LRESULT(0);
    }
    DefWindowProcW(w, msg, wp, lp)
}

/// Not a test in itself: does nothing unless the test below started it.
#[test]
#[ignore]
fn background_app() {
    if std::env::var(ROLE).is_err() {
        return;
    }
    unsafe {
        let class = windows::core::w!("OrchardTestApp");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(note), lpszClassName: class, ..Default::default() });
        let w = CreateWindowExW(Default::default(), class, None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
        let icon = LoadIconW(None, IDI_APPLICATION).unwrap();
        if on_wine() {
            // Wine words its own tray messages differently, so say it the way Windows does.
            let mut d = orchard_core::tray::compose(0, w.0 as u32, 5, 7, CALLBACK, icon.0 as u32, "Test app", 0);
            let copy = COPYDATASTRUCT { dwData: 1, cbData: d.len() as u32, lpData: d.as_mut_ptr() as *mut _ };
            let tray = FindWindowW(windows::core::w!("Shell_TrayWnd"), None).unwrap();
            SendMessageW(tray, WM_COPYDATA, Some(WPARAM(w.0 as usize)), Some(LPARAM(&copy as *const _ as isize)));
        } else {
            let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: w, uID: 5, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: CALLBACK, hIcon: icon, ..Default::default() };
            n.szTip.iter_mut().zip("Test app".encode_utf16()).for_each(|(a, b)| *a = b);
            let _ = Shell_NotifyIconW(NIM_ADD, &n);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

#[test]
#[ignore]
fn hidden_apps_show_up_take_clicks_and_leave() {
    crate::share_for_tests();
    let log = log_file();
    let _ = std::fs::remove_file(&log);
    tray::start();
    wait_for("our tray window to come first", || unsafe {
        let first = FindWindowW(windows::core::w!("Shell_TrayWnd"), None).ok()?;
        (tray::window() != 0 && first.0 as isize == tray::window()).then_some(())
    });
    let mut app = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "tests::background_app"])
        .env(ROLE, &log)
        .spawn()
        .unwrap();
    let mine = || tray::now().into_iter().find(|e| e.tip == "Test app");
    let extra = wait_for("the app's icon", mine);
    // Wine keeps icons private to each app, so there only our own can be read.
    let icon = if on_wine() { apps::icon_handle(unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap().0 as isize) } else { extra.icon.clone() };
    assert!(icon.as_deref().is_some_and(|i| i.starts_with("data:image/png") && i.len() > 300), "{icon:?}");
    assert!(!extra.name.is_empty() && extra.exe.ends_with(".exe"), "{extra:?}");

    tray::click(&extra.id, false);
    tray::click(&extra.id, true);
    let heard = wait_for("four clicks", || std::fs::read_to_string(&log).ok().filter(|t| t.matches('\n').count() >= 4));
    // Left down, left up, right down, right up, each with the icon's own number.
    assert_eq!(heard.lines().collect::<Vec<_>>(), ["5 201", "5 202", "5 204", "5 205"]);

    app.kill().unwrap();
    wait_for("the icon to go away with its app", || mine().is_none().then_some(()));
    tray::stop();
    let _ = std::fs::remove_file(&log);
}

#[test]
#[ignore]
fn start_up_screen_covers_everything_then_leaves() {
    curtain::raise();
    wait_for("the start-up screen", || curtain::is_up().then_some(()));
    let front = unsafe { WindowFromPoint(windows::Win32::Foundation::POINT { x: 5, y: 5 }) };
    assert_eq!(tracker::class(front), "OrchardCurtain");
    curtain::lift();
    wait_for("it to fade", || (!curtain::is_up()).then_some(()));
}

#[test]
#[ignore]
fn home_screen_setting_writes_and_cleans_up() {
    use windows_registry::CURRENT_USER;
    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const QUEUE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Serialize";
    let queue = CURRENT_USER.create(QUEUE).unwrap();
    // Pretend one of the two was already set by the user.
    queue.set_u32("WaitForIdleState", 1).unwrap();
    let _ = queue.remove_value("StartupDelayInMSec");

    system::set_launch_at_login(true).unwrap();
    system::set_launch_at_login(true).unwrap();
    let command = CURRENT_USER.open(RUN).unwrap().get_string("Orchard").unwrap();
    assert!(command.starts_with('"') && command.ends_with(".exe\" --login"), "{command}");
    assert_eq!((queue.get_u32("StartupDelayInMSec").ok(), queue.get_u32("WaitForIdleState").ok()), (Some(0), Some(1)));

    system::set_launch_at_login(false).unwrap();
    assert!(CURRENT_USER.open(RUN).unwrap().get_string("Orchard").is_err());
    assert_eq!((queue.get_u32("StartupDelayInMSec").ok(), queue.get_u32("WaitForIdleState").ok()), (None, Some(1)));
    let _ = queue.remove_value("WaitForIdleState");
}

/* A second dock that stands in for the taskbar and passes messages along. */

const RIVAL: &str = "ORCHARD_TEST_RIVAL";

unsafe extern "system" fn rival(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        let mut after = None;
        while let Ok(next) = FindWindowExW(None, after, windows::core::w!("Shell_TrayWnd"), None) {
            if next != w {
                return SendMessageW(next, msg, Some(wp), Some(lp));
            }
            after = Some(next);
        }
        return LRESULT(0);
    }
    DefWindowProcW(w, msg, wp, lp)
}

/// Does nothing unless the test below started it.
#[test]
#[ignore]
fn other_dock() {
    if std::env::var(RIVAL).is_err() {
        return;
    }
    unsafe {
        let class = windows::core::w!("Shell_TrayWnd");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(rival), lpszClassName: class, ..Default::default() });
        CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class, windows::core::w!("rival"), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

#[test]
#[ignore]
fn gets_along_with_another_dock() {
    crate::share_for_tests();
    let mut other = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "tests::other_dock"])
        .env(RIVAL, "1")
        .spawn()
        .unwrap();
    let there = wait_for("the other dock", || unsafe { FindWindowW(windows::core::w!("Shell_TrayWnd"), windows::core::w!("rival")).ok() });
    tray::start();
    wait_for("our tray window", || (tray::window() != 0).then_some(()));
    let mut d = orchard_core::tray::compose(1, 0, 99, 4, 0, 0, "nobody", 0);
    let copy = COPYDATASTRUCT { dwData: 1, cbData: d.len() as u32, lpData: d.as_mut_ptr() as *mut _ };
    // Whichever of us hears it first, it has to end up answered, not in a loop.
    for to in [hwnd(tray::window()), there] {
        let begun = Instant::now();
        let mut answer = 0;
        let r = unsafe { SendMessageTimeoutW(to, WM_COPYDATA, WPARAM(0), LPARAM(&copy as *const _ as isize), SMTO_NORMAL, 8000, Some(&mut answer)) };
        assert!(r.0 != 0 && begun.elapsed() < Duration::from_secs(5), "took {:?}", begun.elapsed());
    }
    assert_ne!(taskbar::main_taskbar(), Some(there));
    other.kill().unwrap();
    tray::stop();
    wait_for("our tray window to close", || unsafe { FindWindowW(windows::core::w!("Shell_TrayWnd"), None) }.map_or(true, |w| tracker::pid(w) != std::process::id()).then_some(()));
}
