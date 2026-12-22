//! Turns the desktop picture into the soft backdrop our glass is made from.

use crate::icons::data_url;
use crate::os::theme;
use image::{imageops, DynamicImage, ImageFormat, RgbImage};
use serde::Serialize;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

#[derive(Clone, Serialize)]
pub struct Backdrop {
    pub blur: String,
    pub sharp: String,
    /// Brightness behind the menu bar, 0 to 1.
    pub top: f32,
}

type Stamp = (PathBuf, Option<SystemTime>, (u32, u32));
static CACHE: Mutex<Option<(Stamp, Option<Backdrop>)>> = Mutex::new(None);

fn stamp(screen: (u32, u32)) -> Option<Stamp> {
    let path = theme::wallpaper()?;
    let time = path.metadata().and_then(|m| m.modified()).ok();
    Some((path, time, screen))
}

pub fn changed(screen: (u32, u32)) -> bool {
    let now = stamp(screen);
    CACHE.lock().unwrap().as_ref().is_some_and(|(s, _)| Some(s) != now.as_ref())
}

pub fn backdrop(screen: (u32, u32)) -> Option<Backdrop> {
    let now = stamp(screen)?;
    let mut cache = CACHE.lock().unwrap();
    if let Some((s, b)) = cache.as_ref() {
        if *s == now {
            return b.clone();
        }
    }
    let made = decode(&now.0).map(|img| make(img, screen));
    *cache = Some((now, made.clone()));
    made
}

fn decode(path: &PathBuf) -> Option<DynamicImage> {
    image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()
}

fn make(img: DynamicImage, (sw, sh): (u32, u32)) -> Backdrop {
    // Same crop the desktop uses for "Fill", so our glass lines up with the desktop.
    let w = 1600.min(sw.max(1));
    let h = (w as f64 * sh as f64 / sw.max(1) as f64).round().max(1.0) as u32;
    let sharp = img.resize_to_fill(w, h, imageops::FilterType::Triangle).to_rgb8();
    let small = imageops::resize(&sharp, w / 4, (h / 4).max(1), imageops::FilterType::Triangle);
    let blur = imageops::fast_blur(&small, w as f32 / 160.0);
    let strip = (blur.height() / 28).max(1);
    let luma: f32 = blur.rows().take(strip as usize).flatten().map(|p| orchard_core::color::Rgb(p[0], p[1], p[2]).luma()).sum();
    let top = luma / (strip * blur.width()) as f32;
    Backdrop { blur: jpeg(blur, 88), sharp: jpeg(sharp, 82), top }
}

fn jpeg(img: RgbImage, quality: u8) -> String {
    let mut out = vec![];
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&img);
    data_url("image/jpeg", &out)
}

/// Puts up one of our own wallpapers, in its day or night version if it has both. Unless
/// `force` is set, leaves the desktop alone if something else is on it.
pub fn follow_theme(name: &str, dark: bool, force: bool) -> bool {
    let dir = &crate::shared().dir;
    let now = theme::wallpaper();
    // Names come from the settings file, so only ever look among our own.
    let find = |file: String| crate::app().asset_resolver().get(format!("/wallpapers/{file}")).map(|a| (file, a.bytes));
    let tone = if dark { "dark" } else { "light" };
    let Some((file, bytes)) = find(format!("{name}-{tone}.jpg")).or_else(|| find(format!("{name}.jpg"))) else { return false };
    let path = dir.join(file);
    if now.as_ref() == Some(&path) || !(force || now.is_some_and(|p| p.starts_with(dir))) {
        return false;
    }
    if std::fs::write(&path, bytes).is_err() {
        return false;
    }
    use_file(&path);
    true
}

pub fn use_file(path: &std::path::Path) {
    theme::change_wallpaper(&crate::shared().dir, &path.to_string_lossy());
    let s = crate::views::screen();
    crate::emit("backdrop", backdrop((s.w, s.h)));
}

/// Shrinks a picture and keeps its transparency.
pub fn thumbnail(bytes: &[u8], side: u32) -> Option<String> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(side, side);
    let mut out = Cursor::new(vec![]);
    img.to_rgba8().write_to(&mut out, ImageFormat::Png).ok()?;
    Some(data_url("image/png", out.get_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_matches_the_screen_and_reads_brightness() {
        let mut img = RgbImage::from_pixel(400, 400, image::Rgb([10, 10, 10]));
        for y in 0..100 {
            for x in 0..400 {
                img.put_pixel(x, y, image::Rgb([250, 250, 250]));
            }
        }
        // A 16:9 screen crops the bright band off the top of a square picture.
        let wide = make(DynamicImage::ImageRgb8(img.clone()), (1920, 1080));
        assert!(wide.top > 0.5, "{}", wide.top);
        let dark = make(DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, image::Rgb([5, 5, 5]))), (1920, 1080));
        assert!(dark.top < 0.1);
        assert!(dark.blur.starts_with("data:image/jpeg;base64,"));
    }

    #[test]
    fn thumbnails_reject_junk() {
        assert!(thumbnail(b"not a picture", 64).is_none());
    }
}
