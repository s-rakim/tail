pub mod apps;
pub mod audio;
pub mod curtain;
pub mod display;
pub mod input;
pub mod lights;
pub mod media;
pub mod system;
pub mod taskbar;
pub mod theme;
pub mod tracker;
pub mod tray;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};

/// A string Windows can read. Keep it alive for as long as the pointer is used.
pub struct Wide(Vec<u16>);

impl Wide {
    pub fn ptr(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }
}

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Wide {
    use std::os::windows::ffi::OsStrExt;
    Wide(s.as_ref().encode_wide().chain([0]).collect())
}

pub fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

pub fn raw(h: HWND) -> isize {
    h.0 as isize
}

/// Reads and frees a string the shell allocated for us.
pub unsafe fn take(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// The shell wants COM on whichever thread calls it. Repeat calls are free.
pub fn com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

/// Windows always remembers.
pub fn keeps() -> bool {
    true
}

pub fn user() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}

pub fn data_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(Into::into)
}

/// Notes the handle of one of our own windows.
pub fn adopt(w: &tauri::WebviewWindow) -> Option<isize> {
    w.hwnd().ok().map(|h| h.0 as isize)
}

/// Shows or hides a window without taking the keyboard from anyone.
pub fn show_quietly(_: &tauri::WebviewWindow, h: isize, on: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};
    let _ = unsafe { ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// Moves and sizes one of our own windows.
pub fn set_place(w: &tauri::WebviewWindow, at: (i32, i32), size: (u32, u32)) {
    let _ = w.set_size(tauri::PhysicalSize::new(size.0, size.1));
    let _ = w.set_position(tauri::PhysicalPosition::new(at.0, at.1));
}

/// Lets clicks through one of our own windows, or stops them again. Done by hand:
/// Tauri's own switch re-applies its idea of whether the window is showing, and it
/// doesn't know about bars shown without taking focus.
pub fn pass_clicks(h: isize, on: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_TRANSPARENT};
    unsafe {
        let old = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
        let through = WS_EX_TRANSPARENT.0 as isize;
        let new = (old | WS_EX_LAYERED.0 as isize) & !through | if on { through } else { 0 };
        if new != old {
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, new);
        }
    }
}

/// Points the keyboard at one of our own windows.
pub fn take_keyboard(h: isize) {
    tracker::activate(hwnd(h));
}

/// Downloads a small page of text.
pub fn fetch(url: &str) -> Result<String, String> {
    use windows::{core::HSTRING, Foundation::Uri, Web::Http::HttpClient};
    com_mta();
    let get = || HttpClient::new()?.GetStringAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join();
    get().map(|t| t.to_string()).map_err(|e| e.message())
}

/// For threads that only wait on WinRT calls and never touch the shell.
pub fn com_mta() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}
