//! Integration tests for issue #73: WLD export/import roundtrip, editor
//! validation, free play/alliances/victory, campaigns, save/load/replay.

use s2_formats::{UndergroundResource, WLD_MAGIC};
use s2_sim::{
    AllianceTable, BiomeKind, BuildingKind, CampaignKind, CampaignProgress, EditorBrush,
    FreePlayState, GameArchive, GameSpeed, HexNode, MatchConfig, Nation, Objective, ReplayLog,
    SimCommand, SimWorld, VictoryCondition, Ware, apply_editor_brush, export_world_wld,
    import_world_wld, start_campaign_mission, validate_start, world_to_wld_map,
};

#[test]
fn editor_brushes_and_wld_export_import_roundtrip_and_validation() {
    let mut world = SimWorld::generate_standalone_island(64, 64, 0x4544_4954);
    let v = validate_start(&world);
    assert!(
        v.valid,
        "generated standalone island should be valid start map: {:?}",
        v.errors
    );
    assert!(v.hq_count >= 2);
    assert!(v.has_coal && v.has_iron && v.has_gold && v.has_granite && v.has_water && v.has_fish);

    // Apply every editor brush at various nodes.
    let n = HexNode::new(20, 20);
    let idx = n.index(64);
    let h0 = world.heights[idx];
    assert!(apply_editor_brush(&mut world, n, EditorBrush::Raise(3)));
    assert_eq!(world.heights[idx], h0 + 3);
    assert!(apply_editor_brush(&mut world, n, EditorBrush::Lower(2)));
    assert_eq!(world.heights[idx], h0 + 1);
    apply_editor_brush(&mut world, n, EditorBrush::BiomeUp(BiomeKind::MountainRock));
    apply_editor_brush(&mut world, n, EditorBrush::BiomeDown(BiomeKind::Meadow));
    assert_eq!(world.tri_up[idx], BiomeKind::MountainRock);
    assert_eq!(world.tri_down[idx], BiomeKind::Meadow);
    apply_editor_brush(&mut world, n, EditorBrush::Tree(4));
    assert_eq!(world.tree_age[idx], 4);
    let n2 = HexNode::new(21, 20);
    apply_editor_brush(&mut world, n2, EditorBrush::Granite(5));
    assert_eq!(world.granite[n2.index(64)], 5);
    apply_editor_brush(
        &mut world,
        n2,
        EditorBrush::Resource(UndergroundResource::Coal(6)),
    );
    assert_eq!(world.resources[n2.index(64)], UndergroundResource::Coal(6));
    let critters_before = world.critters.len();
    apply_editor_brush(&mut world, n2, EditorBrush::Critter(3));
    assert_eq!(world.critters.len(), critters_before + 1);
    apply_editor_brush(&mut world, HexNode::new(22, 20), EditorBrush::Hq(5));
    assert!(
        world
            .hq_nodes
            .iter()
            .any(|&(pid, _, node)| pid == 5 && node == HexNode::new(22, 20))
    );

    // Export → binary → parse → import roundtrip preserves terrain, resources, HQs.
    let map = world_to_wld_map(&world, "Editor-Test");
    let bytes = map.to_wld_bytes();
    assert_eq!(&bytes[..10], WLD_MAGIC.as_slice());
    let reimported_map = s2_sim::world_to_wld_map(&world, "Editor-Test");
    let _ = reimported_map;
    let world2 = import_world_wld(&bytes, 0x1510_1996).expect("WLD re-import succeeds");
    assert_eq!(world2.width, world.width);
    assert_eq!(world2.height, world.height);
    assert_eq!(world2.heights, world.heights);
    assert_eq!(
        world2.resources[n2.index(64)],
        world.resources[n2.index(64)]
    );
    assert!(world2.granite[n2.index(64)] > 0);
    assert!(world2.tree_age[idx] > 0);
    assert!(world2.hq_nodes.len() >= 2);
    // Re-export after import is bit-identical for the clean map structure.
    let bytes2 = export_world_wld(&world2, "Editor-Test");
    let world3 = import_world_wld(&bytes2, 0x1510_1996).unwrap();
    assert_eq!(world3.heights, world.heights);

    // Invalid start map: water everywhere, no resources, no HQs, no trees.
    let mut invalid = SimWorld::generate_standalone_island(32, 32, 1);
    invalid.heights.fill(0);
    invalid.resources.fill(UndergroundResource::None);
    invalid.tree_age.fill(0);
    invalid.granite.fill(0);
    invalid.hq_nodes.clear();
    let iv = validate_start(&invalid);
    assert!(!iv.valid);
    assert!(iv.errors.len() >= 4);
    assert!(iv.errors.iter().any(|e| e.contains("HQ")));
    assert!(iv.errors.iter().any(|e| e.contains("Kohle")));
}

