//! Deterministic computer opponent AI (`s2-ai`) for Settlers II.
//!
//! Builds a complete settlement from an HQ (materials, food, mining, metal,
//! tools, weapons, military), sends geologists, expands territory with occupied
//! military buildings, promotes soldiers with gold, fires catapults, builds
//! flags/roads and attacks enemy buildings in flag duels.

use s2_sim::{
    BuildingKind, ExpeditionCommand, ExpeditionState, HexDir, HexNode, SignResource, SimCommand,
    SimWorld, Tool, Ware, step_toroidal,
};
use serde::{Deserialize, Serialize};

/// Tool order targets requested from the toolmaker.
pub const DESIRED_TOOL_ORDERS: [(Tool, u16); 12] = [
    (Tool::Tongs, 2),
    (Tool::Axe, 3),
    (Tool::Saw, 3),
    (Tool::Pickaxe, 6),
    (Tool::Hammer, 5),
    (Tool::Shovel, 2),
    (Tool::Crucible, 3),
    (Tool::Rod, 2),
    (Tool::Scythe, 3),
    (Tool::Cleaver, 2),
    (Tool::RollingPin, 2),
    (Tool::Bow, 2),
];

/// Build plan in priority order (one of each key building; deficits are filled
/// as soon as a valid building site and materials are available).
pub const BUILD_PLAN: [(BuildingKind, u8); 27] = [
    (BuildingKind::Lumberjack, 1),
    (BuildingKind::Forester, 1),
    (BuildingKind::Sawmill, 1),
    (BuildingKind::Quarry, 1),
    (BuildingKind::Farm, 1),
    (BuildingKind::Well, 1),
    (BuildingKind::Mill, 1),
    (BuildingKind::Bakery, 1),
    (BuildingKind::CoalMine, 1),
    (BuildingKind::IronMine, 1),
    (BuildingKind::IronSmelter, 1),
    (BuildingKind::Toolsmith, 1),
    (BuildingKind::Smith, 1),
    (BuildingKind::Brewery, 1),
    (BuildingKind::PigFarm, 1),
    (BuildingKind::Slaughterhouse, 1),
    (BuildingKind::Fisherman, 1),
    (BuildingKind::Barracks, 1),
    (BuildingKind::Watchtower, 1),
    (BuildingKind::GoldMine, 1),
    (BuildingKind::Mint, 1),
    (BuildingKind::Fortress, 1),
    (BuildingKind::Hunter, 1),
    (BuildingKind::GraniteMine, 1),
    (BuildingKind::DonkeyFarm, 1),
    (BuildingKind::Harbor, 1),
    (BuildingKind::Shipyard, 1),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiController {
    pub player_id: u8,
    pub decision_interval_ticks: u32,
}

impl AiController {
    pub const fn new(player_id: u8) -> Self {
        Self {
            player_id,
            decision_interval_ticks: 40,
        }
    }

    pub fn poll_commands(&self, world: &SimWorld) -> Vec<SimCommand> {
        if !world
            .tick
            .is_multiple_of(self.decision_interval_ticks as u64)
        {
            return Vec::new();
        }
        if !self.has_economy_hq(world) {
            return self.poll_legacy_expansion(world);
        }
        self.poll_settlement_ai(world)
    }

    fn has_economy_hq(&self, world: &SimWorld) -> bool {
        world.economy.player(self.player_id).is_some()
            && world
                .economy
                .buildings
                .iter()
                .any(|b| b.player == self.player_id && b.kind == BuildingKind::Headquarters)
    }

    /// Legacy flag expansion used when no settlement economy is attached for this AI.
    pub fn poll_commands_legacy(&self, world: &SimWorld) -> Vec<SimCommand> {
        if !world
            .tick
            .is_multiple_of(self.decision_interval_ticks as u64)
        {
            return Vec::new();
        }
        self.poll_legacy_expansion(world)
    }

    fn poll_legacy_expansion(&self, world: &SimWorld) -> Vec<SimCommand> {
        let mut cmds = Vec::new();
        if let Some(&(_, _, hq)) = world
            .hq_nodes
            .iter()
            .find(|&&(pid, _, _)| pid == self.player_id)
        {
            let dir_idx = ((world.tick / (self.decision_interval_ticks as u64)) % 6) as usize;
            let step1 = step_toroidal(hq, HexDir::ALL[dir_idx], world.width, world.height);
            let step2 = step_toroidal(step1, HexDir::ALL[dir_idx], world.width, world.height);
            if !world.flags[step2.index(world.width)] {
                cmds.push(SimCommand::PlaceFlag {
                    player: self.player_id,
                    node: step2,
                });
            }
        }
        cmds
    }

    fn poll_settlement_ai(&self, world: &SimWorld) -> Vec<SimCommand> {
        let player = self.player_id;
        let w = world.width;
        let h = world.height;
        let mut cmds: Vec<SimCommand> = Vec::new();
        let Some(hq_node) = world
            .economy
            .buildings
            .iter()
            .find(|b| b.player == player && b.kind == BuildingKind::Headquarters)
            .map(|b| b.node)
        else {
            return cmds;
        };
        let Some(pe) = world.economy.player(player) else {
            return cmds;
        };

        // 1. Toolmaker orders: configure all 12 tools with individual counts.
        let mut order_updates = 0;
        for (tool, desired) in DESIRED_TOOL_ORDERS {
            if pe.tool_orders[tool.index()] != desired && order_updates < 3 {
                cmds.push(SimCommand::SetToolOrder {
                    player,
                    tool,
                    desired,
                });
                order_updates += 1;
            }
        }

        // 2. Military sliders & gold supply switches.
        if let Some(sliders) = world.military.sliders.get(player as usize) {
            let targets = [70u8, 65, 40, 85];
            let values = [
                sliders.defense_ratio,
                sliders.attack_strength,
                sliders.occupation_inland,
                sliders.occupation_border_front,
            ];
            for slot in 0..4u8 {
                if values[slot as usize] != targets[slot as usize] {
                    cmds.push(SimCommand::SetMilitarySliders {
                        player,
                        slot,
                        value: targets[slot as usize],
                    });
                    break;
                }
            }
        }
        for b in &world.economy.buildings {
            if b.player == player && b.kind.is_military() && !b.gold_supply {
                cmds.push(SimCommand::SetGoldSupply {
                    building_id: b.id,
                    enabled: true,
                });
                break;
            }
        }

        // 3. Geologist to the nearest mountain edge (drives resource sign discovery).
        let geologists = world
            .outdoor
            .agents
            .iter()
            .filter(|a| a.player == player && a.role == s2_sim::OutdoorRole::Geologe)
            .count();
        if geologists == 0
            && world.outdoor.signs.is_empty()
            && let Some(mountain) = find_nearest_mountain(world, hq_node)
        {
            cmds.push(SimCommand::SendGeologist {
                player,
                target: mountain,
            });
        }

        // 4. Expansion build plan (up to 2 new buildings per decision tick).
        let mut counts = [0u8; 64];
        for b in &world.economy.buildings {
            if b.player == player {
                counts[b.kind.index()] = counts[b.kind.index()].saturating_add(1);
            }
        }
        let mut placed = 0;
        for (kind, desired) in BUILD_PLAN {
            if counts[kind.index()] >= desired {
                continue;
            }
            if let Some(site) = find_build_site(world, player, kind, hq_node) {
                cmds.push(SimCommand::PlaceBuilding {
                    player,
                    kind,
                    node: site,
                });
                counts[kind.index()] += 1;
                placed += 1;
                if placed >= 2 {
                    break;
                }
            }
        }

        // 5. Road network: place an entrance flag at new buildings and connect it
        //    to the HQ flag with an automatic road (best effort, one per tick).
        if let Some(hq_flag_id) = find_hq_flag(world, player, hq_node) {
            let mut did_flag = false;
            for b in &world.economy.buildings {
                if b.player != player || b.kind == BuildingKind::Headquarters {
                    continue;
                }
                let se = step_toroidal(b.node, HexDir::SouthEast, w, h);
                let idx = se.index(w);
                if !world.flags[idx] {
                    cmds.push(SimCommand::PlaceFlag { player, node: se });
                    did_flag = true;
                    break;
                }
            }
            if !did_flag {
                for b in &world.economy.buildings {
                    if b.player != player || b.kind == BuildingKind::Headquarters {
                        continue;
                    }
                    let se = step_toroidal(b.node, HexDir::SouthEast, w, h);
                    if !world.flags[se.index(w)] {
                        continue;
                    }
                    let connected = world
                        .logistics
                        .roads
                        .values()
                        .any(|r| r.owner == player && r.nodes.contains(&se));
                    if !connected {
                        cmds.push(SimCommand::BuildRoadAuto {
                            player,
                            start_flag_id: hq_flag_id,
                            target_node: se,
                            waterway: false,
                        });
                        break;
                    }
                }
            }
        }

        // 6. Catapult loading/firing at enemy buildings in range.
        if !world.military.is_empty() {
            let storage_granite = world.economy.player(player).map(|p| p.player).is_some()
                && has_storage_ware(world, player, Ware::Granite);
            if let Some(cat) = world
                .economy
                .buildings
                .iter()
                .find(|b| b.player == player && b.kind == BuildingKind::Catapult && b.built)
            {
                if cat.ammo == 0 && storage_granite {
                    cmds.push(SimCommand::LoadCatapultAmmo {
                        building_id: cat.id,
                    });
                } else if cat.ammo > 0
                    && !catapult_shot_pending(world, cat.id)
                    && let Some(enemy) = find_enemy_in_catapult_range(world, player, cat.node)
                {
                    cmds.push(SimCommand::FireCatapult {
                        catapult_id: cat.id,
                        target_building_id: enemy,
                    });
                }
            }
        }

        // 7. Military attacks: launch a 1v1 flag duel when we have garrisoned soldiers.
        if !world.military.is_empty() && !duel_pending_for_attacker(world, player) {
            let has_soldiers = world
                .economy
                .buildings
                .iter()
                .any(|b| b.player == player && b.kind.is_military() && b.soldiers > 0);
            if has_soldiers && let Some(target) = find_attack_target(world, player, hq_node) {
                cmds.push(SimCommand::LaunchAttack {
                    attacker: player,
                    target_building_id: target,
                });
            }
        }

        // 8. Maritime expansion: start an expedition from a harbor with a free ship.
        if !world.maritime.is_empty() {
            let active_expedition = world.maritime.expeditions.iter().any(|e| {
                e.player == player
                    && !matches!(
                        e.state,
                        ExpeditionState::Completed | ExpeditionState::Aborted
                    )
            });
            if !active_expedition
                && let Some(harbor) = world
                    .economy
                    .buildings
                    .iter()
                    .find(|b| b.player == player && b.kind == BuildingKind::Harbor && b.built)
            {
                let free_ship = world.maritime.ships.iter().any(|s| {
                    s.owner == player
                        && s.kind == s2_sim::ShipKind::TransportShip
                        && s.purpose == s2_sim::ShipPurpose::Idle
                        && s.route.is_empty()
                        && s.docked_harbor == Some(harbor.id)
                });
                if free_ship {
                    cmds.push(SimCommand::StartExpedition {
                        harbor_id: harbor.id,
                    });
                }
            }
            for e in &world.maritime.expeditions {
                if e.player == player
                    && e.state == ExpeditionState::Ready
                    && let Some(ship_id) = e.ship_id
                    && let Some(ship) = world.maritime.ship(ship_id)
                    && adjacent_unclaimed_harbor_spot(world, ship.at)
                {
                    cmds.push(SimCommand::CommandExpedition {
                        expedition_id: e.id,
                        cmd: ExpeditionCommand::FoundColony,
                    });
                    break;
                }
            }
        }

        cmds.truncate(8);
        cmds
    }
}

fn metric(a: HexNode, b: HexNode, w: u16, h: u16) -> i32 {
    let w2 = w as i32 * 2;
    let ax = a.x as i32 * 2 + (a.y as i32 & 1);
    let bx = b.x as i32 * 2 + (b.y as i32 & 1);
    let mut dx = bx - ax;
    if dx > w2 / 2 {
        dx -= w2;
    } else if dx < -w2 / 2 {
        dx += w2;
    }
    let mut dy = b.y as i32 - a.y as i32;
    let hh = h as i32;
    if dy > hh / 2 {
        dy -= hh;
    } else if dy < -hh / 2 {
        dy += hh;
    }
    dx.abs() + dy.abs() * 2
}

fn find_nearest_mountain(world: &SimWorld, center: HexNode) -> Option<HexNode> {
    let w = world.width;
    let h = world.height;
    let mut best: Option<(i32, u16, u16)> = None;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let node = HexNode::new(x, y);
            if world.heights[node.index(w)] >= 14 {
                let d = metric(center, node, w, h);
                let cand = (d, y, x);
                if best.map(|b| cand < b).unwrap_or(true) {
                    best = Some(cand);
                }
            }
        }
    }
    best.map(|(_, y, x)| HexNode::new(x, y))
}

