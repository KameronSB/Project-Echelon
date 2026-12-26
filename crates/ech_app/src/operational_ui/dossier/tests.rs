use super::*;
use crate::simulation::CommandQueue;
use ech_sim::{
    CommandResult, CommanderMode, CommanderPolicy, FactionId, GameCommand, IntelligenceResult,
    SimTick,
};
use intelligence::Control as C;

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

fn army_orders() -> (SimulationResource, FormationId, ech_sim::OffensivePlanId) {
    let mut state = SimulationResource::provisional().state().clone();
    let issuing_faction = FactionId::SideA;
    let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created { army, .. }) = state
        .apply_command(&GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations: [110, 130, 140, 115, 112].map(FormationId::new).to_vec(),
        })
    else {
        panic!("army fixture");
    };
    let edges = crate::frontline::army_sectors::verification_frontage(&state);
    let CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
        order_id: source,
        ..
    }) = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction,
        commanding_formation: army,
        edges,
    })
    else {
        panic!("army frontage");
    };
    let result = state.apply_command(&GameCommand::CreateOffensivePlan {
        issuing_faction,
        source,
        objective_cells: (-3..=3)
            .map(|r| ech_core::MicroHexCoord::new(2, r))
            .collect(),
    });
    let CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(plan_id)) =
        result
    else {
        panic!("{result:?}");
    };
    (
        SimulationResource::for_player(state, issuing_faction),
        army,
        plan_id,
    )
}

#[test]
fn own_point_operations_expose_retained_tactical_branches_and_unit_roles_passively() {
    use ech_sim::{
        FrontLineCommandResult, FrontLineObjectiveCommandResult, FrontLineObjectiveMode,
        FrontLineObjectiveRequest, FrontLineObjectiveSpec, OffensiveParticipantStatus,
    };
    let owner = FormationId::new(110);
    let faction = FactionId::SideA;
    let mut state = SimulationResource::provisional().state().clone();
    let edges = crate::frontline::army_sectors::verification_frontage(&state);
    let targets = edges
        .iter()
        .map(|edge| edge.opposing())
        .collect::<BTreeSet<_>>();
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: source, ..
    }) = state.apply_command(&GameCommand::CreateFrontLineOrder {
        issuing_faction: faction,
        commanding_formation: owner,
        edges,
    })
    else {
        panic!("expected an admitted source");
    };
    let preview = targets
        .into_iter()
        .find_map(|target| {
            (state.control_at(target)
                == Some(ech_sim::TerritorialControl::Controlled(faction.opposite())))
            .then(|| {
                state
                    .preview_frontline_objective(FrontLineObjectiveRequest {
                        issuing_faction: faction,
                        source,
                        execution_source: None,
                        objective: FrontLineObjectiveSpec {
                            target,
                            mode: FrontLineObjectiveMode::CaptureAndHold,
                            ..Default::default()
                        },
                        relocation_handoffs: vec![],
                        offensive_handoff: None,
                    })
                    .ok()
            })
            .flatten()
        })
        .expect("at least one admissible hostile point adjacent to the authored sector");
    let result = state.apply_command(&GameCommand::SetFrontLineObjective {
        preview: Box::new(preview),
    });
    assert!(
        matches!(
            result,
            CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated { .. })
        ),
        "{result:?}"
    );
    let sim = SimulationResource::for_player(state, faction);
    let before = sim.state().clone();
    let work = sim.state().work_diagnostics();
    let point = sim.state().objective_for_source(source).unwrap();
    let plan = sim
        .state()
        .offensive_plan(point.offensive_plan.unwrap())
        .unwrap();
    assert!(sim.state().is_tactical_point(plan.id));
    let branches = plan
        .execution
        .participants
        .iter()
        .filter(|p| p.status != OffensiveParticipantStatus::Removed)
        .map(|p| p.responsibility)
        .collect::<BTreeSet<_>>();
    let participant = plan
        .execution
        .participants
        .iter()
        .find(|p| {
            p.status != OffensiveParticipantStatus::Removed
                && branches.first() == Some(&p.responsibility)
        })
        .unwrap();
    let branch = sim
        .state()
        .oob()
        .formation(participant.responsibility)
        .unwrap()
        .technical_label();

    let summary = build_formation_summary(&sim, owner, sim.clock().elapsed()).unwrap();
    let sheet = Sheet::formation(&sim, &summary, Page::Operations, true).unwrap();
    assert!(sheet.rows.len() <= ROWS);
    let text = sheet
        .rows
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Tactical review") && text.contains("Last reviewed"));
    assert!(text.contains("attack /") && text.contains("support /") && text.contains("reserve"));
    assert!(text.contains("failed /") && text.contains("safety holds"));
    assert!(text.contains("holders /"));
    assert!(text.contains(branch));
    for id in branches.iter().take(3) {
        assert!(text.contains(sim.state().oob().formation(*id).unwrap().technical_label()));
    }
    let unit = Sheet::unit(&sim, participant.unit_id, Page::Operations).unwrap();
    assert!(unit.rows.len() <= ROWS);
    assert!(
        unit.rows
            .iter()
            .any(|(label, value)| *label == "Tactical branch" && value == branch)
    );
    let review = &unit
        .rows
        .iter()
        .find(|(label, _)| *label == "Tactical review")
        .unwrap()
        .1;
    assert!(review.contains(" | "));
    if let Some(target) = participant.decision.target {
        assert!(review.contains(&format!("Local target ({}, {})", target.q(), target.r())));
    }

    let observer = SimulationResource::for_player(before.clone(), faction.opposite());
    let hidden = Sheet::formation(&observer, &summary, Page::Operations, true).unwrap();
    assert!(
        hidden
            .rows
            .iter()
            .all(|(label, _)| !label.starts_with("Tactical"))
    );
    let hidden_unit = Sheet::unit(&observer, participant.unit_id, Page::Operations).unwrap();
    assert!(
        hidden_unit
            .rows
            .iter()
            .all(|(label, _)| !label.starts_with("Tactical"))
    );
    assert_eq!(sim.state(), &before);
    assert_eq!(sim.state().work_diagnostics(), work);
}

