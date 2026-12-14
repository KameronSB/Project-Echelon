use crate::session::SessionAppExt;
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*,
    render::render_resource::PrimitiveTopology, transform::TransformSystems,
};
use ech_core::MicroHexCoord;
use ech_sim::{CombatProfileId, FactionId, FormationKind, GameState, Unit, UnitId, UnitRole};

use crate::{
    map_layout::micro_hex_center_xz,
    selection::{MapSelection, SelectionResolved},
    simulation::{PresentationInvalidations, SimulationResource},
    terrain::elevation_to_world_height,
};

const BATTALION_MARKER_WIDTH: f32 = 1.2;
const BATTALION_MARKER_DEPTH: f32 = 0.9;
const HQ_MARKER_WIDTH: f32 = 1.12;
const HQ_MARKER_DEPTH: f32 = 1.02;
const UNIT_MARKER_HEIGHT: f32 = 0.22;
const UNIT_MARKER_CLEARANCE: f32 = 0.11;
const COUNTER_MARKING_RAISE: f32 = 0.02;
const SYMBOL_STROKE_WIDTH: f32 = 0.06;
const COUNTER_LABEL_SIZE: Vec2 = crate::counter_style::TACTICAL_SIZE;
// A small physical location pin remains beneath screen counters. Military
// identity, counts and echelon are carried by the readable UI face.
const MAP_ANCHOR_SCALE: Vec3 = Vec3::new(0.18, 1.0, 0.18);

#[path = "counter_hover.rs"]
mod counter_hover;
pub(crate) mod micro_stacks;
const COUNTER_TOOLTIP_WIDTH: f32 = 260.0;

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
    min: Vec2::new(-0.45, -0.43),
    max: Vec2::new(0.45, -0.13),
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
        micro_stacks::register(app);
        app.session_asset::<CounterSymbolMeshes>();
        app.session_asset::<UnitMaterials>();
        app.init_session_resource::<UnitPresentationIndex>()
            .init_session_resource::<counter_hover::HoverMemory>()
            .init_session_resource::<UnitMarkerSyncCache>()
            .init_session_resource::<FormationHighlight>()
            .add_session_systems(
                PostUpdate,
                refresh_formation_highlight.before(crate::selection::PointerUiGeometryResolved),
            )
            .add_session_systems(Startup, setup_unit_presentation)
            .add_session_systems(
                PostUpdate,
                (reconcile_unit_presentation, sync_unit_marker_positions)
                    .chain()
                    .before(TransformSystems::Propagate),
            )
            .add_session_systems(
                PostUpdate,
                (
                    sync_unit_marker_visibility,
                    sync_stack_badges,
                    apply_unit_highlighting,
                    update_selected_unit_readout,
                    counter_hover::update,
                )
                    .chain()
                    .after(SelectionResolved)
                    .after(crate::overview::OverviewResolved)
                    .after(sync_unit_marker_positions)
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

#[derive(Clone, Copy, Debug)]
struct UnitPresentationEntities {
    marker: Entity,
    badge: Entity,
    backing: Entity,
}

/// Client-local stable lookup used to update one counter without scanning all
/// presentation entities. Authoritative units added at runtime are reconciled
/// into this rebuildable index without placing Bevy identity in simulation.
#[derive(Clone, Debug, Default, Resource)]
struct UnitPresentationIndex(BTreeMap<UnitId, UnitPresentationEntities>);

#[derive(Clone, Debug, Default, Resource)]
struct UnitMarkerSyncCache {
    initialized: bool,
    occupancy_revision: u64,
    map_revision: u64,
    positions: BTreeMap<UnitId, MicroHexCoord>,
    occupants: BTreeMap<MicroHexCoord, BTreeSet<UnitId>>,
    selected_units: Vec<UnitId>,
    selected_formation_hqs: Vec<UnitId>,
    highlighted_units: BTreeSet<UnitId>,
    visibility_stamp: Option<(bool, crate::combat::CombatVisibilityPolicy)>,
    affected_units: BTreeSet<UnitId>,
    #[cfg(test)]
    visited_units: Vec<UnitId>,
}

/// Cached effective descendants for presentation only. This never changes the
/// selected UnitId command roster, hierarchy or operational membership.
#[derive(Default, Resource)]
pub(crate) struct FormationHighlight {
    stamp: Option<(u64, u64, u64, u64)>,
    occupancy: u64,
    owners: BTreeMap<UnitId, ech_sim::FormationId>,
    pub(crate) units: BTreeSet<UnitId>,
    pub(crate) rebuilds: u64,
}

impl FormationHighlight {
    /// Called only while rebuilding selected counter keys, never per projected
    /// badge on camera motion. A direct subordinate HQ uses its own accent.
    pub(crate) fn accent_for<'a>(
        &self,
        members: impl IntoIterator<Item = &'a UnitId>,
    ) -> Option<Color> {
        members
            .into_iter()
            .find_map(|id| self.owners.get(id))
            .map(|&id| crate::military::accent(id))
    }

    fn refresh(&mut self, state: &GameState, selected: &crate::operational_ui::FormationSelection) {
        let oob = state.oob();
        let tick = state.clock().elapsed();
        let stamp = (
            selected.revision(),
            state.oob_structure_revision(),
            state.operational_membership_revision(),
            oob.operational_revision_at(tick),
        );
        let changed = self.stamp != Some(stamp);
        if !changed && self.occupancy == state.occupancy_revision() {
            return;
        }
        if changed {
            self.stamp = Some(stamp);
            self.owners.clear();
            for id in selected.iter() {
                self.owners.extend(
                    oob.effective_descendant_unit_ids(id, tick)
                        .into_iter()
                        .map(|unit| (unit, id)),
                );
                for child in oob.effective_children(id, tick) {
                    if child.is_active()
                        && let Some(hq) = child.hq_unit()
                    {
                        self.owners.insert(hq, child.id());
                    }
                }
                if let Some(hq) = oob
                    .command_node_formation(id)
                    .and_then(ech_sim::FormationRecord::hq_unit)
                {
                    self.owners.insert(hq, id);
                }
            }
        }
        self.occupancy = state.occupancy_revision();
        // Occupancy can change without a reporting change. Do not rebuild
        // the hierarchy or invalidate colours on ordinary movement.
        let mut updated = changed;
        if changed {
            self.units.clear();
        }
        for &id in self.owners.keys() {
            if state.unit(id).is_some_and(|unit| unit.is_on_map()) {
                updated |= self.units.insert(id);
            } else {
                updated |= self.units.remove(&id);
            }
        }
        if updated {
            self.rebuilds = self.rebuilds.wrapping_add(1);
        }
    }
}

fn refresh_formation_highlight(
    simulation: Res<SimulationResource>,
    selection: Res<crate::operational_ui::FormationSelection>,
    mut highlight: ResMut<FormationHighlight>,
) {
    highlight.refresh(simulation.state(), &selection);
}

fn local_counter_ground_offset(slot: Vec2) -> Vec2 {
    slot.clamp(Vec2::splat(-27.0), Vec2::splat(27.0)) / 27.0 * crate::map_layout::HEX_SIDE * 0.25
}

/// Convert a bounded fan slot to a fixed sub-cell world anchor. Clamping the
/// projected displacement toward the cell centre keeps even forced far Tactical
/// views inside the occupied cell, rather than a neighbouring screen-space hex.
pub(crate) fn local_counter_point(
    camera: &Camera,
    transform: &GlobalTransform,
    ui: crate::ui_theme::UiScaleContext,
    world: Vec3,
    centre: Vec2,
    slot: Vec2,
) -> Vec2 {
    if slot == Vec2::ZERO {
        return centre;
    }
    let ground = local_counter_ground_offset(slot);
    camera
        .world_to_viewport(transform, world + Vec3::new(ground.x, 0.0, ground.y))
        .ok()
        .and_then(|point| ui.screen_to_ui(point))
        .map_or(centre, |point| {
            centre + (point - centre).clamp_length_max(slot.length().min(27.0))
        })
}

