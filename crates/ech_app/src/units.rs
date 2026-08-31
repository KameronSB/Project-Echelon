use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use ech_sim::{FactionId, FormationKind, GameState, Unit, UnitId, UnitRole};

use crate::{
    map_layout::micro_hex_center_xz,
    selection::{MapSelection, SelectionResolved},
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

const BATTALION_MARKER_WIDTH: f32 = 1.2;
const BATTALION_MARKER_DEPTH: f32 = 0.9;
const HQ_MARKER_WIDTH: f32 = 0.9;
const HQ_MARKER_DEPTH: f32 = 0.9;
const UNIT_MARKER_HEIGHT: f32 = 0.22;
const UNIT_MARKER_CLEARANCE: f32 = 0.11;
const COUNTER_MARKING_RAISE: f32 = 0.02;
const SYMBOL_STROKE_WIDTH: f32 = 0.06;

#[derive(Clone, Copy, Debug, PartialEq)]
struct CounterRegion {
    min: Vec2,
    max: Vec2,
}

impl CounterRegion {
    const fn overlaps(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }

    const fn contains(self, other: Self) -> bool {
        self.min.x <= other.min.x
            && self.max.x >= other.max.x
            && self.min.y <= other.min.y
            && self.max.y >= other.max.y
    }
}

const INFANTRY_ROLE_REGION: CounterRegion = CounterRegion {
    min: Vec2::new(-0.42, -0.34),
    max: Vec2::new(0.42, 0.34),
};
const HEADQUARTERS_ROLE_REGION: CounterRegion = CounterRegion {
    min: Vec2::new(-0.45, -0.04),
    max: Vec2::new(0.41, 0.35),
};
const ECHELON_REGION: CounterRegion = CounterRegion {
    min: Vec2::new(-0.35, -0.41),
    max: Vec2::new(0.35, -0.13),
};
const BATTALION_ECHELON_REGION: CounterRegion = CounterRegion {
    min: Vec2::new(-0.13, -0.33),
    max: Vec2::new(0.13, -0.17),
};
const STACK_BADGE_REGION: CounterRegion = CounterRegion {
    min: Vec2::new(0.42, 0.25),
    max: Vec2::new(0.57, 0.42),
};

pub(crate) struct UnitPresentationPlugin;

impl Plugin for UnitPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_unit_presentation)
            .add_systems(
                PostUpdate,
                (
                    sync_unit_markers,
                    sync_stack_badges,
                    apply_unit_highlighting,
                    update_selected_unit_readout,
                )
                    .chain()
                    .after(SelectionResolved),
            );
    }
}

/// Presentation reference to one authoritative unit.
///
/// Position, faction, and gameplay data remain in `ech_sim::GameState`.
#[derive(Clone, Copy, Debug, Component, Eq, PartialEq)]
struct UnitMarker(UnitId);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CounterRoleSymbol {
    Infantry,
    Headquarters,
}

#[derive(Component)]
#[allow(dead_code)] // Semantic marker queried by presentation diagnostics and tests.
struct CounterRoleMark(CounterRoleSymbol);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CounterEchelon {
    Battalion,
    Regiment,
    Brigade,
    Division,
    Corps,
    Army,
}

impl CounterEchelon {
    const fn for_formation(kind: FormationKind) -> Option<Self> {
        match kind {
            FormationKind::BattalionFormation => Some(Self::Battalion),
            FormationKind::Regiment => Some(Self::Regiment),
            FormationKind::Brigade => Some(Self::Brigade),
            FormationKind::Division => Some(Self::Division),
            FormationKind::ArmyCorps => Some(Self::Corps),
            FormationKind::Army => Some(Self::Army),
            FormationKind::Force | FormationKind::ArmyGroup | FormationKind::AdHocGroup => None,
        }
    }
}

#[derive(Component)]
#[allow(dead_code)] // Semantic marker queried by presentation diagnostics and tests.
struct CounterEchelonMark(CounterEchelon);

#[derive(Component)]
struct StackCountMark(UnitId);

