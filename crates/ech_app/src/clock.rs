//! Presentation-side simulation clock: pause/speed controls, the fixed-step
//! accumulator that converts real frame time into whole authoritative ticks,
//! and the compact top-right clock interface.
//!
//! Authoritative simulation time lives in `ech_sim`. This module owns only
//! execution-control state (paused/running, selected speed, the real-time
//! accumulator) and presentation.

use crate::session::SessionAppExt;
mod receipts;
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ech_sim::SimClock;

use crate::simulation::{
    CommandOutcome, CommandQueue, PresentationInvalidations, SimulationResource,
};

/// Nanoseconds per real second.
const NS_PER_SECOND: u128 = 1_000_000_000;

/// Maximum authoritative ticks processed during a single rendered frame.
///
/// A frame stall may accumulate more ticks than this; the cap keeps the update
/// loop bounded. Excess accumulated time is retained (see
/// [`ACCUMULATOR_CEILING_NS`]) and processed over later frames so the
/// simulation catches up rather than silently discarding authoritative time.
/// Set to 96 so one full second of Speed 5 can be processed in a single frame.
const MAX_TICKS_PER_FRAME: u32 = 96;

/// Upper bound on retained accumulated real time.
///
/// When the application falls far behind, the accumulator is clamped to this
/// value to prevent the simulation spiralling permanently behind at high speed.
/// Excess beyond this ceiling is discarded; normal operation never reaches it.
const ACCUMULATOR_CEILING_NS: u128 = 2 * NS_PER_SECOND;

// Clock panel layout, in logical pixels, anchored to the top-right.
const CLOCK_PANEL_RIGHT: f32 = 12.0;
const CLOCK_PANEL_TOP: f32 = 12.0;
const CLOCK_PANEL_WIDTH: f32 = 380.0;
const CLOCK_PANEL_HEIGHT: f32 = 120.0;
const BUTTON_ROW_TOP: f32 = 66.0;
const BUTTON_HEIGHT: f32 = 32.0;

const READOUT_COLOR: Color = Color::WHITE;
const STATUS_COLOR: Color = Color::srgb(0.86, 0.86, 0.88);
const PAUSED_COLOR: Color = crate::ui_theme::BRASS;
const RUNNING_COLOR: Color = Color::srgb_u8(153, 219, 169);
const SELECTED_SPEED_COLOR: Color = Color::srgb_u8(255, 226, 158);
const DEFAULT_SPEED_COLOR: Color = Color::WHITE;

pub(crate) struct ClockPlugin;

/// The once-per-frame boundary that applies queued gameplay commands before ticks advance.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct AuthoritativeFrameBoundary;

/// Clock controls and zero-or-more authoritative ticks have completed for this frame.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct AuthoritativeTick;

/// Deterministic producer phases for commands applied at the next frame boundary.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) enum GameplayCommandCollection {
    Toolbar,
    FrontLine,
    Map,
}

impl Plugin for ClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<ClockControl>()
            .configure_sets(
                Update,
                (
                    GameplayCommandCollection::Toolbar,
                    GameplayCommandCollection::FrontLine,
                )
                    .chain(),
            )
            .configure_sets(PostUpdate, GameplayCommandCollection::Map)
            .add_session_systems(Startup, setup_clock_ui)
            .add_systems(
                Update,
                show_workspace_pause.run_if(crate::session::playing).run_if(
                    |industry: Option<Res<crate::industry::Industry>>| {
                        !crate::industry::inactive(industry)
                    },
                ),
            )
            .add_systems(
                PreUpdate,
                apply_queued_commands
                    .in_set(AuthoritativeFrameBoundary)
                    .run_if(crate::session::base_session_playing),
            )
            .add_session_systems(
                Update,
                (
                    handle_clock_keyboard,
                    handle_clock_click,
                    advance_simulation_clock,
                    update_clock_ui,
                    update_clock_button_surfaces,
                )
                    .chain()
                    .in_set(AuthoritativeTick)
                    .before(GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied),
            );
    }
}

/// Selectable simulation speed level and its tick rate.
///
/// The provisional mapping is one tick per real second at Speed 1, scaling
/// through five levels up to 96 ticks per real second at Speed 5:
///
/// | Level | Ticks per real second | In-game time per real second |
/// |---|---:|---:|
/// | 1 | 1 | 15 minutes |
/// | 2 | 4 | 1 hour |
/// | 3 | 12 | 3 hours |
/// | 4 | 32 | 8 hours |
/// | 5 | 96 | 24 hours |
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub(crate) enum SpeedLevel {
    One = 1,
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
}

impl SpeedLevel {
    const ALL: [Self; 5] = [Self::One, Self::Two, Self::Three, Self::Four, Self::Five];

    /// Returns the documented number of authoritative ticks per real second.
    #[must_use]
    pub(crate) const fn ticks_per_second(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 4,
            Self::Three => 12,
            Self::Four => 32,
            Self::Five => 96,
        }
    }

    /// Returns the 1-indexed level number.
    #[must_use]
    pub(crate) const fn index(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub(crate) fn from_index(index: u8) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|level| level.index() == index)
    }

    #[must_use]
    pub(crate) fn next(self) -> Option<Self> {
        Self::from_index(self.index().saturating_add(1))
    }

    #[must_use]
    pub(crate) fn prev(self) -> Option<Self> {
        self.index().checked_sub(1).and_then(Self::from_index)
    }
}

/// Presentation execution-control state for the simulation clock.
///
/// This is *not* authoritative time. The authoritative elapsed tick lives in
/// `ech_sim::GameState`; this resource only decides how fast and whether the
/// application advances it.
#[derive(Clone, Copy, Debug, Resource)]
pub(crate) struct ClockControl {
    paused: bool,
    speed: SpeedLevel,
    /// Fractional real-time accumulation in whole nanoseconds. Integer math
    /// keeps equivalent frame-time partitions deterministic.
    accumulator_ns: u128,
}

impl Default for ClockControl {
    fn default() -> Self {
        Self {
            paused: true,
            speed: SpeedLevel::One,
            accumulator_ns: 0,
        }
    }
}

impl ClockControl {
    #[must_use]
    pub(crate) fn is_paused(&self) -> bool {
        self.paused
    }

    #[must_use]
    pub(crate) fn speed(&self) -> SpeedLevel {
        self.speed
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    fn increase_speed(&mut self) {
        self.speed = self.speed.next().unwrap_or(self.speed);
    }

    fn decrease_speed(&mut self) {
        self.speed = self.speed.prev().unwrap_or(self.speed);
    }

    fn select_speed(&mut self, level: SpeedLevel) {
        self.speed = level;
    }
}

/// Clickable clock control action attached to its rendered UI button.
#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
pub(crate) enum ClockButtonAction {
    PauseToggle,
    SpeedDown,
    SpeedUp,
    SelectSpeed(SpeedLevel),
}

/// Applies a clock control action. Used by both keyboard and click handlers.
pub(crate) fn apply_clock_button(control: &mut ClockControl, action: ClockButtonAction) {
    match action {
        ClockButtonAction::PauseToggle => control.toggle_pause(),
        ClockButtonAction::SpeedDown => control.decrease_speed(),
        ClockButtonAction::SpeedUp => control.increase_speed(),
        ClockButtonAction::SelectSpeed(level) => control.select_speed(level),
    }
}

/// Computes the whole ticks to process this frame and the retained accumulator.
///
/// Pure and Bevy-free so accumulator behaviour is tested directly. When paused,
/// no ticks are processed and the accumulator is left untouched. While running,
/// `delta_ns` is added to the accumulator, whole ticks are consumed up to
/// [`MAX_TICKS_PER_FRAME`], the remainder is retained, and the accumulator is
/// clamped to [`ACCUMULATOR_CEILING_NS`] to prevent a permanent spiral.
#[must_use]
pub(crate) fn simulation_ticks_for_frame(control: &ClockControl, delta_ns: u128) -> (u32, u128) {
    if control.paused {
        return (0, control.accumulator_ns);
    }
    let accumulator_ns = control.accumulator_ns.saturating_add(delta_ns);
    let ns_per_tick = NS_PER_SECOND / u128::from(control.speed.ticks_per_second());
    let available = accumulator_ns / ns_per_tick;
    let ticks = available.min(u128::from(MAX_TICKS_PER_FRAME)) as u32;
    let mut new_accumulator = accumulator_ns - u128::from(ticks) * ns_per_tick;
    if new_accumulator > ACCUMULATOR_CEILING_NS {
        new_accumulator = ACCUMULATOR_CEILING_NS;
    }
    (ticks, new_accumulator)
}

/// Returns `true` when `cursor` is inside the rendered clock panel region.
///
/// Bevy applies [`bevy::ui::UiScale`] to every fixed `px` value in the panel,
/// so pointer blocking must apply the same scale to the authored layout.
#[must_use]
pub(crate) fn cursor_over_clock_panel(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    ui.contains_top_right(
        cursor,
        CLOCK_PANEL_RIGHT,
        CLOCK_PANEL_TOP,
        CLOCK_PANEL_WIDTH,
        CLOCK_PANEL_HEIGHT,
    )
}

/// Formats the authoritative clock as the date/time readout string.
#[must_use]
pub(crate) fn clock_readout_text(clock: &SimClock) -> String {
    clock.calendar().date_time_string()
}

/// Formats the paused/running state and selected speed.
#[must_use]
pub(crate) fn clock_status_text(control: &ClockControl) -> String {
    let state = if control.is_paused() {
        "PAUSED"
    } else {
        "RUNNING"
    };
    format!("{state} - Speed {}", control.speed().index())
}

/// Returns the pause button label: `"Resume"` while paused, `"Pause"` otherwise.
#[must_use]
pub(crate) fn pause_button_label(control: &ClockControl) -> &'static str {
    if control.is_paused() {
        "Resume"
    } else {
        "Pause"
    }
}

fn pause_button_color(control: &ClockControl) -> Color {
    if control.is_paused() {
        PAUSED_COLOR
    } else {
        RUNNING_COLOR
    }
}

#[derive(Component)]
struct ClockPanel;

#[derive(Component)]
struct ClockReadout;

#[derive(Component)]
struct ClockStatusReadout;

#[derive(Component)]
struct ClockPauseButton;

#[derive(Component)]
struct ClockStaticButton;

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
struct ClockSpeedButton(SpeedLevel);

impl ClockSpeedButton {
    const fn level(self) -> SpeedLevel {
        self.0
    }
}

