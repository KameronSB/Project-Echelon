//! A disposable receipt for the most recent player command at the normal admission boundary.
use crate::{clock::ClockControl, selection::ContextualOrderFeedback};
use ech_sim::{CommandAuthorityRejection, CommandResult as R, GameCommand as C, SimTick};

pub(super) struct Receipt {
    subject: String,
    accepted: usize,
    rejected: usize,
    first_reason: Option<String>,
    progress: &'static str,
    batch: bool,
    halt: bool,
}

impl Receipt {
    pub(super) fn publish(
        self,
        feedback: &mut ContextualOrderFeedback,
        tick: SimTick,
        clock: Option<&ClockControl>,
    ) {
        let verdict = if self.accepted == 0 {
            "Rejected"
        } else if self.rejected != 0 {
            "Partially accepted"
        } else {
            "Accepted"
        };
        let total = self.accepted + self.rejected;
        let count = if self.batch || (self.halt && total > 1) {
            format!(" {}/{total}", self.accepted)
        } else {
            String::new()
        };
        let mut summary = format!("{verdict}{count} · {}", self.subject);
        if let Some(reason) = self.first_reason {
            summary.push_str(if self.rejected > 1 {
                " · first refusal: "
            } else {
                " · "
            });
            summary.push_str(&reason);
        }
        let clock_state = clock.map_or("", |c| {
            if c.is_paused() {
                " (paused)"
            } else {
                " (running)"
            }
        });
        let mut detail = format!("Issued at tick {}{clock_state}.", tick.value());
        if self.accepted != 0 && !self.progress.is_empty() {
            detail.push(' ');
            detail.push_str(self.progress);
        }
        feedback.set_receipt(summary, detail);
    }
}

/// Keyboard and toolbar Halt submit a separate command for each recipient. Preserve their
/// individual admissions, then summarise consecutive halts in the same frame for the HUD.
pub(super) fn record(
    latest: &mut Option<Receipt>,
    command: &C,
    admission: Result<&R, &CommandAuthorityRejection>,
) {
    let halt = matches!(command, C::ClearMovementPlan { .. });
    let mut receipt = Receipt {
        subject: subject(command),
        accepted: 0,
        rejected: 1,
        first_reason: None,
        progress: "",
        batch: false,
        halt,
    };
    match admission {
        Err(rejection) => {
            receipt.first_reason = Some(format!(
                "outside {} command authority",
                rejection.issuing_faction
            ));
        }
        Ok(R::GroupAreaMove(group) | R::GroupAreaAdvance(group)) => {
            receipt.batch = true;
            receipt.accepted = group.assigned.len();
            receipt.rejected = group.unassigned.len();
            receipt.progress = "Assigned orders advance on simulation ticks.";
            receipt.first_reason = group.unassigned.first().map(|failure| {
                format!("unit {}: {}", failure.unit_id, group_reason(failure.reason))
            });
            if group.assigned.is_empty() && group.unassigned.is_empty() {
                receipt.first_reason = Some("no recipients".into());
            }
        }
        Ok(R::AttackOrder(attack)) => {
            receipt.batch = true;
            receipt.accepted = attack.accepted_active.len() + attack.accepted_reserve.len();
            receipt.rejected = attack.rejected_attackers.len();
            receipt.progress = "Combat resolves on simulation ticks.";
            receipt.first_reason = attack.rejected_attackers.first().map(|failure| {
                format!(
                    "unit {}: {}",
                    failure.unit_id,
                    crate::operational_ui::attack_rejection_text(failure.reason)
                )
            });
            if attack.status == ech_sim::AttackOrderStatus::Rejected
                && receipt.first_reason.is_none()
            {
                receipt.first_reason = Some("no attackers admitted".into());
            }
        }
        Ok(result) => {
            match result {
                R::CorpsCreation(ech_sim::CorpsCreationResult::Created {
                    corps_id,
                    direct_subordinates,
                    ..
                }) => {
                    receipt.subject = format!(
                        "Corps {corps_id} created with {} direct commands",
                        direct_subordinates.len()
                    );
                }
                R::ArmyFormation(ech_sim::ArmyFormationResult::Created {
                    army,
                    corps,
                    created_corps,
                }) => {
                    receipt.subject = format!(
                        "Army {army} formed with {} Corps ({} new)",
                        corps.len(),
                        created_corps.len()
                    );
                }
                _ => {}
            }
            receipt.first_reason = rejection_reason(result);
            if receipt.first_reason.is_none() {
                receipt.accepted = 1;
                receipt.rejected = 0;
                receipt.progress = progress(result, command);
            }
        }
    }
    if halt && let Some(previous) = latest.as_mut().filter(|r| r.halt) {
        previous.subject = "Halt orders".into();
        previous.accepted += receipt.accepted;
        previous.rejected += receipt.rejected;
        if previous.first_reason.is_none() {
            previous.first_reason = receipt.first_reason;
        }
    } else {
        *latest = Some(receipt);
    }
}

