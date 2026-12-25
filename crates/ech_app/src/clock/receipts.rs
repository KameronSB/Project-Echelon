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
    idle_halts: usize,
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
        let mut summary = format!("{verdict}{count}");
        if let Some(reason) = self.first_reason {
            // Put the actual refusal before the subject on narrow screens.
            summary.push_str(" | ");
            summary.push_str(&reason);
        }
        summary.push_str(" | ");
        summary.push_str(&self.subject);
        if self.idle_halts != 0 {
            summary.push_str(&format!(" | {} with no movement plan", self.idle_halts));
        }
        let clock_state = clock.map_or("", |c| {
            if c.is_paused() {
                " (paused)"
            } else {
                " (running)"
            }
        });
        let mut detail = format!("Tick {}{clock_state}.", tick.value());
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
    state: &ech_sim::GameState,
) {
    let halt = matches!(command, C::ClearMovementPlan { .. });
    let mut receipt = Receipt {
        subject: subject(command, state),
        accepted: 0,
        rejected: 1,
        first_reason: None,
        progress: "",
        batch: false,
        halt,
        idle_halts: 0,
    };
    match admission {
        Err(rejection) => {
            receipt.first_reason = Some(format!(
                "{} lacks command authority",
                rejection.issuing_faction
            ));
        }
        Ok(R::GroupAreaMove(group) | R::GroupAreaAdvance(group)) => {
            receipt.batch = true;
            receipt.accepted = group.assigned.len();
            receipt.rejected = group.unassigned.len();
            receipt.progress = if matches!(command, C::Redeploy { .. }) {
                if group
                    .assigned
                    .iter()
                    .any(|a| state.unit_frontline_participation(a.unit_id).is_some())
                {
                    receipt.subject.push_str(" | Front may have gaps");
                }
                "Watch Organisation. Units hold after reassembly until redirected or released with Resume plan."
            } else if let C::PlayerOrder { target, append, .. }
            | C::PlayerMove { target, append, .. } = command
            {
                let action = match (*append, admission) {
                    (true, _) => "Manual waypoint",
                    (_, Ok(R::GroupAreaMove(_))) => "Manual move",
                    _ => "Manual advance",
                };
                receipt.subject = format!("{action} ({}, {})", target.q(), target.r());
                if group
                    .assigned
                    .iter()
                    .any(|member| state.unit_frontline_participation(member.unit_id).is_some())
                {
                    receipt.subject.push_str(" | Front may have gaps");
                }
                "Units hold on arrival. Choose Resume plan to release manual control."
            } else {
                "Travel uses simulation ticks."
            };
            receipt.first_reason = group.unassigned.first().map(|failure| {
                let reason = if matches!(command, C::Redeploy { .. }) {
                    transport_reason(failure.reason)
                } else {
                    group_reason(failure.reason)
                };
                format!("{reason} (unit {})", failure.unit_id)
            });
            if group.assigned.is_empty() && group.unassigned.is_empty() {
                receipt.first_reason = Some("no recipients".into());
            }
        }
        Ok(R::PlanResumed { unit_ids }) => {
            receipt.batch = true;
            receipt.accepted = unit_ids.len();
            receipt.rejected = match command {
                C::ResumePlan { unit_ids } => unit_ids.len().saturating_sub(receipt.accepted),
                _ => 0,
            };
            if receipt.rejected > 0 {
                receipt.first_reason = Some("Manual control changed. Reselect and retry.".into());
            }
            receipt.progress = "Manual holds released. Existing duties can resume.";
        }
        Ok(R::AttackOrder(attack)) => {
            receipt.batch = true;
            receipt.accepted = attack.accepted_active.len() + attack.accepted_reserve.len();
            receipt.rejected = attack.rejected_attackers.len();
            receipt.progress = if matches!(command, C::PlayerAttack { .. }) {
                if attack
                    .accepted_attackers()
                    .any(|id| state.unit_frontline_participation(id).is_some())
                {
                    receipt.subject.push_str(" | Front may have gaps");
                }
                "Combat resolves on simulation ticks. Choose Resume plan to release manual control."
            } else {
                "Combat resolves on simulation ticks."
            };
            receipt.first_reason = attack.rejected_attackers.first().map(|failure| {
                format!(
                    "{} (unit {})",
                    crate::operational_ui::attack_rejection_text(failure.reason)
                        .trim_start_matches("Cannot attack: "),
                    failure.unit_id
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
                        "{} created with {} direct commands",
                        state
                            .oob()
                            .formation(*corps_id)
                            .map_or("Corps", |f| f.technical_label()),
                        direct_subordinates.len()
                    );
                }
                R::ArmyFormation(ech_sim::ArmyFormationResult::Created {
                    army,
                    corps,
                    created_corps,
                }) => {
                    receipt.subject = format!(
                        "{} formed with {} Corps ({} new)",
                        state
                            .oob()
                            .formation(*army)
                            .map_or("Army", |f| f.technical_label()),
                        corps.len(),
                        created_corps.len()
                    );
                }
                R::ArmyGroupFormation(ech_sim::ArmyGroupFormationResult::Created {
                    army_group,
                    armies,
                }) => {
                    receipt.subject = format!(
                        "{} formed with {} Armies",
                        state
                            .oob()
                            .formation(*army_group)
                            .map_or("Army Group", |f| f.technical_label()),
                        armies.len()
                    );
                }
                _ => {}
            }
            receipt.first_reason = rejection_reason(result, state);
            if receipt.first_reason.is_none() {
                receipt.accepted = 1;
                receipt.rejected = 0;
                receipt.progress = progress(result, command);
                if let C::PlayerMove { unit_ids, .. } = command {
                    if unit_ids
                        .iter()
                        .any(|&id| state.unit_frontline_participation(id).is_some())
                    {
                        receipt.subject.push_str(" | Front may have gaps");
                    }
                    receipt.progress =
                        "Units hold on arrival. Choose Resume plan to release manual control.";
                }
                receipt.idle_halts = usize::from(matches!(result, R::NoMovementPlan(_)));
                if let R::DestinationIntentSet {
                    immediate_contact: Some(contact),
                    ..
                }
                | R::DestinationIntentAppended {
                    immediate_contact: Some(contact),
                    ..
                } = result
                    && contact.status == ech_sim::AttackOrderStatus::Rejected
                {
                    receipt.first_reason = Some(contact.rejected_attackers.first().map_or_else(
                        || "contact rejected".into(),
                        |failure| {
                            format!(
                                "contact rejected: {}",
                                crate::operational_ui::attack_rejection_text(failure.reason)
                                    .trim_start_matches("Cannot attack: ")
                            )
                        },
                    ));
                    receipt.progress =
                        "The geographic order was admitted. The contact attack did not start.";
                }
            }
        }
    }
    if halt && let Some(previous) = latest.as_mut().filter(|r| r.halt) {
        previous.subject = "Halt orders".into();
        previous.accepted += receipt.accepted;
        previous.rejected += receipt.rejected;
        previous.idle_halts += receipt.idle_halts;
        if previous.first_reason.is_none() {
            previous.first_reason = receipt.first_reason;
        }
    } else {
        *latest = Some(receipt);
    }
}

