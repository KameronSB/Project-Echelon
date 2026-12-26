//! A country-owned design library and a client-only, modal draft editor.
//! Inspecting a quote never changes an order, roster, reserve or unit.
use crate::{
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
    BattalionType, CommandResult, CompanyKind, CountryId, FormationKind, GameCommand,
    TemplateChange, TemplateDraft, TemplateKey, TemplateSlotId,
};
mod library;
mod model;
#[cfg(test)]
mod tests;
mod view;
use model::{Editor, Report};

pub(crate) struct DesignerPlugin;
impl Plugin for DesignerPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<Designer>()
            .add_systems(
                PreUpdate,
                input
                    .after(crate::ui_theme::route_ui_input)
                    .run_if(crate::industry::inactive)
                    .before(crate::clock::AuthoritativeFrameBoundary)
                    .before(crate::session::interact)
                    .run_if(crate::session::playing),
            )
            .add_systems(
                Update,
                (observe, view::draw, view::scroll)
                    .chain()
                    .run_if(crate::session::playing),
            );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Component)]
pub(crate) enum Action {
    Open,
    Close,
    Library,
    Discard,
    Keep,
    New(FormationKind),
    Load(TemplateKey),
    Search,
    Clear,
    Copy(TemplateKey),
    Slot(TemplateSlotId, bool, usize),
    Expand(TemplateSlotId),
    Column(TemplateSlotId),
    Compare(TemplateKey),
    LibraryPage(bool),
    Save,
    Duplicate,
    Rename,
    Select(TemplateSlotId),
    Root,
    GroupPage(bool),
    Group(FormationKind),
    RepeatGroup,
    RemoveGroup,
    MoveGroup(bool),
    Battalions,
    Support,
    Add(BattalionType),
    Company(CompanyKind),
    SlotPage(bool),
    Allocate(usize),
    Remove(usize),
    Move(usize, bool),
    Report(Report),
}

impl Action {
    pub(crate) fn help(self) -> crate::context_help::Help {
        use Action::*;
        let text = match self {
            Open => {
                "Browse templates or create a formation (F2). Time stops while you edit. Designs belong to the current country."
            }
            Close => "Close the designer and restore the previous clock setting.",
            Library => "Browse this country's latest saved versions or begin another design.",
            Discard => "Discard this draft. All saved versions remain in the library.",
            Keep => "Keep editing this draft.",
            New(_) => {
                "Begin an empty design with one headquarters. Add Battalions or subordinate commands."
            }
            Search => {
                "Filter by name, echelon, Battalion or company. Enter finishes typing, Esc stops editing."
            }
            Clear => "Show all saved templates in this country.",
            Copy(_) => "Save a new, independent template. Keep the current version for comparison.",
            Slot(_, true, _) => "Choose a support company, change its allocation or remove it.",
            Slot(_, false, _) => {
                "Choose a Battalion type or change, reorder or remove an occupied slot."
            }
            Column(_) => "Add a Regiment under this Division or Brigade and select it.",
            Expand(_) => "Show or hide subordinate commands in this Brigade.",
            Load(_) => "Open this version for editing. Save to publish a new version.",
            Compare(_) => {
                "Pin this saved version as the baseline for other designs. Select again to clear."
            }
            LibraryPage(_) | GroupPage(_) | SlotPage(_) => {
                "Show another page without changing the design."
            }
            Save => {
                "Save this version in the current game. Save Game also preserves the library on disk. Deployed troops stay unchanged."
            }
            Duplicate => "Save an independent copy and pin the original for comparison.",
            Rename => {
                "Type a new name. Enter accepts, Escape reverts. Use Ctrl+A to replace the entire name."
            }
            Select(_) | Root => {
                "Inspect and edit this command's own Battalion slots and subordinate groups."
            }
            Group(_) => {
                "Add a subordinate command and open it. Its own HQ is included in the total."
            }
            RepeatGroup => {
                "Copy this command and its entire roster under the same parent, including a new HQ."
            }
            RemoveGroup => {
                "Remove this command, its subordinate commands and all their slots from this draft."
            }
            MoveGroup(_) => "Move this command among its siblings. Subordinates stay attached.",
            Battalions => {
                "Show the direct Battalion slots. Add heavy anti-tank as a Battalion or distribute a regimental anti-tank company."
            }
            Support => {
                "Regimental support companies can stay central or share a single establishment among direct Battalions."
            }
            Add(kind) => kind.definition().purpose,
            Company(kind) => kind.definition().effect,
            Allocate(_) => {
                "Toggle central retention or distribution across direct Battalions. Check Shares for exact allocations."
            }
            Remove(_) => "Remove this slot from the draft.",
            Move(_, _) => {
                "Move the slot within this command. Its personnel and equipment remain unchanged."
            }
            Report(_) => {
                "Inspect full-strength costs, equipment or company shares. All values are planning estimates."
            }
        };
        crate::context_help::tip(
            text,
            match self {
                Move(_, false) | MoveGroup(false) => "Already first in this list.",
                Move(_, true) | MoveGroup(true) => "Already last in this list.",
                LibraryPage(false) | GroupPage(false) | SlotPage(false) => {
                    "Already on the first page."
                }
                LibraryPage(true) | GroupPage(true) | SlotPage(true) => "Already on the last page.",
                Clear => "The search is already empty.",
                Duplicate => "Save the current version first.",
                Save => "Complete all groups, choose a name and make a change first.",
                Support => "Select a Regiment first.",
                _ => "Choose an available command or slot.",
            },
        )
    }
}

