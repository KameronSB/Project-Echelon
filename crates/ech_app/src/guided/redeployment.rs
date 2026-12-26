//! Read-only checkpoints for the strategic redeployment reviews. The guide
//! observes the country receipt, then follows the admitted physical IDs.
use super::*;
use crate::toolbar::ActiveMapTool;
use ech_sim::RedeploymentPhase as Phase;

const RIDER: UnitId = UnitId::new(1002);
const WALKER: UnitId = UnitId::new(1008);
const BORDER: Cell = Cell::new(0, 2);
const NORTH: Cell = Cell::new(-5, -7);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Mode,
    Send(Cell),
    Moving,
    Redirect,
    Assembled,
    HeldLine,
    LoanArrived,
    Faster,
    Both,
    Stopped,
    Recovered,
}

impl Stage {
    pub(super) fn anchor(self, guide: &Guide, state: &GameState) -> Option<Cell> {
        match self {
            Self::Send(cell) => Some(cell),
            Self::Redirect => Some(NORTH),
            Self::Mode => {
                let id = if Evidence::single(guide) {
                    RIDER
                } else {
                    state.oob().formation(guide.owner?)?.hq_unit()?
                };
                Some(state.unit(id)?.position())
            }
            _ => guide.journey.target,
        }
    }
}

const PICK: Step = Step(
    Goal::Select(RIDER),
    "Pick Battalion 1002",
    "Stay paused. Click U1002 at (-3, -1). If a list opens, choose its numbered row.",
);
const MODE: Step = Step(
    Goal::Journey(Stage::Mode),
    "Choose Redeploy",
    "Choose Redeploy on the toolbar or press B. A normal right-click would march or attack. Redeployment needs friendly ground throughout.",
);
const SEND: Step = Step(
    Goal::Journey(Stage::Send(MARCH)),
    "Give a destination",
    "Right-click (-7, 6) without Shift. Check the accepted count. If a member is excluded, check its combat status and route before retrying.",
);
const TRAVEL: Step = Step(
    Goal::Journey(Stage::Moving),
    "Follow the first move",
    "Press Space. Preparation costs time and limits Battalion organisation. Watch the selected route as the first member crosses a hex.",
);
const ARRIVE: Step = Step(
    Goal::Journey(Stage::Assembled),
    "Wait for reassembly",
    "Run until every member finishes unloading. A full stack can delay arrival. They hold until another order or Resume plan.",
);

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Goal::Journey;
    use Stage::*;
    match key {
        "redeploy-compare" => &[
            PICK,
            MODE,
            SEND,
            TRAVEL,
            Step(
                Journey(Faster),
                "Compare the two journeys",
                "Watch U1002 finish reassembly while U1008 is still marching from the same distance. Both must start at tick zero.",
            ),
            Step(
                Journey(Both),
                "Wait for the march",
                "Keep running until both counters share (-7, 6). U1008 marches at ordinary speed and avoids the transport penalty.",
            ),
        ],
        "redeploy-division" => &[
            Step(
                Journey(Mode),
                "Move 1st Division",
                "The 1st Division is selected. Check the HQ and nine Battalions. Choose Redeploy or press B.",
            ),
            SEND,
            TRAVEL,
            ARRIVE,
        ],
        "redeploy-army" => &[
            Step(
                Journey(Mode),
                "Move the whole Army",
                "Keep the Army selected. Choose Redeploy or press B to address both Corps and their physical HQs.",
            ),
            SEND,
            TRAVEL,
            Step(
                Journey(Assembled),
                "Inspect both Corps",
                "Keep running. Each Corps assembles its own subordinates near the target. Watch for the last Battalion and HQ to finish.",
            ),
        ],
        "redeploy-front" => &[
            Step(
                Journey(Mode),
                "Override Corps duties",
                "3rd Division holds a sector for Corps 2. Choose Redeploy or press B. No transfer is needed. Moving may leave a gap.",
            ),
            SEND,
            TRAVEL,
            Step(
                Journey(HeldLine),
                "Check the manual hold",
                "Let the Division assemble. The Corps line and parent must remain in place. After this check, Resume plan returns control.",
            ),
        ],
        "redeploy-redirect" => &[
            MODE,
            SEND,
            Step(
                Journey(Moving),
                "Start, then pause",
                "Press Space. Watch for a first step along the route, then pause with Space before the journey ends.",
            ),
            Step(
                Journey(Redirect),
                "Replace the journey",
                "Pause while travelling. With Redeploy active, right-click (-5, -7) without Shift. If you arrived already, reopen the review.",
            ),
            Step(
                Journey(Assembled),
                "Check the new assembly",
                "Resume with Space. The Division must finish at its new positions. A rejected order leaves the old route in place.",
            ),
        ],
        "redeploy-interrupt" => &[
            PICK,
            MODE,
            Step(
                Journey(Send(BORDER)),
                "Race for the border",
                "Right-click (0, 2) while paused. Country B is marching there. If the cell turns hostile before your order, reopen the review.",
            ),
            TRAVEL,
            Step(
                Journey(Stopped),
                "Watch the approach close",
                "Keep running. U2004 must capture (0, 2). U1002 must stop on friendly ground. Afterwards, redirect to a safe destination.",
            ),
        ],
        "redeploy-recover" => &[
            PICK,
            MODE,
            SEND,
            TRAVEL,
            ARRIVE,
            Step(
                Journey(Recovered),
                "Restore organisation",
                "Let U1002 rest. Watch ORG rise above the value at arrival. A new order or combat can interrupt recovery.",
            ),
        ],
        "redeploy-group" => &[
            Step(
                Journey(Mode),
                "Move the battle group",
                "U1020 is on loan to 1st Division. Keep the host selected and choose Redeploy or press B.",
            ),
            SEND,
            TRAVEL,
            Step(
                Journey(LoanArrived),
                "Verify the loan",
                "Keep running until the host and U1020 reach their own positions. The loan should still appear in the command hierarchy.",
            ),
        ],
        _ => &[],
    }
}

