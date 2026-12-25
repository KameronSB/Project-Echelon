use crate::session::SessionAppExt;

mod groups;
#[cfg(debug_assertions)]
pub(crate) use groups::GroupInput;
pub(crate) use groups::SelectionGroups;

use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    transform::{TransformSystems, helper::TransformHelper},
    window::PrimaryWindow,
};
use ech_core::MicroHexCoord;
use ech_sim::{FactionId, FormationId, FormationKind, GameCommand, Unit, UnitId, UnitRole};

use crate::{
    combat::CombatVisibilityPolicy,
    picking::pick_visible_micro_hex,
    readiness::derive_readiness,
    simulation::{CommandQueue, PresentationInvalidations, SimulationResource},
    terrain::elevation_to_world_height,
    units::unit_world_position,
};

const DRAG_THRESHOLD: f32 = 6.0;
const STACK_TRAY_WIDTH: f32 = 340.0;
const STACK_TRAY_HEADER_HEIGHT: f32 = 25.0;
const STACK_TRAY_ROW_HEIGHT: f32 = 25.0;
const STACK_TRAY_READINESS_HEIGHT: f32 = 75.0;
const STACK_TRAY_OFFSET: Vec2 = Vec2::new(42.0, -24.0);
const V3_READOUT_MIN_HEIGHT: f32 = 380.0;

/// One presentation stamp shared by every pending selection gesture. Camera
/// motion invalidates a gesture without inspecting units or command membership.
#[derive(Default, Resource)]
pub(crate) struct CameraGestureMotion {
    previous: Option<CameraGestureStamp>,
    pub(crate) moving: bool,
}
#[derive(PartialEq)]
struct CameraGestureStamp {
    clip_from_view: Mat4,
    world_from_view: Mat4,
    viewport: Option<URect>,
    ui_scale: f32,
    window_scale: f32,
}
fn update_camera_gesture_motion(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    mut motion: ResMut<CameraGestureMotion>,
) {
    let current = cameras
        .single()
        .ok()
        .map(|(camera, transform)| CameraGestureStamp {
            clip_from_view: camera.clip_from_view(),
            world_from_view: transform.to_matrix(),
            viewport: camera.physical_viewport_rect(),
            ui_scale: scale.as_deref().map_or(1., |scale| scale.0),
            window_scale: windows.single().map_or(1., Window::scale_factor),
        });
    motion.moving = motion
        .previous
        .as_ref()
        .zip(current.as_ref())
        .is_some_and(|(previous, current)| previous != current);
    motion.previous = current;
}

#[derive(SystemParam)]
struct SelectionUiInput<'w> {
    rapid: Option<Res<'w, RapidClick>>,
    regions: Option<Res<'w, crate::units::micro_stacks::MicroCounterRegions>>,
    overview: Option<Res<'w, crate::overview::Overview>>,
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    relocation: Option<Res<'w, crate::relocation::RelocationUi>>,
    motion: Option<Res<'w, CameraGestureMotion>>,
    scale: Option<Res<'w, bevy::ui::UiScale>>,
    capture: Option<Res<'w, crate::ui_theme::UiInputCapture>>,
    scroll: Option<Res<'w, bevy::input::mouse::AccumulatedMouseScroll>>,
}

impl SelectionUiInput<'_> {
    fn scale(&self) -> f32 {
        self.scale.as_deref().map_or(1.0, |scale| scale.0)
    }

    fn captured(&self) -> bool {
        self.relocation
            .as_deref()
            .is_some_and(crate::relocation::RelocationUi::blocks_map_orders)
            || self
                .capture
                .as_deref()
                .is_some_and(crate::ui_theme::UiInputCapture::blocks_map_pointer)
    }
}

pub(crate) struct MapSelectionPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct SelectionResolved;

/// The current frame's map hover has been projected and pointer blockers applied.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct MapHoverResolved;

/// The active map tool has consumed the current frame's pointer input.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct MapToolInputResolved;

/// A selected Corps frontline has had first refusal on Ctrl-click assignment input.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct FrontLineAssignmentResolved;

/// Contextual direct map orders have been collected for the current frame.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct ContextualOrderResolved;

/// Completed map orders precede consumers of a formation movement intent.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct DirectMapOrderResolved;

/// Screen-space combat markers and stack trays have current-frame positions and hit regions.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct PointerUiGeometryResolved;

/// Returns whether the active map tool owns the explicit movement preview.
pub(crate) const fn map_tool_owns_movement(tool: crate::toolbar::ActiveMapTool) -> bool {
    matches!(tool, crate::toolbar::ActiveMapTool::Move)
}

/// Returns whether the active map tool owns the explicit attack preview.
pub(crate) const fn map_tool_owns_attack(tool: crate::toolbar::ActiveMapTool) -> bool {
    matches!(tool, crate::toolbar::ActiveMapTool::Attack)
}

impl Plugin for MapSelectionPlugin {
    fn build(&self, app: &mut App) {
        groups::install(app);
        app.init_session_resource::<MapSelection>()
            .init_session_resource::<DragSelection>()
            .init_session_resource::<RapidClick>()
            .add_session_systems(
                PreUpdate,
                read_rapid_click.after(crate::ui_theme::route_ui_input),
            )
            .init_session_resource::<DirectFormationMove>()
            .init_session_resource::<StackTrayState>()
            .init_session_resource::<ContextualOrderFeedback>()
            .init_session_resource::<CounterOverlapState>()
            .init_session_resource::<CameraGestureMotion>()
            .configure_sets(
                PostUpdate,
                (
                    PointerUiGeometryResolved,
                    MapHoverResolved,
                    FrontLineAssignmentResolved,
                    MapToolInputResolved,
                    SelectionResolved,
                    ContextualOrderResolved,
                )
                    .chain(),
            )
            .add_session_systems(Startup, setup_selection)
            .add_session_systems(
                Update,
                reconcile_command_selection
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::clock::GameplayCommandCollection::Toolbar),
            )
            .add_session_systems(
                PostUpdate,
                update_camera_gesture_motion
                    .after(bevy::camera::CameraUpdateSystems)
                    .after(TransformSystems::Propagate)
                    .before(PointerUiGeometryResolved),
            )
            .add_session_systems(
                PostUpdate,
                resolve_counter_overlaps
                    .after(PointerUiGeometryResolved)
                    .before(MapHoverResolved),
            )
            .add_session_systems(
                PostUpdate,
                update_stack_tray
                    .after(crate::units::micro_stacks::MicroCountersResolved)
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Layout)
                    .before(select_stack_tray_row)
                    .in_set(PointerUiGeometryResolved),
            )
            .add_session_systems(
                PostUpdate,
                update_drag_selection_box
                    .after(PointerUiGeometryResolved)
                    .before(MapHoverResolved)
                    .before(bevy::ui::UiSystems::Layout),
            )
            .add_session_systems(
                PostUpdate,
                select_stack_tray_row
                    .after(update_stack_tray)
                    .before(MapHoverResolved)
                    .in_set(PointerUiGeometryResolved),
            )
            .add_session_systems(
                PostUpdate,
                update_hovered_hex
                    .after(TransformSystems::Propagate)
                    .in_set(MapHoverResolved),
            )
            .add_session_systems(
                PostUpdate,
                resolve_pointer_selection.in_set(SelectionResolved),
            )
            .add_session_systems(
                PostUpdate,
                (
                    queue_movement_commands.in_set(DirectMapOrderResolved),
                    update_selection_readout,
                )
                    .chain()
                    .after(SelectionResolved)
                    .in_set(ContextualOrderResolved)
                    .in_set(crate::clock::GameplayCommandCollection::Map),
            );
    }
}

/// The OOB panel can be closed during a pending transfer or disbandment.
/// Recheck only selected IDs at a structural boundary, including while paused.
pub(crate) fn reconcile_command_selection(
    sim: Res<SimulationResource>,
    mut stamp: Local<Option<u64>>,
    mut units: ResMut<MapSelection>,
    mut commands: Option<ResMut<crate::operational_ui::FormationSelection>>,
) {
    if *stamp == Some(sim.oob_version()) && !sim.is_added() {
        return;
    }
    *stamp = Some(sim.oob_version());
    let state = sim.state();
    if let Some(formations) = commands.as_deref_mut() {
        formations.retain_existing(state.oob());
    }
    let stale = |id| {
        state
            .unit(id)
            .is_none_or(|unit| unit.disposition() == ech_sim::UnitDisposition::Disbanded)
    };
    if units.units.iter().any(stale) {
        let selected = &mut units.units;
        selected.selected.retain(|&id| !stale(id));
        if selected.selected.is_empty() {
            units.clear_units();
        } else if selected.primary.is_some_and(stale) {
            selected.primary = selected.selected.last().copied();
        }
    }
}

/// Deterministic client-local set of selected authoritative unit IDs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct UnitSelection {
    selected: Vec<UnitId>,
    primary: Option<UnitId>,
    faction: Option<FactionId>,
}

impl UnitSelection {
    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = UnitId> + '_ {
        self.selected.iter().copied()
    }

    pub(crate) fn len(&self) -> usize {
        self.iter().len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }
    pub(crate) fn contains(&self, id: UnitId) -> bool {
        self.selected.binary_search(&id).is_ok()
    }
    pub(crate) const fn primary(&self) -> Option<UnitId> {
        self.primary
    }
    pub(crate) const fn faction(&self) -> Option<FactionId> {
        self.faction
    }
    pub(crate) fn single(&self) -> Option<UnitId> {
        (!self.is_empty() && self.selected.len() == 1).then(|| self.selected[0])
    }

    pub(crate) fn clear(&mut self) {
        self.selected.clear();
        self.primary = None;
        self.faction = None;
    }

    pub(crate) fn replace(&mut self, id: UnitId, faction: FactionId) {
        self.selected.clear();
        self.selected.push(id);
        self.primary = Some(id);
        self.faction = Some(faction);
    }

    pub(crate) fn replace_many(&mut self, units: impl IntoIterator<Item = (UnitId, FactionId)>) {
        let mut candidates = units.into_iter().collect::<Vec<_>>();
        candidates.sort_unstable_by_key(|(id, _)| *id);
        let Some((_, faction)) = candidates.first().copied() else {
            self.clear();
            return;
        };
        self.selected = candidates
            .into_iter()
            .filter_map(|(id, candidate_faction)| (candidate_faction == faction).then_some(id))
            .collect();
        self.selected.dedup();
        self.primary = self.selected.last().copied();
        self.faction = self.primary.map(|_| faction);
    }

    pub(crate) fn add(&mut self, id: UnitId, faction: FactionId) -> bool {
        if self
            .faction
            .is_some_and(|selected_faction| selected_faction != faction)
        {
            return false;
        }
        match self.selected.binary_search(&id) {
            Ok(_) => {}
            Err(index) => self.selected.insert(index, id),
        }
        self.faction = Some(faction);
        self.primary = Some(id);
        true
    }

    pub(crate) fn remove(&mut self, id: UnitId) -> bool {
        let Ok(index) = self.selected.binary_search(&id) else {
            return false;
        };
        self.selected.remove(index);
        if self.selected.is_empty() {
            self.clear();
        } else if self.primary == Some(id) {
            self.primary = self.selected.last().copied();
        }
        true
    }

    pub(crate) fn toggle(&mut self, id: UnitId, faction: FactionId) -> bool {
        if self.contains(id) {
            self.remove(id)
        } else {
            self.add(id, faction)
        }
    }
}

/// Presentation state for the map pointer, picked hex, and local unit selection.
#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct MapSelection {
    hovered: Option<MicroHexCoord>,
    selected: Option<MicroHexCoord>,
    units: UnitSelection,
    box_revision: u64,
    // Only an explicit additive selection joins commands to physical orders.
    // Inspecting a segment or highlighting participants must never do this.
    mixed_revision: Option<u64>,
}

impl MapSelection {
    /// Successful nonempty box gestures, independent of subsequent selections.
    pub(crate) const fn box_revision(&self) -> u64 {
        self.box_revision
    }

    pub(crate) const fn hovered(&self) -> Option<MicroHexCoord> {
        self.hovered
    }
    pub(crate) const fn selected(&self) -> Option<MicroHexCoord> {
        self.selected
    }
    pub(crate) const fn selected_unit(&self) -> Option<UnitId> {
        self.units.primary()
    }
    pub(crate) fn single_selected_unit(&self) -> Option<UnitId> {
        self.units.single()
    }
    pub(crate) const fn units(&self) -> &UnitSelection {
        &self.units
    }

    fn mark_mixed(&mut self, formations: Option<&crate::operational_ui::FormationSelection>) {
        self.mixed_revision = formations
            .filter(|ids| !ids.is_empty() && !self.units.is_empty())
            .map(crate::operational_ui::FormationSelection::revision);
    }

    pub(crate) fn explicit_mixed(
        &self,
        formations: &crate::operational_ui::FormationSelection,
    ) -> bool {
        !self.units.is_empty()
            && !formations.is_empty()
            && self.mixed_revision == Some(formations.revision())
    }

    pub(crate) fn clear_units(&mut self) {
        self.mixed_revision = None;
        self.units.clear();
    }

    pub(crate) fn set_selected(&mut self, coordinate: Option<MicroHexCoord>) {
        self.selected = coordinate;
    }

    #[cfg(test)]
    pub(crate) fn set_hovered(&mut self, coordinate: Option<MicroHexCoord>) {
        self.hovered = coordinate;
    }

    pub(crate) fn select_unit(&mut self, id: UnitId, faction: FactionId, additive: bool) {
        if additive {
            self.units.add(id, faction);
        } else {
            self.mixed_revision = None;
            self.units.replace(id, faction);
        }
    }

    pub(crate) fn select_units(
        &mut self,
        ids: &[UnitId],
        simulation: &SimulationResource,
        additive: bool,
    ) {
        let candidates = ids
            .iter()
            .filter_map(|id| simulation.unit(*id).map(|unit| (*id, unit.faction())))
            .collect::<Vec<_>>();
        if additive {
            for (id, faction) in candidates {
                self.units.add(id, faction);
            }
        } else {
            self.mixed_revision = None;
            self.units.replace_many(candidates);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Resource)]
struct DragSelection {
    start: Option<Vec2>,
    current: Option<Vec2>,
}

/// A completed, unobstructed terrain click. The relocation UI consumes it once
/// at the regular map command collection boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FormationMoveClick {
    pub(crate) formations: Vec<FormationId>,
    pub(crate) destination: MicroHexCoord,
    pub(crate) append: bool,
}

#[derive(Default, Resource)]
pub(crate) struct DirectFormationMove(pub(crate) Option<FormationMoveClick>);

#[derive(Default)]
struct CapturedSelection {
    modifiers: SelectionModifiers,
    exceeded_drag_threshold: bool,
}

/// Only a canonical whole-formation selection may issue an on-map march.
pub(crate) fn direct_march_sources(
    selection: &MapSelection,
    formations: &crate::operational_ui::FormationSelection,
    inspector: &crate::operational_ui::InspectorState,
    tool: Option<&crate::toolbar::ActiveMapTool>,
    simulation: &SimulationResource,
) -> Option<Vec<FormationId>> {
    if !selection.units().is_empty()
        || formations.is_empty()
        || inspector.focus() != crate::operational_ui::InspectorFocus::Formation
        || tool.is_some_and(|tool| *tool != crate::toolbar::ActiveMapTool::None)
    {
        return None;
    }
    let state = simulation.state();
    let ids: Vec<_> = formations.iter().collect();
    ids.iter()
        .all(|&formation| {
            state.oob().formation(formation).is_some_and(|record| {
                record.is_active() && simulation.can_command_faction(record.faction())
            })
        })
        .then(|| {
            state
                .oob()
                .canonicalise_operational_selection(&ids, state.clock().elapsed())
        })
        .filter(|roots| !roots.is_empty())
}

/// Stable presentation identity, independent of retained widget slots and grouping order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CounterClickTarget {
    Unit(UnitId),
    Formation(ech_sim::FormationId),
    UnassignedFormation(crate::macro_units::LocalFormationKey),
    Stack(crate::units::micro_stacks::StackFilter),
}

impl CounterClickTarget {
    /// A represented formation keeps command identity when its local component
    /// splits or merges. Unassigned groups retain their concrete local identity.
    pub(crate) fn local_formation(key: crate::macro_units::LocalFormationKey) -> Self {
        key.formation
            .map_or(Self::UnassignedFormation(key), Self::Formation)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CounterClick {
    Single,
    Double,
}

/// Modifiers belong to a gesture, so a released Ctrl key cannot turn its
/// pending click into ordinary selection or formation promotion.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct SelectionModifiers {
    pub(crate) control: bool,
    pub(crate) shift: bool,
}
impl SelectionModifiers {
    pub(crate) fn from_keys(keys: Option<&ButtonInput<KeyCode>>) -> Self {
        Self {
            control: keys.is_some_and(|keys| {
                keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight)
            }),
            shift: keys.is_some_and(|keys| {
                keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
            }),
        }
    }
    pub(crate) const fn unmodified(self) -> bool {
        !self.control && !self.shift
    }
    /// Tactical counter and expanded-row Shift behavior predates Ctrl toggling:
    /// a physical HQ replaces the roster, while a battalion is added.
    pub(crate) const fn counter_unit_action(self, headquarters: bool) -> UnitSelectionAction {
        self.unit_action(if headquarters {
            UnitSelectionAction::Replace
        } else {
            UnitSelectionAction::Add
        })
    }

