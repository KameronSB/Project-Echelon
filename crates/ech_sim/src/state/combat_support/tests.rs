use super::*;
use crate::{
    ArtilleryPhase, FrozenSimulation, OobStructuralPolicy, PersonnelConfig, PersonnelPools,
    SaveMetadata, SupplyConfig, SupplyOffReplacementPolicy, SupplySource, SupplySourceId,
    decode_save, encode_save, map_fingerprint,
};
use ech_core::{Elevation, MicroHexTile, TerrainClass};

const TARGET: MicroHexCoord = MicroHexCoord::new(-1, 0);
const SECOND: MicroHexCoord = MicroHexCoord::new(-1, 1);
const GUN: UnitId = UnitId::new(3);
const FIRST_INFANTRY: UnitId = UnitId::new(1);
const SECOND_INFANTRY: UnitId = UnitId::new(2);
const FIRST_ARMOUR: UnitId = UnitId::new(4);
const SECOND_ARMOUR: UnitId = UnitId::new(5);
const ENEMY_INFANTRY: UnitId = UnitId::new(6);

/// Two infantry Battalions in adjacent cells can each face armour. The
/// specialist behind them is within one hex of both targets.
fn fixture(side: FactionId, kind: BattalionType) -> GameState {
    line(
        side,
        kind,
        BattalionType::MotorisedInfantry,
        TerrainClass::Plains,
    )
}

