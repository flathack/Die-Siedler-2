//! Deterministic Settlers II simulation engine (`s2-sim`).

pub mod hash;
pub mod hex;
pub mod rng;
pub mod sites;
pub mod world;

pub use hash::CanonicalHasher;
pub use hex::{HexDir, HexNode, step_clamped, step_toroidal};
pub use rng::DeterministicRng;
pub use sites::{
    BuildingSite, TerrainSiteClass, can_host_flag, evaluate_site, incident_triangles,
    recompute_all_sites,
};
pub use world::{
    BiomeKind, Critter, GOLDEN_10K_STATE_HASH, Nation, SIM_TICK_HZ, SIM_TICK_MS, SimCommand,
    SimWorld, run_10k_determinism_benchmark,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_10k_ticks_produces_pinned_golden_hash() {
        let hash_a = run_10k_determinism_benchmark();
        let hash_b = run_10k_determinism_benchmark();
        assert_eq!(hash_a, hash_b, "two consecutive 10k runs must match");
        assert_eq!(
            hash_a, GOLDEN_10K_STATE_HASH,
            "10,000-tick benchmark hash drifted: actual=0x{hash_a:016X}"
        );
    }

    #[test]
    fn state_mutation_changes_canonical_hash() {
        let mut world = SimWorld::generate_standalone_island(48, 48, 42);
        let h0 = world.state_hash64();
        world.step_tick();
        let h1 = world.state_hash64();
        assert_ne!(h0, h1);
    }
}