    pub(crate) const fn unit_action(
        self,
        shift_action: UnitSelectionAction,
    ) -> UnitSelectionAction {
        if self.control {
            UnitSelectionAction::Toggle
        } else if self.shift {
            shift_action
        } else {
            UnitSelectionAction::Replace
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnitSelectionAction {
    Replace,
    Add,
    Toggle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CompletedSelectionClick {
    pub(crate) click: CounterClick,
    pub(crate) modifiers: SelectionModifiers,
}

/// Pair completed gestures with the same identity and modifier intent. A
/// Ctrl pair can promote an HQ, while Shift retains range selection.
#[derive(Default)]
pub(crate) struct CounterClickTracker {
    pressed: Option<(CounterClickTarget, Vec2, SelectionModifiers)>,
    previous: Option<(CounterClickTarget, f64, SelectionModifiers)>,
}

impl CounterClickTracker {
    pub(crate) fn cancel(&mut self) {
        self.pressed = None;
        self.previous = None;
    }

    #[cfg(test)]
    pub(crate) fn observe(
        &mut self,
        mouse: &ButtonInput<MouseButton>,
        target: Option<CounterClickTarget>,
        cursor_ui: Option<Vec2>,
        seconds: f64,
    ) -> Option<CounterClick> {
        self.observe_modified(
            mouse,
            target,
            cursor_ui,
            seconds,
            SelectionModifiers::default(),
            true,
        )
        .map(|gesture| gesture.click)
    }

    pub(crate) fn observe_modified(
        &mut self,
        mouse: &ButtonInput<MouseButton>,
        target: Option<CounterClickTarget>,
        cursor_ui: Option<Vec2>,
        seconds: f64,
        modifiers: SelectionModifiers,
        allowed: bool,
    ) -> Option<CompletedSelectionClick> {
        if !allowed || mouse.pressed(MouseButton::Middle) || mouse.pressed(MouseButton::Right) {
            self.cancel();
            return None;
        }
        if mouse.just_pressed(MouseButton::Left) {
            self.pressed = target
                .zip(cursor_ui)
                .map(|(target, point)| (target, point, modifiers));
            if self.pressed.is_none() {
                self.previous = None;
            }
        }
        if let Some((_, start, pressed_modifiers)) = &mut self.pressed {
            pressed_modifiers.control |= modifiers.control;
            pressed_modifiers.shift |= modifiers.shift;
            if cursor_ui.is_none_or(|point| point.distance(*start) > DRAG_THRESHOLD) {
                self.cancel();
            }
        }
        if !mouse.just_released(MouseButton::Left) {
            return None;
        }
        let (pressed, _, modifiers) = self.pressed.take()?;
        if target != Some(pressed) {
            self.previous = None;
            return None;
        }
        let click = self.complete(pressed, seconds, modifiers);
        Some(CompletedSelectionClick { click, modifiers })
    }

    fn complete(
        &mut self,
        target: CounterClickTarget,
        seconds: f64,
        modifiers: SelectionModifiers,
    ) -> CounterClick {
        if modifiers.shift || (modifiers.control && !matches!(target, CounterClickTarget::Unit(_)))
        {
            self.previous = None;
            return CounterClick::Single;
        }
        let double = self.previous.is_some_and(|(previous, last, prior)| {
            previous == target && prior == modifiers && (0.0..0.5).contains(&(seconds - last))
        });
        self.previous = (!double).then_some((target, seconds, modifiers));
        if double {
            CounterClick::Double
        } else {
            CounterClick::Single
        }
    }
}

/// Winit may deliver both clicks in one frame. ButtonInput retains only
/// boolean edges, so verify the raw press/release sequence and cursor motion.
/// Normal target hit testing and panel capture still apply.
#[derive(Default, Resource)]
pub(crate) struct RapidClick {
    double: bool,
    pub(crate) drag_origin: Option<Vec2>,
    cancel_drag: bool,
}

impl RapidClick {
    pub(crate) fn dragged(&self) -> bool {
        self.cancel_drag || self.drag_origin.is_some()
    }
}

fn read_rapid_click(
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    messages: Option<Res<Messages<bevy::window::WindowEvent>>>,
    mut reader: Local<bevy::ecs::message::MessageCursor<bevy::window::WindowEvent>>,
    mut last: Local<Option<(Entity, Vec2)>>,
    mut rapid: ResMut<RapidClick>,
    scale: Option<Res<bevy::ui::UiScale>>,
) {
    use bevy::window::WindowEvent;
    *rapid = RapidClick::default();
    let (Some(messages), Ok((id, window))) = (messages, windows.single()) else {
        return;
    };
    let mut edges = 0_usize;
    let mut interrupted = false;
    let cursor = window.cursor_position();
    let ui =
        crate::ui_theme::UiScaleContext::from_window(window, scale.as_deref().map_or(1., |s| s.0));
    let mut press = None;
    let mut moved_after_press = false;
    let mut invalid = false;
    for event in reader.read(&messages) {
        match event {
            WindowEvent::CursorMoved(moved) if moved.window == id => {
                *last = Some((id, moved.position));
                if edges == 1
                    && let Some(origin) = press
                {
                    moved_after_press |=
                        scaled_pointer_release(origin, moved.position, ui) == PointerRelease::Box;
                }
                if edges > 0 && cursor != Some(moved.position) {
                    interrupted = true;
                }
            }
            WindowEvent::CursorLeft(_) | WindowEvent::WindowFocused(_) => {
                interrupted = true;
                invalid = true;
                *last = None;
            }
            WindowEvent::KeyboardInput(_) | WindowEvent::MouseWheel(_) if edges > 0 => {
                interrupted = true;
                invalid = true;
            }
            WindowEvent::MouseButtonInput(button) if button.window == id => {
                invalid |= button.button != MouseButton::Left
                    || button.state.is_pressed() != edges.is_multiple_of(2);
                if edges == 0 {
                    press = last
                        .filter(|(window, _)| *window == id)
                        .map(|(_, point)| point);
                } else if edges == 1 {
                    invalid |= *last != cursor.map(|position| (id, position));
                }
                interrupted |= invalid || *last != cursor.map(|position| (id, position));
                edges += 1;
            }
            _ => {}
        }
    }
    rapid.double = edges == 4 && !interrupted && cursor.is_some() && window.focused;
    // A fast rectangle can arrive in one frame. Never infer the start from
    // the previous frame alone, or turn an excursion back into a click.
    if moved_after_press {
        rapid.drag_origin = press.filter(|&origin| {
            edges <= 2
                && !invalid
                && window.focused
                && cursor.is_some_and(|end| {
                    scaled_pointer_release(origin, end, ui) == PointerRelease::Box
                })
        });
        rapid.cancel_drag = rapid.drag_origin.is_none();
    }
}

/// Pointer selection adapters share focus/cancellation and modifier sampling.
#[derive(SystemParam)]
pub(crate) struct SelectionGestureInput<'w, 's> {
    rapid: Option<Res<'w, RapidClick>>,
    relocation: Option<Res<'w, crate::relocation::RelocationUi>>,
    motion: Option<Res<'w, CameraGestureMotion>>,
    pub(crate) mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    pub(crate) keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    time: Option<Res<'w, Time>>,
    scroll: Option<Res<'w, bevy::input::mouse::AccumulatedMouseScroll>>,
    scale: Option<Res<'w, bevy::ui::UiScale>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}
impl SelectionGestureInput<'_, '_> {
    pub(crate) fn modifiers(&self) -> SelectionModifiers {
        SelectionModifiers::from_keys(self.keys.as_deref())
    }
    pub(crate) fn allowed(&self) -> bool {
        !self
            .relocation
            .as_deref()
            .is_some_and(crate::relocation::RelocationUi::blocks_map_orders)
            && self.windows.single().is_ok_and(|window| window.focused)
            && self.motion.as_deref().is_none_or(|motion| !motion.moving)
            && self
                .keys
                .as_deref()
                .is_none_or(|keys| !selection_cancel_key(keys))
            && self
                .scroll
                .as_deref()
                .is_none_or(|scroll| scroll.delta == Vec2::ZERO)
    }
    pub(crate) fn observe(
        &self,
        clicks: &mut CounterClickTracker,
        target: Option<CounterClickTarget>,
    ) -> Option<CompletedSelectionClick> {
        let mouse = self.mouse.as_deref()?;
        if self.rapid.as_deref().is_some_and(RapidClick::dragged) {
            clicks.cancel();
            return None;
        }
        let cursor = self.windows.single().ok().and_then(|window| {
            crate::ui_theme::UiScaleContext::from_window(
                window,
                self.scale.as_deref().map_or(1., |scale| scale.0),
            )
            .cursor_to_ui(window.cursor_position())
        });
        let mut completed = clicks.observe_modified(
            mouse,
            target,
            cursor,
            self.time.as_deref().map_or(0., Time::elapsed_secs_f64),
            self.modifiers(),
            self.allowed(),
        )?;
        if self.rapid.as_deref().is_some_and(|frame| frame.double)
            && matches!(target, Some(CounterClickTarget::Unit(_)))
            && !completed.modifiers.shift
        {
            clicks.cancel();
            completed.click = CounterClick::Double;
        }
        Some(completed)
    }
    pub(crate) fn complete_action<T: Copy + Eq>(
        &self,
        gesture: &mut UiSelectionGesture<T>,
        target: Option<T>,
    ) -> Option<(T, SelectionModifiers)> {
        let mouse = self.mouse.as_deref()?;
        if self.rapid.as_deref().is_some_and(RapidClick::dragged) {
            gesture.cancel();
            return None;
        }
        let cursor = self.windows.single().ok().and_then(|window| {
            crate::ui_theme::UiScaleContext::from_window(
                window,
                self.scale.as_deref().map_or(1., |scale| scale.0),
            )
            .cursor_to_ui(window.cursor_position())
        });
        gesture.observe(mouse, target, cursor, self.modifiers(), self.allowed())
    }
    pub(crate) fn keyboard_activation(&self) -> bool {
        self.mouse.is_none()
            || (self.mouse.as_deref().is_none_or(|mouse| {
                !mouse.pressed(MouseButton::Left) && !mouse.just_released(MouseButton::Left)
            }) && self.keys.as_deref().is_some_and(|keys| {
                keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space)
            }))
    }
}

pub(crate) fn selection_cancel_key(keys: &ButtonInput<KeyCode>) -> bool {
    [
        KeyCode::Escape,
        KeyCode::KeyW,
        KeyCode::KeyA,
        KeyCode::KeyS,
        KeyCode::KeyD,
        KeyCode::KeyQ,
        KeyCode::KeyE,
        KeyCode::KeyR,
        KeyCode::KeyF,
        KeyCode::Home,
    ]
    .into_iter()
    .any(|key| keys.pressed(key))
}

/// Completed UI actions carry their stable semantic identity through row reuse.
pub(crate) struct UiSelectionGesture<T> {
    pressed: Option<(T, Vec2, SelectionModifiers)>,
}
impl<T> Default for UiSelectionGesture<T> {
    fn default() -> Self {
        Self { pressed: None }
    }
}
impl<T: Copy + Eq> UiSelectionGesture<T> {
    pub(crate) fn cancel(&mut self) {
        self.pressed = None;
    }
    pub(crate) fn observe(
        &mut self,
        mouse: &ButtonInput<MouseButton>,
        target: Option<T>,
        cursor: Option<Vec2>,
        modifiers: SelectionModifiers,
        allowed: bool,
    ) -> Option<(T, SelectionModifiers)> {
        if !allowed || mouse.pressed(MouseButton::Middle) || mouse.pressed(MouseButton::Right) {
            self.cancel();
            return None;
        }
        if mouse.just_pressed(MouseButton::Left) {
            self.pressed = target
                .zip(cursor)
                .map(|(target, cursor)| (target, cursor, modifiers));
        }
        if let Some((_, start, captured)) = &mut self.pressed {
            captured.control |= modifiers.control;
            captured.shift |= modifiers.shift;
            if cursor.is_none_or(|cursor| cursor.distance(*start) > DRAG_THRESHOLD) {
                self.cancel();
            }
        }
        if !mouse.just_released(MouseButton::Left) {
            return None;
        }
        let (pressed, _, captured) = self.pressed.take()?;
        (target == Some(pressed)).then_some((pressed, captured))
    }
}

/// Current-frame map counter geometry plus a retained, explicit inspector
/// chooser. Membership stays in its existing caches; camera projection only
/// publishes one rectangle and stable browse key per counter.
#[derive(Default, Resource)]
pub(crate) struct CounterOverlapState {
    layers: [Vec<(crate::operational_ui::LocalInspection, Rect)>; 3],
    pending: Option<crate::operational_ui::LocalInspection>,
    /// Completed face click for this frame only. Reopening a stack need not change the choices.
    pub(crate) clicked: Option<crate::operational_ui::LocalInspection>,
    pub(crate) choices: Vec<crate::operational_ui::LocalInspection>,
    pub(crate) revision: u64,
}

impl CounterOverlapState {
    pub(crate) fn published(
        &self,
    ) -> impl Iterator<Item = (crate::operational_ui::LocalInspection, Rect)> + '_ {
        self.layers.iter().flatten().copied()
    }

    pub(crate) fn publish(
        &mut self,
        level: crate::overview::RepresentationLevel,
        entries: impl IntoIterator<Item = (crate::operational_ui::LocalInspection, Rect)>,
    ) {
        let index = match level {
            crate::overview::RepresentationLevel::Tactical => 0,
            crate::overview::RepresentationLevel::Formations => 1,
            crate::overview::RepresentationLevel::Macro => 2,
        };
        self.layers[index].clear();
        self.layers[index].extend(entries);
    }

    pub(crate) fn request(&mut self, selected: crate::operational_ui::LocalInspection) {
        self.pending = Some(selected);
    }

    pub(crate) fn resolve(&mut self) -> Option<crate::operational_ui::LocalInspection> {
        let selected = self.pending.take()?;
        let mut choices = vec![selected];
        if let Some((_, selected_rect)) = self
            .layers
            .iter()
            .flatten()
            .find(|(key, _)| *key == selected)
        {
            for (key, rect) in self.layers.iter().flatten() {
                if rect.min.x < selected_rect.max.x
                    && rect.max.x > selected_rect.min.x
                    && rect.min.y < selected_rect.max.y
                    && rect.max.y > selected_rect.min.y
                    && !choices.contains(key)
                {
                    choices.push(*key);
                }
            }
        }
        if self.choices != choices {
            self.choices = choices;
            self.revision = self.revision.saturating_add(1);
        }
        Some(selected)
    }
}

pub(crate) fn resolve_counter_overlaps(
    mut overlaps: ResMut<CounterOverlapState>,
    mut inspector: ResMut<crate::operational_ui::InspectorState>,
) {
    overlaps.clicked = overlaps.resolve();
    if let Some(selected) = overlaps.clicked {
        inspector.remember_local(selected);
    }
}

/// Latest direct-map order collection result shown by the contextual command UI.
#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct ContextualOrderFeedback {
    message: String,
    receipt_detail: String,
    front_line: bool,
    revision: u64,
}

impl ContextualOrderFeedback {
    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn receipt_detail(&self) -> &str {
        &self.receipt_detail
    }

    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn set(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.message != message || self.front_line || !self.receipt_detail.is_empty() {
            self.message = message;
            self.receipt_detail.clear();
            self.front_line = false;
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) fn set_receipt(&mut self, summary: String, detail: String) {
        self.message = summary;
        self.receipt_detail = detail;
        self.front_line = false;
        self.revision = self.revision.saturating_add(1);
    }

    pub(crate) fn set_front_line(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.message != message || !self.front_line || !self.receipt_detail.is_empty() {
            self.message = message;
            self.receipt_detail.clear();
            self.front_line = true;
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) const fn is_front_line(&self) -> bool {
        self.front_line
    }

    fn clear(&mut self) {
        if !self.message.is_empty() {
            self.message.clear();
            self.receipt_detail.clear();
            self.front_line = false;
            self.revision = self.revision.saturating_add(1);
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct SelectionContext<'w> {
    pub(crate) overlaps: Option<ResMut<'w, CounterOverlapState>>,
    pub(crate) formations: Option<ResMut<'w, crate::operational_ui::FormationSelection>>,
    pub(crate) front_line: Option<ResMut<'w, crate::frontline::FrontLineToolState>>,
    pub(crate) combat: Option<ResMut<'w, crate::combat::CombatPanelState>>,
    pub(crate) toolbar: Option<ResMut<'w, crate::toolbar::ToolbarState>>,
    pub(crate) map_tool: Option<ResMut<'w, crate::toolbar::ActiveMapTool>>,
}

/// Geography tools pick the terrain under the pointer even when a projected
/// counter overhangs an adjacent hex. Panels still own their entire gestures.
pub(crate) fn terrain_drafting(tool: Option<&crate::toolbar::ActiveMapTool>) -> bool {
    use crate::toolbar::ActiveMapTool::*;
    matches!(
        tool,
        Some(
            ObjectivePick
                | OffensiveDraw
                | OffensiveEdit
                | FallbackDraw
                | FrontLineDraw
                | FrontLineEdit
        )
    )
}

impl SelectionContext<'_> {
    pub(crate) fn terrain_drafting(&self) -> bool {
        terrain_drafting(self.map_tool.as_deref())
    }

    /// Opening a membership browser changes only inspector/tool context. Existing
    /// stable unit and formation selections remain available when browsing ends.
    pub(crate) fn activate_inspection(&mut self) {
        if let Some(front_line) = self.front_line.as_deref_mut() {
            front_line.cancel();
            front_line.select_order(None);
        }
        if let Some(combat) = self.combat.as_deref_mut() {
            combat.close();
        }
        if let Some(map_tool) = self.map_tool.as_deref_mut() {
            *map_tool = crate::toolbar::ActiveMapTool::None;
        }
        if let Some(toolbar) = self.toolbar.as_deref_mut() {
            toolbar.activate(crate::toolbar::ToolbarContext::Hidden);
        }
    }

    pub(crate) fn activate_unit_selection(&mut self, has_units: bool) {
        self.activate_unit_context(has_units, true);
    }

    fn activate_unit_context(&mut self, has_units: bool, clear_formations: bool) {
        if clear_formations && let Some(formations) = self.formations.as_deref_mut() {
            formations.clear();
        }
        if let Some(front_line) = self.front_line.as_deref_mut() {
            front_line.cancel();
            front_line.select_order(None);
        }
        if let Some(combat) = self.combat.as_deref_mut() {
            combat.close();
        }
        if let Some(map_tool) = self.map_tool.as_deref_mut() {
            *map_tool = crate::toolbar::ActiveMapTool::None;
        }
        if let Some(toolbar) = self.toolbar.as_deref_mut() {
            toolbar.activate(if has_units {
                crate::toolbar::ToolbarContext::UnitSelection
            } else {
                crate::toolbar::ToolbarContext::Hidden
            });
        }
    }

    /// Canonical physical identity selection shared by map, OOB and inspector.
    /// Ctrl toggles only this UnitId and never resolves an HQ to its formation.
    pub(crate) fn select_physical_unit(
        &mut self,
        id: UnitId,
        simulation: &SimulationResource,
        policy: CombatVisibilityPolicy,
        selection: &mut MapSelection,
        inspector: &mut crate::operational_ui::InspectorState,
        action: UnitSelectionAction,
    ) -> bool {
        let Some(unit) = simulation
            .unit(id)
            .filter(|unit| policy.permits(unit.faction()))
        else {
            return false;
        };
        if action != UnitSelectionAction::Replace
            && self.formations.as_deref().is_some_and(|commands| {
                commands.iter().any(|command| {
                    simulation
                        .state()
                        .oob()
                        .formation(command)
                        .is_none_or(|r| r.faction() != unit.faction())
                })
            })
        {
            return false;
        }
        match action {
            UnitSelectionAction::Replace => selection.units.replace(id, unit.faction()),
            UnitSelectionAction::Add => {
                if !selection.units.add(id, unit.faction()) {
                    return false;
                }
            }
            UnitSelectionAction::Toggle => {
                if !selection.units.toggle(id, unit.faction()) {
                    return false;
                }
            }
        }
        selection.selected = selection
            .units
            .primary()
            .and_then(|id| simulation.unit(id))
            .filter(|unit| unit.is_on_map())
            .map(Unit::position);
        self.finish_physical_selection(
            selection,
            inspector,
            action != UnitSelectionAction::Replace,
        );
        true
    }

    fn finish_physical_selection(
        &mut self,
        selection: &mut MapSelection,
        inspector: &mut crate::operational_ui::InspectorState,
        additive: bool,
    ) {
        self.activate_unit_context(!selection.units.is_empty(), !additive);
        selection.mark_mixed(self.formations.as_deref());
        if selection.units.is_empty()
            && self
                .formations
                .as_deref()
                .is_some_and(|ids| !ids.is_empty())
        {
            inspector.focus_formation();
            self.activate_hq_selection(false);
        } else {
            inspector.focus_unit();
        }
    }

    /// Shift selection preserves the actual endpoint, regardless of the
    /// stable sort order. A physical HQ never expands into its command.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn select_physical_range(
        &mut self,
        primary: UnitId,
        ids: impl Iterator<Item = UnitId>,
        simulation: &SimulationResource,
        policy: CombatVisibilityPolicy,
        selection: &mut MapSelection,
        inspector: &mut crate::operational_ui::InspectorState,
        additive: bool,
    ) -> bool {
        let Some(unit) = simulation
            .unit(primary)
            .filter(|u| policy.permits(u.faction()))
        else {
            return false;
        };
        let side = unit.faction();
        if additive
            && (selection.units.faction().is_some_and(|f| f != side)
                || self.formations.as_deref().is_some_and(|f| {
                    f.iter().any(|id| {
                        simulation
                            .state()
                            .oob()
                            .formation(id)
                            .is_none_or(|r| r.faction() != side)
                    })
                }))
        {
            return false;
        }
        let mut range: Vec<_> = ids
            .filter(|&id| simulation.unit(id).is_some_and(|u| u.faction() == side))
            .collect();
        if !range.contains(&primary) {
            return false;
        }
        if additive {
            range.extend(selection.units.iter());
        }
        range.sort_unstable();
        range.dedup();
        selection.units = UnitSelection {
            selected: range,
            primary: Some(primary),
            faction: Some(side),
        };
        selection.selected = unit.is_on_map().then(|| unit.position());
        self.finish_physical_selection(selection, inspector, additive);
        true
    }

    /// Resolve a list gesture against the same command identities used by the
    /// map and shelf. Physical rows in an expanded branch never join the range.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn select_command_range(
        &mut self,
        primary: ech_sim::FormationId,
        range: impl Iterator<Item = ech_sim::FormationId>,
        simulation: &SimulationResource,
        policy: CombatVisibilityPolicy,
        selection: &mut MapSelection,
        inspector: &mut crate::operational_ui::InspectorState,
        additive: bool,
    ) -> bool {
        let state = simulation.state();
        let oob = state.oob();
        let Some(record) = oob.formation(primary).filter(|record| {
            crate::operational_ui::formation_is_command_candidate(record)
                && policy.permits(record.faction())
        }) else {
            return false;
        };
        let Some(formations) = self.formations.as_deref_mut() else {
            return false;
        };
        let allowed = |id: &ech_sim::FormationId| {
            oob.formation(*id).is_some_and(|candidate| {
                candidate.faction() == record.faction()
                    && crate::operational_ui::formation_is_command_candidate(candidate)
            })
        };
        let mut ids: Vec<_> = range.filter(allowed).collect();
        if !ids.contains(&primary) {
            return false;
        }
        if additive {
            if !formations.iter().all(|id| allowed(&id))
                || selection
                    .units()
                    .faction()
                    .is_some_and(|f| f != record.faction())
            {
                return false;
            }
            ids.extend(formations.iter());
        } else {
            selection.clear_units();
            selection.set_selected(None);
        }
        let canonical = oob.canonicalise_operational_selection(&ids, state.clock().elapsed());
        formations.replace_commands(&canonical, Some(primary));
        selection.mark_mixed(Some(formations));
        inspector.focus_formation();
        self.activate_hq_selection(false);
        true
    }

    /// Ctrl-double-click adds a whole command. Remove the physical HQ picked
    /// by the first click only after a valid promotion. Mixed recipients are
    /// deduplicated at order time, without losing their explicit identities.
    pub(crate) fn promote_hq(
        &mut self,
        id: FormationId,
        simulation: &SimulationResource,
        policy: CombatVisibilityPolicy,
        selection: &mut MapSelection,
        inspector: &mut crate::operational_ui::InspectorState,
        control: bool,
    ) -> bool {
        if !control {
            return self
                .select_explicit_formation(id, simulation, policy, selection, inspector, false);
        }
        let Some(hq) = simulation
            .state()
            .oob()
            .formation(id)
            .and_then(ech_sim::FormationRecord::hq_unit)
        else {
            return false;
        };
        if !self.select_command_range(
            id,
            std::iter::once(id),
            simulation,
            policy,
            selection,
            inspector,
            true,
        ) {
            return false;
        }
        selection.units.remove(hq);
        selection.selected = selection
            .units
            .primary()
            .and_then(|unit| simulation.unit(unit))
            .map(Unit::position);
        true
    }

    /// Explicit formation actions replace the prior physical roster unless Ctrl
    /// requests a mixed hierarchy source selection. Admission remains canonical.
    pub(crate) fn select_explicit_formation(
        &mut self,
        id: ech_sim::FormationId,
        simulation: &SimulationResource,
        policy: CombatVisibilityPolicy,
        selection: &mut MapSelection,
        inspector: &mut crate::operational_ui::InspectorState,
        toggle: bool,
    ) -> bool {
        let Some(record) = simulation.state().oob().formation(id) else {
            return false;
        };
        if !record.is_active() || !policy.permits(record.faction()) {
            return false;
        }
        let Some(formations) = self.formations.as_deref_mut() else {
            return false;
        };
        if toggle {
            if selection
                .units()
                .faction()
                .is_some_and(|f| f != record.faction())
                || !formations.toggle_corps_candidate(
                    id,
                    simulation.state().oob(),
                    simulation.clock().elapsed(),
                )
            {
                return false;
            }
        } else {
            formations.select(id);
            selection.clear_units();
            selection.set_selected(None);
        }
        selection.mark_mixed(Some(formations));
        if formations.is_empty() {
            inspector.focus_unit();
            self.activate_unit_selection(!selection.units().is_empty());
            return true;
        }
        let preserve = self.front_line.as_deref().is_some_and(|front| {
            crate::frontline::selected_front_line_accepts_formation(front, simulation.state(), id)
        });
        inspector.focus_formation();
        self.activate_hq_selection(preserve);
        true
    }

    pub(crate) fn activate_hq_selection(&mut self, preserve_front_line: bool) {
        if !preserve_front_line && let Some(front_line) = self.front_line.as_deref_mut() {
            front_line.cancel();
            front_line.select_order(None);
        }
        if let Some(combat) = self.combat.as_deref_mut() {
            combat.close();
        }
        if let Some(map_tool) = self.map_tool.as_deref_mut() {
            *map_tool = crate::toolbar::ActiveMapTool::None;
        }
        if let Some(toolbar) = self.toolbar.as_deref_mut() {
            toolbar.activate(if preserve_front_line {
                crate::toolbar::ToolbarContext::FrontLineSelection
            } else {
                crate::toolbar::ToolbarContext::FormationSelection
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct StackTrayRect {
    min: Vec2,
    max: Vec2,
}

impl StackTrayRect {
    fn contains(self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    fn row_at(self, point: Vec2, row_count: usize) -> Option<usize> {
        if !self.contains(point) || point.y < self.min.y + STACK_TRAY_HEADER_HEIGHT {
            return None;
        }
        let row = ((point.y - self.min.y - STACK_TRAY_HEADER_HEIGHT) / STACK_TRAY_ROW_HEIGHT)
            .floor() as usize;
        (row < row_count).then_some(row)
    }
}

fn stack_tray_height(row_count: usize) -> f32 {
    STACK_TRAY_HEADER_HEIGHT
        + row_count as f32 * STACK_TRAY_ROW_HEIGHT
        + STACK_TRAY_READINESS_HEIGHT
}

/// Keep rows at their authored height and page the list, including at high DPI.
fn stack_tray_visible_rows(total: usize, logical_height: f32) -> usize {
    let available = logical_height - 140.0 - STACK_TRAY_HEADER_HEIGHT - STACK_TRAY_READINESS_HEIGHT;
    total.min((available / STACK_TRAY_ROW_HEIGHT).floor().max(1.0) as usize)
}

fn stack_tray_page(total: usize, visible: usize, offset: usize) -> std::ops::Range<usize> {
    let start = offset.min(total.saturating_sub(visible));
    start..(start + visible).min(total)
}

fn current_stack_tray_rect(
    camera: &Camera,
    camera_transform: &GlobalTransform,
    ui: crate::ui_theme::UiScaleContext,
    selection: &MapSelection,
    simulation: &SimulationResource,
) -> Option<StackTrayRect> {
    let coordinate = selection.selected?;
    let occupants = simulation.state().occupants_at(coordinate);
    if occupants.is_empty() {
        return None;
    }
    let representative = occupants.last().and_then(|id| simulation.unit(*id))?;
    let world_position = unit_world_position(representative, simulation.state())?;
    let projected = camera
        .world_to_viewport(camera_transform, world_position)
        .ok()
        .and_then(|point| ui.screen_to_ui(point))?;
    let logical_size = ui.logical_size();
    let height = stack_tray_height(stack_tray_visible_rows(occupants.len(), logical_size.y));
    let width = STACK_TRAY_WIDTH.min(logical_size.x);
    // Keep the tray beside the counter and outside the persistent left HUD.
    // Left placement also leaves the right-hand battle inspector and marker
    // visible; this same geometry is used by camera/input hit testing.
    let left_gutter: f32 = if logical_size.x >= 800.0 { 404.0 } else { 0.0 };
    let preferred_left = projected.x - width - STACK_TRAY_OFFSET.x;
    let left = preferred_left.clamp(
        left_gutter.min((logical_size.x - width).max(0.0)),
        (logical_size.x - width).max(0.0),
    );
    let maximum_top = (logical_size.y - height - 112.0).max(0.0);
    let preferred_top = if left > preferred_left {
        // In a narrow map corridor the left gutter prevents a fully lateral
        // tray. Move below the counter/marker, or above when near the toolbar.
        let below = projected.y + 64.0;
        if below <= maximum_top {
            below
        } else {
            projected.y - height - 64.0
        }
    } else {
        projected.y + STACK_TRAY_OFFSET.y
    };
    let top = preferred_top.clamp(0.0, maximum_top);
    Some(StackTrayRect {
        min: Vec2::new(left, top),
        max: Vec2::new(left + width, top + height),
    })
}

pub(crate) fn cursor_over_current_stack_tray(
    _cursor: Option<Vec2>,
    _camera: &Camera,
    _camera_transform: &GlobalTransform,
    _ui: crate::ui_theme::UiScaleContext,
    _selection: &MapSelection,
    _simulation: &SimulationResource,
) -> bool {
    false
}

fn hide_stack_tray(tray: &mut StackTrayState, visibility: &mut Visibility) {
    tray.rect = None;
    tray.rows.clear();
    tray.readiness_coordinate = None;
    tray.readiness_ids.clear();
    tray.readiness.clear();
    tray.scroll_offset = 0;
    *visibility = Visibility::Hidden;
}

fn stack_readiness_needs_refresh(
    tray: &StackTrayState,
    coordinate: MicroHexCoord,
    occupant_ids: &[UnitId],
    invalidations: &PresentationInvalidations,
) -> bool {
    tray.readiness_coordinate != Some(coordinate)
        || tray.readiness_ids != occupant_ids
        || invalidations
            .changed_units()
            .iter()
            .any(|id| tray.readiness_ids.binary_search(id).is_ok())
}

#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct StackTrayState {
    rect: Option<StackTrayRect>,
    rows: Vec<UnitId>,
    readiness_coordinate: Option<MicroHexCoord>,
    readiness_ids: Vec<UnitId>,
    readiness: String,
    scroll_offset: usize,
    inspected_group: Option<crate::units::micro_stacks::StackFilter>,
    /// The legacy floating renderer is retired; membership opens in the inspector.
    floating_enabled: bool,
    group_opened_this_frame: bool,
}

impl StackTrayState {
    pub(crate) fn blocks_map_pointer(
        &self,
        cursor: Option<Vec2>,
        ui: crate::ui_theme::UiScaleContext,
    ) -> bool {
        ui.cursor_to_ui(cursor)
            .is_some_and(|point| self.rect.is_some_and(|rect| rect.contains(point)))
    }

    #[cfg(test)]
    pub(crate) fn activate_for_test(&mut self, min: Vec2, max: Vec2) {
        self.rect = Some(StackTrayRect { min, max });
    }
}

#[derive(Component)]
struct StackTray;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PointerRelease {
    Click,
    Box,
}

fn pointer_release(start: Vec2, end: Vec2) -> PointerRelease {
    if start.distance_squared(end) <= DRAG_THRESHOLD * DRAG_THRESHOLD {
        PointerRelease::Click
    } else {
        PointerRelease::Box
    }
}

fn scaled_pointer_release(
    start: Vec2,
    end: Vec2,
    ui: crate::ui_theme::UiScaleContext,
) -> PointerRelease {
    let start = ui.screen_to_ui(start).unwrap_or(start);
    let end = ui.screen_to_ui(end).unwrap_or(end);
    pointer_release(start, end)
}

fn cursor_over_ui(
    cursor: Option<Vec2>,
    panel: &crate::oob_panel::OobPanelState,
    stack_tray: Option<&StackTrayState>,
    command_cards: Option<&crate::command_cards::CorpsCommandCardPointerCapture>,
    ui: crate::ui_theme::UiScaleContext,
    hud: Option<&crate::hud::HudLayout>,
) -> bool {
    hud.map_or_else(
        || crate::operational_ui::cursor_over_operational_ui(cursor, panel, ui),
        |hud| crate::ui_theme::hud_blocks_pointer(hud, cursor, ui),
    ) || stack_tray.is_some_and(|tray| tray.blocks_map_pointer(cursor, ui))
        || command_cards
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer)
}

fn click_occupant(
    selection: &MapSelection,
    simulation: &SimulationResource,
    additive: bool,
    policy: CombatVisibilityPolicy,
) -> Option<UnitId> {
    let coordinate = selection.hovered;
    coordinate.and_then(|coordinate| {
        let occupants = simulation
            .state()
            .occupants_at(coordinate)
            .iter()
            .copied()
            .filter(|id| {
                simulation
                    .unit(*id)
                    .is_some_and(|unit| unit.is_on_map() && policy.permits(unit.faction()))
            })
            .collect::<Vec<_>>();
        if occupants.is_empty() {
            return None;
        }
        if !additive
            && selection.selected == Some(coordinate)
            && let Some(primary) = selection.units.primary()
            && let Ok(index) = occupants.binary_search(&primary)
        {
            return Some(occupants[(index + occupants.len() - 1) % occupants.len()]);
        }
        stack_visible_unit(simulation, &occupants, &selection.units)
    })
}

fn apply_click(
    selection: &mut MapSelection,
    simulation: &SimulationResource,
    additive: bool,
    policy: CombatVisibilityPolicy,
) -> Option<UnitId> {
    let coordinate = selection.hovered;
    let occupant = click_occupant(selection, simulation, additive, policy);
    selection.selected = coordinate;
    match occupant.and_then(|id| simulation.unit(id).map(|unit| (id, unit.faction()))) {
        Some((id, faction)) if additive => {
            selection.units.toggle(id, faction);
        }
        Some((id, faction)) => selection.units.replace(id, faction),
        None if !additive => selection.units.clear(),
        None => {}
    }
    occupant
}

pub(crate) fn formation_for_hq(
    simulation: &SimulationResource,
    unit_id: UnitId,
) -> Option<ech_sim::FormationId> {
    simulation
        .unit(unit_id)
        .filter(|unit| unit.role() == UnitRole::Headquarters)
        .and_then(|unit| simulation.state().oob().hq_formation_for_unit(unit.id()))
        .filter(|formation| formation.is_active())
        .map(ech_sim::FormationRecord::id)
}

#[cfg(test)]
fn select_physical_hq(
    selection: &mut MapSelection,
    simulation: &SimulationResource,
    unit_id: UnitId,
) -> Option<ech_sim::FormationId> {
    let formation = formation_for_hq(simulation, unit_id)?;
    let unit = simulation.unit(unit_id)?;
    selection.set_selected(Some(unit.position()));
    selection.units.replace(unit_id, unit.faction());
    Some(formation)
}

/// Returns every represented Formation HQ on the hovered hex in stable unit-ID order.
pub(crate) fn hovered_formation_hqs(
    selection: &MapSelection,
    simulation: &SimulationResource,
) -> Vec<(UnitId, ech_sim::FormationId)> {
    selection.hovered.map_or_else(Vec::new, |coordinate| {
        simulation
            .state()
            .occupants_at(coordinate)
            .iter()
            .copied()
            .filter_map(|unit_id| {
                formation_for_hq(simulation, unit_id).map(|formation| (unit_id, formation))
            })
            .collect()
    })
}

fn stack_visible_unit(
    simulation: &SimulationResource,
    occupants: &[UnitId],
    selection: &UnitSelection,
) -> Option<UnitId> {
    let mut ids = occupants.to_vec();
    ids.sort_unstable_by_key(|id| {
        let unit = simulation.unit(*id);
        (
            !selection.contains(*id),
            selection.primary() != Some(*id),
            unit.is_some_and(|unit| unit.role() == UnitRole::Headquarters),
            *id,
        )
    });
    ids.first().copied()
}

fn apply_box(
    selection: &mut MapSelection,
    simulation: &SimulationResource,
    ids: &[UnitId],
    modifiers: SelectionModifiers,
    policy: CombatVisibilityPolicy,
) {
    let mut visible = ids
        .iter()
        .copied()
        .filter_map(|id| {
            let unit = simulation.unit(id)?;
            (unit.is_on_map()
                && policy.permits(unit.faction())
                && simulation.can_command_faction(unit.faction()))
            .then_some((id, unit.faction()))
        })
        .collect::<Vec<_>>();
    visible.sort_unstable_by_key(|&(id, _)| id);
    visible.dedup();
    if modifiers.unmodified() {
        selection.units.replace_many(visible);
        if selection.units.is_empty() {
            selection.selected = None;
            return;
        }
    } else {
        let Some(faction) = selection
            .units
            .faction()
            .or_else(|| visible.first().map(|v| v.1))
        else {
            return;
        };
        let mut changed = false;
        let mut merged: std::collections::BTreeSet<_> = selection.units.iter().collect();
        for (id, side) in visible {
            if side != faction {
                continue;
            }
            changed = true;
            if !merged.insert(id) && modifiers.control {
                merged.remove(&id);
            }
        }
        if !changed {
            return;
        }
        selection
            .units
            .replace_many(merged.into_iter().map(|id| (id, faction)));
    }
    selection.selected = selection
        .units
        .primary()
        .and_then(|id| simulation.unit(id))
        .map(Unit::position);
    if !selection.units.is_empty() {
        selection.box_revision = selection.box_revision().saturating_add(1);
    }
}

#[derive(Component)]
struct SelectionReadout;

fn readout_content_fits(size: Vec2, text_size: Vec2, padding: Vec2) -> bool {
    size.is_finite()
        && text_size.is_finite()
        && padding.is_finite()
        && (text_size + padding).cmple(size + Vec2::ONE).all()
}

/// Native capture assertion uses actual shaped text and physical panel dimensions.
pub(crate) fn assert_selection_readout_fits(world: &mut World) {
    let mut query = world
        .query_filtered::<(&ComputedNode, &bevy::text::TextLayoutInfo), With<SelectionReadout>>();
    let (node, text) = query.single(world).expect("one selection readout");
    let padding = node.padding.min_inset + node.padding.max_inset;
    // Bevy 0.20 reports shaped text.size in physical pixels, like ComputedNode.
    let text_size = text.size;
    assert!(
        readout_content_fits(node.size(), text_size, padding),
        "selection readout overflow: panel {:?}, text {:?}, padding {:?}",
        node.size(),
        text_size,
        padding
    );
    eprintln!(
        "Project Echelon V3 inspector fit: panel {:?}, text {:?}, padding {:?}",
        node.size(),
        text_size,
        padding
    );
}

#[derive(Component)]
struct SelectionBox;

fn setup_selection(
    mut commands: Commands,
    theme: Option<Res<crate::ui_theme::OperationalUiTheme>>,
    imported: Option<Res<crate::session::ImportedTerrain>>,
    font: Option<Res<crate::oob_panel::BrowserFont>>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    let theme = theme.as_deref().cloned().unwrap_or_default();
    let readout = commands
        .spawn((
            Name::new("Micro hex selection readout"),
            Text::new(selection_readout(None, None)),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                top: px(12),
                left: px(404),
                ..default()
            },
            crate::operational_ui::DevelopmentReadout,
            Visibility::Hidden,
            SelectionReadout,
        ))
        .id();
    if imported.as_deref().is_some_and(|i| i.0.is_some()) {
        commands
            .entity(readout)
            .remove::<crate::operational_ui::DevelopmentReadout>()
            .insert((
                Visibility::Visible,
                crate::overview::TerrainPanel,
                Node {
                    position_type: PositionType::Absolute,
                    right: px(12),
                    top: px(
                        if imported
                            .as_deref()
                            .and_then(|i| i.0.as_ref())
                            .is_some_and(|data| data.candidate_data.is_some())
                        {
                            540.0
                        } else {
                            504.0
                        },
                    ),
                    width: px(238),
                    min_height: px(
                        if imported
                            .as_deref()
                            .and_then(|i| i.0.as_ref())
                            .is_some_and(|data| data.metadata["candidate"]["scenario_version"] == 3)
                        {
                            V3_READOUT_MIN_HEIGHT
                        } else if imported
                            .as_deref()
                            .and_then(|i| i.0.as_ref())
                            .is_some_and(|data| data.candidate_data.is_some())
                        {
                            212.0
                        } else {
                            142.0
                        },
                    ),
                    padding: UiRect::all(px(8)),
                    ..default()
                },
                TextFont {
                    font: font
                        .as_deref()
                        .map(|f| f.0.clone().into())
                        .unwrap_or_default(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                BackgroundColor(theme.panel_background),
                crate::ui_theme::UiPointerSurface,
                GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            ));
    }
    if hud.is_some() {
        commands
            .entity(readout)
            .remove::<crate::ui_theme::UiPointerSurface>()
            .remove::<crate::overview::TerrainPanel>()
            .insert((
                crate::operational_ui::DevelopmentReadout,
                Visibility::Inherited,
                Node {
                    width: percent(100.),
                    padding: UiRect::all(px(8.)),
                    flex_shrink: 0.,
                    ..default()
                },
                TextFont {
                    font: font
                        .as_deref()
                        .map(|f| f.0.clone().into())
                        .unwrap_or_default(),
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ));
        commands
            .spawn((
                Name::new("Developer terrain diagnostics"),
                crate::hud::HudPanel::TerrainDiagnostics,
                crate::ui_theme::UiPointerSurface,
                ScrollPosition::default(),
                Node {
                    position_type: PositionType::Absolute,
                    overflow: Overflow::scroll_y(),
                    flex_direction: FlexDirection::Column,
                    border: UiRect::all(px(1.)),
                    ..default()
                },
                theme.panel_border(),
                BackgroundColor(theme.panel_background),
                GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
                Visibility::Hidden,
            ))
            .add_child(readout);
    }
    commands.spawn((
        Name::new("Drag selection box"),
        Node {
            position_type: PositionType::Absolute,
            border: UiRect::all(px(1.0)),
            ..default()
        },
        BorderColor::all(Color::srgb(0.2, 0.85, 1.0)),
        BackgroundColor(Color::srgba(0.15, 0.6, 0.9, 0.12)),
        Visibility::Hidden,
        SelectionBox,
    ));
    commands.spawn((
        Name::new("Selected micro-hex stack tray"),
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        bevy::text::LineHeight::Px(STACK_TRAY_ROW_HEIGHT),
        TextColor(Color::WHITE),
        BackgroundColor(theme.panel_background),
        Node {
            position_type: PositionType::Absolute,
            width: px(STACK_TRAY_WIDTH),
            padding: UiRect::horizontal(px(6.0)),
            overflow: Overflow::clip(),
            ..default()
        },
        TextLayout::no_wrap(),
        GlobalZIndex(30),
        crate::ui_theme::UiPointerSurface,
        Visibility::Hidden,
        StackTray,
    ));
}

#[allow(clippy::too_many_arguments)]
fn select_stack_tray_row(
    input: SelectionGestureInput,
    mut tray: ResMut<StackTrayState>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
    mut inspector: Option<ResMut<crate::operational_ui::InspectorState>>,
    mut context: SelectionContext,
    mut gesture: Local<CounterClickTracker>,
) {
    // A projected counter can open a tray beneath the same cursor this frame.
    // Browsing the group must not also activate its newly revealed member row.
    if tray.group_opened_this_frame {
        tray.group_opened_this_frame = false;
        gesture.cancel();
        return;
    }
    let Some((window, cursor)) = input
        .windows
        .single()
        .ok()
        .and_then(|window| window.cursor_position().map(|cursor| (window, cursor)))
    else {
        gesture.cancel();
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(
        window,
        input.scale.as_deref().map_or(1., |scale| scale.0),
    );
    if context
        .combat
        .as_deref()
        .is_some_and(|panel| panel.contains_pointer(Some(cursor), ui))
    {
        gesture.cancel();
        return;
    }
    let Some(cursor) = ui.screen_to_ui(cursor) else {
        return;
    };
    let target = tray
        .rect
        .and_then(|rect| rect.row_at(cursor, tray.rows.len()))
        .and_then(|row| tray.rows.get(row))
        .copied();
    let Some(click) = input.observe(&mut gesture, target.map(CounterClickTarget::Unit)) else {
        return;
    };
    let Some(unit_id) = target else {
        return;
    };
    let Some(unit) = simulation.unit(unit_id).filter(|unit| {
        unit.is_on_map()
            && policy
                .as_deref()
                .is_none_or(|policy| policy.permits(unit.faction()))
    }) else {
        return;
    };
    let action = click.modifiers.unit_action(UnitSelectionAction::Toggle);
    if let Some(inspector) = inspector.as_deref_mut() {
        if click.click == CounterClick::Double
            && let Some(formation) = formation_for_hq(&simulation, unit_id)
            && context.promote_hq(
                formation,
                &simulation,
                policy.as_deref().copied().unwrap_or_default(),
                &mut selection,
                inspector,
                click.modifiers.control,
            )
        {
            return;
        }
        context.select_physical_unit(
            unit_id,
            &simulation,
            policy.as_deref().copied().unwrap_or_default(),
            &mut selection,
            inspector,
            action,
        );
    } else {
        selection.selected = Some(unit.position());
        if action == UnitSelectionAction::Toggle {
            selection.units.toggle(unit_id, unit.faction());
        } else {
            selection.units.replace(unit_id, unit.faction());
        }
        context.activate_unit_context(
            !selection.units.is_empty(),
            action == UnitSelectionAction::Replace,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn update_stack_tray(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(Entity, &Camera), With<Camera3d>>,
    transform_helper: TransformHelper,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    invalidations: Res<PresentationInvalidations>,
    ui_scale: SelectionUiInput,
    scroll: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    combat_panel: Option<Res<crate::combat::CombatPanelState>>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    micro_cache: Option<Res<crate::units::micro_stacks::MicroStackCache>>,
    mut tray: ResMut<StackTrayState>,
    mut displays: Query<(&mut Text, &mut Node, &mut Visibility), With<StackTray>>,
) {
    let Ok((mut text, mut node, mut visibility)) = displays.single_mut() else {
        return;
    };
    if !tray.floating_enabled {
        hide_stack_tray(&mut tray, &mut visibility);
        return;
    }
    let Some(coordinate) = selection.selected else {
        tray.inspected_group = None;
        hide_stack_tray(&mut tray, &mut visibility);
        return;
    };
    if tray
        .inspected_group
        .is_some_and(|filter| filter.coordinate != coordinate)
    {
        tray.inspected_group = None;
    }
    let group_members = tray
        .inspected_group
        .and_then(|filter| micro_cache.as_deref().map(|cache| cache.members(filter)));
    let occupants = simulation
        .state()
        .occupants_at(coordinate)
        .iter()
        .copied()
        .filter(|id| {
            simulation.unit(*id).is_some_and(|unit| {
                unit.is_on_map()
                    && policy
                        .as_deref()
                        .is_none_or(|policy| policy.permits(unit.faction()))
            })
        })
        .filter(|id| {
            group_members
                .as_ref()
                .is_none_or(|members| members.binary_search(id).is_ok())
        })
        .collect::<Vec<_>>();
    if occupants.is_empty() {
        hide_stack_tray(&mut tray, &mut visibility);
        return;
    }
    let Some((window, (camera_entity, camera))) = windows.single().ok().zip(cameras.single().ok())
    else {
        hide_stack_tray(&mut tray, &mut visibility);
        return;
    };
    let Ok(camera_transform) = transform_helper.compute_global_transform(camera_entity) else {
        hide_stack_tray(&mut tray, &mut visibility);
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.scale());
    let Some(mut rect) =
        current_stack_tray_rect(camera, &camera_transform, ui, &selection, &simulation)
    else {
        hide_stack_tray(&mut tray, &mut visibility);
        return;
    };
    let visible = stack_tray_visible_rows(occupants.len(), ui.logical_size().y);
    rect.max.y = rect.min.y + stack_tray_height(visible);
    let left = rect.min.x;
    let top = rect.min.y;
    let height = rect.max.y - rect.min.y;
    if tray.readiness_coordinate != Some(coordinate) {
        tray.scroll_offset = 0;
    }
    if ui
        .cursor_to_ui(window.cursor_position())
        .is_some_and(|point| rect.contains(point))
        && !combat_panel
            .as_deref()
            .is_some_and(|panel| panel.contains_pointer(window.cursor_position(), ui))
        && let Some(scroll) = scroll.as_deref()
    {
        if scroll.delta.y < 0.0 {
            tray.scroll_offset = tray.scroll_offset.saturating_add(1);
        } else if scroll.delta.y > 0.0 {
            tray.scroll_offset = tray.scroll_offset.saturating_sub(1);
        }
    }
    let page = stack_tray_page(occupants.len(), visible, tray.scroll_offset);
    tray.scroll_offset = page.start;
    let rows = occupants
        .iter()
        .rev()
        .skip(page.start)
        .take(page.len())
        .copied()
        .collect::<Vec<_>>();
    let hqs = occupants
        .iter()
        .filter(|id| {
            simulation
                .unit(**id)
                .is_some_and(|unit| unit.role() == UnitRole::Headquarters)
        })
        .count();
    let mut output = format!(
        "{}  {} units | {} BN | {hqs} HQ\n",
        if tray.inspected_group.is_some() {
            "GROUP"
        } else {
            "STACK"
        },
        occupants.len(),
        occupants.len() - hqs
    );
    for unit_id in &rows {
        let Some(unit) = simulation.unit(*unit_id) else {
            continue;
        };
        let selected = if selection.units.contains(*unit_id) {
            ">"
        } else {
            " "
        };
        output.push_str(&format!(
            "{selected} {}  {} | {}\n",
            stack_tray_symbol(unit, simulation.state()),
            crate::units::bounded_unit_label(unit.technical_label(), 12),
            crate::units::unit_activity(unit, simulation.state()),
        ));
    }
    let readiness_ids = occupants.to_vec();
    let readiness_changed =
        stack_readiness_needs_refresh(&tray, coordinate, &readiness_ids, &invalidations);
    if readiness_changed {
        let readiness = derive_readiness(simulation.state(), occupants.iter().copied());
        tray.readiness = if readiness.combat_unit_count == 0 {
            "Headquarters stack\nNo manoeuvre Battalions".to_owned()
        } else {
            format!(
                "STR {}% | ORG {}% | {} INF\nEngaged {} | Moving {} | Routed {}",
                readiness.personnel_strength_bps / 100,
                readiness.organisation_bps / 100,
                readiness.combat_unit_count,
                readiness.engaged_count,
                readiness.moving_count,
                readiness.routed_count
            )
        };
        tray.readiness_coordinate = Some(coordinate);
        tray.readiness_ids = readiness_ids;
    }
    output.push_str(&tray.readiness);
    output.push('\n');
    if page.len() < occupants.len() {
        output.push_str(&format!(
            "Rows {}-{} / {} | wheel: more",
            page.start + 1,
            page.end,
            occupants.len()
        ));
    } else {
        output.push_str("Click row | map clicks cycle");
    }
    if text.as_str() != output {
        **text = output;
    }
    node.left = px(left);
    node.top = px(top);
    node.height = px(height);
    node.width = px(rect.max.x - rect.min.x);
    tray.rect = Some(rect);
    tray.rows = rows;
    *visibility = Visibility::Visible;
}

fn stack_tray_symbol(unit: &Unit, state: &ech_sim::GameState) -> &'static str {
    match unit.role() {
        UnitRole::Battalion => unit
            .battalion_definition()
            .map_or("BN", |profile| profile.short_label),
        UnitRole::Headquarters => match state
            .oob()
            .hq_formation_for_unit(unit.id())
            .map(|formation| formation.kind())
        {
            Some(FormationKind::Regiment) => "HQ III",
            Some(FormationKind::Division) => "HQ XX",
            Some(FormationKind::Brigade) => "HQ X",
            Some(FormationKind::ArmyCorps) => "HQ XXX",
            Some(FormationKind::Army) => "HQ XXXX",
            _ => "HQ",
        },
    }
}

// A right-click in Redeploy always addresses terrain. A neighbouring HQ
// can overhang that hex even at its centre. Keep clicks on the counter and
// Ctrl-right assignments tied to the actual counter identity.
fn transport_target(
    tool: Option<&crate::toolbar::ActiveMapTool>,
    mouse: Option<&ButtonInput<MouseButton>>,
    keys: Option<&ButtonInput<KeyCode>>,
) -> bool {
    tool == Some(&crate::toolbar::ActiveMapTool::Redeploy)
        && mouse.is_some_and(|mouse| direct_order_pointer(mouse, keys))
}

#[allow(clippy::too_many_arguments)]
fn update_hovered_hex(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    stack_tray: Option<Res<StackTrayState>>,
    combat_capture: Option<Res<crate::combat::CombatPointerCapture>>,
    command_cards: Option<Res<crate::command_cards::CorpsCommandCardPointerCapture>>,
    toolbar_capture: Option<Res<crate::toolbar::ToolbarPointerCapture>>,
    ui_scale: SelectionUiInput,
    simulation: Res<SimulationResource>,
    counter_hover: Option<Res<crate::units::micro_stacks::MicroCounterHover>>,
    access: Option<Res<crate::counter_access::CounterAccess>>,
    map_tool: Option<Res<crate::toolbar::ActiveMapTool>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut selection: ResMut<MapSelection>,
) {
    // Counter faces own their occupied hex even when screen-space artwork
    // extends beyond that hex or captures terrain picking underneath it.
    if !terrain_drafting(map_tool.as_deref())
        && !transport_target(map_tool.as_deref(), mouse.as_deref(), keys.as_deref())
        && let Some(coordinate) = access
            .as_deref()
            .and_then(crate::counter_access::CounterAccess::hovered_coordinate)
            .or_else(|| {
                counter_hover
                    .as_deref()
                    .and_then(|hover| hover.target.map(|target| target.coordinate))
            })
    {
        selection.hovered = Some(coordinate);
        return;
    }
    let hovered = (!ui_scale.captured())
        .then(|| windows.single().ok().zip(cameras.single().ok()))
        .flatten()
        .and_then(|(window, (camera, camera_transform))| {
            let cursor = window.cursor_position()?;
            if combat_capture
                .as_deref()
                .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
            {
                return None;
            }
            if toolbar_capture
                .as_deref()
                .is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
            {
                return None;
            }
            if cursor_over_ui(
                Some(cursor),
                &panel,
                stack_tray.as_deref(),
                command_cards.as_deref(),
                crate::ui_theme::UiScaleContext::from_window(window, ui_scale.scale()),
                ui_scale.hud.as_deref(),
            ) {
                return None;
            }
            let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
            pick_visible_micro_hex(ray.origin, *ray.direction, &simulation)
        });
    if selection.hovered != hovered {
        selection.hovered = hovered;
    }
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct ShortDragInput<'w, 's> {
    combat: Option<Res<'w, crate::combat::CombatPanelState>>,
    tool: Option<Res<'w, crate::toolbar::ActiveMapTool>>,
    access: Option<Res<'w, crate::counter_access::CounterAccess>>,
    faces: Option<Res<'w, CounterOverlapState>>,
    surfaces: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static UiGlobalTransform,
            Option<&'static bevy::ui::CalculatedClip>,
            &'static Node,
            &'static InheritedVisibility,
            &'static Visibility,
        ),
        (
            Or<(
                With<crate::ui_theme::UiPointerSurface>,
                With<crate::units::CounterLabelObstacle>,
            )>,
            Without<SelectionBox>,
        ),
    >,
}

impl ShortDragInput<'_, '_> {
    fn blocked(&self, point: Vec2, window: &Window, ui: crate::ui_theme::UiScaleContext) -> bool {
        self.tool
            .as_deref()
            .is_some_and(|tool| *tool != crate::toolbar::ActiveMapTool::None)
            || self
                .combat
                .as_deref()
                .is_some_and(|panel| panel.contains_pointer(Some(point), ui))
            || self
                .access
                .as_deref()
                .is_some_and(|panel| panel.blocks_map_pointer())
            || ui.screen_to_ui(point).is_none_or(|p| {
                self.faces
                    .as_deref()
                    .is_some_and(|faces| faces.published().any(|(_, rect)| rect.contains(p)))
            })
            || self
                .surfaces
                .iter()
                .any(|(computed, transform, clip, node, inherited, visible)| {
                    node.display != Display::None
                        && inherited.get()
                        && *visible != Visibility::Hidden
                        && crate::ui_theme::ui_node_contains_point(
                            computed,
                            transform,
                            clip,
                            point * window.scale_factor(),
                        )
                })
    }
}

#[allow(clippy::too_many_arguments)]
fn update_drag_selection_box(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    stack_tray: Option<Res<StackTrayState>>,
    combat_capture: Option<Res<crate::combat::CombatPointerCapture>>,
    command_cards: Option<Res<crate::command_cards::CorpsCommandCardPointerCapture>>,
    front_line_capture: Option<Res<crate::frontline::FrontLinePointerCapture>>,
    front_line_tool: Option<Res<crate::frontline::FrontLineToolState>>,
    toolbar_capture: Option<Res<crate::toolbar::ToolbarPointerCapture>>,
    ui_scale: SelectionUiInput,
    short: ShortDragInput,
    mut drag: ResMut<DragSelection>,
    mut boxes: Query<(&mut Node, &mut Visibility), With<SelectionBox>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.cursor_position();
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.scale());
    let over_ui = ui_scale.captured()
        || combat_capture
            .as_deref()
            .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
        || command_cards
            .as_deref()
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer)
        || front_line_capture
            .as_deref()
            .is_some_and(|capture| capture.blocks_map_pointer())
        || front_line_tool
            .as_deref()
            .is_some_and(crate::frontline::FrontLineToolState::blocks_map_orders)
        || toolbar_capture
            .as_deref()
            .is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
        || cursor_over_ui(
            cursor,
            &panel,
            stack_tray.as_deref(),
            command_cards.as_deref(),
            ui,
            ui_scale.hud.as_deref(),
        );
    if mouse.just_pressed(MouseButton::Left) && !over_ui {
        drag.start = if let Some(origin) = ui_scale
            .rapid
            .as_deref()
            .and_then(|frame| frame.drag_origin)
        {
            (drag.start.is_none()
                && !short.blocked(origin, window, ui)
                && !cursor_over_ui(
                    Some(origin),
                    &panel,
                    stack_tray.as_deref(),
                    command_cards.as_deref(),
                    ui,
                    ui_scale.hud.as_deref(),
                )
                && cursor.is_some_and(|end| !short.blocked(end, window, ui)))
            .then_some(origin)
        } else {
            cursor
        };
        drag.current = cursor;
    }
    if (mouse.pressed(MouseButton::Left) || mouse.just_released(MouseButton::Left))
        && drag.start.is_some()
    {
        drag.current = cursor;
    }

    if let Ok((mut node, mut visibility)) = boxes.single_mut() {
        if mouse.just_released(MouseButton::Left) {
            *visibility = Visibility::Hidden;
            return;
        }
        if let (Some(start), Some(current)) = (drag.start, drag.current)
            && scaled_pointer_release(start, current, ui) == PointerRelease::Box
        {
            let min = start.min(current);
            let max = start.max(current);
            let min = ui.screen_to_ui(min).unwrap_or(min);
            let max = ui.screen_to_ui(max).unwrap_or(max);
            node.left = px(min.x);
            node.top = px(min.y);
            node.width = px(max.x - min.x);
            node.height = px(max.y - min.y);
            *visibility = Visibility::Visible;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_pointer_selection(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    front_line_capture: Option<Res<crate::frontline::FrontLinePointerCapture>>,
    ui_scale: SelectionUiInput,
    simulation: Res<SimulationResource>,
    policy: Option<Res<CombatVisibilityPolicy>>,
    mut selection: ResMut<MapSelection>,
    mut drag: ResMut<DragSelection>,
    mut order_feedback: ResMut<ContextualOrderFeedback>,
    mut inspector: Option<ResMut<crate::operational_ui::InspectorState>>,
    mut context: SelectionContext,
    time: Option<Res<Time>>,
    mut clicks: Local<CounterClickTracker>,
    mut captured: Local<CapturedSelection>,
) {
    if ui_scale.captured()
        || ui_scale.rapid.as_deref().is_some_and(|frame| {
            frame.cancel_drag || (frame.drag_origin.is_some() && drag.start.is_none())
        })
        || ui_scale
            .motion
            .as_deref()
            .is_some_and(|motion| motion.moving)
        || !windows.single().is_ok_and(|window| window.focused)
        || selection_cancel_key(&keyboard)
        || keyboard.pressed(KeyCode::AltLeft)
        || keyboard.pressed(KeyCode::AltRight)
        || keyboard.any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight])
        || mouse.pressed(MouseButton::Middle)
        || mouse.pressed(MouseButton::Right)
        || ui_scale
            .scroll
            .as_deref()
            .is_some_and(|scroll| scroll.delta != Vec2::ZERO)
        || front_line_capture
            .as_deref()
            .is_some_and(|capture| capture.blocks_map_pointer())
    {
        drag.start = None;
        drag.current = None;
        clicks.cancel();
        return;
    }

    let modifiers = SelectionModifiers::from_keys(Some(&keyboard));
    let policy = policy.as_deref().copied().unwrap_or_default();
    if mouse.just_pressed(MouseButton::Left) {
        *captured = CapturedSelection {
            modifiers,
            exceeded_drag_threshold: false,
        };
    }
    captured.modifiers.control |= modifiers.control;
    captured.modifiers.shift |= modifiers.shift;
    if let (Some(start), Some(current)) = (drag.start, drag.current) {
        let scale = ui_scale.scale().max(f32::EPSILON);
        captured.exceeded_drag_threshold |= start.distance(current) / scale > DRAG_THRESHOLD;
    }
    if !mouse.just_released(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.cursor_position();
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.scale());
    let (Some(start), Some(end)) = (drag.start.take(), drag.current.take().or(cursor)) else {
        return;
    };
    let modifiers = captured.modifiers;
    let toggled = modifiers.control || modifiers.shift;
    match scaled_pointer_release(start, end, ui) {
        PointerRelease::Click => {
            order_feedback.clear();
            if captured.exceeded_drag_threshold {
                clicks.cancel();
                return;
            }
            let clicked = click_occupant(&selection, &simulation, toggled, policy);
            if clicked.is_none() {
                clicks.cancel();
            }
            let gesture = clicked.map(|id| {
                clicks.complete(
                    CounterClickTarget::Unit(id),
                    time.as_deref().map_or(0.0, Time::elapsed_secs_f64),
                    modifiers,
                )
            });
            let formation = clicked.and_then(|id| formation_for_hq(&simulation, id));
            if gesture == Some(CounterClick::Double)
                && let Some(formation) = formation
                && let Some(inspector) = inspector.as_deref_mut()
                && context.promote_hq(
                    formation,
                    &simulation,
                    policy,
                    &mut selection,
                    inspector,
                    modifiers.control,
                )
            {
                return;
            }
            if let Some(id) = clicked
                && let Some(inspector) = inspector.as_deref_mut()
            {
                context.select_physical_unit(
                    id,
                    &simulation,
                    policy,
                    &mut selection,
                    inspector,
                    modifiers.unit_action(UnitSelectionAction::Toggle),
                );
            } else {
                apply_click(&mut selection, &simulation, toggled, policy);
                if let Some(inspector) = inspector.as_deref_mut() {
                    inspector.focus_unit();
                }
                context.activate_unit_context(!selection.units.is_empty(), !toggled);
            }
        }
        PointerRelease::Box => {
            clicks.cancel();
            order_feedback.clear();
            let rect = Rect::from_corners(start, end);
            let mut ids = if let Some(regions) = ui_scale.regions.as_deref()
                && ui_scale.overview.as_deref().is_some_and(|overview| {
                    overview.level == crate::overview::RepresentationLevel::Tactical
                }) {
                // Use the same visible, offset counter faces as pointer hits.
                let Some(min) = ui.screen_to_ui(rect.min) else {
                    return;
                };
                let Some(max) = ui.screen_to_ui(rect.max) else {
                    return;
                };
                let bounds = Rect::from_corners(min, max);
                regions
                    .visible_units()
                    .filter_map(|(id, face)| bounds.contains(face.center()).then_some(id))
                    .collect::<Vec<_>>()
            } else {
                // At aggregate zoom only the physical occupants inside the
                // rectangle are selected. Never expand an entire remote command.
                let Ok((camera, camera_transform)) = cameras.single() else {
                    return;
                };
                simulation
                    .state()
                    .units()
                    .filter(|unit| unit.is_on_map() && policy.permits(unit.faction()))
                    .filter_map(|unit| {
                        let position = unit_world_position(unit, simulation.state())?;
                        let projected =
                            camera.world_to_viewport(camera_transform, position).ok()?;
                        rect.contains(projected).then_some(unit.id())
                    })
                    .collect()
            };
            if toggled
                && let Some(owner) = context
                    .formations
                    .as_deref()
                    .and_then(|commands| commands.selected())
                    .and_then(|id| simulation.state().oob().formation(id))
            {
                ids.retain(|&id| {
                    simulation
                        .unit(id)
                        .is_some_and(|u| u.faction() == owner.faction())
                });
            }
            apply_box(&mut selection, &simulation, &ids, modifiers, policy);
            if let Some(inspector) = inspector.as_deref_mut() {
                context.finish_physical_selection(&mut selection, inspector, toggled);
            } else {
                context.activate_unit_context(!selection.units.is_empty(), !toggled);
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ContextualOrderResolution {
    command: Option<GameCommand>,
    feedback: String,
}

/// Snapshot operational membership on the completed gesture. A multi-command
/// selection can include an HQ as well as the tree that owns it.
pub(crate) fn player_order_recipients(
    state: &ech_sim::GameState,
    formations: impl IntoIterator<Item = FormationId>,
    physical: impl IntoIterator<Item = UnitId>,
) -> Vec<UnitId> {
    let mut ids: Vec<_> = formations
        .into_iter()
        .flat_map(|id| state.player_order_units(id))
        .chain(physical)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn contextual_order_resolution(
    selection: &MapSelection,
    target: MicroHexCoord,
    append: bool,
) -> ContextualOrderResolution {
    if selection.units.is_empty() {
        return ContextualOrderResolution {
            command: None,
            feedback: "Select a unit before issuing a direct map order.".to_owned(),
        };
    }
    ContextualOrderResolution {
        command: Some(GameCommand::PlayerOrder {
            unit_ids: selection.units.iter().collect(),
            target,
            append,
        }),
        feedback: format!("Manual order queued for ({}, {}).", target.q(), target.r()),
    }
}

fn movement_order_resolution(
    selection: &MapSelection,
    target: MicroHexCoord,
    append: bool,
    label: &str,
) -> ContextualOrderResolution {
    let command = GameCommand::PlayerMove {
        unit_ids: selection.units.iter().collect(),
        target,
        append,
    };
    ContextualOrderResolution {
        command: Some(command),
        feedback: format!(
            "{label} queued for target ({}, {}).",
            target.q(),
            target.r()
        ),
    }
}

fn attack_order_resolution(
    selection: &MapSelection,
    simulation: &SimulationResource,
    target: MicroHexCoord,
    label: &str,
) -> ContextualOrderResolution {
    let ids = selection.units.iter().collect::<Vec<_>>();
    let eligibility = simulation.state().attack_eligibilities(&ids, target);
    if eligibility.iter().any(|(_, result)| result.is_ok()) {
        return ContextualOrderResolution {
            command: Some(GameCommand::PlayerAttack {
                attacker_ids: ids,
                target,
            }),
            feedback: format!(
                "{label} queued for target ({}, {}).",
                target.q(),
                target.r()
            ),
        };
    }
    let headquarters_only = ids.iter().all(|unit_id| {
        simulation
            .unit(*unit_id)
            .is_some_and(|unit| unit.role() == UnitRole::Headquarters)
    });
    ContextualOrderResolution {
        command: None,
        feedback: if headquarters_only {
            "Headquarters may move, but cannot initiate combat against a hostile stack.".to_owned()
        } else if let Some((id, Err(reason))) = eligibility.first() {
            format!(
                "Attack unavailable for unit {id}. {}",
                crate::operational_ui::attack_rejection_text(*reason)
            )
        } else {
            "Select a combat unit to attack.".to_owned()
        },
    }
}

#[derive(SystemParam)]
struct FormationMoveRouting<'w> {
    selection: Option<Res<'w, crate::operational_ui::FormationSelection>>,
    inspector: Option<Res<'w, crate::operational_ui::InspectorState>>,
    direct: Option<ResMut<'w, DirectFormationMove>>,
}

#[derive(Clone)]
struct PendingFormationMove {
    click: FormationMoveClick,
    redeploy: bool,
    revision: u64,
    cursor: Vec2,
}

fn submit_formation_move(
    request: PendingFormationMove,
    routing: &mut FormationMoveRouting,
    simulation: Option<&SimulationResource>,
    queue: &mut CommandQueue,
) {
    let click = request.click;
    if request.redeploy {
        if let Some(sim) = simulation {
            queue.push(GameCommand::Redeploy {
                unit_ids: player_order_recipients(sim.state(), click.formations, []),
                target: click.destination,
                append: click.append,
            });
        }
    } else if let Some(direct) = routing.direct.as_deref_mut() {
        direct.0 = Some(click);
    }
}

/// Let a right-button map order pass through a decorative counter face.
/// Ctrl-right retains the dedicated assignment gesture.
pub(crate) fn direct_order_pointer(
    mouse: &ButtonInput<MouseButton>,
    keys: Option<&ButtonInput<KeyCode>>,
) -> bool {
    (mouse.pressed(MouseButton::Right) || mouse.just_released(MouseButton::Right))
        && !SelectionModifiers::from_keys(keys).control
}

#[allow(clippy::too_many_arguments)]
fn queue_movement_commands(
    (mouse, keyboard): (Res<ButtonInput<MouseButton>>, Res<ButtonInput<KeyCode>>),
    windows: Query<&Window, With<PrimaryWindow>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    stack_tray: Option<Res<StackTrayState>>,
    combat_capture: Option<Res<crate::combat::CombatPointerCapture>>,
    command_cards: Option<Res<crate::command_cards::CorpsCommandCardPointerCapture>>,
    front_line_tool: Option<Res<crate::frontline::FrontLineToolState>>,
    toolbar_capture: Option<Res<crate::toolbar::ToolbarPointerCapture>>,
    order_mode: Option<Res<crate::toolbar::ActiveMapTool>>,
    ui_scale: SelectionUiInput,
    selection: Res<MapSelection>,
    simulation: Option<Res<SimulationResource>>,
    mut queue: ResMut<CommandQueue>,
    mut feedback: ResMut<ContextualOrderFeedback>,
    mut formations: FormationMoveRouting,
    mut pending: Local<Option<PendingFormationMove>>,
) {
    let hierarchy_gesture = mouse.just_pressed(MouseButton::Right)
        && (keyboard.pressed(KeyCode::ControlLeft) || keyboard.pressed(KeyCode::ControlRight));
    let blocked = ui_scale.captured()
        || combat_capture
            .as_deref()
            .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
        || command_cards
            .as_deref()
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer)
        || toolbar_capture
            .as_deref()
            .is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
        || front_line_tool
            .as_deref()
            .is_some_and(|tool| tool.blocks_map_orders())
        || windows.single().ok().is_some_and(|window| {
            !window.focused
                || cursor_over_ui(
                    window.cursor_position(),
                    &panel,
                    stack_tray.as_deref(),
                    command_cards.as_deref(),
                    crate::ui_theme::UiScaleContext::from_window(window, ui_scale.scale()),
                    ui_scale.hud.as_deref(),
                )
        });
    let mode = order_mode.as_deref().copied().unwrap_or_default();
    let modifiers = SelectionModifiers::from_keys(Some(&keyboard));
    let formation_context = selection.units.is_empty()
        && formations
            .selection
            .as_deref()
            .is_some_and(|ids| !ids.is_empty())
        && formations.inspector.as_deref().is_some_and(|inspector| {
            inspector.focus() == crate::operational_ui::InspectorFocus::Formation
        });
    if pending.is_some() || (formation_context && mouse.just_pressed(MouseButton::Right)) {
        let candidate = (|| {
            if blocked
                || modifiers.control
                || selection_cancel_key(&keyboard)
                || keyboard.any_pressed([
                    KeyCode::AltLeft,
                    KeyCode::AltRight,
                    KeyCode::SuperLeft,
                    KeyCode::SuperRight,
                ])
                || mouse.any_pressed([MouseButton::Left, MouseButton::Middle])
                || ui_scale
                    .motion
                    .as_deref()
                    .is_some_and(|motion| motion.moving)
                || ui_scale
                    .scroll
                    .as_deref()
                    .is_some_and(|scroll| scroll.delta != Vec2::ZERO)
            {
                return None;
            }
            let selected = formations.selection.as_deref()?;
            let redeploy = mode == crate::toolbar::ActiveMapTool::Redeploy;
            let formations = direct_march_sources(
                &selection,
                selected,
                formations.inspector.as_deref()?,
                order_mode.as_deref().filter(|_| !redeploy),
                simulation.as_deref()?,
            )?;
            let cursor = windows.single().ok()?.cursor_position()?;
            Some(PendingFormationMove {
                redeploy,
                click: FormationMoveClick {
                    formations,
                    destination: selection.hovered?,
                    append: modifiers.shift,
                },
                revision: selected.revision(),
                cursor,
            })
        })();
        if mouse.just_pressed(MouseButton::Right) {
            // A complete click can arrive in a single rendered frame. It is
            // still subject to the same focus, tool and recipient checks.
            if mouse.just_released(MouseButton::Right)
                && let Some(end) = candidate
            {
                *pending = None;
                submit_formation_move(end, &mut formations, simulation.as_deref(), &mut queue);
                return;
            }
            *pending = candidate;
            if pending.is_none() && !blocked && !hierarchy_gesture {
                match mode {
                    crate::toolbar::ActiveMapTool::None
                    | crate::toolbar::ActiveMapTool::Redeploy => {
                        feedback.set(
                            "Select eligible whole formations and right-click a loaded map cell.",
                        );
                    }
                    crate::toolbar::ActiveMapTool::Attack | crate::toolbar::ActiveMapTool::Move => {
                        feedback.set("Whole formation orders use the contextual map tool. Close the active Move or Attack tool, then right-click the target.");
                    }
                    _ => {}
                }
            }
            return;
        }
        let Some(press) = pending.take() else {
            return;
        };
        if let Some(end) = candidate
            && end.click == press.click
            && end.redeploy == press.redeploy
            && end.revision == press.revision
            && end.cursor.distance(press.cursor) <= DRAG_THRESHOLD * ui_scale.scale()
        {
            if mouse.just_released(MouseButton::Right) {
                submit_formation_move(press, &mut formations, simulation.as_deref(), &mut queue);
            } else if mouse.pressed(MouseButton::Right) {
                *pending = Some(press);
            }
        }
        return;
    }
    if mouse.just_pressed(MouseButton::Right) {
        if hierarchy_gesture
            || selection_cancel_key(&keyboard)
            || keyboard.any_pressed([
                KeyCode::AltLeft,
                KeyCode::AltRight,
                KeyCode::SuperLeft,
                KeyCode::SuperRight,
            ])
            || mouse.any_pressed([MouseButton::Left, MouseButton::Middle])
            || ui_scale
                .motion
                .as_deref()
                .is_some_and(|motion| motion.moving)
            || ui_scale
                .scroll
                .as_deref()
                .is_some_and(|scroll| scroll.delta != Vec2::ZERO)
        {
            return;
        }
        // With only gun Battalions selected, an active battle is a fire
        // target. A failed request never falls through to a ground attack.
        // Marker geometry is above the world counters and reports its own ID.
        if mode == crate::toolbar::ActiveMapTool::None
            && !selection.units.is_empty()
            && !formations
                .selection
                .as_deref()
                .is_some_and(|ids| selection.explicit_mixed(ids))
            && let Some(sim) = simulation.as_deref()
            && selection
                .units
                .iter()
                .all(|gun| sim.state().artillery_status(gun).is_some())
        {
            let marker = combat_capture
                .as_deref()
                .and_then(crate::combat::CombatPointerCapture::marker_under_pointer);
            let terrain = (!blocked).then_some(selection.hovered).flatten();
            if let Some(combat_id) =
                marker.or_else(|| terrain.and_then(|hex| sim.state().active_combat_at(hex)))
            {
                for unit_id in selection.units.iter() {
                    queue.push(GameCommand::AssignArtillery { unit_id, combat_id });
                }
                feedback.set(format!(
                    "Requested indirect support for battle {combat_id}."
                ));
                return;
            }
            if let Some(hex) = terrain
                && let Some(side) = selection.units.faction()
            {
                if sim.state().control_at(hex)
                    == Some(ech_sim::TerritorialControl::Controlled(side))
                {
                    let order = movement_order_resolution(
                        &selection,
                        hex,
                        modifiers.shift,
                        "Artillery move",
                    );
                    feedback.set(order.feedback);
                    if let Some(command) = order.command {
                        queue.push(command);
                    }
                } else {
                    feedback.set("Select an active battle for indirect fire. Use Attack for adjacent direct combat.");
                }
            }
            return;
        }
        if !blocked && let Some(destination) = selection.hovered {
            if selection.units.is_empty() {
                feedback.set("Select a unit or whole formation before issuing a direct map order.");
                return;
            }
            let append = modifiers.shift;
            match mode {
                crate::toolbar::ActiveMapTool::ObjectivePick
                | crate::toolbar::ActiveMapTool::OffensiveDraw
                | crate::toolbar::ActiveMapTool::OffensiveEdit
                | crate::toolbar::ActiveMapTool::FallbackDraw
                | crate::toolbar::ActiveMapTool::FrontLineDraw
                | crate::toolbar::ActiveMapTool::FrontLineEdit => {}
                crate::toolbar::ActiveMapTool::None => {
                    if let Some(ids) = formations
                        .selection
                        .as_deref()
                        .filter(|ids| selection.explicit_mixed(ids))
                        && let Some(sim) = simulation.as_deref()
                    {
                        let unit_ids = player_order_recipients(
                            sim.state(),
                            ids.iter(),
                            selection.units.iter(),
                        );
                        feedback.set(format!("Manual order queued for {} units.", unit_ids.len()));
                        queue.push(GameCommand::PlayerOrder {
                            unit_ids,
                            target: destination,
                            append,
                        });
                        return;
                    }
                    let resolution = contextual_order_resolution(&selection, destination, append);
                    feedback.set(resolution.feedback);
                    if let Some(command) = resolution.command {
                        queue.push(command);
                    }
                }
                crate::toolbar::ActiveMapTool::Redeploy => {
                    let Some(sim) = simulation.as_deref() else {
                        return;
                    };
                    let ids = formations
                        .selection
                        .as_deref()
                        .filter(|ids| selection.explicit_mixed(ids))
                        .into_iter()
                        .flat_map(|ids| ids.iter());
                    let unit_ids =
                        player_order_recipients(sim.state(), ids, selection.units.iter());
                    queue.push(GameCommand::Redeploy {
                        unit_ids,
                        target: destination,
                        append,
                    });
                }
                crate::toolbar::ActiveMapTool::Move => {
                    let resolution =
                        movement_order_resolution(&selection, destination, append, "Manual move");
                    feedback.set(resolution.feedback);
                    if let Some(command) = resolution.command {
                        queue.push(command);
                    }
                }
                crate::toolbar::ActiveMapTool::Attack => {
                    let Some(simulation) = simulation.as_deref() else {
                        return;
                    };
                    let resolution = attack_order_resolution(
                        &selection,
                        simulation,
                        destination,
                        "Manual attack",
                    );
                    feedback.set(resolution.feedback);
                    if let Some(command) = resolution.command {
                        queue.push(command);
                    }
                }
            }
        }
    }
    if keyboard.just_pressed(KeyCode::KeyH)
        && matches!(
            mode,
            crate::toolbar::ActiveMapTool::None
                | crate::toolbar::ActiveMapTool::Move
                | crate::toolbar::ActiveMapTool::Redeploy
                | crate::toolbar::ActiveMapTool::Attack
        )
        && !ui_scale
            .capture
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
        && !front_line_tool
            .as_deref()
            .is_some_and(|tool| tool.blocks_map_orders())
    {
        if let (Some(sim), Some(ids)) = (simulation.as_deref(), formations.selection.as_deref())
            && (formation_context || selection.explicit_mixed(ids))
            && crate::toolbar::halt_manual_group(sim, &selection, ids, &mut queue)
        {
            feedback.set("Halt queued for selected manual orders.");
            return;
        }
        if selection.units.is_empty() {
            feedback.set("Select a unit to halt.");
            return;
        }
        for unit_id in selection.units.iter() {
            queue.push(GameCommand::ClearMovementPlan { unit_id });
        }
        feedback.set("Halt queued for the selected units.");
    }
}

fn update_selection_readout(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut readouts: Query<&mut Text, With<SelectionReadout>>,
    imported: Option<Res<crate::session::ImportedTerrain>>,
    overview: Option<Res<crate::overview::Overview>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    mut was_visible: Local<bool>,
) {
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::TerrainDiagnostics))
    {
        *was_visible = false;
        return;
    }
    if *was_visible
        && !selection.is_changed()
        && !overview.as_ref().is_some_and(|v| v.is_changed())
        && !simulation.is_changed()
    {
        return;
    }
    *was_visible = true;
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    let elevation = selection
        .selected
        .and_then(|selected| simulation.tile(selected))
        .map(|tile| elevation_to_world_height(tile.elevation()));
    **text = selection_readout(selection.selected, elevation);
    if let Some(data) = imported.as_deref().and_then(|i| i.0.as_ref()) {
        **text = selection.selected.and_then(|c| data.cells.get(&c).map(|cell| (c, cell)))
            .map_or_else(|| "Select a hex to inspect terrain.\nNorth is up at initial rotation.\nMicrohexes remain authoritative.".to_owned(), |(coord, cell)| {
                let children = &data.macros[&cell.macro_id];
                let mean = children.iter().map(|c| data.cells[c].mean_elevation_m()).sum::<f64>() / children.len() as f64;
                let owned = children.iter().filter(|&&c| simulation.state().control_at(c) == Some(ech_sim::TerritorialControl::Controlled(ech_sim::FactionId::SideA))).count();
                let details = if let Some(hybrid) = &cell.hybrid {
                    let f = &hybrid.cover_fractions;
                    let natural = ["Open", "Forest", "Wetland", "Bare / rocky"][usize::from(hybrid.natural_cover_id)];
                    let built_label = if data.metadata["candidate"]["scenario_version"] == 3 { "Built proxy" } else { "Built" };
                    format!("{:.1} m (range {:.0}..{:.0})\n{} | {:?} rules\nForest {:.0}% | Crop {:.0}%\n{built_label} {:.0}% | Water {:.0}%\nRelief {:.0} m{}", hybrid.elev_mean_m, hybrid.elev_min_m, hybrid.elev_max_m, natural, cell.terrain(), f[2]*100.0, f[1]*100.0, f[0]*100.0, f[5]*100.0, hybrid.relief_m, if hybrid.settlement_boundary_uncertain { " | crop uncertain" } else { "" })
                } else {
                    format!("{} m | relief {} m\n{:?} rules", cell.mean_m, cell.relief_m, cell.terrain())
                };
                let parent = data.macro_details.get(&cell.macro_id).map_or_else(
                    || format!("Macro {} | {} children", cell.macro_id, children.len()),
                    |m| format!("Macro ({},{}) | {}/217 {}", m.lattice_a, m.lattice_b, children.len(), if m.complete { "complete" } else { "partial" }),
                );
                let candidate = candidate_readout(data, cell.global_id);
                format!("Hex {} | ({},{})\n{}\n{}\n{}\nMean {:.0} m | South {}/{}{}", cell.global_id, coord.q(), coord.r(), cell.terrain_label(), details, parent, mean, owned, children.len(), candidate)
            });
    }
}

fn candidate_readout(data: &ech_core::imported_map::ImportedMap, global_id: u32) -> String {
    let Some(candidate) = &data.candidate_data else {
        return String::new();
    };
    let Some(cell) = candidate.cells.get(&global_id) else {
        return String::new();
    };
    let place = cell
        .label_settlement_id
        .and_then(|id| candidate.settlements.get(&id));
    let mut label = v3_urban_readout(data, global_id);
    label.push_str(&place.map_or_else(String::new, |p| {
        // Keep long source names bounded in the existing compact inspector.
        let short: String = p.name.chars().take(30).collect();
        format!(
            "\n{}{} | {} named places",
            short,
            if p.name.chars().count() > 30 {
                "…"
            } else {
                ""
            },
            cell.settlement_ids.len()
        )
    }));
    if let Some(places) = &candidate.places {
        if let Some(city) = places.city_for_cell(global_id) {
            label.push_str(&format!("\nUrban area: {} (approx.)", city.name));
        }
        if let Some(lake) = places.lake_for_cell(global_id) {
            label.push_str(&format!(
                "\nLake portion: {} ({:.0}%)",
                lake.name,
                lake.member_cell_fractions
                    .get(&global_id)
                    .copied()
                    .unwrap_or(0.0)
                    * 100.0
            ));
        }
    }
    if cell.population_valid_fraction == 0.0 {
        format!("{label}\n2020 population unavailable\nPopulation coverage: 0.0%")
    } else {
        format!(
            "{label}\n2020 allocated residents: {}\nUnscaled | coverage: {:.1}%",
            cell.population_rounded,
            cell.population_valid_fraction * 100.0
        )
    }
}

fn v3_urban_readout(data: &ech_core::imported_map::ImportedMap, global_id: u32) -> String {
    let Some(observation) = data
        .candidate_data
        .as_ref()
        .and_then(|d| d.urban_observations.get(&global_id))
    else {
        return String::new();
    };
    let policy = &data.metadata["candidate"]["urban_policy"];
    let (Some(town), Some(city), Some(component)) = (
        policy["town_threshold"].as_f64(),
        policy["city_threshold"].as_f64(),
        policy["city_min_component"].as_u64(),
    ) else {
        return "\nUrban policy unavailable".to_owned();
    };
    let denominator = match policy["denominator"].as_str() {
        Some("nonwater") => "non-water",
        Some("whole_hex") => "whole hex",
        _ => return "\nUrban denominator unavailable".to_owned(),
    };
    let nonwater = observation
        .combined_nonwater_fraction
        .map_or_else(|| "n/a".to_owned(), |v| format!("{:.2}%", v * 100.0));
    format!(
        "\nCombined: {:.2}% whole / {nonwater} non-water\nESA urban (raw) {:.1}% | GHS footprint {:.1}%\nProxy = max(water-adjusted ESA, GHS), land-capped\nCoverage: cover {:.1}% / built {:.1}%\nV3 experimental | {denominator}\nTown >= {:.1}% | City >= {:.1}%\nCity needs {} connected qualifying hexes",
        observation.combined_whole_hex_fraction * 100.0,
        observation.esa_urban_whole_hex_fraction * 100.0,
        observation.ghs_built_whole_hex_fraction * 100.0,
        observation.landcover_valid_fraction * 100.0,
        observation.built_valid_fraction * 100.0,
        town * 100.0,
        city * 100.0,
        component
    )
}

fn selection_readout(selected: Option<MicroHexCoord>, elevation: Option<f32>) -> String {
    match (selected, elevation) {
        (Some(coord), Some(elevation)) => format!(
            "Selected micro hex: q={}, r={}\nSynthetic elevation: {elevation:.2} world units",
            coord.q(),
            coord.r()
        ),
        _ => "Selected micro hex: none\nSynthetic elevation: --".to_owned(),
    }
}

#[cfg(test)]
pub(crate) mod drawing_tests;

/// Installs the real terrain press/release adapters for cross-surface tests.
#[cfg(test)]
pub(crate) fn install_terrain_selection_test_input(app: &mut App) {
    app.init_resource::<DragSelection>()
        .init_resource::<DirectFormationMove>()
        .init_resource::<ContextualOrderFeedback>()
        .add_systems(
            PostUpdate,
            (update_drag_selection_box, resolve_pointer_selection).chain(),
        );
}

/// Supplies the already-picked terrain cell without requiring a renderer.
#[cfg(test)]
pub(crate) fn point_terrain_selection_test_at(world: &mut World, id: UnitId) {
    let coordinate = world
        .resource::<SimulationResource>()
        .unit(id)
        .expect("fixture unit")
        .position();
    world.resource_mut::<MapSelection>().hovered = Some(coordinate);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_native_readout_fit_uses_physical_text_size_without_rescaling() {
        let mut world = World::new();
        let mut node = ComputedNode {
            size: Vec2::new(568.0, 528.0),
            ..default()
        };
        node.padding.min_inset = Vec2::splat(12.0);
        node.padding.max_inset = Vec2::splat(12.0);
        world.spawn((
            SelectionReadout,
            node,
            bevy::text::TextLayoutInfo {
                size: Vec2::new(511.0, 504.0),
                scale_factor: 1.5,
                ..default()
            },
        ));

        assert_selection_readout_fits(&mut world);
    }

    #[test]
    fn v3_readout_panel_bounds_include_padding_and_scaled_text() {
        for scale in [0.75, 1.0, 1.5, 2.0] {
            let text = Vec2::new(220.0, 353.0) * scale;
            let padding = Vec2::splat(16.0) * scale;
            assert!(readout_content_fits(
                Vec2::new(238.0, V3_READOUT_MIN_HEIGHT) * scale,
                text,
                padding
            ));
            assert!(!readout_content_fits(
                Vec2::new(238.0, 212.0) * scale,
                text,
                padding
            ));
            assert!(!readout_content_fits(
                Vec2::new(200.0, V3_READOUT_MIN_HEIGHT) * scale,
                text,
                padding
            ));
        }
        assert!(!readout_content_fits(
            Vec2::splat(380.0),
            Vec2::splat(f32::NAN),
            Vec2::ZERO
        ));
    }

    #[test]
    fn v3_built_readout_reports_actual_sources_denominators_and_loaded_policy() {
        let mut map = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let original = map.map.clone();
        map.metadata["candidate"]["urban_policy"]["denominator"] = "whole_hex".into();
        map.metadata["candidate"]["urban_policy"]["town_threshold"] = 0.4.into();
        map.metadata["candidate"]["urban_policy"]["city_threshold"] = 0.6.into();
        map.metadata["candidate"]["urban_policy"]["city_min_component"] = 2.into();
        map.candidate_data = Some(ech_core::candidate_data::CandidateData {
            cells: Default::default(),
            settlements: Default::default(),
            places: None,
            urban_observations: std::collections::BTreeMap::from([(
                42,
                ech_core::candidate_urban::UrbanObservation {
                    global_id: 42,
                    combined_whole_hex_fraction: 0.24,
                    combined_nonwater_fraction: Some(0.48),
                    esa_urban_whole_hex_fraction: 0.24,
                    ghs_built_whole_hex_fraction: 0.1,
                    landcover_valid_fraction: 1.0,
                    built_valid_fraction: 1.0,
                    unknown_landcover_fraction: 0.0,
                    water_fraction: 0.5,
                },
            )]),
        });
        let text = v3_urban_readout(&map, 42);
        assert!(text.contains("24.00% whole / 48.00% non-water"));
        assert!(text.contains("ESA urban (raw) 24.0% | GHS footprint 10.0%"));
        assert!(text.contains("max(water-adjusted ESA, GHS), land-capped"));
        assert!(text.contains("V3 experimental | whole hex"));
        assert!(text.contains("Town >= 40.0% | City >= 60.0%"));
        map.metadata["candidate"]["urban_policy"]["denominator"] = "nonwater".into();
        map.metadata["candidate"]["urban_policy"]["town_threshold"] = 0.3.into();
        assert!(v3_urban_readout(&map, 42).contains("V3 experimental | non-water"));
        assert!(v3_urban_readout(&map, 42).contains("Town >= 30.0%"));
        assert!(v3_urban_readout(&map, 999).is_empty());
        assert_eq!(map.map, original);
    }

    fn preserve_frontline_for_hq(mut context: SelectionContext) {
        context.activate_hq_selection(true);
    }
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{GameState, MovementProfile, Unit};

    fn simulation() -> SimulationResource {
        let mut map = MicroHexMap::new();
        for coordinate in [
            MicroHexCoord::new(-1, 0),
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
            MicroHexCoord::new(3, 0),
        ] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for (id, faction, q) in [
            (3, FactionId::SideA, 0),
            (1, FactionId::SideA, 1),
            (2, FactionId::SideB, 2),
        ] {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    faction,
                    format!("U{id}"),
                    MicroHexCoord::new(q, 0),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        SimulationResource::new(state)
    }

    #[test]
    fn hq_target_resolution_finds_every_represented_formation() {
        let simulation = SimulationResource::provisional();
        assert_eq!(
            formation_for_hq(&simulation, UnitId::new(1090)),
            Some(ech_sim::FormationId::new(110))
        );
        assert_eq!(
            formation_for_hq(&simulation, UnitId::new(1190)),
            Some(ech_sim::FormationId::new(112))
        );
        assert_eq!(formation_for_hq(&simulation, UnitId::new(1001)), None);
    }

    #[test]
    fn single_hq_selection_keeps_exact_physical_unit_then_descendants_are_explicit() {
        let simulation = SimulationResource::provisional();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), FactionId::SideA, false);
        selection.select_unit(UnitId::new(1002), FactionId::SideA, true);

        assert_eq!(
            select_physical_hq(&mut selection, &simulation, UnitId::new(1090)),
            Some(ech_sim::FormationId::new(110))
        );
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1090)]
        );

        crate::operational_ui::select_descendant_units(
            ech_sim::FormationId::new(110),
            false,
            &simulation,
            &mut selection,
        );
        assert!(!selection.units().contains(UnitId::new(1090)));
        assert_eq!(selection.units().len(), 9);
    }

    #[test]
    fn physical_hq_selection_and_descendant_expansion_cover_every_prototype_echelon() {
        let simulation = SimulationResource::provisional();
        for (headquarters, formation, expected_manoeuvre_units) in [
            (UnitId::new(1190), ech_sim::FormationId::new(112), 3),
            (UnitId::new(1290), ech_sim::FormationId::new(115), 4),
            (UnitId::new(1090), ech_sim::FormationId::new(110), 9),
            (UnitId::new(1490), ech_sim::FormationId::new(130), 9),
            (UnitId::new(1590), ech_sim::FormationId::new(140), 9),
        ] {
            let mut selection = MapSelection::default();
            assert_eq!(
                select_physical_hq(&mut selection, &simulation, headquarters),
                Some(formation)
            );
            assert_eq!(
                selection.units().iter().collect::<Vec<_>>(),
                vec![headquarters]
            );

            crate::operational_ui::select_descendant_units(
                formation,
                false,
                &simulation,
                &mut selection,
            );
            assert!(!selection.units().contains(headquarters));
            assert_eq!(selection.units().len(), expected_manoeuvre_units);
        }
    }

    #[test]
    fn subordinate_hq_selection_preserves_the_explicit_frontline_context() {
        let order_id = ech_sim::FrontLineOrderId::new(7);
        let mut app = App::new();
        let mut front_line = crate::frontline::FrontLineToolState::default();
        front_line.select_order(Some(order_id));
        app.insert_resource(front_line);
        app.insert_resource(crate::operational_ui::FormationSelection::default());
        app.insert_resource(crate::combat::CombatPanelState::default());
        app.insert_resource(crate::toolbar::ToolbarState::default());
        app.insert_resource(crate::toolbar::ActiveMapTool::Attack);
        app.add_systems(Update, preserve_frontline_for_hq);

        app.update();

        assert_eq!(
            app.world()
                .resource::<crate::frontline::FrontLineToolState>()
                .selected_order(),
            Some(order_id)
        );
        assert_eq!(
            app.world()
                .resource::<crate::toolbar::ToolbarState>()
                .context(),
            crate::toolbar::ToolbarContext::FrontLineSelection
        );
        assert_eq!(
            *app.world().resource::<crate::toolbar::ActiveMapTool>(),
            crate::toolbar::ActiveMapTool::None
        );
    }

    #[test]
    fn runtime_corps_hq_expands_current_operational_attachments() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .expect("the provisional map is valid");
        let mut state =
            ech_sim::build_provisional_scenario(map).expect("the provisional scenario is valid");
        let result = state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![
                ech_sim::FormationId::new(110),
                ech_sim::FormationId::new(115),
            ],
        });
        let ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id,
            headquarters_unit,
            ..
        }) = result
        else {
            panic!("two valid formations must create a runtime Corps");
        };
        let simulation = SimulationResource::new(state);
        let mut selection = MapSelection::default();

        assert_eq!(
            select_physical_hq(&mut selection, &simulation, headquarters_unit),
            Some(corps_id)
        );
        crate::operational_ui::select_descendant_units(
            corps_id,
            false,
            &simulation,
            &mut selection,
        );

        assert!(!selection.units().contains(headquarters_unit));
        assert_eq!(selection.units().len(), 13);
    }

    #[test]
    fn explicit_and_contextual_right_click_resolvers_are_unambiguous() {
        let simulation = simulation();
        let target = MicroHexCoord::new(1, 0);
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(3), FactionId::SideA, false);

        let contextual = contextual_order_resolution(&selection, target, false);
        let explicit_move = movement_order_resolution(&selection, target, false, "Move");
        let explicit_attack = attack_order_resolution(&selection, &simulation, target, "Attack");
        assert!(matches!(
            contextual.command,
            Some(GameCommand::PlayerOrder { ref unit_ids, target: destination, append: false })
                if unit_ids == &[UnitId::new(3)] && destination == target
        ));
        assert_ne!(contextual.command, explicit_move.command);
        assert!(explicit_attack.command.is_none());
    }

    #[test]
    fn contextual_advance_does_not_classify_empty_hostile_or_beyond_contact_targets() {
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);

        for destination in [
            MicroHexCoord::new(-1, 0),
            MicroHexCoord::new(2, 0),
            MicroHexCoord::new(3, 0),
        ] {
            let resolution = contextual_order_resolution(&selection, destination, false);
            assert!(matches!(
                resolution.command,
                Some(GameCommand::PlayerOrder {
                    unit_ids,
                    target: queued,
                    append: false,
                }) if unit_ids == [UnitId::new(1)] && queued == destination
            ));
        }
    }

    #[test]
    fn headquarters_contextual_hostile_target_never_expands_recipients() {
        let simulation = SimulationResource::provisional();
        let target = simulation
            .unit(UnitId::new(2001))
            .expect("provisional opposing battalion exists")
            .position();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1090), FactionId::SideA, false);