fn setup_clock_ui(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    let compact = hud.is_some();
    let default_control = ClockControl::default();
    let initial_date = clock_readout_text(simulation.clock());
    let initial_status = clock_status_text(&default_control);
    let initial_pause_label = pause_button_label(&default_control);
    let initial_pause_color = pause_button_color(&default_control);

    let mut root = commands.spawn((
        Name::new("Simulation clock"),
        ClockPanel,
        crate::ui_theme::UiPointerSurface,
        GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
        ZIndex(10),
        Node {
            position_type: PositionType::Absolute,
            top: px(CLOCK_PANEL_TOP),
            right: px(CLOCK_PANEL_RIGHT),
            width: px(CLOCK_PANEL_WIDTH),
            height: px(CLOCK_PANEL_HEIGHT),
            ..default()
        },
        BackgroundColor(crate::ui_theme::OperationalUiTheme::default().panel_background),
    ));
    if compact {
        root.insert((crate::hud::HudPanel::Clock, Visibility::Visible));
    }
    root.with_children(|panel| {
        panel.spawn((
            Name::new("Clock date and time"),
            Text::new(initial_date),
            TextFont {
                font_size: FontSize::Px(if compact { 15. } else { 20. }),
                weight: bevy::text::FontWeight::SEMIBOLD,
                ..default()
            },
            TextColor(if compact {
                crate::ui_theme::IVORY
            } else {
                READOUT_COLOR
            }),
            Node {
                position_type: PositionType::Absolute,
                top: px(if compact { 2. } else { 8. }),
                left: px(12.0),
                ..default()
            },
            ClockReadout,
        ));
        panel.spawn((
            Name::new("Clock status"),
            Text::new(initial_status),
            TextFont {
                font_size: FontSize::Px(if compact { 13. } else { 16. }),
                weight: bevy::text::FontWeight::SEMIBOLD,
                ..default()
            },
            TextColor(if compact {
                crate::ui_theme::BRASS
            } else {
                STATUS_COLOR
            }),
            Node {
                position_type: PositionType::Absolute,
                top: px(if compact { 2. } else { 36. }),
                left: px(if compact { 232. } else { 12. }),
                ..default()
            },
            ClockStatusReadout,
        ));

        spawn_clock_button(
            panel,
            initial_pause_label,
            initial_pause_color,
            (12.0, 96.0),
            ClockButtonAction::PauseToggle,
            ClockPauseButton,
            compact,
        );
        spawn_clock_button(
            panel,
            "-",
            DEFAULT_SPEED_COLOR,
            (116.0, 36.0),
            ClockButtonAction::SpeedDown,
            ClockStaticButton,
            compact,
        );
        spawn_clock_button(
            panel,
            "+",
            DEFAULT_SPEED_COLOR,
            (158.0, 36.0),
            ClockButtonAction::SpeedUp,
            ClockStaticButton,
            compact,
        );
        spawn_clock_button(
            panel,
            "1",
            SELECTED_SPEED_COLOR,
            (210.0, 30.0),
            ClockButtonAction::SelectSpeed(SpeedLevel::One),
            ClockSpeedButton(SpeedLevel::One),
            compact,
        );
        spawn_clock_button(
            panel,
            "2",
            DEFAULT_SPEED_COLOR,
            (244.0, 30.0),
            ClockButtonAction::SelectSpeed(SpeedLevel::Two),
            ClockSpeedButton(SpeedLevel::Two),
            compact,
        );
        spawn_clock_button(
            panel,
            "3",
            DEFAULT_SPEED_COLOR,
            (278.0, 30.0),
            ClockButtonAction::SelectSpeed(SpeedLevel::Three),
            ClockSpeedButton(SpeedLevel::Three),
            compact,
        );
        spawn_clock_button(
            panel,
            "4",
            DEFAULT_SPEED_COLOR,
            (312.0, 30.0),
            ClockButtonAction::SelectSpeed(SpeedLevel::Four),
            ClockSpeedButton(SpeedLevel::Four),
            compact,
        );
        spawn_clock_button(
            panel,
            "5",
            DEFAULT_SPEED_COLOR,
            (346.0, 30.0),
            ClockButtonAction::SelectSpeed(SpeedLevel::Five),
            ClockSpeedButton(SpeedLevel::Five),
            compact,
        );
    });
}

fn spawn_clock_button<M: Component>(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    text_color: Color,
    bounds: (f32, f32),
    action: ClockButtonAction,
    marker: M,
    compact: bool,
) {
    parent
        .spawn((
            Name::new("Clock button"),
            Button,
            crate::ui_theme::UiButtonEnabled(true),
            action,
            Node {
                position_type: PositionType::Absolute,
                left: px(bounds.0),
                top: px(if compact { 26. } else { BUTTON_ROW_TOP }),
                width: px(bounds.1),
                height: px(BUTTON_HEIGHT),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(crate::ui_theme::OperationalUiTheme::default().button_normal),
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(text_color),
                marker,
            ));
        });
}

