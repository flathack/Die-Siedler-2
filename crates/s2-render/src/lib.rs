//! GPU terrain mesh generator (3D Gouraud-shaded Up/Down triangle grid with elevation
//! drop-shadows, shoreline surf masks, smooth biome transitions, and 3-stage Fog of War),
//! cursor-anchored camera math, exact 3D height barycentric ray-triangle picking,
//! and sub-tick (`alpha`) entity interpolation.

pub mod atlas;

use atlas::{
    ParticleKind, RenderBuildingKind, RenderConstructionStage, RenderCropStage, RenderFlagKind,
    RenderProfession, RenderSignKind, RenderSoldierRank, SpriteQuadSpec, animal_sprite,
    border_stone_sprite, building_animated_overlay, building_site_sprite, building_sprite,
    crop_field_sprite, donkey_sprite, falling_tree_sprite, flag_sprite, geologist_sign_sprite,
    granite_sprite, profession_sprite, rowboat_sprite, soldier_sprite, transport_ship_sprite,
    tree_sprite, ware_sprite,
};
use s2_sim::{
    AgentState, BiomeKind, DepositSize, HexDir, HexNode, Nation, OutdoorRole, RoadAgent,
    RoadAgentKind, RoadAgentTask, RoadKind, SignResource, SimWorld, step_toroidal,
};
use serde::{Deserialize, Serialize};

pub const TILE_WIDTH: f32 = 56.0;
pub const TILE_HEIGHT: f32 = 28.0;
pub const ELEVATION_PX: f32 = 5.5;

/// Number of `f32` attributes per terrain/road vertex:
/// `[x, y, r, g, b, gouraud_shade, drop_shadow, biome_id, water_factor, coast_foam, fog_vis, u, v, bary_id]`
pub const TERRAIN_VERTEX_FLOATS: usize = 14;

/// Number of `f32` attributes per entity sprite instance:
/// `[world_x, world_y, draw_w, draw_h, anchor_y, atlas_layer, uv_x, uv_y, uv_size, owner_player]`
pub const ENTITY_INSTANCE_FLOATS: usize = 10;

