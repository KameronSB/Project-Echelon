//! Retained operational controls. The HUD supplies the only panel rectangles.
//! The strip contains map tools and lifecycle actions. The side panel shares
//! the same typed buttons, queue and admission path for settings and reserves.
use super::*;
use crate::hud::{HudDetails, HudLayout, HudPanel};
use crate::ui_theme::{OperationalUiTheme, UiButtonEnabled, UiPointerSurface};
use ToolbarAction as A;
use ech_sim::{
    FormationId, FormationKind, GameState, OffensiveExecutionPhase as Phase, OffensivePlan,
};

pub(crate) fn room_size(world: &World) -> (f32, f32, f32) {
    let context = world
        .get_resource::<ToolbarState>()
        .map_or(ToolbarContext::Hidden, ToolbarState::context);
    if matches!(
        context,
        ToolbarContext::Hidden | ToolbarContext::FrontLineObjective
    ) || world
        .get_resource::<crate::defensive::DefensivePanel>()
        .is_some_and(|panel| panel.is_drawing())
        || world
            .get_resource::<crate::relocation::RelocationUi>()
            .is_some_and(|panel| panel.drafting)
    {
        return (0., 0., 0.);
    }
    let minimum = match context {
        ToolbarContext::FormationSelection => 686.,
        ToolbarContext::FrontLineSelection => 874.,
        // Keep the controls stationary when an explanation wraps to two lines.
        ToolbarContext::FrontLineDrawing | ToolbarContext::FrontLineEditing => {
            return (640., 92., 137.);
        }
        ToolbarContext::OffensivePlan => 797.,
        _ => 640.,
    };
    (minimum, 75., 118.)
}

#[derive(Default, Resource)]
pub(super) struct Room {
    reserves: bool,
    focus: Option<FormationId>,
    listing: Vec<FormationId>,
    roster: Option<(FormationId, u64, u64, u64)>,
    stamp: Option<Stamp>,
    pending: bool,
    proposals: Vec<GameCommand>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    owner: FormationId,
    candidate: Option<FormationId>,
    reserves: bool,
    plan_revision: u64,
    tool_revision: u64,
    faction: Option<ech_sim::FactionId>,
    delegation: u64,
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
enum Section {
    Settings,
    Roster,
    Explicit,
    Delegate,
    Role,
    Return,
    Configure,
}
#[derive(Component, Clone, Copy)]
enum Caption {
    Title,
    Subject,
    Scope,
    Progress,
    Status,
    Policy,
    Candidate,
    Assignment,
    Availability,
    Alert,
}
#[derive(Component, Clone, Copy)]
struct Label(A);

#[derive(Component)]
enum Gauge {
    Objective,
    Readiness,
}

fn gauge(parent: &mut ChildSpawnerCommands, kind: Gauge, color: Color) {
    let fill = crate::ui_theme::widgets::meter(parent, color, percent(100.));
    parent.commands().entity(fill).insert(kind);
}

impl A {
    fn short(self) -> &'static str {
        match self {
            Self::FrontLine => "Draw front",
            Self::OffensiveLine => "Offensive",
            Self::AddObjective => "Hold",
            Self::Capture => "Capture + hold",
            Self::ToggleReserveFormation => "Designate",
            Self::CommitReserveFormation => "Commit",

            Self::SelectCommandedFormation => "Formation",
            Self::SelectCombatUnits => "Battalions",
            Self::SelectParticipants => "Participants",
            Self::CreateBattleGroup => "Battle group",
            Self::EditOffensive => "Edit goal",
            Self::DeleteOffensive => "Delete goal",
            Self::EditFrontLine => "Edit front",
            Self::DeleteFrontLine => "Delete line",
            Self::DeselectFrontLine | Self::CloseOffensive => "Back",
            Self::CancelFrontLine => "Cancel",
            Self::CancelOffensive => "Discard",
            Self::ConfirmFrontLine | Self::ConfirmOffensive => "Confirm",
            Self::AssignToFront => "Join front",
            Self::RemoveFromFront => "Leave front",
            Self::CancelExecution => "Stop",
            Self::NoReserve | Self::NoExploitation => "None",
            Self::AutoReserve => "Auto",
            Self::TenPercentReserve => "10%",
            Self::TwentyPercentReserve => "20%",
            Self::ThirtyPercentReserve => "30%",
            Self::LimitedExploitation => "Limited",
            Self::HighlightAll => "All",
            Self::HighlightHold => "Hold",
            Self::HighlightAttack => "Attack",
            Self::HighlightSupport => "Support",
            Self::HighlightReserve => "Reserve",
            Self::HighlightExploiting => "Committed",
            Self::SelectReserveCohort => "Select cohort",
            Self::SelectWaitingReserves => "Select waiting",
            Self::OffensiveDetails => "Advanced detail",
            _ => self.label(),
        }
    }
    pub(super) fn in_roster(self) -> bool {
        matches!(
            self,
            Self::PrevFormation
                | Self::NextFormation
                | Self::InspectCorps
                | Self::ShowFormation
                | Self::AutomaticPolicy
                | Self::ToggleReserveFormation
                | Self::CommitReserveFormation
        )
    }
    fn slot_width(self) -> f32 {
        match self {
            Self::FormArmy | Self::CreateCorps => self.button_width(),
            Self::Capture | Self::PlanSettings | Self::CreateBattleGroup => 98.,
            Self::FrontLine => 76.,
            Self::OffensiveLine => 70.,
            Self::Defence => 65.,
            Self::AddObjective => 59.,
            Self::Fallback | Self::Reserves => 65.,
            Self::Relocate => 62.,
            Self::SelectCombatUnits => 72.,
            Self::SelectParticipants => 84.,
            Self::Draft(action) => match action {
                DraftAction::Mode(_) => 72.,
                DraftAction::Start | DraftAction::End => 40.,
                DraftAction::Replace => 57.,
                DraftAction::Undo | DraftAction::Redo => 44.,
            },
            Self::ConfirmFrontLine => 66.,
            Self::CancelFrontLine => 58.,
            Self::DeleteOffensive
            | Self::SelectCommandedFormation
            | Self::CloseCombat
            | Self::ParentPlan => 92.,
            _ => 76.,
        }
    }
}

