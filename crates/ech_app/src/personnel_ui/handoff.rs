//! One command source for the shelf, order of battle and organisation panel.
//! A physical Battalion always stays a unit selection. Only proposals use its
//! existing formation ID. HQ counters and mixed selections are never converted.
use super::*;
use crate::toolbar::ToolbarAction;
use ech_sim::{
    BattleGroupAction, BattleGroupRequest, GameState, HandoffAction, HandoffDuties, HandoffResult,
    HandoffStatus,
};

mod briefing;
pub(super) use briefing::{handoff_text, loan_text};

pub(crate) fn physical_formation(
    state: &GameState,
    formations: &FormationSelection,
    units: &MapSelection,
) -> Option<FormationId> {
    if !formations.is_empty() {
        return None;
    }
    let unit = units.single_selected_unit()?;
    state
        .oob()
        .battalion_formation_for_unit(unit)
        .map(ech_sim::FormationRecord::id)
}

pub(super) fn sources(world: &World) -> Vec<FormationId> {
    let selected = world.resource::<FormationSelection>();
    let units = world.resource::<MapSelection>();
    if units.units().is_empty() {
        selected.iter().collect()
    } else {
        physical_formation(
            world.resource::<SimulationResource>().state(),
            selected,
            units,
        )
        .into_iter()
        .collect()
    }
}

pub(super) fn feedback(result: &HandoffResult) -> String {
    match result {
        HandoffResult::Completed(_) => "Handoff completed.".into(),
        // Existing duties and the live reason come from the record, including
        // after a retry or a reload, never from this one-time receipt.
        HandoffResult::Pending(_, reason) => format!("Pending · {reason} Current duties continue."),
        HandoffResult::Cancelled(_) => {
            "Handoff cancelled. Existing responsibilities remain in place.".into()
        }
        HandoffResult::Rejected(reason) => format!("Handoff rejected · {reason}"),
    }
}

fn name(state: &GameState, id: FormationId) -> &str {
    state
        .oob()
        .formation(id)
        .map_or("Unavailable", |r| r.technical_label())
}

fn destination(state: &GameState, action: HandoffAction) -> String {
    match action {
        HandoffAction::ReportAndJoin { superior, source } => {
            format!("Report to {} and join line {source}", name(state, superior))
        }
        HandoffAction::LeaveOwned(source) => format!("End owned line {source}"),
        HandoffAction::ReportTo(id) => format!("Transfer to {}", name(state, id)),
        HandoffAction::ReportToArmy { army, .. } => format!("Assign to {}", name(state, army)),
        HandoffAction::Independent => "Unassign to Independent Commands".into(),
        HandoffAction::Organic => "Return to organic command".into(),
        HandoffAction::Join(source) | HandoffAction::Withdraw(source) => {
            let owner = state
                .front_line_order(source)
                .map_or("the current command", |line| {
                    name(state, line.commanding_formation())
                });
            let verb = if matches!(action, HandoffAction::Join(_)) {
                "Join"
            } else {
                "Withdraw from"
            };
            format!("{verb} {owner} operation")
        }
    }
}

fn status(state: &GameState, id: FormationId) -> Option<String> {
    let record = state.handoff_for(id)?;
    let action = record.preview.destination_for(id).map_or_else(
        || destination(state, record.preview.action),
        |target| format!("Report to {}", name(state, target)),
    );
    Some(match &record.status {
        HandoffStatus::Waiting(reason) => format!(
            "Pending · {action}\n{reason} Review expires at tick {}.",
            record.deadline.value()
        ),
        HandoffStatus::Completed => format!("Last handoff completed · {action}"),
        HandoffStatus::Cancelled => format!("Last handoff cancelled · {action}"),
        HandoffStatus::Rejected(reason) => format!("Rejected · {action}\n{reason}"),
    })
}

