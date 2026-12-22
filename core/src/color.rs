#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(hex: &str) -> Option<Self> {
        let h = hex.strip_prefix('#')?;
        if h.len() != 6 || !h.is_ascii() {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        Some(Self((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Perceived brightness, 0 to 1.
    pub fn luma(self) -> f32 {
        (0.2126 * self.0 as f32 + 0.7152 * self.1 as f32 + 0.0722 * self.2 as f32) / 255.0
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
        Self(f(self.0, other.0), f(self.1, other.1), f(self.2, other.2))
    }

    /// 0x00BBGGRR, the way GDI and the registry store colors.
    pub fn colorref(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }
}

/// The eight-entry `AccentPalette` Explorer expects: three lighter shades, the
/// accent, three darker ones, then the accent again.
pub fn windows_palette(accent: Rgb) -> [u8; 32] {
    let (white, black) = (Rgb(255, 255, 255), Rgb(0, 0, 0));
    let shades = [
        accent.mix(white, 0.62),
        accent.mix(white, 0.42),
        accent.mix(white, 0.2),
        accent,
        accent.mix(black, 0.2),
        accent.mix(black, 0.4),
        accent.mix(black, 0.6),
        accent,
    ];
    let mut out = [0u8; 32];
    for (slot, c) in out.chunks_exact_mut(4).zip(shades) {
        slot.copy_from_slice(&[c.0, c.1, c.2, 0xff]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        assert_eq!(Rgb::parse("#0A84FF"), Some(Rgb(10, 132, 255)));
        assert_eq!(Rgb(10, 132, 255).hex(), "#0a84ff");
        for bad in ["0A84FF", "#fff", "#gggggg", "#ééé"] {
            assert_eq!(Rgb::parse(bad), None);
        }
    }

    #[test]
    fn palette_runs_light_to_dark() {
        let p = windows_palette(Rgb(10, 132, 255));
        let luma: Vec<f32> = p.chunks(4).take(7).map(|c| Rgb(c[0], c[1], c[2]).luma()).collect();
        assert!(luma.windows(2).all(|w| w[0] > w[1]));
        assert_eq!(&p[12..15], &[10, 132, 255]);
    }

    #[test]
    fn colorref_is_bgr() {
        assert_eq!(Rgb(0x11, 0x22, 0x33).colorref(), 0x332211);
    }
}
