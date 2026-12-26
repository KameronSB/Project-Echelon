use super::*;
use crate::{Organisation, Strength};
use ech_core::{Elevation, MicroHexTile, TerrainClass};

fn coordinate(q: i32, r: i32) -> MicroHexCoord {
    MicroHexCoord::new(q, r)
}

fn map(cells: &[(i32, i32, bool)]) -> MicroHexMap {
    let mut map = MicroHexMap::new();
    for &(q, r, traversable) in cells {
        map.insert(MicroHexTile::new(
            coordinate(q, r),
            TerrainClass::Plains,
            Elevation::new(0),
            traversable,
        ))
        .unwrap();
    }
    map
}

fn unit(state: &mut GameState, id: u32, faction: FactionId, at: MicroHexCoord, role: UnitRole) {
    state
        .insert_unit(Unit::new_with_role(
            UnitId::new(id),
            faction,
            format!("supply fixture {id}"),
            at,
            MovementProfile::ProvisionalGround,
            role,
        ))
        .unwrap();
}

fn source(id: u32, faction: FactionId, at: MicroHexCoord, output: u32, range: u32) -> SupplySource {
    SupplySource {
        id: SupplySourceId::new(id),
        faction,
        location: at,
        output_per_cycle: output,
        range_cost: range,
    }
}

