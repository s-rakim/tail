//! Draws the close, minimise and zoom buttons that cover a window's own.

use crate::color::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Close,
    Minimize,
    Zoom,
}

const ORDER: [Button; 3] = [Button::Close, Button::Minimize, Button::Zoom];
const RADIUS: f32 = 7.0;
const PITCH: f32 = 23.0;
/// Space between the last light and the window edge.
const MARGIN: f32 = 18.0;

fn center(i: usize, w: f32, h: f32, scale: f32) -> (f32, f32) {
    let right = w - MARGIN * scale;
    (right - (2 - i) as f32 * PITCH * scale, h / 2.0)
}

pub fn hit(x: f32, y: f32, w: usize, h: usize, scale: f32) -> Option<Button> {
    ORDER.into_iter().enumerate().find_map(|(i, b)| {
        let (cx, cy) = center(i, w as f32, h as f32, scale);
        let near = (x - cx).abs() <= PITCH * scale / 2.0 && (y - cy).abs() <= 13.0 * scale;
        near.then_some(b)
    })
}

/// Premultiplied BGRA, ready for `UpdateLayeredWindow`. `patch` is the title
/// bar color used to hide the buttons underneath.
pub fn render(w: usize, h: usize, scale: f32, patch: Rgb, hover: bool, pressed: Option<Button>) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 4);
    let fills = [Rgb(255, 95, 87), Rgb(254, 188, 46), Rgb(40, 200, 64)];
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut c = patch;
            for (i, button) in ORDER.into_iter().enumerate() {
                let (cx, cy) = center(i, w as f32, h as f32, scale);
                let (dx, dy) = ((px - cx) / scale, (py - cy) / scale);
                let d = (dx * dx + dy * dy).sqrt();
                let cover = ((RADIUS - d) * scale + 0.5).clamp(0.0, 1.0);
                if cover == 0.0 {
                    continue;
                }
                let mut fill = fills[i];
                if pressed == Some(button) {
                    fill = fill.mix(Rgb(0, 0, 0), 0.22);
                }
                let rim = ((d - (RADIUS - 0.9)) * scale).clamp(0.0, 1.0);
                fill = fill.mix(Rgb(0, 0, 0), rim * 0.14);
                if hover {
                    let ink = ((0.62 - glyph(button, dx, dy)) * scale + 0.5).clamp(0.0, 1.0);
                    fill = fill.mix(Rgb(0, 0, 0), ink * 0.58);
                }
                c = c.mix(fill, cover);
            }
            out.extend([c.2, c.1, c.0, 255]);
        }
    }
    out
}

/// Distance from a point to the center line of the symbol, in light-sized units.
fn glyph(b: Button, x: f32, y: f32) -> f32 {
    let segment = |ax: f32, ay: f32, bx: f32, by: f32| {
        let (vx, vy) = (bx - ax, by - ay);
        let t = (((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        ((x - ax - vx * t).powi(2) + (y - ay - vy * t).powi(2)).sqrt()
    };
    match b {
        Button::Close => segment(-2.6, -2.6, 2.6, 2.6).min(segment(-2.6, 2.6, 2.6, -2.6)),
        Button::Minimize => segment(-3.4, 0.0, 3.4, 0.0),
        Button::Zoom => {
            // Two solid corners facing away from each other.
            let corner = |x: f32, y: f32| ((-2.9 - x).max(-2.9 - y).max((x + y + 1.3) * 0.7071)).max(0.0) + 0.3;
            corner(x, y).min(corner(-x, -y))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 138;
    const H: usize = 32;
    const PATCH: Rgb = Rgb(243, 243, 243);

    fn at(img: &[u8], x: usize, y: usize) -> Rgb {
        let p = &img[(y * W + x) * 4..];
        Rgb(p[2], p[1], p[0])
    }

    #[test]
    fn covers_everything_and_puts_colors_in_order() {
        let img = render(W, H, 1.0, PATCH, false, None);
        assert_eq!(img.len(), W * H * 4);
        assert!(img.chunks(4).all(|p| p[3] == 255));
        assert_eq!(at(&img, 0, 0), PATCH);
        let row: Vec<Rgb> = (0..3).map(|i| at(&img, center(i, W as f32, H as f32, 1.0).0 as usize, H / 2)).collect();
        assert_eq!(row, [Rgb(255, 95, 87), Rgb(254, 188, 46), Rgb(40, 200, 64)]);
    }

    #[test]
    fn symbols_only_show_on_hover() {
        let (plain, hover) = (render(W, H, 1.0, PATCH, false, None), render(W, H, 1.0, PATCH, true, None));
        for (i, b) in ORDER.into_iter().enumerate() {
            let (cx, _) = center(i, W as f32, H as f32, 1.0);
            let changed = (0..H).any(|y| at(&plain, cx as usize - 2, y) != at(&hover, cx as usize - 2, y));
            assert!(changed, "{b:?}");
        }
    }

    #[test]
    fn clicks_land_on_the_light_you_see() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (w, h) = ((138.0 * scale) as usize, (32.0 * scale) as usize);
            for (i, b) in ORDER.into_iter().enumerate() {
                let (cx, cy) = center(i, w as f32, h as f32, scale);
                assert_eq!(hit(cx, cy, w, h, scale), Some(b));
            }
            assert_eq!(hit(2.0, 2.0, w, h, scale), None);
        }
    }
}
