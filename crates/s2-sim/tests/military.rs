//! Integration tests for issue #66: borders & occupation, 3-stage fog with
//! frozen ghost buildings, 5 ranks & gold supply switch, 1v1 flag duels to
//! conquest/ruin, cut-off destruction and catapult hit logic.

use s2_sim::{
    BuildingKind, CATAPULT_HIT_PERCENT, Economy, GOLDEN_10K_STATE_HASH, HexNode, MilitarySliders,
    MilitaryState, Nation, Profession, RUIN_SMOKE_TICKS, SimWorld, VisibilityLevel, Ware,
    fire_catapult, launch_attack, launch_duel_with_pools, run_10k_determinism_benchmark,
    step_military_tick,
};

const W: u16 = 64;
const H: u16 = 64;

fn military_world() -> (SimWorld, u8, u8) {
    let mut world = SimWorld::generate_standalone_island(W, H, 555);
    // Flatten terrain so heights do not interfere with test geometry.
    world.heights.fill(8);
    let mut eco = Economy::new();
    let p0 = eco.add_player(Nation::Romans);
    let p1 = eco.add_player(Nation::Vikings);
    world.economy = eco;
    world.military = MilitaryState::new_for_world(W, H);
    world.military.ensure_players(2, W, H);
    (world, p0, p1)
}

fn step_mil(world: &mut SimWorld, ticks: u32) {
    for _ in 0..ticks {
        step_military_tick(world);
    }
}

#[test]
fn territory_expansion_requires_actual_soldier_occupation_and_shows_border_stones() {
    let (mut world, p0, p1) = military_world();
    let hq0 = world.economy.spawn_headquarters(p0, HexNode::new(10, 10));
    let barracks =
        world
            .economy
            .spawn_building(p0, BuildingKind::Barracks, HexNode::new(26, 10), true, None);

    step_mil(&mut world, 2);
    let target = HexNode::new(28, 10);
    assert_ne!(
        world.territory_owner[target.index(W)],
        Some(p0),
        "unoccupied military building must not expand territory"
    );
    let border_count = world.border_stones.iter().filter(|&&b| b).count();
    assert!(border_count > 0, "visible border stones must be emitted");
    // HQ territory border stones exist at the boundary of its radius.
    let hq_border = (0..H)
        .flat_map(|y| (0..W).map(move |x| HexNode::new(x, y)))
        .any(|n| {
            world.border_stones[n.index(W)]
                && world.territory_owner[n.index(W)] == Some(p0)
                && (n.x as i32 - 10).abs() <= 6
                && (n.y as i32 - 10).abs() <= 6
        });
    assert!(hq_border);

    // Now place an actual soldier into the barracks: territory expands around it.
    world.economy.building_mut(barracks).unwrap().add_soldier(0);
    step_mil(&mut world, 2);
    assert_eq!(
        world.territory_owner[target.index(W)],
        Some(p0),
        "occupied military building must expand territory"
    );
    let new_border_count = world.border_stones.iter().filter(|&&b| b).count();
    assert!(new_border_count > border_count);

    // Enemy occupation near the same area claims its own territory and border.
    let enemy_hq = world.economy.spawn_headquarters(p1, HexNode::new(14, 10));
    assert_ne!(hq0, enemy_hq);
    step_mil(&mut world, 2);
    let contested = (0..H)
        .flat_map(|y| (0..W).map(move |x| HexNode::new(x, y)))
        .filter(|n| {
            let idx = n.index(W);
            let o = world.territory_owner[idx];
            o.is_some()
                && s2_sim::HexDir::ALL.iter().any(|&d| {
                    let nb = s2_sim::step_toroidal(*n, d, W, H);
                    world.territory_owner[nb.index(W)] != o
                })
        })
        .count();
    assert!(contested > 0);
    let borders: Vec<HexNode> = (0..H)
        .flat_map(|y| (0..W).map(move |x| HexNode::new(x, y)))
        .filter(|n| {
            let idx = n.index(W);
            let o = world.territory_owner[idx];
            o.is_some()
                && s2_sim::HexDir::ALL.iter().any(|&d| {
                    let nb = s2_sim::step_toroidal(*n, d, W, H);
                    world.territory_owner[nb.index(W)] != o
                })
        })
        .collect();
    assert!(borders.iter().all(|n| world.border_stones[n.index(W)]));
}

