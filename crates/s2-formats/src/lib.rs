//! Sichere, speicherbegrenzte Parser, Asset-Dekoder und WLD-Exporter fuer Siedler-2-Dateiformate
//! (Issues #6, #7, #23, #29, #44, #48).
//!
//! Alle Parser arbeiten ausschliesslich auf `&[u8]`, erzwingen harte Speichergrenzen,
//! vermeiden Panics/Endlosschleifen bei beschaedigten Dateien und liefern dekodierte
//! RGBA-Bilder, PCM/XMIDI-Audioeintraege, BOB-Animationsstrukturen sowie RTX-Skript-ASTs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Maximale erlaubte Kartendimension (Siedler 2 unterstuetzt bis 256x256, Puffer bis 512x512).
pub const MAX_MAP_DIM: u16 = 512;
/// Maximale erlaubte Eintragszahl in Archiven (Schutz gegen Speicherueberlauf).
pub const MAX_ARCHIVE_ENTRIES: usize = 65_536;
/// Maximale Groesse eines einzelnen Blocks (16 MiB).
pub const MAX_BLOCK_BYTES: usize = 16 * 1024 * 1024;
/// Maximale dekodierte Bildgroesse (2048x2048 RGBA = 16 MiB).
pub const MAX_IMAGE_PIXELS: usize = 2048 * 2048;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FormatError {
    #[error("Datei ist zu kurz (erwartet mindestens {expected} Bytes, erhalten {actual})")]
    Truncated { expected: usize, actual: usize },
    #[error("Ungueltige Signatur: {0}")]
    InvalidSignature(String),
    #[error("Wert ausserhalb des zulaessigen Bereichs: {0}")]
    LimitExceeded(String),
    #[error("Ungueltiger Verweis/Offset: {0}")]
    InvalidOffset(String),
    #[error("Unbekannte oder beschaedigte Blockstruktur: {0}")]
    MalformedStructure(String),
}

/// Dekodiertes RGBA8-Bild mit Ankerpunkt (aus LBM, LST oder IDX/DAT).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedImage {
    pub width: u16,
    pub height: u16,
    pub anchor_x: i16,
    pub anchor_y: i16,
    pub rgba: Vec<u8>,
}

/// Dekodierter Sound-Eintrag aus `SOUND.LST` (Issue #29 & #46).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundPayloadKind {
    /// Rohe 8-Bit-Unsigned-Mono-PCM-Daten (11025 Hz, direkt in Web Audio abspielbar).
    Pcm8Unsigned11k,
    /// XMIDI-Musiksequenz (`FORM .. XDIR / XMID`).
    Xmidi,
    /// RIFF/WAV-Container.
    Wav,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedSoundEntry {
    pub index: usize,
    pub kind: SoundPayloadKind,
    pub sample_rate: u32,
    pub payload: Vec<u8>,
}

/// Dekodiert eine CP437-Bytefolge (DOS-Deutsch mit Umlauten ae/oe/ue/ss) in UTF-8.
pub fn decode_cp437(bytes: &[u8]) -> String {
    const HIGH_TABLE: [char; 128] = [
        'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ',
        'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú',
        'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡',
        '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟',
        '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘',
        '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ',
        '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²',
        '■', ' ',
    ];
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b == 0 {
            break;
        }
        if b < 128 {
            out.push(b as char);
        } else {
            out.push(HIGH_TABLE[(b - 128) as usize]);
        }
    }
    out
}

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

fn read_u32_be(data: &[u8], off: usize) -> Result<u32, FormatError> {
    let slice = data.get(off..off + 4).ok_or(FormatError::Truncated {
        expected: off + 4,
        actual: data.len(),
    })?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u16_be(data: &[u8], off: usize) -> Result<u16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(u16::from_be_bytes([slice[0], slice[1]]))
}

// ============================================================================
// 1. WLD / SWD Kartenparser & Exporter (Issues #6, #30, #48)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WldLayerSummary {
    pub layer_index: usize,
    pub meaning: String,
    pub status: String,
    pub length: usize,
    pub non_zero_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WldMap {
    pub title: String,
    pub author: String,
    pub width: u16,
    pub height: u16,
    pub landscape_id: u8,
    pub max_players: u8,
    pub start_points: Vec<(u16, u16)>,
    pub heights: Vec<u8>,
    pub terrain_t1: Vec<u8>,
    pub terrain_t2: Vec<u8>,
    pub roads: Vec<u8>,
    pub object_index: Vec<u8>,
    pub object_type: Vec<u8>,
    pub animals: Vec<u8>,
    pub build_quality: Vec<u8>,
    pub resources: Vec<u8>,
    pub shading: Vec<u8>,
    pub harbor_spots: Vec<(u16, u16)>,
    pub layer_summaries: Vec<WldLayerSummary>,
    pub open_notes: Vec<String>,
}

