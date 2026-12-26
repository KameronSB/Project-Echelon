//! Browser interaction tests use retained Bevy widgets, not OS pointer gestures.
use super::*;
use ech_sim::{CommandResult, FactionId, FormationId, GameCommand, UnitId};

fn fixture(scenario: Scenario, simulation: SimulationResource) -> App {
    let mut app = App::new();
    app.insert_resource(Session {
        phase: Phase::Playing,
        error: None,
        dirty: true,
        direct: false,
        active: Some(scenario),
    })
    .insert_resource(simulation)
    .init_resource::<Resets>()
    .init_resource::<ImportedTerrain>()
    .init_resource::<crate::ui_theme::UiInputCapture>()
    .init_resource::<OperationalUiTheme>()
    .init_resource::<ScenarioCatalogue>()
    .init_resource::<ScenarioBrowser>()
    .init_resource::<crate::overview::Overview>()
    .init_resource::<crate::camera::OperationalCameraSettings>()
    .add_message::<bevy::input::keyboard::KeyboardInput>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .insert_resource(crate::oob_panel::BrowserFont(Handle::default()))
    .init_schedule(SessionSetup);
    app.init_session_resource::<crate::clock::ClockControl>()
        .init_session_resource::<crate::selection::MapSelection>()
        .init_session_resource::<crate::operational_ui::FormationSelection>()
        .init_session_resource::<crate::simulation::CommandQueue>();
    rebuild_ui(app.world_mut());
    app
}

fn actions(app: &mut App) -> Vec<Action> {
    app.world_mut()
        .query::<&Action>()
        .iter(app.world())
        .copied()
        .collect()
}

fn has_text(app: &mut App, needle: &str) -> bool {
    app.world_mut()
        .query::<&Text>()
        .iter(app.world())
        .any(|text| text.0.contains(needle))
}

fn click(app: &mut App, action: Action) {
    let entity = app
        .world_mut()
        .query::<(Entity, &Action)>()
        .iter(app.world())
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("rendered browser action exists");
    app.world_mut()
        .entity_mut(entity)
        .insert(Interaction::Pressed);
    interact(app.world_mut());
    if let Ok(mut entity) = app.world_mut().get_entity_mut(entity) {
        entity.insert(Interaction::None);
    }
    rebuild_ui(app.world_mut());
}

#[test]
fn legacy_objective_encounter_shows_briefing_and_observes_only_authoritative_time() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/northern_italy");
    let (sim, _) = load_scenario_from(Scenario::ItalyEncounter, &directory).unwrap();
    let mut app = fixture(Scenario::ItalyEncounter, sim);
    app.init_resource::<crate::hud::HudLayout>();
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    crate::hud::refresh_layout(app.world_mut());
    assert!(
        app.world()
            .resource::<crate::hud::HudLayout>()
            .visible(crate::hud::HudPanel::Encounter)
    );
    let briefing = hud_objective_status(app.world());
    assert!(briefing.starts_with("MISSION BRIEFING | PAUSED"));
    assert!(briefing.contains("Enemy hold  0h 00m / 4h 00m"));
    assert!(briefing.contains("Time remaining  96h 00m"));
    assert!(briefing.contains("Deadline  5 January 1935 - 00:00"));

    crate::clock::apply_clock_button(
        &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
        crate::clock::ClockButtonAction::PauseToggle,
    );
    let running = hud_objective_status(app.world());
    assert!(running.starts_with("MISSION | RUNNING"));
    assert!(running.contains("Time remaining  96h 00m"));
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .advance_one_tick();
    crate::clock::apply_clock_button(
        &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
        crate::clock::ClockButtonAction::PauseToggle,
    );
    let paused = hud_objective_status(app.world());
    assert!(paused.starts_with("MISSION | PAUSED"));
    assert!(paused.contains("Time remaining  95h 45m"));
    assert_eq!(hud_objective_status(app.world()), paused);
    let sim = app.world().resource::<SimulationResource>().state();
    let restored = ech_sim::FrozenSimulation::capture(sim)
        .unwrap()
        .restore(sim.map().clone())
        .unwrap();
    assert_eq!(named_playable_status(&restored, None, true), paused);
}

