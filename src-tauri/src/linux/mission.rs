//! Mission Control: every open window at once, to pick from.

use super::x::x;
use crate::{icons, shared, views};
use image::{imageops, RgbaImage};
use serde::Serialize;
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::xproto::*;

#[derive(Serialize)]
pub struct Shot {
    pub hwnd: isize,
    pub picture: Option<String>,
    pub w: u32,
    pub h: u32,
}

const WIDEST: u32 = 720;

/// The compositor already keeps a picture of each window and its frame, so even
/// covered ones come out whole.
fn picture(w: Window) -> Option<RgbaImage> {
    let l = x()?;
    let w = l.frame(w);
    let g = l.c.get_geometry(w).ok()?.reply().ok()?;
    let map = l.c.generate_id().ok()?;
    l.c.composite_name_window_pixmap(w, map).ok()?.check().ok()?;
    let got = l.c.get_image(ImageFormat::Z_PIXMAP, map, 0, 0, g.width, g.height, !0).ok().and_then(|r| r.reply().ok());
    let _ = l.c.free_pixmap(map);
    let mut px = got.filter(|i| i.data.len() == g.width as usize * g.height as usize * 4)?.data;
    px.chunks_exact_mut(4).for_each(|p| {
        p.swap(0, 2);
        if g.depth < 32 {
            p[3] = 255;
        }
    });
    RgbaImage::from_raw(g.width as u32, g.height as u32, px)
}

pub fn shots() -> Vec<Shot> {
    let windows = shared().windows.lock().unwrap().clone();
    let one = |hwnd: isize, minimized: bool| {
        let Some(full) = (!minimized).then(|| picture(hwnd as u32)).flatten() else { return Shot { hwnd, picture: None, w: 4, h: 3 } };
        let (w, h) = full.dimensions();
        let to = WIDEST.min(w);
        let small = imageops::resize(&full, to, (h * to / w).max(1), imageops::FilterType::Triangle);
        let (sw, sh) = small.dimensions();
        Shot { hwnd, picture: icons::png_url(small.into_raw(), sw, sh), w, h }
    };
    std::thread::scope(|s| {
        let jobs: Vec<_> = windows.iter().map(|w| s.spawn(|| one(w.hwnd, w.minimized))).collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    })
}

pub fn toggle() {
    views::toggle("mission");
}
