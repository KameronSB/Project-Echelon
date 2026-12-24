//! Mouse-driven inspection and authoring. All execution intent crosses GameCommand.
use crate::generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData};
use crate::session::SessionAppExt;
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use crate::{
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
};
use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    DefensiveIntent, DefensivePolicy, DefensivePosture, FallbackAction, FallbackPhase,
    FrontLineOrderId, GameCommand, GameState, OffensiveReservePolicy,
};

const RIGHT: f32 = 12.0;
const TOP: f32 = 144.0;
const WIDTH: f32 = 380.0;
const HEIGHT: f32 = 624.0;
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DefensivePointerResolved;
pub(crate) struct DefensivePresentationPlugin;
pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use Action::*;
    let action = target.get::<Action>()?;
    Some(tip(
        match action {
            Toggle => "Show defensive orders and current coverage for this formation.",
            Hold => "Prioritise holding the assigned positions when defending.",
            Preserve => "Prioritise preserving the force when defence becomes costly.",
            AllowWithdrawal => "Permit controlled withdrawal under the displayed defensive policy.",
            Conservative | Balanced | Active => {
                "Set the response posture for this defensive order. Review the policy before execution."
            }
            NoReserve | Auto | Small | Standard | Strong => {
                "Adjust the defensive reserve. Setting aside more units reduces immediate line coverage."
            }
            Counter => "Change permission for local counterattacks under this defensive order.",
            Draw => "Draw a fallback route on friendly ground. Confirm the proposal to use it.",
            CurrentFallback => "Inspect the fallback positions for this command.",
            Coverage => "Inspect current coverage and gaps without moving any units.",
            Reconsider => "Ask the defence planner to reassess the current situation.",
            NextGap => "Inspect the next gap in the current defensive sector.",
            Confirm => {
                "Commit the proposed fallback after checking the line and controlled territory."
            }
            StopDrawing => "Discard the current stroke without issuing a defensive order.",
            Execute => "Start the reviewed defensive plan using available assigned members.",
            Resume => {
                "Resume the suspended defence. Units under manual control stay with the player."
            }
            Edit => "Revise the selected defensive order before committing changes.",
            Cancel => "Cancel this defensive order and release the participating formation.",
            Segment => "Inspect the next segment of the defensive line.",
            SelectUnits => "Select the indicated participants for inspection or a direct order.",
        },
        match action {
            NextGap => "This line has no reported gap. Review Coverage for current staffing.",
            Confirm | StopDrawing => "Draw a connected fallback on friendly ground first.",
            Resume => "Choose an existing paused defensive order.",
            _ => "Select a friendly command with a resolved sector and available participants.",
        },
    ))
}

impl Plugin for DefensivePresentationPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(debug_assertions)]
        if std::env::var_os("ECH_DEFENCE_UI_PROBE").is_some() {
            app.add_session_systems(Update, native_probe.after(maintain).before(buttons));
        }
        app.init_session_resource::<DefensivePanel>()
            .init_session_resource::<FallbackLayers>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (maintain, buttons, cancel_draft_keyboard)
                    .chain()
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::hud::HudApplied)
                    .before(crate::clock::GameplayCommandCollection::Toolbar),
            )
            .add_session_systems(
                PostUpdate,
                pointer
                    .in_set(DefensivePointerResolved)
                    .after(crate::selection::MapHoverResolved)
                    .before(crate::selection::FrontLineAssignmentResolved),
            )
            .add_session_systems(
                PostUpdate,
                render
                    .after(crate::selection::SelectionResolved)
                    .before(crate::hud::HudApplied),
            );
    }
}
#[derive(Default, Resource)]
pub(crate) struct DefensivePanel {
    pub(crate) source: Option<FrontLineOrderId>,
    drawing: bool,
    editing: bool,
    stroke: bool,
    draft: Vec<MicroHexCoord>,
    awaiting: bool,
    error: Option<String>,
    selected_segment: usize,
    selected_plan: Option<ech_sim::FallbackPlanId>,
    coverage_overlay: bool,
    coverage_gap_index: usize,
    coverage_stamp: Option<(FrontLineOrderId, [u64; 10])>,
    coverage: Option<ech_sim::FrontageCoverageObservation>,
    physical: Option<ech_sim::PhysicalFrontageObservation>,
    gap_diagnostics: Vec<ech_sim::GapRepairDiagnostic>,
    coverage_watch: crate::frontline::army_sectors::CoverageWatch,
    diagnostic_text: String,
}
impl DefensivePanel {
    pub(crate) fn diagnostic_text(&self) -> &str {
        &self.diagnostic_text
    }

    pub(crate) fn player_feedback(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub(crate) const fn is_drawing(&self) -> bool {
        self.drawing
    }
    fn cancel_drawing(&mut self, map_tool: &mut ActiveMapTool) {
        self.drawing = false;
        self.awaiting = false;
        self.stroke = false;
        *map_tool = ActiveMapTool::None;
    }
    #[cfg(any(debug_assertions, test))]
    pub(crate) fn enable_coverage_probe(&mut self) {
        self.coverage_overlay = true;
    }
    pub(crate) const fn coverage_gap_index(&self) -> usize {
        self.coverage_gap_index
    }
    pub(crate) const fn coverage_overlay_enabled(&self) -> bool {
        self.coverage_overlay
    }
    pub(crate) fn captures(&self, window: &Window, scale: f32) -> bool {
        self.source.is_some()
            && crate::ui_theme::UiScaleContext::from_window(window, scale).contains_top_right(
                window.cursor_position(),
                RIGHT,
                TOP,
                WIDTH,
                HEIGHT,
            )
    }
    fn sample(&mut self, cell: MicroHexCoord, start: bool) {
        if start {
            self.draft.clear();
            self.stroke = true;
            self.error = None;
        }
        let extension = self.draft.last().map_or_else(
            || vec![cell],
            |last| last.line_to(cell).skip(1).take(65).collect(),
        );
        self.draft = ech_core::loop_erased_path(self.draft.iter().copied().chain(extension));
    }
}

pub(crate) fn selected_source(
    state: &GameState,
    front: &crate::frontline::FrontLineToolState,
    formations: &crate::operational_ui::FormationSelection,
    units: &crate::selection::MapSelection,
    context: ToolbarContext,
) -> Option<FrontLineOrderId> {
    let hq = units
        .single_selected_unit()
        .and_then(|id| state.oob().hq_formation_for_unit(id))
        .map(ech_sim::FormationRecord::id);
    let formation = if context == ToolbarContext::UnitSelection {
        hq
    } else {
        formations.selected().or(hq)
    };
    let owned = formation
        .and_then(|id| {
            state.front_line_order_for_formation(id).or_else(|| {
                state
                    .front_line_orders()
                    .find(|line| line.participating_formations().contains(&id))
            })
        })
        .map(ech_sim::FrontLineOrder::id);
    if context == ToolbarContext::FrontLineSelection {
        front.selected_order().or(owned)
    } else {
        owned.or(front.selected_order())
    }
}
pub(crate) fn open_fallback(world: &mut World) {
    let sim = world.resource::<SimulationResource>();
    let source = selected_source(
        sim.state(),
        world.resource(),
        world.resource(),
        world.resource(),
        world.resource::<ToolbarState>().context(),
    );
    let Some(id) = source else {
        return;
    };
    let existing = sim
        .state()
        .fallback_for_source(id)
        .filter(|p| {
            !matches!(
                p.phase,
                FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
            )
        })
        .map(|p| p.id);
    let mut panel = world.resource_mut::<DefensivePanel>();
    panel.source = Some(id);
    panel.error = None;
    panel.selected_plan = existing;
    panel.selected_segment = 0;
    if existing.is_none() {
        panel.drawing = true;
        panel.editing = false;
        panel.draft.clear();
        *world.resource_mut::<ActiveMapTool>() = ActiveMapTool::FallbackDraw;
    }
}

/// Army fallback parents have no segments. The inspector and map selection
/// must both follow their bindings to the actual Corps plans.
fn fallback_segments<'a>(
    state: &'a GameState,
    plan: &'a ech_sim::FallbackPlan,
) -> Vec<(&'a ech_sim::FallbackPlan, &'a ech_sim::FallbackSegment)> {
    if let Some(delegation) = state.army_delegation(plan.source) {
        delegation
            .fallback
            .values()
            .filter_map(|&id| state.fallback_plan(id))
            .flat_map(|p| p.segments.iter().map(move |s| (p, s)))
            .collect()
    } else {
        plan.segments.iter().map(|s| (plan, s)).collect()
    }
}

