//! Rendered Free Play acceptance route. Driven only by the opt-in strategic HUD probe.
use super::*;

#[derive(Resource, Default)]
struct Route {
    army_checked: bool,
    drag_checked: bool,
    drag: Option<(Vec2, Vec2, u8)>,
    stage: u8,
    attempts: usize,
    original: Option<ech_sim::GameState>,
    after_assignment: Option<ech_sim::GameState>,
    parent: Option<FormationId>,
    original_revision: u64,
    original_count: usize,
}

/// Real framework pointer phases across the two visible lists. Keep the
/// gesture held long enough for the overlay to paint before releasing.
pub(crate) fn drag_input(world: &mut World) {
    let Some((start, end, phase)) = world.get_resource::<Route>().and_then(|r| r.drag) else {
        return;
    };
    let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
    window
        .bypass_change_detection()
        .set_physical_cursor_position(Some(if phase == 0 { start } else { end }.into()));
    let mut buttons = world.resource_mut::<ButtonInput<MouseButton>>();
    buttons.clear();
    if phase == 0 {
        buttons.press(MouseButton::Left);
    }
    if phase == 8 {
        buttons.release(MouseButton::Left);
    }
    world.resource_mut::<Route>().drag = (phase < 8).then_some((start, end, phase + 1));
}

fn rendered_row(world: &mut World, source: manager::Source) -> Vec2 {
    let entity = world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(e, a)| (*a == Action::Manage(manager::Control::Pick(source))).then_some(e))
        .unwrap();
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "unavailable drag row {source:?}"
    );
    world.get::<UiGlobalTransform>(entity).unwrap().translation
}

/// Requires a fully rendered button. Move its containing scroll face first if needed,
/// then allow the real layout and clipping passes to publish the resulting geometry.
fn reveal(world: &mut World, entity: Entity, panel: HudPanel) -> bool {
    if crate::hud_probe::rendered_entity(world, entity) {
        return true;
    }
    assert!(
        world
            .get::<UiButtonEnabled>(entity)
            .is_none_or(|enabled| enabled.0),
        "disabled {panel:?} action"
    );
    let area = world
        .resource::<HudLayout>()
        .rect(panel)
        .expect("visible scroll face");
    let scale = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor()
        * world.resource::<bevy::ui::UiScale>().0;
    let button_y = world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .translation
        .y
        / scale;
    let adjustment = button_y - area.center().y;
    for (role, mut scroll) in world
        .query::<(&HudPanel, &mut ScrollPosition)>()
        .iter_mut(world)
    {
        if *role == panel {
            scroll.y = (scroll.y + adjustment).max(0.);
        }
    }
    false
}

fn press(world: &mut World, panel: HudPanel, action: Action) -> bool {
    let entity = world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, item)| (*item == action).then_some(entity))
        .expect("retained command action");
    if !reveal(world, entity, panel) {
        return false;
    }
    world.entity_mut(entity).insert(Interaction::Pressed);
    interact(world);
    world.entity_mut(entity).insert(Interaction::None);
    true
}

/// Use the same retained roster, Army review and confirmation controls as
/// the player. A false result requests another frame after a scroll adjustment.
#[cfg(debug_assertions)]
pub(crate) fn room_army_step(world: &mut World, step: u8) -> bool {
    use manager::Control;
    let control = match step {
        0 => Control::All,
        1 => Control::Create(crate::hierarchy_input::HierarchyAction::FormArmy),
        2 => Control::Confirm,
        _ => return false,
    };
    press(world, HudPanel::Assignment, Action::Manage(control))
}

/// Switch via the retained country management control, including its scroll viewport.
pub(crate) fn switch_to_b(world: &mut World) -> bool {
    press(world, HudPanel::Personnel, Action::Switch(FactionId::SideB))
}

