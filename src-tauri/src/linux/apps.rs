//! Installed apps, their icons, and starting them.

use super::{home, spawn, x};
use crate::icons::{self, Icon};
use gtk::prelude::*;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;
use x11rb::protocol::xproto::AtomEnum;

pub const FINDER: &str = "org.gnome.Nautilus.desktop";
/// How often to look for newly installed apps, in rounds of two seconds.
pub const RECHECK: u32 = 4;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    /// The program it starts, without its folder.
    #[serde(skip)]
    pub program: String,
    /// What its windows call themselves, when it says.
    #[serde(skip)]
    pub class: Option<String>,
    #[serde(skip)]
    icon: String,
}

/// Where apps announce themselves. Earlier folders win over later ones.
fn folders() -> Vec<PathBuf> {
    let shared = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share:/var/lib/snapd/desktop".into());
    super::data_dir().into_iter().chain(shared.split(':').map(PathBuf::from)).map(|d| d.join("applications")).collect()
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, Option<App>>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else if path.extension().is_some_and(|x| x == "desktop") {
            let id = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('/', "-");
            if !out.contains_key(&id) {
                let app = std::fs::read_to_string(&path).ok().and_then(|t| parse(&t, &id));
                out.insert(id, app);
            }
        }
    }
}

/// Reads one launcher. `None` means it isn't for people to see.
fn parse(text: &str, id: &str) -> Option<App> {
    let entry = text.split("\n[").find(|s| s.trim_start_matches('[').starts_with("Desktop Entry]"))?;
    let get = |key: &str| entry.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key)).map(|(_, v)| v.trim().to_string());
    let yes = |key: &str| get(key).is_some_and(|v| v == "true");
    // Settings pages for other desktops name the ones they're meant for.
    let elsewhere = get("OnlyShowIn").is_some_and(|v| !v.split(';').any(|d| d == "XFCE")) || get("NotShowIn").is_some_and(|v| v.split(';').any(|d| d == "XFCE"));
    if get("Type").as_deref() != Some("Application") || yes("NoDisplay") || yes("Hidden") || elsewhere {
        return None;
    }
    let name = get("Name").filter(|n| !n.is_empty() && !n.to_lowercase().contains("uninstall"))?;
    let exec = get("Exec")?;
    let program = exec.split_whitespace().find(|w| *w != "env" && !w.contains('='))?.trim_matches('"');
    let program = program.rsplit('/').next()?.to_string();
    Some(App { id: id.into(), name, program, class: get("StartupWMClass"), icon: get("Icon").unwrap_or_default() })
}

/// Everything in the app menus, the user's own and Wine's included.
pub fn installed() -> Vec<App> {
    let mut all = BTreeMap::new();
    for root in folders() {
        collect(&root, &root, &mut all);
    }
    let mut apps: Vec<App> = all.into_values().flatten().collect();
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    apps
}

/// Finds the app a window belongs to by what the window calls itself.
pub fn owner<'a>(apps: &'a [App], instance: &str, class: &str) -> Option<&'a App> {
    let same = |a: &str| !a.is_empty() && (a.eq_ignore_ascii_case(class) || a.eq_ignore_ascii_case(instance));
    let stem = |a: &App| a.id.trim_end_matches(".desktop").to_string();
    let tests: [&dyn Fn(&App) -> bool; 4] = [
        &|a| a.class.as_deref().is_some_and(same),
        &|a| same(&stem(a)),
        &|a| same(&a.program),
        // "org.gnome.Maps" often shows up as plain "maps".
        &|a| stem(a).rsplit('.').next().is_some_and(same),
    ];
    tests.iter().find_map(|t| apps.iter().find(|a| t(a)))
}

fn find(id: &str) -> Option<App> {
    crate::shared().apps.lock().unwrap().iter().find(|a| a.id == id).cloned()
}

pub fn launch(id: &str) -> Result<(), String> {
    if let Some(path) = id.strip_prefix("exe:") {
        return spawn("orchard-open", &[path]);
    }
    // Shortcuts made by Windows installers. They run under the same limits as the
    // installer did.
    if id.starts_with("wine-") {
        return spawn("orchard-open", &["--shortcut", id]);
    }
    let id = id.to_string();
    // Many apps are asked to open over D-Bus, and the request is lost if whoever sent
    // it quits before the app is up. We stay, so this is done from right here.
    on_main(move || Some(start(&id))).unwrap_or_else(|| Err("The desktop is busy. Try again".into()))
}

