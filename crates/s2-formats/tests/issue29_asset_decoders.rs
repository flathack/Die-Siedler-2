//! Umfassende Integrationstests fuer alle lokalen Asset-Dekoder aus Issue #29
//! (ausschliesslich mit synthetischen Testdaten — 0 Originaldateien!).

use s2_formats::{
    AudioFormatKind, DecodedArchivePayload, FormatError, IffDecodeOptions, PlayerColorPreset,
    decode_boat_lst, decode_bob, decode_idx_dat, decode_iff_lbm, decode_lst, decode_sound_lst,
    inspect_lst, render_palette_swatch, wrap_pcm_u8_as_wav,
};

/// Hilfsfunktion: baut einen IFF-Chunk mit automatischem 2-Byte-Alignment-Padding.
fn push_iff_chunk(dst: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    dst.extend_from_slice(tag);
    dst.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    dst.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        dst.push(0);
    }
}

/// Hilfsfunktion: baut eine komplette IFF-FORM-Datei (PBM oder ILBM).
#[allow(clippy::too_many_arguments)]
fn build_iff(
    form_type: &[u8; 4],
    width: u16,
    height: u16,
    planes: u8,
    masking: u8,
    compression: u8,
    transparent_color: u16,
    cmap: &[[u8; 3]],
    body: Option<&[u8]>,
) -> Vec<u8> {
    let mut chunks = Vec::new();
    let mut bmhd = [0u8; 20];
    bmhd[0..2].copy_from_slice(&width.to_be_bytes());
    bmhd[2..4].copy_from_slice(&height.to_be_bytes());
    bmhd[4..6].copy_from_slice(&(-3i16).to_be_bytes()); // x_origin
    bmhd[6..8].copy_from_slice(&7i16.to_be_bytes()); // y_origin
    bmhd[8] = planes;
    bmhd[9] = masking;
    bmhd[10] = compression;
    bmhd[12..14].copy_from_slice(&transparent_color.to_be_bytes());
    push_iff_chunk(&mut chunks, b"BMHD", &bmhd);

    if !cmap.is_empty() {
        let mut cmap_bytes = Vec::with_capacity(cmap.len() * 3);
        for rgb in cmap {
            cmap_bytes.extend_from_slice(rgb);
        }
        push_iff_chunk(&mut chunks, b"CMAP", &cmap_bytes);
    }
    if let Some(b) = body {
        push_iff_chunk(&mut chunks, b"BODY", b);
    }

    let mut iff = Vec::new();
    iff.extend_from_slice(b"FORM");
    iff.extend_from_slice(&((4 + chunks.len()) as u32).to_be_bytes());
    iff.extend_from_slice(form_type);
    iff.extend_from_slice(&chunks);
    iff
}

