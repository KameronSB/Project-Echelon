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
    /// Full 18-Battalion Corps at its assembly with an authored front still to draw.
    HoldFront,
    ActiveTransfer,
    HeldTransfer,
    IdleArmy,
    MultiRoot,
    /// Two independently commanded Corps, one defending and one holding a reserve.
    ActiveCorps,
    /// The 2nd Division reports to the Corps responsible for a distant sector.
    SecondDivision,
    TacticalRegiment,
    TacticalBrigade,
    TacticalContact,
    /// Two independently marching Divisions ready for reviewed Corps creation.
    TacticalLive,
    /// An idle Corps ready for rapid frontline drawing.
    TacticalBorder,
    /// Two independent Armies ready for Army Group creation and reporting.
    TacticalGroup,
    /// The four-command Piacenza frontage at tick 600.
    TacticalPiacenza,
    /// An independent Regiment ready for a deeper player-directed advance.
    TacticalAdvance,
    /// Take a vacant border cell.
    V12Vacant,
    /// Win a defended point.
    V12Defended,
    /// Request an attack through Corps 2.
    V12Piacenza,
    /// Advance across several lanes.
    V12Broad,
    /// Concentrate and guard the flanks.
    V12Penetrate,
    /// Review a target outside the sector.
    V12Review,
    /// Lend Battalions and return them.
    V12Loan,
    /// Transfer a marching Division.
    V12Transfer,
    /// An ordinary march to compare against a player-issued redeployment.
    TransportComparison,
    /// An opposing Battalion has orders to occupy the destination.
    TransportInterception,
    /// A temporary Battalion loan already serves the selected Division.
    TransportGroup,
}