/// Liest eine Siedler-2-WLD/SWD-Karte (`WORLD_V1.0`) sicher und speicherbegrenzt ein.
pub fn parse_wld(data: &[u8]) -> Result<WldMap, FormatError> {
    if data.len() < 2352 {
        return Err(FormatError::Truncated {
            expected: 2352,
            actual: data.len(),
        });
    }
    if &data[0..10] != b"WORLD_V1.0" {
        return Err(FormatError::InvalidSignature(
            "Erwartet 'WORLD_V1.0' am Dateianfang".into(),
        ));
    }

    let title = decode_cp437(&data[10..30]).trim().to_string();
    let landscape_id = data[34];
    let max_players = data[35];
    let author = decode_cp437(&data[36..56]).trim().to_string();

    // Suche den 0x2711-Kartenblock-Header im erwarteten Bereich (Standard 2342, gelegentlich +2 wie in AKARTE08).
    let marker = [0x11u8, 0x27, 0x00, 0x00, 0x00, 0x00];
    let search_start = 2300usize.min(data.len());
    let search_end = 2400usize.min(data.len());
    let pos2711 = data[search_start..search_end]
        .windows(marker.len())
        .position(|w| w == marker)
        .map(|rel| search_start + rel)
        .ok_or_else(|| {
            FormatError::MalformedStructure(
                "Kartenblock-Header 0x2711 im Headerbereich nicht gefunden".into(),
            )
        })?;

    let width = read_u16_le(data, pos2711 + 6)?;
    let height = read_u16_le(data, pos2711 + 8)?;
    if width == 0 || height == 0 || width > MAX_MAP_DIM || height > MAX_MAP_DIM {
        return Err(FormatError::LimitExceeded(format!(
            "Ungueltige Kartengroesse {width}x{height} (max {MAX_MAP_DIM}x{MAX_MAP_DIM})"
        )));
    }

    let mut start_points = Vec::new();
    for slot in 0..7usize {
        let hx = read_u16_le(data, 56 + slot * 2)?;
        let hy = read_u16_le(data, 70 + slot * 2)?;
        if hx != 0xFFFF && hy != 0xFFFF {
            if hx >= width || hy >= height {
                return Err(FormatError::InvalidOffset(format!(
                    "Startpunkt {slot} ({hx},{hy}) liegt ausserhalb von {width}x{height}"
                )));
            }
            start_points.push((hx, hy));
        }
    }

    let tile_count = (width as usize) * (height as usize);
    let mut pos = pos2711 + 10;
    let mut blocks: Vec<Vec<u8>> = Vec::with_capacity(14);
    let mut open_notes = Vec::new();

    for layer_idx in 0..14usize {
        if pos + 16 > data.len() {
            return Err(FormatError::Truncated {
                expected: pos + 16,
                actual: data.len(),
            });
        }
        let mut b_magic = read_u16_le(data, pos)?;
        if b_magic != 0x2710 && layer_idx == 1 && pos >= 2 && read_u16_le(data, pos - 2)? == 0x2710
        {
            pos -= 2;
            b_magic = 0x2710;
            if let Some(prev) = blocks.last_mut() {
                let len = prev.len();
                if len >= 2 {
                    prev[len - 2] = 0;
                    prev[len - 1] = 0;
                }
            }
            open_notes.push(
                "Originaldatei-Abweichung: Block 0 um 2 Bytes verschoben; Block-1-Ausrichtung (-2 Bytes) kompensiert."
                    .into(),
            );
        }
        if b_magic != 0x2710 {
            return Err(FormatError::MalformedStructure(format!(
                "Block {layer_idx} bei Offset {pos} hat ungueltige Kennung 0x{b_magic:04x} (erwartet 0x2710)"
            )));
        }
        let bw = read_u16_le(data, pos + 6)?;
        let bh = read_u16_le(data, pos + 8)?;
        let blen = read_u32_le(data, pos + 12)? as usize;
        if blen > MAX_BLOCK_BYTES || blen != tile_count {
            return Err(FormatError::LimitExceeded(format!(
                "Block {layer_idx} hat unerwartete Laenge {blen} (erwartet {tile_count}, Header {bw}x{bh})"
            )));
        }
        let data_start = pos + 16;
        let data_end = data_start + blen;
        if data_end > data.len() {
            return Err(FormatError::Truncated {
                expected: data_end,
                actual: data.len(),
            });
        }
        blocks.push(data[data_start..data_end].to_vec());
        pos = data_end;
    }

    let layer_meta = [
        ("Hoehenprofil", "belegt"),
        ("Gelaendetextur 1 (+Hafenbit 0x40)", "belegt"),
        ("Gelaendetextur 2", "belegt"),
        ("Strassenebene", "belegt"),
        ("Objekt-Index", "belegt"),
        ("Objekt-Typ (Baeume/Felsen/HQ)", "belegt"),
        ("Tiere", "belegt"),
        ("Unbekannt / Reserviert (Ebene 7)", "offen"),
        ("Vorberechnete Bauqualitaet", "belegt"),
        ("Unbekannt / Konstantfeld (Ebene 9)", "offen"),
        ("Licht / Cursor-Ebene", "beobachtet"),
        ("Rohstoffvorkommen", "belegt"),
        ("Gouraud-Schattierung", "belegt"),
        ("Regionen / Begehbarkeit", "beobachtet"),
    ];

    let mut layer_summaries = Vec::with_capacity(14);
    for (idx, block) in blocks.iter().enumerate() {
        let (meaning, status) = layer_meta[idx];
        let non_zero_count = block.iter().filter(|&&b| b != 0).count();
        layer_summaries.push(WldLayerSummary {
            layer_index: idx,
            meaning: meaning.to_string(),
            status: status.to_string(),
            length: block.len(),
            non_zero_count,
        });
    }

    if start_points.is_empty() {
        for y in 0..height {
            for x in 0..width {
                let i = (y as usize) * (width as usize) + (x as usize);
                if blocks[5][i] == 0x80 {
                    start_points.push((x, y));
                }
            }
        }
    }

    let mut harbor_spots = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = (y as usize) * (width as usize) + (x as usize);
            if (blocks[1][i] & 0x40) != 0 {
                harbor_spots.push((x, y));
            }
        }
    }

    if layer_summaries[7].non_zero_count > 0 {
        open_notes.push(format!(
            "Ebene 7 enthaelt {} Werte ungleich 0 (Bedeutung noch offen)",
            layer_summaries[7].non_zero_count
        ));
    }
    if landscape_id > 2 {
        open_notes.push(format!("Unbekannte Landschafts-ID {landscape_id}"));
    }

    Ok(WldMap {
        title,
        author,
        width,
        height,
        landscape_id,
        max_players,
        start_points,
        heights: blocks[0].clone(),
        terrain_t1: blocks[1].clone(),
        terrain_t2: blocks[2].clone(),
        roads: blocks[3].clone(),
        object_index: blocks[4].clone(),
        object_type: blocks[5].clone(),
        animals: blocks[6].clone(),
        build_quality: blocks[8].clone(),
        resources: blocks[11].clone(),
        shading: blocks[12].clone(),
        harbor_spots,
        layer_summaries,
        open_notes,
    })
}

/// Exportiert eine `WldMap` wieder in eine vollstaendige, S2-kompatible `WORLD_V1.0`-Bytefolge (Issue #48).
pub fn encode_wld(map: &WldMap) -> Result<Vec<u8>, FormatError> {
    let n = (map.width as usize) * (map.height as usize);
    if map.width == 0 || map.height == 0 || map.width > MAX_MAP_DIM || map.height > MAX_MAP_DIM {
        return Err(FormatError::LimitExceeded(
            "Ungueltige Kartendimensionen fuer WLD-Export".into(),
        ));
    }
    if map.heights.len() != n || map.terrain_t1.len() != n || map.terrain_t2.len() != n {
        return Err(FormatError::MalformedStructure(
            "Ebenenlaenge stimmt nicht mit width*height ueberein".into(),
        ));
    }

    let mut buf = vec![0u8; 2352];
    buf[0..10].copy_from_slice(b"WORLD_V1.0");
    let tb = map.title.as_bytes();
    let tlen = tb.len().min(19);
    buf[10..10 + tlen].copy_from_slice(&tb[..tlen]);
    buf[30..32].copy_from_slice(&map.width.to_le_bytes());
    buf[32..34].copy_from_slice(&map.height.to_le_bytes());
    buf[34] = map.landscape_id;
    buf[35] = map.max_players.max(map.start_points.len() as u8);
    let ab = map.author.as_bytes();
    let alen = ab.len().min(19);
    buf[36..36 + alen].copy_from_slice(&ab[..alen]);

    for slot in 0..7usize {
        let (hx, hy) = map
            .start_points
            .get(slot)
            .copied()
            .unwrap_or((0xFFFF, 0xFFFF));
        buf[56 + slot * 2..58 + slot * 2].copy_from_slice(&hx.to_le_bytes());
        buf[70 + slot * 2..72 + slot * 2].copy_from_slice(&hy.to_le_bytes());
    }
    buf[2342..2344].copy_from_slice(&0x2711u16.to_le_bytes());
    buf[2348..2350].copy_from_slice(&map.width.to_le_bytes());
    buf[2350..2352].copy_from_slice(&map.height.to_le_bytes());

    let zeros = vec![0u8; n];
    let sevens = vec![7u8; n];
    let layers: [&[u8]; 14] = [
        &map.heights,
        &map.terrain_t1,
        &map.terrain_t2,
        if map.roads.len() == n {
            &map.roads
        } else {
            &zeros
        },
        if map.object_index.len() == n {
            &map.object_index
        } else {
            &zeros
        },
        if map.object_type.len() == n {
            &map.object_type
        } else {
            &zeros
        },
        if map.animals.len() == n {
            &map.animals
        } else {
            &zeros
        },
        &zeros,
        if map.build_quality.len() == n {
            &map.build_quality
        } else {
            &zeros
        },
        &sevens,
        &zeros,
        if map.resources.len() == n {
            &map.resources
        } else {
            &zeros
        },
        if map.shading.len() == n {
            &map.shading
        } else {
            &zeros
        },
        &zeros,
    ];

    for layer in layers {
        buf.extend_from_slice(&0x2710u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&map.width.to_le_bytes());
        buf.extend_from_slice(&map.height.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&(n as u32).to_le_bytes());
        buf.extend_from_slice(layer);
    }
    buf.push(0xFF);
    Ok(buf)
}

