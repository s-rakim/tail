//! Desktops side by side, and sliding between them.
//!
//! To the compositor, a window that leaves with its desktop looks just like one being
//! minimized. So before a switch every window gets a note saying which way things are
//! about to move, and picom-orchard.conf picks the matching motion.

use super::x::{x, Link};
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

/// What a window on every desktop at once says instead of a number.
const EVERYWHERE: u32 = !0;

#[derive(Serialize)]
pub struct Spaces {
    count: u32,
    now: u32,
}

fn read(l: &Link) -> Spaces {
    let one = |a| l.numbers(l.root, a, AtomEnum::CARDINAL).first().copied();
    Spaces { count: one(l.a._NET_NUMBER_OF_DESKTOPS).unwrap_or(1), now: one(l.a._NET_CURRENT_DESKTOP).unwrap_or(0) }
}

pub fn all() -> Option<Spaces> {
    x().map(read)
}

pub fn go(to: u32) {
    let Some(l) = x() else { return };
    let s = read(l);
    if to >= s.count || to == s.now {
        return;
    }
    static TURN: AtomicU32 = AtomicU32::new(0);
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    let windows = l.numbers(l.root, l.a._NET_CLIENT_LIST, AtomEnum::WINDOW);
    let way = if to > s.now { 1 } else { 2 };
    for w in &windows {
        let _ = l.c.change_property32(PropMode::REPLACE, *w, l.a._ORCHARD_SLIDE, AtomEnum::CARDINAL, &[way]);
    }
    let _ = l.c.sync();
    std::thread::spawn(move || {
        // The compositor needs a moment to read the notes.
        std::thread::sleep(Duration::from_millis(35));
        l.tell(l.root, l.a._NET_CURRENT_DESKTOP, [to, 0, 0, 0, 0]);
        std::thread::sleep(Duration::from_millis(600));
        if TURN.load(SeqCst) == turn {
            for w in windows {
                let _ = l.c.delete_property(w, l.a._ORCHARD_SLIDE);
            }
            let _ = l.c.flush();
        }
    });
}

/// One desktop to the left or right, bringing the window in front along if asked.
pub fn step(right: bool, carry: bool) {
    let Some(l) = x() else { return };
    let s = read(l);
    let to = if right { s.now + 1 } else { s.now.wrapping_sub(1) };
    if to >= s.count {
        return;
    }
    let front = super::tracker::front();
    if carry && front != 0 {
        l.tell(front, l.a._NET_WM_DESKTOP, [to, 2, 0, 0, 0]);
    }
    go(to);
}

/// Goes to wherever a window is, before it's brought to the front.
pub fn follow(w: Window) {
    let Some(l) = x() else { return };
    if let Some(at) = l.numbers(w, l.a._NET_WM_DESKTOP, AtomEnum::CARDINAL).first().filter(|d| **d != EVERYWHERE) {
        if *at != read(l).now {
            go(*at);
            std::thread::sleep(Duration::from_millis(70));
        }
    }
}
