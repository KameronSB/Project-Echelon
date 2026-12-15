//! ECH_BROWSER_ROUTE=1 checks all four OOB tabs in a fresh Country A session.
//! Only read probe coordinates and stable IDs. The normal browser handles input.
use super::*;
use crate::{clock::ClockControl, oob_panel as oob};
use bevy::input::{
    ButtonState,
    keyboard::{Key, KeyboardInput},
    mouse::AccumulatedMouseScroll,
};
use ech_sim::{UnitId, UnitRole};

const HIERARCHY: usize = 0;
const FORMATIONS: usize = 1;
const UNITS: usize = 2;
const INDEPENDENT: usize = 3;

#[derive(Resource, Default)]
pub(super) struct BrowserRun {
    key: Option<KeyCode>,
    text: Option<String>,
    release: Option<KeyCode>,
    wheel: f32,
    zoom: f32,
    speed: u8,
    offset: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<BrowserRun>().add_systems(
        PreUpdate,
        input
            .after(inject)
            .before(bevy::ui::UiSystems::Focus)
            .before(oob::OobBrowserInput),
    );
}

fn input(
    mut run: ResMut<BrowserRun>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    mut text: MessageWriter<KeyboardInput>,
    windows: Query<Entity, With<Window>>,
) {
    scroll.delta.y = std::mem::take(&mut run.wheel);
    if let Some(code) = run.release.take() {
        keys.release(code);
    }
    let Some(code) = run.key.take() else { return };
    keys.press(code);
    run.release = Some(code);
    let value = run.text.take();
    let logical_key = if code == KeyCode::Backspace {
        keys.press(KeyCode::ControlLeft);
        Key::Backspace
    } else if let Some(value) = &value {
        Key::Character(value.as_str().into())
    } else {
        return;
    };
    text.write(KeyboardInput {
        key_code: code,
        logical_key,
        state: ButtonState::Pressed,
        text: value.map(Into::into),
        repeat: false,
        window: windows.single().expect("probe window"),
    });
}

fn type_search(world: &mut World, code: KeyCode, query: String) {
    let mut run = world.resource_mut::<BrowserRun>();
    run.key = Some(code);
    run.text = Some(query);
}

fn zoom(world: &mut World) -> f32 {
    let Projection::Orthographic(projection) = world
        .query_filtered::<&Projection, With<Camera3d>>()
        .single(world)
        .unwrap()
    else {
        panic!("expected operational map camera");
    };
    projection.scale
}

fn wheel(world: &mut World, lines: f32) {
    let area = world.resource::<HudLayout>().rect(HudPanel::Oob).unwrap();
    let point = physical_point(world, area.center());
    world.resource_mut::<Run>().hover = Some(point);
    world.resource_mut::<BrowserRun>().wheel = lines;
}

/// The shortest layouts scroll their enclosing dock before the list itself.
fn activate(world: &mut World, point: Option<Vec2>, row: bool) -> bool {
    if let Some(point) = point {
        click_tray(world, point, false);
        return true;
    }
    if row && let Some(next) = oob::probe_next_point(world) {
        click_tray(world, next, false);
    } else {
        wheel(world, if row { -1. } else { 1. });
    }
    false
}

fn view(world: &mut World, index: usize) -> bool {
    let point = oob::probe_view_point(world, index);
    activate(world, point, false)
}

fn filter(world: &mut World, index: usize) -> bool {
    let point = oob::probe_filter_point(world, index);
    activate(world, point, false)
}

fn search(world: &mut World) -> bool {
    let point = oob::probe_search_point(world);
    activate(world, point, false)
}

fn formation(world: &mut World, id: FormationId) -> bool {
    let point = oob::probe_formation_row_point(world, id);
    activate(world, point, true)
}

fn assert_units(world: &World, role: Option<UnitRole>) {
    let mut expected: Vec<_> = game(world)
        .units()
        .filter(|unit| unit.faction() == FactionId::SideA && role.is_none_or(|r| unit.role() == r))
        .map(|unit| unit.id())
        .collect();
    let mut actual = oob::probe_visible_units(world);
    assert_eq!(oob::probe_view(world), (UNITS, actual.len()));
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(actual, expected, "raw rows must include each UnitId once");
    if role.is_some() {
        assert!(!actual.is_empty());
        return;
    }
    let hqs = actual
        .iter()
        .filter(|&&id| game(world).unit(id).unwrap().role() == UnitRole::Headquarters)
        .count();
    assert!(hqs > 0 && hqs < actual.len());
    eprintln!(
        "OOB raw roster verified {} battalions and {hqs} HQs",
        actual.len() - hqs
    );
}

fn physical(world: &World, role: UnitRole) -> UnitId {
    game(world)
        .units()
        .filter(|unit| unit.faction() == FactionId::SideA && unit.role() == role)
        .map(|unit| unit.id())
        .min()
        .expect("Free Play physical unit")
}

fn assert_physical(world: &World, id: UnitId) {
    let units = world.resource::<MapSelection>().units();
    assert_eq!(units.primary(), Some(id));
    assert_eq!(units.len(), 1);
    assert!(world.resource::<FormationSelection>().is_empty());
}

