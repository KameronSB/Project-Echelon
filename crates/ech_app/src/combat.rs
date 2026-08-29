use std::collections::BTreeMap;

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*,
    render::render_resource::PrimitiveTopology, transform::TransformSystems, window::PrimaryWindow,
};
use ech_core::MicroHexCoord;
use ech_sim::{
    ActiveCombat, CombatId, CombatParticipant, CombatStatus, FactionId, HexDirection,
    ParticipantState, UnitId,
};

use crate::{
    map_layout::micro_hex_center_xz,
    selection::{MapSelection, SelectionResolved},
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

const MARKER_WIDTH: f32 = 82.0;
const MARKER_HEIGHT: f32 = 42.0;
const MARKER_WORLD_CLEARANCE: f32 = 1.15;
const DETAIL_PANEL_WIDTH: f32 = 440.0;
const DETAIL_PANEL_HEIGHT: f32 = 520.0;
const MAX_VISIBLE_PARTICIPANT_ROWS: usize = 22;

pub(crate) struct CombatPresentationPlugin;

impl Plugin for CombatPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CombatVisibilityPolicy>()
            .init_resource::<CombatPresentationCache>()
            .init_resource::<SelectedCombatId>()
            .init_resource::<CombatPointerCapture>()
            .add_systems(Startup, setup_combat_presentation)
            .add_systems(
                PostUpdate,
                (
                    sync_combat_markers,
                    update_combat_marker_positions_and_input,
                )
                    .chain()
                    .after(TransformSystems::Propagate)
                    .before(SelectionResolved),
            )
            .add_systems(
                PostUpdate,
                update_combat_presentation.after(SelectionResolved),
            );
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Resource)]
struct CombatVisibilityPolicy {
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
pub(crate) struct SelectedCombatId(Option<CombatId>);

impl SelectedCombatId {
    pub(crate) const fn selected(self) -> Option<CombatId> {
        self.0
    }

