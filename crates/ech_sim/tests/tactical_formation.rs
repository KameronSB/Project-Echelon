//! Tactical formation acceptance through the ordinary national command path.
use ech_core::{
    MicroHexCoord, SyntheticMapConfig, generate_synthetic_map, imported_map::ImportedMap,
};
use ech_sim::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    process::Command,
};

fn environment(imported: bool) -> GameState {
    if !imported {
        return build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
    }
    let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&directory).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

fn issue(game: &mut GameState, side: FactionId, command: &GameCommand) -> CommandResult {
    if game.uses_explicit_countries() {
        let country = game.unique_country_for_faction(side).unwrap();
        game.apply_country_command(country, command).unwrap()
    } else {
        game.apply_faction_command(side, command).unwrap()
    }
}

fn formation(side: FactionId, a: u32) -> FormationId {
    FormationId::new(a + if side == FactionId::SideA { 0 } else { 100 })
}

fn unit(side: FactionId, a: u32) -> UnitId {
    UnitId::new(a + if side == FactionId::SideA { 0 } else { 1000 })
}

fn target(game: &GameState, side: FactionId) -> MicroHexCoord {
    let enemy = game.unit(unit(side.opposite(), 1004)).unwrap();
    let target = enemy.position();
    assert_eq!(
        game.control_at(target),
        Some(TerritorialControl::Controlled(side.opposite()))
    );
    assert!(game.occupants_at(target).contains(&enemy.id()));
    target
}

#[test]
#[ignore = "requires the installed Northern Italy V3 package"]
fn tactical_v11_open_and_defended_approaches_keep_physical_capture_checks() {
    use FactionId::{SideA, SideB};
    let initial = environment(true);
    for (side, q, r, defended) in [
        (SideA, 3, 5, false),
        (SideB, -2, 0, false),
        (SideA, 2, 2, true),
        (SideB, -2, -2, true),
        (SideA, 3, 0, false),
    ] {
        let mut game = initial.clone();
        let owner = formation(side, 112);
        let target = MicroHexCoord::new(q, r);
        let hq = game.oob().formation(owner).unwrap().hq_unit().unwrap();
        assert_eq!(
            game.control_at(target),
            Some(TerritorialControl::Controlled(side.opposite()))
        );
        let command = game
            .preview_formation_advance(owner, side, target, false)
            .unwrap()
            .command();
        issue(&mut game, side, &command);
        let source = game.front_line_order_for_formation(owner).unwrap().id();
        let mut combat = false;
        for _ in 0..480 {
            game.advance_one_tick();
            game.validate_combat_indexes().unwrap();
            game.validate_movement_order_index().unwrap();
            let objective = game.objective_for_source(source).unwrap();
            assert_eq!(objective.objective.target, target);
            assert_ne!(game.unit(hq).unwrap().position(), target);
            combat |= objective
                .participants
                .iter()
                .any(|&id| game.engagement_for_unit(id).is_some());
            if objective.status == FrontLineObjectiveStatus::Secured {
                break;
            }
        }
        let objective = game.objective_for_source(source).unwrap();
        assert!(objective.participants.iter().any(|&id| {
            game.unit(id).unwrap().position() != initial.unit(id).unwrap().position()
        }));
        let occupied = game
            .occupants_at(target)
            .iter()
            .any(|id| objective.participants.contains(id));
        if (q, r) == (3, 0) {
            assert!(matches!(
                objective.status,
                FrontLineObjectiveStatus::Waiting(_)
            ));
            assert!(!occupied);
            assert_eq!(
                game.control_at(target),
                Some(TerritorialControl::Controlled(side.opposite()))
            );
        } else {
            assert_eq!(objective.status, FrontLineObjectiveStatus::Secured);
            assert_eq!(
                game.control_at(target),
                Some(TerritorialControl::Controlled(side))
            );
            assert!(occupied);
        }
        assert_eq!(combat, defended);
    }
}

fn expected_responsibility(game: &GameState, owner: FormationId, id: UnitId) -> FormationId {
    let leaf = game.oob().battalion_formation_for_unit(id).unwrap();
    assert!(
        game.oob()
            .is_effective_ancestor_of(owner, leaf.id(), game.clock().elapsed())
    );
    game.oob()
        .effective_parent(leaf.id(), game.clock().elapsed())
        .filter(|parent| {
            matches!(
                parent.kind(),
                FormationKind::Regiment | FormationKind::Brigade | FormationKind::AdHocGroup
            )
        })
        .map_or(owner, FormationRecord::id)
}