fn start(id: &str) -> Result<(), String> {
    let app = gtk::gio::AppInfo::all().into_iter().find(|a| a.id().as_deref() == Some(id));
    app.ok_or("That app isn’t installed any more")?.launch(&[], gtk::gio::AppLaunchContext::NONE).map_err(|e| e.to_string())
}

/// Opens a file, folder, web address or part of the system. The interface asks
/// for those parts by the names Windows gives them.
pub fn open(what: &str) -> Result<(), String> {
    match what {
        "shell:RecycleBinFolder" => spawn("nautilus", &["trash:///"]),
        "shell:Downloads" => spawn("nautilus", &[&home().join("Downloads").to_string_lossy()]),
        "taskmgr.exe" => spawn("resources", &[]),
        "ms-windows-store:" => spawn("snap", &["run", "snap-store"]),
        "ms-settings:network-wifi" => spawn("nm-connection-editor", &[]),
        "ms-settings:bluetooth" => spawn("blueman-manager", &[]),
        "ms-settings:display" => spawn("xfce4-display-settings", &[]),
        "ms-settings:mousetouchpad" => spawn("xfce4-mouse-settings", &[]),
        "ms-settings:sound" => spawn("pavucontrol", &[]),
        _ => {
            let uri = if what.starts_with('/') { gtk::gio::File::for_path(what).uri().to_string() } else { what.to_string() };
            on_main(move || Some(gtk::gio::AppInfo::launch_default_for_uri(&uri, gtk::gio::AppLaunchContext::NONE).map_err(|e| e.to_string())))
                .unwrap_or_else(|| Err("The desktop is busy. Try again".into()))
        }
    }
}

pub fn reveal(path: &str) -> Result<(), String> {
    spawn("nautilus", &["--select", path])
}

type Pixels = (Vec<u8>, usize, usize);

pub fn icon(dir: &Path, id: &str) -> Option<Icon> {
    // A window's own picture can change between runs, so it isn't cached.
    if id.starts_with("exe:") {
        let window = crate::shared().windows.lock().unwrap().iter().find(|w| w.app == id).map(|w| w.hwnd)?;
        let (px, w, h) = window_icon(window as u32)?;
        return icons::from_pixels(&px, w, h);
    }
    let app = find(id)?;
    icons::cached(dir, id, || {
        let (px, w, h) = named_icon(app.icon)?;
        icons::from_pixels(&px, w, h)
    })
}

/// Icons for files in Spotlight results.
pub fn file_icon(path: &str) -> Option<Icon> {
    let (kind, _) = gtk::gio::content_type_guess(Some(path), None::<&[u8]>);
    let name = gtk::gio::content_type_get_generic_icon_name(&kind)?;
    let (px, w, h) = named_icon(name.to_string())?;
    icons::from_pixels(&px, w, h)
}

/// Looks an icon up in the theme, or reads it if it's a file.
pub fn named_icon(name: String) -> Option<Pixels> {
    if name.is_empty() {
        return None;
    }
    let file = if name.starts_with('/') {
        PathBuf::from(&name)
    } else {
        let stem = name.trim_end_matches(".png").trim_end_matches(".svg").trim_end_matches(".xpm").to_string();
        on_main(move || gtk::IconTheme::default()?.lookup_icon(&stem, 256, gtk::IconLookupFlags::empty())?.filename())?
    };
    // Most are PNGs, which we can read right here. GTK would start a helper program
    // for each one and hold the whole interface up while it waits.
    let ours = || Some(image::ImageReader::open(&file).ok()?.with_guessed_format().ok()?.decode().ok()?.thumbnail(256, 256).to_rgba8());
    if let Some(px) = ours() {
        let (w, h) = px.dimensions();
        return Some((px.into_raw(), w as usize, h as usize));
    }
    on_main(move || rgba(&gtk::gdk_pixbuf::Pixbuf::from_file_at_size(&file, 256, 256).ok()?))
}

/// The icon theme can only be touched from the main thread.
fn on_main<T: Send + 'static>(look: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    let (tx, rx) = channel();
    crate::app().run_on_main_thread(move || drop(tx.send(look()))).ok()?;
    rx.recv_timeout(Duration::from_secs(20)).ok()?
}

