use super::*;
use crate::{
    simulation::CommandQueue,
    toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
};
use ech_sim::{
    ArmyFormationResult, CommandResult, CorpsCreationRejection, CorpsCreationResult, FactionId,
    GameCommand,
};

fn fixture() -> (SimulationResource, FormationId, Vec<FormationId>) {
    let mut sim = SimulationResource::provisional();
    let result = sim.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 112, 115, 130, 140].map(FormationId::new).to_vec(),
    });
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = result
    else {
        panic!("valid Army: {result:?}");
    };
    (sim, army, corps)
}

#[test]
fn commander_shelf_shows_live_roots_and_effective_path_without_counting_hqs() {
    let (mut sim, army, corps) = fixture();
    let baseline = sim.state().clone();
    let mut cache = CorpsCommandCardCache::default();
    let mut selection = FormationSelection::default();
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.level, [army]);
    assert_eq!(cache.tree.branches[&army].present(sim.state()).len(), 34);
    selection.select(army);
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.level, [vec![army], corps.clone()].concat());
    assert_eq!(cache.builds, 1);
    assert_eq!(cache.visible_page(681.).cards, [army, corps[0]]);
    cache.page = 1;
    assert_eq!(cache.visible_page(681.).cards, [corps[1]]);
    assert_eq!(cache.visible_page(1208.).cards.len(), 3);
    let corps = corps[0];
    selection.select(corps);
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.level[0], corps);
    let subordinate = cache.level[1];
    assert_eq!(cache.tree.path(subordinate), [army, corps, subordinate]);
    assert_eq!(
        sim.state()
            .oob()
            .formation(subordinate)
            .unwrap()
            .administrative_parent(),
        None
    );
    assert_eq!(sim.state(), &baseline);
    assert_eq!(sim.state().work_diagnostics(), baseline.work_diagnostics());
    cache.refresh(
        &sim,
        &selection,
        CombatVisibilityPolicy::for_factions(false, true),
    );
    assert!(cache.level.is_empty());
    sim.set_player_faction(FactionId::SideB);
    cache.refresh(&sim, &selection, default());
    assert!(!cache.tree.branches.contains_key(&army));
    assert!(cache.level.is_empty());
    assert_eq!(sim.state(), &baseline);
}

#[test]
fn rejected_duplicate_corps_creation_does_not_add_an_empty_command_card() {
    let mut sim = SimulationResource::provisional();
    let mut cache = CorpsCommandCardCache::default();
    let selection = FormationSelection::default();
    cache.refresh(&sim, &selection, default());
    assert!(cache.level.is_empty());
    let command = GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 112].map(FormationId::new).to_vec(),
    };
    let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
        sim.apply_command(&command)
    else {
        panic!("valid Corps");
    };
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.level, [corps_id]);
    let corps = &cache.tree.branches[&corps_id];
    assert_eq!(corps.children.len(), 2);
    assert!(corps.title(sim.state(), corps_id).starts_with("Ind."));
    assert_eq!(
        sim.apply_command(&command),
        CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
            CorpsCreationRejection::AlreadyDirectlyCommandedByRuntimeCorps {
                formation: FormationId::new(110),
                corps: corps_id,
            }
        ))
    );
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.level, [corps_id]);
    assert_eq!(cache.builds, 2);
}

#[test]
fn shelf_is_centred_over_usable_map_at_both_target_sizes_and_capture_survives_release() {
    for (size, scale) in [
        (Vec2::new(1280., 720.), 1.),
        (Vec2::new(1280., 720.), 1.25),
        (Vec2::new(1920., 1080.), 1.),
    ] {
        let ui = UiScaleContext::new(size, scale);
        let size = ui.logical_size();
        for left in [8., 336., 456.] {
            let rect = shelf_rect(size, left, 36., false, 100).unwrap();
            assert!(rect.min.x >= left && rect.max.x <= size.x - 8.);
            assert!(rect.max.y < size.y - 36.);
            assert_eq!(rect.center().x, (size.x - 8. + left) / 2.);
            let cursor = ui.ui_to_screen(rect.center());
            assert!(rect.contains(ui.cursor_to_ui(cursor).unwrap()));
            assert!(shelf_rect(size, left, 36., true, 100).unwrap().height() < rect.height());
        }
    }
    let mut capture = CorpsCommandCardPointerCapture::default();
    for (over, pressed, held) in [
        (true, true, true),
        (false, false, true),
        (false, false, false),
    ] {
        capture.update(over, pressed, held);
        assert!(capture.blocks_map_pointer());
    }
    capture.update(false, false, false);
    assert!(!capture.blocks_map_pointer());
}

fn build_app(sim: SimulationResource) -> App {
    let mut app = App::new();
    app.insert_resource(sim)
        .init_resource::<FormationSelection>()
        .init_resource::<MapSelection>()
        .init_resource::<InspectorState>()
        .init_resource::<crate::frontline::FrontLineToolState>()
        .init_resource::<crate::combat::CombatPanelState>()
        .init_resource::<CombatVisibilityPolicy>()
        .init_resource::<CommandQueue>()
        .init_resource::<ToolbarState>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<bevy::ui::UiScale>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<HudLayout>()
        .insert_resource(ActiveMapTool::Attack)
        .add_plugins(CorpsCommandCardsPlugin)
        .add_systems(
            Update,
            crate::hud::refresh_layout.in_set(crate::hud::HudApplied),
        );
    let mut window = Window::default();
    window.resolution.set(1280., 720.);
    app.world_mut().spawn((window, PrimaryWindow));
    app.update();
    app
}