fn begin(
    game: &mut GameState,
    side: FactionId,
    owner: FormationId,
    target: MicroHexCoord,
) -> (FrontLineOrderId, OffensivePlanId) {
    assert_eq!(
        game.tactical_capability(owner),
        Some(TacticalCapability::default())
    );
    let before = game.clone();
    let review = game
        .preview_formation_advance(owner, side, target, false)
        .unwrap_or_else(|error| panic!("{side:?} {owner:?} {target:?}: {error}"));
    assert_eq!(*game, before);
    let command: GameCommand =
        bincode::deserialize(&bincode::serialize(&review.command()).unwrap()).unwrap();
    if game.uses_explicit_countries() {
        let other = game.unique_country_for_faction(side.opposite()).unwrap();
        assert!(game.apply_country_command(other, &command).is_err());
        assert!(game.apply_faction_command(side, &command).is_err());
    } else {
        assert!(
            game.apply_faction_command(side.opposite(), &command)
                .is_err()
        );
    }
    assert_eq!(*game, before);
    let result = issue(game, side, &command);
    let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
        source, ..
    }) = result
    else {
        panic!("{side:?} {owner:?}: {result:?}");
    };
    let objective = game.objective_for_source(source).unwrap();
    assert_eq!(objective.owner, owner);
    assert_eq!(objective.objective.target, target);
    assert_eq!(
        objective.objective.mode,
        FrontLineObjectiveMode::CaptureAndHold
    );
    assert!(!objective.participants.is_empty());
    let plan_id = objective.offensive_plan.unwrap();
    assert!(game.is_tactical_point(plan_id));
    assert!(matches!(
        objective.policy_version,
        FrontLineObjectiveRules::TACTICAL_CONCENTRATED_VERSION
            | FrontLineObjectiveRules::TACTICAL_BROAD_VERSION
    ));
    assert!(game.tactical_advance_mode(plan_id).is_some());
    let plan = game.offensive_plan(plan_id).unwrap();
    assert_eq!(plan.owner, owner);
    assert!(!plan.execution.participants.is_empty());
    let topology = game.committed_frontage_topology(source).unwrap();
    let primary = topology.component(topology.primary.unwrap()).unwrap();
    let source_cells = primary.positions();
    for participant in &plan.execution.participants {
        assert!(source_cells.contains(&participant.source_anchor));
        assert!(participant.lane.contains(&participant.source_anchor));
        assert_eq!(participant.objectives.len(), 1);
        assert!(participant.objectives[0].distance_to(target) <= 2);
        assert!(participant.lane.contains(&participant.objectives[0]));
        assert!(objective.participants.contains(&participant.unit_id));
        assert_eq!(
            participant.responsibility,
            expected_responsibility(&before, owner, participant.unit_id)
        );
    }
    assert!(game.units().eq(before.units()));
    assert_eq!(
        game.oob().definition().formations,
        before.oob().definition().formations
    );
    assert_eq!(game.control_at(target), before.control_at(target));
    (source, plan_id)
}

