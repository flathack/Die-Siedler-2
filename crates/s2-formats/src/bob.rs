//! `.BOB` (`0x01F6` magic: `JOBS.BOB`, `CARRIER.BOB`, `CARRIER2.BOB`) parser and
//! 6-direction body + tool/ware overlay composer with player color remapping.

use crate::bitmap::{decode_player_rle_scanline, IndexedSprite, PIXEL_TRANSPARENT};
use crate::palette::Palette256;
use crate::FormatError;
use serde::{Deserialize, Serialize};

pub const BOB_SPRITE_WIDTH: u16 = 32;
pub const BOB_SPRITE_NX: i16 = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BobFrameHeader {
    pub height: u8,
    pub ny: u8,
    pub line_offsets: Vec<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BobLink {
    pub overlay_index: u16,
    pub extra: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BobFile {
    pub body_rle: Vec<u8>,
    /// 96 body frame headers (`[fat: 0..2][dir: 0..6][step: 0..8]`).
    pub body_headers: Vec<BobFrameHeader>,
    /// 6 directional overlay RLE pools (`dir: 0..6`).
    pub dir_overlay_rle: [Vec<u8>; 6],
    /// `num_good` overlay headers.
    pub overlay_headers: Vec<BobFrameHeader>,
    /// `num_items` link records mapping `(group, fat, dir, step)` to `overlay_index`.
    pub links: Vec<BobLink>,
}

impl BobFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 8 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 8,
                available: bytes.len(),
            });
        }
        let magic = u16::from_le_bytes([bytes[0], bytes[1]]);
        if magic != 0x01F6 {
            return Err(FormatError::InvalidMagic {
                expected: "0x01F6",
                actual: format!("0x{magic:04X}"),
            });
        }

        let mut pos = 2usize;
        let (body_rle, next_pos) = read_rle_chunk_01f5(bytes, pos)?;
        pos = next_pos;

        let mut body_headers = Vec::with_capacity(96);
        for _ in 0..96 {
            let (hdr, np) = read_frame_header_01f4(bytes, pos)?;
            pos = np;
            body_headers.push(hdr);
        }

        let mut dir_overlay_vecs = Vec::with_capacity(6);
        for _ in 0..6 {
            let (ov, np) = read_rle_chunk_01f5(bytes, pos)?;
            pos = np;
            dir_overlay_vecs.push(ov);
        }
        let dir_overlay_rle: [Vec<u8>; 6] = dir_overlay_vecs
            .try_into()
            .map_err(|_| FormatError::Malformed("expected 6 overlay chunks".to_string()))?;

        if pos + 2 > bytes.len() {
            return Err(FormatError::UnexpectedEof {
                offset: pos,
                needed: 2,
                available: bytes.len() - pos,
            });
        }
        let num_good = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;

        let mut overlay_headers = Vec::with_capacity(num_good);
        for _ in 0..num_good {
            let (hdr, np) = read_frame_header_01f4(bytes, pos)?;
            pos = np;
            overlay_headers.push(hdr);
        }

        if pos + 2 > bytes.len() {
            return Err(FormatError::UnexpectedEof {
                offset: pos,
                needed: 2,
                available: bytes.len() - pos,
            });
        }
        let num_items = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;

        if pos + num_items * 4 > bytes.len() {
            return Err(FormatError::UnexpectedEof {
                offset: pos,
                needed: num_items * 4,
                available: bytes.len() - pos,
            });
        }
        let mut links = Vec::with_capacity(num_items);
        for i in 0..num_items {
            let o = pos + i * 4;
            links.push(BobLink {
                overlay_index: u16::from_le_bytes([bytes[o], bytes[o + 1]]),
                extra: u16::from_le_bytes([bytes[o + 2], bytes[o + 3]]),
            });
        }

        Ok(Self {
            body_rle,
            body_headers,
            dir_overlay_rle,
            overlay_headers,
            links,
        })
    }

    /// Number of animation groups (`links.len() / 96`: e.g. 34 ware types in `CARRIER.BOB`, 93 job groups in `JOBS.BOB`).
    pub fn group_count(&self) -> usize {
        self.links.len() / 96
    }

    /// Decode a standalone body sprite (`fat: bool`, `direction: 0..6`, `anim_step: 0..8`).
    pub fn decode_body(&self, fat: bool, direction: u8, anim_step: u8) -> IndexedSprite {
        let dir = (direction % 6) as usize;
        let step = (anim_step % 8) as usize;
        let body_idx = ((usize::from(fat) * 6 + dir) * 8) + step;
        decode_bob_header_sprite(&self.body_headers[body_idx], &self.body_rle)
    }

    /// Compose a complete settler sprite (body + directional tool/ware overlay) across any of the 6 directions.
    pub fn compose_sprite(
        &self,
        group_id: usize,
        fat: bool,
        direction: u8,
        anim_step: u8,
    ) -> IndexedSprite {
        let dir = (direction % 6) as usize;
        let step = (anim_step % 8) as usize;
        let body = self.decode_body(fat, direction, anim_step);

        // Settlers II BOB link formula: `((group_id * 8 + step) * 2 + fat) * 6 + dir`
        let link_idx = (((group_id * 8 + step) * 2 + usize::from(fat)) * 6) + dir;
        let Some(link) = self.links.get(link_idx) else {
            return body;
        };
        let Some(ov_hdr) = self.overlay_headers.get(link.overlay_index as usize) else {
            return body;
        };
        let overlay = decode_bob_header_sprite(ov_hdr, &self.dir_overlay_rle[dir]);

        merge_body_and_overlay(&body, &overlay)
    }

    /// Render a composed settler frame directly to RGBA8 with player color remapping (`player_id: 0..7`).
    pub fn render_composed_rgba(
        &self,
        group_id: usize,
        fat: bool,
        direction: u8,
        anim_step: u8,
        palette: &Palette256,
        player_id: u8,
    ) -> (u16, u16, Vec<u8>) {
        let composed = self.compose_sprite(group_id, fat, direction, anim_step);
        let rgba = composed.render_rgba(palette, player_id);
        (composed.width, composed.height, rgba)
    }
}