#[test]
fn operations_reports_corps_execution_under_an_empty_army_parent_without_solving() {
    use ech_sim::{OffensiveExecutionAction as Action, OffensiveExecutionPhase as Phase};
    let (mut sim, army, plan_id) = army_orders();
    let issuing_faction = FactionId::SideA;
    for (action, phase) in [
        (None, Phase::Planned),
        (Some(Action::Execute), Phase::Active),
        (Some(Action::Pause), Phase::Paused),
        (Some(Action::Resume), Phase::Active),
    ] {
        if let Some(action) = action {
            sim.apply_player_command(&GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action,
            })
            .unwrap();
        }
        let state = sim.state();
        let before = state.clone();
        let work = state.work_diagnostics();
        let plan = state.offensive_plan(plan_id).unwrap();
        assert_eq!(plan.execution.phase, phase);
        assert_eq!(
            crate::command_cards::operation_status(state, army),
            match phase {
                Phase::Planned => "Planned",
                Phase::Active => "Offensive",
                Phase::Paused => "Paused",
                Phase::Completed => "Complete",
            }
        );
        assert!(plan.execution.participants.is_empty());
        let report = state.operational_progress(plan_id).unwrap();
        let summary = build_formation_summary(&sim, army, sim.clock().elapsed()).unwrap();
        let sheet = Sheet::formation(&sim, &summary, Page::Operations, true).unwrap();
        assert!(sheet.brief.contains(report.reason.label()));
        assert!(!sheet.heading.contains("#F"));
        assert_eq!(
            sheet
                .responsibilities
                .iter()
                .filter(|row| row.focus.is_some())
                .count(),
            report.delegated
        );
        assert!(
            sheet
                .rows
                .iter()
                .any(|(key, text)| *key == "Responsibility" && text.contains("Primary"))
        );
        assert!(sheet.rows.len() <= ROWS);
        assert!(
            sheet
                .rows
                .iter()
                .all(|(label, _)| !label.starts_with("Tactical"))
        );
        if let Some(parent_plan) = state.offensive_plan(plan_id)
            && let Some((lane, participant)) = state
                .execution_plans(parent_plan)
                .into_iter()
                .find_map(|lane| {
                    lane.execution
                        .participants
                        .first()
                        .map(|participant| (lane, participant))
                })
        {
            assert!(!state.is_tactical_point(lane.id));
            let unit = Sheet::unit(&sim, participant.unit_id, Page::Operations).unwrap();
            assert!(
                unit.rows
                    .iter()
                    .all(|(label, _)| !label.starts_with("Tactical"))
            );
        }

        let (_, text) = sheet.rows.iter().find(|(k, _)| *k == "Execution").unwrap();
        assert!(text.contains("Corps orders active"));
        if phase == Phase::Planned {
            assert!(sheet.brief.contains("Execute"));
            assert!(text.contains("frontline roster") && !text.contains("Bn admitted"));
        } else {
            assert!(report.participants > 0);
            assert!(text.contains(&format!("{} Bn admitted", report.participants)));
            assert!(text.contains(&format!("{} designated", report.reserves)));
            assert!(text.contains(&format!("{} waiting", report.waiting)));
            assert!(text.contains(&format!("{} exploiting", report.committed)));
        }
        let observer = SimulationResource::for_player(before.clone(), FactionId::SideB);
        let hidden = Sheet::formation(&observer, &summary, Page::Operations, true).unwrap();
        assert!(!hidden.rows.iter().any(|(name, _)| *name == "Execution"));
        assert!(hidden.responsibilities.is_empty());
        assert!(hidden.links.is_empty());
        assert_eq!(state, &before);
        assert_eq!(state.work_diagnostics(), work);
    }
}

