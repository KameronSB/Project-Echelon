//! Compare command and physical identities on real, clipped input targets.
//! Camera setup uses the same non-authoritative helper as the map input probe.
use super::*;
use crate::{
    counter_ui_probe::command_input, oob_panel as browser,
    units::micro_stacks::MicroCounterDiagnostics,
};

fn view(world: &mut World, index: usize) {
    let point = browser::probe_view_point(world, index).expect("visible OOB tab");
    click_tray(world, point, false);
}
fn formation(world: &mut World, id: FormationId) {
    let point = browser::probe_formation_row_point(world, id).expect("visible formation");
    click_tray(world, point, false);
}

fn next_page(world: &mut World) -> bool {
    let point = browser::probe_next_point(world).expect("visible OOB page forward");
    click_tray(world, point, false);
    false
}

fn physical(world: &World, id: ech_sim::UnitId) {
    assert_eq!(
        world.resource::<MapSelection>().single_selected_unit(),
        Some(id)
    );
    assert!(world.resource::<FormationSelection>().is_empty());
}

pub(super) fn route(world: &mut World, step: u8) -> bool {
    assert_presentation_only(world);
    let army = case::army_with_two_corps(game(world), FactionId::SideA, None);
    let division = case::roots(FactionId::SideA)[4];
    let id = *game(world)
        .effective_operational_manoeuvre_battalion_ids(division)
        .last()
        .unwrap();
    match step {
        15 => {
            let corps = world.resource::<FormationSelection>().selected().unwrap();
            assert!(children(world, army).contains(&corps));
            world.resource_mut::<Run>().retained = Some(corps);
            let point = command_tray::probe_close(world).unwrap();
            click_tray(world, point, false);
        }
        16 => {
            assert_eq!(browser::probe_view(world).0, 0);
            capture_frame(world, "07-hierarchy");
            formation(world, division);
        }
        17 => {
            assert_selection(world, &[division]);
            view(world, 1);
        }
        18 => {
            assert_eq!(browser::probe_view(world).0, 1);
            let corps = world.resource::<Run>().retained.unwrap();
            if browser::probe_formation_row_point(world, corps).is_none() {
                return next_page(world);
            }
            capture_frame(world, "08-formations");
            formation(world, corps);
        }
        19 => {
            assert_selection(world, &[world.resource::<Run>().retained.unwrap()]);
            view(world, 3);
        }
        20 => {
            assert_eq!(browser::probe_view(world).0, 3);
            capture_frame(world, "09-independent-view");
            formation(world, division);
        }
        21 => {
            assert_selection(world, &[division]);
            view(world, 0);
            world
                .resource_mut::<crate::overview::Overview>()
                .force_micro();
            world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
            command_input::zoom(world, 0.48);
            command_input::focus_unit(world, id);
        }
        22 => {
            let point = command_input::unit_point(world, id).expect("visible physical map counter");
            click_tray(world, point, false);
        }
        23 => {
            physical(world, id);
            assert!(
                browser::probe_unit_row_point(world, id).is_some(),
                "map selection reveals actual unit"
            );
            capture_frame(world, "10-map-battalion");
            view(world, 2);
        }
        24 => {
            physical(world, id);
            assert_eq!(browser::probe_view(world).0, 2);
            let Some(point) = browser::probe_unit_row_point(world, id) else {
                return next_page(world);
            };
            capture_frame(world, "11-raw-units");
            click_tray(world, point, true);
        }
        25 => {
            assert!(world.resource::<MapSelection>().units().is_empty());
            let point =
                browser::probe_unit_row_point(world, id).expect("physical list retained scroll");
            click_tray(world, point, false);
        }
        26 => {
            physical(world, id);
            view(world, 0);
        }
        27 => {
            physical(world, id);
            let point = browser::probe_unit_row_point(world, id).expect("same unit back in tree");
            click_tray(world, point, true);
        }
        _ => {
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert!(world.resource::<FormationSelection>().is_empty());
            eprintln!(
                "Project Echelon identity PASS. Shelf, hierarchy, flat formations, Independent, physical counter and raw units. Paused state unchanged."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
