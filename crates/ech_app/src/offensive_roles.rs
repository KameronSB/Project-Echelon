//! Selected-plan observation only. Stable IDs can later feed explicit commands;
//! filters and ordinary unit selection never change operational membership.
use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*, ui::FocusPolicy, window::PrimaryWindow};
use ech_sim::{
    GameState, OffensiveLocalRole, OffensiveParticipantStatus, OffensivePlan, OffensivePlanId,
    UnitId,
};

use super::OffensiveTool;
use crate::{selection::MapSelection, simulation::SimulationResource};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RoleFilter {
    All,
    Hold,
    Attack,
    Support,
    Reserve,
    Exploiting,
}

impl RoleFilter {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::All => "All participants",
            Self::Hold => "Hold",
            Self::Attack => "Attack",
            Self::Support => "Support",
            Self::Reserve => "Reserve waiting",
            Self::Exploiting => "Committed / exploiting reserve",
        }
    }
    const fn badge(self) -> &'static str {
        match self {
            Self::All => "*",
            Self::Hold => "H",
            Self::Attack => "A",
            Self::Support => "S",
            Self::Reserve => "R",
            Self::Exploiting => "E",
        }
    }
}

#[derive(Default)]
pub(crate) struct ParticipantRoles {
    plan: Option<OffensivePlanId>,
    revision: Option<u64>,
    pub(crate) filter: Option<RoleFilter>,
    roles: BTreeMap<UnitId, RoleFilter>,
    cohort: Vec<UnitId>,
    pub(crate) rebuilds: u64,
    pub(crate) changed_entries: u64,
}

impl ParticipantRoles {
    pub(crate) fn refresh(&mut self, state: &GameState, plan: Option<&OffensivePlan>) {
        let id = plan.map(|plan| plan.id);
        if self.plan != id {
            self.filter = None;
            self.plan = id;
            self.revision = None;
            self.roles.clear();
            self.cohort.clear();
        }
        let revision = plan.map(|plan| plan.revision);
        if self.revision == revision {
            return;
        }
        self.revision = revision;
        let mut roles = BTreeMap::new();
        let mut cohort = Vec::new();
        if let Some(plan) = plan {
            for participant in &plan.execution.participants {
                let id = participant.unit_id;
                if participant.status == OffensiveParticipantStatus::Removed
                    || !state
                        .unit(id)
                        .is_some_and(|unit| unit.is_on_map() && unit.faction() == plan.faction)
                {
                    continue;
                }
                if plan.execution.reserves.selected.contains(&id) {
                    cohort.push(id);
                }
                let role = if plan.execution.breakthroughs.is_committed(id) {
                    RoleFilter::Exploiting
                } else {
                    match participant.decision.role {
                        OffensiveLocalRole::Hold => RoleFilter::Hold,
                        OffensiveLocalRole::Attack => RoleFilter::Attack,
                        OffensiveLocalRole::Support => RoleFilter::Support,
                        OffensiveLocalRole::Reserve => RoleFilter::Reserve,
                    }
                };
                roles.insert(id, role);
            }
        }
        cohort.sort_unstable();
        cohort.dedup();
        self.changed_entries += roles
            .iter()
            .filter(|(id, role)| self.roles.get(id) != Some(role))
            .count() as u64
            + self
                .roles
                .keys()
                .filter(|id| !roles.contains_key(id))
                .count() as u64;
        self.roles = roles;
        self.cohort = cohort;
        self.rebuilds += 1;
    }

    pub(crate) fn clear(&mut self) {
        *self = Self {
            rebuilds: self.rebuilds,
            changed_entries: self.changed_entries,
            ..Self::default()
        };
    }

    pub(crate) fn toggle(&mut self, filter: RoleFilter) {
        self.filter = if self.filter == Some(filter) {
            None
        } else {
            Some(filter)
        };
    }

