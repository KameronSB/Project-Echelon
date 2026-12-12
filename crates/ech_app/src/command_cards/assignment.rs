//! Direct destinations are UI hits only. The same personnel review and
//! admission paths own a right click, keyboard shortcut and a completed drop.
use super::*;

pub(crate) fn card_entity(world: &mut World, target: FormationId) -> Option<Entity> {
    world
        .query::<(Entity, &CardLabel)>()
        .iter(world)
        .find_map(|(entity, label)| (label.id == target).then_some(entity))
}

/// Resolve physical pixels against the actual clipped faces. Breadcrumbs are
/// navigation links, never accidental drop targets.
pub(crate) fn card_at_point(world: &mut World, point: Vec2) -> Option<FormationId> {
    let rect = world
        .get_resource::<HudLayout>()?
        .rect(HudPanel::CommandCards)?;
    let window = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .ok()?;
    let scale = UiScaleContext::from_window(window, world.resource::<bevy::ui::UiScale>().0);
    let screen = point / window.scale_factor();
    if !rect.contains(scale.screen_to_ui(screen)?)
        || world
            .get_resource::<crate::combat::CombatPanelState>()
            .is_some_and(|battle| battle.contains_pointer(Some(screen), scale))
    {
        return None;
    }
    world
        .query::<(
            &CardLabel,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&bevy::ui::CalculatedClip>,
            &InheritedVisibility,
            &Visibility,
        )>()
        .iter(world)
        .find_map(|(label, node, transform, clip, inherited, visible)| {
            (inherited.get()
                && *visible != Visibility::Hidden
                && crate::ui_theme::ui_node_contains_point(node, transform, clip, point))
            .then_some(label.id)
        })
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    origin: Vec2,
    source: FormationId,
    selection: u64,
    physical: Option<FormationId>,
    from_tree: bool,
    membership: u64,
}

/// Ordinary presses still select on release. A drag may propose only the
/// original selected group, onto a different card, at the original revision.
#[allow(clippy::too_many_arguments)]
pub(super) fn route(
    mut commands: Commands,
    mut drag: Local<Option<Drag>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    scale: Res<bevy::ui::UiScale>,
    sim: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    selection: Res<FormationSelection>,
    units: Res<MapSelection>,
    hud: Res<HudLayout>,
    browser: Option<Res<crate::oob_panel::OobPanelState>>,
    cache: Res<CorpsCommandCardCache>,
    capture: Res<CorpsCommandCardPointerCapture>,
    cards: Query<(&CardLabel, &Interaction)>,
) {
    let physical = crate::personnel_ui::physical_formation(sim.state(), &selection, &units);
    if !hud.visible(HudPanel::CommandCards)
        || cache.structure != Some(Structure::current(&sim, *policy))
        || keys.pressed(KeyCode::Escape)
        || mouse.pressed(MouseButton::Middle)
        || (physical.is_none() && (selection.is_empty() || !units.units().is_empty()))
    {
        *drag = None;
        return;
    }
    let Some(window) = windows.single().ok().filter(|window| window.focused) else {
        *drag = None;
        return;
    };
    let Some(point) = window.physical_cursor_position() else {
        *drag = None;
        return;
    };
    if mouse.just_pressed(MouseButton::Right) {
        *drag = None;
        if capture.active && !mouse.pressed(MouseButton::Left) {
            commands.queue(move |world: &mut World| {
                if let Some(target) = card_at_point(world, point) {
                    propose(world, target);
                }
            });
        }
        return;
    }
    let tree_row = browser
        .as_deref()
        .and_then(|state| state.pressed_formation());
    if mouse.just_pressed(MouseButton::Left) {
        let id = tree_row.or_else(|| {
            cards.iter().find_map(|(label, interaction)| {
                (*interaction == Interaction::Pressed).then_some(label.id)
            })
        });
        *drag = id
            .filter(|id| selection.contains(*id) || physical == Some(*id))
            .map(|source| Drag {
                physical,
                origin: point,
                selection: selection.revision(),
                source,
                from_tree: tree_row.is_some(),
                membership: sim.state().operational_membership_revision(),
            });
    }
    if mouse.just_released(MouseButton::Left) {
        if let Some(press) = drag.take()
            && press.selection == selection.revision()
            && press.physical == physical
            && press.membership == sim.state().operational_membership_revision()
            && (!press.from_tree || tree_row == Some(press.source))
            && capture.active
            && point.distance(press.origin) > 6. * window.scale_factor() * scale.0
        {
            commands.queue(move |world: &mut World| {
                if let Some(target) = card_at_point(world, point)
                    && target != press.source
                {
                    propose(world, target);
                }
            });
        }
    } else if !mouse.pressed(MouseButton::Left) {
        *drag = None;
    }
}

pub(super) fn propose(world: &mut World, target: FormationId) {
    if !world.resource::<FormationSelection>().contains(target)
        && super::card_entity(world, target).is_some()
    {
        crate::personnel_ui::propose_card_assignment(world, target);
    }
}

/// Only visible cards need hints. Reuse a stable source slice across hover
/// and pointer motion. Dragged roster sources supersede ordinary selection.
#[derive(Default)]
pub(super) struct Sources {
    dependencies: Option<(Option<ech_sim::CountryId>, [u64; 8])>,
    revision: Option<(u64, Option<FormationId>)>,
    dragging: bool,
    ids: Vec<FormationId>,
}

impl Sources {
    pub(super) fn destinations_changed(&mut self, sim: &SimulationResource) -> bool {
        let state = sim.state();
        let key = (
            sim.strategic_country(),
            [
                state.operational_membership_revision(),
                state.independent_commands_revision(),
                state.oob_structure_revision(),
                state.manoeuvre_roster_revision(),
                state.battle_group_revision(),
                state.handoff_revision(),
                state.front_line_revision(),
                state.combat_revision(),
            ],
        );
        self.dependencies.replace(key) != Some(key)
    }

    pub(super) fn refresh(
        &mut self,
        selection: &FormationSelection,
        units: &MapSelection,
        sim: &SimulationResource,
        roster: Option<&crate::personnel_ui::PersonnelUi>,
    ) -> bool {
        if let Some(ids) = roster.and_then(crate::personnel_ui::dragging_formations) {
            if self.dragging && ids == self.ids {
                return false;
            }
            self.dragging = true;
            self.ids.clear();
            self.ids.extend_from_slice(ids);
        } else {
            let physical = crate::personnel_ui::physical_formation(sim.state(), selection, units);
            let revision = (physical.is_some() || units.units().is_empty())
                .then(|| (selection.revision(), physical));
            if !self.dragging && self.revision == revision {
                return false;
            }
            self.dragging = false;
            self.revision = revision;
            self.ids.clear();
            if revision.is_some() {
                self.ids.extend(selection.iter().chain(physical));
            }
        }
        true
    }

    pub(super) fn hint(
        &self,
        sim: &SimulationResource,
        target: FormationId,
    ) -> Option<Result<String, String>> {
        if self.ids.is_empty()
            || self.ids.contains(&target)
            || self.ids.iter().any(|&id| {
                !sim.state().oob().formation(id).is_some_and(|record| {
                    record.kind() == ech_sim::FormationKind::BattalionFormation
                        || crate::operational_ui::formation_is_command_candidate(record)
                })
            })
        {
            return None;
        }
        crate::personnel_ui::card_assignment_hint(
            sim.state(),
            sim.strategic_country()?,
            &self.ids,
            target,
        )
    }
}