#[derive(Component)]
struct StackBadgeBacking(UnitId);

#[derive(Resource)]
struct CounterSymbolMeshes {
    infantry: Handle<Mesh>,
    headquarters: Handle<Mesh>,
    battalion: Handle<Mesh>,
    regiment: Handle<Mesh>,
    division: Handle<Mesh>,
}

impl CounterSymbolMeshes {
    fn role(&self, role: CounterRoleSymbol) -> Handle<Mesh> {
        match role {
            CounterRoleSymbol::Infantry => self.infantry.clone(),
            CounterRoleSymbol::Headquarters => self.headquarters.clone(),
        }
    }

    fn echelon(&self, echelon: CounterEchelon) -> Option<Handle<Mesh>> {
        match echelon {
            CounterEchelon::Battalion => Some(self.battalion.clone()),
            CounterEchelon::Regiment => Some(self.regiment.clone()),
            CounterEchelon::Division => Some(self.division.clone()),
            CounterEchelon::Brigade | CounterEchelon::Corps | CounterEchelon::Army => None,
        }
    }
}

#[derive(Resource)]
struct UnitMaterials {
    side_a: Handle<StandardMaterial>,
    side_b: Handle<StandardMaterial>,
    side_a_hq: Handle<StandardMaterial>,
    side_b_hq: Handle<StandardMaterial>,
    selected: Handle<StandardMaterial>,
}

impl UnitMaterials {
    fn for_unit(&self, faction: FactionId, role: UnitRole) -> Handle<StandardMaterial> {
        match (faction, role) {
            (FactionId::SideA, UnitRole::Battalion) => self.side_a.clone(),
            (FactionId::SideB, UnitRole::Battalion) => self.side_b.clone(),
            (FactionId::SideA, UnitRole::Headquarters) => self.side_a_hq.clone(),
            (FactionId::SideB, UnitRole::Headquarters) => self.side_b_hq.clone(),
        }
    }
}

#[derive(Component)]
struct SelectedUnitReadout;

