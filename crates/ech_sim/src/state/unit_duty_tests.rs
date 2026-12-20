#[test]
fn unit_duty_distinguishes_unassigned_from_arrival_and_does_no_planning() {
    let mut state = command_v13_scenario();
    let id = UnitId::new(1001);
    let duty = state.unit_duty(id).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Unassigned);
    assert_eq!(duty.destination, None);
    assert_eq!(duty.execution, crate::UnitDutyExecution::AwaitingOrders);
    let source = match state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: FormationId::new(110),
        edges: straight_front(0),
    }) {
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => order_id,
        other => panic!("{other:?}"),
    };
    state.advance_ticks(200);
    let primary = state
        .front_line_order(source)
        .unwrap()
        .deployment()
        .assignments()[0];
    let duty = state.unit_duty(primary.unit_id()).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Frontline);
    assert_eq!(duty.destination, Some(primary.target()));
    assert_eq!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
    let before = state.clone();
    let work = state.work_diagnostics();
    for unit in state.units() {
        let duty = state.unit_duty(unit.id()).unwrap();
        let reserve = duty.role == crate::UnitDutyRole::Reserve;
        assert_eq!(
            state.unit_reserve_status(unit.id()),
            Some((reserve, reserve && duty.committed))
        );
    }
    assert_eq!(state.unit_reserve_status(UnitId::new(u32::MAX)), None);
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
}

#[test]
fn unit_duty_manual_protection_does_not_erase_reserve_identity_or_owner() {
    let mut state = command_v13_scenario();
    let formation = FormationId::new(115);
    let owner = match state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
    }) {
        CommandResult::CorpsCreation(crate::CorpsCreationResult::Created { corps_id, .. }) => {
            corps_id
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(
        state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation,
            designated: true,
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(formation))
    );
    let reserve = state.reserve_formation(formation).unwrap();
    let id = *reserve.participants.first().unwrap();
    assert_eq!(state.unit_reserve_status(id), Some((true, false)));
    let hq = state.oob.formation(formation).unwrap().hq_unit().unwrap();
    let target = MicroHexCoord::new(-8, 4);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: id,
        destination: target,
    });
    let duty = state.unit_duty(id).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
    assert_eq!(duty.reserve_owner, Some(owner));
    assert_eq!(duty.reserve_formation, Some(formation));
    assert!(duty.manual_protected);
    assert!(duty.committed);
    assert_eq!(state.unit_reserve_status(id), Some((true, true)));
    assert_eq!(state.unit_reserve_status(hq), Some((false, false)));
    assert_eq!(duty.destination, Some(target));
    assert_eq!(duty.execution, crate::UnitDutyExecution::Moving);
    let headquarters = state.unit_duty(hq).unwrap();
    assert_eq!(headquarters.role, crate::UnitDutyRole::Headquarters);
    assert_eq!(headquarters.reserve_owner, None);
    assert!(headquarters.headquarters_formations.contains(&formation));
}

#[test]
fn unit_duty_army_reserve_keeps_corps_controller_and_army_owner() {
    let mut state = command_v13_scenario();
    let army = command_v13_army(&mut state);
    let corps = state.oob.effective_children(army, state.clock.elapsed())[0].id();
    assert_eq!(
        state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner: army,
            formation: corps,
            designated: true,
        }),
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(corps))
    );
    let unit = *state
        .reserve_formation(corps)
        .unwrap()
        .participants
        .first()
        .unwrap();
    let duty = state.unit_duty(unit).unwrap();
    assert_eq!(duty.role, crate::UnitDutyRole::Reserve);
    assert_eq!(duty.reserve_owner, Some(army));
    assert_eq!(duty.controller, Some(corps));
    assert_eq!(duty.destination, None);
    assert_ne!(duty.execution, crate::UnitDutyExecution::AtAssignedPosition);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: unit,
        destination: MicroHexCoord::new(-9, 4),
    });
    let duty = state.unit_duty(unit).unwrap();
    assert_eq!(duty.reserve_owner, Some(army));
    assert_eq!(duty.controller, Some(corps));
    assert!(duty.manual_protected);
}
