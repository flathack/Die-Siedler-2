//! Vollstaendiger `.BOB`-Figuren- & Overlay-Linktabellen-Decoder (`CARRIER.BOB`, `JOBS.BOB`)
//! sowie benannte Richtungs- und Animationsaufloesung fuer `BOAT.LST` (Issue #29).

use crate::bitmap::{DecodedArchivePayload, decode_lst, decode_player_bitmap_rows};
use crate::palette::{
    DecodedRgbaImage, MAX_IMAGE_DIM, PlayerColorPreset, default_s2_fallback_palette,
};
use crate::{FormatError, MAX_BLOCK_BYTES};
use serde::{Deserialize, Serialize};

/// Maximal erlaubte Anzahl Overlays oder Link-Eintraege in einer `.BOB`-Datei.
pub const MAX_BOB_OVERLAYS: usize = 4096;
pub const MAX_BOB_LINKS: usize = 16_384;
/// Standard-Anzahl der Koerper-Basisframes in Siedler 2 (2 Staturen × 6 Richtungen × 8 Schritte).
pub const BOB_BODY_FRAME_COUNT: usize = 96;
/// Standardbreite der Koerper-Sprites in `.BOB`.
pub const BOB_BODY_WIDTH: u16 = 32;

/// Die 6 kanonischen Bewegungsrichtungen einer Siedler-2-Figur auf dem Hex-Gitter.
pub const DIRECTION_NAMES: [&str; 6] =
    ["West", "Nordwest", "Nordost", "Ost", "Suedost", "Suedwest"];

/// Benannte Gruppen fuer `CARRIER.BOB` (getragene Waren / Leerlauf).
pub const CARRIER_WARE_GROUPS: [&str; 32] = [
    "Unbeladen",
    "Bier",
    "Zange",
    "Hammer",
    "Axt",
    "Saege",
    "Spitzhacke",
    "Schaufel",
    "Schmelztiegel",
    "Angel",
    "Sense",
    "Wasser",
    "Holz",
    "Bretter",
    "Steine",
    "Getreide",
    "Muenze",
    "Kohle",
    "Eisenerz",
    "Gold",
    "Eisen",
    "Fisch",
    "Brot",
    "Mehl",
    "Fleisch",
    "Boot",
    "Bogen",
    "Schwert",
    "Schild",
    "Wein",
    "Sonderware_30",
    "Sonderware_31",
];

/// Benannte Berufsgruppen fuer `JOBS.BOB`.
pub const JOBS_ROLE_GROUPS: [&str; 26] = [
    "Helfer",
    "Bauarbeiter",
    "Planierer",
    "Holzfaeller",
    "Foerster",
    "Steinmetz",
    "Fischer",
    "Jaeger",
    "Schreiner",
    "Bauer",
    "Baecker",
    "Metzger",
    "Bergmann",
    "Brauer",
    "Schweinezuechter",
    "Eselzuechter",
    "Eisenschmelzer",
    "Muenzer",
    "Waffenschmied",
    "Schlosser",
    "Schiffsbauer",
    "Geologe",
    "Spaeher",
    "Soldat_Gefreiter",
    "Soldat_Offizier",
    "Soldat_General",
];

fn read_u16_le(data: &[u8], off: usize) -> Result<u16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

/// Einzelnes Koerper- oder Overlay-Sprite in einer `.BOB`-Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BobSpriteFrame {
    pub index: usize,
    pub marker: u16,
    pub ny: i16,
    pub image: DecodedRgbaImage,
}

/// Aufgeloester Eintrag aus der `.BOB`-Linktabelle mit benannter Gruppe, Statur, Richtung und Schritt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BobNamedAnimationFrame {
    pub link_index: usize,
    pub group_id: usize,
    pub group_name: String,
    pub fat_body: bool,
    pub direction_index: u8,
    pub direction_name: String,
    pub anim_step: u8,
    pub body_frame_index: usize,
    pub overlay_frame_index: Option<usize>,
    pub overlay_ny: i16,
    pub composite: DecodedRgbaImage,
}

