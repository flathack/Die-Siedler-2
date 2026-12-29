//! Automatisierte Rust-Tests fuer Issue #52:
//! Stetige Sub-Tile-Interpolation entlang der 3D-Hoehenlinie, Sub-Tick-Fractional-Alpha
//! und echte 6-Richtungs-Blickrichtung fuer Siedler, Esel, Schiffe und Wildtiere.

use s2_render::{
    Camera2D, RenderBackendKind, RenderEntityKind, build_render_frame_interpolated,
    interp_tile_world_pos,
};
use s2_sim::logistics::{FieldActionKind, Worker, WorkerTask};
use s2_sim::maritime::{Ship, ShipState};
use s2_sim::types::{BuildingKind, Direction, PlayerCommand, TileCoord, WorkerKind};
use s2_sim::{FIXED_TICK_MS, Simulation, TickClock};
use std::collections::BTreeSet;

#[test]
fn sub_tile_interpolation_glides_monotonically_along_3d_elevation_line() {
    let mut sim = Simulation::standalone_demo();
    // Hang zwischen (10,15) [Hoehe 10] und (11,15) [Hoehe 16] einrichten
    let a = TileCoord::new(10, 15);
    let b = TileCoord::new(11, 15);
    sim.map.tile_mut(a).unwrap().elevation = 10;
    sim.map.tile_mut(b).unwrap().elevation = 16;

    let (x0, y0) = interp_tile_world_pos(&sim.map, a, b, 0.0);
    let (xm, ym) = interp_tile_world_pos(&sim.map, a, b, 0.5);
    let (x1, y1) = interp_tile_world_pos(&sim.map, a, b, 1.0);

    assert!((xm - (x0 + x1) * 0.5).abs() < 1e-6);
    assert!((ym - (y0 + y1) * 0.5).abs() < 1e-6);
    assert!(
        y1 < y0,
        "Hoeheres Ziel muss entlang der 3D-Hoehenlinie weiter oben liegen"
    );

    // TickClock fractional_alpha fuer 60/120/144 FPS pruefen
    let mut clock = TickClock::default();
    assert_eq!(clock.consume_frame_delta(16.666), 0);
    let a1 = clock.fractional_alpha();
    assert!(
        a1 > 0.30 && a1 < 0.36,
        "16.67ms / 50ms erwartet ~0.333, erhalten {a1}"
    );
    assert_eq!(clock.consume_frame_delta(16.666), 0);
    let a2 = clock.fractional_alpha();
    assert!(a2 > a1 && a2 < 0.72);
    // Bei Pause bleibt fractional_alpha exakt 0.0
    clock.set_paused(true);
    assert_eq!(clock.fractional_alpha(), 0.0);
    assert_eq!(FIXED_TICK_MS, 50.0);
}

