//! CLI inspector (`s2-inspect`) for all Settlers II Gold v1.51 binary formats.
//!
//! Usage:
//!   cargo run -p s2-formats --bin s2-inspect -- <file-or-directory>

use s2_formats::{
    BobFile, DetectedFormat, GerFile, GouraudTable, IdxDatArchive, IffImage, LstArchive,
    RemapTable, RtxMission, WldMap, XmidiSong,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Default)]
struct CorpusSummary {
    wld_maps: usize,
    lst_archives: usize,
    idx_archives: usize,
    bob_files: usize,
    iff_images: usize,
    gouraud_tables: usize,
    ger_files: usize,
    rtx_files: usize,
    xmidi_files: usize,
    failures: Vec<String>,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: s2-inspect <file-or-directory>");
        return ExitCode::from(2);
    }

    let target = PathBuf::from(&args[0]);
    if !target.exists() {
        eprintln!("Path does not exist: {}", target.display());
        return ExitCode::from(2);
    }

    if target.is_file() {
        match inspect_single_file(&target, true) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Error inspecting {}: {err}", target.display());
                ExitCode::from(1)
            }
        }
    } else {
        let mut summary = CorpusSummary::default();
        inspect_directory_recursive(&target, &mut summary);
        println!(
            "Corpus summary: WLD={}, LST={}, IDX/DAT={}, BOB={}, LBM/BBM={}, GOU={}, GER={}, RTX={}, XMID={}, failures={}",
            summary.wld_maps,
            summary.lst_archives,
            summary.idx_archives,
            summary.bob_files,
            summary.iff_images,
            summary.gouraud_tables,
            summary.ger_files,
            summary.rtx_files,
            summary.xmidi_files,
            summary.failures.len()
        );
        for f in &summary.failures {
            eprintln!("  FAIL: {f}");
        }
        if summary.failures.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        }
    }
}

fn inspect_directory_recursive(dir: &Path, summary: &mut CorpusSummary) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            inspect_directory_recursive(&path, summary);
            continue;
        }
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

        let res: Result<(), String> = match ext.as_str() {
            "WLD" | "SWD" => fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| WldMap::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                .inspect(|_| summary.wld_maps += 1),
            "LST" => {
                if fname == "AILDRVR.LST" {
                    Ok(())
                } else {
                    fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| LstArchive::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                        .inspect(|_| summary.lst_archives += 1)
                }
            }
            "IDX" => {
                let dat_path = path.with_extension("DAT");
                let dat_alt = path.with_extension("dat");
                let dp = if dat_path.exists() { dat_path } else { dat_alt };
                if dp.exists() {
                    fs::read(&path)
                        .and_then(|ib| fs::read(&dp).map(|db| (ib, db)))
                        .map_err(|e| e.to_string())
                        .and_then(|(ib, db)| {
                            IdxDatArchive::parse(&ib, &db)
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        })
                        .inspect(|_| summary.idx_archives += 1)
                } else {
                    Ok(())
                }
            }
            "BOB" => fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| BobFile::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                .inspect(|_| summary.bob_files += 1),
            "LBM" | "BBM" => fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| IffImage::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                .inspect(|_| summary.iff_images += 1),
            "GER" => fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| GerFile::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                .inspect(|_| summary.ger_files += 1),
            "RTX" => fs::read(&path).map_err(|e| e.to_string()).map(|b| {
                let _ = RtxMission::parse(&b);
                summary.rtx_files += 1;
            }),
            "DAT" => {
                if fname.starts_with("GOU") {
                    fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| {
                            GouraudTable::parse(&b)
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        })
                        .inspect(|_| summary.gouraud_tables += 1)
                } else if fname.starts_with("SNG_") {
                    fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| XmidiSong::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                        .inspect(|_| summary.xmidi_files += 1)
                } else if fname == "REMAP.DAT" {
                    fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| RemapTable::parse(&b).map(|_| ()).map_err(|e| e.to_string()))
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        };

        if let Err(err) = res {
            summary.failures.push(format!("{}: {err}", path.display()));
        }
    }
}

fn inspect_single_file(path: &Path, verbose: bool) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_uppercase();
    let bytes = fs::read(path).map_err(|e| e.to_string())?;

    if ext == "IDX" {
        let dat = fs::read(path.with_extension("DAT")).map_err(|e| e.to_string())?;
        let arc = IdxDatArchive::parse(&bytes, &dat).map_err(|e| e.to_string())?;
        if verbose {
            println!("IDX/DAT archive: {} named entries", arc.entries.len());
            for e in arc.entries.iter().take(10) {
                println!("  {:16} @ {:8} -> {}", e.name, e.offset, e.item.kind_name());
            }
        }
        return Ok(());
    }

    match DetectedFormat::detect(&bytes) {
        DetectedFormat::WldMap => {
            let map = WldMap::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                println!(
                    "WLD Map '{}' by '{}' ({}x{}, {:?}, players={}, HQs={}, harbors={}, animals={}, shifted_hdr={})",
                    map.title,
                    map.author,
                    map.width,
                    map.height,
                    map.landscape,
                    map.player_count,
                    map.valid_hq_starts().len(),
                    map.harbor_spot_count(),
                    map.extra_animals.len(),
                    map.had_shifted_header
                );
            }
        }
        DetectedFormat::LstArchive => {
            let lst = LstArchive::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                println!(
                    "LST Archive: {} total slots, {} used items",
                    lst.items.len(),
                    lst.used_count()
                );
            }
        }
        DetectedFormat::BobSpriteSet => {
            let bob = BobFile::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                println!(
                    "BOB Sprite Set: {} body frames, {} overlays, {} links ({} groups)",
                    bob.body_headers.len(),
                    bob.overlay_headers.len(),
                    bob.links.len(),
                    bob.group_count()
                );
            }
        }
        DetectedFormat::IffPbm => {
            let img = IffImage::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                let active_cycles = img
                    .palette
                    .cycle_ranges
                    .iter()
                    .filter(|r| r.is_active())
                    .count();
                println!(
                    "IFF Image: {}x{} ({} planes, compression={}, active_cycle_ranges={})",
                    img.width, img.height, img.num_planes, img.compression, active_cycles
                );
            }
        }
        DetectedFormat::IffXmidi => {
            let song = XmidiSong::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                let notes: usize = song.tracks.iter().map(|t| t.notes.len()).sum();
                println!(
                    "XMIDI Song: {} tracks, {} total note events",
                    song.tracks.len(),
                    notes
                );
            }
        }
        DetectedFormat::GerBinaryStrings => {
            let ger = GerFile::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                println!("GER Binary String Table: {} strings", ger.string_count());
            }
        }
        DetectedFormat::GouraudTable => {
            let _ = GouraudTable::parse(&bytes).map_err(|e| e.to_string())?;
            if verbose {
                println!("Gouraud 256x256 Shading Table");
            }
        }
        DetectedFormat::PlainTextOrRtx => {
            if ext == "RTX" {
                let rtx = RtxMission::parse(&bytes);
                if verbose {
                    println!(
                        "RTX Mission: map={:?}, bobs={:?}, directives={}",
                        rtx.map_id,
                        rtx.bob_set,
                        rtx.raw_directives.len()
                    );
                }
            } else {
                let ger = GerFile::parse(&bytes).map_err(|e| e.to_string())?;
                if verbose {
                    println!("CP437 Plain Text: {} lines", ger.string_count());
                }
            }
        }
        DetectedFormat::Unknown => {
            return Err("Unrecognized binary format".to_string());
        }
    }
    Ok(())
}
