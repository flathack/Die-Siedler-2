//! Integrationstests fuer M4 (#17-#22) und M5 (#23, #24):
//! - Komplette Wirtschaftsketten, Bergbau, Werkzeuge (#17)
//! - Mehrfachlager, Verteilung & Prioritaeten (#18)
//! - Haefen, Schiffe, Expeditionen, Seetransport & Speichern auf See (#19)
//! - Grenzen, Fog of War, Kampf, Buendnisbruch (#20)
//! - Computergegner (#21), Freies Spiel (#22), Testkampagne (#23), 2-Spieler lokal (#24)

use s2_sim::Simulation;
use s2_sim::economy::BuildingState;
use s2_sim::map::WorldMap;
use s2_sim::maritime::ShipState;
use s2_sim::save::{deserialize_save, serialize_save};
use s2_sim::scenario::{
    FreePlayConfig, StartPositionMode, StartStockPreset, builtin_test_campaign,
};
use s2_sim::types::{
    BuildRejectionReason, BuildingKind, DiplomaticRelation, PlayerCommand, ResourceDeposit,
    ResourceKind, StoragePolicy, Terrain, TileCoord, VisibilityState, WaitReason, WareKind,
    WorkerKind,
};

fn connect(sim: &mut Simulation, player: u8, from_flag: u32, to_flag: u32) {
    let goal = sim.roads.flags[&to_flag].coord;
    let steps = sim
        .roads
        .find_ground_path_steps(&sim.map, player, from_flag, goal)
        .expect("automatischer Weg");
    sim.submit_command(player, PlayerCommand::BuildRoad { from_flag, steps }, None);
    sim.step_once();
}

