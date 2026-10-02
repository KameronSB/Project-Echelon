use super::*;
use crate::{DefensivePolicy, FrontageCoverageCondition};

fn map() -> MicroHexMap {
    ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
        .expect("bounded fixture map")
}

#[test]
fn defensive_encounter_builds_exact_fresh_rosters_commands_and_unchanged_map() {
    for case in DefensiveEncounterCase::ALL {
        let original_map = map();
        let encounter = build_defensive_encounter(original_map.clone(), case).unwrap();
        assert_eq!(encounter.state.map(), &original_map);
        assert_eq!(encounter.state.clock().elapsed(), SimTick::ZERO);
        assert_eq!(
            encounter
                .state
                .units()
                .filter(|unit| unit.role() == UnitRole::Headquarters)
                .count(),
            2
        );
        let expected = if case == DefensiveEncounterCase::Overextended {
            3
        } else {
            9
        };
        assert_eq!(
            encounter
                .state
                .effective_operational_manoeuvre_battalion_ids(encounter.player_formation)
                .len(),
            expected
        );
        let operation = encounter
            .state
            .defensive_operation(encounter.source)
            .unwrap();
        assert_eq!(operation.intent.policy, DefensivePolicy::PreserveLine);
        assert_eq!(operation.participants.len(), expected);
        assert!(
            operation
                .participants
                .iter()
                .all(|id| encounter.state.unit(*id).unwrap().role() == UnitRole::Battalion)
        );
        for unit in encounter.state.units() {
            assert_eq!(unit.strength(), unit.maximum_strength());
            assert_eq!(unit.organisation(), unit.maximum_organisation());
        }
        assert!(encounter.opening_commands.iter().all(|command| {
            encounter
                .state
                .command_belongs_to_faction(FactionId::SideB, command)
        }));
        assert_eq!(
            encounter.opening_commands.len(),
            encounter.opening_results.len()
        );
    }
}

#[test]
fn defensive_encounter_diagnostic_reads_and_tick_batching_preserve_exact_authority() {
    for case in DefensiveEncounterCase::ALL {
        let encounter = build_defensive_encounter(map(), case).unwrap();
        let mut observed = encounter.state.clone();
        let mut unobserved = encounter.state;
        for _ in 0..120 {
            let before = observed.clone();
            let work = observed.work_diagnostics();
            let first = observe_defensive_encounter(&observed, encounter.source);
            assert_eq!(
                observe_defensive_encounter(&observed, encounter.source),
                first
            );
            assert_eq!(observed, before);
            assert_eq!(
                observed.work_diagnostics(),
                work,
                "passive observation ran solver work"
            );
            observed.advance_one_tick();
            observed.validate_combat_indexes().unwrap();
            observed.validate_movement_order_index().unwrap();
        }
        unobserved.advance_ticks(120);
        assert_eq!(observed, unobserved, "case {}", case.slug());
    }
}

#[test]
fn defensive_encounter_reinforcement_has_an_actual_empty_cell_then_physical_arrival() {
    let mut encounter =
        build_defensive_encounter(map(), DefensiveEncounterCase::Reinforcement).unwrap();
    let target = encounter.focus;
    assert!(encounter.state.occupants_at(target).is_empty());
    let mut decision = None;
    let mut arrival = None;
    for _ in 0..160 {
        encounter.state.advance_one_tick();
        let observation = observe_defensive_encounter(&encounter.state, encounter.source);
        if let Some(position) = observation.physical.as_ref().and_then(|physical| {
            physical
                .positions
                .iter()
                .find(|position| position.coordinate == target)
        }) {
            if position.primary.is_none() && position.incoming.is_some() {
                decision.get_or_insert(observation.tick);
            }
            if position.primary.is_some() {
                arrival.get_or_insert(observation.tick);
            }
        }
        if arrival.is_some() {
            break;
        }
    }
    assert!(
        decision.is_some(),
        "must report movement before physical arrival"
    );
    assert!(
        arrival.is_some_and(|tick| tick > decision.unwrap()),
        "decision {decision:?}, arrival {arrival:?}"
    );
}

#[test]
fn defensive_encounter_overextended_never_counts_one_holder_at_two_physical_positions() {
    let mut encounter =
        build_defensive_encounter(map(), DefensiveEncounterCase::Overextended).unwrap();
    let mut saw_shortage = false;
    for _ in 0..40 {
        encounter.state.advance_one_tick();
        if let Some(physical) = encounter
            .state
            .physical_frontage_observation(encounter.source)
        {
            let ids = physical
                .positions
                .iter()
                .filter_map(|position| position.primary)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(physical.occupied(), ids.len());
            assert!(physical.occupied() + physical.incoming() <= 3);
            saw_shortage |= physical.empty() > 0;
        }
    }
    assert!(saw_shortage);
}

