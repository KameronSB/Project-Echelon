use super::*;
use crate::session::{Scenario, load_scenario};
use ech_sim::{GameCommand, PersonnelCategory};

fn countries() -> SimulationResource {
    load_scenario(Scenario::NationalResources).unwrap().0
}

fn read(toolbar: &NationalToolbar, kind: ResourceKind) -> &ResourceCounter {
    toolbar.counter(kind).unwrap()
}

#[test]
fn numeric_labels_round_and_group_through_the_full_stockpile_range() {
    for (value, display) in [
        (0, "0"),
        (999, "999"),
        (1_000, "1K"),
        (12_450, "12.5K"),
        (999_949, "999.9K"),
        (999_950, "1M"),
        (u64::MAX, "18.4Qi"),
    ] {
        assert_eq!(compact(value), display);
    }
    assert_eq!(exact(0), "0");
    assert_eq!(exact(1234), "1,234");
    assert_eq!(exact(u64::MAX), "18,446,744,073,709,551,615");
}

#[test]
fn manpower_population_and_establishment_use_physical_staffing_including_hqs() {
    let mut game = countries();
    let mut toolbar = NationalToolbar::default();
    assert!(toolbar.refresh(&game));
    let manpower = read(&toolbar, ResourceKind::Manpower);
    assert_eq!(manpower.value, "49");
    for expected in [
        "Unassigned manpower  49",
        "Raw manpower  40",
        "Regular reserve  8",
        "NCO reserve  1",
        "Officer reserve  0",
        "Deployed personnel  30,050",
        "Recorded personnel losses  900",
    ] {
        assert!(manpower.tooltip.contains(expected), "{}", manpower.tooltip);
    }
    let owner = game.controlled_country();
    let state = game.state();
    let total_staff: u64 = state
        .units()
        .filter(|u| state.unit_country(u.id()) == Some(owner))
        .map(|u| state.unit_personnel_status(u.id()).unwrap().actual.total())
        .sum();
    let named = state
        .command_personnel_state()
        .officers()
        .filter(|o| state.unit_country(o.container) == Some(owner))
        .count();
    assert!(named > 0);
    let hq_staff: u64 = state
        .units()
        .filter(|u| {
            u.role() == ech_sim::UnitRole::Headquarters && state.unit_country(u.id()) == Some(owner)
        })
        .map(|u| state.unit_personnel_status(u.id()).unwrap().actual.total())
        .sum();
    assert!(hq_staff > 0);
    let deployed = read(&toolbar, ResourceKind::Deployed);
    assert_eq!(deployed.value, compact(total_staff));
    assert!(
        deployed
            .tooltip
            .contains(&format!("Deployed personnel  {}", exact(total_staff)))
    );
    for expected in [
        "Regulars  26,760",
        "NCOs  2,632",
        "Officers  658",
        "Authorised establishment  30,950",
        "Vacancies  720 regulars · 144 NCOs · 36 officers",
    ] {
        assert!(deployed.tooltip.contains(expected), "{}", deployed.tooltip);
    }
    assert!(!toolbar.refresh(&game));
    let result = game
        .apply_player_command(&GameCommand::ConvertPersonnel {
            issuing_faction: FactionId::SideA,
            category: PersonnelCategory::Officer,
            quantity: 10,
        })
        .unwrap();
    assert!(matches!(
        result,
        ech_sim::CommandResult::Personnel(ech_sim::PersonnelCommandResult::Converted { .. })
    ));
    assert!(toolbar.refresh(&game));
    let manpower = read(&toolbar, ResourceKind::Manpower);
    assert_eq!(manpower.value, "49");
    assert!(manpower.tooltip.contains("Officer reserve  10"));
    assert!(manpower.tooltip.contains("Raw manpower  30"));
}

#[test]
fn national_distributions_and_capacity_are_exact_and_switch_with_control() {
    let mut game = countries();
    let mut toolbar = NationalToolbar::default();
    toolbar.refresh(&game);
    assert_eq!(read(&toolbar, ResourceKind::Country).value, "Country A");
    assert_eq!(read(&toolbar, ResourceKind::Supply).value, "24");
    assert!(
        read(&toolbar, ResourceKind::Supply)
            .tooltip
            .contains("after the next supply cycle")
    );
    assert_eq!(read(&toolbar, ResourceKind::Civilian).value, "3");
    assert_eq!(read(&toolbar, ResourceKind::Military).value, "2");
    assert!(
        read(&toolbar, ResourceKind::Military)
            .tooltip
            .contains("Capacity is inactive")
    );
    for _ in 0..4 {
        game.advance_one_tick();
    }
    toolbar.refresh(&game);
    let supply = read(&toolbar, ResourceKind::Supply);
    assert_eq!(supply.value, "0");
    assert_eq!(supply.status, Some("Exhausted"));
    assert!(supply.tooltip.contains("Distributed last supply cycle  24"));
    for _ in 0..8 {
        game.advance_one_tick();
    }
    toolbar.refresh(&game);
    let supply = read(&toolbar, ResourceKind::Supply);
    assert!(
        supply.tooltip.contains("last 2 supply cycles  0"),
        "{}",
        supply.tooltip
    );
    assert!(supply.tooltip.contains("since scenario start  24"));
    assert!(
        game.state()
            .unit_supply_status(ech_sim::PERSONNEL_COMMAND_ISOLATED)
            .unwrap()
            .stock
            > 0
    );
    let authority = game.state().clone();
    game.set_player_faction(FactionId::SideB);
    assert!(toolbar.refresh(&game));
    assert_eq!(read(&toolbar, ResourceKind::Country).value, "Country B");
    assert_eq!(read(&toolbar, ResourceKind::Civilian).value, "5");
    assert_eq!(read(&toolbar, ResourceKind::Military).value, "1");
    assert!(
        read(&toolbar, ResourceKind::Supply)
            .tooltip
            .contains("after the next supply cycle")
    );
    assert_eq!(game.state(), &authority);
    assert!(toolbar.refresh(&SimulationResource::new(authority)));
    assert!(
        ResourceKind::ALL
            .iter()
            .all(|kind| toolbar.counter(*kind).is_none())
    );
}

