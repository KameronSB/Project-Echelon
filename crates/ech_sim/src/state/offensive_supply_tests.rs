// Included in the established real frontline/OOB fixture module.
#[test]
fn supply_nearby_nonparticipant_depletion_wakes_and_changes_retained_defensive_power_input() {
    let mut state = line_state(-2);
    let neighbour = UnitId::new(99);
    state
        .insert_unit(Unit::new(
            neighbour,
            FactionId::SideB,
            "Unassigned observed opponent",
            MicroHexCoord::new(1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    state
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: crate::SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(-5, 0),
            output_per_cycle: 1000,
            range_cost: 24,
        }]))
        .unwrap();
    let source = create_front_line(&mut state);
    state.apply_command(&GameCommand::SetDefensiveIntent {
        issuing_faction: FactionId::SideA,
        source,
        intent: Some(crate::DefensiveIntent {
            counterattacks: false,
            ..crate::DefensiveIntent::default()
        }),
    });
    state.advance_ticks(4);
    assert!(
        !state
            .defensive_operation(source)
            .unwrap()
            .participants
            .contains(&neighbour)
    );
    assert!(!state.offensive.controllers.contains_key(&neighbour));
    let read_power = |state: &GameState| {
        state
            .defensive_operation(source)
            .unwrap()
            .last_inputs
            .as_ref()
            .unwrap()
            .units
            .iter()
            .find(|input| input.id == neighbour)
            .map(|input| input.attack_power)
            .unwrap()
    };
    let baseline_power = read_power(&state);
    let position = state.unit(neighbour).unwrap().position();
    let combat_base = state.unit(neighbour).unwrap().combat_profile();
    let mut observed_change = false;
    // Natural unconnected consumption crosses a derived attack-power quantum.
    // No position, readiness, faction, membership or Strength is changed.
    for _ in 0..240 {
        state.advance_one_tick();
        let power = state.aggregate_unit_combat_value(&[neighbour], true);
        if power < baseline_power {
            assert!(state.defensive.pending.contains(&source));
            assert_eq!(read_power(&state), baseline_power);
            state.advance_one_tick();
            assert_eq!(read_power(&state), power);
            observed_change = true;
            break;
        }
    }
    assert!(
        observed_change,
        "depletion must wake the nearby consumed attack input"
    );
    assert_eq!(state.unit(neighbour).unwrap().position(), position);
    assert_eq!(state.unit(neighbour).unwrap().combat_profile(), combat_base);
    assert_eq!(state.unit(neighbour).unwrap().strength().value(), 100);
    assert_eq!(state.unit(neighbour).unwrap().organisation().value(), 100);
    state.validate_combat_indexes().unwrap();
}

#[test]
fn supply_phase_preserves_manual_orders_and_retained_failed_contact_latch() {
    let mut state = line_state(-2);
    state
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: crate::SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(-5, 0),
            output_per_cycle: 1,
            range_cost: 24,
        }]))
        .unwrap();
    let source = create_front_line(&mut state);
    let id = create_objective(&mut state, source);
    execution_command(&mut state, id, ExecutionAction::Execute);
    let failed = MicroHexCoord::new(1, 0);
    // A retained failed contact is explicit authority, not a disposable cache.
    // Establish that historical input for this narrow supply-phase unit test.
    state
        .offensive
        .records
        .get_mut(&id)
        .unwrap()
        .execution
        .failed_contacts
        .insert(failed);
    let admitted = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: BATTALION_A,
        destination: MicroHexCoord::new(-3, 0),
    });
    assert!(
        matches!(admitted, CommandResult::MovementPlanReplaced { .. }),
        "{admitted:?}"
    );
    let manual = state.order(BATTALION_A).unwrap().clone();
    let intents = state.destination_intents.clone();
    // Isolate the supply phase from ordinary movement progress and planners.
    for _ in 0..4 {
        state.clock.advance();
    }
    state.process_supply();
    assert_eq!(state.order(BATTALION_A), Some(&manual));
    assert_eq!(state.destination_intents, intents);
    assert!(
        state
            .offensive_plan(id)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&failed)
    );
    assert!(state.unit_supply_status(BATTALION_A).unwrap().stock < 120);
}
