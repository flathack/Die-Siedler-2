//! GPU terrain mesh generator (3D Gouraud-shaded Up/Down triangle grid with elevation
//! drop-shadows, shoreline surf masks, smooth biome transitions, and 3-stage Fog of War),
//! cursor-anchored camera math, exact 3D height barycentric ray-triangle picking,
//! and sub-tick (`alpha`) entity interpolation.

use s2_sim::{
    BiomeKind, BuildingSite, HexDir, HexNode, PlacementClass, RoadAgent, RoadAgentKind,
    RoadAgentTask, RoadKind, SimWorld, step_toroidal,
};
use serde::{Deserialize, Serialize};

pub const TILE_WIDTH: f32 = 56.0;
pub const TILE_HEIGHT: f32 = 28.0;
pub const ELEVATION_PX: f32 = 5.5;

/// Number of `f32` attributes per terrain/road vertex:
/// `[x, y, r, g, b, gouraud_shade, drop_shadow, biome_id, water_factor, coast_foam, fog_vis, u, v, bary_id]`
pub const TERRAIN_VERTEX_FLOATS: usize = 14;

/// Number of `f32` attributes per entity sprite instance:
/// `[x, y, kind_id, variant_id, dir_id, nation_or_player, scale]`
pub const ENTITY_INSTANCE_FLOATS: usize = 7;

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
    let w = world.width;
    let h = world.height;
    if w < 2 || h < 2 {
        return Vec::new();
    }

    let total = (w as usize) * (h as usize);
    let mut shades = vec![1.0f32; total];
    let mut shadows = vec![1.0f32; total];
    let mut foams = vec![0.0f32; total];
    let mut fogs = vec![1.0f32; total];
    let fog_active = !world.outdoor.explored.is_empty();
    let mil_view = world
        .military
        .views
        .first()
        .filter(|v| v.levels.len() == total);
    let mut avg_colors = vec![(0.3f32, 0.5f32, 0.2f32); total];

    for y in 0..h {
        for x in 0..w {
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

    let tri_pairs = ((w - 1) as usize) * ((h - 1) as usize);
    let mut out = Vec::with_capacity(tri_pairs * 6 * TERRAIN_VERTEX_FLOATS);

    for y in 0..(h - 1) {
        for x in 0..(w - 1) {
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

/// Builds sub-tick interpolated sprite instances (`alpha` in `0.0..=1.0`) for trees, granite,
/// optional building-site overlay icons, flags, HQs, critters, ware bundles, and road carriers.
pub fn build_entity_instances(world: &SimWorld, alpha: f32, show_building_sites: bool) -> Vec<f32> {
    let a = alpha.clamp(0.0, 1.0);
    let w = world.width;
    let h = world.height;
    let mut out = Vec::new();

    if show_building_sites {
        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                let idx = (y as usize) * (w as usize) + (x as usize);
                let site = world.building_sites[idx];
                if site != BuildingSite::None {
                    let pos = node_world_pos(x, y, world.heights[idx]);
                    out.extend_from_slice(&[pos.0, pos.1, 6.0, site as u8 as f32, 0.0, 0.0, 1.0]);
                }
            }
        }
    }

    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let idx = (y as usize) * (w as usize) + (x as usize);
            let age = world.tree_age[idx];
            if age > 0 {
                let pos = node_world_pos(x, y, world.heights[idx]);
                let scale = 0.55 + (age as f32) * 0.14;
                out.extend_from_slice(&[pos.0, pos.1, 1.0, age as f32, 0.0, 0.0, scale]);
            }
            let gran = world.granite[idx];
            if gran > 0 {
                let pos = node_world_pos(x, y, world.heights[idx]);
                let scale = 0.65 + (gran.min(6) as f32) * 0.08;
                out.extend_from_slice(&[pos.0, pos.1, 5.0, gran as f32, 0.0, 0.0, scale]);
            }
            if world.flags[idx] {
                let pos = node_world_pos(x, y, world.heights[idx]);
                out.extend_from_slice(&[pos.0, pos.1, 2.0, 0.0, 0.0, 0.0, 1.0]);
            }
        }
    }

    for &(pid, nation, node) in &world.hq_nodes {
        let pos = node_world_pos(node.x, node.y, world.heights[node.index(w)]);
        out.extend_from_slice(&[
            pos.0,
            pos.1,
            3.0,
            nation as u8 as f32,
            0.0,
            pid as f32,
            1.25,
        ]);
    }

    for c in &world.critters {
        let p0 = node_world_pos(c.node.x, c.node.y, world.heights[c.node.index(w)]);
        let p1 = node_world_pos(c.target.x, c.target.y, world.heights[c.target.index(w)]);
        if (p1.0 - p0.0).abs() > TILE_WIDTH * 3.0 || (p1.1 - p0.1).abs() > TILE_HEIGHT * 3.0 {
            continue;
        }
        let t = ((c.progress_permille as f32) + a * 65.0).clamp(0.0, 1000.0) / 1000.0;
        let ix = p0.0 + (p1.0 - p0.0) * t;
        let iy = p0.1 + (p1.1 - p0.1) * t;
        out.extend_from_slice(&[ix, iy, 4.0, c.species as f32, c.dir as u8 as f32, 0.0, 0.85]);
    }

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
            out.extend_from_slice(&[
                base.0 + ox,
                base.1 + oy,
                7.0,
                ware.ware as u8 as f32,
                0.0,
                flag.owner as f32,
                1.0,
            ]);
        }
    }

    for road in world.logistics.roads.values() {
        push_road_agent_instance(
            &mut out,
            world,
            &road.nodes,
            &road.primary_agent,
            road.owner,
            a,
            0.0,
        );
        if let Some(donkey) = &road.donkey_agent {
            push_road_agent_instance(&mut out, world, &road.nodes, donkey, road.owner, a, 4.5);
        }
    }

    let player0_view = world
        .military
        .views
        .first()
        .filter(|v| v.levels.len() == (w as usize) * (h as usize));
    // Economy buildings (kind = 11.0): `variant` = building kind, `dir` = nation,
    // `owner` = player. Construction sites render smaller before completion.
    for b in &world.economy.buildings {
        let idx = b.node.index(w);
        if let Some(view) = player0_view
            && b.player != 0
            && view.levels[idx] != 2
        {
            continue;
        }
        if b.node.x >= w || b.node.y >= h {
            continue;
        }
        let pos = node_world_pos(b.node.x, b.node.y, world.heights[idx]);
        let nation = world
            .economy
            .player(b.player)
            .map(|p| p.nation as u8 as f32)
            .unwrap_or(0.0);
        let base_scale = match b.kind.placement_class() {
            PlacementClass::Any => 1.25,
            PlacementClass::Castle => 1.12,
            PlacementClass::House | PlacementClass::Harbor | PlacementClass::Mine => 0.92,
            PlacementClass::Hut => 0.72,
        };
        let scale = if b.built {
            base_scale
        } else {
            base_scale * 0.55
        };
        out.extend_from_slice(&[
            pos.0,
            pos.1,
            11.0,
            b.kind as u8 as f32,
            nation,
            b.player as f32,
            scale,
        ]);
        // Visible construction scaffold stages 1..=4 (kind = 13.0).
        if !b.built {
            let stage = b.scaffold_stage() as f32;
            out.extend_from_slice(&[
                pos.0,
                pos.1,
                13.0,
                stage,
                nation,
                b.player as f32,
                base_scale,
            ]);
        }
    }

    // Outdoor agents (kind = 12.0) with sub-tick alpha interpolation on 3D edges.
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
        out.extend_from_slice(&[
            ix,
            iy,
            12.0,
            agent.role as u8 as f32,
            agent.dir as u8 as f32,
            agent.player as f32,
            0.9,
        ]);
    }

    // Grain fields (kind = 14.0): variant = growth stage.
    for field in &world.outdoor.fields {
        let idx = field.node.index(w);
        if field.node.x >= w || field.node.y >= h {
            continue;
        }
        let pos = node_world_pos(field.node.x, field.node.y, world.heights[idx]);
        out.extend_from_slice(&[
            pos.0,
            pos.1,
            14.0,
            field.stage as f32,
            field.player as f32,
            0.0,
            1.0,
        ]);
    }

    // Geologist resource signs (kind = 15.0): variant = resource, dir = size.
    for sign in &world.outdoor.signs {
        let idx = sign.node.index(w);
        if sign.node.x >= w || sign.node.y >= h {
            continue;
        }
        let pos = node_world_pos(sign.node.x, sign.node.y, world.heights[idx]);
        out.extend_from_slice(&[
            pos.0,
            pos.1,
            15.0,
            sign.resource as u8 as f32,
            sign.size as u8 as f32,
            0.0,
            1.0,
        ]);
    }

    // Fog-of-war ghost buildings remembered in explored (halbschatten) areas (kind = 20.0).
    if let Some(view) = player0_view {
        for mem in view.remembered.values() {
            if mem.owner == 0 || mem.node.x >= w || mem.node.y >= h {
                continue;
            }
            let idx = mem.node.index(w);
            if view.levels[idx] != 1 {
                continue;
            }
            let pos = node_world_pos(mem.node.x, mem.node.y, world.heights[idx]);
            let nation = world
                .economy
                .player(mem.owner)
                .map(|p| p.nation as u8 as f32)
                .unwrap_or(0.0);
            out.extend_from_slice(&[
                pos.0,
                pos.1,
                20.0,
                mem.kind as u8 as f32,
                nation,
                mem.owner as f32,
                0.85,
            ]);
        }
    }

    // Visible border stones (kind = 16.0) along territory borders.
    for y in 0..h {
        for x in 0..w {
            let node = HexNode::new(x, y);
            let idx = node.index(w);
            if !world.border_stones[idx] {
                continue;
            }
            let Some(owner) = world.territory_owner.get(idx).copied().flatten() else {
                continue;
            };
            let pos = node_world_pos(x, y, world.heights[idx]);
            out.extend_from_slice(&[
                pos.0,
                pos.1,
                16.0,
                (owner + 1) as f32,
                0.0,
                owner as f32,
                0.9,
            ]);
        }
    }

    // Smoking ruins (kind = 17.0).
    for ruin in &world.military.ruins {
        if ruin.node.x >= w || ruin.node.y >= h {
            continue;
        }
        let idx = ruin.node.index(w);
        let pos = node_world_pos(ruin.node.x, ruin.node.y, world.heights[idx]);
        let hq = if ruin.was_headquarters { 1.0 } else { 0.0 };
        out.extend_from_slice(&[
            pos.0,
            pos.1,
            17.0,
            hq,
            ruin.former_owner as f32,
            ruin.former_owner as f32,
            1.0,
        ]);
    }

    // Active duels at the target flag (kind = 18.0): variant = attacker, dir = defender.
    for duel in &world.military.duels {
        if duel.resolved || duel.flag_node.x >= w || duel.flag_node.y >= h {
            continue;
        }
        let idx = duel.flag_node.index(w);
        let pos = node_world_pos(duel.flag_node.x, duel.flag_node.y, world.heights[idx]);
        out.extend_from_slice(&[
            pos.0,
            pos.1,
            18.0,
            duel.attacker as f32,
            duel.defender as f32,
            0.0,
            1.0,
        ]);
    }

    // Ballistic catapult projectiles (kind = 19.0) with sub-tick interpolation.
    for shot in &world.military.shots {
        let p0 = node_world_pos(shot.from.x, shot.from.y, world.heights[shot.from.index(w)]);
        let p1 = node_world_pos(shot.to.x, shot.to.y, world.heights[shot.to.index(w)]);
        let elapsed = (shot.total_ticks.saturating_sub(shot.ticks_left)) as f32 + a;
        let t = (elapsed / shot.total_ticks.max(1) as f32).clamp(0.0, 1.0);
        let ix = p0.0 + (p1.0 - p0.0) * t;
        let arc = (t * std::f32::consts::PI).sin() * 42.0;
        let iy = p0.1 + (p1.1 - p0.1) * t - arc;
        out.extend_from_slice(&[ix, iy, 19.0, shot.owner as f32, 0.0, shot.owner as f32, 1.0]);
    }

    out
}

fn push_road_agent_instance(
    out: &mut Vec<f32>,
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

    let kind_id = match agent.kind {
        RoadAgentKind::Carrier => 8.0,
        RoadAgentKind::PackDonkey => 9.0,
        RoadAgentKind::Rowboat => 10.0,
    };
    let carried_variant = match &agent.task {
        RoadAgentTask::Carrying { ware, .. } => (ware.ware as u8 as f32) + 1.0,
        _ => 0.0,
    };

    out.extend_from_slice(&[
        ix,
        iy,
        kind_id,
        carried_variant,
        agent.facing as u8 as f32,
        owner as f32,
        1.0,
    ]);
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
}
