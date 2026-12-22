use crate::color::Rgb;

/// What an app icon looks like, so the UI knows how to seat it on a plate.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    /// Visible area: left, top, right, bottom (exclusive).
    pub bounds: (usize, usize, usize, usize),
    /// The art already fills its square, so it becomes the plate itself.
    pub full: bool,
    pub color: Rgb,
    pub luma: f32,
}

const SOLID: u8 = 24;

pub fn analyse(rgba: &[u8], w: usize, h: usize) -> Option<Analysis> {
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    let mut buckets = std::collections::HashMap::<(u8, u8, u8), (f32, [f32; 3])>::new();
    let (mut luma, mut weight) = (0.0f32, 0.0f32);
    for (i, p) in rgba.chunks_exact(4).enumerate() {
        if p[3] < SOLID {
            continue;
        }
        let (x, y) = (i % w, i / w);
        l = l.min(x);
        t = t.min(y);
        r = r.max(x + 1);
        b = b.max(y + 1);
        let a = p[3] as f32 / 255.0;
        luma += Rgb(p[0], p[1], p[2]).luma() * a;
        weight += a;
        // Colorful pixels say more about a brand than greys do.
        let (hi, lo) = (p[0].max(p[1]).max(p[2]) as f32, p[0].min(p[1]).min(p[2]) as f32);
        let vote = a * (0.08 + (hi - lo) / 255.0);
        let slot = buckets.entry((p[0] >> 5, p[1] >> 5, p[2] >> 5)).or_default();
        slot.0 += vote;
        for (sum, v) in slot.1.iter_mut().zip(&p[..3]) {
            *sum += *v as f32 * vote;
        }
    }
    if weight == 0.0 {
        return None;
    }
    let (bw, bh) = (r - l, b - t);
    let aspect = bw as f32 / bh as f32;
    // A circle covers 0.785 of its box, a rounded square 0.95 or so.
    let filled = weight / (bw * bh) as f32;
    let full = (0.94..1.06).contains(&aspect) && filled > 0.9 && bw * 10 > w * 6;
    let (votes, sum) = buckets.values().max_by(|a, b| a.0.total_cmp(&b.0)).copied()?;
    let ch = |i: usize| (sum[i] / votes).round() as u8;
    Some(Analysis { bounds: (l, t, r, b), full, color: Rgb(ch(0), ch(1), ch(2)), luma: luma / weight })
}

/// Windows puts icons that only come in small sizes in the middle of a big empty
/// frame. That's worth spotting, so the real icon can be asked for instead.
pub fn is_framed(rgba: &[u8], w: usize, h: usize) -> bool {
    if w < 96 || h != w {
        return false;
    }
    let edge = w / 10;
    let solid = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3] >= SOLID;
    let near_edge = (0..w * h).any(|i| {
        let (x, y) = (i % w, i / w);
        (x < edge || y < edge || x >= w - edge || y >= h - edge) && solid(x, y)
    });
    let inner = || (edge..h - edge).flat_map(|y| (edge..w - edge).map(move |x| (x, y))).filter(|(x, y)| solid(*x, *y));
    let (Some(l), Some(r)) = (inner().map(|p| p.0).min(), inner().map(|p| p.0).max()) else { return false };
    let (Some(t), Some(b)) = (inner().map(|p| p.1).min(), inner().map(|p| p.1).max()) else { return false };
    near_edge && (r - l) * 2 < w && (b - t) * 2 < h
}

/// Crops to the visible art and centers it on the smallest square that fits.
pub fn trim(rgba: &[u8], w: usize, a: &Analysis) -> (Vec<u8>, usize) {
    let (l, t, r, b) = a.bounds;
    let (bw, bh) = (r - l, b - t);
    let side = bw.max(bh);
    let (ox, oy) = ((side - bw) / 2, (side - bh) / 2);
    let mut out = vec![0u8; side * side * 4];
    for y in 0..bh {
        let from = ((t + y) * w + l) * 4;
        let to = ((oy + y) * side + ox) * 4;
        out[to..to + bw * 4].copy_from_slice(&rgba[from..from + bw * 4]);
    }
    (out, side)
}

/// Windows hands bitmaps over as BGRA, sometimes with an empty alpha channel
/// and usually with color already multiplied by alpha.
pub fn from_bgra(px: &mut [u8]) {
    let blank = px.chunks_exact(4).all(|p| p[3] == 0);
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        if blank {
            p[3] = 255;
        } else if p[3] > 0 && p[3] < 255 {
            let a = p[3] as u32;
            for v in &mut p[..3] {
                *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(w: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        (0..w * w).flat_map(|i| f(i % w, i / w)).collect()
    }

    #[test]
    fn square_art_is_full_and_round_art_is_not() {
        let square = paint(64, |_, _| [200, 30, 30, 255]);
        assert!(analyse(&square, 64, 64).unwrap().full);
        let circle = paint(64, |x, y| {
            let d = ((x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2)).sqrt();
            [30, 200, 30, if d < 31.0 { 255 } else { 0 }]
        });
        let a = analyse(&circle, 64, 64).unwrap();
        assert!(!a.full);
        assert_eq!(a.color, Rgb(30, 200, 30));
    }

    #[test]
    fn color_beats_grey() {
        let art = paint(10, |_, y| if y < 7 { [240, 240, 240, 255] } else { [20, 90, 230, 255] });
        assert_eq!(analyse(&art, 10, 10).unwrap().color, Rgb(20, 90, 230));
    }

    #[test]
    fn trims_and_centers() {
        let inside = |x: usize, y: usize| (4..8).contains(&x) && (6..14).contains(&y);
        let art = paint(16, |x, y| [9, 9, 9, if inside(x, y) { 255 } else { 0 }]);
        let a = analyse(&art, 16, 16).unwrap();
        let (out, side) = trim(&art, 16, &a);
        assert_eq!(side, 8);
        assert_eq!((out[3], out[2 * 4 + 3], out[5 * 4 + 3], out[6 * 4 + 3]), (0, 255, 255, 0));
    }

    #[test]
    fn spots_a_small_icon_lost_in_a_frame() {
        let line = |x: usize, y: usize| x == 4 || y == 4 || x == 251 || y == 251;
        let small = |x: usize, y: usize| (104..152).contains(&x) && (104..152).contains(&y);
        let art = |f: &dyn Fn(usize, usize) -> bool| paint(256, |x, y| [40, 40, 40, if f(x, y) { 255 } else { 0 }]);
        assert!(is_framed(&art(&|x, y| line(x, y) || small(x, y)), 256, 256));
        assert!(!is_framed(&art(&small), 256, 256), "small but unframed just gets trimmed");
        assert!(!is_framed(&art(&|_, _| true), 256, 256));
        let ring = |x: usize, y: usize| (100..127).contains(&((x as f32 - 127.5).hypot(y as f32 - 127.5) as usize));
        assert!(!is_framed(&art(&ring), 256, 256), "a ring is a design, not a frame");
    }

    #[test]
    fn empty_icon_is_none() {
        assert!(analyse(&[0; 64], 4, 4).is_none());
    }

    #[test]
    fn bgra_conversion() {
        let mut px = vec![0, 0, 128, 128, 1, 2, 3, 255];
        from_bgra(&mut px);
        assert_eq!(px, [255, 0, 0, 128, 3, 2, 1, 255]);
        let mut no_alpha = vec![1, 2, 3, 0];
        from_bgra(&mut no_alpha);
        assert_eq!(no_alpha, [3, 2, 1, 255]);
    }
}
