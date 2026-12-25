use crate::*;
use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

const ATTACKER: UnitId = UnitId::new(1);
const DEFENDER: UnitId = UnitId::new(2);
const ORIGIN: MicroHexCoord = MicroHexCoord::new(-1, 0);
const TARGET: MicroHexCoord = MicroHexCoord::new(0, 0);

#[test]
fn artillery_support_and_regimental_staff_are_separate_from_manoeuvre_roles() {
    use BattalionType::{HeavyArtillery, LightArtillery, MediumArtillery, SuperHeavyArtillery};
    for (index, kind) in BattalionType::ALL.into_iter().enumerate() {
        assert_eq!(index, kind as usize);
        assert_eq!(
            kind.artillery().is_none() && kind.support().is_none(),
            BattalionType::MANOEUVRE.contains(&kind)
        );
    }
    let kinds = [
        LightArtillery,
        MediumArtillery,
        HeavyArtillery,
        SuperHeavyArtillery,
    ];
    assert_eq!(
        kinds.map(|k| k.definition().personnel.total()),
        [600, 700, 800, 1100]
    );
    for kind in kinds {
        let support = kind.artillery().unwrap();
        assert_eq!(
            (
                support.authorised_guns,
                support.batteries,
                support.guns_per_battery
            ),
            (12, 3, 4)
        );
        assert!(
            support.ammunition_per_pulse > 0
                && support.ammunition_capacity >= support.ammunition_per_pulse
        );
        assert!(support.firepower > kind.definition().attack);
    }
    assert!(
        HeavyArtillery.artillery().unwrap().range_metres
            > SuperHeavyArtillery.artillery().unwrap().range_metres
    );
    let config = PersonnelConfig::v1(
        [PersonnelPools::new(0, 0, 0, 0); 2],
        SupplyOffReplacementPolicy::Blocked,
    );
    let hq = Unit::new_artillery_headquarters(ATTACKER, FactionId::SideA, "Regimental HQ", ORIGIN);
    assert!(hq.valid_profiles());
    assert!(!hq.may_initiate_combat());
    assert!(hq.battalion_type().is_none());
    let personnel = config.establishment(&hq).total()
        + 3 * LightArtillery.definition().personnel.total()
        + MediumArtillery.definition().personnel.total();
    assert_eq!(personnel, 2800);
}

#[test]
fn specialist_establishments_are_distinct_from_armour_and_indirect_fire() {
    for kind in BattalionType::ALL {
        assert_eq!(
            kind.support().is_some(),
            BattalionType::SUPPORT.contains(&kind)
        );
        assert_eq!(kind.is_armoured(), matches!(kind as u8, 4 | 5));
    }
    for (kind, people, equipment) in [
        (BattalionType::LightAntiTank, 484, 26),
        (BattalionType::HeavyAntiTank, 915, 45),
        (BattalionType::LightAntiAir, 677, 57),
        (BattalionType::HeavyAntiAir, 511, 24),
        (BattalionType::CombatEngineer, 620, 12),
    ] {
        let definition = kind.definition();
        let support = kind.support().unwrap();
        assert!(kind.artillery().is_none());
        assert_eq!(definition.personnel.total(), people);
        assert_eq!(support.authorised_equipment, equipment);
        assert!(support.deployment_ticks > 0 && support.recovery_ticks > 0);
        assert_eq!(
            [support.anti_tank, support.air_defence, support.engineering]
                .into_iter()
                .filter(|&rating| rating > 0)
                .count(),
            1
        );
        assert!(definition.attack < BattalionType::Infantry.definition().attack);
        assert!(definition.supply_percent > 100);
    }
}

