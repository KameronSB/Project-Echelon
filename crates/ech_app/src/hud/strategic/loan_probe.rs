//! ECH_LOAN_ROUTE=1 exercises real OOB Ctrl-selection and explicit temporary
//! loan creation, single-member return and dissolution on a fresh Free Play run.
use super::*;
use crate::{
    battle_groups::{Action, BattleGroupUi},
    oob_panel as oob,
};
use ech_sim::UnitId;

fn loans(world: &World) -> [UnitId; 2] {
    let original = world.resource::<Run>().before.as_ref().expect("snapshot");
    let [donor, ..] = case::roots(FactionId::SideA);
    let ids = original.effective_operational_manoeuvre_battalion_ids(donor);
    [ids[0], ids[1]]
}

fn button(world: &mut World, action: Action) {
    let target = world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(id, a)| (*a == action).then_some(id))
        .unwrap_or_else(|| panic!("missing battle group button {action:?}"));
    assert!(
        world
            .get::<UiButtonEnabled>(target)
            .is_some_and(|enabled| enabled.0),
        "inactive {action:?}"
    );
    click(world, target, MouseButton::Left, false);
}

fn check_membership(world: &World, host: FormationId, expected: &[UnitId]) {
    let state = game(world);
    let original = world
        .resource::<Run>()
        .before
        .as_ref()
        .expect("initial state");
    let [donor, ..] = case::roots(FactionId::SideA);
    assert!(world.resource::<CommandQueue>().is_empty());
    assert_eq!(state.clock().elapsed(), original.clock().elapsed());
    assert!(state.units().eq(original.units()), "physical units changed");
    assert_eq!(
        state.oob().formation(host).unwrap().hq_unit(),
        original.oob().formation(host).unwrap().hq_unit()
    );
    let group = state.battle_group_for_host(host);
    assert_eq!(group.is_some(), !expected.is_empty());
    if let Some(group) = group {
        assert_eq!(
            group
                .loans
                .iter()
                .map(|loan| loan.unit_id)
                .collect::<Vec<_>>(),
            expected
        );
        for loan in &group.loans {
            assert_eq!(
                loan.formation,
                state
                    .oob()
                    .battalion_formation_for_unit(loan.unit_id)
                    .unwrap()
                    .id()
            );
        }
    }
    assert_eq!(
        case::battalions(state, host),
        case::battalions(original, host) + expected.len()
    );
    assert_eq!(
        case::battalions(state, donor),
        case::battalions(original, donor) - expected.len()
    );
    for id in loans(world) {
        let initial = original.oob().battalion_formation_for_unit(id).unwrap();
        let current = state.oob().battalion_formation_for_unit(id).unwrap();
        assert_eq!(current.id(), initial.id());
        assert_eq!(
            current.administrative_parent(),
            initial.administrative_parent()
        );
        let parent = state
            .oob()
            .effective_parent(current.id(), state.clock().elapsed())
            .map(|f| f.id());
        assert_eq!(
            parent,
            if expected.contains(&id) {
                Some(host)
            } else {
                initial.administrative_parent()
            }
        );
        assert_eq!(
            state.unit_supply_status(id).map(|s| s.stock),
            original.unit_supply_status(id).map(|s| s.stock)
        );
    }
}

pub(super) fn route(world: &mut World, step: u8) -> bool {
    let [_, host, ..] = case::roots(FactionId::SideA);
    if step == 1 {
        world.resource_mut::<Run>().before = Some(game(world).clone());
        let point = oob::probe_view_point(world, 2).expect("visible Units tab");
        click_tray(world, point, false);
        return true;
    }
    let ids = loans(world);
    if step <= 7 {
        assert_presentation_only(world);
    }
    match step {
        2 | 3 => {
            let point = oob::probe_unit_row_point(world, ids[usize::from(step - 2)])
                .expect("visible physical donor");
            click_tray(world, point, step == 3);
        }
        4 => {
            let selection = world.resource::<MapSelection>();
            assert_eq!(selection.units().iter().collect::<Vec<_>>(), ids);
            assert!(world.resource::<FormationSelection>().is_empty());
            capture_frame(world, "01-loan-sources");
            let target = world
                .query::<(Entity, &ToolbarAction)>()
                .iter(world)
                .find_map(|(id, action)| {
                    (*action == ToolbarAction::CreateBattleGroup).then_some(id)
                })
                .expect("battle group entry");
            if !reveal(world, target, HudPanel::Toolbar) {
                return false;
            }
            click(world, target, MouseButton::Left, false);
        }
        5 => {
            let ui = world.resource::<BattleGroupUi>();
            assert!(ui.blocks_simulation(), "battle group review unavailable");
            if ui.probe_review().0 != Some(host) {
                button(world, Action::NextHost);
                return false;
            }
            button(world, Action::Preview);
        }
        6 => {
            let (_, preview, feedback) = world.resource::<BattleGroupUi>().probe_review();
            let preview = preview.unwrap_or_else(|| panic!("missing loan preview: {feedback}"));
            assert_eq!(preview.host, host);
            assert!(preview.required_handoffs.is_empty());
            assert_eq!(
                preview
                    .roster
                    .iter()
                    .filter(|member| member.loan)
                    .map(|member| member.unit_id)
                    .collect::<Vec<_>>(),
                ids
            );
            capture_frame(world, "02-loan-preview");
        }
        7 => button(world, Action::Confirm),
        8 => {
            check_membership(world, host, &ids);
            capture_frame(world, "03-two-attached");
            button(world, Action::Toggle(ids[0]));
        }
        9 => button(world, Action::Preview),
        10 => {
            check_membership(world, host, &ids);
            capture_frame(world, "04-one-return-preview");
            button(world, Action::Confirm);
        }
        11 => {
            check_membership(world, host, &ids[1..]);
            capture_frame(world, "05-one-returned");
            button(world, Action::Dissolve);
        }
        12 => button(world, Action::Confirm),
        13 => {
            check_membership(world, host, &[]);
            capture_frame(world, "06-group-dissolved");
            button(world, Action::Close);
        }
        _ => {
            check_membership(world, host, &[]);
            assert!(!world.resource::<BattleGroupUi>().blocks_simulation());
            eprintln!(
                "Project Echelon temporary group PASS. Physical {ids:?} loaned to {host:?}, one removed, remaining loan returned on dissolve. Paused tick, unit identities, HQ, stock and organic parents preserved."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
