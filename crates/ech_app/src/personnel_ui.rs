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
    asset::RenderAssetUsages,
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use ech_sim::{CountryId, FactionId, FormationId, GameCommand, PersonnelCategory, UnitId};

const PAGE_SIZE: usize = 4;
mod probe;
mod tooltips;
pub(crate) use tooltips::PersonnelTarget;
#[cfg(test)]
mod scale_measurements;
#[cfg(test)]
mod tests;
/// One shared, replaceable portrait reference; no commander-specific artwork in v1.
pub(crate) const OFFICER_PORTRAIT_ASSET: &str = ech_sim::OFFICER_PORTRAIT_PLACEHOLDER;

/// One retained image handle shared by visible command details across sessions.
#[derive(Resource)]
struct OfficerPortrait(Option<Handle<Image>>);
impl FromWorld for OfficerPortrait {
    fn from_world(world: &mut World) -> Self {
        // The pinned renderer has no PNG decoder. This ordinary shared Image
        // asset is replaced centrally when portrait artwork is introduced.
        Self(world.get_resource_mut::<Assets<Image>>().map(|mut images| {
            images.add(Image::new(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                vec![0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            ))
        }))
    }
}

pub(crate) struct PersonnelCommandUiPlugin;
impl Plugin for PersonnelCommandUiPlugin {
    fn build(&self, app: &mut App) {
        probe::install(app);
        app.init_resource::<OfficerPortrait>()
            .init_session_resource::<PersonnelUi>()
            .add_systems(
                PreUpdate,
                capture_search_keyboard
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
            .add_session_systems(Update, (interact, type_input).chain())
            .add_session_systems(
                PostUpdate,
                update
                    .after(crate::selection::SelectionResolved)
                    .before(crate::hud::HudApplied)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

#[derive(Component)]
pub(crate) struct TopLabel(pub(crate) HudDetails);
#[derive(Component, Clone, Copy)]
enum Action {
    Convert(PersonnelCategory),
    Quantity(u64),
    Auto,
    Replacements,
    Search,
    Previous,
    Next,
    Inspect(usize),
    Locate(usize),
    Choose(usize),
    ParentPrevious,
    ParentNext,
    Parent(usize),
    Keep,
    Back,
    Superior,
    Organisation,
    Child(usize),
    ChildrenPrevious,
    ChildrenNext,
    Switch(FactionId),
    OpenCommand,
    BackInspector,
}
#[derive(Component)]
struct Label(LabelKind);
#[derive(Clone, Copy)]
enum LabelKind {
    Summary,
    Feedback,
    Quantity,
    Auto,
    Replacement,
    Search,
    Page,
    Row(usize),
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
type AssignmentRosterStamp = (
    FactionId,
    u64,
    u64,
    u64,
    u64,
    u64,
    String,
    Option<FormationId>,
);
type PersonnelPanelStamp = (
    FactionId,
    [u64; 9],
    Option<UnitId>,
    Option<FormationId>,
    [bool; 4],
    (i64, u8, u8),
);

#[derive(Resource, Default, Debug, Eq, PartialEq)]
struct PersonnelUi {
    quantity: u64,
    search: String,
    searching: bool,
    page: usize,
    parent_page: usize,
    children_page: usize,
    chosen: Option<FormationId>,
    candidates: Vec<(FormationId, bool)>,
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

pub(crate) fn reset_controlled_faction(world: &mut World) {
    if let Some(mut ui) = world.get_resource_mut::<PersonnelUi>() {
        *ui = PersonnelUi::default();
    }
    // Hidden retained panels must not keep the previous command side's details.
    // The ordinary revision-driven update fills the current side's visible text.
    for mut text in world
        .query_filtered::<&mut Text, Or<(With<Label>, With<TopLabel>, With<PersonnelTarget>)>>()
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
        TextColor(theme.text),
        Node {
            width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn label(parent: &mut ChildSpawnerCommands, kind: LabelKind, theme: &OperationalUiTheme) {
    label_with_font(
        parent,
        kind,
        theme,
        TextFont {
            font_size: FontSize::Px(13.),
            ..default()
        },
    );
}
fn label_with_font(
    parent: &mut ChildSpawnerCommands,
    kind: LabelKind,
    theme: &OperationalUiTheme,
    font: TextFont,
) {
    parent.spawn((
        Label(kind),
        Text::default(),
        font,
        TextColor(theme.text),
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
                min_height: px(26.),
                padding: UiRect::axes(px(6.), px(4.)),
                flex_shrink: 0.,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_child((
            Text::new(title),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(theme.text),
        ));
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
    portrait: Option<Res<OfficerPortrait>>,
    browser_font: Option<Res<crate::oob_panel::BrowserFont>>,
) {
    let country_font = TextFont {
        font: browser_font.map_or_else(default, |font| font.0.clone().into()),
        font_size: FontSize::Px(14.),
        ..default()
    };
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
        .with_children(|body| {
            spawn_inspector_links(
                body,
                &theme,
                portrait.as_deref().and_then(|portrait| portrait.0.as_ref()),
            )
        });
    commands.spawn((Name::new("Country resources"), HudPanel::Personnel, UiPointerSurface,
        Node { display: Display::None, flex_direction: FlexDirection::Column, padding: UiRect::all(px(10.)),
            row_gap: px(7.), overflow: Overflow::scroll_y(), ..default() }, ScrollPosition::default(),
        Visibility::Hidden, BackgroundColor(theme.panel_background), GlobalZIndex(30)))
        .with_children(|body| {
            label_with_font(body,LabelKind::Actor,&theme,country_font.clone());
            label_with_font(body,LabelKind::Summary,&theme,country_font);
            text(body,"Convert raw manpower 1:1 into one chosen reserve. No reverse conversion.",&theme);
            label(body,LabelKind::Quantity,&theme);
            controls(body,&theme,&[(Action::Quantity(1),"1"),(Action::Quantity(10),"10"),(Action::Quantity(100),"100"),(Action::Quantity(1000),"1,000")]);
            controls(body,&theme,&[(Action::Convert(PersonnelCategory::Regular),"To regular"),(Action::Convert(PersonnelCategory::Nco),"To NCO"),(Action::Convert(PersonnelCategory::Officer),"To officer")]);
            label(body,LabelKind::Auto,&theme);
            controls(body,&theme,&[(Action::Auto,"Toggle automatic conversion")]);
            label(body,LabelKind::Replacement,&theme);
            controls(body,&theme,&[(Action::Replacements,"Toggle selected unit replacements")]);
            label(body,LabelKind::Feedback,&theme);
            text(body,"Sandbox control: switches the local actor, clears selection and pending commands. Ownership remains authoritative.",&theme);
            controls(body,&theme,&[(Action::Switch(FactionId::SideA),"Sandbox: control A"),(Action::Switch(FactionId::SideB),"Sandbox: control B")]);
            controls(body,&theme,&[(Action::Back,"Back to organisation")]);
        });
    commands.spawn((Name::new("Independent headquarters assignment"), HudPanel::Assignment, UiPointerSurface,
        Node { display: Display::None, flex_direction: FlexDirection::Column, padding: UiRect::all(px(10.)),
            row_gap: px(6.), overflow: Overflow::scroll_y(), ..default() }, ScrollPosition::default(),
        Visibility::Hidden, BackgroundColor(theme.panel_background), GlobalZIndex(30)))
        .with_children(|body| {
            text(body,"INDEPENDENT HEADQUARTERS",&theme);
            text(body,"Live friendly HQs without higher operational command. Intentional roots and retained independents are excluded.",&theme);
            label(body,LabelKind::Search,&theme);
            controls(body,&theme,&[(Action::Search,"Search / edit filter"),(Action::Previous,"Previous"),(Action::Next,"Next")]);
            label(body,LabelKind::Page,&theme);
            for slot in 0..PAGE_SIZE {
                body.spawn((Row(slot), Node { flex_direction: FlexDirection::Column, row_gap: px(3.), padding: UiRect::all(px(5.)), flex_shrink: 0., ..default() }, BackgroundColor(theme.row_alternate)))
                    .with_children(|row| {
                        label(row,LabelKind::Row(slot),&theme);
                        controls(row,&theme,&[(Action::Locate(slot),"Locate"),(Action::Inspect(slot),"Inspect"),(Action::Choose(slot),"Assign...")]);
                    });
            }
            label(body,LabelKind::ParentPage,&theme);
            controls(body,&theme,&[(Action::ParentPrevious,"Parents: previous"),(Action::ParentNext,"Parents: next"),(Action::Keep,"Keep independent")]);
            for slot in 0..PAGE_SIZE {
                body.spawn((ParentRow(slot), Button, Action::Parent(slot), UiButtonEnabled(false), Node { padding: UiRect::all(px(5.)), flex_shrink: 0., ..default() }, BackgroundColor(theme.button_normal)))
                    .with_children(|row| label(row,LabelKind::Parent(slot),&theme));
            }
            label(body,LabelKind::Feedback,&theme);
            controls(body,&theme,&[(Action::Back,"Back to organisation")]);
        });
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
            Text::new("Commanders and command links"),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(theme.text),
        ));
}

/// Named command links occupy the ordinary command dock's detail body.
fn spawn_inspector_links(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    portrait: Option<&Handle<Image>>,
) {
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
            text(body, "COMMAND", theme);
            controls(
                body,
                theme,
                &[(Action::BackInspector, "Back to inspection")],
            );
            let mut placeholder = body.spawn((
                Name::new(OFFICER_PORTRAIT_ASSET),
                Node {
                    width: px(42.),
                    height: px(48.),
                    flex_shrink: 0.,
                    ..default()
                },
                BackgroundColor(Color::BLACK),
            ));
            if let Some(portrait) = portrait {
                placeholder.insert(ImageNode::new(portrait.clone()));
            }
            label(body, LabelKind::Command, theme);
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
fn inspect(world: &mut World, id: FormationId) {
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
fn locate(world: &mut World, id: FormationId) {
    let position = world
        .resource::<SimulationResource>()
        .state()
        .oob()
        .formation(id)
        .and_then(ech_sim::FormationRecord::hq_unit)
        .and_then(|unit| world.resource::<SimulationResource>().unit(unit))
        .filter(|unit| unit.is_on_map())
        .map(ech_sim::Unit::position);
    if let Some(coord) = position {
        let ground = crate::map_layout::micro_hex_center_xz(coord);
        let height = world
            .resource::<SimulationResource>()
            .tile(coord)
            .map_or(0., |tile| {
                crate::terrain::elevation_to_world_height(tile.elevation())
            });
        world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
            Some(Vec3::new(ground.x, height, ground.y));
    }
}
fn candidate(ui: &PersonnelUi, slot: usize) -> Option<FormationId> {
    ui.candidates
        .get(ui.page * PAGE_SIZE + slot)
        .map(|row| row.0)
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
    if !world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Escape)
        || crate::session::menu_visible(world)
    {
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
    world.resource_mut::<PersonnelUi>().feedback =
        "Command queued; live admission runs at the next simulation boundary.".into();
}

pub(crate) fn interact(world: &mut World) {
    if crate::session::menu_visible(world) {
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
        world.resource_mut::<PersonnelUi>().displayed = None;
        let actor = world
            .resource::<SimulationResource>()
            .player_faction()
            .unwrap_or(FactionId::SideA);
        match action {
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
            Action::Previous => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.page = ui.page.saturating_sub(1);
            }
            Action::Next => {
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.page = (ui.page + 1).min(ui.candidates.len().saturating_sub(1) / PAGE_SIZE);
            }
            Action::Inspect(slot) => {
                let id = candidate(world.resource::<PersonnelUi>(), slot);
                if let Some(id) = id {
                    inspect(world, id);
                }
            }
            Action::Locate(slot) => {
                let id = candidate(world.resource::<PersonnelUi>(), slot);
                if let Some(id) = id {
                    locate(world, id);
                }
            }
            Action::Choose(slot) => {
                let id = candidate(world.resource::<PersonnelUi>(), slot);
                let mut ui = world.resource_mut::<PersonnelUi>();
                ui.chosen = id;
                ui.parent_page = 0;
                ui.stamp = None;
            }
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
                    let expected_membership_revision = ui.stamp.as_ref().map_or(0, |stamp| stamp.4);
                    queued(
                        world,
                        GameCommand::AssignFormation {
                            issuing_faction: actor,
                            formation,
                            parent,
                            expected_membership_revision,
                        },
                    );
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
fn command_feedback(result: &ech_sim::CommandResult) -> String {
    match result {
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
        ech_sim::CommandResult::CommandAssignment(ech_sim::CommandAssignmentResult::Assigned {
            formation,
            parent,
        }) => format!("Formation {formation} now reports operationally to {parent}."),
        ech_sim::CommandResult::CommandAssignment(
            ech_sim::CommandAssignmentResult::IndependenceRetained { .. },
        ) => "Independent command retained; the HQ alert is cleared.".into(),
        _ => "Command completed.".into(),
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
                "{}: {} {} | age {}\nPersonnel container {} | {:?}",
                officer.billet.label(),
                officer.rank.label(),
                officer.name,
                officer.age(state.clock().calendar()),
                officer.container,
                officer.status
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn country_summary(state: &ech_sim::GameState, owner: CountryId) -> String {
    let Some(country) = state.country(owner) else {
        return "Country data unavailable.".into();
    };
    let mut sections = Vec::new();
    if let Some(pools) = state.country_personnel_pools(owner) {
        let deployed = state.country_personnel_summary(owner);
        sections.push(format!(
            "Raw manpower {}\nRegular reserve {}\nNCO reserve {}\nOfficer reserve {}\n\nDeployed / Required\nRegular {} / {}\nNCO {} / {}\nOfficer {} / {}\nRecorded personnel losses {}",
            pools.raw, pools.regular, pools.ncos, pools.officers,
            deployed.actual.regular, deployed.authorised.regular,
            deployed.actual.ncos, deployed.authorised.ncos,
            deployed.actual.officers, deployed.authorised.officers,
            state.country_personnel_losses(owner),
        ));
    } else {
        sections.push("Personnel accounting is disabled in this scenario.".into());
    }
    if state.national_supply_enabled() {
        let reserve = country.national_supply;
        let status = if reserve == 0 { " (exhausted)" } else { "" };
        sections.push(format!("National supply reserve {reserve}{status}"));
    } else {
        sections.push(format!(
            "National supply reserve {} · national backing disabled",
            country.national_supply
        ));
    }
    sections.push(format!(
        "Factory capacity — production not implemented.\nCivilian {} · Military {}",
        country.civilian_factories, country.military_factories
    ));
    sections.join("\n\n")
}

fn update(world: &mut World) {
    let label_entities = world
        .query::<(Entity, &Label)>()
        .iter(world)
        .map(|(entity, label)| (entity, label.0))
        .collect::<Vec<_>>();
    let Some(simulation) = world.get_resource::<SimulationResource>() else {
        return;
    };
    let actor = simulation.player_faction().unwrap_or(FactionId::SideA);
    let owner = simulation.controlled_country();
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
    let stamp = {
        let ui = world.resource::<PersonnelUi>();
        (
            actor,
            revisions.0,
            revisions.1,
            revisions.2,
            revisions.3,
            state.battle_group_revision(),
            ui.search.clone(),
            ui.chosen,
        )
    };
    let counts = state.independent_hq_counts(actor);
    if assignment_visible && world.resource::<PersonnelUi>().stamp.as_ref() != Some(&stamp) {
        let alert = state.independent_hq_alert(actor);
        let ready = alert.ready.len();
        let blocked = alert.no_legal_parent.len();
        let filter = stamp.6.to_lowercase();
        let mut candidates = alert
            .ready
            .into_iter()
            .map(|id| (id, true))
            .chain(alert.no_legal_parent.into_iter().map(|id| (id, false)))
            .filter(|(id, _)| {
                filter.is_empty()
                    || state
                        .oob()
                        .formation(*id)
                        .is_some_and(|f| f.technical_label().to_lowercase().contains(&filter))
            })
            .collect::<Vec<_>>();
        candidates.sort_by_key(|r| r.0);
        let parents = stamp
            .7
            .map_or_else(Vec::new, |id| state.eligible_command_parents(actor, id));
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.ready = ready;
        ui.blocked = blocked;
        ui.candidates = candidates;
        ui.parents = parents;
        ui.page = ui
            .page
            .min(ui.candidates.len().saturating_sub(1) / PAGE_SIZE);
        ui.parent_page = ui
            .parent_page
            .min(ui.parents.len().saturating_sub(1) / PAGE_SIZE);
        ui.stamp = Some(stamp);
    }
    {
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.ready = counts.0;
        ui.blocked = counts.1;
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
                )) => format!("Assignment rejected: {reason}"),
                Ok(result) => command_feedback(result),
                Err(_) => {
                    "Command rejected: the controlled actor cannot issue this command.".into()
                }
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
    let display_stamp = (
        actor,
        [
            revisions.0,
            revisions.1,
            revisions.2,
            revisions.3,
            world
                .resource::<SimulationResource>()
                .state()
                .supply_revision(),
            world
                .resource::<SimulationResource>()
                .state()
                .combat_revision(),
            world
                .resource::<SimulationResource>()
                .state()
                .unit_state_revision(),
            world
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value(),
            world
                .resource::<SimulationResource>()
                .state()
                .battle_group_revision(),
        ],
        unit,
        selected,
        [
            personnel_visible,
            assignment_visible,
            inspector_visible,
            command_visible,
        ],
        {
            let calendar = world.resource::<SimulationResource>().clock().calendar();
            (calendar.year(), calendar.month(), calendar.day())
        },
    );
    if world.resource::<PersonnelUi>().displayed == Some(display_stamp) {
        return;
    }
    {
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.displayed = Some(display_stamp);
        ui.render_builds = ui.render_builds.saturating_add(1);
    }
    let state = world.resource::<SimulationResource>().state();
    let ui = world.resource::<PersonnelUi>();
    let top_hq = format!("HQ {} | blocked {}", ui.ready, ui.blocked);
    let personnel_label = if state.national_supply_enabled() {
        format!("{actor}: Country")
    } else {
        format!("{actor}: Personnel")
    };
    let summary = if personnel_visible {
        country_summary(state, owner)
    } else {
        String::new()
    };
    let command = if command_visible {
        selected.map_or_else(String::new, |id| commander_text(state, id))
    } else {
        String::new()
    };
    let label_for = |kind: &LabelKind| -> String {
        let formation_name = |id: FormationId| {
            state.oob().formation(id).map_or_else(
                || "Unavailable".into(),
                |f| format!("{} [{id}]", f.technical_label()),
            )
        };
        match kind {
            LabelKind::Actor=>state.country(owner).map_or_else(||format!("Side {actor}"), |country| format!("{} · Side {actor}", country.name)),LabelKind::Summary=>summary.clone(),LabelKind::Feedback=>ui.feedback.clone(),
            LabelKind::Quantity=>format!("Conversion quantity: {}",ui.quantity.max(1)),LabelKind::Auto=>format!("Automatic conversion: {}",if state.country_automatic_conversion(owner){"ON - eligible delivery demand only"}else{"OFF"}),
            LabelKind::Replacement=>unit.map_or_else(||"Select a visible unit to inspect replacement status.".into(),|id| {
                if state.unit_country(id) == Some(owner) { personnel_text(state,id) }
                else { "Replacement details belong to another country.".into() }
            }),
            LabelKind::Search=>format!("Search: {}{}",ui.search,if ui.searching{" | typing; Enter/Esc finishes"}else{""}),
            LabelKind::Page=>format!("{} ready | {} no legal parent | {} matching | page {}/{}",ui.ready,ui.blocked,ui.candidates.len(),ui.page+1,ui.candidates.len().div_ceil(PAGE_SIZE).max(1)),
            LabelKind::Row(slot)=>candidate(ui,*slot).map_or_else(String::new,|id|{let f=state.oob().formation(id);let staffing=state.formation_personnel_summary(id).map_or_else(||"staffing unavailable".into(),|s|format!("R {} / {} | N {} / {} | O {} / {}",s.actual.regular,s.authorised.regular,s.actual.ncos,s.authorised.ncos,s.actual.officers,s.authorised.officers));format!("{}\n{} | {}\n{}\n{}",formation_name(id),f.map_or("Unavailable",|f|f.kind().technical_label()),state.commander_for_formation(id).map_or("Vacant commander",|o|o.name.as_str()),staffing,if ui.candidates.get(ui.page*PAGE_SIZE+slot).is_some_and(|row|row.1) {"Ready to assign"}else{"No currently legal parent. Requires a live compatible same-side HQ with capacity; pending assignments and battle groups can block attachment."})}),
            LabelKind::ParentPage=>ui.chosen.map_or_else(||"Choose Assign on a formation to list legal parents.".into(),|id|format!("Assign {}\n{} legal parents | page {} / {}",formation_name(id),ui.parents.len(),ui.parent_page+1,ui.parents.len().div_ceil(PAGE_SIZE).max(1))),
            LabelKind::Parent(slot)=>ui.parents.get(ui.parent_page*PAGE_SIZE+slot).map_or_else(String::new,|id|format!("Assign to {}",formation_name(*id))),
            LabelKind::Command=>command.clone(),LabelKind::Link=>selected.map_or_else(String::new,|id|{let organic=state.oob().administrative_parent(id).map(ech_sim::FormationRecord::id);format!("Reports to (operational): {}\nOrganic parent: {}\nCommands {} direct formations",ui.superior.map_or_else(||"Independent / top-level".into(),formation_name),organic.map_or_else(||"None".into(),formation_name),ui.children.len())}),
            LabelKind::Child(slot)=>ui.children.get(ui.children_page*PAGE_SIZE+slot).map_or_else(String::new,|id|format!("Commands: {}",formation_name(*id))),
        }
    };
    let replacements_available = world
        .resource::<MapSelection>()
        .selected_unit()
        .is_some_and(|id| {
            state.unit_country(id) == Some(owner) && state.unit_personnel_status(id).is_some()
        });
    let personnel_available = state.country_personnel_pools(owner).is_some();
    let sandbox = crate::session::sandbox_control_allowed(world);
    let mut labels = Vec::new();
    for (entity, kind) in label_entities {
        let visible = matches!(
            kind,
            LabelKind::Command | LabelKind::Link | LabelKind::Child(_)
        ) && command_visible
            || matches!(
                kind,
                LabelKind::Search
                    | LabelKind::Page
                    | LabelKind::Row(_)
                    | LabelKind::ParentPage
                    | LabelKind::Parent(_)
            ) && assignment_visible
            || matches!(
                kind,
                LabelKind::Actor
                    | LabelKind::Summary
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
    let chosen = ui.chosen.is_some();
    for (entity, value) in labels {
        if let Some(mut text) = world.get_mut::<Text>(entity)
            && text.0 != value
        {
            text.0 = value;
        }
    }
    for (marker, mut text) in world.query::<(&TopLabel, &mut Text)>().iter_mut(world) {
        let value = if marker.0 == HudDetails::Assignment {
            top_hq.as_str()
        } else {
            personnel_label.as_str()
        };
        if text.0 != value {
            text.0 = value.into();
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
    for (action, mut enabled, mut node) in world
        .query::<(&Action, &mut UiButtonEnabled, &mut Node)>()
        .iter_mut(world)
    {
        enabled.0 = match action {
            Action::Convert(_) | Action::Auto => personnel_available,
            Action::Replacements => replacements_available,
            Action::Keep => chosen,
            Action::Parent(slot) => *slot < parent_count,
            Action::Superior => superior,
            Action::Child(slot) => *slot < child_count,
            Action::Inspect(slot) | Action::Locate(slot) | Action::Choose(slot) => {
                *slot < row_count
            }
            Action::Switch(_) => sandbox,
            Action::OpenCommand => selected.is_some(),
            _ => true,
        };
        if matches!(action, Action::Child(_)) {
            node.display = if enabled.0 {
                Display::Flex
            } else {
                Display::None
            };
        }
        if matches!(action, Action::Switch(_)) {
            node.display = if sandbox {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}
