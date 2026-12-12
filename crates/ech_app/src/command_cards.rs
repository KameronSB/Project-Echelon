//! Bottom-centre commander shelf. Only retained UI entities and stable IDs
//! live here. Selection, formation creation and frontline tools use the same
//! adapters as the OOB, organisation window and contextual toolbar.
mod assignment;
mod model;
pub(crate) use assignment::{card_at_point, card_entity};
#[cfg(test)]
mod tests;

use crate::{
    combat::CombatVisibilityPolicy,
    hierarchy_input::HierarchyAction,
    hud::{HudLayout, HudPanel},
    operational_ui::{FormationSelection, InspectorState},
    personnel_ui::CommandCondition,
    selection::{MapSelection, SelectionContext, SelectionModifiers},
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_button::{UiButton as Button, UiInteraction as Interaction},
    ui_theme::widgets::{fill, meter, portrait},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiPointerSurface, UiScaleContext},
};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::FormationId;
pub(crate) use model::operation_status;
use model::{Structure, Tree};

const BAR_HEIGHT: f32 = 28.;
const CARD_HEIGHT: f32 = 98.;
const GAP: f32 = 6.;
const CREATE_WIDTH: f32 = 115.;
const CREATE_SPACE: f32 = CREATE_WIDTH + GAP + 10.;
const CARD_SLOT: f32 = 264.;
const MAX_CARDS: usize = 5;
const MIN_WIDTH: f32 = 402.;
const HEIGHT: f32 = BAR_HEIGHT + CARD_HEIGHT + GAP + 10.;
const EMPTY_HEIGHT: f32 = BAR_HEIGHT + 36. + GAP + 10.;

pub(crate) struct CorpsCommandCardsPlugin;

impl Plugin for CorpsCommandCardsPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<CorpsCommandCardCache>()
            .init_session_resource::<CorpsCommandCardPointerCapture>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (capture_pointer, assignment::route, interact, sync_tree)
                    .chain()
                    .after(crate::clock::AuthoritativeTick)
                    .before(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied),
            )
            .add_session_systems(
                Update,
                (render, update_cards, show_card_tip)
                    .chain()
                    .after(crate::hud::HudApplied),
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
    Open(Option<HierarchyAction>),
    Previous,
    Next,
    Collapse,
}

#[derive(Component)]
struct CardLabel {
    id: FormationId,
    facts: Option<model::Facts>,
    condition: Option<CommandCondition>,
    title: Entity,
    commander: Entity,
    count: Entity,
    status: Entity,
    warnings: Entity,
    strength: (Entity, Entity),
    organisation: (Entity, Entity),
    selected: bool,
    assignment: Option<Result<String, String>>,
}

#[derive(PartialEq)]
struct Page {
    width: f32,
    focus: Option<FormationId>,
    cards: Vec<FormationId>,
    selected_count: usize,
    page: usize,
    pages: usize,
    collapsed: bool,
}