#[test]
fn three_stage_fog_freezes_enemy_ghost_building_state_while_explored() {
    let (mut world, p0, p1) = military_world();
    let p2 = world.economy.add_player(Nation::Asians);
    world.economy.spawn_headquarters(p0, HexNode::new(8, 8));
    let enemy =
        world
            .economy
            .spawn_building(p1, BuildingKind::Barracks, HexNode::new(30, 30), true, None);
    world
        .economy
        .building_mut(enemy)
        .unwrap()
        .set_garrison(vec![1]);

    step_mil(&mut world, 2);
    let far = HexNode::new(30, 30);
    assert_eq!(
        world.military.visibility_level(p0, far),
        VisibilityLevel::Unknown
    );
    assert!(world.military.ghost_buildings(p0, far).is_empty());

    // Move a scout unit next to the enemy: active visibility reveals real state.
    world.outdoor = s2_sim::OutdoorState::new_for_world(W, H);
    let scout = world.outdoor.spawn_agent(
        p0,
        s2_sim::OutdoorRole::Kundschafter,
        HexNode::new(28, 30),
        HexNode::new(28, 30),
        W,
        H,
    );
    assert!(scout > 0);
    step_mil(&mut world, 2);
    assert_eq!(
        world.military.visibility_level(p0, far),
        VisibilityLevel::Active
    );
    assert!(world.military.ghost_buildings(p0, far).is_empty());
    let seen = world.military.views[p0 as usize]
        .remembered
        .get(&enemy)
        .cloned()
        .expect("active sighting must remember the enemy building");
    assert_eq!(seen.ranks, vec![1]);
    assert_eq!(seen.owner, p1);

    // Move the scout away: the tile becomes Explored (halbschatten) and keeps a frozen snapshot.
    world.outdoor.agents[0].current = HexNode::new(5, 5);
    world.outdoor.agents[0].next = HexNode::new(5, 5);
    world.outdoor.agents[0].goal = HexNode::new(5, 5);
    step_mil(&mut world, 2);
    assert_eq!(
        world.military.visibility_level(p0, far),
        VisibilityLevel::Explored
    );
    let ghosts = world.military.ghost_buildings(p0, far);
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0].ranks, vec![1]);

    // Enemy garrison changes and even ownership/destruction change while in fog:
    // the explored ghost snapshot must remain frozen.
    {
        let b = world.economy.building_mut(enemy).unwrap();
        b.set_garrison(vec![4, 4]);
        b.player = p2;
    }
    step_mil(&mut world, 2);
    let ghosts = world.military.ghost_buildings(p0, far);
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0].ranks, vec![1]);
    assert_eq!(ghosts[0].owner, p1);
    assert_eq!(ghosts[0].soldiers, 1);
    let (unknown, explored, active) = world.military.fog_counts(p0);
    assert!(unknown > 0 && explored > 0 && active > 0);

    // Returning to active sight shows the real building and drops the ghost overlay.
    world.outdoor.agents[0].current = HexNode::new(29, 30);
    world.outdoor.agents[0].next = HexNode::new(29, 30);
    world.outdoor.agents[0].goal = HexNode::new(29, 30);
    step_mil(&mut world, 2);
    assert_eq!(
        world.military.visibility_level(p0, far),
        VisibilityLevel::Active
    );
    assert!(world.military.ghost_buildings(p0, far).is_empty());
}