/// Hilfsfunktion: baut einen 18-Byte-S2-Bitmap-Header + Payload.
fn build_s2_bitmap(nx: i16, ny: i16, w: u16, h: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&nx.to_le_bytes());
    out.extend_from_slice(&ny.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Baut ein einzelnes 4×2-RLE-Bitmap (BobType 2) mit Anker (nx=2, ny=5):
/// Zeile 0: 1 transparent, 2 opake Pixel (1, 2), EOL
/// Zeile 1: 3 opake Pixel (2, 1, 2), EOL
fn build_sample_rle_bitmap() -> Vec<u8> {
    let row0 = [1u8, 0x80 | 2, 1, 2, 0xFF];
    let row1 = [0x80 | 3, 2, 1, 2, 0xFF];
    let start0 = 4u16; // 2 Zeilen * 2 Bytes
    let start1 = start0 + row0.len() as u16;
    let mut payload = Vec::new();
    payload.extend_from_slice(&start0.to_le_bytes());
    payload.extend_from_slice(&start1.to_le_bytes());
    payload.extend_from_slice(&row0);
    payload.extend_from_slice(&row1);
    build_s2_bitmap(2, 5, 4, 2, &payload)
}

/// Baut ein 4×2-Spielerfarben-Bitmap (BobType 4) mit Anker (nx=-1, ny=3):
/// Zeile 0: 1 transparent (<0x40), 1 normal (0x41, c=1), 2 player (0x82, p=0, p=3), EOL
/// Zeile 1: 3x wiederholte Farbe (0xC3, c=2), EOL
fn build_sample_player_bitmap() -> Vec<u8> {
    let row0 = [1u8, 0x41, 1, 0x82, 0, 3, 0xFF];
    let row1 = [0xC3, 2, 0xFF];
    let start0 = 4u16;
    let start1 = start0 + row0.len() as u16;
    let mut payload = Vec::new();
    payload.extend_from_slice(&start0.to_le_bytes());
    payload.extend_from_slice(&start1.to_le_bytes());
    payload.extend_from_slice(&row0);
    payload.extend_from_slice(&row1);
    build_s2_bitmap(-1, 3, 4, 2, &payload)
}

/// Baut ein 4×2-Schatten-Bitmap (BobType 7) mit Anker (nx=4, ny=2):
/// Zeile 0: 1 transparent, 2 Schattenpixel (0x82), EOL
/// Zeile 1: 0 transparent, 1 Schattenpixel (0x81), EOL
fn build_sample_shadow_bitmap() -> Vec<u8> {
    let row0 = [1u8, 0x82, 0xFF];
    let row1 = [0x81, 0xFF];
    let start0 = 4u16;
    let start1 = start0 + row0.len() as u16;
    let mut payload = Vec::new();
    payload.extend_from_slice(&start0.to_le_bytes());
    payload.extend_from_slice(&start1.to_le_bytes());
    payload.extend_from_slice(&row0);
    payload.extend_from_slice(&row1);
    build_s2_bitmap(4, 2, 4, 2, &payload)
}

/// Baut einen 0x01F5-BOB-Sprite-Block (32px breit, 2 Zeilen hoch).
fn build_bob_picture(color: u8, player_shade: Option<u8>) -> Vec<u8> {
    let mut row0 = Vec::new();
    if let Some(ps) = player_shade {
        row0.extend_from_slice(&[2u8, 0x82, ps, ps, 0xFF]); // 2 transparent, 2 player color
    } else {
        row0.extend_from_slice(&[1u8, 0x42, color, color, 0xFF]); // 1 transparent, 2 normal
    }
    let row1 = [0x41u8, color, 0xFF];
    let start0 = 4u16;
    let start1 = start0 + row0.len() as u16;

    let mut out = Vec::new();
    out.extend_from_slice(&0x01F5u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // height = 2
    out.extend_from_slice(&start0.to_le_bytes());
    out.extend_from_slice(&start1.to_le_bytes());
    out.extend_from_slice(&row0);
    out.extend_from_slice(&row1);
    out
}

#[test]
fn lbm_pbm_byterun1_and_transparency_decode_exact_rgba() {
    let palette = [[10, 20, 30], [200, 100, 50], [255, 0, 255]];
    // 4x2 PBM mit ByteRun1 (compression=1) und masking=2 (transparent_color=2):
    // Zeile 0: [0, 1, 1, 2] -> Literal 1 Byte (0), Repeat 2x (1), Literal 1 Byte (2)
    // Zeile 1: [2, 2, 2, 0] -> NOP (-128 / 0x80), Repeat 3x (2), Literal 1 Byte (0)
    let body = [
        0u8, 0, // literal 1 byte: 0
        0xFF, 1, // -1 => repeat 2x: 1
        0, 2,    // literal 1 byte: 2
        0x80, // NOP
        0xFE, 2, // -2 => repeat 3x: 2
        0, 0, // literal 1 byte: 0
    ];
    let iff = build_iff(b"PBM ", 4, 2, 8, 2, 1, 2, &palette, Some(&body));

    let decoded = decode_iff_lbm(&iff, IffDecodeOptions::default()).unwrap();
    assert_eq!(decoded.info.width, 4);
    assert_eq!(decoded.info.height, 2);
    assert_eq!(decoded.x_origin, -3);
    assert_eq!(decoded.y_origin, 7);
    assert_eq!(decoded.indexed_pixels, vec![0, 1, 1, 2, 2, 2, 2, 0]);
    assert_eq!(decoded.rgba.len(), 4 * 2 * 4);
    // Pixel (0,0) = Farbe 0, opak
    assert_eq!(&decoded.rgba[0..4], &[10, 20, 30, 255]);
    // Pixel (1,0) = Farbe 1, opak
    assert_eq!(&decoded.rgba[4..8], &[200, 100, 50, 255]);
    // Pixel (3,0) = Farbe 2 == transparent_color => Alpha 0
    assert_eq!(&decoded.rgba[12..16], &[255, 0, 255, 0]);
    // Pixel (3,1) = Farbe 0, opak
    assert_eq!(&decoded.rgba[28..32], &[10, 20, 30, 255]);
}

#[test]
fn lbm_ilbm_planar_with_mask_plane_and_bbm_palette_swatch() {
    let palette = [[0, 0, 0], [250, 40, 40], [40, 250, 40], [40, 40, 250]];
    // 4x1 ILBM, 2 Bitplanes + 1 Maskenplane (masking=1), unkomprimiert
    // Jede Plane ist 16-Bit-Word-ausgerichtet => 2 Bytes pro Plane, insgesamt 6 Bytes:
    // Pixel 0: idx=1 (p0=1, p1=0), mask=1
    // Pixel 1: idx=2 (p0=0, p1=1), mask=1
    // Pixel 2: idx=3 (p0=1, p1=1), mask=0 (transparent!)
    // Pixel 3: idx=0 (p0=0, p1=0), mask=1
    let body = [
        0b1010_0000,
        0, // plane 0
        0b0110_0000,
        0, // plane 1
        0b1101_0000,
        0, // mask plane
    ];
    let iff = build_iff(b"ILBM", 4, 1, 2, 1, 0, 0, &palette, Some(&body));
    let decoded = decode_iff_lbm(&iff, IffDecodeOptions::default()).unwrap();
    assert_eq!(decoded.indexed_pixels, vec![1, 2, 3, 0]);
    assert_eq!(&decoded.rgba[0..4], &[250, 40, 40, 255]);
    assert_eq!(&decoded.rgba[4..8], &[40, 250, 40, 255]);
    assert_eq!(&decoded.rgba[8..12], &[40, 40, 250, 0]); // mask=0
    assert_eq!(&decoded.rgba[12..16], &[0, 0, 0, 255]);

    // Reine Paletten-BBM ohne BODY liefert Palettenvorschau
    let bbm = build_iff(b"PBM ", 0, 0, 8, 0, 0, 0, &palette, None);
    let pal_only = decode_iff_lbm(&bbm, IffDecodeOptions::default()).unwrap();
    assert!(!pal_only.info.has_body);
    assert_eq!(pal_only.info.palette_colors, 4);
    let preview = pal_only.to_preview_image();
    assert!(preview.width > 0 && preview.height > 0);
    assert_eq!(render_palette_swatch(&palette, 4).width, 64);
}

#[test]
fn lst_and_idx_dat_decode_rle_player_shadow_palette_raw_and_font_with_anchors() {
    let pal = [[0, 0, 0], [180, 120, 60], [60, 180, 90]];
    let rle_bytes = build_sample_rle_bitmap();
    let player_bytes = build_sample_player_bitmap();
    let shadow_bytes = build_sample_shadow_bitmap();

    // Font (Typ 3): dx=8, dy=10, 2 Slots: Slot 0 (' ') leer, Slot 1 ('!') Player-Bitmap
    let mut font_bytes = Vec::new();
    font_bytes.push(8); // dx
    font_bytes.push(10); // dy
    font_bytes.extend_from_slice(&0u16.to_le_bytes()); // Slot 0 leer
    font_bytes.extend_from_slice(&1u16.to_le_bytes()); // Slot 1 benutzt
    font_bytes.extend_from_slice(&4u16.to_le_bytes()); // BobType 4
    font_bytes.extend_from_slice(&player_bytes);
    // Restliche 222 Slots leer
    for _ in 0..222 {
        font_bytes.extend_from_slice(&0u16.to_le_bytes());
    }

    // Raw Bitmap (Typ 14): 2x2 = 4 Bytes
    let mut raw_bytes = Vec::new();
    raw_bytes.extend_from_slice(&1u16.to_le_bytes());
    raw_bytes.extend_from_slice(&4u32.to_le_bytes());
    raw_bytes.extend_from_slice(&[1, 2, 0xFF, 1]);

    // Palette (Typ 5): 3 Farben
    let mut pal_bytes = Vec::new();
    pal_bytes.extend_from_slice(&(pal.len() as u16).to_le_bytes());
    for rgb in &pal {
        pal_bytes.extend_from_slice(rgb);
    }

    // Komplettes LST-Archiv mit 7 Slots (inkl. 1 leerem Slot)
    let mut lst = Vec::new();
    lst.extend_from_slice(&0x4E20u16.to_le_bytes());
    lst.extend_from_slice(&7u32.to_le_bytes());
    // 0: Palette (5)
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&5u16.to_le_bytes());
    lst.extend_from_slice(&pal_bytes);
    // 1: leer
    lst.extend_from_slice(&0u16.to_le_bytes());
    // 2: RLE (2)
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&2u16.to_le_bytes());
    lst.extend_from_slice(&rle_bytes);
    // 3: Player (4)
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&4u16.to_le_bytes());
    lst.extend_from_slice(&player_bytes);
    // 4: Shadow (7)
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&7u16.to_le_bytes());
    lst.extend_from_slice(&shadow_bytes);
    // 5: Font (3)
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&3u16.to_le_bytes());
    lst.extend_from_slice(&font_bytes);
    // 6: Raw (14)
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&14u16.to_le_bytes());
    lst.extend_from_slice(&raw_bytes);

    // Auch inspect_lst bricht bei Typ 3 nicht mehr ab!
    let summary = inspect_lst(&lst).unwrap();
    assert_eq!(summary.stopped_early_reason, None);
    assert_eq!(summary.used_entries, 6);
    assert_eq!(summary.empty_slots, 1);

    // Vollstaendiges Dekodieren mit Spielerfarbe Rot
    let decoded = decode_lst(&lst, None, PlayerColorPreset::Red).unwrap();
    assert!(decoded.warnings.is_empty());
    assert_eq!(decoded.entries.len(), 6);

    // RLE pruefen (Anker + Pixel)
    let DecodedArchivePayload::RleBitmap { ref image } = decoded.entries[1].payload else {
        panic!("Erwartet RLE-Bitmap");
    };
    assert_eq!((image.nx, image.ny), (2, 5));
    assert_eq!(image.get_pixel(0, 0), Some([0, 0, 0, 0])); // transparent
    assert_eq!(image.get_pixel(1, 0), Some([180, 120, 60, 255]));
    assert_eq!(image.get_pixel(2, 0), Some([60, 180, 90, 255]));

    // Player-Bitmap pruefen (Spielerfarbe Rot + Wiederholung 0xC3)
    let DecodedArchivePayload::PlayerBitmap { ref image } = decoded.entries[2].payload else {
        panic!("Erwartet Player-Bitmap");
    };
    assert_eq!((image.nx, image.ny), (-1, 3));
    assert!(image.has_player_color);
    let red_ramp = PlayerColorPreset::Red.ramp_rgb();
    assert_eq!(
        image.get_pixel(2, 0),
        Some([red_ramp[0][0], red_ramp[0][1], red_ramp[0][2], 255])
    );
    assert_eq!(
        image.get_pixel(3, 0),
        Some([red_ramp[3][0], red_ramp[3][1], red_ramp[3][2], 255])
    );
    assert_eq!(image.get_pixel(0, 1), Some([60, 180, 90, 255]));
    assert_eq!(image.get_pixel(2, 1), Some([60, 180, 90, 255]));

    // Shadow-Bitmap pruefen
    let DecodedArchivePayload::ShadowBitmap { ref image } = decoded.entries[3].payload else {
        panic!("Erwartet Shadow-Bitmap");
    };
    assert_eq!((image.nx, image.ny), (4, 2));
    assert_eq!(image.get_pixel(0, 0), Some([0, 0, 0, 0]));
    assert_eq!(image.get_pixel(1, 0), Some([0, 0, 0, 128]));

    // Font (Typ 3) pruefen
    let DecodedArchivePayload::Font { ref font } = decoded.entries[4].payload else {
        panic!("Erwartet Font");
    };
    assert_eq!((font.dx, font.dy), (8, 10));
    assert_eq!(font.glyphs.len(), 1);
    assert_eq!(font.glyphs[0].display_char, "!");
    assert_eq!((font.glyphs[0].image.nx, font.glyphs[0].image.ny), (-1, 3));
    let sheet = font.render_sheet_rgba();
    assert!(sheet.width > 0 && sheet.height > 0);

    // Gepaartes IDX + DAT testen (mit wiederholtem bob_type in DAT)
    let mut dat = Vec::new();
    let off_pal = dat.len() as u32;
    dat.extend_from_slice(&5u16.to_le_bytes());
    dat.extend_from_slice(&pal_bytes);

    let off_rle = dat.len() as u32;
    dat.extend_from_slice(&2u16.to_le_bytes());
    dat.extend_from_slice(&rle_bytes);

    let off_font = dat.len() as u32;
    dat.extend_from_slice(&3u16.to_le_bytes());
    dat.extend_from_slice(&font_bytes);

    let mut idx = Vec::new();
    idx.extend_from_slice(&3u32.to_le_bytes());
    for (name, off, btype) in [
        ("PAL_MAIN", off_pal, 5u16),
        ("SPR_HOUSE", off_rle, 2u16),
        ("FONT_SMALL", off_font, 3u16),
    ] {
        let mut name_buf = [0u8; 16];
        name_buf[..name.len()].copy_from_slice(name.as_bytes());
        idx.extend_from_slice(&name_buf);
        idx.extend_from_slice(&off.to_le_bytes());
        idx.extend_from_slice(&[0u8; 6]);
        idx.extend_from_slice(&btype.to_le_bytes());
    }

    let idx_decoded = decode_idx_dat(&idx, &dat, None, PlayerColorPreset::Green).unwrap();
    assert!(idx_decoded.warnings.is_empty());
    assert_eq!(idx_decoded.entries.len(), 3);
    assert_eq!(idx_decoded.entries[1].name.as_deref(), Some("SPR_HOUSE"));
    assert_eq!(idx_decoded.entries[2].name.as_deref(), Some("FONT_SMALL"));
}