/// Vollstaendig dekodiertes `.BOB`-Archiv (`CARRIER.BOB` oder `JOBS.BOB`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedBobArchive {
    pub signature: u16,
    pub archive_kind: String,
    pub body_frames: Vec<BobSpriteFrame>,
    pub overlay_frames: Vec<BobSpriteFrame>,
    pub raw_links: Vec<u16>,
    pub named_frames: Vec<BobNamedAnimationFrame>,
    pub warnings: Vec<String>,
}

/// Dekodiert einen einzelnen 0x01F5-Block (32px breiter Koerper oder Overlay im Player-Bitmap-Format).
fn decode_bob_picture_block(
    data: &[u8],
    offset: usize,
    expected_width: u16,
    nx: i16,
    ny: i16,
    palette: &[[u8; 3]],
    player_color: PlayerColorPreset,
) -> Result<(DecodedRgbaImage, usize), FormatError> {
    if offset.saturating_add(4) > data.len() {
        return Err(FormatError::Truncated {
            expected: offset.saturating_add(4),
            actual: data.len(),
        });
    }
    let marker = read_u16_le(data, offset)?;
    if marker != 0x01F5 && marker != 0x01F4 {
        return Err(FormatError::MalformedStructure(format!(
            "Erwartet BOB-Bildmarker 0x01F5/0x01F4 bei Offset {offset}, gefunden 0x{marker:04x}"
        )));
    }
    let height = read_u16_le(data, offset + 2)?;
    if height > MAX_IMAGE_DIM {
        return Err(FormatError::LimitExceeded(format!(
            "BOB-Sprite-Hoehe {height} ueberschreitet Limit {MAX_IMAGE_DIM}"
        )));
    }
    let body_start = offset + 4;
    if height == 0 {
        return Ok((DecodedRgbaImage::empty(nx, ny), body_start));
    }

    let table_len = (height as usize).saturating_mul(2);
    if body_start.saturating_add(table_len) > data.len() {
        return Err(FormatError::Truncated {
            expected: body_start.saturating_add(table_len),
            actual: data.len(),
        });
    }

    // Bestimme die exakte Laenge dieses Sprites durch Ablaufen der letzten Zeile (bis 0xFF)
    // bzw. anhand des maximalen Row-Starts.
    let mut max_end = table_len;
    for row in 0..height as usize {
        let start = read_u16_le(data, body_start + row * 2)? as usize;
        let abs_start = body_start.saturating_add(start);
        if abs_start >= data.len() {
            return Err(FormatError::InvalidOffset(format!(
                "BOB-Zeilenstart {start} liegt ausserhalb der Datei"
            )));
        }
        // Zeile bis 0xFF ablaufen (mit Schutzlimit)
        let mut p = abs_start;
        let mut x = 0usize;
        let mut steps = 0usize;
        while p < data.len() && x < expected_width as usize && steps < 256 {
            steps += 1;
            let shift = data[p];
            p += 1;
            if shift == 0xFF {
                break;
            }
            if shift < 0x40 {
                x = x.saturating_add(shift as usize);
            } else if shift < 0x80 {
                let count = (shift - 0x40) as usize;
                p = p.saturating_add(count).min(data.len());
                x = x.saturating_add(count);
            } else if shift < 0xC0 {
                let count = (shift - 0x80) as usize;
                p = p.saturating_add(count).min(data.len());
                x = x.saturating_add(count);
            } else {
                let count = (shift - 0xC0) as usize;
                p = p.saturating_add(1).min(data.len());
                x = x.saturating_add(count);
            }
        }
        let rel_end = p.saturating_sub(body_start);
        if rel_end > max_end {
            max_end = rel_end;
        }
    }

    if max_end > MAX_BLOCK_BYTES {
        return Err(FormatError::LimitExceeded(format!(
            "BOB-Sprite-Groesse {max_end} ueberschreitet Limit"
        )));
    }
    let slice_end = body_start.saturating_add(max_end).min(data.len());
    let payload = &data[body_start..slice_end];
    let img = decode_player_bitmap_rows(
        payload,
        expected_width,
        height,
        nx,
        ny,
        palette,
        player_color,
    )?;
    Ok((img, slice_end))
}