fn mine_sign_for(kind: BuildingKind) -> Option<SignResource> {
    match kind {
        BuildingKind::CoalMine => Some(SignResource::Coal),
        BuildingKind::IronMine => Some(SignResource::Iron),
        BuildingKind::GoldMine => Some(SignResource::Gold),
        BuildingKind::GraniteMine => Some(SignResource::Granite),
        _ => None,
    }
}

fn find_build_site(
    world: &SimWorld,
    _player: u8,
    kind: BuildingKind,
    hq: HexNode,
) -> Option<HexNode> {
    let w = world.width;
    let h = world.height;
    let wanted_sign = mine_sign_for(kind);
    let matching_signs: Vec<HexNode> = world
        .outdoor
        .signs
        .iter()
        .filter(|s| wanted_sign.map(|r| s.resource == r).unwrap_or(false))
        .map(|s| s.node)
        .collect();
    let mut best: Option<(i32, u16, u16)> = None;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let node = HexNode::new(x, y);
            let idx = node.index(w);
            if world.economy.has_building_at(node)
                || world.flags[idx]
                || world.granite[idx] > 0
                || !kind.can_place_on(world.building_sites[idx])
            {
                continue;
            }
            let mut score = metric(hq, node, w, h);
            if wanted_sign.is_some() {
                if !matching_signs.is_empty() {
                    let sign_dist = matching_signs
                        .iter()
                        .map(|&s| metric(s, node, w, h))
                        .min()
                        .unwrap_or(i32::MAX);
                    if sign_dist > 12 {
                        continue;
                    }
                    score = sign_dist;
                } else if world.resources[idx].encode() == 0 {
                    // Before signs exist, prefer mountain nodes that plausibly contain ore.
                    score += 6;
                }
            }
            let cand = (score, y, x);
            if best.map(|b| cand < b).unwrap_or(true) {
                best = Some(cand);
            }
        }
    }
    best.map(|(_, y, x)| HexNode::new(x, y))
}

