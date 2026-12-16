//! Disposable cumulative work measurements; never consulted by game rules.
use std::sync::atomic::{AtomicU64, Ordering};

/// Deterministic work counts. Take two snapshots and use `since` to measure an
/// authoritative tick interval. Explicit read-only queries are counted as work
/// too, so keep frontend queries outside a measured simulation-only interval.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SimulationWorkDiagnostics {
    pub objective_capture_reconsiderations: u64,
    pub objective_hold_reconsiderations: u64,
    pub objective_hold_candidates: u64,
    pub objective_hold_commands: u64,
    pub objective_hold_retained: u64,
    pub encounter_observations: u64,
    pub encounter_decisions: u64,
    pub encounter_candidates: u64,
    pub encounter_commands: u64,
    pub encounter_retained_orders: u64,
    pub army_child_summaries: u64,
    pub army_reconsiderations: u64,
    pub command_summary_children: u64,
    pub command_summary_units: u64,
    pub coverage_evaluations: u64,
    pub coverage_repairs: u64,
    pub operational_reintegrations: u64,
    pub defensive_reconsiderations: u64,
    pub defensive_cells_assessed: u64,
    pub defensive_watch_writes: u64,
    pub continuity_evaluations: u64,
    pub fallback_candidates: u64,
    pub fallback_routes: u64,
    pub fallback_reconsiderations: u64,
    pub fallback_responsibilities: u64,
    pub defensive_routes: u64,

    pub front_topology_boundary_edges: u64,
    pub front_topology_control_edge_checks: u64,
    pub front_topology_frontier_writes: u64,
    pub front_topology_continuation_comparisons: u64,
    pub front_topology_rebuilds: u64,
    pub front_topology_discoveries: u64,
    pub front_topology_lineage_comparisons: u64,
    pub front_topology_splits: u64,
    pub front_topology_merges: u64,
    pub front_topology_sector_reassignments: u64,

    pub offensive_breach_connection_searches: u64,
    pub offensive_breach_connection_nodes: u64,
    pub offensive_reserve_selections: u64,
    pub offensive_reserve_role_writes: u64,
    pub offensive_breach_evaluations: u64,
    pub offensive_breach_revisions: u64,
    pub offensive_exploitation_reconsiderations: u64,
    pub offensive_exploitation_commits: u64,
    pub offensive_exploitation_path_requests: u64,

    pub offensive_route_proposals_reused: u64,
    /// Exact geometric distance evaluations; excludes comparisons of cached distances.
    pub front_line_deviation_comparisons: u64,
    pub front_line_candidate_paths: u64,
    pub headquarters_reservation_visits: u64,
    pub offensive_plans_reconsidered: u64,
    pub offensive_planner_revisions: u64,
    pub offensive_participants_reconsidered: u64,
    pub offensive_local_targets: u64,
    pub offensive_candidate_groups: u64,
    pub offensive_friendly_estimates: u64,
    pub offensive_enemy_estimates: u64,
    pub offensive_exposure_evaluations: u64,
    pub offensive_path_requests: u64,
    pub offensive_intent_writes: u64,
    pub offensive_identical_intents_avoided: u64,
    pub offensive_combat_wakeups: u64,
    pub offensive_readiness_wakeups: u64,
    pub offensive_combat_revisions: u64,
    pub offensive_readiness_revisions: u64,
    pub offensive_inputs_unchanged: u64,
    pub movement_searches: u64,
    pub movement_nodes_visited: u64,
    pub front_line_projections: u64,
    pub front_line_projection_queries: u64,
    pub front_line_partitions: u64,
    pub front_line_reconciliations: u64,
    pub front_line_routes: u64,
    pub headquarters_solves: u64,
    pub headquarters_routes: u64,
    pub headquarters_candidates: u64,
    pub destination_intent_passes: u64,
}
impl SimulationWorkDiagnostics {
    /// Saturating difference, also safe if instrumentation was reset meanwhile.
    #[must_use]
    pub fn since(self, earlier: Self) -> Self {
        Self {
            objective_capture_reconsiderations: self
                .objective_capture_reconsiderations
                .saturating_sub(earlier.objective_capture_reconsiderations),
            objective_hold_reconsiderations: self
                .objective_hold_reconsiderations
                .saturating_sub(earlier.objective_hold_reconsiderations),
            objective_hold_candidates: self
                .objective_hold_candidates
                .saturating_sub(earlier.objective_hold_candidates),
            objective_hold_commands: self
                .objective_hold_commands
                .saturating_sub(earlier.objective_hold_commands),
            objective_hold_retained: self
                .objective_hold_retained
                .saturating_sub(earlier.objective_hold_retained),
            encounter_observations: self
                .encounter_observations
                .saturating_sub(earlier.encounter_observations),
            encounter_decisions: self
                .encounter_decisions
                .saturating_sub(earlier.encounter_decisions),
            encounter_candidates: self
                .encounter_candidates
                .saturating_sub(earlier.encounter_candidates),
            encounter_commands: self
                .encounter_commands
                .saturating_sub(earlier.encounter_commands),
            encounter_retained_orders: self
                .encounter_retained_orders
                .saturating_sub(earlier.encounter_retained_orders),
            army_child_summaries: self
                .army_child_summaries
                .saturating_sub(earlier.army_child_summaries),
            army_reconsiderations: self
                .army_reconsiderations
                .saturating_sub(earlier.army_reconsiderations),
            command_summary_children: self
                .command_summary_children
                .saturating_sub(earlier.command_summary_children),
            command_summary_units: self
                .command_summary_units
                .saturating_sub(earlier.command_summary_units),
            coverage_evaluations: self
                .coverage_evaluations
                .saturating_sub(earlier.coverage_evaluations),
            coverage_repairs: self
                .coverage_repairs
                .saturating_sub(earlier.coverage_repairs),
            operational_reintegrations: self
                .operational_reintegrations
                .saturating_sub(earlier.operational_reintegrations),
            defensive_reconsiderations: self
                .defensive_reconsiderations
                .saturating_sub(earlier.defensive_reconsiderations),
            defensive_cells_assessed: self
                .defensive_cells_assessed
                .saturating_sub(earlier.defensive_cells_assessed),
            defensive_watch_writes: self
                .defensive_watch_writes
                .saturating_sub(earlier.defensive_watch_writes),
            continuity_evaluations: self
                .continuity_evaluations
                .saturating_sub(earlier.continuity_evaluations),
            fallback_candidates: self
                .fallback_candidates
                .saturating_sub(earlier.fallback_candidates),
            fallback_routes: self.fallback_routes.saturating_sub(earlier.fallback_routes),
            fallback_reconsiderations: self
                .fallback_reconsiderations
                .saturating_sub(earlier.fallback_reconsiderations),
            fallback_responsibilities: self
                .fallback_responsibilities
                .saturating_sub(earlier.fallback_responsibilities),
            defensive_routes: self
                .defensive_routes
                .saturating_sub(earlier.defensive_routes),
            front_topology_boundary_edges: self
                .front_topology_boundary_edges
                .saturating_sub(earlier.front_topology_boundary_edges),
            front_topology_control_edge_checks: self
                .front_topology_control_edge_checks
                .saturating_sub(earlier.front_topology_control_edge_checks),
            front_topology_frontier_writes: self
                .front_topology_frontier_writes
                .saturating_sub(earlier.front_topology_frontier_writes),
            front_topology_continuation_comparisons: self
                .front_topology_continuation_comparisons
                .saturating_sub(earlier.front_topology_continuation_comparisons),
            front_topology_rebuilds: self
                .front_topology_rebuilds
                .saturating_sub(earlier.front_topology_rebuilds),
            front_topology_discoveries: self
                .front_topology_discoveries
                .saturating_sub(earlier.front_topology_discoveries),
            front_topology_lineage_comparisons: self
                .front_topology_lineage_comparisons
                .saturating_sub(earlier.front_topology_lineage_comparisons),
            front_topology_splits: self
                .front_topology_splits
                .saturating_sub(earlier.front_topology_splits),
            front_topology_merges: self
                .front_topology_merges
                .saturating_sub(earlier.front_topology_merges),
            front_topology_sector_reassignments: self
                .front_topology_sector_reassignments
                .saturating_sub(earlier.front_topology_sector_reassignments),
            offensive_breach_connection_searches: self
                .offensive_breach_connection_searches
                .saturating_sub(earlier.offensive_breach_connection_searches),
            offensive_breach_connection_nodes: self
                .offensive_breach_connection_nodes
                .saturating_sub(earlier.offensive_breach_connection_nodes),
            offensive_reserve_selections: self
                .offensive_reserve_selections
                .saturating_sub(earlier.offensive_reserve_selections),
            offensive_reserve_role_writes: self
                .offensive_reserve_role_writes
                .saturating_sub(earlier.offensive_reserve_role_writes),
            offensive_breach_evaluations: self
                .offensive_breach_evaluations
                .saturating_sub(earlier.offensive_breach_evaluations),
            offensive_breach_revisions: self
                .offensive_breach_revisions
                .saturating_sub(earlier.offensive_breach_revisions),
            offensive_exploitation_reconsiderations: self
                .offensive_exploitation_reconsiderations
                .saturating_sub(earlier.offensive_exploitation_reconsiderations),
            offensive_exploitation_commits: self
                .offensive_exploitation_commits
                .saturating_sub(earlier.offensive_exploitation_commits),
            offensive_exploitation_path_requests: self
                .offensive_exploitation_path_requests
                .saturating_sub(earlier.offensive_exploitation_path_requests),

            offensive_route_proposals_reused: self
                .offensive_route_proposals_reused
                .saturating_sub(earlier.offensive_route_proposals_reused),
            front_line_deviation_comparisons: self
                .front_line_deviation_comparisons
                .saturating_sub(earlier.front_line_deviation_comparisons),
            front_line_candidate_paths: self
                .front_line_candidate_paths
                .saturating_sub(earlier.front_line_candidate_paths),
            headquarters_reservation_visits: self
                .headquarters_reservation_visits
                .saturating_sub(earlier.headquarters_reservation_visits),
            offensive_plans_reconsidered: self
                .offensive_plans_reconsidered
                .saturating_sub(earlier.offensive_plans_reconsidered),
            offensive_planner_revisions: self
                .offensive_planner_revisions
                .saturating_sub(earlier.offensive_planner_revisions),
            offensive_participants_reconsidered: self
                .offensive_participants_reconsidered
                .saturating_sub(earlier.offensive_participants_reconsidered),
            offensive_local_targets: self
                .offensive_local_targets
                .saturating_sub(earlier.offensive_local_targets),
            offensive_candidate_groups: self
                .offensive_candidate_groups
                .saturating_sub(earlier.offensive_candidate_groups),
            offensive_friendly_estimates: self
                .offensive_friendly_estimates
                .saturating_sub(earlier.offensive_friendly_estimates),
            offensive_enemy_estimates: self
                .offensive_enemy_estimates
                .saturating_sub(earlier.offensive_enemy_estimates),
            offensive_exposure_evaluations: self
                .offensive_exposure_evaluations
                .saturating_sub(earlier.offensive_exposure_evaluations),
            offensive_path_requests: self
                .offensive_path_requests
                .saturating_sub(earlier.offensive_path_requests),
            offensive_intent_writes: self
                .offensive_intent_writes
                .saturating_sub(earlier.offensive_intent_writes),
            offensive_identical_intents_avoided: self
                .offensive_identical_intents_avoided
                .saturating_sub(earlier.offensive_identical_intents_avoided),
            offensive_combat_wakeups: self
                .offensive_combat_wakeups
                .saturating_sub(earlier.offensive_combat_wakeups),
            offensive_readiness_wakeups: self
                .offensive_readiness_wakeups
                .saturating_sub(earlier.offensive_readiness_wakeups),
            offensive_combat_revisions: self
                .offensive_combat_revisions
                .saturating_sub(earlier.offensive_combat_revisions),
            offensive_readiness_revisions: self
                .offensive_readiness_revisions
                .saturating_sub(earlier.offensive_readiness_revisions),
            offensive_inputs_unchanged: self
                .offensive_inputs_unchanged
                .saturating_sub(earlier.offensive_inputs_unchanged),
            movement_searches: self
                .movement_searches
                .saturating_sub(earlier.movement_searches),
            movement_nodes_visited: self
                .movement_nodes_visited
                .saturating_sub(earlier.movement_nodes_visited),
            front_line_projections: self
                .front_line_projections
                .saturating_sub(earlier.front_line_projections),
            front_line_projection_queries: self
                .front_line_projection_queries
                .saturating_sub(earlier.front_line_projection_queries),
            front_line_partitions: self
                .front_line_partitions
                .saturating_sub(earlier.front_line_partitions),
            front_line_reconciliations: self
                .front_line_reconciliations
                .saturating_sub(earlier.front_line_reconciliations),
            front_line_routes: self
                .front_line_routes
                .saturating_sub(earlier.front_line_routes),
            headquarters_solves: self
                .headquarters_solves
                .saturating_sub(earlier.headquarters_solves),
            headquarters_routes: self
                .headquarters_routes
                .saturating_sub(earlier.headquarters_routes),
            headquarters_candidates: self
                .headquarters_candidates
                .saturating_sub(earlier.headquarters_candidates),
            destination_intent_passes: self
                .destination_intent_passes
                .saturating_sub(earlier.destination_intent_passes),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum WorkMetric {
    ObjectiveCaptureReconsiderations,
    ObjectiveHoldReconsiderations,
    ObjectiveHoldCandidates,
    ObjectiveHoldCommands,
    ObjectiveHoldRetained,
    EncounterObservations,
    EncounterDecisions,
    EncounterCandidates,
    EncounterCommands,
    EncounterRetainedOrders,
    ArmyChildSummaries,
    ArmyReconsiderations,
    CommandSummaryChildren,
    CommandSummaryUnits,
    CoverageEvaluations,
    CoverageRepairs,
    OperationalReintegrations,
    DefensiveReconsiderations,
    DefensiveCellsAssessed,
    DefensiveWatchWrites,
    ContinuityEvaluations,
    FallbackCandidates,
    FallbackRoutes,
    FallbackReconsiderations,
    FallbackResponsibilities,
    DefensiveRoutes,

    FrontTopologyBoundaryEdges,
    FrontTopologyControlEdgeChecks,
    FrontTopologyFrontierWrites,
    FrontTopologyContinuationComparisons,
    FrontTopologyRebuilds,
    FrontTopologyDiscoveries,
    FrontTopologyLineageComparisons,
    FrontTopologySplits,
    FrontTopologyMerges,
    FrontTopologySectorReassignments,

    OffensiveBreachConnectionSearches,
    OffensiveBreachConnectionNodes,
    OffensiveReserveSelections,
    OffensiveReserveRoleWrites,
    OffensiveBreachEvaluations,
    OffensiveBreachRevisions,
    OffensiveExploitationReconsiderations,
    OffensiveExploitationCommits,
    OffensiveExploitationPathRequests,

    OffensiveRouteProposalsReused,
    FrontLineDeviationComparisons,
    FrontLineCandidatePaths,
    HeadquartersReservationVisits,
    OffensivePlansReconsidered,
    OffensivePlannerRevisions,
    OffensiveParticipantsReconsidered,
    OffensiveLocalTargets,
    OffensiveCandidateGroups,
    OffensiveFriendlyEstimates,
    OffensiveEnemyEstimates,
    OffensiveExposureEvaluations,
    OffensivePathRequests,
    OffensiveIntentWrites,
    OffensiveIdenticalIntentsAvoided,
    OffensiveCombatWakeups,
    OffensiveReadinessWakeups,
    OffensiveCombatRevisions,
    OffensiveReadinessRevisions,
    OffensiveInputsUnchanged,
    MovementSearches,
    MovementNodesVisited,
    FrontLineProjections,
    FrontLineProjectionQueries,
    FrontLinePartitions,
    FrontLineReconciliations,
    FrontLineRoutes,
    HeadquartersSolves,
    HeadquartersRoutes,
    HeadquartersCandidates,
    DestinationIntentPasses,
}
const WORK_METRIC_COUNT: usize = WorkMetric::DestinationIntentPasses as usize + 1;

#[derive(Debug)]
pub(crate) struct WorkCounters {
    counts: [AtomicU64; WORK_METRIC_COUNT],
    #[cfg(test)]
    pub(crate) stage_ns: Option<[u128; 7]>,
}
impl Default for WorkCounters {
    fn default() -> Self {
        Self {
            counts: std::array::from_fn(|_| AtomicU64::new(0)),
            #[cfg(test)]
            stage_ns: None,
        }
    }
}
impl Clone for WorkCounters {
    fn clone(&self) -> Self {
        Self {
            counts: std::array::from_fn(|i| AtomicU64::new(self.counts[i].load(Ordering::Relaxed))),
            #[cfg(test)]
            stage_ns: self.stage_ns,
        }
    }
}
impl WorkCounters {
    // Atomics keep instrumented queries Sync for Bevy's resource wrapper.
    // These independent counters never synchronize simulation decisions.
    pub(crate) fn record(&self, metric: WorkMetric, amount: u64) {
        self.counts[metric as usize].fetch_add(amount, Ordering::Relaxed);
    }
    pub(crate) fn snapshot(&self) -> SimulationWorkDiagnostics {
        SimulationWorkDiagnostics {
            objective_capture_reconsiderations: self.counts
                [WorkMetric::ObjectiveCaptureReconsiderations as usize]
                .load(Ordering::Relaxed),
            objective_hold_reconsiderations: self.counts
                [WorkMetric::ObjectiveHoldReconsiderations as usize]
                .load(Ordering::Relaxed),
            objective_hold_candidates: self.counts[WorkMetric::ObjectiveHoldCandidates as usize]
                .load(Ordering::Relaxed),
            objective_hold_commands: self.counts[WorkMetric::ObjectiveHoldCommands as usize]
                .load(Ordering::Relaxed),
            objective_hold_retained: self.counts[WorkMetric::ObjectiveHoldRetained as usize]
                .load(Ordering::Relaxed),
            encounter_observations: self.counts[WorkMetric::EncounterObservations as usize]
                .load(Ordering::Relaxed),
            encounter_decisions: self.counts[WorkMetric::EncounterDecisions as usize]
                .load(Ordering::Relaxed),
            encounter_candidates: self.counts[WorkMetric::EncounterCandidates as usize]
                .load(Ordering::Relaxed),
            encounter_commands: self.counts[WorkMetric::EncounterCommands as usize]
                .load(Ordering::Relaxed),
            encounter_retained_orders: self.counts[WorkMetric::EncounterRetainedOrders as usize]
                .load(Ordering::Relaxed),
            army_child_summaries: self.counts[WorkMetric::ArmyChildSummaries as usize]
                .load(Ordering::Relaxed),
            army_reconsiderations: self.counts[WorkMetric::ArmyReconsiderations as usize]
                .load(Ordering::Relaxed),
            command_summary_children: self.counts[WorkMetric::CommandSummaryChildren as usize]
                .load(Ordering::Relaxed),
            command_summary_units: self.counts[WorkMetric::CommandSummaryUnits as usize]
                .load(Ordering::Relaxed),
            coverage_evaluations: self.counts[WorkMetric::CoverageEvaluations as usize]
                .load(Ordering::Relaxed),
            coverage_repairs: self.counts[WorkMetric::CoverageRepairs as usize]
                .load(Ordering::Relaxed),
            operational_reintegrations: self.counts[WorkMetric::OperationalReintegrations as usize]
                .load(Ordering::Relaxed),
            defensive_reconsiderations: self.counts[WorkMetric::DefensiveReconsiderations as usize]
                .load(Ordering::Relaxed),
            defensive_cells_assessed: self.counts[WorkMetric::DefensiveCellsAssessed as usize]
                .load(Ordering::Relaxed),
            defensive_watch_writes: self.counts[WorkMetric::DefensiveWatchWrites as usize]
                .load(Ordering::Relaxed),
            continuity_evaluations: self.counts[WorkMetric::ContinuityEvaluations as usize]
                .load(Ordering::Relaxed),
            fallback_candidates: self.counts[WorkMetric::FallbackCandidates as usize]
                .load(Ordering::Relaxed),
            fallback_routes: self.counts[WorkMetric::FallbackRoutes as usize]
                .load(Ordering::Relaxed),
            fallback_reconsiderations: self.counts[WorkMetric::FallbackReconsiderations as usize]
                .load(Ordering::Relaxed),
            fallback_responsibilities: self.counts[WorkMetric::FallbackResponsibilities as usize]
                .load(Ordering::Relaxed),
            defensive_routes: self.counts[WorkMetric::DefensiveRoutes as usize]
                .load(Ordering::Relaxed),

            front_topology_boundary_edges: self.counts
                [WorkMetric::FrontTopologyBoundaryEdges as usize]
                .load(Ordering::Relaxed),
            front_topology_control_edge_checks: self.counts
                [WorkMetric::FrontTopologyControlEdgeChecks as usize]
                .load(Ordering::Relaxed),
            front_topology_frontier_writes: self.counts
                [WorkMetric::FrontTopologyFrontierWrites as usize]
                .load(Ordering::Relaxed),
            front_topology_continuation_comparisons: self.counts
                [WorkMetric::FrontTopologyContinuationComparisons as usize]
                .load(Ordering::Relaxed),
            front_topology_rebuilds: self.counts[WorkMetric::FrontTopologyRebuilds as usize]
                .load(Ordering::Relaxed),
            front_topology_discoveries: self.counts[WorkMetric::FrontTopologyDiscoveries as usize]
                .load(Ordering::Relaxed),
            front_topology_lineage_comparisons: self.counts
                [WorkMetric::FrontTopologyLineageComparisons as usize]
                .load(Ordering::Relaxed),
            front_topology_splits: self.counts[WorkMetric::FrontTopologySplits as usize]
                .load(Ordering::Relaxed),
            front_topology_merges: self.counts[WorkMetric::FrontTopologyMerges as usize]
                .load(Ordering::Relaxed),
            front_topology_sector_reassignments: self.counts
                [WorkMetric::FrontTopologySectorReassignments as usize]
                .load(Ordering::Relaxed),
            offensive_breach_connection_searches: self.counts
                [WorkMetric::OffensiveBreachConnectionSearches as usize]
                .load(Ordering::Relaxed),
            offensive_breach_connection_nodes: self.counts
                [WorkMetric::OffensiveBreachConnectionNodes as usize]
                .load(Ordering::Relaxed),
            offensive_reserve_selections: self.counts
                [WorkMetric::OffensiveReserveSelections as usize]
                .load(Ordering::Relaxed),
            offensive_reserve_role_writes: self.counts
                [WorkMetric::OffensiveReserveRoleWrites as usize]
                .load(Ordering::Relaxed),
            offensive_breach_evaluations: self.counts
                [WorkMetric::OffensiveBreachEvaluations as usize]
                .load(Ordering::Relaxed),
            offensive_breach_revisions: self.counts[WorkMetric::OffensiveBreachRevisions as usize]
                .load(Ordering::Relaxed),
            offensive_exploitation_reconsiderations: self.counts
                [WorkMetric::OffensiveExploitationReconsiderations as usize]
                .load(Ordering::Relaxed),
            offensive_exploitation_commits: self.counts
                [WorkMetric::OffensiveExploitationCommits as usize]
                .load(Ordering::Relaxed),
            offensive_exploitation_path_requests: self.counts
                [WorkMetric::OffensiveExploitationPathRequests as usize]
                .load(Ordering::Relaxed),

            offensive_route_proposals_reused: self.counts
                [WorkMetric::OffensiveRouteProposalsReused as usize]
                .load(Ordering::Relaxed),
            front_line_deviation_comparisons: self.counts
                [WorkMetric::FrontLineDeviationComparisons as usize]
                .load(Ordering::Relaxed),
            front_line_candidate_paths: self.counts[WorkMetric::FrontLineCandidatePaths as usize]
                .load(Ordering::Relaxed),
            headquarters_reservation_visits: self.counts
                [WorkMetric::HeadquartersReservationVisits as usize]
                .load(Ordering::Relaxed),
            offensive_plans_reconsidered: self.counts
                [WorkMetric::OffensivePlansReconsidered as usize]
                .load(Ordering::Relaxed),
            offensive_planner_revisions: self.counts
                [WorkMetric::OffensivePlannerRevisions as usize]
                .load(Ordering::Relaxed),
            offensive_participants_reconsidered: self.counts
                [WorkMetric::OffensiveParticipantsReconsidered as usize]
                .load(Ordering::Relaxed),
            offensive_local_targets: self.counts[WorkMetric::OffensiveLocalTargets as usize]
                .load(Ordering::Relaxed),
            offensive_candidate_groups: self.counts[WorkMetric::OffensiveCandidateGroups as usize]
                .load(Ordering::Relaxed),
            offensive_friendly_estimates: self.counts
                [WorkMetric::OffensiveFriendlyEstimates as usize]
                .load(Ordering::Relaxed),
            offensive_enemy_estimates: self.counts[WorkMetric::OffensiveEnemyEstimates as usize]
                .load(Ordering::Relaxed),
            offensive_exposure_evaluations: self.counts
                [WorkMetric::OffensiveExposureEvaluations as usize]
                .load(Ordering::Relaxed),
            offensive_path_requests: self.counts[WorkMetric::OffensivePathRequests as usize]
                .load(Ordering::Relaxed),
            offensive_intent_writes: self.counts[WorkMetric::OffensiveIntentWrites as usize]
                .load(Ordering::Relaxed),
            offensive_identical_intents_avoided: self.counts
                [WorkMetric::OffensiveIdenticalIntentsAvoided as usize]
                .load(Ordering::Relaxed),
            offensive_combat_wakeups: self.counts[WorkMetric::OffensiveCombatWakeups as usize]
                .load(Ordering::Relaxed),
            offensive_readiness_wakeups: self.counts
                [WorkMetric::OffensiveReadinessWakeups as usize]
                .load(Ordering::Relaxed),
            offensive_combat_revisions: self.counts[WorkMetric::OffensiveCombatRevisions as usize]
                .load(Ordering::Relaxed),
            offensive_readiness_revisions: self.counts
                [WorkMetric::OffensiveReadinessRevisions as usize]
                .load(Ordering::Relaxed),
            offensive_inputs_unchanged: self.counts[WorkMetric::OffensiveInputsUnchanged as usize]
                .load(Ordering::Relaxed),
            movement_searches: self.counts[WorkMetric::MovementSearches as usize]
                .load(Ordering::Relaxed),
            movement_nodes_visited: self.counts[WorkMetric::MovementNodesVisited as usize]
                .load(Ordering::Relaxed),
            front_line_projections: self.counts[WorkMetric::FrontLineProjections as usize]
                .load(Ordering::Relaxed),
            front_line_projection_queries: self.counts
                [WorkMetric::FrontLineProjectionQueries as usize]
                .load(Ordering::Relaxed),
            front_line_partitions: self.counts[WorkMetric::FrontLinePartitions as usize]
                .load(Ordering::Relaxed),
            front_line_reconciliations: self.counts[WorkMetric::FrontLineReconciliations as usize]
                .load(Ordering::Relaxed),
            front_line_routes: self.counts[WorkMetric::FrontLineRoutes as usize]
                .load(Ordering::Relaxed),
            headquarters_solves: self.counts[WorkMetric::HeadquartersSolves as usize]
                .load(Ordering::Relaxed),
            headquarters_routes: self.counts[WorkMetric::HeadquartersRoutes as usize]
                .load(Ordering::Relaxed),
            headquarters_candidates: self.counts[WorkMetric::HeadquartersCandidates as usize]
                .load(Ordering::Relaxed),
            destination_intent_passes: self.counts[WorkMetric::DestinationIntentPasses as usize]
                .load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_observations_are_independent_between_clones_and_never_authority() {
        let mut state = crate::GameState::new(ech_core::MicroHexMap::new());
        let mut twin = state.clone();
        state.record_work(WorkMetric::OffensivePlannerRevisions, 7);
        assert_eq!(state.work_diagnostics().offensive_planner_revisions, 7);
        assert_eq!(twin.work_diagnostics().offensive_planner_revisions, 0);
        assert_eq!(state, twin);
        state.reset_work_diagnostics();
        state.advance_ticks(20);
        twin.advance_ticks(20);
        assert_eq!(state, twin);
        assert_eq!(state.work_diagnostics().headquarters_reservation_visits, 0);
    }
}
