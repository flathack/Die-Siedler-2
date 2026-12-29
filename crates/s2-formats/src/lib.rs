//! Clean-room binary format decoders and encoders for Settlers II Gold v1.51.

pub mod archive;
pub mod bitmap;
pub mod bob;
pub mod cp437;
pub mod ger;
pub mod lbm;
pub mod palette;
pub mod rtx;
pub mod sound;
pub mod wld;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use archive::{ArchiveItem, IdxDatArchive, LstArchive, NamedArchiveEntry};
pub use bitmap::{BitmapFont, IndexedSprite, PIXEL_PLAYER_FLAG, PIXEL_SHADOW, PIXEL_TRANSPARENT};
pub use bob::{BOB_SPRITE_WIDTH, BobFile, BobFrameHeader, BobLink};
pub use ger::GerFile;
pub use lbm::{IffImage, decode_byterun1};
pub use palette::{
    ColorCycleRange, GouraudTable, PLAYER_PALETTE_BASES, Palette256, RemapTable, Rgb,
};
pub use rtx::{RtxComputerPlayer, RtxHousePlacement, RtxMission};
pub use sound::{MidiNoteEvent, PcmSample8, S2_PCM_SAMPLE_RATE, SoundEntry, XmidiSong, XmidiTrack};
pub use wld::{
    HqStart, LandscapeType, MapAnimal, UndergroundResource, WLD_BLOCK_COUNT, WLD_HARBOR_FLAG,
    WLD_MAGIC, WldArea, WldBlocks, WldMap,
};

#[derive(Debug, Error)]
pub enum FormatError {
    #[error(
        "unexpected end of data at offset {offset} (needed {needed} bytes, available {available})"
    )]
    UnexpectedEof {
        offset: usize,
        needed: usize,
        available: usize,
    },
    #[error("invalid magic header: expected {expected}, got {actual}")]
    InvalidMagic {
        expected: &'static str,
        actual: String,
    },
    #[error("malformed format structure: {0}")]
    Malformed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DetectedFormat {
    WldMap,
    LstArchive,
    BobSpriteSet,
    IffPbm,
    IffXmidi,
    GerBinaryStrings,
    PlainTextOrRtx,
    GouraudTable,
    Unknown,
}

impl DetectedFormat {
    pub fn detect(bytes: &[u8]) -> Self {
        if bytes.len() >= 10 && &bytes[..10] == b"WORLD_V1.0" {
            return Self::WldMap;
        }
        if bytes.len() >= 12 && &bytes[..4] == b"FORM" {
            if &bytes[8..12] == b"PBM " || &bytes[8..12] == b"ILBM" {
                return Self::IffPbm;
            }
            if &bytes[8..12] == b"XDIR" || &bytes[8..12] == b"XMID" {
                return Self::IffXmidi;
            }
        }
        if bytes.len() >= 12 && &bytes[..4] == b"CAT " && &bytes[8..12] == b"XMID" {
            return Self::IffXmidi;
        }
        if bytes.len() >= 6 && u16::from_le_bytes([bytes[0], bytes[1]]) == 0x4E20 {
            return Self::LstArchive;
        }
        if bytes.len() >= 6 && u16::from_le_bytes([bytes[0], bytes[1]]) == 0x01F6 {
            return Self::BobSpriteSet;
        }
        if bytes.len() >= 10 && u16::from_le_bytes([bytes[0], bytes[1]]) == 0xFDE7 {
            return Self::GerBinaryStrings;
        }
        if bytes.len() == 65_536 {
            return Self::GouraudTable;
        }
        if !bytes.is_empty()
            && bytes
                .iter()
                .take(64)
                .all(|&b| b >= 0x09 || b == b'\r' || b == b'\n')
        {
            return Self::PlainTextOrRtx;
        }
        Self::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_known_magic_headers() {
        assert_eq!(
            DetectedFormat::detect(b"WORLD_V1.0TestMap\0\0\0"),
            DetectedFormat::WldMap
        );
        assert_eq!(
            DetectedFormat::detect(&[0x20, 0x4E, 0x10, 0x00, 0x00, 0x00]),
            DetectedFormat::LstArchive
        );
        assert_eq!(
            DetectedFormat::detect(&[0xF6, 0x01, 0xF5, 0x01, 0x10, 0x00]),
            DetectedFormat::BobSpriteSet
        );
        assert_eq!(
            DetectedFormat::detect(b"FORM\x00\x00\x01\x00PBM BMHD"),
            DetectedFormat::IffPbm
        );
        assert_eq!(
            DetectedFormat::detect(b"FORM\x00\x00\x00\x0eXDIRINFO"),
            DetectedFormat::IffXmidi
        );
        assert_eq!(
            DetectedFormat::detect(&[0xE7, 0xFD, 0x10, 0x00, 0x01, 0x00, 0x20, 0x00, 0x00, 0x00]),
            DetectedFormat::GerBinaryStrings
        );
    }
}