    fn select(&mut self, combat_id: CombatId) {
        self.0 = Some(combat_id);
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
}

#[derive(Default, Resource)]
struct CombatPresentationCache {
    marker_revision: u64,
    arrow_revision: u64,
    preview_ids: Vec<UnitId>,
    preview_target: Option<MicroHexCoord>,
    detail_key: Option<CombatDetailCacheKey>,
    marker_rebuild_count: u64,
    arrow_rebuild_count: u64,
    detail_rebuild_count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct CombatDetailCacheKey {
    selected: Option<CombatId>,
    combat_revision: u64,
    structure_version: u64,
    operational_revision: u64,
    policy: CombatVisibilityPolicy,
}

#[derive(Component)]
struct CombatBatch;

#[derive(Component)]
struct CombatDetailPanel;

#[derive(Clone, Copy, Component)]
struct CombatMarker {
    id: CombatId,
    target: MicroHexCoord,
}

type CombatBatchQuery<'world, 'state> = Query<
    'world,
    'state,
    (&'static mut Mesh3d, &'static mut Visibility),
    (With<CombatBatch>, Without<CombatDetailPanel>),
>;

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
}

fn setup_combat_presentation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(combat_mesh(&[]));
    let material = materials.add(StandardMaterial {
        base_color: attack_colour(),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Name::new("Batched active-combat axis arrows"),
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Visibility::Hidden,
        CombatBatch,
    ));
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
            top: px(76.0),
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
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    mut selected: ResMut<SelectedCombatId>,
    mut capture: ResMut<CombatPointerCapture>,
    mut markers: Query<(
        &CombatMarker,
        &mut Node,
        &mut Visibility,
        &mut BackgroundColor,
    )>,
) {
    let Some((window, (camera, camera_transform))) =
        windows.single().ok().zip(cameras.single().ok())
    else {
        capture.hovered = None;
        capture.panel_hovered = false;
        return;
    };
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
        let Ok(screen) = camera.world_to_viewport(camera_transform, world) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let minimum = Vec2::new(
            screen.x - MARKER_WIDTH * 0.5,
            screen.y - MARKER_HEIGHT - 8.0,
        );
        node.left = px(minimum.x);
        node.top = px(minimum.y);
        *visibility = Visibility::Visible;
        regions.push(MarkerHitRegion {
            id: marker.id,
            minimum,
            maximum: minimum + Vec2::new(MARKER_WIDTH, MARKER_HEIGHT),
        });
    }
    regions.sort_unstable_by_key(|region| region.id);
    capture.hovered = marker_at_cursor(window.cursor_position(), &regions);
    let selected_is_visible = selected
        .selected()
        .and_then(|id| simulation.state().combat(id))
        .is_some_and(|combat| policy.permits(combat.attacking_faction()));
    capture.panel_hovered = selected_is_visible
        && window.cursor_position().is_some_and(|cursor| {
            cursor.x >= window.width() - DETAIL_PANEL_WIDTH - 12.0
                && cursor.x <= window.width() - 12.0
                && cursor.y >= 76.0
                && cursor.y <= 76.0 + DETAIL_PANEL_HEIGHT
        });
    if mouse.just_pressed(MouseButton::Left)
        && let Some(combat_id) = capture.hovered
    {
        selected.select(combat_id);
    }
    for (marker, _, _, mut background) in &mut markers {
        background.0 = if selected.selected() == Some(marker.id) {
            Color::srgba(0.78, 0.18, 0.08, 0.98)
        } else if capture.hovered == Some(marker.id) {
            Color::srgba(0.62, 0.11, 0.07, 0.98)
        } else {
            Color::srgba(0.42, 0.06, 0.05, 0.94)
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn update_combat_presentation(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    selected_combat: Res<SelectedCombatId>,
    policy: Res<CombatVisibilityPolicy>,
    mut cache: ResMut<CombatPresentationCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut batches: CombatBatchQuery,
    mut details: CombatDetailQuery,
) {
    let revision = simulation.state().combat_revision();
    let preview_target = selection.hovered();
    let preview_ids = attack_preview_units(&simulation, &selection);
    if combat_arrows_need_rebuild(
        &cache,
        revision,
        &preview_ids,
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
            for unit_id in &preview_ids {
                if let Some(unit) = simulation.unit(*unit_id) {
                    let origin = micro_hex_center_xz(unit.position());
                    geometry.push((Vec3::new(origin.x, end.y, origin.y), end));
                }
            }
        }
        if let Ok((mut mesh, mut visibility)) = batches.single_mut() {
            if geometry.is_empty() {
                *visibility = Visibility::Hidden;
            } else {
                mesh.0 = meshes.add(combat_mesh(&geometry));
                *visibility = Visibility::Visible;
            }
        }
        cache.arrow_revision = revision;
        cache.preview_ids = preview_ids;
        cache.preview_target = preview_target;
        cache.arrow_rebuild_count = cache.arrow_rebuild_count.saturating_add(1);
    }

    let operational_revision = simulation
        .state()
        .oob()
        .operational_revision_at(simulation.clock().elapsed());
    let detail_key = CombatDetailCacheKey {
        selected: selected_combat.selected(),
        combat_revision: revision,
        structure_version: simulation.structure_version(),
        operational_revision,
        policy: *policy,
    };
    if cache.detail_key == Some(detail_key) {
        return;
    }
    if let Ok((mut text, mut visibility)) = details.single_mut() {
        let view = selected_combat
            .selected()
            .and_then(|id| simulation.state().combat(id))
            .filter(|combat| policy.permits(combat.attacking_faction()))
            .map(|combat| build_combat_detail_view(&simulation, combat));
        if let Some(view) = view {
            **text = combat_detail_text(&view);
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
        .find(|region| cursor.cmpge(region.minimum).all() && cursor.cmple(region.maximum).all())
        .map(|region| region.id)
}

fn combat_arrows_need_rebuild(
    cache: &CombatPresentationCache,
    revision: u64,
    preview_ids: &[UnitId],
    preview_target: Option<MicroHexCoord>,
    policy_changed: bool,
) -> bool {
    policy_changed
        || cache.arrow_revision != revision
        || cache.preview_ids != preview_ids
        || cache.preview_target != preview_target
}

fn attack_preview_units(simulation: &SimulationResource, selection: &MapSelection) -> Vec<UnitId> {
    let Some(target) = selection.hovered() else {
        return Vec::new();
    };
    let Some(selected_faction) = selection.units().faction() else {
        return Vec::new();
    };
    let hostile = simulation
        .state()
        .occupants_at(target)
        .first()
        .and_then(|id| simulation.unit(*id))
        .is_some_and(|unit| unit.faction() != selected_faction);
    if !hostile {
        return Vec::new();
    }
    selection
        .units()
        .iter()
        .filter(|id| {
            simulation.unit(*id).is_some_and(|unit| {
                unit.combat_profile().may_initiate()
                    && unit.position().distance_to(target) == 1
                    && simulation.state().engagement_for_unit(*id).is_none()
            })
        })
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

fn combat_detail_text(view: &CombatDetailView) -> String {
    let mut output = format!(
        "COMBAT {}\nTarget ({}, {})  Started {}\n{:?} vs {:?}  {:?} {:?}\nActive A{} D{}  Reserve A{} D{}\nAxes {}  Multi-axis +{}%  Progress {}%\nStrength A{} D{}  Organisation A{} D{}\nAdvanced {:?}  Remained {:?}\n",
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

fn combat_mesh(arrows: &[(Vec3, Vec3)]) -> Mesh {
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
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;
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
            preview_ids: vec![UnitId::new(2)],
            preview_target: Some(MicroHexCoord::new(1, 0)),
            ..default()
        };
        assert!(!combat_arrows_need_rebuild(
            &cache,
            7,
            &[UnitId::new(2)],
            Some(MicroHexCoord::new(1, 0)),
            false
        ));
        assert!(combat_arrows_need_rebuild(
            &cache,
            8,
            &[UnitId::new(2)],
            Some(MicroHexCoord::new(1, 0)),
            false
        ));
    }

    #[test]
    fn attack_preview_uses_only_selected_eligible_units_without_mutation() {
        let (simulation, selection) = preview_fixture();
        let before = simulation.state().clone();
        assert_eq!(
            attack_preview_units(&simulation, &selection),
            [UnitId::new(1)]
        );
        assert_eq!(simulation.state(), &before);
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
        assert!(combat_detail_text(&view).contains("Active A6 D1  Reserve A1 D0"));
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
    fn combat_presentation_system_has_disjoint_mutable_queries() {
        let mut app = App::new();
        app.insert_resource(active_combat_fixture());
        app.insert_resource(MapSelection::default());
        app.insert_resource(SelectedCombatId::default());
        app.insert_resource(CombatVisibilityPolicy::default());
        app.insert_resource(CombatPresentationCache::default());
        app.insert_resource(Assets::<Mesh>::default());
        app.add_systems(Update, update_combat_presentation);
        app.update();
    }
}
