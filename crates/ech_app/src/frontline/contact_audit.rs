//! F3-only contact coverage. Reads committed observations and presentation batches.
use super::*;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct FrontContactAuditUpdated;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PresentationOmission {
    HistoricalGeneration,
    MissingRenderEdge,
    MissingHitEdge,
}

#[derive(Clone, Debug)]
pub(crate) struct ContactRow {
    pub(crate) contact: ech_sim::FrontContactObservation,
    pub(crate) rendered: bool,
    pub(crate) hit: bool,
    pub(crate) presentation_omission: Option<PresentationOmission>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct AuditStamp {
    selected: Option<FrontLineOrderId>,
    observed: Option<(u64, u64)>,
    current: bool,
    presented: Option<EffectiveFrontLineStamp>,
    render_revision: u64,
    enabled: bool,
}

#[derive(Default, Resource)]
pub(crate) struct FrontContactPresentationAudit {
    stamp: Option<AuditStamp>,
    pub(crate) rows: Vec<ContactRow>,
    rendered_edges: Vec<FrontLineEdge>,
    hit_edges: Vec<FrontLineEdge>,
    component_details: Vec<String>,
    pub(crate) summary: String,
    pub(crate) rebuilds: u64,
}

pub(super) fn compare(
    audit: &ech_sim::FrontContactAudit,
    entry: Option<&CachedEffectiveFrontLine>,
    rendered: &[FrontLineEdge],
) -> Vec<ContactRow> {
    let rendered: BTreeSet<_> = rendered.iter().copied().collect();
    let hits: BTreeSet<_> = entry
        .into_iter()
        .flat_map(|entry| {
            entry
                .topology
                .iter()
                .flat_map(|t| t.components.iter().flat_map(|c| c.edges.iter()))
                .zip(entry.world_edges.iter().flatten())
                .filter(|(_, segment)| segment.start.distance_squared(segment.end) > f32::EPSILON)
                .map(|(edge, _)| *edge)
        })
        .collect();
    let same_generation = entry
        .and_then(|e| e.topology.as_ref())
        .is_some_and(|t| t.generation == audit.generation);
    audit
        .edges
        .iter()
        .map(|&contact| {
            let rendered = rendered.contains(&contact.edge);
            let hit = hits.contains(&contact.edge);
            let presentation_omission = if contact.component.is_none() {
                None
            } else if !same_generation {
                Some(PresentationOmission::HistoricalGeneration)
            } else if !rendered {
                Some(PresentationOmission::MissingRenderEdge)
            } else if !hit {
                Some(PresentationOmission::MissingHitEdge)
            } else {
                None
            };
            ContactRow {
                contact,
                rendered,
                hit,
                presentation_omission,
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    tool: Res<FrontLineToolState>,
    projections: Res<EffectiveFrontLineCache>,
    render: Res<FrontLineRenderCache>,
    readouts: Query<
        &Visibility,
        (
            With<crate::operational_ui::DevelopmentReadout>,
            Without<LayerKind>,
        ),
    >,
    mut audit: ResMut<FrontContactPresentationAudit>,
    materials: Res<FrontLineMaterials>,
    mut layers: ResMut<FrontLineLayers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&mut MeshMaterial3d<StandardMaterial>, &mut Visibility), With<LayerKind>>,
) {
    let state = simulation.state();
    let enabled = readouts.iter().any(|v| *v != Visibility::Hidden);
    let selected = tool.selected_order();
    let observation = selected.and_then(|id| state.front_line_contact_audit(id));
    let entry = selected.and_then(|id| projections.entries.get(&id));
    let stamp = AuditStamp {
        selected,
        observed: observation.map(|a| (a.generation, a.control_revision)),
        current: selected.is_some_and(|id| state.committed_frontage_topology(id).is_some()),
        presented: entry.map(|e| e.presented_stamp),
        render_revision: render.line_rebuild_count,
        enabled,
    };
    if audit.stamp.as_ref() == Some(&stamp) {
        return;
    }
    audit.rows.clear();
    audit.rendered_edges.clear();
    audit.hit_edges.clear();
    audit.component_details.clear();
    audit.summary.clear();
    let mut geometry: [MeshData; 3] = Default::default();
    if enabled && let Some(observation) = observation {
        let rendered = selected
            .and_then(|id| render.rendered_edges.get(&id))
            .map_or(&[][..], Vec::as_slice);
        audit.rows = compare(observation, entry, rendered);
        audit.rendered_edges = rendered.to_vec();
        audit.hit_edges = entry
            .into_iter()
            .flat_map(|entry| {
                entry
                    .topology
                    .iter()
                    .flat_map(|t| t.components.iter().flat_map(|c| c.edges.iter()))
                    .zip(entry.world_edges.iter().flatten())
                    .map(|(edge, _)| *edge)
            })
            .collect();
        if let Some(topology) =
            selected.and_then(|id| state.last_committed_frontage_presentation(id))
        {
            audit.component_details = topology
                .components
                .iter()
                .map(|component| {
                    format!(
                        "component {} {:?} | primary {} | parents {:?} | anchors {:?}",
                        component.id,
                        component.kind,
                        topology.primary == Some(component.id),
                        component.parents,
                        component.boundary_anchors
                    )
                })
                .collect();
        }
        let eligible = audit
            .rows
            .iter()
            .filter(|r| r.contact.omission.is_none())
            .count();
        let committed = audit
            .rows
            .iter()
            .filter(|r| r.contact.component.is_some())
            .count();
        let missing = audit
            .rows
            .iter()
            .filter(|r| r.contact.omission.is_none() && r.contact.component.is_none())
            .count();
        let render_missing = audit
            .rows
            .iter()
            .filter(|r| r.presentation_omission == Some(PresentationOmission::MissingRenderEdge))
            .count();
        let hit_missing = audit
            .rows
            .iter()
            .filter(|r| r.presentation_omission == Some(PresentationOmission::MissingHitEdge))
            .count();
        let mut omissions = BTreeMap::new();
        for row in &audit.rows {
            if let Some(reason) = row.contact.omission {
                *omissions.entry(reason).or_insert(0usize) += 1;
            }
            let Some(segment) = front_line_world_edge(state, row.contact.edge, 0.0) else {
                continue;
            };
            // Offset diagnostic witness towards the opposing side; ordinary rails,
            // unit labels and picking remain unchanged. Shape distinguishes status.
            let offset = -segment.friendly_direction * 0.34;
            let segment = FrontLineWorldEdge {
                start: segment.start + offset,
                end: segment.end + offset,
                ..segment
            };
            let (start, end) = segment.world_segment(0.20);
            for part in [0.0, 0.4, 0.8] {
                append_sloped_segment(
                    subsegment(segment, part, part + 0.16, 0.20),
                    0.035,
                    &mut geometry[0],
                );
            }
            if row.contact.component.is_some() {
                append_sloped_segment(
                    subsegment(segment, 0.2, 0.8, 0.205),
                    0.055,
                    &mut geometry[1],
                );
            }
            if (row.contact.omission.is_some() || row.presentation_omission.is_some())
                && let Some(cross) = warning_cross_segments(start, end)
            {
                for (a, b) in cross {
                    append_segment(
                        Vec2::new(a.x, a.z),
                        Vec2::new(b.x, b.z),
                        a.y + 0.015,
                        0.05,
                        &mut geometry[2],
                    );
                }
            }
        }
        audit.summary = format!(
            "Front {:?} contact audit: gen {} / shown {:?}{}\nLocal {} | eligible {eligible} | committed {committed} | render {} | hit {}\nMissing authority {missing} | render {render_missing} | hit {hit_missing}\nOmissions {omissions:?}\nF3: dashed local / bar owned / X omitted\nF4: dump exact edge IDs and reasons",
            selected.map(|id| id.value()),
            observation.generation,
            entry
                .and_then(|e| e.topology.as_ref())
                .map(|t| t.generation),
            if stamp.current {
                ""
            } else {
                " PENDING (historical contact)"
            },
            audit.rows.len(),
            audit.rendered_edges.len(),
            audit.hit_edges.len()
        );
        audit.summary.push_str(&format!(
            "\nInherited contact {} | continuation used {}\nPrimary projection rejection: {:?}\nContinuation rejection: {:?}",
            observation.continuation_edges,
            observation.used_contact_continuation,
            observation.primary_projection_rejection,
            observation.continuation_rejection,
        ));
        if let Some(reason) = observation.unresolved {
            audit.summary.push_str(&format!(
                "\nCommitted UNRESOLVED {reason:?}\nNo current effective contact responsibility; authored warning geometry only."
            ));
        }
    } else if enabled && selected.is_some() {
        audit.summary = "Contact audit unavailable (no retained solver observation)".to_owned();
    }
    for (kind, data) in [
        LayerKind::AuditLocal,
        LayerKind::AuditCommitted,
        LayerKind::AuditOmitted,
    ]
    .into_iter()
    .zip(geometry)
    {
        apply_front_line_layer(
            &mut commands,
            kind,
            GeneratedGeometry::from_mesh_data(data),
            &materials,
            &mut layers,
            &mut meshes,
            &mut query,
        );
    }
    audit.rebuilds = audit.rebuilds.saturating_add(1);
    audit.stamp = Some(stamp);
}

fn subsegment(
    segment: FrontLineWorldEdge,
    from: f32,
    to: f32,
    clearance: f32,
) -> FrontLineWorldEdge {
    FrontLineWorldEdge {
        start: segment.start.lerp(segment.end, from),
        end: segment.start.lerp(segment.end, to),
        height: segment.height + (segment.end_height - segment.height) * from + clearance,
        end_height: segment.height + (segment.end_height - segment.height) * to + clearance,
        ..segment
    }
}

pub(super) fn dump(keyboard: Res<ButtonInput<KeyCode>>, audit: Res<FrontContactPresentationAudit>) {
    if !keyboard.just_pressed(KeyCode::F4) {
        return;
    }
    for line in dump_lines(&audit) {
        println!("{line}");
    }
}

// Empty contact rows are meaningful when primary projection fails before local
// discovery. Keep the retained typed reason available to F4 in that state.
fn dump_lines(audit: &FrontContactPresentationAudit) -> Vec<String> {
    if audit.summary.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!("Project Echelon {}", audit.summary)];
    lines.extend(audit.component_details.iter().cloned());
    for row in &audit.rows {
        lines.push(format!(
            "contact {:?} | {:?} | component {:?} | omitted {:?} | render {} hit {} | {:?}",
            row.contact.edge,
            row.contact.edge.physical_edge(),
            row.contact.component,
            row.contact.omission,
            row.rendered,
            row.hit,
            row.presentation_omission
        ));
    }
    for (label, edges) in [
        ("rendered", &audit.rendered_edges),
        ("hit", &audit.hit_edges),
    ] {
        for edge in edges
            .iter()
            .filter(|e| !audit.rows.iter().any(|row| row.contact.edge == **e))
        {
            lines.push(format!(
                "{label} historical-only edge {edge:?} | {:?}",
                edge.physical_edge()
            ));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_audit_f4_retains_unresolved_reason_without_discovered_edges() {
        let audit = FrontContactPresentationAudit {
            summary: "Committed UNRESOLVED NoConnectedBoundaryPath".to_owned(),
            ..Default::default()
        };
        assert!(audit.rows.is_empty());
        assert_eq!(
            dump_lines(&audit),
            vec!["Project Echelon Committed UNRESOLVED NoConnectedBoundaryPath"]
        );
        assert!(dump_lines(&FrontContactPresentationAudit::default()).is_empty());
    }
}
