//! Schreibgeschuetztes Inventarwerkzeug zur Klassifizierung lokaler Siedler-2-Dateien.
//!
//! - Fuehrt niemals DOS- oder Windows-Programme aus.
//! - Speichert ausschliesslich relative Pfade (keine absoluten Host-Pfade).
//! - Funktioniert sowohl nativ ueber das Dateisystem als auch im Browser ueber
//!   Dateilisten (`InventoryInputEntry`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Maximale Anzahl Bytes, die pro Datei fuer Formatindizien gelesen werden.
pub const HEADER_SAMPLE_BYTES: usize = 64;

#[derive(Debug, Error)]
pub enum InventoryError {
    #[error("Verzeichnis existiert nicht oder ist kein Ordner: {0}")]
    InvalidRoot(String),
    #[error("Dateisystemfehler: {0}")]
    Io(#[from] std::io::Error),
}

/// Verwendungszweck einer erkannten Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilePurpose {
    MapWorld,
    MissionScript,
    TextTable,
    GraphicsArchive,
    CharacterSprites,
    IndexedArchive,
    BitmapTexture,
    Palette,
    AudioArchive,
    AudioSampleOrSong,
    VideoCutscene,
    Font,
    MaskOrGouraudTable,
    DiscReference,
    ExecutableOrDriver,
    Documentation,
    Configuration,
    Unknown,
}

/// Unterstuetzungsstatus im Importer / Spiel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportStatus {
    /// Parser vorhanden und fuer den lokalen Import vorgesehen.
    Supported,
    /// Struktur bekannt oder in Untersuchung, noch nicht vollstaendig eingebunden.
    Planned,
    /// Optionale lokale Mediendatei (Ton/Video), fuer den Spielbetrieb nicht erforderlich.
    OptionalMedia,
    /// DOS/Windows-Programm oder Treiber — wird bewusst ignoriert und niemals ausgefuehrt.
    IgnoredExecutable,
    /// Metadaten/Datentraegerverweis/Dokumentation — nur zur Information erfasst.
    Informational,
    /// Unbekanntes Format — bleibt im Bericht sichtbar.
    Unknown,
}

/// Formatindizien aus Magic-Bytes und Dateiendung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatHints {
    pub extension: String,
    pub magic_hex: String,
    pub detected_signature: Option<String>,
}

/// Ein einzelner Dateieintrag im Inventarbericht (ohne absoluten Host-Pfad!).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryEntry {
    /// Relativer Pfad mit `/` getrennt.
    pub relative_path: String,
    /// Normalisierter Pfad in Grossbuchstaben fuer case-insensitiven Abgleich.
    pub canonical_path: String,
    pub size_bytes: u64,
    pub format_hints: FormatHints,
    pub purpose: FilePurpose,
    pub support_status: SupportStatus,
    pub notes: Option<String>,
}

/// Eingabe fuer dateisystemunabhaengige Analyse (z. B. aus dem Browser-Importer).
#[derive(Debug, Clone)]
pub struct InventoryInputEntry {
    pub relative_path: String,
    pub size_bytes: u64,
    pub header_bytes: Vec<u8>,
}

/// Gepruefte Gold-1.51-Referenzwerte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceCheck {
    pub maps_count: usize,
    pub maps2_count: usize,
    pub maps3_count: usize,
    pub maps4_count: usize,
    pub missions_rtx_count: usize,
    pub has_data_dir: bool,
    pub has_gfx_dir: bool,
    pub has_video_dir: bool,
    pub disc_references: Vec<String>,
    pub matches_gold_151_reference: bool,
    pub hints: Vec<String>,
}

/// Vollstaendiger, datenschutzfreundlicher Inventarbericht (ohne Host-Pfade).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryReport {
    pub schema_version: u32,
    pub total_files: usize,
    pub total_bytes: u64,
    pub counts_by_purpose: BTreeMap<FilePurpose, usize>,
    pub counts_by_status: BTreeMap<SupportStatus, usize>,
    pub duplicate_canonical_paths: Vec<String>,
    pub reference_check: ReferenceCheck,
    pub entries: Vec<InventoryEntry>,
}

/// Normalisiert einen relativen Pfad auf `/` und entfernt fuehrende `./` oder `/`.
pub fn normalize_relative_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let trimmed = replaced.trim_start_matches("./").trim_start_matches('/');
    trimmed.to_string()
}

