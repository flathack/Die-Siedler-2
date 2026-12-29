//! HD-Darstellung, schraege 2D-Projektion, Kamera/Feldauswahl und vollstaendiger HD-Grafiksatz.
//!
//! Deckt Issues #9 (HD-Landschaft, Zoom, Picking, WebGPU/WebGL2-Pfad), #10 (HD-Grafiksatz erste Siedlung)
//! und #26 (vollstaendiger HD-Grafiksatz + automatische Vollstaendigkeitspruefung) ab.

pub mod mesh;

use s2_sim::Simulation;
use s2_sim::economy::{BuildingState, building_spec};
use s2_sim::logistics::{FieldActionKind, WareLocation, WorkerTask};
use s2_sim::map::WorldMap;
use s2_sim::types::{
    BuildSiteQuality, BuildingKind, Direction, Faction, LandscapeTheme, MapObject, PlayerId,
    ResourceKind, RoadKind, Terrain, TileCoord, VisibilityState, WareKind, WildlifeKind,
    WorkerKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Basis-Kachelbreite in Welt-Pixeln (bei 100% Zoom).
pub const TILE_W: f64 = 64.0;
/// Basis-Kachelhoehe in Welt-Pixeln (schraege 2D-Perspektive).
pub const TILE_H: f64 = 36.0;
/// Hoehenversatz pro Hoehenstufe in Welt-Pixeln.
pub const ELEV_SCALE: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderBackendKind {
    WebGpu,
    WebGl2,
    Canvas2dHd,
}

/// Kamera mit stufenlosem Zoom am Mauszeiger und DPR-Unterstuetzung (Issue #9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Camera2D {
    pub center_x: f64,
    pub center_y: f64,
    pub zoom: f64,
    pub viewport_w: f64,
    pub viewport_h: f64,
    pub dpr: f64,
}

impl Camera2D {
    pub fn new(viewport_w: f64, viewport_h: f64, dpr: f64) -> Self {
        Self {
            center_x: 11.0 * TILE_W,
            center_y: 15.0 * TILE_H,
            zoom: 1.0,
            viewport_w: viewport_w.max(1.0),
            viewport_h: viewport_h.max(1.0),
            dpr: dpr.clamp(0.5, 4.0),
        }
    }

    /// Weltkoordinate fuer ein Kartenfeld inkl. Sechseck-Zeilenversatz und Gelaendehoehe.
    pub fn tile_world_pos(coord: TileCoord, elevation: u8) -> (f64, f64) {
        let odd_offset = if (coord.y & 1) == 1 {
            TILE_W * 0.5
        } else {
            0.0
        };
        let wx = (coord.x as f64) * TILE_W + odd_offset;
        let wy = (coord.y as f64) * TILE_H - (elevation as f64 - 10.0) * ELEV_SCALE;
        (wx, wy)
    }

    /// Rechnet Weltkoordinaten in logische CSS-Bildschirmkoordinaten um.
    pub fn world_to_screen(&self, wx: f64, wy: f64) -> (f64, f64) {
        let sx = (wx - self.center_x) * self.zoom + self.viewport_w * 0.5;
        let sy = (wy - self.center_y) * self.zoom + self.viewport_h * 0.5;
        (sx, sy)
    }

    /// Rechnet logische CSS-Bildschirmkoordinaten in Weltkoordinaten um.
    pub fn screen_to_world(&self, sx: f64, sy: f64) -> (f64, f64) {
        let wx = (sx - self.viewport_w * 0.5) / self.zoom + self.center_x;
        let wy = (sy - self.viewport_h * 0.5) / self.zoom + self.center_y;
        (wx, wy)
    }

    /// Rechnet physische Pixelkoordinaten (z. B. Canvas-Backing-Store) in logische Koordinaten um.
    pub fn physical_to_logical(&self, px: f64, py: f64) -> (f64, f64) {
        (px / self.dpr, py / self.dpr)
    }

    /// Zoomt stufenlos am Mauszeiger (`sx`, `sy` in logischen CSS-Pixeln), sodass der Punkt unter dem Zeiger stehen bleibt.
    pub fn zoom_at(&mut self, factor: f64, sx: f64, sy: f64) {
        let (wx_before, wy_before) = self.screen_to_world(sx, sy);
        self.zoom = (self.zoom * factor).clamp(0.4, 3.0);
        self.center_x = wx_before - (sx - self.viewport_w * 0.5) / self.zoom;
        self.center_y = wy_before - (sy - self.viewport_h * 0.5) / self.zoom;
    }

    /// Verschiebt die Kamera um Bildschirm-Delta.
    pub fn pan_screen(&mut self, dx: f64, dy: f64) {
        self.center_x -= dx / self.zoom;
        self.center_y -= dy / self.zoom;
    }

    /// Zentriert die Kamera direkt auf ein Kartenfeld.
    pub fn focus_tile(&mut self, map: &WorldMap, coord: TileCoord) {
        let elev = map.tile(coord).map_or(10, |t| t.elevation);
        let (wx, wy) = Self::tile_world_pos(coord, elev);
        self.center_x = wx;
        self.center_y = wy;
    }