fn find_hq_flag(world: &SimWorld, player: u8, hq_node: HexNode) -> Option<u32> {
    world
        .logistics
        .flags
        .values()
        .filter(|f| f.owner == player)
        .min_by_key(|f| (metric(f.node, hq_node, world.width, world.height), f.id))
        .map(|f| f.id)
}

fn has_storage_ware(world: &SimWorld, player: u8, ware: Ware) -> bool {
    world
        .economy
        .buildings
        .iter()
        .filter(|b| b.player == player)
        .filter_map(|b| b.storage.as_ref())
        .any(|s| s.wares[ware.index()] > 0)
}

fn catapult_shot_pending(world: &SimWorld, catapult_id: u32) -> bool {
    world.military.shots.iter().any(|s| {
        s.owner
            == world
                .economy
                .building(catapult_id)
                .map(|b| b.player)
                .unwrap_or(255)
    })
}

fn find_enemy_in_catapult_range(
    world: &SimWorld,
    player: u8,
    catapult_node: HexNode,
) -> Option<u32> {
    let range = s2_sim::CATAPULT_RANGE_EDGES * 2;
    world
        .economy
        .buildings
        .iter()
        .filter(|b| b.player != player && b.built)
        .filter(|b| metric(catapult_node, b.node, world.width, world.height) <= range)
        .min_by_key(|b| {
            (
                metric(catapult_node, b.node, world.width, world.height),
                b.id,
            )
        })
        .map(|b| b.id)
}

