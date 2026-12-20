//! Ordinary, paused Free Play openings. No placement or planner state is edited.
use super::intelligence_demo::{defend, issue};
use crate::{
    ArmyFormationResult, CommandAssignmentRejection, CommandAssignmentResult, CommandResult,
    CorpsCreationResult, CountryId, FREE_PLAY_SCENARIO_ID, FactionId, FormationId,
    FrozenSimulation, GameCommand, GameState, HexDirection, RelocationCommandResult,
    RelocationPlanId, RelocationRequest, SaveMetadata, UnitId, decode_save, encode_save,
    free_play_content_fingerprint, free_play_supply_config, map_fingerprint,
};
use ech_core::MicroHexCoord;

const SIDE: FactionId = FactionId::SideA;
const FIRST: FormationId = FormationId::new(110);
const SECOND: FormationId = FormationId::new(130);
const ANCHOR: MicroHexCoord = MicroHexCoord::new(-7, 6);
const FULL: MicroHexCoord = MicroHexCoord::new(-8, -3);

/// The CLI and the review browser share these openings and stop times.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarchReview {
    ReleaseFront,
    JoinSector,
    ArmyMarch,
    LocalAdvance,
    PhysicalHeadquarters,
    DirectDivision,
    DirectBrigade,
    DirectRegiment,
    OrganicRegiment,
    Repeat,
    ArmyAllocation,
    ChangeCorps,
    PendingHandoff,
    Intact,
    Obstacle,
    Congestion,
    Protected,
    Split,
    Partial,
    Override,
    Transfer,
    Reload,
    Two,
    Headquarters,
}

impl MarchReview {
    pub const fn tick(self) -> u64 {
        match self {
            Self::Intact
            | Self::ReleaseFront
            | Self::JoinSector
            | Self::ArmyMarch
            | Self::LocalAdvance
            | Self::Protected
            | Self::Obstacle
            | Self::PhysicalHeadquarters
            | Self::DirectDivision
            | Self::DirectBrigade
            | Self::DirectRegiment
            | Self::OrganicRegiment
            | Self::ArmyAllocation
            | Self::ChangeCorps => 0,
            Self::Repeat | Self::PendingHandoff => 12,
            Self::Congestion => 96,
            Self::Split => 90,
            Self::Partial => 192,
            Self::Headquarters => 24,
            Self::Override | Self::Transfer | Self::Reload | Self::Two => 12,
        }
    }

    /// A draft opens on this cell. Other openings inspect an accepted order.
    pub const fn draft(self) -> Option<MicroHexCoord> {
        match self {
            Self::Intact | Self::Protected | Self::Transfer | Self::ReleaseFront => Some(ANCHOR),
            Self::LocalAdvance => Some(MicroHexCoord::new(1, 2)),
            Self::Obstacle => Some(MicroHexCoord::new(-12, 12)),
            Self::Congestion => Some(FULL),
            _ => None,
        }
    }
}

impl GameState {
    /// Stage on a copy so even failed setup commands leave Free Play intact.
    pub fn prepare_march_review(&mut self, review: MarchReview) -> Result<FormationId, String> {
        if self.clock().elapsed().value() != 0
            || self.front_line_orders().len() != 0
            || self.opponent().is_some()
            || self.production.len() != 2
            || self.relocation_plans().next().is_some()
        {
            return Err("March review requires fresh manual Free Play".into());
        }
        let actor = self
            .unique_country_for_faction(SIDE)
            .ok_or("missing Country A")?;
        let mut game = self.clone();
        let focus = stage(&mut game, actor, review)?;
        *self = game;
        Ok(focus)
    }
}

