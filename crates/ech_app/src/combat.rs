use crate::session::SessionAppExt;
use std::{collections::BTreeMap, time::Duration};

use bevy::{prelude::*, transform::helper::TransformHelper, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    ActiveCombat, CombatId, CombatParticipant, CombatStatus, FactionId, HexDirection,
    ParticipantState, UnitId,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::micro_hex_center_xz,
    readiness::{ReadinessSummary, derive_readiness},
    selection::{
        MapHoverResolved, MapSelection, PointerUiGeometryResolved, SelectionResolved,
        map_tool_owns_attack,
    },
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

mod inspector;

const MARKER_WIDTH: f32 = 82.0;
const MARKER_HEIGHT: f32 = 42.0;
const MARKER_WORLD_CLEARANCE: f32 = 1.15;
const DETAIL_PANEL_WIDTH: f32 = 760.0;
const DETAIL_PANEL_HEIGHT: f32 = 680.0;
const DETAIL_PANEL_TOP: f32 = 144.0;

pub(crate) struct CombatPresentationPlugin;

pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use inspector::{BattleAction as A, BattleWidget};
    let action = match target.get::<BattleWidget>()? {
        BattleWidget::Row(..) => return Some(crate::context_help::Help::Dedicated),
        BattleWidget::Button(a) => a,
        _ => return None,
    };
    Some(tip(
        match action {
            A::Close => "Close battle details. The engagement continues.",
            A::Pin => {
                "Keep the battle report open while inspecting other units. Toggle again to release it."
            }
            A::Centre => "Locate the contested hex without changing orders.",
            A::SelectSide(_) => {
                "Select the displayed side's participants. Orders still require command authority."
            }
            A::BrowseSide(_) => "Inspect the participants and reserves of this side.",
            A::Unit(_) | A::Formation(_) => "Inspect this participant's current unit or command.",
            A::Previous | A::Next => "Browse another page of combat participants.",
            A::None => return None,
        },
        match action {
            A::Previous | A::Next => {
                "No more participants in this direction. Use the opposite page control."
            }
            _ => "Select a visible battle with participants still on the map.",
        },
    ))
}

impl Plugin for CombatPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.session_asset::<CombatArrowMaterial>();
        app.init_session_resource::<CombatVisibilityPolicy>()
            .init_session_resource::<CombatPresentationCache>()
            .init_session_resource::<CombatBatchLayer>()
            .init_session_resource::<CombatPanelState>()
            .init_session_resource::<CombatPanelSettings>()
            .init_session_resource::<CombatPointerCapture>()
            .init_session_resource::<CombatOverlaySettings>()
            .init_session_resource::<inspector::BattleInspectorCache>()
            .add_session_systems(Startup, setup_combat_presentation)
            .add_session_systems(Startup, inspector::setup_battle_inspector)
            .add_session_systems(
                Update,
                maintain_combat_panel.after(crate::clock::AuthoritativeTick),
            )
            .add_session_systems(
                PostUpdate,
                (
                    sync_combat_markers,
                    inspector::battle_window_input,
                    update_combat_marker_positions_and_input,
                )
                    .chain()
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Layout)
                    .before(crate::units::micro_stacks::MicroCountersResolved)
                    .before(MapHoverResolved)
                    .in_set(PointerUiGeometryResolved),
            )
            .add_session_systems(
                PostUpdate,
                (
                    update_combat_presentation,
                    inspector::update_battle_inspector,
                )
                    .chain()
                    .after(SelectionResolved)
                    .before(crate::hud::HudApplied),
            );
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Resource)]
pub(crate) struct CombatVisibilityPolicy {
    side_a_visible: bool,
    side_b_visible: bool,
}

impl Default for CombatVisibilityPolicy {
    fn default() -> Self {
        Self {
            side_a_visible: true,
            side_b_visible: true,
        }
    }
}

impl CombatVisibilityPolicy {
    #[cfg(test)]
    pub(crate) const fn for_factions(side_a_visible: bool, side_b_visible: bool) -> Self {
        Self {
            side_a_visible,
            side_b_visible,
        }
    }

    pub(crate) fn permits(self, faction: FactionId) -> bool {
        match faction {
            FactionId::SideA => self.side_a_visible,
            FactionId::SideB => self.side_b_visible,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Resource)]
pub(crate) struct CombatPanelState {
    selected: Option<CombatId>,
    pinned: bool,
    completed_retention_remaining: Option<Duration>,
    visible: bool,
    position: Option<Vec2>,
    drag_offset: Option<Vec2>,
    page: usize,
    // Disposable dock geometry, never simulation or save authority.
    hud_bounds: Option<Rect>,
    hud_visible: Option<bool>,
    hud_scroll: f32,
    browse_side: usize,
}

impl CombatPanelState {
    pub(crate) const fn selected(self) -> Option<CombatId> {
        self.selected
    }

    pub(crate) fn contains_pointer(
        &self,
        cursor: Option<Vec2>,
        ui: crate::ui_theme::UiScaleContext,
    ) -> bool {
        self.visible
            && self.hud_visible != Some(false)
            && (self.drag_offset.is_some() || inspector::panel_contains(self, cursor, ui))
    }

    pub(crate) fn select(&mut self, combat_id: CombatId) {
        if self.selected != Some(combat_id) {
            self.pinned = true;
            self.page = 0;
        }
        self.selected = Some(combat_id);
        self.completed_retention_remaining = None;
        self.visible = true;
    }

    pub(crate) fn close(&mut self) {
        self.selected = None;
        self.completed_retention_remaining = None;
        self.visible = false;
        self.drag_offset = None;
    }

    fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        if self.pinned {
            self.completed_retention_remaining = None;
        }
    }

    fn advance_completed_retention(
        &mut self,
        status: CombatStatus,
        delta: Duration,
        retention: Duration,
    ) {
        if status == CombatStatus::Active || self.pinned {
            self.completed_retention_remaining = None;
            return;
        }
        let remaining = self.completed_retention_remaining.get_or_insert(retention);
        *remaining = remaining.saturating_sub(delta);
        if remaining.is_zero() {
            self.close();
        }
    }
}

/// Presentation-only switch for repeatable overlay measurements.
#[derive(Resource)]
pub(crate) struct CombatOverlaySettings {
    pub(crate) enabled: bool,
}
impl Default for CombatOverlaySettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Clone, Copy, Debug, Resource)]
pub(crate) struct CombatPanelSettings {
    completed_retention: Duration,
}

