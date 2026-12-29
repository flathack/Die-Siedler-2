//! Versionierte Spielstaende mit Pruefsumme und externer Kartenreferenz (Issue #16).
//!
//! Enthaelt niemals lokale Medien oder Originaldateien.

use crate::Simulation;
use crate::rng::StateHasher;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SAVE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum SaveError {
    #[error("Spielstand konnte nicht gelesen werden: {0}")]
    ParseFailed(String),
    #[error("Nicht unterstuetzte Spielstand-Version {found} (erwartet {expected})")]
    UnsupportedVersion { found: u32, expected: u32 },
    #[error("Spielstand ist beschaedigt (Pruefsumme stimmt nicht ueberein)")]
    ChecksumMismatch,
    #[error("Kartenreferenz stimmt nicht ueberein: benoetigt '{required}', geladen '{loaded}'")]
    MapMismatch { required: String, loaded: String },
}

/// Referenz auf die zugrundeliegende Karte (ohne eingebettete Originaldaten!).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapReference {
    pub source_id: String,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub requires_local_import: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveGameEnvelope {
    pub schema_version: u32,
    pub map_ref: MapReference,
    pub tick: u64,
    pub state_hash: u64,
    pub payload_checksum: u64,
    pub simulation_json: String,
}

fn checksum_str(s: &str) -> u64 {
    let mut h = StateHasher::new();
    h.write_bytes(s.as_bytes());
    h.finish()
}

/// Serialisiert eine laufende Simulation in einen pruefsummengeschuetzten JSON-Spielstand.
pub fn serialize_save(sim: &Simulation) -> Result<String, SaveError> {
    let simulation_json =
        serde_json::to_string(sim).map_err(|e| SaveError::ParseFailed(e.to_string()))?;
    let payload_checksum = checksum_str(&simulation_json);
    let envelope = SaveGameEnvelope {
        schema_version: SAVE_SCHEMA_VERSION,
        map_ref: MapReference {
            source_id: sim.map.source_id.clone(),
            name: sim.map.name.clone(),
            width: sim.map.width,
            height: sim.map.height,
            requires_local_import: !sim.map.source_id.starts_with("builtin:")
                && !sim.map.source_id.starts_with("editor:"),
        },
        tick: sim.tick,
        state_hash: sim.state_hash(),
        payload_checksum,
        simulation_json,
    };
    serde_json::to_string_pretty(&envelope).map_err(|e| SaveError::ParseFailed(e.to_string()))
}

/// Prueft und laedt einen Spielstand, optional mit Abgleich gegen eine erwartete Karten-ID.
pub fn deserialize_save(
    raw: &str,
    expected_map_source_id: Option<&str>,
) -> Result<(Simulation, MapReference), SaveError> {
    let env: SaveGameEnvelope =
        serde_json::from_str(raw).map_err(|e| SaveError::ParseFailed(e.to_string()))?;
    if env.schema_version != SAVE_SCHEMA_VERSION {
        return Err(SaveError::UnsupportedVersion {
            found: env.schema_version,
            expected: SAVE_SCHEMA_VERSION,
        });
    }
    let actual_checksum = checksum_str(&env.simulation_json);
    if actual_checksum != env.payload_checksum {
        return Err(SaveError::ChecksumMismatch);
    }
    if let Some(expected) = expected_map_source_id
        && env.map_ref.source_id != expected
    {
        return Err(SaveError::MapMismatch {
            required: env.map_ref.source_id,
            loaded: expected.to_string(),
        });
    }

    let sim: Simulation = serde_json::from_str(&env.simulation_json)
        .map_err(|e| SaveError::ParseFailed(e.to_string()))?;
    if sim.tick != env.tick || sim.state_hash() != env.state_hash {
        return Err(SaveError::ChecksumMismatch);
    }
    Ok((sim, env.map_ref))
}