/// Number of `f32` attributes per active particle emitter source:
/// `[world_x, world_y, kind_id, intensity]`
pub const PARTICLE_EMITTER_FLOATS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShowcasePropKind {
    Building {
        nation: Nation,
        kind: RenderBuildingKind,
        stage: RenderConstructionStage,
        owner: u8,
    },
    Profession {
        prof: RenderProfession,
        dir: HexDir,
        owner: u8,
    },
    Soldier {
        rank: RenderSoldierRank,
        dir: HexDir,
        owner: u8,
    },
    TransportShip {
        dir: HexDir,
        owner: u8,
    },
    GeologistSign {
        sign: RenderSignKind,
    },
    CropField {
        stage: RenderCropStage,
    },
    FallingTree {
        frame: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseProp {
    pub node: HexNode,
    pub kind: ShowcasePropKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickedTerrainHit {
    pub node: HexNode,
    pub tri_anchor: HexNode,
    pub is_up_triangle: bool,
    pub elevation: u8,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Camera2D {
    pub center_x: f32,
    pub center_y: f32,
    pub zoom: f32,
    pub viewport_w: f32,
    pub viewport_h: f32,
}

impl Camera2D {
    pub fn new(viewport_w: f32, viewport_h: f32) -> Self {
        Self {
            center_x: 1800.0,
            center_y: 900.0,
            zoom: 1.0,
            viewport_w: viewport_w.max(1.0),
            viewport_h: viewport_h.max(1.0),
        }
    }

    /// Cursor-anchored smooth zoom keeping the world point under `(screen_x, screen_y)` fixed.
    pub fn zoom_at_cursor(&mut self, screen_x: f32, screen_y: f32, factor: f32) {
        let before = self.screen_to_world(screen_x, screen_y);
        self.zoom = (self.zoom * factor).clamp(0.30, 4.0);
        let after = self.screen_to_world(screen_x, screen_y);
        self.center_x += before.0 - after.0;
        self.center_y += before.1 - after.1;
    }

    #[inline]
    pub fn screen_to_world(&self, screen_x: f32, screen_y: f32) -> (f32, f32) {
        let wx = self.center_x + (screen_x - self.viewport_w * 0.5) / self.zoom;
        let wy = self.center_y + (screen_y - self.viewport_h * 0.5) / self.zoom;
        (wx, wy)
    }

    #[inline]
    pub fn world_to_screen(&self, world_x: f32, world_y: f32) -> (f32, f32) {
        let sx = (world_x - self.center_x) * self.zoom + self.viewport_w * 0.5;
        let sy = (world_y - self.center_y) * self.zoom + self.viewport_h * 0.5;
        (sx, sy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpatialAudioParams {
    /// Stereo pan in `-1.0` (hard left) .. `+1.0` (hard right).
    pub pan: f32,
    /// Attenuated gain in `0.0` (inaudible) .. `1.0` (close-up center).
    pub gain: f32,
}

impl Camera2D {
    /// Compute camera-position and zoom-dependent spatial stereo pan & distance gain for a world sound source.
    pub fn spatial_audio_for_world_pos(&self, world_x: f32, world_y: f32) -> SpatialAudioParams {
        let (sx, sy) = self.world_to_screen(world_x, world_y);
        let half_w = (self.viewport_w * 0.5).max(1.0);
        let half_h = (self.viewport_h * 0.5).max(1.0);

        let norm_x = (sx - half_w) / half_w;
        let norm_y = (sy - half_h) / half_h;
        let pan = (norm_x * 0.85).clamp(-1.0, 1.0);

        // Radial normalized distance from viewport center (`1.0` = viewport edge, `1.6` = silence cutoff)
        let radial = (norm_x * norm_x + norm_y * norm_y).sqrt();
        if radial >= 1.65 {
            return SpatialAudioParams { pan, gain: 0.0 };
        }
        let dist_atten = (1.0 - (radial / 1.65).powi(2)).clamp(0.0, 1.0);
        // Zoom factor: zoomed-in (`zoom > 1`) hears crisp detail, zoomed-out (`zoom < 1`) softens local foley
        let zoom_scale = self.zoom.sqrt().clamp(0.45, 1.35) / 1.35;
        let gain = (dist_atten * zoom_scale).clamp(0.0, 1.0);

        SpatialAudioParams { pan, gain }
    }
}

/// Compute 2D projected world position of a hex vertex `(x, y)` with its 3D height displacement.
#[inline]
pub fn node_world_pos(x: u16, y: u16, elevation: u8) -> (f32, f32) {
    let row_shift = if (y & 1) != 0 { 0.5 * TILE_WIDTH } else { 0.0 };
    let wx = (x as f32) * TILE_WIDTH + row_shift;
    let wy = (y as f32) * TILE_HEIGHT - (elevation as f32) * ELEVATION_PX;
    (wx, wy)
}

/// Compute authentic Settlers II Gouraud vertex shade (`0.40 .. 1.42`) from 3D height gradients.
#[inline]
pub fn compute_gouraud_shade(world: &SimWorld, node: HexNode) -> f32 {
    let w = world.width;
    let h = world.height;
    let h_c = world.heights[node.index(w)] as f32;
    let h_w = world.heights[step_toroidal(node, HexDir::West, w, h).index(w)] as f32;
    let h_nw = world.heights[step_toroidal(node, HexDir::NorthWest, w, h).index(w)] as f32;
    let h_ne = world.heights[step_toroidal(node, HexDir::NorthEast, w, h).index(w)] as f32;
    let h_e = world.heights[step_toroidal(node, HexDir::East, w, h).index(w)] as f32;
    let h_se = world.heights[step_toroidal(node, HexDir::SouthEast, w, h).index(w)] as f32;
    let h_sw = world.heights[step_toroidal(node, HexDir::SouthWest, w, h).index(w)] as f32;

    // Classic Blue Byte directional sun from South-West / West-North-West
    let dx = (h_w + 0.5 * (h_nw + h_sw)) - (h_e + 0.5 * (h_ne + h_se));
    let dy = (h_nw + h_ne) - (h_sw + h_se);
    let shade = 1.0 + dx * 0.042 + dy * 0.024 + (h_c - 8.0) * 0.004;
    shade.clamp(0.40, 1.42)
}

/// Ray-march toward the West / West-South-West sun vector to cast directional mountain drop-shadows!
#[inline]
pub fn compute_elevation_drop_shadow(world: &SimWorld, node: HexNode) -> f32 {
    let w = world.width;
    let h = world.height;
    let base_h = world.heights[node.index(w)] as f32;
    let mut max_occluder = 0.0f32;

    // Ray 1: Due West sun ray
    let mut cur_w = node;
    for step_i in 1..=5 {
        cur_w = step_toroidal(cur_w, HexDir::West, w, h);
        let occ_h = world.heights[cur_w.index(w)] as f32;
        let excess = occ_h - (base_h + (step_i as f32) * 1.85);
        if excess > max_occluder {
            max_occluder = excess;
        }
    }

    // Ray 2: West-South-West sun ray (soft penumbra)
    let mut cur_sw = node;
    for step_i in 1..=4 {
        let dir = if (step_i & 1) == 1 {
            HexDir::SouthWest
        } else {
            HexDir::West
        };
        cur_sw = step_toroidal(cur_sw, dir, w, h);
        let occ_h = world.heights[cur_sw.index(w)] as f32;
        let excess = (occ_h - (base_h + (step_i as f32) * 2.05)) * 0.75;
        if excess > max_occluder {
            max_occluder = excess;
        }
    }

    (1.0 - max_occluder * 0.065).clamp(0.62, 1.0)
}

/// Returns `1.0` for shoreline vertices touching both land and water (drives animated surf/foam!).
#[inline]
pub fn compute_shoreline_foam_factor(world: &SimWorld, node: HexNode) -> f32 {
    let w = world.width;
    let h = world.height;
    let nw = step_toroidal(node, HexDir::NorthWest, w, h);
    let ne = step_toroidal(node, HexDir::NorthEast, w, h);
    let west = step_toroidal(node, HexDir::West, w, h);

    let tris = [
        world.tri_up[nw.index(w)],
        world.tri_down[nw.index(w)],
        world.tri_up[ne.index(w)],
        world.tri_down[node.index(w)],
        world.tri_up[node.index(w)],
        world.tri_down[west.index(w)],
    ];

    let water_cnt = tris.iter().filter(|b| b.is_water()).count();
    if (1..=5).contains(&water_cnt) {
        1.0
    } else {
        0.0
    }
}

#[inline]
pub fn biome_rgb(biome: BiomeKind) -> (f32, f32, f32) {
    match biome {
        BiomeKind::DeepWater => (0.07, 0.27, 0.54),
        BiomeKind::ShallowWater => (0.14, 0.44, 0.69),
        BiomeKind::SandBeach => (0.83, 0.75, 0.51),
        BiomeKind::Meadow => (0.29, 0.58, 0.21),
        BiomeKind::FlowerMeadow => (0.36, 0.64, 0.24),
        BiomeKind::Steppe => (0.55, 0.59, 0.28),
        BiomeKind::MountainMeadow => (0.45, 0.51, 0.33),
        BiomeKind::MountainRock => (0.51, 0.49, 0.46),
        BiomeKind::SnowPeak => (0.92, 0.95, 0.98),
        BiomeKind::Swamp => (0.23, 0.39, 0.24),
        BiomeKind::Lava => (0.86, 0.25, 0.08),
    }
}

/// Builds the complete 3D Gouraud-shaded Up/Down triangle mesh with smooth vertex biome blending,
/// elevation drop-shadows, and shoreline surf factors for WebGL2/WebGPU rendering.
pub fn build_terrain_mesh(world: &SimWorld) -> Vec<f32> {
    build_terrain_mesh_internal(world, None, 0)
}

/// Builds only the terrain triangles overlapping the given world-space bounds
/// (frustum culling for large 256x256 maps).
pub fn build_terrain_mesh_visible(
    world: &SimWorld,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Vec<f32> {
    build_terrain_mesh_internal(world, Some((min_x, min_y, max_x, max_y)), 0)
}

fn grid_window_for_bounds(
    w: u16,
    h: u16,
    bounds: Option<(f32, f32, f32, f32)>,
) -> (u16, u16, u16, u16) {
    if let Some((min_x, min_y, max_x, max_y)) = bounds {
        let pad = 32.0;
        let x0 = (((min_x - pad) / TILE_WIDTH).floor() as i32 - 1).clamp(0, w as i32 - 1) as u16;
        let x1 = (((max_x + pad) / TILE_WIDTH).ceil() as i32 + 1).clamp(0, w as i32 - 1) as u16;
        let y0 = (((min_y - pad) / TILE_HEIGHT).floor() as i32 - 1).clamp(0, h as i32 - 1) as u16;
        let y1 = (((max_y + pad + 26.0 * ELEVATION_PX) / TILE_HEIGHT).ceil() as i32 + 1)
            .clamp(0, h as i32 - 1) as u16;
        (x0, x1, y0, y1)
    } else {
        (0, w.saturating_sub(1), 0, h.saturating_sub(1))
    }
}

/// Builds the complete 3D Gouraud-shaded Up/Down triangle mesh for `viewer_player` (`0` = Player 1, `1` = Splitscreen Player 2).
pub fn build_terrain_mesh_for_player(world: &SimWorld, viewer_player: u8) -> Vec<f32> {
    build_terrain_mesh_internal(world, None, viewer_player)
}

fn build_terrain_mesh_internal(
    world: &SimWorld,
    bounds: Option<(f32, f32, f32, f32)>,
    viewer_player: u8,
) -> Vec<f32> {
    let w = world.width;
    let h = world.height;
    if w < 2 || h < 2 {
        return Vec::new();
    }

    let (x0, x1, y0, y1) = grid_window_for_bounds(w, h, bounds);
    let vx0 = x0.saturating_sub(1);
    let vx1 = (x1 + 1).min(w - 1);
    let vy0 = y0.saturating_sub(1);
    let vy1 = (y1 + 1).min(h - 1);

    let total = (w as usize) * (h as usize);
    let mut shades = vec![1.0f32; total];
    let mut shadows = vec![1.0f32; total];
    let mut foams = vec![0.0f32; total];
    let mut fogs = vec![1.0f32; total];
    let fog_active = !world.outdoor.explored.is_empty();
    let mil_view = world
        .military
        .views
        .get(viewer_player as usize)
        .filter(|v| v.levels.len() == total);
    let mut avg_colors = vec![(0.3f32, 0.5f32, 0.2f32); total];

    for y in vy0..=vy1 {
        for x in vx0..=vx1 {
            let n = HexNode::new(x, y);
            let idx = n.index(w);
            shades[idx] = compute_gouraud_shade(world, n);
            shadows[idx] = compute_elevation_drop_shadow(world, n);
            foams[idx] = compute_shoreline_foam_factor(world, n);
            fogs[idx] = if let Some(view) = mil_view {
                match view.levels[idx] {
                    2 => 1.0,
                    1 => 0.45,
                    _ => 0.08,
                }
            } else if !fog_active || world.outdoor.is_explored(n) {
                1.0
            } else {
                0.35
            };

            // Average incident triangle biome colors for smooth organic biome transitions across edges!
            let nw = step_toroidal(n, HexDir::NorthWest, w, h);
            let ne = step_toroidal(n, HexDir::NorthEast, w, h);
            let west = step_toroidal(n, HexDir::West, w, h);
            let inc = [
                world.tri_up[nw.index(w)],
                world.tri_down[nw.index(w)],
                world.tri_up[ne.index(w)],
                world.tri_down[idx],
                world.tri_up[idx],
                world.tri_down[west.index(w)],
            ];
            let (mut sr, mut sg, mut sb) = (0.0f32, 0.0f32, 0.0f32);
            for b in inc {
                let (r, g, bl) = biome_rgb(b);
                sr += r;
                sg += g;
                sb += bl;
            }
            avg_colors[idx] = (sr / 6.0, sg / 6.0, sb / 6.0);
        }
    }

    let win_w = (x1.saturating_sub(x0) as usize) + 1;
    let win_h = (y1.saturating_sub(y0) as usize) + 1;
    let mut out = Vec::with_capacity(win_w * win_h * 6 * TERRAIN_VERTEX_FLOATS);

    let y_end = y1.min(h - 2);
    let x_end = x1.min(w - 2);
    for y in y0..=y_end {
        for x in x0..=x_end {
            if x == 0 && (y & 1) == 0 {
                continue;
            }
            let a = HexNode::new(x, y);
            let sw = step_toroidal(a, HexDir::SouthWest, w, h);
            let se = step_toroidal(a, HexDir::SouthEast, w, h);
            let e = step_toroidal(a, HexDir::East, w, h);

            let idx_a = a.index(w);
            let idx_sw = sw.index(w);
            let idx_se = se.index(w);
            let idx_e = e.index(w);

            let pa = node_world_pos(a.x, a.y, world.heights[idx_a]);
            let psw = node_world_pos(sw.x, sw.y, world.heights[idx_sw]);
            let pse = node_world_pos(se.x, se.y, world.heights[idx_se]);
            let pe = node_world_pos(e.x, e.y, world.heights[idx_e]);

            if let Some((min_x, min_y, max_x, max_y)) = bounds {
                let pad = 150.0;
                let min_px = pa.0.min(psw.0).min(pse.0).min(pe.0);
                let max_px = pa.0.max(psw.0).max(pse.0).max(pe.0);
                let min_py = pa.1.min(psw.1).min(pse.1).min(pe.1);
                let max_py = pa.1.max(psw.1).max(pse.1).max(pe.1);
                if max_px < min_x - pad
                    || min_px > max_x + pad
                    || max_py < min_y - pad
                    || min_py > max_y + pad
                {
                    continue;
                }
            }

            // Up-pointing / RSU triangle: (A, SW, SE)
            let b_up = world.tri_up[idx_a];
            let base_up = biome_rgb(b_up);
            let w_up = if b_up.is_water() { 1.0 } else { 0.0 };
            // Blend 68% pure triangle biome + 32% vertex neighborhood for silky transitions without muddying coasts
            let ca_up = blend_rgb(
                base_up,
                avg_colors[idx_a],
                if w_up > 0.5 { 0.12 } else { 0.30 },
            );
            let csw_up = blend_rgb(
                base_up,
                avg_colors[idx_sw],
                if w_up > 0.5 { 0.12 } else { 0.30 },
            );
            let cse_up = blend_rgb(
                base_up,
                avg_colors[idx_se],
                if w_up > 0.5 { 0.12 } else { 0.30 },
            );

            push_vertex(
                &mut out,
                pa,
                ca_up,
                shades[idx_a],
                shadows[idx_a],
                b_up as u8 as f32,
                w_up,
                foams[idx_a],
                fogs[idx_a],
                world_uv(pa),
                0.0,
            );
            push_vertex(
                &mut out,
                psw,
                csw_up,
                shades[idx_sw],
                shadows[idx_sw],
                b_up as u8 as f32,
                w_up,
                foams[idx_sw],
                fogs[idx_sw],
                world_uv(psw),
                1.0,
            );
            push_vertex(
                &mut out,
                pse,
                cse_up,
                shades[idx_se],
                shadows[idx_se],
                b_up as u8 as f32,
                w_up,
                foams[idx_se],
                fogs[idx_se],
                world_uv(pse),
                2.0,
            );

            // Down-pointing / USD triangle: (A, SE, E)
            let b_dn = world.tri_down[idx_a];
            let base_dn = biome_rgb(b_dn);
            let w_dn = if b_dn.is_water() { 1.0 } else { 0.0 };
            let ca_dn = blend_rgb(
                base_dn,
                avg_colors[idx_a],
                if w_dn > 0.5 { 0.12 } else { 0.30 },
            );
            let cse_dn = blend_rgb(
                base_dn,
                avg_colors[idx_se],
                if w_dn > 0.5 { 0.12 } else { 0.30 },
            );
            let ce_dn = blend_rgb(
                base_dn,
                avg_colors[idx_e],
                if w_dn > 0.5 { 0.12 } else { 0.30 },
            );

            push_vertex(
                &mut out,
                pa,
                ca_dn,
                shades[idx_a],
                shadows[idx_a],
                b_dn as u8 as f32,
                w_dn,
                foams[idx_a],
                fogs[idx_a],
                world_uv(pa),
                0.0,
            );
            push_vertex(
                &mut out,
                pse,
                cse_dn,
                shades[idx_se],
                shadows[idx_se],
                b_dn as u8 as f32,
                w_dn,
                foams[idx_se],
                fogs[idx_se],
                world_uv(pse),
                1.0,
            );
            push_vertex(
                &mut out,
                pe,
                ce_dn,
                shades[idx_e],
                shadows[idx_e],
                b_dn as u8 as f32,
                w_dn,
                foams[idx_e],
                fogs[idx_e],
                world_uv(pe),
                2.0,
            );
        }
    }

    out
}

#[inline]
fn blend_rgb(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

#[inline]
fn world_uv(pos: (f32, f32)) -> (f32, f32) {
    (pos.0 / 168.0, pos.1 / 168.0)
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn push_vertex(
    out: &mut Vec<f32>,
    pos: (f32, f32),
    rgb: (f32, f32, f32),
    shade: f32,
    drop_shadow: f32,
    biome_id: f32,
    water: f32,
    coast_foam: f32,
    fog_vis: f32,
    uv: (f32, f32),
    bary_id: f32,
) {
    out.extend_from_slice(&[
        pos.0,
        pos.1,
        rgb.0,
        rgb.1,
        rgb.2,
        shade,
        drop_shadow,
        biome_id,
        water,
        coast_foam,
        fog_vis,
        uv.0,
        uv.1,
        bary_id,
    ]);
}

/// Builds 3D terrain-hugging road, donkey-road, and waterway ribbons along hex edges.
pub fn build_road_mesh(world: &SimWorld) -> Vec<f32> {
    let w = world.width;
    let mut out = Vec::with_capacity(world.logistics.roads.len() * 18 * TERRAIN_VERTEX_FLOATS);

    for road in world.logistics.roads.values() {
        let (rgb, half_width, biome_marker) = match road.kind {
            RoadKind::Normal => ((0.64, 0.50, 0.32), 4.4f32, 20.0f32),
            RoadKind::DonkeyRoad => ((0.78, 0.74, 0.66), 6.5f32, 21.0f32),
            RoadKind::Waterway => ((0.38, 0.74, 0.90), 3.6f32, 22.0f32),
        };
        let water_flag = if road.kind == RoadKind::Waterway {
            1.0
        } else {
            0.0
        };

        for pair in road.nodes.windows(2) {
            let p0 = node_world_pos(pair[0].x, pair[0].y, world.heights[pair[0].index(w)]);
            let p1 = node_world_pos(pair[1].x, pair[1].y, world.heights[pair[1].index(w)]);
            if (p1.0 - p0.0).abs() > TILE_WIDTH * 3.0 || (p1.1 - p0.1).abs() > TILE_HEIGHT * 3.0 {
                continue;
            }
            let dx = p1.0 - p0.0;
            let dy = p1.1 - p0.1;
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let nx = (-dy / len) * half_width;
            let ny = (dx / len) * half_width;

            let v0 = (p0.0 + nx, p0.1 + ny);
            let v1 = (p0.0 - nx, p0.1 - ny);
            let v2 = (p1.0 + nx, p1.1 + ny);
            let v3 = (p1.0 - nx, p1.1 - ny);

            let shade = compute_gouraud_shade(world, pair[0]);
            let shadow = compute_elevation_drop_shadow(world, pair[0]);
            push_vertex(
                &mut out,
                v0,
                rgb,
                shade,
                shadow,
                biome_marker,
                water_flag,
                0.0,
                1.0,
                (0.0, 0.0),
                0.0,
            );
            push_vertex(
                &mut out,
                v1,
                rgb,
                shade * 0.90,
                shadow,
                biome_marker,
                water_flag,
                0.0,
                1.0,
                (1.0, 0.0),
                1.0,
            );
            push_vertex(
                &mut out,
                v2,
                rgb,
                shade,
                shadow,
                biome_marker,
                water_flag,
                0.0,
                1.0,
                (0.0, 1.0),
                2.0,
            );

            push_vertex(
                &mut out,
                v2,
                rgb,
                shade,
                shadow,
                biome_marker,
                water_flag,
                0.0,
                1.0,
                (0.0, 1.0),
                0.0,
            );
            push_vertex(
                &mut out,
                v1,
                rgb,
                shade * 0.90,
                shadow,
                biome_marker,
                water_flag,
                0.0,
                1.0,
                (1.0, 0.0),
                1.0,
            );
            push_vertex(
                &mut out,
                v3,
                rgb,
                shade * 0.90,
                shadow,
                biome_marker,
                water_flag,
                0.0,
                1.0,
                (1.0, 1.0),
                2.0,
            );
        }
    }

    out
}

#[derive(Clone, Copy)]
struct DepthSortedSprite {
    sort_y: f32,
    z_bias: i16,
    world_x: f32,
    world_y: f32,
    spec: SpriteQuadSpec,
    owner_player: f32,
}

#[inline]
fn push_sorted(
    list: &mut Vec<DepthSortedSprite>,
    world_x: f32,
    world_y: f32,
    z_bias: i16,
    spec: SpriteQuadSpec,
    owner_player: f32,
) {
    list.push(DepthSortedSprite {
        sort_y: world_y,
        z_bias,
        world_x,
        world_y,
        spec,
        owner_player,
    });
}

#[inline]
fn tree_species_for_node(world: &SimWorld, x: u16, y: u16) -> u8 {
    let idx = (y as usize) * (world.width as usize) + (x as usize);
    let biome = world.tri_up[idx];
    let hash = ((x as u32).wrapping_mul(73) ^ (y as u32).wrapping_mul(193)) as u8;
    match biome {
        BiomeKind::SandBeach => 5, // Palm
        BiomeKind::MountainMeadow | BiomeKind::MountainRock | BiomeKind::SnowPeak => {
            2 + (hash & 1) // Pine / Fir
        }
        BiomeKind::Swamp | BiomeKind::Lava => 7, // Deadwood
        BiomeKind::Steppe => 4,                  // Cypress
        BiomeKind::FlowerMeadow => {
            if (hash & 3) == 0 {
                6 // Cherry blossom
            } else {
                hash & 1 // Oak / Birch
            }
        }
        _ => hash % 4,
    }
}

#[inline]
fn map_outdoor_role(role: OutdoorRole) -> RenderProfession {
    match role {
        OutdoorRole::Planierer => RenderProfession::Planner,
        OutdoorRole::Bauarbeiter => RenderProfession::Builder,
        OutdoorRole::Foerster => RenderProfession::Forester,
        OutdoorRole::Holzfeller => RenderProfession::Lumberjack,
        OutdoorRole::Bauer => RenderProfession::Farmer,
        OutdoorRole::Steinmetz => RenderProfession::Stonecutter,
        OutdoorRole::Fischer => RenderProfession::Fisherman,
        OutdoorRole::Jaeger => RenderProfession::Hunter,
        OutdoorRole::Geologe => RenderProfession::Geologist,
        OutdoorRole::Kundschafter => RenderProfession::Scout,
    }
}

#[inline]
fn map_sign_kind(resource: SignResource, size: DepositSize) -> RenderSignKind {
    if resource == SignResource::Empty || size == DepositSize::Empty {
        return RenderSignKind::Empty;
    }
    let res_idx = (resource as u8).saturating_sub(1).min(4);
    let size_idx = (size as u8).saturating_sub(1).min(2);
    RenderSignKind::from_u8(res_idx * 3 + size_idx)
}

#[inline]
fn resolve_player_nation(world: &SimWorld, player: u8) -> Nation {
    if let Some(p) = world.economy.player(player) {
        return p.nation;
    }
    world
        .hq_nodes
        .iter()
        .find(|&&(pid, _, _)| pid == player)
        .map(|&(_, n, _)| n)
        .unwrap_or(Nation::Romans)
}

/// Builds sub-tick interpolated, Y-sorted HD sprite instances (`alpha` in `0.0..=1.0`).
pub fn build_entity_instances(world: &SimWorld, alpha: f32, show_building_sites: bool) -> Vec<f32> {
    build_entity_instances_with_props(world, alpha, show_building_sites, &[])
}

/// Builds sub-tick interpolated, Y-sorted HD sprite instances including optional world/showcase props.
pub fn build_entity_instances_with_props(
    world: &SimWorld,
    alpha: f32,
    show_building_sites: bool,
    props: &[ShowcaseProp],
) -> Vec<f32> {
    build_entity_instances_culled(world, alpha, show_building_sites, props, None)
}

/// Builds sub-tick interpolated, Y-sorted HD sprite instances for a specific viewer player (e.g. Splitscreen Player 2).
pub fn build_entity_instances_for_player(
    world: &SimWorld,
    viewer_player: u8,
    alpha: f32,
    show_building_sites: bool,
) -> Vec<f32> {
    build_entity_instances_culled_for_player(
        world,
        alpha,
        show_building_sites,
        &[],
        None,
        viewer_player,
    )
}

/// Frustum-culled sprite instances for large maps (retains entities inside
/// the camera bounds with generous padding).
pub fn build_entity_instances_culled(
    world: &SimWorld,
    alpha: f32,
    show_building_sites: bool,
    props: &[ShowcaseProp],
    bounds: Option<(f32, f32, f32, f32)>,
) -> Vec<f32> {
    build_entity_instances_culled_for_player(world, alpha, show_building_sites, props, bounds, 0)
}

pub fn build_entity_instances_culled_for_player(
    world: &SimWorld,
    alpha: f32,
    show_building_sites: bool,
    props: &[ShowcaseProp],
    bounds: Option<(f32, f32, f32, f32)>,
    viewer_player: u8,
) -> Vec<f32> {
    let a = alpha.clamp(0.0, 1.0);
    let anim_tick = (world.tick as f32) + a;
    let global_frame4 = ((anim_tick * 0.35) as u8) & 3;
    let w = world.width;
    let h = world.height;
    let (gx0, gx1, gy0, gy1) = grid_window_for_bounds(w, h, bounds);
    let mut sprites: Vec<DepthSortedSprite> = Vec::with_capacity(1280);

    if show_building_sites {
        for y in gy0.max(1)..=gy1.min(h.saturating_sub(2)) {
            for x in gx0.max(1)..=gx1.min(w.saturating_sub(2)) {
                let idx = (y as usize) * (w as usize) + (x as usize);
                if let Some(spec) = building_site_sprite(world.building_sites[idx]) {
                    let pos = node_world_pos(x, y, world.heights[idx]);
                    push_sorted(&mut sprites, pos.0, pos.1, -50, spec, -1.0);
                }
            }
        }
    }

    // Grain fields lie flat on farmland beneath workers
    for field in &world.outdoor.fields {
        if field.node.x >= w || field.node.y >= h {
            continue;
        }
        let idx = field.node.index(w);
        let pos = node_world_pos(field.node.x, field.node.y, world.heights[idx]);
        push_sorted(
            &mut sprites,
            pos.0,
            pos.1,
            -25,
            crop_field_sprite(RenderCropStage::from_u8(field.stage)),
            -1.0,
        );
    }

    for y in gy0..=gy1 {
        for x in gx0..=gx1 {
            let idx = (y as usize) * (w as usize) + (x as usize);
            let pos = node_world_pos(x, y, world.heights[idx]);

            if world.border_stones[idx]
                && let Some(owner) = world.territory_owner.get(idx).copied().flatten()
            {
                let nation = resolve_player_nation(world, owner);
                let coastal = compute_shoreline_foam_factor(world, HexNode::new(x, y)) > 0.5;
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    -10,
                    border_stone_sprite(nation, coastal),
                    owner as f32,
                );
            }

            if x == 0 || y == 0 || x + 1 >= w || y + 1 >= h {
                continue;
            }

            let age = world.tree_age[idx];
            if age > 0 {
                let species = tree_species_for_node(world, x, y);
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    0,
                    tree_sprite(species, age),
                    -1.0,
                );
            }

            let gran = world.granite[idx];
            if gran > 0 {
                push_sorted(&mut sprites, pos.0, pos.1, 0, granite_sprite(gran), -1.0);
            }

            if world.flags[idx] {
                let owner = world
                    .logistics
                    .flag_id_at_node(HexNode::new(x, y))
                    .and_then(|fid| world.logistics.flags.get(&fid))
                    .map(|f| f.owner)
                    .or_else(|| world.territory_owner.get(idx).copied().flatten())
                    .unwrap_or(0);
                let is_hq_flag = world.hq_nodes.iter().any(|&(_, _, hq)| {
                    step_toroidal(hq, HexDir::SouthEast, w, h) == HexNode::new(x, y)
                });
                let kind = if is_hq_flag {
                    RenderFlagKind::Main
                } else if world.harbor_spots[idx] {
                    RenderFlagKind::Harbor
                } else {
                    RenderFlagKind::Normal
                };
                let phase = (((anim_tick * 0.45) as u32)
                    .wrapping_add((x as u32) * 3 + (y as u32) * 5))
                    as u8
                    & 3;
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    5,
                    flag_sprite(kind, phase),
                    owner as f32,
                );
            }
        }
    }

    // Falling trees felled by lumberjacks
    for ft in &world.outdoor.falling_trees {
        if ft.node.x >= w || ft.node.y >= h {
            continue;
        }
        let idx = ft.node.index(w);
        let pos = node_world_pos(ft.node.x, ft.node.y, world.heights[idx]);
        let total = ft.total_ticks.max(1) as f32;
        let elapsed = (ft.total_ticks.saturating_sub(ft.ticks_left)) as f32 + a;
        let frame = (((elapsed / total) * 4.0).floor() as u8).min(3);
        push_sorted(
            &mut sprites,
            pos.0,
            pos.1,
            3,
            falling_tree_sprite(frame),
            -1.0,
        );
    }

    // Geologist resource signs
    for sign in &world.outdoor.signs {
        if sign.node.x >= w || sign.node.y >= h {
            continue;
        }
        let idx = sign.node.index(w);
        let pos = node_world_pos(sign.node.x, sign.node.y, world.heights[idx]);
        push_sorted(
            &mut sprites,
            pos.0,
            pos.1,
            6,
            geologist_sign_sprite(map_sign_kind(sign.resource, sign.size)),
            -1.0,
        );
    }

    let viewer_view = world
        .military
        .views
        .get(viewer_player as usize)
        .filter(|v| v.levels.len() == (w as usize) * (h as usize));

    // Standalone HQ nodes when economy demo has not replaced HQs with Economy::buildings
    for &(pid, nation, node) in &world.hq_nodes {
        let already_in_economy = world.economy.buildings.iter().any(|b| b.node == node);
        if already_in_economy {
            continue;
        }
        let pos = node_world_pos(node.x, node.y, world.heights[node.index(w)]);
        let spec = building_sprite(
            nation,
            RenderBuildingKind::Headquarters,
            RenderConstructionStage::Finished,
        );
        push_sorted(&mut sprites, pos.0, pos.1, 10, spec, pid as f32);
    }

    // All 32 Economy & Military buildings across all 4 Nations + 4 Construction Stages
    for b in &world.economy.buildings {
        if b.node.x >= w || b.node.y >= h {
            continue;
        }
        let idx = b.node.index(w);
        if let Some(view) = viewer_view
            && b.player != viewer_player
            && view.levels[idx] != 2
        {
            continue;
        }
        let pos = node_world_pos(b.node.x, b.node.y, world.heights[idx]);
        let nation = resolve_player_nation(world, b.player);
        let kind =
            RenderBuildingKind::from_u8(b.kind as u8).unwrap_or(RenderBuildingKind::Headquarters);
        let stage = if b.built {
            RenderConstructionStage::Finished
        } else {
            RenderConstructionStage::from_u8(b.scaffold_stage().saturating_sub(1).min(3))
        };
        push_sorted(
            &mut sprites,
            pos.0,
            pos.1,
            10,
            building_sprite(nation, kind, stage),
            b.player as f32,
        );
        if b.built
            && let Some(ov) = building_animated_overlay(nation, kind, global_frame4)
        {
            push_sorted(&mut sprites, pos.0, pos.1, 11, ov, b.player as f32);
        }
    }

    // Fog-of-war frozen ghost buildings remembered in explored (halbschatten) areas (`owner_player <= -10.0`)
    if let Some(view) = viewer_view {
        for mem in view.remembered.values() {
            if mem.owner == viewer_player || mem.node.x >= w || mem.node.y >= h {
                continue;
            }
            let idx = mem.node.index(w);
            if view.levels[idx] != 1 {
                continue;
            }
            let pos = node_world_pos(mem.node.x, mem.node.y, world.heights[idx]);
            let nation = resolve_player_nation(world, mem.owner);
            let kind = RenderBuildingKind::from_u8(mem.kind as u8)
                .unwrap_or(RenderBuildingKind::Guardhouse);
            let stage = if mem.built {
                RenderConstructionStage::Finished
            } else {
                RenderConstructionStage::Stage2
            };
            push_sorted(
                &mut sprites,
                pos.0,
                pos.1,
                9,
                building_sprite(nation, kind, stage),
                -(mem.owner as f32 + 10.0),
            );
        }
    }

    // Smoking ruins of razed buildings
    for ruin in &world.military.ruins {
        if ruin.node.x >= w || ruin.node.y >= h {
            continue;
        }
        let idx = ruin.node.index(w);
        let pos = node_world_pos(ruin.node.x, ruin.node.y, world.heights[idx]);
        let nation = resolve_player_nation(world, ruin.former_owner);
        let kind = if ruin.was_headquarters {
            RenderBuildingKind::Headquarters
        } else {
            RenderBuildingKind::Guardhouse
        };
        push_sorted(
            &mut sprites,
            pos.0,
            pos.1,
            10,
            building_sprite(nation, kind, RenderConstructionStage::Ruin),
            ruin.former_owner as f32,
        );
    }

    // Optional Showcase Props (for full atlas & UI inspection)
    for prop in props {
        if prop.node.x >= w || prop.node.y >= h {
            continue;
        }
        let pos = node_world_pos(prop.node.x, prop.node.y, world.heights[prop.node.index(w)]);
        match prop.kind {
            ShowcasePropKind::Building {
                nation,
                kind,
                stage,
                owner,
            } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    10,
                    building_sprite(nation, kind, stage),
                    owner as f32,
                );
                if stage == RenderConstructionStage::Finished
                    && let Some(ov) = building_animated_overlay(nation, kind, global_frame4)
                {
                    push_sorted(&mut sprites, pos.0, pos.1, 11, ov, owner as f32);
                }
            }
            ShowcasePropKind::Profession { prof, dir, owner } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    15,
                    profession_sprite(prof, dir, global_frame4),
                    owner as f32,
                );
            }
            ShowcasePropKind::Soldier { rank, dir, owner } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    16,
                    soldier_sprite(rank, dir, global_frame4),
                    owner as f32,
                );
            }
            ShowcasePropKind::TransportShip { dir, owner } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    12,
                    transport_ship_sprite(dir, global_frame4),
                    owner as f32,
                );
            }
            ShowcasePropKind::GeologistSign { sign } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    6,
                    geologist_sign_sprite(sign),
                    -1.0,
                );
            }
            ShowcasePropKind::CropField { stage } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    -20,
                    crop_field_sprite(stage),
                    -1.0,
                );
            }
            ShowcasePropKind::FallingTree { frame } => {
                push_sorted(
                    &mut sprites,
                    pos.0,
                    pos.1,
                    3,
                    falling_tree_sprite(frame),
                    -1.0,
                );
            }
        }
    }

    // Wild animals
    for c in &world.critters {
        let p0 = node_world_pos(c.node.x, c.node.y, world.heights[c.node.index(w)]);
        let p1 = node_world_pos(c.target.x, c.target.y, world.heights[c.target.index(w)]);
        if (p1.0 - p0.0).abs() > TILE_WIDTH * 3.0 || (p1.1 - p0.1).abs() > TILE_HEIGHT * 3.0 {
            continue;
        }
        let t = ((c.progress_permille as f32) + a * 65.0).clamp(0.0, 1000.0) / 1000.0;
        let ix = p0.0 + (p1.0 - p0.0) * t;
        let iy = p0.1 + (p1.1 - p0.1) * t;
        let stride_f = ((t * 4.0) as u8) & 1;
        push_sorted(
            &mut sprites,
            ix,
            iy,
            8,
            animal_sprite(c.species, c.dir, stride_f),
            -1.0,
        );
    }

    // Flag ware stacks (up to 8 slots per flag)
    const SLOT_OFFSETS: [(f32, f32); 8] = [
        (-9.0, 3.0),
        (9.0, 3.0),
        (-13.0, -2.0),
        (13.0, -2.0),
        (-6.0, 7.0),
        (6.0, 7.0),
        (-5.0, -6.0),
        (5.0, -6.0),
    ];
    for flag in world.logistics.flags.values() {
        let base = node_world_pos(flag.node.x, flag.node.y, world.heights[flag.node.index(w)]);
        for (slot_i, ware) in flag.slots.iter().take(8).enumerate() {
            let (ox, oy) = SLOT_OFFSETS[slot_i];
            push_sorted(
                &mut sprites,
                base.0 + ox,
                base.1 + oy,
                6,
                ware_sprite(ware.ware as u8),
                flag.owner as f32,
            );
        }
    }

    // Road carriers, pack donkeys & rowboats
    for road in world.logistics.roads.values() {
        push_road_agent_instance(
            &mut sprites,
            world,
            &road.nodes,
            &road.primary_agent,
            road.owner,
            a,
            0.0,
        );
        if let Some(donkey) = &road.donkey_agent {
            push_road_agent_instance(&mut sprites, world, &road.nodes, donkey, road.owner, a, 4.5);
        }
    }

    // Outdoor agents (planiers, builders, foresters, lumberjacks, farmers, stonecutters, fishermen, hunters, geologists, scouts)
    for agent in &world.outdoor.agents {
        let p0 = node_world_pos(
            agent.current.x,
            agent.current.y,
            world.heights[agent.current.index(w)],
        );
        let p1 = node_world_pos(
            agent.next.x,
            agent.next.y,
            world.heights[agent.next.index(w)],
        );
        let t = agent.edge_progress(a);
        let ix = p0.0 + (p1.0 - p0.0) * t;
        let iy = p0.1 + (p1.1 - p0.1) * t;
        let frame = match agent.state {
            AgentState::Walking => ((t * 4.0) as u8) & 3,
            AgentState::Working => ((anim_tick * 0.6) as u8) & 3,
            AgentState::Idle => 0,
        };
        push_sorted(
            &mut sprites,
            ix,
            iy,
            15,
            profession_sprite(map_outdoor_role(agent.role), agent.dir, frame),
            agent.player as f32,
        );
    }

    // Active 1-vs-1 soldier sword duels at the attacked building's flag (with actual 5 soldier ranks!)
    let duel_frame = 2 + (((anim_tick * 0.5) as u8) & 1);
    for duel in &world.military.duels {
        if duel.resolved || duel.flag_node.x >= w || duel.flag_node.y >= h {
            continue;
        }
        let idx = duel.flag_node.index(w);
        let pos = node_world_pos(duel.flag_node.x, duel.flag_node.y, world.heights[idx]);
        let att_rank = RenderSoldierRank::from_u8(duel.current_attacker_rank().unwrap_or(0));
        let def_rank = RenderSoldierRank::from_u8(duel.current_defender_rank().unwrap_or(0));
        push_sorted(
            &mut sprites,
            pos.0 - 8.5,
            pos.1 + 2.0,
            17,
            soldier_sprite(att_rank, HexDir::East, duel_frame),
            duel.attacker as f32,
        );
        push_sorted(
            &mut sprites,
            pos.0 + 8.5,
            pos.1 + 2.0,
            17,
            soldier_sprite(def_rank, HexDir::West, duel_frame ^ 1),
            duel.defender as f32,
        );
    }

    // Ballistic catapult stone projectiles
    let boulder_spec = SpriteQuadSpec {
        layer: 7,
        cell_index: 240,
        grid_dim: 16,
        uv_x: 0.0,
        uv_y: 15.0 * 0.0625,
        uv_size: 0.0625,
        draw_w: 18.0,
        draw_h: 18.0,
        anchor_y: -0.5,
    };
    for shot in &world.military.shots {
        let p0 = node_world_pos(shot.from.x, shot.from.y, world.heights[shot.from.index(w)]);
        let p1 = node_world_pos(shot.to.x, shot.to.y, world.heights[shot.to.index(w)]);
        let elapsed = (shot.total_ticks.saturating_sub(shot.ticks_left)) as f32 + a;
        let t = (elapsed / shot.total_ticks.max(1) as f32).clamp(0.0, 1.0);
        let ix = p0.0 + (p1.0 - p0.0) * t;
        let arc = (t * std::f32::consts::PI).sin() * 42.0;
        let iy = p0.1 + (p1.1 - p0.1) * t - arc;
        push_sorted(&mut sprites, ix, iy, 30, boulder_spec, -1.0);
    }

    // Maritime ships (Transport Ships & Rowboats) with sub-tick sea-node interpolation
    for ship in &world.maritime.ships {
        if ship.at.x >= w || ship.at.y >= h || ship.next.x >= w || ship.next.y >= h {
            continue;
        }
        let p0 = node_world_pos(ship.at.x, ship.at.y, world.heights[ship.at.index(w)]);
        let p1 = node_world_pos(ship.next.x, ship.next.y, world.heights[ship.next.index(w)]);
        if (p1.0 - p0.0).abs() > TILE_WIDTH * 3.0 || (p1.1 - p0.1).abs() > TILE_HEIGHT * 3.0 {
            continue;
        }
        let t = if ship.at == ship.next {
            0.0
        } else {
            ((ship.progress_permille as f32) + a * s2_sim::maritime::SHIP_SPEED_PERMILLE as f32)
                .clamp(0.0, 1000.0)
                / 1000.0
        };
        let ix = p0.0 + (p1.0 - p0.0) * t;
        let iy = p0.1 + (p1.1 - p0.1) * t;
        let spec = match ship.kind {
            s2_sim::ShipKind::Rowboat => rowboat_sprite(ship.heading, global_frame4),
            s2_sim::ShipKind::TransportShip => transport_ship_sprite(ship.heading, global_frame4),
        };
        push_sorted(&mut sprites, ix, iy, 12, spec, ship.owner as f32);
    }

    sprites.sort_by(|lhs, rhs| {
        lhs.sort_y
            .total_cmp(&rhs.sort_y)
            .then_with(|| lhs.z_bias.cmp(&rhs.z_bias))
    });

    let mut out = Vec::with_capacity(sprites.len() * ENTITY_INSTANCE_FLOATS);
    for s in sprites {
        out.extend_from_slice(&[
            s.world_x,
            s.world_y,
            s.spec.draw_w,
            s.spec.draw_h,
            s.spec.anchor_y,
            s.spec.layer as f32,
            s.spec.uv_x,
            s.spec.uv_y,
            s.spec.uv_size,
            s.owner_player,
        ]);
    }
    if let Some((min_x, min_y, max_x, max_y)) = bounds {
        let pad = 160.0;
        let mut filtered = Vec::with_capacity(out.len());
        let (chunks, _) = out.as_chunks::<ENTITY_INSTANCE_FLOATS>();
        for chunk in chunks {
            let x = chunk[0];
            let y = chunk[1];
            if x >= min_x - pad && x <= max_x + pad && y >= min_y - pad && y <= max_y + pad {
                filtered.extend_from_slice(chunk);
            }
        }
        return filtered;
    }
    out
}