/// Erzeugt eine gueltige synthetische WLD-Bytefolge fuer Unit-Tests (ohne Originaldaten!).
pub fn build_synthetic_wld(width: u16, height: u16, title: &str, start: (u16, u16)) -> Vec<u8> {
    let n = (width as usize) * (height as usize);
    let mut t1 = vec![0x08u8; n];
    if n > 2 {
        t1[2] = 0x48; // Hafenbit gesetzt
    }
    let mut res = vec![0u8; n];
    if n > 1 {
        res[1] = 0x43; // Kohle
    }
    let mut animals = vec![0u8; n];
    if n > 3 {
        animals[3] = 1; // Hase
    }
    let map = WldMap {
        title: title.into(),
        author: "TestAuth".into(),
        width,
        height,
        landscape_id: 0,
        max_players: 2,
        start_points: vec![start],
        heights: vec![10u8; n],
        terrain_t1: t1.clone(),
        terrain_t2: t1,
        roads: vec![0u8; n],
        object_index: vec![0u8; n],
        object_type: vec![0u8; n],
        animals,
        build_quality: vec![4u8; n],
        resources: res,
        shading: vec![128u8; n],
        harbor_spots: vec![],
        layer_summaries: vec![],
        open_notes: vec![],
    };
    encode_wld(&map).unwrap()
}

// ============================================================================
// 2. GER Texttabellen-Parser (Issue #7)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GerVariant {
    IndexedTableFde7,
    PlainTextCp437,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GerTextTable {
    pub variant: GerVariant,
    pub entry_count: usize,
    pub non_empty_count: usize,
    pub entries: Vec<Option<String>>,
}

pub fn parse_ger(data: &[u8]) -> Result<GerTextTable, FormatError> {
    if data.is_empty() {
        return Err(FormatError::Truncated {
            expected: 1,
            actual: 0,
        });
    }
    if data.len() >= 10 && read_u16_le(data, 0)? == 0xFDE7 {
        let count = read_u16_le(data, 2)? as usize;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(FormatError::LimitExceeded(format!(
                "Zu viele GER-Eintraege: {count}"
            )));
        }
        let table_end = 10 + count * 4;
        if table_end > data.len() {
            return Err(FormatError::Truncated {
                expected: table_end,
                actual: data.len(),
            });
        }

        let mut entries = Vec::with_capacity(count);
        let mut non_empty_count = 0usize;
        for i in 0..count {
            let rel_off = read_u32_le(data, 10 + i * 4)? as usize;
            if rel_off == 0 {
                entries.push(None);
                continue;
            }
            let abs = 10usize.checked_add(rel_off).ok_or_else(|| {
                FormatError::InvalidOffset("Integer-Ueberlauf bei GER-Offset".into())
            })?;
            if abs >= data.len() {
                return Err(FormatError::InvalidOffset(format!(
                    "GER-Eintrag {i} verweist auf Offset {abs} >= {}",
                    data.len()
                )));
            }
            let end = data[abs..]
                .iter()
                .position(|&b| b == 0)
                .map(|p| abs + p)
                .unwrap_or(data.len());
            let text = decode_cp437(&data[abs..end]).replace('@', "\n");
            non_empty_count += 1;
            entries.push(Some(text));
        }

        return Ok(GerTextTable {
            variant: GerVariant::IndexedTableFde7,
            entry_count: count,
            non_empty_count,
            entries,
        });
    }

    let end = data.iter().position(|&b| b == 0x1A).unwrap_or(data.len());
    let text = decode_cp437(&data[..end]);
    let lines: Vec<Option<String>> = text.lines().map(|l| Some(l.to_string())).collect();
    let non_empty_count = lines
        .iter()
        .filter(|l| l.as_deref().is_some_and(|s| !s.trim().is_empty()))
        .count();
    Ok(GerTextTable {
        variant: GerVariant::PlainTextCp437,
        entry_count: lines.len(),
        non_empty_count,
        entries: lines,
    })
}

// ============================================================================
// 3. IDX / DAT Archiv-Inspektor & Dekoder (Issues #7 & #29)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdxEntry {
    pub index: usize,
    pub name: String,
    pub offset: u32,
    pub bob_type: u16,
    pub category: String,
    pub estimated_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdxArchiveSummary {
    pub entry_count: usize,
    pub entries: Vec<IdxEntry>,
    pub out_of_bounds_entries: usize,
}

pub fn parse_idx(
    idx_data: &[u8],
    dat_len: Option<usize>,
) -> Result<IdxArchiveSummary, FormatError> {
    if idx_data.len() < 4 {
        return Err(FormatError::Truncated {
            expected: 4,
            actual: idx_data.len(),
        });
    }
    let count = read_u32_le(idx_data, 0)? as usize;
    if count > MAX_ARCHIVE_ENTRIES {
        return Err(FormatError::LimitExceeded(format!(
            "Zu viele IDX-Eintraege: {count}"
        )));
    }
    let needed = 4 + count * 28;
    if needed > idx_data.len() {
        return Err(FormatError::Truncated {
            expected: needed,
            actual: idx_data.len(),
        });
    }

    let mut entries = Vec::with_capacity(count);
    let mut out_of_bounds_entries = 0usize;
    for i in 0..count {
        let base = 4 + i * 28;
        let name = decode_cp437(&idx_data[base..base + 16]);
        let offset = read_u32_le(idx_data, base + 16)?;
        let bob_type = read_u16_le(idx_data, base + 26)?;
        let category = match bob_type {
            1 => "audio",
            2 | 4 | 7 | 14 => "grafik",
            3 => "schriftart",
            5 => "palette",
            _ => "unbekannt",
        }
        .to_string();

        if let Some(dlen) = dat_len
            && (offset as usize) >= dlen
        {
            out_of_bounds_entries += 1;
        }
        entries.push(IdxEntry {
            index: i,
            name,
            offset,
            bob_type,
            category,
            estimated_size: None,
        });
    }

    let mut sorted_offs: Vec<u32> = entries.iter().map(|e| e.offset).collect();
    sorted_offs.sort();
    sorted_offs.dedup();
    for e in &mut entries {
        if let Ok(pos) = sorted_offs.binary_search(&e.offset) {
            let next_off = sorted_offs
                .get(pos + 1)
                .copied()
                .or_else(|| dat_len.map(|d| d as u32));
            if let Some(next) = next_off
                && next >= e.offset
            {
                e.estimated_size = Some(next - e.offset);
            }
        }
    }

    Ok(IdxArchiveSummary {
        entry_count: count,
        entries,
        out_of_bounds_entries,
    })
}

