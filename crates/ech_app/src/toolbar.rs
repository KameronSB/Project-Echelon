use crate::session::SessionAppExt;
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
#[cfg(debug_assertions)]
mod stabilisation_probe;
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::{CommandResult, FrontLineCommandResult, GameCommand, UnitRole};

use crate::{
    combat::CombatPanelState,
    frontline::{
        DraftAction, FrontLineAuthoringMode as FrontMode, FrontLineToolState, formation_is_eligible,
    },
    operational_ui::{FormationSelection, InspectorFocus, InspectorState},
    selection::MapSelection,
    simulation::{CommandOutcome, CommandQueue, PresentationInvalidations, SimulationResource},
};

#[path = "toolbar_icons.rs"]
mod icons;
mod manual;
mod room;
pub(crate) use room::{
    open_offensive, open_plan, open_reserves, phase_label, reserve_command, room_size,
};

const COMPACT_TOOLBAR_WIDTH: f32 = 500.0;
const SELECTION_TOOLBAR_HEIGHT: f32 = 180.0;
const CREATE_CORPS_BUTTON_WIDTH: f32 = 112.0;
const FORM_ARMY_BUTTON_WIDTH: f32 = 104.0;
const OFFENSIVE_TOOLBAR_WIDTH: f32 = 424.0;
const OFFENSIVE_TOOLBAR_HEIGHT: f32 = 228.0;
const ICON_BUTTON_WIDTH: f32 = 44.0;

const TOOLBAR_LEFT: f32 = 404.0;
const TOOLBAR_BOTTOM: f32 = 12.0;
const TOOLBAR_WIDTH: f32 = 820.0;
const TOOLBAR_HEIGHT: f32 = 92.0;
const TOOLBAR_TOOLTIP_BOTTOM: f32 = 98.0;
const TOOLBAR_TOOLTIP_MAX_WIDTH: f32 = 430.0;

pub(crate) struct ContextualToolbarPlugin;

impl Plugin for ContextualToolbarPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(debug_assertions)]
        if std::env::var_os("ECH_COMMAND_STABILISATION_PROBE").is_some() {
            app.add_session_systems(
                Update,
                stabilisation_probe::run
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::clock::GameplayCommandCollection::Toolbar),
            );
        }
        app.init_session_resource::<ToolbarState>()
            .init_session_resource::<ToolbarPointerCapture>()
            .init_session_resource::<ActiveMapTool>()
            .init_session_resource::<ToolbarUiCache>()
            .init_session_resource::<ToolbarTooltipDelay>()
            .init_session_resource::<room::Room>()
            .add_session_systems(Startup, setup_toolbar)
            .add_session_systems(
                Update,
                clamp_toolbar.after(crate::clock::GameplayCommandCollection::Toolbar),
            )
            .add_session_systems(
                Update,
                (
                    derive_toolbar_state,
                    update_toolbar_nodes,
                    handle_toolbar_buttons,
                    room::refresh,
                    icons::tint,
                    update_button_visuals,
                    update_toolbar_pointer_capture,
                )
                    .chain()
                    .in_set(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied),
            );
        #[cfg(debug_assertions)]
        if matches!(
            std::env::var("ECH_COMMAND_UI_PROBE").as_deref(),
            Ok("1" | "startup")
        ) {
            app.add_session_systems(
                Update,
                native_command_probe.before(crate::clock::GameplayCommandCollection::Toolbar),
            );
        }
        #[cfg(debug_assertions)]
        if std::env::var("ECH_COHESION_UI_PROBE").as_deref() == Ok("1") {
            app.add_session_systems(
                Update,
                native_cohesion_probe.before(crate::clock::GameplayCommandCollection::Toolbar),
            );
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ToolbarContext {
    #[default]
    Hidden,
    UnitSelection,
    FormationSelection,
    /// Local browsing keeps explicit hierarchy sources available without map orders.
    GroupingSelection,
    FrontLineSelection,
    FrontLineDrawing,
    FrontLineEditing,
    CombatSelection,
    OffensivePlan,
    FrontLineObjective,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Resource)]
pub(crate) enum ActiveMapTool {
    #[default]
    None,
    Move,
    Attack,
    Rail,
    FrontLineDraw,
    FrontLineEdit,
    ObjectivePick,
    OffensiveDraw,
    OffensiveEdit,
    FallbackDraw,
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct ToolbarState {
    context: ToolbarContext,
}

impl ToolbarState {
    pub(crate) const fn context(&self) -> ToolbarContext {
        self.context
    }

