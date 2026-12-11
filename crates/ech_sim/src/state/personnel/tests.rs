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
        state.admit_personnel_conversion(
            CountryId::legacy(FactionId::SideA),
            PersonnelCategory::Officer,
            11
        ),
        PersonnelCommandResult::Rejected(PersonnelCommandFailure::InsufficientRaw {
            available: 10
        })
    );
    assert_eq!(state, before);
    assert_eq!(
        state.admit_personnel_conversion(
            CountryId::legacy(FactionId::SideA),
            PersonnelCategory::Officer,
            10
        ),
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
    state.admit_automatic_personnel_conversion(CountryId::legacy(FactionId::SideA), false);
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
    state.admit_unit_replacements(CountryId::legacy(FactionId::SideA), UnitId::new(1), false);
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
    state
        .personnel
        .countries
        .get_mut(&CountryId::legacy(FactionId::SideA))
        .unwrap()
        .reserves
        .raw = 1;
    for tick in 0..36 {
        if tick > 0 {
            state
                .personnel
                .countries
                .get_mut(&CountryId::legacy(FactionId::SideA))
                .unwrap()
                .reserves
                .raw += 1;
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
        state.admit_personnel_conversion(
            CountryId::legacy(FactionId::SideA),
            PersonnelCategory::Officer,
            1
        ),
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
        state.admit_unit_replacements(CountryId::legacy(FactionId::SideA), unit, false);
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

/// Three national owners, including two partners on the same tactical side.
fn shared_side_country_setup() -> (GameState, Vec<crate::CountryTemplate>, crate::CountrySetup) {
    use crate::{CountrySetup, CountryTemplate, ScenarioCountry};
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let state = crate::build_provisional_scenario(map).unwrap();
    let a = FactionId::SideA;
    let b = FactionId::SideB;
    let countries =
        [(1, a, 0), (2, b, 30), (3, a, 4)].map(|(id, faction, regular)| ScenarioCountry {
            id: CountryId::new(id),
            faction,
            personnel: PersonnelPools::new(3, regular, 0, 0),
            automatic_conversion: false,
            national_supply: 0,
            civilian_factories: 0,
            military_factories: 0,
        });
    let templates: Vec<_> = countries
        .iter()
        .map(|c| CountryTemplate {
            id: c.id,
            name: format!("Country {}", c.id.value()),
            short_label: format!("C{}", c.id.value()),
        })
        .collect();
    let allies = [110, 130].map(|id| {
        state
            .oob()
            .formation(FormationId::new(id))
            .unwrap()
            .hq_unit()
            .unwrap()
    });
    let mut unit_owners = vec![(UnitId::new(1002), CountryId::new(3))];
    unit_owners.extend(allies.map(|hq| (hq, CountryId::new(3))));
    let setup = CountrySetup {
        version: 1,
        personnel: true,
        national_supply: false,
        countries: countries.to_vec(),
        side_defaults: vec![(a, CountryId::new(1)), (b, CountryId::new(2))],
        unit_owners,
        source_owners: vec![],
    };
    (state, templates, setup)
}

fn shared_side_country_fixture() -> GameState {
    let (mut state, templates, setup) = shared_side_country_setup();
    state.install_countries(&templates, &setup).unwrap();
    state
}

#[test]
fn shared_side_resource_commands_require_a_national_actor_and_debit_only_its_ledger() {
    let mut state = shared_side_country_fixture();
    let a = CountryId::new(1);
    let b = CountryId::new(2);
    let ally = CountryId::new(3);
    let side = FactionId::SideA;
    let cmd = GameCommand::ConvertPersonnel {
        issuing_faction: side,
        category: PersonnelCategory::Officer,
        quantity: 2,
    };
    let before = state.clone();
    assert!(state.apply_faction_command(side, &cmd).is_err());
    assert_eq!(
        state.apply_command(&cmd),
        CommandResult::Personnel(PersonnelCommandResult::Rejected(
            PersonnelCommandFailure::CountryAuthorityRequired
        ))
    );
    assert!(state.apply_country_command(b, &cmd).is_err());
    assert!(
        state
            .apply_country_command(CountryId::new(999), &cmd)
            .is_err()
    );
    assert!(
        state
            .apply_country_command(
                a,
                &GameCommand::SetUnitReplacementsEnabled {
                    issuing_faction: side,
                    unit_id: UnitId::new(1002),
                    enabled: false
                }
            )
            .is_err()
    );
    assert_eq!(state, before);
    assert_eq!(
        state.apply_country_command(ally, &cmd),
        Ok(CommandResult::Personnel(
            PersonnelCommandResult::Converted {
                category: PersonnelCategory::Officer,
                quantity: 2
            }
        ))
    );
    assert_eq!(
        state.country_personnel_pools(ally),
        Some(PersonnelPools::new(1, 4, 0, 2))
    );
    assert_eq!(
        state.country_personnel_pools(a),
        before.country_personnel_pools(a)
    );
    assert_eq!(
        state.country_personnel_pools(b),
        before.country_personnel_pools(b)
    );
    let after = state.clone();
    assert!(matches!(
        state.apply_country_command(ally, &cmd),
        Ok(CommandResult::Personnel(PersonnelCommandResult::Rejected(
            PersonnelCommandFailure::InsufficientRaw { available: 1 }
        )))
    ));
    assert_eq!(state, after);
    state.validate_personnel().unwrap();
}

#[test]
fn shared_side_replacements_casualties_and_summaries_follow_physical_owner() {
    let mut state = shared_side_country_fixture();
    let first = UnitId::new(1001);
    let second = UnitId::new(1002);
    let a = CountryId::new(1);
    let ally = CountryId::new(3);
    for id in [first, second] {
        state
            .set_initial_unit_personnel(id, PersonnelCounts::new(700, 80, 20))
            .unwrap();
        let pos = state.unit(id).unwrap().position();
        state
            .set_control(pos, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    let first_summary = state.country_personnel_summary(a);
    let second_summary = state.country_personnel_summary(ally);
    state.advance_ticks(4);
    assert_eq!(
        state.unit_personnel_status(first).unwrap().actual.regular,
        700
    );
    assert_eq!(
        state.unit_personnel_status(second).unwrap().actual.regular,
        704
    );
    assert_eq!(
        state.unit_personnel_status(second).unwrap().reason,
        ReplacementReason::RegularReserveExhausted
    );
    assert_eq!(state.country_personnel_pools(ally).unwrap().regular, 0);
    assert_eq!(state.country_personnel_summary(a), first_summary);
    assert_eq!(
        state.country_personnel_summary(ally).actual.regular,
        second_summary.actual.regular + 4
    );
    state.apply_loss_budget(&[second], 0, 1);
    assert_eq!(state.country_personnel_losses(a), 100);
    assert_eq!(state.country_personnel_losses(ally), 109);
    assert_eq!(state.country_personnel_losses(CountryId::new(2)), 0);
    state.validate_personnel().unwrap();
}

#[test]
fn allied_runtime_corps_hq_keeps_its_owner_and_draws_only_its_replacements() {
    let mut state = shared_side_country_fixture();
    let ally = CountryId::new(3);
    let a = CountryId::new(1);
    let cmd = GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 130].map(FormationId::new).to_vec(),
    };
    assert!(state.apply_country_command(a, &cmd).is_err());
    let mixed = GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 140].map(FormationId::new).to_vec(),
    };
    assert_eq!(
        state.apply_command(&cmd),
        CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
            CorpsCreationRejection::CountryAuthorityRequired
        ))
    );
    assert!(state.apply_faction_command(FactionId::SideA, &cmd).is_err());
    assert!(state.apply_country_command(ally, &mixed).is_err());
    let before = state.personnel.countries.clone();
    let result = state.apply_country_command(ally, &cmd).unwrap();
    let CommandResult::CorpsCreation(CorpsCreationResult::Created {
        headquarters_unit, ..
    }) = result
    else {
        panic!("expected a Corps: {result:?}")
    };
    assert_eq!(state.unit_country(headquarters_unit), Some(ally));
    assert_eq!(state.unit_country(UnitId::new(1001)), Some(a));
    assert_eq!(
        state
            .unit_personnel_status(headquarters_unit)
            .unwrap()
            .actual
            .total(),
        0
    );
    assert_eq!(state.personnel.countries, before);
    state.advance_ticks(4);
    assert_eq!(
        state
            .unit_personnel_status(headquarters_unit)
            .unwrap()
            .actual
            .total(),
        1
    );
    assert_eq!(state.country_personnel_pools(ally).unwrap().regular, 3);
    assert_eq!(
        state.country_personnel_pools(a).unwrap(),
        before[&a].reserves
    );
    state.validate_personnel().unwrap();
}

