#[test]
fn role_cache_refresh_removes_departed_participants_and_plan_switch_clears_overlay() {
    use ech_sim::{OffensiveLocalRole as Role, OffensiveParticipantStatus as Status};
    let (mut state, source) = fixture();
    let id = install_plan(&mut state, source);
    state.apply_command(&GameCommand::SetOffensiveExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: ech_sim::OffensiveExecutionAction::Execute,
    });
    let mut plan = state.offensive_plan(id).unwrap().clone();
    assert!(plan.execution.participants.len() >= 4);
    for (participant, role) in plan.execution.participants.iter_mut().zip([
        Role::Hold,
        Role::Attack,
        Role::Support,
        Role::Reserve,
    ]) {
        participant.decision.role = role;
    }
    let unit = plan.execution.participants[3].unit_id;
    plan.execution.reserves.selected.insert(unit);
    let mut view = roles::ParticipantRoles::default();
    view.refresh(&state, Some(&plan));
    view.toggle(RoleFilter::Reserve);
    assert!(view.highlighted().any(|(id, _)| id == unit));
    let before = state.clone();
    let work = state.work_diagnostics();
    let rebuilds = view.rebuilds;
    let changed = view.changed_entries;
    for _ in 0..100 {
        view.refresh(&state, Some(&plan));
    }
    assert_eq!(view.rebuilds, rebuilds);
    assert_eq!(view.changed_entries, changed);
    plan.execution.participants[3].decision.role = Role::Attack;
    plan.revision += 1;
    view.refresh(&state, Some(&plan));
    assert_eq!(view.changed_entries, changed + 1);
    plan.execution.participants[3].status = Status::Removed;
    plan.revision += 1;
    view.refresh(&state, Some(&plan));
    let mut selection = crate::selection::MapSelection::default();
    let simulation = SimulationResource::new(state.clone());
    view.select_reserves(&mut selection, &simulation, false);
    assert!(!selection.units().contains(unit));
    plan.id = OffensivePlanId::new(id.value() + 1);
    view.refresh(&state, Some(&plan));
    assert_eq!(view.filter, None);
    view.toggle(RoleFilter::All);
    view.refresh(&state, None);
    assert_eq!(view.highlighted().count(), 0);
    assert_eq!(state, before);
    assert_eq!(state.work_diagnostics(), work);
}

#[test]
fn paused_inspector_pages_and_role_refresh_do_not_change_clone_future() {
    let (mut state, source) = fixture();
    let id = install_plan(&mut state, source);
    state.apply_command(&GameCommand::SetOffensiveExecution {
        issuing_faction: FactionId::SideA,
        plan_id: id,
        action: ech_sim::OffensiveExecutionAction::Execute,
    });
    let before = state.clone();
    let mut app = app_for(state.clone());
    app.world_mut()
        .resource_mut::<OffensiveTool>()
        .open(&state, source);
    app.world_mut()
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::OffensivePlan);
    app.update();
    let work = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .work_diagnostics();
    let revision = app.world().resource::<PreviewCache>().revision;
    let role_rebuilds = app.world().resource::<OffensiveTool>().roles.rebuilds;
    for frame in 0..120 {
        {
            let mut tool = app.world_mut().resource_mut::<OffensiveTool>();
            tool.detail_page = frame;
            tool.roles.toggle(RoleFilter::All);
        }
        app.update();
        assert!(!app.world().resource::<OffensiveTool>().inspector.is_empty());
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }
    assert_eq!(app.world().resource::<PreviewCache>().revision, revision);
    assert_eq!(
        app.world().resource::<OffensiveTool>().roles.rebuilds,
        role_rebuilds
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
    for _ in 0..100 {
        state.advance_one_tick();
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    }
}
