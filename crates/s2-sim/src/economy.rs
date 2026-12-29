//! Deterministic Settlers II economy: buildings, production chains, toolsmith
//! orders/priorities, automatic profession recruitment, warehouse locks/releases,
//! military recruitment and physical (time-delayed) goods transport jobs.

use crate::building::{BuildingKind, ShipyardMode};
use crate::hash::CanonicalHasher;
use crate::hex::HexNode;
use crate::ware::{PROFESSION_COUNT, Profession, StorageItem, TOOL_COUNT, Tool, WARE_COUNT, Ware};
use crate::world::Nation;
use serde::{Deserialize, Serialize};

/// One hex edge takes 4 ticks (`200 ms`) to traverse.
pub const TRANSPORT_TICKS_PER_EDGE: u16 = 4;
pub const LOGISTICS_INTERVAL_TICKS: u64 = 5;
pub const MAX_BUILDING_INPUT: u16 = 6;
pub const MAX_BUILDING_OUTPUT: u16 = 8;
pub const CATAPULT_AMMO_CAPACITY: u8 = 4;

/// Default tool priority order used by the toolmaker window.
pub const DEFAULT_TOOL_PRIORITY: [Tool; TOOL_COUNT] = [
    Tool::Tongs,
    Tool::Axe,
    Tool::Saw,
    Tool::Pickaxe,
    Tool::Hammer,
    Tool::Shovel,
    Tool::Rod,
    Tool::Scythe,
    Tool::Cleaver,
    Tool::RollingPin,
    Tool::Crucible,
    Tool::Bow,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cargo {
    Ware(Ware),
    Profession(Profession),
    /// A worker traveling to a building (tool or profession was consumed at pickup).
    Worker(Profession),
    /// Beer + sword + shield were consumed at pickup for a new soldier.
    Soldier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Storage {
    pub wares: Vec<u16>,
    pub professions: [u16; PROFESSION_COUNT],
    pub inbound_locked_wares: Vec<bool>,
    pub inbound_locked_professions: [bool; PROFESSION_COUNT],
    pub release_wares: Vec<bool>,
    pub release_professions: [bool; PROFESSION_COUNT],
}

impl Default for Storage {
    fn default() -> Self {
        Self {
            wares: vec![0; WARE_COUNT],
            professions: [0; PROFESSION_COUNT],
            inbound_locked_wares: vec![false; WARE_COUNT],
            inbound_locked_professions: [false; PROFESSION_COUNT],
            release_wares: vec![false; WARE_COUNT],
            release_professions: [false; PROFESSION_COUNT],
        }
    }
}

impl Storage {
    #[inline]
    pub fn is_locked(&self, item: StorageItem) -> bool {
        match item {
            StorageItem::Ware(w) => self.inbound_locked_wares[w.index()],
            StorageItem::Profession(p) => self.inbound_locked_professions[p.index()],
        }
    }

    #[inline]
    pub fn is_released(&self, item: StorageItem) -> bool {
        match item {
            StorageItem::Ware(w) => self.release_wares[w.index()],
            StorageItem::Profession(p) => self.release_professions[p.index()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Building {
    pub id: u32,
    pub player: u8,
    pub kind: BuildingKind,
    pub node: HexNode,
    pub built: bool,
    pub construction_progress: u32,
    pub delivered_boards: u16,
    pub delivered_granite: u16,
    pub worker: Option<Profession>,
    pub work_ticks: u32,
    pub inputs: Vec<u16>,
    pub outputs: Vec<u16>,
    pub deposit: u16,
    pub storage: Option<Storage>,
    pub soldiers: u8,
    #[serde(default)]
    pub garrison: Vec<u8>,
    #[serde(default = "default_true")]
    pub gold_supply: bool,
    #[serde(default)]
    pub paused: bool,
    pub ammo: u8,
    pub shipyard_mode: ShipyardMode,
    pub smith_next_shield: bool,
    pub toolsmith_in_progress: Option<Tool>,
    pub production_count: u32,
}

fn default_true() -> bool {
    true
}

impl Building {
    pub fn set_garrison(&mut self, ranks: Vec<u8>) {
        self.soldiers = ranks.len().min(u8::MAX as usize) as u8;
        self.garrison = ranks;
    }

    pub fn add_soldier(&mut self, rank: u8) {
        let cap = if self.kind.is_military() {
            self.kind.military_capacity() as usize
        } else {
            usize::MAX
        };
        if self.garrison.len() < cap {
            self.garrison.push(rank);
            self.soldiers = self.garrison.len().min(u8::MAX as usize) as u8;
        }
    }

    pub fn take_garrison_up_to(&mut self, max: usize) -> Vec<u8> {
        let take = max.min(self.garrison.len());
        let out = self.garrison.split_off(self.garrison.len() - take);
        self.soldiers = self.garrison.len() as u8;
        out
    }

    fn new(id: u32, player: u8, kind: BuildingKind, node: HexNode, built: bool) -> Self {
        Self {
            id,
            player,
            kind,
            node,
            built,
            construction_progress: 0,
            delivered_boards: 0,
            delivered_granite: 0,
            worker: None,
            work_ticks: 0,
            inputs: vec![0; WARE_COUNT],
            outputs: vec![0; WARE_COUNT],
            deposit: kind.starting_deposit(),
            storage: if kind.is_storage() {
                Some(Storage::default())
            } else {
                None
            },
            soldiers: 0,
            garrison: Vec::new(),
            gold_supply: true,
            paused: false,
            ammo: 0,
            shipyard_mode: ShipyardMode::Rowboats,
            smith_next_shield: false,
            toolsmith_in_progress: None,
            production_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerEconomy {
    pub player: u8,
    pub nation: Nation,
    pub tool_orders: [u16; TOOL_COUNT],
    pub tool_priority: [Tool; TOOL_COUNT],
    pub produced: Vec<u32>,
    pub tools_produced: [u32; TOOL_COUNT],
    pub professions_hired: [u32; PROFESSION_COUNT],
    pub soldiers_recruited: u32,
}

impl PlayerEconomy {
    fn new(player: u8, nation: Nation) -> Self {
        Self {
            player,
            nation,
            tool_orders: [0; TOOL_COUNT],
            tool_priority: DEFAULT_TOOL_PRIORITY,
            produced: vec![0; WARE_COUNT],
            tools_produced: [0; TOOL_COUNT],
            professions_hired: [0; PROFESSION_COUNT],
            soldiers_recruited: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportJob {
    pub id: u32,
    pub player: u8,
    pub cargo: Cargo,
    pub from_building: u32,
    pub to_building: u32,
    pub from_node: HexNode,
    pub to_node: HexNode,
    pub total_ticks: u16,
    pub remaining_ticks: u16,
    pub returning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Economy {
    pub players: Vec<PlayerEconomy>,
    pub buildings: Vec<Building>,
    pub jobs: Vec<TransportJob>,
    pub next_building_id: u32,
    pub next_job_id: u32,
    pub logistics_phase: u64,
    pub rejected_deliveries: u32,
    pub jobs_created: u32,
    pub deliveries_completed: u32,
}

impl Default for Economy {
    fn default() -> Self {
        Self::new()
    }
}

impl Building {
    /// Visible construction scaffold stage: 1..=4 while under construction, 0 when built.
    pub fn scaffold_stage(&self) -> u8 {
        if self.built {
            return 0;
        }
        let total = self.kind.construction_ticks().max(1) as u64;
        let p = (self.construction_progress as u64) * 4 / total;
        (p.min(3) as u8) + 1
    }
}

impl Economy {
    pub const fn new() -> Self {
        Self {
            players: Vec::new(),
            buildings: Vec::new(),
            jobs: Vec::new(),
            next_building_id: 1,
            next_job_id: 1,
            logistics_phase: 0,
            rejected_deliveries: 0,
            jobs_created: 0,
            deliveries_completed: 0,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.players.is_empty() && self.buildings.is_empty() && self.jobs.is_empty()
    }

    pub fn add_player(&mut self, nation: Nation) -> u8 {
        let player = self.players.len() as u8;
        self.players.push(PlayerEconomy::new(player, nation));
        player
    }

    pub fn player(&self, player: u8) -> Option<&PlayerEconomy> {
        self.players.get(player as usize)
    }

    pub fn player_mut(&mut self, player: u8) -> Option<&mut PlayerEconomy> {
        self.players.get_mut(player as usize)
    }

    pub fn building(&self, id: u32) -> Option<&Building> {
        self.buildings.iter().find(|b| b.id == id)
    }

    pub fn building_mut(&mut self, id: u32) -> Option<&mut Building> {
        self.buildings.iter_mut().find(|b| b.id == id)
    }

    #[inline]
    pub fn has_building_at(&self, node: HexNode) -> bool {
        self.buildings.iter().any(|b| b.node == node)
    }

    /// Spawns a building directly (tests/demo helper). `built = false` creates a
    /// construction site that needs delivered boards/granite and construction ticks.
    pub fn spawn_building(
        &mut self,
        player: u8,
        kind: BuildingKind,
        node: HexNode,
        built: bool,
        worker: Option<Profession>,
    ) -> u32 {
        let id = self.next_building_id;
        self.next_building_id += 1;
        let mut b = Building::new(id, player, kind, node, built);
        b.worker = worker;
        if !built {
            b.construction_progress = 0;
        }
        self.buildings.push(b);
        id
    }

    /// Queue a construction site; materials and workers are delivered physically.
    pub fn queue_building(&mut self, player: u8, kind: BuildingKind, node: HexNode) -> u32 {
        self.spawn_building(player, kind, node, false, None)
    }

    pub fn spawn_headquarters(&mut self, player: u8, node: HexNode) -> u32 {
        self.spawn_building(player, BuildingKind::Headquarters, node, true, None)
    }

    pub fn demolish_building(&mut self, building_id: u32) -> bool {
        if let Some(pos) = self.buildings.iter().position(|b| b.id == building_id) {
            self.buildings.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn grant_ware(&mut self, storage_id: u32, ware: Ware, count: u16) -> bool {
        if let Some(b) = self.building_mut(storage_id)
            && let Some(st) = &mut b.storage
        {
            st.wares[ware.index()] = st.wares[ware.index()].saturating_add(count);
            return true;
        }
        false
    }

    pub fn grant_profession(
        &mut self,
        storage_id: u32,
        profession: Profession,
        count: u16,
    ) -> bool {
        if let Some(b) = self.building_mut(storage_id)
            && let Some(st) = &mut b.storage
        {
            st.professions[profession.index()] =
                st.professions[profession.index()].saturating_add(count);
            return true;
        }
        false
    }

    pub fn storage_ware(&self, storage_id: u32, ware: Ware) -> u16 {
        self.building(storage_id)
            .and_then(|b| b.storage.as_ref())
            .map(|s| s.wares[ware.index()])
            .unwrap_or(0)
    }

    pub fn storage_profession(&self, storage_id: u32, profession: Profession) -> u16 {
        self.building(storage_id)
            .and_then(|b| b.storage.as_ref())
            .map(|s| s.professions[profession.index()])
            .unwrap_or(0)
    }

    pub fn total_ware_in_storages(&self, player: u8, ware: Ware) -> u32 {
        self.buildings
            .iter()
            .filter(|b| b.player == player)
            .filter_map(|b| b.storage.as_ref())
            .map(|s| s.wares[ware.index()] as u32)
            .sum()
    }

    pub fn total_profession_in_storages(&self, player: u8, profession: Profession) -> u32 {
        self.buildings
            .iter()
            .filter(|b| b.player == player)
            .filter_map(|b| b.storage.as_ref())
            .map(|s| s.professions[profession.index()] as u32)
            .sum()
    }

    pub fn player_produced(&self, player: u8, ware: Ware) -> u32 {
        self.player(player)
            .map(|p| p.produced[ware.index()])
            .unwrap_or(0)
    }

    pub fn player_tools_produced(&self, player: u8, tool: Tool) -> u32 {
        self.player(player)
            .map(|p| p.tools_produced[tool.index()])
            .unwrap_or(0)
    }

    pub fn first_storage(&self, player: u8) -> Option<u32> {
        self.buildings
            .iter()
            .find(|b| b.player == player && b.kind.is_storage())
            .map(|b| b.id)
    }

    pub fn set_tool_order(&mut self, player: u8, tool: Tool, desired: u16) {
        if let Some(p) = self.player_mut(player) {
            p.tool_orders[tool.index()] = desired.min(50);
        }
    }

    /// Moves `tool` one slot up in the toolmaker priority bar.
    pub fn raise_tool_priority(&mut self, player: u8, tool: Tool) {
        if let Some(p) = self.player_mut(player) {
            let idx = p.tool_priority.iter().position(|&t| t == tool);
            if let Some(pos) = idx
                && pos > 0
            {
                p.tool_priority.swap(pos, pos - 1);
            }
        }
    }

    pub fn set_full_tool_priority(&mut self, player: u8, order: [Tool; TOOL_COUNT]) {
        if let Some(p) = self.player_mut(player) {
            p.tool_priority = order;
        }
    }

    pub fn set_storage_lock(&mut self, building_id: u32, item: StorageItem, locked: bool) -> bool {
        if let Some(b) = self.building_mut(building_id)
            && let Some(st) = &mut b.storage
        {
            match item {
                StorageItem::Ware(w) => st.inbound_locked_wares[w.index()] = locked,
                StorageItem::Profession(p) => st.inbound_locked_professions[p.index()] = locked,
            }
            return true;
        }
        false
    }

    pub fn set_storage_release(
        &mut self,
        building_id: u32,
        item: StorageItem,
        release: bool,
    ) -> bool {
        if let Some(b) = self.building_mut(building_id)
            && let Some(st) = &mut b.storage
        {
            match item {
                StorageItem::Ware(w) => st.release_wares[w.index()] = release,
                StorageItem::Profession(p) => st.release_professions[p.index()] = release,
            }
            return true;
        }
        false
    }

    pub fn set_shipyard_mode(&mut self, building_id: u32, mode: ShipyardMode) -> bool {
        if let Some(b) = self.building_mut(building_id)
            && b.kind == BuildingKind::Shipyard
        {
            b.shipyard_mode = mode;
            return true;
        }
        false
    }

    pub fn load_catapult_ammo(&mut self, building_id: u32, count: u8) -> bool {
        if let Some(b) = self.building_mut(building_id)
            && b.kind == BuildingKind::Catapult
        {
            b.ammo = count.min(CATAPULT_AMMO_CAPACITY);
            return true;
        }
        false
    }

    /// Seeds a balanced deterministic starter kit for demonstrations and browser tests.
    pub fn seed_demo_stock(&mut self, player: u8, storage_id: u32) {
        if !self
            .buildings
            .iter()
            .any(|b| b.id == storage_id && b.player == player)
        {
            return;
        }
        let wares: &[(Ware, u16)] = &[
            (Ware::Boards, 44),
            (Ware::Granite, 34),
            (Ware::Wood, 12),
            (Ware::Grain, 24),
            (Ware::Water, 12),
            (Ware::Flour, 8),
            (Ware::Pig, 6),
            (Ware::Fish, 8),
            (Ware::Ham, 6),
            (Ware::Bread, 6),
            (Ware::Beer, 8),
            (Ware::Coal, 24),
            (Ware::IronOre, 24),
            (Ware::GoldOre, 12),
            (Ware::Iron, 24),
            (Ware::GoldCoin, 4),
            (Ware::Sword, 2),
            (Ware::Shield, 2),
        ];
        for &(w, n) in wares {
            self.grant_ware(storage_id, w, n);
        }
        let tools: &[(Tool, u16)] = &[
            (Tool::Tongs, 1),
            (Tool::Axe, 3),
            (Tool::Saw, 3),
            (Tool::Pickaxe, 6),
            (Tool::Hammer, 6),
            (Tool::Shovel, 2),
            (Tool::Crucible, 3),
            (Tool::Rod, 2),
            (Tool::Scythe, 3),
            (Tool::Cleaver, 2),
            (Tool::RollingPin, 2),
            (Tool::Bow, 2),
        ];
        for &(t, n) in tools {
            self.grant_ware(storage_id, t.ware(), n);
        }
        let profs: &[(Profession, u16)] = &[
            (Profession::Assistant, 8),
            (Profession::Miller, 2),
            (Profession::PigFarmer, 2),
            (Profession::Brewer, 2),
            (Profession::DonkeyFarmer, 1),
            (Profession::Scholar, 1),
            (Profession::Carrier, 4),
        ];
        for &(p, n) in profs {
            self.grant_profession(storage_id, p, n);
        }
        self.set_tool_order(player, Tool::Tongs, 1);
        self.set_tool_order(player, Tool::Axe, 3);
        self.set_tool_order(player, Tool::Saw, 3);
        self.set_tool_order(player, Tool::Pickaxe, 5);
        self.set_tool_order(player, Tool::Hammer, 5);
        self.set_tool_order(player, Tool::Shovel, 2);
        self.set_tool_order(player, Tool::Rod, 2);
        self.set_tool_order(player, Tool::Scythe, 3);
        self.set_tool_order(player, Tool::Cleaver, 2);
        self.set_tool_order(player, Tool::RollingPin, 2);
        self.set_tool_order(player, Tool::Crucible, 3);
        self.set_tool_order(player, Tool::Bow, 1);
    }

    /// Builds a complete growing settlement for each of the four nations around
    /// four deterministic map anchors (used by browser E2E and demos).
    pub fn build_demo_for_all_nations(width: u16, height: u16) -> Self {
        let mut economy = Economy::new();
        let w = width.max(32);
        let h = height.max(32);
        let anchors = [
            HexNode::new(w / 4, h / 2),
            HexNode::new((w * 3) / 4, h / 2),
            HexNode::new(w / 2, h / 4),
            HexNode::new(w / 2, (h * 3) / 4),
        ];
        let kinds = [
            BuildingKind::Headquarters,
            BuildingKind::Warehouse,
            BuildingKind::Lumberjack,
            BuildingKind::Forester,
            BuildingKind::Sawmill,
            BuildingKind::Quarry,
            BuildingKind::Farm,
            BuildingKind::Well,
            BuildingKind::Mill,
            BuildingKind::Bakery,
            BuildingKind::PigFarm,
            BuildingKind::Slaughterhouse,
            BuildingKind::Brewery,
            BuildingKind::DonkeyFarm,
            BuildingKind::Fisherman,
            BuildingKind::Hunter,
            BuildingKind::CoalMine,
            BuildingKind::IronMine,
            BuildingKind::GoldMine,
            BuildingKind::GraniteMine,
            BuildingKind::IronSmelter,
            BuildingKind::Mint,
            BuildingKind::Toolsmith,
            BuildingKind::Smith,
            BuildingKind::Shipyard,
            BuildingKind::Catapult,
            BuildingKind::Barracks,
            BuildingKind::Guardhouse,
            BuildingKind::Watchtower,
            BuildingKind::Fortress,
            BuildingKind::ScoutTower,
        ];
        for (p_idx, nation) in Nation::ALL.into_iter().enumerate() {
            let player = economy.add_player(nation);
            let anchor = anchors[p_idx];
            let mut used: Vec<HexNode> = Vec::new();
            let mut hq_id = 0u32;
            for (k_idx, kind) in kinds.into_iter().enumerate() {
                // Deterministic spiral placement around the nation's anchor.
                let mut placed = None;
                for ring in 0..10i32 {
                    for step in 0..(ring * 6 + 1) {
                        let angle = step % 6;
                        let dx = match angle {
                            0 => ring,
                            1 => ring,
                            2 => 0,
                            3 => -ring,
                            4 => -ring,
                            5 => 0,
                            _ => 0,
                        };
                        let dy = match angle {
                            0 => 0,
                            1 => ring,
                            2 => ring,
                            3 => 0,
                            4 => -ring,
                            5 => -ring,
                            _ => 0,
                        };
                        let x = ((anchor.x as i32 + dx).rem_euclid(w as i32)) as u16;
                        let y = ((anchor.y as i32 + dy).rem_euclid(h as i32)) as u16;
                        let node = HexNode::new(x.clamp(1, w - 2), y.clamp(1, h - 2));
                        if !used.contains(&node) {
                            used.push(node);
                            placed = Some(node);
                            break;
                        }
                    }
                    if placed.is_some() {
                        break;
                    }
                }
                let node = placed.unwrap_or(anchor);
                let id = economy.spawn_building(player, kind, node, true, None);
                if let Some(b) = economy.building_mut(id) {
                    // Generous deposits keep the browser demo running for many cycles.
                    if b.deposit > 0 {
                        b.deposit = 500;
                    }
                }
                if k_idx == 0 {
                    hq_id = id;
                }
            }
            economy.seed_demo_stock(player, hq_id);
        }
        economy
    }

    pub fn step(&mut self, width: u16, height: u16) {
        self.advance_jobs(width, height);
        self.tick_buildings();
        self.logistics_phase = self.logistics_phase.wrapping_add(1);
        if self
            .logistics_phase
            .is_multiple_of(LOGISTICS_INTERVAL_TICKS)
        {
            self.run_logistics(width, height);
        }
    }

    fn travel_ticks(from: HexNode, to: HexNode, width: u16, height: u16) -> u16 {
        let (dx, dy) = torus_delta(from, to, width, height);
        let dist = (dx.abs() + (dy * 2).abs()).max(2);
        let edges = (dist / 2).max(1) as u16;
        (edges * TRANSPORT_TICKS_PER_EDGE).clamp(TRANSPORT_TICKS_PER_EDGE, 240)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_job_into(
        jobs: &mut Vec<TransportJob>,
        next_job_id: &mut u32,
        jobs_created: &mut u32,
        player: u8,
        cargo: Cargo,
        from_building: u32,
        to_building: u32,
        from_node: HexNode,
        to_node: HexNode,
        width: u16,
        height: u16,
        returning: bool,
    ) {
        let ticks = Self::travel_ticks(from_node, to_node, width, height);
        let id = *next_job_id;
        *next_job_id += 1;
        *jobs_created += 1;
        jobs.push(TransportJob {
            id,
            player,
            cargo,
            from_building,
            to_building,
            from_node,
            to_node,
            total_ticks: ticks,
            remaining_ticks: ticks,
            returning,
        });
    }

    fn advance_jobs(&mut self, width: u16, height: u16) {
        if self.jobs.is_empty() {
            return;
        }
        let jobs = std::mem::take(&mut self.jobs);
        let mut active = jobs;
        let mut next_active = Vec::new();
        let mut returned = Vec::new();
        let mut next_job_id = self.next_job_id;
        let mut jobs_created = self.jobs_created;
        let mut i = 0;
        while i < active.len() {
            let job = &mut active[i];
            if job.remaining_ticks > 0 {
                job.remaining_ticks -= 1;
            }
            if job.remaining_ticks == 0 {
                let job = active.swap_remove(i);
                let delivered = self.deliver_job(&job);
                if !delivered {
                    // Locked target: send cargo back to its source.
                    Self::spawn_job_into(
                        &mut returned,
                        &mut next_job_id,
                        &mut jobs_created,
                        job.player,
                        job.cargo,
                        job.to_building,
                        job.from_building,
                        job.to_node,
                        job.from_node,
                        width,
                        height,
                        true,
                    );
                }
            } else {
                i += 1;
            }
        }
        next_active.extend(active);
        next_active.extend(returned);
        self.jobs = next_active;
        self.next_job_id = next_job_id;
        self.jobs_created = jobs_created;
    }

    /// Delivers a job's cargo; returns `false` if a locked storage rejected it.
    fn deliver_job(&mut self, job: &TransportJob) -> bool {
        let dest_idx = self.buildings.iter().position(|b| b.id == job.to_building);
        let Some(dest_idx) = dest_idx else {
            return true;
        };
        let player = job.player;
        match job.cargo {
            Cargo::Ware(w) => {
                let b = &mut self.buildings[dest_idx];
                if let Some(st) = &mut b.storage {
                    if st.inbound_locked_wares[w.index()] {
                        self.rejected_deliveries += 1;
                        return false;
                    }
                    st.wares[w.index()] = st.wares[w.index()].saturating_add(1);
                    self.deliveries_completed += 1;
                } else if !b.built {
                    if w == Ware::Boards {
                        b.delivered_boards = b.delivered_boards.saturating_add(1);
                    } else if w == Ware::Granite {
                        b.delivered_granite = b.delivered_granite.saturating_add(1);
                    }
                    self.deliveries_completed += 1;
                } else {
                    b.inputs[w.index()] = (b.inputs[w.index()] + 1).min(MAX_BUILDING_INPUT);
                    self.deliveries_completed += 1;
                }
            }
            Cargo::Profession(p) => {
                let b = &mut self.buildings[dest_idx];
                if let Some(st) = &mut b.storage {
                    if st.inbound_locked_professions[p.index()] {
                        self.rejected_deliveries += 1;
                        return false;
                    }
                    st.professions[p.index()] = st.professions[p.index()].saturating_add(1);
                    self.deliveries_completed += 1;
                } else if b.worker.is_none() && b.built {
                    b.worker = Some(p);
                    if let Some(pe) = self.players.get_mut(player as usize) {
                        pe.professions_hired[p.index()] += 1;
                    }
                    self.deliveries_completed += 1;
                } else {
                    // No longer needed: return as stored profession at source if possible.
                    let src_idx = self
                        .buildings
                        .iter()
                        .position(|x| x.id == job.from_building);
                    if let Some(si) = src_idx
                        && let Some(st) = &mut self.buildings[si].storage
                    {
                        st.professions[p.index()] = st.professions[p.index()].saturating_add(1);
                    }
                    self.deliveries_completed += 1;
                }
            }
            Cargo::Worker(p) => {
                let b = &mut self.buildings[dest_idx];
                if b.built && b.worker.is_none() {
                    b.worker = Some(p);
                    if let Some(pe) = self.players.get_mut(player as usize) {
                        pe.professions_hired[p.index()] += 1;
                    }
                } else if let Some(st) = &mut b.storage {
                    if !st.inbound_locked_professions[p.index()] {
                        st.professions[p.index()] = st.professions[p.index()].saturating_add(1);
                    }
                } else if let Some(src) = self
                    .buildings
                    .iter_mut()
                    .find(|x| x.id == job.from_building)
                    && let Some(st) = &mut src.storage
                {
                    st.professions[p.index()] = st.professions[p.index()].saturating_add(1);
                }
                self.deliveries_completed += 1;
            }
            Cargo::Soldier => {
                let b = &mut self.buildings[dest_idx];
                if b.kind.is_military() && b.soldiers < b.kind.military_capacity() {
                    b.add_soldier(0);
                    if let Some(pe) = self.players.get_mut(player as usize) {
                        pe.soldiers_recruited += 1;
                    }
                }
                self.deliveries_completed += 1;
            }
        }
        true
    }

    fn compute_tool_stock(&self, player: u8) -> [u32; TOOL_COUNT] {
        let mut stock = [0u32; TOOL_COUNT];
        for b in self.buildings.iter().filter(|b| b.player == player) {
            if let Some(st) = &b.storage {
                for t in Tool::ALL {
                    stock[t.index()] += st.wares[t.ware().index()] as u32;
                }
            }
            for t in Tool::ALL {
                stock[t.index()] += b.outputs[t.ware().index()] as u32;
            }
            if let Some(t) = b.toolsmith_in_progress {
                stock[t.index()] += 1;
            }
        }
        for job in self.jobs.iter().filter(|j| j.player == player) {
            if let Cargo::Ware(w) = job.cargo
                && let Some(t) = w.as_tool()
            {
                stock[t.index()] += 1;
            }
        }
        stock
    }

    fn tick_buildings(&mut self) {
        let mut players = std::mem::take(&mut self.players);
        let tool_stocks: Vec<[u32; TOOL_COUNT]> = (0..players.len())
            .map(|p| self.compute_tool_stock(p as u8))
            .collect();
        for b in &mut self.buildings {
            let Some(pe) = players.get_mut(b.player as usize) else {
                continue;
            };
            let stock = tool_stocks
                .get(b.player as usize)
                .copied()
                .unwrap_or([0; TOOL_COUNT]);
            tick_one_building(b, pe, &stock);
        }
        self.players = players;
    }

    fn run_logistics(&mut self, width: u16, height: u16) {
        let mut buildings = std::mem::take(&mut self.buildings);
        let mut jobs = std::mem::take(&mut self.jobs);
        let mut next_job_id = self.next_job_id;
        let mut jobs_created = self.jobs_created;
        let player_count = self.players.len();

        // A. Warehouse / HQ / harbor releases (Auslagern) for wares and professions.
        for i in 0..buildings.len() {
            let player = buildings[i].player;
            if player as usize >= player_count {
                continue;
            }
            let Some(st) = buildings[i].storage.as_ref() else {
                continue;
            };
            let release_wares = st.release_wares.clone();
            let release_profs = st.release_professions;
            let storage_id = buildings[i].id;
            let storage_node = buildings[i].node;
            for w in Ware::ALL {
                if !release_wares[w.index()] {
                    continue;
                }
                if buildings[i]
                    .storage
                    .as_ref()
                    .map(|s| s.wares[w.index()])
                    .unwrap_or(0)
                    == 0
                {
                    continue;
                }
                if let Some(target_idx) = find_other_storage(
                    &buildings,
                    player,
                    StorageItem::Ware(w),
                    Some(i),
                    storage_node,
                    width,
                    height,
                ) {
                    if let Some(st) = buildings[i].storage.as_mut() {
                        st.wares[w.index()] -= 1;
                    }
                    let target_id = buildings[target_idx].id;
                    let target_node = buildings[target_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Ware(w),
                        storage_id,
                        target_id,
                        storage_node,
                        target_node,
                        width,
                        height,
                        false,
                    );
                } else if let Some(target_idx) =
                    find_consumer_for_ware(&buildings, player, w, Some(i))
                    && pending_jobs_to(&jobs, buildings[target_idx].id, Cargo::Ware(w)) == 0
                {
                    if let Some(st) = buildings[i].storage.as_mut() {
                        st.wares[w.index()] -= 1;
                    }
                    let target_id = buildings[target_idx].id;
                    let target_node = buildings[target_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Ware(w),
                        storage_id,
                        target_id,
                        storage_node,
                        target_node,
                        width,
                        height,
                        false,
                    );
                }
            }
            for p in Profession::ALL {
                if !release_profs[p.index()] {
                    continue;
                }
                if buildings[i]
                    .storage
                    .as_ref()
                    .map(|s| s.professions[p.index()])
                    .unwrap_or(0)
                    == 0
                {
                    continue;
                }
                let target_idx = find_worker_slot(&buildings, player, p, Some(i)).or_else(|| {
                    find_other_storage(
                        &buildings,
                        player,
                        StorageItem::Profession(p),
                        Some(i),
                        storage_node,
                        width,
                        height,
                    )
                });
                let Some(target_idx) = target_idx else {
                    continue;
                };
                if buildings[target_idx].kind.is_storage() {
                    if let Some(st) = buildings[i].storage.as_mut() {
                        st.professions[p.index()] -= 1;
                    }
                    let target_id = buildings[target_idx].id;
                    let target_node = buildings[target_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Profession(p),
                        storage_id,
                        target_id,
                        storage_node,
                        target_node,
                        width,
                        height,
                        false,
                    );
                } else if pending_worker_jobs_to(&jobs, buildings[target_idx].id) == 0 {
                    if let Some(st) = buildings[i].storage.as_mut() {
                        st.professions[p.index()] -= 1;
                    }
                    let target_id = buildings[target_idx].id;
                    let target_node = buildings[target_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Worker(p),
                        storage_id,
                        target_id,
                        storage_node,
                        target_node,
                        width,
                        height,
                        false,
                    );
                }
            }
        }

        // B. Construction material delivery.
        for i in 0..buildings.len() {
            let player = buildings[i].player;
            if player as usize >= player_count || buildings[i].built {
                continue;
            }
            let kind = buildings[i].kind;
            let cost = kind.build_cost();
            let site_id = buildings[i].id;
            let site_node = buildings[i].node;
            let deliveries: [(Ware, u16, u16); 2] = [
                (Ware::Boards, cost.boards, buildings[i].delivered_boards),
                (Ware::Granite, cost.granite, buildings[i].delivered_granite),
            ];
            for (ware, needed, delivered) in deliveries {
                if delivered >= needed {
                    continue;
                }
                let pending = pending_jobs_to(&jobs, site_id, Cargo::Ware(ware));
                if delivered + pending >= needed {
                    continue;
                }
                if let Some(src_idx) =
                    find_storage_with_ware(&buildings, player, ware, None, site_node, width, height)
                    && let Some(st) = buildings[src_idx].storage.as_mut()
                    && st.wares[ware.index()] > 0
                {
                    st.wares[ware.index()] -= 1;
                    let src_id = buildings[src_idx].id;
                    let src_node = buildings[src_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Ware(ware),
                        src_id,
                        site_id,
                        src_node,
                        site_node,
                        width,
                        height,
                        false,
                    );
                }
            }
        }

        // C. Worker / profession recruitment (tools are consumed from HQ/warehouse).
        for i in 0..buildings.len() {
            let player = buildings[i].player;
            if player as usize >= player_count {
                continue;
            }
            if !buildings[i].built || buildings[i].worker.is_some() {
                continue;
            }
            let Some(prof) = buildings[i].kind.required_profession() else {
                continue;
            };
            if buildings[i].kind == BuildingKind::Catapult
                && buildings[i].ammo > 0
                && buildings[i].worker.is_some()
            {
                continue;
            }
            let b_id = buildings[i].id;
            let b_node = buildings[i].node;
            if pending_worker_jobs_to(&jobs, b_id) > 0 {
                continue;
            }
            let mut chosen: Option<(usize, bool)> = None;
            for (j, src) in buildings.iter().enumerate() {
                if src.player != player || !src.built {
                    continue;
                }
                let Some(st) = &src.storage else {
                    continue;
                };
                if st.professions[prof.index()] > 0 {
                    chosen = Some((j, false));
                    break;
                }
                if chosen.is_none()
                    && let Some(tool) = prof.required_tool()
                    && st.wares[tool.ware().index()] > 0
                {
                    chosen = Some((j, true));
                }
            }
            if let Some((src_idx, use_tool)) = chosen {
                let tool = prof.required_tool();
                if let Some(st) = buildings[src_idx].storage.as_mut() {
                    if use_tool {
                        let t = tool.expect("tool-bound profession");
                        st.wares[t.ware().index()] -= 1;
                    } else {
                        st.professions[prof.index()] -= 1;
                    }
                } else {
                    continue;
                }
                let src_id = buildings[src_idx].id;
                let src_node = buildings[src_idx].node;
                Self::spawn_job_into(
                    &mut jobs,
                    &mut next_job_id,
                    &mut jobs_created,
                    player,
                    Cargo::Worker(prof),
                    src_id,
                    b_id,
                    src_node,
                    b_node,
                    width,
                    height,
                    false,
                );
            }
        }

        // D. Input deliveries for production buildings. Rotating the start
        // offset each logistics pass prevents the first building in the list
        // from starving later consumers of scarce wares (e.g. grain).
        let pass_offset =
            ((self.logistics_phase / LOGISTICS_INTERVAL_TICKS) as usize) % buildings.len().max(1);
        for k in 0..buildings.len() {
            let i = (k + pass_offset) % buildings.len();
            let player = buildings[i].player;
            if player as usize >= player_count
                || !buildings[i].built
                || buildings[i].worker.is_none()
                || buildings[i].kind.is_storage()
                || buildings[i].kind.is_military()
            {
                continue;
            }
            let kind = buildings[i].kind;
            let b_id = buildings[i].id;
            let b_node = buildings[i].node;
            let mut need: Vec<(Ware, u16)> = Vec::new();
            if kind == BuildingKind::Toolsmith {
                if let Some(tool) = buildings[i].toolsmith_in_progress {
                    need.push((Ware::Boards, 1));
                    if tool.needs_iron() {
                        need.push((Ware::Iron, 1));
                    }
                }
            } else if kind == BuildingKind::Smith {
                need.push((Ware::Iron, 1));
                need.push((Ware::Coal, 1));
            } else if kind == BuildingKind::Shipyard {
                let recipe = buildings[i].shipyard_mode.recipe();
                for &(w, n) in recipe.inputs {
                    need.push((w, n));
                }
            } else if let Some(recipe) = kind.static_recipe() {
                if recipe.requires_food {
                    if buildings[i].deposit > 0 {
                        let total_food: u16 = Ware::ALL
                            .iter()
                            .filter(|w| w.is_food())
                            .map(|w| buildings[i].inputs[w.index()])
                            .sum();
                        if total_food < 2 && pending_food_jobs_to(&jobs, b_id) < 2 {
                            let pref = kind.mine_food_preference();
                            let mut candidates: Vec<Ware> = Vec::new();
                            if let Some(p) = pref.preferred() {
                                candidates.push(p);
                            }
                            for f in [Ware::Fish, Ware::Bread, Ware::Ham] {
                                if !candidates.contains(&f) {
                                    candidates.push(f);
                                }
                            }
                            // Request only one food type at a time (preferred first).
                            let mut chosen_food = None;
                            for f in candidates {
                                if find_storage_with_ware(
                                    &buildings, player, f, None, b_node, width, height,
                                )
                                .is_some()
                                {
                                    chosen_food = Some(f);
                                    break;
                                }
                            }
                            if let Some(f) = chosen_food
                                && let Some(src_idx) = find_storage_with_ware(
                                    &buildings, player, f, None, b_node, width, height,
                                )
                                && let Some(st) = buildings[src_idx].storage.as_mut()
                                && st.wares[f.index()] > 0
                            {
                                st.wares[f.index()] -= 1;
                                let src_id = buildings[src_idx].id;
                                let src_node = buildings[src_idx].node;
                                Self::spawn_job_into(
                                    &mut jobs,
                                    &mut next_job_id,
                                    &mut jobs_created,
                                    player,
                                    Cargo::Ware(f),
                                    src_id,
                                    b_id,
                                    src_node,
                                    b_node,
                                    width,
                                    height,
                                    false,
                                );
                            }
                        }
                    }
                } else {
                    for &(w, n) in recipe.inputs {
                        need.push((w, n));
                    }
                }
            }
            for (w, qty) in need {
                if buildings[i].inputs[w.index()] >= MAX_BUILDING_INPUT {
                    continue;
                }
                let pending = pending_jobs_to(&jobs, b_id, Cargo::Ware(w));
                let target_stock: u16 = (qty * 2).clamp(qty, MAX_BUILDING_INPUT);
                if buildings[i].inputs[w.index()] + pending >= target_stock {
                    continue;
                }
                if let Some(src_idx) =
                    find_storage_with_ware(&buildings, player, w, None, b_node, width, height)
                    && let Some(st) = buildings[src_idx].storage.as_mut()
                    && st.wares[w.index()] > 0
                {
                    st.wares[w.index()] -= 1;
                    let src_id = buildings[src_idx].id;
                    let src_node = buildings[src_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Ware(w),
                        src_id,
                        b_id,
                        src_node,
                        b_node,
                        width,
                        height,
                        false,
                    );
                }
            }
        }

        // E. Soldier recruitment (beer + sword + shield must come from the same storage).
        for i in 0..buildings.len() {
            let player = buildings[i].player;
            if player as usize >= player_count
                || !buildings[i].built
                || !buildings[i].kind.is_military()
                || buildings[i].soldiers >= buildings[i].kind.military_capacity()
            {
                continue;
            }
            let b_id = buildings[i].id;
            let b_node = buildings[i].node;
            if pending_soldier_jobs_to(&jobs, b_id) > 0 {
                continue;
            }
            let mut chosen = None;
            for (j, src) in buildings.iter().enumerate() {
                if src.player != player || !src.built || j == i {
                    continue;
                }
                let Some(st) = &src.storage else {
                    continue;
                };
                if st.wares[Ware::Beer.index()] > 0
                    && st.wares[Ware::Sword.index()] > 0
                    && st.wares[Ware::Shield.index()] > 0
                {
                    chosen = Some(j);
                    break;
                }
            }
            if let Some(src_idx) = chosen {
                if let Some(st) = buildings[src_idx].storage.as_mut() {
                    st.wares[Ware::Beer.index()] -= 1;
                    st.wares[Ware::Sword.index()] -= 1;
                    st.wares[Ware::Shield.index()] -= 1;
                }
                let src_id = buildings[src_idx].id;
                let src_node = buildings[src_idx].node;
                Self::spawn_job_into(
                    &mut jobs,
                    &mut next_job_id,
                    &mut jobs_created,
                    player,
                    Cargo::Soldier,
                    src_id,
                    b_id,
                    src_node,
                    b_node,
                    width,
                    height,
                    false,
                );
            }
        }

        // F. Output dispatch from production buildings into unlocked storages.
        for i in 0..buildings.len() {
            let player = buildings[i].player;
            if player as usize >= player_count
                || !buildings[i].built
                || buildings[i].kind.is_storage()
            {
                continue;
            }
            let b_id = buildings[i].id;
            let b_node = buildings[i].node;
            for w in Ware::ALL {
                if buildings[i].outputs[w.index()] == 0 {
                    continue;
                }
                if pending_jobs_from(&jobs, b_id, Cargo::Ware(w)) > 0 {
                    continue;
                }
                if let Some(dst_idx) = find_storage_for_delivery(
                    &buildings,
                    player,
                    StorageItem::Ware(w),
                    b_node,
                    width,
                    height,
                ) {
                    if let Some(st) = buildings[i].outputs.get_mut(w.index()) {
                        *st -= 1;
                    }
                    let dst_id = buildings[dst_idx].id;
                    let dst_node = buildings[dst_idx].node;
                    Self::spawn_job_into(
                        &mut jobs,
                        &mut next_job_id,
                        &mut jobs_created,
                        player,
                        Cargo::Ware(w),
                        b_id,
                        dst_id,
                        b_node,
                        dst_node,
                        width,
                        height,
                        false,
                    );
                }
            }
        }

        // G. Forester replenishes nearby lumberjack forest deposits.
        for i in 0..buildings.len() {
            if !buildings[i].built || buildings[i].kind != BuildingKind::Forester {
                continue;
            }
            if buildings[i].deposit == 0 {
                continue;
            }
            let player = buildings[i].player;
            if let Some(j) = buildings.iter().position(|b| {
                b.player == player
                    && b.kind == BuildingKind::Lumberjack
                    && b.deposit < BuildingKind::Lumberjack.starting_deposit()
            }) {
                buildings[i].deposit -= 1;
                buildings[j].deposit += 1;
            }
        }

        self.buildings = buildings;
        self.jobs = jobs;
        self.next_job_id = next_job_id;
        self.jobs_created = jobs_created;
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u32(self.players.len() as u32);
        for p in &self.players {
            h.write_u8(p.player);
            h.write_u8(p.nation as u8);
            for &o in &p.tool_orders {
                h.write_u16(o);
            }
            for &t in &p.tool_priority {
                h.write_u8(t as u8);
            }
            for &n in &p.produced {
                h.write_u32(n);
            }
            for &n in &p.tools_produced {
                h.write_u32(n);
            }
            for &n in &p.professions_hired {
                h.write_u32(n);
            }
            h.write_u32(p.soldiers_recruited);
        }
        h.write_u32(self.buildings.len() as u32);
        for b in &self.buildings {
            h.write_u32(b.id);
            h.write_u8(b.player);
            h.write_u8(b.kind as u8);
            h.write_u16(b.node.x);
            h.write_u16(b.node.y);
            h.write_bool(b.built);
            h.write_u32(b.construction_progress);
            h.write_u16(b.delivered_boards);
            h.write_u16(b.delivered_granite);
            match b.worker {
                Some(p) => {
                    h.write_bool(true);
                    h.write_u8(p as u8);
                }
                None => h.write_bool(false),
            }
            h.write_u32(b.work_ticks);
            for &n in &b.inputs {
                h.write_u16(n);
            }
            for &n in &b.outputs {
                h.write_u16(n);
            }
            h.write_u16(b.deposit);
            match &b.storage {
                Some(st) => {
                    h.write_bool(true);
                    for &n in &st.wares {
                        h.write_u16(n);
                    }
                    for &n in &st.professions {
                        h.write_u16(n);
                    }
                    for &v in &st.inbound_locked_wares {
                        h.write_bool(v);
                    }
                    for &v in &st.inbound_locked_professions {
                        h.write_bool(v);
                    }
                    for &v in &st.release_wares {
                        h.write_bool(v);
                    }
                    for &v in &st.release_professions {
                        h.write_bool(v);
                    }
                }
                None => h.write_bool(false),
            }
            h.write_u8(b.soldiers);
            h.write_u32(b.garrison.len() as u32);
            for &r in &b.garrison {
                h.write_u8(r);
            }
            h.write_bool(b.gold_supply);
            h.write_bool(b.paused);
            h.write_u8(b.ammo);
            h.write_u8(b.shipyard_mode as u8);
            h.write_bool(b.smith_next_shield);
            match b.toolsmith_in_progress {
                Some(t) => {
                    h.write_bool(true);
                    h.write_u8(t as u8);
                }
                None => h.write_bool(false),
            }
            h.write_u32(b.production_count);
        }
        h.write_u32(self.jobs.len() as u32);
        for j in &self.jobs {
            h.write_u32(j.id);
            h.write_u8(j.player);
            match j.cargo {
                Cargo::Ware(w) => {
                    h.write_u8(0);
                    h.write_u8(w as u8);
                }
                Cargo::Profession(p) => {
                    h.write_u8(1);
                    h.write_u8(p as u8);
                }
                Cargo::Worker(p) => {
                    h.write_u8(2);
                    h.write_u8(p as u8);
                }
                Cargo::Soldier => {
                    h.write_u8(3);
                    h.write_u8(0);
                }
            }
            h.write_u32(j.from_building);
            h.write_u32(j.to_building);
            h.write_u16(j.from_node.x);
            h.write_u16(j.from_node.y);
            h.write_u16(j.to_node.x);
            h.write_u16(j.to_node.y);
            h.write_u16(j.total_ticks);
            h.write_u16(j.remaining_ticks);
            h.write_bool(j.returning);
        }
        h.write_u32(self.next_building_id);
        h.write_u32(self.next_job_id);
        h.write_u64(self.logistics_phase);
        h.write_u32(self.rejected_deliveries);
        h.write_u32(self.jobs_created);
        h.write_u32(self.deliveries_completed);
    }
}

/// Progresses one building by one tick. Free function to keep borrows disjoint.
fn tick_one_building(b: &mut Building, pe: &mut PlayerEconomy, tool_stock: &[u32; TOOL_COUNT]) {
    if !b.built {
        let cost = b.kind.build_cost();
        if b.delivered_boards >= cost.boards && b.delivered_granite >= cost.granite {
            b.construction_progress += 1;
            if b.construction_progress >= b.kind.construction_ticks().max(1) {
                b.built = true;
                b.construction_progress = 0;
            }
        }
        return;
    }
    if b.kind.is_storage() || b.kind == BuildingKind::Catapult || b.paused {
        return;
    }
    if b.kind == BuildingKind::ScoutTower {
        return;
    }
    if b.kind.required_profession().is_some() && b.worker.is_none() {
        return;
    }
    if b.kind.is_military() {
        return;
    }
    if b.kind == BuildingKind::Forester {
        let cycle = 900;
        b.work_ticks += 1;
        if b.work_ticks >= cycle {
            b.work_ticks = 0;
            b.production_count += 1;
            b.deposit = (b.deposit + 1).min(BuildingKind::Lumberjack.starting_deposit());
        }
        return;
    }
    if b.kind == BuildingKind::Toolsmith {
        if b.toolsmith_in_progress.is_none() {
            let mut chosen = None;
            for &tool in &pe.tool_priority {
                if tool_stock[tool.index()] < pe.tool_orders[tool.index()] as u32 {
                    chosen = Some(tool);
                    break;
                }
            }
            let Some(tool) = chosen else {
                b.work_ticks = 0;
                return;
            };
            b.toolsmith_in_progress = Some(tool);
            b.work_ticks = 0;
        }
        let tool = b.toolsmith_in_progress.unwrap();
        let has_inputs = b.inputs[Ware::Boards.index()] >= 1
            && (!tool.needs_iron() || b.inputs[Ware::Iron.index()] >= 1);
        let output_full = b.outputs[tool.ware().index()] >= MAX_BUILDING_OUTPUT;
        if !has_inputs || output_full {
            return;
        }
        b.work_ticks += 1;
        if b.work_ticks >= 900 {
            b.work_ticks = 0;
            b.inputs[Ware::Boards.index()] -= 1;
            if tool.needs_iron() {
                b.inputs[Ware::Iron.index()] -= 1;
            }
            b.outputs[tool.ware().index()] += 1;
            b.toolsmith_in_progress = None;
            b.production_count += 1;
            pe.tools_produced[tool.index()] += 1;
            pe.produced[tool.ware().index()] += 1;
        }
        return;
    }
    if b.kind == BuildingKind::Smith {
        if b.inputs[Ware::Iron.index()] < 1 || b.inputs[Ware::Coal.index()] < 1 {
            return;
        }
        let out = if b.smith_next_shield {
            Ware::Shield
        } else {
            Ware::Sword
        };
        if b.outputs[out.index()] >= MAX_BUILDING_OUTPUT {
            return;
        }
        b.work_ticks += 1;
        if b.work_ticks >= 900 {
            b.work_ticks = 0;
            b.inputs[Ware::Iron.index()] -= 1;
            b.inputs[Ware::Coal.index()] -= 1;
            b.outputs[out.index()] += 1;
            b.smith_next_shield = !b.smith_next_shield;
            b.production_count += 1;
            pe.produced[out.index()] += 1;
        }
        return;
    }
    if b.kind == BuildingKind::Shipyard {
        let recipe = b.shipyard_mode.recipe();
        let inputs_ok = recipe.inputs.iter().all(|&(w, n)| b.inputs[w.index()] >= n);
        let output_full = recipe
            .outputs
            .iter()
            .any(|&(w, _)| b.outputs[w.index()] >= MAX_BUILDING_OUTPUT);
        if !inputs_ok || output_full {
            return;
        }
        b.work_ticks += 1;
        if b.work_ticks >= recipe.cycle_ticks {
            b.work_ticks = 0;
            for &(w, n) in recipe.inputs {
                b.inputs[w.index()] -= n;
            }
            for &(w, n) in recipe.outputs {
                b.outputs[w.index()] += n;
                pe.produced[w.index()] += n as u32;
            }
            b.production_count += 1;
        }
        return;
    }
    let Some(recipe) = b.kind.static_recipe() else {
        return;
    };
    let output_full = recipe
        .outputs
        .iter()
        .any(|&(w, _)| b.outputs[w.index()] >= MAX_BUILDING_OUTPUT);
    if output_full {
        return;
    }
    if recipe.requires_food {
        if b.deposit == 0 {
            return;
        }
        let pref = b.kind.mine_food_preference();
        // Preferred food first, then any other accepted food.
        let order: [Ware; 3] = match pref.preferred() {
            Some(p) => {
                let mut arr = [p, Ware::Fish, Ware::Bread];
                if p == Ware::Fish {
                    arr = [Ware::Fish, Ware::Bread, Ware::Ham];
                } else if p == Ware::Bread {
                    arr = [Ware::Bread, Ware::Fish, Ware::Ham];
                } else if p == Ware::Ham {
                    arr = [Ware::Ham, Ware::Fish, Ware::Bread];
                }
                arr
            }
            None => [Ware::Fish, Ware::Bread, Ware::Ham],
        };
        let chosen = order.iter().copied().find(|&w| b.inputs[w.index()] > 0);
        let Some(food) = chosen else {
            return;
        };
        let full = pref.is_full_speed(food);
        b.work_ticks += if full { 2 } else { 1 };
        if b.work_ticks >= recipe.cycle_ticks {
            b.work_ticks = 0;
            b.inputs[food.index()] -= 1;
            b.deposit = b.deposit.saturating_sub(1);
            for &(w, n) in recipe.outputs {
                b.outputs[w.index()] += n;
                pe.produced[w.index()] += n as u32;
            }
            b.production_count += 1;
        }
        return;
    }
    let inputs_ok = recipe.inputs.iter().all(|&(w, n)| b.inputs[w.index()] >= n);
    if !inputs_ok {
        return;
    }
    if b.kind.consumes_deposit() && b.deposit == 0 {
        return;
    }
    b.work_ticks += 1;
    if b.work_ticks >= recipe.cycle_ticks {
        b.work_ticks = 0;
        for &(w, n) in recipe.inputs {
            b.inputs[w.index()] -= n;
        }
        if b.kind.consumes_deposit() {
            b.deposit = b.deposit.saturating_sub(1);
        }
        for &(w, n) in recipe.outputs {
            b.outputs[w.index()] += n;
            pe.produced[w.index()] += n as u32;
        }
        b.production_count += 1;
    }
}

fn torus_delta(a: HexNode, b: HexNode, width: u16, height: u16) -> (i32, i32) {
    let w2 = width as i32 * 2;
    let h = height as i32;
    let ax = a.x as i32 * 2 + (a.y as i32 & 1);
    let bx = b.x as i32 * 2 + (b.y as i32 & 1);
    let mut dx = bx - ax;
    if dx > w2 / 2 {
        dx -= w2;
    } else if dx < -w2 / 2 {
        dx += w2;
    }
    let mut dy = b.y as i32 - a.y as i32;
    if dy > h / 2 {
        dy -= h;
    } else if dy < -h / 2 {
        dy += h;
    }
    (dx, dy)
}

fn distance_metric(a: HexNode, b: HexNode, width: u16, height: u16) -> i32 {
    let (dx, dy) = torus_delta(a, b, width, height);
    dx.abs() + (dy * 2).abs()
}

fn pending_jobs_to(jobs: &[TransportJob], to_building: u32, cargo: Cargo) -> u16 {
    jobs.iter()
        .filter(|j| j.to_building == to_building && j.cargo == cargo)
        .count() as u16
}

fn pending_worker_jobs_to(jobs: &[TransportJob], to_building: u32) -> u16 {
    jobs.iter()
        .filter(|j| j.to_building == to_building && matches!(j.cargo, Cargo::Worker(_)))
        .count() as u16
}

fn pending_soldier_jobs_to(jobs: &[TransportJob], to_building: u32) -> u16 {
    jobs.iter()
        .filter(|j| j.to_building == to_building && matches!(j.cargo, Cargo::Soldier))
        .count() as u16
}

fn pending_food_jobs_to(jobs: &[TransportJob], to_building: u32) -> u16 {
    jobs.iter()
        .filter(|j| {
            j.to_building == to_building && matches!(j.cargo, Cargo::Ware(w) if w.is_food())
        })
        .count() as u16
}

fn pending_jobs_from(jobs: &[TransportJob], from_building: u32, cargo: Cargo) -> u16 {
    jobs.iter()
        .filter(|j| j.from_building == from_building && j.cargo == cargo)
        .count() as u16
}

fn find_storage_with_ware(
    buildings: &[Building],
    player: u8,
    ware: Ware,
    exclude: Option<usize>,
    near: HexNode,
    width: u16,
    height: u16,
) -> Option<usize> {
    buildings
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            Some(*i) != exclude
                && b.player == player
                && b.built
                && b.storage
                    .as_ref()
                    .map(|s| s.wares[ware.index()] > 0)
                    .unwrap_or(false)
        })
        .min_by_key(|(i, b)| (distance_metric(near, b.node, width, height), *i))
        .map(|(i, _)| i)
}

fn find_storage_for_delivery(
    buildings: &[Building],
    player: u8,
    item: StorageItem,
    near: HexNode,
    width: u16,
    height: u16,
) -> Option<usize> {
    buildings
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            b.player == player
                && b.built
                && b.storage
                    .as_ref()
                    .map(|s| !s.is_locked(item))
                    .unwrap_or(false)
        })
        .min_by_key(|(i, b)| (distance_metric(near, b.node, width, height), *i))
        .map(|(i, _)| i)
}

fn find_other_storage(
    buildings: &[Building],
    player: u8,
    item: StorageItem,
    exclude: Option<usize>,
    near: HexNode,
    width: u16,
    height: u16,
) -> Option<usize> {
    buildings
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            Some(*i) != exclude
                && b.player == player
                && b.built
                && b.storage
                    .as_ref()
                    .map(|s| !s.is_locked(item))
                    .unwrap_or(false)
        })
        .min_by_key(|(i, b)| (distance_metric(near, b.node, width, height), *i))
        .map(|(i, _)| i)
}

fn find_consumer_for_ware(
    buildings: &[Building],
    player: u8,
    ware: Ware,
    exclude: Option<usize>,
) -> Option<usize> {
    buildings
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            if Some(*i) == exclude || b.player != player || !b.built || b.kind.is_storage() {
                return false;
            }
            if b.inputs[ware.index()] + 2 > MAX_BUILDING_INPUT {
                return false;
            }
            if !b.built {
                return false;
            }
            if !b.kind.is_storage() && !b.built {
                return false;
            }
            if b.kind == BuildingKind::Toolsmith {
                return b
                    .toolsmith_in_progress
                    .map(|t| ware == Ware::Boards || (ware == Ware::Iron && t.needs_iron()))
                    .unwrap_or(ware == Ware::Boards);
            }
            if b.kind == BuildingKind::Smith {
                return ware == Ware::Iron || ware == Ware::Coal;
            }
            if b.kind == BuildingKind::Shipyard {
                return b
                    .shipyard_mode
                    .recipe()
                    .inputs
                    .iter()
                    .any(|&(w, _)| w == ware);
            }
            if let Some(recipe) = b.kind.static_recipe() {
                if recipe.requires_food {
                    return ware.is_food();
                }
                return recipe.inputs.iter().any(|&(w, _)| w == ware);
            }
            false
        })
        .map(|(i, _)| i)
        .next()
}

fn find_worker_slot(
    buildings: &[Building],
    player: u8,
    prof: Profession,
    exclude: Option<usize>,
) -> Option<usize> {
    buildings
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            Some(*i) != exclude
                && b.player == player
                && b.built
                && b.worker.is_none()
                && b.kind.required_profession() == Some(prof)
        })
        .map(|(i, _)| i)
        .next()
}
