//! Shared checks for the native route and the opt-in Free Play regression.
use ech_core::MicroHexCoord;
use ech_sim::{
    CommandAssignmentRejection, CommandAssignmentResult, CommandResult, FactionId, FormationId,
    FormationKind, FrontLineEdge, GameState, HexDirection, OffensiveExecutionPhase, UnitDutyRole,
};

/// The four founding roots plus the independent 3rd Infantry Division.
pub(super) fn roots(side: FactionId) -> [FormationId; 5] {
    let base = if side == FactionId::SideA { 100 } else { 200 };
    [10, 12, 15, 30, 40].map(|suffix| FormationId::new(base + suffix))
}

pub(super) fn unique(game: &GameState, side: FactionId, kind: FormationKind) -> FormationId {
    let mut matches = game
        .oob()
        .formations()
        .filter(|f| f.faction() == side && f.kind() == kind);
    let first = matches.next().expect("command created");
    assert!(matches.next().is_none());
    first.id()
}

pub(super) fn front(side: FactionId) -> Vec<FrontLineEdge> {
    front_rows(side, -3..=0)
}

pub(super) fn front_rows(
    side: FactionId,
    rows: std::ops::RangeInclusive<i32>,
) -> Vec<FrontLineEdge> {
    let edges = rows.flat_map(|r| {
        let west = MicroHexCoord::new(0, r);
        [
            FrontLineEdge::new(west, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
            FrontLineEdge::new(west, MicroHexCoord::new(1, r), HexDirection::East),
        ]
    });
    if side == FactionId::SideA {
        edges.collect()
    } else {
        edges
            .rev()
            .map(|edge| {
                let direction = match edge.direction() {
                    HexDirection::NorthEast => HexDirection::SouthWest,
                    HexDirection::East => HexDirection::West,
                    _ => unreachable!("the two directions above"),
                };
                FrontLineEdge::new(edge.opposing(), edge.friendly(), direction)
            })
            .collect()
    }
}

pub(super) fn objective(side: FactionId) -> Vec<MicroHexCoord> {
    match side {
        FactionId::SideA => (-3..=0).map(|r| MicroHexCoord::new(2, r)).collect(),
        FactionId::SideB => (-3..=0).rev().map(|r| MicroHexCoord::new(-1, r)).collect(),
    }
}

pub(super) fn battalions(game: &GameState, id: FormationId) -> usize {
    game.effective_operational_manoeuvre_battalion_ids(id).len()
}

pub(super) fn army_with_two_corps(
    game: &GameState,
    side: FactionId,
    retained: Option<FormationId>,
) -> FormationId {
    let army = unique(game, side, FormationKind::Army);
    assert_eq!(battalions(game, army), 25);
    let children = game.oob().effective_children(army, game.clock().elapsed());
    assert_eq!(children.len(), 2);
    assert!(
        children
            .iter()
            .all(|f| f.kind() == FormationKind::ArmyCorps)
    );
    if let Some(id) = retained {
        assert!(children.iter().any(|f| f.id() == id));
        assert_eq!(battalions(game, id), 12);
    }
    let division = roots(side)[4];
    assert_eq!(battalions(game, division), 9);
    assert!(
        game.oob()
            .effective_parent(division, game.clock().elapsed())
            .is_none()
    );
    army
}

pub(super) fn target(game: &GameState, side: FactionId) -> FormationId {
    let army = unique(game, side, FormationKind::Army);
    let line = game.front_line_order_for_formation(army).unwrap();
    let delegated = game.army_delegation(line.id()).unwrap();
    assert_eq!(delegated.children.len(), 2);
    assert_eq!(delegated.child_objectives.len(), 2);
    let plan = game.offensive_plan_for_source(line.id()).unwrap();
    assert_eq!(plan.execution.phase, OffensiveExecutionPhase::Active);
    assert!(!plan.objective_cells.is_empty());
    assert_eq!(
        plan.execution.posture,
        ech_sim::OffensivePosture::Aggressive
    );
    assert_eq!(
        plan.execution.reserve_policy,
        ech_sim::OffensiveReservePolicy::Percent10
    );
    let country = game.unique_country_for_faction(side).unwrap();
    let division = roots(side)[4];
    assert_eq!(
        game.preview_command_transfer(country, &[division], Some(army)),
        Err(CommandAssignmentRejection::InvalidEchelon)
    );
    for (&id, &source) in &delegated.children {
        let plan = game.offensive_plan_for_source(source).unwrap();
        assert_eq!(plan.owner, id);
        assert_eq!(plan.execution.phase, OffensiveExecutionPhase::Active);
        assert!(!plan.execution.participants.is_empty());
        assert_eq!(delegated.child_objectives.get(&id), Some(&plan.id));
        game.preview_command_transfer(country, &[division], Some(id))
            .expect("each existing Corps must accept an uncommitted arrival");
    }
    delegated
        .children
        .keys()
        .copied()
        .min_by_key(|&id| (battalions(game, id), id))
        .unwrap()
}

pub(super) fn assert_held_out(game: &GameState, side: FactionId, corps: FormationId) {
    let army = unique(game, side, FormationKind::Army);
    let division = roots(side)[4];
    let line = game.front_line_order_for_formation(corps).unwrap();
    assert_eq!(game.reinforcement_front(division), Some(line.id()));
    assert_eq!(
        game.oob()
            .effective_parent(division, game.clock().elapsed())
            .unwrap()
            .id(),
        corps
    );
    assert_eq!(battalions(game, army), 34);
    assert!(!line.participating_formations().contains(&division));
    let ids = game.effective_operational_manoeuvre_battalion_ids(division);
    assert_eq!(ids.len(), 9);
    for id in ids {
        let duty = game.unit_duty(id).unwrap();
        assert_eq!(duty.role, UnitDutyRole::Unassigned);
        assert!(duty.source.is_none() && duty.offensive.is_none() && duty.controller.is_none());
        assert!(duty.reserve_owner.is_none() && !duty.committed);
        for source in game.front_line_orders() {
            assert!(!source.deployment().unit_ids().contains(&id));
        }
        for plan in game.offensive_plans() {
            assert!(plan.execution.participants.iter().all(|p| p.unit_id != id));
        }
    }
}

/// Removed participants can remain in history. Check actual execution across
/// both delegated Corps, keeping the Army master and every original roster.
pub(super) fn verify_participation(
    before: &GameState,
    game: &GameState,
    side: FactionId,
    corps: FormationId,
    participating: bool,
) {
    let army = unique(game, side, FormationKind::Army);
    let division = roots(side)[4];
    let line = game.front_line_order_for_formation(corps).unwrap();
    let expected = usize::from(participating) * 9;
    assert_eq!(battalions(game, army), 34);
    assert_eq!(battalions(game, division), 9);
    assert_eq!(
        game.oob()
            .effective_parent(division, game.clock().elapsed())
            .unwrap()
            .id(),
        corps
    );
    assert_eq!(
        line.participating_formations().contains(&division),
        participating
    );
    let duties = game.operation_participation(division);
    assert_eq!(duties.frontage, expected);
    assert_eq!(duties.offensive, expected);
    let original = before.operation_participation(army).offensive;
    assert_eq!(
        game.operation_participation(army).offensive,
        original + expected
    );
    let members = game.effective_operational_manoeuvre_battalion_ids(division);
    for old in before.offensive_plans() {
        let current = game
            .offensive_plan(old.id)
            .expect("original operation retained");
        assert_eq!(current.source, old.source);
        assert_eq!(current.objective_cells, old.objective_cells);
        assert_eq!(current.execution.phase, old.execution.phase);
        let active = |p: &&ech_sim::OffensiveParticipant| {
            p.status != ech_sim::OffensiveParticipantStatus::Removed
        };
        let roster = current
            .execution
            .participants
            .iter()
            .filter(active)
            .map(|p| p.unit_id)
            .collect::<Vec<_>>();
        let additions = if current.source == line.id() {
            expected
        } else {
            0
        };
        assert_eq!(
            roster.len(),
            old.execution.participants.iter().filter(active).count() + additions
        );
        for p in old.execution.participants.iter().filter(active) {
            assert!(roster.contains(&p.unit_id));
        }
        for unit in &members {
            assert_eq!(
                roster.iter().filter(|id| *id == unit).count(),
                usize::from(additions > 0)
            );
        }
    }
    eprintln!(
        "Army command 34 Bn, active offensive {} Bn, 3rd Division frontage {} and offensive {} Bn",
        original + expected,
        duties.frontage,
        duties.offensive
    );
}

/// Check every admission effect at the same paused tick. A direct country
/// command provides an independent oracle for leaked UI movement or orders.
pub(super) fn verify(before: &GameState, after: &GameState, side: FactionId, corps: FormationId) {
    let army = unique(before, side, FormationKind::Army);
    let division = roots(side)[4];
    let country = before.unique_country_for_faction(side).unwrap();
    let source = before.front_line_order_for_formation(army).unwrap().id();
    assert_eq!(battalions(before, army), 25);
    assert_eq!(battalions(after, corps), battalions(before, corps) + 9);
    assert_eq!(
        before.army_delegation(source),
        after.army_delegation(source)
    );
    assert!(before.front_line_orders().eq(after.front_line_orders()));
    assert!(before.offensive_plans().eq(after.offensive_plans()));
    for line in before.front_line_orders() {
        assert_eq!(
            before.defensive_operation(line.id()),
            after.defensive_operation(line.id())
        );
        assert_eq!(
            before.front_line_effective_generation(line.id()),
            after.front_line_effective_generation(line.id())
        );
    }
    assert!(before.oob().formations().eq(after.oob().formations()));
    for formation in before.oob().formations() {
        assert_eq!(
            before.commander_for_formation(formation.id()),
            after.commander_for_formation(formation.id())
        );
        assert_eq!(
            before.reserve_formation(formation.id()),
            after.reserve_formation(formation.id())
        );
    }
    assert_eq!(before.country(country), after.country(country));
    assert_eq!(
        before.country_personnel_pools(country),
        after.country_personnel_pools(country)
    );
    assert_eq!(
        before.country_personnel_summary(country),
        after.country_personnel_summary(country)
    );
    assert_eq!(before.supply_state(), after.supply_state());
    assert!(before.units().eq(after.units()));
    assert!(before.orders().eq(after.orders()));
    for unit in before.units() {
        let id = unit.id();
        assert_eq!(before.unit_country(id), after.unit_country(id));
        assert_eq!(
            before.unit_duty(id),
            after.unit_duty(id),
            "duty changed for {id:?}"
        );
    }
    assert_held_out(after, side, corps);
    let mut reference = before.clone();
    let command = before
        .preview_command_transfer(country, &[division], Some(corps))
        .unwrap();
    assert_eq!(
        reference.apply_country_command(country, &command).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Transferred {
            formations: vec![division],
            parent: Some(corps),
        })
    );
    assert!(
        after == &reference,
        "unexpected side effects beyond one country-authorised transfer"
    );
    assert_eq!(
        reference.apply_country_command(country, &command).unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Rejected(
            CommandAssignmentRejection::StaleMembership
        ))
    );
    assert!(after == &reference);
    eprintln!(
        "Project Echelon {side:?} {army:?} 25 + 9 = 34 via {corps:?}. Both delegated sources, all active plans, duties, controllers, units, orders and balances preserved. Nine unassigned battalions."
    );
}
