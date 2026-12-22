//! Screen brightness: WMI for laptop panels, DDC/CI for monitors that allow it.

use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use wmi::WMIConnection;

enum Ask {
    Get(Sender<Option<f32>>),
    Set(f32),
}

static LINE: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();

#[derive(Deserialize)]
#[serde(rename = "WmiMonitorBrightness")]
#[serde(rename_all = "PascalCase")]
struct Panel {
    current_brightness: u8,
}

#[derive(Deserialize)]
#[serde(rename = "WmiMonitorBrightnessMethods")]
struct Methods {
    #[serde(rename = "__Path")]
    path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct SetBrightness {
    timeout: u32,
    brightness: u8,
}

pub fn start() {
    let (tx, rx) = channel();
    let _ = LINE.set(Mutex::new(tx));
    std::thread::spawn(move || run(rx));
}

fn run(rx: Receiver<Ask>) {
    let wmi = WMIConnection::with_namespace_path("ROOT\\WMI").ok();
    let panel = || wmi.as_ref()?.query::<Panel>().ok()?.first().map(|p| p.current_brightness as f32 / 100.0);
    while let Ok(mut ask) = rx.recv() {
        // Only the newest slider position matters.
        while let (Ask::Set(_), Ok(next)) = (&ask, rx.try_recv()) {
            ask = next;
        }
        match ask {
            Ask::Get(reply) => {
                let _ = reply.send(panel().or_else(|| monitor(None)));
            }
            Ask::Set(v) => {
                let v = v.clamp(0.0, 1.0);
                let input = SetBrightness { timeout: 0, brightness: (v * 100.0).round() as u8 };
                let done = wmi.as_ref().and_then(|w| {
                    let m = w.query::<Methods>().ok()?;
                    w.exec_instance_method::<Methods, ()>(&m.first()?.path, "WmiSetBrightness", input).ok()
                });
                if done.is_none() {
                    monitor(Some(v));
                }
            }
        }
    }
}

/// Reads the main monitor's brightness, setting it first if asked to.
fn monitor(set: Option<f32>) -> Option<f32> {
    unsafe {
        let screen = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut count = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count).ok()?;
        let mut found = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(screen, &mut found).ok()?;
        let mut result = None;
        for m in &found {
            let (mut low, mut now, mut high) = (0, 0, 0);
            if GetMonitorBrightness(m.hPhysicalMonitor, &mut low, &mut now, &mut high) == 0 || high <= low {
                continue;
            }
            if let Some(v) = set {
                now = low + ((high - low) as f32 * v).round() as u32;
                SetMonitorBrightness(m.hPhysicalMonitor, now);
            }
            result.get_or_insert((now - low) as f32 / (high - low) as f32);
        }
        let _ = DestroyPhysicalMonitors(&found);
        result
    }
}

pub fn get() -> Option<f32> {
    let (tx, rx) = channel();
    LINE.get()?.lock().unwrap().send(Ask::Get(tx)).ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(3)).ok()?
}

pub fn set(v: f32) {
    if let Some(tx) = LINE.get() {
        let _ = tx.lock().unwrap().send(Ask::Set(v));
    }
}