fn push_road_agent_instance(
    sprites: &mut Vec<DepthSortedSprite>,
    world: &SimWorld,
    nodes: &[HexNode],
    agent: &RoadAgent,
    owner: u8,
    alpha: f32,
    lateral_offset: f32,
) {
    if nodes.len() < 2 {
        return;
    }
    let max_p = ((nodes.len() - 1) * 1000) as f32;
    let interp_p = ((agent.prev_pos_permille as f32)
        + ((agent.pos_permille as f32) - (agent.prev_pos_permille as f32)) * alpha)
        .clamp(0.0, max_p);

    let edge_idx = ((interp_p / 1000.0).floor() as usize).min(nodes.len() - 2);
    let local_t = (interp_p - (edge_idx as f32) * 1000.0) / 1000.0;

    let n0 = nodes[edge_idx];
    let n1 = nodes[edge_idx + 1];
    let p0 = node_world_pos(n0.x, n0.y, world.heights[n0.index(world.width)]);
    let p1 = node_world_pos(n1.x, n1.y, world.heights[n1.index(world.width)]);
    if (p1.0 - p0.0).abs() > TILE_WIDTH * 3.0 || (p1.1 - p0.1).abs() > TILE_HEIGHT * 3.0 {
        return;
    }

    let ix = p0.0 + (p1.0 - p0.0) * local_t + lateral_offset;
    let iy = p0.1 + (p1.1 - p0.1) * local_t;

    let moving = agent.pos_permille != agent.prev_pos_permille;
    let anim_frame = if moving {
        ((interp_p * 0.012) as u8) & 3
    } else {
        0
    };

    let carried_ware = match &agent.task {
        RoadAgentTask::Carrying { ware, .. } => Some(ware.ware as u8),
        _ => None,
    };

    let spec = match agent.kind {
        RoadAgentKind::Carrier => {
            profession_sprite(RenderProfession::Carrier, agent.facing, anim_frame)
        }
        RoadAgentKind::PackDonkey => {
            donkey_sprite(agent.facing, anim_frame, carried_ware.is_some())
        }
        RoadAgentKind::Rowboat => rowboat_sprite(agent.facing, anim_frame),
    };
    push_sorted(sprites, ix, iy, 14, spec, owner as f32);

    if let Some(w_id) = carried_ware {
        let mut ware_spec = ware_sprite(w_id);
        ware_spec.draw_w = 12.0;
        ware_spec.draw_h = 12.0;
        push_sorted(sprites, ix, iy - 13.0, 15, ware_spec, owner as f32);
    }
}

