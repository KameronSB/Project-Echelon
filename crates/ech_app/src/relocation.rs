//! Client-local relocation draft. Only confirmed commands cross the simulation boundary.
use bevy::{prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    FormationId, GameCommand, HexDirection, RelocationCommandResult, RelocationPlanId,
    RelocationPreview, RelocationRequest,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    operational_ui::FormationSelection,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
};

pub(crate) struct RelocationPlugin;

impl Plugin for RelocationPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<RelocationUi>()
            .init_session_resource::<RelocationGeometry>()
            .session_asset::<RelocationMaterial>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (observe_outcome, buttons, update_panel)
                    .chain()
                    .after(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::clock::GameplayCommandCollection::FrontLine),
            )
            .add_session_systems(
                PostUpdate,
                destination_input.in_set(crate::selection::MapToolInputResolved),
            )
            .add_session_systems(
                PostUpdate,
                render_preview
                    .after(crate::selection::MapToolInputResolved)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            );
    }
}

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
pub(crate) enum RelocationAction {
    Begin,
    Face(HexDirection),
    Confirm,
    CancelPreview,
    CancelPlan,
}

#[derive(Default, Resource)]
pub(crate) struct RelocationUi {
    pub(crate) formation: Option<FormationId>,
    pub(crate) destination: Option<MicroHexCoord>,
    pub(crate) preview: Option<RelocationPreview>,
    pub(crate) tracked_plan: Option<RelocationPlanId>,
    pub(crate) feedback: String,
    pub(crate) drafting: bool,
    pub(crate) queued: bool,
    pub(crate) preview_micros: u128,
    preview_runs: u64,
    outcome_revision: u64,
    facing: Option<HexDirection>,
    geometry_revision: u64,
    pointer_start: Option<Vec2>,
}

impl RelocationUi {
    pub(crate) const fn blocks_map_orders(&self) -> bool {
        self.drafting
    }

    fn rebuild(&mut self, simulation: &SimulationResource) {
        self.preview = None;
        self.geometry_revision = self.geometry_revision.saturating_add(1);
        let (Some(formation), Some(hq_destination)) = (self.formation, self.destination) else {
            self.feedback =
                "Click terrain for the physical HQ destination; choose a grid facing below.".into();
            return;
        };
        let Some(record) = simulation.state().oob().formation(formation) else {
            self.feedback =
                "The selected formation no longer exists. Cancel and select again.".into();
            return;
        };
        let request = RelocationRequest {
            issuing_faction: record.faction(),
            formation,
            hq_destination,
            facing: self.facing.unwrap_or(HexDirection::East),
        };
        let started = std::time::Instant::now();
        self.preview_runs = self.preview_runs.saturating_add(1);
        let result = simulation.state().preview_formation_relocation(request);
        self.preview_micros = started.elapsed().as_micros();
        match result {
            Ok(preview) => {
                if !simulation.permits_command(&GameCommand::RepositionFormation {
                    preview: Box::new(preview.clone()),
                }) {
                    self.feedback =
                        "Rejected: this formation is outside your command authority.".into();
                    return;
                }
                self.feedback = format!(
                    "Preview: {} participants, {} formation areas. Dashed outlines are proposed destinations. Confirm revalidates; preview moves no units.",
                    preview.participants.len(),
                    preview.areas.len()
                );
                self.preview = Some(preview);
            }
            Err(reason) => self.feedback = format!("Cannot preview: {reason}"),
        }
    }
}

#[derive(Component)]
struct RelocationPanel;
#[derive(Component)]
struct RelocationText;
#[derive(Component)]
struct RelocationLayer;
#[derive(Resource)]
struct RelocationMaterial(Handle<StandardMaterial>);
#[derive(Default, Resource)]
struct RelocationGeometry {
    revision: Option<u64>,
    layer: ManagedMeshLayer,
}