impl MarchReview {
    pub const fn tick(self) -> u64 {
        match self {
            Self::V12Vacant
            | Self::V12Defended
            | Self::V12Broad
            | Self::V12Penetrate
            | Self::TransportComparison
            | Self::TransportInterception
            | Self::TransportGroup => 0,
            Self::V12Loan => 48,
            Self::V12Piacenza | Self::V12Review => 600,
            Self::V12Transfer => 12,
            Self::TacticalRegiment => 0,
            Self::TacticalBrigade => 40,
            Self::TacticalContact => 82,
            Self::TacticalLive => 12,
            Self::TacticalPiacenza => 600,
            Self::TacticalBorder | Self::TacticalGroup | Self::TacticalAdvance => 0,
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
            | Self::ChangeCorps
            | Self::MultiRoot => 0,
            Self::Repeat | Self::PendingHandoff | Self::ActiveTransfer | Self::ActiveCorps => 12,
            Self::HoldFront | Self::HeldTransfer | Self::IdleArmy | Self::SecondDivision => 600,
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
        TacticalRegiment | TacticalAdvance => return Ok(FormationId::new(112)),
        V12Vacant => return Ok(FormationId::new(112)),
        V12Defended | V12Broad | V12Penetrate => return Ok(FIRST),
        TransportComparison => {
            // Both Battalions start seven steps from the same friendly hex.
            // Leave the second order entirely to the player.
            individual(game, actor, 1008, ANCHOR)?;
        }
        TransportInterception => {
            let target = MicroHexCoord::new(0, 2);
            let opponent = game
                .unique_country_for_faction(SIDE.opposite())
                .ok_or("Missing Country B")?;
            let result = issue(
                game,
                opponent,
                GameCommand::PlayerOrder {
                    unit_ids: vec![UnitId::new(2004)],
                    target,
                    append: false,
                },
            )?;
            if !matches!(&result, CommandResult::GroupAreaAdvance(group)
                if group.assigned.iter().any(|a| a.destination == target))
            {
                return Err(format!("Interception order failed {result:?}"));
            }
        }
        TransportGroup => {
            let preview = game
                .preview_battle_group(&crate::BattleGroupRequest {
                    issuing_faction: SIDE,
                    action: crate::BattleGroupAction::Create {
                        host: FIRST,
                        name: "1st Division detachment".into(),
                        loan_units: vec![UnitId::new(1020)],
                        duration_ticks: None,
                    },
                })
                .map_err(|e| format!("Cannot stage the loan {e:?}"))?;
            let result = issue(
                game,
                actor,
                GameCommand::ApplyBattleGroup {
                    approved_handoffs: preview.required_handoffs.clone(),
                    preview: Box::new(preview),
                },
            )?;
            if !matches!(
                result,
                CommandResult::BattleGroup(crate::BattleGroupCommandResult::Created { .. })
            ) {
                return Err(format!("Cannot create the review battle group {result:?}"));
            }
        }
        V12Loan => {
            let hq = |id| {
                game.oob()
                    .formation(id)
                    .and_then(|f| f.hq_unit())
                    .ok_or("Missing loan review HQ")
            };
            let host = hq(FIRST)?;
            let other = hq(FormationId::new(115))?;
            let destination = game.unit(host).ok_or("Missing Division HQ")?.position();
            individual(game, actor, other.value(), destination)?;
            game.advance_ticks(review.tick());
            if ![host, other]
                .iter()
                .all(|id| game.occupants_at(destination).contains(id))
            {
                return Err("The two loan review headquarters did not assemble.".into());
            }
            return Ok(SECOND);
        }
        V12Transfer => {
            create_corps(
                game,
                actor,
                [FIRST, FormationId::new(112), FormationId::new(115)],
            )?;
            create_corps(game, actor, [SECOND, FormationId::new(140)])?;
            player_march(game, actor, FIRST)?;
            game.advance_ticks(review.tick());
            if game
                .formation_relocation(FIRST)
                .is_none_or(|plan| plan.status != crate::RelocationStatus::Moving)
            {
                return Err("The selected Division must still be marching.".into());
            }
            return Ok(FIRST);
        }
        V12Piacenza | V12Review => {
            let first = create_corps(game, actor, [FIRST, SECOND])?;
            let selected = FormationId::new(140);
            let second = create_corps(
                game,
                actor,
                [FormationId::new(112), FormationId::new(115), selected],
            )?;
            let result = issue(
                game,
                actor,
                GameCommand::FormArmy {
                    issuing_faction: SIDE,
                    subordinate_formations: vec![first, second],
                },
            )?;
            let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result
            else {
                return Err(format!("Piacenza Army setup failed {result:?}"));
            };
            defend(game, actor, army, -6..=5)?;
            game.advance_ticks(review.tick());
            let line = game
                .front_line_order_for_formation(second)
                .ok_or("Missing Corps 2 delegation")?;
            let effective = game
                .committed_effective_front_line_result(line.id())
                .ok_or("Unresolved Corps 2 front")?;
            let sectors = game
                .front_line_subordinate_sector_partition_for_effective(line.id(), effective)
                .ok_or("Missing Corps 2 sectors")?
                .map_err(|reason| format!("Corps allocation failed {reason:?}"))?;
            if !sectors.sectors().iter().any(|sector| {
                sector.direct_subordinate() == selected
                    && sectors
                        .positions_for_sector(*sector)
                        .is_some_and(|cells| cells.contains(&MicroHexCoord::new(0, 1)))
            }) {
                return Err("The 3rd Division should hold the Piacenza sector.".into());
            }
            return Ok(selected);
        }
        TacticalLive => {
            let batch = game.preview_player_marches(&[FIRST, SECOND], SIDE, ANCHOR, false, None)?;
            let result = issue(game, actor, batch.command())?;
            if !matches!(
                result,
                CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
            ) {
                return Err(format!("Live march setup failed {result:?}"));
            }
            game.advance_ticks(review.tick());
            if [FIRST, SECOND].into_iter().any(|owner| {
                game.formation_relocation(owner)
                    .is_none_or(|plan| plan.status != crate::RelocationStatus::Moving)
            }) {
                return Err("Expected both Divisions to be moving.".into());
            }
            return Ok(FIRST);
        }
        TacticalBorder => return create_corps(game, actor, [FIRST, SECOND]),
        TacticalGroup => {
            let mut armies = Vec::new();
            for roots in [
                vec![FIRST, SECOND],
                vec![
                    FormationId::new(112),
                    FormationId::new(115),
                    FormationId::new(140),
                ],
            ] {
                let result = issue(
                    game,
                    actor,
                    GameCommand::FormArmy {
                        issuing_faction: SIDE,
                        subordinate_formations: roots,
                    },
                )?;
                let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) =
                    result
                else {
                    return Err(format!("Army group review setup failed {result:?}"));
                };
                armies.push(army);
            }
            return armies
                .first()
                .copied()
                .ok_or_else(|| "Missing first Army".into());
        }
        TacticalPiacenza => {
            let corps = create_corps(
                game,
                actor,
                [FIRST, FormationId::new(112), FormationId::new(115), SECOND],
            )?;
            defend(game, actor, corps, -3..=0)?;
            game.advance_ticks(review.tick());
            return Ok(corps);
        }
        TacticalContact | TacticalBrigade => {
            let owner = if review == TacticalContact {
                FIRST
            } else {
                FormationId::new(115)
            };
            let target = MicroHexCoord::new(1, 2);
            let order = game.preview_formation_advance(owner, SIDE, target, false)?;
            let result = issue(game, actor, order.command())?;
            if !matches!(
                result,
                CommandResult::FrontLineObjective(
                    crate::FrontLineObjectiveCommandResult::Updated { .. }
                )
            ) {
                return Err(format!("Tactical approach rejected {result:?}"));
            }
            game.advance_ticks(review.tick());
            let contact = game.active_combat_at(target).is_some();
            if contact != (review == TacticalContact) {
                return Err(format!(
                    "Unexpected contact state at tick {}",
                    review.tick()
                ));
            }
            return Ok(owner);
        }
        ActiveCorps => {
            let first = create_corps(game, actor, [FIRST, SECOND])?;
            let brigade = FormationId::new(115);
            let second = create_corps(
                game,
                actor,
                [FormationId::new(140), brigade, FormationId::new(112)],
            )?;
            let designation = issue(
                game,
                actor,
                GameCommand::SetReserveFormation {
                    issuing_faction: SIDE,
                    owner: second,
                    formation: brigade,
                    designated: true,
                },
            )?;
            if !matches!(designation, CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(id)) if id == brigade)
            {
                return Err(format!(
                    "Could not designate the Brigade reserve. {designation:?}"
                ));
            }
            defend(game, actor, first, -4..=3)?;
            game.advance_ticks(review.tick());
            return Ok(first);
        }
        SecondDivision => {
            let first = create_corps(game, actor, [FIRST, SECOND])?;
            defend(game, actor, first, 2..=7)?;
            game.advance_ticks(review.tick());
            return Ok(SECOND);
        }
        HoldFront | ActiveTransfer | HeldTransfer | IdleArmy | MultiRoot => {
            return transition_review(game, actor, review);
        }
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
        PendingHandoff => {
            // A reporting change alone no longer waits on a march. Joining
            // another line cannot take over the rest of a superior's march.
            let owner = create_corps(game, actor, [FIRST, FormationId::new(112)])?;
            let superior = create_corps(game, actor, [SECOND, FormationId::new(140)])?;
            let source = defend(game, actor, superior, -4..=3)?;
            player_march(game, actor, owner)?;
            game.advance_ticks(review.tick());
            let change = game
                .preview_handoff(
                    actor,
                    &[FIRST],
                    crate::HandoffAction::ReportAndJoin { superior, source },
                )
                .map_err(|e| e.to_string())?;
            match issue(game, actor, change.command())? {
                CommandResult::Handoff(crate::HandoffResult::Pending(
                    _,
                    crate::HandoffWait::Relocation,
                )) => return Ok(FIRST),
                other => return Err(format!("Expected a pending shared march, got {other:?}")),
            }
        }
        ArmyAllocation | ChangeCorps => {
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
            let order = game
                .preview_rapid_assignment(actor, &[incoming], Some(army))
                .map_err(|error| error.to_string())?;
            let result = issue(game, actor, order.command)?;
            match result {
                CommandResult::Handoff(crate::HandoffResult::Completed(_)) => {
                    return Ok(incoming);
                }
                other => return Err(format!("Unexpected handoff result {other:?}")),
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

fn create_corps<const N: usize>(
    game: &mut GameState,
    actor: CountryId,
    roots: [FormationId; N],
) -> Result<FormationId, String> {
    let result = issue(
        game,
        actor,
        GameCommand::CreateCorps {
            issuing_faction: SIDE,
            subordinate_formations: roots.to_vec(),
        },
    )?;
    match result {
        CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => Ok(corps_id),
        other => Err(format!("Corps setup failed {other:?}")),
    }
}

/// Use the same automatic facing, admission and travel as a direct map order.
fn player_march(
    game: &mut GameState,
    actor: CountryId,
    formation: FormationId,
) -> Result<RelocationPlanId, String> {
    let facing = game
        .automatic_march_facing(formation, SIDE, ANCHOR, false)
        .map_err(|e| e.to_string())?;
    let review = game
        .preview_player_march(
            RelocationRequest {
                issuing_faction: SIDE,
                formation,
                hq_destination: ANCHOR,
                facing,
            },
            false,
        )
        .map_err(|e| e.to_string())?;
    match issue(game, actor, review.command())? {
        CommandResult::FormationRelocation(RelocationCommandResult::Accepted { plan_id }) => {
            Ok(plan_id)
        }
        other => Err(format!("Player march setup failed {other:?}")),
    }
}

fn transition_review(
    game: &mut GameState,
    actor: CountryId,
    review: MarchReview,
) -> Result<FormationId, String> {
    use MarchReview::*;
    let (formation, focus) = match review {
        MultiRoot => return Ok(FIRST),
        HoldFront => {
            let corps = create_corps(game, actor, [FIRST, SECOND])?;
            (corps, corps)
        }
        ActiveTransfer | HeldTransfer => {
            create_corps(game, actor, [FormationId::new(112), FormationId::new(115)])?;
            create_corps(game, actor, [SECOND, FormationId::new(140)])?;
            (FIRST, FIRST)
        }
        IdleArmy => {
            let result = issue(
                game,
                actor,
                GameCommand::FormArmy {
                    issuing_faction: SIDE,
                    subordinate_formations: vec![FIRST, SECOND],
                },
            )?;
            let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) =
                result
            else {
                return Err(format!("Army setup failed {result:?}"));
            };
            (*corps.first().ok_or("Missing Army Corps")?, army)
        }
        _ => return Err("Invalid command transition review".into()),
    };
    let plan = player_march(game, actor, formation)?;
    game.advance_ticks(review.tick());
    let order = game.relocation_plan(plan).ok_or("Missing command march")?;
    let complete = order.status == crate::RelocationStatus::Completed;
    if complete != (review != ActiveTransfer)
        || order.participants.is_empty()
        || order.participants.iter().any(|p| {
            game.relocation_owner(p.unit_id) != Some(plan)
                || (complete
                    && game
                        .unit(p.unit_id)
                        .is_none_or(|u| u.position() != p.destination))
        })
    {
        return Err("The required movement or assembly hold was not reached.".into());
    }
    Ok(focus)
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