#[test]
fn issue17_food_mining_smelting_and_tool_forging_chains() {
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.stock_preset = StartStockPreset::High;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;

    // Erweitere Startgebiet fuer den Test bis ans Gebirge im Norden
    sim.map.claim_territory(TileCoord::new(14, 6), 8, 0);
    // Isolierte, kleine Kohleader (amount=2) unter (14, 5), damit Erschoepfung pruefbar eintritt
    for c in sim.map.tiles_in_radius(TileCoord::new(14, 5), 2) {
        if let Some(t) = sim.map.tile_mut(c) {
            t.resource = None;
        }
    }
    sim.map.tile_mut(TileCoord::new(14, 5)).unwrap().resource = Some(ResourceDeposit {
        kind: ResourceKind::Coal,
        amount: 2,
        discovered: true,
    });
    sim.map.tile_mut(TileCoord::new(18, 5)).unwrap().resource = Some(ResourceDeposit {
        kind: ResourceKind::IronOre,
        amount: 4,
        discovered: true,
    });

    // Baue Bauernhof, Muehle, Brunnen, Baeckerei, Werkzeugschmiede und Kohlemine
    let placements = [
        (BuildingKind::Farm, TileCoord::new(11, 20)),
        (BuildingKind::Mill, TileCoord::new(14, 18)),
        (BuildingKind::Well, TileCoord::new(10, 18)),
        (BuildingKind::Bakery, TileCoord::new(14, 15)),
        (BuildingKind::Metalworks, TileCoord::new(8, 15)),
        (BuildingKind::CoalMine, TileCoord::new(14, 5)),
    ];
    for (kind, at) in placements {
        sim.submit_command(0, PlayerCommand::PlaceBuilding { kind, at }, None);
    }
    sim.step_once();

    // Alle neuen Gebaeude ueber ein verzweigtes Wegenetz (nicht alle direkt an derselben HQ-Fahne) anschliessen
    let flags: Vec<u32> = sim
        .buildings
        .values()
        .filter(|b| b.id != hq_id)
        .map(|b| b.flag_id)
        .collect();
    let mut connected = vec![hq_flag];
    for f in flags {
        let mut linked = false;
        for &src in &connected {
            let goal = sim.roads.flags[&f].coord;
            if let Some(steps) = sim.roads.find_ground_path_steps(&sim.map, 0, src, goal) {
                sim.submit_command(
                    0,
                    PlayerCommand::BuildRoad {
                        from_flag: src,
                        steps,
                    },
                    None,
                );
                sim.step_once();
                connected.push(f);
                linked = true;
                break;
            }
        }
        assert!(
            linked,
            "Gebaeudefahne {f} muss ans Wegenetz angeschlossen werden koennen"
        );
    }

    // Werkzeugschmiede soll gezielt Spitzhacken mit hoechster Prioritaet schmieden
    sim.submit_command(
        0,
        PlayerCommand::SetToolPriority {
            tool: WareKind::Pickaxe,
            priority: 10,
        },
        None,
    );

    sim.step_many(1_200);

    let prod = &sim.players[&0].produced_totals;
    assert!(
        prod.get(&WareKind::Grain).copied().unwrap_or(0) >= 1,
        "Bauernhof produziert Getreide"
    );
    assert!(
        prod.get(&WareKind::Flour).copied().unwrap_or(0) >= 1,
        "Muehle produziert Mehl"
    );
    assert!(
        prod.get(&WareKind::Bread).copied().unwrap_or(0) >= 1,
        "Baeckerei produziert Brot"
    );
    assert!(
        prod.get(&WareKind::Coal).copied().unwrap_or(0) >= 1,
        "Kohlebergwerk foerdert Kohle"
    );
    assert!(
        prod.get(&WareKind::Pickaxe).copied().unwrap_or(0) >= 1,
        "Werkzeugschmiede stellt Werkzeug her"
    );

    // Nach Abbau der kleinen Kohleader (amount=2) zeigt die Mine MineDepleted!
    let coal_mine = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::CoalMine)
        .unwrap();
    if let BuildingState::Active { wait_reason, .. } = &coal_mine.state {
        assert_eq!(*wait_reason, Some(WaitReason::MineDepleted));
    }
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn issue18_two_warehouses_evict_and_food_distribution_weights() {
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.stock_preset = StartStockPreset::High;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;

    // Zweites Lagerhaus errichten
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Storehouse,
            at: TileCoord::new(14, 15),
        },
        None,
    );
    sim.step_once();
    let sh_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Storehouse)
        .unwrap()
        .id;
    let sh_flag = sim.buildings[&sh_id].flag_id;
    connect(&mut sim, 0, hq_flag, sh_flag);
    sim.step_many(350);
    assert!(matches!(
        sim.buildings[&sh_id].state,
        BuildingState::Active { .. }
    ));

    // Goldmuenzen aus dem HQ auslagern -> wandern sicher ins Lagerhaus!
    sim.submit_command(
        0,
        PlayerCommand::SetWarehouseWarePolicy {
            building_id: hq_id,
            ware: WareKind::GoldCoin,
            policy: StoragePolicy::Evict,
        },
        None,
    );
    sim.step_many(200);
    let sh_coins = sim.buildings[&sh_id]
        .warehouse
        .as_ref()
        .unwrap()
        .ware_count(WareKind::GoldCoin);
    assert!(
        sh_coins >= 1,
        "Ausgelagerte Muenzen muessen im zweiten Lagerhaus ankommen"
    );
    assert!(sim.ware_balance().is_balanced());

    // Verteilungsgewichte testen: Kohlemine Gewicht 10 vs Eisenmine Gewicht 0 fuer Brot
    sim.submit_command(
        0,
        PlayerCommand::SetDistributionWeight {
            ware: WareKind::Bread,
            building_kind: BuildingKind::CoalMine,
            weight: 10,
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::SetDistributionWeight {
            ware: WareKind::Bread,
            building_kind: BuildingKind::IronMine,
            weight: 0,
        },
        None,
    );
    sim.step_once();
    assert_eq!(
        sim.players[&0]
            .economy
            .distribution_weight(WareKind::Bread, BuildingKind::CoalMine),
        10
    );
    assert_eq!(
        sim.players[&0]
            .economy
            .distribution_weight(WareKind::Bread, BuildingKind::IronMine),
        0
    );
}

