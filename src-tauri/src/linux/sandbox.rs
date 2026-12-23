//! The parts of System Settings that only make sense on the USB stick.

use super::{home, run, spawn};
use serde::Serialize;
use std::ffi::CString;

#[derive(Serialize)]
pub struct Sandbox {
    /// Room for this session, in bytes: on the disk if it's kept, or else in memory.
    free: u64,
    total: u64,
    zone: String,
    zones: Vec<String>,
    layout: String,
    layouts: Vec<(String, String)>,
    fonts: Vec<String>,
}

fn space(path: &str) -> Option<(u64, u64)> {
    let path = CString::new(path).ok()?;
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut s) == 0).then(|| (s.f_bavail as u64 * s.f_frsize as u64, s.f_blocks as u64 * s.f_frsize as u64))
    }
}

/// "us  English (US)" lines from the keyboard database.
fn layouts(text: &str) -> Vec<(String, String)> {
    let part = text.split("\n! ").find(|p| p.trim_start_matches("! ").starts_with("layout"));
    let mut all: Vec<_> = part.into_iter().flat_map(|p| p.lines().skip(1)).filter_map(|l| l.trim().split_once(char::is_whitespace)).map(|(k, v)| (k.to_string(), v.trim().to_string())).filter(|l| l.0 != "custom").collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

fn layout_file() -> std::path::PathBuf {
    home().join(".config/orchard-keyboard")
}

pub fn now() -> Sandbox {
    let (free, total) = space("/").unwrap_or_default();
    Sandbox {
        free,
        total,
        zone: std::fs::read_link("/etc/localtime").map(|p| p.to_string_lossy().rsplit("zoneinfo/").next().unwrap_or("UTC").to_string()).unwrap_or_else(|_| "UTC".into()),
        zones: run("timedatectl", &["list-timezones"]).unwrap_or_default().lines().map(str::to_string).collect(),
        layout: std::fs::read_to_string(layout_file()).map(|t| t.trim().to_string()).unwrap_or_else(|_| "us".into()),
        layouts: layouts(&std::fs::read_to_string("/usr/share/X11/xkb/rules/base.lst").unwrap_or_default()),
        fonts: super::theme::fonts(),
    }
}

pub fn set(what: &str, value: &str) -> Result<(), String> {
    match what {
        "zone" => {
            run("pkexec", &["/usr/lib/orchard/clock", "set", value])?;
            // Web pages only read the time zone as they start, so start again.
            // The session brings us straight back and leaves other apps alone.
            crate::app().exit(75);
            Ok(())
        }
        "layout" => {
            run("setxkbmap", &[value])?;
            std::fs::write(layout_file(), value).map_err(|e| e.to_string())
        }
        // Asks for a file, then installs or runs it.
        "open" => spawn("orchard-open", &[]),
        _ => Err(format!("Unknown setting {what}")),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_keyboard_list() {
        let all = super::layouts("! model\n  pc101  Generic\n\n! layout\n  us              English (US)\n  custom  A user-defined custom Layout\n  de              German\n\n! variant\n  x  us: X\n");
        assert_eq!(all, [("us".into(), "English (US)".into()), ("de".into(), "German".into())]);
    }
}
