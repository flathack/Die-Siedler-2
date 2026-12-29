//! Vollstaendiger IFF-`LBM`/`BBM`-Decoder (`FORM` `PBM ` & `ILBM`, ByteRun1-RLE & Transparenz).

use crate::{FormatError, IffLbmInfo, MAX_BLOCK_BYTES};
use serde::{Deserialize, Serialize};

/// Optionen fuer das Dekodieren von IFF-`.LBM`/`.BBM`-Dateien.
#[derive(Debug, Clone, Copy, Default)]
pub struct IffDecodeOptions<'a> {
    /// Optionale externe Palette (z. B. aus `PAL5.BBM`), falls die Datei keinen `CMAP`-Chunk enthaelt.
    pub external_palette: Option<&'a [[u8; 3]]>,
    /// Erzwingt Transparenz fuer `transparent_color`, auch wenn `BMHD.masking == 0` ist.
    pub force_transparent_color: bool,
}

/// Erweiterte IFF-Metadaten + fertig dekodierte Pixel- und RGBA-Daten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedIffImage {
    pub info: IffLbmInfo,
    pub x_origin: i16,
    pub y_origin: i16,
    pub masking: u8,
    pub indexed_pixels: Vec<u8>,
    pub rgba: Vec<u8>,
}

fn read_u16_be(data: &[u8], off: usize) -> Result<u16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_i16_be(data: &[u8], off: usize) -> Result<i16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(i16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32_be(data: &[u8], off: usize) -> Result<u32, FormatError> {
    let slice = data.get(off..off + 4).ok_or(FormatError::Truncated {
        expected: off + 4,
        actual: data.len(),
    })?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Dekomprimiert genau `target_len` Bytes im EA-IFF-ByteRun1-Verfahren ab `*cursor`.
fn decompress_byterun1_row(
    src: &[u8],
    cursor: &mut usize,
    target_len: usize,
    out: &mut Vec<u8>,
) -> Result<(), FormatError> {
    out.clear();
    out.reserve(target_len);
    let mut safety_steps = 0usize;
    let max_steps = target_len.saturating_mul(4).max(64);

    while out.len() < target_len {
        safety_steps += 1;
        if safety_steps > max_steps {
            return Err(FormatError::MalformedStructure(
                "ByteRun1-Zeile ueberschreitet Iterationsgrenze".into(),
            ));
        }
        let Some(&ctrl_u8) = src.get(*cursor) else {
            return Err(FormatError::Truncated {
                expected: *cursor + 1,
                actual: src.len(),
            });
        };
        *cursor += 1;
        let ctrl = ctrl_u8 as i8;

        if ctrl >= 0 {
            let count = (ctrl as usize) + 1;
            let end = (*cursor)
                .checked_add(count)
                .ok_or_else(|| FormatError::LimitExceeded("ByteRun1-Literal-Ueberlauf".into()))?;
            if end > src.len() {
                return Err(FormatError::Truncated {
                    expected: end,
                    actual: src.len(),
                });
            }
            if count > target_len - out.len() {
                return Err(FormatError::MalformedStructure(
                    "ByteRun1-Zeilenüberlauf".into(),
                ));
            }
            let take = count;
            out.extend_from_slice(&src[*cursor..*cursor + take]);
            *cursor = end;
        } else if ctrl != -128 {
            let count = (1isize - ctrl as isize) as usize;
            let Some(&val) = src.get(*cursor) else {
                return Err(FormatError::Truncated {
                    expected: *cursor + 1,
                    actual: src.len(),
                });
            };
            *cursor += 1;
            if count > target_len - out.len() {
                return Err(FormatError::MalformedStructure(
                    "ByteRun1-Zeilenüberlauf".into(),
                ));
            }
            let take = count;
            out.resize(out.len() + take, val);
        }
        // ctrl == -128 (0x80) ist laut IFF-Spezifikation ein NOP.
    }
    Ok(())
}

/// Dekodiert eine IFF-`.LBM`- oder `.BBM`-Datei vollstaendig in 8-Bit-Palettenindizes und RGBA8.
///
/// Unterstuetzt `PBM ` (chunky 8-Bit, Siedler-2-Standard) und `ILBM` (1..8 Bitplanes + optionaler
/// Masken-Bitplane), jeweils unkomprimiert (`compression = 0`) oder ByteRun1 (`compression = 1`).
pub fn decode_iff_lbm(
    data: &[u8],
    options: IffDecodeOptions<'_>,
) -> Result<DecodedIffImage, FormatError> {
    if data.len() < 12 || &data[0..4] != b"FORM" {
        return Err(FormatError::InvalidSignature(
            "Erwartet IFF-'FORM'-Header".into(),
        ));
    }
    let form_type = String::from_utf8_lossy(&data[8..12]).trim().to_string();
    if !matches!(form_type.as_str(), "PBM" | "ILBM")
        || read_u32_be(data, 4)? as usize != data.len() - 8
    {
        return Err(FormatError::InvalidSignature(
            "IFF FORM-Typ oder Länge".into(),
        ));
    }
    let mut cycles = Vec::new();
    let mut pos = 12usize;
    let mut width = 0u16;
    let mut height = 0u16;
    let mut x_origin = 0i16;
    let mut y_origin = 0i16;
    let mut planes = 0u8;
    let mut masking = 0u8;
    let mut compression = 0u8;
    let mut transparent_color = 0u16;
    let mut palette_rgb = Vec::new();
    let mut body_slice: Option<&[u8]> = None;
    let mut chunks = Vec::new();

    let mut iterations = 0usize;
    while data.len().saturating_sub(pos) >= 8 && iterations < 1024 {
        iterations += 1;
        let tag = String::from_utf8_lossy(&data[pos..pos + 4]).to_string();
        let clen = read_u32_be(data, pos + 4)? as usize;
        pos += 8;
        if clen > MAX_BLOCK_BYTES || pos.saturating_add(clen) > data.len() {
            return Err(FormatError::Truncated {
                expected: pos.saturating_add(clen),
                actual: data.len(),
            });
        }
        chunks.push(tag.clone());
        let chunk = &data[pos..pos + clen];

        match tag.as_str() {
            "BMHD" if chunk.len() >= 14 => {
                width = read_u16_be(chunk, 0)?;
                height = read_u16_be(chunk, 2)?;
                x_origin = read_i16_be(chunk, 4)?;
                y_origin = read_i16_be(chunk, 6)?;
                planes = chunk[8];
                masking = chunk[9];
                compression = chunk[10];
                transparent_color = read_u16_be(chunk, 12)?;
            }
            "CRNG" => {
                if clen != 8 || chunk[6] > chunk[7] {
                    return Err(FormatError::MalformedStructure("CRNG".into()));
                }
                cycles.push(crate::ColorCycle {
                    rate: read_u16_be(chunk, 2)?,
                    flags: read_u16_be(chunk, 4)?,
                    low: chunk[6],
                    high: chunk[7],
                });
            }
            "CMAP" => {
                if clen > 768 || !clen.is_multiple_of(3) {
                    return Err(FormatError::MalformedStructure("CMAP".into()));
                }
                palette_rgb.clear();
                for &rgb in chunk.as_chunks::<3>().0 {
                    palette_rgb.push(rgb);
                }
            }
            "BODY" => {
                body_slice = Some(chunk);
            }
            _ => {}
        }

        pos = pos.saturating_add(clen).saturating_add(clen & 1);
    }

    if pos != data.len()
        || (body_slice.is_none() && palette_rgb.is_empty())
        || (body_slice.is_some() && (width == 0 || height == 0))
        || masking > 2
    {
        return Err(FormatError::MalformedStructure(
            "IFF-Chunks oder Abmessungen".into(),
        ));
    }
    const MAX_IMAGE_DIM: u16 = 2048;
    const MAX_IMAGE_PIXELS: usize = 2048 * 2048;
    if width > MAX_IMAGE_DIM || height > MAX_IMAGE_DIM {
        return Err(FormatError::LimitExceeded(format!(
            "IFF-Bilddimensionen {width}x{height} ueberschreiten Limit {MAX_IMAGE_DIM}x{MAX_IMAGE_DIM}"
        )));
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count > MAX_IMAGE_PIXELS {
        return Err(FormatError::LimitExceeded(format!(
            "IFF-Pixelzahl {pixel_count} ueberschreitet Limit {MAX_IMAGE_PIXELS}"
        )));
    }

    let info = IffLbmInfo {
        form_type: form_type.clone(),
        width,
        height,
        planes,
        compression,
        transparent_color,
        palette_colors: palette_rgb.len(),
        palette_rgb: palette_rgb.clone(),
        has_body: body_slice.is_some(),
        body_size: body_slice.map_or(0, |b| b.len()),
        chunks,
        cycles,
    };

    // Reine Paletten-BBM-Datei ohne BODY oder mit 0x0-Abmessungen ist gueltig.
    let Some(body) = body_slice else {
        return Ok(DecodedIffImage {
            info,
            x_origin,
            y_origin,
            masking,
            indexed_pixels: Vec::new(),
            rgba: Vec::new(),
        });
    };
    if compression > 1 {
        return Err(FormatError::MalformedStructure(format!(
            "Nicht unterstuetzte IFF-Kompression {compression} (erwartet 0 oder 1)"
        )));
    }

    let active_palette: &[[u8; 3]] = if !palette_rgb.is_empty() {
        &palette_rgb
    } else if let Some(ext) = options.external_palette {
        ext
    } else {
        &[]
    };

    let w = width as usize;
    let h = height as usize;
    let mut indexed_pixels = vec![0u8; pixel_count];
    let mut mask_bits: Option<Vec<bool>> = if form_type == "ILBM" && masking == 1 {
        Some(vec![true; pixel_count])
    } else {
        None
    };

    match form_type.as_str() {
        "PBM" => {
            if planes != 0 && planes != 8 {
                return Err(FormatError::MalformedStructure(format!(
                    "PBM erwartet 8 Bitplanes, gefunden {planes}"
                )));
            }
            let padded_stride = w + (w & 1);
            // Manche PBM-Dateien mit ungerader Breite sparen bei unkomprimiertem BODY das Zeilen-Padding ein.
            let row_stride = if compression == 0 && body.len() == w * h {
                w
            } else {
                padded_stride
            };
            let mut cursor = 0usize;
            let mut row_buf = Vec::with_capacity(row_stride);

            for y in 0..h {
                let row_slice: &[u8] = if compression == 1 {
                    decompress_byterun1_row(body, &mut cursor, row_stride, &mut row_buf)?;
                    &row_buf
                } else {
                    let end = cursor + row_stride;
                    if end > body.len() {
                        return Err(FormatError::Truncated {
                            expected: end,
                            actual: body.len(),
                        });
                    }
                    let slice = &body[cursor..end];
                    cursor = end;
                    slice
                };
                indexed_pixels[y * w..(y + 1) * w].copy_from_slice(&row_slice[..w]);
            }
        }
        "ILBM" => {
            if planes == 0 || planes > 8 {
                return Err(FormatError::MalformedStructure(format!(
                    "ILBM unterstuetzt 1..=8 Bitplanes, gefunden {planes}"
                )));
            }
            let plane_stride = w.div_ceil(16) * 2;
            let has_mask_plane = masking == 1;
            let total_planes = (planes as usize) + usize::from(has_mask_plane);
            let row_stride = plane_stride.saturating_mul(total_planes);
            let mut cursor = 0usize;
            let mut row_buf = Vec::with_capacity(row_stride);

            for y in 0..h {
                let row_slice: &[u8] = if compression == 1 {
                    decompress_byterun1_row(body, &mut cursor, row_stride, &mut row_buf)?;
                    &row_buf
                } else {
                    let end = cursor + row_stride;
                    if end > body.len() {
                        return Err(FormatError::Truncated {
                            expected: end,
                            actual: body.len(),
                        });
                    }
                    let slice = &body[cursor..end];
                    cursor = end;
                    slice
                };

                for x in 0..w {
                    let byte_idx = x >> 3;
                    let bit_shift = 7 - (x & 7);
                    let mut color_idx = 0u8;
                    for p in 0..(planes as usize) {
                        let plane_byte = row_slice[p * plane_stride + byte_idx];
                        if ((plane_byte >> bit_shift) & 1) != 0 {
                            color_idx |= 1u8 << p;
                        }
                    }
                    indexed_pixels[y * w + x] = color_idx;

                    if let Some(ref mut mask) = mask_bits {
                        let mask_byte = row_slice[(planes as usize) * plane_stride + byte_idx];
                        mask[y * w + x] = ((mask_byte >> bit_shift) & 1) != 0;
                    }
                }
            }
        }
        other => {
            return Err(FormatError::InvalidSignature(format!(
                "Nicht unterstuetzter IFF-FORM-Typ '{other}' (erwartet 'PBM' oder 'ILBM')"
            )));
        }
    }

    let use_transparent_color = masking == 2 || options.force_transparent_color;
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for (i, &idx) in indexed_pixels.iter().enumerate() {
        let [r, g, b] = active_palette
            .get(idx as usize)
            .copied()
            .unwrap_or([idx; 3]);
        let alpha = if let Some(ref mask) = mask_bits {
            if mask[i] { 255 } else { 0 }
        } else if use_transparent_color && (idx as u16) == transparent_color {
            0
        } else {
            255
        };
        rgba.extend_from_slice(&[r, g, b, alpha]);
    }

    Ok(DecodedIffImage {
        info,
        x_origin,
        y_origin,
        masking,
        indexed_pixels,
        rgba,
    })
}
