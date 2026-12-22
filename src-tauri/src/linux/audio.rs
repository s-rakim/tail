//! Master volume, through PipeWire. One thread looks after it; everyone else
//! sends it messages.

use super::run;
use crate::emit;
use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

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
    /// Something else on the system changed the sound.
    Look,
}

static LINE: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();
static NOW: Mutex<Option<Audio>> = Mutex::new(None);
const SPEAKER: &str = "@DEFAULT_AUDIO_SINK@";

pub fn ask(a: Ask) {
    if let Some(tx) = LINE.get() {
        let _ = tx.lock().unwrap().send(a);
    }
}

pub fn now() -> Option<Audio> {
    NOW.lock().unwrap().clone()
}

fn read() -> Option<Audio> {
    let said = run("wpctl", &["get-volume", SPEAKER]).ok()?;
    let (level, muted) = parse(&said)?;
    let about = run("wpctl", &["inspect", SPEAKER]).unwrap_or_default();
    let field = |name: &str| about.lines().find_map(|l| l.split_once(&format!("{name} = ")).map(|(_, v)| v.trim().trim_matches('"').to_string()));
    // With no sound card at all, PipeWire makes one up.
    if field("node.name").as_deref() == Some("auto_null") {
        return None;
    }
    Some(Audio { level, muted, device: field("node.description").unwrap_or_default() })
}

/// "Volume: 0.40 [MUTED]"
fn parse(said: &str) -> Option<(f32, bool)> {
    let level = said.split_whitespace().nth(1)?.parse::<f32>().ok()?;
    Some((level.clamp(0.0, 1.0), said.contains("[MUTED]")))
}

fn set(level: f32) {
    let _ = run("wpctl", &["set-volume", SPEAKER, &format!("{:.3}", level.clamp(0.0, 1.0))]);
    mute("0");
}

fn mute(how: &str) {
    let _ = run("wpctl", &["set-mute", SPEAKER, how]);
}

/// Follows the sound server's own account of what's changing.
fn listen() {
    loop {
        if let Ok(mut child) = Command::new("pactl").arg("subscribe").stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
            ask(Ask::Look);
            for line in BufReader::new(child.stdout.take().expect("piped")).lines().map_while(Result::ok) {
                if line.contains("sink #") || line.contains("server") {
                    ask(Ask::Look);
                }
            }
            let _ = child.wait();
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

pub fn start() {
    let (tx, rx) = channel();
    let _ = LINE.set(Mutex::new(tx));
    std::thread::spawn(listen);
    std::thread::spawn(move || {
        // Slider drags shouldn't pop the island open; keys and other apps should.
        let mut quiet_until = Instant::now() + Duration::from_secs(4);
        while let Ok(mut ask) = rx.recv() {
            // Only the newest slider position matters.
            while let (Ask::Level(_) | Ask::Look, Ok(next)) = (&ask, rx.try_recv()) {
                ask = next;
            }
            let mut key = false;
            match ask {
                Ask::Level(v) => {
                    set(v);
                    quiet_until = Instant::now() + Duration::from_millis(600);
                }
                Ask::Muted(m) => {
                    mute(if m { "1" } else { "0" });
                    quiet_until = Instant::now() + Duration::from_millis(600);
                }
                Ask::Key(0) => {
                    key = true;
                    mute("toggle");
                }
                Ask::Key(step) => {
                    key = true;
                    // Sixteen steps from silent to full, like a Mac.
                    set(((now().unwrap_or_default().level * 16.0).round() + step as f32) / 16.0);
                }
                Ask::Look => {}
            }
            let audio = read();
            let mut last = NOW.lock().unwrap();
            let moved = matches!((&*last, &audio), (Some(l), Some(a)) if l.level != a.level || l.muted != a.muted);
            let changed = *last != audio;
            *last = audio.clone();
            drop(last);
            if changed || (key && audio.is_some()) {
                let show = key || (moved && Instant::now() > quiet_until);
                emit("audio", serde_json::json!({ "audio": audio, "show": show }));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_volume() {
        assert_eq!(super::parse("Volume: 0.40"), Some((0.4, false)));
        assert_eq!(super::parse("Volume: 1.20 [MUTED]\n"), Some((1.0, true)));
        assert_eq!(super::parse(""), None);
    }
}