const STRIP: &[A] = &[
    A::Move,
    A::Attack,
    A::Halt,
    A::SelectCommandedFormation,
    A::CreateBattleGroup,
    A::FrontLine,
    A::EditFrontLine,
    A::OffensiveLine,
    A::Defence,
    A::AddObjective,
    A::Capture,
    A::Fallback,
    A::Reserves,
    A::Relocate,
    A::Organise,
    A::SelectCombatUnits,
    A::SelectParticipants,
    A::CreateCorps,
    A::FormArmy,
    A::AssignToFront,
    A::RemoveFromFront,
    A::DeleteFrontLine,
    A::DeselectFrontLine,
    A::Draft(DraftAction::Mode(FrontMode::Automatic)),
    A::Draft(DraftAction::Mode(FrontMode::Endpoints)),
    A::Draft(DraftAction::Mode(FrontMode::Freehand)),
    A::Draft(DraftAction::Start),
    A::Draft(DraftAction::End),
    A::Draft(DraftAction::Replace),
    A::Draft(DraftAction::Undo),
    A::Draft(DraftAction::Redo),
    A::ConfirmFrontLine,
    A::CancelFrontLine,
    A::PlanSettings,
    A::ParentPlan,
    A::ExecuteOffensive,
    A::PauseOffensive,
    A::ResumeOffensive,
    A::CancelExecution,
    A::EditOffensive,
    A::DeleteOffensive,
    A::CloseOffensive,
    A::ConfirmOffensive,
    A::CancelOffensive,
    A::CloseCombat,
];

fn button(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme, action: A, strip: bool) {
    let separates = matches!(
        action,
        A::Reserves
            | A::Draft(DraftAction::Start | DraftAction::Undo)
            | A::ConfirmFrontLine
            | A::DeselectFrontLine
            | A::DeleteFrontLine
            | A::CreateCorps
            | A::SelectCommandedFormation
            | A::EditOffensive
            | A::CloseOffensive
            | A::ExecuteOffensive
            | A::PauseOffensive
            | A::ResumeOffensive
    );
    let lifecycle = matches!(
        action,
        A::ConfirmFrontLine
            | A::ConfirmOffensive
            | A::ExecuteOffensive
            | A::ResumeOffensive
            | A::CommitReserveFormation
    );
    parent
        .spawn((
            Name::new(format!("{} toolbar button", action.label())),
            Button,
            action,
            UiButtonEnabled(false),
            ToolbarButtonState {
                enabled: false,
                selected: false,
                disabled_reason: None,
                subject: None,
            },
            Node {
                display: Display::None,
                flex_direction: if strip {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                },
                flex_basis: if strip {
                    px(action.slot_width())
                } else {
                    px(0.)
                },
                flex_grow: 1.,
                max_width: if strip { px(150.) } else { percent(100.) },
                min_width: px(0.),
                margin: UiRect::left(px(if strip && separates { 6. } else { 0. })),
                height: px(if strip { 42. } else { 32. }),
                border: UiRect::all(px(1.)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(theme.button_normal),
            theme.panel_border(),
            Visibility::Hidden,
        ))
        .with_children(|b| {
            if strip && let Some(icon) = action.icon() {
                icons::spawn_at(
                    b,
                    icon,
                    theme.icon_size.min(20.),
                    if lifecycle { theme.ready } else { theme.accent },
                );
            }
            b.spawn((
                Label(action),
                Text::new(action.short()),
                TextFont {
                    font_size: FontSize::Px(if strip { 12. } else { 13. }),
                    ..default()
                },
                TextColor(theme.text),
                bevy::ui::FocusPolicy::Pass,
            ));
            for (mark, selected) in [
                (ToolbarMark::Selected, true),
                (ToolbarMark::Disabled, false),
            ] {
                b.spawn((
                    mark,
                    Node {
                        position_type: PositionType::Absolute,
                        left: if selected { percent(20.) } else { Val::Auto },
                        bottom: if selected { px(0.) } else { Val::Auto },
                        right: if selected { Val::Auto } else { px(4.) },
                        top: if selected { Val::Auto } else { px(5.) },
                        width: if selected { percent(60.) } else { px(7.) },
                        height: px(2.),
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::degrees(if selected { 0. } else { -45. })),
                    BackgroundColor(if selected { theme.accent } else { theme.muted }),
                    Visibility::Hidden,
                    bevy::ui::FocusPolicy::Pass,
                ));
            }
        });
}

fn caption(parent: &mut ChildSpawnerCommands, key: Caption, size: f32, color: Color) {
    parent.spawn((
        key,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Node {
            display: Display::None,
            flex_shrink: 0.,
            width: percent(100.),
            ..default()
        },
    ));
}
fn row(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme, name: &str, actions: &[A]) {
    if !name.is_empty() {
        parent.spawn((
            Text::new(name),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(theme.secondary),
            Node {
                margin: UiRect::top(px(3.)),
                ..default()
            },
        ));
    }
    parent
        .spawn(Node {
            width: percent(100.),
            column_gap: px(3.),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|p| {
            for &action in actions {
                button(p, theme, action, false);
            }
        });
}
fn section(
    parent: &mut ChildSpawnerCommands,
    section: Section,
    theme: &OperationalUiTheme,
    children: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn((
            section,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                width: percent(100.),
                row_gap: px(4.),
                padding: UiRect::all(px(theme.spacing)),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(theme.surface),
        ))
        .with_children(children);
}

pub(super) fn setup(commands: &mut Commands, theme: &OperationalUiTheme) {
    commands
        .spawn((
            Name::new("Operational orders"),
            ToolbarRoot,
            HudPanel::Toolbar,
            UiPointerSurface,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(px(8.), px(4.)),
                align_content: AlignContent::Center,
                justify_content: JustifyContent::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(3.),
                column_gap: px(3.),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme.panel_background),
            Visibility::Hidden,
            ScrollPosition::default(),
        ))
        .with_children(|p| {
            p.spawn((
                ToolbarInstruction,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    width: percent(100.),
                    flex_shrink: 0.,
                    min_height: px(20.),
                    padding: UiRect::left(px(5.)),
                    ..default()
                },
                BackgroundColor(theme.title_background),
            ));
            for &action in STRIP {
                button(p, theme, action, true);
            }
        });
    // Independent, noninteractive tooltip layer. Never clipped by the strip’s scroller.
    commands.spawn((
        ToolbarTooltip,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(theme.body_size),
            ..default()
        },
        TextColor(theme.text),
        Node {
            position_type: PositionType::Absolute,
            max_width: px(TOOLBAR_TOOLTIP_MAX_WIDTH),
            padding: UiRect::all(px(theme.spacing)),
            ..default()
        },
        BackgroundColor(theme.tooltip_background),
        Visibility::Hidden,
        GlobalZIndex(52),
        bevy::ui::FocusPolicy::Pass,
    ));

    commands
        .spawn((
            Name::new("Operational orders · inspector"),
            HudPanel::Operations,
            UiPointerSurface,
            ScrollPosition::default(),
            Visibility::Hidden,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                row_gap: px(7.),
                padding: UiRect::all(px(10.)),
                ..default()
            },
            BackgroundColor(theme.panel_background),
        ))
        .with_children(|p| {
            caption(p, Caption::Title, theme.heading_size, theme.accent);
            caption(p, Caption::Subject, theme.body_size, theme.text);
            caption(p, Caption::Scope, theme.body_size, theme.secondary);
            gauge(p, Gauge::Objective, theme.friendly);
            caption(p, Caption::Progress, theme.body_size, theme.text);
            caption(p, Caption::Status, theme.body_size, theme.warning);
            section(p, Section::Settings, theme, |s| {
                row(
                    s,
                    theme,
                    "POSTURE",
                    &[A::CautiousPosture, A::BalancedPosture, A::AggressivePosture],
                );
                row(
                    s,
                    theme,
                    "OFFENSIVE RESERVE   /   Eligible battalions",
                    &[
                        A::NoReserve,
                        A::AutoReserve,
                        A::TenPercentReserve,
                        A::TwentyPercentReserve,
                        A::ThirtyPercentReserve,
                    ],
                );
                row(
                    s,
                    theme,
                    "ENEMY HANDLING",
                    &[
                        A::ObjectiveEnemyHandling,
                        A::BalancedEnemyHandling,
                        A::ReductionEnemyHandling,
                    ],
                );
                row(
                    s,
                    theme,
                    "BREACH EXPLOITATION",
                    &[A::NoExploitation, A::LimitedExploitation],
                );
            });
            section(p, Section::Roster, theme, |s| {
                caption(s, Caption::Candidate, 15., theme.accent);
                row(s, theme, "", &[A::PrevFormation, A::NextFormation]);
                caption(s, Caption::Assignment, theme.body_size, theme.text);
                gauge(s, Gauge::Readiness, theme.ready);
                caption(s, Caption::Availability, theme.body_size, theme.secondary);
                caption(s, Caption::Alert, 13., theme.warning);
                section(s, Section::Explicit, theme, |r| {
                    row(
                        r,
                        theme,
                        "",
                        &[A::ToggleReserveFormation, A::CommitReserveFormation],
                    );
                    row(r, theme, "", &[A::ShowFormation]);
                });
                section(s, Section::Delegate, theme, |r| {
                    row(r, theme, "", &[A::InspectCorps])
                });
            });
            section(p, Section::Configure, theme, |s| {
                caption(s, Caption::Policy, theme.body_size, theme.text);
                row(s, theme, "", &[A::AutomaticPolicy]);
            });
            section(p, Section::Role, theme, |s| {
                row(
                    s,
                    theme,
                    "HIGHLIGHT PARTICIPANTS",
                    &[A::HighlightAll, A::HighlightHold, A::HighlightAttack],
                );
                row(
                    s,
                    theme,
                    "",
                    &[
                        A::HighlightSupport,
                        A::HighlightReserve,
                        A::HighlightExploiting,
                    ],
                );
                row(
                    s,
                    theme,
                    "RESERVE SELECTION",
                    &[A::SelectReserveCohort, A::SelectWaitingReserves],
                );
            });
            section(p, Section::Return, theme, |s| {
                row(s, theme, "", &[A::OffensiveDetails])
            });
        });
}