#[test]
fn defensive_encounter_manual_movement_is_excluded_from_holder_and_incoming_credit() {
    let mut encounter = build_defensive_encounter(map(), DefensiveEncounterCase::Adequate).unwrap();
    let manual = UnitId::new(1003);
    let command = GameCommand::ReplaceMovementPlan {
        unit_id: manual,
        destination: MicroHexCoord::new(-4, -3),
    };
    assert!(matches!(
        encounter
            .state
            .apply_faction_command(FactionId::SideA, &command),
        Ok(CommandResult::MovementPlanReplaced { .. })
    ));
    let issued_at = encounter.state.order(manual).unwrap().issued_at();
    let destination = encounter.state.order(manual).unwrap().destination();
    for _ in 0..5 {
        encounter.state.advance_one_tick();
        let physical = encounter
            .state
            .physical_frontage_observation(encounter.source)
            .unwrap();
        assert!(
            physical
                .positions
                .iter()
                .all(|position| position.primary != Some(manual)
                    && position.incoming != Some(manual))
        );
        assert_eq!(
            encounter.state.order(manual).unwrap().source(),
            MovementPlanSource::Direct
        );
        // Executable-route revisions may advance normally. Ownership, intent
        // and admission time prove defence did not replace the manual queue.
        assert_eq!(
            encounter.state.order(manual).unwrap().issued_at(),
            issued_at
        );
        assert_eq!(
            encounter.state.order(manual).unwrap().destination(),
            destination
        );
    }
}

#[test]
fn defensive_encounter_committed_attack_is_not_available_physical_defence() {
    let mut encounter = build_defensive_encounter(map(), DefensiveEncounterCase::Adequate).unwrap();
    let enemy_target = MicroHexCoord::new(1, -3);
    encounter
        .state
        .apply_faction_command(
            FactionId::SideB,
            &GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(2001),
                destination: enemy_target,
                append: false,
            },
        )
        .unwrap();
    for _ in 0..100 {
        if encounter.state.unit(UnitId::new(2001)).unwrap().position() == enemy_target {
            break;
        }
        encounter.state.advance_one_tick();
    }
    assert_eq!(
        encounter.state.unit(UnitId::new(2001)).unwrap().position(),
        enemy_target
    );
    let attacker = encounter
        .state
        .units()
        .find(|unit| {
            unit.faction() == FactionId::SideA
                && unit.role() == UnitRole::Battalion
                && unit.position().distance_to(enemy_target) == 1
        })
        .expect("a physical holder remains adjacent to the staged enemy")
        .id();
    encounter
        .state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::IssueAttackOrder {
                attacker_ids: vec![attacker],
                target: enemy_target,
            },
        )
        .unwrap();
    assert!(encounter.state.engagement_for_unit(attacker).is_some());
    encounter.state.advance_one_tick();
    let physical = encounter
        .state
        .physical_frontage_observation(encounter.source)
        .unwrap();
    assert!(
        physical
            .positions
            .iter()
            .all(|position| position.primary != Some(attacker)
                && position.incoming != Some(attacker))
    );
    encounter.state.validate_combat_indexes().unwrap();
}

