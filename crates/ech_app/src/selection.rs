use bevy::{prelude::*, transform::TransformSystems, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{FactionId, FormationKind, GameCommand, Unit, UnitId, UnitRole};

use crate::{
    picking::pick_visible_micro_hex,
    simulation::{CommandQueue, SimulationResource},
    terrain::elevation_to_world_height,
    units::unit_world_position,
};

const DRAG_THRESHOLD: f32 = 6.0;
const STACK_TRAY_WIDTH: f32 = 220.0;
const STACK_TRAY_HEADER_HEIGHT: f32 = 26.0;
const STACK_TRAY_ROW_HEIGHT: f32 = 25.0;
const STACK_TRAY_OFFSET: Vec2 = Vec2::new(42.0, -24.0);

pub(crate) struct MapSelectionPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct SelectionResolved;

impl Plugin for MapSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapSelection>()
            .init_resource::<DragSelection>()
            .init_resource::<StackTrayState>()
            .add_systems(Startup, setup_selection)
            .add_systems(
                PostUpdate,
                (
                    select_stack_tray_row,
                    update_hovered_hex,
                    update_pointer_selection,
                    update_stack_tray,
                )
                    .chain()
                    .after(TransformSystems::Propagate)
                    .in_set(SelectionResolved),
            )
            .add_systems(
                PostUpdate,
                (queue_movement_commands, update_selection_readout)
                    .chain()
                    .after(SelectionResolved),
            );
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
}

impl MapSelection {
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

    #[cfg(test)]
    pub(crate) fn set_hovered(&mut self, coordinate: Option<MicroHexCoord>) {
        self.hovered = coordinate;
    }

    pub(crate) fn select_unit(&mut self, id: UnitId, faction: FactionId, additive: bool) {
        if additive {
            self.units.add(id, faction);
        } else {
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
            self.units.replace_many(candidates);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Resource)]
struct DragSelection {
    start: Option<Vec2>,
    current: Option<Vec2>,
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

#[derive(Clone, Debug, Default, Resource)]
struct StackTrayState {
    rect: Option<StackTrayRect>,
    rows: Vec<UnitId>,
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

fn cursor_over_ui(
    cursor: Option<Vec2>,
    width: f32,
    height: f32,
    panel: &crate::oob_panel::OobPanelState,
    stack_tray: Option<&StackTrayState>,
) -> bool {
    crate::operational_ui::cursor_over_operational_ui(cursor, width, height, panel)
        || cursor.is_some_and(|point| {
            stack_tray
                .and_then(|tray| tray.rect)
                .is_some_and(|rect| rect.contains(point))
        })
}

fn apply_click(selection: &mut MapSelection, simulation: &SimulationResource, additive: bool) {
    let coordinate = selection.hovered;
    let occupant = coordinate.and_then(|coordinate| {
        let occupants = simulation.state().occupants_at(coordinate);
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
        stack_visible_unit(simulation, occupants, &selection.units)
    });
    selection.selected = coordinate;
    match occupant.and_then(|id| simulation.unit(id).map(|unit| (id, unit.faction()))) {
        Some((id, faction)) if additive => {
            selection.units.toggle(id, faction);
        }
        Some((id, faction)) => selection.units.replace(id, faction),
        None if !additive => selection.units.clear(),
        None => {}
    }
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
    additive: bool,
) {
    selection.select_units(ids, simulation, additive);
}

#[derive(Component)]
struct SelectionReadout;

#[derive(Component)]
struct SelectionBox;

fn setup_selection(mut commands: Commands) {
    commands.spawn((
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
    ));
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
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgba(0.025, 0.035, 0.05, 0.94)),
        Node {
            position_type: PositionType::Absolute,
            width: px(STACK_TRAY_WIDTH),
            padding: UiRect::all(px(6.0)),
            ..default()
        },
        Visibility::Hidden,
        StackTray,
    ));
}

fn select_stack_tray_row(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    tray: Res<StackTrayState>,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
    mut inspector: Option<ResMut<crate::operational_ui::InspectorState>>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Some(cursor) = windows.single().ok().and_then(Window::cursor_position) else {
        return;
    };
    let Some(row) = tray
        .rect
        .and_then(|rect| rect.row_at(cursor, tray.rows.len()))
    else {
        return;
    };
    let Some(unit_id) = tray.rows.get(row).copied() else {
        return;
    };
    let Some(unit) = simulation.unit(unit_id) else {
        return;
    };
    selection.selected = Some(unit.position());
    selection.units.replace(unit_id, unit.faction());
    if let Some(inspector) = inspector.as_deref_mut() {
        inspector.focus_unit();
    }
}