#[test]
fn free_play_supports_seven_parties_alliances_sliders_and_victory_conditions() {
    let config = MatchConfig::free_play(7).unwrap();
    assert_eq!(config.players.len(), 7);
    assert!(config.validate().is_ok());
    assert!(MatchConfig::free_play(8).is_err());
    assert!(MatchConfig::free_play(1).is_err());
    let nations: Vec<Nation> = config.players.iter().map(|p| p.nation).collect();
    assert_eq!(nations[0], Nation::Romans);
    assert_eq!(nations[1], Nation::Vikings);
    assert_eq!(nations[2], Nation::Nubians);
    assert_eq!(nations[3], Nation::Asians);
    assert_eq!(nations[4], Nation::Romans);
    assert!(!config.players[0].is_ai);
    assert!(config.players[1].is_ai);

    // Duplicate player ids and invalid victory values are rejected.
    let mut bad = config.clone();
    bad.players[1].player = 0;
    assert!(bad.validate().is_err());
    assert!(
        MatchConfig::free_play(2)
            .map(|mut c| {
                c.victory = VictoryCondition::TerritoryShare(0);
                c.validate().is_err()
            })
            .unwrap()
    );

    // Alliances are symmetric, prevent friendly attacks and are validated against players.
    let mut table = AllianceTable::default();
    table.set(0, 1, true).unwrap();
    assert!(table.are_allied(0, 1) && table.are_allied(1, 0));
    assert!(!table.are_allied(0, 2));
    assert!(!table.can_attack(0, 1));
    assert!(table.can_attack(0, 2));
    assert!(table.set(0, 0, true).is_err());
    let mut state = FreePlayState::new(config).unwrap();
    state.set_alliance(2, 3, true).unwrap();
    assert!(state.alliances.are_allied(2, 3));
    assert!(state.set_alliance(2, 99, true).is_err());
    state.set_speed(GameSpeed::Octuple);
    assert_eq!(state.config.speed.ticks_for(10), 80);
    assert_eq!(GameSpeed::Paused.ticks_for(100), 0);
    assert_eq!(GameSpeed::Half.ticks_for(100), 50);
    assert_eq!(GameSpeed::Quad.ticks_for(100), 400);

    // Domination victory: one remaining HQ.
    let mut world = SimWorld::generate_standalone_island(48, 48, 99);
    let p0 = world.economy.add_player(Nation::Romans);
    let p1 = world.economy.add_player(Nation::Vikings);
    world.economy.spawn_headquarters(p0, HexNode::new(10, 10));
    world.economy.spawn_headquarters(p1, HexNode::new(30, 30));
    let mut dom = FreePlayState::new(MatchConfig::free_play(2).unwrap()).unwrap();
    assert_eq!(dom.check_victory(&world), None);
    world.military = s2_sim::MilitaryState::new_for_world(48, 48);
    world.military.ensure_players(2, 48, 48);
    world.military.defeated[1] = true;
    assert_eq!(dom.check_victory(&world), Some(0));
    assert!(dom.victory_text.contains("Alleinherrschaft"));

    // Territory share victory.
    let mut tstate = FreePlayState::new(MatchConfig {
        players: MatchConfig::free_play(2).unwrap().players,
        victory: VictoryCondition::TerritoryShare(60),
        speed: GameSpeed::Normal,
    })
    .unwrap();
    let mut tw = SimWorld::generate_standalone_island(32, 32, 5);
    tw.territory_owner = vec![Some(1); 60];
    tw.territory_owner.extend(vec![Some(0); 40]);
    assert_eq!(tstate.check_victory(&tw), Some(1));

    // Economy goal victory.
    let mut estate = FreePlayState::new(MatchConfig {
        players: MatchConfig::free_play(2).unwrap().players,
        victory: VictoryCondition::EconomyGoal(Ware::Bread, 5),
        speed: GameSpeed::Normal,
    })
    .unwrap();
    let mut ew = SimWorld::generate_standalone_island(32, 32, 6);
    let ep0 = ew.economy.add_player(Nation::Romans);
    let hq = ew.economy.spawn_headquarters(ep0, HexNode::new(8, 8));
    ew.economy.grant_ware(hq, Ware::Bread, 5);
    assert_eq!(estate.check_victory(&ew), Some(0));
}

fn satisfy(world: &mut SimWorld, objective: Objective) {
    let p0 = 0u8;
    let hq = world
        .economy
        .first_storage(p0)
        .unwrap_or_else(|| world.economy.spawn_headquarters(p0, HexNode::new(10, 10)));
    match objective {
        Objective::BuildBuilding(kind, count) => {
            for i in 0..count {
                world
                    .economy
                    .spawn_building(p0, kind, HexNode::new(12 + i as u16, 10), true, None);
            }
        }
        Objective::ProduceWare(ware, amount) => {
            world.economy.grant_ware(hq, ware, amount as u16);
        }
        Objective::ControlTiles(n) => {
            world.territory_owner = vec![Some(p0); n as usize];
        }
        Objective::DefeatPlayer(p) => {
            if let Some(slot) = world.military.defeated.get_mut(p as usize) {
                *slot = true;
            } else {
                world
                    .military
                    .ensure_players(p as usize + 1, world.width, world.height);
                world.military.defeated[p as usize] = true;
            }
        }
        Objective::OwnSoldiers(n) => {
            let id = world.economy.spawn_building(
                p0,
                BuildingKind::Barracks,
                HexNode::new(14, 12),
                true,
                None,
            );
            if let Some(b) = world.economy.building_mut(id) {
                for _ in 0..n {
                    b.garrison.push(0);
                    b.soldiers += 1;
                }
            }
        }
        Objective::ExploreTiles(n) => {
            world.outdoor = s2_sim::OutdoorState::new_for_world(world.width, world.height);
            let total = world.outdoor.explored.len();
            for slot in world
                .outdoor
                .explored
                .iter_mut()
                .take((n as usize).min(total))
            {
                *slot = true;
            }
        }
    }
}

