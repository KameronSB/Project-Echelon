use super::*;
use crate::hierarchy_input::HierarchyAction::*;
use manager::{Control::*, Source::*};

fn national_fixture() -> World {
    fixture_with(|map| {
        let mut state = ech_sim::build_provisional_scenario(map).map_err(|e| format!("{e:?}"))?;
        state
            .enable_personnel(ech_sim::PersonnelConfig::v1(
                [ech_sim::PersonnelPools::new(100, 10, 10, 10); 2],
                ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
            ))
            .map_err(|e| format!("{e:?}"))?;
        state.enable_named_commanders(17)?;
        Ok(state)
    })
}

fn press(world: &mut World, action: manager::Control) {
    click(world, |a| *a == Action::Manage(action));
    crate::hud::refresh_layout(world);
    update(world);
}

#[test]
fn organisation_range_toggle_and_army_review_are_read_only_until_confirmed() {
    let mut world = national_fixture();
    let initial = world.resource::<SimulationResource>().state().clone();
    open_organisation(&mut world, Some(FormArmy));
    show(&mut world, HudDetails::Assignment);
    assert!(world.resource::<PersonnelUi>().manager.review.is_none());
    press(&mut world, Pick(Independent(0)));
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    press(&mut world, Pick(Independent(2)));
    assert_eq!(world.resource::<FormationSelection>().iter().len(), 3);
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(KeyCode::ControlLeft);
    press(&mut world, Pick(Independent(1)));
    assert_eq!(world.resource::<FormationSelection>().iter().len(), 2);
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    press(&mut world, All);
    assert_eq!(world.resource::<FormationSelection>().iter().len(), 5);
    press(&mut world, Create(FormArmy));
    let review = world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap();
    let briefing = &review.description;
    assert_eq!(briefing.lines.len(), 3);
    assert!(briefing.lines[0].contains("XXXX"));
    assert!(briefing.lines[1..].iter().all(|s| s.contains("XXX")));
    assert!(briefing.scope.contains("5 retained") && briefing.scope.contains("3 new"));
    assert!(briefing.staffing.contains("Officers"));
    assert!(briefing.impact.contains("Shortage"));
    press(&mut world, Cancel);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &initial);
    press(&mut world, Create(FormArmy));
    press(&mut world, Confirm);
    assert_eq!(world.resource::<SimulationResource>().state(), &initial);
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    let sim = world.resource::<SimulationResource>();
    assert!(
        sim.state()
            .independent_commands(sim.controlled_country())
            .is_empty()
    );
    assert_eq!(sim.state().units().len(), initial.units().len() + 3);
    open_organisation(&mut world, None);
    show(&mut world, HudDetails::Assignment);
    assert_eq!(world.resource::<PersonnelUi>().manager.tree.len(), 1);
    press(&mut world, Branch(0));
    assert_eq!(world.resource::<PersonnelUi>().manager.tree.len(), 3);
    press(&mut world, Branch(0));
    assert_eq!(world.resource::<PersonnelUi>().manager.tree.len(), 1);
}

#[test]
fn organisation_drag_and_keyboard_prepare_the_same_transfer_and_escape_cancels() {
    let mut world = fixture();
    open_organisation(&mut world, None);
    show(&mut world, HudDetails::Assignment);
    let id = assignment::candidate(world.resource(), 0).unwrap();
    let sim = world.resource::<SimulationResource>();
    let initial = sim.state().clone();
    let owner = sim.controlled_country();
    let parent = initial.country_command_parents(owner, id)[0];
    let mut ancestor = initial
        .oob()
        .effective_parent(parent, initial.clock().elapsed());
    while let Some(next) = ancestor {
        world
            .resource_mut::<PersonnelUi>()
            .manager
            .branches
            .insert(next.id());
        ancestor = initial
            .oob()
            .effective_parent(next.id(), initial.clock().elapsed());
    }
    world.resource_mut::<PersonnelUi>().manager.stamp = None;
    update(&mut world);
    let slot = world
        .resource::<PersonnelUi>()
        .manager
        .tree
        .iter()
        .position(|r| r.0 == parent)
        .unwrap();
    let action = Pick(Tree(slot));
    let target = world
        .query::<(Entity, &Action)>()
        .iter(&world)
        .find_map(|(entity, a)| (*a == Action::Manage(action)).then_some(entity))
        .unwrap();
    world.entity_mut(target).insert((
        ComputedNode {
            size: Vec2::new(120., 30.),
            ..default()
        },
        UiGlobalTransform::from_xy(320., 310.),
        InheritedVisibility::VISIBLE,
    ));
    world.init_resource::<ButtonInput<MouseButton>>();
    let move_to = |world: &mut World, pos| {
        world
            .query::<&mut Window>()
            .single_mut(world)
            .unwrap()
            .set_physical_cursor_position(Some(pos))
    };
    move_to(&mut world, Vec2::new(20., 180.).into());
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    press(&mut world, Pick(Independent(0)));
    move_to(&mut world, Vec2::new(320., 310.).into());
    manager::finish_gesture(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    manager::finish_gesture(&mut world);
    let review = world
        .resource::<PersonnelUi>()
        .manager
        .review
        .clone()
        .expect("valid drag should open review");
    assert!(
        review
            .description
            .lines
            .iter()
            .any(|s| s.contains("Organic parent stays"))
    );
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    escape_panel(&mut world);
    assert!(world.resource::<PersonnelUi>().manager.review.is_none());
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    press(&mut world, Pick(Independent(0)));
    press(&mut world, Assign);
    press(&mut world, action);
    assert_eq!(
        world.resource::<PersonnelUi>().manager.review.as_ref(),
        Some(&review)
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &initial);
    assert!(world.resource::<CommandQueue>().is_empty());
    press(&mut world, Confirm);
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(id, state.clock().elapsed())
            .unwrap()
            .id(),
        parent
    );
    assert_eq!(
        state.oob().administrative_parent(id),
        initial.oob().administrative_parent(id)
    );
}

