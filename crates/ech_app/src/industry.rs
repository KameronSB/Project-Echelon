//! Local production workspace and guide bindings. All changes use ordinary
//! country commands at the frame boundary, including while this editor pauses time.
use crate::{
    hud::{HudLayout, HudPanel},
    operational_ui::dossier,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    ui_button::{UiButton as Button, UiInteraction as Interaction},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiInputCapture, UiPointerSurface},
};
use bevy::prelude::*;
use ech_sim::{
    AllocationResult, CommandResult, CountryId, EquipmentFamily, EquipmentModelId,
    EquipmentPriority, EquipmentTarget, FormationId, GameCommand, ProductionLineId,
    ProductionOrder, ProductionResult,
};
mod allocation;
mod symbols;
#[cfg(test)]
mod tests;
mod view;

pub(crate) struct IndustryPlugin;
impl Plugin for IndustryPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<Industry>()
            .add_systems(
                PreUpdate,
                input
                    .after(crate::ui_theme::route_ui_input)
                    .before(crate::clock::AuthoritativeFrameBoundary)
                    .before(crate::session::interact)
                    .run_if(crate::session::playing)
                    .run_if(crate::designer::inactive),
            )
            .add_systems(
                Update,
                (observe, view::scroll, view::draw, view::refresh)
                    .chain()
                    .run_if(crate::session::playing),
            );
    }
}

#[derive(Clone, Copy, Debug, Component, PartialEq, Eq)]
pub(crate) enum Action {
    Open,
    Close,
    Lines,
    Stockpiles,
    Supply(bool),
    /// An absolute factory count. The single supply line has no equipment ID.
    Allocate(Option<ProductionLineId>, u32),
    Scroll(bool),
    New,
    Create(EquipmentModelId),
    Factory(ProductionLineId, bool),
    Switch(ProductionLineId),
    Change(ProductionLineId, EquipmentModelId),
    Priority(ProductionLineId, bool),
    Retire(ProductionLineId),
    Confirm(ProductionLineId),
    Inspect,
    Parent(FormationId),
    Selected,
    Replacement(Option<EquipmentPriority>),
}

