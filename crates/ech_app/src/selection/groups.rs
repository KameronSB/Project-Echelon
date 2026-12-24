//! Session-local number groups. Store stable selected identities, never a
//! command's current descendants or a snapshot of authoritative state.
use super::*;
use crate::{
    hud::{HudLayout, HudPanel},
    operational_ui::{FormationSelection, InspectorFocus, InspectorState},
    ui_theme::UiInputCapture,
};
use ech_sim::{CountryId, FormationId};

#[cfg(test)]
mod tests;

const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct GroupInput;

#[derive(Resource, Default)]
pub(crate) struct SelectionGroups {
    slots: [Option<Group>; 10],
    pending: Option<(usize, bool)>,
}

struct Group {
    owner: CountryId,
    units: UnitSelection,
    commands: Vec<FormationId>,
    primary: Option<FormationId>,
    command_focus: bool,
    mixed: bool,
}

impl Group {
    fn capture(
        sim: &SimulationResource,
        units: &MapSelection,
        commands: Option<&FormationSelection>,
        inspector: &InspectorState,
    ) -> Self {
        Self {
            owner: sim.controlled_country(),
            units: units.units().clone(),
            commands: commands
                .into_iter()
                .flat_map(FormationSelection::iter)
                .collect(),
            primary: commands.and_then(FormationSelection::selected),
            command_focus: inspector.focus() == InspectorFocus::Formation,
            mixed: commands.is_some_and(|ids| units.explicit_mixed(ids)),
        }
    }

    /// A changed hierarchy may make two formerly separate commands overlap.
    /// Reject the whole recall before touching either half of a mixed selection.
    fn valid(&self, sim: &SimulationResource, policy: CombatVisibilityPolicy) -> bool {
        let state = sim.state();
        let oob = state.oob();
        self.owner == sim.controlled_country()
            && self.units.iter().all(|id| {
                state.unit_country(id) == Some(self.owner)
                    && state.unit(id).is_some_and(|u| {
                        policy.permits(u.faction())
                            && u.disposition() != ech_sim::UnitDisposition::Disbanded
                    })
            })
            && self.commands.iter().copied().all(|id| {
                state.command_formation_country(id) == Some(self.owner)
                    && oob.formation(id).is_some_and(|f| {
                        f.is_active()
                            && policy.permits(f.faction())
                            && (self.commands.len() == 1
                                || crate::operational_ui::formation_is_command_candidate(f))
                    })
            })
            && (self.commands.len() < 2
                || oob.canonicalise_operational_selection(&self.commands, sim.clock().elapsed())
                    == self.commands)
    }

    fn restore(
        &self,
        context: &mut SelectionContext,
        sim: &SimulationResource,
        policy: CombatVisibilityPolicy,
        units: &mut MapSelection,
        inspector: &mut InspectorState,
    ) -> bool {
        if !self.valid(sim, policy) || (!self.commands.is_empty() && context.formations.is_none()) {
            return false;
        }
        if let Some(id) = self.units.primary() {
            if !context.select_physical_range(
                id,
                self.units.iter(),
                sim,
                policy,
                units,
                inspector,
                false,
            ) {
                return false;
            }
        } else {
            units.clear_units();
            units.set_selected(None);
        }
        if let Some(formations) = context.formations.as_deref_mut() {
            formations.replace_commands(&self.commands, self.primary);
            if self.mixed {
                units.mark_mixed(Some(formations));
            }
        }
        if !self.commands.is_empty() && (self.command_focus || self.units.is_empty()) {
            inspector.focus_formation();
            context.activate_hq_selection(false);
        }
        true
    }
}

pub(super) fn install(app: &mut App) {
    app.init_session_resource::<SelectionGroups>()
        .add_session_systems(
            PreUpdate,
            read_chord
                .in_set(GroupInput)
                .after(bevy::input::InputSystems)
                .before(crate::oob_panel::OobBrowserInput),
        )
        .add_session_systems(
            PreUpdate,
            apply_chord
                .after(GroupInput)
                .after(crate::ui_theme::route_ui_input),
        );
}