fn handle_clock_keyboard(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut control: ResMut<ClockControl>,
    capture: Option<Res<crate::ui_theme::UiInputCapture>>,
    simulation: Option<Res<SimulationResource>>,
) {
    if simulation
        .as_ref()
        .is_some_and(|simulation| simulation.encounter_finished())
    {
        return;
    }
    if capture
        .as_deref()
        .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
    {
        return;
    }
    if keyboard.just_pressed(KeyCode::Space) {
        control.toggle_pause();
    }
    if keyboard.just_pressed(KeyCode::Minus) {
        control.decrease_speed();
    }
    if keyboard.just_pressed(KeyCode::Equal) {
        control.increase_speed();
    }
    // Number chords belong to local selection groups, even when that group
    // is empty or a modal prevents recall. Bare 1–5 retain their usual speeds.
    if keyboard.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]) {
        return;
    }
    const DIGIT_SPEEDS: [(KeyCode, SpeedLevel); 5] = [
        (KeyCode::Digit1, SpeedLevel::One),
        (KeyCode::Digit2, SpeedLevel::Two),
        (KeyCode::Digit3, SpeedLevel::Three),
        (KeyCode::Digit4, SpeedLevel::Four),
        (KeyCode::Digit5, SpeedLevel::Five),
    ];
    for (key, level) in DIGIT_SPEEDS {
        if keyboard.just_pressed(key) {
            control.select_speed(level);
        }
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn handle_clock_click(
    interactions: Query<
        (
            &Interaction,
            &ClockButtonAction,
            Option<&crate::ui_theme::UiButtonEnabled>,
        ),
        (Changed<Interaction>, With<Button>),
    >,
    mut control: ResMut<ClockControl>,
    simulation: Option<Res<SimulationResource>>,
) {
    if simulation
        .as_ref()
        .is_some_and(|simulation| simulation.encounter_finished())
    {
        return;
    }
    for (interaction, action, enabled) in &interactions {
        if *interaction == Interaction::Pressed && enabled.is_none_or(|e| e.0) {
            apply_clock_button(&mut control, *action);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MovementPlanInvalidationStamp {
    revision: u64,
    status: ech_sim::OrderStatus,
    destination: Option<ech_core::MicroHexCoord>,
}

fn movement_plan_invalidation_stamps(
    state: &ech_sim::GameState,
) -> BTreeMap<ech_sim::UnitId, MovementPlanInvalidationStamp> {
    state
        .active_movement_order_ids()
        .filter_map(|unit_id| state.order(unit_id))
        .map(|plan| {
            (
                plan.unit_id(),
                MovementPlanInvalidationStamp {
                    revision: plan.revision(),
                    status: plan.status(),
                    destination: plan.destination(),
                },
            )
        })
        .collect()
}

fn changed_movement_plan_units(
    before: &BTreeMap<ech_sim::UnitId, MovementPlanInvalidationStamp>,
    after: &BTreeMap<ech_sim::UnitId, MovementPlanInvalidationStamp>,
) -> Vec<ech_sim::UnitId> {
    before
        .keys()
        .chain(after.keys())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|unit_id| before.get(unit_id) != after.get(unit_id))
        .collect()
}

fn mark_command_result_invalidations(
    result: &ech_sim::CommandResult,
    invalidations: &mut PresentationInvalidations,
) {
    match result {
        ech_sim::CommandResult::MovementPlanReplaced { unit_id, .. }
        | ech_sim::CommandResult::MovementWaypointAppended { unit_id, .. }
        | ech_sim::CommandResult::MovementPlanCleared { unit_id, .. } => {
            invalidations.mark_unit(*unit_id);
        }
        ech_sim::CommandResult::DestinationIntentSet {
            unit_id,
            immediate_contact,
            ..
        }
        | ech_sim::CommandResult::DestinationIntentAppended {
            unit_id,
            immediate_contact,
            ..
        } => {
            invalidations.mark_unit(*unit_id);
            if let Some(contact) = immediate_contact {
                mark_attack_result_invalidations(contact, invalidations);
            }
        }
        ech_sim::CommandResult::PlanResumed { unit_ids } => invalidations.mark_units(unit_ids),
        ech_sim::CommandResult::GroupAreaMove(result)
        | ech_sim::CommandResult::GroupAreaAdvance(result) => {
            for assignment in &result.assigned {
                invalidations.mark_unit(assignment.unit_id);
                mark_command_result_invalidations(&assignment.result, invalidations);
            }
        }
        ech_sim::CommandResult::AttackOrder(result) => {
            mark_attack_result_invalidations(result, invalidations);
        }
        ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            headquarters_unit,
            ..
        }) => invalidations.mark_unit(*headquarters_unit),
        _ => {}
    }
}

fn mark_attack_result_invalidations(
    result: &ech_sim::AttackOrderResult,
    invalidations: &mut PresentationInvalidations,
) {
    invalidations.mark_units(&result.accepted_active);
    invalidations.mark_units(&result.accepted_reserve);
    for rejection in &result.rejected_attackers {
        invalidations.mark_unit(rejection.unit_id);
    }
    invalidations.mark_units(&result.defenders);
}

/// Applies queued authoritative commands in deterministic insertion order
/// before the simulation clock advances. Commands are collected during
/// presentation (e.g. right-click input) and applied at this single boundary,
/// so the human interface and future AI share the same deterministic path.
pub(crate) fn apply_queued_commands(
    mut queue: ResMut<CommandQueue>,
    mut draft: crate::frontline::DraftAdmission,
    mut simulation: ResMut<SimulationResource>,
    mut outcome: ResMut<CommandOutcome>,
    mut invalidations: Option<ResMut<PresentationInvalidations>>,
    mut feedback: Option<ResMut<crate::selection::ContextualOrderFeedback>>,
    clock: Option<Res<ClockControl>>,
) {
    if queue.is_empty() {
        return;
    }
    let mut receipt = None;
    for command in queue.drain() {
        let offensive_id = match &command {
            ech_sim::GameCommand::SetDefensiveIntent { source, .. } => simulation
                .state()
                .offensive_plan_for_source(*source)
                .map(|plan| plan.id),
            ech_sim::GameCommand::SetOffensiveExecution { plan_id, .. }
            | ech_sim::GameCommand::DeleteOffensivePlan { plan_id, .. } => Some(*plan_id),
            ech_sim::GameCommand::ClearMovementPlan { unit_id } => simulation
                .state()
                .destination_intent(*unit_id)
                .and_then(|intent| match intent.source() {
                    ech_sim::DestinationIntentSource::OffensivePlan { plan_id } => Some(plan_id),
                    _ => None,
                }),
            ech_sim::GameCommand::DeleteFrontLineOrder { order_id, .. } => simulation
                .state()
                .offensive_plan_for_source(*order_id)
                .map(|plan| plan.id),
            _ => None,
        };
        let offensive_units = offensive_id
            .map(|id| simulation.state().offensive_execution_affected_units(id))
            .unwrap_or_default();
        let front_line_plans_before = matches!(
            &command,
            ech_sim::GameCommand::FormArmy { .. }
                | ech_sim::GameCommand::FormArmyGroup { .. }
                | ech_sim::GameCommand::SetFrontLineObjective { .. }
                | ech_sim::GameCommand::OrderFormationAdvance { .. }
                | ech_sim::GameCommand::ClearFrontLineObjective { .. }
                | ech_sim::GameCommand::SetReserveFormation { .. }
                | ech_sim::GameCommand::CommitReserveFormation { .. }
                | ech_sim::GameCommand::SetCorpsObjective { .. }
                | ech_sim::GameCommand::SetOffensiveExecution { .. }
                | ech_sim::GameCommand::CreateFrontLineOrder { .. }
                | ech_sim::GameCommand::CreateDefensiveFrontLineOrder { .. }
                | ech_sim::GameCommand::SetFallbackExecution { .. }
                | ech_sim::GameCommand::SupersedeFallbackLine { .. }
                | ech_sim::GameCommand::SetOffensiveEnemyHandling { .. }
                | ech_sim::GameCommand::SetDefensiveIntent { .. }
                | ech_sim::GameCommand::SetFrontLineParticipation { .. }
                | ech_sim::GameCommand::ReplaceFrontLineGeometry { .. }
                | ech_sim::GameCommand::DeleteFrontLineOrder { .. }
        )
        .then(|| movement_plan_invalidation_stamps(simulation.state()));
        let cancelling = match &command {
            ech_sim::GameCommand::CancelCombat { combat_id } => Some(*combat_id),
            ech_sim::GameCommand::ClearMovementPlan { unit_id } => {
                simulation.state().attacking_battle(*unit_id)
            }
            _ => None,
        };
        let cancelled_combat_participants = cancelling.and_then(|id| {
            simulation
                .state()
                .combat(id)
                .filter(|combat| combat.status() == ech_sim::CombatStatus::Active)
                .map(|combat| {
                    combat
                        .participants()
                        .map(ech_sim::CombatParticipant::unit_id)
                        .collect::<Vec<_>>()
                })
        });
        let units_before = matches!(
            &command,
            ech_sim::GameCommand::FormArmy { .. } | ech_sim::GameCommand::FormArmyGroup { .. }
        )
        .then(|| {
            simulation
                .state()
                .units()
                .map(ech_sim::Unit::id)
                .collect::<std::collections::BTreeSet<_>>()
        });
        let personnel_command = matches!(
            command,
            ech_sim::GameCommand::ConvertPersonnel { .. }
                | ech_sim::GameCommand::SetAutomaticPersonnelConversion { .. }
                | ech_sim::GameCommand::SetUnitReplacementsEnabled { .. }
                | ech_sim::GameCommand::AssignFormation { .. }
                | ech_sim::GameCommand::TransferFormations { .. }
                | ech_sim::GameCommand::Reorganise { .. }
                | ech_sim::GameCommand::CancelHandoff { .. }
                | ech_sim::GameCommand::SetCommandRetention { .. }
                | ech_sim::GameCommand::DisbandEmptyCommand { .. }
                | ech_sim::GameCommand::ApplyBattleGroup { .. }
                | ech_sim::GameCommand::CommitReserveFormation { .. }
                | ech_sim::GameCommand::SetReserveFormation { .. }
                | ech_sim::GameCommand::KeepFormationIndependent { .. }
        );
        let redirect = matches!(&command, ech_sim::GameCommand::Redeploy { unit_ids, append:false, .. }
            if unit_ids.iter().any(|&id| simulation.state().redeployment(id).is_some_and(|s|
                s.phase == ech_sim::RedeploymentPhase::Travelling && s.completed_edges > 0)));
        let admission = simulation.apply_player_command(&command);
        if matches!(command, ech_sim::GameCommand::ChangeTemplate { .. }) {
            outcome.template_result = admission.as_ref().ok().cloned();
        }
        if let ech_sim::GameCommand::PlayerOrder { target, append, .. }
        | ech_sim::GameCommand::Redeploy { target, append, .. } = &command
        {
            outcome.player_order_append = *append;
            outcome.redirected_in_transit = redirect;
            outcome.player_order_redeploy =
                matches!(command, ech_sim::GameCommand::Redeploy { .. });
            outcome.player_order_revision = outcome.player_order_revision.saturating_add(1);
            outcome.player_order_target = Some(*target);
            outcome.player_order = match &admission {
                Ok(
                    ech_sim::CommandResult::GroupAreaMove(group)
                    | ech_sim::CommandResult::GroupAreaAdvance(group),
                ) => Some(group.clone()),
                _ => None,
            };
        }
        if let ech_sim::GameCommand::OrderFormationAdvance { review } = &command {
            let message = match &admission {
                Ok(ech_sim::CommandResult::FrontLineObjective(
                    ech_sim::FrontLineObjectiveCommandResult::Updated { source, .. },
                )) => format!(
                    "Capture and hold accepted on line {source}. Inspect the objective for progress."
                ),
                Ok(ech_sim::CommandResult::GroupAreaAdvance(result)) => format!(
                    "Tactical advance accepted for {} Battalions.",
                    result.assigned.len()
                ),
                Ok(other) => receipts::rejection_reason(other, simulation.state())
                    .unwrap_or_else(|| "Advance unavailable.".into()),
                Err(_) => "Advance rejected by country authority.".into(),
            };
            outcome.advance_receipt = Some((review.formation, message));
            outcome.advance_revision = outcome.advance_revision.saturating_add(1);
        }
        if let ech_sim::GameCommand::SetCommanderPolicy { formation, .. }
        | ech_sim::GameCommand::ReviewCommanderDecision { formation, .. } = &command
        {
            outcome.intelligence_result = Some((
                *formation,
                match &admission {
                    Ok(ech_sim::CommandResult::Intelligence(result)) => *result,
                    _ => ech_sim::IntelligenceResult::Rejected(
                        ech_sim::IntelligenceReason::Authority,
                    ),
                },
            ));
        }
        draft.record(&command, admission.as_ref().ok());
        if feedback.is_some() {
            receipts::record(
                &mut receipt,
                &command,
                admission.as_ref(),
                simulation.state(),
            );
        }
        let result = match admission {
            Ok(result) => result,
            Err(rejection) => {
                if personnel_command {
                    outcome.personnel_result = Some(Err(rejection));
                    outcome.personnel_revision = outcome.personnel_revision.saturating_add(1);
                }
                if matches!(command, ech_sim::GameCommand::ApplyBattleGroup { .. }) {
                    outcome.battle_group_result = Some(Err(rejection));
                    outcome.battle_group_revision = outcome.battle_group_revision.saturating_add(1);
                }
                if matches!(
                    command,
                    ech_sim::GameCommand::RepositionFormation { .. }
                        | ech_sim::GameCommand::MarchFormation { .. }
                        | ech_sim::GameCommand::AppendFormationMarch { .. }
                        | ech_sim::GameCommand::PlayerFormationMarch { .. }
                        | ech_sim::GameCommand::MarchFormations { .. }
                        | ech_sim::GameCommand::CancelFormationRelocation { .. }
                ) {
                    outcome.relocation_result = Some(Err(rejection));
                    outcome.relocation_revision = outcome.relocation_revision.saturating_add(1);
                }
                if matches!(
                    command,
                    ech_sim::GameCommand::SetFrontLineObjective { .. }
                        | ech_sim::GameCommand::ClearFrontLineObjective { .. }
                ) {
                    outcome.objective_result = Some(Err(rejection));
                    outcome.objective_revision = outcome.objective_revision.saturating_add(1);
                }
                outcome.result = None;
                outcome.authority_rejection = Some(rejection);
                continue;
            }
        };
        outcome.authority_rejection = None;
        if personnel_command {
            outcome.personnel_result = Some(Ok(result.clone()));
            outcome.personnel_revision = outcome.personnel_revision.saturating_add(1);
        }
        if let ech_sim::CommandResult::BattleGroup(group) = &result {
            outcome.battle_group_result = Some(Ok(group.clone()));
            outcome.battle_group_revision = outcome.battle_group_revision.saturating_add(1);
            if !matches!(group, ech_sim::BattleGroupCommandResult::Rejected(_))
                && let ech_sim::GameCommand::ApplyBattleGroup { preview, .. } = &command
                && let Some(invalidations) = invalidations.as_deref_mut()
            {
                invalidations.mark_units(&preview.affected_units);
            }
        }
        if let ech_sim::CommandResult::FrontLineObjective(objective) = &result {
            outcome.objective_result = Some(Ok(objective.clone()));
            outcome.objective_revision = outcome.objective_revision.saturating_add(1);
        }
        if let ech_sim::CommandResult::FormationRelocation(relocation) = &result {
            if let Some(invalidations) = invalidations.as_deref_mut()
                && let ech_sim::GameCommand::MarchFormations { batch } = &command
                && matches!(
                    relocation,
                    ech_sim::RelocationCommandResult::Accepted { .. }
                )
            {
                for review in &batch.reviews {
                    for participant in &review.march.preview.participants {
                        invalidations.mark_unit(participant.unit_id);
                    }
                }
            }
            outcome.relocation_result = Some(Ok(relocation.clone()));
            outcome.relocation_revision = outcome.relocation_revision.saturating_add(1);
            if let Some(invalidations) = invalidations.as_deref_mut()
                && let ech_sim::RelocationCommandResult::Accepted { plan_id }
                | ech_sim::RelocationCommandResult::Cancelled { plan_id } = relocation
                && let Some(plan) = simulation.state().relocation_plan(*plan_id)
            {
                for participant in &plan.participants {
                    invalidations.mark_unit(participant.unit_id);
                }
            }
        }
        if let Some(invalidations) = invalidations.as_deref_mut() {
            if let Some(before) = units_before {
                let created = simulation
                    .state()
                    .units()
                    .map(ech_sim::Unit::id)
                    .filter(|id| !before.contains(id))
                    .collect::<Vec<_>>();
                invalidations.mark_units(&created);
            }
            invalidations.mark_units(&offensive_units);
            mark_command_result_invalidations(&result, invalidations);
            if matches!(
                result,
                ech_sim::CommandResult::CombatCancelled { .. }
                    | ech_sim::CommandResult::MovementPlanCleared { .. }
            ) && let Some(participants) = cancelled_combat_participants
            {
                invalidations.mark_units(&participants);
            }
            if let Some(before) = front_line_plans_before {
                let after = movement_plan_invalidation_stamps(simulation.state());
                let changed = changed_movement_plan_units(&before, &after);
                invalidations.mark_units(&changed);
            }
        }
        // Keep the latest result for the readout.
        outcome.result = Some(result);
    }
    if let (Some(feedback), Some(receipt)) = (feedback.as_deref_mut(), receipt) {
        receipt.publish(feedback, simulation.clock().elapsed(), clock.as_deref());
    }
}

fn advance_simulation_clock(
    time: Res<Time>,
    mut control: ResMut<ClockControl>,
    mut simulation: ResMut<SimulationResource>,
    mut invalidations: Option<ResMut<PresentationInvalidations>>,
    mut timing: Option<ResMut<crate::timing_capture::TimingCapture>>,
    battle_group_ui: Option<Res<crate::battle_groups::BattleGroupUi>>,
    mut guide: Option<ResMut<crate::session::guided::Guide>>,
) {
    if battle_group_ui
        .as_deref()
        .is_some_and(crate::battle_groups::BattleGroupUi::blocks_simulation)
    {
        control.accumulator_ns = 0;
        return;
    }
    if simulation.encounter_finished() {
        control.paused = true;
        control.accumulator_ns = 0;
        return;
    }
    let batch_started = timing.as_deref_mut().and_then(|capture| {
        capture.begin_driver(
            control.is_paused(),
            control.speed(),
            simulation.clock().elapsed().value(),
        )
    });
    let delta_ns = time.delta().as_nanos();
    let (ticks, new_accumulator) = simulation_ticks_for_frame(&control, delta_ns);
    for _ in 0..ticks {
        let tick_started = batch_started.map(|_| std::time::Instant::now());
        let outcome = simulation.advance_one_tick();
        if let (Some(started), Some(capture)) = (tick_started, timing.as_deref_mut()) {
            capture.finish_tick(started);
        }
        if let Some(guide) = guide.as_deref_mut() {
            guide.observe_race_tick(simulation.state());
        }
        if let Some(invalidations) = invalidations.as_deref_mut() {
            invalidations.mark_units(outcome.changed_units());
        }
        if simulation.encounter_finished() {
            control.paused = true;
            break;
        }
    }
    if let (Some(started), Some(capture)) = (batch_started, timing.as_deref_mut()) {
        let discarded = if control.is_paused() {
            0
        } else {
            control
                .accumulator_ns
                .saturating_add(delta_ns)
                .saturating_sub(
                    u128::from(ticks)
                        * (NS_PER_SECOND / u128::from(control.speed().ticks_per_second())),
                )
                .saturating_sub(new_accumulator)
        };
        capture.finish_driver(
            started,
            simulation.clock().elapsed().value(),
            new_accumulator,
            discarded,
        );
    }
    control.accumulator_ns = if simulation.encounter_finished() {
        0
    } else {
        new_accumulator
    };
}

#[allow(clippy::type_complexity)]
fn update_clock_ui(
    simulation: Res<SimulationResource>,
    control: Res<ClockControl>,
    mut timing: Option<ResMut<crate::timing_capture::TimingCapture>>,
    mut clock_widgets: ParamSet<(
        Query<&mut Text, With<ClockReadout>>,
        Query<&mut Text, With<ClockStatusReadout>>,
        Query<(&mut Text, &mut TextColor), With<ClockPauseButton>>,
        Query<(&mut TextColor, &ClockSpeedButton)>,
    )>,
) {
    let date_text = clock_readout_text(simulation.clock());
    if let Ok(mut text) = clock_widgets.p0().single_mut()
        && text.as_str() != date_text
    {
        **text = date_text;
        if let Some(capture) = timing.as_deref_mut() {
            capture.clock_changed();
        }
    }

    let status_text = if simulation.encounter_finished() {
        "Encounter ended".to_owned()
    } else {
        clock_status_text(&control)
    };
    if let Ok(mut text) = clock_widgets.p1().single_mut()
        && text.as_str() != status_text
    {
        **text = status_text;
    }

    let pause_label = if simulation.encounter_finished() {
        "Ended"
    } else {
        pause_button_label(&control)
    };
    let pause_color = pause_button_color(&control);
    if let Ok((mut text, mut color)) = clock_widgets.p2().single_mut() {
        if text.as_str() != pause_label {
            **text = pause_label.to_owned();
        }
        if *color != TextColor(pause_color) {
            *color = TextColor(pause_color);
        }
    }

    let mut speed_buttons = clock_widgets.p3();
    for (mut color, button) in &mut speed_buttons {
        let target = if button.level() == control.speed() {
            SELECTED_SPEED_COLOR
        } else {
            DEFAULT_SPEED_COLOR
        };
        if *color != TextColor(target) {
            *color = TextColor(target);
        }
    }
}

/// The production workspace suspends the clock driver without changing the
/// player's pause, speed or fractional progress. Its ordinary presentation
/// resumes on the same frame the workspace closes.
#[allow(clippy::type_complexity)]
fn show_workspace_pause(
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut status: Query<&mut Text, With<ClockStatusReadout>>,
    mut pause: Query<
        (&mut Text, &mut TextColor),
        (With<ClockPauseButton>, Without<ClockStatusReadout>),
    >,
    mut buttons: Query<
        (&mut BackgroundColor, &mut crate::ui_theme::UiButtonEnabled),
        With<ClockButtonAction>,
    >,
) {
    if let Ok(mut text) = status.single_mut()
        && text.as_str() != "PAUSED · Editing"
    {
        **text = "PAUSED · Editing".into();
    }
    if let Ok((mut text, mut color)) = pause.single_mut() {
        if text.as_str() != "Paused" {
            **text = "Paused".into();
        }
        color.set_if_neq(TextColor(theme.disabled_tint));
    }
    for (mut background, mut enabled) in &mut buttons {
        if enabled.0 {
            enabled.0 = false;
        }
        background.set_if_neq(BackgroundColor(theme.button_disabled));
    }
}

fn update_clock_button_surfaces(
    control: Res<ClockControl>,
    simulation: Res<SimulationResource>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut buttons: Query<
        (
            &ClockButtonAction,
            &Interaction,
            &mut BackgroundColor,
            &mut crate::ui_theme::UiButtonEnabled,
        ),
        With<Button>,
    >,
) {
    for (action, interaction, mut background, mut enabled) in &mut buttons {
        if enabled.0 == simulation.encounter_finished() {
            enabled.0 = !simulation.encounter_finished();
        }
        let selected =
            matches!(action, ClockButtonAction::SelectSpeed(speed) if *speed == control.speed());
        background.set_if_neq(BackgroundColor(theme.button_color(
            *interaction,
            !simulation.encounter_finished(),
            selected,
        )));
    }
}

#[cfg(test)]
mod tests {
    use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
    use std::time::Duration;

    use bevy::prelude::*;
    use ech_sim::SimClock;

    use super::{
        ClockButtonAction, ClockControl, NS_PER_SECOND, SpeedLevel, apply_clock_button,
        changed_movement_plan_units, clock_readout_text, clock_status_text,
        cursor_over_clock_panel, mark_command_result_invalidations,
        movement_plan_invalidation_stamps, pause_button_label, simulation_ticks_for_frame,
    };

    fn playable_clock_app(deadline_ticks: u64) -> App {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = ech_sim::build_playable_encounter(
            map,
            ech_sim::EncounterRules {
                deadline_ticks,
                ..default()
            },
        )
        .unwrap()
        .state;
        let mut app = App::new();
        app.insert_resource(crate::simulation::SimulationResource::for_player(
            state,
            ech_sim::FactionId::SideA,
        ))
        .init_resource::<ClockControl>()
        .init_resource::<Time>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<crate::overview::Overview>()
        .init_resource::<crate::camera::OperationalCameraSettings>()
        .add_systems(
            Update,
            (
                super::handle_clock_keyboard,
                super::advance_simulation_clock,
            )
                .chain(),
        );
        app
    }

    #[test]
    fn basic_supply_pause_speed_and_frame_partitions_preserve_authority() {
        fn supply_clock_app() -> App {
            let mut state = crate::simulation::SimulationResource::provisional()
                .state()
                .clone();
            let mut config = ech_sim::northern_italy_supply_config();
            for source in &mut config.sources {
                source.range_cost = 1;
            }
            state.enable_supply(config).unwrap();
            state.apply_command(&ech_sim::GameCommand::IssueAdvanceTo {
                unit_id: ech_sim::UnitId::new(1010),
                destination: ech_core::MicroHexCoord::new(-5, 4),
                append: false,
            });
            let mut app = App::new();
            app.insert_resource(crate::simulation::SimulationResource::new(state))
                .init_resource::<ClockControl>()
                .init_resource::<Time>()
                .add_systems(Update, super::advance_simulation_clock);
            app
        }
        let mut slow = supply_clock_app();
        let mut fast = supply_clock_app();
        apply_clock_button(
            &mut slow.world_mut().resource_mut::<ClockControl>(),
            ClockButtonAction::PauseToggle,
        );
        apply_clock_button(
            &mut fast.world_mut().resource_mut::<ClockControl>(),
            ClockButtonAction::SelectSpeed(SpeedLevel::Three),
        );
        apply_clock_button(
            &mut fast.world_mut().resource_mut::<ClockControl>(),
            ClockButtonAction::PauseToggle,
        );
        for step in 0..120 {
            // One slow tick in two equal wall-time partitions.
            for _ in 0..2 {
                slow.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_millis(500));
                slow.update();
            }
            if step % 12 == 0 {
                apply_clock_button(
                    &mut fast.world_mut().resource_mut::<ClockControl>(),
                    ClockButtonAction::PauseToggle,
                );
                let paused = fast
                    .world()
                    .resource::<crate::simulation::SimulationResource>()
                    .state()
                    .clone();
                fast.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs(3));
                fast.update();
                assert_eq!(
                    fast.world()
                        .resource::<crate::simulation::SimulationResource>()
                        .state(),
                    &paused
                );
                apply_clock_button(
                    &mut fast.world_mut().resource_mut::<ClockControl>(),
                    ClockButtonAction::PauseToggle,
                );
                // Twelve fast ticks in unequal wall-time partitions.
                for millis in [250, 750] {
                    fast.world_mut()
                        .resource_mut::<Time>()
                        .advance_by(Duration::from_millis(millis));
                    fast.update();
                }
            }
        }
        let slow = slow
            .world()
            .resource::<crate::simulation::SimulationResource>();
        let fast = fast
            .world()
            .resource::<crate::simulation::SimulationResource>();
        assert_eq!(slow.clock().elapsed().value(), 120);
        assert_eq!(slow.state(), fast.state());
        let status = slow
            .state()
            .unit_supply_status(ech_sim::UnitId::new(1010))
            .unwrap();
        assert_eq!(status.reason, ech_sim::SupplyAccessReason::NoConnection);
        assert!(status.stock < status.capacity);
    }

    #[test]
    fn playable_encounter_terminal_stops_tick_batch_and_cannot_resume() {
        let mut app = playable_clock_app(2);
        let initial = app
            .world()
            .resource::<crate::simulation::SimulationResource>()
            .state()
            .clone();
        *app.world_mut().resource_mut::<ClockControl>() = ClockControl {
            paused: false,
            speed: SpeedLevel::Five,
            accumulator_ns: 0,
        };
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
        let simulation = app
            .world()
            .resource::<crate::simulation::SimulationResource>();
        assert_eq!(simulation.clock().elapsed().value(), 2);
        assert!(simulation.encounter_finished());
        let terminal = simulation.state().clone();
        assert!(app.world().resource::<ClockControl>().is_paused());
        assert_eq!(app.world().resource::<ClockControl>().accumulator_ns, 0);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::simulation::SimulationResource>()
                .state(),
            &terminal
        );
        assert!(app.world().resource::<ClockControl>().is_paused());
        let fresh = playable_clock_app(2);
        assert_eq!(
            fresh
                .world()
                .resource::<crate::simulation::SimulationResource>()
                .state(),
            &initial
        );
    }

    #[test]
    fn playable_encounter_fixed_ticks_match_across_pause_speed_and_view_changes() {
        let mut slow = playable_clock_app(384);
        let mut fast = playable_clock_app(384);
        slow.world_mut().resource_mut::<ClockControl>().paused = false;
        *fast.world_mut().resource_mut::<ClockControl>() = ClockControl {
            paused: false,
            speed: SpeedLevel::Three,
            accumulator_ns: 0,
        };
        for step in 0..48 {
            slow.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs(1));
            slow.update();
            if step % 12 == 0 {
                fast.world_mut()
                    .resource_mut::<crate::overview::Overview>()
                    .toggle();
                fast.world_mut()
                    .resource_mut::<crate::camera::OperationalCameraSettings>()
                    .initial_yaw += 0.3;
                fast.world_mut().resource_mut::<ClockControl>().paused = true;
                fast.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs(3));
                let before = fast
                    .world()
                    .resource::<crate::simulation::SimulationResource>()
                    .state()
                    .clone();
                fast.update();
                assert_eq!(
                    fast.world()
                        .resource::<crate::simulation::SimulationResource>()
                        .state(),
                    &before
                );
                fast.world_mut().resource_mut::<ClockControl>().paused = false;
                fast.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs(1));
                fast.update();
            }
        }
        let slow = slow
            .world()
            .resource::<crate::simulation::SimulationResource>();
        let fast = fast
            .world()
            .resource::<crate::simulation::SimulationResource>();
        assert_eq!(slow.clock().elapsed().value(), 48);
        assert_eq!(slow.state(), fast.state());
    }

    fn enqueue_test_command_once(
        mut queued: ResMut<crate::simulation::CommandQueue>,
        mut queued_once: Local<bool>,
    ) {
        if !*queued_once {
            queued.push(ech_sim::GameCommand::ClearMovementPlan {
                unit_id: ech_sim::UnitId::new(1001),
            });
            *queued_once = true;
        }
    }

    fn enqueue_toolbar_phase(mut queued: ResMut<crate::simulation::CommandQueue>) {
        queued.push(ech_sim::GameCommand::ClearMovementPlan {
            unit_id: ech_sim::UnitId::new(1),
        });
    }

    fn enqueue_front_line_phase(mut queued: ResMut<crate::simulation::CommandQueue>) {
        queued.push(ech_sim::GameCommand::ClearMovementPlan {
            unit_id: ech_sim::UnitId::new(2),
        });
    }

    fn enqueue_map_phase(mut queued: ResMut<crate::simulation::CommandQueue>) {
        queued.push(ech_sim::GameCommand::ClearMovementPlan {
            unit_id: ech_sim::UnitId::new(3),
        });
    }

    fn running_control(speed: SpeedLevel) -> ClockControl {
        let mut control = ClockControl::default();
        control.toggle_pause();
        control.select_speed(speed);
        control
    }

    fn run_partitions(speed: SpeedLevel, deltas: &[u128]) -> (u32, u128) {
        let mut control = running_control(speed);
        let mut total_ticks = 0u32;
        for &delta in deltas {
            let (ticks, acc) = simulation_ticks_for_frame(&control, delta);
            total_ticks = total_ticks.saturating_add(ticks);
            control.accumulator_ns = acc;
        }
        (total_ticks, control.accumulator_ns)
    }

    #[test]
    fn default_control_is_paused_at_speed_one() {
        let control = ClockControl::default();
        assert!(control.is_paused());
        assert_eq!(control.speed(), SpeedLevel::One);
        assert_eq!(control.accumulator_ns, 0);
    }

    #[test]
    fn commands_produced_after_the_authoritative_boundary_apply_next_frame() {
        let mut app = App::new();
        app.insert_resource(crate::simulation::SimulationResource::provisional())
            .init_resource::<crate::simulation::CommandQueue>()
            .init_resource::<crate::simulation::CommandOutcome>()
            .init_resource::<crate::simulation::PresentationInvalidations>()
            .add_systems(
                PreUpdate,
                super::apply_queued_commands.in_set(super::AuthoritativeFrameBoundary),
            )
            .add_systems(Update, enqueue_test_command_once);

        app.update();
        assert!(
            !app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        app.update();
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
    }

    #[test]
    fn defensive_encounter_queue_reports_actor_rejection_without_changing_enemy_orders() {
        let state = crate::simulation::SimulationResource::provisional()
            .state()
            .clone();
        let mut app = App::new();
        app.insert_resource(crate::simulation::SimulationResource::for_player(
            state.clone(),
            ech_sim::FactionId::SideA,
        ))
        .init_resource::<crate::simulation::CommandQueue>()
        .init_resource::<crate::simulation::CommandOutcome>()
        .init_resource::<crate::simulation::PresentationInvalidations>()
        .add_systems(PreUpdate, super::apply_queued_commands);
        app.world_mut()
            .resource_mut::<crate::simulation::CommandQueue>()
            .push(ech_sim::GameCommand::IssueAdvanceTo {
                unit_id: ech_sim::UnitId::new(2001),
                destination: ech_core::MicroHexCoord::new(-1, 0),
                append: false,
            });
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::simulation::SimulationResource>()
                .state(),
            &state
        );
        let result = app.world().resource::<crate::simulation::CommandOutcome>();
        assert!(result.result.is_none());
        assert!(result.authority_rejection.is_some());
        assert!(
            app.world()
                .resource::<crate::simulation::PresentationInvalidations>()
                .changed_units()
                .is_empty()
        );
    }

    #[test]
    fn gameplay_command_producer_phases_have_stable_cross_source_order() {
        let mut app = App::new();
        app.init_resource::<crate::simulation::CommandQueue>()
            .configure_sets(
                Update,
                (
                    super::GameplayCommandCollection::Toolbar,
                    super::GameplayCommandCollection::FrontLine,
                )
                    .chain(),
            )
            .configure_sets(PostUpdate, super::GameplayCommandCollection::Map)
            .add_systems(
                Update,
                enqueue_front_line_phase.in_set(super::GameplayCommandCollection::FrontLine),
            )
            .add_systems(
                Update,
                enqueue_toolbar_phase.in_set(super::GameplayCommandCollection::Toolbar),
            )
            .add_systems(
                PostUpdate,
                enqueue_map_phase.in_set(super::GameplayCommandCollection::Map),
            );
        app.update();
        assert_eq!(
            app.world_mut()
                .resource_mut::<crate::simulation::CommandQueue>()
                .drain(),
            vec![
                ech_sim::GameCommand::ClearMovementPlan {
                    unit_id: ech_sim::UnitId::new(1),
                },
                ech_sim::GameCommand::ClearMovementPlan {
                    unit_id: ech_sim::UnitId::new(2),
                },
                ech_sim::GameCommand::ClearMovementPlan {
                    unit_id: ech_sim::UnitId::new(3),
                },
            ]
        );
    }

    #[test]
    fn group_area_move_invalidates_every_assigned_unit_and_no_unassigned_unit() {
        let result = ech_sim::CommandResult::GroupAreaMove(ech_sim::GroupAreaMoveResult {
            assigned: vec![
                ech_sim::GroupUnitAssignment {
                    unit_id: ech_sim::UnitId::new(9),
                    destination: ech_core::MicroHexCoord::new(1, 0),
                    result: Box::new(ech_sim::CommandResult::MovementPlanReplaced {
                        unit_id: ech_sim::UnitId::new(9),
                        destination: ech_core::MicroHexCoord::new(1, 0),
                        issued_at: ech_sim::SimTick::ZERO,
                        revision: 1,
                    }),
                    estimated_arrival: None,
                },
                ech_sim::GroupUnitAssignment {
                    unit_id: ech_sim::UnitId::new(3),
                    destination: ech_core::MicroHexCoord::new(2, 0),
                    result: Box::new(ech_sim::CommandResult::MovementPlanReplaced {
                        unit_id: ech_sim::UnitId::new(3),
                        destination: ech_core::MicroHexCoord::new(2, 0),
                        issued_at: ech_sim::SimTick::ZERO,
                        revision: 1,
                    }),
                    estimated_arrival: None,
                },
            ],
            unassigned: vec![ech_sim::GroupUnitFailure {
                unit_id: ech_sim::UnitId::new(7),
                reason: ech_sim::GroupUnitFailureReason::NoRoute,
            }],
        });
        let mut invalidations = crate::simulation::PresentationInvalidations::default();
        mark_command_result_invalidations(&result, &mut invalidations);
        assert_eq!(
            invalidations
                .changed_units()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            vec![ech_sim::UnitId::new(3), ech_sim::UnitId::new(9)]
        );
    }

    #[test]
    fn destination_intent_results_invalidate_their_units() {
        let unit_id = ech_sim::UnitId::new(9);
        for result in [
            ech_sim::CommandResult::DestinationIntentSet {
                unit_id,
                destination: ech_core::MicroHexCoord::new(1, 0),
                issued_at: ech_sim::SimTick::ZERO,
                revision: 1,
                immediate_contact: None,
            },
            ech_sim::CommandResult::DestinationIntentAppended {
                unit_id,
                destination: ech_core::MicroHexCoord::new(2, 0),
                waypoint_count: 2,
                revision: 2,
                immediate_contact: None,
            },
        ] {
            let mut invalidations = crate::simulation::PresentationInvalidations::default();
            mark_command_result_invalidations(&result, &mut invalidations);
            assert_eq!(
                invalidations
                    .changed_units()
                    .iter()
                    .copied()
                    .collect::<Vec<_>>(),
                vec![unit_id]
            );
        }
    }

    #[test]
    fn rejected_explicit_attack_invalidates_cancelled_intent_presentation() {
        let rejected = ech_sim::UnitId::new(9);
        let defender = ech_sim::UnitId::new(10);
        let result = ech_sim::CommandResult::AttackOrder(ech_sim::AttackOrderResult {
            combat_id: None,
            accepted_active: Vec::new(),
            accepted_reserve: Vec::new(),
            rejected_attackers: vec![ech_sim::AttackUnitFailure {
                unit_id: rejected,
                reason: ech_sim::AttackUnitFailureReason::NotAdjacent,
            }],
            defenders: vec![defender],
            status: ech_sim::AttackOrderStatus::Rejected,
        });
        let mut invalidations = crate::simulation::PresentationInvalidations::default();

        mark_command_result_invalidations(&result, &mut invalidations);

        assert_eq!(
            invalidations
                .changed_units()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [rejected, defender]
        );
    }

    #[test]
    fn successful_corps_creation_invalidates_its_new_headquarters_unit() {
        let result = ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id: ech_sim::FormationId::new(900),
            headquarters_unit: ech_sim::UnitId::new(9_000),
            command_host: ech_sim::FormationId::new(900),
            direct_subordinates: vec![
                ech_sim::FormationId::new(110),
                ech_sim::FormationId::new(112),
            ],
            structure_revision: 4,
            operational_revision: 7,
        });
        let mut invalidations = crate::simulation::PresentationInvalidations::default();
        mark_command_result_invalidations(&result, &mut invalidations);

        assert_eq!(
            invalidations
                .changed_units()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            [ech_sim::UnitId::new(9_000)]
        );
    }

    #[test]
    fn front_line_command_invalidations_follow_exact_active_plan_deltas() {
        let simulation = crate::simulation::SimulationResource::provisional();
        let edge = simulation
            .state()
            .territorial_boundary(ech_sim::FactionId::SideA)
            .edges()[0];
        let command = ech_sim::GameCommand::CreateFrontLineOrder {
            issuing_faction: ech_sim::FactionId::SideA,
            commanding_formation: ech_sim::FormationId::new(110),
            edges: vec![edge],
        };
        let mut expected_state = simulation.state().clone();
        let before = movement_plan_invalidation_stamps(&expected_state);
        let expected_result = expected_state.apply_command(&command);
        let order_id = match &expected_result {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => *order_id,
            other => panic!("frontline fixture should create an order, got {other:?}"),
        };
        let after = movement_plan_invalidation_stamps(&expected_state);
        let expected_changed = changed_movement_plan_units(&before, &after);
        assert!(!expected_changed.is_empty());

        let mut queue = crate::simulation::CommandQueue::default();
        queue.push(command.clone());
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(queue)
            .init_resource::<crate::simulation::CommandOutcome>()
            .init_resource::<crate::simulation::PresentationInvalidations>()
            .add_systems(PreUpdate, super::apply_queued_commands);
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::simulation::CommandOutcome>()
                .result
                .as_ref(),
            Some(&expected_result)
        );
        assert_eq!(
            app.world()
                .resource::<crate::simulation::PresentationInvalidations>()
                .changed_units()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            expected_changed
        );

        app.world_mut()
            .insert_resource(crate::simulation::PresentationInvalidations::default());
        app.world_mut()
            .resource_mut::<crate::simulation::CommandQueue>()
            .push(command);
        app.update();
        assert!(
            app.world()
                .resource::<crate::simulation::PresentationInvalidations>()
                .changed_units()
                .is_empty()
        );

        let replacement = *expected_state
            .territorial_boundary(ech_sim::FactionId::SideA)
            .edges()
            .last()
            .unwrap();
        for command in [
            ech_sim::GameCommand::ReplaceFrontLineGeometry {
                issuing_faction: ech_sim::FactionId::SideA,
                order_id,
                edges: vec![replacement],
            },
            ech_sim::GameCommand::DeleteFrontLineOrder {
                issuing_faction: ech_sim::FactionId::SideA,
                order_id,
            },
        ] {
            let before = movement_plan_invalidation_stamps(&expected_state);
            let expected_result = expected_state.apply_command(&command);
            let after = movement_plan_invalidation_stamps(&expected_state);
            let expected_changed = changed_movement_plan_units(&before, &after);
            app.world_mut()
                .insert_resource(crate::simulation::PresentationInvalidations::default());
            app.world_mut()
                .resource_mut::<crate::simulation::CommandQueue>()
                .push(command);
            app.update();
            assert_eq!(
                app.world()
                    .resource::<crate::simulation::CommandOutcome>()
                    .result
                    .as_ref(),
                Some(&expected_result)
            );
            assert_eq!(
                app.world()
                    .resource::<crate::simulation::PresentationInvalidations>()
                    .changed_units()
                    .iter()
                    .copied()
                    .collect::<Vec<_>>(),
                expected_changed
            );
        }
    }

    #[test]
    fn paused_clock_execution_command_releases_orders_and_invalidates_participants() {
        use ech_sim::{
            CommandResult, FactionId, FormationId, FrontLineCommandResult, GameCommand,
            OffensiveExecutionAction, OffensiveExecutionPhase, OffensivePlanCommandResult,
        };
        let mut simulation = crate::simulation::SimulationResource::provisional();
        let edge = simulation
            .state()
            .territorial_boundary(FactionId::SideA)
            .edges()[0];
        let source = match simulation.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        }) {
            CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) => {
                order_id
            }
            other => panic!("{other:?}"),
        };
        let plan_id = match simulation.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![
                ech_core::MicroHexCoord::new(4, 0),
                ech_core::MicroHexCoord::new(4, 1),
            ],
        }) {
            CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) => id,
            other => panic!("{other:?}"),
        };
        simulation.apply_command(&GameCommand::SetOffensiveExecution {
            issuing_faction: FactionId::SideA,
            plan_id,
            action: OffensiveExecutionAction::Execute,
        });
        simulation.advance_one_tick();
        let participants = simulation
            .state()
            .offensive_execution_affected_units(plan_id);
        assert!(!participants.is_empty());
        let tick = simulation.clock().elapsed();
        let mut queue = crate::simulation::CommandQueue::default();
        queue.push(GameCommand::SetOffensiveExecution {
            issuing_faction: FactionId::SideA,
            plan_id,
            action: OffensiveExecutionAction::Pause,
        });
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(queue)
            .init_resource::<crate::simulation::CommandOutcome>()
            .init_resource::<crate::simulation::PresentationInvalidations>()
            .add_systems(PreUpdate, super::apply_queued_commands);
        app.update();
        let simulation = app
            .world()
            .resource::<crate::simulation::SimulationResource>();
        assert_eq!(simulation.clock().elapsed(), tick);
        assert_eq!(
            simulation
                .state()
                .offensive_plan(plan_id)
                .unwrap()
                .execution
                .phase,
            OffensiveExecutionPhase::Paused
        );
        for unit in participants {
            assert!(
                !simulation
                    .state()
                    .destination_intent(unit)
                    .is_some_and(|intent| intent.status().is_active())
            );
            assert!(
                app.world()
                    .resource::<crate::simulation::PresentationInvalidations>()
                    .changed_units()
                    .contains(&unit)
            );
        }
    }

    #[test]
    fn front_line_participation_invalidations_follow_exact_active_plan_deltas() {
        let mut state = crate::simulation::SimulationResource::provisional()
            .state()
            .clone();
        let edge = state
            .territorial_boundary(ech_sim::FactionId::SideA)
            .edges()[0];
        let corps = crate::simulation::create_test_corps(&mut state, ech_sim::FactionId::SideA);
        let order_id = match state.apply_command(&ech_sim::GameCommand::CreateFrontLineOrder {
            issuing_faction: ech_sim::FactionId::SideA,
            commanding_formation: corps,
            edges: vec![edge],
        }) {
            ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };
        let command = ech_sim::GameCommand::SetFrontLineParticipation {
            issuing_faction: ech_sim::FactionId::SideA,
            order_id,
            formation: ech_sim::FormationId::new(110),
            participating: false,
        };
        let simulation = crate::simulation::SimulationResource::new(state.clone());
        let before = movement_plan_invalidation_stamps(&state);
        let expected_result = state.apply_command(&command);
        let after = movement_plan_invalidation_stamps(&state);
        let expected_changed = changed_movement_plan_units(&before, &after);
        assert!(!expected_changed.is_empty());

        let mut queue = crate::simulation::CommandQueue::default();
        queue.push(command);
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(queue)
            .init_resource::<crate::simulation::CommandOutcome>()
            .init_resource::<crate::simulation::PresentationInvalidations>()
            .add_systems(PreUpdate, super::apply_queued_commands);
        app.update();

        assert_eq!(
            app.world()
                .resource::<crate::simulation::CommandOutcome>()
                .result
                .as_ref(),
            Some(&expected_result)
        );
        assert_eq!(
            app.world()
                .resource::<crate::simulation::PresentationInvalidations>()
                .changed_units()
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            expected_changed
        );
    }

    #[test]
    fn paused_simulation_processes_zero_ticks_and_keeps_accumulator() {
        let control = ClockControl::default();
        let (ticks, acc) = simulation_ticks_for_frame(&control, NS_PER_SECOND);
        assert_eq!(ticks, 0);
        assert_eq!(acc, 0);

        let mut control = control;
        control.accumulator_ns = 123;
        let (ticks, acc) = simulation_ticks_for_frame(&control, NS_PER_SECOND);
        assert_eq!(ticks, 0);
        assert_eq!(acc, 123);
    }

    #[test]
    fn resuming_uses_the_previously_selected_speed() {
        let mut control = ClockControl::default();
        control.select_speed(SpeedLevel::Four);
        assert!(control.is_paused());
        // Paused: changing speed does not advance time.
        let (ticks, _) = simulation_ticks_for_frame(&control, NS_PER_SECOND);
        assert_eq!(ticks, 0);

        control.toggle_pause();
        assert!(!control.is_paused());
        assert_eq!(control.speed(), SpeedLevel::Four);
        let (ticks, acc) = simulation_ticks_for_frame(&control, NS_PER_SECOND);
        // Speed 4 = 32 ticks per real second.
        assert_eq!(ticks, 32);
        assert_eq!(acc, 0);
    }

    #[test]
    fn each_speed_level_maps_to_its_documented_tick_rate() {
        let expected = [
            (SpeedLevel::One, 1u32),
            (SpeedLevel::Two, 4),
            (SpeedLevel::Three, 12),
            (SpeedLevel::Four, 32),
            (SpeedLevel::Five, 96),
        ];
        for (level, rate) in expected {
            assert_eq!(level.ticks_per_second(), rate);
            let (ticks, _) = simulation_ticks_for_frame(&running_control(level), NS_PER_SECOND);
            assert_eq!(ticks, rate);
        }
    }

    #[test]
    fn speed_cannot_decrease_below_one() {
        let mut control = ClockControl::default();
        assert_eq!(control.speed(), SpeedLevel::One);
        control.decrease_speed();
        assert_eq!(control.speed(), SpeedLevel::One);
        apply_clock_button(&mut control, ClockButtonAction::SpeedDown);
        assert_eq!(control.speed(), SpeedLevel::One);
    }

    #[test]
    fn speed_cannot_increase_above_five() {
        let mut control = ClockControl::default();
        control.select_speed(SpeedLevel::Five);
        control.increase_speed();
        assert_eq!(control.speed(), SpeedLevel::Five);
        apply_clock_button(&mut control, ClockButtonAction::SpeedUp);
        assert_eq!(control.speed(), SpeedLevel::Five);
    }

    #[test]
    fn minus_and_plus_modify_speed_without_wrapping() {
        let mut control = ClockControl::default();
        control.select_speed(SpeedLevel::Three);
        apply_clock_button(&mut control, ClockButtonAction::SpeedDown);
        assert_eq!(control.speed(), SpeedLevel::Two);
        apply_clock_button(&mut control, ClockButtonAction::SpeedUp);
        assert_eq!(control.speed(), SpeedLevel::Three);
        apply_clock_button(&mut control, ClockButtonAction::SpeedUp);
        assert_eq!(control.speed(), SpeedLevel::Four);
    }

    #[test]
    fn equivalent_frame_time_partitions_process_the_same_number_of_ticks() {
        // 3 seconds at speed 2 (4 ticks/s) = 12 ticks; no cap is hit (12 < 96).
        let one_frame = run_partitions(SpeedLevel::Two, &[3 * NS_PER_SECOND]);
        let ten_frames = run_partitions(SpeedLevel::Two, &[300_000_000; 10]);
        let sixty_frames = run_partitions(SpeedLevel::Two, &[50_000_000; 60]);

        assert_eq!(one_frame, (12, 0));
        assert_eq!(ten_frames, (12, 0));
        assert_eq!(sixty_frames, (12, 0));
        assert_eq!(one_frame, ten_frames);
        assert_eq!(ten_frames, sixty_frames);
    }

    #[test]
    fn fractional_accumulator_remainder_is_retained_correctly() {
        let mut control = running_control(SpeedLevel::One);
        let (ticks, acc) = simulation_ticks_for_frame(&control, 500_000_000);
        assert_eq!(ticks, 0);
        assert_eq!(acc, 500_000_000);
        control.accumulator_ns = acc;
        let (ticks, acc) = simulation_ticks_for_frame(&control, 500_000_000);
        assert_eq!(ticks, 1);
        assert_eq!(acc, 0);
    }

    #[test]
    fn per_frame_catch_up_cap_is_obeyed() {
        // 10 seconds at speed 5 = 160 ticks due, but only 16 may run per frame.
        let (ticks, _) =
            simulation_ticks_for_frame(&running_control(SpeedLevel::Five), 10 * NS_PER_SECOND);
        assert_eq!(ticks, super::MAX_TICKS_PER_FRAME);
    }

    #[test]
    fn retained_excess_time_is_kept_and_processed_later() {
        let mut control = running_control(SpeedLevel::Five);
        let (_, acc) = simulation_ticks_for_frame(&control, 10 * NS_PER_SECOND);
        // Clamped to the ceiling after the capped frame.
        assert_eq!(acc, super::ACCUMULATOR_CEILING_NS);
        control.accumulator_ns = acc;
        // A later frame with no new input keeps catching up, retaining remainder.
        let (ticks, acc) = simulation_ticks_for_frame(&control, 0);
        assert_eq!(ticks, super::MAX_TICKS_PER_FRAME);
        assert_eq!(
            acc,
            super::ACCUMULATOR_CEILING_NS
                - u128::from(super::MAX_TICKS_PER_FRAME) * (NS_PER_SECOND / 96)
        );
    }

    #[test]
    fn clock_panel_pointer_blocking_tracks_responsive_ui_scale() {
        for (viewport, ui_scale, left, right, top, bottom) in [
            (
                Vec2::new(1280.0, 720.0),
                0.75_f32,
                986.0_f32,
                1271.0_f32,
                9.0_f32,
                99.0_f32,
            ),
            (Vec2::new(1920.0, 1080.0), 1.0, 1528.0, 1908.0, 12.0, 132.0),
            (Vec2::new(3840.0, 2160.0), 2.0, 3056.0, 3816.0, 24.0, 264.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, ui_scale);
            let centre = Vec2::new((left + right) * 0.5, (top + bottom) * 0.5);

            assert!(cursor_over_clock_panel(Some(centre), ui));
            assert!(cursor_over_clock_panel(Some(Vec2::new(left, top)), ui));
            assert!(cursor_over_clock_panel(Some(Vec2::new(right, bottom)), ui));
            assert!(!cursor_over_clock_panel(
                Some(Vec2::new(left - 1.0, centre.y)),
                ui
            ));
            assert!(!cursor_over_clock_panel(
                Some(Vec2::new(centre.x, top - 1.0)),
                ui
            ));
        }
        let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1280.0, 720.0), 1.0);
        assert!(!cursor_over_clock_panel(None, ui));
        assert!(!cursor_over_clock_panel(
            Some(Vec2::new(f32::NAN, 50.0)),
            ui
        ));
    }

    #[test]
    fn clock_ui_spawns_one_action_bearing_button_for_every_control() {
        let mut state = ech_sim::GameState::new(ech_core::MicroHexMap::new());
        state.advance_ticks(57);
        let mut app = App::new();
        app.insert_resource(crate::simulation::SimulationResource::new(state))
            .add_systems(Startup, super::setup_clock_ui);
        app.update();

        // The first rendered frame after restore must show the saved calendar,
        // even while a load notice blocks ordinary gameplay UI updates.
        let readout = app
            .world_mut()
            .query_filtered::<&Text, With<super::ClockReadout>>()
            .single(app.world())
            .unwrap();
        assert_eq!(readout.0, "1 January 1935 - 14:15");

        let mut buttons = app
            .world_mut()
            .query_filtered::<&ClockButtonAction, With<Button>>();
        let actions = buttons.iter(app.world()).copied().collect::<Vec<_>>();
        assert_eq!(actions.len(), 8);
        assert_eq!(
            actions
                .iter()
                .filter(|action| **action == ClockButtonAction::PauseToggle)
                .count(),
            1
        );
        assert_eq!(
            actions
                .iter()
                .filter(|action| **action == ClockButtonAction::SpeedDown)
                .count(),
            1
        );
        assert_eq!(
            actions
                .iter()
                .filter(|action| **action == ClockButtonAction::SpeedUp)
                .count(),
            1
        );
        for level in SpeedLevel::ALL {
            assert_eq!(
                actions
                    .iter()
                    .filter(|action| { **action == ClockButtonAction::SelectSpeed(level) })
                    .count(),
                1
            );
        }
    }

    #[test]
    fn clock_readout_text_matches_authoritative_calendar_components() {
        let mut clock = SimClock::provisional();
        assert_eq!(clock_readout_text(&clock), "1 January 1935 - 00:00");
        assert_eq!(
            clock_readout_text(&clock),
            clock.calendar().date_time_string()
        );
        clock.advance_by(4);
        assert_eq!(clock_readout_text(&clock), "1 January 1935 - 01:00");
        clock.advance_by(92);
        assert_eq!(clock_readout_text(&clock), "2 January 1935 - 00:00");
    }

    #[test]
    fn workspace_pause_is_display_only_and_restores_the_running_clock() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(crate::simulation::SimulationResource::provisional());
        world.init_resource::<crate::ui_theme::OperationalUiTheme>();
        let mut control = ClockControl::default();
        control.toggle_pause();
        control.select_speed(SpeedLevel::Three);
        control.accumulator_ns = 37;
        world.insert_resource(control);
        world.run_system_once(super::setup_clock_ui).unwrap();
        for (paused, label) in [
            (false, "RUNNING - Speed 3"),
            (true, "PAUSED · Editing"),
            (false, "RUNNING - Speed 3"),
        ] {
            if paused {
                world.run_system_once(super::show_workspace_pause).unwrap();
                for (action, mut state) in world
                    .query::<(&ClockButtonAction, &mut super::Interaction)>()
                    .iter_mut(&mut world)
                {
                    if *action == ClockButtonAction::PauseToggle {
                        *state = super::Interaction::Pressed;
                    }
                }
                world.run_system_once(super::handle_clock_click).unwrap();
            } else {
                world.run_system_once(super::update_clock_ui).unwrap();
                world
                    .run_system_once(super::update_clock_button_surfaces)
                    .unwrap();
            }
            assert_eq!(
                world
                    .query_filtered::<&Text, With<super::ClockStatusReadout>>()
                    .single(&world)
                    .unwrap()
                    .as_str(),
                label
            );
            assert!(
                world
                    .query_filtered::<&crate::ui_theme::UiButtonEnabled, With<ClockButtonAction>>()
                    .iter(&world)
                    .all(|e| e.0 != paused)
            );
            let clock = world.resource::<ClockControl>();
            assert!(!clock.is_paused());
            assert_eq!(clock.speed(), SpeedLevel::Three);
            assert_eq!(clock.accumulator_ns, 37);
        }
    }

    #[test]
    fn clock_status_text_reports_state_and_speed() {
        let mut control = ClockControl::default();
        assert_eq!(clock_status_text(&control), "PAUSED - Speed 1");
        assert_eq!(pause_button_label(&control), "Resume");
        control.toggle_pause();
        control.select_speed(SpeedLevel::Three);
        assert_eq!(clock_status_text(&control), "RUNNING - Speed 3");
        assert_eq!(pause_button_label(&control), "Pause");
    }

    #[test]
    fn space_toggles_pause_only_once_per_press() {
        let mut app = App::new();
        app.insert_resource(ClockControl::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.add_systems(Update, super::handle_clock_keyboard);

        assert!(app.world().resource::<ClockControl>().is_paused());

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        assert!(!app.world().resource::<ClockControl>().is_paused());

        // Holding Space for another frame must not toggle again. The real app's
        // input system clears `just_pressed` each frame; mimic that here.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
        assert!(!app.world().resource::<ClockControl>().is_paused());

        // A fresh press (release then press) toggles a second time.
        {
            let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keyboard.release(KeyCode::Space);
            keyboard.press(KeyCode::Space);
        }
        app.update();
        assert!(app.world().resource::<ClockControl>().is_paused());
    }

    #[test]
    fn selection_group_chords_never_alter_time_speed() {
        let mut app = App::new();
        app.init_resource::<ClockControl>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, super::handle_clock_keyboard);
        for modifier in [
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ] {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(modifier);
            keys.press(KeyCode::Digit5);
            app.update();
            assert_eq!(
                app.world().resource::<ClockControl>().speed(),
                SpeedLevel::One
            );
        }
    }

    #[test]
    fn numeric_keys_select_the_expected_speed() {
        let mut app = App::new();
        app.insert_resource(ClockControl::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.add_systems(Update, super::handle_clock_keyboard);

        for (key, level) in [
            (KeyCode::Digit1, SpeedLevel::One),
            (KeyCode::Digit2, SpeedLevel::Two),
            (KeyCode::Digit3, SpeedLevel::Three),
            (KeyCode::Digit4, SpeedLevel::Four),
            (KeyCode::Digit5, SpeedLevel::Five),
        ] {
            {
                let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keyboard.reset_all();
                keyboard.press(key);
            }
            app.update();
            assert_eq!(app.world().resource::<ClockControl>().speed(), level);
        }
    }

    #[test]
    fn minus_and_plus_keys_modify_speed_correctly() {
        let mut app = App::new();
        app.insert_resource(ClockControl::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.add_systems(Update, super::handle_clock_keyboard);

        {
            let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keyboard.reset_all();
            keyboard.press(KeyCode::Equal);
        }
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::Two
        );

        {
            let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keyboard.reset_all();
            keyboard.press(KeyCode::Minus);
        }
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::One
        );

        // Below speed 1 does not wrap.
        {
            let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keyboard.reset_all();
            keyboard.press(KeyCode::Minus);
        }
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::One
        );
    }

    #[test]
    fn changing_speed_while_paused_does_not_advance_time() {
        let mut app = App::new();
        app.insert_resource(crate::simulation::SimulationResource::provisional());
        app.insert_resource(ClockControl::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        let mut time: Time = Time::default();
        time.advance_by(Duration::from_secs_f32(1.0));
        app.insert_resource(time);
        app.add_systems(
            Update,
            (
                super::handle_clock_keyboard,
                super::advance_simulation_clock,
            )
                .chain(),
        );

        let initial = app
            .world()
            .resource::<crate::simulation::SimulationResource>()
            .clock()
            .elapsed();
        assert_eq!(initial, ech_sim::SimTick::ZERO);

        // Select speed 5 while paused.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit5);
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::Five
        );
        assert!(app.world().resource::<ClockControl>().is_paused());
        assert_eq!(
            app.world()
                .resource::<crate::simulation::SimulationResource>()
                .clock()
                .elapsed(),
            ech_sim::SimTick::ZERO
        );

        // Resume; the next frame advances at speed 5.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::simulation::SimulationResource>()
                .clock()
                .elapsed(),
            ech_sim::SimTick::new(96)
        );
    }

    #[test]
    fn clock_button_interactions_apply_pause_and_every_speed_action() {
        let mut app = App::new();
        app.insert_resource(ClockControl::default());
        app.add_systems(Update, super::handle_clock_click);

        app.world_mut()
            .spawn((Button, Interaction::Pressed, ClockButtonAction::PauseToggle));
        app.update();
        assert!(!app.world().resource::<ClockControl>().is_paused());

        for level in SpeedLevel::ALL {
            app.world_mut().spawn((
                Button,
                Interaction::Pressed,
                ClockButtonAction::SelectSpeed(level),
            ));
            app.update();
            assert_eq!(app.world().resource::<ClockControl>().speed(), level);
        }

        app.world_mut()
            .spawn((Button, Interaction::Pressed, ClockButtonAction::SpeedDown));
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::Four
        );
        app.world_mut()
            .spawn((Button, Interaction::Pressed, ClockButtonAction::SpeedUp));
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::Five
        );
    }

    fn native_time_test_app(frame_delta: Duration) -> (App, Entity) {
        use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
        use ech_sim::{FactionId, GameState, MovementProfile, Unit, UnitId};

        let mut map = MicroHexMap::new();
        for q in -2..=1 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, 0),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .expect("distinct line-map coordinates");
        }
        let mut state = GameState::new(map);
        state
            .insert_unit(Unit::new(
                UnitId::new(1001),
                FactionId::SideA,
                "Clock test battalion",
                MicroHexCoord::new(-2, 0),
                MovementProfile::ProvisionalGround,
            ))
            .expect("valid line-map placement");
        let mut app = App::new();
        app.add_plugins(bevy::time::TimePlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(frame_delta))
            .insert_resource(crate::simulation::SimulationResource::new(state))
            .insert_resource(running_control(SpeedLevel::Three))
            .init_resource::<crate::simulation::CommandQueue>()
            .init_resource::<crate::simulation::CommandOutcome>()
            .add_systems(PreUpdate, super::apply_queued_commands)
            .add_systems(
                Update,
                (super::advance_simulation_clock, super::update_clock_ui).chain(),
            );
        let readout = app
            .world_mut()
            .spawn((super::ClockReadout, Text::new("initial")))
            .id();
        // Time<Real> initializes its reference instant on the first update.
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::simulation::SimulationResource>()
                .clock()
                .elapsed(),
            ech_sim::SimTick::ZERO
        );
        (app, readout)
    }

    #[test]
    fn native_time_speed_three_batches_sequential_ticks_before_clock_refresh() {
        use ech_sim::{CommandResult, GameCommand, UnitId};

        for milliseconds in [250, 500] {
            let frame_delta = Duration::from_millis(milliseconds);
            let (mut app, readout) = native_time_test_app(frame_delta);
            let mut sequential = app
                .world()
                .resource::<crate::simulation::SimulationResource>()
                .state()
                .clone();
            let command = GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1001),
                destination: ech_core::MicroHexCoord::new(1, 0),
            };
            assert!(matches!(
                sequential.apply_command(&command),
                CommandResult::MovementPlanReplaced { .. }
            ));
            for _ in 0..3 {
                sequential.advance_one_tick();
            }
            app.world_mut()
                .resource_mut::<crate::simulation::CommandQueue>()
                .push(command);
            app.update();

            assert_eq!(app.world().resource::<Time<Real>>().delta(), frame_delta);
            assert_eq!(
                app.world().resource::<Time>().delta(),
                Duration::from_millis(250)
            );
            let simulation = app
                .world()
                .resource::<crate::simulation::SimulationResource>();
            assert_eq!(simulation.clock().elapsed(), ech_sim::SimTick::new(3));
            assert_eq!(simulation.state(), &sequential);
            assert_eq!(
                app.world()
                    .get::<Text>(readout)
                    .expect("clock readout")
                    .as_str(),
                "1 January 1935 - 00:45"
            );
            // The half-second frame loses time before the project accumulator;
            // the retained value is only integer tick-period rounding residue.
            assert_eq!(app.world().resource::<ClockControl>().accumulator_ns, 1);
        }
    }

    #[test]
    fn native_time_batches_preserve_authority_with_tick_stamped_manual_commands() {
        use ech_core::MicroHexCoord;
        use ech_sim::{CommandResult, GameCommand, UnitId};

        fn run(frame_delta: Duration, ticks_per_frame: u64, capture: bool) -> ech_sim::GameState {
            let (mut app, _) = native_time_test_app(frame_delta);
            if capture {
                app.insert_resource(crate::timing_capture::TimingCapture::for_test());
            }
            let unit_id = UnitId::new(1001);
            for tick in (0..18).step_by(ticks_per_frame as usize) {
                assert_eq!(
                    app.world()
                        .resource::<crate::simulation::SimulationResource>()
                        .clock()
                        .elapsed()
                        .value(),
                    tick
                );
                let command = match tick {
                    0 | 9 => Some(GameCommand::ReplaceMovementPlan {
                        unit_id,
                        destination: MicroHexCoord::new(1, 0),
                    }),
                    3 => Some(GameCommand::AppendMovementWaypoint {
                        unit_id,
                        destination: MicroHexCoord::new(-2, 0),
                    }),
                    6 => Some(GameCommand::ClearMovementPlan { unit_id }),
                    _ => None,
                };
                let issued = command.is_some();
                if let Some(command) = command {
                    app.world_mut()
                        .resource_mut::<crate::simulation::CommandQueue>()
                        .push(command);
                }
                app.update();
                if issued {
                    let outcome = &app
                        .world()
                        .resource::<crate::simulation::CommandOutcome>()
                        .result;
                    assert!(matches!(
                        outcome,
                        Some(
                            CommandResult::MovementPlanReplaced { .. }
                                | CommandResult::MovementWaypointAppended { .. }
                                | CommandResult::MovementPlanCleared { .. }
                        )
                    ));
                }
            }
            let state = app
                .world()
                .resource::<crate::simulation::SimulationResource>()
                .state();
            assert_eq!(state.clock().elapsed(), ech_sim::SimTick::new(18));
            assert_ne!(
                state.unit(unit_id).expect("test unit").position(),
                MicroHexCoord::new(-2, 0)
            );
            if capture {
                assert_eq!(
                    app.world()
                        .resource::<crate::timing_capture::TimingCapture>()
                        .captured_tick_count_for_test(),
                    18
                );
            }
            state.clone()
        }

        let batched = run(Duration::from_millis(250), 3, false);
        let single_ticks = run(Duration::from_nanos((NS_PER_SECOND / 12) as u64), 1, false);
        let captured_batches = run(Duration::from_millis(250), 3, true);
        let captured_single_ticks = run(Duration::from_nanos((NS_PER_SECOND / 12) as u64), 1, true);
        assert_eq!(batched, single_ticks);
        assert_eq!(batched, captured_batches);
        assert_eq!(single_ticks, captured_single_ticks);
    }
}
