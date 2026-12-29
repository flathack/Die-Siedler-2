//! Authentic Settlers II Flag (8 ware slots), Road / Donkey-Road / Waterway construction,
//! dedicated Carrier + Pack-Donkey + Rowboat agents (returning to road midpoint when idle),
//! and congestion-aware reservation & routing with zero lost or duplicated wares on demolition.

use crate::hash::CanonicalHasher;
use crate::hex::{HexDir, HexNode, step_toroidal};
use crate::sites::{TerrainSiteClass, incident_triangles, recompute_all_sites};
use crate::wares::{TransportPriorityConfig, WareType};
use crate::world::SimWorld;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

pub const MAX_FLAG_SLOTS: usize = 8;
pub const DONKEY_UPGRADE_DELIVERIES: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum RoadSlope {
    Flat = 0,
    Gentle = 1,
    Medium = 2,
    Steep = 3,
}

impl RoadSlope {
    pub const fn from_dh(abs_dh: u8) -> Self {
        match abs_dh {
            0 => Self::Flat,
            1 => Self::Gentle,
            2 | 3 => Self::Medium,
            _ => Self::Steep,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum RoadKind {
    Normal = 0,
    DonkeyRoad = 1,
    Waterway = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum RoadAgentKind {
    Carrier = 0,
    PackDonkey = 1,
    Rowboat = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WareDestination {
    Flag(u32),
    NearestWarehouse(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InTransitWare {
    pub uid: u64,
    pub ware: WareType,
    pub owner: u8,
    pub dest: WareDestination,
    pub wait_ticks: u32,
    pub next_hop_road: Option<u32>,
    pub claimed_by_agent: Option<u32>,
}

impl InTransitWare {
    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u64(self.uid);
        h.write_u8(self.ware as u8);
        h.write_u8(self.owner);
        match self.dest {
            WareDestination::Flag(fid) => {
                h.write_u8(1);
                h.write_u32(fid);
            }
            WareDestination::NearestWarehouse(pid) => {
                h.write_u8(2);
                h.write_u8(pid);
            }
        }
        h.write_u32(self.wait_ticks);
        h.write_u32(self.next_hop_road.unwrap_or(0));
        h.write_u32(self.claimed_by_agent.unwrap_or(0));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlagNode {
    pub id: u32,
    pub owner: u8,
    pub node: HexNode,
    pub is_warehouse_entrance: bool,
    /// Physical 8-slot storage at the base of the flag (`slots.len() <= MAX_FLAG_SLOTS`).
    pub slots: Vec<InTransitWare>,
    /// Count of wares that reached their final destination at this flag.
    pub delivered_count: u32,
    /// Exact UIDs delivered here (retained in bounded ring or full ledger for conservation checks).
    pub delivered_uids: Vec<u64>,
}

impl FlagNode {
    pub fn new(id: u32, owner: u8, node: HexNode, is_warehouse_entrance: bool) -> Self {
        Self {
            id,
            owner,
            node,
            is_warehouse_entrance,
            slots: Vec::with_capacity(MAX_FLAG_SLOTS),
            delivered_count: 0,
            delivered_uids: Vec::new(),
        }
    }

    pub fn has_free_slot(&self) -> bool {
        self.slots.len() < MAX_FLAG_SLOTS
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u32(self.id);
        h.write_u8(self.owner);
        h.write_u16(self.node.x);
        h.write_u16(self.node.y);
        h.write_bool(self.is_warehouse_entrance);
        h.write_u32(self.slots.len() as u32);
        for w in &self.slots {
            w.hash_into(h);
        }
        h.write_u32(self.delivered_count);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadAgentTask {
    Idle,
    WalkingToPickup { at_end_b: bool, ware_uid: u64 },
    Carrying { to_end_b: bool, ware: InTransitWare },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadAgent {
    pub id: u32,
    pub kind: RoadAgentKind,
    /// Distance along `road.nodes` in permille (`0` = `flag_a`, `(nodes.len()-1)*1000` = `flag_b`).
    pub pos_permille: u32,
    pub prev_pos_permille: u32,
    pub facing: HexDir,
    pub task: RoadAgentTask,
}

impl RoadAgent {
    pub fn new(id: u32, kind: RoadAgentKind, midpoint_permille: u32) -> Self {
        Self {
            id,
            kind,
            pos_permille: midpoint_permille,
            prev_pos_permille: midpoint_permille,
            facing: HexDir::East,
            task: RoadAgentTask::Idle,
        }
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u32(self.id);
        h.write_u8(self.kind as u8);
        h.write_u32(self.pos_permille);
        h.write_u8(self.facing as u8);
        match &self.task {
            RoadAgentTask::Idle => h.write_u8(0),
            RoadAgentTask::WalkingToPickup { at_end_b, ware_uid } => {
                h.write_u8(1);
                h.write_bool(*at_end_b);
                h.write_u64(*ware_uid);
            }
            RoadAgentTask::Carrying { to_end_b, ware } => {
                h.write_u8(2);
                h.write_bool(*to_end_b);
                ware.hash_into(h);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadSegment {
    pub id: u32,
    pub owner: u8,
    pub flag_a: u32,
    pub flag_b: u32,
    pub nodes: Vec<HexNode>,
    pub dirs: Vec<HexDir>,
    pub kind: RoadKind,
    pub traffic_deliveries: u32,
    pub primary_agent: RoadAgent,
    pub donkey_agent: Option<RoadAgent>,
}

impl RoadSegment {
    #[inline]
    pub fn edge_count(&self) -> u32 {
        self.nodes.len().saturating_sub(1) as u32
    }

    #[inline]
    pub fn max_permille(&self) -> u32 {
        self.edge_count() * 1000
    }

    #[inline]
    pub fn midpoint_permille(&self) -> u32 {
        self.max_permille() / 2
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u32(self.id);
        h.write_u8(self.owner);
        h.write_u32(self.flag_a);
        h.write_u32(self.flag_b);
        h.write_u32(self.nodes.len() as u32);
        for n in &self.nodes {
            h.write_u16(n.x);
            h.write_u16(n.y);
        }
        h.write_u8(self.kind as u8);
        h.write_u32(self.traffic_deliveries);
        self.primary_agent.hash_into(h);
        h.write_bool(self.donkey_agent.is_some());
        if let Some(d) = &self.donkey_agent {
            d.hash_into(h);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogisticsNetwork {
    pub next_flag_id: u32,
    pub next_road_id: u32,
    pub next_agent_id: u32,
    pub next_ware_uid: u64,
    pub flags: BTreeMap<u32, FlagNode>,
    pub roads: BTreeMap<u32, RoadSegment>,
    pub priorities: BTreeMap<u8, TransportPriorityConfig>,
    /// Available pack donkeys per player (supplied by HQ & Donkey Breeder).
    pub donkey_pool: BTreeMap<u8, u32>,
    /// Available rowboats per player (supplied by HQ & Shipyard).
    pub rowboat_pool: BTreeMap<u8, u32>,
    /// Wares salvaged into HQ/warehouse storage when an isolated flag/road is demolished.
    pub warehouse_salvaged_uids: Vec<u64>,
    pub routing_dirty: bool,
}

impl Default for LogisticsNetwork {
    fn default() -> Self {
        Self::new()
    }
}

impl LogisticsNetwork {
    pub fn new() -> Self {
        Self {
            next_flag_id: 1,
            next_road_id: 1,
            next_agent_id: 1,
            next_ware_uid: 1,
            flags: BTreeMap::new(),
            roads: BTreeMap::new(),
            priorities: BTreeMap::new(),
            donkey_pool: BTreeMap::new(),
            rowboat_pool: BTreeMap::new(),
            warehouse_salvaged_uids: Vec::new(),
            routing_dirty: true,
        }
    }

    pub fn flag_at_node(&self, node: HexNode) -> Option<&FlagNode> {
        self.flags.values().find(|f| f.node == node)
    }

    pub fn flag_id_at_node(&self, node: HexNode) -> Option<u32> {
        self.flag_at_node(node).map(|f| f.id)
    }

    /// Count every unique ware UID currently alive across all flags, road carriers/donkeys/boats,
    /// destination deliveries, and salvaged warehouse returns (used by conservation invariant tests!).
    pub fn all_accounted_ware_uids(&self) -> Vec<u64> {
        let mut uids = Vec::new();
        for f in self.flags.values() {
            for w in &f.slots {
                uids.push(w.uid);
            }
            uids.extend_from_slice(&f.delivered_uids);
        }
        for r in self.roads.values() {
            if let RoadAgentTask::Carrying { ware, .. } = &r.primary_agent.task {
                uids.push(ware.uid);
            }
            if let Some(d) = &r.donkey_agent
                && let RoadAgentTask::Carrying { ware, .. } = &d.task
            {
                uids.push(ware.uid);
            }
        }
        uids.extend_from_slice(&self.warehouse_salvaged_uids);
        uids.sort_unstable();
        uids
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u32(self.next_flag_id);
        h.write_u32(self.next_road_id);
        h.write_u32(self.next_agent_id);
        h.write_u64(self.next_ware_uid);
        h.write_u32(self.flags.len() as u32);
        for f in self.flags.values() {
            f.hash_into(h);
        }
        h.write_u32(self.roads.len() as u32);
        for r in self.roads.values() {
            r.hash_into(h);
        }
        h.write_u32(self.priorities.len() as u32);
        for (&pid, cfg) in &self.priorities {
            h.write_u8(pid);
            cfg.hash_into(h);
        }
        h.write_u32(self.donkey_pool.len() as u32);
        for (&pid, &cnt) in &self.donkey_pool {
            h.write_u8(pid);
            h.write_u32(cnt);
        }
        h.write_u32(self.rowboat_pool.len() as u32);
        for (&pid, &cnt) in &self.rowboat_pool {
            h.write_u8(pid);
            h.write_u32(cnt);
        }
        h.write_u32(self.warehouse_salvaged_uids.len() as u32);
    }
}

/// Evaluate slope indicator for each step of a candidate road path.
pub fn road_edge_slopes(world: &SimWorld, nodes: &[HexNode]) -> Vec<RoadSlope> {
    let w = world.width;
    let mut out = Vec::with_capacity(nodes.len().saturating_sub(1));
    for pair in nodes.windows(2) {
        let h0 = world.heights[pair[0].index(w)];
        let h1 = world.heights[pair[1].index(w)];
        out.push(RoadSlope::from_dh(h0.abs_diff(h1)));
    }
    out
}

/// Place a Flag entity (or split an existing road at an interior vertex!) and sync `world.flags`.
pub fn place_flag_entity(
    world: &mut SimWorld,
    owner: u8,
    node: HexNode,
    is_warehouse_entrance: bool,
) -> Option<u32> {
    if let Some(existing) = world.logistics.flag_id_at_node(node) {
        return Some(existing);
    }

    // Check if `node` sits on an interior vertex of an existing road (Road Splitting!)
    let split_candidate = world.logistics.roads.values().find_map(|r| {
        if r.owner != owner || r.kind == RoadKind::Waterway {
            return None;
        }
        let idx = r.nodes.iter().position(|&n| n == node)?;
        if idx >= 2 && idx + 2 < r.nodes.len() {
            Some((r.id, idx))
        } else {
            None
        }
    });

    if !is_warehouse_entrance
        && split_candidate.is_none()
        && !crate::sites::can_host_flag(world, node, None, false)
    {
        return None;
    }

    // Even when splitting a road, ensure no adjacent flag violates distance-2 spacing
    if split_candidate.is_some() {
        for dir in HexDir::ALL {
            let nb = step_toroidal(node, dir, world.width, world.height);
            if world.flags[nb.index(world.width)] {
                return None;
            }
        }
    }

    let fid = world.logistics.next_flag_id;
    world.logistics.next_flag_id += 1;
    world
        .logistics
        .flags
        .insert(fid, FlagNode::new(fid, owner, node, is_warehouse_entrance));
    let idx = node.index(world.width);
    world.flags[idx] = true;
    world.tree_age[idx] = 0;

    if let Some((old_road_id, split_idx)) = split_candidate
        && let Some(old_road) = world.logistics.roads.remove(&old_road_id)
    {
        // Salvage any ware currently carried on the split road onto the newly inserted midpoint flag!
        salvage_agent_to_flag(world, &old_road.primary_agent, fid);
        if let Some(d) = &old_road.donkey_agent {
            salvage_agent_to_flag(world, d, fid);
            // Refund donkey to pool so one of the new segments can re-request if upgraded
            *world.logistics.donkey_pool.entry(owner).or_insert(0) += 1;
        }
        let dirs_a = old_road.dirs[..split_idx].to_vec();
        let dirs_b = old_road.dirs[split_idx..].to_vec();
        let _ = build_road_steps(world, owner, old_road.flag_a, &dirs_a);
        let _ = build_road_steps(world, owner, fid, &dirs_b);
    }

    world.logistics.routing_dirty = true;
    recompute_all_sites(world, None);
    Some(fid)
}

/// Build a road or waterway step-by-step along the 6 hex edge directions from `start_flag_id`.
/// If the final vertex does not yet have a flag (and can host one), a flag is automatically placed!
pub fn build_road_steps(
    world: &mut SimWorld,
    owner: u8,
    start_flag_id: u32,
    dirs: &[HexDir],
) -> Result<u32, &'static str> {
    if dirs.len() < 2 {
        return Err("road must span at least 2 hex edges");
    }
    let Some(start_flag) = world.logistics.flags.get(&start_flag_id) else {
        return Err("start flag does not exist");
    };
    let start_node = start_flag.node;
    let w = world.width;
    let h = world.height;

    let mut nodes = Vec::with_capacity(dirs.len() + 1);
    nodes.push(start_node);
    let mut cur = start_node;
    let mut crosses_water = false;
    let mut crosses_land = false;

    for (step_i, &dir) in dirs.iter().enumerate() {
        let next = step_toroidal(cur, dir, w, h);
        if nodes.contains(&next) {
            return Err("road path cannot self-intersect");
        }
        let is_last = step_i + 1 == dirs.len();
        let next_idx = next.index(w);

        // No steep cliff > 5 along any road edge
        if world.heights[cur.index(w)].abs_diff(world.heights[next_idx]) > 5 {
            return Err("road slope too steep");
        }

        let tris = incident_triangles(world, next);
        if tris
            .iter()
            .any(|t| matches!(t.site_class(), TerrainSiteClass::Impassable))
        {
            return Err("road cannot cross impassable lava/snow/swamp");
        }
        let water_count = tris
            .iter()
            .filter(|t| t.site_class() == TerrainSiteClass::Water)
            .count();
        let water_vertex = water_count == 6 || (world.heights[next_idx] == 0 && water_count >= 3);

        if !is_last {
            // Interior vertices cannot contain flags, buildings, granite, or other road interior vertices
            if world.flags[next_idx]
                || world.granite[next_idx] > 0
                || world.hq_nodes.iter().any(|&(_, _, hq)| hq == next)
            {
                return Err("road interior blocked by existing structure or granite");
            }
            if is_interior_road_vertex(world, next) {
                return Err("roads cannot cross without a junction flag");
            }
            if water_vertex {
                crosses_water = true;
            } else {
                crosses_land = true;
            }
        }
        nodes.push(next);
        cur = next;
    }

    // Check whether an edge between two coastal flags crosses water triangles directly
    if !crosses_water && !crosses_land {
        for pair in nodes.windows(2) {
            let t0 = incident_triangles(world, pair[0]);
            let t1 = incident_triangles(world, pair[1]);
            if t0.iter().filter(|t| t.is_water()).count() >= 3
                && t1.iter().filter(|t| t.is_water()).count() >= 3
            {
                crosses_water = true;
            }
        }
    }

    if crosses_water && crosses_land {
        return Err(
            "waterways cannot mix pure open-water and inland segments without coastal flag",
        );
    }

    let end_node = *nodes.last().unwrap();
    let end_flag_id = if let Some(fid) = world.logistics.flag_id_at_node(end_node) {
        fid
    } else {
        place_flag_entity(world, owner, end_node, false)
            .ok_or("end vertex cannot host a destination flag")?
    };

    if end_flag_id == start_flag_id {
        return Err("road cannot loop to same flag");
    }

    // Prevent duplicate identical road between same pair along same first edge
    let duplicate = world.logistics.roads.values().any(|r| {
        (r.flag_a == start_flag_id && r.flag_b == end_flag_id && r.dirs == dirs)
            || (r.flag_a == end_flag_id
                && r.flag_b == start_flag_id
                && r.nodes.len() == nodes.len())
    });
    if duplicate {
        return Err("duplicate road between flags");
    }

    let kind = if crosses_water {
        let pool = world.logistics.rowboat_pool.entry(owner).or_insert(0);
        if *pool == 0 {
            return Err("waterway requires an available rowboat (Ruderboot)");
        }
        *pool -= 1;
        RoadKind::Waterway
    } else {
        RoadKind::Normal
    };

    let road_id = world.logistics.next_road_id;
    world.logistics.next_road_id += 1;
    let agent_id = world.logistics.next_agent_id;
    world.logistics.next_agent_id += 1;

    let midpoint = ((nodes.len() - 1) as u32 * 1000) / 2;
    let agent_kind = if kind == RoadKind::Waterway {
        RoadAgentKind::Rowboat
    } else {
        RoadAgentKind::Carrier
    };

    world.logistics.roads.insert(
        road_id,
        RoadSegment {
            id: road_id,
            owner,
            flag_a: start_flag_id,
            flag_b: end_flag_id,
            nodes,
            dirs: dirs.to_vec(),
            kind,
            traffic_deliveries: 0,
            primary_agent: RoadAgent::new(agent_id, agent_kind, midpoint),
            donkey_agent: None,
        },
    );

    world.logistics.routing_dirty = true;
    recompute_all_sites(world, None);
    Ok(road_id)
}

/// Automatically pathfind and build a valid Settlers II road between `from_flag_id` and `to_node`!
pub fn build_road_auto(
    world: &mut SimWorld,
    owner: u8,
    from_flag_id: u32,
    to_node: HexNode,
    allow_waterway: bool,
) -> Result<u32, &'static str> {
    let Some(start_flag) = world.logistics.flags.get(&from_flag_id) else {
        return Err("start flag missing");
    };
    let start = start_flag.node;
    if start == to_node {
        return Err("start equals target");
    }

    let dirs = find_road_hex_path(world, start, to_node, allow_waterway)
        .ok_or("no valid road path found")?;
    build_road_steps(world, owner, from_flag_id, &dirs)
}

/// Demolish a road safely without losing or duplicating any ware in transit!
pub fn demolish_road(world: &mut SimWorld, road_id: u32) -> bool {
    let Some(road) = world.logistics.roads.remove(&road_id) else {
        return false;
    };

    // Release any reservations on endpoint flags pointing to this road's agents
    let primary_id = road.primary_agent.id;
    let donkey_id = road.donkey_agent.as_ref().map(|d| d.id);
    for f in world.logistics.flags.values_mut() {
        for w in &mut f.slots {
            if w.claimed_by_agent == Some(primary_id)
                || (donkey_id.is_some() && w.claimed_by_agent == donkey_id)
            {
                w.claimed_by_agent = None;
            }
            if w.next_hop_road == Some(road_id) {
                w.next_hop_road = None;
            }
        }
    }

    // Salvage carried wares onto endpoint flags (or warehouse salvage ledger if both flags full!)
    let fallback_flag = road.flag_a;
    salvage_agent_with_fallback(world, &road.primary_agent, road.flag_b, fallback_flag);
    if let Some(donkey) = &road.donkey_agent {
        salvage_agent_with_fallback(world, donkey, road.flag_b, fallback_flag);
        *world.logistics.donkey_pool.entry(road.owner).or_insert(0) += 1;
    }
    if road.kind == RoadKind::Waterway {
        *world.logistics.rowboat_pool.entry(road.owner).or_insert(0) += 1;
    }

    world.logistics.routing_dirty = true;
    recompute_all_sites(world, None);
    true
}

/// Demolish a non-warehouse flag and all incident roads safely without losing any wares!
pub fn demolish_flag(world: &mut SimWorld, flag_id: u32) -> bool {
    let Some(flag_peek) = world.logistics.flags.get(&flag_id) else {
        return false;
    };
    if flag_peek.is_warehouse_entrance {
        return false;
    }
    let node = flag_peek.node;

    // First demolish all incident roads (salvaging carried wares onto surviving neighbor flags)
    let incident_roads: Vec<(u32, u32)> = world
        .logistics
        .roads
        .values()
        .filter_map(|r| {
            if r.flag_a == flag_id {
                Some((r.id, r.flag_b))
            } else if r.flag_b == flag_id {
                Some((r.id, r.flag_a))
            } else {
                None
            }
        })
        .collect();

    let surviving_neighbor = incident_roads.first().map(|&(_, nb)| nb);
    for &(rid, _) in &incident_roads {
        demolish_road(world, rid);
    }

    if let Some(removed_flag) = world.logistics.flags.remove(&flag_id) {
        world.flags[node.index(world.width)] = false;
        for mut w in removed_flag.slots {
            w.claimed_by_agent = None;
            w.next_hop_road = None;
            place_salvaged_ware(world, w, surviving_neighbor);
        }
        // Preserve historical delivered UIDs for conservation accounting
        world
            .logistics
            .warehouse_salvaged_uids
            .extend(removed_flag.delivered_uids);
    }

    world.logistics.routing_dirty = true;
    recompute_all_sites(world, None);
    true
}

/// Spawn a new physical ware onto `flag_id` if one of the 8 slots is free.
pub fn spawn_ware_at_flag(
    world: &mut SimWorld,
    flag_id: u32,
    ware: WareType,
    dest: WareDestination,
) -> Option<u64> {
    let uid = world.logistics.next_ware_uid;
    let flag = world.logistics.flags.get_mut(&flag_id)?;
    if !flag.has_free_slot() {
        return None;
    }
    world.logistics.next_ware_uid += 1;

    // Immediate arrival check
    let arrived = match dest {
        WareDestination::Flag(df) => df == flag_id,
        WareDestination::NearestWarehouse(pid) => flag.owner == pid && flag.is_warehouse_entrance,
    };
    if arrived {
        flag.delivered_count += 1;
        flag.delivered_uids.push(uid);
        return Some(uid);
    }

    flag.slots.push(InTransitWare {
        uid,
        ware,
        owner: flag.owner,
        dest,
        wait_ticks: 0,
        next_hop_road: None,
        claimed_by_agent: None,
    });
    world.logistics.routing_dirty = true;
    Some(uid)
}

/// Advance all Flag routing, Carrier/Donkey/Rowboat sub-tile movement, handoffs, and Donkey-Road upgrades by 1 tick.
pub fn step_logistics_tick(world: &mut SimWorld) {
    // Increment wait ticks on waiting wares & refresh routes periodically or when dirty
    for f in world.logistics.flags.values_mut() {
        for w in &mut f.slots {
            w.wait_ticks = w.wait_ticks.saturating_add(1);
        }
    }

    if world.logistics.routing_dirty || world.tick.is_multiple_of(10) {
        refresh_all_ware_routes(world);
        world.logistics.routing_dirty = false;
    }

    let road_ids: Vec<u32> = world.logistics.roads.keys().copied().collect();
    for rid in road_ids {
        step_single_road(world, rid);
    }
}

fn step_single_road(world: &mut SimWorld, road_id: u32) {
    let Some(road_snapshot) = world.logistics.roads.get(&road_id).cloned() else {
        return;
    };
    let flag_a = road_snapshot.flag_a;
    let flag_b = road_snapshot.flag_b;
    let owner = road_snapshot.owner;
    let max_pos = road_snapshot.max_permille();
    let mid_pos = road_snapshot.midpoint_permille();

    let mut primary = road_snapshot.primary_agent;
    let mut donkey = road_snapshot.donkey_agent;
    let mut deliveries_delta = 0u32;

    deliveries_delta += step_road_agent(
        world,
        road_id,
        owner,
        flag_a,
        flag_b,
        max_pos,
        mid_pos,
        &road_snapshot.nodes,
        &road_snapshot.dirs,
        &mut primary,
    );

    if let Some(ref mut d_agent) = donkey {
        deliveries_delta += step_road_agent(
            world,
            road_id,
            owner,
            flag_a,
            flag_b,
            max_pos,
            mid_pos,
            &road_snapshot.nodes,
            &road_snapshot.dirs,
            d_agent,
        );
    }

    if let Some(road_mut) = world.logistics.roads.get_mut(&road_id) {
        road_mut.traffic_deliveries = road_mut.traffic_deliveries.saturating_add(deliveries_delta);
        road_mut.primary_agent = primary;
        road_mut.donkey_agent = donkey;

        // Automatic upgrade to Donkey Road (Eselstraße) under high throughput!
        if road_mut.kind == RoadKind::Normal
            && road_mut.traffic_deliveries >= DONKEY_UPGRADE_DELIVERIES
            && road_mut.donkey_agent.is_none()
        {
            let pool = world.logistics.donkey_pool.entry(owner).or_insert(0);
            if *pool > 0 {
                *pool -= 1;
                let d_id = world.logistics.next_agent_id;
                world.logistics.next_agent_id += 1;
                road_mut.kind = RoadKind::DonkeyRoad;
                road_mut.donkey_agent =
                    Some(RoadAgent::new(d_id, RoadAgentKind::PackDonkey, mid_pos));
                world.logistics.routing_dirty = true;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_road_agent(
    world: &mut SimWorld,
    road_id: u32,
    owner: u8,
    flag_a: u32,
    flag_b: u32,
    max_pos: u32,
    mid_pos: u32,
    nodes: &[HexNode],
    dirs: &[HexDir],
    agent: &mut RoadAgent,
) -> u32 {
    agent.prev_pos_permille = agent.pos_permille;
    let speed = agent_step_speed(world, nodes, agent.pos_permille, agent.kind);
    let mut delivered_on_road = 0u32;

    // 1. If Idle, check if either endpoint flag has an unclaimed ware routed onto `road_id`
    //    AND the opposite endpoint has capacity (`effective_slots < MAX_FLAG_SLOTS`)!
    if matches!(agent.task, RoadAgentTask::Idle)
        && let Some((at_end_b, ware_uid)) = try_claim_endpoint_ware(
            world,
            road_id,
            owner,
            flag_a,
            flag_b,
            agent.id,
            agent.pos_permille,
            max_pos,
        )
    {
        agent.task = RoadAgentTask::WalkingToPickup { at_end_b, ware_uid };
    }

    match agent.task.clone() {
        RoadAgentTask::Idle => {
            // Walk back toward exact road midpoint!
            move_permille_toward(agent, mid_pos, speed, dirs);
        }
        RoadAgentTask::WalkingToPickup { at_end_b, ware_uid } => {
            let pickup_pos = if at_end_b { max_pos } else { 0 };
            let pickup_fid = if at_end_b { flag_b } else { flag_a };
            let drop_fid = if at_end_b { flag_a } else { flag_b };

            // Verify claimed ware is still waiting at pickup_fid
            let still_there = world
                .logistics
                .flags
                .get(&pickup_fid)
                .is_some_and(|f| f.slots.iter().any(|w| w.uid == ware_uid));
            if !still_there {
                agent.task = RoadAgentTask::Idle;
                return 0;
            }

            move_permille_toward(agent, pickup_pos, speed, dirs);
            if agent.pos_permille == pickup_pos {
                // Only pick up if target flag can accept (or is final sink!)
                let can_accept =
                    flag_can_accept_from_road(world, drop_fid, road_id, ware_uid, pickup_fid);
                if can_accept
                    && let Some(flag_mut) = world.logistics.flags.get_mut(&pickup_fid)
                    && let Some(idx) = flag_mut.slots.iter().position(|w| w.uid == ware_uid)
                {
                    let mut ware = flag_mut.slots.remove(idx);
                    ware.claimed_by_agent = Some(agent.id);
                    agent.task = RoadAgentTask::Carrying {
                        to_end_b: !at_end_b,
                        ware,
                    };
                }
            }
        }
        RoadAgentTask::Carrying { to_end_b, mut ware } => {
            let drop_pos = if to_end_b { max_pos } else { 0 };
            let drop_fid = if to_end_b { flag_b } else { flag_a };
            move_permille_toward(agent, drop_pos, speed, dirs);

            if agent.pos_permille == drop_pos {
                // Check if `drop_fid` IS the ware's final destination!
                let arrived =
                    world
                        .logistics
                        .flags
                        .get(&drop_fid)
                        .is_some_and(|f| match ware.dest {
                            WareDestination::Flag(df) => df == drop_fid,
                            WareDestination::NearestWarehouse(pid) => {
                                f.owner == pid && f.is_warehouse_entrance
                            }
                        });

                if arrived {
                    if let Some(f) = world.logistics.flags.get_mut(&drop_fid) {
                        f.delivered_count += 1;
                        f.delivered_uids.push(ware.uid);
                    }
                    delivered_on_road += 1;
                    agent.task = RoadAgentTask::Idle;
                } else if world
                    .logistics
                    .flags
                    .get(&drop_fid)
                    .is_some_and(|f| f.has_free_slot())
                {
                    ware.claimed_by_agent = None;
                    ware.next_hop_road = None;
                    if let Some(f) = world.logistics.flags.get_mut(&drop_fid) {
                        f.slots.push(ware);
                    }
                    delivered_on_road += 1;
                    world.logistics.routing_dirty = true;
                    agent.task = RoadAgentTask::Idle;
                }
                // Otherwise: carrier waits patiently right at `drop_pos` holding the ware until a slot frees!
            }
        }
    }

    delivered_on_road
}

fn agent_step_speed(
    world: &SimWorld,
    nodes: &[HexNode],
    pos_permille: u32,
    kind: RoadAgentKind,
) -> u32 {
    let base: u32 = match kind {
        RoadAgentKind::Carrier => 145,
        RoadAgentKind::PackDonkey => 135,
        RoadAgentKind::Rowboat => 120,
    };
    if nodes.len() < 2 {
        return base;
    }
    let edge_idx = ((pos_permille / 1000) as usize).min(nodes.len() - 2);
    let h0 = world.heights[nodes[edge_idx].index(world.width)];
    let h1 = world.heights[nodes[edge_idx + 1].index(world.width)];
    let dh = h0.abs_diff(h1) as u32;
    base.saturating_sub(dh * 12).max(55)
}

fn move_permille_toward(agent: &mut RoadAgent, target: u32, speed: u32, dirs: &[HexDir]) {
    if agent.pos_permille < target {
        let edge_idx = ((agent.pos_permille / 1000) as usize).min(dirs.len().saturating_sub(1));
        if let Some(&d) = dirs.get(edge_idx) {
            agent.facing = d;
        }
        agent.pos_permille = (agent.pos_permille + speed).min(target);
    } else if agent.pos_permille > target {
        let edge_idx = (((agent.pos_permille.saturating_sub(1)) / 1000) as usize)
            .min(dirs.len().saturating_sub(1));
        if let Some(&d) = dirs.get(edge_idx) {
            agent.facing = d.opposite();
        }
        agent.pos_permille = agent.pos_permille.saturating_sub(speed).max(target);
    }
}

#[allow(clippy::too_many_arguments)]
fn try_claim_endpoint_ware(
    world: &mut SimWorld,
    road_id: u32,
    owner: u8,
    flag_a: u32,
    flag_b: u32,
    agent_id: u32,
    agent_pos: u32,
    max_pos: u32,
) -> Option<(bool, u64)> {
    let prio_cfg = world
        .logistics
        .priorities
        .get(&owner)
        .cloned()
        .unwrap_or_default();

    let best_a = best_claimable_at_flag(world, flag_a, flag_b, road_id, &prio_cfg);
    let best_b = best_claimable_at_flag(world, flag_b, flag_a, road_id, &prio_cfg);

    let chosen = match (best_a, best_b) {
        (Some((rank_a, wait_a, uid_a)), Some((rank_b, wait_b, uid_b))) => {
            // Compare priority rank (lower is higher priority), then wait ticks, then closer endpoint
            let dist_a = agent_pos;
            let dist_b = max_pos.saturating_sub(agent_pos);
            if (rank_a, std::cmp::Reverse(wait_a), dist_a)
                <= (rank_b, std::cmp::Reverse(wait_b), dist_b)
            {
                Some((false, uid_a))
            } else {
                Some((true, uid_b))
            }
        }
        (Some((_, _, uid_a)), None) => Some((false, uid_a)),
        (None, Some((_, _, uid_b))) => Some((true, uid_b)),
        (None, None) => None,
    }?;

    let pickup_fid = if chosen.0 { flag_b } else { flag_a };
    if let Some(f) = world.logistics.flags.get_mut(&pickup_fid)
        && let Some(w) = f.slots.iter_mut().find(|w| w.uid == chosen.1)
    {
        w.claimed_by_agent = Some(agent_id);
        return Some(chosen);
    }
    None
}

fn best_claimable_at_flag(
    world: &SimWorld,
    src_fid: u32,
    dst_fid: u32,
    road_id: u32,
    prio_cfg: &TransportPriorityConfig,
) -> Option<(u8, u32, u64)> {
    let src_flag = world.logistics.flags.get(&src_fid)?;
    let mut best: Option<(u8, u32, u64)> = None;
    for w in &src_flag.slots {
        if w.claimed_by_agent.is_some() || w.next_hop_road != Some(road_id) {
            continue;
        }
        if !flag_can_accept_from_road(world, dst_fid, road_id, w.uid, src_fid) {
            continue;
        }
        let rank = prio_cfg.rank(w.ware);
        let cand = (rank, w.wait_ticks, w.uid);
        if best.is_none_or(|b| {
            (cand.0, std::cmp::Reverse(cand.1), cand.2) < (b.0, std::cmp::Reverse(b.1), b.2)
        }) {
            best = Some(cand);
        }
    }
    best
}

fn flag_can_accept_from_road(
    world: &SimWorld,
    dst_fid: u32,
    _via_road_id: u32,
    ware_uid: u64,
    src_fid: u32,
) -> bool {
    let Some(dst_flag) = world.logistics.flags.get(&dst_fid) else {
        return false;
    };
    // Final destination consumes ware immediately without occupying a flag storage slot!
    if let Some(src_flag) = world.logistics.flags.get(&src_fid)
        && let Some(w) = src_flag.slots.iter().find(|w| w.uid == ware_uid)
    {
        let final_here = match w.dest {
            WareDestination::Flag(df) => df == dst_fid,
            WareDestination::NearestWarehouse(pid) => {
                dst_flag.owner == pid && dst_flag.is_warehouse_entrance
            }
        };
        if final_here {
            return true;
        }
    }

    // Count incoming carriers already carrying or walking to pick up a ware destined for `dst_fid`
    let mut incoming = 0usize;
    for r in world.logistics.roads.values() {
        for agent in [Some(&r.primary_agent), r.donkey_agent.as_ref()]
            .into_iter()
            .flatten()
        {
            match &agent.task {
                RoadAgentTask::Carrying { to_end_b, .. } => {
                    let target = if *to_end_b { r.flag_b } else { r.flag_a };
                    if target == dst_fid {
                        incoming += 1;
                    }
                }
                RoadAgentTask::WalkingToPickup {
                    at_end_b,
                    ware_uid: u,
                } => {
                    if *u != ware_uid {
                        let target = if *at_end_b { r.flag_a } else { r.flag_b };
                        if target == dst_fid {
                            incoming += 1;
                        }
                    }
                }
                RoadAgentTask::Idle => {}
            }
        }
    }

    let outgoing_claimed = dst_flag
        .slots
        .iter()
        .filter(|w| w.claimed_by_agent.is_some())
        .count();

    (dst_flag.slots.len() + incoming).saturating_sub(outgoing_claimed) < MAX_FLAG_SLOTS
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct RouteState {
    cost: u32,
    flag_id: u32,
    first_road: u32,
}

impl Ord for RouteState {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .cmp(&self.cost)
            .then_with(|| other.flag_id.cmp(&self.flag_id))
            .then_with(|| other.first_road.cmp(&self.first_road))
    }
}

impl PartialOrd for RouteState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Congestion-weighted Dijkstra over the flag network to find the optimal `next_hop_road` from `start_fid`.
pub fn compute_next_hop_road(
    world: &SimWorld,
    owner: u8,
    start_fid: u32,
    dest: WareDestination,
) -> Option<u32> {
    // Build adjacency list per flag
    let mut adj: BTreeMap<u32, Vec<(u32, u32, u32)>> = BTreeMap::new();
    for r in world.logistics.roads.values() {
        if r.owner != owner {
            continue;
        }
        let slope_cost: u32 = r
            .nodes
            .windows(2)
            .map(|p| {
                world.heights[p[0].index(world.width)]
                    .abs_diff(world.heights[p[1].index(world.width)]) as u32
                    * 22
            })
            .sum();
        let mode_bonus = if r.kind == RoadKind::DonkeyRoad {
            0
        } else {
            30
        };
        let base_cost = r.edge_count() * 100 + slope_cost + mode_bonus;

        let load_b = world
            .logistics
            .flags
            .get(&r.flag_b)
            .map_or(0, |f| f.slots.len() as u32 * 135);
        let load_a = world
            .logistics
            .flags
            .get(&r.flag_a)
            .map_or(0, |f| f.slots.len() as u32 * 135);

        adj.entry(r.flag_a)
            .or_default()
            .push((r.flag_b, r.id, base_cost + load_b));
        adj.entry(r.flag_b)
            .or_default()
            .push((r.flag_a, r.id, base_cost + load_a));
    }

    let mut best_cost: BTreeMap<u32, u32> = BTreeMap::new();
    let mut heap = BinaryHeap::new();
    best_cost.insert(start_fid, 0);

    if let Some(neighbors) = adj.get(&start_fid) {
        for &(nb_fid, rid, step_cost) in neighbors {
            best_cost.insert(nb_fid, step_cost);
            heap.push(RouteState {
                cost: step_cost,
                flag_id: nb_fid,
                first_road: rid,
            });
        }
    }

    while let Some(state) = heap.pop() {
        if state.cost > *best_cost.get(&state.flag_id).unwrap_or(&u32::MAX) {
            continue;
        }
        let matches_goal = match dest {
            WareDestination::Flag(df) => state.flag_id == df,
            WareDestination::NearestWarehouse(pid) => world
                .logistics
                .flags
                .get(&state.flag_id)
                .is_some_and(|f| f.owner == pid && f.is_warehouse_entrance),
        };
        if matches_goal {
            return Some(state.first_road);
        }

        if let Some(neighbors) = adj.get(&state.flag_id) {
            for &(nb_fid, _rid, step_cost) in neighbors {
                let next_cost = state.cost.saturating_add(step_cost);
                if next_cost < *best_cost.get(&nb_fid).unwrap_or(&u32::MAX) {
                    best_cost.insert(nb_fid, next_cost);
                    heap.push(RouteState {
                        cost: next_cost,
                        flag_id: nb_fid,
                        first_road: state.first_road,
                    });
                }
            }
        }
    }

    None
}

fn refresh_all_ware_routes(world: &mut SimWorld) {
    let flag_ids: Vec<u32> = world.logistics.flags.keys().copied().collect();
    for fid in flag_ids {
        let Some(flag_clone) = world.logistics.flags.get(&fid).cloned() else {
            continue;
        };
        let mut updated_slots = flag_clone.slots;
        for w in &mut updated_slots {
            if w.claimed_by_agent.is_none() {
                w.next_hop_road = compute_next_hop_road(world, w.owner, fid, w.dest);
            }
        }
        if let Some(flag_mut) = world.logistics.flags.get_mut(&fid) {
            flag_mut.slots = updated_slots;
        }
    }
}

fn is_interior_road_vertex(world: &SimWorld, node: HexNode) -> bool {
    world
        .logistics
        .roads
        .values()
        .any(|r| r.nodes.len() > 2 && r.nodes[1..r.nodes.len() - 1].contains(&node))
}

fn salvage_agent_to_flag(world: &mut SimWorld, agent: &RoadAgent, target_fid: u32) {
    if let RoadAgentTask::Carrying { mut ware, .. } = agent.task.clone() {
        ware.claimed_by_agent = None;
        ware.next_hop_road = None;
        place_salvaged_ware(world, ware, Some(target_fid));
    }
}

fn salvage_agent_with_fallback(
    world: &mut SimWorld,
    agent: &RoadAgent,
    primary_fid: u32,
    secondary_fid: u32,
) {
    if let RoadAgentTask::Carrying { mut ware, .. } = agent.task.clone() {
        ware.claimed_by_agent = None;
        ware.next_hop_road = None;
        if let Some(f1) = world.logistics.flags.get_mut(&primary_fid)
            && f1.has_free_slot()
        {
            f1.slots.push(ware);
            return;
        }
        place_salvaged_ware(world, ware, Some(secondary_fid));
    }
}

fn place_salvaged_ware(world: &mut SimWorld, ware: InTransitWare, preferred_fid: Option<u32>) {
    if let Some(fid) = preferred_fid
        && let Some(f) = world.logistics.flags.get_mut(&fid)
        && f.has_free_slot()
    {
        f.slots.push(ware);
        return;
    }
    // Try any warehouse flag owned by `ware.owner`
    for f in world.logistics.flags.values_mut() {
        if f.owner == ware.owner && f.is_warehouse_entrance && f.has_free_slot() {
            f.slots.push(ware);
            return;
        }
    }
    // Final guaranteed conservation sink: return directly to HQ warehouse salvage ledger!
    world.logistics.warehouse_salvaged_uids.push(ware.uid);
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct AStarHex {
    f_cost: u32,
    g_cost: u32,
    node: HexNode,
}

impl Ord for AStarHex {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_cost
            .cmp(&self.f_cost)
            .then_with(|| other.g_cost.cmp(&self.g_cost))
            .then_with(|| other.node.cmp(&self.node))
    }
}

impl PartialOrd for AStarHex {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn find_road_hex_path(
    world: &SimWorld,
    start: HexNode,
    goal: HexNode,
    waterway_mode: bool,
) -> Option<Vec<HexDir>> {
    let w = world.width;
    let h = world.height;
    let mut g_best: BTreeMap<HexNode, u32> = BTreeMap::new();
    let mut came_from: BTreeMap<HexNode, (HexNode, HexDir)> = BTreeMap::new();
    let mut open = BinaryHeap::new();

    g_best.insert(start, 0);
    open.push(AStarHex {
        f_cost: hex_heuristic(start, goal),
        g_cost: 0,
        node: start,
    });

    let mut expansions = 0usize;
    while let Some(cur) = open.pop() {
        if cur.node == goal {
            let mut dirs = Vec::new();
            let mut n = goal;
            while let Some(&(prev, d)) = came_from.get(&n) {
                dirs.push(d);
                n = prev;
            }
            dirs.reverse();
            if dirs.len() >= 2 {
                return Some(dirs);
            }
            return None;
        }
        expansions += 1;
        if expansions > 2048 {
            break;
        }

        for dir in HexDir::ALL {
            let next = step_toroidal(cur.node, dir, w, h);
            if next.x == 0 || next.y == 0 || next.x + 1 >= w || next.y + 1 >= h {
                continue;
            }
            // If direct 1-edge neighbor is `goal`, disallow length-1 road
            if cur.node == start && next == goal {
                continue;
            }
            let dh = world.heights[cur.node.index(w)].abs_diff(world.heights[next.index(w)]);
            if dh > 5 {
                continue;
            }
            let tris = incident_triangles(world, next);
            if tris
                .iter()
                .any(|t| matches!(t.site_class(), TerrainSiteClass::Impassable))
            {
                continue;
            }
            let next_idx = next.index(w);
            let water_count = tris
                .iter()
                .filter(|t| t.site_class() == TerrainSiteClass::Water)
                .count();
            let water_vertex =
                water_count == 6 || (world.heights[next_idx] == 0 && water_count >= 3);

            if next != goal {
                if world.flags[next_idx]
                    || world.granite[next_idx] > 0
                    || world.hq_nodes.iter().any(|&(_, _, hq)| hq == next)
                    || is_interior_road_vertex(world, next)
                {
                    continue;
                }
                if waterway_mode != water_vertex {
                    continue;
                }
            }

            let step_cost = 10 + (dh as u32) * 8;
            let ng = cur.g_cost + step_cost;
            if ng < *g_best.get(&next).unwrap_or(&u32::MAX) {
                g_best.insert(next, ng);
                came_from.insert(next, (cur.node, dir));
                open.push(AStarHex {
                    f_cost: ng + hex_heuristic(next, goal),
                    g_cost: ng,
                    node: next,
                });
            }
        }
    }

    None
}

#[inline]
fn hex_heuristic(a: HexNode, b: HexNode) -> u32 {
    (a.x.abs_diff(b.x) as u32 + a.y.abs_diff(b.y) as u32) * 8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_test_world() -> SimWorld {
        let mut world = SimWorld::generate_standalone_island(48, 48, 2026);
        for y in 10..38u16 {
            for x in 10..38u16 {
                let idx = HexNode::new(x, y).index(world.width);
                world.heights[idx] = 8;
                world.tri_up[idx] = crate::world::BiomeKind::Meadow;
                world.tri_down[idx] = crate::world::BiomeKind::Meadow;
                world.tree_age[idx] = 0;
                world.granite[idx] = 0;
            }
        }
        recompute_all_sites(&mut world, None);
        world
    }

    #[test]
    fn enforces_8_slot_flag_limit_and_carrier_returns_to_road_midpoint() {
        let mut world = flat_test_world();
        let f1 = place_flag_entity(&mut world, 0, HexNode::new(14, 20), false).unwrap();
        let r1 = build_road_steps(
            &mut world,
            0,
            f1,
            &[HexDir::East, HexDir::East, HexDir::East],
        )
        .unwrap();
        let f2 = world.logistics.roads[&r1].flag_b;

        // Spawn 8 wares on disconnected test flag f_isolated -> 9th must fail!
        let f_iso = place_flag_entity(&mut world, 0, HexNode::new(14, 26), false).unwrap();
        for _ in 0..8 {
            assert!(
                spawn_ware_at_flag(
                    &mut world,
                    f_iso,
                    WareType::Board,
                    WareDestination::Flag(f2)
                )
                .is_some()
            );
        }
        assert!(
            spawn_ware_at_flag(
                &mut world,
                f_iso,
                WareType::Board,
                WareDestination::Flag(f2)
            )
            .is_none(),
            "9th ware must be rejected when all 8 flag slots are occupied"
        );

        // Transport 1 board from f1 to f2, then verify carrier walks back to exact midpoint (1500)!
        spawn_ware_at_flag(&mut world, f1, WareType::Board, WareDestination::Flag(f2)).unwrap();
        world.step_ticks(120);

        assert_eq!(world.logistics.flags[&f2].delivered_count, 1);
        let carrier = &world.logistics.roads[&r1].primary_agent;
        assert_eq!(carrier.task, RoadAgentTask::Idle);
        assert_eq!(
            carrier.pos_permille,
            world.logistics.roads[&r1].midpoint_permille(),
            "idle carrier must return to exact road midpoint"
        );
    }

    #[test]
    fn upgrades_busy_road_to_donkey_road_with_dual_agents_and_supports_rowboat_waterways() {
        let mut world = flat_test_world();
        *world.logistics.donkey_pool.entry(0).or_insert(0) = 4;
        *world.logistics.rowboat_pool.entry(0).or_insert(0) = 2;

        let f1 = place_flag_entity(&mut world, 0, HexNode::new(14, 18), false).unwrap();
        let r_land = build_road_steps(&mut world, 0, f1, &[HexDir::East, HexDir::East]).unwrap();
        let f2 = world.logistics.roads[&r_land].flag_b;

        // Feed 20 wares across r_land so it crosses DONKEY_UPGRADE_DELIVERIES (16)
        let mut spawned = 0;
        for _ in 0..620 {
            if spawned < 20
                && world.logistics.flags[&f1].has_free_slot()
                && spawn_ware_at_flag(&mut world, f1, WareType::Stone, WareDestination::Flag(f2))
                    .is_some()
            {
                spawned += 1;
            }
            world.step_tick();
        }

        assert_eq!(world.logistics.flags[&f2].delivered_count, 20);
        let upgraded = &world.logistics.roads[&r_land];
        assert_eq!(upgraded.kind, RoadKind::DonkeyRoad);
        assert!(
            upgraded.donkey_agent.is_some(),
            "upgraded Eselstraße must be serviced simultaneously by carrier + pack donkey"
        );

        // Build a coastal waterway across 2 water vertices between two gentle shore flags
        for x in [20u16, 24u16] {
            for y in 17..=19u16 {
                world.heights[HexNode::new(x, y).index(world.width)] = 3;
            }
        }
        for x in 21..=23u16 {
            for y in 17..=19u16 {
                let idx = HexNode::new(x, y).index(world.width);
                world.heights[idx] = 0;
                world.tri_up[idx] = crate::world::BiomeKind::ShallowWater;
                world.tri_down[idx] = crate::world::BiomeKind::ShallowWater;
            }
        }
        let shore_a = place_flag_entity(&mut world, 0, HexNode::new(20, 18), false).unwrap();
        let _shore_b = place_flag_entity(&mut world, 0, HexNode::new(24, 18), false).unwrap();
        let r_water = build_road_steps(
            &mut world,
            0,
            shore_a,
            &[HexDir::East, HexDir::East, HexDir::East, HexDir::East],
        )
        .unwrap();
        assert_eq!(world.logistics.roads[&r_water].kind, RoadKind::Waterway);
        assert_eq!(
            world.logistics.roads[&r_water].primary_agent.kind,
            RoadAgentKind::Rowboat
        );
    }

    #[test]
    fn zero_lost_or_duplicated_wares_under_road_demolition_and_congestion_bypass() {
        let mut world = flat_test_world();
        // Diamond flag network: F_start -> F_top -> F_goal AND F_start -> F_bot -> F_goal
        let f_start = place_flag_entity(&mut world, 0, HexNode::new(14, 22), true).unwrap();
        let f_top = place_flag_entity(&mut world, 0, HexNode::new(18, 20), false).unwrap();
        let f_bot = place_flag_entity(&mut world, 0, HexNode::new(18, 24), false).unwrap();
        let f_goal = place_flag_entity(&mut world, 0, HexNode::new(22, 22), false).unwrap();

        let r_s_top = build_road_auto(&mut world, 0, f_start, HexNode::new(18, 20), false).unwrap();
        let r_top_g = build_road_auto(&mut world, 0, f_top, HexNode::new(22, 22), false).unwrap();
        let _r_s_bot =
            build_road_auto(&mut world, 0, f_start, HexNode::new(18, 24), false).unwrap();
        let _r_bot_g = build_road_auto(&mut world, 0, f_bot, HexNode::new(22, 22), false).unwrap();

        let mut expected_uids = Vec::new();
        // Congest f_top with 7 waiting items so router diverts new items via f_bot!
        for _ in 0..7 {
            let u = spawn_ware_at_flag(
                &mut world,
                f_top,
                WareType::Wood,
                WareDestination::Flag(f_goal),
            )
            .unwrap();
            expected_uids.push(u);
        }
        for _ in 0..6 {
            let u = spawn_ware_at_flag(
                &mut world,
                f_start,
                WareType::GoldCoin,
                WareDestination::Flag(f_goal),
            )
            .unwrap();
            expected_uids.push(u);
        }
        expected_uids.sort_unstable();

        // Step 25 ticks so carriers are mid-walk carrying wares, then demolish r_s_top & r_top_g!
        world.step_ticks(25);
        assert!(demolish_road(&mut world, r_s_top));
        assert!(demolish_road(&mut world, r_top_g));

        // Verify exact ware conservation immediately after demolition AND after 200 more ticks!
        assert_eq!(
            world.logistics.all_accounted_ware_uids(),
            expected_uids,
            "0 wares may be lost or duplicated right after road demolition"
        );
        world.step_ticks(480);
        assert_eq!(
            world.logistics.all_accounted_ware_uids(),
            expected_uids,
            "0 wares may be lost or duplicated after post-demolition rerouting"
        );
        assert!(
            world.logistics.flags[&f_goal].delivered_count >= 6,
            "wares from f_start must reroute cleanly over the surviving lower bypass road"
        );
    }
}