#[derive(Default, Resource)]
pub(crate) struct CorpsCommandCardCache {
    tree: Tree,
    structure: Option<Structure>,
    selection_revision: Option<u64>,
    physical: Option<FormationId>,
    selected_count: usize,
    range_anchor: Option<FormationId>,
    focus: Option<FormationId>,
    level: Vec<FormationId>,
    page: usize,
    collapsed: bool,
    pressed: Option<(Entity, FormationId, SelectionModifiers)>,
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
        self.selected_count = selected.iter().len();
        self.focus = id.filter(|id| self.tree.branches.contains_key(id));
        self.level.clear();
        if self.physical.is_some() {
            self.selected_count = 1;
            self.level.extend_from_slice(&self.tree.battalion_hosts);
            return;
        }
        if let Some(id) = self.focus {
            self.level.push(id);
            // Keep sibling Corps and Army destinations in reach while a
            // source Corps is selected, without hiding its own children.
            if self.tree.independent_corps.contains(&id) {
                self.level
                    .extend(self.tree.roots.iter().copied().filter(|root| *root != id));
            }
            if let Some(branch) = self.tree.branches.get(&id) {
                self.level.extend_from_slice(&branch.children);
            }
            // Attached Corps can transfer to another Army directly.
            if self.tree.attached_corps.contains(&id) {
                self.level.extend_from_slice(&self.tree.roots);
            }
        } else {
            self.level.extend_from_slice(&self.tree.roots);
            // A group selected through the OOB/notification remains visible
            // even when it contains independent lower formations.
            if !selected.is_empty() {
                // An attached source can move directly to a sibling Corps.
                // Independent arrivals use the Army chooser and keep their own card in reach.
                if selected.iter().any(|id| {
                    self.tree
                        .branches
                        .get(&id)
                        .is_some_and(|b| b.parent.is_some())
                }) {
                    self.level.extend_from_slice(&self.tree.attached_corps);
                }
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
            // Lower commands are sources for the existing high commands.
            // Focusing a lone Division here would hide the Army destination.
            let focus = selection.selected().filter(|id| {
                selection.iter().len() == 1
                    && sim.state().oob().formation(*id).is_some_and(|record| {
                        !crate::operational_ui::formation_is_corps_subordinate_candidate(record)
                            && record.unit().is_none()
                    })
            });
            self.show(focus, selection);
        }
    }

    fn visible_page(&mut self, width: f32) -> Page {
        let capacity = (((width - CREATE_SPACE) / CARD_SLOT).floor() as usize).clamp(1, MAX_CARDS);
        let pages = self.level.len().div_ceil(capacity).max(1);
        self.page = self.page.min(pages - 1);
        let collapsed = self.collapsed || width < MIN_WIDTH;
        Page {
            width,
            focus: self.focus,
            selected_count: self.selected_count,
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
        (106., BAR_HEIGHT + 10.)
    } else if collapsed {
        (206., BAR_HEIGHT + 10.)
    } else if desired_cards == 0 {
        (MIN_WIDTH, EMPTY_HEIGHT)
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

#[derive(Component)]
struct CardTip;

fn setup(mut commands: Commands, theme: Res<OperationalUiTheme>) {
    commands.spawn((
        CardTip,
        GlobalZIndex(52),
        bevy::ui::FocusPolicy::Pass,
        Text::default(),
        crate::ui_theme::widgets::label(theme.body_size, 440),
        TextColor(theme.text),
        BackgroundColor(theme.tooltip_background),
        Node {
            position_type: PositionType::Absolute,
            width: px(390.),
            padding: UiRect::all(px(theme.spacing)),
            ..default()
        },
        Visibility::Hidden,
    ));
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
            padding: UiRect::all(px(5)),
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
    scroll: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    capture: Res<CorpsCommandCardPointerCapture>,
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
    if capture.active
        && let Some(scroll) = scroll
        && scroll.delta.y != 0.
        && !mouse.pressed(MouseButton::Left)
        && cache
            .displayed
            .as_ref()
            .is_some_and(|p| !p.collapsed && p.pages > 1)
    {
        cache.pressed = None;
        cache.page = if scroll.delta.y > 0. {
            cache.page.saturating_sub(1)
        } else {
            cache.page.saturating_add(1)
        };
        return;
    }
    let modifiers = SelectionModifiers::from_keys(Some(&keys));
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
                cache.pressed = Some((entity, *id, modifiers));
            } else {
                if let Action::Select(id) = *action
                    && modifiers.shift
                    && keys.just_pressed(KeyCode::Enter)
                    && !mouse.pressed(MouseButton::Left)
                {
                    commands.queue(move |world: &mut World| assignment::propose(world, id));
                    return;
                }
                clicked = Some((*action, modifiers));
            }
            break;
        }
    }
    let Some((action, modifiers)) = clicked else {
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
            if !current.admits(sim.state(), id) {
                return;
            }
            let position = |key| cache.level.iter().position(|id| *id == key);
            let range_selected = modifiers.shift
                && cache
                    .range_anchor
                    .and_then(position)
                    .zip(position(id))
                    .is_some_and(|(a, b)| {
                        context.select_command_range(
                            id,
                            cache.level[a.min(b)..=a.max(b)].iter().copied(),
                            &sim,
                            *policy,
                            &mut selection,
                            &mut inspector,
                            modifiers.control,
                        )
                    });
            if range_selected
                || context.select_explicit_formation(
                    id,
                    &sim,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    modifiers.control,
                )
            {
                if !range_selected {
                    cache.range_anchor = Some(id);
                }
                hud.open_details(crate::hud::HudDetails::Selection);
                cache.selection_revision = None;
            }
        }
    }
}

