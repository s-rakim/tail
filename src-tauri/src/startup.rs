//! Notes how far starting up got, and says so out loud if it goes wrong.
//! Without this a failed start looks like nothing happening at all.

use crate::win::wide;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsHungAppWindow, MessageBoxW, MB_ICONERROR, MB_SETFOREGROUND, MB_TOPMOST};

static STEP: Mutex<String> = Mutex::new(String::new());
static UP: AtomicBool = AtomicBool::new(false);
static TOLD: AtomicBool = AtomicBool::new(false);

fn log_file() -> Option<PathBuf> {
    Some(crate::early_dir()?.join("start.log"))
}

fn write(line: &str, fresh: bool) {
    use std::io::Write;
    let Some(path) = log_file() else { return };
    let _ = path.parent().map(std::fs::create_dir_all);
    let file = std::fs::OpenOptions::new().create(true).write(true).append(!fresh).truncate(fresh).open(path);
    if let Ok(mut f) = file {
        let _ = writeln!(f, "{line}");
    }
}

/// True when the last start got all the way. Copies from before there was a log
/// get the benefit of the doubt.
fn finished(log: &str) -> bool {
    log.trim().is_empty() || log.lines().any(|l| l == "up")
}

/// Deals with a copy that's already running. A healthy one is left to answer; a
/// stuck one would swallow every attempt to open Orchard, so it's closed.
/// Returns whether this copy is the one starting up.
pub fn make_way() -> bool {
    let Ok(other) = (unsafe { FindWindowW(None, windows::core::w!("app.orchard.desktop-siw")) }) else { return true };
    let pid = crate::win::tracker::pid(other);
    let path = log_file().unwrap_or_default();
    let log = std::fs::read_to_string(&path).unwrap_or_default();
    let quiet = path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default();
    let stuck = (!finished(&log) && quiet > Duration::from_secs(20)) || unsafe { IsHungAppWindow(other) }.as_bool();
    if !stuck {
        return false;
    }
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
            let _ = TerminateProcess(process, 1);
            WaitForSingleObject(process, 5000);
            let _ = CloseHandle(process);
        }
    }
    // Its helper puts the taskbar back; let that finish before we take over.
    std::thread::sleep(Duration::from_millis(1500));
    true
}

pub fn begin() {
    write(&format!("Orchard {}", env!("CARGO_PKG_VERSION")), true);
    std::panic::set_hook(Box::new(|info| {
        write(&format!("failed: {info}"), false);
        // Once it's running, one thread failing isn't worth interrupting anyone.
        if !UP.load(SeqCst) {
            tell(&info.to_string());
        }
    }));
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(40));
        if !UP.load(SeqCst) {
            write("still not up after 40 seconds", false);
            tell("It stopped responding.");
        }
    });
}

pub fn step(name: &str) {
    write(name, false);
    *STEP.lock().unwrap_or_else(|e| e.into_inner()) = name.into();
}

pub fn done() {
    UP.store(true, SeqCst);
    write("up", false);
}

fn tell(what: &str) {
    if TOLD.swap(true, SeqCst) {
        return;
    }
    let step = STEP.try_lock().map(|s| s.clone()).unwrap_or_default();
    let log = log_file().map(|p| p.display().to_string()).unwrap_or_default();
    let text = format!(
        "Orchard couldn’t start. It got as far as: {step}.\n\n{what}\n\nIf another dock or taskbar app is running, quit it and try again.\n\nDetails are in {log}"
    );
    unsafe { MessageBoxW(None, wide(text).ptr(), wide("Orchard").ptr(), MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND) };
}
