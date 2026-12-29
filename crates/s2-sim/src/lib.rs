//! Deterministische, grafikunabhaengige Hauptsimulation fuer Die Siedler 2 (Rust/WASM).
//!
//! Enthaelt den kompletten Simulationskern fuer:
//! - Feste Zeitschritte, Pause, Einzelschritt, Spieltempo, Tabwechsel-Sicherheit (Issue #4)
//! - Gelaende, Fahnen/Wege, Waren/Traeger, Baustellen, Holzkette (Issues #8, #11-#14)
//! - Komplette Wirtschaftsketten, Mehrfachlager, Prioritaeten (Issues #17, #18)
//! - Haefen, Schiffe, Expeditionen (Issue #19)
//! - Grenzen, Fog of War, Soldaten, Kampf, Buendnisse (Issue #20)
//! - Computergegner (Issue #21), Freies Spiel (Issue #22), Szenarien (Issue #23)
//! - Karteneditor (Issue #25) und pruefsummengeschuetzte Spielstaende (Issue #16)

pub mod ai;
pub mod economy;
pub mod editor;
pub mod logistics;
pub mod map;
pub mod maritime;
pub mod military;
pub mod replay;
pub mod rng;
pub mod roads;
pub mod save;
pub mod scenario;
pub mod types;

use ai::{AiTelemetry, ai_tick_interval, plan_ai_commands};
use economy::{Building, BuildingState, EconomySettings, WarehouseState, building_spec};
use logistics::{
    FieldActionKind, WareBalance, WareDestination, WareItem, WareLocation, Worker, WorkerTask,
};
use map::WorldMap;
use maritime::{Ship, ShipState, find_adjacent_water, find_sea_path};
use military::{FogOfWar, apply_alliance_betrayal, recompute_territory, resolve_duel};
use rng::{DeterministicRng, StateHasher};
use roads::{MAX_WARES_PER_FLAG, RoadNetwork};
use scenario::{
    FreePlayConfig, MatchOutcome, PlayerSetup, ScenarioDef, ScenarioRuntime, ScenarioTrigger,
    StartPositionMode, StartStockPreset,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use types::{
    ActiveDuel, BuildRejectionReason, BuildingId, BuildingKind, DiplomaticRelation, Direction,
    FlagId, GameMessage, MessageCategory, MessageId, MilitarySettings, PlayerCommand,
    PlayerHistoryPoint, PlayerId, Projectile, ProjectileId, ResourceKind, ResourceSign, RoadId,
    ScheduledCommand, ShipId, ShipyardMode, StoragePolicy, TileCoord, VictoryCondition,
    VisibilityState, WaitReason, WareId, WareKind, Wildlife, WildlifeId, WildlifeKind, WorkerId,
    WorkerKind,
};

/// Fester Simulationszeitschritt in Millisekunden (20 Ticks pro Sekunde).
pub const FIXED_TICK_MS: f64 = 50.0;
/// Maximal verarbeitete Frame-Zeit nach Tabwechsel (250 ms = max. 5 Ticks am Stueck).
pub const MAX_FRAME_DELTA_MS: f64 = 250.0;

/// Deterministische Zeitsteuerung unabhaengig von der Bildschirm-Bildwiederholrate (Issue #4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickClock {
    pub paused: bool,
    pub speed_multiplier: f64,
    pub accumulator_ms: f64,
    pub tab_hidden: bool,
}

impl Default for TickClock {
    fn default() -> Self {
        Self {
            paused: false,
            speed_multiplier: 1.0,
            accumulator_ms: 0.0,
            tab_hidden: false,
        }
    }
}

impl TickClock {
    pub fn set_speed(&mut self, mult: f64) {
        self.speed_multiplier = mult.clamp(0.25, 8.0);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.accumulator_ms = 0.0;
        }
    }

    /// Reagiert sauber auf Browser-Tabwechsel (verhindert Zeitspruenge beim Zurueckkehren).
    pub fn set_tab_visible(&mut self, visible: bool) {
        self.tab_hidden = !visible;
        if !visible {
            self.accumulator_ms = 0.0;
        }
    }

    /// Berechnet, wie viele feste Simulationsschritte bei `frame_delta_ms` auszufuehren sind.
    pub fn consume_frame_delta(&mut self, frame_delta_ms: f64) -> u32 {
        if self.paused || self.tab_hidden || !frame_delta_ms.is_finite() || frame_delta_ms <= 0.0 {
            return 0;
        }
        let clamped = frame_delta_ms.min(MAX_FRAME_DELTA_MS);
        self.accumulator_ms += clamped * self.speed_multiplier;
        let mut steps = 0u32;
        while self.accumulator_ms >= FIXED_TICK_MS && steps < 20 {
            self.accumulator_ms -= FIXED_TICK_MS;
            steps += 1;
        }
        steps
    }

    /// Liefert den Sub-Tick-Interpolationsanteil `0.0..=1.0` fuer fluessige 60/120/144-FPS-Darstellung (Issue #52).
    pub fn fractional_alpha(&self) -> f64 {
        if self.paused || self.tab_hidden || !self.accumulator_ms.is_finite() {
            return 0.0;
        }
        (self.accumulator_ms / FIXED_TICK_MS).clamp(0.0, 1.0)
    }
}

/// Kampf-Bilanz fuer Nachvollziehbarkeit (Issue #20).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatStats {
    pub soldiers_dispatched: u32,
    pub soldiers_returned: u32,
    pub attackers_lost: u32,
    pub defenders_lost: u32,
    pub buildings_captured: u32,
}

/// Zustand pro Spieler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub setup: PlayerSetup,
    pub economy: EconomySettings,
    #[serde(default)]
    pub military_settings: MilitarySettings,
    pub fog: FogOfWar,
    pub produced_totals: BTreeMap<WareKind, u32>,
    pub consumed_totals: BTreeMap<WareKind, u32>,
    pub ai_telemetry: AiTelemetry,
    #[serde(default)]
    pub history: Vec<PlayerHistoryPoint>,
    pub defeated: bool,
}

/// Fehlermeldung beim Ausfuehren eines Spielerbefehls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRejection {
    pub tick: u64,
    pub player: PlayerId,
    pub reason: String,
    pub build_rejection: Option<BuildRejectionReason>,
}

/// Vollstaendige, deterministische Spielsimulation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Simulation {
    pub tick: u64,
    pub seed: u64,
    pub rng: DeterministicRng,
    pub map: WorldMap,
    pub roads: RoadNetwork,
    pub players: BTreeMap<PlayerId, PlayerState>,
    #[serde(with = "crate::types::tuple_map_serde")]
    pub relations: BTreeMap<(PlayerId, PlayerId), DiplomaticRelation>,
    pub buildings: BTreeMap<BuildingId, Building>,
    pub wares: BTreeMap<WareId, WareItem>,
    pub workers: BTreeMap<WorkerId, Worker>,
    pub ships: BTreeMap<ShipId, Ship>,
    #[serde(default)]
    pub wildlife: BTreeMap<WildlifeId, Wildlife>,
    #[serde(default)]
    pub resource_signs: Vec<ResourceSign>,
    #[serde(default)]
    pub active_duels: BTreeMap<u32, ActiveDuel>,
    #[serde(default)]
    pub projectiles: BTreeMap<ProjectileId, Projectile>,
    #[serde(default)]
    pub shipyard_modes: BTreeMap<BuildingId, ShipyardMode>,
    pub messages: Vec<GameMessage>,
    pub rejections: Vec<CommandRejection>,
    pub pending_commands: Vec<ScheduledCommand>,
    pub command_log: Vec<ScheduledCommand>,
    pub scenario: ScenarioRuntime,
    pub combat_stats: CombatStats,
    pub next_building_id: BuildingId,
    pub next_ware_id: WareId,
    pub next_worker_id: WorkerId,
    pub next_ship_id: ShipId,
    #[serde(default = "default_one_u32")]
    pub next_wildlife_id: WildlifeId,
    #[serde(default = "default_one_u32")]
    pub next_duel_id: u32,
    #[serde(default = "default_one_u32")]
    pub next_projectile_id: ProjectileId,
    pub next_message_id: MessageId,
    pub next_command_seq: u32,
    pub initial_ware_count: u64,
    pub total_produced_wares: u64,
    pub total_consumed_wares: u64,
}

fn default_one_u32() -> u32 {
    1
}

impl Simulation {
    /// Startet eine neue Partie aus Karte und Konfiguration.
    pub fn new(mut map: WorldMap, config: FreePlayConfig) -> Result<Self, String> {
        config.validate(map.start_points.len())?;
        map.harbors_allowed = config.harbors_allowed;
        let mut rng = DeterministicRng::from_seed(config.seed);

        let mut start_coords: Vec<TileCoord> = map.start_points.iter().map(|s| s.coord).collect();
        if config.start_position_mode == StartPositionMode::RandomSeeded && start_coords.len() > 1 {
            // Deterministischer Fisher-Yates-Shuffle
            for i in (1..start_coords.len()).rev() {
                let j = rng.next_range((i + 1) as u64) as usize;
                start_coords.swap(i, j);
            }
        }

        let relations = config.initial_relations();
        let mut players = BTreeMap::new();
        for p in &config.players {
            players.insert(
                p.id,
                PlayerState {
                    setup: p.clone(),
                    economy: EconomySettings::default(),
                    military_settings: MilitarySettings::default(),
                    fog: FogOfWar::new(map.width, map.height, config.fog_of_war),
                    produced_totals: BTreeMap::new(),
                    consumed_totals: BTreeMap::new(),
                    ai_telemetry: AiTelemetry::default(),
                    history: Vec::new(),
                    defeated: false,
                },
            );
        }

        let mut sim = Self {
            tick: 0,
            seed: config.seed,
            rng,
            map,
            roads: RoadNetwork::new(),
            players,
            relations,
            buildings: BTreeMap::new(),
            wares: BTreeMap::new(),
            workers: BTreeMap::new(),
            ships: BTreeMap::new(),
            wildlife: BTreeMap::new(),
            resource_signs: Vec::new(),
            active_duels: BTreeMap::new(),
            projectiles: BTreeMap::new(),
            shipyard_modes: BTreeMap::new(),
            messages: Vec::new(),
            rejections: Vec::new(),
            pending_commands: Vec::new(),
            command_log: Vec::new(),
            scenario: ScenarioRuntime {
                active: None,
                fired_events: BTreeSet::new(),
                unlocked_buildings: BTreeSet::new(),
                current_victory: Some(config.victory),
                outcome: None,
            },
            combat_stats: CombatStats::default(),
            next_building_id: 1,
            next_ware_id: 1,
            next_worker_id: 1,
            next_ship_id: 1,
            next_wildlife_id: 1,
            next_duel_id: 1,
            next_projectile_id: 1,
            next_message_id: 1,
            next_command_seq: 1,
            initial_ware_count: 0,
            total_produced_wares: 0,
            total_consumed_wares: 0,
        };

        // Hauptquartiere fuer jeden Spieler an seinem Startplatz errichten
        let stock_template = match config.stock_preset {
            StartStockPreset::VerticalSliceDemo => WarehouseState::vertical_slice_demo_stock(),
            StartStockPreset::Low => {
                let mut s = WarehouseState::vertical_slice_demo_stock();
                s.wares.insert(WareKind::Plank, 6);
                s.wares.insert(WareKind::Stone, 6);
                s
            }
            StartStockPreset::Medium => WarehouseState::default_hq_stock(),
            StartStockPreset::High => {
                let mut s = WarehouseState::default_hq_stock();
                s.add_ware(WareKind::Plank, 16);
                s.add_ware(WareKind::Stone, 16);
                s.add_ware(WareKind::Bread, 10);
                s.add_worker(WorkerKind::SoldierPrivate, 6);
                s
            }
        };

        for (idx, p) in config.players.iter().enumerate() {
            let coord = start_coords[idx];
            sim.spawn_headquarters(p.id, coord, stock_template.clone())?;
        }

        recompute_territory(&mut sim.map, &sim.buildings);
        sim.map.recompute_all_build_sites();
        sim.spawn_initial_wildlife();
        sim.recompute_all_fog();
        sim.record_history_sample();
        Ok(sim)
    }

    /// Bequemer Konstruktor fuer die eigenstaendige Demo (ohne lokale Spieldateien).
    pub fn standalone_demo() -> Self {
        Self::new(
            WorldMap::builtin_demo_map(),
            FreePlayConfig::standalone_demo(),
        )
        .expect("eingebaute Demo-Karte ist immer gueltig")
    }

    /// Aktiviert ein Szenario auf dieser Simulation (Issue #23).
    pub fn attach_scenario(&mut self, def: ScenarioDef) {
        self.map.harbors_allowed = def.harbors_allowed;
        self.scenario.current_victory = Some(def.initial_victory);
        self.scenario.active = Some(def);
        self.map.recompute_all_build_sites();
    }

    fn spawn_headquarters(
        &mut self,
        owner: PlayerId,
        coord: TileCoord,
        stock: WarehouseState,
    ) -> Result<BuildingId, String> {
        let bid = self.next_building_id;
        self.next_building_id += 1;

        // Gebaeude-Flagge suedoestlich des HQ
        let flag_coord = self
            .map
            .neighbor(coord, Direction::SouthEast)
            .ok_or("HQ-Fahnenfeld ausserhalb der Karte")?;
        if let Some(t) = self.map.tile_mut(coord) {
            t.owner = Some(owner);
            t.object = types::MapObject::None;
            t.building_id = Some(bid);
        }
        if let Some(ft) = self.map.tile_mut(flag_coord) {
            ft.owner = Some(owner);
            ft.object = types::MapObject::None;
        }
        let flag_id = self
            .roads
            .place_building_flag(&mut self.map, owner, flag_coord, bid)
            .map_err(|e| format!("HQ-Fahne fehlgeschlagen: {e:?}"))?;

        let stock_sum: u64 = stock.wares.values().map(|&v| v as u64).sum();
        self.initial_ware_count += stock_sum;

        self.buildings.insert(
            bid,
            Building {
                id: bid,
                owner,
                kind: BuildingKind::Headquarters,
                coord,
                flag_id,
                state: BuildingState::Active {
                    worker_assigned: None,
                    work_progress: 0,
                    inputs_stored: BTreeMap::new(),
                    inputs_in_transit: BTreeMap::new(),
                    toggle_output: false,
                    paused: false,
                    wait_reason: None,
                    coins_enabled: false,
                    garrison: Vec::new(),
                    occupied_once: true,
                },
                warehouse: Some(stock),
            },
        );
        Ok(bid)
    }

    /// Reicht einen Spielerbefehl fuer den naechsten (oder angegebenen) Tick ein.
    pub fn submit_command(
        &mut self,
        player: PlayerId,
        command: PlayerCommand,
        target_tick: Option<u64>,
    ) -> ScheduledCommand {
        let seq = self.next_command_seq;
        self.next_command_seq += 1;
        let sc = ScheduledCommand {
            tick: target_tick.unwrap_or(self.tick),
            sequence: seq,
            player,
            command,
        };
        self.pending_commands.push(sc.clone());
        sc
    }

    /// Fuehrt genau einen festen Simulationsschritt aus.
    pub fn step_once(&mut self) {
        // 1. Eingeplante Befehle in streng kanonischer Reihenfolge ausfuehren
        let (due, later): (Vec<_>, Vec<_>) = self
            .pending_commands
            .drain(..)
            .partition(|c| c.tick <= self.tick);
        self.pending_commands = later;

        let mut due = due;
        due.sort_by_key(|c| c.sort_key());
        for sc in due {
            self.command_log.push(sc.clone());
            self.execute_command(sc.player, sc.command);
        }

        // 2. Computergegner planen (Intervall je Schwierigkeitsgrad, deterministisch nach PlayerId)
        if self.tick > 0 {
            let ai_players: Vec<PlayerId> = self
                .players
                .iter()
                .filter(|(_, ps)| {
                    ps.setup.is_ai
                        && !ps.defeated
                        && self
                            .tick
                            .is_multiple_of(ai_tick_interval(ps.setup.ai_difficulty))
                })
                .map(|(&pid, _)| pid)
                .collect();
            for pid in ai_players {
                let cmds = plan_ai_commands(self, pid);
                if let Some(ps) = self.players.get_mut(&pid) {
                    ps.ai_telemetry.decisions_made += 1;
                }
                for cmd in cmds {
                    if let Some(ps) = self.players.get_mut(&pid) {
                        match &cmd {
                            PlayerCommand::PlaceBuilding { .. } => {
                                ps.ai_telemetry.buildings_planned += 1
                            }
                            PlayerCommand::BuildRoad { .. } => ps.ai_telemetry.roads_repaired += 1,
                            PlayerCommand::DemolishBuilding { .. } => {
                                ps.ai_telemetry.mines_replaced += 1
                            }
                            PlayerCommand::DispatchGeologist { .. } => {
                                ps.ai_telemetry.geologists_dispatched += 1
                            }
                            PlayerCommand::AttackBuilding { .. } => {
                                ps.ai_telemetry.attacks_launched += 1
                            }
                            _ => {}
                        }
                    }
                    self.submit_command(pid, cmd, Some(self.tick + 1));
                }
            }
        }

        // 3. Natuerliches Baum- und Getreidewachstum (alle 60 Ticks)
        if self.tick > 0 && self.tick.is_multiple_of(60) {
            for t in &mut self.map.tiles {
                if let types::MapObject::Tree { stage } = &mut t.object
                    && *stage < 3
                {
                    *stage += 1;
                }
                if let types::MapObject::Wheat { stage } = &mut t.object
                    && *stage < 3
                {
                    *stage += 1;
                }
            }
        }

        // 4. Lager-Rekrutierung, Auslagerung, Baustellen, Betriebe, Traeger, Waren, Schiffe, Duelle, Katapulte, Tiere
        self.tick_warehouses();
        self.tick_constructions();
        self.tick_active_buildings();
        self.tick_assign_road_carriers();
        self.tick_ware_routing();
        self.tick_workers();
        self.tick_active_duels();
        self.tick_projectiles();
        self.tick_ships();
        self.tick_wildlife();
        self.tick_resource_signs();

        // 5. Sicht & Statistik aktualisieren und Szenario/Sieg pruefen
        if self.tick.is_multiple_of(5) {
            self.recompute_all_fog();
        }
        if self.tick > 0 && self.tick.is_multiple_of(60) {
            self.record_history_sample();
        }
        self.evaluate_scenario_and_victory();

        self.tick += 1;
    }

    /// Fuehrt `n` Schritte am Stueck aus.
    pub fn step_many(&mut self, n: u64) {
        for _ in 0..n {
            self.step_once();
        }
    }

    pub fn is_building_locked(&self, kind: BuildingKind) -> bool {
        if let Some(def) = &self.scenario.active {
            def.locked_buildings.contains(&kind)
                && !self.scenario.unlocked_buildings.contains(&kind)
        } else {
            false
        }
    }

    pub fn player_hq(&self, player: PlayerId) -> Option<BuildingId> {
        self.buildings
            .values()
            .find(|b| b.owner == player && b.kind == BuildingKind::Headquarters)
            .map(|b| b.id)
    }

    pub fn relation(&self, a: PlayerId, b: PlayerId) -> DiplomaticRelation {
        if a == b {
            return DiplomaticRelation::Allied;
        }
        self.relations
            .get(&(a, b))
            .copied()
            .unwrap_or(DiplomaticRelation::Enemy)
    }

