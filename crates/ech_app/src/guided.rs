//! Review lessons are client-local observers. Only normal gameplay controls
//! can change selection, issue commands or run the simulation clock.
use super::{Button, Interaction, Review, SimulationResource};
use crate::{
    battle_groups::Action as GroupAction,
    clock::{ClockButtonAction, ClockControl},
    counter_access::{AccessAction, CounterAccess},
    frontline::FrontLineToolState,
    hud::{HudLayout, HudPanel},
    operational_ui::{FormationSelection, LocalInspection},
    overview::{Overview, ViewOverride, ZoomTier},
    relocation::{RelocationAction, RelocationUi},
    selection::MapSelection,
    simulation::CommandOutcome,
    toolbar::ToolbarAction,
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiPointerSurface, widgets::label},
    units::micro_stacks::MicroCounterRegions,
};
use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*, ui::FocusPolicy};
use ech_core::MicroHexCoord as Cell;
use ech_sim::{FactionId, FormationId, GameState, TacticalAdvanceMode, TerritorialControl, UnitId};

#[path = "guided/design.rs"]
mod design;
#[path = "guided/designer_probe.rs"]
mod designer_probe;
#[path = "guided/fire.rs"]
pub(crate) mod fire;
#[path = "guided/industry.rs"]
mod industry;
#[path = "guided/redeployment.rs"]
mod redeployment;
#[path = "guided/roles.rs"]
mod roles;
#[path = "guided/support.rs"]
mod support;

const FIRST: FormationId = FormationId::new(110);
const SECOND: FormationId = FormationId::new(130);
const THIRD: FormationId = FormationId::new(140);
const MARCH: Cell = Cell::new(-7, 6);
const DEFENDED: Cell = Cell::new(1, 2);
const ASSIGNED: Cell = Cell::new(1, 1);
const BROAD: Cell = Cell::new(2, 5);
const HQ: UnitId = UnitId::new(1090);
const LOAN: UnitId = UnitId::new(1020);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    Journey(redeployment::Stage),
    Role(roles::Stage),
    Fire(fire::Stage),
    Support(support::Stage),
    Industry(industry::Stage),
    Design(design::Stage),
    Zoom(ZoomTier),
    Stack,
    NamedHq,
    Parent,
    Select(UnitId),
    Box,
    Command(FormationId),
    Order(FormationId, Cell),
    Occupy(FormationId, Cell),
    Draw,
    Stroke,
    Commit,
    Panel,
    Broad,
    Draft,
    Aim,
    Approve,
    Gain,
    Transfer,
    Lend,
    Return,
}

struct Step(Goal, &'static str, &'static str);

/// Add an opening key and declarative steps here. Targets are tied to the
/// existing review roster and terrain, never screen coordinates.
fn workflow(key: &str) -> &str {
    match key {
        "ux-support" => "design-allocation",
        "ux-guns" => "design-guns",
        "ux-reload" => "design-reload",
        "ux-shortage" => "industry-steel",
        "ux-switch" => "industry-switch",
        _ => key,
    }
}

fn lesson(key: &str) -> &'static [Step] {
    use Goal::*;
    let key = workflow(key);
    match key {
        "ux-production" | "ux-factories" | "ux-orders" | "ux-country-b" => industry::lesson(key),
        "ux-library" | "ux-infantry" | "ux-brigade" => design::lesson(key),
        "march-direct" => &[
            Step(
                Select(HQ),
                "Pick the HQ",
                "Click the 1st Division HQ once. A single click selects the command post alone.",
            ),
            Step(
                Box,
                "Select an area",
                "Drag from open ground around two or more friendly counters. Release to select the units inside.",
            ),
            Step(
                Command(FIRST),
                "Select the Division",
                "Double-click the same HQ to replace the box selection with the entire 1st Division.",
            ),
            Step(
                Order(FIRST, MARCH),
                "March together",
                "Right-click friendly ground at (-7, 6). The order is accepted while paused. Shift-right-click queues another leg.",
            ),
            Step(
                Occupy(FIRST, MARCH),
                "Watch the march",
                "Press Space to run. Wait for a member to reach (-7, 6). The unit will hold until redirected or given Resume plan.",
            ),
        ],
        "v12-defended" => &[
            Step(
                Order(FIRST, DEFENDED),
                "Attack a defended hex",
                "With 1st Division selected, right-click (1, 2). This gives a manual order without drawing a front.",
            ),
            Step(
                Occupy(FIRST, DEFENDED),
                "Fight for control",
                "Press Space to run. Watch the battle. A surviving member must enter (1, 2) and take control.",
            ),
        ],
        "v12-piacenza" => &[
            Step(
                Order(THIRD, ASSIGNED),
                "Override the assigned front",
                "With 3rd Division selected, right-click (1, 1). Moving may leave a gap in the Corps line.",
            ),
            Step(
                Occupy(THIRD, ASSIGNED),
                "Hold your gain",
                "Press Space to run. Wait for 3rd Division to occupy (1, 1). Use Resume plan later to return to Corps duties.",
            ),
        ],
        "v12-broad" => &[
            Step(
                Panel,
                "Plan a broad advance",
                "Choose Relocate for the selected Division. This lesson deliberately creates a battle plan.",
            ),
            Step(
                Broad,
                "Spread the attack",
                "Choose Broad front in the movement panel to use several lanes.",
            ),
            Step(
                Draft,
                "Start planning",
                "Choose Plan formation march. This opens the target tool for your reviewed advance.",
            ),
            Step(
                Aim,
                "Choose the objective",
                "Right-click (2, 5) with the tool active. Check the review before committing.",
            ),
            Step(
                Approve,
                "Commit the plan",
                "Approve the broad advance. A planned attack can create a persistent front.",
            ),
            Step(
                Gain,
                "Check the frontage",
                "Press Space to run. Watch for friendly holders on the objective and another planned lane.",
            ),
        ],
        "tactical-border" => &[
            Step(
                Draw,
                "Start a front",
                "Choose Draw front for the selected Corps. This tool lets you assign responsibility for a boundary.",
            ),
            Step(
                Stroke,
                "Trace the border",
                "Drag along the border east of (0, -3) through (0, 0). Release when the proposal is connected.",
            ),
            Step(
                Commit,
                "Confirm the line",
                "Confirm the proposed front. The Corps will deploy when you run the clock.",
            ),
        ],
        "v12-transfer" => &[Step(
            Transfer,
            "Change the parent",
            "Right-click the Corps 2 portrait or Ctrl-right-click its HQ. Choose Corps 2 if asked and confirm. The Division keeps its march.",
        )],
        "v12-loan" => &[
            Step(
                Zoom(ZoomTier::Regional),
                "Zoom out in Auto",
                "Keep Auto on. Scroll down over open terrain through Regiment, Division and Corps to Regional. Each region counts the units present there.",
            ),
            Step(
                Zoom(ZoomTier::Tactical),
                "Zoom back to Tactical",
                "Scroll up over open terrain until you see Battalion and HQ counters. Your selected Division stays selected as the view changes.",
            ),
            Step(
                Stack,
                "Open a shared hex",
                "Click the stack at (-5, -1). Two headquarters share this hex. If several groups overlap, choose the local HQ list.",
            ),
            Step(
                NamedHq,
                "Select one HQ",
                "Click the 1st Infantry Division HQ row once. Only the physical HQ 1090 should be selected.",
            ),
            Step(
                Parent,
                "Select the parent",
                "Choose Parent on the toolbar. This selects the whole 1st Division, including members elsewhere. Double-clicking an HQ also selects its command.",
            ),
            Step(
                Select(LOAN),
                "Choose a Battalion",
                "Click Battalion 1020 at (-8, -2). It currently reports to 2nd Division.",
            ),
            Step(
                Lend,
                "Lend the Battalion",
                "Ctrl-right-click the HQ stack at (-5, -1), choose 1st Division (F110) and confirm the temporary loan.",
            ),
            Step(
                Return,
                "Return to organic command",
                "Choose Preview dissolve, then Confirm dissolve. Verify that Battalion 1020 returns to 2nd Division.",
            ),
        ],
        _ if key.starts_with("industry-") => industry::lesson(key),
        _ if key.starts_with("design-") => design::lesson(key),
        _ if key.starts_with("support-") => support::lesson(key),
        _ if key.starts_with("fire-") => fire::lesson(key),
        _ if key.starts_with("roles-") => roles::lesson(key),
        _ => redeployment::lesson(key),
    }
}

