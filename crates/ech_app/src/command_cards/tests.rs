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
fn loose_independent_opening_commands_are_in_the_tray_and_only_selected_cards_are_shown() {
    let mut sim = SimulationResource::provisional();
    let baseline = sim.state().clone();
    for (faction, expected) in [
        (FactionId::SideA, [110, 112, 115, 130, 140]),
        (FactionId::SideB, [210, 212, 215, 230, 240]),
    ] {
        sim.set_player_faction(faction);
        let mut cache = CorpsCommandCardCache::default();
        let mut selection = FormationSelection::default();
        cache.refresh(&sim, &selection, default());
        assert!(cache.level.is_empty());
        let roots = crate::command_tray::independent_roots(
            sim.state(),
            sim.strategic_country().unwrap(),
            default(),
        );
        assert_eq!(
            roots.into_iter().collect::<BTreeSet<_>>(),
            expected.map(FormationId::new).into_iter().collect()
        );
        let [first, second, ..] = expected.map(FormationId::new);
        selection.select(first);
        cache.refresh(&sim, &selection, default());
        assert!(cache.compact_cards());
        assert_eq!(cache.visible_page(COMPACT_MIN_WIDTH).cards, [first]);
        assert!(selection.toggle_corps_candidate(second, sim.state().oob(), sim.clock().elapsed()));
        cache.refresh(&sim, &selection, default());
        assert_eq!(
            cache.level.iter().copied().collect::<BTreeSet<_>>(),
            [first, second].into_iter().collect()
        );
        selection.clear();
        cache.refresh(&sim, &selection, default());
        assert!(cache.level.is_empty());
        assert_eq!(cache.builds, 1);
        assert_eq!(sim.state(), &baseline);
    }
}
#[test]
fn attached_lower_command_retains_parent_and_card_even_on_single_slot_page() {
    let (sim, army, corps) = fixture();
    let mut cache = CorpsCommandCardCache::default();
    let mut selection = FormationSelection::default();
    cache.refresh(&sim, &selection, default());
    let parent = corps[1];
    let child = cache.tree.branches[&parent].children[0];
    selection.select(child);
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.focus, Some(child));
    assert_eq!(cache.tree.path(child), [army, parent, child]);
    assert_eq!(cache.pinned, 2);
    let compact = cache.visible_page(MIN_WIDTH);
    assert_eq!(compact.cards, [child]);
    assert_eq!(compact.focus, Some(child));
    assert_eq!(cache.expansion.get(&army), Some(&true));

    let mut app = build_app(sim);
    app.world_mut().resource_mut::<bevy::ui::UiScale>().0 = 1.25;
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(child);
    app.update();
    // A lower command keeps an explicit superior in the header even while
    // the card itself occupies the sole available slot.
    assert!(
        app.world_mut()
            .query::<&Action>()
            .iter(app.world())
            .any(|&action| action == Action::Select(parent))
    );
    assert!(card_entity(app.world_mut(), child).is_some());
    gesture(&mut app, Action::Select(army), true);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(army)
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn focused_independent_shelf_release_selects_whole_formation_without_an_order() {
    let sim = SimulationResource::provisional();
    let baseline = sim.state().clone();
    let mut app = build_app(sim);
    let first = FormationId::new(110);
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(first);
    app.update();
    let entity = card_entity(app.world_mut(), first).unwrap();
    let card = app.world().get::<CardLabel>(entity).unwrap();
    assert!(card.readiness.is_some());
    let count = card.count;
    assert!(
        app.world()
            .get::<Text>(count)
            .unwrap()
            .0
            .contains("Independent")
    );
    gesture(&mut app, Action::Select(first), true);
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(first)
    );
    assert!(app.world().resource::<MapSelection>().units().is_empty());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &baseline
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn shelf_march_status_requires_a_currently_owned_participant() {
    let mut map = ech_core::MicroHexMap::new();
    for q in -12..=12 {
        for r in -12..=12 {
            map.insert(ech_core::MicroHexTile::new(
                ech_core::MicroHexCoord::new(q, r),
                ech_core::TerrainClass::Plains,
                ech_core::Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut state = ech_sim::build_provisional_scenario(map).unwrap();
    let formation = FormationId::new(110);
    let initial = operation_status(&state, formation);
    let review = state
        .preview_player_march(
            ech_sim::RelocationRequest {
                issuing_faction: FactionId::SideA,
                formation,
                hq_destination: ech_core::MicroHexCoord::new(-8, 0),
                facing: ech_sim::HexDirection::East,
            },
            false,
        )
        .unwrap();
    let CommandResult::FormationRelocation(ech_sim::RelocationCommandResult::Accepted { plan_id }) =
        state.apply_command(&review.command())
    else {
        panic!("march must be admitted");
    };
    assert_eq!(operation_status(&state, formation), "Marching");
    let participants: Vec<_> = state
        .relocation_plan(plan_id)
        .unwrap()
        .participants
        .iter()
        .map(|p| p.unit_id)
        .filter(|&id| state.relocation_owner(id) == Some(plan_id))
        .collect();
    assert!(participants.len() > 1);
    for (index, &unit_id) in participants.iter().enumerate() {
        state.apply_command(&GameCommand::ClearMovementPlan { unit_id });
        assert!(state.relocation_owner(unit_id).is_none());
        if index + 1 < participants.len() {
            assert_eq!(operation_status(&state, formation), "March blocked");
        }
    }
    assert_eq!(
        state.relocation_plan(plan_id).unwrap().status,
        ech_sim::RelocationStatus::Stalled
    );
    assert_eq!(operation_status(&state, formation), initial);
}

#[test]
fn commander_shelf_offers_direct_attached_corps_and_battalion_hosts() {
    let (sim, army, corps) = fixture();
    let mut cache = CorpsCommandCardCache::default();
    let mut selection = FormationSelection::default();
    let before = sim.state().clone();
    let division = FormationId::new(140);
    selection.select(division);
    cache.refresh(&sim, &selection, default());
    assert!(cache.level.contains(&army));
    assert!(corps.iter().all(|id| cache.level.contains(id)));
    selection.clear();
    let mut units = MapSelection::default();
    let unit = before.effective_operational_manoeuvre_battalion_ids(division)[0];
    units.select_unit(unit, FactionId::SideA, false);
    cache.physical = crate::personnel_ui::physical_formation(&before, &selection, &units);
    assert!(cache.physical.is_some());
    cache.refresh(&sim, &selection, default());
    assert!(!cache.level.contains(&army));
    assert!(corps.iter().all(|id| cache.level.contains(id)));
    assert!(
        cache
            .level
            .iter()
            .any(|&id| before.oob().formation(id).unwrap().kind()
                == ech_sim::FormationKind::Regiment)
    );
    assert_eq!(cache.builds, 1);
    assert_eq!(sim.state(), &before);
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
    assert_eq!(cache.visible_page(681.).cards, [army, corps[1]]);
    assert_eq!(cache.visible_page(1208.).cards.len(), 3);
    let expanded = cache.expansion.clone();
    for &child in &corps {
        selection.select(child);
        cache.refresh(&sim, &selection, default());
        assert_eq!(cache.level, [army, corps[0], corps[1]]);
        assert_eq!(cache.expansion, expanded);
        assert_eq!(cache.visible_page(681.).cards, [army, child]);
        assert_eq!(cache.reports, Some(child));
        assert_eq!(cache.builds, 1);
    }
    let corps = corps[0];
    let subordinate = cache.tree.branches[&corps].children[0];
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
    assert!(cache.expansion.is_empty());
    sim.set_player_faction(FactionId::SideB);
    cache.refresh(&sim, &selection, default());
    assert!(!cache.tree.branches.contains_key(&army));
    assert!(cache.level.is_empty());
    assert!(
        cache
            .level
            .iter()
            .all(|&id| sim.state().oob().formation(id).unwrap().faction() == FactionId::SideB)
    );
    assert_eq!(sim.state(), &baseline);
}

#[test]
fn shelf_army_group_expands_horizontally_from_a_validated_command_container() {
    let (sim, army, corps) = fixture();
    let mut state = sim.state().clone();
    let group = FormationId::new(90_000);
    let mut definition = state.oob().definition().clone();
    definition.formations.push(
        ech_sim::FormationRecord::new(
            group,
            FormationKind::ArmyGroup,
            FactionId::SideA,
            "A Army Group",
            None,
            9_000,
            None,
            None,
            true,
        )
        .with_capabilities(ech_sim::FormationCapabilities::COMMAND_CONTAINER)
        .with_command_host(FormationId::new(110)),
    );
    definition
        .operational_assignments
        .push(ech_sim::OperationalAssignment {
            assignment_id: 90_000,
            assignee: army,
            operational_parent: group,
            effective_tick: ech_sim::SimTick::ZERO,
            expiry_tick: None,
            sequence: 90_000,
        });
    state.install_order_of_battle(definition).unwrap();
    let mut app = build_app(SimulationResource::new(state.clone()));
    let entity = card_entity(app.world_mut(), group).unwrap();
    assert_eq!(
        app.world().get::<Node>(entity).unwrap().height,
        px(CARD_HEIGHT)
    );
    assert!(
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|t| t.0 == "XXXXX")
    );
    gesture(&mut app, Action::Select(group), true);
    let cache = app.world().resource::<CorpsCommandCardCache>();
    assert_eq!(cache.level, [group, army]);
    assert_eq!(cache.tree.path(corps[0]), [group, army, corps[0]]);
    assert_eq!(cache.tree.branches[&group].present(&state).len(), 34);
    gesture(&mut app, Action::Select(army), true);
    let cache = app.world().resource::<CorpsCommandCardCache>();
    assert_eq!(cache.level, [group, army, corps[0], corps[1]]);
    assert_eq!(cache.expansion.get(&group), Some(&true));
    assert!(card_entity(app.world_mut(), group).is_some());
    let mut selection = FormationSelection::default();
    let division = FormationId::new(140);
    selection.select(division);
    let mut cache = app.world_mut().resource_mut::<CorpsCommandCardCache>();
    cache.show(None, &selection);
    assert!(cache.level.contains(&army));
    cache.expand_for_drag(army, &selection);
    assert!(corps.iter().all(|id| cache.level.contains(id)));
    assert_eq!(selection.selected(), Some(division));
    assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn shelf_only_high_commands_have_scaled_portraits() {
    for (kind, size) in [
        (FormationKind::ArmyGroup, 54.),
        (FormationKind::Army, 40.),
        (FormationKind::ArmyCorps, 32.),
    ] {
        assert_eq!(Face::for_kind(kind).portrait, Some(size));
    }
    for kind in [
        FormationKind::Division,
        FormationKind::Brigade,
        FormationKind::Regiment,
        FormationKind::BattalionFormation,
        FormationKind::AdHocGroup,
        FormationKind::Force,
    ] {
        let face = Face::for_kind(kind);
        assert_eq!(face.portrait, None);
        assert!(face.height < Face::for_kind(FormationKind::ArmyCorps).height);
    }
    let (sim, army, division) = partial_army();
    let mut app = build_app(sim);
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(division);
    app.update();
    let source = card_entity(app.world_mut(), division).unwrap();
    let target = card_entity(app.world_mut(), army).unwrap();
    assert!(
        app.world()
            .get::<CardLabel>(source)
            .unwrap()
            .command
            .is_none()
    );
    let army_widgets = app
        .world()
        .get::<CardLabel>(target)
        .unwrap()
        .command
        .as_ref()
        .unwrap();
    assert_eq!(
        app.world().get::<Text>(army_widgets.policy).unwrap().0,
        "Manual"
    );
    assert!(
        app.world_mut()
            .query::<&Action>()
            .iter(app.world())
            .any(|&a| a == Action::Reports(division))
    );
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
    assert_eq!(cache.level.first(), Some(&corps_id));
    assert_eq!(cache.level.len(), 1);
    assert!(!cache.level.contains(&FormationId::new(110)));
    assert!(!cache.level.contains(&FormationId::new(112)));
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
    assert_eq!(cache.level.first(), Some(&corps_id));
    assert_eq!(cache.level.len(), 1);
    assert!(!cache.level.contains(&FormationId::new(110)));
    assert!(!cache.level.contains(&FormationId::new(112)));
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
            let rect = shelf_rect(size, left, 36., false, 100, false).unwrap();
            assert!(rect.min.x >= left && rect.max.x <= size.x - 8.);
            assert!(rect.max.y < size.y - 36.);
            assert_eq!(rect.center().x, (size.x - 8. + left) / 2.);
            let cursor = ui.ui_to_screen(rect.center());
            assert!(rect.contains(ui.cursor_to_ui(cursor).unwrap()));
            assert!(
                shelf_rect(size, left, 36., true, 100, false)
                    .unwrap()
                    .height()
                    < rect.height()
            );
        }
    }
    let compact = shelf_rect(Vec2::new(350., 720.), 8., 36., false, 5, true).unwrap();
    assert!(compact.width() >= COMPACT_MIN_WIDTH);
    assert_eq!(compact.height(), COMPACT_HEIGHT);
    assert!(compact.height() < HEIGHT);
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

fn press_toggle(app: &mut App, parent: FormationId, expected: &str) {
    let button = button_entity(app, Action::ToggleChildren(parent));
    assert_eq!(app.world().get::<Name>(button).unwrap().as_str(), expected);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .reset_all();
    *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
    app.update();
}

#[test]
fn shelf_expansion_is_independent_of_corps_selection_and_never_submits_orders() {
    let (sim, army, corps) = fixture();
    let baseline = sim.state().clone();
    let mut app = build_app(sim);
    app.world_mut()
        .query::<&mut Window>()
        .single_mut(app.world_mut())
        .unwrap()
        .resolution
        .set(1920., 1080.);
    app.update();
    press_toggle(&mut app, army, "Commander shelf Show Corps");
    assert!(app.world().resource::<FormationSelection>().is_empty());
    let expanded = app
        .world()
        .resource::<CorpsCommandCardCache>()
        .expansion
        .clone();
    for &id in &corps {
        gesture(&mut app, Action::Select(id), true);
        let cache = app.world().resource::<CorpsCommandCardCache>();
        assert_eq!(cache.expansion, expanded);
        assert_eq!(
            cache.displayed.as_ref().unwrap().cards,
            [army, corps[0], corps[1]]
        );
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(id)
        );
        assert_eq!(
            app.world().resource::<ToolbarState>().context(),
            ToolbarContext::FormationSelection
        );
        assert_eq!(cache.reports, Some(id));
        assert!(card_entity(app.world_mut(), army).is_some());
    }
    press_toggle(&mut app, army, "Commander shelf Hide Corps");
    assert_eq!(
        app.world().resource::<FormationSelection>().selected(),
        Some(corps[1])
    );
    assert!(card_entity(app.world_mut(), army).is_some());
    assert!(card_entity(app.world_mut(), corps[1]).is_none());
    press_toggle(&mut app, army, "Commander shelf Show Corps");
    assert!(card_entity(app.world_mut(), corps[1]).is_some());
    assert_eq!(
        app.world().resource::<SimulationResource>().state(),
        &baseline
    );
    assert!(app.world().resource::<CommandQueue>().is_empty());
}

#[test]
fn shelf_single_card_pages_keep_the_army_reference_and_cancel_pending_presses() {
    let (sim, army, corps) = fixture();
    let mut cache = CorpsCommandCardCache::default();
    let mut selection = FormationSelection::default();
    selection.select(army);
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.visible_page(MIN_WIDTH).cards, [army]);
    for child in corps {
        cache.pressed = Some((Entity::PLACEHOLDER, army, SelectionModifiers::default()));
        cache.page_for_drag(true);
        assert!(cache.pressed.is_none());
        let page = cache.visible_page(MIN_WIDTH);
        assert_eq!(page.toggle, Some((army, true)));
        assert_eq!(page.cards, [child]);
        selection.select(child);
        cache.refresh(&sim, &selection, default());
        assert_eq!(cache.visible_page(MIN_WIDTH).cards, [child]);
    }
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

fn partial_army() -> (SimulationResource, FormationId, FormationId) {
    let mut state = SimulationResource::provisional().state().clone();
    state
        .enable_personnel(ech_sim::PersonnelConfig::v1(
            [ech_sim::PersonnelPools::new(2000, 1000, 200, 100); 2],
            ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state.enable_named_commanders(17).unwrap();
    let mut sim = SimulationResource::for_player(state, FactionId::SideA);
    let result = sim
        .apply_player_command(&GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: [110, 112, 115, 130].map(FormationId::new).to_vec(),
        })
        .unwrap();
    let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) = result
    else {
        panic!("expected a partial Army, got {result:?}");
    };
    assert_eq!(corps.len(), 2);
    assert_eq!(
        sim.state()
            .effective_operational_manoeuvre_battalion_ids(army)
            .len(),
        25
    );
    (sim, army, FormationId::new(140))
}

#[test]
fn shelf_prioritises_army_destination_in_one_slot_and_preserves_division_access() {
    let (sim, army, division) = partial_army();
    let mut selection = FormationSelection::default();
    selection.select(division);
    let mut cache = CorpsCommandCardCache::default();
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.visible_page(MIN_WIDTH).cards, [army]);
    cache.page_for_drag(true);
    assert_eq!(cache.visible_page(MIN_WIDTH).cards, [division]);
    assert_eq!(cache.visible_page(1208.).cards, [army, division]);
    assert_eq!(selection.selected(), Some(division));
    selection.select(army);
    cache.refresh(&sim, &selection, default());
    assert_eq!(cache.visible_page(1000.).cards.len(), 3);
    selection.select(division);
    cache.refresh(&sim, &selection, default());
    let second = cache.visible_page(1000.);
    assert_eq!(second.page, 1);
    assert_eq!(second.cards, [army, division]);
    cache.page_for_drag(false);
    assert_eq!(cache.visible_page(1000.).cards.len(), 3);
    assert_eq!(cache.expansion.get(&army), Some(&true));
    assert_eq!(cache.builds, 1);
}

#[test]
fn shelf_right_click_keyboard_and_selected_card_drop_only_open_a_proposal() {
    #[derive(Clone, Copy)]
    enum Gesture {
        Right,
        Waypoint,
        Context,
        Keyboard,
        Drop,
        Clipped,
    }
    for gesture in [
        Gesture::Right,
        Gesture::Waypoint,
        Gesture::Context,
        Gesture::Keyboard,
        Gesture::Drop,
        Gesture::Clipped,
    ] {
        let (sim, army, division) = partial_army();
        let baseline = sim.state().clone();
        let mut app = build_app(sim);
        app.init_resource::<crate::personnel_ui::PersonnelUi>();
        app.init_resource::<crate::simulation::CommandOutcome>();
        let world = app.world_mut();
        let primary = world
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(world)
            .unwrap();
        let scale = if matches!(gesture, Gesture::Drop) {
            world
                .get_mut::<Window>(primary)
                .unwrap()
                .resolution
                .set(1920., 1080.);
            1.
        } else {
            1.25
        };
        world.resource_mut::<bevy::ui::UiScale>().0 = scale;
        let selected = if matches!(gesture, Gesture::Context) {
            army
        } else {
            division
        };
        world.resource_mut::<FormationSelection>().select(selected);
        if matches!(gesture, Gesture::Context) {
            world.insert_resource(ActiveMapTool::None);
        }
        app.update();
        let target_id = army;
        let target = card_entity(app.world_mut(), target_id).expect("Command is visible");
        if !matches!(gesture, Gesture::Context) {
            let card = app.world().get::<CardLabel>(target).unwrap();
            assert!(matches!(card.assignment, Some(Ok(_))));
        }
        let rect = app
            .world()
            .resource::<HudLayout>()
            .rect(HudPanel::CommandCards)
            .unwrap();
        let point = (rect.center() + Vec2::Y * 12.) * scale;
        let world = app.world_mut();
        world.entity_mut(target).insert((
            UiGlobalTransform::from_xy(point.x, point.y),
            ComputedNode {
                size: Vec2::new(135., 40.),
                ..default()
            },
            InheritedVisibility::VISIBLE,
            Visibility::Visible,
        ));
        if matches!(gesture, Gesture::Clipped) {
            world
                .entity_mut(target)
                .insert(bevy::ui::CalculatedClip::FullyClipped);
        }
        let clipped = matches!(gesture, Gesture::Clipped);
        assert_eq!(card_at_point(world, point), (!clipped).then_some(target_id));
        if matches!(gesture, Gesture::Drop) {
            let source = card_entity(world, division).unwrap();
            world
                .get_mut::<Window>(primary)
                .unwrap()
                .set_cursor_position(Some(point + Vec2::X * 130.));
            *world.get_mut::<Interaction>(source).unwrap() = Interaction::Pressed;
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.update();
            let world = app.world_mut();
            *world.get_mut::<Interaction>(source).unwrap() = Interaction::None;
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.release(MouseButton::Left);
        } else if matches!(gesture, Gesture::Keyboard) {
            *world.get_mut::<Interaction>(target).unwrap() = Interaction::Pressed;
            let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::ShiftLeft);
            keys.press(KeyCode::Enter);
        } else {
            if matches!(gesture, Gesture::Waypoint) {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::ShiftLeft);
            }
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Right);
        }
        app.world_mut()
            .get_mut::<Window>(primary)
            .unwrap()
            .set_cursor_position(Some(point));
        app.update();
        let world = app.world();
        assert_eq!(
            world.resource::<HudLayout>().visible(HudPanel::Assignment),
            !clipped && !matches!(gesture, Gesture::Context | Gesture::Waypoint)
        );
        assert!(
            world
                .resource::<CorpsCommandCardPointerCapture>()
                .blocks_map_pointer()
        );
        assert_eq!(
            world.resource::<FormationSelection>().selected(),
            Some(selected)
        );
        if matches!(gesture, Gesture::Context) {
            assert_eq!(
                crate::operational_ui::dossier::visible_page(world),
                Some(crate::operational_ui::dossier::Page::Command)
            );
        }
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(world.resource::<SimulationResource>().state(), &baseline);
    }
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
    let command = card.command.as_ref().unwrap();
    for (label, track) in [command.strength, command.organisation] {
        assert!(app.world().get::<Text>(label).unwrap().contains("100%"));
        assert_eq!(app.world().get::<Node>(track).unwrap().width, percent(100.));
    }
    assert_eq!(
        app.world().get::<Text>(command.commander).unwrap().0,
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
