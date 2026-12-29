//! Kompetente Siedler-2-Computergegner-KI mit 3 Schwierigkeitsgraden (Issues #21 & #43).
//!
//! Gibt ausschliesslich regulaere `PlayerCommand`s aus und nutzt strikt nur Informationen,
//! die fuer den jeweiligen Spieler sichtbar/erkundet sind (Fog-of-War-konform).

use crate::Simulation;
use crate::economy::{BuildingState, building_spec};
use crate::map::WorldMap;
use crate::types::{
    AiDifficulty, BuildingId, BuildingKind, DiplomaticRelation, MapObject, PlayerCommand, PlayerId,
    ResourceKind, TileCoord, WaitReason,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTelemetry {
    pub decisions_made: u32,
    pub buildings_planned: u32,
    pub roads_repaired: u32,
    pub mines_replaced: u32,
    pub geologists_dispatched: u32,
    pub attacks_launched: u32,
}

/// Entscheidungsintervall in Ticks je Schwierigkeitsgrad.
pub const fn ai_tick_interval(diff: AiDifficulty) -> u64 {
    match diff {
        AiDifficulty::Easy => 40,
        AiDifficulty::Normal => 20,
        AiDifficulty::Hard => 12,
    }
}

/// Erzeugt die naechsten Befehle fuer einen Computergegner (Wirtschaftsketten, Geologen,
/// Bergbau, Metallverarbeitung, Strassenreparatur, Lagerhaeuser, Expansion, Verteidigung & Angriff).
pub fn plan_ai_commands(sim: &Simulation, player: PlayerId) -> Vec<PlayerCommand> {
    let mut commands = Vec::new();
    let Some(hq_id) = sim.player_hq(player) else {
        return commands;
    };
    let diff = sim
        .players
        .get(&player)
        .map_or(AiDifficulty::Normal, |ps| ps.setup.ai_difficulty);
    let hq_flag = sim.buildings[&hq_id].flag_id;
    let hq_coord = sim.buildings[&hq_id].coord;

    // 1. Unterbrochene Gebaeudefahnen sofort wieder ans Strassennetz anschliessen
    if let Some(cmd) = plan_road_repair(sim, player, hq_flag) {
        commands.push(cmd);
        return commands;
    }

    // 2. Erschoepfte Minen oder abgeholzte Holzfaeller/Steinbrueche bereinigen
    if let Some(cmd) = plan_depleted_cleanup(sim, player) {
        commands.push(cmd);
        return commands;
    }

    // 3. Laufende Baustellen begrenzen (je nach Schwierigkeitsgrad 2..4 parallel)
    let max_sites = match diff {
        AiDifficulty::Easy => 2,
        AiDifficulty::Normal => 3,
        AiDifficulty::Hard => 4,
    };
    let under_construction = sim
        .buildings
        .values()
        .filter(|b| b.owner == player && matches!(b.state, BuildingState::UnderConstruction { .. }))
        .count();
    if under_construction >= max_sites {
        return commands;
    }

    // 4. Geologen in eigene Gebirgsregionen schicken, wenn noch unerforschte Bergfelder existieren
    if diff != AiDifficulty::Easy
        && let Some(cmd) = plan_geologist_dispatch(sim, player)
    {
        commands.push(cmd);
        return commands;
    }

    // 5. Mehrstufiger Wirtschafts- & Militaer-Ausbauplan
    let plan_order: &[(BuildingKind, usize)] = match diff {
        AiDifficulty::Easy => &[
            (BuildingKind::Woodcutter, 1),
            (BuildingKind::Sawmill, 1),
            (BuildingKind::Forester, 1),
            (BuildingKind::Quarry, 1),
            (BuildingKind::Barracks, 1),
            (BuildingKind::Well, 1),
            (BuildingKind::Farm, 1),
            (BuildingKind::Mill, 1),
            (BuildingKind::Bakery, 1),
        ],
        AiDifficulty::Normal => &[
            (BuildingKind::Woodcutter, 2),
            (BuildingKind::Sawmill, 1),
            (BuildingKind::Forester, 1),
            (BuildingKind::Quarry, 1),
            (BuildingKind::Barracks, 2),
            (BuildingKind::Well, 1),
            (BuildingKind::Farm, 1),
            (BuildingKind::Mill, 1),
            (BuildingKind::Bakery, 1),
            (BuildingKind::Brewery, 1),
            (BuildingKind::CoalMine, 1),
            (BuildingKind::IronMine, 1),
            (BuildingKind::IronSmelter, 1),
            (BuildingKind::Armory, 1),
            (BuildingKind::Metalworks, 1),
            (BuildingKind::Watchtower, 1),
        ],
        AiDifficulty::Hard => &[
            (BuildingKind::Woodcutter, 2),
            (BuildingKind::Sawmill, 1),
            (BuildingKind::Forester, 2),
            (BuildingKind::Quarry, 2),
            (BuildingKind::Guardhouse, 2),
            (BuildingKind::Well, 2),
            (BuildingKind::Farm, 2),
            (BuildingKind::Mill, 1),
            (BuildingKind::Bakery, 1),
            (BuildingKind::DonkeyBreeder, 1),
            (BuildingKind::Brewery, 1),
            (BuildingKind::CoalMine, 2),
            (BuildingKind::IronMine, 1),
            (BuildingKind::GoldMine, 1),
            (BuildingKind::IronSmelter, 1),
            (BuildingKind::Mint, 1),
            (BuildingKind::Armory, 1),
            (BuildingKind::Metalworks, 1),
            (BuildingKind::Storehouse, 1),
            (BuildingKind::Watchtower, 2),
            (BuildingKind::Catapult, 1),
        ],
    };

    for &(kind, target_count) in plan_order {
        let count = sim
            .buildings
            .values()
            .filter(|b| b.owner == player && b.kind == kind)
            .count();
        if count < target_count
            && !sim.is_building_locked(kind)
            && let Some(site) = find_best_site_for(sim, player, kind, hq_coord)
        {
            commands.push(PlayerCommand::PlaceBuilding { kind, at: site });
            return commands;
        }
    }

    // 6. Koordinierter Angriff bei sichtbarem Gegner und ausreichenden Reserven
    if let Some(cmd) = plan_attack_if_advantageous(sim, player, diff) {
        commands.push(cmd);
    }

    commands
}

fn plan_road_repair(sim: &Simulation, player: PlayerId, hq_flag: u32) -> Option<PlayerCommand> {
    let mut disconnected: Vec<(BuildingId, u32, TileCoord)> = sim
        .buildings
        .values()
        .filter(|b| b.owner == player && b.flag_id != hq_flag)
        .filter(|b| sim.roads.find_route(hq_flag, b.flag_id, false).is_none())
        .map(|b| (b.id, b.flag_id, sim.roads.flags[&b.flag_id].coord))
        .collect();
    disconnected.sort_by_key(|&(bid, _, _)| bid);

    for (_bid, target_flag, target_coord) in disconnected {
        let mut connected_flags: Vec<(u32, u32)> = sim
            .roads
            .flags
            .values()
            .filter(|f| {
                f.owner == player
                    && (f.id == hq_flag || sim.roads.find_route(hq_flag, f.id, false).is_some())
            })
            .map(|f| (WorldMap::distance(f.coord, target_coord), f.id))
            .collect();
        connected_flags.sort();

        for (_, from_flag) in connected_flags.into_iter().take(5) {
            if from_flag == target_flag {
                continue;
            }
            if let Some(steps) =
                sim.roads
                    .find_ground_path_steps(&sim.map, player, from_flag, target_coord)
            {
                let preview = sim.roads.preview_road(&sim.map, player, from_flag, &steps);
                if preview.valid {
                    return Some(PlayerCommand::BuildRoad { from_flag, steps });
                }
            }
        }
    }
    None
}

fn plan_depleted_cleanup(sim: &Simulation, player: PlayerId) -> Option<PlayerCommand> {
    for (&bid, b) in &sim.buildings {
        if b.owner == player
            && b.kind.is_mine()
            && let BuildingState::Active {
                wait_reason: Some(WaitReason::MineDepleted),
                ..
            } = &b.state
        {
            return Some(PlayerCommand::DemolishBuilding { building_id: bid });
        }
    }
    None
}

fn plan_geologist_dispatch(sim: &Simulation, player: PlayerId) -> Option<PlayerCommand> {
    // Maximal 1 aktiver Geologe gleichzeitig fuer diese KI
    let active_geo = sim
        .workers
        .values()
        .any(|w| w.owner == player && w.kind == crate::types::WorkerKind::Geologist);
    if active_geo {
        return None;
    }
    // Suche eine eigene Fahne nahe einem noch unentdeckten Gebirgsfeld
    for (&fid, flag) in &sim.roads.flags {
        if flag.owner != player {
            continue;
        }
        let has_undiscovered_mtn = sim.map.tiles_in_radius(flag.coord, 4).into_iter().any(|c| {
            sim.map.tile(c).is_some_and(|t| {
                t.owner == Some(player)
                    && t.terrain.is_mountain()
                    && t.resource.is_some_and(|r| !r.discovered && r.amount > 0)
            })
        });
        if has_undiscovered_mtn {
            return Some(PlayerCommand::DispatchGeologist { flag_id: fid });
        }
    }
    None
}

fn find_best_site_for(
    sim: &Simulation,
    player: PlayerId,
    kind: BuildingKind,
    hq_coord: TileCoord,
) -> Option<TileCoord> {
    let spec = building_spec(kind);
    let mut best: Option<(i32, TileCoord)> = None;

    for y in 0..sim.map.height {
        for x in 0..sim.map.width {
            let c = TileCoord::new(x, y);
            if !sim.is_tile_explored_for(player, c) {
                continue;
            }
            if sim
                .map
                .check_building_placement(c, spec.size, player)
                .is_err()
            {
                continue;
            }
            let dist_hq = WorldMap::distance(c, hq_coord) as i32;
            if !(2..=22).contains(&dist_hq) {
                continue;
            }
            let mut score = -dist_hq * 8;

            if kind.is_mine() {
                let want = spec.required_resource.unwrap_or(ResourceKind::Coal);
                let vein_found = sim.map.tiles_in_radius(c, 2).into_iter().any(|tc| {
                    sim.map.tile(tc).is_some_and(|t| {
                        t.resource
                            .is_some_and(|r| r.discovered && r.kind == want && r.amount > 0)
                    })
                });
                if !vein_found {
                    continue;
                }
                score += 120;
            } else if kind == BuildingKind::Woodcutter {
                let trees = sim
                    .map
                    .tiles_in_radius(c, 5)
                    .into_iter()
                    .filter(|&tc| {
                        sim.map
                            .tile(tc)
                            .is_some_and(|t| matches!(t.object, MapObject::Tree { .. }))
                    })
                    .count() as i32;
                if trees == 0 {
                    continue;
                }
                score += trees * 15;
            } else if kind == BuildingKind::Quarry {
                let stones = sim
                    .map
                    .tiles_in_radius(c, 5)
                    .into_iter()
                    .filter(|&tc| {
                        sim.map
                            .tile(tc)
                            .is_some_and(|t| matches!(t.object, MapObject::Stone { .. }))
                    })
                    .count() as i32;
                if stones == 0 {
                    continue;
                }
                score += stones * 15;
            } else if kind.is_military() || kind == BuildingKind::Catapult {
                // Am Rand des eigenen Gebiets expandieren
                score += dist_hq * 14;
            } else if kind == BuildingKind::Storehouse {
                if dist_hq < 7 {
                    continue;
                }
                score += dist_hq * 5;
            }

            if best
                .is_none_or(|(bs, bc)| (score, std::cmp::Reverse(c)) > (bs, std::cmp::Reverse(bc)))
            {
                best = Some((score, c));
            }
        }
    }

    best.map(|(_, c)| c)
}

fn plan_attack_if_advantageous(
    sim: &Simulation,
    player: PlayerId,
    diff: AiDifficulty,
) -> Option<PlayerCommand> {
    let min_attackers = match diff {
        AiDifficulty::Easy => 4,
        AiDifficulty::Normal => 2,
        AiDifficulty::Hard => 2,
    };
    let available_attackers = sim.available_attackers_for(player);
    if available_attackers < min_attackers {
        return None;
    }
    for (&bid, b) in &sim.buildings {
        if b.owner == player {
            continue;
        }
        if !b.kind.is_military() && b.kind != BuildingKind::Headquarters {
            continue;
        }
        if sim.relation(player, b.owner) != DiplomaticRelation::Enemy {
            continue;
        }
        if !sim.is_tile_visible_for(player, b.coord) {
            continue;
        }
        let max_send = match diff {
            AiDifficulty::Hard => 5,
            _ => 3,
        };
        return Some(PlayerCommand::AttackBuilding {
            target_building: bid,
            attacker_count: available_attackers.min(max_send) as u8,
        });
    }
    None
}
