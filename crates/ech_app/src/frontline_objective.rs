//! Client-local point-objective authoring. Every mutation uses the faction command queue.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    FrontLineObjectiveCommandResult, FrontLineObjectiveMode, FrontLineObjectivePhase,
    FrontLineObjectivePreview, FrontLineObjectiveRejection, FrontLineObjectiveRequest,
    FrontLineObjectiveSpec, FrontLineOrderId, GameCommand, GameState,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
};

#[cfg(debug_assertions)]
#[path = "frontline_objective_probe.rs"]
mod probe;

#[derive(SystemSet, Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ObjectivePointerResolved;

pub(crate) struct FrontLineObjectivePlugin;
pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use ObjectiveAction::*;
    let action = target.get::<ObjectiveAction>()?;
    Some(tip(
        match action {
            Hold => "Prepare a hold objective on a friendly position. Confirm to assign it.",
            Capture => {
                "Propose taking and holding this position. Control requires physical occupation."
            }
            Holders => {
                "Cycle the required number of holders. More holders leave fewer units elsewhere."
            }
            SecureTime => "Change how long the objective must remain secured.",
            Handoff => "Review the change of responsibility needed for this objective.",
            Refresh => "Recheck the proposed objective against the current frontage.",
            Confirm => "Commit the displayed objective and approved handoff after revalidation.",
            CancelDraft => "Discard the proposal and retain the current objective.",
            Edit => "Adjust the existing objective. Changes take effect on confirmation.",
            Clear => "Remove the selected objective from this line.",
            Close => "Close objective details and keep the existing assignment.",
        },
        match action {
            Clear | Edit => "Select a friendly line with a current objective.",
            Confirm | Handoff => {
                "Choose a reachable target within the responsible sector and review any required handoff."
            }
            _ => "Select the responsible formation and a resolved frontline.",
        },
    ))
}

