//! Outdoor life and settler work simulation (#65):
//! sub-tile movement in 6 facing directions, planiers, builders, foresters,
//! lumberjacks with falling trees, grain fields, stonecutters, fishermen,
//! hunters, geologists with deposit signs and scouts revealing the fog of war.

use crate::building::BuildingKind;
use crate::hash::CanonicalHasher;
use crate::hex::{HexDir, HexNode, step_toroidal};
use crate::world::{Critter, SimWorld};
use s2_formats::UndergroundResource;
use serde::{Deserialize, Serialize};

pub const AGENT_SPEED_PERMILLE: u16 = 65;
pub const FIELD_STAGE_TICKS: u32 = 160;
pub const FALLING_TREE_TICKS: u8 = 30;
pub const SCOUT_REVEAL_RADIUS: i32 = 4;
pub const GEOLOGIST_WORK_TICKS: u32 = 80;
pub const PLANIERER_WORK_TICKS: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum OutdoorRole {
    Planierer = 0,
    Bauarbeiter = 1,
    Foerster = 2,
    Holzfeller = 3,
    Bauer = 4,
    Steinmetz = 5,
    Fischer = 6,
    Jaeger = 7,
    Geologe = 8,
    Kundschafter = 9,
}

pub const OUTDOOR_ROLE_COUNT: usize = 10;

impl OutdoorRole {
    pub const ALL: [OutdoorRole; OUTDOOR_ROLE_COUNT] = [
        OutdoorRole::Planierer,
        OutdoorRole::Bauarbeiter,
        OutdoorRole::Foerster,
        OutdoorRole::Holzfeller,
        OutdoorRole::Bauer,
        OutdoorRole::Steinmetz,
        OutdoorRole::Fischer,
        OutdoorRole::Jaeger,
        OutdoorRole::Geologe,
        OutdoorRole::Kundschafter,
    ];

