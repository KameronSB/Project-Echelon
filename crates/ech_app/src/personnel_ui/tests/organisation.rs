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
