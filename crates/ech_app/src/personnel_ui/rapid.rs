//! Fast reporting changes use the same country command and paged handoff review as Organise.
use super::*;
use crate::{
    hierarchy_input::gesture,
    selection::{CameraGestureMotion, CounterOverlapState, selection_cancel_key},
    toolbar::ActiveMapTool,
    units::micro_stacks::MicroCounterHover,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Portrait(gesture::Target),
    Headquarters(UnitId, FormationId),
    Front(ech_sim::FrontLineOrderId, u64, u64),
}

struct Press {
    stamp: gesture::Stamp,
    point: Vec2,
    target: Destination,
}

#[derive(Default, Resource)]
pub(super) struct Pending(Option<Press>);

/// Inspector actions describe the relationship the player actually saw.
/// Recheck it after deferred UI commands and before requesting a new review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandShortcut {
    Parent(FormationId),
    Withdraw(ech_sim::FrontLineOrderId),
    EndLine(ech_sim::FrontLineOrderId),
    Independent(FormationId),
    Transfer(FormationId),
}

impl CommandShortcut {
    pub(crate) fn choices(sim: &SimulationResource, id: FormationId) -> [Option<Self>; 4] {
        let game = sim.state();
        let Some(record) = game
            .oob()
            .formation(id)
            .filter(|f| f.is_active() && sim.can_command_faction(f.faction()))
        else {
            return [None; 4];
        };
        let parent = game
            .oob()
            .effective_parent(id, game.clock().elapsed())
            .map(|p| p.id());
        let mut actions = [parent.map(Self::Parent), None, None, None];
        if sim.encounter_finished()
            || sim
                .strategic_country()
                .is_none_or(|actor| game.command_formation_country(id) != Some(actor))
        {
            return actions;
        }
        actions[1] = if game.can_amend_operation(id, false) {
            game.operation_source_for(id).map(Self::Withdraw)
        } else {
            game.front_line_order_for_formation(id)
                .map(|line| Self::EndLine(line.id()))
        };
        if record.hq_unit().is_some()
            && matches!(
                record.kind(),
                ech_sim::FormationKind::ArmyCorps
                    | ech_sim::FormationKind::Army
                    | ech_sim::FormationKind::ArmyGroup
                    | ech_sim::FormationKind::AdHocGroup
                    | ech_sim::FormationKind::Division
                    | ech_sim::FormationKind::Brigade
                    | ech_sim::FormationKind::Regiment
            )
        {
            actions[2] = parent.map(Self::Independent);
            actions[3] = Some(Self::Transfer(id));
        }
        actions
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Parent(_) => "Go to parent",
            Self::Withdraw(_) => "Leave frontline [V]",
            Self::EndLine(_) => "Leave owned frontline [V]",
            Self::Independent(_) => "Make independent [U]",
            Self::Transfer(_) => "Transfer...",
        }
    }

    pub(crate) fn open(self, world: &mut World, owner: FormationId) {
        if !world.resource::<FormationSelection>().iter().eq([owner])
            || !world.resource::<MapSelection>().units().is_empty()
            || !Self::choices(world.resource::<SimulationResource>(), owner).contains(&Some(self))
        {
            manager::notify(world, "Command changed. Select the formation again.");
            return;
        }
        if blocked(world) {
            manager::notify(
                world,
                "Finish the active tool or review before changing command.",
            );
            return;
        }
        match self {
            Self::Parent(id) => inspect(world, id),
            Self::Withdraw(_) | Self::EndLine(_) => front_request(world, None),
            Self::Independent(_) => request(world, None),
            Self::Transfer(_) => super::open_assignment_choices(world),
        }
    }
}

