//! Keyboard shortcuts, volume keys and hot corners.

use super::x::{connect, x, Link};
use super::{audio, display, tracker, Handle};
use crate::{shared, views};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

const ALT: u32 = 0xffe9;
const CTRL: u32 = 0xffe3;
const SHIFT: u32 = 0xffe1;
const SPACE: u32 = 0x20;
const TAB: u32 = 0xff09;
const LEFT: u32 = 0xff51;
const RIGHT: u32 = 0xff53;
const SUPER: ModMask = ModMask::M4;
const QUIETER: u32 = 0x1008_ff11;
const MUTE: u32 = 0x1008_ff12;
const LOUDER: u32 = 0x1008_ff13;
const BRIGHTER: u32 = 0x1008_ff02;
const DIMMER: u32 = 0x1008_ff03;
/// Alt plus one of these stands in for Ctrl when Alt works like Command.
const PASS_ON: &str = "abcfiklnoprstuvwxz";

/// A setting that owns some keys. Turning it on or off claims or frees them.
pub struct Keys(AtomicBool, fn(&Link, bool));

impl Keys {
    pub fn store(&self, on: bool, order: Ordering) {
        if self.0.swap(on, order) != on {
            if let Some(l) = LINE.get() {
                (self.1)(l, on);
                let _ = l.c.flush();
            }
        }
    }
}

// Nothing else on this system answers the volume keys, so they're always ours.
pub static VOLUME_KEYS: Keys = Keys(AtomicBool::new(false), |_, _| {});
pub static SPOTLIGHT_KEY: Keys = Keys(AtomicBool::new(false), |l, on| claim(l, SPACE, ModMask::M1, on));
pub static MAC_KEYS: Keys = Keys(AtomicBool::new(false), |l, on| {
    PASS_ON.chars().chain("qhm".chars()).for_each(|c| claim(l, c as u32, ModMask::M1, on));
});

/// The connection that holds the claimed keys. Only `start` waits on it.
static LINE: OnceLock<Link> = OnceLock::new();

/// The keyboard's codes, looked up by what each key types unshifted.
fn code(l: &Link, sym: u32) -> Option<u8> {
    let (lo, hi) = (l.c.setup().min_keycode, l.c.setup().max_keycode);
    let map = l.c.get_keyboard_mapping(lo, hi - lo + 1).ok()?.reply().ok()?;
    let per = map.keysyms_per_keycode.max(1) as usize;
    map.keysyms.chunks(per).position(|k| k[0] == sym).or_else(|| map.keysyms.chunks(per).position(|k| k.contains(&sym))).map(|i| lo + i as u8)
}

fn claim(l: &Link, sym: u32, mods: ModMask, on: bool) {
    let Some(key) = code(l, sym) else { return };
    // Caps Lock and Num Lock count as modifiers, so ask for each mixture.
    for extra in [ModMask::default(), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
        let _ = if on {
            l.c.grab_key(false, l.root, mods | extra, key, GrabMode::ASYNC, GrabMode::ASYNC)
        } else {
            l.c.ungrab_key(key, l.root, mods | extra)
        };
    }
}

fn named(name: &str) -> Option<u32> {
    Some(match name {
        "ctrl" => CTRL,
        "alt" => ALT,
        "shift" => SHIFT,
        "tab" => TAB,
        "delete" => 0xffff,
        "plus" => '=' as u32,
        "minus" => '-' as u32,
        "f1" => 0xffbe,
        "f11" => 0xffc8,
        n if n.len() == 1 => n.as_bytes()[0].to_ascii_lowercase() as u32,
        _ => return None,
    })
}

fn press(l: &Link, key: u8, down: bool) {
    let kind = if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT };
    let _ = l.c.xtest_fake_input(kind, key, 0, l.root, 0, 0, 0);
}

/// Presses keys together, then lets go in reverse. Names like "ctrl+shift+t".
pub fn chord(keys: &str) {
    let Some(l) = x() else { return };
    match keys {
        "win+tab" => return super::mission::toggle(),
        "win+d" => {
            let shown = l.numbers(l.root, l.a._NET_SHOWING_DESKTOP, AtomEnum::CARDINAL).first() == Some(&1);
            return l.tell(l.root, l.a._NET_SHOWING_DESKTOP, [!shown as u32, 0, 0, 0, 0]);
        }
        _ => {}
    }
    let codes: Vec<u8> = keys.split('+').filter_map(named).filter_map(|s| code(l, s)).collect();
    codes.iter().for_each(|k| press(l, *k, true));
    codes.iter().rev().for_each(|k| press(l, *k, false));
    let _ = l.c.flush();
}