#[test]
#[ignore = "defence-only operation on installed Northern Italy V3 terrain"]
fn breakthrough_defenders_open_their_own_battle_without_issuing_orders() {
    let (mut sim, _) =
        crate::session::load_scenario(crate::session::Scenario::ItalyFreePlay).unwrap();
    sim.set_player_faction(FactionId::SideA);
    let opening = crate::scenario_catalogue::reviews::Review::from_launch(
        "approach",
        FactionId::SideA,
        false,
    )
    .unwrap();
    sim.prepare_frontage_review(opening).unwrap();
    let owner = FormationId::new(110);
    let source = sim
        .state()
        .front_line_order_for_formation(owner)
        .unwrap()
        .id();
    assert!(sim.state().offensive_plan_for_source(source).is_none());
    while sim.clock().elapsed().value() < 172 && model::battles(sim.state(), source).is_empty() {
        sim.advance_one_tick();
    }
    let battle = *model::battles(sim.state(), source)
        .first()
        .expect("defenders engaged");
    let before = sim.state().clone();
    let mut app = dossier_app(sim, owner);
    app.init_resource::<crate::combat::CombatPanelState>();
    app.world_mut()
        .resource_mut::<InspectorState>()
        .dossier
        .page = Page::Operations;
    app.update();
    let control = app
        .world_mut()
        .query::<(Entity, &OperationLinkButton)>()
        .iter(app.world())
        .find_map(|(entity, button)| {
            matches!(button.0, Some(OperationLink::Battle(id)) if id == battle).then_some(entity)
        })
        .expect("defensive battle link");
    app.world_mut()
        .entity_mut(control)
        .insert(Interaction::Pressed);
    app.update();
    assert_eq!(
        app.world()
            .resource::<crate::combat::CombatPanelState>()
            .selected(),
        Some(battle)
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn operations_sector_focus_toggles_locally_without_command_or_selection_changes() {
    let (sim, army, plan_id) = army_orders();
    let original = sim.state().clone();
    let plan = sim.state().offensive_plan(plan_id).unwrap();
    let corps = sim
        .state()
        .army_frontage_audit(plan.source)
        .unwrap()
        .sectors[0]
        .corps;
    let mut app = dossier_app(sim, army);
    let tab = app
        .world_mut()
        .query::<(Entity, &Page)>()
        .iter(app.world())
        .find_map(|(entity, page)| (*page == Page::Operations).then_some(entity))
        .unwrap();
    *app.world_mut().get_mut::<Interaction>(tab).unwrap() = Interaction::Pressed;
    app.update();
    let show = app
        .world_mut()
        .query::<(Entity, &Element)>()
        .iter(app.world())
        .find_map(|(entity, field)| matches!(field, Element::Focus(0)).then_some(entity))
        .unwrap();
    let work = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .work_diagnostics();
    for expected in [Some(Target::Corps(corps)), None] {
        assert!(app.world().get::<UiButtonEnabled>(show).unwrap().0);
        *app.world_mut().get_mut::<Interaction>(show).unwrap() = Interaction::Pressed;
        app.update();
        let sim = app.world().resource::<SimulationResource>();
        let inspector = app.world().resource::<InspectorState>();
        assert_eq!(inspector.responsibility_highlight(sim, army), expected);
        assert_eq!(inspector.responsibility_highlight(sim, corps), None);
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(army)
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(sim.state(), &original);
        assert_eq!(sim.state().work_diagnostics(), work);
        *app.world_mut().get_mut::<Interaction>(show).unwrap() = Interaction::None;
        app.update();
    }
}

#[test]
fn responsibility_pages_reach_every_row_and_clamp_after_retirement() {
    use responsibility::{last_page, page};
    let rows = (1..=17).collect::<Vec<_>>();
    let visible = (0..=last_page(rows.len()))
        .flat_map(|index| page(&rows, index).iter().copied())
        .collect::<Vec<_>>();
    assert_eq!(visible, rows);
    assert_eq!(page(&rows[..4], 9), &[4]);
    assert!(page(&rows[..0], 9).is_empty());
}

#[test]
fn operation_status_distinguishes_recovering_waiting_and_blocked() {
    use ech_sim::{OffensiveLifecycle, OffensivePlanBlockReason, ProgressLane, ProgressReason};
    let (sim, _, plan_id) = army_orders();
    let mut progress = sim.state().operational_progress(plan_id).unwrap();
    for lane in &mut progress.lanes {
        lane.phase = ech_sim::OffensiveExecutionPhase::Active;
    }
    for (reason, expected) in [
        (ProgressReason::Recovering, "Recovering"),
        (ProgressReason::Waiting, "Waiting"),
        (ProgressReason::Stalled, "Stalled"),
        (ProgressReason::Completed, "Ground lost since completion"),
    ] {
        progress.reason = reason;
        assert_eq!(responsibility::assessment(&progress), expected);
    }
    progress.reason = ProgressReason::Combat;
    assert_eq!(responsibility::assessment(&progress), "Continuing");
    let lane: &mut ProgressLane = &mut progress.lanes[0];
    lane.block = Some(OffensivePlanBlockReason::SourcePendingProjection);
    assert_eq!(responsibility::assessment(&progress), "Partial");
    progress.lanes[0].block = None;
    progress.lanes[0].lifecycle = OffensiveLifecycle::Reorganising;
    assert_eq!(responsibility::assessment(&progress), "Partial");
    progress.reason = ProgressReason::Topology;
    progress.moving = 6;
    progress.pending = progress.lanes.len();
    for lane in &mut progress.lanes {
        lane.block = Some(OffensivePlanBlockReason::SourcePendingProjection);
    }
    assert_eq!(responsibility::assessment(&progress), "Waiting");
}

#[test]
#[ignore = "requires the canonical Northern Italy V3 package"]
fn specialised_battalion_overviews_show_current_roles_and_preserve_privacy() {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers = ech_sim::RiverCrossings::from_imported(
        &data.rivers,
        &data.map,
        ech_sim::RiverCrossingRules::v1(),
    )
    .unwrap();
    let initial = ech_sim::build_mixed_northern_italy_free_play(data.map, rivers).unwrap();
    for side in [FactionId::SideA, FactionId::SideB] {
        let sim = SimulationResource::for_player(initial.clone(), side);
        let state = sim.state();
        let work = state.work_diagnostics();
        let mut roles = BTreeSet::new();
        for unit in state.units().filter(|unit| unit.is_on_map()) {
            let Some(kind) = unit.battalion_type() else {
                continue;
            };
            let hint = crate::military::BattalionHint::read(&sim, unit.id())
                .unwrap()
                .text();
            let sheet = Sheet::unit(&sim, unit.id(), Page::Overview).unwrap();
            let profile = kind.definition();
            assert!(sheet.heading.contains(profile.label));
            if unit.faction() != side {
                assert!(sheet.rows.is_empty());
                assert!(hint.contains("at establishment"));
                continue;
            }
            assert!(hint.contains(profile.purpose) && hint.contains("personnel"));
            assert!(sheet.rows.len() <= ROWS);
            assert!(
                sheet
                    .rows
                    .iter()
                    .any(|(label, value)| *label == "Role" && value == profile.purpose)
            );
            assert!(
                sheet
                    .rows
                    .iter()
                    .any(|(label, value)| *label == "Supply demand"
                        && value.contains(&format!("{}%", profile.supply_percent)))
            );
            assert_eq!(
                sheet
                    .rows
                    .iter()
                    .any(|(label, _)| *label == "Reconnaissance"),
                profile.observation_radius > 0
            );
            roles.insert(kind);
        }
        assert_eq!(
            roles,
            ech_sim::BattalionType::MANOEUVRE.into_iter().collect()
        );
        for formation in state
            .oob()
            .formations()
            .filter(|r| r.is_active() && r.faction() == side)
        {
            let id = formation.id();
            let summary = build_formation_summary(&sim, id, sim.clock().elapsed()).unwrap();
            let sheet = Sheet::formation(&sim, &summary, Page::Overview, false).unwrap();
            assert!(sheet.rows.len() <= ROWS);
            let (_, mix) = sheet
                .rows
                .iter()
                .find(|(label, _)| *label == "Effective Battalions")
                .unwrap();
            let counts = state.battalion_composition(id);
            assert_eq!(
                counts.iter().sum::<u32>() as usize,
                summary.effective_battalions,
                "{id}"
            );
            for (kind, count) in ech_sim::BattalionType::ALL.into_iter().zip(counts) {
                if count > 0 {
                    assert!(
                        mix.lines()
                            .any(|line| line == format!("{count} × {}", kind.definition().label))
                    );
                }
            }
        }
        assert_eq!(state, &initial);
        assert_eq!(state.work_diagnostics(), work);
    }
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
    assert!(orders.rows.len() <= ROWS);
    for name in ["Position", "Destination", "Route", "Situation"] {
        assert!(
            orders
                .rows
                .iter()
                .any(|(label, value)| *label == name && !value.is_empty())
        );
    }
    let duty = state.unit_duty(unit).unwrap();
    assert!(
        orders
            .rows
            .contains(&("Execution", duty.execution.label().into()))
    );
    let command = Sheet::unit(&sim, unit, Page::Command).unwrap();
    let battalion = state.oob().battalion_formation_for_unit(unit).unwrap();
    let unit_sheet = Sheet::unit(&sim, unit, Page::Overview).unwrap();
    let parent = state
        .oob()
        .effective_parent(battalion.id(), state.clock().elapsed())
        .unwrap();
    assert!(unit_sheet.heading.contains(&format!("#U{}", unit.value())));
    assert!(overview.heading.contains(&format!("#F{}", id.value())));
    assert!(
        unit_sheet.rows.iter().any(
            |(label, value)| *label == "Reports to" && value.contains(parent.technical_label())
        )
    );
    assert!(
        unit_sheet
            .rows
            .iter()
            .any(|(label, value)| *label == "Current duty" && value == duty.role.label())
    );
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
        Page::Intelligence,
    ] {
        assert!(!page.available(Subject::Formation(id), &observer));
        assert!(!page.available(Subject::Unit(unit), &observer));
        let hidden = Sheet::formation(&observer, &summary, page, true).unwrap();
        assert!(hidden.rows.is_empty() && hidden.readings[2].is_none() && hidden.action.is_none());
    }
    assert_eq!(state, &before);
    assert_eq!(state.supply_work_diagnostics(), work);
}

fn dossier_app(sim: SimulationResource, owner: FormationId) -> App {
    let mut app = App::new();
    app.insert_resource(sim)
        .init_resource::<CommandQueue>()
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
    app
}

#[test]
fn equipment_inspector_retains_selection_and_uses_the_standing_chain() {
    use crate::industry::{self, Action};
    use ech_sim::{EquipmentFamily::InfantryEquipment, EquipmentPriority::High, EquipmentTarget};
    let mut state = demo().state().clone();
    let unit = UnitId::new(1001);
    state
        .enable_equipment(&ech_sim::EquipmentSetup {
            shortages: vec![(unit, InfantryEquipment, 4, 3)],
            ..default()
        })
        .unwrap();
    let sim = SimulationResource::for_player(state.clone(), FactionId::SideA);
    let mut app = dossier_app(sim, FormationId::new(110));
    app.init_resource::<crate::ui_theme::UiInputCapture>()
        .init_resource::<crate::simulation::CommandOutcome>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(industry::IndustryPlugin)
        .add_systems(
            PreUpdate,
            crate::clock::apply_queued_commands.in_set(crate::clock::AuthoritativeFrameBoundary),
        );
    app.world_mut().spawn((
        Action::Inspect,
        Button,
        UiButtonEnabled(true),
        BackgroundColor::default(),
    ));
    app.world_mut().resource_mut::<FormationSelection>().clear();
    app.world_mut()
        .resource_mut::<InspectorState>()
        .focus_unit();
    app.world_mut()
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::UnitSelection);
    app.world_mut()
        .resource_mut::<MapSelection>()
        .select_unit(unit, FactionId::SideA, false);
    app.update();
    let press = |app: &mut App, action| {
        let button = industry::button(app.world_mut(), action)
            .unwrap_or_else(|| panic!("missing control {action:?}"));
        *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
        app.update();
        if let Some(mut i) = app.world_mut().get_mut::<Interaction>(button) {
            *i = Interaction::None;
        }
        app.update();
    };
    press(&mut app, Action::Inspect);
    let selection = EquipmentTarget::Unit(unit);
    assert_eq!(industry::inspecting(app.world()), Some(selection));
    for expected in [
        "Short 4",
        "3 held offline",
        "No national stock",
        state.equipment_delivery(unit).label(),
    ] {
        assert!(
            app.world_mut()
                .query::<&Text>()
                .iter(app.world())
                .any(|t| t.contains(expected)),
            "missing {expected}"
        );
    }
    let army = FormationId::new(101);
    press(&mut app, Action::Parent(army));
    assert_eq!(
        industry::inspecting(app.world()),
        Some(EquipmentTarget::Formation(army))
    );
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    press(&mut app, Action::Replacement(Some(High)));
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .equipment_priority(selection),
        (High, Some(EquipmentTarget::Formation(army)))
    );
    press(&mut app, Action::Selected);
    assert_eq!(
        app.world()
            .resource::<MapSelection>()
            .single_selected_unit(),
        Some(unit)
    );
    assert_eq!(industry::inspecting(app.world()), Some(selection));
    let stale = industry::button(app.world_mut(), Action::Replacement(Some(High))).unwrap();
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        UnitId::new(1002),
        FactionId::SideA,
        false,
    );
    *app.world_mut().get_mut::<Interaction>(stale).unwrap() = Interaction::Pressed;
    app.update();
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .equipment_priority(selection),
        (High, Some(EquipmentTarget::Formation(army)))
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn combat_support_inspectors_separate_ground_equipment_from_future_air_defence() {
    let mut state = ech_sim::GameState::new(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    );
    for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
        for (i, kind) in ech_sim::BattalionType::SUPPORT.into_iter().enumerate() {
            state
                .insert_unit(ech_sim::Unit::new_battalion(
                    UnitId::new(base * 10 + i as u32),
                    side,
                    "Support",
                    ech_core::MicroHexCoord::new(i as i32 - 2, base as i32 - 2),
                    kind,
                ))
                .unwrap();
        }
    }
    for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
        let sim = SimulationResource::for_player(state.clone(), side);
        for (i, kind) in ech_sim::BattalionType::SUPPORT.into_iter().enumerate() {
            let id = UnitId::new(base * 10 + i as u32);
            let hidden_id = UnitId::new((3 - base) * 10 + i as u32);
            let def = kind.support().unwrap();
            let sheet = Sheet::unit(&sim, id, Page::Overview).unwrap();
            assert!(sheet.rows.len() <= ROWS && sheet.fire_policy.is_none());
            let count = def.authorised_equipment;
            assert!(sheet.brief.contains(&format!("{count}/{count}")));
            assert_eq!(sheet.brief.contains("Sets"), def.engineering > 0);
            assert_eq!(sheet.brief.contains("Air defence"), def.air_defence > 0);
            assert_eq!(
                sheet
                    .rows
                    .iter()
                    .any(|(_, item)| item.contains("Future air combat")),
                def.air_defence > 0
            );
            assert!(sheet.rows.iter().any(|(label, _)| *label == "Personnel"));
            let hidden = Sheet::unit(&sim, hidden_id, Page::Overview).unwrap();
            assert!(hidden.rows.is_empty() && hidden.brief.is_empty());
        }
        assert_eq!(sim.state(), &state);
    }
}

