// End-to-end command validation extends the existing local offensive fixture.
// Setup changes only scenario membership; combat values and outcomes are untouched.
mod first_playable_battle_tests {
    use super::*;

    const DEFENDER: FormationId = FormationId::new(90);
    const OBJECTIVE: MicroHexCoord = MicroHexCoord::new(1, 0);

    fn battle_fixture() -> (GameState, OffensivePlanId, FrontLineOrderId) {
        let (mut state, plan) = v2_fixture(2);
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(92),
                FactionId::SideB,
                "Local defending regiment HQ",
                MicroHexCoord::new(4, 0),
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let mut definition = state.oob().definition().clone();
        definition.formations.push(
            FormationRecord::new(
                DEFENDER,
                FormationKind::Regiment,
                FactionId::SideB,
                "Local defending regiment",
                None,
                0,
                None,
                Some(UnitId::new(92)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for slot in 0..2 {
            definition.formations.push(FormationRecord::new(
                FormationId::new(91 + slot),
                FormationKind::BattalionFormation,
                FactionId::SideB,
                format!("Defending battalion {}", slot + 1),
                Some(DEFENDER),
                slot as u16,
                Some(UnitId::new(90 + slot)),
                None,
                true,
            ));
        }
        state.install_order_of_battle(definition).unwrap();
        let defensive = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: FactionId::SideB,
            commanding_formation: DEFENDER,
            edges: vec![FrontLineEdge::new(
                OBJECTIVE,
                MicroHexCoord::new(0, 0),
                HexDirection::West,
            )],
        });
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
            order_id: defence,
            ..
        }) = defensive
        else {
            panic!("defender must receive an ordinary defensive command: {defensive:?}");
        };
        assert!(state.defensive_operation(defence).is_some());
        assert_eq!(
            state.apply_command(&GameCommand::EditOffensivePlan {
                issuing_faction: FactionId::SideA,
                plan_id: plan,
                objective_cells: vec![OBJECTIVE, MicroHexCoord::new(2, 0)],
            }),
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Edited(plan))
        );
        let source = state.offensive_plan(plan).unwrap().source;
        assert_eq!(
            state.apply_command(&GameCommand::SetDefensiveIntent {
                issuing_faction: FactionId::SideA,
                source,
                intent: Some(crate::DefensiveIntent::default()),
            }),
            CommandResult::Defensive(crate::DefensiveCommandResult::Updated(source))
        );
        (state, plan, defence)
    }

    fn start_contact(state: &mut GameState, plan: OffensivePlanId) -> crate::CombatId {
        execution_command(state, plan, ExecutionAction::Execute);
        for _ in 0..40 {
            advance_execution_ticks(state, 1);
            if let Some(combat) = state.active_combat_at(OBJECTIVE) {
                return combat;
            }
        }
        panic!(
            "ordinary execution must produce local contact: {:?}",
            state.offensive_plan(plan)
        );
    }

    #[test]
    fn first_playable_objective_contact_capture_retreat_and_recovery_are_command_driven() {
        let (mut state, plan, defence) = battle_fixture();
        let source = state.offensive_plan(plan).unwrap().source;
        let administrative = state.oob().definition().clone();
        assert_eq!(
            state
                .effective_operational_manoeuvre_battalion_ids(OWNER)
                .len(),
            4
        );
        assert_eq!(
            state
                .effective_operational_manoeuvre_battalion_ids(DEFENDER)
                .len(),
            2
        );
        let generation = state.front_line_effective_generation(source);
        let combat_id = start_contact(&mut state, plan);
        let combat = state.combat(combat_id).unwrap();
        let participants = combat
            .participants()
            .map(|p| p.unit_id())
            .collect::<BTreeSet<_>>();
        assert_eq!(participants.len(), combat.participants().count());
        assert_eq!(combat.target(), OBJECTIVE);
        assert!(combat.active_attackers().count() >= 2);
        assert!(combat.active_defenders().count() >= 1);
        assert_eq!(
            state.control_at(OBJECTIVE),
            Some(TerritorialControl::Controlled(FactionId::SideB))
        );

        // Intervene during the live fight with a real order to the formation's
        // uncommitted Battalion. It is not counted as an engagement reserve.
        let manual = state
            .effective_operational_manoeuvre_battalion_ids(OWNER)
            .into_iter()
            .find(|id| !participants.contains(id))
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: manual,
                destination: MicroHexCoord::new(-2, 0),
                append: false,
            }),
            CommandResult::DestinationIntentSet { .. }
        ));
        assert_eq!(state.engagement_for_unit(manual), None);
        assert_eq!(
            state.destination_intent(manual).unwrap().source(),
            DestinationIntentSource::Direct
        );

        // Repeated inspector reads must not affect the next tick's resolution.
        let mut unobserved = state.clone();
        for _ in 0..240 {
            let before = state.clone();
            let record = state.combat(combat_id).unwrap();
            for p in record.participants() {
                let _ = state.unit(p.unit_id()).map(|u| {
                    (
                        u.position(),
                        u.organisation(),
                        u.strength(),
                        u.disposition(),
                    )
                });
                let _ = state.engagement_for_unit(p.unit_id());
                let _ = state.operational_unit_diagnostic(p.unit_id());
            }
            let _ = state.defensive_operation(defence);
            let _ = state.offensive_plan(plan);
            assert_eq!(state, before, "inspection may not mutate authority");
            advance_execution_ticks(&mut state, 1);
            advance_execution_ticks(&mut unobserved, 1);
            assert_eq!(
                state, unobserved,
                "observed and unobserved battles must agree"
            );
            if state.combat(combat_id).unwrap().status() == crate::CombatStatus::Completed {
                break;
            }
        }
        let battle = state.combat(combat_id).unwrap();
        println!(
            "FIRST PLAYABLE outcome {:?} tick={} attackers={:?} defenders={:?}",
            battle.completion_reason(),
            state.clock().elapsed().value(),
            battle
                .attackers()
                .map(|p| (p.unit_id(), p.state()))
                .collect::<Vec<_>>(),
            battle
                .defenders()
                .map(|p| (p.unit_id(), p.state()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            battle.completion_reason(),
            Some(crate::CombatCompletionReason::DefendersRetreated)
        );
        assert!(!battle.advanced_attackers().is_empty());
        assert_eq!(
            state.control_at(OBJECTIVE),
            Some(TerritorialControl::Controlled(FactionId::SideA))
        );
        assert_eq!(state.active_combat_at(OBJECTIVE), None);
        for p in battle.participants() {
            assert_eq!(state.engagement_for_unit(p.unit_id()), None);
        }
        for p in battle.defenders() {
            let unit = state.unit(p.unit_id()).unwrap();
            assert_ne!(unit.position(), OBJECTIVE);
            assert_eq!(
                state.control_at(unit.position()),
                Some(TerritorialControl::Controlled(FactionId::SideB))
            );
        }
        let recovering = battle.advanced_attackers()[0];
        execution_command(&mut state, plan, ExecutionAction::Cancel);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: recovering,
                destination: MicroHexCoord::new(-2, 0),
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        for _ in 0..100 {
            advance_execution_ticks(&mut state, 1);
            if state.unit(recovering).unwrap().position() == MicroHexCoord::new(-2, 0) {
                break;
            }
        }
        assert_eq!(
            state.unit(recovering).unwrap().position(),
            MicroHexCoord::new(-2, 0)
        );
        let organisation = state.unit(recovering).unwrap().organisation();
        let strength = state.unit(recovering).unwrap().strength();
        advance_execution_ticks(&mut state, 8);
        assert!(state.unit(recovering).unwrap().organisation() > organisation);
        assert_eq!(
            state.unit(recovering).unwrap().strength(),
            strength,
            "recovery does not replace casualties"
        );
        assert_eq!(state.oob().definition(), &administrative);
        assert_ne!(state.front_line_effective_generation(source), generation);
        assert_eq!(
            state.front_line_order(source).unwrap().reference_edges(),
            &[edge(0)]
        );
        assert!(state.front_line_order(defence).is_some());
        assert_eq!(state.validate_destination_intent_index(), Ok(()));
        assert_eq!(state.validate_movement_order_index(), Ok(()));
    }

    #[test]
    fn first_playable_cancellation_preserves_positions_and_manual_queue_ownership() {
        let (mut state, plan, _) = battle_fixture();
        let combat_id = start_contact(&mut state, plan);
        let before_units = state.units().cloned().collect::<Vec<_>>();
        let control_revision = state.control_revision();
        assert_eq!(
            state.apply_command(&GameCommand::CancelCombat { combat_id }),
            CommandResult::CombatCancelled { combat_id }
        );
        assert_eq!(
            state.units().cloned().collect::<Vec<_>>(),
            before_units,
            "cancellation is no movement, healing or capture"
        );
        assert_eq!(state.control_revision(), control_revision);
        assert_eq!(
            state.combat(combat_id).unwrap().completion_reason(),
            Some(crate::CombatCompletionReason::AttackersCancelled)
        );
        assert_eq!(state.active_combat_at(OBJECTIVE), None);
        assert_eq!(state.validate_combat_indexes(), Ok(()));

        let manual = BATTALION_A;
        let destinations = [MicroHexCoord::new(-2, 0), MicroHexCoord::new(-4, 0)];
        for (index, destination) in destinations.into_iter().enumerate() {
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id: manual,
                    destination,
                    append: index > 0,
                }),
                CommandResult::DestinationIntentSet { .. }
                    | CommandResult::DestinationIntentAppended { .. }
            ));
        }
        v2_posture(&mut state, plan, Posture::Aggressive);
        advance_execution_ticks(&mut state, 1);
        assert_eq!(state.combats().len(), 1);
        assert!(
            state
                .offensive_plan(plan)
                .unwrap()
                .execution
                .failed_contacts
                .contains(&OBJECTIVE)
        );
        // Pause + Resume is the existing explicit reactivation operation. It may
        // retry failed contact, but it must still preserve the player's queue.
        execution_command(&mut state, plan, ExecutionAction::Pause);
        execution_command(&mut state, plan, ExecutionAction::Resume);
        assert_eq!(
            state.destination_intent(manual).unwrap().source(),
            DestinationIntentSource::Direct
        );
        assert_eq!(
            state
                .destination_intent(manual)
                .unwrap()
                .destinations()
                .collect::<Vec<_>>(),
            destinations
        );
        for _ in 0..100 {
            advance_execution_ticks(&mut state, 1);
            if state.unit(manual).unwrap().position() == destinations[1] {
                break;
            }
            assert_eq!(
                state.destination_intent(manual).unwrap().source(),
                DestinationIntentSource::Direct
            );
        }
        assert_eq!(state.unit(manual).unwrap().position(), destinations[1]);
        assert_eq!(
            state.combats().len(),
            2,
            "only explicit reactivation permits another automatic contact"
        );
        assert_eq!(
            state.control_at(OBJECTIVE),
            Some(TerritorialControl::Controlled(FactionId::SideB))
        );
        assert_eq!(state.validate_destination_intent_index(), Ok(()));
        assert_eq!(state.validate_movement_order_index(), Ok(()));
    }
}
