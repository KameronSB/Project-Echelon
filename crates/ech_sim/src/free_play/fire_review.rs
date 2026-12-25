//! Identical openings for guided and unguided artillery exercises.
use super::intelligence_demo::issue;
use crate::{
    BattalionType, CommandResult, FactionId, FireSupportPolicy, ForcePosture, GameCommand,
    GameState, UnitId,
};
use ech_core::MicroHexCoord;

const GUN: UnitId = UnitId::new(1061);
const INFANTRY: UnitId = UnitId::new(1001);
const APPROACH: MicroHexCoord = MicroHexCoord::new(0, 2);
const TARGET: MicroHexCoord = MicroHexCoord::new(1, 2);
const MARCH_TICKS: u64 = 160;

/// The selected exercise affects the opening only. All subsequent commands
/// and combat use the ordinary Free Play authorities and simulation clock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FireReview {
    Organisation,
    Compare,
    Classes,
    Range,
    Regiment,
    Reserve,
    Ammo,
    Heavy,
    Ai,
    Reload,
}

impl FireReview {
    /// Exact paused start, including the first real four-tick combat pulse.
    #[must_use]
    pub const fn tick(self) -> u64 {
        match self {
            Self::Compare | Self::Ammo | Self::Reload => MARCH_TICKS + 4,
            _ => 0,
        }
    }
}

impl GameState {
    /// Publish a complete opening atomically. No input changes the positions,
    /// battle participants, support decisions or outcome behind the simulation.
    pub fn prepare_fire_review(&mut self, review: FireReview) -> Result<(), String> {
        if self.clock().elapsed().value() != 0
            || self.front_line_orders().len() != 0
            || self.opponent().is_some()
            || self.production.len() != 2
            || self.combats().len() != 0
            || self.battle_groups().next().is_some()
            || !self.player_orders.is_empty()
            || self.active_movement_order_ids().len() != 0
            || self.unit(GUN).and_then(crate::Unit::battalion_type)
                != Some(BattalionType::LightArtillery)
            || self.artillery.records.len() != 12
            || self
                .artillery
                .records
                .values()
                .any(|r| r.policy != FireSupportPolicy::Automatic)
        {
            return Err(
                "Fire review requires fresh Northern Italy Free Play with artillery".into(),
            );
        }
        if review == FireReview::Ai {
            return self.enable_free_play_opponent_v31(FactionId::SideA, ForcePosture::Balanced);
        }
        if review.tick() == 0 {
            return Ok(());
        }
        let mut game = self.clone();
        let actor = game
            .unique_country_for_faction(FactionId::SideA)
            .ok_or("Missing Country A")?;
        let supported = review != FireReview::Compare;
        for id in game.artillery.records.keys().copied().collect::<Vec<_>>() {
            if supported && id == GUN {
                continue;
            }
            let owner = game.unit_country(id).ok_or("Missing artillery owner")?;
            let result = issue(
                &mut game,
                owner,
                GameCommand::SetFireSupportPolicy {
                    unit_id: id,
                    policy: FireSupportPolicy::HoldFire,
                },
            )?;
            if !matches!(result, CommandResult::FireSupportPolicySet { .. }) {
                return Err(format!(
                    "Could not hold artillery {id} for review {result:?}"
                ));
            }
        }
        let march = issue(
            &mut game,
            actor,
            GameCommand::PlayerOrder {
                unit_ids: vec![INFANTRY],
                target: APPROACH,
                append: false,
            },
        )?;
        if !matches!(&march, CommandResult::GroupAreaMove(group)
            if group.assigned.first().is_some_and(|a| a.destination == APPROACH))
        {
            return Err(format!("Could not stage infantry {march:?}"));
        }
        game.advance_ticks(MARCH_TICKS);
        if game.unit(INFANTRY).is_none_or(|u| u.position() != APPROACH) {
            return Err("Infantry missed its assembly time".into());
        }
        if review == FireReview::Ammo {
            // The low initial issue is authored at the end of staging. This
            // avoids a march worth of refills and never edits a delivery.
            let record = game
                .artillery
                .records
                .get_mut(&GUN)
                .ok_or("Missing review gun")?;
            if record.ammunition_spent != 0 || record.ammunition_resupplied != 0 {
                return Err("Review gun has already received or spent ammunition".into());
            }
            // Three points pay for the opening salvo. The normal one-point
            // delivery leaves exactly two for the player's next pulse.
            record.initial_ammunition = 3;
            record.ammunition = record.initial_ammunition;
        }
        let attack = issue(
            &mut game,
            actor,
            GameCommand::PlayerOrder {
                unit_ids: vec![INFANTRY],
                target: TARGET,
                append: false,
            },
        )?;
        let combat = game
            .active_combat_at(TARGET)
            .ok_or_else(|| format!("Infantry engagement not admitted {attack:?}"))?;
        game.advance_ticks(review.tick() - MARCH_TICKS);
        let status = game.artillery_status(GUN).ok_or("Review gun unavailable")?;
        if game.active_combat_at(TARGET) != Some(combat)
            || status.pulses != u64::from(supported)
            || game.fire_support_report(combat).is_some() != supported
            || (review == FireReview::Ammo && status.ammunition != 2)
            || (review == FireReview::Reload && status.combat != Some(combat))
        {
            return Err(format!(
                "Review battle did not produce its expected opening pulse {status:?}"
            ));
        }
        game.validate_artillery_records()?;
        *self = game;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, FormationId,
        RiverCrossingRules, RiverCrossings, build_artillery_northern_italy_free_play,
    };

