//! Shared help for retained UI controls. Domain modules own their eligibility
//! rules. The overlay reads only the pointed or tab-focused presentation slot.
use crate::{
    ui_button::{UiButton, UiInteraction},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiInputCapture},
};
use bevy::{prelude::*, ui::FocusPolicy, window::PrimaryWindow};
use std::{sync::Arc, time::Duration};

pub(crate) struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hover>()
            .add_systems(Last, (watch, display).chain());
        if std::env::var_os("ECH_HELP_AUDIT").is_some() {
            app.add_systems(Last, audit);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Help {
    /// A specialised panel supplies live values, a shortcut and action details.
    Dedicated,
    Text {
        effect: &'static str,
        remedy: &'static str,
    },
}

pub(crate) const fn tip(effect: &'static str, remedy: &'static str) -> Help {
    Help::Text { effect, remedy }
}

/// Optional contextual copy prepared when a retained control is bound. For
/// example, an allocation slot can explain its exact target and idle capacity.
/// The tooltip never asks the simulation for these values on hover.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub(crate) struct ControlHint(Arc<(String, String)>);

impl ControlHint {
    pub(crate) fn new(effect: impl Into<String>, remedy: impl Into<String>) -> Self {
        Self(Arc::new((effect.into(), remedy.into())))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CopySource {
    Fixed(&'static str, &'static str),
    Bound(ControlHint),
}

impl CopySource {
    fn resolve(target: &EntityRef) -> Option<Self> {
        // Always-enabled slots may supply only a precise, bound effect. If a
        // slot becomes disabled, prefer its action's remedy to an empty tip.
        if let Some(hint) = target.get::<ControlHint>()
            && (!hint.0.1.is_empty() || target.get::<UiButtonEnabled>().is_none_or(|e| e.0))
        {
            return Some(Self::Bound(hint.clone()));
        }
        match describe(target)? {
            Help::Text { effect, remedy } => Some(Self::Fixed(effect, remedy)),
            Help::Dedicated => None,
        }
    }

    fn lines(&self) -> (&str, &str) {
        match self {
            Self::Fixed(effect, remedy) => (effect, remedy),
            Self::Bound(hint) => (&hint.0.0, &hint.0.1),
        }
    }
}

fn describe(target: &EntityRef) -> Option<Help> {
    use crate::{
        battle_groups::Action as Group,
        clock::ClockButtonAction as Clock,
        counter_access::AccessAction,
        hud::HudAction as Hud,
        relocation::RelocationAction as Move,
        session::{Action as Menu, guided::Control as Guide},
    };
    if let Some(action) = target.get::<crate::industry::Action>() {
        return Some(action.help());
    }
    if let Some(action) = target.get::<crate::designer::Action>() {
        return Some(action.help());
    }
    if target.contains::<crate::toolbar::ToolbarAction>() {
        return Some(Help::Dedicated);
    }
    if let Some(control) = target.get::<AccessAction>() {
        return Some(tip(
            control.help(),
            match control {
                AccessAction::SelectAll(_) => "Choose a location first to see its members.",
                _ => "Choose a populated row or a page with more local members.",
            },
        ));
    }
    if let Some(control) = target.get::<Clock>() {
        return Some(tip(
            match control {
                Clock::PauseToggle => {
                    "Pause or resume simulation time. Space also toggles the clock. You can still issue orders while paused."
                }
                Clock::SpeedDown => {
                    "Reduce the simulation speed by one level. Press minus to slow down."
                }
                Clock::SpeedUp => {
                    "Raise the simulation speed by one level. Use the +/= key to speed up."
                }
                Clock::SelectSpeed(_) => {
                    "Choose this simulation speed. The number keys 1–5 also set speed."
                }
            },
            "The encounter has ended. Restart the encounter or open a new scenario.",
        ));
    }
    if let Some(control) = target.get::<Menu>() {
        return Some(tip(
            match control {
                Menu::Scenarios => "Browse playable scenarios and prepared gameplay reviews.",
                Menu::Group(_) => {
                    "Show the scenarios in this collection. Your session stays open until you start another."
                }
                Menu::ToggleDetails => {
                    "Show or hide the scenario description and required map package."
                }
                Menu::SelectScenario(_) => "Inspect this scenario and its available start options.",
                Menu::Back => "Return to the previous screen without starting a session.",
                Menu::Start(_) => {
                    "Start this scenario paused with the chosen faction and opponent. Save current progress before replacing a session."
                }
                Menu::Review(_) => {
                    "Start a paused review with free controls. The same opening is available with guidance on supported lessons."
                }
                Menu::GuidedReview(_) => {
                    "Start with on-map guidance. Each instruction watches your actions. Skip moves on without credit."
                }
                Menu::SelectReview(_) => {
                    "Read the starting situation, objectives and available play modes."
                }
                Menu::ReviewCategory(_) => {
                    "Show openings in this category. Clear the search to see every match."
                }
                Menu::ReviewSearch => "Type a name or review key to filter the current category.",
                Menu::ClearReviewSearch => {
                    "Remove the search text and restore this category's full list."
                }
                Menu::BrowseBattleGroups => {
                    "Find reviews involving battle groups and temporary loans."
                }
                Menu::NextReview(_) => {
                    "Open the next prepared situation. Save any current progress first."
                }
                Menu::Quit => "Leave Project Echelon. Save first to keep the current game.",
                Menu::Return => {
                    "Return to the menu. Check the confirmation before discarding progress."
                }
                Menu::Discard => {
                    "Discard unsaved progress and continue. Cancel to keep the current game."
                }
                Menu::Cancel => "Keep the current session and close this confirmation.",
                Menu::Overview => {
                    "Cycle Auto, regional totals, formations and tactical counters. Auto follows the wheel over map counters. Zoom never changes your orders."
                }
                Menu::TerrainOnly => {
                    "Toggle faction tint. Territory, terrain and borders remain unchanged."
                }
                Menu::RestartEncounter => {
                    "Restart this opening from its initial state. Save before replacing your progress."
                }
                Menu::Save => {
                    "Save a snapshot of the active game, including orders, loans and manual holds."
                }
                Menu::Load => {
                    "Browse saved games. Inspect the chosen file before replacing this session."
                }
                Menu::ChooseFaction(_) => "Choose which country you will command in the new game.",
                Menu::ChooseOpponent(_) => {
                    "Choose manual control of both sides or give the opposing country to the national planner."
                }
                Menu::ChooseOpponentPosture(_) => {
                    "Set the opposing commander's posture for this new game."
                }
            },
            match control {
                Menu::Start(_) | Menu::Review(_) | Menu::GuidedReview(_) => {
                    "Select an available opening and install its required scenario package."
                }
                Menu::ChooseOpponentPosture(_) => {
                    "Choose Human vs AI to set the opponent's posture."
                }
                Menu::ClearReviewSearch => "There is no search text to clear. Type a filter first.",
                Menu::Save => "Start or resume a game before saving.",
                _ => "Select a compatible scenario or review to enable this control.",
            },
        ));
    }
    if let Some(control) = target.get::<Hud>() {
        return Some(tip(
            match control {
                Hud::Reference => {
                    "F1 opens the control reference with keyboard shortcuts, map gestures and review objectives."
                }
                Hud::Dock => "Toggle the command dock to make more room on the map.",
                Hud::CloseDetails => "Hide the detail panel. The current selection is preserved.",
                Hud::Browser => {
                    "Press O to browse the operational hierarchy. Select a row to inspect it or use Locate to centre the map."
                }
                Hud::Details(_) => "Switch the detail panel to this subject. No orders are issued.",
                Hud::Menu => "Open the session menu to save, load or return to the title screen.",
                Hud::Restore => "Restore the normal map panels and command controls.",
                Hud::Developer(_) => {
                    "F3 toggles diagnostics. Inspect the selected view of retained simulation data."
                }
                Hud::NextOffensiveDetail => {
                    "Show the next page of the selected offensive's recorded decisions."
                }
                Hud::Supply => {
                    "Toggle the supply overlay. Inspect shortages and routes without changing deliveries."
                }
                Hud::Mission => "Show the scenario objective and current progress.",
                Hud::LocateObjective => {
                    "Centre the map on the active scenario objective. Your selection and orders stay in place."
                }
            },
            match control {
                Hud::Supply => "Choose a scenario with active supply data to inspect deliveries.",
                Hud::Mission | Hud::LocateObjective => {
                    "This opening has no active objective to locate. Open a mission scenario."
                }
                Hud::NextOffensiveDetail => {
                    "Select a command with an active offensive to inspect its decisions."
                }
                _ => "Select a unit, command or battle that has these details.",
            },
        ));
    }
    if let Some(control) = target.get::<Guide>() {
        return Some(tip(
            match control {
                Guide::Locate => {
                    "Centre the camera on the lesson target. You still perform the action yourself."
                }
                Guide::Back => "Revisit the previous instruction. This does not rewind the game.",
                Guide::Skip => "Go to the next instruction without credit for this step.",
                Guide::Pause => {
                    "Pause or resume the guide. Space controls the game clock separately."
                }
                Guide::Restart => {
                    "Start the instructions again. Reopen the review for a fresh game."
                }
                Guide::Exit => {
                    "Close the guide and keep playing with your current units and orders."
                }
            },
            match control {
                Guide::Back => "This is the first step. Complete or skip it to move forward.",
                Guide::Locate => "This step has no map target. Follow the highlighted control.",
                _ => "The lesson has ended. Restart to repeat the instructions.",
            },
        ));
    }
    if let Some(control) = target.get::<Move>() {
        return Some(tip(
            match control {
                Move::Begin => {
                    "Start a reviewed formation plan. Right-click the destination, check the preview and confirm. For a manual order, right-click with no tool active."
                }
                Move::AutoFace => {
                    "Choose a facing from the direction of approach for the proposed formation march."
                }
                Move::Face(_) => {
                    "Face the proposed deployment in this direction. Review the resulting positions before confirming."
                }
                Move::AdvanceMode(_) => {
                    "Set the proposed advance pattern. Begin a formation plan to apply it to a target."
                }
                Move::ReviewSuperior => {
                    "Request a new proposal for the responsible parent. Ordinary manual attacks do not require approval."
                }
                Move::Confirm => {
                    "Commit the displayed plan after validating its roster and destination again."
                }
                Move::CancelPreview => {
                    "Close the proposal without changing the command's current work."
                }
                Move::CancelPlan => {
                    "Stop this formation plan. Admitted manual orders retain control until Resume plan."
                }
                Move::PreviousMembers | Move::NextMembers => {
                    "Browse the plan's participant snapshot and assigned destinations."
                }
            },
            match control {
                Move::ReviewSuperior => {
                    "Choose a delegated command with a responsible parent and a valid sector."
                }
                Move::CancelPlan => "Select a command with an active march before cancelling.",
                Move::PreviousMembers | Move::NextMembers => {
                    "At the end of the list. Use the other page control."
                }
                _ => {
                    "Select a command with available members and choose a reachable target. Resolve the issue shown in the preview."
                }
            },
        ));
    }
    if let Some(control) = target.get::<Group>() {
        return Some(tip(
            match control {
                Group::Manage => "Inspect or change the selected battle group's borrowed members.",
                Group::PreviousHost | Group::NextHost => {
                    "Choose a different eligible host. Organic parentage stays unchanged."
                }
                Group::EditName => "Enter a name for this temporary command.",
                Group::EditDuration => {
                    "Set when borrowed units should return to their organic commands."
                }
                Group::Roster | Group::Candidates => {
                    "Switch between the current roster and eligible additions."
                }
                Group::Toggle(_) => {
                    "Include or remove this Battalion in the proposed loan. Confirm separately."
                }
                Group::PreviousPage | Group::NextPage => {
                    "Browse another page of available Battalions."
                }
                Group::Preview => {
                    "Validate the proposed host, participants and duration before committing."
                }
                Group::ApproveHandoffs => {
                    "Allow the listed changes of responsibility when you confirm."
                }
                Group::Dissolve => {
                    "Preview returning borrowed Battalions to their original commands."
                }
                Group::Confirm => {
                    "Apply the reviewed membership changes. Verify the host and return terms first."
                }
                Group::Close => "Close the battle group panel without confirming a new change.",
            },
            match control {
                Group::PreviousPage | Group::NextPage => {
                    "No further members in that direction. Try the opposite page."
                }
                Group::Dissolve => "Select an existing battle group to review its dissolution.",
                Group::Confirm | Group::ApproveHandoffs => {
                    "Build a valid preview and review any outstanding handoffs."
                }
                _ => "Select a friendly host and available Battalions, then review the loan terms.",
            },
        ));
    }
    crate::command_cards::control_help(target)
        .or_else(|| crate::operational_ui::control_help(target))
        .or_else(|| crate::personnel_ui::control_help(target))
        .or_else(|| crate::frontline_objective::control_help(target))
        .or_else(|| crate::defensive::control_help(target))
        .or_else(|| crate::combat::control_help(target))
        .or_else(|| crate::save_load::control_help(target))
        .or_else(|| crate::hud::control_help(target))
}

/// Only interaction transitions are observed. Recycled rows are resolved from
/// their current action, never from a frame-old index or an English caption.
#[derive(Resource, Default)]
struct Hover(Option<Entity>);

type HoverChanges<'w, 's> =
    Query<'w, 's, (Entity, &'static UiInteraction), (With<UiButton>, Changed<UiInteraction>)>;

fn watch(changed: HoverChanges, mut hover: ResMut<Hover>) {
    for (id, state) in &changed {
        if *state == UiInteraction::Hovered {
            hover.0 = Some(id);
        } else if hover.0 == Some(id) {
            hover.0 = None;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Message {
    owner: Option<Entity>,
    battalion: Option<crate::military::BattalionHint>,
    source: CopySource,
    disabled: bool,
    keyboard: bool,
}

impl Message {
    fn content(&self) -> String {
        let (effect, remedy) = self.source.lines();
        if self.disabled {
            format!("{effect}\nUnavailable · {remedy}")
        } else if let Some(hint) = self.battalion {
            format!("{}\n{effect}", hint.text())
        } else {
            effect.to_owned()
        }
    }
}

#[derive(Default)]
struct DisplayState {
    current: Option<Message>,
    elapsed: Duration,
    label: Option<Entity>,
    visible: bool,
}

fn placement(anchor: Rect, size: Vec2, viewport: Vec2) -> Vec2 {
    let below = anchor.max.y + 9.;
    let top = if below + size.y + 6. <= viewport.y {
        below
    } else {
        anchor.min.y - size.y - 9.
    };
    Vec2::new(anchor.center().x - size.x / 2., top).clamp(
        Vec2::splat(5.),
        (viewport - size - Vec2::splat(5.)).max(Vec2::splat(5.)),
    )
}

fn message(world: &World, scale: f32) -> Option<(Rect, Message)> {
    let industry = crate::industry::is_open(world);
    let designer = crate::designer::is_open(world);
    let focus = world.resource::<UiInputCapture>().focused_button();
    if let Some(id) = focus.or(world.resource::<Hover>().0) {
        let target = world.get_entity(id).ok()?;
        let computed = target.get::<ComputedNode>()?;
        if !target.get::<InheritedVisibility>()?.get()
            || target.get::<Node>()?.display == Display::None
            || computed.size().min_element() <= 0.
            || (focus.is_none() && target.get::<UiInteraction>()? != &UiInteraction::Hovered)
        {
            return None;
        }
        let source = if target.contains::<crate::session::guided::Control>() {
            CopySource::resolve(&target)?
        } else if designer {
            let action = target.get::<crate::designer::Action>()?;
            (*action != crate::designer::Action::Open).then_some(())?;
            CopySource::resolve(&target)?
        } else if industry && !target.contains::<crate::industry::ModalControl>() {
            if target.contains::<crate::clock::ClockButtonAction>() {
                CopySource::Fixed(
                    "Production has paused the clock.",
                    "Close Production to restore the previous pause and speed settings.",
                )
            } else if target.contains::<crate::designer::Action>() {
                CopySource::Fixed(
                    "Open the formation template library (F2).",
                    "Close Production first.",
                )
            } else {
                match target.get::<crate::industry::Action>()? {
                    crate::industry::Action::Open => CopySource::Fixed(
                        "Close Production (P or Esc) and restore the previous clock setting.",
                        "Return to your production lines first.",
                    ),
                    crate::industry::Action::Inspect => CopySource::Fixed(
                        "Inspect equipment for the selected unit or command.",
                        "Close Production first, or choose Stockpiles for national balances.",
                    ),
                    _ => return None,
                }
            }
        } else {
            CopySource::resolve(&target)?
        };
        let centre = target.get::<UiGlobalTransform>()?.affine().translation / scale;
        let disabled = target.get::<UiButtonEnabled>().is_some_and(|e| !e.0);
        return Some((
            Rect::from_center_size(centre, computed.size() / scale),
            Message {
                owner: Some(id),
                battalion: match target.get::<crate::counter_access::AccessAction>() {
                    Some(crate::counter_access::AccessAction::Unit(id)) if !disabled => world
                        .get_resource::<crate::simulation::SimulationResource>()
                        .and_then(|sim| crate::military::BattalionHint::read(sim, *id)),
                    _ => None,
                },
                source,
                disabled,
                keyboard: focus.is_some(),
            },
        ));
    }
    if industry || designer {
        return None;
    }
    let (rect, text) = world
        .get_resource::<crate::command_tray::CommandTray>()
        .and_then(|t| t.contextual_help())
        .or_else(|| {
            world
                .get_resource::<crate::oob_panel::OobPanelState>()?
                .contextual_help()
        })?;
    Some((
        rect,
        Message {
            owner: None,
            battalion: None,
            source: CopySource::Fixed(text, ""),
            disabled: false,
            keyboard: false,
        },
    ))
}

fn hide(world: &mut World, state: &mut DisplayState) {
    if state.visible
        && let Some(id) = state.label
        && let Some(mut visibility) = world.get_mut::<Visibility>(id)
    {
        *visibility = Visibility::Hidden;
    }
    state.visible = false;
}

fn display(world: &mut World, mut state: Local<DisplayState>, mut window: Local<Option<Entity>>) {
    let Some(id) = window
        .filter(|id| world.get::<Window>(*id).is_some())
        .or_else(|| {
            world
                .query_filtered::<Entity, With<PrimaryWindow>>()
                .single(world)
                .ok()
        })
    else {
        return;
    };
    *window = Some(id);
    let Some(window) = world.get::<Window>(id) else {
        return;
    };
    let ui = world.resource::<UiScale>().0.max(0.1);
    let viewport = Vec2::new(window.width(), window.height()) / ui;
    let target = (window.focused
        && world
            .resource::<ButtonInput<MouseButton>>()
            .get_pressed()
            .next()
            .is_none()
        && !world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape))
    .then(|| message(world, window.scale_factor() * ui))
    .flatten();
    let next = target.as_ref().map(|(_, m)| m);
    if state.current.as_ref() != next {
        state.current = next.cloned();
        state.elapsed = Duration::ZERO;
        hide(world, &mut state);
    }
    let Some((anchor, info)) = target else { return };
    state.elapsed += world.resource::<Time<Real>>().delta();
    let theme = world.resource::<OperationalUiTheme>();
    if !info.keyboard && state.elapsed < theme.tooltip_delay {
        return;
    }
    let bg = theme.tooltip_background;
    let ink = if info.disabled {
        theme.warning
    } else {
        theme.text
    };
    let border = theme.border;
    let label = if let Some(label) = state.label.filter(|id| world.get::<Text>(*id).is_some()) {
        label
    } else {
        let id = world
            .spawn((
                Name::new("Context help"),
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(ink),
                BackgroundColor(bg),
                BorderColor::all(border),
                Node {
                    position_type: PositionType::Absolute,
                    padding: UiRect::all(px(10.)),
                    border: UiRect::all(px(1.)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                Visibility::Hidden,
                FocusPolicy::Pass,
                GlobalZIndex(2800),
            ))
            .id();
        state.visible = false;
        state.label = Some(id);
        id
    };
    if !state.visible {
        let content = info.content();
        world.get_mut::<Text>(label).unwrap().0 = content;
        world.get_mut::<TextColor>(label).unwrap().0 = ink;
        *world.get_mut::<Visibility>(label).unwrap() = Visibility::Visible;
    }
    let width = (viewport.x - 10.).clamp(1., 360.);
    let height = if state.visible {
        world
            .get::<ComputedNode>(label)
            .map_or(130., |c| c.size().y * c.inverse_scale_factor())
    } else {
        130.
    };
    let pos = placement(anchor, Vec2::new(width, height), viewport);
    let mut node = world.get_mut::<Node>(label).unwrap();
    if (node.width, node.left, node.top, node.max_height)
        != (px(width), px(pos.x), px(pos.y), px(viewport.y - 10.))
    {
        node.width = px(width);
        node.left = px(pos.x);
        node.top = px(pos.y);
        node.max_height = px(viewport.y - 10.);
    }
    state.visible = true;
}

/// Opt-in QA across real menu, game, modal and review builds. Inactive
/// virtual slots have no displayed geometry and are checked when reused.
fn audit(
    buttons: Query<EntityRef, With<UiButton>>,
    mut seen: Local<std::collections::HashSet<Entity>>,
) {
    for entity in &buttons {
        if !entity.get::<InheritedVisibility>().is_some_and(|v| v.get())
            || !entity
                .get::<ComputedNode>()
                .is_some_and(|n| n.size().min_element() > 0.)
        {
            continue;
        }
        if let Some(source) = CopySource::resolve(&entity) {
            let (effect, remedy) = source.lines();
            assert!(
                !effect.is_empty()
                    && (!remedy.is_empty() || entity.get::<UiButtonEnabled>().is_some_and(|e| e.0)),
                "empty button help {:?}",
                entity.id()
            );
        } else if describe(&entity) != Some(Help::Dedicated) {
            panic!(
                "Unregistered button {:?} {:?}",
                entity.id(),
                entity.get::<Name>()
            );
        }
        if seen.insert(entity.id()) && seen.len().is_power_of_two() {
            eprintln!(
                "Project Echelon help audit covered {} button entities",
                seen.len()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycled_control_hint_follows_quantity_and_disabled_state_without_stale_copy() {
        let mut world = World::new();
        world.init_resource::<UiInputCapture>();
        let id = world
            .spawn((
                UiButton,
                UiInteraction::Hovered,
                InheritedVisibility::VISIBLE,
                ComputedNode {
                    size: Vec2::splat(32.),
                    ..default()
                },
                UiGlobalTransform::from_xy(110., 100.),
                crate::industry::Action::Supply(true),
                UiButtonEnabled(false),
                ControlHint::new("Assign three factories.", "Release two factories first."),
            ))
            .id();
        world.insert_resource(Hover(Some(id)));
        let (_, disabled) = message(&world, 1.).unwrap();
        assert_eq!(
            disabled.content(),
            "Assign three factories.\nUnavailable · Release two factories first."
        );
        world.entity_mut(id).insert((
            UiButtonEnabled(true),
            ControlHint::new("Assign one factory.", "Release one factory first."),
        ));
        let (_, ready) = message(&world, 1.).unwrap();
        assert_eq!(ready.content(), "Assign one factory.");
        assert_ne!(disabled, ready);
    }

    #[test]
    fn help_stays_inside_viewport_at_all_edges() {
        let viewport = Vec2::new(384., 240.);
        let size = Vec2::new(360., 128.);
        for corner in [
            Vec2::ZERO,
            viewport,
            Vec2::new(0., 240.),
            Vec2::new(384., 0.),
        ] {
            let pos = placement(
                Rect::from_center_size(corner, Vec2::splat(12.)),
                size,
                viewport,
            );
            assert!(pos.cmpge(Vec2::ZERO).all() && (pos + size).cmple(viewport).all());
        }
    }

    #[test]
    fn help_follows_a_recycled_button_and_explains_its_disabled_action() {
        let mut world = World::new();
        let id = world
            .spawn((
                UiButton,
                crate::session::Action::Overview,
                UiButtonEnabled(false),
            ))
            .id();
        let Some(Help::Text { effect, remedy }) = describe(&world.entity(id)) else {
            panic!()
        };
        assert!(effect.contains("wheel") && !remedy.is_empty());
        world
            .entity_mut(id)
            .insert(crate::session::Action::ChooseOpponentPosture(
                ech_sim::ForcePosture::Balanced,
            ));
        let Some(Help::Text { remedy, .. }) = describe(&world.entity(id)) else {
            panic!()
        };
        assert!(remedy.contains("Human vs AI"));
    }
}