fn duel(attacker: BattalionType, defender: BattalionType, terrain: TerrainClass) -> GameState {
    let mut map = MicroHexMap::new();
    for position in [ORIGIN, TARGET] {
        map.insert(MicroHexTile::new(
            position,
            terrain,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut game = GameState::new(map);
    let mut sources = Vec::new();
    for (id, faction, position, kind) in [
        (ATTACKER, FactionId::SideA, ORIGIN, attacker),
        (DEFENDER, FactionId::SideB, TARGET, defender),
    ] {
        game.set_control(position, TerritorialControl::Controlled(faction))
            .unwrap();
        game.insert_unit(Unit::new_battalion(
            id,
            faction,
            kind.definition().label,
            position,
            kind,
        ))
        .unwrap();
        sources.push(SupplySource {
            id: SupplySourceId::new(id.value()),
            faction,
            location: position,
            output_per_cycle: 100,
            range_cost: 16,
        });
    }
    game.enable_supply(SupplyConfig::v1(sources)).unwrap();
    game.enable_personnel(PersonnelConfig::v1(
        [PersonnelPools::new(0, 500, 100, 25); 2],
        SupplyOffReplacementPolicy::FriendlyTerritory,
    ))
    .unwrap();
    game
}

fn reload(game: &GameState) -> GameState {
    let snapshot = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Mixed combat".into(),
        scenario: "battalion-roles-test".into(),
        map_fingerprint: map_fingerprint(game.map()),
        content_fingerprint: "a".repeat(64),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &snapshot).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    decoded
        .restore_with_supply_environment(
            game.map().clone(),
            RiverCrossings::default(),
            game.supply_config().unwrap().clone(),
        )
        .unwrap()
}

#[test]
fn infantry_is_wire_identical_to_legacy_construction() {
    let legacy = Unit::new(
        ATTACKER,
        FactionId::SideA,
        "Inf",
        ORIGIN,
        MovementProfile::ProvisionalGround,
    );
    let infantry = Unit::new_battalion(
        ATTACKER,
        FactionId::SideA,
        "Inf",
        ORIGIN,
        BattalionType::Infantry,
    );
    assert_eq!(legacy, infantry);
    assert_eq!(
        bincode::serialize(&legacy).unwrap(),
        bincode::serialize(&infantry).unwrap()
    );
    assert_eq!(infantry.combat_profile().attack(), 12);
    assert_eq!(infantry.combat_profile().defence(), 10);
    assert_eq!(infantry.maximum_organisation().value(), 100);
    assert_eq!(
        infantry.battalion_definition().unwrap().personnel,
        PersonnelCounts::new(800, 80, 20)
    );
    let hq = Unit::new_with_role(
        DEFENDER,
        FactionId::SideB,
        "HQ",
        TARGET,
        MovementProfile::ProvisionalGround,
        UnitRole::Headquarters,
    );
    assert!(hq.battalion_definition().is_none());
    assert!(!hq.may_initiate_combat());
}

#[test]
fn all_roles_reinforce_from_finite_national_pools_without_changing_identity() {
    for kind in BattalionType::ALL {
        let mut game = duel(kind, kind, TerrainClass::Plains);
        let definition = kind.definition();
        let mut depleted = definition.personnel;
        depleted.regular -= 20;
        depleted.ncos -= 3;
        depleted.officers -= 1;
        for id in [ATTACKER, DEFENDER] {
            let unit = game.unit(id).unwrap();
            assert_eq!(unit.battalion_type(), Some(kind));
            assert_eq!(
                unit.combat_profile_id(),
                CombatProfileId::for_battalion(kind)
            );
            assert_eq!(unit.organisation().value(), definition.max_organisation);
            assert!(unit.is_organised_combat_unit());
            assert_eq!(
                game.unit_personnel_status(id).unwrap().actual,
                definition.personnel
            );
            game.set_initial_unit_personnel(id, depleted).unwrap();
        }
        game.advance_ticks(24);
        game.validate_personnel().unwrap();
        for id in [ATTACKER, DEFENDER] {
            let status = game.unit_personnel_status(id).unwrap();
            assert_eq!(status.authorised, definition.personnel);
            assert_eq!(status.actual, status.authorised);
            assert_eq!(status.losses.total(), 24);
            let side = game.unit(id).unwrap().faction();
            assert_eq!(
                game.personnel_pools(side).unwrap(),
                PersonnelPools::new(0, 480, 97, 24)
            );
        }
        assert!(reload(&game) == game);
    }
}

#[test]
fn terrain_protection_and_supply_feed_real_estimates_and_combat() {
    for (terrain, power) in [
        (TerrainClass::Plains, 20),
        (TerrainClass::Hills, 13),
        (TerrainClass::Mountains, 7),
    ] {
        let mut game = duel(
            BattalionType::LightArmour,
            BattalionType::ArmouredCarRecon,
            terrain,
        );
        assert_eq!(
            game.estimate_friendly_attack(&[ATTACKER], TARGET)
                .attack_power,
            power
        );
        let enemy = game.estimate_enemy_strength(FactionId::SideA, TARGET);
        assert_eq!(enemy.defence_power, 8);
        assert_eq!(
            game.unit_supply_status(ATTACKER).unwrap().demand_per_cycle,
            4
        );
        game.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![ATTACKER],
            target: TARGET,
        });
        assert!(game.active_combat_at(TARGET).is_some());
        game.advance_ticks(4);
        game.validate_combat_indexes().unwrap();
        game.validate_personnel().unwrap();
        assert_eq!(game.unit_supply_status(ATTACKER).unwrap().last_consumed, 16);
        assert_eq!(game.unit_supply_status(DEFENDER).unwrap().last_consumed, 12);
        let (loss, strength) =
            crate::combat::loss_budget(power, enemy.defence_power, CombatRules::default());
        let defender = game.unit(DEFENDER).unwrap();
        assert_eq!(
            u32::from(defender.maximum_organisation().value() - defender.organisation().value()),
            loss
        );
        let status = game.unit_personnel_status(DEFENDER).unwrap();
        assert_eq!(
            status.losses.total(),
            u64::from(strength) * status.authorised.total() / 100
        );
        assert_eq!(
            status.actual.total() + status.losses.total(),
            status.authorised.total()
        );
        let mut resumed = reload(&game);
        assert!(game == resumed);
        for _ in 0..40 {
            game.advance_one_tick();
            resumed.advance_one_tick();
            assert!(game == resumed);
            game.validate_combat_indexes().unwrap();
            game.validate_personnel().unwrap();
        }
    }
}

