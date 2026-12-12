//! Bottom-centre commander shelf. Only retained UI entities and stable IDs
//! live here. Selection, formation creation and frontline tools use the same
//! adapters as the OOB, organisation window and contextual toolbar.
mod model;
#[cfg(test)]
mod tests;

use crate::{
    combat::CombatVisibilityPolicy,
    hierarchy_input::HierarchyAction,
    hud::{HudLayout, HudPanel},
    operational_ui::{FormationSelection, InspectorState},
    personnel_ui::OfficerPortrait,
    selection::{MapSelection, SelectionContext},
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_button::{UiButton as Button, UiInteraction as Interaction},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiPointerSurface, UiScaleContext},
};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::FormationId;
use model::{Structure, Tree};

const HEIGHT: f32 = 118.;
const BAR_HEIGHT: f32 = 26.;
const CARD_HEIGHT: f32 = 78.;
const GAP: f32 = 4.;
const CREATE_WIDTH: f32 = 76.;
const CREATE_SPACE: f32 = 2. * (CREATE_WIDTH + GAP) + 8.;
// Allow the 23-character compact condition line, shared portrait and
// keyboard focus border to fit at the narrowest paginated slot.
const CARD_SLOT: f32 = 232.;
const MAX_CARDS: usize = 5;
const MIN_WIDTH: f32 = 430.;

pub(crate) struct CorpsCommandCardsPlugin;

impl Plugin for CorpsCommandCardsPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<CorpsCommandCardCache>()
            .init_session_resource::<CorpsCommandCardPointerCapture>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (capture_pointer, interact, sync_tree)
                    .chain()
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied),
            )
            .add_session_systems(
                Update,
                (render, update_cards).chain().after(crate::hud::HudApplied),
            );
    }
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct CorpsCommandCardPointerCapture {
    active: bool,
    held: bool,
}

impl CorpsCommandCardPointerCapture {
    pub(crate) const fn blocks_map_pointer(&self) -> bool {
        self.active
    }

    fn update(&mut self, over: bool, pressed: bool, held: bool) {
        self.held |= over && pressed;
        self.active = over || self.held;
        self.held &= held;
    }
}

#[derive(Component)]
struct Shelf;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    All,
    Select(FormationId),
    Orders(FormationId),
    Open(Option<HierarchyAction>),
    Previous,
    Next,
    Collapse,
}

#[derive(Component)]
struct CardLabel {
    id: FormationId,
    facts: Option<model::Facts>,
}

#[derive(PartialEq)]
struct Page {
    width: f32,
    focus: Option<FormationId>,
    cards: Vec<FormationId>,
    page: usize,
    pages: usize,
    orders: Option<bool>,
    collapsed: bool,
}

#[derive(Default, Resource)]
pub(crate) struct CorpsCommandCardCache {
    tree: Tree,
    structure: Option<Structure>,
    selection_revision: Option<u64>,
    focus: Option<FormationId>,
    level: Vec<FormationId>,
    page: usize,
    collapsed: bool,
    pressed: Option<(Entity, FormationId, bool)>,
    displayed: Option<Page>,
    #[cfg(test)]
    builds: usize,
}

impl CorpsCommandCardCache {
    pub(crate) fn desired_cards(&self) -> usize {
        self.level.len()
    }

    pub(crate) fn collapsed(&self) -> bool {
        self.collapsed
    }

    fn show(&mut self, id: Option<FormationId>, selected: &FormationSelection) {
        self.page = 0;
        self.focus = id.filter(|id| self.tree.branches.contains_key(id));
        self.level.clear();
        if let Some(id) = self.focus {
            self.level.push(id);
            if let Some(branch) = self.tree.branches.get(&id) {
                self.level.extend_from_slice(&branch.children);
            }
        } else {
            self.level.extend_from_slice(&self.tree.roots);
            // A group selected through the OOB/notification remains visible
            // even when it contains independent lower formations.
            if selected.iter().len() > 1 {
                for id in selected.iter() {
                    if self.tree.branches.contains_key(&id) && !self.level.contains(&id) {
                        self.level.push(id);
                    }
                }
            }
        }
    }