fn setup_unit_presentation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    simulation: Res<SimulationResource>,
) {
    debug_assert!(!HEADQUARTERS_ROLE_REGION.overlaps(ECHELON_REGION));
    debug_assert!(INFANTRY_ROLE_REGION.contains(BATTALION_ECHELON_REGION));
    debug_assert!(!INFANTRY_ROLE_REGION.overlaps(STACK_BADGE_REGION));
    debug_assert!(!HEADQUARTERS_ROLE_REGION.overlaps(STACK_BADGE_REGION));
    debug_assert!(!ECHELON_REGION.overlaps(STACK_BADGE_REGION));
    let battalion_marker_mesh = meshes.add(Cuboid::new(
        BATTALION_MARKER_WIDTH,
        UNIT_MARKER_HEIGHT,
        BATTALION_MARKER_DEPTH,
    ));
    let headquarters_marker_mesh = meshes.add(Cuboid::new(
        HQ_MARKER_WIDTH,
        UNIT_MARKER_HEIGHT,
        HQ_MARKER_DEPTH,
    ));
    let symbol_meshes = CounterSymbolMeshes {
        infantry: meshes.add(stroke_symbol_mesh(&[
            (Vec2::new(-0.42, -0.34), Vec2::new(0.42, 0.34)),
            (Vec2::new(-0.42, 0.34), Vec2::new(0.42, -0.34)),
        ])),
        headquarters: meshes.add(stroke_symbol_mesh(&[
            (Vec2::new(-0.34, -0.01), Vec2::new(-0.34, 0.32)),
            (Vec2::new(-0.34, 0.15), Vec2::new(-0.06, 0.15)),
            (Vec2::new(-0.06, -0.01), Vec2::new(-0.06, 0.32)),
            (Vec2::new(0.07, -0.01), Vec2::new(0.07, 0.32)),
            (Vec2::new(0.07, 0.32), Vec2::new(0.35, 0.32)),
            (Vec2::new(0.35, 0.32), Vec2::new(0.35, 0.0)),
            (Vec2::new(0.35, 0.0), Vec2::new(0.07, 0.0)),
            // The tail points toward the visual lower-right at the default
            // camera orientation; keeping it geometric avoids font rotation.
            (Vec2::new(0.25, -0.07), Vec2::new(0.41, 0.06)),
        ])),
        battalion: meshes.add(echelon_mesh(CounterEchelon::Battalion)),
        regiment: meshes.add(echelon_mesh(CounterEchelon::Regiment)),
        division: meshes.add(echelon_mesh(CounterEchelon::Division)),
    };
    let marking_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.96, 0.9),
        unlit: true,
        ..default()
    });
    let badge_text_material = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        unlit: true,
        ..default()
    });
    let badge_backing_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.92, 0.82),
        unlit: true,
        ..default()
    });
    let unit_materials = UnitMaterials {
        side_a: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.4, 0.92),
            unlit: true,
            ..default()
        }),
        side_b: materials.add(StandardMaterial {
            base_color: Color::srgb(0.88, 0.2, 0.16),
            unlit: true,
            ..default()
        }),
        side_a_hq: materials.add(StandardMaterial {
            base_color: Color::srgb(0.35, 0.72, 1.0),
            unlit: true,
            ..default()
        }),
        side_b_hq: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.48, 0.35),
            unlit: true,
            ..default()
        }),
        selected: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.86, 0.12),
            unlit: true,
            ..default()
        }),
    };

    for unit in simulation.state().units() {
        let Some(position) = unit_world_position(unit, simulation.state()) else {
            error!(
                "authoritative unit {} has no matching map tile; marker was not spawned",
                unit.id()
            );
            continue;
        };
        let Some((role, echelon)) = counter_symbols(unit, simulation.state()) else {
            error!(
                "authoritative unit {} has no represented formation",
                unit.id()
            );
            continue;
        };
        let mut marker = commands.spawn((
            Name::new(format!("Provisional unit {}", unit.technical_label())),
            Mesh3d(match unit.role() {
                UnitRole::Battalion => battalion_marker_mesh.clone(),
                UnitRole::Headquarters => headquarters_marker_mesh.clone(),
            }),
            MeshMaterial3d(unit_materials.for_unit(unit.faction(), unit.role())),
            Transform::from_translation(position),
            UnitMarker(unit.id()),
        ));
        marker.with_children(|parent| {
            let symbol_scale = match unit.role() {
                UnitRole::Battalion => Vec3::ONE,
                UnitRole::Headquarters => Vec3::splat(0.78),
            };
            parent.spawn((
                Name::new(format!("Counter role {role:?}")),
                Mesh3d(symbol_meshes.role(role)),
                MeshMaterial3d(marking_material.clone()),
                Transform::from_xyz(0.0, UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE, 0.0)
                    .with_scale(symbol_scale),
                CounterRoleMark(role),
            ));
            if let Some(mesh) = symbol_meshes.echelon(echelon) {
                parent.spawn((
                    Name::new(format!("Counter echelon {echelon:?}")),
                    Mesh3d(mesh),
                    MeshMaterial3d(marking_material.clone()),
                    Transform::from_xyz(
                        0.0,
                        UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE * 1.5,
                        0.0,
                    )
                    .with_scale(symbol_scale),
                    CounterEchelonMark(echelon),
                ));
            }
            parent.spawn((
                Name::new("Stack load/capacity badge"),
                Mesh3d(meshes.add(stack_badge_mesh(2, 4))),
                MeshMaterial3d(badge_text_material.clone()),
                Transform::from_xyz(
                    0.0,
                    UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE * 3.0,
                    0.0,
                ),
                Visibility::Hidden,
                StackCountMark(unit.id()),
            ));
            parent.spawn((
                Name::new("Stack badge high-contrast backing"),
                Mesh3d(meshes.add(Cuboid::new(0.28, 0.015, 0.19))),
                MeshMaterial3d(badge_backing_material.clone()),
                Transform::from_xyz(0.49, UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE, 0.34),
                Visibility::Hidden,
                StackBadgeBacking(unit.id()),
            ));
        });
    }

    commands.insert_resource(symbol_meshes);
    commands.insert_resource(unit_materials);
    commands.spawn((
        Name::new("Selected unit readout"),
        Text::new(selected_unit_readout(None, 0, None)),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(54),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        SelectedUnitReadout,
    ));
}

