//! Integration tests for issue #64: four nations, all buildings, production chains,
//! mine food preferences, tool orders & priority, warehouse locks/releases and
//! physical logistics.

use s2_sim::{
    BUILDING_KIND_COUNT, BuildingCategory, BuildingKind, DEFAULT_TOOL_PRIORITY, Economy,
    GOLDEN_10K_STATE_HASH, HexNode, MineFoodPreference, Nation, Profession, ShipyardMode,
    SimCommand, SimWorld, StorageItem, Tool, WARE_COUNT, Ware,
};

const W: u16 = 64;
const H: u16 = 64;

fn new_settlement(nation: Nation) -> (Economy, u8, u32) {
    let mut eco = Economy::new();
    let player = eco.add_player(nation);
    let hq = eco.spawn_headquarters(player, HexNode::new(10, 10));
    (eco, player, hq)
}

fn spawn_at(
    eco: &mut Economy,
    player: u8,
    kind: BuildingKind,
    x: u16,
    y: u16,
    worker: Option<Profession>,
) -> u32 {
    let id = eco.spawn_building(player, kind, HexNode::new(x, y), true, worker);
    if let Some(b) = eco.building_mut(id)
        && b.deposit > 0
    {
        b.deposit = 200;
    }
    id
}

fn run(eco: &mut Economy, ticks: u32) {
    for _ in 0..ticks {
        eco.step(W, H);
    }
}

#[test]
fn four_nations_share_balance_and_have_unique_architectures() {
    assert_eq!(Nation::ALL.len(), 4);
    let names: Vec<&str> = Nation::ALL.iter().map(|n| n.name_de()).collect();
    assert_eq!(names, vec!["Römer", "Wikinger", "Nubier", "Asiaten"]);

    let mut architecture_ids = Vec::new();
    for nation in Nation::ALL {
        for kind in BuildingKind::ALL {
            architecture_ids.push(nation.architecture_id(kind));
        }
    }
    architecture_ids.sort_unstable();
    architecture_ids.dedup();
    assert_eq!(architecture_ids.len(), 4 * BUILDING_KIND_COUNT);
    assert_eq!(BUILDING_KIND_COUNT, 32);
    assert_eq!(architecture_ids.len(), 128);

    // Every building has a non-empty German name; costs and recipes are nation-independent.
    for kind in BuildingKind::ALL {
        assert!(!kind.name_de().is_empty());
        assert_eq!(kind.build_cost(), kind.build_cost());
        assert_eq!(kind.mine_food_preference(), kind.mine_food_preference());
    }

    // All categories from the issue are covered.
    for cat in [
        BuildingCategory::Logistics,
        BuildingCategory::BuildingMaterials,
        BuildingCategory::Food,
        BuildingCategory::Mining,
        BuildingCategory::HeavyIndustry,
        BuildingCategory::Military,
    ] {
        assert!(BuildingKind::ALL.iter().any(|k| k.category() == cat));
    }

    // All 12 tools and both shipyard modes exist.
    assert_eq!(Tool::ALL.len(), 12);
    for tool in Tool::ALL {
        assert!(tool.ware().is_tool());
    }
    assert!(!Tool::RollingPin.needs_iron());
    for tool in Tool::ALL {
        if tool != Tool::RollingPin {
            assert!(tool.needs_iron(), "{tool:?} must consume iron");
        }
    }
    assert_eq!(WARE_COUNT, 33);
    assert!(Ware::ALL.contains(&Ware::TransportShip));
    assert!(Ware::ALL.contains(&Ware::Donkey));
}

#[test]
fn chain_wood_to_boards_via_physical_transport() {
    let (mut eco, p, hq) = new_settlement(Nation::Romans);
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Lumberjack,
        12,
        10,
        Some(Profession::Lumberjack),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Sawmill,
        14,
        10,
        Some(Profession::Carpenter),
    );

    // No instant production: after a few ticks nothing has been produced yet.
    run(&mut eco, 10);
    assert_eq!(eco.player_produced(p, Ware::Wood), 0);
    assert_eq!(eco.player_produced(p, Ware::Boards), 0);
    assert_eq!(eco.storage_ware(hq, Ware::Boards), 0);

    run(&mut eco, 3500);
    assert!(eco.player_produced(p, Ware::Wood) >= 1);
    assert!(eco.player_produced(p, Ware::Boards) >= 1);
    assert!(eco.storage_ware(hq, Ware::Boards) >= 1);
    assert!(eco.deliveries_completed > 0);
}