fn subject(command: &C, state: &ech_sim::GameState) -> String {
    let name = |id| {
        state
            .oob()
            .formation(id)
            .map_or("unavailable command", |record| record.technical_label())
    };
    match command {
        C::Redeploy { target, append, .. } => format!(
            "{} ({}, {})",
            if *append {
                "Queue redeployment"
            } else {
                "Redeploy"
            },
            target.q(),
            target.r()
        ),
        C::PlayerOrder { target, append, .. } => format!(
            "{} ({}, {})",
            if *append {
                "Manual waypoint"
            } else {
                "Manual order"
            },
            target.q(),
            target.r()
        ),
        C::PlayerMove { target, append, .. } => format!(
            "{} ({}, {})",
            if *append {
                "Manual waypoint"
            } else {
                "Manual move"
            },
            target.q(),
            target.r()
        ),
        C::PlayerAttack { target, .. } => format!("Manual attack ({}, {})", target.q(), target.r()),
        C::ResumePlan { .. } => "Resume plan".into(),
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
        C::OrderFormationAdvance { review } => format!("Advance · {}", name(review.formation)),
        C::SetFrontLineObjective { preview } => {
            format!("Formation task on line {}", preview.request.source)
        }
        C::ClearFrontLineObjective { source, .. } => format!("Clear task on line {source}"),
        C::RepositionFormation { preview } => {
            format!("Reposition formation {}", preview.request.formation)
        }
        C::MarchFormations { batch } => format!("Move {} formations", batch.reviews.len()),
        C::PlayerFormationMarch { review } => format!(
            "{} · {}",
            if review.append { "Queue" } else { "March" },
            name(review.march.preview.request.formation)
        ),
        C::MarchFormation { review } => {
            format!("March · {}", name(review.preview.request.formation))
        }
        C::AppendFormationMarch { review } => {
            format!("Queue march · {}", name(review.preview.request.formation))
        }
        C::CancelFormationRelocation { .. } => "Cancel formation move".into(),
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
        } => format!("Frontline for {}", name(*commanding_formation)),
        C::ReplaceFrontLineGeometry { order_id, .. } => format!("Edit frontline {order_id}"),
        C::SetFrontLineParticipation {
            formation,
            participating,
            ..
        } => {
            let action = if *participating {
                "Join frontline"
            } else {
                "Leave frontline"
            };
            format!("{action} · {}", name(*formation))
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
        C::FormArmyGroup { .. } => "Form Army Group".into(),
        C::ReconsiderArmyResponsibility { .. } => "Review Army responsibility".into(),
        C::AssignFrontageMission { .. } => "Assign frontage mission".into(),
        C::ReleaseFrontageMission { .. } => "Release frontage mission".into(),
        C::RecoverOffensivePlan { stamp, .. } => stamp.action.label().into(),
        C::SetReserveFormation { formation, .. } | C::CommitReserveFormation { formation, .. } => {
            format!("Reserve · {}", name(*formation))
        }
        C::SetCorpsObjective { corps, .. } => format!("Objective for {}", name(*corps)),
        C::Reorganise { preview, .. } => {
            let source = match preview.formations.as_slice() {
                [id] => name(*id).to_string(),
                ids => format!("{} formations", ids.len()),
            };
            match preview.action {
                ech_sim::HandoffAction::Independent => format!("{source} to Independent Commands"),
                ech_sim::HandoffAction::ReportAndJoin {
                    superior,
                    source: line,
                } => format!("{source} to {} · join line {line}", name(superior)),
                ech_sim::HandoffAction::LeaveOwned(_) | ech_sim::HandoffAction::Withdraw(_) => {
                    format!("Leave frontline · {source}")
                }
                ech_sim::HandoffAction::Join(_) => format!("Join frontline · {source}"),
                ech_sim::HandoffAction::ReportTo(target) => format!("{source} to {}", name(target)),
                ech_sim::HandoffAction::ReportToArmy { army, .. } => {
                    let target = match preview.formations.as_slice() {
                        [id] => preview.destination_for(*id).unwrap_or(army),
                        _ => army,
                    };
                    format!("{source} to {}", name(target))
                }
                ech_sim::HandoffAction::Organic => format!("Handoff · {source}"),
            }
        }
        C::CancelHandoff { .. } => "Cancel pending handoff".into(),
        C::SetCommandRetention { formation, retain } => {
            let action = if *retain {
                "Retain"
            } else {
                "Allow automatic disband"
            };
            format!("{action} · {}", name(*formation))
        }
        C::DisbandEmptyCommand { formation } => format!("Disband · {}", name(*formation)),
        C::TransferFormations {
            formations, parent, ..
        } => match parent {
            Some(id) if formations.len() == 1 => {
                format!("Assign {} to {}", name(formations[0]), name(*id))
            }
            Some(id) => format!("Assign {} commands to {}", formations.len(), name(*id)),
            None => format!("Detach {} commands", formations.len()),
        },
        C::AssignFormation {
            formation, parent, ..
        } => format!("Assign {} to {}", name(*formation), name(*parent)),
        C::KeepFormationIndependent { formation, .. } => {
            format!("Independence of {}", name(*formation))
        }
        C::ApplyBattleGroup { .. } => "Battle group change".into(),
        C::SetSupplyFactories { assigned, .. } => format!("Supply factories: {assigned}"),
        C::ConvertPersonnel { .. } => "Personnel conversion".into(),
        C::SetAutomaticPersonnelConversion { .. } => "Automatic personnel conversion".into(),
        C::SetUnitReplacementsEnabled { unit_id, .. } => format!("Replacements for unit {unit_id}"),
        C::EquipmentProduction { .. } => "Equipment production".into(),
        C::SetEquipmentPriority { .. } => "Equipment priority".into(),
        C::ChangeTemplate { .. } => "Formation template".into(),
        C::AssignArtillery { unit_id, combat_id } => format!(
            "Indirect support for battle {combat_id} from U{}",
            unit_id.value()
        ),
        C::SetFireSupportPolicy { unit_id, policy } => format!(
            "Fire support · U{} · {}",
            unit_id.value(),
            crate::operational_ui::dossier::fire_label(*policy)
        ),
        C::SetCommanderPolicy { formation, .. } => {
            format!("Command policy for formation {formation}")
        }
        C::SetForcePosture {
            formation, posture, ..
        } => {
            format!(
                "{} posture for formation {formation}",
                crate::strength::posture_label(*posture)
            )
        }
        C::ReviewCommanderDecision {
            decision, approve, ..
        } => format!(
            "{} recommendation #{decision}",
            if *approve { "Approve" } else { "Dismiss" }
        ),
    }
}

