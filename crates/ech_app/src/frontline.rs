use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::{prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    BoundaryEndpoint, EffectiveFrontLineResult, EffectiveFrontLineUnresolvedReason, FactionId,
    FormationId, FrontLineCoverageLevel, FrontLineEdge, FrontLineOrderId, FrontLineUnitDeployment,
    FrontLineUnitDeploymentStatus, GameCommand, HexDirection, TerritorialControl,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::{SQRT_3, micro_hex_center_xz},
    oob_panel::OobPanelState,
    operational_ui::cursor_over_operational_ui,
    selection::{MapSelection, SelectionResolved},
    simulation::{CommandQueue, PresentationInvalidations, SimulationResource},
    terrain::elevation_to_world_height,
};

const SELECTED_OUTLINE_CLEARANCE: f32 = 0.154;
const OWNERSHIP_RAIL_CLEARANCE: f32 = 0.16;
const COVERAGE_RAIL_CLEARANCE: f32 = 0.168;
const PREVIEW_CLEARANCE: f32 = 0.176;
const FRIENDLY_SIDE_OFFSET: f32 = 0.065;
const OWNERSHIP_RAIL_WIDTH: f32 = 0.22;
const COVERAGE_RAIL_WIDTH: f32 = 0.12;
const SELECTED_OUTLINE_WIDTH: f32 = 0.30;
const PREVIEW_RAIL_WIDTH: f32 = 0.11;
const WARNING_LINE_WIDTH: f32 = 0.09;
const TOOTH_WIDTH: f32 = 0.13;
const TOOTH_LENGTH: f32 = 0.24;
const ASSIGNED_MARKER_CLEARANCE: f32 = 0.18;
const ASSIGNED_MARKER_RADIUS: f32 = 0.68;
const ASSIGNED_MARKER_WIDTH: f32 = 0.045;

pub(crate) struct FrontLinePresentationPlugin;

impl Plugin for FrontLinePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrontLineToolState>()
            .init_resource::<FrontLinePointerCapture>()
            .init_resource::<FrontLineStrokeBoundaryCache>()
            .init_resource::<FrontLineLayers>()
            .init_resource::<EffectiveFrontLineCache>()
            .init_resource::<FrontLineRenderCache>()
            .add_systems(Startup, setup_front_line_materials)
            .add_systems(
                Update,
                handle_front_line_keyboard.after(crate::combat::maintain_combat_panel),
            )
            .add_systems(
                PostUpdate,
                handle_front_line_map_input.before(SelectionResolved),
            )
            .add_systems(
                PostUpdate,
                update_front_line_rendering.after(SelectionResolved),
            );
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum ToolMode {
    #[default]
    Idle,
    Create,
    Edit(FrontLineOrderId),
}

#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct FrontLineToolState {
    mode: ToolMode,
    commanding_formation: Option<FormationId>,
    faction: Option<FactionId>,
    preview: Vec<FrontLineEdge>,
    invalid_edge: Option<FrontLineEdge>,
    proposal_ready: bool,
    replace_reference_on_next_stroke: bool,
    selected_order: Option<FrontLineOrderId>,
    revision: u64,
}

impl FrontLineToolState {
    pub(crate) const fn is_editing(&self) -> bool {
        matches!(self.mode, ToolMode::Edit(_))
    }
    pub(crate) const fn blocks_map_orders(&self) -> bool {
        !matches!(self.mode, ToolMode::Idle)
    }

    pub(crate) const fn selected_order(&self) -> Option<FrontLineOrderId> {
        self.selected_order
    }

    pub(crate) const fn proposal_ready(&self) -> bool {
        self.proposal_ready
    }