fn validate(game: &GameState) {
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    game.validate_destination_intent_index().unwrap();
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn tactical_v3_both_factions_real_hostile_objectives() {
    let base = environment(true);
    for side in [FactionId::SideA, FactionId::SideB] {
        for ordinal in [110, 112, 115] {
            let mut game = base.clone();
            let owner = formation(side, ordinal);
            let destination = target(&game, side);
            let (source, plan) = begin(&mut game, side, owner, destination);
            let members = game
                .objective_for_source(source)
                .unwrap()
                .participants
                .clone();
            let initial_branches = game
                .offensive_plan(plan)
                .unwrap()
                .execution
                .participants
                .iter()
                .map(|p| (p.unit_id, p.responsibility))
                .collect::<BTreeMap<_, _>>();
            let branches = initial_branches.values().copied().collect::<BTreeSet<_>>();
            assert_eq!(
                branches.len(),
                match ordinal {
                    110 => 3,
                    112 => 1,
                    115 => 2,
                    _ => unreachable!(),
                }
            );
            let mut contacts = BTreeSet::new();
            let mut primary_attackers = BTreeSet::new();
            let mut support_attackers = BTreeSet::new();
            let mut leading_branches = BTreeSet::new();
            let mut saw_captured_holder = false;
            let mut contacted_original = false;
            let mut seen_attackers = BTreeSet::new();
            for _ in 0..600 {
                game.advance_one_tick();
                validate(&game);
                if let Some(execution) = game.offensive_plan(plan).map(|p| &p.execution) {
                    for participant in &execution.participants {
                        assert_eq!(
                            initial_branches[&participant.unit_id],
                            participant.responsibility
                        );
                        if participant.status == OffensiveParticipantStatus::Advancing
                            && participant.decision.role == OffensiveLocalRole::Attack
                        {
                            leading_branches.insert(participant.responsibility);
                        }
                    }
                }
                for combat in game.combats().filter(|c| c.attacking_faction() == side) {
                    if combat
                        .attackers()
                        .any(|attacker| members.contains(&attacker.unit_id()))
                    {
                        assert!(
                            combat
                                .attackers()
                                .all(|attacker| members.contains(&attacker.unit_id()))
                        );
                        contacts.insert(combat.target());
                        if combat.target() == destination {
                            contacted_original |= combat
                                .defenders()
                                .any(|defender| defender.unit_id() == unit(side.opposite(), 1004));
                            for attacker in combat.attackers() {
                                if seen_attackers.insert((combat.id(), attacker.unit_id()))
                                    && let Some(participant) =
                                        game.offensive_plan(plan).and_then(|p| {
                                            p.execution
                                                .participants
                                                .iter()
                                                .find(|p| p.unit_id == attacker.unit_id())
                                        })
                                    && participant.decision.target == Some(destination)
                                    && participant.status == OffensiveParticipantStatus::Advancing
                                {
                                    match participant.decision.role {
                                        OffensiveLocalRole::Attack => assert_eq!(
                                            attacker.advance_intent(),
                                            AdvanceIntent::AdvanceOnVictory
                                        ),
                                        OffensiveLocalRole::Support => assert_eq!(
                                            attacker.advance_intent(),
                                            AdvanceIntent::SupportOnly
                                        ),
                                        _ => {}
                                    }
                                }
                                match attacker.advance_intent() {
                                    AdvanceIntent::AdvanceOnVictory => {
                                        primary_attackers.insert(attacker.unit_id());
                                    }
                                    AdvanceIntent::SupportOnly => {
                                        support_attackers.insert(attacker.unit_id());
                                    }
                                    AdvanceIntent::HoldPosition => {}
                                }
                            }
                        }
                    }
                }
                saw_captured_holder |= game.control_at(destination)
                    == Some(TerritorialControl::Controlled(side))
                    && game
                        .occupants_at(destination)
                        .iter()
                        .any(|id| members.contains(id));
                assert_eq!(
                    game.objective_for_source(source).unwrap().objective.target,
                    destination
                );
                if game.objective_for_source(source).unwrap().status
                    == FrontLineObjectiveStatus::Secured
                {
                    break;
                }
            }
            let moved = members
                .iter()
                .filter(|&&id| {
                    game.unit(id).unwrap().position() != base.unit(id).unwrap().position()
                })
                .count();
            println!(
                "{side:?} {owner:?} objective {destination:?}: {moved}/{} physically displaced, contacts {contacts:?}, status {:?}, execution {:?}",
                members.len(),
                game.objective_for_source(source).unwrap().status,
                game.offensive_plan(plan).map(|p| &p.execution.suspended)
            );
            assert!(
                moved > 0,
                "{side:?} {owner:?} accepted but no Battalion moved"
            );
            println!(
                "  branches {branches:?}; observed lead branches {leading_branches:?}; primary attackers {primary_attackers:?}, support attackers {support_attackers:?}"
            );
            assert!(
                contacts.contains(&destination),
                "{side:?} {owner:?} never fought the actual enemy objective"
            );
            assert!(
                contacted_original,
                "{side:?} {owner:?} must have fought the original opposing Battalion"
            );
            assert!(
                !primary_attackers.is_empty(),
                "{side:?} {owner:?} had no advance-on-victory lead"
            );
            assert!(
                !leading_branches.is_empty(),
                "{side:?} {owner:?} never reported an advancing branch leader"
            );
            assert!(leading_branches.is_subset(&branches));
            assert!(
                saw_captured_holder,
                "{side:?} {owner:?} did not physically occupy the target after combat"
            );
            assert_eq!(
                game.control_at(destination),
                Some(TerritorialControl::Controlled(side))
            );
            assert_eq!(
                game.objective_for_source(source).unwrap().status,
                FrontLineObjectiveStatus::Secured
            );
            // The physical HQ must remain on its own side of the current contact.
            let hq = game.oob().formation(owner).unwrap().hq_unit().unwrap();
            let position = game.unit(hq).unwrap().position();
            assert_eq!(
                game.control_at(position),
                Some(TerritorialControl::Controlled(side))
            );
        }
    }
}

fn restore(game: &GameState) -> GameState {
    let snapshot = FrozenSimulation::capture(game).unwrap();
    if game.uses_explicit_countries() {
        snapshot
            .restore_with_supply_environment(
                game.map().clone(),
                game.river_crossings().clone(),
                free_play_supply_config(),
            )
            .unwrap()
    } else {
        snapshot.restore(game.map().clone()).unwrap()
    }
}

#[test]
fn tactical_battle_group_expiry_preserves_player_override() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut game = environment(false);
        let owner = formation(side, 112);
        let loans = [unit(side, 1001), unit(side, 1020)];
        let organic = game.effective_operational_manoeuvre_battalion_ids(owner);
        let administrative = loans.map(|id| {
            game.oob()
                .battalion_formation_for_unit(id)
                .unwrap()
                .administrative_parent()
        });
        let preview = game
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: side,
                action: BattleGroupAction::Create {
                    host: owner,
                    name: "Tactical borrowed battalions".into(),
                    loan_units: loans.to_vec(),
                    duration_ticks: Some(16),
                },
            })
            .unwrap();
        let approved_handoffs = preview.required_handoffs.clone();
        let result = issue(
            &mut game,
            side,
            &GameCommand::ApplyBattleGroup {
                preview: Box::new(preview),
                approved_handoffs,
            },
        );
        let CommandResult::BattleGroup(BattleGroupCommandResult::Created { group_id }) = result
        else {
            panic!("{result:?}");
        };
        let destination = target(&game, side);
        let (source, plan_id) = begin(&mut game, side, owner, destination);
        let snapshot = game
            .objective_for_source(source)
            .unwrap()
            .participants
            .clone();
        assert!(loans.iter().chain(&organic).all(|id| snapshot.contains(id)));
        assert_eq!(snapshot.len(), organic.len() + loans.len());
        let manual = loans[0];
        // This destination is far enough from the original loan position for
        // the player's route to still be executing after the 16-tick expiry.
        let rear = if side == FactionId::SideA {
            MicroHexCoord::new(-2, 9)
        } else {
            MicroHexCoord::new(2, -9)
        };
        let result = issue(
            &mut game,
            side,
            &GameCommand::ReplaceMovementPlan {
                unit_id: manual,
                destination: rear,
            },
        );
        assert!(
            matches!(result, CommandResult::MovementPlanReplaced { .. }),
            "{result:?}"
        );
        let order = game.order(manual).unwrap().clone();
        assert_eq!(order.source(), MovementPlanSource::Direct);
        assert!(order.status().is_active());
        assert!(
            order.estimated_remaining(&game).value() > 16,
            "manual route must span loan expiry"
        );
        let mut twin = restore(&game);
        assert_eq!(game, twin);
        let mut arrived = false;
        for tick in 1..=200 {
            game.advance_one_tick();
            twin.advance_one_tick();
            assert_eq!(game, twin);
            validate(&game);
            let retained = game.order(manual).unwrap();
            assert_eq!(retained.source(), MovementPlanSource::Direct);
            assert_eq!(retained.issued_at(), order.issued_at());
            assert!(retained.revision() >= order.revision());
            if tick == 16 {
                assert!(game.battle_group(group_id).is_none());
                assert!(
                    retained.status().is_active(),
                    "manual route ended before expiry"
                );
                assert_eq!(retained.destination(), Some(rear));
                let objective = game.objective_for_source(source).unwrap();
                assert_eq!(objective.participants, snapshot);
                assert!(loans.iter().all(|id| objective.released.contains(id)));
                assert!(organic.iter().all(|id| !objective.released.contains(id)));
                assert_eq!(
                    game.effective_operational_manoeuvre_battalion_ids(owner),
                    organic
                );
                assert!(
                    game.offensive_plan(plan_id)
                        .unwrap()
                        .execution
                        .participants
                        .iter()
                        .filter(|p| loans.contains(&p.unit_id))
                        .all(|p| p.status == OffensiveParticipantStatus::Removed)
                );
            }
            if retained.status() == OrderStatus::Completed {
                assert!(tick > 16);
                assert_eq!(game.unit(manual).unwrap().position(), rear);
                arrived = true;
                break;
            }
            assert!(retained.status().is_active());
            assert_eq!(retained.destination(), Some(rear));
        }
        assert!(
            arrived,
            "{side:?} manual order never reached its destination after expiry"
        );
        assert!(game.battle_group(group_id).is_none());
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.participants, snapshot);
        assert!(loans.iter().all(|id| objective.released.contains(id)));
        for (id, parent) in loans.into_iter().zip(administrative) {
            assert_eq!(
                game.oob()
                    .battalion_formation_for_unit(id)
                    .unwrap()
                    .administrative_parent(),
                parent
            );
        }
    }
}