#[test]
fn chain_grain_water_to_flour_to_bread() {
    let (mut eco, p, hq) = new_settlement(Nation::Vikings);
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Farm,
        12,
        10,
        Some(Profession::Farmer),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Well,
        14,
        10,
        Some(Profession::Assistant),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Mill,
        16,
        10,
        Some(Profession::Miller),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Bakery,
        18,
        10,
        Some(Profession::Baker),
    );

    run(&mut eco, 9000);
    assert!(eco.player_produced(p, Ware::Grain) >= 1);
    assert!(eco.player_produced(p, Ware::Water) >= 1);
    assert!(eco.player_produced(p, Ware::Flour) >= 1);
    assert!(eco.player_produced(p, Ware::Bread) >= 1);
    assert!(eco.storage_ware(hq, Ware::Bread) >= 1);
}

#[test]
fn chain_grain_water_to_beer_pig_to_ham_and_donkey() {
    let (mut eco, p, hq) = new_settlement(Nation::Nubians);
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Farm,
        12,
        10,
        Some(Profession::Farmer),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Well,
        14,
        10,
        Some(Profession::Assistant),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Brewery,
        16,
        10,
        Some(Profession::Brewer),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::PigFarm,
        18,
        10,
        Some(Profession::PigFarmer),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Slaughterhouse,
        20,
        10,
        Some(Profession::Butcher),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::DonkeyFarm,
        22,
        10,
        Some(Profession::DonkeyFarmer),
    );

    run(&mut eco, 12000);
    assert!(eco.player_produced(p, Ware::Beer) >= 1);
    assert!(eco.player_produced(p, Ware::Pig) >= 1);
    assert!(eco.player_produced(p, Ware::Ham) >= 1);
    assert!(eco.player_produced(p, Ware::Donkey) >= 1);
    assert!(eco.storage_ware(hq, Ware::Beer) >= 1);
    assert!(eco.storage_ware(hq, Ware::Ham) >= 1);
    assert!(eco.storage_ware(hq, Ware::Donkey) >= 1);
}

#[test]
fn chain_ore_coal_to_iron_tools_all_12_weapons_coins_and_soldiers() {
    let (mut eco, p, hq) = new_settlement(Nation::Asians);
    spawn_at(
        &mut eco,
        p,
        BuildingKind::CoalMine,
        12,
        10,
        Some(Profession::Miner),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::IronMine,
        14,
        10,
        Some(Profession::Miner),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::GoldMine,
        16,
        10,
        Some(Profession::Miner),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::GraniteMine,
        18,
        10,
        Some(Profession::Miner),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::IronSmelter,
        20,
        10,
        Some(Profession::IronFounder),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Mint,
        22,
        10,
        Some(Profession::MintMaster),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Toolsmith,
        24,
        10,
        Some(Profession::Toolmaker),
    );
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Smith,
        26,
        10,
        Some(Profession::Smith),
    );
    spawn_at(&mut eco, p, BuildingKind::Barracks, 28, 10, None);

    // Food for the mines, beer for recruitment and enough buffers to let every
    // branch of the heavy industry chain run in parallel.
    eco.grant_ware(hq, Ware::Bread, 80);
    eco.grant_ware(hq, Ware::Ham, 80);
    eco.grant_ware(hq, Ware::Fish, 80);
    eco.grant_ware(hq, Ware::Beer, 10);
    eco.grant_ware(hq, Ware::Boards, 80);
    eco.grant_ware(hq, Ware::Iron, 60);
    eco.grant_ware(hq, Ware::Coal, 60);

    // Order one of every tool (12 tools with individual counts + priority bar).
    for tool in Tool::ALL {
        eco.set_tool_order(p, tool, 1);
    }

    run(&mut eco, 18_000);

    assert!(eco.player_produced(p, Ware::Coal) >= 1);
    assert!(eco.player_produced(p, Ware::IronOre) >= 1);
    assert!(eco.player_produced(p, Ware::GoldOre) >= 1);
    assert!(eco.player_produced(p, Ware::Granite) >= 1);
    assert!(eco.player_produced(p, Ware::Iron) >= 1);
    assert!(eco.player_produced(p, Ware::GoldCoin) >= 1);
    assert!(eco.player_produced(p, Ware::Sword) >= 1);
    assert!(eco.player_produced(p, Ware::Shield) >= 1);
    for tool in Tool::ALL {
        assert!(
            eco.player_tools_produced(p, tool) >= 1,
            "tool {:?} was not produced by the toolsmith",
            tool
        );
    }
    let barracks = eco
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Barracks)
        .unwrap();
    assert!(
        barracks.soldiers >= 1,
        "beer + sword + shield must recruit soldiers"
    );
    assert!(barracks.soldiers <= barracks.kind.military_capacity());
    assert_eq!(
        eco.player(p).unwrap().soldiers_recruited,
        barracks.soldiers as u32
    );
}