/// V3 is a separately generated local package, deliberately not a dependency of
/// ordinary workspace tests. This explicit test fails if it is unavailable.
#[test]
#[ignore = "requires the existing external Northern Italy V3 package"]
fn defensive_encounter_italy_v3_replacement_holds_while_original_holder_is_routed() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../map-generation/output/northern-italy-v3");
    let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    let mut failures = Vec::new();
    for case in [
        DefensiveEncounterCase::Adequate,
        DefensiveEncounterCase::Reinforcement,
    ] {
        let mut encounter = build_defensive_encounter(imported.map.clone(), case).unwrap();
        let original = UnitId::new(1003);
        let replacement = UnitId::new(1006);
        let mut replacement_arrived = false;
        let mut protected_ticks = 0;
        for _ in 0..240 {
            let previous = encounter
                .state
                .defensive_operation(encounter.source)
                .unwrap()
                .clone();
            encounter.state.advance_one_tick();
            let incoming = encounter.state.unit(replacement).unwrap();
            replacement_arrived |= incoming.position() == encounter.focus;
            if replacement_arrived
                && incoming.is_organised_combat_unit()
                && !encounter
                    .state
                    .unit(original)
                    .unwrap()
                    .is_organised_combat_unit()
            {
                protected_ticks += 1;
                let physical = encounter
                    .state
                    .physical_frontage_observation(encounter.source)
                    .unwrap();
                let target = physical
                    .positions
                    .iter()
                    .find(|position| position.coordinate == encounter.focus)
                    .unwrap();
                if target.primary.is_none() {
                    let current = encounter
                        .state
                        .defensive_operation(encounter.source)
                        .unwrap();
                    failures.push(format!(
                        "{} at tick {}: arrived replacement must retain physical defence while the original holder is routed; position={target:?}; original={:?}; replacement={incoming:?}; order={:?}; previous reserves={:?}, surplus={:?}, assignments={:?}, retained={:?}, responses={:?}; current reserves={:?}, surplus={:?}, assignments={:?}, retained={:?}, responses={:?}",
                        case.slug(), encounter.state.clock().elapsed().value(),
                        encounter.state.unit(original), encounter.state.order(replacement),
                        previous.reserves, previous.surplus, previous.coverage_assignments,
                        previous.retained_until, previous.responses, current.reserves,
                        current.surplus, current.coverage_assignments, current.retained_until,
                        current.responses,
                    ));
                    break;
                }
            }
        }
        assert!(
            protected_ticks > 0,
            "{} must exercise a real replacement while its original holder is routed",
            case.slug()
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "requires the existing external Northern Italy V3 package"]
fn defensive_encounter_italy_v3_three_cases_preserve_loaded_geography_and_authority() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../map-generation/output/northern-italy-v3");
    let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
    assert_eq!(imported.metadata["candidate"]["scenario_version"], 3);
    for case in DefensiveEncounterCase::ALL {
        let mut encounter = build_defensive_encounter(imported.map.clone(), case).unwrap();
        let mut unobserved = encounter.state.clone();
        let mut contact = false;
        let mut shortage = false;
        let mut arrival = None;
        let initial = observe_defensive_encounter(&encounter.state, encounter.source);
        let mut decision = initial
            .physical
            .as_ref()
            .and_then(|physical| {
                physical
                    .positions
                    .iter()
                    .find(|position| position.coordinate == encounter.focus)
            })
            .and_then(|position| position.incoming.map(|_| SimTick::ZERO));
        let mut settled_assignments = None;
        let mut settled_work = None;
        for _ in 0..600 {
            encounter.state.advance_one_tick();
            unobserved.advance_one_tick();
            let observation = observe_defensive_encounter(&encounter.state, encounter.source);
            contact |= !observation.active_combats.is_empty();
            shortage |= observation
                .physical
                .as_ref()
                .is_some_and(|physical| physical.empty() > 0);
            assert!(
                encounter
                    .state
                    .fallback_for_source(encounter.source)
                    .is_none(),
                "PreserveLine must not invent an automatic withdrawal"
            );
            if let Some(position) = observation.physical.as_ref().and_then(|physical| {
                physical
                    .positions
                    .iter()
                    .find(|position| position.coordinate == encounter.focus)
            }) {
                if position.incoming.is_some() && position.primary.is_none() {
                    decision.get_or_insert(observation.tick);
                }
                if position.primary.is_some() {
                    arrival.get_or_insert(observation.tick);
                }
            }
            if observation.tick.value() >= 300 {
                let assignments = observation
                    .units
                    .iter()
                    .filter(|unit| unit.faction == FactionId::SideA)
                    .map(|unit| {
                        (
                            unit.unit,
                            unit.position,
                            unit.order_issued_at,
                            unit.order.map(|order| (order.2, order.3)),
                        )
                    })
                    .collect::<Vec<_>>();
                if let Some(previous) = &settled_assignments {
                    assert_eq!(
                        &assignments,
                        previous,
                        "{} must not shuttle a settled shortage",
                        case.slug()
                    );
                } else {
                    settled_assignments = Some(assignments);
                    settled_work = Some(observation.work);
                }
                let physical = observation
                    .physical
                    .as_ref()
                    .expect("settled responsibility remains observable");
                if case == DefensiveEncounterCase::Overextended {
                    assert_eq!(physical.occupied(), 3);
                    assert_eq!(physical.incoming(), 0);
                    assert!(
                        physical.empty() > 0,
                        "insufficient force cannot become invented holders"
                    );
                } else {
                    assert_eq!(
                        physical.occupied(),
                        physical.required(),
                        "adequate force must retain all physical holders after contact"
                    );
                }
            }
            encounter.state.validate_combat_indexes().unwrap();
            encounter.state.validate_movement_order_index().unwrap();
            assert_eq!(encounter.state, unobserved);
        }
        assert_eq!(encounter.state.map(), &imported.map);
        if case == DefensiveEncounterCase::Overextended {
            // The finite script legitimately enters undefended gaps. It need
            // not manufacture a fight when no defender can cover that position.
            assert!(shortage);
            for target in [MicroHexCoord::new(0, -5), MicroHexCoord::new(0, -2)] {
                assert_eq!(
                    encounter.state.control_at(target),
                    Some(TerritorialControl::Controlled(FactionId::SideB))
                );
            }
        } else {
            assert!(contact, "{} must encounter ordinary combat", case.slug());
        }
        if case == DefensiveEncounterCase::Reinforcement {
            assert!(decision.is_some());
            assert!(
                arrival.is_some_and(|tick| tick > decision.unwrap() && tick.value() <= 40),
                "decision={decision:?}, actual arrival={arrival:?}"
            );
        }
        let settled_work = encounter
            .state
            .work_diagnostics()
            .since(settled_work.unwrap());
        assert_eq!(settled_work.defensive_reconsiderations, 0);
        assert_eq!(settled_work.defensive_routes, 0);
        assert_eq!(settled_work.front_line_routes, 0);
        let observation = observe_defensive_encounter(&encounter.state, encounter.source);
        eprintln!(
            "{}: physical={:?}; coverage_gap={}; work={:?}",
            case.slug(),
            observation.physical.as_ref().map(|physical| (
                physical.required(),
                physical.occupied(),
                physical.incoming(),
                physical.empty()
            )),
            observation
                .coverage
                .as_ref()
                .map_or(0, |coverage| coverage.count(FrontageCoverageCondition::Gap)),
            observation.work
        );
    }
}
