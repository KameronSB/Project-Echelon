//! ECH_HANDOFF_ROUTE=1 extends the paused reinforcement capture after reload.
//! The shelf and review controls receive normal pointer gestures. The physical
//! Battalion selection uses the same explicit selection adapter as the OOB.
use super::*;
use bevy::ecs::system::RunSystemOnce;
use ech_sim::{HandoffAction, HandoffStatus};

fn participation(world: &World, parent: FormationId, active: bool) {
    let run = world.resource::<Run>();
    assert_selection(world, &[case::roots(run.side)[4]]);
    case::verify_participation(
        run.before.as_ref().unwrap(),
        game(world),
        run.side,
        parent,
        active,
    );
}

/// At 720p the lower rows may be outside the Assignment viewport. Only
/// click an enabled, fully rendered button after any scroll has settled.
fn control(world: &mut World, label: &str, capture: &str) -> bool {
    let entity = rendered_button(world, label)
        .or_else(|| {
            world
                .query::<(&Text, &ChildOf)>()
                .iter(world)
                .find_map(|(text, node)| {
                    let button = node.parent();
                    (text.as_str() == label
                        && world.get::<UiButtonEnabled>(button).is_some_and(|b| b.0)
                        && world
                            .get::<InheritedVisibility>(button)
                            .is_some_and(|v| v.get())
                        && world
                            .get::<Node>(button)
                            .is_some_and(|n| n.display != Display::None))
                    .then_some(button)
                })
        })
        .unwrap_or_else(|| panic!("missing enabled handoff control '{label}'"));
    if !reveal(world, entity, HudPanel::Assignment) {
        return false;
    }
    capture_frame(world, capture);
    click(world, entity, MouseButton::Left, false);
    true
}

fn review(world: &mut World, label: &str, shot: &str) -> bool {
    let before = digest(world);
    world.resource_mut::<Run>().digest = before;
    control(world, label, shot)
}

fn confirm(world: &mut World, shot: &str) -> bool {
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(
        world.resource::<Run>().digest,
        digest(world),
        "review changed authoritative state"
    );
    control(world, "Confirm", shot)
}

fn select_battalion(world: &mut World, division: FormationId) {
    let unit = game(world).effective_operational_manoeuvre_battalion_ids(division)[0];
    world
        .run_system_once(
            move |sim: Res<SimulationResource>,
                  visibility: Res<crate::combat::CombatVisibilityPolicy>,
                  mut units: ResMut<MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>,
                  mut context: crate::selection::SelectionContext| {
                assert!(context.select_physical_unit(
                    unit,
                    &sim,
                    *visibility,
                    &mut units,
                    &mut inspector,
                    crate::selection::UnitSelectionAction::Replace
                ));
            },
        )
        .expect("production physical-unit selection");
    assert!(world.resource::<FormationSelection>().is_empty());
    assert_eq!(
        world.resource::<MapSelection>().single_selected_unit(),
        Some(unit)
    );
}

fn assert_battalion(world: &World, army: FormationId, independent: bool) {
    let state = game(world);
    let unit = world
        .resource::<MapSelection>()
        .single_selected_unit()
        .unwrap();
    let id = state.oob().battalion_formation_for_unit(unit).unwrap().id();
    let home = state.oob().administrative_parent(id).unwrap().id();
    let record = state.handoff_for(id).unwrap();
    assert_eq!(record.preview.battalions, 1);
    assert_eq!(record.status, HandoffStatus::Completed);
    assert_eq!(
        record.preview.action,
        if independent {
            HandoffAction::Independent
        } else {
            HandoffAction::Organic
        }
    );
    assert_eq!(
        state
            .oob()
            .effective_parent(id, state.clock().elapsed())
            .map(|f| f.id()),
        (!independent).then_some(home)
    );
    assert_eq!(
        case::battalions(state, army),
        if independent { 33 } else { 34 }
    );
    let before = world.resource::<Run>().before.as_ref().unwrap();
    assert_eq!(
        state.unit(unit).unwrap().position(),
        before.unit(unit).unwrap().position()
    );
    assert_eq!(state.units().len(), before.units().len());
}

fn finish(world: &mut World, proof: &str) {
    let run = world.resource::<Run>();
    eprintln!(
        "Project Echelon handoff PASS {:?}, Corps-first={}, {proof}. Framework pointer input and selection adapters. No physical mouse acceptance.",
        run.side, run.corps_first
    );
    world.write_message(AppExit::Success);
}