fn counter_symbols(unit: &Unit, state: &GameState) -> Option<(CounterRoleSymbol, CounterEchelon)> {
    let formation = match unit.role() {
        UnitRole::Battalion => state.oob().battalion_formation_for_unit(unit.id()),
        UnitRole::Headquarters => state.oob().hq_formation_for_unit(unit.id()),
    }?;
    let role = match unit.role() {
        UnitRole::Battalion => CounterRoleSymbol::Infantry,
        UnitRole::Headquarters => CounterRoleSymbol::Headquarters,
    };
    Some((role, CounterEchelon::for_formation(formation.kind())?))
}

fn echelon_mesh(echelon: CounterEchelon) -> Mesh {
    let region = if echelon == CounterEchelon::Battalion {
        BATTALION_ECHELON_REGION
    } else {
        ECHELON_REGION
    };
    let y0 = region.min.y + 0.03;
    let y1 = region.max.y - 0.02;
    let segments = match echelon {
        CounterEchelon::Battalion => vec![
            (Vec2::new(-0.10, y0), Vec2::new(-0.10, y1)),
            (Vec2::new(0.10, y0), Vec2::new(0.10, y1)),
        ],
        CounterEchelon::Regiment => vec![
            (Vec2::new(-0.17, y0), Vec2::new(-0.17, y1)),
            (Vec2::new(0.0, y0), Vec2::new(0.0, y1)),
            (Vec2::new(0.17, y0), Vec2::new(0.17, y1)),
        ],
        CounterEchelon::Division => vec![
            (Vec2::new(-0.25, y0), Vec2::new(-0.03, y1)),
            (Vec2::new(-0.25, y1), Vec2::new(-0.03, y0)),
            (Vec2::new(0.03, y0), Vec2::new(0.25, y1)),
            (Vec2::new(0.03, y1), Vec2::new(0.25, y0)),
        ],
        // Higher-level mappings are centralized here for later on-map counters.
        CounterEchelon::Brigade => vec![
            (Vec2::new(-0.13, y0), Vec2::new(0.13, y1)),
            (Vec2::new(-0.13, y1), Vec2::new(0.13, y0)),
        ],
        CounterEchelon::Corps => (0..3)
            .flat_map(|index| {
                let x = -0.25 + index as f32 * 0.25;
                [
                    (Vec2::new(x - 0.10, y0), Vec2::new(x + 0.10, y1)),
                    (Vec2::new(x - 0.10, y1), Vec2::new(x + 0.10, y0)),
                ]
            })
            .collect(),
        CounterEchelon::Army => (0..4)
            .flat_map(|index| {
                let x = -0.29 + index as f32 * 0.20;
                [
                    (Vec2::new(x - 0.07, y0), Vec2::new(x + 0.07, y1)),
                    (Vec2::new(x - 0.07, y1), Vec2::new(x + 0.07, y0)),
                ]
            })
            .collect(),
    };
    stroke_symbol_mesh(&segments)
}

fn stack_badge_mesh(load: u16, capacity: u16) -> Mesh {
    let left = STACK_BADGE_REGION.min.x + 0.02;
    let right = STACK_BADGE_REGION.max.x - 0.01;
    let top = STACK_BADGE_REGION.min.y + 0.02;
    let bottom = STACK_BADGE_REGION.max.y - 0.02;
    let digit_width = (right - left) * 0.32;
    let mut segments = seven_segment_digit(load, left, top, digit_width, bottom);
    segments.push((
        Vec2::new(left + digit_width * 1.2, bottom),
        Vec2::new(left + digit_width * 1.65, top),
    ));
    segments.extend(seven_segment_digit(
        capacity,
        left + digit_width * 1.85,
        top,
        digit_width,
        bottom,
    ));
    stroke_symbol_mesh(&segments)
}

