//! Selected command context, derived exclusively from committed responsibility.
//! Geometry, palette, labels and selection are disposable client presentation.
use super::*;
use crate::operational_ui::{
    FormationSelection, InspectorState,
    dossier::{Target, component_name},
};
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
    highlight: Option<Target>,
    delegation: Option<u64>,
    staging: Vec<(FormationId, MicroHexCoord)>,
    line_selected: bool,
    component: Option<ech_sim::FrontComponentId>,
    artwork: super::style::FrontArtwork,
    coverage: bool,
    missions: Vec<(ech_sim::FrontageMissionId, u64)>,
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
    label_specs: Vec<LabelSpec>,
    geometry: BTreeMap<u64, (GeneratedGeometry, bool)>,
    pub(crate) rebuilds: u64,
}

#[derive(Component)]
pub(super) struct SectorLabel(Vec3, Vec3, f32);

type LabelSpec = (String, Vec3, Color, Vec3);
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
        ArmyFrontageStatus::Complete => "Primary frontage delegated",
        ArmyFrontageStatus::ProjectionPending => {
            "Projection pending · current Corps sectors unavailable"
        }
        ArmyFrontageStatus::Unresolved => "Front unresolved · inspect the Army and Corps orders",
        ArmyFrontageStatus::MultiComponent => "Split frontage · Corps sectors unresolved",
        ArmyFrontageStatus::Fallback => "Fallback · forward responsibility released",
        ArmyFrontageStatus::DelegationGap => {
            "Delegation gap or overlap · review Corps responsibility"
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
    if parent_edges.len() != parent_segments.len()
        || !matches!(
            audit.status,
            ArmyFrontageStatus::Complete | ArmyFrontageStatus::Fallback
        )
    {
        return None;
    }
    let mut indexed = parent_edges
        .iter()
        .copied()
        .zip(parent_segments.iter().copied())
        .collect::<BTreeMap<_, _>>();
    if indexed.len() != parent_edges.len() {
        return None;
    }
    // A friendly hex can have several contact edges. Its presence in an audit
    // alone does not prove complete, exclusive assignment of those edges.
    let parts = audit
        .sectors
        .iter()
        .map(|s| s.edges.iter().map(|e| indexed.remove(e)).collect())
        .collect::<Option<Vec<_>>>()?;
    (indexed.is_empty() || audit.status == ArmyFrontageStatus::Fallback).then_some(parts)
}