fn destination(world: &mut World, point: Vec2, scale: f32) -> Result<Destination, &'static str> {
    if let Some(target) = gesture::hit(world, point) {
        return if target.parent.is_some() || target.panel == HudPanel::Assignment {
            Ok(Destination::Portrait(target))
        } else {
            Err("Independent opens the roster. Use U or Make independent to change command.")
        };
    }
    // Projection already applies visibility, the current zoom level and panel clipping.
    // Never infer an HQ from the terrain under a stack or a macro summary.
    let hover = world.get_resource::<MicroCounterHover>();
    let unit = hover.and_then(|hover| hover.unit).filter(|_| {
        hover.is_some_and(|h| !h.group_summary && h.rect.is_some_and(|r| r.contains(point / scale)))
    });
    let sim = world.resource::<SimulationResource>();
    let Some((unit, id)) =
        unit.and_then(|u| crate::selection::formation_for_hq(sim, u).map(|id| (u, id)))
    else {
        if !hover.is_some_and(|h| h.rect.is_some_and(|r| r.contains(point / scale)))
            && !world
                .get_resource::<CounterOverlapState>()
                .is_some_and(|overlaps| {
                    overlaps
                        .published()
                        .any(|(_, rect)| rect.contains(point / scale))
                })
        {
            let corps = world.resource::<FormationSelection>().iter().all(|id| {
                sim.state()
                    .oob()
                    .formation(id)
                    .is_some_and(|f| f.kind() == ech_sim::FormationKind::ArmyCorps)
            });
            if let Some((source, revision, participation)) =
                crate::frontline::assignment_at_cursor(world, corps)
            {
                return Ok(Destination::Front(source, revision, participation));
            }
        }
        return Err(
            "Ctrl + right-click a Corps, Army or Army Group portrait, physical HQ or exposed frontline.",
        );
    };
    if world
        .get_resource::<CounterOverlapState>()
        .is_some_and(|overlaps| {
            overlaps
                .published()
                .filter(|(_, rect)| rect.contains(point / scale))
                .nth(1)
                .is_some()
        })
    {
        return Err("Counters overlap. Use the superior's portrait to choose the destination.");
    }
    Ok(Destination::Headquarters(unit, id))
}

pub(super) fn context(world: &mut World, id: FormationId) {
    if blocked(world) || !world.resource::<FormationSelection>().iter().eq([id]) {
        return;
    }
    if CommandShortcut::choices(world.resource::<SimulationResource>(), id)
        .iter()
        .all(Option::is_none)
    {
        return;
    }
    crate::command_tray::close(world);
    inspect(world, id);
    crate::operational_ui::dossier::show_formation_command(world, id);
}

fn blocked(world: &World) -> bool {
    let ui = world.resource::<PersonnelUi>();
    ui.searching
        || ui.manager.press.is_some()
        || ui.manager.assigning
        || super::review_visible(world)
        || gesture::modal(world)
        || world
            .get_resource::<ActiveMapTool>()
            .is_some_and(|tool| *tool != ActiveMapTool::None)
        || world
            .get_resource::<crate::frontline::FrontLineToolState>()
            .is_some_and(|tool| tool.blocks_map_orders())
        || world
            .get_resource::<crate::relocation::RelocationUi>()
            .is_some_and(|ui| ui.blocks_map_orders())
        || world
            .get_resource::<CameraGestureMotion>()
            .is_some_and(|motion| motion.moving)
        || world
            .get_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
            .is_some_and(|s| s.delta != Vec2::ZERO)
}

