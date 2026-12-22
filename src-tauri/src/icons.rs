//! App icons as the interface wants them: trimmed, measured and ready to draw.

use base64::Engine;
use orchard_core::icon;
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Icon {
    pub src: String,
    pub full: bool,
    pub color: String,
    pub luma: f32,
}

fn cache_path(dir: &Path, id: &str) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // Raise the number whenever icons are read differently, to drop old copies.
    (id, 2u8).hash(&mut h);
    dir.join("icons").join(format!("{:016x}.json", h.finish()))
}

/// Reads an app's icon from the cache, or works it out and remembers it.
pub fn cached(dir: &Path, id: &str, read: impl FnOnce() -> Option<Icon>) -> Option<Icon> {
    let file = cache_path(dir, id);
    if let Some(hit) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        return Some(hit);
    }
    let icon = read()?;
    let _ = std::fs::create_dir_all(file.parent()?);
    let _ = std::fs::write(&file, serde_json::to_vec(&icon).ok()?);
    Some(icon)
}

pub fn from_pixels(rgba: &[u8], w: usize, h: usize) -> Option<Icon> {
    let a = icon::analyse(rgba, w, h)?;
    let (px, side) = icon::trim(rgba, w, &a);
    Some(Icon { src: png_url(px, side as u32, side as u32)?, full: a.full, color: a.color.hex(), luma: a.luma })
}

pub fn png_url(rgba: Vec<u8>, w: u32, h: u32) -> Option<String> {
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_raw(w, h, rgba)?.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(data_url("image/png", png.get_ref()))
}

pub fn data_url(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}