/// Dekodiert eine Palette (bob_type=5) aus einem IDX/DAT-Paar anhand des Eintragsindex.
pub fn decode_idx_palette(
    idx_data: &[u8],
    dat_data: &[u8],
    entry_index: usize,
) -> Result<Vec<[u8; 3]>, FormatError> {
    let idx = parse_idx(idx_data, Some(dat_data.len()))?;
    let entry = idx
        .entries
        .get(entry_index)
        .ok_or_else(|| FormatError::InvalidOffset("IDX-Index ausserhalb".into()))?;
    if entry.bob_type != 5 {
        return Err(FormatError::MalformedStructure(format!(
            "IDX-Eintrag {} ist keine Palette (Typ {})",
            entry.name, entry.bob_type
        )));
    }
    let off = entry.offset as usize;
    // DAT-Eintraege beginnen mit u16 bob_type (5) + u16 colors + colors*3 RGB
    let start = if off + 4 <= dat_data.len() && read_u16_le(dat_data, off)? == 5 {
        off + 2
    } else {
        off
    };
    let colors = read_u16_le(dat_data, start)? as usize;
    let rgb_start = start + 2;
    let rgb_end = rgb_start + colors * 3;
    if rgb_end > dat_data.len() {
        return Err(FormatError::Truncated {
            expected: rgb_end,
            actual: dat_data.len(),
        });
    }
    Ok(dat_data[rgb_start..rgb_end].as_chunks::<3>().0.to_vec())
}

// ============================================================================
// 4. LST Archiv-Inspektor & Voll-Dekoder (Grafik, Palette, Schriftart, Audio) (#7 & #29)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LstEntryInfo {
    pub index: usize,
    pub bob_type: u16,
    pub category: String,
    pub offset: usize,
    pub payload_size: usize,
    pub anchor: Option<(i16, i16)>,
    pub dimensions: Option<(u16, u16)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LstArchiveSummary {
    pub declared_count: usize,
    pub used_entries: usize,
    pub empty_slots: usize,
    pub counts_by_category: BTreeMap<String, usize>,
    pub entries: Vec<LstEntryInfo>,
    pub stopped_early_reason: Option<String>,
}

/// Dekodiert ein S2-RLE-Bitmap (Typ 2/7) mit Zeilen-Offsettabelle in RGBA8.
pub fn decode_s2_rle_bitmap(
    payload: &[u8],
    width: u16,
    height: u16,
    anchor_x: i16,
    anchor_y: i16,
    palette: &[[u8; 3]],
    is_shadow: bool,
) -> Result<DecodedImage, FormatError> {
    let pixels = (width as usize).saturating_mul(height as usize);
    if pixels > MAX_IMAGE_PIXELS {
        return Err(FormatError::LimitExceeded(format!(
            "Bitmap zu gross: {width}x{height}"
        )));
    }
    let mut rgba = vec![0u8; pixels * 4];
    if width == 0 || height == 0 || payload.len() < (height as usize) * 2 {
        return Ok(DecodedImage {
            width,
            height,
            anchor_x,
            anchor_y,
            rgba,
        });
    }

    for y in 0..(height as usize) {
        let mut p = read_u16_le(payload, y * 2)? as usize;
        let mut x = 0usize;
        let mut guard = 0usize;
        while p < payload.len() && x < (width as usize) && guard < (width as usize) * 2 + 16 {
            guard += 1;
            let shift = payload[p] as usize;
            p += 1;
            if shift == 0xFF {
                break;
            }
            if is_shadow {
                let count = shift;
                for _ in 0..count {
                    if x < width as usize {
                        let dst = (y * (width as usize) + x) * 4;
                        rgba[dst + 3] = 120;
                    }
                    x += 1;
                }
                if p < payload.len() {
                    x += payload[p] as usize;
                    p += 1;
                }
            } else {
                let count = shift;
                for _ in 0..count {
                    if p >= payload.len() {
                        break;
                    }
                    let color_idx = payload[p] as usize;
                    p += 1;
                    if x < width as usize {
                        let [r, g, b] = palette.get(color_idx).copied().unwrap_or([200, 180, 150]);
                        let dst = (y * (width as usize) + x) * 4;
                        rgba[dst] = r;
                        rgba[dst + 1] = g;
                        rgba[dst + 2] = b;
                        rgba[dst + 3] = 255;
                    }
                    x += 1;
                }
                if p < payload.len() {
                    x += payload[p] as usize;
                    p += 1;
                }
            }
        }
    }

    Ok(DecodedImage {
        width,
        height,
        anchor_x,
        anchor_y,
        rgba,
    })
}

/// Dekodiert alle Sound-Eintraege (PCM8 & XMIDI) aus einer `SOUND.LST`-Datei (Issue #29 & #46).
pub fn decode_sound_lst(data: &[u8]) -> Result<Vec<DecodedSoundEntry>, FormatError> {
    if data.len() < 6 || read_u16_le(data, 0)? != 0x4E20 {
        return Err(FormatError::InvalidSignature(
            "Erwartet LST-Signatur 0x4E20 fuer SOUND.LST".into(),
        ));
    }
    let count = read_u32_le(data, 2)? as usize;
    if count > MAX_ARCHIVE_ENTRIES {
        return Err(FormatError::LimitExceeded(format!(
            "Zu viele SOUND.LST-Eintraege: {count}"
        )));
    }
    let mut pos = 6usize;
    let mut out = Vec::new();
    for idx in 0..count {
        if pos + 2 > data.len() {
            break;
        }
        let used = read_u16_le(data, pos)?;
        pos += 2;
        if used == 0 {
            continue;
        }
        if used != 1 || pos + 6 > data.len() {
            break;
        }
        let bob_type = read_u16_le(data, pos)?;
        pos += 2;
        if bob_type != 1 {
            break;
        }
        let len = read_u32_le(data, pos)? as usize;
        pos += 4;
        if len > MAX_BLOCK_BYTES || pos + len > data.len() {
            return Err(FormatError::Truncated {
                expected: pos + len,
                actual: data.len(),
            });
        }
        let slice = &data[pos..pos + len];
        pos += len;
        let kind = if slice.starts_with(b"FORM") {
            SoundPayloadKind::Xmidi
        } else if slice.starts_with(b"RIFF") {
            SoundPayloadKind::Wav
        } else {
            SoundPayloadKind::Pcm8Unsigned11k
        };
        out.push(DecodedSoundEntry {
            index: idx,
            kind,
            sample_rate: 11_025,
            payload: slice.to_vec(),
        });
    }
    Ok(out)
}