pub(super) fn route(world: &mut World, step: u8) -> bool {
    world.resource_mut::<Run>().hover = None;
    let [first, _, brigade, _, division] = case::roots(FactionId::SideA);
    let initial = world.resource::<Run>().waiting == 1;
    match step {
        1 => {
            assert_eq!(
                world.resource::<SimulationResource>().player_faction(),
                Some(FactionId::SideA)
            );
            if !world.resource::<HudLayout>().visible(HudPanel::Oob) {
                world.resource_mut::<BrowserRun>().key = Some(KeyCode::KeyO);
                return false;
            }
            assert_eq!(oob::probe_view(world).0, HIERARCHY);
            if world.resource::<Run>().before.is_none() {
                world.resource_mut::<Run>().before = Some(game(world).clone());
                world.resource_mut::<BrowserRun>().speed =
                    world.resource::<ClockControl>().speed().index();
                capture_frame(world, "01-hierarchy");
            }
            return formation(world, first);
        }
        2 => {
            assert_selection(world, &[first]);
            return view(world, FORMATIONS);
        }
        3 => {
            assert_eq!(oob::probe_view(world).0, FORMATIONS);
            assert_selection(world, &[first]);
            if initial {
                capture_frame(world, "02-formations");
            }
            return filter(world, 0);
        }
        4 => {
            let divisions = game(world)
                .oob()
                .formations()
                .filter(|f| f.faction() == FactionId::SideA && f.kind() == FormationKind::Division)
                .count();
            assert_eq!(oob::probe_view(world), (FORMATIONS, divisions));
            if initial {
                capture_frame(world, "03-divisions");
            }
            return formation(world, division);
        }
        5 => {
            assert_selection(world, &[division]);
            return filter(world, 3);
        }
        6 | 10 | 17 | 20 => return search(world),
        7 => type_search(world, KeyCode::Digit5, format!("#F{}", brigade.value())),
        8 => {
            assert_selection(world, &[division]);
            assert_eq!(oob::probe_view(world), (FORMATIONS, 1));
            capture_frame(world, "04-stable-id-search");
            world.resource_mut::<BrowserRun>().key = Some(KeyCode::Enter);
        }
        9 => world.resource_mut::<BrowserRun>().key = Some(KeyCode::Enter),
        11 => {
            assert_selection(world, &[brigade]);
            world.resource_mut::<BrowserRun>().key = Some(KeyCode::Backspace);
        }
        12 => return view(world, UNITS),
        13 => {
            assert_units(world, None);
            capture_frame(world, "05-units");
            world.resource_mut::<BrowserRun>().zoom = zoom(world);
            wheel(world, -3.);
        }
        14 => {
            assert_eq!(
                zoom(world),
                world.resource::<BrowserRun>().zoom,
                "OOB wheel zoomed map"
            );
            assert_selection(world, &[brigade]);
            if oob::probe_scroll(world) == 0 {
                // Outer scrolling on a short dock exposes its own Next control.
                let next = oob::probe_next_point(world);
                activate(world, next, true);
                return false;
            }
            if world.resource::<BrowserRun>().offset == 0 {
                capture_frame(world, "06-units-scrolled");
                world.resource_mut::<BrowserRun>().offset = oob::probe_scroll(world);
            }
            return view(world, INDEPENDENT);
        }
        15 => {
            let state = game(world);
            let roots = state
                .oob()
                .formations()
                .filter(|f| {
                    f.faction() == FactionId::SideA
                        && state
                            .oob()
                            .effective_parent(f.id(), state.clock().elapsed())
                            .is_none()
                })
                .count();
            let loose = state
                .units()
                .filter(|unit| {
                    unit.faction() == FactionId::SideA
                        && state
                            .oob()
                            .battalion_formation_for_unit(unit.id())
                            .is_none()
                        && state.oob().hq_formation_for_unit(unit.id()).is_none()
                })
                .count();
            assert_eq!(oob::probe_view(world), (INDEPENDENT, roots + loose));
            if initial {
                capture_frame(world, "07-independent");
            }
            return view(world, UNITS);
        }
        16 => {
            assert_units(world, None);
            assert_eq!(
                oob::probe_scroll(world),
                world.resource::<BrowserRun>().offset
            );
        }
        18 => {
            let id = physical(world, UnitRole::Battalion);
            type_search(world, KeyCode::KeyU, format!("#U{id}"));
        }
        19 | 23 => {
            let id = physical(
                world,
                if step == 19 {
                    UnitRole::Battalion
                } else {
                    UnitRole::Headquarters
                },
            );
            assert_eq!(oob::probe_visible_units(world), [id]);
            let point = oob::probe_unit_row_point(world, id);
            return activate(world, point, true);
        }
        21 => {
            assert_physical(world, physical(world, UnitRole::Battalion));
            world.resource_mut::<BrowserRun>().key = Some(KeyCode::Backspace);
        }
        22 => {
            assert_units(world, None);
            let id = physical(world, UnitRole::Headquarters);
            type_search(world, KeyCode::KeyU, format!("#U{id}"));
        }
        24 => {
            assert_physical(world, physical(world, UnitRole::Headquarters));
            if initial {
                capture_frame(world, "08-physical-hq");
            }
            return filter(world, 3);
        }
        25 => return filter(world, 1),
        26 => {
            assert_units(world, Some(UnitRole::Battalion));
            if initial {
                capture_frame(world, "09-battalions");
            }
            return filter(world, 1);
        }
        27 => {
            assert_units(world, Some(UnitRole::Headquarters));
            assert_physical(world, physical(world, UnitRole::Headquarters));
            capture_frame(world, "10-headquarters");
        }
        _ => {
            assert_presentation_only(world);
            let clock = world.resource::<ClockControl>();
            assert!(clock.is_paused());
            assert_eq!(clock.speed().index(), world.resource::<BrowserRun>().speed);
            eprintln!(
                "Project Echelon OOB PASS. Four tabs, filters, wheel, searches, physical and command selection. Instrumented framework input."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
