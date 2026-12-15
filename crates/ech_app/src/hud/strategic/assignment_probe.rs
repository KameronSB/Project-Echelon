//! Native Free Play input with the live shelf and OOB. All paths use the
//! same source. Only confirmed reviews are allowed to change the paused game.
use super::*;
use crate::oob_panel as oob;

fn row(world: &mut World, id: FormationId) -> Vec2 {
    let point = oob::probe_formation_row_point(world, id)
        .unwrap_or_else(|| panic!("missing OOB row {id:?}"));
    physical_point(world, point)
}

fn drag(world: &mut World, start: Vec2, end: Vec2) {
    world.resource_mut::<Run>().gesture = Some(Gesture {
        start,
        end,
        button: MouseButton::Left,
        ctrl: false,
        frame: 0,
    });
}

fn choose(world: &mut World, id: FormationId, frame: &str) -> bool {
    let entry = personnel_ui::destination_row_entity(world, id).expect("eligible Corps in chooser");
    if !reveal(world, entry, HudPanel::Assignment) {
        return false;
    }
    capture_frame(world, frame);
    click(world, entry, MouseButton::Left, false);
    true
}

fn return_to_tree(world: &mut World) -> bool {
    if world.resource::<HudLayout>().visible(HudPanel::Oob) {
        return true;
    }
    click_label(world, "OOB");
    false
}

fn tab(world: &mut World, view: usize) {
    let point = oob::probe_view_point(world, view).expect("OOB view");
    click_tray(world, point, false);
}

