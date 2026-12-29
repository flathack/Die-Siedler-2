//! Deterministic Settlers II simulation engine (`s2-sim`).

pub mod building;
pub mod economy;
pub mod hash;
pub mod hex;
pub mod logistics;
pub mod maritime;
pub mod military;
pub mod modes;
pub mod nation;
pub mod outdoor;
pub mod rng;
pub mod sites;
pub mod ware;
pub mod wares;
pub mod world;

pub use building::{
    BUILDING_KIND_COUNT, BuildCost, BuildingCategory, BuildingKind, MineFoodPreference,
    PlacementClass, RecipeDef, ShipyardMode,
};
pub use economy::{
    Building, Cargo, DEFAULT_TOOL_PRIORITY, Economy, PlayerEconomy, Storage, TransportJob,
};
pub use hash::CanonicalHasher;
pub use hex::{HexDir, HexNode, step_clamped, step_toroidal};
pub use logistics::{
    DONKEY_UPGRADE_DELIVERIES, FlagNode, InTransitWare, LogisticsNetwork, MAX_FLAG_SLOTS,
    RoadAgent, RoadAgentKind, RoadAgentTask, RoadKind, RoadSegment, RoadSlope, WareDestination,
    build_road_auto, build_road_steps, compute_next_hop_road, demolish_flag, demolish_road,
    place_flag_entity, road_edge_slopes, spawn_ware_at_flag, step_logistics_tick,
};
pub use maritime::{
    Expedition, ExpeditionCommand, ExpeditionState, HARBOR_COLONY_BOARDS, HARBOR_COLONY_GRANITE,
    MaritimeCargo, MaritimeState, MaritimeStats, ROWBOAT_CAPACITY, SHIP_SPEED_PERMILLE,
    SHIP_TRANSPORT_CAPACITY, Ship, ShipKind, ShipPurpose, command_expedition, find_sea_route,
    harbor_sea_node, is_sea_node, start_expedition, step_maritime_tick,
};
pub use military::{
    CATAPULT_HIT_PERCENT, CATAPULT_RANGE_EDGES, CatapultShot, DUEL_EXCHANGE_TICKS, Duel,
    DuelOutcome, MAX_SOLDIER_RANK, MilitarySliders, MilitaryState, MilitaryStats, PlayerView,
    RUIN_SMOKE_TICKS, RememberedBuilding, Ruin, SOLDIER_RANKS_DE, VisibilityLevel, fire_catapult,
    launch_attack, launch_duel_with_pools, recompute_territory, step_military_tick,
};
pub use modes::{
    AllianceTable, CampaignKind, CampaignProgress, EditorBrush, FreePlayState, GameArchive,
    GameSpeed, MAX_PLAYERS, MatchConfig, MissionDef, NATIONS, Objective, PlayerSlot,
    ROMAN_MISSIONS, ReplayEvent, ReplayLog, StartValidation, VictoryCondition, WORLD_MISSIONS,
    apply_editor_brush, export_world_wld, import_world_wld, objective_met, start_campaign_mission,
    validate_start, world_to_wld_map,
};
pub use nation::NationPalette;
pub use outdoor::{
    AGENT_SPEED_PERMILLE, AgentState, DepositSize, FALLING_TREE_TICKS, FIELD_STAGE_TICKS,
    FallingTree, GEOLOGIST_WORK_TICKS, GrainField, OUTDOOR_ROLE_COUNT, OutdoorAgent, OutdoorRole,
    OutdoorState, OutdoorStats, PLANIERER_WORK_TICKS, ResourceSign, SCOUT_REVEAL_RADIUS,
    SignResource, interpolated_agent_world_pos, level_site_step, plant_sapling,
    populate_outdoor_demo, step_outdoor_tick,
};
pub use rng::DeterministicRng;
pub use sites::{
    BuildingSite, TerrainSiteClass, can_host_flag, evaluate_site, incident_triangles,
    recompute_all_sites,
};
pub use ware::{PROFESSION_COUNT, Profession, StorageItem, TOOL_COUNT, Tool, WARE_COUNT, Ware};
pub use wares::{TransportPriorityConfig, WarePriorityGroup, WareType};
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