    fn refresh(
        &mut self,
        sim: &SimulationResource,
        selection: &FormationSelection,
        visibility: CombatVisibilityPolicy,
    ) {
        let structure = Structure::current(sim, visibility);
        let new_tree = self.structure != Some(structure);
        if new_tree {
            self.structure = Some(structure);
            self.tree = Tree::build(sim.state(), structure);
            self.displayed = None;
            self.pressed = None;
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        if new_tree || self.selection_revision != Some(selection.revision()) {
            self.selection_revision = Some(selection.revision());
            let focus = selection.selected().filter(|_| selection.iter().len() == 1);
            self.show(focus, selection);
        }
    }

    fn visible_page(&mut self, width: f32, sim: &SimulationResource) -> Page {
        let capacity = (((width - CREATE_SPACE) / CARD_SLOT).floor() as usize).clamp(1, MAX_CARDS);
        let pages = self.level.len().div_ceil(capacity).max(1);
        self.page = self.page.min(pages - 1);
        let orders = self.focus.and_then(|id| {
            let state = sim.state();
            let line = state.front_line_order_for_formation(id).is_some();
            (line
                || state
                    .oob()
                    .formation(id)
                    .is_some_and(crate::frontline::formation_is_eligible))
            .then_some(line)
        });
        let collapsed = self.collapsed || width < MIN_WIDTH;
        Page {
            width,
            focus: self.focus,
            cards: if collapsed {
                Vec::new()
            } else {
                self.level
                    .iter()
                    .skip(self.page * capacity)
                    .take(capacity)
                    .copied()
                    .collect()
            },
            page: self.page,
            pages,
            orders,
            collapsed,
        }
    }
}

/// Shared drawing and hit rectangle. Keep the feedback strip and dock clear,
/// including when the dock is closed or the UI scale changes mid-session.
pub(crate) fn shelf_rect(
    size: Vec2,
    map_left: f32,
    feedback_height: f32,
    collapsed: bool,
    desired_cards: usize,
) -> Option<Rect> {
    let available = size.x - map_left - 8.;
    let bottom = size.y - feedback_height - 8.;
    if available < 106. || bottom < 180. {
        return None;
    }
    let (width, height) = if available < MIN_WIDTH {
        (106., BAR_HEIGHT + 8.)
    } else if collapsed {
        (206., BAR_HEIGHT + 8.)
    } else {
        (
            (CREATE_SPACE + desired_cards.min(MAX_CARDS) as f32 * CARD_SLOT)
                .clamp(MIN_WIDTH, available),
            HEIGHT,
        )
    };
    let left = map_left + (available - width) * 0.5;
    Some(Rect::new(left, bottom - height, left + width, bottom))
}

fn setup(mut commands: Commands, theme: Res<OperationalUiTheme>) {
    commands.spawn((
        Name::new("Commander shelf"),
        Shelf,
        HudPanel::CommandCards,
        UiPointerSurface,
        GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(4)),
            row_gap: px(GAP),
            overflow: Overflow::clip(),
            ..default()
        },
        Visibility::Hidden,
        BackgroundColor(theme.panel_background),
    ));
}

fn capture_pointer(
    hud: Res<HudLayout>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<bevy::ui::UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut capture: ResMut<CorpsCommandCardPointerCapture>,
) {
    let over = windows.single().ok().is_some_and(|window| {
        let scale = UiScaleContext::from_window(window, ui_scale.0);
        hud.rect(HudPanel::CommandCards).is_some_and(|rect| {
            scale
                .cursor_to_ui(window.cursor_position())
                .is_some_and(|cursor| rect.contains(cursor))
        })
    });
    capture.update(
        over,
        mouse.get_just_pressed().next().is_some(),
        mouse.get_pressed().next().is_some(),
    );
}

#[allow(clippy::too_many_arguments)]
fn interact(
    mut commands: Commands,
    buttons: Query<(Entity, Ref<Interaction>, &Action)>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    sim: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    mut cache: ResMut<CorpsCommandCardCache>,
    mut selection: ResMut<MapSelection>,
    mut inspector: ResMut<InspectorState>,
    mut context: SelectionContext,
    mut hud: ResMut<HudLayout>,
) {
    let current = Structure::current(&sim, *policy);
    if !hud.visible(HudPanel::CommandCards)
        || cache.structure != Some(current)
        || keys.just_pressed(KeyCode::Escape)
        || mouse.just_pressed(MouseButton::Right)
    {
        cache.pressed = None;
        return;
    }
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let mut clicked = None;
    if mouse.just_released(MouseButton::Left) {
        // A drag off a card, a repaged slot or a replaced session must
        // never select a different formation on release.
        if let Some((entity, id, toggle)) = cache.pressed.take()
            && let Ok((_, interaction, action)) = buttons.get(entity)
            && *interaction == Interaction::Hovered
            && *action == Action::Select(id)
        {
            clicked = Some((*action, toggle));
        }
    } else if !mouse.pressed(MouseButton::Left) {
        cache.pressed = None;
    }
    for (entity, interaction, action) in &buttons {
        if interaction.is_changed() && *interaction == Interaction::Pressed {
            if let Action::Select(id) = action
                && mouse.just_pressed(MouseButton::Left)
            {
                cache.pressed = Some((entity, *id, ctrl));
            } else {
                clicked = Some((*action, ctrl));
            }
            break;
        }
    }
    let Some((action, toggle)) = clicked else {
        return;
    };
    match action {
        Action::Collapse => cache.collapsed = !cache.collapsed,
        Action::All => {
            if let Some(selected) = context.formations.as_deref() {
                cache.show(None, selected);
            }
        }
        Action::Previous => cache.page = cache.page.saturating_sub(1),
        Action::Next => cache.page = cache.page.saturating_add(1),
        Action::Open(intent) => {
            commands.queue(move |world: &mut World| {
                crate::personnel_ui::open_organisation(world, intent)
            });
        }
        Action::Select(id) => {
            if current.admits(sim.state(), id)
                && context.select_explicit_formation(
                    id,
                    &sim,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    toggle,
                )
            {
                hud.open_details(crate::hud::HudDetails::Selection);
                cache.selection_revision = None;
            }
        }
        Action::Orders(id) => {
            if current.admits(sim.state(), id)
                && context
                    .formations
                    .as_deref()
                    .is_some_and(|f| f.selected() == Some(id) && f.iter().len() == 1)
                && let (Some(front), Some(toolbar), Some(tool)) = (
                    context.front_line.as_deref_mut(),
                    context.toolbar.as_deref_mut(),
                    context.map_tool.as_deref_mut(),
                )
                && crate::toolbar::activate_formation_front_line(
                    sim.state(),
                    id,
                    front,
                    toolbar,
                    tool,
                )
            {
                hud.open_details(crate::hud::HudDetails::Selection);
            }
        }
    }
}