    pub(crate) fn highlighted(&self) -> impl Iterator<Item = (UnitId, RoleFilter)> + '_ {
        self.roles
            .iter()
            .filter(|(_, role)| {
                self.filter
                    .is_some_and(|filter| filter == RoleFilter::All || filter == **role)
            })
            .map(|(id, role)| (*id, *role))
    }

    pub(crate) fn select_reserves(
        &self,
        selection: &mut MapSelection,
        simulation: &SimulationResource,
        waiting_only: bool,
    ) {
        let ids = self
            .cohort
            .iter()
            .copied()
            .filter(|id| {
                (!waiting_only || self.roles.get(id) == Some(&RoleFilter::Reserve))
                    && simulation.unit(*id).is_some_and(|unit| unit.is_on_map())
            })
            .collect::<Vec<_>>();
        selection.select_units(&ids, simulation, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::FactionId;

    #[test]
    fn paused_role_badge_entities_tooltips_and_scaled_camera_positions_settle() {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
        let simulation = SimulationResource::provisional();
        let unit = simulation
            .state()
            .units()
            .find(|unit| {
                unit.faction() == FactionId::SideA && unit.role() == ech_sim::UnitRole::Battalion
            })
            .unwrap();
        let id = unit.id();
        let world = crate::units::unit_world_position(unit, simulation.state()).unwrap();
        let baseline = simulation.state().clone();
        let work = baseline.work_diagnostics();
        let mut tool = OffensiveTool::default();
        tool.roles.roles.insert(id, RoleFilter::Reserve);
        tool.roles.filter = Some(RoleFilter::All);
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(tool)
            .init_resource::<RoleBadges>()
            .insert_resource(bevy::ui::UiScale(2.0))
            .add_systems(Update, render_role_badges);
        let mut projection = OrthographicProjection::default_3d();
        projection.scale = 0.1;
        projection.update(1280., 720.);
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1280, 720),
                    scale_factor: 1.,
                }),
                ..default()
            },
            ..default()
        };
        let transform = GlobalTransform::from(
            Transform::from_translation(world + Vec3::Y * 100.).looking_at(world, Vec3::Z),
        );
        let point =
            camera.world_to_viewport(&transform, world).unwrap() / 2. + Vec2::new(10., -22.);
        app.world_mut()
            .spawn((camera, transform, Camera3d::default()));
        let mut window = Window::default();
        window.resolution.set(1280., 720.);
        window.set_cursor_position(Some((point + Vec2::splat(5.)) * 2.));
        app.world_mut().spawn((window, PrimaryWindow));
        app.update();
        app.update();
        let entities = app.world().resource::<RoleBadges>().entities.clone();
        assert_eq!(entities.len(), 1);
        let entity = entities[&id];
        assert_eq!(app.world().get::<Text>(entity).unwrap().0, "R");
        assert_eq!(app.world().get::<Node>(entity).unwrap().left, px(point.x));
        let tooltip = app.world().resource::<RoleBadges>().tooltip.unwrap();
        assert!(
            app.world()
                .get::<Text>(tooltip)
                .unwrap()
                .contains("Reserve waiting")
        );
        assert_eq!(
            *app.world().get::<Visibility>(tooltip).unwrap(),
            Visibility::Visible
        );
        for _ in 0..100 {
            app.update();
        }
        assert_eq!(app.world().resource::<RoleBadges>().entities, entities);
        app.world_mut().resource_mut::<OffensiveTool>().close();
        app.update();
        assert!(app.world().resource::<RoleBadges>().entities.is_empty());
        assert!(app.world().get_entity(entity).is_err());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &baseline
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
    }

    #[test]
    fn all_role_filters_and_cohort_selection_are_local_stable_id_operations() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let work = before.work_diagnostics();
        let ids = before
            .units()
            .filter(|unit| {
                unit.faction() == FactionId::SideA && unit.role() == ech_sim::UnitRole::Battalion
            })
            .take(5)
            .map(|unit| unit.id())
            .collect::<Vec<_>>();
        let roles = [
            RoleFilter::Hold,
            RoleFilter::Attack,
            RoleFilter::Support,
            RoleFilter::Reserve,
            RoleFilter::Exploiting,
        ];
        let mut view = ParticipantRoles {
            roles: ids.iter().copied().zip(roles).collect(),
            cohort: vec![ids[3], ids[4]],
            ..Default::default()
        };
        let mut selection = MapSelection::default();
        selection.select_unit(ids[0], FactionId::SideA, false);
        for (index, filter) in roles.into_iter().enumerate() {
            view.toggle(filter);
            assert_eq!(
                view.highlighted().map(|(id, _)| id).collect::<Vec<_>>(),
                [ids[index]]
            );
            assert_eq!(selection.units().iter().collect::<Vec<_>>(), [ids[0]]);
            view.toggle(filter);
            assert_eq!(view.highlighted().count(), 0);
        }
        view.toggle(RoleFilter::All);
        assert_eq!(
            view.highlighted().map(|(id, _)| id).collect::<Vec<_>>(),
            ids
        );
        view.select_reserves(&mut selection, &simulation, false);
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            [ids[3], ids[4]],
            "cohort includes the committed reserve"
        );
        view.select_reserves(&mut selection, &simulation, true);
        assert_eq!(selection.units().iter().collect::<Vec<_>>(), [ids[3]]);
        for _ in 0..100 {
            view.select_reserves(&mut selection, &simulation, false);
            assert_eq!(selection.units().primary(), Some(ids[4]));
        }
        assert_eq!(simulation.state(), &before);
        assert_eq!(simulation.state().work_diagnostics(), work);
    }
}

