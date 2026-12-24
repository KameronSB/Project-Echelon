use crate::session::SessionAppExt;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::{
    camera::ScalingMode,
    ecs::system::SystemParam,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    render::view::Tonemapping,
    window::PrimaryWindow,
};

use crate::terrain::MAX_SYNTHETIC_TERRAIN_HEIGHT;

const DEFAULT_VIEWPORT_HEIGHT: f32 = 44.0;
const TERRAIN_CLEARANCE: f32 = 0.5;
const DEFAULT_MIN_CAMERA_HEIGHT: f32 = MAX_SYNTHETIC_TERRAIN_HEIGHT + TERRAIN_CLEARANCE;
const SAFE_MIN_PITCH: f32 = 0.05;
const SAFE_MAX_PITCH: f32 = FRAC_PI_2 - 0.05;
const MIN_ORBIT_DISTANCE: f32 = 0.1;
const MAX_CAMERA_SPATIAL_MAGNITUDE: f32 = 100_000.0;
const MIN_ZOOM_SCALE: f32 = 0.01;

pub(crate) struct OperationalCameraPlugin;

/// A client-local camera request; never a unit movement or simulation command.
#[derive(Default, Resource)]
pub(crate) struct CameraFocusRequest(pub(crate) Option<Vec3>);

#[derive(SystemParam)]
struct CameraPointerBlockers<'w> {
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    shared: Option<Res<'w, crate::ui_theme::UiInputCapture>>,
    oob_panel: Option<Res<'w, crate::oob_panel::OobPanelState>>,
    stack_tray: Option<Res<'w, crate::selection::StackTrayState>>,
    combat: Option<Res<'w, crate::combat::CombatPointerCapture>>,
    command_cards: Option<Res<'w, crate::command_cards::CorpsCommandCardPointerCapture>>,
    toolbar: Option<Res<'w, crate::toolbar::ToolbarPointerCapture>>,
    toolbar_state: Option<Res<'w, crate::toolbar::ToolbarState>>,
    selection: Option<Res<'w, crate::selection::MapSelection>>,
    simulation: Option<Res<'w, crate::simulation::SimulationResource>>,
    combat_policy: Option<Res<'w, crate::combat::CombatVisibilityPolicy>>,
    combat_overlay: Option<Res<'w, crate::combat::CombatOverlaySettings>>,
    combat_panel: Option<Res<'w, crate::combat::CombatPanelState>>,
    map_tool: Option<Res<'w, crate::toolbar::ActiveMapTool>>,
}