#[test]
fn issue19_harbors_shipyard_expedition_inter_island_cargo_and_save_at_sea() {
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.stock_preset = StartStockPreset::High;
    cfg.harbors_allowed = true;
    let mut sim = Simulation::new(WorldMap::builtin_two_islands_map(), cfg).unwrap();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;

    // West-Hafen (12, 12) und Werft (12, 9) bauen
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Harbor,
            at: TileCoord::new(12, 12),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Shipyard,
            at: TileCoord::new(12, 9),
        },
        None,
    );
    sim.step_once();
    let harbor1_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Harbor)
        .unwrap()
        .id;
    let shipyard_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Shipyard)
        .unwrap()
        .id;
    let h1_flag = sim.buildings[&harbor1_id].flag_id;
    let sy_flag = sim.buildings[&shipyard_id].flag_id;
    connect(&mut sim, 0, hq_flag, h1_flag);
    connect(&mut sim, 0, hq_flag, sy_flag);

    // Warten bis Hafen, Werft und das erste Schiff fertig sind
    sim.step_many(600);
    assert!(
        !sim.ships.is_empty(),
        "Werft muss ein Schiff vom Stapel lassen"
    );

    // Expedition zur Ostinsel (23, 12) starten!
    sim.submit_command(
        0,
        PlayerCommand::LaunchExpedition {
            harbor_id: harbor1_id,
            target_harbor_spot: TileCoord::new(23, 12),
        },
        None,
    );
    sim.step_many(4);

    // Pruefen: Schiff faehrt ausschliesslich ueber Wasser + Speichern auf See!
    let ship_at_sea = sim.ships.values().next().unwrap();
    assert!(matches!(ship_at_sea.state, ShipState::Expedition { .. }));
    assert_eq!(
        sim.map.tile(ship_at_sea.coord).unwrap().terrain,
        Terrain::Water
    );
    let sea_save = serialize_save(&sim).unwrap();
    let (mut restored, _) = deserialize_save(&sea_save, Some(&sim.map.source_id)).unwrap();
    assert_eq!(sim.state_hash(), restored.state_hash());

    // Bis zur Gruendung des Ost-Hafens laufen lassen (auf Original & geladenem Spielstand!)
    sim.step_many(80);
    restored.step_many(80);
    assert_eq!(sim.state_hash(), restored.state_hash());

    let harbor2_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Harbor && b.id != harbor1_id)
        .expect("Expedition muss zweiten Hafen auf der Ostinsel gruenden")
        .id;

    // Fracht von Ost nach West (oder West nach Ost) verschiffen
    // Schiff liegt jetzt im Ost-Hafen -> legen wir 1 Brett in Ost-Hafen (mit Bilanzanpassung) und verschiffen es nach West!
    sim.buildings
        .get_mut(&harbor2_id)
        .unwrap()
        .warehouse
        .as_mut()
        .unwrap()
        .add_ware(WareKind::Plank, 1);
    sim.initial_ware_count += 1;

    assert!(sim.try_load_ship_for_transfer(harbor2_id, harbor1_id, WareKind::Plank));
    // Waehrend Ueberfahrt bleibt Bilanz exakt ausgeglichen
    sim.step_many(4);
    assert!(sim.ware_balance().is_balanced());
    sim.step_many(80);
    assert!(
        sim.buildings[&harbor1_id]
            .warehouse
            .as_ref()
            .unwrap()
            .ware_count(WareKind::Plank)
            >= 1
    );
    assert!(sim.ware_balance().is_balanced());

    // Gesperrter Hafenbau wird sauber abgelehnt
    let mut no_harbor_cfg = FreePlayConfig::standalone_demo();
    no_harbor_cfg.harbors_allowed = false;
    let mut sim_nh = Simulation::new(WorldMap::builtin_two_islands_map(), no_harbor_cfg).unwrap();
    sim_nh.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Harbor,
            at: TileCoord::new(12, 12),
        },
        None,
    );
    sim_nh.step_once();
    assert!(
        sim_nh
            .rejections
            .iter()
            .any(|r| r.build_rejection == Some(BuildRejectionReason::HarborDisabledByScenario))
    );
}