fn sync_tree(
    sim: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    selection: Res<FormationSelection>,
    mut cache: ResMut<CorpsCommandCardCache>,
) {
    cache.refresh(&sim, &selection, *policy);
}

fn row(height: f32) -> Node {
    Node {
        width: percent(100.),
        height: px(height),
        flex_shrink: 0.,
        column_gap: px(GAP),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..default()
    }
}

fn label(text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextLayout::no_wrap(),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn button(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    action: Action,
    text: &str,
    width: f32,
    height: f32,
) {
    parent
        .spawn((
            Name::new(format!("Commander shelf {text}")),
            Button,
            action,
            UiButtonEnabled(true),
            Node {
                width: px(width),
                height: px(height),
                flex_shrink: 0.,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_child((
            Text::new(text),
            TextLayout::no_wrap().with_justify(Justify::Center),
            TextFont {
                font_size: FontSize::Px(13.),
                ..default()
            },
            TextColor(if matches!(action, Action::Open(Some(_))) {
                theme.accent
            } else {
                theme.text
            }),
        ));
}

fn header(
    bar: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    state: &ech_sim::GameState,
    tree: &Tree,
    page: &Page,
) {
    let control = |bar: &mut ChildSpawnerCommands, action, text: &str, width| {
        button(bar, theme, action, text, width, BAR_HEIGHT);
    };
    if page.collapsed {
        if page.width >= 196. {
            control(bar, Action::Collapse, "Commands", 98.);
        }
        control(bar, Action::Open(None), "Organise", 88.);
        return;
    }
    control(bar, Action::All, "All", 36.);
    let pages = page.pages > 1;
    let room = page.width
        - 194.
        - if pages { 108. } else { 0. }
        - if page.orders.is_some() { 92. } else { 0. };
    if let Some(id) = page.focus {
        let path = tree.path(id);
        let count = path.len().min((room / 87.).floor().max(1.) as usize);
        let span = (room / count as f32).min(164.);
        for &part in path.iter().skip(path.len() - count) {
            let name = model::fit(
                &model::short_name(state, part),
                ((span - 22.) / 7.).max(8.) as usize,
            );
            control(bar, Action::Select(part), &format!("> {name}"), span - GAP);
        }
    } else {
        bar.spawn(label("COMMANDS", 13., theme.accent));
    }
    bar.spawn(Node {
        flex_grow: 1.,
        ..default()
    });
    if pages {
        control(bar, Action::Previous, "<", 28.);
        bar.spawn(label(
            &format!("{}/{}", page.page + 1, page.pages),
            12.,
            theme.text,
        ));
        control(bar, Action::Next, ">", 28.);
    }
    if let (Some(id), Some(existing)) = (page.focus, page.orders) {
        control(
            bar,
            Action::Orders(id),
            if existing { "Orders" } else { "Draw front" },
            86.,
        );
    }
    control(bar, Action::Open(None), "Organise", 76.);
    control(bar, Action::Collapse, "Hide", 46.);
}

fn card(
    body: &mut ChildSpawnerCommands,
    state: &ech_sim::GameState,
    theme: &OperationalUiTheme,
    portrait: Option<&Handle<Image>>,
    id: FormationId,
    width: f32,
) {
    let Some(record) = state.oob().formation(id) else {
        return;
    };
    let mark = crate::units::formation_echelon_marker(record.kind())
        .unwrap_or(record.kind().technical_label());
    body.spawn((
        Name::new(format!("{} command card", record.technical_label())),
        Button,
        Action::Select(id),
        UiButtonEnabled(true),
        Node {
            width: px(width),
            height: px(CARD_HEIGHT),
            flex_shrink: 0.,
            padding: UiRect::all(px(4.)),
            column_gap: px(6.),
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(theme.button_normal),
    ))
    .with_children(|card| {
        card.spawn(Node {
            width: px(34.),
            flex_shrink: 0.,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(2.),
            ..default()
        })
        .with_children(|picture| {
            let mut image = picture.spawn((
                Name::new(crate::personnel_ui::OFFICER_PORTRAIT_ASSET),
                Node {
                    width: px(34.),
                    height: px(44.),
                    ..default()
                },
                BackgroundColor(Color::BLACK),
            ));
            if let Some(handle) = portrait {
                image.insert(ImageNode::new(handle.clone()));
            }
            picture.spawn(label(mark, 12., theme.accent));
        });
        card.spawn((CardLabel { id, facts: None }, label("", 12., theme.text)));
    });
}

#[allow(clippy::too_many_arguments)]
fn render(
    mut commands: Commands,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    sim: Res<SimulationResource>,
    portrait: Option<Res<OfficerPortrait>>,
    mut cache: ResMut<CorpsCommandCardCache>,
    shelf: Query<Entity, With<Shelf>>,
) {
    let (Some(rect), Ok(root)) = (hud.rect(HudPanel::CommandCards), shelf.single()) else {
        if cache.displayed.take().is_some() {
            cache.pressed = None;
            if let Ok(root) = shelf.single() {
                commands.entity(root).despawn_children();
            }
        }
        return;
    };
    let page = cache.visible_page(rect.width(), &sim);
    if cache.displayed.as_ref() == Some(&page) {
        return;
    }
    cache.pressed = None;
    commands
        .entity(root)
        .despawn_children()
        .with_children(|track| {
            track
                .spawn(row(BAR_HEIGHT))
                .with_children(|bar| header(bar, &theme, sim.state(), &cache.tree, &page));
            if !page.collapsed {
                track.spawn(row(CARD_HEIGHT)).with_children(|body| {
                    for (action, name) in [
                        (HierarchyAction::FormArmy, "XXXX\n+\nNew Army"),
                        (HierarchyAction::CreateCorps, "XXX\n+\nNew Corps"),
                    ] {
                        button(
                            body,
                            &theme,
                            Action::Open(Some(action)),
                            name,
                            CREATE_WIDTH,
                            CARD_HEIGHT,
                        );
                    }
                    if page.cards.is_empty() {
                        body.spawn(label(
                            "Choose independent formations\nto create a Corps or form an Army.",
                            13.,
                            theme.accent,
                        ));
                    } else {
                        let width =
                            ((page.width - CREATE_SPACE) / page.cards.len() as f32).min(274.) - GAP;
                        for &id in &page.cards {
                            card(
                                body,
                                sim.state(),
                                &theme,
                                portrait.as_deref().and_then(|p| p.0.as_ref()),
                                id,
                                width,
                            );
                        }
                    }
                });
            }
        });
    cache.displayed = Some(page);
}

fn update_cards(
    cache: Res<CorpsCommandCardCache>,
    sim: Res<SimulationResource>,
    theme: Res<OperationalUiTheme>,
    selection: Res<FormationSelection>,
    changes: Option<Res<crate::simulation::PresentationInvalidations>>,
    mut labels: Query<(&mut CardLabel, &mut Text)>,
    mut buttons: Query<(&Action, Ref<Interaction>, &mut BackgroundColor)>,
) {
    for (mut card, mut text) in &mut labels {
        let Some(branch) = cache.tree.branches.get(&card.id) else {
            continue;
        };
        let affected = changes
            .as_deref()
            .map_or(sim.is_changed(), |c| branch.affected(c));
        if !affected && !text.is_added() && !sim.is_changed() {
            continue;
        }
        let facts = model::Facts::read(sim.state(), card.id);
        if affected || card.facts.as_ref() != Some(&facts) {
            text.set_if_neq(Text::new(branch.text(sim.state(), card.id, &facts)));
            card.facts = Some(facts);
        }
    }
    for (action, interaction, mut background) in &mut buttons {
        if interaction.is_changed() || selection.is_changed() || theme.is_changed() {
            let selected = matches!(action, Action::Select(id) if selection.contains(*id));
            background.set_if_neq(BackgroundColor(theme.button_color(
                *interaction,
                true,
                selected,
            )));
        }
    }
}