fn line(
    side: FactionId,
    kind: BattalionType,
    second: BattalionType,
    terrain: TerrainClass,
) -> GameState {
    let mut map = MicroHexMap::new();
    for q in -3..=1 {
        for r in 0..=2 {
            let at = MicroHexCoord::new(q, r);
            map.insert(MicroHexTile::new(
                at,
                if at == TARGET {
                    terrain
                } else {
                    TerrainClass::Plains
                },
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut game = GameState::new(map);
    let mut formations = Vec::new();
    for (first, faction, positions, head, kinds) in [
        (
            1,
            side,
            [TARGET, SECOND, MicroHexCoord::new(-2, 1)],
            MicroHexCoord::new(-3, 0),
            [BattalionType::Infantry, second, kind],
        ),
        (
            4,
            side.opposite(),
            [
                MicroHexCoord::new(0, 0),
                MicroHexCoord::new(0, 1),
                MicroHexCoord::new(1, 0),
            ],
            MicroHexCoord::new(1, 1),
            [
                BattalionType::LightArmour,
                BattalionType::LightArmour,
                BattalionType::Infantry,
            ],
        ),
    ] {
        let command = FormationId::new(100 + first);
        let hq = UnitId::new(10 + first);
        game.insert_unit(Unit::new_with_role(
            hq,
            faction,
            "HQ",
            head,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
        formations.push(
            FormationRecord::new(
                command,
                FormationKind::Regiment,
                faction,
                "Regiment",
                None,
                first as u16,
                None,
                Some(hq),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for (slot, (cell, role)) in positions.into_iter().zip(kinds).enumerate() {
            let id = UnitId::new(first + slot as u32);
            game.set_control(cell, TerritorialControl::Controlled(faction))
                .unwrap();
            game.insert_unit(Unit::new_battalion(
                id,
                faction,
                role.definition().label,
                cell,
                role,
            ))
            .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(id.value()),
                FormationKind::BattalionFormation,
                faction,
                "Battalion",
                Some(command),
                slot as u16,
                Some(id),
                None,
                true,
            ));
        }
    }
    game.install_order_of_battle(OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments: vec![],
    })
    .unwrap();
    game
}

fn attack(game: &mut GameState, id: UnitId, target: MicroHexCoord) {
    game.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![id],
        target,
    });
    assert!(game.active_combat_at(target).is_some());
}

#[test]
fn organic_fire_and_the_last_tank_do_not_require_a_specialist_roster() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut game = fixture(side, BattalionType::Infantry);
        // Retain this isolated combat fixture's countries without installing
        // personnel or national supply, then exercise its real inventory.
        game.countries.unit_owners = game
            .units()
            .map(|unit| (unit.id(), game.unit_country(unit.id()).unwrap()))
            .collect();
        game.countries.explicit = true;
        game.initialise_equipment().unwrap();
        assert!(!game.has_specialists());
        assert_eq!(
            game.estimate_anti_tank(TARGET, &[FIRST_INFANTRY], &[FIRST_ARMOUR]),
            (2, None)
        );
        let family = crate::EquipmentFamily::LightTank;
        let count = game.unit_equipment(FIRST_ARMOUR, family).authorised;
        game.opening_shortage(FIRST_ARMOUR, family, count - 1, 0)
            .unwrap();
        attack(&mut game, FIRST_ARMOUR, TARGET);
        let battle = game.active_combat_at(TARGET).unwrap();
        game.apply_artillery_gun_losses(FIRST_ARMOUR, 100);
        game.advance_ticks(4);
        assert_eq!(game.unit_equipment(FIRST_ARMOUR, family).held, 0);
        assert!(game.engagement_for_unit(FIRST_ARMOUR).is_none());
        assert!(game.engagement_for_unit(FIRST_INFANTRY).is_none());
        assert!(game.active_combat_at(TARGET).is_none());
        assert!(game.combat_support_report(battle).is_none());
        game.validate_combat_indexes().unwrap();
        game.validate_equipment().unwrap();
    }
}

#[test]
fn armour_only_reduction_is_bounded_and_matches_both_factions_actual_losses() {
    use BattalionType::*;
    for side in [FactionId::SideA, FactionId::SideB] {
        for (kind, reduction, source) in [
            (Infantry, 0, None), // Pre-V2 roster.
            (LightAntiAir, 2, None),
            (HeavyAntiAir, 2, None),
            (LightAntiTank, 7, Some(GUN)),
            (HeavyAntiTank, 10, Some(GUN)),
        ] {
            let mut game = fixture(side, kind);
            let before = game.clone();
            for enemies in [&[FIRST_ARMOUR][..], &[FIRST_ARMOUR, ENEMY_INFANTRY][..]] {
                assert_eq!(
                    game.estimate_anti_tank(TARGET, &[FIRST_INFANTRY], enemies),
                    (reduction, source)
                );
            }
            assert_eq!(
                game.estimate_anti_tank(TARGET, &[FIRST_INFANTRY], &[ENEMY_INFANTRY]),
                (0, None)
            );
            assert!(game == before);
            attack(&mut game, FIRST_ARMOUR, TARGET);
            game.advance_ticks(4);
            let (org, strength) = crate::combat::loss_budget(20 - reduction, 10, game.combat_rules);
            let infantry = game.unit(FIRST_INFANTRY).unwrap();
            assert_eq!(u32::from(infantry.organisation().value()), 100 - org);
            assert_eq!(u32::from(infantry.strength().value()), 100 - strength);
            if let Some(status) = game.support_status(GUN) {
                assert_eq!(status.duties, u64::from(source.is_some()));
            }
            game.validate_combat_indexes().unwrap();
        }
    }
}

#[test]
fn strongest_available_specialist_wins_and_terrain_limits_counterfire() {
    use BattalionType::{HeavyAntiTank, LightAntiTank};
    for (second, terrain, reduction, source) in [
        (HeavyAntiTank, TerrainClass::Plains, 10, SECOND_INFANTRY),
        (LightAntiTank, TerrainClass::Hills, 6, GUN),
        (LightAntiTank, TerrainClass::Mountains, 3, GUN),
    ] {
        let mut game = line(FactionId::SideA, HeavyAntiTank, second, terrain);
        assert_eq!(
            game.estimate_anti_tank(TARGET, &[FIRST_INFANTRY], &[FIRST_ARMOUR]),
            (reduction, Some(source))
        );
        attack(&mut game, FIRST_ARMOUR, TARGET);
        game.advance_ticks(4);
        for id in [GUN, SECOND_INFANTRY] {
            assert_eq!(
                game.support_status(id).unwrap().duties,
                u64::from(id == source)
            );
        }
    }
}

#[test]
fn a_player_march_blocks_external_support_until_resumed_even_after_deployment() {
    let mut game = fixture(FactionId::SideB, BattalionType::LightAntiTank);
    let target = MicroHexCoord::new(-2, 0);
    game.set_control(target, TerritorialControl::Controlled(FactionId::SideB))
        .unwrap();
    let estimate =
        |state: &GameState| state.estimate_anti_tank(TARGET, &[FIRST_INFANTRY], &[FIRST_ARMOUR]);
    assert_eq!(estimate(&game), (7, Some(GUN)));
    game.apply_command(&GameCommand::PlayerMove {
        unit_ids: vec![GUN],
        target,
        append: false,
    });
    assert!(game.has_player_order(GUN));
    assert_eq!(estimate(&game), (2, None));
    game.advance_ticks(20);
    assert_eq!(game.unit(GUN).unwrap().position(), target);
    assert_eq!(
        game.support_status(GUN).unwrap().phase,
        ArtilleryPhase::Ready
    );
    assert_eq!(estimate(&game), (2, None));
    game.apply_command(&GameCommand::ResumePlan {
        unit_ids: vec![GUN],
    });
    assert_eq!(estimate(&game), (7, Some(GUN)));
}

#[test]
fn one_shared_battalion_cannot_support_simultaneous_battles_twice() {
    let mut game = fixture(FactionId::SideA, BattalionType::LightAntiTank);
    attack(&mut game, FIRST_ARMOUR, TARGET);
    attack(&mut game, SECOND_ARMOUR, SECOND);
    let first = game.active_combat_at(TARGET).unwrap();
    let second = game.active_combat_at(SECOND).unwrap();
    game.advance_ticks(4);
    let supported = game.combat_support_report(first).unwrap();
    let organic = game.combat_support_report(second).unwrap();
    assert_eq!(
        (supported.defender_at, supported.defender_specialist),
        (7, Some(GUN))
    );
    assert_eq!(
        (organic.defender_at, organic.defender_specialist),
        (2, None)
    );
    let status = game.support_status(GUN).unwrap();
    assert_eq!(
        (status.duties, status.phase),
        (1, ArtilleryPhase::Recovering)
    );
    assert!(
        game.unit(FIRST_INFANTRY).unwrap().organisation().value()
            > game.unit(SECOND_INFANTRY).unwrap().organisation().value()
    );
    assert_eq!(
        game.estimate_anti_tank(SECOND, &[SECOND_INFANTRY], &[SECOND_ARMOUR]),
        (2, None)
    );
    assert_eq!(game.engagement_for_unit(GUN), None);
    let metadata = SaveMetadata {
        name: "Simultaneous armour".into(),
        scenario: "combat-support-test".into(),
        map_fingerprint: map_fingerprint(game.map()),
        content_fingerprint: "a".repeat(64),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &FrozenSimulation::capture(&game).unwrap()).unwrap();
    let (_, decoded) = decode_save(&bytes).unwrap();
    let mut resumed = decoded.restore(game.map().clone()).unwrap();
    assert!(game == resumed);
    for _ in 0..12 {
        game.advance_one_tick();
        resumed.advance_one_tick();
        game.validate_combat_indexes().unwrap();
        assert!(game == resumed);
    }
}

#[test]
fn direct_at_uses_its_own_weapons_once_even_without_a_support_recipient() {
    for side in [FactionId::SideA, FactionId::SideB] {
        for (kind, reduction) in [
            (BattalionType::Infantry, 0),
            (BattalionType::HeavyArtillery, 0),
            (BattalionType::ArmouredCarRecon, 4),
            (BattalionType::LightArmour, 9),
        ] {
            let mut map = MicroHexMap::new();
            for cell in [TARGET, SECOND] {
                map.insert(MicroHexTile::new(
                    cell,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
            let mut game = GameState::new(map);
            game.insert_unit(Unit::new_battalion(
                GUN,
                side,
                "AT",
                SECOND,
                BattalionType::HeavyAntiTank,
            ))
            .unwrap();
            game.insert_unit(Unit::new_battalion(
                FIRST_ARMOUR,
                side.opposite(),
                "Enemy",
                TARGET,
                kind,
            ))
            .unwrap();
            game.apply_command(&GameCommand::PlayerAttack {
                attacker_ids: vec![GUN],
                target: TARGET,
            });
            assert!(game.has_player_order(GUN));
            assert!(game.engagement_for_unit(GUN).is_some());
            let source = (reduction > 0).then_some(GUN);
            assert_eq!(
                game.estimate_anti_tank(TARGET, &[GUN], &[FIRST_ARMOUR]),
                (reduction, source)
            );
            game.advance_ticks(4);
            assert_eq!(
                game.support_status(GUN).unwrap().duties,
                u64::from(source.is_some())
            );
            game.validate_combat_indexes().unwrap();
        }
    }
}

#[test]
fn specialists_consume_real_supply_and_personnel_replacements_never_restore_equipment() {
    for kind in BattalionType::SUPPORT {
        let mut game = fixture(FactionId::SideB, kind);
        let at = game.unit(GUN).unwrap().position();
        game.enable_supply(SupplyConfig::v1(vec![SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideB,
            location: at,
            output_per_cycle: 100,
            range_cost: 6,
        }]))
        .unwrap();
        let full = game.support_capacity(GUN);
        assert!(full > 0);
        game.supply.stocks.get_mut(&GUN).unwrap().stock = 0;
        assert_eq!(game.support_capacity(GUN), 0);
        game.supply.stocks.get_mut(&GUN).unwrap().stock = 120;
        game.enable_personnel(PersonnelConfig::v1(
            [PersonnelPools::new(0, 1000, 300, 50); 2],
            SupplyOffReplacementPolicy::Blocked,
        ))
        .unwrap();
        let mut depleted = kind.definition().personnel;
        depleted.regular /= 5;
        game.set_initial_unit_personnel(GUN, depleted).unwrap();
        assert_eq!(game.support_capacity(GUN), 0);
        for _ in 0..50 {
            game.apply_artillery_gun_losses(GUN, 1);
        }
        let left = kind.support().unwrap().authorised_equipment.div_ceil(2);
        assert_eq!(
            game.support_status(GUN).unwrap().operational_equipment,
            left
        );
        game.advance_ticks(200);
        game.validate_personnel().unwrap();
        let people = game.unit_personnel_status(GUN).unwrap();
        assert_eq!(people.actual, people.authorised);
        assert_eq!(
            game.support_status(GUN).unwrap().operational_equipment,
            left
        );
        assert!((1..full).contains(&game.support_capacity(GUN)));
        game.apply_artillery_gun_losses(GUN, 50);
        assert_eq!(game.support_status(GUN).unwrap().operational_equipment, 0);
        assert_eq!(game.support_capacity(GUN), 0);
    }
}