fn stage(
    game: &mut GameState,
    actor: CountryId,
    review: MarchReview,
) -> Result<FormationId, String> {
    use MarchReview::*;
    match review {
        ReleaseFront => {
            defend(game, actor, FIRST, -4..=3)?;
        }
        LocalAdvance => {}
        JoinSector | ArmyMarch => {
            let result = issue(
                game,
                actor,
                GameCommand::FormArmy {
                    issuing_faction: SIDE,
                    subordinate_formations: vec![
                        FIRST,
                        SECOND,
                        FormationId::new(115),
                        FormationId::new(112),
                    ],
                },
            )?;
            let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result
            else {
                return Err(format!("Cannot form the review Army · {result:?}"));
            };
            if review == ArmyMarch {
                return Ok(army);
            }
            defend(game, actor, army, -6..=6)?;
            return Ok(FormationId::new(140));
        }
        PhysicalHeadquarters | DirectDivision => {}
        DirectBrigade => return Ok(FormationId::new(115)),
        DirectRegiment => return Ok(FormationId::new(112)),
        OrganicRegiment => return Ok(FormationId::new(111)),
        Repeat => {
            march(game, actor, FIRST, ANCHOR)?;
            game.advance_ticks(review.tick());
        }
        ArmyAllocation | ChangeCorps | PendingHandoff => {
            let incoming = FormationId::new(140);
            let result = issue(
                game,
                actor,
                GameCommand::FormArmy {
                    issuing_faction: SIDE,
                    subordinate_formations: vec![
                        FIRST,
                        FormationId::new(112),
                        FormationId::new(115),
                        SECOND,
                    ],
                },
            )?;
            let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) =
                result
            else {
                return Err(format!("Army setup failed {result:?}"));
            };
            if corps.len() != 2 {
                return Err("Review requires two existing Corps".into());
            }
            if review == ArmyAllocation {
                return Ok(incoming);
            }
            let (formation, target) = if review == ChangeCorps {
                (incoming, Some(army))
            } else {
                march(game, actor, FIRST, ANCHOR)?;
                game.advance_ticks(review.tick());
                (FIRST, None)
            };
            let order = game
                .preview_rapid_assignment(actor, &[formation], target)
                .map_err(|error| error.to_string())?;
            let result = issue(game, actor, order.command)?;
            match (review, result) {
                (ChangeCorps, CommandResult::Handoff(crate::HandoffResult::Completed(_)))
                | (PendingHandoff, CommandResult::Handoff(crate::HandoffResult::Pending(..))) => {
                    return Ok(formation);
                }
                (_, other) => return Err(format!("Unexpected handoff result {other:?}")),
            }
        }
        Intact | Obstacle => {}
        Protected => individual(game, actor, 1001, MicroHexCoord::new(-3, 4))?,
        Congestion => {
            for unit in 1020..=1023 {
                individual(game, actor, unit, FULL)?;
            }
            game.advance_ticks(review.tick());
            if game.occupants_at(FULL).len() != crate::MAX_UNITS_PER_HEX {
                return Err("Approach did not fill the target stack".into());
            }
        }
        Headquarters => {
            let result = issue(
                game,
                actor,
                GameCommand::FormArmy {
                    issuing_faction: SIDE,
                    subordinate_formations: vec![FIRST, SECOND],
                },
            )?;
            let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result
            else {
                return Err(format!("Army creation failed {result:?}"));
            };
            defend(game, actor, army, 11..=14)?;
            game.advance_ticks(review.tick());
            return Ok(army);
        }
        Split | Partial | Override | Transfer | Reload | Two => {
            if review == Partial {
                individual(game, actor, 1001, MicroHexCoord::new(-3, 4))?;
            }
            let plan = march(game, actor, FIRST, ANCHOR)?;
            if review == Two {
                march(game, actor, SECOND, MicroHexCoord::new(-10, -6))?;
            }
            game.advance_ticks(review.tick());
            match review {
                Override => individual(game, actor, 1001, MicroHexCoord::new(-3, -6))?,
                Transfer => transfer(game, actor, plan)?,
                Reload => reload(game)?,
                _ => {}
            }
        }
    }
    Ok(FIRST)
}

fn individual(
    game: &mut GameState,
    actor: CountryId,
    id: u32,
    destination: MicroHexCoord,
) -> Result<(), String> {
    let result = issue(
        game,
        actor,
        GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(id),
            destination,
        },
    )?;
    if !matches!(result, CommandResult::MovementPlanReplaced { .. }) {
        return Err(format!("Direct order failed {result:?}"));
    }
    Ok(())
}

fn march(
    game: &mut GameState,
    actor: CountryId,
    formation: FormationId,
    hq_destination: MicroHexCoord,
) -> Result<RelocationPlanId, String> {
    let review = game
        .preview_formation_march(RelocationRequest {
            issuing_faction: SIDE,
            formation,
            hq_destination,
            facing: HexDirection::East,
        })
        .map_err(|e| e.to_string())?;
    let result = issue(
        game,
        actor,
        GameCommand::MarchFormation {
            review: Box::new(review),
        },
    )?;
    match result {
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) => {
            Ok(plan_id)
        }
        _ => Err(format!("March failed {result:?}")),
    }
}

fn transfer(
    game: &mut GameState,
    actor: CountryId,
    plan_id: RelocationPlanId,
) -> Result<(), String> {
    let result = issue(
        game,
        actor,
        GameCommand::CreateCorps {
            issuing_faction: SIDE,
            subordinate_formations: vec![SECOND, FormationId::new(140)],
        },
    )?;
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result else {
        return Err(format!("Corps creation failed {result:?}"));
    };
    // Reparenting must never be an implicit cancellation.
    let preview = |g: &GameState| g.preview_command_transfer(actor, &[FIRST], Some(corps_id));
    if !matches!(
        preview(game),
        Err(CommandAssignmentRejection::RelocationConflict(FIRST))
    ) {
        return Err(format!(
            "Expected a relocation conflict, got {:?}",
            preview(game)
        ));
    }
    let result = issue(
        game,
        actor,
        GameCommand::CancelFormationRelocation {
            issuing_faction: SIDE,
            plan_id,
        },
    )?;
    if !matches!(
        result,
        CommandResult::FormationRelocation(RelocationCommandResult::Cancelled { .. })
    ) {
        return Err(format!("Release failed {result:?}"));
    }
    let command = preview(game).map_err(|e| format!("Transfer unavailable {e:?}"))?;
    let result = issue(game, actor, command)?;
    if !matches!(
        result,
        CommandResult::CommandAssignment(CommandAssignmentResult::Transferred { .. })
    ) {
        return Err(format!("Transfer failed {result:?}"));
    }
    Ok(())
}

fn reload(game: &mut GameState) -> Result<(), String> {
    let meta = SaveMetadata {
        name: "Division march".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        player_faction: Some(SIDE),
        map_fingerprint: map_fingerprint(game.map()),
        content_fingerprint: free_play_content_fingerprint(),
        objective_demo: None,
    };
    let snapshot = FrozenSimulation::capture(game).map_err(|e| format!("March snapshot {e:?}"))?;
    let bytes = encode_save(&meta, &snapshot).map_err(|e| format!("March encode {e:?}"))?;
    let (_, loaded) = decode_save(&bytes).map_err(|e| format!("March decode {e:?}"))?;
    *game = loaded
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            free_play_supply_config(),
        )
        .map_err(|e| format!("March restore {e:?}"))?;
    Ok(())
}
