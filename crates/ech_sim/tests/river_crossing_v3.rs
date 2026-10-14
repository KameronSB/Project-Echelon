//! Existing V3 canonical source witnesses. Never download/regenerate/fallback.
use ech_core::{MicroHexCoord, imported_map::ImportedMap, imported_rivers::RiverPresence};
use ech_sim::{
    FactionId, FrozenSimulation, GameCommand, GameState, MovementProfile, RiverCrossingRules,
    RiverCrossings, RoutePlan, SaveMetadata, TerritorialControl, TravelTicks, Unit, UnitId,
    decode_save, encode_save, map_fingerprint, plan_route,
};
use std::{path::PathBuf, process::Command};

fn imported() -> ImportedMap {
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    ImportedMap::load(&directory).unwrap_or_else(|error| {
        panic!(
            "existing V3 required at {}: {error}; no fallback/generation",
            directory.display()
        )
    })
}

fn crossing_fixture(imported: &ImportedMap) -> GameState {
    let mut state = GameState::new(imported.map.clone());
    state
        .set_river_crossings(
            RiverCrossings::from_imported(
                &imported.rivers,
                &imported.map,
                RiverCrossingRules::v1(),
            )
            .unwrap(),
        )
        .unwrap();
    for c in [MicroHexCoord::new(2, 0), MicroHexCoord::new(3, 0)] {
        state
            .set_control(c, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    state
        .insert_unit(Unit::new(
            UnitId::new(1),
            FactionId::SideA,
            "canonical Po crossing",
            MicroHexCoord::new(2, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state
}

#[test]
#[ignore = "requires existing V3 assets; canonical movement/unknown and save process evidence"]
fn v3_canonical_crossing_and_fresh_process_continuation() {
    let imported = imported();
    let mut state = crossing_fixture(&imported);
    let a = MicroHexCoord::new(2, 0);
    let b = MicroHexCoord::new(3, 0);
    assert_eq!(
        state.river_crossings().presence(a, b),
        RiverPresence::Present { class: 3 }
    );
    let cost = state.adjacent_travel_cost(UnitId::new(1), a, b).unwrap();
    assert_eq!(cost.river_crossing, TravelTicks::new(12));
    let RoutePlan::Found(route) =
        plan_route(&state, UnitId::new(1), b, TravelTicks::new(96)).unwrap()
    else {
        panic!("river must remain traversable");
    };
    assert_eq!(route.path(), &[a, b]);
    assert_eq!(route.total_duration(), cost.total);
    assert_eq!(
        state
            .river_crossings()
            .presence(MicroHexCoord::new(-4, 16), MicroHexCoord::new(-3, 15)),
        RiverPresence::Unresolved
    );
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(1),
        destination: b,
    });
    state.advance_ticks(5);
    assert_eq!(state.unit(UnitId::new(1)).unwrap().position(), a);
    let directory = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/river-crossing-v1/v3-process")
            },
            |root| PathBuf::from(root).join("river-crossing-v1/v3-process"),
        )
        .join(std::process::id().to_string());
    std::fs::create_dir_all(&directory).unwrap();
    for phase in ["write", "read", "read"] {
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "v3_river_save_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("ECH_V3_RIVER_PHASE", phase)
            .env("ECH_V3_RIVER_DIR", &directory)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{phase}: {} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
#[ignore = "V3 river child worker"]
fn v3_river_save_worker() {
    let Ok(phase) = std::env::var("ECH_V3_RIVER_PHASE") else {
        return;
    };
    let directory = PathBuf::from(std::env::var_os("ECH_V3_RIVER_DIR").unwrap());
    let imported = imported();
    let env =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    let mut state = if phase == "write" {
        let mut state = crossing_fixture(&imported);
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(3, 0),
        });
        state.advance_ticks(5);
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let metadata = SaveMetadata {
            name: "V3 mid crossing".into(),
            scenario: "italy-v3-rivers-v1".into(),
            map_fingerprint: map_fingerprint(&imported.map),
            content_fingerprint: env.fingerprint().into(),
            player_faction: Some(FactionId::SideA),
            objective_demo: None,
        };
        std::fs::write(
            directory.join("mid-crossing.echsave"),
            encode_save(&metadata, &snapshot).unwrap(),
        )
        .unwrap();
        state
    } else {
        let (_, snapshot) =
            decode_save(&std::fs::read(directory.join("mid-crossing.echsave")).unwrap()).unwrap();
        snapshot.restore_with_rivers(imported.map, env).unwrap()
    };
    let mut trace = Vec::new();
    for _ in 0..32 {
        state.advance_one_tick();
        trace.push(
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    let trace = trace.join("\n");
    if phase == "write" {
        std::fs::write(directory.join("expected.txt"), trace).unwrap();
    } else {
        assert_eq!(
            trace,
            std::fs::read_to_string(directory.join("expected.txt")).unwrap()
        );
    }
    assert_eq!(
        state.unit(UnitId::new(1)).unwrap().position(),
        MicroHexCoord::new(3, 0)
    );
}

#[test]
#[ignore = "requires existing V3 assets; canonical across-edge combat differential"]
fn v3_po_attack_penalty_reuses_resolution_values() {
    let imported = imported();
    let a = MicroHexCoord::new(2, 0);
    let b = MicroHexCoord::new(3, 0);
    let mut on = crossing_fixture(&imported);
    on.set_control(b, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    on.insert_unit(Unit::new(
        UnitId::new(2),
        FactionId::SideB,
        "Po defender",
        b,
        MovementProfile::ProvisionalGround,
    ))
    .unwrap();
    let mut off = GameState::new(imported.map);
    for unit in on.units() {
        off.insert_unit(unit.clone()).unwrap();
    }
    let id = UnitId::new(1);
    assert_eq!(on.unit(id).unwrap().position(), a);
    assert!(
        on.estimate_friendly_attack(&[id], b).attack_power
            < off.estimate_friendly_attack(&[id], b).attack_power
    );
    for state in [&mut on, &mut off] {
        state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![id],
            target: b,
        });
        assert!(state.active_combat_at(b).is_some());
        state.advance_ticks(4);
        state.validate_combat_indexes().unwrap();
    }
    assert!(
        on.unit(UnitId::new(2)).unwrap().organisation().value()
            > off.unit(UnitId::new(2)).unwrap().organisation().value()
    );
    assert_eq!(
        on.unit(id).unwrap().organisation(),
        off.unit(id).unwrap().organisation()
    );
}

#[test]
#[ignore = "requires existing V3 assets; ordinary commands from unchanged sandbox roster"]
fn v3_native_river_command_witness_is_reachable_from_real_roster() {
    let imported = imported();
    let env =
        RiverCrossings::from_imported(&imported.rivers, &imported.map, RiverCrossingRules::v1())
            .unwrap();
    let mut state = ech_sim::build_northern_italy_river_scenario(imported.map, env).unwrap();
    let a = MicroHexCoord::new(0, 8);
    let b = MicroHexCoord::new(1, 7);
    let original_a = state.unit(UnitId::new(1010)).unwrap().position();
    let original_b = state.unit(UnitId::new(2010)).unwrap().position();
    assert_eq!(
        state.river_crossings().presence(a, b),
        RiverPresence::Present { class: 3 }
    );
    for (step, (id, destination)) in [(1010, a), (1010, b), (1010, a), (2010, b)]
        .into_iter()
        .enumerate()
    {
        let id = UnitId::new(id);
        let result = state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: id,
            destination,
            append: false,
        });
        assert!(
            matches!(
                result,
                ech_sim::CommandResult::DestinationIntentSet {
                    immediate_contact: None,
                    ..
                }
            ),
            "step {step}: {result:?}"
        );
        if matches!(step, 1 | 2) {
            let expected = if step == 1 { [a, b] } else { [b, a] };
            assert_eq!(
                state
                    .order(id)
                    .unwrap()
                    .active_route()
                    .unwrap()
                    .route()
                    .path(),
                &expected
            );
        }
        for _ in 0..4096 {
            if state.unit(id).unwrap().position() == destination {
                break;
            }
            state.advance_one_tick();
            assert!(
                state.engagement_for_unit(id).is_none(),
                "unexpected contact on step {step}"
            );
        }
        assert_eq!(
            state.unit(id).unwrap().position(),
            destination,
            "step {step} did not arrive: {:?}",
            state.order(id)
        );
    }
    assert_ne!(original_a, a);
    assert_ne!(original_b, b);
    let result = state.apply_command(&GameCommand::IssueAdvanceTo {
        unit_id: UnitId::new(1010),
        destination: b,
        append: false,
    });
    assert!(
        matches!(
            result,
            ech_sim::CommandResult::DestinationIntentSet {
                immediate_contact: Some(_),
                ..
            }
        ),
        "normal Po attack: {result:?}"
    );
    assert!(state.engagement_for_unit(UnitId::new(1010)).is_some());
    assert_eq!(
        state.river_crossings().attack_remaining_basis_points(a, b),
        5500
    );
    state.validate_combat_indexes().unwrap();
    println!(
        "unchanged sandbox: A1010 {original_a:?} -> {a:?} -> {b:?} -> {a:?}; B2010 {original_b:?} -> {b:?}; A1010 across-Po attack admitted at tick {}",
        state.clock().elapsed()
    );
}