impl CameraPointerBlockers<'_> {
    fn blocks(
        &self,
        cursor: Option<Vec2>,
        ui: crate::ui_theme::UiScaleContext,
        camera: &Camera,
        camera_transform: &GlobalTransform,
        wheel_only: bool,
    ) -> bool {
        let current_stack = self
            .selection
            .as_deref()
            .zip(self.simulation.as_deref())
            .is_some_and(|(selection, simulation)| {
                crate::selection::cursor_over_current_stack_tray(
                    cursor,
                    camera,
                    camera_transform,
                    ui,
                    selection,
                    simulation,
                )
            });
        let current_combat = self
            .combat_overlay
            .as_deref()
            .is_none_or(|overlay| overlay.enabled)
            && self
                .simulation
                .as_deref()
                .zip(self.combat_policy.as_deref())
                .zip(self.combat_panel.as_deref())
                .is_some_and(|((simulation, policy), panel)| {
                    crate::combat::cursor_over_current_combat_ui(
                        cursor,
                        ui,
                        camera,
                        camera_transform,
                        simulation,
                        *policy,
                        panel,
                        self.map_tool.as_deref().copied().unwrap_or_default(),
                    )
                });
        self.shared
            .as_deref()
            .is_some_and(|capture| if wheel_only {capture.blocks_wheel()} else {capture.blocks_map_pointer()})
            || current_stack
            || current_combat
            || self.hud.as_deref().map_or_else(
                || camera_pointer_blocked(
                    cursor,
                    ui,
                    self.oob_panel.as_deref(),
                    self.stack_tray.as_deref(),
                    self.combat.as_deref(),
                    self.command_cards.as_deref(),
                    self.toolbar.as_deref(),
                    self.toolbar_state.as_deref(),
                ),
                |hud| {
                    hud.contains_pointer(cursor, ui)
                        || self.stack_tray.as_deref().is_some_and(|tray| tray.blocks_map_pointer(cursor, ui))
                        || self.combat.as_deref().is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
                        || self.command_cards.as_deref().is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer)
                        || self.toolbar.as_deref().is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
                },
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn camera_pointer_blocked(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
    oob_panel: Option<&crate::oob_panel::OobPanelState>,
    stack_tray: Option<&crate::selection::StackTrayState>,
    combat: Option<&crate::combat::CombatPointerCapture>,
    command_cards: Option<&crate::command_cards::CorpsCommandCardPointerCapture>,
    toolbar: Option<&crate::toolbar::ToolbarPointerCapture>,
    toolbar_state: Option<&crate::toolbar::ToolbarState>,
) -> bool {
    oob_panel
        .is_some_and(|panel| crate::operational_ui::cursor_over_operational_ui(cursor, panel, ui))
        || stack_tray.is_some_and(|tray| tray.blocks_map_pointer(cursor, ui))
        || combat.is_some_and(crate::combat::CombatPointerCapture::blocks_map_pointer)
        || command_cards
            .is_some_and(crate::command_cards::CorpsCommandCardPointerCapture::blocks_map_pointer)
        || toolbar.is_some_and(crate::toolbar::ToolbarPointerCapture::blocks_map_pointer)
        || toolbar_state.is_some_and(|toolbar| {
            crate::toolbar::cursor_over_toolbar(cursor, ui, toolbar.context())
        })
}

impl Plugin for OperationalCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<OperationalCameraSettings>()
            .init_session_resource::<CameraFocusRequest>()
            .add_session_systems(Startup, spawn_operational_camera)
            .add_session_systems(
                Update,
                (update_operational_camera, update_camera_pitch_readout)
                    .chain()
                    .after(crate::clock::AuthoritativeTick)
                    .after(crate::clock::GameplayCommandCollection::Toolbar),
            )
            .add_session_systems(
                PostUpdate,
                apply_camera_focus
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// Presentation-only settings for an orthographic operational-map camera.
///
/// Applications can insert a customized value before adding
/// [`OperationalCameraPlugin`]. The controller sanitizes ranges before use so
/// malformed settings cannot place the camera below the terrain clearance or
/// produce a non-positive orthographic scale.
#[derive(Clone, Debug, Resource)]
pub(crate) struct OperationalCameraSettings {
    pub(crate) viewport_height: f32,
    pub(crate) initial_target: Vec3,
    pub(crate) initial_yaw: f32,
    pub(crate) orbit_distance: f32,
    pub(crate) minimum_camera_height: f32,
    pub(crate) minimum_pitch: f32,
    pub(crate) maximum_pitch: f32,
    pub(crate) default_zoom_scale: f32,
    pub(crate) minimum_zoom_scale: f32,
    pub(crate) maximum_zoom_scale: f32,
    pub(crate) keyboard_pan_speed: f32,
    pub(crate) keyboard_pan_response: f32,
    pub(crate) keyboard_rotation_speed: f32,
    pub(crate) keyboard_rotation_response: f32,
    pub(crate) keyboard_pitch_speed: f32,
    pub(crate) mouse_drag_sensitivity: f32,
    pub(crate) mouse_wheel_line_sensitivity: f32,
    pub(crate) mouse_wheel_pixel_sensitivity: f32,
}

impl Default for OperationalCameraSettings {
    fn default() -> Self {
        Self {
            viewport_height: DEFAULT_VIEWPORT_HEIGHT,
            initial_target: Vec3::new(0.0, 0.8, 0.0),
            initial_yaw: 39.0_f32.to_radians(),
            orbit_distance: 52.0,
            minimum_camera_height: DEFAULT_MIN_CAMERA_HEIGHT,
            minimum_pitch: 25.0_f32.to_radians(),
            maximum_pitch: 75.0_f32.to_radians(),
            default_zoom_scale: 1.0,
            minimum_zoom_scale: 0.16,
            maximum_zoom_scale: 2.5,
            keyboard_pan_speed: 14.0,
            keyboard_pan_response: 12.0,
            keyboard_rotation_speed: 1.2,
            keyboard_rotation_response: 14.0,
            keyboard_pitch_speed: 0.9,
            mouse_drag_sensitivity: 0.04,
            mouse_wheel_line_sensitivity: 0.12,
            mouse_wheel_pixel_sensitivity: 0.002,
        }
    }
}

impl OperationalCameraSettings {
    fn viewport_height(&self) -> f32 {
        positive_finite_or(self.viewport_height, DEFAULT_VIEWPORT_HEIGHT)
            .min(MAX_CAMERA_SPATIAL_MAGNITUDE)
    }

    fn effective_camera_floor(&self) -> f32 {
        finite_or(self.minimum_camera_height, DEFAULT_MIN_CAMERA_HEIGHT)
            .clamp(DEFAULT_MIN_CAMERA_HEIGHT, MAX_CAMERA_SPATIAL_MAGNITUDE)
    }

    fn orbit_distance(&self) -> f32 {
        positive_finite_or(self.orbit_distance, MIN_ORBIT_DISTANCE)
            .clamp(MIN_ORBIT_DISTANCE, MAX_CAMERA_SPATIAL_MAGNITUDE)
    }

    fn sanitize_target(&self, target: Vec3) -> Vec3 {
        let fallback = Vec3::new(0.0, 0.8, 0.0);
        if !target.is_finite() {
            return fallback;
        }

        target.clamp(
            Vec3::splat(-MAX_CAMERA_SPATIAL_MAGNITUDE),
            Vec3::splat(MAX_CAMERA_SPATIAL_MAGNITUDE),
        )
    }

    fn pitch_bounds(&self) -> (f32, f32) {
        let first =
            finite_or(self.minimum_pitch, SAFE_MIN_PITCH).clamp(SAFE_MIN_PITCH, SAFE_MAX_PITCH);
        let second =
            finite_or(self.maximum_pitch, SAFE_MAX_PITCH).clamp(SAFE_MIN_PITCH, SAFE_MAX_PITCH);
        ordered_pair(first, second)
    }

    fn clamp_pitch(&self, pitch: f32) -> f32 {
        let (minimum, maximum) = self.pitch_bounds();
        let fallback = maximum;
        finite_or(pitch, fallback).clamp(minimum, maximum)
    }

    fn zoom_bounds(&self) -> (f32, f32) {
        let first = positive_finite_or(self.minimum_zoom_scale, MIN_ZOOM_SCALE).max(MIN_ZOOM_SCALE);
        let second = positive_finite_or(self.maximum_zoom_scale, first).max(MIN_ZOOM_SCALE);
        ordered_pair(first, second)
    }

    fn clamp_zoom(&self, scale: f32) -> f32 {
        let (minimum, maximum) = self.zoom_bounds();
        let fallback = finite_or(self.default_zoom_scale, 1.0).clamp(minimum, maximum);
        finite_or(scale, fallback).clamp(minimum, maximum)
    }

    fn initial_state(&self) -> OperationalCamera {
        OperationalCamera {
            target: self.sanitize_target(self.initial_target),
            yaw: normalized_yaw(finite_or(self.initial_yaw, 0.0)),
            pitch: self.pitch_bounds().1,
            local_pan_velocity: Vec2::ZERO,
            yaw_velocity: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Component)]
pub(crate) struct OperationalCamera {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    local_pan_velocity: Vec2,
    yaw_velocity: f32,
}

impl OperationalCamera {
    pub(crate) fn target_xz(&self) -> Vec2 {
        self.target.xz()
    }

    pub(crate) fn diagnostic_pitch_degrees(&self) -> i32 {
        camera_pitch_degrees(self.pitch)
    }
}

#[derive(Component)]
struct CameraPitchReadout {
    displayed_degrees: i32,
}

fn spawn_operational_camera(mut commands: Commands, settings: Res<OperationalCameraSettings>) {
    let controller = settings.initial_state();
    let transform = camera_transform(controller, &settings);
    let displayed_degrees = camera_pitch_degrees(controller.pitch);

    commands.spawn((
        Name::new("Operational map camera"),
        Camera3d::default(),
        IsDefaultUiCamera,
        // Bevy 0.20's Linear retains the previous None grading/dither/clamp path.
        Tonemapping::Linear,
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: settings.viewport_height(),
            },
            scale: settings.clamp_zoom(settings.default_zoom_scale),
            ..OrthographicProjection::default_3d()
        }),
        transform,
        controller,
    ));

    commands.spawn((
        Name::new("Operational camera pitch readout"),
        Text::new(camera_pitch_readout(controller.pitch)),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(96),
            left: px(404),
            ..default()
        },
        crate::operational_ui::DevelopmentReadout,
        Visibility::Hidden,
        CameraPitchReadout { displayed_degrees },
    ));
}

/// Zoom, window size and dock changes can all accompany a single Locate.
/// Use the refreshed projection before propagating this frame's camera pose.
fn apply_camera_focus(
    mut focus: ResMut<CameraFocusRequest>,
    settings: Res<OperationalCameraSettings>,
    hud: Option<Res<crate::hud::HudLayout>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    mut cameras: Query<(&Camera, &mut OperationalCamera, &mut Transform), With<Camera3d>>,
) {
    let Some(anchor) = focus.0 else { return };
    let Ok((camera, mut controller, mut transform)) = cameras.single_mut() else {
        return;
    };
    // A minimised window can briefly have no projectable viewport.
    if camera
        .logical_viewport_rect()
        .is_none_or(|view| view.is_empty())
    {
        return;
    }
    let target = hud
        .as_deref()
        .and_then(|hud| {
            crate::playable_encounter::frame_anchor(
                camera,
                &GlobalTransform::from(*transform),
                hud,
                ui_scale.as_deref().map_or(1., |scale| scale.0),
                anchor,
            )
        })
        .unwrap_or(anchor);
    controller.target = settings.sanitize_target(target);
    controller.local_pan_velocity = Vec2::ZERO;
    *transform = camera_transform(*controller, &settings);
    focus.0 = None;
}