#[test]
fn tactical_timed_ad_hoc_attachment_and_later_arrival_keep_original_snapshot() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut game = environment(false);
        let owner = formation(side, 110);
        let existing = unit(side, 1020);
        let later = unit(side, 1021);
        let existing_leaf = game
            .oob()
            .battalion_formation_for_unit(existing)
            .unwrap()
            .id();
        let later_leaf = game.oob().battalion_formation_for_unit(later).unwrap().id();
        let group = FormationId::new(900_000);
        let mut definition = game.oob().definition().clone();
        definition.formations.push(
            FormationRecord::new(
                group,
                FormationKind::AdHocGroup,
                side,
                "Scenario-owned temporary task group",
                None,
                31,
                None,
                None,
                true,
            )
            .with_command_host(owner),
        );
        definition.operational_assignments.extend([
            OperationalAssignment {
                assignment_id: 501,
                assignee: group,
                operational_parent: owner,
                effective_tick: SimTick::ZERO,
                expiry_tick: Some(SimTick::new(12)),
                sequence: 501,
            },
            OperationalAssignment {
                assignment_id: 502,
                assignee: existing_leaf,
                operational_parent: group,
                effective_tick: SimTick::ZERO,
                expiry_tick: Some(SimTick::new(12)),
                sequence: 502,
            },
            OperationalAssignment {
                assignment_id: 503,
                assignee: later_leaf,
                operational_parent: FormationId::new(owner.value() + 1),
                effective_tick: SimTick::new(4),
                expiry_tick: Some(SimTick::new(8)),
                sequence: 503,
            },
        ]);
        game.install_order_of_battle(definition).unwrap();
        let destination = target(&game, side);
        let (source, plan) = begin(&mut game, side, owner, destination);
        let snapshot = game
            .objective_for_source(source)
            .unwrap()
            .participants
            .clone();
        assert!(snapshot.contains(&existing));
        assert!(!snapshot.contains(&later));
        game.advance_ticks(4);
        assert!(
            game.effective_operational_manoeuvre_battalion_ids(owner)
                .contains(&later)
        );
        assert_eq!(
            game.objective_for_source(source).unwrap().participants,
            snapshot
        );
        assert!(
            game.offensive_plan(plan)
                .unwrap()
                .execution
                .participants
                .iter()
                .all(|p| p.unit_id != later)
        );
        let twin = restore(&game);
        assert_eq!(game, twin);
        game.advance_ticks(9);
        let objective = game.objective_for_source(source).unwrap();
        assert_eq!(objective.participants, snapshot);
        assert!(objective.released.contains(&existing));
        assert!(!objective.released.contains(&later));
        assert!(
            !game
                .effective_operational_manoeuvre_battalion_ids(owner)
                .contains(&existing)
        );
        assert!(
            !game
                .effective_operational_manoeuvre_battalion_ids(owner)
                .contains(&later)
        );
        validate(&game);
        assert_eq!(game, restore(&game));
    }
}