    pub(crate) fn activate(&mut self, context: ToolbarContext) {
        self.context = context;
    }
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct ToolbarPointerCapture {
    active: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ToolbarUiStamp {
    context: ToolbarContext,
    map_tool: ActiveMapTool,
    attack_target: Option<ech_core::MicroHexCoord>,
    effective_battalions: Option<usize>,
    player: Option<ech_sim::FactionId>,
    units: Vec<ech_sim::UnitId>,
    unit_commands: Vec<UnitCommandUiState>,
    formation: Option<ech_sim::FormationId>,
    formation_group: Vec<ech_sim::FormationId>,
    formation_front_line: Option<ech_sim::FrontLineOrderId>,
    selected_front_line: Option<ech_sim::FrontLineOrderId>,
    selected_front_line_order_revision: Option<u64>,
    selected_front_line_participation_revision: Option<u64>,
    selected_front_line_deployment_revision: Option<u64>,
    selected_front_line_unit_revision: u64,
    draft_revision: u64,
    selected_front_line_projection_revision: Option<u64>,
    selected_front_line_effective_generation: Option<u64>,
    contextual_feedback_revision: u64,
    offensive_revision: u64,
    offensive_plan_revision: Option<u64>,
    oob_revisions: (u64, u64, u64),
    hierarchy_source_revisions: (u64, u64),
    rail_revision: u64,
    mixed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct UnitCommandUiState {
    unit_id: ech_sim::UnitId,
    has_active_order: bool,
    attack_readiness: Result<(), ech_sim::AttackUnitFailureReason>,
    commanded_formation: Option<ech_sim::FormationId>,
}

#[derive(Default, Resource)]
struct ToolbarUiCache {
    stamp: Option<ToolbarUiStamp>,
    active_rail: bool,
    rail_strip_width: Option<(ToolbarContext, f32)>,
    roster: Option<([u64; 4], usize)>,
    selected_front_line_deployment: Option<(ech_sim::FrontLineOrderId, u64)>,
    selected_front_line_unit_ids: Vec<ech_sim::UnitId>,
    selected_front_line_unit_revision: u64,
    #[cfg(test)]
    rebuild_count: u64,
}

impl ToolbarUiCache {
    /// The inspector owns the focused single-command count. A mixed selection
    /// needs its own canonical total, keyed by effective membership and losses.
    fn effective_count(
        &mut self,
        sim: &SimulationResource,
        formations: &FormationSelection,
        summary: Option<&crate::operational_ui::FormationSummaryCache>,
    ) -> Option<usize> {
        let primary = formations.selected()?;
        if formations.iter().len() == 1
            && let Some(count) = summary.and_then(|s| s.battalions(sim, primary))
        {
            return Some(count);
        }
        let state = sim.state();
        let stamp = [
            formations.revision(),
            state.oob_structure_revision(),
            state.operational_membership_revision(),
            state.manoeuvre_roster_revision(),
        ];
        if let Some((old, count)) = self.roster
            && stamp == old
        {
            return Some(count);
        }
        let count = formations
            .iter()
            .flat_map(|id| state.effective_operational_manoeuvre_battalion_ids(id))
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        self.roster = Some((stamp, count));
        Some(count)
    }
}

impl ToolbarPointerCapture {
    pub(crate) const fn blocks_map_pointer(&self) -> bool {
        self.active
    }

    #[cfg(test)]
    pub(crate) fn activate_for_test(&mut self) {
        self.active = true;
    }
}

pub(crate) fn cursor_over_toolbar(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
    context: ToolbarContext,
) -> bool {
    context != ToolbarContext::Hidden
        && ui.contains_bottom_left(
            cursor,
            toolbar_left(ui, context),
            TOOLBAR_BOTTOM,
            toolbar_width(context),
            toolbar_height(context),
        )
}

fn toolbar_left(ui: crate::ui_theme::UiScaleContext, context: ToolbarContext) -> f32 {
    TOOLBAR_LEFT.min((ui.logical_size().x - toolbar_width(context) - 12.0).max(12.0))
}

fn clamp_toolbar(
    hud: Option<Res<crate::hud::HudLayout>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<bevy::ui::UiScale>,
    toolbar: Res<ToolbarState>,
    mut roots: Query<&mut Node, With<ToolbarRoot>>,
) {
    if hud.is_some() {
        return;
    }
    if let Ok(window) = windows.single()
        && let Ok(mut node) = roots.single_mut()
    {
        let left = px(toolbar_left(
            crate::ui_theme::UiScaleContext::from_window(window, scale.0),
            toolbar.context,
        ));
        if node.left != left {
            node.left = left;
        }
    }
}

fn toolbar_width(context: ToolbarContext) -> f32 {
    match context {
        ToolbarContext::FormationSelection | ToolbarContext::GroupingSelection => {
            COMPACT_TOOLBAR_WIDTH
        }
        ToolbarContext::OffensivePlan | ToolbarContext::FrontLineObjective => {
            OFFENSIVE_TOOLBAR_WIDTH
        }
        _ => TOOLBAR_WIDTH,
    }
}

const fn toolbar_height(context: ToolbarContext) -> f32 {
    if matches!(
        context,
        ToolbarContext::OffensivePlan | ToolbarContext::FrontLineObjective
    ) {
        OFFENSIVE_TOOLBAR_HEIGHT
    } else if selection_context(context) {
        SELECTION_TOOLBAR_HEIGHT
    } else {
        TOOLBAR_HEIGHT
    }
}

const fn selection_context(context: ToolbarContext) -> bool {
    matches!(
        context,
        ToolbarContext::UnitSelection
            | ToolbarContext::FormationSelection
            | ToolbarContext::GroupingSelection
    )
}

#[derive(Clone, Copy, Component, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ToolbarAction {
    Move,
    Attack,
    Rail,
    CancelRail,
    Halt,
    SelectParent,
    ResumePlan,
    SelectCombatUnits,
    SelectParticipants,
    SelectCommandedFormation,
    CreateCorps,
    FormArmy,
    CreateBattleGroup,
    ToggleReserveFormation,
    CommitReserveFormation,
    FrontLine,
    OffensiveLine,
    AddObjective,
    CautiousPosture,
    BalancedPosture,
    AggressivePosture,
    NoReserve,
    AutoReserve,
    TenPercentReserve,
    TwentyPercentReserve,
    ThirtyPercentReserve,
    ObjectiveEnemyHandling,
    BalancedEnemyHandling,
    ReductionEnemyHandling,
    NoExploitation,
    LimitedExploitation,
    HighlightAll,
    HighlightHold,
    HighlightAttack,
    HighlightSupport,
    HighlightReserve,
    HighlightExploiting,
    SelectReserveCohort,
    SelectWaitingReserves,
    OffensiveDetails,

    ExecuteOffensive,
    PauseOffensive,
    ResumeOffensive,
    CancelExecution,
    EditOffensive,
    DeleteOffensive,
    CloseOffensive,
    ConfirmOffensive,
    CancelOffensive,
    EditFrontLine,
    DeleteFrontLine,
    DeselectFrontLine,
    AssignToFront,
    RemoveFromFront,
    Draft(DraftAction),
    ConfirmFrontLine,
    CancelFrontLine,
    CloseCombat,
    Defence,
    Fallback,
    Relocate,
    Organise,
    Capture,
    PlanSettings,
    Reserves,
    PrevFormation,
    NextFormation,
    ShowFormation,
    InspectCorps,
    ParentPlan,
    AutomaticPolicy,
}

const ACTIONS: [ToolbarAction; 60] = [
    ToolbarAction::Move,
    ToolbarAction::Attack,
    ToolbarAction::Halt,
    ToolbarAction::SelectCombatUnits,
    ToolbarAction::SelectCommandedFormation,
    ToolbarAction::CreateBattleGroup,
    ToolbarAction::CreateCorps,
    ToolbarAction::FormArmy,
    ToolbarAction::ToggleReserveFormation,
    ToolbarAction::CommitReserveFormation,
    ToolbarAction::FrontLine,
    ToolbarAction::OffensiveLine,
    ToolbarAction::AddObjective,
    ToolbarAction::CautiousPosture,
    ToolbarAction::BalancedPosture,
    ToolbarAction::AggressivePosture,
    ToolbarAction::NoReserve,
    ToolbarAction::AutoReserve,
    ToolbarAction::TenPercentReserve,
    ToolbarAction::TwentyPercentReserve,
    ToolbarAction::ThirtyPercentReserve,
    ToolbarAction::ObjectiveEnemyHandling,
    ToolbarAction::BalancedEnemyHandling,
    ToolbarAction::ReductionEnemyHandling,
    ToolbarAction::NoExploitation,
    ToolbarAction::LimitedExploitation,
    ToolbarAction::HighlightAll,
    ToolbarAction::HighlightHold,
    ToolbarAction::HighlightAttack,
    ToolbarAction::HighlightSupport,
    ToolbarAction::HighlightReserve,
    ToolbarAction::HighlightExploiting,
    ToolbarAction::SelectReserveCohort,
    ToolbarAction::SelectWaitingReserves,
    ToolbarAction::OffensiveDetails,
    ToolbarAction::ExecuteOffensive,
    ToolbarAction::PauseOffensive,
    ToolbarAction::ResumeOffensive,
    ToolbarAction::CancelExecution,
    ToolbarAction::EditOffensive,
    ToolbarAction::DeleteOffensive,
    ToolbarAction::CloseOffensive,
    ToolbarAction::ConfirmOffensive,
    ToolbarAction::CancelOffensive,
    ToolbarAction::EditFrontLine,
    ToolbarAction::DeleteFrontLine,
    ToolbarAction::DeselectFrontLine,
    ToolbarAction::AssignToFront,
    ToolbarAction::RemoveFromFront,
    ToolbarAction::Draft(DraftAction::Mode(FrontMode::Automatic)),
    ToolbarAction::Draft(DraftAction::Mode(FrontMode::Endpoints)),
    ToolbarAction::Draft(DraftAction::Mode(FrontMode::Freehand)),
    ToolbarAction::Draft(DraftAction::Start),
    ToolbarAction::Draft(DraftAction::End),
    ToolbarAction::Draft(DraftAction::Replace),
    ToolbarAction::Draft(DraftAction::Undo),
    ToolbarAction::Draft(DraftAction::Redo),
    ToolbarAction::ConfirmFrontLine,
    ToolbarAction::CancelFrontLine,
    ToolbarAction::CloseCombat,
];

impl ToolbarAction {
    const fn role_filter(self) -> Option<crate::offensive::RoleFilter> {
        use crate::offensive::RoleFilter;
        match self {
            Self::HighlightAll => Some(RoleFilter::All),
            Self::HighlightHold => Some(RoleFilter::Hold),
            Self::HighlightAttack => Some(RoleFilter::Attack),
            Self::HighlightSupport => Some(RoleFilter::Support),
            Self::HighlightReserve => Some(RoleFilter::Reserve),
            Self::HighlightExploiting => Some(RoleFilter::Exploiting),
            _ => None,
        }
    }
    const fn role_slot(self) -> Option<u16> {
        match self {
            Self::HighlightAll => Some(0),
            Self::HighlightHold => Some(1),
            Self::HighlightAttack => Some(2),
            Self::HighlightSupport => Some(3),
            Self::HighlightReserve => Some(4),
            Self::HighlightExploiting => Some(5),
            Self::SelectReserveCohort => Some(6),
            Self::SelectWaitingReserves => Some(7),
            _ => None,
        }
    }

    const fn reserve_policy(self) -> Option<ech_sim::OffensiveReservePolicy> {
        use ech_sim::OffensiveReservePolicy as Policy;
        match self {
            Self::NoReserve => Some(Policy::None),
            Self::AutoReserve => Some(Policy::Auto),
            Self::TenPercentReserve => Some(Policy::Percent10),
            Self::TwentyPercentReserve => Some(Policy::Percent20),
            Self::ThirtyPercentReserve => Some(Policy::Percent30),
            _ => None,
        }
    }

    const fn enemy_handling(self) -> Option<ech_sim::OffensiveEnemyHandling> {
        use ech_sim::OffensiveEnemyHandling as Policy;
        match self {
            Self::ObjectiveEnemyHandling => Some(Policy::ObjectivePriority),
            Self::BalancedEnemyHandling => Some(Policy::Balanced),
            Self::ReductionEnemyHandling => Some(Policy::ReductionPriority),
            _ => None,
        }
    }

    const fn enemy_handling_slot(self) -> Option<u16> {
        match self {
            Self::ObjectiveEnemyHandling => Some(0),
            Self::BalancedEnemyHandling => Some(1),
            Self::ReductionEnemyHandling => Some(2),
            _ => None,
        }
    }

    const fn exploitation_policy(self) -> Option<ech_sim::OffensiveExploitationPolicy> {
        use ech_sim::OffensiveExploitationPolicy as Policy;
        match self {
            Self::NoExploitation => Some(Policy::None),
            Self::LimitedExploitation => Some(Policy::Limited),
            _ => None,
        }
    }

    const fn policy_slot(self) -> Option<u16> {
        match self {
            Self::NoReserve => Some(0),
            Self::AutoReserve => Some(1),
            Self::TenPercentReserve => Some(2),
            Self::TwentyPercentReserve => Some(3),
            Self::ThirtyPercentReserve => Some(4),
            Self::NoExploitation => Some(5),
            Self::LimitedExploitation => Some(6),
            Self::OffensiveDetails => Some(7),
            _ => None,
        }
    }

    const fn posture(self) -> Option<ech_sim::OffensivePosture> {
        use ech_sim::OffensivePosture;
        match self {
            Self::CautiousPosture => Some(OffensivePosture::Cautious),
            Self::BalancedPosture => Some(OffensivePosture::Balanced),
            Self::AggressivePosture => Some(OffensivePosture::Aggressive),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Move => "Move only",
            Self::Attack => "Attack only",
            Self::Rail => "Rail",
            Self::CancelRail => "Stop rail",
            Self::Halt => "Halt",
            Self::SelectParent => "Parent",
            Self::ResumePlan => "Resume plan",
            Self::SelectCombatUnits => "Select combat units",
            Self::SelectParticipants => "Select participants",
            Self::SelectCommandedFormation => "Select formation",
            Self::CreateCorps => "+ New Corps",
            Self::FormArmy => "+ New Army",
            Self::CreateBattleGroup => "Create battle group",
            Self::ToggleReserveFormation => "Designate / remove Operational Reserve",
            Self::CommitReserveFormation => "Commit reserve formation",
            Self::CautiousPosture => "Cautious",
            Self::BalancedPosture => "Balanced",
            Self::AggressivePosture => "Aggressive",
            Self::NoReserve => "Reserve: None",
            Self::AutoReserve => "Reserve: Auto",
            Self::TenPercentReserve => "Reserve: 10%",
            Self::TwentyPercentReserve => "Reserve: 20%",
            Self::ThirtyPercentReserve => "Reserve: 30%",
            Self::ObjectiveEnemyHandling => "Objective",
            Self::BalancedEnemyHandling => "Balanced",
            Self::ReductionEnemyHandling => "Reduction",
            Self::NoExploitation => "Exploitation: None",
            Self::LimitedExploitation => "Exploitation: Limited",
            Self::HighlightAll => "Highlight All participants",
            Self::HighlightHold => "Highlight Hold",
            Self::HighlightAttack => "Highlight Attack",
            Self::HighlightSupport => "Highlight Support",
            Self::HighlightReserve => "Highlight Reserve waiting",
            Self::HighlightExploiting => "Highlight Committed / Exploiting",
            Self::SelectReserveCohort => "Select Reserve Cohort",
            Self::SelectWaitingReserves => "Select Uncommitted Reserves",
            Self::OffensiveDetails => "Next operational detail",

            Self::ExecuteOffensive => "Execute",
            Self::PauseOffensive => "Pause",
            Self::ResumeOffensive => "Resume",
            Self::CancelExecution => "Cancel Execution",
            Self::OffensiveLine => "Offensive Line",
            Self::AddObjective => "Add objective",
            Self::EditOffensive => "Edit Objective",
            Self::DeleteOffensive => "Delete Objective",
            Self::CloseOffensive => "< Deselect",
            Self::ConfirmOffensive => "+ Confirm",
            Self::CancelOffensive => "X Cancel drawing",
            Self::FrontLine => "Front Line",
            Self::EditFrontLine => "/ Edit",
            Self::DeleteFrontLine => "X Delete",
            Self::DeselectFrontLine => "< Deselect",
            Self::AssignToFront => "+ Assign to Front",
            Self::RemoveFromFront => "- Remove from Front",
            Self::Draft(action) => match action {
                DraftAction::Mode(FrontMode::Automatic) => "Automatic",
                DraftAction::Mode(FrontMode::Endpoints) => "Endpoints",
                DraftAction::Mode(FrontMode::Freehand) => "Freehand",
                DraftAction::Start => "Start",
                DraftAction::End => "End",
                DraftAction::Replace => "Replace",
                DraftAction::Undo => "Undo",
                DraftAction::Redo => "Redo",
            },
            Self::ConfirmFrontLine => "+ Confirm",
            Self::CancelFrontLine => "X Cancel",
            Self::CloseCombat => "Close battle",
            Self::Defence => "Defence",
            Self::Fallback => "Fallback",
            Self::Relocate => "Relocate",
            Self::Organise => "Organise",
            Self::Capture => "Capture and Hold",
            Self::PlanSettings => "Plan settings",
            Self::Reserves => "Reserves",
            Self::PrevFormation => "Previous",
            Self::NextFormation => "Next",
            Self::ShowFormation => "Select on map",
            Self::InspectCorps => "Inspect Corps",
            Self::ParentPlan => "Army plan",
            Self::AutomaticPolicy => "Set policy",
        }
    }

    const fn icon(self) -> Option<icons::CommandIcon> {
        use icons::CommandIcon as Icon;
        Some(match self {
            Self::Defence => Icon::Defence,
            Self::Fallback => Icon::Fallback,
            Self::Capture => Icon::Capture,
            Self::AddObjective => Icon::Hold,
            Self::Relocate | Self::Move => Icon::Relocate,
            Self::Organise | Self::SelectCommandedFormation | Self::CreateBattleGroup => {
                Icon::Hierarchy
            }
            Self::PlanSettings | Self::ParentPlan => Icon::Details,
            Self::Reserves => Icon::SelectReserves,
            Self::EditFrontLine => Icon::Edit,
            Self::DeleteFrontLine => Icon::Delete,
            Self::AssignToFront => Icon::Corps,
            Self::RemoveFromFront => Icon::SelectWaiting,
            Self::Attack => Icon::Aggressive,
            Self::Rail => Icon::Rail,
            Self::CancelRail => Icon::Stop,
            Self::Halt => Icon::Stop,
            Self::SelectParent => Icon::Hierarchy,
            Self::ResumePlan => Icon::Resume,
            Self::ConfirmFrontLine | Self::ConfirmOffensive => Icon::Confirm,
            Self::CancelFrontLine
            | Self::CancelOffensive
            | Self::CloseCombat
            | Self::DeselectFrontLine => Icon::Close,
            Self::SelectCombatUnits | Self::SelectParticipants => Icon::Units,
            Self::CreateCorps | Self::FormArmy => Icon::Corps,
            Self::ToggleReserveFormation => Icon::SelectReserves,
            Self::CommitReserveFormation => Icon::Execute,
            Self::FrontLine => Icon::Front,
            Self::OffensiveLine => Icon::Offensive,
            Self::CautiousPosture => Icon::Cautious,
            Self::BalancedPosture => Icon::Balanced,
            Self::AggressivePosture => Icon::Aggressive,
            Self::NoReserve => Icon::NoReserve,
            Self::AutoReserve => Icon::AutoReserve,
            Self::TenPercentReserve => Icon::TenPercentReserve,
            Self::TwentyPercentReserve => Icon::TwentyPercentReserve,
            Self::ThirtyPercentReserve => Icon::ThirtyPercentReserve,
            Self::NoExploitation => Icon::NoExploitation,
            Self::LimitedExploitation => Icon::LimitedExploitation,
            Self::HighlightAll => Icon::Role(crate::offensive::RoleFilter::All),
            Self::HighlightHold => Icon::Role(crate::offensive::RoleFilter::Hold),
            Self::HighlightAttack => Icon::Role(crate::offensive::RoleFilter::Attack),
            Self::HighlightSupport => Icon::Role(crate::offensive::RoleFilter::Support),
            Self::HighlightReserve => Icon::Role(crate::offensive::RoleFilter::Reserve),
            Self::HighlightExploiting => Icon::Role(crate::offensive::RoleFilter::Exploiting),
            Self::SelectReserveCohort => Icon::SelectReserves,
            Self::SelectWaitingReserves => Icon::SelectWaiting,
            Self::OffensiveDetails => Icon::Details,

            Self::ExecuteOffensive => Icon::Execute,
            Self::PauseOffensive => Icon::Pause,
            Self::ResumeOffensive => Icon::Resume,
            Self::CancelExecution => Icon::Stop,
            Self::EditOffensive => Icon::Edit,
            Self::DeleteOffensive => Icon::Delete,
            Self::CloseOffensive => Icon::Close,
            _ => return None,
        })
    }

    const fn hierarchy_action(self) -> bool {
        matches!(self, Self::CreateCorps | Self::FormArmy)
    }

    const fn button_width(self) -> f32 {
        if let Self::Draft(action) = self {
            match action {
                DraftAction::Mode(_) => 88.,
                DraftAction::Replace => 74.,
                _ => 56.,
            }
        } else if self.enemy_handling_slot().is_some() {
            132.0
        } else if matches!(self, Self::CreateCorps) {
            CREATE_CORPS_BUTTON_WIDTH
        } else if matches!(self, Self::FormArmy) {
            FORM_ARMY_BUTTON_WIDTH
        } else if self.icon().is_some() {
            ICON_BUTTON_WIDTH
        } else if matches!(self, Self::ConfirmOffensive | Self::CancelOffensive) {
            120.0
        } else {
            136.0
        }
    }

    const fn shortcut(self) -> Option<&'static str> {
        match self {
            Self::Halt => Some("H"),
            Self::Draft(DraftAction::Undo) => Some("Ctrl+Z"),
            Self::Draft(DraftAction::Redo) => Some("Ctrl+Y or Ctrl+Shift+Z"),
            Self::ConfirmFrontLine | Self::ConfirmOffensive => Some("Enter"),
            Self::CancelFrontLine | Self::CancelOffensive | Self::CloseCombat => Some("Escape"),
            _ => None,
        }
    }

    fn tooltip_message(self, state: &ToolbarButtonState) -> String {
        let mut text = format!(
            "{}{}\n{}",
            self.label(),
            if state.enabled { "" } else { " unavailable" },
            self.tooltip()
        );
        if let Some(reason) = &state.disabled_reason {
            text.push_str(&format!("\n{reason}"));
        }
        if let Some(subject) = &state.subject {
            text.push('\n');
            text.push_str(subject);
        }
        if state.selected {
            text.push_str("\nSelected / current state.");
        }
        if let Some(shortcut) = self.shortcut() {
            text.push_str(&format!("\nShortcut: {shortcut}"));
        }
        text
    }

    const fn tooltip(self) -> &'static str {
        match self {
            Self::AddObjective => {
                "Attach a Hold or Capture and Hold objective to this formation frontline. Preview the exact target and explicitly confirm any ownership handoff."
            }
            Self::Move => {
                "Right-click for movement only. Shift queues a waypoint. The selected units hold on arrival until Resume plan. Click again to return to contextual orders."
            }
            Self::Rail => {
                "Strategic redeployment. Right-click friendly ground to send or redirect this selection. Stations are chosen automatically. Hover a station for capacity. Click Rail again to restore march and attack."
            }
            Self::CancelRail => {
                "Cancel rail orders for selected travellers. Units already aboard need a safe place to unload. Use Resume plan after they return to the map."
            }
            Self::Attack => {
                "Right-click an adjacent enemy to attack with eligible selected units. They stay under manual control until Resume plan. Click again for contextual orders."
            }
            Self::Halt => {
                "Clear active movement plans and advance destinations for the selected units."
            }
            Self::SelectCombatUnits => {
                "Select the current on-map battalions in this command. Open Reports on the commander shelf to inspect direct subordinates instead."
            }
            Self::SelectParticipants => {
                "Select on-map battalions in this frontline deployment or offensive execution snapshot. An Army uses its delegated Corps, including active overrides. This leaves orders unchanged."
            }
            Self::SelectCommandedFormation => "Open the formation commanded by this HQ unit.",
            Self::SelectParent => {
                "Select the current operational parent. Repeat to step through Regiment, Division, Corps and Army. Shared commands are selected only once."
            }
            Self::ResumePlan => {
                "Release manual orders and holds for this selection. Stop remaining waypoints and let existing duties resume. Battles continue."
            }
            Self::FormArmy => {
                "Form an Army, preserve selected Corps and create missing Corps using combat power and locality. The resulting structure appears in the command tree."
            }
            Self::CreateBattleGroup => {
                "Ctrl-select individual Battalions, choose an existing friendly host and preview temporary loans. The host keeps its HQ and existing command controls."
            }
            Self::ToggleReserveFormation => {
                "Designate this capable formation as its parent command's coherent reserve, or remove its designation."
            }
            Self::CommitReserveFormation => {
                "Release the reserve as a formation. An Army also requests execution of the Corps’ existing delegated objective."
            }
            Self::CreateCorps => {
                "Create one Corps from the canonical selected Division and independent Regiment/Brigade commands."
            }
            Self::CautiousPosture => {
                "Requires favourable odds, higher Organisation and supported advances; holds more frontage."
            }
            Self::BalancedPosture => {
                "Coordinates local attacks with a reasonable advantage and limited exposure."
            }
            Self::AggressivePosture => {
                "Commits more force at weaker odds and accepts greater exposure; failed contacts still need reactivation."
            }
            Self::NoReserve => {
                "Withhold no operational reserve; all eligible participants remain available for normal local attacks."
            }
            Self::AutoReserve => {
                "Set the operational reserve target from the current posture and eligible participant count. Existing valid selections stay stable."
            }
            Self::TenPercentReserve => {
                "Withhold an operational reserve target of 10% of eligible participants, rounded down while leaving one available."
            }
            Self::TwentyPercentReserve => {
                "Withhold an operational reserve target of 20% of eligible participants, rounded down while leaving one available."
            }
            Self::ThirtyPercentReserve => {
                "Withhold an operational reserve target of 30% of eligible participants, rounded down while leaving one available."
            }
            Self::ObjectiveEnemyHandling => {
                "Enemy Handling: prioritise the main authored objective and retain bounded necessary local containment."
            }
            Self::BalancedEnemyHandling => {
                "Enemy Handling: continue the main objective and reduce nearby separated enemies only when local cost and odds permit."
            }
            Self::ReductionEnemyHandling => {
                "Enemy Handling: give local reduction greater priority within the operation's bounds. Temporary tasks never replace the main objective."
            }
            Self::NoExploitation => {
                "Keep normal coordinated local attacks and the chosen operational reserve. Do not deliberately commit reserves through breakthroughs."
            }
            Self::HighlightAll
            | Self::HighlightHold
            | Self::HighlightAttack
            | Self::HighlightSupport
            | Self::HighlightReserve
            | Self::HighlightExploiting => {
                "Toggle local role badges for this plan. Click the current filter again to hide badges. Ordinary unit selection stays unchanged."
            }
            Self::SelectReserveCohort => {
                "Select the current operational reserve cohort, including committed/exploiting and retained halted reserves. Local unit selection only; no orders or formation changes."
            }
            Self::SelectWaitingReserves => {
                "Select only current cohort members with the Reserve waiting role. Local unit selection only."
            }
            Self::OffensiveDetails => {
                "Cycle summary, retained Hold reasons, each breach and each reserve commitment. Shows typed reasons and stable IDs without running planners."
            }
            Self::LimitedExploitation => {
                "Allow selected reserves to exploit a secured local breach within bounded depth and friendly connection rules. Failed contacts still require reactivation."
            }
            Self::ExecuteOffensive => {
                "Activate bounded offensive movement and attacks on the next simulation tick."
            }
            Self::PauseOffensive => {
                "Stop this plan's automatic actions; preserve objective and allocation."
            }
            Self::ResumeOffensive => "Explicitly resume the retained offensive allocation.",
            Self::CancelExecution => {
                "Stops the current advance but preserves the authored offensive objective."
            }
            Self::OffensiveLine => {
                "Draw or inspect an offensive objective linked to this formation's frontline."
            }
            Self::EditOffensive => "Redraw the fixed objective while preserving plan identity.",
            Self::DeleteOffensive => {
                "Deletes the offensive objective entirely. Execution must be cancelled first."
            }
            Self::CloseOffensive => "Close the objective inspector.",
            Self::ConfirmOffensive => {
                "Submit objective cells through the authoritative command queue."
            }
            Self::CancelOffensive => "Discard this drawing without changing the plan.",
            Self::FrontLine => "Assign or inspect this formation's defensive frontage.",
            Self::EditFrontLine => {
                "Edit the selected frontline without changing it until confirmation."
            }
            Self::DeleteFrontLine => "Delete the selected authoritative frontline order.",
            Self::DeselectFrontLine => "Close the frontline inspector.",
            Self::AssignToFront => {
                "Assign the selected direct subordinate formation to this Corps frontline."
            }
            Self::RemoveFromFront => {
                "Remove the selected formation from this Corps frontline without detaching it."
            }
            Self::Draft(action) => match action {
                DraftAction::Mode(FrontMode::Automatic) => {
                    "Click a boundary to preview a connected stretch of front."
                }
                DraftAction::Mode(FrontMode::Endpoints) => {
                    "Click the start and end of a connected boundary to preview a route."
                }
                DraftAction::Mode(FrontMode::Freehand) => {
                    "Drag along a boundary and release to preview the front."
                }
                DraftAction::Start => {
                    "Move the start of the draft along the boundary to extend or shorten it."
                }
                DraftAction::End => {
                    "Move the end of the draft along the boundary to extend or shorten it."
                }
                DraftAction::Replace => {
                    "Draw a replacement for the whole draft. The current order stays in effect until confirmed."
                }
                DraftAction::Undo => "Undo the last draft change.",
                DraftAction::Redo => "Restore the last change you undid.",
            },
            Self::ConfirmFrontLine => {
                "Check the draft against the current boundary and submit the order."
            }
            Self::CancelFrontLine => "Discard this draft and leave existing orders unchanged.",
            Self::CloseCombat => "Close the selected combat presentation.",
            Self::Defence => {
                "Inspect coverage, policy and withdrawal. F5 toggles defence. When enabled, F6 cycles posture, F7 cycles reserve policy and F8 toggles counterattacks."
            }
            Self::Fallback => {
                "Draw a connected friendly rear line or inspect the current withdrawal. Movement requires explicit execution."
            }
            Self::Relocate => {
                "Review a march with facing or an advanced tactical plan. For a manual order, simply right-click the map. Shift-right queues a waypoint."
            }
            Self::Organise => "Manage operational reporting lines or create new commands.",
            Self::Capture => {
                "Set a Capture and Hold task on one target hex. If the source already owns a task, inspect it before editing."
            }
            Self::PlanSettings => {
                "Open the plan, its policy selectors and delegated Corps responsibilities."
            }
            Self::Reserves => {
                "Inspect reserve policy or designate, release and commit a direct subordinate formation."
            }
            Self::PrevFormation => {
                "Inspect the preceding subordinate without changing the map selection."
            }
            Self::NextFormation => {
                "Inspect the next subordinate without changing the map selection."
            }
            Self::ShowFormation => {
                "Select the listed battalions on the map. This issues no orders."
            }
            Self::InspectCorps => "Open this Corps’ active objective or its delegated sector.",
            Self::ParentPlan => "Return to the Army offensive directing this Corps.",
            Self::AutomaticPolicy => {
                "Review automatic allocation for the current operation. The defensive target uses eligible combat power."
            }
        }
    }
}

#[derive(Clone, Debug, Component, Eq, PartialEq)]
struct ToolbarButtonState {
    enabled: bool,
    selected: bool,
    disabled_reason: Option<String>,
    subject: Option<String>,
}

#[derive(Component)]
enum ToolbarMark {
    Selected,
    Disabled,
}

#[derive(Component)]
pub(crate) struct ToolbarRoot;

#[derive(Component)]
struct ToolbarInstruction;

#[derive(Component)]
struct ToolbarTooltip;

#[derive(Default, Resource)]
struct ToolbarTooltipDelay {
    hovered: Option<ToolbarAction>,
    shown: Option<(ToolbarAction, ToolbarButtonState)>,
    elapsed: std::time::Duration,
}

fn setup_toolbar(
    mut commands: Commands,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    if hud.is_some() {
        room::setup(&mut commands, &theme);
        return;
    }
    let mut root = commands.spawn((
        Name::new("Contextual command toolbar"),
        ToolbarRoot,
        crate::ui_theme::UiPointerSurface,
        GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
        ZIndex(10),
        Node {
            position_type: PositionType::Absolute,
            left: px(TOOLBAR_LEFT),
            bottom: px(TOOLBAR_BOTTOM),
            width: px(TOOLBAR_WIDTH),
            height: px(TOOLBAR_HEIGHT),
            padding: UiRect::all(px(8.0)),
            column_gap: px(7.0),
            border: UiRect::all(px(1.0)),
            align_items: AlignItems::FlexEnd,
            flex_wrap: FlexWrap::NoWrap,
            row_gap: px(6),
            ..default()
        },
        BackgroundColor(theme.panel_background),
        theme.panel_border(),
        Visibility::Hidden,
    ));

    root.with_children(|root| {
        root.spawn((
            ToolbarInstruction,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(theme.body_size),
                ..default()
            },
            TextColor(Color::srgb(0.8, 0.86, 0.94)),
            Node {
                position_type: PositionType::Absolute,
                left: px(9.),
                top: px(5.),
                flex_shrink: 0.,
                max_width: percent(96.0),
                ..default()
            },
        ));
        for action in ACTIONS {
            root.spawn((
                Name::new(format!("{} toolbar button", action.label())),
                Button,
                action,
                crate::ui_theme::UiButtonEnabled(true),
                ToolbarButtonState {
                    enabled: true,
                    selected: false,
                    disabled_reason: None,
                    subject: None,
                },
                Node {
                    position_type: if action.policy_slot().is_some()
                        || action.role_slot().is_some()
                        || action.enemy_handling_slot().is_some()
                    {
                        PositionType::Absolute
                    } else {
                        PositionType::Relative
                    },
                    left: if let Some(slot) = action.enemy_handling_slot() {
                        px(8.0 + f32::from(slot) * 137.0)
                    } else {
                        action
                            .policy_slot()
                            .or(action.role_slot())
                            .map_or(Val::Auto, |slot| {
                                px(8.0
                                    + f32::from(slot) * (ICON_BUTTON_WIDTH + 7.0)
                                    + if action.policy_slot().is_some() && slot >= 5 {
                                        6.0
                                    } else {
                                        0.0
                                    })
                            })
                    },
                    top: if action.enemy_handling_slot().is_some() {
                        px(32.0)
                    } else if action.role_slot().is_some() {
                        px(120.0)
                    } else if action.policy_slot().is_some() {
                        px(68.0)
                    } else {
                        Val::Auto
                    },
                    width: px(action.button_width()),
                    flex_shrink: 0.0,
                    border: UiRect::all(px(2.0)),
                    height: px(if action.enemy_handling_slot().is_some() {
                        28.0
                    } else {
                        42.0
                    }),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(theme.button_normal),
                theme.panel_border(),
                Visibility::Hidden,
            ))
            .with_children(|button| {
                if let Some(icon) = action.icon().filter(|_| !action.hierarchy_action()) {
                    icons::spawn_icon(button, icon);
                } else {
                    button.spawn((
                        Text::new(action.label()),
                        TextFont {
                            font_size: FontSize::Px(theme.body_size),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                }
                button.spawn((
                    ToolbarMark::Selected,
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: px(1.),
                        left: percent(30.),
                        width: percent(40.),
                        height: px(3.),
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                    Visibility::Hidden,
                    bevy::ui::FocusPolicy::Pass,
                ));
                button.spawn((
                    ToolbarMark::Disabled,
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(5.),
                        right: px(0.),
                        width: px(10.),
                        height: px(2.),
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::degrees(-45.)),
                    BackgroundColor(Color::WHITE),
                    Visibility::Hidden,
                    bevy::ui::FocusPolicy::Pass,
                ));
            });
        }
        root.spawn((
            ToolbarTooltip,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(theme.body_size),
                ..default()
            },
            TextColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                bottom: px(TOOLBAR_TOOLTIP_BOTTOM),
                max_width: px(TOOLBAR_TOOLTIP_MAX_WIDTH),
                padding: UiRect::all(px(7.0)),
                ..default()
            },
            BackgroundColor(theme.tooltip_background),
            Visibility::Hidden,
        ));
    });
}

fn derive_toolbar_state(
    inspector: Res<InspectorState>,
    units: Res<MapSelection>,
    formations: Res<FormationSelection>,
    front_line: Res<FrontLineToolState>,
    combat: Res<CombatPanelState>,
    mut toolbar: ResMut<ToolbarState>,
) {
    let fallback = toolbar_context(
        front_line.blocks_map_orders(),
        front_line.is_editing(),
        front_line.selected_order().is_some(),
        combat.selected().is_some(),
        inspector.focus(),
        !units.units().is_empty(),
        formations.selected().is_some(),
    );
    // Local membership is inspection, not a command roster. Only hierarchy
    // actions on the retained explicit sources remain available while browsing.
    if inspector.focus() == InspectorFocus::Local
        && matches!(
            fallback,
            ToolbarContext::Hidden | ToolbarContext::GroupingSelection
        )
    {
        toolbar.context = fallback;
        return;
    }
    if !toolbar_context_is_coherent(toolbar.context, &units, &formations, &front_line, &combat) {
        toolbar.context = fallback;
    }
}

fn toolbar_context_is_coherent(
    context: ToolbarContext,
    units: &MapSelection,
    formations: &FormationSelection,
    front_line: &FrontLineToolState,
    combat: &CombatPanelState,
) -> bool {
    match context {
        ToolbarContext::Hidden => {
            units.units().is_empty()
                && formations.selected().is_none()
                && front_line.selected_order().is_none()
                && combat.selected().is_none()
        }
        ToolbarContext::UnitSelection => !units.units().is_empty(),
        ToolbarContext::FormationSelection => formations.selected().is_some(),
        ToolbarContext::GroupingSelection => !units.units().is_empty() || !formations.is_empty(),
        ToolbarContext::FrontLineSelection => front_line.selected_order().is_some(),
        ToolbarContext::FrontLineDrawing => {
            front_line.blocks_map_orders() && !front_line.is_editing()
        }
        ToolbarContext::FrontLineEditing => front_line.is_editing(),
        ToolbarContext::CombatSelection => combat.selected().is_some(),
        ToolbarContext::OffensivePlan | ToolbarContext::FrontLineObjective => true,
    }
}

fn toolbar_context(
    drawing: bool,
    editing: bool,
    front_line_selected: bool,
    combat_selected: bool,
    inspector_focus: InspectorFocus,
    units_selected: bool,
    formation_selected: bool,
) -> ToolbarContext {
    if editing {
        ToolbarContext::FrontLineEditing
    } else if drawing {
        ToolbarContext::FrontLineDrawing
    } else if front_line_selected {
        ToolbarContext::FrontLineSelection
    } else if combat_selected {
        ToolbarContext::CombatSelection
    } else if inspector_focus == InspectorFocus::Formation && formation_selected {
        ToolbarContext::FormationSelection
    } else if inspector_focus == InspectorFocus::Unit && units_selected {
        ToolbarContext::UnitSelection
    } else if inspector_focus == InspectorFocus::Local && (units_selected || formation_selected) {
        ToolbarContext::GroupingSelection
    } else {
        ToolbarContext::Hidden
    }
}

fn offensive_action_state(
    action: ToolbarAction,
    drawing: bool,
    plan: Option<&ech_sim::OffensivePlan>,
    state: &ech_sim::GameState,
    can_confirm: bool,
) -> (bool, bool, Option<String>) {
    use ech_sim::OffensiveExecutionPhase as Phase;
    if drawing {
        let shown = matches!(
            action,
            ToolbarAction::ConfirmOffensive | ToolbarAction::CancelOffensive
        );
        let enabled = shown && (action != ToolbarAction::ConfirmOffensive || can_confirm);
        return (
            shown,
            enabled,
            (shown && !enabled).then(|| "Draw a valid connected objective first.".to_owned()),
        );
    }
    let Some(plan) = plan else {
        return (false, false, None);
    };
    let shown = (action == ToolbarAction::EditOffensive
        && state.corps_can_receive_objective(plan.owner))
        || action.posture().is_some()
        || action.policy_slot().is_some()
        || action.role_slot().is_some()
        || action.enemy_handling().is_some()
        || action == ToolbarAction::CloseOffensive
        || matches!(
            (plan.execution.phase, action),
            (
                Phase::Planned,
                ToolbarAction::ExecuteOffensive
                    | ToolbarAction::EditOffensive
                    | ToolbarAction::DeleteOffensive
            ) | (
                Phase::Active,
                ToolbarAction::PauseOffensive | ToolbarAction::CancelExecution
            ) | (
                Phase::Paused,
                ToolbarAction::ResumeOffensive | ToolbarAction::CancelExecution
            ) | (
                Phase::Completed,
                ToolbarAction::EditOffensive | ToolbarAction::DeleteOffensive
            )
        );
    let point_edit_blocked = action == ToolbarAction::EditOffensive
        && state
            .objective_for_source(plan.source)
            .is_some_and(|objective| {
                objective.phase != ech_sim::FrontLineObjectivePhase::Cleared
                    && objective.offensive_plan == Some(plan.id)
            });
    let blocked = point_edit_blocked
        || matches!(
            action,
            ToolbarAction::ExecuteOffensive | ToolbarAction::ResumeOffensive
        ) && state.offensive_plan_status(plan.id) != Some(ech_sim::OffensivePlanStatus::Ready);
    (
        shown,
        shown && !blocked,
        (shown && blocked).then(|| if point_edit_blocked {
            "Return to the frontline and choose View task, then Edit objective or Cancel objective.".to_owned()
        } else { match state.offensive_plan_status(plan.id) {
            Some(ech_sim::OffensivePlanStatus::Blocked(reason)) => {
                crate::offensive::block_reason_text(reason)
            }
            _ => "The offensive objective is unavailable.".to_owned(),
        }}),
    )
}

#[cfg(test)]
fn action_state(
    action: ToolbarAction,
    context: ToolbarContext,
    simulation: &SimulationResource,
    units: &MapSelection,
    formations: &FormationSelection,
    front_line: &FrontLineToolState,
) -> (bool, bool, Option<String>) {
    action_state_for_button(
        action, context, simulation, units, formations, front_line, &mut None,
    )
}

fn action_state_for_button(
    action: ToolbarAction,
    context: ToolbarContext,
    simulation: &SimulationResource,
    units: &MapSelection,
    formations: &FormationSelection,
    front_line: &FrontLineToolState,
    subject: &mut Option<String>,
) -> (bool, bool, Option<String>) {
    if action == ToolbarAction::CreateBattleGroup {
        let available = context == ToolbarContext::UnitSelection
            && crate::battle_groups::selection_unavailable(simulation, units).is_none();
        return (available, available, None);
    }
    // Battalion selection has no physical HQ to promote. Its similarly sized
    // group action occupies that slot and keeps the accepted toolbar bounds.
    if action == ToolbarAction::SelectCommandedFormation
        && crate::battle_groups::selection_unavailable(simulation, units).is_none()
    {
        return (false, false, None);
    }
    let participation =
        selected_front_line_participation_command(simulation, units, formations, front_line);
    let visible = matches!(
        (context, action),
        (
            ToolbarContext::UnitSelection,
            ToolbarAction::Move
                | ToolbarAction::Attack
                | ToolbarAction::Halt
                | ToolbarAction::SelectCommandedFormation
                | ToolbarAction::CreateCorps
                | ToolbarAction::FormArmy
        ) | (
            ToolbarContext::FormationSelection,
            ToolbarAction::SelectCombatUnits
                | ToolbarAction::CreateCorps
                | ToolbarAction::FormArmy
                | ToolbarAction::ToggleReserveFormation
                | ToolbarAction::CommitReserveFormation
                | ToolbarAction::FrontLine
                | ToolbarAction::OffensiveLine
        ) | (
            ToolbarContext::GroupingSelection,
            ToolbarAction::CreateCorps | ToolbarAction::FormArmy
        ) | (
            ToolbarContext::FrontLineSelection,
            ToolbarAction::OffensiveLine
                | ToolbarAction::AddObjective
                | ToolbarAction::EditFrontLine
                | ToolbarAction::DeleteFrontLine
                | ToolbarAction::DeselectFrontLine
        ) | (
            ToolbarContext::FrontLineDrawing | ToolbarContext::FrontLineEditing,
            ToolbarAction::Draft(_)
                | ToolbarAction::ConfirmFrontLine
                | ToolbarAction::CancelFrontLine
        ) | (ToolbarContext::CombatSelection, ToolbarAction::CloseCombat)
    ) || matches!(
        (context, action, participation.as_ref()),
        (
            ToolbarContext::FrontLineSelection,
            ToolbarAction::AssignToFront,
            Some(GameCommand::SetFrontLineParticipation {
                participating: true,
                ..
            })
        ) | (
            ToolbarContext::FrontLineSelection,
            ToolbarAction::RemoveFromFront,
            Some(GameCommand::SetFrontLineParticipation {
                participating: false,
                ..
            })
        )
    );
    if !visible {
        return (false, false, None);
    }
    let disabled = match action {
        ToolbarAction::Move | ToolbarAction::Attack | ToolbarAction::Halt
            if units.passengers_only(simulation) => Some(
                "Travellers are aboard. Choose Rail to redirect or Stop rail to unload safely.".to_owned(),
            ),
        ToolbarAction::AddObjective => crate::frontline_objective::player_source_for_context(simulation, formations, front_line).err(),
        ToolbarAction::Halt => (!units
            .units()
            .iter()
            .any(|id| has_active_movement_or_destination_intent(simulation, id)))
        .then(|| "No selected unit has an active movement or advance order.".to_owned()),
        ToolbarAction::Attack => {
            let ids = units.units().iter().collect::<Vec<_>>();
            if ids.is_empty() {
                Some("Select at least one combat unit.".to_owned())
            } else {
                let readiness = ids
                    .into_iter()
                    .map(|unit_id| simulation.state().attack_readiness(unit_id))
                    .collect::<Vec<_>>();
                readiness.iter().all(Result::is_err).then(|| {
                    readiness
                        .into_iter()
                        .find_map(Result::err)
                        .map(crate::operational_ui::attack_rejection_text)
                        .unwrap_or_else(|| "No selected unit is ready to attack.".to_owned())
                })
            }
        }
        ToolbarAction::SelectCommandedFormation => commanded_formation(simulation, units)
            .is_none()
            .then(|| "The selected unit does not command a formation.".to_owned()),
        ToolbarAction::CreateBattleGroup => crate::battle_groups::selection_unavailable(simulation, units),
        ToolbarAction::CreateCorps | ToolbarAction::FormArmy => {
            let intent = if action == ToolbarAction::CreateCorps { crate::hierarchy_input::HierarchyAction::CreateCorps } else { crate::hierarchy_input::HierarchyAction::FormArmy };
            match crate::hierarchy_input::preview_sources(intent, simulation, &crate::hierarchy_input::HierarchySources::capture(units, formations)) {
                Ok((_, count)) => { *subject = Some(format!("Command sources: {count} distinct formations.")); None }
                Err(reason) => Some(reason),
            }
        }
        ToolbarAction::ToggleReserveFormation | ToolbarAction::CommitReserveFormation => formations.selected().and_then(|id| simulation.state().oob().effective_parent(id, simulation.clock().elapsed())).is_none().then(|| "Select a subordinate command formation.".to_owned()),
        ToolbarAction::OffensiveLine => offensive_source(simulation.state(), formations, front_line)
            .and_then(|id| simulation.state().front_line_order(id))
            .map_or_else(|| Some("Create or select a source frontline first.".to_owned()), |line| {
                if simulation.state().offensive_plan_for_source(line.id()).is_some() { None }
                else if simulation.state().objective_for_source(line.id()).is_some_and(|objective| objective.phase != ech_sim::FrontLineObjectivePhase::Cleared) {
                    Some("This frontline has a point objective. Choose View task, then Edit objective or Cancel objective before creating an offensive.".to_owned())
                }
                else { simulation.state().offensive_source_eligibility(line.id(), line.owning_faction()).err().map(|e| e.to_string()) }
            }),
        ToolbarAction::FrontLine => formations.selected().map_or_else(
            || Some("Select an independently commandable formation.".to_owned()),
            |formation| {
                if simulation
                    .state()
                    .front_line_order_for_formation(formation)
                    .is_some()
                {
                    return None;
                }
                let Some(record) = simulation.state().oob().formation(formation) else {
                    return Some("The selected formation is unavailable.".to_owned());
                };
                if !formation_is_eligible(record) {
                    return Some(
                        "Select an independently commandable formation with a valid HQ or command host."
                            .to_owned(),
                    );
                }
                None
            },
        ),
        ToolbarAction::EditFrontLine if front_line.selected_order().is_some_and(|id| simulation.state().delegating_army_source(id).is_some()) =>
            Some("This Corps holds an Army sector. Select the Army and edit its frontline.".to_owned()),
        ToolbarAction::Draft(action) if !front_line.draft_action_enabled(action) => Some(
            match action {
                DraftAction::Undo => "No earlier draft to restore.",
                DraftAction::Redo => "No changes to redo.",
                DraftAction::Start | DraftAction::End => "Preview a front before adjusting its ends.",
                DraftAction::Replace => "Preview a front before replacing it.",
                DraftAction::Mode(_) => "Finish the current gesture first.",
            }.to_owned(),
        ),
        ToolbarAction::ConfirmFrontLine => (!front_line.proposal_ready()).then(|| front_line.draft_hint()),
        _ => None,
    };
    (true, disabled.is_none(), disabled)
}

fn commanded_formation(
    simulation: &SimulationResource,
    units: &MapSelection,
) -> Option<ech_sim::FormationId> {
    units
        .single_selected_unit()
        .and_then(|id| simulation.unit(id))
        .filter(|unit| unit.role() == UnitRole::Headquarters)
        .and_then(|unit| simulation.state().oob().hq_formation_for_unit(unit.id()))
        .map(ech_sim::FormationRecord::id)
}

fn has_active_movement_or_destination_intent(
    simulation: &SimulationResource,
    unit_id: ech_sim::UnitId,
) -> bool {
    simulation
        .order(unit_id)
        .is_some_and(|order| order.status().is_active())
        || simulation
            .state()
            .destination_intent(unit_id)
            .is_some_and(|intent| intent.status().is_active())
}

fn queue_halt_commands(
    simulation: &SimulationResource,
    units: &MapSelection,
    queue: &mut CommandQueue,
) {
    for unit_id in units.units().iter() {
        if has_active_movement_or_destination_intent(simulation, unit_id) {
            queue.push(GameCommand::ClearMovementPlan { unit_id });
        }
    }
}

fn selected_front_line_participation_command(
    simulation: &SimulationResource,
    units: &MapSelection,
    formations: &FormationSelection,
    front_line: &FrontLineToolState,
) -> Option<GameCommand> {
    let formation = formations
        .selected()
        .or_else(|| commanded_formation(simulation, units))?;
    crate::frontline::front_line_participation_command(
        simulation.state(),
        front_line.selected_order()?,
        formation,
    )
}

fn unit_command_ui_states(
    simulation: &SimulationResource,
    units: &MapSelection,
) -> Vec<UnitCommandUiState> {
    units
        .units()
        .iter()
        .map(|unit_id| UnitCommandUiState {
            unit_id,
            has_active_order: has_active_movement_or_destination_intent(simulation, unit_id),
            attack_readiness: simulation.state().attack_readiness(unit_id),
            commanded_formation: simulation
                .unit(unit_id)
                .filter(|unit| unit.role() == UnitRole::Headquarters)
                .and_then(|unit| simulation.state().oob().hq_formation_for_unit(unit.id()))
                .map(ech_sim::FormationRecord::id),
        })
        .collect()
}

/// Direct map commands are addressed to stable selected unit IDs. Target
/// eligibility is separate from the number submitted for admission.
fn direct_order_subject(
    simulation: &SimulationResource,
    units: &MapSelection,
    tool: ActiveMapTool,
) -> String {
    let selected = units.units();
    if selected
        .faction()
        .is_some_and(|faction| !simulation.can_command_faction(faction))
    {
        return "Observed units | outside your command".into();
    }
    let hqs = selected
        .iter()
        .filter(|id| {
            simulation
                .unit(*id)
                .is_some_and(|u| u.role() == UnitRole::Headquarters)
        })
        .count();
    let subject = match selected.single().and_then(|id| simulation.unit(id)) {
        Some(unit) if unit.role() == UnitRole::Headquarters => {
            format!(
                "Physical HQ only | {} {}",
                crate::units::physical_grade(unit, simulation.state()),
                unit.technical_label()
            )
        }
        Some(unit) => format!(
            "Selected Battalion | {} {} {}",
            crate::units::physical_grade(unit, simulation.state()),
            crate::military::role(unit),
            unit.technical_label()
        ),
        None => format!(
            "Selected units only | {} units including {hqs} HQ",
            selected.len()
        ),
    };
    let action = match tool {
        ActiveMapTool::Attack => match units.hovered() {
            Some(target) => {
                let ids = selected.iter().collect::<Vec<_>>();
                let eligible = simulation
                    .state()
                    .attack_eligibilities(&ids, target)
                    .iter()
                    .filter(|(_, result)| result.is_ok())
                    .count();
                format!(
                    "Attack ({}, {}) | {eligible}/{} eligible",
                    target.q(),
                    target.r(),
                    ids.len()
                )
            }
            None => format!(
                "Attack | hover a target for eligibility ({} selected)",
                selected.len()
            ),
        },
        ActiveMapTool::Move => format!("Right-click to move | {} addressed", selected.len()),
        _ if hqs == selected.len() => {
            format!(
                "Right-click move; Shift-right queue | {} HQ addressed",
                selected.len()
            )
        }
        _ => format!(
            "Right-click advance; Shift-right queue | {} addressed",
            selected.len()
        ),
    };
    let halting = selected
        .iter()
        .filter(|&id| has_active_movement_or_destination_intent(simulation, id))
        .count();
    format!("{subject}\n{action} | Halt: {halting} active")
}

#[derive(bevy::ecs::system::SystemParam)]
struct ToolbarView<'w> {
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    map_tool: Option<Res<'w, ActiveMapTool>>,
    formation_summary: Option<Res<'w, crate::operational_ui::FormationSummaryCache>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_toolbar_nodes(
    toolbar: Res<ToolbarState>,
    simulation: Res<SimulationResource>,
    units: Res<MapSelection>,
    formations: Res<FormationSelection>,
    front_line: Res<FrontLineToolState>,
    contextual_feedback: Res<crate::selection::ContextualOrderFeedback>,
    mut front_line_projections: ResMut<crate::frontline::EffectiveFrontLineCache>,
    invalidations: Option<Res<PresentationInvalidations>>,
    mut cache: ResMut<ToolbarUiCache>,
    mut roots: Query<
        (&mut Visibility, &mut Node, Option<&mut ScrollPosition>),
        (With<ToolbarRoot>, Without<ToolbarAction>),
    >,
    mut buttons: Query<
        (
            &ToolbarAction,
            &mut ToolbarButtonState,
            Option<&mut crate::ui_theme::UiButtonEnabled>,
            &mut Visibility,
            &mut BackgroundColor,
            &mut Node,
        ),
        Without<ToolbarRoot>,
    >,
    mut instructions: Query<(&mut Text, &mut TextColor), With<ToolbarInstruction>>,
    offensive: Option<Res<crate::offensive::OffensiveTool>>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    view: ToolbarView,
) {
    let hud = view.hud;
    let map_tool = view.map_tool.as_deref().copied().unwrap_or_default();
    let effective_battalions =
        cache.effective_count(&simulation, &formations, view.formation_summary.as_deref());
    let selected_front_line_order = front_line
        .selected_order()
        .and_then(|order_id| simulation.state().front_line_order(order_id));
    let selected_front_line_deployment =
        selected_front_line_order.map(|order| (order.id(), order.deployment().revision()));
    if toolbar.context == ToolbarContext::FrontLineSelection {
        if cache.selected_front_line_deployment != selected_front_line_deployment {
            cache.selected_front_line_deployment = selected_front_line_deployment;
            cache.selected_front_line_unit_ids = front_line
                .selected_order()
                .and_then(|order_id| simulation.state().front_line_order(order_id))
                .map_or_else(Vec::new, |order| order.deployment().unit_ids().to_vec());
            cache.selected_front_line_unit_revision =
                cache.selected_front_line_unit_revision.saturating_add(1);
        } else if invalidations.as_deref().is_some_and(|invalidations| {
            invalidations.changed_units().iter().any(|unit_id| {
                cache
                    .selected_front_line_unit_ids
                    .binary_search(unit_id)
                    .is_ok()
            })
        }) {
            cache.selected_front_line_unit_revision =
                cache.selected_front_line_unit_revision.saturating_add(1);
        }
    }
    let stamp = ToolbarUiStamp {
        context: toolbar.context,
        map_tool,
        attack_target: (map_tool == ActiveMapTool::Attack)
            .then(|| units.hovered())
            .flatten(),
        effective_battalions,
        player: simulation.player_faction(),
        units: units.units().iter().collect(),
        unit_commands: if toolbar.context == ToolbarContext::UnitSelection {
            unit_command_ui_states(&simulation, &units)
        } else {
            Vec::new()
        },
        formation: formations.selected(),
        formation_group: formations.iter().collect(),
        formation_front_line: (toolbar.context == ToolbarContext::FormationSelection)
            .then(|| formations.selected())
            .flatten()
            .and_then(|formation| {
                simulation
                    .state()
                    .front_line_order_for_formation(formation)
                    .map(ech_sim::FrontLineOrder::id)
            }),
        selected_front_line: front_line.selected_order(),
        selected_front_line_order_revision: selected_front_line_order
            .map(ech_sim::FrontLineOrder::revision),
        selected_front_line_participation_revision: selected_front_line_order
            .map(ech_sim::FrontLineOrder::participation_revision),
        selected_front_line_deployment_revision: selected_front_line_deployment
            .map(|(_, revision)| revision),
        selected_front_line_unit_revision: cache.selected_front_line_unit_revision,
        draft_revision: front_line.revision(),
        selected_front_line_projection_revision: if toolbar.context
            == ToolbarContext::FrontLineSelection
        {
            front_line
                .selected_order()
                .and_then(|order_id| simulation.state().front_line_projection_revision(order_id))
        } else {
            None
        },
        selected_front_line_effective_generation: if toolbar.context
            == ToolbarContext::FrontLineSelection
        {
            front_line
                .selected_order()
                .and_then(|order_id| simulation.state().front_line_effective_generation(order_id))
        } else {
            None
        },
        contextual_feedback_revision: contextual_feedback.revision(),
        offensive_revision: offensive.as_deref().map_or(0, |tool| tool.revision),
        offensive_plan_revision: offensive
            .as_deref()
            .and_then(|tool| tool.selected)
            .and_then(|id| simulation.state().offensive_plan(id))
            .map(|plan| plan.revision),
        oob_revisions: (
            simulation.state().oob_structure_revision(),
            simulation.state().operational_membership_revision(),
            simulation
                .state()
                .oob()
                .operational_revision_at(simulation.clock().elapsed()),
        ),
        hierarchy_source_revisions: (
            simulation.state().occupancy_revision(),
            simulation.state().unit_state_revision(),
        ),
        rail_revision: simulation.state().rail_transport_revision(),
        mixed: units.explicit_mixed(&formations),
    };
    // Removing an operation or reserve can change grouping eligibility without
    // changing unit or OOB revisions. Camera-only frames leave this resource
    // unchanged, so selected-source preflight remains cached while paused.
    // Child execution and evidence can change under the same Army revision.
    let command_subject =
        selection_context(toolbar.context) || toolbar.context == ToolbarContext::OffensivePlan;
    if cache.stamp.as_ref() == Some(&stamp) && !(command_subject && simulation.is_changed()) {
        return;
    }
    // The first row explains the new command subject. Keep manual wheel
    // scrolling intact during hover changes and ordinary simulation updates.
    let subject_changed = cache.stamp.as_ref().is_none_or(|previous| {
        previous.context != stamp.context
            || previous.map_tool != stamp.map_tool
            || previous.units != stamp.units
            || previous.formation != stamp.formation
            || previous.formation_group != stamp.formation_group
            || previous.player != stamp.player
    });
    if subject_changed
        || cache.stamp.as_ref().is_none_or(|old| {
            old.oob_revisions != stamp.oob_revisions
                || old.rail_revision != stamp.rail_revision
                || old.mixed != stamp.mixed
        })
    {
        cache.active_rail = matches!(
            toolbar.context,
            ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
        ) && simulation.state().rail_transport_stats().active > 0
            && crate::rail_ui::recipients(simulation.state(), &units, Some(&formations))
                .iter()
                .any(|&id| simulation.state().rail_transport(id).is_some());
    }
    cache.stamp = Some(stamp);
    #[cfg(test)]
    {
        cache.rebuild_count = cache.rebuild_count.saturating_add(1);
    }
    if let Ok((mut visibility, mut node, scroll)) = roots.single_mut() {
        if subject_changed && let Some(mut scroll) = scroll {
            scroll.0.y = 0.;
        }
        if hud.is_none() {
            node.width = px(toolbar_width(toolbar.context));
            node.height = px(toolbar_height(toolbar.context));
        }
        *visibility = if matches!(
            toolbar.context,
            ToolbarContext::Hidden | ToolbarContext::FrontLineObjective
        ) {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
    let grouping = toolbar.context == ToolbarContext::FormationSelection
        && (formations.iter().len() > 1
            || units.units().iter().any(|id| {
                simulation
                    .unit(id)
                    .is_some_and(|u| u.role() == UnitRole::Headquarters)
            }));
    let foreign_units = toolbar.context == ToolbarContext::UnitSelection
        && units
            .units()
            .faction()
            .is_some_and(|faction| !simulation.can_command_faction(faction));
    let participants = room::operation_units(
        &simulation,
        toolbar.context,
        &front_line,
        offensive.as_deref(),
    );
    let manual_ids = if matches!(
        toolbar.context,
        ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
    ) {
        manual::controlled(&simulation, &units, &formations)
    } else {
        Vec::new()
    };
    let rail_available = simulation.state().railway().stations().next().is_some()
        && matches!(
            toolbar.context,
            ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
        );
    let rail_active = rail_available && cache.active_rail;
    // Include only rendered slots in the HUD's wrap threshold. Parent,
    // Stop rail and Resume plan appear for different recipient snapshots.
    cache.rail_strip_width = rail_available.then_some((toolbar.context, 16.));
    for (action, mut state, ui_enabled, mut visibility, mut colour, mut node) in &mut buttons {
        if hud.is_some() && action.in_roster() {
            continue;
        }
        let mut subject = None;
        let (mut shown, mut enabled, mut reason) = action_state_for_button(
            *action,
            toolbar.context,
            &simulation,
            &units,
            &formations,
            &front_line,
            &mut subject,
        );
        if toolbar.context == ToolbarContext::OffensivePlan {
            let drawing = offensive.as_deref().is_some_and(|tool| tool.drawing);
            let plan = offensive
                .as_deref()
                .and_then(|tool| tool.selected)
                .and_then(|id| simulation.state().offensive_plan(id));
            (shown, enabled, reason) = offensive_action_state(
                *action,
                drawing,
                plan,
                simulation.state(),
                offensive.as_deref().is_some_and(|tool| tool.can_confirm()),
            );
        }
        if hud.is_some() {
            room::adjust(
                *action,
                toolbar.context,
                &simulation,
                &formations,
                grouping,
                &front_line,
                offensive.as_deref(),
                &mut shown,
                &mut enabled,
                &mut reason,
            );
            if matches!(
                toolbar.context,
                ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
            ) {
                // The same promotion gesture applies to HQs in local lists and
                // on the map. Keep the legacy action for the standalone panel.
                if *action == ToolbarAction::SelectCommandedFormation
                    && manual::parents(simulation.state(), &units, &formations).is_some()
                {
                    shown = false;
                }
                if *action == ToolbarAction::SelectParent
                    && let Some(parents) = manual::parents(simulation.state(), &units, &formations)
                {
                    shown = true;
                    enabled = true;
                    subject = Some(
                        if let [id] = parents.as_slice()
                            && let Some(record) = simulation.state().oob().formation(*id)
                        {
                            format!("Select {}", record.technical_label())
                        } else {
                            format!("Select {} commands", parents.len())
                        },
                    );
                }
                if *action == ToolbarAction::ResumePlan && !manual_ids.is_empty() {
                    shown = true;
                    enabled = !rail_active;
                    if rail_active {
                        reason = Some(
                            "Wait for arrival or use Stop rail before returning to the plan."
                                .into(),
                        );
                    }
                    subject = Some(format!("{} units under manual control.", manual_ids.len()));
                }
                if rail_available
                    && (*action == ToolbarAction::Rail
                        || (*action == ToolbarAction::CancelRail && rail_active))
                {
                    shown = true;
                    enabled = !foreign_units
                        && formations.iter().all(|id| {
                            simulation
                                .state()
                                .oob()
                                .formation(id)
                                .is_some_and(|f| simulation.can_command_faction(f.faction()))
                        });
                    reason =
                        (!enabled).then(|| "Select units under your country's control.".to_owned());
                }
            }
            if shown && enabled && *action == ToolbarAction::SelectParticipants {
                match &participants {
                    Ok(ids) => subject = Some(format!("Select {} on-map battalions.", ids.len())),
                    Err(message) => {
                        enabled = false;
                        reason = Some((*message).into());
                    }
                }
            }
            if shown
                && foreign_units
                && matches!(
                    action,
                    ToolbarAction::Move
                        | ToolbarAction::Attack
                        | ToolbarAction::Halt
                        | ToolbarAction::CreateBattleGroup
                )
            {
                enabled = false;
                reason = Some("These units belong to another country.".into());
            }
            if shown
                && enabled
                && *action == ToolbarAction::SelectCombatUnits
                && effective_battalions == Some(0)
            {
                enabled = false;
                reason =
                    Some("No combat battalions are currently assigned to this formation.".into());
            }
        }
        // A tool remains dismissible when the last eligible unit starts
        // fighting or leaves the ground during a rail departure.
        if shown
            && matches!(
                (*action, map_tool),
                (ToolbarAction::Attack, ActiveMapTool::Attack)
                    | (ToolbarAction::Move, ActiveMapTool::Move)
            )
        {
            enabled = true;
            reason = None;
        }
        *visibility = if shown {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        node.display = if shown { Display::Flex } else { Display::None };
        if shown
            && let Some((_, width)) = &mut cache.rail_strip_width
            && let Val::Px(slot) = node.flex_basis
        {
            *width += slot + 3.;
            if let Val::Px(gap) = node.margin.left {
                *width += gap;
            }
        }
        state.enabled = enabled;
        if let Some(mut ui_enabled) = ui_enabled {
            ui_enabled.0 = enabled;
        }
        state.selected = shown
            && match action {
                ToolbarAction::Move => map_tool == ActiveMapTool::Move,
                ToolbarAction::Attack => map_tool == ActiveMapTool::Attack,
                ToolbarAction::Rail => map_tool == ActiveMapTool::Rail,
                ToolbarAction::Draft(DraftAction::Mode(mode)) => {
                    front_line.authoring_mode() == *mode
                }
                ToolbarAction::Draft(action) => front_line.draft_action_selected(*action),
                ToolbarAction::FrontLine => formations.selected().is_some_and(|f| {
                    simulation
                        .state()
                        .front_line_order_for_formation(f)
                        .is_some()
                }),
                ToolbarAction::OffensiveLine => {
                    offensive_source(simulation.state(), &formations, &front_line).is_some_and(
                        |id| simulation.state().offensive_plan_for_source(id).is_some(),
                    )
                }
                action if action.role_filter().is_some() => offensive
                    .as_deref()
                    .is_some_and(|tool| tool.roles.filter == action.role_filter()),
                action if action.posture().is_some() => offensive
                    .as_deref()
                    .and_then(|tool| tool.selected)
                    .and_then(|id| simulation.state().offensive_plan(id))
                    .is_some_and(|plan| Some(plan.execution.posture) == action.posture()),
                action if action.enemy_handling().is_some() => offensive
                    .as_deref()
                    .and_then(|tool| tool.selected)
                    .and_then(|id| simulation.state().offensive_plan(id))
                    .is_some_and(|plan| Some(plan.enemy_handling) == action.enemy_handling()),
                action if action.reserve_policy().is_some() => offensive
                    .as_deref()
                    .and_then(|tool| tool.selected)
                    .and_then(|id| simulation.state().offensive_plan(id))
                    .is_some_and(|plan| {
                        Some(plan.execution.reserve_policy) == action.reserve_policy()
                    }),
                action if action.exploitation_policy().is_some() => offensive
                    .as_deref()
                    .and_then(|tool| tool.selected)
                    .and_then(|id| simulation.state().offensive_plan(id))
                    .is_some_and(|plan| {
                        Some(plan.execution.exploitation_policy) == action.exploitation_policy()
                    }),
                ToolbarAction::PauseOffensive | ToolbarAction::ResumeOffensive => hud.is_none(),
                _ => false,
            };
        state.disabled_reason = reason;
        state.subject = if enabled && shown {
            match action {
                ToolbarAction::SelectCombatUnits => effective_battalions.map(|count| {
                    format!("Selects {count} effective battalions. Physical HQs are excluded.")
                }),
                ToolbarAction::Halt => Some(format!(
                    "Button: {} active recipients. H addresses all {} selected units.",
                    units
                        .units()
                        .iter()
                        .filter(|&id| has_active_movement_or_destination_intent(&simulation, id))
                        .count(),
                    units.units().len()
                )),
                _ => subject,
            }
        } else {
            None
        };
        colour.0 = if enabled {
            theme.button_normal
        } else {
            theme.button_disabled
        };
    }
    if let Ok((mut text, mut color)) = instructions.single_mut() {
        let drafting = matches!(
            toolbar.context,
            ToolbarContext::FrontLineDrawing | ToolbarContext::FrontLineEditing
        );
        color.set_if_neq(TextColor(if drafting && front_line.proposal_ready() {
            theme.ready
        } else if drafting {
            theme.accent
        } else if hud.is_some() {
            theme.text
        } else {
            Color::srgb(0.8, 0.86, 0.94)
        }));
        if hud.is_some() {
            let participant_count = participants.as_ref().map_or(0, Vec::len);
            let command_name = |id| {
                simulation.state().oob().formation(id).map_or_else(
                    || "Formation".to_owned(),
                    |record| {
                        format!(
                            "{} {}",
                            crate::military::symbol(record.kind()),
                            crate::units::bounded_unit_label(record.technical_label(), 28)
                        )
                    },
                )
            };
            let scoped = match toolbar.context {
                ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
                    if map_tool == ActiveMapTool::Rail =>
                    "Rail   |   Right-click friendly ground to send or redirect   ·   Click Rail again to march or attack".into(),
                ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
                    if rail_active && map_tool == ActiveMapTool::None =>
                    "Strategic redeployment   |   Rail to redirect   ·   Stop rail to cancel   ·   Resume plan after arrival".into(),
                ToolbarContext::UnitSelection | ToolbarContext::FormationSelection
                    if !manual_ids.is_empty() && map_tool == ActiveMapTool::None => {
                        manual::status(simulation.state(), &manual_ids)
                    }
                ToolbarContext::FrontLineDrawing | ToolbarContext::FrontLineEditing => {
                    let owner = front_line.draft_owner().and_then(|id| simulation.state().oob().formation(id))
                        .map_or("Formation", |record| record.technical_label());
                    let verb = if front_line.is_editing() { "Edit" } else { "Draft" };
                    format!("{verb} · {owner}  |  {}", draft_guidance(&front_line, simulation.state()))
                }
                ToolbarContext::FrontLineSelection => selected_front_line_order.map_or_else(String::new, |order| {
                    let owner = command_name(order.commanding_formation());
                    if !simulation.can_command_faction(order.owning_faction()) { return "Observed frontline | outside your command".into(); }
                    if let Some(delegation) = simulation.state().army_delegation(order.id()) {
                        format!("Army frontline | {owner}\n{participant_count} Bn assigned via {} Corps", delegation.children.len())
                    } else {
                        format!("Frontline | {owner}\n{participant_count} assigned battalions")
                    }
                }),
                ToolbarContext::OffensivePlan => {
                    offensive.as_deref().and_then(|tool| tool.selected).and_then(|id| simulation.state().offensive_plan(id))
                        .map_or_else(|| "Offensive draft | draw an objective for the selected frontline".into(), |plan| {
                            if !simulation.can_command_faction(plan.faction) { return "Observed plan | outside your command".into(); }
                            let owner = command_name(plan.owner);
                            let state = simulation.state();
                            let Some(progress) = state.operational_progress(plan.id) else {
                                return format!("{} | {owner}", phase_label(plan));
                            };
                            let status = progress.reason.label();
                            let action = if plan.execution.phase == ech_sim::OffensiveExecutionPhase::Planned {
                                crate::offensive::progress_guidance(state, plan, &progress).into()
                            } else if progress.delegated > 0 {
                                format!("{} / {} Corps orders active · {} Bn admitted",
                                    progress.active_lanes, progress.delegated, progress.participants)
                            } else {
                                format!("{} participating battalions", progress.participants)
                            };
                            format!("{status} | {owner}\n{action}")
                        })
                }
                ToolbarContext::CombatSelection => "Battle presentation controls".into(),
                ToolbarContext::Hidden | ToolbarContext::FrontLineObjective => String::new(),
                ToolbarContext::UnitSelection | ToolbarContext::FormationSelection if units.explicit_mixed(&formations) && map_tool == ActiveMapTool::None => {
                    format!("{} commands + {} physical units | Right-click to move or attack", formations.iter().len(), units.units().len())
                }
                ToolbarContext::UnitSelection => direct_order_subject(&simulation, &units, map_tool),
                ToolbarContext::FormationSelection if grouping => {
                    let eligible = units.units().is_empty()
                        && map_tool == ActiveMapTool::None
                        && formations.iter().all(|id| {
                            simulation.state().oob().formation(id).is_some_and(|record| {
                                record.is_active() && simulation.can_command_faction(record.faction())
                            })
                        });
                    if eligible {
                        format!("{} commands · {} Bn | Right-click to move or attack · Ctrl-right assign", formations.iter().len(), effective_battalions.unwrap_or(0))
                    } else {
                        format!("Organise | {} formations · {} effective Bn · {} physical units selected", formations.iter().len(), effective_battalions.unwrap_or(0), units.units().len())
                    }
                },
                ToolbarContext::FormationSelection => formations.selected().and_then(|id| simulation.state().oob().formation(id)).map_or_else(String::new, |record| {
                    if !simulation.can_command_faction(record.faction()) { return "Observed formation | outside your command".into(); }
                    let id = record.id();
                    let policy = crate::military::policy(simulation.state(), id);
                    let status = crate::command_cards::operation_status(simulation.state(), id);
                    let mut text = format!("{} | {} effective Bn · {status} · {policy}", command_name(id), effective_battalions.unwrap_or(0));
                    if !units.units().is_empty() {
                        // Mixed hierarchy sources and battle-member selection are
                        // explicit exceptions. Map commands address those IDs.
                        text.push_str(&format!("\nDirect map orders: {} selected physical units", units.units().len()));
                    } else if map_tool == ActiveMapTool::None {
                        text.push_str(" | Right-click to move or attack");
                    }
                    text
                }),
                ToolbarContext::GroupingSelection => format!("Organise | {} formations · {} effective Bn · {} physical units selected", formations.iter().len(), effective_battalions.unwrap_or(0), units.units().len()),
            };
            let scoped = scoped.replace('\n', "    ·    ");
            if text.as_str() != scoped {
                **text = scoped;
            }
            return;
        }
        let instruction = match toolbar.context {
            ToolbarContext::UnitSelection => {
                "UNIT COMMANDS | Right-click: advance | Shift: append | H: halt"
            }
            ToolbarContext::FormationSelection => "FORMATION COMMANDS",
            ToolbarContext::GroupingSelection => "GROUP SELECTED SOURCES",
            ToolbarContext::FrontLineSelection => "FRONTLINE COMMANDS",
            ToolbarContext::OffensivePlan => "OFFENSIVE / ENEMY HANDLING",
            ToolbarContext::FrontLineObjective => "FRONTLINE OBJECTIVE",
            ToolbarContext::FrontLineDrawing | ToolbarContext::FrontLineEditing => {
                text.set_if_neq(Text::new(draft_guidance(&front_line, simulation.state())));
                return;
            }
            ToolbarContext::CombatSelection => "COMBAT PRESENTATION",
            ToolbarContext::Hidden => "",
        };
        let mut output = if toolbar.context == ToolbarContext::FrontLineSelection {
            front_line.selected_order().and_then(|id| {
                simulation.state().front_line_order(id).map(|order| {
                    let effective = front_line_projections.result(simulation.state(), id);
                    let effective_status = match &effective {
                        Some(ech_sim::EffectiveFrontLineResult::Resolved { edges, .. }) => {
                            format!("resolved to {} edges", edges.len())
                        }
                        Some(ech_sim::EffectiveFrontLineResult::Unresolved { reason, .. }) => format!(
                            "UNRESOLVED: {}",
                            crate::frontline::unresolved_reason_text(*reason)
                        ),
                        None => "PENDING: awaiting frontline reconciliation".to_owned(),
                    };
                    let coverage_status = if let Some(delegation) = simulation.state().army_delegation(id) {
                        let summary = simulation.state().operational_summary(delegation.army);
                        format!("Delegated to {} Corps; CoverageGap {} | Critical {}", delegation.children.len(), summary.map_or(0, |s| s.coverage_gaps), summary.map_or(0, |s| s.critical_gaps))
                    } else { effective.as_ref().and_then(|effective| simulation
                        .state()
                        .front_line_coverage_for_effective(id, effective))
                        .and_then(|coverage| coverage.level().map(|level| (coverage, level)))
                        .map_or_else(
                            || "coverage unresolved".to_owned(),
                            |(coverage, level)| {
                                format!(
                                    "{}; {}/{} usable/frontage; {} aligned",
                                    crate::frontline::coverage_level_label(level),
                                    coverage.usable_unit_count(),
                                    coverage.frontage_hex_count(),
                                    coverage.aligned_unit_count(),
                                )
                            },
                        ) };
                    let eligible = simulation.state().front_line_eligible_subordinates(id);
                    let participation_roster = eligible
                        .iter()
                        .map(|formation| {
                            let label = simulation
                                .state()
                                .oob()
                                .formation(*formation)
                                .map_or("unavailable", ech_sim::FormationRecord::technical_label);
                            let status = if order.participating_formations().contains(formation) {
                                "assigned"
                            } else {
                                "unassigned"
                            };
                            format!("{label} [{formation}] {status}")
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let assignment_hint = if participation_roster.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "\nCtrl-click a direct subordinate HQ to toggle participation. Roster: {participation_roster}"
                        )
                    };
                    format!(
                        "FRONTLINE {} - formation {} - faction {} - {} - {} reference edges - {} - {} - {} assigned - deployment revision {} - created tick {}{}",
                        order.id(),
                        order.commanding_formation(),
                        order.owning_faction(),
                        if order.is_active() { "Active" } else { "Inactive" },
                        order.edges().len(),
                        effective_status,
                        coverage_status,
                        order.deployment().unit_ids().len(),
                        order.deployment().revision(),
                        order.created_at().value(),
                        assignment_hint,
                    )
                })
            }).unwrap_or_else(|| instruction.to_owned())
        } else if toolbar.context == ToolbarContext::OffensivePlan {
            offensive
                .as_deref()
                .and_then(|tool| tool.selected)
                .and_then(|id| simulation.state().offensive_plan(id))
                .map_or_else(
                    || "DRAW OBJECTIVE".to_owned(),
                    |plan| {
                        format!(
                            "OFFENSIVE / {} | ENEMY HANDLING",
                            match plan.execution.phase {
                                ech_sim::OffensiveExecutionPhase::Planned => "PLANNED",
                                ech_sim::OffensiveExecutionPhase::Active => "ACTIVE",
                                ech_sim::OffensiveExecutionPhase::Paused => "PAUSED",
                                ech_sim::OffensiveExecutionPhase::Completed => "COMPLETED",
                            }
                        )
                    },
                )
        } else {
            instruction.to_owned()
        };
        if selection_context(toolbar.context) {
            let headquarters = units
                .units()
                .iter()
                .filter(|id| {
                    simulation
                        .unit(*id)
                        .is_some_and(|unit| unit.role() == UnitRole::Headquarters)
                })
                .count();
            output = format!(
                "{} | {} units ({} HQ), {} formations\nCtrl-click HQs or OOB formation rows; commands use selected sources.",
                if toolbar.context == ToolbarContext::GroupingSelection {
                    "GROUP SELECTED SOURCES"
                } else {
                    "SELECTED SOURCES"
                },
                units.units().iter().len(),
                headquarters,
                formations.iter().len(),
            );
        }
        let feedback_visible = match toolbar.context {
            ToolbarContext::FrontLineSelection => contextual_feedback.is_front_line(),
            ToolbarContext::UnitSelection
            | ToolbarContext::FormationSelection
            | ToolbarContext::GroupingSelection => !contextual_feedback.is_front_line(),
            _ => false,
        };
        if !contextual_feedback.message().is_empty() && feedback_visible {
            output.push('\n');
            output.push_str(contextual_feedback.message());
        }
        if text.as_str() != output {
            **text = output;
        }
    }
}

/// The ordinary draft confirmation is also the player's chance to keep a
/// previous march. Editing a retained line does not release movement.
fn draft_guidance(tool: &FrontLineToolState, state: &ech_sim::GameState) -> String {
    if tool.proposal_ready()
        && !tool.is_editing()
        && let Some(owner) = tool.draft_owner()
    {
        let (held, moving) = state.frontline_march_release(owner);
        if held + moving > 0 {
            return format!(
                "Confirm to deploy · replaces {held} holds, {moving} moving · Esc keeps orders"
            );
        }
    }
    tool.draft_hint()
}

/// Run the ordinary toolbar handler for an opt-in rendered acceptance probe.
pub(crate) fn press_rendered_hierarchy_button(world: &mut World, entity: Entity) {
    use bevy::ecs::system::RunSystemOnce;
    assert!(crate::hud_probe::rendered_entity(world, entity));
    assert_eq!(
        world.get::<ToolbarAction>(entity),
        Some(&ToolbarAction::CreateCorps)
    );
    world.entity_mut(entity).insert(Interaction::Pressed);
    world
        .run_system_once(handle_toolbar_buttons)
        .expect("toolbar admission");
    world.entity_mut(entity).insert(Interaction::None);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_toolbar_buttons(
    interactions: Query<(&Interaction, &ToolbarAction, &ToolbarButtonState), Changed<Interaction>>,
    simulation: Res<SimulationResource>,
    mut inspector: ResMut<InspectorState>,
    mut units: ResMut<MapSelection>,
    mut formations: ResMut<FormationSelection>,
    mut front_line: ResMut<FrontLineToolState>,
    mut combat: ResMut<CombatPanelState>,
    mut toolbar: ResMut<ToolbarState>,
    mut input_mode: ResMut<ActiveMapTool>,
    (mut queue, mut commands): (ResMut<CommandQueue>, Commands),
    mut feedback: ResMut<crate::selection::ContextualOrderFeedback>,
    mut offensive: Option<ResMut<crate::offensive::OffensiveTool>>,
    outcome: Res<CommandOutcome>,
    mut objective: Option<ResMut<crate::frontline_objective::ObjectiveTool>>,
    mut hud: Option<ResMut<crate::hud::HudLayout>>,
) {
    if outcome.is_changed()
        && let Some(CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
            order_id, ..
        })) = outcome.result.as_ref()
    {
        front_line.select_order(Some(*order_id));
        toolbar.activate(ToolbarContext::FrontLineSelection);
        *input_mode = ActiveMapTool::None;
    }
    if outcome.is_changed()
        && let Some(CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id,
            ..
        })) = outcome.result.as_ref()
    {
        formations.select(*corps_id);
        units.clear_units();
        units.set_selected(None);
        inspector.focus_formation();
        front_line.cancel();
        front_line.select_order(None);
        combat.close();
        toolbar.activate(ToolbarContext::FormationSelection);
        *input_mode = ActiveMapTool::None;
    }
    if outcome.is_changed()
        && let Some(
            CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created { army, .. })
            | CommandResult::ArmyGroupFormation(ech_sim::ArmyGroupFormationResult::Created {
                army_group: army,
                ..
            }),
        ) = outcome.result.as_ref()
    {
        formations.select(*army);
        units.clear_units();
        units.set_selected(None);
        inspector.focus_formation();
        front_line.cancel();
        front_line.select_order(None);
        combat.close();
        toolbar.activate(ToolbarContext::FormationSelection);
        *input_mode = ActiveMapTool::None;
    }
    for (interaction, action, state) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if !state.enabled {
            if matches!(
                action,
                ToolbarAction::CreateCorps
                    | ToolbarAction::FormArmy
                    | ToolbarAction::OffensiveLine
                    | ToolbarAction::EditOffensive
            ) && let Some(reason) = &state.disabled_reason
            {
                feedback.set(reason.clone());
            }
            continue;
        }
        let inspector_unit = units.selected_unit();
        eprintln!(
            "Project Echelon toolbar: {} clicked; selected inspector unit={:?}; inspector focus={:?}; formation={:?}",
            action.label(),
            inspector_unit,
            inspector.focus(),
            formations.selected()
        );
        match action {
            ToolbarAction::CreateBattleGroup => {} // The chooser consumes this explicit action.
            ToolbarAction::Defence | ToolbarAction::Fallback => {
                if let Some(hud) = hud.as_deref_mut() {
                    hud.open_details(crate::hud::HudDetails::Defensive);
                }
                if *action == ToolbarAction::Fallback {
                    commands.queue(crate::defensive::open_fallback);
                }
            }
            ToolbarAction::Organise => commands
                .queue(|world: &mut World| crate::personnel_ui::open_organisation(world, None)),
            ToolbarAction::Relocate => {
                if let Some(hud) = hud.as_deref_mut() {
                    hud.open_details(crate::hud::HudDetails::Relocation);
                }
            }
            ToolbarAction::Reserves => commands.queue(open_reserves),
            ToolbarAction::PlanSettings
            | ToolbarAction::PrevFormation
            | ToolbarAction::NextFormation
            | ToolbarAction::ShowFormation
            | ToolbarAction::InspectCorps
            | ToolbarAction::ParentPlan
            | ToolbarAction::AutomaticPolicy => {
                let request = *action;
                commands.queue(move |world: &mut World| room::dispatch(world, request));
            }
            ToolbarAction::Capture | ToolbarAction::AddObjective => {
                match crate::frontline_objective::player_source_for_context(
                    &simulation,
                    &formations,
                    &front_line,
                ) {
                    Ok(source) => {
                        if let Some(tool) = objective.as_deref_mut() {
                            tool.open(simulation.state(), source);
                            if *action == ToolbarAction::Capture {
                                tool.begin_capture();
                            }
                            if let Some(hud) = hud.as_deref_mut() {
                                hud.open_details(crate::hud::HudDetails::Objective);
                            }
                            units.clear_units();
                            inspector.focus_formation();
                            combat.close();
                            toolbar.activate(ToolbarContext::FrontLineObjective);
                            *input_mode = if tool.drawing {
                                ActiveMapTool::ObjectivePick
                            } else {
                                ActiveMapTool::None
                            };
                        }
                    }
                    Err(reason) => feedback.set(reason),
                }
            }
            ToolbarAction::HighlightAll
            | ToolbarAction::HighlightHold
            | ToolbarAction::HighlightAttack
            | ToolbarAction::HighlightSupport
            | ToolbarAction::HighlightReserve
            | ToolbarAction::HighlightExploiting => {
                if let (Some(tool), Some(filter)) = (offensive.as_deref_mut(), action.role_filter())
                {
                    let plan = tool
                        .selected
                        .and_then(|id| simulation.state().offensive_plan(id));
                    tool.roles.refresh(simulation.state(), plan);
                    tool.roles.toggle(filter);
                    tool.revision = tool.revision.saturating_add(1);
                }
            }
            ToolbarAction::SelectReserveCohort | ToolbarAction::SelectWaitingReserves => {
                if let Some(tool) = offensive.as_deref_mut() {
                    let plan = tool
                        .selected
                        .and_then(|id| simulation.state().offensive_plan(id));
                    tool.roles.refresh(simulation.state(), plan);
                    tool.roles.select_reserves(
                        &mut units,
                        &simulation,
                        *action == ToolbarAction::SelectWaitingReserves,
                    );
                    formations.clear();
                    inspector.focus_unit();
                    *input_mode = ActiveMapTool::None;
                    // Keep the plan's inspector open for comparing highlight and selection.
                }
            }
            ToolbarAction::OffensiveDetails => {
                if let Some(tool) = offensive.as_deref_mut() {
                    next_operational_detail(tool);
                    if let Some(hud) = hud.as_deref_mut() {
                        hud.open_ownership();
                    }
                }
            }
            ToolbarAction::NoReserve
            | ToolbarAction::AutoReserve
            | ToolbarAction::TenPercentReserve
            | ToolbarAction::TwentyPercentReserve
            | ToolbarAction::ThirtyPercentReserve => {
                if let (Some(tool), Some(policy)) =
                    (offensive.as_deref_mut(), action.reserve_policy())
                {
                    tool.set_reserve_policy(simulation.state(), &mut queue, policy);
                }
            }
            ToolbarAction::ObjectiveEnemyHandling
            | ToolbarAction::BalancedEnemyHandling
            | ToolbarAction::ReductionEnemyHandling => {
                if let (Some(tool), Some(policy)) =
                    (offensive.as_deref_mut(), action.enemy_handling())
                {
                    tool.set_enemy_handling(simulation.state(), &mut queue, policy);
                }
            }
            ToolbarAction::NoExploitation | ToolbarAction::LimitedExploitation => {
                if let (Some(tool), Some(policy)) =
                    (offensive.as_deref_mut(), action.exploitation_policy())
                {
                    tool.set_exploitation_policy(simulation.state(), &mut queue, policy);
                }
            }
            ToolbarAction::CautiousPosture
            | ToolbarAction::BalancedPosture
            | ToolbarAction::AggressivePosture => {
                if let (Some(tool), Some(posture)) = (offensive.as_deref_mut(), action.posture()) {
                    tool.set_posture(simulation.state(), &mut queue, posture);
                }
            }
            ToolbarAction::ExecuteOffensive
            | ToolbarAction::PauseOffensive
            | ToolbarAction::ResumeOffensive
            | ToolbarAction::CancelExecution => {
                if let Some(tool) = offensive.as_deref_mut() {
                    let action = match action {
                        ToolbarAction::ExecuteOffensive => {
                            ech_sim::OffensiveExecutionAction::Execute
                        }
                        ToolbarAction::PauseOffensive => ech_sim::OffensiveExecutionAction::Pause,
                        ToolbarAction::ResumeOffensive => ech_sim::OffensiveExecutionAction::Resume,
                        _ => ech_sim::OffensiveExecutionAction::Cancel,
                    };
                    tool.execution_action(simulation.state(), &mut queue, action);
                }
            }
            ToolbarAction::OffensiveLine => {
                if let (Some(tool), Some(source)) = (
                    offensive.as_deref_mut(),
                    offensive_source(simulation.state(), &formations, &front_line),
                ) && tool.open(simulation.state(), source)
                {
                    front_line.cancel();
                    front_line.select_order(None);
                    units.clear_units();
                    combat.close();
                    toolbar.activate(ToolbarContext::OffensivePlan);
                    commands.queue(|world: &mut World| {
                        room::dispatch(world, ToolbarAction::PlanSettings)
                    });
                    *input_mode = if tool.drawing {
                        ActiveMapTool::OffensiveDraw
                    } else {
                        ActiveMapTool::None
                    };
                }
            }
            ToolbarAction::EditOffensive => {
                if let Some(tool) = offensive.as_deref_mut() {
                    tool.begin_edit(simulation.state());
                    *input_mode = ActiveMapTool::OffensiveEdit;
                }
            }
            ToolbarAction::DeleteOffensive => {
                if let Some(tool) = offensive.as_deref_mut() {
                    tool.delete(simulation.state(), &mut queue);
                }
            }
            ToolbarAction::CloseOffensive => {
                if let Some(tool) = offensive.as_deref_mut() {
                    tool.close();
                }
                toolbar.activate(ToolbarContext::FormationSelection);
                if let Some(hud) = hud.as_deref_mut() {
                    hud.open_details(crate::hud::HudDetails::Selection);
                }
                *input_mode = ActiveMapTool::None;
            }
            ToolbarAction::ConfirmOffensive => {
                if let Some(tool) = offensive.as_deref_mut() {
                    tool.confirm(simulation.state(), &mut queue);
                }
                *input_mode = ActiveMapTool::None;
            }
            ToolbarAction::CancelOffensive => {
                if let Some(tool) = offensive.as_deref_mut() {
                    tool.cancel_drawing();
                    if tool.selected.is_none() {
                        toolbar.activate(ToolbarContext::FormationSelection);
                    }
                }
                *input_mode = ActiveMapTool::None;
            }

            ToolbarAction::CancelRail => {
                let mut unit_ids =
                    crate::rail_ui::recipients(simulation.state(), &units, Some(&formations));
                unit_ids.retain(|&id| simulation.state().rail_transport(id).is_some());
                if !unit_ids.is_empty() {
                    queue.push(GameCommand::CancelRailRedeployment { unit_ids });
                    feedback.set("Rail cancellation requested. Aboard units must unload safely.");
                }
            }
            ToolbarAction::Move | ToolbarAction::Attack | ToolbarAction::Rail => {
                let requested = match action {
                    ToolbarAction::Rail => ActiveMapTool::Rail,
                    ToolbarAction::Move => ActiveMapTool::Move,
                    _ => ActiveMapTool::Attack,
                };
                *input_mode = if *input_mode == requested {
                    ActiveMapTool::None
                } else {
                    requested
                };
            }
            ToolbarAction::Halt => queue_halt_commands(&simulation, &units, &mut queue),
            ToolbarAction::SelectParent => {
                if let Some(ids) = manual::parents(simulation.state(), &units, &formations) {
                    formations.replace_commands(&ids, None);
                    units.clear_units();
                    units.set_selected(None);
                    inspector.focus_formation();
                    front_line.cancel();
                    front_line.select_order(None);
                    combat.close();
                    toolbar.activate(ToolbarContext::FormationSelection);
                    *input_mode = ActiveMapTool::None;
                    feedback.set(format!("Selected {} parent commands.", ids.len()));
                }
            }
            ToolbarAction::ResumePlan => {
                let unit_ids = manual::controlled(&simulation, &units, &formations);
                if !unit_ids.is_empty() {
                    queue.push(GameCommand::ResumePlan { unit_ids });
                    *input_mode = ActiveMapTool::None;
                    feedback.set("Resume plan queued.");
                }
            }
            ToolbarAction::SelectCombatUnits | ToolbarAction::SelectParticipants => {
                let roster = if *action == ToolbarAction::SelectParticipants {
                    room::operation_units(
                        &simulation,
                        toolbar.context,
                        &front_line,
                        offensive.as_deref(),
                    )
                } else {
                    formations
                        .selected()
                        .map(|id| {
                            simulation
                                .state()
                                .effective_operational_manoeuvre_battalion_ids(id)
                        })
                        .ok_or("Select a formation first.")
                };
                match roster {
                    Ok(ids) => {
                        commands.queue(move |world: &mut World| room::select_battalions(world, ids))
                    }
                    Err(reason) => feedback.set(reason.to_owned()),
                }
            }
            ToolbarAction::SelectCommandedFormation => {
                if let Some(formation) = commanded_formation(&simulation, &units) {
                    formations.select(formation);
                    units.clear_units();
                    units.set_selected(None);
                    inspector.focus_formation();
                    toolbar.activate(ToolbarContext::FormationSelection);
                    *input_mode = ActiveMapTool::None;
                }
            }
            ToolbarAction::FormArmy | ToolbarAction::CreateCorps => {
                use crate::hierarchy_input::HierarchyAction;
                let intent = if *action == ToolbarAction::CreateCorps {
                    HierarchyAction::CreateCorps
                } else {
                    HierarchyAction::FormArmy
                };
                match crate::hierarchy_input::resolve(intent, &simulation, &units, &formations) {
                    Ok(command) => commands.queue(move |world: &mut World| {
                        crate::personnel_ui::review_command(world, command);
                    }),
                    Err(reason) => feedback.set(reason),
                }
            }
            ToolbarAction::ToggleReserveFormation | ToolbarAction::CommitReserveFormation => {
                if hud.is_some() {
                    let request = *action;
                    commands.queue(move |world: &mut World| room::dispatch(world, request));
                    continue;
                }
                if let Some(formation) = formations.selected()
                    && let Some(parent) = simulation
                        .state()
                        .oob()
                        .effective_parent(formation, simulation.clock().elapsed())
                {
                    let issuing_faction = parent.faction();
                    let owner = parent.id();
                    if *action == ToolbarAction::ToggleReserveFormation {
                        queue.push(GameCommand::SetReserveFormation {
                            issuing_faction,
                            owner,
                            formation,
                            designated: simulation.state().reserve_formation(formation).is_none(),
                        });
                    } else {
                        queue.push(GameCommand::CommitReserveFormation {
                            issuing_faction,
                            owner,
                            formation,
                        });
                    }
                }
            }
            ToolbarAction::FrontLine => {
                if let Some(formation) = formations.selected() {
                    let _ = activate_formation_front_line(
                        simulation.state(),
                        formation,
                        &mut front_line,
                        &mut toolbar,
                        &mut input_mode,
                    );
                }
            }
            ToolbarAction::EditFrontLine => {
                if front_line.begin_edit(simulation.state()) {
                    toolbar.activate(ToolbarContext::FrontLineEditing);
                    *input_mode = ActiveMapTool::FrontLineEdit;
                }
            }
            ToolbarAction::DeleteFrontLine => {
                let _ = front_line.delete_selected(simulation.state(), &mut queue);
            }
            ToolbarAction::DeselectFrontLine => {
                front_line.select_order(None);
                toolbar.activate(context_after_front_line_deselect(&formations));
                *input_mode = ActiveMapTool::None;
            }
            ToolbarAction::AssignToFront | ToolbarAction::RemoveFromFront => {
                if let Some(command) = selected_front_line_participation_command(
                    &simulation,
                    &units,
                    &formations,
                    &front_line,
                ) {
                    let GameCommand::SetFrontLineParticipation {
                        formation,
                        participating,
                        ..
                    } = command
                    else {
                        continue;
                    };
                    queue.push(command);
                    feedback.set_front_line(if participating {
                        format!("Queued frontline assignment for formation {formation}.")
                    } else {
                        format!("Queued frontline removal for formation {formation}.")
                    });
                }
            }
            ToolbarAction::Draft(action) => {
                let _ = front_line.draft_action(*action);
            }
            ToolbarAction::ConfirmFrontLine => {
                match front_line.confirm_checked(simulation.state(), &mut queue) {
                    Ok(()) => *input_mode = ActiveMapTool::None,
                    Err(reason) => feedback.set_front_line(reason),
                }
            }
            ToolbarAction::CancelFrontLine => {
                front_line.cancel();
                toolbar.activate(if front_line.selected_order().is_some() {
                    ToolbarContext::FrontLineSelection
                } else if formations.selected().is_some() {
                    ToolbarContext::FormationSelection
                } else {
                    ToolbarContext::Hidden
                });
                *input_mode = ActiveMapTool::None;
            }
            ToolbarAction::CloseCombat => {
                combat.close();
                toolbar.activate(ToolbarContext::Hidden);
                *input_mode = ActiveMapTool::None;
            }
        }
    }
}