#[test]
fn artillery_inspector_buttons_bind_to_one_current_unit_and_never_issue_automatic_orders() {
    use FireSupportPolicy::*;
    let initial = crate::artillery_ui::fixture();
    for (side, first, other, enemy) in [(FactionId::SideA, 1, 2, 3), (FactionId::SideB, 3, 4, 1)] {
        let sim = SimulationResource::for_player(initial.clone(), side);
        let id = UnitId::new(first);
        for unit in [id, UnitId::new(other)] {
            let sheet = Sheet::unit(&sim, unit, Page::Overview).unwrap();
            let definition = crate::artillery_ui::controlled_guns(&sim, unit).unwrap();
            assert_eq!(sheet.fire_policy, Some(Automatic));
            assert!(
                sheet
                    .brief
                    .contains(&format!("{} m", definition.range_metres))
            );
            assert!(sheet.brief.contains("Guns 12/12"));
            assert!(sheet.rows.len() <= ROWS);
            for label in [
                "Supporting",
                "Personnel",
                "Batteries",
                "Ammunition",
                "Readiness",
            ] {
                assert!(sheet.rows.iter().any(|(key, _)| *key == label));
            }
        }
        let hidden = Sheet::unit(&sim, UnitId::new(enemy), Page::Overview).unwrap();
        assert!(hidden.brief.is_empty() && hidden.rows.is_empty() && hidden.fire_policy.is_none());
        let mut app = dossier_app(sim, FormationId::new(110));
        app.world_mut().resource_mut::<FormationSelection>().clear();
        app.world_mut()
            .resource_mut::<InspectorState>()
            .focus_unit();
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::UnitSelection);
        app.world_mut()
            .resource_mut::<MapSelection>()
            .select_unit(id, side, false);
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &initial
        );
        for policy in [Preparation, Defensive, Priority, HoldFire, Automatic] {
            let button =
                crate::operational_ui::fire_policy_button(app.world_mut(), policy).unwrap();
            assert!(crate::operational_ui::control_help(&app.world().entity(button)).is_some());
            *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
            app.update();
            app.update();
            let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
            assert_eq!(
                commands,
                [GameCommand::SetFireSupportPolicy {
                    unit_id: id,
                    policy
                }]
            );
            let result = app
                .world_mut()
                .resource_mut::<SimulationResource>()
                .apply_player_command(commands.first().unwrap())
                .unwrap();
            assert_eq!(
                result,
                CommandResult::FireSupportPolicySet {
                    unit_id: id,
                    policy
                }
            );
            *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::None;
            app.update();
            let sim = app.world().resource::<SimulationResource>();
            let sheet = Sheet::unit(sim, id, Page::Overview).unwrap();
            assert_eq!(sheet.fire_policy, Some(policy));
            if policy == HoldFire {
                assert!(sheet.rows.iter().any(|(label, _)| *label == "Unavailable"));
            }
        }
        let stale = fire_policy_button(app.world_mut(), HoldFire).unwrap();
        app.world_mut()
            .resource_mut::<MapSelection>()
            .select_unit(UnitId::new(other), side, false);
        *app.world_mut().get_mut::<Interaction>(stale).unwrap() = Interaction::Pressed;
        app.update();
        assert!(app.world().resource::<CommandQueue>().is_empty());
        app.world_mut()
            .resource_mut::<MapSelection>()
            .select_unit(id, side, true);
        app.update();
        assert!(fire_policy_button(app.world_mut(), Priority).is_none());
    }
}

