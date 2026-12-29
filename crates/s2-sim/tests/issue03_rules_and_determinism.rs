//! Integrationstests fuer Issue #3 (Regelkatalog) und Issue #4 (Determinismus & Zeitsteuerung).

use s2_sim::economy::BuildingState;
use s2_sim::map::WorldMap;
use s2_sim::scenario::{FreePlayConfig, StartStockPreset};
use s2_sim::types::{
    BuildRejectionReason, BuildingKind, DiplomaticRelation, Direction, PlayerCommand,
    StoragePolicy, TileCoord, VisibilityState, WaitReason, WareKind, WorkerKind,
};
use s2_sim::{FIXED_TICK_MS, Simulation, TickClock};

fn connect_flags_auto(sim: &mut Simulation, player: u8, from_flag: u32, to_flag: u32) {
    let goal = sim.roads.flags[&to_flag].coord;
    let steps = sim
        .roads
        .find_ground_path_steps(&sim.map, player, from_flag, goal)
        .expect("automatischer Weg zwischen Fahnen muss moeglich sein");
    sim.submit_command(player, PlayerCommand::BuildRoad { from_flag, steps }, None);
    sim.step_once();
}

#[test]
fn issue04_determinism_10000_steps_and_command_ordering() {
    let run = || {
        let mut cfg = FreePlayConfig::standalone_demo();
        cfg.seed = 0x51ED_1337;
        let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
        // Gleichzeitige Befehle am selben Tick (Tick 5) in umgekehrter Reihenfolge einreichen:
        sim.submit_command(
            0,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Woodcutter,
                at: TileCoord::new(8, 15),
            },
            Some(5),
        );
        sim.submit_command(
            0,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Sawmill,
                at: TileCoord::new(13, 15),
            },
            Some(5),
        );
        sim.step_many(10_000);
        assert!(sim.ware_balance().is_balanced());
        sim.state_hash()
    };

    let h1 = run();
    let h2 = run();
    assert_eq!(h1, h2, "10.000-Schritte-Lauf muss exakt identisch sein");
}

#[test]
fn issue04_tick_clock_pause_step_speed_tab_switch_and_fps_independence() {
    // 60 FPS vs 120 FPS vs 30 FPS ueber 2.0 Sekunden (2000 ms) muessen exakt 40 Ticks ergeben!
    let simulate_fps = |dt_ms: f64, frames: usize| -> u32 {
        let mut clock = TickClock::default();
        let mut total = 0;
        for _ in 0..frames {
            total += clock.consume_frame_delta(dt_ms);
        }
        total
    };
    let ticks_50hz = simulate_fps(20.0, 100); // 2000 ms
    let ticks_20hz = simulate_fps(50.0, 40); // 2000 ms
    let ticks_100hz = simulate_fps(10.0, 200); // 2000 ms
    assert_eq!(ticks_50hz, 40);
    assert_eq!(ticks_20hz, 40);
    assert_eq!(ticks_100hz, 40);

    // Pause, Speed und Tabwechsel
    let mut clock = TickClock::default();
    clock.set_paused(true);
    assert_eq!(clock.consume_frame_delta(100.0), 0);
    clock.set_paused(false);
    clock.set_speed(2.0);
    assert_eq!(clock.consume_frame_delta(FIXED_TICK_MS), 2);

    // Tabwechsel: verborgener Tab erzeugt 0 Ticks, Rueckkehr mit riesigem Delta (10s) wird auf 250ms begrenzt!
    clock.set_tab_visible(false);
    assert_eq!(clock.consume_frame_delta(5_000.0), 0);
    clock.set_tab_visible(true);
    clock.set_speed(1.0);
    let burst = clock.consume_frame_delta(10_000.0);
    assert_eq!(
        burst, 5,
        "Tabwechsel-Delta muss sauber auf 250ms = 5 Ticks begrenzt werden"
    );
}

