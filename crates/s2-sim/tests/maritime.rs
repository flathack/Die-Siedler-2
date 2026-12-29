//! Integration tests for issue #67: coastal harbors, shipyard production,
//! automatic overseas trade routing and the full expedition colony cycle.

use s2_sim::{
    BiomeKind, BuildingKind, Economy, ExpeditionCommand, ExpeditionState, GOLDEN_10K_STATE_HASH,
    HexDir, HexNode, LogisticsNetwork, MaritimeState, Nation, Profession, SHIP_TRANSPORT_CAPACITY,
    ShipKind, ShipPurpose, SimWorld, Ware, command_expedition, find_sea_route, harbor_sea_node,
    run_10k_determinism_benchmark, start_expedition,
};

const W: u16 = 48;
const H: u16 = 32;

fn clear_world(seed: u64) -> SimWorld {
    let mut world = SimWorld::generate_standalone_island(W, H, seed);
    world.heights.fill(0);
    world.tri_up.fill(BiomeKind::ShallowWater);
    world.tri_down.fill(BiomeKind::ShallowWater);
    world.flags.fill(false);
    world.tree_age.fill(0);
    world.granite.fill(0);
    world.harbor_spots.fill(false);
    world.hq_nodes.clear();
    world.logistics = LogisticsNetwork::new();
    world.economy = Economy::new();
    world.maritime = MaritimeState::new_for_world(W, H);
    world
}

fn make_land(world: &mut SimWorld, x0: u16, x1: u16, y0: u16, y1: u16) {
    let w = world.width;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let idx = HexNode::new(x, y).index(w);
            world.heights[idx] = 6;
            world.tri_up[idx] = BiomeKind::Meadow;
            world.tri_down[idx] = BiomeKind::Meadow;
        }
    }
}

fn two_island_world() -> (SimWorld, u8, u32, u32) {
    let mut world = clear_world(4242);
    // Island A around (8,16), Island B around (40,16), water everywhere between.
    make_land(&mut world, 4, 8, 13, 19);
    make_land(&mut world, 40, 44, 13, 19);
    world.harbor_spots[HexNode::new(8, 16).index(W)] = true;
    world.harbor_spots[HexNode::new(40, 16).index(W)] = true;
    let p = world.economy.add_player(Nation::Romans);
    let harbor_a =
        world
            .economy
            .spawn_building(p, BuildingKind::Harbor, HexNode::new(8, 16), true, None);
    let harbor_b =
        world
            .economy
            .spawn_building(p, BuildingKind::Harbor, HexNode::new(40, 16), true, None);
    (world, p, harbor_a, harbor_b)
}

fn step(world: &mut SimWorld, ticks: u32) {
    for _ in 0..ticks {
        world.step_tick();
    }
}

#[test]
fn shipyard_builds_rowboats_and_transport_ships_and_launches_them_into_fleet() {
    let mut world = clear_world(11);
    make_land(&mut world, 4, 8, 13, 19);
    world.harbor_spots[HexNode::new(8, 16).index(W)] = true;
    let p = world.economy.add_player(Nation::Romans);
    let harbor =
        world
            .economy
            .spawn_building(p, BuildingKind::Harbor, HexNode::new(8, 16), true, None);
    let shipyard = world.economy.spawn_building(
        p,
        BuildingKind::Shipyard,
        HexNode::new(6, 14),
        true,
        Some(Profession::Shipwright),
    );
    world.economy.grant_ware(harbor, Ware::Boards, 60);
    let sea_a = harbor_sea_node(&world, HexNode::new(8, 16)).expect("harbor sea access");
    assert!(sea_a.x > 8 || sea_a.y != 16);

    // Default shipyard mode builds rowboats.
    step(&mut world, 2600);
    assert!(
        world.maritime.stats.rowboats_built >= 1,
        "shipyard must launch rowboats, ships={:?}",
        world
            .maritime
            .ships
            .iter()
            .map(|s| s.kind)
            .collect::<Vec<_>>()
    );
    assert!(
        world
            .maritime
            .ships
            .iter()
            .any(|s| s.kind == ShipKind::Rowboat)
    );

    // Switch shipyard production to large transport ships.
    assert!(
        world
            .economy
            .set_shipyard_mode(shipyard, s2_sim::ShipyardMode::TransportShips)
    );
    world.economy.grant_ware(harbor, Ware::Boards, 60);
    step(&mut world, 5200);
    assert!(
        world
            .maritime
            .ships
            .iter()
            .any(|s| s.kind == ShipKind::TransportShip),
        "shipyard must launch transport ships after switching mode"
    );
    assert!(world.maritime.stats.ships_built >= 2);
    assert!(world.maritime.ships.iter().all(|s| s.owner == p));
    assert!(
        world
            .maritime
            .ships
            .iter()
            .any(|s| s.docked_harbor == Some(harbor))
    );
}