/// Liest ein lokales Verzeichnis vollstaendig schreibgeschuetzt ein, ohne Programme auszufuehren.
pub fn scan_directory(root: &Path) -> Result<InventoryReport, InventoryError> {
    if !root.is_dir() {
        return Err(InventoryError::InvalidRoot(
            root.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("<root>")
                .to_string(),
        ));
    }

    let mut inputs = Vec::new();
    collect_files_recursive(root, root, &mut inputs)?;
    Ok(analyze_entries(inputs))
}

fn collect_files_recursive(
    root: &Path,
    dir: &Path,
    out: &mut Vec<InventoryInputEntry>,
) -> Result<(), InventoryError> {
    let mut dir_entries: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    dir_entries.sort();

    for path in dir_entries {
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files_recursive(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            let mut buf = vec![0u8; HEADER_SAMPLE_BYTES.min(meta.len() as usize)];
            if !buf.is_empty() {
                if let Ok(mut file) = File::open(&path) {
                    let n = file.read(&mut buf).unwrap_or(0);
                    buf.truncate(n);
                } else {
                    buf.clear();
                }
            }
            out.push(InventoryInputEntry {
                relative_path: normalize_relative_path(&rel),
                size_bytes: meta.len(),
                header_bytes: buf,
            });
        }
    }
    Ok(())
}

/// Analysiert eine Liste von Datei-Metadaten (nativ oder im Browser).
pub fn analyze_entries(mut inputs: Vec<InventoryInputEntry>) -> InventoryReport {
    inputs.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

    let mut seen_canonical: BTreeMap<String, usize> = BTreeMap::new();
    let mut entries = Vec::with_capacity(inputs.len());
    let mut counts_by_purpose: BTreeMap<FilePurpose, usize> = BTreeMap::new();
    let mut counts_by_status: BTreeMap<SupportStatus, usize> = BTreeMap::new();
    let mut total_bytes = 0u64;

    for input in inputs {
        let rel = normalize_relative_path(&input.relative_path);
        let canonical = rel.to_ascii_uppercase();
        *seen_canonical.entry(canonical.clone()).or_insert(0) += 1;

        let entry = classify_file(&rel, &canonical, input.size_bytes, &input.header_bytes);
        total_bytes = total_bytes.saturating_add(entry.size_bytes);
        *counts_by_purpose.entry(entry.purpose).or_insert(0) += 1;
        *counts_by_status.entry(entry.support_status).or_insert(0) += 1;
        entries.push(entry);
    }

    let duplicate_canonical_paths: Vec<String> = seen_canonical
        .into_iter()
        .filter_map(|(k, v)| if v > 1 { Some(k) } else { None })
        .collect();

    let reference_check = build_reference_check(&entries);

    InventoryReport {
        schema_version: 1,
        total_files: entries.len(),
        total_bytes,
        counts_by_purpose,
        counts_by_status,
        duplicate_canonical_paths,
        reference_check,
        entries,
    }
}