fn counts(d: HandoffDuties) -> String {
    [
        ("Frontage", d.frontage),
        ("Offence", d.offensive),
        ("Defence", d.defensive),
        ("Fallback", d.fallback),
        ("Reserve", d.reserve),
        ("Relocating", d.relocation),
        ("Manual", d.manual),
        ("Engaged", d.engaged),
        ("On loan", d.loan),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .map(|(label, count)| format!("{label} {count}"))
    .collect::<Vec<_>>()
    .join("  ·  ")
}

/// Only called on a visible selection revision. Frontage and controller
/// snapshots can overlap, so their totals are labelled separately.
pub(crate) fn operation_brief(state: &GameState, id: FormationId) -> String {
    let duties = state.operation_participation(id);
    let mut text = format!(
        "Command {} Bn  ·  Frontage {}  ·  Offence {}  ·  Defence {}",
        reinforcement::size(state, id),
        duties.frontage,
        duties.offensive,
        duties.defensive
    );
    let other = counts(HandoffDuties {
        frontage: 0,
        offensive: 0,
        defensive: 0,
        ..duties
    });
    for line in [Some(other), status(state, id)]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
    {
        text.push('\n');
        text.push_str(&line);
    }
    text
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Duty {
    Detach,
    Organic,
    Join,
    Withdraw,
    Designate,
    ReleaseReserve,
    Commit,
    ReleaseLoan,
    CancelPending,
}

pub(super) fn setup(main: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    use Duty::*;
    let actions = [
        (Detach, "Unassign Command [U]"),
        (Organic, "Return to organic command"),
        (Join, "Join operation"),
        (Withdraw, "Leave Frontline [V]"),
        (Designate, "Designate as reserve"),
        (ReleaseReserve, "Release reserve"),
        (Commit, "Commit reserve"),
        (ReleaseLoan, "Release temporary attachment"),
        (CancelPending, "Cancel pending handoff"),
    ]
    .map(|(action, title)| (Action::Manage(manager::Control::Duty(action)), title));
    controls(main, theme, &actions);
}

#[derive(Default)]
pub(super) struct Options {
    pub(super) buttons: Vec<Duty>,
    pub(super) detail: String,
    pub(super) lock_transfer: bool,
    pub(super) physical: bool,
}

fn loan(state: &GameState, id: FormationId) -> Option<(&ech_sim::BattleGroup, UnitId)> {
    state.battle_groups().find_map(|group| {
        group
            .loans
            .iter()
            .find(|member| member.formation == id)
            .map(|member| (group, member.unit_id))
    })
}

fn pending(state: &GameState, id: FormationId) -> Option<u64> {
    state
        .handoff_for(id)
        .filter(|r| matches!(r.status, HandoffStatus::Waiting(_)))
        .map(|r| r.id)
}

/// Build controls for the current command, never by inferring availability
/// from idle counters. Validation runs again when the button is pressed.
pub(super) fn options(sim: &SimulationResource, ui: &PersonnelUi) -> Options {
    use Duty::*;
    let mut result = Options::default();
    let state = sim.state();
    let ids = ui.marked.iter().copied().collect::<Vec<_>>();
    if ids.is_empty()
        || ui.manager.assigning
        || ui.manager.chooser.is_some()
        || ui.manager.review.is_some()
    {
        return result;
    }
    let parent = |id| state.oob().effective_parent(id, state.clock().elapsed());
    if let Some(&id) = ids.iter().find(|&&id| pending(state, id).is_some()) {
        result.lock_transfer = true;
        result.detail = format!("{}\n{}", name(state, id), operation_brief(state, id));
        if ids
            .iter()
            .all(|&other| pending(state, other) == pending(state, id))
        {
            result.buttons.push(CancelPending);
        } else {
            result
                .detail
                .push_str("\nSelect the pending command alone to cancel.");
        }
        return result;
    }
    let Some(kind) = ids
        .first()
        .and_then(|&id| state.oob().formation(id))
        .map(|r| r.kind())
    else {
        return result;
    };
    if let [id] = ids.as_slice()
        && state.front_line_order_for_formation(*id).is_some()
        && !state.can_amend_operation(*id, false)
    {
        result.buttons.push(Withdraw);
    }
    if !ids.iter().all(|&id| {
        state.oob().formation(id).is_some_and(|r| {
            matches!(
                r.kind(),
                FormationKind::ArmyCorps
                    | FormationKind::Division
                    | FormationKind::Brigade
                    | FormationKind::Regiment
                    | FormationKind::BattalionFormation
                    | FormationKind::AdHocGroup
            )
        })
    }) {
        result.lock_transfer = true;
        if let [id] = ids.as_slice() {
            result.detail = operation_brief(state, *id);
        }
        return result;
    }
    if ids.iter().all(|&id| parent(id).is_some()) {
        result.buttons.push(Detach);
    }
    if ids.iter().all(|&id| {
        state
            .oob()
            .administrative_parent(id)
            .is_some_and(|home| Some(home.id()) != parent(id).map(|p| p.id()))
    }) {
        result.buttons.push(Organic);
    }
    let &[id] = ids.as_slice() else {
        return result;
    };
    result.physical = kind == FormationKind::BattalionFormation;
    let superior = parent(id);
    let source = superior.map_or("Independent", |r| r.technical_label());
    result.detail = format!(
        "{}  ·  {}\n{}",
        name(state, id),
        source,
        operation_brief(state, id)
    );
    if result.physical {
        if let Some((group, _)) = loan(state, id) {
            result
                .detail
                .push_str(&format!("\nTemporary loan · {}", group.name));
            result.buttons = vec![ReleaseLoan];
            result.lock_transfer = true;
            return result;
        }
        result.detail.push_str("\nAssign to a Regiment or Corps for ongoing command. Use a battle group for a temporary loan.");
    }
    if let Some(source) = state.operation_source_for(id) {
        let mut available = false;
        for (join, button) in [(true, Join), (false, Withdraw)] {
            if state.can_amend_operation(id, join) {
                result.buttons.push(button);
                available = true;
            }
        }
        if !available && let Some(owner) = sim.strategic_country() {
            let action = if state
                .front_line_order(source)
                .is_some_and(|line| line.participating_formations().contains(&id))
            {
                HandoffAction::Withdraw(source)
            } else {
                HandoffAction::Join(source)
            };
            if let Err(reason) = state.preview_handoff(owner, &[id], action) {
                result
                    .detail
                    .push_str(&format!("\nOperation unavailable · {reason}"));
            }
        }
    }
    if state.reserve_formation(id).is_some() {
        result.buttons.push(ReleaseReserve);
        if state
            .reserve_formation(id)
            .is_some_and(|reserve| reserve.committed.len() < reserve.participants.len())
        {
            result.buttons.push(Commit);
        }
    } else if superior.is_some_and(|p| p.capabilities().can_execute_operations())
        && state
            .oob()
            .formation(id)
            .is_some_and(|r| r.capabilities().is_independently_commandable())
    {
        result.buttons.push(Designate);
    }
    result
}

/// Pin the identity shown on the button. Losing the selection or changing
/// command relationships between display and press invalidates this shortcut.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct InspectorHandoff {
    unit: UnitId,
    id: FormationId,
    owner: CountryId,
    membership: u64,
    duty: Duty,
}

impl InspectorHandoff {
    pub(crate) fn label(self) -> &'static str {
        match self.duty {
            Duty::ReleaseLoan => "Release temporary attachment",
            Duty::Organic => "Return to organic command",
            _ => "Detach to independence",
        }
    }
}