#[test]
fn automatic_overseas_trade_routes_wares_and_professions_between_island_harbors() {
    let (mut world, p, harbor_a, harbor_b) = two_island_world();
    let sea_a = harbor_sea_node(&world, HexNode::new(8, 16)).unwrap();
    let sea_b = harbor_sea_node(&world, HexNode::new(40, 16)).unwrap();
    let route = find_sea_route(&world, sea_a, sea_b).expect("sea route between islands");
    assert!(route.len() > 10);
    assert!(route.iter().all(|&n| world.heights[n.index(W)] <= 1));

    world.economy.grant_ware(harbor_a, Ware::Boards, 10);
    world
        .economy
        .grant_profession(harbor_a, Profession::Miller, 1);
    let ship_id = world
        .maritime
        .add_ship(p, ShipKind::TransportShip, sea_a, Some(harbor_a));
    assert!(ship_id > 0);

    // First dispatch starts automatically on the first tick.
    step(&mut world, 2);
    assert!(
        world
            .maritime
            .ships
            .iter()
            .any(|s| matches!(s.purpose, ShipPurpose::Trade { .. })),
        "trade ship must leave the harbor automatically"
    );
    step(&mut world, 2400);

    let boards_b = world.economy.storage_ware(harbor_b, Ware::Boards);
    let boards_a = world.economy.storage_ware(harbor_a, Ware::Boards);
    let miller_b = world
        .economy
        .storage_profession(harbor_b, Profession::Miller);
    let miller_a = world.economy.storage_ware(harbor_a, Ware::Boards); // sanity
    let _ = miller_a;
    assert!(
        boards_b > 0,
        "destination harbor must receive boards by ship"
    );
    assert_eq!(
        boards_a + boards_b,
        10,
        "wares conserved during sea transport"
    );
    assert!(boards_b >= boards_a);
    assert_eq!(
        world
            .economy
            .storage_profession(harbor_b, Profession::Miller),
        1,
        "workers are routed by sea too"
    );
    assert_eq!(
        world
            .economy
            .storage_profession(harbor_a, Profession::Miller),
        0
    );
    assert!(miller_b >= 1);
    assert!(world.maritime.stats.trade_voyages >= 2);
    assert!(world.maritime.stats.wares_delivered >= 1);
    assert!(world.maritime.stats.professions_delivered >= 1);
    let ship = world.maritime.ship(ship_id).unwrap();
    assert_eq!(ship.owner, p);
    assert!(ship.docked_harbor == Some(harbor_a) || ship.docked_harbor == Some(harbor_b));
}

