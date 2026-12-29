//! Freies Spiel, Szenarioregeln, Missionsziele und Kampagnenfortschritt (Issues #22 & #23).

use crate::types::{
    AiDifficulty, BuildingKind, DiplomaticRelation, Faction, PlayerId, TileCoord, VictoryCondition,
    WareKind,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartStockPreset {
    VerticalSliceDemo,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartPositionMode {
    FixedOrder,
    RandomSeeded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSetup {
    pub id: PlayerId,
    pub name: String,
    pub faction: Faction,
    pub team: u8,
    pub is_ai: bool,
    #[serde(default)]
    pub ai_difficulty: AiDifficulty,
    pub color_hex: String,
}

/// Konfiguration fuer eine Partie im freien Spiel (Issue #22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreePlayConfig {
    pub seed: u64,
    pub players: Vec<PlayerSetup>,
    pub stock_preset: StartStockPreset,
    pub fog_of_war: bool,
    pub start_position_mode: StartPositionMode,
    pub victory: VictoryCondition,
    pub harbors_allowed: bool,
}

impl FreePlayConfig {
    pub fn standalone_demo() -> Self {
        Self {
            seed: 2026_0001,
            players: vec![PlayerSetup {
                id: 0,
                name: "Roemischer Siedler".into(),
                faction: Faction::Romans,
                team: 1,
                is_ai: false,
                ai_difficulty: AiDifficulty::Normal,
                color_hex: "#2f6fed".into(),
            }],
            stock_preset: StartStockPreset::VerticalSliceDemo,
            fog_of_war: false,
            start_position_mode: StartPositionMode::FixedOrder,
            victory: VictoryCondition::ProduceWares {
                ware: WareKind::Plank,
                amount: 10,
            },
            harbors_allowed: true,
        }
    }

    pub fn vs_ai_skirmish(seed: u64) -> Self {
        Self {
            seed,
            players: vec![
                PlayerSetup {
                    id: 0,
                    name: "Spieler 1 (Roemer)".into(),
                    faction: Faction::Romans,
                    team: 1,
                    is_ai: false,
                    ai_difficulty: AiDifficulty::Normal,
                    color_hex: "#2f6fed".into(),
                },
                PlayerSetup {
                    id: 1,
                    name: "Computer (Wikinger)".into(),
                    faction: Faction::Vikings,
                    team: 2,
                    is_ai: true,
                    ai_difficulty: AiDifficulty::Normal,
                    color_hex: "#d94141".into(),
                },
            ],
            stock_preset: StartStockPreset::Medium,
            fog_of_war: true,
            start_position_mode: StartPositionMode::FixedOrder,
            victory: VictoryCondition::ConquerAll,
            harbors_allowed: true,
        }
    }

    pub fn local_two_player(seed: u64) -> Self {
        Self {
            seed,
            players: vec![
                PlayerSetup {
                    id: 0,
                    name: "Spieler 1 (Roemer)".into(),
                    faction: Faction::Romans,
                    team: 1,
                    is_ai: false,
                    ai_difficulty: AiDifficulty::Normal,
                    color_hex: "#2f6fed".into(),
                },
                PlayerSetup {
                    id: 1,
                    name: "Spieler 2 (Japaner)".into(),
                    faction: Faction::Japanese,
                    team: 2,
                    is_ai: false,
                    ai_difficulty: AiDifficulty::Normal,
                    color_hex: "#e39b1c".into(),
                },
            ],
            stock_preset: StartStockPreset::Medium,
            fog_of_war: true,
            start_position_mode: StartPositionMode::FixedOrder,
            victory: VictoryCondition::ConquerAll,
            harbors_allowed: true,
        }
    }

    pub fn validate(&self, available_starts: usize) -> Result<(), String> {
        if self.players.is_empty() {
            return Err("Mindestens ein Teilnehmer ist erforderlich.".into());
        }
        if self.players.len() > available_starts {
            return Err(format!(
                "Die Karte bietet nur {available_starts} Startplaetze, aber {} Teilnehmer wurden gewaehlt.",
                self.players.len()
            ));
        }
        let mut ids = BTreeSet::new();
        for p in &self.players {
            if !ids.insert(p.id) {
                return Err(format!("Doppelte Spieler-ID {}.", p.id));
            }
        }
        Ok(())
    }

    pub fn initial_relations(&self) -> BTreeMap<(PlayerId, PlayerId), DiplomaticRelation> {
        let mut rel = BTreeMap::new();
        for a in &self.players {
            for b in &self.players {
                if a.id == b.id {
                    continue;
                }
                let r = if a.team == b.team && a.team != 0 {
                    DiplomaticRelation::Allied
                } else {
                    DiplomaticRelation::Enemy
                };
                rel.insert((a.id, b.id), r);
            }
        }
        rel
    }
}

/// Bedingung fuer ein Szenario-Ereignis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "trigger", rename_all = "snake_case")]
pub enum ScenarioTrigger {
    AtTick {
        tick: u64,
    },
    BuildingCompleted {
        player: PlayerId,
        kind: BuildingKind,
    },
    WareProduced {
        player: PlayerId,
        ware: WareKind,
        total_amount: u32,
    },
    TileOwned {
        player: PlayerId,
        coord: TileCoord,
    },
}

/// Ausgeloeste Aktion eines Szenario-Ereignisses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ScenarioAction {
    ShowMessage {
        title: String,
        body: String,
        location: Option<TileCoord>,
    },
    UnlockBuilding {
        kind: BuildingKind,
    },
    SetVictoryCondition {
        condition: VictoryCondition,
    },
    DeclareVictory {
        winner: PlayerId,
    },
    DeclareDefeat {
        player: PlayerId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioEvent {
    pub id: String,
    pub trigger: ScenarioTrigger,
    pub action: ScenarioAction,
}

/// Vollstaendige Szenario-Definition (Issue #23).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub id: String,
    pub title: String,
    pub chapter_index: u16,
    pub description: String,
    pub locked_buildings: BTreeSet<BuildingKind>,
    pub harbors_allowed: bool,
    pub initial_victory: VictoryCondition,
    pub events: Vec<ScenarioEvent>,
    pub unlocks_next_scenario: Option<String>,
    /// Markiert unvollstaendige/ungeklaerte lokale Import-Szenarien eindeutig in der UI.
    pub incomplete_reason: Option<String>,
}

/// Laufzeitstatus des aktiven Szenarios (wird im Spielstand exakt mitgesichert!).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioRuntime {
    pub active: Option<ScenarioDef>,
    pub fired_events: BTreeSet<String>,
    pub unlocked_buildings: BTreeSet<BuildingKind>,
    pub current_victory: Option<VictoryCondition>,
    pub outcome: Option<MatchOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchOutcome {
    pub winner: Option<PlayerId>,
    pub reason: String,
    pub finished_at_tick: u64,
    pub unlocked_scenario: Option<String>,
}

/// Eingebaute kurze Testkampagne (2 Kapitel, ohne Originaltexte!) fuer Issue #23.
pub fn builtin_test_campaign() -> Vec<ScenarioDef> {
    let mut locked_ch1 = BTreeSet::new();
    locked_ch1.insert(BuildingKind::Harbor);
    locked_ch1.insert(BuildingKind::Sawmill);

    let ch1 = ScenarioDef {
        id: "builtin-campaign-01".into(),
        title: "Kapitel 1: Die erste Holzlieferung".into(),
        chapter_index: 1,
        description:
            "Errichte einen Holzfaeller, schalte damit das Saegewerk frei und stelle neue Bretter her."
                .into(),
        locked_buildings: locked_ch1,
        harbors_allowed: false,
        initial_victory: VictoryCondition::BuildTargetBuilding(BuildingKind::Woodcutter),
        events: vec![
            ScenarioEvent {
                id: "ev_start_briefing".into(),
                trigger: ScenarioTrigger::AtTick { tick: 1 },
                action: ScenarioAction::ShowMessage {
                    title: "Aufbruch im Tal".into(),
                    body: "Errichte zuerst eine Holzfaellerhuette am Waldrand.".into(),
                    location: Some(TileCoord::new(11, 15)),
                },
            },
            ScenarioEvent {
                id: "ev_unlock_sawmill".into(),
                trigger: ScenarioTrigger::BuildingCompleted {
                    player: 0,
                    kind: BuildingKind::Woodcutter,
                },
                action: ScenarioAction::UnlockBuilding {
                    kind: BuildingKind::Sawmill,
                },
            },
            ScenarioEvent {
                id: "ev_switch_objective".into(),
                trigger: ScenarioTrigger::BuildingCompleted {
                    player: 0,
                    kind: BuildingKind::Woodcutter,
                },
                action: ScenarioAction::SetVictoryCondition {
                    condition: VictoryCondition::ProduceWares {
                        ware: WareKind::Plank,
                        amount: 1,
                    },
                },
            },
        ],
        unlocks_next_scenario: Some("builtin-campaign-02".into()),
        incomplete_reason: None,
    };

    let ch2 = ScenarioDef {
        id: "builtin-campaign-02".into(),
        title: "Kapitel 2: Aufbruch ueber See".into(),
        chapter_index: 2,
        description: "Baue einen Hafen und gruende einen Aussenposten auf der Nachbarinsel.".into(),
        locked_buildings: BTreeSet::new(),
        harbors_allowed: true,
        initial_victory: VictoryCondition::BuildTargetBuilding(BuildingKind::Harbor),
        events: vec![ScenarioEvent {
            id: "ev_ch2_start".into(),
            trigger: ScenarioTrigger::AtTick { tick: 1 },
            action: ScenarioAction::ShowMessage {
                title: "Zwei Inseln".into(),
                body: "Errichte einen Hafen am markierten Kuestenplatz.".into(),
                location: Some(TileCoord::new(12, 12)),
            },
        }],
        unlocks_next_scenario: None,
        incomplete_reason: None,
    };

    vec![ch1, ch2]
}
