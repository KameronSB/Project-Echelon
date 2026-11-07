use super::*;

fn fixture(count: u32, pools: PersonnelPools) -> GameState {
    let mut map = MicroHexMap::new();
    for index in 0..count + 3 {
        let cell = MicroHexCoord::new(index as i32, 0);
        map.insert(ech_core::MicroHexTile::new(
            cell,
            ech_core::TerrainClass::Plains,
            ech_core::Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut state = GameState::new(map);
    let cells: Vec<_> = state.map().iter().map(|t| t.coordinate()).collect();
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    for id in 1..=count {
        state
            .insert_unit(Unit::new(
                UnitId::new(id),
                FactionId::SideA,
                format!("Personnel {id}"),
                MicroHexCoord::new(id as i32, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
    }
    state
        .enable_personnel(PersonnelConfig::v1(
            [pools, PersonnelPools::default()],
            SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state
}

#[test]
fn conversion_is_atomic_typed_and_conserved() {
    let mut state = fixture(1, PersonnelPools::new(10, 0, 0, 0));
    let before = state.clone();
    assert_eq!(
        state.admit_personnel_conversion(FactionId::SideA, PersonnelCategory::Officer, 11),
        PersonnelCommandResult::Rejected(PersonnelCommandFailure::InsufficientRaw {
            available: 10
        })
    );
    assert_eq!(state, before);
    assert_eq!(
        state.admit_personnel_conversion(FactionId::SideA, PersonnelCategory::Officer, 10),
        PersonnelCommandResult::Converted {
            category: PersonnelCategory::Officer,
            quantity: 10
        }
    );
    assert_eq!(
        state.personnel_pools(FactionId::SideA),
        Some(PersonnelPools::new(0, 0, 0, 10))
    );
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn repeated_small_and_mass_losses_are_exact_and_do_not_immunise_officers() {
    let mut state = fixture(1, PersonnelPools::default());
    for _ in 0..50 {
        state.apply_loss_budget(&[UnitId::new(1)], 0, 1);
    }
    let status = state.unit_personnel_status(UnitId::new(1)).unwrap();
    assert_eq!(status.actual.total(), 450);
    assert_eq!(status.losses.total(), 450);
    assert!(status.losses.ncos > 0 && status.losses.officers > 0);
    state.apply_loss_budget(&[UnitId::new(1)], 0, u32::MAX);
    let status = state.unit_personnel_status(UnitId::new(1)).unwrap();
    assert_eq!(status.actual.total(), 0);
    assert_eq!(status.losses.total(), 900);
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn typed_scarce_replacements_are_fair_bounded_and_preserve_organisation() {
    let mut state = fixture(3, PersonnelPools::new(0, 12, 0, 0));
    for id in 1..=3 {
        state
            .set_initial_unit_personnel(UnitId::new(id), PersonnelCounts::new(700, 80, 20))
            .unwrap();
    }
    state.admit_automatic_personnel_conversion(FactionId::SideA, false);
    state.advance_ticks(4);
    let counts: Vec<_> = (1..=3)
        .map(|id| {
            state
                .unit_personnel_status(UnitId::new(id))
                .unwrap()
                .actual
                .regular
        })
        .collect();
    assert_eq!(counts, [704, 704, 704]);
    assert_eq!(state.personnel_pools(FactionId::SideA).unwrap().regular, 0);
    assert_eq!(state.validate_personnel(), Ok(()));
    for id in 1..=3 {
        assert_eq!(
            state.unit(UnitId::new(id)).unwrap().organisation().value(),
            100
        );
    }
}

#[test]
fn auto_conversion_is_only_eligible_capped_demand() {
    let mut state = fixture(1, PersonnelPools::new(1000, 0, 0, 0));
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(700, 70, 10))
        .unwrap();
    state.advance_one_tick();
    assert_eq!(
        state
            .unit_personnel_status(UnitId::new(1))
            .unwrap()
            .actual
            .total(),
        784
    );
    assert_eq!(state.personnel_pools(FactionId::SideA).unwrap().raw, 996);
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn isolation_and_disabled_delivery_do_not_bank_a_refill() {
    let mut state = fixture(1, PersonnelPools::new(1000, 1000, 1000, 1000));
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(400, 40, 10))
        .unwrap();
    state
        .set_control(MicroHexCoord::new(1, 0), TerritorialControl::Neutral)
        .unwrap();
    state.advance_ticks(100);
    assert_eq!(
        state
            .unit_personnel_status(UnitId::new(1))
            .unwrap()
            .actual
            .total(),
        450
    );
    assert_eq!(
        state.unit_personnel_status(UnitId::new(1)).unwrap().reason,
        ReplacementReason::Isolated
    );
    state
        .set_control(
            MicroHexCoord::new(1, 0),
            TerritorialControl::Controlled(FactionId::SideA),
        )
        .unwrap();
    state.advance_one_tick();
    assert!(
        state
            .unit_personnel_status(UnitId::new(1))
            .unwrap()
            .actual
            .total()
            <= 455
    );
    state.admit_unit_replacements(FactionId::SideA, UnitId::new(1), false);
    let actual = state.unit_personnel_status(UnitId::new(1)).unwrap().actual;
    state.advance_ticks(100);
    assert_eq!(
        state.unit_personnel_status(UnitId::new(1)).unwrap().actual,
        actual
    );
}

#[test]
fn fractional_hq_entitlement_delivers_one_person_after_four_ticks() {
    let mut state = fixture(0, PersonnelPools::new(100, 0, 0, 0));
    state
        .insert_unit(Unit::new_with_role(
            UnitId::new(7),
            FactionId::SideA,
            "Runtime HQ",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    assert_eq!(
        state
            .unit_personnel_status(UnitId::new(7))
            .unwrap()
            .actual
            .total(),
        0
    );
    state.advance_ticks(3);
    assert_eq!(
        state
            .unit_personnel_status(UnitId::new(7))
            .unwrap()
            .actual
            .total(),
        0
    );
    state.advance_one_tick();
    assert_eq!(
        state
            .unit_personnel_status(UnitId::new(7))
            .unwrap()
            .actual
            .total(),
        1
    );
    assert_eq!(state.personnel_pools(FactionId::SideA).unwrap().raw, 99);
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn staffing_changes_both_attack_and_defence_without_double_counting_strength() {
    let mut state = fixture(1, PersonnelPools::default());
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], true),
        12
    );
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], false),
        10
    );
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(400, 80, 20))
        .unwrap();
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], true),
        6
    );
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], false),
        5
    );
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(400, 0, 0))
        .unwrap();
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], true),
        3
    );
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], false),
        3
    );
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(0, 0, 0))
        .unwrap();
    assert_eq!(
        state.aggregate_unit_combat_value(&[UnitId::new(1)], true),
        0
    );
    assert!(
        !state
            .unit(UnitId::new(1))
            .unwrap()
            .is_organised_combat_unit()
    );
}