fn sync_tree(
    sim: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    selection: Res<FormationSelection>,
    units: Res<MapSelection>,
    mut cache: ResMut<CorpsCommandCardCache>,
) {
    let physical = crate::personnel_ui::physical_formation(sim.state(), &selection, &units)
        .filter(|&id| Structure::current(&sim, *policy).admits(sim.state(), id));
    if cache.physical != physical {
        cache.physical = physical;
        cache.selection_revision = None;
        cache.range_anchor = None;
    }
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
    if page.focus.is_some() {
        control(bar, Action::All, "All", 36.);
    }
    let pages = page.pages > 1;
    let room = page.width - 194. - if pages { 108. } else { 0. };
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
        let heading = if page.selected_count > 0 {
            if room >= 280. && !page.cards.is_empty() {
                format!(
                    "{} selected   ·   Right-click a + card to assign",
                    page.selected_count
                )
            } else {
                format!("{} selected", page.selected_count)
            }
        } else if page.cards.is_empty() {
            "NEW COMMAND".to_owned()
        } else {
            "HIGH COMMAND".to_owned()
        };
        bar.spawn(label(&heading, 13., theme.accent));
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
    control(bar, Action::Open(None), "Organise", 76.);
    control(bar, Action::Collapse, "Hide", 46.);
}

fn card_text(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    size: f32,
    color: Color,
    left: f32,
    top: f32,
) -> Entity {
    parent
        .spawn((
            label(text, size, color),
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(top),
                ..default()
            },
        ))
        .id()
}

/// Text and track are separate so changing readiness never rebuilds a card.
fn gauge(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    color: Color,
    left: f32,
    width: f32,
) -> (Entity, Entity) {
    let caption = card_text(parent, "", 12., theme.secondary, left, 60.);
    let mut bar = Entity::PLACEHOLDER;
    parent
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: px(left),
            top: px(81.),
            width: px(width),
            ..default()
        })
        .with_children(|p| bar = meter(p, color, percent(100.)));
    (caption, bar)
}

fn card(
    body: &mut ChildSpawnerCommands,
    state: &ech_sim::GameState,
    theme: &OperationalUiTheme,
    id: FormationId,
    width: f32,
) {
    let Some(record) = state.oob().formation(id) else {
        return;
    };
    let mark = crate::units::formation_echelon_marker(record.kind()).unwrap_or("Grp");
    let mut holder = body.spawn((
        Name::new(format!("{} command card", record.technical_label())),
        Button,
        Action::Select(id),
        UiButtonEnabled(true),
        Node {
            width: px(width),
            height: px(CARD_HEIGHT),
            flex_shrink: 0.,
            border: UiRect::all(px(2.)),
            overflow: Overflow::clip(),
            ..default()
        },
        BorderColor::all(theme.button_normal),
        BackgroundColor(theme.button_normal),
    ));
    let mut content = None;
    holder.with_children(|card| {
        card.spawn(Node {
            position_type: PositionType::Absolute,
            left: px(6.),
            top: px(6.),
            width: px(48.),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(1.),
            ..default()
        })
        .with_children(|p| {
            portrait(p, 40.);
            p.spawn(label(mark, 13., theme.accent));
        });
        let commander = card_text(card, "", 13., theme.secondary, 62., 24.);
        let count = card_text(card, "", 12., theme.text, 62., 43.);
        let status = card_text(card, "", 12., theme.accent, width - 85., 43.);
        let warnings = card_text(card, "", 12., theme.warning, 11., 73.);
        let span = (width - 84.) * 0.5;
        let strength = gauge(card, theme, theme.strength, 62., span);
        let organisation = gauge(card, theme, theme.organisation, 72. + span, span);
        // The button's last direct text child is also its accessibility label.
        let title = card_text(card, "", 15., theme.text, 62., 2.);
        content = Some(CardLabel {
            id,
            facts: None,
            condition: None,
            commander,
            count,
            status,
            warnings,
            strength,
            organisation,
            title,
            selected: false,
            assignment: None,
        });
    });
    if let Some(content) = content {
        holder.insert(content);
    }
}

