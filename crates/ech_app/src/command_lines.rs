use crate::session::SessionAppExt;
use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ech_core::MicroHexCoord;
use ech_sim::{FormationId, FormationKind, GameState, OrderOfBattle, SimTick, UnitId, UnitRole};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::micro_hex_center_xz,
    operational_ui::{FormationSelection, InspectorFocus, InspectorState},
    selection::{MapSelection, SelectionResolved},
    simulation::{PresentationInvalidations, SimulationResource},
    terrain::elevation_to_world_height,
};

const DASH_LENGTH: f32 = 0.18;
const GAP_LENGTH: f32 = 0.11;
const LINE_WIDTH: f32 = 0.045;
const TERRAIN_CLEARANCE: f32 = 0.38;
const HQ_CLEARANCE: f32 = 0.58;
const BATTALION_CLEARANCE: f32 = 0.78;

pub(crate) struct CommandLinesPlugin;

impl Plugin for CommandLinesPlugin {
    fn build(&self, app: &mut App) {
        app.session_asset::<CommandLineMaterial>();
        app.init_session_resource::<CommandLineCache>()
            .init_session_resource::<CommandLineLayer>()
            .add_session_systems(Startup, setup_command_line_material)
            .add_session_systems(PostUpdate, update_command_lines.after(SelectionResolved));
    }
}

#[derive(Component)]
struct CommandLineOverlay;

#[derive(Resource)]
struct CommandLineMaterial(Handle<StandardMaterial>);