fn slot_for(world: &World, id: FormationId) -> usize {
    let ui = world.resource::<PersonnelUi>();
    ui.candidates
        .iter()
        .skip(ui.page * PAGE_SIZE)
        .take(PAGE_SIZE)
        .position(|row| row.0 == id)
        .expect("expected command on the filtered visible page")
}

fn assignment_panel(world: &mut World) {
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Assignment);
}

fn assert_located(world: &mut World, id: FormationId) {
    let state = world.resource::<SimulationResource>().state();
    let coord = state
        .oob()
        .formation(id)
        .and_then(ech_sim::FormationRecord::hq_unit)
        .and_then(|unit| state.unit(unit))
        .unwrap()
        .position();
    let xz = crate::map_layout::micro_hex_center_xz(coord);
    let height =
        crate::terrain::elevation_to_world_height(state.map().get(coord).unwrap().elevation());
    let anchor = Vec3::new(xz.x, height, xz.y);
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    let scale = world.resource::<bevy::ui::UiScale>().0;
    let point = camera.world_to_viewport(transform, anchor).unwrap() / scale;
    let viewport = camera.logical_viewport_rect().unwrap();
    assert!(Rect::from_corners(viewport.min / scale, viewport.max / scale).contains(point));
    let hud = world.resource::<HudLayout>();
    for panel in [
        HudPanel::DockHeader,
        HudPanel::Assignment,
        HudPanel::Toolbar,
        HudPanel::Strip,
        HudPanel::Feedback,
    ] {
        assert!(
            hud.rect(panel).is_none_or(|bounds| !bounds.contains(point)),
            "located HQ overlapped {panel:?} at {point:?}"
        );
    }
    assert!(
        world
            .resource::<crate::camera::CameraFocusRequest>()
            .0
            .is_none()
    );
}