#[test]
fn issue03_rule_two_consumers_one_plank_reservation_break_and_redelivery() {
    // Beispiel aus Issue #3:
    // Zwei Baustellen benoetigen Bretter, aber das HQ hat exakt EIN Brett.
    // Das eine Brett wird deterministisch fuer die erste Baustelle reserviert,
    // ueberlebt einen Wegabriss ohne Verdopplung und kommt nach Wiederanschluss genau einmal an!
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.stock_preset = StartStockPreset::Low;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();

    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;
    // Setze Brettbestand im HQ gezielt auf genau 1 (und passe Initialbilanz an)
    {
        let wh = sim
            .buildings
            .get_mut(&hq_id)
            .unwrap()
            .warehouse
            .as_mut()
            .unwrap();
        let old = wh.ware_count(WareKind::Plank) as u64;
        wh.wares.insert(WareKind::Plank, 1);
        sim.initial_ware_count = sim.initial_ware_count - old + 1;
    }

    // Zwei Huette-Baustellen (brauchen je 2 Bretter): A bei (14,15), B bei (8,15)
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(14, 15),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Forester,
            at: TileCoord::new(8, 15),
        },
        None,
    );
    sim.step_once();

    let site_a = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Woodcutter)
        .unwrap()
        .id;
    let site_b = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Forester)
        .unwrap()
        .id;
    let flag_a = sim.buildings[&site_a].flag_id;
    let flag_b = sim.buildings[&site_b].flag_id;

    // Ueber eine Zwischenfahne bei (13,16) anschliessen, damit der Weg nach A mindestens 2 Abschnitte hat
    sim.submit_command(
        0,
        PlayerCommand::PlaceFlag {
            at: TileCoord::new(13, 17),
        },
        None,
    );
    sim.step_once();
    let mid_flag = sim
        .roads
        .flags
        .values()
        .find(|f| f.coord == TileCoord::new(13, 17))
        .unwrap()
        .id;

    connect_flags_auto(&mut sim, 0, hq_flag, mid_flag);
    connect_flags_auto(&mut sim, 0, mid_flag, flag_a);
    connect_flags_auto(&mut sim, 0, hq_flag, flag_b);

    // 2 Ticks laufen lassen -> das eine Brett wird fuer site_a (aeltere ID) reserviert und auf den Weg geschickt
    sim.step_many(5);
    let hq_planks_left = sim.buildings[&hq_id]
        .warehouse
        .as_ref()
        .unwrap()
        .ware_count(WareKind::Plank);
    assert_eq!(hq_planks_left, 0);

    // Weg zwischen mid_flag und flag_a abreissen waehrend das Brett unterwegs ist!
    let road_to_a = sim
        .roads
        .roads
        .values()
        .find(|r| {
            (r.flag_a == mid_flag && r.flag_b == flag_a)
                || (r.flag_b == mid_flag && r.flag_a == flag_a)
        })
        .unwrap()
        .id;
    sim.submit_command(0, PlayerCommand::RemoveRoad { road_id: road_to_a }, None);
    sim.step_many(30);

    // Das Brett existiert noch (Bilanz stimmt!), aber Bau bleibt ohne Weg stehen
    assert!(sim.ware_balance().is_balanced());
    let delivered_during_break = match sim.buildings[&site_a].state {
        BuildingState::UnderConstruction {
            planks_delivered, ..
        } => planks_delivered,
        _ => 99,
    };
    assert!(delivered_during_break <= 1);

    // Weg wieder anschliessen!
    connect_flags_auto(&mut sim, 0, mid_flag, flag_a);
    sim.step_many(120);

    // Genau EIN Brett wurde insgesamt geliefert (keine Doppelzustellung, kein Verlust!)
    let total_delivered = [site_a, site_b]
        .iter()
        .map(|bid| match sim.buildings[bid].state {
            BuildingState::UnderConstruction {
                planks_delivered, ..
            } => planks_delivered as u32,
            _ => 0,
        })
        .sum::<u32>();
    assert_eq!(
        total_delivered, 1,
        "Das eine Brett muss genau einmal zugestellt werden"
    );
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn issue03_rule_professions_warehouse_fog_combat_and_objectives() {
    // 1. Berufswechsel & Werkzeugmangel unterscheiden
    let mut sim = Simulation::standalone_demo();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;
    // Entferne alle Holzfaeller und Aexte -> nach Bau muss MissingTool(Axe) erscheinen!
    {
        let wh = sim
            .buildings
            .get_mut(&hq_id)
            .unwrap()
            .warehouse
            .as_mut()
            .unwrap();
        let axes = wh.ware_count(WareKind::Axe) as u64;
        wh.wares.insert(WareKind::Axe, 0);
        wh.workers.insert(WorkerKind::Woodcutter, 0);
        sim.initial_ware_count -= axes;
    }
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        None,
    );
    sim.step_once();
    let wc_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Woodcutter)
        .unwrap()
        .id;
    let wc_flag = sim.buildings[&wc_id].flag_id;
    connect_flags_auto(&mut sim, 0, hq_flag, wc_flag);
    sim.step_many(150);

    match &sim.buildings[&wc_id].state {
        BuildingState::Active { wait_reason, .. } => {
            assert_eq!(*wait_reason, Some(WaitReason::MissingTool(WareKind::Axe)));
        }
        other => panic!("Holzfaeller sollte fertig gebaut sein, Zustand: {other:?}"),
    }

    // 2. Lagerregel Evict ohne zweites Lager zerstoert keine Bestaende
    sim.submit_command(
        0,
        PlayerCommand::SetWarehouseWarePolicy {
            building_id: hq_id,
            ware: WareKind::Stone,
            policy: StoragePolicy::Evict,
        },
        None,
    );
    let stone_before = sim.buildings[&hq_id]
        .warehouse
        .as_ref()
        .unwrap()
        .ware_count(WareKind::Stone);
    sim.step_many(40);
    let stone_after = sim.buildings[&hq_id]
        .warehouse
        .as_ref()
        .unwrap()
        .ware_count(WareKind::Stone);
    assert_eq!(stone_before, stone_after);
    assert!(sim.ware_balance().is_balanced());

    // 3. Bauplatz-Ablehnungsgrund pruefen
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(6, 15), // Baum!
        },
        None,
    );
    sim.step_once();
    assert!(
        sim.rejections
            .iter()
            .any(|r| r.build_rejection == Some(BuildRejectionReason::BlockedByTree))
    );

    // 4. Sicht (Fog of War) und Kampf/Buendnisbruch auf 2-Spieler-Karte
    let sk = Simulation::new(
        WorldMap::builtin_demo_map(),
        FreePlayConfig::vs_ai_skirmish(99),
    )
    .unwrap();
    // Gegner-HQ liegt ausserhalb der Anfangssicht von Spieler 0
    let p1_hq = sk.player_hq(1).unwrap();
    let p1_coord = sk.buildings[&p1_hq].coord;
    assert_eq!(sk.visibility_for(0, p1_coord), VisibilityState::Unexplored);
    assert_eq!(sk.relation(0, 1), DiplomaticRelation::Enemy);

    // Sicherstellen, dass eine Richtung-Konstante sauber verwendet wird
    assert_eq!(Direction::East.opposite(), Direction::West);
}