#[test]
fn organisation_rechecks_scheduled_proposals_and_resets_on_actor_change() {
    let mut world = national_fixture();
    show(&mut world, HudDetails::Assignment);
    press(&mut world, All);
    press(&mut world, Create(CreateCorps));
    assert!(world.resource::<PersonnelUi>().manager.review.is_some());
    let cmd = GameCommand::CreateCorps {
        issuing_faction: FactionId::SideA,
        subordinate_formations: vec![FormationId::new(110), FormationId::new(130)],
    };
    world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&cmd)
        .unwrap();
    let changed = world.resource::<SimulationResource>().state().clone();
    press(&mut world, Confirm);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &changed);
    assert!(!world.resource::<PersonnelUi>().feedback.is_empty());
    reset_controlled_faction(&mut world);
    assert_eq!(world.resource::<PersonnelUi>(), &PersonnelUi::default());
}

fn army_fixture(count: usize) -> (World, FormationId, Vec<FormationId>) {
    let mut world = national_fixture();
    let simulation = world.resource::<SimulationResource>();
    let sources = simulation
        .state()
        .independent_commands(simulation.controlled_country())
        .iter()
        .map(|row| row.formation)
        .filter(|id| *id != FormationId::new(140))
        .take(count)
        .collect();
    let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army,
        corps,
        ..
    }) = world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: sources,
        })
        .unwrap()
    else {
        panic!("valid Army creation")
    };
    show(&mut world, HudDetails::Assignment);
    (world, army, corps)
}

#[test]
fn organisation_card_routes_army_to_smallest_corps_and_reviews_player_alternative() {
    use reinforcement::Choice;
    let (mut world, army, mut corps) = army_fixture(4);
    let before = world.resource::<SimulationResource>().state().clone();
    let source = FormationId::new(140);
    assert_eq!(corps.len(), 2);
    corps.sort_by_key(|&id| (reinforcement::size(&before, id), id));
    assert_eq!(reinforcement::size(&before, army), 25);
    assert!(independent_row_entity(&mut world, source).is_some());
    press(&mut world, Pick(Independent(0)));
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(source)
    );
    assert!(propose_card_assignment(&mut world, army));
    show(&mut world, HudDetails::Assignment);
    assert!(!wide_organisation(&world));
    let first = destination_row_entity(&mut world, corps[0]).unwrap();
    assert_eq!(
        world.get::<Action>(first),
        Some(&Action::Manage(Choose(Choice::Corps(0))))
    );
    assert!(country_labels(&mut world).contains("25 to 34 Bn"));
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(source)
    );
    assert!(manager::cancel(&mut world));
    assert!(destination_row_entity(&mut world, corps[0]).is_none());
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(source)
    );
    assert!(propose_card_assignment(&mut world, army));
    show(&mut world, HudDetails::Assignment);
    press(&mut world, Choose(Choice::Corps(1)));
    let review = world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap();
    assert!(
        review
            .description
            .title
            .contains(reinforcement::name(&before, corps[1]))
    );
    assert!(review.description.scope.contains("25 to 34 Bn"));
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(&before, world.resource::<SimulationResource>().state());
    press(&mut world, Confirm);
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    update(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(reinforcement::size(state, army), 34);
    assert_eq!(
        state
            .oob()
            .effective_parent(source, state.clock().elapsed())
            .unwrap()
            .id(),
        corps[1]
    );
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(source)
    );
    assert!(
        world
            .resource::<PersonnelUi>()
            .feedback
            .contains("now reports")
    );
}