pub(crate) fn supports(review: Review) -> bool {
    !lesson(review.key).is_empty()
}

#[derive(Resource)]
pub(super) struct Requested(pub(super) Review);

#[derive(Clone, Copy, Component, PartialEq, Eq)]
pub(crate) enum Control {
    Locate,
    Back,
    Skip,
    Pause,
    Restart,
    Exit,
}

#[derive(Resource)]
pub(crate) struct Guide {
    key: &'static str,
    steps: &'static [Step],
    index: usize,
    observed: Vec<bool>,
    activated: bool,
    paused: bool,
    shown: Option<(usize, bool)>,
    box_revision: u64,
    order_revision: u64,
    admitted: Vec<(UnitId, Cell)>,
    march_revision: u64,
    saw_lead: bool,
    journey: redeployment::Evidence,
    fire: fire::Evidence,
    specialists: support::Evidence,
    switch_preview: Option<(ech_sim::ProductionLineId, u32)>,
    owner: Option<FormationId>,
    transfer: Option<(FormationId, ech_sim::RelocationPlanId)>,
    root: Entity,
    heading: Entity,
    copy: Entity,
    pause_label: Entity,
    marker: Entity,
}

impl Guide {
    fn current(&self) -> Option<Goal> {
        self.steps.get(self.index).map(|s| s.0)
    }
    fn navigate(&mut self, control: Control, box_revision: u64) {
        match control {
            Control::Back => {
                self.index = self.index.saturating_sub(1);
                self.paused = true;
            }
            Control::Skip => self.index = (self.index + 1).min(self.steps.len()),
            Control::Restart => {
                self.index = 0;
                self.observed.fill(false);
                self.paused = false;
                self.admitted.clear();
                self.saw_lead = false;
                self.journey.reset_progress();
                self.fire.reset();
                self.specialists = default();
                self.switch_preview = None;
            }
            Control::Pause => self.paused = !self.paused,
            Control::Exit | Control::Locate => return,
        }
        self.box_revision = box_revision;
    }
    fn advance(&mut self, world: &mut World) {
        if self.paused {
            return;
        }
        let Some(goal) = self.current() else {
            return;
        };
        if let Goal::Journey(_) = goal {
            self.journey.track(world.resource());
        }
        let reached = self.reached(world, goal)
            && match goal {
                // Only a real row release and a parent-button press teach these
                // gestures. An equivalent pre-existing selection is insufficient.
                Goal::NamedHq => {
                    world
                        .query::<(&AccessAction, &Interaction)>()
                        .iter(world)
                        .any(|(action, interaction)| {
                            *action == AccessAction::Unit(HQ) && *interaction != Interaction::None
                        })
                        && world
                            .get_resource::<ButtonInput<MouseButton>>()
                            .is_some_and(|mouse| mouse.just_released(MouseButton::Left))
                }
                Goal::Design(design::Stage::Edit(crate::designer::Action::Open, _))
                    if self.key == "ux-library" =>
                {
                    self.activated
                }
                Goal::Industry(industry::Stage::Open)
                    if matches!(self.key, "ux-production" | "ux-country-b") =>
                {
                    self.activated
                }
                Goal::Industry(industry::Stage::Release | industry::Stage::Assign)
                    if self.key.starts_with("ux-") =>
                {
                    self.activated
                }
                Goal::Parent => world
                    .query::<(&ToolbarAction, &Interaction)>()
                    .iter(world)
                    .any(|(action, interaction)| {
                        *action == ToolbarAction::SelectParent
                            && *interaction == Interaction::Pressed
                    }),
                _ => true,
            };
        let outcome = world.resource::<CommandOutcome>();
        if reached {
            if let Goal::Journey(stage) = goal {
                self.journey.record(world, stage);
            }
            if let Goal::Order(..) = goal
                && let Some(group) = &outcome.player_order
            {
                self.admitted = group
                    .assigned
                    .iter()
                    .map(|a| (a.unit_id, a.destination))
                    .collect();
                self.march_revision = outcome.player_order_revision;
            }
            if goal == Goal::Industry(industry::Stage::Switch) {
                self.switch_preview = industry::switch_preview(world);
            }
            self.observed[self.index] = true;
            self.index += 1;
            self.box_revision = world.resource::<MapSelection>().box_revision();
        }
        self.order_revision = outcome.player_order_revision;
    }

    fn reached(&self, world: &World, goal: Goal) -> bool {
        use Goal::*;
        let state = world.resource::<SimulationResource>().state();
        let map = world.resource::<MapSelection>();
        let formations = world.resource::<FormationSelection>();
        let ui = || world.resource::<RelocationUi>();
        let tool = || world.resource::<FrontLineToolState>();
        match goal {
            Journey(stage) => self.journey.reached(world, self, stage),
            Role(stage) => stage.reached(world, self),
            Fire(stage) => stage.reached(world, self),
            Industry(stage) => stage.reached(world, self),
            Design(stage) => stage.reached(world, self),
            Support(stage) => stage.reached(world, self),
            Zoom(tier) => {
                let overview = world.resource::<Overview>();
                overview.view_override == ViewOverride::Auto
                    && overview.tier() == tier
                    && world
                        .get_resource::<AccumulatedMouseScroll>()
                        .is_some_and(|scroll| {
                            if tier == ZoomTier::Regional {
                                scroll.delta.y < 0.
                            } else {
                                scroll.delta.y > 0.
                            }
                        })
            }
            Stack => world.get_resource::<CounterAccess>().is_some_and(|access| {
                matches!(access.open, Some(LocalInspection::Micro(filter))
                    if filter.faction() == FactionId::SideA
                        && state.occupants_at(filter.coordinate).contains(&HQ)
                        && state.occupants_at(filter.coordinate).len() >= 2)
            }),
            NamedHq => map.single_selected_unit() == Some(HQ) && formations.is_empty(),
            Parent => formations.iter().eq([FIRST]) && map.units().is_empty(),
            Select(id) => map.single_selected_unit() == Some(id) && formations.is_empty(),
            Box => map.box_revision() != self.box_revision && map.units().len() >= 2,
            Command(id) => formations.iter().eq([id]) && map.units().is_empty(),
            Order(id, cell) => {
                // A previous manual receipt cannot complete a restarted lesson
                // or a step reached later by selecting a different formation.
                let outcome = world.resource::<CommandOutcome>();
                if outcome.player_order_revision <= self.order_revision
                    || outcome.player_order_redeploy
                    || outcome.player_order_target != Some(cell)
                {
                    return false;
                }
                let Some(group) = &outcome.player_order else {
                    return false;
                };
                let members = state.player_order_units(id);
                if matches!(
                    self.steps.get(self.index + 1),
                    Some(Step(Role(roles::Stage::Column), _, _))
                ) && (outcome.player_order_append
                    || members.len() != 10
                    || !group.unassigned.is_empty()
                    || !group
                        .assigned
                        .iter()
                        .map(|a| a.unit_id)
                        .eq(members.iter().copied()))
                {
                    return false;
                }
                formations.iter().eq([id])
                    && group.assigned.len() + group.unassigned.len() == members.len()
                    && group.assigned.iter().all(|a| members.contains(&a.unit_id))
                    && group
                        .unassigned
                        .iter()
                        .all(|a| members.contains(&a.unit_id))
                    && group
                        .assigned
                        .iter()
                        .any(|a| a.destination == cell && state.has_player_order(a.unit_id))
            }
            Occupy(id, cell) => {
                state.control_at(cell) == Some(TerritorialControl::Controlled(FactionId::SideA))
                    && state.occupants_at(cell).iter().any(|u| {
                        self.admitted.iter().any(|(id, _)| id == u)
                            && state.has_player_order(*u)
                            && state.player_order_units(id).contains(u)
                    })
            }
            Draw => tool().blocks_map_orders() && tool().draft_owner() == self.owner,
            Stroke => tool().proposal_ready() && tool().draft_owner() == self.owner,
            Commit => self
                .owner
                .and_then(|id| state.front_line_order_for_formation(id))
                .is_some(),
            Panel => world.resource::<HudLayout>().visible(HudPanel::Relocation),
            Broad => {
                ui().formation == Some(FIRST) && ui().advance_mode == TacticalAdvanceMode::Broad
            }
            Draft => ui().formation == Some(FIRST) && ui().drafting,
            Aim => ui().drafting && ui().destination == Some(BROAD),
            Approve | Gain => broad_progress(state, goal == Gain),
            Transfer => self.transfer.is_some_and(|(corps, march)| {
                parent(state, FIRST) == Some(corps)
                    && state
                        .formation_relocation(FIRST)
                        .is_some_and(|p| p.id == march)
            }),
            Lend => state
                .battle_group_for_host(FIRST)
                .is_some_and(|g| g.loans.iter().any(|l| l.unit_id == self.loan_unit())),
            Return => {
                self.steps
                    .iter()
                    .zip(&self.observed)
                    .any(|(step, seen)| step.0 == Lend && *seen)
                    && state.battle_group_for_host(FIRST).is_none()
                    && state
                        .oob()
                        .effective_descendant_unit_ids(self.loan_origin(), state.clock().elapsed())
                        .contains(&self.loan_unit())
                    && (self.loan_unit() != support::HEAVY
                        || state.support_status(support::HEAVY).is_some_and(|s| {
                            s.assignment.is_none() && s.operational_equipment == 45
                        }))
                    && (!self.reserve_lesson()
                        || state
                            .artillery_status(fire::HEAVY)
                            .is_some_and(|s| s.assignment.is_none() && s.ammunition == 16))
            }
        }
    }
}