    pub(crate) fn select_order(&mut self, order_id: Option<FrontLineOrderId>) {
        if self.selected_order != order_id {
            self.selected_order = order_id;
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) fn cancel(&mut self) {
        self.mode = ToolMode::Idle;
        self.commanding_formation = None;
        self.faction = None;
        self.preview.clear();
        self.invalid_edge = None;
        self.proposal_ready = false;
        self.replace_reference_on_next_stroke = false;
        self.revision = self.revision.saturating_add(1);
    }

    pub(crate) fn begin_create(
        &mut self,
        state: &ech_sim::GameState,
        formation: FormationId,
    ) -> bool {
        let Some(record) = state.oob().formation(formation) else {
            return false;
        };
        if !formation_is_eligible(record) {
            return false;
        }
        if state
            .front_line_orders()
            .any(|order| order.commanding_formation() == formation)
        {
            return false;
        }
        self.mode = ToolMode::Create;
        self.commanding_formation = Some(formation);
        self.faction = Some(record.faction());
        self.preview.clear();
        self.invalid_edge = None;
        self.proposal_ready = false;
        self.replace_reference_on_next_stroke = false;
        self.revision = self.revision.saturating_add(1);
        true
    }

    pub(crate) fn begin_edit(&mut self, state: &ech_sim::GameState) -> bool {
        let Some(order_id) = self.selected_order else {
            return false;
        };
        let Some(order) = state.front_line_order(order_id) else {
            return false;
        };
        self.mode = ToolMode::Edit(order_id);
        self.commanding_formation = Some(order.commanding_formation());
        self.faction = Some(order.owning_faction());
        self.preview = order.reference_edges().to_vec();
        self.invalid_edge = None;
        self.proposal_ready = ech_sim::validate_front_line_edges(
            state,
            order.owning_faction(),
            order.reference_edges(),
        )
        .is_ok();
        self.replace_reference_on_next_stroke = true;
        self.revision = self.revision.saturating_add(1);
        true
    }

    fn prepare_boundary_stroke(&mut self) {
        if self.replace_reference_on_next_stroke {
            self.preview.clear();
            self.invalid_edge = None;
            self.proposal_ready = false;
            self.replace_reference_on_next_stroke = false;
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) fn confirm(&mut self, queue: &mut CommandQueue) -> bool {
        if !self.proposal_ready {
            return false;
        }
        confirm_front_line(self, queue);
        true
    }

    pub(crate) fn delete_selected(
        &mut self,
        state: &ech_sim::GameState,
        queue: &mut CommandQueue,
    ) -> bool {
        let Some(order_id) = self.selected_order else {
            return false;
        };
        let Some(order) = state.front_line_order(order_id) else {
            return false;
        };
        queue.push(GameCommand::DeleteFrontLineOrder {
            issuing_faction: order.owning_faction(),
            order_id,
        });
        self.select_order(None);
        true
    }

    #[cfg(test)]
    pub(crate) fn activate_for_test(&mut self, formation: FormationId, faction: FactionId) {
        self.mode = ToolMode::Create;
        self.commanding_formation = Some(formation);
        self.faction = Some(faction);
    }
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct FrontLinePointerCapture {
    active: bool,
}

impl FrontLinePointerCapture {
    pub(crate) const fn blocks_map_pointer(self) -> bool {
        self.active
    }
}

#[derive(Default, Resource)]
struct FrontLineStrokeBoundaryCache {
    faction: Option<FactionId>,
    control_revision: u64,
    incident: BTreeMap<BoundaryEndpoint, Vec<FrontLineEdge>>,
}

impl FrontLineStrokeBoundaryCache {
    fn incident_edges(
        &mut self,
        state: &ech_sim::GameState,
        faction: FactionId,
    ) -> &BTreeMap<BoundaryEndpoint, Vec<FrontLineEdge>> {
        if self.faction != Some(faction) || self.control_revision != state.control_revision() {
            self.faction = Some(faction);
            self.control_revision = state.control_revision();
            self.incident = boundary_incidence(state, faction);
        }
        &self.incident
    }
}

#[derive(Clone, Copy, Component, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum LayerKind {
    SideAOwnership,
    SideBOwnership,
    CoverageBlue,
    CoverageGreen,
    CoverageYellow,
    CoverageOrange,
    CoverageRed,
    SelectedOutline,
    AssignedAligned,
    AssignedMoving,
    AssignedUnavailable,
    UnresolvedWarning,
    SelectedUnresolvedWarning,
    Preview,
    InvalidPreview,
}

#[derive(Default, Resource)]
struct FrontLineLayers(BTreeMap<LayerKind, ManagedMeshLayer>);

#[derive(Resource)]
struct FrontLineMaterials(BTreeMap<LayerKind, Handle<StandardMaterial>>);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct LineRenderStamp {
    order_revision: u64,
    control_revision: u64,
    selected: Option<FrontLineOrderId>,
    preview_revision: u64,
    deployment_revisions: Vec<(FrontLineOrderId, u64)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct AssignedUnitMarkerStamp {
    unit_id: ech_sim::UnitId,
    position: MicroHexCoord,
    target: Option<MicroHexCoord>,
    status: FrontLineUnitDeploymentStatus,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct MarkerRenderStamp {
    selected: Option<FrontLineOrderId>,
    deployment_revision: Option<u64>,
    units: Vec<AssignedUnitMarkerStamp>,
}

#[derive(Default, Resource)]
struct FrontLineRenderCache {
    line_stamp: Option<LineRenderStamp>,
    marker_stamp: Option<MarkerRenderStamp>,
    coverage_levels: BTreeMap<FrontLineOrderId, Option<FrontLineCoverageLevel>>,
    coverage_order_by_unit: BTreeMap<ech_sim::UnitId, FrontLineOrderId>,
    selected_unit_ids: Vec<ech_sim::UnitId>,
    line_rebuild_count: u64,
    marker_rebuild_count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EffectiveFrontLineStamp {
    order_revision: Option<u64>,
    control_revision: u64,
}

#[derive(Clone, Debug)]
struct CachedEffectiveFrontLine {
    stamp: EffectiveFrontLineStamp,
    result: EffectiveFrontLineResult,
}

/// Client-local derived-geometry cache. Its key deliberately excludes unit and
/// general application structure revisions, so unrelated movement never
/// reprojects a sector.
#[derive(Default, Resource)]
pub(crate) struct EffectiveFrontLineCache {
    entries: BTreeMap<FrontLineOrderId, CachedEffectiveFrontLine>,
    recomputation_count: u64,
}

impl EffectiveFrontLineCache {
    pub(crate) fn result(
        &mut self,
        state: &ech_sim::GameState,
        order_id: FrontLineOrderId,
    ) -> EffectiveFrontLineResult {
        let stamp = EffectiveFrontLineStamp {
            order_revision: state
                .front_line_order(order_id)
                .map(|order| order.revision()),
            control_revision: state.control_revision(),
        };
        if let Some(cached) = self.entries.get(&order_id)
            && cached.stamp == stamp
        {
            return cached.result.clone();
        }
        let result = state.effective_front_line(order_id);
        self.entries.insert(
            order_id,
            CachedEffectiveFrontLine {
                stamp,
                result: result.clone(),
            },
        );
        self.recomputation_count = self.recomputation_count.saturating_add(1);
        result
    }

    #[cfg(test)]
    pub(crate) const fn recomputation_count(&self) -> u64 {
        self.recomputation_count
    }
}

pub(crate) const fn coverage_level_label(level: FrontLineCoverageLevel) -> &'static str {
    match level {
        FrontLineCoverageLevel::Blue => "Blue - multiple usable battalions per frontage hex",
        FrontLineCoverageLevel::Green => "Green - at least one usable battalion per frontage hex",
        FrontLineCoverageLevel::Yellow => "Yellow - nearly one usable battalion per frontage hex",
        FrontLineCoverageLevel::Orange => "Orange - roughly half a battalion per frontage hex",
        FrontLineCoverageLevel::Red => "Red - very low frontage coverage",
    }
}

pub(crate) const fn deployment_unit_status_label(
    status: FrontLineUnitDeploymentStatus,
) -> &'static str {
    match status {
        FrontLineUnitDeploymentStatus::Aligned => "Aligned",
        FrontLineUnitDeploymentStatus::Moving => "Moving",
        FrontLineUnitDeploymentStatus::Engaged => "Engaged",
        FrontLineUnitDeploymentStatus::Routed => "Routed",
        FrontLineUnitDeploymentStatus::NoCapacity => "No capacity",
        FrontLineUnitDeploymentStatus::Waiting => "Waiting",
        FrontLineUnitDeploymentStatus::Unavailable => "Unavailable",
    }
}

pub(crate) fn unresolved_reason_text(reason: EffectiveFrontLineUnresolvedReason) -> String {
    match reason {
        EffectiveFrontLineUnresolvedReason::OrderNotFound => "order not found".to_owned(),
        EffectiveFrontLineUnresolvedReason::OwningFormationInvalid(rejection) => {
            format!("owning formation is invalid ({rejection:?})")
        }
        EffectiveFrontLineUnresolvedReason::UnsupportedProjectionPolicy(version) => {
            format!(
                "projection policy version {} is unsupported",
                version.value()
            )
        }
        EffectiveFrontLineUnresolvedReason::UnsupportedDeploymentPolicy(version) => {
            format!(
                "deployment policy version {} is unsupported",
                version.value()
            )
        }
        EffectiveFrontLineUnresolvedReason::InvalidProjectionPolicy(error) => {
            format!("projection policy is invalid ({error:?})")
        }
        EffectiveFrontLineUnresolvedReason::InvalidReferenceTopology => {
            "reference geometry has invalid exact topology".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::NonManifoldCurrentBoundary => {
            "current territorial boundary is non-manifold".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearStartAnchor => {
            "no current boundary lies near the start anchor".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearEndAnchor => {
            "no current boundary lies near the end anchor".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::StartAnchorDisplacementExceeded {
            nearest,
            maximum,
        } => {
            format!(
                "start-anchor displacement {} exceeds limit {}",
                nearest.value(),
                maximum.value()
            )
        }
        EffectiveFrontLineUnresolvedReason::EndAnchorDisplacementExceeded { nearest, maximum } => {
            format!(
                "end-anchor displacement {} exceeds limit {}",
                nearest.value(),
                maximum.value()
            )
        }
        EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath => {
            "no connected current-boundary path joins the anchors".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::DeviationExceeded { minimum, maximum } => format!(
            "minimum reference deviation {} exceeds limit {}",
            minimum.value(),
            maximum.value()
        ),
        EffectiveFrontLineUnresolvedReason::ImplausibleEffectiveLength { shortest, maximum } => {
            format!("shortest effective length {shortest} exceeds limit {maximum}")
        }
    }
}

fn setup_front_line_materials(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let colours = [
        (LayerKind::SideAOwnership, Color::srgb(0.035, 0.12, 0.28)),
        (LayerKind::SideBOwnership, Color::srgb(0.30, 0.045, 0.035)),
        (LayerKind::CoverageBlue, Color::srgb(0.10, 0.52, 1.0)),
        (LayerKind::CoverageGreen, Color::srgb(0.10, 0.78, 0.30)),
        (LayerKind::CoverageYellow, Color::srgb(1.0, 0.78, 0.08)),
        (LayerKind::CoverageOrange, Color::srgb(1.0, 0.36, 0.035)),
        (LayerKind::CoverageRed, Color::srgb(0.88, 0.045, 0.045)),
        (LayerKind::SelectedOutline, Color::srgb(1.0, 0.90, 0.16)),
        (LayerKind::AssignedAligned, Color::srgb(0.76, 1.0, 0.82)),
        (LayerKind::AssignedMoving, Color::srgb(1.0, 0.70, 0.10)),
        (LayerKind::AssignedUnavailable, Color::srgb(1.0, 0.10, 0.10)),
        (LayerKind::UnresolvedWarning, Color::srgb(0.92, 0.12, 0.72)),
        (
            LayerKind::SelectedUnresolvedWarning,
            Color::srgb(1.0, 0.82, 0.12),
        ),
        (LayerKind::Preview, Color::srgb(0.25, 1.0, 0.55)),
        (LayerKind::InvalidPreview, Color::srgb(1.0, 0.05, 0.75)),
    ];
    commands.insert_resource(FrontLineMaterials(
        colours
            .into_iter()
            .map(|(kind, colour)| {
                (
                    kind,
                    materials.add(StandardMaterial {
                        base_color: colour,
                        unlit: true,
                        cull_mode: None,
                        ..default()
                    }),
                )
            })
            .collect(),
    ));
}

#[allow(clippy::too_many_arguments)]
fn handle_front_line_keyboard(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tool: ResMut<FrontLineToolState>,
    mut queue: ResMut<CommandQueue>,
    mut toolbar: ResMut<crate::toolbar::ToolbarState>,
    mut map_tool: ResMut<crate::toolbar::ActiveMapTool>,
) {
    if keyboard.just_pressed(KeyCode::Escape) && tool.blocks_map_orders() {
        tool.cancel();
        toolbar.activate(if tool.selected_order().is_some() {
            crate::toolbar::ToolbarContext::FrontLineSelection
        } else {
            crate::toolbar::ToolbarContext::FormationSelection
        });
        *map_tool = crate::toolbar::ActiveMapTool::None;
        return;
    }
    if keyboard.just_pressed(KeyCode::Enter) && tool.proposal_ready {
        confirm_front_line(&mut tool, &mut queue);
        *map_tool = crate::toolbar::ActiveMapTool::None;
    }
}

pub(crate) fn formation_is_eligible(record: &ech_sim::FormationRecord) -> bool {
    record.is_active()
        && record.capabilities().is_independently_commandable()
        && (record.hq_unit().is_some() || record.command_host().is_some())
}

fn confirm_front_line(tool: &mut FrontLineToolState, queue: &mut CommandQueue) {
    let (Some(faction), Some(formation)) = (tool.faction, tool.commanding_formation) else {
        return;
    };
    let command = match tool.mode {
        ToolMode::Create => GameCommand::CreateFrontLineOrder {
            issuing_faction: faction,
            commanding_formation: formation,
            edges: tool.preview.clone(),
        },
        ToolMode::Edit(order_id) => GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: faction,
            order_id,
            edges: tool.preview.clone(),
        },
        ToolMode::Idle => return,
    };
    queue.push(command);
    tool.cancel();
}

#[allow(clippy::too_many_arguments)]
fn handle_front_line_map_input(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    panel: Res<OobPanelState>,
    toolbar_capture: Option<Res<crate::toolbar::ToolbarPointerCapture>>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut projections: ResMut<EffectiveFrontLineCache>,
    mut stroke_boundary: ResMut<FrontLineStrokeBoundaryCache>,
    mut tool: ResMut<FrontLineToolState>,
    mut capture: ResMut<FrontLinePointerCapture>,
    mut toolbar: ResMut<crate::toolbar::ToolbarState>,
    mut map_tool: ResMut<crate::toolbar::ActiveMapTool>,
    mut combat: ResMut<crate::combat::CombatPanelState>,
    mut formations: ResMut<crate::operational_ui::FormationSelection>,
) {
    capture.active = tool.blocks_map_orders();
    let Some(window) = windows.single().ok() else {
        return;
    };
    let cursor = window.cursor_position();
    if cursor_over_operational_ui(
        cursor,
        window.width(),
        window.height(),
        &panel,
        ui_scale.as_deref().map_or(1.0, |scale| scale.0),
    ) || toolbar_capture
        .as_deref()
        .is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
    {
        return;
    }
    if matches!(tool.mode, ToolMode::Idle) {
        if mouse.just_pressed(MouseButton::Left)
            && let (Some(cursor), Ok((camera, camera_transform))) = (cursor, cameras.single())
            && let Some(order_id) = front_line_at_cursor(
                simulation.state(),
                &mut projections,
                camera,
                camera_transform,
                cursor,
                12.0,
            )
        {
            select_front_line_order(
                order_id,
                &mut tool,
                &mut combat,
                &mut formations,
                &mut map_tool,
                &mut toolbar,
            );
            capture.active = true;
        }
        return;
    }
    if (mouse.just_pressed(MouseButton::Left) || mouse.pressed(MouseButton::Left))
        && let (Some(cursor), Some(coordinate), Some(faction)) =
            (cursor, selection.hovered(), tool.faction)
        && let Ok((camera, camera_transform)) = cameras.single()
        && let Some(cursor_xz) = cursor_world_xz(
            simulation.state(),
            camera,
            camera_transform,
            cursor,
            coordinate,
        )
        && let Some(edge) =
            boundary_edge_near_point(simulation.state(), coordinate, faction, cursor_xz)
    {
        if mouse.just_pressed(MouseButton::Left) {
            tool.prepare_boundary_stroke();
        }
        if tool.preview.last() != Some(&edge)
            && let Some(candidate) = extend_front_line_stroke(
                simulation.state(),
                faction,
                &tool.preview,
                edge,
                stroke_boundary.incident_edges(simulation.state(), faction),
            )
        {
            tool.preview = candidate;
            tool.invalid_edge = None;
            tool.proposal_ready = false;
            tool.revision = tool.revision.saturating_add(1);
        } else if tool.preview.last() != Some(&edge) {
            tool.invalid_edge = Some(edge);
            tool.proposal_ready = false;
            tool.revision = tool.revision.saturating_add(1);
        }
    }
    if mouse.just_released(MouseButton::Left) && !tool.preview.is_empty() {
        tool.proposal_ready = true;
        tool.revision = tool.revision.saturating_add(1);
    }
}

fn select_front_line_order(
    order_id: FrontLineOrderId,
    tool: &mut FrontLineToolState,
    combat: &mut crate::combat::CombatPanelState,
    formations: &mut crate::operational_ui::FormationSelection,
    map_tool: &mut crate::toolbar::ActiveMapTool,
    toolbar: &mut crate::toolbar::ToolbarState,
) {
    tool.select_order(Some(order_id));
    combat.close();
    formations.clear();
    *map_tool = crate::toolbar::ActiveMapTool::None;
    toolbar.activate(crate::toolbar::ToolbarContext::FrontLineSelection);
}

#[cfg(test)]
fn boundary_edge_at(
    state: &ech_sim::GameState,
    coordinate: MicroHexCoord,
    faction: FactionId,
) -> Option<FrontLineEdge> {
    boundary_edges_at(state, coordinate, faction)
        .into_iter()
        .next()
}

fn boundary_edges_at(
    state: &ech_sim::GameState,
    coordinate: MicroHexCoord,
    faction: FactionId,
) -> Vec<FrontLineEdge> {
    let mut edges = Vec::new();
    let Some(neighbours) = coordinate.checked_neighbours() else {
        return edges;
    };
    if state.control_at(coordinate) == Some(TerritorialControl::Controlled(faction)) {
        for (index, opposing) in neighbours.into_iter().enumerate() {
            if state.control_at(opposing).is_some()
                && state.control_at(opposing) != Some(TerritorialControl::Controlled(faction))
            {
                edges.push(FrontLineEdge::new(
                    coordinate,
                    opposing,
                    HexDirection::ALL[index],
                ));
            }
        }
    } else {
        for (index, friendly) in neighbours.into_iter().enumerate() {
            if state.control_at(friendly) == Some(TerritorialControl::Controlled(faction)) {
                let reverse = (index + 3) % 6;
                edges.push(FrontLineEdge::new(
                    friendly,
                    coordinate,
                    HexDirection::ALL[reverse],
                ));
            }
        }
    }
    edges.sort_unstable();
    edges.dedup();
    edges
}

fn cursor_world_xz(
    state: &ech_sim::GameState,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cursor: Vec2,
    coordinate: MicroHexCoord,
) -> Option<Vec2> {
    let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
    let direction = *ray.direction;
    if direction.y.abs() <= f32::EPSILON {
        return None;
    }
    let height = elevation_to_world_height(state.map().get(coordinate)?.elevation());
    let distance = (height - ray.origin.y) / direction.y;
    if !distance.is_finite() || distance < 0.0 {
        return None;
    }
    let point = ray.origin + direction * distance;
    Some(Vec2::new(point.x, point.z))
}

fn boundary_edge_near_point(
    state: &ech_sim::GameState,
    coordinate: MicroHexCoord,
    faction: FactionId,
    point: Vec2,
) -> Option<FrontLineEdge> {
    boundary_edges_at(state, coordinate, faction)
        .into_iter()
        .filter_map(|edge| {
            let segment = front_line_world_edge(state, edge, 0.0)?;
            Some((
                point_segment_distance(point, segment.start, segment.end),
                edge,
            ))
        })
        .min_by(
            |(first_distance, first_edge), (second_distance, second_edge)| {
                first_distance
                    .total_cmp(second_distance)
                    .then_with(|| first_edge.cmp(second_edge))
            },
        )
        .map(|(_, edge)| edge)
}

/// Extends a pointer stroke through every exact territorial-boundary edge
/// between its current end and the newly sampled edge. This makes drawing
/// independent of frame rate and hovered-hex ambiguity.
fn extend_front_line_stroke(
    state: &ech_sim::GameState,
    faction: FactionId,
    current: &[FrontLineEdge],
    target: FrontLineEdge,
    incident: &BTreeMap<BoundaryEndpoint, Vec<FrontLineEdge>>,
) -> Option<Vec<FrontLineEdge>> {
    if current.is_empty() {
        return ech_sim::validate_front_line_edges(state, faction, &[target])
            .is_ok()
            .then_some(vec![target]);
    }
    if let Some(index) = current.iter().position(|edge| *edge == target) {
        return Some(current[..=index].to_vec());
    }

    let start = *current.last()?;
    let blocked = current
        .iter()
        .copied()
        .take(current.len().saturating_sub(1))
        .collect::<BTreeSet<_>>();

    let mut queue = VecDeque::from([start]);
    let mut visited = BTreeSet::from([start]);
    let mut predecessors = BTreeMap::<FrontLineEdge, FrontLineEdge>::new();
    while let Some(edge) = queue.pop_front() {
        if edge == target {
            break;
        }
        let physical = edge.physical_edge()?;
        for endpoint in physical.endpoints() {
            let Some(neighbours) = incident.get(&endpoint) else {
                continue;
            };
            for neighbour in neighbours.iter().copied() {
                if blocked.contains(&neighbour) || !visited.insert(neighbour) {
                    continue;
                }
                predecessors.insert(neighbour, edge);
                queue.push_back(neighbour);
            }
        }
    }
    if !visited.contains(&target) {
        return None;
    }

    let mut extension = vec![target];
    let mut edge = target;
    while edge != start {
        edge = *predecessors.get(&edge)?;
        extension.push(edge);
    }
    extension.reverse();
    let mut candidate = current.to_vec();
    candidate.extend(extension.into_iter().skip(1));
    ech_sim::validate_front_line_edges(state, faction, &candidate)
        .is_ok()
        .then_some(candidate)
}

fn boundary_incidence(
    state: &ech_sim::GameState,
    faction: FactionId,
) -> BTreeMap<BoundaryEndpoint, Vec<FrontLineEdge>> {
    let boundary = state.territorial_boundary(faction);
    let mut incident = BTreeMap::<BoundaryEndpoint, Vec<FrontLineEdge>>::new();
    for edge in boundary.edges().iter().copied() {
        if let Some(physical) = edge.physical_edge() {
            for endpoint in physical.endpoints() {
                incident.entry(endpoint).or_default().push(edge);
            }
        }
    }
    for edges in incident.values_mut() {
        edges.sort_unstable();
        edges.dedup();
    }
    incident
}

#[allow(clippy::too_many_arguments)]
fn update_front_line_rendering(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    invalidations: Res<PresentationInvalidations>,
    tool: Res<FrontLineToolState>,
    materials: Res<FrontLineMaterials>,
    mut projections: ResMut<EffectiveFrontLineCache>,
    mut cache: ResMut<FrontLineRenderCache>,
    mut layers: ResMut<FrontLineLayers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility), With<LayerKind>>,
) {
    let deployment_revisions = simulation
        .state()
        .front_line_orders()
        .filter(|order| order.is_active())
        .map(|order| (order.id(), order.deployment().revision()))
        .collect::<Vec<_>>();
    let line_stamp = LineRenderStamp {
        order_revision: simulation.state().front_line_revision(),
        control_revision: simulation.state().control_revision(),
        selected: tool.selected_order,
        preview_revision: tool.revision,
        deployment_revisions,
    };
    let coverage_inputs_changed = cache.line_stamp.as_ref().is_none_or(|previous| {
        previous.order_revision != line_stamp.order_revision
            || previous.control_revision != line_stamp.control_revision
            || previous.deployment_revisions != line_stamp.deployment_revisions
    });
    let line_geometry_inputs_changed = cache.line_stamp.as_ref().is_none_or(|previous| {
        previous.order_revision != line_stamp.order_revision
            || previous.control_revision != line_stamp.control_revision
            || previous.selected != line_stamp.selected
            || previous.preview_revision != line_stamp.preview_revision
    });
    let mut coverage_changed = false;
    if coverage_inputs_changed {
        let mut next_levels = BTreeMap::new();
        let mut next_order_by_unit = BTreeMap::new();
        for order in simulation
            .state()
            .front_line_orders()
            .filter(|order| order.is_active())
        {
            next_levels.insert(
                order.id(),
                simulation
                    .state()
                    .front_line_coverage(order.id())
                    .and_then(|coverage| coverage.level()),
            );
            for &unit_id in order.deployment().unit_ids() {
                next_order_by_unit.insert(unit_id, order.id());
            }
        }
        coverage_changed = cache.coverage_levels != next_levels;
        cache.coverage_levels = next_levels;
        cache.coverage_order_by_unit = next_order_by_unit;
    } else {
        let affected_orders = invalidations
            .changed_units()
            .iter()
            .filter_map(|unit_id| cache.coverage_order_by_unit.get(unit_id).copied())
            .collect::<std::collections::BTreeSet<_>>();
        for order_id in affected_orders {
            let next = simulation
                .state()
                .front_line_coverage(order_id)
                .and_then(|coverage| coverage.level());
            if cache.coverage_levels.get(&order_id).copied().flatten() != next {
                cache.coverage_levels.insert(order_id, next);
                coverage_changed = true;
            }
        }
    }
    if line_geometry_inputs_changed || coverage_changed {
        let mut grouped = BTreeMap::<LayerKind, Vec<FrontLineEdge>>::new();
        let mut warnings = BTreeMap::<LayerKind, Vec<FrontLineEdge>>::new();
        for order in simulation
            .state()
            .front_line_orders()
            .filter(|order| order.is_active())
        {
            match projections.result(simulation.state(), order.id()) {
                EffectiveFrontLineResult::Resolved { edges, .. } => {
                    let ownership = if order.owning_faction() == FactionId::SideA {
                        LayerKind::SideAOwnership
                    } else {
                        LayerKind::SideBOwnership
                    };
                    grouped
                        .entry(ownership)
                        .or_default()
                        .extend(edges.iter().copied());
                    let coverage = cache
                        .coverage_levels
                        .get(&order.id())
                        .copied()
                        .flatten()
                        .unwrap_or(FrontLineCoverageLevel::Red);
                    grouped
                        .entry(coverage_layer(coverage))
                        .or_default()
                        .extend(edges.iter().copied());
                    if tool.selected_order == Some(order.id()) {
                        grouped
                            .entry(LayerKind::SelectedOutline)
                            .or_default()
                            .extend(edges);
                    }
                }
                EffectiveFrontLineResult::Unresolved { .. } => {
                    let kind = if tool.selected_order == Some(order.id()) {
                        LayerKind::SelectedUnresolvedWarning
                    } else {
                        LayerKind::UnresolvedWarning
                    };
                    if let Some(reference) = order.reference_edges().first().copied() {
                        warnings.entry(kind).or_default().push(reference);
                    }
                }
            }
        }
        grouped.insert(LayerKind::Preview, tool.preview.clone());
        grouped.insert(
            LayerKind::InvalidPreview,
            tool.invalid_edge.into_iter().collect(),
        );
        for kind in [
            LayerKind::SideAOwnership,
            LayerKind::SideBOwnership,
            LayerKind::CoverageBlue,
            LayerKind::CoverageGreen,
            LayerKind::CoverageYellow,
            LayerKind::CoverageOrange,
            LayerKind::CoverageRed,
            LayerKind::SelectedOutline,
            LayerKind::UnresolvedWarning,
            LayerKind::SelectedUnresolvedWarning,
            LayerKind::Preview,
            LayerKind::InvalidPreview,
        ] {
            let edges: &[FrontLineEdge] = grouped.get(&kind).map_or(&[], Vec::as_slice);
            let geometry = match kind {
                LayerKind::SideAOwnership | LayerKind::SideBOwnership => front_line_rail_geometry(
                    simulation.state(),
                    edges,
                    OWNERSHIP_RAIL_WIDTH,
                    OWNERSHIP_RAIL_CLEARANCE,
                    false,
                ),
                LayerKind::CoverageBlue
                | LayerKind::CoverageGreen
                | LayerKind::CoverageYellow
                | LayerKind::CoverageOrange
                | LayerKind::CoverageRed => front_line_rail_geometry(
                    simulation.state(),
                    edges,
                    COVERAGE_RAIL_WIDTH,
                    COVERAGE_RAIL_CLEARANCE,
                    true,
                ),
                LayerKind::SelectedOutline => front_line_rail_geometry(
                    simulation.state(),
                    edges,
                    SELECTED_OUTLINE_WIDTH,
                    SELECTED_OUTLINE_CLEARANCE,
                    false,
                ),
                LayerKind::UnresolvedWarning | LayerKind::SelectedUnresolvedWarning => {
                    front_line_warning_geometry(
                        simulation.state(),
                        warnings.get(&kind).map_or(&[], Vec::as_slice),
                    )
                }
                LayerKind::Preview | LayerKind::InvalidPreview => front_line_rail_geometry(
                    simulation.state(),
                    edges,
                    PREVIEW_RAIL_WIDTH,
                    PREVIEW_CLEARANCE,
                    true,
                ),
                LayerKind::AssignedAligned
                | LayerKind::AssignedMoving
                | LayerKind::AssignedUnavailable => GeneratedGeometry::Empty,
            };
            apply_front_line_layer(
                &mut commands,
                kind,
                geometry,
                &materials,
                &mut layers,
                &mut meshes,
                &mut query,
            );
        }
        cache.line_rebuild_count = cache.line_rebuild_count.saturating_add(1);
    }
    cache.line_stamp = Some(line_stamp);

    let selected_deployment_revision = tool.selected_order.and_then(|order_id| {
        simulation
            .state()
            .front_line_order(order_id)
            .map(|order| order.deployment().revision())
    });
    let marker_identity_changed = cache.marker_stamp.as_ref().is_none_or(|stamp| {
        stamp.selected != tool.selected_order
            || stamp.deployment_revision != selected_deployment_revision
    });
    let relevant_assigned_unit_changed = invalidations
        .changed_units()
        .iter()
        .any(|unit_id| cache.selected_unit_ids.binary_search(unit_id).is_ok());
    if marker_identity_changed || relevant_assigned_unit_changed {
        let deployments = tool.selected_order.map_or_else(Vec::new, |order_id| {
            simulation.state().front_line_deployment_units(order_id)
        });
        let marker_stamp = MarkerRenderStamp {
            selected: tool.selected_order,
            deployment_revision: selected_deployment_revision,
            units: deployments
                .iter()
                .filter_map(|deployment| {
                    simulation
                        .unit(deployment.unit_id())
                        .map(|unit| AssignedUnitMarkerStamp {
                            unit_id: deployment.unit_id(),
                            position: unit.position(),
                            target: deployment.assigned_target(),
                            status: deployment.status(),
                        })
                })
                .collect(),
        };
        cache.selected_unit_ids = deployments
            .iter()
            .map(|deployment| deployment.unit_id())
            .collect();
        cache.selected_unit_ids.sort_unstable();
        let marker_geometry_changed = cache.marker_stamp.as_ref().is_none_or(|previous| {
            previous.selected != marker_stamp.selected || previous.units != marker_stamp.units
        });
        if marker_geometry_changed {
            for kind in [
                LayerKind::AssignedAligned,
                LayerKind::AssignedMoving,
                LayerKind::AssignedUnavailable,
            ] {
                apply_front_line_layer(
                    &mut commands,
                    kind,
                    assigned_unit_marker_geometry(simulation.state(), &deployments, kind),
                    &materials,
                    &mut layers,
                    &mut meshes,
                    &mut query,
                );
            }
            cache.marker_rebuild_count = cache.marker_rebuild_count.saturating_add(1);
        }
        cache.marker_stamp = Some(marker_stamp);
    }
}

const fn coverage_layer(level: FrontLineCoverageLevel) -> LayerKind {
    match level {
        FrontLineCoverageLevel::Blue => LayerKind::CoverageBlue,
        FrontLineCoverageLevel::Green => LayerKind::CoverageGreen,
        FrontLineCoverageLevel::Yellow => LayerKind::CoverageYellow,
        FrontLineCoverageLevel::Orange => LayerKind::CoverageOrange,
        FrontLineCoverageLevel::Red => LayerKind::CoverageRed,
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_front_line_layer(
    commands: &mut Commands,
    kind: LayerKind,
    geometry: GeneratedGeometry,
    materials: &FrontLineMaterials,
    layers: &mut FrontLineLayers,
    meshes: &mut Assets<Mesh>,
    query: &mut Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility), With<LayerKind>>,
) {
    let change = layers.0.entry(kind).or_default().apply(geometry, meshes);
    match change {
        ManagedMeshChange::None => {}
        ManagedMeshChange::Hide(entity) => {
            if let Ok((_, mut visibility)) = query.get_mut(entity) {
                *visibility = Visibility::Hidden;
            }
        }
        ManagedMeshChange::Show(entity) => {
            if let Ok((mut material, mut visibility)) = query.get_mut(entity) {
                material.0 = materials.0[&kind].clone();
                *visibility = Visibility::Visible;
            }
        }
        ManagedMeshChange::Spawn(handle) => {
            let entity = commands
                .spawn((
                    Name::new(format!("Front line {kind:?}")),
                    Mesh3d(handle),
                    MeshMaterial3d(materials.0[&kind].clone()),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    kind,
                ))
                .id();
            if let Some(layer) = layers.0.get_mut(&kind) {
                layer.set_entity(entity);
            }
        }
    }
}

fn front_line_at_cursor(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cursor: Vec2,
    threshold: f32,
) -> Option<FrontLineOrderId> {
    let mut candidates = Vec::new();
    for order in state.front_line_orders() {
        for (start, end) in front_line_hit_world_segments(state, projections, order) {
            let Ok(start) = camera.world_to_viewport(camera_transform, start) else {
                continue;
            };
            let Ok(end) = camera.world_to_viewport(camera_transform, end) else {
                continue;
            };
            let distance = point_segment_distance(cursor, start, end);
            if distance > threshold {
                continue;
            }
            candidates.push((distance, order.id()));
        }
    }
    nearest_line(candidates)
}

fn front_line_hit_world_segments(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    order: &ech_sim::FrontLineOrder,
) -> Vec<(Vec3, Vec3)> {
    match projections.result(state, order.id()) {
        EffectiveFrontLineResult::Resolved { edges, .. } => edges
            .into_iter()
            .filter_map(|edge| front_line_world_segment(state, edge))
            .collect(),
        EffectiveFrontLineResult::Unresolved { .. } => order
            .reference_edges()
            .first()
            .and_then(|edge| front_line_warning_world_segments(state, *edge))
            .into_iter()
            .flatten()
            .collect(),
    }
}

fn nearest_line(
    candidates: impl IntoIterator<Item = (f32, FrontLineOrderId)>,
) -> Option<FrontLineOrderId> {
    candidates
        .into_iter()
        .filter(|(distance, _)| distance.is_finite())
        .fold(None, |nearest, candidate| match nearest {
            None => Some(candidate),
            Some(best)
                if candidate.0 < best.0 || (candidate.0 == best.0 && candidate.1 < best.1) =>
            {
                Some(candidate)
            }
            Some(best) => Some(best),
        })
        .map(|(_, id)| id)
}

fn front_line_world_segment(
    state: &ech_sim::GameState,
    edge: FrontLineEdge,
) -> Option<(Vec3, Vec3)> {
    let segment = front_line_world_edge(state, edge, COVERAGE_RAIL_CLEARANCE)?;
    Some((
        Vec3::new(segment.start.x, segment.height, segment.start.y),
        Vec3::new(segment.end.x, segment.height, segment.end.y),
    ))
}

#[derive(Clone, Copy, Debug)]
struct FrontLineWorldEdge {
    start: Vec2,
    end: Vec2,
    friendly_direction: Vec2,
    height: f32,
}

fn front_line_world_edge(
    state: &ech_sim::GameState,
    edge: FrontLineEdge,
    clearance: f32,
) -> Option<FrontLineWorldEdge> {
    let friendly_tile = state.map().get(edge.friendly())?;
    let opposing_tile = state.map().get(edge.opposing())?;
    let friendly = micro_hex_center_xz(edge.friendly());
    let opposing = micro_hex_center_xz(edge.opposing());
    let across = (opposing - friendly).normalize_or_zero();
    if across == Vec2::ZERO {
        return None;
    }
    let [first, second] = edge.physical_edge()?.endpoints();
    let friendly_offset = -across * FRIENDLY_SIDE_OFFSET;
    let start = boundary_endpoint_xz(first) + friendly_offset;
    let end = boundary_endpoint_xz(second) + friendly_offset;
    let height = elevation_to_world_height(friendly_tile.elevation())
        .max(elevation_to_world_height(opposing_tile.elevation()))
        + clearance;
    Some(FrontLineWorldEdge {
        start,
        end,
        friendly_direction: -across,
        height,
    })
}

fn boundary_endpoint_xz(endpoint: ech_sim::BoundaryEndpoint) -> Vec2 {
    Vec2::new(
        endpoint.u() as f32 * 0.5,
        endpoint.v() as f32 * SQRT_3 * 0.5,
    )
}

fn point_segment_distance(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let segment = end - start;
    let length_squared = segment.length_squared();
    if length_squared <= f32::EPSILON {
        return point.distance(start);
    }
    let t = ((point - start).dot(segment) / length_squared).clamp(0.0, 1.0);
    point.distance(start + segment * t)
}

fn front_line_rail_geometry(
    state: &ech_sim::GameState,
    edges: &[FrontLineEdge],
    width: f32,
    clearance: f32,
    include_teeth: bool,
) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for edge in edges {
        let Some(segment) = front_line_world_edge(state, *edge, clearance) else {
            continue;
        };
        append_round_segment(segment.start, segment.end, segment.height, width, &mut data);
        if include_teeth {
            append_front_line_teeth(segment, width, &mut data);
        }
    }
    GeneratedGeometry::from_mesh_data(data)
}

fn append_front_line_teeth(segment: FrontLineWorldEdge, rail_width: f32, data: &mut MeshData) {
    let tangent = (segment.end - segment.start).normalize_or_zero();
    if tangent == Vec2::ZERO {
        return;
    }
    for fraction in [0.32, 0.68] {
        let centre = segment.start.lerp(segment.end, fraction);
        let base = centre + segment.friendly_direction * rail_width * 0.38;
        let half = tangent * TOOTH_WIDTH * 0.5;
        let tip = centre + segment.friendly_direction * TOOTH_LENGTH;
        append_triangle(base - half, base + half, tip, segment.height + 0.003, data);
    }
}

fn assigned_unit_marker_geometry(
    state: &ech_sim::GameState,
    deployments: &[FrontLineUnitDeployment],
    kind: LayerKind,
) -> GeneratedGeometry {
    let mut ids_by_coordinate = BTreeMap::<MicroHexCoord, Vec<ech_sim::UnitId>>::new();
    for deployment in deployments {
        if let Some(unit) = state.unit(deployment.unit_id())
            && unit.is_on_map()
        {
            ids_by_coordinate
                .entry(unit.position())
                .or_default()
                .push(unit.id());
        }
    }
    for ids in ids_by_coordinate.values_mut() {
        ids.sort_unstable();
    }

    let mut data = MeshData::default();
    for deployment in deployments {
        if assignment_marker_layer(deployment.status()) != kind {
            continue;
        }
        let Some(unit) = state.unit(deployment.unit_id()) else {
            continue;
        };
        let Some(position) = crate::units::unit_world_position(unit, state) else {
            continue;
        };
        let rank = ids_by_coordinate
            .get(&unit.position())
            .and_then(|ids| ids.binary_search(&unit.id()).ok())
            .unwrap_or_default();
        let radius = ASSIGNED_MARKER_RADIUS + rank as f32 * 0.055;
        let centre = Vec2::new(position.x, position.z);
        let height = position.y + ASSIGNED_MARKER_CLEARANCE + rank as f32 * 0.002;
        let north = centre + Vec2::new(0.0, -radius);
        let east = centre + Vec2::new(radius, 0.0);
        let south = centre + Vec2::new(0.0, radius);
        let west = centre + Vec2::new(-radius, 0.0);
        for (start, end) in [(north, east), (east, south), (south, west), (west, north)] {
            append_segment(start, end, height, ASSIGNED_MARKER_WIDTH, &mut data);
        }
    }
    GeneratedGeometry::from_mesh_data(data)
}

const fn assignment_marker_layer(status: FrontLineUnitDeploymentStatus) -> LayerKind {
    match status {
        FrontLineUnitDeploymentStatus::Aligned | FrontLineUnitDeploymentStatus::Engaged => {
            LayerKind::AssignedAligned
        }
        FrontLineUnitDeploymentStatus::Moving
        | FrontLineUnitDeploymentStatus::NoCapacity
        | FrontLineUnitDeploymentStatus::Waiting => LayerKind::AssignedMoving,
        FrontLineUnitDeploymentStatus::Routed | FrontLineUnitDeploymentStatus::Unavailable => {
            LayerKind::AssignedUnavailable
        }
    }
}

fn front_line_warning_world_segments(
    state: &ech_sim::GameState,
    reference: FrontLineEdge,
) -> Option<[(Vec3, Vec3); 2]> {
    let (start, end) = front_line_world_segment(state, reference)?;
    let along = (end - start).normalize_or_zero();
    if along == Vec3::ZERO {
        return None;
    }
    let across = Vec3::new(-along.z, 0.0, along.x);
    let centre = (start + end) * 0.5 + Vec3::Y * 0.01;
    let radius = 0.19;
    Some([
        (
            centre - along * radius - across * radius,
            centre + along * radius + across * radius,
        ),
        (
            centre - along * radius + across * radius,
            centre + along * radius - across * radius,
        ),
    ])
}

fn front_line_warning_geometry(
    state: &ech_sim::GameState,
    references: &[FrontLineEdge],
) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for reference in references {
        let Some(segments) = front_line_warning_world_segments(state, *reference) else {
            continue;
        };
        for (start, end) in segments {
            append_segment(
                Vec2::new(start.x, start.z),
                Vec2::new(end.x, end.z),
                start.y.max(end.y),
                WARNING_LINE_WIDTH,
                &mut data,
            );
        }
    }
    GeneratedGeometry::from_mesh_data(data)
}

fn append_segment(start: Vec2, end: Vec2, height: f32, width: f32, data: &mut MeshData) {
    let direction = (end - start).normalize_or_zero();
    if direction == Vec2::ZERO {
        return;
    }
    let side = Vec2::new(-direction.y, direction.x) * width * 0.5;
    let Ok(base) = u32::try_from(data.positions.len()) else {
        return;
    };
    for point in [start - side, start + side, end + side, end - side] {
        data.positions.push([point.x, height, point.y]);
    }
    data.normals.extend([[0.0, 1.0, 0.0]; 4]);
    data.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn append_round_segment(start: Vec2, end: Vec2, height: f32, width: f32, data: &mut MeshData) {
    append_segment(start, end, height, width, data);
    append_disc(start, height, width * 0.5, data);
    append_disc(end, height, width * 0.5, data);
}

fn append_disc(centre: Vec2, height: f32, radius: f32, data: &mut MeshData) {
    const SIDES: u32 = 8;
    let Ok(base) = u32::try_from(data.positions.len()) else {
        return;
    };
    data.positions.push([centre.x, height, centre.y]);
    data.normals.push([0.0, 1.0, 0.0]);
    for index in 0..=SIDES {
        let angle = std::f32::consts::TAU * index as f32 / SIDES as f32;
        data.positions.push([
            centre.x + angle.cos() * radius,
            height,
            centre.y + angle.sin() * radius,
        ]);
        data.normals.push([0.0, 1.0, 0.0]);
    }
    for index in 0..SIDES {
        data.indices
            .extend([base, base + 1 + index, base + 2 + index]);
    }
}

fn append_triangle(first: Vec2, second: Vec2, third: Vec2, height: f32, data: &mut MeshData) {
    let Ok(base) = u32::try_from(data.positions.len()) else {
        return;
    };
    for point in [first, second, third] {
        data.positions.push([point.x, height, point.y]);
        data.normals.push([0.0, 1.0, 0.0]);
    }
    data.indices.extend([base, base + 1, base + 2]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{build_provisional_scenario, validate_front_line_edges};

    fn state() -> ech_sim::GameState {
        build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
    }

    fn create_front_line(
        state: &mut ech_sim::GameState,
        edges: Vec<FrontLineEdge>,
    ) -> FrontLineOrderId {
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges,
        });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("valid frontline should be created");
        };
        order_id
    }

    fn captured_single_edge_fixture() -> (ech_sim::GameState, FrontLineOrderId, FrontLineEdge) {
        let initial = state();
        let boundary = initial
            .territorial_boundary(FactionId::SideA)
            .edges()
            .to_vec();
        for reference in boundary {
            let mut candidate = initial.clone();
            let order_id = create_front_line(&mut candidate, vec![reference]);
            candidate
                .set_control(
                    reference.opposing(),
                    TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
            if candidate
                .effective_front_line(order_id)
                .edges()
                .is_some_and(|edges| edges.len() > 1 && edges != [reference])
            {
                return (candidate, order_id, reference);
            }
        }
        panic!("the demonstration boundary should contain a local wrap fixture");
    }

    fn render_test_app(state: ech_sim::GameState) -> App {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(FrontLineToolState::default());
        app.insert_resource(PresentationInvalidations::default());
        app.insert_resource(FrontLineLayers::default());
        app.insert_resource(FrontLineRenderCache::default());
        app.insert_resource(EffectiveFrontLineCache::default());
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(FrontLineMaterials(
            [
                LayerKind::SideAOwnership,
                LayerKind::SideBOwnership,
                LayerKind::CoverageBlue,
                LayerKind::CoverageGreen,
                LayerKind::CoverageYellow,
                LayerKind::CoverageOrange,
                LayerKind::CoverageRed,
                LayerKind::SelectedOutline,
                LayerKind::AssignedAligned,
                LayerKind::AssignedMoving,
                LayerKind::AssignedUnavailable,
                LayerKind::UnresolvedWarning,
                LayerKind::SelectedUnresolvedWarning,
                LayerKind::Preview,
                LayerKind::InvalidPreview,
            ]
            .into_iter()
            .map(|kind| (kind, Handle::default()))
            .collect(),
        ));
        app.add_systems(Update, update_front_line_rendering);
        app
    }

    fn layer_vertex_count(app: &App, kind: LayerKind) -> Option<usize> {
        let handle = app
            .world()
            .resource::<FrontLineLayers>()
            .0
            .get(&kind)?
            .mesh()?
            .clone();
        app.world()
            .resource::<Assets<Mesh>>()
            .get(&handle)
            .map(Mesh::count_vertices)
    }

    #[test]
    fn empty_preview_produces_no_geometry() {
        assert!(matches!(
            front_line_rail_geometry(&state(), &[], PREVIEW_RAIL_WIDTH, PREVIEW_CLEARANCE, true,),
            GeneratedGeometry::Empty
        ));
    }

    #[test]
    fn boundary_preview_is_valid_and_does_not_mutate_authority() {
        let state = state();
        let before = state.front_line_revision();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        assert!(validate_front_line_edges(&state, FactionId::SideA, &[edge]).is_ok());
        assert!(matches!(
            front_line_rail_geometry(&state, &[edge], PREVIEW_RAIL_WIDTH, PREVIEW_CLEARANCE, true,),
            GeneratedGeometry::NonEmpty(_)
        ));
        assert_eq!(state.front_line_revision(), before);
    }

    #[test]
    fn pointer_stroke_fills_skipped_edges_and_extends_beyond_two_hexes() {
        let state = state();
        let boundary = state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .to_vec();
        let incident = boundary_incidence(&state, FactionId::SideA);
        let extended = boundary.iter().copied().find_map(|start| {
            boundary.iter().copied().find_map(|target| {
                let candidate = extend_front_line_stroke(
                    &state,
                    FactionId::SideA,
                    &[start],
                    target,
                    &incident,
                )?;
                (candidate.len() >= 4).then_some(candidate)
            })
        });
        let extended = extended.expect("the demonstration boundary has a four-edge sector");

        assert!(validate_front_line_edges(&state, FactionId::SideA, &extended).is_ok());
        assert!(extended.len() > 2);

        let shortened =
            extend_front_line_stroke(&state, FactionId::SideA, &extended, extended[1], &incident)
                .expect("dragging backward should shorten the same valid stroke");
        assert_eq!(shortened, extended[..=1]);
    }

    #[test]
    fn hoi_style_rail_uses_exact_physical_endpoints_and_friendly_side_teeth() {
        let state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let segment = front_line_world_edge(&state, edge, COVERAGE_RAIL_CLEARANCE).unwrap();
        let [first, second] = edge.physical_edge().unwrap().endpoints();
        let across = (micro_hex_center_xz(edge.opposing()) - micro_hex_center_xz(edge.friendly()))
            .normalize();
        assert!(
            segment
                .start
                .distance(boundary_endpoint_xz(first) - across * FRIENDLY_SIDE_OFFSET)
                < 0.000_1
        );
        assert!(
            segment
                .end
                .distance(boundary_endpoint_xz(second) - across * FRIENDLY_SIDE_OFFSET)
                < 0.000_1
        );
        assert!(((segment.end - segment.start).length() - 1.0).abs() < 0.000_1);

        let GeneratedGeometry::NonEmpty(plain) = front_line_rail_geometry(
            &state,
            &[edge],
            COVERAGE_RAIL_WIDTH,
            COVERAGE_RAIL_CLEARANCE,
            false,
        ) else {
            panic!("one valid edge should produce a rail");
        };
        let GeneratedGeometry::NonEmpty(toothed) = front_line_rail_geometry(
            &state,
            &[edge],
            COVERAGE_RAIL_WIDTH,
            COVERAGE_RAIL_CLEARANCE,
            true,
        ) else {
            panic!("one valid edge should produce a toothed rail");
        };
        assert_eq!(toothed.positions.len(), plain.positions.len() + 6);
        let (triangles, remainder) = toothed.positions[plain.positions.len()..].as_chunks::<3>();
        assert!(remainder.is_empty());
        for triangle in triangles {
            let base = Vec2::new(
                (triangle[0][0] + triangle[1][0]) * 0.5,
                (triangle[0][2] + triangle[1][2]) * 0.5,
            );
            let tip = Vec2::new(triangle[2][0], triangle[2][2]);
            assert!((tip - base).dot(segment.friendly_direction) > 0.0);
        }
    }

    #[test]
    fn every_authoritative_coverage_level_has_one_fixed_visual_layer() {
        assert_eq!(
            coverage_layer(FrontLineCoverageLevel::Blue),
            LayerKind::CoverageBlue
        );
        assert_eq!(
            coverage_layer(FrontLineCoverageLevel::Green),
            LayerKind::CoverageGreen
        );
        assert_eq!(
            coverage_layer(FrontLineCoverageLevel::Yellow),
            LayerKind::CoverageYellow
        );
        assert_eq!(
            coverage_layer(FrontLineCoverageLevel::Orange),
            LayerKind::CoverageOrange
        );
        assert_eq!(
            coverage_layer(FrontLineCoverageLevel::Red),
            LayerKind::CoverageRed
        );
    }

    #[test]
    fn confirming_queues_only_stable_authoritative_data() {
        let state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let mut tool = FrontLineToolState {
            mode: ToolMode::Create,
            commanding_formation: Some(FormationId::new(110)),
            faction: Some(FactionId::SideA),
            preview: vec![edge],
            proposal_ready: true,
            ..default()
        };
        let mut queue = CommandQueue::default();
        confirm_front_line(&mut tool, &mut queue);
        assert!(matches!(
            queue.drain().as_slice(),
            [GameCommand::CreateFrontLineOrder { commanding_formation, edges, .. }]
                if *commanding_formation == FormationId::new(110) && edges == &vec![edge]
        ));
    }

    #[test]
    fn committed_layer_is_lazy_follows_orders_and_reuses_its_handle() {
        let state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let mut app = render_test_app(state);
        app.update();
        assert!(app.world().resource::<Assets<Mesh>>().is_empty());

        let result = app
            .world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::CreateFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: FormationId::new(110),
                edges: vec![edge],
            });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("valid frontline should be created");
        };
        app.update();
        let first = app.world().resource::<FrontLineLayers>().0[&LayerKind::SideAOwnership]
            .mesh()
            .unwrap()
            .clone();
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: FactionId::SideA,
                order_id,
                edges: vec![edge],
            });
        app.update();
        let second = app.world().resource::<FrontLineLayers>().0[&LayerKind::SideAOwnership]
            .mesh()
            .unwrap();
        assert_eq!(&first, second);
    }

