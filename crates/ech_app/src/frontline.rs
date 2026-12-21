use crate::session::SessionAppExt;
#[cfg(test)]
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
#[cfg(test)]
use ech_sim::{HexDirection, TerritorialControl};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) mod army_sectors;
mod authoring;
pub(crate) mod contact_audit;
mod snap;
mod style;
mod trace;
pub(crate) use authoring::{DraftAction, DraftAdmission, FrontLineAuthoringMode, rejection_hint};

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    BoundaryEndpoint, EffectiveFrontLineResult, EffectiveFrontLineUnresolvedReason, FactionId,
    FormationId, FormationKind, FrontLineCoverageLevel, FrontLineEdge, FrontLineOrderId,
    FrontLineUnitDeployment, FrontLineUnitDeploymentStatus, GameCommand,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::{boundary_endpoint_xz, micro_hex_center_xz},
    oob_panel::OobPanelState,
    operational_ui::cursor_over_operational_ui,
    selection::{
        FrontLineAssignmentResolved, MapHoverResolved, MapSelection, MapToolInputResolved,
        SelectionResolved,
    },
    simulation::{CommandQueue, PresentationInvalidations, SimulationResource},
    terrain::elevation_to_world_height,
};

const SELECTED_OUTLINE_CLEARANCE: f32 = 0.154;
const OWNERSHIP_RAIL_CLEARANCE: f32 = 0.16;
const COVERAGE_RAIL_CLEARANCE: f32 = 0.168;
const CORPS_SECTOR_RAIL_CLEARANCE: f32 = 0.173;
const PREVIEW_CLEARANCE: f32 = 0.176;
const FRIENDLY_SIDE_OFFSET: f32 = 0.065;
#[cfg(test)]
const COVERAGE_RAIL_WIDTH: f32 = 0.12;
const CORPS_SECTOR_RAIL_WIDTH: f32 = 0.055;
const PREVIEW_RAIL_WIDTH: f32 = 0.11;
const WARNING_LINE_WIDTH: f32 = 0.09;
const TOOTH_WIDTH: f32 = 0.13;
const TOOTH_LENGTH: f32 = 0.24;
const ASSIGNED_MARKER_CLEARANCE: f32 = 0.18;
const ASSIGNED_MARKER_RADIUS: f32 = 0.68;
const ASSIGNED_MARKER_WIDTH: f32 = 0.045;
const FRONT_LINE_TOOLTIP_WIDTH: f32 = 330.0;
const FRONT_LINE_TOOLTIP_MAX_HEIGHT: f32 = 136.0;
const FRONT_LINE_TOOLTIP_OFFSET: f32 = 14.0;

pub(crate) struct FrontLinePresentationPlugin;

#[derive(SystemParam)]
struct FrontLinePointerBlockers<'w> {
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    relocation: Option<Res<'w, crate::relocation::RelocationUi>>,
    shared_ui: Option<Res<'w, crate::ui_theme::UiInputCapture>>,
    access: Option<Res<'w, crate::counter_access::CounterAccess>>,
    stack_tray: Option<Res<'w, crate::selection::StackTrayState>>,
    combat: Option<Res<'w, crate::combat::CombatPointerCapture>>,
    command_cards: Option<Res<'w, crate::command_cards::CorpsCommandCardPointerCapture>>,
    toolbar: Option<Res<'w, crate::toolbar::ToolbarPointerCapture>>,
}

#[derive(SystemParam)]
struct FrontLineSelectionContext<'w> {
    toolbar: ResMut<'w, crate::toolbar::ToolbarState>,
    map_tool: ResMut<'w, crate::toolbar::ActiveMapTool>,
    combat: ResMut<'w, crate::combat::CombatPanelState>,
    formations: ResMut<'w, crate::operational_ui::FormationSelection>,
    inspector: ResMut<'w, crate::operational_ui::InspectorState>,
}

struct FrontLineSelectionTargets<'a> {
    combat: &'a mut crate::combat::CombatPanelState,
    formations: &'a mut crate::operational_ui::FormationSelection,
    selection: &'a mut MapSelection,
    inspector: &'a mut crate::operational_ui::InspectorState,
    map_tool: &'a mut crate::toolbar::ActiveMapTool,
    toolbar: &'a mut crate::toolbar::ToolbarState,
}

fn focus_front_line_context(owner: FormationId, targets: FrontLineSelectionTargets<'_>) {
    targets.combat.close();
    targets.formations.select(owner);
    targets.selection.clear_units();
    targets.inspector.focus_formation();
    *targets.map_tool = crate::toolbar::ActiveMapTool::None;
    targets
        .toolbar
        .activate(crate::toolbar::ToolbarContext::FrontLineSelection);
}