#[test]
fn restore_rebuilds_the_country_counters_without_replaying_deliveries() {
    let mut game = countries();
    let mut first = NationalToolbar::default();
    first.refresh(&game);
    for _ in 0..4 {
        game.advance_one_tick();
    }
    first.refresh(&game);
    let state = game.state();
    let restored = ech_sim::FrozenSimulation::capture(state)
        .unwrap()
        .restore_with_supply_environment(
            state.map().clone(),
            Default::default(),
            ech_sim::national_resources_supply_config(),
        )
        .unwrap();
    let loaded = SimulationResource::for_player(restored, FactionId::SideA);
    let mut second = NationalToolbar::default();
    assert!(second.refresh(&loaded));
    assert_eq!(loaded.state(), state);
    for kind in ResourceKind::ALL {
        assert_eq!(read(&first, kind).value, read(&second, kind).value);
        assert_eq!(kind.destination(), HudDetails::Personnel);
    }
    let restored_supply = read(&second, ResourceKind::Supply);
    assert!(restored_supply.tooltip.contains("since scenario start  24"));
    assert!(
        restored_supply
            .tooltip
            .contains("after the next supply cycle")
    );
    assert!(!second.refresh(&loaded));
}

#[test]
fn legacy_sessions_show_disabled_accounting_and_the_existing_country_identity() {
    let game = SimulationResource::provisional();
    let mut toolbar = NationalToolbar::default();
    toolbar.refresh(&game);
    assert_eq!(toolbar.faction(), Some(FactionId::SideA));
    for kind in [
        ResourceKind::Manpower,
        ResourceKind::Deployed,
        ResourceKind::Supply,
    ] {
        let counter = read(&toolbar, kind);
        assert_eq!(counter.status, Some("Inactive"));
        assert!(counter.tooltip.contains("disabled"));
    }
}

#[test]
#[ignore = "requires the Northern Italy V3 package"]
fn free_play_national_toolbar_shows_funded_opening_roster_and_actual_hourly_distribution() {
    let (mut game, _) = load_scenario(Scenario::ItalyFreePlay).unwrap();
    let mut toolbar = NationalToolbar::default();
    for side in [FactionId::SideA, FactionId::SideB] {
        game.set_player_faction(side);
        toolbar.refresh(&game);
        for (kind, value) in [
            (ResourceKind::Manpower, "6.7K"),
            (ResourceKind::Deployed, "30.9K"),
            (ResourceKind::Supply, "32K"),
            (ResourceKind::Civilian, "6"),
            (ResourceKind::Military, "4"),
        ] {
            assert_eq!(read(&toolbar, kind).value, value);
        }
        assert!(
            read(&toolbar, ResourceKind::Deployed)
                .tooltip
                .contains("30,850")
        );
    }
    for _ in 0..4 {
        game.advance_one_tick();
    }
    toolbar.refresh(&game);
    assert!(
        read(&toolbar, ResourceKind::Supply)
            .tooltip
            .contains("Distributed last supply cycle  73")
    );
}

#[test]
#[ignore = "paired national read-model timing; prints nanoseconds per refresh"]
fn strategic_resource_model_measurement() {
    use std::{hint::black_box, time::Instant};
    const READS: u32 = 20_000;
    let game = countries();
    let mut toolbar = NationalToolbar::default();
    assert!(toolbar.refresh(&game));
    let before = game.state().clone();
    for sample in 0..3 {
        let start = Instant::now();
        for _ in 0..READS {
            black_box(crate::personnel_ui::country_summary(
                black_box(game.state()),
                game.controlled_country(),
            ));
        }
        let format_time = start.elapsed() / READS;
        let start = Instant::now();
        for _ in 0..READS {
            assert!(!toolbar.refresh(black_box(&game)));
            black_box(toolbar.counter(ResourceKind::Manpower));
        }
        let retained_time = start.elapsed() / READS;
        println!(
            "sample {sample} · {READS} unchanged national account reads · format country detail {:.0} ns/read · refresh retained counters {:.0} ns/read",
            format_time.as_nanos(),
            retained_time.as_nanos()
        );
    }
    assert_eq!(game.state(), &before);
}