    #[test]
    fn selected_line_keeps_coverage_visible_and_batches_assigned_unit_markers() {
        let mut state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let order_id = create_front_line(&mut state, vec![edge]);
        let deployments = state.front_line_deployment_units(order_id);
        assert!(!deployments.is_empty());
        let expected_marker = assignment_marker_layer(deployments[0].status());
        let expected_coverage = coverage_layer(
            state
                .front_line_coverage(order_id)
                .and_then(|coverage| coverage.level())
                .unwrap(),
        );
        let mut app = render_test_app(state);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        app.update();

        assert!(layer_vertex_count(&app, LayerKind::SelectedOutline).is_some());
        assert!(layer_vertex_count(&app, LayerKind::SideAOwnership).is_some());
        assert!(layer_vertex_count(&app, expected_coverage).is_some());
        assert!(layer_vertex_count(&app, expected_marker).is_some());
        let marker_entity_count = app
            .world_mut()
            .query::<&LayerKind>()
            .iter(app.world())
            .filter(|kind| {
                matches!(
                    kind,
                    LayerKind::AssignedAligned
                        | LayerKind::AssignedMoving
                        | LayerKind::AssignedUnavailable
                )
            })
            .count();
        assert!(marker_entity_count <= 3);
        let cache = app.world().resource::<FrontLineRenderCache>();
        assert_eq!(cache.line_rebuild_count, 1);
        assert_eq!(cache.marker_rebuild_count, 1);
        assert!(cache.line_stamp.as_ref().is_some_and(|stamp| {
            stamp.deployment_revisions
                == vec![(
                    order_id,
                    app.world()
                        .resource::<SimulationResource>()
                        .state()
                        .front_line_order(order_id)
                        .unwrap()
                        .deployment()
                        .revision(),
                )]
        }));
    }