impl Plugin for FrontLinePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.session_asset::<FrontLineMaterials>();
        app.init_session_resource::<FrontLineToolState>()
            .init_session_resource::<FrontLinePointerCapture>()
            .init_session_resource::<FrontLineAssignmentCycle>()
            .init_session_resource::<FrontLineHoverState>()
            .init_session_resource::<FrontLineStrokeBoundaryCache>()
            .init_session_resource::<FrontLineLayers>()
            .init_session_resource::<EffectiveFrontLineCache>()
            .init_session_resource::<FrontLineRenderCache>()
            .init_session_resource::<army_sectors::ArmySectorOverlay>()
            .init_session_resource::<FrontLineRenderDiagnostics>()
            .init_session_resource::<contact_audit::FrontContactPresentationAudit>()
            .add_session_systems(
                Startup,
                (
                    setup_front_line_materials,
                    setup_front_line_hover_tooltip,
                    army_sectors::setup,
                ),
            )
            .add_session_systems(
                Update,
                handle_front_line_keyboard
                    .after(crate::combat::maintain_combat_panel)
                    .in_set(crate::clock::GameplayCommandCollection::FrontLine),
            )
            .add_session_systems(
                PostUpdate,
                handle_front_line_assignment_input
                    .after(MapHoverResolved)
                    .in_set(FrontLineAssignmentResolved),
            )
            .add_session_systems(
                PostUpdate,
                update_front_line_hover
                    .after(MapHoverResolved)
                    .before(FrontLineAssignmentResolved),
            )
            .add_session_systems(
                PostUpdate,
                handle_front_line_map_input
                    .after(MapHoverResolved)
                    .in_set(MapToolInputResolved),
            )
            .add_session_systems(
                PostUpdate,
                update_front_line_rendering
                    .after(SelectionResolved)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
            )
            .add_session_systems(
                PostUpdate,
                (
                    trace::project,
                    army_sectors::update,
                    army_sectors::place_key,
                    army_sectors::position_labels,
                )
                    .chain()
                    .after(update_front_line_rendering)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
            )
            .add_session_systems(
                PostUpdate,
                contact_audit::update
                    .after(update_front_line_rendering)
                    .in_set(contact_audit::FrontContactAuditUpdated)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
            )
            .add_session_systems(
                PostUpdate,
                contact_audit::dump.after(contact_audit::FrontContactAuditUpdated),
            )
            .add_session_systems(
                PostUpdate,
                observe_front_line_visibility.after(
                    bevy::camera::visibility::VisibilitySystems::MarkNewlyHiddenEntitiesInvisible,
                ),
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
    stroke_active: bool,
    draft: authoring::Draft,
    selected_order: Option<FrontLineOrderId>,
    selected_component: Option<ech_sim::FrontComponentId>,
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

    pub(crate) const fn selected_component(&self) -> Option<ech_sim::FrontComponentId> {
        self.selected_component
    }

    pub(crate) const fn proposal_ready(&self) -> bool {
        self.proposal_ready
    }

    #[cfg(any(debug_assertions, test))]
    pub(crate) fn probe_edges(&self) -> &[FrontLineEdge] {
        &self.preview
    }

    #[cfg(any(debug_assertions, test))]
    pub(crate) fn probe_start(&self, state: &ech_sim::GameState) -> Vec3 {
        let segments = front_line_world_chain(state, &self.preview).unwrap();
        snap::handles(&segments).unwrap()[0]
    }

    pub(crate) const fn draft_owner(&self) -> Option<FormationId> {
        self.commanding_formation
    }

    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn select_order(&mut self, order_id: Option<FrontLineOrderId>) {
        if self.selected_order != order_id {
            self.selected_order = order_id;
            self.selected_component = None;
            self.revision = self.revision.saturating_add(1);
        }
    }

    fn select_component(&mut self, component: Option<ech_sim::FrontComponentId>) {
        if self.selected_component != component {
            self.selected_component = component;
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
        self.stroke_active = false;
        self.draft = default();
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
        if state.front_line_order_for_formation(formation).is_some() {
            return false;
        }
        self.mode = ToolMode::Create;
        self.commanding_formation = Some(formation);
        self.faction = Some(record.faction());
        self.preview.clear();
        self.invalid_edge = None;
        self.proposal_ready = false;
        self.stroke_active = false;
        self.draft = default();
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
        self.invalid_edge = None;
        self.stroke_active = false;
        self.seed_edit(state, order);
        true
    }

    /// Feed an already sampled connected stroke to the ordinary release
    /// validator in native probes and command-routing tests.
    #[cfg(any(debug_assertions, test))]
    pub(crate) fn stage_frontline_stroke(
        &mut self,
        state: &ech_sim::GameState,
        edges: Vec<ech_sim::FrontLineEdge>,
    ) {
        self.begin_boundary_stroke();
        self.preview = edges;
        self.finish_boundary_stroke(state, true);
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
    assignment_consumed: bool,
}

impl FrontLinePointerCapture {
    pub(crate) fn consume_objective_pointer(&mut self) {
        self.active = true;
        self.assignment_consumed = true;
    }

    pub(crate) const fn blocks_map_pointer(self) -> bool {
        self.active
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FrontLineHoverTarget {
    order_id: FrontLineOrderId,
    edge: Option<FrontLineEdge>,
    responsible_formation: Option<FormationId>,
    unresolved_reason: Option<EffectiveFrontLineUnresolvedReason>,
}

/// Client-local hover state. It contains only stable references into derived
/// presentation data and is never written back into the simulation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
struct FrontLineHoverState {
    target: Option<FrontLineHoverTarget>,
}

#[derive(Component)]
struct FrontLineHoverTooltip;

/// Client-local cycling state for assigning one HQ from a physical stack.
#[derive(Clone, Copy, Debug, Default, Resource)]
struct FrontLineAssignmentCycle {
    order_id: Option<FrontLineOrderId>,
    coordinate: Option<MicroHexCoord>,
    last_unit: Option<ech_sim::UnitId>,
}

impl FrontLineAssignmentCycle {
    fn next(
        &mut self,
        order_id: FrontLineOrderId,
        coordinate: MicroHexCoord,
        candidates: &[(ech_sim::UnitId, FormationId)],
    ) -> Option<(ech_sim::UnitId, FormationId)> {
        let mut candidates = candidates.to_vec();
        candidates.sort_unstable();
        candidates.dedup_by_key(|(unit, _)| *unit);
        if candidates.is_empty() {
            self.clear();
            return None;
        }
        let next_index = if self.order_id == Some(order_id) && self.coordinate == Some(coordinate) {
            self.last_unit
                .and_then(|last| candidates.iter().position(|(unit, _)| *unit == last))
                .map_or(0, |index| (index + 1) % candidates.len())
        } else {
            0
        };
        let selected = candidates[next_index];
        self.order_id = Some(order_id);
        self.coordinate = Some(coordinate);
        self.last_unit = Some(selected.0);
        Some(selected)
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Default, Resource)]
struct FrontLineStrokeBoundaryCache {
    faction: Option<FactionId>,
    control_revision: u64,
    incident: BTreeMap<BoundaryEndpoint, Vec<FrontLineEdge>>,
    bins: snap::BoundaryBins,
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
            self.bins = snap::BoundaryBins::build(state, faction);
        }
        &self.incident
    }
}

#[derive(Clone, Copy, Component, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum LayerKind {
    Casing,
    SideAOwnership,
    SideBOwnership,
    OffensiveMarks,
    CoverageBlue,
    CoverageGreen,
    CoverageYellow,
    CoverageOrange,
    CoverageRed,
    CorpsSectorEven,
    CorpsSectorOdd,
    ClosedContact,
    SecondaryContact,
    SelectedOutline,
    AssignedAligned,
    AssignedMoving,
    AssignedUnavailable,
    UnresolvedWarning,
    SelectedUnresolvedWarning,
    Preview,
    InvalidPreview,

    AuditLocal,
    AuditCommitted,
    AuditOmitted,
}

#[derive(Default, Resource)]
struct FrontLineLayers(BTreeMap<LayerKind, ManagedMeshLayer>);

#[derive(Resource)]
struct FrontLineMaterials(BTreeMap<LayerKind, Handle<StandardMaterial>>);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct LineRenderStamp {
    order_revision: u64,
    artwork: style::FrontArtwork,
    offensive_sources: Vec<(FrontLineOrderId, Option<ech_sim::FrontComponentId>)>,
    projection_revisions: Vec<(FrontLineOrderId, Option<u64>)>,
    effective_generations: Vec<(FrontLineOrderId, Option<u64>)>,
    owner_inputs: Vec<FrontLineOwnerRenderInput>,
    selected_sector_roster: Option<Vec<(FormationId, Vec<ech_sim::UnitId>)>>,
    selected: Option<FrontLineOrderId>,
    preview_revision: u64,
    deployment_revisions: Vec<(FrontLineOrderId, u64)>,
    component_responsibility_revisions: Vec<(FrontLineOrderId, u64)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FrontLineOwnerRenderInput {
    order_id: FrontLineOrderId,
    formation: FormationId,
    record: Option<(FactionId, ech_sim::FormationKind, bool, bool, bool)>,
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
    projection_revision: Option<u64>,
    effective_generation: Option<u64>,
    deployment_revision: Option<u64>,
    units: Vec<AssignedUnitMarkerStamp>,
}

#[derive(Default, Resource)]
struct FrontLineRenderCache {
    /// Exact edge IDs submitted to the base ownership mesh, independent of staffing.
    rendered_edges: BTreeMap<FrontLineOrderId, Vec<FrontLineEdge>>,
    line_stamp: Option<LineRenderStamp>,
    draft_segments: Vec<FrontLineWorldEdge>,
    marker_stamp: Option<MarkerRenderStamp>,
    coverage_levels: BTreeMap<FrontLineOrderId, Option<FrontLineCoverageLevel>>,
    coverage_order_by_unit: BTreeMap<ech_sim::UnitId, FrontLineOrderId>,
    selected_unit_ids: Vec<ech_sim::UnitId>,
    line_rebuild_count: u64,
    marker_rebuild_count: u64,
}

/// Presentation work counters for the opt-in diagnostics view. Reading these
/// never asks the simulation to project a line or changes a planner revision.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
pub(crate) struct FrontLineRenderDiagnostics {
    pub(crate) effective_geometry_rebuilds: u64,
    pub(crate) line_mesh_rebuilds: u64,
    pub(crate) marker_rebuilds: u64,
    pub(crate) pending_retained: usize,
    pub(crate) conversion_failures: u64,
    pub(crate) visible_layers: usize,
    pub(crate) camera_visible_layers: usize,
}

fn observe_front_line_visibility(
    layers: Query<(&Visibility, &ViewVisibility), With<LayerKind>>,
    mut diagnostics: ResMut<FrontLineRenderDiagnostics>,
) {
    let visible_layers = layers
        .iter()
        .filter(|(visible, _)| **visible == Visibility::Visible)
        .count();
    let camera_visible_layers = layers
        .iter()
        .filter(|(visible, view)| **visible == Visibility::Visible && view.get())
        .count();
    if diagnostics.visible_layers != visible_layers
        || diagnostics.camera_visible_layers != camera_visible_layers
    {
        debug!(
            "Frontline visibility transition: {visible_layers} enabled layers, {camera_visible_layers} in camera views"
        );
        diagnostics.visible_layers = visible_layers;
        diagnostics.camera_visible_layers = camera_visible_layers;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EffectiveFrontLineStamp {
    order_revision: Option<u64>,
    projection_policy_version: Option<ech_sim::FrontLineProjectionPolicyVersion>,
    projection_revision: Option<u64>,
    effective_generation: Option<u64>,
}

#[derive(Clone, Debug)]
struct CachedEffectiveFrontLine {
    stamp: EffectiveFrontLineStamp,
    result: Option<EffectiveFrontLineResult>,
    presented_stamp: EffectiveFrontLineStamp,
    presented_result: Option<EffectiveFrontLineResult>,
    topology: Option<ech_sim::EffectiveFrontageTopology>,
    world_edges: Option<Vec<FrontLineWorldEdge>>,
    partition: Option<ech_sim::FrontLineSectorPartition>,
    marker_geometry: BTreeMap<LayerKind, GeneratedGeometry>,
}

/// Split only a wholly converted generation, before picking a primary rail
/// or a secondary highlight. A shared friendly position is not an edge key.
fn component_spans(
    entry: &CachedEffectiveFrontLine,
) -> Option<Vec<(&ech_sim::FrontComponent, &[FrontLineWorldEdge])>> {
    let mut rest = entry.world_edges.as_deref()?;
    let topology = entry.topology.as_ref()?;
    let mut spans = Vec::with_capacity(topology.components.len());
    for component in &topology.components {
        let (span, tail) = rest.split_at_checked(component.edges.len())?;
        if span.is_empty() {
            return None;
        }
        spans.push((component, span));
        rest = tail;
    }
    rest.is_empty().then_some(spans)
}

/// Client-local derived-geometry cache. Its key deliberately excludes unit and
/// general application structure revisions, so unrelated movement never
/// reprojects a sector.
#[derive(Default, Resource)]
pub(crate) struct EffectiveFrontLineCache {
    entries: BTreeMap<FrontLineOrderId, CachedEffectiveFrontLine>,
    observed_order_revision: Option<u64>,
    recomputation_count: u64,
    conversion_failures: u64,
}

impl EffectiveFrontLineCache {
    fn prune_deleted_orders(&mut self, state: &ech_sim::GameState) {
        let revision = state.front_line_revision();
        if self.observed_order_revision == Some(revision) {
            return;
        }
        self.entries
            .retain(|order_id, _| state.front_line_order(*order_id).is_some());
        self.observed_order_revision = Some(revision);
    }

    pub(crate) fn result(
        &mut self,
        state: &ech_sim::GameState,
        order_id: FrontLineOrderId,
    ) -> Option<EffectiveFrontLineResult> {
        self.result_with_conversion(state, order_id, front_line_world_chain)
    }

    fn result_with_conversion(
        &mut self,
        state: &ech_sim::GameState,
        order_id: FrontLineOrderId,
        convert: fn(&ech_sim::GameState, &[FrontLineEdge]) -> Option<Vec<FrontLineWorldEdge>>,
    ) -> Option<EffectiveFrontLineResult> {
        self.prune_deleted_orders(state);
        let order = state.front_line_order(order_id);
        let stamp = EffectiveFrontLineStamp {
            order_revision: order.map(|order| order.revision()),
            projection_policy_version: order
                .map(|order| order.sector_intent().projection_policy_version()),
            projection_revision: state.front_line_projection_revision(order_id),
            effective_generation: state
                .committed_effective_front_line_result(order_id)
                .and_then(|_| state.front_line_effective_generation(order_id)),
        };
        if let Some(cached) = self.entries.get_mut(&order_id)
            && cached.stamp == stamp
        {
            if cached.stamp == cached.presented_stamp
                && let Some(topology) = state.committed_frontage_topology(order_id)
                && cached.topology.as_ref().is_some_and(|old| {
                    old.responsibility_revision != topology.responsibility_revision
                })
            {
                cached.topology = Some(topology.clone());
            }
            return cached.result.clone();
        }
        let result = state
            .committed_effective_front_line_result(order_id)
            .cloned();
        let snapshot = state.last_committed_front_line_presentation(order_id);
        let presented_result = snapshot.map(|(_, _, result)| result.clone());
        let presented_stamp = EffectiveFrontLineStamp {
            projection_revision: snapshot.map(|(revision, _, _)| revision),
            effective_generation: snapshot.map(|(_, generation, _)| generation),
            ..stamp
        };
        let previous = self.entries.get(&order_id);
        // Pending/UI polling cannot reconvert or replace a committed batch.
        if let Some(previous) = previous
            && previous.presented_stamp == presented_stamp
        {
            let previous = self.entries.get_mut(&order_id)?;
            previous.stamp = stamp;
            previous.result = result.clone();
            return result;
        }
        let topology = state
            .last_committed_frontage_presentation(order_id)
            .cloned();
        let world_edges = match &presented_result {
            Some(EffectiveFrontLineResult::Resolved { edges, .. }) => {
                if let Some(topology) = &topology {
                    topology
                        .components
                        .iter()
                        .map(|component| {
                            complete_front_line_world_chain(state, &component.edges, convert)
                        })
                        .collect::<Option<Vec<_>>>()
                        .map(|parts| parts.into_iter().flatten().collect())
                } else {
                    complete_front_line_world_chain(state, edges, convert)
                }
            }
            Some(EffectiveFrontLineResult::Unresolved { .. }) | None => order.and_then(|order| {
                complete_front_line_world_chain(state, order.reference_edges(), convert)
            }),
        };
        if world_edges.is_none()
            && matches!(
                presented_result,
                Some(EffectiveFrontLineResult::Resolved { .. })
            )
        {
            self.conversion_failures = self.conversion_failures.saturating_add(1);
            if let Some(previous) = self.entries.get_mut(&order_id)
                && previous.presented_stamp.order_revision == stamp.order_revision
                && previous.presented_stamp.projection_policy_version
                    == stamp.projection_policy_version
            {
                previous.stamp = stamp;
                previous.result = result.clone();
                return result;
            }
        }
        let partition = presented_result.as_ref().and_then(|effective| {
            state
                .front_line_subordinate_sector_partition_for_effective(order_id, effective)
                .and_then(Result::ok)
        });
        self.entries.insert(
            order_id,
            CachedEffectiveFrontLine {
                stamp,
                result: result.clone(),
                presented_stamp,
                presented_result,
                topology,
                world_edges,
                partition,
                marker_geometry: BTreeMap::new(),
            },
        );
        self.recomputation_count = self.recomputation_count.saturating_add(1);
        result
    }

    fn displayed_result(
        &mut self,
        state: &ech_sim::GameState,
        order_id: FrontLineOrderId,
    ) -> Option<EffectiveFrontLineResult> {
        self.result(state, order_id);
        self.entries.get(&order_id)?.presented_result.clone()
    }

    fn displayed_world_edges(
        &mut self,
        state: &ech_sim::GameState,
        order_id: FrontLineOrderId,
    ) -> Option<&[FrontLineWorldEdge]> {
        self.result(state, order_id);
        self.entries.get(&order_id)?.world_edges.as_deref()
    }

    #[cfg(test)]
    pub(crate) const fn recomputation_count(&self) -> u64 {
        self.recomputation_count
    }

    #[cfg(test)]
    fn entry_count(&self) -> usize {
        self.entries.len()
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
        FrontLineUnitDeploymentStatus::NoRoute => "No route",
        FrontLineUnitDeploymentStatus::Waiting => "Waiting",
        FrontLineUnitDeploymentStatus::Unavailable => "Unavailable",
    }
}

pub(crate) fn unresolved_reason_text(reason: EffectiveFrontLineUnresolvedReason) -> String {
    match reason {
        EffectiveFrontLineUnresolvedReason::UnsupportedTopologyPolicy(version) => {
            format!("topology policy {version} is unsupported")
        }
        EffectiveFrontLineUnresolvedReason::ComponentIdentityExhausted => {
            "component identity space exhausted".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::InvalidPrimaryComponent(reason) => {
            format!("primary contact geometry is invalid ({reason:?})")
        }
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
        EffectiveFrontLineUnresolvedReason::InvalidEffectiveSeedTopology => {
            "last resolved effective geometry has invalid exact topology".to_owned()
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
        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedStart => {
            "no current boundary lies near the last resolved start".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::NoCurrentBoundaryNearSeedEnd => {
            "no current boundary lies near the last resolved end".to_owned()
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
        EffectiveFrontLineUnresolvedReason::SeedStartDisplacementExceeded { nearest, maximum } => {
            format!(
                "last-resolved start displacement {} exceeds limit {}",
                nearest.value(),
                maximum.value()
            )
        }
        EffectiveFrontLineUnresolvedReason::SeedEndDisplacementExceeded { nearest, maximum } => {
            format!(
                "last-resolved end displacement {} exceeds limit {}",
                nearest.value(),
                maximum.value()
            )
        }
        EffectiveFrontLineUnresolvedReason::SeedContinuityExceeded { minimum, maximum } => format!(
            "minimum deviation from the last resolved geometry {} exceeds limit {}",
            minimum.value(),
            maximum.value()
        ),
        EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath => {
            "no connected current-boundary path joins the anchors".to_owned()
        }
        EffectiveFrontLineUnresolvedReason::DeviationExceeded { minimum, maximum } => format!(
            "minimum reference deviation {} exceeds limit {}",
            minimum.value(),
            maximum.value()
        ),
        EffectiveFrontLineUnresolvedReason::AuthoredSectorDriftExceeded => {
            "effective endpoints exceeded the authored operational sector".to_owned()
        }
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
        (LayerKind::Casing, Color::srgb(0.055, 0.07, 0.085)),
        (LayerKind::SideAOwnership, Color::srgb(0.36, 0.68, 0.91)),
        (LayerKind::SideBOwnership, Color::srgb(0.91, 0.47, 0.38)),
        (LayerKind::OffensiveMarks, Color::srgb(1.0, 0.82, 0.49)),
        (LayerKind::CoverageBlue, Color::srgb(0.71, 0.88, 1.0)),
        (LayerKind::CoverageGreen, Color::srgb(0.68, 0.94, 0.71)),
        (LayerKind::CoverageYellow, Color::srgb(0.97, 0.88, 0.56)),
        (LayerKind::CoverageOrange, Color::srgb(1.0, 0.57, 0.21)),
        (LayerKind::CoverageRed, Color::srgb(1.0, 0.32, 0.25)),
        (LayerKind::CorpsSectorEven, Color::srgb(0.57, 0.88, 0.87)),
        (LayerKind::CorpsSectorOdd, Color::srgb(0.82, 0.72, 0.98)),
        (LayerKind::ClosedContact, Color::srgb(1.0, 0.56, 0.08)),
        (LayerKind::SecondaryContact, Color::srgb(0.72, 0.67, 1.0)),
        (LayerKind::SelectedOutline, Color::srgb(1.0, 0.95, 0.77)),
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
        (LayerKind::AuditLocal, Color::srgb(0.88, 0.88, 0.88)),
        (LayerKind::AuditCommitted, Color::srgb(0.15, 1.0, 0.82)),
        (LayerKind::AuditOmitted, Color::srgb(1.0, 0.32, 0.65)),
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

fn setup_front_line_hover_tooltip(
    mut commands: Commands,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
) {
    commands.spawn((
        Name::new("Frontline hover tooltip"),
        FrontLineHoverTooltip,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(theme.body_size),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: px(0.0),
            top: px(0.0),
            width: px(FRONT_LINE_TOOLTIP_WIDTH),
            padding: UiRect::all(px(7.0)),
            ..default()
        },
        BackgroundColor(theme.tooltip_background),
        GlobalZIndex(30),
        Visibility::Hidden,
    ));
}

#[allow(clippy::too_many_arguments)]
fn update_front_line_hover(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    panel: Res<OobPanelState>,
    blockers: FrontLinePointerBlockers,
    simulation: Res<SimulationResource>,
    tool: Res<FrontLineToolState>,
    formations: Option<Res<crate::operational_ui::FormationSelection>>,
    mut projections: ResMut<EffectiveFrontLineCache>,
    mut hover: ResMut<FrontLineHoverState>,
    mut tooltip: Query<(&mut Text, &mut Node, &mut Visibility), With<FrontLineHoverTooltip>>,
) {
    let Ok((mut text, mut node, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    let Ok(window) = windows.single() else {
        hover.target = None;
        *visibility = Visibility::Hidden;
        return;
    };
    let cursor = window.cursor_position();
    let ui = front_line_ui_context(window, ui_scale.as_deref());
    let target = if tool.blocks_map_orders()
        || blockers
            .shared_ui
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::blocks_map_pointer)
        || front_line_pointer_is_blocked(cursor, &panel, &blockers, ui)
    {
        None
    } else {
        cursor.and_then(|cursor| {
            let (camera, camera_transform) = cameras.single().ok()?;
            let hit = ranked_front_line_hit(
                simulation.state(),
                &mut projections,
                camera,
                camera_transform,
                cursor,
                front_line_hit_tolerance(ui),
                preferred_order(
                    simulation.state(),
                    &tool,
                    formations.as_ref().and_then(|s| s.selected()),
                ),
            )?;
            let responsible_formation = hit.edge.and_then(|edge| {
                front_line_responsible_formation(
                    simulation.state(),
                    &mut projections,
                    hit.order_id,
                    edge,
                )
            });
            Some(FrontLineHoverTarget {
                order_id: hit.order_id,
                edge: hit.edge,
                responsible_formation,
                unresolved_reason: hit.unresolved_reason,
            })
        })
    };
    hover.target = target;
    let Some(target) = target else {
        *visibility = Visibility::Hidden;
        return;
    };
    let Some(output) = front_line_hover_text(simulation.state(), target) else {
        *visibility = Visibility::Hidden;
        return;
    };
    let Some(anchor) = front_line_tooltip_anchor(cursor, ui) else {
        *visibility = Visibility::Hidden;
        return;
    };
    if text.as_str() != output {
        **text = output;
    }
    node.left = px(anchor.x);
    node.top = px(anchor.y);
    *visibility = Visibility::Visible;
}

fn front_line_tooltip_anchor(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
) -> Option<Vec2> {
    let cursor = ui.cursor_to_ui(cursor)?;
    let bounds = ui.logical_size();
    Some(Vec2::new(
        (cursor.x + FRONT_LINE_TOOLTIP_OFFSET)
            .clamp(0.0, (bounds.x - FRONT_LINE_TOOLTIP_WIDTH).max(0.0)),
        (cursor.y + FRONT_LINE_TOOLTIP_OFFSET)
            .clamp(0.0, (bounds.y - FRONT_LINE_TOOLTIP_MAX_HEIGHT).max(0.0)),
    ))
}

pub(crate) fn formation_kind_label(kind: FormationKind) -> &'static str {
    match kind {
        FormationKind::Force => "Force",
        FormationKind::ArmyGroup => "Army Group",
        FormationKind::Army => "Army",
        FormationKind::ArmyCorps => "Corps",
        FormationKind::Division => "Division",
        FormationKind::Brigade => "Brigade",
        FormationKind::Regiment => "Regiment",
        FormationKind::BattalionFormation => "Battalion",
        FormationKind::AdHocGroup => "Ad hoc group",
    }
}

fn formation_hover_label(state: &ech_sim::GameState, formation: FormationId) -> String {
    state.oob().formation(formation).map_or_else(
        || formation.to_string(),
        |record| record.technical_label().to_owned(),
    )
}

fn front_line_hover_text(
    state: &ech_sim::GameState,
    target: FrontLineHoverTarget,
) -> Option<String> {
    let order = state.front_line_order(target.order_id)?;
    let owner = state.oob().formation(order.commanding_formation())?;
    let mut rows = vec![format!(
        "{} Front ({})",
        owner.technical_label(),
        formation_kind_label(owner.kind())
    )];
    if let Some(reason) = target.unresolved_reason {
        rows.push(format!("UNRESOLVED: {}", unresolved_reason_text(reason)));
    } else if state
        .committed_effective_front_line_result(target.order_id)
        .is_none()
    {
        rows.push("PENDING: awaiting frontline reconciliation".to_owned());
    }
    if target.unresolved_reason.is_none()
        && let Some(edge) = target.edge
        && let Some(topology) = state.committed_frontage_topology(target.order_id)
        && let Some(component) = topology.components.iter().find(|c| c.edges.contains(&edge))
    {
        let role = if topology.primary == Some(component.id) {
            if state
                .offensive_plan_for_source(target.order_id)
                .is_some_and(|plan| {
                    plan.execution.phase == ech_sim::OffensiveExecutionPhase::Active
                })
            {
                "Primary attack"
            } else {
                "Primary"
            }
        } else if component.kind == ech_sim::FrontComponentKind::Closed {
            "Closed contact"
        } else {
            "Detached front"
        };
        if let Some(delegation) = state.army_delegation(target.order_id)
            && topology.primary == Some(component.id)
        {
            rows.push(format!(
                "{role} | {} Corps delegated",
                delegation.children.len()
            ));
        } else {
            let assigned = topology
                .responsibilities
                .values()
                .filter(|id| **id == component.id)
                .count();
            rows.push(format!("{role} | {assigned} assigned Bn"));
        }
    }
    if let Some(responsible) = target.responsible_formation {
        rows.push(format!(
            "Sector: {}",
            formation_hover_label(state, responsible)
        ));
        if state
            .oob()
            .effective_parent(responsible, state.clock().elapsed())
            .is_some_and(|parent| parent.id() == owner.id())
        {
            rows.push(format!(
                "Command: {} → {}",
                owner.technical_label(),
                formation_hover_label(state, responsible)
            ));
        }
    } else if let Some(parent) = state
        .oob()
        .effective_parent(owner.id(), state.clock().elapsed())
    {
        rows.push(format!(
            "Command: {} → {}",
            parent.technical_label(),
            owner.technical_label()
        ));
    }
    Some(rows.join("\n"))
}

fn front_line_responsible_formation(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    order_id: FrontLineOrderId,
    edge: FrontLineEdge,
) -> Option<FormationId> {
    let effective = projections.result(state, order_id)?;
    let entry = projections.entries.get(&order_id)?;
    if entry.stamp != entry.presented_stamp {
        return None;
    }
    if let Some(topology) = entry.topology.as_ref()
        && let Some(component) = topology.components.iter().find(|c| c.edges.contains(&edge))
        && let Some(sector) = topology
            .sectors
            .iter()
            .find(|s| s.component == component.id && s.positions.contains(&edge.friendly()))
    {
        return Some(sector.formation);
    }
    if !matches!(&effective,EffectiveFrontLineResult::Resolved{edges,..} if edges.contains(&edge)) {
        return None;
    }
    let partition = state
        .front_line_subordinate_sector_partition_for_effective(order_id, &effective)?
        .ok()?;
    let position = partition
        .frontage_positions()
        .iter()
        .position(|coordinate| *coordinate == edge.friendly())?;
    partition
        .sectors()
        .iter()
        .find(|sector| sector.frontage_start() <= position && position < sector.frontage_end())
        .map(|sector| sector.direct_subordinate())
}

#[allow(clippy::too_many_arguments)]
fn handle_front_line_keyboard(
    capture: Option<Res<crate::ui_theme::UiInputCapture>>,
    defence_panel: Option<Res<crate::defensive::DefensivePanel>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tool: ResMut<FrontLineToolState>,
    mut queue: ResMut<CommandQueue>,
    mut toolbar: ResMut<crate::toolbar::ToolbarState>,
    mut map_tool: ResMut<crate::toolbar::ActiveMapTool>,
    simulation: Res<SimulationResource>,
) {
    if capture
        .as_deref()
        .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
    {
        return;
    }
    if !tool.blocks_map_orders()
        && let Some(source) = defence_panel
            .as_ref()
            .and_then(|p| p.source)
            .or(tool.selected_order())
        && let Some(line) = simulation.state().front_line_order(source)
    {
        let current = simulation
            .state()
            .defensive_operation(source)
            .map(|r| r.intent);
        if keyboard.just_pressed(KeyCode::F9)
            && let Some(record) = simulation.state().defensive_operation(source)
        {
            info!(
                "Project Echelon defence {}: {:?}; threats {:?}; responses {:?}",
                source, record.intent, record.threats, record.responses
            );
        }
        let mut intent = current.unwrap_or_default();
        let next = if keyboard.just_pressed(KeyCode::F5) {
            Some(if current.is_some() {
                None
            } else {
                Some(intent)
            })
        } else if current.is_some() && keyboard.just_pressed(KeyCode::F6) {
            intent.posture = match intent.posture {
                ech_sim::DefensivePosture::Conservative => ech_sim::DefensivePosture::Balanced,
                ech_sim::DefensivePosture::Balanced => ech_sim::DefensivePosture::Active,
                ech_sim::DefensivePosture::Active => ech_sim::DefensivePosture::Conservative,
            };
            Some(Some(intent))
        } else if current.is_some() && keyboard.just_pressed(KeyCode::F7) {
            intent.reserve_policy = match intent.reserve_policy {
                ech_sim::OffensiveReservePolicy::Auto => ech_sim::OffensiveReservePolicy::Percent10,
                ech_sim::OffensiveReservePolicy::Percent10 => {
                    ech_sim::OffensiveReservePolicy::Percent20
                }
                ech_sim::OffensiveReservePolicy::Percent20 => {
                    ech_sim::OffensiveReservePolicy::Percent30
                }
                _ => ech_sim::OffensiveReservePolicy::Auto,
            };
            Some(Some(intent))
        } else if current.is_some() && keyboard.just_pressed(KeyCode::F8) {
            intent.counterattacks = !intent.counterattacks;
            Some(Some(intent))
        } else {
            None
        };
        if let Some(intent) = next {
            queue.push(GameCommand::SetDefensiveIntent {
                issuing_faction: line.owning_faction(),
                source,
                intent,
            });
        }
    }
    if tool.selected_component.is_some_and(|component| {
        tool.selected_order
            .and_then(|id| simulation.state().last_committed_frontage_presentation(id))
            .is_none_or(|t| t.component(component).is_none())
    }) {
        tool.selected_component = None;
        tool.revision = tool.revision.saturating_add(1);
    }
    if !tool.blocks_map_orders()
        && (keyboard.just_pressed(KeyCode::BracketRight)
            || keyboard.just_pressed(KeyCode::BracketLeft))
    {
        let backwards = keyboard.just_pressed(KeyCode::BracketLeft);
        cycle_front_component(&mut tool, simulation.state(), backwards);
    }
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
    if tool.blocks_map_orders() && control_pressed(&keyboard) {
        let shifted = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
        if keyboard.just_pressed(KeyCode::KeyY) || (shifted && keyboard.just_pressed(KeyCode::KeyZ))
        {
            tool.draft_action(DraftAction::Redo);
        } else if keyboard.just_pressed(KeyCode::KeyZ) {
            tool.draft_action(DraftAction::Undo);
        }
    }
    if keyboard.just_pressed(KeyCode::Enter)
        && tool.proposal_ready
        && tool
            .faction
            .is_some_and(|side| simulation.can_command_faction(side))
        && tool.confirm_checked(simulation.state(), &mut queue).is_ok()
    {
        *map_tool = crate::toolbar::ActiveMapTool::None;
    }
}

fn cycle_front_component(
    tool: &mut FrontLineToolState,
    state: &ech_sim::GameState,
    backwards: bool,
) {
    let Some(topology) = tool
        .selected_order
        .and_then(|id| state.last_committed_frontage_presentation(id))
    else {
        return;
    };
    let ids: Vec<_> = std::iter::once(None)
        .chain(topology.components.iter().map(|c| Some(c.id)))
        .collect();
    let current = ids
        .iter()
        .position(|id| *id == tool.selected_component)
        .unwrap_or(0);
    let index = if backwards {
        (current + ids.len() - 1) % ids.len()
    } else {
        (current + 1) % ids.len()
    };
    tool.selected_component = ids.get(index).copied().flatten();
    tool.revision = tool.revision.saturating_add(1);
}

pub(crate) fn formation_is_eligible(record: &ech_sim::FormationRecord) -> bool {
    record.is_active()
        && record.capabilities().can_execute_operations()
        && (record.hq_unit().is_some() || record.command_host().is_some())
}

fn confirm_front_line(tool: &mut FrontLineToolState, queue: &mut CommandQueue) {
    let (Some(faction), Some(formation)) = (tool.faction, tool.commanding_formation) else {
        return;
    };
    let command = match tool.mode {
        ToolMode::Create => GameCommand::CreateDefensiveFrontLineOrder {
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
}

fn front_line_ui_context(
    window: &Window,
    ui_scale: Option<&bevy::ui::UiScale>,
) -> crate::ui_theme::UiScaleContext {
    crate::ui_theme::UiScaleContext::from_window(window, ui_scale.map_or(1.0, |scale| scale.0))
}

fn front_line_pointer_is_blocked(
    cursor: Option<Vec2>,
    panel: &OobPanelState,
    blockers: &FrontLinePointerBlockers,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    blockers
        .relocation
        .as_deref()
        .is_some_and(crate::relocation::RelocationUi::blocks_map_orders)
        || blockers.hud.as_deref().map_or_else(
            || cursor_over_operational_ui(cursor, panel, ui),
            |hud| crate::ui_theme::hud_blocks_pointer(hud, cursor, ui),
        )
        || blockers
            .access
            .as_deref()
            .is_some_and(crate::counter_access::CounterAccess::blocks_map_pointer)
        || blockers
            .stack_tray
            .as_deref()
            .is_some_and(|tray| tray.blocks_map_pointer(cursor, ui))
        || blockers
            .combat
            .as_deref()
            .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
        || blockers
            .command_cards
            .as_deref()
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer)
        || blockers
            .toolbar
            .as_deref()
            .is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
}

fn control_pressed(keyboard: &ButtonInput<KeyCode>) -> bool {
    keyboard.pressed(KeyCode::ControlLeft) || keyboard.pressed(KeyCode::ControlRight)
}

/// Resolves the one authoritative participation command exposed by both the
/// toolbar and the optional Ctrl-click shortcut.
pub(crate) fn front_line_participation_command(
    state: &ech_sim::GameState,
    order_id: FrontLineOrderId,
    formation: FormationId,
) -> Option<GameCommand> {
    let order = state.front_line_order(order_id)?;
    if state
        .oob()
        .formation(order.commanding_formation())
        .is_none_or(|owner| owner.kind() != FormationKind::ArmyCorps)
        || !state
            .front_line_eligible_subordinates(order_id)
            .contains(&formation)
    {
        return None;
    }
    Some(GameCommand::SetFrontLineParticipation {
        issuing_faction: order.owning_faction(),
        order_id,
        formation,
        participating: !order.participating_formations().contains(&formation),
    })
}

pub(crate) fn selected_front_line_accepts_formation(
    tool: &FrontLineToolState,
    state: &ech_sim::GameState,
    formation: FormationId,
) -> bool {
    tool.selected_order().is_some_and(|order_id| {
        front_line_participation_command(state, order_id, formation).is_some()
    })
}

fn eligible_front_line_assignment(
    state: &ech_sim::GameState,
    order_id: FrontLineOrderId,
    coordinate: MicroHexCoord,
    hovered_hqs: &[(ech_sim::UnitId, FormationId)],
    cycle: &mut FrontLineAssignmentCycle,
) -> Option<GameCommand> {
    let eligible = state.front_line_eligible_subordinates(order_id);
    let candidates = hovered_hqs
        .iter()
        .copied()
        .filter(|(_, formation)| eligible.contains(formation))
        .collect::<Vec<_>>();
    let (_, formation) = cycle.next(order_id, coordinate, &candidates)?;
    front_line_participation_command(state, order_id, formation)
}

#[allow(clippy::too_many_arguments)]
fn handle_front_line_assignment_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    panel: Res<OobPanelState>,
    blockers: FrontLinePointerBlockers,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
    tool: Res<FrontLineToolState>,
    mut capture: ResMut<FrontLinePointerCapture>,
    mut assignment_cycle: ResMut<FrontLineAssignmentCycle>,
    mut queue: ResMut<CommandQueue>,
    mut context: FrontLineSelectionContext,
    mut feedback: ResMut<crate::selection::ContextualOrderFeedback>,
) {
    if capture.assignment_consumed {
        capture.active = true;
        if !mouse.pressed(MouseButton::Left) && !mouse.just_released(MouseButton::Left) {
            capture.assignment_consumed = false;
            capture.active = false;
        }
        return;
    }
    if tool.blocks_map_orders()
        || !mouse.just_pressed(MouseButton::Left)
        || !control_pressed(&keyboard)
    {
        return;
    }
    let Some(order_id) = tool.selected_order() else {
        return;
    };
    let Some(order) = simulation.state().front_line_order(order_id) else {
        return;
    };
    let owner = order.commanding_formation();
    if simulation
        .state()
        .oob()
        .formation(owner)
        .is_none_or(|formation| formation.kind() != FormationKind::ArmyCorps)
    {
        return;
    }
    let Some(window) = windows.single().ok() else {
        return;
    };
    let cursor = window.cursor_position();
    let ui = front_line_ui_context(window, ui_scale.as_deref());
    if front_line_pointer_is_blocked(cursor, &panel, &blockers, ui) {
        return;
    }
    let hovered_hqs = crate::selection::hovered_formation_hqs(&selection, &simulation);
    if hovered_hqs.is_empty() {
        assignment_cycle.clear();
        return;
    }
    let Some(coordinate) = selection.hovered() else {
        assignment_cycle.clear();
        return;
    };

    // A Corps-line Ctrl-click on an HQ is assignment input, never ordinary
    // multi-selection, line selection, or combat-marker input.
    capture.active = true;
    capture.assignment_consumed = true;
    focus_front_line_context(
        owner,
        FrontLineSelectionTargets {
            combat: &mut context.combat,
            formations: &mut context.formations,
            selection: &mut selection,
            inspector: &mut context.inspector,
            map_tool: &mut context.map_tool,
            toolbar: &mut context.toolbar,
        },
    );

    let Some(command) = eligible_front_line_assignment(
        simulation.state(),
        order_id,
        coordinate,
        &hovered_hqs,
        &mut assignment_cycle,
    ) else {
        feedback
            .set_front_line("That HQ is not an eligible direct subordinate of the selected Corps.");
        return;
    };
    let GameCommand::SetFrontLineParticipation {
        formation,
        participating,
        ..
    } = command
    else {
        return;
    };
    queue.push(command);
    feedback.set_front_line(if participating {
        format!("Queued frontline assignment for formation {formation}.")
    } else {
        format!("Queued frontline removal for formation {formation}.")
    });
}

/// Winit can deliver a complete drag followed by a hover in a single update.
/// Keep both button positions and the modifiers held when the stroke started.
#[derive(SystemParam)]
struct StrokeInput<'w, 's> {
    messages: Option<Res<'w, Messages<bevy::window::WindowEvent>>>,
    reader: Local<'s, bevy::ecs::message::MessageCursor<bevy::window::WindowEvent>>,
    last: Local<'s, Option<(Entity, Vec2)>>,
    control: Local<'s, [bool; 2]>,
}

#[derive(Default)]
struct StrokeFrame {
    press: Option<Vec2>,
    release: Option<Vec2>,
    connected: Option<bool>,
    excursion: f32,
    interrupted: bool,
}

impl StrokeInput<'_, '_> {
    fn read(&mut self, window: Entity) -> StrokeFrame {
        use bevy::window::WindowEvent;
        let mut frame = StrokeFrame::default();
        let Some(messages) = self.messages.as_deref() else {
            return frame;
        };
        for event in self.reader.read(messages) {
            match event {
                WindowEvent::CursorMoved(moved) if moved.window == window => {
                    *self.last = Some((window, moved.position));
                    if frame.release.is_none()
                        && let Some(origin) = frame.press
                    {
                        frame.excursion = frame.excursion.max(origin.distance(moved.position));
                    }
                }
                WindowEvent::CursorLeft(left) if left.window == window => *self.last = None,
                WindowEvent::WindowFocused(focus) if focus.window == window && !focus.focused => {
                    *self.last = None;
                    *self.control = [false; 2];
                    frame = StrokeFrame {
                        interrupted: true,
                        ..default()
                    };
                }
                WindowEvent::KeyboardInput(key) if key.window == window => match key.key_code {
                    KeyCode::ControlLeft => self.control[0] = key.state.is_pressed(),
                    KeyCode::ControlRight => self.control[1] = key.state.is_pressed(),
                    _ => {}
                },
                WindowEvent::MouseButtonInput(button)
                    if button.window == window && button.button == MouseButton::Left =>
                {
                    let point = self
                        .last
                        .filter(|(id, _)| *id == window)
                        .map(|(_, pos)| pos);
                    if button.state.is_pressed() {
                        frame.press = point;
                        frame.connected = Some(self.control.contains(&true));
                        frame.release = None;
                        frame.excursion = 0.;
                    } else {
                        frame.release = point;
                    }
                }
                _ => {}
            }
        }
        frame
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_front_line_map_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Option<Res<ButtonInput<KeyCode>>>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut stroke: StrokeInput,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    panel: Res<OobPanelState>,
    blockers: FrontLinePointerBlockers,
    simulation: Res<SimulationResource>,
    mut projections: ResMut<EffectiveFrontLineCache>,
    mut stroke_boundary: ResMut<FrontLineStrokeBoundaryCache>,
    mut tool: ResMut<FrontLineToolState>,
    mut capture: ResMut<FrontLinePointerCapture>,
    mut map_selection: ResMut<MapSelection>,
    mut context: FrontLineSelectionContext,
) {
    let Ok((entity, window)) = windows.single() else {
        return;
    };
    let StrokeFrame {
        press,
        release,
        connected,
        excursion,
        interrupted,
    } = stroke.read(entity);
    if interrupted {
        if tool.stroke_active {
            tool.blocked_release(simulation.state());
        }
        return;
    }
    if capture.assignment_consumed {
        return;
    }
    capture.active = tool.blocks_map_orders();
    let cursor = release
        .filter(|_| capture.active && mouse.just_released(MouseButton::Left))
        .or_else(|| window.cursor_position());
    let ui = front_line_ui_context(window, ui_scale.as_deref());
    let hit_tolerance = front_line_hit_tolerance(ui);
    if tool.blocks_map_orders() {
        tool.refresh_if_needed(simulation.state());
    }
    // Counter faces are transparent in terrain tools. Popups and panels still
    // own their gestures even when the pointer leaves their rectangles.
    if blockers
        .shared_ui
        .as_deref()
        .is_some_and(crate::ui_theme::UiInputCapture::blocks_map_pointer)
        || front_line_pointer_is_blocked(cursor, &panel, &blockers, ui)
    {
        if !mouse.pressed(MouseButton::Left) && tool.stroke_active {
            tool.blocked_release(simulation.state());
        }
        return;
    }
    if matches!(tool.mode, ToolMode::Idle) {
        if mouse.just_pressed(MouseButton::Left)
            && let (Some(cursor), Ok((camera, camera_transform))) = (cursor, cameras.single())
            && let Some(hit) = ranked_front_line_hit(
                simulation.state(),
                &mut projections,
                camera,
                camera_transform,
                cursor,
                hit_tolerance,
                preferred_order(simulation.state(), &tool, context.formations.selected()),
            )
        {
            select_front_line_order(
                hit.order_id,
                &mut tool,
                simulation.state(),
                FrontLineSelectionTargets {
                    combat: &mut context.combat,
                    formations: &mut context.formations,
                    selection: &mut map_selection,
                    inspector: &mut context.inspector,
                    map_tool: &mut context.map_tool,
                    toolbar: &mut context.toolbar,
                },
            );
            let component = hit.edge.and_then(|edge| {
                projections
                    .entries
                    .get(&hit.order_id)?
                    .topology
                    .as_ref()?
                    .components
                    .iter()
                    .find(|c| c.edges.contains(&edge))
                    .map(|c| c.id)
            });
            tool.select_component(component);
            capture.active = true;
        }
        return;
    }
    let pressed = mouse.just_pressed(MouseButton::Left);
    let released = mouse.just_released(MouseButton::Left);
    if pressed && press.is_some() && front_line_pointer_is_blocked(press, &panel, &blockers, ui) {
        return;
    }
    if pressed {
        tool.begin_boundary_stroke();
    }
    let mut valid = false;
    if should_sample_boundary_stroke(
        tool.stroke_active,
        mouse.pressed(MouseButton::Left),
        released,
    ) && let (Some(cursor), Some(faction), Ok((camera, global))) =
        (cursor, tool.faction, cameras.single())
        && simulation.can_command_faction(faction)
    {
        let state = simulation.state();
        stroke_boundary.incident_edges(state, faction);
        let radius = snap::drawing_radius(camera, global, cursor, hit_tolerance);
        let connected = pressed
            && connected.unwrap_or_else(|| keyboard.as_deref().is_some_and(control_pressed));
        let origin = press.filter(|_| pressed).unwrap_or(cursor);
        if pressed {
            tool.note_pointer_excursion(excursion, radius);
        }
        if pressed
            && !connected
            && !tool.preview.is_empty()
            && let Some(handle) =
                snap::handle_at(state, &tool.preview, camera, global, origin, hit_tolerance)
        {
            tool.grab_handle(handle, origin);
        }
        if origin != cursor && !tool.handle_at_rest(origin, hit_tolerance * 0.45) {
            tool.sample_pointer(
                state,
                &stroke_boundary,
                origin,
                radius,
                connected,
                false,
                |position| {
                    stroke_boundary
                        .bins
                        .nearest(camera, global, position, radius)
                },
            );
        }
        if tool.handle_at_rest(cursor, hit_tolerance * 0.45) {
            valid = true;
        } else {
            valid = tool.sample_pointer(
                state,
                &stroke_boundary,
                cursor,
                radius,
                connected,
                released,
                |position| {
                    stroke_boundary
                        .bins
                        .nearest(camera, global, position, radius)
                },
            );
        }
    }
    if (released || !mouse.pressed(MouseButton::Left)) && tool.stroke_active {
        tool.finish_pointer_stroke(simulation.state(), valid);
    }
}

fn front_line_hit_tolerance(ui: crate::ui_theme::UiScaleContext) -> f32 {
    ui.ui_to_screen(Vec2::splat(12.0))
        .map_or(12.0, |size| size.x)
}

const fn should_sample_boundary_stroke(
    stroke_active: bool,
    left_pressed: bool,
    left_just_released: bool,
) -> bool {
    stroke_active && (left_pressed || left_just_released)
}

fn select_front_line_order(
    order_id: FrontLineOrderId,
    tool: &mut FrontLineToolState,
    state: &ech_sim::GameState,
    targets: FrontLineSelectionTargets<'_>,
) {
    tool.select_order(Some(order_id));
    if let Some(order) = state.front_line_order(order_id) {
        focus_front_line_context(order.commanding_formation(), targets);
    } else {
        targets.formations.clear();
        targets.selection.clear_units();
        *targets.map_tool = crate::toolbar::ActiveMapTool::None;
        targets
            .toolbar
            .activate(crate::toolbar::ToolbarContext::FrontLineSelection);
    }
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

#[cfg(test)]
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

/// Interpolates pointer samples on the exact boundary-vertex graph, then erases
/// revisited vertices before validating the provisional edge chain. Sampling an
/// earlier edge directly retains the prefix through that edge.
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

    let mut vertices = authored_boundary_vertices(current)?;
    // A single edge has no established stroke direction. Both ends can seed
    // the first extension; ordered exact identities break equal-distance ties.
    let starts = if current.len() == 1 {
        vertices.clone()
    } else {
        vec![*vertices.last()?]
    };
    let target_endpoints = target.physical_edge()?.endpoints();
    let mut queue = VecDeque::from(starts.clone());
    let mut visited = starts.iter().copied().collect::<BTreeSet<_>>();
    let mut predecessors = BTreeMap::<BoundaryEndpoint, BoundaryEndpoint>::new();
    let mut reached = None;
    while let Some(vertex) = queue.pop_front() {
        if visited.len() > authoring::SEARCH_LIMIT {
            return None;
        }
        if target_endpoints.contains(&vertex) {
            reached = Some(vertex);
            break;
        }
        for edge in incident.get(&vertex).into_iter().flatten().copied() {
            if edge == target {
                continue;
            }
            let next = other_boundary_endpoint(edge, vertex)?;
            if visited.insert(next) {
                predecessors.insert(next, vertex);
                queue.push_back(next);
            }
        }
    }
    let reached = reached?;
    let mut extension = vec![other_boundary_endpoint(target, reached)?, reached];
    let mut vertex = reached;
    while let Some(previous) = predecessors.get(&vertex).copied() {
        extension.push(previous);
        vertex = previous;
    }
    extension.reverse();
    if vertices.last() != Some(&vertex) {
        vertices.reverse();
    }
    let canonical =
        ech_core::loop_erased_path(vertices.into_iter().chain(extension.into_iter().skip(1)));
    let candidate = canonical
        .windows(2)
        .map(|pair| {
            incident
                .get(&pair[0])?
                .iter()
                .copied()
                .find(|edge| other_boundary_endpoint(*edge, pair[0]) == Some(pair[1]))
        })
        .collect::<Option<Vec<_>>>()?;
    // An empty result signals closure. The live tool retains the prior chain.
    (candidate.is_empty() || ech_sim::validate_front_line_edges(state, faction, &candidate).is_ok())
        .then_some(candidate)
}

fn other_boundary_endpoint(
    edge: FrontLineEdge,
    vertex: BoundaryEndpoint,
) -> Option<BoundaryEndpoint> {
    let [first, second] = edge.physical_edge()?.endpoints();
    if vertex == first {
        Some(second)
    } else if vertex == second {
        Some(first)
    } else {
        None
    }
}

/// Recovers the direction of a validated authored edge chain without using
/// rendered positions. An isolated first edge uses canonical endpoint order.
fn authored_boundary_vertices(edges: &[FrontLineEdge]) -> Option<Vec<BoundaryEndpoint>> {
    let first = *edges.first()?;
    let [mut start, mut head] = first.physical_edge()?.endpoints();
    if let Some(next) = edges.get(1)
        && next.physical_edge()?.endpoints().contains(&start)
    {
        std::mem::swap(&mut start, &mut head);
    }
    let mut vertices = vec![start, head];
    for edge in edges.iter().skip(1).copied() {
        head = other_boundary_endpoint(edge, head)?;
        vertices.push(head);
    }
    Some(vertices)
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
    overview: Option<Res<crate::overview::Overview>>,
    tool: Res<FrontLineToolState>,
    materials: Res<FrontLineMaterials>,
    mut projections: ResMut<EffectiveFrontLineCache>,
    mut cache: ResMut<FrontLineRenderCache>,
    mut diagnostics: ResMut<FrontLineRenderDiagnostics>,
    mut layers: ResMut<FrontLineLayers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility), With<LayerKind>>,
) {
    projections.prune_deleted_orders(simulation.state());
    let deployment_revisions = simulation
        .state()
        .front_line_orders()
        .filter(|order| order.is_active())
        .map(|order| (order.id(), order.deployment().revision()))
        .collect::<Vec<_>>();
    let presentation_stamps = simulation
        .state()
        .front_line_orders()
        .filter(|order| order.is_active())
        .map(|order| {
            projections.result(simulation.state(), order.id());
            (
                order.id(),
                projections
                    .entries
                    .get(&order.id())
                    .map(|entry| entry.presented_stamp),
            )
        })
        .collect::<Vec<_>>();
    let projection_revisions = presentation_stamps
        .iter()
        .map(|(id, stamp)| (*id, stamp.and_then(|stamp| stamp.projection_revision)))
        .collect();
    let effective_generations = presentation_stamps
        .iter()
        .map(|(id, stamp)| (*id, stamp.and_then(|stamp| stamp.effective_generation)))
        .collect();
    let owner_inputs = simulation
        .state()
        .front_line_orders()
        .filter(|order| order.is_active())
        .map(|order| {
            let formation = order.commanding_formation();
            let record = simulation.state().oob().formation(formation).map(|record| {
                (
                    record.faction(),
                    record.kind(),
                    record.is_active(),
                    record.capabilities().is_independently_commandable(),
                    record.hq_unit().is_some() || record.command_host().is_some(),
                )
            });
            FrontLineOwnerRenderInput {
                order_id: order.id(),
                formation,
                record,
            }
        })
        .collect();
    let selected_sector_roster = tool.selected_order.and_then(|order_id| {
        simulation
            .state()
            .front_line_subordinate_roster_signature(order_id)
    });
    let line_stamp = LineRenderStamp {
        order_revision: simulation.state().front_line_revision(),
        artwork: style::FrontArtwork::from_overview(overview.as_deref()),
        offensive_sources: simulation
            .state()
            .front_line_orders()
            .filter_map(|order| {
                let plan = simulation.state().offensive_plan_for_source(order.id())?;
                (plan.execution.phase == ech_sim::OffensiveExecutionPhase::Active
                    && simulation
                        .state()
                        .committed_effective_front_line_result(order.id())
                        .is_some())
                .then_some((order.id(), plan.source_component))
            })
            .collect(),
        projection_revisions,
        effective_generations,
        owner_inputs,
        selected_sector_roster,
        selected: tool.selected_order,
        preview_revision: tool.revision,
        deployment_revisions,
        component_responsibility_revisions: simulation
            .state()
            .front_line_orders()
            .filter_map(|o| {
                simulation
                    .state()
                    .last_committed_frontage_presentation(o.id())
                    .map(|t| (o.id(), t.responsibility_revision))
            })
            .collect(),
    };
    let coverage_inputs_changed = cache.line_stamp.as_ref().is_none_or(|previous| {
        previous.order_revision != line_stamp.order_revision
            || previous.projection_revisions != line_stamp.projection_revisions
            || previous.effective_generations != line_stamp.effective_generations
            || previous.deployment_revisions != line_stamp.deployment_revisions
    });
    let line_geometry_inputs_changed = cache.line_stamp.as_ref().is_none_or(|previous| {
        previous.order_revision != line_stamp.order_revision
            || previous.artwork != line_stamp.artwork
            || previous.offensive_sources != line_stamp.offensive_sources
            || previous.component_responsibility_revisions
                != line_stamp.component_responsibility_revisions
            || previous.projection_revisions != line_stamp.projection_revisions
            || previous.effective_generations != line_stamp.effective_generations
            || previous.owner_inputs != line_stamp.owner_inputs
            || previous.selected_sector_roster != line_stamp.selected_sector_roster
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
            let effective = projections.displayed_result(simulation.state(), order.id());
            if simulation
                .state()
                .committed_effective_front_line_result(order.id())
                .is_none()
                && let Some(level) = cache.coverage_levels.get(&order.id())
            {
                next_levels.insert(order.id(), *level);
                continue;
            }
            next_levels.insert(
                order.id(),
                effective
                    .as_ref()
                    .and_then(|effective| {
                        simulation
                            .state()
                            .front_line_coverage_for_effective(order.id(), effective)
                    })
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
            if simulation
                .state()
                .committed_effective_front_line_result(order_id)
                .is_none()
            {
                continue;
            }
            let effective = projections.displayed_result(simulation.state(), order_id);
            let next = effective
                .as_ref()
                .and_then(|effective| {
                    simulation
                        .state()
                        .front_line_coverage_for_effective(order_id, effective)
                })
                .and_then(|coverage| coverage.level());
            if cache.coverage_levels.get(&order_id).copied().flatten() != next {
                cache.coverage_levels.insert(order_id, next);
                coverage_changed = true;
            }
        }
    }
    if line_geometry_inputs_changed || coverage_changed {
        cache.rendered_edges.clear();
        let mut grouped = BTreeMap::<LayerKind, Vec<FrontLineWorldEdge>>::new();
        let mut warnings = BTreeMap::<LayerKind, Vec<FrontLineWorldEdge>>::new();
        for order in simulation
            .state()
            .front_line_orders()
            .filter(|order| order.is_active())
        {
            match projections.displayed_result(simulation.state(), order.id()) {
                Some(EffectiveFrontLineResult::Resolved {
                    edges: primary_edges,
                    ..
                }) => {
                    let edges = projections
                        .entries
                        .get(&order.id())
                        .and_then(|entry| entry.topology.as_ref())
                        .map(|topology| {
                            topology
                                .components
                                .iter()
                                .flat_map(|c| c.edges.iter().copied())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_else(|| primary_edges.clone());
                    let Some(segments) = projections
                        .displayed_world_edges(simulation.state(), order.id())
                        .map(<[_]>::to_vec)
                    else {
                        warn!(
                            "Frontline {} has no complete presentation geometry",
                            order.id()
                        );
                        continue;
                    };
                    let ownership = if order.owning_faction() == FactionId::SideA {
                        LayerKind::SideAOwnership
                    } else {
                        LayerKind::SideBOwnership
                    };
                    grouped
                        .entry(LayerKind::Casing)
                        .or_default()
                        .extend(segments.iter().copied());
                    grouped
                        .entry(ownership)
                        .or_default()
                        .extend(segments.iter().copied());
                    // Reuse the exact displayed generation, including a retained
                    // historical batch. The tint describes shape, never permission.
                    if let Some(entry) = projections.entries.get(&order.id())
                        && let Some(parts) = component_spans(entry)
                    {
                        for (component, span) in parts {
                            if entry.stamp == entry.presented_stamp
                                && component.kind == ech_sim::FrontComponentKind::Open
                                && entry.topology.as_ref().and_then(|t| t.primary)
                                    == Some(component.id)
                                && line_stamp.offensive_sources.iter().any(|(id, primary)| {
                                    *id == order.id()
                                        && (*primary).or_else(|| {
                                            entry.topology.as_ref().and_then(|t| t.primary)
                                        }) == Some(component.id)
                                })
                            {
                                grouped
                                    .entry(LayerKind::OffensiveMarks)
                                    .or_default()
                                    .extend(line_stamp.artwork.sampled(span));
                            }
                            let layer = if component.kind == ech_sim::FrontComponentKind::Closed {
                                LayerKind::ClosedContact
                            } else if entry.topology.as_ref().and_then(|t| t.primary)
                                != Some(component.id)
                            {
                                LayerKind::SecondaryContact
                            } else {
                                continue;
                            };
                            grouped
                                .entry(layer)
                                .or_default()
                                .extend(line_stamp.artwork.sampled(span));
                        }
                    }
                    cache.rendered_edges.insert(
                        order.id(),
                        edges
                            .iter()
                            .zip(&segments)
                            .filter(|(_, segment)| {
                                segment.start.distance_squared(segment.end) > f32::EPSILON
                            })
                            .map(|(edge, _)| *edge)
                            .collect(),
                    );
                    let coverage = cache
                        .coverage_levels
                        .get(&order.id())
                        .copied()
                        .flatten()
                        .unwrap_or(FrontLineCoverageLevel::Red);
                    // Army has no Battalion roster: its child Corps supply coverage.
                    if simulation.state().army_delegation(order.id()).is_none() {
                        let marks = grouped.entry(coverage_layer(coverage)).or_default();
                        if let Some(parts) = projections
                            .entries
                            .get(&order.id())
                            .and_then(component_spans)
                        {
                            for (_, span) in parts {
                                marks.extend(line_stamp.artwork.sampled(span));
                            }
                        } else {
                            marks.extend(line_stamp.artwork.sampled(&segments));
                        }
                    }
                    if tool.selected_order == Some(order.id()) {
                        if projections
                            .entries
                            .get(&order.id())
                            .is_some_and(|entry| entry.stamp == entry.presented_stamp)
                        {
                            let partition = simulation
                                .state()
                                .front_line_subordinate_sector_partition_for_effective(
                                    order.id(),
                                    &EffectiveFrontLineResult::Resolved {
                                        order_id: order.id(),
                                        edges: primary_edges.clone(),
                                    },
                                )
                                .and_then(Result::ok);
                            if let Some(entry) = projections.entries.get_mut(&order.id()) {
                                entry.partition = partition;
                            }
                        }
                        if let Some(entry) = projections.entries.get(&order.id()) {
                            for (index, (_, span)) in army_sectors::subordinate_spans(entry)
                                .into_iter()
                                .enumerate()
                            {
                                let layer = if index % 2 == 0 {
                                    LayerKind::CorpsSectorEven
                                } else {
                                    LayerKind::CorpsSectorOdd
                                };
                                grouped.entry(layer).or_default().extend(span);
                            }
                        }
                        let selected_edges = tool
                            .selected_component
                            .and_then(|id| {
                                projections
                                    .entries
                                    .get(&order.id())?
                                    .topology
                                    .as_ref()?
                                    .component(id)
                            })
                            .map(|c| c.edges.as_slice());
                        grouped
                            .entry(LayerKind::SelectedOutline)
                            .or_default()
                            .extend(edges.iter().zip(segments).filter_map(|(edge, segment)| {
                                selected_edges
                                    .is_none_or(|selected| selected.contains(edge))
                                    .then_some(segment)
                            }));
                    }
                }
                Some(EffectiveFrontLineResult::Unresolved { .. }) | None => {
                    let kind = if tool.selected_order == Some(order.id()) {
                        LayerKind::SelectedUnresolvedWarning
                    } else {
                        LayerKind::UnresolvedWarning
                    };
                    if let Some(segments) =
                        projections.displayed_world_edges(simulation.state(), order.id())
                    {
                        warnings
                            .entry(kind)
                            .or_default()
                            .extend(segments.iter().copied());
                    }
                }
            }
        }
        let preview = front_line_world_chain(simulation.state(), &tool.preview).unwrap_or_default();
        let mut invalid = front_line_world_chain(simulation.state(), tool.invalid_edge.as_slice())
            .unwrap_or_default();
        cache.draft_segments.clone_from(&preview);
        if tool.preview_invalid() {
            invalid.extend(preview);
        } else {
            grouped.insert(LayerKind::Preview, preview);
        }
        grouped.insert(LayerKind::InvalidPreview, invalid);
        for kind in [
            LayerKind::Casing,
            LayerKind::OffensiveMarks,
            LayerKind::SideAOwnership,
            LayerKind::SideBOwnership,
            LayerKind::CoverageBlue,
            LayerKind::CoverageGreen,
            LayerKind::CoverageYellow,
            LayerKind::CoverageOrange,
            LayerKind::CoverageRed,
            LayerKind::CorpsSectorEven,
            LayerKind::CorpsSectorOdd,
            LayerKind::ClosedContact,
            LayerKind::SecondaryContact,
            LayerKind::SelectedOutline,
            LayerKind::UnresolvedWarning,
            LayerKind::SelectedUnresolvedWarning,
            LayerKind::Preview,
            LayerKind::InvalidPreview,
        ] {
            let edges: &[FrontLineWorldEdge] = grouped.get(&kind).map_or(&[], Vec::as_slice);
            let geometry = match kind {
                LayerKind::Casing => front_line_world_rail_geometry(
                    edges,
                    line_stamp.artwork.casing_width(),
                    SELECTED_OUTLINE_CLEARANCE + 0.003,
                    false,
                ),
                LayerKind::SideAOwnership | LayerKind::SideBOwnership => {
                    front_line_world_rail_geometry(
                        edges,
                        line_stamp.artwork.face_width(),
                        OWNERSHIP_RAIL_CLEARANCE,
                        false,
                    )
                }
                LayerKind::OffensiveMarks => {
                    style::direction_marks(edges, line_stamp.artwork, true)
                }
                LayerKind::CoverageBlue
                | LayerKind::CoverageGreen
                | LayerKind::CoverageYellow
                | LayerKind::CoverageOrange
                | LayerKind::CoverageRed => {
                    style::direction_marks(edges, line_stamp.artwork, false)
                }
                LayerKind::CorpsSectorEven | LayerKind::CorpsSectorOdd => {
                    front_line_world_rail_geometry(
                        edges,
                        CORPS_SECTOR_RAIL_WIDTH,
                        CORPS_SECTOR_RAIL_CLEARANCE,
                        false,
                    )
                }
                LayerKind::ClosedContact | LayerKind::SecondaryContact => style::component_marks(
                    edges,
                    line_stamp.artwork,
                    kind == LayerKind::ClosedContact,
                ),
                LayerKind::SelectedOutline => front_line_world_rail_geometry(
                    edges,
                    line_stamp.artwork.selection_width(),
                    SELECTED_OUTLINE_CLEARANCE,
                    false,
                ),
                LayerKind::UnresolvedWarning | LayerKind::SelectedUnresolvedWarning => {
                    front_line_world_warning_geometry(
                        warnings.get(&kind).map_or(&[], Vec::as_slice),
                    )
                }
                LayerKind::Preview | LayerKind::InvalidPreview => front_line_world_rail_geometry(
                    edges,
                    PREVIEW_RAIL_WIDTH,
                    PREVIEW_CLEARANCE,
                    true,
                ),
                LayerKind::AssignedAligned
                | LayerKind::AssignedMoving
                | LayerKind::AssignedUnavailable
                | LayerKind::AuditLocal
                | LayerKind::AuditCommitted
                | LayerKind::AuditOmitted => GeneratedGeometry::Empty,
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

    let presented_stamp = tool
        .selected_order
        .and_then(|id| projections.entries.get(&id))
        .map(|entry| entry.presented_stamp);
    let selected_projection_revision = presented_stamp.and_then(|stamp| stamp.projection_revision);
    let selected_effective_generation =
        presented_stamp.and_then(|stamp| stamp.effective_generation);
    let retain_markers = tool.selected_order.is_some_and(|id| {
        simulation
            .state()
            .committed_effective_front_line_result(id)
            .is_none()
            || projections.entries.get(&id).is_some_and(|entry| {
                entry.stamp.effective_generation != entry.presented_stamp.effective_generation
            })
    });
    let selected_deployment_revision = tool.selected_order.and_then(|order_id| {
        simulation
            .state()
            .front_line_order(order_id)
            .map(|order| order.deployment().revision())
    });
    let marker_identity_changed = cache.marker_stamp.as_ref().is_none_or(|stamp| {
        stamp.selected != tool.selected_order
            || stamp.projection_revision != selected_projection_revision
            || stamp.effective_generation != selected_effective_generation
            || stamp.deployment_revision != selected_deployment_revision
    });
    let relevant_assigned_unit_changed = invalidations
        .changed_units()
        .iter()
        .any(|unit_id| cache.selected_unit_ids.binary_search(unit_id).is_ok());
    if retain_markers {
        if marker_identity_changed {
            for kind in [
                LayerKind::AssignedAligned,
                LayerKind::AssignedMoving,
                LayerKind::AssignedUnavailable,
            ] {
                let geometry = tool
                    .selected_order
                    .and_then(|id| projections.entries.get(&id))
                    .and_then(|entry| entry.marker_geometry.get(&kind))
                    .cloned()
                    .unwrap_or(GeneratedGeometry::Empty);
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
            cache.marker_stamp = Some(MarkerRenderStamp {
                selected: tool.selected_order,
                projection_revision: selected_projection_revision,
                effective_generation: selected_effective_generation,
                deployment_revision: selected_deployment_revision,
                units: Vec::new(),
            });
            cache.marker_rebuild_count = cache.marker_rebuild_count.saturating_add(1);
        }
    } else if marker_identity_changed || relevant_assigned_unit_changed {
        let selected_effective_resolved = tool.selected_order.is_some_and(|order_id| {
            matches!(
                projections.result(simulation.state(), order_id),
                Some(EffectiveFrontLineResult::Resolved { .. })
            )
        });
        let deployments = if selected_effective_resolved {
            tool.selected_order.map_or_else(Vec::new, |order_id| {
                simulation.state().front_line_deployment_units(order_id)
            })
        } else {
            Vec::new()
        };
        let marker_stamp = MarkerRenderStamp {
            selected: tool.selected_order,
            projection_revision: selected_projection_revision,
            effective_generation: selected_effective_generation,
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
        let marker_geometry_changed = marker_identity_changed
            || cache.marker_stamp.as_ref().is_none_or(|previous| {
                previous.selected != marker_stamp.selected || previous.units != marker_stamp.units
            });
        if marker_geometry_changed {
            for kind in [
                LayerKind::AssignedAligned,
                LayerKind::AssignedMoving,
                LayerKind::AssignedUnavailable,
            ] {
                let geometry =
                    assigned_unit_marker_geometry(simulation.state(), &deployments, kind);
                if let Some(entry) = tool
                    .selected_order
                    .and_then(|id| projections.entries.get_mut(&id))
                {
                    entry.marker_geometry.insert(kind, geometry.clone());
                }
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
            cache.marker_rebuild_count = cache.marker_rebuild_count.saturating_add(1);
        }
        cache.marker_stamp = Some(marker_stamp);
    }
    diagnostics.set_if_neq(FrontLineRenderDiagnostics {
        effective_geometry_rebuilds: projections.recomputation_count,
        line_mesh_rebuilds: cache.line_rebuild_count,
        marker_rebuilds: cache.marker_rebuild_count,
        pending_retained: projections
            .entries
            .values()
            .filter(|entry| {
                entry.result.is_none()
                    && matches!(
                        entry.presented_result,
                        Some(EffectiveFrontLineResult::Resolved { .. })
                    )
            })
            .count(),
        conversion_failures: projections.conversion_failures,
        visible_layers: diagnostics.visible_layers,
        camera_visible_layers: diagnostics.camera_visible_layers,
    });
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
                    bevy::light::NotShadowCaster,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FrontLineHoverHit {
    order_id: FrontLineOrderId,
    edge: Option<FrontLineEdge>,
    unresolved_reason: Option<EffectiveFrontLineUnresolvedReason>,
}

fn preferred_order(
    state: &ech_sim::GameState,
    tool: &FrontLineToolState,
    formation: Option<FormationId>,
) -> Option<FrontLineOrderId> {
    formation
        .and_then(|f| state.front_line_order_for_formation(f))
        .map(|order| order.id())
        .or(tool.selected_order())
}

#[cfg(test)]
fn front_line_hover_at_cursor(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cursor: Vec2,
    threshold: f32,
) -> Option<FrontLineHoverHit> {
    ranked_front_line_hit(
        state,
        projections,
        camera,
        camera_transform,
        cursor,
        threshold,
        None,
    )
}

fn ranked_front_line_hit(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cursor: Vec2,
    threshold: f32,
    preferred: Option<FrontLineOrderId>,
) -> Option<FrontLineHoverHit> {
    let mut candidates = Vec::new();
    for order in state.front_line_orders().filter(|order| order.is_active()) {
        let (edges, unresolved_reason) = match projections.displayed_result(state, order.id()) {
            Some(EffectiveFrontLineResult::Resolved { edges, .. }) => {
                let all = projections
                    .entries
                    .get(&order.id())
                    .and_then(|e| e.topology.as_ref())
                    .map(|t| {
                        t.components
                            .iter()
                            .flat_map(|c| c.edges.iter().copied())
                            .collect()
                    })
                    .unwrap_or(edges);
                (all, None)
            }
            Some(EffectiveFrontLineResult::Unresolved { reason, .. }) => {
                (order.reference_edges().to_vec(), Some(reason))
            }
            None => (order.reference_edges().to_vec(), None),
        };
        let Some(segments) = projections.displayed_world_edges(state, order.id()) else {
            continue;
        };
        for (edge, segment) in edges.into_iter().zip(segments.iter().copied()) {
            let (start, end) = segment.world_segment(COVERAGE_RAIL_CLEARANCE);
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
            candidates.push((
                distance,
                FrontLineHoverHit {
                    order_id: order.id(),
                    edge: Some(edge),
                    unresolved_reason,
                },
            ));
        }
    }
    // Coincident Army and Corps rails share exact edges. Rank only within
    // one screen pixel of the closest visible line, never across a real gap.
    let nearest = candidates
        .iter()
        .map(|(d, _)| *d)
        .filter(|d| d.is_finite())
        .min_by(f32::total_cmp)?;
    candidates
        .into_iter()
        .filter(|(d, _)| *d <= nearest + 1.)
        .min_by(|(da, a), (db, b)| {
            let rank = |hit: &FrontLineHoverHit| {
                (
                    Some(hit.order_id) != preferred,
                    state.delegating_army_source(hit.order_id).is_some(),
                )
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| da.total_cmp(db))
                .then_with(|| (a.order_id, a.edge).cmp(&(b.order_id, b.edge)))
        })
        .map(|(_, hit)| hit)
}

/// Native renderer probe. Aim at the middle of a real delegated rail, leaving
/// the regular input recognizer to perform the production hit test.
pub(crate) fn probe_assignment_point(world: &mut World) -> Option<Vec2> {
    world.resource_scope(|world, mut projections: Mut<EffectiveFrontLineCache>| {
        let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
        let (camera, transform) = cameras.single(world).ok()?;
        let state = world.resource::<SimulationResource>().state();
        let mut points = Vec::new();
        for line in state
            .front_line_orders()
            .filter(|line| state.delegating_army_source(line.id()).is_some())
        {
            for segment in projections.displayed_world_edges(state, line.id())? {
                let (a, b) = segment.world_segment(COVERAGE_RAIL_CLEARANCE);
                if let Ok(midpoint) = camera.world_to_viewport(transform, a.lerp(b, 0.5)) {
                    points.push(midpoint);
                }
            }
        }
        let centre = camera.logical_viewport_size()? * 0.5;
        points
            .into_iter()
            .min_by(|a, b| a.distance(centre).total_cmp(&b.distance(centre)))
            .map(|point| point / world.resource::<bevy::ui::UiScale>().0)
    })
}

/// Point the assignment chord at the same rendered rail as ordinary selection.
/// Match a coincident Army rail to the Corps responsible for the actual edge.
pub(crate) fn assignment_at_cursor(
    world: &mut World,
    corps: bool,
) -> Option<(FrontLineOrderId, u64, u64)> {
    if !world.contains_resource::<EffectiveFrontLineCache>()
        || world
            .get_resource::<crate::ui_theme::UiInputCapture>()
            .is_some_and(|ui| ui.blocks_map_pointer())
    {
        return None;
    }
    world.resource_scope(|world, mut projections: Mut<EffectiveFrontLineCache>| {
        let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
        let window = world.query_filtered::<&Window, With<PrimaryWindow>>().single(world).ok()?;
        let cursor = window.cursor_position()?;
        let ui = front_line_ui_context(window, world.get_resource::<bevy::ui::UiScale>());
        let (camera, transform) = cameras.single(world).ok()?;
        let state = world.resource::<SimulationResource>().state();
        let hit = ranked_front_line_hit(state, &mut projections, camera, transform, cursor, front_line_hit_tolerance(ui), None)?;
        if hit.unresolved_reason.is_some() { return None; }
        let source = if corps {
            state.delegating_army_source(hit.order_id).unwrap_or(hit.order_id)
        } else if let Some(army) = state.army_delegation(hit.order_id) {
            let edge = hit.edge?;
            army.children.values().copied().find(|&id| {
                matches!(projections.displayed_result(state, id), Some(EffectiveFrontLineResult::Resolved {edges, ..}) if edges.contains(&edge))
            })?
        } else { hit.order_id };
        for id in [hit.order_id, source] {
            let current = projections.result(state, id)?;
            let entry = projections.entries.get(&id)?;
            if !matches!(current, EffectiveFrontLineResult::Resolved { .. })
                || entry.stamp != entry.presented_stamp
                || entry.presented_result.as_ref() != Some(&current) {
                return None;
            }
        }
        let order = state.front_line_order(source)?;
        Some((source, order.revision(), order.participation_revision()))
    })
}

#[cfg(test)]
fn front_line_at_cursor(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    cursor: Vec2,
    threshold: f32,
) -> Option<FrontLineOrderId> {
    front_line_hover_at_cursor(
        state,
        projections,
        camera,
        camera_transform,
        cursor,
        threshold,
    )
    .map(|hit| hit.order_id)
}

#[cfg(test)]
fn front_line_hit_world_segments(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    order: &ech_sim::FrontLineOrder,
) -> Vec<(Vec3, Vec3)> {
    projections
        .displayed_world_edges(state, order.id())
        .unwrap_or_default()
        .iter()
        .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
        .collect()
}

#[cfg(test)]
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

#[cfg(test)]
fn front_line_world_segment(
    state: &ech_sim::GameState,
    edge: FrontLineEdge,
) -> Option<(Vec3, Vec3)> {
    Some(
        front_line_world_chain(state, &[edge])?
            .first()?
            .world_segment(COVERAGE_RAIL_CLEARANCE),
    )
}

#[derive(Clone, Copy, Debug)]
struct FrontLineWorldEdge {
    start: Vec2,
    end: Vec2,
    friendly_direction: Vec2,
    height: f32,
    end_height: f32,
}

impl FrontLineWorldEdge {
    fn world_segment(self, clearance: f32) -> (Vec3, Vec3) {
        (
            Vec3::new(self.start.x, self.height + clearance, self.start.y),
            Vec3::new(self.end.x, self.end_height + clearance, self.end.y),
        )
    }
}

/// Convert an entire generation before publishing any geometry. Shared physical
/// corners use one offset and one terrain height, including at sector boundaries.
/// Independent flat edge ribbons otherwise leave visible gaps on raised terrain.
fn front_line_world_chain(
    state: &ech_sim::GameState,
    edges: &[FrontLineEdge],
) -> Option<Vec<FrontLineWorldEdge>> {
    let mut segments = edges
        .iter()
        .map(|edge| front_line_world_edge(state, *edge, 0.0))
        .collect::<Option<Vec<_>>>()?;
    let mut corners = BTreeMap::<BoundaryEndpoint, (Vec2, f32, u32)>::new();
    for (edge, segment) in edges.iter().zip(&segments) {
        for (endpoint, position) in edge
            .physical_edge()?
            .endpoints()
            .into_iter()
            .zip([segment.start, segment.end])
        {
            let corner = corners
                .entry(endpoint)
                .or_insert((Vec2::ZERO, segment.height, 0));
            corner.0 += position;
            corner.1 = corner.1.max(front_line_corner_height(
                state,
                edge.friendly(),
                endpoint,
                segment.height,
            ));
            corner.2 += 1;
        }
    }
    for (edge, segment) in edges.iter().zip(&mut segments) {
        let [first, second] = edge.physical_edge()?.endpoints();
        let start = corners.get(&first)?;
        let end = corners.get(&second)?;
        segment.start = start.0 / start.2 as f32;
        segment.end = end.0 / end.2 as f32;
        segment.height = start.1;
        segment.end_height = end.1;
    }
    Some(segments)
}

/// A successful converter must supply every edge and identical shared joins.
/// This also rejects precision-collapsed edges instead of publishing broken cycles.
fn complete_front_line_world_chain(
    state: &ech_sim::GameState,
    edges: &[FrontLineEdge],
    convert: fn(&ech_sim::GameState, &[FrontLineEdge]) -> Option<Vec<FrontLineWorldEdge>>,
) -> Option<Vec<FrontLineWorldEdge>> {
    let segments = convert(state, edges)?;
    if segments.len() != edges.len() {
        return None;
    }
    let mut corners = BTreeMap::new();
    for (edge, segment) in edges.iter().zip(&segments) {
        if !segment.start.is_finite()
            || !segment.end.is_finite()
            || !segment.height.is_finite()
            || !segment.end_height.is_finite()
            || segment.start.distance_squared(segment.end) <= f32::EPSILON
        {
            return None;
        }
        let (start, end) = segment.world_segment(0.0);
        for (endpoint, point) in edge
            .physical_edge()?
            .endpoints()
            .into_iter()
            .zip([start, end])
        {
            if corners
                .insert(endpoint, point)
                .is_some_and(|old| old != point)
            {
                return None;
            }
        }
    }
    Some(segments)
}

/// The third incident hex can be higher than both edge tiles, especially at an
/// open responsibility endpoint. Wide join discs must clear that terrain too.
fn front_line_corner_height(
    state: &ech_sim::GameState,
    near: MicroHexCoord,
    endpoint: BoundaryEndpoint,
    floor: f32,
) -> f32 {
    let mut height = floor;
    // Checked individual offsets preserve valid neighbours at coordinate limits.
    for (dq, dr) in [(0, 0), (1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)] {
        let (Some(q), Some(r)) = (near.q().checked_add(dq), near.r().checked_add(dr)) else {
            continue;
        };
        let du = endpoint.u() - 3 * i64::from(q);
        let dv = endpoint.v() - i64::from(q) - 2 * i64::from(r);
        if !matches!(
            (du, dv),
            (2, 0) | (1, 1) | (-1, 1) | (-2, 0) | (-1, -1) | (1, -1)
        ) {
            continue;
        }
        if let Some(tile) = state.map().get(MicroHexCoord::new(q, r)) {
            height = height.max(elevation_to_world_height(tile.elevation()));
        }
    }
    height
}

#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_midpoint(state: &ech_sim::GameState, edge: FrontLineEdge) -> Vec3 {
    let segment = front_line_world_edge(state, edge, PREVIEW_CLEARANCE).unwrap();
    let point = (segment.start + segment.end) * 0.5;
    Vec3::new(point.x, segment.height, point.y)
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
        end_height: height,
    })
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

#[cfg(test)]
fn front_line_rail_geometry(
    state: &ech_sim::GameState,
    edges: &[FrontLineEdge],
    width: f32,
    clearance: f32,
    include_teeth: bool,
) -> GeneratedGeometry {
    let Some(segments) = front_line_world_chain(state, edges) else {
        return GeneratedGeometry::Empty;
    };
    front_line_world_rail_geometry(&segments, width, clearance, include_teeth)
}

fn front_line_world_rail_geometry(
    segments: &[FrontLineWorldEdge],
    width: f32,
    clearance: f32,
    include_teeth: bool,
) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for &segment in segments {
        let segment = FrontLineWorldEdge {
            height: segment.height + clearance,
            end_height: segment.end_height + clearance,
            ..segment
        };
        append_sloped_segment(segment, width, &mut data);
        append_disc(segment.start, segment.height, width * 0.5, &mut data);
        append_disc(segment.end, segment.end_height, width * 0.5, &mut data);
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
        append_triangle(base - half, base + half, tip, segment, data);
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
        | FrontLineUnitDeploymentStatus::NoRoute
        | FrontLineUnitDeploymentStatus::Waiting => LayerKind::AssignedMoving,
        FrontLineUnitDeploymentStatus::Routed | FrontLineUnitDeploymentStatus::Unavailable => {
            LayerKind::AssignedUnavailable
        }
    }
}

fn warning_cross_segments(start: Vec3, end: Vec3) -> Option<[(Vec3, Vec3); 2]> {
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

#[cfg(test)]
fn front_line_warning_geometry(
    state: &ech_sim::GameState,
    references: &[FrontLineEdge],
) -> GeneratedGeometry {
    let Some(segments) = front_line_world_chain(state, references) else {
        return GeneratedGeometry::Empty;
    };
    front_line_world_warning_geometry(&segments)
}

fn front_line_world_warning_geometry(segments: &[FrontLineWorldEdge]) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for &segment in segments {
        append_sloped_segment(
            FrontLineWorldEdge {
                height: segment.height + COVERAGE_RAIL_CLEARANCE,
                end_height: segment.end_height + COVERAGE_RAIL_CLEARANCE,
                ..segment
            },
            WARNING_LINE_WIDTH,
            &mut data,
        );
    }
    if let Some(segments) = segments.first().and_then(|first| {
        let (start, end) = first.world_segment(COVERAGE_RAIL_CLEARANCE);
        warning_cross_segments(start, end)
    }) {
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
    append_sloped_segment(
        FrontLineWorldEdge {
            start,
            end,
            height,
            end_height: height,
            friendly_direction: Vec2::ZERO,
        },
        width,
        data,
    );
}

fn append_sloped_segment(segment: FrontLineWorldEdge, width: f32, data: &mut MeshData) {
    let FrontLineWorldEdge {
        start,
        end,
        height,
        end_height,
        ..
    } = segment;
    let direction = (end - start).normalize_or_zero();
    if direction == Vec2::ZERO {
        return;
    }
    let side = Vec2::new(-direction.y, direction.x) * width * 0.5;
    let Ok(base) = u32::try_from(data.positions.len()) else {
        return;
    };
    for (point, y) in [
        (start - side, height),
        (start + side, height),
        (end + side, end_height),
        (end - side, end_height),
    ] {
        data.positions.push([point.x, y, point.y]);
    }
    data.normals.extend([[0.0, 1.0, 0.0]; 4]);
    data.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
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

fn append_triangle(
    first: Vec2,
    second: Vec2,
    third: Vec2,
    segment: FrontLineWorldEdge,
    data: &mut MeshData,
) {
    let Ok(base) = u32::try_from(data.positions.len()) else {
        return;
    };
    let delta = segment.end - segment.start;
    for point in [first, second, third] {
        let fraction = (point - segment.start).dot(delta) / delta.length_squared();
        let height = segment.height + (segment.end_height - segment.height) * fraction + 0.003;
        data.positions.push([point.x, height, point.y]);
        data.normals.push([0.0, 1.0, 0.0]);
    }
    data.indices.extend([base, base + 1, base + 2]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_layout::SQRT_3;
    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{
        CorpsCreationResult, build_provisional_scenario, install_provisional_front_lines,
        validate_front_line_edges,
    };

    const TEST_VIEWPORT: UVec2 = UVec2::new(1280, 720);

    #[derive(Resource)]
    struct CurrentFrameHover(Option<MicroHexCoord>);

    fn publish_current_frame_hover(
        hover: Res<CurrentFrameHover>,
        mut selection: ResMut<MapSelection>,
    ) {
        selection.set_hovered(hover.0);
    }

    fn state() -> ech_sim::GameState {
        build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn defensive_keyboard_queues_intent_without_mutating_simulation() {
        let mut state = state();
        let edges = four_edge_boundary_chain(&state);
        let source = create_front_line(&mut state, edges);
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<CommandQueue>()
            .init_resource::<FrontLineToolState>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .add_systems(Update, handle_front_line_keyboard);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .selected_order = Some(source);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F5);
        app.update();
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert_eq!(
            commands,
            vec![GameCommand::SetDefensiveIntent {
                issuing_faction: FactionId::SideA,
                source,
                intent: Some(ech_sim::DefensiveIntent::default()),
            }]
        );
    }

    fn boundary_edge_midpoint(state: &ech_sim::GameState, edge: FrontLineEdge) -> Vec2 {
        let segment = front_line_world_edge(state, edge, 0.0)
            .expect("a territorial-boundary edge has presentation geometry");
        (segment.start + segment.end) * 0.5
    }

    fn test_camera(center: Vec2) -> (Camera, Transform, GlobalTransform) {
        let mut projection = OrthographicProjection {
            near: 0.0,
            far: 200.0,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 80.0,
            },
            ..OrthographicProjection::default_3d()
        };
        projection.update(TEST_VIEWPORT.x as f32, TEST_VIEWPORT.y as f32);
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: TEST_VIEWPORT,
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        };
        let transform = Transform::from_translation(Vec3::new(center.x, 100.0, center.y))
            .looking_at(Vec3::new(center.x, 0.0, center.y), Vec3::Z);
        let global = GlobalTransform::from(transform);
        (camera, transform, global)
    }

    fn input_test_app(
        state: ech_sim::GameState,
        camera: Camera,
        transform: Transform,
        global: GlobalTransform,
    ) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(MapSelection::default());
        app.insert_resource(CurrentFrameHover(None));
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(OobPanelState::default());
        app.insert_resource(FrontLineToolState::default());
        app.insert_resource(FrontLinePointerCapture::default());
        app.insert_resource(FrontLineStrokeBoundaryCache::default());
        app.insert_resource(EffectiveFrontLineCache::default());
        app.insert_resource(crate::toolbar::ToolbarState::default());
        app.insert_resource(crate::toolbar::ActiveMapTool::FrontLineDraw);
        app.insert_resource(crate::combat::CombatPanelState::default());
        app.insert_resource(crate::operational_ui::FormationSelection::default());
        app.insert_resource(crate::operational_ui::InspectorState::default());
        let mut window = Window::default();
        window
            .resolution
            .set(TEST_VIEWPORT.x as f32, TEST_VIEWPORT.y as f32);
        let window_entity = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.world_mut()
            .spawn((Camera3d::default(), camera, transform, global));
        app.configure_sets(PostUpdate, (MapHoverResolved, MapToolInputResolved).chain());
        app.add_systems(
            PostUpdate,
            publish_current_frame_hover.in_set(MapHoverResolved),
        );
        app.add_systems(
            PostUpdate,
            handle_front_line_map_input
                .after(MapHoverResolved)
                .in_set(MapToolInputResolved),
        );
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .activate_for_test(FormationId::new(110), FactionId::SideA);
        (app, window_entity)
    }

    fn edge_cursor(camera: &Camera, global: &GlobalTransform, midpoint: Vec2) -> Vec2 {
        camera
            .world_to_viewport(global, Vec3::new(midpoint.x, 0.0, midpoint.y))
            .expect("test boundary is inside the test viewport")
    }

    fn set_test_cursor(app: &mut App, window: Entity, cursor: Vec2) {
        app.world_mut()
            .entity_mut(window)
            .get_mut::<Window>()
            .expect("test window exists")
            .set_physical_cursor_position(Some(bevy::math::DVec2::new(
                cursor.x.into(),
                cursor.y.into(),
            )));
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

    fn four_edge_boundary_chain(state: &ech_sim::GameState) -> Vec<FrontLineEdge> {
        let boundary = state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .to_vec();
        let incident = boundary_incidence(state, FactionId::SideA);
        boundary
            .iter()
            .copied()
            .find_map(|start| {
                boundary.iter().copied().find_map(|target| {
                    let candidate = extend_front_line_stroke(
                        state,
                        FactionId::SideA,
                        &[start],
                        target,
                        &incident,
                    )?;
                    (candidate.len() >= 4).then(|| candidate[..4].to_vec())
                })
            })
            .expect("the demonstration boundary has a four-edge sector")
    }

    fn create_corps_front_line(state: &mut ech_sim::GameState) -> FrontLineOrderId {
        let corps = crate::simulation::create_test_corps(state, FactionId::SideA);
        let edges = four_edge_boundary_chain(state);
        match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps,
            edges,
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        }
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
                candidate.advance_one_tick();
                return (candidate, order_id, reference);
            }
        }
        panic!("the demonstration boundary should contain a local wrap fixture");
    }

    fn unresolved_front_line_fixture() -> (
        ech_sim::GameState,
        FrontLineOrderId,
        Vec<FrontLineEdge>,
        EffectiveFrontLineUnresolvedReason,
    ) {
        let mut state = state();
        let reference = four_edge_boundary_chain(&state);
        let order_id = create_front_line(&mut state, reference.clone());
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state.advance_one_tick();
        let EffectiveFrontLineResult::Unresolved { reason, .. } =
            state.effective_front_line(order_id)
        else {
            panic!("a map with no Side A boundary must leave the authored line unresolved");
        };
        (state, order_id, reference, reason)
    }

    fn render_test_app(state: ech_sim::GameState) -> App {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(FrontLineToolState::default());
        app.insert_resource(PresentationInvalidations::default());
        app.insert_resource(FrontLineLayers::default());
        app.insert_resource(FrontLineRenderCache::default());
        app.insert_resource(FrontLineRenderDiagnostics::default());
        app.insert_resource(EffectiveFrontLineCache::default());
        app.insert_resource(Assets::<Mesh>::default());
        app.init_resource::<Assets<StandardMaterial>>();
        app.add_systems(Startup, setup_front_line_materials);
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

    fn layer_is_visible(app: &App, kind: LayerKind) -> bool {
        let Some(entity) = app
            .world()
            .resource::<FrontLineLayers>()
            .0
            .get(&kind)
            .and_then(ManagedMeshLayer::entity)
        else {
            return false;
        };
        app.world()
            .get::<Visibility>(entity)
            .is_some_and(|visibility| *visibility == Visibility::Visible)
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
    fn map_input_consumes_hover_published_in_the_current_frame() {
        let state = state();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let midpoint = boundary_edge_midpoint(&state, edge);
        let (camera, transform, global) = test_camera(midpoint);
        let cursor = edge_cursor(&camera, &global, midpoint);
        let (mut app, window) = input_test_app(state, camera, transform, global);
        set_test_cursor(&mut app, window, cursor);
        app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(edge.friendly());
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);

        app.update();

        let tool = app.world().resource::<FrontLineToolState>();
        assert_eq!(tool.preview, [edge]);
        assert!(tool.stroke_active);
        assert_eq!(
            app.world().resource::<MapSelection>().hovered(),
            Some(edge.friendly())
        );
    }

    #[test]
    fn shared_ui_surface_above_frontline_blocks_world_selection() {
        let mut state = state();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order = create_front_line(&mut state, vec![edge]);
        let before = state.clone();
        let midpoint = boundary_edge_midpoint(&state, edge);
        let (camera, transform, global) = test_camera(midpoint);
        let cursor = edge_cursor(&camera, &global, midpoint);
        let (mut app, window) = input_test_app(state, camera, transform, global);
        set_test_cursor(&mut app, window, cursor);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .cancel();
        app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(edge.friendly());
        let mut shared = crate::ui_theme::UiInputCapture::default();
        shared.activate_for_test();
        app.insert_resource(shared);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineToolState>()
                .selected_order(),
            None
        );
        assert!(
            !app.world()
                .resource::<FrontLinePointerCapture>()
                .blocks_map_pointer()
        );
        assert!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .is_empty()
        );
        // Removing only the UI blocker proves this same physical ray hits the
        // actual authored line, rather than an empty map point.
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .reset_session();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineToolState>()
                .selected_order(),
            Some(order)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn active_frontline_authoring_crosses_counter_faces_but_popups_protect_the_draft() {
        use crate::{
            combat::CombatVisibilityPolicy,
            counter_access::{AccessAction, CounterAccess},
            macro_units::MacroUnitCache,
            operational_ui::LocalInspection,
            ui_theme::{UiButtonEnabled, UiInputCapture, UiPointerSurface},
            units::micro_stacks::{MicroCounterRegions, MicroStackCache},
        };
        for editing in [false, true] {
            for access_control in [false, true] {
                let mut state = state();
                let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
                let mut tool = FrontLineToolState::default();
                if editing {
                    let order = create_front_line(&mut state, vec![edge]);
                    tool.select_order(Some(order));
                    assert!(tool.begin_edit(&state));
                } else {
                    assert!(tool.begin_create(&state, FormationId::new(110)));
                }
                let initial_preview = tool.preview.clone();
                let before = state.clone();
                let mut macros = MacroUnitCache::default();
                macros.refresh(&state, None, CombatVisibilityPolicy::default());
                let key = LocalInspection::Macro(
                    *macros.summaries.keys().next().expect("cached local group"),
                );
                let midpoint = boundary_edge_midpoint(&state, edge);
                let (camera, transform, global) = test_camera(midpoint);
                let cursor = edge_cursor(&camera, &global, midpoint);
                let (mut app, window) = input_test_app(state, camera, transform, global);
                set_test_cursor(&mut app, window, cursor);
                app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
                app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(edge.friendly());
                app.insert_resource(tool)
                    .insert_resource(macros)
                    .init_resource::<CounterAccess>()
                    .init_resource::<MicroStackCache>()
                    .init_resource::<MicroCounterRegions>()
                    .init_resource::<CombatVisibilityPolicy>()
                    .init_resource::<CommandQueue>()
                    .init_resource::<ButtonInput<KeyCode>>()
                    .init_resource::<UiInputCapture>()
                    .add_systems(PreUpdate, crate::ui_theme::route_ui_input);
                crate::counter_access::install_pointer_input_for_test(&mut app);
                let button = app
                    .world_mut()
                    .spawn((
                        Button,
                        if access_control {
                            AccessAction::Open(key)
                        } else {
                            AccessAction::None
                        },
                        UiPointerSurface,
                        UiButtonEnabled(true),
                        Interaction::Pressed,
                        ComputedNode {
                            size: Vec2::new(80., 25.),
                            ..default()
                        },
                        UiGlobalTransform::from_xy(cursor.x, cursor.y),
                        Node::default(),
                        Visibility::Visible,
                        InheritedVisibility::VISIBLE,
                    ))
                    .id();
                if !access_control {
                    app.world_mut()
                        .entity_mut(button)
                        .insert(crate::units::CounterIdentityLabel(0));
                }
                for release in [false, true] {
                    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                    if release {
                        mouse.clear();
                        mouse.release(MouseButton::Left);
                    } else {
                        mouse.press(MouseButton::Left);
                    }
                    *app.world_mut().get_mut::<Interaction>(button).unwrap() = if release {
                        Interaction::Hovered
                    } else {
                        Interaction::Pressed
                    };
                    app.update();
                    assert_eq!(
                        app.world()
                            .resource::<UiInputCapture>()
                            .blocks_map_pointer(),
                        access_control
                    );
                    let tool = app.world().resource::<FrontLineToolState>();
                    if access_control {
                        assert!(!tool.stroke_active);
                        assert_eq!(tool.preview, initial_preview);
                        assert!(tool.blocks_map_orders());
                    } else {
                        assert_eq!(tool.preview, [edge]);
                        assert_eq!(tool.stroke_active, !release);
                        // A counter face must pass the hit through. A single
                        // Freehand hit remains a seed until explicitly extended.
                        assert!(!tool.proposal_ready);
                        if release && !editing {
                            assert!(tool.draft_hint().contains("Incomplete"));
                        }
                    }
                    assert!(app.world().resource::<CommandQueue>().is_empty());
                    assert_eq!(
                        app.world().resource::<SimulationResource>().state(),
                        &before
                    );
                }
            }
        }
    }

    #[test]
    fn access_above_frontline_completes_browse_and_ctrl_hq_rows_without_world_commands() {
        use crate::{
            combat::CombatVisibilityPolicy,
            counter_access::{AccessAction, CounterAccess},
            macro_units::MacroUnitCache,
            operational_ui::{FormationSelection, InspectorFocus, LocalInspection},
            ui_theme::{UiButtonEnabled, UiInputCapture, UiPointerSurface},
            units::micro_stacks::{MicroCounterRegions, MicroStackCache},
        };
        use ech_sim::UnitId;
        let mut state = state();
        let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps,
            edges: vec![edge],
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };
        let hq = UnitId::new(1090);
        let hq_coordinate = state.unit(hq).expect("fixture HQ").position();
        let before = state.clone();
        let mut macros = MacroUnitCache::default();
        macros.refresh(&state, None, CombatVisibilityPolicy::default());
        let key = LocalInspection::Macro(
            *macros
                .summaries
                .iter()
                .find(|(_, summary)| summary.units.contains(&hq))
                .expect("cached HQ membership")
                .0,
        );
        let midpoint = boundary_edge_midpoint(&state, edge);
        let (camera, transform, global) = test_camera(midpoint);
        let cursor = edge_cursor(&camera, &global, midpoint);
        let (mut app, window) = input_test_app(state, camera, transform, global);
        set_test_cursor(&mut app, window, cursor);
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        app.insert_resource(macros)
            .init_resource::<CounterAccess>()
            .init_resource::<MicroStackCache>()
            .init_resource::<MicroCounterRegions>()
            .init_resource::<CombatVisibilityPolicy>()
            .init_resource::<CommandQueue>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<UiInputCapture>()
            .init_resource::<FrontLineAssignmentCycle>()
            .init_resource::<crate::selection::ContextualOrderFeedback>()
            .add_systems(PreUpdate, crate::ui_theme::route_ui_input)
            .add_systems(
                PostUpdate,
                handle_front_line_assignment_input
                    .after(MapHoverResolved)
                    .before(MapToolInputResolved),
            );
        crate::counter_access::install_pointer_input_for_test(&mut app);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .cancel();
        app.insert_resource(crate::toolbar::ActiveMapTool::None);
        // A stale/active world capture must not veto a dedicated UI press.
        app.world_mut()
            .resource_mut::<FrontLinePointerCapture>()
            .active = true;
        app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(hq_coordinate);
        {
            let mut selected = app.world_mut().resource_mut::<MapSelection>();
            selected.select_unit(hq, FactionId::SideA, false);
            selected.select_unit(UnitId::new(1190), FactionId::SideA, true);
        }
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(FormationId::new(130));
        let button = app
            .world_mut()
            .spawn((
                Button,
                AccessAction::Open(key),
                UiPointerSurface,
                UiButtonEnabled(true),
                Interaction::Pressed,
                ComputedNode {
                    size: Vec2::new(80., 25.),
                    ..default()
                },
                UiGlobalTransform::from_xy(cursor.x, cursor.y),
                Node::default(),
                Visibility::Visible,
                InheritedVisibility::VISIBLE,
            ))
            .id();
        let expected_both = [hq, UnitId::new(1190)];
        // Headless input regression: real ButtonInput, UI capture and production
        // access/frontline systems; native probe separately exercises UiFocus.
        for release in [false, true] {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            if release {
                mouse.clear();
                mouse.release(MouseButton::Left);
            } else {
                mouse.press(MouseButton::Left);
            }
            *app.world_mut().get_mut::<Interaction>(button).unwrap() = if release {
                Interaction::Hovered
            } else {
                Interaction::Pressed
            };
            app.update();
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .collect::<Vec<_>>(),
                expected_both
            );
            assert_eq!(
                app.world()
                    .resource::<FormationSelection>()
                    .iter()
                    .collect::<Vec<_>>(),
                [FormationId::new(130)]
            );
            assert_eq!(
                app.world()
                    .resource::<FrontLineToolState>()
                    .selected_order(),
                None
            );
            assert!(app.world().resource::<CommandQueue>().is_empty());
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
            assert_eq!(
                app.world().resource::<CounterAccess>().open,
                release.then_some(key)
            );
        }
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::InspectorState>()
                .focus(),
            InspectorFocus::Local
        );
        *app.world_mut().get_mut::<AccessAction>(button).unwrap() = AccessAction::Unit(hq);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        // Leave a valid Corps line selected before each member press. Hover is
        // the real HQ coordinate, so an unblocked assignment path would emit.
        // These are two separate Ctrl toggles, outside double-click cadence.
        app.init_resource::<Time>();
        for expected in [vec![UnitId::new(1190)], expected_both.to_vec()] {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(500));
            app.world_mut()
                .resource_mut::<FrontLineToolState>()
                .select_order(Some(order));
            let prior = app
                .world()
                .resource::<MapSelection>()
                .units()
                .iter()
                .collect::<Vec<_>>();
            for release in [false, true] {
                let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                if release {
                    mouse.clear();
                    mouse.release(MouseButton::Left);
                } else {
                    mouse.reset_all();
                    mouse.press(MouseButton::Left);
                }
                *app.world_mut().get_mut::<Interaction>(button).unwrap() = if release {
                    Interaction::Hovered
                } else {
                    Interaction::Pressed
                };
                app.update();
                assert_eq!(
                    app.world()
                        .resource::<MapSelection>()
                        .units()
                        .iter()
                        .collect::<Vec<_>>(),
                    if release { &expected } else { &prior }.clone()
                );
                assert_eq!(
                    app.world()
                        .resource::<FormationSelection>()
                        .iter()
                        .collect::<Vec<_>>(),
                    [FormationId::new(130)]
                );
                assert!(app.world().resource::<CommandQueue>().is_empty());
                assert_eq!(
                    app.world().resource::<SimulationResource>().state(),
                    &before
                );
            }
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
            app.update();
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .collect::<Vec<_>>(),
                expected,
                "idle frame never toggles a second time"
            );
        }
        // The same Ctrl press on an exposed physical HQ face retains the
        // established explicit assignment binding, despite generic UI capture.
        *app.world_mut().get_mut::<AccessAction>(button).unwrap() = AccessAction::None;
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(
            app.world()
                .resource::<UiInputCapture>()
                .blocks_map_pointer()
        );
        assert!(!app.world().resource::<CounterAccess>().blocks_map_pointer());
        assert_eq!(
            app.world_mut().resource_mut::<CommandQueue>().drain(),
            [GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id: order,
                formation: FormationId::new(110),
                participating: false
            }]
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn quick_drag_samples_the_release_cursor_and_fills_a_long_stroke() {
        let state = state();
        let boundary = state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .to_vec();
        let incident = boundary_incidence(&state, FactionId::SideA);
        let (start, target, expected) = boundary
            .iter()
            .copied()
            .find_map(|start| {
                boundary.iter().copied().find_map(|target| {
                    let candidate = extend_front_line_stroke(
                        &state,
                        FactionId::SideA,
                        &[start],
                        target,
                        &incident,
                    )?;
                    (candidate.len() >= 4).then_some((start, target, candidate))
                })
            })
            .expect("the demonstration boundary has a four-edge sector");
        let start_midpoint = boundary_edge_midpoint(&state, start);
        let target_midpoint = boundary_edge_midpoint(&state, target);
        let center = (start_midpoint + target_midpoint) * 0.5;
        let (camera, transform, global) = test_camera(center);
        let start_cursor = edge_cursor(&camera, &global, start_midpoint);
        let target_cursor = edge_cursor(&camera, &global, target_midpoint);
        let (mut app, window) = input_test_app(state, camera, transform, global);

        set_test_cursor(&mut app, window, start_cursor);
        app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(start.friendly());
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(
            app.world().resource::<FrontLineToolState>().preview,
            [start]
        );

        set_test_cursor(&mut app, window, target_cursor);
        app.world_mut().resource_mut::<CurrentFrameHover>().0 = Some(target.friendly());
        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear_just_pressed(MouseButton::Left);
            mouse.release(MouseButton::Left);
        }
        app.update();

        let tool = app.world().resource::<FrontLineToolState>();
        assert_eq!(tool.preview, expected);
        assert!(tool.preview.len() > 2);
        assert_eq!(tool.preview.last(), Some(&target));
        assert!(tool.proposal_ready());
        assert!(!tool.stroke_active);
        assert!(tool.invalid_edge.is_none());
    }

    #[test]
    fn frontline_hit_tolerance_tracks_the_shared_responsive_ui_scale() {
        for (viewport, scale, expected) in [
            (Vec2::new(1280.0, 720.0), 0.75, 9.0),
            (Vec2::new(1920.0, 1080.0), 1.0, 12.0),
            (Vec2::new(3840.0, 2160.0), 2.0, 24.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            assert_eq!(front_line_hit_tolerance(ui), expected);
        }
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
            [GameCommand::CreateDefensiveFrontLineOrder { commanding_formation, edges, .. }]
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
    fn zoom_restylings_reuse_committed_geometry_and_cannot_change_authority() {
        let mut state = state();
        let edges = four_edge_boundary_chain(&state);
        let order_id = create_front_line(&mut state, edges);
        let before = state.clone();
        let mut app = render_test_app(state);
        app.init_resource::<crate::overview::Overview>();
        app.update();
        let mesh = app.world().resource::<FrontLineLayers>().0[&LayerKind::SideAOwnership]
            .mesh()
            .unwrap()
            .clone();
        let initial_recomputations = app
            .world()
            .resource::<EffectiveFrontLineCache>()
            .recomputation_count;
        let initial_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .line_rebuild_count;
        let initial_edges = app
            .world()
            .resource::<FrontLineRenderCache>()
            .rendered_edges[&order_id]
            .clone();
        for level in [
            crate::overview::RepresentationLevel::Formations,
            crate::overview::RepresentationLevel::Macro,
        ] {
            app.world_mut()
                .resource_mut::<crate::overview::Overview>()
                .level = level;
            app.update();
            assert_eq!(
                app.world()
                    .resource::<EffectiveFrontLineCache>()
                    .recomputation_count,
                initial_recomputations
            );
            assert_eq!(
                app.world()
                    .resource::<FrontLineRenderCache>()
                    .rendered_edges[&order_id],
                initial_edges
            );
            assert_eq!(
                app.world().resource::<FrontLineLayers>().0[&LayerKind::SideAOwnership].mesh(),
                Some(&mesh)
            );
        }
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            initial_rebuilds + 2
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            initial_rebuilds + 2
        );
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
    fn render_cache_uses_the_focused_projection_revision() {
        let mut state = state();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![reference]);
        let mut app = render_test_app(state.clone());
        app.update();
        let initial_line_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .line_rebuild_count;
        let initial_projection_count = app
            .world()
            .resource::<EffectiveFrontLineCache>()
            .recomputation_count();

        let focused_revision = state.front_line_projection_revision(order_id);
        let global_control_revision = state.control_revision();
        let (distant, changed_control) = state
            .control()
            .filter(|(coordinate, _)| {
                coordinate.distance_to(reference.friendly()) >= 4
                    && coordinate.distance_to(reference.opposing()) >= 4
            })
            .find_map(|(coordinate, current)| {
                let changed = match current {
                    TerritorialControl::Neutral => TerritorialControl::Controlled(FactionId::SideA),
                    TerritorialControl::Controlled(_) => TerritorialControl::Neutral,
                };
                let mut probe = state.clone();
                probe.set_control(coordinate, changed).unwrap();
                (probe.front_line_projection_revision(order_id) == focused_revision)
                    .then_some((coordinate, changed))
            })
            .expect("the demonstration map has control outside this line's projection corridor");
        state.set_control(distant, changed_control).unwrap();
        assert_eq!(state.control_revision(), global_control_revision + 1);
        assert_eq!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );
        app.insert_resource(SimulationResource::new(state.clone()));
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            initial_line_rebuilds
        );
        assert_eq!(
            app.world()
                .resource::<EffectiveFrontLineCache>()
                .recomputation_count(),
            initial_projection_count
        );

        state
            .set_control(
                reference.opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_ne!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );
        app.insert_resource(SimulationResource::new(state));
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            initial_line_rebuilds
        );
        assert_eq!(
            app.world()
                .resource::<EffectiveFrontLineCache>()
                .recomputation_count(),
            initial_projection_count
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
    fn explicit_frontline_selection_restores_owner_and_clears_unit_selection() {
        let (state, order_id, _) = captured_single_edge_fixture();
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
            let mut selection = MapSelection::default();
            selection.select_unit(ech_sim::UnitId::new(1001), FactionId::SideA, false);
            let mut inspector = crate::operational_ui::InspectorState::default();

            select_front_line_order(
                order_id,
                &mut tool,
                &state,
                FrontLineSelectionTargets {
                    combat: &mut combat,
                    formations: &mut formations,
                    selection: &mut selection,
                    inspector: &mut inspector,
                    map_tool: &mut map_tool,
                    toolbar: &mut toolbar,
                },
            );

            assert_eq!(tool.selected_order(), Some(order_id));
            assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
            assert_eq!(formations.selected(), Some(FormationId::new(110)));
            assert!(selection.units().is_empty());
            assert_eq!(
                toolbar.context(),
                crate::toolbar::ToolbarContext::FrontLineSelection
            );
        }
    }

    #[test]
    fn corps_frontline_assignment_inverts_only_eligible_direct_subordinate() {
        let mut state = state();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        let order_id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps,
            edges: vec![edge],
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };
        let coordinate = state
            .unit(ech_sim::UnitId::new(1090))
            .expect("Division HQ exists")
            .position();
        let mut cycle = FrontLineAssignmentCycle::default();

        assert_eq!(
            eligible_front_line_assignment(
                &state,
                order_id,
                coordinate,
                &[(ech_sim::UnitId::new(1090), FormationId::new(110))],
                &mut cycle,
            ),
            Some(GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: FormationId::new(110),
                participating: false,
            }),
            "new Corps lines initially include each eligible direct subordinate",
        );
        assert_eq!(
            eligible_front_line_assignment(
                &state,
                order_id,
                coordinate,
                &[(
                    state.oob().formation(corps).unwrap().hq_unit().unwrap(),
                    corps
                )],
                &mut cycle,
            ),
            None,
            "the owning Corps HQ is not assignable to its own line",
        );
        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: FormationId::new(110),
                participating: false,
            }),
            ech_sim::CommandResult::FrontLineOrder(
                ech_sim::FrontLineCommandResult::ParticipationSet {
                    formation,
                    participating: false,
                    ..
                }
            ) if formation == FormationId::new(110)
        ));
        assert_eq!(
            eligible_front_line_assignment(
                &state,
                order_id,
                coordinate,
                &[(ech_sim::UnitId::new(1090), FormationId::new(110))],
                &mut cycle,
            ),
            Some(GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: FormationId::new(110),
                participating: true,
            }),
        );
    }

    #[test]
    fn stacked_assignment_hqs_cycle_in_stable_order_and_wrap() {
        let mut state = state();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        let order_id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps,
            edges: vec![edge],
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };
        let coordinate = MicroHexCoord::new(4, -2);
        let reverse_stable_input = [
            (ech_sim::UnitId::new(1190), FormationId::new(112)),
            (ech_sim::UnitId::new(1090), FormationId::new(110)),
        ];
        let mut cycle = FrontLineAssignmentCycle::default();
        let mut reached = Vec::new();

        for _ in 0..3 {
            let command = eligible_front_line_assignment(
                &state,
                order_id,
                coordinate,
                &reverse_stable_input,
                &mut cycle,
            )
            .expect("both stacked HQs are eligible");
            let GameCommand::SetFrontLineParticipation { formation, .. } = command else {
                panic!("assignment must use the authoritative participation command");
            };
            reached.push(formation);
        }

        assert_eq!(
            reached,
            [
                FormationId::new(110),
                FormationId::new(112),
                FormationId::new(110),
            ],
            "stable UnitId order reaches both stacked HQs and then wraps",
        );
        assert_eq!(
            eligible_front_line_assignment(
                &state,
                order_id,
                MicroHexCoord::new(5, -2),
                &reverse_stable_input,
                &mut cycle,
            ),
            Some(GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: FormationId::new(110),
                participating: false,
            }),
            "moving to another stack coordinate resets cycling to the stable first HQ",
        );
    }

    #[test]
    fn assignment_context_keeps_line_owner_and_never_mass_selects_units() {
        let mut combat = crate::combat::CombatPanelState::default();
        let mut formations = crate::operational_ui::FormationSelection::default();
        formations.select(FormationId::new(110));
        let mut selection = MapSelection::default();
        selection.select_unit(ech_sim::UnitId::new(1001), FactionId::SideA, false);
        selection.select_unit(ech_sim::UnitId::new(1002), FactionId::SideA, true);
        let mut inspector = crate::operational_ui::InspectorState::default();
        let mut map_tool = crate::toolbar::ActiveMapTool::Attack;
        let mut toolbar = crate::toolbar::ToolbarState::default();

        focus_front_line_context(
            FormationId::new(102),
            FrontLineSelectionTargets {
                combat: &mut combat,
                formations: &mut formations,
                selection: &mut selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
                toolbar: &mut toolbar,
            },
        );

        assert_eq!(formations.selected(), Some(FormationId::new(102)));
        assert!(selection.units().is_empty());
        assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
        assert_eq!(
            toolbar.context(),
            crate::toolbar::ToolbarContext::FrontLineSelection
        );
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
        let expected_segments = front_line_world_chain(&state, &effective)
            .unwrap()
            .into_iter()
            .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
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
    fn migrated_corps_frontline_updates_render_hit_hover_without_reselection() {
        let (_, _, reference) = captured_single_edge_fixture();
        let mut initial = state();
        let corps = crate::simulation::create_test_corps(&mut initial, FactionId::SideA);
        let order_id = match initial.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps,
            edges: vec![reference],
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };
        let initial_effective = initial
            .effective_front_line(order_id)
            .edges()
            .unwrap()
            .to_vec();
        let initial_projection_revision = initial.front_line_projection_revision(order_id);

        let mut migrated = initial.clone();
        migrated
            .set_control(
                reference.opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_ne!(
            migrated.front_line_projection_revision(order_id),
            initial_projection_revision
        );
        migrated.advance_one_tick();
        let migrated_effective_result = migrated.effective_front_line(order_id);
        let migrated_effective = migrated_effective_result.edges().unwrap().to_vec();
        assert_ne!(migrated_effective, initial_effective);
        let migrated_only_edge = migrated_effective
            .iter()
            .copied()
            .find(|edge| !initial_effective.contains(edge))
            .expect("a migrated line exposes at least one new effective edge");

        let mut app = render_test_app(initial);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        app.update();
        let line_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .line_rebuild_count;
        let projection_recomputations = app
            .world()
            .resource::<EffectiveFrontLineCache>()
            .recomputation_count();
        let initial_vertices = layer_vertex_count(&app, LayerKind::SideAOwnership);

        app.insert_resource(SimulationResource::new(migrated.clone()));
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineToolState>()
                .selected_order(),
            Some(order_id)
        );
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            line_rebuilds + 1
        );
        assert_eq!(
            app.world()
                .resource::<EffectiveFrontLineCache>()
                .recomputation_count(),
            projection_recomputations + 1
        );
        assert_ne!(
            layer_vertex_count(&app, LayerKind::SideAOwnership),
            initial_vertices
        );
        assert!(layer_is_visible(&app, LayerKind::SelectedOutline));
        assert!(!layer_is_visible(&app, LayerKind::UnresolvedWarning));
        assert!(!layer_is_visible(
            &app,
            LayerKind::SelectedUnresolvedWarning
        ));

        let (start, end) = front_line_world_segment(&migrated, migrated_only_edge).unwrap();
        let centre = (start + end) * 0.5;
        let (camera, _, global) = test_camera(Vec2::new(centre.x, centre.z));
        let cursor = camera.world_to_viewport(&global, centre).unwrap();
        let mut projections = EffectiveFrontLineCache::default();
        let hit =
            front_line_hover_at_cursor(&migrated, &mut projections, &camera, &global, cursor, 12.0)
                .expect("the migrated effective edge remains hit-testable");
        assert_eq!(hit.order_id, order_id);
        assert_eq!(hit.edge, Some(migrated_only_edge));
        assert_eq!(hit.unresolved_reason, None);

        let responsible = front_line_responsible_formation(
            &migrated,
            &mut projections,
            order_id,
            migrated_only_edge,
        )
        .expect("the migrated Corps frontage retains subordinate responsibility");
        let partition = migrated
            .front_line_subordinate_sector_partition_for_effective(
                order_id,
                &migrated_effective_result,
            )
            .expect("the migrated Corps owns a subordinate partition")
            .expect("the migrated Corps has valid represented manoeuvre strength");
        let frontage_index = partition
            .frontage_positions()
            .iter()
            .position(|coordinate| *coordinate == migrated_only_edge.friendly())
            .expect("the migrated edge contributes one friendly frontage position");
        let expected_responsible = partition
            .sectors()
            .iter()
            .find(|sector| {
                sector.frontage_start() <= frontage_index && frontage_index < sector.frontage_end()
            })
            .expect("the migrated frontage position belongs to exactly one Corps sector")
            .direct_subordinate();
        assert_eq!(responsible, expected_responsible);
        let tooltip = front_line_hover_text(
            &migrated,
            FrontLineHoverTarget {
                order_id,
                edge: Some(migrated_only_edge),
                responsible_formation: Some(responsible),
                unresolved_reason: None,
            },
        )
        .unwrap();
        assert!(tooltip.contains("Sector:"));
        assert!(tooltip.contains("Command:"));
    }

    #[test]
    fn historical_generation_cannot_admit_assignment_even_with_unchanged_edges() {
        let mut state = state();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![edge]);
        let (a, b) = front_line_world_segment(&state, edge).unwrap();
        let centre = (a + b) * 0.5;
        let (camera, transform, global) = test_camera(Vec2::new(centre.x, centre.z));
        let point = camera.world_to_viewport(&global, centre).unwrap();
        let before = state.clone();
        let (mut app, window) = input_test_app(state, camera, transform, global);
        set_test_cursor(&mut app, window, point);
        assert_eq!(
            assignment_at_cursor(app.world_mut(), false).map(|hit| hit.0),
            Some(order_id)
        );
        {
            let mut cache = app.world_mut().resource_mut::<EffectiveFrontLineCache>();
            let entry = cache.entries.get_mut(&order_id).unwrap();
            // Simulate a rejected conversion: the old displayed geometry remains
            // identical, but its generation does not certify current authority.
            entry.presented_stamp.effective_generation = Some(u64::MAX);
            assert_eq!(entry.presented_result, entry.result);
        }
        assert_eq!(assignment_at_cursor(app.world_mut(), false), None);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn repeated_hover_and_selection_reuse_the_effective_projection_cache() {
        let mut state = state();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![reference]);
        let (start, end) = front_line_world_segment(&state, reference).unwrap();
        let centre = (start + end) * 0.5;
        let (camera, _, global) = test_camera(Vec2::new(centre.x, centre.z));
        let cursor = camera.world_to_viewport(&global, centre).unwrap();
        let mut projections = EffectiveFrontLineCache::default();

        for _ in 0..3 {
            let hover = front_line_hover_at_cursor(
                &state,
                &mut projections,
                &camera,
                &global,
                cursor,
                12.0,
            )
            .expect("the unchanged effective frontline remains hoverable");
            assert_eq!(hover.order_id, order_id);
        }
        assert_eq!(projections.recomputation_count(), 1);
        assert_eq!(
            front_line_at_cursor(&state, &mut projections, &camera, &global, cursor, 12.0),
            Some(order_id)
        );
        assert_eq!(projections.recomputation_count(), 1);

        let mut tool = FrontLineToolState::default();
        let mut combat = crate::combat::CombatPanelState::default();
        let mut formations = crate::operational_ui::FormationSelection::default();
        let mut selection = MapSelection::default();
        let mut inspector = crate::operational_ui::InspectorState::default();
        let mut map_tool = crate::toolbar::ActiveMapTool::Attack;
        let mut toolbar = crate::toolbar::ToolbarState::default();
        select_front_line_order(
            order_id,
            &mut tool,
            &state,
            FrontLineSelectionTargets {
                combat: &mut combat,
                formations: &mut formations,
                selection: &mut selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
                toolbar: &mut toolbar,
            },
        );

        assert_eq!(tool.selected_order(), Some(order_id));
        assert_eq!(projections.recomputation_count(), 1);
        assert!(
            front_line_hover_at_cursor(&state, &mut projections, &camera, &global, cursor, 12.0,)
                .is_some()
        );
        assert_eq!(projections.recomputation_count(), 1);
    }

    #[test]
    fn selected_corps_frontline_renders_derived_subordinate_sectors() {
        let mut state = state();
        let demonstration = install_provisional_front_lines(&mut state).unwrap();
        let boundary = state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .to_vec();
        let incident = boundary_incidence(&state, FactionId::SideA);
        let reference = boundary
            .iter()
            .copied()
            .find_map(|start| {
                boundary.iter().copied().find_map(|target| {
                    let candidate = extend_front_line_stroke(
                        &state,
                        FactionId::SideA,
                        &[start],
                        target,
                        &incident,
                    )?;
                    (candidate.len() >= 4
                        && candidate
                            .iter()
                            .map(|edge| edge.friendly())
                            .collect::<BTreeSet<_>>()
                            .len()
                            >= 3)
                        .then_some(candidate)
                })
            })
            .expect("the demonstration boundary has two visible Corps sectors");
        assert!(matches!(
            state.apply_command(&GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id: demonstration[0],
            }),
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Deleted { .. })
        ));
        let corps_id = match state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
        }) {
            ech_sim::CommandResult::CorpsCreation(CorpsCreationResult::Created {
                corps_id,
                ..
            }) => corps_id,
            result => panic!("valid Corps creation expected, got {result:?}"),
        };
        let order_id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps_id,
            edges: reference,
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };

        let mut app = render_test_app(state);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        app.update();

        assert!(
            layer_vertex_count(&app, LayerKind::CorpsSectorEven).is_some_and(|count| count > 0)
        );
        assert!(layer_vertex_count(&app, LayerKind::CorpsSectorOdd).is_some_and(|count| count > 0));
    }

    #[test]
    fn unrelated_operational_change_reuses_selected_corps_sector_geometry() {
        let mut state = state();
        let corps_id = match state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
        }) {
            ech_sim::CommandResult::CorpsCreation(CorpsCreationResult::Created {
                corps_id,
                ..
            }) => corps_id,
            result => panic!("valid Corps creation expected, got {result:?}"),
        };
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps_id,
            edges: vec![edge],
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };

        let mut app = render_test_app(state);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        app.update();
        let rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .line_rebuild_count;

        assert!(matches!(
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .apply_command(&GameCommand::CreateCorps {
                    issuing_faction: FactionId::SideB,
                    subordinate_formations: vec![FormationId::new(210), FormationId::new(212)],
                }),
            ech_sim::CommandResult::CorpsCreation(CorpsCreationResult::Created { .. })
        ));
        app.update();

        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            rebuilds,
            "unrelated operational membership must not rebuild selected Corps sectors",
        );
    }

    #[test]
    fn unresolved_order_renders_and_hit_tests_the_full_authored_chain() {
        let (state, order_id, reference, reason) = unresolved_front_line_fixture();
        assert!(matches!(
            front_line_warning_geometry(&state, &reference),
            GeneratedGeometry::NonEmpty(_)
        ));
        let expected_segments = front_line_world_chain(&state, &reference)
            .unwrap()
            .into_iter()
            .map(|segment| segment.world_segment(COVERAGE_RAIL_CLEARANCE))
            .collect::<Vec<_>>();
        let mut projections = EffectiveFrontLineCache::default();
        assert_eq!(
            front_line_hit_world_segments(
                &state,
                &mut projections,
                state.front_line_order(order_id).unwrap(),
            ),
            expected_segments,
        );
        assert_eq!(expected_segments.len(), reference.len());
        let hit_edge = *reference
            .last()
            .expect("the unresolved fixture has authored geometry");
        let (start, end) = front_line_world_segment(&state, hit_edge).unwrap();
        let centre = (start + end) * 0.5;
        let (camera, _, global) = test_camera(Vec2::new(centre.x, centre.z));
        let cursor = camera.world_to_viewport(&global, centre).unwrap();
        let hit =
            front_line_hover_at_cursor(&state, &mut projections, &camera, &global, cursor, 12.0)
                .expect("every authored unresolved segment remains hit-testable");
        assert_eq!(hit.order_id, order_id);
        assert_eq!(hit.edge, Some(hit_edge));
        assert_eq!(hit.unresolved_reason, Some(reason));

        let mut app = render_test_app(state);
        app.update();
        assert_eq!(layer_vertex_count(&app, LayerKind::SideAOwnership), None);
        assert_eq!(
            layer_vertex_count(&app, LayerKind::UnresolvedWarning),
            Some(reference.len() * 4 + 8),
        );
    }

    #[test]
    fn selected_pending_retains_markers_then_committed_unresolved_clears_them() {
        let mut resolved = state();
        let reference = four_edge_boundary_chain(&resolved);
        let order_id = create_front_line(&mut resolved, reference);
        assert!(matches!(
            resolved.effective_front_line(order_id),
            EffectiveFrontLineResult::Resolved { .. }
        ));
        assert!(
            !resolved
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .is_empty()
        );

        let mut unresolved = resolved.clone();
        let coordinates = unresolved
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            unresolved
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        assert!(matches!(
            unresolved.effective_front_line(order_id),
            EffectiveFrontLineResult::Unresolved { .. }
        ));
        assert!(
            !unresolved
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .is_empty(),
            "the fixture deliberately preserves stale deployment until reconciliation"
        );

        let mut app = render_test_app(resolved.clone());
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        app.update();
        assert!(layer_is_visible(&app, LayerKind::SelectedOutline));
        assert!(
            [
                LayerKind::AssignedAligned,
                LayerKind::AssignedMoving,
                LayerKind::AssignedUnavailable,
            ]
            .into_iter()
            .any(|kind| layer_is_visible(&app, kind))
        );
        let line_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .line_rebuild_count;
        let marker_rebuilds = app
            .world()
            .resource::<FrontLineRenderCache>()
            .marker_rebuild_count;

        app.insert_resource(SimulationResource::new(unresolved.clone()));
        app.update();
        assert!(layer_is_visible(&app, LayerKind::SelectedOutline));
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .line_rebuild_count,
            line_rebuilds
        );
        assert_eq!(
            app.world()
                .resource::<FrontLineRenderCache>()
                .marker_rebuild_count,
            marker_rebuilds
        );
        unresolved.advance_one_tick();
        app.insert_resource(SimulationResource::new(unresolved));
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineToolState>()
                .selected_order(),
            Some(order_id)
        );
        assert!(layer_is_visible(&app, LayerKind::SelectedUnresolvedWarning));
        assert!(!layer_is_visible(&app, LayerKind::SideAOwnership));
        assert!(!layer_is_visible(&app, LayerKind::SelectedOutline));
        for kind in [
            LayerKind::AssignedAligned,
            LayerKind::AssignedMoving,
            LayerKind::AssignedUnavailable,
        ] {
            assert!(!layer_is_visible(&app, kind));
        }
        let cache = app.world().resource::<FrontLineRenderCache>();
        assert_eq!(cache.line_rebuild_count, line_rebuilds + 1);
        assert_eq!(cache.marker_rebuild_count, marker_rebuilds + 1);
        assert!(cache.marker_stamp.as_ref().unwrap().units.is_empty());

        app.insert_resource(SimulationResource::new(resolved));
        app.update();
        assert_eq!(
            app.world()
                .resource::<FrontLineToolState>()
                .selected_order(),
            Some(order_id)
        );
        assert!(!layer_is_visible(
            &app,
            LayerKind::SelectedUnresolvedWarning
        ));
        assert!(layer_is_visible(&app, LayerKind::SideAOwnership));
        assert!(layer_is_visible(&app, LayerKind::SelectedOutline));
        assert!(
            [
                LayerKind::AssignedAligned,
                LayerKind::AssignedMoving,
                LayerKind::AssignedUnavailable,
            ]
            .into_iter()
            .any(|kind| layer_is_visible(&app, kind))
        );
    }

    #[test]
    fn unresolved_hover_reports_the_typed_projection_reason() {
        let (state, order_id, reference, reason) = unresolved_front_line_fixture();
        let before = state.clone();
        let output = front_line_hover_text(
            &state,
            FrontLineHoverTarget {
                order_id,
                edge: reference.get(1).copied(),
                responsible_formation: None,
                unresolved_reason: Some(reason),
            },
        )
        .expect("the authoritative unresolved order still has hover text");

        assert!(output.contains("UNRESOLVED:"));
        assert!(output.contains(&unresolved_reason_text(reason)));
        assert_eq!(state, before, "unresolved hover remains presentation-only");
    }

    #[test]
    fn unresolved_order_remains_selectable_editable_and_deletable() {
        let (state, order_id, reference, _) = unresolved_front_line_fixture();
        let mut tool = FrontLineToolState::default();
        let mut combat = crate::combat::CombatPanelState::default();
        let mut formations = crate::operational_ui::FormationSelection::default();
        let mut selection = MapSelection::default();
        let mut inspector = crate::operational_ui::InspectorState::default();
        let mut map_tool = crate::toolbar::ActiveMapTool::Attack;
        let mut toolbar = crate::toolbar::ToolbarState::default();

        select_front_line_order(
            order_id,
            &mut tool,
            &state,
            FrontLineSelectionTargets {
                combat: &mut combat,
                formations: &mut formations,
                selection: &mut selection,
                inspector: &mut inspector,
                map_tool: &mut map_tool,
                toolbar: &mut toolbar,
            },
        );

        assert_eq!(tool.selected_order(), Some(order_id));
        assert_eq!(formations.selected(), Some(FormationId::new(110)));
        assert_eq!(map_tool, crate::toolbar::ActiveMapTool::None);
        assert!(!tool.begin_create(&state, FormationId::new(110)));
        assert!(tool.begin_edit(&state));
        assert_eq!(tool.preview, reference);
        tool.cancel();

        let mut queue = CommandQueue::default();
        assert!(tool.delete_selected(&state, &mut queue));
        assert!(matches!(
            queue.drain().as_slice(),
            [GameCommand::DeleteFrontLineOrder { order_id: queued, .. }] if *queued == order_id
        ));
        assert!(state.front_line_order(order_id).is_some());
    }

    #[test]
    fn effective_projection_cache_keys_order_policy_and_focused_projection_revisions() {
        let mut state = state();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![reference]);
        let mut projections = EffectiveFrontLineCache::default();

        let first = projections.result(&state, order_id);
        assert!(
            state
                .front_line_coverage_for_effective(order_id, first.as_ref().unwrap())
                .is_some()
        );
        assert_eq!(projections.result(&state, order_id), first);
        assert_eq!(projections.recomputation_count(), 1);
        let cached_stamp = projections.entries.get(&order_id).unwrap().stamp;
        assert_eq!(
            cached_stamp.projection_policy_version,
            Some(ech_sim::FrontLineProjectionPolicyVersion::CURRENT)
        );
        assert_ne!(
            cached_stamp,
            EffectiveFrontLineStamp {
                projection_policy_version: Some(ech_sim::FrontLineProjectionPolicyVersion::new(
                    cached_stamp
                        .projection_policy_version
                        .unwrap()
                        .value()
                        .saturating_add(1),
                )),
                ..cached_stamp
            }
        );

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

        let focused_revision = state.front_line_projection_revision(order_id);
        let global_control_revision = state.control_revision();
        let (distant, distant_control) = state
            .control()
            .filter(|(coordinate, _)| {
                coordinate.distance_to(reference.friendly()) >= 4
                    && coordinate.distance_to(reference.opposing()) >= 4
            })
            .find_map(|(coordinate, current)| {
                let changed = match current {
                    TerritorialControl::Neutral => TerritorialControl::Controlled(FactionId::SideA),
                    TerritorialControl::Controlled(_) => TerritorialControl::Neutral,
                };
                let mut probe = state.clone();
                probe.set_control(coordinate, changed).unwrap();
                (probe.front_line_projection_revision(order_id) == focused_revision)
                    .then_some((coordinate, changed))
            })
            .expect("the demonstration map has control outside this line's projection corridor");
        state.set_control(distant, distant_control).unwrap();
        assert_eq!(state.control_revision(), global_control_revision + 1);
        assert_eq!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );
        projections.result(&state, order_id);
        assert_eq!(projections.recomputation_count(), 1);

        let focused_revision = state.front_line_projection_revision(order_id);
        state
            .set_control(
                reference.opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_ne!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );
        projections.result(&state, order_id);
        assert_eq!(projections.recomputation_count(), 1);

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
        assert_eq!(projections.recomputation_count(), 2);
    }

    #[test]
    fn effective_projection_cache_prunes_deleted_orders_on_order_revision() {
        let mut state = state();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![reference]);
        let mut projections = EffectiveFrontLineCache::default();
        projections.result(&state, order_id);
        assert_eq!(projections.entry_count(), 1);

        assert!(matches!(
            state.apply_command(&GameCommand::DeleteFrontLineOrder {
                issuing_faction: FactionId::SideA,
                order_id,
            }),
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Deleted { .. })
        ));
        projections.prune_deleted_orders(&state);
        assert_eq!(projections.entry_count(), 0);
    }

    #[test]
    fn stroke_release_rechecks_the_retained_chain_even_after_a_valid_sample() {
        let mut state = state();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let mut tool = FrontLineToolState::default();
        tool.activate_for_test(FormationId::new(110), FactionId::SideA);
        tool.stage_frontline_stroke(&state, vec![edge]);
        assert!(tool.proposal_ready());
        tool.begin_boundary_stroke();
        state
            .set_control(
                edge.opposing(),
                TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        tool.finish_boundary_stroke(&state, true);
        assert!(!tool.proposal_ready());
        assert_eq!(tool.preview, [edge]);
    }

    #[test]
    fn a_press_that_started_over_ui_cannot_sample_a_frontline_stroke() {
        assert!(!should_sample_boundary_stroke(false, true, false));
        assert!(!should_sample_boundary_stroke(false, false, true));
        assert!(should_sample_boundary_stroke(true, true, false));
        assert!(should_sample_boundary_stroke(true, false, true));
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
        assert_eq!(
            deployment_unit_status_label(FrontLineUnitDeploymentStatus::NoRoute),
            "No route"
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
        tool.draft_action(DraftAction::Replace);
        assert_eq!(tool.preview, [edge]);
        let replacement = state.territorial_boundary(FactionId::SideA).edges()[0];
        assert!(validate_front_line_edges(&state, FactionId::SideA, &[replacement]).is_ok());
        tool.stage_frontline_stroke(&state, vec![replacement]);
        assert_eq!(tool.preview, [replacement]);
        tool.cancel();
        assert!(!tool.begin_create(&state, FormationId::new(10001)));
        assert!(!tool.begin_create(&state, FormationId::new(110)));
        assert!(!tool.begin_create(&state, FormationId::new(100)));
        assert!(tool.begin_create(&state, FormationId::new(130)));
    }

    #[test]
    fn corps_hover_reports_owner_and_each_derived_direct_subordinate_sector() {
        let mut state = state();
        let order_id = create_corps_front_line(&mut state);
        let before = state.clone();
        let effective = state.effective_front_line(order_id);
        let edges = effective
            .edges()
            .expect("the demonstration Corps line resolves")
            .to_vec();
        let mut projections = EffectiveFrontLineCache::default();
        let responsibilities = edges
            .iter()
            .copied()
            .filter_map(|edge| {
                front_line_responsible_formation(&state, &mut projections, order_id, edge)
                    .map(|formation| (edge, formation))
            })
            .collect::<Vec<_>>();
        let distinct = responsibilities
            .iter()
            .map(|(_, formation)| *formation)
            .collect::<BTreeSet<_>>();
        assert!(
            distinct.len() >= 2,
            "four frontage positions expose multiple sectors"
        );

        let (first_edge, first_formation) = responsibilities[0];
        let (_, second_formation) = responsibilities
            .iter()
            .copied()
            .find(|(_, formation)| *formation != first_formation)
            .expect("another hovered sector has its own subordinate");
        let output = front_line_hover_text(
            &state,
            FrontLineHoverTarget {
                order_id,
                edge: Some(first_edge),
                responsible_formation: Some(first_formation),
                unresolved_reason: None,
            },
        )
        .unwrap();
        assert!(output.contains("A Corps 1 Front (Corps)"));
        assert!(output.contains("Sector:"));
        assert!(output.contains("Command: A Corps 1 →"));
        assert_ne!(first_formation, second_formation);
        assert_eq!(state, before, "hover derivation is presentation-only");

        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: first_formation,
                participating: false,
            }),
            ech_sim::CommandResult::FrontLineOrder(
                ech_sim::FrontLineCommandResult::ParticipationSet { .. }
            )
        ));
        let effective = state.effective_front_line(order_id);
        let mut projections = EffectiveFrontLineCache::default();
        let remaining = effective
            .edges()
            .unwrap()
            .iter()
            .copied()
            .filter_map(|edge| {
                front_line_responsible_formation(&state, &mut projections, order_id, edge)
            })
            .collect::<BTreeSet<_>>();
        assert!(!remaining.contains(&first_formation));
    }

    #[test]
    fn independently_authored_division_hover_uses_current_operational_command_chain() {
        let mut state = state();
        let result = state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
        });
        let ech_sim::CommandResult::CorpsCreation(CorpsCreationResult::Created {
            corps_id, ..
        }) = result
        else {
            panic!("runtime Corps creation should succeed");
        };
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = create_front_line(&mut state, vec![edge]);
        let output = front_line_hover_text(
            &state,
            FrontLineHoverTarget {
                order_id,
                edge: Some(edge),
                responsible_formation: None,
                unresolved_reason: None,
            },
        )
        .unwrap();
        let runtime_label = state.oob().formation(corps_id).unwrap().technical_label();
        assert!(output.contains("A 1st Infantry Division Front (Division)"));
        assert!(output.contains(&format!(
            "Command: {runtime_label} → A 1st Infantry Division"
        )));
        assert!(!output.contains("Command: A Corps →"));
    }

    #[test]
    fn frontline_tooltip_anchor_respects_ui_scale_and_viewport_edges() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let anchor = front_line_tooltip_anchor(Some(viewport - Vec2::splat(1.0)), ui).unwrap();
            let bounds = ui.logical_size();
            assert!(anchor.x >= 0.0 && anchor.y >= 0.0);
            assert!(anchor.x + FRONT_LINE_TOOLTIP_WIDTH <= bounds.x + f32::EPSILON);
            assert!(anchor.y + FRONT_LINE_TOOLTIP_MAX_HEIGHT <= bounds.y + f32::EPSILON);
        }
    }
    include!("frontline_authoring_tests.rs");
    include!("frontline/authoring_tests.rs");
    include!("frontline/drawing_profile.rs");
    include!("frontline/matrix_tests.rs");
    include!("frontline_integrity_tests.rs");
}
