//! Retained personnel/command dock. All mutations cross the faction-checked command queue.
use crate::{
    hud::{HudDetails, HudLayout, HudPanel},
    operational_ui::{FormationSelection, InspectorState},
    selection::MapSelection,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    ui_button::{UiButton as Button, UiInteraction as Interaction},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiInputCapture, UiPointerSurface},
};
use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
};
use ech_sim::{
    CountryId, FactionId, FormationId, FormationKind, GameCommand, PersonnelCategory, UnitId,
};
use std::collections::BTreeSet;

const PAGE_SIZE: usize = 4;
mod assignment;
mod country;
pub(crate) use country::country_summary;
mod handoff;
pub(crate) use handoff::{InspectorHandoff, inspector_handoff, review_inspector_handoff};
pub(crate) use handoff::{operation_brief, physical_formation, resume_frontline_source};
mod manager;
pub(crate) use manager::assignment_picker;
mod rapid;
#[cfg(debug_assertions)]
pub(crate) use rapid::overlap_targets;
pub(crate) use rapid::{CommandShortcut, TransferChoice, overlap_open};
mod reinforcement;
mod review;
pub(crate) use manager::{
    CommandCondition, assignment_pointer, dragging_formations, formation_summary, organisation_at,
    scroll_organisation, spawn_organisation_entry, wide_organisation,
};
pub(crate) use reinforcement::{assignment_hint, assignment_reason, propose_card_assignment};
#[cfg(any(debug_assertions, test))]
pub(crate) use reinforcement::{destination_row_entity, independent_row_entity};
pub(crate) use review::confirm_review;
pub(crate) use review::{open_organisation, review_command};
mod probe;
#[cfg(debug_assertions)]
pub(crate) mod strategic_probe;
use assignment::{AssignmentFilter, AssignmentRosterStamp};
mod tooltips;
pub(crate) use tooltips::PersonnelTarget;
#[path = "../../ech_sim/examples/support/personnel_fixture.rs"]
pub(crate) mod personnel_fixture;
#[cfg(test)]
mod scale_measurements;
#[cfg(test)]
mod tests;
/// One shared, replaceable portrait reference; no commander-specific artwork in v1.
pub(crate) const OFFICER_PORTRAIT_ASSET: &str = ech_sim::OFFICER_PORTRAIT_PLACEHOLDER;

pub(crate) struct PersonnelCommandUiPlugin;
pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use crate::hierarchy_input::HierarchyAction;
    use Action as A;
    use handoff::Duty;
    use manager::Control as C;
    use reinforcement::Choice;
    if let Some(choice) = target.get::<TransferChoice>() {
        return Some(tip(
            match choice {
                TransferChoice::Target(_) => {
                    "Choose the exact receiving command at this shared HQ. Inspect the transfer or temporary loan before confirming."
                }
                TransferChoice::Previous | TransferChoice::Next => {
                    "Browse another page of possible hosts at this location."
                }
                TransferChoice::Cancel => {
                    "Close the chooser and leave the current chain of command intact."
                }
            },
            match choice {
                TransferChoice::Previous | TransferChoice::Next => {
                    "No more hosts in this direction. Use the opposite page control."
                }
                _ => "Select a valid sending unit and a friendly HQ that can receive it.",
            },
        ));
    }
    let action = target.get::<Action>()?;
    Some(tip(
        match action {
            A::Manage(control) => match control {
                C::Open => {
                    "Review reporting lines, assignment changes and eligible command structures."
                }
                C::Expand | C::Compact => {
                    "Switch between the compact and expanded organisation panels."
                }
                C::All => "Mark eligible candidates for this command review across the list.",
                C::Clear => {
                    "Clear the selection and leave assignment mode. Current reporting lines stay in place."
                }
                C::Create(HierarchyAction::CreateCorps) => {
                    "Review forming a Corps from the marked lower commands. Confirm to submit the new hierarchy."
                }
                C::Create(HierarchyAction::FormArmy) => {
                    "Review forming an Army. Selected Corps stay together and lower commands can receive a new Corps."
                }
                C::Create(HierarchyAction::FormArmyGroup) => {
                    "Review grouping the selected Armies under a new Army Group. Confirm to submit the change."
                }
                C::Choose(Choice::Corps(_)) => {
                    "Review transferring the marked commands to this Corps under the receiving Army."
                }
                C::Choose(Choice::Create) => {
                    "Review creating a new Corps under the receiving Army for the marked commands."
                }
                C::Choose(Choice::Previous | Choice::Next) => {
                    "Browse the other Corps reporting to this Army."
                }
                C::Duty(duty) => match duty {
                    Duty::Detach => {
                        "Review making the selection independent of its operational parent. U also requests independence."
                    }
                    Duty::Organic => {
                        "Review returning the selection to its original reporting command."
                    }
                    Duty::Join => {
                        "Review joining the current superior's operation and taking a share of its frontline."
                    }
                    Duty::Withdraw => {
                        "Review withdrawal from the operation or ending a line you own. V also opens this review."
                    }
                    Duty::Designate => {
                        "Request reserve duty for this formation under its current operational parent."
                    }
                    Duty::ReleaseReserve => {
                        "Request release of this formation from its current reserve duty."
                    }
                    Duty::Commit => {
                        "Request commitment of the selected reserve to its superior's operation."
                    }
                    Duty::ReleaseLoan => {
                        "Review ending this Battalion's temporary attachment and returning it to its original command."
                    }
                    Duty::CancelPending => {
                        "Queue cancellation of the pending handoff. Current duties continue."
                    }
                    Duty::ResumeFrontage => {
                        "Review returning this formation to its retained frontline assignment."
                    }
                    Duty::RetainCommand => {
                        "Review keeping this command and its HQ after its last subordinate transfers away."
                    }
                    Duty::AllowDisband => {
                        "Review allowing automatic disbandment after a transfer leaves this command empty and eligible."
                    }
                    Duty::DisbandEmpty => {
                        "Review removing this empty command and its physical HQ. The simulation rechecks outstanding duties before disbanding."
                    }
                    Duty::ReviewMarch => {
                        "Inspect the formation march blocking the handoff. Choose Cancel move in Relocate to stop that march."
                    }
                },
                C::Assign => {
                    "Choose a compatible parent for the marked commands. Right-click a commander portrait to review assignment."
                }
                C::CancelAssign => {
                    "Leave destination selection without changing who reports to whom."
                }
                C::Pick(manager::Source::Detach) => {
                    "Drop the marked commands here to review making them independent."
                }
                C::Pick(_) => {
                    "Select a command for review. Ctrl-click toggles it and Shift-click selects a range."
                }
                C::Branch(_) => "Expand or collapse the reporting branch. Selections stay marked.",
                C::Earlier | C::Later => "Browse additional reporting entries.",
                C::Inspect => {
                    "Inspect the highlighted command's current strength, parent and duties."
                }
                C::Locate => "Locate the selected command's HQ on the map.",
                C::Confirm => "Apply the reviewed hierarchy and duty changes after revalidation.",
                C::Cancel => "Discard the proposal. Existing reporting lines continue.",
                C::NextChange | C::PreviousChange => {
                    "Read the next or previous change in the proposal."
                }
            },
            A::SupplyFactory(true) => {
                "Queue one additional factory for supply production. This uses one unassigned factory."
            }
            A::SupplyFactory(false) => {
                "Queue the release of one supply factory. This reduces assigned production capacity."
            }
            A::Auto => {
                "Toggle automatic conversion for your country. It uses raw manpower only for eligible, rate-limited replacement demand."
            }
            A::Replacements => {
                "Toggle personnel replacements for the selected unit. Deliveries can restore staffing. Equipment, supply and organisation are unaffected."
            }
            A::Convert(PersonnelCategory::Regular) => {
                "Queue conversion of the chosen amount of raw manpower into regular personnel, one for one."
            }
            A::Convert(PersonnelCategory::Nco) => {
                "Queue conversion of the chosen amount of raw manpower into NCOs, one for one. Regulars cannot fill NCO slots."
            }
            A::Convert(PersonnelCategory::Officer) => {
                "Queue conversion of the chosen amount of raw manpower into officers, one for one. NCOs cannot fill officer slots."
            }
            A::Quantity(_) => {
                "Choose the amount for the next conversion. Clicking a personnel category queues the order."
            }
            A::Search => {
                "Type a name or identifier to filter the command list. Backspace edits the text. Enter or Esc ends text entry."
            }
            A::Previous
            | A::Next
            | A::ParentPrevious
            | A::ParentNext
            | A::ChildrenPrevious
            | A::ChildrenNext => "Page through the current command list.",
            A::Echelon | A::Status => {
                "Cycle the list filter. Marked commands keep their assignments."
            }
            A::UseMarked => {
                "Use the currently marked commands as sources for an assignment review."
            }
            A::Inspect(_) | A::Child(_) => {
                "Inspect this command and its effective reporting relationships."
            }
            A::Locate(_) => "Centre the map on the indicated command's HQ.",
            A::Choose(_) => {
                "Choose this command for reassignment. Then select a superior to review the transfer."
            }
            A::Parent(_) => {
                "Choose this receiving command and review the proposed transfer before confirming."
            }
            A::Keep => {
                "Queue an order to keep this formation independent. It will remain outside a superior command."
            }
            A::CancelParent | A::Back | A::BackInspector => {
                "Go back without approving a new assignment."
            }
            A::Superior => "Inspect the current operational superior.",
            A::Organisation | A::OpenCommand => {
                "Open the current command's organisation and duty details."
            }
            A::Switch(_) => {
                "Switch the controlled side in the manual sandbox. Existing orders continue."
            }
            A::TakeOver(_) => {
                "Take control of this country while paused. Its national opponent will stop issuing new orders."
            }
        },
        match action {
            A::TakeOver(_) => "Pause the game before taking over the computer-controlled country.",
            A::Switch(_) => {
                "Use a manual sandbox or take over the opposing country while paused before switching sides."
            }
            A::Manage(C::Confirm) => {
                "Prepare a proposal and review the listed conflicts and duty handoffs before confirming."
            }
            A::Manage(C::Create(HierarchyAction::CreateCorps)) => {
                "Mark at least two eligible lower commands on your side. Check the review for duty conflicts."
            }
            A::Manage(C::Create(HierarchyAction::FormArmy)) => {
                "Mark eligible Corps or lower commands with manoeuvre Battalions. Check for current duty conflicts."
            }
            A::Manage(C::Create(HierarchyAction::FormArmyGroup)) => {
                "Mark eligible Armies from the same country. Remove lower echelons from this selection."
            }
            A::Manage(C::Inspect | C::Locate | C::Clear | C::Assign) => {
                "Mark a friendly formation in the roster first."
            }
            A::Manage(C::Branch(_)) => {
                "This entry has no further reporting commands. Choose an expandable branch."
            }
            A::Manage(
                C::Choose(Choice::Previous | Choice::Next)
                | C::Earlier
                | C::Later
                | C::PreviousChange
                | C::NextChange,
            ) => "No further entries in this direction. Try the other page control.",
            A::Manage(C::Choose(_)) => {
                "Check the listed assignment conflict or choose another eligible Corps under this Army."
            }
            A::Auto | A::Convert(_) | A::Quantity(_) => {
                "Choose a controlled country in a scenario with personnel reserves."
            }
            A::Replacements => {
                "Select a unit belonging to your controlled country with a personnel record."
            }
            A::SupplyFactory(true) => {
                "No unassigned factory is available. Release capacity before adding another."
            }
            A::SupplyFactory(false) => "No factory is currently assigned to supply production.",
            A::Keep => "Choose an eligible independent command in the assignment list first.",
            A::Superior => {
                "This command has no available operational superior. Inspect the reporting chain in the OOB."
            }
            A::OpenCommand => "Select a formation to open its command details.",
            A::Previous
            | A::Next
            | A::ParentPrevious
            | A::ParentNext
            | A::ChildrenPrevious
            | A::ChildrenNext => "No entries in this direction. Try the other page control.",
            _ => {
                "Mark friendly commands with compatible echelons. Check reporting conflicts in Organise."
            }
        },
    ))
}

