//! Installed apps, their icons, and starting them.

use super::{com, take, wide};
use crate::icons::{self, Icon};
use orchard_core::icon;
use serde::Serialize;
use std::path::Path;
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, SW_SHOWNORMAL};

pub const EXPLORER: &str = "Microsoft.Windows.Explorer";
pub const FINDER: &str = EXPLORER;
/// How often to look for newly installed apps, in rounds of two seconds.
pub const RECHECK: u32 = 30;

const LINK_TARGET: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
    pid: 2,
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub target: Option<String>,
}

/// Everything Windows lists in its own All apps view, desktop and Store alike.
pub fn installed() -> Vec<App> {
    com();
    let mut apps = unsafe { read_apps_folder() }.unwrap_or_default();
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name == b.name && a.target == b.target);
    apps
}

unsafe fn read_apps_folder() -> windows::core::Result<Vec<App>> {
    let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
    let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
    let mut apps = vec![];
    loop {
        let mut slot = [None];
        let mut got = 0;
        if items.Next(&mut slot, Some(&mut got)).is_err() || got == 0 {
            return Ok(apps);
        }
        let Some(item) = slot[0].take() else { continue };
        let (Ok(name), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING))
        else {
            continue;
        };
        let (name, id) = (take(name), take(id));
        let target = item
            .cast::<IShellItem2>()
            .and_then(|i| i.GetString(&LINK_TARGET))
            .ok()
            .map(|p| take(p).to_lowercase());
        if is_app(&name, &id, target.as_deref()) {
            apps.push(App { id, name, target });
        }
    }
}

/// Start menus are full of manuals, web links and uninstallers.
fn is_app(name: &str, id: &str, target: Option<&str>) -> bool {
    let n = name.to_lowercase();
    if name.is_empty() || n.contains("uninstall") || n.starts_with("readme") || id.starts_with("http") {
        return false;
    }
    let path = target.filter(|t| !t.is_empty()).unwrap_or(id).to_lowercase();
    let junk = [".url", ".htm", ".html", ".txt", ".pdf", ".chm", ".rtf", ".md"];
    !junk.iter().any(|ext| path.ends_with(ext))
}

pub fn launch(id: &str) -> Result<(), String> {
    let path = id.strip_prefix("exe:").map_or_else(|| format!("shell:AppsFolder\\{id}"), str::to_owned);
    open(&path)
}

/// Apps inherit our environment, and ours dates from when Orchard started. Get
/// the current one, so a terminal opened from the dock knows about anything
/// installed since, just as one opened from the Start menu would.
fn freshen_environment() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token).is_err() {
            return;
        }
        let mut block = std::ptr::null_mut();
        if CreateEnvironmentBlock(&mut block, Some(token), false).is_ok() {
            // Strings one after another, each ending in a zero, then an empty one.
            let mut at = block as *const u16;
            while *at != 0 {
                let line = PCWSTR(at);
                let text = String::from_utf16_lossy(line.as_wide());
                at = at.add(line.len() + 1);
                // Entries like "=C:=C:\\" are cmd's own notes, not variables.
                if let Some((name, value)) = text.split_once('=').filter(|(n, _)| !n.is_empty()) {
                    if std::env::var_os(name).is_none_or(|v| v != value) {
                        std::env::set_var(name, value);
                    }
                }
            }
            let _ = DestroyEnvironmentBlock(block);
        }
        let _ = CloseHandle(token);
    }
}

/// Opens a file, folder, web address or shell location with its default app.
pub fn open(what: &str) -> Result<(), String> {
    com();
    freshen_environment();
    // Terminals open in your own folder, not wherever Orchard is installed.
    let home = wide(std::env::var_os("USERPROFILE").unwrap_or_default());
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), wide(what).ptr(), None, home.ptr(), SW_SHOWNORMAL) };
    // Anything above 32 is success; it's been that way since Windows 3.
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("Windows couldn’t open {what}"))
    }
}

pub fn reveal(path: &str) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn icon(dir: &Path, id: &str) -> Option<Icon> {
    icons::cached(dir, id, || {
        com();
        read_icon(&id.strip_prefix("exe:").map_or_else(|| format!("shell:AppsFolder\\{id}"), str::to_owned))
    })
}

/// Icons for files in Spotlight results. Not cached; there are too many files.
pub fn file_icon(path: &str) -> Option<Icon> {
    com();
    read_icon(path)
}

fn read_icon(path: &str) -> Option<Icon> {
    // Anything tinier than this is a placeholder, not artwork.
    let good = |img: &(Vec<u8>, usize, usize)| img.1 >= 16 && img.2 >= 16;
    let (rgba, w, h) = unsafe {
        let big = shell_image(path, 256).ok().filter(good);
        // Older programs only have a small icon. Take that, not a frame around it.
        let big = big.and_then(|b| if icon::is_framed(&b.0, b.1, b.2) { shell_image(path, 48).ok().filter(good) } else { Some(b) });
        big.or_else(|| program_icon(path).filter(good))
    }?;
    icons::from_pixels(&rgba, w, h)
}

