//! Opt-in Free Play route using rendered controls, sampled map strokes and
//! normal command admission. Drive ticks directly while the real-time driver
//! is paused. Use a queued manual advance for predictable battle inspection.
use super::*;
use crate::{
    operational_ui::{FormationSelection, dossier::Page},
    simulation::CommandQueue,
    toolbar::ToolbarAction as A,
};
use ech_core::MicroHexCoord;
use ech_sim::HexDirection;
use ech_sim::{FormationId, FormationKind, FrontLineEdge, OffensiveExecutionPhase as Phase};

#[derive(Resource, Default)]
struct RoomRun {
    directory: PathBuf,
    frame: u32,
    step: u8,
    army: Option<FormationId>,
    press: Option<Vec2>,
    release: Option<Vec2>,
    snapshot: String,
    waiting: u32,
}

pub(super) fn install(app: &mut App) {
    let Some(directory) = std::env::var_os("ECH_ROOM_CAPTURE") else {
        return;
    };
    assert!(
        std::env::var_os("ECH_SAVE_DIRECTORY").is_some()
            && std::env::var_os("ECH_HUD_PREFS_DIRECTORY").is_some()
    );
    app.insert_resource(RoomRun {
        directory: directory.into(),
        ..default()
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_systems(
        PreUpdate,
        input
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    )
    .add_systems(Last, route);
}

fn input(
    mut probe: ResMut<RoomRun>,
    mut windows: Query<&mut Window>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    let click = probe.press.take();
    let release = probe.release.take();
    probe.release = click;
    for mut window in &mut windows {
        window
            .bypass_change_detection()
            .set_physical_cursor_position(click.or(release).map(|p| p.as_dvec2()));
    }
    mouse.clear();
    if click.is_some() {
        mouse.press(MouseButton::Left);
    } else if release.is_some() {
        mouse.release(MouseButton::Left);
    }
}

fn snap(world: &mut World, title: &str) {
    let path = world
        .resource::<RoomRun>()
        .directory
        .join(format!("{title}.ppm"));
    crate::hud_probe::save_screenshot(world, path);
}
fn click(world: &mut World, button: Entity) {
    assert!(crate::hud_probe::rendered_entity(world, button));
    let point = world
        .get::<UiGlobalTransform>(button)
        .unwrap()
        .affine()
        .translation;
    world.resource_mut::<RoomRun>().press = Some(point);
}
fn press(world: &mut World, action: A) -> bool {
    let id = world
        .query::<(Entity, &A)>()
        .iter(world)
        .find_map(|(e, a)| (*a == action).then_some(e))
        .unwrap();
    if crate::hud_probe::rendered_entity(world, id) {
        click(world, id);
        return true;
    }
    let hud = world.resource::<HudLayout>();
    let input = world.get::<UiButtonEnabled>(id).map(|e| e.0);
    let state = world.resource::<crate::toolbar::ToolbarState>().context();
    let pos = world
        .get::<UiGlobalTransform>(id)
        .unwrap()
        .affine()
        .translation;
    let visible = world.get::<InheritedVisibility>(id).unwrap().get();
    eprintln!(
        "Waiting on {action:?} enabled={input:?} inherited={visible} at {pos:?}, {state:?} {:?}",
        hud.details()
    );
    if let Some(area) = hud.rect(HudPanel::Operations) {
        for (panel, mut scroll) in world
            .query::<(&HudPanel, &mut ScrollPosition)>()
            .iter_mut(world)
        {
            if *panel == HudPanel::Operations {
                scroll.y = (scroll.y + pos.y - area.center().y).max(0.);
            }
        }
    }
    false
}
fn state(world: &World) -> &ech_sim::GameState {
    world.resource::<SimulationResource>().state()
}
fn active_army(world: &World) -> FormationId {
    world.resource::<RoomRun>().army.unwrap()
}
fn plan(world: &World) -> &ech_sim::OffensivePlan {
    let s = state(world);
    s.offensive_plan_for_source(
        s.front_line_order_for_formation(active_army(world))
            .unwrap()
            .id(),
    )
    .unwrap()
}
fn child(world: &World) -> FormationId {
    let s = state(world);
    s.oob()
        .effective_children(active_army(world), s.clock().elapsed())
        .iter()
        .map(|f| f.id())
        .min()
        .unwrap()
}
fn tick(world: &mut World, number: usize) {
    for _ in 0..number {
        world
            .resource_mut::<SimulationResource>()
            .advance_one_tick();
    }
}

fn route(world: &mut World) {
    if session::active_scenario(world) != Some(session::Scenario::ItalyFreePlay) {
        return;
    }
    let mut run = world.resource_mut::<RoomRun>();
    run.frame += 1;
    assert!(run.frame < 1600, "room probe timed out");
    if !run.frame.is_multiple_of(7) {
        return;
    }
    let step = run.step;
    run.waiting += 1;
    assert!(run.waiting <= 24, "room probe blocked at {step}");
    let resource = StrategicControl::Resource;
    let mut next = true;
    match step {
        0 => {
            let mut w = world.query::<&mut Window>().single_mut(world).unwrap();
            w.resizable = false;
            w.resolution.set_scale_factor_override(Some(1.));
            let width = std::env::var("ECH_STRATEGIC_WIDTH")
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(1920);
            assert!(matches!(width, 1280 | 1920 | 2560));
            w.resolution.set(width as f32, width as f32 * 9. / 16.);
        }
        1 => {
            assert_eq!(state(world).clock().elapsed().value(), 0);
            open(world, resource(ResourceKind::Manpower));
        }
        2 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Personnel));
            open(
                world,
                StrategicControl::Notification(NotificationKind::IndependentCommands),
            );
        }
        3..=5 => {
            if step == 5 {
                snap(world, "01-army-preview");
            }
            next = commands::room_army_step(world, step - 3);
        }
        6 => {
            let army = state(world)
                .oob()
                .formations()
                .find(|f| f.kind() == FormationKind::Army)
                .unwrap();
            let name = format!("{} command card", army.technical_label());
            let id = army.id();
            assert_eq!(
                state(world)
                    .oob()
                    .effective_children(id, state(world).clock().elapsed())
                    .len(),
                2
            );
            world.resource_mut::<RoomRun>().army = Some(id);
            let card = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .find_map(|(entity, n)| (n.as_str() == name).then_some(entity))
                .unwrap();
            click(world, card);
        }
        7..=9 => {
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(active_army(world))
            );
            let hud = world.resource::<HudLayout>();
            assert!(hud.visible(HudPanel::Inspector));
            assert_ne!(hud.visible(HudPanel::Oob), hud.narrow());
            assert_eq!(
                crate::operational_ui::dossier::visible_page(world),
                Some(match step {
                    7 => Page::Overview,
                    8 => Page::Personnel,
                    _ => Page::Logistics,
                })
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            let (file, destination) = match step {
                7 => ("02-army", Page::Personnel),
                8 => ("03-personnel", Page::Logistics),
                _ => ("04-logistics", Page::Overview),
            };
            snap(world, file);
            let tab = world
                .query::<(Entity, &Page)>()
                .iter(world)
                .find_map(|(e, p)| (*p == destination).then_some(e))
                .unwrap();
            click(world, tab);
        }
        10 => next = press(world, A::Reserves),
        11 => next = press(world, A::ToggleReserveFormation),
        12 => {
            let held = state(world).reserve_formation(child(world)).unwrap();
            assert_eq!(held.owner, active_army(world));
            assert!(held.committed.is_empty());
            snap(world, "05-designated");
            next = press(world, A::FrontLine);
        }
        13 => {
            let edges = (-3..=0)
                .flat_map(|r| {
                    let cell = MicroHexCoord::new(0, r);
                    [
                        FrontLineEdge::new(
                            cell,
                            MicroHexCoord::new(1, r - 1),
                            HexDirection::NorthEast,
                        ),
                        FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
                    ]
                })
                .collect();
            world.resource_scope(|w, mut t: Mut<crate::frontline::FrontLineToolState>| {
                t.stage_frontline_stroke(state(w), edges);
            });
            let at = crate::offensive::world_cell(state(world), MicroHexCoord::new(0, -2)).unwrap();
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(at);
            if let Projection::Orthographic(proj) = &mut *world
                .query_filtered::<&mut Projection, With<Camera3d>>()
                .single_mut(world)
                .unwrap()
            {
                proj.scale = 0.68;
            }
        }
        14 => {
            snap(world, "06-front");
            next = press(world, A::ConfirmFrontLine);
        }
        15 => {
            let s = state(world);
            let line = s
                .front_line_order_for_formation(active_army(world))
                .unwrap();
            let d = s.army_delegation(line.id()).unwrap();
            assert_eq!(d.children.len(), 2);
            assert!(line.deployment().unit_ids().is_empty());
            for id in d.children.values() {
                assert!(s.front_line_order(*id).is_some());
            }
            snap(world, "07-sectors");
            next = press(world, A::OffensiveLine);
        }
        16 => {
            let path = (-3..=0)
                .map(|r| MicroHexCoord::new(2, r))
                .collect::<Vec<_>>();
            world.resource_scope(|w, mut t: Mut<crate::offensive::OffensiveTool>| {
                t.stage_offensive_stroke(state(w), &path)
            });
        }
        17 => {
            snap(world, "08-offensive-stroke");
            next = press(world, A::ConfirmOffensive);
        }
        18 => {
            assert_eq!(plan(world).execution.phase, Phase::Planned);
            next = press(world, A::AggressivePosture);
        }
        19 => {
            assert_eq!(
                plan(world).execution.posture,
                ech_sim::OffensivePosture::Aggressive
            );
            next = press(world, A::TenPercentReserve);
        }
        20 => {
            assert_eq!(
                plan(world).execution.reserve_policy,
                ech_sim::OffensiveReservePolicy::Percent10
            );
            snap(world, "09-plan");
            next = press(world, A::ExecuteOffensive);
        }
        21 => {
            assert_eq!(plan(world).execution.phase, Phase::Active);
            next = press(world, A::Reserves);
        }
        22 => next = press(world, A::CommitReserveFormation),
        23 => {
            let r = state(world).reserve_formation(child(world)).unwrap();
            assert!(!r.participants.is_empty() && r.participants == r.committed);
            snap(world, "10-committed");
            next = press(world, A::PlanSettings);
        }
        24 => tick(world, 4),
        25 => {
            snap(world, "11-execution");
            next = press(world, A::PauseOffensive);
        }
        26 => {
            assert_eq!(plan(world).execution.phase, Phase::Paused);
            let s = state(world);
            let army = s
                .front_line_order_for_formation(active_army(world))
                .unwrap();
            assert_eq!(
                s.army_delegation(army.id()).unwrap().child_objectives.len(),
                2
            );
            snap(world, "12-paused");
            next = press(world, A::InspectCorps);
        }
        27 => {
            assert_ne!(
                world.resource::<FormationSelection>().selected(),
                Some(active_army(world))
            );
            snap(world, "13-subordinate");
            next = press(world, A::ParentPlan);
        }
        28 => next = press(world, A::ResumeOffensive),
        29 => {
            // The short objective may end on empty terrain. Send an ordinary
            // manual advance through the queue to arrange a real battle.
            if world.resource::<RoomRun>().waiting == 1 {
                let s = state(world);
                let (distance, unit_id, destination) = s
                    .units()
                    .filter(|u| {
                        u.faction() == ech_sim::FactionId::SideA
                            && u.is_on_map()
                            && u.is_organised_combat_unit()
                    })
                    .flat_map(|u| {
                        s.units()
                            .filter(|v| {
                                v.faction() == ech_sim::FactionId::SideB
                                    && v.is_on_map()
                                    && v.is_organised_combat_unit()
                            })
                            .map(move |v| {
                                (u.position().distance_to(v.position()), u.id(), v.position())
                            })
                    })
                    .min_by_key(|(d, id, _)| (*d, *id))
                    .unwrap();
                eprintln!("Free Play manual advance over {distance} cells");
                world
                    .resource_mut::<CommandQueue>()
                    .push(ech_sim::GameCommand::IssueAdvanceTo {
                        unit_id,
                        destination,
                        append: false,
                    });
                return;
            }
            let mut battle = None;
            for _ in 0..600 {
                battle = state(world)
                    .combats()
                    .find(|c| c.status() == ech_sim::CombatStatus::Active)
                    .map(|c| c.id());
                if battle.is_some() {
                    break;
                }
                tick(world, 1);
            }
            world
                .resource_mut::<crate::combat::CombatPanelState>()
                .select(battle.expect("actual contact"));
            eprintln!(
                "Free Play contact at {}: {battle:?}",
                state(world).clock().elapsed().value()
            );
        }
        30 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Battle));
            snap(world, "14-contact");
            let hash = digest(world);
            world.resource_mut::<RoomRun>().snapshot = hash;
            save_load::open_save(world);
            save_load::probe_enter_save_name(world, "Command Room");
        }
        31 => save_load::probe_submit_save(world),
        32 if !save_load::probe_saved_notice(world) => return,
        32 => {
            save_load::probe_close_notice(world);
            save_load::open_load(world);
        }
        33 => next = save_load::probe_select_named_load(world, "Command Room"),
        34 => save_load::probe_submit_load(world),
        35 if !save_load::probe_loaded_notice(world) => return,
        35 => save_load::probe_close_notice(world),
        36 => {
            assert_eq!(digest(world), world.resource::<RoomRun>().snapshot);
            open(world, resource(ResourceKind::Country));
        }
        37 => next = commands::switch_to_b(world),
        _ => {
            assert_eq!(
                world.resource::<SimulationResource>().player_faction(),
                Some(ech_sim::FactionId::SideB)
            );
            eprintln!(
                "Project Echelon command room route passed through save, reload and control change."
            );
            world.write_message(AppExit::Success);
            return;
        }
    }
    if next {
        eprintln!("Room step {step} completed");
        let mut run = world.resource_mut::<RoomRun>();
        run.step += 1;
        run.waiting = 0;
    }
}