#[test]
fn personnel_control_help_distinguishes_queued_orders_and_disabled_actions() {
    let mut world = World::new();
    for (action, consequence, remedy) in [
        (Action::Keep, "independent", "independent command"),
        (Action::SupplyFactory(true), "Queue one", "unassigned"),
        (
            Action::SupplyFactory(false),
            "release",
            "currently assigned",
        ),
        (Action::Auto, "automatic conversion", "personnel reserves"),
        (Action::Replacements, "selected unit", "personnel record"),
        (
            Action::Convert(PersonnelCategory::Nco),
            "NCOs",
            "personnel reserves",
        ),
        (
            Action::Manage(manager::Control::Duty(handoff::Duty::Withdraw)),
            "withdrawal",
            "friendly",
        ),
    ] {
        let id = world.spawn((action, UiButtonEnabled(false))).id();
        let Some(crate::context_help::Help::Text {
            effect,
            remedy: detail,
        }) = control_help(&world.entity(id))
        else {
            panic!("no shared help for {action:?}")
        };
        assert!(
            effect.contains(consequence) && detail.contains(remedy),
            "{action:?}: {effect} / {detail}"
        );
    }
}

impl Plugin for PersonnelCommandUiPlugin {
    fn build(&self, app: &mut App) {
        probe::install(app);
        app.init_session_resource::<PersonnelUi>()
            .init_session_resource::<rapid::Pending>()
            .init_session_resource::<rapid::OverlapChooser>()
            .add_session_systems(
                PostUpdate,
                (rapid::route, rapid::render_overlap)
                    .chain()
                    .after(crate::selection::SelectionResolved)
                    .before(update)
                    .before(bevy::ui::UiSystems::Layout)
                    .in_set(crate::clock::GameplayCommandCollection::Map),
            )
            .add_session_systems(Update, (rapid::overlap_input, rapid::scroll_overlap))
            .add_systems(
                PreUpdate,
                capture_search_keyboard
                    .run_if(crate::designer::browser_available)
                    .run_if(crate::industry::inactive)
                    .after(crate::oob_panel::OobBrowserInput)
                    .before(crate::ui_theme::route_ui_input),
            )
            .add_systems(
                PreUpdate,
                escape_panel
                    .after(crate::hud::handle_actions)
                    .before(crate::session::interact),
            )
            .add_session_systems(Startup, (setup, tooltips::setup))
            .add_systems(
                PostUpdate,
                tooltips::update
                    .before(crate::hud::HudApplied)
                    .before(bevy::ui::UiSystems::Layout),
            )
            .add_session_systems(
                Update,
                (interact, manager::finish_gesture, type_input)
                    .chain()
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::hud::HudApplied),
            )
            .add_session_systems(Update, assignment::scroll_with_keyboard)
            .add_session_systems(
                PostUpdate,
                (assignment::style_buttons, manager::hint)
                    .after(update)
                    .before(bevy::ui::UiSystems::Layout),
            )
            .add_session_systems(
                PostUpdate,
                update
                    .after(crate::selection::SelectionResolved)
                    .before(crate::hud::HudApplied)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Manage(manager::Control),
    SupplyFactory(bool),
    Convert(PersonnelCategory),
    Quantity(u64),
    Auto,
    Replacements,
    Search,
    Previous,
    Next,
    Echelon,
    Status,
    UseMarked,
    Inspect(usize),
    Locate(usize),
    Choose(usize),
    ParentPrevious,
    ParentNext,
    Parent(usize),
    Keep,
    CancelParent,
    Back,
    Superior,
    Organisation,
    Child(usize),
    ChildrenPrevious,
    ChildrenNext,
    Switch(FactionId),
    TakeOver(FactionId),
    OpenCommand,
    BackInspector,
}

#[cfg(debug_assertions)]
pub(crate) fn opponent_takeover_button(world: &mut World, faction: FactionId) -> Option<Entity> {
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| (*action == Action::TakeOver(faction)).then_some(entity))
}

