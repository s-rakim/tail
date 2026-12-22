//! Carries the chosen appearance and accent through to Windows and its apps,
//! and remembers what was there before so quitting can put it back.

use super::wide;
use orchard_core::color::{windows_palette, Rgb};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_registry::{Type, CURRENT_USER};

const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const DWM: &str = "Software\\Microsoft\\Windows\\DWM";
const ACCENT: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent";
const DESKTOP: &str = "Control Panel\\Desktop";

const TOUCHED: [(&str, &str); 9] = [
    (PERSONALIZE, "AppsUseLightTheme"),
    (PERSONALIZE, "SystemUsesLightTheme"),
    (DWM, "AccentColor"),
    (DWM, "ColorizationColor"),
    (DWM, "ColorizationAfterglow"),
    (ACCENT, "AccentPalette"),
    (ACCENT, "AccentColorMenu"),
    (ACCENT, "StartColorMenu"),
    (DESKTOP, "AutoColorization"),
];

#[derive(Serialize, Deserialize)]
struct Before {
    /// Raw registry bytes in `TOUCHED` order. `None` means it wasn't set.
    values: Vec<Option<Vec<u8>>>,
    wallpaper: Option<String>,
}

static APPLIED: Mutex<Option<(bool, String)>> = Mutex::new(None);

fn before_file(dir: &Path) -> PathBuf {
    dir.join("windows-before.json")
}

fn remember(dir: &Path) {
    let file = before_file(dir);
    if file.exists() {
        return;
    }
    let read = |(key, name): &(&str, &str)| CURRENT_USER.open(key).and_then(|k| k.get_value(name)).ok().map(|v| v.to_vec());
    let before = Before { values: TOUCHED.iter().map(read).collect(), wallpaper: wallpaper_setting() };
    if let Ok(json) = serde_json::to_vec(&before) {
        let _ = std::fs::write(file, json);
    }
}

pub fn apply(dir: &Path, dark: bool, accent: &str) {
    let want = (dark, accent.to_string());
    let mut applied = APPLIED.lock().unwrap();
    if applied.as_ref() == Some(&want) {
        return;
    }
    remember(dir);
    let Some(c) = Rgb::parse(accent) else { return };
    let set = |key: &str, name: &str, v: u32| CURRENT_USER.create(key).and_then(|k| k.set_u32(name, v));
    let opaque = 0xff00_0000 | c.colorref();
    let argb = 0xc400_0000 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32;
    let _ = set(PERSONALIZE, "AppsUseLightTheme", !dark as u32);
    let _ = set(PERSONALIZE, "SystemUsesLightTheme", !dark as u32);
    let _ = set(DESKTOP, "AutoColorization", 0);
    let _ = set(DWM, "AccentColor", opaque);
    let _ = set(DWM, "ColorizationColor", argb);
    let _ = set(DWM, "ColorizationAfterglow", argb);
    let _ = set(ACCENT, "AccentColorMenu", opaque);
    let _ = set(ACCENT, "StartColorMenu", 0xff00_0000 | c.mix(Rgb(0, 0, 0), 0.2).colorref());
    let _ = CURRENT_USER.create(ACCENT).and_then(|k| k.set_bytes("AccentPalette", Type::Bytes, &windows_palette(c)));
    *applied = Some(want);
    announce();
}

pub fn restore(dir: &Path) {
    let file = before_file(dir);
    let Some(before) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Before>(&b).ok()) else { return };
    for ((key, name), value) in TOUCHED.iter().zip(before.values) {
        let Ok(k) = CURRENT_USER.create(key) else { continue };
        let _ = match value {
            Some(v) => k.set_bytes(name, if *name == "AccentPalette" { Type::Bytes } else { Type::U32 }, &v),
            None => k.remove_value(name),
        };
    }
    if let Some(w) = before.wallpaper.filter(|w| wallpaper_setting().as_ref() != Some(w)) {
        set_wallpaper(&w);
    }
    *APPLIED.lock().unwrap() = None;
    let _ = std::fs::remove_file(file);
    announce();
}

/// Tells running apps to re-read their colors, without waiting on slow ones.
fn announce() {
    std::thread::spawn(|| unsafe {
        let what = wide("ImmersiveColorSet");
        let at = LPARAM(what.ptr().0 as isize);
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), at, SMTO_ABORTIFHUNG, 200, None);
    });
}

fn wallpaper_setting() -> Option<String> {
    let mut buf = [0u16; 1024];
    unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as *mut _), Default::default()).ok()?;
    }
    let end = buf.iter().position(|c| *c == 0)?;
    (end > 0).then(|| String::from_utf16_lossy(&buf[..end]))
}

/// The picture on the desktop right now. Slideshows and Spotlight pictures only
/// show up in Windows' own converted copy, so that's checked as well.
pub fn wallpaper() -> Option<PathBuf> {
    let set = wallpaper_setting().map(PathBuf::from).filter(|p| p.is_file());
    set.or_else(|| {
        let copy = PathBuf::from(std::env::var_os("APPDATA")?).join("Microsoft\\Windows\\Themes\\TranscodedWallpaper");
        copy.is_file().then_some(copy)
    })
}

pub fn set_wallpaper(path: &str) {
    let p = wide(path);
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    let _ = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(p.ptr().0 as *mut _), flags) };
}

pub fn change_wallpaper(dir: &Path, path: &str) {
    remember(dir);
    set_wallpaper(path);
}