fn button_entity(app: &mut App, target: Action) -> Entity {
    app.world_mut()
        .query::<(Entity, &Action)>()
        .iter(app.world())
        .find(|(_, action)| **action == target)
        .unwrap()
        .0
}

fn gesture(app: &mut App, target: Action, release_over: bool) {
    let button = button_entity(app, target);
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.reset_all();
    mouse.press(MouseButton::Left);
    *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
    app.update();
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    mouse.release(MouseButton::Left);
    *app.world_mut().get_mut::<Interaction>(button).unwrap() = if release_over {
        Interaction::Hovered
    } else {
        Interaction::None
    };
    app.update();
}

#[test]
fn shelf_release_uses_canonical_selection_and_draws_only_on_explicit_request() {
    let (sim, army, corps) = fixture();
    let baseline = sim.state().clone();
    let mut app = build_app(sim);
    app.world_mut().resource_mut::<MapSelection>().select_unit(
        ech_sim::UnitId::new(1090),
        FactionId::SideA,
        false,
    );
    gesture(&mut app, Action::Select(army), false);
    assert!(app.world().resource::<FormationSelection>().is_empty());
    gesture(&mut app, Action::Select(army), true);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(army)
    );
    assert!(app.world().resource::<MapSelection>().units().is_empty());
    assert_eq!(
        app.world().resource::<InspectorState>().focus(),
        crate::operational_ui::InspectorFocus::Formation
    );
    assert_eq!(
        app.world().resource::<ToolbarState>().context(),
        ToolbarContext::FormationSelection
    );
    assert_eq!(
        *app.world().resource::<ActiveMapTool>(),
        ActiveMapTool::None
    );
    gesture(&mut app, Action::Select(corps[0]), true);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(corps[0])
    );
    // The card selects the whole formation. The operational toolbar
    // now owns the only Draw front action, using this exact selection.
    let world = app.world_mut();
    assert_eq!(*world.resource::<ActiveMapTool>(), ActiveMapTool::None);
    let mut resources = bevy::ecs::system::SystemState::<(
        Res<SimulationResource>,
        Res<FormationSelection>,
        ResMut<crate::frontline::FrontLineToolState>,
        ResMut<ToolbarState>,
        ResMut<ActiveMapTool>,
    )>::new(world);
    let (sim, formation, mut front, mut toolbar, mut tool) = resources.get_mut(world).unwrap();
    assert!(crate::toolbar::activate_formation_front_line(
        sim.state(),
        formation.selected().unwrap(),
        &mut front,
        &mut toolbar,
        &mut tool
    ));
    assert_eq!(
        *app.world().resource::<ActiveMapTool>(),
        ActiveMapTool::FrontLineDraw
    );
    assert_eq!(
        app.world()
            .resource::<crate::frontline::FrontLineToolState>()
            .draft_owner(),
        Some(corps[0])
    );
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &baseline
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn card_hover_explains_only_the_current_attention_flags() {
    let (sim, army, _) = fixture();
    let mut app = build_app(sim);
    let card = button_entity(&mut app, Action::Select(army));
    *app.world_mut().get_mut::<Interaction>(card).unwrap() = Interaction::Hovered;
    for (staffing, stock) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut label = app.world_mut().get_mut::<CardLabel>(card).unwrap();
        let condition = label.condition.as_mut().unwrap();
        condition.staffing = staffing;
        condition.stock = stock;
        app.update();
        let (text, visibility) = app
            .world_mut()
            .query_filtered::<(&Text, &Visibility), With<CardTip>>()
            .single(app.world())
            .unwrap();
        assert_eq!(*visibility, Visibility::Visible);
        assert_eq!(text.contains("!P"), staffing);
        assert_eq!(text.contains("!S"), stock);
    }
    *app.world_mut().get_mut::<Interaction>(card).unwrap() = Interaction::None;
    app.update();
    let visibility = app
        .world_mut()
        .query_filtered::<&Visibility, With<CardTip>>()
        .single(app.world())
        .unwrap();
    assert_eq!(*visibility, Visibility::Hidden);
}

#[test]
fn shelf_collapse_hides_commands_and_creation_controls_without_changing_selection() {
    let (sim, army, _) = fixture();
    let mut app = build_app(sim);
    gesture(&mut app, Action::Select(army), true);
    let collapse = button_entity(&mut app, Action::Collapse);
    *app.world_mut().get_mut::<Interaction>(collapse).unwrap() = Interaction::Pressed;
    app.update();
    assert!(app.world().resource::<CorpsCommandCardCache>().collapsed());
    assert_eq!(
        app.world_mut()
            .query::<&CardLabel>()
            .iter(app.world())
            .count(),
        0
    );
    assert!(
        !app.world_mut()
            .query::<&Action>()
            .iter(app.world())
            .any(|a| matches!(a, Action::Open(Some(_))))
    );
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(army)
    );
}

#[test]
fn shelf_meters_and_commander_are_derived_from_live_effective_members() {
    let (sim, army, _) = fixture();
    let mut app = build_app(sim);
    let before = app.world().resource::<SimulationResource>().state().clone();
    let button = button_entity(&mut app, Action::Select(army));
    let card = app.world().get::<CardLabel>(button).unwrap();
    assert_eq!(
        app.world().get::<Text>(card.count).unwrap().0,
        "2 sub  ·  34 Bn"
    );
    for (label, track) in [card.strength, card.organisation] {
        assert!(app.world().get::<Text>(label).unwrap().contains("100%"));
        assert_eq!(app.world().get::<Node>(track).unwrap().width, percent(100.));
    }
    assert_eq!(
        app.world().get::<Text>(card.commander).unwrap().0,
        "Unnamed command"
    );
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(button_entity(&mut app, Action::Select(army)), button);
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &before
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}
