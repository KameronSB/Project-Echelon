//! Review lessons are client-local observers. Only normal gameplay controls
//! can change selection, issue commands or run the simulation clock.
use super::{Button, Interaction, Review, SimulationResource};
use crate::{
    battle_groups::Action as GroupAction,
    clock::{ClockButtonAction, ClockControl},
    frontline::FrontLineToolState,
    hud::{HudLayout, HudPanel},
    operational_ui::FormationSelection,
    relocation::{RelocationAction, RelocationUi},
    selection::MapSelection,
    simulation::CommandOutcome,
    toolbar::ToolbarAction,
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiPointerSurface, widgets::label},
    units::micro_stacks::MicroCounterRegions,
};
use bevy::{prelude::*, ui::FocusPolicy};
use ech_core::MicroHexCoord as Cell;
use ech_sim::{
    CommandResult, FactionId, FormationId, GameState, TacticalAdvanceMode, TerritorialControl,
    UnitId,
};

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
fn lesson(key: &str) -> &'static [Step] {
    use Goal::*;
    match key {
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
                "Choose Dissolve and confirm. Verify that Battalion 1020 returns to 2nd Division.",
            ),
        ],
        _ => &[],
    }
}

pub(crate) fn supports(review: Review) -> bool {
    !lesson(review.key).is_empty()
}

#[derive(Resource)]
pub(super) struct Requested(pub(super) Review);

#[derive(Clone, Copy, Component, PartialEq, Eq)]
enum Control {
    Back,
    Skip,
    Pause,
    Restart,
    Exit,
}

