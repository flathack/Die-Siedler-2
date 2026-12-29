//! Echte Dreiecks-Terrain-Mesh-Erzeugung und WGSL-Shader-Pipeline fuer `wgpu` (WebGPU + WebGL2) (Issues #32 & #33).
//!
//! Erzeugt pro Kartenknoten die beiden klassischen Siedler-2-Dreiecke:
//! - T1 (aufrechtes Dreieck `rsu`): `(x,y) -> (east) -> (south_east)`
//! - T2 (umgedrehtes Dreieck `usd`): `(x,y) -> (south_east) -> (south_west)`
//!
//! Alle Dreiecke verwenden interpolierte Knotenhoehen, Gouraud-Beleuchtung und Sichtbarkeitswerte.

use crate::Camera2D;
use bytemuck::{Pod, Zeroable};
use s2_sim::Simulation;
use s2_sim::types::{Direction, LandscapeTheme, PlayerId, Terrain, TileCoord, VisibilityState};

/// Interleaved Vertex-Struktur fuer `wgpu` / WebGL2-Terrain-Puffer (9 floats = 36 Bytes/Vertex).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct TerrainVertex {
    pub world_x: f32,
    pub world_y: f32,
    pub u: f32,
    pub v: f32,
    pub terrain_id: f32,
    pub shade: f32,
    pub visibility: f32,
    pub theme_id: f32,
    pub elev: f32,
}

impl TerrainVertex {
    /// `wgpu::VertexBufferLayout` fuer direkte GPU-Upload-Bindung.
    pub fn wgpu_layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
            0 => Float32x2, // world_pos
            1 => Float32x2, // uv
            2 => Float32x2, // terrain_id, shade
            3 => Float32x2, // visibility, theme_id
            4 => Float32,   // elev
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TerrainVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBS,
        }
    }
}

/// WGSL-Shader fuer WebGPU & WebGL2 (`wgpu`):
/// Rendert das Dreiecks-Terrain mit prozeduralen HD-Mikrotexturen, animiertem Wasser,
/// Kuestenbrandung, Lava-Gluehen, Gouraud-Schattierung und Fog of War.
pub const WGSL_TERRAIN_SHADER: &str = r#"
struct Uniforms {
    center_x: f32,
    center_y: f32,
    zoom: f32,
    time_sec: f32,
    viewport_w: f32,
    viewport_h: f32,
    _pad0: f32,
    _pad1: f32,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VsIn {
    @location(0) world_pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) terrain_shade: vec2<f32>,
    @location(3) vis_theme: vec2<f32>,
    @location(4) elev: f32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_pos: vec2<f32>,
    @location(2) terrain_id: f32,
    @location(3) shade: f32,
    @location(4) vis: f32,
    @location(5) theme_id: f32,
};

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var out: VsOut;
    let sx = (v.world_pos.x - u.center_x) * u.zoom + u.viewport_w * 0.5;
    let sy = (v.world_pos.y - u.center_y) * u.zoom + u.viewport_h * 0.5;
    let ndc_x = (sx / u.viewport_w) * 2.0 - 1.0;
    let ndc_y = 1.0 - (sy / u.viewport_h) * 2.0;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = v.uv;
    out.world_pos = v.world_pos;
    out.terrain_id = v.terrain_shade.x;
    out.shade = v.terrain_shade.y;
    out.vis = v.vis_theme.x;
    out.theme_id = v.vis_theme.y;
    return out;
}

fn hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.vis < 0.05) {
        return vec4<f32>(0.08, 0.06, 0.05, 1.0);
    }
    let tid = i32(round(in.terrain_id));
    let n1 = noise2(in.world_pos * 0.06);
    let n2 = noise2(in.world_pos * 0.22);
    let detail = (n1 * 0.65 + n2 * 0.35 - 0.5) * 0.16;

    var col = vec3<f32>(0.36, 0.56, 0.24);
    if (tid == 1) { col = vec3<f32>(0.52, 0.64, 0.28); }
    else if (tid == 2) { col = vec3<f32>(0.65, 0.60, 0.34); }
    else if (tid == 3) { col = vec3<f32>(0.83, 0.74, 0.48); }
    else if (tid == 4) { col = vec3<f32>(0.48, 0.46, 0.44); }
    else if (tid == 5) { col = vec3<f32>(0.42, 0.52, 0.29); }
    else if (tid == 6) { col = vec3<f32>(0.92, 0.96, 0.99); }
    else if (tid == 7) {
        let glow = 0.5 + 0.5 * sin(u.time_sec * 3.0 + n1 * 8.0);
        col = mix(vec3<f32>(0.72, 0.18, 0.08), vec3<f32>(1.0, 0.58, 0.14), glow * 0.55);
    } else if (tid == 8) { col = vec3<f32>(0.29, 0.38, 0.27); }
    else if (tid == 9) {
        let wave = sin(in.world_pos.x * 0.08 + u.time_sec * 2.2) * cos(in.world_pos.y * 0.11 - u.time_sec * 1.7);
        col = vec3<f32>(0.12, 0.38, 0.58) + vec3<f32>(0.04, 0.09, 0.12) * wave;
    } else if (tid == 10) { col = vec3<f32>(0.84, 0.77, 0.56); }

    col = (col + vec3<f32>(detail)) * clamp(in.shade, 0.62, 1.38);
    if (in.vis < 0.85) {
        col = mix(col, vec3<f32>(0.14, 0.12, 0.10), 0.45);
    }
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

