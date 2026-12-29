//! Integrationstests fuer Meilenstein M3 (Issues #12, #13, #14, #16):
//! - Mehrfach-Uebergaben ueber >= 3 Wegabschnitte & strenge Warenbilanz (#12)
//! - Baustellen, Abbruch/Abriss/Neubau (#13)
//! - Vertikaler Spieltest: Vom Baum ueber das Saegewerk zur Baustelle inkl. Wegabriss (#14)
//! - Spielstand mitten in einer Uebergabe + 5000-Tick-Vergleich & Fehlerschutz (#16)

use s2_sim::Simulation;
use s2_sim::economy::BuildingState;
use s2_sim::save::{SaveError, deserialize_save, serialize_save};
use s2_sim::types::{BuildingKind, PlayerCommand, TileCoord, WareKind};

fn connect(sim: &mut Simulation, from_flag: u32, to_flag: u32) {
    let goal = sim.roads.flags[&to_flag].coord;
    let steps = sim
        .roads
        .find_ground_path_steps(&sim.map, 0, from_flag, goal)
        .expect("Weg zwischen Fahnen");
    sim.submit_command(0, PlayerCommand::BuildRoad { from_flag, steps }, None);
    sim.step_once();
}

#[test]
fn issue12_three_hop_delivery_conservation_and_stress() {
    let mut sim = Simulation::standalone_demo();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id; // (12, 16)

    // Zwei Zwischenfahnen anlegen -> 3 Wegabschnitte bis zur Baustelle bei (16, 15)
    sim.submit_command(
        0,
        PlayerCommand::PlaceFlag {
            at: TileCoord::new(13, 18),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceFlag {
            at: TileCoord::new(15, 18),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Sawmill,
            at: TileCoord::new(15, 15),
        },
        None,
    );
    sim.step_once();

    let f_mid1 = sim
        .roads
        .flags
        .values()
        .find(|f| f.coord == TileCoord::new(13, 18))
        .unwrap()
        .id;
    let f_mid2 = sim
        .roads
        .flags
        .values()
        .find(|f| f.coord == TileCoord::new(15, 18))
        .unwrap()
        .id;
    let saw_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Sawmill)
        .unwrap()
        .id;
    let saw_flag = sim.buildings[&saw_id].flag_id;

    connect(&mut sim, hq_flag, f_mid1);
    connect(&mut sim, f_mid1, f_mid2);
    connect(&mut sim, f_mid2, saw_flag);

    let route = sim.roads.find_route(hq_flag, saw_flag, false).unwrap();
    assert_eq!(route.len(), 3, "Mindestens 3 Wegabschnitte erforderlich");

    // Schrittweise pruefen, dass die Warenbilanz nach JEDEM Schritt exakt stimmt!
    let mut saw_intermediate_flag = false;
    for _ in 0..300 {
        sim.step_once();
        assert!(
            sim.ware_balance().is_balanced(),
            "Warenbilanz verletzt bei Tick {}: {:?}",
            sim.tick,
            sim.ware_balance()
        );
        if !sim.roads.flags[&f_mid1].wares.is_empty() || !sim.roads.flags[&f_mid2].wares.is_empty()
        {
            saw_intermediate_flag = true;
        }
        if matches!(sim.buildings[&saw_id].state, BuildingState::Active { .. }) {
            break;
        }
    }

    assert!(
        saw_intermediate_flag,
        "Zwischenlagerung an Zwischenfahnen muss stattgefunden haben"
    );
    assert!(matches!(
        sim.buildings[&saw_id].state,
        BuildingState::Active { .. }
    ));
    sim.roads.verify_integrity(&sim.map).unwrap();
}

