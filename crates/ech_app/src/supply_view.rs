//! Client-local supply access view. Cached observations are eligibility, never delivery promises.
use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::micro_hex_center_xz,
    session::SessionAppExt,
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
    ui_theme::UiScaleContext,
};
use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{FactionId, SupplyAccessReason, SupplySourceId, SupplySourceStatus};
use std::collections::BTreeMap;

#[path = "supply_view_probe.rs"]
mod probe;
pub(crate) use probe::SupplyViewProbePlugin;

#[derive(Default, Resource)]
pub(crate) struct SupplyView {
    pub(crate) enabled: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum AccessColour {
    Connected,
    Pending,
    Cutoff,
    Unavailable,
}
impl AccessColour {
    fn from_reason(reason: SupplyAccessReason) -> Self {
        match reason {
            SupplyAccessReason::Connected => Self::Connected,
            SupplyAccessReason::Pending => Self::Pending,
            SupplyAccessReason::NoConnection | SupplyAccessReason::SourceDisabled => Self::Cutoff,
            SupplyAccessReason::FieldBudgetExceeded | SupplyAccessReason::OffMap => {
                Self::Unavailable
            }
        }
    }
    fn colour(self) -> Color {
        match self {
            Self::Connected => Color::srgb(0.20, 0.95, 0.62),
            Self::Pending => Color::srgb(1.0, 0.79, 0.17),
            Self::Cutoff => Color::srgb(1.0, 0.30, 0.24),
            Self::Unavailable => Color::srgb(0.85, 0.44, 1.0),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ViewStamp {
    revisions: [u64; 5],
    player: Option<FactionId>,
    visibility: crate::combat::CombatVisibilityPolicy,
    sources: Vec<SupplySourceStatus>,
}
#[derive(Default, Resource)]
struct SupplyViewCache {
    stamp: Option<ViewStamp>,
    access: Vec<(MicroHexCoord, AccessColour, f32)>,
    sources: Vec<(SupplySourceStatus, Vec3)>,
    generation: u64,
    rendered_generation: u64,
    /// Disposable presentation work, never simulation input.
    rebuilds: u64,
    unit_visits: u64,
}
#[derive(Default, Resource)]
struct SupplyLayers(BTreeMap<AccessColour, ManagedMeshLayer>);
#[derive(Resource)]
struct SupplyMaterials(BTreeMap<AccessColour, Handle<StandardMaterial>>);
#[derive(Component)]
struct SupplyLayer {
    has_geometry: bool,
}
#[derive(Component)]
struct SourceLabel(SupplySourceId);
#[derive(Component)]
struct SupplyLegend;

pub(crate) struct SupplyViewPlugin;
impl Plugin for SupplyViewPlugin {
    fn build(&self, app: &mut App) {
        app.session_asset::<SupplyMaterials>();
        app.init_session_resource::<SupplyView>()
            .init_session_resource::<SupplyViewCache>()
            .init_session_resource::<SupplyLayers>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (cache_observations, update_geometry)
                    .chain()
                    .after(crate::clock::AuthoritativeTick),
            )
            .add_session_systems(
                PostUpdate,
                sync_visibility
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            )
            .add_session_systems(
                PostUpdate,
                project_sources
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(SupplyMaterials(
        [
            AccessColour::Connected,
            AccessColour::Pending,
            AccessColour::Cutoff,
            AccessColour::Unavailable,
        ]
        .into_iter()
        .map(|kind| {
            (
                kind,
                materials.add(StandardMaterial {
                    base_color: kind.colour(),
                    unlit: true,
                    cull_mode: None,
                    ..default()
                }),
            )
        })
        .collect(),
    ));
    commands.spawn((
        Name::new("Supply access key"),
        SupplyLegend,
        Text::new("Supply access (known units)\nGreen: cached access; amber: pending\nRed: cutoff; violet: unavailable\nSources are scenario abstractions.\nAccess does not guarantee refill."),
        TextFont { font_size: FontSize::Px(13.), ..default() },
        TextColor(Color::srgb(0.95, 0.96, 0.98)),
        BackgroundColor(Color::srgba(0.04, 0.05, 0.08, 0.90)),
        Node { position_type: PositionType::Absolute, right: px(8.), top: px(74.), max_width: px(300.), padding: UiRect::all(px(6.)), display: Display::None, ..default() },
        GlobalZIndex(12),
        Visibility::Hidden,
    ));
}

fn known_faction(
    simulation: &SimulationResource,
    visibility: crate::combat::CombatVisibilityPolicy,
    faction: FactionId,
) -> bool {
    simulation
        .player_faction()
        .is_none_or(|player| player == faction)
        && visibility.permits(faction)
}

fn cache_observations(
    simulation: Res<SimulationResource>,
    view: Res<SupplyView>,
    visibility: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    mut cache: ResMut<SupplyViewCache>,
) {
    if !view.enabled || simulation.state().supply_config().is_none() {
        return;
    }
    let state = simulation.state();
    let visibility = visibility.as_deref().copied().unwrap_or_default();
    let sources = state
        .supply_sources_status()
        .filter(|source| known_faction(&simulation, visibility, source.faction))
        .collect::<Vec<_>>();
    let stamp = ViewStamp {
        revisions: [
            state.occupancy_revision(),
            state.control_revision(),
            state.combat_revision(),
            state.unit_state_revision(),
            state.map_revision(),
        ],
        player: simulation.player_faction(),
        visibility,
        sources,
    };
    if cache.stamp.as_ref() == Some(&stamp) {
        return;
    }
    let mut access = BTreeMap::new();
    for unit in state.units() {
        cache.unit_visits = cache.unit_visits.saturating_add(1);
        if !unit.is_on_map() || !known_faction(&simulation, visibility, unit.faction()) {
            continue;
        }
        if let Some(status) = state.unit_supply_status(unit.id())
            && let Some(tile) = state.map().get(unit.position())
        {
            access.insert(
                unit.position(),
                (
                    AccessColour::from_reason(status.reason),
                    elevation_to_world_height(tile.elevation()) + 0.16,
                ),
            );
        }
    }
    cache.access = access
        .into_iter()
        .map(|(cell, (kind, height))| (cell, kind, height))
        .collect();
    cache.sources = stamp
        .sources
        .iter()
        .filter_map(|source| {
            let tile = state.map().get(source.location)?;
            let centre = micro_hex_center_xz(source.location);
            Some((
                *source,
                Vec3::new(
                    centre.x,
                    elevation_to_world_height(tile.elevation()) + 0.19,
                    centre.y,
                ),
            ))
        })
        .collect();
    cache.stamp = Some(stamp);
    cache.generation = cache.generation.saturating_add(1);
    cache.rebuilds = cache.rebuilds.saturating_add(1);
}

#[allow(clippy::too_many_arguments)]
fn update_geometry(
    mut commands: Commands,
    view: Res<SupplyView>,
    mut cache: ResMut<SupplyViewCache>,
    mut layers: ResMut<SupplyLayers>,
    materials: Res<SupplyMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&mut SupplyLayer, &mut Visibility)>,
    labels: Query<Entity, With<SourceLabel>>,
) {
    if !view.enabled || cache.generation == cache.rendered_generation {
        return;
    }
    for label in &labels {
        commands.entity(label).despawn();
    }
    let mut geometry = BTreeMap::<AccessColour, MeshData>::new();
    for &(cell, kind, height) in &cache.access {
        ring(
            geometry.entry(kind).or_default(),
            micro_hex_center_xz(cell),
            height,
            0.86,
            0.92,
        );
    }
    for (source, anchor) in &cache.sources {
        let kind = AccessColour::from_reason(source.reason);
        ring(
            geometry.entry(kind).or_default(),
            anchor.xz(),
            anchor.y,
            0.55,
            0.65,
        );
        let label = match source.reason {
            SupplyAccessReason::Connected => "cached access",
            SupplyAccessReason::Pending => "access pending",
            SupplyAccessReason::FieldBudgetExceeded => "unavailable (budget)",
            _ => "disabled (captured/contested)",
        };
        commands.spawn((
            Name::new(format!("Known supply source {}", source.id.value())),
            SourceLabel(source.id),
            Text::new(format!("Source {}: {label}", source.id.value())),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(kind.colour()),
            BackgroundColor(Color::srgba(0.04, 0.05, 0.08, 0.88)),
            Node {
                position_type: PositionType::Absolute,
                max_width: px(230.),
                padding: UiRect::all(px(3.)),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(11),
            Visibility::Hidden,
        ));
    }
    for (&kind, layer) in &mut layers.0 {
        if !geometry.contains_key(&kind)
            && let ManagedMeshChange::Hide(entity) =
                layer.apply(GeneratedGeometry::Empty, &mut meshes)
            && let Ok((mut marker, mut visibility)) = query.get_mut(entity)
        {
            marker.has_geometry = false;
            *visibility = Visibility::Hidden;
        }
    }
    for (kind, data) in geometry {
        let Some(material) = materials.0.get(&kind) else {
            continue;
        };
        let layer = layers.0.entry(kind).or_default();
        match layer.apply(GeneratedGeometry::from_mesh_data(data), &mut meshes) {
            ManagedMeshChange::Spawn(mesh) => {
                let entity = commands
                    .spawn((
                        Name::new(format!("Supply access {kind:?}")),
                        Mesh3d(mesh),
                        MeshMaterial3d(material.clone()),
                        Transform::IDENTITY,
                        Visibility::Visible,
                        SupplyLayer { has_geometry: true },
                    ))
                    .id();
                layer.set_entity(entity);
            }
            ManagedMeshChange::Show(entity) => {
                if let Ok((mut marker, mut visibility)) = query.get_mut(entity) {
                    marker.has_geometry = true;
                    *visibility = Visibility::Visible;
                }
            }
            ManagedMeshChange::Hide(_) | ManagedMeshChange::None => {}
        }
    }
    cache.rendered_generation = cache.generation;
}

fn ring(data: &mut MeshData, centre: Vec2, height: f32, inner: f32, outer: f32) {
    for side in 0..6 {
        let a = side as f32 * std::f32::consts::TAU / 6.;
        let b = (side + 1) as f32 * std::f32::consts::TAU / 6.;
        let base = data.positions.len() as u32;
        for (angle, radius) in [(a, inner), (a, outer), (b, outer), (b, inner)] {
            data.positions.push([
                centre.x + angle.cos() * radius,
                height,
                centre.y + angle.sin() * radius,
            ]);
            data.normals.push([0., 1., 0.]);
        }
        data.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn sync_visibility(view: Res<SupplyView>, mut layers: Query<(&SupplyLayer, &mut Visibility)>) {
    for (layer, mut visibility) in &mut layers {
        visibility.set_if_neq(if view.enabled && layer.has_geometry {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn project_sources(
    view: Res<SupplyView>,
    cache: Res<SupplyViewCache>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    mut labels: Query<(&SourceLabel, &mut Node, &mut Visibility), Without<SupplyLegend>>,
    mut legend: Query<(&mut Node, &mut Visibility), (With<SupplyLegend>, Without<SourceLabel>)>,
) {
    let camera = cameras.iter().find(|(camera, _)| camera.is_active);
    let context = windows.iter().next().map(|window| {
        UiScaleContext::from_window(window, scale.as_deref().map_or(1., |scale| scale.0))
    });
    for (label, mut node, mut visibility) in &mut labels {
        let point = view.enabled.then_some(()).and_then(|()| {
            let (camera, transform) = camera?;
            let (_, anchor) = cache
                .sources
                .iter()
                .find(|(source, _)| source.id == label.0)?;
            let context = context?;
            context.cursor_to_ui(camera.world_to_viewport(transform, *anchor).ok())
        });
        if let Some(point) = point {
            let left = px(point.x + 12.);
            let top = px(point.y + 12.);
            if node.left != left {
                node.left = left;
            }
            if node.top != top {
                node.top = top;
            }
        }
        let display = if point.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        visibility.set_if_neq(if point.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    for (mut node, mut visibility) in &mut legend {
        let enabled = view.enabled && cache.stamp.is_some();
        let display = if enabled {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let top = px(hud
            .as_deref()
            .and_then(|hud| hud.rect(crate::hud::HudPanel::Strip))
            .map_or(68., |rect| rect.height())
            + 6.);
        if node.top != top {
            node.top = top;
        }
        visibility.set_if_neq(if enabled {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(budget: u32) -> App {
        let mut state = SimulationResource::provisional().state().clone();
        let mut config = ech_sim::northern_italy_supply_config();
        config.field_node_budget = budget;
        state.enable_supply(config).unwrap();
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(state, FactionId::SideA))
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<StandardMaterial>::default())
            .init_resource::<crate::simulation::CommandQueue>()
            .add_plugins(SupplyViewPlugin);
        app.world_mut().resource_mut::<SupplyView>().enabled = true;
        app
    }

    #[test]
    fn supply_view_reads_pending_then_complete_cached_access_and_filters_enemy() {
        let mut app = fixture(16_384);
        let before = app.world().resource::<SimulationResource>().state().clone();
        let work = before.supply_work_diagnostics();
        app.update();
        let cache = app.world().resource::<SupplyViewCache>();
        assert_eq!(cache.sources.len(), 1);
        assert_eq!(cache.sources[0].0.faction, FactionId::SideA);
        assert!(
            cache
                .access
                .iter()
                .all(|(_, kind, _)| *kind == AccessColour::Pending)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .supply_work_diagnostics(),
            work
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let work = before.supply_work_diagnostics();
        app.update();
        let cache = app.world().resource::<SupplyViewCache>();
        assert_eq!(cache.sources[0].0.reason, SupplyAccessReason::Connected);
        let unit = before.unit(ech_sim::UnitId::new(1010)).unwrap();
        let access = cache
            .access
            .iter()
            .find(|(coordinate, _, _)| *coordinate == unit.position())
            .unwrap();
        assert_eq!(access.1, AccessColour::Connected);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .supply_work_diagnostics(),
            work
        );
    }

    #[test]
    fn supply_view_budget_unavailable_is_distinct_from_pending_and_cutoff() {
        let mut app = fixture(2);
        app.update();
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.update();
        let cache = app.world().resource::<SupplyViewCache>();
        assert_eq!(
            cache.sources[0].0.reason,
            SupplyAccessReason::FieldBudgetExceeded
        );
        assert!(
            cache
                .access
                .iter()
                .all(|(_, kind, _)| *kind == AccessColour::Unavailable)
        );
        assert_ne!(
            AccessColour::from_reason(SupplyAccessReason::Pending),
            AccessColour::from_reason(SupplyAccessReason::FieldBudgetExceeded)
        );
        assert_ne!(
            AccessColour::from_reason(SupplyAccessReason::NoConnection),
            AccessColour::from_reason(SupplyAccessReason::FieldBudgetExceeded)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
    }

    #[test]
    fn supply_view_idle_camera_and_toggle_reuse_meshes_without_authoritative_work() {
        let mut app = fixture(16_384);
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
        app.update();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let work = before.supply_work_diagnostics();
        let rebuilds = app.world().resource::<SupplyViewCache>().rebuilds;
        let visits = app.world().resource::<SupplyViewCache>().unit_visits;
        let mesh_count = app.world().resource::<Assets<Mesh>>().len();
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Camera::default(),
                GlobalTransform::default(),
            ))
            .id();
        for frame in 0..120 {
            app.world_mut()
                .entity_mut(camera)
                .insert(GlobalTransform::from(Transform::from_xyz(
                    frame as f32,
                    8.,
                    0.,
                )));
            app.world_mut().resource_mut::<SupplyView>().enabled = frame % 2 == 0;
            app.update();
        }
        let cache = app.world().resource::<SupplyViewCache>();
        assert_eq!(cache.rebuilds, rebuilds);
        assert_eq!(cache.unit_visits, visits);
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), mesh_count);
        assert!(
            app.world_mut()
                .query::<(&SupplyLayer, &Visibility)>()
                .iter(app.world())
                .all(|(_, visibility)| *visibility == Visibility::Hidden)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .supply_work_diagnostics(),
            work
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
    }

    #[test]
    fn supply_view_visibility_changes_clear_cached_sources_and_marker_geometry() {
        let mut app = fixture(16_384);
        app.update();
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.insert_resource(crate::combat::CombatVisibilityPolicy::for_factions(
            false, true,
        ));
        app.update();
        let cache = app.world().resource::<SupplyViewCache>();
        assert!(cache.sources.is_empty());
        assert!(cache.access.is_empty());
        assert_eq!(
            app.world_mut()
                .query::<&SourceLabel>()
                .iter(app.world())
                .count(),
            0
        );
        assert!(
            app.world_mut()
                .query::<(&SupplyLayer, &Visibility)>()
                .iter(app.world())
                .all(|(_, visibility)| *visibility == Visibility::Hidden)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn supply_view_paused_projection_does_not_rewrite_unchanged_widget_style() {
        #[derive(Default, Resource)]
        struct StyleWrites(usize);
        type SupplyWidgets = Or<(With<SourceLabel>, With<SupplyLegend>)>;
        type ChangedSupplyStyles = (Changed<Node>, SupplyWidgets);
        let mut app = fixture(16_384);
        app.init_resource::<StyleWrites>();
        app.add_systems(
            Last,
            |nodes: Query<(), ChangedSupplyStyles>, mut writes: ResMut<StyleWrites>| {
                writes.0 += nodes.iter().count();
            },
        );
        app.update();
        app.world_mut().resource_mut::<StyleWrites>().0 = 0;
        let before = app.world().resource::<SimulationResource>().state().clone();
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(app.world().resource::<StyleWrites>().0, 0);
        app.world_mut().resource_mut::<SupplyView>().enabled = false;
        app.update();
        assert!(
            app.world().resource::<StyleWrites>().0 > 0,
            "explicit toggle updates visible style"
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
}