#[test]
fn personnel_apportionment_property_bounds_and_exact_totals() {
    for regular in 0..12 {
        for ncos in 0..5 {
            for officers in 0..3 {
                let counts = PersonnelCounts::new(regular, ncos, officers);
                for requested in 0..20 {
                    let result = apportion_categories(counts, requested, &mut [0; 3]);
                    assert!(result.within(counts));
                    assert_eq!(result.total(), counts.total().min(requested));
                }
            }
        }
    }
}

#[test]
fn role_factors_are_monotonic_with_zero_capacity_roles() {
    let authorised = PersonnelCounts::new(10, 0, 0);
    let mut previous = 0;
    for regular in 0..=10 {
        let record = UnitPersonnel::new(
            FactionId::SideA,
            authorised,
            PersonnelCounts::new(regular, 0, 0),
        );
        let (_, leadership, combined) = record.factors(5_000);
        assert_eq!(leadership, 10_000);
        assert!(combined >= previous);
        previous = combined;
    }
    assert_eq!(previous, 10_000);
}

#[test]
fn every_officer_and_regular_lost_is_accounted_on_defeat() {
    let mut state = fixture(1, PersonnelPools::default());
    state.apply_loss_budget(&[UnitId::new(1)], 10, 7);
    state.defeat_unit(UnitId::new(1));
    let status = state.unit_personnel_status(UnitId::new(1)).unwrap();
    assert_eq!(status.actual.total(), 0);
    assert_eq!(status.losses.total(), 900);
    assert_eq!(status.reason, ReplacementReason::Destroyed);
    assert_eq!(state.validate_personnel(), Ok(()));
    assert_eq!(
        state
            .faction_personnel_summary(FactionId::SideA)
            .unwrap()
            .authorised
            .total(),
        0
    );
}

