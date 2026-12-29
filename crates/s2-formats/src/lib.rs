//! Sichere, speicherbegrenzte Parser & Dekoder fuer Siedler-2-Dateiformate (Issues #6, #7, #23, #29).
//!
//! Alle Parser arbeiten ausschliesslich auf `&[u8]`, erzwingen harte Speichergrenzen,
//! vermeiden Panics/Endlosschleifen bei beschaedigten Dateien und liefern nachvollziehbare
//! Pruefberichte sowie fertig dekodierte RGBA-Bilder, Schriftarten, Animationen und Audiospuren.

pub mod audio;
pub mod bitmap;
pub mod bob;
pub mod iff;
pub mod palette;

pub use audio::{
    AudioFormatKind, DecodedAudioTrack, DecodedSoundArchive, MAX_SINGLE_SOUND_BYTES,
    MAX_SOUND_ENTRIES, MAX_TOTAL_AUDIO_BYTES, decode_audio_payload, decode_sound_lst,
    wrap_pcm_u8_as_wav,
};
pub use bitmap::{
    DecodedArchive, DecodedArchiveEntry, DecodedArchivePayload, DecodedFont, DecodedFontGlyph,
    MAX_FONT_GLYPHS, decode_bitmap_player, decode_bitmap_raw, decode_bitmap_rle,
    decode_bitmap_shadow, decode_bob_type_item, decode_font, decode_idx_dat, decode_lst,
    decode_palette_item,
};
pub use bob::{
    BOB_BODY_FRAME_COUNT, BOB_BODY_WIDTH, BobNamedAnimationFrame, BobSpriteFrame,
    CARRIER_WARE_GROUPS, DIRECTION_NAMES, DecodedBoatArchive, DecodedBoatFrame, DecodedBobArchive,
    JOBS_ROLE_GROUPS, MAX_BOB_LINKS, MAX_BOB_OVERLAYS, compose_bob_frame, decode_boat_lst,
    decode_bob,
};
pub use iff::{DecodedIffImage, IffDecodeOptions, decode_iff_lbm, decompress_byterun1_row};
pub use palette::{
    DecodedRgbaImage, MAX_IMAGE_DIM, MAX_IMAGE_PIXELS, PlayerColorPreset,
    default_s2_fallback_palette, lookup_palette_rgb, render_palette_swatch,
};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Maximale erlaubte Kartendimension (Siedler 2 unterstuetzt bis 256x256, Puffer bis 512x512).
pub const MAX_MAP_DIM: u16 = 512;
/// Maximale erlaubte Eintragszahl in Archiven (Schutz gegen Speicherueberlauf).
pub const MAX_ARCHIVE_ENTRIES: usize = 65_536;
/// Maximale Groesse eines einzelnen Blocks (16 MiB).
pub const MAX_BLOCK_BYTES: usize = 16 * 1024 * 1024;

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
// 1. WLD / SWD Kartenparser (Issue #6)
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

    // Suche den 0x2711-Kartenblock-Header im erwarteten Bereich (Standard 2342, gelegentlich +2 Offset wie in AKARTE08).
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

    // Die massgebliche Kartengroesse steht direkt hinter 0x2711 (Header-Feld 30..34 ist bei manchen Kampagnenkarten ueberschrieben).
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

    // Blockbereich startet direkt hinter dem 10-Byte-0x2711-Header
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
        // Bekannte Originaldatei-Abweichung (z. B. AKARTE08.WLD): Block 0 startet bei +2, Block 1 wieder ausgerichtet (-2).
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

    // Falls HQ-Startpunkte im Header leer sind, ergaenzend aus Objekt-Ebene (0x80) suchen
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

    // Hafenplaetze aus Bit 6 (0x40) von Textur 1 erkennen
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