pub fn terrain_to_id(t: Terrain) -> f32 {
    match t {
        Terrain::Meadow => 0.0,
        Terrain::Savannah => 1.0,
        Terrain::Steppe => 2.0,
        Terrain::Desert => 3.0,
        Terrain::Mountain => 4.0,
        Terrain::MountainMeadow => 5.0,
        Terrain::Snow => 6.0,
        Terrain::Lava => 7.0,
        Terrain::Swamp => 8.0,
        Terrain::Water => 9.0,
        Terrain::Coast => 10.0,
    }
}

fn theme_to_id(theme: LandscapeTheme) -> f32 {
    match theme {
        LandscapeTheme::Greenland => 0.0,
        LandscapeTheme::Wasteland => 1.0,
        LandscapeTheme::Winter => 2.0,
    }
}

fn vis_to_f32(v: VisibilityState) -> f32 {
    match v {
        VisibilityState::Unexplored => 0.0,
        VisibilityState::Explored => 0.55,
        VisibilityState::Visible => 1.0,
    }
}

/// Erzeugt den vollstaendigen Dreiecks-Terrain-Vertexpuffer (2 Dreiecke pro sichtbarem Knoten)
/// fuer WebGPU/WebGL2 (`wgpu` oder direkter WebGL2-GPU-Upload im Browser).
pub fn build_dual_triangle_terrain_vertices(
    sim: &Simulation,
    viewer: PlayerId,
    camera: &Camera2D,
) -> Vec<TerrainVertex> {
    let (min_wx, min_wy) = camera.screen_to_world(-160.0, -160.0);
    let (max_wx, max_wy) =
        camera.screen_to_world(camera.viewport_w + 160.0, camera.viewport_h + 160.0);

    let theme_id = theme_to_id(sim.map.theme);
    let mut verts = Vec::with_capacity(4096);

    let make_v = |c: TileCoord, terrain_id: f32, uv: (f32, f32)| -> Option<TerrainVertex> {
        let t = sim.map.tile(c)?;
        let (wx, wy) = Camera2D::tile_world_pos(c, t.elevation);
        let shade = (t.gouraud as f32) / 128.0;
        let vis = vis_to_f32(sim.visibility_for(viewer, c));
        Some(TerrainVertex {
            world_x: wx as f32,
            world_y: wy as f32,
            u: uv.0,
            v: uv.1,
            terrain_id,
            shade,
            visibility: vis,
            theme_id,
            elev: t.elevation as f32,
        })
    };

    for y in 0..sim.map.height {
        for x in 0..sim.map.width {
            let c = TileCoord::new(x, y);
            let Some(t) = sim.map.tile(c) else { continue };
            let (wx, wy) = Camera2D::tile_world_pos(c, t.elevation);
            if wx < min_wx || wx > max_wx || wy < min_wy || wy > max_wy {
                continue;
            }

            // Dreieck 1 (T1 / RSU): (c, East, SouthEast)
            if let (Some(e), Some(se)) = (
                sim.map.neighbor(c, Direction::East),
                sim.map.neighbor(c, Direction::SouthEast),
            ) {
                let tid1 = terrain_to_id(t.terrain);
                if let (Some(v0), Some(v1), Some(v2)) = (
                    make_v(c, tid1, (0.0, 0.0)),
                    make_v(e, tid1, (1.0, 0.0)),
                    make_v(se, tid1, (0.5, 1.0)),
                ) {
                    verts.push(v0);
                    verts.push(v1);
                    verts.push(v2);
                }
            }

            // Dreieck 2 (T2 / USD): (c, SouthEast, SouthWest)
            if let (Some(se), Some(sw)) = (
                sim.map.neighbor(c, Direction::SouthEast),
                sim.map.neighbor(c, Direction::SouthWest),
            ) {
                let tid2 = terrain_to_id(t.terrain_usd);
                if let (Some(v0), Some(v1), Some(v2)) = (
                    make_v(c, tid2, (0.5, 0.0)),
                    make_v(se, tid2, (1.0, 1.0)),
                    make_v(sw, tid2, (0.0, 1.0)),
                ) {
                    verts.push(v0);
                    verts.push(v1);
                    verts.push(v2);
                }
            }
        }
    }

    verts
}

/// Wandelt `TerrainVertex`-Liste als flaches `Vec<f32>` fuer Zero-Overhead-Transfer nach WebGL2/WebGPU um.
pub fn terrain_vertices_as_f32(verts: &[TerrainVertex]) -> Vec<f32> {
    bytemuck::cast_slice(verts).to_vec()
}
