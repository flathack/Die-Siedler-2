//! `.WLD` / `.SWD` Settlers II map binary parser and serializer (all 14 data blocks + quirks).

use crate::FormatError;
use crate::cp437::{decode_cp437, encode_cp437_fixed};
use serde::{Deserialize, Serialize};

pub const WLD_MAGIC: &[u8; 10] = b"WORLD_V1.0";
pub const WLD_BLOCK_COUNT: usize = 14;
pub const WLD_HARBOR_FLAG: u8 = 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum LandscapeType {
    Greenland = 0,
    Wasteland = 1,
    Winter = 2,
}

impl LandscapeType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Wasteland,
            2 => Self::Winter,
            _ => Self::Greenland,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HqStart {
    pub player: u8,
    pub x: u16,
    pub y: u16,
    pub leader_face: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WldArea {
    pub area_type: u8,
    pub x: u16,
    pub y: u16,
    pub mass: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapAnimal {
    pub species: u8,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UndergroundResource {
    None,
    Water(u8),
    Coal(u8),
    Iron(u8),
    Gold(u8),
    Granite(u8),
    Fish(u8),
}

impl UndergroundResource {
    /// Decode raw Block 11 resource byte from `.WLD`.
    pub fn decode(raw: u8) -> Self {
        match raw {
            0x20..=0x27 => {
                let qty = raw - 0x20;
                if qty == 0 {
                    Self::None
                } else {
                    Self::Water(qty)
                }
            }
            0x41..=0x47 => Self::Coal(raw - 0x40),
            0x49..=0x4F => Self::Iron(raw - 0x48),
            0x51..=0x57 => Self::Gold(raw - 0x50),
            0x59..=0x5F => Self::Granite(raw - 0x58),
            0x81..=0x87 => Self::Fish(raw - 0x80),
            _ => Self::None,
        }
    }

    pub fn encode(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Water(q) => 0x20 + q.clamp(1, 7),
            Self::Coal(q) => 0x40 + q.clamp(1, 7),
            Self::Iron(q) => 0x48 + q.clamp(1, 7),
            Self::Gold(q) => 0x50 + q.clamp(1, 7),
            Self::Granite(q) => 0x58 + q.clamp(1, 7),
            Self::Fish(q) => 0x80 + q.clamp(1, 7),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WldBlocks {
    pub heights: Vec<u8>,
    pub tex_up: Vec<u8>,
    pub tex_down: Vec<u8>,
    pub roads: Vec<u8>,
    pub object_index: Vec<u8>,
    pub object_type: Vec<u8>,
    pub animals_layer: Vec<u8>,
    pub unknown7: Vec<u8>,
    pub build_sites: Vec<u8>,
    pub unknown9: Vec<u8>,
    pub unknown10: Vec<u8>,
    pub resources: Vec<u8>,
    pub gouraud: Vec<u8>,
    pub passability_areas: Vec<u8>,
}

impl WldBlocks {
    pub fn as_slice_array(&self) -> [&[u8]; WLD_BLOCK_COUNT] {
        [
            &self.heights,
            &self.tex_up,
            &self.tex_down,
            &self.roads,
            &self.object_index,
            &self.object_type,
            &self.animals_layer,
            &self.unknown7,
            &self.build_sites,
            &self.unknown9,
            &self.unknown10,
            &self.resources,
            &self.gouraud,
            &self.passability_areas,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WldMap {
    pub title: String,
    pub author: String,
    pub width: u16,
    pub height: u16,
    pub landscape: LandscapeType,
    pub player_count: u8,
    pub hq_x: [u16; 7],
    pub hq_y: [u16; 7],
    pub invalid_flag: u8,
    pub player_faces: [u8; 7],
    pub areas: Vec<WldArea>,
    pub blocks: WldBlocks,
    pub extra_animals: Vec<MapAnimal>,
    pub had_shifted_header: bool,
}

impl WldMap {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 2352 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 2352,
                available: bytes.len(),
            });
        }
        if &bytes[..10] != WLD_MAGIC {
            return Err(FormatError::InvalidMagic {
                expected: "WORLD_V1.0",
                actual: String::from_utf8_lossy(&bytes[..10]).into_owned(),
            });
        }

        let title = decode_cp437(&bytes[10..30], true);
        let landscape = LandscapeType::from_u8(bytes[34]);
        let player_count = bytes[35];
        let author = decode_cp437(&bytes[36..56], true);

        let mut hq_x = [0xFFFFu16; 7];
        let mut hq_y = [0xFFFFu16; 7];
        for i in 0..7 {
            hq_x[i] = u16::from_le_bytes([bytes[56 + i * 2], bytes[57 + i * 2]]);
            hq_y[i] = u16::from_le_bytes([bytes[70 + i * 2], bytes[71 + i * 2]]);
        }
        let invalid_flag = bytes[84];
        let mut player_faces = [0u8; 7];
        player_faces.copy_from_slice(&bytes[85..92]);

        let mut areas = Vec::with_capacity(250);
        for i in 0..250 {
            let off = 92 + i * 9;
            areas.push(WldArea {
                area_type: bytes[off],
                x: u16::from_le_bytes([bytes[off + 1], bytes[off + 2]]),
                y: u16::from_le_bytes([bytes[off + 3], bytes[off + 4]]),
                mass: u32::from_le_bytes([
                    bytes[off + 5],
                    bytes[off + 6],
                    bytes[off + 7],
                    bytes[off + 8],
                ]),
            });
        }

        // Locate 0x2711 sub-header (normally at 2342; shifted to 2344 in AKARTE08.WLD!)
        // Note: In early Blue Byte campaign maps (MISS201..209), bytes 30..34 contain residual
        // 24-byte title buffer bytes, so the authoritative dimensions live in the 0x2711 sub-header!
        let mut had_shifted_header = false;
        let subhdr_pos = if read_u16_le(bytes, 2342) == Some(0x2711) {
            2342usize
        } else if let Some(found) = find_magic_u16(bytes, 0x2711, 2336, 2364) {
            had_shifted_header = true;
            found
        } else {
            return Err(FormatError::Malformed(
                "missing 0x2711 WLD map sub-header".to_string(),
            ));
        };

        let width = read_u16_le(bytes, subhdr_pos + 6).unwrap_or(0);
        let height = read_u16_le(bytes, subhdr_pos + 8).unwrap_or(0);
        if width == 0 || height == 0 || width > 1024 || height > 1024 {
            return Err(FormatError::Malformed(format!(
                "invalid WLD dimensions {width}x{height}"
            )));
        }
        let tile_count = (width as usize) * (height as usize);

        let mut pos = subhdr_pos + 10;
        let mut raw_blocks: Vec<Vec<u8>> = Vec::with_capacity(WLD_BLOCK_COUNT);

        for blk_idx in 0..WLD_BLOCK_COUNT {
            if read_u16_le(bytes, pos) != Some(0x2710) {
                // Recover from shifted block header (e.g. AKARTE08.WLD block 0 -> block 1 delta -2)
                let search_from = pos.saturating_sub(16);
                let search_to = (pos + 32).min(bytes.len());
                if let Some(actual) =
                    find_block_header(bytes, search_from, search_to, width, height)
                {
                    had_shifted_header = true;
                    pos = actual;
                } else {
                    return Err(FormatError::Malformed(format!(
                        "missing 0x2710 block header for block {blk_idx} near offset {pos}"
                    )));
                }
            }

            if pos + 16 > bytes.len() {
                return Err(FormatError::UnexpectedEof {
                    offset: pos,
                    needed: 16,
                    available: bytes.len() - pos,
                });
            }

            let blk_len = u32::from_le_bytes([
                bytes[pos + 12],
                bytes[pos + 13],
                bytes[pos + 14],
                bytes[pos + 15],
            ]) as usize;

            let data_start = pos + 16;
            let nominal_end = data_start + blk_len;
            if data_start > bytes.len() {
                return Err(FormatError::UnexpectedEof {
                    offset: data_start,
                    needed: blk_len,
                    available: 0,
                });
            }

            // Check whether the next block header actually starts slightly earlier (AKARTE08.WLD)
            let mut actual_next = nominal_end.min(bytes.len());
            if blk_idx + 1 < WLD_BLOCK_COUNT && read_u16_le(bytes, actual_next) != Some(0x2710) {
                let s0 = actual_next.saturating_sub(16);
                let s1 = (actual_next + 16).min(bytes.len());
                if let Some(found_next) = find_block_header(bytes, s0, s1, width, height) {
                    had_shifted_header = true;
                    actual_next = found_next;
                }
            }

            let slice = &bytes[data_start..actual_next.min(bytes.len())];
            let mut block_vec = vec![0u8; tile_count];
            let copy_len = slice.len().min(tile_count);
            block_vec[..copy_len].copy_from_slice(&slice[..copy_len]);
            raw_blocks.push(block_vec);

            pos = actual_next;
        }

        // Parse optional trailing 5-byte animal records until 0xFF terminator or EOF
        let mut extra_animals = Vec::new();
        while pos < bytes.len() {
            let tag = bytes[pos];
            if tag == 0xFF {
                break;
            }
            if pos + 5 > bytes.len() {
                break;
            }
            let ax = u16::from_le_bytes([bytes[pos + 1], bytes[pos + 2]]);
            let ay = u16::from_le_bytes([bytes[pos + 3], bytes[pos + 4]]);
            extra_animals.push(MapAnimal {
                species: tag,
                x: ax,
                y: ay,
            });
            pos += 5;
        }

        let mut it = raw_blocks.into_iter();
        let blocks = WldBlocks {
            heights: it.next().unwrap(),
            tex_up: it.next().unwrap(),
            tex_down: it.next().unwrap(),
            roads: it.next().unwrap(),
            object_index: it.next().unwrap(),
            object_type: it.next().unwrap(),
            animals_layer: it.next().unwrap(),
            unknown7: it.next().unwrap(),
            build_sites: it.next().unwrap(),
            unknown9: it.next().unwrap(),
            unknown10: it.next().unwrap(),
            resources: it.next().unwrap(),
            gouraud: it.next().unwrap(),
            passability_areas: it.next().unwrap(),
        };

        Ok(Self {
            title,
            author,
            width,
            height,
            landscape,
            player_count,
            hq_x,
            hq_y,
            invalid_flag,
            player_faces,
            areas,
            blocks,
            extra_animals,
            had_shifted_header,
        })
    }

    /// Active HQ starting spots with valid coordinates (`!= 0xFFFF` and inside map bounds).
    pub fn valid_hq_starts(&self) -> Vec<HqStart> {
        let mut out = Vec::new();
        for p in 0..7usize {
            let x = self.hq_x[p];
            let y = self.hq_y[p];
            if x != 0xFFFF && y != 0xFFFF && x < self.width && y < self.height {
                out.push(HqStart {
                    player: p as u8,
                    x,
                    y,
                    leader_face: self.player_faces[p],
                });
            }
        }
        out
    }

    /// Returns true if tile `(x, y)` is marked with the coastal Harbor Spot bit (`0x40`).
    #[inline]
    pub fn is_harbor_spot(&self, x: u16, y: u16) -> bool {
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        (self.blocks.tex_up[idx] & WLD_HARBOR_FLAG) != 0
            || (self.blocks.tex_down[idx] & WLD_HARBOR_FLAG) != 0
    }

    /// Count all harbor spots flagged on this map.
    pub fn harbor_spot_count(&self) -> usize {
        let n = (self.width as usize) * (self.height as usize);
        (0..n)
            .filter(|&idx| {
                (self.blocks.tex_up[idx] & WLD_HARBOR_FLAG) != 0
                    || (self.blocks.tex_down[idx] & WLD_HARBOR_FLAG) != 0
            })
            .count()
    }

    /// Serialize map into standard clean `.WLD` (`WORLD_V1.0`) binary format.
    pub fn to_wld_bytes(&self) -> Vec<u8> {
        let tile_count = (self.width as usize) * (self.height as usize);
        let mut out = Vec::with_capacity(2352 + WLD_BLOCK_COUNT * (16 + tile_count) + 64);

        out.extend_from_slice(WLD_MAGIC);
        out.extend_from_slice(&encode_cp437_fixed(&self.title, 20));
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out.push(self.landscape as u8);
        out.push(self.player_count);
        out.extend_from_slice(&encode_cp437_fixed(&self.author, 20));

        for &hx in &self.hq_x {
            out.extend_from_slice(&hx.to_le_bytes());
        }
        for &hy in &self.hq_y {
            out.extend_from_slice(&hy.to_le_bytes());
        }
        out.push(self.invalid_flag);
        out.extend_from_slice(&self.player_faces);

        for i in 0..250 {
            let area = self.areas.get(i).copied().unwrap_or_default();
            out.push(area.area_type);
            out.extend_from_slice(&area.x.to_le_bytes());
            out.extend_from_slice(&area.y.to_le_bytes());
            out.extend_from_slice(&area.mass.to_le_bytes());
        }

        // Sub-header 0x2711 at offset 2342
        debug_assert_eq!(out.len(), 2342);
        out.extend_from_slice(&0x2711u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());

        // 14 data blocks at offset 2352
        debug_assert_eq!(out.len(), 2352);
        for blk in self.blocks.as_slice_array() {
            out.extend_from_slice(&0x2710u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&self.width.to_le_bytes());
            out.extend_from_slice(&self.height.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&(tile_count as u32).to_le_bytes());
            if blk.len() >= tile_count {
                out.extend_from_slice(&blk[..tile_count]);
            } else {
                out.extend_from_slice(blk);
                out.resize(out.len() + (tile_count - blk.len()), 0);
            }
        }

        for anim in &self.extra_animals {
            out.push(anim.species);
            out.extend_from_slice(&anim.x.to_le_bytes());
            out.extend_from_slice(&anim.y.to_le_bytes());
        }
        out.push(0xFF);
        out
    }
}

fn read_u16_le(bytes: &[u8], pos: usize) -> Option<u16> {
    bytes
        .get(pos..pos + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn find_magic_u16(bytes: &[u8], needle: u16, start: usize, end: usize) -> Option<usize> {
    let hi = end.min(bytes.len().saturating_sub(2));
    (start..=hi).find(|&p| read_u16_le(bytes, p) == Some(needle))
}

fn find_block_header(
    bytes: &[u8],
    start: usize,
    end: usize,
    expected_w: u16,
    expected_h: u16,
) -> Option<usize> {
    let hi = end.min(bytes.len().saturating_sub(16));
    (start..=hi).find(|&p| {
        read_u16_le(bytes, p) == Some(0x2710)
            && read_u16_le(bytes, p + 6) == Some(expected_w)
            && read_u16_le(bytes, p + 8) == Some(expected_h)
    })
}