#[test]
fn organisation_creation_review_requires_the_current_sources() {
    for action in [FormArmy, CreateCorps] {
        let mut world = national_fixture();
        open_organisation(&mut world, Some(action));
        show(&mut world, HudDetails::Assignment);
        press(&mut world, All);
        press(&mut world, Create(action));
        assert!(world.resource::<PersonnelUi>().manager.review.is_some());
        show(&mut world, HudDetails::Selection);
        world.resource_mut::<FormationSelection>().clear();
        show(&mut world, HudDetails::Assignment);
        confirm_review(&mut world);
        assert!(world.resource::<CommandQueue>().is_empty());
        assert!(
            world
                .resource::<PersonnelUi>()
                .feedback
                .contains("Selection changed")
        );
    }
}

#[test]
fn organisation_additional_corps_review_cannot_reuse_old_sources() {
    let (mut world, army, _) = army_fixture(3);
    press(&mut world, All);
    assert!(propose_card_assignment(&mut world, army));
    show(&mut world, HudDetails::Assignment);
    press(&mut world, Choose(reinforcement::Choice::Create));
    assert!(world.resource::<PersonnelUi>().manager.review.is_some());
    world.resource_mut::<FormationSelection>().select(army);
    confirm_review(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert!(
        world
            .resource::<PersonnelUi>()
            .feedback
            .contains("Selection changed")
    );
}

#[test]
fn organisation_review_cannot_submit_previous_selection_after_switching_panels() {
    let (mut world, army, corps) = army_fixture(4);
    press(&mut world, Pick(Independent(0)));
    assert!(propose_card_assignment(&mut world, corps[0]));
    assert!(world.resource::<PersonnelUi>().manager.review.is_some());
    show(&mut world, HudDetails::Selection);
    world.resource_mut::<FormationSelection>().select(army);
    show(&mut world, HudDetails::Assignment);
    confirm_review(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert!(
        world
            .resource::<PersonnelUi>()
            .feedback
            .contains("Selection changed")
    );
}

#[test]
fn organisation_invalid_card_replaces_any_hidden_confirmation_or_chooser() {
    let (mut world, army, corps) = army_fixture(4);
    press(&mut world, Pick(Independent(0)));
    let before = world.resource::<SimulationResource>().state().clone();
    for target in [corps[0], army] {
        assert!(propose_card_assignment(&mut world, target));
        let manager = &world.resource::<PersonnelUi>().manager;
        assert!(manager.review.is_some() || manager.chooser.is_some());
        show(&mut world, HudDetails::Selection);
        assert!(propose_card_assignment(&mut world, FormationId::new(110)));
        let ui = world.resource::<PersonnelUi>();
        assert!(ui.manager.review.is_none() && ui.manager.chooser.is_none());
        assert!(!ui.feedback.is_empty());
        confirm_review(&mut world);
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(&before, world.resource::<SimulationResource>().state());
    }
}

#[test]
fn organisation_additional_corps_creation_is_separate_and_stale_chooser_cannot_transfer() {
    let (mut world, army, corps) = army_fixture(3);
    press(&mut world, All);
    assert_eq!(world.resource::<FormationSelection>().iter().len(), 2);
    assert!(propose_card_assignment(&mut world, army));
    show(&mut world, HudDetails::Assignment);
    press(&mut world, Choose(reinforcement::Choice::Create));
    let review = world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap();
    assert!(review.description.title.contains("Corps"));
    assert!(world.resource::<CommandQueue>().is_empty());
    press(&mut world, Cancel);
    assert!(propose_card_assignment(&mut world, army));
    show(&mut world, HudDetails::Assignment);
    let simulation = world.resource::<SimulationResource>();
    let first = world
        .resource::<FormationSelection>()
        .iter()
        .next()
        .unwrap();
    let transfer = simulation
        .state()
        .preview_command_transfer(simulation.controlled_country(), &[first], Some(corps[0]))
        .unwrap();
    world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&transfer)
        .unwrap();
    press(&mut world, Choose(reinforcement::Choice::Corps(0)));
    let ui = world.resource::<PersonnelUi>();
    assert!(ui.manager.chooser.is_none() && ui.manager.review.is_none());
    assert!(ui.feedback.contains("changed"));
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn organisation_clear_and_ambiguous_physical_selection_never_propose_an_assignment() {
    let (mut world, army, _) = army_fixture(4);
    press(&mut world, All);
    press(&mut world, Clear);
    assert!(world.resource::<FormationSelection>().is_empty());
    assert!(!propose_card_assignment(&mut world, army));
    press(&mut world, Pick(Independent(0)));
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(1001), FactionId::SideA, false);
    assert!(!propose_card_assignment(&mut world, army));
    assert!(world.resource::<CommandQueue>().is_empty());
    let state = world.resource::<SimulationResource>().state();
    let reason = assignment_reason(
        state,
        &ech_sim::CommandAssignmentRejection::FrontLineConflict(army),
    );
    assert!(reason.contains(reinforcement::name(state, army)));
    assert!(!reason.contains(&army.to_string()));
}

fn admit_review(world: &mut World) {
    assert!(world.resource::<PersonnelUi>().manager.review.is_some());
    assert!(world.resource::<CommandQueue>().is_empty());
    press(world, Confirm);
    assert!(!world.resource::<CommandQueue>().is_empty());
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    update(world);
}

#[test]
fn organisation_specialised_last_corps_retention_disband_and_selection_cleanup() {
    for retain in [false, true] {
        let (mut world, home, corps) = army_fixture(2);
        assert_eq!(corps.len(), 1);
        let unit = UnitId::new(1001);
        let source = corps[0];
        let hq = world
            .resource::<SimulationResource>()
            .state()
            .oob()
            .formation(home)
            .unwrap()
            .hq_unit()
            .unwrap();
        let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
            army: receiver,
            ..
        }) = world
            .resource_mut::<SimulationResource>()
            .apply_player_command(&GameCommand::FormArmy {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(140)],
            })
            .unwrap()
        else {
            panic!("valid receiving Army")
        };
        if retain {
            world.resource_mut::<FormationSelection>().select(home);
            show(&mut world, HudDetails::Assignment);
            press(&mut world, Duty(handoff::Duty::RetainCommand));
            admit_review(&mut world);
        }
        world.resource_mut::<FormationSelection>().select(source);
        show(&mut world, HudDetails::Assignment);
        press(&mut world, Assign);
        let slot = world
            .resource::<PersonnelUi>()
            .manager
            .tree
            .iter()
            .position(|(id, _, _)| *id == receiver)
            .unwrap();
        manager::click_row(&mut world, Tree(slot), false, false);
        show(&mut world, HudDetails::Assignment);
        let review = world
            .resource::<PersonnelUi>()
            .manager
            .review
            .as_ref()
            .unwrap();
        assert!(review.description.impact.contains("last report"));
        admit_review(&mut world);
        let sim = world.resource::<SimulationResource>();
        let state = sim.state();
        assert_eq!(
            state
                .oob()
                .effective_parent(source, state.clock().elapsed())
                .unwrap()
                .id(),
            receiver
        );
        assert_eq!(state.oob().formation(home).unwrap().is_active(), retain);
        assert_eq!(state.unit(hq).unwrap().is_on_map(), retain);
        if retain {
            world.resource_mut::<FormationSelection>().select(home);
            show(&mut world, HudDetails::Assignment);
            press(&mut world, Duty(handoff::Duty::AllowDisband));
            admit_review(&mut world);
            press(&mut world, Duty(handoff::Duty::DisbandEmpty));
            admit_review(&mut world);
        }
        world
            .resource_mut::<FormationSelection>()
            .replace_commands(&[home, receiver], Some(home));
        world
            .resource_mut::<MapSelection>()
            .select_unit(unit, FactionId::SideA, false);
        world
            .resource_mut::<MapSelection>()
            .select_unit(hq, FactionId::SideA, true);
        world
            .run_system_once(crate::selection::reconcile_command_selection)
            .unwrap();
        assert_eq!(
            world.resource::<FormationSelection>().selected(),
            Some(receiver)
        );
        assert_eq!(
            world.resource::<MapSelection>().single_selected_unit(),
            Some(unit)
        );
        let state = world.resource::<SimulationResource>().state();
        assert_eq!(
            state.unit(hq).unwrap().disposition(),
            ech_sim::UnitDisposition::Disbanded
        );
        assert!(state.unit(unit).unwrap().is_on_map());
        world.resource_mut::<MapSelection>().clear_units();
        world.resource_mut::<FormationSelection>().select(source);
        show(&mut world, HudDetails::Assignment);
        let options = handoff::options(world.resource(), world.resource());
        assert!(!options.buttons.contains(&handoff::Duty::Organic));
    }
}

