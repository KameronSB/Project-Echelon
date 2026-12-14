//! ECH_GROUP_ROUTE=1 checks OOB focus, text entry, local groups and unchanged
//! simulation speed using the native interface event route in Free Play.
use super::*;
use crate::{clock::ClockControl, oob_panel as oob, selection::GroupInput};

#[derive(Resource, Default)]
pub(super) struct GroupRun {
    press: Option<(Option<KeyCode>, KeyCode)>,
    release: Option<(Option<KeyCode>, KeyCode)>,
    speed: u8,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<GroupRun>()
        .add_systems(PreUpdate, input.after(inject).before(GroupInput));
}

fn input(mut run: ResMut<GroupRun>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    if let Some((modifier, key)) = run.release.take() {
        keys.release(key);
        if let Some(modifier) = modifier {
            keys.release(modifier);
        }
    }
    if let Some((modifier, key)) = run.press.take() {
        if let Some(modifier) = modifier {
            keys.press(modifier);
        }
        keys.press(key);
        run.release = Some((modifier, key));
    }
}

fn key(world: &mut World, modifier: Option<KeyCode>, key: KeyCode) {
    world.resource_mut::<GroupRun>().press = Some((modifier, key));
}

pub(super) fn route(world: &mut World, step: u8) -> bool {
    let [first, second, ..] = case::roots(FactionId::SideA);
    let speed = world.resource::<ClockControl>().speed().index();
    if step > 1 {
        assert_presentation_only(world);
        if step != 11 {
            assert_eq!(
                speed,
                world.resource::<GroupRun>().speed,
                "modified digit changed simulation speed"
            );
        }
    }
    match step {
        1 => {
            world.resource_mut::<Run>().before = Some(game(world).clone());
            world.resource_mut::<GroupRun>().speed = speed;
            assert_eq!(speed, 1);
            let point = oob::probe_formation_row_point(world, first).expect("visible Division");
            click_tray(world, point, false);
        }
        2 => {
            assert_selection(world, &[first]);
            key(world, Some(KeyCode::ControlLeft), KeyCode::Digit5);
        }
        3 => {
            let point = oob::probe_formation_row_point(world, second).expect("next command");
            click_tray(world, point, false);
        }
        4 => {
            assert_selection(world, &[second]);
            let point = oob::probe_search_point(world).expect("search");
            click_tray(world, point, false);
        }
        5 => key(world, Some(KeyCode::AltLeft), KeyCode::Digit5),
        6 => {
            assert_selection(world, &[second]);
            key(world, Some(KeyCode::ControlLeft), KeyCode::Digit5);
        }
        7 => {
            assert_selection(world, &[second]);
            key(world, None, KeyCode::Tab);
        }
        8 => key(world, Some(KeyCode::AltLeft), KeyCode::Digit5),
        9 => {
            assert_selection(world, &[first]);
            capture_frame(world, "01-group-recall");
            key(world, None, KeyCode::Escape);
        }
        10 => key(world, None, KeyCode::Digit5),
        11 => {
            assert_eq!(speed, 5);
            key(world, None, KeyCode::Digit1);
        }
        _ => {
            assert_selection(world, &[first]);
            eprintln!(
                "Project Echelon groups PASS. Ctrl+5 and Alt+5 round trip, search isolation, unmodified speed 5 then 1. Paused simulation unchanged."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