fn transport_reason(reason: ech_sim::GroupUnitFailureReason) -> String {
    use ech_sim::GroupUnitFailureReason::*;
    match reason {
        InvalidTarget => "choose passable, friendly ground".into(),
        NoRoute => "no friendly route · try a connected destination".into(),
        CannotMove => "check readiness, destination or pending advance".into(),
        _ => group_reason(reason),
    }
}

fn group_reason(reason: ech_sim::GroupUnitFailureReason) -> String {
    use ech_sim::GroupUnitFailureReason::*;
    match reason {
        UnknownUnit => "unknown unit",
        WrongFaction => "wrong faction",
        AuthorityRejected => "outside command authority",
        NoAvailableStackSlot => "no free stack slot · choose less crowded ground",
        NoRoute => "no route · choose reachable terrain",
        OutsidePlanningHorizon => "beyond the planning horizon · choose a closer waypoint",
        CannotMove => "cannot move · inspect readiness",
        AlreadyEngaged => "already engaged · wait for disengagement",
        InvalidTarget => "invalid target · choose passable ground",
        GroupSizeLimitExceeded => "group size limit exceeded · select fewer units",
        ContactRejected(reason) => return crate::operational_ui::attack_rejection_text(reason),
    }
    .into()
}

pub(super) fn rejection_reason(result: &R, state: &ech_sim::GameState) -> Option<String> {
    use ech_sim::*;
    Some(match result {
        R::EncounterFinished => "mission has ended".into(),
        R::SupplyFactories(AllocationResult::Applied(_)) => return None,
        R::SupplyFactories(AllocationResult::CountryRequired) => {
            "country authority required".into()
        }
        R::SupplyFactories(AllocationResult::Unavailable) => "production unavailable".into(),
        R::SupplyFactories(AllocationResult::AboveCapacity) => {
            "insufficient military factories".into()
        }
        R::Intelligence(IntelligenceResult::Rejected(reason)) => reason.to_string(),
        R::Intelligence(_) => return None,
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
        R::FormationRelocation(RelocationCommandResult::Rejected(reason)) => {
            crate::relocation::rejection_hint(reason)
        }
        R::FrontLineObjective(FrontLineObjectiveCommandResult::Rejected(reason)) => {
            reason.to_string()
        }
        R::FrontLineOrder(FrontLineCommandResult::Rejected(
            ech_sim::FrontLineRejection::ConflictingResponsibility,
        )) => {
            "Open Organise to review this formation’s duties before changing participation.".into()
        }
        R::FrontLineOrder(FrontLineCommandResult::Rejected(reason)) => {
            crate::frontline::rejection_hint(*reason).into()
        }
        R::Fallback(FallbackCommandResult::Rejected(reason)) => {
            crate::defensive::fallback_reason_label(*reason).into()
        }
        R::CorpsCreation(CorpsCreationResult::Rejected(reason)) => {
            crate::hierarchy_input::corps_rejection(reason)
        }
        R::ArmyFormation(ArmyFormationResult::Rejected(reason)) => {
            crate::hierarchy_input::army_rejection(reason)
        }
        R::ArmyGroupFormation(ech_sim::ArmyGroupFormationResult::Rejected(reason)) => {
            crate::hierarchy_input::army_group_rejection(reason)
        }
        R::HierarchyRejected(reason)
        | R::ReserveFormation(ReserveFormationResult::Rejected(reason)) => format!("{reason:?}"),
        R::BattleGroup(BattleGroupCommandResult::Rejected(reason)) => reason.to_string(),
        R::Personnel(PersonnelCommandResult::Rejected(reason)) => reason.to_string(),
        R::Handoff(ech_sim::HandoffResult::Rejected(reason)) => reason.to_string(),
        R::FireSupportRejected(reason) | R::CommandLifecycleRejected(reason) => reason.clone(),
        R::EquipmentPriority(EquipmentPriorityResult::Applied) => return None,
        R::EquipmentProduction(reason) => match reason {
            ProductionResult::CountryRequired => "country authority required",
            ProductionResult::Unavailable => "equipment production unavailable",
            ProductionResult::UnknownModel => "unknown equipment model",
            ProductionResult::UnknownLine => "production line unavailable",
            ProductionResult::InvalidPriority => "choose priority 0 to 9",
            ProductionResult::AboveCapacity => "release a military factory first",
            ProductionResult::LineLimit => "retire a line to free space",
            ProductionResult::Applied(_) => return None,
        }
        .into(),
        R::EquipmentPriority(EquipmentPriorityResult::Unavailable) => {
            "equipment unavailable".into()
        }
        R::EquipmentPriority(_) => "select your own unit or formation".into(),
        R::TemplateRejected(error) => error.to_string(),
        R::TemplateChanged(_) | R::FireSupportAssigned { .. } | R::FireSupportPolicySet { .. } => {
            return None;
        }
        R::CommandRetentionSet { .. } | R::EmptyCommandDisbanded { .. } => return None,
        R::FrontageMission(FrontageMissionResult::Rejected(reason)) => reason.to_string(),
        R::OffensiveRecovery(OffensiveRecoveryResult::Rejected(reason)) => reason.to_string(),
        R::CommandAssignment(CommandAssignmentResult::Rejected(reason)) => {
            crate::personnel_ui::assignment_reason(state, reason)
        }
        R::NoMovementPlan(_)
        | R::PlanResumed { .. }
        | R::ArmyResponsibility { .. }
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
        | R::OffensiveRecovery(_)
        | R::FrontageMission(_)
        | R::Defensive(_)
        | R::FormationRelocation(_)
        | R::FrontLineObjective(_)
        | R::FrontLineOrder(_)
        | R::Fallback(_)
        | R::CorpsCreation(_)
        | R::ArmyFormation(_)
        | R::ArmyGroupFormation(_)
        | R::ReserveFormation(_)
        | R::BattleGroup(_)
        | R::Personnel(_)
        | R::Handoff(_)
        | R::CommandAssignment(_) => return None,
    })
}