#[allow(clippy::too_many_arguments)]
fn update_operational_camera(
    mut focus: Option<ResMut<CameraFocusRequest>>,
    settings: Res<OperationalCameraSettings>,
    time: Res<Time>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    blockers: CameraPointerBlockers,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    mut cameras: Query<
        (
            &Camera,
            &mut OperationalCamera,
            &mut Transform,
            &mut Projection,
        ),
        With<Camera3d>,
    >,
) {
    let Ok((camera, mut controller, mut transform, mut projection)) = cameras.single_mut() else {
        return;
    };
    let Projection::Orthographic(orthographic) = &mut *projection else {
        return;
    };

    let keyboard_enabled = !blockers
        .shared
        .as_deref()
        .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused);
    if keyboard_enabled && keyboard.just_pressed(KeyCode::Home) {
        if let Some(request) = focus.as_deref_mut() {
            request.0 = None;
        }
        *controller = settings.initial_state();
        orthographic.scale = settings.clamp_zoom(settings.default_zoom_scale);
    } else {
        controller.pitch = settings.clamp_pitch(controller.pitch);
        controller.yaw = normalized_yaw(finite_or(controller.yaw, settings.initial_state().yaw));
        controller.target = settings.sanitize_target(controller.target);
        if !controller.local_pan_velocity.is_finite() {
            controller.local_pan_velocity = Vec2::ZERO;
        }
        controller.yaw_velocity = finite_or(controller.yaw_velocity, 0.0);

        let delta_seconds = time.delta_secs();

        let rotation_input = if keyboard_enabled {
            key_axis(
                keyboard.pressed(KeyCode::KeyE),
                keyboard.pressed(KeyCode::KeyQ),
            )
        } else {
            0.0
        };
        let yaw_before_rotation = controller.yaw;
        let (yaw, yaw_velocity, yaw_delta) = keyboard_rotation_step(
            controller.yaw,
            controller.yaw_velocity,
            rotation_input,
            settings.keyboard_rotation_speed,
            settings.keyboard_rotation_response,
            delta_seconds,
        );
        controller.yaw = yaw;
        controller.yaw_velocity = yaw_velocity;

        controller.pitch = keyboard_pitch_step(
            controller.pitch,
            if keyboard_enabled {
                keyboard_pitch_input(&keyboard)
            } else {
                0.0
            },
            settings.keyboard_pitch_speed,
            delta_seconds,
            &settings,
        );

        let pan_input = if keyboard_enabled {
            Vec2::new(
                key_axis(
                    keyboard.pressed(KeyCode::KeyD),
                    keyboard.pressed(KeyCode::KeyA),
                ),
                key_axis(
                    keyboard.pressed(KeyCode::KeyW),
                    keyboard.pressed(KeyCode::KeyS),
                ),
            )
        } else {
            Vec2::ZERO
        };
        let movement_yaw = normalized_yaw(yaw_before_rotation + yaw_delta * 0.5);
        let (pan_velocity, keyboard_delta) = keyboard_pan_step(
            movement_yaw,
            controller.local_pan_velocity,
            pan_input,
            settings.keyboard_pan_speed,
            orthographic.scale,
            settings.keyboard_pan_response,
            delta_seconds,
        );
        controller.local_pan_velocity = pan_velocity;
        controller.target += keyboard_delta;

        let pointer_input_active =
            mouse_buttons.pressed(MouseButton::Middle) || mouse_scroll.delta.y != 0.0;
        let cursor_over_ui = pointer_input_active
            && windows.single().ok().is_some_and(|window| {
                blockers.blocks(
                    window.cursor_position(),
                    crate::ui_theme::UiScaleContext::from_window(
                        window,
                        ui_scale.as_deref().map_or(1.0, |scale| scale.0),
                    ),
                    camera,
                    &GlobalTransform::from(*transform),
                    !mouse_buttons.pressed(MouseButton::Middle),
                )
            });

        if mouse_buttons.pressed(MouseButton::Middle) && !cursor_over_ui {
            let drag_delta = mouse_drag_pan_delta(
                controller.yaw,
                mouse_motion.delta,
                settings.mouse_drag_sensitivity,
                orthographic.scale,
            );
            controller.target += drag_delta;
        }
        controller.target = settings.sanitize_target(controller.target);

        orthographic.scale = zoomed_scale(
            orthographic.scale,
            if cursor_over_ui {
                0.0
            } else {
                mouse_scroll.delta.y
            },
            mouse_scroll.unit,
            &settings,
        );
    }

    controller.pitch = settings.clamp_pitch(controller.pitch);
    orthographic.scale = settings.clamp_zoom(orthographic.scale);
    *transform = camera_transform(*controller, &settings);
}

fn update_camera_pitch_readout(
    cameras: Query<&OperationalCamera, With<Camera3d>>,
    mut readouts: Query<(&mut Text, &mut CameraPitchReadout)>,
) {
    let Ok(controller) = cameras.single() else {
        return;
    };
    let Ok((mut text, mut readout)) = readouts.single_mut() else {
        return;
    };

    let displayed_degrees = camera_pitch_degrees(controller.pitch);
    if readout.displayed_degrees == displayed_degrees {
        return;
    }

    readout.displayed_degrees = displayed_degrees;
    **text = camera_pitch_readout(controller.pitch);
}

fn camera_basis(yaw: f32) -> (Vec3, Vec3) {
    let outward = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let forward = -outward;
    let right = Vec3::new(outward.z, 0.0, -outward.x);
    (forward, right)
}

fn keyboard_pan_step(
    yaw: f32,
    current_velocity: Vec2,
    input: Vec2,
    speed: f32,
    zoom_scale: f32,
    response: f32,
    delta_seconds: f32,
) -> (Vec2, Vec3) {
    let (forward, right) = camera_basis(yaw);
    let direction = input.normalize_or_zero();
    let desired_speed = finite_or(
        non_negative_finite_or(speed, 0.0) * positive_finite_or(zoom_scale, 1.0),
        0.0,
    );
    let desired_velocity = direction * desired_speed;
    let current_velocity = if current_velocity.is_finite() {
        current_velocity
    } else {
        Vec2::ZERO
    };
    let (velocity, local_displacement) =
        integrate_smoothed_vec2(current_velocity, desired_velocity, response, delta_seconds);
    let world_displacement = right * local_displacement.x + forward * local_displacement.y;
    (velocity, world_displacement)
}

fn integrate_smoothed_vec2(
    current: Vec2,
    desired: Vec2,
    response: f32,
    delta_seconds: f32,
) -> (Vec2, Vec2) {
    let delta_seconds = non_negative_finite_or(delta_seconds, 0.0);
    let response = non_negative_finite_or(response, 0.0);
    if delta_seconds == 0.0 {
        return (current, Vec2::ZERO);
    }
    if response <= f32::EPSILON {
        return (desired, desired * delta_seconds);
    }

    let decay = (-response * delta_seconds).exp();
    let difference = current - desired;
    let velocity = desired + difference * decay;
    let displacement = desired * delta_seconds + difference * ((1.0 - decay) / response);
    (velocity, displacement)
}