fn parent(state: &GameState, id: FormationId) -> Option<FormationId> {
    state
        .oob()
        .effective_parent(id, state.clock().elapsed())
        .map(|record| record.id())
}

fn broad_progress(state: &GameState, check_occupancy: bool) -> bool {
    let Some(objective) = state
        .front_line_order_for_formation(FIRST)
        .and_then(|line| state.objective_for_source(line.id()))
        .filter(|o| o.objective.target == BROAD)
    else {
        return false;
    };
    let Some(plan) = objective
        .offensive_plan
        .and_then(|id| state.offensive_plan(id))
        .filter(|p| state.tactical_advance_mode(p.id) == Some(TacticalAdvanceMode::Broad))
    else {
        return false;
    };
    let held = |cell| {
        state.control_at(cell) == Some(TerritorialControl::Controlled(FactionId::SideA))
            && state
                .occupants_at(cell)
                .iter()
                .any(|id| objective.participants.contains(id))
    };
    !check_occupancy
        || held(BROAD)
            && plan
                .execution
                .participants
                .iter()
                .flat_map(|member| member.objectives.iter())
                .any(|&cell| cell != BROAD && held(cell))
}

// Capture the actual enabled action before the accepted command can disable
// that very slot in Update. The authoritative after-state is checked in Last.
fn activation(
    mut guide: ResMut<Guide>,
    industry: Query<
        (&crate::industry::Action, &Interaction, &UiButtonEnabled),
        Changed<Interaction>,
    >,
    designs: Query<
        (&crate::designer::Action, &Interaction, &UiButtonEnabled),
        Changed<Interaction>,
    >,
) {
    use crate::industry::Action as A;
    use industry::Stage as S;
    if !guide.key.starts_with("ux-") && !guide.key.starts_with("design-") {
        return;
    }
    guide.activated = match guide.current() {
        Some(Goal::Design(design::Stage::Edit(action, _))) => designs
            .iter()
            .any(|(a, i, e)| *a == action && e.0 && *i == Interaction::Pressed),
        Some(Goal::Industry(stage)) => industry.iter().any(|(a, i, e)| {
            e.0 && *i == Interaction::Pressed
                && matches!(
                    (stage, *a),
                    (S::Open, A::Open)
                        | (S::Release, A::Allocate(None, 3))
                        | (S::Assign, A::Allocate(Some(_), 1))
                )
        }),
        _ => false,
    };
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PreUpdate,
        activation
            .after(crate::ui_theme::route_ui_input)
            .run_if(resource_exists::<Guide>),
    );
    app.add_systems(
        Last,
        update
            .after(super::transition)
            .run_if(resource_exists::<Guide>),
    );
}

pub(super) fn start(world: &mut World, review: Review) {
    let steps = lesson(review.key);
    if steps.is_empty() {
        return;
    }
    let theme = world.resource::<OperationalUiTheme>().clone();
    let root = world
        .spawn((
            Name::new("Guided play"),
            Node {
                position_type: PositionType::Absolute,
                top: px(88.),
                right: px(16.),
                width: px(350.),
                max_width: percent(96.),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(12.)),
                row_gap: px(7.),
                border: UiRect::top(px(3.)),
                ..default()
            },
            BackgroundColor(theme.panel_background),
            BorderColor::all(theme.accent),
            GlobalZIndex(101),
            UiPointerSurface,
            FocusPolicy::Block,
        ))
        .id();
    let heading = world
        .spawn((Text::new(""), label(15., 650), TextColor(theme.accent)))
        .id();
    let copy = world
        .spawn((Text::new(""), label(14., 450), TextColor(theme.text)))
        .id();
    let row = world
        .spawn(Node {
            column_gap: px(4.),
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(4.),
            ..default()
        })
        .id();
    world.entity_mut(root).add_children(&[heading, copy, row]);
    let mut pause_label = Entity::PLACEHOLDER;
    for (action, title) in [
        (Control::Locate, "Find"),
        (Control::Back, "Back"),
        (Control::Skip, "Skip"),
        (Control::Pause, "Pause"),
        (Control::Restart, "Restart"),
        (Control::Exit, "Exit"),
    ] {
        let button = world
            .spawn((
                Button,
                action,
                UiButtonEnabled(true),
                UiPointerSurface,
                Node {
                    padding: UiRect::axes(px(6.), px(6.)),
                    ..default()
                },
                BackgroundColor(theme.button_normal),
            ))
            .id();
        let text = world
            .spawn((Text::new(title), label(13., 550), TextColor(theme.text)))
            .id();
        if action == Control::Pause {
            pause_label = text;
        }
        world.entity_mut(button).add_child(text);
        world.entity_mut(row).add_child(button);
    }
    let marker = world
        .spawn((
            Name::new("Guided target"),
            Node {
                position_type: PositionType::Absolute,
                border: UiRect::all(px(3.)),
                border_radius: BorderRadius::all(px(8.)),
                ..default()
            },
            BorderColor::all(Color::srgb_u8(255, 211, 92)),
            GlobalZIndex(1102),
            FocusPolicy::Pass,
            Visibility::Hidden,
        ))
        .id();
    if review.key == "v12-loan" {
        world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
    } else {
        world.resource_mut::<Overview>().force_micro();
    }
    // A reversed transfer or a replacement march must not pass this lesson.
    let state = world.resource::<SimulationResource>().state();
    let transfer = parent(state, SECOND).zip(state.formation_relocation(FIRST).map(|p| p.id));
    world.insert_resource(Guide {
        key: review.key,
        steps,
        index: 0,
        observed: vec![false; steps.len()],
        activated: false,
        paused: false,
        shown: None,
        owner: world.resource::<FormationSelection>().selected(),
        transfer,
        box_revision: world.resource::<MapSelection>().box_revision(),
        order_revision: world.resource::<CommandOutcome>().player_order_revision,
        admitted: vec![],
        march_revision: 0,
        saw_lead: false,
        journey: redeployment::Evidence::opening(state),
        fire: fire::Evidence::opening(state),
        specialists: default(),
        switch_preview: None,
        root,
        heading,
        copy,
        pause_label,
        marker,
    });
}

fn lesson_side(key: &str) -> FactionId {
    if matches!(key, "ux-country-b" | "design-v2-roles" | "design-v2-size") {
        FactionId::SideB
    } else {
        FactionId::SideA
    }
}

fn update(world: &mut World) {
    let visible = !super::menu_visible(world)
        && !world
            .get_resource::<HudLayout>()
            .is_some_and(|hud| hud.visible(HudPanel::Menu))
        && !world
            .get_resource::<crate::save_load::SaveLoad>()
            .is_some_and(|s| s.blocks_gameplay());
    let theme = world.resource::<OperationalUiTheme>().clone();
    let mut action = None;
    for (control, interaction, mut color) in world
        .query_filtered::<(&Control, &Interaction, &mut BackgroundColor), Changed<Interaction>>()
        .iter_mut(world)
    {
        color.0 = theme.button_color(*interaction, true, false);
        if *interaction == Interaction::Pressed {
            action = Some(*control);
        }
    }
    let guide = world.resource::<Guide>();
    let (root, marker) = (guide.root, guide.marker);
    if visible && action == Some(Control::Exit)
        || world.resource::<SimulationResource>().player_faction() != Some(lesson_side(guide.key))
    {
        world.despawn(root);
        world.despawn(marker);
        world.remove_resource::<Guide>();
        return;
    }
    set_visible(world, root, visible);
    if !visible {
        set_visible(world, marker, false);
        return;
    }
    world.resource_scope(|world, mut guide: Mut<Guide>| refresh(world, &mut guide, action));
}

