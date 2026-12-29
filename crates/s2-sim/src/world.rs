//! Deterministic simulation world and fixed-timestep command loop.

use crate::building::BuildingKind;
use crate::economy::Economy;
use crate::hash::CanonicalHasher;
use crate::hex::{HexDir, HexNode, step_toroidal};
use crate::logistics::{
    LogisticsNetwork, WareDestination, build_road_auto, build_road_steps, demolish_flag,
    demolish_road, place_flag_entity, spawn_ware_at_flag, step_logistics_tick,
};
use crate::maritime::{
    ExpeditionCommand, MaritimeState, command_expedition, start_expedition, step_maritime_tick,
};
use crate::military::{MilitaryState, fire_catapult, launch_attack, step_military_tick};
use crate::outdoor::{OutdoorRole, OutdoorState, step_outdoor_tick};
use crate::rng::DeterministicRng;
use crate::sites::{BuildingSite, recompute_all_sites};
use crate::ware::{StorageItem, Tool};
use crate::wares::{WarePriorityGroup, WareType};
use s2_formats::{LandscapeType, UndergroundResource, WldMap};
use serde::{Deserialize, Serialize};

/// Simulation runs at 20 deterministic ticks per second (50 ms fixed timestep).
pub const SIM_TICK_HZ: u32 = 20;
pub const SIM_TICK_MS: u32 = 1000 / SIM_TICK_HZ;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum BiomeKind {
    DeepWater = 0,
    ShallowWater = 1,
    SandBeach = 2,
    Meadow = 3,
    FlowerMeadow = 4,
    Steppe = 5,
    MountainMeadow = 6,
    MountainRock = 7,
    SnowPeak = 8,
    Swamp = 9,
    Lava = 10,
}