fn configure(game: &mut GameState, side: FactionId, owner: FormationId, policy: CommanderPolicy) {
    assert_eq!(
        issue(
            game,
            side,
            &GameCommand::SetCommanderPolicy {
                issuing_faction: side,
                formation: owner,
                policy
            }
        ),
        CommandResult::Intelligence(IntelligenceResult::Configured)
    );
}

#[test]
fn tactical_explicit_player_objective_works_under_manual_assisted_and_delegated_modes() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let base = environment(false);
        let owner = formation(side, 110);
        let destination = target(&base, side);
        let mut outcomes = Vec::new();
        for mode in [
            CommanderMode::Manual,
            CommanderMode::Assisted,
            CommanderMode::Delegated,
        ] {
            let mut game = base.clone();
            configure(
                &mut game,
                side,
                owner,
                CommanderPolicy {
                    mode,
                    permissions: CommanderPermissions::default(),
                },
            );
            game.advance_one_tick();
            assert!(game.frontline_objectives().next().is_none());
            assert!(game.offensive_plans().next().is_none());
            assert_eq!(game.intelligence_diagnostics().submissions, 0);
            let (source, plan) = begin(&mut game, side, owner, destination);
            game.advance_ticks(32);
            assert_eq!(game.commander_policy(owner).mode, mode);
            assert_eq!(
                game.objective_for_source(source).unwrap().objective.target,
                destination
            );
            assert_eq!(game.intelligence_diagnostics().submissions, 0);
            validate(&game);
            outcomes.push(game.offensive_plan(plan).unwrap().execution.clone());
            assert_eq!(game, restore(&game));
        }
        assert_eq!(
            outcomes[0], outcomes[1],
            "Assisted needs player approval before changing execution"
        );
        assert_eq!(
            outcomes[0], outcomes[2],
            "Delegated mode requires the named permission"
        );
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn tactical_v3_cancelled_contact_is_not_restarted_by_delegated_recovery() {
    let mut game = environment(true);
    let side = FactionId::SideA;
    let owner = formation(side, 110);
    let destination = target(&game, side);
    let (source, plan) = begin(&mut game, side, owner, destination);
    let mut contact = None;
    for _ in 0..600 {
        game.advance_one_tick();
        if let Some(combat) = game
            .combats()
            .find(|c| c.attacking_faction() == side && c.status() == CombatStatus::Active)
        {
            contact = Some((combat.id(), combat.target()));
            break;
        }
    }
    let (combat, cell) = contact.expect("ongoing real contact");
    assert!(
        matches!(issue(&mut game, side, &GameCommand::CancelCombat { combat_id: combat }), CommandResult::CombatCancelled { combat_id } if combat_id == combat)
    );
    game.advance_one_tick();
    assert!(
        game.offensive_plan(plan)
            .unwrap()
            .execution
            .failed_contacts
            .contains(&cell)
    );
    configure(
        &mut game,
        side,
        owner,
        CommanderPolicy {
            mode: CommanderMode::Delegated,
            permissions: CommanderPermissions {
                manage_operations: true,
                suspend: true,
                resume: true,
                commit_reserves: true,
                request_support: true,
            },
        },
    );
    let mut twin = restore(&game);
    for _ in 0..64 {
        game.advance_one_tick();
        twin.advance_one_tick();
        assert_eq!(game, twin);
        assert!(
            game.offensive_plan(plan)
                .unwrap()
                .execution
                .failed_contacts
                .contains(&cell)
        );
        assert!(game.active_combat_at(cell).is_none());
        assert_eq!(
            game.objective_for_source(source).unwrap().objective.target,
            destination
        );
        validate(&game);
    }
}

