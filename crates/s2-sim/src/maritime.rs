//! Haefen, Schiffbau, Seerouten und Expeditionen (Issue #19).

use crate::map::WorldMap;
use crate::types::{BuildingId, Direction, PlayerId, ShipId, TileCoord, WareId, WorkerKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn default_ship_facing() -> Direction {
    Direction::East
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ShipState {
    IdleAtHarbor {
        harbor_id: BuildingId,
    },
    SailingCargo {
        from_harbor: BuildingId,
        to_harbor: BuildingId,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
    },
    Expedition {
        from_harbor: BuildingId,
        target_harbor_spot: TileCoord,
        path: Vec<TileCoord>,
        step_index: usize,
        step_progress: u8,
        /// Mitgefuehrter Bausatz fuer die Gruendung des Aussenpostens (Bretter, Steine, Bauarbeiter).
        builders_aboard: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ship {
    pub id: ShipId,
    pub owner: PlayerId,
    pub coord: TileCoord,
    #[serde(default)]
    pub prev_coord: Option<TileCoord>,
    #[serde(default = "default_ship_facing")]
    pub facing: Direction,
    pub state: ShipState,
    pub cargo_wares: Vec<WareId>,
    pub passengers: Vec<WorkerKind>,
}

/// Findet ein direkt angrenzendes Wasserfeld fuer einen Hafen oder eine Werft.
pub fn find_adjacent_water(map: &WorldMap, coord: TileCoord) -> Option<TileCoord> {
    map.tiles_in_radius(coord, 2)
        .into_iter()
        .find(|&c| map.tile(c).is_some_and(|t| t.terrain.is_water()))
}

/// Deterministische Seerouten-Suche ausschliesslich ueber Wasserfelder (`Terrain::Water`).
pub fn find_sea_path(map: &WorldMap, start: TileCoord, goal: TileCoord) -> Option<Vec<TileCoord>> {
    if !map.tile(start).is_some_and(|t| t.terrain.is_water())
        || !map.tile(goal).is_some_and(|t| t.terrain.is_water())
    {
        return None;
    }
    if start == goal {
        return Some(vec![start]);
    }

    let mut q = VecDeque::new();
    let mut visited = BTreeSet::new();
    let mut prev: BTreeMap<TileCoord, TileCoord> = BTreeMap::new();
    q.push_back(start);
    visited.insert(start);

    while let Some(u) = q.pop_front() {
        if u == goal {
            break;
        }
        for dir in Direction::ALL {
            if let Some(v) = map.neighbor(u, dir)
                && !visited.contains(&v)
                && map.tile(v).is_some_and(|t| t.terrain.is_water())
            {
                visited.insert(v);
                prev.insert(v, u);
                q.push_back(v);
            }
        }
    }

    if !prev.contains_key(&goal) {
        return None;
    }

    let mut path = Vec::new();
    let mut cur = goal;
    path.push(cur);
    while cur != start {
        cur = prev[&cur];
        path.push(cur);
    }
    path.reverse();
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sea_path_connects_two_islands_only_over_water() {
        let map = WorldMap::builtin_two_islands_map();
        let w1 = find_adjacent_water(&map, TileCoord::new(12, 12)).unwrap();
        let w2 = find_adjacent_water(&map, TileCoord::new(23, 12)).unwrap();
        let path = find_sea_path(&map, w1, w2).expect("Wasserweg zwischen Inseln");
        assert!(path.len() >= 8);
        assert!(
            path.iter()
                .all(|&c| map.tile(c).unwrap().terrain.is_water())
        );
    }
}
