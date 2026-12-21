//! Continue the native Army creation route with reporting changes at a paused tick.
use super::*;
use crate::{
    command_cards::CorpsCommandCardCache,
    overview::{Overview, ViewOverride},
    units::micro_stacks::MicroCounterDiagnostics,
};

fn parent(world: &World, id: FormationId) -> Option<FormationId> {
    let state = game(world);
    state
        .oob()
        .effective_parent(id, state.clock().elapsed())
        .map(|r| r.id())
}

fn assign(world: &mut World, target: FormationId) {
    let card = command_cards::card_entity(world, target).expect("visible command portrait");
    click(world, card, MouseButton::Right, true);
}

pub(super) fn advance(world: &mut World, step: u8, side: FactionId) -> bool {
    let army = case::unique(game(world), side, FormationKind::Army);
    let division = case::roots(side)[4];
    let previous = world.resource::<Run>().destination;
    if step >= 17 {
        assert_selection(world, &[division]);
        if step <= 24 {
            assert_eq!(game(world).clock().elapsed().value(), 0);
        }
        assert!(world.resource::<CommandQueue>().is_empty());
    }
    match step {
        15 => open_roster(world),
        16 => return select_row(world, division, false),
        17 => {
            assert_eq!(parent(world, division), None);
            let snapshot = game(world).clone();
            world.resource_mut::<Run>().before = Some(snapshot);
            world.resource_mut::<Overview>().view_override = ViewOverride::Macro;
        }
        18 => {
            capture_frame(world, "rapid-01-ready");
            assign(world, army);
        }
        19 => {
            let chosen = parent(world, division).expect("Army allocated an existing Corps");
            assert_eq!(parent(world, chosen), Some(army));
            assert_eq!(case::battalions(game(world), army), 34);
            let other = game(world)
                .oob()
                .effective_children(army, game(world).clock().elapsed())
                .iter()
                .find(|r| r.id() != chosen)
                .unwrap()
                .id();
            world.resource_mut::<Run>().destination = Some(other);
            capture_frame(world, "rapid-02-allocated");
            world.resource_mut::<Overview>().view_override = ViewOverride::Formations;
            world.resource_scope(|world, mut cards: Mut<CorpsCommandCardCache>| {
                cards.expand_for_drag(army, world.resource());
            });
        }
        20 => {
            let target = previous.unwrap();
            if command_cards::card_entity(world, target).is_none() {
                world
                    .resource_mut::<CorpsCommandCardCache>()
                    .page_for_drag(true);
                return false;
            }
            assign(world, target);
        }
        21 => {
            assert_eq!(parent(world, division), previous);
            capture_frame(world, "rapid-03-transferred");
            world.resource_mut::<Run>().chord = Some(KeyCode::KeyU);
        }
        22 => {
            assert_eq!(parent(world, division), None);
            assert_eq!(case::battalions(game(world), army), 25);
            assert!(
                game(world)
                    .units()
                    .eq(world.resource::<Run>().before.as_ref().unwrap().units())
            );
            capture_frame(world, "rapid-04-independent");
            let hq = game(world)
                .oob()
                .formation(previous.unwrap())
                .unwrap()
                .hq_unit()
                .unwrap();
            let cell = game(world).unit(hq).unwrap().position();
            let focus = crate::offensive::world_cell(game(world), cell);
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 = focus;
            world.resource_mut::<Overview>().force_micro();
            world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
            for mut projection in world
                .query_filtered::<&mut Projection, With<Camera3d>>()
                .iter_mut(world)
            {
                if let Projection::Orthographic(p) = &mut *projection {
                    p.scale = 0.45;
                }
            }
            if world.resource::<HudLayout>().visible(HudPanel::Assignment) {
                click_label(world, "Panels");
            }
        }
        23 => {
            // A combined HQ face must never choose an arbitrary superior.
            let hq = game(world)
                .oob()
                .formation(previous.unwrap())
                .unwrap()
                .hq_unit()
                .unwrap();
            let block = world
                .resource::<MicroCounterDiagnostics>()
                .counters
                .iter()
                .find(|face| face.members.contains(&hq) && face.members.len() > 1);
            if let Some(block) = block {
                let point = physical_point(world, block.rect.center());
                click_at(world, point, MouseButton::Right, true);
            }
            capture_frame(world, "rapid-05-stack");
        }
        24 => {
            assert_eq!(parent(world, division), None);
            // A combined face now opens an explicit destination chooser.
            // Cancel through the rendered control before moving one HQ away.
            if crate::personnel_ui::overlap_open(world) {
                assert_eq!(
                    world.resource::<Run>().waiting,
                    1,
                    "Cancel left the chooser open"
                );
                let targets = crate::personnel_ui::overlap_targets(world);
                assert!(targets.len() > 1 && targets.contains(&previous.unwrap()));
                capture_frame(world, "rapid-05b-choices");
                click_label(world, "Cancel");
                return false;
            }
            // The Army can start with several command posts on one hex. Move
            // this physical HQ by an ordinary player order to expose its face.
            let hq = game(world)
                .oob()
                .formation(previous.unwrap())
                .unwrap()
                .hq_unit()
                .unwrap();
            let cell = game(world).unit(hq).unwrap().position();
            // Side B can start with every adjacent cell occupied.
            let destination = game(world)
                .map()
                .iter()
                .filter(|tile| {
                    let next = tile.coordinate();
                    tile.is_traversable()
                        && cell.distance_to(next) <= 4
                        && game(world).control_at(next)
                            == Some(ech_sim::TerritorialControl::Controlled(side))
                        && game(world).occupants_at(next).is_empty()
                })
                .map(|tile| tile.coordinate())
                .min_by_key(|&next| (cell.distance_to(next), next))
                .expect("empty nearby cell");
            world.resource_scope(|_, mut sim: Mut<SimulationResource>| {
                let result = sim
                    .apply_player_command(&ech_sim::GameCommand::ReplaceMovementPlan {
                        unit_id: hq,
                        destination,
                    })
                    .unwrap();
                assert!(matches!(
                    result,
                    ech_sim::CommandResult::MovementPlanReplaced { .. }
                ));
                for _ in 0..64 {
                    if sim.state().unit(hq).unwrap().position() == destination {
                        break;
                    }
                    sim.advance_one_tick();
                }
                assert_eq!(sim.state().unit(hq).unwrap().position(), destination);
            });
            let focus = crate::offensive::world_cell(game(world), destination);
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 = focus;
            let before = game(world).clone();
            world.resource_mut::<Run>().before = Some(before);
        }
        25 | 27 => {
            let hq = game(world)
                .oob()
                .formation(previous.unwrap())
                .unwrap()
                .hq_unit();
            let face = world
                .resource::<MicroCounterDiagnostics>()
                .counters
                .iter()
                .find(|face| face.headquarters == hq)
                .expect("physical Corps HQ")
                .rect;
            let point = physical_point(world, face.center());
            click_at(world, point, MouseButton::Right, true);
        }
        26 => {
            assert_eq!(parent(world, division), previous);
            capture_frame(world, "rapid-06-hq");
        }
        28 => {
            // Reporting to the same superior is a no-op; release explicitly.
            assert_eq!(parent(world, division), previous);
            world.resource_mut::<Run>().chord = Some(KeyCode::KeyU);
        }
        29 => {
            assert_eq!(parent(world, division), None);
            let before = world.resource::<Run>().before.as_ref().unwrap();
            assert!(game(world).units().eq(before.units()));
            assert_eq!(case::battalions(game(world), army), 25);
            capture_frame(world, "rapid-07-hq-unassigned");
        }
        30 => {
            eprintln!("Project Echelon rapid assignment PASS {side:?}");
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
    true
}
