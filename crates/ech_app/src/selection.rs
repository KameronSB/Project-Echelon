use bevy::{prelude::*, transform::TransformSystems, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{FactionId, GameCommand, UnitId};

use crate::{
    picking::pick_visible_micro_hex,
    simulation::{CommandQueue, SimulationResource},
    terrain::elevation_to_world_height,
    units::unit_world_position,
};

const DRAG_THRESHOLD: f32 = 6.0;

pub(crate) struct MapSelectionPlugin;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct SelectionResolved;

impl Plugin for MapSelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapSelection>()
            .init_resource::<DragSelection>()
            .add_systems(Startup, setup_selection)
            .add_systems(
                PostUpdate,
                (update_hovered_hex, update_pointer_selection)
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
) -> bool {
    crate::operational_ui::cursor_over_operational_ui(cursor, width, height, panel)
}

fn apply_click(selection: &mut MapSelection, simulation: &SimulationResource, additive: bool) {
    selection.selected = selection.hovered;
    let occupant = selection
        .hovered
        .and_then(|coord| simulation.state().occupant_at(coord));
    match occupant.and_then(|id| simulation.unit(id).map(|unit| (id, unit.faction()))) {
        Some((id, faction)) if additive => {
            selection.units.toggle(id, faction);
        }
        Some((id, faction)) => selection.units.replace(id, faction),
        None if !additive => selection.units.clear(),
        None => {}
    }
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
}

fn update_hovered_hex(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
) {
    let hovered = windows.single().ok().zip(cameras.single().ok()).and_then(
        |(window, (camera, camera_transform))| {
            let cursor = window.cursor_position()?;
            if cursor_over_ui(Some(cursor), window.width(), window.height(), &panel) {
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
    let over_ui = cursor_over_ui(cursor, window.width(), window.height(), &panel);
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

fn queue_movement_commands(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    panel: Res<crate::oob_panel::OobPanelState>,
    selection: Res<MapSelection>,
    mut queue: ResMut<CommandQueue>,
) {
    let Some(unit_id) = selection.single_selected_unit() else {
        return;
    };
    if mouse.just_pressed(MouseButton::Right) {
        let blocked = windows.single().ok().is_some_and(|window| {
            cursor_over_ui(
                window.cursor_position(),
                window.width(),
                window.height(),
                &panel,
            )
        });
        if !blocked && let Some(destination) = selection.hovered {
            let append =
                keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
            queue.push(if append {
                GameCommand::AppendMovementWaypoint {
                    unit_id,
                    destination,
                }
            } else {
                GameCommand::ReplaceMovementPlan {
                    unit_id,
                    destination,
                }
            });
        }
    }
    if keyboard.just_pressed(KeyCode::KeyH) {
        queue.push(GameCommand::ClearMovementPlan { unit_id });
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
    fn multi_selection_right_click_queues_no_movement_command() {
        let mut map_selection = MapSelection::default();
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
        assert!(app.world().resource::<CommandQueue>().is_empty());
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