/// Stage the only new order outside the pointer route through normal national
/// admission. Keep the clock paused so the relocation cannot finish mid-review.
fn begin_relocation(world: &mut World, side: FactionId, division: FormationId) {
    use ech_sim::{
        CommandResult, GameCommand, HexDirection, RelocationCommandResult, RelocationRequest,
    };
    let state = game(world);
    let hq = state.oob().formation(division).unwrap().hq_unit().unwrap();
    let at = state.unit(hq).unwrap().position();
    let facing = if side == FactionId::SideA {
        HexDirection::East
    } else {
        HexDirection::West
    };
    let preview = (0..=2)
        .flat_map(|r| at.checked_ring(r).unwrap())
        .find_map(|hq_destination| {
            state
                .preview_formation_relocation(RelocationRequest {
                    issuing_faction: side,
                    formation: division,
                    hq_destination,
                    facing,
                })
                .ok()
                .filter(|p| p.participants.iter().any(|u| u.origin != u.destination))
        })
        .expect("nearby friendly relocation");
    let result = world
        .resource_mut::<SimulationResource>()
        .apply_player_command(&GameCommand::RepositionFormation {
            preview: Box::new(preview),
        })
        .unwrap();
    assert!(
        matches!(
            result,
            CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
        ),
        "{result:?}"
    );
    personnel_ui::inspect(world, division);
}

fn verify_request(world: &World, division: FormationId, status: HandoffStatus) {
    let state = game(world);
    let record = state.handoff_for(division).unwrap();
    assert_eq!(record.preview.action, HandoffAction::Independent);
    assert_eq!(record.preview.formations, [division]);
    assert_eq!(record.status, status);
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    // Neither a request nor its cancellation releases the relocation or
    // changes the current superior.
    let parent = state
        .oob()
        .effective_parent(division, state.clock().elapsed())
        .unwrap();
    let plan = state.formation_relocation(division).unwrap();
    let admitted_parent = plan
        .preview
        .membership
        .iter()
        .find(|member| member.formation == division)
        .unwrap()
        .effective_parent;
    assert_eq!(Some(parent.id()), admitted_parent);
    assert_eq!(plan.status, ech_sim::RelocationStatus::Moving);
    let members = state.effective_operational_manoeuvre_battalion_ids(division);
    assert_eq!(members.len(), 9);
    assert!(
        members
            .iter()
            .all(|&unit| state.relocation_owner(unit) == Some(plan.id))
    );
}

fn pending(world: &mut World, step: u8, division: FormationId, side: FactionId) -> bool {
    const SAVE: &str = "Pending handoff";
    let waiting = HandoffStatus::Waiting(ech_sim::HandoffWait::Relocation);
    match step {
        65 => begin_relocation(world, side, division),
        66 | 77 => {
            assert_selection(world, &[division]);
            click_label(world, "Organise");
        }
        67 => return review(world, "Detach to independence", "31-relocating-division"),
        68 => return confirm(world, "32-deferred-review"),
        69 => {
            verify_request(world, division, waiting);
            assert_selection(world, &[division]);
            if world.resource::<Run>().waiting == 1 {
                let hash = digest(world);
                world.resource_mut::<Run>().digest = hash;
                let entry =
                    crate::hud_probe::rendered_button_geometry(world, "INDEPENDENT COMMANDS")
                        .expect("independence target");
                let point = world.get::<UiGlobalTransform>(entry).unwrap().translation;
                assert_eq!(personnel_ui::organisation_at(world, point), Some(None));
                click_at(world, point, MouseButton::Right, false);
                return false;
            }
            assert_eq!(world.resource::<Run>().digest, digest(world));
            assert!(world.resource::<CommandQueue>().is_empty());
            let reason = ech_sim::HandoffRejection::Pending.to_string();
            assert!(
                world
                    .query::<(&Text, &InheritedVisibility)>()
                    .iter(world)
                    .any(|(text, visible)| visible.get() && text.contains(&reason)),
                "missing visible blocker: {reason}"
            );
            eprintln!("Repeated handoff rejected without changing state: {reason}");
            capture_frame(world, "33-pending");
        }
        70 => {
            let hash = digest(world);
            world.resource_mut::<Run>().digest = hash;
            save_load::open_save(world);
            save_load::probe_enter_save_name(world, SAVE);
        }
        71 => save_load::probe_submit_save(world),
        72 if !save_load::probe_saved_notice(world) => return false,
        72 => {
            save_load::probe_close_notice(world);
            save_load::open_load(world);
        }
        73 => return save_load::probe_select_named_load(world, SAVE),
        74 => save_load::probe_submit_load(world),
        75 if !save_load::probe_loaded_notice(world) => return false,
        75 => save_load::probe_close_notice(world),
        76 => {
            assert_eq!(world.resource::<Run>().digest, digest(world));
            verify_request(world, division, waiting);
            personnel_ui::inspect(world, division);
        }
        78 => return control(world, "Cancel pending handoff", "34-reloaded-pending"),
        79 => {
            verify_request(world, division, HandoffStatus::Cancelled);
            capture_frame(world, "35-cancelled-relocation-retained");
        }
        _ => finish(
            world,
            "transfer, Battalion return, relocation setup via player command, pending save/reload and cancellation",
        ),
    }
    true
}