#[test]
fn sandbox_control_switch_clears_local_intent_preserves_state_and_scopes_commands() {
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    app.insert_resource(crate::toolbar::ActiveMapTool::Move);
    app.world_mut()
        .resource_mut::<crate::selection::MapSelection>()
        .select_unit(UnitId::new(1001), FactionId::SideA, false);
    app.world_mut()
        .resource_mut::<crate::operational_ui::FormationSelection>()
        .select(FormationId::new(110));
    app.world_mut()
        .resource_mut::<crate::simulation::CommandQueue>()
        .push(GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(1001),
        });
    let before = app.world().resource::<SimulationResource>().state().clone();
    switch_controlled_faction(app.world_mut(), FactionId::SideB);
    assert_eq!(
        *app.world().resource::<crate::toolbar::ActiveMapTool>(),
        crate::toolbar::ActiveMapTool::None
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .player_faction(),
        Some(FactionId::SideB)
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert!(
        app.world()
            .resource::<crate::selection::MapSelection>()
            .units()
            .is_empty()
    );
    assert!(
        app.world()
            .resource::<crate::operational_ui::FormationSelection>()
            .is_empty()
    );
    assert!(
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_player_command(&GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(1001)
            })
            .is_err()
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn personnel_sandbox_is_a_new_checked_in_v2_catalogue_identity() {
    assert_eq!(
        crate::scenario_catalogue::from_alias("personnel-command"),
        Some(Scenario::PersonnelCommand)
    );
    assert_eq!(
        scenario_from_slug("italy-personnel-command-v1").unwrap(),
        Scenario::PersonnelCommand
    );
    assert!(!Scenario::PersonnelCommand.is_v3());
    let directory = asset_directory(Scenario::PersonnelCommand)
        .unwrap()
        .unwrap();
    assert!(directory.ends_with("assets/scenarios/northern_italy"));
    let (simulation, terrain) = load_scenario_from(Scenario::PersonnelCommand, &directory).unwrap();
    assert!(terrain.is_some());
    assert_eq!(simulation.player_faction(), Some(FactionId::SideA));
    assert!(
        simulation
            .state()
            .personnel_pools(FactionId::SideA)
            .is_some()
    );
    assert!(simulation.state().supply_config().is_some());
}

#[test]
fn scenario_browser_back_and_replacement_cancel_preserve_selection_progress_and_pause_policy() {
    for running in [false, true] {
        let mut app = fixture(Scenario::Original, SimulationResource::provisional());
        for _ in 0..9 {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .select_unit(UnitId::new(1190), FactionId::SideA, true);
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(FormationId::new(112));
        if running {
            crate::clock::apply_clock_button(
                &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
                crate::clock::ClockButtonAction::PauseToggle,
            );
        }
        let state = app.world().resource::<SimulationResource>().state().clone();
        let units = app
            .world()
            .resource::<crate::selection::MapSelection>()
            .units()
            .clone();
        let formation = app
            .world()
            .resource::<crate::operational_ui::FormationSelection>()
            .selected();
        let route_work = state.work_diagnostics();
        click(&mut app, Action::Scenarios);
        assert_eq!(app.world().resource::<Session>().phase, Phase::Browsing);
        click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
        click(&mut app, Action::SelectScenario(Scenario::Original));
        click(&mut app, Action::Start(Scenario::Original));
        assert_eq!(
            app.world().resource::<Session>().phase,
            Phase::Replace(Scenario::Original)
        );
        click(&mut app, Action::Cancel);
        click(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            route_work
        );
        assert_eq!(
            app.world()
                .resource::<crate::selection::MapSelection>()
                .units(),
            &units
        );
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            formation
        );
        assert_eq!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused(),
            !running
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
    }
}

#[test]
fn scenario_browser_group_visibility_and_start_admission_use_cached_metadata() {
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    click(&mut app, Action::Scenarios);
    let shown = actions(&mut app);
    let primary: Vec<_> = shown
        .iter()
        .filter_map(|action| match action {
            Action::SelectScenario(choice) => Some(*choice),
            _ => None,
        })
        .collect();
    assert_eq!(primary.len(), 2);
    assert!(primary.contains(&Scenario::ItalyFreePlay));
    assert!(primary.contains(&Scenario::ItalyV3Logistics));
    assert!(shown.contains(&Action::Start(Scenario::ItalyFreePlay)));
    assert!(shown.contains(&Action::ChooseFaction(FactionId::SideB)));
    assert!(shown.contains(&Action::ChooseOpponent(true)));
    assert!(shown.contains(&Action::ChooseOpponent(false)));
    assert!(!shown.contains(&Action::Load));
    assert!(has_text(&mut app, "Recommended"));
    assert!(has_text(&mut app, "Manual sandbox  ·  Selected"));
    click(&mut app, Action::ChooseOpponent(true));
    assert!(has_text(&mut app, "Human vs AI  ·  Selected"));
    assert!(has_text(&mut app, "Balanced  ·  Selected"));
    click(
        &mut app,
        Action::ChooseOpponentPosture(ech_sim::ForcePosture::Defensive),
    );
    assert!(has_text(&mut app, "Defensive  ·  Selected"));
    assert!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .opponent()
            .is_none()
    );
    click(&mut app, Action::ChooseOpponent(false));
    assert!(!app.world().resource::<ScenarioBrowser>().computer_opponent);
    assert!(!has_text(&mut app, "Defensive  ·  Selected"));
    assert!(!has_text(&mut app, Scenario::ItalyFreePlay.slug()));
    click(&mut app, Action::ToggleDetails);
    assert!(has_text(&mut app, Scenario::ItalyFreePlay.slug()));
    click(&mut app, Action::ChooseFaction(FactionId::SideB));
    assert!(has_text(&mut app, "Play as Country B  ·  Selected"));
    click(&mut app, Action::SelectScenario(Scenario::ItalyV3Logistics));
    assert!(!actions(&mut app).contains(&Action::ChooseFaction(FactionId::SideB)));
    assert!(!actions(&mut app).contains(&Action::ChooseOpponent(true)));
    click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
    let legacy = actions(&mut app);
    assert!(!legacy.contains(&Action::ChooseOpponent(true)));
    for entry in crate::scenario_catalogue::SCENARIOS {
        assert_eq!(
            legacy.contains(&Action::SelectScenario(entry.scenario)),
            entry.group == ScenarioGroup::DeveloperLegacy
        );
    }
    click(&mut app, Action::Group(ScenarioGroup::NorthernItaly));
    let browser = app.world().resource::<ScenarioBrowser>();
    assert_eq!(browser.selected, Some(Scenario::ItalyFreePlay));
    assert_eq!(browser.controlled_faction, FactionId::SideB);
    assert!(!browser.show_details);
    // Simulate a cached missing package; disabled Start and production admission
    // both fail without touching the currently installed scenario.
    app.world_mut()
        .resource_mut::<ScenarioCatalogue>()
        .0
        .iter_mut()
        .find(|entry| entry.definition.scenario == Scenario::ItalyFreePlay)
        .unwrap()
        .availability = Err("Required asset is missing: candidate-rivers.json".into());
    rebuild_ui(app.world_mut());
    let before = app.world().resource::<SimulationResource>().state().clone();
    click(&mut app, Action::Start(Scenario::ItalyFreePlay));
    assert_eq!(app.world().resource::<Session>().phase, Phase::Browsing);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0.contains("candidate-rivers.json"))
    );
}

