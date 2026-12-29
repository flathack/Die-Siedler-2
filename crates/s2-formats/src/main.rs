//! Lokaler Dateiformat-Pruefer fuer WLD, LST, IDX/DAT, BOB, LBM/BBM, GER und RTX (Issues #6, #7, #23).
//!
//! Erzeugt rein lokale JSON-Berichte ohne Sammel-Exporte von Originalgrafiken oder -texten.

use s2_formats::{
    inspect_bob, inspect_lst, parse_ger, parse_idx, parse_iff_lbm, parse_rtx, parse_wld,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Serialize)]
struct WldCheckItem {
    group: String,
    file: String,
    ok: bool,
    width: Option<u16>,
    height: Option<u16>,
    landscape_id: Option<u8>,
    start_points_count: usize,
    harbor_spots_count: usize,
    open_notes: Vec<String>,
    error: Option<String>,
}

#[derive(Serialize)]
struct RtxCheckItem {
    file: String,
    map_number: Option<u32>,
    matched_wld: Option<String>,
    commands_count: usize,
    mentions_harbor: bool,
    status: String,
}

#[derive(Serialize)]
struct FamilyReport {
    family: String,
    tested_files: usize,
    succeeded: usize,
    failed: usize,
    notes: Vec<String>,
}

#[derive(Serialize)]
struct LocalInspectionReport {
    wld_total: usize,
    wld_ok: usize,
    wld_items: Vec<WldCheckItem>,
    rtx_total: usize,
    rtx_items: Vec<RtxCheckItem>,
    family_reports: Vec<FamilyReport>,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("Verwendung: s2-formats <PFAD_ZUR_INSTALLATION> [--out <BERICHT.json>]");
        process::exit(if args.is_empty() { 2 } else { 0 });
    }
    let root = PathBuf::from(&args[0]);
    let out_path = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| PathBuf::from(&w[1]));

    // 1. Alle 49 WLD-Dateien in DATA/MAPS..MAPS4 pruefen
    let mut wld_items = Vec::new();
    let mut wld_by_num: BTreeMap<u32, String> = BTreeMap::new();
    for group in ["DATA/MAPS", "DATA/MAPS2", "DATA/MAPS3", "DATA/MAPS4"] {
        let dir = root.join(group);
        if let Ok(rd) = fs::read_dir(&dir) {
            let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
            files.sort();
            for p in files {
                if !p
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("wld"))
                {
                    continue;
                }
                let fname = p.file_name().unwrap().to_string_lossy().into_owned();
                // Extrahiere evtl. MISS200 -> 200 fuer RTX-Zuordnung
                let digits: String = fname.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(num) = digits.parse::<u32>()
                    && group == "DATA/MAPS"
                {
                    wld_by_num.insert(num, format!("{group}/{fname}"));
                }

                match fs::read(&p)
                    .map_err(|e| e.to_string())
                    .and_then(|b| parse_wld(&b).map_err(|e| e.to_string()))
                {
                    Ok(w) => wld_items.push(WldCheckItem {
                        group: group.into(),
                        file: fname,
                        ok: true,
                        width: Some(w.width),
                        height: Some(w.height),
                        landscape_id: Some(w.landscape_id),
                        start_points_count: w.start_points.len(),
                        harbor_spots_count: w.harbor_spots.len(),
                        open_notes: w.open_notes,
                        error: None,
                    }),
                    Err(err) => wld_items.push(WldCheckItem {
                        group: group.into(),
                        file: fname,
                        ok: false,
                        width: None,
                        height: None,
                        landscape_id: None,
                        start_points_count: 0,
                        harbor_spots_count: 0,
                        open_notes: Vec::new(),
                        error: Some(err),
                    }),
                }
            }
        }
    }

    // 2. Alle 30 RTX-Dateien in DATA/MISSIONS pruefen und Zuordnung ehrlich ausweisen
    let mut rtx_items = Vec::new();
    let rtx_dir = root.join("DATA/MISSIONS");
    if let Ok(rd) = fs::read_dir(&rtx_dir) {
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        files.sort();
        for p in files {
            if !p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("rtx"))
            {
                continue;
            }
            let fname = p.file_name().unwrap().to_string_lossy().into_owned();
            if let Ok(bytes) = fs::read(&p) {
                let info = parse_rtx(&bytes);
                let matched_wld = info.map_number.and_then(|n| wld_by_num.get(&n).cloned());
                let status = if matched_wld.is_some() {
                    "eindeutig_zugeordnet".into()
                } else {
                    "ungeklaerte_kartenzuordnung".into()
                };
                rtx_items.push(RtxCheckItem {
                    file: fname,
                    map_number: info.map_number,
                    matched_wld,
                    commands_count: info.commands_count,
                    mentions_harbor: info.mentions_harbor,
                    status,
                });
            }
        }
    }

    // 3. Dateifamilien-Berichte (IDX/DAT, LST, BOB, LBM, BBM, GER)
    let family_reports = vec![
        check_idx_family(&root),
        check_lst_family(&root),
        check_bob_family(&root),
        check_iff_family(&root, "LBM"),
        check_iff_family(&root, "BBM"),
        check_ger_family(&root),
    ];

    let wld_ok = wld_items.iter().filter(|i| i.ok).count();
    let report = LocalInspectionReport {
        wld_total: wld_items.len(),
        wld_ok,
        wld_items,
        rtx_total: rtx_items.len(),
        rtx_items,
        family_reports,
    };

    if let Some(out) = out_path {
        if let Some(parent) = out.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(&report).unwrap();
        fs::write(&out, json).expect("Bericht schreiben");
    }

    println!(
        "WLD-Pruefung: {}/{} erfolgreich | RTX-Dateien: {}",
        report.wld_ok, report.wld_total, report.rtx_total
    );
    for fr in &report.family_reports {
        println!(
            "Familie {:8}: {}/{} erfolgreich",
            fr.family, fr.succeeded, fr.tested_files
        );
    }
}