fn creations(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme, compact: bool) {
    for (action, name) in [
        (HierarchyAction::FormArmy, "+  New Army"),
        (HierarchyAction::CreateCorps, "+  New Corps"),
    ] {
        button(
            parent,
            theme,
            Action::Open(Some(action)),
            name,
            if compact { 190. } else { CREATE_WIDTH },
            if compact {
                36.
            } else {
                (CARD_HEIGHT - GAP) * 0.5
            },
        );
    }
}

fn render(
    mut commands: Commands,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    sim: Res<SimulationResource>,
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
    let page = cache.visible_page(rect.width());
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
            if page.collapsed {
                return;
            }
            if page.cards.is_empty() {
                track
                    .spawn(row(36.))
                    .with_children(|body| creations(body, &theme, true));
                return;
            }
            track.spawn(row(CARD_HEIGHT)).with_children(|body| {
                body.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(GAP),
                    flex_shrink: 0.,
                    width: px(CREATE_WIDTH),
                    ..default()
                })
                .with_children(|p| creations(p, &theme, false));
                let width = ((page.width - CREATE_SPACE) / page.cards.len() as f32).min(292.) - GAP;
                for &id in &page.cards {
                    card(body, sim.state(), &theme, id, width);
                }
            });
        });
    cache.displayed = Some(page);
}

type CardButton = (
    Entity,
    &'static Action,
    Ref<'static, Interaction>,
    &'static mut BackgroundColor,
    Option<&'static mut BorderColor>,
);

#[derive(bevy::ecs::system::SystemParam)]
struct CardWidgets<'w, 's> {
    texts: Query<'w, 's, &'static mut Text>,
    bars: Query<'w, 's, &'static mut Node>,
    buttons: Query<'w, 's, CardButton>,
}

impl CardWidgets<'_, '_> {
    fn write(&mut self, entity: Entity, value: impl Into<String>) {
        if let Ok(mut text) = self.texts.get_mut(entity) {
            text.set_if_neq(Text::new(value));
        }
    }