#[derive(Resource)]
pub(super) struct Guide {
    steps: &'static [Step],
    index: usize,
    observed: Vec<bool>,
    paused: bool,
    box_revision: u64,
    owner: Option<FormationId>,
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
            }
            Control::Pause => self.paused = !self.paused,
            Control::Exit => return,
        }
        self.box_revision = box_revision;
    }
    fn advance(&mut self, world: &World) {
        if !self.paused
            && let Some(goal) = self.current()
            && self.reached(world, goal)
        {
            self.observed[self.index] = true;
            self.index += 1;
            self.box_revision = world.resource::<MapSelection>().box_revision();
        }
    }

    fn reached(&self, world: &World, goal: Goal) -> bool {
        use Goal::*;
        let state = world.resource::<SimulationResource>().state();
        let map = world.resource::<MapSelection>();
        let formations = world.resource::<FormationSelection>();
        let ui = || world.resource::<RelocationUi>();
        let tool = || world.resource::<FrontLineToolState>();
        match goal {
            Select(id) => map.single_selected_unit() == Some(id) && formations.is_empty(),
            Box => map.box_revision() != self.box_revision && map.units().len() >= 2,
            Command(id) => formations.iter().eq([id]) && map.units().is_empty(),
            Order(id, cell) => {
                // A previous manual receipt cannot complete a restarted lesson
                // or a step reached later by selecting a different formation.
                let Some(outcome) = world
                    .get_resource_ref::<CommandOutcome>()
                    .filter(|o| o.is_changed())
                else {
                    return false;
                };
                let group = match &outcome.result {
                    Some(CommandResult::GroupAreaMove(g)) if cell == MARCH => g,
                    Some(CommandResult::GroupAreaAdvance(g)) if cell != MARCH => g,
                    _ => return false,
                };
                let members = state.player_order_units(id);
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
                        state.has_player_order(*u) && state.player_order_units(id).contains(u)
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
            Transfer => {
                parent(state, SECOND).is_some_and(|corps| parent(state, FIRST) == Some(corps))
                    && state.formation_relocation(FIRST).is_some()
            }
            Lend => state
                .battle_group_for_host(FIRST)
                .is_some_and(|g| g.loans.iter().any(|l| l.unit_id == LOAN)),
            Return => {
                self.observed.get(1) == Some(&true)
                    && state.battle_group_for_host(FIRST).is_none()
                    && state
                        .effective_operational_manoeuvre_battalion_ids(SECOND)
                        .contains(&LOAN)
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

pub(super) fn install(app: &mut App) {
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
            GlobalZIndex(85),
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
        (Control::Back, "Back"),
        (Control::Skip, "Skip"),
        (Control::Pause, "Pause guide"),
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
                    padding: UiRect::axes(px(7.), px(6.)),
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
            GlobalZIndex(84),
            FocusPolicy::Pass,
            Visibility::Hidden,
        ))
        .id();
    world
        .resource_mut::<crate::overview::Overview>()
        .force_micro();
    world.insert_resource(Guide {
        steps,
        index: 0,
        observed: vec![false; steps.len()],
        paused: false,
        owner: world.resource::<FormationSelection>().selected(),
        box_revision: world.resource::<MapSelection>().box_revision(),
        root,
        heading,
        copy,
        pause_label,
        marker,
    });
}

fn update(world: &mut World) {
    let visible = !super::menu_visible(world)
        && !world
            .get_resource::<crate::save_load::SaveLoad>()
            .is_some_and(|s| s.blocks_gameplay());
    let action = world
        .query_filtered::<(&Control, &Interaction), Changed<Interaction>>()
        .iter(world)
        .find_map(|(a, i)| (*i == Interaction::Pressed).then_some(*a));
    let guide = world.resource::<Guide>();
    let (root, marker) = (guide.root, guide.marker);
    if visible && action == Some(Control::Exit)
        || world.resource::<SimulationResource>().player_faction() != Some(FactionId::SideA)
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

fn refresh(world: &mut World, guide: &mut Guide, action: Option<Control>) {
    if let Some(action) = action {
        guide.navigate(action, world.resource::<MapSelection>().box_revision());
    } else {
        guide.advance(world);
    }
    let count = guide.steps.len();
    let (heading, body) = if let Some(Step(_, title, body)) = guide.steps.get(guide.index) {
        let status = if guide.paused { "Paused" } else { "Guide" };
        (
            format!("{status}  ·  {}/{}    {title}", guide.index + 1, count),
            *body,
        )
    } else {
        let seen = guide.observed.iter().filter(|&&met| met).count();
        let status = if seen == count {
            "All steps observed. Exit to continue free play."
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
            if guide.paused {
                "Continue"
            } else {
                "Pause guide"
            },
        ),
    ] {
        if let Some(mut text) = world.get_mut::<Text>(entity)
            && text.0 != value
        {
            text.0 = value.to_owned();
        }
    }
    let rect = guide.current().and_then(|goal| highlight(world, goal));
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

// Convert physical retained button geometry, viewport positions and counter
// regions to one logical UI space. Hidden or clipped buttons get no marker.
fn button_rect<T: Component + PartialEq>(world: &mut World, wanted: T) -> Option<Rect> {
    let window = world.query::<&Window>().single(world).ok()?;
    let scale = window.scale_factor() * world.resource::<bevy::ui::UiScale>().0;
    let view = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    world
        .query::<(
            &T,
            &UiGlobalTransform,
            &ComputedNode,
            &InheritedVisibility,
            Option<&bevy::ui::CalculatedClip>,
        )>()
        .iter(world)
        .find_map(|(action, transform, node, visible, clip)| {
            (*action == wanted
                && visible.get()
                && crate::ui_clipping::fully_visible(node, transform, clip, view))
            .then(|| {
                Rect::from_center_size(transform.affine().translation / scale, node.size() / scale)
            })
        })
}

fn unit_rect(world: &World, id: UnitId) -> Option<Rect> {
    let unit = world.resource::<SimulationResource>().state().unit(id)?;
    world
        .resource::<MicroCounterRegions>()
        .stacks
        .iter()
        .find(|s| s.filter.coordinate == unit.position() && s.filter.faction() == unit.faction())
        .map(|s| s.rect)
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

fn highlight(world: &mut World, goal: Goal) -> Option<Rect> {
    use Goal::*;
    match goal {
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
            let hq = state.oob().formation(parent(state, SECOND)?)?.hq_unit()?;
            unit_rect(world, hq)
        }
        Lend => button_rect(world, GroupAction::Confirm).or_else(|| unit_rect(world, HQ)),
        Return => button_rect(world, GroupAction::Dissolve)
            .or_else(|| button_rect(world, GroupAction::Confirm)),
    }
}

/// Native smoke uses the existing browser's framework pointer driver. It
/// never advances the guide, applies a command or sets the simulation clock.
pub(super) fn smoke(world: &mut World, step: u8, directory: &std::path::Path) -> bool {
    use super::{Action, ReviewBrowserProbe, review_probe_click};
    use crate::clock::SpeedLevel;
    let review = Review::from_launch("v12-defended", FactionId::SideA, false).unwrap();
    let shot = |world: &mut World, stage: &str| {
        crate::hud_probe::save_screenshot(world, directory.join(format!("{stage}.ppm")))
    };
    match step {
        6 => world.resource_mut::<ReviewBrowserProbe>().text = Some(review.key),
        7 => return review_probe_click(world, Action::SelectReview(review)),
        8 => {
            shot(world, "01-choice");
            return review_probe_click(world, Action::GuidedReview(review));
        }
        9 => {
            let Some(guide) = world.get_resource::<Guide>() else {
                return false;
            };
            assert_eq!(guide.current(), Some(Goal::Order(FIRST, DEFENDED)));
            assert!(world.resource::<ClockControl>().is_paused());
            assert_eq!(
                world.get::<Visibility>(guide.marker),
                Some(&Visibility::Visible)
            );
            shot(world, "02-target");
        }
        10..=13 => {
            let Some(rect) = (match step {
                10 | 11 => cell_rect(world, DEFENDED),
                12 => button_rect(world, ClockButtonAction::SelectSpeed(SpeedLevel::Three)),
                _ => button_rect(world, ClockButtonAction::PauseToggle),
            }) else {
                return false;
            };
            if step == 12 {
                let guide = world.resource::<Guide>();
                assert_eq!(guide.current(), Some(Goal::Occupy(FIRST, DEFENDED)));
                shot(world, "03-resume");
            }
            let point = rect.center()
                * world.resource::<bevy::ui::UiScale>().0
                * world
                    .query::<&Window>()
                    .single(world)
                    .unwrap()
                    .scale_factor();
            let mut probe = world.resource_mut::<ReviewBrowserProbe>();
            probe.pointer = Some(point);
            if step < 12 {
                probe.right = Some(step == 10);
            } else {
                probe.click = true;
            }
        }
        14 => {
            let guide = world.resource::<Guide>();
            let state = world.resource::<SimulationResource>().state();
            assert!(state.clock().elapsed().value() < 1000);
            assert_eq!(state.front_line_orders().count(), 0);
            if guide.current().is_some() {
                return false;
            }
            assert!(guide.observed.iter().all(|&seen| seen));
            assert_eq!(
                state.control_at(DEFENDED),
                Some(TerritorialControl::Controlled(FactionId::SideA))
            );
            eprintln!(
                "Project Echelon guided capture tick={} occupants={:?}",
                state.clock().elapsed().value(),
                state.occupants_at(DEFENDED)
            );
            shot(world, "04-complete");
        }
        15 => {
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
        let mut world = World::new();
        let mut sim = SimulationResource::provisional();
        sim.set_player_faction(FactionId::SideA);
        world.insert_resource(sim);
        world.init_resource::<CommandQueue>();
        world.init_resource::<CommandOutcome>();
        world.init_resource::<MapSelection>();
        world.init_resource::<FormationSelection>();
        world.init_resource::<OperationalUiTheme>();
        world.init_resource::<crate::overview::Overview>();
        let review = Review::from_launch(key, FactionId::SideA, false).unwrap();
        start(&mut world, review);
        world
    }

    fn observe(world: &mut World) {
        world.resource_scope(|world, mut guide: Mut<Guide>| guide.advance(world));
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
        assert!(matches!(result, CommandResult::GroupAreaAdvance(_)));
        // Admission alone must not satisfy physical occupation. A stale
        // receipt or a different command must not trigger even the first step.
        world.resource_mut::<CommandOutcome>().result = Some(result.clone());
        world.resource_mut::<FormationSelection>().select(SECOND);
        observe(&mut world);
        world.clear_trackers();
        world.resource_mut::<FormationSelection>().select(FIRST);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().index, 0);
        world.resource_mut::<CommandOutcome>().result = Some(result);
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
    fn guided_loan_cannot_be_returned_before_lending() {
        let mut world = open("v12-loan");
        let mut guide = world.resource_mut::<Guide>();
        guide.navigate(Control::Skip, 0);
        guide.navigate(Control::Skip, 0);
        observe(&mut world);
        assert_eq!(world.resource::<Guide>().current(), Some(Goal::Return));
    }
}