/// Builds active particle emitter anchors `[world_x, world_y, kind_id, intensity]` for smoke, sparks, wood chips & stone dust.
pub fn build_particle_emitters(world: &SimWorld, props: &[ShowcaseProp]) -> Vec<f32> {
    let w = world.width;
    let h = world.height;
    let mut out = Vec::new();

    for &(_, _, hq_node) in &world.hq_nodes {
        let pos = node_world_pos(hq_node.x, hq_node.y, world.heights[hq_node.index(w)]);
        out.extend_from_slice(&[
            pos.0 - 16.0,
            pos.1 - 54.0,
            ParticleKind::ChimneySmoke as u8 as f32,
            1.0,
        ]);
        out.extend_from_slice(&[
            pos.0 + 18.0,
            pos.1 - 18.0,
            ParticleKind::ForgeSparks as u8 as f32,
            0.55,
        ]);
    }

    for b in &world.economy.buildings {
        if b.node.x >= w || b.node.y >= h {
            continue;
        }
        let pos = node_world_pos(b.node.x, b.node.y, world.heights[b.node.index(w)]);
        if !b.built {
            let st = b.scaffold_stage();
            let (kind, y_off) = if st <= 2 {
                (ParticleKind::StoneDust, -10.0)
            } else {
                (ParticleKind::WoodChips, -22.0)
            };
            out.extend_from_slice(&[pos.0, pos.1 + y_off, kind as u8 as f32, 0.70]);
            continue;
        }
        if let Some(rk) = RenderBuildingKind::from_u8(b.kind as u8) {
            emit_finished_building_particles(&mut out, pos, rk);
        }
    }

    for agent in &world.outdoor.agents {
        if agent.state != AgentState::Working || agent.current.x >= w || agent.current.y >= h {
            continue;
        }
        let pos = node_world_pos(
            agent.current.x,
            agent.current.y,
            world.heights[agent.current.index(w)],
        );
        match agent.role {
            OutdoorRole::Holzfeller | OutdoorRole::Bauarbeiter => {
                out.extend_from_slice(&[
                    pos.0,
                    pos.1 - 12.0,
                    ParticleKind::WoodChips as u8 as f32,
                    0.95,
                ]);
            }
            OutdoorRole::Steinmetz | OutdoorRole::Planierer | OutdoorRole::Geologe => {
                out.extend_from_slice(&[
                    pos.0,
                    pos.1 - 8.0,
                    ParticleKind::StoneDust as u8 as f32,
                    0.85,
                ]);
            }
            _ => {}
        }
    }

    for ft in &world.outdoor.falling_trees {
        if ft.node.x < w && ft.node.y < h {
            let pos = node_world_pos(ft.node.x, ft.node.y, world.heights[ft.node.index(w)]);
            out.extend_from_slice(&[
                pos.0,
                pos.1 - 10.0,
                ParticleKind::WoodChips as u8 as f32,
                1.1,
            ]);
        }
    }

    for ruin in &world.military.ruins {
        if ruin.node.x < w && ruin.node.y < h {
            let pos = node_world_pos(ruin.node.x, ruin.node.y, world.heights[ruin.node.index(w)]);
            out.extend_from_slice(&[
                pos.0,
                pos.1 - 16.0,
                ParticleKind::RuinSmoke as u8 as f32,
                1.2,
            ]);
        }
    }

    for duel in &world.military.duels {
        if !duel.resolved && duel.flag_node.x < w && duel.flag_node.y < h {
            let pos = node_world_pos(
                duel.flag_node.x,
                duel.flag_node.y,
                world.heights[duel.flag_node.index(w)],
            );
            out.extend_from_slice(&[
                pos.0,
                pos.1 - 14.0,
                ParticleKind::ForgeSparks as u8 as f32,
                0.85,
            ]);
        }
    }

    for prop in props {
        if prop.node.x >= w || prop.node.y >= h {
            continue;
        }
        let pos = node_world_pos(prop.node.x, prop.node.y, world.heights[prop.node.index(w)]);
        match prop.kind {
            ShowcasePropKind::Building { kind, stage, .. } => match stage {
                RenderConstructionStage::Ruin => {
                    out.extend_from_slice(&[
                        pos.0,
                        pos.1 - 16.0,
                        ParticleKind::RuinSmoke as u8 as f32,
                        1.2,
                    ]);
                }
                RenderConstructionStage::Stage1 | RenderConstructionStage::Stage2 => {
                    out.extend_from_slice(&[
                        pos.0,
                        pos.1 - 10.0,
                        ParticleKind::StoneDust as u8 as f32,
                        0.80,
                    ]);
                }
                RenderConstructionStage::Stage3 | RenderConstructionStage::Stage4 => {
                    out.extend_from_slice(&[
                        pos.0,
                        pos.1 - 22.0,
                        ParticleKind::WoodChips as u8 as f32,
                        0.80,
                    ]);
                }
                RenderConstructionStage::Finished => {
                    emit_finished_building_particles(&mut out, pos, kind);
                }
            },
            ShowcasePropKind::FallingTree { .. } => {
                out.extend_from_slice(&[
                    pos.0,
                    pos.1 - 10.0,
                    ParticleKind::WoodChips as u8 as f32,
                    1.1,
                ]);
            }
            _ => {}
        }
    }

    out
}

