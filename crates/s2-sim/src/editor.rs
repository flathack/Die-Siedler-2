//! Karteneditor mit Pinseln, Rueckgaengig/Wiederholen, Startplatzpruefung und Testspiel (Issue #25).

use crate::map::{StartPoint, WorldMap};
use crate::types::{
    BuildSiteQuality, LandscapeTheme, MapObject, ResourceDeposit, ResourceKind, Terrain, TileCoord,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "brush", rename_all = "snake_case")]
pub enum EditorBrush {
    RaiseElevation { delta: i8 },
    SetTerrain { terrain: Terrain },
    PaintForest { stage: u8 },
    PaintStone { remaining: u8 },
    ClearObject,
    PaintResource { kind: ResourceKind, amount: u8 },
    ClearResource,
    ToggleHarborSpot { enabled: bool },
    SetStartPoint { slot: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorValidationIssue {
    pub severity: ValidationSeverity,
    pub code: String,
    pub message: String,
    pub location: Option<TileCoord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorValidationReport {
    pub valid: bool,
    pub issues: Vec<EditorValidationIssue>,
    pub resource_summary_per_start: Vec<BTreeMap<String, usize>>,
}

/// Versioniertes Austauschformat fuer eigene Karten und Szenarien.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomMapExchange {
    pub format_version: u32,
    pub map: WorldMap,
}

#[derive(Debug, Clone)]
pub struct MapEditor {
    map: WorldMap,
    undo_stack: Vec<WorldMap>,
    redo_stack: Vec<WorldMap>,
    max_history: usize,
}

impl MapEditor {
    pub fn new(width: u16, height: u16, name: impl Into<String>, theme: LandscapeTheme) -> Self {
        let mut map = WorldMap::new(name, "editor:draft", width, height, theme);
        map.recompute_all_build_sites();
        Self {
            map,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: 64,
        }
    }

    pub fn from_map(map: WorldMap) -> Self {
        Self {
            map,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: 64,
        }
    }

    pub fn map(&self) -> &WorldMap {
        &self.map
    }

    pub fn map_clone_for_testplay(&self) -> WorldMap {
        self.map.clone()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.map.clone());
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn apply_brush(&mut self, center: TileCoord, radius: u8, brush: EditorBrush) -> bool {
        if !self.map.in_bounds(center) {
            return false;
        }
        self.push_undo();

        match brush {
            EditorBrush::SetStartPoint { slot } => {
                self.map.start_points.retain(|sp| sp.slot != slot);
                self.map.start_points.push(StartPoint {
                    slot,
                    coord: center,
                });
                self.map.start_points.sort_by_key(|sp| sp.slot);
            }
            EditorBrush::ToggleHarborSpot { enabled } => {
                if let Some(t) = self.map.tile_mut(center) {
                    t.harbor_spot = enabled;
                }
            }
            other => {
                let coords = self.map.tiles_in_radius(center, radius);
                for c in coords {
                    if let Some(t) = self.map.tile_mut(c) {
                        match &other {
                            EditorBrush::RaiseElevation { delta } => {
                                let next = (t.elevation as i16 + *delta as i16).clamp(1, 30) as u8;
                                t.elevation = next;
                            }
                            EditorBrush::SetTerrain { terrain } => {
                                t.terrain = *terrain;
                                if terrain.is_water() {
                                    t.object = MapObject::None;
                                    t.harbor_spot = false;
                                }
                            }
                            EditorBrush::PaintForest { stage } => {
                                if t.terrain.is_passable_land() && !t.terrain.is_mountain() {
                                    t.object = MapObject::Tree {
                                        stage: (*stage).clamp(1, 3),
                                    };
                                }
                            }
                            EditorBrush::PaintStone { remaining } => {
                                if t.terrain.is_passable_land() {
                                    t.object = MapObject::Stone {
                                        remaining: (*remaining).clamp(1, 6),
                                    };
                                }
                            }
                            EditorBrush::ClearObject => {
                                t.object = MapObject::None;
                            }
                            EditorBrush::PaintResource { kind, amount } => {
                                t.resource = Some(ResourceDeposit {
                                    kind: *kind,
                                    amount: *amount,
                                    discovered: false,
                                });
                            }
                            EditorBrush::ClearResource => {
                                t.resource = None;
                            }
                            EditorBrush::ToggleHarborSpot { .. }
                            | EditorBrush::SetStartPoint { .. } => {}
                        }
                    }
                }
            }
        }

        self.map.recompute_all_build_sites();
        true
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.map.clone());
            self.map = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.map.clone());
            self.map = next;
            true
        } else {
            false
        }
    }

    /// Prueft Startplaetze (Ueberlappung, Burgplatz, Erreichbarkeit) und Hafenplaetze.
    pub fn validate(&self) -> EditorValidationReport {
        let mut issues = Vec::new();

        if self.map.start_points.is_empty() {
            issues.push(EditorValidationIssue {
                severity: ValidationSeverity::Error,
                code: "NO_START_POINTS".into(),
                message: "Mindestens ein Spieler-Startplatz muss gesetzt sein.".into(),
                location: None,
            });
        }

        for (i, sp) in self.map.start_points.iter().enumerate() {
            if !self.map.is_valid_start_position(sp.coord) {
                issues.push(EditorValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: "START_NOT_CASTLE_SITE".into(),
                    message: format!(
                        "Startplatz {} liegt nicht auf einem freien Burgbauplatz.",
                        sp.slot + 1
                    ),
                    location: Some(sp.coord),
                });
            }
            // Pruefe Erreichbarkeit (mindestens 12 begehbare Felder um den Startplatz).
            let reachable = self.count_reachable_land(sp.coord, 40);
            if reachable < 12 {
                issues.push(EditorValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: "START_UNREACHABLE_AREA".into(),
                    message: format!(
                        "Startplatz {} hat keinen ausreichenden erreichbaren Zugang ({reachable} Felder).",
                        sp.slot + 1
                    ),
                    location: Some(sp.coord),
                });
            }
            // Ueberlappung mit anderen Startplaetzen (Mindestabstand 8 Felder).
            for other in &self.map.start_points[i + 1..] {
                let d = WorldMap::distance(sp.coord, other.coord);
                if d < 8 {
                    issues.push(EditorValidationIssue {
                        severity: ValidationSeverity::Error,
                        code: "START_OVERLAP".into(),
                        message: format!(
                            "Startplatz {} und Startplatz {} ueberlappen sich (Abstand {d} < 8).",
                            sp.slot + 1,
                            other.slot + 1
                        ),
                        location: Some(other.coord),
                    });
                }
            }
        }

        // Pruefe alle gesetzten Hafenplaetze.
        for y in 0..self.map.height {
            for x in 0..self.map.width {
                let c = TileCoord::new(x, y);
                let t = self.map.tile(c).unwrap();
                if t.harbor_spot {
                    let q = self.map.evaluate_site_geometry(c);
                    if q != Ok(BuildSiteQuality::Harbor) {
                        issues.push(EditorValidationIssue {
                            severity: ValidationSeverity::Error,
                            code: "INVALID_HARBOR_SPOT".into(),
                            message: format!(
                                "Hafenplatz bei ({x},{y}) ist ungueltig (braucht flache Kueste + Wasser in Reichweite)."
                            ),
                            location: Some(c),
                        });
                    }
                }
            }
        }

        let valid = !issues
            .iter()
            .any(|i| i.severity == ValidationSeverity::Error);

        EditorValidationReport {
            valid,
            issues,
            resource_summary_per_start: self.map.resource_summary_per_start(12),
        }
    }

    fn count_reachable_land(&self, start: TileCoord, cap: usize) -> usize {
        if !self
            .map
            .tile(start)
            .is_some_and(|t| t.terrain.is_passable_land())
        {
            return 0;
        }
        let mut seen = BTreeSet::new();
        let mut q = VecDeque::new();
        seen.insert(start);
        q.push_back(start);
        while let Some(u) = q.pop_front() {
            if seen.len() >= cap {
                break;
            }
            for (_, v) in self.map.neighbors(u) {
                if !seen.contains(&v)
                    && self
                        .map
                        .tile(v)
                        .is_some_and(|t| t.terrain.is_passable_land())
                    && self.map.is_road_edge_valid(u, v).is_ok()
                {
                    seen.insert(v);
                    q.push_back(v);
                }
            }
        }
        seen.len()
    }

    pub fn export_json(&self) -> Result<String, serde_json::Error> {
        let exchange = CustomMapExchange {
            format_version: 1,
            map: self.map.clone(),
        };
        serde_json::to_string_pretty(&exchange)
    }

    pub fn import_json(raw: &str) -> Result<Self, String> {
        let exchange: CustomMapExchange =
            serde_json::from_str(raw).map_err(|e| format!("Ungueltiges Kartenformat: {e}"))?;
        if exchange.format_version != 1 {
            return Err(format!(
                "Nicht unterstuetzte Kartenversion {}",
                exchange.format_version
            ));
        }
        Ok(Self::from_map(exchange.map))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_brushes_undo_redo_validation_and_roundtrip_work() {
        let mut editor = MapEditor::new(24, 24, "Eigene Testkarte", LandscapeTheme::Greenland);
        assert!(!editor.validate().valid);

        editor.apply_brush(
            TileCoord::new(6, 6),
            0,
            EditorBrush::SetStartPoint { slot: 0 },
        );
        editor.apply_brush(
            TileCoord::new(10, 6),
            0,
            EditorBrush::SetStartPoint { slot: 1 },
        );
        let rep_overlap = editor.validate();
        assert!(!rep_overlap.valid);
        assert!(rep_overlap.issues.iter().any(|i| i.code == "START_OVERLAP"));

        // Undo entfernt den zu nahen zweiten Startplatz
        assert!(editor.undo());
        assert!(editor.validate().valid);

        // Redo stellt ihn wieder her
        assert!(editor.redo());
        assert!(!editor.validate().valid);

        // Korrekt weiter weg setzen + ungueltigen Hafen ohne Wasser testen
        editor.apply_brush(
            TileCoord::new(18, 18),
            0,
            EditorBrush::SetStartPoint { slot: 1 },
        );
        editor.apply_brush(
            TileCoord::new(12, 12),
            0,
            EditorBrush::ToggleHarborSpot { enabled: true },
        );
        let rep_harbor = editor.validate();
        assert!(
            rep_harbor
                .issues
                .iter()
                .any(|i| i.code == "INVALID_HARBOR_SPOT"
                    && i.location == Some(TileCoord::new(12, 12)))
        );

        // Hafen wieder entfernen -> gueltig + Export/Import unveraendert
        editor.apply_brush(
            TileCoord::new(12, 12),
            0,
            EditorBrush::ToggleHarborSpot { enabled: false },
        );
        assert!(editor.validate().valid);

        let exported = editor.export_json().unwrap();
        let reimported = MapEditor::import_json(&exported).unwrap();
        assert_eq!(editor.map(), reimported.map());
    }
}