unsafe fn shell_image(path: &str, side: i32) -> windows::core::Result<(Vec<u8>, usize, usize)> {
    let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
    let bitmap = factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)?;
    let image = pixels(bitmap, true);
    let _ = DeleteObject(bitmap.into());
    image.ok_or_else(windows::core::Error::from_thread)
}

/// Reads the icon straight out of a program file.
unsafe fn program_icon(path: &str) -> Option<(Vec<u8>, usize, usize)> {
    let mut icon = HICON::default();
    SHDefExtractIconW(wide(path).ptr(), 0, 0, Some(&mut icon), None, 256).ok().ok()?;
    let image = icon_pixels(icon);
    let _ = DestroyIcon(icon);
    image
}

unsafe fn icon_pixels(icon: HICON) -> Option<(Vec<u8>, usize, usize)> {
    let mut parts = ICONINFO::default();
    GetIconInfo(icon, &mut parts).ok()?;
    let mut image = pixels(parts.hbmColor, false);
    if let Some((px, w, h)) = &mut image {
        // Old icons keep their transparency in a separate black and white mask.
        if px.chunks_exact(4).all(|p| p[3] == 0) {
            if let Some((mask, ..)) = pixels(parts.hbmMask, false).filter(|m| (m.1, m.2) == (*w, *h)) {
                px.chunks_exact_mut(4).zip(mask.chunks_exact(4)).for_each(|(p, m)| p[3] = if m[0] == 0 { 255 } else { 0 });
            }
        }
        icon::from_bgra(px);
    }
    let _ = DeleteObject(parts.hbmColor.into());
    let _ = DeleteObject(parts.hbmMask.into());
    image
}

/// A tray icon as a picture. The handle belongs to the other app, but icons can
/// be read from any process.
pub fn icon_handle(handle: isize) -> Option<String> {
    let (px, w, h) = unsafe { icon_pixels(HICON(handle as *mut _)) }?;
    icons::png_url(px, w as u32, h as u32)
}

unsafe fn pixels(bitmap: HBITMAP, finish: bool) -> Option<(Vec<u8>, usize, usize)> {
    let mut info = BITMAP::default();
    GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _));
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    if w == 0 || h == 0 {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut header, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if rows == 0 {
        return None;
    }
    if finish {
        icon::from_bgra(&mut px);
    }
    Some((px, w as usize, h as usize))
}

/// First-run dock: whichever of these are actually installed, in this order.
pub fn starter_dock(apps: &[App]) -> Vec<String> {
    let wanted: &[&[&str]] = &[
        &["Google Chrome", "Firefox", "Brave", "Arc", "Microsoft Edge"],
        &["Outlook", "Outlook (new)", "Mail"],
        &["Spotify", "Apple Music", "Media Player"],
        &["Photos", "Microsoft Photos"],
        &["Discord", "WhatsApp", "Slack", "Microsoft Teams"],
        &["Calendar"],
        &["Notepad"],
        &["Visual Studio Code", "Cursor"],
        &["Terminal", "Windows Terminal", "Command Prompt"],
        &["Microsoft Store"],
        &["Calculator"],
    ];
    let mut dock = vec![EXPLORER.to_string(), "orchard:launchpad".into()];
    for names in wanted {
        let hit = names.iter().find_map(|n| apps.iter().find(|a| a.name.eq_ignore_ascii_case(n)));
        dock.extend(hit.map(|a| a.id.clone()));
    }
    dock.push("orchard:settings".into());
    dock
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_start_menu_clutter() {
        assert!(is_app("Google Chrome", "Chrome", Some("c:\\chrome.exe")));
        assert!(is_app("Photos", "Microsoft.Windows.Photos_8wekyb3d8bbwe!App", None));
        assert!(!is_app("Uninstall Steam", "x", Some("c:\\u.exe")));
        assert!(!is_app("Python Manuals", "x", Some("c:\\doc\\index.html")));
        assert!(!is_app("Steam Support", "https://help.steampowered.com", None));
    }

    #[test]
    fn starter_dock_only_uses_whats_installed() {
        let app = |n: &str| App { id: format!("id-{n}"), name: n.into(), target: None };
        let dock = starter_dock(&[app("Notepad"), app("Microsoft Edge"), app("Firefox")]);
        assert_eq!(dock, [EXPLORER, "orchard:launchpad", "id-Firefox", "id-Notepad", "orchard:settings"]);
    }
}