fn emit_finished_building_particles(out: &mut Vec<f32>, pos: (f32, f32), kind: RenderBuildingKind) {
    match kind {
        RenderBuildingKind::Lumberjack
        | RenderBuildingKind::Sawmill
        | RenderBuildingKind::Shipyard => {
            out.extend_from_slice(&[
                pos.0 + 10.0,
                pos.1 - 12.0,
                ParticleKind::WoodChips as u8 as f32,
                1.0,
            ]);
        }
        RenderBuildingKind::IronSmelter
        | RenderBuildingKind::Smith
        | RenderBuildingKind::Toolsmith
        | RenderBuildingKind::Mint => {
            out.extend_from_slice(&[
                pos.0 - 8.0,
                pos.1 - 42.0,
                ParticleKind::ChimneySmoke as u8 as f32,
                1.0,
            ]);
            out.extend_from_slice(&[
                pos.0 + 12.0,
                pos.1 - 16.0,
                ParticleKind::ForgeSparks as u8 as f32,
                1.1,
            ]);
        }
        RenderBuildingKind::Bakery
        | RenderBuildingKind::Brewery
        | RenderBuildingKind::Slaughterhouse => {
            out.extend_from_slice(&[
                pos.0 - 6.0,
                pos.1 - 38.0,
                ParticleKind::ChimneySmoke as u8 as f32,
                0.95,
            ]);
        }
        RenderBuildingKind::Quarry | RenderBuildingKind::GraniteMine => {
            out.extend_from_slice(&[
                pos.0 + 8.0,
                pos.1 - 10.0,
                ParticleKind::StoneDust as u8 as f32,
                0.95,
            ]);
        }
        _ => {}
    }
}