#[test]
fn review_browser_uses_cli_starts_and_checks_free_play_before_replacement() {
    use crate::scenario_catalogue::reviews::{Category, REVIEWS};
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    let before = app.world().resource::<SimulationResource>().state().clone();
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
    click(&mut app, Action::Group(ScenarioGroup::Review));
    let opening = Review::from_launch("milan", FactionId::SideA, false).unwrap();
    assert_eq!(REVIEWS.len(), 154);
    let doctrine = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::Doctrine)
        .collect::<Vec<_>>();
    assert_eq!(doctrine.len(), 12);
    assert_eq!(
        doctrine
            .iter()
            .filter(|r| r.human() == FactionId::SideB)
            .count(),
        2
    );
    assert!(
        doctrine
            .into_iter()
            .all(|r| !r.against_ai() && guided::supports(r))
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Doctrine)));
    let ux: Vec<_> = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::ProductionUx)
        .collect();
    assert_eq!(ux.len(), 12);
    assert_eq!(
        ux.iter().filter(|r| r.human() == FactionId::SideB).count(),
        1
    );
    assert!(
        ux.into_iter()
            .all(|r| !r.against_ai() && guided::supports(r))
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::ProductionUx)));
    let industry: Vec<_> = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::Industry)
        .collect();
    assert_eq!(industry.len(), 10);
    assert!(
        industry
            .into_iter()
            .all(|r| !r.against_ai() && guided::supports(r))
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Industry)));
    let designs = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::Designer)
        .collect::<Vec<_>>();
    assert_eq!(designs.len(), 10);
    assert!(
        designs
            .into_iter()
            .all(|r| !r.against_ai() && guided::supports(r))
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Designer)));
    let support = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::Support)
        .collect::<Vec<_>>();
    assert_eq!(support.len(), 9);
    assert!(
        support
            .into_iter()
            .all(|r| !r.against_ai() && guided::supports(r))
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Support)));
    let fire = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::Fire)
        .collect::<Vec<_>>();
    assert_eq!(fire.len(), 10);
    assert_eq!(fire.iter().filter(|r| r.against_ai()).count(), 1);
    assert!(fire.into_iter().all(guided::supports));
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Fire)));
    let roles = REVIEWS
        .iter()
        .copied()
        .filter(|r| r.guide().category == Category::Roles)
        .collect::<Vec<_>>();
    assert_eq!(roles.len(), 8);
    assert!(roles.iter().copied().all(guided::supports));
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Roles)));
    let transport = REVIEWS
        .iter()
        .filter(|r| r.guide().category == Category::Redeployment)
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(transport.len(), 8);
    assert!(transport.iter().copied().all(guided::supports));
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Redeployment)));
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Tactical12)));
    assert_eq!(
        REVIEWS
            .iter()
            .filter(|r| r.guide().category == Category::Tactical12)
            .count(),
        8
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Tactical11)));
    assert_eq!(
        REVIEWS
            .iter()
            .filter(|review| review.guide().category == Category::Tactical11)
            .count(),
        5
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::Tactical)));
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::CommandUx)));
    assert!(!actions(&mut app).contains(&Action::SelectReview(opening)));
    for category in Category::ALL {
        if !app
            .world()
            .resource::<ScenarioBrowser>()
            .reviews
            .expanded(category)
        {
            click(&mut app, Action::ReviewCategory(category));
        }
    }
    for key in [
        "v12-vacant",
        "v12-defended",
        "v12-piacenza",
        "v12-broad",
        "v12-penetrate",
        "v12-review",
        "v12-loan",
        "v12-transfer",
        "tactical-live",
        "tactical-border",
        "tactical-group",
        "tactical-piacenza",
        "tactical-advance",
        "march",
        "march-terrain",
        "march-full",
        "march-duty",
        "march-split",
        "march-partial",
        "march-override",
        "march-transfer",
        "march-load",
        "march-two",
        "march-hq",
        "milan",
        "continued",
        "stalled",
        "relief",
        "reduction",
        "rejoin",
        "merged",
        "approach",
        "breakthrough",
        "weak",
        "local",
        "reinforce",
        "advantage",
        "contact",
        "reserve",
    ] {
        assert!(Review::from_launch(key, FactionId::SideA, false).is_ok());
    }
    for key in ["coordination", "choice", "counter", "recapture"] {
        assert!(
            Review::from_launch(key, FactionId::SideA, true)
                .unwrap()
                .legacy_opponent()
        );
    }
    assert!(
        Review::from_launch("coordination", FactionId::SideB, true)
            .unwrap()
            .legacy_opponent()
    );
    for &review in REVIEWS {
        assert_eq!(
            Review::from_launch(review.key, review.human(), review.against_ai()),
            Ok(review)
        );
        assert!(Review::from_launch(review.key, review.human(), !review.against_ai()).is_err());
        assert!(
            app.world_mut()
                .query::<&Action>()
                .iter(app.world())
                .any(|a| *a == Action::SelectReview(review))
        );
    }
    let set_available = |app: &mut App, availability| {
        app.world_mut()
            .resource_mut::<ScenarioCatalogue>()
            .0
            .iter_mut()
            .find(|e| e.definition.scenario == Scenario::ItalyFreePlay)
            .unwrap()
            .availability = availability;
        rebuild_ui(app.world_mut());
    };
    set_available(&mut app, Err("missing V3".into()));
    click(&mut app, Action::SelectReview(opening));
    assert!(has_text(&mut app, "Key milan"));
    click(&mut app, Action::Review(opening));
    assert_eq!(app.world().resource::<Session>().phase, Phase::Browsing);
    set_available(&mut app, Ok(()));
    click(&mut app, Action::Review(opening));
    assert_eq!(
        app.world().resource::<Session>().phase,
        Phase::Replace(Scenario::ItalyFreePlay)
    );
    click(&mut app, Action::Cancel);
    assert!(app.world().resource::<ScenarioBrowser>().review.is_none());
    click(&mut app, Action::Group(ScenarioGroup::NorthernItaly));
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
#[ignore = "plays every review on the installed Northern Italy V3 package"]
fn gameplay_review_pauses_every_opening_and_does_not_leak_into_free_play() {
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    app.init_session_resource::<crate::hud::HudLayout>()
        .init_session_resource::<crate::toolbar::ToolbarState>()
        .init_session_resource::<crate::operational_ui::InspectorState>()
        .init_session_resource::<crate::frontline::FrontLineToolState>()
        .init_session_resource::<crate::combat::CombatVisibilityPolicy>()
        .init_session_resource::<crate::relocation::RelocationUi>()
        .init_session_resource::<crate::camera::CameraFocusRequest>();
    for &review in crate::scenario_catalogue::reviews::REVIEWS {
        click(&mut app, Action::Scenarios);
        click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
        click(&mut app, Action::Group(ScenarioGroup::Review));
        let category = review.guide().category;
        if !app
            .world()
            .resource::<ScenarioBrowser>()
            .reviews
            .expanded(category)
        {
            click(&mut app, Action::ReviewCategory(category));
        }
        click(&mut app, Action::SelectReview(review));
        click(&mut app, Action::Review(review));
        click(&mut app, Action::Discard);
        for _ in 0..3 {
            transition(app.world_mut());
        }
        let world = app.world();
        assert_eq!(active_scenario(world), Some(Scenario::ItalyFreePlay));
        assert_eq!(world.resource::<ActiveReview>().0, Some(review));
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        let sim = world.resource::<SimulationResource>();
        assert_eq!(
            sim.clock().elapsed().value(),
            review.tick,
            "{}",
            review.title
        );
        assert_eq!(sim.player_faction(), Some(review.human()));
        assert_eq!(
            sim.state().opponent().map(|o| o.faction),
            review.against_ai().then(|| review.human().opposite())
        );
        assert!(
            world
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        sim.state().validate_combat_indexes().unwrap();
        if matches!(
            review.opening,
            crate::scenario_catalogue::reviews::Opening::Strength(_)
        ) {
            let owner = world
                .resource::<crate::operational_ui::FormationSelection>()
                .selected()
                .unwrap();
            let report = sim.state().strength_report(owner).unwrap();
            assert_eq!(report.formation, owner);
            assert!(!report.is_stale_at(review.tick));
        }
        if let crate::scenario_catalogue::reviews::Opening::March(march) = review.opening {
            use ech_sim::MarchReview as Opening;
            if march == Opening::PhysicalHeadquarters {
                assert!(
                    world
                        .resource::<crate::operational_ui::FormationSelection>()
                        .is_empty()
                );
                let selected = world
                    .resource::<crate::selection::MapSelection>()
                    .single_selected_unit()
                    .unwrap();
                assert_eq!(
                    crate::selection::formation_for_hq(sim, selected),
                    Some(FormationId::new(110))
                );
                continue;
            }
            let owner = world
                .resource::<crate::operational_ui::FormationSelection>()
                .selected()
                .expect("selected command");
            if march != ech_sim::MarchReview::Headquarters {
                let expected = match march {
                    Opening::DirectBrigade | Opening::TacticalBrigade => 115,
                    Opening::DirectRegiment
                    | Opening::TacticalRegiment
                    | Opening::TacticalAdvance => 112,
                    Opening::V12Vacant => 112,
                    Opening::V12Piacenza | Opening::V12Review => 140,
                    Opening::V12Loan => 130,
                    Opening::OrganicRegiment => 111,
                    Opening::ArmyAllocation | Opening::ChangeCorps | Opening::JoinSector => 140,
                    Opening::ArmyMarch | Opening::IdleArmy | Opening::TacticalGroup => {
                        assert_eq!(
                            sim.state().oob().formation(owner).unwrap().kind(),
                            ech_sim::FormationKind::Army
                        );
                        owner.value()
                    }
                    Opening::SecondDivision => 130,
                    Opening::HoldFront
                    | Opening::ActiveCorps
                    | Opening::TacticalBorder
                    | Opening::TacticalPiacenza => {
                        assert_eq!(
                            sim.state().oob().formation(owner).unwrap().kind(),
                            ech_sim::FormationKind::ArmyCorps
                        );
                        owner.value()
                    }
                    _ => 110,
                };
                assert_eq!(owner, FormationId::new(expected));
                match march {
                    Opening::V12Piacenza | Opening::V12Review => {
                        let state = sim.state();
                        let parent = state
                            .oob()
                            .effective_parent(owner, sim.clock().elapsed())
                            .unwrap();
                        let army = state
                            .oob()
                            .effective_parent(parent.id(), sim.clock().elapsed())
                            .unwrap();
                        assert_eq!(parent.kind(), ech_sim::FormationKind::ArmyCorps);
                        assert_eq!(army.kind(), ech_sim::FormationKind::Army);
                        assert_eq!(
                            state
                                .effective_operational_manoeuvre_battalion_ids(owner)
                                .len(),
                            9
                        );
                        assert!(state.front_line_order_for_formation(parent.id()).is_some());
                        assert!(state.front_line_order_for_formation(army.id()).is_some());
                        assert!(state.frontline_objectives().next().is_none());
                        assert_eq!(
                            crate::command_cards::operation_status(state, owner),
                            "On Corps front"
                        );
                    }
                    Opening::V12Loan => {
                        let state = sim.state();
                        let cell = ech_core::MicroHexCoord::new(-5, -1);
                        for id in [110, 115] {
                            let hq = state
                                .oob()
                                .formation(FormationId::new(id))
                                .unwrap()
                                .hq_unit()
                                .unwrap();
                            assert!(state.occupants_at(cell).contains(&hq));
                        }
                    }
                    Opening::V12Transfer => {
                        let state = sim.state();
                        assert_eq!(
                            state.formation_relocation(owner).unwrap().status,
                            ech_sim::RelocationStatus::Moving
                        );
                        assert_eq!(
                            state
                                .oob()
                                .effective_parent(owner, sim.clock().elapsed())
                                .unwrap()
                                .kind(),
                            ech_sim::FormationKind::ArmyCorps
                        );
                    }
                    Opening::TacticalLive => {
                        for id in [110, 130].map(FormationId::new) {
                            let order = sim
                                .state()
                                .formation_relocation(id)
                                .expect("existing march");
                            assert_eq!(order.status, ech_sim::RelocationStatus::Moving);
                            assert!(
                                sim.state()
                                    .oob()
                                    .effective_parent(id, sim.clock().elapsed())
                                    .is_none()
                            );
                            assert!(order.participants.iter().any(|participant| {
                                sim.state().relocation_owner(participant.unit_id) == Some(order.id)
                            }));
                        }
                    }
                    Opening::TacticalGroup => {
                        let armies = sim
                            .state()
                            .oob()
                            .formations()
                            .filter(|record| {
                                record.kind() == ech_sim::FormationKind::Army
                                    && record.faction() == FactionId::SideA
                            })
                            .collect::<Vec<_>>();
                        assert_eq!(armies.len(), 2);
                        assert!(armies.iter().all(|record| {
                            sim.state()
                                .oob()
                                .effective_parent(record.id(), sim.clock().elapsed())
                                .is_none()
                        }));
                    }
                    Opening::TacticalBorder => assert_eq!(sim.state().front_line_orders().len(), 0),
                    Opening::TacticalPiacenza => {
                        let line = sim.state().front_line_order_for_formation(owner).unwrap();
                        assert_eq!(line.reference_edges().len(), 8);
                        assert!(sim.state().defensive_operation(line.id()).is_some());
                    }
                    Opening::TacticalAdvance => {
                        assert!(sim.state().front_line_order_for_formation(owner).is_none());
                        assert_ne!(
                            sim.state().control_at(ech_core::MicroHexCoord::new(3, 5)),
                            Some(ech_sim::TerritorialControl::Controlled(FactionId::SideA))
                        );
                    }
                    _ => {}
                }
                if march == Opening::PendingHandoff {
                    assert!(matches!(
                        sim.state().handoff_for(owner).unwrap().status,
                        ech_sim::HandoffStatus::Waiting(_)
                    ));
                }
                let drafting = world.resource::<crate::relocation::RelocationUi>().drafting;
                if matches!(
                    march,
                    Opening::HoldFront
                        | Opening::ActiveTransfer
                        | Opening::HeldTransfer
                        | Opening::IdleArmy
                        | Opening::MultiRoot
                        | Opening::TacticalLive
                        | Opening::TacticalBorder
                        | Opening::TacticalGroup
                        | Opening::TacticalPiacenza
                        | Opening::TacticalAdvance
                ) {
                    assert!(
                        !drafting,
                        "new corrective reproduction opens ready for ordinary player input"
                    );
                } else {
                    assert_eq!(drafting, march.draft().is_some());
                }
            } else {
                assert!(
                    sim.state()
                        .headquarters_positioning_diagnostic(owner)
                        .unwrap()
                        .active_destination
                        .is_some()
                );
            }
        }
        use crate::scenario_catalogue::reviews::Opening as ReviewOpening;
        let specialists = matches!(
            review.opening,
            ReviewOpening::Support(_) | ReviewOpening::Industry(_)
        );
        for id in [1081, 1082, 1083, 1085, 1086, 2081, 2082, 2083, 2085, 2086] {
            assert_eq!(
                sim.state()
                    .support_status(ech_sim::UnitId::new(id))
                    .is_some(),
                specialists,
                "{}",
                review.key
            );
        }
        let artillery = specialists || matches!(review.opening, ReviewOpening::Fire(_));
        for id in [1061, 1064, 1071, 1072, 2061, 2064, 2071, 2072] {
            assert_eq!(
                sim.state()
                    .artillery_status(ech_sim::UnitId::new(id))
                    .is_some(),
                artillery,
                "{}",
                review.key
            );
        }
        if let Some(opponent) = sim.state().opponent() {
            let expected = match review.opening {
                ReviewOpening::Fire(ech_sim::FireReview::Ai) => 4, // Balanced V3.1
                _ if review.legacy_opponent() => 2,
                _ => 3,
            };
            assert_eq!(opponent.version, expected, "{}", review.key);
        }
        let mission = sim.state().frontage_missions().next();
        if review.key == "adaptive" {
            let command = sim
                .state()
                .opponent()
                .unwrap()
                .last_command
                .as_ref()
                .unwrap();
            assert_eq!(command.tick, review.tick);
            assert_eq!(command.action, ech_sim::OpponentAction::AssignContainment);
            assert_eq!(command.admission, ech_sim::OpponentAdmission::Accepted);
            assert_eq!(
                mission.unwrap().status,
                ech_sim::FrontageMissionStatus::Active
            );
        }
        let expected = match review.key {
            "reduce" => Some(ech_sim::FrontageMissionKind::Reduce),
            "reconnect" => Some(ech_sim::FrontageMissionKind::Contain),
            "sectors" => Some(ech_sim::FrontageMissionKind::HoldSecondary),
            _ => None,
        };
        if review.key == "dual" {
            let missions = sim.state().frontage_missions().collect::<Vec<_>>();
            let [first, second] = missions.as_slice() else {
                panic!("two independent missions")
            };
            assert_eq!(first.request.source, second.request.source);
            assert_ne!(first.request.component, second.request.component);
            assert_ne!(first.request.owner, second.request.owner);
            assert!(
                first
                    .participants
                    .iter()
                    .all(|id| !second.participants.contains(id))
            );
            assert!(first.edges.iter().all(|edge| !second.edges.contains(edge)));
        } else if !review.against_ai() {
            assert_eq!(mission.map(|m| m.request.kind), expected);
        }
        if let Some(mission) = mission.filter(|_| expected.is_some()) {
            let state = sim.state();
            let source = mission.request.source;
            let topology = state.committed_frontage_topology(source).unwrap();
            assert_eq!(
                mission.edges,
                topology.component(mission.request.component).unwrap().edges
            );
            assert_eq!(mission.request.owner, ech_sim::FormationId::new(140));
            assert_eq!(mission.participants.len(), 9);
            assert_eq!(mission.status, ech_sim::FrontageMissionStatus::Active);
            let audit = state.army_frontage_audit(source).unwrap();
            assert_eq!(audit.status, ech_sim::ArmyFrontageStatus::Complete);
            if review.key == "sectors" {
                assert_eq!(audit.sectors.len(), 1);
                assert_eq!(mission.edges.len(), 12);
                assert_eq!(topology.primary_component().unwrap().edges.len(), 23);
                assert_eq!(
                    audit.sectors[0].edges,
                    topology.primary_component().unwrap().edges
                );
            } else {
                assert_eq!(audit.sectors.len(), 2);
            }
        }
        if review.key == "recover" {
            let state = sim.state();
            let army = state
                .front_line_orders()
                .find_map(|line| state.army_delegation(line.id()))
                .unwrap();
            assert!(state.offensive_recovery_recent(army.offensive.unwrap()));
            assert_eq!(
                crate::command_cards::operation_status(state, army.army),
                "Recovering"
            );
        }
        if review.key == "stalled" {
            let state = sim.state();
            let army = state
                .front_line_orders()
                .find_map(|line| state.army_delegation(line.id()))
                .unwrap();
            let plan = state.offensive_plan(army.offensive.unwrap()).unwrap();
            let progress = state.operational_progress(plan.id).unwrap();
            assert_eq!(
                crate::command_cards::operation_status(state, army.army),
                "Stalled"
            );
            assert_eq!(
                (progress.held, progress.objectives, progress.ready),
                (1, 4, 25)
            );
            assert_eq!(
                (
                    progress.moving,
                    progress.engaged,
                    progress.failed_contacts,
                    progress.capacity_blocks
                ),
                (0, 0, 1, 2)
            );
            let audit = state.army_frontage_audit(army.source).unwrap();
            assert!(audit.sectors.iter().any(|s| s.critical_gaps > 0));
            assert!(
                crate::offensive::progress_guidance(state, plan, &progress)
                    .contains("stacking space")
            );
        }
    }
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::Start(Scenario::ItalyFreePlay));
    click(&mut app, Action::Discard);
    for _ in 0..3 {
        transition(app.world_mut());
    }
    let state = app.world().resource::<SimulationResource>().state();
    assert_eq!(state.clock().elapsed(), ech_sim::SimTick::ZERO);
    assert!(state.opponent().is_none());
    assert_eq!(state.front_line_orders().len(), 0);
    assert!(state.frontage_missions().next().is_none());
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn free_play_opponent_browser_is_opt_in_and_takeover_is_an_explicit_paused_transfer() {
    use crate::clock::{ClockButtonAction, ClockControl, apply_clock_button};
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    let human = FactionId::SideB;
    let other = human.opposite();
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::ChooseFaction(human));
    click(&mut app, Action::ChooseOpponent(true));
    click(
        &mut app,
        Action::ChooseOpponentPosture(ech_sim::ForcePosture::Defensive),
    );
    click(&mut app, Action::Start(Scenario::ItalyFreePlay));
    click(&mut app, Action::Discard);
    for _ in 0..3 {
        transition(app.world_mut());
    }
    let world = app.world_mut();
    assert_eq!(active_scenario(world), Some(Scenario::ItalyFreePlay));
    assert!(world.resource::<ClockControl>().is_paused());
    let sim = world.resource::<SimulationResource>();
    assert_eq!(sim.player_faction(), Some(human));
    assert_eq!(sim.state().opponent().unwrap().faction, other);
    assert_eq!(sim.state().opponent().unwrap().version, 4);
    assert_eq!(
        sim.state().opponent_force_posture(),
        Some(ech_sim::ForcePosture::Defensive),
    );
    assert_eq!(
        hud_objective_status(world),
        crate::hud::opponent_status(sim.state())
    );
    for _ in 0..12 {
        world
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
    }
    world
        .resource_mut::<crate::simulation::CommandQueue>()
        .push(GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(2001),
        });
    let mut expected = world.resource::<SimulationResource>().state().clone();
    world.insert_resource(crate::toolbar::ActiveMapTool::Move);
    switch_controlled_faction(world, other);
    assert_eq!(
        world.resource::<SimulationResource>().player_faction(),
        Some(human)
    );
    assert!(take_over_opponent(world, human).is_err());
    apply_clock_button(
        &mut world.resource_mut::<ClockControl>(),
        ClockButtonAction::PauseToggle,
    );
    assert!(take_over_opponent(world, other).is_err());
    assert_eq!(world.resource::<SimulationResource>().state(), &expected);
    assert_eq!(
        *world.resource::<crate::toolbar::ActiveMapTool>(),
        crate::toolbar::ActiveMapTool::Move
    );
    assert!(
        !world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    apply_clock_button(
        &mut world.resource_mut::<ClockControl>(),
        ClockButtonAction::PauseToggle,
    );
    expected
        .take_over_opponent(ech_sim::CountryId::legacy(human), other)
        .unwrap();
    take_over_opponent(world, other).unwrap();
    assert_eq!(
        *world.resource::<crate::toolbar::ActiveMapTool>(),
        crate::toolbar::ActiveMapTool::None
    );
    assert!(
        world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert_eq!(
        world.resource::<SimulationResource>().player_faction(),
        Some(other)
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &expected);
    assert_eq!(
        world
            .resource::<SimulationResource>()
            .state()
            .opponent_force_posture(),
        None,
    );
    assert!(world.resource::<ClockControl>().is_paused());
    assert!(take_over_opponent(world, other).is_err());
    switch_controlled_faction(world, human);
    assert_eq!(
        world.resource::<SimulationResource>().player_faction(),
        Some(human)
    );
    assert!(
        world
            .resource::<SimulationResource>()
            .state()
            .opponent()
            .is_none()
    );
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn battle_group_supply_demo_browser_starts_and_restarts_fresh_paused() {
    let choice = Scenario::BattleGroupSupply;
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
    click(&mut app, Action::SelectScenario(choice));
    assert!(
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0.contains("Ctrl-select North donor 1020"))
    );
    click(&mut app, Action::Start(choice));
    click(&mut app, Action::Discard);
    for _ in 0..3 {
        transition(app.world_mut());
    }
    assert_eq!(app.world().resource::<Session>().active, Some(choice));
    assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
    let simulation = app.world().resource::<SimulationResource>();
    assert_eq!(simulation.player_faction(), Some(FactionId::SideA));
    assert_eq!(simulation.clock().elapsed().value(), 0);
    assert_eq!(simulation.state().units().count(), 18);
    assert_eq!(
        simulation.state().supply_config(),
        Some(&ech_sim::battle_group_supply_demo_config())
    );
    assert!(simulation.state().river_crossings().enabled());
    let initial = ech_sim::FrozenSimulation::capture(simulation.state())
        .unwrap()
        .canonical_bytes()
        .unwrap();
    assert!(hud_objective_status(app.world()).contains("12/120 stock"));
    for _ in 0..20 {
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
    }
    click(&mut app, Action::RestartEncounter);
    for _ in 0..3 {
        transition(app.world_mut());
    }
    assert_eq!(
        ech_sim::FrozenSimulation::capture(app.world().resource::<SimulationResource>().state())
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        initial
    );
    assert!(
        app.world()
            .resource::<crate::clock::ClockControl>()
            .is_paused()
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn logistics_encounter_catalogue_restart_is_exact_and_paused() {
    let choice = Scenario::ItalyV3Logistics;
    assert_eq!(choice.slug(), "italy-v3-logistics-v1");
    assert!(scenario_from_slug("italy-v3-logistics").is_err());
    let directory = asset_directory(choice).unwrap().unwrap();
    let (simulation, imported) = load_scenario_from(choice, &directory).unwrap();
    assert_eq!(simulation.player_faction(), Some(FactionId::SideA));
    assert!(simulation.state().logistics_commander().is_some());
    let initial = ech_sim::FrozenSimulation::capture(simulation.state())
        .unwrap()
        .canonical_bytes()
        .unwrap();
    let mut app = fixture(choice, simulation);
    app.insert_resource(ImportedTerrain(imported));
    for _ in 0..20 {
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
    }
    click(&mut app, Action::RestartEncounter);
    assert_eq!(
        app.world().resource::<Session>().phase,
        Phase::Loading(choice, 0)
    );
    let (restart, _) = load_scenario_from(choice, &directory).unwrap();
    assert_eq!(
        ech_sim::FrozenSimulation::capture(restart.state())
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        initial
    );
    assert!(
        app.world()
            .resource::<crate::clock::ClockControl>()
            .is_paused()
    );
}

#[test]
#[ignore = "requires unchanged external Northern Italy V3 package"]
fn supply_sandbox_reuses_roster_rivers_and_restarts_fresh_paused() {
    let directory = asset_directory(Scenario::ItalyV3Supply).unwrap().unwrap();
    let (legacy, _) = load_scenario_from(Scenario::ItalyV3Rivers, &directory).unwrap();
    let (supply, _) = load_scenario_from(Scenario::ItalyV3Supply, &directory).unwrap();
    assert_eq!(supply.state().map(), legacy.state().map());
    assert_eq!(supply.state().oob(), legacy.state().oob());
    assert_eq!(
        supply.state().river_crossings(),
        legacy.state().river_crossings()
    );
    assert_eq!(
        supply.state().units().collect::<Vec<_>>(),
        legacy.state().units().collect::<Vec<_>>()
    );
    assert!(legacy.state().supply_config().is_none());
    assert_eq!(
        supply.state().supply_config(),
        Some(&ech_sim::northern_italy_supply_config())
    );
    let initial = supply.state().clone();
    let mut app = fixture(Scenario::ItalyV3Supply, supply);
    for _ in 0..20 {
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
    }
    restart_encounter(app.world_mut());
    assert_eq!(
        app.world().resource::<Session>().phase,
        Phase::Loading(Scenario::ItalyV3Supply, 0)
    );
    for _ in 0..3 {
        transition(app.world_mut());
    }
    assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &initial
    );
    assert!(
        app.world()
            .resource::<crate::clock::ClockControl>()
            .is_paused()
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

#[test]
fn scenario_browser_confirmed_switch_clears_runtime_hierarchy_and_starts_fresh_paused() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/northern_italy");
    let (mut simulation, _) = load_scenario_from(Scenario::Italy, &directory).unwrap();
    let result = simulation
        .apply_player_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [112, 115, 130].map(FormationId::new).to_vec(),
        })
        .unwrap();
    let CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created { corps_id, .. }) =
        result
    else {
        panic!("existing sandbox Corps sources must admit")
    };
    let result = simulation
        .apply_player_command(&GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![corps_id, FormationId::new(140)],
        })
        .unwrap();
    let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created { army, .. }) = result
    else {
        panic!("existing sandbox Army sources must admit")
    };
    let mut app = fixture(Scenario::Italy, simulation);
    app.world_mut()
        .resource_mut::<crate::operational_ui::FormationSelection>()
        .select(army);
    app.world_mut()
        .resource_mut::<crate::selection::MapSelection>()
        .select_unit(UnitId::new(1190), FactionId::SideA, true);
    crate::clock::apply_clock_button(
        &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
        crate::clock::ClockButtonAction::PauseToggle,
    );
    let old = app.world().resource::<SimulationResource>().state().clone();
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
    click(&mut app, Action::SelectScenario(Scenario::Original));
    click(&mut app, Action::Start(Scenario::Original));
    assert_eq!(app.world().resource::<SimulationResource>().state(), &old);
    click(&mut app, Action::Discard);
    assert_eq!(
        app.world().resource::<Session>().phase,
        Phase::Loading(Scenario::Original, 0)
    );
    for _ in 0..3 {
        transition(app.world_mut());
    }
    assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
    assert_eq!(
        app.world().resource::<Session>().active,
        Some(Scenario::Original)
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        SimulationResource::provisional().state()
    );
    assert!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .oob()
            .formation(army)
            .is_none()
    );
    assert!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .oob()
            .formation(corps_id)
            .is_none()
    );
    assert!(
        app.world()
            .resource::<crate::selection::MapSelection>()
            .units()
            .is_empty()
    );
    assert!(
        app.world()
            .resource::<crate::operational_ui::FormationSelection>()
            .selected()
            .is_none()
    );
    assert!(
        app.world()
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert!(
        app.world()
            .resource::<crate::clock::ClockControl>()
            .is_paused()
    );
}

