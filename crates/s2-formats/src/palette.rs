//! Gemeinsame Farbpaletten-, Spielerfarben- und RGBA-Hilfsfunktionen fuer lokale Dekoder (Issue #29).

use serde::{Deserialize, Serialize};

/// Maximale Bildkantenlaenge fuer dekodierte Grafiken (Schutz gegen Speicherueberlauf).
pub const MAX_IMAGE_DIM: u16 = 2048;
/// Maximale Pixelzahl pro Einzelbild (4 Mio. Pixel = 16 MiB RGBA).
pub const MAX_IMAGE_PIXELS: usize = 2048 * 2048;

/// Vordefinierte Spielerfarben-Rampen (4 Helligkeitsstufen wie in Siedler 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlayerColorPreset {
    #[default]
    Blue,
    Red,
    Yellow,
    Green,
    Purple,
    Orange,
}

impl PlayerColorPreset {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "red" | "rot" => Self::Red,
            "yellow" | "gelb" => Self::Yellow,
            "green" | "gruen" | "grün" => Self::Green,
            "purple" | "violett" | "lila" => Self::Purple,
            "orange" => Self::Orange,
            _ => Self::Blue,
        }
    }

    /// Liefert 4 RGB-Abstufungen (dunkel -> hell) fuer Spielerfarben-Pixel.
    pub fn ramp_rgb(self) -> [[u8; 3]; 4] {
        match self {
            Self::Blue => [
                [24, 52, 132],
                [46, 92, 198],
                [84, 140, 238],
                [146, 192, 255],
            ],
            Self::Red => [[132, 24, 24], [196, 46, 42], [232, 86, 76], [255, 148, 136]],
            Self::Yellow => [
                [148, 114, 18],
                [206, 166, 32],
                [240, 206, 66],
                [255, 236, 134],
            ],
            Self::Green => [
                [24, 108, 42],
                [46, 158, 68],
                [88, 204, 104],
                [150, 238, 156],
            ],
            Self::Purple => [
                [92, 34, 132],
                [138, 62, 186],
                [182, 104, 224],
                [220, 162, 248],
            ],
            Self::Orange => [
                [152, 68, 18],
                [210, 108, 28],
                [242, 150, 62],
                [255, 196, 122],
            ],
        }
    }

    /// Mappt einen Spielerfarben-Index auf eine RGB-Farbe der gewaehlten Rampe.
    pub fn map_color(self, idx: u8) -> [u8; 3] {
        let ramp = self.ramp_rgb();
        // In Siedler 2 sind Spielerfarben-Indizes meist 0..3 (oder 128..131).
        let shade = if (128..=131).contains(&idx) {
            (idx - 128) as usize
        } else {
            (idx & 0x03) as usize
        };
        ramp[shade.min(3)]
    }
}

/// Fertig dekodiertes 32-Bit-RGBA-Bild mit Ankerpunkt `(nx, ny)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedRgbaImage {
    pub width: u16,
    pub height: u16,
    pub nx: i16,
    pub ny: i16,
    pub rgba: Vec<u8>,
    pub has_player_color: bool,
}

impl DecodedRgbaImage {
    pub fn empty(nx: i16, ny: i16) -> Self {
        Self {
            width: 0,
            height: 0,
            nx,
            ny,
            rgba: Vec::new(),
            has_player_color: false,
        }
    }

    pub fn new_transparent(width: u16, height: u16, nx: i16, ny: i16) -> Self {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            nx,
            ny,
            rgba: vec![0u8; pixel_count.saturating_mul(4)],
            has_player_color: false,
        }
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        if x < self.width as usize && y < self.height as usize {
            let off = (y * self.width as usize + x) * 4;
            if off + 4 <= self.rgba.len() {
                self.rgba[off..off + 4].copy_from_slice(&rgba);
            }
        }
    }

    pub fn get_pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        if x < self.width as usize && y < self.height as usize {
            let off = (y * self.width as usize + x) * 4;
            if off + 4 <= self.rgba.len() {
                return Some([
                    self.rgba[off],
                    self.rgba[off + 1],
                    self.rgba[off + 2],
                    self.rgba[off + 3],
                ]);
            }
        }
        None
    }
}