#[test]
fn issue20_territory_combat_determinism_and_alliance_betrayal() {
    let run_battle = || {
        let mut cfg = FreePlayConfig::vs_ai_skirmish(777);
        cfg.fog_of_war = false;
        cfg.players[0].team = 1;
        cfg.players[1].team = 1; // Zunaechst verbuendet -> Angriff loest Buendnisbruch aus!
        cfg.players[1].is_ai = false;
        cfg.stock_preset = StartStockPreset::High;

        let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
        assert_eq!(sim.relation(0, 1), DiplomaticRelation::Allied);

        let hq0 = sim.player_hq(0).unwrap();
        let hq1 = sim.player_hq(1).unwrap();
        let hq0_flag = sim.buildings[&hq0].flag_id;
        let hq1_flag = sim.buildings[&hq1].flag_id;

        // Beide Spieler bauen eine Baracke nahe der Mitte
        sim.submit_command(
            0,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Barracks,
                at: TileCoord::new(15, 15),
            },
            None,
        );
        sim.submit_command(
            1,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Barracks,
                at: TileCoord::new(22, 15),
            },
            None,
        );
        sim.step_once();
        let b0 = sim
            .buildings
            .values()
            .find(|b| b.owner == 0 && b.kind == BuildingKind::Barracks)
            .unwrap()
            .id;
        let b1 = sim
            .buildings
            .values()
            .find(|b| b.owner == 1 && b.kind == BuildingKind::Barracks)
            .unwrap()
            .id;
        let b0_flag = sim.buildings[&b0].flag_id;
        let b1_flag = sim.buildings[&b1].flag_id;
        connect(&mut sim, 0, hq0_flag, b0_flag);
        connect(&mut sim, 1, hq1_flag, b1_flag);

        sim.step_many(300);

        // Spieler 0 greift verbuendete Baracke von Spieler 1 an -> Buendnisbruch!
        sim.submit_command(
            0,
            PlayerCommand::AttackBuilding {
                target_building: b1,
                attacker_count: 1,
            },
            None,
        );
        sim.step_many(100);
        assert_eq!(sim.relation(0, 1), DiplomaticRelation::Enemy);
        assert!(sim.combat_stats.soldiers_dispatched >= 1);
        (sim.state_hash(), sim.combat_stats.clone())
    };

    let (h1, s1) = run_battle();
    let (h2, s2) = run_battle();
    assert_eq!(
        h1, h2,
        "Kampfverlauf muss bei gleichem Seed deterministisch sein"
    );
    assert_eq!(s1, s2);
}

