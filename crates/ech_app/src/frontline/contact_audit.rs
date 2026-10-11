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
    hud: Option<Res<crate::hud::HudLayout>>,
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
    let enabled = hud.as_deref().map_or_else(
        || readouts.iter().any(|v| *v != Visibility::Hidden),
        |hud| hud.visible(crate::hud::HudPanel::WorkDiagnostics),
    );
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
    fn hud_contact_audit_hidden_show_hide_preserves_authority_and_solver_work() {
        let mut simulation = SimulationResource::provisional();
        let edge = *simulation
            .state()
            .territorial_boundary(FactionId::SideA)
            .edges()
            .first()
            .unwrap();
        let result = simulation.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("valid frontline expected, got {result:?}");
        };
        simulation.advance_one_tick();
        assert!(
            simulation
                .state()
                .front_line_contact_audit(order_id)
                .is_some()
        );
        let before = simulation.state().clone();
        let work = before.work_diagnostics();
        let mut app = App::new();
        app.insert_resource(simulation)
            .init_resource::<FrontLineToolState>()
            .init_resource::<EffectiveFrontLineCache>()
            .init_resource::<FrontLineRenderCache>()
            .init_resource::<FrontContactPresentationAudit>()
            .init_resource::<FrontLineLayers>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<crate::hud::HudLayout>()
            .init_resource::<UiScale>()
            .add_systems(Startup, setup_front_line_materials)
            .add_systems(Update, update);
        app.world_mut()
            .resource_mut::<FrontLineToolState>()
            .select_order(Some(order_id));
        let mut window = Window::default();
        window.resolution.set(1920., 1080.);
        app.world_mut().spawn((window, bevy::window::PrimaryWindow));
        let parent = app.world_mut().spawn(Visibility::Hidden).id();
        app.world_mut().spawn((
            Visibility::Inherited,
            crate::operational_ui::DevelopmentReadout,
            ChildOf(parent),
        ));
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let audit = app.world().resource::<FrontContactPresentationAudit>();
        assert!(!audit.stamp.as_ref().unwrap().enabled);
        assert!(audit.summary.is_empty());
        assert!(audit.rows.is_empty());
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 0);
        let rebuilds = audit.rebuilds;
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            app.world()
                .resource::<FrontContactPresentationAudit>()
                .rebuilds,
            rebuilds
        );

        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_developer();
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let audit = app.world().resource::<FrontContactPresentationAudit>();
        assert!(audit.stamp.as_ref().unwrap().enabled);
        assert!(!audit.summary.is_empty());
        assert!(!audit.rows.is_empty());
        assert!(!app.world().resource::<Assets<Mesh>>().is_empty());
        let rebuilds = audit.rebuilds;
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            app.world()
                .resource::<FrontContactPresentationAudit>()
                .rebuilds,
            rebuilds
        );

        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let audit = app.world().resource::<FrontContactPresentationAudit>();
        assert!(!audit.stamp.as_ref().unwrap().enabled);
        assert!(audit.summary.is_empty());
        assert!(audit.rows.is_empty());
        for (_, visibility) in app
            .world_mut()
            .query_filtered::<(&LayerKind, &Visibility), With<Mesh3d>>()
            .iter(app.world())
        {
            assert_eq!(
                *visibility,
                Visibility::Hidden,
                "diagnostic witnesses are hidden with the drawer"
            );
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );

        // The minimal legacy route still honors its original readout toggle.
        app.world_mut().remove_resource::<crate::hud::HudLayout>();
        app.update();
        assert!(
            app.world()
                .resource::<FrontContactPresentationAudit>()
                .stamp
                .as_ref()
                .unwrap()
                .enabled
        );
        assert!(
            !app.world()
                .resource::<FrontContactPresentationAudit>()
                .summary
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
    }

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