#[derive(Default)]
pub(super) struct Evidence {
    target: Option<Cell>,
    orders: Vec<(UnitId, Cell)>,
    receipt: u64,
    line: Option<(FormationId, ech_sim::FrontLineOrderId)>,
    loan: Option<(ech_sim::BattleGroupId, u64, FormationId)>,
    travel_org: Option<u16>,
    arrival_org: Option<u16>,
}

impl Evidence {
    pub(super) fn opening(state: &GameState) -> Self {
        let line = parent(state, THIRD)
            .and_then(|corps| Some((corps, state.front_line_order_for_formation(corps)?.id())));
        let loan = state.battle_group_for_host(FIRST).and_then(|group| {
            let member = group.loans.iter().find(|loan| loan.unit_id == LOAN)?;
            let organic = state.oob().administrative_parent(member.formation)?.id();
            Some((group.id, member.assignment_sequence, organic))
        });
        Self {
            line,
            loan,
            ..default()
        }
    }

    pub(super) fn reset_progress(&mut self) {
        *self = Self {
            line: self.line,
            loan: self.loan,
            ..default()
        };
    }

    fn single(guide: &Guide) -> bool {
        guide
            .steps
            .first()
            .is_some_and(|s| matches!(s.0, Goal::Select(RIDER | fire::HEAVY | support::HEAVY)))
    }

    fn recipients(world: &World, guide: &Guide) -> Vec<UnitId> {
        let map = world.resource::<MapSelection>();
        let commands = world.resource::<FormationSelection>();
        if Self::single(guide) {
            if let Some(Step(Goal::Select(unit), ..)) = guide.steps.first()
                && commands.is_empty()
                && map.single_selected_unit() == Some(*unit)
            {
                return vec![*unit];
            }
        } else if let Some(owner) = guide.owner
            && commands.iter().eq([owner])
            && map.units().is_empty()
        {
            return world
                .resource::<SimulationResource>()
                .state()
                .player_order_units(owner);
        }
        Vec::new()
    }

