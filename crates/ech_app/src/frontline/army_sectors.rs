//! Selected command context, derived exclusively from committed Army responsibility.
//! Geometry, palette, labels and selection are disposable client presentation.
use super::*;
use crate::operational_ui::FormationSelection;
use ech_sim::{ArmyFrontageAudit, ArmyFrontageStatus, FrontageCoverageCondition as Coverage};

/// Focused cache dependencies include departing contacts as well as new arrivals.
#[derive(Default)]
pub(crate) struct CoverageWatch {
    units: BTreeSet<ech_sim::UnitId>,
    members: BTreeSet<ech_sim::UnitId>,
    coordinates: BTreeSet<MicroHexCoord>,
    membership_stamp: Vec<(FrontLineOrderId, [u64; 6])>,
}
impl CoverageWatch {
    pub(crate) fn refresh(
        &mut self,
        state: &ech_sim::GameState,
        sources: impl IntoIterator<Item = FrontLineOrderId>,
    ) {
        let sources = sources.into_iter().collect::<Vec<_>>();
        let stamp = sources
            .iter()
            .map(|id| {
                let s = source_stamp(state, *id);
                (*id, [s[0], s[1], s[2], s[3], s[4], s[7]])
            })
            .collect::<Vec<_>>();
        if self.membership_stamp == stamp {
            return;
        }
        self.membership_stamp = stamp;
        self.units.clear();
        self.coordinates.clear();
        for source in sources {
            if let Some(line) = state.front_line_order(source) {
                self.units.extend(line.deployment().unit_ids());
            }
            let anchors = state
                .committed_frontage_topology(source)
                .into_iter()
                .flat_map(|t| &t.components)
                .flat_map(|c| &c.edges)
                .map(|e| e.friendly())
                .chain(
                    state
                        .fallback_for_source(source)
                        .into_iter()
                        .flat_map(|p| p.cells.iter().copied()),
                );
            for anchor in anchors {
                self.coordinates.insert(anchor);
                self.coordinates
                    .extend(anchor.checked_neighbours().into_iter().flatten());
            }
        }
        self.members = self.units.clone();
        for cell in &self.coordinates {
            self.units.extend(state.occupants_at(*cell));
        }
    }
    pub(crate) fn changed(
        &mut self,
        state: &ech_sim::GameState,
        invalidations: &PresentationInvalidations,
    ) -> bool {
        let changes = invalidations.changed_units();
        if changes.is_empty() || (self.units.is_empty() && self.coordinates.is_empty()) {
            return false;
        }
        // Probe only this context's retained IDs and bounded local occupancy. A
        // moving world outside this frontage must not induce a world-unit pass.
        let affected = self
            .units
            .iter()
            .filter(|id| changes.contains(id))
            .copied()
            .collect::<Vec<_>>();
        let mut changed = !affected.is_empty();
        for id in affected {
            if !self.members.contains(&id)
                && state
                    .unit(id)
                    .is_none_or(|u| !self.coordinates.contains(&u.position()))
            {
                self.units.remove(&id);
            }
        }
        for cell in &self.coordinates {
            for id in state.occupants_at(*cell) {
                if changes.contains(id) && self.units.insert(*id) {
                    changed = true;
                }
            }
        }
        changed
    }
}