#[test]
fn organisation_specialised_retention_rechecks_selection_before_confirming() {
    let (mut world, army, corps) = army_fixture(4);
    world.resource_mut::<FormationSelection>().select(army);
    show(&mut world, HudDetails::Assignment);
    let initial = world.resource::<SimulationResource>().state().clone();
    press(&mut world, Duty(handoff::Duty::RetainCommand));
    assert_eq!(world.resource::<SimulationResource>().state(), &initial);
    assert!(world.resource::<CommandQueue>().is_empty());
    world.resource_mut::<FormationSelection>().select(corps[0]);
    press(&mut world, Confirm);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &initial);

    world.resource_mut::<FormationSelection>().select(army);
    show(&mut world, HudDetails::Assignment);
    press(&mut world, Duty(handoff::Duty::RetainCommand));
    admit_review(&mut world);
    assert!(
        world
            .resource::<SimulationResource>()
            .state()
            .command_retained(army)
    );
    assert!(
        world
            .resource::<PersonnelUi>()
            .feedback
            .contains("Retained")
    );
    press(&mut world, Duty(handoff::Duty::AllowDisband));
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert!(!state.command_retained(army));
    assert!(state.oob().formation(army).unwrap().is_active());
    assert!(state.can_disband_empty_command(army).is_err());
    assert!(state.units().eq(initial.units()));
}