#[derive(Resource, Default)]
pub(crate) struct Designer {
    owner: Option<CountryId>,
    editor: Editor,
    pending: bool,
    discard: Option<Action>,
    message: String,
    redraw: bool,
    select_name: bool,
    filter: library::Filter,
}

impl Designer {
    pub(crate) fn open(&self) -> bool {
        self.owner.is_some()
    }
}

pub(crate) fn inactive(ui: Option<Res<Designer>>) -> bool {
    ui.is_none_or(|ui| ui.owner.is_none())
}

pub(crate) fn allows_focus(ui: Option<&Designer>, action: Option<&Action>) -> bool {
    ui.is_none_or(|ui| {
        ui.owner.is_none()
            || !ui.filter.focus
                && ui.editor.renaming.is_none()
                && action.is_some_and(|a| match ui.discard {
                    Some(_) => matches!(a, Action::Keep | Action::Discard),
                    None => *a != Action::Open,
                })
    })
}

pub(crate) fn reset(world: &mut World) {
    if let Some(mut ui) = world.get_resource_mut::<Designer>() {
        *ui = Designer {
            redraw: true,
            ..default()
        };
    }
}

pub(crate) fn is_open(world: &World) -> bool {
    world
        .get_resource::<Designer>()
        .is_some_and(|ui| ui.owner.is_some())
}

pub(crate) fn draft(world: &World) -> Option<&TemplateDraft> {
    world.get_resource::<Designer>()?.editor.draft.as_ref()
}

pub(crate) fn comparison(world: &World) -> Option<TemplateKey> {
    world.get_resource::<Designer>()?.editor.compare
}

pub(crate) fn selected(world: &World) -> Option<TemplateKey> {
    world.get_resource::<Designer>()?.editor.base
}

pub(crate) fn focused(world: &World) -> Option<TemplateSlotId> {
    world.get_resource::<Designer>()?.editor.focus
}

pub(crate) fn expanded(world: &World, id: TemplateSlotId) -> bool {
    world
        .get_resource::<Designer>()
        .is_some_and(|ui| ui.editor.expanded == Some(id))
}

pub(crate) fn support_tab(world: &World) -> bool {
    world
        .get_resource::<Designer>()
        .is_some_and(|ui| ui.editor.support)
}