/// Resolve both edges against the published geometry. A cancelled chord cannot fall
/// through to the right-button movement system, which consumes Ctrl at press.
pub(super) fn route(world: &mut World) {
    let mouse = world.resource::<ButtonInput<MouseButton>>();
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let unassign = keys.just_pressed(KeyCode::KeyU) && !control;
    let leave = keys.just_pressed(KeyCode::KeyV) && !control;
    let down = mouse.just_pressed(MouseButton::Right) && control;
    if !down && !unassign && !leave && world.resource::<Pending>().0.is_none() {
        return;
    }
    let up = mouse.just_released(MouseButton::Right);
    let held = mouse.pressed(MouseButton::Right);
    let cancelled = keys.any_pressed([
        KeyCode::ShiftLeft,
        KeyCode::ShiftRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]) || selection_cancel_key(keys)
        || mouse.any_pressed([MouseButton::Left, MouseButton::Middle])
        || mouse.any_just_released([MouseButton::Left, MouseButton::Middle])
        || blocked(world);
    let previous = world.resource_mut::<Pending>().0.take();
    if cancelled {
        return;
    }
    if !world.resource::<MapSelection>().units().is_empty() {
        if down || unassign || leave {
            manager::notify(world, "Select whole formations to change command.");
        }
        return;
    }
    if unassign || leave {
        if previous.is_none()
            && !held
            && !up
            && world
                .resource::<UiInputCapture>()
                .shortcut_available(|surface| {
                    world.get::<HudPanel>(surface) == Some(&HudPanel::Assignment)
                })
            && world
                .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>()
                .single(world)
                .is_ok_and(|window| window.focused)
        {
            if leave && !unassign {
                front_request(world, None);
            } else if !leave {
                request(world, None);
            }
        }
        return;
    }
    if !control || (!held && !up) {
        return;
    }
    let Some((stamp, point)) = gesture::Stamp::current(world) else {
        return;
    };
    let target = match destination(world, point, stamp.ratio()) {
        Ok(hit) => hit,
        Err(reason) => {
            if down {
                manager::notify(world, reason);
            }
            return;
        }
    };
    let press = if down {
        Press {
            stamp,
            point,
            target,
        }
    } else if let Some(press) = previous {
        press
    } else {
        return;
    };
    if press.stamp != stamp
        || target != press.target
        || point.distance(press.point) > 6. * stamp.ratio()
    {
        return;
    }
    if !up {
        world.resource_mut::<Pending>().0 = Some(press);
        return;
    }
    let parent = match target {
        Destination::Front(source, ..) => return front_request(world, Some(source)),
        Destination::Headquarters(_, id) => Some(id),
        Destination::Portrait(hit) => hit.parent,
    };
    request(world, parent);
}

fn front_request(world: &mut World, target: Option<ech_sim::FrontLineOrderId>) {
    let ids = world
        .resource::<FormationSelection>()
        .iter()
        .collect::<Vec<_>>();
    let sim = world.resource::<SimulationResource>();
    if ids.is_empty() {
        manager::notify(
            world,
            "Select a formation card or double-click its HQ first.",
        );
        return;
    }
    let proposal = (|| {
        let country = sim.strategic_country().ok_or("Select a country first.")?;
        let state = sim.state();
        let Some(source) = target else {
            return handoff::prepare(sim, &ids, handoff::Duty::Withdraw);
        };
        let superior = state
            .front_line_order(source)
            .ok_or("Frontline changed.")?
            .commanding_formation();
        let action = if ids
            .iter()
            .all(|&id| state.operation_source_for(id) == Some(source))
        {
            ech_sim::HandoffAction::Join(source)
        } else {
            ech_sim::HandoffAction::ReportAndJoin { superior, source }
        };
        state
            .preview_handoff(country, &ids, action)
            .map(|p| p.command())
            .map_err(|r| r.to_string())
    })();
    match proposal {
        Ok(cmd) if sim.permits_command(&cmd) => {
            crate::command_tray::close(world);
            review_command(world, cmd);
        }
        Ok(_) => manager::notify(world, "That frontline is outside your command."),
        Err(reason) => manager::notify(world, &format!("Frontline · {reason}")),
    }
}

pub(super) fn request(world: &mut World, parent: Option<FormationId>) {
    let ids: Vec<_> = world.resource::<FormationSelection>().iter().collect();
    if ids.is_empty() || !world.resource::<MapSelection>().units().is_empty() {
        manager::notify(world, "Select whole formations to change command.");
        return;
    }
    let sim = world.resource::<SimulationResource>();
    let Some(owner) = sim.strategic_country() else {
        return;
    };
    if parent.is_some_and(|parent| {
        ids.iter().all(|&id| {
            sim.state()
                .oob()
                .effective_parent(id, sim.state().clock().elapsed())
                .is_some_and(|current| current.id() == parent)
        })
    }) {
        manager::notify(
            world,
            "Already reports here. Use Make independent [U] to leave the command.",
        );
        return;
    }
    let proposal = match sim.state().preview_rapid_assignment(owner, &ids, parent) {
        Ok(proposal) if sim.permits_command(&proposal.command) => proposal,
        Ok(_) => {
            manager::notify(world, "This country cannot change that command.");
            return;
        }
        Err(reason) => {
            manager::notify(world, &format!("Cannot change command · {reason}"));
            return;
        }
    };
    crate::command_tray::close(world);
    if proposal.requires_review {
        review_command(world, proposal.command);
    } else {
        manager::cancel(world);
        queued(world, proposal.command);
    }
}