fn parent_plan(state: &GameState, owner: FormationId) -> Option<ech_sim::FrontLineOrderId> {
    let parent = state
        .oob()
        .effective_parent(owner, state.clock().elapsed())?;
    let source = state.front_line_order_for_formation(parent.id())?.id();
    let delegation = state.army_delegation(source)?;
    (delegation.child_objectives.contains_key(&owner) && delegation.offensive.is_some())
        .then_some(source)
}

fn delegated(state: &GameState, owner: FormationId) -> bool {
    state
        .oob()
        .effective_parent(owner, state.clock().elapsed())
        .and_then(|p| state.front_line_order_for_formation(p.id()))
        .and_then(|front| state.army_delegation(front.id()))
        .is_some_and(|d| d.children.contains_key(&owner))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn adjust(
    action: A,
    context: ToolbarContext,
    sim: &SimulationResource,
    formations: &FormationSelection,
    is_group: bool,
    front: &FrontLineToolState,
    tool: Option<&crate::offensive::OffensiveTool>,
    shown: &mut bool,
    enabled: &mut bool,
    reason: &mut Option<String>,
) {
    use ToolbarContext as C;
    let state = sim.state();
    let selected = formations.selected();
    let plan = tool
        .and_then(|t| t.selected)
        .and_then(|id| state.offensive_plan(id));
    let is_plan = context == C::OffensivePlan && !tool.is_some_and(|t| t.drawing) && plan.is_some();

    let is_command = matches!(context, C::FormationSelection | C::FrontLineSelection) && !is_group;
    let line = offensive_source(state, formations, front).and_then(|id| state.front_line_order(id));
    let owner = match context {
        C::OffensivePlan => plan.map(|p| p.owner).or_else(|| {
            tool.and_then(|t| t.source())
                .and_then(|id| state.front_line_order(id))
                .map(|l| l.commanding_formation())
        }),
        C::FrontLineSelection => line.map(|l| l.commanding_formation()),
        _ => selected,
    };
    let record = owner.and_then(|id| state.oob().formation(id));
    let available = match action {
        A::SelectParticipants if is_plan || context == C::FrontLineSelection => Some(None),
        A::Defence | A::Fallback if is_command => Some(
            line.is_none()
                .then(|| "Draw a frontline for this command first.".into()),
        ),
        A::Organise if is_group || context == C::GroupingSelection => Some(None),
        A::Relocate if is_command && context == C::FormationSelection => {
            Some(crate::relocation::begin_unavailable(record, state).map(str::to_owned))
        }
        A::Reserves if is_command || is_plan => Some(
            record
                .is_none_or(|f| !f.capabilities().can_execute_operations())
                .then(|| "Select a formation that can execute operational orders.".into()),
        ),
        A::Capture | A::AddObjective if is_command => {
            if action == A::Capture
                && line
                    .and_then(|l| state.objective_for_source(l.id()))
                    .is_some_and(|o| o.phase != ech_sim::FrontLineObjectivePhase::Cleared)
            {
                *shown = false;
                *enabled = false;
                return;
            }
            Some(
                crate::frontline_objective::player_source_for_context(sim, formations, front).err(),
            )
        }
        A::EditOffensive if *shown && is_plan && plan.and_then(|p|state.army_delegation(p.source)).is_some_and(|d|!d.overrides.is_empty()) =>
            Some(Some("An active Corps objective overrides this Army order. Stop execution before redrawing it.".into())),
        A::PlanSettings if is_plan => Some(None),
        A::ParentPlan if is_plan && owner.and_then(|id| parent_plan(state, id)).is_some() => {
            Some(None)
        }
        A::DeleteFrontLine | A::DeleteOffensive | A::EditOffensive
            if *shown
                && owner.is_some_and(|id| {
                    delegated(state, id)
                        && !(action == A::EditOffensive && state.corps_can_receive_objective(id))
                }) =>
        {
            Some(Some(
                "This Corps sector belongs to an Army. Manage its boundaries from the Army’s Defence panel.".into(),
            ))
        }
        A::ConfirmOffensive if *shown => {
            let limit = tool
                .and_then(|t| t.source())
                .and_then(|id| state.army_delegation(id))
                .map_or(2, |d| d.children.len() * 2);
            if tool.is_some_and(|t| t.draft_size() < limit) {
                Some(Some(if limit>2 {format!(
                    "Draw at least {limit} connected cells, two for each Corps sector."
                )}else{"Draw at least two connected objective cells.".into()}))
            } else {
                None
            }
        }
        _ => None,
    };
    if let Some(blocked) = available {
        *shown = true;
        *enabled = blocked.is_none();
        *reason = blocked;
    }
    if (is_group && !matches!(action, A::CreateCorps | A::FormArmy | A::Organise))
        || (context == C::FormationSelection && !is_group && action.hierarchy_action())
    {
        *shown = false;
        *enabled = false;
    }
    if *shown
        && (is_command || is_plan)
        && record.is_some_and(|f| !sim.can_command_faction(f.faction()))
        && !matches!(action, A::DeselectFrontLine | A::CloseOffensive)
    {
        *enabled = false;
        *reason = Some("This formation belongs to another country.".into());
    }
}

fn subject(world: &World) -> Option<FormationId> {
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    let selected = world.resource::<FormationSelection>().selected();
    match world.resource::<ToolbarState>().context() {
        ToolbarContext::OffensivePlan => world
            .get_resource::<crate::offensive::OffensiveTool>()?
            .source()
            .and_then(|id| state.front_line_order(id))
            .map(|line| line.commanding_formation()),
        ToolbarContext::FrontLineSelection => world
            .resource::<FrontLineToolState>()
            .selected_order()
            .and_then(|id| state.front_line_order(id))
            .map(|line| line.commanding_formation()),
        ToolbarContext::FormationSelection => selected,
        _ => None,
    }
}

pub(crate) fn open_offensive(world: &mut World) {
    open(world, false);
}
pub(crate) fn open_reserves(world: &mut World) {
    open(world, true);
}
fn open(world: &mut World, reserves: bool) {
    if let Some(mut room) = world.get_resource_mut::<Room>() {
        room.reserves = reserves;
        room.stamp = None;
        room.pending = true;
    }
    if let Some(mut hud) = world.get_resource_mut::<HudLayout>() {
        hud.open_details(HudDetails::Operations);
    }
}

fn open_plan(world: &mut World, id: FormationId) {
    let mut source = None;
    world.resource_scope(|world, mut tool: Mut<crate::offensive::OffensiveTool>| {
        let state = world.resource::<SimulationResource>().state();
        if let Some(line) = state.front_line_order_for_formation(id)
            && state.offensive_plan_for_source(line.id()).is_some()
            && tool.open(state, line.id())
        {
            source = Some(line.id());
        }
    });
    if source.is_none() {
        return;
    }
    world.resource_mut::<FormationSelection>().select(id);
    world.resource_mut::<InspectorState>().focus_formation();
    world.resource_mut::<MapSelection>().clear_units();
    world
        .resource_mut::<FrontLineToolState>()
        .select_order(None);
    world
        .resource_mut::<ToolbarState>()
        .activate(ToolbarContext::OffensivePlan);
    *world.resource_mut::<ActiveMapTool>() = ActiveMapTool::None;
    open(world, false);
}

fn rejection(reason: ech_sim::CommandHierarchyRejection) -> String {
    use ech_sim::CommandHierarchyRejection as R;
    match reason {
        R::OperationalConflict(_)=>"No available roster, or a reserve or operation already owns this formation. Release conflicting duties first.".into(),
        R::IneligibleFormation(_)=>"Select an independently commandable direct subordinate. Armies can designate only Corps.".into(),
        R::WrongFaction|R::CountryAuthorityRequired=>"Only the owning country may change this designation.".into(),
        _=>"This command does not own the reserve. Check the operational reporting line.".into()
    }
}

pub(crate) fn reserve_command(
    sim: &SimulationResource,
    owner: FormationId,
    candidate: FormationId,
    action: A,
) -> Result<GameCommand, String> {
    let state = sim.state();
    let issuing_faction = state
        .oob()
        .formation(owner)
        .ok_or("Reserve owner is unavailable.")?
        .faction();
    let command = if action == A::CommitReserveFormation {
        let reserve = state
            .check_reserve_commit(issuing_faction, owner, candidate)
            .map_err(|e| {
                if state.reserve_formation(candidate).is_none() {
                    "Designate this formation first.".into()
                } else {
                    rejection(e)
                }
            })?;
        if reserve.committed.len() == reserve.participants.len() {
            return Err("All participants are already committed.".into());
        }
        GameCommand::CommitReserveFormation {
            issuing_faction,
            owner,
            formation: candidate,
        }
    } else {
        let designated = state.reserve_formation(candidate).is_none();
        state
            .check_reserve_designation(issuing_faction, owner, candidate, designated)
            .map_err(rejection)?;
        GameCommand::SetReserveFormation {
            issuing_faction,
            owner,
            formation: candidate,
            designated,
        }
    };
    if !sim.permits_command(&command) {
        return Err("This command is outside your authority.".into());
    }
    Ok(command)
}

fn roster_ids(state: &GameState, id: FormationId) -> Vec<ech_sim::UnitId> {
    state.reserve_formation(id).map_or_else(
        || state.effective_operational_manoeuvre_battalion_ids(id),
        |r| r.participants.iter().copied().collect(),
    )
}

fn roster_stamp(state: &GameState, owner: FormationId) -> (FormationId, u64, u64, u64) {
    (
        owner,
        state.oob_structure_revision(),
        state.operational_membership_revision(),
        state.oob().operational_revision_at(state.clock().elapsed()),
    )
}

pub(super) fn dispatch(world: &mut World, action: A) {
    if action == A::PlanSettings {
        open(world, false);
        return;
    }
    let Some(owner) = subject(world) else {
        return;
    };
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    if action == A::ParentPlan {
        if let Some(parent) = parent_plan(state, owner).and_then(|id| state.front_line_order(id)) {
            open_plan(world, parent.commanding_formation());
        }
        return;
    }
    let Some(room) = world.get_resource::<Room>() else {
        return;
    };
    if !world.resource::<HudLayout>().visible(HudPanel::Operations)
        || room.roster != Some(roster_stamp(state, owner))
    {
        return;
    }
    if action == A::AutomaticPolicy {
        if state
            .front_line_order_for_formation(owner)
            .and_then(|l| state.offensive_plan_for_source(l.id()))
            .is_some()
        {
            open_plan(world, owner);
        } else {
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Defensive);
        }
        return;
    }
    let Some(candidate) = room.focus else {
        return;
    };
    if matches!(action, A::PrevFormation | A::NextFormation) {
        let Some(index) = room.listing.iter().position(|&id| id == candidate) else {
            return;
        };
        let len = room.listing.len();
        let next = (index
            + if action == A::NextFormation {
                1
            } else {
                len - 1
            })
            % len;
        let next = room.listing.get(next).copied();
        world.resource_mut::<Room>().focus = next;
        return;
    }
    if action == A::InspectCorps {
        open_plan(world, candidate);
        return;
    }
    if !room.reserves {
        return;
    }
    if action == A::ShowFormation {
        let ids = roster_ids(state, candidate);
        world.resource_scope(|world, mut selection: Mut<MapSelection>| {
            selection.select_units(&ids, world.resource::<SimulationResource>(), false);
        });
        world.resource_mut::<FormationSelection>().clear();
        world
            .resource_mut::<FrontLineToolState>()
            .select_order(None);
        world.resource_mut::<CombatPanelState>().close();
        world.resource_mut::<InspectorState>().focus_unit();
        world
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::UnitSelection);
        *world.resource_mut::<ActiveMapTool>() = ActiveMapTool::None;
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Selection);
        return;
    }
    match reserve_command(sim, owner, candidate, action) {
        Ok(command) if room.proposals.iter().any(|candidate| candidate == &command) => {
            world.resource_mut::<CommandQueue>().push(command)
        }
        Ok(_) => world
            .resource_mut::<crate::selection::ContextualOrderFeedback>()
            .set("Reserve assignment changed. Review it before trying again."),
        Err(reason) => world
            .resource_mut::<crate::selection::ContextualOrderFeedback>()
            .set(reason),
    }
}