pub(crate) fn inspector_handoff(
    sim: &SimulationResource,
    unit: UnitId,
) -> Option<InspectorHandoff> {
    let owner = sim.strategic_country()?;
    let state = sim.state();
    let record = state.oob().battalion_formation_for_unit(unit)?;
    let id = record.id();
    if !state.personnel_state().enabled()
        || sim.encounter_finished()
        || !sim.can_command_faction(record.faction())
        || state.command_formation_country(id) != Some(owner)
        || pending(state, id).is_some()
    {
        return None;
    }
    let superior = state.oob().effective_parent(id, state.clock().elapsed());
    let duty = if loan(state, id).is_some() {
        Duty::ReleaseLoan
    } else if state
        .oob()
        .administrative_parent(id)
        .is_some_and(|home| Some(home.id()) != superior.map(|p| p.id()))
    {
        Duty::Organic
    } else {
        superior?;
        Duty::Detach
    };
    Some(InspectorHandoff {
        unit,
        id,
        owner,
        membership: state.operational_membership_revision(),
        duty,
    })
}

pub(crate) fn review_inspector_handoff(world: &mut World, expected: InspectorHandoff) {
    let sim = world.resource::<SimulationResource>();
    if !world.contains_resource::<PersonnelUi>() || sim.strategic_country() != Some(expected.owner)
    {
        return;
    }
    let proposal = if sources(world) == [expected.id]
        && inspector_handoff(sim, expected.unit) == Some(expected)
    {
        prepare(sim, &[expected.id], expected.duty).and_then(|cmd| {
            sim.permits_command(&cmd)
                .then_some(cmd)
                .ok_or_else(|| "This command is outside your authority.".into())
        })
    } else {
        Err("Selection or duties changed. Check the battalion again.".into())
    };
    open_organisation(world, None);
    if world.resource::<HudLayout>().details() == HudDetails::Assignment {
        match proposal {
            Ok(command) => review_command(world, command),
            Err(reason) => world.resource_mut::<PersonnelUi>().feedback = reason,
        }
    }
}

