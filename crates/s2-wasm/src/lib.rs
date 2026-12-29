//! `wasm-bindgen` browser bridge for Die Siedler II HD Remake.

use js_sys::{Float32Array, Uint16Array};
use s2_ai::AiController;
use s2_render::{
    build_entity_instances, build_terrain_mesh, node_world_pos, pick_nearest_node, Camera2D,
};
use s2_sim::{
    run_10k_determinism_benchmark, HexNode, SimCommand, SimWorld, GOLDEN_10K_STATE_HASH,
    SIM_TICK_MS,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WasmGameEngine {
    world: SimWorld,
    ai: AiController,
    camera: Camera2D,
    terrain_dirty: bool,
    cached_terrain: Vec<f32>,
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
        }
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

    pub fn terrain_vertices(&mut self) -> Float32Array {
        if self.terrain_dirty {
            self.cached_terrain = build_terrain_mesh(&self.world);
            self.terrain_dirty = false;
        }
        Float32Array::from(self.cached_terrain.as_slice())
    }

    pub fn entity_instances(&self, alpha: f32) -> Float32Array {
        let instances = build_entity_instances(&self.world, alpha);
        Float32Array::from(instances.as_slice())
    }

    pub fn pick_screen_node(&self, screen_x: f32, screen_y: f32) -> Uint16Array {
        let (wx, wy) = self.camera.screen_to_world(screen_x, screen_y);
        let node = pick_nearest_node(&self.world, wx, wy);
        let elev = self.world.heights[node.index(self.world.width)] as u16;
        Uint16Array::from([node.x, node.y, elev].as_slice())
    }

    pub fn place_flag(&mut self, player: u8, x: u16, y: u16) {
        self.world.apply_command(SimCommand::PlaceFlag {
            player,
            node: HexNode::new(x, y),
        });
    }

    pub fn flag_count(&self) -> u32 {
        self.world.flags.iter().filter(|&&f| f).count() as u32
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
