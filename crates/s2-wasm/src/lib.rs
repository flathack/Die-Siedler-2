//! `wasm-bindgen` browser bridge for Die Siedler II HD Remake.

use js_sys::{Float32Array, Uint8Array, Uint16Array, Uint32Array};
use s2_ai::AiController;
use s2_formats::{
    ArchiveItem, BobFile, DetectedFormat, GerFile, GouraudTable, IffImage, LstArchive, RtxMission,
    SoundEntry, WldMap, XmidiSong,
};
use s2_render::{
    Camera2D, build_entity_instances, build_road_mesh, build_terrain_mesh, node_world_pos,
    pick_terrain_exact,
};
use s2_sim::{
    BuildingKind, BuildingSite, Economy, GOLDEN_10K_STATE_HASH, HexDir, HexNode, RoadKind,
    SIM_TICK_MS, SimCommand, SimWorld, StorageItem, Tool, Ware, WareDestination, WareType,
    build_road_auto, build_road_steps, demolish_road, place_flag_entity, populate_outdoor_demo,
    run_10k_determinism_benchmark,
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

#[wasm_bindgen]
pub struct WasmGameEngine {
    world: SimWorld,
    ai: AiController,
    camera: Camera2D,
    terrain_dirty: bool,
    cached_terrain: Vec<f32>,
    map_title: String,
    show_sites: bool,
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
        self.map_title = title.clone();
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
        let cmds = self.ai.poll_commands(&self.world);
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

    pub fn road_vertices(&self) -> Float32Array {
        let verts = build_road_mesh(&self.world);
        Float32Array::from(verts.as_slice())
    }

    pub fn entity_instances(&self, alpha: f32) -> Float32Array {
        let instances = build_entity_instances(&self.world, alpha, self.show_sites);
        Float32Array::from(instances.as_slice())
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
