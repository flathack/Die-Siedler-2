//! WebAssembly-Schnittstelle fuer Browser-Simulation, lokalen Datenimport,
//! HD-Darstellung, Spielstaende, Editor und Splitscreen.

use s2_formats::{
    DecodedArchivePayload, DecodedRgbaImage, IffDecodeOptions, PlayerColorPreset, WldMap,
    decode_boat_lst, decode_bob, decode_font, decode_idx_dat, decode_iff_lbm, decode_lst,
    decode_sound_lst, inspect_bob, inspect_lst, parse_ger, parse_idx, parse_iff_lbm, parse_rtx,
    parse_wld, render_palette_swatch,
};
use s2_inventory::{InventoryInputEntry, analyze_entries};
use s2_render::{
    Camera2D, RenderBackendKind, audit_hd_asset_pack, build_render_frame, builtin_hd_asset_manifest,
};
use s2_sim::editor::{EditorBrush, MapEditor};
use s2_sim::map::{StartPoint, WorldMap};
use s2_sim::save::{deserialize_save, serialize_save};
use s2_sim::scenario::{FreePlayConfig, builtin_test_campaign};
use s2_sim::types::{
    LandscapeTheme, MapObject, PlayerCommand, PlayerId, ResourceDeposit, ResourceKind, Terrain,
    TileCoord,
};
use s2_sim::{Simulation, TickClock};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

/// Wandelt eine lokal importierte Siedler-2-WLD-Karte in das eigene `WorldMap`-Modell um (Issue #6).
pub fn convert_wld_to_world_map(wld: &WldMap, source_id: &str) -> WorldMap {
    let theme = match wld.landscape_id {
        1 => LandscapeTheme::Wasteland,
        2 => LandscapeTheme::Winter,
        _ => LandscapeTheme::Greenland,
    };
    let mut map = WorldMap::new(
        if wld.title.is_empty() {
            source_id.to_string()
        } else {
            wld.title.clone()
        },
        source_id.to_string(),
        wld.width,
        wld.height,
        theme,
    );

    let len = (wld.width as usize) * (wld.height as usize);
    for i in 0..len {
        let t1 = wld.terrain_t1[i] & 0x3F;
        let harbor_bit = (wld.terrain_t1[i] & 0x40) != 0;
        let terrain = match t1 {
            0x05 | 0x06 => Terrain::Water,
            0x04 => Terrain::Coast,
            0x01 | 0x0B | 0x0C | 0x0D => Terrain::Mountain,
            0x12 => Terrain::MountainMeadow,
            0x02 => Terrain::Snow,
            0x03 => Terrain::Swamp,
            0x07 | 0x0E => Terrain::Desert,
            0x10 => Terrain::Lava,
            0x00 => Terrain::Savannah,
            0x0F => Terrain::Steppe,
            _ => Terrain::Meadow,
        };

        let obj_type = wld.object_type[i];
        let obj_idx = wld.object_index[i];
        let object = if matches!(obj_type, 0xC4..=0xC6) {
            MapObject::Tree { stage: 3 }
        } else if matches!(obj_type, 0xCC | 0xCD) {
            MapObject::Stone {
                remaining: (obj_idx & 0x07).clamp(1, 6),
            }
        } else {
            MapObject::None
        };

        let res_byte = wld.resources[i];
        let resource = match res_byte {
            0x21 => Some(ResourceDeposit {
                kind: ResourceKind::Water,
                amount: 16,
                discovered: false,
            }),
            0x40..=0x47 => Some(ResourceDeposit {
                kind: ResourceKind::Coal,
                amount: (res_byte - 0x40 + 1) * 2,
                discovered: false,
            }),
            0x48..=0x4F => Some(ResourceDeposit {
                kind: ResourceKind::IronOre,
                amount: (res_byte - 0x48 + 1) * 2,
                discovered: false,
            }),
            0x50..=0x57 => Some(ResourceDeposit {
                kind: ResourceKind::GoldOre,
                amount: (res_byte - 0x50 + 1) * 2,
                discovered: false,
            }),
            0x58..=0x5F => Some(ResourceDeposit {
                kind: ResourceKind::Granite,
                amount: (res_byte - 0x58 + 1) * 2,
                discovered: false,
            }),
            0x87 => Some(ResourceDeposit {
                kind: ResourceKind::Fish,
                amount: 12,
                discovered: true,
            }),
            _ => None,
        };

        map.tiles[i].elevation = wld.heights[i];
        map.tiles[i].terrain = terrain;
        map.tiles[i].object = object;
        map.tiles[i].resource = resource;
        map.tiles[i].harbor_spot = harbor_bit;
    }

    map.start_points = wld
        .start_points
        .iter()
        .enumerate()
        .map(|(slot, &(x, y))| StartPoint {
            slot: slot as u8,
            coord: TileCoord::new(x, y),
        })
        .collect();
    map.recompute_all_build_sites();
    map
}