#[test]
fn organisation_detaches_an_organic_corps_and_reviews_return() {
    let (mut world, army, corps) = army_fixture(4);
    let source = corps[0];
    let before = world.resource::<SimulationResource>().state().clone();
    assert_eq!(
        before.oob().administrative_parent(source).unwrap().id(),
        army
    );
    world.resource_mut::<FormationSelection>().select(source);
    show(&mut world, HudDetails::Assignment);
    press(&mut world, Duty(handoff::Duty::Detach));
    let review = &world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap()
        .description;
    assert!(review.title.contains("Make independent"));
    assert!(review.scope.contains("Immediate"));
    assert!(review.lines[0].contains(reinforcement::name(&before, army)));
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert!(
        state
            .oob()
            .effective_parent(source, state.clock().elapsed())
            .is_none()
    );
    assert_eq!(
        state.oob().administrative_parent(source).unwrap().id(),
        army
    );
    press(&mut world, Duty(handoff::Duty::Organic));
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(source, state.clock().elapsed())
            .unwrap()
            .id(),
        army
    );
    assert_eq!(state.units().len(), before.units().len());
}

#[test]
fn rapid_army_assignment_uses_one_admission_and_shortcut_respects_input_capture() {
    use crate::toolbar::ActiveMapTool;
    let (mut world, army, corps) = army_fixture(4);
    let source = FormationId::new(140);
    world.init_resource::<ButtonInput<MouseButton>>();
    world.init_resource::<rapid::Pending>();
    world.resource_mut::<FormationSelection>().select(source);
    let before = world.resource::<SimulationResource>().state().clone();
    rapid::request(&mut world, Some(army));
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<PersonnelUi>().manager.review.is_none());
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    let state = world.resource::<SimulationResource>().state();
    let assigned = state
        .oob()
        .effective_parent(source, state.clock().elapsed())
        .unwrap()
        .id();
    assert!(corps.contains(&assigned));
    assert!(before.units().eq(state.units()));
    for key in [
        KeyCode::ShiftLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::Escape,
    ] {
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(key);
        keys.press(KeyCode::KeyU);
        rapid::route(&mut world);
        assert!(world.resource::<CommandQueue>().is_empty());
    }
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(KeyCode::KeyU);
    world
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(true);
    rapid::route(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    world
        .resource_mut::<UiInputCapture>()
        .set_browser_keyboard(false);
    world.insert_resource(ActiveMapTool::FrontLineDraw);
    rapid::route(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    world.insert_resource(ActiveMapTool::None);
    rapid::route(&mut world);
    world
        .run_system_once(crate::clock::apply_queued_commands)
        .unwrap();
    let state = world.resource::<SimulationResource>().state();
    assert!(
        state
            .oob()
            .effective_parent(source, state.clock().elapsed())
            .is_none()
    );
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        Some(source)
    );
    assert!(before.units().eq(state.units()));
}