fn format_magic_hex(header: &[u8]) -> String {
    let slice = &header[..header.len().min(16)];
    let mut out = String::with_capacity(slice.len() * 2);
    for b in slice {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

fn detect_signature(header: &[u8]) -> Option<String> {
    if header.starts_with(b"WORLD_V1.0") {
        return Some("S2_WORLD_V1.0".to_string());
    }
    if header.len() >= 12 && &header[0..4] == b"FORM" {
        let form_type = String::from_utf8_lossy(&header[8..12]).trim().to_string();
        return Some(format!("IFF_FORM_{}", form_type));
    }
    if header.starts_with(b"SMK2") || header.starts_with(b"SMK4") {
        return Some(String::from_utf8_lossy(&header[0..4]).to_string());
    }
    if header.len() >= 2 && header[0] == 0x20 && header[1] == 0x4E {
        return Some("S2_LST_ARCHIVE".to_string());
    }
    if header.len() >= 2 && header[0] == 0xE7 && header[1] == 0xFD {
        return Some("S2_GER_TEXT_TABLE".to_string());
    }
    if header.len() >= 2 && header[0] == 0xF6 && header[1] == 0x01 {
        return Some("S2_BOB_SPRITE_ARCHIVE".to_string());
    }
    if header.starts_with(b"MZ") {
        return Some("DOS_OR_PE_MZ".to_string());
    }
    if header.starts_with(b"FILE \"") {
        return Some("CUE_SHEET_DISC_REF".to_string());
    }
    if header.starts_with(b"[GLOBAL_MAP_SETTINGS]") {
        return Some("S2_RTX_MISSION_INI".to_string());
    }
    if header.starts_with(b"#") && header.iter().all(|&b| b >= 0x09) {
        return Some("TEXT_COMMENT_SCRIPT".to_string());
    }
    None
}

fn classify_file(
    relative_path: &str,
    canonical_path: &str,
    size_bytes: u64,
    header: &[u8],
) -> InventoryEntry {
    let ext = Path::new(canonical_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let detected_signature = detect_signature(header);
    let magic_hex = format_magic_hex(header);

    let (purpose, support_status, notes) = match ext.as_str() {
        "WLD" | "SWD" => (
            FilePurpose::MapWorld,
            SupportStatus::Supported,
            if detected_signature.as_deref() == Some("S2_WORLD_V1.0") {
                None
            } else {
                Some("Abweichende WLD-Signatur — genauere Pruefung erforderlich".to_string())
            },
        ),
        "RTX" => (
            FilePurpose::MissionScript,
            SupportStatus::Supported,
            Some(
                "Missions-/Szenariokonfiguration (Zuordnung zu Karten separat pruefen)".to_string(),
            ),
        ),
        "GER" | "ENG" => (FilePurpose::TextTable, SupportStatus::Supported, None),
        "LST" => {
            if canonical_path.contains("SOUNDDAT/") {
                (
                    FilePurpose::AudioArchive,
                    SupportStatus::OptionalMedia,
                    Some("Lokales Audio-Archiv (optional, Spiel laeuft auch ohne)".to_string()),
                )
            } else {
                (FilePurpose::GraphicsArchive, SupportStatus::Supported, None)
            }
        }
        "BOB" => (
            FilePurpose::CharacterSprites,
            SupportStatus::Supported,
            None,
        ),
        "IDX" => (
            FilePurpose::IndexedArchive,
            SupportStatus::Supported,
            Some("Indexdatei fuer zugehoerige DAT-Datei".to_string()),
        ),
        "DAT" => {
            if canonical_path.contains("TEXTURES/")
                || canonical_path.contains("MASKS/")
                || canonical_path.contains("REMAP")
            {
                (
                    FilePurpose::MaskOrGouraudTable,
                    SupportStatus::Planned,
                    None,
                )
            } else if canonical_path.ends_with("RESOURCE.DAT")
                || canonical_path.ends_with("EDITRES.DAT")
            {
                (FilePurpose::IndexedArchive, SupportStatus::Supported, None)
            } else if canonical_path.contains("ANIMDAT/") {
                (FilePurpose::GraphicsArchive, SupportStatus::Planned, None)
            } else {
                (
                    FilePurpose::MaskOrGouraudTable,
                    SupportStatus::Planned,
                    None,
                )
            }
        }
        "LBM" => (FilePurpose::BitmapTexture, SupportStatus::Supported, None),
        "BBM" => (FilePurpose::Palette, SupportStatus::Supported, None),
        "FNT" => (FilePurpose::Font, SupportStatus::Planned, None),
        "SMK" => (
            FilePurpose::VideoCutscene,
            SupportStatus::OptionalMedia,
            Some("Smacker-Video (optional, ueberspringbar)".to_string()),
        ),
        "XMI" | "MID" | "WAV" | "VOC" | "SAM" | "SNG" => (
            FilePurpose::AudioSampleOrSong,
            SupportStatus::OptionalMedia,
            None,
        ),
        "GOG" | "INS" | "CUE" | "BIN" | "ISO" => (
            FilePurpose::DiscReference,
            SupportStatus::Informational,
            Some(
                "CD-/Datentraegerabbild oder CUE-Verweis (nicht benoetigt fuer Spielbetrieb)"
                    .to_string(),
            ),
        ),
        "EXE" | "BAT" | "COM" | "DLL" | "DRV" | "MDI" | "DIG" | "VXD" => (
            FilePurpose::ExecutableOrDriver,
            SupportStatus::IgnoredExecutable,
            Some("Ausfuehrbares Programm/Treiber — wird niemals gestartet".to_string()),
        ),
        "TXT" | "DOC" | "PDF" | "HTM" | "HTML" => (
            FilePurpose::Documentation,
            SupportStatus::Informational,
            None,
        ),
        "INI" | "CFG" | "SCR" | "VMC" | "INFO" | "SCRIPT" | "HASHDB" | "CONF" => (
            FilePurpose::Configuration,
            SupportStatus::Informational,
            None,
        ),
        _ => {
            if canonical_path.starts_with("DATA/SOUNDDAT/SAM/")
                || canonical_path.starts_with("DATA/SOUNDDAT/SNG/")
            {
                (
                    FilePurpose::AudioSampleOrSong,
                    SupportStatus::OptionalMedia,
                    None,
                )
            } else if canonical_path.starts_with("DOSBOX/")
                || canonical_path.starts_with("DRIVERS/")
            {
                (
                    FilePurpose::ExecutableOrDriver,
                    SupportStatus::IgnoredExecutable,
                    Some("Laufzeitumgebung/Treiber — ignoriert".to_string()),
                )
            } else {
                (
                    FilePurpose::Unknown,
                    SupportStatus::Unknown,
                    Some("Unbekannter Dateityp — zur manuellen Pruefung vermerkt".to_string()),
                )
            }
        }
    };

    InventoryEntry {
        relative_path: relative_path.to_string(),
        canonical_path: canonical_path.to_string(),
        size_bytes,
        format_hints: FormatHints {
            extension: ext,
            magic_hex,
            detected_signature,
        },
        purpose,
        support_status,
        notes,
    }
}

fn build_reference_check(entries: &[InventoryEntry]) -> ReferenceCheck {
    let mut maps_count = 0usize;
    let mut maps2_count = 0usize;
    let mut maps3_count = 0usize;
    let mut maps4_count = 0usize;
    let mut missions_rtx_count = 0usize;
    let mut has_data_dir = false;
    let mut has_gfx_dir = false;
    let mut has_video_dir = false;
    let mut disc_references = Vec::new();

    for e in entries {
        let p = &e.canonical_path;
        if p.starts_with("DATA/") {
            has_data_dir = true;
        }
        if p.starts_with("GFX/") {
            has_gfx_dir = true;
        }
        if p.starts_with("VIDEO/") {
            has_video_dir = true;
        }
        if e.purpose == FilePurpose::DiscReference {
            disc_references.push(e.relative_path.clone());
        }
        if p.ends_with(".WLD") {
            if p.starts_with("DATA/MAPS/") && !p["DATA/MAPS/".len()..].contains('/') {
                maps_count += 1;
            } else if p.starts_with("DATA/MAPS2/") && !p["DATA/MAPS2/".len()..].contains('/') {
                maps2_count += 1;
            } else if p.starts_with("DATA/MAPS3/") && !p["DATA/MAPS3/".len()..].contains('/') {
                maps3_count += 1;
            } else if p.starts_with("DATA/MAPS4/") && !p["DATA/MAPS4/".len()..].contains('/') {
                maps4_count += 1;
            }
        }
        if p.starts_with("DATA/MISSIONS/")
            && !p["DATA/MISSIONS/".len()..].contains('/')
            && p.ends_with(".RTX")
        {
            missions_rtx_count += 1;
        }
    }

    let mut hints = Vec::new();
    let expected = [
        ("DATA/MAPS", maps_count, 10),
        ("DATA/MAPS2", maps2_count, 9),
        ("DATA/MAPS3", maps3_count, 18),
        ("DATA/MAPS4", maps4_count, 12),
    ];
    for (label, actual, want) in expected {
        if actual != want {
            hints.push(format!(
                "{label}: {actual} WLD-Dateien gefunden (Gold-1.51-Referenz erwartet {want})"
            ));
        }
    }
    if missions_rtx_count != 30 {
        hints.push(format!(
            "DATA/MISSIONS: {missions_rtx_count} RTX-Dateien gefunden (Gold-1.51-Referenz erwartet 30)"
        ));
    }
    if !has_data_dir {
        hints.push("Verzeichnis DATA fehlt".to_string());
    }
    if !has_gfx_dir {
        hints.push("Verzeichnis GFX fehlt".to_string());
    }
    if !has_video_dir {
        hints.push("Verzeichnis VIDEO fehlt (optionale Videos nicht vorhanden)".to_string());
    }

    let matches_gold_151_reference = maps_count == 10
        && maps2_count == 9
        && maps3_count == 18
        && maps4_count == 12
        && missions_rtx_count == 30
        && has_data_dir
        && has_gfx_dir;

    ReferenceCheck {
        maps_count,
        maps2_count,
        maps3_count,
        maps4_count,
        missions_rtx_count,
        has_data_dir,
        has_gfx_dir,
        has_video_dir,
        disc_references,
        matches_gold_151_reference,
        hints,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn synthetic_gold_reference_structure_matches_counts() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let create = |rel: &str, bytes: &[u8]| {
            let full = root.join(rel);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            let mut f = File::create(full).unwrap();
            f.write_all(bytes).unwrap();
        };

        for i in 0..10 {
            create(&format!("DATA/MAPS/M{i:02}.WLD"), b"WORLD_V1.0Test");
        }
        for i in 0..9 {
            create(&format!("DATA/MAPS2/W{i:02}.WLD"), b"WORLD_V1.0Test");
        }
        for i in 0..18 {
            create(&format!("DATA/MAPS3/A{i:02}.WLD"), b"WORLD_V1.0Test");
        }
        for i in 0..12 {
            create(&format!("DATA/MAPS4/K{i:02}.WLD"), b"WORLD_V1.0Test");
        }
        for i in 0..30 {
            create(
                &format!("DATA/MISSIONS/MIS_{i:04}.RTX"),
                b"[GLOBAL_MAP_SETTINGS]\r\n",
            );
        }
        create("GFX/PALETTE/PAL5.BBM", b"FORM\x00\x00\x00\x04PBM ");
        create("VIDEO/INTRO.SMK", b"SMK2\x00\x00\x00\x00");
        create("S2.EXE", b"MZ\x90\x00");
        create("SETTLERS2.ins", b"FILE \"SETTLERS2.gog\" BINARY\r\n");
        create("MYSTERY.XYZ", b"\xde\xad\xbe\xef");

        let report = scan_directory(root).unwrap();
        assert!(report.reference_check.matches_gold_151_reference);
        assert_eq!(report.reference_check.maps_count, 10);
        assert_eq!(report.reference_check.maps2_count, 9);
        assert_eq!(report.reference_check.maps3_count, 18);
        assert_eq!(report.reference_check.maps4_count, 12);
        assert_eq!(report.reference_check.missions_rtx_count, 30);
        assert_eq!(
            report.reference_check.disc_references,
            vec!["SETTLERS2.ins"]
        );

        let exe = report
            .entries
            .iter()
            .find(|e| e.relative_path == "S2.EXE")
            .unwrap();
        assert_eq!(exe.purpose, FilePurpose::ExecutableOrDriver);
        assert_eq!(exe.support_status, SupportStatus::IgnoredExecutable);

        let unk = report
            .entries
            .iter()
            .find(|e| e.relative_path == "MYSTERY.XYZ")
            .unwrap();
        assert_eq!(unk.purpose, FilePurpose::Unknown);
        assert_eq!(unk.support_status, SupportStatus::Unknown);

        // Sicherstellen, dass kein absoluter Host-Pfad im JSON landet.
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains(&root.to_string_lossy().to_string()));
    }

    #[test]
    fn deviations_produce_helpful_hints_and_detect_duplicates() {
        let report = analyze_entries(vec![
            InventoryInputEntry {
                relative_path: "data/maps/test.wld".into(),
                size_bytes: 16,
                header_bytes: b"WORLD_V1.0".to_vec(),
            },
            InventoryInputEntry {
                relative_path: "DATA/MAPS/TEST.WLD".into(),
                size_bytes: 16,
                header_bytes: b"WORLD_V1.0".to_vec(),
            },
        ]);
        assert!(!report.reference_check.matches_gold_151_reference);
        assert!(!report.reference_check.hints.is_empty());
        assert_eq!(
            report.duplicate_canonical_paths,
            vec!["DATA/MAPS/TEST.WLD".to_string()]
        );
    }
}
