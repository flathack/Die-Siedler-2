//! `.LST` (`0x4E20` magic) and `.IDX`/`.DAT` archive parsers for Settlers II Gold v1.51.

use crate::FormatError;
use crate::bitmap::{
    BitmapFont, IndexedSprite, parse_bitmap_font, parse_bitmap_player, parse_bitmap_raw,
    parse_bitmap_rle, parse_bitmap_shadow,
};
use crate::cp437::decode_cp437;
use crate::palette::Palette256;
use crate::sound::{SoundEntry, parse_bobtype1_sound};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ArchiveItem {
    Empty,
    Sound(SoundEntry),
    BitmapRle(IndexedSprite),
    Font(BitmapFont),
    BitmapPlayer(IndexedSprite),
    Palette(Palette256),
    BitmapShadow(IndexedSprite),
    BitmapRaw(IndexedSprite),
}

impl ArchiveItem {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Sound(SoundEntry::Pcm(_)) => "SoundPcm",
            Self::Sound(SoundEntry::Xmidi(_)) => "SoundXmidi",
            Self::BitmapRle(_) => "BitmapRle",
            Self::Font(_) => "Font",
            Self::BitmapPlayer(_) => "BitmapPlayer",
            Self::Palette(_) => "Palette",
            Self::BitmapShadow(_) => "BitmapShadow",
            Self::BitmapRaw(_) => "BitmapRaw",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LstArchive {
    pub items: Vec<ArchiveItem>,
}

impl LstArchive {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 6 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 6,
                available: bytes.len(),
            });
        }
        let magic = u16::from_le_bytes([bytes[0], bytes[1]]);
        if magic != 0x4E20 {
            return Err(FormatError::InvalidMagic {
                expected: "0x4E20",
                actual: format!("0x{magic:04X}"),
            });
        }
        let count = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
        if count > 100_000 {
            return Err(FormatError::Malformed(format!(
                "unreasonable LST item count {count}"
            )));
        }

        let mut items = Vec::with_capacity(count);
        let mut pos = 6usize;

        for _ in 0..count {
            if pos + 2 > bytes.len() {
                break;
            }
            let used = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            pos += 2;
            if used == 0 {
                items.push(ArchiveItem::Empty);
                continue;
            }
            let (item, consumed) = parse_archive_record(&bytes[pos..], true)?;
            pos += consumed;
            items.push(item);
        }

        Ok(Self { items })
    }

    pub fn used_count(&self) -> usize {
        self.items
            .iter()
            .filter(|i| !matches!(i, ArchiveItem::Empty))
            .count()
    }

    /// Return the first embedded `BobType = 5` palette inside this `.LST`, if present.
    pub fn first_palette(&self) -> Option<&Palette256> {
        self.items.iter().find_map(|item| match item {
            ArchiveItem::Palette(pal) => Some(pal),
            _ => None,
        })
    }

    /// Return the sprite at `index`, if that slot contains a bitmap (`BitmapRle`, `BitmapPlayer`, `BitmapShadow`, or `BitmapRaw`).
    pub fn sprite_at(&self, index: usize) -> Option<&IndexedSprite> {
        match self.items.get(index)? {
            ArchiveItem::BitmapRle(s)
            | ArchiveItem::BitmapPlayer(s)
            | ArchiveItem::BitmapShadow(s)
            | ArchiveItem::BitmapRaw(s) => Some(s),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedArchiveEntry {
    pub name: String,
    pub offset: u32,
    pub bobtype: u16,
    pub item: ArchiveItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdxDatArchive {
    pub entries: Vec<NamedArchiveEntry>,
}

impl IdxDatArchive {
    pub fn parse(idx_bytes: &[u8], dat_bytes: &[u8]) -> Result<Self, FormatError> {
        if idx_bytes.len() < 4 {
            return Err(FormatError::UnexpectedEof {
                offset: 0,
                needed: 4,
                available: idx_bytes.len(),
            });
        }
        let count =
            u32::from_le_bytes([idx_bytes[0], idx_bytes[1], idx_bytes[2], idx_bytes[3]]) as usize;
        let needed = 4 + count * 28;
        if idx_bytes.len() < needed {
            return Err(FormatError::UnexpectedEof {
                offset: 4,
                needed: count * 28,
                available: idx_bytes.len() - 4,
            });
        }

        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let e = &idx_bytes[4 + i * 28..4 + (i + 1) * 28];
            let name = decode_cp437(&e[0..16], true);
            let offset = u32::from_le_bytes([e[16], e[17], e[18], e[19]]);
            let bobtype = u16::from_le_bytes([e[26], e[27]]);

            let off = offset as usize;
            if off >= dat_bytes.len() {
                return Err(FormatError::UnexpectedEof {
                    offset: off,
                    needed: 2,
                    available: 0,
                });
            }
            let (item, _) = parse_archive_record(&dat_bytes[off..], false)?;
            entries.push(NamedArchiveEntry {
                name,
                offset,
                bobtype,
                item,
            });
        }

        Ok(Self { entries })
    }
}

pub fn parse_archive_record(
    bytes: &[u8],
    in_lst: bool,
) -> Result<(ArchiveItem, usize), FormatError> {
    if bytes.len() < 2 {
        return Err(FormatError::UnexpectedEof {
            offset: 0,
            needed: 2,
            available: bytes.len(),
        });
    }
    let bt = u16::from_le_bytes([bytes[0], bytes[1]]);
    match bt {
        1 => {
            let (snd, c) = parse_bobtype1_sound(bytes)?;
            Ok((ArchiveItem::Sound(snd), c))
        }
        2 => {
            let (spr, c) = parse_bitmap_rle(bytes)?;
            Ok((ArchiveItem::BitmapRle(spr), c))
        }
        3 => {
            let (font, c) = parse_bitmap_font(bytes, in_lst)?;
            Ok((ArchiveItem::Font(font), c))
        }
        4 => {
            let (spr, c) = parse_bitmap_player(bytes)?;
            Ok((ArchiveItem::BitmapPlayer(spr), c))
        }
        5 => {
            let (pal, c) = Palette256::parse_bobtype5(bytes)?;
            Ok((ArchiveItem::Palette(pal), c))
        }
        7 => {
            let (spr, c) = parse_bitmap_shadow(bytes)?;
            Ok((ArchiveItem::BitmapShadow(spr), c))
        }
        14 => {
            let (spr, c) = parse_bitmap_raw(bytes)?;
            Ok((ArchiveItem::BitmapRaw(spr), c))
        }
        other => Err(FormatError::Malformed(format!(
            "unsupported archive bobtype {other}"
        ))),
    }
}