/// Erzeugt eine gueltige synthetische WLD-Bytefolge fuer Unit-Tests (ohne Originaldaten!).
pub fn build_synthetic_wld(width: u16, height: u16, title: &str, start: (u16, u16)) -> Vec<u8> {
    let mut buf = vec![0u8; 2352];
    buf[0..10].copy_from_slice(b"WORLD_V1.0");
    let tbytes = title.as_bytes();
    let tlen = tbytes.len().min(19);
    buf[10..10 + tlen].copy_from_slice(&tbytes[..tlen]);
    buf[30..32].copy_from_slice(&width.to_le_bytes());
    buf[32..34].copy_from_slice(&height.to_le_bytes());
    buf[34] = 0; // Greenland
    buf[35] = 2;
    buf[36..44].copy_from_slice(b"TestAuth");
    for s in 0..7 {
        let (hx, hy) = if s == 0 { start } else { (0xFFFF, 0xFFFF) };
        buf[56 + s * 2..58 + s * 2].copy_from_slice(&hx.to_le_bytes());
        buf[70 + s * 2..72 + s * 2].copy_from_slice(&hy.to_le_bytes());
    }
    buf[2342..2344].copy_from_slice(&0x2711u16.to_le_bytes());
    buf[2348..2350].copy_from_slice(&width.to_le_bytes());
    buf[2350..2352].copy_from_slice(&height.to_le_bytes());

    let n = (width as usize) * (height as usize);
    for layer in 0..14 {
        buf.extend_from_slice(&0x2710u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&width.to_le_bytes());
        buf.extend_from_slice(&height.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&(n as u32).to_le_bytes());
        let mut block = vec![0u8; n];
        if layer == 0 {
            block.fill(10);
        } else if layer == 1 {
            block.fill(0x08); // Wiese
            if n > 2 {
                block[2] = 0x48; // Hafenbit gesetzt
            }
        } else if layer == 11 && n > 1 {
            block[1] = 0x43; // Kohle
        }
        buf.extend_from_slice(&block);
    }
    buf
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

/// Liest eine `.GER`/`.ENG`-Datei ein: unterstuetzt sowohl die binaere Offset-Tabelle (`0xFDE7`)
/// als auch Klartext-CP437-Dateien (z. B. Credits in `DATA/TXT2`) und weist die Variante aus.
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

    // Klartext-Variante (CP437 mit optionalem DOS-EOF 0x1A)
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
// 3. IDX / DAT Archiv-Inspektor (Issue #7)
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

/// Liest eine `.IDX`-Indexdatei und prueft alle Verweise optional gegen die Groesse der `.DAT`-Datei.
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

    // Geschaetzte Groessen anhand sortierter Offsets berechnen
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

// ============================================================================
// 4. LST Archiv-Inspektor (Issue #7)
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

/// Untersucht eine `.LST`-Datei (`0x4E20`) ohne Panics oder Endlosschleifen.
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
                // Sound / XMIDI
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
                // RLE / Player / Shadow Bitmap: nx(i16), ny(i16), unk(4), w(u16), h(u16), unk2(2), len(u32)
                if pos + 16 > data.len() {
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
                // Schriftart (FNT / Typ 3): dx(u8), dy(u8) + 224 Glyphen-Slots
                match decode_font(data, pos, None, PlayerColorPreset::Blue) {
                    Ok((font, next_pos)) => {
                        let len = next_pos.saturating_sub(pos);
                        pos = next_pos;
                        Ok((
                            "schriftart".into(),
                            len,
                            None,
                            Some((font.dx as u16, font.dy as u16)),
                        ))
                    }
                    Err(e) => Err(format!("Fehler beim Lesen von Schriftart (Typ 3): {e}")),
                }
            }
            5 => {
                // Palette: u16 count + count * 3 RGB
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
                // Raw Bitmap: u16 format + u32 len + bytes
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

// ============================================================================
// 5. IFF LBM / BBM Bild- & Palettenparser (Issue #7)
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

/// Parst IFF-`FORM` Dateien (`.LBM` Texturen und `.BBM` Paletten).
pub fn parse_iff_lbm(data: &[u8]) -> Result<IffLbmInfo, FormatError> {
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
    let mut chunks = Vec::new();

    // Harte Iterationsgrenze verhindert Endlosschleifen bei manipulierten Chunks.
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
            }
            _ => {}
        }

        // IFF-Chunks sind auf gerade Bytegrenzen ausgerichtet
        pos += clen + (clen & 1);
    }

    Ok(IffLbmInfo {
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
    })
}

