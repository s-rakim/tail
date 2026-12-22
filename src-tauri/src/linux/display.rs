//! Screen brightness, for laptops and anything else with a backlight.

use super::{system_bus, Fault};
use std::path::PathBuf;

/// The panel's folder, its brightness now, and the most it can do.
fn panel() -> Option<(PathBuf, u32, u32)> {
    let number = |p: PathBuf| std::fs::read_to_string(p).ok()?.trim().parse::<u32>().ok();
    std::fs::read_dir("/sys/class/backlight").ok()?.flatten().find_map(|e| {
        let dir = e.path();
        let most = number(dir.join("max_brightness")).filter(|m| *m > 0)?;
        Some((dir.clone(), number(dir.join("brightness"))?, most))
    })
}

pub fn start() {}

pub fn get() -> Option<f32> {
    panel().map(|(_, now, most)| now as f32 / most as f32)
}

pub fn set(v: f32) {
    let Some((dir, _, most)) = panel() else { return };
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // Never all the way to black: there'd be no seeing the way back.
    let level = (most as f32 * v.clamp(0.02, 1.0)).round() as u32;
    let ask = || -> Result<(), Fault> {
        system_bus()?.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1/session/auto", Some("org.freedesktop.login1.Session"), "SetBrightness", &("backlight", name.as_str(), level))?;
        Ok(())
    };
    if let Err(e) = ask() {
        eprintln!("brightness: {}", e.message());
    }
}

/// One press of a brightness key.
pub fn nudge(step: i32) {
    if let Some(now) = get() {
        set(((now * 16.0).round() + step as f32) / 16.0);
    }
}