/// Read the published chain by component. A primary position shared with a
/// pocket must never paint the pocket in the primary formation's colours.
pub(super) fn subordinate_spans(
    entry: &CachedEffectiveFrontLine,
) -> Vec<(FormationId, Vec<FrontLineWorldEdge>)> {
    if primary_segments(entry).is_none() {
        return Vec::new();
    }
    let Some(EffectiveFrontLineResult::Resolved { edges, .. }) = &entry.presented_result else {
        return Vec::new();
    };
    let world = entry.world_edges.as_deref().unwrap_or_default();
    let mut by_position = BTreeMap::new();
    let mut spans = Vec::new();
    let primary = entry.topology.as_ref().and_then(|t| t.primary);
    if let Some(partition) = &entry.partition {
        for sector in partition.sectors() {
            for position in partition.positions_for_sector(*sector).unwrap_or_default() {
                by_position.insert((primary, *position), spans.len());
            }
            spans.push((sector.direct_subordinate(), Vec::new()));
        }
    }
    if let Some(topology) = &entry.topology {
        for sector in &topology.sectors {
            for position in &sector.positions {
                by_position.insert((Some(sector.component), *position), spans.len());
            }
            spans.push((sector.formation, Vec::new()));
        }
    }
    let mut append = |component, edge: &FrontLineEdge, segment: &FrontLineWorldEdge| {
        if let Some(index) = by_position.get(&(component, edge.friendly())) {
            spans[*index].1.push(*segment);
        }
    };
    if let Some(topology) = &entry.topology {
        for ((component, edge), segment) in topology
            .components
            .iter()
            .flat_map(|c| c.edges.iter().map(move |edge| (Some(c.id), edge)))
            .zip(world)
        {
            append(component, edge, segment);
        }
    } else {
        for (edge, segment) in edges.iter().zip(world) {
            append(None, edge, segment);
        }
    }
    spans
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
    tool: Option<Res<FrontLineToolState>>,
    inspector: Option<Res<InspectorState>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    overview: Option<Res<crate::overview::Overview>>,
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
    let context = selected_context(state, selected).or_else(|| {
        let selected = selected?;
        let line = state.front_line_order_for_formation(selected)?;
        state.oob().formation(selected)?;
        Some((line.id(), selected))
    });
    let stamp = context.map(|(source, selected)| {
        let d = state.army_delegation(source);
        let mut sources = vec![(source, source_stamp(state, source))];
        sources.extend(
            d.into_iter()
                .flat_map(|d| d.children.values())
                .map(|id| (*id, source_stamp(state, *id))),
        );
        let staging = state
            .oob()
            .effective_children(selected, state.clock().elapsed())
            .into_iter()
            .map(ech_sim::FormationRecord::id)
            .chain(std::iter::once(selected))
            .filter_map(|id| {
                let reserve = state.reserve_formation(id)?;
                (id == selected || reserve.owner == selected).then_some((id, reserve.staging?))
            })
            .collect();
        OverlayStamp {
            source,
            selected,
            highlight: inspector
                .as_ref()
                .filter(|_| {
                    formations.iter().len() == 1
                        && hud
                            .as_ref()
                            .is_some_and(|layout| layout.visible(crate::hud::HudPanel::Inspector))
                })
                .and_then(|view| view.responsibility_highlight(&simulation, selected)),
            delegation: d.map(|d| d.revision),
            staging,
            line_selected: tool
                .as_deref()
                .and_then(FrontLineToolState::selected_order)
                .is_some_and(|id| {
                    state
                        .front_line_order(id)
                        .is_some_and(|order| order.commanding_formation() == selected)
                }),
            component: tool
                .as_deref()
                .and_then(FrontLineToolState::selected_component),
            artwork: super::style::FrontArtwork::from_overview(overview.as_deref()),
            coverage: panel.coverage_overlay_enabled(),
            missions: state
                .frontage_missions()
                .filter(|mission| sources.iter().any(|(id, _)| *id == mission.request.source))
                .map(|mission| (mission.id, mission.revision))
                .collect(),
            gap_index: panel.coverage_gap_index(),
            sources,
        }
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
    let audit = state.army_frontage_audit(stamp.source);
    let mut text = audit.as_ref().map_or_else(String::new, |audit| {
        format!(
            "ARMY / CORPS RESPONSIBILITY\n{}\nDelegationGap {} | Overlap {}",
            status_label(audit.status),
            audit.delegation_gaps.len(),
            audit.overlaps.len()
        )
    });
    let mut geometry = Vec::<(u64, GeneratedGeometry, Color, bool)>::new();
    let mut labels = Vec::<LabelSpec>::new();
    let shared = audit.as_ref().and_then(|audit| {
        projections.result(state, audit.source);
        let entry = projections.entries.get(&audit.source)?;
        if entry.stamp != entry.presented_stamp {
            return None;
        }
        let edges = &entry.topology.as_ref()?.primary_component()?.edges;
        sector_segments(edges, primary_segments(entry)?, audit)
    });
    let mut warning = match audit.as_ref().map(|audit| audit.status) {
        Some(ArmyFrontageStatus::Complete | ArmyFrontageStatus::Fallback) if shared.is_none() => {
            Some("Sector geometry incomplete · assignment accents withheld")
        }
        Some(ArmyFrontageStatus::Complete | ArmyFrontageStatus::Fallback) => None,
        Some(status) => Some(status_label(status)),
        None if stamp.delegation.is_some() => Some("Delegation incomplete · inspect Army orders"),
        None => None,
    };
    let army_selected = audit.as_ref().is_some_and(|a| a.army == stamp.selected);
    let highlighted_corps = match stamp.highlight {
        Some(Target::Corps(id)) => Some(id),
        _ => None,
    };
    // An open contact and a closed pocket can share a friendly hex. Draw
    // each accent from its own full component, never a shared hex lookup.
    if let Some(line) = state.front_line_order_for_formation(stamp.selected)
        && state
            .committed_frontage_topology(line.id())
            .is_some_and(|t| t.components.len() > 1)
        && projections.result(state, line.id()).is_some()
        && let Some(entry) = projections.entries.get(&line.id())
        && entry.stamp == entry.presented_stamp
        && let Some(spans) = component_spans(entry)
    {
        let scopes = state.frontage_responsibilities(line.id());
        // The passive label budget must not limit a paged selection.
        if let Some(accent) = component_accent(&spans, stamp.highlight) {
            geometry.push((u64::MAX - 6, accent, Color::WHITE, false));
        }
        let secondary = scopes
            .iter()
            .filter(|s| s.kind != ech_sim::FrontageRole::Primary);
        // A clicked secondary component gets a label even beyond the passive budget.
        let selected_scope = secondary
            .clone()
            .find(|s| Some(s.component) == stamp.component);
        for scope in selected_scope.into_iter().chain(
            secondary
                .filter(|s| Some(s.component) != stamp.component)
                .take(2),
        ) {
            let Some((piece, span)) = spans.iter().find(|(c, _)| c.id == scope.component) else {
                continue;
            };
            let (anchor, rear) = label_anchor(span);
            let tint = if piece.kind == ech_sim::FrontComponentKind::Closed {
                Color::srgb(1., 0.69, 0.27)
            } else {
                Color::srgb(0.81, 0.77, 1.)
            };
            let task = state.frontage_missions().find(|mission| {
                mission.request.source == line.id()
                    && mission.request.component == scope.component
                    && mission.status.retains_duty()
            });
            let name = if let Some(mission) = task {
                let duty = match mission.request.kind {
                    ech_sim::FrontageMissionKind::Contain => "Contain",
                    ech_sim::FrontageMissionKind::Reduce => "Reduce",
                    ech_sim::FrontageMissionKind::HoldSecondary => "Hold",
                };
                format!(
                    "{duty} · {} · {} Bn",
                    sector_name(state, mission.request.owner),
                    mission.participants.len()
                )
            } else {
                format!("{} · {} Bn", component_name(scope.kind), scope.assigned)
            };
            labels.push((name, anchor, tint, rear));
        }
    }
    let mut lower: [Vec<FrontLineWorldEdge>; 2] = std::array::from_fn(|_| Vec::new());
    if warning.is_none() {
        warning = command_labels(
            state,
            &mut projections,
            stamp.selected,
            &mut labels,
            &mut lower,
        );
    }
    // Ordinary formation and HQ selection expose the same assignments. When
    // the line itself is selected, the main renderer already draws these rails.
    if !stamp.line_selected {
        for (index, span) in lower
            .iter()
            .enumerate()
            .filter(|(_, span)| !span.is_empty())
        {
            geometry.push((
                u64::MAX - 4 - index as u64,
                front_line_world_rail_geometry(
                    span,
                    CORPS_SECTOR_RAIL_WIDTH,
                    CORPS_SECTOR_RAIL_CLEARANCE,
                    false,
                ),
                LOWER_COLORS[index],
                false,
            ));
        }
    }
    if let Some(message) = warning {
        text.push_str(&format!("\n{message}"));
    }
    // Staging is an admitted reserve destination, never inferred from a route,
    // the centre of a sector, or the physical position of a headquarters.
    let mut staging = MeshData::default();
    let reserve_color = Color::srgb(0.69, 0.82, 1.0);
    for &(id, coord) in &stamp.staging {
        if let Some(point) = crate::offensive::world_cell(state, coord) {
            let centre = point + 0.1 * Vec3::Y;
            let corners = [
                Vec3::X + Vec3::Z,
                Vec3::X - Vec3::Z,
                -Vec3::X - Vec3::Z,
                -Vec3::X + Vec3::Z,
            ];
            for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                crate::offensive::ribbon(
                    &mut staging,
                    centre + *a * 0.52,
                    centre + *b * 0.52,
                    0.08,
                );
            }
            labels.push((
                format!("Stage · {}", formation_hover_label(state, id)),
                centre,
                reserve_color,
                Vec3::Z,
            ));
        }
    }
    geometry.push((
        u64::MAX - 3,
        GeneratedGeometry::from_mesh_data(staging),
        reserve_color,
        false,
    ));
    let sectors = audit
        .as_ref()
        .map_or(&[][..], |audit| audit.sectors.as_slice());
    let mut gap_meshes: [MeshData; 3] = std::array::from_fn(|_| MeshData::default());
    let mut gap_details = Vec::new();
    let mut physical_meshes: [MeshData; 2] = std::array::from_fn(|_| MeshData::default());
    let current_summary = state
        .front_line_order_for_formation(stamp.selected)
        .filter(|line| warning.is_none() && state.army_delegation(line.id()).is_none())
        .and_then(|line| {
            let observation = state.physical_frontage_observation(line.id())?;
            if !observation.resolved {
                return None;
            }
            if stamp.line_selected || stamp.coverage {
                physical_marks(state, &observation, &mut physical_meshes);
            }
            let details = physical_summary(&observation);
            text.push_str(&format!("\n{details}"));
            Some(details)
        });
    for (index, sector) in sectors.iter().enumerate() {
        let selected = stamp.selected == sector.corps || highlighted_corps == Some(sector.corps);
        let dim = (!army_selected || highlighted_corps.is_some()) && !selected;
        let name = state
            .oob()
            .formation(sector.corps)
            .map_or("Corps", |f| f.technical_label());
        let physical = (warning.is_none() && (army_selected || stamp.coverage))
            .then(|| state.physical_frontage_observation(sector.source))
            .flatten()
            .filter(|p| p.resolved);
        let label = format!("XXX  {name}");
        let map_label = physical.as_ref().map_or_else(
            || label.clone(),
            |p| format!("{label} | {}/{} held", p.occupied(), p.required()),
        );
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
                if dim {
                    0.035
                } else if selected {
                    0.085
                } else {
                    0.115
                },
                // Lower assignment accents stay above this Corps rail.
                if selected { 0.17 } else { 0.202 },
                false,
            ) {
                GeneratedGeometry::NonEmpty(data) => data,
                GeneratedGeometry::Empty => MeshData::default(),
            };
            boundary_ticks(&sector.edges, segments, &mut data);
            if highlighted_corps == Some(sector.corps) {
                geometry.push((u64::MAX - 6, highlight_rail(segments), Color::WHITE, false));
            }
            geometry.push((
                u64::from(sector.corps.value()),
                GeneratedGeometry::from_mesh_data(data),
                sector_color(sector.corps, dim),
                dim,
            ));
            if army_selected {
                let (anchor, rear) = label_anchor(segments);
                labels.push((map_label, anchor, sector_color(sector.corps, false), rear));
            }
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
                    if army_selected {
                        labels.push((
                            format!("Fallback · {name}"),
                            points[points.len() / 2] + Vec3::Y * 0.15,
                            sector_color(sector.corps, false),
                            Vec3::Z,
                        ));
                    }
                } else {
                    text.push_str(" | rear geometry incomplete");
                }
            }
        }
        if stamp.coverage {
            if let Some(physical) = physical {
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
            let coverage = (warning.is_none() && coverage_is_current(state, sector.source))
                .then(|| state.frontage_coverage_observation(sector.source))
                .flatten();
            if let Some(coverage) = &coverage {
                text.push_str(&format!(
                    "\n  Repairing {} units",
                    coverage.closing_units.len()
                ));
                for window in &coverage.windows {
                    let (layer, radius, crossed) = match window.condition {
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
                            crossed,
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
        text.push_str("\nSmall hollow: Thin | Hollow: CoverageGap\nCrossed: CriticalGap | ticks: Corps boundary");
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
    for (index, data) in physical_meshes.into_iter().enumerate() {
        geometry.push((
            u64::MAX - 7 - index as u64,
            GeneratedGeometry::from_mesh_data(data),
            [Color::srgb(0.79, 0.89, 1.0), Color::srgb(1.0, 0.57, 0.37)][index],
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
    // The owner and selected component lead this deterministic budget. The
    // selected line remains inspectable even when other labels lack free space.
    let label_budget = match stamp.artwork {
        super::style::FrontArtwork::Tactical => 12,
        super::style::FrontArtwork::Formations => 8,
        super::style::FrontArtwork::Macro => 5,
    };
    labels.truncate(label_budget);
    if labels != overlay.label_specs {
        for label in overlay.labels.drain(..) {
            commands.entity(label).despawn();
        }
        overlay.label_specs = labels.clone();
        for (text, anchor, color, rear) in labels {
            let width = label_width(&text);
            let entity = commands
                .spawn((
                    Name::new("Command frontage label"),
                    SectorLabel(anchor, rear, width),
                    Text::new(text),
                    TextLayout::no_wrap().with_justify(Justify::Center),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..default()
                    },
                    TextColor(color),
                    BackgroundColor(Color::srgba(0.035, 0.055, 0.075, 0.96)),
                    BorderColor::all(color),
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(width),
                        padding: UiRect::axes(px(4.), px(2.)),
                        border: UiRect {
                            left: px(2.),
                            ..default()
                        },
                        overflow: Overflow::clip(),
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
        let critical = sectors.iter().map(|s| s.critical_gaps).sum::<usize>();
        let gaps = sectors.iter().map(|s| s.coverage_gaps).sum::<usize>();
        let key = if let Some(message) = warning {
            Some(message.to_owned())
        } else if (stamp.line_selected || stamp.coverage) && army_selected {
            Some(format!(
                "{} Corps sectors | {gaps} power gaps | {critical} critical\n{}",
                sectors.len(),
                if stamp.coverage {
                    "Hollow: thin/open | Crossed: critical"
                } else {
                    "Held positions shown on Corps labels. Coverage tool shows gaps."
                }
            ))
        } else if stamp.line_selected || stamp.coverage {
            current_summary
                .map(|summary| format!("{summary}\nOpen diamond = incoming     X = empty"))
        } else {
            None
        };
        *visible = if let Some(key) = key {
            **output = key;
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    overlay.legend = text;
    overlay.audit = audit;
}

pub(crate) fn physical_summary(observation: &ech_sim::PhysicalFrontageObservation) -> String {
    format!(
        "{} / {} held · {} incoming · {} empty\nReserves · {} available / {} committed",
        observation.occupied(),
        observation.required(),
        observation.incoming(),
        observation.empty(),
        observation.reserve_available,
        observation.reserve_committed
    )
}

/// Prefer the bottom edge. Leave the full map to counters if all corners
/// are occupied. The same physical figures remain in the inspector.
fn key_slot(area: Rect, blocked: impl Fn(Rect) -> bool) -> Option<Rect> {
    let key_size = Vec2::new(370., 84.);
    let lo = area.min + Vec2::splat(12.);
    let hi = area.max - key_size - Vec2::splat(12.);
    [hi, Vec2::new(lo.x, hi.y), Vec2::new(hi.x, lo.y), lo]
        .into_iter()
        .map(|corner| Rect::from_corners(corner, corner + key_size))
        .find(|rect| !blocked(*rect))
}

// Full observations live in the developer drawer. The compact coverage key
// and unresolved notices belong inside the usable map.
pub(super) fn place_key(
    hud: Option<Res<crate::hud::HudLayout>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    counters: Option<Res<crate::selection::CounterOverlapState>>,
    mut key: Query<(&mut Node, &Visibility), With<SectorLegend>>,
) {
    let (Some(hud), Ok(window), Ok((mut node, visibility))) =
        (hud, windows.single(), key.single_mut())
    else {
        return;
    };
    if *visibility == Visibility::Hidden {
        return;
    }
    let size =
        crate::ui_theme::UiScaleContext::from_window(window, scale.as_deref().map_or(1., |s| s.0))
            .logical_size();
    let area =
        crate::playable_encounter::usable_map(Rect::from_corners(Vec2::ZERO, size), |role| {
            hud.rect(role)
        });
    let slot = area
        .filter(|r| r.width() >= 396. && r.height() >= 220.)
        .and_then(|area| {
            key_slot(area, |rect| {
                counters.as_ref().is_some_and(|c| {
                    c.published()
                        .any(|(_, counter)| rect.intersect(counter).area() > 0.)
                })
            })
        });
    let Some(slot) = slot else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    let right = px(size.x - slot.max.x);
    let bottom = px(size.y - slot.max.y);
    if node.right != right || node.bottom != bottom || node.display != Display::Flex {
        node.right = right;
        node.bottom = bottom;
        node.display = Display::Flex;
    }
}

/// Anchor labels to the middle join and use the local mean rear direction.
/// A single diagonal on a zig-zag border can point towards the next sector.
fn label_anchor(segments: &[FrontLineWorldEdge]) -> (Vec3, Vec3) {
    let i = segments.len() / 2;
    let middle = segments[i];
    let (a, b) = middle.world_segment(0.2);
    let mut anchor = (a + b) * 0.5;
    if segments.len().is_multiple_of(2) {
        let (c, d) = segments[i - 1].world_segment(0.2);
        anchor = (anchor + (c + d) * 0.5) * 0.5;
    }
    let local = &segments[i.saturating_sub(2)..(i + 2).min(segments.len())];
    let direction = local
        .iter()
        .map(|segment| segment.friendly_direction)
        .sum::<Vec2>()
        .try_normalize()
        .unwrap_or(middle.friendly_direction);
    (anchor, Vec3::new(direction.x, 0., direction.y))
}

/// Require a complete flattened generation before looking up the primary.
fn primary_segments(entry: &CachedEffectiveFrontLine) -> Option<&[FrontLineWorldEdge]> {
    let world = entry
        .world_edges
        .as_deref()
        .filter(|edges| !edges.is_empty())?;
    let Some(topology) = &entry.topology else {
        let EffectiveFrontLineResult::Resolved { edges, .. } = entry.presented_result.as_ref()?
        else {
            return None;
        };
        return (world.len() == edges.len()).then_some(world);
    };
    component_spans(entry)?
        .into_iter()
        .find_map(|(component, span)| (Some(component.id) == topology.primary).then_some(span))
}

/// Keep the narrower faction, coverage and component strokes readable above it.
fn component_accent(
    spans: &[(&ech_sim::FrontComponent, &[FrontLineWorldEdge])],
    target: Option<Target>,
) -> Option<GeneratedGeometry> {
    let Target::Component(id) = target? else {
        return None;
    };
    let (_, span) = spans.iter().find(|(component, _)| component.id == id)?;
    Some(highlight_rail(span))
}

fn highlight_rail(segments: &[FrontLineWorldEdge]) -> GeneratedGeometry {
    front_line_world_rail_geometry(segments, 0.43, SELECTED_OUTLINE_CLEARANCE - 0.006, false)
}

const LOWER_COLORS: [Color; 2] = [Color::srgb(0.5, 0.94, 0.94), Color::srgb(0.88, 0.72, 1.0)];

/// Only the selected command gets operational detail. A retained historical
/// chain can still be inspected while its replacement is pending.
fn command_labels(
    state: &ech_sim::GameState,
    projections: &mut EffectiveFrontLineCache,
    selected: FormationId,
    labels: &mut Vec<LabelSpec>,
    lower: &mut [Vec<FrontLineWorldEdge>; 2],
) -> Option<&'static str> {
    let record = state.oob().formation(selected)?;
    let source = state.front_line_order_for_formation(selected)?.id();
    if let Some(plan) = state.offensive_plan_for_source(source)
        && let Some(point) = plan
            .objective_cells
            .get(plan.objective_cells.len() / 2)
            .and_then(|cell| crate::offensive::world_cell(state, *cell))
    {
        labels.push((
            "Objective".to_owned(),
            point,
            Color::srgb(0.98, 0.7, 1.0),
            Vec3::NEG_Z,
        ));
    }
    if let Some(plan) = state.fallback_for_source(source)
        && (plan.phase == ech_sim::FallbackPhase::Planned || plan.phase.holds_responsibility())
    {
        if let Some(point) = plan
            .cells
            .get(plan.cells.len() / 2)
            .and_then(|cell| crate::offensive::world_cell(state, *cell))
        {
            labels.push((
                format!("Fallback · {}", record.technical_label()),
                point,
                Color::srgb(0.55, 1.0, 0.80),
                Vec3::Z,
            ));
        }
        if plan.phase.holds_responsibility() {
            return None;
        }
    }
    let effective = match projections.result(state, source) {
        Some(result @ EffectiveFrontLineResult::Resolved { .. }) => result,
        Some(EffectiveFrontLineResult::Unresolved { .. }) => {
            return Some("Front unresolved · showing reference warning");
        }
        None => return Some("Projection pending · current assignments unavailable"),
    };
    let entry = projections.entries.get_mut(&source)?;
    if entry.stamp != entry.presented_stamp {
        return Some("Showing last complete frontage · assignments withheld");
    }
    let Some(primary) = primary_segments(entry) else {
        return Some("Frontage geometry incomplete · assignments withheld");
    };
    let (anchor, rear) = label_anchor(primary);
    let army = record.kind() == FormationKind::Army;
    let mark = match record.kind() {
        FormationKind::Force => "XXXXX",
        FormationKind::ArmyGroup => "XXXXX",
        FormationKind::Army => "XXXX",
        FormationKind::ArmyCorps => "XXX",
        FormationKind::Division => "XX",
        FormationKind::Brigade => "X",
        FormationKind::Regiment => "III",
        FormationKind::BattalionFormation => "II",
        FormationKind::AdHocGroup => "Group",
    };
    let role = if state
        .offensive_plan_for_source(source)
        .is_some_and(|plan| plan.execution.phase == ech_sim::OffensiveExecutionPhase::Active)
    {
        "Attack"
    } else {
        "Primary"
    };
    labels.insert(
        0,
        (
            format!("{mark}  {} · {role}", sector_name(state, selected)),
            anchor,
            crate::ui_theme::BRASS,
            -rear,
        ),
    );
    if !army {
        entry.partition = state
            .front_line_subordinate_sector_partition_for_effective(source, &effective)
            .and_then(Result::ok);
        for (index, (id, span)) in subordinate_spans(entry).into_iter().enumerate() {
            if span.is_empty()
                || state
                    .oob()
                    .effective_parent(id, state.clock().elapsed())
                    .is_none_or(|p| p.id() != selected)
            {
                continue;
            }
            let (anchor, rear) = label_anchor(&span);
            let color = LOWER_COLORS[index % 2];
            lower[index % 2].extend(span);
            labels.push((sector_name(state, id), anchor, color, rear));
        }
    }
    None
}

/// Keep adjacent short assignments legible. The full technical label stays
/// available through frontline hover and the command inspector.
fn sector_name(state: &ech_sim::GameState, id: FormationId) -> String {
    formation_hover_label(state, id)
        .replace("Infantry Division", "Inf Div")
        .replace("Independent", "Ind")
        .replace("Brigade", "Bde")
        .replace("Regiment", "Regt")
}

/// Physical observations represent unique cells, even when components meet
/// there. Draw one simple symbol per observed cell, never infer edge ownership.
fn physical_marks(
    state: &ech_sim::GameState,
    observation: &ech_sim::PhysicalFrontageObservation,
    meshes: &mut [MeshData; 2],
) {
    for position in &observation.positions {
        if position.primary.is_some()
            || position.reason == Some(ech_sim::PhysicalFrontageReason::IntentionalFallbackRelease)
        {
            continue;
        }
        let Some(centre) = crate::offensive::world_cell(state, position.coordinate) else {
            continue;
        };
        let point = centre + Vec3::Y * 0.13;
        if position.incoming.is_some() {
            crate::offensive::diamond(&mut meshes[0], point, 0.23, false);
        } else {
            for direction in [Vec3::new(1., 0., 1.), Vec3::new(-1., 0., 1.)] {
                crate::offensive::ribbon(
                    &mut meshes[1],
                    point - direction * 0.18,
                    point + direction * 0.18,
                    0.075,
                );
            }
        }
    }
}

fn label_width(text: &str) -> f32 {
    (text.chars().count() as f32 * 7.0 + 14.).clamp(72., 284.)
}

#[derive(Default)]
pub(super) struct LabelLayoutCache {
    stamp: Vec<i64>,
}

fn label_candidate(
    anchor: Vec2,
    size: Vec2,
    blocked: &[Rect],
    rear: Vec2,
    width: f32,
) -> Option<Rect> {
    let rear = rear.try_normalize().unwrap_or(Vec2::Y);
    let tangent = Vec2::new(-rear.y, rear.x);
    let offset = 22. + rear.x.abs() * width * 0.5 + rear.y.abs() * 10.;
    for (depth, side) in [
        (0., 0.),
        (26., 0.),
        (0., 44.),
        (0., -44.),
        (52., 0.),
        (26., 44.),
        (26., -44.),
        (52., 44.),
        (52., -44.),
        (78., 0.),
    ] {
        let centre = anchor + rear * (offset + depth) + tangent * side;
        let rect = Rect::from_center_size(centre, Vec2::new(width + 4., 24.));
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

/// Use the actual projected face rectangles, including offsets in a stack.
/// The published counter pool also covers formation and macro representations.
#[allow(clippy::too_many_arguments)]
pub(super) fn position_labels(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    overlay: Res<ArmySectorOverlay>,
    counters: Option<Res<crate::selection::CounterOverlapState>>,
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
    if overlay.labels.is_empty() {
        return;
    }
    if let Some(counters) = counters {
        for (_, rect) in counters.published() {
            stamp.extend([
                rect.min.x as i64,
                rect.min.y as i64,
                rect.max.x as i64,
                rect.max.y as i64,
            ]);
            blocked.push(rect);
        }
    }
    if cache.stamp == stamp {
        return;
    }
    cache.stamp = stamp;
    // Keep the selected command first, even after Bevy recycles entity IDs.
    for &id in &overlay.labels {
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
        let rear =
            project(label.0 + label.1).map_or(Vec2::ZERO, |p| (p - point).normalize_or_zero());
        if let Some(rect) = label_candidate(point, ui.logical_size(), &blocked, rear, label.2) {
            node.left = px(rect.min.x + 2.);
            node.top = px(rect.min.y + 2.);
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
        let (anchor, rear) = label_anchor(&segments);
        let segment = segments[segments.len() / 2];
        let (a, b) = segment.world_segment(0.25);
        let delta = anchor - (a + b) * 0.5;
        let friendly = Vec3::new(
            segment.friendly_direction.x,
            0.,
            segment.friendly_direction.y,
        );
        assert!(delta.length() <= 0.6);
        assert!(rear.dot(friendly) > 0.);
        let size = Vec2::new(1400., 900.);
        let point = Vec2::new(700., 400.);
        let first = label_candidate(point, size, &[], Vec2::NEG_X, 104.).unwrap();
        assert!(first.max.x < point.x);
        let second = label_candidate(point, size, &[first], Vec2::NEG_X, 104.).unwrap();
        assert_ne!(first, second);
        assert!(
            second.max.x <= first.min.x
                || second.min.y >= first.max.y
                || second.max.y <= first.min.y
        );
        assert_eq!(state, before);
    }

    #[test]
    fn coverage_key_moves_off_counters_and_yields_a_full_viewport() {
        let area = Rect::new(400., 90., 1510., 820.);
        let first = key_slot(area, |_| false).unwrap();
        let next = key_slot(area, |rect| rect == first).unwrap();
        assert!(next.max.x < first.min.x);
        assert_eq!(next.max.y, first.max.y);
        assert!(key_slot(area, |_| true).is_none());
    }

    #[test]
    fn adjacent_division_and_brigade_fit_above_a_counter_on_the_free_play_front() {
        let size = Vec2::new(1920., 1080.);
        let counter = Rect::from_center_size(Vec2::new(991., 561.), Vec2::new(86., 38.));
        let first = label_candidate(
            Vec2::new(1022., 482.),
            size,
            &[counter],
            Vec2::Y,
            label_width("A 2nd Inf Div"),
        )
        .unwrap();
        let second = label_candidate(
            Vec2::new(960., 482.),
            size,
            &[counter, first],
            Vec2::Y,
            label_width("A Ind Bde"),
        )
        .unwrap();
        assert!(second.max.x <= first.min.x);
        assert!(first.max.y <= counter.min.y && second.max.y <= counter.min.y);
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
        let mut incomplete = audit.clone();
        let removed = incomplete.sectors[0].edges.pop().unwrap();
        assert!(sector_segments(edges, &world, &incomplete).is_none());
        let mut overlapping = audit.clone();
        overlapping.sectors[1].edges.push(removed);
        assert!(sector_segments(edges, &world, &overlapping).is_none());
        for (sector, segments) in audit.sectors.iter().zip(parts) {
            let mut ticks = MeshData::default();
            boundary_ticks(&sector.edges, &segments, &mut ticks);
            assert!(ticks.is_valid());
        }
        assert_eq!(state, before);
    }
    #[test]
    fn corps_span_uses_only_edges_of_its_component_and_requires_complete_geometry() {
        let (state, _, source) = fixture();
        let mut projections = EffectiveFrontLineCache::default();
        let child = *state
            .army_delegation(source)
            .unwrap()
            .children
            .values()
            .next()
            .unwrap();
        projections.result(&state, child);
        let mut entry = projections.entries[&child].clone();
        let original = subordinate_spans(&entry);
        assert!(!original.is_empty());
        // Simulate a stale flattened generation entirely in the presentation
        // copy. No primary slice or partial assignment may escape.
        let mut truncated = entry.clone();
        truncated.world_edges.as_mut().unwrap().pop();
        assert!(primary_segments(&truncated).is_none());
        assert!(subordinate_spans(&truncated).is_empty());
        // Split two distinct edges at a common friendly cell. An unassigned
        // secondary contact must not inherit the primary sector's owner.
        let topology = entry.topology.as_mut().unwrap();
        let main = &mut topology.components[0];
        let at = main
            .edges
            .windows(2)
            .position(|p| p[0].friendly() == p[1].friendly())
            .unwrap()
            + 1;
        let mut other = main.clone();
        other.id = ech_sim::FrontComponentId::new(999);
        other.edges = main.edges.split_off(at);
        topology.components.push(other);
        let spans = subordinate_spans(&entry);
        assert_eq!(spans.iter().map(|(_, span)| span.len()).sum::<usize>(), at);
        let parts = component_spans(&entry).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].1.len(), at);
        assert!(std::ptr::eq(primary_segments(&entry).unwrap(), parts[0].1));
        assert!(matches!(
            highlight_rail(parts[1].1),
            GeneratedGeometry::NonEmpty(_)
        ));
        // Split the presentation copy further to reach a third secondary.
        let components = &mut entry.topology.as_mut().unwrap().components;
        for id in [1000, 1001] {
            let mut next = components.last().unwrap().clone();
            next.id = ech_sim::FrontComponentId::new(id);
            next.edges = components.last_mut().unwrap().edges.split_off(1);
            components.push(next);
        }
        let parts = component_spans(&entry).unwrap();
        assert!(matches!(
            component_accent(&parts, Some(Target::Component(parts[3].0.id))),
            Some(GeneratedGeometry::NonEmpty(_))
        ));
        assert!(
            component_accent(
                &parts,
                Some(Target::Component(ech_sim::FrontComponentId::new(1002)))
            )
            .is_none()
        );
        entry.world_edges.as_mut().unwrap().pop();
        assert!(component_spans(&entry).is_none());
        assert!(primary_segments(&entry).is_none());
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
        assert_eq!(labels.len(), 3);
        assert!(
            app.world().resource::<ArmySectorOverlay>().label_specs[0]
                .0
                .starts_with("XXXX  ")
        );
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
        let child = before.front_line_order_for_formation(corps).unwrap().id();
        let effective = before.committed_effective_front_line_result(child).unwrap();
        let partition = before
            .front_line_subordinate_sector_partition_for_effective(child, effective)
            .unwrap()
            .unwrap();
        let expected: Vec<_> = partition
            .sectors()
            .iter()
            .filter(|s| s.frontage_end() > s.frontage_start())
            .map(|s| sector_name(&before, s.direct_subordinate()))
            .collect();
        assert!(!expected.is_empty());
        assert!(overlay.label_specs[0].0.starts_with("XXX  "));
        let lower: Vec<_> = overlay
            .label_specs
            .iter()
            .skip(1)
            .map(|(name, ..)| name.clone())
            .collect();
        assert_eq!(lower, expected);
        assert!(overlay.geometry.contains_key(&(u64::MAX - 4)));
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
        let mut tool = FrontLineToolState::default();
        tool.select_order(Some(child));
        app.insert_resource(tool);
        app.update();
        let selected = app.world().resource::<ArmySectorOverlay>();
        assert!(
            !selected.geometry.contains_key(&(u64::MAX - 4)),
            "the selected line already draws the assignment rail"
        );
        assert_eq!(selected.label_specs[1].0, expected[0]);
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
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(corps);
        app.update();
        let labels = &app.world().resource::<ArmySectorOverlay>().label_specs;
        assert_eq!(
            labels
                .iter()
                .filter(|(name, ..)| name.starts_with("Fallback"))
                .count(),
            1
        );
        assert!(labels.iter().all(|(name, ..)| !name.starts_with("XXX  ")));
    }
}