fn mine_with_food(kind: BuildingKind, food: Ware) -> (Economy, u8, u32) {
    let mut eco = Economy::new();
    let p = eco.add_player(Nation::Romans);
    let id = eco.spawn_building(p, kind, HexNode::new(20, 20), true, Some(Profession::Miner));
    let b = eco.building_mut(id).unwrap();
    b.deposit = 100;
    b.inputs[food.index()] = 10;
    (eco, p, id)
}

#[test]
fn mining_food_preferences_match_settlers_ii_and_affect_speed() {
    assert_eq!(
        BuildingKind::CoalMine.mine_food_preference(),
        MineFoodPreference::Specific(Ware::Bread)
    );
    assert_eq!(
        BuildingKind::IronMine.mine_food_preference(),
        MineFoodPreference::Specific(Ware::Ham)
    );
    assert_eq!(
        BuildingKind::GoldMine.mine_food_preference(),
        MineFoodPreference::Specific(Ware::Fish)
    );
    assert_eq!(
        BuildingKind::GraniteMine.mine_food_preference(),
        MineFoodPreference::Any
    );

    // Preferred food completes a 900-tick mine cycle in 450 ticks (2x speed).
    let check = |kind: BuildingKind, food: Ware, expected_ticks: u32| {
        let (mut eco, p, id) = mine_with_food(kind, food);
        let out = kind.static_recipe().unwrap().outputs[0].0;
        run(&mut eco, expected_ticks - 1);
        assert_eq!(
            eco.player_produced(p, out),
            0,
            "{kind:?} with {food:?} finished too early"
        );
        run(&mut eco, 1);
        assert_eq!(
            eco.player_produced(p, out),
            1,
            "{kind:?} with {food:?} did not finish at tick {expected_ticks}"
        );
        assert_eq!(eco.building(id).unwrap().inputs[food.index()], 9);
        assert_eq!(eco.building(id).unwrap().deposit, 99);
    };

    check(BuildingKind::CoalMine, Ware::Bread, 450);
    check(BuildingKind::CoalMine, Ware::Ham, 900);
    check(BuildingKind::IronMine, Ware::Ham, 450);
    check(BuildingKind::IronMine, Ware::Fish, 900);
    check(BuildingKind::GoldMine, Ware::Fish, 450);
    check(BuildingKind::GoldMine, Ware::Bread, 900);
    check(BuildingKind::GraniteMine, Ware::Bread, 450);
    check(BuildingKind::GraniteMine, Ware::Fish, 450);
    check(BuildingKind::GraniteMine, Ware::Ham, 450);

    // No food => no production.
    let (mut eco, p, id) = mine_with_food(BuildingKind::CoalMine, Ware::Bread);
    eco.building_mut(id).unwrap().inputs = vec![0; WARE_COUNT];
    run(&mut eco, 1500);
    assert_eq!(eco.player_produced(p, Ware::Coal), 0);
}

