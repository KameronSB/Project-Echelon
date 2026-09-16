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
    simulation::{PresentationInvalidations, SimulationResource},
    terrain::elevation_to_world_height,
};

const MARKER_WIDTH: f32 = 82.0;
const MARKER_HEIGHT: f32 = 42.0;
const MARKER_WORLD_CLEARANCE: f32 = 1.15;
const DETAIL_PANEL_WIDTH: f32 = 440.0;
const DETAIL_PANEL_HEIGHT: f32 = 520.0;
const DETAIL_PANEL_TOP: f32 = 144.0;
const MAX_VISIBLE_PARTICIPANT_ROWS: usize = 22;

pub(crate) struct CombatPresentationPlugin;

impl Plugin for CombatPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CombatVisibilityPolicy>()
            .init_resource::<CombatPresentationCache>()
            .init_resource::<CombatBatchLayer>()
            .init_resource::<CombatPanelState>()
            .init_resource::<CombatPanelSettings>()
            .init_resource::<CombatPointerCapture>()
            .add_systems(Startup, setup_combat_presentation)
            .add_systems(
                Update,
                maintain_combat_panel.after(crate::clock::AuthoritativeTick),
            )
            .add_systems(
                PostUpdate,
                (
                    sync_combat_markers,
                    update_combat_marker_positions_and_input,
                )
                    .chain()
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Layout)
                    .before(MapHoverResolved)
                    .in_set(PointerUiGeometryResolved),
            )
            .add_systems(
                PostUpdate,
                update_combat_presentation.after(SelectionResolved),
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
    fn permits(self, faction: FactionId) -> bool {
        match faction {
            FactionId::SideA => self.side_a_visible,
            FactionId::SideB => self.side_b_visible,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
pub(crate) struct CombatPanelState {
    selected: Option<CombatId>,
    pinned: bool,
    completed_retention_remaining: Option<Duration>,
    visible: bool,
}

impl CombatPanelState {
    pub(crate) const fn selected(self) -> Option<CombatId> {
        self.selected
    }

    fn select(&mut self, combat_id: CombatId) {
        if self.selected != Some(combat_id) {
            self.pinned = false;
        }
        self.selected = Some(combat_id);
        self.completed_retention_remaining = None;
        self.visible = true;
    }

    pub(crate) fn close(&mut self) {
        self.selected = None;
        self.completed_retention_remaining = None;
        self.visible = false;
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
    detail_unit_ids: Vec<UnitId>,
    detail_unit_revision: u64,
    detail_key: Option<CombatDetailCacheKey>,
    marker_rebuild_count: u64,
    arrow_rebuild_count: u64,
    detail_rebuild_count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CombatDetailCacheKey {
    selected: Option<CombatId>,
    pinned: bool,
    visible: bool,
    combat_revision: u64,
    unit_revision: u64,
    operational_revision: u64,
    policy: CombatVisibilityPolicy,
}

#[derive(Component)]
struct CombatBatch;

#[derive(Default, Resource)]
struct CombatBatchLayer(ManagedMeshLayer);

#[derive(Resource)]
struct CombatArrowMaterial(Handle<StandardMaterial>);

#[derive(Component)]
struct CombatDetailPanel;

#[derive(Clone, Copy, Component)]
struct CombatMarker {
    id: CombatId,
    target: MicroHexCoord,
}

type CombatBatchQuery<'world, 'state> =
    Query<'world, 'state, &'static mut Visibility, With<CombatBatch>>;

type CombatDetailQuery<'world, 'state> = Query<
    'world,
    'state,
    (&'static mut Text, &'static mut Visibility),
    (With<CombatDetailPanel>, Without<CombatBatch>),
>;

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

const fn combat_markers_own_input(tool: crate::toolbar::ActiveMapTool) -> bool {
    !matches!(
        tool,
        crate::toolbar::ActiveMapTool::OffensiveDraw
            | crate::toolbar::ActiveMapTool::OffensiveEdit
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
    let panel_visible = selected.visible
        && selected
            .selected()
            .and_then(|id| simulation.state().combat(id))
            .is_some_and(|combat| policy.permits(combat.attacking_faction()));
    if panel_visible && cursor_over_detail_panel(cursor, ui) {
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
    progress_basis_points: u16,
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
    strength: u16,
    organisation: u16,
    formation_label: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CombatDetailView {
    id: CombatId,
    target: MicroHexCoord,
    started: String,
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
    attacker_strength: u32,
    defender_strength: u32,
    attacker_organisation: u32,
    defender_organisation: u32,
    progress_basis_points: u16,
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
    front_line_tool: Option<Res<crate::frontline::FrontLineToolState>>,
    mut panel: ResMut<CombatPanelState>,
) {
    if keyboard.just_pressed(KeyCode::Escape)
        && panel.visible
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
        if panel.selected.is_some() {
            panel.close();
        }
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
    commands.spawn((
        Name::new("Combat details panel"),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            right: px(12.0),
            top: px(DETAIL_PANEL_TOP),
            width: px(DETAIL_PANEL_WIDTH),
            height: px(DETAIL_PANEL_HEIGHT),
            padding: UiRect::all(px(10.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.045, 0.035, 0.035, 0.94)),
        ZIndex(30),
        Visibility::Hidden,
        CombatDetailPanel,
    ));
}

fn sync_combat_markers(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    mut cache: ResMut<CombatPresentationCache>,
    markers: Query<Entity, With<CombatMarker>>,
) {
    let revision = simulation.state().combat_revision();
    if cache.marker_revision == revision && !policy.is_changed() {
        return;
    }
    for entity in &markers {
        commands.entity(entity).despawn();
    }
    for view in combat_marker_views(&simulation, *policy) {
        commands.spawn((
            Name::new(format!("Combat marker {}", view.id)),
            Text::new(combat_marker_label(&view)),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                width: px(MARKER_WIDTH),
                height: px(MARKER_HEIGHT),
                padding: UiRect::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.42, 0.06, 0.05, 0.94)),
            ZIndex(25),
            CombatMarker {
                id: view.id,
                target: view.target,
            },
        ));
    }
    cache.marker_revision = revision;
    cache.marker_rebuild_count = cache.marker_rebuild_count.saturating_add(1);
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
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    mut selected: ResMut<CombatPanelState>,
    mut capture: ResMut<CombatPointerCapture>,
    mut toolbar: ResMut<crate::toolbar::ToolbarState>,
    mut map_tool: ResMut<crate::toolbar::ActiveMapTool>,
    mut front_line: ResMut<crate::frontline::FrontLineToolState>,
    mut formations: ResMut<crate::operational_ui::FormationSelection>,
    mut markers: Query<(
        &CombatMarker,
        &mut Node,
        &mut Visibility,
        &mut BackgroundColor,
    )>,
) {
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
    let marker_input_enabled = combat_markers_own_input(*map_tool)
        && !corps_front_line_assignment_gesture(&keyboard, simulation.state(), &front_line)
        && !command_cards
            .as_deref()
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer);
    let mut regions = Vec::new();
    for (marker, mut node, mut visibility, _) in &mut markers {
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
        let Some(minimum_ui) = ui.screen_to_ui(region.minimum) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        node.left = px(minimum_ui.x);
        node.top = px(minimum_ui.y);
        *visibility = Visibility::Visible;
        regions.push(region);
    }
    regions.sort_unstable_by_key(|region| region.id);
    capture.hovered = marker_input_enabled
        .then(|| marker_at_cursor(window.cursor_position(), &regions))
        .flatten();
    let selected_is_visible = selected.visible
        && selected
            .selected()
            .and_then(|id| simulation.state().combat(id))
            .is_some_and(|combat| policy.permits(combat.attacking_faction()));
    capture.panel_hovered =
        selected_is_visible && cursor_over_detail_panel(window.cursor_position(), ui);
    if mouse.just_pressed(MouseButton::Left) && marker_input_enabled {
        let cursor = ui.cursor_to_ui(window.cursor_position());
        let panel_left = ui.logical_size().x - DETAIL_PANEL_WIDTH - 12.0;
        let close_hovered = selected.visible
            && cursor.is_some_and(|cursor| {
                cursor.x >= ui.logical_size().x - 48.0
                    && cursor.x <= ui.logical_size().x - 12.0
                    && cursor.y >= DETAIL_PANEL_TOP
                    && cursor.y <= DETAIL_PANEL_TOP + 36.0
            });
        let pin_hovered = selected.visible
            && cursor.is_some_and(|cursor| {
                cursor.x >= panel_left + DETAIL_PANEL_WIDTH - 104.0
                    && cursor.x < panel_left + DETAIL_PANEL_WIDTH - 48.0
                    && cursor.y >= DETAIL_PANEL_TOP
                    && cursor.y <= DETAIL_PANEL_TOP + 36.0
            });
        if close_hovered {
            selected.close();
            toolbar.activate(crate::toolbar::ToolbarContext::Hidden);
        } else if pin_hovered {
            selected.toggle_pin();
        } else if let Some(combat_id) = capture.hovered {
            selected.select(combat_id);
            front_line.cancel();
            front_line.select_order(None);
            formations.clear();
            *map_tool = crate::toolbar::ActiveMapTool::None;
            toolbar.activate(crate::toolbar::ToolbarContext::CombatSelection);
        }
    }
    for (marker, _, _, mut background) in &mut markers {
        background.0 = combat_marker_background(
            selected.selected() == Some(marker.id),
            capture.hovered == Some(marker.id),
            front_line.selected_order().is_some(),
        );
    }
}

/// Frontage inspection keeps the rail traceable through idle battle-label
/// backing. Text, pointer regions and the hovered/selected battle stay prominent.
fn combat_marker_background(selected: bool, hovered: bool, inspecting_front: bool) -> Color {
    if selected {
        Color::srgba(0.78, 0.18, 0.08, 0.98)
    } else if hovered {
        Color::srgba(0.62, 0.11, 0.07, 0.98)
    } else {
        Color::srgba(0.42, 0.06, 0.05, if inspecting_front { 0.62 } else { 0.94 })
    }
}

#[allow(clippy::too_many_arguments)]
fn update_combat_presentation(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    map_tool: Res<crate::toolbar::ActiveMapTool>,
    selected_combat: Res<CombatPanelState>,
    policy: Res<CombatVisibilityPolicy>,
    invalidations: Option<Res<PresentationInvalidations>>,
    mut cache: ResMut<CombatPresentationCache>,
    mut layer: ResMut<CombatBatchLayer>,
    material: Res<CombatArrowMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut batches: CombatBatchQuery,
    mut details: CombatDetailQuery,
) {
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

    let detail_unit_ids = combat_detail_unit_ids(&simulation, selected_combat.selected());
    if cache.detail_unit_ids != detail_unit_ids {
        cache.detail_unit_ids = detail_unit_ids;
        cache.detail_unit_revision = cache.detail_unit_revision.saturating_add(1);
    } else if invalidations.as_deref().is_some_and(|invalidations| {
        invalidations
            .changed_units()
            .iter()
            .any(|unit_id| cache.detail_unit_ids.binary_search(unit_id).is_ok())
    }) {
        cache.detail_unit_revision = cache.detail_unit_revision.saturating_add(1);
    }
    let operational_revision = simulation.state().operational_membership_revision();
    let detail_key = CombatDetailCacheKey {
        selected: selected_combat.selected(),
        pinned: selected_combat.pinned,
        visible: selected_combat.visible,
        combat_revision: revision,
        unit_revision: cache.detail_unit_revision,
        operational_revision,
        policy: *policy,
    };
    if cache.detail_key == Some(detail_key) {
        return;
    }
    if let Ok((mut text, mut visibility)) = details.single_mut() {
        let view = selected_combat
            .visible
            .then(|| selected_combat.selected())
            .flatten()
            .and_then(|id| simulation.state().combat(id))
            .filter(|combat| policy.permits(combat.attacking_faction()))
            .map(|combat| build_combat_detail_view(&simulation, combat));
        if let Some(view) = view {
            **text = combat_detail_text(&view, selected_combat.pinned);
            *visibility = Visibility::Visible;
        } else {
            **text = String::new();
            *visibility = Visibility::Hidden;
        }
    }
    cache.detail_key = Some(detail_key);
    cache.detail_rebuild_count = cache.detail_rebuild_count.saturating_add(1);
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
            active_defenders: combat.active_defenders().count(),
            reserve_attackers: combat.reserve_attackers().count(),
            reserve_defenders: combat.reserve_defenders().count(),
            progress_basis_points: combat_progress_basis_points(simulation, combat),
            revision: combat.revision(),
        })
        .collect()
}

fn combat_marker_label(view: &CombatMarkerView) -> String {
    format!(
        "A{} D{}\nR{}/{} P{}%",
        view.active_attackers,
        view.active_defenders,
        view.reserve_attackers,
        view.reserve_defenders,
        view.progress_basis_points / 100
    )
}

fn marker_at_cursor(cursor: Option<Vec2>, regions: &[MarkerHitRegion]) -> Option<CombatId> {
    let cursor = cursor?;
    regions
        .iter()
        .find(|region| region.contains(cursor))
        .map(|region| region.id)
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

fn build_combat_detail_view(
    simulation: &SimulationResource,
    combat: &ActiveCombat,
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
        let unit = simulation.unit(participant.unit_id());
        participants.push(CombatParticipantView {
            side,
            unit_id: participant.unit_id(),
            origin: participant.origin(),
            axis: participant.axis(),
            state: participant.state(),
            strength: unit.map_or(0, |unit| unit.strength().value()),
            organisation: unit.map_or(0, |unit| unit.organisation().value()),
            formation_label: immediate_formation_label(simulation, participant.unit_id()),
        });
    }
    participants.sort_unstable_by_key(|participant| (participant.side as u8, participant.unit_id));
    let aggregate = |side: ParticipantSide, strength: bool| {
        participants
            .iter()
            .filter(|participant| participant.side == side)
            .map(|participant| {
                u32::from(if strength {
                    participant.strength
                } else {
                    participant.organisation
                })
            })
            .sum()
    };
    CombatDetailView {
        id: combat.id(),
        target: combat.target(),
        started: simulation
            .clock()
            .calendar_at(combat.started_at())
            .date_time_string(),
        attacking_faction: combat.attacking_faction(),
        defending_faction: combat.defending_faction(),
        status: combat.status(),
        completion_reason: combat.completion_reason(),
        active_attackers: combat.active_attackers().count(),
        active_defenders: combat.active_defenders().count(),
        reserve_attackers: combat.reserve_attackers().count(),
        reserve_defenders: combat.reserve_defenders().count(),
        active_axes: combat.active_attack_axis_count(),
        multi_axis_bonus_basis_points: simulation
            .state()
            .combat_rules()
            .multi_axis_bonus(combat.active_attack_axis_count())
            .value(),
        attacker_strength: aggregate(ParticipantSide::Attacker, true),
        defender_strength: aggregate(ParticipantSide::Defender, true),
        attacker_organisation: aggregate(ParticipantSide::Attacker, false),
        defender_organisation: aggregate(ParticipantSide::Defender, false),
        progress_basis_points: combat_progress_basis_points(simulation, combat),
        participants,
        advanced: combat.advanced_attackers().to_vec(),
        remaining: combat.remaining_attackers().to_vec(),
        attacker_readiness: derive_readiness(
            simulation.state(),
            combat.attackers().map(CombatParticipant::unit_id),
        ),
        defender_readiness: derive_readiness(
            simulation.state(),
            combat.defenders().map(CombatParticipant::unit_id),
        ),
    }
}

fn immediate_formation_label(simulation: &SimulationResource, unit_id: UnitId) -> String {
    let oob = simulation.state().oob();
    let tick = simulation.clock().elapsed();
    let formation = oob
        .battalion_formation_for_unit(unit_id)
        .or_else(|| oob.hq_formation_for_unit(unit_id));
    formation
        .and_then(|formation| {
            oob.effective_parent(formation.id(), tick)
                .or(Some(formation))
        })
        .map_or_else(
            || "Unassigned".to_owned(),
            |formation| formation.technical_label().to_owned(),
        )
}

fn combat_progress_basis_points(simulation: &SimulationResource, combat: &ActiveCombat) -> u16 {
    let organisation = |participants: Vec<&CombatParticipant>| {
        participants
            .into_iter()
            .filter_map(|participant| simulation.unit(participant.unit_id()))
            .map(|unit| u32::from(unit.organisation().value()))
            .sum::<u32>()
    };
    let attackers = organisation(combat.attackers().collect());
    let defenders = organisation(combat.defenders().collect());
    let total = attackers.saturating_add(defenders);
    if total == 0 {
        return 5_000;
    }
    u16::try_from(attackers.saturating_mul(10_000) / total)
        .unwrap_or(10_000)
        .min(10_000)
}

fn combat_detail_text(view: &CombatDetailView, pinned: bool) -> String {
    let pin_label = if pinned { "UNPIN" } else { "PIN" };
    let mut output = format!(
        "COMBAT {}                                      [{pin_label}] [X]\nTarget ({}, {})  Started {}\n{:?} vs {:?}  {:?} {:?}\nActive A{} D{}  Reserve A{} D{}\nAxes {}  Multi-axis +{}%  Progress {}%\nStrength A{} D{}  Organisation A{} D{}\nReadiness A S{}% O{}%  D S{}% O{}%  Equipment N/A\nAdvanced {:?}  Remained {:?}\n",
        view.id,
        view.target.q(),
        view.target.r(),
        view.started,
        view.attacking_faction,
        view.defending_faction,
        view.status,
        view.completion_reason,
        view.active_attackers,
        view.active_defenders,
        view.reserve_attackers,
        view.reserve_defenders,
        view.active_axes,
        view.multi_axis_bonus_basis_points / 100,
        view.progress_basis_points / 100,
        view.attacker_strength,
        view.defender_strength,
        view.attacker_organisation,
        view.defender_organisation,
        view.attacker_readiness.personnel_strength_bps / 100,
        view.attacker_readiness.organisation_bps / 100,
        view.defender_readiness.personnel_strength_bps / 100,
        view.defender_readiness.organisation_bps / 100,
        view.advanced,
        view.remaining,
    );
    for participant in view.participants.iter().take(MAX_VISIBLE_PARTICIPANT_ROWS) {
        let axis = participant.axis.map_or("-", HexDirection::technical_label);
        output.push_str(&format!(
            "\n{:?} {} {} ({}, {}) {} {:?} S{} O{}",
            participant.side,
            participant.unit_id,
            participant.formation_label,
            participant.origin.q(),
            participant.origin.r(),
            axis,
            participant.state,
            participant.strength,
            participant.organisation,
        ));
    }
    if view.participants.len() > MAX_VISIBLE_PARTICIPANT_ROWS {
        output.push_str(&format!(
            "\n... {} more participants",
            view.participants.len() - MAX_VISIBLE_PARTICIPANT_ROWS
        ));
    }
    output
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
    fn frontage_inspection_reveals_underlying_rail_without_demoting_active_battle_label() {
        let ordinary = combat_marker_background(false, false, false).alpha();
        let inspected = combat_marker_background(false, false, true).alpha();
        assert!(
            1.0 - inspected >= 0.35,
            "idle label must transmit enough of the rail beneath it"
        );
        assert!(1.0 - inspected > 4.0 * (1.0 - ordinary));
        assert!(combat_marker_background(true, false, true).alpha() >= 0.95);
        assert!(combat_marker_background(false, true, true).alpha() >= 0.95);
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

    fn active_combat_fixture() -> SimulationResource {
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

    fn reserve_combat_fixture() -> SimulationResource {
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
    fn detail_view_separates_state_and_progress_is_bounded_and_read_only() {
        let simulation = reserve_combat_fixture();
        let before = simulation.state().clone();
        let combat = simulation.state().combats().next().unwrap();
        let view = build_combat_detail_view(&simulation, combat);
        assert_eq!(view.active_attackers, 6);
        assert_eq!(view.reserve_attackers, 1);
        assert!(view.progress_basis_points <= 10_000);
        assert!(view.participants.iter().any(|participant| {
            participant.unit_id == UnitId::new(7) && participant.state == ParticipantState::Reserve
        }));
        assert!(combat_detail_text(&view, false).contains("Active A6 D1  Reserve A1 D0"));
        assert_eq!(simulation.state(), &before);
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
        panel.toggle_pin();
        panel.advance_completed_retention(
            CombatStatus::Completed,
            Duration::from_secs(30),
            Duration::from_secs(3),
        );
        assert!(panel.visible);
        panel.select(CombatId::new(2));
        assert_eq!(panel.selected(), Some(CombatId::new(2)));
        assert!(!panel.pinned);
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
        app.insert_resource(CombatPresentationCache::default());
        app.insert_resource(CombatBatchLayer::default());
        app.insert_resource(CombatArrowMaterial(Handle::default()));
        app.insert_resource(Assets::<Mesh>::default());
        app.add_systems(Update, update_combat_presentation);
        app.update();
    }
}