#[test]
fn full_expedition_cycle_founds_a_functioning_colony_with_territory() {
    let (mut world, p, harbor_a, harbor_b) = two_island_world();
    world.economy.buildings.retain(|b| b.id != harbor_b);
    let sea_a = harbor_sea_node(&world, HexNode::new(8, 16)).unwrap();
    // Destination island B has an unclaimed harbor spot.
    let colony_spot = HexNode::new(40, 16);
    world.economy.grant_ware(harbor_a, Ware::Boards, 4);
    world.economy.grant_ware(harbor_a, Ware::Granite, 6);
    world
        .economy
        .grant_profession(harbor_a, Profession::Builder, 1);
    world
        .maritime
        .add_ship(p, ShipKind::TransportShip, sea_a, Some(harbor_a));

    let exp_id = start_expedition(&mut world, harbor_a).expect("expedition starts");
    step(&mut world, 60);
    let exp = world.maritime.expedition(exp_id).unwrap();
    assert_eq!(
        exp.state,
        ExpeditionState::Ready,
        "expedition collects and embarks"
    );
    assert!(exp.ship_id.is_some());
    assert!(exp.boards == 4 && exp.granite == 6 && exp.builder);
    // Supplies were consumed from the harbor warehouse into the ship.
    assert_eq!(world.economy.storage_ware(harbor_a, Ware::Boards), 0);
    assert_eq!(world.economy.storage_ware(harbor_a, Ware::Granite), 0);
    assert_eq!(
        world
            .economy
            .storage_profession(harbor_a, Profession::Builder),
        0
    );
    let ship_id = exp.ship_id.unwrap();
    let cargo = world.maritime.ship(ship_id).unwrap().cargo.len();
    assert_eq!(cargo, 1 + 4 + 6);
    assert_eq!(SHIP_TRANSPORT_CAPACITY, 12);

    // Free direction choice: sail east across the open sea until adjacent to island B's harbor anchor.
    command_expedition(&mut world, exp_id, ExpeditionCommand::Sail(HexDir::East)).unwrap();
    assert_eq!(
        world.maritime.expedition(exp_id).unwrap().state,
        ExpeditionState::Sailing
    );
    let mut found_adjacent = false;
    for _ in 0..400 {
        world.step_tick();
        let ship_at = world.maritime.ship(ship_id).unwrap().at;
        let adj = HexDir::ALL
            .iter()
            .any(|&d| s2_sim::step_toroidal(ship_at, d, W, H) == colony_spot)
            || ship_at == colony_spot;
        if adj {
            found_adjacent = true;
            break;
        }
    }
    assert!(
        found_adjacent,
        "ship reaches the colony island coast by sailing east"
    );
    command_expedition(&mut world, exp_id, ExpeditionCommand::FoundColony).unwrap();
    let exp = world.maritime.expedition(exp_id).unwrap();
    assert_eq!(exp.state, ExpeditionState::Completed);
    let colony_harbor = exp.colony_harbor_id.expect("colony harbor id");
    let harbor = world
        .economy
        .building(colony_harbor)
        .expect("new harbor exists");
    assert_eq!(harbor.kind, BuildingKind::Harbor);
    assert_eq!(harbor.player, p);
    assert_eq!(harbor.node, colony_spot);
    assert!(harbor.built && harbor.storage.is_some());
    // Immediate territorial sovereignty around the new colony.
    assert_eq!(
        world.territory_owner[colony_spot.index(W)],
        Some(p),
        "founding a colony grants immediate territory ownership"
    );
    assert!(world.border_stones.iter().any(|&b| b));
    // Cargo was consumed and ship is docked at the new harbor for further service.
    let ship = world.maritime.ship(ship_id).unwrap();
    assert!(ship.cargo.is_empty());
    assert_eq!(ship.docked_harbor, Some(colony_harbor));
    assert_eq!(world.maritime.stats.colonies_founded, 1);
    assert!(world.maritime.stats.expeditions_started >= 1);

    // The new colony harbor is functional: a new expedition can start there and trade can route to it.
    world.economy.grant_ware(colony_harbor, Ware::Boards, 8);
    world.economy.grant_ware(colony_harbor, Ware::Granite, 10);
    world
        .economy
        .grant_profession(colony_harbor, Profession::Builder, 1);
    let exp2 = start_expedition(&mut world, colony_harbor).expect("colony expedition starts");
    step(&mut world, 40);
    assert_eq!(
        world.maritime.expedition(exp2).unwrap().state,
        ExpeditionState::Ready
    );
    command_expedition(&mut world, exp2, ExpeditionCommand::Abort).unwrap();
    assert_eq!(
        world.maritime.expedition(exp2).unwrap().state,
        ExpeditionState::Aborted
    );
    // Aborting returns the collected supplies to the colony warehouse.
    assert_eq!(world.economy.storage_ware(colony_harbor, Ware::Boards), 8);
    assert_eq!(world.economy.storage_ware(colony_harbor, Ware::Granite), 10);
    assert_eq!(
        world
            .economy
            .storage_profession(colony_harbor, Profession::Builder),
        1
    );
}

#[test]
fn expedition_sail_then_return_aborts_and_returns_resources_home() {
    let (mut world, p, harbor_a, harbor_b) = two_island_world();
    world.economy.buildings.retain(|b| b.id != harbor_b);
    let sea_a = harbor_sea_node(&world, HexNode::new(8, 16)).unwrap();
    world.economy.grant_ware(harbor_a, Ware::Boards, 4);
    world.economy.grant_ware(harbor_a, Ware::Granite, 6);
    world
        .economy
        .grant_profession(harbor_a, Profession::Builder, 1);
    let ship_id = world
        .maritime
        .add_ship(p, ShipKind::TransportShip, sea_a, Some(harbor_a));
    let exp_id = start_expedition(&mut world, harbor_a).unwrap();
    step(&mut world, 30);
    assert_eq!(
        world.maritime.expedition(exp_id).unwrap().state,
        ExpeditionState::Ready
    );
    // Sail away from harbor, then return via the Return command.
    command_expedition(&mut world, exp_id, ExpeditionCommand::Sail(HexDir::East)).unwrap();
    step(&mut world, 40);
    assert!(world.maritime.ship(ship_id).unwrap().at != sea_a);
    command_expedition(&mut world, exp_id, ExpeditionCommand::Return).unwrap();
    assert_eq!(
        world.maritime.expedition(exp_id).unwrap().state,
        ExpeditionState::Returning
    );
    step(&mut world, 400);
    assert_eq!(
        world.maritime.expedition(exp_id).unwrap().state,
        ExpeditionState::Aborted
    );
    assert!(world.maritime.stats.expeditions_returned >= 1);
    let ship = world.maritime.ship(ship_id).unwrap();
    assert_eq!(ship.docked_harbor, Some(harbor_a));
    assert!(ship.cargo.is_empty());
    // Resources came back to the origin harbor.
    assert_eq!(world.economy.storage_ware(harbor_a, Ware::Boards), 4);
    assert_eq!(world.economy.storage_ware(harbor_a, Ware::Granite), 6);
    assert_eq!(
        world
            .economy
            .storage_profession(harbor_a, Profession::Builder),
        1
    );
}

#[test]
fn default_world_keeps_golden_10k_hash_after_maritime_addition() {
    assert_eq!(run_10k_determinism_benchmark(), GOLDEN_10K_STATE_HASH);
}