fn setup(
    mut commands: Commands,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(RelocationMaterial(materials.add(StandardMaterial {
        base_color: Color::srgb(0.3, 1.0, 0.85),
        unlit: true,
        ..default()
    })));
    commands
        .spawn((
            Name::new("Formation relocation"),
            RelocationPanel,
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            Node {
                position_type: PositionType::Absolute,
                right: px(268.),
                top: px(192.),
                width: px(380.),
                padding: UiRect::all(px(10.)),
                row_gap: px(8.),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(1.)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme.panel_background),
            theme.panel_border(),
        ))
        .with_children(|panel| {
            panel.spawn((
                RelocationText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(theme.text),
            ));
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(5.),
                    row_gap: px(5.),
                    ..default()
                })
                .with_children(|row| {
                    let mut actions =
                        vec![(RelocationAction::Begin, "Reposition Formation".to_owned())];
                    actions.extend(
                        HexDirection::ALL
                            .into_iter()
                            .map(|f| (RelocationAction::Face(f), f.technical_label().to_owned())),
                    );
                    actions.extend([
                        (RelocationAction::Confirm, "Confirm".into()),
                        (RelocationAction::CancelPreview, "Cancel preview".into()),
                        (RelocationAction::CancelPlan, "Cancel relocation".into()),
                    ]);
                    for (action, label) in actions {
                        row.spawn((
                            Button,
                            action,
                            crate::ui_theme::UiButtonEnabled(true),
                            Node {
                                min_height: px(30.),
                                padding: UiRect::axes(px(9.), px(5.)),
                                ..default()
                            },
                            BackgroundColor(theme.button_normal),
                        ))
                        .with_children(|button| {
                            button.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: FontSize::Px(14.),
                                    ..default()
                                },
                                TextColor(theme.text),
                            ));
                        });
                    }
                });
        });
}