/// Call once per settled layout interval. Returns true after exercising one country's
/// filters, formation selection, camera focus, hierarchy grouping and assignment receipts.
pub(crate) fn advance(world: &mut World) -> bool {
    world.init_resource::<Route>();
    let stage = world.resource::<Route>().stage;
    let simulation = world.resource::<SimulationResource>();
    let actor = simulation
        .player_faction()
        .expect("controlled Free Play actor");
    let country = simulation
        .strategic_country()
        .expect("authorised Free Play country");
    let base = if actor == FactionId::SideA { 0 } else { 100 };
    let first = FormationId::new(110 + base);
    let second = FormationId::new(130 + base);
    let child = FormationId::new(140 + base);
    let capture = |world: &mut World, name: &str| {
        if let Some(path) = std::env::var_os("ECH_STRATEGIC_CAPTURE") {
            crate::hud_probe::save_screenshot(
                world,
                std::path::PathBuf::from(path).join(format!("{name}.ppm")),
            );
        }
    };
    if stage == 0 && !world.resource::<Route>().army_checked {
        use manager::Control;
        let ui = world.resource::<PersonnelUi>();
        let action = if let Some(review) = &ui.manager.review {
            assert!(
                review.description.scope.contains("3 new")
                    && review.description.scope.contains("5 retained")
            );
            capture(world, "army-first");
            world.resource_mut::<Route>().army_checked = true;
            Control::Cancel
        } else if ui.marked.is_empty() {
            Control::All
        } else {
            Control::Create(crate::hierarchy_input::HierarchyAction::FormArmy)
        };
        assert!(press(world, HudPanel::Assignment, Action::Manage(action)));
        return false;
    }
    if stage == 12
        && !world.resource::<Route>().drag_checked
        && world.resource::<PersonnelUi>().manager.expanded
    {
        let ui = world.resource::<PersonnelUi>();
        let route = world.resource::<Route>();
        let parent = route.parent.unwrap();
        if let Some(review) = &ui.manager.review {
            assert!(
                review
                    .description
                    .lines
                    .iter()
                    .any(|s| s.contains("Organic parent stays"))
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            assert_eq!(
                simulation.state().operational_membership_revision(),
                route.original_revision
            );
            assert!(
                simulation
                    .state()
                    .oob()
                    .effective_parent(child, simulation.state().clock().elapsed())
                    .is_none()
            );
            capture(world, "drop-review");
            assert!(press(
                world,
                HudPanel::Assignment,
                Action::Manage(manager::Control::Cancel)
            ));
            world.resource_mut::<Route>().drag_checked = true;
        } else {
            assert!(route.drag.is_none());
            let slot = ui.manager.tree.iter().position(|r| r.0 == parent).unwrap();
            let index = slot_for(world, child);
            let start = rendered_row(world, manager::Source::Independent(index));
            let end = rendered_row(world, manager::Source::Tree(slot));
            let mut route = world.resource_mut::<Route>();
            assert!(route.attempts < 4, "drag should prepare a review");
            route.attempts += 1;
            route.drag = Some((start, end, 0));
        }
        return false;
    }
    if world.resource::<PersonnelUi>().manager.review.is_some() {
        capture(
            world,
            if stage == 11 {
                "review-creation"
            } else {
                "review-assignment"
            },
        );
        press(
            world,
            HudPanel::Assignment,
            Action::Manage(manager::Control::Confirm),
        );
        return false;
    }
    let done = match stage {
        0 => {
            let original = simulation.state().clone();
            assert!(world.resource::<HudLayout>().visible(HudPanel::Assignment));
            world.resource_mut::<Route>().original = Some(original);
            press(world, HudPanel::Assignment, Action::Echelon)
        }
        1 => {
            assert_eq!(
                world.resource::<PersonnelUi>().filter.echelon,
                Some(FormationKind::Division)
            );
            press(world, HudPanel::Assignment, Action::Status)
        }
        2 | 3 => press(world, HudPanel::Assignment, Action::Status),
        4 => {
            let slot = slot_for(world, first);
            press(world, HudPanel::Assignment, Action::Locate(slot))
        }
        5 => {
            assert_located(world, first);
            let slot = slot_for(world, first);
            press(world, HudPanel::Assignment, Action::Inspect(slot))
        }
        6 => {
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(first)
            );
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
            assert_eq!(
                Some(simulation.state()),
                world.resource::<Route>().original.as_ref()
            );
            assignment_panel(world);
            true
        }
        7 | 8 => {
            let slot = slot_for(world, if stage == 7 { first } else { second });
            if stage == 8 {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::ControlLeft);
            }
            let selected = press(
                world,
                HudPanel::Assignment,
                Action::Manage(manager::Control::Pick(manager::Source::Independent(slot))),
            );
            if stage == 8 {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .release(KeyCode::ControlLeft);
            }
            selected
        }
        9 => press(world, HudPanel::Assignment, Action::UseMarked),
        10 => {
            assert_eq!(
                world
                    .resource::<FormationSelection>()
                    .iter()
                    .collect::<Vec<_>>(),
                [first, second]
            );
            assert_eq!(
                Some(simulation.state()),
                world.resource::<Route>().original.as_ref()
            );
            let create = world
                .query::<(Entity, &crate::toolbar::ToolbarAction)>()
                .iter(world)
                .find_map(|(entity, action)| {
                    (*action == crate::toolbar::ToolbarAction::CreateCorps).then_some(entity)
                })
                .unwrap();
            if reveal(world, create, HudPanel::Toolbar) {
                crate::toolbar::press_rendered_hierarchy_button(world, create);
                true
            } else {
                false
            }
        }
        11 => {
            let state = simulation.state();
            let parent = state
                .oob()
                .effective_parent(first, state.clock().elapsed())
                .unwrap()
                .id();
            assert_eq!(
                state
                    .oob()
                    .effective_parent(second, state.clock().elapsed())
                    .unwrap()
                    .id(),
                parent
            );
            assert!(
                state
                    .country_command_parents(country, child)
                    .contains(&parent)
            );
            let count = state.independent_commands(country).len();
            let revision = state.operational_membership_revision();
            let mut route = world.resource_mut::<Route>();
            route.parent = Some(parent);
            route.original_count = count;
            route.original_revision = revision;
            assignment_panel(world);
            true
        }
        12 if !world.resource::<PersonnelUi>().manager.expanded => {
            press(
                world,
                HudPanel::Assignment,
                Action::Manage(manager::Control::Expand),
            );
            false
        }
        12 => {
            capture(world, "hierarchy");
            let slot = slot_for(world, child);
            press(world, HudPanel::Assignment, Action::Choose(slot))
        }
        13 => {
            let ui = world.resource::<PersonnelUi>();
            let parent = world.resource::<Route>().parent.unwrap();
            let slot = ui.parents.iter().position(|id| *id == parent).unwrap();
            assert!(slot < PAGE_SIZE);
            press(world, HudPanel::Assignment, Action::Parent(slot))
        }
        14 => {
            let state = simulation.state();
            let route = world.resource::<Route>();
            let parent = route.parent.unwrap();
            assert_eq!(
                state
                    .oob()
                    .effective_parent(child, state.clock().elapsed())
                    .unwrap()
                    .id(),
                parent
            );
            assert_eq!(
                state.independent_commands(country).len() + 1,
                route.original_count
            );
            assert!(
                world
                    .resource::<PersonnelUi>()
                    .candidates
                    .iter()
                    .all(|row| row.0 != child)
            );
            assert!(
                world
                    .resource::<PersonnelUi>()
                    .feedback
                    .contains("now reports")
            );
            let stale = GameCommand::AssignFormation {
                issuing_faction: actor,
                formation: child,
                parent,
                expected_membership_revision: route.original_revision,
            };
            let after = state.clone();
            world.resource_mut::<Route>().after_assignment = Some(after);
            for (panel, mut scroll) in world
                .query::<(&HudPanel, &mut ScrollPosition)>()
                .iter_mut(world)
            {
                if *panel == HudPanel::Assignment {
                    scroll.y = 0.;
                }
            }
            // Deliberately replay the previous preview through the normal boundary.
            world.resource_mut::<CommandQueue>().push(stale);
            true
        }
        15 => {
            let reason = ech_sim::CommandAssignmentRejection::StaleMembership.to_string();
            assert!(world.resource::<PersonnelUi>().feedback.contains(&reason));
            assert_eq!(
                Some(simulation.state()),
                world.resource::<Route>().after_assignment.as_ref()
            );
            let window = world.query::<&Window>().single(world).unwrap();
            let viewport = Vec2::new(
                window.physical_width() as f32,
                window.physical_height() as f32,
            );
            assert!(
                world
                    .query::<(
                        &Label,
                        &Text,
                        &InheritedVisibility,
                        &ComputedNode,
                        &UiGlobalTransform,
                        Option<&bevy::ui::CalculatedClip>
                    )>()
                    .iter(world)
                    .any(|(label, text, visible, node, transform, clip)| matches!(
                        label.0,
                        LabelKind::Feedback
                    ) && visible.get()
                        && text.contains(&reason)
                        && crate::ui_clipping::fully_visible(node, transform, clip, viewport)),
                "rendered assignment rejection reason"
            );
            world.remove_resource::<Route>();
            return true;
        }
        _ => unreachable!("bounded strategic command probe"),
    };
    let mut route = world.resource_mut::<Route>();
    if done {
        route.stage += 1;
        route.attempts = 0;
    } else {
        route.attempts += 1;
        assert!(
            route.attempts < 10,
            "command probe could not expose stage {stage}"
        );
    }
    false
}

pub(crate) fn factory_button(world: &mut World, add: bool) -> Entity {
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(e, a)| (*a == Action::SupplyFactory(add)).then_some(e))
        .unwrap()
}