impl Action {
    fn available_without_country(self, sandbox: bool) -> bool {
        matches!(self, Self::Back | Self::BackInspector)
            || (sandbox && matches!(self, Self::Switch(_)))
    }
}
#[derive(Component)]
struct Label(LabelKind);
#[derive(Clone, Copy)]
enum LabelKind {
    Manage(manager::Caption),
    Ledger(country::Field),
    Sandbox,
    Feedback,
    Quantity,
    Auto,
    Replacement,
    Search,
    Page,
    Echelon,
    Status,
    Row(usize, assignment::Field),
    ParentPage,
    Parent(usize),
    Command,
    Link,
    Child(usize),
    Actor,
}
#[derive(Component)]
struct InspectorLinks;
#[derive(Component)]
struct CommandEntry;
#[derive(Component)]
struct Row(usize);
#[derive(Component)]
struct ParentRow(usize);
/// Open the existing superior chooser for the canonical current selection.
pub(crate) fn open_assignment_choices(world: &mut World) {
    open_organisation(world, None);
    manager::handle(world, manager::Control::Assign);
}

pub(crate) fn open_independent(world: &mut World) {
    if let Some(mut ui) = world.get_resource_mut::<PersonnelUi>() {
        ui.manager = default();
        ui.searching = false;
        ui.chosen = None;
        ui.filter = default();
        ui.page = 0;
        ui.search.clear();
        ui.feedback.clear();
        ui.displayed = None;
        manager::scroll_top(world);
    }
}

type PersonnelPanelStamp = (
    FactionId,
    Option<(FactionId, bool)>,
    [u64; 14],
    Option<UnitId>,
    Option<FormationId>,
    [bool; 5],
    (i64, u8, u8),
);

#[derive(Resource, Default, Debug, Eq, PartialEq)]
pub(crate) struct PersonnelUi {
    manager: manager::Manager,
    gesture_notice: Option<u64>,
    no_country: bool,
    quantity: u64,
    search: String,
    searching: bool,
    page: usize,
    parent_page: usize,
    children_page: usize,
    chosen: Option<FormationId>,
    candidates: Vec<(FormationId, bool)>,
    filter: AssignmentFilter,
    echelons: Vec<FormationKind>,
    marked: BTreeSet<FormationId>,
    parents: Vec<FormationId>,
    children: Vec<FormationId>,
    superior: Option<FormationId>,
    inspected: Option<FormationId>,
    stamp: Option<AssignmentRosterStamp>,
    inspector_stamp: Option<(Option<FormationId>, u64, u64, u64)>,
    outcome: u64,
    feedback: String,
    ready: usize,
    blocked: usize,
    render_builds: u64,
    displayed: Option<PersonnelPanelStamp>,
}

pub(crate) fn review_visible(world: &World) -> bool {
    world.get_resource::<PersonnelUi>().is_some_and(|ui| {
        (ui.manager.chooser.is_some() || ui.manager.review.is_some())
            && world.resource::<HudLayout>().visible(HudPanel::Assignment)
    })
}

/// Resolve the live review control without coupling guide steps to its text.
pub(crate) fn assignment_confirmation(world: &mut World) -> Option<Entity> {
    assignment_picker(world, None)
}

pub(crate) fn reset_controlled_faction(world: &mut World) {
    if let Some(mut ui) = world.get_resource_mut::<PersonnelUi>() {
        *ui = PersonnelUi::default();
    }
    country::render(world, &country::Ledger::default());
    // Hidden retained panels must not keep the previous command side's details.
    // The ordinary revision-driven update fills the current side's visible text.
    for mut text in world
        .query_filtered::<&mut Text, Or<(With<Label>, With<PersonnelTarget>)>>()
        .iter_mut(world)
    {
        text.0.clear();
    }
    for (mut text, mut visibility) in world
        .query_filtered::<(&mut Text, &mut Visibility), With<tooltips::Tooltip>>()
        .iter_mut(world)
    {
        text.0.clear();
        *visibility = Visibility::Hidden;
    }
}