/// Presentation reference to one authoritative unit.
///
/// Position, faction, and gameplay data remain in `ech_sim::GameState`.
#[derive(Clone, Copy, Debug, Component, Eq, PartialEq)]
pub(crate) struct UnitMarker(pub(crate) UnitId);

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
    Unspecified,
    Force,
    Battalion,
    Regiment,
    Brigade,
    Division,
    Corps,
    Army,
    ArmyGroup,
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
            FormationKind::Force => Some(Self::Force),
            FormationKind::ArmyGroup => Some(Self::ArmyGroup),
            FormationKind::AdHocGroup => Some(Self::Unspecified),
        }
    }

    const fn marker(self) -> Option<&'static str> {
        match self {
            Self::Battalion => Some("II"),
            Self::Regiment => Some("III"),
            Self::Brigade => Some("X"),
            Self::Division => Some("XX"),
            Self::Corps => Some("XXX"),
            Self::Army => Some("XXXX"),
            Self::ArmyGroup => Some("XXXXX"),
            Self::Force | Self::Unspecified => None,
        }
    }
}

/// NATO-style annotation derived only from authoritative echelon metadata.
/// Its spelling is presentation data and is never stored in GameState.
pub(crate) fn formation_echelon_marker(kind: FormationKind) -> Option<&'static str> {
    CounterEchelon::for_formation(kind).and_then(CounterEchelon::marker)
}

/// Physical HQ identity comes from its represented formation, never its stack size.
pub(crate) fn physical_hq_label(kind: Option<FormationKind>) -> &'static str {
    match kind {
        Some(FormationKind::Regiment) => "REG HQ",
        Some(FormationKind::Brigade) => "BDE HQ",
        Some(FormationKind::Division) => "DIV HQ",
        Some(FormationKind::ArmyCorps) => "CORPS HQ",
        Some(FormationKind::Army) => "ARMY HQ",
        Some(FormationKind::ArmyGroup) => "ARMY GP HQ",
        _ => "HQ",
    }
}

/// Only an actual HQ carries its represented command's grade. A battalion
/// retains II even when it reports directly to a higher command.
pub(crate) fn physical_grade(unit: &Unit, state: &GameState) -> &'static str {
    match unit.role() {
        UnitRole::Battalion => crate::military::symbol(FormationKind::BattalionFormation),
        UnitRole::Headquarters => state
            .oob()
            .hq_formation_for_unit(unit.id())
            .map_or("", |record| crate::military::symbol(record.kind())),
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
    battalion_marker: Handle<Mesh>,
    headquarters_marker: Handle<Mesh>,
    infantry: Handle<Mesh>,
    headquarters: Handle<Mesh>,
    battalion: Handle<Mesh>,
    regiment: Handle<Mesh>,
    brigade: Handle<Mesh>,
    division: Handle<Mesh>,
    corps: Handle<Mesh>,
    army: Handle<Mesh>,
    army_group: Handle<Mesh>,
    stack_badge_backing: Handle<Mesh>,
}

impl CounterSymbolMeshes {
    fn role(&self, role: CounterRoleSymbol) -> Handle<Mesh> {
        match role {
            CounterRoleSymbol::Infantry => self.infantry.clone(),
            CounterRoleSymbol::Headquarters => self.headquarters.clone(),
        }
    }

    fn marker(&self, role: UnitRole) -> Handle<Mesh> {
        match role {
            UnitRole::Battalion => self.battalion_marker.clone(),
            UnitRole::Headquarters => self.headquarters_marker.clone(),
        }
    }