impl Default for CombatPanelSettings {
    fn default() -> Self {
        Self {
            completed_retention: Duration::from_secs(3),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
pub(crate) struct CombatPointerCapture {
    hovered: Option<CombatId>,
    panel_hovered: bool,
}

impl CombatPointerCapture {
    pub(crate) fn marker_under_pointer(&self) -> Option<CombatId> {
        self.hovered.filter(|_| !self.panel_hovered)
    }

    pub(crate) const fn blocks_map_pointer(&self) -> bool {
        self.hovered.is_some() || self.panel_hovered
    }

    #[cfg(test)]
    pub(crate) fn activate_for_test(&mut self) {
        self.panel_hovered = true;
    }
}

#[derive(Default, Resource)]
struct CombatPresentationCache {
    marker_revision: u64,
    arrow_revision: u64,
    preview_units: Vec<(UnitId, MicroHexCoord)>,
    preview_target: Option<MicroHexCoord>,
    marker_rebuild_count: u64,
    arrow_rebuild_count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CombatDetailCacheKey {
    selected: Option<CombatId>,
    visible: bool,
    combat_revision: u64,
    unit_revision: u64,
    map_revision: u64,
    occupancy_revision: u64,
    structure_revision: u64,
    operational_revision: u64,
    assignment_boundary: u64,
    policy: CombatVisibilityPolicy,
}

#[derive(Component)]
struct CombatBatch;

#[derive(Default, Resource)]
struct CombatBatchLayer(ManagedMeshLayer);

#[derive(Resource)]
struct CombatArrowMaterial(Handle<StandardMaterial>);

#[derive(Clone, Copy, Component)]
struct CombatMarker {
    id: CombatId,
    target: MicroHexCoord,
}

type CombatBatchQuery<'world, 'state> =
    Query<'world, 'state, &'static mut Visibility, With<CombatBatch>>;

#[derive(Clone, Copy, Debug)]
struct MarkerHitRegion {
    id: CombatId,
    minimum: Vec2,
    maximum: Vec2,
}

impl MarkerHitRegion {
    fn contains(self, cursor: Vec2) -> bool {
        cursor.cmpge(self.minimum).all() && cursor.cmple(self.maximum).all()
    }
}

fn projected_combat_marker_region(
    id: CombatId,
    screen_anchor: Vec2,
    ui: crate::ui_theme::UiScaleContext,
) -> MarkerHitRegion {
    let size = ui
        .ui_to_screen(Vec2::new(MARKER_WIDTH, MARKER_HEIGHT))
        .unwrap_or(Vec2::new(MARKER_WIDTH, MARKER_HEIGHT));
    let gap = ui.ui_to_screen(Vec2::splat(8.0)).map_or(8.0, |gap| gap.y);
    let minimum = Vec2::new(
        screen_anchor.x - size.x * 0.5,
        screen_anchor.y - size.y - gap,
    );
    MarkerHitRegion {
        id,
        minimum,
        maximum: minimum + size,
    }
}

/// Opt-in evidence uses the exact rendered marker, without selecting authority.
pub(crate) fn probe_marker_point(world: &mut World, id: CombatId) -> Option<Vec2> {
    let ui_scale = world.resource::<bevy::ui::UiScale>().0;
    let window = world.query::<&Window>().single(world).ok()?;
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale);
    let target = world
        .resource::<SimulationResource>()
        .state()
        .combat(id)?
        .target();
    let tile = world.resource::<SimulationResource>().tile(target)?;
    let center = micro_hex_center_xz(target);
    let position = Vec3::new(
        center.x,
        elevation_to_world_height(tile.elevation()) + MARKER_WORLD_CLEARANCE,
        center.y,
    );
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .ok()?;
    let screen = camera.world_to_viewport(transform, position).ok()?;
    let region = projected_combat_marker_region(id, screen, ui);
    Some((region.minimum + region.maximum) * 0.5)
}

const fn combat_markers_own_input(tool: crate::toolbar::ActiveMapTool) -> bool {
    !matches!(
        tool,
        crate::toolbar::ActiveMapTool::ObjectivePick
            | crate::toolbar::ActiveMapTool::OffensiveDraw
            | crate::toolbar::ActiveMapTool::OffensiveEdit
            | crate::toolbar::ActiveMapTool::FallbackDraw
            | crate::toolbar::ActiveMapTool::FrontLineDraw
            | crate::toolbar::ActiveMapTool::FrontLineEdit
    )
}

fn corps_front_line_assignment_gesture(
    keyboard: &ButtonInput<KeyCode>,
    state: &ech_sim::GameState,
    front_line: &crate::frontline::FrontLineToolState,
) -> bool {
    let control = keyboard.pressed(KeyCode::ControlLeft) || keyboard.pressed(KeyCode::ControlRight);
    control
        && front_line
            .selected_order()
            .and_then(|order_id| state.front_line_order(order_id))
            .and_then(|order| state.oob().formation(order.commanding_formation()))
            .is_some_and(|formation| formation.kind() == ech_sim::FormationKind::ArmyCorps)
}

#[cfg(test)]
fn cursor_over_detail_panel(cursor: Option<Vec2>, ui: crate::ui_theme::UiScaleContext) -> bool {
    ui.contains_top_right(
        cursor,
        12.0,
        DETAIL_PANEL_TOP,
        DETAIL_PANEL_WIDTH,
        DETAIL_PANEL_HEIGHT,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn cursor_over_current_combat_ui(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    simulation: &SimulationResource,
    policy: CombatVisibilityPolicy,
    selected: &CombatPanelState,
    map_tool: crate::toolbar::ActiveMapTool,
) -> bool {
    let panel_visible = selected.visible && selected.selected().is_some();
    if panel_visible
        && (selected.drag_offset.is_some() || inspector::panel_contains(selected, cursor, ui))
    {
        return true;
    }
    if !combat_markers_own_input(map_tool) {
        return false;
    }
    let Some(cursor) = cursor else {
        return false;
    };
    combat_marker_views(simulation, policy)
        .into_iter()
        .any(|view| {
            let Some(tile) = simulation.tile(view.target) else {
                return false;
            };
            let center = micro_hex_center_xz(view.target);
            let world = Vec3::new(
                center.x,
                elevation_to_world_height(tile.elevation()) + MARKER_WORLD_CLEARANCE,
                center.y,
            );
            let Ok(screen) = camera.world_to_viewport(camera_transform, world) else {
                return false;
            };
            projected_combat_marker_region(view.id, screen, ui).contains(cursor)
        })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CombatMarkerView {
    id: CombatId,
    target: MicroHexCoord,
    active_attackers: usize,
    active_defenders: usize,
    reserve_attackers: usize,
    reserve_defenders: usize,
    attackers_visible: bool,
    defenders_visible: bool,
    revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ParticipantSide {
    Attacker,
    Defender,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CombatParticipantView {
    side: ParticipantSide,
    unit_id: UnitId,
    origin: MicroHexCoord,
    axis: Option<HexDirection>,
    state: ParticipantState,
    strength: Option<u16>,
    organisation: Option<u16>,
    maximum_strength: Option<u16>,
    maximum_organisation: Option<u16>,
    type_symbol: &'static str,
    label: String,
    formation_id: Option<ech_sim::FormationId>,
    formation_label: String,
    organic_formation_label: String,
    duty_label: String,
    river_label: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GroundSupportView {
    summary: String,
    tooltip: String,
}

/// Report the last actual supported exchange. Hover disambiguates the
/// source and effect of AT and keeps unit identities out of hidden sides.
fn ground_support_view(
    report: &ech_sim::CombatSupportReport,
    attackers_visible: bool,
    defenders_visible: bool,
) -> Option<GroundSupportView> {
    let mut summary = Vec::new();
    let mut details = Vec::new();
    for (visible, side, short, reduction, source) in [
        (
            attackers_visible,
            "Attacker",
            "Atk",
            report.attacker_at,
            report.attacker_specialist,
        ),
        (
            defenders_visible,
            "Defender",
            "Def",
            report.defender_at,
            report.defender_specialist,
        ),
    ] {
        if visible && reduction > 0 {
            summary.push(format!("{short} AT {reduction}"));
            let provider = source.map_or_else(
                || "organic".to_owned(),
                |id| format!("with U{}", id.value()),
            );
            details.push(format!(
                "{side} AT ({provider}) cuts enemy armour fire by {reduction}."
            ));
        }
    }
    if defenders_visible && report.prepared_defence > 0 {
        summary.push(format!("Eng +{}", report.prepared_defence));
        let source = report
            .engineer
            .map_or_else(String::new, |id| format!(" U{}", id.value()));
        details.push(format!(
            "Engineers{source} add {} prepared defence.",
            report.prepared_defence
        ));
    }
    (!summary.is_empty()).then(|| GroundSupportView {
        summary: format!("t{} · {}", report.tick, summary.join(" · ")),
        tooltip: format!("Support at tick {}\n{}", report.tick, details.join("\n")),
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CombatDetailView {
    artillery: Option<String>,
    ground_support: Option<GroundSupportView>,
    id: CombatId,
    target: MicroHexCoord,
    terrain_label: String,
    started: String,
    start_tick: ech_sim::SimTick,
    next_resolution: ech_sim::SimTick,
    attacking_faction: FactionId,
    defending_faction: FactionId,
    status: CombatStatus,
    completion_reason: Option<ech_sim::CombatCompletionReason>,
    active_attackers: usize,
    active_defenders: usize,
    reserve_attackers: usize,
    reserve_defenders: usize,
    active_axes: u32,
    multi_axis_bonus_basis_points: u16,
    attacker_strength: Option<u32>,
    defender_strength: Option<u32>,
    attacker_organisation: Option<u32>,
    defender_organisation: Option<u32>,
    attackers_visible: bool,
    defenders_visible: bool,
    participants: Vec<CombatParticipantView>,
    advanced: Vec<UnitId>,
    remaining: Vec<UnitId>,
    attacker_readiness: ReadinessSummary,
    defender_readiness: ReadinessSummary,
}

pub(crate) fn maintain_combat_panel(
    time: Res<Time>,
    keyboard: Res<ButtonInput<KeyCode>>,
    simulation: Res<SimulationResource>,
    settings: Res<CombatPanelSettings>,
    focus: Option<Res<crate::ui_theme::UiInputCapture>>,
    front_line_tool: Option<Res<crate::frontline::FrontLineToolState>>,
    mut panel: ResMut<CombatPanelState>,
) {
    if keyboard.just_pressed(KeyCode::Escape)
        && panel.visible
        && !focus
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
        && !front_line_tool
            .as_deref()
            .is_some_and(|tool| tool.blocks_map_orders())
    {
        panel.close();
        return;
    }
    let Some(combat) = panel
        .selected
        .and_then(|combat_id| simulation.state().combat(combat_id))
    else {
        // A stale stable ID is still the user's selected battle. The retained
        // inspector shows an unavailable state until explicitly closed.
        return;
    };
    panel.advance_completed_retention(combat.status(), time.delta(), settings.completed_retention);
}

fn setup_combat_presentation(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: attack_colour(),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(CombatArrowMaterial(material));
}

fn sync_combat_markers(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    mut cache: ResMut<CombatPresentationCache>,
    mut markers: Query<(Entity, &CombatMarker, &mut Text)>,
) {
    let revision = simulation.state().combat_revision();
    if cache.marker_revision == revision && !policy.is_changed() {
        return;
    }
    let mut views = combat_marker_views(&simulation, *policy)
        .into_iter()
        .map(|view| (view.id, view))
        .collect::<BTreeMap<_, _>>();
    for (entity, marker, mut text) in &mut markers {
        if let Some(view) = views.remove(&marker.id) {
            let next = combat_marker_label(&view);
            if text.as_str() != next {
                **text = next;
            }
        } else {
            commands.entity(entity).despawn();
        }
    }
    for view in views.into_values() {
        commands.spawn((
            Name::new(format!("Combat marker {}", view.id)),
            Text::new(combat_marker_label(&view)),
            crate::ui_theme::widgets::label(13., 640),
            TextLayout::justify(Justify::Center),
            TextColor(crate::ui_theme::IVORY),
            Node {
                position_type: PositionType::Absolute,
                width: px(MARKER_WIDTH),
                height: px(MARKER_HEIGHT),
                padding: UiRect::axes(px(4.), px(2.)),
                border_radius: BorderRadius::all(px(3.)),
                border: UiRect::bottom(px(2.)),
                ..default()
            },
            BackgroundColor(combat_marker_background(false, false, false)),
            BorderColor::all(crate::ui_theme::BRASS),
            GlobalZIndex(crate::ui_theme::MAP_COMBAT_MARKER_Z),
            ZIndex(25),
            crate::units::CounterLabelObstacle,
            CombatMarker {
                id: view.id,
                target: view.target,
            },
        ));
    }
    cache.marker_revision = revision;
    cache.marker_rebuild_count = cache.marker_rebuild_count.saturating_add(1);
}

#[derive(bevy::ecs::system::SystemParam)]
struct MarkerSelection<'w> {
    relocation: Option<Res<'w, crate::relocation::RelocationUi>>,
    toolbar: ResMut<'w, crate::toolbar::ToolbarState>,
    map_tool: ResMut<'w, crate::toolbar::ActiveMapTool>,
    front_line: ResMut<'w, crate::frontline::FrontLineToolState>,
    formations: ResMut<'w, crate::operational_ui::FormationSelection>,
    units: ResMut<'w, MapSelection>,
}

#[allow(clippy::too_many_arguments)]
fn update_combat_marker_positions_and_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(Entity, &Camera), With<Camera3d>>,
    transform_helper: TransformHelper,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    command_cards: Option<Res<crate::command_cards::CorpsCommandCardPointerCapture>>,
    mut shared_capture: Option<ResMut<crate::ui_theme::UiInputCapture>>,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    overlay: Res<CombatOverlaySettings>,
    mut selected: ResMut<CombatPanelState>,
    mut capture: ResMut<CombatPointerCapture>,
    selection: MarkerSelection,
    mut markers: Query<(
        &CombatMarker,
        &mut BorderColor,
        &mut Node,
        &mut Visibility,
        &mut BackgroundColor,
    )>,
) {
    let MarkerSelection {
        relocation,
        mut toolbar,
        mut map_tool,
        mut front_line,
        mut formations,
        mut units,
    } = selection;
    let Some((window, (camera_entity, camera))) = windows.single().ok().zip(cameras.single().ok())
    else {
        capture.hovered = None;
        capture.panel_hovered = false;
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(
        window,
        ui_scale.as_deref().map_or(1.0, |scale| scale.0),
    );
    let Ok(camera_transform) = transform_helper.compute_global_transform(camera_entity) else {
        capture.hovered = None;
        capture.panel_hovered = false;
        return;
    };
    let marker_input_enabled = overlay.enabled
        && !relocation
            .as_deref()
            .is_some_and(crate::relocation::RelocationUi::blocks_map_orders)
        && !shared_capture
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::blocks_counter_click)
        && combat_markers_own_input(*map_tool)
        && !corps_front_line_assignment_gesture(&keyboard, simulation.state(), &front_line)
        && !command_cards
            .as_deref()
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer);
    let mut regions = Vec::new();
    for (marker, _, mut node, mut visibility, _) in &mut markers {
        if !overlay.enabled {
            *visibility = Visibility::Hidden;
            continue;
        }
        let Some(tile) = simulation.tile(marker.target) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let center = micro_hex_center_xz(marker.target);
        let world = Vec3::new(
            center.x,
            elevation_to_world_height(tile.elevation()) + MARKER_WORLD_CLEARANCE,
            center.y,
        );
        let Ok(screen) = camera.world_to_viewport(&camera_transform, world) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let region = projected_combat_marker_region(marker.id, screen, ui);
        if region.maximum.x < 0.0
            || region.maximum.y < 0.0
            || region.minimum.x > window.width()
            || region.minimum.y > window.height()
        {
            *visibility = Visibility::Hidden;
            continue;
        }
        let Some(minimum_ui) = ui.screen_to_ui(region.minimum) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        if node.left != px(minimum_ui.x) || node.top != px(minimum_ui.y) {
            node.left = px(minimum_ui.x);
            node.top = px(minimum_ui.y);
        }
        visibility.set_if_neq(Visibility::Visible);
        regions.push(region);
    }
    regions.sort_unstable_by_key(|region| region.id);
    capture.hovered = (marker_input_enabled && !capture.panel_hovered)
        .then(|| marker_at_cursor(window.cursor_position(), &regions))
        .flatten();
    let selected_is_visible = selected.visible && selected.selected().is_some();
    capture.panel_hovered = capture.panel_hovered
        || (selected_is_visible
            && inspector::panel_contains(&selected, window.cursor_position(), ui));
    if mouse.just_pressed(MouseButton::Left)
        && marker_input_enabled
        && !capture.panel_hovered
        && let Some(combat_id) =
            next_marker_at_cursor(window.cursor_position(), &regions, selected.selected())
    {
        if let Some(input) = shared_capture.as_deref_mut() {
            input.capture_battle_press();
        }
        selected.select(combat_id);
        if let Some(combat) = simulation.state().combat(combat_id) {
            let ids = marker_attackers(&simulation, combat, *policy);
            units.select_units(&ids, &simulation, false);
            units.set_selected(Some(combat.target()));
        }
        front_line.cancel();
        front_line.select_order(None);
        formations.clear();
        *map_tool = crate::toolbar::ActiveMapTool::None;
        toolbar.activate(crate::toolbar::ToolbarContext::CombatSelection);
    }

    let gun = units.single_selected_unit().filter(|&gun| {
        *map_tool == crate::toolbar::ActiveMapTool::None
            && crate::artillery_ui::controlled_guns(&simulation, gun).is_some()
    });
    for (marker, mut color, mut node, _, mut background) in &mut markers {
        let focused = selected.selected() == Some(marker.id);
        let assigned =
            gun.is_some_and(|id| simulation.state().artillery_target(id) == Some(marker.id));
        let eligible = gun.is_some_and(|id| {
            simulation
                .state()
                .artillery_target_eligibility(id, marker.id)
                .is_ok()
        });
        color.set_if_neq(BorderColor::all(if assigned {
            Color::srgb(0.36, 0.95, 0.75)
        } else if eligible {
            Color::srgb(1., 0.78, 0.2)
        } else {
            crate::ui_theme::BRASS
        }));
        let border = if focused || eligible || assigned {
            UiRect::all(px(2.))
        } else {
            UiRect::bottom(px(2.))
        };
        if node.border != border {
            node.border = border;
        }
        background.set_if_neq(BackgroundColor(combat_marker_background(
            focused,
            capture.hovered == Some(marker.id),
            front_line.selected_order().is_some(),
        )));
    }
}

fn marker_attackers(
    simulation: &SimulationResource,
    combat: &ActiveCombat,
    policy: CombatVisibilityPolicy,
) -> Vec<UnitId> {
    // The report also retains former attackers who may now have unrelated orders.
    combat
        .attackers()
        .map(CombatParticipant::unit_id)
        .filter(|&id| {
            simulation.state().engagement_for_unit(id) == Some(combat.id())
                && simulation
                    .unit(id)
                    .is_some_and(|unit| unit.is_on_map() && policy.permits(unit.faction()))
        })
        .collect()
}

fn combat_marker_background(selected: bool, hovered: bool, _inspecting_front: bool) -> Color {
    if selected {
        Color::srgb(0.64, 0.22, 0.10)
    } else if hovered {
        Color::srgb(0.48, 0.19, 0.10)
    } else {
        Color::srgb(0.29, 0.12, 0.10)
    }
}

#[allow(clippy::too_many_arguments)]
fn update_combat_presentation(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    map_tool: Res<crate::toolbar::ActiveMapTool>,
    policy: Res<CombatVisibilityPolicy>,
    overlay: Res<CombatOverlaySettings>,
    mut cache: ResMut<CombatPresentationCache>,
    mut layer: ResMut<CombatBatchLayer>,
    material: Res<CombatArrowMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut batches: CombatBatchQuery,
) {
    if !overlay.enabled {
        for mut visibility in &mut batches {
            *visibility = Visibility::Hidden;
        }
        return;
    }
    if overlay.is_changed() {
        for mut visibility in &mut batches {
            *visibility = Visibility::Visible;
        }
    }
    let revision = simulation.state().combat_revision();
    let preview_target = map_tool_owns_attack(*map_tool)
        .then(|| selection.hovered())
        .flatten();
    let preview_ids = attack_preview_units(&simulation, &selection, *map_tool);
    let preview_units = preview_ids
        .iter()
        .filter_map(|unit_id| {
            simulation
                .unit(*unit_id)
                .map(|unit| (*unit_id, unit.position()))
        })
        .collect::<Vec<_>>();
    if combat_arrows_need_rebuild(
        &cache,
        revision,
        &preview_units,
        preview_target,
        policy.is_changed(),
    ) {
        let mut geometry = combat_axis_arrow_geometry(&simulation, *policy);
        if let Some(target) = preview_target.filter(|_| !preview_ids.is_empty())
            && let Some(tile) = simulation.tile(target)
        {
            let target_xz = micro_hex_center_xz(target);
            let end = Vec3::new(
                target_xz.x,
                elevation_to_world_height(tile.elevation()) + 0.74,
                target_xz.y,
            );
            for (_, coordinate) in &preview_units {
                let origin = micro_hex_center_xz(*coordinate);
                geometry.push((Vec3::new(origin.x, end.y, origin.y), end));
            }
        }
        let change = layer.0.apply(combat_geometry(&geometry), &mut meshes);
        match change {
            ManagedMeshChange::None => {}
            ManagedMeshChange::Hide(entity) => {
                if let Ok(mut visibility) = batches.get_mut(entity) {
                    *visibility = Visibility::Hidden;
                }
            }
            ManagedMeshChange::Show(entity) => {
                if let Ok(mut visibility) = batches.get_mut(entity) {
                    *visibility = Visibility::Visible;
                }
            }
            ManagedMeshChange::Spawn(handle) => {
                let entity = commands
                    .spawn((
                        Name::new("Batched active-combat axis arrows"),
                        Mesh3d(handle),
                        MeshMaterial3d(material.0.clone()),
                        Visibility::Visible,
                        CombatBatch,
                    ))
                    .id();
                layer.0.set_entity(entity);
            }
        }
        cache.arrow_revision = revision;
        cache.preview_units = preview_units;
        cache.preview_target = preview_target;
        cache.arrow_rebuild_count = cache.arrow_rebuild_count.saturating_add(1);
    }
}

fn combat_marker_views(
    simulation: &SimulationResource,
    policy: CombatVisibilityPolicy,
) -> Vec<CombatMarkerView> {
    simulation
        .state()
        .combats()
        .filter(|combat| {
            combat.status() == CombatStatus::Active && policy.permits(combat.attacking_faction())
        })
        .map(|combat| CombatMarkerView {
            id: combat.id(),
            target: combat.target(),
            active_attackers: combat.active_attackers().count(),
            active_defenders: if policy.permits(combat.defending_faction()) {
                combat.active_defenders().count()
            } else {
                0
            },
            reserve_attackers: combat.reserve_attackers().count(),
            reserve_defenders: if policy.permits(combat.defending_faction()) {
                combat.reserve_defenders().count()
            } else {
                0
            },
            attackers_visible: policy.permits(combat.attacking_faction()),
            defenders_visible: policy.permits(combat.defending_faction()),
            revision: combat.revision(),
        })
        .collect()
}

fn combat_marker_label(view: &CombatMarkerView) -> String {
    let count = |visible, value: usize| {
        if visible {
            value.to_string()
        } else {
            "?".to_owned()
        }
    };
    format!(
        "BATTLE\nA{} D{}",
        count(view.attackers_visible, view.active_attackers),
        count(view.defenders_visible, view.active_defenders)
    )
}

fn marker_at_cursor(cursor: Option<Vec2>, regions: &[MarkerHitRegion]) -> Option<CombatId> {
    let cursor = cursor?;
    regions
        .iter()
        .find(|region| region.contains(cursor))
        .map(|region| region.id)
}

/// Repeated clicks cycle overlapping local markers in stable CombatId order.
fn next_marker_at_cursor(
    cursor: Option<Vec2>,
    regions: &[MarkerHitRegion],
    selected: Option<CombatId>,
) -> Option<CombatId> {
    let cursor = cursor?;
    let mut hits = regions
        .iter()
        .filter(|region| region.contains(cursor))
        .map(|region| region.id)
        .collect::<Vec<_>>();
    hits.sort_unstable();
    hits.dedup();
    hits.iter()
        .copied()
        .find(|id| selected.is_some_and(|selected| *id > selected))
        .or_else(|| hits.first().copied())
}

fn combat_arrows_need_rebuild(
    cache: &CombatPresentationCache,
    revision: u64,
    preview_units: &[(UnitId, MicroHexCoord)],
    preview_target: Option<MicroHexCoord>,
    policy_changed: bool,
) -> bool {
    policy_changed
        || cache.arrow_revision != revision
        || cache.preview_units != preview_units
        || cache.preview_target != preview_target
}

#[cfg(test)]
fn combat_detail_unit_ids(
    simulation: &SimulationResource,
    selected: Option<CombatId>,
) -> Vec<UnitId> {
    let mut ids = selected
        .and_then(|id| simulation.state().combat(id))
        .map_or_else(Vec::new, |combat| {
            combat
                .attackers()
                .chain(combat.defenders())
                .map(CombatParticipant::unit_id)
                .collect()
        });
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn attack_preview_units(
    simulation: &SimulationResource,
    selection: &MapSelection,
    map_tool: crate::toolbar::ActiveMapTool,
) -> Vec<UnitId> {
    if !map_tool_owns_attack(map_tool) {
        return Vec::new();
    }
    let Some(target) = selection.hovered() else {
        return Vec::new();
    };
    let ids = selection.units().iter().collect::<Vec<_>>();
    simulation
        .state()
        .attack_eligibilities(&ids, target)
        .into_iter()
        .filter_map(|(unit_id, result)| result.is_ok().then_some(unit_id))
        .collect()
}

fn combat_axis_arrow_geometry(
    simulation: &SimulationResource,
    policy: CombatVisibilityPolicy,
) -> Vec<(Vec3, Vec3)> {
    let mut geometry = Vec::new();
    for combat in simulation.state().combats().filter(|combat| {
        combat.status() == CombatStatus::Active && policy.permits(combat.attacking_faction())
    }) {
        let Some(tile) = simulation.tile(combat.target()) else {
            continue;
        };
        let target_xz = micro_hex_center_xz(combat.target());
        let target = Vec3::new(
            target_xz.x,
            elevation_to_world_height(tile.elevation()) + 0.72,
            target_xz.y,
        );
        let origins = combat
            .active_attackers()
            .filter_map(|participant| participant.axis().map(|axis| (axis, participant.origin())))
            .collect::<BTreeMap<_, _>>();
        for origin in origins.values() {
            let origin_xz = micro_hex_center_xz(*origin);
            geometry.push((Vec3::new(origin_xz.x, target.y, origin_xz.y), target));
        }
    }
    geometry
}

#[cfg(test)]
fn build_combat_detail_view(
    simulation: &SimulationResource,
    combat: &ActiveCombat,
) -> CombatDetailView {
    build_visible_combat_detail_view(simulation, combat, CombatVisibilityPolicy::default())
}

fn build_visible_combat_detail_view(
    simulation: &SimulationResource,
    combat: &ActiveCombat,
    policy: CombatVisibilityPolicy,
) -> CombatDetailView {
    let mut participants = Vec::new();
    for (side, participant) in combat
        .attackers()
        .map(|participant| (ParticipantSide::Attacker, participant))
        .chain(
            combat
                .defenders()
                .map(|participant| (ParticipantSide::Defender, participant)),
        )
    {
        let faction = match side {
            ParticipantSide::Attacker => combat.attacking_faction(),
            ParticipantSide::Defender => combat.defending_faction(),
        };
        if !policy.permits(faction) {
            continue;
        }
        let unit = simulation.unit(participant.unit_id());
        let present = unit.filter(|unit| unit.is_on_map());
        let formation = relevant_formation(simulation, participant.unit_id());
        let organic = simulation
            .state()
            .oob()
            .battalion_formation_for_unit(participant.unit_id())
            .or_else(|| {
                simulation
                    .state()
                    .oob()
                    .hq_formation_for_unit(participant.unit_id())
            })
            .and_then(|formation| {
                simulation
                    .state()
                    .oob()
                    .administrative_parent(formation.id())
            });
        participants.push(CombatParticipantView {
            side,
            unit_id: participant.unit_id(),
            origin: participant.origin(),
            axis: participant.axis(),
            state: participant.state(),
            strength: present.map(|unit| unit.strength().value()),
            organisation: present.map(|unit| unit.organisation().value()),
            maximum_strength: present.map(|unit| unit.maximum_strength().value()),
            maximum_organisation: present.map(|unit| unit.maximum_organisation().value()),
            type_symbol: unit.map_or("?", crate::military::role),
            label: unit.map_or_else(
                || "Unavailable unit".to_owned(),
                |unit| unit.technical_label().to_owned(),
            ),
            formation_id: formation.map(ech_sim::FormationRecord::id),
            formation_label: immediate_formation_label(simulation, participant.unit_id()),
            organic_formation_label: organic.map_or_else(
                || "Unassigned".to_owned(),
                |formation| formation.technical_label().to_owned(),
            ),
            duty_label: present
                .and_then(|unit| simulation.state().unit_duty(unit.id()))
                .map_or_else(
                    || "Unavailable".to_owned(),
                    |duty| format!("{} | {}", duty.role.label(), duty.execution.label()),
                ),
            river_label: (side == ParticipantSide::Attacker
                && simulation.state().river_crossings().enabled())
            .then(|| {
                let rivers = simulation.state().river_crossings();
                match rivers.presence(participant.origin(), combat.target()) {
                    ech_core::imported_rivers::RiverPresence::Present { class } => format!(
                        "River class {class}: attack {}%",
                        rivers.attack_remaining_basis_points(participant.origin(), combat.target())
                            / 100
                    ),
                    ech_core::imported_rivers::RiverPresence::Absent => "No river penalty".into(),
                    ech_core::imported_rivers::RiverPresence::Unresolved => {
                        "River unknown: no effect".into()
                    }
                }
            }),
        });
    }
    participants.sort_unstable_by_key(|participant| {
        (
            participant.side as u8,
            participant.formation_id,
            participant.unit_id,
        )
    });
    participants.dedup_by_key(|participant| (participant.side as u8, participant.unit_id));
    // Only participants still committed to this engagement contribute to its
    // current condition. Formation reserves elsewhere and departed participants
    // are not battle reserves or current battle strength.
    let condition = |side: ParticipantSide, visible: bool| {
        let current = participants
            .iter()
            .filter(|participant| {
                participant.side == side
                    && matches!(
                        participant.state,
                        ParticipantState::Active | ParticipantState::Reserve
                    )
            })
            .collect::<Vec<_>>();
        let known = visible
            && !current.is_empty()
            && current.iter().all(|participant| {
                participant.strength.is_some() && participant.organisation.is_some()
            });
        let readiness = derive_readiness(
            simulation.state(),
            current.iter().map(|participant| participant.unit_id),
        );
        (readiness, known && readiness.combat_unit_count > 0)
    };
    let attackers_visible = policy.permits(combat.attacking_faction());
    let defenders_visible = policy.permits(combat.defending_faction());
    let (attacker_readiness, attacker_known) =
        condition(ParticipantSide::Attacker, attackers_visible);
    let (defender_readiness, defender_known) =
        condition(ParticipantSide::Defender, defenders_visible);
    let battalion_count = |side, state| {
        participants
            .iter()
            .filter(|participant| {
                participant.side == side
                    && participant.state == state
                    && simulation
                        .unit(participant.unit_id)
                        .is_some_and(|unit| unit.role() == ech_sim::UnitRole::Battalion)
            })
            .count()
    };
    let terrain = simulation.tile(combat.target()).map(|tile| tile.terrain());
    CombatDetailView {
        ground_support: simulation
            .state()
            .combat_support_report(combat.id())
            .and_then(|report| ground_support_view(report, attackers_visible, defenders_visible)),
        artillery: simulation
            .state()
            .fire_support_report(combat.id())
            .and_then(|report| {
                let attack = attackers_visible
                    .then_some(report.attack)
                    .filter(|&n| n != 0);
                let defence = defenders_visible
                    .then_some(report.defence)
                    .filter(|&n| n != 0);
                let contribution = match (attack, defence) {
                    (Some(a), Some(d)) => format!("Atk +{a} · Def +{d}"),
                    (Some(a), None) => format!("Attack +{a}"),
                    (None, Some(d)) => format!("Defence +{d}"),
                    (None, None) => return None,
                };
                Some(format!("Artillery t{} · {contribution}", report.tick))
            }),
        id: combat.id(),
        target: combat.target(),
        terrain_label: terrain.map_or_else(
            || "Terrain unavailable".to_owned(),
            |terrain| format!("{terrain:?}"),
        ),
        start_tick: combat.started_at(),
        next_resolution: combat.next_resolution_tick(),
        started: simulation
            .clock()
            .calendar_at(combat.started_at())
            .date_time_string(),
        attacking_faction: combat.attacking_faction(),
        defending_faction: combat.defending_faction(),
        status: combat.status(),
        completion_reason: combat.completion_reason(),
        active_attackers: battalion_count(ParticipantSide::Attacker, ParticipantState::Active),
        active_defenders: battalion_count(ParticipantSide::Defender, ParticipantState::Active),
        reserve_attackers: battalion_count(ParticipantSide::Attacker, ParticipantState::Reserve),
        reserve_defenders: battalion_count(ParticipantSide::Defender, ParticipantState::Reserve),
        active_axes: if attackers_visible {
            combat.active_attack_axis_count()
        } else {
            0
        },
        multi_axis_bonus_basis_points: if attackers_visible {
            simulation
                .state()
                .combat_rules()
                .multi_axis_bonus(combat.active_attack_axis_count())
                .value()
        } else {
            0
        },
        attacker_strength: attacker_known
            .then_some(u32::from(attacker_readiness.personnel_strength_bps)),
        defender_strength: defender_known
            .then_some(u32::from(defender_readiness.personnel_strength_bps)),
        attacker_organisation: attacker_known
            .then_some(u32::from(attacker_readiness.organisation_bps)),
        defender_organisation: defender_known
            .then_some(u32::from(defender_readiness.organisation_bps)),
        attackers_visible,
        defenders_visible,
        participants,
        advanced: if attackers_visible {
            combat.advanced_attackers().to_vec()
        } else {
            Vec::new()
        },
        remaining: if attackers_visible {
            combat.remaining_attackers().to_vec()
        } else {
            Vec::new()
        },
        attacker_readiness,
        defender_readiness,
    }
}

fn immediate_formation_label(simulation: &SimulationResource, unit_id: UnitId) -> String {
    relevant_formation(simulation, unit_id).map_or_else(
        || "Unassigned".to_owned(),
        |formation| formation.technical_label().to_owned(),
    )
}

fn relevant_formation(
    simulation: &SimulationResource,
    unit_id: UnitId,
) -> Option<&ech_sim::FormationRecord> {
    let oob = simulation.state().oob();
    let tick = simulation.clock().elapsed();
    let formation = oob
        .battalion_formation_for_unit(unit_id)
        .or_else(|| oob.hq_formation_for_unit(unit_id));
    formation.and_then(|formation| {
        oob.effective_parent(formation.id(), tick)
            .or(Some(formation))
    })
}

fn attack_colour() -> Color {
    Color::srgb(0.95, 0.08, 0.06)
}

fn combat_geometry(arrows: &[(Vec3, Vec3)]) -> GeneratedGeometry {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for &(start, end) in arrows {
        let direction = Vec2::new(end.x - start.x, end.z - start.z).normalize_or_zero();
        let side = Vec2::new(-direction.y, direction.x) * 0.12;
        let tip_back = Vec2::new(end.x, end.z) - direction * 0.55;
        let Some(base) = u32::try_from(positions.len()).ok() else {
            break;
        };
        positions.extend([
            [start.x + side.x, start.y, start.z + side.y],
            [start.x - side.x, start.y, start.z - side.y],
            [tip_back.x - side.x, end.y, tip_back.y - side.y],
            [tip_back.x + side.x, end.y, tip_back.y + side.y],
            [end.x, end.y, end.z],
            [tip_back.x - side.x * 2.2, end.y, tip_back.y - side.y * 2.2],
            [tip_back.x + side.x * 2.2, end.y, tip_back.y + side.y * 2.2],
        ]);
        indices.extend([
            base,
            base + 1,
            base + 2,
            base,
            base + 2,
            base + 3,
            base + 4,
            base + 5,
            base + 6,
        ]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    GeneratedGeometry::from_mesh_data(MeshData {
        positions,
        normals,
        indices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battle_markers_are_opaque_in_all_contexts() {
        for selected in [false, true] {
            for hovered in [false, true] {
                assert_eq!(
                    combat_marker_background(selected, hovered, true).alpha(),
                    1.0
                );
            }
        }
    }
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{GameCommand, GameState, MovementProfile, Unit};

    fn preview_fixture() -> (SimulationResource, MapSelection) {
        let origin = MicroHexCoord::new(0, 0);
        let target = MicroHexCoord::new(1, 0);
        let distant = MicroHexCoord::new(-2, 0);
        let mut map = MicroHexMap::new();
        for coordinate in [origin, target, distant] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for (id, faction, coordinate) in [
            (1, FactionId::SideA, origin),
            (2, FactionId::SideA, distant),
            (3, FactionId::SideB, target),
            (4, FactionId::SideA, origin),
        ] {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    faction,
                    format!("U{id}"),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        let simulation = SimulationResource::new(state);
        let mut selection = MapSelection::default();
        selection.set_hovered(Some(target));
        selection.select_unit(UnitId::new(2), FactionId::SideA, false);
        selection.select_unit(UnitId::new(1), FactionId::SideA, true);
        (simulation, selection)
    }

    pub(super) fn active_combat_fixture() -> SimulationResource {
        let (mut simulation, _) = preview_fixture();
        let _ = simulation.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target: MicroHexCoord::new(1, 0),
        });
        simulation
    }

    fn destination_contact_fixture() -> (SimulationResource, CombatId) {
        let (mut simulation, _) = preview_fixture();
        let result = simulation.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: UnitId::new(1),
            destination: MicroHexCoord::new(1, 0),
            append: false,
        });
        let ech_sim::CommandResult::DestinationIntentSet {
            immediate_contact: Some(contact),
            ..
        } = result
        else {
            panic!("adjacent destination contact expected");
        };
        (
            simulation,
            contact.combat_id.expect("accepted contact has a combat ID"),
        )
    }

    pub(super) fn reserve_combat_fixture() -> SimulationResource {
        let target = MicroHexCoord::new(0, 0);
        let neighbours = target.checked_neighbours().unwrap();
        let mut map = MicroHexMap::new();
        for coordinate in std::iter::once(target).chain(neighbours) {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for id in 1..=4 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("A{id}"),
                    neighbours[0],
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        for id in 5..=7 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("A{id}"),
                    neighbours[3],
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state
            .insert_unit(Unit::new(
                UnitId::new(100),
                FactionId::SideB,
                "D100",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        let mut simulation = SimulationResource::new(state);
        let _ = simulation.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: (1..=7).map(UnitId::new).collect(),
            target,
        });
        simulation
    }

    #[test]
    fn attack_arrow_is_visually_distinct_and_hostile() {
        assert_ne!(
            attack_colour(),
            crate::movement::RouteArrowConfig::default().preview_colour
        );
    }

    #[test]
    fn visibility_policy_is_an_explicit_future_intelligence_boundary() {
        let policy = CombatVisibilityPolicy {
            side_a_visible: true,
            side_b_visible: false,
        };
        assert!(policy.permits(FactionId::SideA));
        assert!(!policy.permits(FactionId::SideB));
    }

    #[test]
    fn marker_and_detail_rebuild_keys_are_revision_driven() {
        let cache = CombatPresentationCache {
            arrow_revision: 7,
            preview_units: vec![(UnitId::new(2), MicroHexCoord::new(0, 0))],
            preview_target: Some(MicroHexCoord::new(1, 0)),
            ..default()
        };
        assert!(!combat_arrows_need_rebuild(
            &cache,
            7,
            &[(UnitId::new(2), MicroHexCoord::new(0, 0))],
            Some(MicroHexCoord::new(1, 0)),
            false
        ));
        assert!(combat_arrows_need_rebuild(
            &cache,
            8,
            &[(UnitId::new(2), MicroHexCoord::new(0, 0))],
            Some(MicroHexCoord::new(1, 0)),
            false
        ));
        assert!(combat_arrows_need_rebuild(
            &cache,
            7,
            &[(UnitId::new(2), MicroHexCoord::new(0, 1))],
            Some(MicroHexCoord::new(1, 0)),
            false
        ));
    }

    #[test]
    fn attack_preview_uses_only_selected_eligible_units_without_mutation() {
        let (simulation, selection) = preview_fixture();
        let before = simulation.state().clone();
        assert_eq!(
            attack_preview_units(
                &simulation,
                &selection,
                crate::toolbar::ActiveMapTool::Attack,
            ),
            [UnitId::new(1)]
        );
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn attack_preview_is_owned_only_by_attack_tool() {
        let (simulation, selection) = preview_fixture();
        for tool in [
            crate::toolbar::ActiveMapTool::None,
            crate::toolbar::ActiveMapTool::Move,
            crate::toolbar::ActiveMapTool::Attack,
            crate::toolbar::ActiveMapTool::FrontLineDraw,
            crate::toolbar::ActiveMapTool::FrontLineEdit,
        ] {
            let preview = attack_preview_units(&simulation, &selection, tool);
            if tool == crate::toolbar::ActiveMapTool::Attack {
                assert_eq!(preview, [UnitId::new(1)]);
            } else {
                assert!(preview.is_empty());
            }
        }
    }

    #[test]
    fn one_visible_combat_creates_one_marker_view_with_authoritative_counts() {
        let simulation = active_combat_fixture();
        let views = combat_marker_views(&simulation, CombatVisibilityPolicy::default());
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].active_attackers, 1);
        assert_eq!(views[0].active_defenders, 1);
        assert!(combat_marker_label(&views[0]).contains("A1 D1"));
    }

    #[test]
    fn joining_participant_changes_marker_count_and_revision() {
        let mut simulation = active_combat_fixture();
        let before = combat_marker_views(&simulation, CombatVisibilityPolicy::default());
        let _ = simulation.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(4)],
            target: MicroHexCoord::new(1, 0),
        });
        let after = combat_marker_views(&simulation, CombatVisibilityPolicy::default());
        assert_eq!(before[0].id, after[0].id);
        assert_eq!(after[0].active_attackers, 2);
        assert!(after[0].revision > before[0].revision);
    }

    #[test]
    fn reopening_marker_selects_reserves_but_excludes_withdrawn_attackers() {
        let mut sim = reserve_combat_fixture();
        let battle = sim.state().combats().next().unwrap();
        let id = battle.id();
        let unit_id = battle.active_attackers().next().unwrap().unit_id();
        let policy = CombatVisibilityPolicy::default();
        assert_eq!(marker_attackers(&sim, battle, policy).len(), 7);
        let _ = sim.apply_command(&GameCommand::ClearMovementPlan { unit_id });
        let battle = sim.state().combat(id).unwrap();
        assert!(battle.attackers().any(|p| p.unit_id() == unit_id));
        let selected = marker_attackers(&sim, battle, policy);
        assert_eq!(selected.len(), 6);
        assert!(!selected.contains(&unit_id));
        assert!(
            marker_attackers(
                &sim,
                battle,
                CombatVisibilityPolicy::for_factions(false, true)
            )
            .is_empty()
        );
    }

    #[test]
    fn combat_revision_updates_retain_marker_entities() {
        let mut app = App::new();
        app.insert_resource(active_combat_fixture());
        app.init_resource::<CombatVisibilityPolicy>();
        app.init_resource::<CombatPresentationCache>();
        app.add_systems(Update, sync_combat_markers);
        app.update();
        let original = app
            .world_mut()
            .query_filtered::<Entity, With<CombatMarker>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![UnitId::new(4)],
                target: MicroHexCoord::new(1, 0),
            });
        app.update();
        let current = app
            .world_mut()
            .query_filtered::<Entity, With<CombatMarker>>()
            .single(app.world())
            .unwrap();
        assert_eq!(original, current);
        assert!(app.world().get::<Text>(current).unwrap().contains("A2 D1"));
    }

    #[test]
    fn marker_hit_testing_selects_stable_combat_id_and_blocks_map_area() {
        let regions = [MarkerHitRegion {
            id: CombatId::new(4),
            minimum: Vec2::new(10.0, 20.0),
            maximum: Vec2::new(90.0, 60.0),
        }];
        assert_eq!(
            marker_at_cursor(Some(Vec2::new(30.0, 30.0)), &regions),
            Some(CombatId::new(4))
        );
        let capture = CombatPointerCapture {
            hovered: Some(CombatId::new(4)),
            panel_hovered: false,
        };
        assert!(capture.blocks_map_pointer());
        assert!(
            CombatPointerCapture {
                hovered: None,
                panel_hovered: true,
            }
            .blocks_map_pointer()
        );
    }

    #[test]
    fn overlapping_battles_cycle_without_merging_engagement_identity() {
        let regions = [CombatId::new(3), CombatId::new(8)].map(|id| MarkerHitRegion {
            id,
            minimum: Vec2::ZERO,
            maximum: Vec2::splat(100.0),
        });
        let cursor = Some(Vec2::splat(20.0));
        assert_eq!(
            next_marker_at_cursor(cursor, &regions, None),
            Some(CombatId::new(3))
        );
        assert_eq!(
            next_marker_at_cursor(cursor, &regions, Some(CombatId::new(3))),
            Some(CombatId::new(8))
        );
        assert_eq!(
            next_marker_at_cursor(cursor, &regions, Some(CombatId::new(8))),
            Some(CombatId::new(3))
        );
    }

    #[test]
    fn participant_ids_are_unique_and_missing_battle_identity_is_retained() {
        let simulation = reserve_combat_fixture();
        let id = simulation.state().combats().next().unwrap().id();
        let ids = combat_detail_unit_ids(&simulation, Some(id));
        assert_eq!(ids.len(), 8);
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        let before = simulation.state().clone();
        let mut panel = CombatPanelState::default();
        panel.select(CombatId::new(u64::MAX));
        let mut app = App::new();
        app.insert_resource(simulation);
        app.insert_resource(panel);
        app.init_resource::<CombatPanelSettings>();
        app.init_resource::<Time>();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.add_systems(Update, maintain_combat_panel);
        app.update();
        assert_eq!(
            app.world().resource::<CombatPanelState>().selected(),
            Some(CombatId::new(u64::MAX))
        );
        assert!(app.world().resource::<CombatPanelState>().visible);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn opening_and_paging_battle_does_not_change_simulation_outcomes() {
        let mut inspected = reserve_combat_fixture();
        let mut baseline = reserve_combat_fixture();
        let id = inspected.state().combats().next().unwrap().id();
        let mut panel = CombatPanelState::default();
        panel.select(id);
        for _ in 0..40 {
            let _ = build_combat_detail_view(&inspected, inspected.state().combat(id).unwrap());
            panel.page = panel.page.saturating_add(1);
            panel.toggle_pin();
            inspected.advance_one_tick();
            baseline.advance_one_tick();
        }
        assert_eq!(inspected.state(), baseline.state());
        assert_eq!(panel.selected(), Some(id));
    }

    #[test]
    fn combat_marker_panel_selection_preserves_destination_intent() {
        let unit_id = UnitId::new(1);
        let (simulation, combat_id) = destination_contact_fixture();
        let before = simulation
            .state()
            .destination_intent(unit_id)
            .cloned()
            .expect("contact retains the destination intent");
        let mut panel = CombatPanelState::default();

        panel.select(combat_id);

        assert_eq!(panel.selected(), Some(combat_id));
        assert_eq!(
            simulation.state().destination_intent(unit_id),
            Some(&before)
        );
        assert!(before.status().is_active());
    }

    #[test]
    fn projected_marker_hit_region_matches_scaled_visual_at_supported_viewports() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let anchor = viewport * 0.5;
            let region = projected_combat_marker_region(CombatId::new(7), anchor, ui);
            let expected_size = Vec2::new(MARKER_WIDTH, MARKER_HEIGHT) * scale;
            let expected_gap = 8.0 * scale;

            assert!(((region.maximum - region.minimum) - expected_size).length() < 0.000_1);
            assert!(
                (region.minimum
                    - Vec2::new(
                        anchor.x - expected_size.x * 0.5,
                        anchor.y - expected_size.y - expected_gap,
                    ))
                .length()
                    < 0.000_1
            );
            let visual_minimum = ui
                .screen_to_ui(region.minimum)
                .and_then(|minimum| ui.ui_to_screen(minimum))
                .expect("a finite marker corner round-trips through authored UI space");
            assert!((visual_minimum - region.minimum).length() < 0.000_1);
            assert_eq!(
                marker_at_cursor(Some((region.minimum + region.maximum) * 0.5), &[region]),
                Some(CombatId::new(7))
            );
            assert_eq!(
                marker_at_cursor(
                    Some(Vec2::new(region.maximum.x + 0.01, region.maximum.y)),
                    &[region],
                ),
                None
            );
        }
    }

    #[test]
    fn frontline_tools_exclusively_own_pointer_input_over_combat_markers() {
        assert!(!combat_markers_own_input(
            crate::toolbar::ActiveMapTool::FallbackDraw
        ));
        assert!(!combat_markers_own_input(
            crate::toolbar::ActiveMapTool::FrontLineDraw
        ));
        assert!(!combat_markers_own_input(
            crate::toolbar::ActiveMapTool::FrontLineEdit
        ));
        assert!(combat_markers_own_input(
            crate::toolbar::ActiveMapTool::None
        ));
        assert!(combat_markers_own_input(
            crate::toolbar::ActiveMapTool::Move
        ));
        assert!(combat_markers_own_input(
            crate::toolbar::ActiveMapTool::Attack
        ));
    }

    #[test]
    fn corps_frontline_ctrl_assignment_takes_precedence_over_combat_markers() {
        let mut state = ech_sim::build_provisional_scenario(
            ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                .unwrap(),
        )
        .unwrap();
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
        let mut front_line = crate::frontline::FrontLineToolState::default();
        front_line.select_order(Some(order_id));
        let mut keyboard = ButtonInput::<KeyCode>::default();
        keyboard.press(KeyCode::ControlLeft);

        assert!(corps_front_line_assignment_gesture(
            &keyboard,
            &state,
            &front_line
        ));
        keyboard.release(KeyCode::ControlLeft);
        assert!(!corps_front_line_assignment_gesture(
            &keyboard,
            &state,
            &front_line
        ));
    }

    #[test]
    fn combat_detail_panel_does_not_cover_clock_controls_at_supported_scales() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let clock_button = ui
                .ui_to_screen(Vec2::new(ui.logical_size().x - 100.0, 94.0))
                .unwrap();
            assert!(crate::clock::cursor_over_clock_panel(
                Some(clock_button),
                ui
            ));
            assert!(!cursor_over_detail_panel(Some(clock_button), ui));

            let detail_header = ui
                .ui_to_screen(Vec2::new(
                    ui.logical_size().x - DETAIL_PANEL_WIDTH * 0.5 - 12.0,
                    DETAIL_PANEL_TOP + 18.0,
                ))
                .unwrap();
            assert!(cursor_over_detail_panel(Some(detail_header), ui));
            assert!(!crate::clock::cursor_over_clock_panel(
                Some(detail_header),
                ui
            ));
        }
    }

    #[test]
    fn combat_support_summary_hides_unobserved_sources_and_retains_true_tick() {
        let report = ech_sim::CombatSupportReport {
            tick: 33,
            attacker_at: 2,
            defender_at: 7,
            prepared_defence: 4,
            attacker_specialist: None,
            defender_specialist: Some(UnitId::new(1081)),
            engineer: Some(UnitId::new(1083)),
        };
        let own = ground_support_view(&report, true, false).unwrap();
        assert_eq!(own.summary, "t33 · Atk AT 2");
        assert!(own.tooltip.contains("organic"));
        assert!(!own.tooltip.contains("108"));
        let defence = ground_support_view(&report, false, true).unwrap();
        assert_eq!(defence.summary, "t33 · Def AT 7 · Eng +4");
        assert!(defence.tooltip.contains("U1081") && defence.tooltip.contains("U1083"));
        assert!(!defence.tooltip.contains("organic"));
        assert!(ground_support_view(&report, false, false).is_none());
        assert!(ground_support_view(&Default::default(), true, true).is_none());
    }

    #[test]
    fn detail_view_separates_engaged_and_reserve_and_is_read_only() {
        let simulation = reserve_combat_fixture();
        let before = simulation.state().clone();
        let combat = simulation.state().combats().next().unwrap();
        let view = build_combat_detail_view(&simulation, combat);
        assert_eq!(view.active_attackers, 6);
        assert_eq!(view.reserve_attackers, 1);
        assert_eq!(view.active_defenders, 1);
        assert!(view.participants.iter().any(|participant| {
            participant.unit_id == UnitId::new(7) && participant.state == ParticipantState::Reserve
        }));
        assert_eq!(view.reserve_defenders, 0);
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn battle_condition_uses_ratios_and_exact_committed_participants() {
        let simulation = reserve_combat_fixture();
        let combat = simulation.state().combats().next().unwrap();
        let view = build_combat_detail_view(&simulation, combat);
        assert_eq!(view.attacker_strength, Some(10_000));
        assert_eq!(view.attacker_organisation, Some(10_000));
        assert_eq!(view.attacker_readiness.combat_unit_count, 7);
        assert_eq!(view.defender_readiness.combat_unit_count, 1);
        assert_eq!(
            view.attacker_readiness.current_personnel,
            view.attacker_readiness.maximum_personnel
        );
        for participant in &view.participants {
            assert_eq!(participant.strength, participant.maximum_strength);
            assert_eq!(participant.organisation, participant.maximum_organisation);
            assert_eq!(participant.type_symbol, "[X]");
        }
        // A nearby idle nonparticipant is not an engagement reserve.
        let simulation = active_combat_fixture();
        let combat = simulation.state().combats().next().unwrap();
        let view = build_combat_detail_view(&simulation, combat);
        assert_eq!(view.attacker_readiness.combat_unit_count, 1);
        assert_eq!(view.reserve_attackers, 0);
    }

    #[test]
    fn hidden_battle_side_has_no_counts_condition_or_identity_in_view_data() {
        let simulation = reserve_combat_fixture();
        let combat = simulation.state().combats().next().unwrap();
        let markers = combat_marker_views(
            &simulation,
            CombatVisibilityPolicy::for_factions(true, false),
        );
        assert_eq!(markers[0].active_defenders, 0);
        assert_eq!(markers[0].reserve_defenders, 0);
        assert!(combat_marker_label(&markers[0]).contains("D?"));
        let view = build_visible_combat_detail_view(
            &simulation,
            combat,
            CombatVisibilityPolicy::for_factions(true, false),
        );
        assert!(view.attackers_visible);
        assert!(!view.defenders_visible);
        assert_eq!(view.defender_strength, None);
        assert_eq!(view.defender_organisation, None);
        assert_eq!(view.defender_readiness, ReadinessSummary::default());
        assert_eq!(view.active_defenders, 0);
        assert_eq!(view.reserve_defenders, 0);
        assert!(
            view.participants
                .iter()
                .all(|p| p.side == ParticipantSide::Attacker)
        );
        let hidden = build_visible_combat_detail_view(
            &simulation,
            combat,
            CombatVisibilityPolicy::for_factions(false, false),
        );
        assert!(hidden.participants.is_empty());
        assert!(hidden.advanced.is_empty());
        assert!(hidden.remaining.is_empty());
        assert_eq!(hidden.attacker_strength, None);
        assert_eq!(hidden.active_axes, 0);
        assert_eq!(hidden.multi_axis_bonus_basis_points, 0);
    }

    #[test]
    fn battle_grouping_follows_effective_attachment_and_expiry_without_reparenting() {
        let simulation = SimulationResource::provisional();
        let unit = UnitId::new(1001);
        let original = relevant_formation(&simulation, unit).unwrap().id();
        let mut state = simulation.state().clone();
        let leaf = state.oob().battalion_formation_for_unit(unit).unwrap().id();
        let attached = state
            .oob()
            .formations()
            .find(|formation| {
                formation.faction() == FactionId::SideA
                    && formation.kind() == ech_sim::FormationKind::Regiment
                    && formation.id() != original
            })
            .unwrap()
            .id();
        let mut definition = state.oob().definition().clone();
        definition
            .operational_assignments
            .push(ech_sim::OperationalAssignment {
                assignment_id: 999,
                assignee: leaf,
                operational_parent: attached,
                effective_tick: ech_sim::SimTick::ZERO,
                expiry_tick: Some(ech_sim::SimTick::new(1)),
                sequence: 999,
            });
        state.install_order_of_battle(definition).unwrap();
        let mut simulation = SimulationResource::new(state);
        assert_eq!(
            relevant_formation(&simulation, unit).unwrap().id(),
            attached
        );
        assert_eq!(
            simulation
                .state()
                .oob()
                .administrative_parent(leaf)
                .unwrap()
                .id(),
            original
        );
        simulation.advance_one_tick();
        simulation.advance_one_tick();
        assert_eq!(
            relevant_formation(&simulation, unit).unwrap().id(),
            original
        );
        assert_eq!(simulation.unit(unit).unwrap().id(), unit);
    }

    #[test]
    fn active_combat_arrows_are_batched_once_per_axis() {
        let simulation = active_combat_fixture();
        assert_eq!(
            combat_axis_arrow_geometry(&simulation, CombatVisibilityPolicy::default()).len(),
            1
        );
    }

    #[test]
    fn zero_combat_geometry_is_empty_and_never_a_mesh() {
        assert!(matches!(combat_geometry(&[]), GeneratedGeometry::Empty));
    }

    #[test]
    fn no_combat_startup_uploads_no_mesh_and_spawns_no_arrow_entity() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, setup_combat_presentation);
        app.update();
        assert!(app.world().resource::<Assets<Mesh>>().is_empty());
        assert_eq!(
            app.world_mut()
                .query::<&CombatBatch>()
                .iter(app.world())
                .count(),
            0
        );
    }

    #[test]
    fn active_selected_combat_remains_visible() {
        let mut panel = CombatPanelState::default();
        panel.select(CombatId::new(1));
        panel.advance_completed_retention(
            CombatStatus::Active,
            Duration::from_secs(30),
            Duration::from_secs(3),
        );
        assert!(panel.visible);
        assert_eq!(panel.selected(), Some(CombatId::new(1)));
    }

    #[test]
    fn close_controls_clear_only_client_panel_state() {
        let simulation = active_combat_fixture();
        let authoritative_before = simulation.state().clone();
        let mut x_closed = CombatPanelState::default();
        x_closed.select(CombatId::new(1));
        x_closed.close();
        let mut escape_closed = CombatPanelState::default();
        escape_closed.select(CombatId::new(1));
        escape_closed.close();
        assert!(!x_closed.visible && !escape_closed.visible);
        assert_eq!(simulation.state(), &authoritative_before);
    }

    #[test]
    fn completed_retention_respects_pin_and_replacement() {
        let mut panel = CombatPanelState::default();
        panel.select(CombatId::new(1));
        panel.advance_completed_retention(
            CombatStatus::Completed,
            Duration::from_secs(30),
            Duration::from_secs(3),
        );
        assert!(panel.visible);
        panel.select(CombatId::new(2));
        assert_eq!(panel.selected(), Some(CombatId::new(2)));
        assert!(panel.pinned);
        panel.toggle_pin();
        panel.advance_completed_retention(
            CombatStatus::Completed,
            Duration::from_secs(2),
            Duration::from_secs(3),
        );
        assert!(panel.visible);
        panel.advance_completed_retention(
            CombatStatus::Completed,
            Duration::from_secs(1),
            Duration::from_secs(3),
        );
        assert!(!panel.visible);
    }

    #[test]
    fn combat_presentation_system_has_disjoint_mutable_queries() {
        let mut app = App::new();
        app.insert_resource(active_combat_fixture());
        app.insert_resource(MapSelection::default());
        app.insert_resource(crate::toolbar::ActiveMapTool::None);
        app.insert_resource(CombatPanelState::default());
        app.insert_resource(CombatVisibilityPolicy::default());
        app.insert_resource(CombatOverlaySettings::default());
        app.insert_resource(CombatPresentationCache::default());
        app.insert_resource(CombatBatchLayer::default());
        app.insert_resource(CombatArrowMaterial(Handle::default()));
        app.insert_resource(Assets::<Mesh>::default());
        app.add_systems(Update, update_combat_presentation);
        app.update();
    }

    #[test]
    #[ignore = "requires unchanged external Northern Italy V3 package"]
    fn river_battle_inspector_distinguishes_crossing_and_same_bank_visible_attackers() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../map-generation/output/northern-italy-v3");
        let imported =
            ech_core::imported_map::ImportedMap::load(&path).expect("existing V3 assets");
        let rivers = ech_sim::RiverCrossings::from_imported(
            &imported.rivers,
            &imported.map,
            ech_sim::RiverCrossingRules::v1(),
        )
        .unwrap();
        let a = MicroHexCoord::new(0, 8);
        let b = MicroHexCoord::new(1, 7);
        let same_bank = b
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|cell| {
                imported
                    .map
                    .get(*cell)
                    .is_some_and(|tile| tile.is_traversable())
                    && rivers.presence(*cell, b) == ech_core::imported_rivers::RiverPresence::Absent
            })
            .unwrap();
        let mut state = ech_sim::GameState::new(imported.map.clone());
        state.set_river_crossings(rivers).unwrap();
        for (id, faction, position) in [
            (1, FactionId::SideA, a),
            (2, FactionId::SideB, b),
            (3, FactionId::SideA, same_bank),
        ] {
            state
                .set_control(position, ech_sim::TerritorialControl::Controlled(faction))
                .unwrap();
            state
                .insert_unit(ech_sim::Unit::new(
                    UnitId::new(id),
                    faction,
                    "river inspector fixture",
                    position,
                    ech_sim::MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state.apply_command(&ech_sim::GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1), UnitId::new(3)],
            target: b,
        });
        let id = state.engagement_for_unit(UnitId::new(1)).unwrap();
        let before = state.clone();
        let work = state.work_diagnostics();
        let simulation = SimulationResource::new(state);
        let combat = simulation.state().combat(id).unwrap();
        let view = build_visible_combat_detail_view(
            &simulation,
            combat,
            CombatVisibilityPolicy::default(),
        );
        assert_eq!(
            view.participants
                .iter()
                .find(|p| p.unit_id == UnitId::new(1))
                .unwrap()
                .river_label
                .as_deref(),
            Some("River class 3: attack 55%")
        );
        assert_eq!(
            view.participants
                .iter()
                .find(|p| p.unit_id == UnitId::new(3))
                .unwrap()
                .river_label
                .as_deref(),
            Some("No river penalty")
        );
        assert!(
            view.participants
                .iter()
                .find(|p| p.unit_id == UnitId::new(2))
                .unwrap()
                .river_label
                .is_none()
        );
        let hidden = build_visible_combat_detail_view(
            &simulation,
            combat,
            CombatVisibilityPolicy {
                side_a_visible: false,
                side_b_visible: true,
            },
        );
        assert!(
            hidden
                .participants
                .iter()
                .all(|p| p.side == ParticipantSide::Defender)
        );
        assert_eq!(simulation.state(), &before);
        assert_eq!(simulation.state().work_diagnostics(), work);
    }
}