#[test]
fn combat_and_routing_block_replacements_even_with_full_reserves() {
    let mut state = fixture(1, PersonnelPools::new(100, 100, 100, 100));
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(700, 70, 10))
        .unwrap();
    state.engagements.insert(UnitId::new(1), CombatId::new(99));
    assert_eq!(
        state.unit_personnel_status(UnitId::new(1)).unwrap().reason,
        ReplacementReason::InCombat
    );
    assert!(state.process_personnel_replacements().is_empty());
    state.engagements.clear();
    state
        .units
        .get_mut(&UnitId::new(1))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(10),
            crate::Strength::new(86),
            UnitDisposition::Routed,
        );
    assert_eq!(
        state.unit_personnel_status(UnitId::new(1)).unwrap().reason,
        ReplacementReason::Routed
    );
    assert!(state.process_personnel_replacements().is_empty());
}

#[test]
fn delivery_does_not_directly_recover_organisation_or_supply_stock() {
    let mut state = fixture(1, PersonnelPools::new(100, 100, 100, 100));
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(700, 80, 20))
        .unwrap();
    state
        .units
        .get_mut(&UnitId::new(1))
        .unwrap()
        .set_combat_state_for_test(
            crate::Organisation::new(40),
            crate::Strength::new(88),
            UnitDisposition::Active,
        );
    let changed = state.process_personnel_replacements();
    assert_eq!(changed, [UnitId::new(1)]);
    assert_eq!(
        state.unit(UnitId::new(1)).unwrap().organisation().value(),
        40
    );
    assert_eq!(
        state
            .unit(UnitId::new(1))
            .unwrap()
            .maximum_organisation()
            .value(),
        100
    );
    assert!(state.supply_config().is_none());
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn recurring_single_raw_person_is_fair_to_units_and_categories() {
    let mut state = fixture(3, PersonnelPools::new(36, 0, 0, 0));
    for id in 1..=3 {
        state
            .set_initial_unit_personnel(UnitId::new(id), PersonnelCounts::new(700, 70, 10))
            .unwrap();
    }
    // One shared raw person per pulse, introduced from the finite initial pool.
    state.personnel.reserves[0].raw = 1;
    for tick in 0..36 {
        if tick > 0 {
            state.personnel.reserves[0].raw += 1;
        }
        state.advance_one_tick();
    }
    let additions: Vec<_> = (1..=3)
        .map(|id| {
            state
                .unit_personnel_status(UnitId::new(id))
                .unwrap()
                .actual
                .total()
                - 780
        })
        .collect();
    assert!(additions.iter().max().unwrap() - additions.iter().min().unwrap() <= 2);
    let summary = state.faction_personnel_summary(FactionId::SideA).unwrap();
    assert!(summary.actual.ncos > 210 && summary.actual.officers > 30);
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn local_supply_stock_does_not_allow_isolated_replacements() {
    let mut state = fixture(3, PersonnelPools::new(100, 100, 100, 100));
    state
        .set_initial_unit_personnel(UnitId::new(3), PersonnelCounts::new(700, 70, 10))
        .unwrap();
    state
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: crate::SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(0, 0),
            output_per_cycle: 100,
            range_cost: 1,
        }]))
        .unwrap();
    state.advance_one_tick();
    assert!(state.unit_supply_status(UnitId::new(3)).unwrap().stock > 0);
    assert_eq!(
        state.unit_personnel_status(UnitId::new(3)).unwrap().reason,
        ReplacementReason::Isolated
    );
    assert_eq!(
        state
            .unit_personnel_status(UnitId::new(3))
            .unwrap()
            .actual
            .total(),
        780
    );
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn missing_deficit_in_saved_authority_is_rejected() {
    let mut state = fixture(1, PersonnelPools::default());
    state
        .set_initial_unit_personnel(UnitId::new(1), PersonnelCounts::new(700, 70, 10))
        .unwrap();
    state.personnel.deficits.clear();
    assert!(state.validate_personnel().is_err());
}

#[test]
fn exhausted_personnel_revision_saturates_without_affecting_transactions() {
    let mut state = fixture(1, PersonnelPools::new(10, 0, 0, 0));
    state.personnel.revision = u64::MAX;
    assert!(matches!(
        state.admit_personnel_conversion(FactionId::SideA, PersonnelCategory::Officer, 1),
        PersonnelCommandResult::Converted { quantity: 1, .. }
    ));
    assert_eq!(state.personnel_revision(), u64::MAX);
    assert_eq!(
        state.personnel_pools(FactionId::SideA).unwrap(),
        PersonnelPools::new(9, 0, 0, 1)
    );
    assert_eq!(state.validate_personnel(), Ok(()));
}

