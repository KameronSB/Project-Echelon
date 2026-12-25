use super::*;
use crate::{BattalionType, FrozenSimulation, OobStructuralPolicy, Organisation, Strength};
use ech_core::{Elevation, MicroHexTile, TerrainClass};

const GUN: UnitId = UnitId::new(2);
const SUPPORTED: UnitId = UnitId::new(1);
const ALLY: UnitId = UnitId::new(3);
const TARGET: MicroHexCoord = MicroHexCoord::new(0, 0);
const BATTERY: MicroHexCoord = MicroHexCoord::new(-2, 1);
const FLANK: MicroHexCoord = MicroHexCoord::new(-2, 2);

/// Only the first of two co-located infantry Battalions belongs to the
/// supporting Regiment. A second enemy is adjacent to the gun's own cell.
fn shared_battle() -> (GameState, CombatId) {
    let mut map = MicroHexMap::new();
    for q in -3..=1 {
        for r in 0..=2 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut game = GameState::new(map);
    let mut formations = Vec::new();
    let origin = MicroHexCoord::new(-1, 0);
    for (first, side, locations, head) in [
        (
            1,
            FactionId::SideA,
            [origin, BATTERY],
            MicroHexCoord::new(-3, 0),
        ),
        (
            3,
            FactionId::SideA,
            [origin, MicroHexCoord::new(-3, 1)],
            MicroHexCoord::new(-3, 2),
        ),
        (
            5,
            FactionId::SideB,
            [TARGET, FLANK],
            MicroHexCoord::new(1, 0),
        ),
    ] {
        let root = FormationId::new(100 + first);
        let hq = UnitId::new(first + 10);
        game.insert_unit(Unit::new_with_role(
            hq,
            side,
            "HQ",
            head,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
        formations.push(
            FormationRecord::new(
                root,
                FormationKind::Regiment,
                side,
                "Regiment",
                None,
                first as u16,
                None,
                Some(hq),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for (slot, at) in locations.into_iter().enumerate() {
            let id = UnitId::new(first + slot as u32);
            let kind = if id == GUN {
                BattalionType::LightArtillery
            } else {
                BattalionType::Infantry
            };
            game.insert_unit(Unit::new_battalion(
                id,
                side,
                kind.definition().label,
                at,
                kind,
            ))
            .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(id.value()),
                FormationKind::BattalionFormation,
                side,
                "Leaf",
                Some(root),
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
    game.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![SUPPORTED, ALLY],
        target: TARGET,
    });
    let combat = game.active_combat_at(TARGET).unwrap();
    game.advance_ticks(4);
    assert_eq!(game.artillery_status(GUN).unwrap().combat, Some(combat));
    (game, combat)
}

fn released(game: &GameState, combat: CombatId) {
    let status = game.artillery_status(GUN).unwrap();
    assert_eq!(
        (status.phase, status.combat),
        (ArtilleryPhase::Recovering, None)
    );
    assert!(!game.artillery_index.by_combat.contains_key(&combat));
    assert_eq!(game.engagement_for_unit(ALLY), Some(combat));
    game.validate_combat_indexes().unwrap();
    let frozen = FrozenSimulation::capture(game).unwrap();
    let restored = frozen.restore(game.map().clone()).unwrap();
    assert_eq!(restored.recovery_candidates, game.recovery_candidates);
    assert!(restored == *game);
}

#[test]
fn defeat_of_the_supported_headquarters_releases_its_mission() {
    let (mut game, combat) = shared_battle();
    game.defeat_unit(UnitId::new(11));
    assert_eq!(game.artillery_support_command(GUN), None);
    released(&game, combat);
}

#[test]
fn direct_admission_interrupts_only_after_acceptance_on_either_side() {
    for (attacker, target) in [(GUN, FLANK), (UnitId::new(6), BATTERY)] {
        let (mut game, combat) = shared_battle();
        game.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![GUN],
            target: TARGET,
        });
        assert_eq!(game.artillery_status(GUN).unwrap().combat, Some(combat));
        game.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![attacker],
            target,
        });
        assert_eq!(
            game.engagement_for_unit(GUN),
            Some(game.active_combat_at(target).unwrap())
        );
        released(&game, combat);
    }
}

#[test]
fn partial_withdrawal_and_final_pulse_rout_release_only_unrepresented_support() {
    let (mut game, combat) = shared_battle();
    let mut other = game.clone();
    other.withdraw_offensive_attacker(combat, ALLY);
    assert_eq!(other.artillery_status(GUN).unwrap().combat, Some(combat));
    let mut withdrawn = game.clone();
    withdrawn.withdraw_offensive_attacker(combat, SUPPORTED);
    released(&withdrawn, combat);
    game.units
        .get_mut(&SUPPORTED)
        .unwrap()
        .set_combat_state_for_test(
            Organisation::new(1),
            Strength::new(99),
            UnitDisposition::Active,
        );
    game.advance_ticks(4);
    assert_eq!(game.engagement_for_unit(SUPPORTED), None);
    assert_eq!(game.artillery_status(GUN).unwrap().pulses, 2);
    released(&game, combat);
}
