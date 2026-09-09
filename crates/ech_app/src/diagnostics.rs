//! Optional F3 observations. Reading these never runs a simulation solver.
use bevy::prelude::*;
use ech_sim::{HeadquartersResponsibility, SimulationWorkDiagnostics};

use crate::{
    operational_ui::{DevelopmentReadout, FormationSelection},
    simulation::SimulationResource,
};

pub(crate) struct WorkDiagnosticsPlugin;

impl Plugin for WorkDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            PostUpdate,
            update.after(crate::selection::SelectionResolved),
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
    formation: Option<ech_sim::FormationId>,
    revisions: [u64; 8],
    hq_order: Option<(ech_sim::UnitId, u64, ech_sim::OrderStatus)>,
    work: SimulationWorkDiagnostics,
    rendering: Option<crate::frontline::FrontLineRenderDiagnostics>,
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Name::new("Project Echelon simulation work and HQ diagnostics"),
        WorkReadout::default(),
        DevelopmentReadout,
        Visibility::Hidden,
        Text::new("Simulation work: awaiting ticks"),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.88)),
        Node {
            position_type: PositionType::Absolute,
            top: px(144),
            right: px(12),
            width: px(470),
            padding: UiRect::all(px(8)),
            ..default()
        },
    ));
}

fn update(
    simulation: Res<SimulationResource>,
    selection: Res<FormationSelection>,
    rendering: Option<Res<crate::frontline::FrontLineRenderDiagnostics>>,
    mut readouts: Query<(&Visibility, &mut Text, &mut WorkReadout)>,
) {
    let state = simulation.state();
    let tick = state.clock().elapsed().value();
    for (visibility, mut text, mut readout) in &mut readouts {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let totals = state.work_diagnostics();
        let key = DiagnosticStamp {
            tick,
            formation: selection.selected(),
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
            rendering: rendering.as_deref().copied(),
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
        let mut value = format_work(ticks, work);
        if let Some(rendering) = rendering.as_deref() {
            value.push_str(&format!(
                "\nFront render totals: geometry {} | meshes {} | markers {}",
                rendering.effective_geometry_rebuilds,
                rendering.line_mesh_rebuilds,
                rendering.marker_rebuilds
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
    format!(
        "Simulation work / {ticks} ticks (64-tick samples)\nPlans {} | revisions {} | participants {}\nTargets {} | groups {} | estimates friendly/enemy {}/{}\nCohesion {} | paths {} | visited nodes {}\nIntent writes {} | retained {} | unchanged inputs {}\nRevision causes: combat {} | readiness {}\nFront projections {} | candidates {} | distances {}\nHQ solves {} | candidates {} | routes {}",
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
        d.headquarters_routes
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
