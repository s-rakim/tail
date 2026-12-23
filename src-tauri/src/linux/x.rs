//! The X server: our connection to it, and the few requests everyone shares.

use crate::views::Screen;
use std::sync::OnceLock;
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        UTF8_STRING,
        WM_CHANGE_STATE,
        _GTK_FRAME_EXTENTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLOSE_WINDOW,
        _NET_CURRENT_DESKTOP,
        _NET_NUMBER_OF_DESKTOPS,
        _NET_WM_DESKTOP,
        _ORCHARD_SLIDE,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_SHOWING_DESKTOP,
        _NET_WM_ICON,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STRUT,
        _NET_WM_STRUT_PARTIAL,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WORKAREA,
    }
}

pub struct Link {
    pub c: RustConnection,
    pub root: Window,
    pub a: Atoms,
}

/// A fresh connection, for threads that sit waiting for events.
pub fn connect() -> Option<Link> {
    let (c, n) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[n].root;
    let a = Atoms::new(&c).ok()?.reply().ok()?;
    Some(Link { c, root, a })
}

/// The shared connection, for one-off requests from any thread.
pub fn x() -> Option<&'static Link> {
    static LINK: OnceLock<Option<Link>> = OnceLock::new();
    LINK.get_or_init(connect).as_ref()
}

impl Link {
    pub fn numbers(&self, w: Window, prop: Atom, kind: AtomEnum) -> Vec<u32> {
        let ask = self.c.get_property(false, w, prop, kind, 0, 1 << 22).ok();
        ask.and_then(|r| r.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default()
    }

    pub fn text(&self, w: Window, prop: Atom, kind: Atom) -> Option<String> {
        let r = self.c.get_property(false, w, prop, kind, 0, 1024).ok()?.reply().ok()?;
        (!r.value.is_empty()).then(|| String::from_utf8_lossy(&r.value).into_owned())
    }

    /// Asks the window manager to do something to a window.
    pub fn tell(&self, w: Window, kind: Atom, data: [u32; 5]) {
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.c.send_event(false, self.root, mask, ClientMessageEvent::new(32, w, kind, data));
        let _ = self.c.flush();
    }

    /// The frame the window manager put around a window, or the window itself.
    pub fn frame(&self, w: Window) -> Window {
        let mut at = w;
        while let Some(t) = self.c.query_tree(at).ok().and_then(|r| r.reply().ok()) {
            if t.parent == self.root || t.parent == 0 {
                break;
            }
            at = t.parent;
        }
        at
    }

    pub fn active(&self) -> Window {
        self.numbers(self.root, self.a._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).first().copied().unwrap_or(0)
    }

    pub fn has_state(&self, w: Window, state: Atom) -> bool {
        self.numbers(w, self.a._NET_WM_STATE, AtomEnum::ATOM).contains(&state)
    }

    pub fn pointer(&self) -> Option<(i32, i32, bool)> {
        let p = self.c.query_pointer(self.root).ok()?.reply().ok()?;
        Some((p.root_x as i32, p.root_y as i32, p.mask.contains(KeyButMask::BUTTON1)))
    }
}

/// Gives a window the keyboard. False if it isn't on screen yet.
pub fn focus(w: Window) -> bool {
    let Some(l) = x() else { return true };
    let shown = l.c.get_window_attributes(w).ok().and_then(|r| r.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
    shown && l.c.set_input_focus(InputFocus::PARENT, w, x11rb::CURRENT_TIME).is_ok_and(|r| r.check().is_ok())
}

/// Lets only these parts of a window take clicks. The rest falls through to
/// whatever is underneath.
pub fn shape(window: isize, rects: &[[f64; 4]], scale: f64) {
    let Some(l) = x() else { return };
    let px = |v: f64| (v * scale).round();
    let all: Vec<Rectangle> = rects
        .iter()
        .map(|[x, y, w, h]| Rectangle { x: px(*x) as i16, y: px(*y) as i16, width: px(*w).max(0.0) as u16, height: px(*h).max(0.0) as u16 })
        .collect();
    let _ = l.c.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, window as u32, 0, 0, &all);
    let _ = l.c.flush();
}

/// Reserves a strip along the top or bottom so maximized windows stay clear.
pub fn set_strut(w: Window, top: bool, s: &Screen, thickness: u32) {
    let Some(l) = x() else { return };
    let (from, to) = (s.x.max(0) as u32, (s.x + s.w as i32 - 1).max(0) as u32);
    // Struts count from the edge of everything, not of this monitor.
    let deep = l.c.get_geometry(l.root).ok().and_then(|g| g.reply().ok()).map_or(s.h, |g| g.height as u32);
    let mut part = [0u32; 12];
    if top {
        (part[2], part[8], part[9]) = (s.y.max(0) as u32 + thickness, from, to);
    } else {
        (part[3], part[10], part[11]) = (deep.saturating_sub(s.y as u32 + s.h) + thickness, from, to);
    }
    let _ = l.c.change_property32(PropMode::REPLACE, w, l.a._NET_WM_STRUT_PARTIAL, AtomEnum::CARDINAL, &part);
    let _ = l.c.change_property32(PropMode::REPLACE, w, l.a._NET_WM_STRUT, AtomEnum::CARDINAL, &part[..4]);
    let _ = l.c.flush();
}

pub fn clear_strut(w: Window) {
    let Some(l) = x() else { return };
    let _ = l.c.delete_property(w, l.a._NET_WM_STRUT_PARTIAL);
    let _ = l.c.delete_property(w, l.a._NET_WM_STRUT);
    let _ = l.c.flush();
}
