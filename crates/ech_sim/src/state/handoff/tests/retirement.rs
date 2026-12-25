use super::*;

fn infantry_counts(count: u32) -> [u32; crate::BattalionType::ALL.len()] {
    crate::BattalionType::ALL.map(|kind| {
        if kind == crate::BattalionType::Infantry {
            count
        } else {
            0
        }
    })
}

#[test]
fn transferring_the_last_corps_retires_the_empty_army_and_headquarters() {
    let mut s = fixture();
    let (home, corps) = army(&mut s, &[110, 112]);
    let (receiver, _) = army(&mut s, &[130, 140]);
    let hq = s.oob.formation(home).unwrap().hq_unit().unwrap();
    let members = s.effective_operational_manoeuvre_battalion_ids(corps);
    let transfer = s
        .preview_handoff(actor(&s), &[corps], Action::ReportTo(receiver))
        .unwrap();
    assert!(matches!(
        issue(&mut s, transfer.command()),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(parent(&s, corps), Some(receiver));
    assert_eq!(
        s.effective_operational_manoeuvre_battalion_ids(corps),
        members
    );
    assert!(s.oob.effective_children(home, s.clock.elapsed()).is_empty());
    assert!(
        !s.unit(hq).unwrap().is_on_map(),
        "Empty Army HQ still occupies a hex"
    );
    assert!(!s.oob.formation(home).unwrap().is_active());
    let mut restored = reload(&s);
    assert!(
        restored
            .preview_handoff(actor(&restored), &[corps], Action::Organic)
            .is_err()
    );
    assert!(
        restored
            .preview_command_transfer(actor(&restored), &[corps], Some(home))
            .is_err()
    );
    assert!(matches!(
        issue(
            &mut restored,
            GameCommand::DisbandEmptyCommand { formation: home }
        ),
        CommandResult::CommandLifecycleRejected(_)
    ));
}

#[test]
fn explicitly_retained_army_survives_and_can_be_released_only_by_its_owner() {
    let mut s = fixture();
    let (home, corps) = army(&mut s, &[110]);
    let (other, _) = army(&mut s, &[130]);
    let disband = GameCommand::DisbandEmptyCommand { formation: home };
    let keep = GameCommand::SetCommandRetention {
        formation: home,
        retain: true,
    };
    let enemy = s.unique_country_for_faction(SIDE.opposite()).unwrap();
    let before = s.clone();
    assert!(s.apply_country_command(enemy, &keep).is_err());
    assert!(matches!(
        s.apply_command(&keep),
        CommandResult::CommandLifecycleRejected(_)
    ));
    assert!(matches!(
        issue(&mut s, disband.clone()),
        CommandResult::CommandLifecycleRejected(_)
    ));
    assert!(before == s);
    assert!(matches!(
        issue(&mut s, keep),
        CommandResult::CommandRetentionSet { retain: true, .. }
    ));
    let mut s = reload(&s);
    complete(&mut s, corps, Action::ReportTo(other));
    assert!(s.command_retained(home));
    assert!(s.can_disband_empty_command(home).is_err());
    issue(
        &mut s,
        GameCommand::SetCommandRetention {
            formation: home,
            retain: false,
        },
    );
    assert!(s.apply_country_command(enemy, &disband).is_err());
    assert_eq!(
        issue(&mut s, disband),
        CommandResult::EmptyCommandDisbanded { formation: home }
    );
    assert!(!s.oob.formation(home).unwrap().is_active());
    reload(&s);
}

#[test]
fn direct_last_division_transfer_releases_all_three_empty_echelons() {
    let mut s = fixture();
    let (home, corps) = army(&mut s, &[110]);
    let (_, target) = army(&mut s, &[130]);
    let CommandResult::ArmyGroupFormation(crate::ArmyGroupFormationResult::Created {
        army_group,
        ..
    }) = issue(
        &mut s,
        GameCommand::FormArmyGroup {
            issuing_faction: SIDE,
            subordinate_formations: vec![home],
        },
    )
    else {
        panic!("group")
    };
    let division = FormationId::new(110);
    let cmd = s
        .preview_command_transfer(actor(&s), &[division], Some(target))
        .unwrap();
    assert!(matches!(
        issue(&mut s, cmd),
        CommandResult::CommandAssignment(crate::CommandAssignmentResult::Transferred { .. })
    ));
    assert_eq!(parent(&s, division), Some(target));
    for id in [corps, home, army_group] {
        let f = s.oob.formation(id).unwrap();
        assert!(!f.is_active(), "still active {id:?}");
        assert!(
            s.oob
                .active_operational_assignment(id, s.clock.elapsed())
                .is_none()
        );
        assert_eq!(
            s.unit(f.hq_unit().unwrap()).unwrap().disposition(),
            UnitDisposition::Disbanded
        );
    }
    assert_eq!(s.battalion_composition(target), infantry_counts(18));
    reload(&s);
}

#[test]
fn staffed_army_returns_personnel_and_stock_without_casualties_and_can_recall_officers() {
    let mut s = fixture();
    let (home, corps) = army(&mut s, &[110]);
    let (other, _) = army(&mut s, &[130]);
    let hq = s.oob.formation(home).unwrap().hq_unit().unwrap();
    s.advance_ticks(96);
    let ids = s
        .commanders_for_formation(home)
        .iter()
        .map(|o| o.id)
        .collect::<Vec<_>>();
    let actual = s.unit_personnel_status(hq).unwrap().actual;
    assert!(
        actual.total() > 0 && !ids.is_empty(),
        "unfunded HQ {actual:?}"
    );
    let country = actor(&s);
    let pools = s.country_personnel_pools(country).unwrap();
    let losses = s.country_personnel_losses(country);
    let supply = s.country(country).unwrap().national_supply;
    let local = s.unit_supply_status(hq).unwrap().stock;
    let cmd = s
        .preview_handoff(country, &[corps], Action::ReportTo(other))
        .unwrap()
        .command();
    assert!(matches!(
        issue(&mut s, cmd),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    let returned = s.country_personnel_pools(country).unwrap();
    assert_eq!(returned.regular, pools.regular + u64::from(actual.regular));
    assert_eq!(returned.ncos, pools.ncos + u64::from(actual.ncos));
    assert_eq!(
        returned.officers,
        pools.officers + u64::from(actual.officers)
    );
    assert_eq!(s.country_personnel_losses(country), losses);
    assert_eq!(
        s.country(country).unwrap().national_supply,
        supply + u64::from(local)
    );
    let mut s = reload(&s);
    assert!(
        ids.iter()
            .all(|id| s.command_personnel.records[id].status == crate::OfficerStatus::Reserve)
    );
    let (new_army, _) = army(&mut s, &[140]);
    s.advance_ticks(96);
    assert!(
        ids.iter()
            .all(|id| s.command_personnel.records[id].formation == Some(new_army))
    );
    reload(&s);
}

#[test]
fn a_scheduled_attachment_protects_an_empty_corps_through_expiry() {
    let mut game = fixture();
    let (army_id, corps) = army(&mut game, &[110]);
    let (_, destination) = army(&mut game, &[130]);
    let mut definition = game.oob.definition().clone();
    definition
        .operational_assignments
        .push(OperationalAssignment {
            assignment_id: 987,
            assignee: FormationId::new(140),
            operational_parent: corps,
            effective_tick: SimTick::new(2),
            expiry_tick: Some(SimTick::new(4)),
            sequence: 987,
        });
    game.install_order_of_battle(definition).unwrap();
    complete(
        &mut game,
        FormationId::new(110),
        Action::ReportTo(destination),
    );
    assert!(game.can_disband_empty_command(corps).is_err());
    assert_eq!(game.battalion_composition(corps), infantry_counts(0));
    let mut game = reload(&game);
    game.advance_ticks(3);
    assert_eq!(game.battalion_composition(corps), infantry_counts(9));
    game.advance_ticks(2);
    assert!(game.oob.formation(army_id).unwrap().is_active());
    assert!(game.can_disband_empty_command(corps).is_ok());
    assert_eq!(game.battalion_composition(corps), infantry_counts(0));
}

#[test]
fn active_front_and_waiting_handoff_keep_the_last_corps_until_completion() {
    let mut s = fixture();
    let (home, owner) = army(&mut s, &[110]);
    let (_, target) = army(&mut s, &[130, 140]);
    let source = player_orders::front(&mut s, target);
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
        panic!("march")
    };
    let preview = s
        .preview_handoff(
            actor(&s),
            &[FormationId::new(110)],
            Action::ReportAndJoin {
                superior: target,
                source,
            },
        )
        .unwrap();
    let CommandResult::Handoff(Outcome::Pending(ticket, _)) = issue(&mut s, preview.command())
    else {
        panic!("waiting")
    };
    let mut s = reload(&s);
    assert!(s.oob.formation(owner).unwrap().is_active());
    assert!(s.can_disband_empty_command(owner).is_err());
    issue(
        &mut s,
        GameCommand::CancelFormationRelocation {
            issuing_faction: SIDE,
            plan_id,
        },
    );
    s.advance_ticks(RETRY);
    assert_eq!(s.handoff(ticket).unwrap().status, HandoffStatus::Completed);
    assert!(s.front_line_order(source).is_some());
    for id in [owner, home] {
        assert!(!s.oob.formation(id).unwrap().is_active());
    }
    reload(&s);
}

#[test]
fn physical_roles_are_available_before_first_tick_without_personnel_or_planning() {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let mut game = crate::build_provisional_scenario(map).unwrap();
    let division = FormationId::new(110);
    assert_eq!(game.battalion_composition(division), infantry_counts(9));
    game.defeat_unit(UnitId::new(1002));
    assert_eq!(game.battalion_composition(division), infantry_counts(8));
}