fn subject(command: &C) -> String {
    match command {
        C::IssueAdvanceTo { unit_id, .. } => format!("Advance unit {unit_id}"),
        C::ReplaceMovementPlan { unit_id, .. } | C::ReplaceLocalMovementPlan { unit_id, .. } => {
            format!("Move unit {unit_id}")
        }
        C::AppendMovementWaypoint { unit_id, .. } => format!("Append waypoint for unit {unit_id}"),
        C::ClearMovementPlan { unit_id } => format!("Halt unit {unit_id}"),
        C::IssueGroupAreaAdvance { target, .. } => {
            format!("Group advance ({}, {})", target.q(), target.r())
        }
        C::IssueGroupAreaMove { target, .. } => {
            format!("Group move ({}, {})", target.q(), target.r())
        }
        C::IssueAttackOrder { target, .. } => format!("Attack ({}, {})", target.q(), target.r()),
        C::CancelCombat { combat_id } => format!("Cancel combat {combat_id}"),
        C::SetFrontLineObjective { preview } => {
            format!("Formation task on line {}", preview.request.source)
        }
        C::ClearFrontLineObjective { source, .. } => format!("Clear task on line {source}"),
        C::RepositionFormation { preview } => {
            format!("Reposition formation {}", preview.request.formation)
        }
        C::CancelFormationRelocation { .. } => "Cancel repositioning".into(),
        C::SetOffensiveExecution {
            plan_id, action, ..
        } => format!("{action:?} offensive plan {plan_id}"),
        C::SetFallbackExecution { action, .. } => format!("{action:?} fallback"),
        C::CreateFrontLineOrder {
            commanding_formation,
            ..
        }
        | C::CreateDefensiveFrontLineOrder {
            commanding_formation,
            ..
        } => format!("Frontline for formation {commanding_formation}"),
        C::ReplaceFrontLineGeometry { order_id, .. } => format!("Edit frontline {order_id}"),
        C::SetFrontLineParticipation { order_id, .. } => {
            format!("Participation on line {order_id}")
        }
        C::DeleteFrontLineOrder { order_id, .. } => format!("Delete frontline {order_id}"),
        C::SetDefensiveIntent { source, .. } => format!("Defence on line {source}"),
        C::CreateOffensivePlan { source, .. } => format!("Plan offensive from line {source}"),
        C::EditOffensivePlan { plan_id, .. }
        | C::DeleteOffensivePlan { plan_id, .. }
        | C::SetOffensiveEnemyHandling { plan_id, .. }
        | C::SetOffensiveReservePolicy { plan_id, .. }
        | C::SetOffensiveExploitationPolicy { plan_id, .. }
        | C::SetOffensivePosture { plan_id, .. } => format!("Change offensive plan {plan_id}"),
        C::CreateFallbackLine { .. }
        | C::EditFallbackLine { .. }
        | C::SupersedeFallbackLine { .. } => "Fallback line".into(),
        C::CreateCorps { .. } => "Create Corps".into(),
        C::FormArmy { .. } => "Form Army".into(),
        C::ReconsiderArmyResponsibility { .. } => "Review Army responsibility".into(),
        C::SetReserveFormation { formation, .. } | C::CommitReserveFormation { formation, .. } => {
            format!("Reserve formation {formation}")
        }
        C::SetCorpsObjective { corps, .. } => format!("Objective for Corps {corps}"),
        C::AssignFormation {
            formation, parent, ..
        } => format!("Assign formation {formation} to {parent}"),
        C::KeepFormationIndependent { formation, .. } => {
            format!("Independence of formation {formation}")
        }
        C::ApplyBattleGroup { .. } => "Battle group change".into(),
        C::ConvertPersonnel { .. } => "Personnel conversion".into(),
        C::SetAutomaticPersonnelConversion { .. } => "Automatic personnel conversion".into(),
        C::SetUnitReplacementsEnabled { unit_id, .. } => format!("Replacements for unit {unit_id}"),
    }
}

fn group_reason(reason: ech_sim::GroupUnitFailureReason) -> &'static str {
    use ech_sim::GroupUnitFailureReason::*;
    match reason {
        UnknownUnit => "unknown unit",
        WrongFaction => "wrong faction",
        AuthorityRejected => "outside command authority",
        NoAvailableStackSlot => "no free stack slot",
        NoRoute => "no route",
        OutsidePlanningHorizon => "beyond the planning horizon",
        CannotMove => "cannot move",
        AlreadyEngaged => "already engaged",
        InvalidTarget => "invalid target",
        GroupSizeLimitExceeded => "group size limit exceeded",
    }
}