fn text(parent: &mut ChildSpawnerCommands, label: &str, theme: &OperationalUiTheme) {
    parent.spawn((
        Text::new(label),
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
        TextColor(theme.secondary),
        Node {
            width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn label(parent: &mut ChildSpawnerCommands, kind: LabelKind, theme: &OperationalUiTheme) {
    let (size, weight, tint) = match kind {
        LabelKind::Actor
        | LabelKind::Ledger(country::Field::Raw)
        | LabelKind::Manage(
            manager::Caption::ReviewTitle
            | manager::Caption::Chooser(reinforcement::Content::Title),
        ) => (theme.heading_size, 600, theme.text),
        LabelKind::Ledger(country::Field::Staffing(_))
        | LabelKind::Quantity
        | LabelKind::Manage(manager::Caption::Staffing | manager::Caption::Drop) => {
            (theme.body_size, 600, theme.accent)
        }
        LabelKind::Feedback | LabelKind::Manage(manager::Caption::Reason) => {
            (13., 520, theme.warning)
        }
        LabelKind::Sandbox
        | LabelKind::Page
        | LabelKind::Manage(manager::Caption::Position | manager::Caption::Selection) => {
            (theme.caption_size, 400, theme.secondary)
        }
        LabelKind::Row(_, assignment::Field::Name) => (theme.body_size, 620, theme.text),
        LabelKind::Row(_, assignment::Field::Leader) => (13., 440, theme.secondary),
        LabelKind::Row(_, assignment::Field::Availability) => (13., 540, theme.accent),
        LabelKind::Row(_, assignment::Field::Forces)
        | LabelKind::Manage(manager::Caption::Entry(_) | manager::Caption::Chooser(_)) => {
            (13., 480, theme.text)
        }
        _ => (theme.body_size, 420, theme.text),
    };
    parent.spawn((
        Label(kind),
        Text::default(),
        crate::ui_theme::widgets::label(size, weight),
        TextColor(tint),
        Node {
            width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn button(
    parent: &mut ChildSpawnerCommands,
    action: Action,
    title: &str,
    theme: &OperationalUiTheme,
) {
    parent
        .spawn((
            Button,
            action,
            UiButtonEnabled(true),
            Node {
                min_height: px(28.),
                padding: UiRect::axes(px(8.), px(4.)),
                flex_shrink: 0.,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_children(|row| {
            let primary = matches!(
                action,
                Action::Manage(manager::Control::Confirm | manager::Control::Create(_))
            );
            let mut caption = row.spawn((
                Text::new(title),
                crate::ui_theme::widgets::label(13., if primary { 620 } else { 460 }),
                TextColor(if primary { theme.accent } else { theme.text }),
            ));
            match action {
                Action::Echelon => {
                    caption.insert(Label(LabelKind::Echelon));
                }
                Action::Status => {
                    caption.insert(Label(LabelKind::Status));
                }
                _ => {}
            }
        });
}
fn controls(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    actions: &[(Action, &str)],
) {
    parent
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(4.),
            row_gap: px(4.),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|row| {
            for (action, title) in actions {
                button(row, *action, title, theme);
            }
        });
}
fn setup(
    mut commands: Commands,
    theme: Res<OperationalUiTheme>,
    browser_font: Option<Res<crate::oob_panel::BrowserFont>>,
) {
    commands
        .spawn((
            Name::new("Personnel command details"),
            HudPanel::Command,
            UiPointerSurface,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            Visibility::Hidden,
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
        ))
        .with_children(|body| spawn_inspector_links(body, &theme));
    commands
        .spawn((
            Name::new("Country resources"),
            HudPanel::Personnel,
            UiPointerSurface,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10.)),
                row_gap: px(7.),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            Visibility::Hidden,
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
        ))
        .with_children(|body| country::setup(body, &theme));
    assignment::setup(&mut commands, &theme, browser_font.map(|f| f.0.clone()));
    manager::spawn_hint(&mut commands, &theme);
}

pub(crate) fn spawn_command_entry(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    parent
        .spawn((
            CommandEntry,
            Button,
            Action::OpenCommand,
            UiButtonEnabled(false),
            Node {
                width: percent(100.),
                min_height: px(28.),
                padding: UiRect::all(px(5.)),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_child((
            Text::new("View commanders & reporting lines"),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(theme.text),
        ));
}

/// Named command links occupy the ordinary command dock's detail body.
fn spawn_inspector_links(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    parent
        .spawn((
            InspectorLinks,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: px(5.),
                width: percent(100.),
                flex_shrink: 0.,
                padding: UiRect::all(px(7.)),
                ..default()
            },
            BackgroundColor(theme.row_alternate),
        ))
        .with_children(|body| {
            crate::ui_theme::widgets::heading(body, "Command links", theme);
            controls(
                body,
                theme,
                &[(Action::BackInspector, "Back to inspection")],
            );
            body.spawn(Node {
                flex_shrink: 0.,
                column_gap: px(theme.spacing),
                ..default()
            })
            .with_children(|p| {
                let emblem = crate::ui_theme::widgets::portrait(p, theme.portrait_size);
                p.commands()
                    .entity(emblem)
                    .insert(Name::new(OFFICER_PORTRAIT_ASSET));
                p.spawn(Node {
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    ..default()
                })
                .with_children(|p| label(p, LabelKind::Command, theme));
            });
            label(body, LabelKind::Link, theme);
            controls(
                body,
                theme,
                &[
                    (Action::Superior, "Reports to"),
                    (Action::Organisation, "Organisation"),
                ],
            );
            for slot in 0..PAGE_SIZE {
                body.spawn((
                    Button,
                    Action::Child(slot),
                    UiButtonEnabled(false),
                    Node {
                        min_height: px(25.),
                        width: percent(100.),
                        padding: UiRect::all(px(4.)),
                        flex_shrink: 0.,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_children(|row| label(row, LabelKind::Child(slot), theme));
            }
            controls(
                body,
                theme,
                &[
                    (Action::ChildrenPrevious, "Commands: previous"),
                    (Action::ChildrenNext, "Commands: next"),
                ],
            );
        });
}

fn selected_formation(world: &World) -> Option<FormationId> {
    let focus = world.get_resource::<InspectorState>()?.focus();
    let formation = if focus == crate::operational_ui::InspectorFocus::Formation {
        world.get_resource::<FormationSelection>()?.selected()
    } else if focus == crate::operational_ui::InspectorFocus::Unit {
        let id = world.get_resource::<MapSelection>()?.selected_unit()?;
        let state = world.get_resource::<SimulationResource>()?.state();
        state
            .oob()
            .hq_formation_for_unit(id)
            .or_else(|| state.oob().battalion_formation_for_unit(id))
            .map(ech_sim::FormationRecord::id)
    } else {
        None
    };
    let state = world.get_resource::<SimulationResource>()?.state();
    let policy = world
        .get_resource::<crate::combat::CombatVisibilityPolicy>()
        .copied()
        .unwrap_or_default();
    formation.filter(|id| {
        state
            .oob()
            .formation(*id)
            .is_some_and(|formation| policy.permits(formation.faction()))
    })
}
pub(crate) fn inspect(world: &mut World, id: FormationId) {
    world.resource_mut::<FormationSelection>().select(id);
    let mut selection = world.resource_mut::<MapSelection>();
    selection.clear_units();
    selection.set_selected(None);
    world.resource_mut::<InspectorState>().focus_formation();
    if let Some(mut toolbar) = world.get_resource_mut::<crate::toolbar::ToolbarState>() {
        toolbar.activate(crate::toolbar::ToolbarContext::FormationSelection);
    }
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Selection);
}
fn capture_search_keyboard(
    ui: Res<PersonnelUi>,
    hud: Res<HudLayout>,
    mut capture: ResMut<UiInputCapture>,
) {
    if ui.searching && hud.visible(HudPanel::Assignment) {
        capture.set_browser_keyboard(true);
    }
}

fn escape_panel(world: &mut World) {
    if crate::designer::is_open(world) || crate::industry::is_open(world) {
        return;
    }
    if world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Escape)
        && rapid::overlap_open(world)
    {
        rapid::cancel_overlap(world);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(KeyCode::Escape);
        return;
    }
    if !world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Escape)
        || crate::hierarchy_input::gesture::modal(world)
    {
        return;
    }
    if world
        .get_resource::<PersonnelUi>()
        .is_some_and(|ui| ui.manager.press.is_some())
    {
        // Keep Escape held for the pointer owner to cancel, but prevent a
        // simultaneous session menu activation or dismissal of the review.
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(KeyCode::Escape);
        return;
    }
    let visible = world.get_resource::<HudLayout>().is_some_and(|hud| {
        hud.visible(HudPanel::Personnel)
            || hud.visible(HudPanel::Assignment)
            || hud.visible(HudPanel::Command)
    });
    if !visible {
        return;
    }
    let searching = world.resource::<PersonnelUi>().searching;
    if searching {
        world.resource_mut::<PersonnelUi>().searching = false;
        world
            .resource_mut::<UiInputCapture>()
            .set_browser_keyboard(false);
    } else if world.resource::<HudLayout>().visible(HudPanel::Assignment) && manager::cancel(world)
    {
        // Cancel just the innermost proposal.
    } else if world.resource::<HudLayout>().visible(HudPanel::Command) {
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Selection);
    } else {
        world.resource_mut::<HudLayout>().open_browser();
    }
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear_just_pressed(KeyCode::Escape);
}
fn queued(world: &mut World, command: GameCommand) {
    world.resource_mut::<CommandQueue>().push(command);
    world.resource_mut::<PersonnelUi>().feedback = "Order queued for validation.".into();
}

pub(crate) fn interact(world: &mut World) {
    if crate::hierarchy_input::gesture::modal(world)
        || dragging_formations(world.resource()).is_some()
    {
        return;
    }
    let actions = world
        .query_filtered::<(&Action, &Interaction, &UiButtonEnabled), Changed<Interaction>>()
        .iter(world)
        .filter_map(|(action, interaction, enabled)| {
            (*interaction == Interaction::Pressed && enabled.0).then_some(*action)
        })
        .collect::<Vec<_>>();
    for action in actions {
        if world
            .resource::<SimulationResource>()
            .strategic_country()
            .is_none()
            && !action.available_without_country(crate::session::sandbox_control_allowed(world))
        {
            continue;
        }
        world.resource_mut::<PersonnelUi>().displayed = None;
        let actor = world
            .resource::<SimulationResource>()
            .player_faction()
            .unwrap_or(FactionId::SideA);
        match action {
            Action::Manage(control) => manager::handle(world, control),
            Action::SupplyFactory(add) => {
                let session = world.resource::<SimulationResource>();
                if let Some(report) = session
                    .strategic_country()
                    .and_then(|id| session.state().production_report(id))
                {
                    let assigned = if add {
                        report.assigned.saturating_add(1)
                    } else {
                        report.assigned.saturating_sub(1)
                    };
                    world
                        .resource_mut::<CommandQueue>()
                        .push(GameCommand::SetSupplyFactories {
                            issuing_faction: actor,
                            assigned,
                        });
                }
            }
            Action::Convert(category) => {
                let quantity = world.resource::<PersonnelUi>().quantity.max(1);
                queued(
                    world,
                    GameCommand::ConvertPersonnel {
                        issuing_faction: actor,
                        category,
                        quantity,
                    },
                );
            }
            Action::Quantity(quantity) => world.resource_mut::<PersonnelUi>().quantity = quantity,
            Action::Auto => {
                let simulation = world.resource::<SimulationResource>();
                let enabled = !simulation
                    .state()
                    .country_automatic_conversion(simulation.controlled_country());
                queued(
                    world,
                    GameCommand::SetAutomaticPersonnelConversion {
                        issuing_faction: actor,
                        enabled,
                    },
                );
            }
            Action::Replacements => {
                if let Some(id) = world.resource::<MapSelection>().selected_unit() {
                    let enabled = !world
                        .resource::<SimulationResource>()
                        .state()
                        .unit_personnel_status(id)
                        .is_some_and(|status| status.replacements_enabled);
                    queued(
                        world,
                        GameCommand::SetUnitReplacementsEnabled {
                            issuing_faction: actor,
                            unit_id: id,
                            enabled,
                        },
                    );
                }
            }
            Action::Search => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.searching = !ui.searching;
                ui.page = 0;
            }
            Action::Status | Action::Echelon => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                if matches!(action, Action::Status) {
                    ui.filter.next_status();
                } else {
                    let next = ui.filter.next_echelon(&ui.echelons);
                    ui.filter.echelon = next;
                }
                ui.page = 0;
                ui.chosen = None;
            }
            Action::UseMarked => assignment::use_marked(world),
            Action::Previous => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.page = ui.page.saturating_sub(1);
            }
            Action::Next => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.page = (ui.page + 1).min(ui.candidates.len().saturating_sub(1) / PAGE_SIZE);
            }
            Action::Inspect(slot) => {
                let id = assignment::candidate(world.resource::<PersonnelUi>(), slot);
                if let Some(id) = id {
                    assignment::select_command(world, id);
                }
            }
            Action::Locate(slot) => {
                let id = assignment::candidate(world.resource::<PersonnelUi>(), slot);
                if let Some(id) = id {
                    assignment::locate(world, id);
                }
            }
            Action::Choose(slot) => {
                let id = assignment::candidate(world.resource::<PersonnelUi>(), slot);
                if id.is_some_and(|id| !world.resource::<PersonnelUi>().marked.contains(&id)) {
                    manager::click_row(world, manager::Source::Independent(slot), false, false);
                }
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.chosen = id;
                ui.parent_page = 0;
            }
            Action::CancelParent => world.resource_mut::<PersonnelUi>().chosen = None,
            Action::ParentPrevious => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.parent_page = ui.parent_page.saturating_sub(1);
            }
            Action::ParentNext => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.parent_page =
                    (ui.parent_page + 1).min(ui.parents.len().saturating_sub(1) / PAGE_SIZE);
            }
            Action::Parent(slot) => {
                let ui = world.resource::<PersonnelUi>();
                if let Some((formation, parent)) = ui
                    .chosen
                    .zip(ui.parents.get(ui.parent_page * PAGE_SIZE + slot).copied())
                {
                    let ids = manager::selected_ids(ui, formation);
                    manager::transfer(world, &ids, Some(parent));
                }
            }
            Action::Keep => {
                if let Some(formation) = world.resource::<PersonnelUi>().chosen {
                    queued(
                        world,
                        GameCommand::KeepFormationIndependent {
                            issuing_faction: actor,
                            formation,
                            keep: true,
                        },
                    );
                }
            }
            Action::Back => {
                world.resource_mut::<PersonnelUi>().searching = false;
                world.resource_mut::<HudLayout>().open_browser();
            }
            Action::Superior => {
                let id = world.resource::<PersonnelUi>().superior;
                if let Some(id) = id {
                    inspect(world, id);
                }
            }
            Action::Organisation => {
                if let Some(id) = selected_formation(world) {
                    inspect(world, id);
                }
            }
            Action::Child(slot) => {
                let ui = world.resource::<PersonnelUi>();
                let id = ui
                    .children
                    .get(ui.children_page * PAGE_SIZE + slot)
                    .copied();
                if let Some(id) = id {
                    inspect(world, id);
                }
            }
            Action::ChildrenPrevious => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.children_page = ui.children_page.saturating_sub(1);
            }
            Action::ChildrenNext => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.children_page =
                    (ui.children_page + 1).min(ui.children.len().saturating_sub(1) / PAGE_SIZE);
            }
            Action::Switch(faction) => {
                if crate::session::sandbox_control_allowed(world) {
                    crate::session::switch_controlled_faction(world, faction);
                }
            }
            Action::TakeOver(faction) => {
                if !world.resource::<HudLayout>().visible(HudPanel::Personnel) {
                    continue;
                }
                let result = crate::session::take_over_opponent(world, faction);
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.feedback = match result {
                    Ok(()) => {
                        format!("You control Country {faction}. Both countries are now manual.")
                    }
                    Err(reason) => reason,
                };
                // No other press from the previous actor can follow a transfer.
                return;
            }
            Action::OpenCommand => world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Command),
            Action::BackInspector => world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Selection),
        }
    }
}

