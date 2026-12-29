//! Deterministic simulation world and fixed-timestep command loop.

use crate::hash::CanonicalHasher;
use crate::hex::{step_toroidal, HexDir, HexNode};
use crate::rng::DeterministicRng;
use serde::{Deserialize, Serialize};

/// Simulation runs at 20 deterministic ticks per second (50 ms fixed timestep).
pub const SIM_TICK_HZ: u32 = 20;
pub const SIM_TICK_MS: u32 = 1000 / SIM_TICK_HZ;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum BiomeKind {
    DeepWater = 0,
    ShallowWater = 1,
    SandBeach = 2,
    Meadow = 3,
    FlowerMeadow = 4,
    Steppe = 5,
    MountainMeadow = 6,
    MountainRock = 7,
    SnowPeak = 8,
    Swamp = 9,
    Lava = 10,
}

impl BiomeKind {
    pub const fn is_water(self) -> bool {
        matches!(self, BiomeKind::DeepWater | BiomeKind::ShallowWater)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Nation {
    Romans = 0,
    Vikings = 1,
    Nubians = 2,
    Asians = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Critter {
    pub id: u32,
    pub node: HexNode,
    pub target: HexNode,
    pub dir: HexDir,
    /// Fixed-point edge progress in `0..=1000` (eliminates float drift!).
    pub progress_permille: u16,
    pub species: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimCommand {
    PlaceFlag { player: u8, node: HexNode },
    CycleTreeGrowthBoost { node: HexNode },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimWorld {
    pub tick: u64,
    pub width: u16,
    pub height: u16,
    pub rng: DeterministicRng,
    pub heights: Vec<u8>,
    pub tri_up: Vec<BiomeKind>,
    pub tri_down: Vec<BiomeKind>,
    pub tree_age: Vec<u8>,
    pub flags: Vec<bool>,
    pub hq_nodes: Vec<(u8, Nation, HexNode)>,
    pub critters: Vec<Critter>,
}

impl SimWorld {
    /// Generates an authentic standalone HD island world without any external assets.
    pub fn generate_standalone_island(width: u16, height: u16, seed: u64) -> Self {
        let w = width.max(32);
        let h = height.max(32);
        let count = (w as usize) * (h as usize);
        let mut rng = DeterministicRng::new(seed);

        let mut heights = vec![0u8; count];
        let mut tri_up = vec![BiomeKind::DeepWater; count];
        let mut tri_down = vec![BiomeKind::DeepWater; count];
        let mut tree_age = vec![0u8; count];
        let mut flags = vec![false; count];

        let cx = (w as i32) / 2;
        let cy = (h as i32) / 2;
        let max_r2 = ((w.min(h) as i32) * 44 / 100).pow(2).max(1);

        for y in 0..h {
            for x in 0..w {
                let idx = (y as usize) * (w as usize) + (x as usize);
                let dx = (x as i32) - cx;
                let dy = (y as i32) - cy;
                let dist2 = dx * dx + dy * dy;

                // Deterministic integer ridge modulation (zero floating point!)
                let ridge = (((x as i32 * 17 + y as i32 * 31) & 15) - 7) * (max_r2 / 36);
                let eff_d2 = (dist2 + ridge).max(0);

                let elev = if eff_d2 > max_r2 {
                    0u8
                } else {
                    let ratio_permille = ((max_r2 - eff_d2) * 1000 / max_r2) as u32;
                    let base = (ratio_permille * 22 / 1000) as u8;
                    let noise = (rng.next_u32() % 3) as u8;
                    (base + 2 + noise).min(28)
                };
                heights[idx] = elev;

                if elev > 3 && elev < 14 && (rng.next_u32() % 100) < 22 {
                    tree_age[idx] = ((rng.next_u32() % 4) + 1) as u8;
                }
            }
        }

        // Flatten HQ plateau at center-west for Player 0 (Romans) and center-east for Player 1 (Vikings)
        let p0_hq = HexNode::new(w / 3, h / 2);
        let p1_hq = HexNode::new((w * 2) / 3, h / 2);
        for &hq in &[p0_hq, p1_hq] {
            let base_idx = hq.index(w);
            heights[base_idx] = 10;
            tree_age[base_idx] = 0;
            for dir in HexDir::ALL {
                let n = step_toroidal(hq, dir, w, h);
                let n_idx = n.index(w);
                heights[n_idx] = 10;
                tree_age[n_idx] = 0;
            }
            let flag_node = step_toroidal(hq, HexDir::SouthEast, w, h);
            flags[flag_node.index(w)] = true;
        }

        // Assign Up/Down triangle biomes from surrounding vertex elevations
        for y in 0..h {
            for x in 0..w {
                let node = HexNode::new(x, y);
                let idx = node.index(w);
                let sw = step_toroidal(node, HexDir::SouthWest, w, h);
                let se = step_toroidal(node, HexDir::SouthEast, w, h);
                let e = step_toroidal(node, HexDir::East, w, h);

                let avg_up = (heights[idx] as u16
                    + heights[sw.index(w)] as u16
                    + heights[se.index(w)] as u16)
                    / 3;
                let avg_dn = (heights[idx] as u16
                    + heights[se.index(w)] as u16
                    + heights[e.index(w)] as u16)
                    / 3;

                tri_up[idx] = classify_elevation_biome(avg_up as u8, x, y);
                tri_down[idx] = classify_elevation_biome(avg_dn as u8, x.wrapping_add(3), y);
            }
        }

        // Spawn deterministic roaming wild critters across the meadows
        let mut critters = Vec::with_capacity(24);
        let mut next_id = 1u32;
        for y in (4..h - 4).step_by(6) {
            for x in (4..w - 4).step_by(6) {
                let node = HexNode::new(x, y);
                let idx = node.index(w);
                if heights[idx] >= 4 && heights[idx] <= 15 && critters.len() < 24 {
                    let dir = HexDir::ALL[(rng.next_u32() % 6) as usize];
                    let target = step_toroidal(node, dir, w, h);
                    critters.push(Critter {
                        id: next_id,
                        node,
                        target,
                        dir,
                        progress_permille: 0,
                        species: (rng.next_u32() % 3) as u8,
                    });
                    next_id += 1;
                }
            }
        }

        Self {
            tick: 0,
            width: w,
            height: h,
            rng,
            heights,
            tri_up,
            tri_down,
            tree_age,
            flags,
            hq_nodes: vec![(0, Nation::Romans, p0_hq), (1, Nation::Vikings, p1_hq)],
            critters,
        }
    }

    pub fn apply_command(&mut self, cmd: SimCommand) {
        match cmd {
            SimCommand::PlaceFlag { node, .. } => {
                if node.x < self.width && node.y < self.height {
                    let idx = node.index(self.width);
                    if !self.tri_up[idx].is_water() && self.heights[idx] > 1 {
                        self.flags[idx] = true;
                        self.tree_age[idx] = 0;
                    }
                }
            }
            SimCommand::CycleTreeGrowthBoost { node } => {
                if node.x < self.width && node.y < self.height {
                    let idx = node.index(self.width);
                    if self.heights[idx] > 2 {
                        self.tree_age[idx] = (self.tree_age[idx] + 1).min(4);
                    }
                }
            }
        }
    }

    /// Advance simulation by exactly one fixed timestep (`50 ms`).
    pub fn step_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let w = self.width;
        let h = self.height;

        // 1. Update roaming critters with fixed-point sub-tile movement
        for critter in &mut self.critters {
            critter.progress_permille += 65;
            if critter.progress_permille >= 1000 {
                critter.node = critter.target;
                critter.progress_permille -= 1000;
                // Choose next dry land neighbor deterministically
                let base_dir = (self.rng.next_u32() % 6) as usize;
                let mut chosen = (critter.dir.opposite(), critter.node);
                for offset in 0..6 {
                    let dir = HexDir::ALL[(base_dir + offset) % 6];
                    let cand = step_toroidal(critter.node, dir, w, h);
                    if self.heights[cand.index(w)] >= 3 {
                        chosen = (dir, cand);
                        break;
                    }
                }
                critter.dir = chosen.0;
                critter.target = chosen.1;
            }
        }

        // 2. Periodic deterministic tree growth cycle across a sliding scan window
        let total = self.tree_age.len();
        if total > 0 {
            let scan_idx = ((self.tick as usize).wrapping_mul(97)) % total;
            let age = self.tree_age[scan_idx];
            if (1..4).contains(&age) && (self.rng.next_u32() & 3) == 0 {
                self.tree_age[scan_idx] = age + 1;
            }
        }
    }

    pub fn step_ticks(&mut self, count: u32) {
        for _ in 0..count {
            self.step_tick();
        }
    }

    /// Compute canonical endian-invariant 64-bit hash of the complete simulation state.
    pub fn state_hash64(&self) -> u64 {
        let mut h = CanonicalHasher::new();
        h.write_u64(self.tick);
        h.write_u16(self.width);
        h.write_u16(self.height);
        h.write_u64(self.rng.state());
        h.write_bytes(&self.heights);
        for &b in &self.tri_up {
            h.write_u8(b as u8);
        }
        for &b in &self.tri_down {
            h.write_u8(b as u8);
        }
        h.write_bytes(&self.tree_age);
        for &f in &self.flags {
            h.write_bool(f);
        }
        h.write_u32(self.hq_nodes.len() as u32);
        for &(pid, nation, node) in &self.hq_nodes {
            h.write_u8(pid);
            h.write_u8(nation as u8);
            h.write_u16(node.x);
            h.write_u16(node.y);
        }
        h.write_u32(self.critters.len() as u32);
        for c in &self.critters {
            h.write_u32(c.id);
            h.write_u16(c.node.x);
            h.write_u16(c.node.y);
            h.write_u16(c.target.x);
            h.write_u16(c.target.y);
            h.write_u8(c.dir as u8);
            h.write_u16(c.progress_permille);
            h.write_u8(c.species);
        }
        h.finish()
    }
}

fn classify_elevation_biome(elev: u8, x: u16, y: u16) -> BiomeKind {
    match elev {
        0 => BiomeKind::DeepWater,
        1 => BiomeKind::ShallowWater,
        2 => BiomeKind::SandBeach,
        3..=9 => {
            if ((x.wrapping_mul(13) ^ y.wrapping_mul(7)) & 7) == 0 {
                BiomeKind::FlowerMeadow
            } else {
                BiomeKind::Meadow
            }
        }
        10..=13 => BiomeKind::Steppe,
        14..=16 => BiomeKind::MountainMeadow,
        17..=23 => BiomeKind::MountainRock,
        _ => BiomeKind::SnowPeak,
    }
}

/// Runs the canonical 10,000-tick determinism benchmark (with scripted commands at fixed ticks)
/// and returns its 64-bit state hash. Must return the exact same u64 on x86_64 and wasm32!
pub fn run_10k_determinism_benchmark() -> u64 {
    let mut world = SimWorld::generate_standalone_island(64, 64, 0x5345_5454_4C45_5232);
    for t in 0..10_000u32 {
        if t == 100 {
            world.apply_command(SimCommand::PlaceFlag {
                player: 0,
                node: HexNode::new(24, 32),
            });
        } else if t == 2_500 {
            world.apply_command(SimCommand::PlaceFlag {
                player: 0,
                node: HexNode::new(28, 30),
            });
        } else if t == 7_500 {
            world.apply_command(SimCommand::CycleTreeGrowthBoost {
                node: HexNode::new(30, 28),
            });
        }
        world.step_tick();
    }
    world.state_hash64()
}

/// Pinned golden 64-bit state hash for the 10,000-tick benchmark across all target architectures.
pub const GOLDEN_10K_STATE_HASH: u64 = 0xC62A_78F7_2A19_B8D3;