// ============================================================================
// 6. BOB Figuren-/Animationsarchiv-Inspektor (Issue #7)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BobArchiveInfo {
    pub signature: u16,
    pub item_header_tag: u16,
    pub size_bytes: usize,
    pub body_picture_markers: usize,
    pub link_table_entries_detected: usize,
    pub notes: Vec<String>,
}

/// Untersucht eine `.BOB`-Datei (z. B. `CARRIER.BOB`, `JOBS.BOB`).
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
    // Zaehle 0x01F5-Einzelbild-Marker im gesamten Archiv (ohne Ueberlauf/Endlosschleife)
    let body_picture_markers = data
        .windows(2)
        .filter(|w| w[0] == 0xF5 && w[1] == 0x01)
        .count();
    let link_markers = data
        .windows(2)
        .filter(|w| w[0] == 0xF4 && w[1] == 0x01)
        .count();

    Ok(BobArchiveInfo {
        signature,
        item_header_tag,
        size_bytes: data.len(),
        body_picture_markers,
        link_table_entries_detected: link_markers,
        notes: vec![
            "BOB-Signatur 0x01F6 bestaetigt; Koerper-Overlays (0x01F5) und Link-Sektionen (0x01F4) erfasst."
                .into(),
            "Fuer die eigene HD-Darstellung werden die Original-Sprites nicht kopiert, sondern eigene HD-Animationen verwendet."
                .into(),
        ],
    })
}

// ============================================================================
// 7. RTX Missions-/Szenariokonfiguration (Issues #7 & #23)
// ============================================================================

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
}