fn update_stack_tray(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut tray: ResMut<StackTrayState>,
    mut displays: Query<(&mut Text, &mut Node, &mut Visibility), With<StackTray>>,
) {
    let Ok((mut text, mut node, mut visibility)) = displays.single_mut() else {
        return;
    };
    let Some(coordinate) = selection.selected else {
        tray.rect = None;
        tray.rows.clear();
        *visibility = Visibility::Hidden;
        return;
    };
    let occupants = simulation.state().occupants_at(coordinate);
    if occupants.len() < 2 {
        tray.rect = None;
        tray.rows.clear();
        *visibility = Visibility::Hidden;
        return;
    }
    let Some((window, (camera, camera_transform))) =
        windows.single().ok().zip(cameras.single().ok())
    else {
        return;
    };
    let Some(representative) = occupants.last().and_then(|id| simulation.unit(*id)) else {
        return;
    };
    let Some(world_position) = unit_world_position(representative, simulation.state()) else {
        return;
    };
    let Ok(projected) = camera.world_to_viewport(camera_transform, world_position) else {
        tray.rect = None;
        *visibility = Visibility::Hidden;
        return;
    };

    let height = STACK_TRAY_HEADER_HEIGHT + occupants.len() as f32 * STACK_TRAY_ROW_HEIGHT;
    let left = (projected.x + STACK_TRAY_OFFSET.x).clamp(0.0, window.width() - STACK_TRAY_WIDTH);
    let top = (projected.y + STACK_TRAY_OFFSET.y).clamp(0.0, window.height() - height);
    let rect = StackTrayRect {
        min: Vec2::new(left, top),
        max: Vec2::new(left + STACK_TRAY_WIDTH, top + height),
    };
    let rows = occupants.iter().rev().copied().collect::<Vec<_>>();
    let mut output = format!("STACK {}\n", rows.len());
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
            "{selected} {}  [{}]\n",
            unit.technical_label(),
            stack_tray_symbol(unit, simulation.state())
        ));
    }
    if text.as_str() != output {
        **text = output;
    }
    node.left = px(left);
    node.top = px(top);
    node.height = px(height);
    tray.rect = Some(rect);
    tray.rows = rows;
    *visibility = Visibility::Visible;
}

