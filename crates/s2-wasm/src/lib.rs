//! WebAssembly-Schnittstelle fuer Browser-Simulation, lokalen Datenimport,
//! HD-Darstellung, Spielstaende, Editor und Splitscreen.

use s2_formats::{
    RtxCommand, WldMap, decode_iff_lbm_rgba, decode_sound_lst, encode_wld, inspect_bob,
    inspect_lst, parse_ger, parse_idx, parse_iff_lbm, parse_rtx, parse_wld,
};
use s2_inventory::{InventoryInputEntry, analyze_entries};
use s2_render::mesh::{build_dual_triangle_terrain_vertices, terrain_vertices_as_f32};
use s2_render::{
    Camera2D, RenderBackendKind, audit_hd_asset_pack, build_render_frame_interpolated,
    builtin_hd_asset_manifest,
};
use s2_sim::editor::{EditorBrush, MapEditor};
use s2_sim::map::{StartPoint, WorldMap};
use s2_sim::replay::{LockstepSession, LockstepTurnPacket};
use s2_sim::save::{deserialize_save, serialize_save};
use s2_sim::scenario::{FreePlayConfig, builtin_test_campaign};
use s2_sim::types::{
    BuildingKind, LandscapeTheme, MapObject, PlayerCommand, PlayerId, ResourceDeposit,
    ResourceKind, Terrain, TileCoord, Wildlife, WildlifeKind,
};
use s2_sim::{Simulation, TickClock};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

/// Wandelt eine lokal importierte Siedler-2-WLD-Karte in das eigene `WorldMap`-Modell um (Issue #6).
pub fn convert_wld_to_world_map(wld: &WldMap, source_id: &str) -> WorldMap {
    let theme = match wld.landscape_id {
        1 => LandscapeTheme::Wasteland,
        2 => LandscapeTheme::Winter,
        _ => LandscapeTheme::Greenland,
    };
    let mut map = WorldMap::new(
        if wld.title.is_empty() {
            source_id.to_string()
        } else {
            wld.title.clone()
        },
        source_id.to_string(),
        wld.width,
        wld.height,
        theme,
    );

    let len = (wld.width as usize) * (wld.height as usize);
    for i in 0..len {
        let t1 = wld.terrain_t1[i] & 0x3F;
        let harbor_bit = (wld.terrain_t1[i] & 0x40) != 0;
        let terrain = match t1 {
            0x05 | 0x06 => Terrain::Water,
            0x04 => Terrain::Coast,
            0x01 | 0x0B | 0x0C | 0x0D => Terrain::Mountain,
            0x12 => Terrain::MountainMeadow,
            0x02 => Terrain::Snow,
            0x03 => Terrain::Swamp,
            0x07 | 0x0E => Terrain::Desert,
            0x10 => Terrain::Lava,
            0x00 => Terrain::Savannah,
            0x0F => Terrain::Steppe,
            _ => Terrain::Meadow,
        };

        let obj_type = wld.object_type[i];
        let obj_idx = wld.object_index[i];
        let object = if matches!(obj_type, 0xC4..=0xC6) {
            MapObject::Tree { stage: 3 }
        } else if matches!(obj_type, 0xCC | 0xCD) {
            MapObject::Stone {
                remaining: (obj_idx & 0x07).clamp(1, 6),
            }
        } else {
            MapObject::None
        };

        let res_byte = wld.resources[i];
        let resource = match res_byte {
            0x21 => Some(ResourceDeposit {
                kind: ResourceKind::Water,
                amount: 16,
                discovered: false,
            }),
            0x40..=0x47 => Some(ResourceDeposit {
                kind: ResourceKind::Coal,
                amount: (res_byte - 0x40 + 1) * 2,
                discovered: false,
            }),
            0x48..=0x4F => Some(ResourceDeposit {
                kind: ResourceKind::IronOre,
                amount: (res_byte - 0x48 + 1) * 2,
                discovered: false,
            }),
            0x50..=0x57 => Some(ResourceDeposit {
                kind: ResourceKind::GoldOre,
                amount: (res_byte - 0x50 + 1) * 2,
                discovered: false,
            }),
            0x58..=0x5F => Some(ResourceDeposit {
                kind: ResourceKind::Granite,
                amount: (res_byte - 0x58 + 1) * 2,
                discovered: false,
            }),
            0x87 => Some(ResourceDeposit {
                kind: ResourceKind::Fish,
                amount: 12,
                discovered: true,
            }),
            _ => None,
        };

        map.tiles[i].elevation = wld.heights[i];
        map.tiles[i].terrain = terrain;
        let t2 = wld.terrain_t2[i] & 0x3F;
        map.tiles[i].terrain_usd = match t2 {
            0x05 | 0x06 => Terrain::Water,
            0x04 => Terrain::Coast,
            0x01 | 0x0B | 0x0C | 0x0D => Terrain::Mountain,
            0x12 => Terrain::MountainMeadow,
            0x02 => Terrain::Snow,
            0x03 => Terrain::Swamp,
            0x07 | 0x0E => Terrain::Desert,
            0x10 => Terrain::Lava,
            0x00 => Terrain::Savannah,
            0x0F => Terrain::Steppe,
            _ => Terrain::Meadow,
        };
        map.tiles[i].gouraud = wld.shading.get(i).copied().unwrap_or(128);
        map.tiles[i].wld_build_quality = wld.build_quality.get(i).copied();
        map.tiles[i].object = object;
        map.tiles[i].resource = resource;
        map.tiles[i].harbor_spot = harbor_bit;
    }

    map.start_points = wld
        .start_points
        .iter()
        .enumerate()
        .map(|(slot, &(x, y))| StartPoint {
            slot: slot as u8,
            coord: TileCoord::new(x, y),
        })
        .collect();
    map.recompute_gouraud();
    map.recompute_all_build_sites();
    map
}