    pub fn is_tile_visible_for(&self, player: PlayerId, c: TileCoord) -> bool {
        self.players
            .get(&player)
            .is_some_and(|p| p.fog.is_visible(c))
    }

    pub fn is_tile_explored_for(&self, player: PlayerId, c: TileCoord) -> bool {
        self.players
            .get(&player)
            .is_some_and(|p| p.fog.is_explored(c))
    }

    pub fn visibility_for(&self, player: PlayerId, c: TileCoord) -> VisibilityState {
        self.players
            .get(&player)
            .map_or(VisibilityState::Unexplored, |p| p.fog.get(c))
    }

    pub fn push_message(
        &mut self,
        player: PlayerId,
        category: MessageCategory,
        title: impl Into<String>,
        body: impl Into<String>,
        location: Option<TileCoord>,
    ) {
        let id = self.next_message_id;
        self.next_message_id += 1;
        self.messages.push(GameMessage {
            id,
            tick: self.tick,
            player,
            title: title.into(),
            body: body.into(),
            location,
            category,
        });
    }

    fn reject(
        &mut self,
        player: PlayerId,
        reason: impl Into<String>,
        build_rejection: Option<BuildRejectionReason>,
    ) {
        self.rejections.push(CommandRejection {
            tick: self.tick,
            player,
            reason: reason.into(),
            build_rejection,
        });
    }