#[test]
fn bob_and_boat_lst_resolve_named_directional_and_animation_frames() {
    let pal = [[0, 0, 0], [180, 140, 100], [220, 40, 40]];

    // Synthetische CARRIER.BOB:
    // 0x01F6 + 48 Koerperframes (6 Richtungen x 8 Schritte) + 2 Overlays + ny-Tabelle + 0x01F4 Linktabelle (96 Links = 2 Gruppen)
    let mut bob = Vec::new();
    bob.extend_from_slice(&0x01F6u16.to_le_bytes());
    for i in 0..48u8 {
        bob.extend_from_slice(&build_bob_picture(1, Some(i % 4)));
    }
    // 2 Overlays
    bob.extend_from_slice(&2u16.to_le_bytes());
    bob.extend_from_slice(&build_bob_picture(2, None));
    bob.extend_from_slice(&build_bob_picture(1, None));
    // ny-Tabelle fuer 2 Overlays
    bob.extend_from_slice(&[20u8, 22u8]);
    // Linktabelle (0x01F4 + 96 Eintraege = Gruppe 0 "Unbeladen" + Gruppe 1 "Bier")
    bob.extend_from_slice(&0x01F4u16.to_le_bytes());
    bob.extend_from_slice(&96u16.to_le_bytes());
    for i in 0..96u16 {
        let ov = if i < 48 { 0xFFFF } else { i % 2 };
        bob.extend_from_slice(&ov.to_le_bytes());
    }

    let decoded = decode_bob(&bob, "CARRIER.BOB", Some(&pal), PlayerColorPreset::Blue).unwrap();
    assert!(decoded.warnings.is_empty());
    assert_eq!(decoded.body_frames.len(), 48);
    assert_eq!(decoded.overlay_frames.len(), 2);
    assert_eq!(decoded.raw_links.len(), 96);
    assert_eq!(decoded.named_frames.len(), 96);

    // Gruppe 0, Richtung 0 (West), Schritt 0 -> Unbeladen ohne Overlay
    assert_eq!(decoded.named_frames[0].group_name, "Unbeladen");
    assert_eq!(decoded.named_frames[0].direction_name, "West");
    assert_eq!(decoded.named_frames[0].anim_step, 0);
    assert_eq!(decoded.named_frames[0].overlay_frame_index, None);

    // Gruppe 1, Richtung 3 (Ost), Schritt 2 -> Bier mit Overlay 0 + Komposit-Pixel!
    let idx = 48 + 3 * 8 + 2;
    let f = &decoded.named_frames[idx];
    assert_eq!(f.group_name, "Bier");
    assert_eq!(f.direction_name, "Ost");
    assert_eq!(f.anim_step, 2);
    assert_eq!(f.overlay_frame_index, Some(0));
    assert_eq!(f.overlay_ny, 20);
    assert!(f.composite.width >= 32 && f.composite.height >= 2);
    assert!(f.composite.has_player_color);

    // BOAT.LST testen (1 Boots-Sprite + 1 Boots-Schatten)
    let mut boat_lst = Vec::new();
    boat_lst.extend_from_slice(&0x4E20u16.to_le_bytes());
    boat_lst.extend_from_slice(&2u32.to_le_bytes());
    boat_lst.extend_from_slice(&1u16.to_le_bytes());
    boat_lst.extend_from_slice(&4u16.to_le_bytes());
    boat_lst.extend_from_slice(&build_sample_player_bitmap());
    boat_lst.extend_from_slice(&1u16.to_le_bytes());
    boat_lst.extend_from_slice(&7u16.to_le_bytes());
    boat_lst.extend_from_slice(&build_sample_shadow_bitmap());

    let boat = decode_boat_lst(&boat_lst, Some(&pal), PlayerColorPreset::Yellow).unwrap();
    assert_eq!(boat.frames.len(), 2);
    assert!(!boat.frames[0].is_shadow);
    assert_eq!(boat.frames[0].direction_name, "West");
    assert!(boat.frames[1].is_shadow);
    assert_eq!(boat.frames[1].direction_name, "West");
}