/// Dekodiert eine lokal ausgewaehlte `.LBM`/`.BBM`-Datei in RGBA8-Pixel fuer lokale Vorschau (#29).
#[wasm_bindgen]
pub fn decode_local_lbm_rgba_json(bytes: &[u8]) -> Result<String, JsValue> {
    let img = decode_iff_lbm_rgba(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    serde_json::to_string(&img).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Dekodiert lokale `SOUND.LST`-Eintraege (PCM8 & XMIDI) fuer den Browser-Audioplayer (#29 & #46).
#[wasm_bindgen]
pub fn decode_local_sound_lst_json(bytes: &[u8]) -> Result<String, JsValue> {
    let entries = decode_sound_lst(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    serde_json::to_string(&entries).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Deterministischer Referenzlauf fuer den Vergleich Nativ vs. Browser-WASM (Issue #4).
#[wasm_bindgen]
pub fn run_determinism_check(seed: u64, steps: u32) -> String {
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.seed = seed;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
    // Festes Eingabeprotokoll
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: s2_sim::types::BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        Some(5),
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: s2_sim::types::BuildingKind::Sawmill,
            at: TileCoord::new(13, 15),
        },
        Some(10),
    );
    sim.step_many(steps as u64);
    format!("{:016x}", sim.state_hash())
}

#[derive(Deserialize)]
struct BrowserInventoryItem {
    relative_path: String,
    size_bytes: u64,
    header_bytes: Vec<u8>,
}

/// Analysiert lokal im Browser ausgewaehlte Dateien ohne Netzwerkuebertragung (Issues #2 & #5).
#[wasm_bindgen]
pub fn analyze_local_files_json(items_json: &str) -> Result<String, JsValue> {
    let items: Vec<BrowserInventoryItem> = serde_json::from_str(items_json)
        .map_err(|e| JsValue::from_str(&format!("Ungueltige Dateiliste: {e}")))?;
    let inputs = items
        .into_iter()
        .map(|i| InventoryInputEntry {
            relative_path: i.relative_path,
            size_bytes: i.size_bytes,
            header_bytes: i.header_bytes,
        })
        .collect();
    let report = analyze_entries(inputs);
    serde_json::to_string(&report).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Inspiziert eine einzelne lokal gewaehlte Datei im Browser (WLD, GER, RTX, LST, BOB, LBM/BBM, IDX).
#[wasm_bindgen]
pub fn inspect_local_file(filename: &str, bytes: &[u8]) -> Result<String, JsValue> {
    let upper = filename.to_ascii_uppercase();
    let json = if upper.ends_with(".WLD") || upper.ends_with(".SWD") {
        let m = parse_wld(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&m)
    } else if upper.ends_with(".GER") || upper.ends_with(".ENG") {
        let t = parse_ger(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&t)
    } else if upper.ends_with(".RTX") {
        let r = parse_rtx(bytes);
        serde_json::to_string(&r)
    } else if upper.ends_with(".LST") {
        let l = inspect_lst(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&l)
    } else if upper.ends_with(".BOB") {
        let b = inspect_bob(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&b)
    } else if upper.ends_with(".LBM") || upper.ends_with(".BBM") {
        let i = parse_iff_lbm(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&i)
    } else if upper.ends_with(".IDX") {
        let i = parse_idx(bytes, None).map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&i)
    } else {
        return Err(JsValue::from_str(
            "Nicht unterstuetzte Dateiendung fuer Inspektion",
        ));
    };
    json.map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Liefert das HD-Asset-Audit fuer die Browser-Diagnose (Issue #26).
#[wasm_bindgen]
pub fn hd_asset_audit_json() -> String {
    let manifest = builtin_hd_asset_manifest();
    let report = audit_hd_asset_pack(&manifest);
    serde_json::to_string(&report).unwrap_or_default()
}

/// Liefert die eingebaute Testkampagne als JSON (Issue #23).
#[wasm_bindgen]
pub fn builtin_campaign_json() -> String {
    serde_json::to_string(&builtin_test_campaign()).unwrap_or_default()
}

/// Haupt-Spielhandle fuer den Browser (unterstuetzt 1 Spieler, KI und 2-Spieler-Splitscreen!).
#[wasm_bindgen]
pub struct WasmGame {
    sim: Simulation,
    clock: TickClock,
    cameras: [Camera2D; 2],
    backend: RenderBackendKind,
}

#[wasm_bindgen]
impl WasmGame {
    #[wasm_bindgen(constructor)]
    pub fn new_demo(viewport_w: f64, viewport_h: f64, dpr: f64) -> Self {
        let sim = Simulation::standalone_demo();
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        if let Some(sp) = sim.map.start_points.first() {
            cam0.focus_tile(&sim.map, sp.coord);
        }
        if let Some(sp) = sim.map.start_points.get(1) {
            cam1.focus_tile(&sim.map, sp.coord);
        }
        Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        }
    }

    pub fn new_skirmish(
        seed: u64,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let sim = Simulation::new(
            WorldMap::builtin_demo_map(),
            FreePlayConfig::vs_ai_skirmish(seed),
        )
        .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        cam0.focus_tile(&sim.map, sim.map.start_points[0].coord);
        cam1.focus_tile(&sim.map, sim.map.start_points[1].coord);
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn new_two_player(
        seed: u64,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let sim = Simulation::new(
            WorldMap::builtin_demo_map(),
            FreePlayConfig::local_two_player(seed),
        )
        .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w * 0.5, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w * 0.5, viewport_h, dpr);
        cam0.focus_tile(&sim.map, sim.map.start_points[0].coord);
        cam1.focus_tile(&sim.map, sim.map.start_points[1].coord);
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    /// Erstellt eine grosse 256x256-Kontinentpartie fuer den 60-FPS-Lasttest (#50).
    pub fn new_large_256(
        seed: u64,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let mut cfg = FreePlayConfig::vs_ai_skirmish(seed);
        cfg.fog_of_war = false;
        let sim = Simulation::new(WorldMap::builtin_large_256_map(), cfg)
            .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        cam0.focus_tile(&sim.map, sim.map.start_points[0].coord);
        cam1.focus_tile(&sim.map, sim.map.start_points[1].coord);
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    /// Wendet ein lokal importiertes Gold-1.51-`.RTX`-Missionsskript auf die laufende Karte an (#44).
    pub fn apply_rtx_script(&mut self, rtx_bytes: &[u8]) -> String {
        let info = parse_rtx(rtx_bytes);
        for cmd in &info.parsed_commands {
            match *cmd {
                RtxCommand::SetHarborAllowed { allowed } => {
                    self.sim.map.harbors_allowed = allowed;
                }
                RtxCommand::AddAnimal { x, y, species_id } => {
                    let c = TileCoord::new(x, y);
                    if self.sim.map.in_bounds(c) {
                        let id = self.sim.next_wildlife_id;
                        self.sim.next_wildlife_id += 1;
                        let kind = match species_id {
                            1 => WildlifeKind::Rabbit,
                            2 => WildlifeKind::Fox,
                            3 | 4 => WildlifeKind::Deer,
                            5 => WildlifeKind::Duck,
                            _ => WildlifeKind::Sheep,
                        };
                        self.sim.wildlife.insert(
                            id,
                            Wildlife {
                                id,
                                kind,
                                coord: c,
                                prev_coord: None,
                                facing: s2_sim::types::Direction::East,
                                move_cooldown: 12,
                                step_ticks_left: 0,
                            },
                        );
                    }
                }
                RtxCommand::SetPortal { x, y } => {
                    self.sim.scenario.current_victory = Some(
                        s2_sim::types::VictoryCondition::ReachPortal(TileCoord::new(x, y)),
                    );
                }
                RtxCommand::DisableHouse { house_id } => {
                    if let Some(&bk) = BuildingKind::ALL.get(house_id as usize)
                        && let Some(def) = &mut self.sim.scenario.active
                    {
                        def.locked_buildings.insert(bk);
                    }
                }
                _ => {}
            }
        }
        serde_json::to_string(&info).unwrap_or_default()
    }

    /// Liefert den fertigen GPU-Dreiecks-Terrain-Vertexpuffer (9 f32 pro Vertex) fuer WebGL2/WebGPU (#32).
    pub fn terrain_mesh_f32(&self, viewer: PlayerId, slot: usize) -> Vec<f32> {
        let cam = &self.cameras[slot.min(1)];
        let verts = build_dual_triangle_terrain_vertices(&self.sim, viewer, cam);
        terrain_vertices_as_f32(&verts)
    }

    pub fn new_from_wld(
        wld_bytes: &[u8],
        source_id: &str,
        config_json: &str,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let wld = parse_wld(wld_bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let map = convert_wld_to_world_map(&wld, source_id);
        let cfg: FreePlayConfig = serde_json::from_str(config_json)
            .map_err(|e| JsValue::from_str(&format!("Ungueltige Partiekonfiguration: {e}")))?;
        let sim = Simulation::new(map, cfg).map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        if let Some(sp) = sim.map.start_points.first() {
            cam0.focus_tile(&sim.map, sp.coord);
            cam1.focus_tile(&sim.map, sp.coord);
        }
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn new_from_custom_map(
        map_json: &str,
        config_json: &str,
        viewport_w: f64,
        viewport_h: f64,
        dpr: f64,
    ) -> Result<WasmGame, JsValue> {
        let editor = MapEditor::import_json(map_json).map_err(|e| JsValue::from_str(&e))?;
        let cfg: FreePlayConfig =
            serde_json::from_str(config_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let sim = Simulation::new(editor.map_clone_for_testplay(), cfg)
            .map_err(|e| JsValue::from_str(&e))?;
        let mut cam0 = Camera2D::new(viewport_w, viewport_h, dpr);
        let mut cam1 = Camera2D::new(viewport_w, viewport_h, dpr);
        if let Some(sp) = sim.map.start_points.first() {
            cam0.focus_tile(&sim.map, sp.coord);
            cam1.focus_tile(&sim.map, sp.coord);
        }
        Ok(Self {
            sim,
            clock: TickClock::default(),
            cameras: [cam0, cam1],
            backend: RenderBackendKind::WebGpu,
        })
    }

    pub fn attach_builtin_campaign_chapter(&mut self, index: usize) -> Result<(), JsValue> {
        let chapters = builtin_test_campaign();
        let def = chapters
            .get(index)
            .cloned()
            .ok_or_else(|| JsValue::from_str("Kampagnenkapitel nicht gefunden"))?;
        self.sim.attach_scenario(def);
        Ok(())
    }

    pub fn advance_frame_ms(&mut self, delta_ms: f64) -> u32 {
        let steps = self.clock.consume_frame_delta(delta_ms);
        self.sim.step_many(steps as u64);
        steps
    }

    pub fn step_once(&mut self) {
        self.sim.step_once();
    }

    pub fn step_many(&mut self, n: u32) {
        self.sim.step_many(n as u64);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.clock.set_paused(paused);
    }

    pub fn set_speed(&mut self, mult: f64) {
        self.clock.set_speed(mult);
    }

    pub fn set_tab_visible(&mut self, visible: bool) {
        self.clock.set_tab_visible(visible);
    }

    pub fn set_backend(&mut self, name: &str) {
        self.backend = match name {
            "webgpu" => RenderBackendKind::WebGpu,
            "webgl2" => RenderBackendKind::WebGl2,
            _ => RenderBackendKind::Canvas2dHd,
        };
    }

    pub fn tick(&self) -> u64 {
        self.sim.tick
    }

    pub fn state_hash_hex(&self) -> String {
        format!("{:016x}", self.sim.state_hash())
    }

    pub fn submit_command_json(&mut self, player: PlayerId, cmd_json: &str) -> Result<(), JsValue> {
        let cmd: PlayerCommand = serde_json::from_str(cmd_json)
            .map_err(|e| JsValue::from_str(&format!("Ungueltiger Befehl: {e}")))?;
        self.sim.submit_command(player, cmd, None);
        Ok(())
    }

    pub fn resize_camera(&mut self, slot: usize, w: f64, h: f64, dpr: f64) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.viewport_w = w.max(1.0);
            cam.viewport_h = h.max(1.0);
            cam.dpr = dpr.clamp(0.5, 4.0);
        }
    }

    pub fn pan_camera(&mut self, slot: usize, dx: f64, dy: f64) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.pan_screen(dx, dy);
        }
    }

    pub fn zoom_camera_at(&mut self, slot: usize, factor: f64, sx: f64, sy: f64) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.zoom_at(factor, sx, sy);
        }
    }

    pub fn focus_tile(&mut self, slot: usize, x: u16, y: u16) {
        if let Some(cam) = self.cameras.get_mut(slot) {
            cam.focus_tile(&self.sim.map, TileCoord::new(x, y));
        }
    }

    pub fn pick_tile_json(&self, slot: usize, sx: f64, sy: f64) -> String {
        let picked = self
            .cameras
            .get(slot)
            .and_then(|cam| cam.pick_tile_logical(&self.sim.map, sx, sy));
        serde_json::to_string(&picked).unwrap_or_else(|_| "null".into())
    }

    pub fn tick_alpha(&self) -> f64 {
        self.clock.fractional_alpha()
    }

    pub fn render_frame_json(
        &self,
        viewer: PlayerId,
        slot: usize,
        show_build_sites: bool,
    ) -> String {
        self.render_frame_with_alpha_json(
            viewer,
            slot,
            show_build_sites,
            self.clock.fractional_alpha(),
        )
    }

    pub fn render_frame_with_alpha_json(
        &self,
        viewer: PlayerId,
        slot: usize,
        show_build_sites: bool,
        alpha: f64,
    ) -> String {
        let cam = &self.cameras[slot.min(1)];
        let frame = build_render_frame_interpolated(
            &self.sim,
            viewer,
            cam,
            self.backend,
            show_build_sites,
            alpha,
        );
        serde_json::to_string(&frame).unwrap_or_default()
    }

    pub fn camera_json(&self, slot: usize) -> String {
        serde_json::to_string(&self.cameras[slot.min(1)]).unwrap_or_default()
    }

    pub fn hud_snapshot_json(&self, viewer: PlayerId) -> String {
        #[derive(serde::Serialize)]
        struct HudSnap<'a> {
            tick: u64,
            paused: bool,
            speed: f64,
            map_name: &'a str,
            map_width: u16,
            map_height: u16,
            balance: s2_sim::logistics::WareBalance,
            player: Option<&'a s2_sim::PlayerState>,
            buildings: Vec<&'a s2_sim::economy::Building>,
            flags: Vec<&'a s2_sim::roads::Flag>,
            roads: Vec<&'a s2_sim::roads::RoadSegment>,
            messages: Vec<&'a s2_sim::types::GameMessage>,
            rejections: &'a [s2_sim::CommandRejection],
            outcome: &'a Option<s2_sim::scenario::MatchOutcome>,
            active_scenario_title: Option<&'a str>,
        }

        let buildings: Vec<_> = self
            .sim
            .buildings
            .values()
            .filter(|b| b.owner == viewer || self.sim.is_tile_visible_for(viewer, b.coord))
            .collect();
        let flags: Vec<_> = self
            .sim
            .roads
            .flags
            .values()
            .filter(|f| f.owner == viewer)
            .collect();
        let roads: Vec<_> = self
            .sim
            .roads
            .roads
            .values()
            .filter(|r| r.owner == viewer)
            .collect();
        let messages: Vec<_> = self
            .sim
            .messages
            .iter()
            .filter(|m| m.player == viewer)
            .collect();

        let snap = HudSnap {
            tick: self.sim.tick,
            paused: self.clock.paused,
            speed: self.clock.speed_multiplier,
            map_name: &self.sim.map.name,
            map_width: self.sim.map.width,
            map_height: self.sim.map.height,
            balance: self.sim.ware_balance(),
            player: self.sim.players.get(&viewer),
            buildings,
            flags,
            roads,
            messages,
            rejections: &self.sim.rejections,
            outcome: &self.sim.scenario.outcome,
            active_scenario_title: self.sim.scenario.active.as_ref().map(|s| s.title.as_str()),
        };
        serde_json::to_string(&snap).unwrap_or_default()
    }

    pub fn preview_road_json(
        &self,
        player: PlayerId,
        from_flag: u32,
        steps_json: &str,
    ) -> Result<String, JsValue> {
        let steps: Vec<s2_sim::types::Direction> =
            serde_json::from_str(steps_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let preview = self
            .sim
            .roads
            .preview_road(&self.sim.map, player, from_flag, &steps);
        serde_json::to_string(&preview).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn find_road_steps_json(
        &self,
        player: PlayerId,
        from_flag: u32,
        goal_x: u16,
        goal_y: u16,
    ) -> String {
        let steps = self.sim.roads.find_ground_path_steps(
            &self.sim.map,
            player,
            from_flag,
            TileCoord::new(goal_x, goal_y),
        );
        serde_json::to_string(&steps).unwrap_or_else(|_| "null".into())
    }

    pub fn export_save_json(&self) -> Result<String, JsValue> {
        serialize_save(&self.sim).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn import_save_json(
        &mut self,
        raw: &str,
        expected_map_id: Option<String>,
    ) -> Result<String, JsValue> {
        let (sim, map_ref) = deserialize_save(raw, expected_map_id.as_deref())
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.sim = sim;
        serde_json::to_string(&map_ref).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

/// Karteneditor-Handle fuer den Browser (Issue #25).
#[wasm_bindgen]
pub struct WasmEditor {
    editor: MapEditor,
}

#[wasm_bindgen]
impl WasmEditor {
    #[wasm_bindgen(constructor)]
    pub fn new(width: u16, height: u16, name: &str) -> Self {
        Self {
            editor: MapEditor::new(
                width.clamp(16, 128),
                height.clamp(16, 128),
                name,
                LandscapeTheme::Greenland,
            ),
        }
    }

    pub fn apply_brush_json(
        &mut self,
        x: u16,
        y: u16,
        radius: u8,
        brush_json: &str,
    ) -> Result<bool, JsValue> {
        let brush: EditorBrush =
            serde_json::from_str(brush_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(self.editor.apply_brush(TileCoord::new(x, y), radius, brush))
    }

    pub fn undo(&mut self) -> bool {
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.editor.redo()
    }

    pub fn validate_json(&self) -> String {
        serde_json::to_string(&self.editor.validate()).unwrap_or_default()
    }

    pub fn map_json(&self) -> String {
        serde_json::to_string(self.editor.map()).unwrap_or_default()
    }

    pub fn export_exchange_json(&self) -> Result<String, JsValue> {
        self.editor
            .export_json()
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Exportiert die selbst erstellte Karte als S2-kompatible `.WLD`-Binaerdatei (#48).
    pub fn export_wld_bytes(&self) -> Result<Vec<u8>, JsValue> {
        let m = self.editor.map();
        let n = (m.width as usize) * (m.height as usize);
        let mut heights = Vec::with_capacity(n);
        let mut t1 = Vec::with_capacity(n);
        let mut t2 = Vec::with_capacity(n);
        let mut obj_idx = vec![0u8; n];
        let mut obj_type = vec![0u8; n];
        let mut resources = vec![0u8; n];
        let mut shading = Vec::with_capacity(n);

        let terr_byte = |t: Terrain, harbor: bool| -> u8 {
            let base = match t {
                Terrain::Water => 0x05,
                Terrain::Coast => 0x04,
                Terrain::Mountain => 0x01,
                Terrain::MountainMeadow => 0x12,
                Terrain::Snow => 0x02,
                Terrain::Swamp => 0x03,
                Terrain::Desert => 0x07,
                Terrain::Lava => 0x10,
                Terrain::Savannah => 0x00,
                Terrain::Steppe => 0x0F,
                Terrain::Meadow => 0x08,
            };
            if harbor { base | 0x40 } else { base }
        };

        for (i, tile) in m.tiles.iter().enumerate() {
            heights.push(tile.elevation);
            t1.push(terr_byte(tile.terrain, tile.harbor_spot));
            t2.push(terr_byte(tile.terrain_usd, false));
            shading.push(tile.gouraud);
            match tile.object {
                MapObject::Tree { stage } => {
                    obj_type[i] = 0xC4;
                    obj_idx[i] = stage;
                }
                MapObject::Stone { remaining } => {
                    obj_type[i] = 0xCC;
                    obj_idx[i] = remaining;
                }
                _ => {}
            }
            if let Some(r) = tile.resource {
                resources[i] = match r.kind {
                    ResourceKind::Water => 0x21,
                    ResourceKind::Coal => 0x40 + (r.amount / 2).min(7),
                    ResourceKind::IronOre => 0x48 + (r.amount / 2).min(7),
                    ResourceKind::GoldOre => 0x50 + (r.amount / 2).min(7),
                    ResourceKind::Granite => 0x58 + (r.amount / 2).min(7),
                    ResourceKind::Fish => 0x87,
                };
            }
        }

        let wld = WldMap {
            title: m.name.clone(),
            author: "Die-Siedler-2 HD Editor".into(),
            width: m.width,
            height: m.height,
            landscape_id: match m.theme {
                LandscapeTheme::Greenland => 0,
                LandscapeTheme::Wasteland => 1,
                LandscapeTheme::Winter => 2,
            },
            max_players: m.start_points.len().max(1) as u8,
            start_points: m
                .start_points
                .iter()
                .map(|sp| (sp.coord.x, sp.coord.y))
                .collect(),
            heights,
            terrain_t1: t1,
            terrain_t2: t2,
            roads: vec![0u8; n],
            object_index: obj_idx,
            object_type: obj_type,
            animals: vec![0u8; n],
            build_quality: vec![0u8; n],
            resources,
            shading,
            harbor_spots: Vec::new(),
            layer_summaries: Vec::new(),
            open_notes: Vec::new(),
        };
        encode_wld(&wld).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn import_exchange_json(&mut self, raw: &str) -> Result<(), JsValue> {
        self.editor = MapEditor::import_json(raw).map_err(|e| JsValue::from_str(&e))?;
        Ok(())
    }
}

/// Deterministische Lockstep-Mehrspieler-Sitzung fuer den Browser (#49).
#[wasm_bindgen]
pub struct WasmLockstep {
    session: LockstepSession,
}

#[wasm_bindgen]
impl WasmLockstep {
    #[wasm_bindgen(constructor)]
    pub fn new(participants_json: &str, ticks_per_turn: u32) -> Result<WasmLockstep, JsValue> {
        let participants: Vec<PlayerId> = serde_json::from_str(participants_json)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(Self {
            session: LockstepSession::new(participants, ticks_per_turn as u64),
        })
    }

    pub fn submit_packet_json(&mut self, packet_json: &str) -> Result<(), JsValue> {
        let pkt: LockstepTurnPacket =
            serde_json::from_str(packet_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.session.submit_packet(pkt);
        Ok(())
    }

    pub fn try_advance_turn(&mut self, game: &mut WasmGame) -> Result<bool, JsValue> {
        self.session
            .try_advance_turn(&mut game.sim)
            .map_err(|e| JsValue::from_str(&e))
    }

    pub fn current_turn(&self) -> u64 {
        self.session.current_turn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_determinism_10000_reference_hash() {
        let h1 = run_determinism_check(0x51ED_1337, 10_000);
        let h2 = run_determinism_check(0x51ED_1337, 10_000);
        assert_eq!(h1, h2);
        println!("NATIVE_HASH_10000={h1}");
    }
}