fn friendly_line() -> GameState {
    let cells = (-3..=3).map(|q| (q, 0, true)).collect::<Vec<_>>();
    let mut state = GameState::new(map(&cells));
    for q in -3..=3 {
        state
            .set_control(
                coordinate(q, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    state
}

fn enable_line(state: &mut GameState, output: u32) {
    state
        .enable_supply(SupplyConfig::v1(vec![source(
            1,
            FactionId::SideA,
            coordinate(-3, 0),
            output,
            24,
        )]))
        .unwrap();
}

fn country_supply_line(reserve: u64, backed: bool) -> GameState {
    use crate::{CountrySetup, CountryTemplate, PersonnelPools, ScenarioCountry};
    let mut state = friendly_line();
    let side = FactionId::SideA;
    let a = CountryId::legacy(side);
    let b = CountryId::legacy(FactionId::SideB);
    let c = CountryId::new(3);
    for (id, q) in [(1, -3), (2, 0), (3, 3), (4, 3), (5, -3)] {
        unit(&mut state, id, side, coordinate(q, 0), UnitRole::Battalion);
    }
    state
        .enable_supply(SupplyConfig::v1(vec![
            source(1, side, coordinate(-3, 0), 10, 1),
            source(2, side, coordinate(0, 0), 10, 1),
            source(3, side, coordinate(3, 0), 10, 1),
        ]))
        .unwrap();
    let mut templates = Vec::new();
    let mut countries = Vec::new();
    for (id, faction, stock, label) in [
        (a, side, reserve, "A"),
        (b, FactionId::SideB, 23, "B"),
        (c, side, 100, "C"),
    ] {
        templates.push(CountryTemplate {
            id,
            name: format!("Prototype {label}"),
            short_label: label.into(),
        });
        countries.push(ScenarioCountry {
            id,
            faction,
            national_supply: stock,
            personnel: PersonnelPools::default(),
            automatic_conversion: false,
            civilian_factories: 1,
            military_factories: 2,
        });
    }
    let setup = CountrySetup {
        version: 1,
        personnel: false,
        national_supply: backed,
        countries,
        side_defaults: vec![(side, a), (FactionId::SideB, b)],
        unit_owners: vec![(UnitId::new(4), c), (UnitId::new(5), c)],
        source_owners: vec![
            (SupplySourceId::new(1), a),
            (SupplySourceId::new(2), a),
            (SupplySourceId::new(3), c),
        ],
    };
    state.install_countries(&templates, &setup).unwrap();
    state
}

#[test]
fn national_supply_allocates_one_opening_balance_across_sources_and_blocks_allied_refill() {
    let mut state = country_supply_line(2, true);
    state.advance_ticks(3);
    let a = CountryId::legacy(FactionId::SideA);
    let c = CountryId::new(3);
    let unspent = state.clone();
    for id in 1..=5 {
        let _ = state.unit_supply_status(UnitId::new(id));
    }
    assert_eq!(state, unspent);
    assert_eq!(state.country(a).unwrap().national_supply, 2);
    state.advance_ticks(1);
    let status = |id| state.unit_supply_status(UnitId::new(id)).unwrap();
    for (id, refill) in [(1, 1), (2, 1), (3, 0), (4, 2), (5, 0)] {
        assert_eq!(status(id).last_refill, refill);
    }
    assert_eq!(status(3).reason, SupplyAccessReason::NoConnection);
    assert_eq!(status(5).reason, SupplyAccessReason::NoConnection);
    assert!(!status(3).national_reserve_exhausted);
    assert!(status(1).national_reserve_exhausted);
    assert_eq!(status(1).reason, SupplyAccessReason::Connected);
    assert_eq!(status(1).stock, 119);
    assert_eq!(state.country(a).unwrap().national_supply, 0);
    assert_eq!(state.country(c).unwrap().national_supply, 98);
    state.advance_ticks(4);
    let remaining = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(
        (
            remaining.stock,
            remaining.last_consumed,
            remaining.last_refill
        ),
        (117, 2, 0)
    );
    assert_eq!(state.country(a).unwrap().delivered_supply, 2);
    assert_eq!(state.country(c).unwrap().delivered_supply, 4);
    // A residual from a same-side but foreign source is invalid on restore.
    let mut forged = state.supply.clone();
    forged
        .rationing_remainders
        .insert((SupplySourceId::new(1), UnitId::new(5)), 1);
    assert!(state.validate_supply_snapshot(&forged).is_err());
}

#[test]
fn national_supply_leaves_unused_output_unspent_and_capture_preserves_owner_and_capacities() {
    let mut state = country_supply_line(100, true);
    let a = CountryId::legacy(FactionId::SideA);
    let b = CountryId::legacy(FactionId::SideB);
    let before_b = state.country(b).unwrap().clone();
    state.advance_ticks(4);
    // Two connected A units each needed 2 of the available 20 throughput.
    assert_eq!(state.country(a).unwrap().national_supply, 96);
    for q in [-3, 0] {
        state
            .set_control(
                coordinate(q, 0),
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
    }
    state.advance_ticks(12);
    assert_eq!(state.country(a).unwrap().national_supply, 96);
    assert_eq!(state.country(a).unwrap().delivered_supply, 4);
    assert_eq!(state.country(b).unwrap(), &before_b);
    assert_eq!(state.source_country(SupplySourceId::new(1)), Some(a));
    let suppressed = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(suppressed.reason, SupplyAccessReason::SourceDisabled);
    assert_eq!(suppressed.last_refill, 0);
}

#[test]
fn national_supply_ownership_also_scopes_connections_under_unbacked_throughput() {
    let mut state = country_supply_line(0, false);
    state.advance_ticks(12);
    let status = |id| state.unit_supply_status(UnitId::new(id)).unwrap();
    assert_eq!(status(1).last_refill, 2);
    assert!(!status(1).national_reserve_exhausted);
    assert_eq!(
        state
            .country(CountryId::legacy(FactionId::SideA))
            .unwrap()
            .delivered_supply,
        0
    );
    assert_eq!(status(5).reason, SupplyAccessReason::NoConnection);
    assert_eq!(status(5).last_refill, 0);
    assert_eq!(
        state.country(CountryId::new(3)).unwrap().national_supply,
        100
    );
}

#[test]
fn sealed_country_setup_rejects_new_unowned_supply_sources() {
    let mut state = friendly_line();
    let a = CountryId::legacy(FactionId::SideA);
    state
        .install_countries(
            &[crate::CountryTemplate {
                id: a,
                name: "A".into(),
                short_label: "A".into(),
            }],
            &crate::CountrySetup {
                version: 1,
                personnel: false,
                national_supply: false,
                countries: vec![crate::ScenarioCountry {
                    id: a,
                    faction: FactionId::SideA,
                    personnel: crate::PersonnelPools::default(),
                    automatic_conversion: false,
                    national_supply: 0,
                    civilian_factories: 0,
                    military_factories: 0,
                }],
                side_defaults: vec![],
                unit_owners: vec![],
                source_owners: vec![],
            },
        )
        .unwrap();
    let original = state.clone();
    assert!(
        state
            .enable_supply(SupplyConfig::v1(vec![source(
                1,
                FactionId::SideA,
                coordinate(0, 0),
                10,
                1
            )]))
            .is_err()
    );
    assert_eq!(state, original);
}

#[test]
fn supply_refill_is_capacity_and_per_cycle_rate_capped_without_load_or_read_credit() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut state, 1000);
    assert_eq!(state.unit_supply_status(UnitId::new(1)).unwrap().stock, 120);
    assert_eq!(
        state.unit_supply_status(UnitId::new(1)).unwrap().reason,
        SupplyAccessReason::Pending
    );
    state.advance_ticks(4);
    let status = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(
        (status.stock, status.last_consumed, status.last_refill),
        (120, 2, 2)
    );
    state.supply.stocks.get_mut(&UnitId::new(1)).unwrap().stock = 50;
    state.advance_ticks(4);
    let status = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(
        (status.stock, status.last_consumed, status.last_refill),
        (56, 2, 8)
    );
    let before = state.clone();
    let work = state.supply_work_diagnostics();
    for _ in 0..100 {
        let _ = state.unit_supply_status(UnitId::new(1));
        let _ = state.supply_sources_status().collect::<Vec<_>>();
    }
    assert_eq!(state, before);
    assert_eq!(state.supply_work_diagnostics(), work);
}

#[test]
fn supply_shortage_rations_current_demand_conserves_allowance_and_rotates_residuals() {
    let mut remainders = BTreeMap::new();
    let source = SupplySourceId::new(1);
    let allocation = ration_supply(
        source,
        3,
        vec![(UnitId::new(1), 8, 2), (UnitId::new(2), 8, 1)],
        &mut remainders,
    );
    assert_eq!(
        allocation.into_iter().collect::<BTreeMap<_, _>>(),
        BTreeMap::from([(UnitId::new(1), 2), (UnitId::new(2), 1)])
    );
    let mut delivered = [0_u32; 3];
    remainders.clear();
    for _ in 0..300 {
        let allocation = ration_supply(
            source,
            1,
            (1..=3).map(|id| (UnitId::new(id), 8, 2)).collect(),
            &mut remainders,
        );
        assert_eq!(allocation.iter().map(|(_, credit)| credit).sum::<u32>(), 1);
        for (id, credit) in allocation {
            delivered[(id.value() - 1) as usize] += credit;
        }
    }
    assert_eq!(delivered, [100, 100, 100]);
    let mut restored = remainders.clone();
    assert_eq!(
        ration_supply(
            source,
            1,
            vec![(UnitId::new(1), 8, 2), (UnitId::new(2), 8, 2)],
            &mut remainders
        ),
        ration_supply(
            source,
            1,
            vec![(UnitId::new(2), 8, 2), (UnitId::new(1), 8, 2)],
            &mut restored
        )
    );
}

#[test]
fn supply_weighted_waterfill_redistributes_capped_claims_and_never_overcredits() {
    for output in 0..=30 {
        let mut remainders = BTreeMap::new();
        let allocation = ration_supply(
            SupplySourceId::new(1),
            output,
            vec![
                (UnitId::new(1), 1, 10),
                (UnitId::new(2), 8, 2),
                (UnitId::new(3), 3, 1),
            ],
            &mut remainders,
        )
        .into_iter()
        .collect::<BTreeMap<_, _>>();
        assert_eq!(allocation.values().sum::<u32>(), output.min(12));
        assert!(allocation[&UnitId::new(1)] <= 1);
        assert!(allocation[&UnitId::new(2)] <= 8);
        assert!(allocation[&UnitId::new(3)] <= 3);
    }
}

#[test]
fn supply_state_conservation_and_hq_own_demand_are_symmetric() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(-2, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        2,
        FactionId::SideA,
        coordinate(-1, 0),
        UnitRole::Headquarters,
    );
    state
        .set_control(
            coordinate(2, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state
        .set_control(
            coordinate(3, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    unit(
        &mut state,
        3,
        FactionId::SideB,
        coordinate(2, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        4,
        FactionId::SideB,
        coordinate(3, 0),
        UnitRole::Headquarters,
    );
    state
        .enable_supply(SupplyConfig::v1(vec![
            source(1, FactionId::SideA, coordinate(-3, 0), 3, 24),
            source(2, FactionId::SideB, coordinate(3, 0), 3, 24),
        ]))
        .unwrap();
    for stock in state.supply.stocks.values_mut() {
        stock.stock -= 20;
    }
    let initial: u64 = state
        .supply
        .stocks
        .values()
        .map(|stock| u64::from(stock.stock))
        .sum();
    state.advance_ticks(40);
    let work = state.supply_work_diagnostics();
    let final_stock: u64 = state
        .supply
        .stocks
        .values()
        .map(|stock| u64::from(stock.stock))
        .sum();
    assert_eq!(initial + work.delivered, final_stock + work.consumed);
    assert_eq!((work.delivered, work.consumed), (60, 60));
    let battalion = state.unit_supply_status(UnitId::new(1)).unwrap();
    let headquarters = state.unit_supply_status(UnitId::new(2)).unwrap();
    assert_eq!((battalion.demand_per_cycle, battalion.last_refill), (2, 2));
    assert_eq!(
        (headquarters.demand_per_cycle, headquarters.last_refill),
        (1, 1)
    );
    assert_eq!(
        battalion.stock,
        state.unit_supply_status(UnitId::new(3)).unwrap().stock
    );
    assert_eq!(
        headquarters.stock,
        state.unit_supply_status(UnitId::new(4)).unwrap().stock
    );
}

#[test]
fn supply_ordinary_enemy_neck_capture_cuts_refill_stock_depletes_and_friendly_recapture_restores() {
    let mut cells = (-3..=3).map(|q| (q, 0, true)).collect::<Vec<_>>();
    cells.push((0, 1, true));
    let mut state = GameState::new(map(&cells));
    for q in -3..=3 {
        state
            .set_control(
                coordinate(q, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    state
        .set_control(
            coordinate(0, 1),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(3, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        2,
        FactionId::SideB,
        coordinate(0, 1),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        3,
        FactionId::SideA,
        coordinate(-1, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut state, 1000);
    assert!(state.occupants_at(coordinate(0, 0)).is_empty());
    let travel = state
        .adjacent_travel_cost(UnitId::new(2), coordinate(0, 1), coordinate(0, 0))
        .unwrap();
    assert_eq!(travel.total.value(), 14);
    let admitted = state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(2),
        destination: coordinate(0, 0),
    });
    assert!(
        matches!(admitted, CommandResult::MovementPlanReplaced { .. }),
        "{admitted:?}"
    );
    // Entering beside the rear A Battalion retains the ordinary contact-friction
    // countdown. Wait for its legal arrival rather than assuming a Plains leg.
    state.advance_ticks(20);
    assert_eq!(
        state.unit(UnitId::new(2)).unwrap().position(),
        coordinate(0, 0)
    );
    assert_eq!(
        state.control_at(coordinate(0, 0)),
        Some(TerritorialControl::Controlled(FactionId::SideB))
    );
    let cut = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(
        (cut.reason, cut.last_refill, cut.stock),
        (SupplyAccessReason::NoConnection, 0, 116)
    );
    state.advance_ticks(236);
    let depleted = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(
        (
            depleted.stock,
            depleted.attack_basis_points,
            depleted.recovery_basis_points
        ),
        (0, 5000, 5000)
    );
    assert_eq!(state.unit(UnitId::new(1)).unwrap().strength().value(), 100);
    assert!(state.unit(UnitId::new(1)).unwrap().may_manoeuvre());
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(2),
        destination: coordinate(0, 1),
    });
    state.advance_ticks(20);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(3),
        destination: coordinate(0, 0),
    });
    state.advance_ticks(20);
    let restored = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!(restored.reason, SupplyAccessReason::Connected);
    assert!(restored.stock > 0 && restored.stock < restored.capacity);
    assert!(restored.last_refill <= 8);
}

#[test]
fn supply_sources_disable_on_capture_or_contest_and_never_produce_for_captor() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        2,
        FactionId::SideB,
        coordinate(-2, 0),
        UnitRole::Battalion,
    );
    state
        .set_control(
            coordinate(-2, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    enable_line(&mut state, 1000);
    state.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(2),
        destination: coordinate(-3, 0),
    });
    state.advance_ticks(8);
    let disabled = state.supply_sources_status().next().unwrap();
    assert!(!disabled.active);
    assert_eq!(disabled.reason, SupplyAccessReason::SourceDisabled);
    assert_eq!(
        state
            .unit_supply_status(UnitId::new(1))
            .unwrap()
            .last_refill,
        0
    );
    assert_eq!(
        state
            .unit_supply_status(UnitId::new(2))
            .unwrap()
            .last_refill,
        0
    );
    // A fresh combat target is immediately unsafe before the next diagnostic read.
    let mut contested = friendly_line();
    unit(
        &mut contested,
        1,
        FactionId::SideA,
        coordinate(-3, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut contested,
        2,
        FactionId::SideB,
        coordinate(-2, 0),
        UnitRole::Battalion,
    );
    contested
        .set_control(
            coordinate(-2, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    enable_line(&mut contested, 1000);
    contested.advance_ticks(1);
    contested.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(2)],
        target: coordinate(-3, 0),
    });
    assert_eq!(
        contested.unit_supply_status(UnitId::new(1)).unwrap().reason,
        SupplyAccessReason::Pending
    );
    contested.advance_ticks(3);
    assert!(!contested.supply_sources_status().next().unwrap().active);
    assert_eq!(
        contested
            .unit_supply_status(UnitId::new(1))
            .unwrap()
            .last_refill,
        0
    );
}

#[test]
fn supply_freight_uses_canonical_river_weights_and_can_take_a_legal_detour() {
    let a = coordinate(0, 0);
    let b = coordinate(1, 0);
    let detour = coordinate(0, 1);
    let map = map(&[(0, 0, true), (1, 0, true), (0, 1, true), (2, 0, false)]);
    let river = crate::RiverCrossings::test_environment(&map, &[([a, b], 3)]);
    let mut state = GameState::new(map);
    state.set_river_crossings(river).unwrap();
    for cell in [a, b, detour, coordinate(2, 0)] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    unit(&mut state, 1, FactionId::SideA, b, UnitRole::Battalion);
    state
        .enable_supply(SupplyConfig::v1(vec![source(
            1,
            FactionId::SideA,
            a,
            10,
            2,
        )]))
        .unwrap();
    state.advance_ticks(4);
    assert_eq!(
        state.supply.cache.fields[&SupplySourceId::new(1)].costs[&b],
        2
    );
    assert!(
        !state.supply.cache.fields[&SupplySourceId::new(1)]
            .costs
            .contains_key(&coordinate(2, 0))
    );
    state
        .set_control(detour, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    assert_eq!(
        state.unit_supply_status(UnitId::new(1)).unwrap().reason,
        SupplyAccessReason::Pending
    );
    state.advance_ticks(4);
    assert_eq!(
        state.unit_supply_status(UnitId::new(1)).unwrap().reason,
        SupplyAccessReason::NoConnection
    );
    assert_eq!(
        state
            .unit_supply_status(UnitId::new(1))
            .unwrap()
            .last_refill,
        0
    );
    // This class3 tactical crossing remains +12 ticks, independent of supply +8.
    assert_eq!(state.river_crossings.crossing_extra_ticks(a, b).value(), 12);
}

#[test]
fn supply_freight_terrain_weights_are_explicit_and_do_not_inherit_elevation_or_contact_ticks() {
    let mut terrain = MicroHexMap::new();
    for (q, class, height) in [
        (-3, TerrainClass::Plains, 0),
        (-2, TerrainClass::Hills, 99_999),
        (-1, TerrainClass::Mountains, -99_999),
        (0, TerrainClass::Plains, 0),
    ] {
        terrain
            .insert(MicroHexTile::new(
                coordinate(q, 0),
                class,
                Elevation::new(height),
                true,
            ))
            .unwrap();
    }
    let mut state = GameState::new(terrain);
    for q in -3..=0 {
        state
            .set_control(
                coordinate(q, 0),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
    }
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    state
        .enable_supply(SupplyConfig::v1(vec![source(
            1,
            FactionId::SideA,
            coordinate(-3, 0),
            10,
            7,
        )]))
        .unwrap();
    state.advance_ticks(4);
    assert_eq!(
        state.supply.cache.fields[&SupplySourceId::new(1)].costs[&coordinate(-2, 0)],
        2
    );
    assert_eq!(
        state.supply.cache.fields[&SupplySourceId::new(1)].costs[&coordinate(-1, 0)],
        6
    );
    assert_eq!(
        state.supply.cache.fields[&SupplySourceId::new(1)].costs[&coordinate(0, 0)],
        7
    );
}

#[test]
fn supply_unknown_river_has_no_inferred_weight_and_hostile_water_never_shortcuts() {
    let a = coordinate(0, 0);
    let b = coordinate(1, 0);
    let map = map(&[(0, 0, true), (1, 0, true)]);
    let river = crate::RiverCrossings::test_environment(&map, &[([a, b], 0)]);
    let mut state = GameState::new(map);
    state.set_river_crossings(river).unwrap();
    for cell in [a, b] {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
    }
    unit(&mut state, 1, FactionId::SideA, b, UnitRole::Battalion);
    state
        .enable_supply(SupplyConfig::v1(vec![source(
            1,
            FactionId::SideA,
            a,
            10,
            1,
        )]))
        .unwrap();
    state.advance_ticks(4);
    assert_eq!(
        state.supply.cache.fields[&SupplySourceId::new(1)].costs[&b],
        1
    );
}

#[test]
fn supply_budget_is_bounded_whole_field_fails_closed_and_friendly_moves_reuse_fields() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    let mut config = SupplyConfig::v1(vec![source(
        1,
        FactionId::SideA,
        coordinate(-3, 0),
        1000,
        24,
    )]);
    config.field_node_budget = 2;
    state.enable_supply(config).unwrap();
    state.advance_ticks(4);
    assert_eq!(state.supply_work_diagnostics().visited_nodes, 2);
    assert_eq!(state.supply_work_diagnostics().budget_limited_sources, 1);
    assert!(
        state.supply.cache.fields[&SupplySourceId::new(1)]
            .costs
            .is_empty()
    );
    assert_eq!(
        state.unit_supply_status(UnitId::new(1)).unwrap().reason,
        SupplyAccessReason::FieldBudgetExceeded
    );
    assert_eq!(
        state
            .unit_supply_status(UnitId::new(1))
            .unwrap()
            .last_refill,
        0
    );
    let mut normal = friendly_line();
    unit(
        &mut normal,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut normal, 1000);
    normal.advance_ticks(1);
    let fields = normal.supply_work_diagnostics().field_rebuilds;
    normal.apply_command(&GameCommand::ReplaceMovementPlan {
        unit_id: UnitId::new(1),
        destination: coordinate(2, 0),
    });
    normal.advance_ticks(12);
    assert_eq!(
        normal.unit(UnitId::new(1)).unwrap().position(),
        coordinate(2, 0)
    );
    assert_eq!(normal.supply_work_diagnostics().field_rebuilds, fields);
    assert_eq!(
        normal.supply_work_diagnostics().obstruction_cells_checked,
        1
    );
}

#[test]
fn supply_pulses_report_stock_without_reducing_unchanged_physical_summaries() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut game = crate::build_provisional_scenario(map).unwrap();
    let id = UnitId::new(1002);
    let unit = game.unit(id).unwrap();
    let emitter = source(1, unit.faction(), unit.position(), 1, 1);
    game.enable_supply(SupplyConfig::v1(vec![emitter])).unwrap();
    game.advance_ticks(3);
    for _ in 0..50 {
        let before = game.work_diagnostics();
        let changed = game.advance_one_tick_detailed();
        assert!(changed.changed_units().contains(&id));
        assert_eq!(
            game.work_diagnostics().since(before).command_summary_units,
            0
        );
        let incremental = game.command.summaries.clone();
        game.command.dirty.extend(incremental.keys().copied());
        game.refresh_operational_summaries();
        assert_eq!(incremental, game.command.summaries);
        game.advance_ticks(3);
    }
}

#[test]
fn friendly_supply_moves_keep_pending_reads_and_cold_rebuilds_equivalent() {
    let mut game = country_supply_line(1_000, true);
    game.advance_one_tick();
    let first = UnitId::new(1);
    let allied = UnitId::new(5);
    let start = game.supply_work_diagnostics().obstruction_cells_checked;
    for (from, to) in [(-3, -2), (-2, -1), (-1, 0)] {
        game.enter_unit_coordinate(
            first,
            coordinate(from, 0),
            coordinate(to, 0),
            UnitEntryCause::OrdinaryMovement,
        )
        .unwrap();
        assert_eq!(
            game.unit_supply_status(first).unwrap().reason,
            SupplyAccessReason::Pending
        );
    }
    let mut cold = game.clone();
    cold.supply.cache = Default::default();
    for _ in 0..8 {
        assert_eq!(
            game.advance_one_tick_detailed(),
            cold.advance_one_tick_detailed()
        );
        assert_eq!(game, cold);
        for id in [first, allied] {
            assert_eq!(game.unit_supply_status(id), cold.unit_supply_status(id));
        }
    }
    assert_eq!(
        game.supply_work_diagnostics().obstruction_cells_checked,
        start
    );
    assert_eq!(
        game.unit_supply_status(allied).unwrap().reason,
        SupplyAccessReason::NoConnection
    );
}

#[test]
fn supply_occupancy_proof_breaks_on_insert_and_departure_from_enemy_control() {
    let mut game = friendly_line();
    unit(
        &mut game,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut game, 1000);
    game.advance_one_tick();
    unit(
        &mut game,
        2,
        FactionId::SideB,
        coordinate(-2, 0),
        UnitRole::Battalion,
    );
    let first = UnitId::new(1);
    game.enter_unit_coordinate(
        first,
        coordinate(0, 0),
        coordinate(1, 0),
        UnitEntryCause::OrdinaryMovement,
    )
    .unwrap();
    game.advance_one_tick();
    assert_eq!(
        game.unit_supply_status(first).unwrap().reason,
        SupplyAccessReason::NoConnection
    );
    let before = game.supply_work_diagnostics().obstruction_cells_checked;
    game.enter_unit_coordinate(
        UnitId::new(2),
        coordinate(-2, 0),
        coordinate(-1, 0),
        UnitEntryCause::HeadquartersPositioning,
    )
    .unwrap();
    game.advance_one_tick();
    assert!(game.supply_work_diagnostics().obstruction_cells_checked > before);
    assert!(
        !game
            .supply
            .cache
            .blocked
            .contains(&(FactionId::SideA, coordinate(-2, 0)))
    );
    assert!(
        game.supply
            .cache
            .blocked
            .contains(&(FactionId::SideA, coordinate(-1, 0)))
    );
}

#[test]
fn supply_depletion_derives_shared_attack_and_recovery_without_editing_bases_or_strength() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut state, 1000);
    let base = state.aggregate_unit_combat_value(&[UnitId::new(1)], true);
    for (stock, modifier) in [(30, 10_000), (15, 7500), (0, 5000)] {
        state.supply.stocks.get_mut(&UnitId::new(1)).unwrap().stock = stock;
        let status = state.unit_supply_status(UnitId::new(1)).unwrap();
        assert_eq!(status.attack_basis_points, modifier);
        assert_eq!(
            state.aggregate_unit_combat_value(&[UnitId::new(1)], true),
            apply_supply_modifier(base, modifier)
        );
        assert_eq!(
            state.aggregate_attacker_value(&[UnitId::new(1)], coordinate(1, 0)),
            apply_supply_modifier(base, modifier)
        );
    }
    state
        .units
        .get_mut(&UnitId::new(1))
        .unwrap()
        .set_combat_state_for_test(
            Organisation::new(20),
            Strength::new(70),
            UnitDisposition::Routed,
        );
    state.refresh_recovery_candidate(UnitId::new(1));
    state
        .set_control(
            coordinate(-1, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    state.advance_ticks(4);
    let unit = state.unit(UnitId::new(1)).unwrap();
    assert_eq!(
        (unit.organisation().value(), unit.strength().value()),
        (22, 70)
    );
    assert_eq!(
        unit.combat_profile().attack(),
        crate::CombatProfile::for_id(unit.combat_profile_id()).attack()
    );
}

#[test]
fn supply_estimator_and_both_combat_attack_branches_consume_the_same_derived_power() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        2,
        FactionId::SideB,
        coordinate(1, 0),
        UnitRole::Battalion,
    );
    state
        .set_control(
            coordinate(1, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    enable_line(&mut state, 10);
    for stock in state.supply.stocks.values_mut() {
        stock.stock = 0;
    }
    let target = coordinate(1, 0);
    let estimate = state.estimate_friendly_attack(&[UnitId::new(1)], target);
    let attack = state.aggregate_attacker_value(&[UnitId::new(1)], target);
    assert_eq!(estimate.attack_power, attack);
    let defender_attack = state.aggregate_unit_combat_value(&[UnitId::new(2)], true);
    let defender_defence = state.aggregate_unit_combat_value(&[UnitId::new(2)], false);
    let attacker_defence = state.aggregate_unit_combat_value(&[UnitId::new(1)], false);
    let (defender_org, defender_strength) =
        crate::combat::loss_budget(attack, defender_defence, state.combat_rules);
    let (attacker_org, attacker_strength) =
        crate::combat::loss_budget(defender_attack, attacker_defence, state.combat_rules);
    state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![UnitId::new(1)],
        target,
    });
    state.advance_ticks(4);
    assert_eq!(
        u32::from(state.unit(UnitId::new(2)).unwrap().organisation().value()),
        100 - defender_org
    );
    assert_eq!(
        u32::from(state.unit(UnitId::new(2)).unwrap().strength().value()),
        100 - defender_strength
    );
    assert_eq!(
        u32::from(state.unit(UnitId::new(1)).unwrap().organisation().value()),
        100 - attacker_org
    );
    assert_eq!(
        u32::from(state.unit(UnitId::new(1)).unwrap().strength().value()),
        100 - attacker_strength
    );
}

#[test]
fn supply_runtime_corps_hq_starts_empty_and_membership_never_clones_existing_stock() {
    let mut state = crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    let source_cell = state.unit(UnitId::new(1010)).unwrap().position();
    state
        .enable_supply(SupplyConfig::v1(vec![source(
            1,
            FactionId::SideA,
            source_cell,
            1000,
            24,
        )]))
        .unwrap();
    let stocks = state.supply.stocks.clone();
    let result = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
    });
    let CommandResult::CorpsCreation(crate::CorpsCreationResult::Created {
        headquarters_unit,
        corps_id,
        ..
    }) = result
    else {
        panic!("runtime corps must be legal: {result:?}");
    };
    assert_eq!(state.supply.stocks.len(), stocks.len() + 1);
    assert_eq!(
        state.unit_supply_status(headquarters_unit).unwrap().stock,
        0
    );
    for (id, stock) in stocks {
        assert_eq!(state.supply.stocks[&id], stock);
    }
    let division = state
        .formation_supply_summary(FormationId::new(110))
        .unwrap();
    assert_eq!((division.units, division.demand_per_cycle), (10, 19));
    let corps = state.formation_supply_summary(corps_id).unwrap();
    assert_eq!((corps.units, corps.demand_per_cycle), (15, 27));
}