impl Action {
    pub(crate) fn help(self) -> crate::context_help::Help {
        use crate::context_help::{Help, tip};
        use Action::*;
        match self {
            Open | Inspect => Help::Dedicated,
            Close => tip(
                "Close production and restore the game clock. Escape and P also close this panel.",
                "Press P or Escape to return to the map.",
            ),
            Lines => tip(
                "Review production lines. Higher priority lines receive available steel first.",
                "Already viewing the production lines.",
            ),
            Stockpiles => tip(
                "Compare unissued stock, deployed holdings, shortages and losses by family.",
                "Already viewing national equipment balances.",
            ),
            New => tip(
                "Choose an equipment model for a new line. Assign military factories after creation.",
                "Retire an unused line if the list is full.",
            ),
            Create(_) => tip(
                "Create a line without allocating a factory. Assign one to start production.",
                "Close a line to make room for another model.",
            ),
            Supply(true) => tip(
                "Assign one idle factory to national supply.",
                "Release a factory from a line first.",
            ),
            Supply(false) => tip(
                "Make one supply factory available to equipment lines. This reduces supply output.",
                "No factories are producing supply.",
            ),
            Allocate(..) => tip(
                "Set this line's total factory allocation. Each icon includes those to its left.",
                "Release factories from another line first.",
            ),
            Scroll(true) => tip(
                "Scroll down one page. You can also use the wheel or Page Down.",
                "Already at the bottom.",
            ),
            Scroll(false) => tip(
                "Scroll up one page. You can also use the wheel or Page Up.",
                "Already at the top.",
            ),
            Factory(_, true) => tip(
                "Add one idle military factory to this line.",
                "Release a supply factory or remove one from another line.",
            ),
            Factory(_, false) => tip(
                "Release one factory. The line keeps its model and progress.",
                "No factories are assigned to this line.",
            ),
            Switch(_) => tip(
                "Review the efficiency loss before selecting a different model.",
                "Select an existing line first.",
            ),
            Change(..) => tip(
                "Switch this line to the chosen model. Previous finished items remain in stock or in the field.",
                "This model is already in production on this line.",
            ),
            Priority(_, true) => tip(
                "Raise this line's claim on scarce steel. Ties use the lower line number.",
                "Already at maximum priority.",
            ),
            Priority(_, false) => tip(
                "Reduce this line's claim on scarce steel.",
                "Already at minimum priority.",
            ),
            Retire(_) => tip(
                "Review releasing all factories and discarding unfinished work.",
                "Select the line to close first.",
            ),
            Confirm(_) => tip(
                "Close this line permanently. Finished equipment is unaffected.",
                "Return to your lines and select a line to close.",
            ),
            Parent(_) => tip(
                "Inspect this command and set its priority without changing the map selection. Temporary loans keep their original chain.",
                "Select an eligible formation from your own country.",
            ),
            Selected => tip(
                "Return to the selected unit or command's equipment.",
                "Select a unit or formation to view its equipment.",
            ),
            Replacement(None) => tip(
                "Clear the override. Use the nearest standing priority or the national default.",
                "This target already inherits its priority.",
            ),
            Replacement(Some(_)) => tip(
                "Override the inherited replacement priority. Subordinates with their own override keep it.",
                "This priority is already set or the target is unavailable.",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Page {
    #[default]
    Lines,
    Stockpiles,
    Catalogue(Option<ProductionLineId>),
    Retire(ProductionLineId),
}

#[derive(Component)]
pub(crate) struct ModalControl;

#[derive(Default, Resource)]
pub(crate) struct Industry {
    owner: Option<CountryId>,
    page: Page,
    message: String,
    pending: Option<Action>,
    redraw: bool,
    reset_scroll: bool,
    refresh: bool,
    scroll: Option<bool>,
    reveal: Option<ProductionLineId>,
}

impl Industry {
    pub(crate) fn open(&self) -> bool {
        self.owner.is_some()
    }

    fn navigate(&mut self, page: Page) {
        self.page = page;
        self.redraw = true;
        self.reset_scroll = true;
        self.reveal = None;
        self.message.clear();
    }
}

pub(crate) fn inactive(ui: Option<Res<Industry>>) -> bool {
    ui.is_none_or(|ui| !ui.open())
}

pub(crate) fn reset(world: &mut World) {
    if let Some(mut ui) = world.get_resource_mut::<Industry>() {
        *ui = Industry {
            redraw: true,
            ..default()
        };
    }
}

pub(crate) fn is_open(world: &World) -> bool {
    world.get_resource::<Industry>().is_some_and(Industry::open)
}

pub(crate) fn on_stockpiles(world: &World) -> bool {
    world
        .get_resource::<Industry>()
        .is_some_and(|ui| ui.open() && ui.page == Page::Stockpiles)
}

pub(crate) fn choosing(world: &World) -> bool {
    world
        .get_resource::<Industry>()
        .is_some_and(|ui| ui.open() && matches!(ui.page, Page::Catalogue(_)))
}

pub(crate) fn switching(world: &World) -> Option<ProductionLineId> {
    let ui = world.get_resource::<Industry>()?;
    match ui.page {
        Page::Catalogue(Some(id)) if ui.open() => Some(id),
        _ => None,
    }
}

pub(crate) fn inspecting(world: &World) -> Option<EquipmentTarget> {
    if is_open(world) {
        return None;
    }
    dossier::inspected_equipment(world)
}

/// Guides address the same enabled control as mouse and keyboard input.
pub(crate) fn button(world: &mut World, action: Action) -> Option<Entity> {
    let open = is_open(world);
    if matches!(
        action,
        Action::Replacement(_) | Action::Parent(_) | Action::Selected
    ) && inspecting(world).is_none()
    {
        return None;
    }
    world
        .query::<(Entity, &Action, &UiButtonEnabled, Has<ModalControl>)>()
        .iter(world)
        .find_map(|(id, a, enabled, modal)| {
            (*a == action && enabled.0 && open == modal).then_some(id)
        })
}

fn command(sim: &SimulationResource, owner: CountryId, action: Action) -> Option<GameCommand> {
    use Action::*;
    let state = sim.state();
    let issuing_faction = state.country(owner)?.faction;
    let industry = state.equipment_production(owner)?;
    let assigned = |line| industry.lines.get(&line);
    let order = match action {
        Allocate(target, count) => {
            let p = state.production_report(owner)?;
            let current = match target {
                Some(id) => assigned(id)?.factories,
                None => p.assigned,
            };
            if count == current || count > current + p.unassigned() {
                return None;
            }
            match target {
                Some(line) => ProductionOrder::SetFactories {
                    line,
                    factories: count,
                },
                None => {
                    return Some(GameCommand::SetSupplyFactories {
                        issuing_faction,
                        assigned: count,
                    });
                }
            }
        }
        Supply(add) | Factory(_, add) => {
            let (target, current) = match action {
                Factory(line, _) => (Some(line), assigned(line)?.factories),
                _ => (None, state.production_report(owner)?.assigned),
            };
            let count = if add {
                current.checked_add(1)?
            } else {
                current.checked_sub(1)?
            };
            return command(sim, owner, Allocate(target, count));
        }
        Create(model) => ProductionOrder::Create {
            model,
            factories: 0,
            priority: 5,
        },
        Priority(line, raise) => {
            let current = assigned(line)?.priority;
            let priority = if raise {
                (current < 9).then(|| current + 1)?
            } else {
                current.checked_sub(1)?
            };
            ProductionOrder::SetPriority { line, priority }
        }
        Change(line, model) if assigned(line)?.model != model => {
            ProductionOrder::Switch { line, model }
        }
        Confirm(line) => ProductionOrder::Close { line },
        _ => return None,
    };
    Some(GameCommand::EquipmentProduction {
        issuing_faction,
        order,
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    mut commands: Commands,
    mut ui: ResMut<Industry>,
    sim: Res<SimulationResource>,
    mut queue: ResMut<CommandQueue>,
    mut capture: ResMut<UiInputCapture>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: Query<
        (
            &Action,
            &Interaction,
            &UiButtonEnabled,
            Has<ModalControl>,
            Option<&view::Tone>,
            &mut BackgroundColor,
            Option<&dossier::EquipmentBinding>,
        ),
        Changed<Interaction>,
    >,
    theme: Res<OperationalUiTheme>,
    group: Option<Res<crate::battle_groups::BattleGroupUi>>,
    hud: Option<Res<HudLayout>>,
) {
    use Action::*;
    let mut pressed = None;
    for (&action, &interaction, enabled, modal, tone, mut color, binding) in &mut controls {
        if let Some(tone) = tone {
            color.0 = tone.color(&theme, interaction, enabled.0);
        } else if binding.is_some() {
            color.0 = theme.button_color(interaction, enabled.0, false);
        }
        if interaction == Interaction::Pressed
            && enabled.0
            && (modal == ui.open() || action == Open)
        {
            pressed = Some((action, binding.copied()));
        }
    }
    let shortcut = keys.just_pressed(KeyCode::KeyP) && (ui.open() || !capture.keyboard_focused());
    let Some(owner) = sim
        .strategic_country()
        .filter(|_| sim.state().equipment_enabled())
    else {
        if ui.open() {
            *ui = Industry {
                redraw: true,
                ..default()
            };
        }
        return;
    };
    if ui.open()
        && (ui.owner != Some(owner)
            || shortcut
            || keys.just_pressed(KeyCode::Escape)
            || matches!(pressed, Some((Close | Open, _))))
    {
        *ui = Industry {
            redraw: true,
            ..default()
        };
        capture.capture_pointer();
        keys.reset_all();
        return;
    }
    if !ui.open() {
        if group.is_some_and(|g| g.blocks_simulation())
            || hud.is_some_and(|h| h.visible(HudPanel::Menu))
        {
            return;
        }
        if let Some((action, Some(binding))) = pressed {
            commands
                .queue(move |world: &mut World| dossier::equipment_action(world, action, binding));
            return;
        }
        if matches!(pressed, Some((Inspect, _))) {
            commands.queue(dossier::open_equipment);
        } else if shortcut || matches!(pressed, Some((Open, _))) {
            *ui = Industry {
                owner: Some(owner),
                redraw: true,
                reset_scroll: true,
                ..default()
            };
            capture.capture_pointer();
        }
        return;
    }
    let Some((action, _)) = pressed else {
        return;
    };
    match action {
        Lines => ui.navigate(Page::Lines),
        Stockpiles => ui.navigate(Page::Stockpiles),
        New => ui.navigate(Page::Catalogue(None)),
        Switch(line) => ui.navigate(Page::Catalogue(Some(line))),
        Retire(line) => ui.navigate(Page::Retire(line)),
        Scroll(down) => ui.scroll = Some(down),
        _ => {
            if let Some(cmd) = command(&sim, owner, action)
                && sim.permits_command(&cmd)
                && !sim.encounter_finished()
            {
                queue.push(cmd);
                ui.pending = Some(action);
            } else {
                ui.message =
                    "Order unavailable. Check the current country and available factories.".into();
                ui.redraw = true;
            }
        }
    }
}

pub(crate) fn open_stockpiles(world: &mut World, owner: CountryId) {
    *world.resource_mut::<Industry>() = Industry {
        owner: Some(owner),
        page: Page::Stockpiles,
        redraw: true,
        reset_scroll: true,
        ..default()
    };
    world.resource_mut::<UiInputCapture>().capture_pointer();
}

fn observe(mut ui: ResMut<Industry>, outcome: Res<CommandOutcome>) {
    if ui.pending.is_none() {
        return;
    }
    let action = ui.pending.take();
    ui.refresh = true;
    match &outcome.result {
        Some(CommandResult::EquipmentProduction(ProductionResult::Applied(line))) => {
            if matches!(
                action,
                Some(Action::Create(_) | Action::Change(..) | Action::Confirm(_))
            ) {
                ui.navigate(Page::Lines);
                if !matches!(action, Some(Action::Confirm(_))) {
                    ui.reveal = Some(*line);
                }
            } else if matches!(action, Some(Action::Priority(..))) {
                ui.redraw = true;
                ui.reveal = Some(*line);
            }
            ui.message = match action {
                Some(Action::Create(_)) => {
                    format!("Line {} created. Assign a factory to begin.", line.value())
                }
                Some(Action::Confirm(_)) => format!("Line {} closed.", line.value()),
                _ => format!("Line {} updated.", line.value()),
            };
        }
        Some(CommandResult::SupplyFactories(AllocationResult::Applied(n))) => {
            ui.message = format!("Supply now uses {n} military factories.")
        }
        Some(CommandResult::EquipmentProduction(ProductionResult::LineLimit)) => {
            ui.message = "Line limit reached. Close an existing line first.".into();
        }
        _ => {
            ui.message = "Order rejected. Check the current account and available factories.".into()
        }
    }
}
