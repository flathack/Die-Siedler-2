use s2_inventory::scan_directory;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("Verwendung: s2-inventory <PFAD_ZUR_INSTALLATION> [--out <BERICHT.json>]");
        process::exit(if args.is_empty() { 2 } else { 0 });
    }

    let root = PathBuf::from(&args[0]);
    let out_path = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| PathBuf::from(&w[1]));

    match scan_directory(&root) {
        Ok(report) => {
            let json = serde_json::to_string_pretty(&report).expect("JSON-Serialisierung");
            if let Some(out) = out_path {
                if let Some(parent) = out.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Err(err) = fs::write(&out, &json) {
                    eprintln!("Fehler beim Schreiben des Berichts: {err}");
                    process::exit(1);
                }
            }
            println!(
                "Inventar abgeschlossen: {} Dateien ({} Bytes)",
                report.total_files, report.total_bytes
            );
            println!(
                "Karten: MAPS={}, MAPS2={}, MAPS3={}, MAPS4={} | Missionen (RTX): {}",
                report.reference_check.maps_count,
                report.reference_check.maps2_count,
                report.reference_check.maps3_count,
                report.reference_check.maps4_count,
                report.reference_check.missions_rtx_count
            );
            println!(
                "Gold-1.51-Referenz erfuellt: {}",
                report.reference_check.matches_gold_151_reference
            );
            if !report.reference_check.disc_references.is_empty() {
                println!(
                    "Datentraegerverweise: {}",
                    report.reference_check.disc_references.join(", ")
                );
            }
            for hint in &report.reference_check.hints {
                println!("Hinweis: {hint}");
            }
        }
        Err(err) => {
            eprintln!("Fehler: {err}");
            process::exit(1);
        }
    }
}