fn decode_bob_header_sprite(hdr: &BobFrameHeader, rle_pool: &[u8]) -> IndexedSprite {
    let w = BOB_SPRITE_WIDTH as usize;
    let h = hdr.height as usize;
    let mut pixels = vec![PIXEL_TRANSPARENT; w * h];
    for (y, &off_u16) in hdr.line_offsets.iter().enumerate() {
        let off = off_u16 as usize;
        if off < rle_pool.len() {
            decode_player_rle_scanline(&rle_pool[off..], &mut pixels[y * w..(y + 1) * w]);
        }
    }
    IndexedSprite {
        nx: BOB_SPRITE_NX,
        ny: hdr.ny as i16,
        width: BOB_SPRITE_WIDTH,
        height: hdr.height as u16,
        pixels,
    }
}

fn merge_body_and_overlay(body: &IndexedSprite, overlay: &IndexedSprite) -> IndexedSprite {
    if overlay.height == 0 || overlay.pixels.is_empty() {
        return body.clone();
    }
    let top = (-body.ny).min(-overlay.ny);
    let bottom = ((body.height as i16) - body.ny).max((overlay.height as i16) - overlay.ny);
    let out_h = (bottom - top).max(1) as u16;
    let out_w = BOB_SPRITE_WIDTH;
    let mut pixels = vec![PIXEL_TRANSPARENT; (out_w as usize) * (out_h as usize)];

    blit_sprite(&mut pixels, out_w, out_h, -top, body);
    blit_sprite(&mut pixels, out_w, out_h, -top, overlay);

    IndexedSprite {
        nx: BOB_SPRITE_NX,
        ny: -top,
        width: out_w,
        height: out_h,
        pixels,
    }
}

fn blit_sprite(dst: &mut [u16], dst_w: u16, dst_h: u16, origin_y: i16, spr: &IndexedSprite) {
    let y0 = origin_y - spr.ny;
    for sy in 0..(spr.height as i16) {
        let dy = y0 + sy;
        if dy < 0 || dy >= (dst_h as i16) {
            continue;
        }
        for sx in 0..(spr.width.min(dst_w) as usize) {
            let px = spr.pixels[(sy as usize) * (spr.width as usize) + sx];
            if px != PIXEL_TRANSPARENT {
                dst[(dy as usize) * (dst_w as usize) + sx] = px;
            }
        }
    }
}

fn read_rle_chunk_01f5(bytes: &[u8], pos: usize) -> Result<(Vec<u8>, usize), FormatError> {
    if pos + 4 > bytes.len() {
        return Err(FormatError::UnexpectedEof {
            offset: pos,
            needed: 4,
            available: bytes.len() - pos,
        });
    }
    let cid = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
    if cid != 0x01F5 {
        return Err(FormatError::Malformed(format!(
            "expected BOB 0x01F5 chunk at {pos}, got 0x{cid:04X}"
        )));
    }
    let size = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
    let end = pos + 4 + size;
    if end > bytes.len() {
        return Err(FormatError::UnexpectedEof {
            offset: pos + 4,
            needed: size,
            available: bytes.len() - (pos + 4),
        });
    }
    Ok((bytes[pos + 4..end].to_vec(), end))
}

fn read_frame_header_01f4(
    bytes: &[u8],
    pos: usize,
) -> Result<(BobFrameHeader, usize), FormatError> {
    if pos + 4 > bytes.len() {
        return Err(FormatError::UnexpectedEof {
            offset: pos,
            needed: 4,
            available: bytes.len() - pos,
        });
    }
    let rec_id = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
    if rec_id != 0x01F4 {
        return Err(FormatError::Malformed(format!(
            "expected BOB 0x01F4 frame header at {pos}, got 0x{rec_id:04X}"
        )));
    }
    let height = bytes[pos + 2];
    let needed = 3 + (height as usize) * 2 + 1;
    if pos + needed > bytes.len() {
        return Err(FormatError::UnexpectedEof {
            offset: pos,
            needed,
            available: bytes.len() - pos,
        });
    }
    let mut line_offsets = Vec::with_capacity(height as usize);
    for y in 0..(height as usize) {
        let o = pos + 3 + y * 2;
        line_offsets.push(u16::from_le_bytes([bytes[o], bytes[o + 1]]));
    }
    let ny = bytes[pos + 3 + (height as usize) * 2];
    Ok((
        BobFrameHeader {
            height,
            ny,
            line_offsets,
        },
        pos + needed,
    ))
}
