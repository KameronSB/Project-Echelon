//! Project real contact edges to window coordinates. No draft staging.
use super::*;
use crate::frontline::{
    DraftAction as D, FrontLineAuthoringMode as Mode, FrontLineToolState, probe_midpoint,
};
use ToolbarAction as A;

fn screen(world: &mut World, edge: ech_sim::FrontLineEdge) -> Vec2 {
    physical(world, probe_midpoint(game(world), edge))
}

fn physical(world: &mut World, point: Vec3) -> Vec2 {
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    camera.world_to_viewport(transform, point).unwrap()
        * world
            .query::<&Window>()
            .single(world)
            .unwrap()
            .scale_factor()
}

fn gesture(world: &mut World, from: usize, to: usize, miss: bool) {
    let line = case::front(world.resource::<Run>().side);
    let start = screen(world, line[from]);
    let end = screen(world, line[to]);
    eprintln!("Window gesture {start:?} to {end:?}, missed release {miss}");
    let mut run = world.resource_mut::<Run>();
    run.miss_release = miss;
    run.gesture = Some(Gesture {
        start,
        end,
        button: MouseButton::Left,
        ctrl: false,
        frame: 0,
    });
}

fn preview(world: &World, n: usize) {
    let tool = world.resource::<FrontLineToolState>();
    eprintln!("{} · ready={}", tool.draft_hint(), tool.proposal_ready());
    assert_eq!(tool.probe_edges().len(), n);
    assert_eq!(world.resource::<Run>().digest, digest(world));
}

fn remember(world: &mut World) {
    world.resource_mut::<Run>().digest = digest(world);
}

fn master(world: &World) -> ech_sim::FrontLineOrderId {
    let state = game(world);
    let army = case::unique(state, world.resource::<Run>().side, FormationKind::Army);
    state.front_line_order_for_formation(army).unwrap().id()
}

pub(super) fn advance(world: &mut World, step: u8) -> bool {
    let side = world.resource::<Run>().side;

    let local = |w: &World, i| {
        if game(w)
            .front_line_order(master(w))
            .unwrap()
            .reference_edges()
            .first()
            == case::front(side).first()
        {
            i
        } else {
            7 - i
        }
    };
    let draft = |w: &mut World, a| action(w, A::Draft(a));
    let ready = |w: &World| assert!(w.resource::<FrontLineToolState>().proposal_ready());
    match step {
        16 => {
            focus_boundary(world);
            remember(world);
        }
        17 => {
            capture_frame(world, "02-pointer");
            gesture(world, 0, 7, true);
        }
        18 => {
            preview(world, 8);
            ready(world);
            capture_frame(world, "03-retained");
        }
        19 => return draft(world, D::Undo),
        20 => {
            preview(world, 0);
            return draft(world, D::Redo);
        }
        21 => {
            preview(world, 8);
            return action(world, A::ConfirmFrontLine);
        }
        22 => {
            assert_eq!(
                game(world)
                    .army_delegation(master(world))
                    .unwrap()
                    .children
                    .len(),
                2
            );
            assert_eq!(
                game(world)
                    .front_line_order(master(world))
                    .unwrap()
                    .reference_edges()
                    .len(),
                8
            );
            remember(world);
            capture_frame(world, "05-sectors");
        }
        23 => return action(world, A::EditFrontLine),
        24 => {
            let start = physical(
                world,
                world
                    .resource::<FrontLineToolState>()
                    .probe_start(game(world)),
            );
            let end = screen(world, case::front(side)[local(world, 1)]);
            eprintln!("Drag raised start handle {start:?} to {end:?}");
            world.resource_mut::<Run>().gesture = Some(Gesture {
                start,
                end,
                button: MouseButton::Left,
                ctrl: false,
                frame: 0,
            });
        }
        25 => preview(world, 7),
        26 => {
            preview(world, 7);
            return draft(world, D::End);
        }
        27 => {
            let i = local(world, 6);
            gesture(world, i, i, false);
        }
        28 => {
            preview(world, 6);
            capture_frame(world, "06-both-handles");
        }
        29 => return draft(world, D::Undo),
        30 => {
            preview(world, 7);
            return draft(world, D::Start);
        }
        31 => {
            let i = local(world, 0);
            gesture(world, i, i, false);
        }
        32 => {
            preview(world, 8);
            return draft(world, D::Mode(Mode::Automatic));
        }
        33 => return draft(world, D::Replace),
        34 => gesture(world, 4, 4, false),
        35 => {
            let tool = world.resource::<FrontLineToolState>();
            assert!((8..=32).contains(&tool.probe_edges().len()), "{tool:?}");
            ready(world);
            capture_frame(world, "07-auto");
        }
        36 => return action(world, A::CancelFrontLine),
        37 => {
            assert_eq!(world.resource::<Run>().digest, digest(world));
            return action(world, A::DeselectFrontLine);
        }
        38 => gesture(world, 3, 3, false),
        39 => {
            assert_eq!(
                world.resource::<FrontLineToolState>().selected_order(),
                Some(master(world))
            );
            return action(world, A::EditFrontLine);
        }
        40 => return draft(world, D::Mode(Mode::Endpoints)),
        41 => return draft(world, D::Replace),
        42 => gesture(world, 0, 0, false),
        43 => {
            preview(world, 1);
            assert!(!world.resource::<FrontLineToolState>().proposal_ready());
            gesture(world, 6, 6, false);
        }
        44 => {
            preview(world, 7);
            ready(world);
            capture_frame(world, "08-endpoints");
            world.resource_mut::<Run>().before = Some(game(world).clone());
        }
        45 => return action(world, A::ConfirmFrontLine),
        46 => {
            let state = game(world);
            let before = world.resource::<Run>().before.as_ref().unwrap();
            let id = master(world);
            let line = state.front_line_order(id).unwrap();
            assert_eq!(
                line.reference_edges().len(),
                7,
                "{:?}",
                world.resource::<FrontLineToolState>()
            );
            assert_eq!(
                before.army_delegation(id).unwrap().children,
                state.army_delegation(id).unwrap().children
            );
            eprintln!(
                "Retained master {id:?} and Corps orders {:?}",
                state.army_delegation(id).unwrap().children
            );
            capture_frame(world, "09-edited");
        }
        47 => {
            let ids = game(world)
                .army_delegation(master(world))
                .unwrap()
                .children
                .keys()
                .copied()
                .collect::<Vec<_>>();
            let (id, card) = ids
                .into_iter()
                .find_map(|id| {
                    let card = command_cards::card_entity(world, id)?;
                    rendered_entity(world, card).then_some((id, card))
                })
                .expect("visible Corps card");
            world.resource_mut::<Run>().destination = Some(id);
            click(world, card, MouseButton::Left, false);
        }
        48 => {
            let id = world.resource::<Run>().destination.unwrap();
            assert_selection(world, &[id]);
            let child = game(world).front_line_order_for_formation(id).unwrap();
            eprintln!(
                "Corps {:?} · {} duty records",
                id,
                child.deployment().unit_ids().len()
            );
            capture_frame(world, "10-corps");
        }
        49 => {
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
    true
}