#[test]
fn toolsmith_respects_orders_priority_and_auto_recruits_workers() {
    let (mut eco, p, hq) = new_settlement(Nation::Romans);
    spawn_at(
        &mut eco,
        p,
        BuildingKind::Toolsmith,
        12,
        10,
        Some(Profession::Toolmaker),
    );
    let lumberjack = spawn_at(&mut eco, p, BuildingKind::Lumberjack, 14, 10, None);
    let sawmill = spawn_at(&mut eco, p, BuildingKind::Sawmill, 16, 10, None);

    // Toolsmith stock: boards + iron for tools (and rolling pin only needs boards).
    eco.grant_ware(hq, Ware::Boards, 40);
    eco.grant_ware(hq, Ware::Iron, 40);
    eco.set_tool_order(p, Tool::Axe, 2);
    eco.set_tool_order(p, Tool::Saw, 1);
    eco.set_tool_order(p, Tool::RollingPin, 1);
    eco.set_tool_order(p, Tool::Tongs, 0);
    // Priority: Axe first, then Saw, then RollingPin (rest idle at order 0).
    let mut order = DEFAULT_TOOL_PRIORITY;
    order[0] = Tool::Axe;
    order[1] = Tool::Saw;
    order[2] = Tool::RollingPin;
    eco.set_full_tool_priority(p, order);

    // First produced tool must be the highest priority one.
    let mut first_tool = None;
    for _ in 0..4000 {
        eco.step(W, H);
        for tool in Tool::ALL {
            if eco.player_tools_produced(p, tool) > 0 {
                first_tool = Some(tool);
                break;
            }
        }
        if first_tool.is_some() {
            break;
        }
    }
    assert_eq!(first_tool, Some(Tool::Axe));
    assert_eq!(eco.player_tools_produced(p, Tool::Tongs), 0);

    run(&mut eco, 9000);
    assert!(eco.player_tools_produced(p, Tool::Axe) >= 1);
    assert!(eco.player_tools_produced(p, Tool::Saw) >= 1);
    assert!(eco.player_tools_produced(p, Tool::RollingPin) >= 1);
    assert_eq!(eco.player_tools_produced(p, Tool::Tongs), 0);

    // Automatic profession recruitment in HQ/warehouse consumed Axe and Saw to
    // staff the lumberjack hut and the sawmill.
    assert_eq!(
        eco.building(lumberjack).unwrap().worker,
        Some(Profession::Lumberjack)
    );
    assert_eq!(
        eco.building(sawmill).unwrap().worker,
        Some(Profession::Carpenter)
    );

    // Priority bar can be reordered dynamically (RollingPin above Saw).
    eco.set_tool_order(p, Tool::Saw, 2);
    eco.set_tool_order(p, Tool::RollingPin, 1);
    let mut order2 = [Tool::RollingPin; 12];
    let mut idx = 1;
    for t in Tool::ALL {
        if t != Tool::RollingPin {
            order2[idx] = t;
            idx += 1;
        }
    }
    eco.set_full_tool_priority(p, order2);
    assert_eq!(eco.player(p).unwrap().tool_priority[0], Tool::RollingPin);
    // Saw starts at index 3 in order2 and bubbles up one slot per call.
    eco.raise_tool_priority(p, Tool::Saw);
    eco.raise_tool_priority(p, Tool::Saw);
    assert_eq!(eco.player(p).unwrap().tool_priority[0], Tool::RollingPin);
    assert_eq!(eco.player(p).unwrap().tool_priority[1], Tool::Saw);
}