fn stack_tray_symbol(unit: &Unit, state: &ech_sim::GameState) -> &'static str {
    match unit.role() {
        UnitRole::Battalion => "INF II",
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

fn update_hovered_hex(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    stack_tray: Option<Res<StackTrayState>>,
    combat_capture: Option<Res<crate::combat::CombatPointerCapture>>,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
) {
    let hovered = windows.single().ok().zip(cameras.single().ok()).and_then(
        |(window, (camera, camera_transform))| {
            let cursor = window.cursor_position()?;
            if combat_capture
                .as_deref()
                .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
            {
                return None;
            }
            if cursor_over_ui(
                Some(cursor),
                window.width(),
                window.height(),
                &panel,
                stack_tray.as_deref(),
            ) {
                return None;
            }
            let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
            pick_visible_micro_hex(ray.origin, *ray.direction, &simulation)
        },
    );
    if selection.hovered != hovered {
        selection.hovered = hovered;
    }
}

#[allow(clippy::too_many_arguments)]
fn update_pointer_selection(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    stack_tray: Option<Res<StackTrayState>>,
    combat_capture: Option<Res<crate::combat::CombatPointerCapture>>,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
    mut drag: ResMut<DragSelection>,
    mut boxes: Query<(&mut Node, &mut Visibility), With<SelectionBox>>,
    mut inspector: Option<ResMut<crate::operational_ui::InspectorState>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.cursor_position();
    let over_ui = combat_capture
        .as_deref()
        .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
        || cursor_over_ui(
            cursor,
            window.width(),
            window.height(),
            &panel,
            stack_tray.as_deref(),
        );
    if mouse.just_pressed(MouseButton::Left) && !over_ui {
        drag.start = cursor;
        drag.current = cursor;
    }
    if mouse.pressed(MouseButton::Left) && drag.start.is_some() {
        drag.current = cursor;
    }

    if let Ok((mut node, mut visibility)) = boxes.single_mut() {
        if let (Some(start), Some(current)) = (drag.start, drag.current)
            && pointer_release(start, current) == PointerRelease::Box
        {
            let min = start.min(current);
            let max = start.max(current);
            node.left = px(min.x);
            node.top = px(min.y);
            node.width = px(max.x - min.x);
            node.height = px(max.y - min.y);
            *visibility = Visibility::Visible;
        } else {
            *visibility = Visibility::Hidden;
        }
    }

    if !mouse.just_released(MouseButton::Left) {
        return;
    }
    let (Some(start), Some(end)) = (drag.start.take(), drag.current.take().or(cursor)) else {
        return;
    };
    if let Ok((_, mut visibility)) = boxes.single_mut() {
        *visibility = Visibility::Hidden;
    }
    let additive = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    match pointer_release(start, end) {
        PointerRelease::Click => {
            apply_click(&mut selection, &simulation, additive);
            if let Some(inspector) = inspector.as_deref_mut() {
                inspector.focus_unit();
            }
        }
        PointerRelease::Box => {
            let Ok((camera, camera_transform)) = cameras.single() else {
                return;
            };
            let min = start.min(end);
            let max = start.max(end);
            let ids = simulation
                .state()
                .units()
                .filter_map(|unit| {
                    let position = unit_world_position(unit, simulation.state())?;
                    let projected = camera.world_to_viewport(camera_transform, position).ok()?;
                    (projected.x >= min.x
                        && projected.x <= max.x
                        && projected.y >= min.y
                        && projected.y <= max.y)
                        .then_some(unit.id())
                })
                .collect::<Vec<_>>();
            apply_box(&mut selection, &simulation, &ids, additive);
            if let Some(inspector) = inspector.as_deref_mut() {
                inspector.focus_unit();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn queue_movement_commands(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    stack_tray: Option<Res<StackTrayState>>,
    combat_capture: Option<Res<crate::combat::CombatPointerCapture>>,
    selection: Res<MapSelection>,
    simulation: Option<Res<SimulationResource>>,
    mut queue: ResMut<CommandQueue>,
) {
    if mouse.just_pressed(MouseButton::Right) {
        let blocked = combat_capture
            .as_deref()
            .is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
            || windows.single().ok().is_some_and(|window| {
                cursor_over_ui(
                    window.cursor_position(),
                    window.width(),
                    window.height(),
                    &panel,
                    stack_tray.as_deref(),
                )
            });
        if !blocked && let Some(destination) = selection.hovered {
            if selection.units.is_empty() {
                return;
            }
            let append =
                keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
            let hostile_target = simulation.as_deref().is_some_and(|simulation| {
                let selected_faction = selection.units.faction();
                simulation
                    .state()
                    .occupants_at(destination)
                    .first()
                    .and_then(|id| simulation.unit(*id))
                    .is_some_and(|unit| Some(unit.faction()) != selected_faction)
            });
            queue.push(if hostile_target {
                GameCommand::IssueAttackOrder {
                    attacker_ids: selection.units.iter().collect(),
                    target: destination,
                }
            } else if let Some(unit_id) = selection.single_selected_unit() {
                if append {
                    GameCommand::AppendMovementWaypoint {
                        unit_id,
                        destination,
                    }
                } else {
                    GameCommand::ReplaceMovementPlan {
                        unit_id,
                        destination,
                    }
                }
            } else {
                GameCommand::IssueGroupAreaMove {
                    unit_ids: selection.units.iter().collect(),
                    target: destination,
                    append,
                }
            });
        }
    }
    if keyboard.just_pressed(KeyCode::KeyH) {
        for unit_id in selection.units.iter() {
            queue.push(GameCommand::ClearMovementPlan { unit_id });
        }
    }
}

fn update_selection_readout(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut readouts: Query<&mut Text, With<SelectionReadout>>,
) {
    if !selection.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    let elevation = selection
        .selected
        .and_then(|selected| simulation.tile(selected))
        .map(|tile| elevation_to_world_height(tile.elevation()));
    **text = selection_readout(selection.selected, elevation);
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
mod tests {
    use super::*;
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{GameState, MovementProfile, Unit};

    fn simulation() -> SimulationResource {
        let mut map = MicroHexMap::new();
        for coordinate in [
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, 0),
            MicroHexCoord::new(2, 0),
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
        apply_click(&mut selection, &sim, true);
        assert!(selection.units.contains(UnitId::new(3)));
        apply_click(&mut selection, &sim, true);
        assert!(selection.units.is_empty());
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

        apply_click(&mut selection, &simulation, false);
        assert_eq!(selection.single_selected_unit(), Some(UnitId::new(1)));
        apply_click(&mut selection, &simulation, false);
        assert_eq!(selection.single_selected_unit(), Some(UnitId::new(3)));
        apply_click(&mut selection, &simulation, false);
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
            false,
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
    fn multi_selection_right_click_queues_group_movement_command() {
        let mut map_selection = MapSelection {
            hovered: Some(MicroHexCoord::new(1, 0)),
            ..default()
        };
        map_selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        map_selection.select_unit(UnitId::new(3), FactionId::SideA, true);
        let mut app = App::new();
        app.insert_resource(map_selection);
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(crate::oob_panel::OobPanelState::default());
        app.init_resource::<CommandQueue>();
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
            matches!(queued.as_slice(), [GameCommand::IssueGroupAreaMove { unit_ids, append: false, .. }] if unit_ids == &vec![UnitId::new(1), UnitId::new(3)])
        );
    }

    #[test]
    fn single_selection_right_click_still_queues_movement() {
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
        app.init_resource::<CommandQueue>();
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
        app.init_resource::<CommandQueue>();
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
            matches!(queued.as_slice(), [GameCommand::IssueAttackOrder { attacker_ids, target }] if attacker_ids == &vec![UnitId::new(1)] && *target == MicroHexCoord::new(2, 0))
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
        app.init_resource::<CommandQueue>();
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
            vec![GameCommand::AppendMovementWaypoint {
                unit_id: UnitId::new(3),
                destination: MicroHexCoord::new(2, 0),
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
        app.add_systems(Update, update_pointer_selection);

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(app.world().resource::<MapSelection>().units().is_empty());
    }
}