fn fallback_phase(phase: FallbackPhase) -> &'static str {
    match phase {
        FallbackPhase::Planned => "Planned",
        FallbackPhase::Preparing => "Preparing",
        FallbackPhase::Executing => "Withdrawing",
        FallbackPhase::Establishing => "Establishing",
        FallbackPhase::Complete => "Complete",
        FallbackPhase::Suspended => "Suspended",
        FallbackPhase::Cancelled => "Cancelled",
        FallbackPhase::Failed => "Failed",
        FallbackPhase::Superseded => "Replaced",
    }
}

fn reserve_label(policy: OffensiveReservePolicy) -> &'static str {
    match policy {
        OffensiveReservePolicy::Auto => "Auto",
        OffensiveReservePolicy::None => "None",
        OffensiveReservePolicy::Percent10 => "10%",
        OffensiveReservePolicy::Percent20 => "20%",
        OffensiveReservePolicy::Percent30 => "30%",
    }
}
fn counter_label(reason: ech_sim::DefensiveCounterattackReason) -> &'static str {
    use ech_sim::DefensiveCounterattackReason as R;
    match reason {
        R::CriticalCoverage => "Critical coverage takes priority",
        R::Disabled => "Disabled",
        R::ExistingOffensivePlan => "Player offensive has priority",
        R::NoLocalOpportunity => "No local opportunity",
        R::InsufficientOdds => "Unfavourable odds",
        R::Issued => "Scoped counterattack committed",
    }
}
pub(crate) fn fallback_reason_label(reason: ech_sim::FallbackReason) -> &'static str {
    use ech_sim::FallbackReason as R;
    match reason {
        R::UnknownPlan => "Fallback plan no longer exists",
        R::WrongFaction => "This formation belongs to another faction",
        R::InvalidTransition => "Action unavailable in this phase",
        R::SourceUnavailable => "Frontage unavailable",
        R::OwnerRequired => "Coordinate through the frontage owner",
        R::ExistingPlan => "A fallback plan already owns this frontage",
        R::InvalidLine => "Choose connected, traversable friendly rear cells",
        R::InsufficientCoverage => "Too few participants to cover this line",
        R::NoFriendlyRoute => "No safe friendly route; resume after changes",
        R::PlayerOffensivePlan => "Offensive authority allocates frontage safety",
        R::ManualOrders => "Manual orders leave insufficient coverage",
        R::MembershipChanged => "Responsibility changed; cancel and re-plan",
        R::TopologyChanged => "Contact components changed; withdrawal suspended",
        R::DestinationLost => "Rear destination captured; Replan available",
        R::DestinationCompromised => "Enemy occupies or blocks rear destination",
        R::EnemyReachedLine => "Enemy reached behind the intended rear line",
        R::RouteLost => "Friendly route lost; Replan or Resume",
        R::WaitingForCapacity => "Waiting for another friendly withdrawal wave to clear capacity",
        R::EngagedCover => "Insufficient ready, unengaged covering units",
        R::IdExhausted => "Fallback identity limit reached",
    }
}

#[derive(Component)]
pub(crate) struct PanelRoot;
#[derive(Component)]
struct PanelText;
#[derive(Clone, Copy, Component, Debug, PartialEq)]
enum Action {
    Toggle,
    Hold,
    Preserve,
    AllowWithdrawal,
    Conservative,
    Balanced,
    Active,
    NoReserve,
    Auto,
    Small,
    Standard,
    Strong,
    Counter,
    Draw,
    CurrentFallback,
    Coverage,
    Reconsider,
    NextGap,
    Confirm,
    StopDrawing,
    Execute,
    Resume,
    Edit,
    Cancel,
    Segment,
    SelectUnits,
}
impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Toggle => "Enable / Disable",
            Self::Hold => "Hold",
            Self::Preserve => "Preserve Line",
            Self::AllowWithdrawal => "Local pullback",
            Self::Conservative => "Conservative",
            Self::Balanced => "Balanced",
            Self::Active => "Active",
            Self::NoReserve => "None",
            Self::Auto => "Auto",
            Self::Small => "10%",
            Self::Standard => "20%",
            Self::Strong => "30%",
            Self::Counter => "Counter: toggle",
            Self::Draw => "Fallback Line",
            Self::CurrentFallback => "Select current fallback",
            Self::Coverage => "Coverage overlay",
            Self::Reconsider => "Reconsider sectors",
            Self::NextGap => "Next Critical gap",
            Self::Confirm => "Confirm line",
            Self::StopDrawing => "Cancel drawing",
            Self::Execute => "Execute",
            Self::Resume => "Resume",
            Self::Edit => "Replan",
            Self::Cancel => "Cancel fallback",
            Self::Segment => "Next segment",
            Self::SelectUnits => "Select participants",
        }
    }
    fn intent(self, mut intent: DefensiveIntent) -> Option<DefensiveIntent> {
        match self {
            Self::Hold => intent.policy = DefensivePolicy::Hold,
            Self::Preserve => intent.policy = DefensivePolicy::PreserveLine,
            Self::AllowWithdrawal => intent.policy = DefensivePolicy::AllowLocalWithdrawal,
            Self::Conservative => intent.posture = DefensivePosture::Conservative,
            Self::Balanced => intent.posture = DefensivePosture::Balanced,
            Self::Active => intent.posture = DefensivePosture::Active,
            Self::NoReserve => intent.reserve_policy = OffensiveReservePolicy::None,
            Self::Auto => intent.reserve_policy = OffensiveReservePolicy::Auto,
            Self::Small => intent.reserve_policy = OffensiveReservePolicy::Percent10,
            Self::Standard => intent.reserve_policy = OffensiveReservePolicy::Percent20,
            Self::Strong => intent.reserve_policy = OffensiveReservePolicy::Percent30,
            Self::Counter => intent.counterattacks = !intent.counterattacks,
            _ => return None,
        }
        Some(intent)
    }
}