/// Kombiniert ein Koerper-Basisframe mit einem optionalen Overlay-Frame unter Beruecksichtigung
/// der Ankerpunkte `(nx, ny)` in ein gemeinsames RGBA-Frame.
pub fn compose_bob_frame(
    body: &DecodedRgbaImage,
    overlay: Option<&DecodedRgbaImage>,
    overlay_ny_override: Option<i16>,
) -> DecodedRgbaImage {
    let Some(ov) = overlay else {
        return body.clone();
    };
    if ov.width == 0 || ov.height == 0 {
        return body.clone();
    }
    if body.width == 0 || body.height == 0 {
        return ov.clone();
    }

    let ov_ny = overlay_ny_override.unwrap_or(ov.ny);
    let min_x = (-body.nx).min(-ov.nx);
    let min_y = (-body.ny).min(-ov_ny);
    let max_x = (body.width as i16 - body.nx).max(ov.width as i16 - ov.nx);
    let max_y = (body.height as i16 - body.ny).max(ov.height as i16 - ov_ny);

    let out_w = (max_x - min_x).clamp(1, MAX_IMAGE_DIM as i16) as u16;
    let out_h = (max_y - min_y).clamp(1, MAX_IMAGE_DIM as i16) as u16;
    let mut out = DecodedRgbaImage::new_transparent(out_w, out_h, -min_x, -min_y);
    out.has_player_color = body.has_player_color || ov.has_player_color;

    let body_ox = (-body.nx - min_x) as usize;
    let body_oy = (-body.ny - min_y) as usize;
    for y in 0..body.height as usize {
        for x in 0..body.width as usize {
            if let Some(px) = body.get_pixel(x, y)
                && px[3] > 0
            {
                out.set_pixel(body_ox + x, body_oy + y, px);
            }
        }
    }

    let ov_ox = (-ov.nx - min_x) as usize;
    let ov_oy = (-ov_ny - min_y) as usize;
    for y in 0..ov.height as usize {
        for x in 0..ov.width as usize {
            if let Some(px) = ov.get_pixel(x, y)
                && px[3] > 0
            {
                out.set_pixel(ov_ox + x, ov_oy + y, px);
            }
        }
    }
    out
}

fn group_name_for_bob(archive_kind: &str, group_id: usize) -> String {
    let upper = archive_kind.to_ascii_uppercase();
    if upper.contains("CARRIER") {
        CARRIER_WARE_GROUPS
            .get(group_id)
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| format!("Traeger_Gruppe_{group_id}"))
    } else if upper.contains("JOBS") {
        JOBS_ROLE_GROUPS
            .get(group_id)
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| format!("Beruf_Gruppe_{group_id}"))
    } else {
        format!("Gruppe_{group_id}")
    }
}