#[test]
fn supply_attachment_expiry_and_ad_hoc_command_host_preserve_stock_and_demand_once() {
    let mut state = crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    let at = state.unit(UnitId::new(1010)).unwrap().position();
    state
        .enable_supply(SupplyConfig::v1(vec![source(
            1,
            FactionId::SideA,
            at,
            1000,
            24,
        )]))
        .unwrap();
    let mut definition = state.oob.definition().clone();
    definition.formations.push(
        FormationRecord::new(
            FormationId::new(50000),
            crate::FormationKind::AdHocGroup,
            FactionId::SideA,
            "test ad hoc",
            None,
            8,
            None,
            None,
            true,
        )
        .with_capabilities(crate::FormationCapabilities::INDEPENDENTLY_COMMANDABLE)
        .with_command_host(FormationId::new(110)),
    );
    definition
        .operational_assignments
        .push(crate::OperationalAssignment {
            assignment_id: 99,
            assignee: FormationId::new(10010),
            operational_parent: FormationId::new(50000),
            effective_tick: SimTick::ZERO,
            expiry_tick: Some(SimTick::new(3)),
            sequence: 99,
        });
    let before = state.supply.stocks.clone();
    state.install_order_of_battle(definition).unwrap();
    assert_eq!(state.supply.stocks, before);
    let summary = state
        .formation_supply_summary(FormationId::new(50000))
        .unwrap();
    assert_eq!((summary.units, summary.demand_per_cycle), (1, 2));
    state.advance_ticks(4);
    assert_eq!(
        state
            .formation_supply_summary(FormationId::new(50000))
            .unwrap()
            .units,
        0
    );
    assert_eq!(state.supply.stocks.len(), before.len());
    assert_eq!(
        state
            .unit_supply_status(UnitId::new(1010))
            .unwrap()
            .last_consumed,
        2
    );
}