fn type_input(
    mut input: MessageReader<KeyboardInput>,
    mut ui: ResMut<PersonnelUi>,
    hud: Res<HudLayout>,
    mut capture: ResMut<UiInputCapture>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut previously_active: Local<bool>,
) {
    let active = hud.visible(HudPanel::Assignment) && ui.searching;
    if active {
        for event in input
            .read()
            .filter(|event| event.state == ButtonState::Pressed)
        {
            ui.displayed = None;
            ui.manager.page = 0;
            if event.key_code == KeyCode::Backspace {
                ui.search.pop();
                ui.page = 0;
            } else if event.key_code == KeyCode::Escape || event.key_code == KeyCode::Enter {
                ui.searching = false;
                keys.clear_just_pressed(KeyCode::Escape);
            } else if let Some(value) = &event.text {
                for c in value.chars().filter(|c| !c.is_control()) {
                    if ui.search.chars().count() < 48 {
                        ui.search.push(c);
                    }
                }
                ui.page = 0;
            }
        }
        capture.set_browser_keyboard(ui.searching);
    } else {
        input.clear();
        if ui.searching {
            ui.searching = false;
        }
        if *previously_active {
            capture.set_browser_keyboard(false);
        }
    }
    *previously_active = active;
}

pub(crate) fn personnel_text(state: &ech_sim::GameState, id: UnitId) -> String {
    let Some(s) = state.unit_personnel_status(id) else {
        return "Personnel accounting unavailable for this legacy session.".into();
    };
    let shortage = s.actual.deficit(s.authorised);
    let mut text = format!(
        "Actual / Authorised\nRegular {}/{}\nNCO {}/{}\nOfficer {}/{}\nShortages: regular {} | NCO {} | officer {}\nLosses: regular {} | NCO {} | officer {}\nReplacements: {} | {}\nDelivery cap {:.2}% of establishment / game hour\nFighting personnel {:.0}% | leadership {:.0}%\nAttack / defence staffing factor {:.0}%\nPersonnel delivery does not restore equipment, supply or organisation.",
        s.actual.regular,
        s.authorised.regular,
        s.actual.ncos,
        s.authorised.ncos,
        s.actual.officers,
        s.authorised.officers,
        shortage.regular,
        shortage.ncos,
        shortage.officers,
        s.losses.regular,
        s.losses.ncos,
        s.losses.officers,
        if s.replacements_enabled {
            "enabled"
        } else {
            "disabled"
        },
        replacement_status_text(state, id, s.reason),
        f64::from(s.hourly_rate_basis_points) / 100.,
        f64::from(s.regular_factor_basis_points) / 100.,
        f64::from(s.leadership_factor_basis_points) / 100.,
        f64::from(s.combat_factor_basis_points) / 100.
    );
    text.push('\n');
    text.push_str(&staffing_explanation(state));
    text
}

