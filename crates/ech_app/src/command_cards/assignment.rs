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
    if let (Some(cards), Some(policy)) = (
        world.get_resource::<CorpsCommandCardCache>(),
        world.get_resource::<CombatVisibilityPolicy>(),
    ) && cards.structure != Some(Structure::current(world.resource(), *policy))
    {
        return None;
    }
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

/// Preserve ordinary release selection. A shelf press is supplied explicitly
/// for the same retained-node interaction used by keyboard activation.
pub(super) fn route(world: &mut World) {
    if !world.contains_resource::<crate::personnel_ui::PersonnelUi>() {
        return;
    }
    let mouse = world.resource::<ButtonInput<MouseButton>>();
    let card = if mouse.just_pressed(MouseButton::Left)
        && world
            .resource::<HudLayout>()
            .visible(HudPanel::CommandCards)
        && world.resource::<CorpsCommandCardCache>().structure
            == Some(Structure::current(
                world.resource(),
                *world.resource::<CombatVisibilityPolicy>(),
            )) {
        world
            .query::<(&CardLabel, &Interaction)>()
            .iter(world)
            .find_map(|(card, interaction)| {
                (*interaction == Interaction::Pressed).then_some(card.id)
            })
    } else {
        None
    };
    crate::personnel_ui::assignment_pointer(world, card);
}

pub(super) fn propose(world: &mut World, target: FormationId) {
    if super::card_entity(world, target).is_some() {
        crate::personnel_ui::propose_card_assignment(world, target);
    }
}

/// Only visible cards need hints. Reuse a stable source slice across hover
/// and pointer motion. Dragged roster sources supersede ordinary selection.
#[derive(Default)]
pub(crate) struct Sources {
    dependencies: Option<(Option<ech_sim::CountryId>, [u64; 8])>,
    revision: Option<(u64, Option<FormationId>)>,
    dragging: bool,
    ids: Vec<FormationId>,
    visible: std::collections::BTreeMap<
        FormationId,
        Option<crate::hierarchy_input::gesture::Availability>,
    >,
}

impl Sources {
    fn destinations_changed(&mut self, sim: &SimulationResource) -> bool {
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

    pub(crate) fn refresh(
        &mut self,
        selection: &FormationSelection,
        units: &MapSelection,
        sim: &SimulationResource,
        roster: Option<&crate::personnel_ui::PersonnelUi>,
    ) -> bool {
        let changed = self.destinations_changed(sim);
        if changed {
            self.visible.clear();
        }
        if let Some(ids) = roster.and_then(crate::personnel_ui::dragging_formations) {
            if self.dragging && ids == self.ids {
                return changed;
            }
            self.dragging = true;
            self.ids.clear();
            self.ids.extend_from_slice(ids);
        } else {
            let physical = crate::personnel_ui::physical_formation(sim.state(), selection, units);
            let revision = (physical.is_some() || units.units().is_empty())
                .then(|| (selection.revision(), physical));
            if !self.dragging && self.revision == revision {
                return changed;
            }
            self.dragging = false;
            self.revision = revision;
            self.ids.clear();
            if revision.is_some() {
                self.ids.extend(selection.iter().chain(physical));
            }
        }
        self.visible.clear();
        true
    }

    pub(crate) fn level(
        &mut self,
        sim: &SimulationResource,
        id: FormationId,
    ) -> Option<crate::hierarchy_input::gesture::Availability> {
        if self.ids.is_empty() {
            return None;
        }
        if let Some(level) = self.visible.get(&id) {
            return *level;
        }
        let level = self
            .hint(sim, id)
            .as_ref()
            .map(crate::hierarchy_input::gesture::Availability::of);
        // Keep only a few pages of presentation results, even for large forces.
        if self.visible.len() >= 48 {
            self.visible.clear();
        }
        self.visible.insert(id, level);
        level
    }

    pub(super) fn hint(
        &self,
        sim: &SimulationResource,
        target: FormationId,
    ) -> Option<crate::hierarchy_input::gesture::Hint> {
        if self.ids.is_empty()
            || self.ids.contains(&target)
            // Selecting an independent command should not mark its peers
            // as errors across the shelf and OOB. Drags and individual
            // Battalion selections still show all candidate hosts.
            || (!self.dragging
                && self.revision.is_some_and(|(_, physical)| physical.is_none())
                && sim.state().oob().formation(target).is_some_and(|record| matches!(
                    record.kind(),
                    ech_sim::FormationKind::Division
                        | ech_sim::FormationKind::Regiment
                        | ech_sim::FormationKind::Brigade
                )))
            || self.ids.iter().any(|&id| {
                !sim.state().oob().formation(id).is_some_and(|record| {
                    record.kind() == ech_sim::FormationKind::BattalionFormation
                        || crate::operational_ui::formation_is_command_candidate(record)
                })
            })
        {
            return None;
        }
        crate::personnel_ui::assignment_hint(
            sim.state(),
            sim.strategic_country()?,
            &self.ids,
            target,
        )
    }
}
