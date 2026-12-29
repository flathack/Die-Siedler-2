//! Grenzen, Aufklaerung (Fog of War), Soldaten, Bündnisse und deterministischer Kampf (Issue #20).

use crate::economy::{Building, BuildingState, building_spec};
use crate::map::WorldMap;
use crate::rng::DeterministicRng;
use crate::types::{
    BuildingId, DiplomaticRelation, PlayerId, TileCoord, VisibilityState, WorkerKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sichtbarkeitskarte pro Spieler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogOfWar {
    pub width: u16,
    pub height: u16,
    pub enabled: bool,
    pub states: Vec<VisibilityState>,
}

impl FogOfWar {
    pub fn new(width: u16, height: u16, enabled: bool) -> Self {
        let init = if enabled {
            VisibilityState::Unexplored
        } else {
            VisibilityState::Visible
        };
        Self {
            width,
            height,
            enabled,
            states: vec![init; (width as usize) * (height as usize)],
        }
    }

    pub fn get(&self, c: TileCoord) -> VisibilityState {
        if !self.enabled {
            return VisibilityState::Visible;
        }
        if c.x >= self.width || c.y >= self.height {
            return VisibilityState::Unexplored;
        }
        self.states[(c.y as usize) * (self.width as usize) + (c.x as usize)]
    }

    pub fn set_visible(&mut self, c: TileCoord) {
        if c.x < self.width && c.y < self.height {
            self.states[(c.y as usize) * (self.width as usize) + (c.x as usize)] =
                VisibilityState::Visible;
        }
    }

    /// Stuft aktuell sichtbare Felder auf `Explored` zurueck, bevor neue Sichtquellen markiert werden.
    pub fn decay_visible_to_explored(&mut self) {
        if !self.enabled {
            return;
        }
        for s in &mut self.states {
            if *s == VisibilityState::Visible {
                *s = VisibilityState::Explored;
            }
        }
    }

    pub fn is_visible(&self, c: TileCoord) -> bool {
        self.get(c) == VisibilityState::Visible
    }

    pub fn is_explored(&self, c: TileCoord) -> bool {
        self.get(c) != VisibilityState::Unexplored
    }
}

/// Ergebnis eines deterministischen Einzelkampfes zwischen Angreifer und Verteidiger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuelOutcome {
    pub attacker_won: bool,
    pub rounds: u8,
}

/// Deterministischer Zweikampf zweier Soldaten (Rang 1..=5 beeinflusst Trefferchance und HP).
pub fn resolve_duel(
    rng: &mut DeterministicRng,
    attacker_kind: WorkerKind,
    defender_kind: WorkerKind,
) -> DuelOutcome {
    let att_rank = attacker_kind.soldier_rank().unwrap_or(1) as u64;
    let def_rank = defender_kind.soldier_rank().unwrap_or(1) as u64;
    let mut att_hp: i32 = 3 + att_rank as i32;
    let mut def_hp: i32 = 3 + def_rank as i32;
    let mut rounds = 0u8;

    while att_hp > 0 && def_hp > 0 && rounds < 40 {
        rounds += 1;
        let att_roll = rng.next_range(10 + att_rank * 2);
        let def_roll = rng.next_range(10 + def_rank * 2);
        if att_roll >= def_roll {
            def_hp -= 1;
        } else {
            att_hp -= 1;
        }
    }

    DuelOutcome {
        attacker_won: def_hp <= 0 && att_hp > 0,
        rounds,
    }
}

/// Berechnet Gebietsgrenzen fuer alle Spieler aus aktiven HQs, Haefen und besetzten Militaerbauten neu.
/// Bei Ueberlappung gewinnt der naeher gelegene Stuetzpunkt (Tie-Breaker: niedrigere BuildingId).
pub fn recompute_territory(map: &mut WorldMap, buildings: &BTreeMap<BuildingId, Building>) {
    let total = map.tiles.len();
    let mut best: Vec<Option<(u32, BuildingId, PlayerId)>> = vec![None; total];

    for (&bid, b) in buildings {
        let spec = building_spec(b.kind);
        if spec.territory_radius == 0 {
            continue;
        }
        let controls_land = match &b.state {
            BuildingState::Active { occupied_once, .. } => !b.kind.is_military() || *occupied_once,
            BuildingState::UnderConstruction { .. } => false,
        };
        if !controls_land {
            continue;
        }

        for c in map.tiles_in_radius(b.coord, spec.territory_radius) {
            if let Some(idx) = map.idx(c)
                && map.tiles[idx].terrain.is_passable_land()
            {
                let d = WorldMap::distance(b.coord, c);
                let candidate = (d, bid, b.owner);
                let replace = match best[idx] {
                    None => true,
                    Some((bd, bbid, _)) => (d, bid) < (bd, bbid),
                };
                if replace {
                    best[idx] = Some(candidate);
                }
            }
        }
    }

    for (idx, tile) in map.tiles.iter_mut().enumerate() {
        tile.owner = best[idx].map(|(_, _, p)| p);
    }
}

/// Aktualisiert Buendnisbeziehungen gemaess Siedler-2-Regel:
/// Greift ein Spieler einen Verbuendeten an, wird dieser zum Feind — ebenso dessen Verbuendete.
pub fn apply_alliance_betrayal(
    relations: &mut BTreeMap<(PlayerId, PlayerId), DiplomaticRelation>,
    players: &[PlayerId],
    attacker: PlayerId,
    defender: PlayerId,
) {
    if attacker == defender {
        return;
    }
    let mut new_enemies = vec![defender];
    for &p in players {
        if p != attacker
            && p != defender
            && relations.get(&(defender, p)).copied() == Some(DiplomaticRelation::Allied)
        {
            new_enemies.push(p);
        }
    }
    for enemy in new_enemies {
        relations.insert((attacker, enemy), DiplomaticRelation::Enemy);
        relations.insert((enemy, attacker), DiplomaticRelation::Enemy);
    }
}