/// Exact 3D height-aware barycentric triangle ray-picking across the displaced Gouraud mesh!
/// Handles front-most mountain occlusion (southern tall peaks occluding northern valleys behind them)
/// and selects the triangle vertex with highest barycentric weight.
pub fn pick_terrain_exact(world: &SimWorld, world_x: f32, world_y: f32) -> PickedTerrainHit {
    let w = world.width;
    let h = world.height;

    // Max vertical upward displacement is `60 * ELEVATION_PX = 330 px` (~12 rows)!
    let min_row = (((world_y - 28.0) / TILE_HEIGHT).floor() as i32).clamp(0, h as i32 - 2);
    let max_row = (((world_y + 60.0 * ELEVATION_PX + 28.0) / TILE_HEIGHT).ceil() as i32)
        .clamp(0, h as i32 - 2);
    let approx_col = ((world_x / TILE_WIDTH).floor() as i32).clamp(0, w as i32 - 2);
    let min_col = (approx_col - 3).max(0);
    let max_col = (approx_col + 3).min(w as i32 - 2);

    let pt = (world_x, world_y);
    let mut latest_hit: Option<PickedTerrainHit> = None;

    // Iterate top-to-bottom (north to south = painter's draw order!) so front-most elevated
    // triangles overwrite occluded valley triangles behind them!
    for y in min_row..=max_row {
        let yu = y as u16;
        for x in min_col..=max_col {
            if x == 0 && (yu & 1) == 0 {
                continue;
            }
            let a = HexNode::new(x as u16, yu);
            let sw = step_toroidal(a, HexDir::SouthWest, w, h);
            let se = step_toroidal(a, HexDir::SouthEast, w, h);
            let e = step_toroidal(a, HexDir::East, w, h);

            let pa = node_world_pos(a.x, a.y, world.heights[a.index(w)]);
            let psw = node_world_pos(sw.x, sw.y, world.heights[sw.index(w)]);
            let pse = node_world_pos(se.x, se.y, world.heights[se.index(w)]);
            let pe = node_world_pos(e.x, e.y, world.heights[e.index(w)]);

            // Test Up triangle (A, SW, SE)
            if let Some((b0, b1, b2)) = barycentric_in_triangle(pt, pa, psw, pse) {
                let best_v = if b0 >= b1 && b0 >= b2 {
                    a
                } else if b1 >= b2 {
                    sw
                } else {
                    se
                };
                latest_hit = Some(PickedTerrainHit {
                    node: best_v,
                    tri_anchor: a,
                    is_up_triangle: true,
                    elevation: world.heights[best_v.index(w)],
                });
            }

            // Test Down triangle (A, SE, E)
            if let Some((b0, b1, b2)) = barycentric_in_triangle(pt, pa, pse, pe) {
                let best_v = if b0 >= b1 && b0 >= b2 {
                    a
                } else if b1 >= b2 {
                    se
                } else {
                    e
                };
                latest_hit = Some(PickedTerrainHit {
                    node: best_v,
                    tri_anchor: a,
                    is_up_triangle: false,
                    elevation: world.heights[best_v.index(w)],
                });
            }
        }
    }

    if let Some(hit) = latest_hit {
        return hit;
    }

    // Out-of-bounds margin fallback to nearest vertex
    let fallback = pick_nearest_node_fallback(world, world_x, world_y);
    PickedTerrainHit {
        node: fallback,
        tri_anchor: fallback,
        is_up_triangle: true,
        elevation: world.heights[fallback.index(w)],
    }
}

