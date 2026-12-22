//! Hidden apps: the ones that live in a tray instead of a window. They announce
//! themselves over D-Bus, and usually hand us their menu to draw.

use super::{session_bus, tracker, x, Fault};
use crate::{emit, icons, views};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use zbus::blocking::{connection, Proxy};
use zbus::names::BusName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Extra {
    /// Unique while the app is running.
    pub id: String,
    /// The app's name for itself. This is what "keep in menu bar" remembers.
    pub exe: String,
    pub name: String,
    pub tip: String,
    pub icon: Option<String>,
    #[serde(skip)]
    menu: Option<String>,
}

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";

static KNOWN: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
static EXTRAS: Mutex<Vec<Extra>> = Mutex::new(vec![]);

pub fn now() -> Vec<Extra> {
    EXTRAS.lock().unwrap().clone()
}

struct Watcher;

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    /// Apps pass either a bus name or the path of the item they've made.
    fn register_status_notifier_item(&self, service: &str, #[zbus(header)] from: zbus::message::Header<'_>) {
        let sender = from.sender().map(|s| s.to_string()).unwrap_or_default();
        let item = if service.starts_with('/') { (sender, service.to_string()) } else { (service.to_string(), "/StatusNotifierItem".to_string()) };
        let mut known = KNOWN.lock().unwrap();
        if !known.contains(&item) {
            known.push(item);
        }
    }

    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        KNOWN.lock().unwrap().iter().map(|(bus, path)| format!("{bus}{path}")).collect()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}