#[test]
fn army_group_creation_and_explicit_rapid_independence_keep_subordinate_rosters() {
    let (mut world, army, corps) = army_fixture(4);
    let faction = FactionId::SideA;
    let source = FormationId::new(140);
    let ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
        army: incoming,
        ..
    }) = world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&GameCommand::FormArmy {
            issuing_faction: faction,
            subordinate_formations: vec![source],
        })
        .unwrap()
    else {
        panic!("valid incoming Army");
    };
    world.resource_mut::<FormationSelection>().select(army);
    let before = world.resource::<SimulationResource>().state().clone();
    open_organisation(&mut world, Some(FormArmyGroup));
    show(&mut world, HudDetails::Assignment);
    let review = world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap();
    assert!(review.description.scope.contains("1 Army"));
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    let group = state
        .oob()
        .effective_parent(army, state.clock().elapsed())
        .unwrap()
        .id();
    assert_eq!(
        state.oob().formation(group).unwrap().kind(),
        FormationKind::ArmyGroup
    );
    assert_eq!(
        state
            .oob()
            .effective_children(army, state.clock().elapsed())
            .iter()
            .map(|f| f.id())
            .collect::<Vec<_>>(),
        corps
    );
    for unit in before.units() {
        assert_eq!(state.unit(unit.id()).unwrap().position(), unit.position());
    }
    let after = state.clone();
    world.resource_mut::<FormationSelection>().select(incoming);
    // Drive the same completed Ctrl + right press/release route used for the
    // physical HQ counter. Published hover identifies the exact live group HQ.
    world.init_resource::<ButtonInput<MouseButton>>();
    world.init_resource::<rapid::Pending>();
    let point = Vec2::new(900., 300.);
    world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(&mut world)
        .unwrap()
        .set_cursor_position(Some(point));
    let hq = world
        .resource::<SimulationResource>()
        .state()
        .oob()
        .formation(group)
        .unwrap()
        .hq_unit()
        .unwrap();
    world.insert_resource(crate::units::micro_stacks::MicroCounterHover {
        unit: Some(hq),
        rect: Some(Rect::from_center_size(point, Vec2::splat(36.))),
        ..default()
    });
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ControlLeft);
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    rapid::route(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.release(MouseButton::Right);
    }
    rapid::route(&mut world);
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    if world.resource::<PersonnelUi>().manager.review.is_some() {
        admit_review(&mut world);
    } else {
        world
            .run_system_once(crate::clock::apply_queued_commands)
            .unwrap();
    }
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(incoming, state.clock().elapsed())
            .unwrap()
            .id(),
        group
    );
    assert!(state.units().eq(after.units()));
    let attached = state.clone();
    rapid::request(&mut world, Some(group));
    assert!(world.resource::<CommandQueue>().is_empty());
    assert!(world.resource::<PersonnelUi>().manager.review.is_none());
    assert_eq!(world.resource::<SimulationResource>().state(), &attached);
    assert!(
        CommandShortcut::choices(world.resource(), incoming)
            .contains(&Some(CommandShortcut::Independent(group)))
    );
    rapid::request(&mut world, None);
    if world.resource::<PersonnelUi>().manager.review.is_some() {
        admit_review(&mut world);
    } else {
        world
            .run_system_once(crate::clock::apply_queued_commands)
            .unwrap();
    }
    let state = world.resource::<SimulationResource>().state();
    assert!(
        state
            .oob()
            .effective_parent(incoming, state.clock().elapsed())
            .is_none()
    );
    assert!(state.units().eq(attached.units()));
}

#[test]
fn rapid_batch_displays_pinned_allocations_and_waits_for_confirmation() {
    let (mut world, army, corps) = army_fixture(2);
    let ids = [FormationId::new(130), FormationId::new(140)];
    world
        .resource_mut::<FormationSelection>()
        .replace_commands(&ids, None);
    let before = world.resource::<SimulationResource>().state().clone();
    rapid::request(&mut world, Some(army));
    let ui = world.resource::<PersonnelUi>();
    let review = ui.manager.review.as_ref().expect("batch review");
    assert_eq!(review.description.lines.len(), 2);
    for row in &review.description.lines {
        assert!(
            corps
                .iter()
                .any(|id| row.contains(reinforcement::name(&before, *id)))
        );
    }
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
    world.resource_mut::<FormationSelection>().select(ids[0]);
    confirm_review(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
}

#[test]
fn organisation_detach_and_return_one_physical_battalion_via_organise() {
    use crate::command_tray::{self, CommandTray};
    let (mut world, _, _) = army_fixture(4);
    world.init_resource::<CommandTray>();
    let before = world.resource::<SimulationResource>().state().clone();
    let units = before.effective_operational_manoeuvre_battalion_ids(FormationId::new(140));
    let unit = *units.last().unwrap();
    let leaf = before
        .oob()
        .battalion_formation_for_unit(unit)
        .unwrap()
        .id();
    let home = before.oob().administrative_parent(leaf).unwrap().id();
    command_tray::open(&mut world, None);
    assert!(!command_tray::contains(&world, leaf));
    command_tray::open(&mut world, Some(home));
    assert!(command_tray::contains(&world, leaf));
    world
        .resource_mut::<MapSelection>()
        .select_unit(unit, FactionId::SideA, false);
    open_organisation(&mut world, None);
    show(&mut world, HudDetails::Assignment);
    assert_eq!(handoff::sources(&world), [leaf]);
    assert!(
        handoff::options(world.resource(), world.resource())
            .buttons
            .contains(&handoff::Duty::Detach)
    );
    press(&mut world, Duty(handoff::Duty::Detach));
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    admit_review(&mut world);
    command_tray::open(&mut world, None);
    assert!(command_tray::contains(&world, leaf));
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(state.oob().administrative_parent(leaf).unwrap().id(), home);
    assert_eq!(state.unit(unit), before.unit(unit));
    for sibling in units.iter().copied().filter(|u| *u != unit) {
        assert_eq!(state.unit(sibling), before.unit(sibling));
    }
    assert!(
        handoff::options(world.resource(), world.resource())
            .buttons
            .contains(&handoff::Duty::Organic)
    );
    press(&mut world, Duty(handoff::Duty::Organic));
    admit_review(&mut world);
    command_tray::open(&mut world, None);
    assert!(!command_tray::contains(&world, leaf));
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(leaf, state.clock().elapsed())
            .unwrap()
            .id(),
        home
    );
    assert_eq!(state.unit(unit), before.unit(unit));
}

