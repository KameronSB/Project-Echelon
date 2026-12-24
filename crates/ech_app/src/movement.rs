use crate::session::SessionAppExt;
use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ech_core::MicroHexCoord;
use ech_sim::{
    CommandResult, DEFAULT_PLANNING_HORIZON, FactionId, FormationId, FormationKind, GameState,
    InvalidDestinationReason, MINUTES_PER_SIMULATION_TICK, MovementPlanSource, OrderStatus,
    PlannedRoute, ReachableArea, RoutePlan, TravelTicks, UNBOUNDED_ROUTE_HORIZON, UnitId,
    plan_route, plan_route_from, reachable_area,
};

use crate::{
    combat::CombatVisibilityPolicy,
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::micro_hex_center_xz,
    operational_ui::FormationSelection,
    overview::{Overview, RepresentationLevel},
    selection::{MapSelection, SelectionResolved, map_tool_owns_movement},
    simulation::{CommandOutcome, PresentationInvalidations, SimulationResource},
    terrain::{TerrainTile, elevation_to_world_height},
};

pub(crate) struct MovementPresentationPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
struct MovementPreviewResolved;

impl Plugin for MovementPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.session_asset::<MapHighlightMaterials>();
        app.session_asset::<RouteArrowMaterials>();
        app.init_session_resource::<MovementPlanningSettings>()
            .init_session_resource::<MovementPreview>()
            .init_session_resource::<OrderPresentation>()
            .init_session_resource::<RouteArrowConfig>()
            .init_session_resource::<RouteArrowCache>()
            .init_session_resource::<RouteDisplayPolicy>()
            .init_session_resource::<RouteOwnershipPolicy>()
            .init_session_resource::<RouteLayerAssets>()
            .add_session_systems(Startup, setup_movement_presentation)
            .add_session_systems(
                PostUpdate,
                update_movement_preview
                    .after(SelectionResolved)
                    .in_set(MovementPreviewResolved),
            )
            .add_session_systems(
                PostUpdate,
                (
                    apply_map_highlighting,
                    update_route_arrows
                        .before(bevy::asset::AssetEventSystems)
                        .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
                    update_movement_readout,
                    update_order_presentation,
                )
                    .after(MovementPreviewResolved),
            );
    }
}

/// Presentation configuration passed explicitly into authoritative queries.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Resource)]
pub(crate) struct MovementPlanningSettings {
    pub(crate) horizon: TravelTicks,
}