#[test]
fn shared_side_and_formation_casualty_rollups_can_exceed_one_country_bound() {
    let mut state = shared_side_country_fixture();
    let first = UnitId::new(1001);
    let second = UnitId::new(1002);
    // Long prior losses in two physically distinct national contingents, both
    // attached to the same Division, with valid per-country conservation.
    let loss = u32::MAX / 2 + 1;
    for id in [first, second] {
        let country = state.unit_country(id).unwrap();
        state.personnel.records.get_mut(&id).unwrap().losses.regular = loss;
        let account = state.personnel.countries.get_mut(&country).unwrap();
        account.initial += u64::from(loss);
        account.losses += u64::from(loss);
    }
    state.refresh_personnel_summary_cache(&[first, second]);
    assert_eq!(
        state
            .country_personnel_summary(CountryId::new(1))
            .losses
            .regular,
        u64::from(loss)
    );
    assert_eq!(
        state
            .country_personnel_summary(CountryId::new(3))
            .losses
            .regular,
        u64::from(loss)
    );
    for summary in [
        state.faction_personnel_summary(FactionId::SideA),
        state.formation_personnel_summary(FormationId::new(110)),
    ] {
        assert_eq!(summary.unwrap().losses.regular, 1u64 << 32);
    }
    state.refresh_personnel_summary_cache(&[second]);
    assert_eq!(
        state
            .faction_personnel_summary(FactionId::SideA)
            .unwrap()
            .losses
            .regular,
        1u64 << 32
    );
    state.validate_personnel().unwrap();
}