    fn echelon(&self, echelon: CounterEchelon) -> Option<Handle<Mesh>> {
        match echelon {
            CounterEchelon::Battalion => Some(self.battalion.clone()),
            CounterEchelon::Regiment => Some(self.regiment.clone()),
            CounterEchelon::Brigade => Some(self.brigade.clone()),
            CounterEchelon::Division => Some(self.division.clone()),
            CounterEchelon::Corps => Some(self.corps.clone()),
            CounterEchelon::Army => Some(self.army.clone()),
            CounterEchelon::ArmyGroup => Some(self.army_group.clone()),
            CounterEchelon::Force | CounterEchelon::Unspecified => None,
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
    marking: Handle<StandardMaterial>,
    headquarters_ink: Handle<StandardMaterial>,
    badge_text: Handle<StandardMaterial>,
    badge_backing: Handle<StandardMaterial>,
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

/// Bounded, retained label slots annotate existing physical counters. These do
/// not create selection identity, HQs, or authoritative aggregation.
#[derive(Component)]
pub(crate) struct CounterIdentityLabel(pub(crate) usize);

/// Screen-space annotations such as battle markers reserve label space without
/// taking over the map's input or creating another unit-selection path.
#[derive(Component)]
pub(crate) struct CounterLabelObstacle;

fn setup_unit_presentation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    simulation: Res<SimulationResource>,
    theme: Option<Res<crate::ui_theme::OperationalUiTheme>>,
) {
    let theme = theme.as_deref().cloned().unwrap_or_default();
    debug_assert!(!HEADQUARTERS_ROLE_REGION.overlaps(ECHELON_REGION));
    debug_assert!(INFANTRY_ROLE_REGION.contains(BATTALION_ECHELON_REGION));
    debug_assert!(!INFANTRY_ROLE_REGION.overlaps(STACK_BADGE_REGION));
    debug_assert!(!HEADQUARTERS_ROLE_REGION.overlaps(STACK_BADGE_REGION));
    debug_assert!(!ECHELON_REGION.overlaps(STACK_BADGE_REGION));
    let symbol_meshes = CounterSymbolMeshes {
        battalion_marker: meshes.add(Cuboid::new(
            BATTALION_MARKER_WIDTH,
            UNIT_MARKER_HEIGHT,
            BATTALION_MARKER_DEPTH,
        )),
        headquarters_marker: meshes.add(Cuboid::new(
            HQ_MARKER_WIDTH,
            UNIT_MARKER_HEIGHT,
            HQ_MARKER_DEPTH,
        )),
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
        brigade: meshes.add(echelon_mesh(CounterEchelon::Brigade)),
        division: meshes.add(echelon_mesh(CounterEchelon::Division)),
        corps: meshes.add(echelon_mesh(CounterEchelon::Corps)),
        army: meshes.add(echelon_mesh(CounterEchelon::Army)),
        army_group: meshes.add(echelon_mesh(CounterEchelon::ArmyGroup)),
        stack_badge_backing: meshes.add(Cuboid::new(0.28, 0.015, 0.19)),
    };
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
        marking: materials.add(StandardMaterial {
            base_color: Color::srgb(0.96, 0.96, 0.9),
            unlit: true,
            ..default()
        }),
        headquarters_ink: materials.add(StandardMaterial {
            base_color: Color::srgb(0.025, 0.045, 0.065),
            unlit: true,
            ..default()
        }),
        badge_text: materials.add(StandardMaterial {
            base_color: Color::BLACK,
            unlit: true,
            ..default()
        }),
        badge_backing: materials.add(StandardMaterial {
            base_color: Color::srgb(0.94, 0.92, 0.82),
            unlit: true,
            ..default()
        }),
    };

    let mut presentation_index = UnitPresentationIndex::default();
    for unit in simulation.state().units().filter(|unit| unit.is_on_map()) {
        if let Some(entities) = spawn_unit_presentation(
            &mut commands,
            &mut meshes,
            simulation.state(),
            unit,
            &symbol_meshes,
            &unit_materials,
        ) {
            presentation_index.0.insert(unit.id(), entities);
        }
    }

    commands.spawn((
        Name::new("Brief non-interactive counter hover"),
        Text::default(),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::WHITE),
        BackgroundColor(theme.tooltip_background),
        bevy::text::LineHeight::Px(18.0),
        bevy::ui::FocusPolicy::Pass,
        GlobalZIndex(45),
        Node {
            position_type: PositionType::Absolute,
            top: px(86),
            left: px(404),
            max_width: px(COUNTER_TOOLTIP_WIDTH),
            display: Display::None,
            padding: UiRect::all(px(6)),
            overflow: Overflow::clip(),
            ..default()
        },
        Visibility::Hidden,
        HeadquartersHover,
    ));
    let counter_capacity = simulation.state().units().len().saturating_add(16).max(32);
    for slot in 0..counter_capacity {
        let entity = crate::counter_style::spawn_counter(&mut commands, COUNTER_LABEL_SIZE);
        commands.entity(entity).insert((
            Name::new("Microhex type/activity counter"),
            CounterIdentityLabel(slot),
            BackgroundColor(crate::counter_style::background()),
            BorderColor::all(crate::counter_style::outline(false, false)),
            Node {
                position_type: PositionType::Absolute,
                width: px(COUNTER_LABEL_SIZE.x),
                height: px(COUNTER_LABEL_SIZE.y),
                border: UiRect::all(px(1.0)),
                ..default()
            },
            GlobalZIndex(8),
            crate::ui_theme::UiPointerSurface,
            Visibility::Hidden,
        ));
    }
    commands.insert_resource(presentation_index);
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

fn spawn_unit_presentation(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    state: &GameState,
    unit: &Unit,
    symbol_meshes: &CounterSymbolMeshes,
    unit_materials: &UnitMaterials,
) -> Option<UnitPresentationEntities> {
    if !unit.is_on_map() {
        return None;
    }
    let Some(position) = unit_world_position(unit, state) else {
        error!(
            "authoritative unit {} has no matching map tile; marker was not spawned",
            unit.id()
        );
        return None;
    };
    let Some((role, echelon)) = counter_symbols(unit, state) else {
        error!(
            "authoritative unit {} has no represented formation",
            unit.id()
        );
        return None;
    };
    // Badge geometry is mutable because its digits are rewritten when the
    // authoritative stack load changes, so every marker owns one mesh handle.
    let badge_mesh = meshes.add(stack_badge_mesh(2, 4));
    let mut marker = commands.spawn((
        Name::new(format!("Provisional unit {}", unit.technical_label())),
        Mesh3d(symbol_meshes.marker(unit.role())),
        MeshMaterial3d(unit_materials.for_unit(unit.faction(), unit.role())),
        Transform::from_translation(position).with_scale(MAP_ANCHOR_SCALE),
        Visibility::Hidden,
        UnitMarker(unit.id()),
    ));
    let marker_entity = marker.id();
    let mut badge_entity = None;
    let mut backing_entity = None;
    marker.with_children(|parent| {
        let marking = match unit.role() {
            UnitRole::Battalion => unit_materials.marking.clone(),
            UnitRole::Headquarters => unit_materials.headquarters_ink.clone(),
        };
        parent.spawn((
            Name::new(format!("Counter role {role:?}")),
            Mesh3d(symbol_meshes.role(role)),
            MeshMaterial3d(marking.clone()),
            Transform::from_xyz(0.0, UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE, 0.0),
            CounterRoleMark(role),
            Visibility::Hidden,
        ));
        if let Some(mesh) = symbol_meshes.echelon(echelon) {
            parent.spawn((
                Name::new(format!("Counter echelon {echelon:?}")),
                Mesh3d(mesh),
                MeshMaterial3d(marking.clone()),
                Transform::from_xyz(
                    0.0,
                    UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE * 1.5,
                    0.0,
                ),
                CounterEchelonMark(echelon),
                Visibility::Hidden,
            ));
        }
        badge_entity = Some(
            parent
                .spawn((
                    Name::new("Stack load/capacity badge"),
                    Mesh3d(badge_mesh),
                    MeshMaterial3d(unit_materials.badge_text.clone()),
                    Transform::from_xyz(
                        0.0,
                        UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE * 3.0,
                        0.0,
                    ),
                    Visibility::Hidden,
                    StackCountMark(unit.id()),
                ))
                .id(),
        );
        backing_entity = Some(
            parent
                .spawn((
                    Name::new("Stack badge high-contrast backing"),
                    Mesh3d(symbol_meshes.stack_badge_backing.clone()),
                    MeshMaterial3d(unit_materials.badge_backing.clone()),
                    Transform::from_xyz(
                        0.49,
                        UNIT_MARKER_HEIGHT * 0.5 + COUNTER_MARKING_RAISE,
                        0.34,
                    ),
                    Visibility::Hidden,
                    StackBadgeBacking(unit.id()),
                ))
                .id(),
        );
    });
    let (Some(badge), Some(backing)) = (badge_entity, backing_entity) else {
        return None;
    };
    Some(UnitPresentationEntities {
        marker: marker_entity,
        badge,
        backing,
    })
}

/// Adds presentation-only counters for authoritative units created after the
/// startup presentation pass. Unit identity and placement remain authoritative
/// in `ech_sim`; this cache only owns the Bevy entities that display them.
fn reconcile_unit_presentation(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    simulation: Res<SimulationResource>,
    symbol_meshes: Res<CounterSymbolMeshes>,
    unit_materials: Res<UnitMaterials>,
    mut presentation_index: ResMut<UnitPresentationIndex>,
) {
    if simulation
        .state()
        .units()
        .filter(|unit| unit.is_on_map())
        .all(|unit| presentation_index.0.contains_key(&unit.id()))
    {
        return;
    }
    for unit in simulation.state().units().filter(|unit| unit.is_on_map()) {
        let Entry::Vacant(entry) = presentation_index.0.entry(unit.id()) else {
            continue;
        };
        if let Some(entities) = spawn_unit_presentation(
            &mut commands,
            &mut meshes,
            simulation.state(),
            unit,
            &symbol_meshes,
            &unit_materials,
        ) {
            entry.insert(entities);
        }
    }
}

fn counter_symbols(unit: &Unit, state: &GameState) -> Option<(CounterRoleSymbol, CounterEchelon)> {
    let formation = match unit.role() {
        UnitRole::Battalion => state.oob().battalion_formation_for_unit(unit.id()),
        UnitRole::Headquarters => state.oob().hq_formation_for_unit(unit.id()),
    }?;
    let role = match unit.combat_profile_id() {
        CombatProfileId::InfantryBattalion => CounterRoleSymbol::Infantry,
        CombatProfileId::Headquarters => CounterRoleSymbol::Headquarters,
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
        CounterEchelon::Force | CounterEchelon::Unspecified => Vec::new(),
        CounterEchelon::Brigade
        | CounterEchelon::Division
        | CounterEchelon::Corps
        | CounterEchelon::Army
        | CounterEchelon::ArmyGroup => {
            let count = echelon.marker().map_or(0, str::len);
            let pitch = (0.90 / count as f32).min(0.27);
            let half_width = (pitch * 0.36).min(0.13);
            (0..count)
                .flat_map(|index| {
                    let x = (index as f32 - (count as f32 - 1.0) * 0.5) * pitch;
                    [
                        (Vec2::new(x - half_width, y0), Vec2::new(x + half_width, y1)),
                        (Vec2::new(x - half_width, y1), Vec2::new(x + half_width, y0)),
                    ]
                })
                .collect()
        }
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
    selected_formation_hqs: &BTreeSet<UnitId>,
    coordinate: ech_core::MicroHexCoord,
) -> Option<UnitId> {
    let mut occupants = state.occupants_at(coordinate).to_vec();
    occupants.sort_unstable_by_key(|id| {
        let unit = state.unit(*id);
        let selected_formation_hq = !selected_formation_hqs.contains(id);
        let selected = !selection.units().contains(*id);
        let primary = selection.selected_unit() != Some(*id);
        let headquarters = unit.is_some_and(|unit| unit.role() == UnitRole::Headquarters);
        (selected_formation_hq, selected, primary, headquarters, *id)
    });
    occupants.first().copied()
}

fn is_stack_representative(
    unit: &Unit,
    state: &GameState,
    selection: &MapSelection,
    selected_formation_hqs: &BTreeSet<UnitId>,
) -> bool {
    visible_stack_unit(state, selection, selected_formation_hqs, unit.position()) == Some(unit.id())
}

fn selected_formation_hq_ids(
    state: &GameState,
    formation_selection: &crate::operational_ui::FormationSelection,
) -> BTreeSet<UnitId> {
    formation_selection
        .iter()
        .filter_map(|formation| {
            state
                .oob()
                .command_node_formation(formation)
                .and_then(ech_sim::FormationRecord::hq_unit)
        })
        .collect()
}

fn rebuild_position_index(cache: &mut UnitMarkerSyncCache, state: &GameState) {
    cache.positions.clear();
    cache.occupants.clear();
    for unit in state.units().filter(|unit| unit.is_on_map()) {
        cache.positions.insert(unit.id(), unit.position());
        cache
            .occupants
            .entry(unit.position())
            .or_default()
            .insert(unit.id());
    }
}

fn refresh_cached_position(cache: &mut UnitMarkerSyncCache, state: &GameState, unit_id: UnitId) {
    let previous = cache.positions.get(&unit_id).copied();
    let current = state
        .unit(unit_id)
        .filter(|unit| unit.is_on_map())
        .map(Unit::position);
    if previous == current {
        return;
    }
    if let Some(previous) = previous {
        let remove_coordinate = if let Some(occupants) = cache.occupants.get_mut(&previous) {
            occupants.remove(&unit_id);
            occupants.is_empty()
        } else {
            false
        };
        if remove_coordinate {
            cache.occupants.remove(&previous);
        }
        cache.positions.remove(&unit_id);
    }
    if let Some(current) = current {
        cache.positions.insert(unit_id, current);
        cache.occupants.entry(current).or_default().insert(unit_id);
    }
}

fn add_affected_coordinate(
    affected: &mut BTreeSet<UnitId>,
    cache: &UnitMarkerSyncCache,
    state: &GameState,
    coordinate: MicroHexCoord,
) {
    if let Some(previous) = cache.occupants.get(&coordinate) {
        affected.extend(previous.iter().copied());
    }
    affected.extend(state.occupants_at(coordinate).iter().copied());
}

/// Finds only counters whose position, stack representative, selection, or
/// visible status can have changed. An unexplained occupancy revision falls
/// back to a full rebuild for correctness, while ordinary ticks carry exact
/// changed-unit IDs through `PresentationInvalidations`.
fn affected_marker_units(
    state: &GameState,
    selection: &MapSelection,
    formation_selection: &crate::operational_ui::FormationSelection,
    invalidations: &PresentationInvalidations,
    cache: &mut UnitMarkerSyncCache,
) -> BTreeSet<UnitId> {
    let occupancy_revision = state.occupancy_revision();
    let map_revision = state.map_revision();
    let selected_units = selection.units().iter().collect::<Vec<_>>();
    let selected_formation_hqs = selected_formation_hq_ids(state, formation_selection)
        .into_iter()
        .collect::<Vec<_>>();
    let selection_changed = cache.selected_units != selected_units
        || cache.selected_formation_hqs != selected_formation_hqs;
    let position_changes = invalidations
        .changed_units()
        .iter()
        .copied()
        .filter(|unit_id| {
            let current = state
                .unit(*unit_id)
                .filter(|unit| unit.is_on_map())
                .map(Unit::position);
            cache.positions.get(unit_id).copied() != current
        })
        .collect::<BTreeSet<_>>();
    let unexplained_occupancy_change = cache.initialized
        && cache.occupancy_revision != occupancy_revision
        && position_changes.is_empty();

    if !cache.initialized || cache.map_revision != map_revision || unexplained_occupancy_change {
        rebuild_position_index(cache, state);
        cache.initialized = true;
        cache.occupancy_revision = occupancy_revision;
        cache.map_revision = map_revision;
        cache.selected_units = selected_units;
        cache.selected_formation_hqs = selected_formation_hqs;
        return state.units().map(Unit::id).collect();
    }

    if cache.occupancy_revision == occupancy_revision
        && !selection_changed
        && invalidations.changed_units().is_empty()
    {
        return BTreeSet::new();
    }

    let mut seeds = position_changes.clone();
    if selection_changed {
        seeds.extend(cache.selected_units.iter().copied());
        seeds.extend(selected_units.iter().copied());
        seeds.extend(cache.selected_formation_hqs.iter().copied());
        seeds.extend(selected_formation_hqs.iter().copied());
    }
    let mut affected = seeds.clone();
    for unit_id in seeds {
        if let Some(previous) = cache.positions.get(&unit_id).copied() {
            add_affected_coordinate(&mut affected, cache, state, previous);
        }
        if let Some(current) = state
            .unit(unit_id)
            .filter(|unit| unit.is_on_map())
            .map(Unit::position)
        {
            add_affected_coordinate(&mut affected, cache, state, current);
        }
    }
    for unit_id in position_changes {
        refresh_cached_position(cache, state, unit_id);
    }
    cache.occupancy_revision = occupancy_revision;
    cache.map_revision = map_revision;
    cache.selected_units = selected_units;
    cache.selected_formation_hqs = selected_formation_hqs;
    affected
}

/// Snaps each unit marker's transform to its authoritative position.
///
/// Movement changes the authoritative coordinate only when a route edge
/// completes; this system reads that coordinate and sets the marker's world
/// transform. Snapping (no interpolation) is deliberate for this milestone.
fn sync_unit_marker_positions(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    formation_selection: Res<crate::operational_ui::FormationSelection>,
    invalidations: Res<PresentationInvalidations>,
    index: Res<UnitPresentationIndex>,
    mut cache: ResMut<UnitMarkerSyncCache>,
    mut markers: Query<(&UnitMarker, &mut Transform)>,
) {
    let affected = affected_marker_units(
        simulation.state(),
        &selection,
        &formation_selection,
        &invalidations,
        &mut cache,
    );
    cache.affected_units = affected.clone();
    #[cfg(test)]
    cache.visited_units.clear();
    for unit_id in affected {
        let Some(entities) = index.0.get(&unit_id) else {
            continue;
        };
        let Ok((marker, mut transform)) = markers.get_mut(entities.marker) else {
            continue;
        };
        debug_assert_eq!(marker.0, unit_id);
        #[cfg(test)]
        cache.visited_units.push(unit_id);
        let Some(unit) = simulation.unit(unit_id) else {
            continue;
        };
        let Some(position) = unit_world_position(unit, simulation.state()) else {
            continue;
        };
        if transform.translation != position {
            transform.translation = position;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_unit_marker_visibility(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    formation_selection: Res<crate::operational_ui::FormationSelection>,
    invalidations: Res<PresentationInvalidations>,
    overview: Option<Res<crate::overview::Overview>>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    index: Res<UnitPresentationIndex>,
    highlight: Option<Res<FormationHighlight>>,
    mut cache: ResMut<UnitMarkerSyncCache>,
    mut markers: Query<(&UnitMarker, &mut Visibility)>,
) {
    let selected_formation_hqs =
        selected_formation_hq_ids(simulation.state(), &formation_selection);
    let affected = affected_marker_units(
        simulation.state(),
        &selection,
        &formation_selection,
        &invalidations,
        &mut cache,
    );
    cache.affected_units.extend(affected);
    let highlighted = highlight.as_deref().map(|h| &h.units);
    if let Some(highlighted) = highlighted
        && *highlighted != cache.highlighted_units
    {
        let old = cache.highlighted_units.clone();
        cache.affected_units.extend(old);
        cache.affected_units.extend(highlighted.iter().copied());
        cache.highlighted_units.clone_from(highlighted);
    }
    let overview_enabled = overview.as_deref().is_some_and(|overview| overview.enabled);
    let policy = policy.as_deref().copied().unwrap_or_default();
    let visibility_stamp = (overview_enabled, policy);
    if cache.visibility_stamp != Some(visibility_stamp) {
        // A scale transition or visibility change affects retained entities even
        // when no authoritative position or selection has changed.
        cache.affected_units.extend(index.0.keys().copied());
        cache.visibility_stamp = Some(visibility_stamp);
    }
    let affected = cache.affected_units.iter().copied().collect::<Vec<_>>();
    for unit_id in affected {
        let Some(entities) = index.0.get(&unit_id) else {
            continue;
        };
        let Ok((marker, mut visibility)) = markers.get_mut(entities.marker) else {
            continue;
        };
        debug_assert_eq!(marker.0, unit_id);
        let Some(unit) = simulation.unit(unit_id) else {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
            continue;
        };
        let desired_visibility = if unit.is_on_map()
            && policy.permits(unit.faction())
            && (selection.units().contains(unit_id)
                || selected_formation_hqs.contains(&unit_id)
                || highlighted.is_some_and(|h| h.contains(&unit_id)))
            && is_stack_representative(
                unit,
                simulation.state(),
                &selection,
                &selected_formation_hqs,
            ) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != desired_visibility {
            *visibility = desired_visibility;
        }
    }
}

fn sync_stack_badges(
    marker_cache: Res<UnitMarkerSyncCache>,
    index: Res<UnitPresentationIndex>,
    mut badges: Query<(&StackCountMark, &mut Visibility)>,
    mut backings: Query<(&StackBadgeBacking, &mut Visibility), Without<StackCountMark>>,
) {
    // The screen counter and local browser own readable stack information.
    // Legacy world digits inherited the tiny pin scale and added illegible marks.
    for unit_id in &marker_cache.affected_units {
        let Some(entities) = index.0.get(unit_id) else {
            continue;
        };
        let Ok((badge, mut visibility)) = badges.get_mut(entities.badge) else {
            continue;
        };
        let Ok((backing, mut backing_visibility)) = backings.get_mut(entities.backing) else {
            continue;
        };
        debug_assert_eq!(badge.0, *unit_id);
        debug_assert_eq!(backing.0, *unit_id);
        visibility.set_if_neq(Visibility::Hidden);
        backing_visibility.set_if_neq(Visibility::Hidden);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_unit_highlighting(
    selection: Res<MapSelection>,
    formation_selection: Res<crate::operational_ui::FormationSelection>,
    simulation: Res<SimulationResource>,
    unit_materials: Res<UnitMaterials>,
    marker_cache: Res<UnitMarkerSyncCache>,
    highlight: Option<Res<FormationHighlight>>,
    index: Res<UnitPresentationIndex>,
    mut markers: Query<(&UnitMarker, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let affected = if unit_materials.is_changed() {
        index.0.keys().copied().collect::<BTreeSet<_>>()
    } else {
        marker_cache.affected_units.clone()
    };
    if affected.is_empty() {
        return;
    }
    let selected_formation_hqs =
        selected_formation_hq_ids(simulation.state(), &formation_selection);

    for unit_id in affected {
        let Some(entities) = index.0.get(&unit_id) else {
            continue;
        };
        let Ok((marker, mut material)) = markers.get_mut(entities.marker) else {
            continue;
        };
        debug_assert_eq!(marker.0, unit_id);
        let formation_hq_selected = selected_formation_hqs.contains(&unit_id);
        let stack_selected = formation_hq_selected
            || highlight
                .as_deref()
                .is_some_and(|h| h.units.contains(&unit_id))
            || simulation.unit(unit_id).is_some_and(|unit| {
                simulation
                    .state()
                    .occupants_at(unit.position())
                    .iter()
                    .any(|id| selection.units().contains(*id))
            });
        let desired = if stack_selected {
            unit_materials.selected.clone()
        } else if let Some(unit) = simulation.unit(unit_id) {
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
    invalidations: Res<PresentationInvalidations>,
    mut readouts: Query<&mut Text, With<SelectedUnitReadout>>,
) {
    if !selection.is_changed()
        && !selection
            .selected_unit()
            .is_some_and(|id| invalidations.changed_units().contains(&id))
    {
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

#[derive(Component)]
struct HeadquartersHover;

#[cfg(test)]
fn headquarters_hover_text(state: &GameState, coordinate: MicroHexCoord) -> String {
    state
        .occupants_at(coordinate)
        .iter()
        .filter_map(|id| {
            let formation = state.oob().hq_formation_for_unit(*id)?;
            let marker = formation_echelon_marker(formation.kind()).unwrap_or("");
            Some(format!(
                "{marker} HQ | {} [{}]",
                formation.technical_label(),
                formation.id()
            ))
        })
        .collect::<Vec<_>>()
        .join("\n")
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

/// Avoid slicing a UTF-8 name mid-codepoint; the full identity remains in the
/// inspector and hover details rather than widening every map label.
pub(crate) fn bounded_unit_label(label: &str, limit: usize) -> String {
    let mut chars = label.chars();
    let text = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        format!("{text}...")
    } else {
        text
    }
}

pub(crate) fn unit_activity(unit: &Unit, state: &GameState) -> &'static str {
    if unit.disposition() == ech_sim::UnitDisposition::Defeated {
        "Defeated"
    } else {
        micro_stacks::activity(unit, state).label()
    }
}

pub(crate) fn unit_hierarchy_text(unit: &Unit, state: &GameState) -> String {
    let oob = state.oob();
    let formation = oob
        .hq_formation_for_unit(unit.id())
        .or_else(|| oob.battalion_formation_for_unit(unit.id()));
    let Some(formation) = formation else {
        return "Command hierarchy unavailable".to_owned();
    };
    let mut chain = vec![formation];
    let mut seen = BTreeSet::from([formation.id()]);
    let mut cursor = formation.id();
    while let Some(parent) = oob.effective_parent(cursor, state.clock().elapsed()) {
        if !seen.insert(parent.id()) {
            break;
        }
        chain.push(parent);
        cursor = parent.id();
    }
    let mut output = String::from("Effective command:");
    for entry in chain.iter().rev() {
        output.push_str(&format!(
            "\n  {} {} [{}]",
            crate::military::symbol(entry.kind()),
            bounded_unit_label(entry.technical_label(), 36),
            entry.id()
        ));
    }
    let administrative = oob.administrative_parent(formation.id());
    let effective = oob.effective_parent(formation.id(), state.clock().elapsed());
    if administrative.map(|entry| entry.id()) != effective.map(|entry| entry.id()) {
        output.push_str(&format!(
            "\nAdministrative parent: {}",
            administrative.map_or_else(
                || "Independent root".to_owned(),
                |entry| bounded_unit_label(entry.technical_label(), 32)
            )
        ));
    }
    output
}

fn unit_hover_text(unit: &Unit, state: &GameState) -> String {
    let grade = physical_grade(unit, state);
    let identity = match unit.combat_profile_id() {
        CombatProfileId::InfantryBattalion => format!("{} Infantry", crate::military::role(unit)),
        CombatProfileId::Headquarters => physical_hq_label(
            state
                .oob()
                .hq_formation_for_unit(unit.id())
                .map(|f| f.kind()),
        )
        .to_owned(),
    };
    format!(
        "{}\n{grade} {identity} | {}\n{}STR {:.0}% | ORG {:.0}%",
        bounded_unit_label(unit.technical_label(), 31),
        unit_activity(unit, state),
        if unit.role() == UnitRole::Headquarters {
            "Own "
        } else {
            ""
        },
        f32::from(unit.strength().value()) * 100.
            / f32::from(unit.maximum_strength().value()).max(1.),
        f32::from(unit.organisation().value()) * 100.
            / f32::from(unit.maximum_organisation().value()).max(1.),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use bevy::prelude::*;
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
    use ech_sim::{
        AttackOrderStatus, CommandResult, CorpsCreationResult, FactionId, FormationId,
        FormationKind, FormationRecord, GameCommand, GameState, MovementProfile,
        OobStructuralPolicy, OrderOfBattleDefinition, TerritorialControl, Unit, UnitId, UnitRole,
        build_provisional_scenario,
    };

    #[test]
    fn physical_hq_labels_use_actual_formation_kind_and_keep_unknown_identity_neutral() {
        for (kind, label) in [
            (FormationKind::Regiment, "REG HQ"),
            (FormationKind::Brigade, "BDE HQ"),
            (FormationKind::Division, "DIV HQ"),
            (FormationKind::ArmyCorps, "CORPS HQ"),
            (FormationKind::Army, "ARMY HQ"),
            (FormationKind::ArmyGroup, "ARMY GP HQ"),
            (FormationKind::Force, "HQ"),
            (FormationKind::AdHocGroup, "HQ"),
        ] {
            assert_eq!(super::physical_hq_label(Some(kind)), label);
        }
        assert_eq!(super::physical_hq_label(None), "HQ");
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        for hq in state.units().filter(|u| u.role() == UnitRole::Headquarters) {
            let text = super::unit_hover_text(hq, state);
            assert!(text.contains("Own STR"));
            let formation = state.oob().hq_formation_for_unit(hq.id()).unwrap();
            assert!(text.contains(super::physical_hq_label(Some(formation.kind()))));
            assert_eq!(
                super::physical_grade(hq, state),
                crate::military::symbol(formation.kind())
            );
        }
    }

    use super::{
        BATTALION_ECHELON_REGION, BATTALION_MARKER_DEPTH, BATTALION_MARKER_WIDTH,
        COUNTER_MARKING_RAISE, CounterEchelon, CounterRoleSymbol, ECHELON_REGION,
        HEADQUARTERS_ROLE_REGION, INFANTRY_ROLE_REGION, STACK_BADGE_REGION, UNIT_MARKER_CLEARANCE,
        UNIT_MARKER_HEIGHT, UnitMarkerSyncCache, affected_marker_units, counter_symbols,
        selected_unit_readout, unit_world_position,
    };
    use crate::{map_layout::micro_hex_center_xz, terrain::elevation_to_world_height};

    #[test]
    fn counter_unit_label_truncation_preserves_unicode() {
        assert_eq!(super::bounded_unit_label("第七歩兵大隊", 3), "第七歩...");
    }

    #[test]
    fn unit_hover_is_brief_and_does_not_change_simulation() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let before = state.clone();
        let unit = state
            .units()
            .find(|unit| unit.role() == UnitRole::Battalion)
            .unwrap();
        let text = super::unit_hover_text(unit, &state);
        assert_eq!(text.lines().count(), 3);
        assert!(text.contains("II [X] Infantry"));
        assert!(text.contains("ORG"));
        assert!(text.contains("STR"));
        assert!(!text.contains("Effective command:"));
        assert!(!text.contains("Army"));
        assert!(!text.contains("Corps"));
        assert!(!text.contains("Force"));
        assert_eq!(state, before);
    }

    #[test]
    fn micro_counters_are_a_bounded_retained_pool_without_authoritative_units() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::operational_ui::FormationSelection>();
        app.init_resource::<UnitMarkerSyncCache>();
        app.add_systems(Startup, super::setup_unit_presentation);
        app.world_mut()
            .spawn((Window::default(), bevy::window::PrimaryWindow));
        app.world_mut().spawn((
            Camera3d::default(),
            Camera::default(),
            GlobalTransform::default(),
        ));
        app.update();
        let first = app
            .world_mut()
            .query_filtered::<Entity, With<super::CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(first.len(), before.units().len().saturating_add(16).max(32));
        app.update();
        let second = app
            .world_mut()
            .query_filtered::<Entity, With<super::CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(first, second);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
    use crate::{
        selection::MapSelection,
        simulation::{PresentationInvalidations, SimulationResource},
    };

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

    pub(super) fn presentation_combat_state() -> (GameState, UnitId, MicroHexCoord) {
        let target = MicroHexCoord::new(0, 0);
        let attacker_origin = MicroHexCoord::new(-1, 0);
        let side_b_reserve = MicroHexCoord::new(3, 0);
        let defender_id = UnitId::new(20);
        let mut map = MicroHexMap::new();
        for coordinate in target
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .chain([target, side_b_reserve])
        {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for coordinate in target.checked_neighbours().unwrap() {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        for coordinate in [target, side_b_reserve] {
            state
                .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideB))
                .unwrap();
        }
        for id in 1..=4 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("A-{id}"),
                    attacker_origin,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state
            .insert_unit(Unit::new(
                defender_id,
                FactionId::SideB,
                "B-20",
                target,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(21),
                FactionId::SideB,
                "B-21",
                side_b_reserve,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();

        let mut formations = vec![FormationRecord::new(
            FormationId::new(100),
            FormationKind::Regiment,
            FactionId::SideA,
            "A Regiment",
            None,
            0,
            None,
            None,
            true,
        )];
        for (slot, unit_id) in (1..=4).map(UnitId::new).enumerate() {
            formations.push(FormationRecord::new(
                FormationId::new(101 + u32::try_from(slot).unwrap()),
                FormationKind::BattalionFormation,
                FactionId::SideA,
                format!("A Battalion {}", slot + 1),
                Some(FormationId::new(100)),
                u16::try_from(slot).unwrap(),
                Some(unit_id),
                None,
                true,
            ));
        }
        formations.push(FormationRecord::new(
            FormationId::new(200),
            FormationKind::Regiment,
            FactionId::SideB,
            "B Regiment",
            None,
            1,
            None,
            None,
            true,
        ));
        for (slot, unit_id) in [defender_id, UnitId::new(21)].into_iter().enumerate() {
            formations.push(FormationRecord::new(
                FormationId::new(201 + u32::try_from(slot).unwrap()),
                FormationKind::BattalionFormation,
                FactionId::SideB,
                format!("B Battalion {}", slot + 1),
                Some(FormationId::new(200)),
                u16::try_from(slot).unwrap(),
                Some(unit_id),
                None,
                true,
            ));
        }
        state
            .install_order_of_battle(OrderOfBattleDefinition {
                policy: OobStructuralPolicy::provisional(),
                formations,
                operational_assignments: Vec::new(),
            })
            .unwrap();
        (state, defender_id, target)
    }

    pub(super) fn defeating_attack(target: MicroHexCoord) -> GameCommand {
        GameCommand::IssueAttackOrder {
            attacker_ids: (1..=4).map(UnitId::new).collect(),
            target,
        }
    }

    fn advance_until_defeated(state: &mut GameState, defender_id: UnitId) {
        let CommandResult::AttackOrder(result) = state.apply_command(&defeating_attack(
            state.unit(defender_id).unwrap().position(),
        )) else {
            panic!("expected an attack-order result");
        };
        assert_eq!(result.status, AttackOrderStatus::Created);
        for _ in 0..128 {
            if !state.unit(defender_id).unwrap().is_on_map() {
                return;
            }
            state.advance_one_tick();
        }
        panic!("defender was not defeated inside the deterministic tick bound");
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
        let selected_formation_hqs = BTreeSet::new();
        assert!(super::is_stack_representative(
            &lower,
            &state,
            &selection,
            &selected_formation_hqs,
        ));
        assert!(!super::is_stack_representative(
            &upper,
            &state,
            &selection,
            &selected_formation_hqs,
        ));
    }

    #[test]
    fn selected_formation_hq_remains_the_visible_stack_representative() {
        let elevation = Elevation::new(40);
        let (mut state, battalion) = state_and_unit(elevation);
        let headquarters = Unit::new_with_role(
            UnitId::new(1090),
            FactionId::SideA,
            "A-DIV-HQ",
            battalion.position(),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        state.insert_unit(headquarters.clone()).unwrap();

        let selection = MapSelection::default();
        let selected_formation_hqs = BTreeSet::from([headquarters.id()]);
        assert!(!super::is_stack_representative(
            &battalion,
            &state,
            &selection,
            &selected_formation_hqs,
        ));
        assert!(super::is_stack_representative(
            &headquarters,
            &state,
            &selection,
            &selected_formation_hqs,
        ));
    }

    #[test]
    fn one_unit_move_invalidates_only_that_unit_and_affected_stack_mates() {
        let origin = MicroHexCoord::new(0, 0);
        let destination = MicroHexCoord::new(1, 0);
        let distant = MicroHexCoord::new(4, -2);
        let make_map = || {
            let mut map = MicroHexMap::new();
            for coordinate in [origin, destination, distant] {
                map.insert(MicroHexTile::new(
                    coordinate,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
            map
        };
        let make_unit = |id, position| {
            Unit::new(
                UnitId::new(id),
                FactionId::SideA,
                format!("A-{id:02}"),
                position,
                MovementProfile::ProvisionalGround,
            )
        };
        let mut before = GameState::new(make_map());
        before.insert_unit(make_unit(1, origin)).unwrap();
        before.insert_unit(make_unit(2, origin)).unwrap();
        before.insert_unit(make_unit(3, distant)).unwrap();

        let selection = MapSelection::default();
        let formation_selection = crate::operational_ui::FormationSelection::default();
        let mut cache = UnitMarkerSyncCache::default();
        let mut invalidations = PresentationInvalidations::default();
        assert_eq!(
            affected_marker_units(
                &before,
                &selection,
                &formation_selection,
                &invalidations,
                &mut cache,
            ),
            [UnitId::new(1), UnitId::new(2), UnitId::new(3)]
                .into_iter()
                .collect()
        );

        let mut after = GameState::new(make_map());
        after.insert_unit(make_unit(1, destination)).unwrap();
        after.insert_unit(make_unit(2, origin)).unwrap();
        after.insert_unit(make_unit(3, distant)).unwrap();
        invalidations.mark_unit(UnitId::new(1));
        assert_eq!(
            affected_marker_units(
                &after,
                &selection,
                &formation_selection,
                &invalidations,
                &mut cache,
            ),
            [UnitId::new(1), UnitId::new(2)].into_iter().collect()
        );

        let mut progress_only = PresentationInvalidations::default();
        progress_only.mark_unit(UnitId::new(1));
        assert!(
            affected_marker_units(
                &after,
                &selection,
                &formation_selection,
                &progress_only,
                &mut cache,
            )
            .is_empty(),
            "movement progress without coordinate entry must not revisit counters",
        );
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
    fn defeated_units_are_not_startup_or_reconciliation_spawn_work() {
        let (mut state, defender_id, target) = presentation_combat_state();
        advance_until_defeated(&mut state, defender_id);
        let on_map_units = state.units().filter(|unit| unit.is_on_map()).count();
        let defender = state.unit(defender_id).unwrap();
        assert!(!defender.is_on_map());
        assert_eq!(defender.position(), target);
        assert!(
            state
                .oob()
                .battalion_formation_for_unit(defender_id)
                .is_some()
        );

        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(Update, super::reconcile_unit_presentation);
        app.update();

        let marker_ids = app
            .world_mut()
            .query::<&super::UnitMarker>()
            .iter(app.world())
            .map(|marker| marker.0)
            .collect::<BTreeSet<_>>();
        assert_eq!(marker_ids.len(), on_map_units);
        assert!(!marker_ids.contains(&defender_id));
        assert!(
            !app.world()
                .resource::<super::UnitPresentationIndex>()
                .0
                .contains_key(&defender_id)
        );
        assert!(
            app.world()
                .resource::<SimulationResource>()
                .unit(defender_id)
                .is_some()
        );

        app.world_mut().clear_trackers();
        app.update();
        assert!(
            !app.world()
                .is_resource_changed::<super::UnitPresentationIndex>(),
            "a retained off-map unit must not keep reconciliation active",
        );
    }

    #[test]
    fn runtime_defeat_hides_the_existing_marker_but_retains_authoritative_identity() {
        let (state, defender_id, target) = presentation_combat_state();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(MapSelection::default());
        app.insert_resource(crate::operational_ui::FormationSelection::default());
        app.init_resource::<PresentationInvalidations>();
        app.init_resource::<super::UnitMarkerSyncCache>();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(
            Update,
            (
                super::reconcile_unit_presentation,
                super::sync_unit_marker_visibility,
            )
                .chain(),
        );
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            defender_id,
            FactionId::SideB,
            false,
        );
        app.update();

        let marker = app
            .world()
            .resource::<super::UnitPresentationIndex>()
            .0
            .get(&defender_id)
            .unwrap()
            .marker;
        assert_eq!(
            app.world().entity(marker).get::<Visibility>(),
            Some(&Visibility::Visible)
        );

        let mut changed_units = Vec::new();
        {
            let mut simulation = app.world_mut().resource_mut::<SimulationResource>();
            let CommandResult::AttackOrder(result) =
                simulation.apply_command(&defeating_attack(target))
            else {
                panic!("expected an attack-order result");
            };
            assert_eq!(result.status, AttackOrderStatus::Created);
            for _ in 0..128 {
                if !simulation.unit(defender_id).unwrap().is_on_map() {
                    break;
                }
                changed_units.extend_from_slice(simulation.advance_one_tick().changed_units());
            }
            let defender = simulation.unit(defender_id).unwrap();
            assert!(!defender.is_on_map());
            assert_eq!(defender.position(), target);
            assert!(
                simulation
                    .state()
                    .oob()
                    .battalion_formation_for_unit(defender_id)
                    .is_some()
            );
        }
        app.world_mut()
            .resource_mut::<PresentationInvalidations>()
            .mark_units(&changed_units);
        app.update();

        let indexed_marker = app
            .world()
            .resource::<super::UnitPresentationIndex>()
            .0
            .get(&defender_id)
            .unwrap()
            .marker;
        assert_eq!(indexed_marker, marker);
        assert_eq!(
            app.world().entity(marker).get::<Visibility>(),
            Some(&Visibility::Hidden)
        );
        assert!(
            app.world()
                .resource::<SimulationResource>()
                .unit(defender_id)
                .is_some()
        );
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
            6
        );
        assert_eq!(
            echelon_marks
                .iter()
                .filter(|&&echelon| echelon == super::CounterEchelon::Brigade)
                .count(),
            2
        );
        assert_eq!(
            echelon_marks
                .iter()
                .filter(|&&echelon| echelon == super::CounterEchelon::Corps)
                .count(),
            0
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
    fn authoritative_echelons_map_to_nato_markers_and_shared_mesh_strokes() {
        for (kind, echelon, label, segments) in [
            (FormationKind::Regiment, CounterEchelon::Regiment, "III", 3),
            (FormationKind::Brigade, CounterEchelon::Brigade, "X", 2),
            (FormationKind::Division, CounterEchelon::Division, "XX", 4),
            (FormationKind::ArmyCorps, CounterEchelon::Corps, "XXX", 6),
            (FormationKind::Army, CounterEchelon::Army, "XXXX", 8),
            (
                FormationKind::ArmyGroup,
                CounterEchelon::ArmyGroup,
                "XXXXX",
                10,
            ),
        ] {
            assert_eq!(CounterEchelon::for_formation(kind), Some(echelon));
            assert_eq!(super::formation_echelon_marker(kind), Some(label));
            assert_eq!(super::echelon_mesh(echelon).count_vertices(), segments * 4);
        }
        assert_eq!(super::formation_echelon_marker(FormationKind::Force), None);
        assert_eq!(
            super::formation_echelon_marker(FormationKind::AdHocGroup),
            None
        );
    }

    #[test]
    fn startup_hqs_are_authoritative_unique_and_never_army_or_corps() {
        let state = build_provisional_scenario(
            ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                .unwrap(),
        )
        .unwrap();
        let expected = state
            .units()
            .filter(|u| u.role() == ech_sim::UnitRole::Headquarters)
            .map(|u| u.id())
            .collect::<BTreeSet<_>>();
        assert_eq!(expected.len(), 10);
        assert!(!state.oob().formations().any(|f| matches!(
            f.kind(),
            ech_sim::FormationKind::Force
                | ech_sim::FormationKind::Army
                | ech_sim::FormationKind::ArmyCorps
        )));
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.init_resource::<Assets<Mesh>>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(Update, super::reconcile_unit_presentation);
        app.update();
        let markers = app
            .world_mut()
            .query::<&super::UnitMarker>()
            .iter(app.world())
            .map(|m| m.0)
            .collect::<Vec<_>>();
        let state = app.world().resource::<SimulationResource>().state();
        assert_eq!(
            markers.len(),
            markers.iter().copied().collect::<BTreeSet<_>>().len()
        );
        for id in &markers {
            assert!(state.unit(*id).is_some());
        }
        let rendered = markers
            .into_iter()
            .filter(|id| expected.contains(id))
            .collect::<BTreeSet<_>>();
        assert_eq!(rendered, expected);
        for id in rendered {
            let unit = state.unit(id).unwrap();
            let owner = state.oob().hq_formation_for_unit(id).unwrap();
            assert_eq!(owner.hq_unit(), Some(id));
            assert!(!matches!(
                owner.kind(),
                ech_sim::FormationKind::Force
                    | ech_sim::FormationKind::Army
                    | ech_sim::FormationKind::ArmyCorps
            ));
            println!(
                "STARTUP HQ {id} {} {:?} {} {:?} authoritative=true rendered=true",
                owner.id(),
                owner.kind(),
                owner.technical_label(),
                unit.position()
            );
        }
    }

    #[test]
    fn runtime_army_and_corps_keep_physical_hqs_with_correct_visible_markers() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(Update, super::reconcile_unit_presentation);
        app.update();
        let result = app
            .world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::FormArmy {
                issuing_faction: FactionId::SideA,
                subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
            });
        let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
            army, corps, ..
        }) = result
        else {
            panic!("{result:?}");
        };
        app.update();
        let meshes = app.world().resource::<super::CounterSymbolMeshes>();
        assert!(meshes.echelon(CounterEchelon::Army).is_some());
        assert!(meshes.echelon(CounterEchelon::ArmyGroup).is_some());
        let state = app.world().resource::<SimulationResource>().state();
        let before = state.clone();
        for (formation, expected) in std::iter::once((army, CounterEchelon::Army))
            .chain(corps.iter().map(|id| (*id, CounterEchelon::Corps)))
        {
            let record = state.oob().formation(formation).unwrap();
            let unit = state.unit(record.hq_unit().unwrap()).unwrap();
            assert_eq!(
                counter_symbols(unit, state),
                Some((CounterRoleSymbol::Headquarters, expected))
            );
            assert!(
                app.world()
                    .resource::<super::UnitPresentationIndex>()
                    .0
                    .contains_key(&unit.id())
            );
            let text = super::headquarters_hover_text(state, unit.position());
            assert!(
                text.contains(&format!(
                    "{} HQ | {} [{}]",
                    expected.marker().unwrap(),
                    record.technical_label(),
                    formation
                )),
                "{text}"
            );
        }
        assert_eq!(state, &before);
        let marks = app
            .world_mut()
            .query::<&super::CounterEchelonMark>()
            .iter(app.world())
            .map(|m| m.0)
            .collect::<Vec<_>>();
        assert_eq!(
            marks.iter().filter(|m| **m == CounterEchelon::Army).count(),
            1
        );
        assert_eq!(
            marks
                .iter()
                .filter(|m| **m == CounterEchelon::Corps)
                .count(),
            corps.len()
        );
    }

    #[test]
    fn runtime_created_corps_headquarters_gains_a_presentation_counter() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let initial_units = state.units().len();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(Update, super::reconcile_unit_presentation);
        app.update();

        let initial_corps_marks = app
            .world_mut()
            .query::<&super::CounterEchelonMark>()
            .iter(app.world())
            .filter(|mark| mark.0 == CounterEchelon::Corps)
            .count();
        let result = app
            .world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
            });
        let headquarters_unit = match result {
            CommandResult::CorpsCreation(CorpsCreationResult::Created {
                headquarters_unit,
                ..
            }) => headquarters_unit,
            unexpected => panic!("expected runtime Corps creation, got {unexpected:?}"),
        };

        app.update();

        let marker_ids = app
            .world_mut()
            .query::<&super::UnitMarker>()
            .iter(app.world())
            .map(|marker| marker.0)
            .collect::<BTreeSet<_>>();
        assert_eq!(marker_ids.len(), initial_units + 1);
        assert!(marker_ids.contains(&headquarters_unit));
        assert!(
            app.world()
                .resource::<super::UnitPresentationIndex>()
                .0
                .contains_key(&headquarters_unit)
        );
        let corps_marks = app
            .world_mut()
            .query::<&super::CounterEchelonMark>()
            .iter(app.world())
            .filter(|mark| mark.0 == CounterEchelon::Corps)
            .count();
        assert_eq!(corps_marks, initial_corps_marks + 1);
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
    fn map_pins_only_mark_selected_units_and_hqs_across_zoom_without_simulation_changes() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::operational_ui::FormationSelection>();
        app.init_resource::<crate::overview::Overview>();
        app.init_resource::<crate::combat::CombatVisibilityPolicy>();
        app.init_resource::<super::UnitMarkerSyncCache>();
        app.init_resource::<PresentationInvalidations>();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(
            Update,
            (
                super::sync_unit_marker_positions,
                super::sync_unit_marker_visibility,
                super::sync_stack_badges,
            )
                .chain(),
        );
        let selected = UnitId::new(1001);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            selected,
            FactionId::SideA,
            false,
        );
        app.update();
        let visible_ids = |app: &mut App| {
            app.world_mut()
                .query::<(&super::UnitMarker, &Visibility)>()
                .iter(app.world())
                .filter_map(|(marker, visibility)| {
                    (*visibility == Visibility::Visible).then_some(marker.0)
                })
                .collect::<BTreeSet<_>>()
        };
        let close_ids = visible_ids(&mut app);
        assert_eq!(close_ids, BTreeSet::from([selected]));
        assert!(app.world_mut().query_filtered::<&Visibility, Or<(With<super::StackCountMark>, With<super::StackBadgeBacking>)>>()
            .iter(app.world()).all(|visibility| *visibility == Visibility::Hidden));

        app.world_mut()
            .resource_mut::<crate::overview::Overview>()
            .enabled = true;
        app.update();
        assert_eq!(visible_ids(&mut app), BTreeSet::from([selected]));
        assert!(
            app.world_mut()
                .query_filtered::<&Visibility, With<super::StackCountMark>>()
                .iter(app.world())
                .all(|visibility| *visibility == Visibility::Hidden)
        );

        let (formation, hq) = before
            .oob()
            .formations()
            .find_map(|formation| {
                formation.hq_unit().and_then(|hq| {
                    before
                        .unit(hq)
                        .filter(|unit| {
                            unit.is_on_map()
                                && unit.position() != before.unit(selected).unwrap().position()
                        })
                        .map(|_| (formation.id(), hq))
                })
            })
            .unwrap();
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(formation);
        app.update();
        assert_eq!(visible_ids(&mut app), BTreeSet::from([selected, hq]));
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .clear();

        app.world_mut()
            .resource_mut::<crate::overview::Overview>()
            .enabled = false;
        app.update();
        assert_eq!(visible_ids(&mut app), close_ids);

        app.insert_resource(crate::combat::CombatVisibilityPolicy::for_factions(
            true, false,
        ));
        app.update();
        assert!(
            visible_ids(&mut app)
                .iter()
                .all(|id| { before.unit(*id).unwrap().faction() == FactionId::SideA })
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn unit_highlighting_is_idle_until_selection_changes() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = build_provisional_scenario(map).unwrap();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(MapSelection::default());
        app.insert_resource(crate::operational_ui::FormationSelection::default());
        app.init_resource::<super::UnitMarkerSyncCache>();
        app.init_resource::<PresentationInvalidations>();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Startup, super::setup_unit_presentation);
        app.add_systems(
            Update,
            (
                super::sync_unit_marker_visibility,
                super::apply_unit_highlighting,
            )
                .chain(),
        );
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
    #[test]
    fn corps_highlight_matches_commander_colour_and_distinguishes_reporting_hqs() {
        let mut state = SimulationResource::provisional().state().clone();
        let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        let mut selection = crate::operational_ui::FormationSelection::default();
        selection.select(corps);
        let before = state.clone();
        let mut highlight = super::FormationHighlight::default();
        highlight.refresh(&state, &selection);
        for child in state
            .oob()
            .effective_children(corps, state.clock().elapsed())
        {
            let hq = child.hq_unit().unwrap();
            assert!(highlight.units.contains(&hq));
            assert_eq!(
                highlight.accent_for([&hq]),
                Some(crate::military::accent(child.id()))
            );
        }
        assert_eq!(
            highlight.accent_for([&UnitId::new(1001)]),
            Some(crate::military::accent(corps))
        );
        assert_eq!(highlight.accent_for([&UnitId::new(2001)]), None);
        assert_eq!(selection.selected(), Some(corps));
        assert_eq!(state, before);
    }

    #[test]
    fn formation_highlight_caches_effective_members_without_changing_selection_or_authority() {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let before = state.clone();
        let mut selected = crate::operational_ui::FormationSelection::default();
        let formation = ech_sim::FormationId::new(110);
        selected.select(formation);
        let mut highlight = super::FormationHighlight::default();
        highlight.refresh(state, &selected);
        let mut expected = state
            .oob()
            .effective_descendant_unit_ids(formation, state.clock().elapsed())
            .into_iter()
            .collect::<BTreeSet<_>>();
        expected.extend(
            state
                .oob()
                .command_node_formation(formation)
                .and_then(ech_sim::FormationRecord::hq_unit),
        );
        assert!(!expected.is_empty());
        assert_eq!(highlight.units, expected);
        let rebuilds = highlight.rebuilds;
        for _ in 0..40 {
            highlight.refresh(state, &selected);
        }
        assert_eq!(highlight.rebuilds, rebuilds);
        assert_eq!(state, &before);
        selected.clear();
        highlight.refresh(state, &selected);
        assert!(highlight.units.is_empty());
    }
    #[test]
    fn shared_counter_world_slots_remain_inside_the_actual_occupied_hex() {
        for coord in [
            MicroHexCoord::new(-2, -1),
            MicroHexCoord::new(0, 0),
            MicroHexCoord::new(1, -3),
        ] {
            let centre = crate::map_layout::micro_hex_center_xz(coord);
            for x in [-27., -22., 0., 22., 27.] {
                for y in [-27., -22., 0., 22., 27.] {
                    let offset = super::local_counter_ground_offset(Vec2::new(x, y));
                    assert_eq!(
                        crate::map_layout::micro_hex_at_world_xz(centre + offset),
                        Some(coord)
                    );
                    assert!(offset.length() < crate::map_layout::HEX_SIDE * 0.36);
                    assert_eq!(
                        offset,
                        -super::local_counter_ground_offset(-Vec2::new(x, y))
                    );
                }
            }
        }
    }
}