#[derive(Default)]
struct Readout {
    title: String,
    subject: String,
    scope: String,
    progress: String,
    control: Option<f32>,
    readiness: Option<f32>,
    status: String,
    candidate: String,
    assignment: String,
    availability: String,
    alert: String,
    policy: String,
    commands: Vec<(A, Result<(), String>)>,
    explicit: bool,
    delegated: bool,
    configure: bool,
    settings: bool,
    roles: bool,
}

fn formation_name(state: &GameState, id: FormationId) -> &str {
    state
        .oob()
        .formation(id)
        .map_or("Unavailable command", |f| f.technical_label())
}
pub(crate) fn phase_label(plan: &OffensivePlan) -> &'static str {
    use ech_sim::OffensiveLifecycle as L;
    match plan.execution.phase {
        Phase::Planned => "Planned",
        Phase::Paused => "Paused",
        Phase::Completed => "Complete",
        Phase::Active => match plan.execution.reorganisation.lifecycle {
            L::Executing => "Executing",
            L::Reorganising => "Reorganising",
            L::Culminated => "Culminated",
            L::Ready => "Ready",
        },
    }
}
fn participant_counts(plans: &[&OffensivePlan]) -> String {
    use ech_sim::OffensiveParticipantStatus as P;
    let mut totals = [0_usize; 5];
    for p in plans.iter().flat_map(|p| &p.execution.participants) {
        totals[0] += 1;
        match p.status {
            P::Advancing => totals[1] += 1,
            P::Satisfied => totals[2] += 1,
            P::Stalled | P::Failed => totals[3] += 1,
            P::ManualOverride => totals[4] += 1,
            _ => {}
        }
    }
    let waiting = plans
        .iter()
        .map(|p| p.execution.reserves.selected.len())
        .sum::<usize>();
    let [count, advancing, satisfied, blocked, manual] = totals;
    format!(
        "Snapshot   {count} Bn   ·   {waiting} in reserve cohort\n{advancing} advancing   ·   {satisfied} satisfied\n{blocked} stalled or failed   ·   {manual} manual"
    )
}

