use super::*;
use crate::{
    ArmyFormationResult, FrozenSimulation, RelocationCommandResult, RelocationRequest, SaveMetadata,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

const SIDE: FactionId = FactionId::SideA;

mod direct_orders;
mod player_orders;
mod retirement;

fn fixture() -> GameState {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = crate::RiverCrossings::test_environment(&map, &[]);
    crate::build_northern_italy_free_play(map, rivers).unwrap()
}

fn actor(s: &GameState) -> CountryId {
    s.unique_country_for_faction(SIDE).unwrap()
}
fn issue(s: &mut GameState, c: GameCommand) -> CommandResult {
    s.apply_country_command(actor(s), &c).unwrap()
}
fn army(s: &mut GameState, ids: &[u32]) -> (FormationId, FormationId) {
    let result = issue(
        s,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations: ids.iter().copied().map(FormationId::new).collect(),
        },
    );
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
        panic!("{result:?}")
    };
    let corps = s.oob.effective_children(army, s.clock.elapsed())[0].id();
    (army, corps)
}
fn parent(s: &GameState, id: FormationId) -> Option<FormationId> {
    s.oob
        .effective_parent(id, s.clock.elapsed())
        .map(FormationRecord::id)
}
fn complete(s: &mut GameState, id: FormationId, action: Action) {
    let old = s.clone();
    let preview = s.preview_handoff(actor(s), &[id], action).unwrap();
    assert_eq!(preview.waiting, None);
    let result = issue(s, preview.command());
    assert!(
        matches!(result, CommandResult::Handoff(Outcome::Completed(_))),
        "{result:?}"
    );
    assert_eq!(s.units, old.units);
    assert_eq!(s.supply_state(), old.supply_state());
    assert_eq!(s.personnel, old.personnel);
    assert_eq!(s.command_personnel.records, old.command_personnel.records);
    assert_eq!(
        s.oob.definition().formations,
        old.oob.definition().formations
    );
    s.validate_combat_indexes().unwrap();
}

fn reload(s: &GameState) -> GameState {
    let frozen = FrozenSimulation::capture(s).unwrap();
    let meta = SaveMetadata {
        name: "Handoff".into(),
        scenario: "free-play".into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: "a".repeat(64),
        player_faction: Some(SIDE),
        objective_demo: None,
    };
    let bytes = crate::encode_save(&meta, &frozen).unwrap();
    let (saved, decoded) = crate::decode_save(&bytes).unwrap();
    assert_eq!(saved, meta);
    assert_eq!(crate::encode_save(&saved, &decoded).unwrap(), bytes);
    let game = decoded
        .restore_with_supply_environment(
            s.map().clone(),
            s.river_crossings().clone(),
            crate::free_play_supply_config(),
        )
        .unwrap();
    assert!(s == &game, "handoff state changed during byte round-trip");
    game
}