#[test]
fn five_ranks_are_promoted_with_gold_coins_and_gold_supply_switch_stops_it() {
    let (mut world, p0, _) = military_world();
    let hq = world.economy.spawn_headquarters(p0, HexNode::new(10, 10));
    world.economy.grant_ware(hq, Ware::GoldCoin, 10);
    let b1 = world.economy.spawn_building(
        p0,
        BuildingKind::Guardhouse,
        HexNode::new(16, 10),
        true,
        None,
    );
    world
        .economy
        .building_mut(b1)
        .unwrap()
        .set_garrison(vec![0]);
    let b2 = world.economy.spawn_building(
        p0,
        BuildingKind::Guardhouse,
        HexNode::new(18, 10),
        true,
        None,
    );
    world
        .economy
        .building_mut(b2)
        .unwrap()
        .set_garrison(vec![0]);
    world.economy.building_mut(b2).unwrap().gold_supply = false;

    let expected_ranks = [0u8, 1, 2, 3, 4];
    for step in 0..4 {
        step_mil(&mut world, 1);
        let b = world.economy.building(b1).unwrap();
        assert_eq!(b.garrison[0], expected_ranks[step + 1]);
        assert_eq!(b.soldiers, 1);
    }
    assert_eq!(
        world.economy.storage_ware(hq, Ware::GoldCoin),
        6,
        "four promotions consume four gold coins"
    );
    // Gold supply off means b2 was never promoted.
    assert_eq!(world.economy.building(b2).unwrap().garrison[0], 0);

    // b1 is General (max rank); further ticks do not consume more gold.
    step_mil(&mut world, 4);
    assert_eq!(world.economy.building(b1).unwrap().garrison[0], 4);
    assert_eq!(world.economy.storage_ware(hq, Ware::GoldCoin), 6);

    // Re-enabling gold supply promotes b2 step by step.
    world.economy.building_mut(b2).unwrap().gold_supply = true;
    step_mil(&mut world, 2);
    assert_eq!(world.economy.building(b2).unwrap().garrison[0], 2);
    assert_eq!(world.economy.storage_ware(hq, Ware::GoldCoin), 4);
    assert!(world.military.stats.promotions >= 6);

    let mut sliders = MilitarySliders::default();
    sliders.set_ratio(0, 250);
    assert_eq!(sliders.defense_ratio, 100);
    let _ = Profession::Miner;
}

#[test]
fn one_vs_one_flag_duel_conquers_military_building_and_razes_hq_to_smoking_ruins() {
    let (mut world, p0, p1) = military_world();
    world.economy.spawn_headquarters(p0, HexNode::new(10, 10));
    let defender_hq = world.economy.spawn_headquarters(p1, HexNode::new(30, 30));
    let attacker_barracks =
        world
            .economy
            .spawn_building(p0, BuildingKind::Barracks, HexNode::new(14, 10), true, None);
    world
        .economy
        .building_mut(attacker_barracks)
        .unwrap()
        .set_garrison(vec![2]); // Feldwebel
    let defender_barracks =
        world
            .economy
            .spawn_building(p1, BuildingKind::Barracks, HexNode::new(16, 10), true, None);
    world
        .economy
        .building_mut(defender_barracks)
        .unwrap()
        .set_garrison(vec![0]); // Gefreiter
    // Civilian building in defender territory around the barracks; after conquest
    // it is cut off from the defender HQ and must be destroyed as a ruin.
    let cut_off = world.economy.spawn_building(
        p1,
        BuildingKind::Lumberjack,
        HexNode::new(16, 13),
        true,
        Some(Profession::Lumberjack),
    );
    step_mil(&mut world, 2);
    assert_eq!(
        world.territory_owner[HexNode::new(16, 13).index(W)],
        Some(p1)
    );

    let duel_id = launch_attack(&mut world, p0, defender_barracks).expect("attack launches");
    assert_eq!(duel_id, 1);
    assert_eq!(world.military.stats.duels_started, 1);
    // Attacker left their barracks to fight the duel at the target flag.
    assert!(
        world
            .economy
            .building(attacker_barracks)
            .unwrap()
            .garrison
            .is_empty()
    );
    for _ in 0..2000 {
        step_mil(&mut world, 1);
        if world
            .military
            .duels
            .iter()
            .any(|d| d.id == duel_id && d.resolved)
        {
            break;
        }
    }
    let duel = world
        .military
        .duels
        .iter()
        .find(|d| d.id == duel_id)
        .unwrap();
    assert!(duel.resolved);
    assert_eq!(duel.outcome, Some(s2_sim::DuelOutcome::AttackerWonCapture));
    assert!(duel.exchanges >= 1);
    let captured = world.economy.building(defender_barracks).unwrap();
    assert_eq!(captured.player, p0);
    assert_eq!(captured.garrison, vec![2]);
    assert_eq!(captured.soldiers, 1);
    assert_eq!(world.military.stats.buildings_captured, 1);
    // Cut-off civilian building was razed and left a smoking ruin.
    assert!(world.economy.building(cut_off).is_none());
    assert!(world.military.stats.buildings_razed >= 1);
    assert!(
        world
            .military
            .ruins
            .iter()
            .any(|r| r.node == HexNode::new(16, 13) && r.former_owner == p1)
    );
    assert!(world.military.ruins.iter().any(|r| r.smoke_ticks_left > 0));

    // Now attack and burn the enemy headquarters to smoking ruins.
    let _ = launch_duel_with_pools(&mut world, p0, defender_hq, vec![4], vec![]);
    step_mil(&mut world, 60);
    assert!(world.economy.building(defender_hq).is_none());
    let hq_ruin = world
        .military
        .ruins
        .iter()
        .find(|r| r.was_headquarters && r.former_owner == p1)
        .expect("HQ ruin");
    assert!(hq_ruin.smoke_ticks_left > 0 && hq_ruin.smoke_ticks_left <= RUIN_SMOKE_TICKS);
    assert!(world.military.defeated[p1 as usize]);
}

