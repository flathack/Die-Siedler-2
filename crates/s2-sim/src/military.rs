//! Military, borders, three-stage fog-of-war, five soldier ranks, gold-based
//! promotion, 1-vs-1 flag duels, conquest/razing with smoking ruins and catapults (#66).

use crate::building::BuildingKind;
use crate::economy::Building;
use crate::hash::CanonicalHasher;
use crate::hex::{HexDir, HexNode, step_toroidal};
use crate::world::SimWorld;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SOLDIER_RANKS_DE: [&str; 5] = [
    "Gefreiter",
    "Obergefreiter",
    "Feldwebel",
    "Offizier",
    "General",
];
pub const MAX_SOLDIER_RANK: u8 = 4;
pub const CATAPULT_RANGE_EDGES: i32 = 12;
pub const CATAPULT_HIT_PERCENT: u32 = 75;
pub const DUEL_EXCHANGE_TICKS: u32 = 30;
pub const RUIN_SMOKE_TICKS: u32 = 900;
pub const TERRITORY_RADIUS_HQ: i32 = 4;
pub const TERRITORY_RADIUS_MILITARY: i32 = 4;
pub const VISION_RADIUS_BUILDING: i32 = 4;
pub const VISION_RADIUS_SCOUT: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum VisibilityLevel {
    Unknown = 0,
    Explored = 1,
    Active = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilitarySliders {
    /// Verteidigeranteil (0..=100).
    pub defense_ratio: u8,
    /// Angriffsstärke (0..=100).
    pub attack_strength: u8,
    /// Besetzung Inland (0..=100).
    pub occupation_inland: u8,
    /// Besetzung Grenze/Front (0..=100).
    pub occupation_border_front: u8,
}

impl Default for MilitarySliders {
    fn default() -> Self {
        Self {
            defense_ratio: 50,
            attack_strength: 50,
            occupation_inland: 50,
            occupation_border_front: 50,
        }
    }
}

impl MilitarySliders {
    pub fn set_ratio(&mut self, slot: u8, value: u8) {
        let v = value.min(100);
        match slot {
            0 => self.defense_ratio = v,
            1 => self.attack_strength = v,
            2 => self.occupation_inland = v,
            _ => self.occupation_border_front = v,
        }
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u8(self.defense_ratio);
        h.write_u8(self.attack_strength);
        h.write_u8(self.occupation_inland);
        h.write_u8(self.occupation_border_front);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RememberedBuilding {
    pub id: u32,
    pub node: HexNode,
    pub kind: BuildingKind,
    pub owner: u8,
    pub built: bool,
    pub soldiers: u8,
    pub ranks: Vec<u8>,
    pub last_seen_tick: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlayerView {
    pub levels: Vec<u8>,
    pub remembered: BTreeMap<u32, RememberedBuilding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DuelOutcome {
    AttackerWonCapture,
    AttackerWonRazed,
    DefenderWon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Duel {
    pub id: u32,
    pub attacker: u8,
    pub defender: u8,
    pub target_building: u32,
    pub flag_node: HexNode,
    pub attacker_pool: Vec<u8>,
    pub defender_pool: Vec<u8>,
    pub ticks_done: u32,
    pub exchanges: u32,
    pub resolved: bool,
    pub outcome: Option<DuelOutcome>,
}

impl Duel {
    pub fn new(
        id: u32,
        attacker: u8,
        defender: u8,
        target_building: u32,
        flag_node: HexNode,
        attacker_pool: Vec<u8>,
        defender_pool: Vec<u8>,
    ) -> Self {
        Self {
            id,
            attacker,
            defender,
            target_building,
            flag_node,
            attacker_pool,
            defender_pool,
            ticks_done: 0,
            exchanges: 0,
            resolved: false,
            outcome: None,
        }
    }

    pub fn current_attacker_rank(&self) -> Option<u8> {
        self.attacker_pool.last().copied()
    }

    pub fn current_defender_rank(&self) -> Option<u8> {
        self.defender_pool.last().copied()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatapultShot {
    pub id: u32,
    pub owner: u8,
    pub from: HexNode,
    pub to: HexNode,
    pub target_building: u32,
    pub total_ticks: u32,
    pub ticks_left: u32,
    pub will_hit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ruin {
    pub node: HexNode,
    pub former_owner: u8,
    pub was_headquarters: bool,
    pub smoke_ticks_left: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MilitaryStats {
    pub promotions: u32,
    pub duels_started: u32,
    pub duels_resolved: u32,
    pub buildings_captured: u32,
    pub buildings_razed: u32,
    pub catapult_shots: u32,
    pub catapult_hits: u32,
    pub catapult_misses: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MilitaryState {
    pub width: u16,
    pub height: u16,
    pub initialized: bool,
    pub sliders: Vec<MilitarySliders>,
    pub views: Vec<PlayerView>,
    pub duels: Vec<Duel>,
    pub shots: Vec<CatapultShot>,
    pub ruins: Vec<Ruin>,
    pub defeated: Vec<bool>,
    pub next_duel_id: u32,
    pub next_shot_id: u32,
    pub tick_counter: u64,
    pub shots_fired: u32,
    pub stats: MilitaryStats,
}

impl MilitaryState {
    pub fn new_for_world(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            initialized: true,
            sliders: Vec::new(),
            views: Vec::new(),
            duels: Vec::new(),
            shots: Vec::new(),
            ruins: Vec::new(),
            defeated: Vec::new(),
            next_duel_id: 1,
            next_shot_id: 1,
            tick_counter: 0,
            shots_fired: 0,
            stats: MilitaryStats::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.initialized
            && self.sliders.is_empty()
            && self.views.is_empty()
            && self.duels.is_empty()
            && self.shots.is_empty()
            && self.ruins.is_empty()
    }

    pub fn ensure_players(&mut self, players: usize, width: u16, height: u16) {
        self.width = width;
        self.height = height;
        let count = (width as usize) * (height as usize);
        while self.sliders.len() < players {
            self.sliders.push(MilitarySliders::default());
        }
        while self.defeated.len() < players {
            self.defeated.push(false);
        }
        while self.views.len() < players {
            self.views.push(PlayerView {
                levels: vec![0; count],
                remembered: BTreeMap::new(),
            });
        }
        for v in &mut self.views {
            if v.levels.len() != count {
                v.levels.resize(count, 0);
            }
        }
    }

    pub fn visibility_level(&self, player: u8, node: HexNode) -> VisibilityLevel {
        let Some(view) = self.views.get(player as usize) else {
            return VisibilityLevel::Unknown;
        };
        if node.x >= self.width || node.y >= self.height {
            return VisibilityLevel::Unknown;
        }
        match view.levels[node.index(self.width)] {
            2 => VisibilityLevel::Active,
            1 => VisibilityLevel::Explored,
            _ => VisibilityLevel::Unknown,
        }
    }

    /// Ghost buildings remembered in explored-but-not-active fog for `player`.
    pub fn ghost_buildings(&self, player: u8, node: HexNode) -> Vec<RememberedBuilding> {
        let Some(view) = self.views.get(player as usize) else {
            return Vec::new();
        };
        if node.x >= self.width || node.y >= self.height {
            return Vec::new();
        }
        if view.levels[node.index(self.width)] != 1 {
            return Vec::new();
        }
        view.remembered
            .values()
            .filter(|b| b.node == node && b.owner != player)
            .cloned()
            .collect()
    }

    pub fn fog_counts(&self, player: u8) -> (u32, u32, u32) {
        let Some(view) = self.views.get(player as usize) else {
            return (0, 0, 0);
        };
        let mut unknown = 0;
        let mut explored = 0;
        let mut active = 0;
        for &l in &view.levels {
            match l {
                2 => active += 1,
                1 => explored += 1,
                _ => unknown += 1,
            }
        }
        (unknown, explored, active)
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u16(self.width);
        h.write_u16(self.height);
        h.write_bool(self.initialized);
        h.write_u32(self.sliders.len() as u32);
        for s in &self.sliders {
            s.hash_into(h);
        }
        h.write_u32(self.views.len() as u32);
        for v in &self.views {
            h.write_u32(v.levels.len() as u32);
            for &l in &v.levels {
                h.write_u8(l);
            }
            h.write_u32(v.remembered.len() as u32);
            for b in v.remembered.values() {
                h.write_u32(b.id);
                h.write_u16(b.node.x);
                h.write_u16(b.node.y);
                h.write_u8(b.kind as u8);
                h.write_u8(b.owner);
                h.write_bool(b.built);
                h.write_u8(b.soldiers);
                h.write_u32(b.ranks.len() as u32);
                for &r in &b.ranks {
                    h.write_u8(r);
                }
                h.write_u64(b.last_seen_tick);
            }
        }
        h.write_u32(self.duels.len() as u32);
        for d in &self.duels {
            h.write_u32(d.id);
            h.write_u8(d.attacker);
            h.write_u8(d.defender);
            h.write_u32(d.target_building);
            h.write_u16(d.flag_node.x);
            h.write_u16(d.flag_node.y);
            h.write_u32(d.attacker_pool.len() as u32);
            for &r in &d.attacker_pool {
                h.write_u8(r);
            }
            h.write_u32(d.defender_pool.len() as u32);
            for &r in &d.defender_pool {
                h.write_u8(r);
            }
            h.write_u32(d.ticks_done);
            h.write_u32(d.exchanges);
            h.write_bool(d.resolved);
            match d.outcome {
                Some(DuelOutcome::AttackerWonCapture) => h.write_u8(1),
                Some(DuelOutcome::AttackerWonRazed) => h.write_u8(2),
                Some(DuelOutcome::DefenderWon) => h.write_u8(3),
                None => h.write_u8(0),
            }
        }
        h.write_u32(self.shots.len() as u32);
        for s in &self.shots {
            h.write_u32(s.id);
            h.write_u8(s.owner);
            h.write_u16(s.from.x);
            h.write_u16(s.from.y);
            h.write_u16(s.to.x);
            h.write_u16(s.to.y);
            h.write_u32(s.target_building);
            h.write_u32(s.total_ticks);
            h.write_u32(s.ticks_left);
            h.write_bool(s.will_hit);
        }
        h.write_u32(self.ruins.len() as u32);
        for r in &self.ruins {
            h.write_u16(r.node.x);
            h.write_u16(r.node.y);
            h.write_u8(r.former_owner);
            h.write_bool(r.was_headquarters);
            h.write_u32(r.smoke_ticks_left);
        }
        h.write_u32(self.defeated.len() as u32);
        for &d in &self.defeated {
            h.write_bool(d);
        }
        h.write_u32(self.next_duel_id);
        h.write_u32(self.next_shot_id);
        h.write_u64(self.tick_counter);
        h.write_u32(self.shots_fired);
        let st = &self.stats;
        h.write_u32(st.promotions);
        h.write_u32(st.duels_started);
        h.write_u32(st.duels_resolved);
        h.write_u32(st.buildings_captured);
        h.write_u32(st.buildings_razed);
        h.write_u32(st.catapult_shots);
        h.write_u32(st.catapult_hits);
        h.write_u32(st.catapult_misses);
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

fn torus_distance(a: HexNode, b: HexNode, width: u16, height: u16) -> i32 {
    let (dx, dy) = torus_delta(a, b, width, height);
    dx.abs() + (dy * 2).abs()
}

fn is_occupied_military(b: &Building) -> bool {
    b.built && b.kind.is_military() && (b.soldiers > 0 || !b.garrison.is_empty())
}

/// Recomputes visible territory ownership and border stones from HQ and
/// actually-occupied military buildings only.
pub fn recompute_territory(world: &mut SimWorld) {
    let w = world.width;
    let h = world.height;
    let count = (w as usize) * (h as usize);
    let mut owner: Vec<Option<u8>> = vec![None; count];
    let mut best_dist = vec![i32::MAX; count];

    let mut centers: Vec<(u8, HexNode, i32)> = Vec::new();
    for &(pid, _, hq) in &world.hq_nodes {
        centers.push((pid, hq, TERRITORY_RADIUS_HQ));
    }
    for b in &world.economy.buildings {
        if b.kind == BuildingKind::Headquarters {
            centers.push((b.player, b.node, TERRITORY_RADIUS_HQ));
        } else if b.kind == BuildingKind::Harbor || is_occupied_military(b) {
            centers.push((b.player, b.node, TERRITORY_RADIUS_MILITARY));
        }
    }

    for &(player, center, radius) in &centers {
        let r2 = radius * 2;
        let cx = center.x as i32;
        let cy = center.y as i32;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let nx = (cx + dx).rem_euclid(w as i32) as u16;
                let ny = (cy + dy).rem_euclid(h as i32) as u16;
                let node = HexNode::new(nx, ny);
                let d = torus_distance(center, node, w, h);
                if d > r2 {
                    continue;
                }
                let idx = node.index(w);
                if d < best_dist[idx]
                    || (d == best_dist[idx] && owner[idx].map(|o| player < o).unwrap_or(true))
                {
                    best_dist[idx] = d;
                    owner[idx] = Some(player);
                }
            }
        }
    }

    let mut borders = vec![false; count];
    for y in 0..h {
        for x in 0..w {
            let node = HexNode::new(x, y);
            let idx = node.index(w);
            let Some(o) = owner[idx] else { continue };
            let is_border = HexDir::ALL.iter().any(|&d| {
                let nb = step_toroidal(node, d, w, h);
                owner[nb.index(w)] != Some(o)
            });
            borders[idx] = is_border;
        }
    }
    world.territory_owner = owner;
    world.border_stones = borders;
}

fn raze_building(world: &mut SimWorld, building_idx: usize) -> Option<Ruin> {
    let b = world.economy.buildings.get(building_idx)?;
    let ruin = Ruin {
        node: b.node,
        former_owner: b.player,
        was_headquarters: b.kind == BuildingKind::Headquarters,
        smoke_ticks_left: RUIN_SMOKE_TICKS,
    };
    world.economy.buildings.remove(building_idx);
    Some(ruin)
}

fn prune_cut_off(world: &mut SimWorld, defender: u8) {
    let w = world.width;
    let mut i = 0;
    while i < world.economy.buildings.len() {
        let b = &world.economy.buildings[i];
        if b.player == defender
            && b.kind != BuildingKind::Headquarters
            && world.territory_owner[b.node.index(w)] != Some(defender)
        {
            if let Some(ruin) = raze_building(world, i) {
                world.military.ruins.push(ruin);
                world.military.stats.buildings_razed += 1;
            }
        } else {
            i += 1;
        }
    }
    // Cut-off roads of the defender are demolished (ware salvaged by logistics rule).
    let removed_roads: Vec<u32> = world
        .logistics
        .roads
        .values()
        .filter(|r| {
            r.owner == defender
                && (!world.logistics.flags.contains_key(&r.flag_a)
                    || world.territory_owner[r.nodes[0].index(w)] != Some(defender))
        })
        .map(|r| r.id)
        .collect();
    for rid in removed_roads {
        crate::logistics::demolish_road(world, rid);
    }
}

/// Promotes one soldier per military building per tick when gold supply is on
/// and a gold coin is available in the player's HQ/warehouse.
fn step_gold_promotions(world: &mut SimWorld) {
    let player_count = world.economy.players.len();
    for p in 0..player_count {
        for i in 0..world.economy.buildings.len() {
            let (player, is_military, gold_on, can_promote) = {
                let b = &world.economy.buildings[i];
                (
                    b.player,
                    b.kind.is_military(),
                    b.gold_supply,
                    b.garrison.iter().any(|&r| r < MAX_SOLDIER_RANK),
                )
            };
            if player as usize != p || !is_military || !gold_on || !can_promote {
                continue;
            }
            let storage_idx = world.economy.buildings.iter().position(|s| {
                s.player == player
                    && s.storage
                        .as_ref()
                        .map(|st| st.wares[crate::ware::Ware::GoldCoin.index()] > 0)
                        .unwrap_or(false)
            });
            let Some(si) = storage_idx else {
                continue;
            };
            if let Some(st) = world.economy.buildings[si].storage.as_mut() {
                st.wares[crate::ware::Ware::GoldCoin.index()] -= 1;
            }
            let b = &mut world.economy.buildings[i];
            if let Some(slot) = b.garrison.iter_mut().find(|r| **r < MAX_SOLDIER_RANK) {
                *slot += 1;
                world.military.stats.promotions += 1;
            }
        }
    }
}

fn step_duels(world: &mut SimWorld) {
    let duels = std::mem::take(&mut world.military.duels);
    let mut active = Vec::new();
    let mut resolved_events: Vec<Duel> = Vec::new();
    for mut duel in duels {
        if duel.resolved {
            active.push(duel);
            continue;
        }
        duel.ticks_done += 1;
        if duel.ticks_done >= DUEL_EXCHANGE_TICKS {
            duel.ticks_done = 0;
            duel.exchanges += 1;
            let a_rank = duel.attacker_pool.last().copied().unwrap_or(0);
            let d_rank = duel.defender_pool.last().copied().unwrap_or(0);
            let attacker_wins = a_rank > d_rank
                || (a_rank == d_rank
                    && ((world.military.tick_counter + duel.id as u64).is_multiple_of(2)));
            if attacker_wins {
                duel.defender_pool.pop();
            } else {
                duel.attacker_pool.pop();
            }
            if duel.defender_pool.is_empty() || duel.attacker_pool.is_empty() {
                resolved_events.push(duel);
                continue;
            }
        }
        active.push(duel);
    }
    world.military.duels = active;

    for mut duel in resolved_events {
        let target_idx = world
            .economy
            .buildings
            .iter()
            .position(|b| b.id == duel.target_building);
        let Some(ti) = target_idx else {
            duel.resolved = true;
            duel.outcome = Some(DuelOutcome::AttackerWonRazed);
            world.military.duels.push(duel);
            continue;
        };
        let target_kind = world.economy.buildings[ti].kind;
        let defender = world.economy.buildings[ti].player;
        if duel.attacker_pool.is_empty() {
            // Attacker wiped out: defender keeps building with remaining garrison.
            let remaining = duel.defender_pool.clone();
            let b = &mut world.economy.buildings[ti];
            b.set_garrison(remaining);
            duel.resolved = true;
            duel.outcome = Some(DuelOutcome::DefenderWon);
            world.military.stats.duels_resolved += 1;
            world.military.duels.push(duel);
            continue;
        }
        // Attacker won: military buildings are captured, HQ and non-military (or
        // undefended) structures burn down to smoking ruins.
        if target_kind.is_military() {
            let attacker_pool = duel.attacker_pool.clone();
            let b = &mut world.economy.buildings[ti];
            b.player = duel.attacker;
            b.set_garrison(attacker_pool);
            b.gold_supply = true;
            duel.resolved = true;
            duel.outcome = Some(DuelOutcome::AttackerWonCapture);
            world.military.stats.buildings_captured += 1;
        } else {
            if let Some(ruin) = raze_building(world, ti) {
                world.military.ruins.push(ruin);
            }
            if target_kind == BuildingKind::Headquarters {
                let di = defender as usize;
                if world.military.defeated.len() > di {
                    world.military.defeated[di] = true;
                }
            }
            duel.resolved = true;
            duel.outcome = Some(DuelOutcome::AttackerWonRazed);
            world.military.stats.buildings_razed += 1;
        }
        world.military.stats.duels_resolved += 1;
        recompute_territory(world);
        prune_cut_off(world, defender);
        world.military.duels.push(duel);
    }
}

fn step_catapult_shots(world: &mut SimWorld) {
    let shots = std::mem::take(&mut world.military.shots);
    let mut flying = Vec::new();
    let mut impacts = Vec::new();
    for mut shot in shots {
        if shot.ticks_left > 0 {
            shot.ticks_left -= 1;
        }
        if shot.ticks_left == 0 {
            impacts.push(shot);
        } else {
            flying.push(shot);
        }
    }
    world.military.shots = flying;
    for shot in impacts {
        if shot.will_hit {
            world.military.stats.catapult_hits += 1;
            if let Some(ti) = world
                .economy
                .buildings
                .iter()
                .position(|b| b.id == shot.target_building)
            {
                let b = &mut world.economy.buildings[ti];
                if b.soldiers > 0 || !b.garrison.is_empty() {
                    if !b.garrison.is_empty() {
                        b.garrison.pop();
                        b.soldiers = b.garrison.len() as u8;
                    } else {
                        b.soldiers = b.soldiers.saturating_sub(1);
                    }
                } else {
                    let defender = b.player;
                    let is_hq = b.kind == BuildingKind::Headquarters;
                    if let Some(ruin) = raze_building(world, ti) {
                        world.military.ruins.push(ruin);
                    }
                    world.military.stats.buildings_razed += 1;
                    if is_hq && world.military.defeated.len() > defender as usize {
                        world.military.defeated[defender as usize] = true;
                    }
                    recompute_territory(world);
                }
            }
        } else {
            world.military.stats.catapult_misses += 1;
        }
    }
}

fn update_visibility(world: &mut SimWorld) {
    let w = world.width;
    let h = world.height;
    let count = (w as usize) * (h as usize);
    let players = world.economy.players.len();
    world.military.ensure_players(players, w, h);

    for p in 0..players {
        let mut active = vec![false; count];
        let reveal_center = |center: HexNode, radius: i32, active: &mut Vec<bool>| {
            let cx = center.x as i32;
            let cy = center.y as i32;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let nx = (cx + dx).rem_euclid(w as i32) as u16;
                    let ny = (cy + dy).rem_euclid(h as i32) as u16;
                    let node = HexNode::new(nx, ny);
                    if torus_distance(center, node, w, h) <= radius * 2 {
                        active[node.index(w)] = true;
                    }
                }
            }
        };
        for b in &world.economy.buildings {
            if b.player == p as u8 {
                let radius = if b.kind == BuildingKind::Headquarters
                    || b.kind.is_military()
                    || b.kind == BuildingKind::ScoutTower
                {
                    VISION_RADIUS_BUILDING + 1
                } else {
                    VISION_RADIUS_BUILDING
                };
                reveal_center(b.node, radius, &mut active);
            }
        }
        for a in &world.outdoor.agents {
            if a.player == p as u8 {
                reveal_center(a.current, VISION_RADIUS_SCOUT, &mut active);
            }
        }
        if let Some(territory) = world.territory_owner.get(..count) {
            for (idx, owner) in territory.iter().enumerate() {
                if *owner == Some(p as u8) {
                    active[idx] = true;
                }
            }
        }
        let memories: Vec<(u32, RememberedBuilding)> = world
            .economy
            .buildings
            .iter()
            .map(|b| {
                (
                    b.id,
                    RememberedBuilding {
                        id: b.id,
                        node: b.node,
                        kind: b.kind,
                        owner: b.player,
                        built: b.built,
                        soldiers: b.soldiers,
                        ranks: b.garrison.clone(),
                        last_seen_tick: world.tick,
                    },
                )
            })
            .collect();
        let view = &mut world.military.views[p];
        for (idx, &is_active) in active.iter().enumerate() {
            if is_active {
                view.levels[idx] = 2;
            } else if view.levels[idx] == 2 {
                view.levels[idx] = 1;
            }
        }
        let active_ids: Vec<u32> = memories
            .iter()
            .filter(|(_, mem)| mem.owner != p as u8 && view.levels[mem.node.index(w)] == 2)
            .map(|(id, _)| *id)
            .collect();
        // Actively visible enemy buildings refresh the last-known snapshot.
        for (id, mem) in &memories {
            if mem.owner != p as u8 && view.levels[mem.node.index(w)] == 2 {
                view.remembered.insert(*id, mem.clone());
            }
        }
        // If an active area now shows no building, drop its ghost; buildings in
        // explored fog keep their frozen last-known snapshot.
        view.remembered.retain(|id, mem| {
            let lvl = view.levels[mem.node.index(w)];
            lvl != 2 || mem.owner == p as u8 || active_ids.contains(id)
        });
        // A destroyed enemy building is only forgotten while its site is active.
        let active_positions: Vec<HexNode> = (0..count)
            .filter(|&i| view.levels[i] == 2)
            .map(|i| HexNode::new((i % w as usize) as u16, (i / w as usize) as u16))
            .collect();
        let live_ids: Vec<u32> = world.economy.buildings.iter().map(|b| b.id).collect();
        let active_set: std::collections::BTreeSet<(u16, u16)> =
            active_positions.iter().map(|n| (n.x, n.y)).collect();
        view.remembered.retain(|id, mem| {
            if active_set.contains(&(mem.node.x, mem.node.y)) {
                live_ids.contains(id)
            } else {
                true
            }
        });
    }
}

/// Advances the military subsystem by one 20 Hz tick.
pub fn step_military_tick(world: &mut SimWorld) {
    if world.military.is_empty() {
        return;
    }
    let w = world.width;
    let h = world.height;
    let players = world.economy.players.len().max(world.hq_nodes.len());
    world.military.ensure_players(players, w, h);
    world.military.tick_counter = world.military.tick_counter.wrapping_add(1);

    step_gold_promotions(world);
    step_duels(world);
    step_catapult_shots(world);

    // Ruin smoke decay
    for r in &mut world.military.ruins {
        if r.smoke_ticks_left > 0 {
            r.smoke_ticks_left -= 1;
        }
    }
    world
        .military
        .ruins
        .retain(|r| r.smoke_ticks_left > 0 || r.was_headquarters);

    recompute_territory(world);
    update_visibility(world);
}

/// Launches a 1-vs-1 flag duel against an enemy building using the attacker's
/// best available garrison stack from their military buildings.
pub fn launch_attack(
    world: &mut SimWorld,
    attacker: u8,
    target_building_id: u32,
) -> Result<u32, &'static str> {
    let target_idx = world
        .economy
        .buildings
        .iter()
        .position(|b| b.id == target_building_id)
        .ok_or("target building not found")?;
    let (defender, target_node, defender_pool) = {
        let target = &world.economy.buildings[target_idx];
        if target.player == attacker {
            return Err("cannot attack own building");
        }
        if !target.built {
            return Err("target not built");
        }
        (target.player, target.node, target.garrison.clone())
    };
    let flag_node = step_toroidal(target_node, HexDir::SouthEast, world.width, world.height);
    let mut attacker_pool = Vec::new();
    if let Some(src_idx) = world.economy.buildings.iter().position(|b| {
        b.player == attacker
            && b.built
            && b.kind.is_military()
            && (!b.garrison.is_empty() || b.soldiers > 0)
    }) {
        let src = &mut world.economy.buildings[src_idx];
        attacker_pool = src.take_garrison_up_to(6);
    }
    if attacker_pool.is_empty() {
        return Err("attacker has no soldiers");
    }
    let id = world.military.next_duel_id;
    world.military.next_duel_id += 1;
    world.military.duels.push(Duel::new(
        id,
        attacker,
        defender,
        target_building_id,
        flag_node,
        attacker_pool,
        defender_pool,
    ));
    world.military.stats.duels_started += 1;
    Ok(id)
}

/// Launches a duel with explicit pools (used by tests / deterministic scenarios).
pub fn launch_duel_with_pools(
    world: &mut SimWorld,
    attacker: u8,
    target_building_id: u32,
    attacker_pool: Vec<u8>,
    defender_pool: Vec<u8>,
) -> Result<u32, &'static str> {
    let target_idx = world
        .economy
        .buildings
        .iter()
        .position(|b| b.id == target_building_id)
        .ok_or("target building not found")?;
    let target = &world.economy.buildings[target_idx];
    let defender = target.player;
    let flag_node = step_toroidal(target.node, HexDir::SouthEast, world.width, world.height);
    if let Some(b) = world.economy.buildings.get_mut(target_idx) {
        b.set_garrison(defender_pool.clone());
    }
    let id = world.military.next_duel_id;
    world.military.next_duel_id += 1;
    world.military.duels.push(Duel::new(
        id,
        attacker,
        defender,
        target_building_id,
        flag_node,
        attacker_pool,
        defender_pool,
    ));
    world.military.stats.duels_started += 1;
    Ok(id)
}

/// Fires a catapult at an enemy military building within range, consuming one
/// loaded stone ammunition unit and creating a deterministic ballistic shot.
pub fn fire_catapult(
    world: &mut SimWorld,
    catapult_id: u32,
    target_building_id: u32,
) -> Result<u32, &'static str> {
    let cat_idx = world
        .economy
        .buildings
        .iter()
        .position(|b| b.id == catapult_id && b.kind == BuildingKind::Catapult)
        .ok_or("catapult not found")?;
    let (owner, from, ammo) = {
        let c = &world.economy.buildings[cat_idx];
        (c.player, c.node, c.ammo)
    };
    if ammo == 0 {
        return Err("catapult has no stones");
    }
    let target_idx = world
        .economy
        .buildings
        .iter()
        .position(|b| b.id == target_building_id)
        .ok_or("target building not found")?;
    let target = &world.economy.buildings[target_idx];
    if target.player == owner {
        return Err("cannot fire at own building");
    }
    if !target.built {
        return Err("target not built");
    }
    let to = target.node;
    if torus_distance(from, to, world.width, world.height) > CATAPULT_RANGE_EDGES * 2 {
        return Err("target out of catapult range");
    }
    world.economy.buildings[cat_idx].ammo -= 1;
    let flights = world.military.shots_fired;
    let will_hit =
        ((owner as u32 * 31 + target_building_id * 17 + flights * 29) % 100) < CATAPULT_HIT_PERCENT;
    let id = world.military.next_shot_id;
    world.military.next_shot_id += 1;
    world.military.shots_fired += 1;
    world.military.stats.catapult_shots += 1;
    let dist = torus_distance(from, to, world.width, world.height).max(2) as u32;
    let total_ticks = (dist * 3).clamp(30, 180);
    world.military.shots.push(CatapultShot {
        id,
        owner,
        from,
        to,
        target_building: target_building_id,
        total_ticks,
        ticks_left: total_ticks,
        will_hit,
    });
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliders_clamp_values() {
        let mut s = MilitarySliders::default();
        s.set_ratio(0, 200);
        s.set_ratio(1, 10);
        s.set_ratio(3, 99);
        assert_eq!(s.defense_ratio, 100);
        assert_eq!(s.attack_strength, 10);
        assert_eq!(s.occupation_border_front, 99);
        assert_eq!(SOLDIER_RANKS_DE.len(), 5);
    }
}