    #[test]
    fn unrelated_unit_plan_does_not_rebuild_frontline_layers_or_projection() {
        let mut state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let order_id = create_front_line(&mut state, vec![edge]);
        let mut app = render_test_app(state);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        app.update();
        let initial_line_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .line_rebuild_count;
        let initial_marker_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .marker_rebuild_count;
        let initial_projection_count = app
            .world()
            .resource::<EffectiveFrontLineCache>()
            .recomputation_count();

        let unit_id = ech_sim::UnitId::new(2001);
        let neighbours = app
            .world()
            .resource::<SimulationResource>()
            .unit(unit_id)
            .unwrap()
            .position()
            .checked_neighbours()
            .unwrap();
        let accepted = neighbours.into_iter().any(|destination| {
            matches!(
                app.world_mut()
                    .resource_mut::<SimulationResource>()
                    .apply_command(&GameCommand::ReplaceMovementPlan {
                        unit_id,
                        destination,
                    }),
                ech_sim::CommandResult::MovementPlanReplaced { .. }
            )
        });
        assert!(accepted);
        app.world_mut()
            .resource_mut::<PresentationInvalidations>()
            .mark_unit(unit_id);
        app.update();

        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            initial_line_rebuilds
        );
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .marker_rebuild_count,
            initial_marker_rebuilds
        );
        assert_eq!(
            app.world()
                .resource::<EffectiveFrontLineCache>()
                .recomputation_count(),
            initial_projection_count
        );
        assert!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .front_line_order(order_id)
                .is_some()
        );
    }

    #[test]
    fn nearest_line_selection_uses_stable_order_id_as_equal_distance_tie_breaker() {
        assert_eq!(
            nearest_line([
                (4.0, FrontLineOrderId::new(9)),
                (3.0, FrontLineOrderId::new(7)),
                (3.0, FrontLineOrderId::new(2)),
            ]),
            Some(FrontLineOrderId::new(2))
        );
    }

    #[test]
    fn explicit_frontline_selection_clears_incompatible_tools() {
        for active in [
            crate::toolbar::ActiveMapTool::Move,
            crate::toolbar::ActiveMapTool::Attack,
            crate::toolbar::ActiveMapTool::FrontLineDraw,
            crate::toolbar::ActiveMapTool::FrontLineEdit,
        ] {
            let mut tool = FrontLineToolState::default();
            let mut combat = crate::combat::CombatPanelState::default();
            let mut formations = crate::operational_ui::FormationSelection::default();
            formations.select(FormationId::new(110));
            let mut map_tool = active;
            let mut toolbar = crate::toolbar::ToolbarState::default();

            select_front_line_order(
                FrontLineOrderId::new(7),
                &mut tool,
                &mut combat,
                &mut formations,
                &mut map_tool,
                &mut toolbar,
            );

            assert_eq!(tool.selected_order(), Some(FrontLineOrderId::new(7)));
            assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
            assert!(formations.selected().is_none());
            assert_eq!(
                toolbar.context(),
                crate::toolbar::ToolbarContext::FrontLineSelection
            );
        }
    }

    #[test]
    fn opposing_orders_on_one_physical_edge_are_offset_toward_their_friendly_sides() {
        let state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let reverse = FrontLineEdge::new(
            edge.opposing(),
            edge.friendly(),
            HexDirection::ALL[(edge.direction() as usize + 3) % 6],
        );
        let first = front_line_world_segment(&state, edge).unwrap();
        let second = front_line_world_segment(&state, reverse).unwrap();
        assert_ne!((first.0 + first.1) * 0.5, (second.0 + second.1) * 0.5);
    }

    #[test]
    fn control_change_moves_effective_geometry_without_rewriting_reference_intent() {
        let (state, order_id, reference) = captured_single_edge_fixture();
        let order = state.front_line_order(order_id).unwrap();
        let effective = state.effective_front_line(order_id);

        assert_eq!(order.reference_edges(), [reference]);
        assert_ne!(effective.edges(), Some(order.reference_edges()));
        assert!(effective.edges().is_some_and(|edges| edges.len() > 1));
    }

    #[test]
    fn committed_rendering_and_hit_geometry_use_the_effective_chain() {
        let (state, order_id, reference) = captured_single_edge_fixture();
        let effective = state
            .effective_front_line(order_id)
            .edges()
            .unwrap()
            .to_vec();
        let expected_segments = effective
            .iter()
            .filter_map(|edge| front_line_world_segment(&state, *edge))
            .collect::<Vec<_>>();
        let reference_segments = vec![front_line_world_segment(&state, reference).unwrap()];
        let mut projections = EffectiveFrontLineCache::default();

        assert_eq!(
            front_line_hit_world_segments(
                &state,
                &mut projections,
                state.front_line_order(order_id).unwrap(),
            ),
            expected_segments
        );
        assert_ne!(expected_segments, reference_segments);

        let mut app = render_test_app(state);
        app.update();
        assert!(
            layer_vertex_count(&app, LayerKind::SideAOwnership)
                .is_some_and(|count| count > effective.len() * 4)
        );
        let coverage_kind = app
            .world()
            .resource::<SimulationResource>()
            .state()
            .front_line_coverage(order_id)
            .and_then(|coverage| coverage.level())
            .map(coverage_layer)
            .expect("a resolved line has one coverage colour");
        assert!(layer_vertex_count(&app, coverage_kind).is_some());
    }

    #[test]
    fn unresolved_order_shows_a_warning_without_presenting_the_reference_as_active() {
        let mut state = state();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![reference]);
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        let effective = state.effective_front_line(order_id);
        assert!(matches!(
            effective,
            EffectiveFrontLineResult::Unresolved { .. }
        ));
        assert!(matches!(
            front_line_warning_geometry(&state, &[reference]),
            GeneratedGeometry::NonEmpty(_)
        ));

        let mut app = render_test_app(state);
        app.update();
        assert_eq!(layer_vertex_count(&app, LayerKind::SideAOwnership), None);
        assert_eq!(
            layer_vertex_count(&app, LayerKind::UnresolvedWarning),
            Some(8)
        );
    }

    #[test]
    fn effective_projection_cache_keys_only_order_and_control_revisions() {
        let mut state = state();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![reference]);
        let mut projections = EffectiveFrontLineCache::default();

        let first = projections.result(&state, order_id);
        assert_eq!(projections.result(&state, order_id), first);
        assert_eq!(projections.recomputation_count(), 1);

        let destination = MicroHexCoord::new(-5, -2);
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: ech_sim::UnitId::new(1001),
                destination,
            }),
            ech_sim::CommandResult::MovementPlanReplaced { .. }
        ));
        for _ in 0..256 {
            state.advance_one_tick();
            if state
                .unit(ech_sim::UnitId::new(1001))
                .is_some_and(|unit| unit.position() == destination)
            {
                break;
            }
        }
        assert_eq!(
            state.unit(ech_sim::UnitId::new(1001)).unwrap().position(),
            destination
        );
        projections.result(&state, order_id);
        assert_eq!(projections.recomputation_count(), 1);

        state
            .set_control(
                reference.opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        projections.result(&state, order_id);
        assert_eq!(projections.recomputation_count(), 2);

        let replacement = state.territorial_boundary(FactionId::SideA).edges()[0];
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: FactionId::SideA,
                order_id,
                edges: vec![replacement],
            }),
            ech_sim::CommandResult::FrontLineOrder(
                ech_sim::FrontLineCommandResult::Replaced { .. }
            )
        ));
        projections.result(&state, order_id);
        assert_eq!(projections.recomputation_count(), 3);
    }

    #[test]
    fn coverage_and_deployment_status_labels_are_explicit() {
        assert!(coverage_level_label(FrontLineCoverageLevel::Blue).starts_with("Blue"));
        assert!(coverage_level_label(FrontLineCoverageLevel::Red).starts_with("Red"));
        assert_eq!(
            deployment_unit_status_label(FrontLineUnitDeploymentStatus::Aligned),
            "Aligned"
        );
        assert_eq!(
            deployment_unit_status_label(FrontLineUnitDeploymentStatus::Unavailable),
            "Unavailable"
        );
        assert_eq!(
            deployment_unit_status_label(FrontLineUnitDeploymentStatus::NoCapacity),
            "No capacity"
        );
    }

    #[test]
    fn edit_and_cancel_preserve_authoritative_geometry_and_delete_uses_command_boundary() {
        let mut state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("frontline should be created");
        };
        let original = state.front_line_order(order_id).unwrap().edges().to_vec();
        let mut tool = FrontLineToolState::default();
        tool.select_order(Some(order_id));
        assert!(tool.begin_edit(&state));
        tool.preview.clear();
        tool.cancel();
        assert_eq!(state.front_line_order(order_id).unwrap().edges(), original);

        tool.select_order(Some(order_id));
        let mut queue = CommandQueue::default();
        assert!(tool.delete_selected(&state, &mut queue));
        assert!(matches!(
            queue.drain().as_slice(),
            [GameCommand::DeleteFrontLineOrder { order_id: queued, .. }] if *queued == order_id
        ));
        assert!(state.front_line_order(order_id).is_some());
    }

    #[test]
    fn reference_order_remains_editable_after_capture_and_drawing_requires_eligibility() {
        let mut state = state();
        let edge = boundary_edge_at(&state, MicroHexCoord::new(0, 0), FactionId::SideA).unwrap();
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("frontline should be created");
        };
        state
            .set_control(
                edge.opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        let mut tool = FrontLineToolState::default();
        tool.select_order(Some(order_id));
        assert!(tool.begin_edit(&state));
        assert_eq!(tool.preview, [edge]);
        assert!(!tool.proposal_ready());
        tool.prepare_boundary_stroke();
        assert!(tool.preview.is_empty());
        let replacement = state.territorial_boundary(FactionId::SideA).edges()[0];
        assert!(validate_front_line_edges(&state, FactionId::SideA, &[replacement]).is_ok());
        tool.preview.push(replacement);
        tool.cancel();
        assert!(!tool.begin_create(&state, FormationId::new(10001)));
        assert!(!tool.begin_create(&state, FormationId::new(110)));
        assert!(tool.begin_create(&state, FormationId::new(102)));
    }
}