#[test]
fn issue13_cancel_demolish_and_rebuild_frees_site_and_reservations() {
    let mut sim = Simulation::standalone_demo();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;
    let site = TileCoord::new(8, 15);

    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: site,
        },
        None,
    );
    sim.step_once();
    let bid = sim.buildings.values().find(|b| b.coord == site).unwrap().id;
    let bflag = sim.buildings[&bid].flag_id;
    connect(&mut sim, hq_flag, bflag);

    // Waehrend Material unterwegs ist -> Baustelle abbrechen!
    sim.step_many(10);
    sim.submit_command(
        0,
        PlayerCommand::DemolishBuilding { building_id: bid },
        None,
    );
    sim.step_many(60);
    assert!(sim.ware_balance().is_balanced());
    assert!(sim.map.tile(site).unwrap().building_id.is_none());

    // Direkt am selben Platz neu bauen muss funktionieren!
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: site,
        },
        None,
    );
    sim.step_once();
    assert!(sim.map.tile(site).unwrap().building_id.is_some());
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn issue14_vertical_slice_tree_to_plank_with_road_break_and_forester() {
    // Vertikaler Spieltest (Issue #14):
    // Startbestand in standalone_demo() hat 7 Bretter und 0 Holzstaemme.
    // Holzfaeller (2) + Forsthaus (2) + Saegewerk (2) = 6 Bretter -> nur noch 1 Brett uebrig!
    // Fuer das letzte Gebaeude (Steinbruch, 2 Bretter) MUSS also mindestens 1 neues Brett gesaegt werden!
    let mut sim = Simulation::standalone_demo();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;

    // 1. Holzfaeller (nah am Westwald), Forsthaus, Saegewerk platzieren
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Forester,
            at: TileCoord::new(8, 18),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Sawmill,
            at: TileCoord::new(14, 15),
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
    let fo_flag = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Forester)
        .unwrap()
        .flag_id;
    let sw_flag = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Sawmill)
        .unwrap()
        .flag_id;

    connect(&mut sim, hq_flag, wc_flag);
    connect(&mut sim, wc_flag, fo_flag);
    connect(&mut sim, hq_flag, sw_flag);

    // Warten bis Holzfaeller, Forsthaus und Saegewerk gebaut sind und mindestens 1 neues Brett gesaegt wurde
    let mut produced_plank = false;
    for _ in 0..800 {
        sim.step_once();
        if sim.players[&0]
            .produced_totals
            .get(&WareKind::Plank)
            .copied()
            .unwrap_or(0)
            >= 1
        {
            produced_plank = true;
            break;
        }
    }
    assert!(
        produced_plank,
        "Saegewerk muss mindestens ein neues Brett aus gefaelltem Holz herstellen"
    );
    assert!(
        sim.players[&0]
            .produced_totals
            .get(&WareKind::Wood)
            .copied()
            .unwrap_or(0)
            >= 1
    );

    // Jetzt das finale Gebaeude (Steinbruch, 2 Bretter) platzieren, Weg anschliessen, kurz unterbrechen, wieder anschliessen!
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Quarry,
            at: TileCoord::new(13, 19),
        },
        None,
    );
    sim.step_once();
    let q_id = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Quarry)
        .unwrap()
        .id;
    let q_flag = sim.buildings[&q_id].flag_id;
    connect(&mut sim, hq_flag, q_flag);

    // Kurz laufen, dann Weg zum Steinbruch unterbrechen -> Bau bleibt stehen
    sim.step_many(5);
    let q_road = sim
        .roads
        .roads
        .values()
        .find(|r| r.flag_a == q_flag || r.flag_b == q_flag)
        .unwrap()
        .id;
    sim.submit_command(0, PlayerCommand::RemoveRoad { road_id: q_road }, None);
    sim.step_many(80);
    assert!(
        matches!(
            sim.buildings[&q_id].state,
            BuildingState::UnderConstruction { .. }
        ),
        "Ohne Strasse darf die Baustelle nicht fertig werden"
    );

    // Wieder anschliessen -> Baustelle erhaelt neues Brett und wird fertig!
    connect(&mut sim, hq_flag, q_flag);
    sim.step_many(400);
    assert!(
        matches!(sim.buildings[&q_id].state, BuildingState::Active { .. }),
        "Nach Wiederanschluss muss das finale Gebaeude mit dem gesaegten Brett fertig gebaut werden"
    );
    assert!(sim.ware_balance().is_balanced());
}

#[test]
fn issue16_save_mid_handoff_matches_uninterrupted_5000_ticks_and_rejects_corruption() {
    let mut sim = Simulation::standalone_demo();
    let hq_id = sim.player_hq(0).unwrap();
    let hq_flag = sim.buildings[&hq_id].flag_id;

    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        None,
    );
    sim.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Sawmill,
            at: TileCoord::new(14, 15),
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
    let sw_flag = sim
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Sawmill)
        .unwrap()
        .flag_id;
    connect(&mut sim, hq_flag, wc_flag);
    connect(&mut sim, hq_flag, sw_flag);

    // Bis mitten in den aktiven Warentransport vorspulen
    sim.step_many(18);
    assert!(
        !sim.wares.is_empty(),
        "Spielstand wird mitten in einer laufenden Warenuebergabe erstellt"
    );

    let save_json = serialize_save(&sim).unwrap();
    // Export darf keine binaeren Originaldaten enthalten
    assert!(!save_json.contains("WORLD_V1.0"));

    // Pruefe Schutz gegen Beschaedigung und falsche Kartenversion
    let tampered = save_json.replacen(
        &format!("\"tick\": {}", sim.tick),
        &format!("\"tick\": {}", sim.tick + 1),
        1,
    );
    assert_ne!(tampered, save_json);
    assert!(matches!(
        deserialize_save(&tampered, None),
        Err(SaveError::ChecksumMismatch | SaveError::ParseFailed(_))
    ));
    assert!(matches!(
        deserialize_save(&save_json, Some("andere:karte")),
        Err(SaveError::MapMismatch { .. })
    ));

    // Reproduzierbarkeitsvergleich ueber 5.000 weitere Schritte!
    let (mut loaded, map_ref) = deserialize_save(&save_json, Some(&sim.map.source_id)).unwrap();
    assert!(!map_ref.requires_local_import);

    sim.step_many(5_000);
    loaded.step_many(5_000);
    assert_eq!(
        sim.state_hash(),
        loaded.state_hash(),
        "Geladener Spielstand muss nach 5.000 Schritten exakt mit dem ununterbrochenen Lauf uebereinstimmen"
    );
}