#[test]
fn catapult_consumes_stones_respects_range_and_applies_deterministic_hits() {
    let (mut world, p0, p1) = military_world();
    world.economy.spawn_headquarters(p0, HexNode::new(10, 10));
    let catapult = world.economy.spawn_building(
        p0,
        BuildingKind::Catapult,
        HexNode::new(12, 10),
        true,
        Some(Profession::Assistant),
    );
    world.economy.load_catapult_ammo(catapult, 4);
    let target = world.economy.spawn_building(
        p1,
        BuildingKind::Watchtower,
        HexNode::new(16, 10),
        true,
        None,
    );
    world
        .economy
        .building_mut(target)
        .unwrap()
        .set_garrison(vec![0, 0, 0]);
    let far =
        world
            .economy
            .spawn_building(p1, BuildingKind::Fortress, HexNode::new(55, 55), true, None);

    assert_eq!(
        fire_catapult(&mut world, catapult, far),
        Err("target out of catapult range")
    );
    let shot_id = fire_catapult(&mut world, catapult, target).expect("shot fires");
    assert_eq!(shot_id, 1);
    assert_eq!(world.economy.building(catapult).unwrap().ammo, 3);
    let shot = world.military.shots[0].clone();
    let expected_hit = ((p0 as u32 * 31 + target * 17) % 100) < CATAPULT_HIT_PERCENT;
    assert_eq!(shot.will_hit, expected_hit);
    assert!(shot.ticks_left > 0);
    let garrison_before = world.economy.building(target).unwrap().garrison.len();
    step_mil(&mut world, shot.total_ticks + 2);
    let garrison_after = world.economy.building(target).unwrap().garrison.len();
    if shot.will_hit {
        assert_eq!(garrison_after, garrison_before - 1);
        assert_eq!(world.military.stats.catapult_hits, 1);
        assert_eq!(world.military.stats.catapult_misses, 0);
    } else {
        assert_eq!(garrison_after, garrison_before);
        assert_eq!(world.military.stats.catapult_misses, 1);
    }

    // Fire many reloaded shots; deterministic hit/miss logic eventually razes the tower.
    let mut hits = world.military.stats.catapult_hits;
    for _ in 0..25 {
        if world.economy.building(target).is_none() {
            break;
        }
        world.economy.load_catapult_ammo(catapult, 1);
        let _ = fire_catapult(&mut world, catapult, target);
        step_mil(&mut world, 220);
        hits = world.military.stats.catapult_hits;
    }
    assert!(hits >= 1);
    assert!(
        world.economy.building(target).is_none(),
        "tower eventually razed"
    );
    assert!(
        world
            .military
            .ruins
            .iter()
            .any(|r| r.node == HexNode::new(16, 10) && r.former_owner == p1)
    );
    assert!(world.military.stats.catapult_shots >= 3);
    // Empty catapult refuses to fire.
    let _ = world.economy.building_mut(catapult);
    world.economy.building_mut(catapult).unwrap().ammo = 0;
    assert_eq!(
        fire_catapult(&mut world, catapult, target),
        Err("target building not found").or(Err("catapult has no stones"))
    );
}

#[test]
fn default_world_keeps_golden_10k_hash_after_military_addition() {
    assert_eq!(run_10k_determinism_benchmark(), GOLDEN_10K_STATE_HASH);
}
