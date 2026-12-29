//! 256-color palettes, color-cycling ranges, Gouraud 256x256 shading tables, and player color ramps.

use crate::FormatError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Color cycling range from an IFF `CRNG` chunk (used for animated water & lava).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorCycleRange {
    pub rate: u16,
    pub flags: u16,
    pub low: u8,
    pub high: u8,
}

impl ColorCycleRange {
    pub const fn is_active(self) -> bool {
        self.rate > 0 && self.low < self.high
    }
}

/// Classic Settlers II player color base indices inside the standard 256-color game palette.
/// Each player ramp spans 4..8 consecutive brightness steps.
pub const PLAYER_PALETTE_BASES: [u8; 7] = [
    128, // Player 0: Blue (Romans default)
    136, // Player 1: Yellow
    144, // Player 2: Red
    152, // Player 3: Purple
    160, // Player 4: Grey/Black
    168, // Player 5: Green
    176, // Player 6: Orange
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Palette256 {
    pub colors: Vec<Rgb>,
    pub transparent_index: Option<u8>,
    pub cycle_ranges: Vec<ColorCycleRange>,
}

impl Default for Palette256 {
    fn default() -> Self {
        let mut colors = Vec::with_capacity(256);
        for i in 0..=255u8 {
            colors.push(Rgb { r: i, g: i, b: i });
        }
        // Populate fallback player ramps so standalone tests have vivid distinct ramps
        let ramp_seeds: [(u8, u8, u8); 7] = [
            (40, 110, 235),
            (235, 200, 40),
            (220, 48, 44),
            (175, 65, 210),
            (130, 135, 145),
            (48, 185, 75),
            (235, 130, 35),
        ];
        for (p, &(br, bg, bb)) in ramp_seeds.iter().enumerate() {
            let base = PLAYER_PALETTE_BASES[p] as usize;
            for step in 0..8usize {
                let factor = 55 + step * 25; // 55% .. 230%
                colors[base + step] = Rgb {
                    r: ((br as usize * factor) / 160).min(255) as u8,
                    g: ((bg as usize * factor) / 160).min(255) as u8,
                    b: ((bb as usize * factor) / 160).min(255) as u8,
                };
            }
        }
        Self {
            colors,
            transparent_index: Some(254),
            cycle_ranges: Vec::new(),
        }
    }
}

impl Palette256 {
    pub fn from_rgb_bytes(
        raw_768: &[u8],
        transparent_index: Option<u8>,
    ) -> Result<Self, FormatError> {
        if raw_768.len() < 768 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 768,
                available: raw_768.len(),
            });
        }
        let mut colors = Vec::with_capacity(256);
        for &[r, g, b] in raw_768[..768].as_chunks::<3>().0 {
            colors.push(Rgb { r, g, b });
        }
        Ok(Self {
            colors,
            transparent_index,
            cycle_ranges: Vec::new(),
        })
    }

    /// Parse a `BobType = 5` palette record (`bt: u16 == 5`, `count: u16 == 256`, `768` RGB bytes).
    pub fn parse_bobtype5(bytes: &[u8]) -> Result<(Self, usize), FormatError> {
        if bytes.len() < 772 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 772,
                available: bytes.len(),
            });
        }
        let bt = u16::from_le_bytes([bytes[0], bytes[1]]);
        let count = u16::from_le_bytes([bytes[2], bytes[3]]);
        if bt != 5 || count != 256 {
            return Err(FormatError::Malformed(format!(
                "invalid bobtype 5 palette header: bt={bt}, count={count}"
            )));
        }
        let pal = Self::from_rgb_bytes(&bytes[4..772], Some(0))?;
        Ok((pal, 772))
    }

    /// Produce a color-cycled copy of this palette at `tick` for water/lava animation.
    pub fn cycled(&self, tick: u32) -> Self {
        let mut next = self.clone();
        for range in &self.cycle_ranges {
            if !range.is_active() {
                continue;
            }
            let lo = range.low as usize;
            let hi = range.high as usize;
            let span = hi - lo + 1;
            if span <= 1 || hi >= next.colors.len() {
                continue;
            }
            let shift = (tick as usize) % span;
            if shift == 0 {
                continue;
            }
            let reverse = (range.flags & 2) != 0;
            for i in 0..span {
                let src = if reverse {
                    lo + (i + shift) % span
                } else {
                    lo + (i + span - shift) % span
                };
                next.colors[lo + i] = self.colors[src];
            }
        }
        next
    }
}

/// 256x256 Gouraud shading lookup table (`GOU5.DAT`, `GOU6.DAT`, `GOU7.DAT`).
#[derive(Debug, Clone)]
pub struct GouraudTable {
    table: Vec<u8>,
}

impl GouraudTable {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() != 65_536 {
            return Err(FormatError::Malformed(format!(
                "Gouraud table must be 65536 bytes, got {}",
                bytes.len()
            )));
        }
        Ok(Self {
            table: bytes.to_vec(),
        })
    }

    #[inline]
    pub fn shade_index(&self, brightness: u8, color_idx: u8) -> u8 {
        self.table[(brightness as usize) * 256 + (color_idx as usize)]
    }
}

/// Remap table (`REMAP.DAT`: 4-byte header + 256-byte index mapping).
#[derive(Debug, Clone)]
pub struct RemapTable {
    pub header: [u8; 4],
    pub mapping: [u8; 256],
}

impl RemapTable {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 260 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 260,
                available: bytes.len(),
            });
        }
        let mut header = [0u8; 4];
        header.copy_from_slice(&bytes[0..4]);
        let mut mapping = [0u8; 256];
        mapping.copy_from_slice(&bytes[4..260]);
        Ok(Self { header, mapping })
    }
}
