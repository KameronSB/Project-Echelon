//! Paused openings for the mixed Northern Italy exercises. Preparation never
//! edits a position, country, observation, battle or reporting link directly.
use super::intelligence_demo::issue;
use crate::{
    ArmyFormationResult, BattalionType, CommandResult, FactionId, FormationId, GameCommand,
    GameState, StrengthReview, UnitId,
};
use ech_core::MicroHexCoord;

const PLAIN: MicroHexCoord = MicroHexCoord::new(-1, -9);
const MOUNTAIN: MicroHexCoord = MicroHexCoord::new(-2, 0);

/// The guided and unassisted exercises start with identical orders.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoleReview {
    Mobility,
    Terrain,
    Recon,
    Armour,
    Division,
    Loan,
    Transport,
    Transfer,
}

impl GameState {
    /// Stage through ordinary country commands. Publish only a complete opening.
    pub fn prepare_role_review(&mut self, review: RoleReview) -> Result<(), String> {
        let side = FactionId::SideA;
        if self.clock().elapsed().value() != 0
            || self.front_line_orders().len() != 0
            || self.opponent().is_some()
            || self.production.len() != 2
            || self.active_movement_order_ids().len() != 0
            || self
                .unit(UnitId::new(1004))
                .and_then(crate::Unit::battalion_type)
                != Some(BattalionType::LightArmour)
        {
            return Err("Role review requires fresh mixed Northern Italy Free Play".into());
        }
        let actor = self
            .unique_country_for_faction(side)
            .ok_or("Missing Country A")?;
        if matches!(
            review,
            RoleReview::Division | RoleReview::Loan | RoleReview::Transport
        ) {
            return Ok(());
        }
        let mut game = self.clone();
        match review {
            RoleReview::Mobility => {
                // Parallel lanes of five plains edges to a common endpoint.
                march(&mut game, 1002, MicroHexCoord::new(-2, -4))?;
                march(&mut game, 1008, MicroHexCoord::new(-1, -4))?;
                game.advance_ticks(80);
                march(&mut game, 1008, PLAIN)?;
            }
            RoleReview::Terrain => march(&mut game, 1005, MOUNTAIN)?,
            RoleReview::Recon => {
                let army = game.prepare_strength_review(StrengthReview::Contact)?;
                game.advance_ticks(44);
                if game
                    .strength_report(army)
                    .is_none_or(|report| report.enemy.recon_cells == 0)
                {
                    return Err("The reconnaissance screen has not yet reported.".into());
                }
            }
            RoleReview::Armour => {
                march(&mut game, 1004, MicroHexCoord::new(0, 2))?;
                game.advance_ticks(80);
            }
            RoleReview::Transfer => {
                // The review identifies the two newly allocated single-Corps Armies.
                for (roots, parent, child) in
                    [([110, 112], 20049, 20050), ([130, 140], 20051, 20052)]
                {
                    let result = issue(
                        &mut game,
                        actor,
                        GameCommand::FormArmy {
                            issuing_faction: side,
                            subordinate_formations: roots.map(FormationId::new).to_vec(),
                        },
                    )?;
                    if !matches!(&result, CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. })
                        if *army == FormationId::new(parent) && corps.as_slice() == [FormationId::new(child)])
                    {
                        return Err(format!("Could not create a single-Corps Army {result:?}"));
                    }
                }
            }
            RoleReview::Division | RoleReview::Loan | RoleReview::Transport => {}
        }
        *self = game;
        Ok(())
    }
}

