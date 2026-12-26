//! A country-owned design library and a movable, client-only draft editor.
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
                hit_test
                    .after(bevy::input::InputSystems)
                    .after(crate::hud::refresh_layout)
                    .before(crate::oob_panel::OobBrowserInput)
                    .before(crate::ui_theme::route_ui_input)
                    .run_if(crate::session::playing),
            )
            .add_systems(
                PreUpdate,
                (view::drag, input)
                    .chain()
                    .before(crate::hud::handle_actions)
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

mod actions;
pub(crate) use actions::Action;
pub(crate) use view::reveal;

/// Hit boundary shared by the retained editor and the docked library.
#[derive(Component)]
pub(super) struct Panel;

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
    strip_height: f32,
    pointer_over: bool,
}

impl Designer {
    pub(crate) fn over_panel(&self) -> bool {
        self.open() && self.pointer_over
    }
    pub(crate) fn typing(&self) -> bool {
        self.open() && (self.editor.renaming.is_some() || self.filter.focus)
    }
    pub(crate) fn open(&self) -> bool {
        self.owner.is_some()
    }
}

pub(crate) fn inactive(ui: Option<Res<Designer>>) -> bool {
    ui.is_none_or(|ui| ui.owner.is_none())
}

pub(crate) fn allows_focus(ui: Option<&Designer>, action: Option<&Action>) -> bool {
    ui.is_none_or(|ui| {
        !ui.open()
            || !ui.typing()
                && match ui.discard {
                    Some(_) => matches!(action, Some(Action::Keep | Action::Discard)),
                    None => true,
                }
    })
}

/// The OOB and HUD have independent geometric input handlers. Suppress
/// overlapping gestures before their early hit pass, even on empty panel space.
pub(crate) fn hit_test(
    mut ui: ResMut<Designer>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    panels: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            Option<&bevy::ui::CalculatedClip>,
            &InheritedVisibility,
        ),
        With<Panel>,
    >,
) {
    let height = hud
        .as_deref()
        .and_then(|h| h.rect(crate::hud::HudPanel::Strip))
        .map_or(0., |r| r.max.y);
    if ui.strip_height != height {
        ui.strip_height = height;
        if ui.open() {
            ui.redraw = true;
        }
    }
    let over = ui.open()
        && windows
            .single()
            .ok()
            .and_then(Window::physical_cursor_position)
            .is_some_and(|point| {
                panels.iter().any(|(n, transform, clip, visible)| {
                    visible.get()
                        && crate::ui_theme::ui_node_contains_point(n, transform, clip, point)
                })
            });
    if over != ui.pointer_over {
        ui.pointer_over = over;
    }
}

pub(crate) fn pointer_outside(ui: Option<Res<Designer>>) -> bool {
    ui.is_none_or(|ui| !ui.open() || !ui.pointer_over)
}

pub(crate) fn browser_available(ui: Option<Res<Designer>>) -> bool {
    ui.is_none_or(|ui| !ui.open() || (!ui.pointer_over && !ui.typing()))
}

pub(crate) fn popup(world: &World) -> Option<(bool, bool, bool)> {
    let ed = &world.get_resource::<Designer>()?.editor;
    ed.popup
        .then_some((ed.column, ed.support, ed.target.is_some()))
}

pub(crate) fn position(world: &World) -> Option<Vec2> {
    world.get_resource::<Designer>()?.editor.position
}

pub(crate) fn collapsed(world: &World) -> bool {
    world
        .get_resource::<Designer>()
        .is_some_and(|ui| ui.editor.collapsed)
}

pub(crate) fn conversion(world: &World) -> Option<(bool, bool)> {
    let ed = &world.get_resource::<Designer>()?.editor;
    Some((ed.legacy, ed.converting))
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
        if self.pending || action == Drag {
            return;
        }
        let Some(owner) = sim.strategic_country() else {
            return;
        };
        if action == Open {
            if self.owner.is_none() {
                *self = Self {
                    owner: Some(owner),
                    strip_height: self.strip_height,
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
                if let Some(item) = library
                    .get(key)
                    .filter(|i| i.owner == owner && i.rules == ech_sim::TemplateRules::V2)
                {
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
            a if a.mutates() => {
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
    mouse: Option<Res<ButtonInput<MouseButton>>>,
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
        if !ui.pointer_over
            && pressed.is_none()
            && mouse
                .as_deref()
                .is_some_and(|b| b.get_just_pressed().next().is_some())
        {
            ui.filter.focus = false;
            ui.editor.commit_name();
            ui.redraw = true;
        } else if escape {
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
    if escape {
        keys.clear_just_pressed(KeyCode::Escape);
    }
    if ui.typing() {
        capture.set_browser_keyboard(true);
    }
    if ui.owner.is_none() {
        capture.capture_pointer();
        keys.clear_just_pressed(KeyCode::F2);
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
    if let Some(CommandResult::TemplateChanged(key)) = outcome.template_result.as_ref()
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
        ui.message = match outcome.template_result.as_ref() {
            Some(CommandResult::TemplateRejected(reason)) => reason.to_string(),
            _ => "Save rejected. Check country control and reopen the latest version.".into(),
        };
    }
}