pub(super) fn prepare(
    sim: &SimulationResource,
    ids: &[FormationId],
    duty: Duty,
) -> Result<GameCommand, String> {
    use Duty::*;
    let country = sim.strategic_country().ok_or("Select a country first.")?;
    let state = sim.state();
    let &id = ids.first().ok_or("Choose a command first.")?;
    let record = state
        .oob()
        .formation(id)
        .ok_or("The selected command no longer exists.")?;
    if ids
        .iter()
        .any(|&id| state.command_formation_country(id) != Some(country))
    {
        return Err("Select active commands belonging to your country.".into());
    }
    let action = match duty {
        Detach => HandoffAction::Independent,
        Organic => HandoffAction::Organic,
        Withdraw if !state.can_amend_operation(id, false) => {
            let line = state
                .front_line_order_for_formation(id)
                .ok_or("This command has no frontline duty to leave.")?;
            HandoffAction::LeaveOwned(line.id())
        }
        Join | Withdraw => {
            let source = state
                .operation_source_for(id)
                .ok_or("Select a subordinate of an active frontline command.")?;
            if duty == Join {
                HandoffAction::Join(source)
            } else {
                HandoffAction::Withdraw(source)
            }
        }
        CancelPending => {
            let key = pending(state, id).ok_or("This handoff is no longer pending.")?;
            if ids.iter().any(|&id| pending(state, id) != Some(key)) {
                return Err("Select one pending handoff to cancel.".into());
            }
            return Ok(GameCommand::CancelHandoff {
                issuing_faction: record.faction(),
                id: key,
            });
        }
        ReleaseLoan => {
            let (group, unit) =
                loan(state, id).ok_or("This temporary attachment has already ended.")?;
            let request = BattleGroupRequest {
                issuing_faction: group.faction,
                action: BattleGroupAction::Update {
                    group_id: group.id,
                    name: None,
                    add_units: Vec::new(),
                    remove_units: vec![unit],
                },
            };
            let preview = state
                .preview_battle_group(&request)
                .map_err(|e| e.to_string())?;
            return Ok(GameCommand::ApplyBattleGroup {
                preview: Box::new(preview),
                approved_handoffs: Vec::new(),
            });
        }
        Designate | ReleaseReserve | Commit => {
            if (duty == Designate) == state.reserve_formation(id).is_some() {
                return Err("Reserve duty changed. Check the current assignment.".into());
            }
            let owner = state
                .oob()
                .effective_parent(id, state.clock().elapsed())
                .ok_or("Choose a formation reporting to an operational command.")?;
            let action = if duty == Commit {
                ToolbarAction::CommitReserveFormation
            } else {
                ToolbarAction::ToggleReserveFormation
            };
            return crate::toolbar::reserve_command(sim, owner.id(), id, action);
        }
    };
    state
        .preview_handoff(country, ids, action)
        .map(|p| p.command())
        .map_err(|r| r.to_string())
}

pub(super) fn handle(world: &mut World, duty: Duty) {
    let ids = sources(world);
    let sim = world.resource::<SimulationResource>();
    let ui = world.resource::<PersonnelUi>();
    let proposal = if ids.iter().copied().eq(ui.marked.iter().copied())
        && options(sim, ui).buttons.contains(&duty)
    {
        prepare(sim, &ids, duty).and_then(|cmd| {
            sim.permits_command(&cmd)
                .then_some(cmd)
                .ok_or_else(|| "This command is outside your authority.".into())
        })
    } else {
        Err("Selection or duties changed. Review the command again.".into())
    };
    match proposal {
        Ok(cmd @ (GameCommand::Reorganise { .. } | GameCommand::ApplyBattleGroup { .. })) => {
            review_command(world, cmd)
        }
        Ok(cmd) => queued(world, cmd),
        Err(reason) => world.resource_mut::<PersonnelUi>().feedback = reason,
    }
    world.resource_mut::<PersonnelUi>().displayed = None;
    manager::scroll_top(world);
}