pub(super) fn advance(world: &mut World, step: u8) -> bool {
    let run = world.resource::<Run>();
    let side = run.side;
    if run.pending && step >= 65 {
        return pending(world, step, case::roots(side)[4], side);
    }
    let state = game(world);
    let original = run.destination.unwrap();
    let division = case::roots(side)[4];
    let army = case::unique(state, side, FormationKind::Army);
    let other = state
        .oob()
        .effective_children(army, state.clock().elapsed())
        .into_iter()
        .find(|f| f.id() != original)
        .expect("second Corps")
        .id();
    let last = state.handoff_for(division);
    let waiting = last.is_some_and(|r| matches!(r.status, HandoffStatus::Waiting(_)));
    let cancelled = last.is_some_and(|r| r.status == HandoffStatus::Cancelled);
    match step {
        44 => click_label(world, "Organise"),
        45 => {
            participation(world, original, false);
            return review(world, "Join operation", "15-operation-controls");
        }
        46 => return confirm(world, "16-join-review"),
        47 => {
            participation(world, original, true);
            capture_frame(world, "17-joined-operation");
        }
        48 => return review(world, "Remove from operation", "18-withdraw-controls"),
        49 => return confirm(world, "19-withdraw-review"),
        50 if waiting => {
            participation(world, original, true);
            return control(world, "Cancel pending handoff", "20-withdraw-pending");
        }
        50 => {
            participation(world, original, false);
            capture_frame(world, "20-withdrawn-in-command");
        }
        // A pending withdrawal leaves the Division in its operation. The
        // transfer must still be reviewed directly from active authority.
        51 | 52 if cancelled => participation(world, original, true),
        51 => return review(world, "Join operation", "21-rejoin-controls"),
        52 => return confirm(world, "22-rejoin-review"),
        53 => {
            participation(world, original, true);
            click_label(world, "Panels");
        }
        54 => {
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Assignment));
            let before = digest(world);
            world.resource_mut::<Run>().digest = before;
            let card = command_cards::card_entity(world, army).expect("Army shelf target");
            click(world, card, MouseButton::Right, false);
        }
        55 => {
            let row = personnel_ui::destination_row_entity(world, other).expect("other Corps");
            if !reveal(world, row, HudPanel::Assignment) {
                return false;
            }
            capture_frame(world, "23-live-corps-chooser");
            click(world, row, MouseButton::Left, false);
        }
        56 => return confirm(world, "24-transfer-review"),
        57 => {
            let record = last.expect("submitted transfer");
            assert_eq!(record.preview.action, HandoffAction::ReportTo(other));
            if waiting {
                participation(world, original, true);
                return control(world, "Cancel pending handoff", "25-transfer-pending");
            }
            assert_eq!(record.status, HandoffStatus::Completed);
            participation(world, other, false);
            capture_frame(world, "25-transferred-outside");
        }
        58 if cancelled => {
            participation(world, original, true);
            capture_frame(world, "26-cancelled");
        }
        59 if cancelled => finish(world, "pending transfer and cancellation"),
        58 => select_battalion(world, division),
        59 => {
            if !world.resource::<HudLayout>().visible(HudPanel::Assignment) {
                click_label(world, "Organise");
            }
        }
        60 => return review(world, "Detach to independence", "26-battalion-controls"),
        61 => return confirm(world, "27-battalion-review"),
        62 => {
            assert_battalion(world, army, true);
            return review(
                world,
                "Return to organic command",
                "28-battalion-independent",
            );
        }
        63 => return confirm(world, "29-return-review"),
        64 => {
            assert_battalion(world, army, false);
            capture_frame(world, "30-battalion-restored");
        }
        _ => finish(
            world,
            "live transfer, Battalion independence and organic return",
        ),
    }
    true
}
