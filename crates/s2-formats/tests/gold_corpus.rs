//! Comprehensive unit & integration tests for `s2-formats`:
//! 1. Synthetic clean-room binary vectors for every format & quirk (including shifted WLD block headers).
//! 2. Optional full local Gold 1.51 corpus verification when `S2_GOLD_DIR` is supplied at runtime
//!    (zero proprietary bytes or paths stored in this repository).

use s2_formats::{
    ArchiveItem, BobFile, ColorCycleRange, GerFile, GouraudTable, IdxDatArchive, IffImage,
    LandscapeType, LstArchive, MapAnimal, Palette256, RtxMission, SoundEntry, UndergroundResource,
    WldArea, WldBlocks, WldMap, XmidiSong, WLD_HARBOR_FLAG,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn sample_wld_map() -> WldMap {
    let w = 16u16;
    let h = 16u16;
    let n = (w as usize) * (h as usize);
    let mut heights = vec![5u8; n];
    heights[18] = 12;
    let mut tex_up = vec![0x08u8; n];
    tex_up[34] |= WLD_HARBOR_FLAG;
    let tex_down = vec![0x09u8; n];
    let mut resources = vec![0u8; n];
    resources[20] = UndergroundResource::Coal(6).encode();
    resources[21] = UndergroundResource::Gold(4).encode();
    resources[22] = UndergroundResource::Water(7).encode();
    resources[23] = UndergroundResource::Fish(5).encode();

    let mut hq_x = [0xFFFF; 7];
    let mut hq_y = [0xFFFF; 7];
    hq_x[0] = 4;
    hq_y[0] = 5;
    hq_x[1] = 11;
    hq_y[1] = 10;

    WldMap {
        title: "Hügel der Römer".to_string(),
        author: "CleanRoom".to_string(),
        width: w,
        height: h,
        landscape: LandscapeType::Greenland,
        player_count: 2,
        hq_x,
        hq_y,
        invalid_flag: 0,
        player_faces: [0, 3, 0, 0, 0, 0, 0],
        areas: vec![
            WldArea {
                area_type: 2,
                x: 4,
                y: 5,
                mass: 210,
            };
            250
        ],
        blocks: WldBlocks {
            heights,
            tex_up,
            tex_down,
            roads: vec![0; n],
            object_index: vec![0; n],
            object_type: vec![0; n],
            animals_layer: vec![0; n],
            unknown7: vec![0; n],
            build_sites: vec![4; n],
            unknown9: vec![7; n],
            unknown10: vec![0; n],
            resources,
            gouraud: vec![64; n],
            passability_areas: vec![1; n],
        },
        extra_animals: vec![
            MapAnimal {
                species: 1,
                x: 6,
                y: 7,
            },
            MapAnimal {
                species: 3,
                x: 9,
                y: 8,
            },
        ],
        had_shifted_header: false,
    }
}

#[test]
fn wld_roundtrip_and_shifted_block_header_recovery() {
    let original = sample_wld_map();
    let encoded = original.to_wld_bytes();
    let parsed = WldMap::parse(&encoded).expect("clean WLD roundtrip must parse");
    assert_eq!(parsed.title, "Hügel der Römer");
    assert_eq!(parsed.author, "CleanRoom");
    assert_eq!(parsed.valid_hq_starts().len(), 2);
    assert_eq!(parsed.harbor_spot_count(), 1);
    assert!(parsed.is_harbor_spot(2, 2));
    assert_eq!(parsed.extra_animals.len(), 2);
    assert_eq!(
        UndergroundResource::decode(parsed.blocks.resources[20]),
        UndergroundResource::Coal(6)
    );
    assert_eq!(
        UndergroundResource::decode(parsed.blocks.resources[21]),
        UndergroundResource::Gold(4)
    );
    assert_eq!(
        UndergroundResource::decode(parsed.blocks.resources[22]),
        UndergroundResource::Water(7)
    );
    assert_eq!(
        UndergroundResource::decode(parsed.blocks.resources[23]),
        UndergroundResource::Fish(5)
    );
    assert!(!parsed.had_shifted_header);

    // Simulate AKARTE08-style 2-byte header shift at offset 2342 while block 1 stays at absolute offset!
    let mut shifted = Vec::new();
    shifted.extend_from_slice(&encoded[..2342]);
    shifted.extend_from_slice(&[0x00, 0x00]); // 2-byte shift before 0x2711
    let blk1_off = 2352 + 16 + 256;
    // Truncate last 2 bytes of block 0 so block 1 starts at original blk1_off
    shifted.extend_from_slice(&encoded[2342..blk1_off - 2]);
    shifted.extend_from_slice(&encoded[blk1_off..]);

    let recovered = WldMap::parse(&shifted).expect("shifted WLD header must recover cleanly");
    assert!(recovered.had_shifted_header);
    assert_eq!(recovered.blocks.heights[18], 12);
    assert_eq!(recovered.blocks.tex_down, original.blocks.tex_down);
    assert_eq!(recovered.extra_animals, original.extra_animals);
}

#[test]
fn iff_pbm_byterun1_and_palette_cycling() {
    let mut iff = Vec::new();
    iff.extend_from_slice(b"FORM\x00\x00\x00\x00PBM ");
    // BMHD (4x2, 8 planes, compression=1 ByteRun1)
    iff.extend_from_slice(b"BMHD");
    iff.extend_from_slice(&20u32.to_be_bytes());
    let mut bmhd = [0u8; 20];
    bmhd[0..2].copy_from_slice(&4u16.to_be_bytes());
    bmhd[2..4].copy_from_slice(&2u16.to_be_bytes());
    bmhd[8] = 8;
    bmhd[10] = 1; // ByteRun1
    iff.extend_from_slice(&bmhd);

    // CMAP (768 bytes)
    iff.extend_from_slice(b"CMAP");
    iff.extend_from_slice(&768u32.to_be_bytes());
    for i in 0..=255u8 {
        iff.extend_from_slice(&[i, 255 - i, i / 2]);
    }

    // CRNG active water range 240..243
    iff.extend_from_slice(b"CRNG");
    iff.extend_from_slice(&8u32.to_be_bytes());
    iff.extend_from_slice(&[0x00, 0x00, 0x08, 0x64, 0x00, 0x01, 240, 243]);

    // BODY: ByteRun1 for 8 pixels [240, 240, 240, 240, 10, 11, 12, 13]
    // -3 (0xFD) 240 -> 4x 240; +3 (0x03) 10 11 12 13 -> 4 literals
    let body = [0xFDu8, 240, 0x03, 10, 11, 12, 13];
    iff.extend_from_slice(b"BODY");
    iff.extend_from_slice(&(body.len() as u32).to_be_bytes());
    iff.extend_from_slice(&body);
    iff.push(0); // pad byte

    let form_len = (iff.len() - 8) as u32;
    iff[4..8].copy_from_slice(&form_len.to_be_bytes());

    let parsed = IffImage::parse(&iff).expect("IFF PBM must parse");
    assert_eq!(parsed.width, 4);
    assert_eq!(parsed.height, 2);
    assert_eq!(parsed.pixels, vec![240, 240, 240, 240, 10, 11, 12, 13]);
    assert_eq!(
        parsed.palette.cycle_ranges[0],
        ColorCycleRange {
            rate: 0x0864,
            flags: 1,
            low: 240,
            high: 243,
        }
    );
    let rgba_t0 = parsed.to_rgba(0, false);
    let rgba_t1 = parsed.to_rgba(1, false);
    assert_ne!(
        rgba_t0[..4],
        rgba_t1[..4],
        "water palette index 240 must cycle"
    );
}

#[test]
fn ger_binary_table_and_rtx_script_parsing() {
    // Synthetic 0xFDE7 binary .GER with 2 CP437 strings ("Holzfäller", "Sägewerk")
    let s0 = s2_formats::cp437::encode_cp437_fixed("Holzfäller", 11);
    let s1 = s2_formats::cp437::encode_cp437_fixed("Sägewerk", 9);
    let mut ger = Vec::new();
    ger.extend_from_slice(&0xFDE7u16.to_le_bytes());
    ger.extend_from_slice(&2u16.to_le_bytes());
    ger.extend_from_slice(&1u16.to_le_bytes());
    let payload_len = (8 + s0.len() + s1.len()) as u32;
    ger.extend_from_slice(&payload_len.to_le_bytes());
    ger.extend_from_slice(&8u32.to_le_bytes());
    ger.extend_from_slice(&((8 + s0.len()) as u32).to_le_bytes());
    ger.extend_from_slice(&s0);
    ger.extend_from_slice(&s1);

    match GerFile::parse(&ger).expect("GER table must parse") {
        GerFile::StringTable(strs) => {
            assert_eq!(strs, vec!["Holzfäller", "Sägewerk"]);
        }
        other => panic!("expected StringTable, got {other:?}"),
    }

    let rtx_src = b"[GLOBAL_MAP_SETTINGS]\r\n!GLOBAL_SET_MAP 200\r\n!LOAD_MISSION_TEXTS 1\r\n[MAPCOMMANDS]\r\n!SET_ACT_PLAYER 0\r\n!SET_HOUSE 24, 33, 39\r\n!ADD_WARE 1 15\r\n";
    let rtx = RtxMission::parse(rtx_src);
    assert_eq!(rtx.map_id, Some(200));
    assert_eq!(rtx.mission_text_id, Some(1));
    assert_eq!(rtx.initial_houses.len(), 1);
    assert_eq!(rtx.initial_wares, vec![(0, 1, 15)]);
}

#[test]
fn validates_full_local_gold_151_corpus_when_env_provided() {
    let Ok(gold_dir) = env::var("S2_GOLD_DIR") else {
        return;
    };
    let root = PathBuf::from(gold_dir);
    assert!(root.is_dir(), "S2_GOLD_DIR does not point to a directory");

    let mut files = Vec::new();
    collect_files(&root, &mut files);

    let mut wld_count = 0usize;
    let mut shifted_wlds = 0usize;
    let mut lst_count = 0usize;
    let mut idx_count = 0usize;
    let mut bob_count = 0usize;
    let mut lbm_count = 0usize;
    let mut gou_count = 0usize;
    let mut ger_count = 0usize;
    let mut rtx_count = 0usize;
    let mut sng_count = 0usize;
    let mut sound_pcm_count = 0usize;
    let mut sound_xmid_count = 0usize;

    let default_pal = Palette256::default();

    for path in &files {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_uppercase();
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_uppercase();

        match ext.as_str() {
            "WLD" | "SWD" => {
                let bytes = fs::read(path).unwrap();
                let map = WldMap::parse(&bytes)
                    .unwrap_or_else(|e| panic!("WLD parse failed on {}: {e}", path.display()));
                assert!(map.width >= 32 && map.height >= 32);
                if map.had_shifted_header {
                    shifted_wlds += 1;
                }
                wld_count += 1;
            }
            "LST" if fname != "AILDRVR.LST" => {
                let bytes = fs::read(path).unwrap();
                let lst = LstArchive::parse(&bytes)
                    .unwrap_or_else(|e| panic!("LST parse failed on {}: {e}", path.display()));
                assert!(lst.used_count() > 0);
                if fname == "SOUND.LST" {
                    for item in &lst.items {
                        match item {
                            ArchiveItem::Sound(SoundEntry::Pcm(pcm)) => {
                                assert!(!pcm.samples.is_empty());
                                sound_pcm_count += 1;
                            }
                            ArchiveItem::Sound(SoundEntry::Xmidi(song)) => {
                                assert!(!song.tracks.is_empty());
                                sound_xmid_count += 1;
                            }
                            _ => {}
                        }
                    }
                }
                lst_count += 1;
            }
            "IDX" => {
                let dat_path = path.with_extension("DAT");
                let ib = fs::read(path).unwrap();
                let db = fs::read(&dat_path).unwrap();
                let arc = IdxDatArchive::parse(&ib, &db)
                    .unwrap_or_else(|e| panic!("IDX/DAT failed on {}: {e}", path.display()));
                assert!(!arc.entries.is_empty());
                idx_count += 1;
            }
            "BOB" => {
                let bytes = fs::read(path).unwrap();
                let bob = BobFile::parse(&bytes)
                    .unwrap_or_else(|e| panic!("BOB failed on {}: {e}", path.display()));
                assert_eq!(bob.body_headers.len(), 96);
                assert!(bob.group_count() > 0);
                // Compose all 6 directions for group 0 and player colors 0 & 2
                for dir in 0..6u8 {
                    let (cw, ch, rgba_p0) =
                        bob.render_composed_rgba(0, false, dir, 0, &default_pal, 0);
                    let (_, _, rgba_p2) =
                        bob.render_composed_rgba(0, false, dir, 0, &default_pal, 2);
                    assert_eq!(cw, 32);
                    assert!(ch > 0);
                    assert_ne!(
                        rgba_p0, rgba_p2,
                        "player color remap must differentiate factions"
                    );
                }
                bob_count += 1;
            }
            "LBM" | "BBM" => {
                let bytes = fs::read(path).unwrap();
                let img = IffImage::parse(&bytes)
                    .unwrap_or_else(|e| panic!("IFF failed on {}: {e}", path.display()));
                assert!(img.width > 0 && img.height > 0);
                lbm_count += 1;
            }
            "GER" => {
                let bytes = fs::read(path).unwrap();
                let ger = GerFile::parse(&bytes)
                    .unwrap_or_else(|e| panic!("GER failed on {}: {e}", path.display()));
                assert!(ger.string_count() > 0);
                ger_count += 1;
            }
            "RTX" => {
                let bytes = fs::read(path).unwrap();
                let rtx = RtxMission::parse(&bytes);
                assert!(!rtx.raw_directives.is_empty());
                rtx_count += 1;
            }
            "DAT" if fname.starts_with("GOU") => {
                let bytes = fs::read(path).unwrap();
                let _ = GouraudTable::parse(&bytes).unwrap();
                gou_count += 1;
            }
            "DAT" if fname.starts_with("SNG_") => {
                let bytes = fs::read(path).unwrap();
                let song = XmidiSong::parse(&bytes).unwrap();
                assert!(!song.tracks.is_empty());
                sng_count += 1;
            }
            _ => {}
        }
    }

    assert_eq!(wld_count, 49, "all 49 Gold Edition WLD maps must parse");
    assert!(
        shifted_wlds >= 1,
        "AKARTE08.WLD shifted header must be detected & recovered"
    );
    assert_eq!(lst_count, 52, "all 52 LST archives must parse");
    assert_eq!(idx_count, 4, "all 4 IDX/DAT archives must parse");
    assert_eq!(
        bob_count, 3,
        "JOBS.BOB, CARRIER.BOB, and CARRIER2.BOB must parse"
    );
    assert!(lbm_count >= 40, "all LBM/BBM files must parse");
    assert_eq!(gou_count, 6, "all 6 Gouraud tables must parse");
    assert!(ger_count >= 60, "all GER files must parse");
    assert_eq!(rtx_count, 30, "all 30 RTX mission scripts must parse");
    assert_eq!(sng_count, 14, "all 14 SNG XMIDI tracks must parse");
    assert!(sound_pcm_count >= 50 && sound_xmid_count >= 1);
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                collect_files(&p, out);
            } else {
                out.push(p);
            }
        }
    }
}
