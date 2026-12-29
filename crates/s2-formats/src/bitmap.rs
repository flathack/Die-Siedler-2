//! Settlers II sprite bitmap decoders (`BobType` 2 RLE, 3 Font, 4 Player-Colored RLE, 7 Shadow, 14 Raw).

use crate::FormatError;
use crate::palette::{PLAYER_PALETTE_BASES, Palette256};
use serde::{Deserialize, Serialize};

pub const PIXEL_TRANSPARENT: u16 = 0xFFFF;
pub const PIXEL_SHADOW: u16 = 0xFFFE;
pub const PIXEL_PLAYER_FLAG: u16 = 0x8000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedSprite {
    pub nx: i16,
    pub ny: i16,
    pub width: u16,
    pub height: u16,
    /// Length `width * height`. Uses `0..=255`, `PIXEL_TRANSPARENT`, `PIXEL_SHADOW`, or `PIXEL_PLAYER_FLAG | shade`.
    pub pixels: Vec<u16>,
}

impl IndexedSprite {
    pub fn empty() -> Self {
        Self {
            nx: 0,
            ny: 0,
            width: 0,
            height: 0,
            pixels: Vec::new(),
        }
    }

    pub fn render_rgba(&self, palette: &Palette256, player_id: u8) -> Vec<u8> {
        if player_id == 0xFF {
            return self.render_rgba_team_keyed(palette);
        }
        let player_base = PLAYER_PALETTE_BASES[(player_id as usize) % PLAYER_PALETTE_BASES.len()];
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for &px in &self.pixels {
            if px == PIXEL_TRANSPARENT {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else if px == PIXEL_SHADOW {
                out.extend_from_slice(&[0, 0, 0, 112]);
            } else if (px & PIXEL_PLAYER_FLAG) != 0 {
                let shade = (px & 0x7FFF) as u8;
                let idx = player_base.saturating_add(shade.min(7)) as usize;
                let c = palette.colors[idx];
                out.extend_from_slice(&[c.r, c.g, c.b, 255]);
            } else {
                let c = palette.colors[(px & 0xFF) as usize];
                out.extend_from_slice(&[c.r, c.g, c.b, 255]);
            }
        }
        out
    }

    /// Render to RGBA8 while encoding `PIXEL_PLAYER_FLAG` pixels in shaded magenta key `(L, L/25, L, 255)`
    /// so the GPU instanced sprite shader can dynamically tint team colors per `owner_player` (`0..7`).
    pub fn render_rgba_team_keyed(&self, palette: &Palette256) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for &px in &self.pixels {
            if px == PIXEL_TRANSPARENT {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else if px == PIXEL_SHADOW {
                out.extend_from_slice(&[0, 0, 0, 112]);
            } else if (px & PIXEL_PLAYER_FLAG) != 0 {
                let shade = ((px & 0x7FFF) as u8).min(7);
                let lum = 74u8.saturating_add(shade.saturating_mul(25));
                out.extend_from_slice(&[lum, lum / 25, lum, 255]);
            } else {
                let c = palette.colors[(px & 0xFF) as usize];
                out.extend_from_slice(&[c.r, c.g, c.b, 255]);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitmapFont {
    pub dx: u8,
    pub dy: u8,
    /// 224 glyphs for character codes `32..=255`.
    pub glyphs: Vec<Option<IndexedSprite>>,
}

/// Parse `BobType = 2` (`BOBTYPE_BITMAP_RLE`) starting at `bytes[0..2] == 2`.
pub fn parse_bitmap_rle(bytes: &[u8]) -> Result<(IndexedSprite, usize), FormatError> {
    let (nx, ny, width, height, length) = parse_rle_header(bytes, 2)?;
    let block = &bytes[20..20 + length];
    let mut pixels = vec![PIXEL_TRANSPARENT; (width as usize) * (height as usize)];

    if width > 0 && height > 0 && block.len() >= (height as usize) * 2 {
        for y in 0..(height as usize) {
            let start = u16::from_le_bytes([block[y * 2], block[y * 2 + 1]]) as usize;
            let mut p = start;
            let mut x = 0usize;
            while p < block.len() && block[p] != 0xFF {
                let count = block[p] as usize;
                p += 1;
                for _ in 0..count {
                    if p < block.len() && x < (width as usize) {
                        pixels[y * (width as usize) + x] = block[p] as u16;
                    }
                    p += 1;
                    x += 1;
                }
                if p >= block.len() || block[p] == 0xFF {
                    break;
                }
                let skip = block[p] as usize;
                p += 1;
                x += skip;
            }
        }
    }

    Ok((
        IndexedSprite {
            nx,
            ny,
            width,
            height,
            pixels,
        },
        20 + length,
    ))
}

/// Parse `BobType = 7` (`BOBTYPE_BITMAP_SHADOW`) starting at `bytes[0..2] == 7`.
pub fn parse_bitmap_shadow(bytes: &[u8]) -> Result<(IndexedSprite, usize), FormatError> {
    let (nx, ny, width, height, length) = parse_rle_header(bytes, 7)?;
    let block = &bytes[20..20 + length];
    let mut pixels = vec![PIXEL_TRANSPARENT; (width as usize) * (height as usize)];

    if width > 0 && height > 0 && block.len() >= (height as usize) * 2 {
        for y in 0..(height as usize) {
            let start = u16::from_le_bytes([block[y * 2], block[y * 2 + 1]]) as usize;
            let mut p = start;
            let mut x = 0usize;
            while p < block.len() && block[p] != 0xFF {
                let shadow_run = block[p] as usize;
                p += 1;
                for _ in 0..shadow_run {
                    if x < (width as usize) {
                        pixels[y * (width as usize) + x] = PIXEL_SHADOW;
                    }
                    x += 1;
                }
                if p >= block.len() || block[p] == 0xFF {
                    break;
                }
                let skip = block[p] as usize;
                p += 1;
                x += skip;
            }
        }
    }

    Ok((
        IndexedSprite {
            nx,
            ny,
            width,
            height,
            pixels,
        },
        20 + length,
    ))
}

/// Parse `BobType = 4` (`BOBTYPE_BITMAP_PLAYER`) starting at `bytes[0..2] == 4`.
pub fn parse_bitmap_player(bytes: &[u8]) -> Result<(IndexedSprite, usize), FormatError> {
    let (nx, ny, width, height, length) = parse_rle_header(bytes, 4)?;
    let block = &bytes[20..20 + length];
    let mut pixels = vec![PIXEL_TRANSPARENT; (width as usize) * (height as usize)];

    if width > 0 && height > 0 && block.len() >= (height as usize) * 2 {
        for y in 0..(height as usize) {
            let start = u16::from_le_bytes([block[y * 2], block[y * 2 + 1]]) as usize;
            let end = if y + 1 < (height as usize) {
                (u16::from_le_bytes([block[(y + 1) * 2], block[(y + 1) * 2 + 1]]) as usize)
                    .min(block.len())
            } else {
                block.len()
            };
            if start < end {
                decode_player_rle_scanline(
                    &block[start..end],
                    &mut pixels[y * (width as usize)..(y + 1) * (width as usize)],
                );
            }
        }
    }

    Ok((
        IndexedSprite {
            nx,
            ny,
            width,
            height,
            pixels,
        },
        20 + length,
    ))
}

/// Decode one player-colored RLE scanline (`<0x40` transparent, `0x40..0x7F` literal,
/// `0x80..0xBF` player color shade run, `0xC0..0xFF` repeated literal run).
pub fn decode_player_rle_scanline(src: &[u8], dst_row: &mut [u16]) {
    let width = dst_row.len();
    let mut p = 0usize;
    let mut x = 0usize;
    while p < src.len() && x < width {
        let op = src[p];
        p += 1;
        if op < 0x40 {
            x += op as usize;
        } else if op < 0x80 {
            let count = (op - 0x40) as usize;
            for _ in 0..count {
                if p < src.len() && x < width {
                    dst_row[x] = src[p] as u16;
                }
                p += 1;
                x += 1;
            }
        } else if op < 0xC0 {
            let count = (op - 0x80) as usize;
            let shade = if p < src.len() {
                let s = src[p];
                p += 1;
                s
            } else {
                0
            };
            for _ in 0..count {
                if x < width {
                    dst_row[x] = PIXEL_PLAYER_FLAG | ((shade as u16) & 0x7F);
                }
                x += 1;
            }
        } else {
            let count = (op - 0xC0) as usize;
            let val = if p < src.len() {
                let v = src[p];
                p += 1;
                v
            } else {
                0
            };
            for _ in 0..count {
                if x < width {
                    dst_row[x] = val as u16;
                }
                x += 1;
            }
        }
    }
}

/// Parse `BobType = 14` (`BOBTYPE_BITMAP_RAW`) starting at `bytes[0..2] == 14`.
pub fn parse_bitmap_raw(bytes: &[u8]) -> Result<(IndexedSprite, usize), FormatError> {
    if bytes.len() < 24 {
        return Err(FormatError::UnexpectedEof {
            offset: 0,
            needed: 24,
            available: bytes.len(),
        });
    }
    let bt = u16::from_le_bytes([bytes[0], bytes[1]]);
    if bt != 14 {
        return Err(FormatError::Malformed(format!(
            "expected bobtype 14, got {bt}"
        )));
    }
    let length = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let total = 8 + length + 16;
    if bytes.len() < total {
        return Err(FormatError::UnexpectedEof {
            offset: 8,
            needed: length + 16,
            available: bytes.len() - 8,
        });
    }
    let trailer = &bytes[8 + length..total];
    let nx = i16::from_le_bytes([trailer[0], trailer[1]]);
    let ny = i16::from_le_bytes([trailer[2], trailer[3]]);
    let width = u16::from_le_bytes([trailer[4], trailer[5]]);
    let height = u16::from_le_bytes([trailer[6], trailer[7]]);

    let pixel_count = (width as usize) * (height as usize);
    let mut pixels = vec![PIXEL_TRANSPARENT; pixel_count];
    for (i, &b) in bytes[8..8 + length.min(pixel_count)].iter().enumerate() {
        pixels[i] = if b == 254 {
            PIXEL_TRANSPARENT
        } else {
            b as u16
        };
    }

    Ok((
        IndexedSprite {
            nx,
            ny,
            width,
            height,
            pixels,
        },
        total,
    ))
}

/// Parse `BobType = 3` (`BOBTYPE_FONT`) in `.LST` (`in_lst = true` uses `used: u16` prefix per glyph)
/// or `.DAT` (`in_lst = false` uses glyph `bobtype: u16` directly, where `0` = unused).
pub fn parse_bitmap_font(bytes: &[u8], in_lst: bool) -> Result<(BitmapFont, usize), FormatError> {
    if bytes.len() < 4 {
        return Err(FormatError::UnexpectedEof {
            offset: 0,
            needed: 4,
            available: bytes.len(),
        });
    }
    let bt = u16::from_le_bytes([bytes[0], bytes[1]]);
    if bt != 3 {
        return Err(FormatError::Malformed(format!(
            "expected bobtype 3 font, got {bt}"
        )));
    }
    let dx = bytes[2];
    let dy = bytes[3];
    let mut pos = 4usize;
    let mut glyphs = Vec::with_capacity(224);

    for _code in 32..=255u16 {
        if pos + 2 > bytes.len() {
            return Err(FormatError::UnexpectedEof {
                offset: pos,
                needed: 2,
                available: bytes.len() - pos,
            });
        }
        let head = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        if in_lst {
            pos += 2;
            if head == 0 {
                glyphs.push(None);
                continue;
            }
        } else if head == 0 {
            pos += 2;
            glyphs.push(None);
            continue;
        }

        let gbt = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        let (spr, consumed) = match gbt {
            2 => parse_bitmap_rle(&bytes[pos..])?,
            4 => parse_bitmap_player(&bytes[pos..])?,
            7 => parse_bitmap_shadow(&bytes[pos..])?,
            14 => parse_bitmap_raw(&bytes[pos..])?,
            other => {
                return Err(FormatError::Malformed(format!(
                    "unexpected font glyph bobtype {other} at offset {pos}"
                )));
            }
        };
        pos += consumed;
        glyphs.push(Some(spr));
    }

    Ok((BitmapFont { dx, dy, glyphs }, pos))
}

fn parse_rle_header(
    bytes: &[u8],
    expected_bt: u16,
) -> Result<(i16, i16, u16, u16, usize), FormatError> {
    if bytes.len() < 20 {
        return Err(FormatError::UnexpectedEof {
            offset: 0,
            needed: 20,
            available: bytes.len(),
        });
    }
    let bt = u16::from_le_bytes([bytes[0], bytes[1]]);
    if bt != expected_bt {
        return Err(FormatError::Malformed(format!(
            "expected bobtype {expected_bt}, got {bt}"
        )));
    }
    let nx = i16::from_le_bytes([bytes[2], bytes[3]]);
    let ny = i16::from_le_bytes([bytes[4], bytes[5]]);
    let width = u16::from_le_bytes([bytes[10], bytes[11]]);
    let height = u16::from_le_bytes([bytes[12], bytes[13]]);
    let length = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    if bytes.len() < 20 + length {
        return Err(FormatError::UnexpectedEof {
            offset: 20,
            needed: length,
            available: bytes.len() - 20,
        });
    }
    Ok((nx, ny, width, height, length))
}
