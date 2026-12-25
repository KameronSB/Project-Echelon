use super::*;
use crate::{
    BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CommandResult, FactionId,
    GameCommand, MarchReview, RiverCrossings,
};
use EquipmentFamily as F;
use EquipmentPriority::{High, Low, Normal};
use EquipmentTarget::{Formation, Unit};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

fn start() -> GameState {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let rivers = RiverCrossings::test_environment(&map, &[]);
    crate::build_support_northern_italy_free_play(map, rivers).unwrap()
}

#[test]
fn equal_rank_partial_rounds_rotate_across_gaps_and_cap_at_demand() {
    let ids = [UnitId::new(1), UnitId::new(3), UnitId::new(6)];
    let mut cursor = None;
    for expected in [0, 1, 2, 0] {
        let mut claims = ids.map(|id| (id, 8));
        cursor = fair_shares(&mut claims, 4, cursor);
        assert_eq!(cursor, Some(ids[expected]));
        assert_eq!(
            claims.map(|c| c.1),
            std::array::from_fn(|i| if i == expected { 2 } else { 1 })
        );
    }
    let mut uneven = [(ids[0], 1), (ids[1], u16::MAX), (ids[2], 10)];
    assert_eq!(
        fair_shares(&mut uneven, 10, Some(UnitId::new(4))),
        Some(ids[2])
    );
    assert_eq!(uneven.map(|c| c.1), [1, 4, 5]);
    for total in [0, 1, 2, 4, 7, 9, 15, 16, 99, u64::MAX] {
        let mut claims = [(ids[0], 1), (ids[1], 5), (ids[2], 10)];
        fair_shares(&mut claims, total, None);
        assert_eq!(
            claims.iter().map(|c| u64::from(c.1)).sum::<u64>(),
            total.min(16)
        );
        assert!(claims[0].1 <= 1 && claims[1].1 <= 5 && claims[2].1 <= 10);
    }
}

#[test]
fn opening_validation_is_transactional_and_legacy_balances_stay_disabled() {
    let mut game = start();
    let original = game.clone();
    let shortage = (UnitId::new(1001), F::InfantryEquipment, 1, 0);
    assert!(
        game.enable_equipment(&EquipmentSetup {
            shortages: vec![shortage, shortage],
            ..Default::default()
        })
        .is_err()
    );
    assert!(game == original);
    game.countries.national_supply = false;
    assert!(game.enable_equipment(&EquipmentSetup::default()).is_err());
    assert!(!game.equipment_enabled());
}