#[test]
fn parent_shortcut_changes_only_the_current_selection_and_ignores_stale_clicks() {
    use crate::personnel_ui::CommandShortcut;
    let (sim, army, _) = army_orders();
    let child = FormationId::new(110);
    let parent = sim
        .state()
        .oob()
        .effective_parent(child, sim.clock().elapsed())
        .unwrap()
        .id();
    assert_ne!(parent, army);
    let before = sim.state().clone();
    let mut app = dossier_app(sim, child);
    app.init_resource::<crate::personnel_ui::PersonnelUi>();
    let button = app
        .world_mut()
        .query::<(Entity, &OperationLinkButton)>()
        .iter(app.world())
        .find_map(|(entity, b)| {
            matches!(b.0,Some(OperationLink::Command(CommandShortcut::Parent(id))) if id==parent)
                .then_some(entity)
        })
        .unwrap();
    assert!(app.world().get::<UiButtonEnabled>(button).unwrap().0);
    *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
    app.update();
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(parent)
    );
    CommandShortcut::Parent(army).open(app.world_mut(), child);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(parent)
    );
    assert!(app.world().resource::<SimulationResource>().state() == &before);
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn force_report_navigation_preserves_state_and_posture_does_not_grant_authority() {
    let (mut sim, army, _) = army_orders();
    sim.advance_one_tick();
    let before = sim.state().clone();
    let work = sim.state().strength_work();
    let mut app = dossier_app(sim, army);
    open_strength_report(app.world_mut(), army);
    app.update();
    let press_label = |app: &mut App, label: &str| {
        let button = app
            .world_mut()
            .query::<(&Text, &ChildOf)>()
            .iter(app.world())
            .find_map(|(text, parent)| {
                let button = parent.parent();
                (text.as_str() == label
                    && app
                        .world()
                        .get::<UiButtonEnabled>(button)
                        .is_some_and(|enabled| enabled.0))
                .then_some(button)
            })
            .unwrap();
        *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
        app.update();
        *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::None;
        app.update();
    };
    press_label(&mut app, "Set force posture");
    press_label(&mut app, "Back to force assessment");
    let state = app.world().resource::<SimulationResource>().state();
    assert_eq!(state, &before);
    assert_eq!(state.strength_work(), work);
    assert!(app.world().resource::<CommandQueue>().is_empty());

    press_label(&mut app, "Set force posture");
    press_label(&mut app, "Defensive");
    let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
    assert_eq!(
        commands,
        [GameCommand::SetForcePosture {
            issuing_faction: FactionId::SideA,
            formation: army,
            posture: ech_sim::ForcePosture::Defensive,
        }]
    );
    let mut sim = app.world_mut().resource_mut::<SimulationResource>();
    let result = sim.apply_player_command(&commands[0]);
    assert_eq!(
        result.unwrap(),
        CommandResult::Intelligence(IntelligenceResult::Configured)
    );
    assert_eq!(
        sim.state().commander_policy(army),
        before.commander_policy(army)
    );
    assert!(sim.state().force_posture_configured(army));
    sim.set_player_faction(FactionId::SideB);
    assert!(!sim.permits_command(&commands[0]));
}