#[test]
fn supply_partition_restart_and_restored_cold_fields_are_authoritatively_equivalent() {
    let mut first = friendly_line();
    unit(
        &mut first,
        1,
        FactionId::SideA,
        coordinate(3, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut first, 1);
    first.advance_ticks(13);
    first
        .set_control(
            coordinate(0, 0),
            TerritorialControl::Controlled(FactionId::SideB),
        )
        .unwrap();
    first.advance_ticks(11);
    let retained = first.supply.clone();
    let mut cold = first.clone();
    cold.restore_supply(retained).unwrap();
    let mut partitioned = first.clone();
    for _ in 0..80 {
        assert_eq!(
            first.advance_one_tick_detailed(),
            cold.advance_one_tick_detailed()
        );
        assert_eq!(first, cold);
    }
    partitioned.advance_ticks(80);
    assert_eq!(first, partitioned);
    let mut restart = friendly_line();
    unit(
        &mut restart,
        1,
        FactionId::SideA,
        coordinate(3, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut restart, 1);
    assert_eq!(
        restart.unit_supply_status(UnitId::new(1)).unwrap().stock,
        120
    );
    assert_eq!(restart.supply.cycle, 0);
    assert_eq!(restart.supply.next_cycle_tick, 4);
}

#[test]
fn supply_host_validation_rejects_forged_policy_stock_cadence_and_faction_residuals() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut state, 10);
    state.advance_ticks(4);
    assert!(state.validate_supply_snapshot(&state.supply).is_ok());
    let mut bad = state.supply.clone();
    bad.stocks.get_mut(&UnitId::new(1)).unwrap().stock = 121;
    assert!(state.validate_supply_snapshot(&bad).is_err());
    let mut bad = state.supply.clone();
    bad.next_cycle_tick = 4;
    assert!(state.validate_supply_snapshot(&bad).is_err());
    let mut bad = state.supply.clone();
    bad.config.as_mut().unwrap().version = 2;
    assert!(state.validate_supply_snapshot(&bad).is_err());
    let mut bad = state.supply.clone();
    bad.config.as_mut().unwrap().sources[0].faction = FactionId::SideB;
    bad.rationing_remainders
        .insert((SupplySourceId::new(1), UnitId::new(1)), 1);
    assert!(state.validate_supply_snapshot(&bad).is_err());
    assert!(
        state
            .enable_supply(crate::northern_italy_supply_config())
            .is_err()
    );
}