#[test]
fn campaign_progress_unlocks_chapters_for_roman_and_world_campaigns() {
    assert_eq!(CampaignKind::Roman.mission_count(), 10);
    assert_eq!(CampaignKind::World.mission_count(), 9);

    for kind in CampaignKind::ALL {
        let mut progress = CampaignProgress::default();
        assert_eq!(progress.unlocked_count(kind), 1);
        assert!(progress.is_unlocked(kind, 0));
        assert!(!progress.is_unlocked(kind, 1));
        // Chapter 1 cannot be completed while locked.
        let mut dummy = SimWorld::generate_standalone_island(32, 32, 1);
        dummy.economy.add_player(Nation::Romans);
        assert!(!progress.try_complete(&dummy, kind, 1));

        for chapter in 0..kind.mission_count() {
            assert!(
                progress.is_unlocked(kind, chapter),
                "chapter {chapter} of {kind:?} should be unlocked"
            );
            let (mut world, def) = start_campaign_mission(kind, chapter).expect("mission starts");
            assert_eq!(def.chapter, chapter);
            assert!(!def.title.is_empty() && !def.briefing.is_empty());
            assert!(!def.objective.description().is_empty());
            // Objective not yet satisfied before manipulation.
            if chapter > 0 {
                assert!(!progress.is_completed(kind, chapter));
            }
            satisfy(&mut world, def.objective);
            assert!(
                progress.try_complete(&world, kind, chapter),
                "objective for {kind:?} chapter {chapter} ({:?}) not met",
                def.objective
            );
            assert!(progress.is_completed(kind, chapter));
            if chapter + 1 < kind.mission_count() {
                assert!(progress.is_unlocked(kind, chapter + 1));
                assert_eq!(progress.unlocked_count(kind), chapter + 2);
            }
        }
        assert_eq!(progress.unlocked_count(kind), kind.mission_count());
    }
}

#[test]
fn save_load_archive_and_replay_are_bit_identical() {
    // Save/Load with active economy, outdoor, and military state.
    let (mut world, _def) = start_campaign_mission(CampaignKind::Roman, 3).unwrap();
    for _ in 0..120 {
        world.step_tick();
    }
    let progress = CampaignProgress {
        completed: [0b1, 0b0],
    };
    let free = FreePlayState::new(MatchConfig::free_play(3).unwrap()).unwrap();
    let hash = world.state_hash64();
    let archive = GameArchive::new(world.clone(), progress.clone(), Some(free.clone()));
    let bytes = archive.to_bytes().unwrap();
    let loaded = GameArchive::from_bytes(&bytes).unwrap();
    assert_eq!(loaded.world.state_hash64(), hash);
    assert_eq!(loaded.campaign.completed, progress.completed);
    assert_eq!(loaded.free_play.unwrap().config, free.config);

    // Deterministic replay: record scripted commands and replay from seed.
    let width = 64;
    let height = 64;
    let seed = 0x5245_504C_4159_0001;
    let mut original = SimWorld::generate_standalone_island(width, height, seed);
    let mut log = ReplayLog::new(width, height, seed);
    let commands: [(u64, SimCommand); 4] = [
        (
            0,
            SimCommand::PlaceFlag {
                player: 0,
                node: HexNode::new(24, 32),
            },
        ),
        (
            120,
            SimCommand::CycleTreeGrowthBoost {
                node: HexNode::new(30, 28),
            },
        ),
        (
            250,
            SimCommand::PlaceFlag {
                player: 0,
                node: HexNode::new(28, 30),
            },
        ),
        (
            400,
            SimCommand::SetTransportPriority {
                player: 0,
                group: s2_sim::WarePriorityGroup::Boards,
                delta: -1,
            },
        ),
    ];
    for tick in 0..500u64 {
        for (t, cmd) in &commands {
            if *t == tick {
                original.apply_command(cmd.clone());
                log.record(tick, cmd.clone());
            }
        }
        original.step_tick();
    }
    log.total_ticks = 500;
    let original_hash = original.state_hash64();
    let replayed = log.replay_world();
    assert_eq!(replayed.tick, original.tick);
    assert_eq!(replayed.state_hash64(), original_hash);
    // Replayed state is also bit-identical after save/load roundtrip.
    let replay_archive = GameArchive::new(replayed, CampaignProgress::default(), None);
    let replay_loaded = GameArchive::from_bytes(&replay_archive.to_bytes().unwrap()).unwrap();
    assert_eq!(replay_loaded.world.state_hash64(), original_hash);
}