impl Plugin for FrontLineObjectivePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(debug_assertions)]
        if let Some(directory) = std::env::var_os("ECH_OBJECTIVE_CAPTURE_DIR") {
            probe::install(app, directory.into());
        }
        app.init_session_resource::<ObjectiveTool>()
            .init_session_resource::<ObjectiveMarker>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (maintain, buttons, keyboard, update_panel)
                    .chain()
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::hud::HudApplied)
                    .before(crate::clock::GameplayCommandCollection::Toolbar),
            )
            .add_session_systems(
                PostUpdate,
                pointer
                    .after(crate::selection::MapHoverResolved)
                    .after(crate::defensive::DefensivePointerResolved)
                    .in_set(ObjectivePointerResolved)
                    .before(crate::selection::FrontLineAssignmentResolved),
            )
            .add_session_systems(
                PostUpdate,
                render_marker
                    .after(crate::selection::SelectionResolved)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
            )
            .add_session_systems(
                PostUpdate,
                project_marker_label
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

/// No implicit HQ roster expansion: the selected formation and selected source must agree.
pub(crate) fn source_for_context(
    state: &GameState,
    formations: &crate::operational_ui::FormationSelection,
    line: &crate::frontline::FrontLineToolState,
) -> Result<FrontLineOrderId, String> {
    let formation = formations
        .selected()
        .ok_or("Select the formation that owns a frontline.")?;
    let source = line
        .selected_order()
        .and_then(|id| state.front_line_order(id))
        .or_else(|| state.front_line_order_for_formation(formation))
        .ok_or("Create or select this formation's existing frontline first.")?;
    if source.commanding_formation() != formation {
        return Err("Select the formation that owns the selected frontline.".into());
    }
    if !state
        .oob()
        .formation(formation)
        .is_some_and(crate::frontline::formation_is_eligible)
    {
        return Err("This formation cannot execute frontline operations.".into());
    }
    Ok(source.id())
}

pub(crate) fn player_source_for_context(
    simulation: &SimulationResource,
    formations: &crate::operational_ui::FormationSelection,
    line: &crate::frontline::FrontLineToolState,
) -> Result<FrontLineOrderId, String> {
    let source = source_for_context(simulation.state(), formations, line)?;
    if simulation
        .state()
        .front_line_order(source)
        .is_none_or(|line| !simulation.can_command_faction(line.owning_faction()))
    {
        return Err("You may inspect this faction, but cannot author its objectives.".into());
    }
    Ok(source)
}

#[derive(Default, Resource)]
pub(crate) struct ObjectiveTool {
    pub(crate) source: Option<FrontLineOrderId>,
    pub(crate) drawing: bool,
    target: Option<MicroHexCoord>,
    target_metadata: Option<(MicroHexCoord, String)>,
    spec: FrontLineObjectiveSpec,
    preview: Option<FrontLineObjectivePreview>,
    allow_handoff: bool,
    handoffs: String,
    error: Option<String>,
    feedback: Option<String>,
    awaiting: bool,
    feedback_revision: u64,
    dirty: bool,
    pub(crate) inspector: String,
}

impl ObjectiveTool {
    /// A shortcut only sets the mode on a new draft. Existing tasks open for review.
    pub(crate) fn begin_capture(&mut self) {
        if self.drawing && self.target.is_none() {
            self.spec.mode = FrontLineObjectiveMode::CaptureAndHold;
        }
    }
    pub(crate) const fn draft_active(&self) -> bool {
        self.drawing || self.awaiting
    }

    pub(crate) fn player_feedback(&self) -> Option<&str> {
        self.error.as_deref().or(self.feedback.as_deref())
    }

    pub(crate) fn open(&mut self, state: &GameState, source: FrontLineOrderId) {
        self.source = Some(source);
        self.error = None;
        self.feedback = None;
        self.awaiting = false;
        self.preview = None;
        self.allow_handoff = false;
        self.handoffs.clear();
        if let Some(objective) = state.objective_for_source(source)
            && objective.phase != FrontLineObjectivePhase::Cleared
        {
            self.source = Some(objective.source);
            self.spec = objective.objective;
            self.target = Some(objective.objective.target);
            self.drawing = false;
        } else {
            self.spec = FrontLineObjectiveSpec::default();
            self.target = None;
            self.drawing = true;
        }
        self.dirty = true;
    }

    fn edit(&mut self, state: &GameState) {
        self.drawing = true;
        self.allow_handoff = false;
        self.refresh(state);
    }

    fn pick(&mut self, state: &GameState, target: Option<MicroHexCoord>) {
        self.target = target;
        self.allow_handoff = false;
        self.refresh(state);
    }

    /// Only explicit draft edits refresh this passive proposal. Confirm submits the
    /// exact displayed snapshot so concurrent edits receive useful stale feedback.
    fn refresh(&mut self, state: &GameState) {
        self.preview = None;
        self.handoffs.clear();
        self.error = None;
        self.feedback = None;
        self.dirty = true;
        let Some(target) = self.target else {
            return;
        };
        self.spec.target = target;
        let Some(line) = self
            .source
            .and_then(|source| state.front_line_order(source))
        else {
            self.error = Some("The source frontline no longer exists.".into());
            return;
        };
        let mut request = FrontLineObjectiveRequest {
            issuing_faction: line.owning_faction(),
            source: line.id(),
            execution_source: state
                .objective_for_source(line.id())
                .filter(|objective| {
                    objective.phase != FrontLineObjectivePhase::Cleared
                        && objective.execution_source != objective.source
                })
                .map(|objective| objective.execution_source),
            objective: self.spec,
            relocation_handoffs: Vec::new(),
            offensive_handoff: None,
        };
        // At most relocation + offensive handoff + final validation. No route search.
        for _ in 0..3 {
            match state.preview_frontline_objective(request.clone()) {
                Ok(preview) => {
                    self.preview = Some(preview);
                    return;
                }
                Err(FrontLineObjectiveRejection::RelocationHandoffRequired(ids)) => {
                    self.handoffs.push_str(&format!("Relocations {:?}\n", ids));
                    if self.allow_handoff {
                        request.relocation_handoffs = ids;
                    } else {
                        self.error =
                            Some("Review the listed ownership, then Allow handoff.".into());
                        return;
                    }
                }
                Err(FrontLineObjectiveRejection::OffensiveHandoffRequired(id, revision)) => {
                    self.handoffs
                        .push_str(&format!("Offensive plan {id}, revision {revision}\n"));
                    if self.allow_handoff {
                        request.offensive_handoff = Some((id, revision));
                    } else {
                        self.error =
                            Some("Review the listed ownership, then Allow handoff.".into());
                        return;
                    }
                }
                Err(reason) => {
                    self.error = Some(reason.to_string());
                    return;
                }
            }
        }
    }

    fn confirm(&mut self, queue: &mut CommandQueue, feedback_revision: u64) {
        if self.awaiting || !self.drawing {
            return;
        }
        if let Some(preview) = self.preview.clone() {
            queue.push(GameCommand::SetFrontLineObjective {
                preview: Box::new(preview),
            });
            self.awaiting = true;
            self.feedback_revision = feedback_revision;
            self.dirty = true;
        }
    }

    fn cancel_draft(&mut self, state: &GameState) {
        if let Some(source) = self.source {
            self.open(state, source);
        }
        self.drawing = false;
        self.preview = None;
        self.dirty = true;
    }
}

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
enum ObjectiveAction {
    Hold,
    Capture,
    Holders,
    SecureTime,
    Handoff,
    Refresh,
    Confirm,
    CancelDraft,
    Edit,
    Clear,
    Close,
}
impl ObjectiveAction {
    const ALL: [Self; 11] = [
        Self::Hold,
        Self::Capture,
        Self::Holders,
        Self::SecureTime,
        Self::Handoff,
        Self::Refresh,
        Self::Confirm,
        Self::CancelDraft,
        Self::Edit,
        Self::Clear,
        Self::Close,
    ];
    fn label(self, tool: &ObjectiveTool) -> String {
        match self {
            Self::Hold => "Hold".into(),
            Self::Capture => "Capture and Hold".into(),
            Self::Holders => format!("Holders: {}", tool.spec.minimum_holders),
            Self::SecureTime => format!(
                "Secure: {} min",
                tool.spec
                    .secure_ticks
                    .saturating_mul(ech_sim::MINUTES_PER_SIMULATION_TICK)
            ),
            Self::Handoff => if tool.allow_handoff {
                "Handoff allowed"
            } else {
                "Allow handoff"
            }
            .into(),
            Self::Refresh => "Refresh preview".into(),
            Self::Confirm => "Confirm objective".into(),
            Self::CancelDraft => "Cancel draft".into(),
            Self::Edit => "Edit objective".into(),
            Self::Clear => "Cancel objective".into(),
            Self::Close => "Deselect".into(),
        }
    }
}
#[derive(Component)]
struct ObjectivePanel;
#[derive(Component)]
struct ObjectiveActionLabel(ObjectiveAction);
#[derive(Component)]
struct ObjectiveDetailText;
#[derive(Component)]
struct ObjectiveMapLabel;

fn setup(mut commands: Commands, theme: Res<crate::ui_theme::OperationalUiTheme>) {
    commands.spawn((
        ObjectiveMapLabel,
        Text::new("OBJECTIVE"),
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(Color::srgb(1., 0.84, 0.15)),
        BackgroundColor(Color::srgba(0.035, 0.045, 0.055, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(5.), px(2.)),
            ..default()
        },
        Visibility::Hidden,
        GlobalZIndex(7),
        bevy::ui::FocusPolicy::Pass,
    ));
    commands
        .spawn((
            ObjectivePanel,
            crate::hud::HudPanel::Objective,
            Name::new("Frontline objective contextual controls"),
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            Node {
                position_type: PositionType::Absolute,
                left: px(404.),
                bottom: px(12.),
                width: px(424.),
                height: px(228.),
                padding: UiRect::all(px(10.)),
                column_gap: px(8.),
                row_gap: px(7.),
                flex_wrap: FlexWrap::Wrap,
                align_content: AlignContent::FlexStart,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme.panel_background),
            Visibility::Hidden,
            ScrollPosition::default(),
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("POINT OBJECTIVE"),
                TextFont {
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                Node {
                    width: percent(100.),
                    height: px(24.),
                    ..default()
                },
                TextColor(theme.accent),
            ));
            for action in ObjectiveAction::ALL {
                root.spawn((
                    Button,
                    action,
                    crate::ui_theme::UiButtonEnabled(true),
                    Node {
                        width: px(192.),
                        height: px(31.),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_children(|button| {
                    button.spawn((
                        ObjectiveActionLabel(action),
                        Text::new(action.label(&ObjectiveTool::default())),
                        TextFont {
                            font_size: FontSize::Px(14.),
                            ..default()
                        },
                        TextColor(theme.text),
                    ));
                });
            }
            root.spawn((
                ObjectiveDetailText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    width: percent(100.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_panel(
    tool: Res<ObjectiveTool>,
    toolbar: Res<ToolbarState>,
    simulation: Res<SimulationResource>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    hud: Option<Res<crate::hud::HudLayout>>,
    mut roots: Query<
        (&mut Visibility, &mut Node),
        (With<ObjectivePanel>, Without<ObjectiveAction>),
    >,
    mut actions: Query<
        (
            &ObjectiveAction,
            &Interaction,
            &mut Node,
            &mut crate::ui_theme::UiButtonEnabled,
            &mut BackgroundColor,
        ),
        Without<ObjectivePanel>,
    >,
    mut labels: Query<(&ObjectiveActionLabel, &mut Text)>,
    mut details: Query<&mut Text, (With<ObjectiveDetailText>, Without<ObjectiveActionLabel>)>,
) {
    let visible = toolbar.context() == ToolbarContext::FrontLineObjective;
    if let Ok((mut visibility, mut node)) = roots.single_mut() {
        *visibility = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Ok(window) = windows.single() {
            let ui = crate::ui_theme::UiScaleContext::from_window(window, scale.0);
            node.left = px(404_f32.min((ui.logical_size().x - 436.).max(12.)));
        }
    }
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Objective))
    {
        return;
    }
    if hud.is_some() {
        for mut detail in &mut details {
            detail.set_if_neq(Text::new(tool.inspector.clone()));
        }
    }
    let selected = tool
        .source
        .and_then(|s| simulation.state().objective_for_source(s))
        .is_some_and(|o| o.phase != FrontLineObjectivePhase::Cleared);
    for (action, interaction, mut node, mut enabled, mut color) in &mut actions {
        if let Some(rect) = hud
            .as_deref()
            .and_then(|hud| hud.rect(crate::hud::HudPanel::Objective))
        {
            node.width = px(((rect.width() - 28.0) * 0.5).max(140.0));
            node.flex_shrink = 0.0;
        }
        let shown = match action {
            ObjectiveAction::Close => !tool.drawing,
            ObjectiveAction::Edit | ObjectiveAction::Clear => !tool.drawing && selected,
            _ => tool.drawing,
        };
        node.display = if shown { Display::Flex } else { Display::None };
        enabled.0 = !tool.awaiting
            && match action {
                ObjectiveAction::Confirm => tool.preview.is_some(),
                ObjectiveAction::Handoff => !tool.handoffs.is_empty(),
                _ => true,
            };
        let chosen = matches!(action, ObjectiveAction::Hold)
            && tool.spec.mode == FrontLineObjectiveMode::Hold
            || matches!(action, ObjectiveAction::Capture)
                && tool.spec.mode == FrontLineObjectiveMode::CaptureAndHold
            || matches!(action, ObjectiveAction::Handoff) && tool.allow_handoff;
        color.set_if_neq(BackgroundColor(theme.button_color(
            *interaction,
            enabled.0,
            chosen,
        )));
    }
    for (action, mut label) in &mut labels {
        let chosen = matches!(
            (action.0, tool.spec.mode),
            (ObjectiveAction::Hold, FrontLineObjectiveMode::Hold)
                | (
                    ObjectiveAction::Capture,
                    FrontLineObjectiveMode::CaptureAndHold
                )
        );
        let mut text = action.0.label(&tool);
        if chosen {
            text.insert_str(0, "• ");
        }
        if label.as_str() != text {
            **label = text;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn buttons(
    interactions: Query<
        (
            &Interaction,
            &ObjectiveAction,
            &crate::ui_theme::UiButtonEnabled,
        ),
        Changed<Interaction>,
    >,
    simulation: Res<SimulationResource>,
    mut tool: ResMut<ObjectiveTool>,
    mut queue: ResMut<CommandQueue>,
    outcome: Res<CommandOutcome>,
    mut toolbar: ResMut<ToolbarState>,
    mut map_tool: ResMut<ActiveMapTool>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    if toolbar.context() != ToolbarContext::FrontLineObjective {
        return;
    }
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Objective))
    {
        return;
    }
    for (interaction, action, enabled) in &interactions {
        if *interaction != Interaction::Pressed || !enabled.0 {
            continue;
        }
        match action {
            ObjectiveAction::Hold | ObjectiveAction::Capture => {
                tool.spec.mode = if *action == ObjectiveAction::Hold {
                    FrontLineObjectiveMode::Hold
                } else {
                    FrontLineObjectiveMode::CaptureAndHold
                };
                tool.allow_handoff = false;
                tool.refresh(simulation.state());
            }
            ObjectiveAction::Holders => {
                tool.spec.minimum_holders = tool.spec.minimum_holders % 4 + 1;
                tool.allow_handoff = false;
                tool.refresh(simulation.state());
            }
            ObjectiveAction::SecureTime => {
                tool.spec.secure_ticks = match tool.spec.secure_ticks {
                    0 => 4,
                    4 => 16,
                    _ => 0,
                };
                tool.allow_handoff = false;
                tool.refresh(simulation.state());
            }
            ObjectiveAction::Handoff => {
                tool.allow_handoff = !tool.allow_handoff;
                tool.refresh(simulation.state());
            }
            ObjectiveAction::Refresh => {
                tool.allow_handoff = false;
                tool.refresh(simulation.state());
            }
            ObjectiveAction::Confirm => tool.confirm(&mut queue, outcome.objective_revision),
            ObjectiveAction::CancelDraft => {
                tool.cancel_draft(simulation.state());
                if tool
                    .source
                    .and_then(|source| simulation.state().objective_for_source(source))
                    .is_none()
                {
                    toolbar.activate(ToolbarContext::FrontLineSelection);
                }
            }
            ObjectiveAction::Edit => tool.edit(simulation.state()),
            ObjectiveAction::Clear => {
                if let Some(objective) = tool
                    .source
                    .and_then(|source| simulation.state().objective_for_source(source))
                {
                    queue.push(GameCommand::ClearFrontLineObjective {
                        issuing_faction: objective.faction,
                        source: objective.source,
                        expected_revision: objective.revision,
                    });
                    tool.awaiting = true;
                    tool.feedback_revision = outcome.objective_revision;
                    tool.dirty = true;
                }
            }
            ObjectiveAction::Close => {
                tool.cancel_draft(simulation.state());
                toolbar.activate(ToolbarContext::FrontLineSelection);
            }
        }
        *map_tool = if tool.drawing {
            ActiveMapTool::ObjectivePick
        } else {
            ActiveMapTool::None
        };
    }
}

fn keyboard(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tool: ResMut<ObjectiveTool>,
    simulation: Res<SimulationResource>,
    mut toolbar: ResMut<ToolbarState>,
    mut map_tool: ResMut<ActiveMapTool>,
    capture: Res<crate::ui_theme::UiInputCapture>,
) {
    if toolbar.context() == ToolbarContext::FrontLineObjective
        && !capture.keyboard_focused()
        && keyboard.just_pressed(KeyCode::Escape)
        && !tool.awaiting
    {
        let was_drawing = tool.drawing;
        tool.cancel_draft(simulation.state());
        if !was_drawing
            || tool
                .source
                .and_then(|source| simulation.state().objective_for_source(source))
                .is_none()
        {
            toolbar.activate(ToolbarContext::FrontLineSelection);
        }
        *map_tool = ActiveMapTool::None;
    }
}

fn target_description(
    imported: &crate::session::ImportedTerrain,
    target: MicroHexCoord,
    named: Option<&ech_sim::NamedObjectiveBinding>,
) -> String {
    let mut text = format!("Microhex ({},{})", target.q(), target.r());
    if let Some(data) = &imported.0
        && let Some(cell) = data.cells.get(&target)
    {
        text.push_str(&format!("\nLoaded global ID {}", cell.global_id));
        let named = named.filter(|binding| {
            binding.target == target && binding.target_global_id == cell.global_id
        });
        if let Some(binding) = named {
            text.push_str(&format!(
                "\nNamed target: {} [{}]",
                binding.name, binding.place_id
            ));
        }
        if named.is_none()
            && let Some(places) = data
                .candidate_data
                .as_ref()
                .and_then(|data| data.places.as_ref())
        {
            if let Some(place) = places.city_for_cell(cell.global_id) {
                text.push_str(&format!("\n{} [{}]", place.name, place.id));
            } else if let Some(place) = places.lake_for_cell(cell.global_id) {
                text.push_str(&format!("\n{} [{}]", place.name, place.id));
            }
        }
    }
    text.push_str("\nExact scope: this one loaded cell.");
    text
}

fn maintain(
    simulation: Res<SimulationResource>,
    imported: Res<crate::session::ImportedTerrain>,
    named: Option<Res<crate::session::V3PlayablePresentation>>,
    outcome: Res<CommandOutcome>,
    mut tool: ResMut<ObjectiveTool>,
    mut map_tool: ResMut<ActiveMapTool>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    if tool.awaiting && outcome.objective_revision != tool.feedback_revision {
        tool.awaiting = false;
        match &outcome.objective_result {
            Some(Ok(
                result @ (FrontLineObjectiveCommandResult::Updated { source, revision }
                | FrontLineObjectiveCommandResult::Cleared { source, revision }),
            )) => {
                tool.open(simulation.state(), *source);
                tool.drawing = false;
                let action = if matches!(result, FrontLineObjectiveCommandResult::Updated { .. }) {
                    "objective"
                } else {
                    "cancellation"
                };
                tool.feedback = Some(format!("Accepted {action} revision {revision}."));
                *map_tool = ActiveMapTool::None;
            }
            Some(Ok(FrontLineObjectiveCommandResult::Rejected(reason))) => {
                tool.error = Some(reason.to_string());
                tool.preview = None;
            }
            Some(Err(_)) => {
                tool.error =
                    Some("Rejected: this faction is outside your command authority.".into());
                tool.preview = None;
            }
            None => {}
        }
        tool.dirty = true;
    }
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Objective))
    {
        if !tool.dirty {
            tool.dirty = true;
        }
        return;
    }
    if !tool.dirty && !simulation.is_changed() {
        return;
    }
    tool.dirty = false;
    let Some(source) = tool.source else {
        return;
    };
    let state = simulation.state();
    if state
        .front_line_order(source)
        .is_some_and(|line| !simulation.can_command_faction(line.owning_faction()))
    {
        tool.inspector = "Objective intentions are outside your command scope.".into();
        return;
    }
    let owner = state
        .front_line_order(source)
        .and_then(|line| state.oob().formation(line.commanding_formation()))
        .map_or_else(
            || "Source unavailable".to_owned(),
            |record| record.technical_label().to_owned(),
        );
    let objective = state.objective_for_source(source);
    let mut text = format!("{owner}\n");
    if tool.drawing {
        text.push_str("Draft · confirm to submit this formation's order.\n");
    } else if let Some(order) = objective {
        text.push_str(&format!(
            "{}\nHolders {}/{} | progress {} min\n",
            objective_status(state, order),
            order.holders.len(),
            order.objective.minimum_holders,
            order
                .secure_progress
                .saturating_mul(ech_sim::MINUTES_PER_SIMULATION_TICK)
        ));
    }
    text.push('\n');
    if let Some(target) = tool.target {
        if tool
            .target_metadata
            .as_ref()
            .is_none_or(|(cached, _)| *cached != target)
        {
            tool.target_metadata = Some((
                target,
                target_description(
                    &imported,
                    target,
                    named.as_deref().and_then(|cache| cache.0.as_ref()),
                ),
            ));
        }
        if let Some((_, metadata)) = &tool.target_metadata {
            text.push_str(metadata);
        }
    } else {
        text.push_str("Click one loaded microhex to resolve the target.");
    }
    text.push_str(&format!(
        "\n\n{}\nMinimum physical combat holders: {}\nSecure continuously: {} min\n",
        if tool.spec.mode == FrontLineObjectiveMode::Hold {
            "Hold friendly territory"
        } else {
            "Capture and Hold"
        },
        tool.spec.minimum_holders,
        tool.spec
            .secure_ticks
            .saturating_mul(ech_sim::MINUTES_PER_SIMULATION_TICK)
    ));
    if tool.drawing {
        if let Some(preview) = &tool.preview {
            text.push_str(&format!(
                "Execution   {}\n{} available battalions\n",
                state
                    .front_line_order(preview.execution_source)
                    .and_then(|line| state.oob().formation(line.commanding_formation()))
                    .map_or("Unavailable", |f| f.technical_label()),
                preview.participants.len()
            ));
        }
        if !tool.handoffs.is_empty() {
            text.push_str(&format!(
                "\nOwnership to replace on admission:\n{}",
                tool.handoffs
            ));
        }
        if tool.allow_handoff {
            text.push_str("Handoff consent applies only to this proposal.\n");
        }
    } else if let Some(objective) = objective {
        let available = objective
            .participants
            .iter()
            .filter(|id| {
                !objective.released.contains(id)
                    && state
                        .unit(**id)
                        .is_some_and(ech_sim::Unit::is_organised_combat_unit)
            })
            .count();
        text.push_str(&format!(
            "\nAvailable {} | unavailable {}\nAssigned {} | released {}\n",
            available,
            objective.participants.len().saturating_sub(available),
            objective.assigned_holders.len(),
            objective.released.len()
        ));
        if objective.execution_source != objective.source {
            let executor = state.oob().formation(objective.execution_owner).map_or(
                "Unavailable execution owner",
                ech_sim::FormationRecord::technical_label,
            );
            text.push_str(&format!("Delegated to {executor}\n"));
        }
    }
    if let Some(error) = &tool.error {
        text.push_str(&format!("\n{error}\n"));
    }
    if let Some(feedback) = &tool.feedback {
        text.push_str(&format!("\n{feedback}\n"));
    }
    if tool.awaiting {
        text.push_str("\nAwaiting authoritative admission.\n");
    }
    tool.inspector = text;
}

pub(crate) fn objective_status(
    state: &GameState,
    objective: &ech_sim::FrontLineObjective,
) -> &'static str {
    use ech_sim::{FrontLineObjectiveStatus as Status, FrontLineObjectiveWaitReason as Reason};
    if objective.status == Status::Waiting(Reason::Contested) {
        return "Contested - continuous securing progress resets";
    }
    if objective.phase == FrontLineObjectivePhase::Holding
        && objective.status != Status::Suspended
        && state.control_at(objective.objective.target)
            != Some(ech_sim::TerritorialControl::Controlled(objective.faction))
    {
        return "Lost - the objective is no longer friendly";
    }
    match objective.status {
        Status::Capturing => "Capturing - ordinary movement and combat",
        Status::Securing => "Securing - continuous holder requirement",
        Status::Secured => "Held - holder requirement satisfied",
        Status::Suspended => objective.hold_blocked.map_or(
            "Suspended - review source and ownership",
            waiting_description,
        ),
        Status::Cleared if objective.hold_blocked == Some(Reason::SourceDeleted) => {
            "Cancelled - source frontline was deleted"
        }
        Status::Cleared => "Cancelled - objective ownership released",
        Status::Waiting(reason) => waiting_description(reason),
    }
}

fn waiting_description(reason: ech_sim::FrontLineObjectiveWaitReason) -> &'static str {
    use ech_sim::FrontLineObjectiveWaitReason as Reason;
    match reason {
        Reason::Contested => "Contested - continuous securing progress resets",
        Reason::InsufficientHolders | Reason::NoEligibleSnapshotHolder | Reason::NoEligibleUnit => {
            "Waiting for eligible combat holders"
        }
        Reason::DonorWouldOpenGap => "No safe donor: required frontage would be left empty",
        Reason::RouteUnavailableWithinBudget => "No route within the current local search budget",
        Reason::ManualOverride => "Waiting - participants have manual orders",
        Reason::RelocationOwnership => "Waiting - relocation still owns these participants",
        Reason::CapacityRestriction => "Waiting - objective capacity is unavailable",
        Reason::RetryBackoff => "Waiting for the next bounded reconsideration",
        Reason::RetryLimit => "Waiting - local retry limit reached; review objective",
        Reason::SourceUnresolved => "Waiting - frontline responsibility is unresolved",
        Reason::SourceDeleted => "Suspended - source frontline was deleted",
        Reason::MembershipChanged => "Waiting - source membership changed",
        Reason::OutsideLocalScope => "Waiting - target is outside the local frontline scope",
        Reason::HostileObjective => "Lost - Hold cannot attack hostile territory",
        Reason::DefenceDisabled => "Waiting - defensive execution is disabled",
        Reason::OffensivePending => "Waiting for the existing offensive executor",
        Reason::InsufficientAttackStrength => "Waiting - estimated attack strength is insufficient",
        Reason::FailedContact => "Stopped - unsuccessful contact requires deliberate reactivation",
        Reason::OperationConflict => "Waiting - another operation owns this execution scope",
    }
}

#[derive(SystemParam)]
struct PointerContext<'w> {
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    tool: ResMut<'w, ObjectiveTool>,
    capture: ResMut<'w, crate::frontline::FrontLinePointerCapture>,
    toolbar: ResMut<'w, ToolbarState>,
    map_tool: ResMut<'w, ActiveMapTool>,
    selection: ResMut<'w, crate::selection::MapSelection>,
    formations: ResMut<'w, crate::operational_ui::FormationSelection>,
    inspector: ResMut<'w, crate::operational_ui::InspectorState>,
    frontline: ResMut<'w, crate::frontline::FrontLineToolState>,
    micro_hover: Option<Res<'w, crate::units::micro_stacks::MicroCounterHover>>,
    formation_hover: Option<Res<'w, crate::formation_overview_ui::FormationCounterHover>>,
    macro_hover: Option<Res<'w, crate::macro_overview_ui::MacroCounterHover>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn pointer(
    mouse: Res<ButtonInput<MouseButton>>,
    simulation: Res<SimulationResource>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    scale: Res<UiScale>,
    panel: Res<crate::oob_panel::OobPanelState>,
    toolbar_capture: Res<crate::toolbar::ToolbarPointerCapture>,
    stack: Res<crate::selection::StackTrayState>,
    cards: Res<crate::command_cards::CorpsCommandCardPointerCapture>,
    relocation: Res<crate::relocation::RelocationUi>,
    surfaces: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
            &Node,
            Option<&bevy::ui::CalculatedClip>,
        ),
        (
            With<crate::ui_theme::UiPointerSurface>,
            Without<crate::units::CounterIdentityLabel>,
            Without<crate::formation_overview_ui::FormationCounter>,
            Without<crate::macro_overview_ui::MacroCounter>,
        ),
    >,
    mut context: PointerContext,
) {
    let drafting =
        context.toolbar.context() == ToolbarContext::FrontLineObjective && context.tool.drawing;
    if relocation.blocks_map_orders() || (*context.map_tool != ActiveMapTool::None && !drafting) {
        return;
    }
    if drafting {
        context.capture.consume_objective_pointer();
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.cursor_position();
    let ui = crate::ui_theme::UiScaleContext::from_window(window, scale.0);
    if context.hud.as_deref().map_or_else(
        || crate::operational_ui::cursor_over_operational_ui(cursor, &panel, ui),
        |hud| crate::ui_theme::hud_blocks_pointer(hud, cursor, ui),
    ) || toolbar_capture.blocks_map_pointer()
        || stack.blocks_map_pointer(cursor, ui)
        || cards.blocks_map_pointer()
        || !mouse.just_pressed(MouseButton::Left)
    {
        return;
    }
    if !drafting
        && (context
            .micro_hover
            .as_deref()
            .is_some_and(|hover| hover.target.is_some())
            || context
                .formation_hover
                .as_deref()
                .is_some_and(|hover| hover.target.is_some())
            || context
                .macro_hover
                .as_deref()
                .is_some_and(|hover| hover.target.is_some()))
    {
        return;
    }
    if drafting {
        if !context.tool.awaiting {
            // The geographical intent is the terrain under this pointer, not
            // the occupied anchor represented by a counter drawn over it.
            if window.physical_cursor_position().is_some_and(|point| {
                surfaces
                    .iter()
                    .any(|(node, transform, visible, inherited, layout, clip)| {
                        *visible != Visibility::Hidden
                            && inherited.get()
                            && layout.display != Display::None
                            && crate::ui_theme::ui_node_contains_point(node, transform, clip, point)
                    })
            }) {
                return;
            }
            let target =
                cursor
                    .zip(cameras.single().ok())
                    .and_then(|(cursor, (camera, transform))| {
                        camera
                            .viewport_to_world(transform, cursor)
                            .ok()
                            .and_then(|ray| {
                                crate::picking::pick_visible_micro_hex(
                                    ray.origin,
                                    *ray.direction,
                                    &simulation,
                                )
                            })
                    });
            context.tool.pick(simulation.state(), target);
        }
        return;
    }
    // Only the already-selected source's point marker is a map hit target.
    // This bounded lookup never scans world objectives or reveals enemy intent.
    let source = if context.toolbar.context() == ToolbarContext::FrontLineObjective {
        context.tool.source
    } else {
        context.frontline.selected_order()
    };
    let Some(objective) = source.and_then(|s| simulation.state().objective_for_source(s)) else {
        return;
    };
    if objective.phase != FrontLineObjectivePhase::Cleared
        && simulation.can_command_faction(objective.faction)
        && let (Some(cursor), Ok((camera, transform))) = (cursor, cameras.single())
        && marker_hit(
            simulation.state(),
            objective.objective.target,
            camera,
            transform,
            cursor,
        )
    {
        context.tool.open(simulation.state(), objective.source);
        context.formations.select(objective.owner);
        context.inspector.focus_formation();
        context.selection.clear_units();
        context.frontline.select_order(Some(objective.source));
        context.toolbar.activate(ToolbarContext::FrontLineObjective);
        context.capture.consume_objective_pointer();
    }
}

/// Match the visible diamond edges, preserving ordinary unit clicks at its centre.
fn marker_hit(
    state: &GameState,
    target: MicroHexCoord,
    camera: &Camera,
    transform: &GlobalTransform,
    cursor: Vec2,
) -> bool {
    let Some(center) = crate::offensive::world_cell(state, target).map(|p| p + Vec3::Y * 0.1)
    else {
        return false;
    };
    let corners = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z].map(|axis| {
        camera
            .world_to_viewport(transform, center + axis * 0.72)
            .ok()
    });
    (0..4).any(|index| {
        let (Some(a), Some(b)) = (corners[index], corners[(index + 1) % 4]) else {
            return false;
        };
        let direction = b - a;
        let length = direction.length_squared();
        length > 0.
            && cursor.distance(a + direction * ((cursor - a).dot(direction) / length).clamp(0., 1.))
                <= 6.
    })
}

#[derive(Component)]
struct ObjectiveMesh;

#[derive(Default, Resource)]
struct ObjectiveMarker {
    layer: ManagedMeshLayer,
    material: Option<Handle<StandardMaterial>>,
    stamp: Option<(FrontLineOrderId, MicroHexCoord, bool, u64, u64)>,
}

fn presentation_target(
    simulation: &SimulationResource,
    tool: &ObjectiveTool,
    toolbar: &ToolbarState,
    frontline: &crate::frontline::FrontLineToolState,
) -> Option<(FrontLineOrderId, MicroHexCoord, bool)> {
    let (source, target, draft) = if toolbar.context() == ToolbarContext::FrontLineObjective {
        (tool.source?, tool.target?, tool.drawing)
    } else {
        let objective = simulation
            .state()
            .objective_for_source(frontline.selected_order()?)?;
        if objective.phase == FrontLineObjectivePhase::Cleared {
            return None;
        }
        (objective.source, objective.objective.target, false)
    };
    let line = simulation.state().front_line_order(source)?;
    simulation
        .can_command_faction(line.owning_faction())
        .then_some((source, target, draft))
}

fn project_marker_label(
    simulation: Res<SimulationResource>,
    tool: Res<ObjectiveTool>,
    toolbar: Res<ToolbarState>,
    frontline: Res<crate::frontline::FrontLineToolState>,
    scale: Res<UiScale>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut labels: Query<(&mut Node, &mut Visibility), With<ObjectiveMapLabel>>,
) {
    let target =
        presentation_target(&simulation, &tool, &toolbar, &frontline).map(|(_, target, _)| target);
    let point = target
        .and_then(|target| crate::offensive::world_cell(simulation.state(), target))
        .and_then(|position| {
            cameras
                .single()
                .ok()
                .and_then(|(camera, transform)| camera.world_to_viewport(transform, position).ok())
        });
    for (mut node, mut visibility) in &mut labels {
        if let Some(point) = point {
            node.left = px(point.x / scale.0 - 42.);
            node.top = px(point.y / scale.0 - 52.);
            *visibility = Visibility::Visible;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn render_marker(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    tool: Res<ObjectiveTool>,
    toolbar: Res<ToolbarState>,
    frontline: Res<crate::frontline::FrontLineToolState>,
    mut marker: ResMut<ObjectiveMarker>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let state = simulation.state();
    let selected = presentation_target(&simulation, &tool, &toolbar, &frontline);
    let stamp = selected.and_then(|(source, target, draft)| {
        let order = state.front_line_order(source)?;
        let generation = state
            .last_committed_front_line_presentation(source)
            .map_or(0, |(_, generation, _)| generation);
        Some((source, target, draft, order.revision(), generation))
    });
    if stamp == marker.stamp {
        return;
    }
    marker.stamp = stamp;
    let mut geometry = MeshData::default();
    if let Some((source, target, draft, _, _)) = stamp
        && let Some(position) = crate::offensive::world_cell(state, target)
    {
        crate::offensive::diamond(&mut geometry, position + Vec3::Y * 0.1, 0.72, draft);
        // Display-only link to the nearest edge in the last complete source
        // generation. Pending/unresolved geometry never authorises an order.
        if let Some((_, _, committed)) = state.last_committed_front_line_presentation(source)
            && let Some(edge) = committed.edges().and_then(|edges| {
                edges.iter().min_by_key(|edge| {
                    (
                        edge.friendly().distance_to(target),
                        edge.friendly(),
                        edge.opposing(),
                    )
                })
            })
            && let (Some(a), Some(b)) = (
                crate::offensive::world_cell(state, edge.friendly()),
                crate::offensive::world_cell(state, edge.opposing()),
            )
        {
            let anchor = (a + b) * 0.5;
            let height = anchor.y.max(position.y) + 0.18;
            let from = Vec3::new(anchor.x, height, anchor.z);
            let to = Vec3::new(position.x, height, position.z);
            for index in 0..16 {
                crate::offensive::ribbon(
                    &mut geometry,
                    from.lerp(to, index as f32 / 16.),
                    from.lerp(to, (index as f32 + 0.45) / 16.),
                    0.045,
                );
            }
        }
    }
    let material = marker
        .material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(1., 0.84, 0.15),
                unlit: true,
                ..default()
            })
        })
        .clone();
    match marker
        .layer
        .apply(GeneratedGeometry::from_mesh_data(geometry), &mut meshes)
    {
        ManagedMeshChange::Spawn(mesh) => {
            let entity = commands
                .spawn((
                    Name::new("Selected frontline objective"),
                    ObjectiveMesh,
                    Mesh3d(mesh),
                    bevy::light::NotShadowCaster,
                    MeshMaterial3d(material),
                    Transform::default(),
                    Visibility::Visible,
                ))
                .id();
            marker.layer.set_entity(entity);
        }
        ManagedMeshChange::Show(entity) => {
            commands.entity(entity).insert(Visibility::Visible);
        }
        ManagedMeshChange::Hide(entity) => {
            commands.entity(entity).insert(Visibility::Hidden);
        }
        ManagedMeshChange::None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the existing external Northern Italy V3 package; run explicitly"]
    fn v3_playable_objective_inspector_uses_exact_named_binding_only() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../map-generation/output/northern-italy-v3");
        let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
        let binding = ech_sim::v3_playable_objective(&imported).unwrap();
        let terrain = crate::session::ImportedTerrain(Some(imported));
        let exact = target_description(&terrain, binding.target, Some(&binding));
        assert!(exact.contains("Microhex (1,-5)"));
        assert!(exact.contains("Loaded global ID 9609489"));
        assert!(exact.contains("Named target: Piacenza [geonames:3171058]"));
        assert!(exact.contains("Exact scope: this one loaded cell."));
        let nearby = target_description(
            &terrain,
            ech_sim::V3_PLAYABLE_CAPTURE_TARGET,
            Some(&binding),
        );
        assert!(!nearby.contains("Named target: Piacenza"));
        assert!(nearby.contains("Exact scope: this one loaded cell."));
    }

    fn fixture() -> ech_sim::ObjectiveEncounter {
        ech_sim::build_objective_encounter(
            ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn objective_inspector_preserves_specific_lifecycle_reason_after_control_loss() {
        let demo = fixture();
        // A retained presentation record may outlive resolved responsibility.
        // Formatting it must preserve the reason without changing gameplay.
        let mut objective = demo
            .state
            .objective_for_source(demo.opponent_source)
            .unwrap()
            .clone();
        objective.faction = ech_sim::FactionId::SideA;
        objective.phase = FrontLineObjectivePhase::Holding;
        objective.status = ech_sim::FrontLineObjectiveStatus::Suspended;
        objective.hold_blocked = Some(ech_sim::FrontLineObjectiveWaitReason::SourceUnresolved);
        let before = demo.state.clone();
        assert_eq!(
            objective_status(&demo.state, &objective),
            "Waiting - frontline responsibility is unresolved"
        );
        objective.phase = FrontLineObjectivePhase::Cleared;
        objective.status = ech_sim::FrontLineObjectiveStatus::Cleared;
        objective.hold_blocked = Some(ech_sim::FrontLineObjectiveWaitReason::SourceDeleted);
        assert_eq!(
            objective_status(&demo.state, &objective),
            "Cancelled - source frontline was deleted"
        );
        assert_eq!(demo.state, before);
    }

    #[test]
    fn objective_draft_cancel_is_local_and_confirm_uses_exact_admitted_snapshot() {
        let mut demo = fixture();
        let before = demo.state.clone();
        let mut tool = ObjectiveTool::default();
        let mut queue = CommandQueue::default();
        tool.open(&demo.state, demo.player_source);
        tool.pick(&demo.state, Some(demo.hold_target));
        assert!(tool.preview.is_some(), "{:?}", tool.error);
        assert!(queue.is_empty());
        tool.cancel_draft(&demo.state);
        assert_eq!(demo.state, before);
        tool.open(&demo.state, demo.player_source);
        tool.pick(&demo.state, Some(demo.hold_target));
        tool.confirm(&mut queue, 0);
        let commands = queue.drain();
        assert_eq!(commands.len(), 1);
        assert!(matches!(
            demo.state
                .apply_faction_command(ech_sim::FactionId::SideA, &commands[0])
                .unwrap(),
            ech_sim::CommandResult::FrontLineObjective(
                FrontLineObjectiveCommandResult::Updated { .. }
            )
        ));
        assert_eq!(
            demo.state
                .objective_for_source(demo.player_source)
                .unwrap()
                .objective
                .target,
            demo.hold_target
        );
    }

    #[test]
    fn objective_preview_requires_explicit_capture_for_hostile_target() {
        let demo = fixture();
        let before = demo.state.clone();
        let mut tool = ObjectiveTool::default();
        tool.open(&demo.state, demo.player_source);
        tool.pick(&demo.state, Some(demo.capture_target));
        assert!(tool.preview.is_none());
        assert!(tool.error.as_deref().unwrap().contains("Capture and Hold"));
        tool.spec.mode = FrontLineObjectiveMode::CaptureAndHold;
        tool.refresh(&demo.state);
        assert!(tool.preview.is_some(), "{:?}", tool.error);
        assert_eq!(demo.state, before);
    }

    #[test]
    fn objective_occupied_target_ray_resolves_exact_geography_without_hover_or_orders() {
        let demo = fixture();
        let simulation =
            SimulationResource::for_player(demo.state.clone(), ech_sim::FactionId::SideA);
        let target = demo.capture_target;
        assert!(demo.state.units().any(|unit| unit.position() == target));
        // A counter captures ordinary map hover. Objective drafting must still
        // resolve the terrain ray, retaining the selected formation/source.
        let selection = crate::selection::MapSelection::default();
        assert_eq!(selection.hovered(), None);
        let mut formations = crate::operational_ui::FormationSelection::default();
        formations.select(demo.player_formation);
        let mut line = crate::frontline::FrontLineToolState::default();
        line.select_order(Some(demo.player_source));
        let before = demo.state.clone();
        let center = crate::offensive::world_cell(&demo.state, target).unwrap();
        let resolved = crate::picking::pick_visible_micro_hex(
            center + Vec3::Y * 100.,
            Vec3::NEG_Y,
            &simulation,
        );
        assert_eq!(resolved, Some(target));
        let mut tool = ObjectiveTool::default();
        tool.open(&demo.state, demo.player_source);
        tool.spec.mode = FrontLineObjectiveMode::CaptureAndHold;
        tool.pick(&demo.state, resolved);
        assert_eq!(tool.target, Some(target));
        assert_eq!(tool.preview.unwrap().request.objective.target, target);
        assert_eq!(formations.selected(), Some(demo.player_formation));
        assert_eq!(line.selected_order(), Some(demo.player_source));
        assert!(CommandQueue::default().is_empty());
        assert_eq!(demo.state, before);
    }

    #[test]
    fn objective_stale_preview_rejects_without_releasing_new_manual_order() {
        let mut demo = fixture();
        let mut tool = ObjectiveTool::default();
        tool.open(&demo.state, demo.player_source);
        tool.pick(&demo.state, Some(demo.hold_target));
        let command = GameCommand::IssueGroupAreaAdvance {
            unit_ids: vec![ech_sim::UnitId::new(1004)],
            target: MicroHexCoord::new(-2, -4),
            append: false,
        };
        demo.state
            .apply_faction_command(ech_sim::FactionId::SideA, &command)
            .unwrap();
        let before = demo.state.clone();
        let mut queue = CommandQueue::default();
        tool.confirm(&mut queue, 0);
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(
            demo.state,
            ech_sim::FactionId::SideA,
        ))
        .insert_resource(queue)
        .init_resource::<CommandOutcome>()
        .init_resource::<crate::selection::ContextualOrderFeedback>()
        .add_systems(Update, crate::clock::apply_queued_commands);
        app.update();
        assert!(matches!(
            app.world().resource::<CommandOutcome>().result,
            Some(ech_sim::CommandResult::FrontLineObjective(
                FrontLineObjectiveCommandResult::Rejected(
                    FrontLineObjectiveRejection::StalePreview
                )
            ))
        ));
        let receipt = app
            .world()
            .resource::<crate::selection::ContextualOrderFeedback>();
        assert!(receipt.message().starts_with("Rejected"));
        assert!(
            receipt
                .message()
                .contains("Review a fresh objective proposal")
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn objective_authoring_requires_explicit_matching_formation_selection() {
        let demo = fixture();
        let mut formations = crate::operational_ui::FormationSelection::default();
        let mut line = crate::frontline::FrontLineToolState::default();
        line.select_order(Some(demo.player_source));
        assert!(source_for_context(&demo.state, &formations, &line).is_err());
        formations.select(demo.player_formation);
        assert_eq!(
            source_for_context(&demo.state, &formations, &line),
            Ok(demo.player_source)
        );
        line.select_order(Some(demo.opponent_source));
        assert!(source_for_context(&demo.state, &formations, &line).is_err());
    }

    #[test]
    fn objective_queue_retains_its_feedback_across_an_unrelated_command() {
        let demo = fixture();
        let mut tool = ObjectiveTool::default();
        tool.open(&demo.state, demo.player_source);
        tool.pick(&demo.state, Some(demo.hold_target));
        let mut queue = CommandQueue::default();
        tool.confirm(&mut queue, 0);
        queue.push(GameCommand::ClearMovementPlan {
            unit_id: ech_sim::UnitId::new(1090),
        });
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(
            demo.state,
            ech_sim::FactionId::SideA,
        ))
        .insert_resource(queue)
        .insert_resource(tool)
        .init_resource::<crate::session::ImportedTerrain>()
        .init_resource::<ActiveMapTool>()
        .init_resource::<CommandOutcome>()
        .add_systems(PreUpdate, crate::clock::apply_queued_commands)
        .add_systems(Update, maintain);
        app.update();
        let outcome = app.world().resource::<CommandOutcome>();
        assert!(matches!(
            outcome.objective_result,
            Some(Ok(FrontLineObjectiveCommandResult::Updated { .. }))
        ));
        assert_eq!(outcome.objective_revision, 1);
        assert!(!matches!(
            outcome.result,
            Some(ech_sim::CommandResult::FrontLineObjective(_))
        ));
        let tool = app.world().resource::<ObjectiveTool>();
        assert!(!tool.awaiting);
        assert_eq!(
            tool.feedback.as_deref(),
            Some("Accepted objective revision 1.")
        );
        assert!(tool.inspector.contains("Accepted objective revision 1."));
    }

    #[test]
    fn objective_enemy_preview_does_not_grant_player_authority() {
        let demo = fixture();
        let mut tool = ObjectiveTool::default();
        tool.open(&demo.state, demo.opponent_source);
        tool.edit(&demo.state);
        assert!(tool.preview.is_some(), "{:?}", tool.error);
        let before = demo.state.clone();
        let mut queue = CommandQueue::default();
        tool.confirm(&mut queue, 0);
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(
            demo.state,
            ech_sim::FactionId::SideA,
        ))
        .insert_resource(queue)
        .init_resource::<CommandOutcome>()
        .add_systems(PreUpdate, crate::clock::apply_queued_commands);
        app.update();
        assert!(matches!(
            app.world().resource::<CommandOutcome>().objective_result,
            Some(Err(_))
        ));
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
}
