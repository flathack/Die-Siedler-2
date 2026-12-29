//! Integration tests for issue #65: sub-tile movement, planiers, 4 scaffold
//! stages, foresters/lumberjacks with falling trees, grain fields, wildlife,
//! geologist deposit signs and scout fog-of-war reveal.

use s2_formats::UndergroundResource;
use s2_sim::{
    AgentState, BuildingKind, DepositSize, Economy, FIELD_STAGE_TICKS, GOLDEN_10K_STATE_HASH,
    HexDir, HexNode, OutdoorRole, OutdoorState, Profession, SCOUT_REVEAL_RADIUS, SignResource,
    SimWorld, interpolated_agent_world_pos, plant_sapling, populate_outdoor_demo,
    run_10k_determinism_benchmark, step_outdoor_tick,
};

const W: u16 = 64;
const H: u16 = 64;

fn flat_world() -> SimWorld {
    let mut world = SimWorld::generate_standalone_island(W, H, 77);
    world.heights.fill(8);
    world.outdoor = OutdoorState::new_for_world(W, H);
    world
}

#[test]
fn sub_tile_movement_supports_all_six_facing_directions_and_alpha_interpolation() {
    let mut world = flat_world();
    let center = HexNode::new(30, 30);
    for (i, dir) in HexDir::ALL.into_iter().enumerate() {
        world
            .outdoor
            .spawn_agent_step(0, OutdoorRole::ALL[i], center, dir, W, H);
    }
    assert_eq!(world.outdoor.agents.len(), 6);
    let mut dirs: Vec<u8> = world.outdoor.agents.iter().map(|a| a.dir as u8).collect();
    dirs.sort_unstable();
    dirs.dedup();
    assert_eq!(dirs, vec![0, 1, 2, 3, 4, 5]);

    // Sub-tick interpolation: position moves monotonically with alpha without advancing ticks.
    let agent = &world.outdoor.agents[0];
    let (x0, y0) = interpolated_agent_world_pos(&world, agent, 0.0);
    let (x1, y1) = interpolated_agent_world_pos(&world, agent, 0.5);
    let (x2, y2) = interpolated_agent_world_pos(&world, agent, 1.0);
    let d01 = (x1 - x0).abs() + (y1 - y0).abs();
    let d12 = (x2 - x1).abs() + (y2 - y1).abs();
    assert!(d01 > 0.0 && (d01 - d12).abs() < 1e-3);

    // After ~16 ticks (65 permille/tick) each agent reached the neighboring node.
    for _ in 0..20 {
        step_outdoor_tick(&mut world);
    }
    for agent in &world.outdoor.agents {
        assert_eq!(agent.current, agent.goal);
        assert!(agent.progress_permille < 1000);
    }
}

#[test]
fn planierer_levels_uneven_building_site_physically() {
    let mut world = flat_world();
    let site = HexNode::new(20, 20);
    for dir in HexDir::ALL {
        let n = s2_sim::step_toroidal(site, dir, W, H);
        let idx = n.index(W);
        world.heights[idx] = if (dir as u8).is_multiple_of(2) { 12 } else { 5 };
    }
    let before_max = HexDir::ALL
        .iter()
        .map(|&d| {
            let n = s2_sim::step_toroidal(site, d, W, H);
            (world.heights[n.index(W)] as i32 - world.heights[site.index(W)] as i32).abs()
        })
        .max()
        .unwrap();
    assert!(before_max >= 3);

    let id = world
        .outdoor
        .spawn_agent(0, OutdoorRole::Planierer, site, site, W, H);
    assert_eq!(world.outdoor.agents[0].state, AgentState::Working);
    for _ in 0..1200 {
        step_outdoor_tick(&mut world);
        if world.outdoor.agents[0].state == AgentState::Idle {
            break;
        }
    }
    let after_max = HexDir::ALL
        .iter()
        .map(|&d| {
            let n = s2_sim::step_toroidal(site, d, W, H);
            (world.heights[n.index(W)] as i32 - world.heights[site.index(W)] as i32).abs()
        })
        .max()
        .unwrap();
    assert!(
        after_max <= 1,
        "max height deviation {after_max} after leveling"
    );
    assert_eq!(world.outdoor.stats.sites_leveled, 1);
    assert_eq!(world.outdoor.agents[0].id, id);
    assert_eq!(world.outdoor.agents[0].state, AgentState::Idle);
}