#[test]
fn supply_defeated_offmap_units_retain_stock_and_residual_but_have_zero_demand_and_refill() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    unit(
        &mut state,
        2,
        FactionId::SideA,
        coordinate(1, 0),
        UnitRole::Battalion,
    );
    enable_line(&mut state, 1);
    state.advance_ticks(4);
    let id = UnitId::new(1);
    let stock = state.unit_supply_status(id).unwrap().stock;
    let key = (SupplySourceId::new(1), id);
    let remainder = state.supply.rationing_remainders[&key];
    // Exercise the existing authoritative terminal-disposition cleanup boundary.
    state.defeat_unit(id);
    assert!(!state.occupants_at(coordinate(0, 0)).contains(&id));
    state.advance_ticks(12);
    let status = state.unit_supply_status(id).unwrap();
    assert_eq!(status.reason, SupplyAccessReason::OffMap);
    assert_eq!(
        (
            status.stock,
            status.demand_per_cycle,
            status.last_consumed,
            status.last_refill
        ),
        (stock, 0, 0, 0)
    );
    assert_eq!(state.supply.rationing_remainders[&key], remainder);
    assert_eq!(state.supply.stocks.len(), 2);
    assert_eq!(
        state.unit(id).unwrap().disposition(),
        UnitDisposition::Defeated
    );
    assert!(state.validate_supply_snapshot(&state.supply).is_ok());
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
}

