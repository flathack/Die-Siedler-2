//! Vollstaendige Dekoder fuer Siedler-2-Bitmaps (RLE, Spielerfarbe, Schatten, Roh),
//! Schriftarten (`FNT`/Typ 3), Paletten sowie `.LST`- und `.IDX/.DAT`-Archive (Issue #29).

use crate::audio::{DecodedAudioTrack, decode_audio_payload};
use crate::palette::{
    DecodedRgbaImage, MAX_IMAGE_DIM, MAX_IMAGE_PIXELS, PlayerColorPreset,
    default_s2_fallback_palette, lookup_palette_rgb,
};
use crate::{FormatError, MAX_ARCHIVE_ENTRIES, MAX_BLOCK_BYTES, parse_idx};
use serde::{Deserialize, Serialize};

/// Maximal erlaubte Anzahl Glyphen in einer Siedler-2-Schriftart (`FNT`/Typ 3).
pub const MAX_FONT_GLYPHS: usize = 512;

fn read_u16_le(data: &[u8], off: usize) -> Result<u16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_i16_le(data: &[u8], off: usize) -> Result<i16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(i16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Result<u32, FormatError> {
    let slice = data.get(off..off + 4).ok_or(FormatError::Truncated {
        expected: off + 4,
        actual: data.len(),
    })?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn validate_bitmap_dims(width: u16, height: u16) -> Result<(), FormatError> {
    if width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM {
        return Err(FormatError::LimitExceeded(format!(
            "Bitmap-Abmessungen {width}x{height} ueberschreiten Limit {MAX_IMAGE_DIM}x{MAX_IMAGE_DIM}"
        )));
    }
    let pixels = (width as usize).saturating_mul(height as usize);
    if pixels > MAX_IMAGE_PIXELS {
        return Err(FormatError::LimitExceeded(format!(
            "Bitmap-Pixelzahl {pixels} ueberschreitet Limit {MAX_IMAGE_PIXELS}"
        )));
    }
    Ok(())
}

/// Parst den 18-Byte-Standardkopf fuer Siedler-2-Bitmaps (BobType 2, 4, 7).
fn read_s2_bitmap_header(
    data: &[u8],
    offset: usize,
) -> Result<(i16, i16, u16, u16, usize, usize), FormatError> {
    if offset.saturating_add(18) > data.len() {
        return Err(FormatError::Truncated {
            expected: offset.saturating_add(18),
            actual: data.len(),
        });
    }
    let nx = read_i16_le(data, offset)?;
    let ny = read_i16_le(data, offset + 2)?;
    let width = read_u16_le(data, offset + 8)?;
    let height = read_u16_le(data, offset + 10)?;
    let length = read_u32_le(data, offset + 14)? as usize;
    validate_bitmap_dims(width, height)?;
    if length > MAX_BLOCK_BYTES {
        return Err(FormatError::LimitExceeded(format!(
            "Bitmap-Nutzdaten ({length} Bytes) ueberschreiten Limit {MAX_BLOCK_BYTES}"
        )));
    }
    let payload_start = offset + 18;
    let payload_end = payload_start.saturating_add(length);
    if payload_end > data.len() {
        return Err(FormatError::Truncated {
            expected: payload_end,
            actual: data.len(),
        });
    }
    Ok((nx, ny, width, height, payload_start, payload_end))
}

/// Dekodiert komprimierte Zeilen im Siedler-2-Spielerfarben-Format (BobType 4 und `.BOB`-Frames).
///
/// Steuerbytes pro Zeile (ab `starts[y]`):
/// - `0x00..=0x3F`: `shift` transparente Pixel ueberspringen
/// - `0x40..=0x7F`: `shift - 0x40` literale Palettenpixel lesen
/// - `0x80..=0xBF`: `shift - 0x80` Spielerfarben-Pixel lesen (auf `player_color` gemappt)
/// - `0xC0..=0xFE`: `shift - 0xC0` Wiederholungen des naechsten Palettenbytes
/// - `0xFF`: Zeilenende
pub(crate) fn decode_player_bitmap_rows(
    payload: &[u8],
    width: u16,
    height: u16,
    nx: i16,
    ny: i16,
    palette: &[[u8; 3]],
    player_color: PlayerColorPreset,
) -> Result<DecodedRgbaImage, FormatError> {
    validate_bitmap_dims(width, height)?;
    if width == 0 || height == 0 {
        return Ok(DecodedRgbaImage::empty(nx, ny));
    }
    let h = height as usize;
    let w = width as usize;
    let table_bytes = h.saturating_mul(2);
    if payload.len() < table_bytes {
        return Err(FormatError::Truncated {
            expected: table_bytes,
            actual: payload.len(),
        });
    }

    let mut img = DecodedRgbaImage::new_transparent(width, height, nx, ny);
    for y in 0..h {
        let start = read_u16_le(payload, y * 2)? as usize;
        if start >= payload.len() {
            continue;
        }
        let mut pos = start;
        let mut x = 0usize;
        let mut guard = 0usize;
        let max_ops = w.saturating_mul(4).max(64);

        while x < w && pos < payload.len() && guard < max_ops {
            guard += 1;
            let shift = payload[pos];
            pos += 1;
            if shift == 0xFF {
                break;
            }
            if shift < 0x40 {
                x = x.saturating_add(shift as usize);
            } else if shift < 0x80 {
                let count = (shift - 0x40) as usize;
                for _ in 0..count {
                    let Some(&c) = payload.get(pos) else {
                        break;
                    };
                    pos += 1;
                    if x < w {
                        let [r, g, b] = lookup_palette_rgb(palette, c);
                        img.set_pixel(x, y, [r, g, b, 255]);
                    }
                    x += 1;
                }
            } else if shift < 0xC0 {
                let count = (shift - 0x80) as usize;
                img.has_player_color = true;
                for _ in 0..count {
                    let Some(&pc) = payload.get(pos) else {
                        break;
                    };
                    pos += 1;
                    if x < w {
                        let [r, g, b] = player_color.map_color(pc);
                        img.set_pixel(x, y, [r, g, b, 255]);
                    }
                    x += 1;
                }
            } else {
                let count = (shift - 0xC0) as usize;
                let Some(&c) = payload.get(pos) else {
                    break;
                };
                pos += 1;
                let [r, g, b] = lookup_palette_rgb(palette, c);
                for _ in 0..count {
                    if x < w {
                        img.set_pixel(x, y, [r, g, b, 255]);
                    }
                    x += 1;
                }
            }
        }
    }

    Ok(img)
}

/// Dekodiert eine RLE-komprimierte Siedler-2-Bitmap (BobType 2) inklusive Ankerpunkt `(nx, ny)`.
///
/// Zeilenformat ab `starts[y]`:
/// - `0xFF`: Zeilenende
/// - `byte & 0x80 != 0`: `byte & 0x7F` literale Palettenpixel folgen im Datenstrom
/// - `byte < 0x80`: `byte` transparente Pixel ueberspringen
pub fn decode_bitmap_rle(
    data: &[u8],
    offset: usize,
    palette: Option<&[[u8; 3]]>,
) -> Result<(DecodedRgbaImage, usize), FormatError> {
    let (nx, ny, width, height, payload_start, payload_end) = read_s2_bitmap_header(data, offset)?;
    let fallback;
    let pal = match palette {
        Some(p) if !p.is_empty() => p,
        _ => {
            fallback = default_s2_fallback_palette();
            &fallback
        }
    };
    if width == 0 || height == 0 {
        return Ok((DecodedRgbaImage::empty(nx, ny), payload_end));
    }

    let payload = &data[payload_start..payload_end];
    let h = height as usize;
    let w = width as usize;
    let table_bytes = h.saturating_mul(2);
    if payload.len() < table_bytes {
        return Err(FormatError::Truncated {
            expected: table_bytes,
            actual: payload.len(),
        });
    }

    let mut img = DecodedRgbaImage::new_transparent(width, height, nx, ny);
    for y in 0..h {
        let start = read_u16_le(payload, y * 2)? as usize;
        if start >= payload.len() {
            continue;
        }
        let mut pos = start;
        let mut x = 0usize;
        let mut guard = 0usize;
        let max_ops = w.saturating_mul(4).max(64);

        while x < w && pos < payload.len() && guard < max_ops {
            guard += 1;
            let token = payload[pos];
            pos += 1;
            if token == 0xFF {
                break;
            }
            if (token & 0x80) != 0 {
                let count = (token & 0x7F) as usize;
                for _ in 0..count {
                    let Some(&c) = payload.get(pos) else {
                        break;
                    };
                    pos += 1;
                    if x < w {
                        let [r, g, b] = lookup_palette_rgb(pal, c);
                        img.set_pixel(x, y, [r, g, b, 255]);
                    }
                    x += 1;
                }
            } else {
                x = x.saturating_add(token as usize);
            }
        }
    }

    Ok((img, payload_end))
}

/// Dekodiert eine Siedler-2-Spielerfarben-Bitmap (BobType 4) inklusive Ankerpunkt `(nx, ny)`.
pub fn decode_bitmap_player(
    data: &[u8],
    offset: usize,
    palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<(DecodedRgbaImage, usize), FormatError> {
    let (nx, ny, width, height, payload_start, payload_end) = read_s2_bitmap_header(data, offset)?;
    let fallback;
    let pal = match palette {
        Some(p) if !p.is_empty() => p,
        _ => {
            fallback = default_s2_fallback_palette();
            &fallback
        }
    };
    let payload = &data[payload_start..payload_end];
    let img = decode_player_bitmap_rows(payload, width, height, nx, ny, pal, player_color)?;
    Ok((img, payload_end))
}

/// Dekodiert eine Siedler-2-Schatten-Bitmap (BobType 7) inklusive Ankerpunkt `(nx, ny)`.
///
/// Schattenpixel werden als halbtransparentes Schwarz (`RGBA(0, 0, 0, 128)`) ausgegeben.
pub fn decode_bitmap_shadow(
    data: &[u8],
    offset: usize,
) -> Result<(DecodedRgbaImage, usize), FormatError> {
    let (nx, ny, width, height, payload_start, payload_end) = read_s2_bitmap_header(data, offset)?;
    if width == 0 || height == 0 {
        return Ok((DecodedRgbaImage::empty(nx, ny), payload_end));
    }

    let payload = &data[payload_start..payload_end];
    let h = height as usize;
    let w = width as usize;
    let table_bytes = h.saturating_mul(2);
    if payload.len() < table_bytes {
        return Err(FormatError::Truncated {
            expected: table_bytes,
            actual: payload.len(),
        });
    }

    let mut img = DecodedRgbaImage::new_transparent(width, height, nx, ny);
    for y in 0..h {
        let start = read_u16_le(payload, y * 2)? as usize;
        if start >= payload.len() {
            continue;
        }
        let mut pos = start;
        let mut x = 0usize;
        let mut guard = 0usize;
        let max_ops = w.saturating_mul(4).max(64);

        while x < w && pos < payload.len() && guard < max_ops {
            guard += 1;
            let token = payload[pos];
            pos += 1;
            if token == 0xFF {
                break;
            }
            if (token & 0x80) != 0 {
                let count = (token & 0x7F) as usize;
                for _ in 0..count {
                    if x < w {
                        img.set_pixel(x, y, [0, 0, 0, 128]);
                    }
                    x += 1;
                }
            } else {
                x = x.saturating_add(token as usize);
            }
        }
    }

    Ok((img, payload_end))
}

/// Dekodiert eine unkomprimierte Roh-Bitmap (BobType 14).
pub fn decode_bitmap_raw(
    data: &[u8],
    offset: usize,
    palette: Option<&[[u8; 3]]>,
) -> Result<(DecodedRgbaImage, usize), FormatError> {
    if offset.saturating_add(6) > data.len() {
        return Err(FormatError::Truncated {
            expected: offset.saturating_add(6),
            actual: data.len(),
        });
    }
    let _format = read_u16_le(data, offset)?;
    let length = read_u32_le(data, offset + 2)? as usize;
    if length > MAX_BLOCK_BYTES || length > MAX_IMAGE_PIXELS {
        return Err(FormatError::LimitExceeded(format!(
            "Raw-Bitmap-Laenge {length} ueberschreitet Limit"
        )));
    }
    let payload_start = offset + 6;
    let payload_end = payload_start.saturating_add(length);
    if payload_end > data.len() {
        return Err(FormatError::Truncated {
            expected: payload_end,
            actual: data.len(),
        });
    }

    let (width, height) = infer_raw_bitmap_dims(length);
    let fallback;
    let pal = match palette {
        Some(p) if !p.is_empty() => p,
        _ => {
            fallback = default_s2_fallback_palette();
            &fallback
        }
    };
    let mut img = DecodedRgbaImage::new_transparent(width, height, 0, 0);
    for (i, &c) in data[payload_start..payload_end].iter().enumerate() {
        let x = i % (width.max(1) as usize);
        let y = i / (width.max(1) as usize);
        if c == 0xFF {
            img.set_pixel(x, y, [0, 0, 0, 0]);
        } else {
            let [r, g, b] = lookup_palette_rgb(pal, c);
            img.set_pixel(x, y, [r, g, b, 255]);
        }
    }
    Ok((img, payload_end))
}

fn infer_raw_bitmap_dims(len: usize) -> (u16, u16) {
    match len {
        0 => (0, 0),
        307_200 => (640, 480),
        64_000 => (320, 200),
        65_536 => (256, 256),
        16_384 => (128, 128),
        4_096 => (64, 64),
        1_024 => (32, 32),
        256 => (16, 16),
        _ => {
            let side = (len as f64).sqrt() as usize;
            if side > 0 && side * side == len && side <= MAX_IMAGE_DIM as usize {
                (side as u16, side as u16)
            } else {
                let w = len.min(256) as u16;
                let h = len.div_ceil(w as usize).min(MAX_IMAGE_DIM as usize) as u16;
                (w, h)
            }
        }
    }
}

/// Eine einzelne dekodierte Schriftzeichen-Glyphe innerhalb einer `FNT`/Typ-3-Schriftart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedFontGlyph {
    pub char_code: u8,
    pub display_char: String,
    pub bob_type: u16,
    pub image: DecodedRgbaImage,
}

/// Vollstaendig dekodierte Siedler-2-Schriftart (`FNT` / BobType 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedFont {
    pub dx: u8,
    pub dy: u8,
    pub total_slots: usize,
    pub glyphs: Vec<DecodedFontGlyph>,
}

impl DecodedFont {
    /// Rendert alle vorhandenen Glyphen als 16-Spalten-Zeichentabelle in RGBA8 fuer die Vorschau.
    pub fn render_sheet_rgba(&self) -> DecodedRgbaImage {
        let cols = 16usize;
        let max_w = self
            .glyphs
            .iter()
            .map(|g| g.image.width as usize)
            .max()
            .unwrap_or(self.dx as usize)
            .clamp(8, 32);
        let max_h = self
            .glyphs
            .iter()
            .map(|g| g.image.height as usize)
            .max()
            .unwrap_or(self.dy as usize)
            .clamp(8, 32);
        let cell_w = max_w + 4;
        let cell_h = max_h + 4;
        let count = self.glyphs.len().max(1);
        let rows = count.div_ceil(cols).min(32);
        let sheet_w = (cols * cell_w).min(MAX_IMAGE_DIM as usize) as u16;
        let sheet_h = (rows * cell_h).min(MAX_IMAGE_DIM as usize) as u16;
        let mut sheet = DecodedRgbaImage::new_transparent(sheet_w, sheet_h, 0, 0);

        // Dezenter Hintergrund fuer Lesbarkeit
        for y in 0..sheet_h as usize {
            for x in 0..sheet_w as usize {
                let grid = x % cell_w == 0 || y % cell_h == 0;
                sheet.set_pixel(
                    x,
                    y,
                    if grid {
                        [45, 36, 26, 255]
                    } else {
                        [24, 19, 14, 255]
                    },
                );
            }
        }

        for (idx, glyph) in self.glyphs.iter().take(cols * rows).enumerate() {
            let gx = (idx % cols) * cell_w + 2;
            let gy = (idx / cols) * cell_h + 2;
            for py in 0..glyph.image.height as usize {
                for px in 0..glyph.image.width as usize {
                    if let Some(px_rgba) = glyph.image.get_pixel(px, py)
                        && px_rgba[3] > 0
                    {
                        sheet.set_pixel(gx + px, gy + py, px_rgba);
                    }
                }
            }
        }
        sheet
    }
}

/// Dekodiert eine Siedler-2-Schriftart (BobType 3 / `.FNT`): `dx (u8)`, `dy (u8)`, gefolgt von
/// bis zu 224 Zeichen-Slots (CP437 `0x20..=0xFF`), jeweils mit `used (u16)` + optionalem Bitmap.
pub fn decode_font(
    data: &[u8],
    offset: usize,
    palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<(DecodedFont, usize), FormatError> {
    if offset.saturating_add(2) > data.len() {
        return Err(FormatError::Truncated {
            expected: offset.saturating_add(2),
            actual: data.len(),
        });
    }
    let dx = data[offset];
    let dy = data[offset + 1];
    let mut pos = offset + 2;
    let mut glyphs = Vec::new();
    let mut total_slots = 0usize;

    // Siedler-2-Schriftarten umfassen standardmaessig 224 Zeichen (CP437 32..=255).
    for slot in 0..224usize {
        if pos + 2 > data.len() {
            break;
        }
        let used = read_u16_le(data, pos)?;
        if used != 0 && used != 1 {
            break;
        }
        pos += 2;
        total_slots += 1;
        if used == 0 {
            continue;
        }
        if pos + 2 > data.len() {
            return Err(FormatError::Truncated {
                expected: pos + 2,
                actual: data.len(),
            });
        }
        let bob_type = read_u16_le(data, pos)?;
        pos += 2;
        let (img, next_pos) = match bob_type {
            2 => decode_bitmap_rle(data, pos, palette)?,
            4 => decode_bitmap_player(data, pos, palette, player_color)?,
            7 => decode_bitmap_shadow(data, pos)?,
            other => {
                return Err(FormatError::MalformedStructure(format!(
                    "Unerwarteter Glyphen-BobType {other} in Schriftart bei Slot {slot}"
                )));
            }
        };
        pos = next_pos;

        let char_code = (32 + slot) as u8;
        let display_char = crate::decode_cp437(&[char_code]);
        glyphs.push(DecodedFontGlyph {
            char_code,
            display_char,
            bob_type,
            image: img,
        });
    }

    Ok((
        DecodedFont {
            dx,
            dy,
            total_slots,
            glyphs,
        },
        pos,
    ))
}

/// Dekodiert eine Palette (BobType 5): `color_count: u16` + `color_count * 3` RGB-Bytes.
pub fn decode_palette_item(
    data: &[u8],
    offset: usize,
) -> Result<(Vec<[u8; 3]>, usize), FormatError> {
    if offset.saturating_add(2) > data.len() {
        return Err(FormatError::Truncated {
            expected: offset.saturating_add(2),
            actual: data.len(),
        });
    }
    let count = read_u16_le(data, offset)? as usize;
    if count > 1024 {
        return Err(FormatError::LimitExceeded(format!(
            "Palettenfarben-Anzahl {count} ueberschreitet Limit 1024"
        )));
    }
    let payload_start = offset + 2;
    let payload_len = count.saturating_mul(3);
    let payload_end = payload_start.saturating_add(payload_len);
    if payload_end > data.len() {
        return Err(FormatError::Truncated {
            expected: payload_end,
            actual: data.len(),
        });
    }
    let mut colors = Vec::with_capacity(count);
    for &rgb in data[payload_start..payload_end].as_chunks::<3>().0 {
        colors.push(rgb);
    }
    Ok((colors, payload_end))
}

/// Vollstaendig dekodierter Eintrag aus einem `.LST`- oder `.IDX/.DAT`-Archiv.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DecodedArchivePayload {
    RleBitmap { image: DecodedRgbaImage },
    PlayerBitmap { image: DecodedRgbaImage },
    ShadowBitmap { image: DecodedRgbaImage },
    RawBitmap { image: DecodedRgbaImage },
    Palette { colors: Vec<[u8; 3]> },
    Font { font: DecodedFont },
    Audio { track: DecodedAudioTrack },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedArchiveEntry {
    pub index: usize,
    pub name: Option<String>,
    pub bob_type: u16,
    pub offset: usize,
    pub payload: DecodedArchivePayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedArchive {
    pub format: String,
    pub declared_count: usize,
    pub empty_slots: usize,
    pub entries: Vec<DecodedArchiveEntry>,
    pub warnings: Vec<String>,
}

/// Dekodiert einen einzelnen Siedler-2-Archiv-Eintrag ab `offset` anhand seines `bob_type`.
pub fn decode_bob_type_item(
    data: &[u8],
    offset: usize,
    bob_type: u16,
    index: usize,
    palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<(DecodedArchivePayload, usize), FormatError> {
    match bob_type {
        1 => {
            if offset.saturating_add(4) > data.len() {
                return Err(FormatError::Truncated {
                    expected: offset.saturating_add(4),
                    actual: data.len(),
                });
            }
            let len = read_u32_le(data, offset)? as usize;
            if len > MAX_BLOCK_BYTES {
                return Err(FormatError::LimitExceeded(format!(
                    "Audio-Eintrag {index} ueberschreitet Blocklimit ({len} Bytes)"
                )));
            }
            let start = offset + 4;
            let end = start.saturating_add(len);
            if end > data.len() {
                return Err(FormatError::Truncated {
                    expected: end,
                    actual: data.len(),
                });
            }
            let track = decode_audio_payload(index, &data[start..end])?;
            Ok((DecodedArchivePayload::Audio { track }, end))
        }
        2 => {
            let (image, end) = decode_bitmap_rle(data, offset, palette)?;
            Ok((DecodedArchivePayload::RleBitmap { image }, end))
        }
        3 => {
            let (font, end) = decode_font(data, offset, palette, player_color)?;
            Ok((DecodedArchivePayload::Font { font }, end))
        }
        4 => {
            let (image, end) = decode_bitmap_player(data, offset, palette, player_color)?;
            Ok((DecodedArchivePayload::PlayerBitmap { image }, end))
        }
        5 => {
            let (colors, end) = decode_palette_item(data, offset)?;
            Ok((DecodedArchivePayload::Palette { colors }, end))
        }
        7 => {
            let (image, end) = decode_bitmap_shadow(data, offset)?;
            Ok((DecodedArchivePayload::ShadowBitmap { image }, end))
        }
        14 => {
            let (image, end) = decode_bitmap_raw(data, offset, palette)?;
            Ok((DecodedArchivePayload::RawBitmap { image }, end))
        }
        other => Err(FormatError::MalformedStructure(format!(
            "Unbekannter BobType {other} bei Offset {offset}"
        ))),
    }
}

/// Dekodiert eine vollstaendige `.LST`-Datei (`0x4E20`) inklusive RLE-, Spielerfarben-,
/// Schatten-, Roh-Bitmaps, Paletten, Schriftarten (`FNT`/Typ 3) und Audio-Eintraegen.
pub fn decode_lst(
    data: &[u8],
    external_palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<DecodedArchive, FormatError> {
    if data.len() < 6 {
        return Err(FormatError::Truncated {
            expected: 6,
            actual: data.len(),
        });
    }
    let magic = read_u16_le(data, 0)?;
    if magic != 0x4E20 {
        return Err(FormatError::InvalidSignature(format!(
            "Erwartet LST-Signatur 0x4E20, gefunden 0x{magic:04x}"
        )));
    }
    let declared_count = read_u32_le(data, 2)? as usize;
    if declared_count > MAX_ARCHIVE_ENTRIES {
        return Err(FormatError::LimitExceeded(format!(
            "Zu viele LST-Eintraege: {declared_count}"
        )));
    }

    let mut pos = 6usize;
    let mut entries = Vec::new();
    let mut empty_slots = 0usize;
    let mut warnings = Vec::new();
    let mut active_palette: Option<Vec<[u8; 3]>> = external_palette.map(|p| p.to_vec());

    for idx in 0..declared_count {
        if pos + 2 > data.len() {
            warnings.push(format!(
                "Datei endet vorzeitig bei Eintrag {idx} (Offset {pos})"
            ));
            break;
        }
        let used = read_u16_le(data, pos)?;
        pos += 2;
        if used == 0 {
            empty_slots += 1;
            continue;
        }
        if used != 1 {
            warnings.push(format!(
                "Unerwartetes used-Flag {used} bei Eintrag {idx} (Offset {})",
                pos - 2
            ));
            break;
        }
        if pos + 2 > data.len() {
            warnings.push(format!("Unvollstaendiger Typ bei Eintrag {idx}"));
            break;
        }
        let bob_type = read_u16_le(data, pos)?;
        pos += 2;
        let entry_offset = pos;

        match decode_bob_type_item(
            data,
            pos,
            bob_type,
            idx,
            active_palette.as_deref(),
            player_color,
        ) {
            Ok((payload, next_pos)) => {
                if let DecodedArchivePayload::Palette { ref colors } = payload
                    && active_palette.is_none()
                    && !colors.is_empty()
                {
                    active_palette = Some(colors.clone());
                }
                entries.push(DecodedArchiveEntry {
                    index: idx,
                    name: None,
                    bob_type,
                    offset: entry_offset,
                    payload,
                });
                pos = next_pos;
            }
            Err(err) => {
                warnings.push(format!("Eintrag {idx} (BobType {bob_type}): {err}"));
                break;
            }
        }
    }

    Ok(DecodedArchive {
        format: "LST".into(),
        declared_count,
        empty_slots,
        entries,
        warnings,
    })
}

/// Dekodiert ein gepaartes `.IDX` + `.DAT`-Archiv vollstaendig.
pub fn decode_idx_dat(
    idx_data: &[u8],
    dat_data: &[u8],
    external_palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<DecodedArchive, FormatError> {
    let summary = parse_idx(idx_data, Some(dat_data.len()))?;
    let mut active_palette: Option<Vec<[u8; 3]>> = external_palette.map(|p| p.to_vec());

    // Vorab eingebettete Palette im DAT-Archiv suchen, falls keine externe Palette uebergeben wurde.
    if active_palette.is_none() {
        for idx_entry in &summary.entries {
            if idx_entry.bob_type == 5 {
                let off = idx_entry.offset as usize;
                let payload_off = dat_item_payload_offset(dat_data, off, 5);
                if let Ok((colors, _)) = decode_palette_item(dat_data, payload_off)
                    && !colors.is_empty()
                {
                    active_palette = Some(colors);
                    break;
                }
            }
        }
    }

    let mut entries = Vec::with_capacity(summary.entry_count);
    let mut warnings = Vec::new();

    for idx_entry in &summary.entries {
        let off = idx_entry.offset as usize;
        if off >= dat_data.len() {
            warnings.push(format!(
                "IDX-Eintrag {} ('{}') verweist ausserhalb von .DAT (Offset {off} >= {})",
                idx_entry.index,
                idx_entry.name,
                dat_data.len()
            ));
            continue;
        }
        let payload_off = dat_item_payload_offset(dat_data, off, idx_entry.bob_type);
        match decode_bob_type_item(
            dat_data,
            payload_off,
            idx_entry.bob_type,
            idx_entry.index,
            active_palette.as_deref(),
            player_color,
        ) {
            Ok((payload, _)) => {
                entries.push(DecodedArchiveEntry {
                    index: idx_entry.index,
                    name: Some(idx_entry.name.clone()),
                    bob_type: idx_entry.bob_type,
                    offset: off,
                    payload,
                });
            }
            Err(err) => {
                warnings.push(format!(
                    "IDX-Eintrag {} ('{}', BobType {}): {err}",
                    idx_entry.index, idx_entry.name, idx_entry.bob_type
                ));
            }
        }
    }

    Ok(DecodedArchive {
        format: "IDX/DAT".into(),
        declared_count: summary.entry_count,
        empty_slots: 0,
        entries,
        warnings,
    })
}

/// In Siedler-2-`.DAT`-Dateien beginnt jeder Eintrag in der Regel mit dem wiederholten `bob_type: u16`.
/// Falls vorhanden, wird dieses 2-Byte-Praefix uebersprungen.
fn dat_item_payload_offset(dat_data: &[u8], off: usize, expected_bob_type: u16) -> usize {
    if off + 2 <= dat_data.len()
        && u16::from_le_bytes([dat_data[off], dat_data[off + 1]]) == expected_bob_type
    {
        off + 2
    } else {
        off
    }
}