fn seven_segment_digit(
    digit: u16,
    left: f32,
    top: f32,
    width: f32,
    bottom: f32,
) -> Vec<(Vec2, Vec2)> {
    let middle = (top + bottom) * 0.5;
    let a = (Vec2::new(left, top), Vec2::new(left + width, top));
    let b = (
        Vec2::new(left + width, top),
        Vec2::new(left + width, middle),
    );
    let c = (
        Vec2::new(left + width, middle),
        Vec2::new(left + width, bottom),
    );
    let d = (Vec2::new(left, bottom), Vec2::new(left + width, bottom));
    let e = (Vec2::new(left, middle), Vec2::new(left, bottom));
    let f = (Vec2::new(left, top), Vec2::new(left, middle));
    let g = (Vec2::new(left, middle), Vec2::new(left + width, middle));
    let all = [a, b, c, d, e, f, g];
    let enabled: &[usize] = match digit {
        0 => &[0, 1, 2, 3, 4, 5],
        1 => &[1, 2],
        2 => &[0, 1, 6, 4, 3],
        3 => &[0, 1, 6, 2, 3],
        4 => &[5, 6, 1, 2],
        _ => &[],
    };
    enabled
        .iter()
        .filter_map(|&index| all.get(index).copied())
        .collect()
}