        let resolution = contextual_order_resolution(&selection, target, false);
        assert!(matches!(
            resolution.command,
            Some(GameCommand::PlayerOrder { unit_ids, target: destination, append: false })
                if unit_ids == [UnitId::new(1090)] && destination == target
        ));
        assert!(resolution.feedback.contains("Manual order"));
    }

    fn queued_right_click_commands(
        selection: MapSelection,
        simulation: SimulationResource,
        tool: crate::toolbar::ActiveMapTool,
        modifier: Option<KeyCode>,
        toolbar_blocked: bool,
    ) -> Vec<GameCommand> {
        let mut app = App::new();
        app.insert_resource(selection);
        app.insert_resource(simulation);
        app.insert_resource(tool);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        let mut keyboard = ButtonInput::<KeyCode>::default();
        if let Some(modifier) = modifier {
            keyboard.press(modifier);
        }
        app.insert_resource(keyboard);
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        if toolbar_blocked {
            let mut capture = crate::toolbar::ToolbarPointerCapture::default();
            capture.activate_for_test();
            app.insert_resource(capture);
        }
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        app.world_mut().resource_mut::<CommandQueue>().drain()
    }

    fn right_click_commands_for_tool(tool: crate::toolbar::ActiveMapTool) -> Vec<GameCommand> {
        let destination = MicroHexCoord::new(2, 0);
        let mut selection = MapSelection {
            hovered: Some(destination),
            ..default()
        };
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        queued_right_click_commands(selection, simulation(), tool, None, false)
    }

    #[test]
    fn overlap_registry_includes_fully_covered_groups_and_cross_layer_hqs() {
        use crate::{operational_ui::LocalInspection, overview::RepresentationLevel};
        let hq = LocalInspection::Micro(crate::units::micro_stacks::StackFilter::local(
            MicroHexCoord::new(-1, 0),
            FactionId::SideA,
        ));
        let covered = LocalInspection::Micro(crate::units::micro_stacks::StackFilter::local(
            MicroHexCoord::new(-2, 0),
            FactionId::SideA,
        ));
        let formation = LocalInspection::Formation(crate::macro_units::LocalFormationKey {
            tier: crate::overview::ZoomTier::Regiment,
            faction: FactionId::SideA,
            formation: Some(ech_sim::FormationId::new(111)),
            component: UnitId::new(1001),
        });
        let mut overlaps = CounterOverlapState::default();
        let face = Rect::from_corners(Vec2::ZERO, Vec2::splat(100.0));
        let hidden = Rect::from_corners(Vec2::splat(10.0), Vec2::splat(90.0));
        overlaps.publish(
            RepresentationLevel::Tactical,
            [(hq, face), (covered, hidden)],
        );
        overlaps.publish(RepresentationLevel::Formations, [(formation, hidden)]);
        overlaps.request(hq);
        assert_eq!(overlaps.resolve(), Some(hq));
        assert_eq!(overlaps.choices, vec![hq, covered, formation]);
        let revision = overlaps.revision;
        overlaps.request(hq);
        overlaps.resolve();
        assert_eq!(overlaps.revision, revision);
        overlaps.publish(RepresentationLevel::Tactical, []);
        overlaps.publish(RepresentationLevel::Formations, [(formation, hidden)]);
        overlaps.request(formation);
        overlaps.resolve();
        assert_eq!(
            overlaps.choices,
            vec![formation],
            "inactive layers cannot supply stale chooser rows"
        );
    }

    fn counter_gesture(
        clicks: &mut CounterClickTracker,
        mouse: &mut ButtonInput<MouseButton>,
        target: CounterClickTarget,
        seconds: f64,
    ) -> Option<CounterClick> {
        mouse.clear();
        mouse.press(MouseButton::Left);
        assert_eq!(
            clicks.observe(mouse, Some(target), Some(Vec2::ZERO), seconds),
            None
        );
        mouse.clear();
        mouse.release(MouseButton::Left);
        clicks.observe(mouse, Some(target), Some(Vec2::ZERO), seconds + 0.02)
    }

    #[test]
    fn counter_double_click_uses_stable_identity_across_regrouping_and_expiry() {
        let mut clicks = CounterClickTracker::default();
        let mut mouse = ButtonInput::default();
        let hq = CounterClickTarget::Unit(UnitId::new(1090));
        let other = CounterClickTarget::Unit(UnitId::new(1190));
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, hq, 1.0),
            Some(CounterClick::Single)
        );
        // A retained widget can change slots between these gestures; only the
        // stable represented identity participates in double-click recognition.
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, hq, 1.15),
            Some(CounterClick::Double)
        );
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, hq, 1.3),
            Some(CounterClick::Single)
        );
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, other, 1.4),
            Some(CounterClick::Single)
        );
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, other, 2.0),
            Some(CounterClick::Single)
        );
    }

    #[test]
    fn ctrl_hq_clicks_half_a_second_apart_are_independent_toggles() {
        let mut clicks = CounterClickTracker::default();
        let hq = CounterClickTarget::Unit(UnitId::new(1090));
        let ctrl = SelectionModifiers {
            control: true,
            shift: false,
        };
        assert_eq!(clicks.complete(hq, 0.0, ctrl), CounterClick::Single);
        assert_eq!(clicks.complete(hq, 0.5, ctrl), CounterClick::Single);
        assert_eq!(clicks.complete(hq, 0.999, ctrl), CounterClick::Double);
    }

    #[test]
    fn formation_double_click_survives_local_component_regrouping_but_not_new_owner() {
        let mut clicks = CounterClickTracker::default();
        let mut mouse = ButtonInput::default();
        let before = crate::macro_units::LocalFormationKey {
            tier: crate::overview::ZoomTier::Regiment,
            faction: FactionId::SideA,
            formation: Some(ech_sim::FormationId::new(111)),
            component: UnitId::new(1001),
        };
        let split = crate::macro_units::LocalFormationKey {
            component: UnitId::new(1002),
            ..before
        };
        let attached = crate::macro_units::LocalFormationKey {
            formation: Some(ech_sim::FormationId::new(112)),
            ..split
        };
        assert_eq!(
            counter_gesture(
                &mut clicks,
                &mut mouse,
                CounterClickTarget::local_formation(before),
                1.0
            ),
            Some(CounterClick::Single)
        );
        assert_eq!(
            counter_gesture(
                &mut clicks,
                &mut mouse,
                CounterClickTarget::local_formation(split),
                1.1
            ),
            Some(CounterClick::Double)
        );
        assert_eq!(
            counter_gesture(
                &mut clicks,
                &mut mouse,
                CounterClickTarget::local_formation(split),
                1.2
            ),
            Some(CounterClick::Single)
        );
        assert_eq!(
            counter_gesture(
                &mut clicks,
                &mut mouse,
                CounterClickTarget::local_formation(attached),
                1.3
            ),
            Some(CounterClick::Single)
        );
    }

    #[test]
    fn counter_click_drag_camera_gesture_and_retargeted_release_are_cancelled() {
        let hq = CounterClickTarget::Unit(UnitId::new(1090));
        let mut mouse = ButtonInput::default();
        let mut clicks = CounterClickTracker::default();
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, hq, 1.0),
            Some(CounterClick::Single)
        );
        mouse.clear();
        mouse.press(MouseButton::Left);
        clicks.observe(&mouse, Some(hq), Some(Vec2::ZERO), 1.1);
        mouse.clear();
        clicks.observe(&mouse, Some(hq), Some(Vec2::new(28.0, 0.0)), 1.12);
        mouse.release(MouseButton::Left);
        assert_eq!(
            clicks.observe(&mouse, Some(hq), Some(Vec2::ZERO), 1.14),
            None
        );
        assert_eq!(
            counter_gesture(&mut clicks, &mut mouse, hq, 1.2),
            Some(CounterClick::Single)
        );
        mouse.clear();
        mouse.press(MouseButton::Left);
        clicks.observe(&mouse, Some(hq), Some(Vec2::ZERO), 1.25);
        mouse.clear();
        mouse.release(MouseButton::Left);
        assert_eq!(
            clicks.observe(
                &mouse,
                Some(CounterClickTarget::Unit(UnitId::new(1190))),
                Some(Vec2::ZERO),
                1.27
            ),
            None
        );
        mouse.clear();
        mouse.press(MouseButton::Right);
        mouse.press(MouseButton::Left);
        assert_eq!(
            clicks.observe(&mouse, Some(hq), Some(Vec2::ZERO), 1.3),
            None
        );
        mouse.clear();
        mouse.release(MouseButton::Left);
        mouse.release(MouseButton::Right);
        assert_eq!(
            clicks.observe(&mouse, Some(hq), Some(Vec2::ZERO), 1.32),
            None
        );
    }

    #[test]
    fn physical_range_keeps_its_endpoint_deduplicates_and_never_promotes_hqs() {
        fn select(
            sim: Res<SimulationResource>,
            mut selection: ResMut<MapSelection>,
            mut inspector: ResMut<crate::operational_ui::InspectorState>,
            mut context: SelectionContext,
        ) {
            let [a, b, c] = [1090, 1190, 1490].map(UnitId::new);
            let policy = CombatVisibilityPolicy::default();
            assert!(context.select_physical_range(
                a,
                [b, a, b].into_iter(),
                &sim,
                policy,
                &mut selection,
                &mut inspector,
                false
            ));
            assert_eq!(selection.units().primary(), Some(a));
            assert_eq!(selection.units().iter().collect::<Vec<_>>(), [a, b]);
            assert!(!context.select_physical_range(
                c,
                [b, a].into_iter(),
                &sim,
                policy,
                &mut selection,
                &mut inspector,
                false
            ));
            assert_eq!(selection.units().primary(), Some(a));
            assert!(context.select_physical_range(
                c,
                [c, b].into_iter(),
                &sim,
                policy,
                &mut selection,
                &mut inspector,
                true
            ));
            assert_eq!(selection.units().iter().collect::<Vec<_>>(), [a, b, c]);
            assert_eq!(selection.units().primary(), Some(c));
        }
        let mut app = App::new();
        let sim = SimulationResource::provisional();
        let before = sim.state().clone();
        app.insert_resource(sim)
            .init_resource::<MapSelection>()
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<CommandQueue>()
            .add_systems(Update, select);
        app.update();
        assert!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .is_empty()
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn ctrl_hq_promotion_keeps_commands_and_only_consumes_the_promoted_hq() {
        fn select(
            sim: Res<SimulationResource>,
            mut map: ResMut<MapSelection>,
            mut inspector: ResMut<crate::operational_ui::InspectorState>,
            mut context: SelectionContext,
        ) {
            let first = FormationId::new(110);
            let second = FormationId::new(112);
            let hq = UnitId::new(1190);
            let unrelated = UnitId::new(1001);
            let policy = CombatVisibilityPolicy::default();
            assert!(context.promote_hq(first, &sim, policy, &mut map, &mut inspector, false));
            for id in [unrelated, hq] {
                assert!(context.select_physical_unit(
                    id,
                    &sim,
                    policy,
                    &mut map,
                    &mut inspector,
                    UnitSelectionAction::Toggle,
                ));
            }
            assert!(!context.promote_hq(
                second,
                &sim,
                CombatVisibilityPolicy::for_factions(false, true),
                &mut map,
                &mut inspector,
                true,
            ));
            assert!(map.units().iter().eq([unrelated, hq]));
            assert!(context.promote_hq(second, &sim, policy, &mut map, &mut inspector, true));
            assert_eq!(map.single_selected_unit(), Some(unrelated));
            let selected = context.formations.as_deref().unwrap();
            assert!(selected.iter().eq([first, second]));
            assert!(map.explicit_mixed(selected));
            let recipients =
                player_order_recipients(sim.state(), selected.iter(), map.units().iter());
            assert_eq!(
                recipients,
                player_order_recipients(sim.state(), [first, second], [])
            );
            assert!(direct_march_sources(&map, selected, &inspector, None, &sim).is_none());
            map.clear_units();
            assert_eq!(
                direct_march_sources(&map, selected, &inspector, None, &sim),
                Some(vec![first, second])
            );
            assert!(!context.promote_hq(
                FormationId::new(210),
                &sim,
                policy,
                &mut map,
                &mut inspector,
                true
            ));
            assert!(
                context
                    .formations
                    .as_deref()
                    .unwrap()
                    .iter()
                    .eq([first, second])
            );
        }
        let mut app = App::new();
        let sim = SimulationResource::provisional();
        let before = sim.state().clone();
        app.insert_resource(sim)
            .init_resource::<MapSelection>()
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<CommandQueue>()
            .add_systems(Update, select);
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn ctrl_formation_selection_preserves_physical_hierarchy_sources_and_authority() {
        fn select(
            simulation: Res<SimulationResource>,
            mut selection: ResMut<MapSelection>,
            mut inspector: ResMut<crate::operational_ui::InspectorState>,
            mut context: SelectionContext,
        ) {
            assert!(context.select_explicit_formation(
                formation_for_hq(&simulation, UnitId::new(1090)).unwrap(),
                &simulation,
                CombatVisibilityPolicy::default(),
                &mut selection,
                &mut inspector,
                true,
            ));
            assert!(!context.select_explicit_formation(
                ech_sim::FormationId::new(u32::MAX),
                &simulation,
                CombatVisibilityPolicy::default(),
                &mut selection,
                &mut inspector,
                false,
            ));
        }
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut selected = MapSelection::default();
        selected.select_unit(UnitId::new(1090), FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(selected)
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<CommandQueue>()
            .add_systems(Update, select);
        app.update();
        assert_eq!(
            app.world()
                .resource::<MapSelection>()
                .units()
                .iter()
                .collect::<Vec<_>>(),
            vec![UnitId::new(1090)]
        );
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            Some(ech_sim::FormationId::new(110))
        );
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::InspectorState>()
                .focus(),
            crate::operational_ui::InspectorFocus::Formation
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn selected_ids_stay_sorted_and_primary_tracks_explicit_selection() {
        let mut selected = UnitSelection::default();
        selected.add(UnitId::new(3), FactionId::SideA);
        selected.add(UnitId::new(1), FactionId::SideA);
        assert_eq!(
            selected.iter().collect::<Vec<_>>(),
            vec![UnitId::new(1), UnitId::new(3)]
        );
        assert_eq!(selected.primary(), Some(UnitId::new(1)));
        selected.remove(UnitId::new(1));
        assert_eq!(selected.primary(), Some(UnitId::new(3)));
    }

    #[test]
    fn encounter_ux_hq_double_click_replaces_physical_recipient_before_right_click() {
        let map = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let encounter =
            ech_sim::build_playable_encounter(map.map, ech_sim::EncounterRules::default()).unwrap();
        let hq = encounter
            .state
            .oob()
            .formation(encounter.player_formation)
            .unwrap()
            .hq_unit()
            .unwrap();
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(
            encounter.state.clone(),
            FactionId::SideA,
        ))
        .init_resource::<MapSelection>()
        .init_resource::<crate::operational_ui::FormationSelection>()
        .init_resource::<crate::operational_ui::InspectorState>()
        .init_resource::<crate::toolbar::ToolbarState>()
        .init_resource::<crate::oob_panel::OobPanelState>()
        .init_resource::<CommandQueue>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>();
        install_terrain_selection_test_input(&mut app);
        app.add_systems(Update, queue_movement_commands);
        let mut window = Window::default();
        window.resolution.set(1280., 720.);
        window.set_cursor_position(Some(Vec2::new(1040., 404.)));
        app.world_mut().spawn((window, PrimaryWindow));
        point_terrain_selection_test_at(app.world_mut(), hq);
        for click in 0..2 {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.press(MouseButton::Left);
            app.update();
            release_pointer(&mut app);
            if click == 0 {
                assert_eq!(
                    app.world()
                        .resource::<MapSelection>()
                        .single_selected_unit(),
                    Some(hq)
                );
            }
        }
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            Some(encounter.player_formation)
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        app.world_mut()
            .resource_mut::<MapSelection>()
            .set_hovered(Some(encounter.focus));
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.press(MouseButton::Right);
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &encounter.state
        );
    }

    #[test]
    fn direct_formation_click_requires_completed_unobstructed_terrain_gesture() {
        use crate::operational_ui::{FormationSelection, InspectorState};
        use crate::toolbar::ActiveMapTool;
        use crate::ui_theme::UiInputCapture;

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Gesture {
            Plain,
            SameFrame,
            Append,
            Multi,
            SelectOnly,
            ControlShift,
            ReleasedShift,
            Super,
            Ui,
            Camera,
            Counter,
            ChangedSelection,
            ChangedTool,
            Tool(ActiveMapTool),
        }
        use Gesture::*;
        for gesture in [
            Plain,
            SameFrame,
            Append,
            Multi,
            SelectOnly,
            ControlShift,
            ReleasedShift,
            Super,
            Ui,
            Camera,
            Counter,
            ChangedSelection,
            ChangedTool,
            Tool(ActiveMapTool::Redeploy),
            Tool(ActiveMapTool::Attack),
            Tool(ActiveMapTool::FrontLineDraw),
        ] {
            let tool = match gesture {
                Tool(t) => t,
                _ => ActiveMapTool::None,
            };
            let simulation = SimulationResource::provisional();
            let before = simulation.state().clone();
            let formation = FormationId::new(110);
            let destination = simulation
                .state()
                .map()
                .iter()
                .find(|cell| {
                    cell.is_traversable()
                        && simulation.state().control_at(cell.coordinate())
                            == Some(ech_sim::TerritorialControl::Controlled(FactionId::SideA))
                        && simulation
                            .state()
                            .occupants_at(cell.coordinate())
                            .is_empty()
                })
                .unwrap()
                .coordinate();
            let target = if gesture == Counter {
                simulation.unit(UnitId::new(1090)).unwrap().position()
            } else {
                destination
            };
            let mut app = App::new();
            app.insert_resource(simulation)
                .insert_resource(MapSelection {
                    hovered: Some(target),
                    ..default()
                })
                .insert_resource(tool)
                .init_resource::<FormationSelection>()
                .init_resource::<InspectorState>()
                .init_resource::<UiInputCapture>()
                .init_resource::<CameraGestureMotion>()
                .init_resource::<crate::oob_panel::OobPanelState>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<CommandQueue>();
            app.world_mut()
                .resource_mut::<FormationSelection>()
                .select(formation);
            if gesture == Multi {
                app.world_mut()
                    .resource_mut::<FormationSelection>()
                    .replace_commands(&[formation, FormationId::new(115)], Some(formation));
            }
            app.world_mut()
                .resource_mut::<InspectorState>()
                .focus_formation();
            let mut window = Window::default();
            window.set_cursor_position(Some(Vec2::new(400., 200.)));
            app.world_mut().spawn((window, PrimaryWindow));
            install_terrain_selection_test_input(&mut app);
            app.add_systems(Update, queue_movement_commands);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            if matches!(
                gesture,
                Append | ControlShift | ReleasedShift | Tool(ActiveMapTool::Redeploy)
            ) {
                keys.press(KeyCode::ShiftLeft);
            }
            if gesture == ControlShift {
                keys.press(KeyCode::ControlLeft);
            }
            let button = if gesture == SelectOnly {
                MouseButton::Left
            } else {
                MouseButton::Right
            };
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(button);
            if gesture == SameFrame {
                app.world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .release(button);
                app.update();
                assert_eq!(
                    app.world().resource::<DirectFormationMove>().0,
                    Some(FormationMoveClick {
                        formations: vec![formation],
                        destination: target,
                        append: false,
                    })
                );
                continue;
            }
            app.update();
            assert!(app.world().resource::<DirectFormationMove>().0.is_none());
            assert!(app.world().resource::<CommandQueue>().is_empty());
            if gesture == ChangedTool {
                app.insert_resource(ActiveMapTool::Redeploy);
            }
            if gesture == Ui {
                app.world_mut()
                    .resource_mut::<UiInputCapture>()
                    .capture_pointer();
            }
            if gesture == Camera {
                app.world_mut().resource_mut::<CameraGestureMotion>().moving = true;
            }
            if gesture == ChangedSelection {
                app.world_mut()
                    .resource_mut::<FormationSelection>()
                    .select(FormationId::new(115));
            }
            if gesture == ReleasedShift {
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .release(KeyCode::ShiftLeft);
            }
            if gesture == Super {
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::SuperLeft);
            }
            {
                let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                mouse.clear();
                mouse.release(button);
            }
            app.update();
            let expected =
                matches!(gesture, Plain | Append | Counter | Multi).then_some(FormationMoveClick {
                    formations: if gesture == Multi {
                        vec![formation, FormationId::new(115)]
                    } else {
                        vec![formation]
                    },
                    destination: target,
                    append: gesture == Append,
                });
            assert_eq!(app.world().resource::<DirectFormationMove>().0, expected);
            let orders = app.world_mut().resource_mut::<CommandQueue>().drain();
            if gesture == Tool(ActiveMapTool::Redeploy) {
                assert_eq!(
                    orders,
                    vec![GameCommand::Redeploy {
                        unit_ids: before.player_order_units(formation),
                        target,
                        append: true,
                    }]
                );
            } else {
                assert!(orders.is_empty());
            }
            if expected.is_some() {
                assert_eq!(
                    app.world().resource::<FormationSelection>().selected(),
                    Some(formation)
                );
                assert!(app.world().resource::<MapSelection>().units().is_empty());
            }
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
        }
    }

    #[test]
    fn terrain_hq_release_selects_only_physical_unit_and_inspector_captures_clicks() {
        for captured in [false, true] {
            let simulation = SimulationResource::provisional();
            let before = simulation.state().clone();
            let hq = UnitId::new(1090);
            let position = simulation.unit(hq).unwrap().position();
            let mut selection = MapSelection {
                hovered: Some(position),
                ..default()
            };
            selection.select_unit(hq, FactionId::SideA, false);
            let mut app = App::new();
            app.insert_resource(simulation)
                .insert_resource(selection)
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ContextualOrderFeedback>()
                .init_resource::<crate::operational_ui::InspectorState>()
                .init_resource::<crate::operational_ui::FormationSelection>()
                .init_resource::<crate::toolbar::ToolbarState>()
                .init_resource::<crate::toolbar::ActiveMapTool>()
                .init_resource::<crate::frontline::FrontLineToolState>()
                .init_resource::<crate::ui_theme::UiInputCapture>();
            app.world_mut()
                .resource_mut::<crate::operational_ui::InspectorState>()
                .focus_formation();
            app.world_mut()
                .resource_mut::<crate::operational_ui::FormationSelection>()
                .select(ech_sim::FormationId::new(110));
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
            let mut mouse = ButtonInput::<MouseButton>::default();
            mouse.press(MouseButton::Left);
            mouse.clear();
            mouse.release(MouseButton::Left);
            app.insert_resource(mouse);
            if captured {
                app.world_mut()
                    .resource_mut::<crate::ui_theme::UiInputCapture>()
                    .capture_pointer();
            }
            let cursor = Vec2::new(800., 400.);
            app.insert_resource(DragSelection {
                start: Some(cursor),
                current: Some(cursor),
            });
            let mut window = Window::default();
            window.resolution.set(1920., 1080.);
            window.set_physical_cursor_position(Some(cursor.as_dvec2()));
            app.world_mut().spawn((window, PrimaryWindow));
            app.add_systems(Update, resolve_pointer_selection);
            app.update();
            assert_eq!(
                app.world().resource::<MapSelection>().selected_unit(),
                captured.then_some(hq)
            );
            assert_eq!(
                app.world().resource::<MapSelection>().units().len(),
                usize::from(captured)
            );
            assert_eq!(
                app.world()
                    .resource::<crate::operational_ui::InspectorState>()
                    .focus(),
                crate::operational_ui::InspectorFocus::Formation
            );
            assert!(
                !app.world()
                    .resource::<crate::operational_ui::FormationSelection>()
                    .is_empty()
            );
            assert!(app.world().resource::<DragSelection>().start.is_none());
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
        }
    }
    #[test]
    fn opening_local_inspection_preserves_stable_unit_and_formation_selection() {
        fn inspect(mut context: SelectionContext) {
            context.activate_inspection();
        }
        let mut app = App::new();
        app.init_resource::<MapSelection>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .add_systems(Update, inspect);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(ech_sim::FormationId::new(110));
        app.update();
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(UnitId::new(1001))
        );
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            Some(ech_sim::FormationId::new(110))
        );
        assert_eq!(
            app.world()
                .resource::<crate::toolbar::ToolbarState>()
                .context(),
            crate::toolbar::ToolbarContext::Hidden
        );
    }

    #[test]
    fn explicit_unit_selection_clears_stale_tools_and_contexts() {
        fn transition(mut context: SelectionContext) {
            context.activate_unit_selection(true);
        }

        for active_tool in [
            crate::toolbar::ActiveMapTool::Move,
            crate::toolbar::ActiveMapTool::Attack,
            crate::toolbar::ActiveMapTool::FrontLineDraw,
            crate::toolbar::ActiveMapTool::FrontLineEdit,
            crate::toolbar::ActiveMapTool::FallbackDraw,
        ] {
            let mut formation = crate::operational_ui::FormationSelection::default();
            formation.select(ech_sim::FormationId::new(110));
            let mut front_line = crate::frontline::FrontLineToolState::default();
            front_line.activate_for_test(ech_sim::FormationId::new(110), FactionId::SideA);
            let mut app = App::new();
            app.insert_resource(formation);
            app.insert_resource(front_line);
            app.insert_resource(crate::combat::CombatPanelState::default());
            app.insert_resource(crate::toolbar::ToolbarState::default());
            app.insert_resource(active_tool);
            app.add_systems(Update, transition);
            app.update();
            assert_eq!(
                *app.world().resource::<crate::toolbar::ActiveMapTool>(),
                crate::toolbar::ActiveMapTool::None
            );
            assert_eq!(
                app.world()
                    .resource::<crate::toolbar::ToolbarState>()
                    .context(),
                crate::toolbar::ToolbarContext::UnitSelection
            );
            assert!(
                app.world()
                    .resource::<crate::operational_ui::FormationSelection>()
                    .selected()
                    .is_none()
            );
            assert!(
                !app.world()
                    .resource::<crate::frontline::FrontLineToolState>()
                    .blocks_map_orders()
            );
        }
    }

    #[test]
    fn opposing_factions_cannot_coexist() {
        let mut selected = UnitSelection::default();
        assert!(selected.add(UnitId::new(1), FactionId::SideA));
        assert!(!selected.add(UnitId::new(2), FactionId::SideB));
        assert_eq!(selected.iter().collect::<Vec<_>>(), vec![UnitId::new(1)]);
    }

    #[test]
    fn shift_toggle_adds_and_removes_units() {
        let sim = simulation();
        let mut selection = MapSelection {
            hovered: Some(MicroHexCoord::new(0, 0)),
            ..default()
        };
        apply_click(
            &mut selection,
            &sim,
            true,
            CombatVisibilityPolicy::default(),
        );
        assert!(selection.units.contains(UnitId::new(3)));
        apply_click(
            &mut selection,
            &sim,
            true,
            CombatVisibilityPolicy::default(),
        );
        assert!(selection.units.is_empty());
    }

    #[test]
    fn terrain_release_revalidates_hidden_faction_before_selecting_inspector_subject() {
        for visible in [false, true] {
            let simulation = simulation();
            let before = simulation.state().clone();
            let mut selection = MapSelection {
                hovered: Some(MicroHexCoord::new(2, 0)),
                ..default()
            };
            selection.select_unit(UnitId::new(3), FactionId::SideA, false);
            let mut app = App::new();
            app.insert_resource(simulation)
                .insert_resource(selection)
                .insert_resource(CombatVisibilityPolicy::for_factions(true, visible))
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ContextualOrderFeedback>()
                .init_resource::<crate::operational_ui::InspectorState>();
            app.world_mut()
                .resource_mut::<crate::operational_ui::InspectorState>()
                .focus_formation();
            let mut mouse = ButtonInput::<MouseButton>::default();
            mouse.press(MouseButton::Left);
            mouse.clear();
            mouse.release(MouseButton::Left);
            app.insert_resource(mouse);
            let cursor = Vec2::new(800., 400.);
            app.insert_resource(DragSelection {
                start: Some(cursor),
                current: Some(cursor),
            });
            let mut window = Window::default();
            window.resolution.set(1920., 1080.);
            window.set_physical_cursor_position(Some(cursor.as_dvec2()));
            app.world_mut().spawn((window, PrimaryWindow));
            app.add_systems(Update, resolve_pointer_selection);
            app.update();
            assert_eq!(
                app.world().resource::<MapSelection>().selected_unit(),
                visible.then_some(UnitId::new(2))
            );
            assert_eq!(
                app.world()
                    .resource::<crate::operational_ui::InspectorState>()
                    .focus(),
                crate::operational_ui::InspectorFocus::Unit
            );
            assert!(
                app.world()
                    .resource::<crate::operational_ui::InspectorState>()
                    .local_inspection()
                    .is_none()
            );
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
        }
    }

    #[test]
    fn terrain_cycle_and_box_admission_cannot_add_hidden_units() {
        let simulation = simulation();
        let before = simulation.state().clone();
        let policy = CombatVisibilityPolicy::for_factions(true, false);
        let mut selection = MapSelection {
            hovered: Some(MicroHexCoord::new(2, 0)),
            ..default()
        };
        // Previously selected hidden IDs do not make a hidden occupant eligible.
        selection.select_unit(UnitId::new(2), FactionId::SideB, false);
        selection.selected = selection.hovered;
        assert_eq!(
            apply_click(&mut selection, &simulation, false, policy),
            None
        );
        assert!(selection.units().is_empty());
        apply_box(
            &mut selection,
            &simulation,
            &[UnitId::new(2), UnitId::new(3), UnitId::new(1)],
            SelectionModifiers::default(),
            policy,
        );
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1), UnitId::new(3)]
        );
        apply_box(
            &mut selection,
            &simulation,
            &[UnitId::new(2)],
            SelectionModifiers {
                shift: true,
                ..default()
            },
            policy,
        );
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            vec![UnitId::new(1), UnitId::new(3)]
        );
        assert_eq!(simulation.state(), &before);
    }
    fn scaled_drag_fixture() -> (App, Entity) {
        use crate::operational_ui::{FormationSelection, InspectorState};
        use crate::units::micro_stacks::MicroCounterRegions;
        let mut app = App::new();
        let sim = SimulationResource::provisional();
        app.insert_resource(sim)
            .insert_resource(bevy::ui::UiScale(1.25))
            .init_resource::<MapSelection>()
            .init_resource::<FormationSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<crate::overview::Overview>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<MicroCounterRegions>();
        install_terrain_selection_test_input(&mut app);
        let world = app.world_mut();
        world
            .resource_mut::<FormationSelection>()
            .select(FormationId::new(112));
        world.resource_mut::<InspectorState>().focus_formation();
        let mut window = Window::default();
        window.resolution.set(1920., 1080.);
        window.set_cursor_position(Some(Vec2::new(775., 275.)));
        let window_id = world.spawn((window, PrimaryWindow)).id();
        world.resource_mut::<MicroCounterRegions>().projected_units = vec![
            (
                UnitId::new(1001),
                Rect::from_center_size(Vec2::new(640., 240.), Vec2::splat(16.)),
            ),
            (
                UnitId::new(1090),
                Rect::from_center_size(Vec2::new(660., 245.), Vec2::splat(16.)),
            ),
            (
                UnitId::new(1002),
                Rect::from_center_size(Vec2::new(750., 245.), Vec2::splat(16.)),
            ),
        ];
        (app, window_id)
    }

    #[test]
    fn scaled_tactical_drag_switches_from_a_formation_to_visible_physical_recipients() {
        use crate::operational_ui::{FormationSelection, InspectorFocus, InspectorState};
        let (mut app, window_id) = scaled_drag_fixture();
        let world = app.world_mut();
        let before = world.resource::<SimulationResource>().state().clone();
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        let world = app.world_mut();
        world
            .get_mut::<Window>(window_id)
            .unwrap()
            .set_cursor_position(Some(Vec2::new(850., 325.)));
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.release(MouseButton::Left);
        app.update();
        let world = app.world();
        let map = world.resource::<MapSelection>();
        assert_eq!(map.box_revision(), 1);
        assert!(
            map.units()
                .iter()
                .eq([UnitId::new(1001), UnitId::new(1090)])
        );
        assert!(world.resource::<FormationSelection>().is_empty());
        assert_eq!(
            world.resource::<InspectorState>().focus(),
            InspectorFocus::Unit
        );
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
    }

    #[test]
    fn windows_coalesced_rectangle_uses_raw_press_and_rejects_ui_and_interruption() {
        use bevy::{
            input::{ButtonState, mouse::MouseButtonInput},
            window::{CursorMoved, WindowEvent, WindowFocused},
        };
        fn no_endpoint_click(
            input: SelectionGestureInput,
            mut click: Local<CounterClickTracker>,
            mut row: Local<UiSelectionGesture<UnitId>>,
        ) {
            let id = UnitId::new(1090);
            assert!(
                input
                    .observe(&mut click, Some(CounterClickTarget::Unit(id)))
                    .is_none()
            );
            assert!(input.complete_action(&mut row, Some(id)).is_none());
        }
        for case in [
            "pair", "held", "panel", "counter", "return", "focus", "camera", "tool", "extra",
        ] {
            let (mut app, window) = scaled_drag_fixture();
            app.init_resource::<RapidClick>()
                .add_message::<WindowEvent>()
                .add_systems(PreUpdate, read_rapid_click)
                .add_systems(Update, no_endpoint_click);
            let world = app.world_mut();
            let before = world.resource::<SimulationResource>().state().clone();
            let origin = Vec2::new(775., 275.);
            let end = Vec2::new(850., 325.);
            match case {
                "counter" => {
                    let mut faces = CounterOverlapState::default();
                    let filter = crate::units::micro_stacks::StackFilter::local(
                        MicroHexCoord::new(-2, 1),
                        ech_sim::FactionId::SideA,
                    );
                    faces.publish(
                        crate::overview::RepresentationLevel::Tactical,
                        [(
                            crate::operational_ui::LocalInspection::Micro(filter),
                            Rect::from_center_size(end / 1.25, Vec2::splat(20.)),
                        )],
                    );
                    world.insert_resource(faces);
                }
                "panel" => {
                    world.spawn((
                        crate::ui_theme::UiPointerSurface,
                        Node::default(),
                        Visibility::Visible,
                        InheritedVisibility::VISIBLE,
                        ComputedNode {
                            size: Vec2::splat(50.),
                            ..default()
                        },
                        UiGlobalTransform::from_xy(origin.x, origin.y),
                    ));
                }
                "camera" => {
                    world.init_resource::<CameraGestureMotion>();
                    world.resource_mut::<CameraGestureMotion>().moving = true;
                }
                "tool" => world.insert_resource(crate::toolbar::ActiveMapTool::Attack),
                _ => {}
            }
            let moved = |position| {
                WindowEvent::CursorMoved(CursorMoved {
                    window,
                    position,
                    delta: None,
                })
            };
            let edge = |state| {
                WindowEvent::MouseButtonInput(MouseButtonInput {
                    window,
                    button: MouseButton::Left,
                    state,
                })
            };
            world.write_message(moved(origin));
            world.write_message(edge(ButtonState::Pressed));
            world.write_message(moved(end));
            if case == "focus" {
                world.write_message(WindowEvent::WindowFocused(WindowFocused {
                    window,
                    focused: false,
                }));
            }
            if case == "return" {
                world.write_message(moved(origin));
            } else {
                world
                    .get_mut::<Window>(window)
                    .unwrap()
                    .set_cursor_position(Some(end));
            }
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            if case == "held" {
                app.update();
                app.world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .clear();
            }
            let world = app.world_mut();
            world.write_message(edge(ButtonState::Released));
            if case == "extra" {
                world.write_message(edge(ButtonState::Pressed));
                world.write_message(edge(ButtonState::Released));
            }
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            app.update();
            let world = app.world();
            let map = world.resource::<MapSelection>();
            let accepted = matches!(case, "pair" | "held");
            assert_eq!(map.box_revision(), u64::from(accepted), "{case}");
            assert_eq!(
                world
                    .resource::<crate::operational_ui::FormationSelection>()
                    .is_empty(),
                accepted,
                "{case}"
            );
            assert_eq!(world.resource::<SimulationResource>().state(), &before);
        }
    }

    #[test]
    fn rectangle_crosses_counter_faces_and_ctrl_toggles_each_visible_id_once() {
        let mut capture = crate::ui_theme::UiInputCapture::default();
        let mut mouse = ButtonInput::default();
        mouse.press(MouseButton::Left);
        mouse.clear();
        capture.capture_counter_pointer(Some(&mouse));
        assert!(!capture.blocks_map_pointer());
        mouse.release(MouseButton::Left);
        capture.capture_counter_pointer(Some(&mouse));
        assert!(!capture.blocks_map_pointer());
        capture.capture_pointer();
        capture.capture_counter_pointer(Some(&mouse));
        assert!(capture.blocks_map_pointer());

        let sim = simulation();
        let before = sim.state().clone();
        let mut map = MapSelection::default();
        let policy = CombatVisibilityPolicy::default();
        apply_box(
            &mut map,
            &sim,
            &[UnitId::new(1)],
            SelectionModifiers::default(),
            policy,
        );
        assert_eq!(map.box_revision(), 1);
        apply_box(
            &mut map,
            &sim,
            &[UnitId::new(3), UnitId::new(1), UnitId::new(1)],
            SelectionModifiers {
                control: true,
                ..default()
            },
            policy,
        );
        assert_eq!(map.single_selected_unit(), Some(UnitId::new(3)));
        assert_eq!(map.box_revision(), 2);
        apply_box(&mut map, &sim, &[], SelectionModifiers::default(), policy);
        assert!(map.units().is_empty() && map.selected().is_none());
        assert_eq!(map.box_revision(), 2);
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn repeated_clicks_start_at_visible_top_and_cycle_a_stack() {
        let coordinate = MicroHexCoord::new(0, 0);
        let mut map = MicroHexMap::new();
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
        let mut state = GameState::new(map);
        for id in [1, 3, 2] {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("U{id}"),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        let simulation = SimulationResource::new(state);
        let mut selection = MapSelection {
            hovered: Some(coordinate),
            ..default()
        };

        apply_click(
            &mut selection,
            &simulation,
            false,
            CombatVisibilityPolicy::default(),
        );
        assert_eq!(selection.single_selected_unit(), Some(UnitId::new(1)));
        apply_click(
            &mut selection,
            &simulation,
            false,
            CombatVisibilityPolicy::default(),
        );
        assert_eq!(selection.single_selected_unit(), Some(UnitId::new(3)));
        apply_click(
            &mut selection,
            &simulation,
            false,
            CombatVisibilityPolicy::default(),
        );
        assert_eq!(selection.single_selected_unit(), Some(UnitId::new(2)));
        assert_eq!(selection.units().len(), 1);
    }

    #[test]
    fn stack_tray_rows_are_deterministic_and_header_is_not_selectable() {
        let rect = StackTrayRect {
            min: Vec2::new(100.0, 80.0),
            max: Vec2::new(
                100.0 + STACK_TRAY_WIDTH,
                80.0 + STACK_TRAY_HEADER_HEIGHT + 3.0 * STACK_TRAY_ROW_HEIGHT,
            ),
        };
        assert_eq!(rect.row_at(Vec2::new(110.0, 90.0), 3), None);
        assert_eq!(rect.row_at(Vec2::new(110.0, 110.0), 3), Some(0));
        assert_eq!(rect.row_at(Vec2::new(110.0, 135.0), 3), Some(1));
        assert_eq!(rect.row_at(Vec2::new(110.0, 160.0), 3), Some(2));
    }

    #[test]
    fn stack_tray_paging_reaches_every_unit_at_supported_viewports_and_scales() {
        for (viewport, scale) in [
            (Vec2::new(1366.0, 768.0), 1.0),
            (Vec2::new(1920.0, 1080.0), 1.5),
            (Vec2::new(1366.0, 768.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let visible = stack_tray_visible_rows(200, ui.logical_size().y);
            assert!(visible > 0 && visible < 200);
            assert!(stack_tray_height(visible) <= ui.logical_size().y - 140.0);
            let reached = (0..200)
                .flat_map(|offset| stack_tray_page(200, visible, offset))
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(reached, (0..200).collect());
            assert_eq!(stack_tray_page(200, visible, usize::MAX).end, 200);
            assert_eq!(stack_tray_page(0, visible, 5), 0..0);
        }
    }

    fn release_pointer(app: &mut App) {
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.release(MouseButton::Left);
        app.update();
    }

    #[test]
    fn stack_row_system_runs_with_all_context_resources_and_respects_overlapping_battle() {
        let simulation = simulation();
        let before = simulation.state().clone();
        let mut app = App::new();
        app.insert_resource(simulation);
        app.init_resource::<MapSelection>();
        app.init_resource::<ButtonInput<KeyCode>>();
        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Left);
        app.insert_resource(mouse);
        app.init_resource::<crate::operational_ui::FormationSelection>();
        app.init_resource::<crate::operational_ui::InspectorState>();
        app.init_resource::<crate::toolbar::ToolbarState>();
        app.init_resource::<crate::toolbar::ActiveMapTool>();
        app.init_resource::<crate::frontline::FrontLineToolState>();
        app.init_resource::<crate::ui_theme::UiInputCapture>();
        let mut panel = crate::combat::CombatPanelState::default();
        panel.select(ech_sim::CombatId::new(1));
        app.insert_resource(panel);
        app.insert_resource(StackTrayState {
            rect: Some(StackTrayRect {
                min: Vec2::new(1600.0, 160.0),
                max: Vec2::new(1840.0, 310.0),
            }),
            rows: vec![UnitId::new(1)],
            ..default()
        });
        let mut window = Window::default();
        window.resolution.set(1920.0, 1080.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1650.0, 200.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, select_stack_tray_row);
        app.update();
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        app.world_mut()
            .resource_mut::<crate::combat::CombatPanelState>()
            .close();
        app.update();
        release_pointer(&mut app);
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(UnitId::new(1))
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn stack_hq_single_and_ctrl_double_click_reuse_manual_recipient_selection() {
        use crate::operational_ui::{FormationSelection, InspectorState};
        let mut app = App::new();
        let hq = UnitId::new(1090);
        let other = UnitId::new(1020);
        let target = MicroHexCoord::new(-1, -1);
        app.insert_resource(SimulationResource::provisional())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<MapSelection>()
            .init_resource::<FormationSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<ContextualOrderFeedback>()
            .init_resource::<CommandQueue>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .insert_resource(StackTrayState {
                rect: Some(StackTrayRect {
                    min: Vec2::new(400., 100.),
                    max: Vec2::new(740., 275.),
                }),
                rows: vec![hq],
                ..default()
            })
            .add_systems(
                Update,
                (select_stack_tray_row, queue_movement_commands).chain(),
            );
        let mut window = Window::default();
        window.resolution.set(1366., 768.);
        window.set_cursor_position(Some(Vec2::new(440., 140.)));
        let entity = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.world_mut()
            .resource_mut::<MapSelection>()
            .select_unit(other, FactionId::SideA, false);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        for index in 0..2 {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.press(MouseButton::Left);
            app.update();
            release_pointer(&mut app);
            if index == 0 {
                let map = app.world().resource::<MapSelection>();
                assert!(map.units().iter().eq([other, hq]));
                assert!(app.world().resource::<FormationSelection>().is_empty());
            }
        }
        let world = app.world_mut();
        let formation = FormationId::new(110);
        assert_eq!(
            world.resource::<FormationSelection>().selected(),
            Some(formation)
        );
        assert_eq!(
            world.resource::<MapSelection>().single_selected_unit(),
            Some(other)
        );
        let state = world.resource::<SimulationResource>().state();
        let expected = player_order_recipients(state, [formation], [other]);
        assert!(expected.contains(&hq) && expected.contains(&other));
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        world
            .get_mut::<Window>(entity)
            .unwrap()
            .set_cursor_position(Some(Vec2::new(1100., 440.)));
        world
            .resource_mut::<MapSelection>()
            .set_hovered(Some(target));
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.press(MouseButton::Right);
        app.update();
        assert_eq!(
            app.world_mut().resource_mut::<CommandQueue>().drain(),
            vec![GameCommand::PlayerOrder {
                unit_ids: expected.clone(),
                target,
                append: false
            }]
        );
        app.insert_resource(crate::toolbar::ActiveMapTool::Redeploy);
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.reset_all();
        mouse.press(MouseButton::Right);
        app.update();
        assert_eq!(
            app.world_mut().resource_mut::<CommandQueue>().drain(),
            vec![GameCommand::Redeploy {
                unit_ids: expected,
                target,
                append: false
            }]
        );
    }

    #[test]
    fn stack_tray_member_click_revalidates_hidden_and_removed_ids() {
        for (id, policy) in [
            (
                UnitId::new(1),
                crate::combat::CombatVisibilityPolicy::for_factions(false, true),
            ),
            (
                UnitId::new(999),
                crate::combat::CombatVisibilityPolicy::default(),
            ),
        ] {
            let simulation = simulation();
            let before = simulation.state().clone();
            let mut app = App::new();
            app.insert_resource(simulation);
            app.insert_resource(policy);
            let mut selection = MapSelection::default();
            selection.select_unit(UnitId::new(3), FactionId::SideA, false);
            app.insert_resource(selection);
            app.init_resource::<ButtonInput<KeyCode>>();
            let mut mouse = ButtonInput::<MouseButton>::default();
            mouse.press(MouseButton::Left);
            app.insert_resource(mouse);
            app.insert_resource(StackTrayState {
                rect: Some(StackTrayRect {
                    min: Vec2::new(400.0, 100.0),
                    max: Vec2::new(740.0, 275.0),
                }),
                rows: vec![id],
                ..default()
            });
            let mut window = Window::default();
            window.resolution.set(1366.0, 768.0);
            window.set_physical_cursor_position(Some(bevy::math::DVec2::new(440.0, 140.0)));
            app.world_mut().spawn((window, PrimaryWindow));
            app.add_systems(Update, select_stack_tray_row);
            app.update();
            release_pointer(&mut app);
            assert_eq!(
                app.world().resource::<MapSelection>().selected_unit(),
                Some(UnitId::new(3))
            );
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
        }
    }

    #[test]
    fn counter_opening_under_cursor_does_not_also_select_a_new_tray_row() {
        let mut app = App::new();
        app.insert_resource(simulation());
        let before = app.world().resource::<SimulationResource>().state().clone();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        app.insert_resource(selection);
        app.init_resource::<ButtonInput<KeyCode>>();
        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Left);
        app.insert_resource(mouse);
        app.insert_resource(StackTrayState {
            rect: Some(StackTrayRect {
                min: Vec2::new(400.0, 100.0),
                max: Vec2::new(740.0, 275.0),
            }),
            rows: vec![UnitId::new(1)],
            group_opened_this_frame: true,
            ..default()
        });
        let mut window = Window::default();
        window.resolution.set(1366.0, 768.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(440.0, 140.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, select_stack_tray_row);
        app.update();
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(UnitId::new(3))
        );
        // The next deliberate click uses the now-established row identity.
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        release_pointer(&mut app);
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(UnitId::new(1))
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn stack_tray_text_metrics_match_manual_hit_regions_at_supported_scales() {
        let mut app = App::new();
        app.add_systems(Startup, setup_selection);
        app.update();
        let mut query = app
            .world_mut()
            .query_filtered::<(&bevy::text::LineHeight, &Node), With<StackTray>>();
        let (line_height, node) = query.single(app.world()).unwrap();
        assert_eq!(
            *line_height,
            bevy::text::LineHeight::Px(STACK_TRAY_ROW_HEIGHT)
        );
        assert_eq!(node.width, px(STACK_TRAY_WIDTH));
        assert_eq!(node.padding.top, px(0.0));
        assert_eq!(node.padding.bottom, px(0.0));

        let logical_height = stack_tray_height(3);
        assert_eq!(logical_height, 175.0);
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            assert_eq!(
                ui.ui_to_screen(Vec2::new(STACK_TRAY_WIDTH, logical_height)),
                Some(Vec2::new(STACK_TRAY_WIDTH * scale, logical_height * scale))
            );
        }
    }

    #[test]
    fn hidden_stack_tray_refreshes_readiness_when_the_same_stack_reopens() {
        let coordinate = MicroHexCoord::new(2, -1);
        let occupants = vec![UnitId::new(3), UnitId::new(9)];
        let mut tray = StackTrayState {
            readiness_coordinate: Some(coordinate),
            readiness_ids: occupants.clone(),
            readiness: "old readiness".to_owned(),
            ..default()
        };
        let mut visibility = Visibility::Visible;
        hide_stack_tray(&mut tray, &mut visibility);
        assert_eq!(visibility, Visibility::Hidden);
        assert!(tray.readiness.is_empty());

        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(UnitId::new(9));
        assert!(stack_readiness_needs_refresh(
            &tray,
            coordinate,
            &occupants,
            &invalidations,
        ));
    }

    #[test]
    fn box_selection_is_applied_only_on_release_and_small_motion_is_a_click() {
        let mut drag = DragSelection {
            start: Some(Vec2::new(10.0, 10.0)),
            current: Some(Vec2::new(30.0, 30.0)),
        };
        let selection = UnitSelection::default();
        assert!(selection.is_empty());
        assert_eq!(
            pointer_release(drag.start.unwrap(), drag.current.unwrap()),
            PointerRelease::Box
        );
        drag.current = Some(Vec2::new(13.0, 12.0));
        assert_eq!(
            pointer_release(drag.start.unwrap(), drag.current.unwrap()),
            PointerRelease::Click
        );

        let start = Vec2::new(20.0, 20.0);
        let end = Vec2::new(30.0, 20.0);
        assert_eq!(
            scaled_pointer_release(
                start,
                end,
                crate::ui_theme::UiScaleContext::new(Vec2::new(1920.0, 1080.0), 1.0),
            ),
            PointerRelease::Box
        );
        assert_eq!(
            scaled_pointer_release(
                start,
                end,
                crate::ui_theme::UiScaleContext::new(Vec2::new(3840.0, 2160.0), 2.0),
            ),
            PointerRelease::Click
        );
    }

    #[test]
    fn drag_threshold_uses_authored_ui_distance_at_supported_viewports() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let start = viewport * 0.25;
            let threshold_end = start + Vec2::X * DRAG_THRESHOLD * scale;
            let beyond_threshold = threshold_end + Vec2::X * 0.1;

            assert_eq!(
                scaled_pointer_release(start, threshold_end, ui),
                PointerRelease::Click
            );
            assert_eq!(
                scaled_pointer_release(start, beyond_threshold, ui),
                PointerRelease::Box
            );
        }
    }

    #[test]
    fn selection_does_not_mutate_authoritative_state() {
        let sim = simulation();
        let before = sim.state().clone();
        let mut selection = MapSelection::default();
        apply_box(
            &mut selection,
            &sim,
            &[UnitId::new(3), UnitId::new(1)],
            SelectionModifiers::default(),
            CombatVisibilityPolicy::default(),
        );
        assert_eq!(sim.state(), &before);
    }

    #[test]
    fn multiple_selection_has_no_single_movement_subject() {
        let mut selected = UnitSelection::default();
        selected.add(UnitId::new(1), FactionId::SideA);
        selected.add(UnitId::new(3), FactionId::SideA);
        assert_eq!(selected.single(), None);
    }

    #[test]
    fn none_is_contextual_while_explicit_tools_keep_their_command_kind() {
        for tool in [
            crate::toolbar::ActiveMapTool::None,
            crate::toolbar::ActiveMapTool::Redeploy,
            crate::toolbar::ActiveMapTool::Move,
            crate::toolbar::ActiveMapTool::Attack,
            crate::toolbar::ActiveMapTool::FrontLineDraw,
            crate::toolbar::ActiveMapTool::FrontLineEdit,
        ] {
            assert_eq!(
                map_tool_owns_movement(tool),
                tool == crate::toolbar::ActiveMapTool::Move
            );
            assert_eq!(
                map_tool_owns_attack(tool),
                tool == crate::toolbar::ActiveMapTool::Attack
            );
            let commands = right_click_commands_for_tool(tool);
            match tool {
                crate::toolbar::ActiveMapTool::ObjectivePick
                | crate::toolbar::ActiveMapTool::OffensiveDraw
                | crate::toolbar::ActiveMapTool::OffensiveEdit
                | crate::toolbar::ActiveMapTool::FallbackDraw
                | crate::toolbar::ActiveMapTool::FrontLineDraw
                | crate::toolbar::ActiveMapTool::FrontLineEdit => assert!(commands.is_empty()),
                crate::toolbar::ActiveMapTool::None => assert!(matches!(
                    commands.as_slice(),
                    [GameCommand::PlayerOrder {
                        unit_ids,
                        target: destination,
                        append: false,
                    }] if unit_ids == &[UnitId::new(1)]
                        && *destination == MicroHexCoord::new(2, 0)
                )),
                crate::toolbar::ActiveMapTool::Attack => {
                    assert!(matches!(
                        commands.as_slice(),
                        [GameCommand::PlayerAttack { attacker_ids, target }]
                            if attacker_ids == &vec![UnitId::new(1)]
                                && *target == MicroHexCoord::new(2, 0)
                    ))
                }
                crate::toolbar::ActiveMapTool::Redeploy => assert!(matches!(
                    commands.as_slice(),
                    [GameCommand::Redeploy { unit_ids, target, append: false }]
                        if unit_ids == &[UnitId::new(1)]
                            && *target == MicroHexCoord::new(2, 0)
                )),
                crate::toolbar::ActiveMapTool::Move => assert!(matches!(
                    commands.as_slice(),
                    [GameCommand::PlayerMove { unit_ids, target, append: false }]
                        if unit_ids == &[UnitId::new(1)]
                            && *target == MicroHexCoord::new(2, 0)
                )),
            }
        }
    }

    #[test]
    fn move_only_preserves_the_sorted_explicit_unit_snapshot_and_append_flag() {
        for append in [false, true] {
            let target = MicroHexCoord::new(-1, 0);
            let mut selection = MapSelection {
                hovered: Some(target),
                ..default()
            };
            selection.select_unit(UnitId::new(3), FactionId::SideA, false);
            selection.select_unit(UnitId::new(1), FactionId::SideA, true);
            let commands = queued_right_click_commands(
                selection,
                simulation(),
                crate::toolbar::ActiveMapTool::Move,
                append.then_some(KeyCode::ShiftLeft),
                false,
            );
            assert_eq!(
                commands,
                vec![GameCommand::PlayerMove {
                    unit_ids: vec![UnitId::new(1), UnitId::new(3)],
                    target,
                    append,
                }]
            );
        }
    }

    #[test]
    fn contextual_battalion_right_click_preserves_replace_and_shift_append_flags() {
        let destination = MicroHexCoord::new(3, 0);
        for (modifier, expected_append) in [
            (None, false),
            (Some(KeyCode::ShiftLeft), true),
            (Some(KeyCode::ShiftRight), true),
        ] {
            let mut selection = MapSelection {
                hovered: Some(destination),
                ..default()
            };
            selection.select_unit(UnitId::new(3), FactionId::SideA, false);

            let commands = queued_right_click_commands(
                selection,
                simulation(),
                crate::toolbar::ActiveMapTool::None,
                modifier,
                false,
            );

            assert!(matches!(
                commands.as_slice(),
                [GameCommand::PlayerOrder {
                    unit_ids,
                    target: queued,
                    append,
                }] if unit_ids == &[UnitId::new(3)]
                    && *queued == destination
                    && *append == expected_append
            ));
        }
    }

    #[test]
    fn contextual_headquarters_shift_right_click_remains_a_move_waypoint_append() {
        let destination = MicroHexCoord::new(3, 0);
        let mut selection = MapSelection {
            hovered: Some(destination),
            ..default()
        };
        selection.select_unit(UnitId::new(1090), FactionId::SideA, false);

        let commands = queued_right_click_commands(
            selection,
            SimulationResource::provisional(),
            crate::toolbar::ActiveMapTool::None,
            Some(KeyCode::ShiftLeft),
            false,
        );

        assert!(matches!(
            commands.as_slice(),
            [GameCommand::PlayerOrder {
                unit_ids,
                target: queued,
                append: true,
            }] if unit_ids == &[UnitId::new(1090)] && *queued == destination
        ));
    }

    #[test]
    fn contextual_multi_selection_queues_stably_sorted_group_advance() {
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(1, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        map_selection.select_unit(UnitId::new(1), FactionId::SideA, true);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.insert_resource(simulation());
        app.insert_resource(crate::toolbar::ActiveMapTool::None);
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        let queued = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert!(
            matches!(queued.as_slice(), [GameCommand::PlayerOrder { unit_ids, append: false, .. }] if unit_ids == &vec![UnitId::new(1), UnitId::new(3)])
        );
    }

    #[test]
    fn contextual_multi_selection_shift_appends_stably_sorted_group_advance() {
        let destination = MicroHexCoord::new(3, 0);
        let mut selection = MapSelection {
            hovered: Some(destination),
            ..default()
        };
        selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        selection.select_unit(UnitId::new(1), FactionId::SideA, true);

        let commands = queued_right_click_commands(
            selection,
            simulation(),
            crate::toolbar::ActiveMapTool::None,
            Some(KeyCode::ShiftRight),
            false,
        );

        assert!(matches!(
            commands.as_slice(),
            [GameCommand::PlayerOrder {
                unit_ids,
                target,
                append: true,
            }] if unit_ids == &vec![UnitId::new(1), UnitId::new(3)]
                && *target == destination
        ));
    }

    #[test]
    fn single_contextual_right_click_queues_advance() {
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(1, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.insert_resource(simulation());
        app.insert_resource(crate::toolbar::ActiveMapTool::None);
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        assert!(!app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn front_line_drawing_blocks_movement_and_attack_input() {
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(1, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        let mut tool = crate::frontline::FrontLineToolState::default();
        tool.activate_for_test(ech_sim::FormationId::new(110), FactionId::SideA);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(tool);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.insert_resource(crate::toolbar::ActiveMapTool::FrontLineDraw);
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn toolbar_pointer_interaction_blocks_normal_and_shift_contextual_orders() {
        for modifier in [None, Some(KeyCode::ShiftLeft)] {
            let mut selection = MapSelection {
                hovered: Some(MicroHexCoord::new(1, 0)),
                ..default()
            };
            selection.select_unit(UnitId::new(3), FactionId::SideA, false);

            assert!(
                queued_right_click_commands(
                    selection,
                    simulation(),
                    crate::toolbar::ActiveMapTool::None,
                    modifier,
                    true,
                )
                .is_empty()
            );
        }
    }

    #[test]
    fn captured_panel_pointer_cannot_issue_an_order_outside_the_panel() {
        let mut app = App::new();
        let mut selection = MapSelection {
            hovered: Some(MicroHexCoord::new(2, 0)),
            ..default()
        };
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        let simulation = simulation();
        let before = simulation.state().clone();
        app.insert_resource(selection);
        app.insert_resource(simulation);
        app.insert_resource(ButtonInput::<KeyCode>::default());
        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Right);
        app.insert_resource(mouse);
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        let mut capture = crate::ui_theme::UiInputCapture::default();
        capture.activate_for_test();
        app.insert_resource(capture);
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1920.0, 1080.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1350.0, 700.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.update();
        assert!(
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    #[ignore = "requires the installed Northern Italy V3 map"]
    fn designer_artillery_context_orders_do_not_march_into_an_active_battle() {
        let map = ech_core::imported_map::ImportedMap::load(std::path::Path::new(
            &std::env::var_os("ECH_V3_ASSET_DIR").unwrap(),
        ))
        .unwrap();
        let rivers = ech_sim::RiverCrossings::from_imported(
            &map.rivers,
            &map.map,
            ech_sim::RiverCrossingRules::v1(),
        )
        .unwrap();
        let mut state = ech_sim::build_artillery_northern_italy_free_play(map.map, rivers).unwrap();
        state
            .prepare_fire_review(ech_sim::FireReview::Compare)
            .unwrap();
        let gun = UnitId::new(1061);
        let side = state.unit_country(gun).unwrap();
        let target = MicroHexCoord::new(1, 2);
        let mut selection = MapSelection {
            hovered: Some(target),
            ..default()
        };
        selection.select_unit(gun, FactionId::SideA, false);
        use crate::toolbar::ActiveMapTool;
        let orders = |tool, destination| {
            let mut selection = selection.clone();
            selection.hovered = Some(destination);
            queued_right_click_commands(
                selection,
                SimulationResource::for_player(state.clone(), FactionId::SideA),
                tool,
                None,
                false,
            )
        };
        // Direct combat is restricted to adjacent targets. The same
        // non-adjacent battle remains a valid indirect order destination.
        let adjacent = state.unit(UnitId::new(2063)).unwrap().position();
        assert!(orders(ActiveMapTool::Attack, target).is_empty());
        assert!(matches!(
            orders(ActiveMapTool::Attack, adjacent).as_slice(),
            [GameCommand::PlayerAttack { .. }]
        ));
        assert!(orders(ActiveMapTool::None, adjacent).is_empty());
        assert!(matches!(
            orders(ActiveMapTool::None, MicroHexCoord::new(0, 2)).as_slice(),
            [GameCommand::PlayerMove { .. }]
        ));
        let commands = orders(ActiveMapTool::None, target);
        assert_eq!(
            commands,
            [GameCommand::AssignArtillery {
                unit_id: gun,
                combat_id: state.active_combat_at(target).unwrap()
            }]
        );
        let start = state.unit(gun).unwrap().position();
        let result = state.apply_country_command(side, &commands[0]).unwrap();
        assert!(matches!(
            result,
            ech_sim::CommandResult::FireSupportRejected(_)
        ));
        state.advance_ticks(16);
        assert!(
            !state.has_player_order(gun)
                && state.engagement_for_unit(gun).is_none()
                && state.unit(gun).unwrap().position() == start,
            "{commands:?} -> {result:?}"
        );
    }

    #[test]
    fn hostile_right_click_queues_attack_instead_of_movement() {
        let simulation = simulation();
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(2, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(simulation);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.insert_resource(crate::toolbar::ActiveMapTool::Attack);
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        let queued = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert!(
            matches!(queued.as_slice(), [GameCommand::PlayerAttack { attacker_ids, target }] if attacker_ids == &vec![UnitId::new(1)] && *target == MicroHexCoord::new(2, 0))
        );
    }

    #[test]
    fn attack_tool_does_not_issue_an_empty_ineligible_command() {
        let simulation = simulation();
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(2, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(simulation);
        app.insert_resource(crate::toolbar::ActiveMapTool::Attack);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn encounter_receipt_keyboard_halt_accepts_an_idle_objective_holder() {
        use ech_sim::{
            CommandResult, FrontLineCommandResult, FrontLineEdge, FrontLineObjectiveRequest,
            FrontLineObjectiveSpec, HexDirection,
        };
        let map = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let mut demo = ech_sim::build_playable_encounter(map.map, Default::default()).unwrap();
        let holder = UnitId::new(1001);
        let position = demo.state.unit(holder).unwrap().position();
        let source = match demo
            .state
            .apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: demo.player_formation,
                edges: vec![FrontLineEdge::new(
                    position,
                    MicroHexCoord::new(1, -3),
                    HexDirection::East,
                )],
            }) {
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => {
                order_id
            }
            other => panic!("expected the encounter defender's frontline, got {other:?}"),
        };
        let preview = demo
            .state
            .preview_frontline_objective(FrontLineObjectiveRequest {
                issuing_faction: FactionId::SideA,
                source,
                execution_source: None,
                objective: FrontLineObjectiveSpec {
                    target: position,
                    ..Default::default()
                },
                relocation_handoffs: Vec::new(),
                offensive_handoff: None,
            })
            .unwrap();
        demo.state
            .apply_command(&GameCommand::SetFrontLineObjective {
                preview: Box::new(preview),
            });
        assert!(
            demo.state
                .objective_for_source(source)
                .unwrap()
                .holders
                .contains(&holder)
        );
        assert!(
            demo.state.order(holder).is_none(),
            "the incumbent never needed to travel"
        );
        let mut selection = MapSelection::default();
        selection.select_unit(holder, FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(demo.state, FactionId::SideA))
            .insert_resource(selection)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<CommandQueue>()
            .init_resource::<crate::simulation::CommandOutcome>()
            .init_resource::<ContextualOrderFeedback>()
            .add_systems(PreUpdate, crate::clock::apply_queued_commands)
            .add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyH);
        app.update();
        assert!(!app.world().resource::<CommandQueue>().is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::simulation::CommandOutcome>()
                .result,
            Some(CommandResult::NoMovementPlan(holder))
        );
        let feedback = app.world().resource::<ContextualOrderFeedback>();
        assert!(
            feedback.message().starts_with("Accepted")
                && feedback.message().contains("no movement plan")
        );
        let objective = app
            .world()
            .resource::<SimulationResource>()
            .state()
            .objective_for_source(source)
            .unwrap();
        assert!(objective.released.contains(&holder) && !objective.holders.contains(&holder));
    }

    #[test]
    fn encounter_receipt_keyboard_halt_without_units_replaces_stale_feedback() {
        let mut app = App::new();
        app.init_resource::<MapSelection>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<CommandQueue>()
            .init_resource::<ContextualOrderFeedback>()
            .add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ContextualOrderFeedback>()
            .set_receipt(
                "Accepted | Halt unit 1001".into(),
                "Issued at tick 0.".into(),
            );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyH);
        app.update();
        let feedback = app.world().resource::<ContextualOrderFeedback>();
        assert_eq!(feedback.message(), "Select a unit to halt.");
        assert!(feedback.receipt_detail().is_empty());
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn battle_keyboard_focus_prevents_halt_orders_and_preserves_selection() {
        let simulation = simulation();
        let before = simulation.state().clone();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(simulation);
        app.insert_resource(selection);
        app.init_resource::<ButtonInput<MouseButton>>();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyH);
        app.insert_resource(keys);
        app.init_resource::<crate::oob_panel::OobPanelState>();
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut capture = crate::ui_theme::UiInputCapture::default();
        capture.set_browser_keyboard(true);
        app.insert_resource(capture);
        app.add_systems(Update, queue_movement_commands);
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(UnitId::new(1))
        );
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .set_browser_keyboard(false);
        app.update();
        assert_eq!(
            app.world_mut().resource_mut::<CommandQueue>().drain(),
            vec![GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(1)
            }]
        );
    }

    #[test]
    fn shift_right_click_queues_waypoint_append() {
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(2, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(3), FactionId::SideA, false);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.insert_resource(crate::toolbar::ActiveMapTool::Move);
        app.init_resource::<CommandQueue>();
        app.init_resource::<ContextualOrderFeedback>();
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1100.0, 500.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, queue_movement_commands);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.update();
        assert_eq!(
            app.world_mut().resource_mut::<CommandQueue>().drain(),
            vec![GameCommand::PlayerMove {
                unit_ids: vec![UnitId::new(3)],
                target: MicroHexCoord::new(2, 0),
                append: true,
            }]
        );
    }

    #[test]
    fn oob_panel_pointer_input_does_not_reach_map_selection() {
        let selection = MapSelection {
            hovered: Some(MicroHexCoord::new(0, 0)),
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(simulation());
        app.insert_resource(selection);
        app.insert_resource(DragSelection::default());
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        let mut window = Window::default();
        window.resolution.set(1280.0, 720.0);
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(200.0, 200.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.add_systems(Update, update_drag_selection_box);

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert!(app.world().resource::<DragSelection>().start.is_none());
    }
    #[test]
    fn ctrl_clicks_pair_only_with_ctrl_and_shift_remains_a_single_gesture() {
        let mut tracker = CounterClickTracker::default();
        let mut mouse = ButtonInput::default();
        let target = CounterClickTarget::Unit(UnitId::new(1090));
        let cursor = Some(Vec2::new(40., 50.));
        for (index, modifiers) in [
            SelectionModifiers {
                control: true,
                shift: false,
            },
            SelectionModifiers {
                control: true,
                shift: false,
            },
            SelectionModifiers {
                control: false,
                shift: true,
            },
            SelectionModifiers::default(),
        ]
        .into_iter()
        .enumerate()
        {
            mouse.clear();
            mouse.press(MouseButton::Left);
            assert!(
                tracker
                    .observe_modified(
                        &mouse,
                        Some(target),
                        cursor,
                        index as f64 * 0.1,
                        modifiers,
                        true
                    )
                    .is_none()
            );
            mouse.clear();
            mouse.release(MouseButton::Left);
            let gesture = tracker
                .observe_modified(
                    &mouse,
                    Some(target),
                    cursor,
                    index as f64 * 0.1 + 0.02,
                    SelectionModifiers::default(),
                    true,
                )
                .unwrap();
            assert_eq!(
                gesture.click,
                if index == 1 {
                    CounterClick::Double
                } else {
                    CounterClick::Single
                }
            );
            assert_eq!(gesture.modifiers, modifiers);
        }
        assert_eq!(
            counter_gesture(&mut tracker, &mut mouse, target, 0.4),
            Some(CounterClick::Double)
        );
    }

    #[test]
    fn cancelled_counter_gestures_cannot_complete_or_resume_double_click() {
        let target = CounterClickTarget::Unit(UnitId::new(1090));
        for cancelled in [false, true] {
            let mut tracker = CounterClickTracker::default();
            let mut mouse = ButtonInput::default();
            counter_gesture(&mut tracker, &mut mouse, target, 1.);
            mouse.clear();
            mouse.press(MouseButton::Left);
            tracker.observe_modified(
                &mouse,
                Some(target),
                Some(Vec2::ZERO),
                1.1,
                SelectionModifiers::default(),
                true,
            );
            mouse.clear();
            tracker.observe_modified(
                &mouse,
                Some(target),
                if cancelled { None } else { Some(Vec2::ZERO) },
                1.11,
                SelectionModifiers::default(),
                cancelled,
            );
            mouse.release(MouseButton::Left);
            assert!(
                tracker
                    .observe_modified(
                        &mouse,
                        Some(target),
                        Some(Vec2::ZERO),
                        1.12,
                        SelectionModifiers::default(),
                        true
                    )
                    .is_none()
            );
            assert_eq!(
                counter_gesture(&mut tracker, &mut mouse, target, 1.2),
                Some(CounterClick::Single)
            );
        }
    }
    #[test]
    fn redeploy_picks_terrain_under_overhanging_counters_only_for_order_gestures() {
        use crate::toolbar::ActiveMapTool::*;
        let mut mouse = ButtonInput::default();
        let mut keys = ButtonInput::default();
        mouse.press(MouseButton::Left);
        assert!(!transport_target(
            Some(&Redeploy),
            Some(&mouse),
            Some(&keys)
        ));
        mouse.reset_all();
        mouse.press(MouseButton::Right);
        assert!(transport_target(Some(&Redeploy), Some(&mouse), Some(&keys)));
        assert!(!transport_target(Some(&None), Some(&mouse), Some(&keys)));
        keys.press(KeyCode::ControlLeft);
        assert!(!transport_target(
            Some(&Redeploy),
            Some(&mouse),
            Some(&keys)
        ));
        keys.reset_all();
        mouse.release(MouseButton::Right);
        assert!(transport_target(Some(&Redeploy), Some(&mouse), Some(&keys)));
    }

    #[test]
    fn ctrl_right_over_terrain_or_counter_never_falls_through_to_orders() {
        use crate::toolbar::ActiveMapTool;
        let modes = [
            ActiveMapTool::None,
            ActiveMapTool::Redeploy,
            ActiveMapTool::Move,
            ActiveMapTool::Attack,
            ActiveMapTool::OffensiveDraw,
            ActiveMapTool::OffensiveEdit,
            ActiveMapTool::FallbackDraw,
            ActiveMapTool::FrontLineDraw,
            ActiveMapTool::FrontLineEdit,
        ];
        for (over_counter, mode) in [false, true]
            .into_iter()
            .flat_map(|over| modes.map(move |mode| (over, mode)))
        {
            let simulation = SimulationResource::provisional();
            let before = simulation.state().clone();
            let mut selection = MapSelection {
                hovered: Some(MicroHexCoord::new(0, 0)),
                ..default()
            };
            selection.select_unit(UnitId::new(1090), FactionId::SideA, false);
            selection.select_unit(UnitId::new(1190), FactionId::SideA, true);
            let ids = selection.units.clone();
            let mut app = App::new();
            app.insert_resource(simulation)
                .insert_resource(mode)
                .insert_resource(selection)
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<crate::oob_panel::OobPanelState>()
                .init_resource::<CommandQueue>()
                .init_resource::<ContextualOrderFeedback>();
            if over_counter {
                let mut capture = crate::ui_theme::UiInputCapture::default();
                capture.capture_pointer();
                app.insert_resource(capture);
                let hover = crate::units::micro_stacks::MicroCounterHover {
                    target: Some(crate::units::micro_stacks::StackFilter::local(
                        MicroHexCoord::new(0, 0),
                        FactionId::SideA,
                    )),
                    ..default()
                };
                app.insert_resource(hover);
            }
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Right);
            app.add_systems(Update, queue_movement_commands);
            app.update();
            assert!(app.world().resource::<CommandQueue>().is_empty());
            assert_eq!(*app.world().resource::<ActiveMapTool>(), mode);
            assert!(
                app.world()
                    .resource::<ContextualOrderFeedback>()
                    .message()
                    .is_empty()
            );
            assert_eq!(app.world().resource::<MapSelection>().units(), &ids);
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
        }
    }
    #[test]
    fn native_double_click_can_complete_in_one_frame_only_at_a_stable_target() {
        use bevy::{
            input::{ButtonState, mouse::MouseButtonInput},
            window::{CursorMoved, WindowEvent},
        };
        for (pairs, excursion, expected) in [(1, false, false), (2, true, false), (2, false, true)]
        {
            let mut app = App::new();
            app.init_resource::<RapidClick>()
                .add_message::<WindowEvent>()
                .add_systems(Update, read_rapid_click);
            let point = Vec2::new(800., 300.);
            let mut window = Window::default();
            window.set_cursor_position(Some(point));
            let window = app.world_mut().spawn((window, PrimaryWindow)).id();
            let moved = |position| {
                WindowEvent::CursorMoved(CursorMoved {
                    window,
                    position,
                    delta: None,
                })
            };
            app.world_mut().write_message(moved(point));
            for i in 0..pairs {
                if i == 1 && excursion {
                    app.world_mut().write_message(moved(point + Vec2::X * 20.));
                    app.world_mut().write_message(moved(point));
                }
                for state in [ButtonState::Pressed, ButtonState::Released] {
                    app.world_mut().write_message(WindowEvent::MouseButtonInput(
                        MouseButtonInput {
                            window,
                            button: MouseButton::Left,
                            state,
                        },
                    ));
                }
            }
            app.update();
            assert_eq!(app.world().resource::<RapidClick>().double, expected);
            app.update();
            assert!(!app.world().resource::<RapidClick>().double);
        }
    }

    #[test]
    fn camera_stamp_cancels_pending_gestures_for_programmatic_motion_and_scale_changes() {
        #[derive(Default, Resource)]
        struct Completed(Vec<CounterClick>);
        fn observe(
            input: SelectionGestureInput,
            mut tracker: Local<CounterClickTracker>,
            mut completed: ResMut<Completed>,
        ) {
            if let Some(click) = input.observe(
                &mut tracker,
                Some(CounterClickTarget::Unit(UnitId::new(1090))),
            ) {
                completed.0.push(click.click);
            }
        }
        let mut app = App::new();
        app.init_resource::<CameraGestureMotion>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<bevy::ui::UiScale>()
            .init_resource::<Completed>()
            .add_systems(PostUpdate, (update_camera_gesture_motion, observe).chain());
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::new(300., 200.)));
        app.world_mut().spawn((window, PrimaryWindow));
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Camera::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();
        // The initial stamp permits an immediate spawn-frame press.
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(!app.world().resource::<CameraGestureMotion>().moving);
        release_pointer(&mut app);
        assert_eq!(
            app.world().resource::<Completed>().0,
            [CounterClick::Single]
        );
        for change in 0..2 {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.press(MouseButton::Left);
            app.update();
            if change == 0 {
                *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
                    GlobalTransform::from_translation(Vec3::new(20., 30., 40.));
            } else {
                app.world_mut().resource_mut::<bevy::ui::UiScale>().0 = 1.25;
            }
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
            app.update();
            assert!(app.world().resource::<CameraGestureMotion>().moving);
            release_pointer(&mut app);
            assert!(!app.world().resource::<CameraGestureMotion>().moving);
            assert_eq!(
                app.world().resource::<Completed>().0,
                [CounterClick::Single],
                "cancelled gesture cannot complete after camera stops"
            );
        }
        // A headless fixture without a camera has no invented movement.
        app.world_mut().despawn(camera);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(!app.world().resource::<CameraGestureMotion>().moving);
        release_pointer(&mut app);
        assert_eq!(
            app.world().resource::<Completed>().0,
            [CounterClick::Single, CounterClick::Single]
        );
    }

    #[test]
    fn camera_motion_cancels_terrain_drag_before_release() {
        let mut app = App::new();
        app.insert_resource(simulation())
            .init_resource::<MapSelection>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ContextualOrderFeedback>()
            .insert_resource(CameraGestureMotion {
                moving: true,
                ..default()
            })
            .insert_resource(DragSelection {
                start: Some(Vec2::ZERO),
                current: Some(Vec2::ZERO),
            })
            .add_systems(Update, resolve_pointer_selection);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        assert!(app.world().resource::<DragSelection>().start.is_none());
        assert!(app.world().resource::<DragSelection>().current.is_none());
        assert!(app.world().resource::<MapSelection>().units().is_empty());
    }
    #[test]
    fn completed_counter_shift_keeps_hq_replacement_and_ctrl_toggle_priority() {
        #[derive(Resource)]
        struct Target(UnitId);
        fn click(
            input: SelectionGestureInput,
            target: Res<Target>,
            simulation: Res<SimulationResource>,
            mut tracker: Local<CounterClickTracker>,
            mut context: SelectionContext,
            mut selection: ResMut<MapSelection>,
            mut inspector: ResMut<crate::operational_ui::InspectorState>,
        ) {
            if let Some(click) =
                input.observe(&mut tracker, Some(CounterClickTarget::Unit(target.0)))
            {
                let headquarters =
                    simulation.unit(target.0).unwrap().role() == UnitRole::Headquarters;
                context.select_physical_unit(
                    target.0,
                    &simulation,
                    CombatVisibilityPolicy::default(),
                    &mut selection,
                    &mut inspector,
                    click.modifiers.counter_unit_action(headquarters),
                );
            }
        }
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(Target(UnitId::new(1090)))
            .init_resource::<MapSelection>()
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<CommandQueue>()
            .add_systems(Update, click);
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::new(300., 200.)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        for (id, control, expected) in [
            (1090, false, vec![1090]),
            (1190, true, vec![1090, 1190]),
            (1090, true, vec![1190]),
            (1001, false, vec![1001, 1190]),
        ] {
            app.world_mut().resource_mut::<Target>().0 = UnitId::new(id);
            let prior = app.world().resource::<MapSelection>().units().clone();
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::ShiftLeft);
            if control {
                keys.press(KeyCode::ControlLeft);
            }
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.press(MouseButton::Left);
            app.update();
            assert_eq!(app.world().resource::<MapSelection>().units(), &prior);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            release_pointer(&mut app);
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .collect::<Vec<_>>(),
                expected.into_iter().map(UnitId::new).collect::<Vec<_>>()
            );
            assert!(
                app.world()
                    .resource::<crate::operational_ui::FormationSelection>()
                    .is_empty()
            );
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }
}
