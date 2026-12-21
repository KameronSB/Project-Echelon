//! Paused Free Play openings. Both sides deploy through the ordinary country
//! boundary. No unit, contact, estimate or national pool is edited directly.
use super::intelligence_demo::{defend, issue};
use crate::{
    ArmyFormationResult, CommandAssignmentResult, CommandResult, CountryId, FactionId,
    ForcePosture, FormationId, FrontLineCommandResult, FrontLineEdge, GameCommand, GameState,
    HexDirection, IntelligenceResult, OffensivePlanCommandResult, ReserveFormationResult,
};
use ech_core::MicroHexCoord;
use std::ops::RangeInclusive;

const A: FactionId = FactionId::SideA;
const B: FactionId = FactionId::SideB;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StrengthReview {
    Defence,
    Local,
    Recovery,
    Advantage,
    Contact,
    Reserve,
}

impl StrengthReview {
    pub const fn tick(self) -> u64 {
        match self {
            Self::Contact => 8,
            Self::Reserve => 16,
            Self::Recovery => 112,
            Self::Defence | Self::Local | Self::Advantage => 96,
        }
    }
}

impl GameState {
    /// Return the focal Army only after every command has succeeded.
    pub fn prepare_strength_review(
        &mut self,
        review: StrengthReview,
    ) -> Result<FormationId, String> {
        if self.clock().elapsed().value() != 0
            || self.front_line_orders().len() != 0
            || self.opponent().is_some()
            || self.production.len() != 2
        {
            return Err("Force review needs fresh manual Free Play".into());
        }
        let actor = self
            .unique_country_for_faction(A)
            .ok_or("missing Country A")?;
        let other = self
            .unique_country_for_faction(B)
            .ok_or("missing Country B")?;
        let mut staged = self.clone();
        let army = stage(&mut staged, actor, other, review)?;
        staged.refresh_strength();
        *self = staged;
        Ok(army)
    }
}

fn stage(
    game: &mut GameState,
    actor: CountryId,
    other: CountryId,
    review: StrengthReview,
) -> Result<FormationId, String> {
    use StrengthReview::*;
    let (roots, rows, posture): (&[u32], _, _) = match review {
        Defence | Recovery => (&[112, 115], -4..=3, ForcePosture::Preservation),
        Local => (&[112, 115], -5..=3, ForcePosture::Defensive),
        Advantage => (&[110, 130, 140], -3..=0, ForcePosture::Offensive),
        Contact => (&[110, 112, 115], -4..=2, ForcePosture::Balanced),
        Reserve => (&[110, 112, 115, 130], -4..=2, ForcePosture::Balanced),
    };
    let result = issue(
        game,
        actor,
        GameCommand::FormArmy {
            issuing_faction: A,
            subordinate_formations: roots.iter().copied().map(FormationId::new).collect(),
        },
    )?;
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = result
    else {
        return Err(format!("Army creation rejected {result:?}"));
    };
    if review == Reserve {
        let formation = *corps.get(1).ok_or("missing reserve Corps")?;
        let result = issue(
            game,
            actor,
            GameCommand::SetReserveFormation {
                issuing_faction: A,
                owner: army,
                formation,
                designated: true,
            },
        )?;
        if !matches!(result, CommandResult::ReserveFormation(ReserveFormationResult::Updated(id)) if id == formation)
        {
            return Err(format!("Corps reserve rejected {result:?}"));
        }
    }
    let source = defend(game, actor, army, rows)?;
    let result = issue(
        game,
        actor,
        GameCommand::SetForcePosture {
            issuing_faction: A,
            formation: army,
            posture,
        },
    )?;
    if result != CommandResult::Intelligence(IntelligenceResult::Configured) {
        return Err(format!("Posture rejected {result:?}"));
    }
    match review {
        Defence | Recovery | Contact => {
            // Give the inferior Army a genuine additional opposing contact
            // position. Its strength review should not depend on a surplus
            // enemy Battalion drifting out of its assigned rear sector.
            let north = if review == Contact { -4 } else { -5 };
            oppose(game, other, 210, north..=-1)?;
            oppose(game, other, 230, 0..=3)?;
        }
        Local => {
            // Retain the exposed northern flank, with a stronger defended
            // stretch alongside it to contrast local and aggregate estimates.
            oppose(game, other, 210, -4..=0)?;
            oppose(game, other, 230, 1..=4)?;
        }
        Advantage => {
            oppose(game, other, 212, -3..=0)?;
            let result = issue(
                game,
                actor,
                GameCommand::CreateOffensivePlan {
                    issuing_faction: A,
                    source,
                    objective_cells: (-3..=0).map(|r| MicroHexCoord::new(3, r)).collect(),
                },
            )?;
            if !matches!(
                result,
                CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(_))
            ) {
                return Err(format!("Objective rejected {result:?}"));
            }
        }
        Reserve => {}
    }
    if review == Recovery {
        game.advance_ticks(96);
        let corps = *corps.first().ok_or("missing receiving Corps")?;
        let command = game
            .preview_command_transfer(actor, &[FormationId::new(110)], Some(corps))
            .map_err(|e| format!("Reinforcement unavailable {e:?}"))?;
        let result = issue(game, actor, command)?;
        if !matches!(
            result,
            CommandResult::CommandAssignment(CommandAssignmentResult::Transferred { .. })
        ) {
            return Err(format!("Transfer rejected {result:?}"));
        }
    }
    game.advance_ticks(review.tick().saturating_sub(game.clock().elapsed().value()));
    Ok(army)
}

fn oppose(
    game: &mut GameState,
    other: CountryId,
    id: u32,
    rows: RangeInclusive<i32>,
) -> Result<(), String> {
    let edges = rows
        .flat_map(|r| {
            let cell = MicroHexCoord::new(1, r);
            [
                FrontLineEdge::new(cell, MicroHexCoord::new(0, r), HexDirection::West),
                FrontLineEdge::new(cell, MicroHexCoord::new(0, r + 1), HexDirection::SouthWest),
            ]
        })
        .collect();
    let result = issue(
        game,
        other,
        GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: B,
            commanding_formation: FormationId::new(id),
            edges,
        },
    )?;
    if !matches!(
        result,
        CommandResult::FrontLineOrder(FrontLineCommandResult::Created { .. })
    ) {
        return Err(format!("Opposing deployment rejected {result:?}"));
    }
    Ok(())
}