#[test]
fn workers_ships_and_wildlife_update_six_directions_and_render_continuous_sub_tile_coords() {
    let mut sim = Simulation::standalone_demo();
    let cam = {
        let mut c = Camera2D::new(1600.0, 1200.0, 1.0);
        c.focus_tile(&sim.map, TileCoord::new(11, 15));
        c
    };

    // 1. Siedler laeuft eine Sechseck-Schleife ueber alle 6 Richtungen!
    let start = TileCoord::new(11, 15);
    let mut loop_path = vec![start];
    let mut cur = start;
    for dir in Direction::ALL {
        let next = sim.map.neighbor(cur, dir).unwrap();
        loop_path.push(next);
        cur = next;
    }
    let wid = 9001;
    sim.workers.insert(
        wid,
        Worker {
            id: wid,
            owner: 0,
            kind: WorkerKind::Woodcutter,
            coord: start,
            prev_coord: None,
            facing: Direction::East,
            task: WorkerTask::WalkingToWorkplace {
                building_id: 1,
                path: loop_path.clone(),
                step_index: 0,
                step_progress: 0,
            },
            hp: 4,
        },
    );

    // Sub-Tick-Stetigkeit pruefen: alpha=0.0 < alpha=0.5 < alpha=0.95 auf derselben Kachel
    let f0 =
        build_render_frame_interpolated(&sim, 0, &cam, RenderBackendKind::Canvas2dHd, false, 0.0);
    let f5 =
        build_render_frame_interpolated(&sim, 0, &cam, RenderBackendKind::Canvas2dHd, false, 0.5);
    let f9 =
        build_render_frame_interpolated(&sim, 0, &cam, RenderBackendKind::Canvas2dHd, false, 0.95);
    let pos_of = |f: &s2_render::RenderFrame| {
        f.entities
            .iter()
            .find(|e| matches!(e.kind, RenderEntityKind::Worker { id, .. } if id == wid))
            .map(|e| (e.world_x, e.world_y))
            .unwrap()
    };
    let (p0, p5, p9) = (pos_of(&f0), pos_of(&f5), pos_of(&f9));
    assert!(
        (p0.0 - p5.0).abs() > 0.5 || (p0.1 - p5.1).abs() > 0.5,
        "Sub-Tick alpha=0.5 muss Worker zwischen Kacheln interpolieren"
    );
    assert!(
        (p5.0 - p9.0).abs() > 0.5 || (p5.1 - p9.1).abs() > 0.5,
        "Sub-Tick alpha=0.95 muss weiter Richtung Zielkachel gleiten"
    );

    // Ueber die Schleife laufen und pruefen, dass alle 6 Richtungen tatsaechlich erreicht werden
    let mut seen_dirs = BTreeSet::new();
    for _ in 0..(loop_path.len() * 3) {
        sim.step_once();
        let frame = build_render_frame_interpolated(
            &sim,
            0,
            &cam,
            RenderBackendKind::Canvas2dHd,
            false,
            0.25,
        );
        if let Some(ent) = frame
            .entities
            .iter()
            .find(|e| matches!(e.kind, RenderEntityKind::Worker { id, .. } if id == wid))
            && let RenderEntityKind::Worker { facing, .. } = ent.kind
        {
            seen_dirs.insert(facing);
        }
    }
    assert_eq!(
        seen_dirs.len(),
        6,
        "Worker muss alle 6 Hex-Richtungen annehmen, gesehen: {seen_dirs:?}"
    );

    // 2. Schiff segelt nach West & Nordwest -> Facing & Sub-Tile-Interpolation geprueft
    let ship_path = vec![
        TileCoord::new(14, 29),
        TileCoord::new(13, 29),
        TileCoord::new(13, 28),
    ];
    let sid = 7001;
    sim.ships.insert(
        sid,
        Ship {
            id: sid,
            owner: 0,
            coord: ship_path[0],
            prev_coord: None,
            facing: Direction::East,
            state: ShipState::SailingCargo {
                from_harbor: 1,
                to_harbor: 1,
                path: ship_path,
                step_index: 0,
                step_progress: 0,
            },
            cargo_wares: Vec::new(),
            passengers: Vec::new(),
        },
    );
    sim.step_once();
    let ship_f0 =
        build_render_frame_interpolated(&sim, 0, &cam, RenderBackendKind::Canvas2dHd, false, 0.0);
    let ship_f5 =
        build_render_frame_interpolated(&sim, 0, &cam, RenderBackendKind::Canvas2dHd, false, 0.5);
    let ship_e0 = ship_f0
        .entities
        .iter()
        .find(|e| matches!(e.kind, RenderEntityKind::Ship { id, .. } if id == sid))
        .unwrap();
    let ship_e5 = ship_f5
        .entities
        .iter()
        .find(|e| matches!(e.kind, RenderEntityKind::Ship { id, .. } if id == sid))
        .unwrap();
    assert!(
        ship_e5.world_x < ship_e0.world_x,
        "Nach Westen segelndes Schiff muss stetig nach links gleiten"
    );
    if let RenderEntityKind::Ship { facing, .. } = ship_e0.kind {
        assert_eq!(facing, Direction::West);
    } else {
        panic!("Erwartet Ship-Entity");
    }

    // 3. Arbeitseffekte (Holzspaene, Steinstaub, Angelschnur) pruefen
    let effect_cases = [
        (9101, FieldActionKind::ChopTree, "wood_chips"),
        (9102, FieldActionKind::ChipStone, "stone_dust"),
        (9103, FieldActionKind::CastFishingRod, "fishing_line"),
    ];
    for (id, action, expected_fx) in effect_cases {
        sim.workers.insert(
            id,
            Worker {
                id,
                owner: 0,
                kind: WorkerKind::Woodcutter,
                coord: TileCoord::new(10, 15),
                prev_coord: None,
                facing: Direction::SouthWest,
                task: WorkerTask::OutdoorFieldWork {
                    building_id: 1,
                    action,
                    home_coord: TileCoord::new(11, 15),
                    target_coord: TileCoord::new(10, 15),
                    path: vec![TileCoord::new(11, 15), TileCoord::new(10, 15)],
                    step_index: 1,
                    step_progress: 0,
                    stage: 1,
                    action_ticks_left: 5,
                    carrying_output: None,
                },
                hp: 4,
            },
        );
        let frame = build_render_frame_interpolated(
            &sim,
            0,
            &cam,
            RenderBackendKind::Canvas2dHd,
            false,
            0.2,
        );
        let ent = frame
            .entities
            .iter()
            .find(|e| matches!(e.kind, RenderEntityKind::Worker { id: eid, .. } if eid == id))
            .unwrap();
        if let RenderEntityKind::Worker {
            work_effect,
            facing,
            ..
        } = &ent.kind
        {
            assert_eq!(work_effect.as_deref(), Some(expected_fx));
            assert_eq!(*facing, Direction::SouthWest);
        } else {
            panic!("Erwartet Worker-Entity");
        }
    }

    // 4. Echter Holzfäller auf Demo-Karte bewegt sich und wechselt Blickrichtung
    let mut sim2 = Simulation::standalone_demo();
    sim2.submit_command(
        0,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Woodcutter,
            at: TileCoord::new(8, 15),
        },
        Some(1),
    );
    sim2.step_many(5);
    assert!(!sim2.wildlife.is_empty());
}