    pub(super) fn reached(&self, world: &World, guide: &Guide, stage: Stage) -> bool {
        use Stage::*;
        let state = world.resource::<SimulationResource>().state();
        let outcome = world.resource::<CommandOutcome>();
        let redeploy = *world.resource::<ActiveMapTool>() == ActiveMapTool::Redeploy;
        if stage == Mode {
            return redeploy && !Self::recipients(world, guide).is_empty();
        }
        if matches!(stage, Send(_) | Redirect) {
            let cell = if let Send(cell) = stage { cell } else { NORTH };
            if outcome.player_order_revision <= guide.order_revision
                || !outcome.player_order_redeploy
                || outcome.player_order_append
                || outcome.player_order_target != Some(cell)
            {
                return false;
            }
            let Some(group) = &outcome.player_order else {
                return false;
            };
            if stage == Redirect
                && (self.target != Some(MARCH)
                    || !outcome.redirected_in_transit
                    || self.receipt.checked_add(1) != Some(outcome.player_order_revision))
            {
                return false;
            }
            if guide
                .steps
                .iter()
                .any(|step| step.0 == Goal::Journey(Faster))
                && ![RIDER, WALKER].into_iter().all(|id| {
                    state.order(id).is_some_and(|o| {
                        o.issued_at() == ech_sim::SimTick::ZERO && o.destination() == Some(MARCH)
                    })
                })
            {
                return false;
            }
            let ids = Self::recipients(world, guide);
            return !ids.is_empty()
                && group.unassigned.is_empty()
                && group.assigned.iter().map(|a| a.unit_id).eq(ids)
                && group.assigned.iter().all(|a| {
                    state.has_player_order(a.unit_id)
                        && state
                            .order(a.unit_id)
                            .is_some_and(|o| o.waypoint_count() == 1)
                        && state
                            .redeployment(a.unit_id)
                            .is_some_and(|s| s.destination == a.destination)
                });
        }
        if self.orders.is_empty() || self.receipt != outcome.player_order_revision {
            return false;
        }
        let matches = |id, dest| {
            state
                .redeployment(id)
                .filter(|s| s.destination == dest && state.has_player_order(id))
        };
        if stage == Moving {
            return self.orders.iter().any(|&(id, dest)| {
                matches(id, dest)
                    .is_some_and(|s| s.completed_edges > 0 && s.phase == Phase::Travelling)
            });
        }
        let at = |id, cell| {
            state
                .unit(id)
                .is_some_and(|u| u.position() == cell && u.is_on_map())
                && state.occupants_at(cell).contains(&id)
        };
        if stage == Stopped {
            return state.control_at(BORDER)
                == Some(TerritorialControl::Controlled(FactionId::SideB))
                && at(UnitId::new(2004), BORDER)
                && matches(RIDER, BORDER).is_some_and(|s| {
                    s.phase == Phase::Interrupted && s.blocked_at == Some(BORDER)
                })
                && state.unit(RIDER).is_some_and(|u| {
                    state.control_at(u.position())
                        == Some(TerritorialControl::Controlled(FactionId::SideA))
                });
        }
        if !self.orders.iter().all(|&(id, dest)| {
            at(id, dest)
                && matches(id, dest).is_some_and(|s| {
                    s.phase == Phase::Arrived && s.completed_edges == s.total_edges
                })
        }) {
            return false;
        }
        match stage {
            Assembled => true,
            HeldLine => self.line.is_some() && self.line == Self::opening(state).line,
            LoanArrived => {
                self.orders.iter().any(|&(id, _)| id == LOAN)
                    && self.loan.is_some()
                    && self.loan == Self::opening(state).loan
            }
            Faster => {
                state.order(WALKER).is_some_and(|o| {
                    o.issued_at() == ech_sim::SimTick::ZERO
                        && o.status().is_active()
                        && o.destination() == Some(MARCH)
                }) && !at(WALKER, MARCH)
                    && state.redeployment(WALKER).is_none()
            }
            Both => {
                at(WALKER, MARCH)
                    && state.order(WALKER).is_some_and(|o| {
                        o.issued_at() == ech_sim::SimTick::ZERO
                            && o.status() == ech_sim::OrderStatus::Completed
                    })
            }
            Recovered => self
                .travel_org
                .zip(self.arrival_org)
                .is_some_and(|(during, arrival)| {
                    state.unit(RIDER).is_some_and(|u| {
                        during < u.maximum_organisation().value()
                            && arrival >= during
                            && u.organisation().value() > arrival
                    })
                }),
            _ => false,
        }
    }