fn stroke_symbol_mesh(segments: &[(Vec2, Vec2)]) -> Mesh {
    let mut positions = Vec::with_capacity(segments.len() * 4);
    let mut indices = Vec::with_capacity(segments.len() * 6);
    for &(from, to) in segments {
        let direction = (to - from).normalize_or_zero();
        let side = Vec2::new(-direction.y, direction.x) * SYMBOL_STROKE_WIDTH * 0.5;
        let Ok(base) = u32::try_from(positions.len()) else {
            break;
        };
        for point in [from - side, from + side, to + side, to - side] {
            positions.push([point.x, 0.0, point.y]);
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

pub(crate) fn unit_world_position(unit: &Unit, state: &GameState) -> Option<Vec3> {
    if !unit.is_on_map() {
        return None;
    }
    let tile = state.map().get(unit.position())?;
    let center = micro_hex_center_xz(unit.position());
    let top = elevation_to_world_height(tile.elevation());
    Some(Vec3::new(
        center.x,
        top + UNIT_MARKER_CLEARANCE + UNIT_MARKER_HEIGHT * 0.5,
        center.y,
    ))
}

fn visible_stack_unit(
    state: &GameState,
    selection: &MapSelection,
    coordinate: ech_core::MicroHexCoord,
) -> Option<UnitId> {
    let mut occupants = state.occupants_at(coordinate).to_vec();
    occupants.sort_unstable_by_key(|id| {
        let unit = state.unit(*id);
        let selected = !selection.units().contains(*id);
        let primary = selection.selected_unit() != Some(*id);
        let headquarters = unit.is_some_and(|unit| unit.role() == UnitRole::Headquarters);
        (selected, primary, headquarters, *id)
    });
    occupants.first().copied()
}

fn is_stack_representative(unit: &Unit, state: &GameState, selection: &MapSelection) -> bool {
    visible_stack_unit(state, selection, unit.position()) == Some(unit.id())
}

/// Snaps each unit marker's transform to its authoritative position.
///
/// Movement changes the authoritative coordinate only when a route edge
/// completes; this system reads that coordinate and sets the marker's world
/// transform. Snapping (no interpolation) is deliberate for this milestone.
fn sync_unit_markers(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    mut markers: Query<(&UnitMarker, &mut Transform, &mut Visibility)>,
) {
    if !simulation.is_changed() && !selection.is_changed() {
        return;
    }
    for (marker, mut transform, mut visibility) in &mut markers {
        let Some(unit) = simulation.unit(marker.0) else {
            continue;
        };
        let Some(position) = unit_world_position(unit, simulation.state()) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        if transform.translation != position {
            transform.translation = position;
        }
        *visibility = if is_stack_representative(unit, simulation.state(), &selection) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn sync_stack_badges(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut badges: Query<(&StackCountMark, &mut Mesh3d, &mut Visibility)>,
    mut backings: Query<(&StackBadgeBacking, &mut Visibility), Without<StackCountMark>>,
) {
    if !simulation.is_changed() && !selection.is_changed() {
        return;
    }
    for (badge, mesh, mut visibility) in &mut badges {
        let Some(unit) = simulation.unit(badge.0) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let occupants = simulation.state().occupants_at(unit.position());
        let is_top =
            visible_stack_unit(simulation.state(), &selection, unit.position()) == Some(badge.0);
        if !is_top || occupants.len() < 2 {
            *visibility = Visibility::Hidden;
            continue;
        }
        if let Some(mut existing) = meshes.get_mut(&mesh.0) {
            *existing = stack_badge_mesh(
                simulation.state().stack_load(unit.position()).value(),
                simulation.state().stack_capacity(unit.position()).value(),
            );
        }
        *visibility = Visibility::Visible;
    }
    for (backing, mut visibility) in &mut backings {
        *visibility = if simulation.unit(backing.0).is_some_and(|unit| {
            simulation.state().occupants_at(unit.position()).len() > 1
                && visible_stack_unit(simulation.state(), &selection, unit.position())
                    == Some(backing.0)
        }) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn apply_unit_highlighting(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    unit_materials: Res<UnitMaterials>,
    mut markers: Query<(&UnitMarker, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !selection.is_changed() && !unit_materials.is_changed() {
        return;
    }

    for (marker, mut material) in &mut markers {
        let stack_selected = simulation.unit(marker.0).is_some_and(|unit| {
            simulation
                .state()
                .occupants_at(unit.position())
                .iter()
                .any(|id| selection.units().contains(*id))
        });
        let desired = if stack_selected {
            unit_materials.selected.clone()
        } else if let Some(unit) = simulation.unit(marker.0) {
            unit_materials.for_unit(unit.faction(), unit.role())
        } else {
            continue;
        };
        if material.0 != desired {
            material.0 = desired;
        }
    }
}

fn update_selected_unit_readout(
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    mut readouts: Query<&mut Text, With<SelectedUnitReadout>>,
) {
    if !selection.is_changed() {
        return;
    }
    let Ok(mut text) = readouts.single_mut() else {
        return;
    };
    let selected = selection.selected_unit().and_then(|id| simulation.unit(id));
    **text = selected_unit_readout(
        selected,
        selection.units().len(),
        selection.units().faction(),
    );
}

fn selected_unit_readout(
    unit: Option<&Unit>,
    count: usize,
    selection_faction: Option<FactionId>,
) -> String {
    let Some(unit) = unit else {
        return "Selected unit: none\nFaction: --\nMicro hex: --".to_owned();
    };
    let position = unit.position();
    format!(
        "Selected unit: {}\nSelected count: {count}\nFaction: {}\nMicro hex: q={}, r={}",
        unit.technical_label(),
        selection_faction.unwrap_or(unit.faction()),
        position.q(),
        position.r()
    )
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        FactionId, GameState, MovementProfile, Unit, UnitId, build_provisional_scenario,
    };

    use super::{
        BATTALION_ECHELON_REGION, BATTALION_MARKER_DEPTH, BATTALION_MARKER_WIDTH,
        COUNTER_MARKING_RAISE, CounterEchelon, CounterRoleSymbol, ECHELON_REGION,
        HEADQUARTERS_ROLE_REGION, INFANTRY_ROLE_REGION, STACK_BADGE_REGION, UNIT_MARKER_CLEARANCE,
        UNIT_MARKER_HEIGHT, counter_symbols, selected_unit_readout, unit_world_position,
    };
    use crate::{map_layout::micro_hex_center_xz, terrain::elevation_to_world_height};
    use crate::{selection::MapSelection, simulation::SimulationResource};

    fn state_and_unit(elevation: Elevation) -> (GameState, Unit) {
        let coordinate = MicroHexCoord::new(-4, 7);
        let mut map = MicroHexMap::new();
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Hills,
            elevation,
            true,
        ))
        .unwrap();
        let unit = Unit::new(
            UnitId::new(1001),
            FactionId::SideA,
            "A-01",
            coordinate,
            MovementProfile::ProvisionalGround,
        );
        let mut state = GameState::new(map);
        state.insert_unit(unit.clone()).unwrap();
        (state, unit)
    }

    #[test]
    fn unit_presentation_height_includes_authoritative_terrain_elevation() {
        let elevation = Elevation::new(115);
        let (state, unit) = state_and_unit(elevation);

        let position = unit_world_position(&unit, &state).unwrap();
        let center = micro_hex_center_xz(unit.position());

        assert_eq!(position.x, center.x);
        assert_eq!(position.z, center.y);
        assert_eq!(
            position.y,
            elevation_to_world_height(elevation) + UNIT_MARKER_CLEARANCE + UNIT_MARKER_HEIGHT * 0.5
        );
    }

    #[test]
    fn stacked_counters_share_one_centred_physical_position() {
        let elevation = Elevation::new(40);
        let (mut state, lower) = state_and_unit(elevation);
        let upper = Unit::new(
            UnitId::new(1002),
            FactionId::SideA,
            "A-02",
            lower.position(),
            MovementProfile::ProvisionalGround,
        );
        state.insert_unit(upper.clone()).unwrap();

        let lower_position = unit_world_position(&lower, &state).unwrap();
        let upper_position = unit_world_position(&upper, &state).unwrap();
        assert_eq!(lower_position, upper_position);
        assert_eq!(
            state.occupants_at(lower.position()),
            [lower.id(), upper.id()]
        );
        let selection = MapSelection::default();
        assert!(super::is_stack_representative(&lower, &state, &selection));
        assert!(!super::is_stack_representative(&upper, &state, &selection));
    }

    #[test]
    fn selected_unit_readout_contains_only_current_authoritative_fields() {
        let (_, unit) = state_and_unit(Elevation::new(35));

        assert_eq!(
            selected_unit_readout(Some(&unit), 1, Some(FactionId::SideA)),
            "Selected unit: A-01\nSelected count: 1\nFaction: A\nMicro hex: q=-4, r=7"
        );
        assert_eq!(
            selected_unit_readout(None, 0, None),
            "Selected unit: none\nFaction: --\nMicro hex: --"
        );
    }

    #[test]
    fn non_spatial_formations_do_not_create_bevy_entities() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let formation_count = state.oob().formations().count();
        let unit_count = state.units().len();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.update();
        let marker_count = app
            .world_mut()
            .query::<&super::UnitMarker>()
            .iter(app.world())
            .count();
        assert_eq!(marker_count, unit_count);
        assert!(formation_count > marker_count);
    }

    #[test]
    fn provisional_counters_use_role_driven_markings() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let battalions = state
            .units()
            .filter(|unit| unit.role() == ech_sim::UnitRole::Battalion)
            .count();
        let headquarters = state
            .units()
            .filter(|unit| unit.role() == ech_sim::UnitRole::Headquarters)
            .count();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.update();

        let role_marks = app
            .world_mut()
            .query::<&super::CounterRoleMark>()
            .iter(app.world())
            .map(|mark| mark.0)
            .collect::<Vec<_>>();
        let echelon_marks = app
            .world_mut()
            .query::<&super::CounterEchelonMark>()
            .iter(app.world())
            .map(|mark| mark.0)
            .collect::<Vec<_>>();
        assert_eq!(
            role_marks
                .iter()
                .filter(|&&role| role == super::CounterRoleSymbol::Infantry)
                .count(),
            battalions
        );
        assert_eq!(
            role_marks
                .iter()
                .filter(|&&role| role == super::CounterRoleSymbol::Headquarters)
                .count(),
            headquarters
        );
        assert_eq!(
            echelon_marks
                .iter()
                .filter(|&&echelon| echelon == super::CounterEchelon::Battalion)
                .count(),
            battalions
        );
        assert_eq!(
            echelon_marks
                .iter()
                .filter(|&&echelon| echelon == super::CounterEchelon::Regiment)
                .count(),
            2
        );
        assert_eq!(
            echelon_marks
                .iter()
                .filter(|&&echelon| echelon == super::CounterEchelon::Division)
                .count(),
            2
        );

        let role_handles = app
            .world_mut()
            .query::<(&super::CounterRoleMark, &Mesh3d)>()
            .iter(app.world())
            .map(|(mark, mesh)| (mark.0, mesh.0.clone()))
            .collect::<Vec<_>>();
        let infantry_handle = role_handles
            .iter()
            .find(|(role, _)| *role == CounterRoleSymbol::Infantry)
            .unwrap()
            .1
            .clone();
        assert!(
            role_handles
                .iter()
                .filter(|(role, _)| *role == CounterRoleSymbol::Infantry)
                .all(|(_, handle)| *handle == infantry_handle)
        );
        let raised_marks = app
            .world_mut()
            .query_filtered::<&Transform, Or<(
                With<super::CounterRoleMark>,
                With<super::CounterEchelonMark>,
            )>>()
            .iter(app.world())
            .all(|transform| {
                transform.translation.y >= UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE
            });
        assert!(raised_marks);
    }

    #[test]
    fn authoritative_relationships_derive_role_and_echelon_separately() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        assert_eq!(
            counter_symbols(state.unit(UnitId::new(1001)).unwrap(), &state),
            Some((CounterRoleSymbol::Infantry, CounterEchelon::Battalion))
        );
        assert_eq!(
            counter_symbols(state.unit(UnitId::new(1190)).unwrap(), &state),
            Some((CounterRoleSymbol::Headquarters, CounterEchelon::Regiment))
        );
        assert_eq!(
            counter_symbols(state.unit(UnitId::new(1090)).unwrap(), &state),
            Some((CounterRoleSymbol::Headquarters, CounterEchelon::Division))
        );
    }

    #[test]
    fn battalion_echelon_fits_inside_infantry_x_and_avoids_stack_badge() {
        assert!(INFANTRY_ROLE_REGION.contains(BATTALION_ECHELON_REGION));
        assert!(INFANTRY_ROLE_REGION.overlaps(BATTALION_ECHELON_REGION));
        assert!(!HEADQUARTERS_ROLE_REGION.overlaps(ECHELON_REGION));
        assert!(!STACK_BADGE_REGION.overlaps(INFANTRY_ROLE_REGION));
        assert!(!STACK_BADGE_REGION.overlaps(HEADQUARTERS_ROLE_REGION));
        assert!(!STACK_BADGE_REGION.overlaps(ECHELON_REGION));
        const { assert!(BATTALION_MARKER_WIDTH >= 1.2) };
        const { assert!(BATTALION_MARKER_DEPTH >= 0.9) };
    }

    #[test]
    fn unit_highlighting_is_idle_until_selection_changes() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(MapSelection::default());
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(Update, super::apply_unit_highlighting);
        app.update();
        app.world_mut().clear_trackers();
        app.update();
        let unchanged = app
            .world_mut()
            .query_filtered::<Entity, Changed<MeshMaterial3d<StandardMaterial>>>()
            .iter(app.world())
            .count();
        assert_eq!(unchanged, 0);

        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        app.update();
        let selected_material = app
            .world()
            .resource::<super::UnitMaterials>()
            .selected
            .clone();
        let selected_marker_material = app
            .world_mut()
            .query::<(&super::UnitMarker, &MeshMaterial3d<StandardMaterial>)>()
            .iter(app.world())
            .find_map(|(marker, material)| {
                (marker.0 == UnitId::new(1001)).then_some(material.0.clone())
            })
            .unwrap();
        assert_eq!(selected_marker_material, selected_material);
    }
}