#[test]
fn handoff_organic_corps_operates_alone_and_reports_to_another_army() {
    let mut s = fixture();
    let (home, corps) = army(&mut s, &[110, 112]);
    let (other, _) = army(&mut s, &[130, 140]);
    let hq = s.oob.formation(corps).unwrap().hq_unit();
    assert_eq!(s.oob.administrative_parent(corps).unwrap().id(), home);
    s.advance_one_tick();
    complete(&mut s, corps, Action::Independent);
    assert_eq!(parent(&s, corps), None);
    assert!(s.oob.effective_children(home, s.clock.elapsed()).is_empty());
    assert!(
        s.independent_commands(actor(&s))
            .iter()
            .any(|r| r.formation == corps)
    );
    let mut s = reload(&s);
    let edges = (-3..=0)
        .flat_map(|r| {
            let f = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(f, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                FrontLineEdge::new(f, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = issue(
        &mut s,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: SIDE,
            commanding_formation: corps,
            edges,
        },
    ) else {
        panic!("independent operation")
    };
    assert!(s.operation_participation(corps).frontage > 0);
    // Keep the real independent duty for a tick before reparenting, so the
    // historical interval below still covers an actually independent tick.
    s.advance_one_tick();
    let before = s.clone();
    complete(&mut s, corps, Action::ReportTo(other));
    assert_eq!(
        s.front_line_order(order_id),
        before.front_line_order(order_id)
    );
    assert_eq!(
        s.defensive_operation(order_id),
        before.defensive_operation(order_id)
    );
    assert!(s.orders().eq(before.orders()));
    assert!(matches!(
        s.delete_front_line_order_only(SIDE, order_id),
        FrontLineCommandResult::Deleted { .. }
    ));
    s.advance_one_tick();
    assert_eq!(parent(&s, corps), Some(other));
    assert_eq!(
        s.oob.effective_parent(corps, SimTick::ZERO).unwrap().id(),
        home
    );
    assert!(s.oob.effective_parent(corps, SimTick::new(1)).is_none());
    assert_eq!(s.oob.formation(corps).unwrap().hq_unit(), hq);
    assert_eq!(s.oob.administrative_parent(corps).unwrap().id(), home);
    let mut s = reload(&s);
    complete(&mut s, corps, Action::Organic);
    assert_eq!(parent(&s, corps), Some(home));
}

#[test]
fn handoff_battalion_has_no_fictitious_hq_and_returns_to_organic_establishment() {
    let mut s = fixture();
    let (_, corps) = army(&mut s, &[130, 140]);
    let unit = UnitId::new(1001);
    let id = s.oob.battalion_formation_for_unit(unit).unwrap().id();
    let organic = parent(&s, id).unwrap();
    assert_eq!(s.oob.formation(id).unwrap().hq_unit(), None);
    let owner = actor(&s);
    let n = s.effective_operational_manoeuvre_battalion_ids(corps).len();
    let command = s
        .preview_handoff(owner, &[id], Action::ReportTo(corps))
        .unwrap()
        .command();
    let enemy = s.unique_country_for_faction(FactionId::SideB).unwrap();
    let old = s.clone();
    assert!(s.apply_country_command(enemy, &command).is_err());
    assert!(s.apply_faction_command(SIDE, &command).is_err());
    assert!(s == old);
    complete(&mut s, id, Action::Independent);
    assert!(
        s.independent_commands(owner)
            .iter()
            .any(|r| r.formation == id && r.battalions == 1 && r.blocked.is_none())
    );
    assert_eq!(
        issue(&mut s, command),
        CommandResult::Handoff(Outcome::Rejected(Reject::Stale))
    );
    assert_eq!(parent(&s, id), None);
    let mut s = reload(&s);
    complete(&mut s, id, Action::ReportTo(corps));
    assert_eq!(
        s.effective_operational_manoeuvre_battalion_ids(corps).len(),
        n + 1
    );
    assert!(
        !s.effective_operational_manoeuvre_battalion_ids(organic)
            .contains(&unit)
    );
    assert_eq!(s.unit_country(unit), Some(owner));
    complete(&mut s, id, Action::Organic);
    assert_eq!(parent(&s, id), Some(organic));
    assert!(
        s.oob
            .active_operational_assignment(id, s.clock.elapsed())
            .is_none()
    );
    assert_eq!(
        s.effective_operational_manoeuvre_battalion_ids(corps).len(),
        n
    );
    reload(&s);
}

#[test]
fn handoff_combat_wait_preserves_both_sides_and_releases_on_the_due_tick() {
    let mut s = fixture();
    let (receiver_army, corps) = army(&mut s, &[130, 140]);
    let (other_army, _) = army(&mut s, &[112]);
    let CommandResult::ArmyGroupFormation(crate::ArmyGroupFormationResult::Created {
        army_group,
        ..
    }) = issue(
        &mut s,
        GameCommand::FormArmyGroup {
            issuing_faction: SIDE,
            subordinate_formations: vec![other_army],
        },
    )
    else {
        panic!("reporting container");
    };
    let independent = FormationId::new(115);
    let direct = [
        (independent, corps, corps),
        (corps, other_army, corps),
        (receiver_army, army_group, receiver_army),
    ]
    .map(|(root, target, conflict)| {
        let command = s
            .preview_command_transfer(actor(&s), &[root], Some(target))
            .unwrap();
        (root, target, conflict, command)
    });
    let unit = UnitId::new(1001);
    let opponent = UnitId::new(2001);
    let id = s.oob.battalion_formation_for_unit(unit).unwrap().id();
    let home = parent(&s, id);
    let target = MicroHexCoord::new(1, 0);
    for (u, cell) in [(unit, MicroHexCoord::new(0, 0)), (opponent, target)] {
        let from = s.unit(u).unwrap().position();
        for next in from.line_to(cell).skip(1) {
            s.enter_unit_coordinate(
                u,
                s.unit(u).unwrap().position(),
                next,
                UnitEntryCause::FrontlineDeployment,
            )
            .unwrap();
        }
    }
    let attack = issue(
        &mut s,
        GameCommand::IssueAttackOrder {
            attacker_ids: vec![unit],
            target,
        },
    );
    let combat = s
        .engagement_for_unit(unit)
        .unwrap_or_else(|| panic!("{attack:?}"));
    let original = s.combat(combat).unwrap().clone();
    let p = s
        .preview_handoff(actor(&s), &[id], Action::ReportTo(corps))
        .unwrap();
    assert_eq!(p.waiting, Some(HandoffWait::Combat));
    let CommandResult::Handoff(Outcome::Pending(ticket, HandoffWait::Combat)) =
        issue(&mut s, p.command())
    else {
        panic!("await combat")
    };
    assert_eq!(s.combat(combat), Some(&original));
    assert_eq!(s.engagement_for_unit(opponent), Some(combat));
    assert_eq!(parent(&s, id), home);
    // A different command cannot enter the named pending receiver through a
    // reporting review. Cancelling the request releases that protection.
    let before = s.clone();
    assert_eq!(
        s.preview_handoff(actor(&s), &[independent], Action::ReportTo(corps)),
        Err(Reject::Pending)
    );
    for (root, target, conflict, command) in &direct {
        use crate::CommandAssignmentRejection;
        assert_eq!(
            s.preview_command_transfer(actor(&s), &[*root], Some(*target)),
            Err(CommandAssignmentRejection::OperationalConflict(*conflict))
        );
        // Pending review does not advance membership, so admission must
        // reject a retained direct command originally previewed before it.
        assert_eq!(
            issue(&mut s, command.clone()),
            CommandResult::CommandAssignment(crate::CommandAssignmentResult::Rejected(
                CommandAssignmentRejection::OperationalConflict(*conflict)
            ))
        );
        assert_eq!(s, before);
    }
    let mut cancelled = s.clone();
    assert_eq!(
        issue(
            &mut cancelled,
            GameCommand::CancelHandoff {
                issuing_faction: SIDE,
                id: ticket,
            }
        ),
        CommandResult::Handoff(Outcome::Cancelled(ticket))
    );
    assert!(
        cancelled
            .preview_handoff(actor(&cancelled), &[independent], Action::ReportTo(corps))
            .is_ok()
    );
    for (root, target, _, command) in &direct {
        assert_eq!(
            cancelled.preview_command_transfer(actor(&cancelled), &[*root], Some(*target)),
            Ok(command.clone())
        );
    }
    s.validate_combat_indexes().unwrap();
    // The original request must itself be exempt from destination protection
    // on its scheduled retry; ordinary combat completion permits admission.
    issue(&mut s, GameCommand::CancelCombat { combat_id: combat });
    s.advance_ticks(RETRY - 1);
    assert_eq!(parent(&s, id), home);
    s.advance_one_tick();
    assert_eq!(parent(&s, id), Some(corps));
    assert_eq!(s.handoff(ticket).unwrap().status, HandoffStatus::Completed);
    s.validate_combat_indexes().unwrap();
}

fn pending() -> (
    GameState,
    FormationId,
    FormationId,
    u64,
    crate::RelocationPlanId,
) {
    let mut s = fixture();
    let (_, target) = army(&mut s, &[130, 140]);
    let (_, owner) = army(&mut s, &[110, 112]);
    let source = player_orders::front(&mut s, target);
    let id = FormationId::new(110);
    let review = s
        .preview_player_march(
            RelocationRequest {
                issuing_faction: SIDE,
                formation: owner,
                hq_destination: MicroHexCoord::new(-7, 6),
                facing: HexDirection::West,
            },
            false,
        )
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) =
        issue(&mut s, review.command())
    else {
        panic!("Corps march")
    };
    let action = Action::ReportAndJoin {
        superior: target,
        source,
    };
    let p = s.preview_handoff(actor(&s), &[id], action).unwrap();
    assert_eq!(p.waiting, Some(HandoffWait::Relocation));
    let before = s.clone();
    let CommandResult::Handoff(Outcome::Pending(ticket, HandoffWait::Relocation)) =
        issue(&mut s, p.command())
    else {
        panic!("request")
    };
    assert_eq!(s.orders, before.orders);
    assert_eq!(s.relocations, before.relocations);
    assert_eq!(s.oob, before.oob);
    assert_eq!(
        s.preview_handoff(actor(&s), &[id], action),
        Err(Reject::Pending)
    );
    (s, id, target, ticket, plan_id)
}

#[test]
fn handoff_pending_roundtrip_cancellation_timeout_and_deterministic_completion() {
    let (mut s, id, target, ticket, plan_id) = pending();
    let original_parent = parent(&s, id);
    assert!(original_parent.is_some());
    s.advance_one_tick();
    let mut loaded = reload(&s);
    let mut cancelled = loaded.clone();
    let c = GameCommand::CancelHandoff {
        issuing_faction: SIDE,
        id: ticket,
    };
    let enemy = s.unique_country_for_faction(FactionId::SideB).unwrap();
    assert!(cancelled.apply_country_command(enemy, &c).is_err());
    assert_eq!(
        issue(&mut cancelled, c),
        CommandResult::Handoff(Outcome::Cancelled(ticket))
    );
    assert_eq!(
        cancelled.handoff(ticket).unwrap().status,
        HandoffStatus::Cancelled
    );
    assert_eq!(parent(&cancelled, id), original_parent);
    assert_eq!(cancelled.relocations, s.relocations);
    let mut expired = s.clone();
    expired.advance_ticks(TIMEOUT);
    assert_eq!(
        expired.handoff(ticket).unwrap().status,
        HandoffStatus::Rejected(Reject::Expired)
    );
    assert_eq!(parent(&expired, id), original_parent);
    for state in [&mut s, &mut loaded] {
        issue(
            state,
            GameCommand::CancelFormationRelocation {
                issuing_faction: SIDE,
                plan_id,
            },
        );
        state.advance_ticks(2);
        assert_eq!(parent(state, id), original_parent);
        state.advance_one_tick();
        assert_eq!(
            state.handoff(ticket).unwrap().status,
            HandoffStatus::Completed
        );
        assert_eq!(parent(state, id), Some(target));
        state.advance_ticks(4);
    }
    assert!(s == loaded);
    reload(&loaded);
}

#[test]
fn handoff_rejects_cycles_mixed_ownership_overlapping_roots_and_timed_edges() {
    let mut s = fixture();
    let (_, corps) = army(&mut s, &[130, 140]);
    let owner = actor(&s);
    let div = FormationId::new(110);
    let child = FormationId::new(130);
    assert_eq!(
        s.preview_handoff(owner, &[corps], Action::ReportTo(child)),
        Err(Reject::Cycle)
    );
    assert_eq!(
        s.preview_handoff(owner, &[corps, child], Action::Independent),
        Err(Reject::Selection)
    );
    let enemy = s
        .oob
        .formations()
        .find(|f| f.faction() == FactionId::SideB)
        .unwrap()
        .id();
    assert_eq!(
        s.preview_handoff(owner, &[div, enemy], Action::ReportTo(corps)),
        Err(Reject::Authority)
    );
    let mut definition = s.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 987,
            assignee: div,
            operational_parent: corps,
            effective_tick: SimTick::new(1),
            expiry_tick: Some(SimTick::new(2)),
            sequence: 987,
        });
    s.install_order_of_battle(definition).unwrap();
    for _ in 0..3 {
        assert_eq!(
            s.preview_handoff(owner, &[div], Action::Independent),
            Err(Reject::Temporary)
        );
        s.advance_one_tick();
    }
    assert_eq!(parent(&s, div), None);
    complete(&mut s, div, Action::ReportTo(corps));
}