#[test]
fn organisation_inspector_handoff_pins_selection_and_rechecks_membership() {
    let (mut world, _, _) = army_fixture(4);
    let before = world.resource::<SimulationResource>().state().clone();
    let units = before.effective_operational_manoeuvre_battalion_ids(FormationId::new(140));
    let unit = units[8];
    let leaf = before
        .oob()
        .battalion_formation_for_unit(unit)
        .unwrap()
        .id();
    let expected = inspector_handoff(world.resource(), unit).unwrap();
    assert_eq!(expected.label(), "Detach to independence");
    let other = before
        .oob()
        .battalion_formation_for_unit(units[1])
        .unwrap()
        .id();
    assignment::select_command(&mut world, other);
    review_inspector_handoff(&mut world, expected);
    assert!(world.resource::<PersonnelUi>().manager.review.is_none());
    assignment::select_command(&mut world, leaf);
    review_inspector_handoff(&mut world, expected);
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
    show(&mut world, HudDetails::Assignment);
    admit_review(&mut world);
    review_inspector_handoff(&mut world, expected);
    assert!(world.resource::<PersonnelUi>().manager.review.is_none());
    let back = inspector_handoff(world.resource(), unit).unwrap();
    assert_eq!(back.label(), "Return to organic command");
    review_inspector_handoff(&mut world, back);
    show(&mut world, HudDetails::Assignment);
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(leaf, state.clock().elapsed())
            .unwrap()
            .id(),
        before.oob().administrative_parent(leaf).unwrap().id()
    );
    assert_eq!(state.unit(unit), before.unit(unit));
}

#[test]
fn organisation_single_battalion_card_and_organic_return_use_the_same_physical_unit() {
    let (mut world, _, corps) = army_fixture(4);
    let before = world.resource::<SimulationResource>().state().clone();
    let units = before.effective_operational_manoeuvre_battalion_ids(FormationId::new(140));
    let unit = units[0];
    let leaf = before
        .oob()
        .battalion_formation_for_unit(unit)
        .unwrap()
        .id();
    let home = before.oob().administrative_parent(leaf).unwrap().id();
    let target = corps[0];
    assignment::select_command(&mut world, leaf);
    show(&mut world, HudDetails::Assignment);
    assert!(world.resource::<FormationSelection>().is_empty());
    assert_eq!(handoff::sources(&world), [leaf]);
    assert!(propose_card_assignment(&mut world, target));
    let proposal = &world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap()
        .description;
    assert!(proposal.scope.contains("1 Bn"));
    assert!(
        proposal
            .title
            .contains(reinforcement::name(&before, target))
    );
    // Replacing a physical selection leaves the previous review unusable.
    world
        .resource_mut::<MapSelection>()
        .select_unit(units[1], FactionId::SideA, false);
    confirm_review(&mut world);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assignment::select_command(&mut world, leaf);
    show(&mut world, HudDetails::Assignment);
    assert!(propose_card_assignment(&mut world, target));
    update(&mut world);
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(leaf, state.clock().elapsed())
            .unwrap()
            .id(),
        target
    );
    assert_eq!(state.oob().administrative_parent(leaf).unwrap().id(), home);
    assert_eq!(
        world.resource::<MapSelection>().single_selected_unit(),
        Some(unit)
    );
    press(&mut world, Duty(handoff::Duty::Organic));
    admit_review(&mut world);
    let state = world.resource::<SimulationResource>().state();
    assert_eq!(
        state
            .oob()
            .effective_parent(leaf, state.clock().elapsed())
            .unwrap()
            .id(),
        home
    );
    assert_eq!(state.units().len(), before.units().len());
    assert_eq!(
        state.unit(unit).unwrap().position(),
        before.unit(unit).unwrap().position()
    );
}