#[test]
fn sound_lst_separates_pcm_and_xmidi_and_enforces_memory_limits() {
    // 1. Roh-PCM (8-Bit 11025 Hz)
    let raw_pcm: Vec<u8> = (0..1102).map(|i| ((i * 7) % 256) as u8).collect();
    // 2. WAV PCM
    let wav_pcm = wrap_pcm_u8_as_wav(&raw_pcm[..500], 22_050, 1);
    // 3. XMIDI (FORM..XDIR mit INFO + CAT ..XMID/FORM..XMID/EVNT)
    let mut xmidi = Vec::new();
    let mut xdir_body = Vec::new();
    push_iff_chunk(&mut xdir_body, b"INFO", &1u16.to_le_bytes());
    xmidi.extend_from_slice(b"FORM");
    xmidi.extend_from_slice(&((4 + xdir_body.len()) as u32).to_be_bytes());
    xmidi.extend_from_slice(b"XDIR");
    xmidi.extend_from_slice(&xdir_body);
    let mut xmid_inner = Vec::new();
    push_iff_chunk(&mut xmid_inner, b"TIMB", &2u16.to_le_bytes());
    push_iff_chunk(
        &mut xmid_inner,
        b"EVNT",
        &[0x90, 0x3C, 0x7F, 0xFF, 0x2F, 0x00],
    );
    let mut form_xmid = Vec::new();
    form_xmid.extend_from_slice(b"FORM");
    form_xmid.extend_from_slice(&((4 + xmid_inner.len()) as u32).to_be_bytes());
    form_xmid.extend_from_slice(b"XMID");
    form_xmid.extend_from_slice(&xmid_inner);
    xmidi.extend_from_slice(b"CAT ");
    xmidi.extend_from_slice(&((4 + form_xmid.len()) as u32).to_be_bytes());
    xmidi.extend_from_slice(b"XMID");
    xmidi.extend_from_slice(&form_xmid);

    // 4. Standard MIDI (MThd)
    let smf = [b'M', b'T', b'h', b'd', 0, 0, 0, 6, 0, 1, 0, 2, 0, 96];

    let mut sound_lst = Vec::new();
    sound_lst.extend_from_slice(&0x4E20u16.to_le_bytes());
    sound_lst.extend_from_slice(&5u32.to_le_bytes());
    // Slot 0: leer
    sound_lst.extend_from_slice(&0u16.to_le_bytes());
    // Slots 1..4
    for payload in [
        raw_pcm.as_slice(),
        wav_pcm.as_slice(),
        xmidi.as_slice(),
        smf.as_slice(),
    ] {
        sound_lst.extend_from_slice(&1u16.to_le_bytes());
        sound_lst.extend_from_slice(&1u16.to_le_bytes()); // BobType 1
        sound_lst.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        sound_lst.extend_from_slice(payload);
    }

    let archive = decode_sound_lst(&sound_lst).unwrap();
    assert!(archive.warnings.is_empty());
    assert_eq!(archive.empty_slots, 1);
    assert_eq!(archive.pcm_samples.len(), 2);
    assert_eq!(archive.xmidi_sequences.len(), 2);

    assert_eq!(
        archive.pcm_samples[0].format,
        AudioFormatKind::PcmRaw8Bit11025
    );
    assert_eq!(archive.pcm_samples[0].sample_rate_hz, Some(11_025));
    assert_eq!(archive.pcm_samples[0].waveform_preview.len(), 64);
    let wrapped = archive.pcm_samples[0].to_wav_bytes().unwrap();
    assert_eq!(&wrapped[0..4], b"RIFF");
    assert_eq!(&wrapped[8..12], b"WAVE");
    assert_eq!(wrapped.len(), 44 + raw_pcm.len());

    assert_eq!(archive.pcm_samples[1].format, AudioFormatKind::WavPcm);
    assert_eq!(archive.pcm_samples[1].sample_rate_hz, Some(22_050));

    assert_eq!(archive.xmidi_sequences[0].format, AudioFormatKind::Xmidi);
    assert_eq!(archive.xmidi_sequences[0].midi_track_count, Some(1));
    assert_eq!(archive.xmidi_sequences[0].midi_timbre_count, Some(2));
    assert!(archive.xmidi_sequences[0].to_wav_bytes().is_none());

    assert_eq!(
        archive.xmidi_sequences[1].format,
        AudioFormatKind::StandardMidi
    );
    assert_eq!(archive.xmidi_sequences[1].midi_track_count, Some(2));

    // Harte Speichergrenze pruefen: Einzel-Eintrag ueber 4 MiB wird sauber abgelehnt!
    let mut oversized = Vec::new();
    oversized.extend_from_slice(&0x4E20u16.to_le_bytes());
    oversized.extend_from_slice(&1u32.to_le_bytes());
    oversized.extend_from_slice(&1u16.to_le_bytes());
    oversized.extend_from_slice(&1u16.to_le_bytes());
    oversized.extend_from_slice(&(10_000_000u32).to_le_bytes());
    assert!(matches!(
        decode_sound_lst(&oversized),
        Err(FormatError::LimitExceeded(_))
    ));
}