    fn opening() -> GameState {
        let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
        let rivers =
            RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1())
                .unwrap();
        build_artillery_northern_italy_free_play(data.map, rivers).unwrap()
    }

    #[test]
    #[ignore = "requires Northern Italy V3 assets"]
    fn invalid_designer_targets_cannot_survive_a_snapshot() {
        let mut game = opening();
        game.prepare_fire_review(FireReview::Compare).unwrap();
        let battle = game.active_combat_at(TARGET).unwrap();
        // Deliberately construct stale authority after the opening exchange.
        game.artillery.targets.insert(GUN, battle);
        game.artillery.records.get_mut(&GUN).unwrap().policy = FireSupportPolicy::Preparation;
        assert!(game.validate_fire_targets().is_err());
        assert!(
            crate::FrozenSimulation::capture(&game)
                .and_then(|s| s.validate())
                .is_err()
        );
        let record = game.artillery.records.get_mut(&GUN).unwrap();
        record.policy = FireSupportPolicy::Automatic;
        record.ammunition = 0;
        assert!(game.validate_fire_targets().is_err());
    }

    #[test]
    #[ignore = "requires Northern Italy V3 assets"]
    fn fire_review_real_pulses_use_actual_guns_and_stock() {
        let fresh = opening();
        let owner = fresh.unique_country_for_faction(FactionId::SideA).unwrap();
        for review in [FireReview::Compare, FireReview::Reload, FireReview::Ammo] {
            let mut game = fresh.clone();
            game.prepare_fire_review(review).unwrap();
            let id = game.active_combat_at(TARGET).unwrap();
            let first = game.artillery_status(GUN).unwrap();
            assert_eq!(game.clock().elapsed().value(), review.tick());
            assert_eq!(game.combat(id).unwrap().started_at().value(), MARCH_TICKS);
            if review == FireReview::Compare {
                assert_eq!(first.pulses, 0);
                assert!(game.fire_support_report(id).is_none());
                issue(
                    &mut game,
                    owner,
                    GameCommand::SetFireSupportPolicy {
                        unit_id: GUN,
                        policy: FireSupportPolicy::Priority,
                    },
                )
                .unwrap();
            } else if review == FireReview::Reload {
                assert_eq!(first.pulses, 1);
                assert_eq!(first.combat, Some(id));
                game = crate::FrozenSimulation::capture(&game)
                    .unwrap()
                    .restore_with_supply_environment(
                        game.map().clone(),
                        game.river_crossings().clone(),
                        game.supply_config().unwrap().clone(),
                    )
                    .unwrap();
                assert_eq!(game.artillery_status(GUN).unwrap(), first);
            } else {
                assert_eq!(first.pulses, 1);
                assert_eq!(first.ammunition, 2);
            }
            game.advance_ticks(4);
            let next = game.artillery_status(GUN).unwrap();
            println!(
                "{review:?} {first:?} -> {next:?} {:?}",
                game.fire_support_report(id)
            );
            assert_eq!(next.pulses, first.pulses + 1);
            let report = game.fire_support_report(id).unwrap();
            assert!(report.attack > 0 && report.defence == 0);
            assert_eq!(report.tick, review.tick() + 4);
            if review == FireReview::Ammo {
                assert_eq!(next.unavailable, Some("Insufficient ammunition"));
                game.advance_ticks(4);
                assert_eq!(game.artillery_status(GUN).unwrap().pulses, next.pulses);
            }
            game.validate_artillery_records().unwrap();
            game.validate_combat_indexes().unwrap();
        }
    }

    #[test]
    #[ignore = "requires Northern Italy V3 assets"]
    fn fire_review_independent_reserve_loan_and_heavy_redeployment() {
        let fresh = opening();
        for review in [
            FireReview::Organisation,
            FireReview::Classes,
            FireReview::Range,
            FireReview::Regiment,
        ] {
            let mut untouched = fresh.clone();
            untouched.prepare_fire_review(review).unwrap();
            assert!(untouched == fresh);
        }
        let mut opponent = fresh.clone();
        opponent.prepare_fire_review(FireReview::Ai).unwrap();
        assert_eq!(opponent.opponent().unwrap().faction, FactionId::SideB);
        opponent.advance_ticks(5);
        let reserve_parent = opponent
            .artillery_support_command(UnitId::new(2071))
            .unwrap();
        assert!(opponent.opponent().unwrap().corps.contains(&reserve_parent));
        let side = FactionId::SideA;
        let owner = fresh.unique_country_for_faction(side).unwrap();
        let heavy = UnitId::new(1071);
        let host = FormationId::new(110);
        let mut game = fresh.clone();
        game.prepare_fire_review(FireReview::Reserve).unwrap();
        let preview = game
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: side,
                action: BattleGroupAction::Create {
                    host,
                    name: "Divisional support".into(),
                    loan_units: vec![heavy],
                    duration_ticks: Some(8),
                },
            })
            .unwrap();
        let result = issue(
            &mut game,
            owner,
            GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )
        .unwrap();
        assert!(matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ));
        assert_eq!(game.artillery_support_command(heavy), Some(host));
        game.advance_ticks(8);
        assert_eq!(game.artillery_support_command(heavy), None);
        let mut travel = fresh;
        travel.prepare_fire_review(FireReview::Heavy).unwrap();
        let target = MicroHexCoord::new(-7, 6);
        let result = issue(
            &mut travel,
            owner,
            GameCommand::Redeploy {
                unit_ids: vec![heavy],
                target,
                append: false,
            },
        )
        .unwrap();
        assert!(travel.redeployment(heavy).is_some(), "{result:?}");
        travel.advance_ticks(240);
        assert_eq!(travel.unit(heavy).unwrap().position(), target);
        assert_eq!(
            travel.artillery_status(heavy).unwrap().phase,
            crate::ArtilleryPhase::Ready
        );
    }
}