/// Shared client-local detail paging for the ordinary action and Developer drawer.
pub(crate) fn next_operational_detail(tool: &mut crate::offensive::OffensiveTool) {
    tool.detail_page = tool.detail_page.saturating_add(1);
    tool.revision = tool.revision.saturating_add(1);
}

pub(crate) fn activate_formation_front_line(
    state: &ech_sim::GameState,
    formation: ech_sim::FormationId,
    front_line: &mut FrontLineToolState,
    toolbar: &mut ToolbarState,
    input_mode: &mut ActiveMapTool,
) -> bool {
    front_line.cancel();
    if let Some(order) = state.front_line_order_for_formation(formation) {
        front_line.select_order(Some(order.id()));
        toolbar.activate(ToolbarContext::FrontLineSelection);
        *input_mode = ActiveMapTool::None;
        return true;
    }

    front_line.select_order(None);
    if !front_line.begin_create(state, formation) {
        return false;
    }
    toolbar.activate(ToolbarContext::FrontLineDrawing);
    *input_mode = ActiveMapTool::FrontLineDraw;
    true
}

fn context_after_front_line_deselect(formations: &FormationSelection) -> ToolbarContext {
    if formations.selected().is_some() {
        ToolbarContext::FormationSelection
    } else {
        ToolbarContext::Hidden
    }
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
fn update_button_visuals(
    mut buttons: Query<
        (
            Entity,
            &Interaction,
            &ToolbarAction,
            &ToolbarButtonState,
            &Visibility,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut crate::ui_theme::UiButtonEnabled,
        ),
        With<Button>,
    >,
    mut marks: Query<
        (&ChildOf, &ToolbarMark, &mut Visibility),
        (Without<Button>, Without<ToolbarTooltip>),
    >,
    mut tooltip: Query<
        (&mut Text, &mut Visibility, &mut Node),
        (With<ToolbarTooltip>, Without<Button>, Without<ToolbarMark>),
    >,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    time: Res<Time>,
    mut delay: ResMut<ToolbarTooltipDelay>,
    toolbar: Res<ToolbarState>,
    hud: Option<Res<crate::hud::HudLayout>>,
    focus: Option<Res<crate::ui_theme::UiInputCapture>>,
) {
    let mut hovered_action = None;
    let focused = focus.as_deref().and_then(|c| c.focused_button());
    // Typed action order resolves simultaneous headless/pointer interactions.
    for (entity, interaction, action, state, visibility, mut colour, mut border, mut enabled) in
        &mut buttons
    {
        if enabled.0 != state.enabled {
            enabled.0 = state.enabled;
        }
        colour.set_if_neq(BackgroundColor(theme.button_color(
            *interaction,
            state.enabled,
            state.selected,
        )));
        border.set_if_neq(BorderColor::all(if state.selected {
            theme.accent
        } else {
            theme.border
        }));
        if *visibility == Visibility::Visible
            && focused.map_or(*interaction != Interaction::None, |id| id == entity)
            && hovered_action
                .as_ref()
                .is_none_or(|(previous, _)| action < previous)
        {
            hovered_action = Some((*action, entity));
        }
    }
    for (parent, mark, mut visibility) in &mut marks {
        let show = buttons.get(parent.parent()).is_ok_and(
            |(_, _, _, state, parent_visibility, _, _, _)| {
                *parent_visibility == Visibility::Visible
                    && match mark {
                        ToolbarMark::Selected => state.selected,
                        ToolbarMark::Disabled => !state.enabled,
                    }
            },
        );
        visibility.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if let Ok((mut text, mut visibility, mut node)) = tooltip.single_mut() {
        let bottom = if let Some(hud) = hud.as_deref() {
            let Some(rect) = hud.rect(crate::hud::HudPanel::Toolbar) else {
                visibility.set_if_neq(Visibility::Hidden);
                return;
            };
            let position = (px(rect.min.x + 4.), px((rect.min.y - 152.).max(6.)));
            if (node.left, node.top) != position {
                (node.left, node.top) = position;
            }
            Val::Auto
        } else {
            px(toolbar_height(toolbar.context) + 6.0)
        };
        if node.bottom != bottom {
            node.bottom = bottom;
        }
        if delay.hovered != hovered_action.as_ref().map(|(action, _)| *action) {
            delay.hovered = hovered_action.as_ref().map(|(action, _)| *action);
            delay.elapsed = std::time::Duration::ZERO;
        } else if delay.hovered.is_some() {
            delay.elapsed = delay.elapsed.saturating_add(time.delta());
        }
        if let Some((action, entity)) =
            hovered_action.filter(|_| focused.is_some() || delay.elapsed >= theme.tooltip_delay)
            && let Ok((_, _, _, state, ..)) = buttons.get(entity)
        {
            if delay
                .shown
                .as_ref()
                .is_none_or(|(previous, cached)| *previous != action || cached != state)
            {
                **text = action.tooltip_message(state);
                delay.shown = Some((action, state.clone()));
            }
            visibility.set_if_neq(Visibility::Visible);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

fn update_toolbar_pointer_capture(
    hud: Option<Res<crate::hud::HudLayout>>,
    defence: Option<Res<crate::defensive::DefensivePanel>>,
    army_legend: Query<
        (&ComputedNode, &UiGlobalTransform, &Visibility),
        With<crate::frontline::army_sectors::SectorLegend>,
    >,
    toolbar: Res<ToolbarState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    mut capture: ResMut<ToolbarPointerCapture>,
) {
    capture.active = windows.single().ok().is_some_and(|window| {
        let ui = crate::ui_theme::UiScaleContext::from_window(
            window,
            ui_scale.as_deref().map_or(1., |s| s.0),
        );
        if let Some(hud) = &hud {
            return hud.contains_pointer(window.cursor_position(), ui);
        }
        army_legend
            .single()
            .ok()
            .is_some_and(|(node, transform, visibility)| {
                crate::frontline::army_sectors::SectorLegend::captures(
                    window, node, transform, visibility,
                )
            })
            || defence.as_ref().is_some_and(|panel| {
                panel.captures(window, ui_scale.as_deref().map_or(1.0, |s| s.0))
            })
            || cursor_over_toolbar(
                window.cursor_position(),
                crate::ui_theme::UiScaleContext::from_window(
                    window,
                    ui_scale.as_deref().map_or(1.0, |scale| scale.0),
                ),
                toolbar.context,
            )
    });
}

fn offensive_source(
    state: &ech_sim::GameState,
    formations: &FormationSelection,
    frontline: &FrontLineToolState,
) -> Option<ech_sim::FrontLineOrderId> {
    frontline.selected_order().or_else(|| {
        formations.selected().and_then(|id| {
            state
                .front_line_order_for_formation(id)
                .map(ech_sim::FrontLineOrder::id)
        })
    })
}

/// Development-only native render probe: invokes the real toolbar buttons and
/// observes queued authoritative policies without adding gameplay automation.
#[cfg(debug_assertions)]
#[allow(clippy::too_many_arguments)]
fn native_cohesion_probe(
    mut frame: Local<u32>,
    mut commands: Commands,
    mut simulation: ResMut<SimulationResource>,
    mut formations: ResMut<FormationSelection>,
    mut toolbar: ResMut<ToolbarState>,
    mut tool: ResMut<crate::offensive::OffensiveTool>,
    mut interactions: Query<(&ToolbarAction, &mut Interaction)>,
    mut exit: MessageWriter<AppExit>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use ech_core::MicroHexCoord;
    *frame += 1;
    if *frame == 5 {
        let edge = simulation
            .state()
            .territorial_boundary(ech_sim::FactionId::SideA)
            .edges()
            .iter()
            .min_by_key(|edge| edge.friendly().distance_to(MicroHexCoord::new(0, 0)))
            .copied();
        if let Some(edge) = edge {
            let created = simulation.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction: ech_sim::FactionId::SideA,
                commanding_formation: ech_sim::FormationId::new(110),
                edges: vec![edge],
            });
            if let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
                order_id, ..
            }) = created
            {
                let result = simulation.apply_command(&GameCommand::CreateOffensivePlan {
                    issuing_faction: ech_sim::FactionId::SideA,
                    source: order_id,
                    objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)],
                });
                eprintln!("Project Echelon cohesion probe objective: {result:?}");
                tool.open(simulation.state(), order_id);
                formations.select(ech_sim::FormationId::new(110));
                toolbar.activate(ToolbarContext::OffensivePlan);
            }
        }
    }
    let press = match *frame {
        40 => Some(ToolbarAction::ObjectiveEnemyHandling),
        60 => Some(ToolbarAction::ReductionEnemyHandling),
        80 => Some(ToolbarAction::BalancedEnemyHandling),
        _ => None,
    };
    if let Some(press) = press {
        for (action, mut interaction) in &mut interactions {
            if *action == press {
                *interaction = Interaction::Pressed;
            }
        }
    }
    if [30, 50, 70, 90].contains(&*frame) {
        let path = format!("target/cohesion-v12-verification/offensive-{}.ppm", *frame);
        commands.spawn(Screenshot::primary_window()).observe(
            move |event: On<ScreenshotCaptured>| {
                if let Ok(image) = event.image.clone().try_into_dynamic() {
                    let rgb = image.to_rgb8();
                    let mut bytes =
                        format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
                    bytes.extend_from_slice(rgb.as_raw());
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("Project Echelon cohesion native capture failed: {error}");
                    }
                }
            },
        );
        eprintln!(
            "Project Echelon cohesion UI frame {}: {:?}",
            *frame,
            tool.selected
                .and_then(|id| simulation.state().offensive_plan(id))
                .map(|plan| (plan.id, plan.enemy_handling, &plan.objective_cells))
        );
    }
    if *frame == 110 {
        exit.write(AppExit::Success);
    }
}

