//! GPU terrain mesh generator (Gouraud-shaded Up/Down triangle grid), camera math,
//! 3D height ray picking, and sub-tick entity interpolation.

use s2_sim::{
    BiomeKind, BuildingSite, HexDir, HexNode, RoadAgent, RoadAgentKind, RoadAgentTask, RoadKind,
    SimWorld, step_toroidal,
};
use serde::{Deserialize, Serialize};

pub const TILE_WIDTH: f32 = 56.0;
pub const TILE_HEIGHT: f32 = 28.0;
pub const ELEVATION_PX: f32 = 5.5;

/// Number of `f32` attributes per terrain vertex:
/// `[x, y, r, g, b, shade, biome_id, water_factor, u, v]`
pub const TERRAIN_VERTEX_FLOATS: usize = 10;

/// Number of `f32` attributes per entity sprite instance:
/// `[x, y, kind_id, variant_id, dir_id, nation_or_player, scale]`
pub const ENTITY_INSTANCE_FLOATS: usize = 7;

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

/// Compute 2D projected world position of a hex vertex `(x, y)` with its 3D height displacement.
#[inline]
pub fn node_world_pos(x: u16, y: u16, elevation: u8) -> (f32, f32) {
    let row_shift = if (y & 1) != 0 { 0.5 * TILE_WIDTH } else { 0.0 };
    let wx = (x as f32) * TILE_WIDTH + row_shift;
    let wy = (y as f32) * TILE_HEIGHT - (elevation as f32) * ELEVATION_PX;
    (wx, wy)
}

/// Compute authentic Settlers II Gouraud vertex shade (`0.42 .. 1.38`) from West/East/NW/SE slopes.
#[inline]
pub fn compute_gouraud_shade(world: &SimWorld, node: HexNode) -> f32 {
    let w = world.width;
    let h = world.height;
    let h_c = world.heights[node.index(w)] as f32;
    let h_w = world.heights[step_toroidal(node, HexDir::West, w, h).index(w)] as f32;
    let h_nw = world.heights[step_toroidal(node, HexDir::NorthWest, w, h).index(w)] as f32;
    let h_e = world.heights[step_toroidal(node, HexDir::East, w, h).index(w)] as f32;
    let h_se = world.heights[step_toroidal(node, HexDir::SouthEast, w, h).index(w)] as f32;

    let slope = (h_c - h_e) * 0.055 + (h_w - h_c) * 0.045 + (h_nw - h_se) * 0.035;
    (1.0 + slope).clamp(0.42, 1.38)
}

#[inline]
pub fn biome_rgb(biome: BiomeKind) -> (f32, f32, f32) {
    match biome {
        BiomeKind::DeepWater => (0.08, 0.29, 0.56),
        BiomeKind::ShallowWater => (0.15, 0.45, 0.70),
        BiomeKind::SandBeach => (0.82, 0.74, 0.50),
        BiomeKind::Meadow => (0.30, 0.58, 0.22),
        BiomeKind::FlowerMeadow => (0.37, 0.64, 0.25),
        BiomeKind::Steppe => (0.55, 0.59, 0.28),
        BiomeKind::MountainMeadow => (0.46, 0.50, 0.34),
        BiomeKind::MountainRock => (0.50, 0.48, 0.45),
        BiomeKind::SnowPeak => (0.91, 0.94, 0.97),
        BiomeKind::Swamp => (0.24, 0.39, 0.25),
        BiomeKind::Lava => (0.84, 0.26, 0.09),
    }
}

/// Builds the complete Gouraud-shaded Up/Down triangle mesh for WebGL2/WebGPU rendering.
pub fn build_terrain_mesh(world: &SimWorld) -> Vec<f32> {
    let w = world.width;
    let h = world.height;
    if w < 2 || h < 2 {
        return Vec::new();
    }

    let total = (w as usize) * (h as usize);
    let mut shades = vec![1.0f32; total];
    for y in 0..h {
        for x in 0..w {
            let n = HexNode::new(x, y);
            shades[n.index(w)] = compute_gouraud_shade(world, n);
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

            let b_up = world.tri_up[idx_a];
            let c_up = biome_rgb(b_up);
            let w_up = if b_up.is_water() { 1.0 } else { 0.0 };
            push_vertex(
                &mut out,
                pa,
                c_up,
                shades[idx_a],
                b_up as u8 as f32,
                w_up,
                (0.5, 0.0),
            );
            push_vertex(
                &mut out,
                psw,
                c_up,
                shades[idx_sw],
                b_up as u8 as f32,
                w_up,
                (0.0, 1.0),
            );
            push_vertex(
                &mut out,
                pse,
                c_up,
                shades[idx_se],
                b_up as u8 as f32,
                w_up,
                (1.0, 1.0),
            );

            let b_dn = world.tri_down[idx_a];
            let c_dn = biome_rgb(b_dn);
            let w_dn = if b_dn.is_water() { 1.0 } else { 0.0 };
            push_vertex(
                &mut out,
                pa,
                c_dn,
                shades[idx_a],
                b_dn as u8 as f32,
                w_dn,
                (0.0, 0.0),
            );
            push_vertex(
                &mut out,
                pse,
                c_dn,
                shades[idx_se],
                b_dn as u8 as f32,
                w_dn,
                (0.5, 1.0),
            );
            push_vertex(
                &mut out,
                pe,
                c_dn,
                shades[idx_e],
                b_dn as u8 as f32,
                w_dn,
                (1.0, 0.0),
            );
        }
    }

    out
}

