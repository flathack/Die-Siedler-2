//! `wasm-bindgen` browser bridge for Die Siedler II HD Remake.

use js_sys::{Float32Array, Uint8Array, Uint16Array, Uint32Array};
use s2_ai::{
    AI_GOLDEN_BENCHMARK_TICKS, AI_GOLDEN_SCENARIO_HASH, AiController, build_ai_scenario_world,
    run_ai_determinism_scenario,
};
use s2_formats::{
    ArchiveItem, BobFile, DetectedFormat, GerFile, GouraudTable, IffImage, LstArchive, Palette256,
    RtxMission, SoundEntry, UndergroundResource, WldMap, XmidiSong,
};
use s2_render::atlas::{
    RenderBuildingKind, RenderConstructionStage, RenderCropStage, RenderProfession, RenderSignKind,
    RenderSoldierRank,
};
use s2_render::{
    Camera2D, ShowcaseProp, ShowcasePropKind, build_entity_instances_culled,
    build_entity_instances_for_player, build_entity_instances_with_props, build_particle_emitters,
    build_road_mesh, build_terrain_mesh, build_terrain_mesh_for_player, build_terrain_mesh_visible,
    node_world_pos, pick_terrain_exact,
};
use s2_sim::{
    BiomeKind, BuildingKind, BuildingSite, CampaignKind, CampaignProgress, Economy, EditorBrush,
    ExpeditionCommand, FreePlayState, GOLDEN_10K_STATE_HASH, GameArchive, GameSpeed, HexDir,
    HexNode, MaritimeState, MatchConfig, MilitaryState, Nation, OutdoorRole, OutdoorState,
    RoadKind, SIM_TICK_MS, ShipKind, ShipPurpose, SimCommand, SimWorld, StorageItem, Tool, Ware,
    WareDestination, WareType, apply_editor_brush, build_road_auto, build_road_steps,
    command_expedition, demolish_road, export_world_wld, find_sea_route, fire_catapult,
    harbor_sea_node, import_world_wld, launch_attack, objective_met, place_flag_entity,
    populate_outdoor_demo, run_10k_determinism_benchmark, start_campaign_mission, start_expedition,
    step_military_tick, step_toroidal, validate_start,
};
use serde::Serialize;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct AssetInspectReport {
    format: String,
    summary: String,
    title: Option<String>,
    width: Option<u16>,
    height: Option<u16>,
    items: Option<usize>,
}

#[derive(Serialize)]
struct NationEconomySummary {
    player: u8,
    nation: String,
    style: String,
    buildings: usize,
    completed_buildings: usize,
    buildings_by_kind: BTreeMap<String, usize>,
    soldiers: u32,
    soldiers_recruited: u32,
    produced: BTreeMap<String, u32>,
    tools_produced: BTreeMap<String, u32>,
    storage_wares: BTreeMap<String, u32>,
    storage_professions: BTreeMap<String, u32>,
}

#[derive(Serialize)]
struct EconomySummary {
    active: bool,
    buildings: usize,
    completed_buildings: usize,
    jobs: usize,
    rejected_deliveries: u32,
    jobs_created: u32,
    deliveries_completed: u32,
    nations: Vec<NationEconomySummary>,
}

#[derive(Serialize)]
struct OutdoorAgentSummary {
    id: u32,
    player: u8,
    role: u8,
    role_name: String,
    state: String,
    dir: u8,
    current: [u16; 2],
    next: [u16; 2],
    goal: [u16; 2],
    progress_permille: u16,
    speed_permille: u16,
    work_ticks: u32,
}

#[derive(Serialize)]
struct FieldSummary {
    x: u16,
    y: u16,
    player: u8,
    stage: u8,
    stage_name: String,
    ticks_in_stage: u32,
}

#[derive(Serialize)]
struct SignSummary {
    x: u16,
    y: u16,
    resource: u8,
    resource_name: String,
    size: u8,
    size_name: String,
}

#[derive(Serialize)]
struct OutdoorStatsSummary {
    trees_planted: u32,
    trees_felled: u32,
    fields_harvested: u32,
    granite_mined: u32,
    fish_caught: u32,
    wildlife_hunted: u32,
    signs_placed: u32,
    tiles_revealed: u32,
    sites_leveled: u32,
}

#[derive(Serialize)]
struct OutdoorSummary {
    active: bool,
    agent_count: usize,
    agents: Vec<OutdoorAgentSummary>,
    fields: Vec<FieldSummary>,
    signs: Vec<SignSummary>,
    falling_trees: usize,
    explored_tiles: u32,
    width: u16,
    height: u16,
    scaffolds: Vec<u8>,
    stats: OutdoorStatsSummary,
}

#[derive(Serialize)]
struct MilitaryBuildingSummary {
    id: u32,
    player: u8,
    kind: u8,
    kind_name: String,
    x: u16,
    y: u16,
    soldiers: u8,
    garrison: Vec<u8>,
    gold_supply: bool,
    is_catapult: bool,
    ammo: u8,
}

#[derive(Serialize)]
struct DuelSummary {
    id: u32,
    attacker: u8,
    defender: u8,
    target_building: u32,
    attacker_pool: Vec<u8>,
    defender_pool: Vec<u8>,
    exchanges: u32,
    resolved: bool,
    outcome: String,
}

#[derive(Serialize)]
struct ShotSummary {
    id: u32,
    owner: u8,
    target_building: u32,
    ticks_left: u32,
    total_ticks: u32,
    will_hit: bool,
}

#[derive(Serialize)]
struct RuinSummary {
    x: u16,
    y: u16,
    former_owner: u8,
    was_headquarters: bool,
    smoke_ticks_left: u32,
}

#[derive(Serialize)]
struct SlidersSummary {
    defense_ratio: u8,
    attack_strength: u8,
    occupation_inland: u8,
    occupation_border_front: u8,
}

#[derive(Serialize)]
struct MilitarySummary {
    active: bool,
    border_stones: u32,
    unknown_tiles: u32,
    explored_tiles: u32,
    active_tiles: u32,
    ghost_buildings: u32,
    sliders: Vec<SlidersSummary>,
    buildings: Vec<MilitaryBuildingSummary>,
    duels: Vec<DuelSummary>,
    shots: Vec<ShotSummary>,
    ruins: Vec<RuinSummary>,
    defeated: Vec<bool>,
    promotions: u32,
    duels_started: u32,
    duels_resolved: u32,
    buildings_captured: u32,
    buildings_razed: u32,
    catapult_shots: u32,
    catapult_hits: u32,
    catapult_misses: u32,
    tick: u64,
}

#[derive(Serialize)]
struct MaritimeHarborSummary {
    building_id: u32,
    player: u8,
    x: u16,
    y: u16,
    sea_x: Option<u16>,
    sea_y: Option<u16>,
    boards: u16,
    granite: u16,
    builders: u16,
}

#[derive(Serialize)]
struct ShipSummary {
    id: u32,
    owner: u8,
    kind: u8,
    kind_name: String,
    x: u16,
    y: u16,
    next_x: u16,
    next_y: u16,
    heading: u8,
    progress_permille: u16,
    docked_harbor: Option<u32>,
    purpose: String,
    cargo_len: usize,
    returning: bool,
}

#[derive(Serialize)]
struct ExpeditionSummary {
    id: u32,
    player: u8,
    harbor_id: u32,
    state: String,
    boards: u8,
    granite: u8,
    builder: bool,
    ship_id: Option<u32>,
    colony_harbor_id: Option<u32>,
    heading: Option<u8>,
    origin_sea_x: u16,
    origin_sea_y: u16,
}

#[derive(Serialize)]
struct MaritimeSummary {
    active: bool,
    ships: Vec<ShipSummary>,
    expeditions: Vec<ExpeditionSummary>,
    harbors: Vec<MaritimeHarborSummary>,
    ships_built: u32,
    rowboats_built: u32,
    trade_voyages: u32,
    wares_delivered: u32,
    professions_delivered: u32,
    expeditions_started: u32,
    colonies_founded: u32,
    expeditions_returned: u32,
}

#[derive(Serialize)]
struct BuildingInspectorSummary {
    id: u32,
    player: u8,
    kind: u8,
    kind_name: String,
    x: u16,
    y: u16,
    built: bool,
    paused: bool,
    worker: String,
    required_tool: String,
    productivity_percent: u32,
    production_count: u32,
    gold_supply: bool,
    inputs: BTreeMap<String, u16>,
    outputs: BTreeMap<String, u16>,
    is_storage: bool,
    storage_wares: BTreeMap<String, u16>,
    storage_professions: BTreeMap<String, u16>,
    locked_wares: Vec<String>,
    released_wares: Vec<String>,
    locked_professions: Vec<String>,
    released_professions: Vec<String>,
    harbor_expedition_id: Option<u32>,
    harbor_expedition_state: Option<String>,
}

#[derive(Serialize)]
struct MinimapBuilding {
    id: u32,
    x: u16,
    y: u16,
    kind: u8,
    player: u8,
}

#[derive(Serialize)]
struct MinimapData {
    width: u16,
    height: u16,
    terrain: Vec<u8>,
    owner: Vec<u8>,
    buildings: Vec<MinimapBuilding>,
    flags: Vec<[u16; 2]>,
    roads: Vec<Vec<[u16; 2]>>,
}

#[derive(Serialize)]
struct UiBuildingEntry {
    id: u32,
    player: u8,
    kind_name: String,
    x: u16,
    y: u16,
    built: bool,
}

#[derive(Serialize)]
struct UiMeta {
    tool_names: Vec<String>,
    tool_orders: Vec<u16>,
    tool_priority: Vec<String>,
    transport_priority: Vec<String>,
    sliders: Vec<SlidersSummary>,
    buildings: Vec<UiBuildingEntry>,
}

#[wasm_bindgen]
pub struct WasmGameEngine {
    world: SimWorld,
    ai: AiController,
    camera: Camera2D,
    terrain_dirty: bool,
    cached_terrain: Vec<f32>,
    map_title: String,
    show_sites: bool,
    showcase_props: Vec<ShowcaseProp>,
    ai_settlement_enabled: bool,
    campaign_progress: CampaignProgress,
    campaign_current: Option<(CampaignKind, u8)>,
    free_play_state: Option<FreePlayState>,
    split_mode: bool,
    camera2: Camera2D,
    editor_mode: bool,
}