/// Dekodiert eine Siedler-2-`.BOB`-Datei (`CARRIER.BOB`, `JOBS.BOB`) vollstaendig in
/// Koerper-Sprites, Overlay-Sprites, Linktabelle und benannte Richtungs-/Animationsframes.
///
/// Erwartete Struktur:
/// 1. Signatur `0x01F6` (u16 LE)
/// 2. Koerper-Bilder: bis zu 96 Bloecke mit Marker `0x01F5` (oder `item_count`-gesteuert)
/// 3. Overlay-Anzahl (`u16 LE`) + Overlays (`0x01F5`/`0x01F4` + Hoehe + Zeilen)
/// 4. Optional `ny`-Tabelle fuer Overlays + Linktabelle (`0x01F4` / `link_count: u16` + `u16`-Indizes)
pub fn decode_bob(
    data: &[u8],
    archive_name_hint: &str,
    palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<DecodedBobArchive, FormatError> {
    if data.len() < 4 {
        return Err(FormatError::Truncated {
            expected: 4,
            actual: data.len(),
        });
    }
    let signature = read_u16_le(data, 0)?;
    if signature != 0x01F6 {
        return Err(FormatError::InvalidSignature(format!(
            "Erwartet BOB-Signatur 0x01F6, gefunden 0x{signature:04x}"
        )));
    }

    let fallback;
    let pal = match palette {
        Some(p) if !p.is_empty() => p,
        _ => {
            fallback = default_s2_fallback_palette();
            &fallback
        }
    };

    let mut pos = 2usize;
    let mut body_frames = Vec::new();
    let mut overlay_frames = Vec::new();
    let mut raw_links = Vec::new();
    let mut warnings = Vec::new();

    // 1. Koerper-Basisframes lesen (bis zu 96 aufeinanderfolgende 0x01F5-Bloecke)
    while body_frames.len() < BOB_BODY_FRAME_COUNT && pos + 4 <= data.len() {
        let marker = read_u16_le(data, pos)?;
        if marker != 0x01F5 {
            break;
        }
        let idx = body_frames.len();
        let (img, next_pos) =
            decode_bob_picture_block(data, pos, BOB_BODY_WIDTH, 16, 24, pal, player_color)?;
        body_frames.push(BobSpriteFrame {
            index: idx,
            marker,
            ny: 24,
            image: img,
        });
        pos = next_pos;
    }

    // 2. Link- & Overlay-Sektionen nach den Koerperframes parsen
    // In Siedler-2-.BOB folgen entweder:
    //   a) 0x01F4 + overlay_count (u16) + Overlays (0x01F5) + link_count (u16) + Links (u16)
    //   b) overlay_count (u16) + Overlays (0x01F5) + ny-Tabelle + 0x01F4 + link_count (u16) + Links (u16)
    let mut overlay_nys: Vec<i16> = Vec::new();
    let mut section_guard = 0usize;
    while pos + 2 <= data.len() && section_guard < 32 {
        section_guard += 1;
        let tag = read_u16_le(data, pos)?;
        if tag == 0x01F4 {
            // Linktabellen-Sektion: 0x01F4 + link_count (u16) + link_count * (overlay_idx: u16)
            if pos + 4 > data.len() {
                warnings.push("Abgeschnittener Linktabellen-Kopf nach 0x01F4".into());
                break;
            }
            let link_count = read_u16_le(data, pos + 2)? as usize;
            if link_count > MAX_BOB_LINKS {
                return Err(FormatError::LimitExceeded(format!(
                    "BOB-Linkanzahl {link_count} ueberschreitet Limit {MAX_BOB_LINKS}"
                )));
            }
            pos += 4;
            let needed = link_count.saturating_mul(2);
            if pos.saturating_add(needed) > data.len() {
                warnings.push(format!(
                    "Abgeschnittene Linktabelle ({link_count} Eintraege erwartet)"
                ));
                let avail = (data.len() - pos) / 2;
                for _ in 0..avail {
                    raw_links.push(read_u16_le(data, pos)?);
                    pos += 2;
                }
                break;
            }
            for _ in 0..link_count {
                raw_links.push(read_u16_le(data, pos)?);
                pos += 2;
            }
        } else if tag == 0x01F5 {
            // Einzelnes Overlay-Bild direkt im Strom
            if overlay_frames.len() >= MAX_BOB_OVERLAYS {
                return Err(FormatError::LimitExceeded(format!(
                    "BOB-Overlay-Anzahl ueberschreitet Limit {MAX_BOB_OVERLAYS}"
                )));
            }
            let idx = overlay_frames.len();
            let ny = overlay_nys.get(idx).copied().unwrap_or(24);
            let (img, next_pos) =
                decode_bob_picture_block(data, pos, BOB_BODY_WIDTH, 16, ny, pal, player_color)?;
            overlay_frames.push(BobSpriteFrame {
                index: idx,
                marker: tag,
                ny,
                image: img,
            });
            pos = next_pos;
        } else {
            // Pruefe ob `tag` eine Overlay-Anzahl vor einer 0x01F5-Sequenz ist
            let count = tag as usize;
            if count > 0
                && count <= MAX_BOB_OVERLAYS
                && pos + 4 <= data.len()
                && read_u16_le(data, pos + 2)? == 0x01F5
            {
                pos += 2;
                for _ in 0..count {
                    if pos + 4 > data.len() || read_u16_le(data, pos)? != 0x01F5 {
                        warnings.push("Overlay-Sequenz endete vor angegebener Anzahl".into());
                        break;
                    }
                    let idx = overlay_frames.len();
                    let (img, next_pos) = decode_bob_picture_block(
                        data,
                        pos,
                        BOB_BODY_WIDTH,
                        16,
                        24,
                        pal,
                        player_color,
                    )?;
                    overlay_frames.push(BobSpriteFrame {
                        index: idx,
                        marker: 0x01F5,
                        ny: 24,
                        image: img,
                    });
                    pos = next_pos;
                }
                // Optionale ny-Tabelle (count Bytes) direkt hinter den Overlays, falls danach 0x01F4 folgt
                if pos.saturating_add(count) + 2 <= data.len()
                    && read_u16_le(data, pos + count)? == 0x01F4
                {
                    overlay_nys = data[pos..pos + count].iter().map(|&b| b as i16).collect();
                    for (ov, &ny) in overlay_frames.iter_mut().zip(overlay_nys.iter()) {
                        ov.ny = ny;
                        ov.image.ny = ny;
                    }
                    pos += count;
                }
            } else {
                // Unbekannter Rest am Dateiende sauber vermerken und abbrechen
                if pos < data.len() {
                    warnings.push(format!(
                        "Unbekannter Abschnitt 0x{tag:04x} bei Offset {pos} ({} Bytes Rest)",
                        data.len() - pos
                    ));
                }
                break;
            }
        }
    }

    // 3. Linktabelle in benannte Richtungs- und Animationsframes aufloesen
    let archive_kind = if archive_name_hint.trim().is_empty() {
        "BOB".to_string()
    } else {
        archive_name_hint.to_string()
    };

    let mut named_frames = Vec::new();
    if !raw_links.is_empty() && !body_frames.is_empty() {
        // Jede Gruppe umfasst 6 Richtungen × 8 Animationsschritte = 48 Frames (oder 96 bei Schlank+Kraeftig)
        for (link_idx, &ov_raw) in raw_links.iter().enumerate() {
            let group_id = link_idx / 48;
            let in_group = link_idx % 48;
            let direction_index = (in_group / 8) as u8;
            let anim_step = (in_group % 8) as u8;
            let fat_body = body_frames.len() >= 96
                && (group_id % 2 == 1)
                && archive_kind.to_ascii_uppercase().contains("CARRIER");
            let body_base = if fat_body { 48 } else { 0 };
            let body_frame_index = (body_base + in_group) % body_frames.len();
            let overlay_frame_index =
                if ov_raw == 0xFFFF || (ov_raw as usize) >= overlay_frames.len() {
                    None
                } else {
                    Some(ov_raw as usize)
                };
            let overlay_ref = overlay_frame_index.and_then(|i| overlay_frames.get(i));
            let overlay_ny = overlay_ref.map_or(0, |ov| ov.ny);
            let composite = compose_bob_frame(
                &body_frames[body_frame_index].image,
                overlay_ref.map(|ov| &ov.image),
                overlay_ref.map(|ov| ov.ny),
            );
            named_frames.push(BobNamedAnimationFrame {
                link_index: link_idx,
                group_id,
                group_name: group_name_for_bob(&archive_kind, group_id),
                fat_body,
                direction_index,
                direction_name: DIRECTION_NAMES[direction_index as usize].to_string(),
                anim_step,
                body_frame_index,
                overlay_frame_index,
                overlay_ny,
                composite,
            });
        }
    } else if !body_frames.is_empty() {
        // Fallback ohne explizite Linktabelle: Koerperframes direkt nach Statur/Richtung/Schritt benennen
        for (idx, frame) in body_frames.iter().enumerate() {
            let fat_body = idx >= 48;
            let in_body = idx % 48;
            let direction_index = (in_body / 8) as u8;
            let anim_step = (in_body % 8) as u8;
            named_frames.push(BobNamedAnimationFrame {
                link_index: idx,
                group_id: usize::from(fat_body),
                group_name: if fat_body {
                    "Koerper_Kraeftig".into()
                } else {
                    "Koerper_Schlank".into()
                },
                fat_body,
                direction_index,
                direction_name: DIRECTION_NAMES[direction_index as usize].to_string(),
                anim_step,
                body_frame_index: idx,
                overlay_frame_index: None,
                overlay_ny: 0,
                composite: frame.image.clone(),
            });
        }
    }

    Ok(DecodedBobArchive {
        signature,
        archive_kind,
        body_frames,
        overlay_frames,
        raw_links,
        named_frames,
        warnings,
    })
}

/// Benannter Animationsframe aus `BOAT.LST` (6 Richtungen × 8 Ruder-Schritte + Schatten).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedBoatFrame {
    pub entry_index: usize,
    pub direction_index: u8,
    pub direction_name: String,
    pub anim_step: u8,
    pub is_shadow: bool,
    pub label: String,
    pub image: DecodedRgbaImage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedBoatArchive {
    pub frames: Vec<DecodedBoatFrame>,
    pub warnings: Vec<String>,
}

/// Dekodiert `BOAT.LST` in benannte Richtungs- und Ruder-Animationsframes (inkl. Schatten).
pub fn decode_boat_lst(
    data: &[u8],
    palette: Option<&[[u8; 3]]>,
    player_color: PlayerColorPreset,
) -> Result<DecodedBoatArchive, FormatError> {
    let archive = decode_lst(data, palette, player_color)?;
    let mut frames = Vec::new();
    let mut sprite_seq = 0usize;
    let mut shadow_seq = 0usize;

    for entry in archive.entries {
        match entry.payload {
            DecodedArchivePayload::PlayerBitmap { image }
            | DecodedArchivePayload::RleBitmap { image }
            | DecodedArchivePayload::RawBitmap { image } => {
                let dir = ((sprite_seq / 8) % 6) as u8;
                let step = (sprite_seq % 8) as u8;
                let dir_name = DIRECTION_NAMES[dir as usize];
                frames.push(DecodedBoatFrame {
                    entry_index: entry.index,
                    direction_index: dir,
                    direction_name: dir_name.to_string(),
                    anim_step: step,
                    is_shadow: false,
                    label: format!("Boot {dir_name} · Schritt {}", step + 1),
                    image,
                });
                sprite_seq += 1;
            }
            DecodedArchivePayload::ShadowBitmap { image } => {
                let dir = ((shadow_seq / 8) % 6) as u8;
                let step = (shadow_seq % 8) as u8;
                let dir_name = DIRECTION_NAMES[dir as usize];
                frames.push(DecodedBoatFrame {
                    entry_index: entry.index,
                    direction_index: dir,
                    direction_name: dir_name.to_string(),
                    anim_step: step,
                    is_shadow: true,
                    label: format!("Boot-Schatten {dir_name} · Schritt {}", step + 1),
                    image,
                });
                shadow_seq += 1;
            }
            _ => {}
        }
    }

    Ok(DecodedBoatArchive {
        frames,
        warnings: archive.warnings,
    })
}