/// The Army source has no execution roster. Retain its current child plan
/// identities, including any explicit Corps objective overrides.
fn executing_plans<'a>(state: &'a GameState, plan: &'a OffensivePlan) -> Vec<&'a OffensivePlan> {
    state.army_delegation(plan.source).map_or_else(
        || vec![plan],
        |delegation| {
            delegation
                .child_objectives
                .iter()
                .filter_map(|(id, child)| {
                    state.offensive_plan(*delegation.overrides.get(id).unwrap_or(child))
                })
                .collect()
        },
    )
}

/// Read only the pinned operation. Later attachments are not automatically
/// participants and a removed execution row is historical evidence.
pub(super) fn operation_units(
    sim: &SimulationResource,
    context: ToolbarContext,
    front: &FrontLineToolState,
    tool: Option<&crate::offensive::OffensiveTool>,
) -> Result<Vec<ech_sim::UnitId>, &'static str> {
    let state = sim.state();
    let mut ids = Vec::new();
    let faction = match context {
        ToolbarContext::FrontLineSelection => {
            let source = front
                .selected_order()
                .and_then(|id| state.front_line_order(id))
                .ok_or("Select an existing frontline.")?;
            if let Some(delegation) = state.army_delegation(source.id()) {
                for &child in delegation.children.values() {
                    if let Some(order) = state.front_line_order(child) {
                        ids.extend_from_slice(order.deployment().unit_ids());
                    }
                }
            } else {
                ids.extend_from_slice(source.deployment().unit_ids());
            }
            source.owning_faction()
        }
        ToolbarContext::OffensivePlan => {
            let plan = tool
                .filter(|t| !t.drawing)
                .and_then(|t| t.selected)
                .and_then(|id| state.offensive_plan(id))
                .ok_or("Select an existing offensive plan.")?;
            if plan.execution.phase == Phase::Planned {
                return Err("Execute the plan to establish its participation roster.");
            }
            for active in executing_plans(state, plan) {
                ids.extend(
                    active
                        .execution
                        .participants
                        .iter()
                        .filter(|p| p.status != ech_sim::OffensiveParticipantStatus::Removed)
                        .map(|p| p.unit_id),
                );
            }
            plan.faction
        }
        _ => return Err("Select a frontline or offensive plan."),
    };
    if !sim.can_command_faction(faction) {
        return Err("These participants belong to another country.");
    }
    ids.retain(|id| {
        sim.unit(*id).is_some_and(|u| {
            u.is_on_map() && u.faction() == faction && u.role() == UnitRole::Battalion
        }) && (!state.uses_explicit_countries() || sim.can_inspect_unit_personnel(*id))
    });
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        Err("No on-map battalions are assigned to this operation.")
    } else {
        Ok(ids)
    }
}