#[derive(Default, Resource)]
struct CommandLineLayer {
    managed: ManagedMeshLayer,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct CommandLineStamp {
    hq: Option<UnitId>,
    formation: Option<FormationId>,
    positions: Vec<(UnitId, MicroHexCoord)>,
}

#[derive(Default, Resource)]
struct CommandLineCache {
    stamp: Option<CommandLineStamp>,
    target_units: Vec<UnitId>,
    target_formation: Option<FormationId>,
    operational_revision: u64,
    oob_version: u64,
    dependency_positions: BTreeMap<UnitId, Option<MicroHexCoord>>,
    rebuild_count: u64,
    #[cfg(test)]
    roster_rebuild_count: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct CommandLineMeshData {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl CommandLineMeshData {
    #[cfg(test)]
    fn is_valid(&self) -> bool {
        !self.positions.is_empty()
            && self.normals.len() == self.positions.len()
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

fn setup_command_line_material(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(CommandLineMaterial(materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.9, 0.38),
        unlit: true,
        cull_mode: None,
        ..default()
    })));
}

#[allow(clippy::too_many_arguments)]
fn update_command_lines(
    mut commands: Commands,
    selection: Res<MapSelection>,
    formation_selection: Res<FormationSelection>,
    inspector: Res<InspectorState>,
    simulation: Res<SimulationResource>,
    invalidations: Res<PresentationInvalidations>,
    material: Res<CommandLineMaterial>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut cache: ResMut<CommandLineCache>,
    mut layer: ResMut<CommandLineLayer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut layer_query: Query<&mut Visibility, With<CommandLineOverlay>>,
    overview: Option<Res<crate::overview::Overview>>,
    visibility: Option<Res<crate::combat::CombatVisibilityPolicy>>,
) {
    let state = simulation.state();
    let (mut hq, mut formation) =
        command_line_subject(state, &selection, &formation_selection, inspector.focus());
    // Keep only links whose physical endpoints are actually shown. The
    // formations view keeps HQ counters but replaces individual Battalions.
    if overview.as_deref().is_some_and(|v| {
        v.enabled
            || (v.formations() && !formation.is_some_and(|id| reports_via_headquarters(state, id)))
    }) || formation
        .and_then(|id| state.oob().formation(id))
        .is_some_and(|record| {
            !simulation.can_command_faction(record.faction())
                || visibility
                    .as_deref()
                    .is_some_and(|policy| !policy.permits(record.faction()))
        })
    {
        (hq, formation) = (None, None);
    }
    if !refresh_command_line_cache(
        state,
        simulation.oob_version(),
        hq,
        formation,
        &invalidations,
        &mut cache,
    ) {
        return;
    }

    if let Some(id) = formation
        && let Some(materials) = materials.as_mut()
        && let Some(mut entry) = materials.get_mut(&material.0)
    {
        entry.base_color = crate::military::accent(id);
    }
    let geometry = build_command_line_geometry(state, hq, &cache.target_units);
    update_command_line_layer(
        &mut commands,
        &mut layer,
        &mut meshes,
        &mut layer_query,
        geometry,
        material.0.clone(),
    );
}

fn refresh_command_line_cache(
    state: &GameState,
    oob_version: u64,
    hq: Option<UnitId>,
    formation: Option<FormationId>,
    invalidations: &PresentationInvalidations,
    cache: &mut CommandLineCache,
) -> bool {
    let operational_revision = state.operational_membership_revision();
    let roster_changed = cache.target_formation != formation
        || cache.operational_revision != operational_revision
        || cache.oob_version != oob_version;
    if roster_changed {
        cache.target_units = formation
            .map(|formation| command_line_target_unit_ids(state, formation))
            .unwrap_or_default();
        cache.target_units.sort_unstable();
        cache.target_units.dedup();
        cache.target_formation = formation;
        cache.operational_revision = operational_revision;
        cache.oob_version = oob_version;
        #[cfg(test)]
        {
            cache.roster_rebuild_count = cache.roster_rebuild_count.saturating_add(1);
        }
    }

    let subject_changed = cache
        .stamp
        .as_ref()
        .is_none_or(|stamp| stamp.hq != hq || stamp.formation != formation);
    let relevant_position_changed = invalidations.changed_units().iter().any(|unit_id| {
        let relevant = Some(*unit_id) == hq || cache.target_units.binary_search(unit_id).is_ok();
        relevant
            && cache.dependency_positions.get(unit_id).copied().flatten()
                != command_line_unit_position(state, *unit_id)
    });
    if !roster_changed && !subject_changed && !relevant_position_changed {
        return false;
    }

    let dependency_ids = hq
        .into_iter()
        .chain(cache.target_units.iter().copied())
        .collect::<Vec<_>>();
    cache.dependency_positions = dependency_ids
        .iter()
        .copied()
        .map(|unit_id| (unit_id, command_line_unit_position(state, unit_id)))
        .collect();
    let stamp = CommandLineStamp {
        hq,
        formation,
        positions: cache
            .dependency_positions
            .iter()
            .filter_map(|(unit_id, position)| position.map(|position| (*unit_id, position)))
            .collect(),
    };
    if cache.stamp.as_ref() == Some(&stamp) {
        return false;
    }
    cache.stamp = Some(stamp);
    cache.rebuild_count = cache.rebuild_count.saturating_add(1);
    true
}

fn command_line_unit_position(state: &GameState, unit_id: UnitId) -> Option<MicroHexCoord> {
    state
        .unit(unit_id)
        .filter(|unit| unit.is_on_map())
        .map(ech_sim::Unit::position)
}

fn command_line_subject(
    state: &GameState,
    selection: &MapSelection,
    formation_selection: &FormationSelection,
    focus: InspectorFocus,
) -> (Option<UnitId>, Option<FormationId>) {
    let oob = state.oob();
    let record = match focus {
        InspectorFocus::Unit => selection
            .single_selected_unit()
            .and_then(|unit_id| {
                state
                    .unit(unit_id)
                    .filter(|unit| unit.role() == UnitRole::Headquarters)
                    .map(|_| unit_id)
            })
            .and_then(|unit_id| oob.hq_formation_for_unit(unit_id)),
        InspectorFocus::Formation => formation_selection
            .selected()
            .and_then(|formation| oob.formation(formation)),
        // A geographical browse scope is not a command formation.
        InspectorFocus::Local => None,
    };
    record.map_or((None, None), |record| {
        let hq = if record.kind() == FormationKind::ArmyCorps {
            record.hq_unit()
        } else {
            oob.command_node_formation(record.id())
                .and_then(ech_sim::FormationRecord::hq_unit)
        };
        (hq, Some(record.id()))
    })
}

fn reports_via_headquarters(state: &GameState, command: FormationId) -> bool {
    state.oob().formation(command).is_some_and(|record| {
        record.kind() == FormationKind::ArmyCorps
            || record.kind() == FormationKind::Army
            || (record.capabilities().is_independently_commandable()
                && !record.capabilities().can_execute_operations())
    })
}

fn command_line_target_unit_ids(state: &GameState, command: FormationId) -> Vec<UnitId> {
    if reports_via_headquarters(state, command) {
        return direct_subordinate_hq_ids(state.oob(), command, state.clock().elapsed());
    }
    reporting_battalion_ids(state.oob(), command, state.clock().elapsed())
}

fn direct_subordinate_hq_ids(
    oob: &OrderOfBattle,
    command: FormationId,
    tick: SimTick,
) -> Vec<UnitId> {
    let mut headquarters = oob
        .effective_children(command, tick)
        .into_iter()
        .filter(|record| record.is_active())
        .filter(|record| record.capabilities().is_independently_commandable())
        .filter_map(ech_sim::FormationRecord::hq_unit)
        .collect::<Vec<_>>();
    headquarters.sort_unstable();
    headquarters.dedup();
    headquarters
}

fn reporting_battalion_ids(
    oob: &OrderOfBattle,
    command: FormationId,
    tick: SimTick,
) -> Vec<UnitId> {
    oob.effective_descendant_unit_ids(command, tick)
}

fn build_command_line_geometry(
    state: &GameState,
    hq: Option<UnitId>,
    target_units: &[UnitId],
) -> CommandLineMeshData {
    let mut geometry = CommandLineMeshData::default();
    let Some(hq) = hq.and_then(|unit_id| state.unit(unit_id).filter(|unit| unit.is_on_map()))
    else {
        return geometry;
    };
    // Several headquarters can share a physical stack. Keep every target in
    // the roster and invalidate on every move, but draw that connection once.
    let mut destinations = BTreeSet::new();
    for &target_id in target_units {
        let Some(target) = state.unit(target_id).filter(|unit| unit.is_on_map()) else {
            continue;
        };
        if !destinations.insert(target.position()) {
            continue;
        }
        let Some(height) = terrain_clear_height(state, hq.position(), target.position()) else {
            continue;
        };
        let start_xz = micro_hex_center_xz(hq.position());
        let end_xz = micro_hex_center_xz(target.position());
        append_dashed_line(
            Vec3::new(start_xz.x, height, start_xz.y),
            Vec3::new(end_xz.x, height, end_xz.y),
            HQ_CLEARANCE,
            match target.role() {
                UnitRole::Headquarters => HQ_CLEARANCE,
                UnitRole::Battalion => BATTALION_CLEARANCE,
            },
            &mut geometry,
        );
    }
    geometry
}

fn terrain_clear_height(
    state: &GameState,
    start: MicroHexCoord,
    end: MicroHexCoord,
) -> Option<f32> {
    start
        .line_to(end)
        .filter_map(|coordinate| state.map().get(coordinate))
        .map(|tile| elevation_to_world_height(tile.elevation()))
        .reduce(f32::max)
        .map(|height| height + TERRAIN_CLEARANCE)
}

fn append_dashed_line(
    start: Vec3,
    end: Vec3,
    start_clearance: f32,
    end_clearance: f32,
    geometry: &mut CommandLineMeshData,
) {
    let delta = end - start;
    let length = delta.length();
    if length <= start_clearance + end_clearance {
        return;
    }
    let direction = delta / length;
    let side = Vec3::new(-direction.z, 0.0, direction.x) * LINE_WIDTH * 0.5;
    let effective_start = start + direction * start_clearance;
    let effective_length = length - start_clearance - end_clearance;
    let stride = DASH_LENGTH + GAP_LENGTH;
    let mut travelled = 0.0;
    while travelled < effective_length {
        let dash_end = (travelled + DASH_LENGTH).min(effective_length);
        push_dash(
            effective_start + direction * travelled,
            effective_start + direction * dash_end,
            side,
            geometry,
        );
        travelled += stride;
    }
}

fn push_dash(start: Vec3, end: Vec3, side: Vec3, geometry: &mut CommandLineMeshData) {
    let Ok(base) = u32::try_from(geometry.positions.len()) else {
        return;
    };
    geometry.positions.extend([
        (start - side).to_array(),
        (start + side).to_array(),
        (end + side).to_array(),
        (end - side).to_array(),
    ]);
    geometry.normals.extend([[0.0, 1.0, 0.0]; 4]);
    geometry
        .indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[allow(clippy::too_many_arguments)]
fn update_command_line_layer(
    commands: &mut Commands,
    layer: &mut CommandLineLayer,
    meshes: &mut Assets<Mesh>,
    query: &mut Query<&mut Visibility, With<CommandLineOverlay>>,
    geometry: CommandLineMeshData,
    material: Handle<StandardMaterial>,
) {
    match layer.managed.apply(geometry.into_geometry(), meshes) {
        ManagedMeshChange::None => {}
        ManagedMeshChange::Hide(entity) => {
            if let Ok(mut visibility) = query.get_mut(entity) {
                *visibility = Visibility::Hidden;
            }
        }
        ManagedMeshChange::Show(entity) => {
            if let Ok(mut visibility) = query.get_mut(entity) {
                *visibility = Visibility::Visible;
            }
        }
        ManagedMeshChange::Spawn(handle) => {
            let entity = commands
                .spawn((
                    Name::new("Selected command relationships"),
                    Mesh3d(handle.clone()),
                    bevy::light::NotShadowCaster,
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    CommandLineOverlay,
                ))
                .id();
            layer.managed.set_entity(entity);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use ech_core::{MicroHexCoord, SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{FormationId, UnitId, build_provisional_scenario};

    use super::{
        BATTALION_CLEARANCE, CommandLineCache, CommandLineMeshData, DASH_LENGTH, HQ_CLEARANCE,
        append_dashed_line, build_command_line_geometry, command_line_subject,
        command_line_target_unit_ids, refresh_command_line_cache, reporting_battalion_ids,
        terrain_clear_height,
    };
    use crate::operational_ui::{FormationSelection, InspectorFocus};
    use crate::selection::MapSelection;
    use crate::simulation::PresentationInvalidations;

    fn scenario() -> ech_sim::GameState {
        build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap()
    }

    fn corps_scenario() -> (ech_sim::GameState, FormationId, UnitId) {
        let mut state = scenario();
        let result = state.apply_command(&ech_sim::GameCommand::CreateCorps {
            issuing_faction: ech_sim::FactionId::SideA,
            subordinate_formations: [110, 130, 140, 115, 112].map(FormationId::new).to_vec(),
        });
        let ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id,
            headquarters_unit,
            ..
        }) = result
        else {
            panic!("{result:?}");
        };
        (state, corps_id, headquarters_unit)
    }

    #[test]
    fn formation_hq_links_only_its_reporting_manoeuvre_battalions() {
        let state = scenario();
        assert_eq!(
            reporting_battalion_ids(state.oob(), FormationId::new(112), state.clock().elapsed()),
            vec![UnitId::new(1010), UnitId::new(1011), UnitId::new(1012)]
        );
        assert_eq!(
            reporting_battalion_ids(state.oob(), FormationId::new(110), state.clock().elapsed()),
            (1001..=1009).map(UnitId::new).collect::<Vec<_>>()
        );
    }

    #[test]
    fn corps_links_its_own_hq_to_direct_effective_command_headquarters() {
        let (state, corps, hq) = corps_scenario();
        assert!(super::reports_via_headquarters(&state, corps));
        assert!(!super::reports_via_headquarters(
            &state,
            FormationId::new(110)
        ));
        assert_eq!(
            command_line_target_unit_ids(&state, corps),
            vec![
                UnitId::new(1090),
                UnitId::new(1190),
                UnitId::new(1290),
                UnitId::new(1490),
                UnitId::new(1590),
            ]
        );

        let mut formation_selection = FormationSelection::default();
        formation_selection.select(corps);
        assert_eq!(
            command_line_subject(
                &state,
                &MapSelection::default(),
                &formation_selection,
                InspectorFocus::Formation,
            ),
            (Some(hq), Some(corps))
        );
    }

    #[test]
    fn command_links_are_batched_deterministic_and_trimmed_from_counters() {
        let state = scenario();
        let targets = [UnitId::new(1003), UnitId::new(1004)];
        let first = build_command_line_geometry(&state, Some(UnitId::new(1190)), &targets);
        let second = build_command_line_geometry(&state, Some(UnitId::new(1190)), &targets);
        assert_eq!(first, second);
        let repeated = build_command_line_geometry(
            &state,
            Some(UnitId::new(1190)),
            &[targets[0], targets[1], targets[0]],
        );
        assert_eq!(first, repeated);
        assert!(first.is_valid());
        assert_eq!(first.indices.len() % 6, 0);
    }

    #[test]
    fn dashed_line_clearances_leave_both_counter_footprints() {
        let mut geometry = CommandLineMeshData::default();
        append_dashed_line(
            Vec3::ZERO,
            Vec3::new(4.0, 0.0, 0.0),
            HQ_CLEARANCE,
            BATTALION_CLEARANCE,
            &mut geometry,
        );
        assert!(geometry.is_valid());
        assert!(geometry.positions[0][0] >= HQ_CLEARANCE);
        let furthest = geometry
            .positions
            .iter()
            .map(|position| position[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(furthest <= 4.0 - BATTALION_CLEARANCE + f32::EPSILON);
        const { assert!(DASH_LENGTH > 0.0) };
    }

    #[test]
    fn command_link_height_clears_every_intervening_tile() {
        let state = scenario();
        let start = state.unit(UnitId::new(1190)).unwrap().position();
        let end = state.unit(UnitId::new(1003)).unwrap().position();
        let height = terrain_clear_height(&state, start, end).unwrap();
        for coordinate in start.line_to(end) {
            let tile = state.map().get(coordinate).unwrap();
            assert!(height > crate::terrain::elevation_to_world_height(tile.elevation()));
        }
    }

    #[test]
    fn tick_only_and_unrelated_changes_do_not_refresh_reporting_roster_or_geometry() {
        let mut state = scenario();
        let formation = FormationId::new(112);
        let hq = Some(UnitId::new(1190));
        let mut cache = CommandLineCache::default();

        assert!(refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &PresentationInvalidations::default(),
            &mut cache,
        ));
        assert_eq!(cache.roster_rebuild_count, 1);
        assert_eq!(cache.rebuild_count, 1);
        let initial_stamp = cache.stamp.clone();

        state.advance_one_tick();
        assert!(!refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &PresentationInvalidations::default(),
            &mut cache,
        ));
        assert_eq!(cache.roster_rebuild_count, 1);
        assert_eq!(cache.rebuild_count, 1);

        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(UnitId::new(2001));
        assert!(!refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &invalidations,
            &mut cache,
        ));
        assert_eq!(cache.roster_rebuild_count, 1);
        assert_eq!(cache.rebuild_count, 1);
        assert_eq!(cache.stamp, initial_stamp);
    }

    #[test]
    fn corps_cache_ignores_non_endpoint_invalidations_without_rebuilding_its_roster() {
        let (state, formation, headquarters) = corps_scenario();
        let hq = Some(headquarters);
        let mut cache = CommandLineCache::default();

        assert!(refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &PresentationInvalidations::default(),
            &mut cache,
        ));
        assert_eq!(
            cache.target_units,
            vec![
                UnitId::new(1090),
                UnitId::new(1190),
                UnitId::new(1290),
                UnitId::new(1490),
                UnitId::new(1590),
            ]
        );
        assert_eq!(cache.roster_rebuild_count, 1);
        assert_eq!(cache.rebuild_count, 1);

        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(UnitId::new(1001));
        assert!(!refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &invalidations,
            &mut cache,
        ));
        assert_eq!(cache.roster_rebuild_count, 1);
        assert_eq!(cache.rebuild_count, 1);
    }