#[test]
fn building_goes_through_four_visible_scaffold_stages_before_completion() {
    let mut eco = Economy::new();
    let p = eco.add_player(s2_sim::Nation::Romans);
    let hq = eco.spawn_headquarters(p, HexNode::new(10, 10));
    eco.grant_ware(hq, s2_sim::Ware::Boards, 10);
    eco.grant_ware(hq, s2_sim::Ware::Granite, 10);
    eco.grant_profession(hq, Profession::Lumberjack, 1);
    let site = eco.queue_building(p, BuildingKind::Lumberjack, HexNode::new(12, 10));
    let total = BuildingKind::Lumberjack.construction_ticks();
    let b = eco.building_mut(site).unwrap();
    assert_eq!(b.scaffold_stage(), 1);
    b.construction_progress = total / 4;
    assert_eq!(b.scaffold_stage(), 2);
    b.construction_progress = total / 2;
    assert_eq!(b.scaffold_stage(), 3);
    b.construction_progress = total * 3 / 4;
    assert_eq!(b.scaffold_stage(), 4);
    b.construction_progress = total - 1;
    assert_eq!(b.scaffold_stage(), 4);
    b.built = true;
    assert_eq!(b.scaffold_stage(), 0);
}

#[test]
fn forester_plants_saplings_trees_grow_and_lumberjack_fells_with_fall_animation() {
    let mut world = flat_world();
    let node = HexNode::new(30, 30);
    let idx = node.index(W);
    world.tree_age[idx] = 0;
    assert!(plant_sapling(&mut world, node));
    assert_eq!(world.tree_age[idx], 1);
    assert_eq!(world.outdoor.stats.trees_planted, 1);

    // Sapling grows through all age stages to a mature tree.
    for _ in 0..500 {
        step_outdoor_tick(&mut world);
    }
    assert_eq!(world.tree_age[idx], 4);

    // Spawn lumberjack working right next to the mature tree.
    world
        .outdoor
        .spawn_agent(0, OutdoorRole::Holzfeller, node, node, W, H);
    for _ in 0..80 {
        step_outdoor_tick(&mut world);
        if !world.outdoor.falling_trees.is_empty() {
            break;
        }
    }
    assert_eq!(world.outdoor.falling_trees.len(), 1);
    assert_eq!(world.outdoor.falling_trees[0].node, node);
    assert_eq!(world.tree_age[idx], 5, "tree marked as currently falling");
    assert!(
        world.outdoor.falling_trees[0].ticks_left <= world.outdoor.falling_trees[0].total_ticks
    );

    for _ in 0..60 {
        step_outdoor_tick(&mut world);
    }
    assert!(world.outdoor.falling_trees.is_empty());
    assert_eq!(world.tree_age[idx], 0);
    assert_eq!(world.outdoor.stats.trees_felled, 1);

    // Forester agent plants another sapling on a free node.
    let forester_goal = HexNode::new(28, 28);
    world
        .outdoor
        .spawn_agent(0, OutdoorRole::Foerster, forester_goal, forester_goal, W, H);
    for _ in 0..200 {
        step_outdoor_tick(&mut world);
    }
    assert!(world.outdoor.stats.trees_planted >= 2);
}

#[test]
fn grain_field_lifecycle_cycles_through_all_stages_and_harvest() {
    let mut world = flat_world();
    let node = HexNode::new(24, 24);
    world.outdoor.add_field(0, node, 0);
    let expected = ["Gesät", "Wachsend", "Reif", "Abgeerntet"];
    for stage in 0..4u32 {
        assert_eq!(world.outdoor.fields[0].stage, stage as u8);
        assert_eq!(
            world.outdoor.fields[0].stage_name_de(),
            expected[stage as usize]
        );
        for _ in 0..FIELD_STAGE_TICKS {
            step_outdoor_tick(&mut world);
        }
    }
    assert_eq!(
        world.outdoor.fields[0].stage, 0,
        "field cycles back to sown"
    );
    assert_eq!(world.outdoor.stats.fields_harvested, 1);
}

#[test]
fn wild_animals_move_and_hunter_catches_them() {
    let mut world = flat_world();
    let center = HexNode::new(32, 32);
    for species in 0..=3u8 {
        let node = HexNode::new(32 + species as u16, 32);
        let dir = HexDir::ALL[species as usize];
        let target = s2_sim::step_toroidal(node, dir, W, H);
        world.critters.push(s2_sim::Critter {
            id: 100 + species as u32,
            node,
            target,
            dir,
            progress_permille: 0,
            species,
        });
    }
    let before: Vec<(HexNode, u16)> = world
        .critters
        .iter()
        .map(|c| (c.node, c.progress_permille))
        .collect();
    for _ in 0..20 {
        world.step_tick();
    }
    let moved = world
        .critters
        .iter()
        .zip(before.iter())
        .any(|(c, &(n, p))| c.node != n || c.progress_permille != p);
    assert!(moved, "wild animals must roam with sub-tile movement");
    assert!(world.critters.iter().any(|c| c.species == 3));

    let count_before = world.critters.len();
    world
        .outdoor
        .spawn_agent(0, OutdoorRole::Jaeger, center, center, W, H);
    for _ in 0..200 {
        step_outdoor_tick(&mut world);
        if world.critters.len() < count_before {
            break;
        }
    }
    assert!(world.critters.len() < count_before);
    assert!(world.outdoor.stats.wildlife_hunted >= 1);
}