fn assert_parent(world: &World, id: FormationId, expected: Option<FormationId>) {
    let state = game(world);
    assert_eq!(
        state
            .oob()
            .effective_parent(id, state.clock().elapsed())
            .map(|f| f.id()),
        expected
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    let original = world.resource::<Run>().before.as_ref().unwrap();
    for unit in original.effective_operational_manoeuvre_battalion_ids(id) {
        assert_eq!(original.unit(unit), state.unit(unit));
    }
}

pub(super) fn route(world: &mut World, step: u8) -> bool {
    if step >= 44 && std::env::var("ECH_SECOND_ARMY_ROUTE").as_deref() == Ok("1") {
        return second_army(world, step);
    }
    let side = FactionId::SideA;
    let army = case::unique(game(world), side, FormationKind::Army);
    let division = case::roots(side)[4];
    let mut corps = children(world, army);
    corps.sort_by_key(|&id| {
        (
            case::battalions(world.resource::<Run>().before.as_ref().unwrap(), id),
            id,
        )
    });
    let [suggested, other] = corps[..] else {
        panic!("two live Corps")
    };
    let card = |world: &mut World| {
        let entity = command_cards::card_entity(world, army).expect("Army portrait");
        centre(world, entity)
    };
    if step <= 36 {
        assert_presentation_only(world);
    }
    if matches!(step, 24 | 28 | 34 | 38 | 41) && !return_to_tree(world) {
        return false;
    }
    match step {
        15 => open_independents(world),
        16 => return tray_row(world, division, Some(false)),
        17 => {
            assert_selection(world, &[division]);
            let to = card(world);
            click_at(world, to, MouseButton::Right, false);
        }
        18 | 23 | 27 => {
            assert_selection(world, &[division]);
            for id in [suggested, other] {
                assert!(
                    personnel_ui::destination_row_entity(world, id).is_some(),
                    "both choices at step {step}"
                );
            }
            capture_frame(world, &format!("{step}-corps-chooser"));
            world.resource_mut::<Run>().escape = true;
        }
        19 => {
            assert!(personnel_ui::destination_row_entity(world, other).is_none());
            open_independents(world);
        }
        20 => return tray_row(world, division, None),
        21 | 22 => {
            let start = physical_point(world, command_tray::probe_row(world, division).unwrap());
            let to = if step == 21 {
                Vec2::new(960., 420.)
            } else {
                card(world)
            };
            assert_selection(world, &[division]);
            assert!(personnel_ui::destination_row_entity(world, other).is_none());
            drag(world, start, to);
        }
        24 => tab(world, 3),
        25 | 28 | 34 => {
            let start = row(world, division);
            click_at(world, start, MouseButton::Left, false);
        }
        26 | 35 => {
            let start = row(world, division);
            let to = if step == 26 {
                row(world, army)
            } else {
                card(world)
            };
            drag(world, start, to);
        }
        29 => {
            assert_selection(world, &[division]);
            let target = row(world, army);
            let source = row(world, division);
            world.resource_mut::<Run>().chord = Some(if target.y < source.y {
                KeyCode::Home
            } else {
                KeyCode::End
            });
        }
        30 => world.resource_mut::<Run>().chord = Some(KeyCode::Enter),
        31 => return choose(world, other, "31-keyboard"),
        32 => {
            assert!(rendered_button(world, "Confirm").is_some());
            // Inject a concurrent selection change without closing the review.
            // The following real button press must decline the stale proposal.
            world.resource_mut::<FormationSelection>().select(army);
        }
        33 => {
            assert_selection(world, &[army]);
            click_label(world, "Confirm");
        }
        36 => return choose(world, other, "36-manual-destination"),
        37 => {
            assert_presentation_only(world);
            assert_selection(world, &[division]);
            capture_frame(world, "37-membership-review");
            click_label(world, "Confirm");
        }
        38 => {
            assert_parent(world, division, Some(other));
            assert_eq!(case::battalions(game(world), army), 34);
            tab(world, 1);
        }
        39 => {
            let start = row(world, division);
            let end = row(world, suggested);
            drag(world, start, end);
        }
        40 => {
            assert_parent(world, division, Some(other));
            capture_frame(world, "40-transfer-corps");
            click_label(world, "Confirm");
        }
        41 => {
            assert_parent(world, division, Some(suggested));
            let start = row(world, division);
            let entry = named_control(world, "Commander shelf Independent").unwrap();
            let end = centre(world, entry);
            drag(world, start, end);
        }
        42 => {
            assert_parent(world, division, Some(suggested));
            capture_frame(world, "42-drag-independent");
            click_label(world, "Confirm");
        }
        43 => {
            assert_parent(world, division, None);
            assert_eq!(case::battalions(game(world), army), 25);
            open_independents(world);
        }
        44 => {
            if !tray_row(world, division, None) {
                return false;
            }
            let start = physical_point(world, command_tray::probe_row(world, division).unwrap());
            let end = card(world);
            drag(world, start, end);
        }
        45 => return choose(world, suggested, "45-drop-onto-army"),
        46 => click_label(world, "Confirm"),
        47 => {
            assert_parent(world, division, Some(suggested));
            assert_eq!(case::battalions(game(world), army), 34);
            capture_frame(world, "47-reinforced");
        }
        _ => {
            eprintln!(
                "Project Echelon assignment PASS. Right-click, Escape, missed drop, tray to Army, OOB to Army row and portrait, Shift+Enter, stale review, manual Corps, Corps transfer, detach and rejoin."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}

/// In a fresh run, use the detached Division to create a second valid Army.
/// Moving a different Division must update both rosters only on confirmation.
fn second_army(world: &mut World, step: u8) -> bool {
    let side = FactionId::SideA;
    let [source, _, _, _, founder] = case::roots(side);
    let first = case::unique(
        world.resource::<Run>().before.as_ref().unwrap(),
        side,
        FormationKind::Army,
    );
    match step {
        44 => return tray_row(world, founder, Some(false)),
        45 => {
            assert_selection(world, &[founder]);
            click_label(world, "+  New Army");
        }
        46 => click_label(world, "Confirm"),
        47 => {
            if !return_to_tree(world) {
                return false;
            }
            tab(world, 1);
        }
        _ => {
            let state = game(world);
            let second = state
                .oob()
                .formations()
                .find(|f| f.faction() == side && f.kind() == FormationKind::Army && f.id() != first)
                .expect("second Army")
                .id();
            let [target] = children(world, second)[..] else {
                panic!("expected a single new Corps")
            };
            let counts = [first, second].map(|army| case::battalions(state, army));
            if step <= 51 {
                assert_eq!(counts, [25, 9]);
            }
            match step {
                48 => {
                    let point = row(world, source);
                    click_at(world, point, MouseButton::Left, false);
                }
                49 => {
                    assert_selection(world, &[source]);
                    let point = row(world, second);
                    click_at(world, point, MouseButton::Right, false);
                }
                50 => return choose(world, target, "50-second-army"),
                51 => {
                    capture_frame(world, "51-army-transfer-review");
                    click_label(world, "Confirm");
                }
                52 => {
                    assert_parent(world, source, Some(target));
                    assert_parent(world, founder, Some(target));
                    assert_eq!(counts, [16, 18]);
                    capture_frame(world, "52-army-transfer");
                }
                _ => {
                    eprintln!("Project Echelon Army transfer PASS. Rosters 25/9 to 16/18.");
                    world.write_message(AppExit::Success);
                }
            }
        }
    }
    true
}