#[test]
fn selection_tabs_are_retained_and_primary_action_begins_the_existing_front_tool_only() {
    let sim = SimulationResource::provisional();
    let before = sim.state().clone();
    let owner = FormationId::new(110);
    let mut app = dossier_app(sim, owner);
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

fn control_entity(app: &mut App, control: C) -> Entity {
    app.world_mut()
        .query::<(Entity, &C)>()
        .iter(app.world())
        .find_map(|(entity, c)| (*c == control).then_some(entity))
        .unwrap()
}

fn press(app: &mut App, control: C) {
    let id = control_entity(app, control);
    assert!(
        app.world().get::<UiButtonEnabled>(id).unwrap().0,
        "{control:?}"
    );
    *app.world_mut().get_mut::<Interaction>(id).unwrap() = Interaction::Pressed;
    app.update();
    app.update();
    *app.world_mut().get_mut::<Interaction>(id).unwrap() = Interaction::None;
    app.update();
}

fn set_policy(app: &mut App, formation: FormationId, control: C, expected: CommanderPolicy) {
    press(app, control);
    let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
    assert_eq!(
        commands,
        [GameCommand::SetCommanderPolicy {
            issuing_faction: FactionId::SideA,
            formation,
            policy: expected,
        }]
    );
    let result = app
        .world_mut()
        .resource_mut::<SimulationResource>()
        .apply_player_command(commands.first().unwrap())
        .unwrap();
    assert_eq!(
        result,
        CommandResult::Intelligence(IntelligenceResult::Configured)
    );
    app.update();
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .commander_policy(formation),
        expected
    );
}