fn duel_pending_for_attacker(world: &SimWorld, player: u8) -> bool {
    world
        .military
        .duels
        .iter()
        .any(|d| d.attacker == player && !d.resolved)
}

fn find_attack_target(world: &SimWorld, player: u8, hq: HexNode) -> Option<u32> {
    world
        .economy
        .buildings
        .iter()
        .filter(|b| b.player != player && b.built)
        .filter(|b| {
            !world
                .military
                .duels
                .iter()
                .any(|d| d.attacker == player && d.target_building == b.id && !d.resolved)
        })
        .min_by_key(|b| {
            let defense_score = if b.kind.is_military() {
                (b.soldiers as i32) * 20
            } else {
                0
            };
            (
                defense_score + metric(hq, b.node, world.width, world.height),
                b.id,
            )
        })
        .map(|b| b.id)
}

fn adjacent_unclaimed_harbor_spot(world: &SimWorld, sea_node: HexNode) -> bool {
    let w = world.width;
    let h = world.height;
    let idx = sea_node.index(w);
    if world.harbor_spots[idx] && !world.economy.has_building_at(sea_node) {
        return true;
    }
    HexDir::ALL.iter().any(|&d| {
        let nb = step_toroidal(sea_node, d, w, h);
        world.harbor_spots[nb.index(w)] && !world.economy.has_building_at(nb)
    })
}