/// Deterministischer Referenzlauf fuer den Vergleich Nativ vs. Browser-WASM (Issue #4).
#[wasm_bindgen]
pub fn run_determinism_check(seed: u64, steps: u32) -> String {
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.seed = seed;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
    // Festes Eingabeprotokoll
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: s2_sim::types::BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        Some(5),
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: s2_sim::types::BuildingKind::Sawmill,
            at: TileCoord::new(13, 15),
        },
        Some(10),
    );
    sim.step_many(steps as u64);
    format!("{:016x}", sim.state_hash())
}

#[derive(Deserialize)]
struct BrowserInventoryItem {
    relative_path: String,
    size_bytes: u64,
    header_bytes: Vec<u8>,
}

/// Analysiert lokal im Browser ausgewaehlte Dateien ohne Netzwerkuebertragung (Issues #2 & #5).
#[wasm_bindgen]
pub fn analyze_local_files_json(items_json: &str) -> Result<String, JsValue> {
    let items: Vec<BrowserInventoryItem> = serde_json::from_str(items_json)
        .map_err(|e| JsValue::from_str(&format!("Ungueltige Dateiliste: {e}")))?;
    let inputs = items
        .into_iter()
        .map(|i| InventoryInputEntry {
            relative_path: i.relative_path,
            size_bytes: i.size_bytes,
            header_bytes: i.header_bytes,
        })
        .collect();
    let report = analyze_entries(inputs);
    serde_json::to_string(&report).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Inspiziert eine einzelne lokal gewaehlte Datei im Browser (WLD, GER, RTX, LST, BOB, LBM/BBM, IDX).
#[wasm_bindgen]
pub fn inspect_local_file(filename: &str, bytes: &[u8]) -> Result<String, JsValue> {
    let upper = filename.to_ascii_uppercase();
    let json = if upper.ends_with(".WLD") || upper.ends_with(".SWD") {
        let m = parse_wld(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&m)
    } else if upper.ends_with(".GER") || upper.ends_with(".ENG") {
        let t = parse_ger(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&t)
    } else if upper.ends_with(".RTX") {
        let r = parse_rtx(bytes);
        serde_json::to_string(&r)
    } else if upper.ends_with(".LST") {
        let l = inspect_lst(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&l)
    } else if upper.ends_with(".BOB") {
        let b = inspect_bob(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&b)
    } else if upper.ends_with(".LBM") || upper.ends_with(".BBM") {
        let i = parse_iff_lbm(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&i)
    } else if upper.ends_with(".IDX") {
        let i = parse_idx(bytes, None).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&i)
    } else {
        return Err(JsValue::from_str(
            "Nicht unterstuetzte Dateiendung fuer Inspektion",
        ));
    };
    json.map_err(|e| JsValue::from_str(&e.to_string()))
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn extract_palette_from_bytes(bytes: &[u8]) -> Option<Vec<[u8; 3]>> {
    if bytes.starts_with(b"FORM")
        && let Ok(iff) = parse_iff_lbm(bytes)
        && !iff.palette_rgb.is_empty()
    {
        return Some(iff.palette_rgb);
    }
    if bytes.len() >= 6
        && u16::from_le_bytes([bytes[0], bytes[1]]) == 0x4E20
        && let Ok(lst) = decode_lst(bytes, None, PlayerColorPreset::Blue)
    {
        for entry in lst.entries {
            if let DecodedArchivePayload::Palette { colors } = entry.payload
                && !colors.is_empty()
            {
                return Some(colors);
            }
        }
    }
    None
}

#[derive(Serialize)]
struct AssetPreviewTile {
    index: usize,
    label: String,
    kind: String,
    width: u16,
    height: u16,
    nx: i16,
    ny: i16,
    has_player_color: bool,
    rgba_base64: String,
    details: String,
}

#[derive(Serialize)]
struct AssetAudioPreview {
    index: usize,
    category: String,
    format: String,
    size_bytes: usize,
    sample_rate_hz: Option<u32>,
    channels: Option<u16>,
    bits_per_sample: Option<u16>,
    duration_ms: Option<u32>,
    midi_track_count: Option<u16>,
    midi_timbre_count: Option<usize>,
    playable_wav: bool,
    waveform_preview: Vec<u8>,
}

#[derive(Serialize)]
struct LocalAssetPreviewResponse {
    filename: String,
    format: String,
    summary: String,
    total_items: usize,
    images: Vec<AssetPreviewTile>,
    pcm_samples: Vec<AssetAudioPreview>,
    xmidi_sequences: Vec<AssetAudioPreview>,
    warnings: Vec<String>,
}

fn push_image_tile(
    out: &mut Vec<AssetPreviewTile>,
    max_previews: usize,
    index: usize,
    label: String,
    kind: &str,
    img: &DecodedRgbaImage,
    details: String,
) {
    if out.len() >= max_previews || img.width == 0 || img.height == 0 || img.rgba.is_empty() {
        return;
    }
    out.push(AssetPreviewTile {
        index,
        label,
        kind: kind.to_string(),
        width: img.width,
        height: img.height,
        nx: img.nx,
        ny: img.ny,
        has_player_color: img.has_player_color,
        rgba_base64: encode_base64(&img.rgba),
        details,
    });
}

fn audio_track_to_preview(
    track: &s2_formats::DecodedAudioTrack,
    category: &str,
) -> AssetAudioPreview {
    AssetAudioPreview {
        index: track.index,
        category: category.to_string(),
        format: format!("{:?}", track.format),
        size_bytes: track.size_bytes,
        sample_rate_hz: track.sample_rate_hz,
        channels: track.channels,
        bits_per_sample: track.bits_per_sample,
        duration_ms: track.duration_ms,
        midi_track_count: track.midi_track_count,
        midi_timbre_count: track.midi_timbre_count,
        playable_wav: track.format.is_pcm_sample(),
        waveform_preview: track.waveform_preview.clone(),
    }
}

/// Kernfunktion zum vollstaendigen lokalen Dekodieren einer Datei fuer den Browser-Inspektor (Issue #29).
pub fn decode_local_asset_preview_str(
    filename: &str,
    bytes: &[u8],
    palette_bytes: Option<&[u8]>,
    dat_bytes: Option<&[u8]>,
    player_color_name: &str,
    max_previews: usize,
) -> Result<String, String> {
    let upper = filename.to_ascii_uppercase();
    let max_items = max_previews.clamp(1, 256);
    let player_color = PlayerColorPreset::from_name(player_color_name);
    let ext_palette = palette_bytes.and_then(extract_palette_from_bytes);

    let mut resp = LocalAssetPreviewResponse {
        filename: filename.to_string(),
        format: "Unbekannt".into(),
        summary: String::new(),
        total_items: 0,
        images: Vec::new(),
        pcm_samples: Vec::new(),
        xmidi_sequences: Vec::new(),
        warnings: Vec::new(),
    };

    if upper.ends_with(".LBM") || upper.ends_with(".BBM") {
        let decoded = decode_iff_lbm(
            bytes,
            IffDecodeOptions {
                external_palette: ext_palette.as_deref(),
                force_transparent_color: false,
            },
        )
        .map_err(|e| e.to_string())?;
        resp.format = format!("IFF {}", decoded.info.form_type);
        resp.total_items = 1;
        resp.summary = if decoded.info.has_body {
            format!(
                "{}×{} px · {} Bitplanes · Kompression {} · Masking {} · {} Palettenfarben · Transparenzindex {}",
                decoded.info.width,
                decoded.info.height,
                decoded.info.planes,
                decoded.info.compression,
                decoded.masking,
                decoded.info.palette_colors,
                decoded.info.transparent_color
            )
        } else {
            format!(
                "Reine Farbpalette (.BBM) · {} Farben · Chunks: {}",
                decoded.info.palette_colors,
                decoded.info.chunks.join(", ")
            )
        };
        let preview = decoded.to_preview_image();
        push_image_tile(
            &mut resp.images,
            max_items,
            0,
            if decoded.info.has_body {
                format!("Bild ({}×{})", decoded.info.width, decoded.info.height)
            } else {
                format!("Palette ({} Farben)", decoded.info.palette_colors)
            },
            if decoded.info.has_body {
                "iff_image"
            } else {
                "palette"
            },
            &preview,
            format!("Chunks: {}", decoded.info.chunks.join(", ")),
        );
        if decoded.info.has_body && !decoded.info.palette_rgb.is_empty() {
            let swatch = render_palette_swatch(&decoded.info.palette_rgb, 6);
            push_image_tile(
                &mut resp.images,
                max_items,
                1,
                format!("Eingebettete CMAP ({} Farben)", decoded.info.palette_colors),
                "palette",
                &swatch,
                "16×16 Palettentafel".into(),
            );
        }
    } else if upper.ends_with("SOUND.LST") {
        let sound = decode_sound_lst(bytes).map_err(|e| e.to_string())?;
        resp.format = "SOUND.LST".into();
        resp.total_items = sound.pcm_samples.len() + sound.xmidi_sequences.len();
        resp.summary = format!(
            "{} PCM-Samples · {} XMIDI/MIDI-Sequenzen · {} leere Slots · {:.1} KiB Audio",
            sound.pcm_samples.len(),
            sound.xmidi_sequences.len(),
            sound.empty_slots,
            sound.total_audio_bytes as f64 / 1024.0
        );
        resp.pcm_samples = sound
            .pcm_samples
            .iter()
            .take(max_items)
            .map(|t| audio_track_to_preview(t, "pcm"))
            .collect();
        resp.xmidi_sequences = sound
            .xmidi_sequences
            .iter()
            .take(max_items)
            .map(|t| audio_track_to_preview(t, "xmidi"))
            .collect();
        resp.warnings = sound.warnings;
    } else if upper.ends_with("BOAT.LST") {
        let boat = decode_boat_lst(bytes, ext_palette.as_deref(), player_color)
            .map_err(|e| e.to_string())?;
        resp.format = "BOAT.LST".into();
        resp.total_items = boat.frames.len();
        resp.summary = format!(
            "{} benannte Boots-/Schatten-Frames ueber 6 Richtungen",
            boat.frames.len()
        );
        for f in boat.frames.iter().take(max_items) {
            push_image_tile(
                &mut resp.images,
                max_items,
                f.entry_index,
                f.label.clone(),
                if f.is_shadow {
                    "boat_shadow"
                } else {
                    "boat_frame"
                },
                &f.image,
                format!(
                    "Richtung {} · Schritt {} · Anker ({}, {})",
                    f.direction_name,
                    f.anim_step + 1,
                    f.image.nx,
                    f.image.ny
                ),
            );
        }
        resp.warnings = boat.warnings;
    } else if upper.ends_with(".LST") {
        // Pruefe ob es sich um ein reines Audio-LST handelt (alle Eintraege BobType 1)
        let archive =
            decode_lst(bytes, ext_palette.as_deref(), player_color).map_err(|e| e.to_string())?;
        resp.format = "LST".into();
        resp.total_items = archive.entries.len();
        populate_archive_preview(&mut resp, &archive, max_items);
        resp.warnings = archive.warnings;
    } else if upper.ends_with(".BOB") {
        let bob = decode_bob(bytes, filename, ext_palette.as_deref(), player_color)
            .map_err(|e| e.to_string())?;
        resp.format = "BOB".into();
        resp.total_items = bob.named_frames.len();
        resp.summary = format!(
            "{} Koerperframes · {} Overlays · {} Link-Eintraege · {} benannte Animationsframes",
            bob.body_frames.len(),
            bob.overlay_frames.len(),
            bob.raw_links.len(),
            bob.named_frames.len()
        );
        for f in bob.named_frames.iter().take(max_items) {
            let ov_desc = match f.overlay_frame_index {
                Some(ov) => format!("Overlay #{ov} (ny={})", f.overlay_ny),
                None => "ohne Overlay".into(),
            };
            push_image_tile(
                &mut resp.images,
                max_items,
                f.link_index,
                format!(
                    "{} · {} #{}",
                    f.group_name,
                    f.direction_name,
                    f.anim_step + 1
                ),
                "bob_composite",
                &f.composite,
                format!(
                    "Body #{} ({}) · {ov_desc}",
                    f.body_frame_index,
                    if f.fat_body { "kraeftig" } else { "schlank" }
                ),
            );
        }
        resp.warnings = bob.warnings;
    } else if upper.ends_with(".IDX") {
        if let Some(dat) = dat_bytes {
            let archive = decode_idx_dat(bytes, dat, ext_palette.as_deref(), player_color)
                .map_err(|e| e.to_string())?;
            resp.format = "IDX/DAT".into();
            resp.total_items = archive.entries.len();
            populate_archive_preview(&mut resp, &archive, max_items);
            resp.warnings = archive.warnings;
        } else {
            let summary = parse_idx(bytes, None).map_err(|e| e.to_string())?;
            resp.format = "IDX (ohne .DAT)".into();
            resp.total_items = summary.entry_count;
            resp.summary = format!(
                "{} Index-Eintraege erkannt. Waehle zusaetzlich die passende .DAT-Datei aus, um Pixel/Schriftarten zu dekodieren.",
                summary.entry_count
            );
        }
    } else if upper.ends_with(".FNT") {
        if bytes.len() >= 6 && u16::from_le_bytes([bytes[0], bytes[1]]) == 0x4E20 {
            let archive = decode_lst(bytes, ext_palette.as_deref(), player_color)
                .map_err(|e| e.to_string())?;
            resp.format = "FNT (LST)".into();
            resp.total_items = archive.entries.len();
            populate_archive_preview(&mut resp, &archive, max_items);
            resp.warnings = archive.warnings;
        } else {
            let (font, _) = decode_font(bytes, 0, ext_palette.as_deref(), player_color)
                .map_err(|e| e.to_string())?;
            resp.format = "FNT".into();
            resp.total_items = font.glyphs.len();
            resp.summary = format!(
                "Schriftart dx={}, dy={} · {} dekodierte Glyphen",
                font.dx,
                font.dy,
                font.glyphs.len()
            );
            let sheet = font.render_sheet_rgba();
            push_image_tile(
                &mut resp.images,
                max_items,
                0,
                format!("Schrifttafel ({} Glyphen)", font.glyphs.len()),
                "font_sheet",
                &sheet,
                format!("Zellgroesse {}×{}", font.dx, font.dy),
            );
        }
    } else {
        return Err(
            "Fuer diese Dateiendung ist keine visuelle Asset-Dekodierung verfuegbar.".into(),
        );
    }

    serde_json::to_string(&resp).map_err(|e| e.to_string())
}

fn populate_archive_preview(
    resp: &mut LocalAssetPreviewResponse,
    archive: &s2_formats::DecodedArchive,
    max_items: usize,
) {
    let mut rle = 0usize;
    let mut player = 0usize;
    let mut shadow = 0usize;
    let mut raw = 0usize;
    let mut palettes = 0usize;
    let mut fonts = 0usize;

    for entry in &archive.entries {
        let base_label = entry
            .name
            .as_deref()
            .filter(|n| !n.is_empty())
            .map(|n| format!("#{} {n}", entry.index))
            .unwrap_or_else(|| format!("#{}", entry.index));

        match &entry.payload {
            DecodedArchivePayload::RleBitmap { image } => {
                rle += 1;
                push_image_tile(
                    &mut resp.images,
                    max_items,
                    entry.index,
                    format!("{base_label} · RLE"),
                    "rle_bitmap",
                    image,
                    format!(
                        "{}×{} · Anker ({}, {})",
                        image.width, image.height, image.nx, image.ny
                    ),
                );
            }
            DecodedArchivePayload::PlayerBitmap { image } => {
                player += 1;
                push_image_tile(
                    &mut resp.images,
                    max_items,
                    entry.index,
                    format!("{base_label} · Spielerfarbe"),
                    "player_bitmap",
                    image,
                    format!(
                        "{}×{} · Anker ({}, {})",
                        image.width, image.height, image.nx, image.ny
                    ),
                );
            }
            DecodedArchivePayload::ShadowBitmap { image } => {
                shadow += 1;
                push_image_tile(
                    &mut resp.images,
                    max_items,
                    entry.index,
                    format!("{base_label} · Schatten"),
                    "shadow_bitmap",
                    image,
                    format!(
                        "{}×{} · Anker ({}, {})",
                        image.width, image.height, image.nx, image.ny
                    ),
                );
            }
            DecodedArchivePayload::RawBitmap { image } => {
                raw += 1;
                push_image_tile(
                    &mut resp.images,
                    max_items,
                    entry.index,
                    format!("{base_label} · Roh-Bitmap"),
                    "raw_bitmap",
                    image,
                    format!("{}×{}", image.width, image.height),
                );
            }
            DecodedArchivePayload::Palette { colors } => {
                palettes += 1;
                let swatch = render_palette_swatch(colors, 6);
                push_image_tile(
                    &mut resp.images,
                    max_items,
                    entry.index,
                    format!("{base_label} · Palette ({} Farben)", colors.len()),
                    "palette",
                    &swatch,
                    "16×16 Palettentafel".into(),
                );
            }
            DecodedArchivePayload::Font { font } => {
                fonts += 1;
                let sheet = font.render_sheet_rgba();
                push_image_tile(
                    &mut resp.images,
                    max_items,
                    entry.index,
                    format!("{base_label} · Schriftart ({} Glyphen)", font.glyphs.len()),
                    "font_sheet",
                    &sheet,
                    format!("dx={}, dy={}", font.dx, font.dy),
                );
            }
            DecodedArchivePayload::Audio { track } => {
                if track.format.is_midi_sequence() {
                    if resp.xmidi_sequences.len() < max_items {
                        resp.xmidi_sequences
                            .push(audio_track_to_preview(track, "xmidi"));
                    }
                } else if resp.pcm_samples.len() < max_items {
                    resp.pcm_samples.push(audio_track_to_preview(track, "pcm"));
                }
            }
        }
    }

    resp.summary = format!(
        "{} Eintraege ({} leer) · RLE: {rle}, Spielerfarbe: {player}, Schatten: {shadow}, Roh: {raw}, Paletten: {palettes}, Schriften: {fonts}, PCM: {}, XMIDI: {}",
        archive.entries.len(),
        archive.empty_slots,
        resp.pcm_samples.len(),
        resp.xmidi_sequences.len()
    );
}

/// Dekodiert eine lokal ausgewaehlte Siedler-2-Asset-Datei (LBM/BBM, LST, BOB, IDX+DAT,
/// SOUND.LST, BOAT.LST, FNT) rein lokal im Browser in Vorschau-Metadaten + RGBA-Base64 (Issue #29).
#[wasm_bindgen]
pub fn decode_local_asset_preview(
    filename: &str,
    bytes: &[u8],
    palette_bytes: Option<Vec<u8>>,
    dat_bytes: Option<Vec<u8>>,
    player_color: &str,
    max_previews: usize,
) -> Result<String, JsValue> {
    decode_local_asset_preview_str(
        filename,
        bytes,
        palette_bytes.as_deref(),
        dat_bytes.as_deref(),
        player_color,
        max_previews,
    )
    .map_err(|e| JsValue::from_str(&e))
}

/// Erzeugt fuer einen PCM-Eintrag aus `SOUND.LST` oder einem Audio-`.LST` on-demand
/// gueltige RIFF/WAVE-Bytes fuer die lokale WebAudio-Vorschau im Browser (0 Netzwerkbytes).
#[wasm_bindgen]
pub fn extract_local_sound_wav(bytes: &[u8], entry_index: usize) -> Result<Vec<u8>, JsValue> {
    let sound = decode_sound_lst(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let track = sound
        .pcm_samples
        .iter()
        .find(|t| t.index == entry_index)
        .ok_or_else(|| JsValue::from_str("Kein PCM-Sample mit diesem Index gefunden"))?;
    track
        .to_wav_bytes()
        .ok_or_else(|| JsValue::from_str("Eintrag ist kein abspielbares PCM-Sample"))
}

/// Liefert das HD-Asset-Audit fuer die Browser-Diagnose (Issue #26).
#[wasm_bindgen]
pub fn hd_asset_audit_json() -> String {
    let manifest = builtin_hd_asset_manifest();
    let report = audit_hd_asset_pack(&manifest);
    serde_json::to_string(&report).unwrap_or_default()
}

/// Liefert die eingebaute Testkampagne als JSON (Issue #23).
#[wasm_bindgen]
pub fn builtin_campaign_json() -> String {
    serde_json::to_string(&builtin_test_campaign()).unwrap_or_default()
}

/// Haupt-Spielhandle fuer den Browser (unterstuetzt 1 Spieler, KI und 2-Spieler-Splitscreen!).
#[wasm_bindgen]
pub struct WasmGame {
    sim: Simulation,
    clock: TickClock,
    cameras: [Camera2D; 2],
    backend: RenderBackendKind,
}

#[wasm_bindgen]
impl WasmGame {
    #[wasm_bindgen(constructor)]
    pub fn new_demo(viewport_w: f64, viewport_h: f64, dpr: f64) -> Self {
        let sim = Simulation::standalone_demo();
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        if let Some(sp) = sim.map.start_points.first() {
            cam0.focus_tile(&sim.map, sp.coord);
        }
        if let Some(sp) = sim.map.start_points.get(1) {
            cam1.focus_tile(&sim.map, sp.coord);
        }
        Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        }
    }

    pub fn new_skirmish(
        seed: u64,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let sim = Simulation::new(
            WorldMap::builtin_demo_map(),
            FreePlayConfig::vs_ai_skirmish(seed),
        )
        .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        cam0.focus_tile(&sim.map, sim.map.start_points[0].coord);
        cam1.focus_tile(&sim.map, sim.map.start_points[1].coord);
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn new_two_player(
        seed: u64,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let sim = Simulation::new(
            WorldMap::builtin_demo_map(),
            FreePlayConfig::local_two_player(seed),
        )
        .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w * 0.5, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w * 0.5, viewport_h, dpr);
        cam0.focus_tile(&sim.map, sim.map.start_points[0].coord);
        cam1.focus_tile(&sim.map, sim.map.start_points[1].coord);
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn new_from_wld(
        wld_bytes: &[u8],
        source_id: &str,
        config_json: &str,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let wld = parse_wld(wld_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let map = convert_wld_to_world_map(&wld, source_id);
        let cfg: FreePlayConfig = serde_json::from_str(config_json)
            .map_err(|e| JsValue::from_str(&format!("Ungueltige Partiekonfiguration: {e}")))?;
        let sim = Simulation::new(map, cfg).map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        if let Some(sp) = sim.map.start_points.first() {
            cam0.focus_tile(&sim.map, sp.coord);
            cam1.focus_tile(&sim.map, sp.coord);
        }
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn new_from_custom_map(
        map_json: &str,
        config_json: &str,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let editor = MapEditor::import_json(map_json).map_err(|e| JsValue::from_str(&e))?;
        let cfg: FreePlayConfig =
            serde_json::from_str(config_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let sim = Simulation::new(editor.map_clone_for_testplay(), cfg)
            .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        if let Some(sp) = sim.map.start_points.first() {
            cam0.focus_tile(&sim.map, sp.coord);
            cam1.focus_tile(&sim.map, sp.coord);
        }
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn attach_builtin_campaign_chapter(&mut self, index: usize) -> Result<(), JsValue> {
        let chapters = builtin_test_campaign();
        let def = chapters
            .get(index)
            .cloned()
            .ok_or_else(|| JsValue::from_str("Kampagnenkapitel nicht gefunden"))?;
        self.sim.attach_scenario(def);
        Ok(())
    }

    pub fn advance_frame_ms(&mut self, delta_ms: f64) -> u32 {
        let steps = self.clock.consume_frame_delta(delta_ms);
        self.sim.step_many(steps as u64);
        steps
    }

    pub fn step_once(&mut self) {
        self.sim.step_once();
    }

    pub fn step_many(&mut self, n: u32) {
        self.sim.step_many(n as u64);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.clock.set_paused(paused);
    }

    pub fn set_speed(&mut self, mult: f64) {
        self.clock.set_speed(mult);
    }

    pub fn set_tab_visible(&mut self, visible: bool) {
        self.clock.set_tab_visible(visible);
    }

    pub fn set_backend(&mut self, name: &str) {
        self.backend = match name {
            "webgpu" => RenderBackendKind::WebGpu,
            "webgl2" => RenderBackendKind::WebGl2,
            _ => RenderBackendKind::Canvas2dHd,
        };
    }

    pub fn tick(&self) -> u64 {
        self.sim.tick
    }

    pub fn state_hash_hex(&self) -> String {
        format!("{:016x}", self.sim.state_hash())
    }

    pub fn submit_command_json(&mut self, player: PlayerId, cmd_json: &str) -> Result<(), JsValue> {
        let cmd: PlayerCommand = serde_json::from_str(cmd_json)
            .map_err(|e| JsValue::from_str(&format!("Ungueltiger Befehl: {e}")))?;
        self.sim.submit_command(player, cmd, None);
        Ok(())
    }

    pub fn resize_camera(&mut self, slot: usize, w: f64, h: f64, dpr: f64) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.viewport_w = w.max(1.0);
            cam.viewport_h = h.max(1.0);
            cam.dpr = dpr.clamp(0.5, 4.0);
        }
    }

    pub fn pan_camera(&mut self, slot: usize, dx: f64, dy: f64) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.pan_screen(dx, dy);
        }
    }

    pub fn zoom_camera_at(&mut self, slot: usize, factor: f64, sx: f64, sy: f64) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.zoom_at(factor, sx, sy);
        }
    }

    pub fn focus_tile(&mut self, slot: usize, x: u16, y: u16) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.focus_tile(&self.sim.map, TileCoord::new(x, y));
        }
    }

    pub fn pick_tile_json(&self, slot: usize, sx: f64, sy: f64) -> String {
        let picked = self
            .cameras
            .get(slot)
            .and_then(|cam| cam.pick_tile_logical(&self.sim.map, sx, sy));
        serde_json::to_string(&picked).unwrap_or_else(|_| "null".into())
    }

    pub fn render_frame_json(
        &self,
        viewer: PlayerId,
        slot: usize,
        show_build_sites: bool,
    ) -> String {
        let cam = &self.cameras[slot.min(1)];
        let frame = build_render_frame(&self.sim, viewer, cam, self.backend, show_build_sites);
        serde_json::to_string(&frame).unwrap_or_default()
    }

    pub fn camera_json(&self, slot: usize) -> String {
        serde_json::to_string(&self.cameras[slot.min(1)]).unwrap_or_default()
    }

    pub fn hud_snapshot_json(&self, viewer: PlayerId) -> String {
        #[derive(serde::Serialize)]
        struct HudSnap<'a> {
            tick: u64,
            paused: bool,
            speed: f64,
            map_name: &'a str,
            map_width: u16,
            map_height: u16,
            balance: s2_sim::logistics::WareBalance,
            player: Option<&'a s2_sim::PlayerState>,
            buildings: Vec<&'a s2_sim::economy::Building>,
            flags: Vec<&'a s2_sim::roads::Flag>,
            roads: Vec<&'a s2_sim::roads::RoadSegment>,
            messages: Vec<&'a s2_sim::types::GameMessage>,
            rejections: &'a [s2_sim::CommandRejection],
            outcome: &'a Option<s2_sim::scenario::MatchOutcome>,
            active_scenario_title: Option<&'a str>,
        }

        let buildings: Vec<_> = self
            .sim
            .buildings
            .values()
            .filter(|b| b.owner == viewer || self.sim.is_tile_visible_for(viewer, b.coord))
            .collect();
        let flags: Vec<_> = self
            .sim
            .roads
            .flags
            .values()
            .filter(|f| f.owner == viewer)
            .collect();
        let roads: Vec<_> = self
            .sim
            .roads
            .roads
            .values()
            .filter(|r| r.owner == viewer)
            .collect();
        let messages: Vec<_> = self
            .sim
            .messages
            .iter()
            .filter(|m| m.player == viewer)
            .collect();

        let snap = HudSnap {
            tick: self.sim.tick,
            paused: self.clock.paused,
            speed: self.clock.speed_multiplier,
            map_name: &self.sim.map.name,
            map_width: self.sim.map.width,
            map_height: self.sim.map.height,
            balance: self.sim.ware_balance(),
            player: self.sim.players.get(&viewer),
            buildings,
            flags,
            roads,
            messages,
            rejections: &self.sim.rejections,
            outcome: &self.sim.scenario.outcome,
            active_scenario_title: self.sim.scenario.active.as_ref().map(|s| s.title.as_str()),
        };
        serde_json::to_string(&snap).unwrap_or_default()
    }

    pub fn preview_road_json(
        &self,
        player: PlayerId,
        from_flag: u32,
        steps_json: &str,
    ) -> Result<String, JsValue> {
        let steps: Vec<s2_sim::types::Direction> =
            serde_json::from_str(steps_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let preview = self
            .sim
            .roads
            .preview_road(&self.sim.map, player, from_flag, &steps);
        serde_json::to_string(&preview).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn find_road_steps_json(
        &self,
        player: PlayerId,
        from_flag: u32,
        goal_x: u16,
        goal_y: u16,
    ) -> String {
        let steps = self.sim.roads.find_ground_path_steps(
            &self.sim.map,
            player,
            from_flag,
            TileCoord::new(goal_x, goal_y),
        );
        serde_json::to_string(&steps).unwrap_or_else(|_| "null".into())
    }

    pub fn export_save_json(&self) -> Result<String, JsValue> {
        serialize_save(&self.sim).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn import_save_json(
        &mut self,
        raw: &str,
        expected_map_id: Option<String>,
    ) -> Result<String, JsValue> {
        let (sim, map_ref) = deserialize_save(raw, expected_map_id.as_deref())
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.sim = sim;
        serde_json::to_string(&map_ref).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

/// Karteneditor-Handle fuer den Browser (Issue #25).
#[wasm_bindgen]
pub struct WasmEditor {
    editor: MapEditor,
}

#[wasm_bindgen]
impl WasmEditor {
    #[wasm_bindgen(constructor)]
    pub fn new(width: u16, height: u16, name: &str) -> Self {
        Self {
            editor: MapEditor::new(
                width.clamp(16, 128),
                height.clamp(16, 128),
                name,
                LandscapeTheme::Greenland,
            ),
        }
    }

    pub fn apply_brush_json(
        &mut self,
        x: u16,
        y: u16,
        radius: u8,
        brush_json: &str,
    ) -> Result<bool, JsValue> {
        let brush: EditorBrush =
            serde_json::from_str(brush_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(self.editor.apply_brush(TileCoord::new(x, y), radius, brush))
    }

    pub fn undo(&mut self) -> bool {
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.editor.redo()
    }

    pub fn validate_json(&self) -> String {
        serde_json::to_string(&self.editor.validate()).unwrap_or_default()
    }

    pub fn map_json(&self) -> String {
        serde_json::to_string(self.editor.map()).unwrap_or_default()
    }

    pub fn export_exchange_json(&self) -> Result<String, JsValue> {
        self.editor
            .export_json()
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn import_exchange_json(&mut self, raw: &str) -> Result<(), JsValue> {
        self.editor = MapEditor::import_json(raw).map_err(|e| JsValue::from_str(&e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_determinism_10000_reference_hash() {
        let h1 = run_determinism_check(0x51ED_1337, 10_000);
        let h2 = run_determinism_check(0x51ED_1337, 10_000);
        assert_eq!(h1, h2);
        println!("NATIVE_HASH_10000={h1}");
    }

    #[test]
    fn wasm_local_asset_preview_decodes_synthetic_lbm_and_sound_lst() {
        // Synthetische 2x2 PBM-LBM
        let mut iff = Vec::new();
        let mut bmhd = [0u8; 20];
        bmhd[0..2].copy_from_slice(&2u16.to_be_bytes());
        bmhd[2..4].copy_from_slice(&2u16.to_be_bytes());
        bmhd[8] = 8;
        iff.extend_from_slice(b"FORM");
        iff.extend_from_slice(&50u32.to_be_bytes());
        iff.extend_from_slice(b"PBM ");
        iff.extend_from_slice(b"BMHD");
        iff.extend_from_slice(&20u32.to_be_bytes());
        iff.extend_from_slice(&bmhd);
        iff.extend_from_slice(b"CMAP");
        iff.extend_from_slice(&6u32.to_be_bytes());
        iff.extend_from_slice(&[10, 20, 30, 200, 180, 160]);
        iff.extend_from_slice(b"BODY");
        iff.extend_from_slice(&4u32.to_be_bytes());
        iff.extend_from_slice(&[0, 1, 1, 0]);

        let json =
            decode_local_asset_preview_str("TEST.LBM", &iff, None, None, "blue", 16).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["format"], "IFF PBM");
        assert_eq!(v["images"].as_array().unwrap().len(), 2); // Bild + CMAP-Swatch
        assert_eq!(v["images"][0]["width"], 2);
        assert_eq!(v["images"][0]["height"], 2);
        assert!(!v["images"][0]["rgba_base64"].as_str().unwrap().is_empty());
    }
}