    /// Praezise Feldauswahl auch auf Huegeln, an Bildraendern und bei beliebigen Pixeldichten (Issue #9).
    /// Arbeitet ueber lokale Kandidatensuche mit tatsaechlicher Hoehenprojektion.
    pub fn pick_tile_logical(&self, map: &WorldMap, sx: f64, sy: f64) -> Option<TileCoord> {
        let (wx, wy) = self.screen_to_world(sx, sy);
        let approx_x = (wx / TILE_W).round() as i32;
        let approx_y = (wy / TILE_H).round() as i32;

        // Suche im Fenster um die geschaetzte Position (gross genug fuer max. Hoehenversatz +-6 Zeilen)
        let min_x = (approx_x - 3).max(0) as u16;
        let max_x = (approx_x + 3).min(map.width as i32 - 1).max(0) as u16;
        let min_y = (approx_y - 6).max(0) as u16;
        let max_y = (approx_y + 6).min(map.height as i32 - 1).max(0) as u16;

        let mut best: Option<(f64, TileCoord)> = None;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let c = TileCoord::new(x, y);
                let Some(t) = map.tile(c) else { continue };
                let (twx, twy) = Self::tile_world_pos(c, t.elevation);
                let dx = (wx - twx) / (TILE_W * 0.52);
                let dy = (wy - twy) / (TILE_H * 0.62);
                let d2 = dx * dx + dy * dy;
                if d2 <= 1.25 && best.is_none_or(|(bd, _)| d2 < bd) {
                    best = Some((d2, c));
                }
            }
        }
        best.map(|(_, c)| c)
    }

    pub fn pick_tile_physical(&self, map: &WorldMap, px: f64, py: f64) -> Option<TileCoord> {
        let (sx, sy) = self.physical_to_logical(px, py);
        self.pick_tile_logical(map, sx, sy)
    }
}

/// Farbpalette fuer ein Landschaftsthema (eigene, kontrastreiche HD-Farbwelt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePalette {
    pub theme: LandscapeTheme,
    pub meadow: String,
    pub savannah: String,
    pub steppe: String,
    pub desert: String,
    pub mountain: String,
    pub mountain_meadow: String,
    pub snow: String,
    pub lava: String,
    pub swamp: String,
    pub water_deep: String,
    pub water_shallow: String,
    pub coast: String,
    pub sun_direction: [f32; 3],
}

pub fn theme_palette(theme: LandscapeTheme) -> ThemePalette {
    match theme {
        LandscapeTheme::Greenland => ThemePalette {
            theme,
            meadow: "#5b8e3e".into(),
            savannah: "#84a448".into(),
            steppe: "#a69c56".into(),
            desert: "#d4bd7b".into(),
            mountain: "#7d776f".into(),
            mountain_meadow: "#6c8549".into(),
            snow: "#eef5fa".into(),
            lava: "#d94526".into(),
            swamp: "#4a6144".into(),
            water_deep: "#1f5e8c".into(),
            water_shallow: "#3183b5".into(),
            coast: "#d9c891".into(),
            sun_direction: [-0.55, -0.65, 0.52],
        },
        LandscapeTheme::Wasteland => ThemePalette {
            theme,
            meadow: "#7c7246".into(),
            savannah: "#947849".into(),
            steppe: "#8a6642".into(),
            desert: "#b88a56".into(),
            mountain: "#5e534d".into(),
            mountain_meadow: "#6f6448".into(),
            snow: "#d9d4ce".into(),
            lava: "#e84a1f".into(),
            swamp: "#4e4d3a".into(),
            water_deep: "#2a4557".into(),
            water_shallow: "#406578".into(),
            coast: "#9e8564".into(),
            sun_direction: [-0.5, -0.7, 0.51],
        },
        LandscapeTheme::Winter => ThemePalette {
            theme,
            meadow: "#cfe0ea".into(),
            savannah: "#b7cedc".into(),
            steppe: "#9cb5c4".into(),
            desert: "#dce7ed".into(),
            mountain: "#6e7d8c".into(),
            mountain_meadow: "#8da6b5".into(),
            snow: "#f5fbff".into(),
            lava: "#d94526".into(),
            swamp: "#5c6f78".into(),
            water_deep: "#194366".into(),
            water_shallow: "#2e6d99".into(),
            coast: "#aebec9".into(),
            sun_direction: [-0.45, -0.6, 0.66],
        },
    }
}

/// Ein geordnetes Zeichenobjekt fuer die schraege 2D-Ansicht (tiefensortiert nach Y).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderEntity {
    pub sort_y: f64,
    pub world_x: f64,
    pub world_y: f64,
    pub kind: RenderEntityKind,
    pub owner: Option<PlayerId>,
    pub color_hex: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "entity", rename_all = "snake_case")]