#[test]
fn role_supply_rates_preserve_rationing_weight_bounds() {
    let game = duel(
        BattalionType::LightArmour,
        BattalionType::CavalryRecon,
        TerrainClass::Plains,
    );
    let mut config = game.supply_config().unwrap().clone();
    let armour = game.unit(ATTACKER).unwrap();
    let cavalry = game.unit(DEFENDER).unwrap();
    assert_eq!(config.demand_for(armour, false, true), 8);
    assert_eq!(config.demand_for(cavalry, false, true), 2);
    config.moving_demand = 1_000_000;
    config.stationary_demand = 1;
    assert_eq!(config.demand_for(armour, false, true), 1_000_000);
    assert_eq!(config.demand_for(cavalry, false, false), 1);
}

#[test]
fn mixed_battalion_reserve_only_contributes_after_an_active_slot_opens() {
    let second_axis = MicroHexCoord::new(0, -1);
    let mut map = MicroHexMap::new();
    for at in [ORIGIN, second_axis, TARGET] {
        map.insert(MicroHexTile::new(
            at,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut game = GameState::new(map);
    let mut attackers = Vec::new();
    for (index, kind) in BattalionType::MANOEUVRE
        .into_iter()
        .chain([BattalionType::LightArmour])
        .enumerate()
    {
        let id = UnitId::new(index as u32 + 1);
        let at = if index < 4 { ORIGIN } else { second_axis };
        let mut unit = Unit::new_battalion(id, FactionId::SideB, "Attack", at, kind);
        if index == 0 {
            unit.set_combat_state_for_test(
                Organisation::new(1),
                Strength::new(100),
                UnitDisposition::Active,
            );
        }
        game.insert_unit(unit).unwrap();
        attackers.push(id);
    }
    game.insert_unit(Unit::new_battalion(
        UnitId::new(8),
        FactionId::SideA,
        "Defend",
        TARGET,
        BattalionType::LightArmour,
    ))
    .unwrap();
    let initial = game.estimate_friendly_attack(&attackers, TARGET);
    assert_eq!(initial.active_attackers, 6);
    assert_eq!(
        initial,
        game.estimate_friendly_attack(&attackers[..6], TARGET)
    );
    game.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: attackers,
        target: TARGET,
    });
    let combat = game.active_combat_at(TARGET).unwrap();
    let reserve = UnitId::new(7);
    assert_eq!(
        game.combat(combat)
            .unwrap()
            .reserve_attackers()
            .next()
            .unwrap()
            .unit_id(),
        reserve
    );
    game.advance_ticks(4);
    game.validate_combat_indexes().unwrap();
    assert_eq!(
        game.unit(ATTACKER).unwrap().disposition(),
        UnitDisposition::Routed
    );
    assert!(
        game.combat(combat)
            .unwrap()
            .active_attackers()
            .any(|participant| participant.unit_id() == reserve)
    );
    assert_eq!(game.unit(reserve).unwrap().organisation().value(), 100);
    assert_eq!(game.unit(reserve).unwrap().strength().value(), 100);
}