#[wasm_bindgen]
impl WasmGameEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(width: u16, height: u16, seed_lo: u32, seed_hi: u32) -> Self {
        let seed = ((seed_hi as u64) << 32) | (seed_lo as u64);
        let world = SimWorld::generate_standalone_island(width, height, seed);
        let ai = AiController::new(1);
        let mut camera = Camera2D::new(1280.0, 720.0);
        if let Some(&(_, _, hq)) = world.hq_nodes.first() {
            let (hx, hy) = node_world_pos(hq.x, hq.y, world.heights[hq.index(world.width)]);
            camera.center_x = hx;
            camera.center_y = hy;
        }
        let cached_terrain = build_terrain_mesh(&world);
        Self {
            world,
            ai,
            camera,
            terrain_dirty: false,
            cached_terrain,
            map_title: "Standalone HD Insel".to_string(),
            show_sites: false,
            showcase_props: Vec::new(),
            ai_settlement_enabled: false,
            campaign_progress: CampaignProgress::default(),
            campaign_current: None,
            free_play_state: None,
            split_mode: false,
            camera2: Camera2D::new(1280.0, 720.0),
            editor_mode: false,
        }
    }

    /// Load a binary `.WLD` / `.SWD` map directly in the browser (0 bytes uploaded) and reset simulation.
    pub fn load_wld_bytes(&mut self, wld_bytes: &[u8], seed_lo: u32) -> Result<String, JsValue> {
        let map = WldMap::parse(wld_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let title = if map.title.is_empty() {
            "Unbenannte WLD-Karte".to_string()
        } else {
            map.title.clone()
        };
        self.world = SimWorld::from_wld_map(&map, seed_lo as u64);
        if let Some(&(_, _, hq)) = self.world.hq_nodes.first() {
            let (hx, hy) =
                node_world_pos(hq.x, hq.y, self.world.heights[hq.index(self.world.width)]);
            self.camera.center_x = hx;
            self.camera.center_y = hy;
        } else {
            let mid_x = self.world.width / 2;
            let mid_y = self.world.height / 2;
            let (mx, my) = node_world_pos(mid_x, mid_y, 5);
            self.camera.center_x = mx;
            self.camera.center_y = my;
        }
        self.cached_terrain = build_terrain_mesh(&self.world);
        self.terrain_dirty = false;
        self.showcase_props.clear();
        self.map_title = title.clone();
        self.campaign_current = None;
        self.free_play_state = None;
        self.editor_mode = false;
        self.split_mode = false;
        Ok(title)
    }

    pub fn map_title(&self) -> String {
        self.map_title.clone()
    }

    pub fn sim_tick_ms(&self) -> u32 {
        SIM_TICK_MS
    }

    pub fn tick_count(&self) -> f64 {
        self.world.tick as f64
    }

    pub fn map_width(&self) -> u16 {
        self.world.width
    }

    pub fn map_height(&self) -> u16 {
        self.world.height
    }

    pub fn step_tick(&mut self) {
        let cmds = if self.ai_settlement_enabled {
            self.ai.poll_commands(&self.world)
        } else {
            self.ai.poll_commands_legacy(&self.world)
        };
        for cmd in cmds {
            self.world.apply_command(cmd);
        }
        self.world.step_tick();
    }

    pub fn step_ticks(&mut self, count: u32) {
        for _ in 0..count {
            self.step_tick();
        }
    }

    pub fn state_hash_hex(&self) -> String {
        format!("{:016X}", self.world.state_hash64())
    }

    pub fn set_viewport(&mut self, width: f32, height: f32) {
        self.camera.viewport_w = width.max(1.0);
        self.camera.viewport_h = height.max(1.0);
    }

    pub fn pan_camera(&mut self, dx_screen: f32, dy_screen: f32) {
        self.camera.center_x -= dx_screen / self.camera.zoom;
        self.camera.center_y -= dy_screen / self.camera.zoom;
    }

    pub fn zoom_at_cursor(&mut self, screen_x: f32, screen_y: f32, factor: f32) {
        self.camera.zoom_at_cursor(screen_x, screen_y, factor);
    }

    pub fn camera_state(&self) -> Float32Array {
        Float32Array::from(
            [
                self.camera.center_x,
                self.camera.center_y,
                self.camera.zoom,
                self.camera.viewport_w,
                self.camera.viewport_h,
            ]
            .as_slice(),
        )
    }

    /// Compute `[pan, gain]` for a positional sound emitted at hex vertex `(x, y)`.
    pub fn spatial_audio_at_node(&self, x: u16, y: u16) -> Float32Array {
        let cx = x.min(self.world.width.saturating_sub(1));
        let cy = y.min(self.world.height.saturating_sub(1));
        let elev = self.world.heights[HexNode::new(cx, cy).index(self.world.width)];
        let (wx, wy) = node_world_pos(cx, cy, elev);
        let sp = self.camera.spatial_audio_for_world_pos(wx, wy);
        Float32Array::from([sp.pan, sp.gain].as_slice())
    }

    pub fn terrain_vertices(&mut self) -> Float32Array {
        if self.terrain_dirty {
            self.cached_terrain = build_terrain_mesh(&self.world);
            self.terrain_dirty = false;
        }
        Float32Array::from(self.cached_terrain.as_slice())
    }

    /// Terrain mesh shaded with Splitscreen Player 2's (`player = 1`) own Fog of War visibility!
    pub fn terrain_vertices_p2(&self) -> Float32Array {
        let verts = build_terrain_mesh_for_player(&self.world, 1);
        Float32Array::from(verts.as_slice())
    }

    /// Sprite instances filtered with Splitscreen Player 2's (`player = 1`) own Fog of War visibility!
    pub fn entity_instances_p2(&self, alpha: f32) -> Float32Array {
        let inst = build_entity_instances_for_player(&self.world, 1, alpha, self.show_sites);
        Float32Array::from(inst.as_slice())
    }

    pub fn road_vertices(&self) -> Float32Array {
        let verts = build_road_mesh(&self.world);
        Float32Array::from(verts.as_slice())
    }

    pub fn entity_instances(&self, alpha: f32) -> Float32Array {
        let instances = build_entity_instances_with_props(
            &self.world,
            alpha,
            self.show_sites,
            &self.showcase_props,
        );
        Float32Array::from(instances.as_slice())
    }

    pub fn particle_emitters(&self) -> Float32Array {
        let emitters = build_particle_emitters(&self.world, &self.showcase_props);
        Float32Array::from(emitters.as_slice())
    }

    pub fn clear_showcase_props(&mut self) {
        self.showcase_props.clear();
    }

    pub fn spawn_showcase_building(
        &mut self,
        x: u16,
        y: u16,
        nation_id: u8,
        building_id: u8,
        stage_id: u8,
        owner: u8,
    ) {
        let nation = match nation_id % 4 {
            0 => Nation::Romans,
            1 => Nation::Vikings,
            2 => Nation::Nubians,
            _ => Nation::Asians,
        };
        let kind = RenderBuildingKind::from_u8(building_id).unwrap_or(RenderBuildingKind::Mill);
        let stage = RenderConstructionStage::from_u8(stage_id);
        self.showcase_props.push(ShowcaseProp {
            node: HexNode::new(x, y),
            kind: ShowcasePropKind::Building {
                nation,
                kind,
                stage,
                owner,
            },
        });
    }

    pub fn spawn_showcase_soldier(&mut self, x: u16, y: u16, rank_id: u8, dir_id: u8, owner: u8) {
        self.showcase_props.push(ShowcaseProp {
            node: HexNode::new(x, y),
            kind: ShowcasePropKind::Soldier {
                rank: RenderSoldierRank::from_u8(rank_id),
                dir: HexDir::ALL[(dir_id as usize) % 6],
                owner,
            },
        });
    }

    pub fn spawn_showcase_profession(
        &mut self,
        x: u16,
        y: u16,
        prof_id: u8,
        dir_id: u8,
        owner: u8,
    ) {
        let prof = RenderProfession::from_u8(prof_id).unwrap_or(RenderProfession::Lumberjack);
        self.showcase_props.push(ShowcaseProp {
            node: HexNode::new(x, y),
            kind: ShowcasePropKind::Profession {
                prof,
                dir: HexDir::ALL[(dir_id as usize) % 6],
                owner,
            },
        });
    }

    pub fn spawn_showcase_ship(&mut self, x: u16, y: u16, dir_id: u8, owner: u8) {
        self.showcase_props.push(ShowcaseProp {
            node: HexNode::new(x, y),
            kind: ShowcasePropKind::TransportShip {
                dir: HexDir::ALL[(dir_id as usize) % 6],
                owner,
            },
        });
    }

    pub fn spawn_showcase_sign(&mut self, x: u16, y: u16, sign_id: u8) {
        self.showcase_props.push(ShowcaseProp {
            node: HexNode::new(x, y),
            kind: ShowcasePropKind::GeologistSign {
                sign: RenderSignKind::from_u8(sign_id),
            },
        });
    }

    pub fn spawn_showcase_crop(&mut self, x: u16, y: u16, stage_id: u8) {
        self.showcase_props.push(ShowcaseProp {
            node: HexNode::new(x, y),
            kind: ShowcasePropKind::CropField {
                stage: RenderCropStage::from_u8(stage_id),
            },
        });
    }

    pub fn set_show_building_sites(&mut self, show: bool) {
        self.show_sites = show;
    }

    pub fn show_building_sites(&self) -> bool {
        self.show_sites
    }

    /// Returns counts `[none, flag, mine, hut, house, castle, harbor]` across the map.
    pub fn site_counts(&self) -> Uint32Array {
        let mut counts = [0u32; 7];
        for &site in &self.world.building_sites {
            counts[site as usize] += 1;
        }
        Uint32Array::from(counts.as_slice())
    }

    pub fn node_site(&self, x: u16, y: u16) -> u8 {
        if x < self.world.width && y < self.world.height {
            self.world.building_sites[HexNode::new(x, y).index(self.world.width)] as u8
        } else {
            BuildingSite::None as u8
        }
    }

    pub fn pick_screen_node(&self, screen_x: f32, screen_y: f32) -> Uint16Array {
        let (wx, wy) = self.camera.screen_to_world(screen_x, screen_y);
        let hit = pick_terrain_exact(&self.world, wx, wy);
        let idx = hit.node.index(self.world.width);
        let site = self.world.building_sites[idx] as u16;
        let is_up = u16::from(hit.is_up_triangle);
        Uint16Array::from([hit.node.x, hit.node.y, hit.elevation as u16, site, is_up].as_slice())
    }

    pub fn place_flag(&mut self, player: u8, x: u16, y: u16) -> u32 {
        place_flag_entity(&mut self.world, player, HexNode::new(x, y), false).unwrap_or(0)
    }

    pub fn flag_id_at(&self, x: u16, y: u16) -> u32 {
        self.world
            .logistics
            .flag_id_at_node(HexNode::new(x, y))
            .unwrap_or(0)
    }

    pub fn build_road_between(
        &mut self,
        player: u8,
        from_flag_id: u32,
        to_x: u16,
        to_y: u16,
        waterway: bool,
    ) -> u32 {
        build_road_auto(
            &mut self.world,
            player,
            from_flag_id,
            HexNode::new(to_x, to_y),
            waterway,
        )
        .unwrap_or(0)
    }

    pub fn build_road_steps_u8(&mut self, player: u8, from_flag_id: u32, dirs: &[u8]) -> u32 {
        let parsed: Vec<HexDir> = dirs
            .iter()
            .map(|&d| HexDir::ALL[(d as usize) % 6])
            .collect();
        build_road_steps(&mut self.world, player, from_flag_id, &parsed).unwrap_or(0)
    }

    pub fn demolish_road(&mut self, road_id: u32) -> bool {
        demolish_road(&mut self.world, road_id)
    }

    pub fn spawn_ware_between_flags(&mut self, from_flag: u32, to_flag: u32, ware_id: u8) -> bool {
        let ware = WareType::from_u8(ware_id).unwrap_or(WareType::Board);
        self.world
            .spawn_ware(from_flag, ware, WareDestination::Flag(to_flag))
            .is_some()
    }

    pub fn flag_count(&self) -> u32 {
        self.world.logistics.flags.len() as u32
    }

    pub fn road_count(&self) -> u32 {
        self.world.logistics.roads.len() as u32
    }

    pub fn donkey_road_count(&self) -> u32 {
        self.world
            .logistics
            .roads
            .values()
            .filter(|r| r.kind == RoadKind::DonkeyRoad)
            .count() as u32
    }

    pub fn delivered_ware_count(&self) -> u32 {
        self.world
            .logistics
            .flags
            .values()
            .map(|f| f.delivered_count)
            .sum()
    }

    /// Starts a complete growing demo settlement for all four nations (Romans,
    /// Vikings, Nubians, Asians) with ~30 buildings, starter stock and tool orders.
    pub fn start_economy_demo(&mut self) -> u32 {
        self.ai_settlement_enabled = false;
        self.world.economy =
            Economy::build_demo_for_all_nations(self.world.width, self.world.height);
        self.world.economy.buildings.len() as u32
    }

    pub fn economy_active(&self) -> bool {
        !self.world.economy.is_empty()
    }

    pub fn economy_building_count(&self) -> u32 {
        self.world.economy.buildings.len() as u32
    }

    pub fn economy_completed_building_count(&self) -> u32 {
        self.world
            .economy
            .buildings
            .iter()
            .filter(|b| b.built)
            .count() as u32
    }

    pub fn economy_delivery_count(&self) -> u32 {
        self.world.economy.deliveries_completed
    }

    pub fn place_building(&mut self, player: u8, kind: u8, x: u16, y: u16) {
        if let Some(&building_kind) = BuildingKind::ALL.get(kind as usize) {
            self.world.apply_command(SimCommand::PlaceBuilding {
                player,
                kind: building_kind,
                node: HexNode::new(x, y),
            });
        }
    }

    pub fn set_tool_order(&mut self, player: u8, tool: u8, desired: u16) -> bool {
        let Some(&t) = Tool::ALL.get(tool as usize) else {
            return false;
        };
        self.world.economy.set_tool_order(player, t, desired);
        true
    }

    pub fn set_storage_lock(
        &mut self,
        building_id: u32,
        profession: bool,
        index: u8,
        locked: bool,
    ) -> bool {
        let Some(item) = storage_item_from_index(profession, index) else {
            return false;
        };
        self.world
            .economy
            .set_storage_lock(building_id, item, locked)
    }

    pub fn set_storage_release(
        &mut self,
        building_id: u32,
        profession: bool,
        index: u8,
        release: bool,
    ) -> bool {
        let Some(item) = storage_item_from_index(profession, index) else {
            return false;
        };
        self.world
            .economy
            .set_storage_release(building_id, item, release)
    }

    /// Starts the outdoor life demo (#65) on top of the four-nation economy demo.
    pub fn start_outdoor_demo(&mut self) -> u32 {
        self.ai_settlement_enabled = false;
        if self.world.economy.is_empty() {
            self.world.economy =
                Economy::build_demo_for_all_nations(self.world.width, self.world.height);
        }
        populate_outdoor_demo(&mut self.world);
        self.terrain_dirty = true;
        self.world.outdoor.agents.len() as u32
    }

    pub fn outdoor_agent_count(&self) -> u32 {
        self.world.outdoor.agents.len() as u32
    }

    pub fn outdoor_summary_json(&self) -> String {
        let o = &self.world.outdoor;
        let agents = o
            .agents
            .iter()
            .map(|a| OutdoorAgentSummary {
                id: a.id,
                player: a.player,
                role: a.role as u8,
                role_name: a.role.name_de().to_string(),
                state: format!("{:?}", a.state),
                dir: a.dir as u8,
                current: [a.current.x, a.current.y],
                next: [a.next.x, a.next.y],
                goal: [a.goal.x, a.goal.y],
                progress_permille: a.progress_permille,
                speed_permille: a.speed_permille,
                work_ticks: a.work_ticks,
            })
            .collect();
        let fields = o
            .fields
            .iter()
            .map(|f| FieldSummary {
                x: f.node.x,
                y: f.node.y,
                player: f.player,
                stage: f.stage,
                stage_name: f.stage_name_de().to_string(),
                ticks_in_stage: f.ticks_in_stage,
            })
            .collect();
        let signs = o
            .signs
            .iter()
            .map(|s| SignSummary {
                x: s.node.x,
                y: s.node.y,
                resource: s.resource as u8,
                resource_name: s.resource.name_de().to_string(),
                size: s.size as u8,
                size_name: s.size.name_de().to_string(),
            })
            .collect();
        let scaffolds = self
            .world
            .economy
            .buildings
            .iter()
            .filter(|b| !b.built)
            .map(|b| b.scaffold_stage())
            .collect();
        let summary = OutdoorSummary {
            active: !o.is_empty(),
            agent_count: o.agents.len(),
            agents,
            fields,
            signs,
            falling_trees: o.falling_trees.len(),
            explored_tiles: o.explored_count(),
            width: o.width,
            height: o.height,
            scaffolds,
            stats: OutdoorStatsSummary {
                trees_planted: o.stats.trees_planted,
                trees_felled: o.stats.trees_felled,
                fields_harvested: o.stats.fields_harvested,
                granite_mined: o.stats.granite_mined,
                fish_caught: o.stats.fish_caught,
                wildlife_hunted: o.stats.wildlife_hunted,
                signs_placed: o.stats.signs_placed,
                tiles_revealed: o.stats.tiles_revealed,
                sites_leveled: o.stats.sites_leveled,
            },
        };
        serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
    }

    /// Returns interpolated outdoor agent positions at sub-tick `alpha`:
    /// six floats per agent `[worldX, worldY, role, dir, player, t]`.
    pub fn outdoor_agent_positions(&self, alpha: f32) -> Float32Array {
        let w = self.world.width;
        let mut out = Vec::with_capacity(self.world.outdoor.agents.len() * 6);
        for a in &self.world.outdoor.agents {
            let p0 = node_world_pos(
                a.current.x,
                a.current.y,
                self.world.heights[a.current.index(w)],
            );
            let p1 = node_world_pos(a.next.x, a.next.y, self.world.heights[a.next.index(w)]);
            let t = a.edge_progress(alpha);
            out.push(p0.0 + (p1.0 - p0.0) * t);
            out.push(p0.1 + (p1.1 - p0.1) * t);
            out.push(a.role as u8 as f32);
            out.push(a.dir as u8 as f32);
            out.push(a.player as f32);
            out.push(t);
        }
        Float32Array::from(out.as_slice())
    }

    /// Initializes the military demo (#66): garrisons, gold coins, border stones,
    /// visibility probe (explored ghost), an enemy barracks in attack range and an
    /// enemy outpost within catapult range.
    pub fn start_military_demo(&mut self) -> u32 {
        self.ai_settlement_enabled = false;
        let w = self.world.width;
        let h = self.world.height;
        if self.world.economy.is_empty() {
            self.world.economy = Economy::build_demo_for_all_nations(w, h);
        }
        let player_count = self.world.economy.players.len();
        for p in 0..player_count {
            if let Some(hq) = self.world.economy.first_storage(p as u8) {
                self.world.economy.grant_ware(hq, Ware::GoldCoin, 10);
            }
        }
        let mut p0_mil: Option<(u32, HexNode)> = None;
        let mut p0_catapult: Option<(u32, HexNode)> = None;
        for b in &mut self.world.economy.buildings {
            if b.kind.is_military() {
                if b.soldiers == 0 && b.garrison.is_empty() {
                    b.add_soldier(1);
                }
                if b.player == 0 && p0_mil.is_none() {
                    p0_mil = Some((b.id, b.node));
                }
            }
            if b.kind == BuildingKind::Catapult && b.player == 0 && p0_catapult.is_none() {
                b.ammo = 4;
                p0_catapult = Some((b.id, b.node));
            }
        }
        let base_node = HexNode::new(w / 4, h / 2);
        let (mil_id, mil_node) = p0_mil.unwrap_or_else(|| {
            let n = step_toroidal(base_node, HexDir::East, w, h);
            let id = self
                .world
                .economy
                .spawn_building(0, BuildingKind::Barracks, n, true, None);
            if let Some(b) = self.world.economy.building_mut(id) {
                b.set_garrison(vec![1]);
            }
            (id, n)
        });
        let (cat_id, cat_node) = p0_catapult.unwrap_or_else(|| {
            let n = step_toroidal(base_node, HexDir::West, w, h);
            let id = self
                .world
                .economy
                .spawn_building(0, BuildingKind::Catapult, n, true, None);
            if let Some(b) = self.world.economy.building_mut(id) {
                b.ammo = 4;
            }
            (id, n)
        });
        let _ = (mil_id, cat_id);

        // Enemy barracks ~2 edges from player 0's military building (duel target).
        let mut enemy_barracks_node = step_toroidal(mil_node, HexDir::East, w, h);
        for ring in 2..=4i32 {
            let mut found = None;
            for dir in HexDir::ALL {
                let mut n = mil_node;
                for _ in 0..ring {
                    n = step_toroidal(n, dir, w, h);
                }
                if !self.world.economy.has_building_at(n) {
                    found = Some(n);
                    break;
                }
            }
            if let Some(n) = found {
                enemy_barracks_node = n;
                break;
            }
        }
        let enemy_barracks = self.world.economy.spawn_building(
            1,
            BuildingKind::Barracks,
            enemy_barracks_node,
            true,
            None,
        );
        if let Some(b) = self.world.economy.building_mut(enemy_barracks) {
            b.set_garrison(vec![0]);
        }

        // Enemy outpost within catapult range but outside player 0 vision.
        let mut p0_nodes: Vec<HexNode> = self
            .world
            .economy
            .buildings
            .iter()
            .filter(|b| b.player == 0)
            .map(|b| b.node)
            .collect();
        for &(pid, _, hq) in &self.world.hq_nodes {
            if pid == 0 {
                p0_nodes.push(hq);
            }
        }
        let metric = |a: HexNode, b: HexNode, ww: u16, hh: u16| -> i32 {
            let w2 = ww as i32 * 2;
            let ax = a.x as i32 * 2 + (a.y as i32 & 1);
            let bx = b.x as i32 * 2 + (b.y as i32 & 1);
            let mut dx = bx - ax;
            if dx > w2 / 2 {
                dx -= w2;
            } else if dx < -w2 / 2 {
                dx += w2;
            }
            let mut dy = b.y as i32 - a.y as i32;
            let hh_i = hh as i32;
            if dy > hh_i / 2 {
                dy -= hh_i;
            } else if dy < -hh_i / 2 {
                dy += hh_i;
            }
            dx.abs() + dy.abs() * 2
        };
        let mut outpost_node = None;
        'scan: for ring in 5..=12i32 {
            for dir_idx in 0..6usize {
                let dir = HexDir::ALL[dir_idx];
                let mut n = cat_node;
                for _ in 0..ring {
                    n = step_toroidal(n, dir, w, h);
                }
                if self.world.economy.has_building_at(n)
                    || self.world.flags[n.index(w)]
                    || self.world.granite[n.index(w)] > 0
                {
                    continue;
                }
                if metric(cat_node, n, w, h) > 22 {
                    continue;
                }
                let far_from_p0 = p0_nodes.iter().all(|&pn| metric(pn, n, w, h) > 13);
                if far_from_p0 {
                    outpost_node = Some(n);
                    break 'scan;
                }
            }
        }
        let outpost_node =
            outpost_node.unwrap_or_else(|| step_toroidal(cat_node, HexDir::East, w, h));
        let enemy_outpost = self.world.economy.spawn_building(
            1,
            BuildingKind::Watchtower,
            outpost_node,
            true,
            None,
        );
        if let Some(b) = self.world.economy.building_mut(enemy_outpost) {
            b.set_garrison(vec![0]);
        }

        self.world.military = MilitaryState::new_for_world(w, h);
        let players = player_count.max(self.world.hq_nodes.len());
        self.world.military.ensure_players(players, w, h);
        // Temporary scout to reveal the outpost once, creating an explored ghost.
        self.world.outdoor = OutdoorState::new_for_world(w, h);
        self.world.outdoor.spawn_agent(
            0,
            OutdoorRole::Kundschafter,
            outpost_node,
            outpost_node,
            w,
            h,
        );
        self.world.military.ensure_players(players, w, h);
        // Compute initial territory/visibility, then move the scout back to HQ.
        step_military_tick(&mut self.world);
        step_military_tick(&mut self.world);
        if let Some(agent) = self.world.outdoor.agents.first_mut() {
            agent.current = mil_node;
            agent.next = mil_node;
            agent.goal = mil_node;
            agent.state = s2_sim::AgentState::Working;
        }
        step_military_tick(&mut self.world);
        step_military_tick(&mut self.world);
        self.terrain_dirty = true;
        self.world.military.views.len() as u32
    }

    pub fn military_active(&self) -> bool {
        !self.world.military.is_empty()
    }

    pub fn military_border_stone_count(&self) -> u32 {
        self.world.border_stones.iter().filter(|&&b| b).count() as u32
    }

    pub fn border_stone_at(&self, x: u16, y: u16) -> bool {
        if x < self.world.width && y < self.world.height {
            self.world.border_stones[HexNode::new(x, y).index(self.world.width)]
        } else {
            false
        }
    }

    pub fn visibility_level_at(&self, player: u8, x: u16, y: u16) -> u8 {
        if x >= self.world.width || y >= self.world.height {
            return 0;
        }
        self.world
            .military
            .visibility_level(player, HexNode::new(x, y)) as u8
    }

    pub fn set_gold_supply(&mut self, building_id: u32, enabled: bool) -> bool {
        if let Some(b) = self.world.economy.building_mut(building_id) {
            b.gold_supply = enabled;
            return true;
        }
        false
    }

    pub fn set_military_sliders(&mut self, player: u8, slot: u8, value: u8) -> bool {
        if let Some(s) = self.world.military.sliders.get_mut(player as usize) {
            s.set_ratio(slot, value);
            return true;
        }
        false
    }

    pub fn launch_attack_cmd(&mut self, attacker: u8, target_building_id: u32) -> bool {
        launch_attack(&mut self.world, attacker, target_building_id).is_ok()
    }

    pub fn fire_catapult_cmd(&mut self, catapult_id: u32, target_building_id: u32) -> bool {
        fire_catapult(&mut self.world, catapult_id, target_building_id).is_ok()
    }

    pub fn load_catapult_ammo_cmd(&mut self, building_id: u32, count: u8) -> bool {
        self.world.economy.load_catapult_ammo(building_id, count)
    }

    pub fn military_summary_json(&self) -> String {
        let m = &self.world.military;
        let (unknown, explored, active) = m.fog_counts(0);
        let ghost_buildings: u32 = m
            .views
            .first()
            .map(|v| {
                v.remembered
                    .values()
                    .filter(|b| {
                        b.owner != 0
                            && b.node.x < m.width
                            && b.node.y < m.height
                            && v.levels[b.node.index(m.width)] == 1
                    })
                    .count() as u32
            })
            .unwrap_or(0);
        let sliders = m
            .sliders
            .iter()
            .map(|s| SlidersSummary {
                defense_ratio: s.defense_ratio,
                attack_strength: s.attack_strength,
                occupation_inland: s.occupation_inland,
                occupation_border_front: s.occupation_border_front,
            })
            .collect();
        let buildings = self
            .world
            .economy
            .buildings
            .iter()
            .filter(|b| b.kind.is_military() || b.kind == BuildingKind::Catapult)
            .map(|b| MilitaryBuildingSummary {
                id: b.id,
                player: b.player,
                kind: b.kind as u8,
                kind_name: b.kind.name_de().to_string(),
                x: b.node.x,
                y: b.node.y,
                soldiers: b.soldiers,
                garrison: b.garrison.clone(),
                gold_supply: b.gold_supply,
                is_catapult: b.kind == BuildingKind::Catapult,
                ammo: b.ammo,
            })
            .collect();
        let duels = m
            .duels
            .iter()
            .map(|d| DuelSummary {
                id: d.id,
                attacker: d.attacker,
                defender: d.defender,
                target_building: d.target_building,
                attacker_pool: d.attacker_pool.clone(),
                defender_pool: d.defender_pool.clone(),
                exchanges: d.exchanges,
                resolved: d.resolved,
                outcome: match d.outcome {
                    Some(s2_sim::DuelOutcome::AttackerWonCapture) => "AttackerWonCapture",
                    Some(s2_sim::DuelOutcome::AttackerWonRazed) => "AttackerWonRazed",
                    Some(s2_sim::DuelOutcome::DefenderWon) => "DefenderWon",
                    None => "None",
                }
                .to_string(),
            })
            .collect();
        let shots = m
            .shots
            .iter()
            .map(|s| ShotSummary {
                id: s.id,
                owner: s.owner,
                target_building: s.target_building,
                ticks_left: s.ticks_left,
                total_ticks: s.total_ticks,
                will_hit: s.will_hit,
            })
            .collect();
        let ruins = m
            .ruins
            .iter()
            .map(|r| RuinSummary {
                x: r.node.x,
                y: r.node.y,
                former_owner: r.former_owner,
                was_headquarters: r.was_headquarters,
                smoke_ticks_left: r.smoke_ticks_left,
            })
            .collect();
        let summary = MilitarySummary {
            active: !m.is_empty(),
            border_stones: self.world.border_stones.iter().filter(|&&b| b).count() as u32,
            unknown_tiles: unknown,
            explored_tiles: explored,
            active_tiles: active,
            ghost_buildings,
            sliders,
            buildings,
            duels,
            shots,
            ruins,
            defeated: m.defeated.clone(),
            promotions: m.stats.promotions,
            duels_started: m.stats.duels_started,
            duels_resolved: m.stats.duels_resolved,
            buildings_captured: m.stats.buildings_captured,
            buildings_razed: m.stats.buildings_razed,
            catapult_shots: m.stats.catapult_shots,
            catapult_hits: m.stats.catapult_hits,
            catapult_misses: m.stats.catapult_misses,
            tick: self.world.tick,
        };
        serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
    }

    /// Starts the maritime demo (#67) with two coastal harbors, a shipyard-built
    /// fleet, overseas trade supplies and an unclaimed colony spot.
    pub fn start_maritime_demo(&mut self) -> u32 {
        self.ai_settlement_enabled = false;
        let w = self.world.width;
        let h = self.world.height;
        let mut eco = Economy::new();
        let p = eco.add_player(Nation::Romans);
        self.world.economy = eco;
        self.world.outdoor = OutdoorState::default();
        self.world.military = MilitaryState::default();

        let mut candidates: Vec<(HexNode, HexNode)> = Vec::new();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let node = HexNode::new(x, y);
                if self.world.harbor_spots[node.index(w)]
                    && let Some(sea) = harbor_sea_node(&self.world, node)
                {
                    candidates.push((node, sea));
                }
            }
        }
        let mut chosen: Option<(usize, usize)> = None;
        'pair: for i in 0..candidates.len() {
            for j in 0..candidates.len() {
                if i == j {
                    continue;
                }
                if find_sea_route(&self.world, candidates[i].1, candidates[j].1).is_some() {
                    chosen = Some((i, j));
                    break 'pair;
                }
            }
        }
        let (node_a, sea_a, node_b) = if let Some((i, j)) = chosen {
            (candidates[i].0, candidates[i].1, candidates[j].0)
        } else {
            let a = HexNode::new(w / 4, h / 2);
            let b = HexNode::new((w * 3) / 4, h / 2);
            let sea = harbor_sea_node(&self.world, a).unwrap_or(HexNode::new(w / 2, h / 2));
            (a, sea, b)
        };
        let harbor_a =
            self.world
                .economy
                .spawn_building(p, BuildingKind::Harbor, node_a, true, None);
        let _harbor_b =
            self.world
                .economy
                .spawn_building(p, BuildingKind::Harbor, node_b, true, None);
        self.world.economy.grant_ware(harbor_a, Ware::Boards, 80);
        self.world.economy.grant_ware(harbor_a, Ware::Granite, 50);
        self.world
            .economy
            .grant_profession(harbor_a, s2_sim::Profession::Builder, 6);
        // Ensure an unclaimed colony harbor spot exists adjacent to harbor A's dock.
        for ring in 1..=2 {
            let mut found = None;
            for dir in HexDir::ALL {
                let mut n = sea_a;
                for _ in 0..ring {
                    n = step_toroidal(n, dir, w, h);
                }
                if n != node_a
                    && n != node_b
                    && self.world.heights[n.index(w)] >= 2
                    && !self.world.economy.has_building_at(n)
                {
                    found = Some(n);
                    break;
                }
            }
            if let Some(spot) = found {
                self.world.harbor_spots[spot.index(w)] = true;
                break;
            }
        }
        self.world.maritime = MaritimeState::new_for_world(w, h);
        self.world
            .maritime
            .add_ship(p, ShipKind::TransportShip, sea_a, Some(harbor_a));
        self.world
            .maritime
            .add_ship(p, ShipKind::TransportShip, sea_a, Some(harbor_a));
        self.terrain_dirty = true;
        self.world.maritime.ships.len() as u32
    }

    pub fn maritime_active(&self) -> bool {
        !self.world.maritime.is_empty()
    }

    pub fn maritime_ship_count(&self) -> u32 {
        self.world.maritime.ships.len() as u32
    }

    pub fn start_expedition_cmd(&mut self, harbor_id: u32) -> i32 {
        match start_expedition(&mut self.world, harbor_id) {
            Ok(id) => id as i32,
            Err(_) => -1,
        }
    }

    pub fn command_expedition_cmd(&mut self, expedition_id: u32, cmd: u8, dir: u8) -> bool {
        let command = match cmd {
            0 => ExpeditionCommand::Sail(HexDir::ALL[(dir as usize) % 6]),
            1 => ExpeditionCommand::Return,
            2 => ExpeditionCommand::FoundColony,
            _ => ExpeditionCommand::Abort,
        };
        command_expedition(&mut self.world, expedition_id, command).is_ok()
    }

    pub fn maritime_summary_json(&self) -> String {
        let m = &self.world.maritime;
        let ships = m
            .ships
            .iter()
            .map(|s| ShipSummary {
                id: s.id,
                owner: s.owner,
                kind: s.kind as u8,
                kind_name: s.kind.name_de().to_string(),
                x: s.at.x,
                y: s.at.y,
                next_x: s.next.x,
                next_y: s.next.y,
                heading: s.heading as u8,
                progress_permille: s.progress_permille,
                docked_harbor: s.docked_harbor,
                purpose: match s.purpose {
                    ShipPurpose::Idle => "Idle",
                    ShipPurpose::Trade { .. } => "Trade",
                    ShipPurpose::Expedition { .. } => "Expedition",
                }
                .to_string(),
                cargo_len: s.cargo.len(),
                returning: s.returning,
            })
            .collect();
        let expeditions = m
            .expeditions
            .iter()
            .map(|e| ExpeditionSummary {
                id: e.id,
                player: e.player,
                harbor_id: e.harbor_id,
                state: format!("{:?}", e.state),
                boards: e.boards,
                granite: e.granite,
                builder: e.builder,
                ship_id: e.ship_id,
                colony_harbor_id: e.colony_harbor_id,
                heading: e.heading.map(|d| d as u8),
                origin_sea_x: e.origin_sea.x,
                origin_sea_y: e.origin_sea.y,
            })
            .collect();
        let harbors = self
            .world
            .economy
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Harbor)
            .map(|b| {
                let sea = harbor_sea_node(&self.world, b.node);
                let st = b.storage.as_ref();
                MaritimeHarborSummary {
                    building_id: b.id,
                    player: b.player,
                    x: b.node.x,
                    y: b.node.y,
                    sea_x: sea.map(|n| n.x),
                    sea_y: sea.map(|n| n.y),
                    boards: st.map(|s| s.wares[Ware::Boards.index()]).unwrap_or(0),
                    granite: st.map(|s| s.wares[Ware::Granite.index()]).unwrap_or(0),
                    builders: st
                        .map(|s| s.professions[s2_sim::Profession::Builder.index()])
                        .unwrap_or(0),
                }
            })
            .collect();
        let summary = MaritimeSummary {
            active: !m.is_empty(),
            ships,
            expeditions,
            harbors,
            ships_built: m.stats.ships_built,
            rowboats_built: m.stats.rowboats_built,
            trade_voyages: m.stats.trade_voyages,
            wares_delivered: m.stats.wares_delivered,
            professions_delivered: m.stats.professions_delivered,
            expeditions_started: m.stats.expeditions_started,
            colonies_founded: m.stats.colonies_founded,
            expeditions_returned: m.stats.expeditions_returned,
        };
        serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
    }

    /// Starts the deterministic AI live demo (#68): passive enemy HQ + AI player 1
    /// with starter stock; the existing tick loop lets the AI expand autonomously.
    pub fn start_ai_demo(&mut self) -> u32 {
        self.world = build_ai_scenario_world();
        self.ai = AiController::new(1);
        self.ai_settlement_enabled = true;
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh(&self.world);
        self.map_title = "KI-Live-Demo".to_string();
        self.world.economy.buildings.len() as u32
    }

    pub fn ai_scenario_ticks(&self) -> f64 {
        AI_GOLDEN_BENCHMARK_TICKS as f64
    }

    pub fn raise_tool_priority_cmd(&mut self, player: u8, tool: u8) -> bool {
        let Some(&t) = Tool::ALL.get(tool as usize) else {
            return false;
        };
        if let Some(pe) = self.world.economy.player_mut(player) {
            if let Some(pos) = pe.tool_priority.iter().position(|&x| x == t)
                && pos > 0
            {
                pe.tool_priority.swap(pos, pos - 1);
            }
            return true;
        }
        false
    }

    pub fn set_building_paused(&mut self, building_id: u32, paused: bool) -> bool {
        if let Some(b) = self.world.economy.building_mut(building_id) {
            b.paused = paused;
            return true;
        }
        false
    }

    pub fn demolish_building_cmd(&mut self, building_id: u32) -> bool {
        self.world.economy.demolish_building(building_id)
    }

    pub fn move_transport_priority(&mut self, player: u8, group: u8, delta: i32) -> bool {
        let Some(&g) = s2_sim::WarePriorityGroup::DEFAULT_ORDER.get(group as usize) else {
            return false;
        };
        self.world
            .logistics
            .priorities
            .entry(player)
            .or_default()
            .move_group(g, delta);
        self.world.logistics.routing_dirty = true;
        true
    }

    pub fn center_camera_world(&mut self, wx: f32, wy: f32) {
        self.camera.center_x = wx;
        self.camera.center_y = wy;
    }

    pub fn send_geologist_cmd(&mut self, x: u16, y: u16) -> bool {
        if x >= self.world.width || y >= self.world.height {
            return false;
        }
        self.world.apply_command(SimCommand::SendGeologist {
            player: 0,
            target: HexNode::new(x, y),
        });
        true
    }

    pub fn send_scout_cmd(&mut self, x: u16, y: u16) -> bool {
        if x >= self.world.width || y >= self.world.height {
            return false;
        }
        let from = self
            .world
            .economy
            .buildings
            .iter()
            .find(|b| b.player == 0 && b.kind == BuildingKind::Headquarters)
            .map(|b| b.node)
            .unwrap_or(HexNode::new(self.world.width / 2, self.world.height / 2));
        self.world.apply_command(SimCommand::SendScout {
            player: 0,
            from,
            target: HexNode::new(x, y),
        });
        true
    }

    pub fn demolish_flag_at(&mut self, x: u16, y: u16) -> bool {
        if x >= self.world.width || y >= self.world.height {
            return false;
        }
        let node = HexNode::new(x, y);
        if let Some(fid) = self.world.logistics.flag_id_at_node(node) {
            self.world
                .apply_command(SimCommand::DemolishFlag { flag_id: fid });
            true
        } else {
            false
        }
    }

    pub fn center_camera_on_node(&mut self, x: u16, y: u16) -> bool {
        if x >= self.world.width || y >= self.world.height {
            return false;
        }
        let idx = HexNode::new(x, y).index(self.world.width);
        let (wx, wy) = node_world_pos(x, y, self.world.heights[idx]);
        self.camera.center_x = wx;
        self.camera.center_y = wy;
        true
    }

    pub fn camera_center_state(&self) -> Float32Array {
        Float32Array::from(
            [self.camera.center_x, self.camera.center_y, self.camera.zoom].as_slice(),
        )
    }

    pub fn building_inspector_json(&self, building_id: u32) -> String {
        let Some(b) = self.world.economy.building(building_id) else {
            return "{}".to_string();
        };
        let mut inputs = BTreeMap::new();
        let mut outputs = BTreeMap::new();
        for w in Ware::ALL {
            if b.inputs[w.index()] > 0 {
                inputs.insert(w.name_de().to_string(), b.inputs[w.index()]);
            }
            if b.outputs[w.index()] > 0 {
                outputs.insert(w.name_de().to_string(), b.outputs[w.index()]);
            }
        }
        let mut storage_wares = BTreeMap::new();
        let mut storage_professions = BTreeMap::new();
        let mut locked_wares = Vec::new();
        let mut released_wares = Vec::new();
        let mut locked_professions = Vec::new();
        let mut released_professions = Vec::new();
        if let Some(st) = &b.storage {
            for w in Ware::ALL {
                if st.wares[w.index()] > 0 {
                    storage_wares.insert(w.name_de().to_string(), st.wares[w.index()]);
                }
                if st.inbound_locked_wares[w.index()] {
                    locked_wares.push(w.name_de().to_string());
                }
                if st.release_wares[w.index()] {
                    released_wares.push(w.name_de().to_string());
                }
            }
            for p in s2_sim::Profession::ALL {
                if st.professions[p.index()] > 0 {
                    storage_professions.insert(p.name_de().to_string(), st.professions[p.index()]);
                }
                if st.inbound_locked_professions[p.index()] {
                    locked_professions.push(p.name_de().to_string());
                }
                if st.release_professions[p.index()] {
                    released_professions.push(p.name_de().to_string());
                }
            }
        }
        let cycle = b
            .kind
            .static_recipe()
            .map(|r| r.cycle_ticks)
            .or_else(|| {
                if b.kind == BuildingKind::Shipyard {
                    Some(b.shipyard_mode.recipe().cycle_ticks)
                } else if matches!(b.kind, BuildingKind::Toolsmith | BuildingKind::Smith) {
                    Some(900)
                } else {
                    None
                }
            })
            .unwrap_or(900)
            .max(1);
        let productivity =
            if !b.built || b.paused || b.worker.is_none() && b.kind.required_profession().is_some()
            {
                0
            } else if b.production_count > 0 {
                100
            } else {
                ((b.work_ticks * 100) / cycle).min(100)
            };
        let expedition = self
            .world
            .maritime
            .expeditions
            .iter()
            .rev()
            .find(|e| e.harbor_id == building_id);
        let summary = BuildingInspectorSummary {
            id: b.id,
            player: b.player,
            kind: b.kind as u8,
            kind_name: b.kind.name_de().to_string(),
            x: b.node.x,
            y: b.node.y,
            built: b.built,
            paused: b.paused,
            worker: b
                .worker
                .map(|p| p.name_de().to_string())
                .unwrap_or_default(),
            required_tool: b
                .kind
                .required_tool()
                .map(|t| t.name_de().to_string())
                .unwrap_or_default(),
            productivity_percent: productivity,
            production_count: b.production_count,
            gold_supply: b.gold_supply,
            inputs,
            outputs,
            is_storage: b.kind.is_storage(),
            storage_wares,
            storage_professions,
            locked_wares,
            released_wares,
            locked_professions,
            released_professions,
            harbor_expedition_id: expedition.map(|e| e.id),
            harbor_expedition_state: expedition.map(|e| format!("{:?}", e.state)),
        };
        serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn minimap_data_json(&self) -> String {
        let w = self.world.width;
        let h = self.world.height;
        let count = (w as usize) * (h as usize);
        let mut terrain = Vec::with_capacity(count);
        for i in 0..count {
            let t = if self.world.heights[i] <= 1
                || self.world.tri_up[i].is_water()
                || self.world.tri_down[i].is_water()
            {
                0
            } else if self.world.heights[i] <= 3 {
                1
            } else if self.world.heights[i] <= 13 {
                2
            } else if self.world.heights[i] <= 20 {
                3
            } else {
                4
            };
            terrain.push(t);
        }
        let owner = self
            .world
            .territory_owner
            .iter()
            .map(|o| o.unwrap_or(255))
            .collect();
        let buildings = self
            .world
            .economy
            .buildings
            .iter()
            .map(|b| MinimapBuilding {
                id: b.id,
                x: b.node.x,
                y: b.node.y,
                kind: b.kind as u8,
                player: b.player,
            })
            .collect();
        let flags = self
            .world
            .logistics
            .flags
            .values()
            .map(|f| [f.node.x, f.node.y])
            .collect();
        let roads = self
            .world
            .logistics
            .roads
            .values()
            .map(|r| r.nodes.iter().map(|n| [n.x, n.y]).collect())
            .collect();
        let data = MinimapData {
            width: w,
            height: h,
            terrain,
            owner,
            buildings,
            flags,
            roads,
        };
        serde_json::to_string(&data).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn ui_meta_json(&self) -> String {
        let mut tool_names = Vec::new();
        let mut tool_orders = Vec::new();
        let mut tool_priority = Vec::new();
        if let Some(pe) = self.world.economy.player(0) {
            for t in Tool::ALL {
                tool_names.push(t.name_de().to_string());
                tool_orders.push(pe.tool_orders[t.index()]);
            }
            for t in pe.tool_priority {
                tool_priority.push(t.name_de().to_string());
            }
        }
        let transport_priority = self
            .world
            .logistics
            .priorities
            .get(&0)
            .map(|cfg| cfg.order.to_vec())
            .unwrap_or_else(|| s2_sim::WarePriorityGroup::DEFAULT_ORDER.to_vec())
            .into_iter()
            .map(|g| match g {
                s2_sim::WarePriorityGroup::Coins => "Münzen",
                s2_sim::WarePriorityGroup::Weapons => "Waffen",
                s2_sim::WarePriorityGroup::Beer => "Bier",
                s2_sim::WarePriorityGroup::Iron => "Eisen",
                s2_sim::WarePriorityGroup::Gold => "Gold",
                s2_sim::WarePriorityGroup::Coal => "Kohle",
                s2_sim::WarePriorityGroup::Boards => "Bretter",
                s2_sim::WarePriorityGroup::Stones => "Steine",
                s2_sim::WarePriorityGroup::MineFood => "Minen-Nahrung",
                s2_sim::WarePriorityGroup::Tools => "Werkzeuge",
                s2_sim::WarePriorityGroup::Agriculture => "Landwirtschaft",
                s2_sim::WarePriorityGroup::RawWood => "Rohholz",
                s2_sim::WarePriorityGroup::Boats => "Boote",
                s2_sim::WarePriorityGroup::Water => "Wasser",
            })
            .map(|s| s.to_string())
            .collect();
        let sliders = self
            .world
            .military
            .sliders
            .iter()
            .map(|s| SlidersSummary {
                defense_ratio: s.defense_ratio,
                attack_strength: s.attack_strength,
                occupation_inland: s.occupation_inland,
                occupation_border_front: s.occupation_border_front,
            })
            .collect();
        let buildings = self
            .world
            .economy
            .buildings
            .iter()
            .map(|b| UiBuildingEntry {
                id: b.id,
                player: b.player,
                kind_name: b.kind.name_de().to_string(),
                x: b.node.x,
                y: b.node.y,
                built: b.built,
            })
            .collect();
        let meta = UiMeta {
            tool_names,
            tool_orders,
            tool_priority,
            transport_priority,
            sliders,
            buildings,
        };
        serde_json::to_string(&meta).unwrap_or_else(|_| "{}".to_string())
    }

    // ---------------- Issue #73: Campaigns, Free Play, Split Screen & Editor ----------------

    fn center_camera_on_player_hq(&mut self, player: u8) {
        if let Some(b) = self
            .world
            .economy
            .buildings
            .iter()
            .find(|b| b.player == player && b.kind == BuildingKind::Headquarters)
        {
            let (wx, wy) = node_world_pos(
                b.node.x,
                b.node.y,
                self.world.heights[b.node.index(self.world.width)],
            );
            self.camera.center_x = wx;
            self.camera.center_y = wy;
        }
    }

    pub fn campaign_summary_json(&self) -> String {
        let mut camps = Vec::new();
        for kind in CampaignKind::ALL {
            let mut missions = Vec::new();
            for (idx, m) in kind.missions().iter().enumerate() {
                let chapter = idx as u8;
                missions.push(serde_json::json!({
                    "chapter": chapter,
                    "title": m.title,
                    "briefing": m.briefing,
                    "objective": m.objective.description(),
                    "unlocked": self.campaign_progress.is_unlocked(kind, chapter),
                    "completed": self.campaign_progress.is_completed(kind, chapter),
                }));
            }
            camps.push(serde_json::json!({
                "kind": kind.index(),
                "name": kind.name_de(),
                "mission_count": kind.mission_count(),
                "unlocked_count": self.campaign_progress.unlocked_count(kind),
                "missions": missions,
            }));
        }
        let current = self.campaign_current.map(|(kind, chapter)| {
            let def = &kind.missions()[chapter as usize];
            serde_json::json!({
                "kind": kind.index(),
                "chapter": chapter,
                "title": def.title,
                "briefing": def.briefing,
                "objective": def.objective.description(),
                "objective_met": objective_met(&self.world, def.objective),
            })
        });
        serde_json::json!({
            "campaigns": camps,
            "current": current,
        })
        .to_string()
    }

    pub fn start_campaign_mission_cmd(&mut self, campaign: u8, chapter: u8) -> bool {
        let kind = match campaign {
            0 => CampaignKind::Roman,
            _ => CampaignKind::World,
        };
        if !self.campaign_progress.is_unlocked(kind, chapter) {
            return false;
        }
        let Some((world, def)) = start_campaign_mission(kind, chapter) else {
            return false;
        };
        self.world = world;
        self.campaign_current = Some((kind, chapter));
        self.free_play_state = None;
        self.split_mode = false;
        self.editor_mode = false;
        self.ai_settlement_enabled = false;
        self.map_title = format!("{} – {}", kind.name_de(), def.title);
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh(&self.world);
        self.center_camera_on_player_hq(0);
        true
    }

    pub fn complete_campaign_mission_cmd(&mut self) -> bool {
        let Some((kind, chapter)) = self.campaign_current else {
            return false;
        };
        self.campaign_progress
            .try_complete(&self.world, kind, chapter)
    }

    pub fn start_free_play_cmd(&mut self, config_json: &str) -> bool {
        let Ok(mut config) = serde_json::from_str::<MatchConfig>(config_json) else {
            return false;
        };
        if config.validate().is_err() {
            return false;
        }
        config.players.sort_by_key(|p| p.player);
        let n = config.players.len();
        let mut world = SimWorld::generate_standalone_island(64, 64, 0x4652_4545_504C_4159);
        world.economy = Economy::new();
        world.hq_nodes.clear();
        let w = world.width;
        let h = world.height;
        let anchors = [
            (16, 32),
            (48, 32),
            (32, 16),
            (32, 48),
            (20, 20),
            (44, 20),
            (32, 36),
        ];
        for slot in &config.players {
            let _player = world.economy.add_player(slot.nation);
            let (ax, ay) = anchors[(slot.player as usize) % anchors.len()];
            let mut hq_node = HexNode::new(ax, ay);
            'find: for ring in 0..12i32 {
                for dir in HexDir::ALL {
                    let mut candidate = HexNode::new(ax, ay);
                    for _ in 0..ring {
                        candidate = step_toroidal(
                            candidate,
                            if ring == 0 { dir } else { HexDir::East },
                            w,
                            h,
                        );
                    }
                    if building_site_ok(&world, candidate)
                        && !world.economy.has_building_at(candidate)
                    {
                        hq_node = candidate;
                        break 'find;
                    }
                    let _ = dir;
                }
            }
            let hq_id = world.economy.spawn_headquarters(slot.player, hq_node);
            world.economy.seed_demo_stock(slot.player, hq_id);
            world.hq_nodes.push((slot.player, slot.nation, hq_node));
        }
        world.flags.fill(false);
        world.military = MilitaryState::new_for_world(w, h);
        world.military.ensure_players(n, w, h);
        world.outdoor = OutdoorState::new_for_world(w, h);
        step_military_tick(&mut world);
        let Ok(state) = FreePlayState::new(config) else {
            return false;
        };
        self.world = world;
        self.free_play_state = Some(state);
        self.campaign_current = None;
        self.split_mode = false;
        self.editor_mode = false;
        self.ai_settlement_enabled = false;
        self.map_title = format!("Freies Spiel ({} Parteien)", n);
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh(&self.world);
        self.center_camera_on_player_hq(0);
        true
    }

    pub fn free_play_summary_json(&self) -> String {
        let Some(state) = &self.free_play_state else {
            return "{}".to_string();
        };
        let players: Vec<serde_json::Value> = state
            .config
            .players
            .iter()
            .map(|slot| {
                let buildings = self
                    .world
                    .economy
                    .buildings
                    .iter()
                    .filter(|b| b.player == slot.player)
                    .count();
                let built = self
                    .world
                    .economy
                    .buildings
                    .iter()
                    .filter(|b| b.player == slot.player && b.built)
                    .count();
                serde_json::json!({
                    "player": slot.player,
                    "nation": slot.nation.name_de(),
                    "is_ai": slot.is_ai,
                    "buildings": buildings,
                    "completed_buildings": built,
                })
            })
            .collect();
        let mut alliances = Vec::new();
        for a in 0..7u8 {
            for b in (a + 1)..7u8 {
                if state.alliances.are_allied(a, b) {
                    alliances.push(serde_json::json!({"a": a, "b": b}));
                }
            }
        }
        serde_json::json!({
            "active": true,
            "players": players,
            "alliances": alliances,
            "speed_label": state.config.speed.label(),
            "speed_permille": state.config.speed.multiplier_permille(),
            "victory": state.config.victory.name_de(),
            "victory_text": state.victory_text,
            "winner": state.winner,
            "tick": self.world.tick,
        })
        .to_string()
    }

    pub fn set_game_speed_cmd(&mut self, speed_code: u8) -> bool {
        let speed = match speed_code {
            0 => GameSpeed::Paused,
            1 => GameSpeed::Half,
            2 => GameSpeed::Normal,
            4 => GameSpeed::Double,
            8 => GameSpeed::Quad,
            16 => GameSpeed::Octuple,
            _ => return false,
        };
        if let Some(state) = &mut self.free_play_state {
            state.set_speed(speed);
            true
        } else {
            false
        }
    }

    pub fn game_speed_permille(&self) -> u32 {
        self.free_play_state
            .as_ref()
            .map(|s| s.config.speed.multiplier_permille())
            .unwrap_or(1000)
    }

    pub fn set_alliance_cmd(&mut self, a: u8, b: u8, allied: bool) -> bool {
        self.free_play_state
            .as_mut()
            .map(|s| s.set_alliance(a, b, allied).is_ok())
            .unwrap_or(false)
    }

    pub fn check_victory_cmd(&mut self) -> i32 {
        let state = std::mem::take(&mut self.free_play_state);
        let Some(mut state) = state else {
            return -1;
        };
        let result = state
            .check_victory(&self.world)
            .map(|w| w as i32)
            .unwrap_or(-1);
        self.free_play_state = Some(state);
        result
    }

    pub fn save_game_json(&self) -> String {
        let archive = GameArchive::new(
            self.world.clone(),
            self.campaign_progress.clone(),
            self.free_play_state.clone(),
        );
        archive
            .to_bytes()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    }

    pub fn load_game_json(&mut self, json: &str) -> bool {
        let Ok(archive) = GameArchive::from_bytes(json.as_bytes()) else {
            return false;
        };
        self.world = archive.world;
        self.campaign_progress = archive.campaign;
        self.free_play_state = archive.free_play;
        self.campaign_current = None;
        self.split_mode = false;
        self.editor_mode = false;
        self.ai_settlement_enabled = false;
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh(&self.world);
        self.center_camera_on_player_hq(0);
        self.map_title = "Geladener Spielstand".to_string();
        true
    }

    // ---- Split screen (2 independent cameras / actions) ----

    pub fn start_split_screen_demo(&mut self) -> u32 {
        let config = MatchConfig::free_play(2).expect("valid 2-player setup");
        if !self.start_free_play_cmd(&serde_json::to_string(&config).unwrap_or_default()) {
            return 0;
        }
        self.split_mode = true;
        self.ai_settlement_enabled = false;
        self.map_title = "Splitscreen (2 Spieler)".to_string();
        self.center_camera_on_player_hq(0);
        self.center_camera2_on_player(1);
        2
    }

    fn center_camera2_on_player(&mut self, player: u8) {
        if let Some(b) = self
            .world
            .economy
            .buildings
            .iter()
            .find(|b| b.player == player && b.kind == BuildingKind::Headquarters)
        {
            let (wx, wy) = node_world_pos(
                b.node.x,
                b.node.y,
                self.world.heights[b.node.index(self.world.width)],
            );
            self.camera2.center_x = wx;
            self.camera2.center_y = wy;
        }
    }

    pub fn split_screen_active(&self) -> bool {
        self.split_mode
    }

    pub fn set_viewport2(&mut self, width: f32, height: f32) {
        self.camera2.viewport_w = width.max(1.0);
        self.camera2.viewport_h = height.max(1.0);
    }

    pub fn pan_camera2(&mut self, dx_screen: f32, dy_screen: f32) {
        self.camera2.center_x -= dx_screen / self.camera2.zoom;
        self.camera2.center_y -= dy_screen / self.camera2.zoom;
    }

    pub fn zoom_at_cursor2(&mut self, screen_x: f32, screen_y: f32, factor: f32) {
        self.camera2.zoom_at_cursor(screen_x, screen_y, factor);
    }

    pub fn camera_state2(&self) -> Float32Array {
        Float32Array::from(
            [
                self.camera2.center_x,
                self.camera2.center_y,
                self.camera2.zoom,
                self.camera2.viewport_w,
                self.camera2.viewport_h,
            ]
            .as_slice(),
        )
    }

    pub fn pick_screen_node2(&self, screen_x: f32, screen_y: f32) -> Uint16Array {
        let (wx, wy) = self.camera2.screen_to_world(screen_x, screen_y);
        let hit = pick_terrain_exact(&self.world, wx, wy);
        let idx = hit.node.index(self.world.width);
        let site = self.world.building_sites[idx] as u16;
        Uint16Array::from(
            [
                hit.node.x,
                hit.node.y,
                hit.elevation as u16,
                site,
                u16::from(hit.is_up_triangle),
            ]
            .as_slice(),
        )
    }

    pub fn place_flag_for_player(&mut self, player: u8, x: u16, y: u16) -> u32 {
        let node = HexNode::new(x, y);
        if x >= self.world.width || y >= self.world.height {
            return 0;
        }
        self.world
            .apply_command(SimCommand::PlaceFlag { player, node });
        self.world.logistics.flag_id_at_node(node).unwrap_or(0)
    }

    // ---- In-game map editor ----

    pub fn editor_begin(&mut self) -> bool {
        self.world = SimWorld::generate_standalone_island(64, 64, 0x4544_4954_4F52);
        self.editor_mode = true;
        self.campaign_current = None;
        self.free_play_state = None;
        self.split_mode = false;
        self.ai_settlement_enabled = false;
        self.map_title = "Karteneditor".to_string();
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh(&self.world);
        true
    }

    pub fn editor_active(&self) -> bool {
        self.editor_mode
    }

    pub fn editor_apply_brush_cmd(&mut self, x: u16, y: u16, brush: u8, param: u8) -> bool {
        let node = HexNode::new(x, y);
        if x >= self.world.width || y >= self.world.height {
            return false;
        }
        let b = match brush {
            0 => EditorBrush::Raise(param.max(1)),
            1 => EditorBrush::Lower(param.max(1)),
            2 => EditorBrush::BiomeUp(biome_from_u8(param)),
            3 => EditorBrush::BiomeDown(biome_from_u8(param)),
            4 => EditorBrush::Tree(param.clamp(1, 4)),
            5 => EditorBrush::Granite(param.clamp(1, 6)),
            6 => EditorBrush::Critter(param),
            7 => EditorBrush::Resource(match param {
                1 => UndergroundResource::Water(4),
                2 => UndergroundResource::Coal(4),
                3 => UndergroundResource::Iron(4),
                4 => UndergroundResource::Gold(4),
                5 => UndergroundResource::Granite(4),
                6 => UndergroundResource::Fish(4),
                _ => UndergroundResource::None,
            }),
            8 => EditorBrush::Hq(param.min(6)),
            _ => EditorBrush::ClearObject,
        };
        let ok = apply_editor_brush(&mut self.world, node, b);
        if ok {
            self.terrain_dirty = true;
            self.cached_terrain = build_terrain_mesh(&self.world);
        }
        ok
    }

    pub fn editor_node_state(&self, x: u16, y: u16) -> Uint16Array {
        if x >= self.world.width || y >= self.world.height {
            return Uint16Array::from([0u16; 6].as_slice());
        }
        let idx = HexNode::new(x, y).index(self.world.width);
        Uint16Array::from(
            [
                self.world.heights[idx] as u16,
                self.world.tri_up[idx] as u16,
                self.world.tri_down[idx] as u16,
                self.world.tree_age[idx] as u16,
                self.world.granite[idx] as u16,
                match self.world.resources[idx] {
                    UndergroundResource::None => 0,
                    UndergroundResource::Water(_) => 1,
                    UndergroundResource::Coal(_) => 2,
                    UndergroundResource::Iron(_) => 3,
                    UndergroundResource::Gold(_) => 4,
                    UndergroundResource::Granite(_) => 5,
                    UndergroundResource::Fish(_) => 6,
                },
            ]
            .as_slice(),
        )
    }

    pub fn editor_validate_json(&self) -> String {
        let v = validate_start(&self.world);
        serde_json::json!({
            "valid": v.valid,
            "errors": v.errors,
            "hq_count": v.hq_count,
            "buildable_tiles": v.buildable_tiles,
            "has_coal": v.has_coal,
            "has_iron": v.has_iron,
            "has_gold": v.has_gold,
            "has_granite": v.has_granite,
            "has_water": v.has_water,
            "has_fish": v.has_fish,
            "critters": self.world.critters.len(),
            "hq_nodes": self.world.hq_nodes.iter().map(|&(pid, _, n)| serde_json::json!({"player": pid, "x": n.x, "y": n.y})).collect::<Vec<_>>(),
        })
        .to_string()
    }

    pub fn editor_export_wld(&self, title: &str) -> Uint8Array {
        let bytes = export_world_wld(&self.world, title);
        Uint8Array::from(bytes.as_slice())
    }

    pub fn editor_import_wld(&mut self, bytes: &[u8], seed: u32) -> Result<String, JsValue> {
        match import_world_wld(bytes, seed as u64) {
            Ok(mut world) => {
                world.economy = Economy::new();
                world.military = MilitaryState::new_for_world(world.width, world.height);
                world.outdoor = OutdoorState::new_for_world(world.width, world.height);
                let title = format!("{}x{}", world.width, world.height);
                self.world = world;
                self.editor_mode = true;
                self.campaign_current = None;
                self.free_play_state = None;
                self.split_mode = false;
                self.terrain_dirty = true;
                self.cached_terrain = build_terrain_mesh(&self.world);
                Ok(title)
            }
            Err(e) => Err(JsValue::from_str(&e)),
        }
    }

    pub fn editor_test_play(&mut self) -> bool {
        let Some(&(pid, nation, hq_node)) = self.world.hq_nodes.first() else {
            return false;
        };
        self.world.economy = Economy::new();
        let p = self.world.economy.add_player(nation);
        let hq = self.world.economy.spawn_headquarters(p, hq_node);
        self.world.economy.seed_demo_stock(p, hq);
        self.world.military = MilitaryState::new_for_world(self.world.width, self.world.height);
        self.world
            .military
            .ensure_players(1, self.world.width, self.world.height);
        self.world.outdoor = OutdoorState::new_for_world(self.world.width, self.world.height);
        self.editor_mode = false;
        self.map_title = format!("Testspiel (Spieler {pid})");
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh(&self.world);
        self.center_camera_on_player_hq(0);
        true
    }

    /// Loads a large 256x256 benchmark settlement world.
    pub fn start_large_benchmark_demo(&mut self, width: u16, height: u16) -> u32 {
        let w = width.clamp(32, 256);
        let h = height.clamp(32, 256);
        self.world = SimWorld::generate_standalone_island(w, h, 0x004C_4152_4745);
        self.world.economy = Economy::build_demo_for_all_nations(w, h);
        self.ai_settlement_enabled = false;
        self.split_mode = false;
        self.editor_mode = false;
        self.map_title = format!("Benchmark {w}×{h}");
        let idx = HexNode::new(w / 2, h / 2).index(w);
        let (wx, wy) = node_world_pos(w / 2, h / 2, self.world.heights[idx]);
        self.camera.center_x = wx;
        self.camera.center_y = wy;
        self.terrain_dirty = true;
        self.cached_terrain = build_terrain_mesh_visible(
            &self.world,
            wx - 1200.0,
            wy - 800.0,
            wx + 1200.0,
            wy + 800.0,
        );
        self.world.economy.buildings.len() as u32
    }

    /// View-frustum culled terrain mesh for large maps.
    pub fn terrain_vertices_visible(
        &self,
        center_x: f32,
        center_y: f32,
        zoom: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Float32Array {
        let (min_x, min_y, max_x, max_y) =
            view_bounds(center_x, center_y, zoom, viewport_w, viewport_h);
        let verts = build_terrain_mesh_visible(&self.world, min_x, min_y, max_x, max_y);
        Float32Array::from(verts.as_slice())
    }

    /// View-frustum culled sprite instances for large maps.
    pub fn entity_instances_visible(
        &self,
        alpha: f32,
        center_x: f32,
        center_y: f32,
        zoom: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Float32Array {
        let (min_x, min_y, max_x, max_y) =
            view_bounds(center_x, center_y, zoom, viewport_w, viewport_h);
        let instances = build_entity_instances_culled(
            &self.world,
            alpha,
            self.show_sites,
            &[],
            Some((min_x, min_y, max_x, max_y)),
        );
        Float32Array::from(instances.as_slice())
    }

    pub fn large_map_stats_json(
        &self,
        center_x: f32,
        center_y: f32,
        zoom: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> String {
        let w = self.world.width as usize;
        let h = self.world.height as usize;
        let (min_x, min_y, max_x, max_y) =
            view_bounds(center_x, center_y, zoom, viewport_w, viewport_h);
        let visible = build_terrain_mesh_visible(&self.world, min_x, min_y, max_x, max_y);
        let full_est = (w.saturating_sub(1)) * (h.saturating_sub(1)) * 6 * 14;
        let vis_entities = build_entity_instances_culled(
            &self.world,
            0.0,
            self.show_sites,
            &[],
            Some((min_x, min_y, max_x, max_y)),
        );
        let all_entities =
            build_entity_instances_culled(&self.world, 0.0, self.show_sites, &[], None);
        serde_json::json!({
            "width": self.world.width,
            "height": self.world.height,
            "visible_terrain_floats": visible.len(),
            "total_terrain_floats_approx": full_est,
            "visible_terrain_vertices": visible.len() / 14,
            "visible_entities": vis_entities.len() / 10,
            "total_entities": all_entities.len() / 10,
            "visible_surface_area": (max_x - min_x) * (max_y - min_y),
        })
        .to_string()
    }

    pub fn economy_summary_json(&self) -> String {
        let eco = &self.world.economy;
        let mut nations = Vec::with_capacity(eco.players.len());
        for p in &eco.players {
            let mut by_kind = BTreeMap::new();
            let mut own_buildings = 0usize;
            let mut own_completed = 0usize;
            let mut soldiers = 0u32;
            for b in eco.buildings.iter().filter(|b| b.player == p.player) {
                own_buildings += 1;
                if b.built {
                    own_completed += 1;
                }
                *by_kind.entry(b.kind.name_de().to_string()).or_insert(0) += 1;
                soldiers += b.soldiers as u32;
            }
            let mut produced = BTreeMap::new();
            for w in Ware::ALL {
                let n = p.produced[w.index()];
                if n > 0 {
                    produced.insert(w.name_de().to_string(), n);
                }
            }
            let mut tools_produced = BTreeMap::new();
            for t in Tool::ALL {
                let n = p.tools_produced[t.index()];
                if n > 0 {
                    tools_produced.insert(t.name_de().to_string(), n);
                }
            }
            let mut storage_wares = BTreeMap::new();
            let mut storage_professions = BTreeMap::new();
            for w in Ware::ALL {
                let n = eco.total_ware_in_storages(p.player, w);
                if n > 0 {
                    storage_wares.insert(w.name_de().to_string(), n);
                }
            }
            for prof in s2_sim::Profession::ALL {
                let n = eco.total_profession_in_storages(p.player, prof);
                if n > 0 {
                    storage_professions.insert(prof.name_de().to_string(), n);
                }
            }
            nations.push(NationEconomySummary {
                player: p.player,
                nation: p.nation.name_de().to_string(),
                style: format!("{:?}", p.nation.style()),
                buildings: own_buildings,
                completed_buildings: own_completed,
                buildings_by_kind: by_kind,
                soldiers,
                soldiers_recruited: p.soldiers_recruited,
                produced,
                tools_produced,
                storage_wares,
                storage_professions,
            });
        }
        let summary = EconomySummary {
            active: !eco.is_empty(),
            buildings: eco.buildings.len(),
            completed_buildings: eco.buildings.iter().filter(|b| b.built).count(),
            jobs: eco.jobs.len(),
            rejected_deliveries: eco.rejected_deliveries,
            jobs_created: eco.jobs_created,
            deliveries_completed: eco.deliveries_completed,
            nations,
        };
        serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
    }
}

fn storage_item_from_index(profession: bool, index: u8) -> Option<StorageItem> {
    if profession {
        s2_sim::Profession::ALL
            .get(index as usize)
            .map(|&p| StorageItem::Profession(p))
    } else {
        Ware::ALL.get(index as usize).map(|&w| StorageItem::Ware(w))
    }
}

/// Inspect any local Settlers II binary file in-memory inside WASM and return JSON metadata.
#[wasm_bindgen]
pub fn wasm_inspect_asset_bytes(file_name: &str, bytes: &[u8]) -> Result<String, JsValue> {
    let upper = file_name.to_ascii_uppercase();
    let report = match DetectedFormat::detect(bytes) {
        DetectedFormat::WldMap => {
            let map = WldMap::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let hq_count = map.valid_hq_starts().len();
            AssetInspectReport {
                format: "WLD".to_string(),
                summary: format!(
                    "{} ({}x{}, {:?}, {} HQs)",
                    map.title, map.width, map.height, map.landscape, hq_count
                ),
                title: Some(map.title),
                width: Some(map.width),
                height: Some(map.height),
                items: Some(hq_count),
            }
        }
        DetectedFormat::LstArchive => {
            let lst = LstArchive::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            AssetInspectReport {
                format: "LST".to_string(),
                summary: format!("{} Einträge aktiv", lst.used_count()),
                title: None,
                width: None,
                height: None,
                items: Some(lst.used_count()),
            }
        }
        DetectedFormat::BobSpriteSet => {
            let bob = BobFile::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            AssetInspectReport {
                format: "BOB".to_string(),
                summary: format!(
                    "96 Körper, {} Overlays, {} Gruppen",
                    bob.overlay_headers.len(),
                    bob.group_count()
                ),
                title: None,
                width: Some(32),
                height: None,
                items: Some(bob.links.len()),
            }
        }
        DetectedFormat::IffPbm => {
            let img = IffImage::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            AssetInspectReport {
                format: "LBM/BBM".to_string(),
                summary: format!(
                    "{}x{} ({} Bitplanes)",
                    img.width, img.height, img.num_planes
                ),
                title: None,
                width: Some(img.width),
                height: Some(img.height),
                items: Some(img.palette.cycle_ranges.len()),
            }
        }
        DetectedFormat::IffXmidi => {
            let song = XmidiSong::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let notes: usize = song.tracks.iter().map(|t| t.notes.len()).sum();
            AssetInspectReport {
                format: "XMIDI".to_string(),
                summary: format!("{} Spuren, {} Noten", song.tracks.len(), notes),
                title: None,
                width: None,
                height: None,
                items: Some(notes),
            }
        }
        DetectedFormat::GerBinaryStrings => {
            let ger = GerFile::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            AssetInspectReport {
                format: "GER".to_string(),
                summary: format!("{} Texte", ger.string_count()),
                title: None,
                width: None,
                height: None,
                items: Some(ger.string_count()),
            }
        }
        DetectedFormat::GouraudTable => {
            let _ = GouraudTable::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
            AssetInspectReport {
                format: "GOURAUD".to_string(),
                summary: "256x256 Schattierungstabelle".to_string(),
                title: None,
                width: Some(256),
                height: Some(256),
                items: Some(65_536),
            }
        }
        DetectedFormat::PlainTextOrRtx | DetectedFormat::Unknown => {
            if upper.ends_with(".RTX") {
                let rtx = RtxMission::parse(bytes);
                AssetInspectReport {
                    format: "RTX".to_string(),
                    summary: format!(
                        "Karte {:?}, {} Befehle",
                        rtx.map_id,
                        rtx.raw_directives.len()
                    ),
                    title: rtx.title_comment,
                    width: None,
                    height: None,
                    items: Some(rtx.raw_directives.len()),
                }
            } else if upper.ends_with(".GER") {
                let ger = GerFile::parse(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
                AssetInspectReport {
                    format: "GER_TEXT".to_string(),
                    summary: format!("{} Zeilen", ger.string_count()),
                    title: None,
                    width: None,
                    height: None,
                    items: Some(ger.string_count()),
                }
            } else {
                AssetInspectReport {
                    format: "RAW".to_string(),
                    summary: format!("{} Bytes", bytes.len()),
                    title: None,
                    width: None,
                    height: None,
                    items: None,
                }
            }
        }
    };

    serde_json::to_string(&report).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Generate a valid clean-room `.WLD` binary buffer in WASM (used by Map Editor export & local import E2E tests).
#[wasm_bindgen]
pub fn wasm_build_clean_wld_sample(title: &str, width: u16, height: u16) -> Uint8Array {
    let w = width.clamp(16, 256);
    let h = height.clamp(16, 256);
    let n = (w as usize) * (h as usize);
    let mut heights = vec![0u8; n];
    let mut tex_up = vec![0x05u8; n];
    let mut tex_down = vec![0x05u8; n];

    for y in 3..(h - 3) {
        for x in 3..(w - 3) {
            let idx = (y as usize) * (w as usize) + (x as usize);
            heights[idx] = 8 + (((x + y) % 5) as u8);
            tex_up[idx] = 0x08;
            tex_down[idx] = 0x09;
        }
    }

    let mut hq_x = [0xFFFF; 7];
    let mut hq_y = [0xFFFF; 7];
    hq_x[0] = w / 3;
    hq_y[0] = h / 2;
    hq_x[1] = (w * 2) / 3;
    hq_y[1] = h / 2;

    let wld = WldMap {
        title: title.to_string(),
        author: "S2-HD-Editor".to_string(),
        width: w,
        height: h,
        landscape: s2_formats::LandscapeType::Greenland,
        player_count: 2,
        hq_x,
        hq_y,
        invalid_flag: 0,
        player_faces: [0, 2, 0, 0, 0, 0, 0],
        areas: vec![s2_formats::WldArea::default(); 250],
        blocks: s2_formats::WldBlocks {
            heights,
            tex_up,
            tex_down,
            roads: vec![0; n],
            object_index: vec![1; n],
            object_type: vec![0; n],
            animals_layer: vec![0; n],
            unknown7: vec![0; n],
            build_sites: vec![4; n],
            unknown9: vec![7; n],
            unknown10: vec![0; n],
            resources: vec![0x21; n],
            gouraud: vec![64; n],
            passability_areas: vec![1; n],
        },
        extra_animals: Vec::new(),
        had_shifted_header: false,
    };

    let bytes = wld.to_wld_bytes();
    Uint8Array::from(bytes.as_slice())
}

/// Decodes an imported original `TEX*.LBM` IFF terrain atlas into raw 8-bit indexed pixels,
/// 256x3 RGB palette bytes, and flat `[low, high, rate, flags]` CRNG color-cycling ranges
/// for GPU xBRZ upscaling & real-time water/lava palette cycling!
#[wasm_bindgen]
pub struct DecodedIndexedAtlas {
    width: u16,
    height: u16,
    pixels: Vec<u8>,
    palette_rgb: Vec<u8>,
    cycle_ranges: Vec<u16>,
}

#[wasm_bindgen]
impl DecodedIndexedAtlas {
    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }

    pub fn pixels(&self) -> Uint8Array {
        Uint8Array::from(self.pixels.as_slice())
    }

    pub fn palette_rgb(&self) -> Uint8Array {
        Uint8Array::from(self.palette_rgb.as_slice())
    }

    pub fn cycle_ranges(&self) -> Uint16Array {
        Uint16Array::from(self.cycle_ranges.as_slice())
    }
}

#[wasm_bindgen]
pub fn wasm_decode_iff_indexed_atlas(lbm_bytes: &[u8]) -> Result<DecodedIndexedAtlas, JsValue> {
    let img = IffImage::parse(lbm_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let mut palette_rgb = Vec::with_capacity(768);
    for c in &img.palette.colors {
        palette_rgb.push(c.r);
        palette_rgb.push(c.g);
        palette_rgb.push(c.b);
    }
    let mut cycle_ranges = Vec::new();
    for cr in &img.palette.cycle_ranges {
        if cr.is_active() {
            cycle_ranges.extend_from_slice(&[cr.low as u16, cr.high as u16, cr.rate, cr.flags]);
        }
    }
    Ok(DecodedIndexedAtlas {
        width: img.width,
        height: img.height,
        pixels: img.pixels,
        palette_rgb,
        cycle_ranges,
    })
}

/// Decode an IFF `XMID` (`SNG_*.DAT` or `SOUND.LST` track 0) into JSON note events for WebAudio playback.
#[wasm_bindgen]
pub fn wasm_decode_xmidi_json(xmidi_bytes: &[u8]) -> Result<String, JsValue> {
    let song = XmidiSong::parse(xmidi_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    serde_json::to_string(&song).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Extract a specific `SOUND.LST` PCM effect slot (`slot_index`) as normalized `Float32Array` (`11025 Hz`).
#[wasm_bindgen]
pub fn wasm_extract_sound_lst_pcm(
    sound_lst_bytes: &[u8],
    slot_index: usize,
) -> Result<Float32Array, JsValue> {
    let lst = LstArchive::parse(sound_lst_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    match lst.items.get(slot_index) {
        Some(ArchiveItem::Sound(SoundEntry::Pcm(pcm))) => {
            let f32s = pcm.to_f32_samples();
            Ok(Float32Array::from(f32s.as_slice()))
        }
        _ => Err(JsValue::from_str(
            "requested SOUND.LST slot does not contain PCM audio",
        )),
    }
}

/// Runs the deterministic AI benchmark scenario inside WebAssembly (x86_64 == wasm32).
#[wasm_bindgen]
pub fn wasm_run_ai_determinism_benchmark_hex() -> String {
    format!(
        "{:016X}",
        run_ai_determinism_scenario(AI_GOLDEN_BENCHMARK_TICKS)
    )
}

/// Returns the pinned golden hash of the AI benchmark scenario.
#[wasm_bindgen]
pub fn wasm_ai_golden_hash_hex() -> String {
    format!("{:016X}", AI_GOLDEN_SCENARIO_HASH)
}

/// Runs the exact 10,000-tick determinism benchmark inside WebAssembly and returns the 16-char hex hash.
#[wasm_bindgen]
pub fn wasm_run_10k_determinism_benchmark_hex() -> String {
    format!("{:016X}", run_10k_determinism_benchmark())
}

/// Returns the pinned golden 10,000-tick 64-bit hash hex string expected on both x86_64 and wasm32.
#[wasm_bindgen]
pub fn wasm_golden_10k_hash_hex() -> String {
    format!("{:016X}", GOLDEN_10K_STATE_HASH)
}

/// Decoded RGBA8 sprite extracted in-memory from a local `.LST` or `.BOB` archive.
#[wasm_bindgen]
pub struct DecodedRgbaSprite {
    width: u16,
    height: u16,
    nx: i16,
    ny: i16,
    rgba: Vec<u8>,
}

#[wasm_bindgen]
impl DecodedRgbaSprite {
    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }

    pub fn nx(&self) -> i16 {
        self.nx
    }

    pub fn ny(&self) -> i16 {
        self.ny
    }

    pub fn rgba(&self) -> Uint8Array {
        Uint8Array::from(self.rgba.as_slice())
    }
}

fn resolve_palette(palette_rgb: &[u8], embedded: Option<&Palette256>) -> Palette256 {
    if palette_rgb.len() >= 768
        && let Ok(p) = Palette256::from_rgb_bytes(palette_rgb, Some(254))
    {
        return p;
    }
    if let Some(emb) = embedded {
        return emb.clone();
    }
    Palette256::default()
}

/// Decode an original `.LST` sprite (`BitmapRle`, `BitmapPlayer`, `BitmapShadow`, or `BitmapRaw`)
/// to RGBA8. Pass `player_id = 0..6` for baked player color, or `player_id = 255` (`0xFF`) for
/// dynamic GPU team-color remapping!
#[wasm_bindgen]
pub fn wasm_decode_lst_sprite_rgba(
    lst_bytes: &[u8],
    item_index: usize,
    palette_rgb: &[u8],
    player_id: u8,
) -> Result<DecodedRgbaSprite, JsValue> {
    let lst = LstArchive::parse(lst_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let spr = lst
        .sprite_at(item_index)
        .ok_or_else(|| JsValue::from_str("LST slot does not contain a bitmap sprite"))?;
    let pal = resolve_palette(palette_rgb, lst.first_palette());
    let rgba = spr.render_rgba(&pal, player_id);
    Ok(DecodedRgbaSprite {
        width: spr.width,
        height: spr.height,
        nx: spr.nx,
        ny: spr.ny,
        rgba,
    })
}

/// Decode & compose a 6-direction `.BOB` settler body + tool/ware overlay frame to RGBA8
/// with player-color remapping (`player_id = 0..6`, or `255` for GPU dynamic team-key remapping).
#[wasm_bindgen]
pub fn wasm_decode_bob_frame_rgba(
    bob_bytes: &[u8],
    group_id: usize,
    fat: bool,
    direction: u8,
    anim_step: u8,
    palette_rgb: &[u8],
    player_id: u8,
) -> Result<DecodedRgbaSprite, JsValue> {
    let bob = BobFile::parse(bob_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let pal = resolve_palette(palette_rgb, None);
    let composed = bob.compose_sprite(group_id, fat, direction, anim_step);
    let rgba = composed.render_rgba(&pal, player_id);
    Ok(DecodedRgbaSprite {
        width: composed.width,
        height: composed.height,
        nx: composed.nx,
        ny: composed.ny,
        rgba,
    })
}

/// Build a valid clean-room `.LST` binary archive (0 proprietary bytes!) containing an embedded
/// `BobType = 5` palette + a `BobType = 4` player-colored RLE sprite for E2E pipeline tests.
#[wasm_bindgen]
pub fn wasm_build_clean_lst_sample() -> Uint8Array {
    let pal = Palette256::default();
    let mut out = Vec::with_capacity(2048);
    out.extend_from_slice(&0x4E20u16.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());

    // Item 0: used = 1, BobType 5 palette (256 colors)
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&5u16.to_le_bytes());
    out.extend_from_slice(&256u16.to_le_bytes());
    for c in &pal.colors {
        out.extend_from_slice(&[c.r, c.g, c.b]);
    }

    // Item 1: used = 1, BobType 4 player-colored 32x32 RLE banner/keep sprite
    let w = 32u16;
    let h = 32u16;
    let mut lines: Vec<Vec<u8>> = Vec::with_capacity(h as usize);
    for y in 0..32u8 {
        let mut row = Vec::new();
        if (4..28).contains(&y) {
            row.push(6);
            if y < 14 {
                row.push(0x80 + 20);
                row.push((y - 4) & 7);
            } else {
                row.push(0xC0 + 6);
                row.push(190);
                row.push(0x80 + 8);
                row.push(5);
                row.push(0xC0 + 6);
                row.push(165);
            }
        } else {
            row.push(32);
        }
        lines.push(row);
    }

    let table_bytes = (h as usize) * 2;
    let mut block = Vec::new();
    let mut cur_off = table_bytes as u16;
    for line in &lines {
        block.extend_from_slice(&cur_off.to_le_bytes());
        cur_off += line.len() as u16;
    }
    for line in &lines {
        block.extend_from_slice(line);
    }

    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16i16.to_le_bytes());
    out.extend_from_slice(&28i16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(block.len() as u32).to_le_bytes());
    out.extend_from_slice(&block);

    Uint8Array::from(out.as_slice())
}

/// Build a valid clean-room `.BOB` (`0x01F6`) binary sprite archive (0 proprietary bytes!)
/// with 96 body frames, 6 directional tool/ware overlays, and player-colored tunics.
#[wasm_bindgen]
pub fn wasm_build_clean_bob_sample() -> Uint8Array {
    let mut out = Vec::with_capacity(4096);
    out.extend_from_slice(&0x01F6u16.to_le_bytes());

    let mut body_pool = Vec::new();
    let mut body_offsets = Vec::with_capacity(16);
    for y in 0..16u8 {
        body_offsets.push(body_pool.len() as u16);
        if (2..6).contains(&y) {
            body_pool.extend_from_slice(&[13, 0xC0 + 6, 210, 13]);
        } else if (6..12).contains(&y) {
            body_pool.extend_from_slice(&[12, 0x80 + 8, 2 + (y & 3), 12]);
        } else if (12..15).contains(&y) {
            body_pool.extend_from_slice(&[13, 0xC0 + 2, 95, 2, 0xC0 + 2, 95, 13]);
        } else {
            body_pool.push(32);
        }
    }
    out.extend_from_slice(&0x01F5u16.to_le_bytes());
    out.extend_from_slice(&(body_pool.len() as u16).to_le_bytes());
    out.extend_from_slice(&body_pool);

    for _ in 0..96 {
        out.extend_from_slice(&0x01F4u16.to_le_bytes());
        out.push(16);
        for &off in &body_offsets {
            out.extend_from_slice(&off.to_le_bytes());
        }
        out.push(14);
    }

    let mut ov_line_offsets_per_dir = Vec::with_capacity(6);
    for dir in 0..6u8 {
        let mut pool = Vec::new();
        let mut offs = Vec::with_capacity(12);
        let x_pad = 8 + dir * 2;
        for y in 0..12u8 {
            offs.push(pool.len() as u16);
            if (3..8).contains(&y) {
                pool.extend_from_slice(&[x_pad, 0xC0 + 5, 230, 32 - x_pad - 5]);
            } else {
                pool.push(32);
            }
        }
        out.extend_from_slice(&0x01F5u16.to_le_bytes());
        out.extend_from_slice(&(pool.len() as u16).to_le_bytes());
        out.extend_from_slice(&pool);
        ov_line_offsets_per_dir.push(offs);
    }

    out.extend_from_slice(&6u16.to_le_bytes());
    for offs in &ov_line_offsets_per_dir {
        out.extend_from_slice(&0x01F4u16.to_le_bytes());
        out.push(12);
        for &off in offs {
            out.extend_from_slice(&off.to_le_bytes());
        }
        out.push(12);
    }

    out.extend_from_slice(&96u16.to_le_bytes());
    for _step in 0..8u16 {
        for _fat in 0..2u16 {
            for dir in 0..6u16 {
                out.extend_from_slice(&dir.to_le_bytes());
                out.extend_from_slice(&0u16.to_le_bytes());
            }
        }
    }

    Uint8Array::from(out.as_slice())
}

fn biome_from_u8(v: u8) -> BiomeKind {
    match v % 11 {
        0 => BiomeKind::DeepWater,
        1 => BiomeKind::ShallowWater,
        2 => BiomeKind::SandBeach,
        3 => BiomeKind::Meadow,
        4 => BiomeKind::FlowerMeadow,
        5 => BiomeKind::Steppe,
        6 => BiomeKind::MountainMeadow,
        7 => BiomeKind::MountainRock,
        8 => BiomeKind::SnowPeak,
        9 => BiomeKind::Swamp,
        _ => BiomeKind::Lava,
    }
}

fn building_site_ok(world: &SimWorld, node: HexNode) -> bool {
    if node.x >= world.width || node.y >= world.height {
        return false;
    }
    let idx = node.index(world.width);
    matches!(
        world.building_sites[idx],
        BuildingSite::Hut | BuildingSite::House | BuildingSite::Castle | BuildingSite::Harbor
    )
}

fn view_bounds(
    center_x: f32,
    center_y: f32,
    zoom: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32, f32, f32) {
    let z = zoom.max(0.25);
    let half_w = viewport_w.max(1.0) / (2.0 * z) + 160.0;
    let half_h = viewport_h.max(1.0) / (2.0 * z) + 160.0;
    (
        center_x - half_w,
        center_y - half_h,
        center_x + half_w,
        center_y + half_h,
    )
}
