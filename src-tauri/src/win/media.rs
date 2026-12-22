//! Whatever is playing, from any app that talks to Windows' media controls.

use crate::emit;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;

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

pub fn now() -> Option<Track> {
    NOW.lock().unwrap().clone()
}

fn session() -> windows::core::Result<Session> {
    Manager::RequestAsync()?.join()?.GetCurrentSession()
}

fn read(manager: &Manager, last: Option<&Track>) -> windows::core::Result<Option<Track>> {
    let Ok(s) = manager.GetCurrentSession() else { return Ok(None) };
    let info = s.TryGetMediaPropertiesAsync()?.join()?;
    let title = info.Title()?.to_string();
    if title.is_empty() {
        return Ok(None);
    }
    let artist = info.Artist()?.to_string();
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    let time = s.GetTimelineProperties()?;
    let secs = |t: windows::Foundation::TimeSpan| t.Duration as f64 / 1e7;
    let duration = secs(time.EndTime()?) - secs(time.StartTime()?);
    let mut position = secs(time.Position()?);
    if playing && duration > 0.0 {
        // Apps report their position only now and then; carry it forward.
        let updated = time.LastUpdatedTime()?.UniversalTime as f64 / 1e7 - 11_644_473_600.0;
        let now = std::time::UNIX_EPOCH.elapsed().map(|d| d.as_secs_f64()).unwrap_or(updated);
        position = (position + (now - updated).clamp(0.0, 86_400.0)).min(duration);
    }
    // Covers often arrive a moment after the title, so keep asking until one does.
    let same = last.filter(|l| l.title == title && l.artist == artist);
    let art = same.and_then(|l| l.art.clone()).or_else(|| {
        let stream = info.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()? as u32;
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        reader.LoadAsync(size).ok()?.join().ok()?;
        let mut bytes = vec![0u8; size as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        crate::wallpaper::thumbnail(&bytes, 240)
    });
    let app = s.SourceAppUserModelId()?.to_string();
    Ok(Some(Track { title, artist, app, playing, position, duration, art }))
}

pub fn start() {
    std::thread::spawn(|| {
        super::com_mta();
        let mut manager = None;
        loop {
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|r| r.join()).ok();
            }
            if let Some(m) = &manager {
                let last = now();
                match read(m, last.as_ref()) {
                    Ok(track) => {
                        let steady = matches!((&last, &track), (Some(a), Some(b))
                            if (b.position - a.position - 0.6).abs() < 1.0
                                && Track { position: 0.0, ..a.clone() } == Track { position: 0.0, ..b.clone() });
                        *NOW.lock().unwrap() = track.clone();
                        if !steady && last != track {
                            emit("media", track);
                        }
                    }
                    Err(_) => manager = None,
                }
            }
            std::thread::sleep(Duration::from_millis(600));
        }
    });
}

pub fn control(action: &str, value: f64) -> windows::core::Result<()> {
    let s = session()?;
    match action {
        "toggle" => s.TryTogglePlayPauseAsync()?.join()?,
        "next" => s.TrySkipNextAsync()?.join()?,
        "previous" => s.TrySkipPreviousAsync()?.join()?,
        "seek" => s.TryChangePlaybackPositionAsync((value * 1e7) as i64)?.join()?,
        _ => false,
    };
    Ok(())
}