/// Reuse physical list selection, including its normal deselection of
/// command IDs and drawing tools. This changes no participant or order.
pub(super) fn select_battalions(world: &mut World, mut ids: Vec<ech_sim::UnitId>) {
    use bevy::ecs::system::SystemState;
    let mut inputs = SystemState::<(
        crate::selection::SelectionContext,
        Res<SimulationResource>,
        Option<Res<crate::combat::CombatVisibilityPolicy>>,
        ResMut<MapSelection>,
        ResMut<InspectorState>,
    )>::new(world);
    let Ok((mut context, sim, policy, mut selection, mut inspector)) = inputs.get_mut(world) else {
        return;
    };
    let policy = policy.as_deref().copied().unwrap_or_default();
    ids.retain(|id| {
        sim.unit(*id).is_some_and(|u| {
            u.is_on_map()
                && u.role() == UnitRole::Battalion
                && sim.can_command_faction(u.faction())
                && policy.permits(u.faction())
        }) && (!sim.state().uses_explicit_countries() || sim.can_inspect_unit_personnel(*id))
    });
    if let Some(&primary) = ids.first()
        && context.select_physical_range(
            primary,
            ids.into_iter(),
            &sim,
            policy,
            &mut selection,
            &mut inspector,
            false,
        )
    {
        if let Some(mut tool) = world.get_resource_mut::<crate::offensive::OffensiveTool>() {
            tool.close();
        }
        if let Some(mut hud) = world.get_resource_mut::<HudLayout>() {
            hud.open_details(HudDetails::Selection);
        }
    } else if let Some(mut feedback) =
        world.get_resource_mut::<crate::selection::ContextualOrderFeedback>()
    {
        feedback.set("No visible battalions are available in this selection.");
    }
}
fn block(state: &GameState, plan: &OffensivePlan) -> String {
    if let Some(reason) =
        plan.execution
            .suspended
            .or_else(|| match state.offensive_plan_status(plan.id) {
                Some(ech_sim::OffensivePlanStatus::Blocked(reason)) => Some(reason),
                _ => None,
            })
    {
        return crate::offensive::block_reason_text(reason);
    }
    if !plan.execution.failed_contacts.is_empty() {
        return "Failed contact requires explicit reactivation.".into();
    }
    use ech_sim::CulminationReason as R;
    match plan.execution.reorganisation.reason {
        Some(R::FailedContactRequiresReactivation) => {
            "Failed contact requires explicit reactivation."
        }
        Some(R::FrontageSafety) => "Holding gains until critical gaps are repaired.",
        Some(R::InsufficientReadyPower) => "Insufficient ready combat power. Waiting for recovery.",
        None => "",
    }
    .into()
}
fn plan_readout(
    state: &GameState,
    tool: &crate::offensive::OffensiveTool,
    source: &ech_sim::FrontLineOrder,
    plan: Option<&OffensivePlan>,
    owner: FormationId,
) -> Readout {
    let army = state.army_delegation(source.id());
    let mut view = Readout {
        title: "OFFENSIVE PLAN".into(),
        subject: formation_name(state, owner).into(),
        ..default()
    };
    if tool.drawing {
        let sector_count = army.map_or(1, |d| d.children.len());
        view.scope = format!(
            "Source   {} authored edges\nObjective   {} cells  /  {} minimum",
            source.edges().len(),
            tool.draft_size(),
            sector_count * 2
        );
        view.progress="Trace connected hexes to mark the objective. Drag again to replace the line or retrace to erase its tail.".into();
        view.status = tool
            .error()
            .unwrap_or("Enter confirms the draft. Escape discards it.")
            .to_owned();
        return view;
    }
    let Some(plan) = plan else {
        return view;
    };
    view.settings = true;
    view.roles = army.is_none();
    view.subject = format!("{}    /    {}", view.subject, phase_label(plan));
    let held = plan
        .objective_cells
        .iter()
        .filter(|&&cell| {
            state.control_at(cell) == Some(ech_sim::TerritorialControl::Controlled(plan.faction))
        })
        .count();
    if !plan.objective_cells.is_empty() {
        view.control = Some(held as f32 / plan.objective_cells.len() as f32);
    }
    let plans = executing_plans(state, plan);
    let by = if let Some(d) = army {
        format!("Delegated to {} Corps", d.children.len())
    } else if let Some(scope) = plan.participant_scope.as_ref() {
        format!("Local response  ·  {} participants", scope.len())
    } else {
        format!(
            "Current front  ·  {} Bn",
            source.deployment().unit_ids().len()
        )
    };
    let target = plan
        .objective_cells
        .first()
        .zip(plan.objective_cells.last())
        .map_or(String::new(), |(a, b)| {
            format!("   ({}, {}) to ({}, {})", a.q(), a.r(), b.q(), b.r())
        });
    view.scope = format!(
        "{by}\nFront   {} authored edges\nObjective{target}\n{held} / {} target hexes controlled",
        source.edges().len(),
        plan.objective_cells.len()
    );
    view.progress = if plan.execution.phase == Phase::Planned {
        "Execute takes a snapshot of eligible participants. Manual orders keep priority.".into()
    } else {
        participant_counts(&plans)
    };
    view.status = tool
        .error()
        .map(str::to_owned)
        .unwrap_or_else(|| block(state, plan));
    if view.status.is_empty()
        && let Some((child, reason)) = plans.iter().find_map(|p| {
            let reason = block(state, p);
            (!reason.is_empty()).then_some((p, reason))
        })
    {
        view.status = format!("{}   {reason}", formation_name(state, child.owner));
    }
    view
}

