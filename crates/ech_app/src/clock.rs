//! Presentation-side simulation clock: pause/speed controls, the fixed-step
//! accumulator that converts real frame time into whole authoritative ticks,
//! and the compact top-right clock interface.
//!
//! Authoritative simulation time lives in `ech_sim`. This module owns only
//! execution-control state (paused/running, selected speed, the real-time
//! accumulator) and presentation.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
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

const BUTTON_BACKGROUND: Color = Color::srgb(0.13, 0.15, 0.19);
const PANEL_BACKGROUND: Color = Color::srgba(0.04, 0.05, 0.07, 0.78);
const READOUT_COLOR: Color = Color::WHITE;
const STATUS_COLOR: Color = Color::srgb(0.86, 0.86, 0.88);
const PAUSED_COLOR: Color = Color::srgb(0.92, 0.34, 0.30);
const RUNNING_COLOR: Color = Color::srgb(0.36, 0.78, 0.42);
const SELECTED_SPEED_COLOR: Color = Color::srgb(1.0, 0.84, 0.20);
const DEFAULT_SPEED_COLOR: Color = Color::WHITE;

pub(crate) struct ClockPlugin;

impl Plugin for ClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClockControl>()
            .add_systems(Startup, setup_clock_ui)
            .add_systems(
                Update,
                (
                    handle_clock_keyboard,
                    handle_clock_click,
                    apply_queued_commands,
                    advance_simulation_clock,
                    update_clock_ui,
                )
                    .chain(),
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

/// Clickable clock control action resolved from a pointer position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ClockButtonAction {
    PauseToggle,
    SpeedDown,
    SpeedUp,
    SelectSpeed(SpeedLevel),
}

const BUTTON_LAYOUT: [(f32, f32, ClockButtonAction); 8] = [
    (12.0, 96.0, ClockButtonAction::PauseToggle),
    (116.0, 36.0, ClockButtonAction::SpeedDown),
    (158.0, 36.0, ClockButtonAction::SpeedUp),
    (210.0, 30.0, ClockButtonAction::SelectSpeed(SpeedLevel::One)),
    (244.0, 30.0, ClockButtonAction::SelectSpeed(SpeedLevel::Two)),
    (
        278.0,
        30.0,
        ClockButtonAction::SelectSpeed(SpeedLevel::Three),
    ),
    (
        312.0,
        30.0,
        ClockButtonAction::SelectSpeed(SpeedLevel::Four),
    ),
    (
        346.0,
        30.0,
        ClockButtonAction::SelectSpeed(SpeedLevel::Five),
    ),
];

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

/// Returns `true` when `cursor` is inside the clock panel region.
#[must_use]
pub(crate) fn cursor_over_clock_panel(cursor: Option<Vec2>, window_width: f32) -> bool {
    let Some(cursor) = cursor else {
        return false;
    };
    if !cursor.is_finite() || !window_width.is_finite() || window_width <= 0.0 {
        return false;
    }
    let left = window_width - CLOCK_PANEL_RIGHT - CLOCK_PANEL_WIDTH;
    let right = window_width - CLOCK_PANEL_RIGHT;
    let top = CLOCK_PANEL_TOP;
    let bottom = CLOCK_PANEL_TOP + CLOCK_PANEL_HEIGHT;
    cursor.x >= left && cursor.x <= right && cursor.y >= top && cursor.y <= bottom
}

