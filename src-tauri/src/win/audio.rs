//! Master volume. One thread owns the device; everyone else sends it messages.

use crate::emit;
use serde::Serialize;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Audio {
    pub level: f32,
    pub muted: bool,
    pub device: String,
}

pub enum Ask {
    Level(f32),
    Muted(bool),
    /// One press of a volume key: up, down, or mute.
    Key(i32),
}

static LINE: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();
static NOW: Mutex<Option<Audio>> = Mutex::new(None);

pub fn ask(a: Ask) {
    if let Some(tx) = LINE.get() {
        let _ = tx.lock().unwrap().send(a);
    }
}

pub fn now() -> Option<Audio> {
    NOW.lock().unwrap().clone()
}

unsafe fn connect() -> windows::core::Result<(IAudioEndpointVolume, String)> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let name = device.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName));
    Ok((device.Activate(CLSCTX_ALL, None)?, name.map(|n| n.to_string()).unwrap_or_default()))
}

pub fn start() {
    let (tx, rx) = channel();
    let _ = LINE.set(Mutex::new(tx));
    std::thread::spawn(move || {
        super::com();
        let mut device = None;
        let mut checked = Instant::now();
        // Slider drags shouldn't pop the island open; keys and other apps should.
        let mut quiet_until = Instant::now() + Duration::from_secs(2);
        loop {
            let message = rx.recv_timeout(Duration::from_millis(120)).ok();
            if device.is_none() || checked.elapsed() > Duration::from_secs(2) {
                device = unsafe { connect() }.ok();
                checked = Instant::now();
            }
            let Some((volume, name)) = &device else {
                if NOW.lock().unwrap().take().is_some() {
                    emit("audio", serde_json::json!({ "audio": null, "show": false }));
                }
                continue;
            };
            let read = || unsafe {
                Some(Audio {
                    level: volume.GetMasterVolumeLevelScalar().ok()?,
                    muted: volume.GetMute().ok()?.as_bool(),
                    device: name.clone(),
                })
            };
            let set = |level: f32| unsafe { volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()) };
            let mut key = false;
            match message {
                Some(Ask::Level(v)) => {
                    let _ = set(v);
                    let _ = unsafe { volume.SetMute(false, std::ptr::null()) };
                    quiet_until = Instant::now() + Duration::from_millis(600);
                }
                Some(Ask::Muted(m)) => {
                    let _ = unsafe { volume.SetMute(m, std::ptr::null()) };
                    quiet_until = Instant::now() + Duration::from_millis(600);
                }
                Some(Ask::Key(step)) => {
                    key = true;
                    if let Some(a) = read() {
                        if step == 0 {
                            let _ = unsafe { volume.SetMute(!a.muted, std::ptr::null()) };
                        } else {
                            // Sixteen steps from silent to full, like a Mac.
                            let _ = set(((a.level * 16.0).round() + step as f32) / 16.0);
                            let _ = unsafe { volume.SetMute(false, std::ptr::null()) };
                        }
                    }
                }
                None => {}
            }
            let Some(audio) = read() else {
                device = None;
                continue;
            };
            let mut last = NOW.lock().unwrap();
            let moved = last.as_ref().is_none_or(|l| l.level != audio.level || l.muted != audio.muted);
            let changed = last.as_ref() != Some(&audio);
            let first = last.is_none();
            *last = Some(audio.clone());
            drop(last);
            if changed || key {
                let show = key || (moved && !first && Instant::now() > quiet_until);
                emit("audio", serde_json::json!({ "audio": audio, "show": show }));
            }
        }
    });
}