/// Builds the deterministic AI benchmark world (naked HQs; AI player 1 with
/// standard starter stock, active military subsystem). Used by native and WASM
/// determinism tests so both platforms exercise the exact same scenario.
pub fn build_ai_scenario_world() -> SimWorld {
    let mut world = SimWorld::generate_standalone_island(64, 64, 0x4149_5345_5454_4C45);
    world.economy.add_player(s2_sim::Nation::Romans);
    let ai = world.economy.add_player(s2_sim::Nation::Vikings);
    let p0_hq = world
        .hq_nodes
        .iter()
        .find(|&&(pid, _, _)| pid == 0)
        .map(|&(_, _, n)| n)
        .unwrap_or(HexNode::new(20, 32));
    let p1_hq = world
        .hq_nodes
        .iter()
        .find(|&&(pid, _, _)| pid == 1)
        .map(|&(_, _, n)| n)
        .unwrap_or(HexNode::new(42, 32));
    world.economy.spawn_headquarters(0, p0_hq);
    let ai_hq = world.economy.spawn_headquarters(ai, p1_hq);
    world.economy.seed_demo_stock(ai, ai_hq);
    world.military = s2_sim::MilitaryState::new_for_world(64, 64);
    world.military.ensure_players(2, 64, 64);
    world
}

/// Runs the deterministic AI scenario for `ticks` ticks and returns the
/// canonical state hash (must match identically on x86_64 and wasm32).
pub fn run_ai_determinism_scenario(ticks: u64) -> u64 {
    let mut world = build_ai_scenario_world();
    let ai = AiController::new(1);
    for _ in 0..ticks {
        let cmds = ai.poll_commands(&world);
        for cmd in cmds {
            world.apply_command(cmd);
        }
        world.step_tick();
    }
    world.state_hash64()
}

/// Pinned hash of `run_ai_determinism_scenario(18_000)` across native and WASM.
pub const AI_GOLDEN_BENCHMARK_TICKS: u64 = 18_000;
pub const AI_GOLDEN_SCENARIO_HASH: u64 = 0x24DC_65D9_55FC_E0E5;

#[cfg(test)]
mod tests {
    use super::*;
    use s2_sim::{BuildingCategory, BuildingKind, SimWorld};

    #[test]
    fn legacy_ai_emits_deterministic_expansion_commands_without_economy() {
        let world = SimWorld::generate_standalone_island(64, 64, 7);
        let ai = AiController::new(1);
        let cmds = ai.poll_commands(&world);
        assert_eq!(cmds.len(), 1);
    }