pub(crate) fn coverage_is_current(state: &ech_sim::GameState, source: FrontLineOrderId) -> bool {
    state.fallback_for_source(source).is_none_or(|p| {
        !p.phase.holds_responsibility() || p.phase == ech_sim::FallbackPhase::Complete
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OverlayStamp {
    source: FrontLineOrderId,
    selected: FormationId,
    delegation: u64,
    coverage: bool,
    gap_index: usize,
    sources: Vec<(FrontLineOrderId, [u64; 10])>,
}

#[derive(Default, Resource)]
pub(crate) struct ArmySectorOverlay {
    stamp: Option<OverlayStamp>,
    watch: CoverageWatch,
    pub(crate) audit: Option<ArmyFrontageAudit>,
    pub(crate) legend: String,
    layers: BTreeMap<u64, ManagedMeshLayer>,
    materials: BTreeMap<(u64, bool), Handle<StandardMaterial>>,
    labels: Vec<Entity>,
    label_specs: Vec<(String, Vec3, Color, Vec3)>,
    geometry: BTreeMap<u64, (GeneratedGeometry, bool)>,
    pub(crate) rebuilds: u64,
}

#[derive(Component)]
pub(super) struct SectorLabel(Vec3, Vec3);
#[derive(Component)]
pub(crate) struct SectorLegend;

impl SectorLegend {
    /// Capture the actual rendered panel, including wrapped text and UI/DPI scale.
    /// This is a passive presentation hit test, shared by the normal pointer owner.
    pub(crate) fn captures(
        window: &Window,
        node: &ComputedNode,
        transform: &UiGlobalTransform,
        visibility: &Visibility,
    ) -> bool {
        *visibility != Visibility::Hidden
            && !node.is_empty()
            && window
                .physical_cursor_position()
                .is_some_and(|cursor| node.contains_point(*transform, cursor))
    }
}

pub(super) fn setup(mut commands: Commands) {
    commands.spawn((
        Name::new("Army responsibility legend"),
        SectorLegend,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(crate::ui_theme::IVORY),
        BackgroundColor(crate::ui_theme::GRAPHITE),
        crate::ui_theme::UiPointerSurface,
        Node {
            position_type: PositionType::Absolute,
            right: px(12.),
            bottom: px(18.),
            width: px(370.),
            padding: UiRect::all(px(8.)),
            ..default()
        },
        Visibility::Hidden,
        ZIndex(12),
    ));
}

pub(crate) fn selected_context(
    state: &ech_sim::GameState,
    selected: Option<FormationId>,
) -> Option<(FrontLineOrderId, FormationId)> {
    let selected = selected?;
    let record = state.oob().formation(selected)?;
    let army = if record.kind() == FormationKind::Army {
        selected
    } else {
        state
            .oob()
            .effective_parent(selected, state.clock().elapsed())?
            .id()
    };
    let source = state.front_line_order_for_formation(army)?.id();
    let delegation = state.army_delegation(source)?;
    (selected == army || delegation.children.contains_key(&selected)).then_some((source, selected))
}

pub(crate) fn source_stamp(state: &ech_sim::GameState, source: FrontLineOrderId) -> [u64; 10] {
    let line = state.front_line_order(source);
    [
        line.map_or(0, |l| l.revision()),
        state.front_line_projection_revision(source).unwrap_or(0),
        state.front_line_effective_generation(source).unwrap_or(0),
        state
            .committed_frontage_topology(source)
            .map_or(0, |t| t.responsibility_revision),
        line.map_or(0, |l| l.deployment().revision()),
        state.defensive_operation(source).map_or(0, |d| d.revision),
        state
            .offensive_plan_for_source(source)
            .map_or(0, |p| p.revision),
        state.fallback_for_source(source).map_or(0, |p| p.revision),
        state
            .offensive_plan_for_source(source)
            .map_or(0, |p| p.execution.planner_revision),
        line.and_then(|l| state.operational_summary(l.commanding_formation()))
            .map_or(0, |s| s.revision),
    ]
}

fn status_label(status: ArmyFrontageStatus) -> &'static str {
    match status {
        ArmyFrontageStatus::Complete => "Complete ordinary delegation",
        ArmyFrontageStatus::ProjectionPending => "Projection pending - sector overlay incomplete",
        ArmyFrontageStatus::Unresolved => "Responsibility unresolved - sector overlay incomplete",
        ArmyFrontageStatus::MultiComponent => "Multiple components - sector overlay incomplete",
        ArmyFrontageStatus::Fallback => "Fallback - relinquished frontage is not shown as owned",
        ArmyFrontageStatus::DelegationGap => {
            "DelegationGap - responsibility requires reconsideration"
        }
    }
}

/// Stable muted colours supplement labels and boundary ticks; never simulation input.
fn sector_color(id: FormationId, dim: bool) -> Color {
    let palette = [
        [0.49, 0.77, 0.78],
        [0.82, 0.70, 0.46],
        [0.66, 0.66, 0.85],
        [0.70, 0.79, 0.57],
    ];
    let [r, g, b] = palette[id.value() as usize % palette.len()];
    let scale = if dim { 0.42 } else { 1.0 };
    Color::srgb(r * scale, g * scale, b * scale)
}

/// Select complete shared joins by authoritative edge identity, never by proximity.
fn sector_segments(
    parent_edges: &[FrontLineEdge],
    parent_segments: &[FrontLineWorldEdge],
    audit: &ArmyFrontageAudit,
) -> Option<Vec<Vec<FrontLineWorldEdge>>> {
    if parent_edges.len() != parent_segments.len() {
        return None;
    }
    let indexed = parent_edges
        .iter()
        .copied()
        .zip(parent_segments.iter().copied())
        .collect::<BTreeMap<_, _>>();
    audit
        .sectors
        .iter()
        .map(|s| s.edges.iter().map(|e| indexed.get(e).copied()).collect())
        .collect()
}

fn boundary_ticks(edges: &[FrontLineEdge], segments: &[FrontLineWorldEdge], data: &mut MeshData) {
    let mut ends = BTreeMap::<BoundaryEndpoint, (usize, Vec3, Vec2)>::new();
    for (edge, segment) in edges.iter().zip(segments) {
        let Some(physical) = edge.physical_edge() else {
            continue;
        };
        let (start, end) = segment.world_segment(0.205);
        for (corner, point) in physical.endpoints().into_iter().zip([start, end]) {
            let entry = ends
                .entry(corner)
                .or_insert((0, point, segment.friendly_direction));
            entry.0 += 1;
        }
    }
    for (_, (count, point, direction)) in ends {
        if count != 1 {
            continue;
        }
        let across = Vec3::new(direction.x, 0., direction.y) * 0.43;
        crate::offensive::ribbon(data, point - across, point + across, 0.07);
        crate::offensive::diamond(data, point, 0.13, false);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    formations: Res<FormationSelection>,
    units: Res<MapSelection>,
    invalidations: Res<PresentationInvalidations>,
    toolbar: Res<crate::toolbar::ToolbarState>,
    panel: Res<crate::defensive::DefensivePanel>,
    mut projections: ResMut<EffectiveFrontLineCache>,
    mut overlay: ResMut<ArmySectorOverlay>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut legend: Query<(&mut Text, &mut Visibility), With<SectorLegend>>,
) {
    let state = simulation.state();
    let selected = if toolbar.context() == crate::toolbar::ToolbarContext::UnitSelection {
        units
            .single_selected_unit()
            .and_then(|id| state.oob().hq_formation_for_unit(id))
            .map(ech_sim::FormationRecord::id)
    } else {
        formations.selected()
    };
    let context = selected_context(state, selected);
    let stamp = context.and_then(|(source, selected)| {
        let d = state.army_delegation(source)?;
        let mut sources = vec![(source, source_stamp(state, source))];
        sources.extend(
            d.children
                .values()
                .map(|id| (*id, source_stamp(state, *id))),
        );
        Some(OverlayStamp {
            source,
            selected,
            delegation: d.revision,
            coverage: panel.coverage_overlay_enabled(),
            gap_index: panel.coverage_gap_index(),
            sources,
        })
    });
    let local_changed = overlay.watch.changed(state, &invalidations);
    if stamp == overlay.stamp && !local_changed {
        return;
    }
    overlay.watch.refresh(
        state,
        stamp
            .as_ref()
            .into_iter()
            .flat_map(|s| s.sources.iter().map(|(id, _)| *id)),
    );
    overlay.stamp = stamp.clone();
    overlay.rebuilds += 1;
    overlay.audit = None;
    overlay.legend.clear();
    let Some(stamp) = stamp else {
        for label in overlay.labels.drain(..) {
            commands.entity(label).despawn();
        }
        for layer in overlay.layers.values_mut() {
            if let ManagedMeshChange::Hide(entity) =
                layer.apply(GeneratedGeometry::Empty, &mut meshes)
            {
                commands.entity(entity).insert(Visibility::Hidden);
            }
        }
        overlay.label_specs.clear();
        overlay.geometry.clear();
        if let Ok((mut text, mut visible)) = legend.single_mut() {
            text.clear();
            *visible = Visibility::Hidden;
        }
        return;
    };
    let Some(audit) = state.army_frontage_audit(stamp.source) else {
        return;
    };
    let mut text = format!(
        "ARMY / CORPS RESPONSIBILITY\n{}\nDelegationGap {} | Overlap {}",
        status_label(audit.status),
        audit.delegation_gaps.len(),
        audit.overlaps.len()
    );
    let mut geometry = Vec::<(u64, GeneratedGeometry, Color, bool)>::new();
    let mut labels = Vec::<(String, Vec3, Color, Vec3)>::new();
    let complete = audit.status == ArmyFrontageStatus::Complete;
    let shared = if complete || audit.status == ArmyFrontageStatus::Fallback {
        projections.result(state, audit.source);
        projections
            .entries
            .get(&audit.source)
            .filter(|c| c.stamp == c.presented_stamp)
            .and_then(|c| {
                let edges = c.topology.as_ref()?.components.first()?.edges.as_slice();
                sector_segments(edges, c.world_edges.as_deref()?, &audit)
            })
    } else {
        None
    };
    if complete && shared.is_none() {
        text.push_str("\nGeometry incomplete - sectors withheld");
    }
    let mut gap_meshes: [MeshData; 3] = std::array::from_fn(|_| MeshData::default());
    let mut gap_details = Vec::new();
    for (index, sector) in audit.sectors.iter().enumerate() {
        let selected = stamp.selected == sector.corps;
        let dim = stamp.selected != audit.army && !selected;
        let name = state
            .oob()
            .formation(sector.corps)
            .map_or("Corps", |f| f.technical_label());
        let label = format!("XXX  {name}");
        text.push_str(&format!(
            "\n{}{} | CoverageGap {} | Critical {}",
            if selected { "> " } else { "" },
            label,
            sector.coverage_gaps,
            sector.critical_gaps
        ));
        if let Some(segments) = shared
            .as_ref()
            .and_then(|s| s.get(index))
            .filter(|s| !s.is_empty())
        {
            let mut data = match front_line_world_rail_geometry(
                segments,
                if dim { 0.04 } else { 0.10 },
                0.202,
                false,
            ) {
                GeneratedGeometry::NonEmpty(data) => data,
                GeneratedGeometry::Empty => MeshData::default(),
            };
            boundary_ticks(&sector.edges, segments, &mut data);
            geometry.push((
                u64::from(sector.corps.value()),
                GeneratedGeometry::from_mesh_data(data),
                sector_color(sector.corps, dim),
                dim,
            ));
            let anchor = rear_label_anchor(segments);
            labels.push((
                label,
                anchor,
                sector_color(sector.corps, false),
                Vec3::new(
                    segments[segments.len() / 2].friendly_direction.x,
                    0.,
                    segments[segments.len() / 2].friendly_direction.y,
                ),
            ));
        }
        if let Some(phase) = sector.fallback_phase {
            text.push_str(&format!(" | {phase:?}"));
            if phase.holds_responsibility()
                && let Some(plan) = state.fallback_for_source(sector.source)
            {
                if let Some(points) = plan
                    .cells
                    .iter()
                    .map(|cell| crate::offensive::world_cell(state, *cell))
                    .collect::<Option<Vec<_>>>()
                    .filter(|p| !p.is_empty())
                {
                    let mut rear = MeshData::default();
                    for pair in points.windows(2) {
                        crate::offensive::ribbon(
                            &mut rear,
                            pair[0] + Vec3::Y * 0.13,
                            pair[1] + Vec3::Y * 0.13,
                            if dim { 0.035 } else { 0.08 },
                        );
                    }
                    for point in [points[0], points[points.len() - 1]] {
                        crate::offensive::diamond(&mut rear, point + Vec3::Y * 0.13, 0.20, false);
                    }
                    geometry.push((
                        u64::from(sector.corps.value()),
                        GeneratedGeometry::from_mesh_data(rear),
                        sector_color(sector.corps, dim),
                        dim,
                    ));
                    labels.push((
                        format!("XXX  {name} rear {phase:?}"),
                        points[points.len() / 2] + Vec3::Y * 0.15,
                        sector_color(sector.corps, false),
                        sector
                            .edges
                            .first()
                            .and_then(|edge| {
                                Some(
                                    crate::offensive::world_cell(state, edge.friendly())?
                                        - crate::offensive::world_cell(state, edge.opposing())?,
                                )
                            })
                            .unwrap_or(Vec3::ZERO)
                            .normalize_or_zero(),
                    ));
                } else {
                    text.push_str(" | rear geometry incomplete");
                }
            }
        }
        if stamp.coverage {
            if let Some(physical) = state.physical_frontage_observation(sector.source) {
                text.push_str(&format!("\nPhysical: {}/{} | incoming {} | empty {} | stack +{}\nReserve: {} available / {} committed",
                    physical.occupied(), physical.required(), physical.incoming(), physical.empty(),
                    physical.ordinary_stacked_surplus, physical.reserve_available, physical.reserve_committed));
                for position in physical
                    .positions
                    .iter()
                    .filter(|p| p.primary.is_none() && p.incoming.is_none())
                    .take(3)
                {
                    text.push_str(&format!(
                        "\n  ({},{}) {:?}",
                        position.coordinate.q(),
                        position.coordinate.r(),
                        position.reason
                    ));
                }
            }
            let coverage = coverage_is_current(state, sector.source)
                .then(|| state.frontage_coverage_observation(sector.source))
                .flatten();
            if let Some(coverage) = &coverage {
                text.push_str(&format!(
                    "\n  Repairing {} units",
                    coverage.closing_units.len()
                ));
                for window in &coverage.windows {
                    let (layer, radius, filled) = match window.condition {
                        Coverage::Covered => continue,
                        Coverage::Thin => (0, 0.30, false),
                        Coverage::Gap => (1, 0.48, false),
                        Coverage::CriticalGap => (2, 0.60, true),
                    };
                    if let Some(point) = crate::offensive::world_cell(state, window.anchor) {
                        crate::offensive::diamond(
                            &mut gap_meshes[layer],
                            point + Vec3::Y * 0.12,
                            radius,
                            filled,
                        );
                    }
                }
            }
            let diagnostics = state.critical_gap_diagnostics(sector.source);
            for diagnostic in diagnostics {
                let Some(anchor) = diagnostic.anchor else {
                    text.push_str(&format!("\n  Coverage status: {:?}", diagnostic.reasons));
                    continue;
                };
                let power = diagnostic
                    .anchor
                    .and_then(|anchor| {
                        coverage.as_ref().and_then(|coverage| {
                            coverage.windows.iter().find(|w| w.anchor == anchor)
                        })
                    })
                    .map_or(String::new(), |w| {
                        format!(
                            "Present {} / {} required | Incoming {}",
                            w.present_power, w.required_power, w.incoming_power
                        )
                    });
                gap_details.push(format!(
                    "C{} ({}, {})\n{}\n{:?}",
                    sector.corps,
                    anchor.q(),
                    anchor.r(),
                    power,
                    diagnostic.reasons
                ));
            }
        }
    }
    if stamp.coverage {
        if !gap_details.is_empty() {
            let index = stamp.gap_index % gap_details.len();
            text.push_str(&format!(
                "\nCritical gap {}/{} (Next Critical gap)\n{}",
                index + 1,
                gap_details.len(),
                gap_details[index]
            ));
        }
        text.push_str("\nSmall hollow: Thin | Hollow: CoverageGap\nFilled: CriticalGap | ticks: Corps boundary");
    }
    for (i, data) in gap_meshes.into_iter().enumerate() {
        geometry.push((
            u64::MAX - i as u64,
            GeneratedGeometry::from_mesh_data(data),
            [
                Color::srgb(0.85, 0.74, 0.35),
                Color::srgb(0.95, 0.55, 0.16),
                Color::srgb(0.95, 0.22, 0.22),
            ][i],
            false,
        ));
    }
    let next_ids = geometry
        .iter()
        .map(|(id, _, _, _)| *id)
        .collect::<BTreeSet<_>>();
    for (id, layer) in &mut overlay.layers {
        if !next_ids.contains(id)
            && let ManagedMeshChange::Hide(entity) =
                layer.apply(GeneratedGeometry::Empty, &mut meshes)
        {
            commands.entity(entity).insert(Visibility::Hidden);
        }
    }
    overlay.geometry.retain(|id, _| next_ids.contains(id));
    for (id, data, color, dim) in geometry {
        if overlay
            .geometry
            .get(&id)
            .is_some_and(|(old, old_dim)| old == &data && *old_dim == dim)
        {
            continue;
        }
        overlay.geometry.insert(id, (data.clone(), dim));
        let material = overlay
            .materials
            .entry((id, dim))
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: color,
                    unlit: true,
                    ..default()
                })
            })
            .clone();
        let layer = overlay.layers.entry(id).or_default();
        match layer.apply(data, &mut meshes) {
            ManagedMeshChange::Spawn(mesh) => {
                let entity = commands
                    .spawn((
                        Name::new("Corps responsibility span"),
                        Mesh3d(mesh),
                        bevy::light::NotShadowCaster,
                        MeshMaterial3d(material),
                        Transform::default(),
                        Visibility::Visible,
                    ))
                    .id();
                layer.set_entity(entity);
            }
            ManagedMeshChange::Show(entity) => {
                commands
                    .entity(entity)
                    .insert((Visibility::Visible, MeshMaterial3d(material)));
            }
            ManagedMeshChange::Hide(entity) => {
                commands.entity(entity).insert(Visibility::Hidden);
            }
            ManagedMeshChange::None => {}
        }
    }
    if labels != overlay.label_specs {
        for label in overlay.labels.drain(..) {
            commands.entity(label).despawn();
        }
        overlay.label_specs = labels.clone();
        for (text, anchor, color, rear) in labels {
            let entity = commands
                .spawn((
                    Name::new("Corps sector label"),
                    SectorLabel(anchor, rear),
                    Text::new(text),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..default()
                    },
                    TextColor(color),
                    BackgroundColor(Color::srgba(0.02, 0.035, 0.045, 0.92)),
                    Node {
                        position_type: PositionType::Absolute,
                        padding: UiRect::axes(px(4.), px(2.)),
                        ..default()
                    },
                    Visibility::Hidden,
                    ZIndex(5),
                ))
                .id();
            overlay.labels.push(entity);
        }
    }
    if let Ok((mut output, mut visible)) = legend.single_mut() {
        **output = format!(
            "Corps boundaries   /   {} sectors\n{} gaps   ·   {} critical   ·   {} overlaps\nHollow   Thin or open     Filled   Critical",
            audit.sectors.len(),
            audit.sectors.iter().map(|s| s.coverage_gaps).sum::<usize>(),
            audit.sectors.iter().map(|s| s.critical_gaps).sum::<usize>(),
            audit.overlaps.len()
        );
        *visible = if stamp.coverage {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    overlay.legend = text;
    overlay.audit = Some(audit);
}

// Full observations live in the developer drawer. Only the compact key
// accompanies defensive coverage, and only inside the usable map.
pub(super) fn place_key(
    hud: Option<Res<crate::hud::HudLayout>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    mut key: Query<&mut Node, With<SectorLegend>>,
) {
    let (Some(hud), Ok(window), Ok(mut node)) = (hud, windows.single(), key.single_mut()) else {
        return;
    };
    let size =
        crate::ui_theme::UiScaleContext::from_window(window, scale.as_deref().map_or(1., |s| s.0))
            .logical_size();
    let area =
        crate::playable_encounter::usable_map(Rect::from_corners(Vec2::ZERO, size), |role| {
            hud.rect(role)
        });
    let Some(area) = area.filter(|r| r.width() >= 396. && r.height() >= 220.) else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    let right = px(size.x - area.max.x + 12.);
    let bottom = px(size.y - area.max.y + 12.);
    if node.right != right || node.bottom != bottom || node.display != Display::Flex {
        node.right = right;
        node.bottom = bottom;
        node.display = Display::Flex;
    }
}

/// Centre of responsibility, displaced several hex widths to the friendly rear.
fn rear_label_anchor(segments: &[FrontLineWorldEdge]) -> Vec3 {
    let midpoint = segments[segments.len() / 2];
    let (a, b) = midpoint.world_segment(0.25);
    (a + b) * 0.5
        + Vec3::new(
            midpoint.friendly_direction.x,
            0.,
            midpoint.friendly_direction.y,
        ) * 5.0
}

#[derive(Default)]
pub(super) struct LabelLayoutCache {
    stamp: Vec<i64>,
    watch: CoverageWatch,
}

fn label_candidate(anchor: Vec2, size: Vec2, blocked: &[Rect], rear: Vec2) -> Option<Rect> {
    let tangent = Vec2::new(-rear.y, rear.x);
    for (depth, side) in [
        (0., 0.),
        (32., 0.),
        (64., 0.),
        (32., 80.),
        (32., -80.),
        (96., 80.),
        (96., -80.),
        (128., 0.),
    ] {
        let centre = anchor + rear * depth + tangent * side;
        let rect = Rect::from_center_size(centre, Vec2::new(104., 32.));
        if rect.min.x >= 8.
            && rect.min.y >= 80.
            && rect.max.x < size.x - 8.
            && rect.max.y < size.y - 112.
            && !blocked.iter().any(|b| {
                rect.min.x < b.max.x
                    && rect.max.x > b.min.x
                    && rect.min.y < b.max.y
                    && rect.max.y > b.min.y
            })
        {
            return Some(rect);
        }
    }
    None
}

type LabelObstacleFilter = (
    Without<SectorLabel>,
    Or<(
        With<crate::hud::HudPanel>,
        With<SectorLegend>,
        With<crate::defensive::PanelRoot>,
        With<crate::toolbar::ToolbarRoot>,
        With<crate::operational_ui::InspectorPanel>,
    )>,
);

/// Rebuild only for material camera/layout/context/local occupancy changes.
/// Counter obstacles come from bounded coordinate lookups around selected labels.
#[allow(clippy::too_many_arguments)]
pub(super) fn position_labels(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    simulation: Res<SimulationResource>,
    overlay: Res<ArmySectorOverlay>,
    invalidations: Res<PresentationInvalidations>,
    panels: Query<(&ComputedNode, &UiGlobalTransform, &Visibility), LabelObstacleFilter>,
    mut cache: Local<LabelLayoutCache>,
    mut labels: Query<(Entity, &SectorLabel, &mut Node, &mut Visibility), Without<SectorLegend>>,
) {
    let (Ok((camera, transform)), Ok(window)) = (cameras.single(), windows.single()) else {
        return;
    };
    let ui =
        crate::ui_theme::UiScaleContext::from_window(window, scale.as_deref().map_or(1., |s| s.0));
    let mut stamp = transform
        .to_matrix()
        .to_cols_array()
        .into_iter()
        .chain(camera.clip_from_view().to_cols_array())
        .map(|v| (v * 1000.).round() as i64)
        .collect::<Vec<_>>();
    stamp.extend([
        ui.logical_size().x as i64,
        ui.logical_size().y as i64,
        overlay.rebuilds as i64,
    ]);
    let factor = window.scale_factor() * scale.as_deref().map_or(1., |s| s.0);
    let mut blocked = Vec::new();
    for (node, transform, visibility) in &panels {
        if *visibility == Visibility::Hidden || node.is_empty() {
            continue;
        }
        let centre = transform.translation;
        let rect = Rect::from_center_size(centre / factor, node.size() / factor);
        stamp.extend([
            rect.min.x as i64,
            rect.min.y as i64,
            rect.max.x as i64,
            rect.max.y as i64,
        ]);
        blocked.push(rect);
    }
    let state = simulation.state();
    if cache.stamp == stamp && !cache.watch.changed(state, &invalidations) {
        return;
    }
    cache.stamp = stamp;
    cache.watch.coordinates.clear();
    cache.watch.units.clear();
    // Stable label order, independent of ECS archetype iteration.
    let mut ids = labels.iter().map(|(id, _, _, _)| id).collect::<Vec<_>>();
    ids.sort_by_key(|id| id.to_bits());
    for id in ids {
        let Ok((_, label, mut node, mut visible)) = labels.get_mut(id) else {
            continue;
        };
        let project = |p| {
            camera
                .world_to_viewport(transform, p)
                .ok()
                .and_then(|p| ui.screen_to_ui(p))
        };
        let Some(point) = project(label.0) else {
            *visible = Visibility::Hidden;
            continue;
        };
        // Bound collision work to the local hex neighbourhood, never all units.
        let coordinate =
            crate::map_layout::world_xz_to_fractional_axial(Vec2::new(label.0.x, label.0.z))
                .map(|p| MicroHexCoord::new(p.x.round() as i32, p.y.round() as i32));
        let mut obstacles = blocked.clone();
        if let Some(coordinate) = coordinate {
            for dq in -3..=3 {
                for dr in -3..=3 {
                    let cell = MicroHexCoord::new(coordinate.q() + dq, coordinate.r() + dr);
                    cache.watch.coordinates.insert(cell);
                    cache.watch.units.extend(state.occupants_at(cell));
                    if state.occupants_at(cell).is_empty() {
                        continue;
                    }
                    if let Some(p) = crate::offensive::world_cell(state, cell).and_then(project) {
                        obstacles.push(Rect::from_center_size(p, Vec2::new(40., 32.)));
                    }
                }
            }
        }
        let rear =
            project(label.0 + label.1).map_or(Vec2::ZERO, |p| (p - point).normalize_or_zero());
        if let Some(rect) = label_candidate(point, ui.logical_size(), &obstacles, rear) {
            node.left = px(rect.min.x);
            node.top = px(rect.min.y);
            *visible = Visibility::Visible;
            blocked.push(rect);
        } else {
            *visible = Visibility::Hidden;
        }
    }
}

/// Native/test authoring helper: traverse exact boundary identities, then use the
/// ordinary command validator. Never runs in normal gameplay or a planner.
pub(crate) fn verification_frontage(state: &ech_sim::GameState) -> Vec<FrontLineEdge> {
    let boundary = state.territorial_boundary(FactionId::SideA);
    let mut incident = BTreeMap::<BoundaryEndpoint, Vec<usize>>::new();
    for (index, edge) in boundary.edges().iter().enumerate() {
        if let Some(physical) = edge.physical_edge() {
            for end in physical.endpoints() {
                incident.entry(end).or_default().push(index);
            }
        }
    }
    let mut best = Vec::new();
    for start in incident
        .iter()
        .filter(|(_, edges)| edges.len() == 1)
        .map(|(end, _)| *end)
    {
        let mut point = start;
        let mut seen = BTreeSet::new();
        let mut path = Vec::new();
        while let Some(index) = incident
            .get(&point)
            .and_then(|ids| ids.iter().find(|id| !seen.contains(*id)))
            .copied()
        {
            seen.insert(index);
            let edge = boundary.edges()[index];
            let Some(physical) = edge.physical_edge() else {
                break;
            };
            let ends = physical.endpoints();
            point = if ends[0] == point { ends[1] } else { ends[0] };
            path.push(edge);
        }
        if path.len() > best.len()
            && ech_sim::validate_front_line_edges(state, FactionId::SideA, &path).is_ok()
        {
            best = path;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (ech_sim::GameState, FormationId, FrontLineOrderId) {
        let mut state = ech_sim::build_provisional_scenario(
            ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                .unwrap(),
        )
        .unwrap();
        let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
            army,
            ..
        }) = state.apply_command(&GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 130, 140, 115, 112].map(FormationId::new).to_vec(),
        })
        else {
            panic!("Army creation");
        };
        let edges = verification_frontage(&state);
        assert!(!edges.is_empty());
        let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: army,
            edges,
        });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("{result:?}");
        };
        (state, army, order_id)
    }

    #[test]
    fn labels_are_rearward_and_bounded_candidates_separate_siblings_and_panels() {
        let (state, _, source) = fixture();
        let before = state.clone();
        let topology = state.committed_frontage_topology(source).unwrap();
        let segments = front_line_world_chain(&state, &topology.components[0].edges).unwrap();
        let anchor = rear_label_anchor(&segments);
        let segment = segments[segments.len() / 2];
        let (a, b) = segment.world_segment(0.25);
        let delta = anchor - (a + b) * 0.5;
        let friendly = Vec3::new(
            segment.friendly_direction.x,
            0.,
            segment.friendly_direction.y,
        );
        assert!(delta.dot(friendly) >= 4.9);
        let size = Vec2::new(1400., 900.);
        let point = Vec2::new(700., 400.);
        let first = label_candidate(point, size, &[], Vec2::NEG_X).unwrap();
        let second = label_candidate(point, size, &[first], Vec2::NEG_X).unwrap();
        assert_ne!(first, second);
        assert!(
            second.max.x <= first.min.x
                || second.min.y >= first.max.y
                || second.max.y <= first.min.y
        );
        assert_eq!(state, before);
    }

    #[test]
    fn army_and_each_corps_select_same_authoritative_context_without_mutation() {
        let (state, army, source) = fixture();
        let before = state.clone();
        assert_eq!(selected_context(&state, Some(army)), Some((source, army)));
        for corps in state.army_delegation(source).unwrap().children.keys() {
            assert_eq!(
                selected_context(&state, Some(*corps)),
                Some((source, *corps))
            );
            assert_eq!(sector_color(*corps, false), sector_color(*corps, false));
            assert_ne!(sector_color(*corps, false), sector_color(*corps, true));
        }
        assert_eq!(selected_context(&state, Some(FormationId::new(110))), None);
        assert_eq!(state, before);
    }

    #[test]
    fn sector_geometry_uses_complete_shared_joins_and_rejects_partial_conversion() {
        let (state, _, source) = fixture();
        let before = state.clone();
        let audit = state.army_frontage_audit(source).unwrap();
        assert_eq!(audit.status, ArmyFrontageStatus::Complete);
        let edges = &state
            .committed_frontage_topology(source)
            .unwrap()
            .components[0]
            .edges;
        let world = front_line_world_chain(&state, edges).unwrap();
        let parts = sector_segments(edges, &world, &audit).unwrap();
        assert_eq!(parts.iter().map(Vec::len).sum::<usize>(), edges.len());
        assert!(sector_segments(edges, &world[1..], &audit).is_none());
        for (sector, segments) in audit.sectors.iter().zip(parts) {
            let mut ticks = MeshData::default();
            boundary_ticks(&sector.edges, &segments, &mut ticks);
            assert!(ticks.is_valid());
        }
        assert_eq!(state, before);
    }
    #[test]
    fn selected_overlay_is_idle_and_switches_corps_without_touching_authority() {
        let (state, army, _) = fixture();
        let corps = state
            .oob()
            .effective_children(army, state.clock().elapsed())[0]
            .id();
        let before = state.clone();
        let work = state.work_diagnostics();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        let mut selection = FormationSelection::default();
        selection.select(army);
        app.insert_resource(selection);
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::toolbar::ToolbarState>();
        app.init_resource::<crate::defensive::DefensivePanel>();
        app.init_resource::<PresentationInvalidations>();
        app.init_resource::<EffectiveFrontLineCache>();
        app.init_resource::<ArmySectorOverlay>();
        app.init_resource::<Assets<Mesh>>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.add_systems(Startup, setup);
        app.add_systems(Update, update);
        app.update();
        let labels = app.world().resource::<ArmySectorOverlay>().labels.clone();
        assert_eq!(labels.len(), 2);
        let meshes = app.world().resource::<Assets<Mesh>>().len();
        let rebuilds = app.world().resource::<ArmySectorOverlay>().rebuilds;
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<ArmySectorOverlay>().rebuilds,
            rebuilds
        );
        assert_eq!(app.world().resource::<ArmySectorOverlay>().labels, labels);
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), meshes);
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(corps);
        app.update();
        let overlay = app.world().resource::<ArmySectorOverlay>();
        assert_eq!(overlay.audit.as_ref().unwrap().sectors.len(), 2);
        assert!(
            overlay
                .geometry
                .get(&u64::from(corps.value()))
                .is_some_and(|(_, dim)| !dim)
        );
        assert!(
            overlay
                .geometry
                .iter()
                .any(|(id, (_, dim))| *id != u64::from(corps.value()) && *dim)
        );
        app.world_mut().resource_mut::<FormationSelection>().clear();
        app.update();
        assert!(
            app.world()
                .resource::<ArmySectorOverlay>()
                .labels
                .is_empty()
        );
        assert!(app.world().resource::<ArmySectorOverlay>().audit.is_none());
        let final_state = app.world().resource::<SimulationResource>().state();
        assert_eq!(final_state, &before);
        assert_eq!(final_state.work_diagnostics(), work);
    }

    #[test]
    fn coverage_watch_detects_arrival_and_departure_without_a_world_scan() {
        let (state, _, _) = fixture();
        let enemy = ech_sim::UnitId::new(2001);
        let mut watch = CoverageWatch::default();
        let mut changes = PresentationInvalidations::default();
        changes.mark_unit(enemy);
        assert!(!watch.changed(&state, &changes));
        watch
            .coordinates
            .insert(state.unit(enemy).unwrap().position());
        assert!(watch.changed(&state, &changes));
        assert!(watch.units.contains(&enemy));
        watch.coordinates.clear();
        assert!(
            watch.changed(&state, &changes),
            "departure invalidates the old watched coordinate"
        );
        assert!(
            !watch.changed(&state, &changes),
            "later unrelated movement stays idle"
        );
    }
    #[test]
    fn executing_fallback_suppresses_relinquished_contact_gap_markers() {
        let (mut state, army, source) = fixture();
        let delegation = state.army_delegation(source).unwrap();
        let (&corps, &child) = delegation.children.iter().next().unwrap();
        assert!(coverage_is_current(&state, child));
        let mut watch = CoverageWatch::default();
        watch.refresh(&state, [child]);
        let rear = MicroHexCoord::new(-3, -4);
        assert!(!watch.coordinates.contains(&rear));
        let result = state.apply_command(&GameCommand::CreateFallbackLine {
            issuing_faction: FactionId::SideA,
            owner: corps,
            source: child,
            cells: (-4..=0).map(|r| MicroHexCoord::new(-3, r)).collect(),
        });
        let ech_sim::CommandResult::Fallback(ech_sim::FallbackCommandResult::Created(plan_id)) =
            result
        else {
            panic!("{result:?}");
        };
        watch.refresh(&state, [child]);
        assert!(
            watch.coordinates.contains(&rear),
            "new rear windows are watched"
        );
        assert!(
            coverage_is_current(&state, child),
            "planned rear line has not relinquished current contact"
        );
        let result = state.apply_command(&GameCommand::SetFallbackExecution {
            issuing_faction: FactionId::SideA,
            plan_id,
            action: ech_sim::FallbackAction::Execute,
        });
        assert!(
            matches!(
                result,
                ech_sim::CommandResult::Fallback(ech_sim::FallbackCommandResult::Updated(_))
            ),
            "{result:?}"
        );
        assert!(!coverage_is_current(&state, child));
        let audit = state.army_frontage_audit(source).unwrap();
        assert_eq!(audit.status, ArmyFrontageStatus::Fallback);
        assert!(
            audit
                .sectors
                .iter()
                .find(|s| s.corps == corps)
                .unwrap()
                .edges
                .is_empty()
        );
        assert!(
            audit
                .sectors
                .iter()
                .any(|s| s.corps != corps && !s.edges.is_empty()),
            "unaffected sibling keeps ordinary context"
        );
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        let mut selection = FormationSelection::default();
        selection.select(army);
        app.insert_resource(selection);
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::toolbar::ToolbarState>();
        app.init_resource::<crate::defensive::DefensivePanel>();
        app.world_mut()
            .resource_mut::<crate::defensive::DefensivePanel>()
            .enable_coverage_probe();
        app.init_resource::<PresentationInvalidations>();
        app.init_resource::<EffectiveFrontLineCache>();
        app.init_resource::<ArmySectorOverlay>();
        app.init_resource::<Assets<Mesh>>();
        app.init_resource::<Assets<StandardMaterial>>();
        app.add_systems(Startup, setup);
        app.add_systems(Update, update);
        app.update();
        let legend = &app.world().resource::<ArmySectorOverlay>().legend;
        assert!(legend.contains("IntentionalFallbackRelease"));
        assert!(
            !legend.contains("Critical gap 1/"),
            "fallback is a source status, not a Critical window: {legend}"
        );
    }
}