#[test]
fn scenario_browser_failed_replacement_keeps_current_hierarchy_and_running_control() {
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    crate::clock::apply_clock_button(
        &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
        crate::clock::ClockButtonAction::PauseToggle,
    );
    let before = app.world().resource::<SimulationResource>().state().clone();
    finish_load(
        app.world_mut(),
        Scenario::ItalyV3Rivers,
        Err("Required candidate-rivers.json is unavailable".into()),
    );
    rebuild_ui(app.world_mut());
    assert_eq!(app.world().resource::<Session>().phase, Phase::Browsing);
    assert_eq!(
        app.world().resource::<Session>().active,
        Some(Scenario::Original)
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    click(&mut app, Action::Back);
    assert!(
        !app.world()
            .resource::<crate::clock::ClockControl>()
            .is_paused()
    );
}

#[test]
fn scenario_browser_failed_replacement_and_restart_preserve_cached_save_identity() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/northern_italy");
    for restart in [false, true] {
        let active = Scenario::ItalyEncounter;
        let (simulation, _) = load_scenario_from(active, &directory).unwrap();
        let mut app = fixture(active, simulation);
        app.init_resource::<crate::save_load::SaveLoad>();
        crate::save_load::cache_identity(app.world_mut(), active);
        let identity = crate::save_load::cached_identity_for_test(app.world()).unwrap();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let replacement = if restart {
            restart_encounter(app.world_mut());
            active
        } else {
            click(&mut app, Action::Scenarios);
            click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
            click(&mut app, Action::SelectScenario(Scenario::Original));
            click(&mut app, Action::Start(Scenario::Original));
            click(&mut app, Action::Discard);
            Scenario::Original
        };
        assert_eq!(
            app.world().resource::<Session>().phase,
            Phase::Loading(replacement, 0)
        );
        assert_eq!(
            crate::save_load::cached_identity_for_test(app.world()),
            Some(identity.clone())
        );
        finish_load(
            app.world_mut(),
            replacement,
            Err("Injected selected-package validation failure".into()),
        );
        rebuild_ui(app.world_mut());
        click(&mut app, Action::Back);
        assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
        assert_eq!(app.world().resource::<Session>().active, Some(active));
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            crate::save_load::cached_identity_for_test(app.world()),
            Some(identity)
        );
        // Save's capture boundary consumes this same retained identity; opening
        // its ordinary dialog still leaves authority unchanged after failure.
        click(&mut app, Action::Save);
        assert!(
            app.world()
                .resource::<crate::save_load::SaveLoad>()
                .blocks_gameplay()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
}

#[test]
fn review_browser_search_is_bounded_and_leaves_authority_unchanged() {
    use crate::scenario_catalogue::reviews::{Category, REVIEWS};
    use bevy::input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    };
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.add_systems(Update, review_search_input);
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
    click(&mut app, Action::Group(ScenarioGroup::Review));
    let count = actions(&mut app)
        .iter()
        .filter(|action| matches!(action, Action::SelectReview(_)))
        .count();
    assert!(count > 0 && count < REVIEWS.len());
    click(&mut app, Action::ReviewSearch);
    let window = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyM,
        logical_key: Key::Character("UX-MULTI".into()),
        state: ButtonState::Pressed,
        text: Some("UX-MULTI".into()),
        repeat: false,
        window,
    });
    app.update();
    assert!(app.world().resource::<Session>().dirty);
    rebuild_ui(app.world_mut());
    assert_eq!(
        app.world().resource::<ScenarioBrowser>().reviews.query,
        "UX-MULTI"
    );
    let review = Review::from_launch("ux-multi", FactionId::SideA, false).unwrap();
    assert_eq!(
        actions(&mut app)
            .into_iter()
            .filter_map(|action| if let Action::SelectReview(value) = action {
                Some(value)
            } else {
                None
            })
            .collect::<Vec<_>>(),
        vec![review]
    );
    assert!(actions(&mut app).contains(&Action::ReviewCategory(Category::CommandUx)));
    // An unchanged frame does not rebuild the menu or re-filter the catalogue.
    let menu = app
        .world_mut()
        .query_filtered::<Entity, With<MenuRoot>>()
        .single(app.world())
        .unwrap();
    app.update();
    transition(app.world_mut());
    assert!(app.world().get_entity(menu).is_ok());
    click(&mut app, Action::SelectReview(review));
    assert!(has_text(&mut app, "Ctrl-double-click"));
    click(&mut app, Action::ClearReviewSearch);
    click(&mut app, Action::Back);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn review_next_navigation_uses_replacement_confirmation() {
    let mut app = fixture(Scenario::ItalyFreePlay, SimulationResource::provisional());
    let current = Review::from_launch("ux-hold-front", FactionId::SideA, false).unwrap();
    let next = current.next().unwrap();
    app.world_mut().insert_resource(ActiveReview(Some(current)));
    rebuild_ui(app.world_mut());
    let before = app.world().resource::<SimulationResource>().state().clone();
    click(&mut app, Action::NextReview(next));
    assert_eq!(
        app.world().resource::<Session>().phase,
        Phase::Replace(Scenario::ItalyFreePlay)
    );
    assert_eq!(app.world().resource::<ScenarioBrowser>().review, Some(next));
    click(&mut app, Action::Cancel);
    click(&mut app, Action::Back);
    assert_eq!(app.world().resource::<ActiveReview>().0, Some(current));
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn guided_review_launch_is_optional_and_cancelled_replacement_preserves_play() {
    let mut app = fixture(Scenario::Original, SimulationResource::provisional());
    let before = app.world().resource::<SimulationResource>().state().clone();
    app.world_mut()
        .resource_mut::<ScenarioCatalogue>()
        .0
        .iter_mut()
        .find(|e| e.definition.scenario == Scenario::ItalyFreePlay)
        .unwrap()
        .availability = Ok(());
    click(&mut app, Action::Scenarios);
    click(&mut app, Action::Group(ScenarioGroup::DeveloperLegacy));
    click(&mut app, Action::Group(ScenarioGroup::Review));
    let review = Review::from_launch("march-direct", FactionId::SideA, false).unwrap();
    click(&mut app, Action::SelectReview(review));
    assert!(has_text(&mut app, "Guided play"));
    assert!(actions(&mut app).contains(&Action::Review(review)));
    click(&mut app, Action::GuidedReview(review));
    assert_eq!(app.world().resource::<guided::Requested>().0, review);
    assert!(!app.world().contains_resource::<guided::Guide>());
    click(&mut app, Action::Cancel);
    assert!(!app.world().contains_resource::<guided::Requested>());
    click(&mut app, Action::Review(review));
    assert!(!app.world().contains_resource::<guided::Requested>());
    click(&mut app, Action::Cancel);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
}

#[test]
fn guided_review_coverage_and_explicit_plan_instructions() {
    let get = |key| Review::from_launch(key, FactionId::SideA, false).unwrap();
    for key in [
        "march-direct",
        "v12-defended",
        "v12-piacenza",
        "v12-broad",
        "tactical-border",
        "v12-transfer",
        "v12-loan",
    ] {
        assert!(guided::supports(get(key)), "{key}");
    }
    assert!(!guided::supports(get("milan")));
    for key in [
        "v12-broad",
        "v12-penetrate",
        "ux-idle-army",
        "march-army-move",
        "tactical-advance",
        "tactical-regiment",
    ] {
        let text = get(key).guide().controls;
        assert!(
            text.contains("Relocate") && text.contains("Plan formation march"),
            "{key}"
        );
    }
    for key in ["v12-defended", "v12-piacenza", "v12-review"] {
        let text = get(key).guide().controls.to_lowercase();
        assert!(
            text.contains("right-click") && !text.contains("approve"),
            "{key}"
        );
    }
}