pub fn start() {
    std::thread::spawn(|| {
        let serve = || connection::Builder::session()?.serve_at("/StatusNotifierWatcher", Watcher)?.name(WATCHER)?.build();
        let _line = match serve() {
            Ok(l) => l,
            Err(e) => return eprintln!("tray: {e}"),
        };
        loop {
            poll();
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
}

pub fn stop() {}

fn poll() {
    let known = KNOWN.lock().unwrap().clone();
    let old = now();
    let mut found = vec![];
    for (bus, path) in known {
        match read(&bus, &path, &old) {
            Ok(Some(e)) => found.push(e),
            Ok(None) => {}
            Err(_) if gone(&bus) => KNOWN.lock().unwrap().retain(|k| k.0 != bus || k.1 != path),
            // Busy, or slow to start. It keeps its place until next time.
            Err(_) => found.extend(old.iter().find(|e| e.id == format!("{bus}{path}")).cloned()),
        }
    }
    if found != old {
        *EXTRAS.lock().unwrap() = found.clone();
        emit("tray", found);
    }
}

fn gone(bus: &str) -> bool {
    let Ok(name) = BusName::try_from(bus.to_string()) else { return true };
    session_bus().ok().and_then(|b| zbus::blocking::fdo::DBusProxy::new(b).ok()?.name_has_owner(name).ok()) == Some(false)
}

fn item(bus: &str, path: &str) -> Result<Proxy<'static>, Fault> {
    let plain = zbus::proxy::CacheProperties::No;
    Ok(zbus::blocking::proxy::Builder::new(session_bus()?).destination(bus.to_string())?.path(path.to_string())?.interface(ITEM)?.cache_properties(plain).build()?)
}

fn read(bus: &str, path: &str, old: &[Extra]) -> Result<Option<Extra>, Fault> {
    let p = item(bus, path)?;
    let name: String = p.get_property("Id")?;
    let text = |k: &str| p.get_property::<String>(k).unwrap_or_default();
    if text("Status") == "Passive" {
        return Ok(None);
    }
    let id = format!("{bus}{path}");
    let title = text("Title");
    let tip = p.get_property::<OwnedValue>("ToolTip").ok().and_then(|v| Structure::try_from(v).ok()).and_then(|s| s.fields().get(2).and_then(|f| f.downcast_ref::<String>().ok())).unwrap_or_default();
    let menu = p.get_property::<OwnedObjectPath>("Menu").ok().map(|m| m.to_string()).filter(|m| m != "/" && m != "/NO_DBUSMENU");
    let shown = [&title, &tip, &name].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_default();
    let picture = icon(&p).or_else(|| old.iter().find(|e| e.id == id)?.icon.clone());
    Ok(Some(Extra { id, exe: name.to_lowercase(), name: tracker::name_from_path(&shown), tip, icon: picture, menu }))
}

fn icon(p: &Proxy) -> Option<String> {
    let name = p.get_property::<String>("IconName").unwrap_or_default();
    if !name.is_empty() {
        let folder = p.get_property::<String>("IconThemePath").unwrap_or_default();
        let file = ["png", "svg"].iter().map(|e| format!("{folder}/{name}.{e}")).find(|f| !folder.is_empty() && std::path::Path::new(f).exists());
        if let Some((px, w, h)) = super::apps::named_icon(file.unwrap_or(name)) {
            return icons::png_url(px, w as u32, h as u32);
        }
    }
    // Pixels come as ARGB, most significant byte first, in several sizes.
    let all: Vec<(i32, i32, Vec<u8>)> = p.get_property("IconPixmap").ok()?;
    let (w, h, mut px) = all.into_iter().filter(|(w, h, px)| *w > 0 && *h > 0 && px.len() == (*w * *h * 4) as usize).max_by_key(|i| i.0)?;
    px.chunks_exact_mut(4).for_each(|p| p.rotate_left(1));
    icons::png_url(px, w as u32, h as u32)
}

fn split(id: &str) -> Option<(String, String)> {
    KNOWN.lock().unwrap().iter().find(|(b, p)| format!("{b}{p}") == id).cloned()
}

pub fn click(id: &str, right: bool) {
    if let Err(e) = answer(id, right) {
        eprintln!("tray: {}", e.message());
    }
}

/// Passes the click on, or puts up the app's menu if that's what it wants.
fn answer(id: &str, right: bool) -> Result<(), Fault> {
    let Some((bus, path)) = split(id) else { return Ok(()) };
    let menu = now().into_iter().find(|e| e.id == id).and_then(|e| e.menu);
    let (px, py, _) = x::x().and_then(|l| l.pointer()).unwrap_or_default();
    let p = item(&bus, &path)?;
    if !right && !p.get_property("ItemIsMenu").unwrap_or(false) && p.call_method("Activate", &(px, py)).is_ok() {
        return Ok(());
    }
    let Some(menu) = menu else {
        let _ = p.call_method("ContextMenu", &(px, py));
        return Ok(());
    };
    let rows = rows(&bus, &menu)?;
    let at = (px - views::screen().x) as f64 / views::screen().scale;
    views::open_popover(format!("tray:{id}"), json!({ "left": at, "right": at + 12.0, "y": views::MENUBAR + 2.0, "side": "end", "rows": rows }));
    Ok(())
}

pub fn double_click(id: &str) {
    click(id, false);
}

/// One line of an app's menu.
#[derive(Debug, PartialEq, Serialize)]
pub struct Row {
    id: i32,
    label: String,
    off: bool,
    tick: Option<bool>,
    line: bool,
    /// How far in, for the contents of submenus.
    depth: u8,
}

type Node = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

fn rows(bus: &str, path: &str) -> Result<Vec<Row>, Fault> {
    let p = Proxy::new(session_bus()?, bus.to_string(), path.to_string(), MENU)?;
    // Some apps only fill their menu in once they know it's wanted.
    let _ = p.call_method("AboutToShow", &(0i32,));
    let (_, root): (u32, Node) = p.call("GetLayout", &(0i32, -1i32, Vec::<&str>::new()))?;
    let mut out = vec![];
    flatten(root.2, 0, &mut out);
    Ok(out)
}

fn flatten(children: Vec<OwnedValue>, depth: u8, out: &mut Vec<Row>) {
    for child in children {
        let Ok((id, about, inner)) = Structure::try_from(child).map_err(zbus::Error::from).and_then(|s| Node::try_from(s).map_err(zbus::Error::from)) else { continue };
        let text = |k: &str| about.get(k).and_then(|v| v.downcast_ref::<String>().ok()).unwrap_or_default();
        let flag = |k: &str| about.get(k).and_then(|v| v.downcast_ref::<bool>().ok()).unwrap_or(true);
        if !flag("visible") {
            continue;
        }
        let ticked = about.get("toggle-state").and_then(|v| v.downcast_ref::<i32>().ok()) == Some(1);
        out.push(Row {
            id,
            // A single underscore marks the shortcut letter; a double one is real.
            label: text("label").replace("__", "\0").replace('_', "").replace('\0', "_"),
            off: !flag("enabled") || !inner.is_empty(),
            tick: (!text("toggle-type").is_empty()).then_some(ticked),
            line: text("type") == "separator",
            depth,
        });
        flatten(inner, depth + 1, out);
    }
}

/// Tells the app which line was picked.
pub fn pick(id: &str, row: i32) -> Result<(), String> {
    let menu = now().into_iter().find(|e| e.id == id).and_then(|e| e.menu);
    let (Some((bus, _)), Some(menu)) = (split(id), menu) else { return Ok(()) };
    let tell = || -> Result<(), Fault> {
        Proxy::new(session_bus()?, bus, menu, MENU)?.call_method("Event", &(row, "clicked", Value::from(0i32), 0u32))?;
        Ok(())
    };
    tell().map_err(|e| e.message())
}