    fn execute_command(&mut self, player: PlayerId, cmd: PlayerCommand) {
        match cmd {
            PlayerCommand::PlaceFlag { at } => {
                match self.roads.place_flag(&mut self.map, player, at) {
                    Ok((_fid, split)) => {
                        if let Some((old_rid, _ra, _rb)) = split {
                            self.on_road_removed(old_rid);
                        }
                    }
                    Err(r) => self.reject(player, format!("Fahne abgelehnt: {r:?}"), Some(r)),
                }
            }
            PlayerCommand::RemoveFlag { flag_id } => {
                let is_owner = self
                    .roads
                    .flags
                    .get(&flag_id)
                    .is_some_and(|f| f.owner == player);
                if !is_owner {
                    self.reject(
                        player,
                        "Fahne gehoert anderem Spieler oder existiert nicht",
                        None,
                    );
                    return;
                }
                if let Some((removed_flag, removed_roads)) =
                    self.roads.remove_flag(&mut self.map, flag_id, false)
                {
                    for r in removed_roads {
                        self.on_road_removed(r.id);
                    }
                    // Waren auf der entfernten Fahne sauber in das naechste Lager zurueckfuehren (kein Verlust!)
                    for wid in removed_flag.wares {
                        self.rescue_orphaned_ware(wid, player);
                    }
                } else {
                    self.reject(
                        player,
                        "Gebaeudefahne kann nur mit Gebaeude abgerissen werden",
                        None,
                    );
                }
            }
            PlayerCommand::BuildRoad { from_flag, steps } => {
                if let Err(r) = self
                    .roads
                    .build_road(&mut self.map, player, from_flag, &steps)
                {
                    self.reject(player, format!("Wegbau abgelehnt: {r:?}"), Some(r));
                }
            }
            PlayerCommand::RemoveRoad { road_id } => {
                let is_owner = self
                    .roads
                    .roads
                    .get(&road_id)
                    .is_some_and(|r| r.owner == player);
                if !is_owner {
                    self.reject(
                        player,
                        "Weg existiert nicht oder gehoert anderem Spieler",
                        None,
                    );
                    return;
                }
                if self.roads.remove_road(&mut self.map, road_id).is_some() {
                    self.on_road_removed(road_id);
                }
            }
            PlayerCommand::PlaceBuilding { kind, at } => {
                if self.is_building_locked(kind) {
                    self.reject(
                        player,
                        "Gebaeude ist in diesem Szenario gesperrt",
                        Some(BuildRejectionReason::BuildingLockedByScenario),
                    );
                    return;
                }
                let spec = building_spec(kind);
                if let Err(r) = self.map.check_building_placement(at, spec.size, player) {
                    self.reject(player, format!("Bauplatz abgelehnt: {r:?}"), Some(r));
                    return;
                }
                let Some(flag_coord) = self.map.neighbor(at, Direction::SouthEast) else {
                    self.reject(
                        player,
                        "Kein Platz fuer Gebaeudefahne",
                        Some(BuildRejectionReason::FlagSpaceBlocked),
                    );
                    return;
                };
                let bid = self.next_building_id;
                self.next_building_id += 1;
                if let Some(t) = self.map.tile_mut(at) {
                    t.building_id = Some(bid);
                }
                let flag_id =
                    match self
                        .roads
                        .place_building_flag(&mut self.map, player, flag_coord, bid)
                    {
                        Ok(fid) => fid,
                        Err(r) => {
                            if let Some(t) = self.map.tile_mut(at) {
                                t.building_id = None;
                            }
                            self.reject(
                                player,
                                format!("Gebaeudefahne fehlgeschlagen: {r:?}"),
                                Some(r),
                            );
                            return;
                        }
                    };
                self.buildings.insert(
                    bid,
                    Building {
                        id: bid,
                        owner: player,
                        kind,
                        coord: at,
                        flag_id,
                        state: BuildingState::UnderConstruction {
                            planks_needed: spec.cost_planks,
                            stones_needed: spec.cost_stones,
                            planks_delivered: 0,
                            stones_delivered: 0,
                            planks_in_transit: 0,
                            stones_in_transit: 0,
                            work_done: 0,
                            work_total: spec.build_work_ticks.max(1),
                            builder_assigned: None,
                        },
                        warehouse: if kind.is_warehouse() {
                            Some(WarehouseState::default())
                        } else {
                            None
                        },
                    },
                );
                self.map.recompute_build_sites_around(at);
            }
            PlayerCommand::DemolishBuilding { building_id } => {
                self.demolish_building(player, building_id, false);
            }
            PlayerCommand::SetBuildingPaused {
                building_id,
                paused,
            } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && b.owner == player
                    && let BuildingState::Active {
                        paused: p,
                        wait_reason,
                        ..
                    } = &mut b.state
                {
                    *p = paused;
                    if paused {
                        *wait_reason = Some(WaitReason::PausedByPlayer);
                    } else if *wait_reason == Some(WaitReason::PausedByPlayer) {
                        *wait_reason = None;
                    }
                }
            }
            PlayerCommand::SetWarehouseWarePolicy {
                building_id,
                ware,
                policy,
            } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && b.owner == player
                    && let Some(wh) = &mut b.warehouse
                {
                    wh.ware_policy.insert(ware, policy);
                }
            }
            PlayerCommand::SetWarehouseWorkerPolicy {
                building_id,
                worker,
                policy,
            } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && b.owner == player
                    && let Some(wh) = &mut b.warehouse
                {
                    wh.worker_policy.insert(worker, policy);
                }
            }
            PlayerCommand::SetTransportPriority { ware, priority } => {
                if let Some(ps) = self.players.get_mut(&player) {
                    ps.economy.transport_priority.insert(ware, priority.min(10));
                }
            }
            PlayerCommand::SetDistributionWeight {
                ware,
                building_kind,
                weight,
            } => {
                if let Some(ps) = self.players.get_mut(&player) {
                    ps.economy
                        .distribution_weights
                        .insert((ware, building_kind), weight.min(10));
                }
            }
            PlayerCommand::SetToolPriority { tool, priority } => {
                if tool.is_tool()
                    && let Some(ps) = self.players.get_mut(&player)
                {
                    ps.economy.tool_priority.insert(tool, priority.min(10));
                }
            }
            PlayerCommand::DispatchGeologist { flag_id } => {
                self.dispatch_specialist(player, flag_id, WorkerKind::Geologist);
            }
            PlayerCommand::DispatchScout { flag_id } => {
                self.dispatch_specialist(player, flag_id, WorkerKind::Scout);
            }
            PlayerCommand::LaunchExpedition {
                harbor_id,
                target_harbor_spot,
            } => {
                self.launch_expedition(player, harbor_id, target_harbor_spot);
            }
            PlayerCommand::AttackBuilding {
                target_building,
                attacker_count,
            } => {
                self.launch_attack(player, target_building, attacker_count);
            }
            PlayerCommand::SetCoinsEnabled {
                building_id,
                enabled,
            } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && b.owner == player
                    && let BuildingState::Active { coins_enabled, .. } = &mut b.state
                {
                    *coins_enabled = enabled;
                }
            }
            PlayerCommand::SetMilitarySettings { settings } => {
                if let Some(ps) = self.players.get_mut(&player) {
                    ps.military_settings = settings;
                }
            }
            PlayerCommand::SetShipyardMode { building_id, mode } => {
                if self
                    .buildings
                    .get(&building_id)
                    .is_some_and(|b| b.owner == player && b.kind == BuildingKind::Shipyard)
                {
                    self.shipyard_modes.insert(building_id, mode);
                }
            }
            PlayerCommand::PrepareHarborExpedition { harbor_id } => {
                // Sucht den naechsten noch unbesetzten Hafenplatz ueber See und entsendet Expedition
                let candidate = (0..self.map.height)
                    .flat_map(|y| (0..self.map.width).map(move |x| TileCoord::new(x, y)))
                    .find(|&c| {
                        self.map.tile(c).is_some_and(|t| {
                            t.harbor_spot
                                && t.building_id.is_none()
                                && self.buildings.get(&harbor_id).is_none_or(|h| h.coord != c)
                        })
                    });
                if let Some(spot) = candidate {
                    self.launch_expedition(player, harbor_id, spot);
                } else {
                    self.reject(player, "Kein freier Ziel-Hafenplatz verfuegbar", None);
                }
            }
            PlayerCommand::FoundExpeditionColony { ship_id } => {
                if let Some(ship) = self.ships.get(&ship_id).cloned()
                    && ship.owner == player
                    && let ShipState::Expedition {
                        target_harbor_spot, ..
                    } = ship.state
                    && let Some(new_hid) = self.found_expedition_harbor(player, target_harbor_spot)
                    && let Some(sm) = self.ships.get_mut(&ship_id)
                {
                    sm.state = ShipState::IdleAtHarbor { harbor_id: new_hid };
                }
            }
        }
    }

    fn demolish_building(&mut self, requester: PlayerId, building_id: BuildingId, force: bool) {
        let Some(b) = self.buildings.get(&building_id).cloned() else {
            return;
        };
        if !force && (b.owner != requester || b.kind == BuildingKind::Headquarters) {
            self.reject(requester, "Gebaeude darf nicht abgerissen werden", None);
            return;
        }
        self.buildings.remove(&building_id);
        if let Some(t) = self.map.tile_mut(b.coord)
            && t.building_id == Some(building_id)
        {
            t.building_id = None;
        }

        // Eingelagerte oder bereits zugestellte Baustoffe / Betriebsvorraete bilanzsicher verbuchen:
        // Baustoffe an einer abgebrochenen Baustelle werden verbraucht/abgeschrieben (dokumentierte Regel in #3/#13).
        match &b.state {
            BuildingState::UnderConstruction {
                planks_delivered,
                stones_delivered,
                builder_assigned,
                ..
            } => {
                let lost = (*planks_delivered as u64) + (*stones_delivered as u64);
                self.total_consumed_wares += lost;
                if let Some(wid) = builder_assigned {
                    self.release_worker_to_warehouse(*wid, b.owner);
                }
            }
            BuildingState::Active {
                worker_assigned,
                inputs_stored,
                garrison,
                ..
            } => {
                let lost: u64 = inputs_stored.values().map(|&v| v as u64).sum();
                self.total_consumed_wares += lost;
                if let Some(wid) = worker_assigned {
                    self.release_worker_to_warehouse(*wid, b.owner);
                }
                for &sid in garrison {
                    self.release_worker_to_warehouse(sid, b.owner);
                }
            }
        }
        if let Some(wh) = &b.warehouse {
            // Bei Abriss eines Lagerhauses/Hafens: Bestand ins HQ oder naechstes Lager retten, sonst als Verlust verbuchen.
            let fallback = self.find_accepting_warehouse(b.owner, None, Some(building_id));
            for (&ware, &cnt) in &wh.wares {
                if cnt == 0 {
                    continue;
                }
                if let Some(fb) = fallback
                    && let Some(fb_wh) = self
                        .buildings
                        .get_mut(&fb)
                        .and_then(|x| x.warehouse.as_mut())
                {
                    fb_wh.add_ware(ware, cnt);
                } else {
                    self.total_consumed_wares += cnt as u64;
                }
            }
            if let Some(fb) = fallback
                && let Some(fb_wh) = self
                    .buildings
                    .get_mut(&fb)
                    .and_then(|x| x.warehouse.as_mut())
            {
                for (&wk, &cnt) in &wh.workers {
                    fb_wh.add_worker(wk, cnt);
                }
            }
        }

        // Alle Waren mit Ziel auf dieses Gebaeude umleiten!
        let affected_wares: Vec<WareId> = self
            .wares
            .iter()
            .filter(|(_, w)| {
                w.destination
                    .as_ref()
                    .is_some_and(|d| d.target_building() == building_id)
            })
            .map(|(&id, _)| id)
            .collect();
        for wid in affected_wares {
            if let Some(w) = self.wares.get_mut(&wid) {
                w.destination = None;
                w.next_road = None;
                w.next_flag = None;
            }
        }

        // Schiffe auf Kurs zu diesem abgerissenen Hafen sicher zum Starthafen zurueckleiten!
        for ship in self.ships.values_mut() {
            if let ShipState::SailingCargo {
                from_harbor,
                to_harbor,
                ..
            } = &ship.state
                && *to_harbor == building_id
            {
                let return_to = *from_harbor;
                if let Some(home_coord) = self.buildings.get(&return_to).map(|hb| hb.coord)
                    && let Some(home_water) = find_adjacent_water(&self.map, home_coord)
                    && let Some(path) = find_sea_path(&self.map, ship.coord, home_water)
                {
                    ship.state = ShipState::SailingCargo {
                        from_harbor: return_to,
                        to_harbor: return_to,
                        path,
                        step_index: 0,
                        step_progress: 0,
                    };
                }
            }
        }

        // Gebaeudefahne entfernen (und anhaengende Wege neu bewerten)
        if let Some((removed_flag, removed_roads)) =
            self.roads.remove_flag(&mut self.map, b.flag_id, true)
        {
            for r in removed_roads {
                self.on_road_removed(r.id);
            }
            for wid in removed_flag.wares {
                self.rescue_orphaned_ware(wid, b.owner);
            }
        }

        if b.kind.is_military()
            || b.kind == BuildingKind::Harbor
            || b.kind == BuildingKind::Headquarters
        {
            recompute_territory(&mut self.map, &self.buildings);
        }
        self.map.recompute_build_sites_around(b.coord);
    }

    fn on_road_removed(&mut self, road_id: RoadId) {
        // Traeger auf dem entfernten Weg freisetzen; getragene Ware sicher an der Start- oder Endfahne ablegen!
        let affected_workers: Vec<WorkerId> = self
            .workers
            .iter()
            .filter_map(|(&wid, w)| match &w.task {
                WorkerTask::CarrierOnRoad { road_id: r, .. } if *r == road_id => Some(wid),
                _ => None,
            })
            .collect();

        for wid in affected_workers {
            let (owner, carrying, from_flag, to_flag) = {
                let w = &self.workers[&wid];
                if let WorkerTask::CarrierOnRoad {
                    carrying,
                    from_flag,
                    to_flag,
                    ..
                } = w.task
                {
                    (w.owner, carrying, from_flag, to_flag)
                } else {
                    continue;
                }
            };
            if let Some(ware_id) = carrying {
                // Versuche Ware an einer noch vorhandenen Endfahne abzulegen
                let drop_flag = if self.roads.flags.contains_key(&from_flag) {
                    Some(from_flag)
                } else if self.roads.flags.contains_key(&to_flag) {
                    Some(to_flag)
                } else {
                    None
                };
                if let Some(df) = drop_flag {
                    if let Some(flag) = self.roads.flags.get_mut(&df) {
                        flag.wares.push(ware_id);
                    }
                    if let Some(ware) = self.wares.get_mut(&ware_id) {
                        ware.location = WareLocation::AtFlag { flag_id: df };
                        ware.next_road = None;
                        ware.next_flag = None;
                        ware.wait_reason = Some(WaitReason::MissingRoadConnection);
                    }
                } else {
                    self.rescue_orphaned_ware(ware_id, owner);
                }
            }
            self.release_worker_to_warehouse(wid, owner);
        }

        // Alle Waren, deren naechster Abschnitt dieser Weg war, muessen neu geroutet werden.
        for ware in self.wares.values_mut() {
            if ware.next_road == Some(road_id) {
                ware.next_road = None;
                ware.next_flag = None;
                ware.wait_reason = Some(WaitReason::MissingRoadConnection);
            }
        }
    }

    fn rescue_orphaned_ware(&mut self, ware_id: WareId, owner: PlayerId) {
        let Some(ware) = self.wares.remove(&ware_id) else {
            return;
        };
        self.clear_in_transit_reservation(&ware);
        if let Some(wh_id) = self.find_accepting_warehouse(owner, Some(ware.kind), None)
            && let Some(wh) = self
                .buildings
                .get_mut(&wh_id)
                .and_then(|b| b.warehouse.as_mut())
        {
            wh.add_ware(ware.kind, 1);
        } else {
            self.total_consumed_wares += 1;
        }
    }

    fn clear_in_transit_reservation(&mut self, ware: &WareItem) {
        let Some(dest) = &ware.destination else {
            return;
        };
        match *dest {
            WareDestination::ConstructionSite { building_id } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && let BuildingState::UnderConstruction {
                        planks_in_transit,
                        stones_in_transit,
                        ..
                    } = &mut b.state
                {
                    if ware.kind == WareKind::Plank {
                        *planks_in_transit = planks_in_transit.saturating_sub(1);
                    } else if ware.kind == WareKind::Stone {
                        *stones_in_transit = stones_in_transit.saturating_sub(1);
                    }
                }
            }
            WareDestination::ProductionInput { building_id } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && let BuildingState::Active {
                        inputs_in_transit, ..
                    } = &mut b.state
                {
                    let e = inputs_in_transit.entry(ware.kind).or_insert(0);
                    *e = e.saturating_sub(1);
                }
            }
            _ => {}
        }
    }

    fn release_worker_to_warehouse(&mut self, worker_id: WorkerId, owner: PlayerId) {
        let Some(w) = self.workers.remove(&worker_id) else {
            return;
        };
        if let Some(hq_id) = self.find_accepting_warehouse(owner, None, None)
            && let Some(wh) = self
                .buildings
                .get_mut(&hq_id)
                .and_then(|b| b.warehouse.as_mut())
        {
            wh.add_worker(w.kind, 1);
        }
    }

    fn find_accepting_warehouse(
        &self,
        owner: PlayerId,
        ware: Option<WareKind>,
        exclude: Option<BuildingId>,
    ) -> Option<BuildingId> {
        self.buildings
            .values()
            .filter(|b| {
                b.owner == owner
                    && b.kind.is_warehouse()
                    && Some(b.id) != exclude
                    && matches!(b.state, BuildingState::Active { .. })
                    && b.warehouse.as_ref().is_some_and(|wh| {
                        ware.is_none_or(|w| wh.ware_policy_for(w) == StoragePolicy::Accept)
                    })
            })
            .map(|b| b.id)
            .next()
    }

    fn find_reachable_warehouse_with_ware(
        &self,
        owner: PlayerId,
        target_flag: FlagId,
        ware: WareKind,
    ) -> Option<BuildingId> {
        let mut best: Option<(usize, BuildingId)> = None;
        for b in self.buildings.values() {
            if b.owner != owner || !b.kind.is_warehouse() {
                continue;
            }
            if !matches!(b.state, BuildingState::Active { .. }) {
                continue;
            }
            let Some(wh) = &b.warehouse else { continue };
            if wh.ware_count(ware) == 0 {
                continue;
            }
            if let Some(route) = self.roads.find_route(b.flag_id, target_flag, false) {
                let len = route.len();
                if best.is_none_or(|(bl, bid)| (len, b.id) < (bl, bid)) {
                    best = Some((len, b.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    fn find_reachable_warehouse_accepting_ware(
        &self,
        owner: PlayerId,
        from_flag: FlagId,
        ware: WareKind,
        exclude: Option<BuildingId>,
    ) -> Option<BuildingId> {
        let mut best: Option<(usize, BuildingId)> = None;
        for b in self.buildings.values() {
            if b.owner != owner
                || !b.kind.is_warehouse()
                || Some(b.id) == exclude
                || !matches!(b.state, BuildingState::Active { .. })
            {
                continue;
            }
            let Some(wh) = &b.warehouse else { continue };
            if wh.ware_policy_for(ware) != StoragePolicy::Accept {
                continue;
            }
            if let Some(route) = self.roads.find_route(from_flag, b.flag_id, false) {
                let len = route.len();
                if best.is_none_or(|(bl, bid)| (len, b.id) < (bl, bid)) {
                    best = Some((len, b.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// Versucht eine Fachkraft aus einem erreichbaren Lager bereitzustellen.
    /// Falls nur `Helper` + benoetigtes Werkzeug vorhanden sind, wird der Berufswechsel vollzogen!
    fn try_recruit_worker_from_warehouse(
        &mut self,
        owner: PlayerId,
        target_flag: FlagId,
        needed: WorkerKind,
    ) -> Result<(BuildingId, WorkerId), WaitReason> {
        let mut reachable_whs: Vec<BuildingId> = self
            .buildings
            .values()
            .filter(|b| {
                b.owner == owner
                    && b.kind.is_warehouse()
                    && matches!(b.state, BuildingState::Active { .. })
                    && self
                        .roads
                        .find_route(b.flag_id, target_flag, false)
                        .is_some()
            })
            .map(|b| b.id)
            .collect();
        reachable_whs.sort();

        if reachable_whs.is_empty() {
            return Err(WaitReason::MissingRoadConnection);
        }

        // 1. Direkte Fachkraft vorhanden?
        for &wh_id in &reachable_whs {
            if let Some(wh) = self
                .buildings
                .get_mut(&wh_id)
                .and_then(|b| b.warehouse.as_mut())
                && wh.take_worker(needed)
            {
                let coord = self.buildings[&wh_id].coord;
                let wid = self.spawn_worker(owner, needed, coord);
                return Ok((wh_id, wid));
            }
        }

        // 2. Berufswechsel: Helper + benoetigtes Werkzeug im selben Lager
        if let Some(tool) = needed.required_tool() {
            let mut has_helper = false;
            for &wh_id in &reachable_whs {
                if let Some(wh) = self
                    .buildings
                    .get_mut(&wh_id)
                    .and_then(|b| b.warehouse.as_mut())
                    && wh.worker_count(WorkerKind::Helper) > 0
                {
                    has_helper = true;
                    if wh.ware_count(tool) > 0 {
                        wh.take_worker(WorkerKind::Helper);
                        wh.take_ware(tool);
                        self.total_consumed_wares += 1;
                        if let Some(ps) = self.players.get_mut(&owner) {
                            *ps.consumed_totals.entry(tool).or_insert(0) += 1;
                        }
                        let coord = self.buildings[&wh_id].coord;
                        let wid = self.spawn_worker(owner, needed, coord);
                        return Ok((wh_id, wid));
                    }
                }
            }
            return Err(if has_helper {
                WaitReason::MissingTool(tool)
            } else {
                WaitReason::MissingWorker
            });
        } else if needed != WorkerKind::Helper && !needed.is_soldier() {
            // Berufe ohne Werkzeug (z. B. Mueller, Brauer, Schweinezuechter, Spaeher) aus Helper ausbilden
            for &wh_id in &reachable_whs {
                if let Some(wh) = self
                    .buildings
                    .get_mut(&wh_id)
                    .and_then(|b| b.warehouse.as_mut())
                    && wh.take_worker(WorkerKind::Helper)
                {
                    let coord = self.buildings[&wh_id].coord;
                    let wid = self.spawn_worker(owner, needed, coord);
                    return Ok((wh_id, wid));
                }
            }
        }

        Err(WaitReason::MissingWorker)
    }

    fn spawn_worker(&mut self, owner: PlayerId, kind: WorkerKind, coord: TileCoord) -> WorkerId {
        let id = self.next_worker_id;
        self.next_worker_id += 1;
        self.workers.insert(
            id,
            Worker {
                id,
                owner,
                kind,
                coord,
                prev_coord: None,
                facing: Direction::East,
                task: WorkerTask::IdleAtWarehouse { warehouse_id: 0 },
                hp: 4 + kind.soldier_rank().unwrap_or(0),
            },
        );
        id
    }

    fn dispatch_ware_from_warehouse(
        &mut self,
        wh_id: BuildingId,
        ware: WareKind,
        destination: WareDestination,
    ) -> Option<WareId> {
        let (owner, wh_flag) = {
            let b = self.buildings.get(&wh_id)?;
            (b.owner, b.flag_id)
        };
        if self.roads.flags.get(&wh_flag)?.wares.len() >= MAX_WARES_PER_FLAG {
            return None;
        }
        let took = self
            .buildings
            .get_mut(&wh_id)?
            .warehouse
            .as_mut()?
            .take_ware(ware);
        if !took {
            return None;
        }
        let wid = self.next_ware_id;
        self.next_ware_id += 1;
        self.wares.insert(
            wid,
            WareItem {
                id: wid,
                owner,
                kind: ware,
                location: WareLocation::AtFlag { flag_id: wh_flag },
                destination: Some(destination),
                next_road: None,
                next_flag: None,
                wait_reason: None,
            },
        );
        if let Some(flag) = self.roads.flags.get_mut(&wh_flag) {
            flag.wares.push(wid);
        }
        Some(wid)
    }

    fn tick_warehouses(&mut self) {
        let wh_ids: Vec<BuildingId> = self
            .buildings
            .values()
            .filter(|b| b.kind.is_warehouse() && matches!(b.state, BuildingState::Active { .. }))
            .map(|b| b.id)
            .collect();

        for wh_id in wh_ids {
            let (owner, wh_flag) = {
                let b = &self.buildings[&wh_id];
                (b.owner, b.flag_id)
            };

            // 1. Rekrutierung von Soldaten (Helper + Schwert + Schild + Bier -> Soldat)
            if let Some(wh) = self
                .buildings
                .get_mut(&wh_id)
                .and_then(|b| b.warehouse.as_mut())
                && wh.worker_count(WorkerKind::Helper) > 5
                && wh.ware_count(WareKind::Sword) > 0
                && wh.ware_count(WareKind::Shield) > 0
                && wh.ware_count(WareKind::Beer) > 0
            {
                wh.take_worker(WorkerKind::Helper);
                wh.take_ware(WareKind::Sword);
                wh.take_ware(WareKind::Shield);
                wh.take_ware(WareKind::Beer);
                self.total_consumed_wares += 3;
                wh.add_worker(WorkerKind::SoldierPrivate, 1);
            }

            // 2. Auslagerung (`StoragePolicy::Evict`) NUR wenn ein erreichbares Ziel-Lager annimmt!
            if self.tick.is_multiple_of(10) {
                let evict_wares: Vec<WareKind> = self.buildings[&wh_id]
                    .warehouse
                    .as_ref()
                    .map(|wh| {
                        wh.ware_policy
                            .iter()
                            .filter(|&(&w, &p)| p == StoragePolicy::Evict && wh.ware_count(w) > 0)
                            .map(|(&w, _)| w)
                            .collect()
                    })
                    .unwrap_or_default();

                for w in evict_wares {
                    if let Some(dest_wh) =
                        self.find_reachable_warehouse_accepting_ware(owner, wh_flag, w, Some(wh_id))
                    {
                        self.dispatch_ware_from_warehouse(
                            wh_id,
                            w,
                            WareDestination::Warehouse {
                                building_id: dest_wh,
                            },
                        );
                        break;
                    }
                }
            }
        }
    }

    fn tick_constructions(&mut self) {
        let site_ids: Vec<BuildingId> = self
            .buildings
            .values()
            .filter(|b| matches!(b.state, BuildingState::UnderConstruction { .. }))
            .map(|b| b.id)
            .collect();

        for bid in site_ids {
            let (owner, flag_id, coord, planks_rem, stones_rem, needs_builder) = {
                let b = &self.buildings[&bid];
                if let BuildingState::UnderConstruction {
                    planks_needed,
                    stones_needed,
                    planks_delivered,
                    stones_delivered,
                    planks_in_transit,
                    stones_in_transit,
                    builder_assigned,
                    ..
                } = &b.state
                {
                    (
                        b.owner,
                        b.flag_id,
                        b.coord,
                        planks_needed.saturating_sub(planks_delivered + planks_in_transit),
                        stones_needed.saturating_sub(stones_delivered + stones_in_transit),
                        builder_assigned.is_none(),
                    )
                } else {
                    continue;
                }
            };

            // 1. Bauarbeiter anfordern
            if needs_builder
                && let Ok((wh_id, worker_id)) =
                    self.try_recruit_worker_from_warehouse(owner, flag_id, WorkerKind::Builder)
            {
                let start = self.buildings[&wh_id].coord;
                if let Some(w) = self.workers.get_mut(&worker_id) {
                    w.task = WorkerTask::WalkingToWorkplace {
                        building_id: bid,
                        path: vec![start, coord],
                        step_index: 0,
                        step_progress: 0,
                    };
                }
                if let Some(b) = self.buildings.get_mut(&bid)
                    && let BuildingState::UnderConstruction {
                        builder_assigned, ..
                    } = &mut b.state
                {
                    *builder_assigned = Some(worker_id);
                }
            }

            // 2. Fehlende Bretter anfordern
            if planks_rem > 0
                && let Some(wh_id) =
                    self.find_reachable_warehouse_with_ware(owner, flag_id, WareKind::Plank)
                && self
                    .dispatch_ware_from_warehouse(
                        wh_id,
                        WareKind::Plank,
                        WareDestination::ConstructionSite { building_id: bid },
                    )
                    .is_some()
                && let Some(b) = self.buildings.get_mut(&bid)
                && let BuildingState::UnderConstruction {
                    planks_in_transit, ..
                } = &mut b.state
            {
                *planks_in_transit += 1;
            }

            // 3. Fehlende Steine anfordern
            if stones_rem > 0
                && let Some(wh_id) =
                    self.find_reachable_warehouse_with_ware(owner, flag_id, WareKind::Stone)
                && self
                    .dispatch_ware_from_warehouse(
                        wh_id,
                        WareKind::Stone,
                        WareDestination::ConstructionSite { building_id: bid },
                    )
                    .is_some()
                && let Some(b) = self.buildings.get_mut(&bid)
                && let BuildingState::UnderConstruction {
                    stones_in_transit, ..
                } = &mut b.state
            {
                *stones_in_transit += 1;
            }

            // 4. Baufortschritt, wenn Bauarbeiter vor Ort und Materialien vorhanden sind
            let mut completed_info = None;
            if let Some(b) = self.buildings.get_mut(&bid)
                && let BuildingState::UnderConstruction {
                    planks_needed,
                    stones_needed,
                    planks_delivered,
                    stones_delivered,
                    work_done,
                    work_total,
                    builder_assigned,
                    ..
                } = &mut b.state
            {
                let builder_here = builder_assigned.is_some_and(|wid| {
                    self.workers.get(&wid).is_some_and(|w| {
                        matches!(w.task, WorkerTask::WorkingAtBuilding { building_id } if building_id == bid)
                    })
                });
                let mat_ready =
                    *planks_delivered >= *planks_needed && *stones_delivered >= *stones_needed;
                if builder_here && mat_ready {
                    *work_done += 1;
                    if *work_done >= *work_total {
                        let used = (*planks_needed as u64) + (*stones_needed as u64);
                        completed_info = Some((*builder_assigned, b.kind, b.owner, b.coord, used));
                    }
                }
            }

            if let Some((builder_opt, kind, owner, coord, used_mats)) = completed_info {
                self.total_consumed_wares += used_mats;
                if let Some(wid) = builder_opt {
                    self.release_worker_to_warehouse(wid, owner);
                }
                if let Some(b) = self.buildings.get_mut(&bid) {
                    b.state = BuildingState::Active {
                        worker_assigned: None,
                        work_progress: 0,
                        inputs_stored: BTreeMap::new(),
                        inputs_in_transit: BTreeMap::new(),
                        toggle_output: false,
                        paused: false,
                        wait_reason: None,
                        coins_enabled: true,
                        garrison: Vec::new(),
                        occupied_once: !kind.is_military(),
                    };
                }
                if kind == BuildingKind::Harbor {
                    recompute_territory(&mut self.map, &self.buildings);
                }
                let spec = building_spec(kind);
                self.push_message(
                    owner,
                    MessageCategory::Construction,
                    format!("{} fertiggestellt", spec.name_de),
                    format!("{} wurde fertiggestellt und ist bereit.", spec.name_de),
                    Some(coord),
                );
            }
        }
    }

    fn tick_active_buildings(&mut self) {
        let active_ids: Vec<BuildingId> = self
            .buildings
            .values()
            .filter(|b| matches!(b.state, BuildingState::Active { .. }))
            .map(|b| b.id)
            .collect();

        for bid in active_ids {
            let Some(b_snap) = self.buildings.get(&bid).cloned() else {
                continue;
            };
            if b_snap.kind.is_warehouse() {
                continue;
            }
            let spec = building_spec(b_snap.kind);

            // Militaergebaeude: Soldaten & Muenzen verwalten
            if b_snap.kind.is_military() {
                self.tick_military_building(bid);
                continue;
            }

            let BuildingState::Active {
                worker_assigned,
                paused,
                inputs_stored,
                inputs_in_transit,
                ..
            } = &b_snap.state
            else {
                continue;
            };

            if *paused {
                continue;
            }

            // 1. Arbeiter anfordern falls unbesetzt
            if let Some(needed_worker) = spec.worker
                && worker_assigned.is_none()
            {
                match self.try_recruit_worker_from_warehouse(
                    b_snap.owner,
                    b_snap.flag_id,
                    needed_worker,
                ) {
                    Ok((wh_id, wid)) => {
                        let start = self.buildings[&wh_id].coord;
                        if let Some(w) = self.workers.get_mut(&wid) {
                            w.task = WorkerTask::WalkingToWorkplace {
                                building_id: bid,
                                path: vec![start, b_snap.coord],
                                step_index: 0,
                                step_progress: 0,
                            };
                        }
                        if let Some(b) = self.buildings.get_mut(&bid)
                            && let BuildingState::Active {
                                worker_assigned,
                                wait_reason,
                                ..
                            } = &mut b.state
                        {
                            *worker_assigned = Some(wid);
                            *wait_reason = None;
                        }
                    }
                    Err(reason) => {
                        if let Some(b) = self.buildings.get_mut(&bid)
                            && let BuildingState::Active { wait_reason, .. } = &mut b.state
                        {
                            *wait_reason = Some(reason);
                        }
                        continue;
                    }
                }
            }

            // 2. Benoetigte Eingabewaren anfordern (unter Beruecksichtigung von Verteilungsgewichten!)
            if spec.accepts_any_food {
                let stored_food: u8 = [WareKind::Bread, WareKind::Fish, WareKind::Meat]
                    .iter()
                    .map(|w| inputs_stored.get(w).copied().unwrap_or(0))
                    .sum();
                let transit_food: u8 = [WareKind::Bread, WareKind::Fish, WareKind::Meat]
                    .iter()
                    .map(|w| inputs_in_transit.get(w).copied().unwrap_or(0))
                    .sum();
                if stored_food + transit_food < 2 {
                    for food in [WareKind::Bread, WareKind::Fish, WareKind::Meat] {
                        let weight = self.players[&b_snap.owner]
                            .economy
                            .distribution_weight(food, b_snap.kind);
                        if weight == 0 {
                            continue;
                        }
                        // Gewichtete Drosselung: bei Gewicht < 10 nur jeden (11-weight)-ten Takt anfordern
                        let interval = (11 - weight as u64).max(1);
                        if !self.tick.is_multiple_of(interval) {
                            continue;
                        }
                        if let Some(wh_id) = self.find_reachable_warehouse_with_ware(
                            b_snap.owner,
                            b_snap.flag_id,
                            food,
                        ) && self
                            .dispatch_ware_from_warehouse(
                                wh_id,
                                food,
                                WareDestination::ProductionInput { building_id: bid },
                            )
                            .is_some()
                        {
                            if let Some(b) = self.buildings.get_mut(&bid)
                                && let BuildingState::Active {
                                    inputs_in_transit, ..
                                } = &mut b.state
                            {
                                *inputs_in_transit.entry(food).or_insert(0) += 1;
                            }
                            break;
                        }
                    }
                }
            } else {
                for &input_ware in spec.inputs {
                    let stored = inputs_stored.get(&input_ware).copied().unwrap_or(0);
                    let transit = inputs_in_transit.get(&input_ware).copied().unwrap_or(0);
                    if stored + transit < 2 {
                        let weight = self.players[&b_snap.owner]
                            .economy
                            .distribution_weight(input_ware, b_snap.kind);
                        if weight == 0 {
                            continue;
                        }
                        if let Some(wh_id) = self.find_reachable_warehouse_with_ware(
                            b_snap.owner,
                            b_snap.flag_id,
                            input_ware,
                        ) && self
                            .dispatch_ware_from_warehouse(
                                wh_id,
                                input_ware,
                                WareDestination::ProductionInput { building_id: bid },
                            )
                            .is_some()
                            && let Some(b) = self.buildings.get_mut(&bid)
                            && let BuildingState::Active {
                                inputs_in_transit, ..
                            } = &mut b.state
                        {
                            *inputs_in_transit.entry(input_ware).or_insert(0) += 1;
                        }
                    }
                }
            }

            // 3. Ist Arbeiter im Gebaeude angekommen?
            let worker_ready = spec.worker.is_none()
                || worker_assigned.is_some_and(|wid| {
                    self.workers.get(&wid).is_some_and(|w| {
                        matches!(w.task, WorkerTask::WorkingAtBuilding { building_id } if building_id == bid)
                    })
                });
            if !worker_ready || spec.work_ticks == 0 {
                continue;
            }

            // 4. Pruefe Ausgabefahne (Stau sichtbar machen!)
            let flag_full = self
                .roads
                .flags
                .get(&b_snap.flag_id)
                .is_some_and(|f| f.wares.len() >= MAX_WARES_PER_FLAG);
            if spec.output.is_some() && flag_full {
                if let Some(b) = self.buildings.get_mut(&bid)
                    && let BuildingState::Active { wait_reason, .. } = &mut b.state
                {
                    *wait_reason = Some(WaitReason::OutputFlagFull);
                }
                continue;
            }

            // 5. Pruefe Rohstoff / Eingabematerialien
            let precheck_err = self.check_production_preconditions(bid);
            if let Some(reason) = precheck_err {
                if let Some(b) = self.buildings.get_mut(&bid)
                    && let BuildingState::Active { wait_reason, .. } = &mut b.state
                {
                    *wait_reason = Some(reason);
                }
                continue;
            }

            // 6. Sichtbare Aussenarbeit fuer Freiland-Betriebe starten (#36) oder Fortschritt erhoehen
            if matches!(
                b_snap.kind,
                BuildingKind::Woodcutter
                    | BuildingKind::Forester
                    | BuildingKind::Quarry
                    | BuildingKind::Farm
                    | BuildingKind::Hunter
                    | BuildingKind::Fisher
            ) && let Some(wid) = *worker_assigned
                && self.try_start_outdoor_field_work(bid, wid)
            {
                if let Some(b) = self.buildings.get_mut(&bid)
                    && let BuildingState::Active { wait_reason, .. } = &mut b.state
                {
                    *wait_reason = None;
                }
                continue;
            }

            let mut finished_cycle = false;
            if let Some(b) = self.buildings.get_mut(&bid)
                && let BuildingState::Active {
                    work_progress,
                    wait_reason,
                    ..
                } = &mut b.state
            {
                *wait_reason = None;
                *work_progress += 1;
                if *work_progress >= spec.work_ticks {
                    *work_progress = 0;
                    finished_cycle = true;
                }
            }

            if finished_cycle {
                self.complete_production_cycle(bid);
            }
        }
    }

    fn check_production_preconditions(&self, bid: BuildingId) -> Option<WaitReason> {
        let b = &self.buildings[&bid];
        let spec = building_spec(b.kind);
        let BuildingState::Active { inputs_stored, .. } = &b.state else {
            return None;
        };

        // Bei Minen zuerst pruefen, ob die Lagerstaette erschoepft ist (klarerer Wartegrund als fehlende Nahrung)
        if b.kind.is_mine() {
            let want = spec.required_resource.unwrap();
            let has_vein = self.map.tiles_in_radius(b.coord, 2).into_iter().any(|c| {
                self.map
                    .tile(c)
                    .is_some_and(|t| t.resource.is_some_and(|r| r.kind == want && r.amount > 0))
            });
            if !has_vein {
                return Some(WaitReason::MineDepleted);
            }
        }

        if spec.accepts_any_food {
            let has_food = [WareKind::Bread, WareKind::Fish, WareKind::Meat]
                .iter()
                .any(|w| inputs_stored.get(w).copied().unwrap_or(0) > 0);
            if !has_food {
                return Some(WaitReason::MissingInput(WareKind::Bread));
            }
        } else {
            for &w in spec.inputs {
                if inputs_stored.get(&w).copied().unwrap_or(0) == 0 {
                    return Some(WaitReason::MissingInput(w));
                }
            }
        }

        match b.kind {
            BuildingKind::Woodcutter => {
                let has_tree = self.map.tiles_in_radius(b.coord, 6).into_iter().any(|c| {
                    self.map
                        .tile(c)
                        .is_some_and(|t| matches!(t.object, types::MapObject::Tree { stage: 3 }))
                });
                if !has_tree {
                    return Some(WaitReason::NoNearbyResource);
                }
            }
            BuildingKind::Forester => {
                let has_spot = self.map.tiles_in_radius(b.coord, 6).into_iter().any(|c| {
                    self.map.tile(c).is_some_and(|t| {
                        t.owner == Some(b.owner)
                            && t.terrain.is_fertile()
                            && t.object == types::MapObject::None
                            && t.building_id.is_none()
                            && t.flag_id.is_none()
                            && t.road_ids.iter().all(|r| r.is_none())
                    })
                });
                if !has_spot {
                    return Some(WaitReason::NoNearbyResource);
                }
            }
            BuildingKind::Quarry => {
                let has_stone = self.map.tiles_in_radius(b.coord, 6).into_iter().any(|c| {
                    self.map.tile(c).is_some_and(|t| {
                        matches!(t.object, types::MapObject::Stone { remaining } if remaining > 0)
                    })
                });
                if !has_stone {
                    return Some(WaitReason::NoNearbyResource);
                }
            }
            BuildingKind::Well => {
                let has_water = self.map.tiles_in_radius(b.coord, 2).into_iter().any(|c| {
                    self.map.tile(c).is_some_and(|t| {
                        t.resource
                            .is_some_and(|r| r.kind == ResourceKind::Water && r.amount > 0)
                    })
                });
                if !has_water {
                    return Some(WaitReason::NoNearbyResource);
                }
            }
            BuildingKind::Fisher => {
                let has_fish = self.map.tiles_in_radius(b.coord, 6).into_iter().any(|c| {
                    self.map.tile(c).is_some_and(|t| {
                        t.resource
                            .is_some_and(|r| r.kind == ResourceKind::Fish && r.amount > 0)
                    })
                });
                if !has_fish {
                    return Some(WaitReason::NoNearbyResource);
                }
            }
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine => {
                let want = spec.required_resource.unwrap();
                let has_vein = self.map.tiles_in_radius(b.coord, 2).into_iter().any(|c| {
                    self.map
                        .tile(c)
                        .is_some_and(|t| t.resource.is_some_and(|r| r.kind == want && r.amount > 0))
                });
                if !has_vein {
                    return Some(WaitReason::MineDepleted);
                }
            }
            BuildingKind::Shipyard if find_adjacent_water(&self.map, b.coord).is_none() => {
                return Some(WaitReason::NoNearbyResource);
            }
            _ => {}
        }
        None
    }

    fn complete_production_cycle(&mut self, bid: BuildingId) {
        let b_snap = self.buildings[&bid].clone();
        let spec = building_spec(b_snap.kind);

        // Eingaben verbrauchen
        if let Some(b) = self.buildings.get_mut(&bid)
            && let BuildingState::Active { inputs_stored, .. } = &mut b.state
        {
            if spec.accepts_any_food {
                for food in [WareKind::Bread, WareKind::Fish, WareKind::Meat] {
                    let e = inputs_stored.entry(food).or_insert(0);
                    if *e > 0 {
                        *e -= 1;
                        self.total_consumed_wares += 1;
                        if let Some(ps) = self.players.get_mut(&b_snap.owner) {
                            *ps.consumed_totals.entry(food).or_insert(0) += 1;
                        }
                        break;
                    }
                }
            } else {
                for &w in spec.inputs {
                    let e = inputs_stored.entry(w).or_insert(0);
                    if *e > 0 {
                        *e -= 1;
                        self.total_consumed_wares += 1;
                        if let Some(ps) = self.players.get_mut(&b_snap.owner) {
                            *ps.consumed_totals.entry(w).or_insert(0) += 1;
                        }
                    }
                }
            }
        }

        // Welt-Seiteneffekte je Gebaeude
        match b_snap.kind {
            BuildingKind::Woodcutter => {
                if let Some(tree_c) =
                    self.map
                        .tiles_in_radius(b_snap.coord, 6)
                        .into_iter()
                        .find(|&c| {
                            self.map.tile(c).is_some_and(|t| {
                                matches!(t.object, types::MapObject::Tree { stage: 3 })
                            })
                        })
                {
                    self.map.clear_object_at(tree_c);
                }
            }
            BuildingKind::Forester => {
                if let Some(spot) =
                    self.map
                        .tiles_in_radius(b_snap.coord, 6)
                        .into_iter()
                        .find(|&c| {
                            self.map.tile(c).is_some_and(|t| {
                                t.owner == Some(b_snap.owner)
                                    && t.terrain.is_fertile()
                                    && t.object == types::MapObject::None
                                    && t.building_id.is_none()
                                    && t.flag_id.is_none()
                                    && t.road_ids.iter().all(|r| r.is_none())
                            })
                        })
                {
                    if let Some(t) = self.map.tile_mut(spot) {
                        t.object = types::MapObject::Tree { stage: 1 };
                    }
                    self.map.recompute_build_sites_around(spot);
                }
                return;
            }
            BuildingKind::Quarry => {
                if let Some(stone_c) =
                    self.map
                        .tiles_in_radius(b_snap.coord, 6)
                        .into_iter()
                        .find(|&c| {
                            self.map.tile(c).is_some_and(|t| {
                        matches!(t.object, types::MapObject::Stone { remaining } if remaining > 0)
                    })
                        })
                {
                    let mut cleared = false;
                    if let Some(t) = self.map.tile_mut(stone_c)
                        && let types::MapObject::Stone { remaining } = &mut t.object
                    {
                        *remaining -= 1;
                        if *remaining == 0 {
                            cleared = true;
                        }
                    }
                    if cleared {
                        self.map.clear_object_at(stone_c);
                    }
                }
            }
            BuildingKind::CoalMine
            | BuildingKind::IronMine
            | BuildingKind::GoldMine
            | BuildingKind::GraniteMine => {
                let want = spec.required_resource.unwrap();
                if let Some(vein_c) =
                    self.map
                        .tiles_in_radius(b_snap.coord, 2)
                        .into_iter()
                        .find(|&c| {
                            self.map.tile(c).is_some_and(|t| {
                                t.resource.is_some_and(|r| r.kind == want && r.amount > 0)
                            })
                        })
                    && let Some(r) = self.map.tile_mut(vein_c).and_then(|t| t.resource.as_mut())
                {
                    r.amount -= 1;
                    if r.amount == 0 {
                        self.push_message(
                            b_snap.owner,
                            MessageCategory::LogisticsWarning,
                            format!("{} erschoepft", spec.name_de),
                            "Die Lagerstaette unter dieser Mine ist abgebaut.",
                            Some(b_snap.coord),
                        );
                    }
                }
            }
            BuildingKind::Fisher => {
                if let Some(fc) = self
                    .map
                    .tiles_in_radius(b_snap.coord, 6)
                    .into_iter()
                    .find(|&c| {
                        self.map.tile(c).is_some_and(|t| {
                            t.resource
                                .is_some_and(|r| r.kind == ResourceKind::Fish && r.amount > 0)
                        })
                    })
                    && let Some(r) = self.map.tile_mut(fc).and_then(|t| t.resource.as_mut())
                {
                    r.amount = r.amount.saturating_sub(1);
                }
            }
            BuildingKind::DonkeyBreeder => {
                // Zuechtet einen echten Esel ins naechste erreichbare Lager (#37)!
                if let Some(wh_id) = self.find_accepting_warehouse(b_snap.owner, None, None)
                    && let Some(wh) = self
                        .buildings
                        .get_mut(&wh_id)
                        .and_then(|b| b.warehouse.as_mut())
                {
                    wh.add_worker(WorkerKind::Donkey, 1);
                }
                return;
            }
            BuildingKind::Catapult => {
                // Feuert ein sichtbares Steingeschoss auf ein feindliches Militaergebaeude in Reichweite (#39)!
                let target_opt = self
                    .buildings
                    .values()
                    .find(|b| {
                        b.owner != b_snap.owner
                            && b.kind.is_military()
                            && self.relation(b_snap.owner, b.owner) == DiplomaticRelation::Enemy
                            && WorldMap::distance(b_snap.coord, b.coord) <= 14
                            && self.is_tile_visible_for(b_snap.owner, b.coord)
                    })
                    .map(|b| (b.id, b.coord));
                if let Some((target_bid, target_coord)) = target_opt {
                    let pid = self.next_projectile_id;
                    self.next_projectile_id += 1;
                    self.projectiles.insert(
                        pid,
                        Projectile {
                            id: pid,
                            owner: b_snap.owner,
                            from: b_snap.coord,
                            to: target_coord,
                            target_building: target_bid,
                            progress_pct: 0,
                        },
                    );
                }
                return;
            }
            BuildingKind::Shipyard => {
                let mode = self
                    .shipyard_modes
                    .get(&bid)
                    .copied()
                    .unwrap_or(ShipyardMode::SailingShip);
                if mode == ShipyardMode::Rowboat {
                    self.spawn_produced_ware_at_flag(b_snap.owner, b_snap.flag_id, WareKind::Boat);
                    return;
                }
                // Baut ein einsatzbereites Schiff im angrenzenden Wasser!
                if let Some(water) = find_adjacent_water(&self.map, b_snap.coord) {
                    let home_harbor = self
                        .buildings
                        .values()
                        .find(|b| {
                            b.owner == b_snap.owner
                                && b.kind == BuildingKind::Harbor
                                && matches!(b.state, BuildingState::Active { .. })
                        })
                        .map(|b| b.id)
                        .unwrap_or(bid);
                    let sid = self.next_ship_id;
                    self.next_ship_id += 1;
                    self.ships.insert(
                        sid,
                        Ship {
                            id: sid,
                            owner: b_snap.owner,
                            coord: water,
                            prev_coord: None,
                            facing: Direction::East,
                            state: ShipState::IdleAtHarbor {
                                harbor_id: home_harbor,
                            },
                            cargo_wares: Vec::new(),
                            passengers: Vec::new(),
                        },
                    );
                    self.push_message(
                        b_snap.owner,
                        MessageCategory::Maritime,
                        "Schiff fertiggestellt",
                        "Die Werft hat ein neues Schiff zu Wasser gelassen.",
                        Some(water),
                    );
                }
                return;
            }
            _ => {}
        }

        // Ausgabeware bestimmen (inkl. Waffenschmiede-Wechsel & Werkzeugschmiede-Prioritaet!)
        let output_ware = match b_snap.kind {
            BuildingKind::Armory => {
                let mut is_shield = false;
                if let Some(b) = self.buildings.get_mut(&bid)
                    && let BuildingState::Active { toggle_output, .. } = &mut b.state
                {
                    is_shield = *toggle_output;
                    *toggle_output = !*toggle_output;
                }
                Some(if is_shield {
                    WareKind::Shield
                } else {
                    WareKind::Sword
                })
            }
            BuildingKind::Metalworks => self.players[&b_snap.owner].economy.next_tool_to_forge(),
            _ => spec.output,
        };

        if let Some(ware_kind) = output_ware {
            self.spawn_produced_ware_at_flag(b_snap.owner, b_snap.flag_id, ware_kind);
        }
    }

    fn spawn_produced_ware_at_flag(&mut self, owner: PlayerId, flag_id: FlagId, kind: WareKind) {
        let wid = self.next_ware_id;
        self.next_ware_id += 1;
        self.total_produced_wares += 1;
        if let Some(ps) = self.players.get_mut(&owner) {
            *ps.produced_totals.entry(kind).or_insert(0) += 1;
        }
        // Direkt ein passendes Ziel suchen (z. B. offene Baustelle, Betrieb, sonst Lager)
        let dest = self.pick_destination_for_ware(owner, flag_id, kind);
        self.wares.insert(
            wid,
            WareItem {
                id: wid,
                owner,
                kind,
                location: WareLocation::AtFlag { flag_id },
                destination: dest,
                next_road: None,
                next_flag: None,
                wait_reason: None,
            },
        );
        if let Some(flag) = self.roads.flags.get_mut(&flag_id) {
            flag.wares.push(wid);
        }
    }

    /// Waehlt deterministisch ein passendes Ziel fuer eine neu produzierte oder umzuleitende Ware.
    fn pick_destination_for_ware(
        &mut self,
        owner: PlayerId,
        from_flag: FlagId,
        kind: WareKind,
    ) -> Option<WareDestination> {
        // 1. Baustellen, die Bretter oder Steine benoetigen (aelteste Baustelle zuerst)
        if matches!(kind, WareKind::Plank | WareKind::Stone) {
            for (&bid, b) in &self.buildings {
                if b.owner != owner {
                    continue;
                }
                if let BuildingState::UnderConstruction {
                    planks_needed,
                    stones_needed,
                    planks_delivered,
                    stones_delivered,
                    planks_in_transit,
                    stones_in_transit,
                    ..
                } = &b.state
                {
                    let needs_it = match kind {
                        WareKind::Plank => *planks_delivered + *planks_in_transit < *planks_needed,
                        WareKind::Stone => *stones_delivered + *stones_in_transit < *stones_needed,
                        _ => false,
                    };
                    if needs_it && self.roads.find_route(from_flag, b.flag_id, false).is_some() {
                        if let Some(bm) = self.buildings.get_mut(&bid)
                            && let BuildingState::UnderConstruction {
                                planks_in_transit,
                                stones_in_transit,
                                ..
                            } = &mut bm.state
                        {
                            if kind == WareKind::Plank {
                                *planks_in_transit += 1;
                            } else {
                                *stones_in_transit += 1;
                            }
                        }
                        return Some(WareDestination::ConstructionSite { building_id: bid });
                    }
                }
            }
        }

        // 2. Aktive Betriebe mit Bedarf (gewichtete Auswahl nach EconomySettings!)
        let mut candidates: Vec<(u8, usize, BuildingId)> = Vec::new();
        for (&bid, b) in &self.buildings {
            if b.owner != owner {
                continue;
            }
            let spec = building_spec(b.kind);
            if let BuildingState::Active {
                inputs_stored,
                inputs_in_transit,
                paused,
                ..
            } = &b.state
            {
                if *paused {
                    continue;
                }
                let accepts =
                    spec.inputs.contains(&kind) || (spec.accepts_any_food && kind.is_food());
                if !accepts {
                    continue;
                }
                let cur = inputs_stored.get(&kind).copied().unwrap_or(0)
                    + inputs_in_transit.get(&kind).copied().unwrap_or(0);
                if cur < 2
                    && let Some(route) = self.roads.find_route(from_flag, b.flag_id, false)
                {
                    let weight = self.players[&owner]
                        .economy
                        .distribution_weight(kind, b.kind);
                    if weight > 0 {
                        candidates.push((weight, route.len(), bid));
                    }
                }
            }
        }
        if !candidates.is_empty() {
            // Hoeheres Gewicht zuerst, dann kuerzerer Weg, dann niedrigere BuildingId
            candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            let bid = candidates[0].2;
            if let Some(bm) = self.buildings.get_mut(&bid)
                && let BuildingState::Active {
                    inputs_in_transit, ..
                } = &mut bm.state
            {
                *inputs_in_transit.entry(kind).or_insert(0) += 1;
            }
            return Some(WareDestination::ProductionInput { building_id: bid });
        }

        // 3. Goldmuenzen fuer Militaergebaeude mit aktivierter Befoerderung
        if kind == WareKind::GoldCoin {
            for (&bid, b) in &self.buildings {
                if b.owner == owner
                    && b.kind.is_military()
                    && let BuildingState::Active {
                        coins_enabled: true,
                        garrison,
                        ..
                    } = &b.state
                {
                    let has_promotable = garrison.iter().any(|sid| {
                        self.workers
                            .get(sid)
                            .is_some_and(|w| w.kind.promoted_soldier().is_some())
                    });
                    if has_promotable
                        && self.roads.find_route(from_flag, b.flag_id, false).is_some()
                    {
                        return Some(WareDestination::MilitaryCoins { building_id: bid });
                    }
                }
            }
        }

        // 4. Naechstes erreichbares annehmendes Lagerhaus/HQ
        if let Some(wh_id) =
            self.find_reachable_warehouse_accepting_ware(owner, from_flag, kind, None)
        {
            return Some(WareDestination::Warehouse { building_id: wh_id });
        }

        None
    }

    fn tick_military_building(&mut self, bid: BuildingId) {
        let b_snap = self.buildings[&bid].clone();
        let spec = building_spec(b_snap.kind);
        let BuildingState::Active { garrison, .. } = &b_snap.state else {
            return;
        };

        if garrison.len() < spec.max_soldiers as usize {
            // Soldaten aus erreichbarem Lager anfordern (staerkster Rang zuerst oder Rekrut)
            for rank in [
                WorkerKind::SoldierGeneral,
                WorkerKind::SoldierOfficer,
                WorkerKind::SoldierSergeant,
                WorkerKind::SoldierPrivateFirstClass,
                WorkerKind::SoldierPrivate,
            ] {
                if let Ok((wh_id, sid)) =
                    self.try_recruit_worker_from_warehouse(b_snap.owner, b_snap.flag_id, rank)
                {
                    let start = self.buildings[&wh_id].coord;
                    if let Some(w) = self.workers.get_mut(&sid) {
                        w.task = WorkerTask::WalkingToWorkplace {
                            building_id: bid,
                            path: vec![start, b_snap.coord],
                            step_index: 0,
                            step_progress: 0,
                        };
                    }
                    if let Some(b) = self.buildings.get_mut(&bid)
                        && let BuildingState::Active { garrison, .. } = &mut b.state
                    {
                        garrison.push(sid);
                    }
                    break;
                }
            }
        }
    }

    fn tick_assign_road_carriers(&mut self) {
        let unmanned_roads: Vec<(RoadId, PlayerId, FlagId, FlagId)> = self
            .roads
            .roads
            .values()
            .filter(|r| r.carrier.is_none())
            .map(|r| (r.id, r.owner, r.flag_a, r.flag_b))
            .collect();

        for (rid, owner, flag_a, flag_b) in unmanned_roads {
            if let Ok((_wh_id, wid)) =
                self.try_recruit_worker_from_warehouse(owner, flag_a, WorkerKind::Helper)
            {
                let mid_coord = {
                    let r = &self.roads.roads[&rid];
                    r.path[r.path.len() / 2]
                };
                if let Some(w) = self.workers.get_mut(&wid) {
                    w.coord = mid_coord;
                    w.task = WorkerTask::CarrierOnRoad {
                        road_id: rid,
                        carrying: None,
                        from_flag: flag_a,
                        to_flag: flag_b,
                        path_index: self.roads.roads[&rid].path.len() / 2,
                        step_progress: 0,
                        returning_to_center: false,
                    };
                }
                if let Some(r) = self.roads.roads.get_mut(&rid) {
                    r.carrier = Some(wid);
                }
            }
        }
        // Zweiter paralleler Traeger: echter Esel auf ausgebauter Eselstrasse (#37)!
        let donkey_roads: Vec<(RoadId, PlayerId, FlagId, FlagId)> = self
            .roads
            .roads
            .values()
            .filter(|r| r.is_donkey_road && r.donkey_carrier.is_none())
            .map(|r| (r.id, r.owner, r.flag_a, r.flag_b))
            .collect();
        for (rid, owner, flag_a, flag_b) in donkey_roads {
            if let Ok((_wh_id, wid)) =
                self.try_recruit_worker_from_warehouse(owner, flag_a, WorkerKind::Donkey)
            {
                let mid_idx = self.roads.roads[&rid].path.len() / 2;
                let mid_coord = self.roads.roads[&rid].path[mid_idx];
                if let Some(w) = self.workers.get_mut(&wid) {
                    w.coord = mid_coord;
                    w.task = WorkerTask::CarrierOnRoad {
                        road_id: rid,
                        carrying: None,
                        from_flag: flag_a,
                        to_flag: flag_b,
                        path_index: mid_idx,
                        step_progress: 0,
                        returning_to_center: false,
                    };
                }
                if let Some(r) = self.roads.roads.get_mut(&rid) {
                    r.donkey_carrier = Some(wid);
                }
            }
        }
    }

    fn tick_ware_routing(&mut self) {
        let ware_ids: Vec<WareId> = self.wares.keys().copied().collect();
        for wid in ware_ids {
            let Some(w) = self.wares.get(&wid).cloned() else {
                continue;
            };
            let WareLocation::AtFlag { flag_id } = w.location else {
                continue;
            };

            // Ziel pruefen oder neu suchen
            let dest = match w.destination.clone() {
                Some(d) if self.buildings.contains_key(&d.target_building()) => Some(d),
                _ => {
                    let new_d = self.pick_destination_for_ware(w.owner, flag_id, w.kind);
                    if let Some(wm) = self.wares.get_mut(&wid) {
                        wm.destination = new_d.clone();
                    }
                    new_d
                }
            };

            let Some(dest) = dest else {
                if let Some(wm) = self.wares.get_mut(&wid) {
                    wm.wait_reason = Some(WaitReason::NoDestinationWarehouse);
                    wm.next_road = None;
                    wm.next_flag = None;
                }
                continue;
            };

            let target_bid = dest.target_building();
            let target_flag = self.buildings[&target_bid].flag_id;

            // Bereits an der Zielfahne angekommen? Direkt ins Gebaeude liefern!
            if flag_id == target_flag {
                self.deliver_ware_into_building(wid, flag_id, dest);
                continue;
            }

            // Route ueber das Wegenetz berechnen
            if let Some(route) = self.roads.find_route(flag_id, target_flag, true)
                && let Some(&(next_rid, next_fid)) = route.first()
            {
                let next_full = next_fid != target_flag
                    && self
                        .roads
                        .flags
                        .get(&next_fid)
                        .is_some_and(|f| f.wares.len() >= MAX_WARES_PER_FLAG);
                if let Some(wm) = self.wares.get_mut(&wid) {
                    wm.next_road = Some(next_rid);
                    wm.next_flag = Some(next_fid);
                    wm.wait_reason = if next_full {
                        Some(WaitReason::OutputFlagFull)
                    } else {
                        None
                    };
                }
            } else {
                // Keine Route zum aktuellen Ziel -> Wartegrund setzen (bei Wegwiederanschluss geht es nahtlos weiter!)
                if let Some(wm) = self.wares.get_mut(&wid) {
                    wm.next_road = None;
                    wm.next_flag = None;
                    wm.wait_reason = Some(WaitReason::MissingRoadConnection);
                }
            }
        }
    }

    fn deliver_ware_into_building(
        &mut self,
        ware_id: WareId,
        flag_id: FlagId,
        dest: WareDestination,
    ) {
        if let Some(flag) = self.roads.flags.get_mut(&flag_id) {
            flag.wares.retain(|&id| id != ware_id);
        }
        let Some(ware) = self.wares.remove(&ware_id) else {
            return;
        };

        match dest {
            WareDestination::ConstructionSite { building_id } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && let BuildingState::UnderConstruction {
                        planks_delivered,
                        stones_delivered,
                        planks_in_transit,
                        stones_in_transit,
                        ..
                    } = &mut b.state
                {
                    if ware.kind == WareKind::Plank {
                        *planks_delivered += 1;
                        *planks_in_transit = planks_in_transit.saturating_sub(1);
                    } else if ware.kind == WareKind::Stone {
                        *stones_delivered += 1;
                        *stones_in_transit = stones_in_transit.saturating_sub(1);
                    }
                    return;
                }
            }
            WareDestination::ProductionInput { building_id } => {
                if let Some(b) = self.buildings.get_mut(&building_id)
                    && let BuildingState::Active {
                        inputs_stored,
                        inputs_in_transit,
                        ..
                    } = &mut b.state
                {
                    *inputs_stored.entry(ware.kind).or_insert(0) += 1;
                    let t = inputs_in_transit.entry(ware.kind).or_insert(0);
                    *t = t.saturating_sub(1);
                    return;
                }
            }
            WareDestination::Warehouse { building_id } => {
                if let Some(wh) = self
                    .buildings
                    .get_mut(&building_id)
                    .and_then(|b| b.warehouse.as_mut())
                {
                    wh.add_ware(ware.kind, 1);
                    return;
                }
            }
            WareDestination::HarborExport {
                harbor_id,
                target_harbor,
            } => {
                // Ware im Hafen zwischenlagern und Seetransport anfordern
                if let Some(wh) = self
                    .buildings
                    .get_mut(&harbor_id)
                    .and_then(|b| b.warehouse.as_mut())
                {
                    wh.add_ware(ware.kind, 1);
                }
                self.try_load_ship_for_transfer(harbor_id, target_harbor, ware.kind);
                return;
            }
            WareDestination::MilitaryCoins { building_id } => {
                // Befoerdert einen stationierten Soldaten um einen Rang!
                let garrison = if let Some(b) = self.buildings.get(&building_id)
                    && let BuildingState::Active { garrison, .. } = &b.state
                {
                    garrison.clone()
                } else {
                    Vec::new()
                };
                for sid in garrison {
                    if let Some(w) = self.workers.get_mut(&sid)
                        && let Some(next_rank) = w.kind.promoted_soldier()
                    {
                        w.kind = next_rank;
                        w.hp = 4 + next_rank.soldier_rank().unwrap_or(1);
                        self.total_consumed_wares += 1;
                        return;
                    }
                }
                // Kein befoerderbarer Soldat mehr -> ins Lager retten
                if let Some(fb) = self.find_accepting_warehouse(ware.owner, Some(ware.kind), None)
                    && let Some(wh) = self
                        .buildings
                        .get_mut(&fb)
                        .and_then(|b| b.warehouse.as_mut())
                {
                    wh.add_ware(ware.kind, 1);
                    return;
                }
            }
        }
        self.total_consumed_wares += 1;
    }

    fn tick_workers(&mut self) {
        let worker_ids: Vec<WorkerId> = self.workers.keys().copied().collect();
        for wid in worker_ids {
            let Some(w) = self.workers.get(&wid).cloned() else {
                continue;
            };
            match w.task {
                WorkerTask::WalkingToWorkplace {
                    building_id,
                    path,
                    mut step_index,
                    mut step_progress,
                } => {
                    step_progress += 1;
                    if step_progress >= 3 {
                        step_progress = 0;
                        step_index += 1;
                    }
                    if step_index >= path.len() {
                        if let Some(b) = self.buildings.get(&building_id) {
                            let is_garrisoning_soldier =
                                b.kind.is_military() && w.kind.is_soldier();
                            let b_coord = b.coord;
                            let next_facing = self.map.facing_between(w.coord, b_coord);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(wm.coord);
                                wm.coord = b_coord;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                                wm.task = if is_garrisoning_soldier {
                                    WorkerTask::Garrisoned { building_id }
                                } else {
                                    WorkerTask::WorkingAtBuilding { building_id }
                                };
                            }
                            if is_garrisoning_soldier {
                                let mut became_occupied = false;
                                if let Some(bm) = self.buildings.get_mut(&building_id)
                                    && let BuildingState::Active { occupied_once, .. } =
                                        &mut bm.state
                                    && !*occupied_once
                                {
                                    *occupied_once = true;
                                    became_occupied = true;
                                }
                                if became_occupied {
                                    recompute_territory(&mut self.map, &self.buildings);
                                }
                            }
                        } else {
                            self.release_worker_to_warehouse(wid, w.owner);
                        }
                    } else {
                        let cur = path[step_index.min(path.len() - 1)];
                        let look_target = path.get(step_index + 1).copied().unwrap_or(cur);
                        let next_facing = self
                            .map
                            .facing_between(cur, look_target)
                            .or_else(|| self.map.facing_between(w.coord, cur));
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != cur {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = cur;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                            wm.task = WorkerTask::WalkingToWorkplace {
                                building_id,
                                path,
                                step_index,
                                step_progress,
                            };
                        }
                    }
                }
                WorkerTask::CarrierOnRoad {
                    road_id,
                    carrying,
                    from_flag,
                    to_flag,
                    mut path_index,
                    mut step_progress,
                    returning_to_center,
                } => {
                    let Some(road) = self.roads.roads.get(&road_id).cloned() else {
                        self.release_worker_to_warehouse(wid, w.owner);
                        continue;
                    };
                    if let Some(ware_id) = carrying {
                        // Traeger liefert Ware entlang des Wegabschnitts zur Zielfahne
                        step_progress += 1;
                        let step_cost = if road.is_donkey_road { 2 } else { 3 };
                        if step_progress >= step_cost {
                            step_progress = 0;
                            let target_idx = if to_flag == road.flag_b {
                                road.path.len() - 1
                            } else {
                                0
                            };
                            if path_index < target_idx {
                                path_index += 1;
                            } else if path_index > target_idx {
                                path_index -= 1;
                            }
                            if path_index == target_idx {
                                // Uebergabe an Zielfahne (nur wenn Kapazitaet frei oder Zielfahne = Endziel)
                                let dest_flag_matches = self
                                    .wares
                                    .get(&ware_id)
                                    .and_then(|wi| wi.destination.as_ref())
                                    .and_then(|d| self.buildings.get(&d.target_building()))
                                    .is_some_and(|b| b.flag_id == to_flag);
                                let can_drop = dest_flag_matches
                                    || self
                                        .roads
                                        .flags
                                        .get(&to_flag)
                                        .is_some_and(|f| f.wares.len() < MAX_WARES_PER_FLAG);

                                if can_drop {
                                    if let Some(flag) = self.roads.flags.get_mut(&to_flag) {
                                        flag.wares.push(ware_id);
                                    }
                                    if let Some(wi) = self.wares.get_mut(&ware_id) {
                                        wi.location = WareLocation::AtFlag { flag_id: to_flag };
                                        wi.next_road = None;
                                        wi.next_flag = None;
                                    }
                                    if let Some(r) = self.roads.roads.get_mut(&road_id) {
                                        r.traffic_count += 1;
                                        if r.traffic_count >= 12 {
                                            r.is_donkey_road = true;
                                        }
                                    }
                                    let drop_coord = road.path[path_index];
                                    let next_facing = self.map.facing_between(w.coord, drop_coord);
                                    if let Some(wm) = self.workers.get_mut(&wid) {
                                        if wm.coord != drop_coord {
                                            wm.prev_coord = Some(wm.coord);
                                        }
                                        wm.coord = drop_coord;
                                        if let Some(f) = next_facing {
                                            wm.facing = f;
                                        }
                                        wm.task = WorkerTask::CarrierOnRoad {
                                            road_id,
                                            carrying: None,
                                            from_flag,
                                            to_flag,
                                            path_index,
                                            step_progress: 0,
                                            returning_to_center: true,
                                        };
                                    }
                                    continue;
                                }
                            }
                        }
                        let cur = road.path[path_index];
                        let target_idx = if to_flag == road.flag_b {
                            road.path.len() - 1
                        } else {
                            0
                        };
                        let look_idx = if path_index < target_idx {
                            path_index + 1
                        } else if path_index > target_idx {
                            path_index - 1
                        } else {
                            path_index
                        };
                        let next_facing = self
                            .map
                            .facing_between(cur, road.path[look_idx])
                            .or_else(|| self.map.facing_between(w.coord, cur));
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != cur {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = cur;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                            wm.task = WorkerTask::CarrierOnRoad {
                                road_id,
                                carrying: Some(ware_id),
                                from_flag,
                                to_flag,
                                path_index,
                                step_progress,
                                returning_to_center: false,
                            };
                        }
                    } else {
                        // Freier Traeger: pruefe beide Endfahnen auf abholbereite Waren (hoechste Prioritaet zuerst!)
                        let mut pickup: Option<(u8, WareId, FlagId, FlagId)> = None;
                        for (src_f, dst_f) in
                            [(road.flag_a, road.flag_b), (road.flag_b, road.flag_a)]
                        {
                            let dst_full = self
                                .roads
                                .flags
                                .get(&dst_f)
                                .is_some_and(|f| f.wares.len() >= MAX_WARES_PER_FLAG);
                            if let Some(flag) = self.roads.flags.get(&src_f) {
                                for &candidate_wid in &flag.wares {
                                    if let Some(wi) = self.wares.get(&candidate_wid)
                                        && wi.next_road == Some(road_id)
                                        && wi.next_flag == Some(dst_f)
                                    {
                                        let is_final = wi
                                            .destination
                                            .as_ref()
                                            .and_then(|d| self.buildings.get(&d.target_building()))
                                            .is_some_and(|b| b.flag_id == dst_f);
                                        if dst_full && !is_final {
                                            continue;
                                        }
                                        let prio =
                                            self.players[&w.owner].economy.transport_prio(wi.kind);
                                        if pickup.is_none_or(|(bp, bwid, _, _)| {
                                            (prio, std::cmp::Reverse(candidate_wid))
                                                > (bp, std::cmp::Reverse(bwid))
                                        }) {
                                            pickup = Some((prio, candidate_wid, src_f, dst_f));
                                        }
                                    }
                                }
                            }
                        }

                        if let Some((_, ware_id, src_f, dst_f)) = pickup {
                            if let Some(flag) = self.roads.flags.get_mut(&src_f) {
                                flag.wares.retain(|&id| id != ware_id);
                            }
                            if let Some(wi) = self.wares.get_mut(&ware_id) {
                                wi.location = WareLocation::CarriedByWorker { worker_id: wid };
                                wi.wait_reason = None;
                            }
                            let start_idx = if src_f == road.flag_a {
                                0
                            } else {
                                road.path.len() - 1
                            };
                            let start_coord = road.path[start_idx];
                            let look_idx = if src_f == road.flag_a {
                                (start_idx + 1).min(road.path.len() - 1)
                            } else {
                                start_idx.saturating_sub(1)
                            };
                            let next_facing = self
                                .map
                                .facing_between(start_coord, road.path[look_idx])
                                .or_else(|| self.map.facing_between(w.coord, start_coord));
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(wm.coord);
                                wm.coord = start_coord;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                                wm.task = WorkerTask::CarrierOnRoad {
                                    road_id,
                                    carrying: Some(ware_id),
                                    from_flag: src_f,
                                    to_flag: dst_f,
                                    path_index: start_idx,
                                    step_progress: 0,
                                    returning_to_center: false,
                                };
                            }
                        } else if returning_to_center {
                            let mid = road.path.len() / 2;
                            let prev_c = road.path[path_index];
                            if path_index < mid {
                                path_index += 1;
                            } else if path_index > mid {
                                path_index -= 1;
                            }
                            let next_c = road.path[path_index];
                            let next_facing = self.map.facing_between(prev_c, next_c);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(prev_c);
                                wm.coord = next_c;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                                wm.task = WorkerTask::CarrierOnRoad {
                                    road_id,
                                    carrying: None,
                                    from_flag,
                                    to_flag,
                                    path_index,
                                    step_progress: 0,
                                    returning_to_center: path_index != mid,
                                };
                            }
                        }
                    }
                }
                WorkerTask::OutdoorFieldWork {
                    building_id,
                    action,
                    home_coord,
                    target_coord,
                    path,
                    mut step_index,
                    mut step_progress,
                    mut stage,
                    mut action_ticks_left,
                    mut carrying_output,
                } => {
                    if !self.buildings.contains_key(&building_id) {
                        self.release_worker_to_warehouse(wid, w.owner);
                        continue;
                    }
                    if stage == 0 {
                        // Hinweg zum Arbeitsziel
                        step_progress += 1;
                        if step_progress >= 2 {
                            step_progress = 0;
                            step_index += 1;
                        }
                        if step_index >= path.len() {
                            stage = 1;
                            let next_facing = self.map.facing_between(w.coord, target_coord);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(target_coord);
                                wm.coord = target_coord;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                            }
                        } else {
                            let cur = path[step_index];
                            let look_target =
                                path.get(step_index + 1).copied().unwrap_or(target_coord);
                            let next_facing = self
                                .map
                                .facing_between(cur, look_target)
                                .or_else(|| self.map.facing_between(w.coord, cur));
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                if wm.coord != cur {
                                    wm.prev_coord = Some(wm.coord);
                                }
                                wm.coord = cur;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                            }
                        }
                    } else if stage == 1 {
                        // Sichtbare Arbeit vor Ort (Holzhacken, Pflanzen, Steine klopfen, Ernten, Jagen, Angeln)
                        action_ticks_left = action_ticks_left.saturating_sub(1);
                        if action_ticks_left == 0 {
                            carrying_output =
                                self.apply_outdoor_field_action(building_id, action, target_coord);
                            stage = 2;
                            step_index = path.len().saturating_sub(1);
                            step_progress = 0;
                            let look_back = if step_index > 0 {
                                path[step_index - 1]
                            } else {
                                home_coord
                            };
                            let next_facing = self.map.facing_between(target_coord, look_back);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(target_coord);
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                            }
                        }
                    } else {
                        // Rueckweg zum Gebaeude (mit Ertrag auf der Schulter!)
                        step_progress += 1;
                        if step_progress >= 2 {
                            step_progress = 0;
                            if step_index == 0 {
                                // Angekommen: Ware an Gebaeudefahne ablegen und wieder bereit fuer naechste Tour!
                                if let Some(ware) = carrying_output
                                    && let Some(b) = self.buildings.get(&building_id).cloned()
                                {
                                    self.spawn_produced_ware_at_flag(b.owner, b.flag_id, ware);
                                }
                                let next_facing = self.map.facing_between(w.coord, home_coord);
                                if let Some(wm) = self.workers.get_mut(&wid) {
                                    wm.prev_coord = Some(home_coord);
                                    wm.coord = home_coord;
                                    if let Some(f) = next_facing {
                                        wm.facing = f;
                                    }
                                    wm.task = WorkerTask::WorkingAtBuilding { building_id };
                                }
                                continue;
                            } else {
                                step_index -= 1;
                            }
                        }
                        let cur = path[step_index];
                        let look_target = if step_index > 0 {
                            path[step_index - 1]
                        } else {
                            home_coord
                        };
                        let next_facing = self
                            .map
                            .facing_between(cur, look_target)
                            .or_else(|| self.map.facing_between(w.coord, cur));
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != cur {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = cur;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                        }
                    }
                    if let Some(wm) = self.workers.get_mut(&wid) {
                        wm.task = WorkerTask::OutdoorFieldWork {
                            building_id,
                            action,
                            home_coord,
                            target_coord,
                            path,
                            step_index,
                            step_progress,
                            stage,
                            action_ticks_left,
                            carrying_output,
                        };
                    }
                }
                WorkerTask::GeologistSurveying {
                    center_flag,
                    mut remaining_ticks,
                    mut target,
                    mut waypoints,
                } => {
                    remaining_ticks = remaining_ticks.saturating_sub(1);
                    if remaining_ticks == 0 {
                        // Rohstoff am aktuellen Feld untersuchen & sichtbares Schild in den Boden stecken (#38)!
                        let mut found_kind = None;
                        let mut found_size = 1u8;
                        for c in self.map.tiles_in_radius(target, 2) {
                            if let Some(r) = self.map.tile_mut(c).and_then(|t| t.resource.as_mut())
                            {
                                r.discovered = true;
                                if r.amount > 0 && found_kind.is_none() {
                                    found_kind = Some(r.kind);
                                    found_size = if r.amount >= 12 {
                                        3
                                    } else if r.amount >= 6 {
                                        2
                                    } else {
                                        1
                                    };
                                }
                            }
                        }
                        self.resource_signs.retain(|s| s.coord != target);
                        self.resource_signs.push(ResourceSign {
                            coord: target,
                            owner: w.owner,
                            kind: found_kind,
                            size: found_size,
                            remaining_ticks: 2_400,
                        });
                        if let Some(rk) = found_kind {
                            self.push_message(
                                w.owner,
                                MessageCategory::Geology,
                                "Geologe fand Rohstoffe",
                                format!("Rohstofffund: {:?} (Groesse {found_size}/3).", rk),
                                Some(target),
                            );
                        }
                        if let Some(next_wp) = waypoints.pop() {
                            let old_c = target;
                            target = next_wp;
                            remaining_ticks = 18;
                            let next_facing = self.map.facing_between(old_c, target);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(old_c);
                                wm.coord = target;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                                wm.task = WorkerTask::GeologistSurveying {
                                    center_flag,
                                    remaining_ticks,
                                    target,
                                    waypoints,
                                };
                            }
                        } else {
                            self.release_worker_to_warehouse(wid, w.owner);
                        }
                    } else {
                        let next_facing = self.map.facing_between(w.coord, target);
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != target {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = target;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                            wm.task = WorkerTask::GeologistSurveying {
                                center_flag,
                                remaining_ticks,
                                target,
                                waypoints,
                            };
                        }
                    }
                }
                WorkerTask::ScoutExploring {
                    center_flag,
                    mut remaining_ticks,
                    mut target,
                    mut waypoints,
                } => {
                    remaining_ticks = remaining_ticks.saturating_sub(1);
                    if remaining_ticks == 0 {
                        if let Some(next_wp) = waypoints.pop() {
                            let old_c = target;
                            target = next_wp;
                            remaining_ticks = 16;
                            let next_facing = self.map.facing_between(old_c, target);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(old_c);
                                wm.coord = target;
                                if let Some(f) = next_facing {
                                    wm.facing = f;
                                }
                                wm.task = WorkerTask::ScoutExploring {
                                    center_flag,
                                    remaining_ticks,
                                    target,
                                    waypoints,
                                };
                            }
                        } else {
                            self.release_worker_to_warehouse(wid, w.owner);
                        }
                    } else {
                        let next_facing = self.map.facing_between(w.coord, target);
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != target {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = target;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                            wm.task = WorkerTask::ScoutExploring {
                                center_flag,
                                remaining_ticks,
                                target,
                                waypoints,
                            };
                        }
                    }
                }
                WorkerTask::DuelingAtFlag { .. } => {}
                WorkerTask::Attacking {
                    source_building,
                    target_building,
                    path,
                    mut step_index,
                    mut step_progress,
                } => {
                    step_progress += 1;
                    if step_progress >= 2 {
                        step_progress = 0;
                        step_index += 1;
                    }
                    if step_index >= path.len() {
                        self.resolve_building_assault(wid, source_building, target_building);
                    } else {
                        let cur = path[step_index.min(path.len() - 1)];
                        let look = path.get(step_index + 1).copied().unwrap_or(cur);
                        let next_facing = self
                            .map
                            .facing_between(cur, look)
                            .or_else(|| self.map.facing_between(w.coord, cur));
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != cur {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = cur;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                            wm.task = WorkerTask::Attacking {
                                source_building,
                                target_building,
                                path,
                                step_index,
                                step_progress,
                            };
                        }
                    }
                }
                WorkerTask::ReturningHome {
                    target_building,
                    path,
                    mut step_index,
                    mut step_progress,
                } => {
                    step_progress += 1;
                    if step_progress >= 2 {
                        step_progress = 0;
                        step_index += 1;
                    }
                    if step_index >= path.len() {
                        self.combat_stats.soldiers_returned += 1;
                        if let Some(b) = self.buildings.get_mut(&target_building)
                            && b.owner == w.owner
                            && let BuildingState::Active { garrison, .. } = &mut b.state
                        {
                            let b_coord = b.coord;
                            garrison.push(wid);
                            if let Some(wm) = self.workers.get_mut(&wid) {
                                wm.prev_coord = Some(wm.coord);
                                wm.coord = b_coord;
                                wm.task = WorkerTask::Garrisoned {
                                    building_id: target_building,
                                };
                            }
                        } else {
                            self.release_worker_to_warehouse(wid, w.owner);
                        }
                    } else {
                        let cur = path[step_index.min(path.len() - 1)];
                        let look = path.get(step_index + 1).copied().unwrap_or(cur);
                        let next_facing = self
                            .map
                            .facing_between(cur, look)
                            .or_else(|| self.map.facing_between(w.coord, cur));
                        if let Some(wm) = self.workers.get_mut(&wid) {
                            if wm.coord != cur {
                                wm.prev_coord = Some(wm.coord);
                            }
                            wm.coord = cur;
                            if let Some(f) = next_facing {
                                wm.facing = f;
                            }
                            wm.task = WorkerTask::ReturningHome {
                                target_building,
                                path,
                                step_index,
                                step_progress,
                            };
                        }
                    }
                }
                WorkerTask::ReturningToWarehouse { .. } => {
                    self.release_worker_to_warehouse(wid, w.owner);
                }
                WorkerTask::IdleAtWarehouse { .. }
                | WorkerTask::WorkingAtBuilding { .. }
                | WorkerTask::Garrisoned { .. } => {}
            }
        }
    }

    fn dispatch_specialist(&mut self, owner: PlayerId, flag_id: FlagId, kind: WorkerKind) {
        let Some(flag_coord) = self.roads.flags.get(&flag_id).map(|f| f.coord) else {
            self.reject(owner, "Fahne fuer Spezialisten nicht gefunden", None);
            return;
        };
        match self.try_recruit_worker_from_warehouse(owner, flag_id, kind) {
            Ok((_wh_id, wid)) => {
                let mut waypoints: Vec<TileCoord> = self
                    .map
                    .tiles_in_radius(
                        flag_coord,
                        if kind == WorkerKind::Geologist { 4 } else { 7 },
                    )
                    .into_iter()
                    .filter(|&c| {
                        c != flag_coord
                            && self
                                .map
                                .tile(c)
                                .is_some_and(|t| t.terrain.is_passable_land())
                    })
                    .step_by(if kind == WorkerKind::Geologist { 5 } else { 9 })
                    .take(5)
                    .collect();
                let first_target = waypoints.pop().unwrap_or(flag_coord);
                if let Some(w) = self.workers.get_mut(&wid) {
                    w.coord = flag_coord;
                    w.task = if kind == WorkerKind::Geologist {
                        WorkerTask::GeologistSurveying {
                            center_flag: flag_id,
                            remaining_ticks: 18,
                            target: first_target,
                            waypoints,
                        }
                    } else {
                        WorkerTask::ScoutExploring {
                            center_flag: flag_id,
                            remaining_ticks: 16,
                            target: first_target,
                            waypoints,
                        }
                    };
                }
            }
            Err(r) => self.reject(owner, format!("Spezialist nicht verfuegbar: {r:?}"), None),
        }
    }

    /// Startet eine sichtbare Aussenarbeit-Tour fuer Holzfäller, Förster, Steinmetz, Bauer, Jäger & Fischer (#36).
    fn try_start_outdoor_field_work(&mut self, bid: BuildingId, wid: WorkerId) -> bool {
        let Some(b) = self.buildings.get(&bid).cloned() else {
            return false;
        };
        let (action, target_opt) = match b.kind {
            BuildingKind::Woodcutter => (
                FieldActionKind::ChopTree,
                self.map.tiles_in_radius(b.coord, 6).into_iter().find(|&c| {
                    self.map
                        .tile(c)
                        .is_some_and(|t| matches!(t.object, types::MapObject::Tree { stage: 3 }))
                }),
            ),
            BuildingKind::Forester => (
                FieldActionKind::PlantTree,
                self.map.tiles_in_radius(b.coord, 6).into_iter().find(|&c| {
                    self.map.tile(c).is_some_and(|t| {
                        t.owner == Some(b.owner)
                            && t.terrain.is_fertile()
                            && t.object == types::MapObject::None
                            && t.building_id.is_none()
                            && t.flag_id.is_none()
                            && t.road_ids.iter().all(|r| r.is_none())
                    })
                }),
            ),
            BuildingKind::Quarry => (
                FieldActionKind::ChipStone,
                self.map.tiles_in_radius(b.coord, 6).into_iter().find(|&c| {
                    self.map.tile(c).is_some_and(|t| {
                        matches!(t.object, types::MapObject::Stone { remaining } if remaining > 0)
                    })
                }),
            ),
            BuildingKind::Farm => (
                FieldActionKind::PlowAndHarvestWheat,
                self.map.tiles_in_radius(b.coord, 3).into_iter().find(|&c| {
                    c != b.coord
                        && self.map.tile(c).is_some_and(|t| {
                            t.owner == Some(b.owner)
                                && t.terrain.is_fertile()
                                && t.building_id.is_none()
                                && t.flag_id.is_none()
                                && t.road_ids.iter().all(|r| r.is_none())
                                && matches!(
                                    t.object,
                                    types::MapObject::None | types::MapObject::Wheat { .. }
                                )
                        })
                }),
            ),
            BuildingKind::Hunter => (
                FieldActionKind::HuntWildlife,
                self.wildlife
                    .values()
                    .find(|wl| WorldMap::distance(b.coord, wl.coord) <= 8)
                    .map(|wl| wl.coord)
                    .or_else(|| {
                        self.map.tiles_in_radius(b.coord, 5).into_iter().find(|&c| {
                            c != b.coord
                                && self
                                    .map
                                    .tile(c)
                                    .is_some_and(|t| t.terrain.is_passable_land())
                        })
                    }),
            ),
            BuildingKind::Fisher => (
                FieldActionKind::CastFishingRod,
                self.map.tiles_in_radius(b.coord, 6).into_iter().find(|&c| {
                    self.map.tile(c).is_some_and(|t| {
                        t.terrain.is_passable_land()
                            && self.map.neighbors(c).into_iter().any(|(_, n)| {
                                self.map.tile(n).is_some_and(|nt| {
                                    nt.resource.is_some_and(|r| {
                                        r.kind == ResourceKind::Fish && r.amount > 0
                                    })
                                })
                            })
                    })
                }),
            ),
            _ => return false,
        };

        let Some(target) = target_opt else {
            return false;
        };

        // Kurzen direkten Schritt-Pfad ueber das Gelaende erzeugen (max 8 Schritte)
        let mut path = vec![b.coord];
        let mut cur = b.coord;
        for _ in 0..10 {
            if cur == target {
                break;
            }
            if let Some((_, next)) = self
                .map
                .neighbors(cur)
                .into_iter()
                .min_by_key(|&(_, n)| WorldMap::distance(n, target))
            {
                path.push(next);
                cur = next;
            } else {
                break;
            }
        }

        if let Some(w) = self.workers.get_mut(&wid) {
            w.task = WorkerTask::OutdoorFieldWork {
                building_id: bid,
                action,
                home_coord: b.coord,
                target_coord: target,
                path,
                step_index: 0,
                step_progress: 0,
                stage: 0,
                action_ticks_left: 16,
                carrying_output: None,
            };
            return true;
        }
        false
    }

    fn apply_outdoor_field_action(
        &mut self,
        bid: BuildingId,
        action: FieldActionKind,
        target: TileCoord,
    ) -> Option<WareKind> {
        let b = self.buildings.get(&bid).cloned()?;
        match action {
            FieldActionKind::ChopTree => {
                if self
                    .map
                    .tile(target)
                    .is_some_and(|t| matches!(t.object, types::MapObject::Tree { stage: 3 }))
                {
                    self.map.clear_object_at(target);
                    Some(WareKind::Wood)
                } else {
                    None
                }
            }
            FieldActionKind::PlantTree => {
                if let Some(t) = self.map.tile_mut(target)
                    && t.object == types::MapObject::None
                    && t.building_id.is_none()
                    && t.flag_id.is_none()
                {
                    t.object = types::MapObject::Tree { stage: 1 };
                    self.map.recompute_build_sites_around(target);
                }
                None
            }
            FieldActionKind::ChipStone => {
                let mut mined = false;
                let mut cleared = false;
                if let Some(t) = self.map.tile_mut(target)
                    && let types::MapObject::Stone { remaining } = &mut t.object
                    && *remaining > 0
                {
                    *remaining -= 1;
                    mined = true;
                    if *remaining == 0 {
                        cleared = true;
                    }
                }
                if cleared {
                    self.map.clear_object_at(target);
                }
                if mined { Some(WareKind::Stone) } else { None }
            }
            FieldActionKind::PlowAndHarvestWheat => {
                if let Some(t) = self.map.tile_mut(target) {
                    match t.object {
                        types::MapObject::Wheat { stage } if stage >= 3 => {
                            t.object = types::MapObject::Wheat { stage: 1 };
                            Some(WareKind::Grain)
                        }
                        _ => {
                            t.object = types::MapObject::Wheat { stage: 2 };
                            Some(WareKind::Grain)
                        }
                    }
                } else {
                    None
                }
            }
            FieldActionKind::HuntWildlife => {
                // Erlegt das naechste Wildtier in Reichweite (falls vorhanden) und liefert Fleisch
                let prey = self
                    .wildlife
                    .iter()
                    .find(|(_, wl)| WorldMap::distance(wl.coord, target) <= 2)
                    .map(|(&id, _)| id);
                if let Some(pid) = prey {
                    self.wildlife.remove(&pid);
                }
                let _ = b;
                Some(WareKind::Meat)
            }
            FieldActionKind::CastFishingRod => {
                let fish_tile = self.map.neighbors(target).into_iter().find_map(|(_, n)| {
                    self.map.tile(n).and_then(|nt| {
                        nt.resource
                            .filter(|r| r.kind == ResourceKind::Fish && r.amount > 0)
                            .map(|_| n)
                    })
                });
                if let Some(ft) = fish_tile
                    && let Some(r) = self.map.tile_mut(ft).and_then(|t| t.resource.as_mut())
                {
                    r.amount = r.amount.saturating_sub(1);
                    return Some(WareKind::Fish);
                }
                None
            }
        }
    }

    fn spawn_initial_wildlife(&mut self) {
        let kinds = [
            WildlifeKind::Rabbit,
            WildlifeKind::Deer,
            WildlifeKind::Fox,
            WildlifeKind::Sheep,
        ];
        let mut count = 0usize;
        let stride = ((self.map.width as usize * self.map.height as usize) / 14).max(17);
        for idx in (0..self.map.tiles.len()).step_by(stride) {
            if count >= 18 {
                break;
            }
            let t = &self.map.tiles[idx];
            if t.terrain.is_fertile() && t.building_id.is_none() && t.flag_id.is_none() {
                let x = (idx % self.map.width as usize) as u16;
                let y = (idx / self.map.width as usize) as u16;
                let id = self.next_wildlife_id;
                self.next_wildlife_id += 1;
                self.wildlife.insert(
                    id,
                    Wildlife {
                        id,
                        kind: kinds[count % kinds.len()],
                        coord: TileCoord::new(x, y),
                        prev_coord: None,
                        facing: Direction::East,
                        move_cooldown: 10 + (count as u8 % 10),
                        step_ticks_left: 0,
                    },
                );
                count += 1;
            }
        }
    }

    fn tick_wildlife(&mut self) {
        let ids: Vec<WildlifeId> = self.wildlife.keys().copied().collect();
        for id in ids {
            let Some(wl) = self.wildlife.get(&id).cloned() else {
                continue;
            };
            if wl.step_ticks_left > 0
                && let Some(m) = self.wildlife.get_mut(&id)
            {
                m.step_ticks_left -= 1;
            }
            if wl.move_cooldown > 0 {
                if let Some(m) = self.wildlife.get_mut(&id) {
                    m.move_cooldown -= 1;
                }
                continue;
            }
            let dir_idx = (self.rng.next_u64() % 6) as usize;
            let dir = Direction::ALL[dir_idx];
            let next_c = self.map.neighbor(wl.coord, dir).filter(|&n| {
                self.map.tile(n).is_some_and(|t| {
                    if wl.kind == WildlifeKind::Duck {
                        t.terrain.is_water()
                    } else {
                        t.terrain.is_passable_land() && t.building_id.is_none()
                    }
                })
            });
            if let Some(m) = self.wildlife.get_mut(&id) {
                if let Some(nc) = next_c {
                    m.prev_coord = Some(wl.coord);
                    m.coord = nc;
                    m.facing = dir;
                    m.step_ticks_left = 4;
                }
                m.move_cooldown = 18;
            }
        }
    }

    fn tick_resource_signs(&mut self) {
        for sign in &mut self.resource_signs {
            sign.remaining_ticks = sign.remaining_ticks.saturating_sub(1);
        }
        self.resource_signs.retain(|s| s.remaining_ticks > 0);
    }

    fn tick_active_duels(&mut self) {
        let duel_ids: Vec<u32> = self.active_duels.keys().copied().collect();
        for did in duel_ids {
            let Some(mut duel) = self.active_duels.remove(&did) else {
                continue;
            };
            duel.tick_phase = duel.tick_phase.wrapping_add(1);
            if !duel.tick_phase.is_multiple_of(4) {
                self.active_duels.insert(did, duel);
                continue;
            }
            let att_kind = self
                .workers
                .get(&duel.attacker_id)
                .map_or(WorkerKind::SoldierPrivate, |w| w.kind);
            let outcome = resolve_duel(&mut self.rng, att_kind, duel.defender_kind);
            if outcome.attacker_won {
                duel.defender_hp -= 2;
            } else {
                duel.attacker_hp -= 2;
            }

            if duel.defender_hp <= 0 {
                self.combat_stats.defenders_lost += 1;
                if let Some(def_wid) = duel.defender_id {
                    self.workers.remove(&def_wid);
                    if let Some(tb) = self.buildings.get_mut(&duel.target_building)
                        && let BuildingState::Active { garrison, .. } = &mut tb.state
                    {
                        garrison.retain(|&id| id != def_wid);
                    }
                } else if let Some(wh) = self
                    .buildings
                    .get_mut(&duel.target_building)
                    .and_then(|b| b.warehouse.as_mut())
                {
                    wh.take_worker(duel.defender_kind);
                }

                let remaining = self.count_defenders(duel.target_building);
                let att_owner = self.workers.get(&duel.attacker_id).map_or(0, |w| w.owner);
                if remaining == 0 {
                    self.capture_building(duel.target_building, att_owner, duel.attacker_id);
                } else if let Some(wm) = self.workers.get_mut(&duel.attacker_id) {
                    wm.task = WorkerTask::Attacking {
                        source_building: duel.source_building,
                        target_building: duel.target_building,
                        path: vec![duel.coord],
                        step_index: 0,
                        step_progress: 0,
                    };
                }
            } else if duel.attacker_hp <= 0 {
                self.combat_stats.attackers_lost += 1;
                self.workers.remove(&duel.attacker_id);
                if let Some(def_wid) = duel.defender_id
                    && let Some(wm) = self.workers.get_mut(&def_wid)
                {
                    wm.task = WorkerTask::Garrisoned {
                        building_id: duel.target_building,
                    };
                }
            } else {
                self.active_duels.insert(did, duel);
            }
        }
    }

    fn tick_projectiles(&mut self) {
        let pids: Vec<ProjectileId> = self.projectiles.keys().copied().collect();
        for pid in pids {
            let Some(mut proj) = self.projectiles.remove(&pid) else {
                continue;
            };
            proj.progress_pct = proj.progress_pct.saturating_add(12);
            if proj.progress_pct >= 100 {
                // Einschlag am feindlichen Militaergebaeude: eliminiert 1 Verteidiger (oder zerstoert leeres Gebaeude)
                let killed = if let Some(b) = self.buildings.get_mut(&proj.target_building)
                    && let BuildingState::Active { garrison, .. } = &mut b.state
                {
                    garrison.pop()
                } else {
                    None
                };
                if let Some(sid) = killed {
                    self.workers.remove(&sid);
                    self.combat_stats.defenders_lost += 1;
                    self.push_message(
                        proj.owner,
                        MessageCategory::Military,
                        "Katapult-Treffer!",
                        "Ein Katapultgeschoss hat einen feindlichen Verteidiger ausgeschaltet.",
                        Some(proj.to),
                    );
                } else if self
                    .buildings
                    .get(&proj.target_building)
                    .is_some_and(|b| b.kind.is_military())
                {
                    self.demolish_building(proj.owner, proj.target_building, true);
                }
            } else {
                self.projectiles.insert(pid, proj);
            }
        }
    }

    /// Speichert einen Statistik-Datenpunkt fuer alle Spieler (Issue #42).
    pub fn record_history_sample(&mut self) {
        let pids: Vec<PlayerId> = self.players.keys().copied().collect();
        for pid in pids {
            let land_tiles = self
                .map
                .tiles
                .iter()
                .filter(|t| t.owner == Some(pid))
                .count() as u32;
            let buildings = self.buildings.values().filter(|b| b.owner == pid).count() as u32;
            let mut wares = 0u32;
            let mut settlers = 0u32;
            let mut military = 0u32;
            let mut gold_coins = 0u32;
            let mut active_prod_count = 0u32;
            let mut working_prod_count = 0u32;

            for b in self.buildings.values().filter(|b| b.owner == pid) {
                if let Some(wh) = &b.warehouse {
                    wares += wh.wares.values().sum::<u32>();
                    gold_coins += wh.ware_count(WareKind::GoldCoin);
                    for (&wk, &cnt) in &wh.workers {
                        settlers += cnt;
                        if wk.is_soldier() {
                            military += cnt;
                        }
                    }
                }
                if let BuildingState::Active {
                    wait_reason,
                    garrison,
                    ..
                } = &b.state
                {
                    military += garrison.len() as u32;
                    if !b.kind.is_warehouse() && !b.kind.is_military() {
                        active_prod_count += 1;
                        if wait_reason.is_none() {
                            working_prod_count += 1;
                        }
                    }
                }
            }
            settlers += self.workers.values().filter(|w| w.owner == pid).count() as u32;
            wares += self.wares.values().filter(|w| w.owner == pid).count() as u32;
            let productivity_pct = (working_prod_count * 100)
                .checked_div(active_prod_count)
                .map_or(100, |v| v.min(100) as u8);

            if let Some(ps) = self.players.get_mut(&pid) {
                ps.history.push(PlayerHistoryPoint {
                    tick: self.tick,
                    land_tiles,
                    buildings,
                    settlers,
                    wares,
                    military,
                    gold_coins,
                    productivity_pct,
                });
                if ps.history.len() > 240 {
                    ps.history.remove(0);
                }
            }
        }
    }

    /// Startet eine Schiffsexpedition von einem Hafen zu einem Ziel-Hafenplatz (Issue #19).
    fn launch_expedition(
        &mut self,
        owner: PlayerId,
        harbor_id: BuildingId,
        target_harbor_spot: TileCoord,
    ) {
        if !self.map.harbors_allowed {
            self.reject(
                owner,
                "Hafenbau ist auf dieser Karte gesperrt",
                Some(BuildRejectionReason::HarborDisabledByScenario),
            );
            return;
        }
        let Some(harbor) = self.buildings.get(&harbor_id).cloned() else {
            self.reject(owner, "Starthafen nicht gefunden", None);
            return;
        };
        if harbor.owner != owner || harbor.kind != BuildingKind::Harbor {
            self.reject(owner, "Gebaeude ist kein eigener Hafen", None);
            return;
        }
        let Some(start_water) = find_adjacent_water(&self.map, harbor.coord) else {
            self.reject(owner, "Starthafen hat keinen Wasserzugang", None);
            return;
        };
        let Some(goal_water) = find_adjacent_water(&self.map, target_harbor_spot) else {
            self.reject(owner, "Zielkueste ist nicht ueber Wasser erreichbar", None);
            return;
        };
        let Some(path) = find_sea_path(&self.map, start_water, goal_water) else {
            self.reject(owner, "Keine Seeroute zur Zielkueste vorhanden", None);
            return;
        };
        let Some(ship_id) = self
            .ships
            .values()
            .find(|s| {
                s.owner == owner
                    && matches!(s.state, ShipState::IdleAtHarbor { .. })
                    && find_sea_path(&self.map, s.coord, goal_water).is_some()
            })
            .map(|s| s.id)
        else {
            self.reject(owner, "Kein freies Schiff im Hafen verfuegbar", None);
            return;
        };

        if let Some(ship) = self.ships.get_mut(&ship_id) {
            ship.state = ShipState::Expedition {
                from_harbor: harbor_id,
                target_harbor_spot,
                path,
                step_index: 0,
                step_progress: 0,
                builders_aboard: 1,
            };
        }
    }

    /// Verschifft eine Ware von `from_harbor` zu `to_harbor` ueber ein freies Schiff.
    pub fn try_load_ship_for_transfer(
        &mut self,
        from_harbor: BuildingId,
        to_harbor: BuildingId,
        ware: WareKind,
    ) -> bool {
        let (owner, from_coord, to_coord) = {
            let Some(a) = self.buildings.get(&from_harbor) else {
                return false;
            };
            let Some(b) = self.buildings.get(&to_harbor) else {
                return false;
            };
            (a.owner, a.coord, b.coord)
        };
        let Some(w1) = find_adjacent_water(&self.map, from_coord) else {
            return false;
        };
        let Some(w2) = find_adjacent_water(&self.map, to_coord) else {
            return false;
        };
        let Some(path) = find_sea_path(&self.map, w1, w2) else {
            return false;
        };
        let Some(ship_id) = self
            .ships
            .values()
            .find(|s| {
                s.owner == owner
                    && matches!(s.state, ShipState::IdleAtHarbor { .. })
                    && find_sea_path(&self.map, s.coord, w2).is_some()
            })
            .map(|s| s.id)
        else {
            return false;
        };

        let took = self
            .buildings
            .get_mut(&from_harbor)
            .and_then(|b| b.warehouse.as_mut())
            .is_some_and(|wh| wh.take_ware(ware));
        if !took {
            return false;
        }
        let wid = self.next_ware_id;
        self.next_ware_id += 1;
        self.wares.insert(
            wid,
            WareItem {
                id: wid,
                owner,
                kind: ware,
                location: WareLocation::OnShip { ship_id },
                destination: Some(WareDestination::Warehouse {
                    building_id: to_harbor,
                }),
                next_road: None,
                next_flag: None,
                wait_reason: None,
            },
        );
        if let Some(ship) = self.ships.get_mut(&ship_id) {
            ship.cargo_wares.push(wid);
            ship.state = ShipState::SailingCargo {
                from_harbor,
                to_harbor,
                path,
                step_index: 0,
                step_progress: 0,
            };
        }
        true
    }

    fn tick_ships(&mut self) {
        let ship_ids: Vec<ShipId> = self.ships.keys().copied().collect();
        for sid in ship_ids {
            let Some(ship) = self.ships.get(&sid).cloned() else {
                continue;
            };
            match ship.state {
                ShipState::IdleAtHarbor { .. } => {}
                ShipState::SailingCargo {
                    from_harbor,
                    to_harbor,
                    path,
                    mut step_index,
                    mut step_progress,
                } => {
                    step_progress += 1;
                    if step_progress >= 2 {
                        step_progress = 0;
                        step_index += 1;
                    }
                    if step_index >= path.len() {
                        // Zielhafen erreicht! Falls abgerissen, zum Starthafen umleiten (keine Fracht verschwindet!)
                        if let Some(wh) = self
                            .buildings
                            .get_mut(&to_harbor)
                            .and_then(|b| b.warehouse.as_mut())
                        {
                            for wid in &ship.cargo_wares {
                                if let Some(w) = self.wares.remove(wid) {
                                    wh.add_ware(w.kind, 1);
                                }
                            }
                            if let Some(sm) = self.ships.get_mut(&sid) {
                                sm.cargo_wares.clear();
                                sm.coord = *path.last().unwrap_or(&sm.coord);
                                sm.state = ShipState::IdleAtHarbor {
                                    harbor_id: to_harbor,
                                };
                            }
                        } else if let Some(wh) = self
                            .buildings
                            .get_mut(&from_harbor)
                            .and_then(|b| b.warehouse.as_mut())
                        {
                            for wid in &ship.cargo_wares {
                                if let Some(w) = self.wares.remove(wid) {
                                    wh.add_ware(w.kind, 1);
                                }
                            }
                            if let Some(sm) = self.ships.get_mut(&sid) {
                                sm.cargo_wares.clear();
                                sm.state = ShipState::IdleAtHarbor {
                                    harbor_id: from_harbor,
                                };
                            }
                        }
                    } else {
                        let cur = path[step_index];
                        let look = path.get(step_index + 1).copied().unwrap_or(cur);
                        let next_facing = self
                            .map
                            .facing_between(cur, look)
                            .or_else(|| self.map.facing_between(ship.coord, cur));
                        if let Some(sm) = self.ships.get_mut(&sid) {
                            if sm.coord != cur {
                                sm.prev_coord = Some(sm.coord);
                            }
                            sm.coord = cur;
                            if let Some(f) = next_facing {
                                sm.facing = f;
                            }
                            sm.state = ShipState::SailingCargo {
                                from_harbor,
                                to_harbor,
                                path,
                                step_index,
                                step_progress,
                            };
                        }
                    }
                }
                ShipState::Expedition {
                    from_harbor,
                    target_harbor_spot,
                    path,
                    mut step_index,
                    mut step_progress,
                    builders_aboard,
                } => {
                    step_progress += 1;
                    if step_progress >= 2 {
                        step_progress = 0;
                        step_index += 1;
                    }
                    if step_index >= path.len() {
                        // Aussenposten-Hafen auf der neuen Insel gruenden!
                        if let Some(new_harbor_id) =
                            self.found_expedition_harbor(ship.owner, target_harbor_spot)
                        {
                            if let Some(sm) = self.ships.get_mut(&sid) {
                                sm.coord = *path.last().unwrap_or(&sm.coord);
                                sm.state = ShipState::IdleAtHarbor {
                                    harbor_id: new_harbor_id,
                                };
                            }
                            self.push_message(
                                ship.owner,
                                MessageCategory::Maritime,
                                "Aussenposten gegruendet",
                                "Die Expedition hat einen neuen Hafen errichtet.",
                                Some(target_harbor_spot),
                            );
                        } else if let Some(sm) = self.ships.get_mut(&sid) {
                            sm.state = ShipState::IdleAtHarbor {
                                harbor_id: from_harbor,
                            };
                        }
                    } else {
                        let cur = path[step_index];
                        let look = path.get(step_index + 1).copied().unwrap_or(cur);
                        let next_facing = self
                            .map
                            .facing_between(cur, look)
                            .or_else(|| self.map.facing_between(ship.coord, cur));
                        if let Some(sm) = self.ships.get_mut(&sid) {
                            if sm.coord != cur {
                                sm.prev_coord = Some(sm.coord);
                            }
                            sm.coord = cur;
                            if let Some(f) = next_facing {
                                sm.facing = f;
                            }
                            sm.state = ShipState::Expedition {
                                from_harbor,
                                target_harbor_spot,
                                path,
                                step_index,
                                step_progress,
                                builders_aboard,
                            };
                        }
                    }
                }
            }
        }
    }

    fn found_expedition_harbor(&mut self, owner: PlayerId, spot: TileCoord) -> Option<BuildingId> {
        let flag_coord = self.map.neighbor(spot, Direction::SouthEast)?;
        let bid = self.next_building_id;
        self.next_building_id += 1;
        if let Some(t) = self.map.tile_mut(spot) {
            t.owner = Some(owner);
            t.building_id = Some(bid);
        }
        if let Some(ft) = self.map.tile_mut(flag_coord) {
            ft.owner = Some(owner);
        }
        let flag_id = self
            .roads
            .place_building_flag(&mut self.map, owner, flag_coord, bid)
            .ok()?;

        let mut wh = WarehouseState::default();
        wh.add_worker(WorkerKind::Helper, 4);
        wh.add_worker(WorkerKind::Builder, 1);

        self.buildings.insert(
            bid,
            Building {
                id: bid,
                owner,
                kind: BuildingKind::Harbor,
                coord: spot,
                flag_id,
                state: BuildingState::Active {
                    worker_assigned: None,
                    work_progress: 0,
                    inputs_stored: BTreeMap::new(),
                    inputs_in_transit: BTreeMap::new(),
                    toggle_output: false,
                    paused: false,
                    wait_reason: None,
                    coins_enabled: false,
                    garrison: Vec::new(),
                    occupied_once: true,
                },
                warehouse: Some(wh),
            },
        );
        recompute_territory(&mut self.map, &self.buildings);
        self.map.recompute_build_sites_around(spot);
        Some(bid)
    }

    pub fn available_attackers_for(&self, player: PlayerId) -> usize {
        self.buildings
            .values()
            .filter(|b| b.owner == player && b.kind.is_military())
            .map(|b| match &b.state {
                BuildingState::Active { garrison, .. } => garrison.len().saturating_sub(1),
                _ => 0,
            })
            .sum()
    }

    fn launch_attack(&mut self, attacker: PlayerId, target_building: BuildingId, count: u8) {
        let Some(target) = self.buildings.get(&target_building).cloned() else {
            self.reject(attacker, "Zielgebaeude nicht gefunden", None);
            return;
        };
        if target.owner == attacker {
            self.reject(
                attacker,
                "Eigenes Gebaeude kann nicht angegriffen werden",
                None,
            );
            return;
        }
        if !self.is_tile_explored_for(attacker, target.coord) {
            self.reject(
                attacker,
                "Unbekanntes Gebiet kann nicht angegriffen werden",
                None,
            );
            return;
        }

        // Buendnisbruch-Regel aus Siedler 2 anwenden!
        if self.relation(attacker, target.owner) == DiplomaticRelation::Allied {
            let all_players: Vec<PlayerId> = self.players.keys().copied().collect();
            apply_alliance_betrayal(&mut self.relations, &all_players, attacker, target.owner);
            self.push_message(
                target.owner,
                MessageCategory::Military,
                "Buendnis gebrochen!",
                "Ein bisheriger Verbuendeter greift unsere Siedlung an!",
                Some(target.coord),
            );
        }

        let mut remaining = count as usize;
        let mil_ids: Vec<BuildingId> = self
            .buildings
            .values()
            .filter(|b| b.owner == attacker && b.kind.is_military())
            .map(|b| b.id)
            .collect();

        for src_bid in mil_ids {
            if remaining == 0 {
                break;
            }
            let src_coord = self.buildings[&src_bid].coord;
            let mut dispatched = Vec::new();
            if let Some(b) = self.buildings.get_mut(&src_bid)
                && let BuildingState::Active { garrison, .. } = &mut b.state
            {
                // Mindestens 1 Soldat bleibt zur Verteidigung im Gebaeude.
                while garrison.len() > 1 && remaining > 0 {
                    if let Some(sid) = garrison.pop() {
                        dispatched.push(sid);
                        remaining -= 1;
                    }
                }
            }
            for sid in dispatched {
                self.combat_stats.soldiers_dispatched += 1;
                if let Some(w) = self.workers.get_mut(&sid) {
                    w.task = WorkerTask::Attacking {
                        source_building: src_bid,
                        target_building,
                        path: vec![src_coord, target.coord],
                        step_index: 0,
                        step_progress: 0,
                    };
                }
            }
        }
    }

    fn resolve_building_assault(
        &mut self,
        attacker_wid: WorkerId,
        source_building: BuildingId,
        target_building: BuildingId,
    ) {
        let Some(attacker) = self.workers.get(&attacker_wid).cloned() else {
            return;
        };
        let Some(target) = self.buildings.get(&target_building).cloned() else {
            self.send_soldier_home(attacker_wid, source_building, attacker.coord);
            return;
        };
        if target.owner == attacker.owner {
            self.send_soldier_home(attacker_wid, source_building, target.coord);
            return;
        }

        // Verteidiger suchen (bei Militaer aus garrison, bei HQ aus HQ-Lager)
        let defender_opt: Option<(Option<WorkerId>, WorkerKind)> = if target.kind.is_military() {
            if let BuildingState::Active { garrison, .. } = &target.state {
                garrison
                    .first()
                    .and_then(|&id| self.workers.get(&id).map(|w| (Some(id), w.kind)))
            } else {
                None
            }
        } else if target.kind == BuildingKind::Headquarters {
            target.warehouse.as_ref().and_then(|wh| {
                [
                    WorkerKind::SoldierGeneral,
                    WorkerKind::SoldierOfficer,
                    WorkerKind::SoldierSergeant,
                    WorkerKind::SoldierPrivateFirstClass,
                    WorkerKind::SoldierPrivate,
                ]
                .into_iter()
                .find(|&rk| wh.worker_count(rk) > 0)
                .map(|rk| (None, rk))
            })
        } else {
            None
        };

        if let Some((def_wid_opt, def_kind)) = defender_opt {
            // Sichtbares 1-gegen-1-Schwertduell vor der Fahne des Zielgebaeudes starten (#39)!
            let duel_coord = self
                .roads
                .flags
                .get(&target.flag_id)
                .map(|f| f.coord)
                .unwrap_or(target.coord);
            let duel_id = self.next_duel_id;
            self.next_duel_id += 1;
            if let Some(wm) = self.workers.get_mut(&attacker_wid) {
                wm.coord = duel_coord;
                wm.task = WorkerTask::DuelingAtFlag {
                    duel_id,
                    target_building,
                };
            }
            if let Some(def_wid) = def_wid_opt
                && let Some(dm) = self.workers.get_mut(&def_wid)
            {
                dm.coord = duel_coord;
                dm.task = WorkerTask::DuelingAtFlag {
                    duel_id,
                    target_building,
                };
            }
            self.active_duels.insert(
                duel_id,
                ActiveDuel {
                    id: duel_id,
                    coord: duel_coord,
                    target_building,
                    source_building,
                    attacker_id: attacker_wid,
                    defender_id: def_wid_opt,
                    defender_kind: def_kind,
                    attacker_hp: (3 + attacker.kind.soldier_rank().unwrap_or(1)) as i8,
                    defender_hp: (3 + def_kind.soldier_rank().unwrap_or(1)) as i8,
                    tick_phase: 0,
                },
            );
        } else {
            // Unverteidigtes Gebaeude sofort erobern!
            self.capture_building(target_building, attacker.owner, attacker_wid);
        }
    }

    fn count_defenders(&self, building_id: BuildingId) -> usize {
        let Some(b) = self.buildings.get(&building_id) else {
            return 0;
        };
        if b.kind.is_military() {
            match &b.state {
                BuildingState::Active { garrison, .. } => garrison.len(),
                _ => 0,
            }
        } else if b.kind == BuildingKind::Headquarters {
            b.warehouse.as_ref().map_or(0, |wh| {
                [
                    WorkerKind::SoldierPrivate,
                    WorkerKind::SoldierPrivateFirstClass,
                    WorkerKind::SoldierSergeant,
                    WorkerKind::SoldierOfficer,
                    WorkerKind::SoldierGeneral,
                ]
                .iter()
                .map(|&k| wh.worker_count(k) as usize)
                .sum()
            })
        } else {
            0
        }
    }

    fn capture_building(
        &mut self,
        target_building: BuildingId,
        new_owner: PlayerId,
        conqueror_wid: WorkerId,
    ) {
        let Some(old) = self.buildings.get(&target_building).cloned() else {
            return;
        };
        self.combat_stats.buildings_captured += 1;

        if old.kind == BuildingKind::Headquarters {
            // Hauptquartier erobert -> Verlierer besiegt!
            if let Some(ps) = self.players.get_mut(&old.owner) {
                ps.defeated = true;
            }
            self.demolish_building(new_owner, target_building, true);
            self.release_worker_to_warehouse(conqueror_wid, new_owner);
            self.push_message(
                new_owner,
                MessageCategory::Military,
                "Hauptquartier erobert!",
                "Das gegnerische Hauptquartier wurde eingenommen.",
                Some(old.coord),
            );
            return;
        }

        // Militaergebaeude wechselt den Besitzer!
        if let Some(b) = self.buildings.get_mut(&target_building) {
            b.owner = new_owner;
            if let BuildingState::Active {
                garrison,
                occupied_once,
                ..
            } = &mut b.state
            {
                garrison.clear();
                garrison.push(conqueror_wid);
                *occupied_once = true;
            }
        }
        if let Some(flag) = self.roads.flags.get_mut(&old.flag_id) {
            flag.owner = new_owner;
        }
        if let Some(wm) = self.workers.get_mut(&conqueror_wid) {
            wm.coord = old.coord;
            wm.task = WorkerTask::Garrisoned {
                building_id: target_building,
            };
        }

        recompute_territory(&mut self.map, &self.buildings);

        // Unterbrochene gegnerische Wege, die nicht mehr auf eigenem Gebiet liegen, sauber entfernen!
        let invalid_roads: Vec<RoadId> = self
            .roads
            .roads
            .values()
            .filter(|r| {
                r.path
                    .iter()
                    .any(|&c| self.map.tile(c).is_some_and(|t| t.owner != Some(r.owner)))
            })
            .map(|r| r.id)
            .collect();
        for rid in invalid_roads {
            if self.roads.remove_road(&mut self.map, rid).is_some() {
                self.on_road_removed(rid);
            }
        }

        // Gegnerische Baustellen auf verlorenem Gebiet abbrechen!
        let lost_sites: Vec<BuildingId> = self
            .buildings
            .values()
            .filter(|b| {
                b.owner == old.owner
                    && matches!(b.state, BuildingState::UnderConstruction { .. })
                    && self
                        .map
                        .tile(b.coord)
                        .is_some_and(|t| t.owner != Some(b.owner))
            })
            .map(|b| b.id)
            .collect();
        for bid in lost_sites {
            self.demolish_building(old.owner, bid, true);
        }

        self.push_message(
            new_owner,
            MessageCategory::Military,
            "Stuetzpunkt erobert!",
            "Ein feindlicher Aussenposten wurde uebernommen.",
            Some(old.coord),
        );
    }

    fn send_soldier_home(&mut self, wid: WorkerId, target_building: BuildingId, from: TileCoord) {
        let dest = self
            .buildings
            .get(&target_building)
            .map(|b| b.coord)
            .unwrap_or(from);
        if let Some(wm) = self.workers.get_mut(&wid) {
            wm.task = WorkerTask::ReturningHome {
                target_building,
                path: vec![from, dest],
                step_index: 0,
                step_progress: 0,
            };
        }
    }

    /// Aktualisiert den Fog of War fuer alle Spieler (Unterscheidet Unexplored / Explored / Visible).
    pub fn recompute_all_fog(&mut self) {
        let player_ids: Vec<PlayerId> = self.players.keys().copied().collect();
        for pid in player_ids {
            if let Some(ps) = self.players.get_mut(&pid) {
                ps.fog.decay_visible_to_explored();
            }
            let mut sources: Vec<(TileCoord, u8)> = Vec::new();
            for b in self.buildings.values() {
                if b.owner == pid {
                    let r = building_spec(b.kind).vision_radius;
                    sources.push((b.coord, r));
                }
            }
            for w in self.workers.values() {
                if w.owner == pid {
                    let r = match w.kind {
                        WorkerKind::Scout => 7,
                        _ if w.kind.is_soldier() => 4,
                        _ => 2,
                    };
                    sources.push((w.coord, r));
                }
            }
            for s in self.ships.values() {
                if s.owner == pid {
                    sources.push((s.coord, 6));
                }
            }
            for (center, radius) in sources {
                let vis = self.map.tiles_in_radius(center, radius);
                if let Some(ps) = self.players.get_mut(&pid) {
                    for c in vis {
                        ps.fog.set_visible(c);
                    }
                }
            }
        }
    }

    fn evaluate_scenario_and_victory(&mut self) {
        if self.scenario.outcome.is_some() {
            return;
        }

        // 1. Szenario-Ereignisse auswerten (idempotent ueber `fired_events`!)
        if let Some(def) = self.scenario.active.clone() {
            for ev in def.events {
                if self.scenario.fired_events.contains(&ev.id) {
                    continue;
                }
                let triggered = match ev.trigger {
                    ScenarioTrigger::AtTick { tick: t } => self.tick >= t,
                    ScenarioTrigger::BuildingCompleted { player, kind } => {
                        self.buildings.values().any(|b| {
                            b.owner == player
                                && b.kind == kind
                                && matches!(b.state, BuildingState::Active { .. })
                        })
                    }
                    ScenarioTrigger::WareProduced {
                        player,
                        ware,
                        total_amount,
                    } => {
                        self.players
                            .get(&player)
                            .and_then(|ps| ps.produced_totals.get(&ware).copied())
                            .unwrap_or(0)
                            >= total_amount
                    }
                    ScenarioTrigger::TileOwned { player, coord } => self
                        .map
                        .tile(coord)
                        .is_some_and(|t| t.owner == Some(player)),
                };
                if triggered {
                    self.scenario.fired_events.insert(ev.id.clone());
                    match ev.action {
                        scenario::ScenarioAction::ShowMessage {
                            title,
                            body,
                            location,
                        } => {
                            self.push_message(0, MessageCategory::Scenario, title, body, location);
                        }
                        scenario::ScenarioAction::UnlockBuilding { kind } => {
                            self.scenario.unlocked_buildings.insert(kind);
                            self.push_message(
                                0,
                                MessageCategory::Scenario,
                                format!("{} freigeschaltet", building_spec(kind).name_de),
                                "Ein neuer Gebaeudetyp steht nun zur Verfuegung.",
                                None,
                            );
                        }
                        scenario::ScenarioAction::SetVictoryCondition { condition } => {
                            self.scenario.current_victory = Some(condition);
                        }
                        scenario::ScenarioAction::DeclareVictory { winner } => {
                            self.scenario.outcome = Some(MatchOutcome {
                                winner: Some(winner),
                                reason: "Szenarioziel erreicht".into(),
                                finished_at_tick: self.tick,
                                unlocked_scenario: def.unlocks_next_scenario.clone(),
                            });
                            return;
                        }
                        scenario::ScenarioAction::DeclareDefeat { player } => {
                            if let Some(ps) = self.players.get_mut(&player) {
                                ps.defeated = true;
                            }
                            self.scenario.outcome = Some(MatchOutcome {
                                winner: None,
                                reason: "Niederlage im Szenario".into(),
                                finished_at_tick: self.tick,
                                unlocked_scenario: None,
                            });
                            return;
                        }
                    }
                }
            }
        }

        // 2. Siegbedingung pruefen
        let Some(victory) = self.scenario.current_victory else {
            return;
        };
        let unlocked_next = self
            .scenario
            .active
            .as_ref()
            .and_then(|d| d.unlocks_next_scenario.clone());

        match victory {
            VictoryCondition::ConquerAll => {
                if self.players.len() > 1 {
                    let alive: Vec<PlayerId> = self
                        .players
                        .iter()
                        .filter(|(_, ps)| !ps.defeated)
                        .map(|(&pid, _)| pid)
                        .collect();
                    if alive.len() == 1 {
                        self.scenario.outcome = Some(MatchOutcome {
                            winner: Some(alive[0]),
                            reason: "Alle Gegner besiegt".into(),
                            finished_at_tick: self.tick,
                            unlocked_scenario: unlocked_next,
                        });
                    }
                }
            }
            VictoryCondition::TerritoryPercent(pct) => {
                let land_total = self
                    .map
                    .tiles
                    .iter()
                    .filter(|t| t.terrain.is_passable_land())
                    .count()
                    .max(1);
                for &pid in self.players.keys() {
                    let owned = self
                        .map
                        .tiles
                        .iter()
                        .filter(|t| t.owner == Some(pid))
                        .count();
                    if (owned * 100) / land_total >= pct as usize {
                        self.scenario.outcome = Some(MatchOutcome {
                            winner: Some(pid),
                            reason: format!("{pct}% der Landflaeche kontrolliert"),
                            finished_at_tick: self.tick,
                            unlocked_scenario: unlocked_next,
                        });
                        break;
                    }
                }
            }
            VictoryCondition::BuildTargetBuilding(kind) => {
                for b in self.buildings.values() {
                    if b.kind == kind && matches!(b.state, BuildingState::Active { .. }) {
                        self.scenario.outcome = Some(MatchOutcome {
                            winner: Some(b.owner),
                            reason: format!(
                                "Zielgebaeude {} errichtet",
                                building_spec(kind).name_de
                            ),
                            finished_at_tick: self.tick,
                            unlocked_scenario: unlocked_next,
                        });
                        break;
                    }
                }
            }
            VictoryCondition::ReachPortal(coord) => {
                if let Some(owner) = self.map.tile(coord).and_then(|t| t.owner) {
                    self.scenario.outcome = Some(MatchOutcome {
                        winner: Some(owner),
                        reason: "Portal erreicht und beansprucht".into(),
                        finished_at_tick: self.tick,
                        unlocked_scenario: unlocked_next,
                    });
                }
            }
            VictoryCondition::ProduceWares { ware, amount } => {
                for (&pid, ps) in &self.players {
                    if ps.produced_totals.get(&ware).copied().unwrap_or(0) >= amount {
                        self.scenario.outcome = Some(MatchOutcome {
                            winner: Some(pid),
                            reason: format!("{amount}x {} hergestellt", ware.display_de()),
                            finished_at_tick: self.tick,
                            unlocked_scenario: unlocked_next,
                        });
                        break;
                    }
                }
            }
        }
    }

    /// Berechnet die vollstaendige Warenbilanz (Issue #12 Invariante).
    pub fn ware_balance(&self) -> WareBalance {
        let mut in_warehouses = 0u64;
        let mut in_buildings = 0u64;

        for b in self.buildings.values() {
            if let Some(wh) = &b.warehouse {
                in_warehouses += wh.wares.values().map(|&v| v as u64).sum::<u64>();
            }
            match &b.state {
                BuildingState::UnderConstruction {
                    planks_delivered,
                    stones_delivered,
                    ..
                } => {
                    in_buildings += (*planks_delivered as u64) + (*stones_delivered as u64);
                }
                BuildingState::Active { inputs_stored, .. } => {
                    in_buildings += inputs_stored.values().map(|&v| v as u64).sum::<u64>();
                }
            }
        }

        let mut on_flags = 0u64;
        let mut carried = 0u64;
        let mut on_ships = 0u64;
        for w in self.wares.values() {
            match w.location {
                WareLocation::AtFlag { .. } => on_flags += 1,
                WareLocation::CarriedByWorker { .. } => carried += 1,
                WareLocation::OnShip { .. } => on_ships += 1,
                WareLocation::StoredInWarehouse { .. }
                | WareLocation::DeliveredToBuilding { .. }
                | WareLocation::Consumed => {}
            }
        }

        WareBalance {
            initial_stock: self.initial_ware_count,
            produced: self.total_produced_wares,
            consumed: self.total_consumed_wares,
            in_warehouses,
            on_flags,
            carried,
            on_ships,
            in_buildings,
        }
    }

    /// Deterministischer 64-Bit-Zustandshash (identisch auf nativ & WebAssembly!).
    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        h.write_u64(self.tick);
        for s in self.rng.state() {
            h.write_u64(s);
        }
        self.map.hash_into(&mut h);
        self.roads.hash_into(&mut h);
        h.write_u64(self.initial_ware_count);
        h.write_u64(self.total_produced_wares);
        h.write_u64(self.total_consumed_wares);

        for (&bid, b) in &self.buildings {
            h.write_u32(bid);
            h.write_u8(b.owner);
            h.write_u8(b.kind as u8);
            match &b.state {
                BuildingState::UnderConstruction {
                    planks_delivered,
                    stones_delivered,
                    work_done,
                    ..
                } => {
                    h.write_u8(0);
                    h.write_u8(*planks_delivered);
                    h.write_u8(*stones_delivered);
                    h.write_u32(*work_done);
                }
                BuildingState::Active {
                    work_progress,
                    paused,
                    occupied_once,
                    inputs_stored,
                    garrison,
                    ..
                } => {
                    h.write_u8(1);
                    h.write_u32(*work_progress);
                    h.write_bool(*paused);
                    h.write_bool(*occupied_once);
                    for (&wk, &cnt) in inputs_stored {
                        h.write_u8(wk as u8);
                        h.write_u8(cnt);
                    }
                    h.write_u32(garrison.len() as u32);
                }
            }
            if let Some(wh) = &b.warehouse {
                for (&wk, &cnt) in &wh.wares {
                    h.write_u8(wk as u8);
                    h.write_u32(cnt);
                }
                for (&wk, &cnt) in &wh.workers {
                    h.write_u8(wk as u8);
                    h.write_u32(cnt);
                }
            }
        }
        for (&wid, w) in &self.wares {
            h.write_u32(wid);
            h.write_u8(w.kind as u8);
            match w.location {
                WareLocation::AtFlag { flag_id } => {
                    h.write_u8(1);
                    h.write_u32(flag_id);
                }
                WareLocation::CarriedByWorker { worker_id } => {
                    h.write_u8(2);
                    h.write_u32(worker_id);
                }
                WareLocation::OnShip { ship_id } => {
                    h.write_u8(3);
                    h.write_u32(ship_id);
                }
                _ => h.write_u8(0),
            }
        }
        for (&wid, wk) in &self.workers {
            h.write_u32(wid);
            h.write_u8(wk.kind as u8);
            h.write_u16(wk.coord.x);
            h.write_u16(wk.coord.y);
        }
        for (&sid, ship) in &self.ships {
            h.write_u32(sid);
            h.write_u16(ship.coord.x);
            h.write_u16(ship.coord.y);
            h.write_u32(ship.cargo_wares.len() as u32);
        }
        for (&wid, wl) in &self.wildlife {
            h.write_u32(wid);
            h.write_u8(wl.kind as u8);
            h.write_u16(wl.coord.x);
            h.write_u16(wl.coord.y);
        }
        for (&did, duel) in &self.active_duels {
            h.write_u32(did);
            h.write_u8(duel.tick_phase);
            h.write_i32(duel.attacker_hp as i32);
            h.write_i32(duel.defender_hp as i32);
        }
        for (&pid, proj) in &self.projectiles {
            h.write_u32(pid);
            h.write_u8(proj.progress_pct);
        }
        h.write_u32(self.resource_signs.len() as u32);
        h.finish()
    }
}
