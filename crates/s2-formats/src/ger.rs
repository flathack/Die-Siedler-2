//! `.GER` / `.ENG` text parser (both `0xFDE7` binary offset string tables and plain CP437 help/credits).

use crate::FormatError;
use crate::cp437::decode_cp437;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GerFile {
    /// Binary `0xFDE7` string table (`ONGAME.GER`, `MISS_000..010.GER`, `NAMES.GER`).
    StringTable(Vec<String>),
    /// Plain CP437 text (`ONLINE/HELP*.GER`, `TXT2/CREDIT*.GER`, `KEYS.GER`).
    PlainText(String),
}

impl GerFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() >= 10 && u16::from_le_bytes([bytes[0], bytes[1]]) == 0xFDE7 {
            let count = u16::from_le_bytes([bytes[2], bytes[3]]) as usize;
            let table_end = 10 + count * 4;
            if bytes.len() < table_end {
                return Err(FormatError::UnexpectedEof {
                    offset: 10,
                    needed: count * 4,
                    available: bytes.len() - 10,
                });
            }
            let mut strings = Vec::with_capacity(count);
            for i in 0..count {
                let off_pos = 10 + i * 4;
                let rel_off = u32::from_le_bytes([
                    bytes[off_pos],
                    bytes[off_pos + 1],
                    bytes[off_pos + 2],
                    bytes[off_pos + 3],
                ]) as usize;
                // In S2 0xFDE7 string tables, offset 0 means empty string; non-zero offsets are relative to byte 6 (after 6-byte header) or file start!
                // Wait: let us check: earlier ONGAME.GER (len=8635 = 0x21BB):
                // header: e7fd (0..2), 5802 (count=600, 2..4), 0100 (4..6), b1210000 (size=0x21B1 = 8625 = 8635 - 10!!),
                // first offset at byte 10: 60090000 = 0x0960 = 2400 = 600 * 4!!
                // That means rel_off is relative to byte 10 (the start of the offset array)! 10 + 2400 = 2410!
                if rel_off == 0 {
                    strings.push(String::new());
                } else {
                    let abs_off = 10 + rel_off;
                    if abs_off < bytes.len() {
                        strings.push(decode_cp437(&bytes[abs_off..], true));
                    } else if rel_off < bytes.len() {
                        strings.push(decode_cp437(&bytes[rel_off..], true));
                    } else {
                        strings.push(String::new());
                    }
                }
            }
            return Ok(Self::StringTable(strings));
        }

        Ok(Self::PlainText(decode_cp437(bytes, false)))
    }

    pub fn string_count(&self) -> usize {
        match self {
            Self::StringTable(v) => v.len(),
            Self::PlainText(s) => s.lines().count(),
        }
    }
}