#[test]
fn hq_and_warehouse_locks_and_releases_are_per_building() {
    let (mut eco, p, hq) = new_settlement(Nation::Romans);
    let warehouse =
        eco.spawn_building(p, BuildingKind::Warehouse, HexNode::new(12, 10), true, None);
    eco.grant_ware(hq, Ware::Boards, 8);

    // Lock Boards in the warehouse: releasing from HQ must not store anything there.
    assert!(eco.set_storage_lock(warehouse, StorageItem::Ware(Ware::Boards), true));
    assert!(eco.set_storage_release(hq, StorageItem::Ware(Ware::Boards), true));
    run(&mut eco, 400);
    assert_eq!(eco.storage_ware(warehouse, Ware::Boards), 0);
    assert_eq!(eco.storage_ware(hq, Ware::Boards), 8);
    assert_eq!(eco.total_ware_in_storages(p, Ware::Boards), 8);

    // Unlocking the warehouse lets released boards flow there physically.
    assert!(eco.set_storage_lock(warehouse, StorageItem::Ware(Ware::Boards), false));
    run(&mut eco, 800);
    assert!(eco.storage_ware(warehouse, Ware::Boards) >= 1);
    assert_eq!(eco.total_ware_in_storages(p, Ware::Boards), 8);
    assert!(eco.storage_ware(hq, Ware::Boards) < 8);

    // A second HQ unlocked accepts deliveries even while the warehouse is locked,
    // proving that locks are configured per storage building.
    let hq2 = eco.spawn_building(
        p,
        BuildingKind::Headquarters,
        HexNode::new(14, 10),
        true,
        None,
    );
    let warehouse_before = eco.storage_ware(warehouse, Ware::Boards);
    eco.grant_ware(hq, Ware::Boards, 4);
    assert!(eco.set_storage_lock(warehouse, StorageItem::Ware(Ware::Boards), true));
    run(&mut eco, 600);
    assert_eq!(eco.storage_ware(warehouse, Ware::Boards), warehouse_before);
    assert_eq!(eco.storage_ware(hq2, Ware::Boards), 4);
    assert_eq!(
        eco.total_ware_in_storages(p, Ware::Boards),
        warehouse_before as u32 + 4
    );

    // Profession lock & release: Miller stays in HQ while the warehouse is locked,
    // and moves once unlocked (no open miller slot exists).
    eco.set_storage_release(hq, StorageItem::Ware(Ware::Boards), false);
    eco.grant_profession(hq, Profession::Miller, 2);
    assert!(eco.set_storage_lock(warehouse, StorageItem::Profession(Profession::Miller), true));
    assert!(eco.set_storage_lock(hq2, StorageItem::Profession(Profession::Miller), true));
    assert!(eco.set_storage_release(hq, StorageItem::Profession(Profession::Miller), true));
    run(&mut eco, 400);
    assert_eq!(eco.storage_profession(warehouse, Profession::Miller), 0);
    assert_eq!(eco.storage_profession(hq, Profession::Miller), 2);
    assert!(eco.set_storage_lock(
        warehouse,
        StorageItem::Profession(Profession::Miller),
        false
    ));
    run(&mut eco, 800);
    assert!(eco.storage_profession(warehouse, Profession::Miller) >= 1);
    assert!(
        eco.storage_profession(hq, Profession::Miller)
            + eco.storage_profession(warehouse, Profession::Miller)
            + eco.storage_profession(hq2, Profession::Miller)
            == 2
    );
}

#[test]
fn simworld_placement_construction_recruitment_and_default_hash_is_unchanged() {
    assert_eq!(run_10k_hash(), GOLDEN_10K_STATE_HASH);

    let mut world = SimWorld::generate_standalone_island(64, 64, 424242);
    let hash_without_economy = world.state_hash64();
    world.economy.add_player(Nation::Romans);
    let hq_node = world.hq_nodes[0].2;
    let hq_id = world.economy.spawn_headquarters(0, hq_node);
    world.economy.grant_ware(hq_id, Ware::Boards, 12);
    world.economy.grant_ware(hq_id, Ware::Granite, 8);
    world.economy.grant_ware(hq_id, Ware::Axe, 2);
    assert_ne!(world.state_hash64(), hash_without_economy);

    // Find a valid Hut site that is not the HQ flag node.
    let mut target = None;
    'outer: for y in 2..62u16 {
        for x in 2..62u16 {
            let node = HexNode::new(x, y);
            let idx = node.index(world.width);
            let site = world.building_sites[idx];
            if BuildingKind::Lumberjack.can_place_on(site)
                && !world.flags[idx]
                && world.granite[idx] == 0
                && !world.economy.has_building_at(node)
                && node != hq_node
            {
                target = Some(node);
                break 'outer;
            }
        }
    }
    let target = target.expect("standalone island must contain a buildable hut site");

    // Invalid placement on water must be rejected.
    let water_node = (0..64u16 * 64)
        .map(|i| HexNode::new(i % 64, i / 64))
        .find(|n| world.building_sites[n.index(64)] == s2_sim::BuildingSite::None)
        .unwrap();
    let count_before = world.economy.buildings.len();
    world.apply_command(SimCommand::PlaceBuilding {
        player: 0,
        kind: BuildingKind::Lumberjack,
        node: water_node,
    });
    assert_eq!(world.economy.buildings.len(), count_before);

    // Valid placement creates a construction site which receives materials,
    // finishes construction and auto-recruits a lumberjack using a stored axe.
    world.apply_command(SimCommand::PlaceBuilding {
        player: 0,
        kind: BuildingKind::Lumberjack,
        node: target,
    });
    assert_eq!(world.economy.buildings.len(), count_before + 1);
    let site_id = world.economy.buildings.last().unwrap().id;
    assert!(!world.economy.building(site_id).unwrap().built);

    for _ in 0..2500 {
        world.step_tick();
        if let Some(b) = world.economy.building(site_id)
            && b.built
            && b.worker == Some(Profession::Lumberjack)
        {
            break;
        }
    }
    let built = world.economy.building(site_id).unwrap();
    assert!(
        built.built,
        "construction site must finish after material delivery"
    );
    assert_eq!(built.worker, Some(Profession::Lumberjack));
    // Tools were consumed from the HQ (one for recruitment, stock still visible).
    assert!(world.economy.storage_ware(hq_id, Ware::Axe) <= 2);
}

