//! Maritime logistics, coastal harbors, shipyard fleets, overseas trade routes
//! and the full expedition/colony system (#67).

use crate::building::BuildingKind;
use crate::hash::CanonicalHasher;
use crate::hex::{HexDir, HexNode, step_toroidal};
use crate::military::recompute_territory;
use crate::ware::{Profession, Ware};
use crate::world::SimWorld;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const HARBOR_COLONY_BOARDS: u16 = 4;
pub const HARBOR_COLONY_GRANITE: u16 = 6;
pub const SHIP_TRANSPORT_CAPACITY: usize = 12;
pub const ROWBOAT_CAPACITY: usize = 4;
pub const SHIP_SPEED_PERMILLE: u16 = 250;
pub const TRADE_DISPATCH_INTERVAL: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ShipKind {
    Rowboat = 0,
    TransportShip = 1,
}

impl ShipKind {
    pub const fn name_de(self) -> &'static str {
        match self {
            ShipKind::Rowboat => "Ruderboot",
            ShipKind::TransportShip => "Transportschiff",
        }
    }

    pub const fn capacity(self) -> usize {
        match self {
            ShipKind::Rowboat => ROWBOAT_CAPACITY,
            ShipKind::TransportShip => SHIP_TRANSPORT_CAPACITY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaritimeCargo {
    Ware(Ware),
    Profession(Profession),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShipPurpose {
    Idle,
    Trade { from_harbor: u32, to_harbor: u32 },
    Expedition { expedition_id: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ship {
    pub id: u32,
    pub owner: u8,
    pub kind: ShipKind,
    pub at: HexNode,
    pub next: HexNode,
    pub heading: HexDir,
    pub progress_permille: u16,
    pub docked_harbor: Option<u32>,
    pub route: Vec<HexNode>,
    pub route_index: usize,
    pub returning: bool,
    pub purpose: ShipPurpose,
    pub cargo: Vec<MaritimeCargo>,
}

impl Ship {
    pub fn is_moving(&self) -> bool {
        !self.route.is_empty() && self.route_index + 1 < self.route.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpeditionState {
    Collecting,
    WaitingForShip,
    Ready,
    Sailing,
    Returning,
    Completed,
    Aborted,
}

impl ExpeditionState {
    pub const fn name_de(self) -> &'static str {
        match self {
            ExpeditionState::Collecting => "Sammelt",
            ExpeditionState::WaitingForShip => "Wartet auf Schiff",
            ExpeditionState::Ready => "Segelbereit",
            ExpeditionState::Sailing => "Segelt",
            ExpeditionState::Returning => "Rückkehr",
            ExpeditionState::Completed => "Abgeschlossen",
            ExpeditionState::Aborted => "Abgebrochen",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expedition {
    pub id: u32,
    pub player: u8,
    pub harbor_id: u32,
    pub origin_sea: HexNode,
    pub state: ExpeditionState,
    pub boards: u8,
    pub granite: u8,
    pub builder: bool,
    pub ship_id: Option<u32>,
    pub colony_harbor_id: Option<u32>,
    pub heading: Option<HexDir>,
    pub ticks: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpeditionCommand {
    Sail(HexDir),
    Return,
    FoundColony,
    Abort,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MaritimeStats {
    pub ships_built: u32,
    pub rowboats_built: u32,
    pub trade_voyages: u32,
    pub wares_delivered: u32,
    pub professions_delivered: u32,
    pub expeditions_started: u32,
    pub colonies_founded: u32,
    pub expeditions_returned: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaritimeState {
    pub width: u16,
    pub height: u16,
    pub initialized: bool,
    pub ships: Vec<Ship>,
    pub expeditions: Vec<Expedition>,
    pub next_ship_id: u32,
    pub next_expedition_id: u32,
    pub tick_counter: u64,
    pub stats: MaritimeStats,
}

impl MaritimeState {
    pub fn new_for_world(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            initialized: true,
            ships: Vec::new(),
            expeditions: Vec::new(),
            next_ship_id: 1,
            next_expedition_id: 1,
            tick_counter: 0,
            stats: MaritimeStats::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.initialized
            && self.ships.is_empty()
            && self.expeditions.is_empty()
            && self.tick_counter == 0
    }

    /// Adds a docked ship directly (also used when a shipyard launches a new hull).
    pub fn add_ship(
        &mut self,
        owner: u8,
        kind: ShipKind,
        at: HexNode,
        docked_harbor: Option<u32>,
    ) -> u32 {
        let id = self.next_ship_id;
        self.next_ship_id += 1;
        self.ships.push(Ship {
            id,
            owner,
            kind,
            at,
            next: at,
            heading: HexDir::East,
            progress_permille: 0,
            docked_harbor,
            route: Vec::new(),
            route_index: 0,
            returning: false,
            purpose: ShipPurpose::Idle,
            cargo: Vec::new(),
        });
        if kind == ShipKind::Rowboat {
            self.stats.rowboats_built += 1;
        }
        self.stats.ships_built += 1;
        id
    }

    pub fn ship(&self, id: u32) -> Option<&Ship> {
        self.ships.iter().find(|s| s.id == id)
    }

    pub fn expedition(&self, id: u32) -> Option<&Expedition> {
        self.expeditions.iter().find(|e| e.id == id)
    }

    pub fn hash_into(&self, h: &mut CanonicalHasher) {
        h.write_u16(self.width);
        h.write_u16(self.height);
        h.write_bool(self.initialized);
        h.write_u32(self.ships.len() as u32);
        for s in &self.ships {
            h.write_u32(s.id);
            h.write_u8(s.owner);
            h.write_u8(s.kind as u8);
            h.write_u16(s.at.x);
            h.write_u16(s.at.y);
            h.write_u16(s.next.x);
            h.write_u16(s.next.y);
            h.write_u8(s.heading as u8);
            h.write_u16(s.progress_permille);
            h.write_u32(s.docked_harbor.unwrap_or(0));
            h.write_u32(s.route.len() as u32);
            h.write_u32(s.route_index as u32);
            h.write_bool(s.returning);
            match s.purpose {
                ShipPurpose::Idle => h.write_u8(0),
                ShipPurpose::Trade {
                    from_harbor,
                    to_harbor,
                } => {
                    h.write_u8(1);
                    h.write_u32(from_harbor);
                    h.write_u32(to_harbor);
                }
                ShipPurpose::Expedition { expedition_id } => {
                    h.write_u8(2);
                    h.write_u32(expedition_id);
                }
            }
            h.write_u32(s.cargo.len() as u32);
            for c in &s.cargo {
                match c {
                    MaritimeCargo::Ware(w) => {
                        h.write_u8(0);
                        h.write_u8(*w as u8);
                    }
                    MaritimeCargo::Profession(p) => {
                        h.write_u8(1);
                        h.write_u8(*p as u8);
                    }
                }
            }
        }
        h.write_u32(self.expeditions.len() as u32);
        for e in &self.expeditions {
            h.write_u32(e.id);
            h.write_u8(e.player);
            h.write_u32(e.harbor_id);
            h.write_u16(e.origin_sea.x);
            h.write_u16(e.origin_sea.y);
            h.write_u8(e.state as u8);
            h.write_u8(e.boards);
            h.write_u8(e.granite);
            h.write_bool(e.builder);
            h.write_u32(e.ship_id.unwrap_or(0));
            h.write_u32(e.colony_harbor_id.unwrap_or(0));
            match e.heading {
                Some(d) => {
                    h.write_bool(true);
                    h.write_u8(d as u8);
                }
                None => h.write_bool(false),
            }
            h.write_u32(e.ticks);
        }
        h.write_u32(self.next_ship_id);
        h.write_u32(self.next_expedition_id);
        h.write_u64(self.tick_counter);
        let st = &self.stats;
        h.write_u32(st.ships_built);
        h.write_u32(st.rowboats_built);
        h.write_u32(st.trade_voyages);
        h.write_u32(st.wares_delivered);
        h.write_u32(st.professions_delivered);
        h.write_u32(st.expeditions_started);
        h.write_u32(st.colonies_founded);
        h.write_u32(st.expeditions_returned);
    }
}

pub fn is_sea_node(world: &SimWorld, node: HexNode) -> bool {
    if node.x >= world.width || node.y >= world.height {
        return false;
    }
    let idx = node.index(world.width);
    world.heights[idx] <= 1 || world.tri_up[idx].is_water() || world.tri_down[idx].is_water()
}

/// Adjacent sea node used as a harbor's dock (prefers SouthEast/East directions).
pub fn harbor_sea_node(world: &SimWorld, harbor_node: HexNode) -> Option<HexNode> {
    for ring in 1..=2 {
        for dir in HexDir::ALL {
            let mut n = harbor_node;
            for _ in 0..ring {
                n = step_toroidal(n, dir, world.width, world.height);
            }
            if is_sea_node(world, n) {
                return Some(n);
            }
        }
    }
    None
}

/// Deterministic BFS sea route over water nodes between two coastal dock nodes.
pub fn find_sea_route(world: &SimWorld, from: HexNode, to: HexNode) -> Option<Vec<HexNode>> {
    if !is_sea_node(world, from) || !is_sea_node(world, to) {
        return None;
    }
    if from == to {
        return Some(vec![from]);
    }
    let w = world.width;
    let h = world.height;
    let count = (w as usize) * (h as usize);
    let mut visited = vec![false; count];
    let mut parent: Vec<Option<HexNode>> = vec![None; count];
    let mut queue = VecDeque::new();
    let start_idx = from.index(w);
    visited[start_idx] = true;
    queue.push_back(from);
    while let Some(cur) = queue.pop_front() {
        if cur == to {
            let mut path = vec![to];
            let mut node = to;
            while node != from {
                let p = parent[node.index(w)]?;
                path.push(p);
                node = p;
            }
            path.reverse();
            return Some(path);
        }
        for dir in HexDir::ALL {
            let nb = step_toroidal(cur, dir, w, h);
            let idx = nb.index(w);
            if visited[idx] || !is_sea_node(world, nb) {
                continue;
            }
            visited[idx] = true;
            parent[idx] = Some(cur);
            queue.push_back(nb);
        }
    }
    None
}

fn find_harbor(world: &SimWorld, harbor_id: u32) -> Option<&crate::economy::Building> {
    world
        .economy
        .buildings
        .iter()
        .find(|b| b.id == harbor_id && b.kind == BuildingKind::Harbor && b.built)
}

fn harbor_list(world: &SimWorld, player: u8) -> Vec<u32> {
    world
        .economy
        .buildings
        .iter()
        .filter(|b| b.player == player && b.kind == BuildingKind::Harbor && b.built)
        .map(|b| b.id)
        .collect()
}

fn storage_has_ware(world: &SimWorld, building_id: u32, ware: Ware, n: u16) -> bool {
    world
        .economy
        .building(building_id)
        .and_then(|b| b.storage.as_ref())
        .map(|s| s.wares[ware.index()] >= n)
        .unwrap_or(false)
}

fn take_ware_from_storage(world: &mut SimWorld, building_id: u32, ware: Ware, n: u16) -> bool {
    let Some(b) = world.economy.building_mut(building_id) else {
        return false;
    };
    let Some(st) = b.storage.as_mut() else {
        return false;
    };
    if st.wares[ware.index()] < n {
        return false;
    }
    st.wares[ware.index()] -= n;
    true
}

fn add_ware_to_storage(world: &mut SimWorld, building_id: u32, ware: Ware, n: u16) {
    if let Some(b) = world.economy.building_mut(building_id)
        && let Some(st) = b.storage.as_mut()
    {
        st.wares[ware.index()] = st.wares[ware.index()].saturating_add(n);
    }
}

fn take_profession_from_storage(world: &mut SimWorld, building_id: u32, p: Profession) -> bool {
    let Some(b) = world.economy.building_mut(building_id) else {
        return false;
    };
    let Some(st) = b.storage.as_mut() else {
        return false;
    };
    if st.professions[p.index()] == 0 {
        return false;
    }
    st.professions[p.index()] -= 1;
    true
}

fn add_profession_to_storage(world: &mut SimWorld, building_id: u32, p: Profession) {
    if let Some(b) = world.economy.building_mut(building_id)
        && let Some(st) = b.storage.as_mut()
    {
        st.professions[p.index()] = st.professions[p.index()].saturating_add(1);
    }
}

/// Starts collecting 1 builder + 4 boards + 6 granite at `harbor_id` and
/// embarking them onto a free transport ship.
pub fn start_expedition(world: &mut SimWorld, harbor_id: u32) -> Result<u32, &'static str> {
    let harbor = find_harbor(world, harbor_id).ok_or("harbor not found")?;
    let player = harbor.player;
    let harbor_node = harbor.node;
    if world.maritime.expeditions.iter().any(|e| {
        e.harbor_id == harbor_id
            && !matches!(
                e.state,
                ExpeditionState::Completed | ExpeditionState::Aborted
            )
    }) {
        return Err("expedition already active at harbor");
    }
    let origin_sea = harbor_sea_node(world, harbor_node).ok_or("harbor has no sea access")?;
    let id = world.maritime.next_expedition_id;
    world.maritime.next_expedition_id += 1;
    world.maritime.expeditions.push(Expedition {
        id,
        player,
        harbor_id,
        origin_sea,
        state: ExpeditionState::Collecting,
        boards: 0,
        granite: 0,
        builder: false,
        ship_id: None,
        colony_harbor_id: None,
        heading: None,
        ticks: 0,
    });
    Ok(id)
}

fn is_unclaimed_harbor_spot(world: &SimWorld, node: HexNode) -> bool {
    if node.x >= world.width || node.y >= world.height {
        return false;
    }
    let idx = node.index(world.width);
    world.harbor_spots[idx] && !world.economy.has_building_at(node)
}

fn unload_cargo_to_harbor(world: &mut SimWorld, harbor_id: u32, cargo: Vec<MaritimeCargo>) {
    for c in cargo {
        match c {
            MaritimeCargo::Ware(w) => add_ware_to_storage(world, harbor_id, w, 1),
            MaritimeCargo::Profession(p) => add_profession_to_storage(world, harbor_id, p),
        }
    }
}

/// Issues a free-direction / return / found-colony / abort command to an expedition.
pub fn command_expedition(
    world: &mut SimWorld,
    expedition_id: u32,
    cmd: ExpeditionCommand,
) -> Result<(), &'static str> {
    let exp_idx = world
        .maritime
        .expeditions
        .iter()
        .position(|e| e.id == expedition_id)
        .ok_or("expedition not found")?;
    let (state, harbor_id, origin_sea, ship_id) = {
        let e = &world.maritime.expeditions[exp_idx];
        (e.state, e.harbor_id, e.origin_sea, e.ship_id)
    };
    if matches!(state, ExpeditionState::Completed | ExpeditionState::Aborted) {
        return Err("expedition already finished");
    }
    match cmd {
        ExpeditionCommand::Abort => {
            if matches!(
                state,
                ExpeditionState::Collecting
                    | ExpeditionState::WaitingForShip
                    | ExpeditionState::Ready
            ) {
                let ship_id = world.maritime.expeditions[exp_idx].ship_id;
                let mut returned_from_ship = false;
                if let Some(sid) = ship_id
                    && let Some(si) = world.maritime.ships.iter().position(|s| s.id == sid)
                {
                    let cargo = std::mem::take(&mut world.maritime.ships[si].cargo);
                    unload_cargo_to_harbor(world, harbor_id, cargo);
                    world.maritime.ships[si].purpose = ShipPurpose::Idle;
                    world.maritime.ships[si].docked_harbor = Some(harbor_id);
                    let s = &mut world.maritime.ships[si];
                    s.at = origin_sea;
                    s.next = origin_sea;
                    s.progress_permille = 0;
                    s.route.clear();
                    s.route_index = 0;
                    returned_from_ship = true;
                }
                if !returned_from_ship {
                    // Still collecting: return resources from the expedition buffer.
                    let (b, g, builder) = {
                        let e = &world.maritime.expeditions[exp_idx];
                        (e.boards, e.granite, e.builder)
                    };
                    if b > 0 {
                        add_ware_to_storage(world, harbor_id, Ware::Boards, b as u16);
                    }
                    if g > 0 {
                        add_ware_to_storage(world, harbor_id, Ware::Granite, g as u16);
                    }
                    if builder {
                        add_profession_to_storage(world, harbor_id, Profession::Builder);
                    }
                }
                let e = &mut world.maritime.expeditions[exp_idx];
                e.boards = 0;
                e.granite = 0;
                e.builder = false;
                e.state = ExpeditionState::Aborted;
                return Ok(());
            }
            // Sailing/returning: treat abort as return to origin.
            command_expedition(world, expedition_id, ExpeditionCommand::Return)
        }
        ExpeditionCommand::Return => {
            let Some(sid) = ship_id else {
                return Err("expedition has no ship");
            };
            let si = world
                .maritime
                .ships
                .iter()
                .position(|s| s.id == sid)
                .ok_or("ship not found")?;
            let ship_at = world.maritime.ships[si].at;
            let route = find_sea_route(world, ship_at, origin_sea).ok_or("no sea route home")?;
            let s = &mut world.maritime.ships[si];
            s.route = route;
            s.route_index = 0;
            s.returning = true;
            s.purpose = ShipPurpose::Expedition { expedition_id };
            s.docked_harbor = None;
            if s.route.len() >= 2 {
                s.at = s.route[0];
                s.next = s.route[1];
                s.progress_permille = 0;
            }
            let e = &mut world.maritime.expeditions[exp_idx];
            e.state = ExpeditionState::Returning;
            Ok(())
        }
        ExpeditionCommand::Sail(dir) => {
            let Some(sid) = ship_id else {
                return Err("expedition has no ship");
            };
            let si = world
                .maritime
                .ships
                .iter()
                .position(|s| s.id == sid)
                .ok_or("ship not found")?;
            let at = world.maritime.ships[si].at;
            let candidate = step_toroidal(at, dir, world.width, world.height);
            let next = if is_sea_node(world, candidate) {
                candidate
            } else {
                at
            };
            let s = &mut world.maritime.ships[si];
            s.heading = dir;
            s.purpose = ShipPurpose::Expedition { expedition_id };
            s.docked_harbor = None;
            s.route.clear();
            s.route_index = 0;
            s.returning = false;
            s.progress_permille = 0;
            s.next = next;
            let e = &mut world.maritime.expeditions[exp_idx];
            e.state = ExpeditionState::Sailing;
            e.heading = Some(dir);
            Ok(())
        }
        ExpeditionCommand::FoundColony => {
            let Some(sid) = ship_id else {
                return Err("expedition has no ship");
            };
            let si = world
                .maritime
                .ships
                .iter()
                .position(|s| s.id == sid)
                .ok_or("ship not found")?;
            if !matches!(state, ExpeditionState::Ready | ExpeditionState::Sailing) {
                return Err("expedition is not ready to found a colony");
            }
            let ship_at = world.maritime.ships[si].at;
            let w = world.width;
            let h = world.height;
            let mut target = None;
            if is_unclaimed_harbor_spot(world, ship_at) {
                target = Some(ship_at);
            } else {
                for dir in HexDir::ALL {
                    let nb = step_toroidal(ship_at, dir, w, h);
                    if is_unclaimed_harbor_spot(world, nb) {
                        target = Some(nb);
                        break;
                    }
                }
            }
            let spot = target.ok_or("no free harbor spot adjacent to ship")?;
            // Verify cargo still full (1 builder, 4 boards, 6 granite).
            let (has_cargo, player) = {
                let s = &world.maritime.ships[si];
                let boards = s
                    .cargo
                    .iter()
                    .filter(|c| matches!(c, MaritimeCargo::Ware(Ware::Boards)))
                    .count();
                let granite = s
                    .cargo
                    .iter()
                    .filter(|c| matches!(c, MaritimeCargo::Ware(Ware::Granite)))
                    .count();
                let builder = s
                    .cargo
                    .iter()
                    .any(|c| matches!(c, MaritimeCargo::Profession(Profession::Builder)));
                (
                    boards == HARBOR_COLONY_BOARDS as usize
                        && granite == HARBOR_COLONY_GRANITE as usize
                        && builder,
                    s.owner,
                )
            };
            if !has_cargo {
                return Err("expedition cargo incomplete");
            }
            if world.economy.player(player).is_none() {
                return Err("unknown player");
            }
            // Consume the expedition cargo and build the new harbor colony.
            world.maritime.ships[si].cargo.clear();
            let new_harbor_id =
                world
                    .economy
                    .spawn_building(player, BuildingKind::Harbor, spot, true, None);
            world.harbor_spots[spot.index(w)] = true;
            recompute_territory(world);
            let new_sea = harbor_sea_node(world, spot).unwrap_or(ship_at);
            {
                let s = &mut world.maritime.ships[si];
                s.at = new_sea;
                s.next = new_sea;
                s.progress_permille = 0;
                s.route.clear();
                s.route_index = 0;
                s.returning = false;
                s.purpose = ShipPurpose::Idle;
                s.docked_harbor = Some(new_harbor_id);
            }
            let e = &mut world.maritime.expeditions[exp_idx];
            e.state = ExpeditionState::Completed;
            e.colony_harbor_id = Some(new_harbor_id);
            e.boards = 0;
            e.granite = 0;
            e.builder = false;
            world.maritime.stats.colonies_founded += 1;
            Ok(())
        }
    }
}

fn advance_ship_along_route(ship: &mut Ship) -> bool {
    if ship.route.len() < 2 || ship.route_index + 1 >= ship.route.len() {
        return true;
    }
    ship.progress_permille = ship.progress_permille.saturating_add(SHIP_SPEED_PERMILLE);
    if ship.progress_permille >= 1000 {
        ship.progress_permille -= 1000;
        ship.route_index += 1;
        ship.at = ship.route[ship.route_index];
        if ship.route_index + 1 < ship.route.len() {
            ship.next = ship.route[ship.route_index + 1];
        } else {
            ship.next = ship.at;
            return true;
        }
    } else {
        ship.at = ship.route[ship.route_index];
        ship.next = ship.route[ship.route_index + 1];
    }
    false
}

fn step_ships(world: &mut SimWorld, state: &mut MaritimeState) {
    let w = world.width;
    let h = world.height;
    let ship_count = state.ships.len();
    let mut trade_arrivals: Vec<(usize, u32, u32)> = Vec::new();
    let mut expedition_arrivals: Vec<(usize, u32)> = Vec::new();
    for si in 0..ship_count {
        let purpose = state.ships[si].purpose;
        match purpose {
            ShipPurpose::Trade {
                from_harbor,
                to_harbor,
            } => {
                let arrived = advance_ship_along_route(&mut state.ships[si]);
                if arrived {
                    if !state.ships[si].returning {
                        trade_arrivals.push((si, from_harbor, to_harbor));
                    } else {
                        let s = &mut state.ships[si];
                        s.returning = false;
                        s.purpose = ShipPurpose::Idle;
                        s.docked_harbor = Some(from_harbor);
                        s.route.clear();
                        s.route_index = 0;
                        s.progress_permille = 0;
                        let at = s.at;
                        s.next = at;
                    }
                }
            }
            ShipPurpose::Expedition { expedition_id } => {
                let exp_state = state
                    .expeditions
                    .iter()
                    .find(|e| e.id == expedition_id)
                    .map(|e| e.state);
                match exp_state {
                    Some(ExpeditionState::Returning) => {
                        let arrived = advance_ship_along_route(&mut state.ships[si]);
                        if arrived {
                            expedition_arrivals.push((si, expedition_id));
                        }
                    }
                    Some(ExpeditionState::Sailing) | Some(ExpeditionState::Ready) => {
                        // Free directional sailing along water: one edge per 4 ticks.
                        let heading = state.ships[si].heading;
                        let at = state.ships[si].at;
                        if state.ships[si].next == at && state.ships[si].progress_permille == 0 {
                            let cand = step_toroidal(at, heading, w, h);
                            if is_sea_node(world, cand) {
                                state.ships[si].next = cand;
                            }
                        }
                        if state.ships[si].next != at {
                            state.ships[si].progress_permille = state.ships[si]
                                .progress_permille
                                .saturating_add(SHIP_SPEED_PERMILLE);
                            if state.ships[si].progress_permille >= 1000 {
                                state.ships[si].progress_permille -= 1000;
                                state.ships[si].at = state.ships[si].next;
                                let at_new = state.ships[si].at;
                                let cand = step_toroidal(at_new, heading, w, h);
                                state.ships[si].next = if is_sea_node(world, cand) {
                                    cand
                                } else {
                                    at_new
                                };
                            }
                        }
                    }
                    _ => {}
                }
            }
            ShipPurpose::Idle => {}
        }
    }
    // Unload arriving trade ships and send them home.
    for (si, _from, to) in trade_arrivals {
        let cargo = std::mem::take(&mut state.ships[si].cargo);
        for c in cargo {
            match c {
                MaritimeCargo::Ware(w) => {
                    add_ware_to_storage(world, to, w, 1);
                    state.stats.wares_delivered += 1;
                }
                MaritimeCargo::Profession(p) => {
                    add_profession_to_storage(world, to, p);
                    state.stats.professions_delivered += 1;
                }
            }
        }
        let s = &mut state.ships[si];
        s.route.reverse();
        s.route_index = 0;
        s.returning = true;
        s.progress_permille = 0;
        if s.route.len() >= 2 {
            s.at = s.route[0];
            s.next = s.route[1];
        } else {
            s.next = s.at;
        }
    }
    // Returning expedition ships dock at their origin harbor and unload non-consumed cargo.
    for (si, expedition_id) in expedition_arrivals {
        let harbor_id = state
            .expeditions
            .iter()
            .find(|e| e.id == expedition_id)
            .map(|e| e.harbor_id);
        if let Some(hid) = harbor_id {
            let cargo = std::mem::take(&mut state.ships[si].cargo);
            unload_cargo_to_harbor(world, hid, cargo);
            let s = &mut state.ships[si];
            s.purpose = ShipPurpose::Idle;
            s.docked_harbor = Some(hid);
            s.route.clear();
            s.route_index = 0;
            s.returning = false;
            s.progress_permille = 0;
            s.next = s.at;
            if let Some(e) = state.expeditions.iter_mut().find(|e| e.id == expedition_id) {
                e.state = ExpeditionState::Aborted;
                e.boards = 0;
                e.granite = 0;
                e.builder = false;
            }
            state.stats.expeditions_returned += 1;
        }
    }
}

fn step_expeditions(world: &mut SimWorld, state: &mut MaritimeState) {
    let exp_count = state.expeditions.len();
    for ei in 0..exp_count {
        let id = state.expeditions[ei].id;
        let harbor_id = state.expeditions[ei].harbor_id;
        state.expeditions[ei].ticks += 1;
        match state.expeditions[ei].state {
            ExpeditionState::Collecting => {
                // Collect one builder, 4 boards and 6 granite from the harbor warehouse.
                if !state.expeditions[ei].builder
                    && take_profession_from_storage(world, harbor_id, Profession::Builder)
                {
                    state.expeditions[ei].builder = true;
                }
                if state.expeditions[ei].boards < HARBOR_COLONY_BOARDS as u8
                    && take_ware_from_storage(world, harbor_id, Ware::Boards, 1)
                {
                    state.expeditions[ei].boards += 1;
                }
                if state.expeditions[ei].granite < HARBOR_COLONY_GRANITE as u8
                    && take_ware_from_storage(world, harbor_id, Ware::Granite, 1)
                {
                    state.expeditions[ei].granite += 1;
                }
                if state.expeditions[ei].builder
                    && state.expeditions[ei].boards >= HARBOR_COLONY_BOARDS as u8
                    && state.expeditions[ei].granite >= HARBOR_COLONY_GRANITE as u8
                {
                    state.expeditions[ei].state = ExpeditionState::WaitingForShip;
                }
            }
            ExpeditionState::WaitingForShip => {
                let player = state.expeditions[ei].player;
                let origin_sea = state.expeditions[ei].origin_sea;
                if let Some(si) = state.ships.iter().position(|s| {
                    s.owner == player
                        && s.kind == ShipKind::TransportShip
                        && s.purpose == ShipPurpose::Idle
                        && s.route.is_empty()
                        && s.cargo.is_empty()
                        && s.docked_harbor == Some(harbor_id)
                }) {
                    let mut cargo = Vec::with_capacity(11);
                    for _ in 0..HARBOR_COLONY_BOARDS {
                        cargo.push(MaritimeCargo::Ware(Ware::Boards));
                    }
                    for _ in 0..HARBOR_COLONY_GRANITE {
                        cargo.push(MaritimeCargo::Ware(Ware::Granite));
                    }
                    cargo.push(MaritimeCargo::Profession(Profession::Builder));
                    let s = &mut state.ships[si];
                    s.cargo = cargo;
                    s.purpose = ShipPurpose::Expedition { expedition_id: id };
                    s.docked_harbor = None;
                    s.at = origin_sea;
                    s.next = origin_sea;
                    s.progress_permille = 0;
                    let ship_id = s.id;
                    let e = &mut state.expeditions[ei];
                    e.ship_id = Some(ship_id);
                    e.state = ExpeditionState::Ready;
                    state.stats.expeditions_started += 1;
                }
            }
            _ => {}
        }
    }
}

/// Launches newly produced rowboats/transport ships from warehouse stock into the fleet.
fn launch_built_ships(world: &mut SimWorld, state: &mut MaritimeState) {
    let building_ids: Vec<(u32, u8)> = world
        .economy
        .buildings
        .iter()
        .filter(|b| b.storage.is_some())
        .map(|b| (b.id, b.player))
        .collect();
    let w = world.width;
    let h = world.height;
    let mut launches: Vec<(u8, ShipKind, HexNode, Option<u32>)> = Vec::new();
    for (bid, player) in building_ids {
        for kind in [ShipKind::Rowboat, ShipKind::TransportShip] {
            let ware = match kind {
                ShipKind::Rowboat => Ware::Rowboat,
                ShipKind::TransportShip => Ware::TransportShip,
            };
            if storage_has_ware(world, bid, ware, 1) {
                let harbors = harbor_list(world, player);
                let mut chosen: Option<(HexNode, Option<u32>)> = None;
                for hid in harbors {
                    if let Some(hb) = find_harbor(world, hid)
                        && let Some(sea) = harbor_sea_node(world, hb.node)
                    {
                        chosen = Some((sea, Some(hid)));
                        break;
                    }
                }
                if chosen.is_none() {
                    // No harbor yet: launch at nearest coastal water node to this storage.
                    let origin = world
                        .economy
                        .building(bid)
                        .map(|b| b.node)
                        .unwrap_or(HexNode::new(w / 2, h / 2));
                    let mut sea = None;
                    'search: for ring in 1..=8 {
                        for dir in HexDir::ALL {
                            let mut n = origin;
                            for _ in 0..ring {
                                n = step_toroidal(n, dir, w, h);
                            }
                            if is_sea_node(world, n) {
                                sea = Some(n);
                                break 'search;
                            }
                        }
                    }
                    if let Some(sea_node) = sea {
                        chosen = Some((sea_node, None));
                    }
                }
                if let Some((sea, harbor)) = chosen
                    && take_ware_from_storage(world, bid, ware, 1)
                {
                    launches.push((player, kind, sea, harbor));
                }
            }
        }
    }
    for (owner, kind, sea, harbor) in launches {
        state.add_ship(owner, kind, sea, harbor);
    }
}

/// Automatic overseas ware & worker routing between own harbors connected by sea.
fn dispatch_trade_routes(world: &mut SimWorld, state: &mut MaritimeState) {
    let ship_count = state.ships.len();
    for si in 0..ship_count {
        let ship = &state.ships[si];
        if ship.purpose != ShipPurpose::Idle || !ship.route.is_empty() || !ship.cargo.is_empty() {
            continue;
        }
        let Some(home_harbor) = ship.docked_harbor else {
            continue;
        };
        // A harbor preparing or hosting an expedition keeps its ship and supplies reserved.
        if state.expeditions.iter().any(|e| {
            e.harbor_id == home_harbor
                && !matches!(
                    e.state,
                    ExpeditionState::Completed | ExpeditionState::Aborted
                )
        }) {
            continue;
        }
        let owner = ship.owner;
        let capacity = ship.kind.capacity();
        let ship_at = ship.at;
        let harbors = harbor_list(world, owner);
        if harbors.len() < 2 {
            continue;
        }
        let Some(home) = find_harbor(world, home_harbor) else {
            continue;
        };
        let home_sea = match harbor_sea_node(world, home.node) {
            Some(n) => n,
            None => continue,
        };
        // Try destinations with a sea route.
        for dest_id in harbors {
            if dest_id == home_harbor {
                continue;
            }
            let Some(dest) = find_harbor(world, dest_id) else {
                continue;
            };
            let Some(dest_sea) = harbor_sea_node(world, dest.node) else {
                continue;
            };
            let Some(route) = find_sea_route(world, home_sea, dest_sea) else {
                continue;
            };
            // Find a transferable ware (surplus at home, deficit at destination).
            let mut cargo: Vec<MaritimeCargo> = Vec::new();
            let mut take_actions: Vec<(bool, u8, u16)> = Vec::new(); // (is_prof, index, qty)
            {
                let home_storage = world
                    .economy
                    .building(home_harbor)
                    .and_then(|b| b.storage.as_ref());
                let dest_storage = world
                    .economy
                    .building(dest_id)
                    .and_then(|b| b.storage.as_ref());
                let (Some(hs), Some(ds)) = (home_storage, dest_storage) else {
                    continue;
                };
                for w in Ware::ALL {
                    if matches!(w, Ware::Rowboat | Ware::TransportShip | Ware::Donkey) {
                        continue;
                    }
                    let src = hs.wares[w.index()] as usize;
                    let dst = ds.wares[w.index()] as usize;
                    if src > dst && src >= 2 {
                        let amount = ((src - dst) / 2).clamp(1, capacity);
                        for _ in 0..amount {
                            cargo.push(MaritimeCargo::Ware(w));
                        }
                        take_actions.push((false, w as u8, amount as u16));
                        break;
                    }
                }
                if cargo.is_empty() {
                    for p in Profession::ALL {
                        let src = hs.professions[p.index()];
                        let dst = ds.professions[p.index()];
                        if src > dst && src >= 1 {
                            cargo.push(MaritimeCargo::Profession(p));
                            take_actions.push((true, p as u8, 1));
                            break;
                        }
                    }
                }
            }
            if cargo.is_empty() {
                continue;
            }
            // Apply pickup from the home harbor storage.
            for &(is_prof, idx, qty) in &take_actions {
                if let Some(b) = world
                    .economy
                    .buildings
                    .iter_mut()
                    .find(|b| b.id == home_harbor)
                    && let Some(st) = b.storage.as_mut()
                {
                    if is_prof {
                        let pi = idx as usize;
                        st.professions[pi] = st.professions[pi].saturating_sub(qty);
                    } else {
                        let wi = idx as usize;
                        st.wares[wi] = st.wares[wi].saturating_sub(qty);
                    }
                }
            }
            let s = &mut state.ships[si];
            s.cargo = cargo;
            s.purpose = ShipPurpose::Trade {
                from_harbor: home_harbor,
                to_harbor: dest_id,
            };
            s.route = route;
            s.route_index = 0;
            s.returning = false;
            s.docked_harbor = None;
            s.progress_permille = 0;
            let _ = ship_at;
            if s.route.len() >= 2 {
                s.at = s.route[0];
                s.next = s.route[1];
            } else {
                // Same sea node (adjacent harbors): immediate arrival next tick.
                s.at = home_sea;
                s.next = dest_sea;
            }
            state.stats.trade_voyages += 1;
            break;
        }
    }
}

/// Advances the maritime subsystem by one 20 Hz tick.
pub fn step_maritime_tick(world: &mut SimWorld) {
    if world.maritime.is_empty() {
        return;
    }
    let w = world.width;
    let h = world.height;
    let mut state = std::mem::take(&mut world.maritime);
    state.width = w;
    state.height = h;
    state.tick_counter = state.tick_counter.wrapping_add(1);

    launch_built_ships(world, &mut state);
    step_ships(world, &mut state);
    step_expeditions(world, &mut state);
    if state.tick_counter.is_multiple_of(TRADE_DISPATCH_INTERVAL) {
        dispatch_trade_routes(world, &mut state);
    }
    // Expose automatic harbor-to-harbor trade even on the first tick after setup.
    if state.tick_counter == 1 {
        dispatch_trade_routes(world, &mut state);
    }
    world.maritime = state;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ship_capacities_match_settlers_ii() {
        assert_eq!(ShipKind::TransportShip.capacity(), 12);
        assert_eq!(ShipKind::Rowboat.capacity(), 4);
        assert_eq!(HARBOR_COLONY_BOARDS, 4);
        assert_eq!(HARBOR_COLONY_GRANITE, 6);
    }
}