/// Erzeugt eine eigene, gut lesbare 256-Farben-Fallback-Palette fuer lokale Vorschauen,
/// falls der Nutzer noch keine `.BBM`-Palette ausgewaehlt hat.
pub fn default_s2_fallback_palette() -> Vec<[u8; 3]> {
    let mut pal = Vec::with_capacity(256);
    for i in 0..256usize {
        let rgb = match i {
            // 0..15: Graustufen & UI-Grundtoene
            0..=15 => {
                let v = (i * 17) as u8;
                [v, v, v]
            }
            // 16..63: Erdtoene, Holz, Sand
            16..=63 => {
                let t = i - 16;
                let r = (72 + (t * 3).min(175)) as u8;
                let g = (48 + (t * 2).min(148)) as u8;
                let b = (28 + (t * 2 / 3).min(96)) as u8;
                [r, g, b]
            }
            // 64..111: Gruentoene (Wiese, Wald)
            64..=111 => {
                let t = i - 64;
                let r = (24 + (t * 2).min(120)) as u8;
                let g = (64 + (t * 3).min(175)) as u8;
                let b = (24 + t.min(90)) as u8;
                [r, g, b]
            }
            // 112..127: Wasser-Blautoene
            112..=127 => {
                let t = i - 112;
                [(18 + t * 5) as u8, (58 + t * 8) as u8, (124 + t * 8) as u8]
            }
            // 128..131: Spielerfarben-Standardrampe (Blau)
            128..=131 => PlayerColorPreset::Blue.ramp_rgb()[i - 128],
            // 132..191: Stein, Eisen, Dachziegel, warme Akzente
            132..=191 => {
                let t = i - 132;
                let r = (90 + (t * 5 / 2).min(165)) as u8;
                let g = (74 + (t * 2).min(146)) as u8;
                let b = (66 + (t * 2).min(140)) as u8;
                [r, g, b]
            }
            // 192..254: Volles Spektrum (HSV-aehnlicher Farbkreis)
            192..=254 => {
                let t = (i - 192) as u16;
                let sector = (t * 6) / 63;
                let frac = ((t * 6) % 63) * 4;
                let up = frac.min(255) as u8;
                let down = (255u16.saturating_sub(frac)) as u8;
                match sector {
                    0 => [240, up, 40],
                    1 => [down, 240, 40],
                    2 => [40, 240, up],
                    3 => [40, down, 240],
                    4 => [up, 40, 240],
                    _ => [240, 40, down],
                }
            }
            // 255: Klassischer Transparenz-/Schluesselindex (Magenta-Marker)
            _ => [255, 0, 255],
        };
        pal.push(rgb);
    }
    pal
}

/// Schlaegt eine Palettenfarbe sicher nach (mit Fallback auf Graustufe).
pub fn lookup_palette_rgb(palette: &[[u8; 3]], idx: u8) -> [u8; 3] {
    palette
        .get(idx as usize)
        .copied()
        .unwrap_or([idx, idx, idx])
}

/// Rendert eine Farbpalette als uebersichtliches 16×16-Farbfeld in RGBA8.
pub fn render_palette_swatch(palette: &[[u8; 3]], cell_size: u16) -> DecodedRgbaImage {
    let cell = cell_size.clamp(2, 16) as usize;
    let cols = 16usize;
    let rows = palette.len().div_ceil(cols).clamp(1, 16);
    let width = (cols * cell) as u16;
    let height = (rows * cell) as u16;
    let mut img = DecodedRgbaImage::new_transparent(width, height, 0, 0);

    for (idx, &[r, g, b]) in palette.iter().take(256).enumerate() {
        let gx = idx % cols;
        let gy = idx / cols;
        for py in 0..cell {
            for px in 0..cell {
                let is_border = cell >= 6 && (px == 0 || py == 0);
                let color = if is_border {
                    [r / 2, g / 2, b / 2, 255]
                } else {
                    [r, g, b, 255]
                };
                img.set_pixel(gx * cell + px, gy * cell + py, color);
            }
        }
    }
    img
}