impl Default for MovementPlanningSettings {
    fn default() -> Self {
        Self {
            horizon: DEFAULT_PLANNING_HORIZON,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
enum RoutePreview {
    #[default]
    Inactive,
    NoSelectedUnit,
    GroupMovementDeferred,
    AwaitingDestination,
    InvalidUnit,
    InvalidDestination(InvalidDestinationReason),
    Blocked(UnitId),
    Unreachable,
    Found(PlannedRoute),
}

impl RoutePreview {
    const fn is_unavailable(&self) -> bool {
        matches!(
            self,
            Self::InvalidUnit | Self::InvalidDestination(_) | Self::Blocked(_) | Self::Unreachable
        )
    }
}

/// Cached, presentation-only result for the current selected unit and hover.
#[derive(Clone, Debug, Default, Resource)]
struct MovementPreview {
    active: bool,
    selected_unit: Option<UnitId>,
    selection_count: usize,
    hovered: Option<MicroHexCoord>,
    horizon: TravelTicks,
    query_stamp: MovementQueryStamp,
    subject_stamp: MovementSubjectStamp,
    reachable: Option<ReachableArea>,
    route: RoutePreview,
}

/// Focused state of the selected movement subject that is not represented by
/// map-level route-query revisions.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MovementSubjectStamp {
    unit_id: Option<UnitId>,
    coordinate: Option<MicroHexCoord>,
    disposition: Option<ech_sim::UnitDisposition>,
    engagement: Option<ech_sim::CombatId>,
}

impl MovementSubjectStamp {
    pub(crate) fn from_state(state: &GameState, unit_id: Option<UnitId>) -> Self {
        let unit = unit_id.and_then(|unit_id| state.unit(unit_id));
        Self {
            unit_id,
            coordinate: unit.map(ech_sim::Unit::position),
            disposition: unit.map(ech_sim::Unit::disposition),
            engagement: unit_id.and_then(|unit_id| state.engagement_for_unit(unit_id)),
        }
    }
}

/// Focused authoritative revisions that can change ordinary route queries.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MovementQueryStamp {
    occupancy_revision: u64,
    map_revision: u64,
    movement_rule_revision: u64,
}

impl MovementQueryStamp {
    pub(crate) const fn from_state(state: &GameState) -> Self {
        Self {
            occupancy_revision: state.occupancy_revision(),
            map_revision: state.map_revision(),
            movement_rule_revision: state.movement_rule_revision(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MapHighlight {
    Base,
    Hovered,
    HoveredUnavailable,
    Selected,
}

#[derive(Resource)]
struct MapHighlightMaterials {
    hovered: Handle<StandardMaterial>,
    hovered_unavailable: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MovementReadout;

#[derive(Component)]
struct OrderStatusReadout;

/// Central presentation-only route geometry and colour configuration.
#[derive(Clone, Debug, Resource)]
pub(crate) struct RouteArrowConfig {
    pub(crate) ribbon_width: f32,
    pub(crate) arrowhead_size: f32,
    pub(crate) route_clearance: f32,
    pub(crate) counter_clearance: f32,
    pub(crate) marker_clearance: f32,
    pub(crate) waypoint_marker_size: f32,
    pub(crate) destination_marker_size: f32,
    pub(crate) preview_colour: Color,
    pub(crate) waiting_colour: Color,
    pub(crate) moving_colour: Color,
    pub(crate) transport_colour: Color,
    pub(crate) blocked_colour: Color,
    pub(crate) queued_colour: Color,
    pub(crate) destination_colour: Color,
    pub(crate) medium_colour: Color,
    pub(crate) subdued_colour: Color,
}

impl Default for RouteArrowConfig {
    fn default() -> Self {
        Self {
            ribbon_width: 0.09,
            arrowhead_size: 0.22,
            route_clearance: 0.18,
            counter_clearance: 0.78,
            marker_clearance: 0.035,
            waypoint_marker_size: 0.26,
            destination_marker_size: 0.46,
            preview_colour: Color::srgb(0.90, 0.84, 0.64),
            waiting_colour: Color::srgb(0.85, 0.74, 0.47),
            moving_colour: Color::srgb(0.85, 0.88, 0.73),
            transport_colour: Color::srgb(0.1, 0.97, 0.97),
            blocked_colour: Color::srgb(1.0, 0.18, 0.12),
            queued_colour: Color::srgb(0.74, 0.69, 0.56),
            destination_colour: Color::srgb(1.0, 0.9, 0.42),
            medium_colour: Color::srgb(0.76, 0.77, 0.63),
            subdued_colour: Color::srgba(0.65, 0.64, 0.54, 0.72),
        }
    }
}

impl RouteArrowConfig {
    fn validate(&self) -> Result<(), &'static str> {
        if !self.ribbon_width.is_finite() || self.ribbon_width <= 0.0 {
            return Err("ribbon width must be positive");
        }
        if !self.arrowhead_size.is_finite() || self.arrowhead_size <= 0.0 {
            return Err("arrowhead size must be positive");
        }
        if !self.waypoint_marker_size.is_finite() || self.waypoint_marker_size <= 0.0 {
            return Err("waypoint marker size must be positive");
        }
        if !self.destination_marker_size.is_finite() || self.destination_marker_size <= 0.0 {
            return Err("destination marker size must be positive");
        }
        for (name, value) in [
            ("route clearance", self.route_clearance),
            ("counter clearance", self.counter_clearance),
            ("marker clearance", self.marker_clearance),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(match name {
                    "route clearance" => "route clearance must be finite and non-negative",
                    "counter clearance" => "counter clearance must be finite and non-negative",
                    _ => "marker clearance must be finite and non-negative",
                });
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
#[allow(dead_code)] // Reserved client-local policy choices; the provisional UI uses the default.
pub(crate) enum RouteDisplayPolicy {
    SelectedOnly,
    #[default]
    SelectedFormation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RouteEmphasis {
    Selected,
    Formation,
}

fn route_emphasis(
    policy: RouteDisplayPolicy,
    unit: UnitId,
    selected: Option<UnitId>,
    in_selected_formation: bool,
) -> Option<RouteEmphasis> {
    if selected == Some(unit) {
        return Some(RouteEmphasis::Selected);
    }
    match policy {
        RouteDisplayPolicy::SelectedOnly => None,
        RouteDisplayPolicy::SelectedFormation if in_selected_formation => {
            Some(RouteEmphasis::Formation)
        }
        RouteDisplayPolicy::SelectedFormation => None,
    }
}

/// Manual movement remains visible across command views. Show automatic
/// movement at the executing formation or unit, leaving Army frontage clear.
fn context_route_visible(
    source: MovementPlanSource,
    selected_units: bool,
    executing_formation: bool,
) -> bool {
    match source {
        MovementPlanSource::Direct
        | MovementPlanSource::GroupArea
        | MovementPlanSource::FormationRelocation { .. } => true,
        MovementPlanSource::HeadquartersPositioning { .. } => selected_units,
        _ => selected_units || executing_formation,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Resource)]
struct RouteOwnershipPolicy {
    side_a_locally_controlled: bool,
    side_b_locally_controlled: bool,
}

impl Default for RouteOwnershipPolicy {
    fn default() -> Self {
        Self {
            // The provisional sandbox allows the local user to command either
            // side. A future player/ownership boundary can narrow this without
            // changing authoritative movement plans.
            side_a_locally_controlled: true,
            side_b_locally_controlled: true,
        }
    }
}

impl RouteOwnershipPolicy {
    fn permits(self, faction: FactionId) -> bool {
        match faction {
            FactionId::SideA => self.side_a_locally_controlled,
            FactionId::SideB => self.side_b_locally_controlled,
        }
    }
}

#[derive(Clone, Component, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum RouteLayerKind {
    Preview,
    SelectedActive,
    SelectedQueued,
    SelectedWaypoints,
    SelectedIntentWaypoints,
    SelectedDestination,
    SelectedBlocked,
    Transport,
    FormationActive,
    LocalActive,
    LocalBlocked,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SelectedDestinationStamp {
    unit_id: UnitId,
    revision: u64,
    destinations: Vec<MicroHexCoord>,
}

#[derive(Resource)]
struct RouteArrowMaterials {
    preview: Handle<StandardMaterial>,
    waiting: Handle<StandardMaterial>,
    moving: Handle<StandardMaterial>,
    transport: Handle<StandardMaterial>,
    blocked: Handle<StandardMaterial>,
    queued: Handle<StandardMaterial>,
    destination: Handle<StandardMaterial>,
    medium: Handle<StandardMaterial>,
    subdued: Handle<StandardMaterial>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DisplayPlanKey {
    unit: UnitId,
    plan_revision: u64,
    unit_coordinate: MicroHexCoord,
    occupancy_revision: u64,
    map_revision: u64,
    movement_rule_revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DisplayRouteLegKind {
    Active,
    Queued,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DisplayRouteLeg {
    kind: DisplayRouteLegKind,
    coordinates: Vec<MicroHexCoord>,
}

/// Read-only complete presentation of an authoritative one-leg-at-a-time plan.
#[derive(Clone, Debug, Eq, PartialEq)]
struct DisplayMovementPlan {
    key: DisplayPlanKey,
    legs: Vec<DisplayRouteLeg>,
    waypoints: Vec<MicroHexCoord>,
    blocked_endpoint: Option<MicroHexCoord>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RouteArrowStamp {
    policy: RouteDisplayPolicy,
    locally_controlled_factions: (bool, bool),
    selected: Option<UnitId>,
    selected_units: Vec<UnitId>,
    selected_formations: Vec<FormationId>,
    level: RepresentationLevel,
    visible_factions: (bool, bool),
    operational_membership_revision: u64,
    preview_path: Vec<MicroHexCoord>,
    permitted_plans: Vec<(UnitId, u64, MicroHexCoord, OrderStatus)>,
    selected_destinations: Vec<SelectedDestinationStamp>,
    occupancy_revision: u64,
    map_revision: u64,
    movement_rule_revision: u64,
}

#[derive(Default, Resource)]
struct RouteArrowCache {
    stamp: Option<RouteArrowStamp>,
    rebuild_count: u64,
    display_plans: BTreeMap<UnitId, DisplayMovementPlan>,
    route_groups: BTreeMap<UnitId, RouteGroup>,
}

#[derive(Default, Resource)]
struct RouteLayerAssets {
    layers: BTreeMap<RouteLayerKind, ManagedMeshLayer>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct RouteMeshData {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl RouteMeshData {
    #[cfg(test)]
    fn is_valid(&self) -> bool {
        !self.positions.is_empty()
            && self.positions.len() == self.normals.len()
            && !self.indices.is_empty()
            && self.indices.len().is_multiple_of(3)
            && self
                .indices
                .iter()
                .all(|&index| (index as usize) < self.positions.len())
    }

    fn into_geometry(self) -> GeneratedGeometry {
        GeneratedGeometry::from_mesh_data(MeshData {
            positions: self.positions,
            normals: self.normals,
            indices: self.indices,
        })
    }
}

fn setup_movement_presentation(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    config: Res<RouteArrowConfig>,
) {
    if let Err(reason) = config.validate() {
        error!("invalid route-arrow configuration: {reason}");
    }
    commands.insert_resource(MapHighlightMaterials {
        hovered: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.72, 0.12),
            unlit: true,
            ..default()
        }),
        hovered_unavailable: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.26, 0.12),
            unlit: true,
            ..default()
        }),
        selected: materials.add(StandardMaterial {
            base_color: Color::srgb(0.1, 0.82, 0.95),
            unlit: true,
            ..default()
        }),
    });

    let route_materials = RouteArrowMaterials {
        preview: route_material(&mut materials, config.preview_colour),
        waiting: route_material(&mut materials, config.waiting_colour),
        moving: route_material(&mut materials, config.moving_colour),
        transport: route_material(&mut materials, config.transport_colour),
        blocked: route_material(&mut materials, config.blocked_colour),
        queued: route_material(&mut materials, config.queued_colour),
        destination: route_material(&mut materials, config.destination_colour),
        medium: route_material(&mut materials, config.medium_colour),
        subdued: route_material(&mut materials, config.subdued_colour),
    };
    commands.insert_resource(route_materials);

    commands.spawn((
        Name::new("Movement route readout"),
        Text::new(movement_readout(None, &RoutePreview::NoSelectedUnit)),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(138),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        MovementReadout,
    ));

    commands.spawn((
        Name::new("Order status readout"),
        Text::new("No active order"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(180),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        OrderStatusReadout,
    ));
}

fn update_movement_preview(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    settings: Res<MovementPlanningSettings>,
    map_tool: Res<crate::toolbar::ActiveMapTool>,
    mut preview: ResMut<MovementPreview>,
) {
    let active = map_tool_owns_movement(*map_tool);
    let selected_unit = selection.single_selected_unit();
    let selection_count = selection.units().len();
    let hovered = selection.hovered();
    let query_stamp = MovementQueryStamp::from_state(simulation.state());
    let subject_stamp = MovementSubjectStamp::from_state(simulation.state(), selected_unit);
    let planning_changed = preview.active != active
        || preview.selected_unit != selected_unit
        || preview.selection_count != selection_count
        || preview.horizon != settings.horizon
        || preview.query_stamp != query_stamp
        || preview.subject_stamp != subject_stamp;
    let destination_changed = preview.hovered != hovered;
    if !planning_changed && !destination_changed {
        return;
    }

    if active && planning_changed {
        preview.reachable = selected_unit
            .and_then(|unit_id| reachable_area(simulation.state(), unit_id, settings.horizon).ok());
    } else if !active {
        preview.reachable = None;
    }
    preview.route = if !active {
        RoutePreview::Inactive
    } else if selection_count > 1 {
        RoutePreview::GroupMovementDeferred
    } else {
        query_route_preview(
            simulation.state(),
            selected_unit,
            hovered,
            UNBOUNDED_ROUTE_HORIZON,
        )
    };
    preview.active = active;
    preview.selected_unit = selected_unit;
    preview.selection_count = selection_count;
    preview.hovered = hovered;
    preview.horizon = settings.horizon;
    preview.query_stamp = query_stamp;
    preview.subject_stamp = subject_stamp;
}

fn query_route_preview(
    state: &GameState,
    selected_unit: Option<UnitId>,
    hovered: Option<MicroHexCoord>,
    horizon: TravelTicks,
) -> RoutePreview {
    let Some(unit_id) = selected_unit else {
        return RoutePreview::NoSelectedUnit;
    };
    let Some(destination) = hovered else {
        return if state.unit(unit_id).is_some() {
            RoutePreview::AwaitingDestination
        } else {
            RoutePreview::InvalidUnit
        };
    };

    match plan_route(state, unit_id, destination, horizon) {
        Err(_) => RoutePreview::InvalidUnit,
        Ok(RoutePlan::InvalidDestination { reason, .. }) => {
            RoutePreview::InvalidDestination(reason)
        }
        Ok(RoutePlan::BlockedDestination { occupant, .. }) => RoutePreview::Blocked(occupant),
        Ok(RoutePlan::Unreachable { .. }) => RoutePreview::Unreachable,
        Ok(RoutePlan::Found(route)) => RoutePreview::Found(route),
    }
}

fn apply_map_highlighting(
    selection: Res<MapSelection>,
    preview: Res<MovementPreview>,
    highlight_materials: Res<MapHighlightMaterials>,
    mut tiles: Query<(&TerrainTile, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !selection.is_changed() && !preview.is_changed() && !highlight_materials.is_changed() {
        return;
    }

    for (tile, mut material) in &mut tiles {
        let desired = match map_highlight(
            selection.selected(),
            selection.hovered(),
            tile.coord(),
            &preview,
        ) {
            MapHighlight::Base => tile.base_material(),
            MapHighlight::Hovered => highlight_materials.hovered.clone(),
            MapHighlight::HoveredUnavailable => highlight_materials.hovered_unavailable.clone(),
            MapHighlight::Selected => highlight_materials.selected.clone(),
        };
        if material.0 != desired {
            material.0 = desired;
        }
    }
}

fn map_highlight(
    selected: Option<MicroHexCoord>,
    hovered: Option<MicroHexCoord>,
    coordinate: MicroHexCoord,
    preview: &MovementPreview,
) -> MapHighlight {
    if selected == Some(coordinate) {
        MapHighlight::Selected
    } else if hovered == Some(coordinate) && preview.route.is_unavailable() {
        MapHighlight::HoveredUnavailable
    } else if hovered == Some(coordinate) {
        MapHighlight::Hovered
    } else {
        MapHighlight::Base
    }
}

fn route_material(
    materials: &mut Assets<StandardMaterial>,
    colour: Color,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: colour,
        unlit: true,
        cull_mode: None,
        ..default()
    })
}

/// Each group represents one selected subordinate presence at distant zoom.
/// Only actual on-map members and their retained paths can supply a route.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum RouteGroup {
    Unit(UnitId),
    Formation(FormationId),
}

impl RouteGroup {
    /// Keep a stopped column visible alongside the group's representative route.
    fn representative(self, status: OrderStatus) -> (Self, bool) {
        (self, status == OrderStatus::Blocked)
    }
}

fn route_groups(
    state: &GameState,
    selections: &[FormationId],
    selected_units: &[UnitId],
    level: RepresentationLevel,
    policy: RouteDisplayPolicy,
) -> BTreeMap<UnitId, RouteGroup> {
    let mut groups = BTreeMap::new();
    let tick = state.clock().elapsed();
    if policy == RouteDisplayPolicy::SelectedFormation {
        for &root in selections {
            let Some(record) = state.oob().formation(root) else {
                continue;
            };
            let large = matches!(
                record.kind(),
                FormationKind::ArmyCorps | FormationKind::Army | FormationKind::ArmyGroup
            );
            let by_child = level == RepresentationLevel::Formations || large;
            let full = level == RepresentationLevel::Tactical && !large;
            let mut stack = vec![(root, RouteGroup::Formation(root))];
            while let Some((id, group)) = stack.pop() {
                let Some(record) = state.oob().formation(id).filter(|f| f.is_active()) else {
                    continue;
                };
                for unit in [record.unit(), record.hq_unit()].into_iter().flatten() {
                    let group = if full { RouteGroup::Unit(unit) } else { group };
                    groups.entry(unit).or_insert(group);
                }
                for child in state.oob().effective_children(id, tick) {
                    let group = if id == root
                        && by_child
                        && child.kind() != FormationKind::BattalionFormation
                    {
                        RouteGroup::Formation(child.id())
                    } else {
                        group
                    };
                    stack.push((child.id(), group));
                }
            }
        }
    }
    for &id in selected_units {
        groups.insert(id, RouteGroup::Unit(id));
    }
    groups
}

#[derive(bevy::ecs::system::SystemParam)]
struct RouteView<'w> {
    overview: Option<Res<'w, Overview>>,
    visibility: Option<Res<'w, CombatVisibilityPolicy>>,
}

#[allow(clippy::too_many_arguments)]
fn update_route_arrows(
    mut commands: Commands,
    selection: Res<MapSelection>,
    formation_selection: Res<FormationSelection>,
    preview: Res<MovementPreview>,
    simulation: Res<SimulationResource>,
    config: Res<RouteArrowConfig>,
    display_policy: Res<RouteDisplayPolicy>,
    ownership: Res<RouteOwnershipPolicy>,
    view: RouteView,
    route_materials: Res<RouteArrowMaterials>,
    invalidations: Option<Res<PresentationInvalidations>>,
    outcome: Option<Res<CommandOutcome>>,
    mut cache: ResMut<RouteArrowCache>,
    mut layers: ResMut<RouteLayerAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut layer_query: Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility)>,
) {
    let state = simulation.state();
    let level = view
        .overview
        .as_deref()
        .map_or(RepresentationLevel::Tactical, |overview| overview.level);
    let visibility = view.visibility.as_deref().copied().unwrap_or_default();
    let visible_factions = (
        visibility.permits(FactionId::SideA),
        visibility.permits(FactionId::SideB),
    );
    let view_changed = cache
        .stamp
        .as_ref()
        .is_none_or(|stamp| stamp.level != level || stamp.visible_factions != visible_factions);
    let query_stamp = MovementQueryStamp::from_state(state);
    let query_revisions_changed = cache.stamp.as_ref().is_none_or(|stamp| {
        stamp.occupancy_revision != query_stamp.occupancy_revision
            || stamp.map_revision != query_stamp.map_revision
            || stamp.movement_rule_revision != query_stamp.movement_rule_revision
            || (!stamp.selected_formations.is_empty()
                && stamp.operational_membership_revision != state.operational_membership_revision())
    });
    let units_changed = invalidations
        .as_deref()
        .is_some_and(|invalidations| !invalidations.changed_units().is_empty());
    let command_changed = outcome.as_ref().is_some_and(|outcome| outcome.is_changed());
    // Hover changes the map selection resource without changing the roster.
    // Ignore it unless the actual preview path or selected identities changed.
    if cache.stamp.as_ref().is_some_and(|stamp| {
        (!selection.is_changed()
            || selection
                .units()
                .iter()
                .eq(stamp.selected_units.iter().copied()))
            && (!formation_selection.is_changed()
                || formation_selection
                    .iter()
                    .eq(stamp.selected_formations.iter().copied()))
            && (!preview.is_changed()
                || match &preview.route {
                    RoutePreview::Found(route) => stamp.preview_path == route.path(),
                    _ => stamp.preview_path.is_empty(),
                })
    }) && !config.is_changed()
        && !display_policy.is_changed()
        && !ownership.is_changed()
        && !view_changed
        && !query_revisions_changed
        && !units_changed
        && !command_changed
    {
        return;
    }

    let visible = |id| {
        state.unit(id).is_some_and(|unit| {
            unit.is_on_map()
                && ownership.permits(unit.faction())
                && visibility.permits(unit.faction())
        })
    };
    let selected = selection.single_selected_unit().filter(|&id| visible(id));
    let preview_path = match &preview.route {
        RoutePreview::Found(route) if selected.is_some() => route.path().to_vec(),
        _ => Vec::new(),
    };
    let selected_units: Vec<_> = selection.units().iter().collect();
    let selected_formations: Vec<_> = formation_selection.iter().collect();
    let membership_changed = cache.stamp.as_ref().is_none_or(|stamp| {
        stamp.selected_units != selected_units
            || stamp.selected_formations != selected_formations
            || stamp.operational_membership_revision != state.operational_membership_revision()
            || stamp.level != level
            || stamp.policy != *display_policy
    });
    if membership_changed {
        cache.route_groups = route_groups(
            state,
            &selected_formations,
            &selected_units,
            level,
            *display_policy,
        );
    }
    // Prefer a moving HQ as a representative for a coarse group. Otherwise
    // select the lowest stable ID with a retained path before blocked members.
    let mut representatives = BTreeMap::new();
    for (&id, &group) in &cache.route_groups {
        let Some(plan) = state.order(id).filter(|plan| plan.status().is_active()) else {
            continue;
        };
        if !visible(id) {
            continue;
        }
        let Some(unit) = state.unit(id) else {
            continue;
        };
        if !context_route_visible(
            plan.source(),
            selection.units().contains(id),
            !selected_formations.is_empty(),
        ) {
            continue;
        }
        let rank = (
            plan.remaining_path().len() < 2,
            unit.role() != ech_sim::UnitRole::Headquarters,
            id,
        );
        let candidate = (rank, (id, plan.revision(), unit.position(), plan.status()));
        let entry = representatives
            .entry((group.representative(plan.status()), transport_leg(plan)))
            .or_insert(candidate);
        if candidate.0 < entry.0 {
            *entry = candidate;
        }
    }
    let permitted_plans = representatives
        .into_values()
        .map(|(_, stamp)| stamp)
        .collect::<Vec<_>>();
    let selected_destinations = selected_destination_stamps(state, &selection)
        .into_iter()
        .filter(|stamp| visible(stamp.unit_id))
        .collect::<Vec<_>>();
    let stamp = RouteArrowStamp {
        policy: *display_policy,
        locally_controlled_factions: (
            ownership.side_a_locally_controlled,
            ownership.side_b_locally_controlled,
        ),
        selected,
        selected_units,
        selected_formations,
        level,
        visible_factions,
        operational_membership_revision: state.operational_membership_revision(),
        preview_path: preview_path.clone(),
        permitted_plans,
        selected_destinations: selected_destinations.clone(),
        occupancy_revision: state.occupancy_revision(),
        map_revision: state.map_revision(),
        movement_rule_revision: state.movement_rule_revision(),
    };
    if !route_arrow_needs_rebuild(&cache, &stamp, config.is_changed()) {
        return;
    }
    cache.stamp = Some(stamp);
    cache.rebuild_count = cache.rebuild_count.saturating_add(1);
    cache.display_plans.retain(|id, _| Some(*id) == selected);

    let mut preview_geometry = RouteMeshData::default();
    append_route_ribbon(
        state,
        &preview_path,
        &config,
        true,
        true,
        &mut preview_geometry,
    );
    let mut selected_active = RouteMeshData::default();
    let mut selected_queued = RouteMeshData::default();
    let mut selected_waypoints = RouteMeshData::default();
    let mut selected_intent_waypoints = RouteMeshData::default();
    let mut selected_destinations_geometry = RouteMeshData::default();
    let mut selected_blocked = RouteMeshData::default();
    let mut formation_active = RouteMeshData::default();
    let mut transport = RouteMeshData::default();
    let mut transport_paths = BTreeSet::new();
    let local_active = RouteMeshData::default();
    let mut local_blocked = RouteMeshData::default();
    let mut selected_status = None;

    let selected_destination_units = selected_destinations
        .iter()
        .map(|stamp| stamp.unit_id)
        .collect::<BTreeSet<_>>();
    for stamp in &selected_destinations {
        append_destination_intent_markers(
            state,
            &stamp.destinations,
            &config,
            &mut selected_waypoints,
            &mut selected_intent_waypoints,
            &mut selected_destinations_geometry,
        );
    }

    let visible_plans = cache
        .stamp
        .as_ref()
        .expect("stamp was set")
        .permitted_plans
        .clone();
    let mut context_config = config.clone();
    context_config.ribbon_width = match level {
        RepresentationLevel::Tactical => config.ribbon_width * 0.65,
        RepresentationLevel::Formations => config.ribbon_width * 1.1,
        RepresentationLevel::Macro => config.ribbon_width * 1.6,
    };
    context_config.arrowhead_size *= 0.85;
    context_config.waypoint_marker_size *= match level {
        RepresentationLevel::Tactical => 1.,
        RepresentationLevel::Formations => 1.4,
        RepresentationLevel::Macro => 2.,
    };
    let mut paths = BTreeSet::new();
    let mut arrowheads = BTreeSet::new();
    let mut obstructions = BTreeSet::new();
    if let Some(plan) = selected
        .and_then(|id| state.order(id))
        .filter(|p| !transport_leg(p))
    {
        paths.insert(plan.remaining_path());
        arrowheads.extend(plan.remaining_path().last().copied());
    }
    for (unit_id, _, _, status) in visible_plans {
        let Some(plan) = state.order(unit_id) else {
            continue;
        };
        let in_selected_formation = cache.route_groups.contains_key(&unit_id);
        let Some(emphasis) = route_emphasis(
            RouteDisplayPolicy::SelectedFormation,
            unit_id,
            selected,
            in_selected_formation,
        ) else {
            continue;
        };
        if transport_leg(plan) {
            let style = if emphasis == RouteEmphasis::Selected {
                &config
            } else {
                &context_config
            };
            let path = plan.remaining_path();
            if path.len() >= 2 && transport_paths.insert(path) {
                append_transport_route(state, path, style, &mut transport);
            }
            if let Some(cell) = state.redeployment(unit_id).and_then(|s| s.blocked_at)
                && obstructions.insert(cell)
            {
                append_blocked_marker(state, cell, style, &mut selected_blocked);
            }
            if emphasis == RouteEmphasis::Selected {
                for waypoint in plan.waypoints() {
                    let layer = if waypoint.entry_cause() == ech_sim::UnitEntryCause::Redeployment {
                        &mut transport
                    } else {
                        &mut selected_waypoints
                    };
                    append_waypoint_markers(state, &[waypoint.coordinate()], style, layer);
                }
            }
            continue;
        }
        if emphasis == RouteEmphasis::Selected {
            selected_status = Some(status);
            let display = cached_display_plan(&mut cache.display_plans, state, unit_id, plan);
            if let Some(active) = display
                .legs
                .iter()
                .find(|leg| leg.kind == DisplayRouteLegKind::Active)
            {
                append_route_ribbon(
                    state,
                    &active.coordinates,
                    &config,
                    true,
                    true,
                    &mut selected_active,
                );
            }
            let queued = connected_queued_coordinates(&display.legs);
            append_route_ribbon(state, &queued, &config, false, true, &mut selected_queued);
            if !selected_destination_units.contains(&unit_id) {
                append_waypoint_markers(
                    state,
                    &display.waypoints,
                    &config,
                    &mut selected_waypoints,
                );
            }
            if let Some(blocked) = display.blocked_endpoint {
                obstructions.insert(blocked);
                append_blocked_marker(state, blocked, &config, &mut selected_blocked);
            }
            continue;
        }

        let path = plan.remaining_path();
        if status == OrderStatus::Blocked || path.len() < 2 {
            if status == OrderStatus::Blocked
                && let Some(destination) = plan.destination()
                && obstructions.insert(destination)
            {
                append_blocked_marker(state, destination, &context_config, &mut local_blocked);
            }
            continue;
        }
        if paths.insert(path) {
            let arrow = arrowheads.insert(path[path.len() - 1]);
            append_route_ribbon(
                state,
                path,
                &context_config,
                true,
                arrow,
                &mut formation_active,
            );
        }
    }

    let selected_material = match selected_status {
        Some(OrderStatus::Blocked) => route_materials.blocked.clone(),
        Some(OrderStatus::Moving) => route_materials.moving.clone(),
        _ => route_materials.waiting.clone(),
    };
    for (kind, geometry, material) in [
        (
            RouteLayerKind::Preview,
            preview_geometry,
            route_materials.preview.clone(),
        ),
        (
            RouteLayerKind::SelectedActive,
            selected_active,
            selected_material,
        ),
        (
            RouteLayerKind::SelectedQueued,
            selected_queued,
            route_materials.queued.clone(),
        ),
        (
            RouteLayerKind::SelectedWaypoints,
            selected_waypoints,
            route_materials.queued.clone(),
        ),
        (
            RouteLayerKind::SelectedIntentWaypoints,
            selected_intent_waypoints,
            route_materials.subdued.clone(),
        ),
        (
            RouteLayerKind::SelectedDestination,
            selected_destinations_geometry,
            route_materials.destination.clone(),
        ),
        (
            RouteLayerKind::SelectedBlocked,
            selected_blocked,
            route_materials.blocked.clone(),
        ),
        (
            RouteLayerKind::Transport,
            transport,
            route_materials.transport.clone(),
        ),
        (
            RouteLayerKind::FormationActive,
            formation_active,
            route_materials.medium.clone(),
        ),
        (
            RouteLayerKind::LocalActive,
            local_active,
            route_materials.subdued.clone(),
        ),
        (
            RouteLayerKind::LocalBlocked,
            local_blocked,
            route_materials.blocked.clone(),
        ),
    ] {
        update_route_layer(
            &mut commands,
            &mut layers,
            &mut meshes,
            &mut layer_query,
            kind,
            geometry,
            material,
        );
    }
}

fn selected_destination_stamps(
    state: &GameState,
    selection: &MapSelection,
) -> Vec<SelectedDestinationStamp> {
    selection
        .units()
        .iter()
        .filter_map(|unit_id| {
            let intent = state.destination_intent(unit_id)?;
            let destinations = intent.destinations().collect::<Vec<_>>();
            (intent.status().is_active() && !destinations.is_empty()).then_some(
                SelectedDestinationStamp {
                    unit_id,
                    revision: intent.revision(),
                    destinations,
                },
            )
        })
        .collect()
}

fn route_arrow_needs_rebuild(
    cache: &RouteArrowCache,
    stamp: &RouteArrowStamp,
    config_changed: bool,
) -> bool {
    config_changed || cache.stamp.as_ref() != Some(stamp)
}

fn cached_display_plan<'a>(
    plans: &'a mut BTreeMap<UnitId, DisplayMovementPlan>,
    state: &GameState,
    unit_id: UnitId,
    plan: &ech_sim::MovementPlan,
) -> &'a DisplayMovementPlan {
    let unit_coordinate = state
        .unit(unit_id)
        .map_or(MicroHexCoord::new(0, 0), |unit| unit.position());
    let key = DisplayPlanKey {
        unit: unit_id,
        plan_revision: plan.revision(),
        unit_coordinate,
        occupancy_revision: state.occupancy_revision(),
        map_revision: state.map_revision(),
        movement_rule_revision: state.movement_rule_revision(),
    };
    let stale = plans.get(&unit_id).is_none_or(|cached| cached.key != key);
    if stale {
        plans.insert(unit_id, build_display_movement_plan(state, plan, key));
    }
    plans.get(&unit_id).expect("display plan was inserted")
}

fn build_display_movement_plan(
    state: &GameState,
    plan: &ech_sim::MovementPlan,
    key: DisplayPlanKey,
) -> DisplayMovementPlan {
    let waypoints = plan
        .waypoints()
        .map(|waypoint| waypoint.coordinate())
        .collect::<Vec<_>>();
    let mut legs = Vec::new();
    let mut blocked_endpoint = None;
    let mut cursor = key.unit_coordinate;
    let mut queued_start = 0;
    if let Some(active) = plan.active_route() {
        let coordinates = active.remaining_path().to_vec();
        if let Some(&end) = coordinates.last() {
            cursor = end;
        }
        if coordinates.len() >= 2 {
            legs.push(DisplayRouteLeg {
                kind: DisplayRouteLegKind::Active,
                coordinates,
            });
        }
        queued_start = usize::from(!waypoints.is_empty());
    }
    for waypoint in plan.waypoints().skip(queued_start) {
        // Transport legs can only use friendly territory. Keep the actual queued
        // markers and never project a speculative ordinary route through contact.
        if waypoint.entry_cause() == ech_sim::UnitEntryCause::Redeployment {
            break;
        }
        let destination = waypoint.coordinate();
        match plan_route_from(
            state,
            plan.unit_id(),
            cursor,
            destination,
            UNBOUNDED_ROUTE_HORIZON,
        ) {
            Ok(RoutePlan::Found(route)) if route.path().first() == Some(&cursor) => {
                let coordinates = route.path().to_vec();
                cursor = destination;
                if coordinates.len() >= 2 {
                    legs.push(DisplayRouteLeg {
                        kind: DisplayRouteLegKind::Queued,
                        coordinates,
                    });
                }
            }
            _ => {
                blocked_endpoint = Some(destination);
                break;
            }
        }
    }
    DisplayMovementPlan {
        key,
        legs,
        waypoints,
        blocked_endpoint,
    }
}

fn connected_queued_coordinates(legs: &[DisplayRouteLeg]) -> Vec<MicroHexCoord> {
    let mut coordinates = Vec::new();
    for leg in legs
        .iter()
        .filter(|leg| leg.kind == DisplayRouteLegKind::Queued)
    {
        if coordinates.is_empty() {
            coordinates.extend_from_slice(&leg.coordinates);
        } else if coordinates.last() == leg.coordinates.first() {
            coordinates.extend_from_slice(&leg.coordinates[1..]);
        } else {
            break;
        }
    }
    coordinates
}

#[allow(clippy::too_many_arguments)]
fn update_route_layer(
    commands: &mut Commands,
    layers: &mut RouteLayerAssets,
    meshes: &mut Assets<Mesh>,
    query: &mut Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility)>,
    kind: RouteLayerKind,
    geometry: RouteMeshData,
    material: Handle<StandardMaterial>,
) {
    let change = layers
        .layers
        .entry(kind)
        .or_default()
        .apply(geometry.into_geometry(), meshes);
    match change {
        ManagedMeshChange::None => {}
        ManagedMeshChange::Hide(entity) => {
            if let Ok((_, mut visibility)) = query.get_mut(entity) {
                *visibility = Visibility::Hidden;
            }
        }
        ManagedMeshChange::Show(entity) => {
            if let Ok((mut existing_material, mut visibility)) = query.get_mut(entity) {
                existing_material.0 = material;
                *visibility = Visibility::Visible;
            }
        }
        ManagedMeshChange::Spawn(handle) => {
            let entity = commands
                .spawn((
                    Name::new(format!("Route layer {kind:?}")),
                    Mesh3d(handle),
                    bevy::light::NotShadowCaster,
                    MeshMaterial3d(material),
                    Transform::default(),
                    Visibility::Visible,
                    kind,
                ))
                .id();
            if let Some(layer) = layers.layers.get_mut(&kind) {
                layer.set_entity(entity);
            }
        }
    }
}

fn transport_leg(plan: &ech_sim::MovementPlan) -> bool {
    plan.waypoints()
        .next()
        .is_some_and(|w| w.entry_cause() == ech_sim::UnitEntryCause::Redeployment)
}

/// Paired chevrons use only the retained leg and share one selected route mesh.
fn append_transport_route(
    state: &GameState,
    path: &[MicroHexCoord],
    config: &RouteArrowConfig,
    geometry: &mut RouteMeshData,
) {
    let points = terrain_clear_route_points(state, path, config);
    for edge in points.windows(2) {
        let [from, to] = edge else { continue };
        let direction = horizontal_direction(*from, *to);
        let width = config.ribbon_width;
        let back = direction * config.arrowhead_size;
        let side = perpendicular(direction) * config.arrowhead_size;
        let center = from.lerp(*to, 0.62);
        for tip in [center, center + back * 1.5] {
            append_stroke(geometry, tip - back + side, tip, width);
            append_stroke(geometry, tip - back - side, tip, width);
        }
    }
}

fn append_route_ribbon(
    state: &GameState,
    path: &[MicroHexCoord],
    config: &RouteArrowConfig,
    trim_start: bool,
    arrowhead: bool,
    geometry: &mut RouteMeshData,
) {
    let mut points = terrain_clear_route_points(state, path, config);
    if points.len() < 2 {
        return;
    }
    if trim_start {
        let first_direction = horizontal_direction(points[0], points[1]);
        let first_edge_length = points[0].distance(points[1]);
        points[0] += first_direction * config.counter_clearance.min(first_edge_length * 0.55);
    }
    let half_width = config.ribbon_width * 0.5;
    let mut left = Vec::with_capacity(points.len());
    let mut right = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let side = if index == 0 {
            perpendicular(horizontal_direction(points[0], points[1])) * half_width
        } else if index + 1 == points.len() {
            perpendicular(horizontal_direction(points[index - 1], points[index])) * half_width
        } else {
            let incoming = perpendicular(horizontal_direction(points[index - 1], points[index]));
            let outgoing = perpendicular(horizontal_direction(points[index], points[index + 1]));
            let miter = (incoming + outgoing).normalize_or_zero();
            let denominator = miter.dot(outgoing).abs().max(0.5);
            miter * (half_width / denominator).min(half_width * 2.0)
        };
        left.push(points[index] + side);
        right.push(points[index] - side);
    }
    for index in 0..points.len() - 1 {
        push_quad(
            geometry,
            left[index],
            right[index],
            right[index + 1],
            left[index + 1],
        );
    }
    if arrowhead {
        let destination = *points.last().expect("at least two points");
        let previous = points[points.len() - 2];
        let direction = horizontal_direction(previous, destination);
        let back = direction * config.arrowhead_size;
        let side = perpendicular(direction) * config.arrowhead_size * 0.65;
        push_triangle(
            geometry,
            destination,
            destination - back + side,
            destination - back - side,
        );
    }
}

fn terrain_clear_route_points(
    state: &GameState,
    path: &[MicroHexCoord],
    config: &RouteArrowConfig,
) -> Vec<Vec3> {
    path.iter()
        .enumerate()
        .filter_map(|(index, &coordinate)| {
            let current = state.map().get(coordinate)?;
            let mut height = elevation_to_world_height(current.elevation());
            for neighbour in [
                index.checked_sub(1),
                (index + 1 < path.len()).then_some(index + 1),
            ]
            .into_iter()
            .flatten()
            {
                if let Some(tile) = state.map().get(path[neighbour]) {
                    height = height.max(elevation_to_world_height(tile.elevation()));
                }
            }
            let center = micro_hex_center_xz(coordinate);
            Some(Vec3::new(
                center.x,
                height + config.route_clearance,
                center.y,
            ))
        })
        .collect()
}

fn horizontal_direction(from: Vec3, to: Vec3) -> Vec3 {
    Vec3::new(to.x - from.x, 0.0, to.z - from.z).normalize_or_zero()
}

fn perpendicular(direction: Vec3) -> Vec3 {
    Vec3::new(-direction.z, 0.0, direction.x)
}

fn append_waypoint_markers(
    state: &GameState,
    waypoints: &[MicroHexCoord],
    config: &RouteArrowConfig,
    geometry: &mut RouteMeshData,
) {
    let radius = config.waypoint_marker_size * 0.5;
    for &coordinate in waypoints {
        let Some(tile) = state.map().get(coordinate) else {
            continue;
        };
        let center_xz = micro_hex_center_xz(coordinate);
        let center = Vec3::new(
            center_xz.x,
            elevation_to_world_height(tile.elevation())
                + config.route_clearance
                + config.marker_clearance,
            center_xz.y,
        );
        push_quad(
            geometry,
            center + Vec3::new(0.0, 0.0, -radius),
            center + Vec3::new(radius, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, radius),
            center + Vec3::new(-radius, 0.0, 0.0),
        );
    }
}

fn append_destination_intent_markers(
    state: &GameState,
    destinations: &[MicroHexCoord],
    config: &RouteArrowConfig,
    current: &mut RouteMeshData,
    intermediate: &mut RouteMeshData,
    ultimate: &mut RouteMeshData,
) {
    let Some((&ultimate_destination, preceding)) = destinations.split_last() else {
        return;
    };
    if let Some((&current_destination, intermediate_destinations)) = preceding.split_first() {
        append_waypoint_markers(state, &[current_destination], config, current);
        append_waypoint_markers(state, intermediate_destinations, config, intermediate);
    }
    append_destination_marker(state, ultimate_destination, config, ultimate);
}

fn append_destination_marker(
    state: &GameState,
    coordinate: MicroHexCoord,
    config: &RouteArrowConfig,
    geometry: &mut RouteMeshData,
) {
    let Some(tile) = state.map().get(coordinate) else {
        return;
    };
    let center_xz = micro_hex_center_xz(coordinate);
    let center = Vec3::new(
        center_xz.x,
        elevation_to_world_height(tile.elevation())
            + config.route_clearance
            + config.marker_clearance,
        center_xz.y,
    );
    let radius = config.destination_marker_size * 0.5;
    let width = config.ribbon_width * 0.45;
    let points = [
        center + Vec3::new(0.0, 0.0, -radius),
        center + Vec3::new(radius, 0.0, 0.0),
        center + Vec3::new(0.0, 0.0, radius),
        center + Vec3::new(-radius, 0.0, 0.0),
    ];
    for index in 0..points.len() {
        append_stroke(
            geometry,
            points[index],
            points[(index + 1) % points.len()],
            width,
        );
    }
}

fn append_blocked_marker(
    state: &GameState,
    coordinate: MicroHexCoord,
    config: &RouteArrowConfig,
    geometry: &mut RouteMeshData,
) {
    let Some(tile) = state.map().get(coordinate) else {
        return;
    };
    let xz = micro_hex_center_xz(coordinate);
    let center = Vec3::new(
        xz.x,
        elevation_to_world_height(tile.elevation())
            + config.route_clearance
            + config.marker_clearance,
        xz.y,
    );
    let radius = config.waypoint_marker_size * 0.6;
    let width = config.ribbon_width * 0.7;
    append_stroke(
        geometry,
        center + Vec3::new(-radius, 0.0, -radius),
        center + Vec3::new(radius, 0.0, radius),
        width,
    );
    append_stroke(
        geometry,
        center + Vec3::new(-radius, 0.0, radius),
        center + Vec3::new(radius, 0.0, -radius),
        width,
    );
}

fn append_stroke(geometry: &mut RouteMeshData, from: Vec3, to: Vec3, width: f32) {
    let side = perpendicular(horizontal_direction(from, to)) * width * 0.5;
    push_quad(geometry, from - side, from + side, to + side, to - side);
}

fn push_quad(geometry: &mut RouteMeshData, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
    let Ok(base) = u32::try_from(geometry.positions.len()) else {
        return;
    };
    geometry
        .positions
        .extend([a.to_array(), b.to_array(), c.to_array(), d.to_array()]);
    geometry.normals.extend([[0.0, 1.0, 0.0]; 4]);
    geometry
        .indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_triangle(geometry: &mut RouteMeshData, a: Vec3, b: Vec3, c: Vec3) {
    let Ok(base) = u32::try_from(geometry.positions.len()) else {
        return;
    };
    geometry
        .positions
        .extend([a.to_array(), b.to_array(), c.to_array()]);
    geometry.normals.extend([[0.0, 1.0, 0.0]; 3]);
    geometry.indices.extend([base, base + 1, base + 2]);
}

fn update_movement_readout(
    preview: Res<MovementPreview>,
    mut readouts: Query<&mut Text, With<MovementReadout>>,
) {
    if !preview.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    **text = movement_readout(preview.hovered, &preview.route);
}

fn movement_readout(destination: Option<MicroHexCoord>, route: &RoutePreview) -> String {
    match route {
        RoutePreview::Inactive => "Movement preview: inactive; choose Move".to_owned(),
        RoutePreview::NoSelectedUnit => "Movement planning: select a unit".to_owned(),
        RoutePreview::GroupMovementDeferred => {
            "Movement planning: group movement deferred".to_owned()
        }
        RoutePreview::AwaitingDestination => "Route preview: hover a destination".to_owned(),
        RoutePreview::InvalidUnit => {
            "Route preview: unavailable\nReason: selected unit is invalid".to_owned()
        }
        RoutePreview::InvalidDestination(InvalidDestinationReason::AbsentCoordinate) => {
            "Route preview: unavailable\nReason: coordinate is absent".to_owned()
        }
        RoutePreview::InvalidDestination(InvalidDestinationReason::UntraversableTile) => {
            "Route preview: unavailable\nReason: terrain is untraversable".to_owned()
        }
        RoutePreview::Blocked(occupant) => {
            format!("Route preview: unavailable\nReason: occupied by unit {occupant}")
        }
        RoutePreview::Unreachable => "Route preview: unavailable\nReason: disconnected".to_owned(),
        RoutePreview::Found(found) => {
            let destination = destination
                .map(|coordinate| format!("q={}, r={}", coordinate.q(), coordinate.r()))
                .unwrap_or_else(|| "--".to_owned());
            format!(
                "Route preview: {destination}\nEstimated travel: {} ({} ticks)",
                format_travel_time(found.total_duration()),
                found.total_duration()
            )
        }
    }
}

pub(crate) fn format_travel_time(duration: TravelTicks) -> String {
    let total_minutes = u128::from(duration.value()) * u128::from(MINUTES_PER_SIMULATION_TICK);
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    match (hours, minutes) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// Cached presentation view of the selected unit's active movement order.
#[derive(Clone, Default, Resource)]
struct OrderPresentation {
    selected_unit: Option<UnitId>,
    status: Option<OrderStatus>,
    leg_destination: Option<MicroHexCoord>,
    intent_revision: Option<u64>,
    ultimate_destination: Option<MicroHexCoord>,
    engagement: Option<ech_sim::CombatId>,
    remaining: Option<TravelTicks>,
    paused: bool,
}

fn displayed_order_view(
    state: &GameState,
    unit_id: UnitId,
    has_active_destination_intent: bool,
) -> Option<&ech_sim::MovementPlan> {
    state
        .order(unit_id)
        .filter(|order| !has_active_destination_intent || order.status().is_active())
}

fn update_order_presentation(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    clock_control: Res<crate::clock::ClockControl>,
    outcome: Res<crate::simulation::CommandOutcome>,
    mut presentation: ResMut<OrderPresentation>,
    mut readouts: Query<&mut Text, With<OrderStatusReadout>>,
) {
    let selected = selection.single_selected_unit();
    let intent_view = selected
        .and_then(|id| simulation.state().destination_intent(id))
        .filter(|intent| intent.status().is_active());
    let order_view =
        selected.and_then(|id| displayed_order_view(simulation.state(), id, intent_view.is_some()));
    let status = order_view.map(ech_sim::MovementPlan::status);
    let leg_destination = order_view.and_then(ech_sim::MovementPlan::destination);
    let intent_revision = intent_view.map(|intent| intent.revision());
    let ultimate_destination = intent_view.and_then(|intent| intent.ultimate_destination());
    let engagement = selected.and_then(|id| simulation.state().engagement_for_unit(id));
    let remaining = order_view.map(|order| order.estimated_remaining(simulation.state()));
    let paused = clock_control.is_paused();
    let needs_update = presentation.selected_unit != selected
        || presentation.status != status
        || presentation.leg_destination != leg_destination
        || presentation.intent_revision != intent_revision
        || presentation.ultimate_destination != ultimate_destination
        || presentation.engagement != engagement
        || presentation.remaining != remaining
        || presentation.paused != paused
        || outcome.is_changed();

    if !needs_update {
        return;
    }

    presentation.selected_unit = selected;
    presentation.status = status;
    presentation.leg_destination = leg_destination;
    presentation.intent_revision = intent_revision;
    presentation.ultimate_destination = ultimate_destination;
    presentation.engagement = engagement;
    presentation.remaining = remaining;
    presentation.paused = paused;

    let text = order_status_text(
        presentation.status,
        presentation.leg_destination,
        presentation.ultimate_destination,
        presentation.engagement.is_some(),
        presentation.remaining,
        paused,
        outcome.result.as_ref().filter(|result| match result {
            CommandResult::EnemyOccupiedDestination { unit_id, .. }
            | CommandResult::BlockedDestination { unit_id, .. }
            | CommandResult::UnreachableDestination { unit_id, .. }
            | CommandResult::InvalidWaypoint { unit_id, .. } => selected == Some(*unit_id),
            _ => false,
        }),
    );

    if let Ok(mut readout) = readouts.single_mut()
        && readout.as_str() != text
    {
        **readout = text;
    }
}

fn order_status_text(
    status: Option<OrderStatus>,
    leg_destination: Option<MicroHexCoord>,
    ultimate_destination: Option<MicroHexCoord>,
    engaged: bool,
    remaining: Option<TravelTicks>,
    paused: bool,
    last_result: Option<&CommandResult>,
) -> String {
    let Some(status) = status else {
        if let Some(destination) = ultimate_destination {
            let phase = if engaged {
                "engaged; destination retained"
            } else {
                "awaiting executable route"
            };
            let paused_suffix = if paused { " (paused)" } else { "" };
            return format!(
                "Advance: {phase}{paused_suffix}\nUltimate destination: q={}, r={}",
                destination.q(),
                destination.r()
            );
        }
        return match last_result {
            Some(CommandResult::EnemyOccupiedDestination { destination, .. }) => format!(
                "Move rejected: enemy occupies q={}, r={}",
                destination.q(),
                destination.r()
            ),
            Some(CommandResult::BlockedDestination { destination, .. }) => format!(
                "Order rejected: occupied at q={}, r={}",
                destination.q(),
                destination.r()
            ),
            Some(CommandResult::UnreachableDestination { destination, .. }) => format!(
                "Order rejected: unreachable at q={}, r={}",
                destination.q(),
                destination.r()
            ),
            Some(CommandResult::InvalidWaypoint {
                waypoint, reason, ..
            }) => format!(
                "Order rejected: invalid waypoint at q={}, r={} ({reason:?})",
                waypoint.q(),
                waypoint.r()
            ),
            _ => "No active order".to_owned(),
        };
    };

    let status_label = match status {
        OrderStatus::Waiting => "Waiting",
        OrderStatus::Moving => "Moving",
        OrderStatus::Blocked => "Blocked",
        OrderStatus::Completed => "Completed",
        OrderStatus::Cancelled => "Cancelled",
    };

    let paused_suffix = if paused && (status.is_active() || ultimate_destination.is_some()) {
        " (paused)"
    } else {
        ""
    };

    match (leg_destination, ultimate_destination, remaining) {
        (Some(leg), Some(ultimate), Some(eta)) => {
            let eta = format_travel_time(eta);
            format!(
                "Advance: {status_label}{paused_suffix}\nCurrent leg: q={}, r={}\nUltimate destination: q={}, r={}\nCurrent-leg ETA: {eta}",
                leg.q(),
                leg.r(),
                ultimate.q(),
                ultimate.r()
            )
        }
        (leg, Some(ultimate), _) => {
            let current_leg = leg.map_or_else(
                || "Current leg: awaiting route".to_owned(),
                |leg| format!("Current leg: q={}, r={}", leg.q(), leg.r()),
            );
            format!(
                "Advance: {status_label}{paused_suffix}\n{current_leg}\nUltimate destination: q={}, r={}",
                ultimate.q(),
                ultimate.r()
            )
        }
        (Some(dest), None, Some(eta)) => {
            let eta = format_travel_time(eta);
            format!(
                "Order: {status_label}{paused_suffix}\nDestination: q={}, r={}\nETA: {eta}",
                dest.q(),
                dest.r()
            )
        }
        _ => format!("Order: {status_label}{paused_suffix}"),
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        DEFAULT_PLANNING_HORIZON, FactionId, GameCommand, GameState, MovementProfile,
        TerritorialControl, TravelTicks, Unit, UnitId, reachable_area,
    };

    use super::{
        DisplayPlanKey, DisplayRouteLegKind, MapHighlight, MovementPlanningSettings,
        MovementPreview, MovementQueryStamp, MovementSubjectStamp, RouteArrowCache,
        RouteArrowConfig, RouteArrowStamp, RouteDisplayPolicy, RouteEmphasis, RouteLayerAssets,
        RouteLayerKind, RouteMeshData, RouteOwnershipPolicy, RoutePreview,
        append_destination_intent_markers, append_destination_marker, append_route_ribbon,
        build_display_movement_plan, connected_queued_coordinates, displayed_order_view,
        format_travel_time, map_highlight, movement_readout, order_status_text,
        query_route_preview, route_arrow_needs_rebuild, route_emphasis,
        selected_destination_stamps, setup_movement_presentation, terrain_clear_route_points,
        update_movement_preview, update_route_layer,
    };
    use crate::{
        generated_mesh::GeneratedGeometry,
        map_layout::micro_hex_center_xz,
        overview::RepresentationLevel,
        selection::{MapSelection, map_tool_owns_movement},
        simulation::SimulationResource,
        toolbar::ActiveMapTool,
    };

    fn state() -> GameState {
        let start = MicroHexCoord::new(-2, 1);
        let destination = MicroHexCoord::new(-1, 1);
        let mut map = MicroHexMap::new();
        for coordinate in [
            start,
            destination,
            MicroHexCoord::new(0, 1),
            MicroHexCoord::new(1, 1),
        ] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(35),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        state
            .insert_unit(Unit::new(
                UnitId::new(1001),
                FactionId::SideA,
                "A-01",
                start,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
    }

    #[test]
    fn redeployment_chevrons_only_cover_the_retained_selected_path() {
        let state = state();
        let before = state.clone();
        let style = RouteArrowConfig::default();
        let path = [
            MicroHexCoord::new(-2, 1),
            MicroHexCoord::new(-1, 1),
            MicroHexCoord::new(0, 1),
        ];
        let mut markers = RouteMeshData::default();
        super::append_transport_route(&state, &path[..1], &style, &mut markers);
        assert!(markers.positions.is_empty());
        super::append_transport_route(&state, &path, &style, &mut markers);
        assert!(markers.is_valid());
        assert_eq!(markers.positions.len(), 2 * 4 * 4);
        assert_ne!(style.transport_colour, style.moving_colour);
        assert_eq!(state, before);
    }

    #[test]
    fn default_planning_horizon_is_twenty_four_game_hours() {
        assert_eq!(
            MovementPlanningSettings::default().horizon,
            TravelTicks::new(96)
        );
        assert_eq!(format_travel_time(TravelTicks::new(96)), "24h");
    }

    #[test]
    fn destination_markers_follow_ordered_append_replacement_and_cancellation() {
        let unit_id = UnitId::new(1001);
        let first_destination = MicroHexCoord::new(-1, 1);
        let second_destination = MicroHexCoord::new(0, 1);
        let third_destination = MicroHexCoord::new(1, 1);
        let replacement = second_destination;
        let mut state = state();
        let mut selection = MapSelection::default();
        selection.select_unit(unit_id, FactionId::SideA, false);

        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: first_destination,
                append: false,
            }),
            ech_sim::CommandResult::DestinationIntentSet { .. }
        ));
        let first = selected_destination_stamps(&state, &selection);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].unit_id, unit_id);
        assert_eq!(first[0].destinations, [first_destination]);