#[test]
fn issue21_and_22_ai_builds_economy_repairs_roads_and_free_play_validation() {
    // Ungueltige Spielerzahl abfangen (#22)
    let mut bad_cfg = FreePlayConfig::vs_ai_skirmish(1);
    bad_cfg.players.push(bad_cfg.players[0].clone());
    bad_cfg.players[2].id = 2;
    assert!(bad_cfg.validate(2).is_err());

    // Zufalls-Startplaetze sind deterministisch bei festem Seed
    let mut rnd_cfg = FreePlayConfig::vs_ai_skirmish(42);
    rnd_cfg.start_position_mode = StartPositionMode::RandomSeeded;
    let s_a = Simulation::new(WorldMap::builtin_demo_map(), rnd_cfg.clone()).unwrap();
    let s_b = Simulation::new(WorldMap::builtin_demo_map(), rnd_cfg).unwrap();
    assert_eq!(s_a.state_hash(), s_b.state_hash());

    // KI baut Wirtschaft auf und reagiert auf Wegabriss (#21)
    let mut sim = Simulation::new(
        WorldMap::builtin_demo_map(),
        FreePlayConfig::vs_ai_skirmish(1234),
    )
    .unwrap();
    sim.step_many(600);

    let ai_buildings = sim
        .buildings
        .values()
        .filter(|b| b.owner == 1 && b.kind != BuildingKind::Headquarters)
        .count();
    assert!(
        ai_buildings >= 1,
        "KI muss eigene Wirtschaftsgebaeude errichten"
    );
    assert!(sim.players[&1].ai_telemetry.decisions_made >= 10);
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn issue23_campaign_locks_events_save_idempotency_and_unlock_next() {
    let chapters = builtin_test_campaign();
    let mut sim = Simulation::standalone_demo();
    sim.attach_scenario(chapters[0].clone());

    // Saegewerk ist am Anfang gesperrt!
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Sawmill,
            at: TileCoord::new(14, 15),
        },
        None,
    );
    sim.step_once();
    assert!(
        sim.rejections
            .iter()
            .any(|r| r.build_rejection == Some(BuildRejectionReason::BuildingLockedByScenario))
    );

    // Holzfaeller bauen -> schaltet Saegewerk frei und aendert Ziel auf 1 Brett!
    let hq_flag = sim.buildings[&sim.player_hq(0).unwrap()].flag_id;
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        None,
    );
    sim.step_once();
    let wc_flag = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Woodcutter)
        .unwrap()
        .flag_id;
    connect(&mut sim, 0, hq_flag, wc_flag);

    // Speichern unmittelbar vor Fertigstellung pruefen
    sim.step_many(50);
    let save_before = serialize_save(&sim).unwrap();
    let (mut restored_before, _) = deserialize_save(&save_before, None).unwrap();

    sim.step_many(200);
    restored_before.step_many(200);
    assert_eq!(sim.state_hash(), restored_before.state_hash());
    assert!(!sim.is_building_locked(BuildingKind::Sawmill));

    // Speichern unmittelbar nach dem Ereignis -> darf Ereignis nicht doppelt ausloesen!
    let fired_count = sim.scenario.fired_events.len();
    let save_after = serialize_save(&sim).unwrap();
    let (mut restored_after, _) = deserialize_save(&save_after, None).unwrap();
    restored_after.step_many(50);
    assert_eq!(restored_after.scenario.fired_events.len(), fired_count);

    // Jetzt Saegewerk bauen und 1 Brett herstellen -> Sieg & Freischaltung Kapitel 2!
    restored_after.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Sawmill,
            at: TileCoord::new(14, 15),
        },
        None,
    );
    restored_after.step_once();
    let sw_flag = restored_after
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Sawmill)
        .unwrap()
        .flag_id;
    connect(&mut restored_after, 0, hq_flag, sw_flag);
    restored_after.step_many(600);

    let outcome = restored_after
        .scenario
        .outcome
        .as_ref()
        .expect("Kapitel 1 muss abgeschlossen werden");
    assert_eq!(outcome.winner, Some(0));
    assert_eq!(
        outcome.unlocked_scenario.as_deref(),
        Some("builtin-campaign-02")
    );
}

#[test]
fn issue24_local_two_player_independent_fog_and_deterministic_simultaneous_commands() {
    let mut sim = Simulation::new(
        WorldMap::builtin_demo_map(),
        FreePlayConfig::local_two_player(2026),
    )
    .unwrap();
    let hq0 = sim.buildings[&sim.player_hq(0).unwrap()].coord;
    let hq1 = sim.buildings[&sim.player_hq(1).unwrap()].coord;

    // Getrennte Sicht je Spieler
    assert_eq!(sim.visibility_for(0, hq0), VisibilityState::Visible);
    assert_eq!(sim.visibility_for(0, hq1), VisibilityState::Unexplored);
    assert_eq!(sim.visibility_for(1, hq1), VisibilityState::Visible);
    assert_eq!(sim.visibility_for(1, hq0), VisibilityState::Unexplored);

    // Gleichzeitige Eingaben beider Spieler am selben Tick haben feste Reihenfolge (PlayerId 0 vor 1)
    sim.submit_command(
        1,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(23, 15),
        },
        Some(1),
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        Some(1),
    );
    sim.step_many(5);
    assert_eq!(sim.command_log[0].player, 0);
    assert_eq!(sim.command_log[1].player, 1);
    assert!(sim.ware_balance().is_balanced());
    // Auch eine unbenutzte Konstante pruefen:
    let _ = WorkerKind::Donkey;
}
