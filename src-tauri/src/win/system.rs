//! Battery, network, radios, trash and power.

use super::wide;
use crate::emit;
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::Mutex;
use std::time::Duration;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQueryRecycleBinW, SHQUERYRBINFO};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Status {
    pub battery: Option<Battery>,
    pub network: Option<Network>,
    pub trash: i64,
    pub awake: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
    /// Minutes, when Windows has an estimate.
    pub remaining: Option<u32>,
    pub saver: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Network {
    pub name: String,
    pub wifi: bool,
    /// 0 to 5.
    pub bars: Option<u8>,
}

static NOW: Mutex<Option<Status>> = Mutex::new(None);
static AWAKE: AtomicBool = AtomicBool::new(false);

pub fn now() -> Status {
    NOW.lock().unwrap().clone().unwrap_or_else(read)
}

fn read() -> Status {
    Status { battery: battery(), network: network().ok(), trash: trash(), awake: AWAKE.load(SeqCst) }
}

fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128 is "no battery", 255 is "no idea".
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery {
        percent: s.BatteryLifePercent,
        charging: s.BatteryFlag & 8 != 0,
        plugged: s.ACLineStatus == 1,
        remaining: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
        saver: s.SystemStatusFlag == 1,
    })
}

fn network() -> windows::core::Result<Network> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    let wifi = p.IsWlanConnectionProfile()?;
    let bars = p.GetSignalBars().and_then(|b| b.Value()).ok();
    Ok(Network { name: p.ProfileName()?.to_string(), wifi, bars })
}

fn trash() -> i64 {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    let r = unsafe { SHQueryRecycleBinW(None, &mut info) };
    if r.is_ok() {
        info.i64NumItems
    } else {
        0
    }
}

pub fn empty_trash() -> Result<(), String> {
    // The UI has already asked, so skip Windows' own confirmation and sound.
    unsafe { SHEmptyRecycleBinW(None, None, 0x7) }.map_err(|e| e.message())?;
    poll();
    Ok(())
}

pub fn poll() {
    let status = read();
    let mut now = NOW.lock().unwrap();
    if now.as_ref() != Some(&status) {
        *now = Some(status.clone());
        drop(now);
        emit("system", status);
    }
}

pub fn start() {
    std::thread::spawn(|| {
        super::com_mta();
        loop {
            poll();
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[derive(Serialize)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

pub fn radios() -> Radios {
    let mut out = Radios { wifi: None, bluetooth: None };
    let Ok(all) = Radio::GetRadiosAsync().and_then(|r| r.join()) else { return out };
    for r in all {
        let on = r.State().is_ok_and(|s| s == RadioState::On);
        match r.Kind() {
            Ok(RadioKind::WiFi) => out.wifi = Some(on),
            Ok(RadioKind::Bluetooth) => out.bluetooth = Some(on),
            _ => {}
        }
    }
    out
}

pub fn set_radio(wifi: bool, on: bool) -> windows::core::Result<()> {
    let want = if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth };
    Radio::RequestAccessAsync()?.join()?;
    for r in Radio::GetRadiosAsync()?.join()? {
        if r.Kind()? == want {
            r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
        }
    }
    Ok(())
}

/// Stops the screen sleeping. The request belongs to the thread that makes it,
/// so one thread has to stay alive to hold it.
pub fn keep_awake(on: bool) {
    if AWAKE.swap(on, SeqCst) != on && on {
        std::thread::spawn(|| unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            while AWAKE.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(400));
            }
            SetThreadExecutionState(ES_CONTINUOUS);
        });
    }
    poll();
}

pub fn power(action: &str) -> Result<(), String> {
    let run = |args: &[&str]| {
        std::process::Command::new("shutdown").args(args).creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| e.to_string())
    };
    match action {
        "sleep" => unsafe { SetSuspendState(false, false, false) }.then_some(()).ok_or("Windows refused to sleep".into()),
        "lock" => unsafe { windows::Win32::System::Shutdown::LockWorkStation() }.map_err(|e| e.message()),
        "restart" => run(&["/r", "/t", "0"]),
        "shutdown" => run(&["/s", "/t", "0"]),
        "logout" => run(&["/l"]),
        _ => Err(format!("Unknown power action {action}")),
    }
}

pub fn hour() -> u32 {
    unsafe { GetLocalTime() }.wHour as u32
}

#[derive(Serialize)]
pub struct About {
    /// Orchard's own version. The installer build can set it from the release tag.
    pub version: String,
    pub name: String,
    pub chip: String,
    pub memory: u64,
    pub windows: String,
}

pub fn about() -> About {
    use windows_registry::LOCAL_MACHINE;
    let cpu = LOCAL_MACHINE.open("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0").and_then(|k| k.get_string("ProcessorNameString"));
    let version = LOCAL_MACHINE.open("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let get = |n: &str| version.as_ref().ok().and_then(|k| k.get_string(n).ok()).unwrap_or_default();
    let build: u32 = get("CurrentBuildNumber").parse().unwrap_or(0);
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    About {
        version: crate::app().package_info().version.to_string(),
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        chip: cpu.unwrap_or_default().trim().to_string(),
        memory: (m.ullTotalPhys as f64 / f64::powi(1024.0, 3)).round() as u64,
        // The registry still says "Windows 10" on 11, so go by build number.
        windows: format!("Windows {} {}", if build >= 22000 { 11 } else { 10 }, get("DisplayVersion")),
    }
}

const EXPLORER: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer";
/// Windows holds start-up apps back until things settle. These turn that off.
const NO_DELAY: [&str; 2] = ["StartupDelayInMSec", "WaitForIdleState"];

/// Opens Orchard at sign-in, ahead of the usual queue.
pub fn set_launch_at_login(on: bool) -> Result<(), String> {
    use windows_registry::CURRENT_USER;
    let run = CURRENT_USER.create("Software\\Microsoft\\Windows\\CurrentVersion\\Run").map_err(|e| e.message())?;
    let queue = CURRENT_USER.create(format!("{EXPLORER}\\Serialize")).map_err(|e| e.message())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        run.set_string("Orchard", format!("\"{}\" --login", exe.display())).map_err(|e| e.message())?;
        // Task Manager keeps its own "disabled" list, which would win over ours.
        if let Ok(k) = CURRENT_USER.create(format!("{EXPLORER}\\StartupApproved\\Run")) {
            let _ = k.remove_value("Orchard");
        }
        // Someone who already changed these gets to keep their own values.
        for name in NO_DELAY {
            if queue.get_u32(name).is_err() {
                queue.set_u32(name, 0).map_err(|e| e.message())?;
                let _ = queue.set_u32(format!("{name}.Orchard"), 1);
            }
        }
    } else {
        let _ = run.remove_value("Orchard");
        for name in NO_DELAY {
            if queue.get_u32(format!("{name}.Orchard")).is_ok() {
                let _ = queue.remove_value(name);
                let _ = queue.remove_value(format!("{name}.Orchard"));
            }
        }
    }
    Ok(())
}

pub fn beep() {
    unsafe {
        let _ = windows::Win32::Media::Audio::PlaySoundW(
            wide("SystemNotification").ptr(),
            None,
            windows::Win32::Media::Audio::SND_ALIAS | windows::Win32::Media::Audio::SND_ASYNC,
        );
    }
}