    #[test]
    fn ai_builds_full_economy_geology_military_and_attacks_deterministically() {
        let mut world = build_ai_scenario_world();
        let ai = AiController::new(1);
        // Run 1: collect evidence.
        for _ in 0..AI_GOLDEN_BENCHMARK_TICKS {
            let cmds = ai.poll_commands(&world);
            for cmd in cmds {
                world.apply_command(cmd);
            }
            world.step_tick();
        }
        let first_hash = world.state_hash64();
        assert!(first_hash != 0);
        let ai_buildings: Vec<&s2_sim::Building> = world
            .economy
            .buildings
            .iter()
            .filter(|b| b.player == 1)
            .collect();
        assert!(
            ai_buildings.len() >= 12,
            "AI built only {} buildings",
            ai_buildings.len()
        );
        for cat in [
            BuildingCategory::BuildingMaterials,
            BuildingCategory::Food,
            BuildingCategory::Mining,
            BuildingCategory::HeavyIndustry,
            BuildingCategory::Military,
        ] {
            assert!(
                ai_buildings
                    .iter()
                    .any(|b| b.kind.category() == cat && (b.built || b.construction_progress > 0)),
                "AI did not build category {cat:?}"
            );
        }
        // Built at least the key production chains.
        for kind in [
            BuildingKind::Lumberjack,
            BuildingKind::Sawmill,
            BuildingKind::Farm,
            BuildingKind::Well,
            BuildingKind::Mill,
            BuildingKind::Bakery,
            BuildingKind::CoalMine,
            BuildingKind::IronMine,
            BuildingKind::IronSmelter,
            BuildingKind::Toolsmith,
            BuildingKind::Smith,
            BuildingKind::Barracks,
        ] {
            assert!(
                world
                    .economy
                    .buildings
                    .iter()
                    .any(|b| b.player == 1 && b.kind == kind),
                "AI missing {kind:?}"
            );
        }
        // Production stats prove actual running chains.
        let ai_produced = |w: Ware| world.economy.player_produced(1, w);
        assert!(ai_produced(Ware::Boards) > 0, "no boards produced");
        assert!(ai_produced(Ware::Bread) > 0, "no bread produced");
        assert!(
            ai_produced(Ware::Coal) > 0 || ai_produced(Ware::IronOre) > 0,
            "no mining production"
        );
        assert!(ai_produced(Ware::Iron) > 0, "no iron smelted");
        assert!(ai_produced(Ware::Wood) > 0, "no wood chopped");
        // Geologist placed resource signs.
        assert!(
            !world.outdoor.signs.is_empty(),
            "AI geologist placed no signs"
        );
        // Territory expanded beyond the naked HQ (territory owner contains AI
        // on many nodes; border stones visible).
        let owned_by_ai = world
            .territory_owner
            .iter()
            .filter(|o| **o == Some(1))
            .count();
        assert!(
            owned_by_ai > 40,
            "AI territory did not expand: {owned_by_ai}"
        );
        assert!(world.border_stones.iter().any(|&b| b));
        // Attacks launched and resolved.
        assert!(world.military.stats.duels_started >= 1, "AI never attacked");
        assert!(
            world.military.stats.duels_resolved >= 1,
            "AI duel did not resolve"
        );
        assert!(
            world.military.stats.buildings_razed + world.military.stats.buildings_captured >= 1
        );

        // Run 2: identical deterministic run yields identical state hash.
        let hash_b = run_ai_determinism_scenario(AI_GOLDEN_BENCHMARK_TICKS);
        assert_eq!(first_hash, hash_b);
    }

    #[test]
    fn golden_ai_scenario_hash_is_pinned() {
        let hash = run_ai_determinism_scenario(AI_GOLDEN_BENCHMARK_TICKS);
        println!("AI_GOLDEN_SCENARIO_HASH = 0x{hash:016X}");
        assert_eq!(hash, AI_GOLDEN_SCENARIO_HASH);
    }
}
