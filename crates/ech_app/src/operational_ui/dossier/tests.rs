use super::*;
use ech_sim::{FactionId, SimTick};

fn demo() -> SimulationResource {
    let state = ech_sim::build_national_resources_demo(
        ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap()
        .map,
    )
    .unwrap();
    SimulationResource::for_player(state, FactionId::SideA)
}

#[test]
fn dossier_physical_counts_match_authority_and_records_remain_private() {
    let mut sim = demo();
    for _ in 0..4 {
        sim.advance_one_tick();
    }
    let state = sim.state();
    let before = state.clone();
    let work = state.supply_work_diagnostics();
    let id = FormationId::new(110);
    let summary = build_formation_summary(&sim, id, sim.clock().elapsed()).unwrap();
    let authority = state.formation_supply_summary(id).unwrap();
    assert_eq!(summary.physical.len(), authority.units);
    assert_eq!(summary.effective_battalions, 9);
    let sheet = Sheet::formation(&sim, &summary, Page::Logistics, true).unwrap();
    let delivered = sheet
        .rows
        .iter()
        .find(|(name, _)| *name == "Last cycle")
        .unwrap();
    assert!(
        delivered
            .1
            .starts_with(&format!("{} received", authority.last_refill))
    );
    assert!(
        sheet
            .rows
            .iter()
            .any(|(name, _)| *name == "National reserve")
    );
    let unit = ech_sim::PERSONNEL_COMMAND_DEPLETED;
    let people = Sheet::unit(&sim, unit, Page::Personnel).unwrap();
    let overview = Sheet::formation(&sim, &summary, Page::Overview, true).unwrap();
    let hq_duty = state.unit_duty(summary.hq.unwrap().0).unwrap();
    assert!(overview.brief.contains(hq_duty.execution.label()));
    let orders = Sheet::unit(&sim, unit, Page::Operations).unwrap();
    let duty = state.unit_duty(unit).unwrap();
    assert!(
        orders
            .rows
            .contains(&("Execution", duty.execution.label().into()))
    );
    let command = Sheet::unit(&sim, unit, Page::Command).unwrap();
    let battalion = state.oob().battalion_formation_for_unit(unit).unwrap();
    assert!(
        command
            .rows
            .iter()
            .any(|(key, value)| *key == "Command line"
                && value.contains(battalion.technical_label()))
    );
    let staff = state.unit_personnel_status(unit).unwrap();
    assert!(people.rows[0].1.contains(&format!(
        "Short by {}",
        staff.actual.deficit(staff.authorised).regular
    )));
    let observer = SimulationResource::for_player(before.clone(), FactionId::SideB);
    for page in [
        Page::Logistics,
        Page::Personnel,
        Page::Advanced,
        Page::Operations,
        Page::Command,
    ] {
        assert!(!page.available(Subject::Formation(id), &observer));
        assert!(!page.available(Subject::Unit(unit), &observer));
        let hidden = Sheet::formation(&observer, &summary, page, true).unwrap();
        assert!(hidden.rows.is_empty() && hidden.readings[2].is_none() && hidden.action.is_none());
    }
    assert_eq!(state, &before);
    assert_eq!(state.supply_work_diagnostics(), work);
}

#[test]
fn selection_tabs_are_retained_and_primary_action_begins_the_existing_front_tool_only() {
    let mut app = App::new();
    let sim = SimulationResource::provisional();
    let before = sim.state().clone();
    let owner = FormationId::new(110);
    app.insert_resource(sim)
        .init_resource::<InspectorState>()
        .init_resource::<FormationSelection>()
        .init_resource::<MapSelection>()
        .init_resource::<FormationSummaryCache>()
        .init_resource::<ActiveMapTool>()
        .init_resource::<ToolbarState>()
        .init_resource::<crate::frontline::FrontLineToolState>()
        .init_resource::<PresentationInvalidations>()
        .init_resource::<HudLayout>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<UiScale>()
        .add_systems(Startup, setup_operational_ui)
        .add_systems(
            Update,
            (input, update_summary_cache, prepare, sync, scroll_buttons).chain(),
        );
    app.world_mut().spawn((
        Window {
            resolution: (1920, 1080).into(),
            ..default()
        },
        bevy::window::PrimaryWindow,
    ));
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_formation();
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(owner);
    app.world_mut()
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::FormationSelection);
    app.world_mut()
        .resource_mut::<HudLayout>()
        .open_details(crate::hud::HudDetails::Selection);
    crate::hud::refresh_layout(app.world_mut());
    app.update();
    let ids = app
        .world_mut()
        .query_filtered::<Entity, With<Element>>()
        .iter(app.world())
        .collect::<Vec<_>>();
    assert!(!ids.is_empty());
    let action = app
        .world_mut()
        .query_filtered::<Entity, With<Front>>()
        .single(app.world())
        .unwrap();
    assert!(app.world().get::<UiButtonEnabled>(action).unwrap().0);
    let viewport = app
        .world_mut()
        .query_filtered::<Entity, With<InspectorViewport>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(viewport).insert(ComputedNode {
        size: Vec2::new(600., 400.),
        content_size: Vec2::new(600., 980.),
        inverse_scale_factor: 0.5,
        ..default()
    });
    app.update();
    let down = app
        .world_mut()
        .query::<(Entity, &ScrollStep)>()
        .iter(app.world())
        .find_map(|(e, step)| matches!(step, ScrollStep::Down).then_some(e))
        .unwrap();
    assert!(app.world().get::<UiButtonEnabled>(down).unwrap().0);
    *app.world_mut().get_mut::<Interaction>(down).unwrap() = Interaction::Pressed;
    app.update();
    app.update(); // A held activation cannot scroll again on the next frame.
    assert_eq!(app.world().get::<ScrollPosition>(viewport).unwrap().y, 140.);
    let tab = app
        .world_mut()
        .query::<(Entity, &Page)>()
        .iter(app.world())
        .find(|(_, p)| **p == Page::Operations)
        .unwrap()
        .0;
    *app.world_mut().get_mut::<Interaction>(tab).unwrap() = Interaction::Pressed;
    app.update();
    assert_eq!(
        app.world().resource::<InspectorState>().dossier.page,
        Page::Operations
    );
    assert_eq!(app.world().get::<ScrollPosition>(viewport).unwrap().y, 0.);
    let count = app
        .world()
        .resource::<FormationSummaryCache>()
        .rebuild_count;
    app.update();
    assert_eq!(
        app.world()
            .resource::<FormationSummaryCache>()
            .rebuild_count,
        count
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<Element>>()
            .iter(app.world())
            .collect::<Vec<_>>(),
        ids
    );
    *app.world_mut().get_mut::<Interaction>(action).unwrap() = Interaction::Pressed;
    app.update();
    assert_eq!(
        *app.world().resource::<ActiveMapTool>(),
        ActiveMapTool::FrontLineDraw
    );
    assert_eq!(
        app.world().resource::<ToolbarState>().context(),
        ToolbarContext::FrontLineDrawing
    );
    assert_eq!(
        app.world().resource::<InspectorState>().dossier.subject,
        Some(Subject::Formation(owner))
    );
    assert!(!app.world().get::<UiButtonEnabled>(action).unwrap().0);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert_eq!(before.clock().elapsed(), SimTick::ZERO);
}
