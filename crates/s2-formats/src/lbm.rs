//! IFF `LBM` / `BBM` (`FORM` -> `PBM ` / `ILBM`) decoder including ByteRun1 RLE,
//! 256-color `CMAP` palettes, and `CRNG` water/lava color-cycling ranges.

use crate::palette::{ColorCycleRange, Palette256};
use crate::FormatError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IffImage {
    pub width: u16,
    pub height: u16,
    pub num_planes: u8,
    pub masking: u8,
    pub compression: u8,
    pub transparent_color: u16,
    pub palette: Palette256,
    /// Indexed 8-bit pixels (`width * height`), empty for palette-only `.BBM` files if no `BODY`.
    pub pixels: Vec<u8>,
}

impl IffImage {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 12 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 12,
                available: bytes.len(),
            });
        }
        if &bytes[..4] != b"FORM" {
            return Err(FormatError::InvalidMagic {
                expected: "FORM",
                actual: String::from_utf8_lossy(&bytes[..4]).into_owned(),
            });
        }
        let form_type = &bytes[8..12];
        let is_pbm = form_type == b"PBM ";
        let is_ilbm = form_type == b"ILBM";
        if !is_pbm && !is_ilbm {
            return Err(FormatError::InvalidMagic {
                expected: "PBM  or ILBM",
                actual: String::from_utf8_lossy(form_type).into_owned(),
            });
        }

        let mut width = 0u16;
        let mut height = 0u16;
        let mut num_planes = 8u8;
        let mut masking = 0u8;
        let mut compression = 0u8;
        let mut transparent_color = 0u16;
        let mut palette = Palette256::default();
        let mut cycle_ranges = Vec::new();
        let mut body_slice: Option<&[u8]> = None;

        let mut pos = 12usize;
        while pos + 8 <= bytes.len() {
            let tag = &bytes[pos..pos + 4];
            let chunk_len = u32::from_be_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]) as usize;
            let data_start = pos + 8;
            let data_end = (data_start + chunk_len).min(bytes.len());
            let chunk = &bytes[data_start..data_end];

            match tag {
                b"BMHD" if chunk.len() >= 20 => {
                    width = u16::from_be_bytes([chunk[0], chunk[1]]);
                    height = u16::from_be_bytes([chunk[2], chunk[3]]);
                    num_planes = chunk[8];
                    masking = chunk[9];
                    compression = chunk[10];
                    transparent_color = u16::from_be_bytes([chunk[12], chunk[13]]);
                }
                b"CMAP" if chunk.len() >= 3 => {
                    if chunk.len() >= 768 {
                        let trans = if masking == 2 && transparent_color < 256 {
                            Some(transparent_color as u8)
                        } else {
                            None
                        };
                        palette = Palette256::from_rgb_bytes(&chunk[..768], trans)?;
                    } else {
                        let mut padded = vec![0u8; 768];
                        padded[..chunk.len()].copy_from_slice(chunk);
                        palette = Palette256::from_rgb_bytes(&padded, None)?;
                    }
                }
                b"CRNG" if chunk.len() >= 8 => {
                    let rate = u16::from_be_bytes([chunk[2], chunk[3]]);
                    let flags = u16::from_be_bytes([chunk[4], chunk[5]]);
                    let low = chunk[6];
                    let high = chunk[7];
                    cycle_ranges.push(ColorCycleRange {
                        rate,
                        flags,
                        low,
                        high,
                    });
                }
                b"BODY" => {
                    body_slice = Some(chunk);
                }
                _ => {}
            }

            pos = data_start + chunk_len + (chunk_len & 1);
        }

        palette.cycle_ranges = cycle_ranges;
        if masking == 2 && transparent_color < 256 {
            palette.transparent_index = Some(transparent_color as u8);
        }

        let pixel_count = (width as usize) * (height as usize);
        let pixels = if let Some(body) = body_slice {
            if pixel_count == 0 {
                Vec::new()
            } else if is_pbm {
                if compression == 1 {
                    decode_byterun1(body, pixel_count)
                } else {
                    let mut out = vec![0u8; pixel_count];
                    let n = body.len().min(pixel_count);
                    out[..n].copy_from_slice(&body[..n]);
                    out
                }
            } else {
                decode_ilbm_planar(body, width, height, num_planes, compression == 1)
            }
        } else {
            Vec::new()
        };

        Ok(Self {
            width,
            height,
            num_planes,
            masking,
            compression,
            transparent_color,
            palette,
            pixels,
        })
    }

    /// Convert indexed pixels to RGBA8 (`width * height * 4`), optionally applying color cycling at `cycle_tick`.
    pub fn to_rgba(&self, cycle_tick: u32, honor_transparency: bool) -> Vec<u8> {
        let pal = if cycle_tick > 0 {
            self.palette.cycled(cycle_tick)
        } else {
            self.palette.clone()
        };
        let mut rgba = Vec::with_capacity(self.pixels.len() * 4);
        for &idx in &self.pixels {
            if honor_transparency && pal.transparent_index == Some(idx) {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let c = pal.colors[idx as usize];
                rgba.extend_from_slice(&[c.r, c.g, c.b, 255]);
            }
        }
        rgba
    }
}

/// Standard EA IFF-85 `ByteRun1` (PackBits) RLE decompression.
pub fn decode_byterun1(src: &[u8], expected_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected_len);
    let mut p = 0usize;
    while p < src.len() && out.len() < expected_len {
        let ctrl = src[p] as i8;
        p += 1;
        if ctrl >= 0 {
            let count = (ctrl as usize) + 1;
            let avail = count
                .min(src.len().saturating_sub(p))
                .min(expected_len - out.len());
            out.extend_from_slice(&src[p..p + avail]);
            p += count.min(src.len().saturating_sub(p));
        } else if ctrl != -128 {
            let count = ((1i16 - (ctrl as i16)) as usize).min(expected_len - out.len());
            if p < src.len() {
                let val = src[p];
                p += 1;
                out.resize(out.len() + count, val);
            }
        }
    }
    if out.len() < expected_len {
        out.resize(expected_len, 0);
    }
    out
}

fn decode_ilbm_planar(
    body: &[u8],
    width: u16,
    height: u16,
    num_planes: u8,
    compressed: bool,
) -> Vec<u8> {
    let row_bytes = (width as usize).div_ceil(16) * 2;
    let total_plane_bytes = row_bytes * (num_planes as usize) * (height as usize);
    let raw = if compressed {
        decode_byterun1(body, total_plane_bytes)
    } else {
        let mut v = vec![0u8; total_plane_bytes];
        let n = body.len().min(total_plane_bytes);
        v[..n].copy_from_slice(&body[..n]);
        v
    };

    let mut out = vec![0u8; (width as usize) * (height as usize)];
    let mut pos = 0usize;
    for y in 0..(height as usize) {
        for plane in 0..(num_planes.min(8) as usize) {
            let plane_row = &raw[pos..pos + row_bytes];
            pos += row_bytes;
            let bit_mask = 1u8 << plane;
            for x in 0..(width as usize) {
                if (plane_row[x >> 3] & (0x80 >> (x & 7))) != 0 {
                    out[y * (width as usize) + x] |= bit_mask;
                }
            }
        }
    }
    out
}