#[inline]
fn push_vertex(
    out: &mut Vec<f32>,
    pos: (f32, f32),
    rgb: (f32, f32, f32),
    shade: f32,
    biome_id: f32,
    water: f32,
    uv: (f32, f32),
) {
    out.extend_from_slice(&[
        pos.0, pos.1, rgb.0, rgb.1, rgb.2, shade, biome_id, water, uv.0, uv.1,
    ]);
}

/// Builds 3D terrain-hugging road, donkey-road, and waterway ribbons along hex edges.
pub fn build_road_mesh(world: &SimWorld) -> Vec<f32> {
    let w = world.width;
    let mut out = Vec::with_capacity(world.logistics.roads.len() * 18 * TERRAIN_VERTEX_FLOATS);

    for road in world.logistics.roads.values() {
        let (rgb, half_width) = match road.kind {
            RoadKind::Normal => ((0.64, 0.50, 0.32), 4.2f32),
            RoadKind::DonkeyRoad => ((0.76, 0.72, 0.64), 6.2f32),
            RoadKind::Waterway => ((0.38, 0.72, 0.88), 3.4f32),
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
            push_vertex(&mut out, v0, rgb, shade, 20.0, water_flag, (0.2, 0.2));
            push_vertex(
                &mut out,
                v1,
                rgb,
                shade * 0.92,
                20.0,
                water_flag,
                (0.8, 0.2),
            );
            push_vertex(&mut out, v2, rgb, shade, 20.0, water_flag, (0.2, 0.8));

            push_vertex(&mut out, v2, rgb, shade, 20.0, water_flag, (0.2, 0.8));
            push_vertex(
                &mut out,
                v1,
                rgb,
                shade * 0.92,
                20.0,
                water_flag,
                (0.8, 0.2),
            );
            push_vertex(
                &mut out,
                v3,
                rgb,
                shade * 0.92,
                20.0,
                water_flag,
                (0.8, 0.8),
            );
        }
    }

    out
}

/// Builds sub-tick interpolated sprite instances (`alpha` in `0.0..=1.0`) for trees, granite,
/// optional building-site overlay icons, flags, HQs, and critters.
pub fn build_entity_instances(world: &SimWorld, alpha: f32, show_building_sites: bool) -> Vec<f32> {
    let a = alpha.clamp(0.0, 1.0);
    let w = world.width;
    let h = world.height;
    let mut out = Vec::new();

    // 0. Optional building-site overlay icons rendered directly above ground vertices (kind = 6.0)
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

    // 1. Trees (kind = 1.0), Flags (kind = 2.0), and Granite Boulders (kind = 5.0)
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

    // 3. Headquarters (kind = 3.0)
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

    // 4. Moving critters with smooth sub-tick `alpha` interpolation along 3D height edges (kind = 4.0)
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

    // 5. Physical wares stacked around Flag bases (up to 8 slots, kind = 7.0)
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

    // 6. Sub-tick interpolated Carriers (kind=8), Pack Donkeys (kind=9), and Rowboats (kind=10)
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

/// Exact 3D height-aware picking: finds the hex vertex closest to `(world_x, world_y)` accounting for vertex elevation.
pub fn pick_nearest_node(world: &SimWorld, world_x: f32, world_y: f32) -> HexNode {
    let approx_y = ((world_y / TILE_HEIGHT).round() as i32).clamp(0, world.height as i32 - 1);
    let approx_x = ((world_x / TILE_WIDTH).round() as i32).clamp(0, world.width as i32 - 1);

    let mut best_node = HexNode::new(approx_x as u16, approx_y as u16);
    let mut best_d2 = f32::MAX;

    for dy in -6..=8 {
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
    fn builds_non_empty_gouraud_terrain_mesh_and_picks_elevated_nodes() {
        let world = SimWorld::generate_standalone_island(48, 48, 99);
        let mesh = build_terrain_mesh(&world);
        assert!(mesh.len() > 10_000);
        assert!(mesh.len().is_multiple_of(6 * TERRAIN_VERTEX_FLOATS));

        let without_sites = build_entity_instances(&world, 0.5, false);
        let with_sites = build_entity_instances(&world, 0.5, true);
        assert!(
            with_sites.len() > without_sites.len(),
            "enabling building-site overlay must emit additional site instances"
        );

        let target = HexNode::new(24, 24);
        let (wx, wy) = node_world_pos(target.x, target.y, world.heights[target.index(world.width)]);
        let picked = pick_nearest_node(&world, wx + 2.0, wy - 1.5);
        assert_eq!(picked, target);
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
}
