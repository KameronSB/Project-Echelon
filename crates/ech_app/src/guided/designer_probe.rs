//! Extra assertions for the opt-in native live-design capture. The player
//! lesson itself doesn't require changing selection or camera after marching.
use super::*;
use crate::{camera::OperationalCamera, designer, session::ReviewBrowserProbe};

#[derive(Resource)]
struct Gestures {
    phase: u8,
    sample: usize,
    point: Vec2,
    cell: Option<Cell>,
    draft: ech_sim::TemplateDraft,
    revision: u64,
    target: Vec2,
    scale: f32,
}

fn wheel(world: &mut World, point: Vec2) {
    probe_point(world, point, None);
    let mut input = world.resource_mut::<ReviewBrowserProbe>();
    input.click = false;
    input.wheel = -1.;
    input.settle = 3;
}

pub(super) fn map_gestures(world: &mut World) -> bool {
    let (camera, Projection::Orthographic(projection)) = world
        .query::<(&OperationalCamera, &Projection)>()
        .single(world)
        .expect("game camera")
    else {
        panic!("orthographic map")
    };
    let target = camera.target_xz();
    let scale = projection.scale;
    if !world.contains_resource::<Gestures>() {
        world.insert_resource(Gestures {
            phase: 0,
            sample: 0,
            point: Vec2::ZERO,
            cell: None,
            draft: designer::draft(world).expect("live draft").clone(),
            revision: world.resource::<CommandOutcome>().player_order_revision,
            target,
            scale,
        });
    }
    world.resource_scope(|world, mut check: Mut<Gestures>| {
        assert_eq!(designer::draft(world), Some(&check.draft));
        assert_eq!(check.revision, world.resource::<CommandOutcome>().player_order_revision);
        let point = check.point;
        let motion = Vec2::new(9., 3.);
        match check.phase {
            0 => {
                let title = designer::button(world, designer::Action::Drag)
                    .and_then(|id| entity_rect(world, id)).expect("title");
                wheel(world, title.center());
            }
            1 => {
                assert_eq!(scale, check.scale, "wheel leaked through title");
                // Find an exposed patch of terrain using normal hover. The
                // lesson, inspector, toolbar and shelf move at compact scales.
                if check.sample > 0 && world.resource::<MapSelection>().hovered().is_some() {
                    wheel(world, point);
                } else {
                    let view = world.query::<&Window>().single(world).unwrap().size()
                        / world.resource::<bevy::ui::UiScale>().0;
                    let y = [0.445, 0.54, 0.63, 0.48, 0.71];
                    let x = [0.54, 0.58, 0.46, 0.62];
                    assert!(check.sample < x.len()*y.len(), "no exposed map");
                    check.point = view * Vec2::new(x[check.sample/y.len()], y[check.sample%y.len()]);
                    check.sample += 1;
                    probe_point(world, check.point, None);
                    world.resource_mut::<ReviewBrowserProbe>().click = false;
                    return false;
                }
            }
            2 => {
                assert_ne!(scale, check.scale, "map wheel");
                check.target = target;
                probe_point(world, point, Some((MouseButton::Middle, Edge::Down)));
            }
            3 => {
                probe_point(world, point+motion, Some((MouseButton::Middle, Edge::Held)));
                world.resource_mut::<ReviewBrowserProbe>().motion = motion;
            }
            4 => {
                assert_ne!(target, check.target, "map drag");
                probe_point(world, point+motion, Some((MouseButton::Middle, Edge::Up)));
            }
            5 => {
                probe_point(world, point, None);
                world.resource_mut::<ReviewBrowserProbe>().click = false;
            }
            6 => {
                check.cell = world.resource::<MapSelection>().hovered();
                assert!(check.cell.is_some());
                probe_point(world, point, Some((MouseButton::Left, Edge::Down)));
            }
            7 => probe_point(world, point, Some((MouseButton::Left, Edge::Up))),
            8 => {
                assert_eq!(world.resource::<MapSelection>().selected(), check.cell);
                eprintln!("Project Echelon live title capture, selection {:?}, zoom {} -> {scale}, pan {:?} -> {target:?}, unchanged draft and orders", check.cell, check.scale, check.target);
            }
            _ => return true,
        }
        check.phase+=1;
        false
    })
}