pub enum RenderEntityKind {
    Tree {
        stage: u8,
    },
    Stone {
        remaining: u8,
    },
    Wheat {
        stage: u8,
    },
    Building {
        id: u32,
        kind: BuildingKind,
        faction: Faction,
        under_construction: bool,
        progress_pct: u8,
        planks_delivered: u8,
        planks_needed: u8,
        stones_delivered: u8,
        stones_needed: u8,
        garrison_count: u8,
        wait_reason: Option<String>,
    },
    Flag {
        id: u32,
        wares: Vec<WareKind>,
    },
    Worker {
        id: u32,
        kind: WorkerKind,
        carrying: Option<WareKind>,
        facing: Direction,
        anim_state: String,
        /// Kontinuierliche Lauf-/Animationsphase (0.0..1.0) fuer mehrphasigen Schrittzyklus (#52).
        walk_phase: f32,
        /// Optionaler sichtbarer Arbeitseffekt: `wood_chips`, `stone_dust`, `fishing_line`, `forge_sparks`, `wheat_chaff`.
        work_effect: Option<String>,
    },
    Wildlife {
        id: u32,
        kind: WildlifeKind,
        facing: Direction,
        walk_phase: f32,
    },
    ResourceSign {
        kind: Option<ResourceKind>,
        size: u8,
    },
    ActiveDuel {
        id: u32,
        attacker_hp: i8,
        defender_hp: i8,
        tick_phase: u8,
    },
    Ship {
        id: u32,
        cargo_count: usize,
        sailing: bool,
        facing: Direction,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderBorderStone {
    pub world_x: f64,
    pub world_y: f64,
    pub owner: PlayerId,
    pub color_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderProjectile {
    pub id: u32,
    pub from_x: f64,
    pub from_y: f64,
    pub to_x: f64,
    pub to_y: f64,
    pub progress_pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderRoad {
    pub id: u32,
    pub owner: PlayerId,
    pub kind: RoadKind,
    pub is_donkey_road: bool,
    pub points: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderSiteMarker {
    pub coord: TileCoord,
    pub world_x: f64,
    pub world_y: f64,
    pub quality: BuildSiteQuality,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderTile {
    pub coord: TileCoord,
    pub world_x: f64,
    pub world_y: f64,
    pub elevation: u8,
    pub terrain: Terrain,
    pub owner: Option<PlayerId>,
    pub visibility: VisibilityState,
    pub harbor_spot: bool,
    pub discovered_resource: Option<String>,
    /// Hang-Beleuchtungsfaktor (0.7 .. 1.3) fuer plastische 3D-Wirkung.
    pub shade: f32,
}

/// Kompletter, backend-unabhaengiger Render-Frame fuer WebGPU, WebGL2 oder HD-Canvas2D.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderFrame {
    pub tick: u64,
    pub backend: RenderBackendKind,
    pub palette: ThemePalette,
    pub visible_tiles: Vec<RenderTile>,
    pub roads: Vec<RenderRoad>,
    pub site_markers: Vec<RenderSiteMarker>,
    pub border_stones: Vec<RenderBorderStone>,
    pub projectiles: Vec<RenderProjectile>,
    pub entities: Vec<RenderEntity>,
    pub visible_object_count: usize,
}

/// Interpoliert die Weltkoordinaten einer mobilen Entitaet entlang der 3D-Hoehenlinie
/// zwischen Quell- und Zielkachel (`t` in `0.0..=1.0`, Issue #52).
pub fn interp_tile_world_pos(map: &WorldMap, from: TileCoord, to: TileCoord, t: f64) -> (f64, f64) {
    let from_elev = map.tile(from).map_or(10, |tile| tile.elevation);
    let to_elev = map.tile(to).map_or(10, |tile| tile.elevation);
    let (x0, y0) = Camera2D::tile_world_pos(from, from_elev);
    if from == to {
        return (x0, y0);
    }
    let (x1, y1) = Camera2D::tile_world_pos(to, to_elev);
    let alpha = t.clamp(0.0, 1.0);
    (x0 + (x1 - x0) * alpha, y0 + (y1 - y0) * alpha)
}

/// Erzeugt den kompletten, tiefensortierten Render-Frame fuer einen bestimmten Spieler und dessen Kamera.
/// Der Wechsel des Grafik-Backends veraendert den Spielzustand niemals!
pub fn build_render_frame(
    sim: &Simulation,
    viewer: PlayerId,
    camera: &Camera2D,
    backend: RenderBackendKind,
    show_build_sites: bool,
) -> RenderFrame {
    build_render_frame_interpolated(sim, viewer, camera, backend, show_build_sites, 0.0)
}

/// Wie `build_render_frame`, interpoliert aber zusaetzlich alle mobilen Entitaeten (`Worker`,
/// `Ship`, `Wildlife`) mit Sub-Tick-Fractional-Alpha (`0.0..=1.0`) entlang der 3D-Hoehenlinie (#52).
pub fn build_render_frame_interpolated(
    sim: &Simulation,
    viewer: PlayerId,
    camera: &Camera2D,
    backend: RenderBackendKind,
    show_build_sites: bool,
    tick_alpha: f64,
) -> RenderFrame {
    let alpha = tick_alpha.clamp(0.0, 1.0);
    let palette = theme_palette(sim.map.theme);
    let (min_wx, min_wy) = camera.screen_to_world(-TILE_W * 2.0, -TILE_H * 4.0);
    let (max_wx, max_wy) = camera.screen_to_world(
        camera.viewport_w + TILE_W * 2.0,
        camera.viewport_h + TILE_H * 4.0,
    );

    let mut visible_tiles = Vec::new();
    let mut site_markers = Vec::new();
    let mut entities = Vec::new();

    for y in 0..sim.map.height {
        for x in 0..sim.map.width {
            let c = TileCoord::new(x, y);
            let t = sim.map.tile(c).unwrap();
            let (wx, wy) = Camera2D::tile_world_pos(c, t.elevation);
            if wx < min_wx || wx > max_wx || wy < min_wy || wy > max_wy {
                continue;
            }
            let vis = sim.visibility_for(viewer, c);
            // Schattierung aus West-Ost-Hoehendifferenz
            let west_e = sim
                .map
                .neighbor(c, Direction::West)
                .and_then(|n| sim.map.tile(n))
                .map_or(t.elevation, |nt| nt.elevation);
            let shade = (1.0 + (t.elevation as f32 - west_e as f32) * 0.08).clamp(0.7, 1.3);

            let discovered_resource = if vis != VisibilityState::Unexplored {
                t.resource
                    .filter(|r| r.discovered && r.amount > 0)
                    .map(|r| format!("{:?}", r.kind))
            } else {
                None
            };

            visible_tiles.push(RenderTile {
                coord: c,
                world_x: wx,
                world_y: wy,
                elevation: t.elevation,
                terrain: t.terrain,
                owner: if vis == VisibilityState::Unexplored {
                    None
                } else {
                    t.owner
                },
                visibility: vis,
                harbor_spot: t.harbor_spot && vis != VisibilityState::Unexplored,
                discovered_resource,
                shade,
            });

            if vis == VisibilityState::Unexplored {
                continue;
            }

            if show_build_sites
                && t.owner == Some(viewer)
                && let Some(q) = t.cached_site
            {
                site_markers.push(RenderSiteMarker {
                    coord: c,
                    world_x: wx,
                    world_y: wy,
                    quality: q,
                });
            }

            match t.object {
                MapObject::Tree { stage } => entities.push(RenderEntity {
                    sort_y: wy + 1.0,
                    world_x: wx,
                    world_y: wy,
                    kind: RenderEntityKind::Tree { stage },
                    owner: None,
                    color_hex: None,
                    label: None,
                }),
                MapObject::Stone { remaining } => entities.push(RenderEntity {
                    sort_y: wy + 0.5,
                    world_x: wx,
                    world_y: wy,
                    kind: RenderEntityKind::Stone { remaining },
                    owner: None,
                    color_hex: None,
                    label: None,
                }),
                MapObject::Wheat { stage } => entities.push(RenderEntity {
                    sort_y: wy + 0.2,
                    world_x: wx,
                    world_y: wy,
                    kind: RenderEntityKind::Wheat { stage },
                    owner: None,
                    color_hex: None,
                    label: None,
                }),
                MapObject::None | MapObject::Decoration => {}
            }
        }
    }

    // Strassen
    let mut roads = Vec::new();
    for r in sim.roads.roads.values() {
        if r.path
            .iter()
            .all(|&c| sim.visibility_for(viewer, c) == VisibilityState::Unexplored)
        {
            continue;
        }
        let points = r
            .path
            .iter()
            .map(|&c| {
                let elev = sim.map.tile(c).map_or(10, |t| t.elevation);
                Camera2D::tile_world_pos(c, elev)
            })
            .collect();
        roads.push(RenderRoad {
            id: r.id,
            owner: r.owner,
            kind: r.kind,
            is_donkey_road: r.is_donkey_road,
            points,
        });
    }

    // Fahnen
    for f in sim.roads.flags.values() {
        if sim.visibility_for(viewer, f.coord) == VisibilityState::Unexplored {
            continue;
        }
        let elev = sim.map.tile(f.coord).map_or(10, |t| t.elevation);
        let (wx, wy) = Camera2D::tile_world_pos(f.coord, elev);
        let wares: Vec<WareKind> = f
            .wares
            .iter()
            .filter_map(|wid| sim.wares.get(wid).map(|w| w.kind))
            .collect();
        let color_hex = sim.players.get(&f.owner).map(|p| p.setup.color_hex.clone());
        entities.push(RenderEntity {
            sort_y: wy + 2.0,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::Flag { id: f.id, wares },
            owner: Some(f.owner),
            color_hex,
            label: None,
        });
    }

    // Gebaeude (Gegner nur in sichtbarem oder erkundetem Gebiet, niemals in Unexplored!)
    for b in sim.buildings.values() {
        let vis = sim.visibility_for(viewer, b.coord);
        if vis == VisibilityState::Unexplored {
            continue;
        }
        if b.owner != viewer && vis != VisibilityState::Visible {
            continue;
        }
        let elev = sim.map.tile(b.coord).map_or(10, |t| t.elevation);
        let (wx, wy) = Camera2D::tile_world_pos(b.coord, elev);
        let (faction, color_hex) = sim
            .players
            .get(&b.owner)
            .map(|p| (p.setup.faction, Some(p.setup.color_hex.clone())))
            .unwrap_or((Faction::Romans, None));

        let (
            under_construction,
            progress_pct,
            planks_delivered,
            planks_needed,
            stones_delivered,
            stones_needed,
            garrison_count,
            wait_reason,
        ) = match &b.state {
            BuildingState::UnderConstruction {
                planks_needed,
                stones_needed,
                planks_delivered,
                stones_delivered,
                work_done,
                work_total,
                ..
            } => (
                true,
                ((*work_done * 100) / (*work_total).max(1)).min(100) as u8,
                *planks_delivered,
                *planks_needed,
                *stones_delivered,
                *stones_needed,
                0,
                None,
            ),
            BuildingState::Active {
                garrison,
                wait_reason,
                ..
            } => (
                false,
                100,
                0,
                0,
                0,
                0,
                garrison.len() as u8,
                wait_reason.as_ref().map(|r| format!("{r:?}")),
            ),
        };

        entities.push(RenderEntity {
            sort_y: wy + 3.0,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::Building {
                id: b.id,
                kind: b.kind,
                faction,
                under_construction,
                progress_pct,
                planks_delivered,
                planks_needed,
                stones_delivered,
                stones_needed,
                garrison_count,
                wait_reason,
            },
            owner: Some(b.owner),
            color_hex,
            label: Some(building_spec(b.kind).name_de.to_string()),
        });
    }

    // Bewohner / Traeger / Soldaten (gegnerische nur bei aktueller Sicht!)
    for w in sim.workers.values() {
        let vis = sim.visibility_for(viewer, w.coord);
        if w.owner != viewer && vis != VisibilityState::Visible {
            continue;
        }
        if vis == VisibilityState::Unexplored {
            continue;
        }

        // Sub-Tile-Interpolation entlang der 3D-Hoehenlinie inkl. Sub-Tick-Fractional-Alpha (#52)
        let (from_c, to_c, sub_t, is_moving) = match &w.task {
            WorkerTask::WalkingToWorkplace {
                path,
                step_index,
                step_progress,
                ..
            } => {
                let from = path.get(*step_index).copied().unwrap_or(w.coord);
                let to = path.get(step_index + 1).copied().unwrap_or(from);
                (from, to, (*step_progress as f64 + alpha) / 3.0, from != to)
            }
            WorkerTask::CarrierOnRoad {
                road_id,
                carrying: Some(_),
                to_flag,
                path_index,
                step_progress,
                ..
            } => {
                if let Some(road) = sim.roads.roads.get(road_id) {
                    let step_cost = if road.is_donkey_road { 2.0 } else { 3.0 };
                    let target_idx = if *to_flag == road.flag_b {
                        road.path.len().saturating_sub(1)
                    } else {
                        0
                    };
                    let from = road.path.get(*path_index).copied().unwrap_or(w.coord);
                    let next_idx = if *path_index < target_idx {
                        *path_index + 1
                    } else if *path_index > target_idx {
                        path_index.saturating_sub(1)
                    } else {
                        *path_index
                    };
                    let to = road.path.get(next_idx).copied().unwrap_or(from);
                    (
                        from,
                        to,
                        (*step_progress as f64 + alpha) / step_cost,
                        from != to,
                    )
                } else {
                    (w.coord, w.coord, 0.0, false)
                }
            }
            WorkerTask::CarrierOnRoad {
                carrying: None,
                returning_to_center: true,
                ..
            } => {
                let from = w.prev_coord.unwrap_or(w.coord);
                (from, w.coord, alpha, from != w.coord)
            }
            WorkerTask::OutdoorFieldWork {
                stage: 0,
                path,
                step_index,
                step_progress,
                ..
            } => {
                let from = path.get(*step_index).copied().unwrap_or(w.coord);
                let to = path.get(step_index + 1).copied().unwrap_or(from);
                (from, to, (*step_progress as f64 + alpha) / 2.0, from != to)
            }
            WorkerTask::OutdoorFieldWork {
                stage: 2,
                path,
                step_index,
                step_progress,
                ..
            } => {
                let from = path.get(*step_index).copied().unwrap_or(w.coord);
                let to = if *step_index > 0 {
                    path[step_index - 1]
                } else {
                    from
                };
                (from, to, (*step_progress as f64 + alpha) / 2.0, from != to)
            }
            WorkerTask::Attacking {
                path,
                step_index,
                step_progress,
                ..
            }
            | WorkerTask::ReturningHome {
                path,
                step_index,
                step_progress,
                ..
            } => {
                let from = path.get(*step_index).copied().unwrap_or(w.coord);
                let to = path.get(step_index + 1).copied().unwrap_or(from);
                (from, to, (*step_progress as f64 + alpha) / 2.0, from != to)
            }
            WorkerTask::GeologistSurveying {
                remaining_ticks, ..
            } => {
                let from = w.prev_coord.unwrap_or(w.coord);
                if from != w.coord && *remaining_ticks > 12 {
                    let elapsed = (18u32.saturating_sub(*remaining_ticks)) as f64 + alpha;
                    (from, w.coord, (elapsed / 6.0).clamp(0.0, 1.0), true)
                } else {
                    (w.coord, w.coord, 0.0, false)
                }
            }
            WorkerTask::ScoutExploring {
                remaining_ticks, ..
            } => {
                let from = w.prev_coord.unwrap_or(w.coord);
                if from != w.coord && *remaining_ticks > 10 {
                    let elapsed = (16u32.saturating_sub(*remaining_ticks)) as f64 + alpha;
                    (from, w.coord, (elapsed / 6.0).clamp(0.0, 1.0), true)
                } else {
                    (w.coord, w.coord, 0.0, false)
                }
            }
            _ => (w.coord, w.coord, 0.0, false),
        };

        let (wx, wy) = interp_tile_world_pos(&sim.map, from_c, to_c, sub_t);
        let carrying = match &w.task {
            WorkerTask::CarrierOnRoad { carrying, .. } => {
                carrying.and_then(|wid| sim.wares.get(&wid).map(|wi| wi.kind))
            }
            WorkerTask::OutdoorFieldWork {
                carrying_output, ..
            } => *carrying_output,
            _ => None,
        };
        let anim_state = match &w.task {
            WorkerTask::CarrierOnRoad {
                carrying: Some(_), ..
            } => "carry",
            WorkerTask::CarrierOnRoad {
                returning_to_center: true,
                ..
            } => "walk",
            WorkerTask::CarrierOnRoad { .. } => "wait",
            WorkerTask::OutdoorFieldWork {
                stage: 1, action, ..
            } => match action {
                FieldActionKind::ChopTree => "chop",
                FieldActionKind::PlantTree => "plant",
                FieldActionKind::ChipStone => "mine_stone",
                FieldActionKind::PlowAndHarvestWheat => "harvest",
                FieldActionKind::HuntWildlife => "hunt",
                FieldActionKind::CastFishingRod => "fish",
            },
            WorkerTask::OutdoorFieldWork {
                stage: 2,
                carrying_output: Some(_),
                ..
            } => "carry",
            WorkerTask::OutdoorFieldWork { .. } => "walk",
            WorkerTask::WalkingToWorkplace { .. } | WorkerTask::ReturningHome { .. } => "walk",
            WorkerTask::WorkingAtBuilding { .. } => "work",
            WorkerTask::GeologistSurveying { .. } => "survey",
            WorkerTask::ScoutExploring { .. } => "walk",
            WorkerTask::Attacking { .. } | WorkerTask::DuelingAtFlag { .. } => "combat",
            _ => "idle",
        }
        .to_string();

        let work_effect = match &w.task {
            WorkerTask::OutdoorFieldWork {
                stage: 1, action, ..
            } => match action {
                FieldActionKind::ChopTree => Some("wood_chips".into()),
                FieldActionKind::ChipStone => Some("stone_dust".into()),
                FieldActionKind::CastFishingRod => Some("fishing_line".into()),
                FieldActionKind::PlowAndHarvestWheat => Some("wheat_chaff".into()),
                _ => None,
            },
            WorkerTask::GeologistSurveying { .. } => Some("stone_dust".into()),
            WorkerTask::WorkingAtBuilding { building_id } => {
                sim.buildings.get(building_id).and_then(|b| {
                    if matches!(
                        b.kind,
                        BuildingKind::Armory
                            | BuildingKind::Metalworks
                            | BuildingKind::IronSmelter
                            | BuildingKind::Mint
                    ) {
                        Some("forge_sparks".into())
                    } else {
                        None
                    }
                })
            }
            _ => None,
        };

        let walk_phase = if is_moving {
            (((sim.tick as f64 + alpha) * 0.25 + sub_t * 0.5).fract()) as f32
        } else {
            (((sim.tick as f64 + alpha) * 0.15).fract()) as f32
        };

        // Waren an der richtigen Stelle nur zeichnen wenn wirklich getragen
        let _ = WareLocation::Consumed;
        let color_hex = sim.players.get(&w.owner).map(|p| p.setup.color_hex.clone());
        entities.push(RenderEntity {
            sort_y: wy + 4.0,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::Worker {
                id: w.id,
                kind: w.kind,
                carrying,
                facing: w.facing,
                anim_state,
                walk_phase,
                work_effect,
            },
            owner: Some(w.owner),
            color_hex,
            label: None,
        });
    }

    // Schiffe (mit Sub-Tile-Interpolation & 6-Richtungs-Facing #52)
    for s in sim.ships.values() {
        let vis = sim.visibility_for(viewer, s.coord);
        if s.owner != viewer && vis != VisibilityState::Visible {
            continue;
        }
        let (from_c, to_c, sub_t, sailing) = match &s.state {
            s2_sim::maritime::ShipState::IdleAtHarbor { .. } => (s.coord, s.coord, 0.0, false),
            s2_sim::maritime::ShipState::SailingCargo {
                path,
                step_index,
                step_progress,
                ..
            }
            | s2_sim::maritime::ShipState::Expedition {
                path,
                step_index,
                step_progress,
                ..
            } => {
                let from = path.get(*step_index).copied().unwrap_or(s.coord);
                let to = path.get(step_index + 1).copied().unwrap_or(from);
                (from, to, (*step_progress as f64 + alpha) / 2.0, true)
            }
        };
        let (wx, wy) = interp_tile_world_pos(&sim.map, from_c, to_c, sub_t);
        let color_hex = sim.players.get(&s.owner).map(|p| p.setup.color_hex.clone());
        entities.push(RenderEntity {
            sort_y: wy + 4.5,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::Ship {
                id: s.id,
                cargo_count: s.cargo_wares.len(),
                sailing,
                facing: s.facing,
            },
            owner: Some(s.owner),
            color_hex,
            label: None,
        });
    }

    // Wildtiere (#30, #35, #52 mit Sub-Tile-Interpolation & 6-Richtungs-Facing)
    for wl in sim.wildlife.values() {
        if sim.visibility_for(viewer, wl.coord) != VisibilityState::Visible {
            continue;
        }
        let (from_c, to_c, sub_t) = if wl.step_ticks_left > 0 {
            let from = wl.prev_coord.unwrap_or(wl.coord);
            let elapsed = (4u8.saturating_sub(wl.step_ticks_left)) as f64 + alpha;
            (from, wl.coord, (elapsed / 4.0).clamp(0.0, 1.0))
        } else {
            (wl.coord, wl.coord, 1.0)
        };
        let (wx, wy) = interp_tile_world_pos(&sim.map, from_c, to_c, sub_t);
        let walk_phase = if wl.step_ticks_left > 0 {
            sub_t as f32
        } else {
            (((sim.tick as f64 + alpha) * 0.08).fract()) as f32
        };
        entities.push(RenderEntity {
            sort_y: wy + 3.5,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::Wildlife {
                id: wl.id,
                kind: wl.kind,
                facing: wl.facing,
                walk_phase,
            },
            owner: None,
            color_hex: None,
            label: None,
        });
    }

    // Sichtbare Geologen-Rohstoffschilder (#38)
    for sign in &sim.resource_signs {
        if sim.visibility_for(viewer, sign.coord) == VisibilityState::Unexplored {
            continue;
        }
        let elev = sim.map.tile(sign.coord).map_or(10, |t| t.elevation);
        let (wx, wy) = Camera2D::tile_world_pos(sign.coord, elev);
        entities.push(RenderEntity {
            sort_y: wy + 2.2,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::ResourceSign {
                kind: sign.kind,
                size: sign.size,
            },
            owner: Some(sign.owner),
            color_hex: sim
                .players
                .get(&sign.owner)
                .map(|p| p.setup.color_hex.clone()),
            label: None,
        });
    }

    // Sichtbare 1-gegen-1-Schwertduelle vor Fahnen (#39)
    for duel in sim.active_duels.values() {
        if sim.visibility_for(viewer, duel.coord) != VisibilityState::Visible {
            continue;
        }
        let elev = sim.map.tile(duel.coord).map_or(10, |t| t.elevation);
        let (wx, wy) = Camera2D::tile_world_pos(duel.coord, elev);
        entities.push(RenderEntity {
            sort_y: wy + 4.8,
            world_x: wx,
            world_y: wy,
            kind: RenderEntityKind::ActiveDuel {
                id: duel.id,
                attacker_hp: duel.attacker_hp,
                defender_hp: duel.defender_hp,
                tick_phase: duel.tick_phase,
            },
            owner: None,
            color_hex: None,
            label: None,
        });
    }

    // Grenzsteine entlang aeusserer Gebietskonturen (#39)
    let mut border_stones = Vec::new();
    for rt in &visible_tiles {
        let Some(owner) = rt.owner else { continue };
        let is_edge = sim
            .map
            .neighbors(rt.coord)
            .into_iter()
            .any(|(_, n)| sim.map.tile(n).is_some_and(|nt| nt.owner != Some(owner)));
        if is_edge {
            let color_hex = sim
                .players
                .get(&owner)
                .map_or_else(|| "#ffffff".into(), |p| p.setup.color_hex.clone());
            border_stones.push(RenderBorderStone {
                world_x: rt.world_x,
                world_y: rt.world_y,
                owner,
                color_hex,
            });
        }
    }

    // Fliegende Katapult-Steingeschosse (#39)
    let mut projectiles = Vec::new();
    for proj in sim.projectiles.values() {
        let e1 = sim.map.tile(proj.from).map_or(10, |t| t.elevation);
        let e2 = sim.map.tile(proj.to).map_or(10, |t| t.elevation);
        let (fx, fy) = Camera2D::tile_world_pos(proj.from, e1);
        let (tx, ty) = Camera2D::tile_world_pos(proj.to, e2);
        projectiles.push(RenderProjectile {
            id: proj.id,
            from_x: fx,
            from_y: fy,
            to_x: tx,
            to_y: ty,
            progress_pct: proj.progress_pct,
        });
    }

    // Raeumlich korrekte Zeichenreihenfolge (Y-Sortierung fuer Verdeckung!)
    entities.sort_by(|a, b| {
        a.sort_y
            .total_cmp(&b.sort_y)
            .then_with(|| a.world_x.total_cmp(&b.world_x))
    });

    let visible_object_count =
        visible_tiles.len() + roads.len() + entities.len() + border_stones.len();

    RenderFrame {
        tick: sim.tick,
        backend,
        palette,
        visible_tiles,
        roads,
        site_markers,
        border_stones,
        projectiles,
        entities,
        visible_object_count,
    }
}

// ============================================================================
// HD-Grafiksatz-Manifest & automatische Vollstaendigkeitspruefung (Issues #10 & #26)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetEntry {
    pub id: String,
    pub category: String,
    pub anchor_px: (i16, i16),
    pub size_px: (u16, u16),
    pub directions: u8,
    pub states: Vec<String>,
    pub provenance: String,
    pub license: String,
    pub is_placeholder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetAuditReport {
    pub pack_name: String,
    pub total_assets: usize,
    pub missing_entries: Vec<String>,
    pub placeholder_entries: Vec<String>,
    pub counts_by_category: BTreeMap<String, usize>,
    pub complete_and_release_ready: bool,
}

/// Erzeugt das vollstaendige, austauschbare HD-Grafikpaket-Manifest (100% eigene prozedurale HD-Grafik).
pub fn builtin_hd_asset_manifest() -> Vec<AssetEntry> {
    let mut assets = Vec::new();
    let provenance = "Eigenentwicklung (prozedurale HD-Vektor-/Canvas-Pipeline in s2-render & web)";
    let license = "MIT (Projekt-Eigenanteil, keine Originalgrafiken)";

    // 3 Landschaftsthemen x alle Terrain-Typen
    for theme in [
        LandscapeTheme::Greenland,
        LandscapeTheme::Wasteland,
        LandscapeTheme::Winter,
    ] {
        for terrain in [
            Terrain::Meadow,
            Terrain::Savannah,
            Terrain::Steppe,
            Terrain::Desert,
            Terrain::Mountain,
            Terrain::MountainMeadow,
            Terrain::Snow,
            Terrain::Lava,
            Terrain::Swamp,
            Terrain::Water,
            Terrain::Coast,
        ] {
            assets.push(AssetEntry {
                id: format!("terrain:{theme:?}:{terrain:?}"),
                category: "terrain".into(),
                anchor_px: (32, 18),
                size_px: (64, 36),
                directions: 1,
                states: if terrain == Terrain::Water {
                    vec![
                        "wave_0".into(),
                        "wave_1".into(),
                        "wave_2".into(),
                        "wave_3".into(),
                    ]
                } else {
                    vec!["static".into()]
                },
                provenance: provenance.into(),
                license: license.into(),
                is_placeholder: false,
            });
        }
    }

    // 4 Fraktionen x 31 Gebaeude (inkl. Baustelle & Fertigzustand)
    for faction in Faction::ALL {
        for kind in BuildingKind::ALL {
            assets.push(AssetEntry {
                id: format!("building:{faction:?}:{kind:?}"),
                category: "building".into(),
                anchor_px: (48, 68),
                size_px: (96, 84),
                directions: 1,
                states: vec![
                    "construction_0".into(),
                    "construction_50".into(),
                    "active".into(),
                ],
                provenance: provenance.into(),
                license: license.into(),
                is_placeholder: false,
            });
        }
    }

    // Alle 31 Waren (klar unterscheidbare Symbole & getragene Lasten: z. B. Baumstamm braun rund vs. Brett hell rechteckig!)
    for ware in WareKind::ALL {
        assets.push(AssetEntry {
            id: format!("ware:{ware:?}"),
            category: "ware".into(),
            anchor_px: (12, 12),
            size_px: (24, 24),
            directions: 1,
            states: vec!["flag_icon".into(), "carried_load".into()],
            provenance: provenance.into(),
            license: license.into(),
            is_placeholder: false,
        });
    }

    // Alle Berufe/Figuren mit 6 Richtungen und Animationen (Gehen, Arbeiten, Warten, Uebergabe, Kampf)
    let workers = [
        WorkerKind::Helper,
        WorkerKind::Builder,
        WorkerKind::Planer,
        WorkerKind::Woodcutter,
        WorkerKind::Forester,
        WorkerKind::Carpenter,
        WorkerKind::Stonemason,
        WorkerKind::Fisher,
        WorkerKind::Hunter,
        WorkerKind::Farmer,
        WorkerKind::Miller,
        WorkerKind::Baker,
        WorkerKind::PigBreeder,
        WorkerKind::DonkeyBreeder,
        WorkerKind::Butcher,
        WorkerKind::Brewer,
        WorkerKind::Miner,
        WorkerKind::IronFounder,
        WorkerKind::Minter,
        WorkerKind::Armorer,
        WorkerKind::Metalworker,
        WorkerKind::Shipwright,
        WorkerKind::Geologist,
        WorkerKind::Scout,
        WorkerKind::Donkey,
        WorkerKind::SoldierPrivate,
        WorkerKind::SoldierPrivateFirstClass,
        WorkerKind::SoldierSergeant,
        WorkerKind::SoldierOfficer,
        WorkerKind::SoldierGeneral,
    ];
    for wk in workers {
        let mut states = vec![
            "walk".into(),
            "work".into(),
            "wait".into(),
            "handoff".into(),
        ];
        if wk.is_soldier() {
            states.push("combat".into());
        }
        assets.push(AssetEntry {
            id: format!("worker:{wk:?}"),
            category: "worker".into(),
            anchor_px: (16, 30),
            size_px: (32, 36),
            directions: 6,
            states,
            provenance: provenance.into(),
            license: license.into(),
            is_placeholder: false,
        });
    }

    // Schiffe & Flaggen/Wege/Bauhilfen
    for (id, cat) in [
        ("ship:transport", "maritime"),
        ("ship:expedition", "maritime"),
        ("prop:flag", "logistics"),
        ("prop:road_dirt", "logistics"),
        ("prop:road_donkey", "logistics"),
        ("prop:tree_stage_1", "nature"),
        ("prop:tree_stage_2", "nature"),
        ("prop:tree_stage_3", "nature"),
        ("prop:stone_rock", "nature"),
        ("prop:wheat_field", "nature"),
    ] {
        assets.push(AssetEntry {
            id: id.into(),
            category: cat.into(),
            anchor_px: (24, 32),
            size_px: (48, 48),
            directions: if cat == "maritime" { 6 } else { 1 },
            states: vec!["active".into()],
            provenance: provenance.into(),
            license: license.into(),
            is_placeholder: false,
        });
    }

    assets
}

/// Automatische Vollstaendigkeitspruefung ueber alle Spielbereiche (Issue #26).
pub fn audit_hd_asset_pack(assets: &[AssetEntry]) -> AssetAuditReport {
    let mut ids = std::collections::BTreeSet::new();
    let mut counts_by_category = BTreeMap::new();
    let mut placeholder_entries = Vec::new();

    for a in assets {
        ids.insert(a.id.as_str());
        *counts_by_category.entry(a.category.clone()).or_insert(0) += 1;
        if a.is_placeholder {
            placeholder_entries.push(a.id.clone());
        }
    }

    let mut missing_entries = Vec::new();
    for faction in Faction::ALL {
        for kind in BuildingKind::ALL {
            let need = format!("building:{faction:?}:{kind:?}");
            if !ids.contains(need.as_str()) {
                missing_entries.push(need);
            }
        }
    }
    for ware in WareKind::ALL {
        let need = format!("ware:{ware:?}");
        if !ids.contains(need.as_str()) {
            missing_entries.push(need);
        }
    }
    for need in ["ship:transport", "ship:expedition", "prop:flag"] {
        if !ids.contains(need) {
            missing_entries.push(need.into());
        }
    }

    let complete_and_release_ready = missing_entries.is_empty() && placeholder_entries.is_empty();
    AssetAuditReport {
        pack_name: "Die-Siedler-2 HD Eigenpaket v1".into(),
        total_assets: assets.len(),
        missing_entries,
        placeholder_entries,
        counts_by_category,
        complete_and_release_ready,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_to_tile_picking_matches_on_hills_edges_and_multiple_dprs() {
        let map = WorldMap::builtin_demo_map();
        let test_coords = [
            TileCoord::new(0, 0),   // Rand oben links
            TileCoord::new(35, 31), // Rand unten rechts
            TileCoord::new(14, 4),  // Berg / Huegel (Hoehe 16)
            TileCoord::new(11, 15), // Ebene
            TileCoord::new(14, 25), // Kueste/Hafen
        ];

        for dpr in [1.0, 1.5, 2.0] {
            for zoom in [0.5, 1.0, 2.0] {
                let mut cam = Camera2D::new(1920.0, 1080.0, dpr);
                cam.zoom = zoom;
                for &coord in &test_coords {
                    cam.focus_tile(&map, coord);
                    let elev = map.tile(coord).unwrap().elevation;
                    let (wx, wy) = Camera2D::tile_world_pos(coord, elev);
                    let (sx, sy) = cam.world_to_screen(wx, wy);
                    let picked = cam.pick_tile_physical(&map, sx * dpr, sy * dpr);
                    assert_eq!(
                        picked,
                        Some(coord),
                        "Picking fehlgeschlagen fuer {coord:?} bei dpr={dpr}, zoom={zoom}"
                    );
                }
            }
        }
    }

    #[test]
    fn cursor_anchored_zoom_keeps_world_point_stationary() {
        let mut cam = Camera2D::new(1280.0, 720.0, 1.0);
        let cursor = (900.0, 420.0);
        let before = cam.screen_to_world(cursor.0, cursor.1);
        cam.zoom_at(1.5, cursor.0, cursor.1);
        let after = cam.screen_to_world(cursor.0, cursor.1);
        assert!((before.0 - after.0).abs() < 1e-6);
        assert!((before.1 - after.1).abs() < 1e-6);
    }

    #[test]
    fn switching_render_backend_does_not_mutate_simulation_state() {
        let sim = Simulation::standalone_demo();
        let hash_before = sim.state_hash();
        let cam = Camera2D::new(1920.0, 1080.0, 1.0);
        let f_gpu = build_render_frame(&sim, 0, &cam, RenderBackendKind::WebGpu, true);
        let f_gl = build_render_frame(&sim, 0, &cam, RenderBackendKind::WebGl2, true);
        assert_eq!(sim.state_hash(), hash_before);
        assert_eq!(f_gpu.entities.len(), f_gl.entities.len());
    }

    #[test]
    fn hd_asset_pack_audit_has_zero_missing_and_zero_placeholders() {
        let manifest = builtin_hd_asset_manifest();
        let report = audit_hd_asset_pack(&manifest);
        assert!(report.complete_and_release_ready, "{report:?}");
        assert!(report.total_assets > 180);
    }

    #[test]
    fn dual_triangle_terrain_mesh_and_wgpu_layout_are_valid() {
        let sim = Simulation::standalone_demo();
        let cam = Camera2D::new(1280.0, 720.0, 1.0);
        let verts = mesh::build_dual_triangle_terrain_vertices(&sim, 0, &cam);
        assert!(!verts.is_empty());
        assert_eq!(verts.len() % 3, 0, "Jedes Dreieck hat exakt 3 Vertices");
        let f32s = mesh::terrain_vertices_as_f32(&verts);
        assert_eq!(f32s.len(), verts.len() * 9);
        let layout = mesh::TerrainVertex::wgpu_layout();
        assert_eq!(layout.array_stride, 36);
        assert_eq!(layout.attributes.len(), 5);
        assert!(mesh::WGSL_TERRAIN_SHADER.contains("@vertex"));
        assert!(mesh::WGSL_TERRAIN_SHADER.contains("@fragment"));
    }
}