/// Bounded native UI verification, enabled only by an explicit development flag.
#[cfg(debug_assertions)]
#[allow(clippy::too_many_arguments)]
fn native_command_probe(
    mut frame: Local<u32>,
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    mut formations: ResMut<FormationSelection>,
    mut inspector: ResMut<InspectorState>,
    mut toolbar: ResMut<ToolbarState>,
    mut interactions: Query<(&ToolbarAction, &mut Interaction)>,
    mut exit: MessageWriter<AppExit>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    let startup = std::env::var("ECH_COMMAND_UI_PROBE").as_deref() == Ok("startup");
    *frame += 1;
    if *frame == 5 && !startup {
        formations.clear();
        for id in [110, 130, 140, 112, 115] {
            formations.toggle_corps_candidate(
                ech_sim::FormationId::new(id),
                simulation.state().oob(),
                simulation.clock().elapsed(),
            );
        }
        inspector.focus_formation();
        toolbar.activate(ToolbarContext::FormationSelection);
    }
    if *frame == 180 && !startup {
        formations.select(ech_sim::FormationId::new(115));
        inspector.focus_formation();
        toolbar.activate(ToolbarContext::FormationSelection);
    }
    let press = if startup {
        None
    } else {
        match *frame {
            20 => Some(ToolbarAction::FormArmy),
            200 => Some(ToolbarAction::ToggleReserveFormation),
            _ => None,
        }
    };
    for (action, mut interaction) in &mut interactions {
        if Some(*action) == press {
            *interaction = Interaction::Pressed;
        } else if [21, 201].contains(&*frame) {
            *interaction = Interaction::None;
        }
    }
    if [150, 250].contains(&*frame) {
        eprintln!(
            "Project Echelon V1.3 native frame {}: selected={:?}; runtime={:?}; reserve={:?}",
            *frame,
            formations.selected(),
            simulation
                .state()
                .oob()
                .formations()
                .filter(|f| f.is_runtime_created())
                .map(|f| (f.id(), f.kind()))
                .collect::<Vec<_>>(),
            simulation
                .state()
                .reserve_formation(ech_sim::FormationId::new(115))
        );
        let path = if startup {
            "target/oob-start-verification/startup.ppm".to_owned()
        } else {
            format!("target/oob-start-verification/created-{}.ppm", *frame)
        };
        if startup {
            eprintln!(
                "Project Echelon starting higher commands: {:?}",
                simulation
                    .state()
                    .oob()
                    .formations()
                    .filter(|f| matches!(
                        f.kind(),
                        ech_sim::FormationKind::Force
                            | ech_sim::FormationKind::Army
                            | ech_sim::FormationKind::ArmyCorps
                    ))
                    .map(|f| (f.id(), f.kind(), f.hq_unit(), f.command_host()))
                    .collect::<Vec<_>>()
            );
        }
        commands.spawn(Screenshot::primary_window()).observe(
            move |event: On<ScreenshotCaptured>| {
                if let Ok(image) = event.image.clone().try_into_dynamic() {
                    let rgb = image.to_rgb8();
                    let mut bytes =
                        format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
                    bytes.extend_from_slice(rgb.as_raw());
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("Project Echelon native capture: {error}");
                    }
                }
            },
        );
    }
    if *frame == 280 || (startup && *frame == 180) {
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operational_ui::select_descendant_units;
    use ech_core::{
        Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
        generate_synthetic_map,
    };
    use ech_sim::{
        FactionId, FormationId, GameState, MovementProfile, Unit, UnitId,
        build_provisional_scenario, install_provisional_front_lines,
    };

    fn simulation() -> SimulationResource {
        SimulationResource::new(
            build_provisional_scenario(
                generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
            )
            .unwrap(),
        )
    }

    fn contact_simulation() -> SimulationResource {
        let attacker_coordinate = MicroHexCoord::new(0, 0);
        let contact = MicroHexCoord::new(1, 0);
        let mut map = MicroHexMap::new();
        for coordinate in [attacker_coordinate, contact] {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for (unit_id, faction, coordinate) in [
            (UnitId::new(1), FactionId::SideA, attacker_coordinate),
            (UnitId::new(2), FactionId::SideB, contact),
        ] {
            state
                .insert_unit(Unit::new(
                    unit_id,
                    faction,
                    format!("U{}", unit_id.value()),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        assert!(matches!(
            state.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1),
                destination: contact,
                append: false,
            }),
            CommandResult::DestinationIntentSet {
                immediate_contact: Some(_),
                ..
            }
        ));
        SimulationResource::new(state)
    }

    fn front_line_toolbar_test_app(state: GameState, order_id: ech_sim::FrontLineOrderId) -> App {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state));
        app.insert_resource(MapSelection::default());
        app.insert_resource(FormationSelection::default());
        let mut front_line = FrontLineToolState::default();
        front_line.select_order(Some(order_id));
        app.insert_resource(front_line);
        let mut toolbar = ToolbarState::default();
        toolbar.activate(ToolbarContext::FrontLineSelection);
        app.insert_resource(toolbar);
        app.insert_resource(crate::selection::ContextualOrderFeedback::default());
        app.insert_resource(crate::frontline::EffectiveFrontLineCache::default());
        app.insert_resource(PresentationInvalidations::default());
        app.insert_resource(ToolbarUiCache::default());
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default());
        app.add_systems(Startup, setup_toolbar);
        app.add_systems(Update, update_toolbar_nodes);
        app
    }

    #[test]
    fn enemy_handling_buttons_queue_policy_without_mutating_objective_or_authority() {
        use ech_sim::OffensiveEnemyHandling as Policy;
        let mut state = simulation().state().clone();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = state
            .apply_command(&GameCommand::CreateFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: FormationId::new(110),
                edges: vec![edge],
            })
        else {
            panic!("source");
        };
        let CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(plan_id)) =
            state.apply_command(&GameCommand::CreateOffensivePlan {
                issuing_faction: FactionId::SideA,
                source: order_id,
                objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)],
            })
        else {
            panic!("objective");
        };
        let mut tool = crate::offensive::OffensiveTool::default();
        assert!(tool.open(&state, order_id));
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state.clone()))
            .insert_resource(tool)
            .init_resource::<InspectorState>()
            .init_resource::<MapSelection>()
            .init_resource::<FormationSelection>()
            .init_resource::<FrontLineToolState>()
            .init_resource::<CombatPanelState>()
            .init_resource::<ToolbarState>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<CommandQueue>()
            .init_resource::<crate::selection::ContextualOrderFeedback>()
            .init_resource::<CommandOutcome>()
            .add_systems(Update, handle_toolbar_buttons);
        for (action, policy) in [
            (
                ToolbarAction::ObjectiveEnemyHandling,
                Policy::ObjectivePriority,
            ),
            (ToolbarAction::BalancedEnemyHandling, Policy::Balanced),
            (
                ToolbarAction::ReductionEnemyHandling,
                Policy::ReductionPriority,
            ),
        ] {
            let entity = app
                .world_mut()
                .spawn((
                    Interaction::Pressed,
                    action,
                    ToolbarButtonState {
                        enabled: true,
                        selected: false,
                        disabled_reason: None,
                        subject: None,
                    },
                ))
                .id();
            app.update();
            assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
            assert_eq!(
                app.world_mut().resource_mut::<CommandQueue>().drain(),
                vec![GameCommand::SetOffensiveEnemyHandling {
                    issuing_faction: FactionId::SideA,
                    plan_id,
                    policy,
                }]
            );
            app.world_mut().despawn(entity);
        }
        app.init_resource::<crate::hud::HudLayout>();
        let entity = app
            .world_mut()
            .spawn((
                Interaction::Pressed,
                ToolbarAction::OffensiveDetails,
                ToolbarButtonState {
                    enabled: true,
                    selected: false,
                    disabled_reason: None,
                    subject: None,
                },
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::offensive::OffensiveTool>()
                .detail_page,
            1
        );
        assert_eq!(
            app.world().resource::<crate::hud::HudLayout>().details(),
            crate::hud::HudDetails::Developer
        );
        assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
        assert!(app.world().resource::<CommandQueue>().is_empty());
        app.world_mut().despawn(entity);
    }

    #[test]
    fn enemy_handling_row_has_generous_nonoverlapping_scaled_hit_bounds() {
        let mut app = App::new();
        app.init_resource::<crate::ui_theme::OperationalUiTheme>()
            .add_systems(Startup, setup_toolbar);
        app.update();
        let mut query = app.world_mut().query::<(&ToolbarAction, &Node)>();
        let mut rows = query
            .iter(app.world())
            .filter_map(|(action, node)| {
                let slot = action.enemy_handling_slot()?;
                let (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) =
                    (node.left, node.top, node.width, node.height)
                else {
                    panic!("pixel row");
                };
                Some((slot, left, top, width, height))
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| row.0);
        assert_eq!(rows.len(), 3);
        for (_, left, top, width, height) in &rows {
            assert!(*width >= 120.0 && *height >= 28.0);
            assert!(*left >= 0.0 && left + width <= OFFENSIVE_TOOLBAR_WIDTH);
            assert!(*top >= 0.0 && top + height < 68.0);
            for scale in [0.75, 1.0, 1.5] {
                let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920.0, 1080.0), scale);
                let point = ui
                    .ui_to_screen(Vec2::new(
                        TOOLBAR_LEFT + left + width / 2.0,
                        ui.logical_size().y - TOOLBAR_BOTTOM - OFFENSIVE_TOOLBAR_HEIGHT
                            + top
                            + height / 2.0,
                    ))
                    .unwrap();
                assert!(cursor_over_toolbar(
                    Some(point),
                    ui,
                    ToolbarContext::OffensivePlan
                ));
            }
        }
        assert!(
            rows.windows(2)
                .all(|pair| pair[0].1 + pair[0].3 < pair[1].1)
        );
    }

    #[test]
    fn army_sector_legend_captures_actual_layout_and_releases_hidden_or_empty_panels() {
        for (viewport, ui_scale, dpi) in [
            (UVec2::new(1280, 720), 0.75, 1.0),
            (UVec2::new(1920, 1080), 1.0, 1.5),
            (UVec2::new(3840, 2160), 2.0, 2.0),
        ] {
            for text_height in [140.0, 320.0] {
                let scale = ui_scale * dpi;
                let size = Vec2::new(370.0, text_height) * scale;
                let bottom_right = viewport.as_vec2() - Vec2::new(12.0, 18.0) * scale;
                let center = bottom_right - size * 0.5;
                let mut app = App::new();
                app.init_resource::<ToolbarState>()
                    .init_resource::<ToolbarPointerCapture>()
                    .insert_resource(bevy::ui::UiScale(ui_scale))
                    .add_systems(Update, update_toolbar_pointer_capture);
                let mut window = Window::default();
                window
                    .resolution
                    .set_physical_resolution(viewport.x, viewport.y);
                window.resolution.set_scale_factor_override(Some(dpi));
                let window_entity = app.world_mut().spawn((window, PrimaryWindow)).id();
                let legend = app
                    .world_mut()
                    .spawn((
                        crate::frontline::army_sectors::SectorLegend,
                        ComputedNode { size, ..default() },
                        UiGlobalTransform::from_translation(center),
                        Visibility::Visible,
                    ))
                    .id();
                for (cursor, captured) in [
                    (center, true),
                    (bottom_right - Vec2::ONE, true),
                    (bottom_right - size + Vec2::ONE, true),
                    (Vec2::new(bottom_right.x - size.x - 1.0, center.y), false),
                    (Vec2::new(center.x, bottom_right.y - size.y - 1.0), false),
                ] {
                    app.world_mut()
                        .entity_mut(window_entity)
                        .get_mut::<Window>()
                        .unwrap()
                        .set_physical_cursor_position(Some(cursor.as_dvec2()));
                    app.update();
                    assert_eq!(
                        app.world()
                            .resource::<ToolbarPointerCapture>()
                            .blocks_map_pointer(),
                        captured,
                        "viewport {viewport:?}, UI {ui_scale}, DPI {dpi}, height {text_height}, cursor {cursor:?}"
                    );
                }
                app.world_mut()
                    .entity_mut(window_entity)
                    .get_mut::<Window>()
                    .unwrap()
                    .set_physical_cursor_position(Some(center.as_dvec2()));
                app.world_mut()
                    .entity_mut(legend)
                    .insert(Visibility::Hidden);
                app.update();
                assert!(
                    !app.world()
                        .resource::<ToolbarPointerCapture>()
                        .blocks_map_pointer()
                );
                app.world_mut()
                    .entity_mut(legend)
                    .insert((Visibility::Visible, ComputedNode::default()));
                app.update();
                assert!(
                    !app.world()
                        .resource::<ToolbarPointerCapture>()
                        .blocks_map_pointer()
                );
            }
        }
    }

    #[test]
    fn hidden_toolbar_has_no_pointer_capture() {
        assert_eq!(ToolbarState::default().context(), ToolbarContext::Hidden);
        assert!(!ToolbarPointerCapture::default().blocks_map_pointer());
    }

    #[test]
    fn selected_frontline_toolbar_cache_uses_the_focused_projection_revision() {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let reference = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![reference],
        }) {
            CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid frontline expected, got {result:?}"),
        };
        let mut app = front_line_toolbar_test_app(state.clone(), order_id);
        app.update();
        assert_eq!(app.world().resource::<ToolbarUiCache>().rebuild_count, 1);

        let focused_revision = state.front_line_projection_revision(order_id);
        let global_control_revision = state.control_revision();
        let (distant, changed_control) = state
            .control()
            .filter(|(coordinate, _)| {
                coordinate.distance_to(reference.friendly()) >= 4
                    && coordinate.distance_to(reference.opposing()) >= 4
            })
            .find_map(|(coordinate, current)| {
                let changed = match current {
                    ech_sim::TerritorialControl::Neutral => {
                        ech_sim::TerritorialControl::Controlled(FactionId::SideA)
                    }
                    ech_sim::TerritorialControl::Controlled(_) => {
                        ech_sim::TerritorialControl::Neutral
                    }
                };
                let mut probe = state.clone();
                probe.set_control(coordinate, changed).unwrap();
                (probe.front_line_projection_revision(order_id) == focused_revision)
                    .then_some((coordinate, changed))
            })
            .expect("the demonstration map has control outside this line's projection corridor");
        state.set_control(distant, changed_control).unwrap();
        assert_eq!(state.control_revision(), global_control_revision + 1);
        assert_eq!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );
        app.insert_resource(SimulationResource::new(state.clone()));
        app.update();
        assert_eq!(app.world().resource::<ToolbarUiCache>().rebuild_count, 1);

        state
            .set_control(
                reference.opposing(),
                ech_sim::TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_ne!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );
        app.insert_resource(SimulationResource::new(state));
        app.update();
        assert_eq!(app.world().resource::<ToolbarUiCache>().rebuild_count, 2);
        assert_eq!(
            app.world()
                .resource::<FrontLineToolState>()
                .selected_order(),
            Some(order_id)
        );
    }

    #[test]
    fn toolbar_capture_matches_scaled_visual_bounds_at_supported_viewports() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let logical_size = ui.logical_size();
            let visual_center = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT + TOOLBAR_WIDTH * 0.5,
                    logical_size.y
                        - TOOLBAR_BOTTOM
                        - toolbar_height(ToolbarContext::UnitSelection) * 0.5,
                ))
                .unwrap();
            let immediately_above = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT + TOOLBAR_WIDTH * 0.5,
                    logical_size.y
                        - TOOLBAR_BOTTOM
                        - toolbar_height(ToolbarContext::UnitSelection)
                        - 0.25,
                ))
                .unwrap();
            let immediately_left = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT - 0.25,
                    logical_size.y
                        - TOOLBAR_BOTTOM
                        - toolbar_height(ToolbarContext::UnitSelection) * 0.5,
                ))
                .unwrap();

            assert!(cursor_over_toolbar(
                Some(visual_center),
                ui,
                ToolbarContext::UnitSelection
            ));
            assert!(!cursor_over_toolbar(
                Some(immediately_above),
                ui,
                ToolbarContext::UnitSelection
            ));
            assert!(!cursor_over_toolbar(
                Some(immediately_left),
                ui,
                ToolbarContext::UnitSelection
            ));
            assert!(!cursor_over_toolbar(
                Some(visual_center),
                ui,
                ToolbarContext::Hidden
            ));
        }
    }

    #[test]
    fn toolbar_tooltip_anchor_stays_inside_supported_viewports() {
        let mut app = App::new();
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default());
        app.add_systems(Startup, setup_toolbar);
        app.update();
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<ToolbarTooltip>>()
            .single(app.world())
            .unwrap();
        assert_eq!(node.left, px(0.0));
        assert_eq!(node.bottom, px(TOOLBAR_TOOLTIP_BOTTOM));
        assert_eq!(node.max_width, px(TOOLBAR_TOOLTIP_MAX_WIDTH));

        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let logical_size = ui.logical_size();
            let bottom_anchor = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT,
                    logical_size.y - TOOLBAR_BOTTOM - TOOLBAR_TOOLTIP_BOTTOM,
                ))
                .unwrap();
            let maximum_right = ui
                .ui_to_screen(Vec2::new(
                    TOOLBAR_LEFT + TOOLBAR_TOOLTIP_MAX_WIDTH,
                    logical_size.y - TOOLBAR_BOTTOM - TOOLBAR_TOOLTIP_BOTTOM,
                ))
                .unwrap();

            assert!(bottom_anchor.cmpge(Vec2::ZERO).all());
            assert!(bottom_anchor.cmple(viewport).all());
            assert!(maximum_right.cmpge(Vec2::ZERO).all());
            assert!(maximum_right.cmple(viewport).all());
        }
    }

    #[test]
    fn local_inspection_keeps_only_grouping_actions_for_retained_source_ids() {
        let mut app = App::new();
        app.init_resource::<InspectorState>()
            .init_resource::<MapSelection>()
            .init_resource::<FormationSelection>()
            .init_resource::<FrontLineToolState>()
            .init_resource::<CombatPanelState>()
            .init_resource::<ToolbarState>()
            .add_systems(Update, derive_toolbar_state);
        app.world_mut()
            .resource_mut::<InspectorState>()
            .focus_macro(crate::macro_units::MacroKey {
                macro_id: crate::macro_units::MacroId::Synthetic { q: 0, r: 0 },
                faction: ech_sim::FactionId::SideA,
            });
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            ech_sim::UnitId::new(1001),
            ech_sim::FactionId::SideA,
            false,
        );
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(ech_sim::FormationId::new(110));
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::UnitSelection);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<ToolbarState>().context(),
            ToolbarContext::GroupingSelection
        );
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(ech_sim::UnitId::new(1001))
        );
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(ech_sim::FormationId::new(110))
        );
    }

    #[test]
    fn button_colours_cover_normal_hover_pressed_and_disabled_states() {
        let theme = crate::ui_theme::OperationalUiTheme::default();
        assert_ne!(theme.button_normal, theme.button_hovered);
        assert_ne!(theme.button_hovered, theme.button_pressed);
        assert_ne!(theme.button_pressed, theme.button_disabled);
    }

    #[test]
    fn every_action_has_a_label_and_tooltip() {
        for action in ACTIONS {
            assert!(!action.label().is_empty());
            assert!(!action.tooltip().is_empty());
        }
    }

    #[test]
    fn offensive_lifecycle_buttons_expose_only_legal_phase_actions() {
        use ech_sim::{
            FrontLineOrderId, OffensiveExecution, OffensiveExecutionPhase as Phase, OffensivePlan,
            OffensivePlanId,
        };
        let state = ech_sim::GameState::new(ech_core::MicroHexMap::new());
        let mut plan = OffensivePlan {
            participant_scope: None,
            enemy_handling: ech_sim::OffensiveEnemyHandling::default(),
            id: OffensivePlanId::new(1),
            owner: ech_sim::FormationId::new(1),
            faction: ech_sim::FactionId::SideA,
            source: FrontLineOrderId::new(1),
            source_component: None,
            objective_cells: Vec::new(),
            revision: 1,
            execution: OffensiveExecution::default(),
        };
        for (phase, primary) in [
            (Phase::Planned, ToolbarAction::ExecuteOffensive),
            (Phase::Active, ToolbarAction::PauseOffensive),
            (Phase::Paused, ToolbarAction::ResumeOffensive),
            (Phase::Completed, ToolbarAction::DeleteOffensive),
        ] {
            plan.execution.phase = phase;
            assert!(offensive_action_state(primary, false, Some(&plan), &state, false).0);
            assert_eq!(
                offensive_action_state(
                    ToolbarAction::EditOffensive,
                    false,
                    Some(&plan),
                    &state,
                    false
                )
                .0,
                matches!(phase, Phase::Planned | Phase::Completed)
            );
            assert_eq!(
                offensive_action_state(
                    ToolbarAction::CancelExecution,
                    false,
                    Some(&plan),
                    &state,
                    false
                )
                .0,
                matches!(phase, Phase::Active | Phase::Paused)
            );
            assert!(!offensive_action_state(primary, true, Some(&plan), &state, false).0);
            for action in [
                ToolbarAction::ObjectiveEnemyHandling,
                ToolbarAction::BalancedEnemyHandling,
                ToolbarAction::ReductionEnemyHandling,
            ] {
                let (shown, enabled, _) =
                    offensive_action_state(action, false, Some(&plan), &state, false);
                assert!(shown && enabled);
                assert!(!offensive_action_state(action, true, Some(&plan), &state, false).0);
            }
        }
    }

    #[test]
    fn contexts_prioritise_tools_then_frontline_combat_and_inspector_focus() {
        assert_eq!(
            toolbar_context(
                false,
                false,
                false,
                false,
                InspectorFocus::Unit,
                false,
                false
            ),
            ToolbarContext::Hidden
        );
        assert_eq!(
            toolbar_context(false, false, false, false, InspectorFocus::Unit, true, true),
            ToolbarContext::UnitSelection
        );
        assert_eq!(
            toolbar_context(
                false,
                false,
                false,
                false,
                InspectorFocus::Formation,
                true,
                true
            ),
            ToolbarContext::FormationSelection
        );
        assert_eq!(
            toolbar_context(false, false, true, false, InspectorFocus::Unit, true, true),
            ToolbarContext::FrontLineSelection
        );
        assert_eq!(
            toolbar_context(true, false, true, true, InspectorFocus::Unit, true, true),
            ToolbarContext::FrontLineDrawing
        );
    }

    #[test]
    fn unit_context_shows_only_unit_actions_and_hq_link_is_explicit() {
        let simulation = simulation();
        let mut units = MapSelection::default();
        units.select_unit(UnitId::new(1090), ech_sim::FactionId::SideA, false);
        let formations = FormationSelection::default();
        let tool = FrontLineToolState::default();
        let (shown, enabled, _) = action_state(
            ToolbarAction::SelectCommandedFormation,
            ToolbarContext::UnitSelection,
            &simulation,
            &units,
            &formations,
            &tool,
        );
        assert!(shown && enabled);
        assert_eq!(
            commanded_formation(&simulation, &units),
            Some(FormationId::new(110))
        );
        for action in [
            ToolbarAction::Move,
            ToolbarAction::Attack,
            ToolbarAction::Halt,
        ] {
            assert!(
                action_state(
                    action,
                    ToolbarContext::UnitSelection,
                    &simulation,
                    &units,
                    &formations,
                    &tool,
                )
                .0
            );
        }
        assert!(
            !action_state(
                ToolbarAction::FrontLine,
                ToolbarContext::UnitSelection,
                &simulation,
                &units,
                &formations,
                &tool,
            )
            .0
        );
    }

    #[test]
    fn encounter_ux_order_subject_tracks_physical_hq_selected_subset_and_target_eligibility() {
        let mut simulation = simulation();
        let before = simulation.state().clone();
        let mut units = MapSelection::default();
        let hq = UnitId::new(1090);
        units.select_unit(hq, FactionId::SideA, false);
        let physical = direct_order_subject(&simulation, &units, ActiveMapTool::None);
        assert!(physical.contains("Physical HQ only") && physical.contains("1 HQ addressed"));
        let formation = commanded_formation(&simulation, &units).unwrap();
        select_descendant_units(formation, false, &simulation, &mut units);
        assert!(!units.units().contains(hq));
        assert!(
            direct_order_subject(&simulation, &units, ActiveMapTool::Move).contains("9 addressed")
        );
        units.select_unit(UnitId::new(1001), FactionId::SideA, false);
        units.select_unit(hq, FactionId::SideA, true);
        let target = ech_core::MicroHexCoord::new(4, 2);
        units.set_hovered(Some(target));
        let ids = units.units().iter().collect::<Vec<_>>();
        let eligible = simulation
            .state()
            .attack_eligibilities(&ids, target)
            .into_iter()
            .filter(|(_, r)| r.is_ok())
            .count();
        let attack = direct_order_subject(&simulation, &units, ActiveMapTool::Attack);
        assert!(attack.contains("2 units including 1 HQ"));
        assert!(attack.contains(&format!("{eligible}/2 eligible")));
        simulation.set_player_faction(FactionId::SideB);
        assert_eq!(
            direct_order_subject(&simulation, &units, ActiveMapTool::Attack),
            "Observed units | outside your command"
        );
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn encounter_ux_toolbar_promotion_clears_hq_orders_and_member_selection_opens_the_unit_inspector()
     {
        let mut app = hierarchy_toolbar_app(simulation());
        select_hierarchy_hqs(&mut app, &[1090]);
        let before = app.world().resource::<SimulationResource>().state().clone();
        interact_icon(
            &mut app,
            ToolbarAction::SelectCommandedFormation,
            Interaction::Pressed,
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(FormationId::new(110))
        );
        app.update();
        interact_icon(
            &mut app,
            ToolbarAction::SelectCombatUnits,
            Interaction::Pressed,
        );
        assert_eq!(app.world().resource::<MapSelection>().units().len(), 9);
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Unit
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn encounter_ux_new_subject_reveals_compact_scope_without_interrupting_manual_scroll() {
        let mut app = front_line_toolbar_test_app(
            simulation().state().clone(),
            ech_sim::FrontLineOrderId::new(0),
        );
        app.init_resource::<crate::hud::HudLayout>();
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::UnitSelection);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1090),
            FactionId::SideA,
            false,
        );
        app.update();
        let toolbar = app
            .world_mut()
            .query_filtered::<Entity, With<ToolbarRoot>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .get_mut::<ScrollPosition>(toolbar)
            .unwrap()
            .0
            .y = 90.;
        app.update();
        assert_eq!(app.world().get::<ScrollPosition>(toolbar).unwrap().0.y, 90.);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        app.update();
        assert_eq!(app.world().get::<ScrollPosition>(toolbar).unwrap().0.y, 0.);
        let instruction = app
            .world_mut()
            .query_filtered::<&Text, With<ToolbarInstruction>>()
            .single(app.world())
            .unwrap();
        assert!(instruction.starts_with("Selected Battalion |"));
    }

    #[test]
    fn halt_remains_available_and_queues_clear_while_advance_waits_in_combat() {
        let simulation = contact_simulation();
        let unit_id = UnitId::new(1);
        assert!(
            simulation
                .state()
                .destination_intent(unit_id)
                .is_some_and(|intent| intent.status().is_active())
        );
        assert!(
            simulation
                .order(unit_id)
                .is_none_or(|plan| !plan.status().is_active())
        );
        let mut units = MapSelection::default();
        units.select_unit(unit_id, FactionId::SideA, false);

        assert_eq!(
            action_state(
                ToolbarAction::Halt,
                ToolbarContext::UnitSelection,
                &simulation,
                &units,
                &FormationSelection::default(),
                &FrontLineToolState::default(),
            ),
            (true, true, None)
        );
        assert!(unit_command_ui_states(&simulation, &units)[0].has_active_order);

        let mut queue = CommandQueue::default();
        queue_halt_commands(&simulation, &units, &mut queue);
        assert_eq!(
            queue.drain(),
            vec![GameCommand::ClearMovementPlan { unit_id }]
        );
    }

    #[test]
    fn unrelated_unit_order_does_not_change_selected_unit_command_stamp() {
        let mut simulation = simulation();
        let mut units = MapSelection::default();
        units.select_unit(UnitId::new(1001), ech_sim::FactionId::SideA, false);
        let before = unit_command_ui_states(&simulation, &units);
        let other = UnitId::new(1002);
        let destination = simulation
            .unit(other)
            .unwrap()
            .position()
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|coordinate| simulation.state().can_enter(other, *coordinate))
            .unwrap();

        assert!(matches!(
            simulation.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id: other,
                destination,
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        assert_eq!(unit_command_ui_states(&simulation, &units), before);
    }

    #[test]
    fn attack_tool_admission_uses_generic_readiness_not_the_hovered_target() {
        let simulation = simulation();
        let mut units = MapSelection::default();
        units.select_unit(UnitId::new(1001), ech_sim::FactionId::SideA, false);
        units.set_hovered(Some(ech_core::MicroHexCoord::new(4, 2)));
        let result = action_state(
            ToolbarAction::Attack,
            ToolbarContext::UnitSelection,
            &simulation,
            &units,
            &FormationSelection::default(),
            &FrontLineToolState::default(),
        );
        assert_eq!(result, (true, true, None));
    }

    #[test]
    fn eligible_formation_enables_frontline_and_battalion_disables_with_reason() {
        let simulation = simulation();
        let units = MapSelection::default();
        let tool = FrontLineToolState::default();
        let mut formation = FormationSelection::default();
        formation.select(FormationId::new(110));
        assert_eq!(
            action_state(
                ToolbarAction::FrontLine,
                ToolbarContext::FormationSelection,
                &simulation,
                &units,
                &formation,
                &tool,
            ),
            (true, true, None)
        );
        formation.select(FormationId::new(10001));
        let result = action_state(
            ToolbarAction::FrontLine,
            ToolbarContext::FormationSelection,
            &simulation,
            &units,
            &formation,
            &tool,
        );
        assert!(result.0 && !result.1 && result.2.is_some());
    }

    #[test]
    fn create_corps_requires_two_canonical_candidates_and_queues_stable_ids() {
        let simulation = simulation();
        let units = MapSelection::default();
        let tool = FrontLineToolState::default();
        let mut formations = FormationSelection::default();
        formations.select(FormationId::new(110));
        let disabled = action_state(
            ToolbarAction::CreateCorps,
            ToolbarContext::FormationSelection,
            &simulation,
            &units,
            &formations,
            &tool,
        );
        assert!(disabled.0 && !disabled.1 && disabled.2.is_some());

        assert!(formations.toggle_corps_candidate(
            FormationId::new(112),
            simulation.state().oob(),
            simulation.clock().elapsed(),
        ));
        assert_eq!(
            action_state(
                ToolbarAction::CreateCorps,
                ToolbarContext::FormationSelection,
                &simulation,
                &units,
                &formations,
                &tool,
            ),
            (true, true, None)
        );

        assert_eq!(
            crate::hierarchy_input::resolve(
                crate::hierarchy_input::HierarchyAction::CreateCorps,
                &simulation,
                &units,
                &formations,
            ),
            Ok(GameCommand::CreateCorps {
                issuing_faction: ech_sim::FactionId::SideA,
                subordinate_formations: vec![FormationId::new(110), FormationId::new(112),],
            })
        );
    }

    #[test]
    fn corps_frontline_button_tracks_and_applies_the_one_authoritative_participation_command() {
        let mut simulation = simulation();
        let edge = simulation
            .state()
            .territorial_boundary(ech_sim::FactionId::SideA)
            .edges()[0];
        let mut state = simulation.state().clone();
        let corps = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        simulation = SimulationResource::new(state);
        let result = simulation.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: ech_sim::FactionId::SideA,
            commanding_formation: corps,
            edges: vec![edge],
        });
        let CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("valid Corps frontline expected");
        };
        let mut tool = FrontLineToolState::default();
        tool.select_order(Some(order_id));
        let units = MapSelection::default();
        let mut formations = FormationSelection::default();
        formations.select(FormationId::new(110));

        assert_eq!(
            action_state(
                ToolbarAction::RemoveFromFront,
                ToolbarContext::FrontLineSelection,
                &simulation,
                &units,
                &formations,
                &tool,
            ),
            (true, true, None)
        );
        assert!(
            !action_state(
                ToolbarAction::AssignToFront,
                ToolbarContext::FrontLineSelection,
                &simulation,
                &units,
                &formations,
                &tool,
            )
            .0
        );
        let command =
            selected_front_line_participation_command(&simulation, &units, &formations, &tool)
                .unwrap();
        assert_eq!(
            command,
            crate::frontline::front_line_participation_command(
                simulation.state(),
                order_id,
                FormationId::new(110)
            )
            .unwrap()
        );
        assert!(matches!(
            command,
            GameCommand::SetFrontLineParticipation {
                formation,
                participating: false,
                ..
            } if formation == FormationId::new(110)
        ));

        let administrative_parent = simulation
            .state()
            .oob()
            .administrative_parent(FormationId::new(110))
            .map(ech_sim::FormationRecord::id);
        let operational_parent = simulation
            .state()
            .oob()
            .effective_parent(FormationId::new(110), simulation.clock().elapsed())
            .map(ech_sim::FormationRecord::id);
        let original_participants = simulation
            .state()
            .front_line_order(order_id)
            .unwrap()
            .participating_formations()
            .to_vec();
        assert!(matches!(
            simulation.apply_command(&command),
            CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::ParticipationSet { .. })
        ));
        assert_eq!(
            simulation
                .state()
                .oob()
                .administrative_parent(FormationId::new(110))
                .map(ech_sim::FormationRecord::id),
            administrative_parent
        );
        assert_eq!(
            simulation
                .state()
                .oob()
                .effective_parent(FormationId::new(110), simulation.clock().elapsed())
                .map(ech_sim::FormationRecord::id),
            operational_parent
        );
        assert!(
            simulation
                .state()
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .iter()
                .all(|unit| !(1001..=1009).contains(&unit.value()))
        );
        assert_eq!(
            action_state(
                ToolbarAction::AssignToFront,
                ToolbarContext::FrontLineSelection,
                &simulation,
                &units,
                &formations,
                &tool,
            ),
            (true, true, None)
        );
        let add =
            selected_front_line_participation_command(&simulation, &units, &formations, &tool)
                .unwrap();
        assert!(matches!(
            simulation.apply_command(&add),
            CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::ParticipationSet { .. })
        ));
        assert_eq!(
            simulation
                .state()
                .front_line_order(order_id)
                .unwrap()
                .participating_formations(),
            original_participants
        );

        for eligible in [FormationId::new(112), FormationId::new(115)] {
            formations.select(eligible);
            assert!(matches!(
                selected_front_line_participation_command(
                    &simulation,
                    &units,
                    &formations,
                    &tool,
                ),
                Some(GameCommand::SetFrontLineParticipation {
                    formation,
                    participating: false,
                    ..
                }) if formation == eligible
            ));
        }
        formations.select(FormationId::new(102));
        let structure_revision = simulation.state().oob_structure_revision();
        assert!(
            selected_front_line_participation_command(&simulation, &units, &formations, &tool,)
                .is_none()
        );
        assert_eq!(
            simulation.state().oob_structure_revision(),
            structure_revision
        );
    }

    #[test]
    fn formation_frontline_action_focuses_existing_or_starts_creation() {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        install_provisional_front_lines(&mut state).unwrap();
        let expected = state
            .front_line_order_for_formation(FormationId::new(110))
            .unwrap()
            .id();
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(
                    coordinate,
                    ech_sim::TerritorialControl::Controlled(ech_sim::FactionId::SideA),
                )
                .unwrap();
        }
        assert!(matches!(
            state.effective_front_line(expected),
            ech_sim::EffectiveFrontLineResult::Unresolved { .. }
        ));
        let simulation = SimulationResource::new(state);
        let units = MapSelection::default();
        let mut tool = FrontLineToolState::default();
        let mut formation = FormationSelection::default();
        formation.select(FormationId::new(110));
        let occupied = action_state(
            ToolbarAction::FrontLine,
            ToolbarContext::FormationSelection,
            &simulation,
            &units,
            &formation,
            &tool,
        );
        assert_eq!(occupied, (true, true, None));
        let mut toolbar = ToolbarState::default();
        let mut input_mode = ActiveMapTool::Attack;
        assert!(activate_formation_front_line(
            simulation.state(),
            FormationId::new(110),
            &mut tool,
            &mut toolbar,
            &mut input_mode,
        ));
        assert_eq!(tool.selected_order(), Some(expected));
        assert!(!tool.blocks_map_orders());
        assert_eq!(toolbar.context, ToolbarContext::FrontLineSelection);
        assert_eq!(input_mode, ActiveMapTool::None);
        assert_eq!(formation.selected(), Some(FormationId::new(110)));
        assert_eq!(
            context_after_front_line_deselect(&formation),
            ToolbarContext::FormationSelection
        );
        assert_eq!(
            context_after_front_line_deselect(&FormationSelection::default()),
            ToolbarContext::Hidden
        );

        formation.select(FormationId::new(130));
        assert_eq!(
            action_state(
                ToolbarAction::FrontLine,
                ToolbarContext::FormationSelection,
                &simulation,
                &units,
                &formation,
                &tool,
            ),
            (true, true, None)
        );

        formation.select(FormationId::new(100));
        assert!(
            simulation
                .state()
                .oob()
                .formation(FormationId::new(100))
                .is_none()
        );
        assert!(!activate_formation_front_line(
            simulation.state(),
            FormationId::new(100),
            &mut tool,
            &mut toolbar,
            &mut input_mode,
        ));
        formation.select(FormationId::new(130));
        assert_eq!(
            action_state(
                ToolbarAction::FrontLine,
                ToolbarContext::FormationSelection,
                &simulation,
                &units,
                &formation,
                &tool,
            ),
            (true, true, None)
        );
        assert!(activate_formation_front_line(
            simulation.state(),
            FormationId::new(130),
            &mut tool,
            &mut toolbar,
            &mut input_mode,
        ));
        assert!(tool.blocks_map_orders());
        assert_eq!(tool.selected_order(), None);
        assert_eq!(toolbar.context, ToolbarContext::FrontLineDrawing);
        assert_eq!(input_mode, ActiveMapTool::FrontLineDraw);
    }

    #[test]
    fn drawing_and_selected_frontline_contexts_show_only_their_actions() {
        let simulation = simulation();
        let units = MapSelection::default();
        let formations = FormationSelection::default();
        let tool = FrontLineToolState::default();
        for action in [
            ToolbarAction::ConfirmFrontLine,
            ToolbarAction::CancelFrontLine,
        ] {
            assert!(
                action_state(
                    action,
                    ToolbarContext::FrontLineDrawing,
                    &simulation,
                    &units,
                    &formations,
                    &tool,
                )
                .0
            );
        }
        for action in [
            ToolbarAction::EditFrontLine,
            ToolbarAction::DeleteFrontLine,
            ToolbarAction::DeselectFrontLine,
        ] {
            assert!(
                action_state(
                    action,
                    ToolbarContext::FrontLineSelection,
                    &simulation,
                    &units,
                    &formations,
                    &tool,
                )
                .0
            );
        }
    }

    #[test]
    fn objective_hold_requires_explicit_point_edit_before_legacy_offensive_line() {
        let mut demo = ech_sim::build_objective_encounter(
            ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                .unwrap(),
        )
        .unwrap();
        let preview = demo
            .state
            .preview_frontline_objective(ech_sim::FrontLineObjectiveRequest {
                issuing_faction: ech_sim::FactionId::SideA,
                source: demo.player_source,
                execution_source: None,
                objective: ech_sim::FrontLineObjectiveSpec {
                    target: demo.hold_target,
                    ..Default::default()
                },
                relocation_handoffs: Vec::new(),
                offensive_handoff: None,
            })
            .unwrap();
        demo.state
            .apply_faction_command(
                ech_sim::FactionId::SideA,
                &GameCommand::SetFrontLineObjective {
                    preview: Box::new(preview),
                },
            )
            .unwrap();
        let simulation = SimulationResource::for_player(demo.state, ech_sim::FactionId::SideA);
        let mut formations = FormationSelection::default();
        formations.select(demo.player_formation);
        let mut line = FrontLineToolState::default();
        line.select_order(Some(demo.player_source));
        let before = simulation.state().clone();
        let (visible, enabled, reason) = action_state(
            ToolbarAction::OffensiveLine,
            ToolbarContext::FrontLineSelection,
            &simulation,
            &MapSelection::default(),
            &formations,
            &line,
        );
        assert!(visible);
        assert!(!enabled);
        assert!(
            reason
                .unwrap()
                .contains("Edit objective or Cancel objective")
        );
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn setup_creates_real_reusable_button_entities() {
        let mut app = App::new();
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default());
        app.add_systems(Startup, setup_toolbar);
        app.update();
        let count = app
            .world_mut()
            .query_filtered::<Entity, (With<Button>, With<ToolbarAction>)>()
            .iter(app.world())
            .count();
        assert_eq!(count, ACTIONS.len());
    }
    include!("toolbar/room_tests.rs");
    include!("toolbar_icon_tests.rs");
    include!("hierarchy_toolbar_tests.rs");
    include!("toolbar_grouping_tests.rs");
}
