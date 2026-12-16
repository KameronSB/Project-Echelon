//! Reproducible player input streams. Never author a projection or a battle result.
use super::*;
use crate::{
    ArmyDelegation, FrontageMissionKind, FrontageMissionRequest, FrontageMissionResult,
    FrontageRole, OffensiveRecoveryResult,
};

const SIDE: FactionId = FactionId::SideA;

fn delegation(game: &GameState) -> Result<&ArmyDelegation, String> {
    game.front_line_orders()
        .find_map(|line| game.army_delegation(line.id()))
        .ok_or_else(|| "The review Army has no delegated front".into())
}

pub(super) fn assign(
    game: &mut GameState,
    actor: CountryId,
    kind: FrontageMissionKind,
) -> Result<(), String> {
    assign_independent(game, actor, kind, FormationId::new(140))
}

pub(super) fn assign_independent(
    game: &mut GameState,
    actor: CountryId,
    kind: FrontageMissionKind,
    owner: FormationId,
) -> Result<(), String> {
    let source = delegation(game)?.source;
    let role = match kind {
        FrontageMissionKind::HoldSecondary => FrontageRole::SecondaryOpen,
        FrontageMissionKind::Contain | FrontageMissionKind::Reduce => FrontageRole::HostilePocket,
    };
    let component = game
        .frontage_responsibilities(source)
        .into_iter()
        .find(|entry| entry.kind == role && entry.assigned == 0)
        .ok_or_else(|| format!("No current {role:?} for this opening"))?
        .component;
    let generation = game
        .committed_frontage_topology(source)
        .ok_or("Frontage is still pending")?
        .generation;
    let preview = game
        .preview_frontage_mission(FrontageMissionRequest {
            source,
            generation,
            component,
            owner,
            kind,
        })
        .map_err(|reason| reason.to_string())?;
    let result = issue(
        game,
        actor,
        GameCommand::AssignFrontageMission {
            issuing_faction: SIDE,
            preview: Box::new(preview),
        },
    )?;
    match result {
        CommandResult::FrontageMission(FrontageMissionResult::Assigned(_)) => Ok(()),
        _ => Err(format!("Independent mission rejected {result:?}")),
    }
}

pub(super) fn recover(game: &mut GameState, actor: CountryId) -> Result<(), String> {
    let plan = delegation(game)?.offensive.ok_or("Missing Milan plan")?;
    let stamp = game
        .offensive_recovery_preview(plan)
        .and_then(|preview| preview.recommended)
        .ok_or("No admissible response at Milan")?;
    let result = issue(
        game,
        actor,
        GameCommand::RecoverOffensivePlan {
            issuing_faction: SIDE,
            stamp,
        },
    )?;
    match result {
        CommandResult::OffensiveRecovery(OffensiveRecoveryResult::Applied(_)) => Ok(()),
        _ => Err(format!("Milan response rejected {result:?}")),
    }
}

/// The independent Regiment walks to the real map edge. A different command
/// takes the detached span. Neither joins the Army's Corps.
pub(super) fn northern_split(game: &mut GameState, actor: CountryId) -> Result<(), String> {
    let result = issue(
        game,
        actor,
        GameCommand::FormArmy {
            issuing_faction: SIDE,
            subordinate_formations: [110, 115, 130].map(FormationId::new).to_vec(),
        },
    )?;
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result else {
        return Err(format!("Northern Army creation rejected {result:?}"));
    };
    defend(game, actor, army, -20..=-11)?;
    let unit_id = crate::UnitId::new(1012);
    for (q, r) in [(0, -18), (1, -18), (2, -19), (3, -20), (3, -21), (3, -22)] {
        let destination = MicroHexCoord::new(q, r);
        let result = issue(
            game,
            actor,
            GameCommand::IssueAdvanceTo {
                unit_id,
                destination,
                append: false,
            },
        )?;
        if !matches!(result, CommandResult::DestinationIntentSet { .. }) {
            return Err(format!("Northern approach rejected {result:?}"));
        }
        let arrived = (0..192).any(|_| {
            game.advance_one_tick();
            game.unit(unit_id)
                .is_some_and(|u| u.position() == destination)
        });
        if !arrived {
            return Err(format!(
                "Could not reach ({q}, {r}) on the northern approach"
            ));
        }
        game.advance_one_tick();
    }
    assign(game, actor, FrontageMissionKind::HoldSecondary)
}