#[test]
fn handoff_capacity_includes_the_recalled_loan_and_rejects_the_whole_batch() {
    let mut s = fixture();
    let owner = actor(&s);
    let group = s
        .oob
        .formations()
        .find(|f| {
            f.kind() == FormationKind::Regiment && f.faction() == SIDE && f.hq_unit().is_some()
        })
        .unwrap()
        .id();
    let donors = s.effective_operational_manoeuvre_battalion_ids(group);
    let unit = donors[0];
    let leaf = s.oob.battalion_formation_for_unit(unit).unwrap().id();
    let host = FormationId::new(140);
    let preview = s
        .preview_battle_group(&crate::BattleGroupRequest {
            issuing_faction: SIDE,
            action: crate::BattleGroupAction::Create {
                host,
                name: "Temporary East".into(),
                loan_units: vec![unit],
                duration_ticks: Some(4),
            },
        })
        .unwrap();
    let command = GameCommand::ApplyBattleGroup {
        approved_handoffs: preview.required_handoffs.clone(),
        preview: Box::new(preview),
    };
    issue(&mut s, command);
    assert_eq!(parent(&s, leaf), Some(host));
    assert_eq!(
        s.preview_handoff(owner, &[leaf], Action::Independent),
        Err(Reject::Temporary)
    );
    let capacity = usize::from(s.oob.definition().policy.regiment_max_battalions);
    let ids = s
        .effective_operational_manoeuvre_battalion_ids(FormationId::new(110))
        .into_iter()
        .map(|u| s.oob.battalion_formation_for_unit(u).unwrap().id())
        .take(capacity - donors.len() + 1)
        .collect::<Vec<_>>();
    let before = s.clone();
    assert_eq!(
        s.preview_handoff(owner, &ids, Action::ReportTo(group)),
        Err(Reject::Capacity)
    );
    assert!(s == before);
    let fitting = &ids[1..];
    let command = s
        .preview_handoff(owner, fitting, Action::ReportTo(group))
        .unwrap()
        .command();
    assert!(matches!(
        issue(&mut s, command),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    let mut loaded = reload(&s);
    for state in [&mut s, &mut loaded] {
        state.advance_ticks(5);
        assert_eq!(parent(state, leaf), Some(group));
        assert_eq!(
            state
                .effective_operational_manoeuvre_battalion_ids(group)
                .len(),
            capacity
        );
        assert_eq!(state.battle_groups().count(), 0);
    }
    assert!(s == loaded);
}

#[test]
fn handoff_bounded_history_keeps_latest_records_and_rejects_corrupt_retry_time() {
    let (mut s, _, _, id, _) = pending();
    s.handoffs.records.get_mut(&id).unwrap().next_check = SimTick::ZERO;
    assert!(FrozenSimulation::capture(&s).is_err());
    let mut s = fixture();
    let leaf = s
        .oob
        .battalion_formation_for_unit(UnitId::new(1001))
        .unwrap()
        .id();
    for _ in 0..=MAX_HISTORY / 2 {
        complete(&mut s, leaf, Action::Independent);
        complete(&mut s, leaf, Action::Organic);
    }
    assert_eq!(s.handoffs.records.len(), MAX_HISTORY);
    assert!(s.handoff(1).is_none());
    assert_eq!(s.handoff_for(leaf).unwrap().id, s.handoff_revision());
    assert!(s.handoffs.independence.0.is_empty());
    reload(&s);
}

fn rapid_preview(command: &GameCommand) -> &HandoffPreview {
    let GameCommand::Reorganise { preview, .. } = command else {
        panic!("rapid assignment must use handoff admission");
    };
    preview
}

fn two_corps_one_army(s: &mut GameState) -> (FormationId, [FormationId; 2]) {
    let (army_id, first) = army(s, &[110]);
    let (other, second) = army(s, &[130]);
    // This fixture compares an unchanged physical roster during reporting.
    issue(
        s,
        GameCommand::SetCommandRetention {
            formation: other,
            retain: true,
        },
    );
    complete(s, second, Action::ReportTo(army_id));
    (army_id, [first, second])
}

#[test]
fn rapid_assignment_balances_strength_and_batches_reporting_edges() {
    let mut s = fixture();
    let (army_id, [first, second]) = two_corps_one_army(&mut s);
    let division = FormationId::new(140);
    let regiment = FormationId::new(112);
    let brigade = FormationId::new(115);
    let ids = [division, regiment, brigade];
    // Make the later Corps weaker without changing its effective Battalion count.
    for unit in s.effective_operational_manoeuvre_battalion_ids(second) {
        let unit = s.units.get_mut(&unit).unwrap();
        unit.set_combat_state_for_test(
            unit.organisation(),
            crate::Strength::new(50),
            unit.disposition(),
        );
    }
    let before = s.clone();
    let preview = s
        .preview_rapid_assignment(actor(&s), &ids, Some(army_id))
        .unwrap();
    let reversed = [brigade, regiment, division];
    assert_eq!(
        preview,
        s.preview_rapid_assignment(actor(&s), &reversed, Some(army_id))
            .unwrap()
    );
    assert!(s == before);
    assert!(preview.requires_review);
    let reviewed = rapid_preview(&preview.command);
    assert_eq!(reviewed.destination_for(division), Some(second));
    assert_eq!(reviewed.destination_for(regiment), Some(first));
    assert_eq!(reviewed.destination_for(brigade), Some(first));
    let enemy = s.unique_country_for_faction(FactionId::SideB).unwrap();
    assert!(s.apply_country_command(enemy, &preview.command).is_err());
    assert!(s == before);
    assert!(matches!(
        issue(&mut s, preview.command),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(
        s.operational_membership_revision(),
        before.operational_membership_revision() + 1
    );
    assert_eq!(s.units, before.units);
    assert_eq!(s.orders, before.orders);
    assert_eq!(
        s.oob.definition().formations,
        before.oob.definition().formations
    );
    assert_eq!(parent(&s, division), Some(second));
    assert_eq!(parent(&s, brigade), Some(first));
    assert_eq!(parent(&s, regiment), Some(first));
    s.validate_combat_indexes().unwrap();
}

#[test]
fn rapid_assignment_accepts_mixed_corps_and_division_then_unassigns() {
    let mut s = fixture();
    let (army_id, first) = army(&mut s, &[110]);
    let (old, second) = army(&mut s, &[130]);
    let division = FormationId::new(140);
    let reviewed = s
        .preview_rapid_assignment(actor(&s), &[second, division], Some(army_id))
        .unwrap();
    let proposed = rapid_preview(&reviewed.command);
    assert_eq!(proposed.destination_for(second), Some(army_id));
    assert_eq!(proposed.destination_for(division), Some(first));
    assert!(matches!(
        issue(&mut s, reviewed.command),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(parent(&s, second), Some(army_id));
    assert_eq!(parent(&s, division), Some(first));
    let hq = s.oob.formation(second).unwrap().hq_unit();
    let reviewed = s
        .preview_rapid_assignment(actor(&s), &[second, division], None)
        .unwrap();
    assert!(reviewed.requires_review);
    assert!(matches!(
        issue(&mut s, reviewed.command),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(parent(&s, second), None);
    assert_eq!(parent(&s, division), None);
    assert_eq!(s.oob.administrative_parent(second).unwrap().id(), old);
    assert_eq!(s.oob.formation(second).unwrap().hq_unit(), hq);
    reload(&s);
}

#[test]
fn rapid_assignment_batch_retains_compatible_march_across_reload() {
    let mut s = fixture();
    let (army_id, _) = two_corps_one_army(&mut s);
    let division = FormationId::new(140);
    let regiment = FormationId::new(112);
    let move_preview = s
        .preview_formation_relocation(RelocationRequest {
            issuing_faction: SIDE,
            formation: division,
            hq_destination: MicroHexCoord::new(-5, 0),
            facing: HexDirection::East,
        })
        .unwrap();
    let CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) = issue(
        &mut s,
        GameCommand::RepositionFormation {
            preview: Box::new(move_preview),
        },
    ) else {
        panic!("reposition")
    };
    let reviewed = s
        .preview_rapid_assignment(actor(&s), &[division, regiment], Some(army_id))
        .unwrap();
    assert!(reviewed.requires_review);
    let proposal = rapid_preview(&reviewed.command).clone();
    assert_eq!(proposal.waiting, None);
    let before = s.relocation_plan(plan_id).unwrap().clone();
    let CommandResult::Handoff(Outcome::Completed(ticket)) = issue(&mut s, reviewed.command) else {
        panic!("compatible movement should not block reporting")
    };
    assert_eq!(parent(&s, division), proposal.destination_for(division));
    assert_eq!(parent(&s, regiment), proposal.destination_for(regiment));
    assert_eq!(s.relocation_plan(plan_id), Some(&before));
    assert_eq!(s.handoff(ticket).unwrap().status, HandoffStatus::Completed);
    let mut loaded = reload(&s);
    s.advance_ticks(RETRY);
    loaded.advance_ticks(RETRY);
    assert!(s == loaded);
}

#[test]
fn rapid_assignment_same_immediate_superior_unassigns_and_stale_destination_rejects() {
    let mut s = fixture();
    let (army_id, [first, second]) = two_corps_one_army(&mut s);
    let division = FormationId::new(140);
    let regiment = FormationId::new(112);
    let country = actor(&s);
    let single = s
        .preview_rapid_assignment(country, &[regiment], Some(first))
        .unwrap();
    assert!(!single.requires_review);
    assert!(matches!(
        issue(&mut s, single.command),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(
        s.preview_rapid_assignment(country, &[division, regiment], Some(first)),
        Err(Reject::Selection)
    );
    let detach = s
        .preview_rapid_assignment(country, &[regiment], Some(first))
        .unwrap();
    assert!(!detach.requires_review);
    assert_eq!(rapid_preview(&detach.command).action, Action::Independent);
    assert!(matches!(
        issue(&mut s, detach.command),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(parent(&s, regiment), None);
    let organic = s
        .oob
        .effective_children(FormationId::new(110), s.clock.elapsed())
        .into_iter()
        .find(|f| f.kind() == FormationKind::Regiment)
        .unwrap()
        .id();
    assert_eq!(
        s.preview_rapid_assignment(country, &[organic], None),
        Err(Reject::SharedHeadquarters)
    );
    let proposed = s
        .preview_rapid_assignment(country, &[division, regiment], Some(army_id))
        .unwrap();
    let mut forged = proposed.command.clone();
    if let GameCommand::Reorganise { preview, .. } = &mut forged
        && let Action::ReportToArmy { destinations, .. } = &mut preview.action
    {
        destinations[MAX_SELECTED - 1] = first;
    } else {
        panic!("expected Army allocation")
    }
    let before = s.clone();
    assert!(matches!(
        issue(&mut s, forged),
        CommandResult::Handoff(Outcome::Rejected(_))
    ));
    assert!(s == before);
    let reviewed = rapid_preview(&proposed.command);
    assert!(
        [division, regiment]
            .iter()
            .any(|&id| reviewed.destination_for(id) == Some(second))
    );
    complete(&mut s, second, Action::Independent);
    let before = s.clone();
    assert!(matches!(
        issue(&mut s, proposed.command),
        CommandResult::Handoff(Outcome::Rejected(_))
    ));
    assert!(s == before);
}