fn replacement_status_text(
    state: &ech_sim::GameState,
    id: UnitId,
    reason: ech_sim::ReplacementReason,
) -> String {
    use ech_sim::ReplacementReason;
    match reason {
        ReplacementReason::IntervalPending => {
            "Eligible; awaiting the next rate-limited delivery interval".into()
        }
        ReplacementReason::RegularReserveExhausted
        | ReplacementReason::NcoReserveExhausted
        | ReplacementReason::OfficerReserveExhausted => {
            format!("{}; other categories may still arrive", reason.label())
        }
        ReplacementReason::Isolated | ReplacementReason::ConnectionPending => {
            let connection = state
                .unit_supply_status(id)
                .map_or("requires friendly controlled territory", |status| {
                    status.reason.label()
                });
            format!("{}: {connection}", reason.label())
        }
        _ => reason.label().into(),
    }
}
fn staffing_explanation(state: &ech_sim::GameState) -> String {
    let floor = state
        .personnel_state()
        .config()
        .map_or(0, |config| config.leadership_floor_basis_points);
    format!(
        "Leadership uses the lesser NCO/officer staffing ratio, scaled from a {:.0}% floor to full staffing. It affects attack, defence and organisation recovery. Regular staffing multiplies it once. Rank and identity grant no bonus.",
        f64::from(floor) / 100.
    )
}
fn command_feedback(state: &ech_sim::GameState, result: &ech_sim::CommandResult) -> String {
    let name = |id| {
        state
            .oob()
            .formation(id)
            .map_or("Unavailable", |f| f.technical_label())
    };
    match result {
        ech_sim::CommandResult::Handoff(result) => handoff::feedback(result),
        ech_sim::CommandResult::CommandRetentionSet { formation, retain } => {
            let status = if *retain {
                "Retained when empty"
            } else {
                "Automatic disband allowed"
            };
            format!("{} · {status}", name(*formation))
        }
        ech_sim::CommandResult::EmptyCommandDisbanded { formation } => {
            format!("Disbanded · {}", name(*formation))
        }
        ech_sim::CommandResult::CommandLifecycleRejected(reason) => {
            format!("Command unchanged · {reason}")
        }
        ech_sim::CommandResult::BattleGroup(result) => match result {
            ech_sim::BattleGroupCommandResult::Rejected(reason) => {
                format!("Battle group update rejected · {reason}")
            }
            _ => "Battle group updated.".into(),
        },
        ech_sim::CommandResult::ReserveFormation(result) => match result {
            ech_sim::ReserveFormationResult::Updated(id) => {
                format!("Reserve updated · {}", name(*id))
            }
            ech_sim::ReserveFormationResult::Removed(id) => {
                format!("Reserve released · {}", name(*id))
            }
            ech_sim::ReserveFormationResult::Rejected(_) => {
                "Reserve order rejected. Review the command's current responsibilities.".into()
            }
        },
        ech_sim::CommandResult::Personnel(ech_sim::PersonnelCommandResult::Converted {
            category,
            quantity,
        }) => format!(
            "Converted {quantity} raw manpower to {} reserve.",
            match category {
                PersonnelCategory::Regular => "Regular",
                PersonnelCategory::Nco => "NCO",
                PersonnelCategory::Officer => "Officer",
            }
        ),
        ech_sim::CommandResult::Personnel(
            ech_sim::PersonnelCommandResult::AutomaticConversionSet { enabled },
        ) => format!(
            "Automatic conversion {}.",
            if *enabled { "enabled" } else { "disabled" }
        ),
        ech_sim::CommandResult::Personnel(ech_sim::PersonnelCommandResult::ReplacementsSet {
            enabled,
            ..
        }) => format!(
            "Selected unit replacements {}.",
            if *enabled { "enabled" } else { "disabled" }
        ),
        ech_sim::CommandResult::CommandAssignment(
            ech_sim::CommandAssignmentResult::Transferred { formations, parent },
        ) => match parent {
            Some(id) => {
                let subject = if let [source] = formations.as_slice() {
                    name(*source)
                } else {
                    "Selected group"
                };
                let scope = if formations
                    .iter()
                    .any(|source| state.reinforcement_front(*source).is_some())
                {
                    " Outside current orders."
                } else if state.command_has_retained_orders(*id) {
                    " Command membership only. Existing orders are unchanged."
                } else {
                    ""
                };
                format!(
                    "{subject} now reports to {} · {} Bn.{scope}",
                    name(*id),
                    reinforcement::size(state, *id)
                )
            }
            None => format!("{} commands are now independent.", formations.len()),
        },
        ech_sim::CommandResult::CommandAssignment(ech_sim::CommandAssignmentResult::Assigned {
            formation,
            parent,
        }) => format!(
            "{} now reports operationally to {}.",
            name(*formation),
            name(*parent)
        ),
        ech_sim::CommandResult::CommandAssignment(
            ech_sim::CommandAssignmentResult::IndependenceRetained { .. },
        ) => "Kept independent by decision.".into(),
        _ => "Command admitted.".into(),
    }
}
fn commander_text(state: &ech_sim::GameState, id: FormationId) -> String {
    let officers = state.commanders_for_formation(id);
    if officers.is_empty() {
        return "Operational commander: vacant\nNamed occupants require actual local officer personnel.".into();
    }
    officers
        .iter()
        .map(|officer| {
            format!(
                "{}\n{} {}  ·  age {}\nPosted at {}  ·  {}",
                officer.billet.label(),
                officer.rank.label(),
                officer.name,
                officer.age(state.clock().calendar()),
                state
                    .unit(officer.container)
                    .map_or("Unavailable", |u| u.technical_label()),
                match officer.status {
                    ech_sim::OfficerStatus::Active => "Active",
                    ech_sim::OfficerStatus::Lost => "Lost",
                    ech_sim::OfficerStatus::Reserve => "In reserve",
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn update(world: &mut World) {
    let Some(simulation) = world.get_resource::<SimulationResource>() else {
        return;
    };
    let Some(owner) = simulation.strategic_country() else {
        if !world.resource::<PersonnelUi>().no_country {
            reset_controlled_faction(world);
            let sandbox = crate::session::sandbox_control_allowed(world);
            for (action, mut enabled) in world
                .query::<(&Action, &mut UiButtonEnabled)>()
                .iter_mut(world)
            {
                enabled.0 = action.available_without_country(sandbox);
            }
            for (label, mut text) in world.query::<(&Label, &mut Text)>().iter_mut(world) {
                if matches!(label.0, LabelKind::Actor) {
                    text.0 = "No controlled country".into();
                }
            }
            world.resource_mut::<PersonnelUi>().no_country = true;
        }
        return;
    };
    let actor = simulation.player_faction().unwrap_or(FactionId::SideA);
    let state = simulation.state();
    let revisions = (
        state.personnel_revision(),
        state.command_personnel_revision(),
        state.oob_structure_revision(),
        state.operational_membership_revision(),
    );
    let assignment_visible = world.resource::<HudLayout>().visible(HudPanel::Assignment);
    let personnel_visible = world.resource::<HudLayout>().visible(HudPanel::Personnel);
    let inspector_visible = world.resource::<HudLayout>().visible(HudPanel::Inspector);
    let command_visible = world.resource::<HudLayout>().visible(HudPanel::Command);
    let selected = selected_formation(world);
    let roots_revision = state.independent_commands_revision();
    if world.resource::<PersonnelUi>().no_country {
        world.resource_mut::<PersonnelUi>().no_country = false;
    }
    if assignment_visible {
        assignment::refresh(world, owner, roots_revision, revisions.3);
        manager::refresh(world, owner);
        reinforcement::refresh(world);
    }
    let inspector_stamp = (selected, revisions.2, revisions.3, 0);
    if (inspector_visible || command_visible)
        && world.resource::<PersonnelUi>().inspector_stamp != Some(inspector_stamp)
    {
        let state = world.resource::<SimulationResource>().state();
        let superior = selected
            .and_then(|id| state.oob().effective_parent(id, state.clock().elapsed()))
            .map(ech_sim::FormationRecord::id);
        let children = selected.map_or_else(Vec::new, |id| {
            state
                .oob()
                .effective_children(id, state.clock().elapsed())
                .into_iter()
                .map(ech_sim::FormationRecord::id)
                .collect()
        });
        let mut ui = world.resource_mut::<PersonnelUi>();
        if ui.inspected != selected {
            ui.children_page = 0;
        }
        ui.inspected = selected;
        ui.superior = superior;
        ui.children = children;
        ui.inspector_stamp = Some(inspector_stamp);
    }
    let outcome = world.resource::<CommandOutcome>();
    if outcome.personnel_revision != world.resource::<PersonnelUi>().outcome {
        let revision = outcome.personnel_revision;
        let feedback = outcome
            .personnel_result
            .as_ref()
            .map_or_else(String::new, |result| match result {
                Ok(ech_sim::CommandResult::Personnel(
                    ech_sim::PersonnelCommandResult::Rejected(reason),
                )) => format!("Command rejected: {reason}"),
                Ok(ech_sim::CommandResult::CommandAssignment(
                    ech_sim::CommandAssignmentResult::Rejected(reason),
                )) => format!(
                    "Assignment rejected · {}",
                    assignment_reason(world.resource::<SimulationResource>().state(), reason)
                ),
                Ok(result) => {
                    command_feedback(world.resource::<SimulationResource>().state(), result)
                }
                Err(reason) => format!(
                    "Command rejected: Side {} lacks command authority.",
                    reason.issuing_faction
                ),
            });
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.outcome = revision;
        ui.feedback = feedback;
        ui.displayed = None;
    }
    let policy = world
        .get_resource::<crate::combat::CombatVisibilityPolicy>()
        .copied()
        .unwrap_or_default();
    let unit = world
        .resource::<MapSelection>()
        .selected_unit()
        .filter(|id| {
            world
                .resource::<SimulationResource>()
                .unit(*id)
                .is_some_and(|unit| policy.permits(unit.faction()))
        });
    let panel_state = world.resource::<SimulationResource>().state();
    let short_review = world
        .resource::<HudLayout>()
        .rect(HudPanel::Assignment)
        .is_some_and(|r| r.height() < 300.);
    let opponent = panel_state.opponent().map(|ai| {
        let paused = world
            .get_resource::<crate::clock::ClockControl>()
            .is_some_and(|clock| clock.is_paused());
        (ai.faction, paused)
    });
    let allocation = personnel_visible
        .then(|| panel_state.production_report(owner))
        .flatten();
    let display_stamp = (
        actor,
        opponent,
        [
            allocation.map_or(0, |r| u64::from(r.assigned) + 1),
            allocation.map_or(0, |r| u64::from(r.equipment_assigned)),
            if personnel_visible || assignment_visible {
                revisions.0
            } else {
                0
            },
            if command_visible || personnel_visible || assignment_visible {
                revisions.1
            } else {
                0
            },
            revisions.2,
            revisions.3,
            if personnel_visible || assignment_visible {
                panel_state.supply_revision()
            } else {
                0
            },
            if personnel_visible || assignment_visible {
                panel_state.combat_revision()
            } else {
                0
            },
            if personnel_visible || assignment_visible {
                panel_state.unit_state_revision()
            } else {
                0
            },
            if personnel_visible {
                panel_state.clock().elapsed().value()
            } else {
                0
            },
            if command_visible || assignment_visible {
                panel_state.battle_group_revision()
            } else {
                0
            },
            if assignment_visible {
                panel_state.front_line_revision()
            } else {
                0
            },
            if assignment_visible {
                panel_state.handoff_revision()
            } else {
                0
            },
            if assignment_visible {
                roots_revision
            } else {
                0
            },
        ],
        unit,
        selected,
        [
            personnel_visible,
            assignment_visible,
            inspector_visible,
            command_visible,
            short_review,
        ],
        {
            let calendar = world.resource::<SimulationResource>().clock().calendar();
            (calendar.year(), calendar.month(), calendar.day())
        },
    );
    if world.resource::<PersonnelUi>().displayed == Some(display_stamp) {
        return;
    }
    if assignment_visible {
        manager::refresh_destinations(world, owner);
    }
    {
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.displayed = Some(display_stamp);
        ui.render_builds = ui.render_builds.saturating_add(1);
    }
    let label_entities = world
        .query::<(Entity, &Label)>()
        .iter(world)
        .map(|(entity, label)| (entity, label.0))
        .collect::<Vec<_>>();
    let state = world.resource::<SimulationResource>().state();
    let ui = world.resource::<PersonnelUi>();
    let summary = personnel_visible.then(|| country_summary(state, owner));
    let sandbox = crate::session::sandbox_control_allowed(world);
    let command = if command_visible {
        selected.map_or_else(String::new, |id| commander_text(state, id))
    } else {
        String::new()
    };
    let label_for = |kind: &LabelKind| -> String {
        let formation_name = |id: FormationId| {
            state
                .oob()
                .formation(id)
                .map_or_else(|| "Unavailable".into(), |f| f.technical_label().to_owned())
        };
        match kind {
            LabelKind::Manage(key) => {
                let mut label = manager::describe(*key,ui,state);
                if short_review && matches!(key,manager::Caption::ReviewTitle) && !label.is_empty(){
                    label.push_str("  ·  Scroll for details");
                }
                label
            },
            LabelKind::Actor=>state.country(owner).map_or_else(||format!("Side {actor}"), |country| format!("{} · Side {actor}", country.name)),LabelKind::Ledger(field)=>summary.as_ref().map(|v|v.describe(*field)).unwrap_or_default(),
            LabelKind::Sandbox => match opponent {
                Some((side, paused)) => {
                    let hint = if paused { "Takeover is available." } else { "Pause to take over." };
                    format!("AI controls Country {side}. {hint} Taking over ends AI control for this game. Existing orders continue. Both sides become manual.")
                }
                None if sandbox => "Switching countries clears selections and queued orders.".into(),
                None => String::new(),
            },
            LabelKind::Feedback=>ui.feedback.clone(),
            LabelKind::Quantity=>format!("Conversion quantity: {}",ui.quantity.max(1)),LabelKind::Auto=>format!("Automatic conversion: {}",if state.country_automatic_conversion(owner){"ON - eligible delivery demand only"}else{"OFF"}),
            LabelKind::Replacement=>unit.map_or_else(||"Select a visible unit to inspect replacement status.".into(),|id| {
                if state.unit_country(id) == Some(owner) { personnel_text(state,id) }
                else { "Replacement details belong to another country.".into() }
            }),
            LabelKind::Search | LabelKind::Page | LabelKind::Echelon | LabelKind::Status | LabelKind::Row(..) | LabelKind::ParentPage | LabelKind::Parent(_) =>
                assignment::label(*kind, state, owner, ui),
            LabelKind::Command=>command.clone(),LabelKind::Link=>selected.map_or_else(String::new,|id|{let organic=state.oob().administrative_parent(id).map(ech_sim::FormationRecord::id);format!("Reports to (operational): {}\nOrganic parent: {}\nCommands {} direct formations",ui.superior.map_or_else(||"Independent / top-level".into(),formation_name),organic.map_or_else(||"None".into(),formation_name),ui.children.len())}),
            LabelKind::Child(slot)=>ui.children.get(ui.children_page*PAGE_SIZE+slot).map_or_else(String::new,|id|format!("›   {}",formation_name(*id))),
        }
    };
    let replacements_available = world
        .resource::<MapSelection>()
        .selected_unit()
        .is_some_and(|id| {
            state.unit_country(id) == Some(owner) && state.unit_personnel_status(id).is_some()
        });
    let personnel_available = state.country_personnel_pools(owner).is_some();
    let mut labels = Vec::new();
    for (entity, kind) in label_entities {
        let visible = matches!(
            kind,
            LabelKind::Command | LabelKind::Link | LabelKind::Child(_)
        ) && command_visible
            || matches!(
                kind,
                LabelKind::Manage(_)
                    | LabelKind::Search
                    | LabelKind::Echelon
                    | LabelKind::Status
                    | LabelKind::Page
                    | LabelKind::Row(..)
                    | LabelKind::ParentPage
                    | LabelKind::Parent(_)
            ) && assignment_visible
            || matches!(
                kind,
                LabelKind::Actor
                    | LabelKind::Ledger(_)
                    | LabelKind::Sandbox
                    | LabelKind::Quantity
                    | LabelKind::Auto
                    | LabelKind::Replacement
            ) && personnel_visible
            || matches!(kind, LabelKind::Feedback) && (assignment_visible || personnel_visible);
        if visible {
            labels.push((entity, label_for(&kind)));
        }
    }
    let row_count = ui.candidates.len().saturating_sub(ui.page * PAGE_SIZE);
    let parent_count = ui.parents.len().saturating_sub(ui.parent_page * PAGE_SIZE);
    let child_count = ui
        .children
        .len()
        .saturating_sub(ui.children_page * PAGE_SIZE);
    let superior = ui.superior.is_some();
    let actions = if assignment_visible {
        assignment::PageActions::new(ui, state, owner)
    } else {
        assignment::PageActions::default()
    };
    let production = state.production_report(owner);
    if let Some(summary) = summary {
        country::render(world, &summary);
    }
    for (entity, value) in labels {
        if let Some(mut text) = world.get_mut::<Text>(entity)
            && text.0 != value
        {
            text.0 = value;
        }
    }
    for mut node in world
        .query_filtered::<&mut Node, With<InspectorLinks>>()
        .iter_mut(world)
    {
        node.display = if command_visible && selected.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut node in world
        .query_filtered::<&mut Node, With<CommandEntry>>()
        .iter_mut(world)
    {
        node.display = if inspector_visible && selected.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (row, mut node) in world.query::<(&Row, &mut Node)>().iter_mut(world) {
        node.display = if row.0 < row_count {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (row, mut node) in world.query::<(&ParentRow, &mut Node)>().iter_mut(world) {
        node.display = if row.0 < parent_count {
            Display::Flex
        } else {
            Display::None
        };
    }
    if assignment_visible {
        manager::apply(world);
    }
    for (action, mut enabled, mut node) in world
        .query::<(&Action, &mut UiButtonEnabled, &mut Node)>()
        .iter_mut(world)
    {
        enabled.0 = match action {
            Action::Manage(manager::Control::Open) => true,
            Action::Manage(_) => continue,
            Action::SupplyFactory(add) => {
                node.display = if production.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
                production.is_some_and(|p| {
                    if *add {
                        p.unassigned() > 0
                    } else {
                        p.assigned > 0
                    }
                })
            }
            Action::Convert(_) | Action::Auto => personnel_available,
            Action::Replacements => replacements_available,
            Action::Keep => actions.can_keep,
            Action::CancelParent => actions.choosing,
            Action::Previous => actions.previous,
            Action::Next => actions.next,
            Action::ParentPrevious => actions.parent_previous,
            Action::ParentNext => actions.parent_next,
            Action::Echelon => actions.has_echelons,
            Action::UseMarked => actions.has_marks,
            Action::Choose(slot) => actions.assignable.get(*slot).copied().unwrap_or(false),
            Action::Locate(slot) => actions.locatable.get(*slot).copied().unwrap_or(false),
            Action::Parent(slot) => actions.destinations.get(*slot).copied().unwrap_or(false),
            Action::Superior => superior,
            Action::Child(slot) => *slot < child_count,
            Action::Inspect(slot) => *slot < row_count,
            Action::Switch(_) => sandbox && opponent.is_none(),
            Action::TakeOver(side) => sandbox && opponent == Some((*side, true)),
            Action::OpenCommand => selected.is_some(),
            _ => true,
        };
        if matches!(
            action,
            Action::ParentNext | Action::ParentPrevious | Action::Keep | Action::CancelParent
        ) {
            node.display = if actions.choosing {
                Display::Flex
            } else {
                Display::None
            };
        }
        if matches!(
            action,
            Action::Child(_) | Action::Choose(_) | Action::Locate(_) | Action::UseMarked
        ) {
            node.display = if enabled.0 {
                Display::Flex
            } else {
                Display::None
            };
        }
        match action {
            Action::Switch(_) => {
                node.display = if enabled.0 {
                    Display::Flex
                } else {
                    Display::None
                };
            }
            Action::TakeOver(side) => {
                node.display = if sandbox && opponent.is_some_and(|(ai, _)| ai == *side) {
                    Display::Flex
                } else {
                    Display::None
                };
            }
            _ => {}
        }
    }
}