        for destination in [second_destination, third_destination] {
            assert!(matches!(
                state.apply_command(&GameCommand::IssueAdvanceTo {
                    unit_id,
                    destination,
                    append: true,
                }),
                ech_sim::CommandResult::DestinationIntentAppended { .. }
            ));
        }
        let appended = selected_destination_stamps(&state, &selection);
        assert_eq!(appended.len(), 1);
        assert_eq!(
            appended[0].destinations,
            [first_destination, second_destination, third_destination]
        );
        assert_ne!(appended[0].revision, first[0].revision);

        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: replacement,
                append: false,
            }),
            ech_sim::CommandResult::DestinationIntentSet { .. }
        ));
        let replaced = selected_destination_stamps(&state, &selection);
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[0].destinations, [replacement]);
        assert_ne!(replaced[0].revision, appended[0].revision);

        assert!(matches!(
            state.apply_command(&GameCommand::ClearMovementPlan { unit_id }),
            ech_sim::CommandResult::MovementPlanCleared { .. }
        ));
        assert!(selected_destination_stamps(&state, &selection).is_empty());
    }

    #[test]
    fn destination_intent_markers_separate_current_intermediate_and_ultimate_without_a_route() {
        let state = state();
        let config = RouteArrowConfig::default();
        let destinations = [
            MicroHexCoord::new(-1, 1),
            MicroHexCoord::new(0, 1),
            MicroHexCoord::new(1, 1),
        ];
        let mut current = RouteMeshData::default();
        let mut intermediate = RouteMeshData::default();
        let mut ultimate = RouteMeshData::default();

        append_destination_intent_markers(
            &state,
            &destinations,
            &config,
            &mut current,
            &mut intermediate,
            &mut ultimate,
        );

        assert!(current.is_valid());
        assert!(intermediate.is_valid());
        assert!(ultimate.is_valid());
        assert_eq!(current.positions.len(), 4);
        assert_eq!(intermediate.positions.len(), 4);
        assert_eq!(ultimate.positions.len(), 16);
    }

    #[test]
    fn destination_marker_survives_contact_without_projecting_a_route_beyond_it() {
        let unit_id = UnitId::new(1001);
        let contact = MicroHexCoord::new(0, 1);
        let ultimate = MicroHexCoord::new(1, 1);
        let mut state = state();
        state
            .insert_unit(Unit::new(
                UnitId::new(2001),
                FactionId::SideB,
                "B-01",
                contact,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let result = state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id,
            destination: ultimate,
            append: false,
        });
        assert!(matches!(
            result,
            ech_sim::CommandResult::DestinationIntentSet {
                immediate_contact: None,
                ..
            }
        ));
        let plan = state.order(unit_id).unwrap();
        let display = build_display_movement_plan(
            &state,
            plan,
            DisplayPlanKey {
                unit: unit_id,
                plan_revision: plan.revision(),
                unit_coordinate: state.unit(unit_id).unwrap().position(),
                occupancy_revision: state.occupancy_revision(),
                map_revision: state.map_revision(),
                movement_rule_revision: state.movement_rule_revision(),
            },
        );
        assert_eq!(display.legs.len(), 1);
        assert_eq!(
            display.legs[0].coordinates,
            [MicroHexCoord::new(-2, 1), MicroHexCoord::new(-1, 1)]
        );
        assert!(!display.legs[0].coordinates.contains(&contact));
        assert!(!display.legs[0].coordinates.contains(&ultimate));

        for _ in 0..32 {
            if state.engagement_for_unit(unit_id).is_some() {
                break;
            }
            state.advance_one_tick();
        }
        assert!(state.engagement_for_unit(unit_id).is_some());
        assert!(
            state
                .order(unit_id)
                .is_some_and(|plan| !plan.status().is_active())
        );

        let mut selection = MapSelection::default();
        selection.select_unit(unit_id, FactionId::SideA, false);
        assert_eq!(
            selected_destination_stamps(&state, &selection)
                .into_iter()
                .flat_map(|stamp| stamp.destinations)
                .collect::<Vec<_>>(),
            vec![ultimate]
        );

        let mut geometry = RouteMeshData::default();
        append_destination_marker(
            &state,
            ultimate,
            &RouteArrowConfig::default(),
            &mut geometry,
        );
        assert!(geometry.is_valid());
    }

    #[test]
    fn order_readout_distinguishes_current_leg_from_ultimate_destination() {
        let leg = MicroHexCoord::new(-1, 1);
        let ultimate = MicroHexCoord::new(1, 1);
        let active = order_status_text(
            Some(ech_sim::OrderStatus::Moving),
            Some(leg),
            Some(ultimate),
            false,
            Some(TravelTicks::new(4)),
            false,
            None,
        );
        assert!(active.contains("Current leg: q=-1, r=1"));
        assert!(active.contains("Ultimate destination: q=1, r=1"));

        let engaged = order_status_text(None, None, Some(ultimate), true, None, false, None);
        assert!(engaged.contains("engaged; destination retained"));
        assert!(engaged.contains("Ultimate destination: q=1, r=1"));
    }

    #[test]
    fn distant_contact_readout_hides_the_cancelled_prefix_leg() {
        let unit_id = UnitId::new(1001);
        let contact = MicroHexCoord::new(0, 1);
        let ultimate = MicroHexCoord::new(1, 1);
        let mut state = state();
        state
            .insert_unit(Unit::new(
                UnitId::new(2001),
                FactionId::SideB,
                "B-01",
                contact,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id,
                destination: ultimate,
                append: false,
            }),
            ech_sim::CommandResult::DestinationIntentSet {
                immediate_contact: None,
                ..
            }
        ));
        for _ in 0..32 {
            if state.engagement_for_unit(unit_id).is_some() {
                break;
            }
            state.advance_one_tick();
        }

        assert!(state.engagement_for_unit(unit_id).is_some());
        assert!(
            state
                .order(unit_id)
                .is_some_and(|order| !order.status().is_active())
        );
        let intent = state
            .destination_intent(unit_id)
            .filter(|intent| intent.status().is_active())
            .unwrap();
        let displayed = displayed_order_view(&state, unit_id, true);
        assert!(displayed.is_none());
        let readout = order_status_text(
            displayed.map(ech_sim::MovementPlan::status),
            displayed.and_then(ech_sim::MovementPlan::destination),
            intent.ultimate_destination(),
            true,
            displayed.map(|order| order.estimated_remaining(&state)),
            false,
            None,
        );
        assert!(readout.contains("engaged; destination retained"));
        assert!(!readout.contains("Cancelled"));
    }

    #[test]
    fn ordinary_movement_query_stamp_ignores_control_only_changes() {
        let mut state = state();
        let before = MovementQueryStamp::from_state(&state);

        assert_eq!(
            state.set_control(
                MicroHexCoord::new(-2, 1),
                TerritorialControl::Controlled(FactionId::SideA),
            ),
            Ok(true)
        );
        assert_eq!(MovementQueryStamp::from_state(&state), before);
    }

    #[test]
    fn movement_subject_stamp_tracks_engagement_without_global_unit_revision() {
        let mut state = state();
        let selected = UnitId::new(1001);
        let target = MicroHexCoord::new(-1, 1);
        state
            .insert_unit(Unit::new(
                UnitId::new(2001),
                FactionId::SideB,
                "B-01",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let query_before = MovementQueryStamp::from_state(&state);
        let subject_before = MovementSubjectStamp::from_state(&state, Some(selected));

        assert!(matches!(
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![selected],
                target,
            }),
            ech_sim::CommandResult::AttackOrder(_)
        ));
        assert_eq!(MovementQueryStamp::from_state(&state), query_before);
        assert_ne!(
            MovementSubjectStamp::from_state(&state, Some(selected)),
            subject_before
        );
    }

    #[test]
    fn travel_time_formatting_handles_tick_hour_and_day_boundaries() {
        assert_eq!(format_travel_time(TravelTicks::ZERO), "0m");
        assert_eq!(format_travel_time(TravelTicks::new(1)), "15m");
        assert_eq!(format_travel_time(TravelTicks::new(3)), "45m");
        assert_eq!(format_travel_time(TravelTicks::new(4)), "1h");
        assert_eq!(format_travel_time(TravelTicks::new(5)), "1h 15m");
        assert_eq!(format_travel_time(TravelTicks::new(96)), "24h");
    }

    #[test]
    fn route_estimate_remains_consistent_with_the_fifteen_minute_tick() {
        // 46 ticks * 15 minutes = 690 minutes = 11 hours 30 minutes.
        assert_eq!(format_travel_time(TravelTicks::new(46)), "11h 30m");
        // The planning horizon stays 96 ticks = 24 game hours.
        assert_eq!(format_travel_time(DEFAULT_PLANNING_HORIZON), "24h");
    }

    #[test]
    fn movement_preview_queries_do_not_mutate_authoritative_game_state() {
        let state = state();
        let original = state.clone();
        let unit = UnitId::new(1001);
        let destination = MicroHexCoord::new(-1, 1);

        let _ = reachable_area(&state, unit, TravelTicks::new(96)).unwrap();
        let preview =
            query_route_preview(&state, Some(unit), Some(destination), TravelTicks::new(96));

        assert!(matches!(preview, RoutePreview::Found(_)));
        assert_eq!(state, original);
        assert_eq!(
            state.unit(unit).unwrap().position(),
            MicroHexCoord::new(-2, 1)
        );
    }

    fn resolved_preview_for_tool(tool: ActiveMapTool) -> MovementPreview {
        let destination = MicroHexCoord::new(-1, 1);
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), FactionId::SideA, false);
        selection.set_hovered(Some(destination));
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state()));
        app.insert_resource(selection);
        app.insert_resource(MovementPlanningSettings::default());
        app.insert_resource(tool);
        app.init_resource::<MovementPreview>();
        app.add_systems(Update, update_movement_preview);
        app.update();
        app.world().resource::<MovementPreview>().clone()
    }

    #[test]
    fn movement_preview_is_owned_only_by_move_tool() {
        for tool in [
            ActiveMapTool::None,
            ActiveMapTool::Move,
            ActiveMapTool::Attack,
            ActiveMapTool::FrontLineDraw,
            ActiveMapTool::FrontLineEdit,
        ] {
            let preview = resolved_preview_for_tool(tool);
            assert_eq!(preview.active, map_tool_owns_movement(tool));
            if tool == ActiveMapTool::Move {
                assert!(matches!(preview.route, RoutePreview::Found(_)));
                assert!(preview.reachable.is_some());
            } else {
                assert!(matches!(preview.route, RoutePreview::Inactive));
                assert!(preview.reachable.is_none());
            }
        }
    }

    #[test]
    fn leaving_move_mode_clears_preview_without_hiding_issued_routes() {
        let destination = MicroHexCoord::new(-1, 1);
        let mut state = state();
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1001),
                destination,
            }),
            ech_sim::CommandResult::MovementPlanReplaced { .. }
        ));
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), FactionId::SideA, false);
        selection.set_hovered(Some(destination));
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(selection);
        app.insert_resource(MovementPlanningSettings::default());
        app.insert_resource(ActiveMapTool::Move);
        app.init_resource::<MovementPreview>();
        app.add_systems(Update, update_movement_preview);
        app.update();
        assert!(matches!(
            app.world().resource::<MovementPreview>().route,
            RoutePreview::Found(_)
        ));

        *app.world_mut().resource_mut::<ActiveMapTool>() = ActiveMapTool::Attack;
        app.update();
        let preview = app.world().resource::<MovementPreview>();
        assert!(matches!(preview.route, RoutePreview::Inactive));
        assert!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .order(UnitId::new(1001))
                .is_some()
        );
    }

    #[test]
    fn authoritative_movement_invalidates_preview_from_the_old_origin() {
        let first_destination = MicroHexCoord::new(-1, 1);
        let hovered = MicroHexCoord::new(1, 1);
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), FactionId::SideA, false);
        selection.set_hovered(Some(hovered));
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state()));
        app.insert_resource(selection);
        app.insert_resource(MovementPlanningSettings::default());
        app.insert_resource(ActiveMapTool::Move);
        app.init_resource::<MovementPreview>();
        app.add_systems(Update, update_movement_preview);
        app.update();
        let RoutePreview::Found(initial) = &app.world().resource::<MovementPreview>().route else {
            panic!("initial route should resolve");
        };
        assert_eq!(initial.path()[0], MicroHexCoord::new(-2, 1));

        {
            let mut simulation = app.world_mut().resource_mut::<SimulationResource>();
            assert!(matches!(
                simulation.apply_command(&GameCommand::ReplaceMovementPlan {
                    unit_id: UnitId::new(1001),
                    destination: first_destination,
                }),
                ech_sim::CommandResult::MovementPlanReplaced { .. }
            ));
            for _ in 0..32 {
                simulation.advance_one_tick();
                if simulation
                    .unit(UnitId::new(1001))
                    .is_some_and(|unit| unit.position() == first_destination)
                {
                    break;
                }
            }
            assert_eq!(
                simulation.unit(UnitId::new(1001)).unwrap().position(),
                first_destination
            );
        }

        app.update();
        let RoutePreview::Found(updated) = &app.world().resource::<MovementPreview>().route else {
            panic!("route should be recalculated after authoritative movement");
        };
        assert_eq!(updated.path()[0], first_destination);
        assert_eq!(updated.path().last().copied(), Some(hovered));
    }

    #[test]
    fn route_paths_do_not_replace_terrain_materials() {
        let state = state();
        let start = MicroHexCoord::new(-2, 1);
        let destination = MicroHexCoord::new(-1, 1);
        let area = reachable_area(&state, UnitId::new(1001), TravelTicks::new(96)).unwrap();
        let route = query_route_preview(
            &state,
            Some(UnitId::new(1001)),
            Some(destination),
            TravelTicks::new(96),
        );
        let preview = MovementPreview {
            active: true,
            selected_unit: Some(UnitId::new(1001)),
            selection_count: 1,
            hovered: Some(destination),
            horizon: TravelTicks::new(96),
            query_stamp: MovementQueryStamp::from_state(&state),
            subject_stamp: MovementSubjectStamp::from_state(&state, Some(UnitId::new(1001))),
            reachable: Some(area),
            route,
        };

        assert_eq!(
            map_highlight(Some(start), Some(destination), start, &preview),
            MapHighlight::Selected
        );
        assert_eq!(
            map_highlight(Some(start), Some(destination), destination, &preview),
            MapHighlight::Hovered
        );
        assert_eq!(
            map_highlight(None, None, start, &preview),
            MapHighlight::Base
        );

        let unavailable = MovementPreview {
            route: RoutePreview::Unreachable,
            ..preview
        };
        assert_eq!(
            map_highlight(None, Some(destination), destination, &unavailable),
            MapHighlight::HoveredUnavailable
        );

        // With no hover and no issued route, a reachable-but-not-on-route
        // coordinate is now Base (reachable display moved to outline overlays).
        let reachable_only = MovementPreview {
            route: RoutePreview::AwaitingDestination,
            ..unavailable.clone()
        };
        assert_eq!(
            map_highlight(None, None, destination, &reachable_only),
            MapHighlight::Base
        );
        assert_eq!(
            map_highlight(None, None, MicroHexCoord::new(9, 9), &reachable_only),
            MapHighlight::Base
        );
    }

    #[test]
    fn route_readout_reports_destination_ticks_and_formatted_duration() {
        let state = state();
        let destination = MicroHexCoord::new(-1, 1);
        let preview = query_route_preview(
            &state,
            Some(UnitId::new(1001)),
            Some(destination),
            TravelTicks::new(96),
        );

        assert_eq!(
            movement_readout(Some(destination), &preview),
            "Route preview: q=-1, r=1\nEstimated travel: 1h 30m (6 ticks)"
        );
    }

    #[test]
    fn route_geometry_is_deterministic_and_clears_adjacent_tile_tops() {
        let state = state();
        let config = RouteArrowConfig::default();
        let path = [
            MicroHexCoord::new(-2, 1),
            MicroHexCoord::new(-1, 1),
            MicroHexCoord::new(0, 1),
        ];
        let first = terrain_clear_route_points(&state, &path, &config);
        let second = terrain_clear_route_points(&state, &path, &config);
        assert_eq!(first, second);
        for point in first {
            assert_eq!(
                point.y,
                crate::terrain::elevation_to_world_height(Elevation::new(35))
                    + config.route_clearance
            );
        }
    }

    #[test]
    fn ribbon_starts_beyond_counter_and_reuses_join_vertices_without_gaps() {
        let state = state();
        let config = RouteArrowConfig::default();
        let path = [
            MicroHexCoord::new(-2, 1),
            MicroHexCoord::new(-1, 1),
            MicroHexCoord::new(0, 1),
        ];
        let mut geometry = RouteMeshData::default();
        append_route_ribbon(&state, &path, &config, true, true, &mut geometry);
        assert!(geometry.is_valid());
        let centre = micro_hex_center_xz(path[0]);
        let start_midpoint = (Vec3::from_array(geometry.positions[0])
            + Vec3::from_array(geometry.positions[1]))
            * 0.5;
        assert!(
            Vec2::new(start_midpoint.x - centre.x, start_midpoint.z - centre.y).length()
                >= config.counter_clearance - f32::EPSILON
        );
        assert_eq!(geometry.positions[2], geometry.positions[5]);
        assert_eq!(geometry.positions[3], geometry.positions[4]);
        let mut repeat = RouteMeshData::default();
        append_route_ribbon(&state, &path, &config, true, true, &mut repeat);
        assert_eq!(geometry, repeat);
    }

    #[test]
    fn default_visibility_requires_selection_for_both_sandbox_factions() {
        let policy = RouteDisplayPolicy::default();
        let selected = UnitId::new(1001);
        let other = UnitId::new(1002);
        assert_eq!(
            route_emphasis(policy, selected, Some(selected), false),
            Some(RouteEmphasis::Selected)
        );
        assert_eq!(route_emphasis(policy, other, Some(selected), false), None);
        let ownership = RouteOwnershipPolicy::default();
        assert!(ownership.permits(FactionId::SideA));
        assert!(ownership.permits(FactionId::SideB));
    }

    #[test]
    fn automatic_routes_follow_executing_selection_and_hq_follows_unit_selection() {
        use ech_sim::{FormationId, MovementPlanSource};
        let formation = FormationId::new(110);
        let hq = MovementPlanSource::HeadquartersPositioning {
            formation_id: formation,
            responsibility_revision: 0,
        };
        let automatic = MovementPlanSource::OperationalReserve { formation };
        assert!(!super::context_route_visible(hq, false, true));
        assert!(super::context_route_visible(hq, true, false));
        assert!(!super::context_route_visible(automatic, false, false));
        assert!(super::context_route_visible(automatic, false, true));
        assert!(super::context_route_visible(automatic, true, false));
        assert!(super::context_route_visible(
            MovementPlanSource::Direct,
            false,
            false
        ));
    }

    #[test]
    fn route_groups_respect_zoom_and_explicit_physical_selection() {
        use ech_sim::FormationId;
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let division = FormationId::new(110);
        let hq = state.oob().formation(division).unwrap().hq_unit().unwrap();
        let close = super::route_groups(
            state,
            &[division],
            &[],
            RepresentationLevel::Tactical,
            RouteDisplayPolicy::default(),
        );
        let middle = super::route_groups(
            state,
            &[division],
            &[],
            RepresentationLevel::Formations,
            RouteDisplayPolicy::default(),
        );
        let far = super::route_groups(
            state,
            &[division],
            &[],
            RepresentationLevel::Macro,
            RouteDisplayPolicy::default(),
        );
        assert_eq!(close.len(), 10);
        assert_eq!(middle.len(), close.len());
        assert_eq!(far.len(), close.len());
        assert_eq!(close[&hq], super::RouteGroup::Unit(hq));
        let middle_groups: std::collections::BTreeSet<_> = middle.values().copied().collect();
        assert!(middle_groups.len() > 1 && middle_groups.len() < close.len());
        assert!(
            far.values()
                .all(|group| *group == super::RouteGroup::Formation(division))
        );
        let grouped = far
            .values()
            .flat_map(|group| {
                [
                    group.representative(super::OrderStatus::Moving),
                    group.representative(super::OrderStatus::Blocked),
                ]
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            grouped.len(),
            2,
            "one route and one obstruction for this Division"
        );
        let explicit = super::route_groups(
            state,
            &[],
            &[hq],
            RepresentationLevel::Macro,
            RouteDisplayPolicy::default(),
        );
        assert_eq!(explicit.get(&hq), Some(&super::RouteGroup::Unit(hq)));
        assert_eq!(explicit.len(), 1);
        assert!(
            super::route_groups(
                state,
                &[],
                &[],
                RepresentationLevel::Tactical,
                RouteDisplayPolicy::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn route_arrow_rebuild_is_change_driven() {
        let stamp = RouteArrowStamp {
            policy: RouteDisplayPolicy::SelectedFormation,
            locally_controlled_factions: (true, true),
            selected: Some(UnitId::new(1)),
            selected_units: vec![UnitId::new(1)],
            selected_formations: Vec::new(),
            level: RepresentationLevel::Tactical,
            visible_factions: (true, true),
            operational_membership_revision: 0,
            preview_path: vec![MicroHexCoord::new(0, 0)],
            permitted_plans: vec![(
                UnitId::new(1),
                7,
                MicroHexCoord::new(0, 0),
                ech_sim::OrderStatus::Moving,
            )],
            selected_destinations: Vec::new(),
            occupancy_revision: 1,
            map_revision: 0,
            movement_rule_revision: 0,
        };
        let mut cache = RouteArrowCache::default();
        assert!(route_arrow_needs_rebuild(&cache, &stamp, false));
        cache.stamp = Some(stamp.clone());
        assert!(!route_arrow_needs_rebuild(&cache, &stamp, false));
        assert!(route_arrow_needs_rebuild(&cache, &stamp, true));
    }

    #[test]
    fn startup_with_no_routes_creates_no_empty_route_mesh_asset() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.insert_resource(RouteArrowConfig::default());
        app.add_systems(Startup, setup_movement_presentation);
        app.update();
        assert!(app.world().resource::<Assets<Mesh>>().is_empty());
        assert!(
            app.world_mut()
                .query::<&RouteLayerKind>()
                .iter(app.world())
                .next()
                .is_none()
        );
    }

    #[test]
    fn empty_and_invalid_indexed_route_geometry_cannot_be_uploaded() {
        assert!(matches!(
            RouteMeshData::default().into_geometry(),
            GeneratedGeometry::Empty
        ));
        let invalid = RouteMeshData {
            positions: vec![[0.0, 0.0, 0.0]],
            normals: vec![[0.0, 1.0, 0.0]],
            indices: vec![0, 1, 2],
        };
        assert!(matches!(invalid.into_geometry(), GeneratedGeometry::Empty));
    }

    #[test]
    fn display_plan_connects_all_valid_waypoints_and_classifies_queued_legs() {
        let mut state = state();
        let unit = UnitId::new(1001);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: unit,
                destination: MicroHexCoord::new(-1, 1),
            }),
            ech_sim::CommandResult::MovementPlanReplaced { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: unit,
                destination: MicroHexCoord::new(0, 1),
            }),
            ech_sim::CommandResult::MovementWaypointAppended { .. }
        ));
        assert!(matches!(
            state.apply_command(&GameCommand::AppendMovementWaypoint {
                unit_id: unit,
                destination: MicroHexCoord::new(1, 1),
            }),
            ech_sim::CommandResult::MovementWaypointAppended { .. }
        ));
        let plan = state.order(unit).unwrap();
        let key = super::DisplayPlanKey {
            unit,
            plan_revision: plan.revision(),
            unit_coordinate: state.unit(unit).unwrap().position(),
            occupancy_revision: state.occupancy_revision(),
            map_revision: state.map_revision(),
            movement_rule_revision: state.movement_rule_revision(),
        };
        let display = build_display_movement_plan(&state, plan, key);
        assert_eq!(display.legs[0].kind, DisplayRouteLegKind::Active);
        assert!(
            display.legs[1..]
                .iter()
                .all(|leg| leg.kind == DisplayRouteLegKind::Queued)
        );
        for adjacent in display.legs.windows(2) {
            assert_eq!(
                adjacent[0].coordinates.last(),
                adjacent[1].coordinates.first()
            );
        }
        assert_eq!(
            connected_queued_coordinates(&display.legs),
            vec![
                MicroHexCoord::new(-1, 1),
                MicroHexCoord::new(0, 1),
                MicroHexCoord::new(1, 1)
            ]
        );
        assert_eq!(display.blocked_endpoint, None);
    }

    #[test]
    fn invalid_later_waypoint_keeps_preceding_display_legs_and_marks_endpoint() {
        let mut state = state();
        let unit = UnitId::new(1001);
        for command in [
            GameCommand::ReplaceMovementPlan {
                unit_id: unit,
                destination: MicroHexCoord::new(-1, 1),
            },
            GameCommand::AppendMovementWaypoint {
                unit_id: unit,
                destination: MicroHexCoord::new(0, 1),
            },
            GameCommand::AppendMovementWaypoint {
                unit_id: unit,
                destination: MicroHexCoord::new(1, 1),
            },
        ] {
            state.apply_command(&command);
        }
        state
            .insert_unit(Unit::new(
                UnitId::new(2000),
                FactionId::SideB,
                "BLOCKER",
                MicroHexCoord::new(1, 1),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let plan = state.order(unit).unwrap();
        let display = build_display_movement_plan(
            &state,
            plan,
            super::DisplayPlanKey {
                unit,
                plan_revision: plan.revision(),
                unit_coordinate: state.unit(unit).unwrap().position(),
                occupancy_revision: state.occupancy_revision(),
                map_revision: state.map_revision(),
                movement_rule_revision: state.movement_rule_revision(),
            },
        );
        assert_eq!(display.blocked_endpoint, Some(MicroHexCoord::new(1, 1)));
        assert_eq!(display.legs.len(), 2);
        assert_eq!(
            display.legs[0].coordinates.last(),
            display.legs[1].coordinates.first()
        );
    }

    #[derive(Resource)]
    struct TestLayerGeometry(RouteMeshData);

    fn apply_test_layer(
        mut commands: Commands,
        geometry: Res<TestLayerGeometry>,
        mut layers: ResMut<RouteLayerAssets>,
        mut meshes: ResMut<Assets<Mesh>>,
        mut query: Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility)>,
    ) {
        update_route_layer(
            &mut commands,
            &mut layers,
            &mut meshes,
            &mut query,
            RouteLayerKind::Preview,
            geometry.0.clone(),
            Handle::default(),
        );
    }

    fn valid_triangle() -> RouteMeshData {
        RouteMeshData {
            positions: vec![[0.0, 0.1, 0.0], [1.0, 0.1, 0.0], [0.0, 0.1, 1.0]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            indices: vec![0, 1, 2],
        }
    }

    #[test]
    fn route_layer_reuses_handle_and_hides_instead_of_uploading_empty_mesh() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(RouteLayerAssets::default());
        app.insert_resource(TestLayerGeometry(valid_triangle()));
        app.add_systems(Update, apply_test_layer);
        app.update();
        app.update();
        let first = app.world().resource::<RouteLayerAssets>().layers[&RouteLayerKind::Preview]
            .mesh()
            .unwrap()
            .clone();
        app.world_mut().resource_mut::<TestLayerGeometry>().0 = valid_triangle();
        app.update();
        let second = app.world().resource::<RouteLayerAssets>().layers[&RouteLayerKind::Preview]
            .mesh()
            .unwrap()
            .clone();
        assert_eq!(first, second);
        app.world_mut().resource_mut::<TestLayerGeometry>().0 = RouteMeshData::default();
        app.update();
        let layer = &app.world().resource::<RouteLayerAssets>().layers[&RouteLayerKind::Preview];
        assert_eq!(layer.mesh(), Some(&first));
        assert_eq!(
            *app.world()
                .get::<Visibility>(layer.entity().unwrap())
                .unwrap(),
            Visibility::Hidden
        );
    }
}