#[derive(Component)]
enum Detail {
    Heading(&'static str),
    Coverage,
    Policy,
    Withdrawal,
    Status,
    Label(Action),
}

fn section(
    root: &mut ChildSpawnerCommands,
    theme: &crate::ui_theme::OperationalUiTheme,
    title: &'static str,
    key: Detail,
) {
    root.spawn((
        Detail::Heading(title),
        Text::new(title),
        TextFont {
            font_size: FontSize::Px(12.),
            ..default()
        },
        TextColor(theme.accent),
        Node {
            flex_shrink: 0.,
            width: percent(100.),
            margin: UiRect::top(px(5.)),
            padding: UiRect::axes(px(6.), px(3.)),
            ..default()
        },
        BackgroundColor(theme.title_background),
    ));
    root.spawn((
        key,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(theme.secondary),
        Node {
            flex_shrink: 0.,
            width: percent(100.),
            ..default()
        },
    ));
}

fn row(
    root: &mut ChildSpawnerCommands,
    theme: &crate::ui_theme::OperationalUiTheme,
    actions: &[Action],
) {
    root.spawn(Node {
        width: percent(100.),
        flex_shrink: 0.,
        column_gap: px(3.),
        ..default()
    })
    .with_children(|p| {
        for &action in actions {
            p.spawn((
                Button,
                action,
                Name::new(action.label()),
                crate::ui_theme::UiButtonEnabled(true),
                Node {
                    flex_basis: px(0.),
                    min_width: px(0.),
                    flex_grow: 1.,
                    min_height: px(31.),
                    padding: UiRect::all(px(3.)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(1.)),
                    ..default()
                },
                BackgroundColor(theme.button_normal),
                theme.panel_border(),
            ))
            .with_child((
                Detail::Label(action),
                Text::new(action.label()),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(theme.text),
            ));
        }
    });
}

fn setup(mut commands: Commands, theme: Res<crate::ui_theme::OperationalUiTheme>) {
    use Action as A;
    commands
        .spawn((
            Name::new("Defensive operations"),
            PanelRoot,
            crate::hud::HudPanel::Defensive,
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            ZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                right: px(RIGHT),
                top: px(TOP),
                width: px(WIDTH),
                height: px(HEIGHT),
                flex_direction: FlexDirection::Column,
                row_gap: px(4.),
                padding: UiRect::all(px(9.)),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme.panel_background),
            Visibility::Hidden,
            ScrollPosition::default(),
        ))
        .with_children(|root| {
            root.spawn((
                PanelText,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                TextColor(theme.accent),
                Node {
                    width: percent(100.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            root.spawn((
                Detail::Status,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    width: percent(100.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            section(root, &theme, "WITHDRAWAL", Detail::Withdrawal);
            row(
                root,
                &theme,
                &[
                    A::Draw,
                    A::CurrentFallback,
                    A::Confirm,
                    A::StopDrawing,
                    A::Execute,
                    A::Resume,
                    A::Edit,
                    A::Cancel,
                ],
            );
            row(root, &theme, &[A::Segment, A::SelectUnits]);
            section(root, &theme, "FRONTAGE", Detail::Coverage);
            row(root, &theme, &[A::Coverage, A::NextGap, A::Reconsider]);
            section(root, &theme, "DEFENSIVE POLICY", Detail::Policy);
            row(root, &theme, &[A::Toggle, A::Counter]);
            row(root, &theme, &[A::Hold, A::Preserve, A::AllowWithdrawal]);
            row(root, &theme, &[A::Conservative, A::Balanced, A::Active]);
            row(
                root,
                &theme,
                &[A::NoReserve, A::Auto, A::Small, A::Standard, A::Strong],
            );
        });
}
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn maintain(
    simulation: Res<SimulationResource>,
    invalidations: Res<crate::simulation::PresentationInvalidations>,
    formations: Res<crate::operational_ui::FormationSelection>,
    units: Res<crate::selection::MapSelection>,
    front: Res<crate::frontline::FrontLineToolState>,
    toolbar: Res<ToolbarState>,
    outcome: Res<CommandOutcome>,
    mut panel: ResMut<DefensivePanel>,
    mut map_tool: ResMut<ActiveMapTool>,
    mut root: Query<&mut Visibility, With<PanelRoot>>,
    mut text: Query<(&mut Text, &mut Node), (With<PanelText>, Without<Action>)>,
    mut details: Query<(&Detail, &mut Text), Without<PanelText>>,
    theme: Option<Res<crate::ui_theme::OperationalUiTheme>>,
    mut actions: Query<
        (
            &Action,
            &Interaction,
            &mut Visibility,
            &mut BackgroundColor,
            &mut Node,
        ),
        (Without<PanelRoot>, Without<PanelText>),
    >,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    let state = simulation.state();
    if panel.drawing && *map_tool != ActiveMapTool::FallbackDraw {
        panel.drawing = false;
        panel.awaiting = false;
        panel.draft.clear();
    }
    if !panel.drawing {
        let source = selected_source(state, &front, &formations, &units, toolbar.context());
        if source != panel.source {
            panel.selected_plan = None;
            panel.selected_segment = 0;
            panel.diagnostic_text.clear();
        }
        panel.source = source;
    }
    if front.blocks_map_orders()
        || matches!(
            toolbar.context(),
            ToolbarContext::OffensivePlan | ToolbarContext::FrontLineObjective
        )
    {
        panel.source = None;
    }
    if panel.awaiting {
        panel.awaiting = false;
        if let Some(ech_sim::CommandResult::HierarchyRejected(reason)) = &outcome.result {
            use ech_sim::CommandHierarchyRejection as R;
            panel.error = Some(
                match reason {
                    R::FallbackRejected(cause) => fallback_reason_label(*cause),
                    R::InsufficientScope => "Draw at least two connected rear hexes per Corps.",
                    R::OperationalConflict(_) => {
                        "An existing operation prevents this change. Check the Army orders."
                    }
                    R::UnsafeResponsibilityChange => "The sector change would leave critical gaps.",
                    R::ChildOperationRejected => {
                        "One of the Corps could not accept the order. Inspect each sector."
                    }
                    _ => "Check the current command authority and reporting lines.",
                }
                .into(),
            );
        } else if let Some(ech_sim::CommandResult::ArmyResponsibility { changed, .. }) =
            &outcome.result
        {
            panel.error = Some(
                if *changed {
                    "Corps boundaries reconsidered"
                } else {
                    "Existing Corps boundaries retained"
                }
                .to_owned(),
            );
        } else if let Some(ech_sim::CommandResult::Fallback(
            ech_sim::FallbackCommandResult::Rejected(reason),
        )) = &outcome.result
        {
            panel.error = Some(fallback_reason_label(*reason).to_owned());
        } else if panel.drawing
            && panel
                .source
                .and_then(|s| state.fallback_for_source(s))
                .is_some_and(|p| p.cells == panel.draft)
        {
            panel.drawing = false;
            panel.selected_plan = panel
                .source
                .and_then(|s| state.fallback_for_source(s))
                .map(|p| p.id);
            panel.error = None;
            *map_tool = ActiveMapTool::None;
        }
    }
    let Some(line) = panel.source.and_then(|s| state.front_line_order(s)) else {
        panel.diagnostic_text.clear();
        panel.coverage_stamp = None;
        panel.coverage = None;
        panel.physical = None;
        panel.gap_diagnostics.clear();
        if let Ok(mut visibility) = root.single_mut() {
            *visibility = Visibility::Hidden;
        }
        if hud.is_some() {
            for (_, mut text) in &mut details {
                if !text.is_empty() {
                    text.0.clear();
                }
            }
            if let Ok((mut text, _)) = text.single_mut() {
                text.set_if_neq(Text::new("Select a friendly frontline or its command formation to view defensive orders."));
            }
            for (_, _, mut visible, _, _) in &mut actions {
                visible.set_if_neq(Visibility::Hidden);
            }
        }
        return;
    };
    if let Ok(mut visibility) = root.single_mut() {
        *visibility = Visibility::Visible;
    }
    if hud.is_some() && !simulation.can_command_faction(line.owning_faction()) {
        panel.diagnostic_text.clear();
        for (_, mut text) in &mut details {
            if !text.is_empty() {
                text.0.clear();
            }
        }
        if let Ok((mut text, _)) = text.single_mut() {
            text.set_if_neq(Text::new("Enemy operational details are unavailable."));
        }
        for (_, _, mut visible, _, _) in &mut actions {
            visible.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    let diagnostics = hud
        .as_deref()
        .is_none_or(|hud| hud.visible(crate::hud::HudPanel::OwnershipDiagnostics));
    if !diagnostics
        && hud
            .as_deref()
            .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Defensive))
    {
        if panel.coverage_overlay {
            refresh_coverage(&mut panel, state, &invalidations, line.id());
        }
        return;
    }
    let record = state.defensive_operation(line.id());
    let intent = record.map(|r| r.intent).unwrap_or_default();
    let plan = state.fallback_for_source(line.id()).filter(|p| {
        !matches!(
            p.phase,
            FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
        )
    });
    let delegated = state.army_delegation(line.id());
    let segments = plan
        .map(|p| fallback_segments(state, p))
        .unwrap_or_default();
    if let Some(current) = plan
        && panel.selected_plan.is_some_and(|id| id != current.id)
    {
        panel.selected_plan = Some(current.id);
    }
    let strongest = if diagnostics {
        record
            .and_then(|r| r.threats.values().max_by_key(|t| t.severity))
            .map_or("Quiet".to_owned(), |t| {
                format!("{:?} {:?}", t.severity, t.kind)
            })
    } else {
        String::new()
    };
    let continuity = if diagnostics {
        record
            .and_then(|r| r.continuity.values().max_by_key(|t| t.severity))
            .map_or("Acceptable".to_owned(), |r| {
                format!(
                    "{:?} | rear connection {}",
                    r.severity,
                    if r.rear_connection {
                        "present"
                    } else {
                        "not found locally"
                    }
                )
            })
    } else {
        String::new()
    };
    let fallback = plan.map_or("No fallback line".to_owned(), |p| {
        format!(
            "Fallback #{} {:?}{} | {} segments",
            p.id.0,
            p.phase,
            p.predecessor
                .map_or(String::new(), |old| format!(" (replaces #{})", old.0)),
            p.segments.len()
        )
    });
    let segment = plan
        .and_then(|p| {
            p.segments
                .get(panel.selected_segment % p.segments.len().max(1))
        })
        .map_or(String::new(), |s| {
            format!(
                "Segment {}: {} / {} arrived{}",
                s.formation,
                s.established.len(),
                s.participants.len(),
                if s.compromised.is_some() {
                    " | compromised"
                } else {
                    ""
                }
            )
        });
    refresh_coverage(&mut panel, state, &invalidations, line.id());
    let coverage = &panel.coverage;
    let mut coverage_text = coverage.as_ref().map_or("Coverage unavailable".to_owned(), |coverage| {
        use ech_sim::FrontageCoverageCondition as C;
        if !coverage.resolved { return "Coverage pending responsibility resolution".to_owned(); }
        format!("Coverage {}/{} | Thin {} | Gaps {} | Critical {}\nClosing gaps {} units | {} from reserve",
            coverage.count(C::Covered), coverage.windows.len(), coverage.count(C::Thin), coverage.count(C::Gap), coverage.count(C::CriticalGap),
            coverage.closing_units.len(), coverage.reserve_gap_units.len())
    });
    if state.army_delegation(line.id()).is_some() {
        let summary = state.operational_summary(line.commanding_formation());
        coverage_text = format!(
            "{} coverage gaps    ·    {} critical gaps\nEach Corps assesses its own frontage.",
            summary.map_or(0, |s| s.coverage_gaps),
            summary.map_or(0, |s| s.critical_gaps)
        );
    }
    if let Some(physical) = &panel.physical {
        coverage_text.push_str(&format!("\nPhysical {}/{} | incoming {}\nEmpty {} | stacked surplus {}\nReserve {} available / {} committed",
            physical.occupied(), physical.required(), physical.incoming(), physical.empty(), physical.ordinary_stacked_surplus,
            physical.reserve_available, physical.reserve_committed));
        if diagnostics {
            let empty = physical
                .positions
                .iter()
                .filter(|p| p.primary.is_none() && p.incoming.is_none())
                .collect::<Vec<_>>();
            if let Some(position) = empty.get(panel.coverage_gap_index % empty.len().max(1)) {
                coverage_text.push_str(&format!(
                    "\nPhysical empty ({},{}): {:?}",
                    position.coordinate.q(),
                    position.coordinate.r(),
                    position.reason
                ));
            }
        }
    }
    if diagnostics && let Some(gap) = panel.gap_diagnostics.first() {
        coverage_text.push_str(&format!("\nGap repair: {:?}", gap.reasons));
    }
    let status = panel
        .error
        .clone()
        .or_else(|| {
            plan.and_then(|p| p.reason)
                .map(|r| fallback_reason_label(r).to_owned())
        })
        .or_else(|| {
            record.and_then(|r| r.conflict).map(|r| {
                match r {
                    ech_sim::DefensiveConflict::PlayerOffensivePlan => {
                        "Offensive authority allocates frontage safety"
                    }
                    ech_sim::DefensiveConflict::FallbackResponsibility => {
                        "Coordinating fallback movement"
                    }
                    ech_sim::DefensiveConflict::SourceUnresolved => {
                        "Frontage unresolved; defence suspended"
                    }
                }
                .to_owned()
            })
        })
        .unwrap_or_else(|| {
            if panel.drawing {
                format!("Drawing {} rear cells", panel.draft.len())
            } else {
                "Movement begins when time advances.".to_owned()
            }
        });
    if diagnostics {
        panel.diagnostic_text = format!(
            "DEFENSIVE OPERATIONS | Owner {}\n{} | {} | {:?} | Reserve {}\nReserve power {} / {} target | {} units\nThreat: {}\nContinuity: {}\nResponses: {} | Counterattacks {}\nCounter decision: {}\n{}\n{}\n{}\nStatus: {}\n{}",
            line.commanding_formation(),
            if record.is_some() {
                "ENABLED"
            } else {
                "DISABLED"
            },
            match intent.policy {
                DefensivePolicy::Hold => "Hold",
                DefensivePolicy::PreserveLine => "Preserve Line",
                DefensivePolicy::AllowLocalWithdrawal => "Allow local withdrawal",
            },
            intent.posture,
            reserve_label(intent.reserve_policy),
            record.map_or(0, |r| r.reserve_available_power),
            record.map_or(0, |r| r.reserve_target_power),
            record.map_or(0, |r| r.reserves.len()),
            strongest,
            continuity,
            record.map_or(0, |r| r
                .responses
                .values()
                .filter(|r| matches!(
                    r.status,
                    ech_sim::DefensiveResponseStatus::Moving
                        | ech_sim::DefensiveResponseStatus::Committed
                ))
                .count()),
            if intent.counterattacks {
                "allowed"
            } else {
                "disabled"
            },
            record.map_or("Not assessed", |r| counter_label(r.counterattack_reason)),
            coverage_text,
            fallback,
            segment,
            status,
            if panel.drawing {
                "Drag a new stroke to replace; retrace to erase."
            } else {
                ""
            }
        );
    }
    let theme = theme.as_deref().cloned().unwrap_or_default();
    let owner = state
        .oob()
        .formation(line.commanding_formation())
        .map_or("Formation", |f| f.technical_label());
    if let Ok((mut title, _)) = text.single_mut() {
        title.set_if_neq(Text::new(format!("DEFENCE    /    {owner}")));
    }
    let enabled = record.is_some();
    for (detail, mut text) in &mut details {
        let value = match detail {
            Detail::Heading(title) => (*title).to_owned(),
            Detail::Status => {
                if panel.drawing {
                    format!("{status}\nDrag connected rear hexes. Retrace to erase the tail.")
                } else {
                    status.clone()
                }
            }
            Detail::Coverage => coverage_text.clone(),
            Detail::Policy => {
                if !enabled {
                    "Choose a policy to enable defence. Reserve targets use eligible combat power."
                        .into()
                } else if state.army_delegation(line.id()).is_some() {
                    format!(
                        "Reserve    /    {}\nEach Corps uses eligible combat power.",
                        reserve_label(intent.reserve_policy)
                    )
                } else {
                    format!(
                        "Reserve   {}   /   {} available · {} target power\n{}",
                        reserve_label(intent.reserve_policy),
                        record.map_or(0, |r| r.reserve_available_power),
                        record.map_or(0, |r| r.reserve_target_power),
                        record.map_or("No report", |r| counter_label(r.counterattack_reason))
                    )
                }
            }
            Detail::Withdrawal => plan.map_or_else(
                || "No fallback line. Select a friendly rear position.".to_owned(),
                |p| {
                    let mut label = format!(
                        "{}    /    {} segments",
                        fallback_phase(p.phase),
                        segments.len()
                    );
                    if let Some((group, s)) =
                        segments.get(panel.selected_segment % segments.len().max(1))
                    {
                        if delegated.is_some() {
                            let name = state
                                .oob()
                                .formation(group.owner)
                                .map_or("Corps", |f| f.technical_label());
                            label.push_str(&format!(
                                "\n{name}    /    {}",
                                fallback_phase(group.phase)
                            ));
                            if let Some(reason) = group.reason {
                                label.push_str(&format!("\n{}", fallback_reason_label(reason)));
                            }
                        }
                        let formation = state
                            .oob()
                            .formation(s.formation)
                            .map_or("Segment", |f| f.technical_label());
                        label.push_str(&format!(
                            "\n{formation}    {} / {} arrived",
                            s.established.len(),
                            s.participants.len()
                        ));
                        if let Some(reason) = s.compromised {
                            label.push_str(&format!("\n{}", fallback_reason_label(reason)));
                        }
                    }
                    if delegated.is_some() {
                        label.push_str("\nCancel an Army fallback before drawing its replacement.");
                    }
                    label
                },
            ),
            Detail::Label(action) => {
                let active = match action {
                    Action::Coverage => panel.coverage_overlay,
                    Action::Counter => enabled && intent.counterattacks,
                    _ => enabled && action.intent(intent).is_some_and(|i| i == intent),
                };
                match action {
                    Action::Toggle => if enabled {
                        "Disable defence"
                    } else {
                        "Enable defence"
                    }
                    .into(),
                    Action::Counter => if active {
                        "Counters on"
                    } else {
                        "Counters off"
                    }
                    .into(),
                    Action::Reconsider => "Review sectors".into(),
                    Action::CurrentFallback => "Select line".into(),
                    Action::Cancel => "Cancel".into(),
                    Action::Coverage => if active { "Hide coverage" } else { "Coverage" }.into(),
                    _ if active => format!("• {}", action.label()),
                    _ => action.label().to_owned(),
                }
            }
        };
        if text.as_str() != value {
            **text = value;
        }
    }
    for (action, interaction, mut visible, mut color, mut node) in &mut actions {
        let shown = match action {
            Action::NextGap => panel.coverage_overlay,
            Action::Reconsider => !panel.drawing && state.army_delegation(line.id()).is_some(),
            Action::Confirm | Action::StopDrawing => panel.drawing,
            Action::Execute => {
                !panel.drawing && plan.is_some_and(|p| p.phase == FallbackPhase::Planned)
            }
            Action::Resume => {
                !panel.drawing && plan.is_some_and(|p| p.phase == FallbackPhase::Suspended)
            }
            Action::Edit => !panel.drawing && plan.is_some() && delegated.is_none(),
            Action::CurrentFallback => !panel.drawing && plan.is_some(),
            Action::Cancel => !panel.drawing && plan.is_some(),
            Action::Segment => !panel.drawing && segments.len() > 1,
            Action::SelectUnits => !panel.drawing && !segments.is_empty(),
            Action::Draw => !panel.drawing && plan.is_none(),
            _ => true,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        visible.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let selected = (*action == Action::Coverage && panel.coverage_overlay)
            || record.is_some()
                && (action.intent(intent).is_some_and(|i| i == intent)
                    || (*action == Action::CurrentFallback
                        && plan.is_some_and(|p| panel.selected_plan == Some(p.id)))
                    || *action == Action::Toggle
                    || (*action == Action::Counter && intent.counterattacks));
        color.set_if_neq(BackgroundColor(theme.button_color(
            *interaction,
            true,
            selected,
        )));
    }
}
fn refresh_coverage(
    panel: &mut DefensivePanel,
    state: &GameState,
    invalidations: &crate::simulation::PresentationInvalidations,
    source: FrontLineOrderId,
) {
    let stamp = (
        source,
        crate::frontline::army_sectors::source_stamp(state, source),
    );
    if panel.coverage_stamp != Some(stamp) || panel.coverage_watch.changed(state, invalidations) {
        panel.coverage_watch.refresh(state, [source]);
        if state.army_delegation(source).is_some() {
            panel.coverage = None;
            panel.physical = None;
            panel.gap_diagnostics.clear();
        } else {
            panel.physical = state.physical_frontage_observation(source);
            panel.coverage = crate::frontline::army_sectors::coverage_is_current(state, source)
                .then(|| state.frontage_coverage_observation(source))
                .flatten();
            panel.gap_diagnostics = state.critical_gap_diagnostics(source);
        }
        panel.coverage_stamp = Some(stamp);
    }
}
fn buttons(
    simulation: Res<SimulationResource>,
    mut panel: ResMut<DefensivePanel>,
    mut queue: ResMut<CommandQueue>,
    mut map_tool: ResMut<ActiveMapTool>,
    mut units: ResMut<crate::selection::MapSelection>,
    buttons: Query<(&Interaction, &Action, &Visibility), Changed<Interaction>>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Defensive))
    {
        return;
    }
    let Some(line) = panel
        .source
        .and_then(|s| simulation.state().front_line_order(s))
    else {
        return;
    };
    for (interaction, action, visibility) in &buttons {
        if *interaction != Interaction::Pressed || *visibility == Visibility::Hidden {
            continue;
        }
        let state = simulation.state();
        let source = line.id();
        let faction = line.owning_faction();
        let intent = state.defensive_operation(source).map(|r| r.intent);
        panel.error = None;
        if let Some(next) = action.intent(intent.unwrap_or_default()) {
            queue.push(GameCommand::SetDefensiveIntent {
                issuing_faction: faction,
                source,
                intent: Some(next),
            });
            continue;
        }
        let plan = state.fallback_for_source(source);
        match action {
            Action::Toggle => queue.push(GameCommand::SetDefensiveIntent {
                issuing_faction: faction,
                source,
                intent: if intent.is_some() {
                    None
                } else {
                    Some(DefensiveIntent::default())
                },
            }),
            Action::Draw | Action::Edit => {
                panel.drawing = true;
                panel.editing = *action == Action::Edit;
                panel.draft = if panel.editing {
                    plan.map_or_else(Vec::new, |p| p.cells.clone())
                } else {
                    Vec::new()
                };
                *map_tool = ActiveMapTool::FallbackDraw;
            }
            Action::StopDrawing => {
                panel.cancel_drawing(&mut map_tool);
            }
            Action::Confirm => {
                if panel.draft.len() < 2 {
                    panel.error =
                        Some("Draw at least two connected friendly rear cells.".to_owned());
                    continue;
                }
                if panel.editing {
                    if let Some(plan) = plan {
                        queue.push(GameCommand::SupersedeFallbackLine {
                            issuing_faction: faction,
                            plan_id: plan.id,
                            cells: panel.draft.clone(),
                        });
                    }
                } else {
                    queue.push(GameCommand::CreateFallbackLine {
                        issuing_faction: faction,
                        owner: line.commanding_formation(),
                        source,
                        cells: panel.draft.clone(),
                    });
                }
                panel.awaiting = true;
            }
            Action::Execute | Action::Resume | Action::Cancel => {
                if let Some(plan) = plan {
                    queue.push(GameCommand::SetFallbackExecution {
                        issuing_faction: faction,
                        plan_id: plan.id,
                        action: match action {
                            Action::Execute => FallbackAction::Execute,
                            Action::Resume => FallbackAction::Resume,
                            _ => FallbackAction::Cancel,
                        },
                    });
                    panel.awaiting = true;
                }
            }
            Action::Coverage => {
                panel.coverage_overlay = !panel.coverage_overlay;
            }
            Action::NextGap => {
                panel.coverage_gap_index = panel.coverage_gap_index.wrapping_add(1);
            }
            Action::Reconsider => {
                queue.push(GameCommand::ReconsiderArmyResponsibility {
                    issuing_faction: faction,
                    source,
                });
                panel.awaiting = true;
            }
            Action::CurrentFallback => {
                panel.selected_plan = plan.map(|p| p.id);
                panel.selected_segment = 0;
            }
            Action::Segment => {
                panel.selected_segment = panel.selected_segment.wrapping_add(1);
            }
            Action::SelectUnits => {
                let segments = plan
                    .map(|p| fallback_segments(state, p))
                    .unwrap_or_default();
                if let Some((_, segment)) =
                    segments.get(panel.selected_segment % segments.len().max(1))
                {
                    units.select_units(&segment.participants, &simulation, false);
                }
            }
            _ => {}
        }
    }
}
fn cancel_draft_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    capture: Option<Res<crate::ui_theme::UiInputCapture>>,
    mut panel: ResMut<DefensivePanel>,
    mut map_tool: ResMut<ActiveMapTool>,
) {
    if panel.drawing
        && !panel.awaiting
        && keys.just_pressed(KeyCode::Escape)
        && !capture
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
    {
        panel.cancel_drawing(&mut map_tool);
    }
}
#[derive(SystemParam)]
struct FallbackPointerContext<'w> {
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    shared_input: Option<Res<'w, crate::ui_theme::UiInputCapture>>,
    selection: ResMut<'w, crate::selection::MapSelection>,
    formations: ResMut<'w, crate::operational_ui::FormationSelection>,
    frontline: ResMut<'w, crate::frontline::FrontLineToolState>,
    toolbar: ResMut<'w, ToolbarState>,
    map_tool: Res<'w, ActiveMapTool>,
    offensive: Res<'w, crate::offensive::OffensiveTool>,
    capture: ResMut<'w, crate::frontline::FrontLinePointerCapture>,
    panel: ResMut<'w, DefensivePanel>,
}
#[allow(clippy::too_many_arguments)]
fn pointer(
    mouse: Res<ButtonInput<MouseButton>>,
    simulation: Res<SimulationResource>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Res<UiScale>,
    oob: Res<crate::oob_panel::OobPanelState>,
    toolbar: Res<crate::toolbar::ToolbarPointerCapture>,
    stack: Res<crate::selection::StackTrayState>,
    cards: Res<crate::command_cards::CorpsCommandCardPointerCapture>,
    combat: Res<crate::combat::CombatPointerCapture>,
    mut context: FallbackPointerContext,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.0);
    let blocked = toolbar.blocks_map_pointer()
        || context
            .shared_input
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::blocks_map_pointer)
        || context.hud.as_deref().map_or_else(
            || {
                crate::operational_ui::cursor_over_operational_ui(
                    window.cursor_position(),
                    &oob,
                    ui,
                )
            },
            |hud| crate::ui_theme::hud_blocks_pointer(hud, window.cursor_position(), ui),
        )
        || stack.blocks_map_pointer(window.cursor_position(), ui)
        || cards.blocks_map_pointer()
        || combat.blocks_map_pointer();
    if context.panel.drawing {
        context.capture.consume_objective_pointer();
        if !blocked
            && (mouse.just_pressed(MouseButton::Left)
                || (context.panel.stroke
                    && (mouse.pressed(MouseButton::Left)
                        || mouse.just_released(MouseButton::Left))))
            && let Some(cell) = context.selection.hovered()
        {
            context
                .panel
                .sample(cell, mouse.just_pressed(MouseButton::Left));
        }
        if mouse.just_released(MouseButton::Left) {
            context.panel.stroke = false;
        }
        return;
    }
    if blocked
        || context.frontline.blocks_map_orders()
        || context.offensive.drawing
        || *context.map_tool != ActiveMapTool::None
        || matches!(
            context.toolbar.context(),
            ToolbarContext::OffensivePlan | ToolbarContext::FrontLineObjective
        )
        || !mouse.just_pressed(MouseButton::Left)
    {
        return;
    }
    let (Some(cursor), Ok((camera, transform))) = (window.cursor_position(), cameras.single())
    else {
        return;
    };
    let tolerance = ui.ui_to_screen(Vec2::splat(14.)).map_or(14., |size| size.x);
    if let Some(id) = fallback_at_cursor(simulation.state(), camera, transform, cursor, tolerance)
        && let Some(plan) = simulation.state().fallback_plan(id)
    {
        context.panel.source = Some(plan.source);
        context.panel.selected_plan = Some(id);
        context.panel.selected_segment = 0;
        context.formations.select(plan.owner);
        context.selection.clear_units();
        context.frontline.select_order(Some(plan.source));
        context.toolbar.activate(ToolbarContext::FrontLineSelection);
        context.capture.consume_objective_pointer();
    }
}

fn fallback_at_cursor(
    state: &GameState,
    camera: &Camera,
    transform: &GlobalTransform,
    cursor: Vec2,
    tolerance: f32,
) -> Option<ech_sim::FallbackPlanId> {
    state
        .fallback_plans()
        .filter(|plan| {
            !matches!(
                plan.phase,
                FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
            )
        })
        .filter_map(|plan| {
            // Require the same complete cell geometry as the rendered polyline.
            let points = plan
                .cells
                .iter()
                .map(|cell| {
                    camera
                        .world_to_viewport(transform, crate::offensive::world_cell(state, *cell)?)
                        .ok()
                })
                .collect::<Option<Vec<_>>>()?;
            let distance = points
                .windows(2)
                .map(|pair| {
                    let delta = pair[1] - pair[0];
                    let t = if delta.length_squared() > 0. {
                        ((cursor - pair[0]).dot(delta) / delta.length_squared()).clamp(0., 1.)
                    } else {
                        0.
                    };
                    cursor.distance(pair[0] + delta * t)
                })
                .filter(|distance| distance.is_finite() && *distance <= tolerance)
                .min_by(f32::total_cmp)?;
            Some((distance, plan.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, id)| id)
}
#[derive(Default, Resource)]
struct FallbackLayers {
    layers: [ManagedMeshLayer; 4],
    materials: Vec<Handle<StandardMaterial>>,
}
fn render(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    panel: Res<DefensivePanel>,
    mut layers: ResMut<FallbackLayers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Managed layers compare complete geometry and keep entity/asset identity stable.
    if layers.materials.is_empty() {
        for color in [
            Color::srgb(0.15, 0.85, 0.65),
            Color::srgb(0.95, 0.82, 0.25),
            Color::srgb(0.95, 0.32, 0.20),
            Color::srgb(1.0, 0.55, 0.1),
        ] {
            layers.materials.push(materials.add(StandardMaterial {
                base_color: color,
                unlit: true,
                ..default()
            }));
        }
    }
    let mut geometry: [MeshData; 4] = std::array::from_fn(|_| MeshData::default());
    let state = simulation.state();
    for plan in state.fallback_plans().filter(|p| {
        !matches!(
            p.phase,
            FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
        )
    }) {
        let selected = panel.selected_plan == Some(plan.id);
        let layer = usize::from(plan.phase == FallbackPhase::Suspended) * 2;
        let Some(points) = plan
            .cells
            .iter()
            .map(|c| crate::offensive::world_cell(state, *c))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        for pair in points.windows(2) {
            crate::offensive::ribbon(&mut geometry[layer], pair[0], pair[1], 0.14);
        }
        for point in points {
            crate::offensive::diamond(&mut geometry[layer], point, 0.24, false);
        }
        if selected {
            for (index, segment) in plan.segments.iter().enumerate() {
                if index == panel.selected_segment % plan.segments.len().max(1) {
                    for cell in &segment.cells {
                        if let Some(point) = crate::offensive::world_cell(state, *cell) {
                            crate::offensive::diamond(&mut geometry[1], point, 0.40, false);
                        }
                    }
                }
                if let Some(unit) = segment.moving.and_then(|id| state.unit(id))
                    && let Some(point) = crate::offensive::world_cell(state, unit.position())
                {
                    crate::offensive::diamond(&mut geometry[1], point, 0.58, false);
                }
            }
        }
    }
    if panel.drawing {
        let points = panel
            .draft
            .iter()
            .filter_map(|c| crate::offensive::world_cell(state, *c))
            .collect::<Vec<_>>();
        for pair in points.windows(2) {
            crate::offensive::ribbon(&mut geometry[1], pair[0], pair[1], 0.16);
        }
    }
    if let Some(record) = panel.source.and_then(|s| state.defensive_operation(s)) {
        for risk in record.continuity.values() {
            if let Some(point) = crate::offensive::world_cell(state, risk.anchor) {
                crate::offensive::diamond(&mut geometry[2], point, 0.6, true);
            }
        }
    }
    if panel.coverage_overlay
        && panel.source.is_some_and(|source| {
            state.front_line_order(source).is_some_and(|line| {
                crate::frontline::army_sectors::selected_context(
                    state,
                    Some(line.commanding_formation()),
                )
                .is_none()
            })
        })
        && let Some(coverage) = &panel.coverage
    {
        use ech_sim::FrontageCoverageCondition as C;
        for window in &coverage.windows {
            let (layer, radius) = match window.condition {
                C::Covered => continue,
                C::Thin => (1, 0.5),
                C::Gap => (3, 0.65),
                C::CriticalGap => (2, 0.8),
            };
            if let Some(point) = crate::offensive::world_cell(state, window.anchor) {
                crate::offensive::diamond(&mut geometry[layer], point, radius, true);
            }
        }
    }
    for (i, data) in geometry.into_iter().enumerate() {
        match layers.layers[i].apply(GeneratedGeometry::from_mesh_data(data), &mut meshes) {
            ManagedMeshChange::Spawn(mesh) => {
                let entity = commands
                    .spawn((
                        Name::new("Fallback responsibility layer"),
                        Mesh3d(mesh),
                        bevy::light::NotShadowCaster,
                        MeshMaterial3d(layers.materials[i].clone()),
                        Transform::default(),
                        Visibility::Visible,
                    ))
                    .id();
                layers.layers[i].set_entity(entity);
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
}

/// Repeatable development-only native render check. This feeds actual button
/// components and the ordinary command queue; it is not a gameplay planner.
#[cfg(debug_assertions)]
#[allow(clippy::too_many_arguments)]
fn native_probe(
    mut frame: Local<u32>,
    mut commands: Commands,
    mut simulation: ResMut<SimulationResource>,
    mut formation: ResMut<crate::operational_ui::FormationSelection>,
    mut toolbar: ResMut<ToolbarState>,
    mut panel: ResMut<DefensivePanel>,
    mut interactions: Query<(&Action, &mut Interaction)>,
    mut clock: ResMut<crate::clock::ClockControl>,
    mut exit: MessageWriter<AppExit>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    *frame += 1;
    if *frame == 5 {
        let boundary = simulation
            .state()
            .territorial_boundary(ech_sim::FactionId::SideA);
        if let Some(edge) = boundary
            .edges()
            .iter()
            .min_by_key(|e| e.friendly().distance_to(MicroHexCoord::new(0, 0)))
            .copied()
        {
            let result = simulation.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: ech_sim::FactionId::SideA,
                commanding_formation: ech_sim::FormationId::new(110),
                edges: vec![edge],
            });
            eprintln!("Project Echelon defensive UI probe source: {result:?}");
        }
        formation.select(ech_sim::FormationId::new(110));
        toolbar.activate(ToolbarContext::FormationSelection);
    }
    let press = match *frame {
        40 => Some(Action::Hold),
        50 => Some(Action::Preserve),
        60 => Some(Action::Draw),
        80 => Some(Action::Confirm),
        110 => Some(Action::Execute),
        165 => Some(Action::Coverage),
        185 => Some(Action::CurrentFallback),
        195 => Some(Action::Edit),
        210 => Some(Action::Confirm),
        _ => None,
    };
    for (action, mut interaction) in &mut interactions {
        *interaction = if press == Some(*action) {
            Interaction::Pressed
        } else {
            Interaction::None
        };
    }
    if *frame == 70
        && let Some(line) = panel
            .source
            .and_then(|s| simulation.state().front_line_order(s))
    {
        let edge = line.edges()[0];
        // Rearward shift of the selected central boundary, three connected cells.
        let mut candidate = None;
        for depth in 1..=4 {
            for offset in -2..=2 {
                let q = edge.friendly().q() - depth;
                let r = edge.friendly().r() + offset;
                let cells = (r..r + 3)
                    .map(|r| MicroHexCoord::new(q, r))
                    .collect::<Vec<_>>();
                if candidate.is_none()
                    && cells.iter().all(|c| {
                        simulation.state().control_at(*c)
                            == Some(ech_sim::TerritorialControl::Controlled(
                                ech_sim::FactionId::SideA,
                            ))
                            && simulation
                                .state()
                                .map()
                                .get(*c)
                                .is_some_and(|t| t.is_traversable())
                    })
                {
                    candidate = Some(cells);
                }
            }
        }
        if let Some(cells) = candidate {
            eprintln!("Project Echelon probe rear candidate {cells:?} from {edge:?}");
            panel.sample(cells[0], true);
            panel.sample(cells[2], false);
        }
    }
    if *frame == 205 {
        let cells = panel
            .draft
            .iter()
            .map(|cell| MicroHexCoord::new(cell.q() - 1, cell.r()))
            .collect::<Vec<_>>();
        if let (Some(first), Some(last)) = (cells.first(), cells.last()) {
            panel.sample(*first, true);
            panel.sample(*last, false);
        }
    }
    if *frame == 115 && clock.is_paused() {
        crate::clock::apply_clock_button(&mut clock, crate::clock::ClockButtonAction::PauseToggle);
    }
    if *frame == 115 {
        crate::clock::apply_clock_button(
            &mut clock,
            crate::clock::ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Five),
        );
    }
    if [30, 45, 90, 180, 220, 310].contains(&*frame) {
        let path = format!(
            "target/cohesion-v12-verification/defensive-panel-{}.ppm",
            *frame
        );
        commands.spawn(Screenshot::primary_window()).observe(
            move |event: On<ScreenshotCaptured>| {
                if let Ok(image) = event.image.clone().try_into_dynamic() {
                    let rgb = image.to_rgb8();
                    let mut bytes =
                        format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
                    bytes.extend_from_slice(rgb.as_raw());
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("Project Echelon native capture failed: {error}");
                    }
                }
            },
        );
        eprintln!("Project Echelon probe UI error: {:?}", panel.error);
        if let Some(source) = panel.source {
            eprintln!(
                "Project Echelon defensive UI probe frame {}: policy {:?}, fallback {:?}",
                *frame,
                simulation
                    .state()
                    .defensive_operation(source)
                    .map(|r| r.intent),
                simulation.state().fallback_for_source(source).map(|p| (
                    p.id,
                    p.phase,
                    p.reason,
                    p.predecessor
                ))
            );
        }
    }
    if *frame == 330 {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (GameState, FrontLineOrderId) {
        let mut state = ech_sim::build_provisional_scenario(
            ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                .unwrap(),
        )
        .unwrap();
        let boundary = state.territorial_boundary(ech_sim::FactionId::SideA);
        let edge = *boundary
            .edges()
            .iter()
            .min_by_key(|e| e.friendly().distance_to(MicroHexCoord::new(0, 0)))
            .unwrap();
        let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: ech_sim::FactionId::SideA,
            commanding_formation: ech_sim::FormationId::new(110),
            edges: vec![edge],
        });
        let ech_sim::CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("{result:?}");
        };
        (state, order_id)
    }
    #[test]
    fn defence_source_resolves_from_formation_and_hq_without_frontline_selection() {
        let (state, source) = fixture();
        let front = crate::frontline::FrontLineToolState::default();
        let mut formation = crate::operational_ui::FormationSelection::default();
        let mut units = crate::selection::MapSelection::default();
        formation.select(ech_sim::FormationId::new(110));
        assert_eq!(
            selected_source(
                &state,
                &front,
                &formation,
                &units,
                ToolbarContext::FormationSelection
            ),
            Some(source)
        );
        let hq = state
            .oob()
            .formation(ech_sim::FormationId::new(110))
            .unwrap()
            .hq_unit()
            .unwrap();
        units.select_unit(hq, ech_sim::FactionId::SideA, false);
        assert_eq!(
            selected_source(
                &state,
                &front,
                &crate::operational_ui::FormationSelection::default(),
                &units,
                ToolbarContext::UnitSelection
            ),
            Some(source)
        );
    }
    #[test]
    fn defence_mouse_buttons_queue_commands_and_preserve_paused_authority_until_applied() {
        let (state, source) = fixture();
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .insert_resource(DefensivePanel {
                source: Some(source),
                ..default()
            })
            .init_resource::<CommandQueue>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<crate::selection::MapSelection>()
            .add_systems(Update, buttons);
        app.world_mut()
            .spawn((Action::Hold, Interaction::Pressed, Visibility::Inherited));
        app.update();
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        let queued = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert!(matches!(
            queued.as_slice(),
            [GameCommand::SetDefensiveIntent {
                intent: Some(DefensiveIntent {
                    policy: DefensivePolicy::Hold,
                    ..
                }),
                ..
            }]
        ));
        for command in queued {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .apply_command(&command);
        }
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .defensive_operation(source)
                .unwrap()
                .intent
                .policy,
            DefensivePolicy::Hold
        );
    }
    #[test]
    fn defence_withdrawal_permission_is_an_explicit_mouse_command() {
        let (state, source) = fixture();
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .insert_resource(DefensivePanel {
                source: Some(source),
                ..default()
            })
            .init_resource::<CommandQueue>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<crate::selection::MapSelection>()
            .add_systems(Update, buttons);
        app.world_mut().spawn((
            Action::AllowWithdrawal,
            Interaction::Pressed,
            Visibility::Inherited,
        ));
        app.update();
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(matches!(
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .as_slice(),
            [GameCommand::SetDefensiveIntent {
                intent: Some(DefensiveIntent {
                    policy: DefensivePolicy::AllowLocalWithdrawal,
                    ..
                }),
                ..
            }]
        ));
    }
    #[test]
    fn defence_fallback_authoring_is_loop_erased_and_mouse_confirm_uses_authoritative_owner() {
        let (state, source) = fixture();
        let mut panel = DefensivePanel {
            source: Some(source),
            drawing: true,
            ..default()
        };
        panel.sample(MicroHexCoord::new(-3, 0), true);
        panel.sample(MicroHexCoord::new(-3, 3), false);
        panel.sample(MicroHexCoord::new(-3, 1), false);
        assert_eq!(
            panel.draft,
            vec![MicroHexCoord::new(-3, 0), MicroHexCoord::new(-3, 1)]
        );
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .insert_resource(panel)
            .init_resource::<CommandQueue>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<crate::selection::MapSelection>()
            .add_systems(Update, buttons);
        app.world_mut()
            .spawn((Action::Confirm, Interaction::Pressed, Visibility::Inherited));
        app.update();
        let queued = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert!(
            matches!(queued.as_slice(),[GameCommand::CreateFallbackLine {owner,source:s,cells,..}] if *owner==ech_sim::FormationId::new(110) && *s==source && cells.len()==2)
        );
    }
    #[test]
    fn defence_panel_scaled_pointer_region_matches_rendered_bounds() {
        for scale in [0.75, 1.0, 1.5] {
            let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.), scale);
            let point = ui
                .ui_to_screen(Vec2::new(
                    ui.logical_size().x - RIGHT - WIDTH / 2.,
                    TOP + HEIGHT / 2.,
                ))
                .unwrap();
            assert!(ui.contains_top_right(Some(point), RIGHT, TOP, WIDTH, HEIGHT));
        }
    }
    #[test]
    fn fallback_escape_cancels_only_an_unconfirmed_unfocused_draft() {
        let (state, _) = fixture();
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .init_resource::<CommandQueue>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::ui_theme::UiInputCapture>()
            .insert_resource(ActiveMapTool::FallbackDraw)
            .insert_resource(DefensivePanel {
                drawing: true,
                draft: vec![MicroHexCoord::new(0, 0)],
                ..default()
            })
            .add_systems(Update, cancel_draft_keyboard);
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .set_browser_keyboard(true);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert!(app.world().resource::<DefensivePanel>().is_drawing());
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .set_browser_keyboard(false);
        app.world_mut().resource_mut::<DefensivePanel>().awaiting = true;
        app.update();
        assert!(
            app.world().resource::<DefensivePanel>().is_drawing(),
            "confirmed admission stays pending"
        );
        app.world_mut().resource_mut::<DefensivePanel>().awaiting = false;
        app.update();
        assert!(!app.world().resource::<DefensivePanel>().is_drawing());
        assert_eq!(
            *app.world().resource::<ActiveMapTool>(),
            ActiveMapTool::None
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
    #[test]
    fn managed_orders_without_a_source_clear_stale_text_and_controls() {
        let (state, source) = fixture();
        let before = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .insert_resource(DefensivePanel {
                source: Some(source),
                ..default()
            })
            .init_resource::<crate::simulation::PresentationInvalidations>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::selection::MapSelection>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<ToolbarState>()
            .init_resource::<CommandOutcome>()
            .init_resource::<CommandQueue>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<crate::hud::HudLayout>()
            .init_resource::<bevy::ui::UiScale>()
            .add_systems(Update, maintain);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Defensive);
        crate::hud::refresh_layout(app.world_mut());
        app.world_mut().spawn((PanelRoot, Visibility::Visible));
        let text = app
            .world_mut()
            .spawn((
                PanelText,
                Text::new("Stale previous formation orders"),
                Node::default(),
            ))
            .id();
        let confirm = app
            .world_mut()
            .spawn((
                Action::Confirm,
                Interaction::None,
                Visibility::Inherited,
                BackgroundColor(Color::WHITE),
                Node::default(),
            ))
            .id();
        app.update();
        assert!(app.world().resource::<DefensivePanel>().source.is_none());
        let message = app.world().get::<Text>(text).expect("retained Orders text");
        assert!(
            message.as_str().contains("Select") && message.as_str().contains("frontline"),
            "invalid Orders context must explain source eligibility: {message:?}"
        );
        assert_eq!(
            app.world().get::<Visibility>(confirm),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    fn fallback_ui_fixture() -> (GameState, FrontLineOrderId, ech_sim::FallbackPlanId) {
        let (mut state, source) = fixture();
        state.advance_ticks(30);
        for q in (-4..=-1).rev() {
            for r in -3..=1 {
                let result = state.apply_command(&GameCommand::CreateFallbackLine {
                    issuing_faction: ech_sim::FactionId::SideA,
                    owner: ech_sim::FormationId::new(110),
                    source,
                    cells: (r..r + 3).map(|r| MicroHexCoord::new(q, r)).collect(),
                });
                if let ech_sim::CommandResult::Fallback(ech_sim::FallbackCommandResult::Created(
                    id,
                )) = result
                {
                    return (state, source, id);
                }
            }
        }
        panic!("Fixture must admit a local friendly rear line");
    }
    fn fallback_test_camera() -> (Camera, GlobalTransform) {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};
        let mut projection = OrthographicProjection {
            near: 0.,
            far: 200.,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 80.,
            },
            ..OrthographicProjection::default_3d()
        };
        projection.update(1280., 720.);
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1280, 720),
                    scale_factor: 1.,
                }),
                ..default()
            },
            ..default()
        };
        let transform = GlobalTransform::from(
            Transform::from_xyz(0., 60., 40.).looking_at(Vec3::ZERO, Vec3::Y),
        );
        (camera, transform)
    }
    #[test]
    fn fallback_v12_polyline_hit_tolerance_and_coverage_reads_are_passive() {
        let (state, source, id) = fallback_ui_fixture();
        let baseline = state.clone();
        let counters = state.work_diagnostics();
        let (camera, transform) = fallback_test_camera();
        let plan = state.fallback_plan(id).unwrap();
        let a = camera
            .world_to_viewport(
                &transform,
                crate::offensive::world_cell(&state, plan.cells[0]).unwrap(),
            )
            .unwrap();
        let b = camera
            .world_to_viewport(
                &transform,
                crate::offensive::world_cell(&state, plan.cells[1]).unwrap(),
            )
            .unwrap();
        let normal = Vec2::new(-(b - a).y, (b - a).x).normalize();
        let midpoint = (a + b) * 0.5;
        assert_eq!(
            fallback_at_cursor(&state, &camera, &transform, midpoint + normal * 13., 14.),
            Some(id)
        );
        assert_eq!(
            fallback_at_cursor(&state, &camera, &transform, midpoint + normal * 20., 14.),
            None
        );
        assert!(state.frontage_coverage_observation(source).is_some());
        assert_eq!(state, baseline);
        assert_eq!(state.work_diagnostics(), counters);
    }
    #[test]
    fn occupied_hex_fallback_samples_terrain_through_release() {
        let (state, source) = fixture();
        let mut app = fallback_pointer_app(state);
        let mut window = Window::default();
        window.resolution.set(1920., 1080.);
        app.world_mut().spawn((window, PrimaryWindow));
        app.insert_resource(ActiveMapTool::FallbackDraw)
            .insert_resource(DefensivePanel {
                source: Some(source),
                drawing: true,
                ..default()
            });
        let cells = crate::selection::drawing_tests::drag_over_counters(&mut app);
        let tool = app.world().resource::<DefensivePanel>();
        assert_eq!(tool.draft, cells);
        assert!(!tool.stroke);
        assert_eq!(tool.source, Some(source));
    }

    #[test]
    fn fallback_v12_near_line_pointer_selects_id_owner_and_consumes_map_click() {
        let (state, source, id) = fallback_ui_fixture();
        let baseline = state.clone();
        let (camera, transform) = fallback_test_camera();
        let cells = &state.fallback_plan(id).unwrap().cells;
        let a = camera
            .world_to_viewport(
                &transform,
                crate::offensive::world_cell(&state, cells[0]).unwrap(),
            )
            .unwrap();
        let b = camera
            .world_to_viewport(
                &transform,
                crate::offensive::world_cell(&state, cells[1]).unwrap(),
            )
            .unwrap();
        let normal = Vec2::new(-(b - a).y, (b - a).x).normalize();
        let mut window = Window {
            resolution: bevy::window::WindowResolution::new(1280, 720),
            ..default()
        };
        window.set_cursor_position(Some((a + b) * 0.5 + normal * 10.));
        let mut app = fallback_pointer_app(state);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.world_mut().spawn((window, PrimaryWindow));
        app.world_mut()
            .spawn((camera, Camera3d::default(), transform));
        app.update();
        let panel = app.world().resource::<DefensivePanel>();
        assert_eq!(panel.selected_plan, Some(id));
        assert_eq!(panel.source, Some(source));
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            Some(ech_sim::FormationId::new(110))
        );
        assert!(
            app.world()
                .resource::<crate::frontline::FrontLinePointerCapture>()
                .blocks_map_pointer()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &baseline
        );
    }
    fn fallback_pointer_app(state: GameState) -> App {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<UiScale>()
            .init_resource::<DefensivePanel>()
            .init_resource::<crate::selection::MapSelection>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<ToolbarState>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<crate::offensive::OffensiveTool>()
            .init_resource::<crate::frontline::FrontLinePointerCapture>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<crate::toolbar::ToolbarPointerCapture>()
            .init_resource::<crate::selection::StackTrayState>()
            .init_resource::<crate::command_cards::CorpsCommandCardPointerCapture>()
            .init_resource::<crate::combat::CombatPointerCapture>()
            .add_systems(Update, pointer);
        app
    }
    #[test]
    fn fallback_v12_formation_entry_and_active_replan_queue_explicit_successor() {
        let (mut state, source, id) = fallback_ui_fixture();
        state.apply_command(&GameCommand::SetFallbackExecution {
            issuing_faction: ech_sim::FactionId::SideA,
            plan_id: id,
            action: FallbackAction::Execute,
        });
        let baseline = state.clone();
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .insert_resource(DefensivePanel {
                source: Some(source),
                ..default()
            })
            .init_resource::<CommandQueue>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<crate::selection::MapSelection>()
            .add_systems(Update, buttons);
        let button = app
            .world_mut()
            .spawn((
                Action::CurrentFallback,
                Interaction::Pressed,
                Visibility::Inherited,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().resource::<DefensivePanel>().selected_plan,
            Some(id)
        );
        app.world_mut()
            .entity_mut(button)
            .insert((Action::Edit, Interaction::None));
        app.update();
        app.world_mut()
            .entity_mut(button)
            .insert(Interaction::Pressed);
        app.update();
        assert!(app.world().resource::<DefensivePanel>().drawing);
        app.world_mut()
            .entity_mut(button)
            .insert((Action::Confirm, Interaction::None));
        app.update();
        app.world_mut()
            .entity_mut(button)
            .insert(Interaction::Pressed);
        app.update();
        let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert!(
            matches!(commands.as_slice(), [GameCommand::SupersedeFallbackLine { plan_id, .. }] if *plan_id == id)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &baseline
        );
    }
}