fn digest(game: &GameState) -> String {
    FrozenSimulation::capture(game)
        .unwrap()
        .canonical_digest()
        .unwrap()
}

fn continuation(mut game: GameState, side: FactionId) -> Vec<String> {
    let owner = formation(side, 110);
    let source = game.front_line_order_for_formation(owner).unwrap().id();
    let target = game.objective_for_source(source).unwrap().objective.target;
    let mut trace = vec![digest(&game)];
    let override_unit = game
        .objective_for_source(source)
        .unwrap()
        .participants
        .iter()
        .copied()
        .find(|&id| game.engagement_for_unit(id).is_none())
        .unwrap();
    let rear = game.unit(unit(side, 1090)).unwrap().position();
    let result = issue(
        &mut game,
        side,
        &GameCommand::ReplaceMovementPlan {
            unit_id: override_unit,
            destination: rear,
        },
    );
    assert!(
        matches!(result, CommandResult::MovementPlanReplaced { .. }),
        "{result:?}"
    );
    trace.push(digest(&game));
    let mut manual_active = game.order(override_unit).unwrap().status().is_active();
    for step in 1..=96 {
        game.advance_one_tick();
        validate(&game);
        assert_eq!(
            game.objective_for_source(source).unwrap().objective.target,
            target
        );
        if manual_active {
            let order = game.order(override_unit).unwrap();
            assert_eq!(order.source(), MovementPlanSource::Direct);
            manual_active = order.status().is_active();
        }
        if step % 8 == 0 {
            trace.push(digest(&game));
        }
    }
    trace
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets; child replay workers"]
fn tactical_v3_independent_process_replay_after_player_objective() {
    let directory = std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY")
        .map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/tactical-formation-process")
            },
            |root| PathBuf::from(root).join("tactical-formation-process"),
        )
        .join(format!(
            "replay-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&directory).unwrap();
    for side in ["A", "B"] {
        for (index, phase) in ["write", "read", "read"].into_iter().enumerate() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tactical_formation_replay_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("ECH_TACTICAL_REPLAY_PHASE", phase)
                .env("ECH_TACTICAL_REPLAY_SIDE", side)
                .env("ECH_TACTICAL_REPLAY_DIR", &directory)
                .output()
                .unwrap();
            fs::write(
                directory.join(format!("{side}-{phase}-{index}.stdout.log")),
                &output.stdout,
            )
            .unwrap();
            fs::write(
                directory.join(format!("{side}-{phase}-{index}.stderr.log")),
                &output.stderr,
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{side}/{phase}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
#[ignore = "child worker for tactical_v3_independent_process_replay_after_player_objective"]
fn tactical_formation_replay_worker() {
    let Ok(phase) = std::env::var("ECH_TACTICAL_REPLAY_PHASE") else {
        return;
    };
    let label = std::env::var("ECH_TACTICAL_REPLAY_SIDE").unwrap();
    let side = match label.as_str() {
        "A" => FactionId::SideA,
        "B" => FactionId::SideB,
        _ => panic!("unsupported country"),
    };
    let directory = PathBuf::from(std::env::var_os("ECH_TACTICAL_REPLAY_DIR").unwrap());
    let checkpoint = directory.join(format!("{label}.echsave"));
    let trace = directory.join(format!("{label}-authority.json"));
    let mut game = environment(true);
    match phase.as_str() {
        "write" => {
            let owner = formation(side, 110);
            let destination = target(&game, side);
            begin(&mut game, side, owner, destination);
            game.advance_ticks(8);
            let frozen = FrozenSimulation::capture(&game).unwrap();
            let metadata = SaveMetadata {
                name: "Tactical formation replay".into(),
                scenario: FREE_PLAY_SCENARIO_ID.into(),
                map_fingerprint: frozen.map_fingerprint().into(),
                content_fingerprint: free_play_content_fingerprint(),
                player_faction: Some(side),
                objective_demo: None,
            };
            fs::write(&checkpoint, encode_save(&metadata, &frozen).unwrap()).unwrap();
            fs::write(
                trace,
                serde_json::to_vec_pretty(&continuation(game, side)).unwrap(),
            )
            .unwrap();
        }
        "read" => {
            let (metadata, frozen) = decode_save(&fs::read(checkpoint).unwrap()).unwrap();
            assert_eq!(metadata.player_faction, Some(side));
            game = frozen
                .restore_with_supply_environment(
                    game.map().clone(),
                    game.river_crossings().clone(),
                    free_play_supply_config(),
                )
                .unwrap();
            let expected: Vec<String> = serde_json::from_slice(&fs::read(trace).unwrap()).unwrap();
            assert_eq!(continuation(game, side), expected);
        }
        _ => panic!("unsupported replay phase {phase}"),
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn tactical_v12_broad_and_concentrated_hold_related_physical_lanes() {
    let initial = environment(true);
    for (side, target) in [
        (FactionId::SideA, MicroHexCoord::new(2, 5)),
        (FactionId::SideB, MicroHexCoord::new(-2, -5)),
    ] {
        let owner = formation(side, 110);
        let hq = initial.oob().formation(owner).unwrap().hq_unit().unwrap();
        let mut distributions = Vec::new();
        for mode in [
            TacticalAdvanceMode::Broad,
            TacticalAdvanceMode::Concentrated,
        ] {
            let mut game = initial.clone();
            let review = game
                .preview_formation_advance_with_mode(owner, side, target, false, mode)
                .unwrap();
            assert_eq!(game, initial);
            let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
                source,
                ..
            }) = issue(&mut game, side, &review.command())
            else {
                panic!("explicit mode refused");
            };
            let objective = game.objective_for_source(source).unwrap().clone();
            let id = objective.offensive_plan.unwrap();
            assert_eq!(game.tactical_advance_mode(id), Some(mode));
            let plan = game.offensive_plan(id).unwrap();
            let endpoints = plan
                .execution
                .participants
                .iter()
                .flat_map(|p| p.objectives.iter().copied())
                .collect::<BTreeSet<_>>();
            assert_eq!(endpoints.len(), 2);
            assert!(endpoints.contains(&target));
            let centers = plan
                .execution
                .participants
                .iter()
                .filter(|p| p.objectives.contains(&target))
                .count();
            distributions.push(centers);
            let shoulder = *endpoints.iter().find(|&&cell| cell != target).unwrap();
            let initial_plan = plan
                .execution
                .participants
                .iter()
                .map(|p| (p.unit_id, p.objectives.clone(), p.lane.clone()))
                .collect::<Vec<_>>();
            assert_eq!(initial_plan.len(), 9);
            assert_eq!(
                game.control_at(shoulder),
                Some(TerritorialControl::Controlled(side.opposite()))
            );
            let mut first_tip = None;
            let mut first_shoulder = None;
            let mut simultaneous = false;
            let mut reserve_peak = 0;
            for tick in 0..=480 {
                validate(&game);
                let p = game.offensive_plan(id).unwrap();
                assert_eq!(
                    p.execution
                        .participants
                        .iter()
                        .map(|p| (p.unit_id, p.objectives.clone(), p.lane.clone()))
                        .collect::<Vec<_>>(),
                    initial_plan
                );
                reserve_peak = reserve_peak.max(p.execution.reserves.selected.len());
                let held = |cell| {
                    game.control_at(cell) == Some(TerritorialControl::Controlled(side))
                        && game.occupants_at(cell).iter().any(|id| {
                            objective.participants.contains(id)
                                && game.unit(*id).is_some_and(Unit::is_organised_combat_unit)
                        })
                };
                if held(target) {
                    first_tip.get_or_insert(tick);
                }
                if held(shoulder) {
                    first_shoulder.get_or_insert(tick);
                }
                simultaneous |= held(target) && held(shoulder);
                let hq_cell = game.unit(hq).unwrap().position();
                assert_eq!(
                    game.control_at(hq_cell),
                    Some(TerritorialControl::Controlled(side))
                );
                assert!(game.engagement_for_unit(hq).is_none());
                assert!(!endpoints.contains(&hq_cell));
                if tick == 16 {
                    game = restore(&game);
                }
                if game.objective_for_source(source).unwrap().status
                    == FrontLineObjectiveStatus::Secured
                {
                    println!(
                        "{side:?} {mode:?} {target:?} & {shoulder:?} physically held at t{tick}, tip {first_tip:?}, shoulder {first_shoulder:?}, reserve {reserve_peak}, centre elements {centers}"
                    );
                    break;
                }
                game.advance_one_tick();
            }
            assert_eq!(
                game.objective_for_source(source).unwrap().status,
                FrontLineObjectiveStatus::Secured
            );
            assert!(simultaneous);
            assert!(reserve_peak >= 1);
            if mode == TacticalAdvanceMode::Concentrated {
                assert!(first_shoulder.unwrap() <= first_tip.unwrap());
            }
        }
        assert!(
            distributions[1] > distributions[0],
            "concentrated must retain a greater central effort"
        );
    }
}

#[test]
#[ignore = "requires installed Northern Italy V3 assets"]
fn tactical_v12_released_shoulder_reports_unstaffed_retained_lane() {
    let mut game = environment(true);
    let side = FactionId::SideA;
    let owner = formation(side, 110);
    let target = MicroHexCoord::new(2, 5);
    let review = game
        .preview_formation_advance_with_mode(
            owner,
            side,
            target,
            false,
            TacticalAdvanceMode::Concentrated,
        )
        .unwrap();
    let CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
        source, ..
    }) = issue(&mut game, side, &review.command())
    else {
        panic!("concentrated order refused");
    };
    let objective = game.objective_for_source(source).unwrap().clone();
    let id = objective.offensive_plan.unwrap();
    let plan = game.offensive_plan(id).unwrap();
    let support = plan
        .execution
        .participants
        .iter()
        .filter(|p| !p.objectives.contains(&target))
        .map(|p| p.unit_id)
        .collect::<Vec<_>>();
    assert!(!support.is_empty());
    for unit_id in &support {
        assert!(matches!(
            issue(
                &mut game,
                side,
                &GameCommand::ReplaceMovementPlan {
                    unit_id: *unit_id,
                    destination: MicroHexCoord::new(-2, 5)
                }
            ),
            CommandResult::MovementPlanReplaced { .. }
        ));
    }
    game.advance_one_tick();
    validate(&game);
    let objective = game.objective_for_source(source).unwrap();
    assert!(support.iter().all(|id| objective.released.contains(id)));
    assert_eq!(
        objective.status,
        FrontLineObjectiveStatus::Waiting(FrontLineObjectiveWaitReason::NoEligibleSnapshotHolder)
    );
    assert!(
        game.offensive_plan(id)
            .unwrap()
            .execution
            .participants
            .iter()
            .any(|p| !p.objectives.contains(&target))
    );
    assert_eq!(game, restore(&game));
}