fn set_visible(world: &mut World, entity: Entity, visible: bool) {
    if let Some(mut value) = world.get_mut::<Visibility>(entity) {
        value.set_if_neq(if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

// The strategic strip wraps at compact widths. Keep every row accessible
// and switch sides when the lesson would intercept its own target.
fn guide_position(strip: Rect, size: Vec2, marker: Option<Rect>) -> (Val, Val) {
    let top = strip.max.y + 6.;
    let inset = ((strip.width() - size.x) * 0.5).clamp(0., 16.);
    let west = strip.width() - size.x - inset;
    let normal = Rect::new(west, top, west + size.x, top + size.y);
    let right = if marker.is_some_and(|r| !normal.intersect(r.inflate(6.)).is_empty()) {
        west.max(0.)
    } else {
        inset
    };
    (px(top), px(right))
}

fn refresh(world: &mut World, guide: &mut Guide, action: Option<Control>) {
    if action == Some(Control::Locate) {
        if let Some(goal) = guide.current() {
            if let Goal::Design(design::Stage::Edit(action, _)) = goal {
                crate::designer::reveal(world, action);
            }
            let state = world.resource::<SimulationResource>().state();
            let hq = |id| state.oob().formation(id)?.hq_unit();
            let cell = match goal {
                Goal::Journey(stage) => stage.anchor(guide, state),
                Goal::Role(stage) => Some(stage.anchor()),
                Goal::Industry(_) => None,
                Goal::Design(_) => (!crate::designer::is_open(world)).then_some(DEFENDED),
                Goal::Support(stage) => stage.anchor(state),
                Goal::Fire(stage) => Some(match stage {
                    fire::Stage::PolicySet(id, _) => {
                        state.unit(id).map_or(DEFENDED, |u| u.position())
                    }
                    fire::Stage::Deployed => MARCH,
                    fire::Stage::Allocated => Cell::new(5, -4),
                    _ => DEFENDED,
                }),
                Goal::Select(id) => state.unit(id).map(|u| u.position()),
                Goal::Box => state.unit(UnitId::new(1002)).map(|u| u.position()),
                Goal::Command(id) => hq(id).and_then(|id| state.unit(id)).map(|u| u.position()),
                Goal::Order(_, cell) | Goal::Occupy(_, cell) => Some(cell),
                Goal::Draw | Goal::Stroke | Goal::Commit => Some(Cell::new(0, -1)),
                Goal::Transfer => guide
                    .transfer
                    .map(|(corps, _)| corps)
                    .and_then(hq)
                    .and_then(|id| state.unit(id))
                    .map(|u| u.position()),
                Goal::Zoom(_)
                | Goal::Stack
                | Goal::NamedHq
                | Goal::Parent
                | Goal::Lend
                | Goal::Return => state.unit(HQ).map(|u| u.position()),
                _ => Some(BROAD),
            };
            if let Some(anchor) = cell.and_then(|cell| crate::offensive::world_cell(state, cell)) {
                world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(anchor);
            }
        }
    } else if let Some(action) = action {
        guide.navigate(action, world.resource::<MapSelection>().box_revision());
        guide.order_revision = world.resource::<CommandOutcome>().player_order_revision;
    } else {
        guide.advance(world);
    }
    let next = (guide.index, guide.paused);
    if guide.shown != Some(next) {
        guide.shown = Some(next);
        update_text(world, guide);
    }
    let rect = guide
        .current()
        .and_then(|goal| highlight(world, goal, guide));
    if let Some(strip) = world.resource::<HudLayout>().rect(HudPanel::Strip)
        && let Some(panel) = world.get::<ComputedNode>(guide.root)
    {
        let size = panel.size() * panel.inverse_scale_factor();
        let position = if crate::designer::is_open(world)
            && !crate::designer::collapsed(world)
            && strip.width() < 1170.
            && rect.is_none_or(|r| r.max.x < strip.width() - size.x - 14. || r.min.y > size.y + 14.)
        {
            (px(8.), px(8.))
        } else {
            guide_position(strip, size, rect)
        };
        if let Some(mut node) = world.get_mut::<Node>(guide.root)
            && (node.top, node.right) != position
        {
            (node.top, node.right) = position;
        }
    }
    if let Some(rect) = rect
        && let Some(mut node) = world.get_mut::<Node>(guide.marker)
    {
        let next = (
            px(rect.min.x - 4.),
            px(rect.min.y - 4.),
            px(rect.width() + 8.),
            px(rect.height() + 8.),
        );
        if (node.left, node.top, node.width, node.height) != next {
            (node.left, node.top, node.width, node.height) = next;
        }
    }
    set_visible(world, guide.marker, rect.is_some());
}

fn update_text(world: &mut World, guide: &Guide) {
    let count = guide.steps.len();
    let design_result;
    let (heading, body) = if let Some(Step(_, title, body)) = guide.steps.get(guide.index) {
        let status = if guide.paused { "Paused" } else { "Guide" };
        (
            format!("{status}  ·  {}/{}    {title}", guide.index + 1, count),
            *body,
        )
    } else {
        let seen = guide.observed.iter().filter(|&&met| met).count();
        let status = if seen == count {
            design_result = design::result(world, guide).or_else(|| industry::result(world, guide));
            design_result
                .as_deref()
                .or_else(|| support::result(guide))
                .unwrap_or("All steps observed. Exit to continue free play.")
        } else {
            "Some steps were skipped. Restart repeats the guide and leaves your orders in place."
        };
        (
            format!("Guide finished  ·  {seen}/{count} observed"),
            status,
        )
    };
    for (entity, value) in [
        (guide.heading, heading.as_str()),
        (guide.copy, body),
        (
            guide.pause_label,
            if guide.paused { "Continue" } else { "Pause" },
        ),
    ] {
        if let Some(mut text) = world.get_mut::<Text>(entity)
            && text.0 != value
        {
            text.0 = value.to_owned();
        }
    }
}

// Convert physical retained button geometry, viewport positions and counter
// regions to one logical UI space. Hidden or clipped buttons get no marker.
fn button_rect<T: Component + PartialEq>(world: &mut World, wanted: T) -> Option<Rect> {
    let id = world
        .query::<(Entity, &T, &InheritedVisibility)>()
        .iter(world)
        .find_map(|(id, action, visible)| (*action == wanted && visible.get()).then_some(id))?;
    entity_rect(world, id)
}

fn entity_rect(world: &mut World, id: Entity) -> Option<Rect> {
    if world
        .get::<UiButtonEnabled>(id)
        .is_some_and(|enabled| !enabled.0)
    {
        return None;
    }
    let window = world.query::<&Window>().single(world).ok()?;
    let scale = window.scale_factor() * world.resource::<bevy::ui::UiScale>().0;
    let view = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    let node = world.get::<ComputedNode>(id)?;
    let transform = world.get::<UiGlobalTransform>(id)?;
    let clip = world.get::<bevy::ui::CalculatedClip>(id);
    (world.get::<InheritedVisibility>(id)?.get()
        && crate::ui_clipping::fully_visible(node, transform, clip, view))
    .then(|| Rect::from_center_size(transform.affine().translation / scale, node.size() / scale))
}

fn unit_rect(world: &World, id: UnitId) -> Option<Rect> {
    world
        .resource::<MicroCounterRegions>()
        .visible_units()
        .find_map(|(unit, rect)| (unit == id).then_some(rect))
}

fn cell_rect(world: &mut World, cell: Cell) -> Option<Rect> {
    let position =
        crate::offensive::world_cell(world.resource::<SimulationResource>().state(), cell)?;
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .ok()?;
    let project = |p| {
        camera
            .world_to_viewport(transform, p)
            .ok()
            .map(|p| p / world.resource::<bevy::ui::UiScale>().0)
    };
    let center = project(position)?;
    let size = (project(position + Vec3::Z * crate::map_layout::HEX_SIDE)?.distance(center) * 1.4)
        .clamp(24., 86.);
    Some(Rect::from_center_size(center, Vec2::splat(size)))
}

fn return_control(world: &mut World) -> Option<Rect> {
    let reviewing = world
        .get_resource::<crate::battle_groups::BattleGroupUi>()
        .is_some_and(|ui| ui.reviewing_dissolution());
    button_rect(
        world,
        if reviewing {
            GroupAction::Confirm
        } else {
            GroupAction::Dissolve
        },
    )
}

fn highlight(world: &mut World, goal: Goal, guide: &Guide) -> Option<Rect> {
    use Goal::*;
    match goal {
        Journey(stage) => redeployment::highlight(world, guide, stage),
        Role(stage) => stage.marker(world),
        Fire(stage) => stage.marker(world),
        Industry(stage) => stage.marker(world),
        Design(stage) => stage.marker(world),
        Support(stage) => stage.marker(world),
        Zoom(_) => button_rect(world, super::Action::Overview),
        Stack => unit_rect(world, HQ),
        NamedHq => button_rect(world, AccessAction::Unit(HQ)).or_else(|| unit_rect(world, HQ)),
        Parent => button_rect(world, ToolbarAction::SelectParent),
        Select(id) => unit_rect(world, id),
        Box => {
            Some(unit_rect(world, UnitId::new(1002))?.union(unit_rect(world, UnitId::new(1003))?))
        }
        Command(id) => unit_rect(
            world,
            world
                .resource::<SimulationResource>()
                .state()
                .oob()
                .formation(id)?
                .hq_unit()?,
        ),
        Order(_, cell) => cell_rect(world, cell),
        Occupy(_, cell) => {
            if world.resource::<ClockControl>().is_paused() {
                button_rect(world, ClockButtonAction::PauseToggle)
            } else {
                cell_rect(world, cell)
            }
        }
        Draw => button_rect(world, ToolbarAction::FrontLine),
        Stroke => {
            Some(cell_rect(world, Cell::new(0, -3))?.union(cell_rect(world, Cell::new(1, 0))?))
        }
        Commit => button_rect(world, ToolbarAction::ConfirmFrontLine),
        Panel => button_rect(world, ToolbarAction::Relocate),
        Broad => button_rect(
            world,
            RelocationAction::AdvanceMode(TacticalAdvanceMode::Broad),
        ),
        Draft => button_rect(world, RelocationAction::Begin),
        Aim => cell_rect(world, BROAD),
        Approve => button_rect(world, RelocationAction::Confirm),
        Gain => {
            if world.resource::<ClockControl>().is_paused() {
                button_rect(world, ClockButtonAction::PauseToggle)
            } else {
                cell_rect(world, BROAD)
            }
        }
        Transfer => {
            let state = world.resource::<SimulationResource>().state();
            let (corps, _) = guide.transfer?;
            let hq = state.oob().formation(corps)?.hq_unit()?;
            button_rect(world, crate::personnel_ui::TransferChoice::Target(corps))
                .or_else(|| {
                    crate::personnel_ui::assignment_confirmation(world)
                        .and_then(|id| entity_rect(world, id))
                })
                .or_else(|| {
                    crate::command_cards::card_entity(world, corps)
                        .and_then(|id| entity_rect(world, id))
                })
                .or_else(|| unit_rect(world, hq))
        }
        Lend => button_rect(world, crate::personnel_ui::TransferChoice::Target(FIRST))
            .or_else(|| button_rect(world, GroupAction::Confirm))
            .or_else(|| unit_rect(world, HQ)),
        Return => return_control(world),
    }
}

#[derive(Clone, Copy)]
pub(super) enum Edge {
    Down,
    Held,
    Up,
}

fn probe_point(world: &mut World, point: Vec2, gesture: Option<(MouseButton, Edge)>) {
    let scale = world.resource::<bevy::ui::UiScale>().0
        * world
            .query::<&Window>()
            .single(world)
            .unwrap()
            .scale_factor();
    let mut probe = world.resource_mut::<super::ReviewBrowserProbe>();
    probe.pointer = Some(point * scale);
    probe.click = gesture.is_none();
    probe.gesture = gesture;
}

fn march_input(world: &mut World, step: u8, directory: &std::path::Path) {
    use Edge::*;
    let guide = world.resource::<Guide>();
    match step {
        10..=13 | 24 => {
            let control = match step {
                10 => Control::Pause,
                11 => {
                    assert!(guide.paused);
                    Control::Skip
                }
                12 => {
                    assert_eq!(guide.current(), Some(Goal::Box));
                    assert!(!guide.observed[0]);
                    Control::Back
                }
                13 => {
                    assert_eq!(guide.index, 0);
                    assert!(guide.paused);
                    Control::Restart
                }
                _ => {
                    assert_eq!(guide.current(), Some(Goal::Order(FIRST, MARCH)));
                    Control::Locate
                }
            };
            let point = button_rect(world, control)
                .expect("visible guide control")
                .center();
            probe_point(world, point, None);
        }
        14 | 15 | 20..=23 => {
            if step == 14 {
                assert!(!guide.paused && guide.index == 0);
            }
            let point = unit_rect(world, HQ).expect("visible physical HQ").center();
            let edge = if step.is_multiple_of(2) { Down } else { Up };
            probe_point(world, point, Some((MouseButton::Left, edge)));
        }
        16..=18 => {
            assert_eq!(guide.current(), Some(Goal::Box));
            let area = world
                .resource_scope(|world, guide: Mut<Guide>| highlight(world, Goal::Box, &guide))
                .expect("visible demonstration Battalions");
            let (point, edge) = match step {
                16 => (area.min - Vec2::splat(10.), Down),
                17 => (area.max + Vec2::splat(10.), Held),
                _ => (area.max + Vec2::splat(10.), Up),
            };
            probe_point(world, point, Some((MouseButton::Left, edge)));
        }
        19 => {
            assert_eq!(guide.current(), Some(Goal::Command(FIRST)));
            let selection = world.resource::<MapSelection>();
            assert!(selection.units().len() >= 2 && selection.box_revision() > 0);
            eprintln!(
                "Project Echelon guided box selection {:?}",
                selection.units()
            );
            crate::hud_probe::save_screenshot(world, directory.join("02-box.ppm"));
        }
        _ => unreachable!(),
    }
}

fn check_fronts(world: &World) {
    let state = world.resource::<SimulationResource>().state();
    let fronts = &world.resource::<super::ReviewBrowserProbe>().opening_fronts;
    assert_eq!(state.front_line_orders().count(), fronts.len());
    assert!(
        fronts
            .iter()
            .all(|&id| state.front_line_order(id).is_some())
    );
}

#[derive(Resource)]
struct LessonEvidence(GameState, u8);

/// Exercise the ordinary camera, the published stack face and actual UI
/// controls. The probe stops before the existing loan exercise issues orders.
fn stack_input(world: &mut World, step: u8, directory: &std::path::Path) -> bool {
    use super::ReviewBrowserProbe;
    use crate::hud_probe::save_screenshot;
    use ZoomTier::*;
    let state = world.resource::<SimulationResource>().state();
    let formations = world.resource::<FormationSelection>();
    let units = world.resource::<MapSelection>().units();
    let recipients =
        crate::selection::player_order_recipients(state, formations.iter(), units.iter());
    assert!(world.resource::<ClockControl>().is_paused());
    assert!(
        world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    if step == 9 {
        assert!(formations.iter().eq([SECOND]) && units.is_empty());
        assert_eq!(
            world.resource::<Guide>().current(),
            Some(Goal::Zoom(Regional))
        );
        world.insert_resource(LessonEvidence(state.clone(), 0));
        return true;
    }
    let before = &world.resource::<LessonEvidence>().0;
    if (10..=17).contains(&step) {
        assert!(formations.iter().eq([SECOND]) && units.is_empty());
        assert_eq!(
            recipients,
            crate::selection::player_order_recipients(before, [SECOND], [])
        );
        let target = match step {
            10 | 16 => Regiment,
            11 | 15 => Division,
            12 | 14 => Corps,
            13 => Regional,
            _ => Tactical,
        };
        let overview = world.resource::<Overview>();
        assert_eq!(overview.view_override, ViewOverride::Auto);
        if overview.tier() != target {
            let window = world.query::<&Window>().single(world).unwrap();
            let cursor = Vec2::new(
                window.physical_width() as f32 * 0.6,
                window.physical_height() as f32 * 0.59,
            );
            let mut probe = world.resource_mut::<ReviewBrowserProbe>();
            probe.pointer = Some(cursor);
            probe.wheel = if step <= 13 { -1. } else { 1. };
            return false;
        }
        // Wait for UI layout and presentation asset events after the tier changes.
        if world.resource::<LessonEvidence>().1 != step {
            world.resource_mut::<LessonEvidence>().1 = step;
            world.resource_mut::<ReviewBrowserProbe>().settle = 4;
            return false;
        }
        eprintln!("Project Echelon guided {step} {target:?} recipients={recipients:?}");
        save_screenshot(world, directory.join(format!("{step}-{target:?}.ppm")));
        return true;
    }

    let click = |world: &mut World, rect: Rect| {
        let edge = if step.is_multiple_of(2) {
            Edge::Down
        } else {
            Edge::Up
        };
        probe_point(world, rect.center(), Some((MouseButton::Left, edge)));
    };
    match step {
        18 | 19 => {
            assert_eq!(world.resource::<Guide>().current(), Some(Goal::Stack));
            let face = unit_rect(world, HQ).expect("shared HQ face");
            click(world, face);
        }
        20 | 21 => {
            assert_eq!(world.resource::<Guide>().current(), Some(Goal::NamedHq));
            if button_rect(world, AccessAction::Unit(HQ)).is_none() {
                let key = world
                    .resource::<CounterAccess>()
                    .open
                    .expect("open HQ stack");
                let rect = button_rect(world, AccessAction::Group(key)).expect("choose local HQs");
                click(world, rect);
            }
        }
        22 | 23 => {
            if step == 22 {
                save_screenshot(world, directory.join("22-stack.ppm"));
            }
            let rect = button_rect(world, AccessAction::Unit(HQ)).expect("named HQ row");
            click(world, rect);
        }
        24 => {
            assert_eq!(world.resource::<Guide>().current(), Some(Goal::Parent));
            assert_eq!(recipients, [HQ]);
            save_screenshot(world, directory.join("24-unit.ppm"));
            let rect = button_rect(world, ToolbarAction::SelectParent).expect("Parent");
            probe_point(world, rect.center(), None);
        }
        25 => {
            let guide = world.resource::<Guide>();
            assert_eq!(guide.current(), Some(Goal::Select(LOAN)));
            assert!(guide.observed.iter().take(5).all(|&v| v));
            assert_eq!(
                recipients,
                crate::selection::player_order_recipients(before, [FIRST], [])
            );
            assert_eq!(state, before);
            save_screenshot(world, directory.join("25-parent.ppm"));
        }
        26 => {
            let exit = button_rect(world, Control::Exit).expect("guide exit");
            probe_point(world, exit.center(), None);
        }
        27 => {
            assert!(!world.contains_resource::<Guide>());
            assert_eq!(state, before);
            eprintln!("Project Echelon guided Auto, stack and Parent smoke PASS");
            world.write_message(bevy::app::AppExit::Success);
        }
        _ => unreachable!(),
    }
    true
}

/// This smoke path drives the rendered browser and map. It never advances
/// the guide, applies commands or sets the simulation clock.
pub(super) fn smoke(world: &mut World, step: u8, directory: &std::path::Path) -> bool {
    use super::{Action, ReviewBrowserProbe, review_probe_click};
    use crate::clock::SpeedLevel;
    let key = std::env::var("ECH_GUIDED_LESSON").unwrap_or_else(|_| "v12-defended".into());
    if (key.starts_with("ux-")
        || key.starts_with("redeploy-")
        || key.starts_with("roles-")
        || key.starts_with("fire-")
        || key.starts_with("design-")
        || key.starts_with("industry-")
        || key.starts_with("support-"))
        && step >= 10
    {
        return redeployment::smoke(world, step, directory);
    }
    let (owner, target) = match key.as_str() {
        "march-direct" => (FIRST, MARCH),
        "v12-loan" => (SECOND, Cell::new(-5, -1)),
        "v12-defended" => (FIRST, DEFENDED),
        "v12-piacenza" => (THIRD, ASSIGNED),
        key if key.starts_with("ux-")
            || key.starts_with("redeploy-")
            || key.starts_with("roles-")
            || key.starts_with("fire-")
            || key.starts_with("design-")
            || key.starts_with("industry-")
            || key.starts_with("support-") =>
        {
            (FIRST, MARCH)
        }
        _ => panic!("Unsupported guided smoke lesson {key}"),
    };
    let march = key == "march-direct";
    let review = Review::from_launch(&key, lesson_side(&key), key == "fire-ai").unwrap();
    let shot = |world: &mut World, stage: &str| {
        crate::hud_probe::save_screenshot(world, directory.join(format!("{stage}.ppm")))
    };
    if key == "v12-loan" && step >= 10 {
        return stack_input(world, step, directory);
    }
    if march && (10..=24).contains(&step) {
        march_input(world, step, directory);
        return true;
    }
    let step = if march && step > 24 { step - 15 } else { step };
    match step {
        6 => world.resource_mut::<ReviewBrowserProbe>().text = Some(review.key),
        7 => return review_probe_click(world, Action::SelectReview(review)),
        8 => {
            shot(world, "01-choice");
            return review_probe_click(world, Action::GuidedReview(review));
        }
        9 => {
            if !world.contains_resource::<Guide>() {
                return false;
            }
            // Allow terrain pipelines to become ready after actual session
            // entry. This gate only delays the smoke input and screenshot.
            assert!(world.resource::<ClockControl>().is_paused());
            let mut probe = world.resource_mut::<ReviewBrowserProbe>();
            probe.guided_frames += 1;
            if probe.guided_frames <= 70 {
                return false;
            }
            if key == "v12-loan" {
                return stack_input(world, step, directory);
            }
            let guide = world.resource::<Guide>();
            if key.starts_with("ux-")
                || key.starts_with("redeploy-")
                || key.starts_with("roles-")
                || key.starts_with("fire-")
                || key.starts_with("design-")
                || key.starts_with("industry-")
                || key.starts_with("support-")
            {
                let state = world.resource::<SimulationResource>().state();
                let fronts = state
                    .front_line_orders()
                    .map(|o| o.id())
                    .collect::<Vec<_>>();
                assert_eq!(
                    fronts.is_empty(),
                    !matches!(
                        key.as_str(),
                        "redeploy-front" | "roles-recon" | "industry-ai"
                    )
                );
                assert_eq!(guide.index, 0);
                world.resource_mut::<ReviewBrowserProbe>().opening_fronts = fronts;
                shot(world, "02-target");
                return true;
            }
            assert_eq!(
                guide.current(),
                Some(if march {
                    Goal::Select(HQ)
                } else {
                    Goal::Order(owner, target)
                })
            );
            assert_eq!(
                world.get::<Visibility>(guide.marker),
                Some(&Visibility::Visible)
            );
            let state = world.resource::<SimulationResource>().state();
            let fronts = state
                .front_line_orders()
                .map(|o| o.id())
                .collect::<Vec<_>>();
            assert_eq!(fronts.is_empty(), owner != THIRD);
            if owner == THIRD {
                let corps = parent(state, THIRD).expect("3rd Division assigned to Corps");
                assert!(state.front_line_order_for_formation(corps).is_some());
            }
            eprintln!(
                "Project Echelon guided {} initial fronts={fronts:?}",
                review.key
            );
            world.resource_mut::<ReviewBrowserProbe>().opening_fronts = fronts;
            shot(world, "02-target");
        }
        10..=13 => {
            let Some(rect) = (match step {
                10 | 11 => cell_rect(world, target),
                12 => button_rect(world, ClockButtonAction::SelectSpeed(SpeedLevel::Three)),
                _ => button_rect(world, ClockButtonAction::PauseToggle),
            }) else {
                return false;
            };
            if step == 10 && march {
                shot(world, "02-march");
            }
            if step == 12 {
                let guide = world.resource::<Guide>();
                assert_eq!(guide.current(), Some(Goal::Occupy(owner, target)));
                assert!(world.resource::<ClockControl>().is_paused());
                check_fronts(world);
                shot(world, "03-resume");
            }
            let gesture = (step < 12).then_some((
                MouseButton::Right,
                if step == 10 { Edge::Down } else { Edge::Up },
            ));
            probe_point(world, rect.center(), gesture);
        }
        14 => {
            let guide = world.resource::<Guide>();
            let state = world.resource::<SimulationResource>().state();
            assert!(state.clock().elapsed().value() < 1000);
            check_fronts(world);
            if guide.current().is_some() {
                return false;
            }
            assert!(guide.observed.iter().all(|&seen| seen));
            assert_eq!(
                state.control_at(target),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
            eprintln!(
                "Project Echelon guided {} tick={} occupants={:?}",
                review.key,
                state.clock().elapsed().value(),
                state.occupants_at(target)
            );
            shot(world, "04-complete");
        }
        15 => {
            let point = button_rect(world, Control::Exit)
                .expect("visible exit")
                .center();
            probe_point(world, point, None);
        }
        16 => {
            assert!(!world.contains_resource::<Guide>());
            eprintln!("Project Echelon guided smoke PASS");
            world.write_message(bevy::app::AppExit::Success);
        }
        _ => unreachable!(),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::CommandQueue;
    use ech_sim::GameCommand;

    fn open(key: &str) -> World {
        let mut sim = SimulationResource::provisional();
        sim.set_player_faction(FactionId::SideA);
        open_lesson(
            Review::from_launch(key, FactionId::SideA, false).unwrap(),
            sim,
        )
    }

    fn open_lesson(review: Review, sim: SimulationResource) -> World {
        let mut world = World::new();
        world.insert_resource(sim);
        world.init_resource::<CommandQueue>();
        world.init_resource::<CommandOutcome>();
        world.init_resource::<MapSelection>();
        world.init_resource::<FormationSelection>();
        world.init_resource::<crate::toolbar::ActiveMapTool>();
        world.init_resource::<OperationalUiTheme>();
        world.init_resource::<crate::overview::Overview>();
        start(&mut world, review);
        world
    }

    fn observe(world: &mut World) {
        world.resource_scope(|world, mut guide: Mut<Guide>| guide.advance(world));
    }

    #[test]
    fn guided_panel_clears_wrapped_strip_and_highlight_on_compact_displays() {
        let strip = Rect::new(0., 0., 854., 151.);
        let size = Vec2::new(350., 134.);
        assert_eq!(guide_position(strip, size, None), (px(157.), px(16.)));
        let target = Rect::new(550., 180., 632., 220.);
        assert_eq!(
            guide_position(strip, size, Some(target)),
            (px(157.), px(488.))
        );
    }

    #[test]
    fn guided_navigation_does_not_complete_skips_or_modify_selection_orders_or_time() {
        let mut world = open("march-direct");
        let before = world.resource::<SimulationResource>().state().clone();
        let mut guide = world.resource_mut::<Guide>();
        guide.navigate(Control::Skip, 0);
        assert_eq!(guide.current(), Some(Goal::Box));
        assert!(!guide.observed[0]);
        guide.navigate(Control::Back, 0);
        assert!(guide.paused);
        world
            .resource_mut::<MapSelection>()
            .select_unit(HQ, FactionId::SideA, false);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 0);
        world.resource_mut::<Guide>().navigate(Control::Pause, 0);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        // Ctrl-selecting two units is not a completed rectangle gesture.
        world
            .resource_mut::<MapSelection>()
            .select_unit(LOAN, FactionId::SideA, true);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        world.resource_mut::<Guide>().navigate(Control::Restart, 0);
        assert!(world.resource::<Guide>().observed.iter().all(|met| !met));
        let exit = world
            .query::<(Entity, &Control)>()
            .iter(&world)
            .find_map(|(entity, control)| (*control == Control::Exit).then_some(entity))
            .unwrap();
        world.entity_mut(exit).insert(Interaction::Pressed);
        update(&mut world);
        assert!(!world.contains_resource::<Guide>());
        assert_eq!(world.resource::<MapSelection>().units().len(), 2);
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
    }

    #[test]
    #[ignore = "uses the installed Northern Italy V3 package"]
    fn guided_column_requires_full_march_and_all_original_destinations() {
        let review = Review::from_launch("roles-division", FactionId::SideA, false).unwrap();
        let (mut sim, _) =
            super::super::load_scenario(super::super::Scenario::ItalyFreePlay).unwrap();
        sim.set_player_faction(FactionId::SideA);
        sim.prepare_frontage_review(review).unwrap();
        sim.advance_one_tick();
        let mut world = open_lesson(review, sim);
        world.resource_mut::<FormationSelection>().select(FIRST);
        let target = Cell::new(-7, 8);
        let unit_ids = world
            .resource::<SimulationResource>()
            .state()
            .player_order_units(FIRST);
        let ech_sim::CommandResult::GroupAreaMove(group) = world
            .resource_mut::<SimulationResource>()
            .apply_player_command(&GameCommand::PlayerOrder {
                unit_ids,
                target,
                append: false,
            })
            .unwrap()
        else {
            panic!("expected a march")
        };
        for revision in 1..=3 {
            let mut receipt = world.resource_mut::<CommandOutcome>();
            receipt.player_order_revision = revision;
            receipt.player_order_target = Some(target);
            receipt.player_order_append = revision == 2;
            let mut result = group.clone();
            if revision == 1 {
                result.assigned.pop();
            }
            receipt.player_order = Some(result);
            observe(&mut world);
            assert_eq!(world.resource::<Guide>().index, usize::from(revision == 3));
        }
        for _ in 0..240 {
            world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        // Even an otherwise complete march cannot prove a different receipt
        // or a mismatched position in the original assignment.
        world.resource_mut::<CommandOutcome>().player_order_revision = 4;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        world.resource_mut::<CommandOutcome>().player_order_revision = 3;
        let saved = world.resource::<Guide>().admitted[0].1;
        world.resource_mut::<Guide>().admitted[0].1 = DEFENDED;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        world.resource_mut::<Guide>().admitted[0].1 = saved;
        observe(&mut world);
        assert!(world.resource::<Guide>().current().is_none());
    }

    #[test]
    fn guided_order_requires_exact_command_then_physical_occupation() {
        let mut world = open("v12-defended");
        world.resource_mut::<FormationSelection>().select(FIRST);
        let members = world
            .resource::<SimulationResource>()
            .state()
            .player_order_units(FIRST);
        let result = world
            .resource_mut::<SimulationResource>()
            .apply_player_command(&GameCommand::PlayerOrder {
                unit_ids: members,
                target: DEFENDED,
                append: false,
            })
            .unwrap();
        let ech_sim::CommandResult::GroupAreaAdvance(group) = result else {
            panic!("expected direct advance");
        };
        // Admission alone must not satisfy physical occupation. A stale
        // receipt or a different command must not trigger even the first step.
        let mut receipt = world.resource_mut::<CommandOutcome>();
        receipt.player_order = Some(group);
        receipt.player_order_revision = 1;
        receipt.player_order_target = Some(DEFENDED);
        world.resource_mut::<FormationSelection>().select(SECOND);
        observe(&mut world);
        world.resource_mut::<FormationSelection>().select(FIRST);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 0);
        let mut receipt = world.resource_mut::<CommandOutcome>();
        receipt.player_order_revision = 2;
        receipt.player_order_target = Some(ASSIGNED);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 0);
        let mut receipt = world.resource_mut::<CommandOutcome>();
        receipt.player_order_revision = 3;
        receipt.player_order_target = Some(DEFENDED);
        observe(&mut world);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        let before = world.resource::<SimulationResource>().state().clone();
        for _ in 0..128 {
            world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            observe(&mut world);
            if world.resource::<Guide>().current().is_none() {
                break;
            }
        }
        let state = world.resource::<SimulationResource>().state();
        assert_ne!(state.control_at(DEFENDED), before.control_at(DEFENDED));
        assert!(world.resource::<Guide>().observed.iter().all(|v| *v));
        assert_eq!(state.front_line_orders().count(), 0);
        assert!(world.resource::<CommandQueue>().is_empty());
    }

    #[test]
    #[ignore = "installed Northern Italy V3"]
    fn guided_transfer_checks_the_original_march_and_receiving_corps() {
        let (mut sim, _) =
            crate::session::load_scenario(crate::session::Scenario::ItalyFreePlay).unwrap();
        sim.set_player_faction(FactionId::SideA);
        let review = Review::from_launch("v12-transfer", FactionId::SideA, false).unwrap();
        assert_eq!(sim.prepare_frontage_review(review).unwrap(), Some(FIRST));
        let actor = sim
            .state()
            .unique_country_for_faction(FactionId::SideA)
            .unwrap();
        let receiver = parent(sim.state(), SECOND).unwrap();
        let march = sim.state().formation_relocation(FIRST).unwrap().id;
        let assignment = sim
            .state()
            .preview_rapid_assignment(actor, &[FIRST], Some(receiver))
            .unwrap();
        let mut world = open_lesson(review, sim);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().current(), Some(Goal::Transfer));
        assert_eq!(world.resource::<Guide>().transfer, Some((receiver, march)));
        world
            .resource_mut::<SimulationResource>()
            .apply_player_command(&assignment.command)
            .unwrap();
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().observed, [true]);
    }

    #[test]
    fn guided_zoom_requires_auto_and_wheel_and_keeps_recipient_state() {
        let mut world = open("v12-loan");
        world.init_resource::<AccumulatedMouseScroll>();
        world.resource_mut::<FormationSelection>().select(SECOND);
        let before = world.resource::<SimulationResource>().state().clone();
        let mut view = world.resource_mut::<Overview>();
        assert_eq!(view.view_override, ViewOverride::Auto);
        view.zoom_tier = ZoomTier::Regional;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 0);
        world.resource_mut::<AccumulatedMouseScroll>().delta.y = -1.;
        world.resource_mut::<Overview>().view_override = ViewOverride::Macro;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 0);
        world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        world.resource_mut::<Overview>().zoom_tier = ZoomTier::Tactical;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 1);
        world.resource_mut::<AccumulatedMouseScroll>().delta.y = 1.;
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().current(), Some(Goal::Stack));
        assert_eq!(
            world.resource::<FormationSelection>().selected(),
            Some(SECOND)
        );
        assert!(world.resource::<CommandQueue>().is_empty());
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
    }

    #[test]
    fn guided_row_and_parent_require_their_own_gestures() {
        let mut world = open("v12-loan");
        world.resource_mut::<Guide>().index = 3;
        world
            .resource_mut::<MapSelection>()
            .select_unit(HQ, FactionId::SideA, false);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().current(), Some(Goal::NamedHq));
        world.spawn((AccessAction::Unit(HQ), Interaction::Hovered));
        world.init_resource::<ButtonInput<MouseButton>>();
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        mouse.release(MouseButton::Left);
        observe(&mut world);
        world.resource_mut::<MapSelection>().clear_units();
        world.resource_mut::<FormationSelection>().select(FIRST);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().current(), Some(Goal::Parent));
        world.spawn((ToolbarAction::SelectParent, Interaction::Pressed));
        observe(&mut world);
        assert_eq!(
            world.resource::<Guide>().current(),
            Some(Goal::Select(LOAN))
        );
        assert!(world.resource::<CommandQueue>().is_empty());
    }

    #[test]
    #[ignore = "plays all strategic journeys on the installed Northern Italy V3 package"]
    fn guided_redeployment_requires_admission_physical_travel_and_each_outcome() {
        use super::redeployment::Stage;
        use crate::scenario_catalogue::reviews::{Category, REVIEWS};
        use crate::toolbar::ActiveMapTool;
        for &review in REVIEWS
            .iter()
            .filter(|r| r.guide().category == Category::Redeployment)
        {
            let (mut sim, _) =
                super::super::load_scenario(super::super::Scenario::ItalyFreePlay).unwrap();
            sim.set_player_faction(FactionId::SideA);
            let owner = sim.prepare_frontage_review(review).unwrap().unwrap();
            let mut world = open_lesson(review, sim);
            world.resource_mut::<Guide>().owner = Some(owner);
            let mut ids = world
                .resource::<SimulationResource>()
                .state()
                .player_order_units(owner);
            if let Some(Goal::Select(id)) = world.resource::<Guide>().current() {
                world
                    .resource_mut::<MapSelection>()
                    .select_unit(id, FactionId::SideA, false);
                ids = vec![id];
                observe(&mut world);
            } else {
                world.resource_mut::<FormationSelection>().select(owner);
            }
            observe(&mut world);
            assert_eq!(
                world.resource::<Guide>().current(),
                Some(Goal::Journey(Stage::Mode))
            );
            world.insert_resource(ActiveMapTool::Redeploy);
            observe(&mut world);
            for _ in 0..512 {
                let Some(goal) = world.resource::<Guide>().current() else {
                    break;
                };
                match goal {
                    Goal::Journey(stage @ (Stage::Send(_) | Stage::Redirect)) => {
                        let target = stage
                            .anchor(
                                world.resource::<Guide>(),
                                world.resource::<SimulationResource>().state(),
                            )
                            .unwrap();
                        let redirect = ids.iter().any(|&id| {
                            world
                                .resource::<SimulationResource>()
                                .state()
                                .redeployment(id)
                                .is_some_and(|s| {
                                    s.phase == ech_sim::RedeploymentPhase::Travelling
                                        && s.completed_edges > 0
                                })
                        });
                        let result = world
                            .resource_mut::<SimulationResource>()
                            .apply_player_command(&GameCommand::Redeploy {
                                unit_ids: ids.clone(),
                                target,
                                append: false,
                            })
                            .unwrap();
                        let ech_sim::CommandResult::GroupAreaMove(group) = result else {
                            panic!("{result:?}")
                        };
                        assert_eq!(
                            group.assigned.len(),
                            ids.len(),
                            "{} {:?}",
                            review.key,
                            group.unassigned
                        );
                        // A march or stale receipt must not prove these steps.
                        let mut out = world.resource_mut::<CommandOutcome>();
                        out.player_order = Some(group);
                        out.player_order_target = Some(target);
                        out.player_order_redeploy = true;
                        out.redirected_in_transit = redirect;
                        observe(&mut world);
                        assert_eq!(world.resource::<Guide>().current(), Some(goal));
                        let mut out = world.resource_mut::<CommandOutcome>();
                        out.player_order_revision += 1;
                        if stage != Stage::Redirect {
                            out.player_order_redeploy = false;
                            observe(&mut world);
                            assert_eq!(world.resource::<Guide>().current(), Some(goal));
                            let mut out = world.resource_mut::<CommandOutcome>();
                            out.player_order_redeploy = true;
                            out.player_order_revision += 1;
                        }
                    }
                    _ => {
                        world
                            .resource_mut::<SimulationResource>()
                            .advance_one_tick();
                    }
                }
                observe(&mut world);
            }
            let guide = world.resource::<Guide>();
            let state = world.resource::<SimulationResource>().state();
            eprintln!(
                "{} tick={} step={:?}",
                review.key,
                state.clock().elapsed().value(),
                guide.current()
            );
            assert!(
                guide.observed.iter().all(|s| *s),
                "{} {:?} {:?}",
                review.key,
                guide.current(),
                ids.iter()
                    .map(|&id| (
                        id,
                        state.unit(id).unwrap().position(),
                        state.redeployment(id)
                    ))
                    .collect::<Vec<_>>()
            );
            assert!(world.resource::<CommandQueue>().is_empty());
        }
    }

    #[test]
    #[ignore = "requires Northern Italy V3 assets"]
    fn guided_support_reload_requires_a_matching_write_and_all_previous_steps() {
        let review = Review::from_launch("support-reload", FactionId::SideA, false).unwrap();
        let (mut sim, _) =
            super::super::load_scenario(super::super::Scenario::ItalyFreePlay).unwrap();
        sim.set_player_faction(FactionId::SideA);
        sim.prepare_frontage_review(review).unwrap();
        let mut world = open_lesson(review, sim);
        let id = UnitId::new(1081);
        world
            .resource_mut::<MapSelection>()
            .select_unit(id, FactionId::SideA, false);
        observe(&mut world);
        let mut state = world.resource::<SimulationResource>().state().clone();
        let name = "Current battle";
        fire::saved(&mut world, name, 163);
        observe(&mut world);
        assert_eq!(
            world.resource::<Guide>().current(),
            Some(Goal::Fire(fire::Stage::Save))
        );
        fire::saved(&mut world, name, 164);
        observe(&mut world);
        assert!(fire::matching_reload(&world, name, &state));
        assert!(!fire::matching_reload(&world, "Other battle", &state));
        state.advance_one_tick();
        assert!(!fire::matching_reload(&world, name, &state));
        let mut guide = world.resource_mut::<Guide>();
        guide.navigate(Control::Restart, 0);
        guide.navigate(Control::Skip, 0);
        fire::saved(&mut world, name, 164);
        observe(&mut world);
        let state = world.resource::<SimulationResource>().state();
        assert!(!fire::matching_reload(&world, name, state));
        assert!(world.resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn guided_loan_cannot_be_returned_before_lending() {
        let mut world = open("v12-loan");
        let mut guide = world.resource_mut::<Guide>();
        for _ in 1..guide.steps.len() {
            guide.navigate(Control::Skip, 0);
        }
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().current(), Some(Goal::Return));
    }
}