    fn gauge(&mut self, (text, bar): (Entity, Entity), name: &str, ratio: Option<f32>) {
        self.write(
            text,
            format!("{name}   {}", CommandCondition::percent(ratio)),
        );
        if let Ok(mut node) = self.bars.get_mut(bar) {
            fill(&mut node, ratio);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_cards(
    cache: Res<CorpsCommandCardCache>,
    sim: Res<SimulationResource>,
    theme: Res<OperationalUiTheme>,
    selection: Res<FormationSelection>,
    changes: Option<Res<crate::simulation::PresentationInvalidations>>,
    mut labels: Query<&mut CardLabel>,
    mut widgets: CardWidgets,
    roster: Option<Res<crate::personnel_ui::PersonnelUi>>,
    units: Res<MapSelection>,
    mut sources: Local<assignment::Sources>,
) {
    let dependencies_changed = sources.destinations_changed(&sim);
    let refresh =
        sources.refresh(&selection, &units, &sim, roster.as_deref()) || dependencies_changed;
    for mut card in &mut labels {
        let Some(branch) = cache.tree.branches.get(&card.id) else {
            continue;
        };
        let selected = selection.contains(card.id);
        let mut hint_changed = false;
        if refresh || card.is_added() {
            let hint = sources.hint(&sim, card.id);
            if hint != card.assignment {
                card.assignment = hint;
                hint_changed = true;
            }
        }
        if card.is_added() || card.selected != selected || hint_changed {
            let prefix = if selected {
                "> "
            } else {
                match &card.assignment {
                    Some(Ok(_)) => "+ ",
                    Some(Err(_)) => "× ",
                    None => "",
                }
            };
            let name = branch.title(sim.state(), card.id);
            widgets.write(card.title, format!("{prefix}{name}"));
            card.selected = selected;
        }
        let affected = changes
            .as_deref()
            .map_or(sim.is_changed(), |c| branch.affected(c));
        if !affected && card.facts.is_some() && !sim.is_changed() {
            continue;
        }
        let facts = model::Facts::read(sim.state(), card.id);
        if affected || card.facts.as_ref() != Some(&facts) {
            let view = branch.view(sim.state(), card.id, &facts);
            widgets.write(card.commander, view.commander);
            widgets.write(card.count, view.count);
            widgets.write(card.status, view.status);
            widgets.write(card.warnings, view.condition.warnings());
            widgets.gauge(card.strength, "STR", view.condition.strength);
            widgets.gauge(card.organisation, "ORG", view.condition.organisation);
            card.condition = Some(view.condition);
            card.facts = Some(facts);
        }
    }
    for (entity, action, interaction, mut background, border) in &mut widgets.buttons {
        if refresh || interaction.is_changed() || selection.is_changed() || theme.is_changed() {
            let selected = matches!(action, Action::Select(id) if selection.contains(*id));
            if let Some(mut border) = border {
                let hint = labels
                    .get(entity)
                    .ok()
                    .and_then(|label| label.assignment.as_ref());
                border.set_if_neq(BorderColor::all(if selected {
                    theme.accent
                } else {
                    match hint {
                        Some(Ok(_)) => theme.ready,
                        Some(Err(_)) => theme.muted,
                        None => theme.button_normal,
                    }
                }));
            }
            background.set_if_neq(BackgroundColor(theme.button_color(
                *interaction,
                true,
                selected,
            )));
        }
    }
}

/// The tooltip is passive and sits clear of the order controls and cards.
fn show_card_tip(
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    time: Option<Res<Time>>,
    mut hover: Local<(Option<FormationId>, std::time::Duration)>,
    cards: Query<(Entity, &CardLabel, &Interaction)>,
    focus: Option<Res<crate::ui_theme::UiInputCapture>>,
    mut tip: Query<(&mut Text, &mut Visibility, &mut Node), With<CardTip>>,
) {
    let Ok((mut text, mut visibility, mut node)) = tip.single_mut() else {
        return;
    };
    let shelf = hud.rect(HudPanel::CommandCards);
    let card = focus
        .as_deref()
        .and_then(|focus| focus.focused_button())
        .and_then(|entity| cards.get(entity).ok().map(|(_, card, _)| card))
        .or_else(|| {
            cards.iter().find_map(|(_, card, interaction)| {
                (*interaction == Interaction::Hovered).then_some(card)
            })
        });
    let current = card.map(|c| c.id);
    if current != hover.0 {
        *hover = (current, default());
    }
    hover.1 += time
        .as_ref()
        .map_or(theme.tooltip_delay, |time| time.delta());
    let Some((rect, condition)) = shelf
        .zip(card.and_then(|c| c.condition))
        .filter(|_| hover.1 >= theme.tooltip_delay)
    else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let mut message = String::from("Sub  Direct commands     Bn  On-map battalions");
    if condition.staffing {
        message.push_str("\n!P   Personnel below establishment");
    }
    if condition.stock {
        message.push_str("\n!S   Unit supply stock below capacity");
    }
    message.push_str("\nCtrl-click to change the group selection.");
    if let Some(hint) = card.and_then(|card| card.assignment.as_ref()) {
        message = match hint {
            Ok(summary) => format!("+  {summary}\nRight-click, drop or Shift+Enter to review."),
            Err(reason) => format!("×  {reason}\nChoose another command or use Organise."),
        };
    }
    text.set_if_neq(Text::new(message));
    let top = hud
        .rect(HudPanel::Toolbar)
        .map_or(rect.min.y, |bar| bar.min.y.min(rect.min.y));
    node.left = px(rect.center().x - 195.);
    node.top = px((top - 124.).max(0.));
    visibility.set_if_neq(Visibility::Visible);
}