#[test]
fn supply_off_has_no_timer_no_fields_no_supply_unit_iteration() {
    let mut state = friendly_line();
    unit(
        &mut state,
        1,
        FactionId::SideA,
        coordinate(0, 0),
        UnitRole::Battalion,
    );
    let before = state.supply.clone();
    state.advance_ticks(100);
    assert_eq!(state.supply, before);
    assert_eq!(
        state.supply_work_diagnostics(),
        SupplyWorkDiagnostics::default()
    );
    assert!(state.unit_supply_status(UnitId::new(1)).is_none());
}

#[test]
fn production_respects_isolation_and_credits_before_rationing() {
    let a = CountryId::legacy(FactionId::SideA);
    let mut state = country_supply_line(0, true);
    state.initialise_production(crate::FREE_PLAY_SUPPLY_RATE);
    state.advance_ticks(4);
    let report = state.production_report(a).unwrap();
    assert_eq!((report.total_produced, report.recent.delivered), (50, 4));
    assert_eq!(state.country(a).unwrap().national_supply, 46);
    for q in [-3, 0] {
        state
            .set_control(
                coordinate(q, 0),
                TerritorialControl::Controlled(FactionId::SideB),
            )
            .unwrap();
    }
    state.advance_ticks(96);
    let isolated = state.unit_supply_status(UnitId::new(1)).unwrap();
    assert_eq!((isolated.last_refill, isolated.stock), (0, 72));
    assert_eq!(state.country(a).unwrap().national_supply, 1246);
    assert_eq!(state.production_report(a).unwrap().recent.delivered, 0);
    state.validate_countries().unwrap();

    let mut scarce = country_supply_line(0, true);
    scarce.initialise_production(24);
    scarce.advance_ticks(4);
    assert_eq!(scarce.country(a).unwrap().national_supply, 0);
    assert_eq!(
        scarce.production_report(a).unwrap().recent,
        crate::SupplyFlow {
            produced: 2,
            delivered: 2
        }
    );
}

#[test]
fn production_saturates_lifetime_funding_without_wrapping() {
    let mut state = country_supply_line(u64::MAX - 1, true);
    state.initialise_production(crate::FREE_PLAY_SUPPLY_RATE);
    state.advance_ticks(8);
    let a = CountryId::legacy(FactionId::SideA);
    assert_eq!(state.production_report(a).unwrap().total_produced, 1);
    assert_eq!(state.country(a).unwrap().national_supply, u64::MAX - 8);
    state.validate_countries().unwrap();
}