pub(crate) fn renaming(world: &World) -> bool {
    world
        .get_resource::<Designer>()
        .is_some_and(|ui| ui.editor.renaming.is_some())
}

/// Guides and native probes target exactly the controls drawn for the player.
pub(crate) fn button(world: &mut World, action: Action) -> Option<Entity> {
    world
        .query::<(Entity, &Action, &UiButtonEnabled)>()
        .iter(world)
        .find_map(|(id, a, e)| (*a == action && e.0).then_some(id))
}

impl Designer {
    fn act(&mut self, action: Action, sim: &SimulationResource, queue: &mut CommandQueue) {
        use Action::*;
        if self.pending {
            return;
        }
        let Some(owner) = sim.strategic_country() else {
            return;
        };
        if action == Open {
            if self.owner.is_none() {
                *self = Self {
                    owner: Some(owner),
                    redraw: true,
                    ..default()
                };
            }
            return;
        }
        if self.owner != Some(owner) {
            return;
        }
        self.redraw = true;
        self.message.clear();
        self.editor.commit_name();
        self.filter.focus = false;
        let library = sim.state().templates();
        let ed = &mut self.editor;
        if let Some(destination) = self.discard.take() {
            if action == Discard {
                if destination == Close {
                    self.owner = None;
                }
                *ed = default();
            }
            return;
        }
        match action {
            Close | Library if ed.changed => self.discard = Some(action),
            Close => {
                self.owner = None;
                *ed = default();
            }
            Library => {
                *ed = Editor {
                    compare: ed.compare,
                    ..default()
                }
            }
            New(kind) => ed.start(kind),
            Search => {
                self.filter.focus = true;
                self.select_name = true;
            }
            Clear => {
                self.filter.clear();
                ed.library_page = 0;
            }
            Copy(key) if ed.draft.is_none() => {
                if let Some(item) = library.get(key).filter(|i| i.owner == owner) {
                    ed.load(item);
                    self.act(Duplicate, sim, queue);
                }
            }
            Load(key) => {
                if let Some(item) = library.get(key).filter(|i| i.owner == owner) {
                    ed.load(item);
                }
            }
            Compare(key) => {
                if library.get(key).is_some_and(|i| i.owner == owner) {
                    ed.compare = (ed.compare != Some(key)).then_some(key);
                }
            }
            Save | Duplicate => {
                if let Some(change) = ed.change(action == Duplicate)
                    && let Some(country) = sim.state().country(owner)
                {
                    let command = GameCommand::ChangeTemplate {
                        issuing_faction: country.faction,
                        change,
                    };
                    if sim.permits_command(&command) {
                        queue.push(command);
                        self.pending = true;
                    } else {
                        self.message = "You cannot save a design for this country.".into();
                    }
                }
            }
            Group(_)
            | Column(_)
            | RepeatGroup
            | RemoveGroup
            | MoveGroup(_)
            | Add(_)
            | Company(_)
            | Allocate(_)
            | Remove(_)
            | Move(_, _) => {
                if let Err(error) = ed.edit(action) {
                    self.message = error.to_string();
                }
            }
            _ => {
                let count = if matches!(action, LibraryPage(_)) {
                    self.filter.count()
                } else {
                    0
                };
                ed.navigate(action, count);
                self.select_name = action == Rename;
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    mut ui: ResMut<Designer>,
    sim: Res<SimulationResource>,
    mut queue: ResMut<CommandQueue>,
    mut capture: ResMut<UiInputCapture>,
    mut events: MessageReader<KeyboardInput>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: Query<
        (
            &Action,
            &Interaction,
            &UiButtonEnabled,
            Option<&view::Tone>,
            &mut BackgroundColor,
        ),
        Changed<Interaction>,
    >,
    theme: Res<OperationalUiTheme>,
    group: Option<Res<crate::battle_groups::BattleGroupUi>>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    let mut pressed = None;
    for (&action, &interaction, enabled, tone, mut color) in &mut controls {
        color.0 = tone
            .copied()
            .unwrap_or_default()
            .color(&theme, interaction, enabled.0);
        if interaction == Interaction::Pressed && enabled.0 {
            pressed = Some(action);
        }
    }
    let shortcut = keys.just_pressed(KeyCode::F2) && !capture.keyboard_focused();
    if ui.owner.is_none() {
        events.clear();
        if (shortcut || pressed == Some(Action::Open))
            && !group.is_some_and(|g| g.blocks_simulation())
            && !hud.is_some_and(|h| h.visible(crate::hud::HudPanel::Menu))
        {
            ui.act(Action::Open, &sim, &mut queue);
            capture.capture_pointer();
        }
        return;
    }
    if ui.owner != sim.strategic_country() {
        *ui = Designer {
            redraw: true,
            ..default()
        };
        return;
    }
    let escape = keys.just_pressed(KeyCode::Escape);
    if ui.editor.renaming.is_some() || ui.filter.focus {
        if escape {
            ui.filter.focus = false;
            ui.editor.renaming = None;
        } else if keys.just_pressed(KeyCode::Enter) {
            ui.filter.focus = false;
            ui.editor.commit_name();
        } else {
            let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
            if ctrl && keys.just_pressed(KeyCode::KeyA) {
                ui.select_name = true;
            }
            for event in events
                .read()
                .filter(|e| e.state == ButtonState::Pressed && !ctrl)
            {
                let delete = event.key_code == KeyCode::Backspace;
                let text = event.text.as_deref().unwrap_or("");
                if !delete && !text.chars().any(|c| !c.is_control()) {
                    continue;
                }
                let replace = std::mem::take(&mut ui.select_name);
                let ui = &mut *ui;
                let name = if ui.filter.focus {
                    ui.editor.library_page = 0;
                    Some(ui.filter.edit())
                } else {
                    ui.editor.renaming.as_mut()
                };
                if let Some(name) = name {
                    if replace {
                        name.clear();
                    }
                    if delete {
                        name.pop();
                    } else {
                        for c in text.chars().filter(|c| !c.is_control()) {
                            if name.len() + c.len_utf8() <= ech_sim::MAX_TEMPLATE_NAME_BYTES {
                                name.push(c);
                            }
                        }
                    }
                }
                ui.redraw = true;
            }
        }
        if escape || keys.just_pressed(KeyCode::Enter) {
            ui.redraw = true;
        }
    } else if escape && ui.discard.is_some() {
        pressed = Some(Action::Keep);
    } else if escape && ui.editor.cancel_slot() {
        ui.redraw = true;
    } else if escape || shortcut {
        pressed = Some(Action::Close);
    }
    events.clear();
    if let Some(action) = pressed {
        ui.act(action, &sim, &mut queue);
    }
    if ui.owner.is_none() {
        capture.capture_pointer();
        keys.reset_all();
    }
}

fn observe(mut ui: ResMut<Designer>, outcome: Res<CommandOutcome>, sim: Res<SimulationResource>) {
    if let Some(owner) = ui.owner
        && ui.editor.draft.is_none()
    {
        ui.filter.refresh(sim.state().templates(), owner);
    }
    if !ui.pending {
        return;
    }
    ui.pending = false;
    ui.redraw = true;
    if let Some(CommandResult::TemplateChanged(key)) = outcome.result.as_ref()
        && let Some(saved) = sim
            .state()
            .templates()
            .get(*key)
            .filter(|v| Some(v.owner) == ui.owner)
    {
        if let Some(base) = ui.editor.base
            && base.id != key.id
        {
            ui.editor.compare = Some(base);
        }
        ui.editor.load(saved);
        ui.message = format!(
            "Saved #{} · v{}   /   Save Game to keep this library on disk.",
            key.id.0, key.version
        );
    } else {
        ui.message = match outcome.result.as_ref() {
            Some(CommandResult::TemplateRejected(reason)) => reason.to_string(),
            _ => "Save rejected. Check country control and reopen the latest version.".into(),
        };
    }
}