/// Convenience wrapper returning the exact picked hex vertex.
pub fn pick_nearest_node(world: &SimWorld, world_x: f32, world_y: f32) -> HexNode {
    pick_terrain_exact(world, world_x, world_y).node
}

#[inline]
fn barycentric_in_triangle(
    p: (f32, f32),
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
) -> Option<(f32, f32, f32)> {
    let v0 = (b.0 - a.0, b.1 - a.1);
    let v1 = (c.0 - a.0, c.1 - a.1);
    let v2 = (p.0 - a.0, p.1 - a.1);

    let denom = v0.0 * v1.1 - v1.0 * v0.1;
    if denom.abs() < 1e-5 {
        return None;
    }
    let inv = 1.0 / denom;
    let v = (v2.0 * v1.1 - v1.0 * v2.1) * inv;
    let w = (v0.0 * v2.1 - v2.0 * v0.1) * inv;
    let u = 1.0 - v - w;

    const EPS: f32 = -1e-4;
    if u >= EPS && v >= EPS && w >= EPS {
        Some((u, v, w))
    } else {
        None
    }
}

fn pick_nearest_node_fallback(world: &SimWorld, world_x: f32, world_y: f32) -> HexNode {
    let approx_y = ((world_y / TILE_HEIGHT).round() as i32).clamp(0, world.height as i32 - 1);
    let approx_x = ((world_x / TILE_WIDTH).round() as i32).clamp(0, world.width as i32 - 1);

    let mut best_node = HexNode::new(approx_x as u16, approx_y as u16);
    let mut best_d2 = f32::MAX;

    for dy in -6..=12 {
        let y = (approx_y + dy).clamp(0, world.height as i32 - 1) as u16;
        for dx in -3..=3 {
            let x = (approx_x + dx).clamp(0, world.width as i32 - 1) as u16;
            let idx = (y as usize) * (world.width as usize) + (x as usize);
            let (nx, ny) = node_world_pos(x, y, world.heights[idx]);
            let d2 = (nx - world_x).powi(2) + (ny - world_y).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_node = HexNode::new(x, y);
            }
        }
    }
    best_node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_non_empty_gouraud_terrain_mesh_and_picks_occluding_3d_mountain_peak() {
        let mut world = SimWorld::generate_standalone_island(48, 48, 99);
        // Raise a tall mountain spire at (24, 26) (elev = 28 -> displaced 154 px upward,
        // overlapping flat northern valley rows y = 21..25!)
        for y in 20..=28u16 {
            for x in 20..=28u16 {
                world.heights[HexNode::new(x, y).index(world.width)] = 4;
            }
        }
        let peak = HexNode::new(24, 26);
        world.heights[peak.index(world.width)] = 28;

        let mesh = build_terrain_mesh(&world);
        assert!(mesh.len() > 10_000);
        assert!(mesh.len().is_multiple_of(6 * TERRAIN_VERTEX_FLOATS));

        // Verify drop shadow darkens eastern valley behind the tall spire
        let east_valley = HexNode::new(26, 26);
        let shadow_val = compute_elevation_drop_shadow(&world, east_valley);
        assert!(
            shadow_val < 0.90,
            "tall mountain spire must cast directional drop-shadow onto eastern valley (got {shadow_val})"
        );

        // Ray-pick slightly below the spire's displaced apex: painter-ordered 3D triangle test
        // must hit the occluding front spire `(24, 26)` rather than the flat valley row behind it!
        let (px, py) = node_world_pos(peak.x, peak.y, 28);
        let hit = pick_terrain_exact(&world, px, py + 6.0);
        assert_eq!(hit.node, peak);
        assert_eq!(hit.elevation, 28);
    }

    #[test]
    fn cursor_anchored_zoom_preserves_focus_world_point() {
        let mut cam = Camera2D::new(1280.0, 720.0);
        let before = cam.screen_to_world(420.0, 260.0);
        cam.zoom_at_cursor(420.0, 260.0, 1.75);
        let after = cam.screen_to_world(420.0, 260.0);
        assert!((before.0 - after.0).abs() < 1e-3);
        assert!((before.1 - after.1).abs() < 1e-3);
    }

    #[test]
    fn spatial_audio_pans_left_right_and_attenuates_with_distance_and_zoom() {
        let mut cam = Camera2D::new(1000.0, 600.0);
        cam.center_x = 500.0;
        cam.center_y = 300.0;
        cam.zoom = 1.5;

        let left_src = cam.spatial_audio_for_world_pos(280.0, 300.0);
        let right_src = cam.spatial_audio_for_world_pos(720.0, 300.0);
        let far_src = cam.spatial_audio_for_world_pos(3000.0, 3000.0);
        assert!(left_src.pan < -0.25 && left_src.gain > 0.3);
        assert!(right_src.pan > 0.25 && right_src.gain > 0.3);
        assert_eq!(far_src.gain, 0.0);

        let center_close = cam.spatial_audio_for_world_pos(500.0, 300.0);
        cam.zoom = 0.4;
        let center_zoomed_out = cam.spatial_audio_for_world_pos(500.0, 300.0);
        assert!(
            center_close.gain > center_zoomed_out.gain,
            "zooming in must increase local work sound presence"
        );
    }

    #[test]
    fn builds_depth_sorted_hd_sprite_instances_and_particle_emitters() {
        let world = SimWorld::generate_standalone_island(48, 48, 42);
        let props = [
            ShowcaseProp {
                node: HexNode::new(20, 22),
                kind: ShowcasePropKind::Building {
                    nation: Nation::Vikings,
                    kind: RenderBuildingKind::Smith,
                    stage: RenderConstructionStage::Finished,
                    owner: 1,
                },
            },
            ShowcaseProp {
                node: HexNode::new(22, 20),
                kind: ShowcasePropKind::Building {
                    nation: Nation::Asians,
                    kind: RenderBuildingKind::Fortress,
                    stage: RenderConstructionStage::Ruin,
                    owner: 2,
                },
            },
            ShowcaseProp {
                node: HexNode::new(21, 24),
                kind: ShowcasePropKind::Soldier {
                    rank: RenderSoldierRank::General,
                    dir: HexDir::SouthEast,
                    owner: 0,
                },
            },
        ];

        let inst = build_entity_instances_with_props(&world, 0.5, true, &props);
        assert!(inst.len() >= ENTITY_INSTANCE_FLOATS * 10);
        assert!(inst.len().is_multiple_of(ENTITY_INSTANCE_FLOATS));

        let count = inst.len() / ENTITY_INSTANCE_FLOATS;
        for i in 1..count {
            let prev_y = inst[(i - 1) * ENTITY_INSTANCE_FLOATS + 1];
            let curr_y = inst[i * ENTITY_INSTANCE_FLOATS + 1];
            assert!(
                curr_y >= prev_y,
                "instances must be Y-sorted back-to-front: {curr_y} < {prev_y}"
            );
        }

        let emitters = build_particle_emitters(&world, &props);
        assert!(emitters.len().is_multiple_of(PARTICLE_EMITTER_FLOATS));
        assert!(emitters.len() >= 4 * PARTICLE_EMITTER_FLOATS);
    }
}