#[derive(Resource, Default)]
pub(super) struct RoleBadges {
    entities: BTreeMap<UnitId, Entity>,
    tooltip: Option<Entity>,
}

#[derive(SystemParam)]
pub(super) struct RoleBadgeViewport<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    scale: Option<Res<'w, bevy::ui::UiScale>>,
}

/// Screen-space badges occupy a small corner beside the counter, with no filled
/// map-cell overlay. Camera projection is visual work over the selected set only.
pub(super) fn render_role_badges(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    tool: Res<OffensiveTool>,
    viewport: RoleBadgeViewport,
    mut badges: ResMut<RoleBadges>,
    mut nodes: Query<(&mut Node, &mut Text, &mut Visibility)>,
) {
    let (Ok(window), Ok((camera, transform))) =
        (viewport.windows.single(), viewport.cameras.single())
    else {
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(
        window,
        viewport.scale.as_deref().map_or(1.0, |scale| scale.0),
    );
    let mut visible = BTreeMap::new();
    let mut tooltip = None;
    let mut stack_ranks = BTreeMap::<ech_core::MicroHexCoord, usize>::new();
    for (id, role) in tool.roles.highlighted() {
        let Some(unit) = simulation.unit(id).filter(|unit| unit.is_on_map()) else {
            continue;
        };
        let Some(world) = crate::units::unit_world_position(unit, simulation.state()) else {
            continue;
        };
        let Ok(point) = camera.world_to_viewport(transform, world) else {
            continue;
        };
        let Some(point) = ui.screen_to_ui(point) else {
            continue;
        };
        let rank = stack_ranks.entry(unit.position()).or_default();
        let point = point + Vec2::new(10. + *rank as f32 * 20., -22.);
        *rank += 1;
        if window.cursor_position().is_some_and(|cursor| {
            let Some(cursor) = ui.screen_to_ui(cursor) else {
                return false;
            };
            cursor.x >= point.x
                && cursor.x <= point.x + 20.
                && cursor.y >= point.y
                && cursor.y <= point.y + 20.
        }) {
            tooltip = Some((point, format!("{} | Unit {id}", role.label())));
        }
        visible.insert(id, (point, role));
    }
    badges.entities.retain(|id, entity| {
        if !visible.contains_key(id) {
            commands.entity(*entity).despawn();
            false
        } else {
            true
        }
    });
    for (id, (point, role)) in visible {
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(point.x),
            top: px(point.y),
            width: px(20.),
            height: px(20.),
            border: UiRect::all(px(1.)),
            ..default()
        };
        if let Some(entity) = badges.entities.get(&id) {
            if let Ok((mut current, mut text, _)) = nodes.get_mut(*entity) {
                current.set_if_neq(node);
                text.set_if_neq(Text::new(role.badge()));
            }
        } else {
            let entity = commands
                .spawn((
                    Name::new(format!("Offensive role badge {id}")),
                    node,
                    Text::new(role.badge()),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    BackgroundColor(Color::srgba(0.03, 0.05, 0.07, 0.9)),
                    BorderColor::all(Color::srgb(0.5, 0.9, 0.8)),
                    GlobalZIndex(5),
                    FocusPolicy::Pass,
                    Visibility::Visible,
                ))
                .id();
            badges.entities.insert(id, entity);
        }
    }
    let entity = *badges.tooltip.get_or_insert_with(|| {
        commands
            .spawn((
                Name::new("Offensive role tooltip"),
                Node::default(),
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(Color::WHITE),
                BackgroundColor(Color::srgb(0.03, 0.05, 0.07)),
                GlobalZIndex(6),
                FocusPolicy::Pass,
                Visibility::Hidden,
            ))
            .id()
    });
    if let Ok((mut node, mut text, mut visibility)) = nodes.get_mut(entity) {
        visibility.set_if_neq(if tooltip.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if let Some((point, label)) = tooltip {
            node.left = px(point.x + 24.);
            node.top = px(point.y);
            node.position_type = PositionType::Absolute;
            text.set_if_neq(Text::new(label));
        }
    }
}