/// Read before tree navigation consumes key transitions. Commit only after
/// editor, search, modal and keyboard focus routing for this frame.
fn read_chord(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut groups: ResMut<SelectionGroups>,
) {
    if groups.pending.is_some() {
        groups.pending = None;
    }
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if ctrl == alt
        || keys.any_pressed([
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
            KeyCode::Escape,
        ])
        || mouse.get_pressed().next().is_some()
        || mouse.get_just_released().next().is_some()
        || !windows.single().is_ok_and(|window| window.focused)
    {
        return;
    }
    if let Some(slot) = DIGITS.iter().position(|key| keys.just_pressed(*key)) {
        groups.pending = Some((slot, ctrl));
    }
}

#[derive(SystemParam)]
struct Blockers<'w> {
    capture: Option<Res<'w, UiInputCapture>>,
    browser: Option<Res<'w, crate::oob_panel::OobPanelState>>,
    hud: Option<Res<'w, HudLayout>>,
    editor: Option<Res<'w, crate::battle_groups::BattleGroupUi>>,
    relocation: Option<Res<'w, crate::relocation::RelocationUi>>,
}

impl Blockers<'_> {
    fn blocked(&self) -> bool {
        self.capture.as_deref().is_some_and(|capture| {
            capture.keyboard_focused()
                && !self
                    .browser
                    .as_deref()
                    .is_some_and(crate::oob_panel::OobPanelState::browsing_tree)
        }) || self.hud.as_deref().is_some_and(|hud| {
            [HudPanel::Menu, HudPanel::Assignment, HudPanel::Relocation]
                .into_iter()
                .any(|panel| hud.visible(panel))
        }) || self
            .editor
            .as_deref()
            .is_some_and(crate::battle_groups::BattleGroupUi::blocks_simulation)
            || self
                .relocation
                .as_deref()
                .is_some_and(crate::relocation::RelocationUi::blocks_map_orders)
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_chord(
    mut groups: ResMut<SelectionGroups>,
    sim: Res<SimulationResource>,
    mut units: ResMut<MapSelection>,
    mut context: SelectionContext,
    mut inspector: ResMut<InspectorState>,
    policy: Option<Res<CombatVisibilityPolicy>>,
    blockers: Blockers,
    mut feedback: ResMut<ContextualOrderFeedback>,
) {
    if groups.pending.is_none() {
        return;
    }
    let Some((slot, store)) = groups.pending.take() else {
        return;
    };
    if blockers.blocked() || context.terrain_drafting() {
        return;
    }
    let policy = policy.as_deref().copied().unwrap_or_default();
    if store {
        let group = Group::capture(&sim, &units, context.formations.as_deref(), &inspector);
        if group.commands.is_empty() && group.units.is_empty() {
            groups.slots[slot] = None;
            feedback.set(format!("Group {slot} cleared."));
        } else if !group.valid(&sim, policy) {
            feedback.set("Select visible units or commands of your country to save a group.");
        } else {
            feedback.set(format!(
                "Group {slot} saved · {} commands · {} units · Alt+{slot} recalls",
                group.commands.len(),
                group.units.iter().len()
            ));
            groups.slots[slot] = Some(group);
        }
    } else if let Some(group) = &groups.slots[slot] {
        if group.restore(&mut context, &sim, policy, &mut units, &mut inspector) {
            feedback.set(format!(
                "Group {slot} selected · {} commands · {} units",
                group.commands.len(),
                group.units.iter().len()
            ));
        } else {
            feedback.set(format!(
                "Group {slot} unavailable or overlapping. Select again and press Ctrl+{slot}."
            ));
        }
    } else {
        feedback.set(format!(
            "Group {slot} is empty. Ctrl+{slot} saves the selection."
        ));
    }
}