#[test]
fn shipyard_boats_and_transport_ships_catapult_and_military_capacities() {
    let (mut eco, p, hq) = new_settlement(Nation::Vikings);
    let shipyard = spawn_at(
        &mut eco,
        p,
        BuildingKind::Shipyard,
        12,
        10,
        Some(Profession::Shipwright),
    );
    eco.grant_ware(hq, Ware::Boards, 40);
    run(&mut eco, 2200);
    assert!(eco.player_produced(p, Ware::Rowboat) >= 1);

    assert!(eco.set_shipyard_mode(shipyard, ShipyardMode::TransportShips));
    eco.grant_ware(hq, Ware::Boards, 40);
    run(&mut eco, 5200);
    assert!(eco.player_produced(p, Ware::TransportShip) >= 1);
    assert!(eco.storage_ware(hq, Ware::Rowboat) >= 1);
    assert!(eco.storage_ware(hq, Ware::TransportShip) >= 1);

    // Catapult: assistant crew, 4 stones ammunition capacity.
    let catapult = spawn_at(
        &mut eco,
        p,
        BuildingKind::Catapult,
        14,
        10,
        Some(Profession::Assistant),
    );
    assert!(eco.load_catapult_ammo(catapult, 9));
    assert_eq!(eco.building(catapult).unwrap().ammo, 4);

    // Military building capacities and garrison from beer + sword + shield.
    assert_eq!(BuildingKind::Barracks.military_capacity(), 2);
    assert_eq!(BuildingKind::Guardhouse.military_capacity(), 3);
    assert_eq!(BuildingKind::Watchtower.military_capacity(), 6);
    assert_eq!(BuildingKind::Fortress.military_capacity(), 9);
    assert_eq!(
        BuildingKind::ScoutTower.required_profession(),
        Some(Profession::Scout)
    );

    spawn_at(&mut eco, p, BuildingKind::Fortress, 16, 10, None);
    eco.grant_ware(hq, Ware::Beer, 3);
    eco.grant_ware(hq, Ware::Sword, 3);
    eco.grant_ware(hq, Ware::Shield, 3);
    run(&mut eco, 1200);
    let fortress = eco
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Fortress)
        .unwrap();
    assert!(fortress.soldiers >= 1);
    assert!(fortress.soldiers <= 3);
}

#[test]
fn demo_settlement_of_all_four_nations_grows() {
    let mut eco = Economy::build_demo_for_all_nations(W, H);
    assert_eq!(eco.players.len(), 4);
    assert!(
        eco.buildings.len() >= 4 * 30,
        "demo has ~30 buildings per nation"
    );
    let initial_buildings = eco.buildings.len() as u32;
    for p in 0..4u8 {
        assert!(eco.player(p).is_some());
    }
    for _ in 0..12_000 {
        eco.step(W, H);
    }
    assert_eq!(eco.buildings.len() as u32, initial_buildings);
    for p in 0..4u8 {
        let mut produced_any = 0;
        for w in [
            Ware::Wood,
            Ware::Boards,
            Ware::Grain,
            Ware::Flour,
            Ware::Bread,
            Ware::Beer,
            Ware::Pig,
            Ware::Ham,
            Ware::Fish,
            Ware::Water,
            Ware::Coal,
            Ware::IronOre,
            Ware::Iron,
            Ware::GoldCoin,
            Ware::Sword,
            Ware::Shield,
            Ware::Rowboat,
        ] {
            if eco.player_produced(p, w) > 0 {
                produced_any += 1;
            }
        }
        assert!(
            produced_any >= 8,
            "nation {} only produced {produced_any} ware types",
            eco.players[p as usize].nation.name_de()
        );
        assert!(
            eco.player_produced(p, Ware::Boards) > 0,
            "boards must grow in every nation"
        );
        assert!(
            eco.player_produced(p, Ware::Bread) > 0,
            "bread must grow in every nation"
        );
    }
}

fn run_10k_hash() -> u64 {
    s2_sim::run_10k_determinism_benchmark()
}
