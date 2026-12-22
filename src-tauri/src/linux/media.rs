//! Whatever is playing, from any app that speaks MPRIS. Browsers, music and
//! video players nearly all do.

use super::{session_bus, Fault};
use crate::emit;
use gtk::gio::prelude::FileExt;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use zbus::blocking::{fdo, Proxy};
use zbus::zvariant::{ObjectPath, OwnedValue};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    /// Seconds.
    pub position: f64,
    pub duration: f64,
    pub art: Option<String>,
}

static NOW: Mutex<Option<Track>> = Mutex::new(None);
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

pub fn now() -> Option<Track> {
    NOW.lock().unwrap().clone()
}

/// The player that's playing, or failing that, one that's paused.
fn player() -> Result<Option<(Proxy<'static>, String)>, Fault> {
    let bus = session_bus()?;
    let mut paused = None;
    for name in fdo::DBusProxy::new(bus)?.list_names()? {
        let name = name.to_string();
        if !name.starts_with("org.mpris.MediaPlayer2.") {
            continue;
        }
        let p = Proxy::new(bus, name.clone(), PATH, PLAYER)?;
        match p.get_property::<String>("PlaybackStatus").unwrap_or_default().as_str() {
            "Playing" => return Ok(Some((p, name))),
            "Paused" => paused = paused.or(Some((p, name))),
            _ => {}
        }
    }
    Ok(paused)
}

fn seconds(v: &OwnedValue) -> Option<f64> {
    // Players disagree on whether this is signed.
    let us = i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|u| u as i64))?;
    Some(us as f64 / 1e6)
}

fn read(last: Option<&Track>) -> Result<Option<Track>, Fault> {
    let Some((p, name)) = player()? else { return Ok(None) };
    let about: HashMap<String, OwnedValue> = p.get_property("Metadata")?;
    let text = |k: &str| about.get(k).and_then(|v| v.downcast_ref::<String>().ok()).unwrap_or_default();
    let title = text("xesam:title");
    if title.is_empty() {
        return Ok(None);
    }
    let artist = about.get("xesam:artist").and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok()).unwrap_or_default().join(", ");
    let duration = about.get("mpris:length").and_then(seconds).unwrap_or(0.0);
    let position = p.get_property::<i64>("Position").map_or(0.0, |us| us as f64 / 1e6);
    let playing = p.get_property::<String>("PlaybackStatus").is_ok_and(|s| s == "Playing");
    let same = last.filter(|l| l.title == title && l.artist == artist);
    let art = same.and_then(|l| l.art.clone()).or_else(|| cover(&text("mpris:artUrl")));
    let app = name.trim_start_matches("org.mpris.MediaPlayer2.").split('.').next().unwrap_or_default().to_string();
    Ok(Some(Track { title, artist, app, playing, position: position.clamp(0.0, duration.max(position)), duration, art }))
}

/// Only covers already on this computer. Fetching others would tell strangers
/// what's playing.
fn cover(url: &str) -> Option<String> {
    let path = gtk::gio::File::for_uri(url).path()?;
    crate::wallpaper::thumbnail(&std::fs::read(path).ok()?, 240)
}

pub fn start() {
    std::thread::spawn(|| loop {
        let last = now();
        if let Ok(track) = read(last.as_ref()) {
            let steady = matches!((&last, &track), (Some(a), Some(b))
                if (b.position - a.position - if b.playing { 1.0 } else { 0.0 }).abs() < 1.2
                    && Track { position: 0.0, ..a.clone() } == Track { position: 0.0, ..b.clone() });
            *NOW.lock().unwrap() = track.clone();
            if !steady && last != track {
                emit("media", track);
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    });
}

pub fn control(action: &str, value: f64) -> Result<(), Fault> {
    let Some((p, _)) = player()? else { return Ok(()) };
    match action {
        "toggle" => p.call_method("PlayPause", &()).map(drop)?,
        "next" => p.call_method("Next", &()).map(drop)?,
        "previous" => p.call_method("Previous", &()).map(drop)?,
        "seek" => {
            let about: HashMap<String, OwnedValue> = p.get_property("Metadata")?;
            // Some players send the track's id as a plain string.
            let id = about.get("mpris:trackid").and_then(|v| v.downcast_ref::<ObjectPath>().map(|p| p.to_string()).or_else(|_| v.downcast_ref::<String>()).ok());
            let id = ObjectPath::try_from(id.unwrap_or_else(|| "/".into()))?;
            p.call_method("SetPosition", &(id, (value * 1e6) as i64)).map(drop)?;
        }
        _ => {}
    }
    Ok(())
}