    pub const fn name_de(self) -> &'static str {
        match self {
            OutdoorRole::Planierer => "Planierer",
            OutdoorRole::Bauarbeiter => "Bauarbeiter",
            OutdoorRole::Foerster => "Förster",
            OutdoorRole::Holzfeller => "Holzfäller",
            OutdoorRole::Bauer => "Bauer",
            OutdoorRole::Steinmetz => "Steinmetz",
            OutdoorRole::Fischer => "Fischer",
            OutdoorRole::Jaeger => "Jäger",
            OutdoorRole::Geologe => "Geologe",
            OutdoorRole::Kundschafter => "Kundschafter",
        }
    }

    pub const fn work_ticks_total(self) -> u32 {
        match self {
            OutdoorRole::Planierer => PLANIERER_WORK_TICKS,
            OutdoorRole::Geologe => GEOLOGIST_WORK_TICKS,
            OutdoorRole::Holzfeller => 45,
            OutdoorRole::Foerster => 40,
            OutdoorRole::Bauer => 40,
            OutdoorRole::Steinmetz => 35,
            OutdoorRole::Fischer => 55,
            OutdoorRole::Jaeger => 50,
            OutdoorRole::Bauarbeiter => 50,
            OutdoorRole::Kundschafter => 20,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum SignResource {
    Empty = 0,
    Coal = 1,
    Iron = 2,
    Gold = 3,
    Granite = 4,
    Water = 5,
}

impl SignResource {
    pub const fn name_de(self) -> &'static str {
        match self {
            SignResource::Empty => "Leerschild",
            SignResource::Coal => "Kohle",
            SignResource::Iron => "Eisen",
            SignResource::Gold => "Gold",
            SignResource::Granite => "Granit",
            SignResource::Water => "Wasser",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum DepositSize {
    Empty = 0,
    Small = 1,
    Medium = 2,
    Large = 3,
}

impl DepositSize {
    pub const fn name_de(self) -> &'static str {
        match self {
            DepositSize::Empty => "Leer",
            DepositSize::Small => "Klein",
            DepositSize::Medium => "Mittel",
            DepositSize::Large => "Groß",
        }
    }

    pub fn from_quantity(q: u8) -> Self {
        match q {
            0 => DepositSize::Empty,
            1..=2 => DepositSize::Small,
            3..=4 => DepositSize::Medium,
            _ => DepositSize::Large,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceSign {
    pub node: HexNode,
    pub resource: SignResource,
    pub size: DepositSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentState {
    Walking,
    Working,
    Idle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutdoorAgent {
    pub id: u32,
    pub player: u8,
    pub role: OutdoorRole,
    pub current: HexNode,
    pub next: HexNode,
    pub goal: HexNode,
    pub dir: HexDir,
    /// Fixed-point edge progress in `0..=1000`.
    pub progress_permille: u16,
    pub speed_permille: u16,
    pub state: AgentState,
    pub work_ticks: u32,
    pub work_ticks_total: u32,
    pub target_building: Option<u32>,
}

impl OutdoorAgent {
    /// Sub-tick interpolation factor along the `current -> next` edge (`alpha` in `0..=1`).
    #[inline]
    pub fn edge_progress(&self, alpha: f32) -> f32 {
        let a = alpha.clamp(0.0, 1.0);
        ((self.progress_permille as f32) + a * self.speed_permille as f32).clamp(0.0, 1000.0)
            / 1000.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FallingTree {
    pub node: HexNode,
    pub ticks_left: u8,
    pub total_ticks: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrainField {
    pub node: HexNode,
    pub player: u8,
    /// `0 = Gesät`, `1 = Wachsend`, `2 = Reif`, `3 = Abgeerntet` (cycles back to 0).
    pub stage: u8,
    pub ticks_in_stage: u32,
}

impl GrainField {
    pub const fn stage_name_de(&self) -> &'static str {
        match self.stage {
            0 => "Gesät",
            1 => "Wachsend",
            2 => "Reif",
            _ => "Abgeerntet",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct OutdoorStats {
    pub trees_planted: u32,
    pub trees_felled: u32,
    pub fields_harvested: u32,
    pub granite_mined: u32,
    pub fish_caught: u32,
    pub wildlife_hunted: u32,
    pub signs_placed: u32,
    pub tiles_revealed: u32,
    pub sites_leveled: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutdoorState {
    pub width: u16,
    pub height: u16,
    pub agents: Vec<OutdoorAgent>,
    pub fields: Vec<GrainField>,
    pub falling_trees: Vec<FallingTree>,
    pub signs: Vec<ResourceSign>,
    pub saplings: Vec<HexNode>,
    pub explored: Vec<bool>,
    pub next_agent_id: u32,
    pub counter: u64,
    pub stats: OutdoorStats,
}

impl Default for OutdoorState {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            agents: Vec::new(),
            fields: Vec::new(),
            falling_trees: Vec::new(),
            signs: Vec::new(),
            saplings: Vec::new(),
            explored: Vec::new(),
            next_agent_id: 1,
            counter: 0,
            stats: OutdoorStats::default(),
        }
    }
}

impl OutdoorState {
    pub fn new_for_world(width: u16, height: u16) -> Self {
        let count = (width as usize) * (height as usize);
        Self {
            width,
            height,
            agents: Vec::new(),
            fields: Vec::new(),
            falling_trees: Vec::new(),
            signs: Vec::new(),
            saplings: Vec::new(),
            explored: vec![false; count],
            next_agent_id: 1,
            counter: 0,
            stats: OutdoorStats::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.counter == 0
            && self.agents.is_empty()
            && self.fields.is_empty()
            && self.falling_trees.is_empty()
            && self.signs.is_empty()
            && self.saplings.is_empty()
            && !self.explored.iter().any(|&v| v)
    }

    pub fn spawn_agent(
        &mut self,
        player: u8,
        role: OutdoorRole,
        start: HexNode,
        goal: HexNode,
        width: u16,
        height: u16,
    ) -> u32 {
        let id = self.next_agent_id;
        self.next_agent_id += 1;
        let (next, dir, state) = if start == goal {
            (start, HexDir::East, AgentState::Working)
        } else {
            let (dir, n) = step_toward(start, goal, width, height);
            (n, dir, AgentState::Walking)
        };
        self.agents.push(OutdoorAgent {
            id,
            player,
            role,
            current: start,
            next,
            goal,
            dir,
            progress_permille: 0,
            speed_permille: AGENT_SPEED_PERMILLE,
            state,
            work_ticks: 0,
            work_ticks_total: role.work_ticks_total(),
            target_building: None,
        });
        id
    }

    /// Spawns an agent that explicitly walks across the edge in direction `dir`
    /// (used to exercise all 6 facing directions).
    pub fn spawn_agent_step(
        &mut self,
        player: u8,
        role: OutdoorRole,
        start: HexNode,
        dir: HexDir,
        width: u16,
        height: u16,
    ) -> u32 {
        let goal = step_toroidal(start, dir, width, height);
        let id = self.spawn_agent(player, role, start, goal, width, height);
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == id) {
            a.dir = dir;
            a.next = goal;
        }
        id
    }

    pub fn add_field(&mut self, player: u8, node: HexNode, stage: u8) -> usize {
        self.fields.push(GrainField {
            node,
            player,
            stage: stage % 4,
            ticks_in_stage: 0,
        });
        self.fields.len() - 1
    }

    pub fn is_explored(&self, node: HexNode) -> bool {
        if self.explored.is_empty() || node.x >= self.width || node.y >= self.height {
            return true;
        }
        self.explored[node.index(self.width)]
    }

    pub fn explored_count(&self) -> u32 {
        self.explored.iter().filter(|&&v| v).count() as u32
    }

    pub fn reveal_around(&mut self, center: HexNode, radius: i32) -> u32 {
        if self.explored.is_empty() {
            return 0;
        }
        let mut newly = 0u32;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy > radius * radius {
                    continue;
                }
                let x = center.x as i32 + dx;
                let y = center.y as i32 + dy;
                if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
                    continue;
                }
                let idx = (y as usize) * (self.width as usize) + (x as usize);
                if !self.explored[idx] {
                    self.explored[idx] = true;
                    newly += 1;
                }
            }
        }
        self.stats.tiles_revealed += newly;
        newly
    }

    pub fn survey_node(world: &SimWorld, node: HexNode) -> ResourceSign {
        let idx = node.index(world.width);
        let granite = world.granite[idx];
        if granite > 0 {
            let size = match granite {
                1 => DepositSize::Small,
                2..=3 => DepositSize::Medium,
                _ => DepositSize::Large,
            };
            return ResourceSign {
                node,
                resource: SignResource::Granite,
                size,
            };
        }
        match world.resources[idx] {
            UndergroundResource::None => ResourceSign {
                node,
                resource: SignResource::Empty,
                size: DepositSize::Empty,
            },
            UndergroundResource::Water(q) => ResourceSign {
                node,
                resource: SignResource::Water,
                size: DepositSize::from_quantity(q),
            },
            UndergroundResource::Coal(q) => ResourceSign {
                node,
                resource: SignResource::Coal,
                size: DepositSize::from_quantity(q),
            },
            UndergroundResource::Iron(q) => ResourceSign {
                node,
                resource: SignResource::Iron,
                size: DepositSize::from_quantity(q),
            },
            UndergroundResource::Gold(q) => ResourceSign {
                node,
                resource: SignResource::Gold,
                size: DepositSize::from_quantity(q),
            },
            UndergroundResource::Granite(q) => ResourceSign {
                node,
                resource: SignResource::Granite,
                size: DepositSize::from_quantity(q),
            },
            UndergroundResource::Fish(_) => ResourceSign {
                node,
                resource: SignResource::Empty,
                size: DepositSize::Empty,
            },
        }
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u16(self.width);
        h.write_u16(self.height);
        h.write_u32(self.next_agent_id);
        h.write_u64(self.counter);
        h.write_u32(self.explored.len() as u32);
        for &v in &self.explored {
            h.write_bool(v);
        }
        h.write_u32(self.agents.len() as u32);
        for a in &self.agents {
            h.write_u32(a.id);
            h.write_u8(a.player);
            h.write_u8(a.role as u8);
            h.write_u16(a.current.x);
            h.write_u16(a.current.y);
            h.write_u16(a.next.x);
            h.write_u16(a.next.y);
            h.write_u16(a.goal.x);
            h.write_u16(a.goal.y);
            h.write_u8(a.dir as u8);
            h.write_u16(a.progress_permille);
            h.write_u16(a.speed_permille);
            match a.state {
                AgentState::Walking => h.write_u8(0),
                AgentState::Working => h.write_u8(1),
                AgentState::Idle => h.write_u8(2),
            }
            h.write_u32(a.work_ticks);
            h.write_u32(a.work_ticks_total);
            h.write_u32(a.target_building.unwrap_or(0));
        }
        h.write_u32(self.fields.len() as u32);
        for f in &self.fields {
            h.write_u16(f.node.x);
            h.write_u16(f.node.y);
            h.write_u8(f.player);
            h.write_u8(f.stage);
            h.write_u32(f.ticks_in_stage);
        }
        h.write_u32(self.falling_trees.len() as u32);
        for t in &self.falling_trees {
            h.write_u16(t.node.x);
            h.write_u16(t.node.y);
            h.write_u8(t.ticks_left);
            h.write_u8(t.total_ticks);
        }
        h.write_u32(self.signs.len() as u32);
        for s in &self.signs {
            h.write_u16(s.node.x);
            h.write_u16(s.node.y);
            h.write_u8(s.resource as u8);
            h.write_u8(s.size as u8);
        }
        h.write_u32(self.saplings.len() as u32);
        for n in &self.saplings {
            h.write_u16(n.x);
            h.write_u16(n.y);
        }
        let st = &self.stats;
        h.write_u32(st.trees_planted);
        h.write_u32(st.trees_felled);
        h.write_u32(st.fields_harvested);
        h.write_u32(st.granite_mined);
        h.write_u32(st.fish_caught);
        h.write_u32(st.wildlife_hunted);
        h.write_u32(st.signs_placed);
        h.write_u32(st.tiles_revealed);
        h.write_u32(st.sites_leveled);
    }

    /// Builds a rich outdoor demonstration with all ten professions, all six
    /// facing directions, fields, saplings, wildlife, signs and fog of war.
    pub fn build_demo(world: &SimWorld) -> Self {
        let w = world.width;
        let h = world.height;
        let mut st = Self::new_for_world(w, h);
        let cx = w / 2;
        let cy = h / 2;
        let center = HexNode::new(cx, cy);
        st.reveal_around(center, 5);

        // One agent per direction walking away from the center for every role.
        for (idx, role) in OutdoorRole::ALL.into_iter().enumerate() {
            let dir = HexDir::ALL[idx % 6];
            let start = step_toroidal(center, dir, w, h);
            let goal = step_toroidal(
                step_toroidal(step_toroidal(start, dir, w, h), dir, w, h),
                dir,
                w,
                h,
            );
            st.spawn_agent(0, role, start, goal, w, h);
        }
        // Extra "geologist in the mountains" for visible signs after a short work phase.
        let mountain = (0..h)
            .flat_map(|y| (0..w).map(move |x| HexNode::new(x, y)))
            .find(|n| world.heights[n.index(w)] >= 14)
            .unwrap_or(HexNode::new(cx.saturating_sub(6), cy.saturating_sub(4)));
        st.spawn_agent(0, OutdoorRole::Geologe, mountain, mountain, w, h);
        // Planierer working on an uneven rocky patch near the center.
        let mut uneven = HexNode::new(
            (cx + 6).min(w.saturating_sub(2)),
            (cy + 2).min(h.saturating_sub(2)),
        );
        if world.heights[uneven.index(w)] < 5 {
            uneven = HexNode::new((cx + 3).min(w.saturating_sub(2)), cy);
        }
        st.spawn_agent(0, OutdoorRole::Planierer, uneven, uneven, w, h);

        // Grain fields near each farm or around the center.
        let mut farm_nodes: Vec<HexNode> = world
            .economy
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Farm)
            .map(|b| b.node)
            .take(4)
            .collect();
        if farm_nodes.is_empty() {
            for i in 0..4i32 {
                let n = step_toroidal(center, HexDir::ALL[(i as usize) % 6], w, h);
                farm_nodes.push(n);
            }
        }
        for (i, farm) in farm_nodes.iter().enumerate() {
            for ring in 1..=4i32 {
                let dir = HexDir::ALL[(i + ring as usize) % 6];
                let mut n = *farm;
                for _ in 0..ring {
                    n = step_toroidal(n, dir, w, h);
                }
                let idx = n.index(w);
                if world.heights[idx] >= 3
                    && st.fields.len() < 12
                    && !st.fields.iter().any(|f| f.node == n)
                {
                    st.add_field(0, n, ((i + ring as usize) % 4) as u8);
                }
            }
        }

        // Plant a few saplings and add extra wildlife species around the center.
        let mut sapling_nodes = Vec::new();
        for dir in HexDir::ALL {
            let n = step_toroidal(center, dir, w, h);
            if world.heights[n.index(w)] > 3 && world.tree_age[n.index(w)] == 0 {
                sapling_nodes.push(n);
            }
        }
        for n in sapling_nodes {
            st.plant_sapling_in_world_ref(n);
        }
        st
    }

    fn plant_sapling_in_world_ref(&mut self, node: HexNode) {
        // Demo helper: directly mark sapling; caller's world already has tree_age set below.
        if !self.saplings.contains(&node) {
            self.saplings.push(node);
        }
        self.stats.trees_planted += 1;
    }

    pub fn scout_positions_for_demo(&self, world: &SimWorld) -> Vec<OutdoorAgent> {
        let _ = world;
        Vec::new()
    }
}

/// Plants a sapling at `node` and records it for outdoor growth tracking.
pub fn plant_sapling(world: &mut SimWorld, node: HexNode) -> bool {
    if node.x >= world.width || node.y >= world.height {
        return false;
    }
    let idx = node.index(world.width);
    if world.tree_age[idx] != 0 || world.granite[idx] > 0 || world.heights[idx] <= 2 {
        return false;
    }
    world.tree_age[idx] = 1;
    if !world.outdoor.saplings.contains(&node) {
        world.outdoor.saplings.push(node);
    }
    world.outdoor.stats.trees_planted += 1;
    true
}

/// Adds demo fields/saplings/wildlife to a mutable world (used by WASM demo startup).
pub fn populate_outdoor_demo(world: &mut SimWorld) {
    let w = world.width;
    let h = world.height;
    let mut st = OutdoorState::build_demo(world);
    // Saplings need valid world state; set tree_age=1 for each.
    for &n in &st.saplings {
        let idx = n.index(w);
        if world.tree_age[idx] == 0 && world.heights[idx] > 2 {
            world.tree_age[idx] = 1;
        }
    }
    // Ensure one critter of each of the 4 species is roaming.
    for species in 0..=3u8 {
        if !world.critters.iter().any(|c| c.species == species) {
            let node = step_toroidal(
                HexNode::new(w / 2, h / 2),
                HexDir::ALL[species as usize],
                w,
                h,
            );
            let dir = HexDir::ALL[(species as usize + 2) % 6];
            let target = step_toroidal(node, dir, w, h);
            let id = world.critters.iter().map(|c| c.id).max().unwrap_or(0) + 1;
            world.critters.push(Critter {
                id,
                node,
                target,
                dir,
                progress_permille: 0,
                species,
            });
        }
    }
    // Make sure a scout explores the map border edge too.
    let edge = HexNode::new(w / 2 + 2, 4);
    st.reveal_around(edge, 3);
    st.spawn_agent(
        0,
        OutdoorRole::Kundschafter,
        edge,
        HexNode::new(w / 2 + 6, 6),
        w,
        h,
    );
    world.outdoor = st;
}

/// Steps the entire outdoor simulation for one 20 Hz tick.
pub fn step_outdoor_tick(world: &mut SimWorld) {
    if world.outdoor.is_empty() {
        return;
    }
    let w = world.width;
    let h = world.height;
    let mut outdoor = std::mem::take(&mut world.outdoor);
    outdoor.width = w;
    outdoor.height = h;
    outdoor.counter = outdoor.counter.wrapping_add(1);

    // 1. Advance saplings toward mature trees; advance grain fields & falling trees.
    if outdoor.counter.is_multiple_of(90) {
        let mut remaining = Vec::with_capacity(outdoor.saplings.len());
        for n in outdoor.saplings.drain(..) {
            if n.x >= w || n.y >= h {
                continue;
            }
            let idx = n.index(w);
            if world.tree_age[idx] > 0 && world.tree_age[idx] < 4 {
                world.tree_age[idx] += 1;
            }
            if world.tree_age[idx] < 4 {
                remaining.push(n);
            }
        }
        outdoor.saplings = remaining;
    }

    for f in &mut outdoor.fields {
        f.ticks_in_stage += 1;
        if f.ticks_in_stage >= FIELD_STAGE_TICKS {
            f.ticks_in_stage = 0;
            f.stage = (f.stage + 1) % 4;
            if f.stage == 0 {
                outdoor.stats.fields_harvested += 1;
            }
        }
    }

    let mut still_falling = Vec::with_capacity(outdoor.falling_trees.len());
    for mut tree in outdoor.falling_trees.drain(..) {
        if tree.ticks_left > 0 {
            tree.ticks_left -= 1;
        }
        if tree.ticks_left == 0 {
            if tree.node.x < w && tree.node.y < h {
                world.tree_age[tree.node.index(w)] = 0;
            }
            outdoor.stats.trees_felled += 1;
        } else {
            still_falling.push(tree);
        }
    }
    outdoor.falling_trees = still_falling;

    // 2. Advance every outdoor settler.
    let mut new_falling: Vec<FallingTree> = Vec::new();
    let mut new_signs: Vec<ResourceSign> = Vec::new();
    let mut new_fields: Vec<GrainField> = Vec::new();
    let mut granite_changes = 0u32;
    let mut hunted = 0u32;
    let mut fish_caught = 0u32;
    let mut sites_leveled = 0u32;
    let mut signs_placed = 0u32;
    let mut trees_planted = 0u32;

    let mut agents = std::mem::take(&mut outdoor.agents);
    for agent in &mut agents {
        if agent.state == AgentState::Walking {
            agent.progress_permille = agent.progress_permille.saturating_add(agent.speed_permille);
            if agent.progress_permille >= 1000 {
                agent.progress_permille -= 1000;
                agent.current = agent.next;
                if agent.current == agent.goal {
                    agent.state = AgentState::Working;
                    agent.work_ticks = 0;
                } else {
                    let (dir, next) = step_toward(agent.current, agent.goal, w, h);
                    agent.dir = dir;
                    agent.next = next;
                }
            }
            if agent.role == OutdoorRole::Kundschafter {
                outdoor.reveal_around(agent.current, SCOUT_REVEAL_RADIUS);
            }
            continue;
        }
        if agent.state != AgentState::Working {
            continue;
        }
        agent.work_ticks += 1;
        if agent.work_ticks < agent.work_ticks_total {
            continue;
        }
        agent.work_ticks = 0;
        match agent.role {
            OutdoorRole::Planierer => {
                let diff = level_site_step(world, agent.goal);
                if diff <= 1 {
                    sites_leveled += 1;
                    agent.state = AgentState::Idle;
                }
            }
            OutdoorRole::Bauarbeiter => {
                // Scaffold animations are driven by the building's construction
                // progress; the builder keeps working until the building is done.
                if let Some(id) = agent.target_building
                    && let Some(b) = world.economy.building_mut(id)
                    && b.built
                {
                    agent.state = AgentState::Idle;
                }
            }
            OutdoorRole::Foerster => {
                if let Some(node) = find_free_plant_node(world, agent.goal, 4) {
                    let idx = node.index(w);
                    world.tree_age[idx] = 1;
                    if !outdoor.saplings.contains(&node) {
                        outdoor.saplings.push(node);
                    }
                    trees_planted += 1;
                }
            }
            OutdoorRole::Holzfeller => {
                if let Some(node) = find_mature_tree(world, agent.current, 5) {
                    let idx = node.index(w);
                    if world.tree_age[idx] == 4 {
                        world.tree_age[idx] = 5; // mark as currently being felled
                        new_falling.push(FallingTree {
                            node,
                            ticks_left: FALLING_TREE_TICKS,
                            total_ticks: FALLING_TREE_TICKS,
                        });
                    }
                }
            }
            OutdoorRole::Bauer => {
                if !outdoor
                    .fields
                    .iter()
                    .any(|f| near_torus(f.node, agent.goal, 6, w, h))
                    && new_fields.len() < 6
                {
                    let node = find_free_field_node(world, agent.goal, 5).unwrap_or(agent.goal);
                    new_fields.push(GrainField {
                        node,
                        player: agent.player,
                        stage: 1,
                        ticks_in_stage: 0,
                    });
                }
            }
            OutdoorRole::Steinmetz => {
                if let Some(node) = find_granite_node(world, agent.goal, 5) {
                    let idx = node.index(w);
                    world.granite[idx] = world.granite[idx].saturating_sub(1);
                    granite_changes += 1;
                }
            }
            OutdoorRole::Fischer => {
                if has_water_near(world, agent.goal, 4) {
                    fish_caught += 1;
                }
            }
            OutdoorRole::Jaeger => {
                if let Some(pos) = find_nearby_critter(world, agent.current, 7) {
                    world.critters.remove(pos);
                    hunted += 1;
                }
            }
            OutdoorRole::Geologe => {
                let sign = OutdoorState::survey_node(world, agent.goal);
                if !new_signs.iter().any(|s| s.node == sign.node)
                    && !outdoor.signs.iter().any(|s| s.node == sign.node)
                {
                    new_signs.push(sign);
                    signs_placed += 1;
                }
                agent.state = AgentState::Idle;
            }
            OutdoorRole::Kundschafter => {
                outdoor.reveal_around(agent.current, SCOUT_REVEAL_RADIUS);
                agent.state = AgentState::Idle;
            }
        }
    }

    outdoor.agents = agents;
    outdoor.falling_trees.extend(new_falling);
    outdoor.signs.extend(new_signs);
    outdoor.fields.extend(new_fields);
    outdoor.stats.trees_planted += trees_planted;
    outdoor.stats.granite_mined += granite_changes;
    outdoor.stats.fish_caught += fish_caught;
    outdoor.stats.wildlife_hunted += hunted;
    outdoor.stats.signs_placed += signs_placed;
    outdoor.stats.sites_leveled += sites_leveled;

    // Keep agents ordered deterministically after any state changes.
    outdoor.agents.sort_by_key(|a| a.id);
    world.outdoor = outdoor;
}

/// One physical leveling step around `node`: pulls one ring (center + 6 neighbours)
/// toward the site floor height. Returns the maximum remaining height deviation.
pub fn level_site_step(world: &mut SimWorld, node: HexNode) -> i32 {
    let w = world.width;
    let h = world.height;
    if node.x >= w || node.y >= h {
        return 0;
    }
    let base = world.heights[node.index(w)] as i32;
    let mut nodes = vec![node];
    for dir in HexDir::ALL {
        nodes.push(step_toroidal(node, dir, w, h));
    }
    let mut max_diff = 0i32;
    for &n in &nodes {
        let idx = n.index(w);
        let cur = world.heights[idx] as i32;
        let diff = cur - base;
        if diff > 1 {
            world.heights[idx] = (cur - 1) as u8;
        } else if diff < -1 {
            world.heights[idx] = (cur + 1) as u8;
        }
        let rem = ((world.heights[idx] as i32) - base).abs();
        if rem > max_diff {
            max_diff = rem;
        }
    }
    max_diff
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

fn torus_distance(a: HexNode, b: HexNode, width: u16, height: u16) -> i32 {
    let (dx, dy) = torus_delta(a, b, width, height);
    dx.abs() + (dy * 2).abs()
}

fn near_torus(a: HexNode, b: HexNode, max_dist: i32, width: u16, height: u16) -> bool {
    torus_distance(a, b, width, height) <= max_dist * 2
}

/// Deterministic greedy step toward `goal`, breaking ties by `HexDir::ALL` order.
fn step_toward(from: HexNode, goal: HexNode, width: u16, height: u16) -> (HexDir, HexNode) {
    let mut best = (HexDir::East, from);
    let mut best_d = i32::MAX;
    for dir in HexDir::ALL {
        let cand = step_toroidal(from, dir, width, height);
        let d = torus_distance(cand, goal, width, height);
        if d < best_d {
            best_d = d;
            best = (dir, cand);
        }
    }
    best
}

fn find_free_plant_node(world: &SimWorld, around: HexNode, radius: i32) -> Option<HexNode> {
    let w = world.width;
    let h = world.height;
    for ring in 1..=radius {
        for dir in HexDir::ALL {
            let mut cand = around;
            for _ in 0..ring {
                cand = step_toroidal(cand, dir, w, h);
            }
            let idx = cand.index(w);
            if world.tree_age[idx] == 0
                && world.granite[idx] == 0
                && world.heights[idx] > 3
                && world.heights[idx] < 18
            {
                return Some(cand);
            }
        }
    }
    None
}

fn find_mature_tree(world: &SimWorld, around: HexNode, radius: i32) -> Option<HexNode> {
    let w = world.width;
    let h = world.height;
    for ring in 0..=radius {
        for dir in HexDir::ALL {
            let mut cand = around;
            for _ in 0..ring {
                cand = step_toroidal(cand, dir, w, h);
            }
            if world.tree_age[cand.index(w)] == 4 {
                return Some(cand);
            }
        }
    }
    None
}

fn find_granite_node(world: &SimWorld, around: HexNode, radius: i32) -> Option<HexNode> {
    let w = world.width;
    let h = world.height;
    for ring in 0..=radius {
        for dir in HexDir::ALL {
            let mut cand = around;
            for _ in 0..ring {
                cand = step_toroidal(cand, dir, w, h);
            }
            if world.granite[cand.index(w)] > 0 {
                return Some(cand);
            }
        }
    }
    None
}

fn has_water_near(world: &SimWorld, around: HexNode, radius: i32) -> bool {
    let w = world.width;
    let h = world.height;
    for ring in 0..=radius {
        for dir in HexDir::ALL {
            let mut cand = around;
            for _ in 0..ring {
                cand = step_toroidal(cand, dir, w, h);
            }
            if world.heights[cand.index(w)] <= 1 {
                return true;
            }
        }
    }
    false
}

fn find_free_field_node(world: &SimWorld, around: HexNode, radius: i32) -> Option<HexNode> {
    let w = world.width;
    let h = world.height;
    for ring in 1..=radius {
        for dir in HexDir::ALL {
            let mut cand = around;
            for _ in 0..ring {
                cand = step_toroidal(cand, dir, w, h);
            }
            let idx = cand.index(w);
            if world.heights[idx] >= 3 && world.heights[idx] <= 14 && world.tree_age[idx] == 0 {
                return Some(cand);
            }
        }
    }
    None
}

fn find_nearby_critter(world: &SimWorld, around: HexNode, radius: i32) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    for (i, c) in world.critters.iter().enumerate() {
        let d = torus_distance(around, c.node, world.width, world.height);
        if d <= radius * 2 {
            match best {
                Some((bd, _)) if d >= bd => {}
                _ => best = Some((d, i)),
            }
        }
    }
    best.map(|(_, i)| i)
}

/// Helper used by renderers/WASM: interpolate an outdoor agent's world position
/// on the 3D height edges for `alpha` in `[0, 1]`.
pub fn interpolated_agent_world_pos(
    world: &SimWorld,
    agent: &OutdoorAgent,
    alpha: f32,
) -> (f32, f32) {
    let w = world.width;
    let p0 = s2_render_pos(world, agent.current);
    let p1 = s2_render_pos(world, agent.next);
    let t = agent.edge_progress(alpha);
    let _ = w;
    (p0.0 + (p1.0 - p0.0) * t, p0.1 + (p1.1 - p0.1) * t)
}

fn s2_render_pos(world: &SimWorld, node: HexNode) -> (f32, f32) {
    // Same projection as s2-render::node_world_pos (kept local to avoid a circular dependency).
    const TILE_WIDTH: f32 = 56.0;
    const TILE_HEIGHT: f32 = 28.0;
    const ELEVATION_PX: f32 = 5.5;
    let row_shift = if (node.y & 1) != 0 {
        0.5 * TILE_WIDTH
    } else {
        0.0
    };
    let elev = world.heights[node.index(world.width)] as f32;
    (
        (node.x as f32) * TILE_WIDTH + row_shift,
        (node.y as f32) * TILE_HEIGHT - elev * ELEVATION_PX,
    )
}