    pub(super) fn track(&mut self, outcome: &CommandOutcome) {
        // Rejected orders and unrelated selections preserve this journey.
        if self.receipt.checked_add(1) == Some(outcome.player_order_revision)
            && outcome.player_order.as_ref().is_none_or(|g| {
                g.assigned
                    .iter()
                    .all(|a| !self.orders.iter().any(|&(id, _)| id == a.unit_id))
            })
        {
            self.receipt = outcome.player_order_revision;
        }
    }

    pub(super) fn record(&mut self, world: &World, stage: Stage) {
        let state = world.resource::<SimulationResource>().state();
        let outcome = world.resource::<CommandOutcome>();
        let org = || state.unit(RIDER).map(|u| u.organisation().value());
        match stage {
            Stage::Send(_) | Stage::Redirect => {
                self.orders = outcome
                    .player_order
                    .iter()
                    .flat_map(|g| g.assigned.iter().map(|a| (a.unit_id, a.destination)))
                    .collect();
                self.target = outcome.player_order_target;
                self.receipt = outcome.player_order_revision;
                self.travel_org = None;
                self.arrival_org = None;
            }
            Stage::Moving => {
                self.travel_org = org();
            }
            Stage::Assembled => self.arrival_org = org(),
            _ => {}
        }
    }
}

pub(super) fn highlight(world: &mut World, guide: &Guide, stage: Stage) -> Option<Rect> {
    match stage {
        Stage::Mode => button_rect(world, ToolbarAction::Redeploy),
        Stage::Send(cell) => cell_rect(world, cell),
        Stage::Redirect if *world.resource::<ActiveMapTool>() != ActiveMapTool::Redeploy => {
            button_rect(world, ToolbarAction::Redeploy)
        }
        Stage::Redirect => cell_rect(world, NORTH),
        _ if world.resource::<ClockControl>().is_paused() => {
            button_rect(world, ClockButtonAction::PauseToggle)
        }
        _ => {
            let state = world.resource::<SimulationResource>().state();
            let anchor = if Evidence::single(guide) {
                world.resource::<MapSelection>().single_selected_unit()
            } else {
                guide
                    .owner
                    .and_then(|id| state.oob().formation(id)?.hq_unit())
            };
            if matches!(stage, Stage::Moving | Stage::Recovered) {
                anchor.and_then(|id| unit_rect(world, id))
            } else {
                cell_rect(world, guide.journey.target?)
            }
        }
    }
}

// This probe only supplies pointer edges to the same controls as a player.
// Waiting never edits guide progress, camera, time or simulation state.
#[derive(Resource, Default)]
struct Driver {
    drag: Option<Vec2>,
    sample_frames: bool,
    samples: Vec<std::time::Instant>,
    up: Option<(Vec2, MouseButton)>,
    ctrl: bool,
    previous: Option<(usize, Vec2)>,
    issued: Option<usize>,
    captured: Option<usize>,
    settled: Option<usize>,
    located: Option<usize>,
    waiting: u16,
}

