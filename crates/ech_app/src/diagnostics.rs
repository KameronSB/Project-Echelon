//! Optional F3 observations. Reading these never runs a simulation solver.
use crate::session::SessionAppExt;
use bevy::prelude::*;
use ech_sim::{HeadquartersResponsibility, SimulationWorkDiagnostics};

use crate::{
    operational_ui::{DevelopmentReadout, FormationSelection},
    simulation::SimulationResource,
};

pub(crate) struct WorkDiagnosticsPlugin;

impl Plugin for WorkDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.add_session_systems(Startup, setup).add_session_systems(
            PostUpdate,
            update
                .before(crate::hud::HudApplied)
                .after(crate::selection::SelectionResolved)
                .after(crate::frontline::contact_audit::FrontContactAuditUpdated),
        );
    }
}

#[derive(Component, Default)]
struct WorkReadout {
    baseline: Option<(u64, SimulationWorkDiagnostics)>,
    completed: Option<(u64, SimulationWorkDiagnostics)>,
    displayed: Option<DiagnosticStamp>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DiagnosticStamp {
    tick: u64,
    opponent: Option<(ech_sim::CountryId, u64)>,
    camera_pitch: Option<i32>,
    offensive: Option<ech_sim::OffensivePlanId>,
    formation: Option<ech_sim::FormationId>,
    frontline: Option<(ech_sim::FrontLineOrderId, Option<ech_sim::FrontComponentId>)>,
    revisions: [u64; 8],
    hq_order: Option<(ech_sim::UnitId, u64, ech_sim::OrderStatus)>,
    work: SimulationWorkDiagnostics,
    role_cache: Option<(u64, u64)>,
    rendering: Option<crate::frontline::FrontLineRenderDiagnostics>,
    contact_audit_revision: u64,
}

fn setup(mut commands: Commands, hud: Option<Res<crate::hud::HudLayout>>) {
    commands
        .spawn((
            Name::new("Developer work observations"),
            crate::hud::HudPanel::WorkDiagnostics,
            Visibility::Hidden,
            crate::ui_theme::UiPointerSurface,
            ScrollPosition::default(),
            GlobalZIndex(30),
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.88)),
        ))
        .with_children(|parent| {
            parent.spawn((
                Name::new("Project Echelon simulation work and HQ diagnostics"),
                WorkReadout::default(),
                DevelopmentReadout,
                if hud.is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                Text::new("Simulation work: awaiting ticks"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.88)),
                Node {
                    width: percent(100),
                    flex_shrink: 0.,
                    padding: UiRect::all(px(8)),
                    ..default()
                },
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn update(
    simulation: Res<SimulationResource>,
    selection: Res<FormationSelection>,
    offensive: Option<Res<crate::offensive::OffensiveTool>>,
    rendering: Option<Res<crate::frontline::FrontLineRenderDiagnostics>>,
    frontline: Option<Res<crate::frontline::FrontLineToolState>>,
    contact_audit: Option<Res<crate::frontline::contact_audit::FrontContactPresentationAudit>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    cameras: Query<&crate::camera::OperationalCamera>,
    mut readouts: Query<(&Visibility, &mut Text, &mut WorkReadout)>,
) {
    let state = simulation.state();
    let tick = state.clock().elapsed().value();
    for (visibility, mut text, mut readout) in &mut readouts {
        if hud.as_ref().map_or(*visibility == Visibility::Hidden, |h| {
            !h.visible(crate::hud::HudPanel::WorkDiagnostics)
        }) {
            continue;
        }
        let totals = state.work_diagnostics();
        let key = DiagnosticStamp {
            tick,
            opponent: state.opponent().map(|p| (p.country, p.reviews)),
            camera_pitch: cameras
                .single()
                .ok()
                .map(|camera| camera.diagnostic_pitch_degrees()),
            offensive: offensive.as_deref().and_then(|tool| tool.selected),
            formation: selection.selected(),
            frontline: frontline.as_deref().and_then(|tool| {
                tool.selected_order()
                    .map(|id| (id, tool.selected_component()))
            }),
            revisions: [
                state.control_revision(),
                state.front_line_revision(),
                state.offensive_plan_revision(),
                state.unit_state_revision(),
                state.occupancy_revision(),
                state.operational_membership_revision(),
                state.oob_structure_revision(),
                state.movement_rule_revision(),
            ],
            hq_order: selection
                .selected()
                .and_then(|id| state.oob().formation(id))
                .and_then(|formation| formation.hq_unit())
                .and_then(|id| {
                    state
                        .order(id)
                        .map(|order| (id, order.revision(), order.status()))
                }),
            work: totals,
            role_cache: offensive
                .as_deref()
                .map(|tool| (tool.roles.rebuilds, tool.roles.changed_entries)),
            rendering: rendering.as_deref().copied(),
            contact_audit_revision: contact_audit.as_deref().map_or(0, |audit| audit.rebuilds),
        };
        if readout.displayed == Some(key) {
            continue;
        }
        readout.displayed = Some(key);
        let (start, baseline) = *readout.baseline.get_or_insert((tick, totals));
        let elapsed = tick.saturating_sub(start);
        if elapsed >= 64 {
            readout.completed = Some((elapsed, totals.since(baseline)));
            readout.baseline = Some((tick, totals));
        }
        let (ticks, work) = readout
            .completed
            .unwrap_or((elapsed, totals.since(baseline)));
        let mut value = String::new();
        if let Some(policy) = state.opponent() {
            value.push_str(&crate::hud::opponent_trace(policy));
        }
        if let Some(pitch) = key.camera_pitch {
            value.push_str(&format!("Camera pitch: {pitch} deg (R/F)\n\n"));
        }
        if let Some(audit) = contact_audit.as_deref()
            && !audit.summary.is_empty()
        {
            value.push_str(&format!("{}\n\n", audit.summary));
        }
        value.push_str(&format_work(ticks, work));
        if let Some(plan) = offensive
            .as_deref()
            .and_then(|tool| tool.selected)
            .and_then(|id| state.offensive_plan(id))
        {
            value.push_str(&format!(
                "\n\nOffensive {} | reserve {}: {}/{} target | exploitation {}",
                plan.id,
                crate::offensive::reserve_policy_label(plan.execution.reserve_policy),
                plan.execution.reserves.selected.len(),
                plan.execution.reserves.target,
                crate::offensive::exploitation_policy_label(plan.execution.exploitation_policy)
            ));
            value.push_str(&crate::offensive::breakthrough_summary_text(
                &plan.execution,
            ));
        }
        if let Some(tool) = offensive.as_deref() {
            value.push_str(&format!(
                "\nRole cache: {} rebuilds | {} changed entries",
                tool.roles.rebuilds, tool.roles.changed_entries
            ));
        }
        if let Some(rendering) = rendering.as_deref() {
            value.push_str(&format!(
                "\nFront render totals: geometry {} | meshes {} | markers {}",
                rendering.effective_geometry_rebuilds,
                rendering.line_mesh_rebuilds,
                rendering.marker_rebuilds
            ));
            value.push_str(&format!("\nFront pending retained {} | conversion failures {}\nLayers enabled {} | camera-visible {}", rendering.pending_retained, rendering.conversion_failures, rendering.visible_layers, rendering.camera_visible_layers));
        }
        if let Some((id, selected)) = key.frontline
            && let Some(topology) = state.last_committed_frontage_presentation(id)
        {
            value.push_str(&format!(
                "\nFront {id}: topology {} | primary {:?}{}",
                topology.generation,
                topology.primary,
                if state.committed_frontage_topology(id).is_none() {
                    " | pending"
                } else {
                    ""
                }
            ));
            for component in topology
                .components
                .iter()
                .filter(|c| selected.is_none_or(|id| c.id == id))
                .take(4)
            {
                let sectors = topology
                    .sectors
                    .iter()
                    .filter(|s| s.component == component.id)
                    .count();
                let units = topology
                    .responsibilities
                    .values()
                    .filter(|id| **id == component.id)
                    .count();
                value.push_str(&format!("\n#{} {:?}: {} edges, {sectors} secondary sectors, {units} Bn\nInterior {:?} | parents {:?} | seam {:?}", component.id, component.kind, component.edges.len(), component.interior, component.parents, component.vertices.first()));
                if component.boundary_anchors.iter().any(Option::is_some) {
                    value.push_str(&format!(
                        "\nBoundary anchors: {:?} (exact IDs: F4)",
                        component
                            .boundary_anchors
                            .map(|anchor| anchor.map(|anchor| anchor.boundary))
                    ));
                }
            }
            value.push_str(&format!(
                "\nLast transition: {:?}",
                topology.changes.iter().take(3).collect::<Vec<_>>()
            ));
        }
        if let Some(diagnostic) = selection
            .selected()
            .and_then(|id| state.headquarters_positioning_diagnostic(id))
        {
            value.push_str(&format!(
                "\n\nHQ {} at {:?}: {:?}",
                diagnostic.unit_id, diagnostic.current_position, diagnostic.decision
            ));
            let responsibility = match diagnostic.responsibility {
                HeadquartersResponsibility::Resolved {
                    order_id,
                    effective_generation,
                    subordinate_sector,
                    edges,
                    ..
                } => format!(
                    "front {order_id} generation {effective_generation}, {} edges{}",
                    edges.len(),
                    if subordinate_sector { " (sector)" } else { "" }
                ),
                other => format!("{other:?}"),
            };
            value.push_str(&format!("\nResponsibility: {responsibility}\nDistance {:?} | outside band {:?}\nDestination {:?} | manual respected: {}\nSource offensive {:?} | assault control: {}",
                diagnostic.distance_to_front, diagnostic.distance_outside_acceptable_band,
                diagnostic.active_destination.or(diagnostic.last_solver_outcome.and_then(|outcome| outcome.preferred_destination)),
                diagnostic.manual_suppresses_repositioning, diagnostic.source_offensive, diagnostic.offensive_controls_headquarters));
        }
        text.0 = value;
    }
}

fn format_work(ticks: u64, d: SimulationWorkDiagnostics) -> String {
    let mut text = format!(
        "Simulation work / {ticks} ticks (64-tick samples)\nPlans {} | revisions {} | participants {}\nTargets {} | groups {} | estimates friendly/enemy {}/{}\nCohesion {} | paths {} | visited nodes {}\nIntent writes {} | retained {} | unchanged inputs {}\nRevision causes: combat {} | readiness {}\nFront projections {} | candidates {} | distances {}\nHQ solves {} | candidates {} | routes {}\nReserve selections {} | role writes {}\nBreach evaluations {} | revisions {} | connection searches/nodes {}/{}\nExploitation reconsidered {} | commits {} | paths {}",
        d.offensive_plans_reconsidered,
        d.offensive_planner_revisions,
        d.offensive_participants_reconsidered,
        d.offensive_local_targets,
        d.offensive_candidate_groups,
        d.offensive_friendly_estimates,
        d.offensive_enemy_estimates,
        d.offensive_exposure_evaluations,
        d.movement_searches,
        d.movement_nodes_visited,
        d.offensive_intent_writes,
        d.offensive_identical_intents_avoided,
        d.offensive_inputs_unchanged,
        d.offensive_combat_revisions,
        d.offensive_readiness_revisions,
        d.front_line_projections,
        d.front_line_candidate_paths,
        d.front_line_deviation_comparisons,
        d.headquarters_solves,
        d.headquarters_candidates,
        d.headquarters_routes,
        d.offensive_reserve_selections,
        d.offensive_reserve_role_writes,
        d.offensive_breach_evaluations,
        d.offensive_breach_revisions,
        d.offensive_breach_connection_searches,
        d.offensive_breach_connection_nodes,
        d.offensive_exploitation_reconsiderations,
        d.offensive_exploitation_commits,
        d.offensive_exploitation_path_requests
    );
    text.push_str(&format!("\nTopology: edges {} | rebuilds {} | discoveries {}\nLineage {} | splits/merges {}/{} | responsibility writes {}", d.front_topology_boundary_edges, d.front_topology_rebuilds, d.front_topology_discoveries, d.front_topology_lineage_comparisons, d.front_topology_splits, d.front_topology_merges, d.front_topology_sector_reassignments));
    text.push_str(&format!(
        "\nControl checks {} | frontier writes {} | continuation checks {}",
        d.front_topology_control_edge_checks,
        d.front_topology_frontier_writes,
        d.front_topology_continuation_comparisons
    ));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_offensive_policies_refresh_without_ticks_or_planner_work() {
        use ech_sim::{CommandResult, FactionId, FormationId, GameCommand};
        let mut simulation = SimulationResource::provisional();
        let edge = simulation
            .state()
            .territorial_boundary(FactionId::SideA)
            .edges()[0];
        let CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = simulation.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        })
        else {
            panic!("valid source should be created");
        };
        let CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(plan_id)) =
            simulation.apply_command(&GameCommand::CreateOffensivePlan {
                issuing_faction: FactionId::SideA,
                source: order_id,
                objective_cells: vec![
                    ech_core::MicroHexCoord::new(4, 0),
                    ech_core::MicroHexCoord::new(4, 1),
                ],
            })
        else {
            panic!("valid objective should be created");
        };
        let tick = simulation.clock().elapsed();
        let mut app = App::new();
        app.insert_resource(simulation)
            .init_resource::<FormationSelection>()
            .init_resource::<crate::offensive::OffensiveTool>()
            .add_plugins(WorkDiagnosticsPlugin);
        app.update();
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<WorkReadout>>()
            .single(app.world())
            .unwrap();
        *app.world_mut().get_mut::<Visibility>(entity).unwrap() = Visibility::Visible;
        app.world_mut()
            .resource_mut::<crate::offensive::OffensiveTool>()
            .selected = Some(plan_id);
        app.update();
        let initial = app.world().get::<Text>(entity).unwrap();
        assert!(initial.contains("reserve Auto: 0/0 target | exploitation None"));
        assert!(initial.contains("Breaches: 0 candidate | 0 secured"));
        for command in [
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction: FactionId::SideA,
                plan_id,
                policy: ech_sim::OffensiveReservePolicy::Percent20,
            },
            GameCommand::SetOffensiveExploitationPolicy {
                issuing_faction: FactionId::SideA,
                plan_id,
                policy: ech_sim::OffensiveExploitationPolicy::Limited,
            },
        ] {
            assert!(
                matches!(app.world_mut().resource_mut::<SimulationResource>().apply_command(&command),
                CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::PolicyChanged(id)) if id == plan_id)
            );
        }
        let authority = app.world().resource::<SimulationResource>().state().clone();
        let counts = authority.work_diagnostics();
        for _ in 0..20 {
            app.update();
        }
        let refreshed = app.world().get::<Text>(entity).unwrap();
        assert!(refreshed.contains("reserve 20%: 0/0 target | exploitation Limited"));
        assert!(refreshed.contains("Reserve selections 0 | role writes 0"));
        assert!(refreshed.contains("Breach evaluations 0 | revisions 0"));
        assert!(refreshed.contains("Exploitation reconsidered 0 | commits 0 | paths 0"));
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .clock()
                .elapsed(),
            tick
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &authority
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            counts
        );
        app.world_mut()
            .resource_mut::<crate::offensive::OffensiveTool>()
            .selected = None;
        app.update();
        assert!(
            !app.world()
                .get::<Text>(entity)
                .unwrap()
                .contains(" target | exploitation")
        );
    }

    #[test]
    fn paused_commands_and_render_changes_refresh_diagnostics() {
        let mut app = App::new();
        app.insert_resource(SimulationResource::provisional())
            .init_resource::<FormationSelection>()
            .init_resource::<crate::frontline::FrontLineRenderDiagnostics>()
            .add_plugins(WorkDiagnosticsPlugin);
        app.update();
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<WorkReadout>>()
            .single(app.world())
            .unwrap();
        *app.world_mut().get_mut::<Visibility>(entity).unwrap() = Visibility::Visible;
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(ech_sim::FormationId::new(110));
        app.update();
        let before = app.world().get::<Text>(entity).unwrap().0.clone();
        let state = app.world().resource::<SimulationResource>().state();
        let tick = state.clock().elapsed();
        let edge = state
            .territorial_boundary(ech_sim::FactionId::SideA)
            .edges()[0];
        let result = app
            .world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&ech_sim::GameCommand::CreateFrontLineOrder {
                issuing_faction: ech_sim::FactionId::SideA,
                commanding_formation: ech_sim::FormationId::new(110),
                edges: vec![edge],
            });
        assert!(matches!(
            result,
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created { .. })
        ));
        let work = app
            .world()
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics();
        app.update();
        let after = app.world().get::<Text>(entity).unwrap();
        assert_ne!(after.0, before);
        assert!(after.contains("Responsibility: front"));
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .clock()
                .elapsed(),
            tick
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
        app.world_mut()
            .resource_mut::<crate::frontline::FrontLineRenderDiagnostics>()
            .line_mesh_rebuilds = 7;
        app.update();
        assert!(
            app.world()
                .get::<Text>(entity)
                .unwrap()
                .contains("meshes 7")
        );
    }

    #[test]
    fn diagnostic_frames_and_hq_reads_do_not_change_authority_or_run_solvers() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let counts = simulation.state().work_diagnostics();
        let mut app = App::new();
        app.insert_resource(simulation)
            .init_resource::<FormationSelection>()
            .add_plugins(WorkDiagnosticsPlugin);
        app.update();
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<WorkReadout>>()
            .single(app.world())
            .unwrap();
        *app.world_mut().get_mut::<Visibility>(entity).unwrap() = Visibility::Visible;
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(ech_sim::FormationId::new(110));
        for _ in 0..20 {
            app.update();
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
            counts
        );
        assert!(
            app.world()
                .get::<Text>(entity)
                .unwrap()
                .contains("64-tick samples")
        );
    }
}