    #[test]
    fn moved_corps_endpoint_rebuilds_geometry_without_rebuilding_its_roster() {
        let (state, formation, headquarters) = corps_scenario();
        let hq = Some(headquarters);
        let endpoint = UnitId::new(1090);
        let mut cache = CommandLineCache::default();
        assert!(refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &PresentationInvalidations::default(),
            &mut cache,
        ));

        // This is the cache state immediately before presentation receives a
        // focused invalidation for an authoritative endpoint that has moved.
        let stale_position = MicroHexCoord::new(99, -99);
        cache
            .dependency_positions
            .insert(endpoint, Some(stale_position));
        let endpoint_stamp = cache
            .stamp
            .as_mut()
            .and_then(|stamp| {
                stamp
                    .positions
                    .iter_mut()
                    .find(|(unit_id, _)| *unit_id == endpoint)
            })
            .unwrap();
        endpoint_stamp.1 = stale_position;
        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(endpoint);

        assert!(refresh_command_line_cache(
            &state,
            0,
            hq,
            Some(formation),
            &invalidations,
            &mut cache,
        ));
        assert_eq!(cache.roster_rebuild_count, 1);
        assert_eq!(cache.rebuild_count, 2);
        assert_eq!(
            cache.dependency_positions.get(&endpoint).copied().flatten(),
            state.unit(endpoint).map(ech_sim::Unit::position)
        );
    }
}