pub(super) fn march(game: &mut GameState, id: u32, target: MicroHexCoord) -> Result<(), String> {
    let country = game
        .unique_country_for_faction(FactionId::SideA)
        .ok_or("Missing Country A")?;
    let result = issue(
        game,
        country,
        GameCommand::PlayerOrder {
            unit_ids: vec![UnitId::new(id)],
            target,
            append: false,
        },
    )?;
    if !matches!(&result, CommandResult::GroupAreaMove(group)
        if group.assigned.first().is_some_and(|entry| entry.destination == target))
    {
        return Err(format!("Review march failed {result:?}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, RiverCrossingRules,
        RiverCrossings, build_mixed_northern_italy_free_play,
    };

    fn fresh() -> GameState {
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
        build_mixed_northern_italy_free_play(data.map, rivers).unwrap()
    }

    #[test]
    #[ignore = "requires installed Northern Italy V3 terrain"]
    fn specialised_roles_mobility_and_terrain_use_equal_length_routes() {
        let fresh = fresh();
        for (review, leader, follower, destination) in [
            (RoleReview::Mobility, 1002, 1008, PLAIN),
            (RoleReview::Terrain, 1003, 1005, MOUNTAIN),
        ] {
            let mut game = fresh.clone();
            game.prepare_role_review(review).unwrap();
            march(&mut game, leader, destination).unwrap();
            let route = |id| {
                game.order(UnitId::new(id))
                    .unwrap()
                    .active_route()
                    .unwrap()
                    .route()
            };
            let a = route(leader);
            let b = route(follower);
            assert_eq!(a.path().len(), b.path().len());
            assert!(a.total_duration() < b.total_duration());
            if review == RoleReview::Mobility {
                assert!(a.path().iter().chain(b.path()).all(|&p| {
                    game.map().get(p).unwrap().terrain() == ech_core::TerrainClass::Plains
                }));
            } else {
                assert_eq!(
                    game.map().get(destination).unwrap().terrain(),
                    ech_core::TerrainClass::Mountains
                );
            }
            let first = a.total_duration().value();
            let last = b.total_duration().value();
            println!(
                "{review:?} {} edges in {first} and {last} ticks",
                a.path().len() - 1
            );
            game.advance_ticks(first);
            assert_eq!(
                game.unit(UnitId::new(leader)).unwrap().position(),
                destination
            );
            assert_ne!(
                game.unit(UnitId::new(follower)).unwrap().position(),
                destination
            );
            game.advance_ticks(last - first);
            assert_eq!(
                game.unit(UnitId::new(follower)).unwrap().position(),
                destination
            );
        }
    }

    #[test]
    #[ignore = "requires installed Northern Italy V3 terrain"]
    fn specialised_roles_armour_division_and_transport_use_real_orders() {
        let fresh = fresh();
        let country = fresh.unique_country_for_faction(FactionId::SideA).unwrap();
        for review in [RoleReview::Division, RoleReview::Transport] {
            let mut game = fresh.clone();
            game.prepare_role_review(review).unwrap();
            let unit_ids = game.player_order_units(FormationId::new(110));
            let target = MicroHexCoord::new(-7, if review == RoleReview::Division { 8 } else { 6 });
            let command = if review == RoleReview::Division {
                GameCommand::PlayerOrder {
                    unit_ids,
                    target,
                    append: false,
                }
            } else {
                GameCommand::Redeploy {
                    unit_ids,
                    target,
                    append: false,
                }
            };
            let CommandResult::GroupAreaMove(group) = issue(&mut game, country, command).unwrap()
            else {
                panic!("expected group move")
            };
            assert_eq!(group.assigned.len(), 10);
            assert!(group.unassigned.is_empty());
            assert!(
                group
                    .assigned
                    .iter()
                    .all(|a| game.order(a.unit_id).unwrap().march_pace() == Some([6, 10, 24]))
            );
            game.advance_ticks(240);
            for a in group.assigned {
                assert_eq!(game.unit(a.unit_id).unwrap().position(), a.destination);
                assert!(game.has_player_order(a.unit_id));
            }
            game.validate_movement_order_index().unwrap();
        }
        let mut game = fresh;
        game.prepare_role_review(RoleReview::Armour).unwrap();
        let target = MicroHexCoord::new(1, 2);
        let armour = UnitId::new(1004);
        assert_eq!(game.occupants_at(target), &[UnitId::new(2004)]);
        issue(
            &mut game,
            country,
            GameCommand::PlayerOrder {
                unit_ids: vec![armour],
                target,
                append: false,
            },
        )
        .unwrap();
        assert!(game.active_combat_at(target).is_some());
        game.advance_ticks(80);
        assert_eq!(game.unit(armour).unwrap().position(), target);
        game.validate_combat_indexes().unwrap();
    }

    #[test]
    #[ignore = "requires installed Northern Italy V3 terrain"]
    fn specialised_roles_loan_and_transfer_admit_at_country_boundary() {
        let mut game = fresh();
        let side = FactionId::SideA;
        let country = game.unique_country_for_faction(side).unwrap();
        let mut transfer = game.clone();
        transfer.prepare_role_review(RoleReview::Transfer).unwrap();
        let corps = FormationId::new(20050);
        let new_army = FormationId::new(20051);
        let command = transfer
            .preview_command_transfer(country, &[corps], Some(new_army))
            .unwrap();
        issue(&mut transfer, country, command).unwrap();
        assert_eq!(
            transfer
                .oob()
                .effective_parent(corps, transfer.clock().elapsed())
                .unwrap()
                .id(),
            new_army
        );
        game.prepare_role_review(RoleReview::Loan).unwrap();
        let host = FormationId::new(110);
        let scout = UnitId::new(1020);
        let submit = |game: &mut GameState, action| {
            let preview = game
                .preview_battle_group(&BattleGroupRequest {
                    issuing_faction: side,
                    action,
                })
                .unwrap();
            issue(
                game,
                country,
                GameCommand::ApplyBattleGroup {
                    approved_handoffs: preview.required_handoffs.clone(),
                    preview: Box::new(preview),
                },
            )
            .unwrap()
        };
        assert!(!game.player_order_units(host).contains(&scout));
        let CommandResult::BattleGroup(BattleGroupCommandResult::Created { group_id }) = submit(
            &mut game,
            BattleGroupAction::Create {
                host,
                name: "Recon detachment".into(),
                loan_units: vec![scout],
                duration_ticks: None,
            },
        ) else {
            panic!("expected loan")
        };
        assert!(game.player_order_units(host).contains(&scout));
        submit(&mut game, BattleGroupAction::Dissolve { group_id });
        assert!(!game.player_order_units(host).contains(&scout));
    }
}