impl BiomeKind {
    pub const fn is_water(self) -> bool {
        matches!(self, BiomeKind::DeepWater | BiomeKind::ShallowWater)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Nation {
    Romans = 0,
    Vikings = 1,
    Nubians = 2,
    Asians = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Critter {
    pub id: u32,
    pub node: HexNode,
    pub target: HexNode,
    pub dir: HexDir,
    /// Fixed-point edge progress in `0..=1000` (eliminates float drift!).
    pub progress_permille: u16,
    pub species: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimCommand {
    PlaceFlag {
        player: u8,
        node: HexNode,
    },
    BuildRoadSteps {
        player: u8,
        start_flag_id: u32,
        dirs: Vec<HexDir>,
    },
    BuildRoadAuto {
        player: u8,
        start_flag_id: u32,
        target_node: HexNode,
        waterway: bool,
    },
    DemolishRoad {
        road_id: u32,
    },
    DemolishFlag {
        flag_id: u32,
    },
    SetTransportPriority {
        player: u8,
        group: WarePriorityGroup,
        delta: i32,
    },
    CycleTreeGrowthBoost {
        node: HexNode,
    },
    PlaceBuilding {
        player: u8,
        kind: BuildingKind,
        node: HexNode,
    },
    SetToolOrder {
        player: u8,
        tool: Tool,
        desired: u16,
    },
    RaiseToolPriority {
        player: u8,
        tool: Tool,
    },
    SetStorageLock {
        building_id: u32,
        item: StorageItem,
        locked: bool,
    },
    SetStorageRelease {
        building_id: u32,
        item: StorageItem,
        release: bool,
    },
    SetShipyardMode {
        building_id: u32,
        build_ships: bool,
    },
    LaunchAttack {
        attacker: u8,
        target_building_id: u32,
    },
    FireCatapult {
        catapult_id: u32,
        target_building_id: u32,
    },
    LoadCatapultAmmo {
        building_id: u32,
    },
    SetGoldSupply {
        building_id: u32,
        enabled: bool,
    },
    SetMilitarySliders {
        player: u8,
        slot: u8,
        value: u8,
    },
    SendGeologist {
        player: u8,
        target: HexNode,
    },
    SendScout {
        player: u8,
        from: HexNode,
        target: HexNode,
    },
    StartExpedition {
        harbor_id: u32,
    },
    CommandExpedition {
        expedition_id: u32,
        cmd: ExpeditionCommand,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimWorld {
    pub tick: u64,
    pub width: u16,
    pub height: u16,
    pub rng: DeterministicRng,
    pub heights: Vec<u8>,
    pub tri_up: Vec<BiomeKind>,
    pub tri_down: Vec<BiomeKind>,
    pub harbor_spots: Vec<bool>,
    pub tree_age: Vec<u8>,
    pub granite: Vec<u8>,
    pub resources: Vec<UndergroundResource>,
    pub flags: Vec<bool>,
    pub territory_owner: Vec<Option<u8>>,
    pub border_stones: Vec<bool>,
    pub building_sites: Vec<BuildingSite>,
    pub hq_nodes: Vec<(u8, Nation, HexNode)>,
    pub critters: Vec<Critter>,
    pub logistics: LogisticsNetwork,
    #[serde(default)]
    pub economy: Economy,
    #[serde(default)]
    pub outdoor: OutdoorState,
    #[serde(default)]
    pub military: MilitaryState,
    #[serde(default)]
    pub maritime: MaritimeState,
}

impl SimWorld {
    /// Generates an authentic standalone HD island world without any external assets.
    pub fn generate_standalone_island(width: u16, height: u16, seed: u64) -> Self {
        let w = width.max(32);
        let h = height.max(32);
        let count = (w as usize) * (h as usize);
        let mut rng = DeterministicRng::new(seed);

        let mut heights = vec![0u8; count];
        let mut tri_up = vec![BiomeKind::DeepWater; count];
        let mut tri_down = vec![BiomeKind::DeepWater; count];
        let mut harbor_spots = vec![false; count];
        let mut tree_age = vec![0u8; count];
        let mut granite = vec![0u8; count];
        let mut resources = vec![UndergroundResource::None; count];
        let mut flags = vec![false; count];

        let cx = (w as i32) / 2;
        let cy = (h as i32) / 2;
        let max_r2 = ((w.min(h) as i32) * 44 / 100).pow(2).max(1);

        for y in 0..h {
            for x in 0..w {
                let idx = (y as usize) * (w as usize) + (x as usize);
                let dx = (x as i32) - cx;
                let dy = (y as i32) - cy;
                let dist2 = dx * dx + dy * dy;

                let ridge = (((x as i32 * 17 + y as i32 * 31) & 15) - 7) * (max_r2 / 36);
                let eff_d2 = (dist2 + ridge).max(0);

                let elev = if eff_d2 > max_r2 {
                    0u8
                } else {
                    let ratio_permille = ((max_r2 - eff_d2) * 1000 / max_r2) as u32;
                    let base = (ratio_permille * 20 / 1000) as u8;
                    let noise = (rng.next_u32() % 2) as u8;
                    (base + 2 + noise).min(26)
                };
                heights[idx] = elev;

                if elev == 0 {
                    resources[idx] = UndergroundResource::Fish(5);
                } else if elev < 14 {
                    resources[idx] = UndergroundResource::Water(5);
                    if elev > 3 && (rng.next_u32() % 100) < 18 {
                        tree_age[idx] = ((rng.next_u32() % 4) + 1) as u8;
                    } else if elev > 5 && (rng.next_u32() % 100) < 4 {
                        granite[idx] = 5;
                    }
                } else {
                    resources[idx] = match (x.wrapping_mul(3) + y.wrapping_mul(5)) % 4 {
                        0 => UndergroundResource::Coal(6),
                        1 => UndergroundResource::Iron(5),
                        2 => UndergroundResource::Gold(4),
                        _ => UndergroundResource::Granite(6),
                    };
                }
            }
        }

        // Flatten HQ plateaus for Player 0 (Romans) and Player 1 (Vikings) at natural local height
        let p0_hq = HexNode::new(w / 3, h / 2);
        let p1_hq = HexNode::new((w * 2) / 3, h / 2);
        for &hq in &[p0_hq, p1_hq] {
            let base_idx = hq.index(w);
            let hq_elev = heights[base_idx].clamp(8, 11);
            heights[base_idx] = hq_elev;
            tree_age[base_idx] = 0;
            granite[base_idx] = 0;
            for dir in HexDir::ALL {
                let n = step_toroidal(hq, dir, w, h);
                let n_idx = n.index(w);
                heights[n_idx] = hq_elev;
                tree_age[n_idx] = 0;
                granite[n_idx] = 0;
                for dir2 in HexDir::ALL {
                    let r2 = step_toroidal(n, dir2, w, h);
                    let r2_idx = r2.index(w);
                    heights[r2_idx] = hq_elev;
                    granite[r2_idx] = 0;
                    for dir3 in HexDir::ALL {
                        let r3 = step_toroidal(r2, dir3, w, h);
                        let r3_idx = r3.index(w);
                        heights[r3_idx] =
                            heights[r3_idx].clamp(hq_elev.saturating_sub(3), hq_elev + 3);
                        granite[r3_idx] = 0;
                    }
                }
            }
            let flag_node = step_toroidal(hq, HexDir::SouthEast, w, h);
            flags[flag_node.index(w)] = true;
        }

        // Deterministic slope-relaxation pass so no adjacent vertices exceed |dh| > 3
        for _pass in 0..4 {
            for y in 1..(h - 1) {
                for x in 1..(w - 1) {
                    let node = HexNode::new(x, y);
                    let idx = node.index(w);
                    if heights[idx] == 0 {
                        continue;
                    }
                    for dir in HexDir::ALL {
                        let nb = step_toroidal(node, dir, w, h);
                        let nb_h = heights[nb.index(w)];
                        if heights[idx] > nb_h + 3 {
                            heights[idx] = nb_h + 3;
                        }
                    }
                }
            }
        }

        // Assign Up/Down triangle biomes from surrounding vertex elevations
        for y in 0..h {
            for x in 0..w {
                let node = HexNode::new(x, y);
                let idx = node.index(w);
                let sw = step_toroidal(node, HexDir::SouthWest, w, h);
                let se = step_toroidal(node, HexDir::SouthEast, w, h);
                let e = step_toroidal(node, HexDir::East, w, h);

                let avg_up = (heights[idx] as u16
                    + heights[sw.index(w)] as u16
                    + heights[se.index(w)] as u16)
                    / 3;
                let avg_dn = (heights[idx] as u16
                    + heights[se.index(w)] as u16
                    + heights[e.index(w)] as u16)
                    / 3;

                tri_up[idx] = classify_elevation_biome(avg_up as u8, x, y);
                tri_down[idx] = classify_elevation_biome(avg_dn as u8, x.wrapping_add(3), y);
            }
        }

        // Shape 4 natural coastal harbor headlands (with dry SE flag landing + adjacent water)
        let mut placed_harbors = 0usize;
        for y in 4..(h - 4) {
            for x in 4..(w - 4) {
                if placed_harbors >= 4 {
                    break;
                }
                if (x == cx as u16 || y == cy as u16 || x == (cx as u16 / 2 + 4))
                    && (2..=4).contains(&heights[(y as usize) * (w as usize) + (x as usize)])
                {
                    let node = HexNode::new(x, y);
                    let se = step_toroidal(node, HexDir::SouthEast, w, h);
                    let nw = step_toroidal(node, HexDir::NorthWest, w, h);
                    let touches_water = HexDir::ALL.iter().any(|&d| {
                        let nb = step_toroidal(node, d, w, h);
                        heights[nb.index(w)] <= 1
                    });
                    if touches_water && heights[se.index(w)] >= 2 {
                        let idx = node.index(w);
                        let se_idx = se.index(w);
                        let nw_idx = nw.index(w);
                        heights[idx] = 3;
                        heights[se_idx] = 3;
                        granite[idx] = 0;
                        granite[se_idx] = 0;
                        tri_up[idx] = BiomeKind::Meadow;
                        tri_down[idx] = BiomeKind::Meadow;
                        tri_up[nw_idx] = BiomeKind::Meadow;
                        tri_down[nw_idx] = BiomeKind::Meadow;
                        harbor_spots[idx] = true;
                        placed_harbors += 1;
                    }
                }
            }
        }

        // Spawn deterministic roaming wild critters across the meadows
        let mut critters = Vec::with_capacity(24);
        let mut next_id = 1u32;
        for y in (4..h - 4).step_by(6) {
            for x in (4..w - 4).step_by(6) {
                let node = HexNode::new(x, y);
                let idx = node.index(w);
                if heights[idx] >= 4 && heights[idx] <= 15 && critters.len() < 24 {
                    let dir = HexDir::ALL[(rng.next_u32() % 6) as usize];
                    let target = step_toroidal(node, dir, w, h);
                    critters.push(Critter {
                        id: next_id,
                        node,
                        target,
                        dir,
                        progress_permille: 0,
                        species: (rng.next_u32() % 3) as u8,
                    });
                    next_id += 1;
                }
            }
        }

        let mut logistics = LogisticsNetwork::new();
        for (pid, &hq) in [(0u8, &p0_hq), (1u8, &p1_hq)] {
            logistics.donkey_pool.insert(pid, 8);
            logistics.rowboat_pool.insert(pid, 4);
            let flag_node = step_toroidal(hq, HexDir::SouthEast, w, h);
            let fid = logistics.next_flag_id;
            logistics.next_flag_id += 1;
            logistics.flags.insert(
                fid,
                crate::logistics::FlagNode::new(fid, pid, flag_node, true),
            );
        }

        let mut world = Self {
            tick: 0,
            width: w,
            height: h,
            rng,
            heights,
            tri_up,
            tri_down,
            harbor_spots,
            tree_age,
            granite,
            resources,
            flags,
            territory_owner: Vec::new(),
            border_stones: vec![false; count],
            building_sites: vec![BuildingSite::None; count],
            hq_nodes: vec![(0, Nation::Romans, p0_hq), (1, Nation::Vikings, p1_hq)],
            critters,
            logistics,
            economy: Economy::new(),
            outdoor: OutdoorState::default(),
            military: MilitaryState::default(),
            maritime: MaritimeState::default(),
        };
        recompute_all_sites(&mut world, None);
        world
    }

    /// Construct a deterministic `SimWorld` directly from a parsed Settlers II `.WLD` / `.SWD` map.
    pub fn from_wld_map(map: &WldMap, seed: u64) -> Self {
        let w = map.width;
        let h = map.height;
        let count = (w as usize) * (h as usize);
        let mut rng = DeterministicRng::new(seed);

        let heights = map.blocks.heights.clone();
        let mut tri_up = Vec::with_capacity(count);
        let mut tri_down = Vec::with_capacity(count);
        let mut harbor_spots = Vec::with_capacity(count);
        let mut resources = Vec::with_capacity(count);
        for i in 0..count {
            tri_up.push(map_wld_texture_to_biome(
                map.blocks.tex_up[i] & 0x3F,
                map.landscape,
            ));
            tri_down.push(map_wld_texture_to_biome(
                map.blocks.tex_down[i] & 0x3F,
                map.landscape,
            ));
            harbor_spots
                .push((map.blocks.tex_up[i] & 0x40) != 0 || (map.blocks.tex_down[i] & 0x40) != 0);
            resources.push(UndergroundResource::decode(map.blocks.resources[i]));
        }

        let mut tree_age = vec![0u8; count];
        let mut granite = vec![0u8; count];
        for i in 0..count {
            let obj_t = map.blocks.object_type[i];
            if (0xC4..=0xC6).contains(&obj_t) {
                tree_age[i] = ((map.blocks.object_index[i] & 3) + 1).min(4);
            } else if (0xCC..=0xCD).contains(&obj_t) {
                granite[i] = map.blocks.object_index[i].clamp(1, 6);
            }
        }

        let mut flags = vec![false; count];
        let nations = [
            Nation::Romans,
            Nation::Vikings,
            Nation::Nubians,
            Nation::Asians,
        ];
        let mut hq_nodes = Vec::new();
        for start in map.valid_hq_starts() {
            let hq = HexNode::new(start.x, start.y);
            let nation = nations[(start.player as usize) % nations.len()];
            hq_nodes.push((start.player, nation, hq));
            let flag = step_toroidal(hq, HexDir::SouthEast, w, h);
            flags[flag.index(w)] = true;
            tree_age[hq.index(w)] = 0;
            tree_age[flag.index(w)] = 0;
            granite[hq.index(w)] = 0;
            granite[flag.index(w)] = 0;
        }

        let mut critters = Vec::new();
        for (idx, anim) in map.extra_animals.iter().take(64).enumerate() {
            if anim.x < w && anim.y < h {
                let node = HexNode::new(anim.x, anim.y);
                let dir = HexDir::ALL[(rng.next_u32() % 6) as usize];
                let target = step_toroidal(node, dir, w, h);
                critters.push(Critter {
                    id: (idx + 1) as u32,
                    node,
                    target,
                    dir,
                    progress_permille: 0,
                    species: anim.species,
                });
            }
        }

        let mut logistics = LogisticsNetwork::new();
        for &(pid, _, hq) in &hq_nodes {
            logistics.donkey_pool.insert(pid, 8);
            logistics.rowboat_pool.insert(pid, 4);
            let flag_node = step_toroidal(hq, HexDir::SouthEast, w, h);
            let fid = logistics.next_flag_id;
            logistics.next_flag_id += 1;
            logistics.flags.insert(
                fid,
                crate::logistics::FlagNode::new(fid, pid, flag_node, true),
            );
        }

        let mut world = Self {
            tick: 0,
            width: w,
            height: h,
            rng,
            heights,
            tri_up,
            tri_down,
            harbor_spots,
            tree_age,
            granite,
            resources,
            flags,
            territory_owner: Vec::new(),
            border_stones: vec![false; count],
            building_sites: vec![BuildingSite::None; count],
            hq_nodes,
            critters,
            logistics,
            economy: Economy::new(),
            outdoor: OutdoorState::default(),
            military: MilitaryState::default(),
            maritime: MaritimeState::default(),
        };
        recompute_all_sites(&mut world, None);
        world
    }

    pub fn apply_command(&mut self, cmd: SimCommand) {
        match cmd {
            SimCommand::PlaceFlag { player, node } => {
                if node.x < self.width && node.y < self.height {
                    let _ = place_flag_entity(self, player, node, false);
                }
            }
            SimCommand::BuildRoadSteps {
                player,
                start_flag_id,
                dirs,
            } => {
                let _ = build_road_steps(self, player, start_flag_id, &dirs);
            }
            SimCommand::BuildRoadAuto {
                player,
                start_flag_id,
                target_node,
                waterway,
            } => {
                let _ = build_road_auto(self, player, start_flag_id, target_node, waterway);
            }
            SimCommand::DemolishRoad { road_id } => {
                let _ = demolish_road(self, road_id);
            }
            SimCommand::DemolishFlag { flag_id } => {
                let _ = demolish_flag(self, flag_id);
            }
            SimCommand::SetTransportPriority {
                player,
                group,
                delta,
            } => {
                self.logistics
                    .priorities
                    .entry(player)
                    .or_default()
                    .move_group(group, delta);
                self.logistics.routing_dirty = true;
            }
            SimCommand::CycleTreeGrowthBoost { node } => {
                if node.x < self.width && node.y < self.height {
                    let idx = node.index(self.width);
                    if self.heights[idx] > 2 {
                        self.tree_age[idx] = (self.tree_age[idx] + 1).min(4);
                        recompute_all_sites(self, None);
                    }
                }
            }
            SimCommand::PlaceBuilding { player, kind, node } => {
                if node.x >= self.width || node.y >= self.height {
                    return;
                }
                if self.economy.player(player).is_none() {
                    return;
                }
                let idx = node.index(self.width);
                let site = self.building_sites[idx];
                if !kind.can_place_on(site)
                    || self.economy.has_building_at(node)
                    || self.flags[idx]
                    || self.granite[idx] > 0
                {
                    return;
                }
                if self.hq_nodes.iter().any(|&(_, _, hq)| hq == node) {
                    return;
                }
                self.economy.queue_building(player, kind, node);
            }
            SimCommand::SetToolOrder {
                player,
                tool,
                desired,
            } => {
                self.economy.set_tool_order(player, tool, desired);
            }
            SimCommand::RaiseToolPriority { player, tool } => {
                self.economy.raise_tool_priority(player, tool);
            }
            SimCommand::SetStorageLock {
                building_id,
                item,
                locked,
            } => {
                self.economy.set_storage_lock(building_id, item, locked);
            }
            SimCommand::SetStorageRelease {
                building_id,
                item,
                release,
            } => {
                self.economy.set_storage_release(building_id, item, release);
            }
            SimCommand::SetShipyardMode {
                building_id,
                build_ships,
            } => {
                self.economy.set_shipyard_mode(
                    building_id,
                    if build_ships {
                        crate::building::ShipyardMode::TransportShips
                    } else {
                        crate::building::ShipyardMode::Rowboats
                    },
                );
            }
            SimCommand::LaunchAttack {
                attacker,
                target_building_id,
            } => {
                if !self.military.is_empty() {
                    let _ = launch_attack(self, attacker, target_building_id);
                }
            }
            SimCommand::FireCatapult {
                catapult_id,
                target_building_id,
            } => {
                if !self.military.is_empty() {
                    let _ = fire_catapult(self, catapult_id, target_building_id);
                }
            }
            SimCommand::LoadCatapultAmmo { building_id } => {
                let info = self.economy.building(building_id).and_then(|b| {
                    if b.kind == crate::building::BuildingKind::Catapult && b.ammo < 4 {
                        Some((b.player, b.ammo))
                    } else {
                        None
                    }
                });
                if let Some((player, _)) = info {
                    let storage_idx = self.economy.buildings.iter().position(|s| {
                        s.player == player
                            && s.storage
                                .as_ref()
                                .map(|st| st.wares[crate::ware::Ware::Granite.index()] > 0)
                                .unwrap_or(false)
                    });
                    if let Some(si) = storage_idx {
                        if let Some(st) = self.economy.buildings[si].storage.as_mut() {
                            st.wares[crate::ware::Ware::Granite.index()] -= 1;
                        }
                        if let Some(cat) = self.economy.building_mut(building_id) {
                            cat.ammo = (cat.ammo + 1).min(4);
                        }
                    }
                }
            }
            SimCommand::SetGoldSupply {
                building_id,
                enabled,
            } => {
                if let Some(b) = self.economy.building_mut(building_id) {
                    b.gold_supply = enabled;
                }
            }
            SimCommand::SetMilitarySliders {
                player,
                slot,
                value,
            } => {
                if let Some(s) = self.military.sliders.get_mut(player as usize) {
                    s.set_ratio(slot, value);
                }
            }
            SimCommand::SendGeologist { player, target } => {
                if self.outdoor.is_empty() {
                    self.outdoor = OutdoorState::new_for_world(self.width, self.height);
                }
                let w = self.width;
                let h = self.height;
                self.outdoor
                    .spawn_agent(player, OutdoorRole::Geologe, target, target, w, h);
            }
            SimCommand::SendScout {
                player,
                from,
                target,
            } => {
                if self.outdoor.is_empty() {
                    self.outdoor = OutdoorState::new_for_world(self.width, self.height);
                }
                let w = self.width;
                let h = self.height;
                self.outdoor
                    .spawn_agent(player, OutdoorRole::Kundschafter, from, target, w, h);
            }
            SimCommand::StartExpedition { harbor_id } => {
                if !self.maritime.is_empty() {
                    let _ = start_expedition(self, harbor_id);
                }
            }
            SimCommand::CommandExpedition { expedition_id, cmd } => {
                if !self.maritime.is_empty() {
                    let _ = command_expedition(self, expedition_id, cmd);
                }
            }
        }
    }

    /// Advance simulation by exactly one fixed timestep (`50 ms`).
    pub fn step_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let w = self.width;
        let h = self.height;

        // 1. Update roaming critters with fixed-point sub-tile movement
        for critter in &mut self.critters {
            critter.progress_permille += 65;
            if critter.progress_permille >= 1000 {
                critter.node = critter.target;
                critter.progress_permille -= 1000;
                let base_dir = (self.rng.next_u32() % 6) as usize;
                let mut chosen = (critter.dir.opposite(), critter.node);
                for offset in 0..6 {
                    let dir = HexDir::ALL[(base_dir + offset) % 6];
                    let cand = step_toroidal(critter.node, dir, w, h);
                    if self.heights[cand.index(w)] >= 3 {
                        chosen = (dir, cand);
                        break;
                    }
                }
                critter.dir = chosen.0;
                critter.target = chosen.1;
            }
        }

        // 2. Periodic deterministic tree growth cycle across a sliding scan window
        let total = self.tree_age.len();
        if total > 0 {
            let scan_idx = ((self.tick as usize).wrapping_mul(97)) % total;
            let age = self.tree_age[scan_idx];
            if (1..4).contains(&age) && (self.rng.next_u32() & 3) == 0 {
                self.tree_age[scan_idx] = age + 1;
            }
        }
        // 3. Advance physical road carriers, pack donkeys, rowboats, and flag routing
        step_logistics_tick(self);

        // 4. Optional settlement economy (inactive/empty for the golden 10k benchmark)
        if !self.economy.is_empty() {
            self.economy.step(w, h);
        }

        // 5. Optional outdoor settlers, fields, trees, signs and fog of war
        if !self.outdoor.is_empty() {
            step_outdoor_tick(self);
        }

        // 6. Optional military, borders, fog of war, duels and catapults
        if !self.military.is_empty() {
            step_military_tick(self);
        }

        // 7. Optional maritime logistics, ships and expeditions
        if !self.maritime.is_empty() {
            step_maritime_tick(self);
        }
    }

    pub fn step_ticks(&mut self, count: u32) {
        for _ in 0..count {
            self.step_tick();
        }
    }

    /// Helper to inject a physical ware onto a flag for economy/benchmark/test flows.
    pub fn spawn_ware(
        &mut self,
        flag_id: u32,
        ware: WareType,
        dest: WareDestination,
    ) -> Option<u64> {
        spawn_ware_at_flag(self, flag_id, ware, dest)
    }

    /// Compute canonical endian-invariant 64-bit hash of the complete simulation state.
    pub fn state_hash64(&self) -> u64 {
        let mut h = CanonicalHasher::new();
        h.write_u64(self.tick);
        h.write_u16(self.width);
        h.write_u16(self.height);
        h.write_u64(self.rng.state());
        h.write_bytes(&self.heights);
        for &b in &self.tri_up {
            h.write_u8(b as u8);
        }
        for &b in &self.tri_down {
            h.write_u8(b as u8);
        }
        for &hs in &self.harbor_spots {
            h.write_bool(hs);
        }
        h.write_bytes(&self.tree_age);
        h.write_bytes(&self.granite);
        for &r in &self.resources {
            h.write_u8(r.encode());
        }
        for &f in &self.flags {
            h.write_bool(f);
        }
        for &bs in &self.building_sites {
            h.write_u8(bs as u8);
        }
        h.write_u32(self.hq_nodes.len() as u32);
        for &(pid, nation, node) in &self.hq_nodes {
            h.write_u8(pid);
            h.write_u8(nation as u8);
            h.write_u16(node.x);
            h.write_u16(node.y);
        }
        h.write_u32(self.critters.len() as u32);
        for c in &self.critters {
            h.write_u32(c.id);
            h.write_u16(c.node.x);
            h.write_u16(c.node.y);
            h.write_u16(c.target.x);
            h.write_u16(c.target.y);
            h.write_u8(c.dir as u8);
            h.write_u16(c.progress_permille);
            h.write_u8(c.species);
        }
        self.logistics.hash_into(&mut h);
        if !self.economy.is_empty() {
            h.write_u8(0xEC);
            self.economy.hash_into(&mut h);
        }
        if !self.outdoor.is_empty() {
            h.write_u8(0xED);
            self.outdoor.hash_into(&mut h);
        }
        if !self.military.is_empty() {
            h.write_u8(0xEE);
            self.military.hash_into(&mut h);
        }
        if !self.maritime.is_empty() {
            h.write_u8(0xEF);
            self.maritime.hash_into(&mut h);
        }
        h.finish()
    }
}

fn map_wld_texture_to_biome(tex_id: u8, landscape: LandscapeType) -> BiomeKind {
    match tex_id {
        0x00 => BiomeKind::Steppe,
        0x01 | 0x0B..=0x0D => BiomeKind::MountainRock,
        0x02 => {
            if landscape == LandscapeType::Wasteland {
                BiomeKind::Lava
            } else {
                BiomeKind::SnowPeak
            }
        }
        0x03 => BiomeKind::Swamp,
        0x04 | 0x07 => BiomeKind::SandBeach,
        0x05 => BiomeKind::ShallowWater,
        0x06 | 0x13 => BiomeKind::DeepWater,
        0x08..=0x0A => BiomeKind::Meadow,
        0x0E => BiomeKind::Steppe,
        0x0F => BiomeKind::FlowerMeadow,
        0x10..=0x11 => BiomeKind::Lava,
        0x12 => BiomeKind::MountainMeadow,
        _ => BiomeKind::Meadow,
    }
}

fn classify_elevation_biome(elev: u8, x: u16, y: u16) -> BiomeKind {
    match elev {
        0 => BiomeKind::DeepWater,
        1 => BiomeKind::ShallowWater,
        2 => BiomeKind::SandBeach,
        3..=9 => {
            if ((x.wrapping_mul(13) ^ y.wrapping_mul(7)) & 7) == 0 {
                BiomeKind::FlowerMeadow
            } else {
                BiomeKind::Meadow
            }
        }
        10..=13 => BiomeKind::Steppe,
        14..=15 => BiomeKind::MountainMeadow,
        16..=22 => BiomeKind::MountainRock,
        _ => BiomeKind::SnowPeak,
    }
}

/// Runs the canonical 10,000-tick determinism benchmark (with scripted commands at fixed ticks)
/// and returns its 64-bit state hash. Must return the exact same u64 on x86_64 and wasm32!
pub fn run_10k_determinism_benchmark() -> u64 {
    let mut world = SimWorld::generate_standalone_island(64, 64, 0x5345_5454_4C45_5232);
    // Connect HQ 0 flag (#1) Eastward with two chained roads and transport physical wares
    world.apply_command(SimCommand::BuildRoadSteps {
        player: 0,
        start_flag_id: 1,
        dirs: vec![HexDir::East, HexDir::East],
    });
    for t in 0..10_000u32 {
        if t == 100 {
            world.apply_command(SimCommand::PlaceFlag {
                player: 0,
                node: HexNode::new(26, 33),
            });
            world.apply_command(SimCommand::BuildRoadAuto {
                player: 0,
                start_flag_id: 3,
                target_node: HexNode::new(26, 33),
                waterway: false,
            });
        } else if t > 120 && t < 2_000 && t.is_multiple_of(80) {
            let _ = world.spawn_ware(1, WareType::Board, WareDestination::Flag(4));
        } else if t == 7_500 {
            world.apply_command(SimCommand::CycleTreeGrowthBoost {
                node: HexNode::new(30, 28),
            });
        }
        world.step_tick();
    }
    world.state_hash64()
}

/// Pinned golden 64-bit state hash for the 10,000-tick benchmark across all target architectures.
pub const GOLDEN_10K_STATE_HASH: u64 = 0x8A7C_8726_6872_3460;