fn rgba(p: &gtk::gdk_pixbuf::Pixbuf) -> Option<Pixels> {
    let p = if p.has_alpha() { p.clone() } else { p.add_alpha(false, 0, 0, 0).ok()? };
    let (w, h, stride) = (p.width() as usize, p.height() as usize, p.rowstride() as usize);
    let bytes = p.read_pixel_bytes();
    let rows = (0..h).flat_map(|y| bytes[y * stride..y * stride + w * 4].iter().copied()).collect();
    Some((rows, w, h))
}

/// The biggest picture a window carries of itself.
pub fn window_icon(window: u32) -> Option<Pixels> {
    let l = x::x()?;
    let all = l.numbers(window, l.a._NET_WM_ICON, AtomEnum::CARDINAL);
    let (mut at, mut best) = (0, None::<(usize, usize, usize)>);
    while let (Some(&w), Some(&h)) = (all.get(at), all.get(at + 1)) {
        let (w, h) = (w as usize, h as usize);
        let end = at + 2 + w.checked_mul(h)?;
        if w == 0 || h == 0 || end > all.len() {
            break;
        }
        if best.is_none_or(|b| w > b.1) {
            best = Some((at + 2, w, h));
        }
        at = end;
    }
    let (from, w, h) = best.filter(|b| b.1 >= 16)?;
    let px = all[from..from + w * h].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect();
    Some((px, w, h))
}

/// First-run dock: whichever of these are actually installed, in this order.
pub fn starter_dock(apps: &[App]) -> Vec<String> {
    let wanted = ["firefox", "org.gnome.Ptyxis", "org.gnome.TextEditor", "org.gnome.Calculator", "net.nokyan.Resources", "snap-store_snap-store", "orchard-open"];
    let have = |name: &&str| apps.iter().any(|a| a.id.strip_suffix(".desktop") == Some(name));
    let mut dock = vec![FINDER.to_string(), "orchard:launchpad".into()];
    dock.extend(wanted.iter().filter(|n| have(n)).map(|n| format!("{n}.desktop")));
    dock.push("orchard:settings".into());
    dock
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, exec: &str, class: Option<&str>) -> App {
        let class = class.map(|c| format!("StartupWMClass={c}\n")).unwrap_or_default();
        let text = format!("[Desktop Entry]\nType=Application\nName={id}\nExec={exec}\n{class}\n[Desktop Action new]\nName=Other\nExec=other\n");
        parse(&text, &format!("{id}.desktop")).unwrap()
    }

    #[test]
    fn reads_launchers_and_skips_hidden_ones() {
        let a = app("notes", "env FOO=1 \"/opt/notes/bin/notes\" %U", None);
        assert_eq!((a.name.as_str(), a.program.as_str()), ("notes", "notes"));
        assert!(parse("[Desktop Entry]\nType=Application\nName=A\nExec=a\nNoDisplay=true\n", "a").is_none());
        assert!(parse("[Desktop Entry]\nType=Application\nName=Uninstall A\nExec=a\n", "a").is_none());
        assert!(parse("[Desktop Entry]\nType=Link\nName=A\nExec=a\n", "a").is_none());
        assert!(parse("[Desktop Entry]\nType=Application\nName=A\nExec=a\nOnlyShowIn=GNOME;Unity;\n", "a").is_none());
        assert!(parse("junk", "a").is_none());
    }

    #[test]
    fn matches_windows_to_apps() {
        let apps = [app("firefox_firefox", "env BAMF_DESKTOP_FILE_HINT=/x /snap/bin/firefox %u", None), app("org.gnome.Maps", "gnome-maps", None), app("wine-Tool", "env WINEPREFIX=/x wine tool.exe", Some("tool.exe"))];
        let id = |i, c| owner(&apps, i, c).map(|a| a.name.as_str());
        assert_eq!(id("Navigator", "firefox"), Some("firefox_firefox"));
        assert_eq!(id("maps", "Maps"), Some("org.gnome.Maps"));
        assert_eq!(id("tool.exe", "tool.exe"), Some("wine-Tool"));
        assert_eq!(id("", ""), None);
        assert_eq!(id("mystery", "Mystery"), None);
    }
}