fn progress(result: &R, command: &C) -> &'static str {
    match result {
        R::Handoff(ech_sim::HandoffResult::Pending(..)) => {
            "Pending. Current duties continue until a safe handoff."
        }
        R::Handoff(ech_sim::HandoffResult::Completed(_)) => "Handoff completed.",
        R::Handoff(ech_sim::HandoffResult::Cancelled(_)) => "Handoff cancelled.",
        R::FrontageMission(ech_sim::FrontageMissionResult::Assigned(_)) => {
            "Mission assigned. Inspect its command and progress in Operations."
        }
        R::FrontageMission(ech_sim::FrontageMissionResult::Released(_)) => "Mission released.",
        R::OffensiveRecovery(ech_sim::OffensiveRecoveryResult::Applied(_)) => {
            "Recovery ordered. Follow movement and combat in Operations."
        }
        R::FrontLineOrder(ech_sim::FrontLineCommandResult::ParticipationSet {
            participating: true,
            ..
        }) => "Frontline assignment accepted. Existing plan rosters are unchanged.",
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
        | R::MovementWaypointAppended { .. } => "Travel uses simulation ticks.",
        R::FormationRelocation(ech_sim::RelocationCommandResult::Accepted { .. }) => {
            "Deployment travel advances on simulation ticks."
        }
        R::FrontLineObjective(ech_sim::FrontLineObjectiveCommandResult::Updated { .. })
            if matches!(command, C::OrderFormationAdvance { .. }) =>
        {
            "Capture and hold ordered. Inspect the frontline for resistance, coverage and recovery."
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
        | R::ArmyFormation(ech_sim::ArmyFormationResult::Created { .. })
        | R::ArmyGroupFormation(ech_sim::ArmyGroupFormationResult::Created { .. }) => {
            "Command formed. Select its card to command."
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::MicroHexCoord;
    use ech_sim::{
        AttackOrderResult, AttackOrderStatus, AttackUnitFailure, AttackUnitFailureReason, UnitId,
    };

    #[test]
    fn encounter_receipt_separates_geographic_admission_from_rejected_immediate_contact() {
        let id = UnitId::new(1001);
        let target = MicroHexCoord::new(1, -3);
        let admission = R::DestinationIntentSet {
            unit_id: id,
            destination: target,
            issued_at: SimTick::ZERO,
            revision: 1,
            immediate_contact: Some(AttackOrderResult {
                combat_id: None,
                accepted_active: Vec::new(),
                accepted_reserve: Vec::new(),
                rejected_attackers: vec![AttackUnitFailure {
                    unit_id: id,
                    reason: AttackUnitFailureReason::ParticipationCapacityUnavailable,
                }],
                defenders: Vec::new(),
                status: AttackOrderStatus::Rejected,
            }),
        };
        let mut receipt = None;
        record(
            &mut receipt,
            &C::IssueAdvanceTo {
                unit_id: id,
                destination: target,
                append: false,
            },
            Ok(&admission),
            crate::simulation::SimulationResource::provisional().state(),
        );
        let mut feedback = ContextualOrderFeedback::default();
        receipt.unwrap().publish(&mut feedback, SimTick::ZERO, None);
        assert!(
            feedback
                .message()
                .starts_with("Accepted | contact rejected: Participation capacity unavailable")
        );
        assert!(
            feedback
                .receipt_detail()
                .contains("contact attack did not start")
        );
    }

    #[test]
    fn redeploy_rejection_identifies_the_unsafe_target_and_recipient() {
        use ech_sim::GroupUnitFailureReason;
        assert!(
            transport_reason(GroupUnitFailureReason::NoAvailableStackSlot).contains("less crowded")
        );
        assert!(transport_reason(GroupUnitFailureReason::NoRoute).contains("connected"));
        let unit = UnitId::new(1001);
        let mut receipt = None;
        record(
            &mut receipt,
            &C::Redeploy {
                unit_ids: vec![unit],
                target: MicroHexCoord::new(1, 2),
                append: false,
            },
            Ok(&R::GroupAreaMove(ech_sim::GroupAreaMoveResult {
                assigned: Vec::new(),
                unassigned: vec![ech_sim::GroupUnitFailure {
                    unit_id: unit,
                    reason: ech_sim::GroupUnitFailureReason::InvalidTarget,
                }],
            })),
            crate::simulation::SimulationResource::provisional().state(),
        );
        let mut feedback = ContextualOrderFeedback::default();
        receipt.unwrap().publish(&mut feedback, SimTick::ZERO, None);
        let message = feedback.message();
        assert!(message.starts_with("Rejected 0/1"));
        assert!(message.contains("friendly ground") && message.contains("Redeploy (1, 2)"));
        assert!(message.contains(&format!("unit {unit}")));
    }

    #[test]
    fn manual_contact_refusal_names_the_failed_unit_and_specific_cause() {
        let unit = UnitId::new(1001);
        let mut receipt = None;
        record(
            &mut receipt,
            &C::PlayerOrder {
                unit_ids: vec![unit],
                target: MicroHexCoord::new(-1, 0),
                append: false,
            },
            Ok(&R::GroupAreaAdvance(ech_sim::GroupAreaMoveResult {
                assigned: Vec::new(),
                unassigned: vec![ech_sim::GroupUnitFailure {
                    unit_id: unit,
                    reason: ech_sim::GroupUnitFailureReason::ContactRejected(
                        AttackUnitFailureReason::ParticipationCapacityUnavailable,
                    ),
                }],
            })),
            crate::simulation::SimulationResource::provisional().state(),
        );
        let mut feedback = ContextualOrderFeedback::default();
        receipt.unwrap().publish(&mut feedback, SimTick::ZERO, None);
        let message = feedback.message();
        assert!(message.starts_with("Rejected 0/1"));
        assert!(message.contains("Participation capacity unavailable"));
        assert!(message.contains(&format!("unit {unit}")));
    }

    #[test]
    fn encounter_receipt_counts_idle_and_moving_halts_in_the_same_batch() {
        let idle = UnitId::new(1001);
        let moving = UnitId::new(1002);
        let mut receipt = None;
        record(
            &mut receipt,
            &C::ClearMovementPlan { unit_id: idle },
            Ok(&R::NoMovementPlan(idle)),
            crate::simulation::SimulationResource::provisional().state(),
        );
        record(
            &mut receipt,
            &C::ClearMovementPlan { unit_id: moving },
            Ok(&R::MovementPlanCleared {
                unit_id: moving,
                coordinate: MicroHexCoord::new(0, -3),
                revision: 1,
            }),
            crate::simulation::SimulationResource::provisional().state(),
        );
        let mut feedback = ContextualOrderFeedback::default();
        receipt.unwrap().publish(&mut feedback, SimTick::ZERO, None);
        assert_eq!(
            feedback.message(),
            "Accepted 2/2 | Halt orders | 1 with no movement plan"
        );
    }
}
