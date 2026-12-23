//! Carries the chosen appearance and accent through to other apps, and looks
//! after the desktop picture.

use super::{home, run};
use orchard_core::color::Rgb;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static APPLIED: Mutex<Option<(bool, String)>> = Mutex::new(None);

fn xfconf(channel: &str, property: &str, kind: &str, value: &str) {
    let _ = run("xfconf-query", &["-c", channel, "-p", property, "-n", "-t", kind, "-s", value]);
}

pub fn apply(_: &Path, dark: bool, accent: &str) {
    let want = (dark, accent.to_string());
    let mut applied = APPLIED.lock().unwrap();
    if applied.as_ref() == Some(&want) {
        return;
    }
    if let Some(c) = Rgb::parse(accent) {
        write_styles(c);
    }
    let pick = |light, night| if dark { night } else { light };
    xfconf("xsettings", "/Net/ThemeName", "string", pick("Adwaita", "Adwaita-dark"));
    xfconf("xfwm4", "/general/theme", "string", pick("Orchard", "Orchard-dark"));
    xfconf("xsettings", "/Net/IconThemeName", "string", pick("Yaru-blue", "Yaru-blue-dark"));
    // Newer apps ask the desktop portal, which reads this.
    let _ = run("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", pick("prefer-light", "prefer-dark")]);
    *applied = Some(want);
}

static TEXT: Mutex<Option<(String, u32)>> = Mutex::new(None);

/// The typeface and text size in every app. Open ones follow along right away.
pub fn text(font: &str, percent: u32) {
    let want = (font.to_string(), percent);
    let mut applied = TEXT.lock().unwrap();
    if applied.as_ref() == Some(&want) {
        return;
    }
    let name = format!("{font} 10");
    xfconf("xsettings", "/Gtk/FontName", "string", &name);
    xfconf("xsettings", "/Xft/DPI", "int", &(96 * percent / 100).to_string());
    xfconf("xfwm4", "/general/title_font", "string", &format!("{font} Semi-Bold 9.5"));
    let _ = run("gsettings", &["set", "org.gnome.desktop.interface", "font-name", &name]);
    *applied = Some(want);
}

/// Turns the motion of windows on or off. The session starts the compositor again
/// whenever it ends, and looks for this file as it does.
pub fn motion(on: bool) {
    let still = home().join(".config/orchard-still");
    if still.exists() != on {
        return;
    }
    let _ = if on { std::fs::remove_file(&still) } else { std::fs::write(&still, "") };
    let _ = run("pkill", &["-x", "-U", &unsafe { libc::getuid() }.to_string(), "picom"]);
}

/// Orchard's bars are laid out to the pixel, so the text size for apps passes them by.
pub fn pin_own_text() {
    use gtk::prelude::*;
    if let Some(s) = gtk::Settings::default() {
        s.set_property("gtk-xft-dpi", 96 * 1024);
    }
}

/// Every typeface there is, each once, without the ones made of symbols.
pub fn fonts() -> Vec<String> {
    let listed = run("fc-list", &[":lang=en", "family"]).unwrap_or_default();
    let mut all: Vec<String> = listed.lines().filter_map(|l| l.split(',').next()).map(|f| f.trim().replace('\\', "")).filter(|f| !f.is_empty() && !["Emoji", "Symbol", "Dingbats", "Math"].iter().any(|w| f.contains(w))).collect();
    all.sort_by_key(|f| f.to_lowercase());
    all.dedup();
    all
}

/// Accent and window buttons for GTK apps. Each reads this as it starts.
fn write_styles(c: Rgb) {
    let on = if c.luma() > 0.62 { "#1c1c1e" } else { "#ffffff" };
    let colors = format!(
        "@define-color theme_selected_bg_color {0};\n@define-color theme_selected_fg_color {on};\n@define-color accent_bg_color {0};\n@define-color accent_color {0};\n@define-color accent_fg_color {on};\n",
        c.hex()
    );
    let buttons = std::fs::read_to_string("/usr/share/orchard/buttons.css").unwrap_or_default();
    for version in ["gtk-3.0", "gtk-4.0"] {
        let dir = home().join(".config").join(version);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("gtk.css"), format!("{colors}{buttons}"));
    }
}

/// Nothing to put back: this desktop is Orchard's own.
pub fn restore(_: &Path) {}

fn note() -> PathBuf {
    super::data_dir().unwrap_or_else(home).join("app.orchard.desktop/wallpaper")
}

pub fn wallpaper() -> Option<PathBuf> {
    let path = PathBuf::from(std::fs::read_to_string(note()).ok()?.trim());
    path.is_file().then_some(path)
}

pub fn change_wallpaper(_: &Path, path: &str) {
    let _ = std::fs::write(note(), path);
    show_wallpaper(path);
}

/// The desktop keeps a picture for each screen, filed under the screen's name.
fn show_wallpaper(path: &str) {
    let screens = run("xrandr", &["--listmonitors"]).unwrap_or_default();
    for name in screens.lines().skip(1).filter_map(|l| l.split_whitespace().last()) {
        let at = format!("/backdrop/screen0/monitor{name}/workspace0");
        xfconf("xfce4-desktop", &format!("{at}/image-style"), "int", "5");
        xfconf("xfce4-desktop", &format!("{at}/last-image"), "string", path);
    }
}