#[test]
fn direct_power_and_mobility_follow_real_holdings_and_recover() {
    let mut game = start();
    let tank = UnitId::new(1004);
    let infantry = UnitId::new(1001);
    let owner = game.unit_country(tank).unwrap();
    let power =
        |game: &GameState, id| super::super::unit_combat_value(game.unit(id).unwrap(), true);
    let full = power(&game, tank);
    let old = game.unit(tank).unwrap().movement_profile();
    let infantry_power = power(&game, infantry);
    let mut reference = game.clone();
    reference
        .enable_equipment(&EquipmentSetup::default())
        .unwrap();
    let count = reference.unit_equipment(tank, F::LightTank).authorised;
    assert!(count > 0 && full > 0);
    game.enable_equipment(&EquipmentSetup {
        shortages: vec![
            (tank, F::LightTank, count, 0),
            (infantry, F::InfantryEquipment, 400, 0),
        ],
        stock: vec![
            (owner, F::LightTank, count.into()),
            (owner, F::InfantryEquipment, 400),
        ],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(power(&game, tank), 0);
    assert_eq!(
        game.attack_readiness(tank),
        Err(crate::AttackUnitFailureReason::NoOperationalWeapons)
    );
    assert!(!game.unit(tank).unwrap().can_capture_territory());
    assert!(game.unit(tank).unwrap().is_organised_combat_unit());
    assert_eq!(game.unit(tank).unwrap().movement_profile(), old);
    assert_ne!(game.unit(tank).unwrap().march_profile(), old);
    assert!(power(&game, infantry) < infantry_power);
    assert_eq!(
        game.unit(infantry).unwrap().equipment_combat_basis_points(),
        6500
    );
    assert!(game.issue_equipment(tank, F::LightTank, count));
    assert!(game.issue_equipment(infantry, F::InfantryEquipment, 400));
    assert_eq!(power(&game, tank), full);
    assert!(game.attack_readiness(tank).is_ok());
    assert!(game.unit(tank).unwrap().can_capture_territory());
    assert_eq!(power(&game, infantry), infantry_power);
    assert_eq!(game.unit(tank).unwrap().march_profile(), old);
    game.validate_equipment().unwrap();
}

#[test]
fn hierarchy_applies_nearest_override_without_cross_country_or_loan_transfer() {
    let mut game = start();
    let army = game
        .prepare_march_review(MarchReview::TacticalGroup)
        .unwrap();
    game.enable_equipment(&EquipmentSetup::default()).unwrap();
    let id = UnitId::new(1001);
    let a = game.unit_country(id).unwrap();
    let b = game.unique_country_for_faction(FactionId::SideB).unwrap();
    let set = |game: &mut GameState, target, p| {
        assert_eq!(
            game.set_equipment_priority(Some(a), target, p),
            EquipmentPriorityResult::Applied
        )
    };
    assert_eq!(
        game.set_equipment_priority(Some(b), Unit(id), Some(High)),
        EquipmentPriorityResult::InvalidTarget
    );
    assert_eq!(
        game.set_equipment_priority(None, Unit(id), Some(High)),
        EquipmentPriorityResult::CountryRequired
    );
    let mut path = vec![Unit(id)];
    while let Some(parent) = game.equipment_parent(*path.last().unwrap()) {
        path.push(Formation(parent));
        assert!(path.len() < 12);
    }
    assert!(path.contains(&Formation(army)) && path.len() >= 5);
    for (i, &target) in path.iter().rev().enumerate() {
        let p = if i % 2 == 0 { High } else { Low };
        set(&mut game, target, Some(p));
        assert_eq!(game.equipment_priority(Unit(id)), (p, Some(target)));
    }
    for &target in &path {
        set(&mut game, target, None);
    }
    assert_eq!(game.equipment_priority(Unit(id)), (Normal, None));

    let host = FormationId::new(110);
    let scout = UnitId::new(1020);
    let source = game.equipment_parent(Unit(scout)).unwrap();
    let original = game.equipment_members(host);
    assert!(!original.contains(&scout));
    set(&mut game, Formation(host), Some(High));
    set(&mut game, Formation(source), Some(Low));
    let submit = |game: &mut GameState, action| {
        let preview = game
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: FactionId::SideA,
                action,
            })
            .unwrap();
        game.apply_country_command(
            a,
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )
        .unwrap()
    };
    let CommandResult::BattleGroup(BattleGroupCommandResult::Created { group_id }) = submit(
        &mut game,
        BattleGroupAction::Create {
            host,
            name: "Scout loan".into(),
            loan_units: vec![scout],
            duration_ticks: None,
        },
    ) else {
        panic!("loan expected")
    };
    assert!(game.player_order_units(host).contains(&scout));
    assert_eq!(
        game.equipment_priority(Unit(scout)),
        (Low, Some(Formation(source)))
    );
    assert_eq!(game.equipment_members(host), original);
    assert!(game.equipment_members(source).contains(&scout));
    submit(&mut game, BattleGroupAction::Dissolve { group_id });
    assert_eq!(game.equipment_members(host), original);
    game.validate_equipment_distribution().unwrap();
    game.equipment_distribution
        .overrides
        .insert(Formation(host), (b, High));
    assert!(game.validate_equipment_distribution().is_err());
    game.equipment_distribution.overrides.clear();
    game.equipment_distribution
        .cursor
        .insert((b, F::InfantryEquipment, Normal), id);
    assert!(game.validate_equipment_distribution().is_err());
}