/// Sends Ctrl and a letter to the app while the finger is still on Alt.
fn as_command(l: &Link, key: u8) {
    let (Some(alt), Some(ctrl)) = (code(l, ALT), code(l, CTRL)) else { return };
    let _ = l.c.ungrab_keyboard(x11rb::CURRENT_TIME);
    for (k, down) in [(key, false), (ctrl, true), (alt, false), (key, true), (key, false), (ctrl, false), (alt, true)] {
        press(l, k, down);
    }
    let _ = l.c.flush();
}

/// Hands Alt and a letter back to the app, as if nobody had claimed them.
fn as_typed(l: &Link, key: u8) {
    // Our own claim would only catch it again, so let go for a moment.
    (MAC_KEYS.1)(l, false);
    let _ = l.c.ungrab_keyboard(x11rb::CURRENT_TIME);
    for down in [false, true, false] {
        press(l, key, down);
    }
    let _ = l.c.sync();
    if MAC_KEYS.0.load(Ordering::SeqCst) {
        (MAC_KEYS.1)(l, true);
    }
    let _ = l.c.flush();
}

fn handle(l: &Link, key: u8, state: KeyButMask) {
    let is = |sym: u32| code(l, sym) == Some(key);
    let (alt, ctrl, sup) = (state.contains(KeyButMask::MOD1), state.contains(KeyButMask::CONTROL), state.contains(KeyButMask::MOD4));
    for (sym, step) in [(LOUDER, 1), (QUIETER, -1), (MUTE, 0)] {
        if is(sym) {
            return audio::ask(audio::Ask::Key(step));
        }
    }
    for (sym, step) in [(BRIGHTER, 1), (DIMMER, -1)] {
        if is(sym) {
            return display::nudge(step);
        }
    }
    if sup {
        if is(TAB) {
            super::mission::toggle();
        } else if is(SPACE) {
            views::toggle("launchpad");
        }
        return;
    }
    if alt && ctrl && is('q' as u32) {
        return crate::app().exit(0);
    }
    if alt && ctrl && (is(LEFT) || is(RIGHT)) {
        return super::spaces::step(is(RIGHT), state.contains(KeyButMask::SHIFT));
    }
    if !alt {
        return;
    }
    if is(SPACE) {
        return views::toggle("spotlight");
    }
    let front = tracker::front();
    // Terminals keep every key exactly as they've always had it.
    if tracker::is_terminal(front) {
        return as_typed(l, key);
    }
    if is('m' as u32) {
        tracker::minimize(front);
    } else if is('h' as u32) {
        for_app_of_front(tracker::minimize);
    } else if is('q' as u32) {
        for_app_of_front(tracker::close);
    } else {
        as_command(l, key);
    }
}

fn for_app_of_front(act: fn(Handle)) {
    let front = tracker::front() as isize;
    let windows = shared().windows.lock().unwrap().clone();
    let app = windows.iter().find(|w| w.hwnd == front).map(|w| w.app.clone());
    windows.iter().filter(|w| Some(&w.app) == app.as_ref()).for_each(|w| act(w.hwnd as Handle));
}

pub fn start() {
    let Some(l) = connect() else { return };
    let l = LINE.get_or_init(|| l);
    for sym in [LOUDER, QUIETER, MUTE, BRIGHTER, DIMMER] {
        claim(l, sym, ModMask::default(), true);
    }
    claim(l, TAB, SUPER, true);
    claim(l, SPACE, SUPER, true);
    claim(l, 'q' as u32, ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT, true);
    for arrow in [LEFT, RIGHT] {
        claim(l, arrow, ModMask::CONTROL | ModMask::M1, true);
        claim(l, arrow, ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT, true);
    }
    for keys in [&SPOTLIGHT_KEY, &MAC_KEYS] {
        if keys.0.load(Ordering::SeqCst) {
            (keys.1)(l, true);
        }
    }
    let _ = l.c.flush();
    std::thread::spawn(move || {
        while let Ok(event) = l.c.wait_for_event() {
            if let Event::KeyPress(e) = event {
                handle(l, e.detail, e.state);
            }
        }
    });
    std::thread::spawn(watch_corners);
}

fn watch_corners() {
    let mut last = None;
    loop {
        // Only as often as someone could notice, and barely at all when unused.
        let used = shared().settings.lock().unwrap().corners.iter().any(|c| c != "none");
        std::thread::sleep(Duration::from_millis(if used { 60 } else { 1500 }));
        let Some((px, py, held)) = x().filter(|_| used).and_then(|l| l.pointer()) else { continue };
        let here = views::corner_at(px, py);
        if here != last {
            last = here;
            if let Some(c) = here.filter(|_| !held && !tracker::is_fullscreen()) {
                let action = shared().settings.lock().unwrap().corners[c].clone();
                views::run_corner(&action);
            }
        }
    }
}