/// Returns the clock control under `cursor`, if any.
#[must_use]
pub(crate) fn clock_button_at_cursor(
    cursor: Option<Vec2>,
    window_width: f32,
) -> Option<ClockButtonAction> {
    let cursor = cursor?;
    if !cursor.is_finite() || !window_width.is_finite() || window_width <= 0.0 {
        return None;
    }
    let panel_left = window_width - CLOCK_PANEL_RIGHT - CLOCK_PANEL_WIDTH;
    let row_top = CLOCK_PANEL_TOP + BUTTON_ROW_TOP;
    if cursor.y < row_top || cursor.y > row_top + BUTTON_HEIGHT {
        return None;
    }
    for (offset, width, action) in BUTTON_LAYOUT {
        let left = panel_left + offset;
        if cursor.x >= left && cursor.x <= left + width {
            return Some(action);
        }
    }
    None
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

fn setup_clock_ui(mut commands: Commands) {
    let default_control = ClockControl::default();
    let initial_date = clock_readout_text(&SimClock::provisional());
    let initial_status = clock_status_text(&default_control);
    let initial_pause_label = pause_button_label(&default_control);
    let initial_pause_color = pause_button_color(&default_control);

    commands
        .spawn((
            Name::new("Simulation clock"),
            ClockPanel,
            Node {
                position_type: PositionType::Absolute,
                top: px(CLOCK_PANEL_TOP),
                right: px(CLOCK_PANEL_RIGHT),
                width: px(CLOCK_PANEL_WIDTH),
                height: px(CLOCK_PANEL_HEIGHT),
                ..default()
            },
            BackgroundColor(PANEL_BACKGROUND),
        ))
        .with_children(|panel| {
            panel.spawn((
                Name::new("Clock date and time"),
                Text::new(initial_date),
                TextFont {
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(READOUT_COLOR),
                Node {
                    position_type: PositionType::Absolute,
                    top: px(8.0),
                    left: px(12.0),
                    ..default()
                },
                ClockReadout,
            ));
            panel.spawn((
                Name::new("Clock status"),
                Text::new(initial_status),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(STATUS_COLOR),
                Node {
                    position_type: PositionType::Absolute,
                    top: px(36.0),
                    left: px(12.0),
                    ..default()
                },
                ClockStatusReadout,
            ));

            spawn_clock_button(
                panel,
                initial_pause_label,
                initial_pause_color,
                12.0,
                96.0,
                ClockPauseButton,
            );
            spawn_clock_button(
                panel,
                "-",
                DEFAULT_SPEED_COLOR,
                116.0,
                36.0,
                ClockStaticButton,
            );
            spawn_clock_button(
                panel,
                "+",
                DEFAULT_SPEED_COLOR,
                158.0,
                36.0,
                ClockStaticButton,
            );
            spawn_clock_button(
                panel,
                "1",
                SELECTED_SPEED_COLOR,
                210.0,
                30.0,
                ClockSpeedButton(SpeedLevel::One),
            );
            spawn_clock_button(
                panel,
                "2",
                DEFAULT_SPEED_COLOR,
                244.0,
                30.0,
                ClockSpeedButton(SpeedLevel::Two),
            );
            spawn_clock_button(
                panel,
                "3",
                DEFAULT_SPEED_COLOR,
                278.0,
                30.0,
                ClockSpeedButton(SpeedLevel::Three),
            );
            spawn_clock_button(
                panel,
                "4",
                DEFAULT_SPEED_COLOR,
                312.0,
                30.0,
                ClockSpeedButton(SpeedLevel::Four),
            );
            spawn_clock_button(
                panel,
                "5",
                DEFAULT_SPEED_COLOR,
                346.0,
                30.0,
                ClockSpeedButton(SpeedLevel::Five),
            );
        });
}

fn spawn_clock_button<M: Component>(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    text_color: Color,
    left: f32,
    width: f32,
    marker: M,
) {
    parent
        .spawn((
            Name::new("Clock button"),
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(BUTTON_ROW_TOP),
                width: px(width),
                height: px(BUTTON_HEIGHT),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(BUTTON_BACKGROUND),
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

fn handle_clock_keyboard(keyboard: Res<ButtonInput<KeyCode>>, mut control: ResMut<ClockControl>) {
    if keyboard.just_pressed(KeyCode::Space) {
        control.toggle_pause();
    }
    if keyboard.just_pressed(KeyCode::Minus) {
        control.decrease_speed();
    }
    if keyboard.just_pressed(KeyCode::Equal) {
        control.increase_speed();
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

fn handle_clock_click(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut control: ResMut<ClockControl>,
) {
    if !mouse_buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    if let Some(action) = clock_button_at_cursor(window.cursor_position(), window.width()) {
        apply_clock_button(&mut control, action);
    }
}

/// Applies queued authoritative commands in deterministic insertion order
/// before the simulation clock advances. Commands are collected during
/// presentation (e.g. right-click input) and applied at this single boundary,
/// so the human interface and future AI share the same deterministic path.
fn apply_queued_commands(
    mut queue: ResMut<CommandQueue>,
    mut simulation: ResMut<SimulationResource>,
    mut outcome: ResMut<CommandOutcome>,
    mut invalidations: Option<ResMut<PresentationInvalidations>>,
) {
    if queue.is_empty() {
        return;
    }
    for command in queue.drain() {
        let result = simulation.apply_command(&command);
        match &result {
            ech_sim::CommandResult::MovementPlanReplaced { unit_id, .. }
            | ech_sim::CommandResult::MovementWaypointAppended { unit_id, .. }
            | ech_sim::CommandResult::MovementPlanCleared { unit_id, .. } => {
                if let Some(invalidations) = invalidations.as_deref_mut() {
                    invalidations.mark_unit(*unit_id);
                }
            }
            ech_sim::CommandResult::AttackOrder(result) => {
                if let Some(invalidations) = invalidations.as_deref_mut() {
                    invalidations.mark_units(&result.accepted_active);
                    invalidations.mark_units(&result.accepted_reserve);
                    invalidations.mark_units(&result.defenders);
                }
            }
            _ => {}
        }
        // Keep the latest result for the readout.
        outcome.result = Some(result);
    }
}

fn advance_simulation_clock(
    time: Res<Time>,
    mut control: ResMut<ClockControl>,
    mut simulation: ResMut<SimulationResource>,
    mut invalidations: Option<ResMut<PresentationInvalidations>>,
) {
    let delta_ns = time.delta().as_nanos();
    let (ticks, new_accumulator) = simulation_ticks_for_frame(&control, delta_ns);
    for _ in 0..ticks {
        let outcome = simulation.advance_one_tick();
        if let Some(invalidations) = invalidations.as_deref_mut() {
            invalidations.mark_units(outcome.changed_units());
        }
    }
    control.accumulator_ns = new_accumulator;
}

#[allow(clippy::type_complexity)]
fn update_clock_ui(
    simulation: Res<SimulationResource>,
    control: Res<ClockControl>,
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
    }

    let status_text = clock_status_text(&control);
    if let Ok(mut text) = clock_widgets.p1().single_mut()
        && text.as_str() != status_text
    {
        **text = status_text;
    }

    let pause_label = pause_button_label(&control);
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::math::DVec2;
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;
    use ech_sim::SimClock;

    use super::{
        ClockButtonAction, ClockControl, NS_PER_SECOND, SpeedLevel, apply_clock_button,
        clock_button_at_cursor, clock_readout_text, clock_status_text, cursor_over_clock_panel,
        pause_button_label, simulation_ticks_for_frame,
    };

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
    fn cursor_over_clock_panel_is_detected_across_the_panel_region() {
        let width = 1280.0_f32;
        // Panel occupies x in [888, 1268], y in [12, 132].
        assert!(cursor_over_clock_panel(
            Some(Vec2::new(1200.0, 50.0)),
            width
        ));
        assert!(cursor_over_clock_panel(Some(Vec2::new(888.0, 12.0)), width));
        assert!(cursor_over_clock_panel(
            Some(Vec2::new(1268.0, 132.0)),
            width
        ));
        assert!(!cursor_over_clock_panel(
            Some(Vec2::new(887.0, 50.0)),
            width
        ));
        assert!(!cursor_over_clock_panel(
            Some(Vec2::new(1200.0, 11.0)),
            width
        ));
        assert!(!cursor_over_clock_panel(
            Some(Vec2::new(100.0, 400.0)),
            width
        ));
        assert!(!cursor_over_clock_panel(None, width));
        assert!(!cursor_over_clock_panel(
            Some(Vec2::new(f32::NAN, 50.0)),
            width
        ));
    }

    #[test]
    fn clock_button_at_cursor_resolves_each_control() {
        let width = 1280.0_f32;
        let panel_left = width - super::CLOCK_PANEL_RIGHT - super::CLOCK_PANEL_WIDTH;
        let row_y = super::CLOCK_PANEL_TOP + super::BUTTON_ROW_TOP + super::BUTTON_HEIGHT / 2.0;

        let pause_x = panel_left + 12.0 + 48.0;
        assert_eq!(
            clock_button_at_cursor(Some(Vec2::new(pause_x, row_y)), width),
            Some(ClockButtonAction::PauseToggle)
        );
        let minus_x = panel_left + 116.0 + 18.0;
        assert_eq!(
            clock_button_at_cursor(Some(Vec2::new(minus_x, row_y)), width),
            Some(ClockButtonAction::SpeedDown)
        );
        let plus_x = panel_left + 158.0 + 18.0;
        assert_eq!(
            clock_button_at_cursor(Some(Vec2::new(plus_x, row_y)), width),
            Some(ClockButtonAction::SpeedUp)
        );
        for (level, offset) in [
            (SpeedLevel::One, 210.0_f32),
            (SpeedLevel::Two, 244.0),
            (SpeedLevel::Three, 278.0),
            (SpeedLevel::Four, 312.0),
            (SpeedLevel::Five, 346.0),
        ] {
            let x = panel_left + offset + 15.0;
            assert_eq!(
                clock_button_at_cursor(Some(Vec2::new(x, row_y)), width),
                Some(ClockButtonAction::SelectSpeed(level))
            );
        }

        // In the gap between speed buttons 1 (ends at 240) and 2 (starts at 244).
        let gap_x = panel_left + 242.0;
        assert_eq!(
            clock_button_at_cursor(Some(Vec2::new(gap_x, row_y)), width),
            None
        );
        // Off the button row.
        assert_eq!(
            clock_button_at_cursor(Some(Vec2::new(pause_x, 12.0)), width),
            None
        );
        assert_eq!(clock_button_at_cursor(None, width), None);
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
    fn clock_click_resolves_button_action() {
        let mut app = App::new();
        app.insert_resource(ClockControl::default());
        app.insert_resource(ButtonInput::<MouseButton>::default());
        let mut window = Window::default();
        window.resolution.set_scale_factor(1.0);
        window.resolution.set(1280.0, 720.0);
        let panel_left = 1280.0 - super::CLOCK_PANEL_RIGHT - super::CLOCK_PANEL_WIDTH;
        let row_y = super::CLOCK_PANEL_TOP + super::BUTTON_ROW_TOP + super::BUTTON_HEIGHT / 2.0;
        window.set_physical_cursor_position(Some(DVec2::new(
            (panel_left + 12.0 + 48.0) as f64,
            row_y as f64,
        )));
        let window_entity = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.add_systems(Update, super::handle_clock_click);

        // Click the pause button.
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(!app.world().resource::<ClockControl>().is_paused());

        // Move the cursor to speed 4 and click again with a fresh press.
        app.world_mut()
            .entity_mut(window_entity)
            .get_mut::<Window>()
            .unwrap()
            .set_physical_cursor_position(Some(DVec2::new(
                (panel_left + 312.0 + 15.0) as f64,
                row_y as f64,
            )));
        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.reset_all();
            mouse.press(MouseButton::Left);
        }
        app.update();
        assert_eq!(
            app.world().resource::<ClockControl>().speed(),
            SpeedLevel::Four
        );
    }
}