#[test]
fn geologist_places_small_medium_large_and_empty_resource_signs() {
    let mut world = flat_world();
    let p = HexNode::new(10, 10);
    world.resources[p.index(W)] = UndergroundResource::Coal(1);
    assert_eq!(
        OutdoorState::survey_node(&world, p),
        s2_sim::ResourceSign {
            node: p,
            resource: SignResource::Coal,
            size: DepositSize::Small
        }
    );
    let p = HexNode::new(11, 10);
    world.resources[p.index(W)] = UndergroundResource::Iron(3);
    assert_eq!(
        OutdoorState::survey_node(&world, p).resource,
        SignResource::Iron
    );
    assert_eq!(
        OutdoorState::survey_node(&world, p).size,
        DepositSize::Medium
    );
    let p = HexNode::new(12, 10);
    world.resources[p.index(W)] = UndergroundResource::Gold(7);
    assert_eq!(
        OutdoorState::survey_node(&world, p).resource,
        SignResource::Gold
    );
    assert_eq!(
        OutdoorState::survey_node(&world, p).size,
        DepositSize::Large
    );
    let p = HexNode::new(13, 10);
    world.resources[p.index(W)] = UndergroundResource::Water(2);
    assert_eq!(
        OutdoorState::survey_node(&world, p).resource,
        SignResource::Water
    );
    assert_eq!(
        OutdoorState::survey_node(&world, p).size,
        DepositSize::Small
    );
    let p = HexNode::new(14, 10);
    world.resources[p.index(W)] = UndergroundResource::None;
    assert_eq!(
        OutdoorState::survey_node(&world, p).resource,
        SignResource::Empty
    );
    assert_eq!(
        OutdoorState::survey_node(&world, p).size,
        DepositSize::Empty
    );
    // Granite outcrop size derived from `granite` counter.
    let p = HexNode::new(15, 10);
    world.granite[p.index(W)] = 2;
    let sign = OutdoorState::survey_node(&world, p);
    assert_eq!(sign.resource, SignResource::Granite);
    assert_eq!(sign.size, DepositSize::Medium);

    // Geologist agent walks/works and places the actual sign.
    let target = HexNode::new(12, 10);
    world
        .outdoor
        .spawn_agent(0, OutdoorRole::Geologe, target, target, W, H);
    for _ in 0..400 {
        step_outdoor_tick(&mut world);
        if !world.outdoor.signs.is_empty() {
            break;
        }
    }
    assert_eq!(world.outdoor.signs.len(), 1);
    assert_eq!(world.outdoor.signs[0].resource, SignResource::Gold);
    assert_eq!(world.outdoor.signs[0].size, DepositSize::Large);
    assert_eq!(world.outdoor.stats.signs_placed, 1);
}

#[test]
fn scout_reveals_fog_of_war_radius_and_walks_into_unexplored_land() {
    let mut world = flat_world();
    let center = HexNode::new(30, 30);
    world
        .outdoor
        .spawn_agent_step(0, OutdoorRole::Kundschafter, center, HexDir::East, W, H);
    step_outdoor_tick(&mut world);
    assert!(
        world
            .outdoor
            .is_explored(HexNode::new(30 + SCOUT_REVEAL_RADIUS as u16, 30))
    );
    assert!(
        !world
            .outdoor
            .is_explored(HexNode::new(30 + SCOUT_REVEAL_RADIUS as u16 + 2, 30))
    );
    assert!(!world.outdoor.is_explored(HexNode::new(60, 60)));
    let revealed_once = world.outdoor.explored_count();
    assert!(revealed_once > 0);
    assert_eq!(revealed_once, world.outdoor.stats.tiles_revealed);

    for _ in 0..80 {
        step_outdoor_tick(&mut world);
    }
    assert!(world.outdoor.explored_count() > revealed_once);
}

#[test]
fn outdoor_demo_populates_all_roles_and_keeps_golden_hash_stable() {
    let mut world = flat_world();
    let mut eco = Economy::build_demo_for_all_nations(W, H);
    eco.add_player(s2_sim::Nation::Romans);
    world.economy = eco;
    populate_outdoor_demo(&mut world);
    assert!(!world.outdoor.agents.is_empty());
    for role in OutdoorRole::ALL {
        assert!(
            world.outdoor.agents.iter().any(|a| a.role == role),
            "demo must include {role:?}"
        );
    }
    assert!(!world.outdoor.fields.is_empty());
    let hash_before = world.state_hash64();
    for _ in 0..1200 {
        world.step_tick();
    }
    assert_ne!(world.state_hash64(), hash_before);
    assert!(world.outdoor.stats.signs_placed >= 1);
    assert!(world.outdoor.stats.sites_leveled >= 1);
    assert!(world.outdoor.stats.trees_planted >= 1);
    assert!(world.outdoor.stats.trees_felled >= 1);
    assert!(world.outdoor.stats.wildlife_hunted >= 1);
    assert!(world.outdoor.stats.tiles_revealed > 0);
    // A fresh default world still produces the pinned golden 10k hash.
    assert_eq!(run_10k_determinism_benchmark(), GOLDEN_10K_STATE_HASH);
}