#[test]
fn national_supply_without_personnel_still_requires_the_hq_owner_for_corps_and_army() {
    let (mut state, templates, mut setup) = shared_side_country_setup();
    let owner = CountryId::new(3);
    let side = FactionId::SideA;
    let source = crate::SupplySourceId::new(1);
    let location = state.unit(UnitId::new(1002)).unwrap().position();
    state
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: source,
            faction: side,
            location,
            output_per_cycle: 10,
            range_cost: 32,
        }]))
        .unwrap();
    setup.personnel = false;
    setup.national_supply = true;
    setup.source_owners = vec![(source, owner)];
    for country in &mut setup.countries {
        country.personnel = PersonnelPools::default();
        country.national_supply = 100;
    }
    state.install_countries(&templates, &setup).unwrap();
    assert!(!state.personnel_state().enabled());
    let formations = [110, 130].map(FormationId::new).to_vec();
    for (cmd, rejection) in [
        (
            GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: formations.clone(),
            },
            CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
                CorpsCreationRejection::CountryAuthorityRequired,
            )),
        ),
        (
            GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: formations,
            },
            CommandResult::ArmyFormation(crate::ArmyFormationResult::Rejected(
                crate::CommandHierarchyRejection::CountryAuthorityRequired,
            )),
        ),
    ] {
        let mut candidate = state.clone();
        assert_eq!(candidate.apply_command(&cmd), rejection);
        assert!(candidate.apply_faction_command(side, &cmd).is_err());
        assert!(
            candidate
                .apply_country_command(CountryId::new(1), &cmd)
                .is_err()
        );
        assert_eq!(candidate, state);
        let result = candidate.apply_country_command(owner, &cmd).unwrap();
        assert!(
            matches!(
                result,
                CommandResult::CorpsCreation(CorpsCreationResult::Created { .. })
                    | CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { .. })
            ),
            "{result:?}"
        );
        let created: Vec<_> = candidate
            .units()
            .filter(|unit| state.unit(unit.id()).is_none())
            .collect();
        assert!(!created.is_empty());
        assert!(
            created
                .iter()
                .all(|unit| unit.role() == UnitRole::Headquarters
                    && candidate.unit_country(unit.id()) == Some(owner))
        );
    }
}
