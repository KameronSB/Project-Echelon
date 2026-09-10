#[test]
fn v3_commitment_observation_reports_admission_and_disabled_policy_passively() {
    let (mut state, id, _, reserve) =
        v3_capture_fixture(Posture::Balanced, UnitEntryCause::CombatAdvance);
    let breach = &state
        .offensive_plan(id)
        .unwrap()
        .execution
        .breakthroughs
        .breaches[0];
    assert_eq!(
        breach.commitment_observation.reason,
        crate::OffensiveCommitmentReason::ExploitationDisabled
    );
    assert_eq!(breach.observed_reserve_available(), Some(true));
    v3_exploitation_policy(&mut state, id, crate::OffensiveExploitationPolicy::Limited);
    v3_operational_pass(&mut state, id);
    let execution = &state.offensive_plan(id).unwrap().execution;
    let breach = &execution.breakthroughs.breaches[0];
    assert_eq!(
        breach.commitment_observation,
        crate::OffensiveCommitmentObservation {
            eligible_reserves: 1,
            attempted_reserves: 1,
            reason: crate::OffensiveCommitmentReason::Committed,
        }
    );
    assert!(execution.breakthroughs.is_committed(reserve));
    let before = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..200 {
        assert_eq!(breach.observed_reserve_available(), Some(true));
        assert_eq!(breach.commitment_observation.attempted_reserves, 1);
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
    let serialized = serde_json::to_string(execution).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::OffensiveExecution>(&serialized).unwrap(),
        *execution
    );
}

#[test]
fn v3_last_presentation_snapshot_never_unblocks_current_pending_source() {
    let (mut state, id) = sustained_v3_open_front_fixture();
    let source = state.offensive_plan(id).unwrap().source;
    let snapshot = state
        .last_committed_front_line_presentation(source)
        .map(|(revision, generation, result)| (revision, generation, result.clone()))
        .unwrap();
    let cell = snapshot.2.edges().unwrap()[0].opposing();
    state
        .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    let before = state.clone();
    let work = state.work_diagnostics();
    for _ in 0..200 {
        assert_eq!(
            state.last_committed_front_line_presentation(source),
            Some((snapshot.0, snapshot.1, &snapshot.2))
        );
        assert_eq!(state.committed_effective_front_line_result(source), None);
        assert_eq!(
            state.offensive_plan_status(id),
            Some(crate::OffensivePlanStatus::Blocked(
                crate::OffensivePlanBlockReason::SourcePendingProjection
            ))
        );
    }
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
}
