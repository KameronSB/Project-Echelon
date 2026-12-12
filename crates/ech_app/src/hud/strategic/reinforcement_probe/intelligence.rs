//! Instrumented Bevy pointer route through the real policy and review queue.
//! Only selection, fixed-tick advancement and screenshot timing are adapters.
use super::*;
use crate::{
    operational_ui::{
        InspectorState,
        dossier::{IntelligenceControl as C, Page, intelligence_button, visible_page},
    },
    toolbar::{ToolbarContext, ToolbarState},
};
use ech_sim::{
    CommanderAction as Action, CommanderMode as Mode, DecisionOutcome as Outcome, RequestStatus,
};

fn select(world: &mut World, id: FormationId) {
    world.resource_mut::<InspectorState>().focus_formation();
    world.resource_mut::<FormationSelection>().select(id);
    world
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::FormationSelection);
    world
        .resource_mut::<HudLayout>()
        .open_details(crate::hud::HudDetails::Selection);
    crate::hud::refresh_layout(world);
}

fn press(world: &mut World, control: C) {
    let entity = intelligence_button(world, control)
        .unwrap_or_else(|| panic!("Missing {control:?} on {:?}", visible_page(world)));
    click(world, entity, MouseButton::Left, false);
}

fn tick(world: &mut World) {
    world
        .resource_mut::<SimulationResource>()
        .advance_one_tick();
}

pub(super) fn advance(world: &mut World, step: u8) -> bool {
    let assisted = FormationId::new(110);
    let delegated = FormationId::new(140);
    let reporter = FormationId::new(112);
    let reserve = FormationId::new(115);
    let corps = game(world)
        .oob()
        .effective_parent(reporter, game(world).clock().elapsed())
        .map(ech_sim::FormationRecord::id);
    // A tall permission list or a wrapped explanation can put its action
    // below the fold. Use the same paging controls as a player.
    let target = match step {
        14 => Some(C::Manage),
        15 => Some(C::Suspend),
        17 => Some(C::Permissions),
        24 => Some(C::Requests),
        5 | 30 => Some(C::Approve),
        _ => None,
    };
    if let Some(target) = target
        && intelligence_button(world, target).is_none()
    {
        press(world, if step == 17 { C::Up } else { C::Down });
        return false;
    }
    match step {
        0 => configure(world),
        1 => {
            focus_boundary(world);
            assert!(corps.is_some(), "launch with ECH_COMMANDER_DEMO=1");
            select(world, assisted);
        }
        2 | 10 | 21 | 27 => press(world, C::Open),
        3 => {
            assert_eq!(visible_page(world), Some(Page::Intelligence));
            assert_eq!(game(world).commander_policy(assisted).mode, Mode::Manual);
            capture_frame(world, "01-manual");
            press(world, C::Mode(Mode::Assisted));
        }
        4 | 12 | 18 | 25 | 29 => tick(world),
        5 => {
            let d = game(world).commander_decision(assisted).unwrap();
            assert_eq!(d.action, Action::Suspend);
            assert!(d.can_approve());
            assert_eq!(game(world).intelligence_diagnostics().submissions, 0);
            capture_frame(world, "02-recommendation");
            press(world, C::Approve);
        }
        6 => {
            assert_eq!(
                game(world).commander_last_action(assisted).unwrap().outcome,
                Outcome::Accepted
            );
            capture_frame(world, "03-approved");
            press(world, C::Staff);
        }
        7 => press(world, C::Down),
        8 => capture_frame(world, "04-staff"),
        9 => select(world, delegated),
        11 | 22 => press(world, C::Mode(Mode::Delegated)),
        13 => {
            let d = game(world).commander_decision(delegated).unwrap();
            assert_eq!(d.outcome, Outcome::Blocked);
            capture_frame(world, "05-blocked");
            press(world, C::Permissions);
        }
        14 => press(world, C::Manage),
        15 => press(world, C::Suspend),
        16 => capture_frame(world, "06-permissions"),
        17 => press(world, C::Permissions),
        19 => {
            let d = game(world).commander_last_action(delegated).unwrap();
            assert_eq!(d.action, Action::Suspend);
            assert_eq!(d.outcome, Outcome::Executed);
            capture_frame(world, "07-delegated");
        }
        20 => select(world, reporter),
        23 => press(world, C::Permissions),
        24 => press(world, C::Requests),
        26 => {
            assert_eq!(
                game(world)
                    .commander_requests(reporter)
                    .next()
                    .unwrap()
                    .status,
                RequestStatus::Pending
            );
            capture_frame(world, "08-report");
            select(world, corps.unwrap());
        }
        28 => press(world, C::Mode(Mode::Assisted)),
        30 => {
            let d = game(world).commander_decision(corps.unwrap()).unwrap();
            assert_eq!(d.action, Action::CommitReserve(reserve));
            assert!(d.request.is_some());
            capture_frame(world, "09-reserve-request");
            press(world, C::Approve);
        }
        31 => {
            let state = game(world);
            assert_eq!(
                state.commander_requests(reporter).next().unwrap().status,
                RequestStatus::Resolved
            );
            assert_eq!(state.reserve_formation(reserve).unwrap().committed.len(), 4);
            capture_frame(world, "10-committed");
        }
        32 => {}
        _ => {
            eprintln!(
                "Project Echelon intelligence PASS. Bevy pointer input, selection and fixed-tick adapters. No physical mouse acceptance."
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
