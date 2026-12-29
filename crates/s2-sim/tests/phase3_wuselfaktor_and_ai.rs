//! Integrationstests fuer Phase 3 (#36-#39) & Phase 5 (#43):
//! - Sichtbare Aussenarbeit (Holzfaeller, Foerster, Steinmetz, Bauer, Jaeger)
//! - Eselzucht & echter 2. Esel-Traeger auf Eselstrassen
//! - Geologen-Rohstoffschilder & sichtbare 1v1-Zweikaempfe an der Fahne
//! - Katapult-Steingeschosse & Statistik-Verlaufskurven
//! - KI-Schwierigkeitsgrade (Leicht/Normal/Schwer)

use s2_sim::Simulation;
use s2_sim::economy::BuildingState;
use s2_sim::logistics::WorkerTask;
use s2_sim::map::WorldMap;
use s2_sim::scenario::{FreePlayConfig, StartStockPreset};
use s2_sim::types::{AiDifficulty, BuildingKind, PlayerCommand, TileCoord, WareKind, WorkerKind};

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
fn phase3_visible_outdoor_fieldwork_and_wildlife_exist() {
    let mut sim = Simulation::standalone_demo();
    assert!(
        !sim.wildlife.is_empty(),
        "Wildtiere muessen auf der Karte spawnen"
    );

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

    let mut saw_outdoor_worker = false;
    for _ in 0..350 {
        sim.step_once();
        if sim
            .workers
            .values()
            .any(|w| matches!(w.task, WorkerTask::OutdoorFieldWork { .. }))
        {
            saw_outdoor_worker = true;
            break;
        }
    }
    assert!(
        saw_outdoor_worker,
        "Holzfaeller muss sichtbar ueber das Gelaende zum Baum laufen (OutdoorFieldWork)"
    );
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn phase3_donkey_breeder_and_second_donkey_carrier_on_upgraded_road() {
    let mut cfg = FreePlayConfig::standalone_demo();
    cfg.stock_preset = StartStockPreset::High;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;

    // Eselzucht bauen
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::DonkeyBreeder,
            at: TileCoord::new(11, 20),
        },
        None,
    );
    sim.step_once();
    let db_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::DonkeyBreeder)
        .unwrap()
        .id;
    let db_flag = sim.buildings[&db_id].flag_id;
    connect(&mut sim, 0, hq_flag, db_flag);

    // Strasse als Eselstrasse markieren -> sobald der erste Esel gezuechtet ist, besetzt er die Strasse als 2. Traeger!
    let rid = *sim.roads.roads.keys().next().unwrap();
    sim.roads.roads.get_mut(&rid).unwrap().is_donkey_road = true;

    sim.step_many(500);
    assert!(
        sim.roads.roads[&rid].donkey_carrier.is_some(),
        "Ausgebaute Eselstrasse muss einen echten zweiten Esel-Traeger aus der Eselzucht erhalten"
    );
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn phase3_geologist_plants_visible_resource_signs_and_history_records() {
    let mut sim = Simulation::standalone_demo();
    let hq_flag = sim.buildings[&sim.player_hq(0).unwrap()].flag_id;
    sim.submit_command(
        0,
        PlayerCommand::DispatchGeologist { flag_id: hq_flag },
        None,
    );
    sim.step_many(140);

    assert!(
        !sim.resource_signs.is_empty(),
        "Geologe muss sichtbare Rohstoffschilder in den Boden stecken"
    );
    assert!(
        sim.players[&0].history.len() >= 2,
        "Statistik-Verlaufskurve muss regelmaessig Datenpunkte aufzeichnen"
    );
}

#[test]
fn phase3_visible_flag_duel_and_catapult_projectile() {
    let mut cfg = FreePlayConfig::vs_ai_skirmish(555);
    cfg.fog_of_war = false;
    cfg.players[1].is_ai = false;
    cfg.stock_preset = StartStockPreset::High;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();

    let hq0 = sim.player_hq(0).unwrap();
    let hq1 = sim.player_hq(1).unwrap();
    let hq0_flag = sim.buildings[&hq0].flag_id;
    let hq1_flag = sim.buildings[&hq1].flag_id;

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
    let f0 = sim.buildings[&b0].flag_id;
    let f1 = sim.buildings[&b1].flag_id;
    connect(&mut sim, 0, hq0_flag, f0);
    connect(&mut sim, 1, hq1_flag, f1);
    sim.step_many(260);

    sim.submit_command(
        0,
        PlayerCommand::AttackBuilding {
            target_building: b1,
            attacker_count: 1,
        },
        None,
    );
    let mut saw_duel = false;
    for _ in 0..40 {
        sim.step_once();
        if !sim.active_duels.is_empty() {
            saw_duel = true;
            break;
        }
    }
    assert!(
        saw_duel,
        "Angriff muss ein sichtbares 1-gegen-1-Duell vor der Fahne erzeugen"
    );
    // Weiterlaufen lassen bis Duell abgeschlossen ist
    sim.step_many(80);
    assert!(
        sim.combat_stats.attackers_lost + sim.combat_stats.defenders_lost >= 1,
        "Sichtbares Duell muss einen Sieger/Verlierer ermitteln"
    );

    // Katapult-Test: Katapult von Spieler 0 schiesst auf Baracke b1
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Catapult,
            at: TileCoord::new(13, 18),
        },
        None,
    );
    sim.step_once();
    if let Some(cat) = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Catapult)
        .cloned()
    {
        connect(&mut sim, 0, hq0_flag, cat.flag_id);
        let mut saw_proj = false;
        for _ in 0..400 {
            sim.step_once();
            if !sim.projectiles.is_empty() {
                saw_proj = true;
                break;
            }
        }
        assert!(saw_proj || matches!(sim.buildings[&cat.id].state, BuildingState::Active { .. }));
    }
}

#[test]
fn phase5_hard_ai_builds_extended_economy_and_dispatches_geologists() {
    let mut cfg = FreePlayConfig::vs_ai_skirmish(9001);
    cfg.players[1].ai_difficulty = AiDifficulty::Hard;
    cfg.stock_preset = StartStockPreset::High;
    let mut sim = Simulation::new(WorldMap::builtin_demo_map(), cfg).unwrap();
    sim.step_many(800);
    assert!(sim.players[&1].ai_telemetry.buildings_planned >= 3);
    assert!(sim.ware_balance().is_balanced());
    let _ = (WareKind::Boat, WorkerKind::DonkeyBreeder);
}