fn rejection_reason(result: &R) -> Option<String> {
    use ech_sim::*;
    Some(match result {
        R::EncounterFinished => "mission has ended".into(),
        R::NoMovementPlan(unit) => format!("unit {unit} has no movement order to clear"),
        R::UnknownUnit(_) => "unknown unit".into(),
        R::UnknownCombat(_) => "unknown combat".into(),
        R::UnitEngaged { combat_id, .. } => format!("engaged in combat {combat_id}"),
        R::UnitCannotAdvance(_) => "unit cannot advance".into(),
        R::UnitDefeated(_) => "unit defeated".into(),
        R::InvalidDestination {
            reason: InvalidDestinationReason::AbsentCoordinate,
            ..
        } => "destination outside the map".into(),
        R::InvalidDestination {
            reason: InvalidDestinationReason::UntraversableTile,
            ..
        } => "destination is impassable".into(),
        R::InvalidWaypoint {
            reason: InvalidWaypointReason::EqualsCurrentPosition,
            ..
        } => "already at that location".into(),
        R::InvalidWaypoint {
            reason: InvalidWaypointReason::DuplicatesQueueTail,
            ..
        } => "same as the last waypoint".into(),
        R::BlockedDestination { occupant, .. } => format!("unit {occupant} blocks destination"),
        R::EnemyOccupiedDestination { .. } => "destination occupied by enemy".into(),
        R::UnreachableDestination { .. } => "no route to destination".into(),
        R::OffensivePlan(OffensivePlanCommandResult::Rejected(reason))
        | R::Defensive(DefensiveCommandResult::Rejected(reason)) => reason.to_string(),
        R::FormationRelocation(RelocationCommandResult::Rejected(reason)) => reason.to_string(),
        R::FrontLineObjective(FrontLineObjectiveCommandResult::Rejected(reason)) => {
            reason.to_string()
        }
        R::FrontLineOrder(FrontLineCommandResult::Rejected(reason)) => format!("{reason:?}"),
        R::Fallback(FallbackCommandResult::Rejected(reason)) => {
            crate::defensive::fallback_reason_label(*reason).into()
        }
        R::CorpsCreation(CorpsCreationResult::Rejected(reason)) => {
            crate::hierarchy_input::corps_rejection(reason)
        }
        R::ArmyFormation(ArmyFormationResult::Rejected(reason)) => {
            crate::hierarchy_input::army_rejection(reason)
        }
        R::HierarchyRejected(reason)
        | R::ReserveFormation(ReserveFormationResult::Rejected(reason)) => format!("{reason:?}"),
        R::BattleGroup(BattleGroupCommandResult::Rejected(reason)) => reason.to_string(),
        R::Personnel(PersonnelCommandResult::Rejected(reason)) => reason.to_string(),
        R::CommandAssignment(CommandAssignmentResult::Rejected(reason)) => reason.to_string(),
        R::ArmyResponsibility { .. }
        | R::CombatCancelled { .. }
        | R::DestinationIntentSet { .. }
        | R::DestinationIntentAppended { .. }
        | R::MovementPlanReplaced { .. }
        | R::MovementWaypointAppended { .. }
        | R::MovementPlanCleared { .. }
        | R::GroupAreaAdvance(_)
        | R::GroupAreaMove(_)
        | R::AttackOrder(_)
        | R::OffensivePlan(_)
        | R::Defensive(_)
        | R::FormationRelocation(_)
        | R::FrontLineObjective(_)
        | R::FrontLineOrder(_)
        | R::Fallback(_)
        | R::CorpsCreation(_)
        | R::ArmyFormation(_)
        | R::ReserveFormation(_)
        | R::BattleGroup(_)
        | R::Personnel(_)
        | R::CommandAssignment(_) => return None,
    })
}

fn progress(result: &R, command: &C) -> &'static str {
    match result {
        R::DestinationIntentSet {
            immediate_contact: Some(_),
            ..
        }
        | R::DestinationIntentAppended {
            immediate_contact: Some(_),
            ..
        } => "Contact reported. Inspect the battle for current participation.",
        R::DestinationIntentSet { .. }
        | R::DestinationIntentAppended { .. }
        | R::MovementPlanReplaced { .. }
        | R::MovementWaypointAppended { .. } => "Travel advances on simulation ticks.",
        R::FormationRelocation(ech_sim::RelocationCommandResult::Accepted { .. }) => {
            "Deployment travel advances on simulation ticks."
        }
        R::FrontLineObjective(ech_sim::FrontLineObjectiveCommandResult::Updated { .. }) => {
            "Inspect the formation for holder and task progress."
        }
        R::OffensivePlan(
            ech_sim::OffensivePlanCommandResult::Created(_)
            | ech_sim::OffensivePlanCommandResult::Edited(_),
        ) => "Plan recorded. Choose Execute to start it.",
        R::OffensivePlan(_)
            if matches!(
                command,
                C::SetOffensiveExecution {
                    action: ech_sim::OffensiveExecutionAction::Execute
                        | ech_sim::OffensiveExecutionAction::Resume,
                    ..
                }
            ) =>
        {
            "Execution progresses on simulation ticks."
        }
        R::CorpsCreation(ech_sim::CorpsCreationResult::Created { .. })
        | R::ArmyFormation(ech_sim::ArmyFormationResult::Created { .. }) => {
            "Command formed. Select its card to command."
        }
        _ => "",
    }
}