fn observe_outcome(outcome: Res<CommandOutcome>, mut ui: ResMut<RelocationUi>) {
    if !ui.queued || outcome.relocation_revision == ui.outcome_revision {
        return;
    }
    ui.outcome_revision = outcome.relocation_revision;
    if let Some(Err(reason)) = &outcome.relocation_result {
        ui.queued = false;
        ui.feedback = format!("Rejected by command authority: {reason:?}");
    } else if let Some(Ok(result)) = &outcome.relocation_result {
        ui.queued = false;
        match result {
            RelocationCommandResult::Accepted { plan_id } => {
                ui.tracked_plan = Some(*plan_id);
                ui.drafting = false;
                ui.feedback = "Accepted. Ordinary travel begins when the clock runs. Destinations remain protected until cancelled or superseded by a later manual order.".into();
            }
            RelocationCommandResult::Cancelled { .. } => {
                ui.feedback =
                    "Relocation cancelled. Released participants keep later manual orders.".into();
                ui.preview = None;
            }
            RelocationCommandResult::Rejected(reason) => {
                ui.feedback = format!(
                    "Rejected: {reason}. Click the destination or a facing to rebuild the preview."
                );
                ui.preview = None;
            }
        }
        ui.geometry_revision = ui.geometry_revision.saturating_add(1);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn buttons(
    interactions: Query<
        (
            &Interaction,
            &RelocationAction,
            &crate::ui_theme::UiButtonEnabled,
        ),
        Changed<Interaction>,
    >,
    formations: Res<FormationSelection>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
    mut queue: ResMut<CommandQueue>,
    mut tool: ResMut<crate::toolbar::ActiveMapTool>,
    outcome: Res<CommandOutcome>,
    mut frontline: ResMut<crate::frontline::FrontLineToolState>,
    mut offensive: ResMut<crate::offensive::OffensiveTool>,
) {
    for (interaction, action, enabled) in &interactions {
        if *interaction != Interaction::Pressed || !enabled.0 || ui.queued {
            continue;
        }
        match *action {
            RelocationAction::Begin => {
                if formations.iter().len() != 1 {
                    continue;
                }
                ui.formation = formations.selected();
                ui.drafting = true;
                ui.destination = None;
                ui.preview = None;
                ui.facing = Some(HexDirection::East);
                *tool = crate::toolbar::ActiveMapTool::None;
                frontline.cancel();
                offensive.close();
                ui.rebuild(&simulation);
            }
            RelocationAction::Face(facing) => {
                ui.facing = Some(facing);
                ui.rebuild(&simulation);
            }
            RelocationAction::Confirm => {
                if let Some(preview) = ui.preview.clone() {
                    queue.push(GameCommand::RepositionFormation {
                        preview: Box::new(preview),
                    });
                    ui.queued = true;
                    ui.outcome_revision = outcome.relocation_revision;
                    ui.feedback =
                        "Queued for authoritative validation, including while paused...".into();
                }
            }
            RelocationAction::CancelPreview => {
                ui.drafting = false;
                ui.preview = None;
                ui.destination = None;
                ui.feedback = "Preview cancelled; no orders changed.".into();
                ui.geometry_revision = ui.geometry_revision.saturating_add(1);
            }
            RelocationAction::CancelPlan => {
                if let Some(plan) = ui
                    .tracked_plan
                    .and_then(|id| simulation.state().relocation_plan(id))
                {
                    queue.push(GameCommand::CancelFormationRelocation {
                        issuing_faction: plan.preview.request.issuing_faction,
                        plan_id: plan.id,
                    });
                    ui.queued = true;
                    ui.feedback = "Cancellation queued for the next command boundary...".into();
                    ui.outcome_revision = outcome.relocation_revision;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn destination_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    capture: Res<crate::ui_theme::UiInputCapture>,
    motion: Res<crate::selection::CameraGestureMotion>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
) {
    if !ui.drafting || ui.queued {
        ui.pointer_start = None;
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        ui.drafting = false;
        ui.preview = None;
        ui.pointer_start = None;
        ui.feedback = "Preview cancelled; no orders changed.".into();
        ui.geometry_revision = ui.geometry_revision.saturating_add(1);
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    if capture.blocks_map_pointer()
        || motion.moving
        || !window.focused
        || mouse.pressed(MouseButton::Middle)
        || mouse.pressed(MouseButton::Right)
    {
        ui.pointer_start = None;
        return;
    }
    if mouse.just_pressed(MouseButton::Left) {
        ui.pointer_start = window.cursor_position();
    }
    if !mouse.just_released(MouseButton::Left) {
        return;
    }
    let Some(start) = ui.pointer_start.take() else {
        return;
    };
    let Some(cursor) = window
        .cursor_position()
        .filter(|cursor| cursor.distance(start) <= 6.)
    else {
        return;
    };
    let Ok((camera, transform)) = cameras.single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(transform, cursor) else {
        return;
    };
    if let Some(destination) =
        crate::picking::pick_visible_micro_hex(ray.origin, *ray.direction, &simulation)
    {
        ui.destination = Some(destination);
        ui.rebuild(&simulation);
    } else {
        ui.feedback = "Choose a loaded map cell for the HQ destination.".into();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_panel(
    formations: Res<FormationSelection>,
    inspector: Res<crate::operational_ui::InspectorState>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
    mut panels: Query<&mut Node, With<RelocationPanel>>,
    mut texts: Query<&mut Text, With<RelocationText>>,
    mut buttons: Query<
        (
            &RelocationAction,
            &mut Node,
            &mut crate::ui_theme::UiButtonEnabled,
            &mut BackgroundColor,
        ),
        Without<RelocationPanel>,
    >,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
) {
    let selected = formations.selected().filter(|_| {
        formations.iter().len() == 1
            && inspector.focus() == crate::operational_ui::InspectorFocus::Formation
    });
    if !ui.drafting && !ui.queued && ui.formation != selected {
        ui.formation = selected;
        ui.feedback.clear();
        ui.tracked_plan = selected.and_then(|id| {
            simulation
                .state()
                .formation_relocation(id)
                .map(|plan| plan.id)
        });
        ui.preview = ui
            .tracked_plan
            .and_then(|id| simulation.state().relocation_plan(id))
            .filter(|plan| plan.status != ech_sim::RelocationStatus::Cancelled)
            .map(|plan| plan.preview.clone());
        ui.geometry_revision = ui.geometry_revision.saturating_add(1);
    }
    let record = ui
        .formation
        .and_then(|id| simulation.state().oob().formation(id));
    let supported = record.is_some_and(|r| {
        matches!(
            r.kind(),
            ech_sim::FormationKind::Regiment
                | ech_sim::FormationKind::Brigade
                | ech_sim::FormationKind::Division
        )
    });
    for mut node in &mut panels {
        node.set_if_neq(Node {
            display: if record.is_some() || ui.drafting {
                Display::Flex
            } else {
                Display::None
            },
            ..node.clone()
        });
    }
    let plan = ui
        .tracked_plan
        .and_then(|id| simulation.state().relocation_plan(id));
    let cancellable = plan.is_some_and(|p| p.status != ech_sim::RelocationStatus::Cancelled);
    let mut content = format!(
        "FORMATION RELOCATION\n{}\n",
        record.map_or("Select one formation", |r| r.technical_label())
    );
    if !supported {
        content.push_str("Select an eligible child Regiment, Brigade or Division with its own physical HQ. Corps/Army relocation is outside v1.\n");
    }
    if ui.drafting {
        content.push_str(&format!(
            "HQ: {} | grid facing {}\n",
            ui.destination.map_or_else(
                || "choose destination".into(),
                |cell| format!("({}, {})", cell.q(), cell.r())
            ),
            ui.facing.unwrap_or(HexDirection::East).technical_label()
        ));
    }
    content.push_str(&ui.feedback);
    if ui.drafting
        && let Some(preview) = &ui.preview
    {
        for area in preview.areas.iter().take(4) {
            content.push_str(&format!(
                "\n{}: ({}, {}), {} destinations",
                simulation
                    .state()
                    .oob()
                    .formation(area.formation)
                    .map_or("Formation", |r| r.technical_label()),
                area.centre.q(),
                area.centre.r(),
                area.destinations.len()
            ));
        }
        if preview.areas.len() > 4 {
            content.push_str(&format!(
                "\n+{} areas shown on the map",
                preview.areas.len() - 4
            ));
        }
    }
    if !ui.drafting
        && let Some(plan) = plan
    {
        content.push_str(&format!(
            "\nHQ destination ({}, {}) | grid facing {}\nOutlines show admitted destinations.",
            plan.preview.request.hq_destination.q(),
            plan.preview.request.hq_destination.r(),
            plan.preview.request.facing.technical_label()
        ));
        let arrived = plan
            .participants
            .iter()
            .filter(|p| p.status == ech_sim::RelocationParticipantStatus::Arrived)
            .count();
        let hq = plan
            .participants
            .iter()
            .find(|p| p.unit_id == plan.preview.headquarters);
        content.push_str(&format!(
            "\n{:?}: {arrived}/{} participants arrived.\nHQ: {}",
            plan.status,
            plan.participants.len(),
            hq.map_or_else(|| "unavailable".into(), |p| participant_status(p.status))
        ));
        for participant in plan
            .participants
            .iter()
            .filter(|p| {
                matches!(
                    p.status,
                    ech_sim::RelocationParticipantStatus::Stalled(_)
                        | ech_sim::RelocationParticipantStatus::Released(_)
                )
            })
            .take(3)
        {
            content.push_str(&format!(
                "\n{}: {}",
                simulation
                    .unit(participant.unit_id)
                    .map_or("Removed unit", |u| u.technical_label()),
                participant_status(participant.status)
            ));
        }
    }
    for mut text in &mut texts {
        if text.0 != content {
            text.0.clone_from(&content);
        }
    }
    for (action, mut node, mut enabled, mut background) in &mut buttons {
        let visible = match action {
            RelocationAction::Begin => !ui.drafting,
            RelocationAction::CancelPlan => !ui.drafting && cancellable,
            _ => ui.drafting,
        };
        let usable = visible
            && !ui.queued
            && match action {
                RelocationAction::Begin => supported && selected.is_some(),
                RelocationAction::Confirm => ui.preview.is_some(),
                _ => true,
            };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if enabled.0 != usable {
            enabled.0 = usable;
        }
        let color = if !usable {
            theme.button_disabled
        } else if matches!(action, RelocationAction::Face(f) if Some(*f) == ui.facing) {
            theme.selection_highlight
        } else {
            theme.button_normal
        };
        if background.0 != color {
            background.0 = color;
        }
    }
}

fn participant_status(status: ech_sim::RelocationParticipantStatus) -> String {
    use ech_sim::{
        RelocationBlockReason as Block, RelocationParticipantStatus as Status,
        RelocationReleaseReason as Release,
    };
    match status {
        Status::Moving => "travelling".into(),
        Status::Arrived => "arrived at assigned destination".into(),
        Status::Stalled(Block::Engaged) => "stalled: engaged in combat".into(),
        Status::Stalled(Block::Ineligible) => "stalled: no longer eligible to move".into(),
        Status::Stalled(Block::Interrupted) => "stalled: route interrupted before arrival".into(),
        Status::Stalled(Block::DestinationNoLongerFriendly) => {
            "stalled: destination is no longer friendly".into()
        }
        Status::Stalled(Block::MovementBlocked(reason)) => {
            format!("stalled: movement blocked ({reason:?})")
        }
        Status::Released(Release::ManualOrder) => "released to a later manual order".into(),
        Status::Released(Release::Superseded) => "released to a later relocation".into(),
        Status::Released(Release::MembershipChanged) => {
            "released: effective membership changed".into()
        }
        Status::Released(Release::Cancelled) => "cancelled".into(),
    }
}

fn position(state: &ech_sim::GameState, coordinate: MicroHexCoord) -> Vec3 {
    let xz = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = state.map().get(coordinate).map_or(0., |tile| {
        crate::terrain::elevation_to_world_height(tile.elevation())
    });
    Vec3::new(xz.x, height + 0.24, xz.y)
}

fn stroke(mesh: &mut MeshData, a: Vec3, b: Vec3, width: f32) {
    let side = (b - a).cross(Vec3::Y).normalize_or_zero() * width;
    let Ok(base) = u32::try_from(mesh.positions.len()) else {
        return;
    };
    mesh.positions
        .extend([a - side, a + side, b + side, b - side].map(|point| point.to_array()));
    mesh.normals.extend([[0., 1., 0.]; 4]);
    mesh.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn ring(mesh: &mut MeshData, centre: Vec3, radius: f32) {
    for step in 0..12 {
        let angle = step as f32 * std::f32::consts::TAU / 12.;
        let end = angle + std::f32::consts::TAU / 18.;
        stroke(
            mesh,
            centre + Vec3::new(angle.cos() * radius, 0., angle.sin() * radius),
            centre + Vec3::new(end.cos() * radius, 0., end.sin() * radius),
            0.035,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_preview(
    ui: Res<RelocationUi>,
    simulation: Res<SimulationResource>,
    mut geometry: ResMut<RelocationGeometry>,
    material: Res<RelocationMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut visibility: Query<&mut Visibility, With<RelocationLayer>>,
) {
    if geometry.revision == Some(ui.geometry_revision) {
        return;
    }
    geometry.revision = Some(ui.geometry_revision);
    let mut mesh = MeshData::default();
    if let Some(preview) = &ui.preview {
        for assignment in &preview.participants {
            ring(
                &mut mesh,
                position(simulation.state(), assignment.destination),
                if assignment.unit_id == preview.headquarters {
                    0.85
                } else {
                    0.55
                },
            );
        }
        let hq = position(simulation.state(), preview.request.hq_destination);
        stroke(&mut mesh, hq - Vec3::X * 0.6, hq + Vec3::X * 0.6, 0.05);
        stroke(&mut mesh, hq - Vec3::Z * 0.6, hq + Vec3::Z * 0.6, 0.05);
        for area in &preview.areas {
            let centre = position(simulation.state(), area.centre);
            ring(&mut mesh, centre, 1.35);
            for destination in &area.destinations {
                stroke(
                    &mut mesh,
                    centre,
                    position(simulation.state(), *destination),
                    0.018,
                );
            }
        }
        if let Some(neighbours) = preview.request.hq_destination.checked_neighbours() {
            let tip = position(
                simulation.state(),
                neighbours[preview.request.facing as usize],
            );
            stroke(&mut mesh, hq, tip, 0.075);
            let back = (hq - tip).normalize_or_zero();
            let side = back.cross(Vec3::Y);
            stroke(&mut mesh, tip, tip + back * 0.65 + side * 0.4, 0.075);
            stroke(&mut mesh, tip, tip + back * 0.65 - side * 0.4, 0.075);
        }
    }
    match geometry
        .layer
        .apply(GeneratedGeometry::from_mesh_data(mesh), &mut meshes)
    {
        ManagedMeshChange::None => {}
        ManagedMeshChange::Hide(entity) | ManagedMeshChange::Show(entity) => {
            if let Ok(mut visible) = visibility.get_mut(entity) {
                *visible = if ui.preview.is_some() {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
        }
        ManagedMeshChange::Spawn(handle) => {
            let entity = commands
                .spawn((
                    Name::new("Proposed relocation destinations"),
                    RelocationLayer,
                    Mesh3d(handle),
                    MeshMaterial3d(material.0.clone()),
                    Transform::IDENTITY,
                ))
                .id();
            geometry.layer.set_entity(entity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relocation_preview_strokes_face_up_toward_operational_camera() {
        let mut mesh = MeshData::default();
        stroke(&mut mesh, Vec3::ZERO, Vec3::X, 0.1);
        ring(&mut mesh, Vec3::ZERO, 1.0);
        assert!(mesh.is_valid());
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let a = Vec3::from_array(mesh.positions[triangle[0] as usize]);
            let b = Vec3::from_array(mesh.positions[triangle[1] as usize]);
            let c = Vec3::from_array(mesh.positions[triangle[2] as usize]);
            assert!((b - a).cross(c - a).y > 0.0);
        }
    }

    fn fixture() -> (SimulationResource, RelocationPreview) {
        let mut map = ech_core::MicroHexMap::new();
        for q in -12..=12 {
            for r in -12..=12 {
                map.insert(ech_core::MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    ech_core::TerrainClass::Plains,
                    ech_core::Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        let state = ech_sim::build_provisional_scenario(map).unwrap();
        let preview = state
            .preview_formation_relocation(RelocationRequest {
                issuing_faction: ech_sim::FactionId::SideA,
                formation: FormationId::new(110),
                hq_destination: MicroHexCoord::new(-8, 0),
                facing: HexDirection::East,
            })
            .unwrap();
        (SimulationResource::new(state), preview)
    }

    fn app(simulation: SimulationResource) -> App {
        let mut app = App::new();
        app.insert_resource(simulation)
            .init_resource::<RelocationUi>()
            .init_resource::<FormationSelection>()
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<crate::offensive::OffensiveTool>()
            .init_resource::<crate::ui_theme::OperationalUiTheme>()
            .init_resource::<CommandQueue>()
            .init_resource::<CommandOutcome>()
            .add_systems(Update, (observe_outcome, buttons, update_panel).chain());
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(FormationId::new(110));
        app.world_mut()
            .resource_mut::<crate::operational_ui::InspectorState>()
            .focus_formation();
        app
    }

    #[test]
    fn relocation_preview_facing_and_rejection_do_not_mutate_or_queue() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut ui = RelocationUi {
            formation: Some(preview.request.formation),
            destination: Some(preview.request.hq_destination),
            drafting: true,
            ..default()
        };
        ui.rebuild(&simulation);
        assert_eq!(ui.preview.as_ref(), Some(&preview));
        ui.facing = Some(HexDirection::West);
        ui.rebuild(&simulation);
        assert_eq!(
            ui.preview.as_ref().unwrap().request.facing,
            HexDirection::West
        );
        ui.destination = Some(MicroHexCoord::new(200, 200));
        ui.rebuild(&simulation);
        assert!(ui.preview.is_none());
        assert!(ui.feedback.contains("destination"));
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn relocation_confirm_shows_queued_then_accepts_while_paused_and_keeps_batched_feedback() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut app = app(simulation);
        app.insert_resource(RelocationUi {
            formation: Some(preview.request.formation),
            preview: Some(preview),
            drafting: true,
            ..default()
        });
        app.world_mut().spawn((
            RelocationAction::Confirm,
            Interaction::Pressed,
            crate::ui_theme::UiButtonEnabled(true),
        ));
        app.update();
        assert!(
            app.world()
                .resource::<RelocationUi>()
                .feedback
                .starts_with("Queued")
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.world_mut()
            .resource_mut::<CommandQueue>()
            .push(GameCommand::ClearMovementPlan {
                unit_id: ech_sim::UnitId::new(1201),
            });
        app.add_systems(PreUpdate, crate::clock::apply_queued_commands);
        app.update();
        let ui = app.world().resource::<RelocationUi>();
        assert!(!ui.queued);
        assert!(ui.tracked_plan.is_some());
        assert!(ui.feedback.starts_with("Accepted"));
        assert_eq!(
            app.world().resource::<SimulationResource>().clock(),
            before.clock()
        );
    }

    #[test]
    fn relocation_idle_panel_does_not_replan_and_cancel_preview_preserves_simulation() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut app = app(simulation);
        app.insert_resource(RelocationUi {
            formation: Some(preview.request.formation),
            preview: Some(preview.clone()),
            drafting: true,
            ..default()
        });
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(app.world().resource::<RelocationUi>().preview_runs, 0);
        assert_eq!(
            app.world().resource::<RelocationUi>().preview.as_ref(),
            Some(&preview)
        );
        app.world_mut().spawn((
            RelocationAction::CancelPreview,
            Interaction::Pressed,
            crate::ui_theme::UiButtonEnabled(true),
        ));
        app.update();
        assert!(!app.world().resource::<RelocationUi>().drafting);
        assert!(
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn relocation_is_hidden_when_inspecting_physical_or_local_members() {
        let (simulation, _) = fixture();
        let mut app = app(simulation);
        let panel = app
            .world_mut()
            .spawn((RelocationPanel, Node::default()))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::Flex
        );
        app.world_mut()
            .resource_mut::<crate::operational_ui::InspectorState>()
            .focus_unit();
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::None
        );
    }
}