#[test]
fn retained_corps_march_is_reachable_from_organise_and_pins_the_real_owner() {
    let (mut world, _, corps) = army_fixture(2);
    let owner = corps[0];
    let edges = crate::frontline::army_sectors::verification_frontage(
        world.resource::<SimulationResource>().state(),
    );
    let result = world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: owner,
            edges,
        })
        .unwrap();
    assert!(matches!(
        result,
        ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created { .. })
    ));
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    let subordinate = state
        .oob()
        .effective_children(owner, state.clock().elapsed())
        .into_iter()
        .find(|record| state.operation_source_for(record.id()).is_some())
        .unwrap()
        .id();
    let review = [(-7, 6), (-5, 1), (-3, 4)]
        .into_iter()
        .find_map(|(q, r)| {
            let hq_destination = ech_core::MicroHexCoord::new(q, r);
            state
                .preview_player_march(
                    ech_sim::RelocationRequest {
                        issuing_faction: FactionId::SideA,
                        formation: owner,
                        hq_destination,
                        facing: state
                            .automatic_march_facing(owner, FactionId::SideA, hq_destination, false)
                            .ok()?,
                    },
                    false,
                )
                .ok()
                .filter(|review| review.march.excluded.is_empty())
        })
        .expect("Corps can assemble in rear friendly terrain");
    let result = world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&review.command())
        .unwrap();
    let ech_sim::CommandResult::FormationRelocation(ech_sim::RelocationCommandResult::Accepted {
        plan_id,
    }) = result
    else {
        panic!("March refused: {result:?}");
    };
    let before = world.resource::<SimulationResource>().state().clone();
    for id in [owner, subordinate] {
        world.resource_mut::<FormationSelection>().select(id);
        show(&mut world, HudDetails::Assignment);
        let options = handoff::options(world.resource(), world.resource());
        assert!(options.buttons.contains(&handoff::Duty::ReviewMarch));
        assert!(options.detail.contains("Cancel move"));
        assert_eq!(
            handoff::blocking_march(world.resource::<SimulationResource>().state(), &[id]),
            Some(plan_id)
        );
        // A subordinate's explicit frontage command cannot release a higher
        // shared march. The real march owner is reachable through Review.
        assert!(!options.buttons.contains(&handoff::Duty::ResumeFrontage));
    }
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
}

#[test]
fn report_only_review_explains_compatible_march_and_cancel_remains_read_only() {
    let (mut world, _, corps) = army_fixture(2);
    let formation = FormationId::new(140);
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    let target = state
        .oob()
        .formation(formation)
        .and_then(ech_sim::FormationRecord::hq_unit)
        .and_then(|hq| state.unit(hq))
        .unwrap()
        .position();
    let review = state
        .preview_player_march(
            ech_sim::RelocationRequest {
                issuing_faction: FactionId::SideA,
                formation,
                hq_destination: target,
                facing: state
                    .automatic_march_facing(formation, FactionId::SideA, target, false)
                    .unwrap(),
            },
            false,
        )
        .unwrap();
    let result = world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&review.command())
        .unwrap();
    assert!(matches!(
        result,
        ech_sim::CommandResult::FormationRelocation(
            ech_sim::RelocationCommandResult::Accepted { .. }
        )
    ));
    let sim = world.resource::<SimulationResource>();
    let preview = sim
        .state()
        .preview_handoff(
            sim.controlled_country(),
            &[formation],
            ech_sim::HandoffAction::ReportTo(corps[0]),
        )
        .unwrap();
    assert!(preview.waiting.is_none());
    assert!(preview.duties.relocation > 0);
    let before = sim.state().clone();
    world.resource_mut::<FormationSelection>().select(formation);
    show(&mut world, HudDetails::Assignment);
    review_command(&mut world, preview.command());
    let briefing = &world
        .resource::<PersonnelUi>()
        .manager
        .review
        .as_ref()
        .unwrap()
        .description;
    assert!(
        briefing
            .impact
            .contains("Compatible marches and assembly holds continue")
    );
    assert!(briefing.impact.contains("Membership only"));
    show(&mut world, HudDetails::Assignment);
    press(&mut world, Cancel);
    assert_eq!(world.resource::<SimulationResource>().state(), &before);
    assert!(world.resource::<CommandQueue>().is_empty());
}