/// Parst eine `.RTX`-Datei (CP437) und extrahiert Kartenverweis, Befehle und Hafen-/Sperrhinweise.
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
            if upper.contains("HARBOR") || upper.contains("HAFEN") {
                mentions_harbor = true;
            }
            if upper.starts_with("!GLOBAL_SET_MAPBOBS") {
                if let Some(num) = trimmed
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    map_bobs = Some(num);
                }
            } else if upper.starts_with("!GLOBAL_SET_MAP")
                && let Some(num) = trimmed
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u32>().ok())
            {
                map_number = Some(num);
            }
            if upper.contains("ENABLE_HOUSE") || upper.contains("DISABLE_HOUSE") {
                add_building_locks.push(trimmed.to_string());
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_wld_parses_dimensions_starts_harbors_and_resources() {
        let bytes = build_synthetic_wld(16, 16, "Testkarte", (4, 5));
        let map = parse_wld(&bytes).unwrap();
        assert_eq!(map.title, "Testkarte");
        assert_eq!(map.width, 16);
        assert_eq!(map.height, 16);
        assert_eq!(map.start_points, vec![(4, 5)]);
        assert_eq!(map.harbor_spots, vec![(2, 0)]);
        assert_eq!(map.resources[1], 0x43);
        assert_eq!(map.layer_summaries.len(), 14);
    }

    #[test]
    fn corrupted_wld_fails_cleanly_without_panic() {
        assert!(matches!(
            parse_wld(b"SHORT"),
            Err(FormatError::Truncated { .. })
        ));
        let mut bad = build_synthetic_wld(8, 8, "Bad", (1, 1));
        // Uebergrosse Kartendimension im 0x2711-Header eintragen (5000 x 5000)
        bad[2348..2350].copy_from_slice(&5000u16.to_le_bytes());
        assert!(matches!(
            parse_wld(&bad),
            Err(FormatError::LimitExceeded(_))
        ));

        // Abgeschnittener Block
        let mut trunc = build_synthetic_wld(8, 8, "Trunc", (1, 1));
        trunc.truncate(2400);
        assert!(matches!(
            parse_wld(&trunc),
            Err(FormatError::Truncated { .. })
        ));
    }

    #[test]
    fn ger_cp437_umlauts_and_malformed_offset_are_handled() {
        // Synthetische GER-Datei mit 2 Eintraegen (1 leer, 1 mit CP437-Umlauten: ä=0x84, ö=0x94, ü=0x81, ß=0xE1)
        let mut buf = Vec::new();
        buf.extend_from_slice(&0xFDE7u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&24u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // leerer Eintrag
        buf.extend_from_slice(&8u32.to_le_bytes()); // Offset 8 nach Header-Ende (10+8 = 18)
        buf.extend_from_slice(&[
            b'H', b'o', b'l', b'z', b'f', 0x84, b'l', b'l', b'e', b'r', b'@', 0xE1, 0,
        ]);

        let tbl = parse_ger(&buf).unwrap();
        assert_eq!(tbl.entry_count, 2);
        assert_eq!(tbl.non_empty_count, 1);
        assert_eq!(tbl.entries[0], None);
        assert_eq!(tbl.entries[1].as_deref(), Some("Holzfäller\nß"));

        // Defekter Offset fuehrt zu Fehler statt Panic
        let mut bad = buf.clone();
        bad[14..18].copy_from_slice(&99999u32.to_le_bytes());
        assert!(matches!(
            parse_ger(&bad),
            Err(FormatError::InvalidOffset(_))
        ));
    }

    #[test]
    fn iff_lbm_palette_transparency_and_lst_are_parsed_safely() {
        // Synthetische IFF-PBM-Datei mit BMHD + CMAP (2 Farben) + BODY
        let mut iff = Vec::new();
        iff.extend_from_slice(b"FORM");
        iff.extend_from_slice(&0u32.to_be_bytes());
        iff.extend_from_slice(b"PBM ");
        // BMHD (20 Bytes)
        iff.extend_from_slice(b"BMHD");
        iff.extend_from_slice(&20u32.to_be_bytes());
        let mut bmhd = [0u8; 20];
        bmhd[0..2].copy_from_slice(&32u16.to_be_bytes());
        bmhd[2..4].copy_from_slice(&16u16.to_be_bytes());
        bmhd[8] = 8;
        bmhd[12..14].copy_from_slice(&255u16.to_be_bytes());
        iff.extend_from_slice(&bmhd);
        // CMAP (6 Bytes)
        iff.extend_from_slice(b"CMAP");
        iff.extend_from_slice(&6u32.to_be_bytes());
        iff.extend_from_slice(&[10, 20, 30, 240, 220, 180]);
        // BODY (4 Bytes)
        iff.extend_from_slice(b"BODY");
        iff.extend_from_slice(&4u32.to_be_bytes());
        iff.extend_from_slice(&[0, 1, 1, 0]);

        let info = parse_iff_lbm(&iff).unwrap();
        assert_eq!(info.width, 32);
        assert_eq!(info.height, 16);
        assert_eq!(info.transparent_color, 255);
        assert_eq!(info.palette_colors, 2);
        assert_eq!(info.palette_rgb[1], [240, 220, 180]);
        assert!(info.has_body);

        // Synthetische LST mit 1 leerem Slot und 1 Paletten-Slot
        let mut lst = Vec::new();
        lst.extend_from_slice(&0x4E20u16.to_le_bytes());
        lst.extend_from_slice(&2u32.to_le_bytes());
        lst.extend_from_slice(&0u16.to_le_bytes()); // leer
        lst.extend_from_slice(&1u16.to_le_bytes()); // benutzt
        lst.extend_from_slice(&5u16.to_le_bytes()); // Palette
        lst.extend_from_slice(&2u16.to_le_bytes()); // 2 Farben
        lst.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let summary = inspect_lst(&lst).unwrap();
        assert_eq!(summary.declared_count, 2);
        assert_eq!(summary.empty_slots, 1);
        assert_eq!(summary.used_entries, 1);
        assert_eq!(summary.entries[0].category, "palette");
    }

    #[test]
    fn rtx_parser_extracts_map_number_and_directives() {
        let raw = b"# Insel der H\x81gel\r\n[GLOBAL_MAP_SETTINGS]\r\n!GLOBAL_SET_MAP 204\r\n!GLOBAL_SET_MAPBOBS 1\r\n[MAPCOMMANDS]\r\n!ADD_ANIMAL 10, 10, 1\r\n";
        let info = parse_rtx(raw);
        assert_eq!(info.comment_title.as_deref(), Some("Insel der Hügel"));
        assert_eq!(info.map_number, Some(204));
        assert_eq!(info.map_bobs, Some(1));
        assert_eq!(info.commands_count, 3);
    }
}