fn duty_counts(state: &GameState, ids: &[ech_sim::UnitId]) -> String {
    use ech_sim::{UnitDutyExecution as Mode, UnitDutyRole as Role};
    let (
        mut front,
        mut rear,
        mut reserve,
        mut other,
        mut free,
        mut recovering,
        mut manual,
        mut idle,
    ) = (0, 0, 0, 0, 0, 0, 0, 0);
    for &id in ids {
        let Some(duty) = state.unit_duty(id) else {
            continue;
        };
        match duty.role {
            Role::Frontline => front += 1,
            Role::RearSupport => rear += 1,
            Role::Reserve => reserve += 1,
            Role::Unassigned => free += 1,
            _ => other += 1,
        }
        if duty.manual_protected {
            manual += 1;
        }
        if duty.execution == Mode::Recovering {
            recovering += 1;
        }
        if duty.execution == Mode::AwaitingOrders {
            idle += 1;
        }
    }
    format!(
        "Duties   {front} front   ·   {rear} rear   ·   {reserve} reserve\n{free} unassigned   ·   {other} other\nActivity   {idle} idle   ·   {recovering} recovering\n{manual} protected by manual orders"
    )
}

fn reserve_readout(
    room: &mut Room,
    sim: &SimulationResource,
    owner: FormationId,
    source: Option<&ech_sim::FrontLineOrder>,
) -> Readout {
    let state = sim.state();
    let mut view = Readout {
        title: "FORMATION RESERVES".into(),
        subject: format!("Owner    /    {}", formation_name(state, owner)),
        ..default()
    };
    let plan = source.and_then(|line| state.offensive_plan_for_source(line.id()));
    let defence = source.and_then(|line| state.defensive_operation(line.id()));
    view.configure = true;
    view.policy = if let Some(p) = plan {
        format!(
            "AUTOMATIC   /   Offensive reserve  ·  {}\nEach plan uses eligible battalions. Whole formations are designated separately.",
            crate::offensive::reserve_policy_label(p.execution.reserve_policy)
        )
    } else if let Some(d) = defence {
        let target = if source.is_some_and(|line| state.army_delegation(line.id()).is_some()) {
            "Each Corps allocates its own defence power.".to_owned()
        } else {
            format!(
                "{} available / {} target defence power",
                d.reserve_available_power, d.reserve_target_power
            )
        };
        format!(
            "AUTOMATIC   /   Defence  ·  {}\n{target}\nCoherent groups take priority.",
            crate::offensive::reserve_policy_label(d.intent.reserve_policy)
        )
    } else if source.is_some() {
        "AUTOMATIC   /   No active allocation\nUse defence settings to assign a share of eligible combat power.".into()
    } else {
        "AUTOMATIC   /   No front\nDraw a front before setting automatic allocation.".into()
    };
    view.commands.push((
        A::AutomaticPolicy,
        source
            .is_some()
            .then_some(())
            .ok_or_else(|| "Draw a front first.".into()),
    ));
    let Some(id) = room.focus else {
        view.status =
            "No subordinate formation here. Choose a Corps or Army to manage a command reserve."
                .into();
        return view;
    };
    view.explicit = true;
    let ids = roster_ids(state, id);
    let reserve = state.reserve_formation(id);
    let summary = state.operational_summary(id);
    view.readiness = summary
        .filter(|s| s.power > 0)
        .map(|s| s.ready_power as f32 / s.power as f32);
    let power = summary.map_or_else(
        || "Formation power unavailable".to_owned(),
        |s| {
            format!(
                "Formation power   {} ready / {} total",
                s.ready_power, s.power
            )
        },
    );
    view.assignment = match reserve {
        Some(r) => {
            use ech_sim::ReserveFormationState as R;
            let state_label = match r.state {
                R::Staging => "Staging",
                R::Coherent => "Coherent",
                R::PartiallyCommitted => "Partly committed",
                R::Committed => "Committed",
                R::Reintegrating => "Reintegrating",
            };
            let staging = r.staging.map_or_else(
                || "No staging point".to_owned(),
                |p| format!("Staging ({}, {})", p.q(), p.r()),
            );
            let source = if r.automatic_source.is_some() {
                "Automatic"
            } else {
                "Designated"
            };
            format!(
                "{source}    /    {state_label}\nReserve owner    {}\n{} Bn   ·   {} committed   ·   {} held back\n{staging}   ·   {} withdrawing\n{} manual detachments\n{power}",
                formation_name(state, r.owner),
                r.participants.len(),
                r.committed.len(),
                r.participants.len().saturating_sub(r.committed.len()),
                r.withdrawing.len(),
                r.manual_units.len()
            )
        }
        None => format!("Undesignated   ·   {} manoeuvre Bn\n{power}", ids.len()),
    };
    view.availability = duty_counts(state, &ids);
    if reserve.is_some_and(|r| r.owner == owner && r.committed.len() < r.participants.len())
        && source
            .and_then(|line| state.army_delegation(line.id()))
            .is_some_and(|d| d.child_objectives.contains_key(&id))
    {
        view.alert = "Commit also requests execution of this Corps’ delegated objective.".into();
    }
    for a in [A::ToggleReserveFormation, A::CommitReserveFormation] {
        let result = reserve_command(sim, owner, id, a);
        if let Err(reason) = &result {
            if view.alert.is_empty() {
                view.alert = reason.clone();
            }
        } else if let Ok(command) = &result {
            room.proposals.push(command.clone());
        }
        view.commands.push((a, result.map(|_| ())));
    }
    view.commands.push((
        A::ShowFormation,
        (!ids.is_empty())
            .then_some(())
            .ok_or_else(|| "No battalions available.".into()),
    ));
    view
}