pub(super) fn smoke(world: &mut World, step: u8, directory: &std::path::Path) -> bool {
    use super::roles::Stage as Role;
    use crate::clock::SpeedLevel;
    use Stage::*;
    if step == 10 {
        world.init_resource::<Driver>();
        world.resource_mut::<Driver>().sample_frames = std::env::var_os("ECH_UX_METRICS").is_some();
        let speed = button_rect(world, ClockButtonAction::SelectSpeed(SpeedLevel::Three))
            .expect("visible speed");
        probe_point(world, speed.center(), None);
        return true;
    }
    if step < 14 {
        return true;
    }
    if step == 15 {
        eprintln!(
            "Project Echelon guided {} smoke PASS",
            std::env::var("ECH_GUIDED_LESSON").unwrap_or_default()
        );
        world.write_message(bevy::app::AppExit::Success);
        return true;
    }
    if let Some(point) = world.resource_mut::<Driver>().drag.take() {
        probe_point(world, point, Some((MouseButton::Left, Edge::Held)));
        world.resource_mut::<Driver>().up = Some((point, MouseButton::Left));
        return false;
    }
    if let Some((point, button)) = world.resource_mut::<Driver>().up.take() {
        if world.resource::<Driver>().ctrl {
            world
                .resource_mut::<crate::session::ReviewBrowserProbe>()
                .key = Some(KeyCode::ControlLeft);
            world.resource_mut::<Driver>().ctrl = false;
        }
        probe_point(world, point, Some((button, Edge::Up)));
        return false;
    }
    let guide = world.resource::<Guide>();
    let index = guide.index;
    if world.resource::<Driver>().settled != Some(index) {
        world.resource_mut::<Driver>().samples.clear();
        world.resource_mut::<Driver>().settled = Some(index);
        world.resource_mut::<Driver>().waiting = 0;
        world
            .resource_mut::<crate::session::ReviewBrowserProbe>()
            .settle = 4;
        return false;
    }
    // Dwell only in the opt-in native capture, after the layout has settled.
    // Save raw frame intervals so presentation and headless data stay separate.
    if world.resource::<Driver>().sample_frames && (index <= 1 || guide.current().is_none()) {
        let mut driver = world.resource_mut::<Driver>();
        if driver.samples.len() < 201 {
            driver.samples.push(std::time::Instant::now());
            if driver.samples.len() == 201 {
                let rows = driver
                    .samples
                    .windows(2)
                    .map(|w| w[1].duration_since(w[0]).as_nanos().to_string())
                    .collect::<Vec<_>>();
                std::fs::write(
                    directory.join(format!("frame-ns-{index}.txt")),
                    rows.join("\n"),
                )
                .expect("native frame intervals");
            }
            return false;
        }
    }
    let guide = world.resource::<Guide>();
    let tick = world
        .resource::<SimulationResource>()
        .clock()
        .elapsed()
        .value();
    let Some(goal) = guide.current() else {
        assert!(guide.observed.iter().all(|&seen| seen));
        if let Some(receipt) =
            design::result(world, guide).or_else(|| industry::result(world, guide))
        {
            eprintln!("Project Echelon observed {receipt}");
        }
        if !guide
            .steps
            .iter()
            .any(|s| s.0 == Goal::Fire(fire::Stage::Allocated))
        {
            check_fronts(world);
        }
        eprintln!(
            "Project Echelon observed all {index} stages at tick {tick} for {:?}",
            guide.journey.orders
        );
        crate::hud_probe::save_screenshot(world, directory.join("05-complete.ppm"));
        return true;
    };
    if goal == Goal::Design(design::Stage::Edit(crate::designer::Action::Collapse, 0))
        && !super::designer_probe::map_gestures(world)
    {
        return false;
    }
    let hidden = matches!(goal, Goal::Design(stage @ design::Stage::Edit(..)) if stage.marker(world).is_none());
    if (hidden
        || matches!(
            goal,
            Goal::Journey(Send(_) | Redirect) | Goal::Role(Role::Race(_)) | Goal::Order(..)
        ))
        && world.resource::<Driver>().located != Some(index)
    {
        let point = button_rect(world, Control::Locate)
            .expect("guide Find button")
            .center();
        probe_point(world, point, None);
        world.resource_mut::<Driver>().located = Some(index);
        world
            .resource_mut::<crate::session::ReviewBrowserProbe>()
            .settle = 12;
        return false;
    }
    let guide = world.resource::<Guide>();
    if world.resource::<Driver>().captured != Some(index) {
        eprintln!(
            "Project Echelon guide step {index} {goal:?} tick={tick} admitted={:?}",
            guide.journey.orders
        );
        world.resource_mut::<Driver>().captured = Some(index);
        if matches!(
            goal,
            Goal::Role(_)
                | Goal::Fire(_)
                | Goal::Design(_)
                | Goal::Industry(_)
                | Goal::Support(_)
                | Goal::Select(_)
                | Goal::Order(..)
                | Goal::Lend
                | Goal::Return
                | Goal::Journey(
                    Send(_)
                        | Moving
                        | Redirect
                        | Recovered
                        | Faster
                        | Assembled
                        | HeldLine
                        | Stopped
                        | LoanArrived
                )
        ) {
            crate::hud_probe::save_screenshot(world, directory.join(format!("stage-{index}.ppm")));
        }
        world
            .resource_mut::<crate::session::ReviewBrowserProbe>()
            .settle = 5;
        return false;
    }
    if world.resource::<Driver>().issued == Some(index) {
        // Held observes the next combat exchange after Resume. The normal
        // 45-frame input timeout can expire before that tick on a fast GPU.
        // Keep the outer bounded probe deadline and the actual hold check.
        if matches!(
            goal,
            Goal::Design(design::Stage::Held | design::Stage::Running)
        ) && !world.resource::<ClockControl>().is_paused()
        {
            return false;
        }
        if matches!(
            goal,
            Goal::Select(_)
                | Goal::Design(_)
                | Goal::Support(
                    support::Stage::Attack | support::Stage::Inspect(_) | support::Stage::Release
                )
                | Goal::Fire(fire::Stage::PolicySet(..))
                | Goal::Journey(Mode | Send(_) | Redirect)
                | Goal::Order(..)
                | Goal::Role(Role::Race(_) | Role::Engage)
        ) {
            world.resource_mut::<Driver>().waiting += 1;
            let frames = world.resource::<Driver>().waiting;
            if frames == 30 {
                crate::hud_probe::save_screenshot(world, directory.join("miss.ppm"));
            }
            if frames > 45 {
                let outcome = world.resource::<CommandOutcome>();
                let selection = world.resource::<MapSelection>();
                panic!(
                    "Unobserved {goal:?}. Target {:?}, selected {:?}, result {:?}, feedback {:?}",
                    outcome.player_order_target,
                    selection.units(),
                    outcome.player_order,
                    world
                        .get_resource::<crate::selection::ContextualOrderFeedback>()
                        .map(|f| f.message())
                );
            }
        }
        return false;
    }
    let paused = world.resource::<ClockControl>().is_paused();
    if world
        .get_resource::<crate::save_load::SaveLoad>()
        .is_some_and(|s| s.blocks_gameplay())
        || world.resource::<HudLayout>().visible(HudPanel::Menu)
        || matches!(goal, Goal::Fire(fire::Stage::Save | fire::Stage::Load))
    {
        return fire::persistence_input(world, goal, directory);
    }
    if matches!(goal, Goal::Lend | Goal::Return | Goal::Role(Role::Transfer)) {
        let (rect, ctrl) = match goal {
            Goal::Lend => {
                let choice = button_rect(world, crate::personnel_ui::TransferChoice::Target(FIRST))
                    .or_else(|| button_rect(world, GroupAction::Confirm));
                if choice.is_some() {
                    (choice, false)
                } else {
                    (unit_rect(world, HQ), true)
                }
            }
            Goal::Return => (return_control(world), false),
            _ => (
                crate::personnel_ui::assignment_picker(world, FormationId::new(20051))
                    .and_then(|id| entity_rect(world, id)),
                false,
            ),
        };
        let mut driver = world.resource_mut::<Driver>();
        driver.waiting += 1;
        if driver.waiting == 60 {
            crate::hud_probe::save_screenshot(world, directory.join("miss.ppm"));
            return false;
        }
        assert!(driver.waiting < 95, "Missing command control {goal:?}");
        let Some(point) = rect.map(|r| r.center()) else {
            return false;
        };
        if driver.previous == Some((index, point)) {
            return false;
        }
        driver.previous = Some((index, point));
        driver.ctrl = ctrl;
        driver.up = ctrl.then_some((point, MouseButton::Right));
        let attempt = driver.waiting;
        crate::hud_probe::save_screenshot(
            world,
            directory.join(format!("action-{index}-{attempt}.ppm")),
        );
        let mut probe = world.resource_mut::<crate::session::ReviewBrowserProbe>();
        if ctrl {
            probe.key = Some(KeyCode::ControlLeft);
        } else {
            probe.settle = 8;
        }
        probe_point(
            world,
            point,
            ctrl.then_some((MouseButton::Right, Edge::Down)),
        );
        return false;
    }
    let (rect, button) = match goal {
        Goal::Select(id) => (unit_rect(world, id), Some(MouseButton::Left)),
        Goal::Order(_, cell) => (cell_rect(world, cell), Some(MouseButton::Right)),
        Goal::Role(stage @ (Role::Race(_) | Role::Engage)) => {
            (cell_rect(world, stage.anchor()), Some(MouseButton::Right))
        }
        Goal::Design(stage @ design::Stage::Target) => {
            (stage.marker(world), Some(MouseButton::Right))
        }
        Goal::Design(stage @ design::Stage::Inspect) => {
            (stage.marker(world), Some(MouseButton::Left))
        }
        Goal::Design(design::Stage::Named) => {
            let mut driver = world.resource_mut::<Driver>();
            let typing = driver.waiting == 0;
            driver.waiting += 1;
            if !typing {
                driver.issued = Some(index);
            }
            let mut probe = world.resource_mut::<crate::session::ReviewBrowserProbe>();
            if typing {
                probe.text = Some("1st Infantry Regiment");
            } else {
                probe.key = Some(KeyCode::Enter);
            }
            return false;
        }
        Goal::Design(stage @ design::Stage::Edit(crate::designer::Action::Drag, _)) => {
            let point = stage.marker(world).expect("designer title bar").center();
            let mut driver = world.resource_mut::<Driver>();
            driver.drag = Some(point + Vec2::new(86., 22.));
            driver.issued = Some(index);
            probe_point(world, point, Some((MouseButton::Left, Edge::Down)));
            return false;
        }
        Goal::Design(stage) => (stage.marker(world), None),
        Goal::Industry(industry::Stage::Run) if !paused => return false,
        Goal::Industry(stage) => (stage.marker(world), None),
        Goal::Support(stage @ support::Stage::Attack) => {
            (stage.marker(world), Some(MouseButton::Right))
        }
        Goal::Support(stage @ support::Stage::Inspect(_)) => {
            (stage.marker(world), Some(MouseButton::Left))
        }
        Goal::Support(stage) if stage == support::Stage::Release || paused => {
            (stage.marker(world), None)
        }
        Goal::Support(_) => return false,
        Goal::Fire(stage @ fire::Stage::PolicySet(..)) => (stage.marker(world), None),
        Goal::Fire(stage) if paused => (stage.marker(world), None),
        Goal::Fire(_) => return false,
        Goal::Role(_) if paused => (button_rect(world, ClockButtonAction::PauseToggle), None),
        Goal::Role(_) => return false,
        Goal::Journey(Mode) => (button_rect(world, ToolbarAction::Redeploy), None),
        Goal::Journey(Send(cell)) => (cell_rect(world, cell), Some(MouseButton::Right)),
        Goal::Journey(Redirect) if !paused => {
            let point = button_rect(world, ClockButtonAction::PauseToggle)
                .unwrap()
                .center();
            probe_point(world, point, None);
            world
                .resource_mut::<crate::session::ReviewBrowserProbe>()
                .settle = 5;
            return false;
        }
        Goal::Journey(Redirect) => (cell_rect(world, NORTH), Some(MouseButton::Right)),
        Goal::Journey(_) if paused => (button_rect(world, ClockButtonAction::PauseToggle), None),
        Goal::Journey(_) => return false,
        _ => unreachable!(),
    };
    let point = rect.expect("visible transport guide target").center();
    let mut driver = world.resource_mut::<Driver>();
    driver.issued = Some(index);
    driver.up = button.map(|b| (point, b));
    probe_point(world, point, button.map(|b| (b, Edge::Down)));
    false
}