#[test]
fn fractional_headquarters_casualties_survive_save_resume() {
    let map = fixture(0, PersonnelPools::default()).map().clone();
    let mut uninterrupted = GameState::new(map);
    let headquarters = UnitId::new(7);
    uninterrupted
        .insert_unit(Unit::new_with_role(
            headquarters,
            FactionId::SideA,
            "Fractional casualty HQ",
            MicroHexCoord::new(0, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
    uninterrupted
        .enable_personnel(PersonnelConfig::v1(
            [PersonnelPools::default(); 2],
            SupplyOffReplacementPolicy::Blocked,
        ))
        .unwrap();
    // Exercise the production personnel-loss transaction independently of HQ
    // routing: one Strength point is half a person at this establishment.
    uninterrupted.apply_personnel_combat_losses(headquarters, 1);
    let first = uninterrupted.unit_personnel_status(headquarters).unwrap();
    assert_eq!(first.actual.total(), 50);
    assert_eq!(first.losses.total(), 0);
    assert_eq!(
        uninterrupted.personnel.records[&headquarters].casualty_strength_remainder,
        50
    );
    let metadata = crate::SaveMetadata {
        name: "Fractional HQ casualties".into(),
        scenario: "personnel-fractional-casualty-test-v1".into(),
        map_fingerprint: crate::map_fingerprint(uninterrupted.map()),
        content_fingerprint: "c".repeat(64),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let frozen = crate::FrozenSimulation::capture(&uninterrupted).unwrap();
    let bytes = crate::encode_save(&metadata, &frozen).unwrap();
    let (_, decoded) = crate::decode_save(&bytes).unwrap();
    let mut resumed = decoded.restore(uninterrupted.map().clone()).unwrap();
    assert_eq!(resumed.personnel, uninterrupted.personnel);
    for strength_points in 2..=10u64 {
        uninterrupted.apply_personnel_combat_losses(headquarters, 1);
        resumed.apply_personnel_combat_losses(headquarters, 1);
        let status = resumed.unit_personnel_status(headquarters).unwrap();
        assert_eq!(status.losses.total(), strength_points / 2);
        assert_eq!(status.actual.total(), 50 - strength_points / 2);
        assert_eq!(
            resumed.personnel.records[&headquarters].casualty_strength_remainder,
            (strength_points % 2) * 50
        );
        assert_eq!(resumed.personnel, uninterrupted.personnel);
        assert_eq!(resumed.validate_personnel(), Ok(()));
        assert_eq!(
            crate::FrozenSimulation::capture(&resumed)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            crate::FrozenSimulation::capture(&uninterrupted)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
    }
}

#[test]
fn leadership_shortage_scales_fixed_tick_organisation_recovery() {
    let mut state = fixture(2, PersonnelPools::default());
    let full = UnitId::new(1);
    let short = UnitId::new(2);
    state
        .set_initial_unit_personnel(short, PersonnelCounts::new(800, 0, 0))
        .unwrap();
    for unit in [full, short] {
        state.admit_unit_replacements(FactionId::SideA, unit, false);
        state.apply_loss_budget(&[unit], 60, 0);
    }
    let personnel_before =
        [full, short].map(|unit| state.unit_personnel_status(unit).unwrap().actual);
    assert_eq!(
        state
            .unit_personnel_status(full)
            .unwrap()
            .leadership_factor_basis_points,
        10_000
    );
    assert_eq!(
        state
            .unit_personnel_status(short)
            .unwrap()
            .leadership_factor_basis_points,
        5_000
    );
    // Both are stationary, friendly, unengaged and supply-off. Only leadership
    // differs; replacements cannot change it during the recovery pulse.
    state.advance_ticks(3);
    assert_eq!(state.unit(full).unwrap().organisation().value(), 40);
    assert_eq!(state.unit(short).unwrap().organisation().value(), 40);
    state.advance_one_tick();
    assert_eq!(state.unit(full).unwrap().organisation().value(), 42);
    assert_eq!(state.unit(short).unwrap().organisation().value(), 41);
    assert_eq!(
        [full, short].map(|unit| state.unit_personnel_status(unit).unwrap().actual),
        personnel_before
    );
    assert_eq!(state.validate_personnel(), Ok(()));
}