fn collect_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        let mut items: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        items.sort();
        for p in items {
            if p.is_dir() {
                collect_ext(&p, ext, out);
            } else if p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            {
                out.push(p);
            }
        }
    }
}

fn check_idx_family(root: &Path) -> FamilyReport {
    let mut files = Vec::new();
    collect_ext(&root.join("DATA"), "idx", &mut files);
    let mut ok = 0;
    let mut notes = Vec::new();
    for p in &files {
        let dat = p.with_extension("DAT");
        let dat_len = fs::metadata(&dat).ok().map(|m| m.len() as usize);
        if let Ok(b) = fs::read(p)
            && let Ok(res) = parse_idx(&b, dat_len)
        {
            ok += 1;
            notes.push(format!(
                "{}: {} Eintraege (ungueltige Offsets: {})",
                p.file_name().unwrap().to_string_lossy(),
                res.entry_count,
                res.out_of_bounds_entries
            ));
        }
    }
    FamilyReport {
        family: "IDX/DAT".into(),
        tested_files: files.len(),
        succeeded: ok,
        failed: files.len() - ok,
        notes,
    }
}

fn check_lst_family(root: &Path) -> FamilyReport {
    let mut files = Vec::new();
    collect_ext(&root.join("DATA"), "lst", &mut files);
    let mut ok = 0;
    let mut partial = 0;
    for p in &files {
        if let Ok(b) = fs::read(p)
            && let Ok(res) = inspect_lst(&b)
        {
            ok += 1;
            if res.stopped_early_reason.is_some() {
                partial += 1;
            }
        }
    }
    FamilyReport {
        family: "LST".into(),
        tested_files: files.len(),
        succeeded: ok,
        failed: files.len() - ok,
        notes: vec![format!(
            "Teilweise dekodierte LST-Dateien mit Sonder-Eintragstypen: {partial}"
        )],
    }
}

fn check_bob_family(root: &Path) -> FamilyReport {
    let mut files = Vec::new();
    collect_ext(&root.join("DATA"), "bob", &mut files);
    let mut ok = 0;
    for p in &files {
        if let Ok(b) = fs::read(p)
            && inspect_bob(&b).is_ok()
        {
            ok += 1;
        }
    }
    FamilyReport {
        family: "BOB".into(),
        tested_files: files.len(),
        succeeded: ok,
        failed: files.len() - ok,
        notes: vec!["Signatur 0x01F6 und Bild-/Link-Marker geprueft".into()],
    }
}

fn check_iff_family(root: &Path, ext: &str) -> FamilyReport {
    let mut files = Vec::new();
    collect_ext(&root.join("GFX"), ext, &mut files);
    let mut ok = 0;
    for p in &files {
        if let Ok(b) = fs::read(p)
            && parse_iff_lbm(&b).is_ok()
        {
            ok += 1;
        }
    }
    FamilyReport {
        family: ext.into(),
        tested_files: files.len(),
        succeeded: ok,
        failed: files.len() - ok,
        notes: vec![format!(
            "IFF-FORM-Struktur (BMHD/CMAP/BODY) fuer {ext} geprueft"
        )],
    }
}

fn check_ger_family(root: &Path) -> FamilyReport {
    let mut files = Vec::new();
    collect_ext(&root.join("DATA"), "ger", &mut files);
    let mut ok = 0;
    for p in &files {
        if let Ok(b) = fs::read(p)
            && parse_ger(&b).is_ok()
        {
            ok += 1;
        }
    }
    FamilyReport {
        family: "GER".into(),
        tested_files: files.len(),
        succeeded: ok,
        failed: files.len() - ok,
        notes: vec!["CP437-Texttabellen (0xFDE7) geprueft, keine Originaltexte exportiert".into()],
    }
}