fn mouse_drag_pan_delta(yaw: f32, motion: Vec2, sensitivity: f32, zoom_scale: f32) -> Vec3 {
    let (forward, right) = camera_basis(yaw);
    let sensitivity = non_negative_finite_or(sensitivity, 0.0);
    let zoom_scale = positive_finite_or(zoom_scale, 1.0);
    (right * -motion.x + forward * motion.y) * sensitivity * zoom_scale
}

fn zoomed_scale(
    current: f32,
    scroll_y: f32,
    unit: MouseScrollUnit,
    settings: &OperationalCameraSettings,
) -> f32 {
    let sensitivity = match unit {
        MouseScrollUnit::Line => settings.mouse_wheel_line_sensitivity,
        MouseScrollUnit::Pixel => settings.mouse_wheel_pixel_sensitivity,
    };
    let sensitivity = non_negative_finite_or(sensitivity, 0.0);
    let scroll_y = finite_or(scroll_y, 0.0);
    let exponent = (-scroll_y * sensitivity).clamp(-50.0, 50.0);
    settings.clamp_zoom(settings.clamp_zoom(current) * exponent.exp())
}

fn camera_transform(
    controller: OperationalCamera,
    settings: &OperationalCameraSettings,
) -> Transform {
    let transform = bounded_camera_transform(controller, settings);
    if transform.translation.is_finite()
        && transform.rotation.is_finite()
        && transform.scale.is_finite()
    {
        return transform;
    }

    let fallback_settings = OperationalCameraSettings::default();
    bounded_camera_transform(fallback_settings.initial_state(), &fallback_settings)
}

fn bounded_camera_transform(
    controller: OperationalCamera,
    settings: &OperationalCameraSettings,
) -> Transform {
    let controller = OperationalCamera {
        target: settings.sanitize_target(controller.target),
        yaw: normalized_yaw(finite_or(controller.yaw, settings.initial_state().yaw)),
        pitch: settings.clamp_pitch(controller.pitch),
        ..controller
    };
    let floor = settings.effective_camera_floor();
    let configured_distance = settings.orbit_distance();
    let distance_needed_for_floor =
        ((floor - controller.target.y) / controller.pitch.sin()).max(0.0);
    let distance = configured_distance.max(distance_needed_for_floor);
    let horizontal_distance = distance * controller.pitch.cos();
    let mut position = controller.target
        + Vec3::new(
            controller.yaw.sin() * horizontal_distance,
            controller.pitch.sin() * distance,
            controller.yaw.cos() * horizontal_distance,
        );
    position.y = position.y.max(floor);

    Transform::from_translation(position).looking_at(controller.target, Vec3::Y)
}

fn key_axis(positive: bool, negative: bool) -> f32 {
    let positive = if positive { 1.0 } else { 0.0 };
    let negative = if negative { 1.0 } else { 0.0 };
    positive - negative
}

fn keyboard_pitch_input(keyboard: &ButtonInput<KeyCode>) -> f32 {
    key_axis(
        keyboard.pressed(KeyCode::KeyR),
        keyboard.pressed(KeyCode::KeyF),
    )
}

fn keyboard_rotation_step(
    yaw: f32,
    current_velocity: f32,
    input: f32,
    speed: f32,
    response: f32,
    delta_seconds: f32,
) -> (f32, f32, f32) {
    let desired_velocity = finite_or(
        finite_or(input, 0.0) * non_negative_finite_or(speed, 0.0),
        0.0,
    );
    let (velocity, yaw_delta) = integrate_smoothed_f32(
        finite_or(current_velocity, 0.0),
        desired_velocity,
        response,
        delta_seconds,
    );
    (normalized_yaw(yaw + yaw_delta), velocity, yaw_delta)
}

fn keyboard_pitch_step(
    pitch: f32,
    input: f32,
    speed: f32,
    delta_seconds: f32,
    settings: &OperationalCameraSettings,
) -> f32 {
    let pitch_delta = finite_or(
        finite_or(input, 0.0)
            * non_negative_finite_or(speed, 0.0)
            * non_negative_finite_or(delta_seconds, 0.0),
        0.0,
    );
    settings.clamp_pitch(settings.clamp_pitch(pitch) + pitch_delta)
}

fn camera_pitch_readout(pitch: f32) -> String {
    format!("Camera pitch: {} deg (R/F)", camera_pitch_degrees(pitch))
}

fn camera_pitch_degrees(pitch: f32) -> i32 {
    finite_or(pitch, 0.0).to_degrees().round() as i32
}

fn integrate_smoothed_f32(
    current: f32,
    desired: f32,
    response: f32,
    delta_seconds: f32,
) -> (f32, f32) {
    let delta_seconds = non_negative_finite_or(delta_seconds, 0.0);
    let response = non_negative_finite_or(response, 0.0);
    if delta_seconds == 0.0 {
        return (current, 0.0);
    }
    if response <= f32::EPSILON {
        return (desired, desired * delta_seconds);
    }

    let decay = (-response * delta_seconds).exp();
    let difference = current - desired;
    let velocity = desired + difference * decay;
    let displacement = desired * delta_seconds + difference * ((1.0 - decay) / response);
    (velocity, displacement)
}

