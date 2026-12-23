//! Something to see while a window closes.
//!
//! An app takes its picture along the moment it closes a window, which leaves the
//! compositor an empty frame to shrink. So every so often this copies what the front
//! window looks like and makes that the background of its frame. Nobody sees it, since
//! the window covers it, until the window goes. Copies stay inside the X server, which
//! drops each one along with its frame.

use super::tracker;
use super::x::{connect, Link};
use crate::shared;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::xproto::*;

const EVERY: Duration = Duration::from_millis(700);

fn back(l: &Link, w: Window) -> Option<()> {
    let frame = l.frame(w);
    // Without a frame there's only the app's own window, and that's not ours to touch.
    if frame == w || l.c.get_window_attributes(frame).ok()?.reply().ok()?.map_state != MapState::VIEWABLE {
        return None;
    }
    let g = l.c.get_geometry(frame).ok()?.reply().ok()?;
    let (live, copy, gc) = (l.c.generate_id().ok()?, l.c.generate_id().ok()?, l.c.generate_id().ok()?);
    l.c.composite_name_window_pixmap(frame, live).ok()?.check().ok()?;
    let _ = l.c.create_pixmap(g.depth, copy, frame, g.width, g.height);
    let _ = l.c.create_gc(gc, copy, &CreateGCAux::new());
    let _ = l.c.copy_area(live, copy, gc, 0, 0, 0, 0, g.width, g.height);
    let _ = l.c.change_window_attributes(frame, &ChangeWindowAttributesAux::new().background_pixmap(copy));
    let _ = l.c.free_gc(gc);
    let _ = l.c.free_pixmap(copy);
    let _ = l.c.free_pixmap(live);
    l.c.flush().ok()
}

pub fn start() {
    std::thread::spawn(|| {
        let Some(l) = connect() else { return };
        // The composite extension wants to be asked for its version before anything else.
        let _ = l.c.composite_query_version(0, 4).map(|r| r.reply());
        loop {
            std::thread::sleep(EVERY);
            let on = shared().settings.lock().unwrap().motion && !tracker::is_fullscreen();
            if let Some(w) = Some(tracker::front()).filter(|w| on && *w != 0) {
                back(&l, w);
            }
            // Answers to requests about windows that are gone by now.
            while let Ok(Some(_)) = l.c.poll_for_event() {}
        }
    });
}