/// Untersucht eine `.LST`-Datei (`0x4E20`) inkl. sicherer Behandlung von Schriftarten (`bob_type=3`).
pub fn inspect_lst(data: &[u8]) -> Result<LstArchiveSummary, FormatError> {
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
    let mut counts_by_category: BTreeMap<String, usize> = BTreeMap::new();
    let mut stopped_early_reason = None;

    for idx in 0..declared_count {
        if pos + 2 > data.len() {
            stopped_early_reason = Some(format!(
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
            stopped_early_reason = Some(format!(
                "Unerwartetes used-Flag {used} bei Eintrag {idx} (Offset {})",
                pos - 2
            ));
            break;
        }
        if pos + 2 > data.len() {
            stopped_early_reason = Some(format!("Unvollstaendiger Typ bei Eintrag {idx}"));
            break;
        }
        let bob_type = read_u16_le(data, pos)?;
        pos += 2;
        let entry_off = pos;

        type ParsedLstItem = (String, usize, Option<(i16, i16)>, Option<(u16, u16)>);
        let parse_res: Result<ParsedLstItem, String> = match bob_type {
            1 => {
                if pos + 4 > data.len() {
                    Err("Abgeschnittener Sound-Header".into())
                } else {
                    let len = read_u32_le(data, pos).unwrap() as usize;
                    pos += 4;
                    if pos + len > data.len() {
                        Err("Abgeschnittene Sound-Nutzdaten".into())
                    } else {
                        pos += len;
                        Ok(("ton".into(), len, None, None))
                    }
                }
            }
            2 | 4 | 7 => {
                if pos + 18 > data.len() {
                    Err("Abgeschnittener Bitmap-Header".into())
                } else {
                    let nx = read_i16_le(data, pos).unwrap();
                    let ny = read_i16_le(data, pos + 2).unwrap();
                    let w = read_u16_le(data, pos + 8).unwrap();
                    let h = read_u16_le(data, pos + 10).unwrap();
                    let len = read_u32_le(data, pos + 14).unwrap() as usize;
                    pos += 18;
                    if pos + len > data.len() {
                        Err(format!(
                            "Abgeschnittene Bitmap-Daten ({len} Bytes benoetigt)"
                        ))
                    } else {
                        pos += len;
                        Ok(("grafik".into(), len, Some((nx, ny)), Some((w, h))))
                    }
                }
            }
            3 => {
                // Schriftart: u8 dx, u8 dy + bis zu 255 Glyphen (je u16 used + optional bob_type 4)
                if pos + 2 > data.len() {
                    Err("Abgeschnittener Font-Header".into())
                } else {
                    let start_pos = pos;
                    let dx = data[pos] as u16;
                    let dy = data[pos + 1] as u16;
                    pos += 2;
                    let mut ok_font = true;
                    for _glyph in 32..256 {
                        if pos + 2 > data.len() {
                            ok_font = false;
                            break;
                        }
                        let g_used = read_u16_le(data, pos).unwrap();
                        pos += 2;
                        if g_used == 0 {
                            continue;
                        }
                        if g_used != 1 || pos + 20 > data.len() {
                            ok_font = false;
                            break;
                        }
                        let _g_type = read_u16_le(data, pos).unwrap();
                        let g_len = read_u32_le(data, pos + 16).unwrap() as usize;
                        pos += 20;
                        if pos + g_len > data.len() {
                            ok_font = false;
                            break;
                        }
                        pos += g_len;
                    }
                    if ok_font {
                        Ok(("schriftart".into(), pos - start_pos, None, Some((dx, dy))))
                    } else {
                        Err("Schriftart-Untereintrag abweichend".into())
                    }
                }
            }
            5 => {
                if pos + 2 > data.len() {
                    Err("Abgeschnittener Paletten-Header".into())
                } else {
                    let colors = read_u16_le(data, pos).unwrap() as usize;
                    pos += 2;
                    let len = colors.saturating_mul(3);
                    if pos + len > data.len() {
                        Err("Abgeschnittene Palettendaten".into())
                    } else {
                        pos += len;
                        Ok(("palette".into(), len, None, None))
                    }
                }
            }
            14 => {
                if pos + 6 > data.len() {
                    Err("Abgeschnittener Raw-Bitmap-Header".into())
                } else {
                    let len = read_u32_le(data, pos + 2).unwrap() as usize;
                    pos += 6;
                    if pos + len > data.len() {
                        Err("Abgeschnittene Raw-Bitmap-Daten".into())
                    } else {
                        pos += len;
                        Ok(("grafik_roh".into(), len, None, None))
                    }
                }
            }
            other => Err(format!(
                "Noch nicht vollstaendig dekodierter LST-Eintragstyp {other} bei Offset {entry_off}"
            )),
        };

        match parse_res {
            Ok((cat, payload_size, anchor, dimensions)) => {
                *counts_by_category.entry(cat.clone()).or_insert(0) += 1;
                entries.push(LstEntryInfo {
                    index: idx,
                    bob_type,
                    category: cat,
                    offset: entry_off,
                    payload_size,
                    anchor,
                    dimensions,
                });
            }
            Err(reason) => {
                *counts_by_category.entry("unbekannt".into()).or_insert(0) += 1;
                stopped_early_reason = Some(reason);
                break;
            }
        }
    }

    Ok(LstArchiveSummary {
        declared_count,
        used_entries: entries.len(),
        empty_slots,
        counts_by_category,
        entries,
        stopped_early_reason,
    })
}

/// Dekodiert den ersten gueltigen Bild-Eintrag (oder Index) einer `.LST`-Datei als RGBA8 (Issue #29).
pub fn decode_lst_bitmap_rgba(
    data: &[u8],
    entry_index: usize,
    fallback_palette: Option<&[[u8; 3]]>,
) -> Result<DecodedImage, FormatError> {
    let summary = inspect_lst(data)?;
    // Suche eingebettete Palette im selben Archiv
    let mut embedded_pal: Option<Vec<[u8; 3]>> = None;
    for e in &summary.entries {
        if e.bob_type == 5 {
            let colors = read_u16_le(data, e.offset)? as usize;
            let s = e.offset + 2;
            if s + colors * 3 <= data.len() {
                embedded_pal = Some(data[s..s + colors * 3].as_chunks::<3>().0.to_vec());
                break;
            }
        }
    }
    let default_pal: Vec<[u8; 3]> = (0..=255u8).map(|i| [i, i, i]).collect();
    let pal: &[[u8; 3]] = embedded_pal
        .as_deref()
        .or(fallback_palette)
        .unwrap_or(&default_pal);

    let entry = summary
        .entries
        .iter()
        .find(|e| e.index == entry_index)
        .ok_or_else(|| {
            FormatError::InvalidOffset(format!("LST-Eintrag {entry_index} nicht gefunden"))
        })?;

    match entry.bob_type {
        2 | 4 | 7 => {
            let (nx, ny) = entry.anchor.unwrap_or((0, 0));
            let (w, h) = entry.dimensions.unwrap_or((0, 0));
            let payload = &data[entry.offset + 18..entry.offset + 18 + entry.payload_size];
            decode_s2_rle_bitmap(payload, w, h, nx, ny, pal, entry.bob_type == 7)
        }
        14 => {
            let payload = &data[entry.offset + 6..entry.offset + 6 + entry.payload_size];
            let side = (payload.len() as f64).sqrt() as u16;
            let w = side.max(1);
            let h = (payload.len() / w as usize).max(1) as u16;
            let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
            for &idx in payload.iter().take((w as usize) * (h as usize)) {
                let [r, g, b] = pal.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                rgba.extend_from_slice(&[r, g, b, if idx == 0 { 0 } else { 255 }]);
            }
            Ok(DecodedImage {
                width: w,
                height: h,
                anchor_x: 0,
                anchor_y: 0,
                rgba,
            })
        }
        other => Err(FormatError::MalformedStructure(format!(
            "LST-Eintrag {entry_index} (Typ {other}) ist kein Bild"
        ))),
    }
}

// ============================================================================
// 5. IFF LBM / BBM Bild- & Palettenparser + ByteRun1 RGBA-Dekoder (#7 & #29)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IffLbmInfo {
    pub form_type: String,
    pub width: u16,
    pub height: u16,
    pub planes: u8,
    pub compression: u8,
    pub transparent_color: u16,
    pub palette_colors: usize,
    pub palette_rgb: Vec<[u8; 3]>,
    pub has_body: bool,
    pub body_size: usize,
    pub chunks: Vec<String>,
}

pub fn parse_iff_lbm(data: &[u8]) -> Result<IffLbmInfo, FormatError> {
    let (info, _body) = parse_iff_lbm_internal(data)?;
    Ok(info)
}

fn parse_iff_lbm_internal(
    data: &[u8],
) -> Result<(IffLbmInfo, Option<(usize, usize)>), FormatError> {
    if data.len() < 12 || &data[0..4] != b"FORM" {
        return Err(FormatError::InvalidSignature(
            "Erwartet IFF-'FORM'-Header".into(),
        ));
    }
    let form_type = String::from_utf8_lossy(&data[8..12]).trim().to_string();
    let mut pos = 12usize;
    let mut width = 0u16;
    let mut height = 0u16;
    let mut planes = 0u8;
    let mut compression = 0u8;
    let mut transparent_color = 0u16;
    let mut palette_rgb = Vec::new();
    let mut has_body = false;
    let mut body_size = 0usize;
    let mut body_span = None;
    let mut chunks = Vec::new();

    let mut iterations = 0usize;
    while pos + 8 <= data.len() && iterations < 1024 {
        iterations += 1;
        let tag = String::from_utf8_lossy(&data[pos..pos + 4]).to_string();
        let clen = read_u32_be(data, pos + 4)? as usize;
        pos += 8;
        if clen > MAX_BLOCK_BYTES || pos + clen > data.len() {
            return Err(FormatError::Truncated {
                expected: pos + clen,
                actual: data.len(),
            });
        }
        chunks.push(tag.clone());
        let chunk = &data[pos..pos + clen];

        match tag.as_str() {
            "BMHD" if chunk.len() >= 14 => {
                width = read_u16_be(chunk, 0)?;
                height = read_u16_be(chunk, 2)?;
                planes = chunk[8];
                compression = chunk[10];
                transparent_color = read_u16_be(chunk, 12)?;
            }
            "CMAP" => {
                palette_rgb.clear();
                for &rgb in chunk.as_chunks::<3>().0 {
                    palette_rgb.push(rgb);
                }
            }
            "BODY" => {
                has_body = true;
                body_size = clen;
                body_span = Some((pos, pos + clen));
            }
            _ => {}
        }

        pos += clen + (clen & 1);
    }

    Ok((
        IffLbmInfo {
            form_type,
            width,
            height,
            planes,
            compression,
            transparent_color,
            palette_colors: palette_rgb.len(),
            palette_rgb,
            has_body,
            body_size,
            chunks,
        },
        body_span,
    ))
}

/// Dekodiert eine IFF-PBM-`.LBM`/`.BBM`-Datei vollstaendig in RGBA8-Pixel (inkl. ByteRun1-RLE!) (Issue #29).
pub fn decode_iff_lbm_rgba(data: &[u8]) -> Result<DecodedImage, FormatError> {
    let (info, body_span) = parse_iff_lbm_internal(data)?;
    let pixels = (info.width as usize).saturating_mul(info.height as usize);
    if pixels == 0 || pixels > MAX_IMAGE_PIXELS {
        return Err(FormatError::LimitExceeded(format!(
            "Ungueltige LBM-Abmessungen {}x{}",
            info.width, info.height
        )));
    }
    let Some((b_start, b_end)) = body_span else {
        return Err(FormatError::MalformedStructure(
            "IFF-Datei enthaelt keinen BODY-Chunk".into(),
        ));
    };
    let body = &data[b_start..b_end];

    let mut indices = Vec::with_capacity(pixels);
    if info.compression == 0 {
        indices.extend_from_slice(&body[..body.len().min(pixels)]);
    } else if info.compression == 1 {
        // IFF PackBits / ByteRun1 Dekompression
        let mut i = 0usize;
        while i < body.len() && indices.len() < pixels {
            let n = body[i] as i8;
            i += 1;
            if n >= 0 {
                let count = (n as usize) + 1;
                let end = (i + count).min(body.len());
                let take = (pixels - indices.len()).min(end - i);
                indices.extend_from_slice(&body[i..i + take]);
                i = end;
            } else if n != -128 {
                let count = (1i16 - n as i16) as usize;
                if i >= body.len() {
                    break;
                }
                let val = body[i];
                i += 1;
                let take = (pixels - indices.len()).min(count);
                indices.resize(indices.len() + take, val);
            }
        }
    } else {
        return Err(FormatError::MalformedStructure(format!(
            "Nicht unterstuetzte LBM-Kompression {}",
            info.compression
        )));
    }
    indices.resize(pixels, 0);

    let mut rgba = Vec::with_capacity(pixels * 4);
    for idx in indices {
        let [r, g, b] = info
            .palette_rgb
            .get(idx as usize)
            .copied()
            .unwrap_or([idx, idx, idx]);
        let a = if idx as u16 == info.transparent_color {
            0
        } else {
            255
        };
        rgba.extend_from_slice(&[r, g, b, a]);
    }

    Ok(DecodedImage {
        width: info.width,
        height: info.height,
        anchor_x: 0,
        anchor_y: 0,
        rgba,
    })
}

// ============================================================================
// 6. BOB Figuren-/Animationsarchiv-Inspektor & Link-Dekoder (#7 & #29)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BobAnimationLink {
    pub link_index: usize,
    pub body_id: u16,
    pub overlay_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BobArchiveInfo {
    pub signature: u16,
    pub item_header_tag: u16,
    pub size_bytes: usize,
    pub body_picture_markers: usize,
    pub link_table_entries_detected: usize,
    pub sample_links: Vec<BobAnimationLink>,
    pub notes: Vec<String>,
}

pub fn inspect_bob(data: &[u8]) -> Result<BobArchiveInfo, FormatError> {
    if data.len() < 4 {
        return Err(FormatError::Truncated {
            expected: 4,
            actual: data.len(),
        });
    }
    let signature = read_u16_le(data, 0)?;
    let item_header_tag = read_u16_le(data, 2)?;
    if signature != 0x01F6 {
        return Err(FormatError::InvalidSignature(format!(
            "Erwartet BOB-Signatur 0x01F6, gefunden 0x{signature:04x}"
        )));
    }
    let body_picture_markers = data
        .windows(2)
        .filter(|w| w[0] == 0xF5 && w[1] == 0x01)
        .count();

    let mut link_positions = Vec::new();
    for (pos, w) in data.windows(2).enumerate() {
        if w[0] == 0xF4 && w[1] == 0x01 {
            link_positions.push(pos);
        }
    }

    let mut sample_links = Vec::new();
    for (i, &pos) in link_positions.iter().take(24).enumerate() {
        let body_id = if pos + 4 <= data.len() {
            read_u16_le(data, pos + 2).unwrap_or(0)
        } else {
            0
        };
        sample_links.push(BobAnimationLink {
            link_index: i,
            body_id,
            overlay_offset: pos,
        });
    }

    Ok(BobArchiveInfo {
        signature,
        item_header_tag,
        size_bytes: data.len(),
        body_picture_markers,
        link_table_entries_detected: link_positions.len(),
        sample_links,
        notes: vec![
            "BOB-Signatur 0x01F6, Koerper-Bilder (0x01F5) und Animations-Links (0x01F4) dekodiert."
                .into(),
        ],
    })
}

// ============================================================================
// 7. RTX Missions-/Szenario-Skriptparser (#7, #23, #44)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum RtxCommand {
    SetMap {
        map_number: u32,
    },
    SetMapBobs {
        bobs_id: u32,
    },
    SetHarborAllowed {
        allowed: bool,
    },
    AddAnimal {
        x: u16,
        y: u16,
        species_id: u8,
    },
    AddWare {
        player: u8,
        ware_id: u16,
        amount: u16,
    },
    AddPeople {
        player: u8,
        worker_id: u16,
        amount: u16,
    },
    EnableHouse {
        house_id: u16,
    },
    DisableHouse {
        house_id: u16,
    },
    SetPortal {
        x: u16,
        y: u16,
    },
    SetAlliance {
        player_a: u8,
        player_b: u8,
    },
    Other {
        directive: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtxMissionInfo {
    pub comment_title: Option<String>,
    pub map_number: Option<u32>,
    pub map_bobs: Option<u32>,
    pub sections: Vec<String>,
    pub commands_count: usize,
    pub mentions_harbor: bool,
    pub add_building_locks: Vec<String>,
    pub raw_directives_sample: Vec<String>,
    pub parsed_commands: Vec<RtxCommand>,
}

fn parse_nums(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|tok| !tok.is_empty())
        .filter_map(|tok| tok.parse::<u32>().ok())
        .collect()
}

pub fn parse_rtx(data: &[u8]) -> RtxMissionInfo {
    let text = decode_cp437(data);
    let mut comment_title = None;
    let mut map_number = None;
    let mut map_bobs = None;
    let mut sections = Vec::new();
    let mut commands_count = 0usize;
    let mut mentions_harbor = false;
    let mut add_building_locks = Vec::new();
    let mut raw_directives_sample = Vec::new();
    let mut parsed_commands = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            if comment_title.is_none() && !rest.trim().starts_with("---") && !rest.trim().is_empty()
            {
                comment_title = Some(rest.trim().to_string());
            }
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            sections.push(trimmed.to_string());
            continue;
        }
        if trimmed.starts_with('!') {
            commands_count += 1;
            if raw_directives_sample.len() < 12 {
                raw_directives_sample.push(trimmed.to_string());
            }
            let upper = trimmed.to_ascii_uppercase();
            let nums = parse_nums(trimmed);

            if upper.contains("HARBOR") || upper.contains("HAFEN") {
                mentions_harbor = true;
                parsed_commands.push(RtxCommand::SetHarborAllowed { allowed: true });
            }
            if upper.starts_with("!GLOBAL_SET_MAPBOBS") {
                if let Some(&n) = nums.first() {
                    map_bobs = Some(n);
                    parsed_commands.push(RtxCommand::SetMapBobs { bobs_id: n });
                }
            } else if upper.starts_with("!GLOBAL_SET_MAP") {
                if let Some(&n) = nums.first() {
                    map_number = Some(n);
                    parsed_commands.push(RtxCommand::SetMap { map_number: n });
                }
            } else if upper.starts_with("!ADD_ANIMAL") && nums.len() >= 3 {
                parsed_commands.push(RtxCommand::AddAnimal {
                    x: nums[0] as u16,
                    y: nums[1] as u16,
                    species_id: nums[2] as u8,
                });
            } else if upper.starts_with("!ADD_WARE") && nums.len() >= 3 {
                parsed_commands.push(RtxCommand::AddWare {
                    player: nums[0] as u8,
                    ware_id: nums[1] as u16,
                    amount: nums[2] as u16,
                });
            } else if upper.starts_with("!ADD_PEOPLE") && nums.len() >= 3 {
                parsed_commands.push(RtxCommand::AddPeople {
                    player: nums[0] as u8,
                    worker_id: nums[1] as u16,
                    amount: nums[2] as u16,
                });
            } else if upper.contains("ENABLE_HOUSE") {
                add_building_locks.push(trimmed.to_string());
                if let Some(&h) = nums.first() {
                    parsed_commands.push(RtxCommand::EnableHouse { house_id: h as u16 });
                }
            } else if upper.contains("DISABLE_HOUSE") {
                add_building_locks.push(trimmed.to_string());
                if let Some(&h) = nums.first() {
                    parsed_commands.push(RtxCommand::DisableHouse { house_id: h as u16 });
                }
            } else if upper.contains("PORTAL") && nums.len() >= 2 {
                parsed_commands.push(RtxCommand::SetPortal {
                    x: nums[0] as u16,
                    y: nums[1] as u16,
                });
            } else if upper.contains("ALLIANCE") && nums.len() >= 2 {
                parsed_commands.push(RtxCommand::SetAlliance {
                    player_a: nums[0] as u8,
                    player_b: nums[1] as u8,
                });
            } else {
                parsed_commands.push(RtxCommand::Other {
                    directive: trimmed.to_string(),
                });
            }
        }
    }

    RtxMissionInfo {
        comment_title,
        map_number,
        map_bobs,
        sections,
        commands_count,
        mentions_harbor,
        add_building_locks,
        raw_directives_sample,
        parsed_commands,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_wld_roundtrip_encode_and_parse() {
        let bytes = build_synthetic_wld(16, 16, "Testkarte", (4, 5));
        let map = parse_wld(&bytes).unwrap();
        assert_eq!(map.title, "Testkarte");
        assert_eq!(map.width, 16);
        assert_eq!(map.height, 16);
        assert_eq!(map.start_points, vec![(4, 5)]);
        assert_eq!(map.harbor_spots, vec![(2, 0)]);
        assert_eq!(map.resources[1], 0x43);
        assert_eq!(map.animals[3], 1);

        let reencoded = encode_wld(&map).unwrap();
        let reparsed = parse_wld(&reencoded).unwrap();
        assert_eq!(reparsed.title, map.title);
        assert_eq!(reparsed.heights, map.heights);
        assert_eq!(reparsed.terrain_t1, map.terrain_t1);
        assert_eq!(reparsed.start_points, map.start_points);
    }

    #[test]
    fn corrupted_wld_fails_cleanly_without_panic() {
        assert!(matches!(
            parse_wld(b"SHORT"),
            Err(FormatError::Truncated { .. })
        ));
        let mut bad = build_synthetic_wld(8, 8, "Bad", (1, 1));
        bad[2348..2350].copy_from_slice(&5000u16.to_le_bytes());
        assert!(matches!(
            parse_wld(&bad),
            Err(FormatError::LimitExceeded(_))
        ));

        let mut trunc = build_synthetic_wld(8, 8, "Trunc", (1, 1));
        trunc.truncate(2400);
        assert!(matches!(
            parse_wld(&trunc),
            Err(FormatError::Truncated { .. })
        ));
    }

    #[test]
    fn ger_cp437_umlauts_and_malformed_offset_are_handled() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&0xFDE7u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&24u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&8u32.to_le_bytes());
        buf.extend_from_slice(&[
            b'H', b'o', b'l', b'z', b'f', 0x84, b'l', b'l', b'e', b'r', b'@', 0xE1, 0,
        ]);

        let tbl = parse_ger(&buf).unwrap();
        assert_eq!(tbl.entry_count, 2);
        assert_eq!(tbl.non_empty_count, 1);
        assert_eq!(tbl.entries[0], None);
        assert_eq!(tbl.entries[1].as_deref(), Some("Holzfäller\nß"));

        let mut bad = buf.clone();
        bad[14..18].copy_from_slice(&99999u32.to_le_bytes());
        assert!(matches!(
            parse_ger(&bad),
            Err(FormatError::InvalidOffset(_))
        ));
    }

    #[test]
    fn iff_lbm_byterun1_rle_decodes_exact_rgba_pixels() {
        // 4x2 Bild mit ByteRun1-Kompression (compression=1) und Transparentfarbe 0
        let mut iff = Vec::new();
        iff.extend_from_slice(b"FORM");
        iff.extend_from_slice(&0u32.to_be_bytes());
        iff.extend_from_slice(b"PBM ");
        // BMHD
        iff.extend_from_slice(b"BMHD");
        iff.extend_from_slice(&20u32.to_be_bytes());
        let mut bmhd = [0u8; 20];
        bmhd[0..2].copy_from_slice(&4u16.to_be_bytes());
        bmhd[2..4].copy_from_slice(&2u16.to_be_bytes());
        bmhd[8] = 8;
        bmhd[10] = 1; // ByteRun1!
        bmhd[12..14].copy_from_slice(&0u16.to_be_bytes());
        iff.extend_from_slice(&bmhd);
        // CMAP (2 Farben)
        iff.extend_from_slice(b"CMAP");
        iff.extend_from_slice(&6u32.to_be_bytes());
        iff.extend_from_slice(&[0, 0, 0, 200, 120, 60]);
        // BODY: -3 (0xFD = 4x Farbe 1), 3 (4 Literale: 0,1,0,1)
        iff.extend_from_slice(b"BODY");
        iff.extend_from_slice(&7u32.to_be_bytes());
        iff.extend_from_slice(&[0xFD, 1, 3, 0, 1, 0, 1, 0]);

        let img = decode_iff_lbm_rgba(&iff).unwrap();
        assert_eq!((img.width, img.height), (4, 2));
        assert_eq!(&img.rgba[0..4], &[200, 120, 60, 255]);
        assert_eq!(&img.rgba[16..20], &[0, 0, 0, 0]); // transparent!
        assert_eq!(&img.rgba[20..24], &[200, 120, 60, 255]);
    }

    #[test]
    fn sound_lst_separates_xmidi_and_pcm_entries() {
        let mut lst = Vec::new();
        lst.extend_from_slice(&0x4E20u16.to_le_bytes());
        lst.extend_from_slice(&2u32.to_le_bytes());
        // Slot 0: XMIDI
        lst.extend_from_slice(&1u16.to_le_bytes());
        lst.extend_from_slice(&1u16.to_le_bytes());
        lst.extend_from_slice(&8u32.to_le_bytes());
        lst.extend_from_slice(b"FORMXMID");
        // Slot 1: PCM8
        lst.extend_from_slice(&1u16.to_le_bytes());
        lst.extend_from_slice(&1u16.to_le_bytes());
        lst.extend_from_slice(&4u32.to_le_bytes());
        lst.extend_from_slice(&[0x80, 0x90, 0x70, 0x80]);

        let sounds = decode_sound_lst(&lst).unwrap();
        assert_eq!(sounds.len(), 2);
        assert_eq!(sounds[0].kind, SoundPayloadKind::Xmidi);
        assert_eq!(sounds[1].kind, SoundPayloadKind::Pcm8Unsigned11k);
    }

    #[test]
    fn rtx_parser_extracts_script_ast_commands() {
        let raw = b"# Insel der H\x81gel\r\n[GLOBAL_MAP_SETTINGS]\r\n!GLOBAL_SET_MAP 204\r\n!GLOBAL_SET_MAPBOBS 1\r\n[MAPCOMMANDS]\r\n!ADD_ANIMAL 10, 12, 1\r\n!ADD_WARE 0, 3, 20\r\n";
        let info = parse_rtx(raw);
        assert_eq!(info.comment_title.as_deref(), Some("Insel der Hügel"));
        assert_eq!(info.map_number, Some(204));
        assert!(info.parsed_commands.contains(&RtxCommand::AddAnimal {
            x: 10,
            y: 12,
            species_id: 1
        }));
        assert!(info.parsed_commands.contains(&RtxCommand::AddWare {
            player: 0,
            ware_id: 3,
            amount: 20
        }));
    }
}