fn normalized_yaw(yaw: f32) -> f32 {
    yaw.rem_euclid(TAU)
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn positive_finite_or(value: f32, fallback: f32) -> f32 {
    let value = finite_or(value, fallback);
    if value > 0.0 { value } else { fallback }
}

fn non_negative_finite_or(value: f32, fallback: f32) -> f32 {
    let value = finite_or(value, fallback);
    if value >= 0.0 { value } else { fallback }
}

fn ordered_pair(first: f32, second: f32) -> (f32, f32) {
    if first <= second {
        (first, second)
    } else {
        (second, first)
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};
    use std::time::Duration;

    use bevy::{
        input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
        prelude::*,
    };

    use super::{
        CameraPitchReadout, OperationalCamera, OperationalCameraSettings, camera_basis,
        camera_pitch_degrees, camera_pitch_readout, camera_pointer_blocked, camera_transform,
        keyboard_pan_step, keyboard_pitch_input, keyboard_pitch_step, keyboard_rotation_step,
        mouse_drag_pan_delta, update_camera_pitch_readout, update_operational_camera, zoomed_scale,
    };

    const EPSILON: f32 = 0.000_01;

    #[test]
    fn locate_survives_missing_viewport_and_uses_the_refreshed_zoom_and_dock() {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};
        let mut app = App::new();
        let settings = OperationalCameraSettings::default();
        let controller = settings.initial_state();
        let anchor = Vec3::new(-4., 0.4, 2.);
        app.insert_resource(super::CameraFocusRequest(Some(anchor)))
            .insert_resource(settings.clone())
            .init_resource::<crate::hud::HudLayout>()
            .init_resource::<bevy::ui::UiScale>()
            .add_plugins(TransformPlugin)
            .add_systems(
                PostUpdate,
                super::apply_camera_focus.before(TransformSystems::Propagate),
            );
        let mut window = Window::default();
        window.resolution.set(1280., 720.);
        app.world_mut().spawn((window, bevy::window::PrimaryWindow));
        let entity = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                controller,
                camera_transform(controller, &settings),
            ))
            .id();
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        assert_eq!(
            app.world().resource::<super::CameraFocusRequest>().0,
            Some(anchor)
        );

        for scale in [4., 0.9] {
            let mut projection = OrthographicProjection {
                scale,
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: 44.,
                },
                ..OrthographicProjection::default_3d()
            };
            projection.update(1280., 720.);
            app.world_mut().get_mut::<Camera>(entity).unwrap().computed = ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1280, 720),
                    scale_factor: 1.,
                }),
                ..default()
            };
            app.world_mut()
                .resource_mut::<super::CameraFocusRequest>()
                .0 = Some(anchor);
            app.update();
            assert!(
                app.world()
                    .resource::<super::CameraFocusRequest>()
                    .0
                    .is_none()
            );
            crate::playable_encounter::assert_anchor_centred_for_probe(app.world_mut(), anchor);
        }
    }

    #[test]
    fn geographic_registration_keeps_handedness_under_camera_rotation_and_pan() {
        let imported_world = |row, col| {
            let center = crate::map_layout::micro_hex_center_xz(
                ech_core::imported_map::local_coordinate(row, col, 1939, 2604),
            );
            Vec3::new(center.x, 0.0, center.y)
        };
        let origin = imported_world(1939, 2604);
        let east = imported_world(1939, 2605) - origin;
        // Two rows preserve the odd-r parity and isolate true projected north.
        let north = imported_world(1941, 2604) - origin;
        for yaw in [-FRAC_PI_2, 0.0, FRAC_PI_2, PI, 0.39] {
            for pitch in [25.0_f32.to_radians(), 75.0_f32.to_radians()] {
                for target in [Vec3::ZERO, Vec3::new(17.0, 0.8, -31.0)] {
                    let settings = OperationalCameraSettings::default();
                    let controller = OperationalCamera {
                        yaw,
                        pitch,
                        target,
                        ..settings.initial_state()
                    };
                    let camera = camera_transform(controller, &settings);
                    let east_view = camera.rotation.inverse() * east;
                    let north_view = camera.rotation.inverse() * north;
                    let determinant = east_view.x * north_view.y - east_view.y * north_view.x;
                    assert!(
                        determinant > 0.0,
                        "camera yaw={yaw}, pitch={pitch} reflects E/N"
                    );
                    if yaw == -FRAC_PI_2 {
                        assert!(
                            east_view.x > 0.0,
                            "east goes right in the ordinary Italy view"
                        );
                        assert!(
                            north_view.y > 0.0,
                            "north goes up in the ordinary Italy view"
                        );
                    }
                }
            }
        }
    }

    fn assert_vec3_close(actual: Vec3, expected: Vec3) {
        assert!(
            actual.distance(expected) <= EPSILON,
            "expected {expected:?}, got {actual:?}"
        );
    }

    fn assert_camera_presentation_consistent(
        app: &App,
        camera: Entity,
        readout: Entity,
        settings: &OperationalCameraSettings,
    ) -> OperationalCamera {
        let camera_entity = app.world().entity(camera);
        let controller = *camera_entity.get::<OperationalCamera>().unwrap();
        let transform = camera_entity.get::<Transform>().unwrap();
        let expected_transform = camera_transform(controller, settings);

        assert_vec3_close(transform.translation, expected_transform.translation);
        assert_vec3_close(transform.scale, expected_transform.scale);
        let rotation_alignment = transform.rotation.dot(expected_transform.rotation).abs();
        assert!((1.0 - rotation_alignment).abs() <= EPSILON);

        let readout_entity = app.world().entity(readout);
        let text = readout_entity.get::<Text>().unwrap();
        let pitch_readout = readout_entity.get::<CameraPitchReadout>().unwrap();
        assert_eq!(
            pitch_readout.displayed_degrees,
            camera_pitch_degrees(controller.pitch)
        );
        assert_eq!(text.as_str(), camera_pitch_readout(controller.pitch));

        controller
    }

    fn combined_input_trajectory(frame_rate: u32) -> (Vec3, f32, Vec2, f32) {
        let settings = OperationalCameraSettings::default();
        let delta_seconds = 1.0 / frame_rate as f32;
        let mut target = Vec3::ZERO;
        let mut yaw = 0.73;
        let mut pan_velocity = Vec2::ZERO;
        let mut yaw_velocity = 0.0;

        for _ in 0..frame_rate * 3 {
            let yaw_before_rotation = yaw;
            let (next_yaw, next_yaw_velocity, yaw_delta) = keyboard_rotation_step(
                yaw,
                yaw_velocity,
                1.0,
                settings.keyboard_rotation_speed,
                settings.keyboard_rotation_response,
                delta_seconds,
            );
            yaw = next_yaw;
            yaw_velocity = next_yaw_velocity;

            let movement_yaw = super::normalized_yaw(yaw_before_rotation + yaw_delta * 0.5);
            let (next_pan_velocity, displacement) = keyboard_pan_step(
                movement_yaw,
                pan_velocity,
                Vec2::new(0.65, 1.0),
                settings.keyboard_pan_speed,
                1.0,
                settings.keyboard_pan_response,
                delta_seconds,
            );
            pan_velocity = next_pan_velocity;
            target += displacement;
        }

        (target, yaw, pan_velocity, yaw_velocity)
    }

    #[test]
    fn camera_relative_basis_stays_horizontal_and_does_not_invert() {
        let cases = [
            (0.0, Vec3::NEG_Z, Vec3::X),
            (FRAC_PI_2, Vec3::NEG_X, Vec3::NEG_Z),
            (PI, Vec3::Z, Vec3::NEG_X),
        ];

        for (yaw, expected_forward, expected_right) in cases {
            let (forward, right) = camera_basis(yaw);
            assert_vec3_close(forward, expected_forward);
            assert_vec3_close(right, expected_right);
            assert!((forward.length() - 1.0).abs() <= EPSILON);
            assert!((right.length() - 1.0).abs() <= EPSILON);
            assert!(forward.dot(right).abs() <= EPSILON);
        }
    }

    #[test]
    fn keyboard_pan_is_frame_rate_independent() {
        let input = Vec2::new(1.0, 1.0);
        let (one_frame_velocity, one_frame_displacement) =
            keyboard_pan_step(0.73, Vec2::ZERO, input, 14.0, 1.4, 12.0, 1.0);
        let mut quarter_velocity = Vec2::ZERO;
        let mut quarter_displacement = Vec3::ZERO;
        for _ in 0..4 {
            let (velocity, displacement) =
                keyboard_pan_step(0.73, quarter_velocity, input, 14.0, 1.4, 12.0, 0.25);
            quarter_velocity = velocity;
            quarter_displacement += displacement;
        }

        assert!(one_frame_velocity.distance(quarter_velocity) <= EPSILON);
        assert_vec3_close(one_frame_displacement, quarter_displacement);
    }

    #[test]
    fn keyboard_rotation_is_frame_rate_independent() {
        let (one_frame_yaw, one_frame_velocity, _) =
            keyboard_rotation_step(0.73, 0.0, 1.0, 1.2, 14.0, 1.0);
        let mut quarter_yaw = 0.73;
        let mut quarter_velocity = 0.0;
        for _ in 0..4 {
            let (yaw, velocity, _) =
                keyboard_rotation_step(quarter_yaw, quarter_velocity, 1.0, 1.2, 14.0, 0.25);
            quarter_yaw = yaw;
            quarter_velocity = velocity;
        }

        assert!((one_frame_yaw - quarter_yaw).abs() <= EPSILON);
        assert!((one_frame_velocity - quarter_velocity).abs() <= EPSILON);
    }

    #[test]
    fn keyboard_pitch_is_directional_and_frame_rate_independent() {
        let settings = OperationalCameraSettings::default();
        let start_pitch = 40.0_f32.to_radians();
        let steeper_pitch = keyboard_pitch_step(
            start_pitch,
            1.0,
            settings.keyboard_pitch_speed,
            1.0 / 60.0,
            &settings,
        );
        let shallower_pitch = keyboard_pitch_step(
            start_pitch,
            -1.0,
            settings.keyboard_pitch_speed,
            1.0 / 60.0,
            &settings,
        );
        assert!(steeper_pitch > start_pitch);
        assert!(shallower_pitch < start_pitch);
        assert!(
            (steeper_pitch - start_pitch - settings.keyboard_pitch_speed / 60.0).abs() <= EPSILON
        );

        let one_step_pitch = keyboard_pitch_step(
            start_pitch,
            1.0,
            settings.keyboard_pitch_speed,
            0.25,
            &settings,
        );
        let mut subdivided_pitch = start_pitch;
        for _ in 0..15 {
            subdivided_pitch = keyboard_pitch_step(
                subdivided_pitch,
                1.0,
                settings.keyboard_pitch_speed,
                1.0 / 60.0,
                &settings,
            );
        }

        assert!((one_step_pitch - subdivided_pitch).abs() <= EPSILON);
    }

    #[test]
    fn r_and_f_map_to_opposite_pitch_directions() {
        let mut keyboard = ButtonInput::<KeyCode>::default();

        keyboard.press(KeyCode::KeyR);
        assert_eq!(keyboard_pitch_input(&keyboard), 1.0);

        keyboard.release(KeyCode::KeyR);
        keyboard.press(KeyCode::KeyF);
        assert_eq!(keyboard_pitch_input(&keyboard), -1.0);

        keyboard.press(KeyCode::KeyR);
        assert_eq!(keyboard_pitch_input(&keyboard), 0.0);
    }

    #[test]
    fn keyboard_pitch_stops_at_configured_bounds() {
        let settings = OperationalCameraSettings::default();
        let (minimum_pitch, maximum_pitch) = settings.pitch_bounds();

        let minimum_result = keyboard_pitch_step(
            minimum_pitch,
            -1.0,
            settings.keyboard_pitch_speed,
            1.0,
            &settings,
        );
        let maximum_result = keyboard_pitch_step(
            maximum_pitch,
            1.0,
            settings.keyboard_pitch_speed,
            1.0,
            &settings,
        );

        assert_eq!(minimum_result, minimum_pitch);
        assert_eq!(maximum_result, maximum_pitch);

        let away_from_minimum = keyboard_pitch_step(
            minimum_result,
            1.0,
            settings.keyboard_pitch_speed,
            1.0 / 60.0,
            &settings,
        );
        let away_from_maximum = keyboard_pitch_step(
            maximum_result,
            -1.0,
            settings.keyboard_pitch_speed,
            1.0 / 60.0,
            &settings,
        );
        assert!(away_from_minimum > minimum_pitch);
        assert!(away_from_maximum < maximum_pitch);
    }

    #[test]
    fn keyboard_pitch_rejects_non_finite_input() {
        let settings = OperationalCameraSettings::default();
        let initial_pitch = settings.initial_state().pitch;
        let pitch = keyboard_pitch_step(initial_pitch, -1.0, f32::MAX, f32::MAX, &settings);

        assert!(pitch.is_finite());
        assert_eq!(pitch, settings.clamp_pitch(initial_pitch));
    }

    #[test]
    fn pitch_readout_reports_degrees_and_controls() {
        assert_eq!(
            camera_pitch_readout(40.0_f32.to_radians()),
            "Camera pitch: 40 deg (R/F)"
        );
    }

    #[test]
    fn camera_system_wires_pitch_keys_readout_and_reset() {
        let settings = OperationalCameraSettings::default();
        let initial = settings.initial_state();
        let mut time: Time = Time::default();
        time.advance_by(Duration::from_secs_f32(1.0 / 60.0));

        let mut app = App::new();
        app.insert_resource(settings.clone());
        app.insert_resource(time);
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(AccumulatedMouseMotion::default());
        app.insert_resource(AccumulatedMouseScroll::default());

        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Projection::from(OrthographicProjection::default_3d()),
                camera_transform(initial, &settings),
                initial,
            ))
            .id();
        let readout = app
            .world_mut()
            .spawn((
                Text::new(camera_pitch_readout(initial.pitch)),
                CameraPitchReadout {
                    displayed_degrees: camera_pitch_degrees(initial.pitch),
                },
            ))
            .id();
        app.add_systems(
            Update,
            (update_operational_camera, update_camera_pitch_readout).chain(),
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        let steeper = assert_camera_presentation_consistent(&app, camera, readout, &settings);
        assert_eq!(steeper.pitch, initial.pitch);
        assert_eq!(
            app.world().entity(readout).get::<Text>().unwrap().as_str(),
            "Camera pitch: 75 deg (R/F)"
        );

        {
            let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keyboard.release(KeyCode::KeyR);
            keyboard.press(KeyCode::KeyF);
        }
        app.update();
        app.update();
        let shallower = assert_camera_presentation_consistent(&app, camera, readout, &settings);
        assert!(shallower.pitch < initial.pitch);
        assert_eq!(
            app.world().entity(readout).get::<Text>().unwrap().as_str(),
            "Camera pitch: 73 deg (R/F)"
        );

        {
            let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keyboard.release(KeyCode::KeyF);
            keyboard.press(KeyCode::Home);
        }
        app.update();
        let reset = assert_camera_presentation_consistent(&app, camera, readout, &settings);
        assert_eq!(reset.pitch, initial.pitch);
        assert_eq!(reset.target, initial.target);
        assert_eq!(reset.yaw, initial.yaw);
        assert_eq!(reset.local_pan_velocity, initial.local_pan_velocity);
        assert_eq!(reset.yaw_velocity, initial.yaw_velocity);
        let projection = app.world().entity(camera).get::<Projection>().unwrap();
        let Projection::Orthographic(orthographic) = projection else {
            panic!("operational camera projection should remain orthographic");
        };
        assert_eq!(
            orthographic.scale,
            settings.clamp_zoom(settings.default_zoom_scale)
        );
        assert_eq!(
            app.world().entity(readout).get::<Text>().unwrap().as_str(),
            "Camera pitch: 75 deg (R/F)"
        );
    }

    #[test]
    fn unchanged_displayed_pitch_does_not_mutate_readout_text() {
        let settings = OperationalCameraSettings::default();
        let controller = settings.initial_state();
        let mut app = App::new();
        app.world_mut().spawn((Camera3d::default(), controller));
        let readout = app
            .world_mut()
            .spawn((
                Text::new(camera_pitch_readout(controller.pitch)),
                CameraPitchReadout {
                    displayed_degrees: camera_pitch_degrees(controller.pitch),
                },
            ))
            .id();
        app.add_systems(Update, update_camera_pitch_readout);

        app.update();
        app.world_mut().clear_trackers();
        app.update();

        assert!(
            !app.world()
                .entity(readout)
                .get_ref::<Text>()
                .unwrap()
                .is_changed()
        );
    }

    #[test]
    fn combined_pan_and_rotation_are_stable_across_frame_rates() {
        const TRAJECTORY_EPSILON: f32 = 0.005;

        let (target_30, yaw_30, pan_velocity_30, yaw_velocity_30) = combined_input_trajectory(30);
        let (target_144, yaw_144, pan_velocity_144, yaw_velocity_144) =
            combined_input_trajectory(144);

        assert!(target_30.distance(target_144) <= TRAJECTORY_EPSILON);
        assert!((yaw_30 - yaw_144).abs() <= TRAJECTORY_EPSILON);
        assert!(pan_velocity_30.distance(pan_velocity_144) <= TRAJECTORY_EPSILON);
        assert!((yaw_velocity_30 - yaw_velocity_144).abs() <= TRAJECTORY_EPSILON);
    }

    #[test]
    fn keyboard_pan_eases_in_and_out() {
        let frame_seconds = 1.0 / 60.0;
        let (pressed_velocity, pressed_displacement) =
            keyboard_pan_step(0.0, Vec2::ZERO, Vec2::Y, 14.0, 1.0, 12.0, frame_seconds);
        let (released_velocity, released_displacement) = keyboard_pan_step(
            0.0,
            pressed_velocity,
            Vec2::ZERO,
            14.0,
            1.0,
            12.0,
            frame_seconds,
        );

        assert!(pressed_velocity.y > 0.0 && pressed_velocity.y < 14.0);
        assert!(pressed_displacement.length() > 0.0);
        assert!(pressed_displacement.length() < 14.0 * frame_seconds);
        assert!(released_velocity.y > 0.0);
        assert!(released_velocity.y < pressed_velocity.y);
        assert!(released_displacement.length() > 0.0);
    }

    #[test]
    fn middle_drag_uses_screen_relative_axes() {
        let drag = mouse_drag_pan_delta(0.0, Vec2::new(10.0, 5.0), 0.1, 1.0);
        assert_vec3_close(drag, Vec3::new(-1.0, 0.0, -0.5));
    }

    #[test]
    fn visible_ui_and_pointer_owners_block_camera_pan_and_zoom_at_supported_scales() {
        let panel = crate::oob_panel::OobPanelState::default();
        let mut stack_tray = crate::selection::StackTrayState::default();
        stack_tray.activate_for_test(Vec2::new(40.0, 50.0), Vec2::new(140.0, 150.0));
        let mut combat = crate::combat::CombatPointerCapture::default();
        combat.activate_for_test();
        let mut toolbar_capture = crate::toolbar::ToolbarPointerCapture::default();
        toolbar_capture.activate_for_test();

        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let clock_point = ui
                .ui_to_screen(Vec2::new(ui.logical_size().x - 100.0, 94.0))
                .unwrap();
            assert!(camera_pointer_blocked(
                Some(clock_point),
                ui,
                Some(&panel),
                None,
                None,
                None,
                None,
                None,
            ));

            let stack_point = ui.ui_to_screen(Vec2::new(90.0, 100.0)).unwrap();
            assert!(camera_pointer_blocked(
                Some(stack_point),
                ui,
                None,
                Some(&stack_tray),
                None,
                None,
                None,
                None,
            ));
        }

        let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920.0, 1080.0), 1.0);
        assert!(camera_pointer_blocked(
            None,
            ui,
            None,
            None,
            Some(&combat),
            None,
            None,
            None,
        ));
        assert!(camera_pointer_blocked(
            None,
            ui,
            None,
            None,
            None,
            None,
            Some(&toolbar_capture),
            None,
        ));
        assert!(!camera_pointer_blocked(
            Some(Vec2::new(960.0, 540.0)),
            ui,
            None,
            None,
            None,
            None,
            None,
            None,
        ));
    }

    #[test]
    fn hud_camera_system_ignores_hidden_legacy_bounds_and_preserves_capture() {
        let settings = OperationalCameraSettings::default();
        let initial = settings.initial_state();
        let mut app = App::new();
        app.insert_resource(settings.clone())
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<crate::ui_theme::UiInputCapture>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ToolbarPointerCapture>()
            .init_resource::<crate::hud::HudLayout>()
            .init_resource::<bevy::ui::UiScale>()
            .init_resource::<crate::simulation::CommandQueue>()
            .insert_resource(crate::simulation::SimulationResource::provisional())
            .add_systems(Update, update_operational_camera);
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::UnitSelection);
        let mut window = Window::default();
        window.resolution.set(1920., 1080.);
        let window = app
            .world_mut()
            .spawn((window, bevy::window::PrimaryWindow))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Projection::from(OrthographicProjection::default_3d()),
                camera_transform(initial, &settings),
                initial,
            ))
            .id();
        crate::hud::refresh_layout(app.world_mut());
        let baseline = app
            .world()
            .resource::<crate::simulation::SimulationResource>()
            .state()
            .clone();
        let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.), 1.);
        let read = |world: &World| {
            let controller = *world.get::<OperationalCamera>(camera).unwrap();
            let Projection::Orthographic(projection) = world.get::<Projection>(camera).unwrap()
            else {
                panic!("orthographic controller");
            };
            (controller.target, projection.scale)
        };
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(12., 5.);
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta
            .y = 1.;
        for point in [Vec2::new(600., 950.), Vec2::new(600., 1040.)] {
            assert!(
                camera_pointer_blocked(
                    Some(point),
                    ui,
                    Some(app.world().resource::<crate::oob_panel::OobPanelState>()),
                    None,
                    None,
                    None,
                    None,
                    Some(app.world().resource::<crate::toolbar::ToolbarState>())
                ),
                "regression point was blocked by the legacy inspector/footer"
            );
            assert!(
                !app.world()
                    .resource::<crate::hud::HudLayout>()
                    .contains_pointer(Some(point), ui)
            );
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .set_cursor_position(Some(point));
            let before = read(app.world());
            app.update();
            let after = read(app.world());
            assert_ne!(after.0, before.0, "middle drag uses the uncovered map");
            assert!(after.1 < before.1, "wheel zoom uses the uncovered map");
        }
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(Vec2::new(120., 20.)));
        let before = read(app.world());
        app.update();
        assert_eq!(
            read(app.world()),
            before,
            "published HUD bounds block camera input"
        );
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(Vec2::new(600., 950.)));
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .activate_for_test();
        app.update();
        assert_eq!(
            read(app.world()),
            before,
            "press-origin capture stays owned over open map"
        );
        assert_eq!(
            app.world()
                .resource::<crate::simulation::SimulationResource>()
                .state(),
            &baseline
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
    }

    #[test]
    fn overview_wheel_over_a_counter_zooms_but_a_panel_above_it_blocks() {
        use crate::ui_theme::{UiInputCapture, UiPointerSurface, route_ui_input};
        let settings = OperationalCameraSettings::default();
        let initial = settings.initial_state();
        let mut app = App::new();
        app.insert_resource(settings.clone())
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<UiInputCapture>()
            .add_systems(PreUpdate, route_ui_input)
            .add_systems(Update, update_operational_camera);
        let mut window = Window::default();
        window.resolution.set(1920., 1080.);
        window.set_cursor_position(Some(Vec2::new(600., 500.)));
        app.world_mut().spawn((window, bevy::window::PrimaryWindow));
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Projection::from(OrthographicProjection::default_3d()),
                camera_transform(initial, &settings),
                initial,
            ))
            .id();
        let face = || {
            (
                Node::default(),
                ComputedNode {
                    size: Vec2::new(70., 50.),
                    ..default()
                },
                UiGlobalTransform::from_xy(600., 500.),
                InheritedVisibility::VISIBLE,
                Visibility::Visible,
                UiPointerSurface,
            )
        };
        app.world_mut()
            .spawn((face(), crate::units::CounterIdentityLabel(0)));
        let read_scale = |world: &World| {
            let Projection::Orthographic(projection) = world.get::<Projection>(camera).unwrap()
            else {
                panic!("orthographic controller");
            };
            projection.scale
        };
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta
            .y = -1.;
        let before = read_scale(app.world());
        app.update();
        let after = read_scale(app.world());
        assert!(after > before);
        assert!(
            app.world()
                .resource::<UiInputCapture>()
                .blocks_map_pointer()
        );
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta
            .y = 0.;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(4., 2.);
        let position = app.world().get::<OperationalCamera>(camera).unwrap().target;
        app.update();
        assert_ne!(
            app.world().get::<OperationalCamera>(camera).unwrap().target,
            position
        );
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta
            .y = 1.;
        app.world_mut().spawn(face());
        app.update();
        assert_eq!(read_scale(app.world()), after);
    }

    #[test]
    fn orthographic_zoom_is_directional_and_clamped() {
        let settings = OperationalCameraSettings::default();
        let zoomed_in = zoomed_scale(1.0, 1.0, MouseScrollUnit::Line, &settings);
        let zoomed_out = zoomed_scale(1.0, -1.0, MouseScrollUnit::Line, &settings);

        assert!(zoomed_in < 1.0);
        assert!(zoomed_out > 1.0);
        assert_eq!(
            zoomed_scale(1.0, f32::MAX, MouseScrollUnit::Line, &settings),
            settings.minimum_zoom_scale
        );
        assert_eq!(
            zoomed_scale(1.0, f32::MIN, MouseScrollUnit::Line, &settings),
            settings.maximum_zoom_scale
        );
    }

    #[test]
    fn reset_state_is_valid_and_camera_stays_above_terrain() {
        let settings = OperationalCameraSettings::default();
        let controller = settings.initial_state();
        let transform = camera_transform(controller, &settings);
        let (minimum_pitch, maximum_pitch) = settings.pitch_bounds();
        let (minimum_zoom, maximum_zoom) = settings.zoom_bounds();
        let reset_zoom = settings.clamp_zoom(settings.default_zoom_scale);

        assert!(controller.pitch >= minimum_pitch);
        assert!(controller.pitch <= maximum_pitch);
        assert!(reset_zoom >= minimum_zoom);
        assert!(reset_zoom <= maximum_zoom);
        assert!(transform.translation.y >= settings.effective_camera_floor());
        assert!(transform.translation.is_finite());
        assert!(transform.rotation.is_finite());
        assert_eq!(controller.local_pan_velocity, Vec2::ZERO);
        assert_eq!(controller.yaw_velocity, 0.0);
    }

    #[test]
    fn configured_floor_cannot_drop_camera_into_synthetic_terrain() {
        let settings = OperationalCameraSettings {
            initial_target: Vec3::new(0.0, -20.0, 0.0),
            orbit_distance: 0.1,
            minimum_camera_height: -100.0,
            ..OperationalCameraSettings::default()
        };
        let transform = camera_transform(settings.initial_state(), &settings);

        assert!(transform.translation.y >= settings.effective_camera_floor());
        assert!(transform.translation.y >= super::DEFAULT_MIN_CAMERA_HEIGHT);
    }

    #[test]
    fn invalid_pitch_zoom_and_distance_settings_are_sanitized() {
        let settings = OperationalCameraSettings {
            orbit_distance: -1.0,
            default_zoom_scale: f32::NAN,
            minimum_pitch: -PI,
            maximum_pitch: PI,
            ..OperationalCameraSettings::default()
        };
        let controller = OperationalCamera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: -PI,
            local_pan_velocity: Vec2::ZERO,
            yaw_velocity: 0.0,
        };
        let transform = camera_transform(controller, &settings);
        let scale = settings.clamp_zoom(f32::NAN);
        let (minimum_zoom, maximum_zoom) = settings.zoom_bounds();

        assert!(transform.translation.is_finite());
        assert!(transform.translation.y >= settings.effective_camera_floor());
        assert!(scale.is_finite());
        assert!(scale >= minimum_zoom && scale <= maximum_zoom);
    }

    #[test]
    fn finite_extreme_spatial_settings_produce_a_finite_transform() {
        let cases = [
            Vec3::splat(f32::MAX),
            Vec3::splat(-f32::MAX),
            Vec3::new(f32::MAX, -f32::MAX, f32::MAX),
        ];

        for initial_target in cases {
            let settings = OperationalCameraSettings {
                initial_target,
                initial_yaw: f32::MAX,
                orbit_distance: f32::MAX,
                minimum_camera_height: f32::MAX,
                ..OperationalCameraSettings::default()
            };
            let controller = settings.initial_state();
            let transform = camera_transform(controller, &settings);

            assert!(controller.target.is_finite());
            assert!(controller.target.abs().max_element() <= super::MAX_CAMERA_SPATIAL_MAGNITUDE);
            assert!(transform.translation.is_finite());
            assert!(transform.rotation.is_finite());
            assert!(transform.scale.is_finite());
            assert!(transform.translation.y >= settings.effective_camera_floor());
        }
    }
}