#[test]
fn intelligence_controls_preserve_permissions_and_observation_is_passive() {
    let owner = FormationId::new(110);
    let sim = demo();
    let before = sim.state().clone();
    let mut app = dossier_app(sim, owner);
    press(&mut app, C::Open);
    press(&mut app, C::Staff);
    press(&mut app, C::Permissions);
    assert_eq!(
        app.world().resource::<InspectorState>().dossier.page,
        Page::Intelligence
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    let mut policy = CommanderPolicy::assisted();
    set_policy(&mut app, owner, C::Mode(policy.mode), policy);
    policy.permissions.manage_operations = true;
    set_policy(&mut app, owner, C::Manage, policy);
    policy.permissions.suspend = true;
    set_policy(&mut app, owner, C::Suspend, policy);
    policy.mode = CommanderMode::Delegated;
    set_policy(&mut app, owner, C::Mode(policy.mode), policy);
    let reviewed = {
        let mut sim = app.world_mut().resource_mut::<SimulationResource>();
        for _ in 0..128 {
            sim.advance_one_tick();
            if sim.state().commander_decision(owner).is_some() {
                break;
            }
        }
        assert!(sim.state().commander_decision(owner).is_some());
        sim.state().clone()
    };
    app.update();
    let diagnostics = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .intelligence_diagnostics();
    for _ in 0..8 {
        press(&mut app, C::Staff);
    }
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .intelligence_diagnostics(),
        diagnostics
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &reviewed
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
    policy.mode = CommanderMode::Manual;
    set_policy(&mut app, owner, C::Mode(policy.mode), policy);
}

#[test]
fn intelligence_cannot_target_a_new_actor_or_multiple_selected_formations() {
    let owner = FormationId::new(110);
    let mut app = dossier_app(demo(), owner);
    press(&mut app, C::Open);
    let tab = control_entity(&mut app, C::Open);
    let mode = control_entity(&mut app, C::Mode(CommanderMode::Assisted));
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .set_player_faction(FactionId::SideB);
    press(&mut app, C::Mode(CommanderMode::Assisted));
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert!(!app.world().get::<UiButtonEnabled>(tab).unwrap().0);
    assert!(!app.world().get::<UiButtonEnabled>(mode).unwrap().0);
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .set_player_faction(FactionId::SideA);
    app.update();
    press(&mut app, C::Open);
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .replace_commands(&[owner, FormationId::new(130)], Some(owner));
    press(&mut app, C::Mode(CommanderMode::Assisted));
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert!(!app.world().get::<UiButtonEnabled>(tab).unwrap().0);
    assert!(!app.world().get::<UiButtonEnabled>(mode).unwrap().0);
}

#[test]
#[ignore = "plays the real Milan opening on installed Northern Italy V3 terrain"]
fn mission_review_submits_only_the_confirmed_contact_and_command() {
    let (mut sim, _) =
        crate::session::load_scenario(crate::session::Scenario::ItalyFreePlay).unwrap();
    let player = FactionId::SideA;
    sim.set_player_faction(player);
    let review =
        crate::scenario_catalogue::reviews::Review::from_launch("milan", player, false).unwrap();
    sim.prepare_frontage_review(review).unwrap();
    let game = sim.state();
    let army = game
        .oob()
        .formations()
        .find(|record| record.faction() == player && record.kind() == ech_sim::FormationKind::Army)
        .unwrap()
        .id();
    let before = game.clone();
    let work = game.work_diagnostics();
    let mut app = dossier_app(sim, army);
    let tab = app
        .world_mut()
        .query::<(Entity, &Page)>()
        .iter(app.world())
        .find_map(|(entity, page)| (*page == Page::Operations).then_some(entity))
        .unwrap();
    app.world_mut().entity_mut(tab).insert(Interaction::Pressed);
    app.update();
    let mission = app
        .world_mut()
        .query::<(Entity, &Element, &UiButtonEnabled)>()
        .iter(app.world())
        .find_map(|(entity, field, enabled)| {
            (matches!(field, Element::ReviewMission(_)) && enabled.0).then_some(entity)
        })
        .unwrap();
    app.world_mut()
        .entity_mut(mission)
        .insert(Interaction::Pressed);
    app.update();
    for _ in 0..12 {
        let command = |world: &mut World, label: &str| {
            world
                .query::<(&Text, &ChildOf)>()
                .iter(world)
                .find_map(|(text, parent)| {
                    let entity = parent.parent();
                    (text.as_str() == label
                        && world
                            .get::<UiButtonEnabled>(entity)
                            .is_some_and(|enabled| enabled.0))
                    .then_some(entity)
                })
        };
        if let Some(confirm) = command(app.world_mut(), "Confirm mission") {
            let sim = app.world().resource::<SimulationResource>();
            assert_eq!(sim.state(), &before);
            assert_eq!(sim.state().work_diagnostics(), work);
            assert!(app.world().resource::<CommandQueue>().is_empty());
            app.world_mut()
                .entity_mut(confirm)
                .insert(Interaction::Pressed);
            app.update();
            let queued = app.world_mut().resource_mut::<CommandQueue>().drain();
            let [
                order @ GameCommand::AssignFrontageMission {
                    issuing_faction,
                    preview,
                },
            ] = queued.as_slice()
            else {
                panic!("expected one admitted mission request, got {queued:?}");
            };
            assert_eq!(*issuing_faction, player);
            assert_eq!(preview.request.kind, ech_sim::FrontageMissionKind::Contain);
            let mut sim = app.world_mut().resource_mut::<SimulationResource>();
            let result = sim.apply_player_command(order).unwrap();
            let CommandResult::FrontageMission(ech_sim::FrontageMissionResult::Assigned(id)) =
                result
            else {
                panic!("{result:?}");
            };
            let mission = sim.state().frontage_mission(id).unwrap();
            assert_eq!(mission.request, preview.request);
            assert_eq!(mission.participants, preview.participants);
            return;
        }
        let next = command(app.world_mut(), "Next command").expect("eligible independent command");
        app.world_mut()
            .entity_mut(next)
            .insert(Interaction::Pressed);
        app.update();
        app.world_mut().entity_mut(next).insert(Interaction::None);
        app.update();
    }
    panic!("no eligible mission owner found");
}