#[test]
fn corrupted_inputs_and_creative_voc_fail_or_decode_cleanly_without_panic() {
    // Abgeschnittene IFF-ByteRun1-Datei -> sauberer Truncated-Fehler
    let bad_iff = build_iff(
        b"PBM ",
        16,
        4,
        8,
        0,
        1,
        0,
        &[[10, 20, 30]],
        Some(&[0x05, 0x01]),
    );
    assert!(matches!(
        decode_iff_lbm(&bad_iff, IffDecodeOptions::default()),
        Err(FormatError::Truncated { .. })
    ));

    // Ungueltige BOB-Signatur
    assert!(matches!(
        decode_bob(
            b"\x00\x00\x00\x00",
            "BAD.BOB",
            None,
            PlayerColorPreset::Blue
        ),
        Err(FormatError::InvalidSignature(_))
    ));

    // Creative Voice File (.VOC) mit Blocktyp 1 (11.111 Hz, 8-Bit Mono)
    let mut voc = Vec::new();
    voc.extend_from_slice(b"Creative Voice File\x1A");
    voc.extend_from_slice(&26u16.to_le_bytes()); // data_offset
    voc.extend_from_slice(&0x010Au16.to_le_bytes()); // version 1.10
    voc.extend_from_slice(&0x1129u16.to_le_bytes()); // validity
    // Blocktyp 1: len=6 (2 Header + 4 PCM-Bytes), time_constant=166 (~11.111 Hz), codec=0
    voc.push(1);
    voc.extend_from_slice(&[6, 0, 0]);
    voc.push(166);
    voc.push(0);
    voc.extend_from_slice(&[64, 128, 192, 128]);
    voc.push(0); // Terminator

    let mut lst = Vec::new();
    lst.extend_from_slice(&0x4E20u16.to_le_bytes());
    lst.extend_from_slice(&1u32.to_le_bytes());
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&1u16.to_le_bytes());
    lst.extend_from_slice(&(voc.len() as u32).to_le_bytes());
    lst.extend_from_slice(&voc);

    let sound = decode_sound_lst(&lst).unwrap();
    assert_eq!(sound.pcm_samples.len(), 1);
    assert_eq!(sound.pcm_samples[0].format, AudioFormatKind::CreativeVoc);
    let wav = sound.pcm_samples[0].to_wav_bytes().unwrap();
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(wav.len(), 44 + 4);
}