fn readout(room: &mut Room, world: &World, owner: FormationId) -> Option<Readout> {
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    let tool = world.get_resource::<crate::offensive::OffensiveTool>()?;
    let source = state.front_line_order_for_formation(owner);
    let plan = source.and_then(|l| state.offensive_plan_for_source(l.id()));
    let delegation = source.and_then(|l| state.army_delegation(l.id()));
    let roster = roster_stamp(state, owner);
    if room.roster != Some(roster) {
        room.listing = state
            .oob()
            .effective_children(owner, state.clock().elapsed())
            .into_iter()
            .filter(|r| r.kind() != FormationKind::BattalionFormation && r.is_active())
            .map(|r| r.id())
            .collect();
        room.listing.sort_unstable();
        room.focus = room.listing.first().copied();
        room.roster = Some(roster);
        room.stamp = None;
    }
    let stamp = Stamp {
        owner,
        candidate: room.focus,
        reserves: room.reserves,
        plan_revision: plan.map_or(0, |p| p.revision),
        tool_revision: tool.revision,
        faction: sim.player_faction(),
        delegation: delegation.map_or(0, |d| d.revision),
    };
    if room.stamp == Some(stamp) && !world.is_resource_changed::<SimulationResource>() {
        return None;
    }
    room.stamp = Some(stamp);
    room.proposals.clear();
    if state
        .oob()
        .formation(owner)
        .is_none_or(|f| !sim.can_command_faction(f.faction()))
    {
        return Some(Readout {
            title: "OPERATIONS".into(),
            status: "Another country's orders are unavailable.".into(),
            ..default()
        });
    }
    let mut view = if room.reserves {
        reserve_readout(room, sim, owner, source)
    } else if let Some(front) = source {
        plan_readout(state, tool, front, plan, owner)
    } else {
        Readout::default()
    };
    if let Some(id) = room.focus {
        let count = room.listing.len();
        let index = room
            .listing
            .iter()
            .position(|i| *i == id)
            .unwrap_or_default()
            + 1;
        let name = formation_name(state, id);
        view.candidate = format!("{index} / {count}    {name}");
        if !room.reserves
            && !tool.drawing
            && let Some(d) = delegation
        {
            view.delegated = true;
            let scope = d.scopes.get(&id).map_or_else(
                || "Scope pending".into(),
                |edges| format!("{} sector edges", edges.len()),
            );
            let child = d
                .overrides
                .get(&id)
                .or_else(|| d.child_objectives.get(&id))
                .and_then(|p| state.offensive_plan(*p));
            if let Some(child) = child {
                let kind = if d.overrides.contains_key(&id) {
                    "Local override"
                } else {
                    "Delegated"
                };
                view.assignment = format!(
                    "{kind}    /    {}\n{scope}   ·   {} objective cells",
                    phase_label(child),
                    child.objective_cells.len()
                );
                view.availability = participant_counts(&[child]);
                view.alert = block(state, child);
                if let Some(r) = state.reserve_formation(id)
                    && r.committed.len() < r.participants.len()
                {
                    view.alert =
                        "Army reserve. Commit the Corps to release it for execution.".into();
                }
            }
            view.commands.push((
                A::InspectCorps,
                child
                    .is_some()
                    .then_some(())
                    .ok_or_else(|| "No Corps objective is linked.".into()),
            ));
        }
        if count > 1 && (view.delegated || view.explicit) {
            view.commands
                .extend([(A::PrevFormation, Ok(())), (A::NextFormation, Ok(()))]);
        }
    }
    Some(view)
}

fn render(world: &mut World, view: &Readout, reset: bool) {
    let mut meters = world.query::<(&Gauge, &ChildOf, &mut Node)>();
    let mut tracks = Vec::with_capacity(2);
    for (kind, parent, mut fill) in meters.iter_mut(world) {
        let value = match kind {
            Gauge::Objective => view.control,
            Gauge::Readiness => view.readiness,
        };
        crate::ui_theme::widgets::fill(&mut fill, value);
        tracks.push((parent.parent(), value.is_some()));
    }
    for (track, show) in tracks {
        if let Some(mut node) = world.get_mut::<Node>(track) {
            let display = if show { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
    }
    for (section, mut node) in world.query::<(&Section, &mut Node)>().iter_mut(world) {
        let shown = match section {
            Section::Settings | Section::Return => view.settings,
            Section::Configure => view.configure,
            Section::Role => view.roles,
            Section::Explicit => view.explicit,
            Section::Roster => view.explicit || view.delegated,
            Section::Delegate => view.delegated,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (key, mut text, mut node) in world
        .query::<(&Caption, &mut Text, &mut Node)>()
        .iter_mut(world)
    {
        let value = match key {
            Caption::Title => &view.title,
            Caption::Subject => &view.subject,
            Caption::Scope => &view.scope,
            Caption::Progress => &view.progress,
            Caption::Status => &view.status,
            Caption::Policy => &view.policy,
            Caption::Candidate => &view.candidate,
            Caption::Assignment => &view.assignment,
            Caption::Availability => &view.availability,
            Caption::Alert => &view.alert,
        };
        if text.as_str() != value {
            text.0.clone_from(value);
        }
        let display = if value.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (a, mut node, mut state, mut enabled, mut visibility) in world
        .query::<(
            &A,
            &mut Node,
            &mut ToolbarButtonState,
            &mut UiButtonEnabled,
            &mut Visibility,
        )>()
        .iter_mut(world)
    {
        if !a.in_roster() {
            continue;
        }
        let result = view
            .commands
            .iter()
            .find(|(action, _)| action == a)
            .map(|(_, r)| r);
        let show = result.is_some();
        state.enabled = result.is_some_and(Result::is_ok);
        state.disabled_reason = result.and_then(|r| r.as_ref().err()).cloned();
        enabled.0 = state.enabled;
        visibility.set_if_neq(if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    if reset {
        for (panel, mut scroll) in world
            .query::<(&HudPanel, &mut ScrollPosition)>()
            .iter_mut(world)
        {
            if *panel == HudPanel::Operations {
                scroll.0.y = 0.;
            }
        }
    }
}

pub(super) fn refresh(world: &mut World) {
    let Some(hud) = world.get_resource::<HudLayout>() else {
        return;
    };
    let plan_context = world.resource::<ToolbarState>().context() == ToolbarContext::OffensivePlan;
    let panel = hud.details() == HudDetails::Operations;
    let visible = hud.visible(HudPanel::Operations);
    let current = subject(world);
    let sim = world.resource::<SimulationResource>();
    let front = current.and_then(|id| sim.state().front_line_order_for_formation(id));
    let has_front = front.is_some();
    let task = front
        .and_then(|l| sim.state().objective_for_source(l.id()))
        .is_some_and(|o| o.phase != ech_sim::FrontLineObjectivePhase::Cleared);
    let has_reserve = world
        .resource::<Room>()
        .focus
        .is_some_and(|id| sim.state().reserve_formation(id).is_some());
    for (action, mut text) in world.query::<(&Label, &mut Text)>().iter_mut(world) {
        let label = match action.0 {
            A::FrontLine if has_front => "View front",
            A::ToggleReserveFormation if has_reserve => "Remove",
            A::AddObjective if task => "View task",
            _ => action.0.short(),
        };
        if text.as_str() != label {
            **text = label.to_owned();
        }
    }
    let Some(owner) = current else {
        if panel && visible {
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Selection);
        }
        return;
    };
    if !panel || !(visible || world.resource::<Room>().pending) {
        if world.resource::<Room>().stamp.is_some() {
            world.resource_mut::<Room>().stamp = None;
        }
        return;
    }
    let room = world.resource::<Room>();
    if (!plan_context && !room.reserves)
        || (!room.pending && room.roster.is_some_and(|r| r.0 != owner))
    {
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Selection);
        return;
    }
    let reset = room.pending || room.stamp.is_none();
    let data = world.resource_scope(|world, mut room: Mut<Room>| {
        room.pending = false;
        readout(&mut room, world, owner)
    });
    if let Some(view) = data {
        render(world, &view, reset);
    }
}
