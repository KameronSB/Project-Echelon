//! Bottom-centre commander shelf. Only retained UI entities and stable IDs
//! live here. Selection, formation creation and frontline tools use the same
//! adapters as the OOB, organisation window and contextual toolbar.
mod assignment;
mod model;
pub(crate) use assignment::{Sources as AssignmentSources, card_at_point, card_entity};
#[cfg(test)]
mod tests;

#[test]
fn shelf_double_locate_requires_two_unmodified_releases_without_an_intervening_drag() {
    let mut cache = CorpsCommandCardCache::default();
    let [a, b] = [110, 130].map(FormationId::new);
    assert!(!cache.double_release(a, true, 0.));
    assert!(!cache.double_release(b, true, 0.1));
    assert!(!cache.double_release(b, false, 0.2));
    assert!(!cache.double_release(b, true, 0.3));
    cache.cancel_click();
    assert!(!cache.double_release(b, true, 0.4));
    assert!(!cache.double_release(b, true, 1.));
    assert!(cache.double_release(b, true, 1.2));
    assert!(!cache.double_release(b, true, 1.3));
}

use crate::strength::Segment;
use crate::{
    combat::CombatVisibilityPolicy,
    hierarchy_input::{
        HierarchyAction,
        gesture::{Availability, Hint},
    },
    hud::{HudLayout, HudPanel},
    operational_ui::{FormationSelection, InspectorState},
    personnel_ui::CommandCondition,
    selection::{MapSelection, SelectionContext, SelectionModifiers, UnitSelectionAction},
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_button::{UiButton as Button, UiInteraction as Interaction},
    ui_theme::widgets::{fill, meter, portrait},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiPointerSurface, UiScaleContext},
};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::{FormationId, FormationKind};
pub(crate) use model::operation_status;
use model::{Structure, Tree};
use std::collections::{BTreeMap, BTreeSet};

const BAR_HEIGHT: f32 = 28.;
const CARD_HEIGHT: f32 = 98.;
const GAP: f32 = 6.;
const CREATE_WIDTH: f32 = 115.;
const CREATE_SPACE: f32 = CREATE_WIDTH + GAP + 10.;
const CARD_SLOT: f32 = 264.;
const COMPACT_CARD_HEIGHT: f32 = 84.;
const COMPACT_CARD_SLOT: f32 = 196.;
const MAX_CARDS: usize = 5;
const MIN_WIDTH: f32 = 402.;
const COMPACT_MIN_WIDTH: f32 = 330.;
const HEIGHT: f32 = BAR_HEIGHT + CARD_HEIGHT + GAP + 10.;
const COMPACT_HEIGHT: f32 = BAR_HEIGHT + COMPACT_CARD_HEIGHT + GAP + 10.;
const EMPTY_HEIGHT: f32 = BAR_HEIGHT + 36. + GAP + 10.;

pub(crate) struct CorpsCommandCardsPlugin;

/// Native left clicks can also reach commands via a visible ancestor link.
/// Drag and assignment targets still require the physical card.
#[cfg(debug_assertions)]
pub(crate) fn selection_entity(world: &mut World, target: FormationId) -> Option<Entity> {
    card_entity(world, target).or_else(|| {
        world
            .query::<(Entity, &Action)>()
            .iter(world)
            .find_map(|(entity, action)| (*action == Action::Select(target)).then_some(entity))
    })
}

/// The shelf remains the entry to Organise for a single selected command.
pub(crate) fn organise_entity(world: &mut World) -> Option<Entity> {
    world
        .query::<(Entity, &Action, &InheritedVisibility)>()
        .iter(world)
        .find_map(|(entity, action, visible)| {
            (*action == Action::Open(None) && visible.get()).then_some(entity)
        })
}

pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use Action::*;
    let action = target.get::<Action>()?;
    Some(tip(
        match action {
            Select(_) if target.contains::<CardLabel>() => {
                return Some(crate::context_help::Help::Dedicated);
            }
            Select(_) => {
                "Select this command in the reporting chain. Ctrl-click toggles it. Double-click to locate its HQ. Shift+Enter proposes assignment."
            }
            All => {
                "Return to the top of the command shelf and collapse expanded branches. Your selection is preserved."
            }
            Independent => "Browse independent commands available for reassignment.",
            Reports(_) => {
                "Browse this command's direct reports without changing the selected formation."
            }
            ToggleChildren(_) => {
                "Expand or collapse the command's reports. Its parent remains accessible."
            }
            Open(None) => {
                "Open Organise to review reporting lines, assignment options and current duties."
            }
            Open(Some(HierarchyAction::CreateCorps)) => {
                "Review forming a Corps from at least two eligible lower commands. Confirm the proposal to submit the hierarchy change."
            }
            Open(Some(HierarchyAction::FormArmy)) => {
                "Review forming an Army from Corps or lower commands. Check any proposed new Corps before confirming."
            }
            Open(Some(HierarchyAction::FormArmyGroup)) => {
                "Review placing selected Armies under an Army Group. Confirm the proposal to submit the hierarchy change."
            }
            Previous | Next => {
                "Page through the current command's children. The selection stays unchanged."
            }
            Collapse => {
                "Collapse or restore the command shelf. Collapsing also closes the roster and preserves the selection."
            }
        },
        match action {
            Previous | Next => {
                "At the end of this group. Browse the opposite direction or open a parent."
            }
            Open(_) => {
                "Select friendly formations of compatible echelons. Use Organise to review current assignments."
            }
            _ => "Choose a command with eligible direct reports.",
        },
    ))
}

#[test]
fn shelf_ancestor_has_help_even_without_a_physical_card() {
    let mut world = World::new();
    let ancestor = world.spawn(Action::Select(FormationId::new(110))).id();
    let Some(crate::context_help::Help::Text { effect, remedy }) =
        control_help(&world.entity(ancestor))
    else {
        panic!("ancestor must not rely on a card tooltip")
    };
    assert!(effect.contains("Ctrl") && effect.contains("Shift+Enter") && !remedy.is_empty());
}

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
    control: Option<Action>,
}

impl CorpsCommandCardPointerCapture {
    pub(crate) const fn blocks_map_pointer(&self) -> bool {
        self.active
    }

    /// The pointer is over a rendered header control, including during a
    /// drag whose press belongs to the OOB, a tray, or another shelf button.
    pub(crate) fn independent_at_point(&self) -> bool {
        self.control == Some(Action::Independent)
    }

    pub(crate) fn edge_scroll_direction(&self) -> Option<bool> {
        match self.control {
            Some(Action::Next) => Some(true),
            Some(Action::Previous) => Some(false),
            _ => None,
        }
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
    Independent,
    Reports(FormationId),
    ToggleChildren(FormationId),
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
    command: Option<CommandDetails>,
    count: Entity,
    readiness: Option<Entity>,
    status: Entity,
    balance: Option<Balance>,
    warnings: Entity,
    selected: bool,
    assignment: Option<Hint>,
}

struct Balance {
    parts: [Entity; 3],
    left: f32,
    top: f32,
}

struct CommandDetails {
    commander: Entity,
    policy: Entity,
    strength: (Entity, Entity),
    organisation: (Entity, Entity),
}

#[derive(PartialEq)]
struct Page {
    width: f32,
    focus: Option<FormationId>,
    toggle: Option<(FormationId, bool)>,
    reports: Option<FormationId>,
    cards: Vec<FormationId>,
    selected_count: usize,
    page: usize,
    pages: usize,
    collapsed: bool,
    compact_cards: bool,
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
    /// An explicit collapse survives reselecting the same parent. A newly
    /// visited Army or Army Group opens on its first selection.
    expansion: BTreeMap<FormationId, bool>,
    pinned: usize,
    reveal: Option<FormationId>,
    reports: Option<FormationId>,
    level: Vec<FormationId>,
    page: usize,
    collapsed: bool,
    pressed: Option<(Entity, FormationId, SelectionModifiers)>,
    last_click: Option<(FormationId, f64)>,
    displayed: Option<Page>,
    #[cfg(test)]
    builds: usize,
}

impl CorpsCommandCardCache {
    pub(crate) fn cancel_click(&mut self) {
        self.pressed = None;
        self.last_click = None;
    }

    fn double_release(&mut self, id: FormationId, unmodified: bool, now: f64) -> bool {
        let previous = self.last_click.take();
        if !unmodified {
            return false;
        }
        if previous.is_some_and(|(first, at)| id == first && now - at < 0.38) {
            return true;
        }
        self.last_click = Some((id, now));
        false
    }
    pub(crate) fn desired_cards(&self) -> usize {
        self.level.len()
    }

    pub(crate) fn compact_cards(&self) -> bool {
        !self.level.is_empty()
            && self
                .level
                .iter()
                .all(|id| self.tree.branches.get(id).is_some_and(|b| !b.high))
    }

    pub(crate) fn collapsed(&self) -> bool {
        self.collapsed
    }

    pub(crate) fn expand_shelf(&mut self) {
        self.collapsed = false;
    }

    /// Open a high command without selecting it or altering the drag source.
    pub(crate) fn expand_for_drag(&mut self, id: FormationId, selected: &FormationSelection) {
        if self.tree.expandable(id) && self.physical.is_none() {
            self.set_expansion(id, true, selected);
        }
    }

    fn set_expansion(&mut self, id: FormationId, open: bool, selected: &FormationSelection) {
        self.cancel_click();
        self.range_anchor = None;
        self.page = 0;
        self.reveal = None;
        self.expansion.insert(id, open);
        self.show(Some(id), selected);
    }

    pub(crate) fn page_for_drag(&mut self, forward: bool) {
        self.cancel_click();
        self.reveal = None;
        self.page = if forward {
            self.page.saturating_add(1)
        } else {
            self.page.saturating_sub(1)
        };
    }

    fn show(&mut self, id: Option<FormationId>, selected: &FormationSelection) {
        if self.focus != id {
            self.page = 0;
        }
        self.selected_count = selected.iter().len();
        self.reports = selected.selected().filter(|id| {
            self.selected_count == 1
                && self
                    .tree
                    .branches
                    .get(id)
                    .is_some_and(|b| !b.children.is_empty())
        });
        self.focus = id.filter(|id| self.tree.branches.contains_key(id));
        self.level.clear();
        self.pinned = 0;
        if let Some(physical) = self.physical {
            self.selected_count = 1;
            self.level.extend_from_slice(&self.tree.battalion_hosts);
            self.level.insert(1.min(self.level.len()), physical);
            return;
        }
        if let Some(id) = self.focus {
            // Selections from the OOB and direct-report tray may name a
            // command whose ancestors have never been visible on the shelf.
            for parent in self
                .tree
                .path(id)
                .into_iter()
                .filter(|&parent| parent != id)
            {
                if self.tree.expandable(parent) {
                    self.expansion.insert(parent, true);
                }
            }
        }
        self.pinned = self
            .tree
            .shelf(self.focus, &self.expansion, &mut self.level);
        // An expanded Army can fill the first page with its Corps. Keep the
        // sole assignment destination beside independent sources on later
        // pages without changing expansion, card order or selection.
        if self.focus.is_none()
            && self.tree.roots.len() == 1
            && selected
                .iter()
                .any(|id| self.tree.independent.contains(&id))
        {
            self.pinned = 1;
        }
        let mut seen = self.level.iter().copied().collect::<BTreeSet<_>>();
        let lower_focused = self
            .focus
            .is_some_and(|id| self.tree.branches.get(&id).is_some_and(|b| !b.high));
        if !selected.is_empty() && (self.focus.is_none() || lower_focused) {
            // Lower commands must still reach all eligible destination
            // Armies. Attached sources can also transfer to sibling Corps.
            let attached = selected.iter().any(|id| {
                self.tree
                    .branches
                    .get(&id)
                    .is_some_and(|b| b.parent.is_some())
            });
            for id in self
                .tree
                .attached_armies
                .iter()
                .copied()
                .chain(
                    self.tree
                        .attached_corps
                        .iter()
                        .copied()
                        .filter(|_| attached),
                )
                .chain(selected.iter())
            {
                if self.tree.branches.contains_key(&id) && seen.insert(id) {
                    self.level.push(id);
                }
            }
        }
        if let Some(id) = self.focus
            && seen.insert(id)
        {
            // A lower command selected through Reports retains its own card
            // beside the high-command path.
            self.level.push(id);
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
            self.expansion.retain(|&id, _| self.tree.expandable(id));
            self.displayed = None;
            self.cancel_click();
            self.range_anchor = None;
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        if new_tree || self.selection_revision != Some(selection.revision()) {
            self.selection_revision = Some(selection.revision());
            let sole = selection
                .selected()
                .filter(|id| selection.iter().len() == 1 && self.tree.branches.contains_key(id));
            let focus = sole.and_then(|id| {
                let branch = self.tree.branches.get(&id)?;
                if !branch.high {
                    return branch.parent.map(|_| id);
                }
                if self.tree.expandable(id) {
                    self.expansion.entry(id).or_insert(true);
                    Some(id)
                } else if let Some(parent) = self.tree.high_parent(id) {
                    self.expansion.entry(parent).or_insert(true);
                    Some(parent)
                } else {
                    Some(id)
                }
            });
            self.show(focus, selection);
            self.reveal = sole.filter(|id| self.level.contains(id));
        }
    }

    fn visible_page(&mut self, width: f32) -> Page {
        let compact_cards = self.compact_cards();
        let slot = if compact_cards {
            COMPACT_CARD_SLOT
        } else {
            CARD_SLOT
        };
        let capacity = (((width - CREATE_SPACE) / slot).floor() as usize).clamp(1, MAX_CARDS);
        // Keep the closest parents on every subsequent page. One-slot
        // layouts retain the immediate parent as a labelled header link.
        let pinned = self.pinned.min(capacity - 1);
        let stride = capacity - pinned;
        let pages = 1 + self.level.len().saturating_sub(capacity).div_ceil(stride);
        let minimum_width = if compact_cards {
            COMPACT_MIN_WIDTH
        } else {
            MIN_WIDTH
        };
        let collapsed = self.collapsed || width < minimum_width;
        if !collapsed
            && let Some(id) = self.reveal.take()
            && let Some(index) = self.level.iter().position(|&card| card == id)
        {
            // With a single slot the inspector already shows the source.
            // Keep the available superior one right-click away.
            self.page = if capacity == 1
                && self.tree.independent.contains(&id)
                && !self.tree.roots.is_empty()
            {
                0
            } else {
                (index + 1).saturating_sub(capacity).div_ceil(stride)
            };
        }
        self.page = self.page.min(pages - 1);
        let mut cards = Vec::new();
        if !collapsed {
            if self.page == 0 {
                cards.extend(self.level.iter().take(capacity).copied());
            } else {
                cards.extend(
                    self.level
                        .iter()
                        .skip(self.pinned - pinned)
                        .take(pinned)
                        .copied(),
                );
                cards.extend(
                    self.level
                        .iter()
                        .skip(pinned + self.page * stride)
                        .take(stride)
                        .copied(),
                );
            }
        }
        let toggle = self
            .focus
            .or_else(|| cards.first().copied())
            .filter(|&id| self.tree.expandable(id))
            .map(|id| (id, self.expansion.get(&id) == Some(&true)));
        Page {
            width,
            focus: self.focus,
            toggle,
            reports: self.reports,
            selected_count: self.selected_count,
            cards,
            page: self.page,
            pages,
            collapsed,
            compact_cards,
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
    compact_cards: bool,
) -> Option<Rect> {
    let available = size.x - map_left - 8.;
    let bottom = size.y - feedback_height - 8.;
    if available < 106. || bottom < 180. {
        return None;
    }
    let minimum_width = if compact_cards {
        COMPACT_MIN_WIDTH
    } else {
        MIN_WIDTH
    };
    let (width, height) = if available < minimum_width {
        (106., BAR_HEIGHT + 10.)
    } else if collapsed {
        (206., BAR_HEIGHT + 10.)
    } else if desired_cards == 0 {
        (MIN_WIDTH, EMPTY_HEIGHT)
    } else {
        let (slot, height) = if compact_cards {
            (COMPACT_CARD_SLOT, COMPACT_HEIGHT)
        } else {
            (CARD_SLOT, HEIGHT)
        };
        (
            (CREATE_SPACE + desired_cards.min(MAX_CARDS) as f32 * slot)
                .clamp(minimum_width, available),
            height,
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

type HeaderControl = (
    &'static Action,
    &'static ComputedNode,
    &'static UiGlobalTransform,
    Option<&'static bevy::ui::CalculatedClip>,
    &'static InheritedVisibility,
    &'static Visibility,
);

#[allow(clippy::too_many_arguments)]
fn capture_pointer(
    hud: Res<HudLayout>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<bevy::ui::UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut capture: ResMut<CorpsCommandCardPointerCapture>,
    buttons: Query<HeaderControl, Without<CardLabel>>,
    combat: Option<Res<crate::combat::CombatPanelState>>,
    groups: Option<Res<crate::battle_groups::BattleGroupUi>>,
) {
    capture.control = None;
    if groups.is_some_and(|g| g.blocks_simulation()) {
        *capture = default();
        return;
    }
    let over = windows.single().ok().is_some_and(|window| {
        let scale = UiScaleContext::from_window(window, ui_scale.0);
        let inside = hud.rect(HudPanel::CommandCards).is_some_and(|rect| {
            scale
                .cursor_to_ui(window.cursor_position())
                .is_some_and(|cursor| rect.contains(cursor))
        });
        if inside
            && window.focused
            && let Some(point) = window.physical_cursor_position()
            && !combat
                .as_deref()
                .is_some_and(|battle| battle.contains_pointer(window.cursor_position(), scale))
        {
            capture.control =
                buttons
                    .iter()
                    .find_map(|(action, node, transform, clip, inherited, visible)| {
                        (inherited.get()
                            && *visible != Visibility::Hidden
                            && crate::ui_theme::ui_node_contains_point(
                                node, transform, clip, point,
                            ))
                        .then_some(*action)
                    });
        }
        inside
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
    groups: Option<Res<crate::battle_groups::BattleGroupUi>>,
    time: Option<Res<Time>>,
    mut camera: Option<ResMut<crate::camera::CameraFocusRequest>>,
) {
    let current = Structure::current(&sim, *policy);
    if groups.is_some_and(|g| g.blocks_simulation()) {
        cache.cancel_click();
        return;
    }
    if mouse.pressed(MouseButton::Left) && !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if !hud.visible(HudPanel::CommandCards)
        || cache.structure != Some(current)
        || keys.just_pressed(KeyCode::Escape)
        || mouse.just_pressed(MouseButton::Right)
    {
        cache.cancel_click();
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
        cache.page_for_drag(scroll.delta.y < 0.);
        return;
    }
    let modifiers = SelectionModifiers::from_keys(Some(&keys));
    let mut clicked = None;
    let mut locate = None;
    if mouse.just_released(MouseButton::Left) {
        // A drag off a card, a repaged slot or a replaced session must
        // never select a different formation on release.
        if let Some((entity, id, toggle)) = cache.pressed.take()
            && let Ok((_, interaction, action)) = buttons.get(entity)
            && *interaction == Interaction::Hovered
            && *action == Action::Select(id)
        {
            if let Some(time) = time
                && cache.double_release(
                    id,
                    toggle.unmodified() && modifiers.unmodified(),
                    time.elapsed_secs_f64(),
                )
            {
                locate = Some(id);
            }
            clicked = Some((*action, toggle));
        } else {
            cache.last_click = None;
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
                cache.last_click = None;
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
        Action::Collapse => {
            cache.collapsed = !cache.collapsed;
            if cache.collapsed {
                commands.queue(crate::command_tray::close);
            }
        }
        Action::Independent | Action::Reports(_) => {
            let parent = if let Action::Reports(id) = action {
                if !current.admits(sim.state(), id) {
                    return;
                }
                Some(id)
            } else {
                None
            };
            commands.queue(move |world: &mut World| crate::command_tray::toggle(world, parent));
        }
        Action::All => {
            if let Some(selected) = context.formations.as_deref() {
                cache.expansion.clear();
                cache.reveal = None;
                cache.range_anchor = None;
                cache.page = 0;
                cache.show(None, selected);
            }
            commands.queue(crate::command_tray::close_reports);
        }
        Action::ToggleChildren(id) => {
            if let Some(selected) = context.formations.as_deref()
                && current.admits(sim.state(), id)
                && cache.tree.expandable(id)
            {
                let open = cache.expansion.get(&id) != Some(&true);
                cache.set_expansion(id, open, selected);
                if !open {
                    commands.queue(crate::command_tray::close_reports);
                }
            }
        }
        Action::Previous | Action::Next => cache.page_for_drag(action == Action::Next),
        Action::Open(intent) => {
            commands.queue(move |world: &mut World| {
                crate::personnel_ui::open_organisation(world, intent)
            });
        }
        Action::Select(id) => {
            if !current.admits(sim.state(), id) {
                return;
            }
            if locate == Some(id)
                && let Some(camera) = camera.as_deref_mut()
                && let Some(unit) = sim
                    .state()
                    .oob()
                    .formation(id)
                    .and_then(|record| record.unit().or(record.hq_unit()))
                    .and_then(|unit| sim.unit(unit))
                    .filter(|unit| unit.is_on_map())
            {
                camera.0 = crate::units::unit_world_position(unit, sim.state());
            }
            if let Some(unit) = sim
                .state()
                .oob()
                .formation(id)
                .and_then(|record| record.unit())
            {
                let action = if modifiers.control {
                    UnitSelectionAction::Toggle
                } else {
                    UnitSelectionAction::Replace
                };
                if context.select_physical_unit(
                    unit,
                    &sim,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    action,
                ) {
                    hud.open_details(crate::hud::HudDetails::Selection);
                }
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
                if !modifiers.control
                    && !modifiers.shift
                    && let Some(record) = sim.state().oob().formation(id)
                {
                    match record.kind() {
                        FormationKind::ArmyCorps => commands.queue(move |world: &mut World| {
                            crate::command_tray::open(world, Some(id))
                        }),
                        FormationKind::Army | FormationKind::ArmyGroup | FormationKind::Force => {
                            commands.queue(crate::command_tray::close_reports);
                        }
                        _ => {}
                    }
                }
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
    control(bar, Action::Independent, "Independent", 104.);
    let pages = page.pages > 1;
    let page_name = format!("{}/{}", page.page + 1, page.pages);
    let page_width = page_name.len() as f32 * 8.;
    // Include the outer padding, the spacer and every four-pixel gap.
    // The parent link and its toggle outrank duplicate shortcuts.
    let mut room = page.width - 168. - if pages { 64. } else { 0. };
    let toggle_width = 92.;
    if page.toggle.is_some() {
        room -= toggle_width + 4.;
    }
    let minimum = if page.toggle.is_some() {
        74.
    } else if page
        .focus
        .is_some_and(|id| tree.branches.get(&id).is_some_and(|b| b.parent.is_some()))
    {
        94.
    } else {
        0.
    };
    let reports = page.reports.filter(|_| room >= minimum + 72.);
    if reports.is_some() {
        room -= 72.;
    }
    let all = page.focus.is_some() && room >= minimum + 40.;
    if all {
        room -= 40.;
    }
    let numbered = pages && room >= minimum + page_width + 4.;
    if numbered {
        room -= page_width + 4.;
    }
    if let Some((id, expanded)) = page.toggle {
        let label = match (state.oob().formation(id).map(|f| f.kind()), expanded) {
            (Some(FormationKind::ArmyGroup), true) => "Hide Armies",
            (Some(FormationKind::ArmyGroup), false) => "Show Armies",
            (Some(FormationKind::Army), true) => "Hide Corps",
            (Some(FormationKind::Army), false) => "Show Corps",
            (_, true) => "Hide levels",
            (_, false) => "Show levels",
        };
        let span = room.min(155.);
        let name = model::fit(&model::short_name(state, id), ((span - 10.) / 7.) as usize);
        control(bar, Action::Select(id), &name, span - 4.);
        control(bar, Action::ToggleChildren(id), label, toggle_width);
    } else if let Some(id) = page.focus {
        let path = tree.path(id);
        let count = path.len().min((room / 94.).floor() as usize);
        let span = (room / count.max(1) as f32).min(164.);
        // Give scarce links to superiors when the focused card is already
        // visible. Always keep a way back to the parent with just one link.
        let end = if count < path.len() && (count == 1 || page.cards.contains(&id)) {
            path.len() - 1
        } else {
            path.len()
        };
        for &part in path.iter().take(end).skip(end - count) {
            let name = model::fit(
                &model::short_name(state, part),
                ((span - 22.) / 7.).max(8.) as usize,
            );
            control(bar, Action::Select(part), &format!("> {name}"), span - GAP);
        }
    } else if room >= 116. {
        let heading = if page.selected_count > 0 {
            if room >= 280. && !page.cards.is_empty() {
                format!("{} selected  ·  Ctrl-right: assign", page.selected_count)
            } else {
                format!("{} selected", page.selected_count)
            }
        } else if page.cards.is_empty() {
            "NEW COMMAND".to_owned()
        } else {
            "COMMANDS".to_owned()
        };
        bar.spawn(label(&heading, 13., theme.accent));
    }
    if let Some(id) = reports {
        control(bar, Action::Reports(id), "Reports", 68.);
    }
    if all {
        control(bar, Action::All, "All", 36.);
    }
    bar.spawn(Node {
        flex_grow: 1.,
        ..default()
    });
    if pages {
        control(bar, Action::Previous, "<", 28.);
        if numbered {
            bar.spawn(label(&page_name, 12., theme.text));
        }
        control(bar, Action::Next, ">", 28.);
    }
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
    top: f32,
) -> (Entity, Entity) {
    let caption = card_text(parent, "", 12., theme.secondary, left, top);
    let mut bar = Entity::PLACEHOLDER;
    parent
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: px(left),
            top: px(top + 16.),
            width: px(width),
            ..default()
        })
        .with_children(|p| bar = meter(p, color, percent(100.)));
    (caption, bar)
}

/// Only the three higher-command grades use a portrait. On mixed pages a
/// group may use spare space left by its smaller neighbouring cards.
#[derive(Clone, Copy)]
struct Face {
    portrait: Option<f32>,
    width: f32,
    height: f32,
}

impl Face {
    fn for_kind(kind: FormationKind) -> Self {
        let (portrait, width, height) = match kind {
            FormationKind::ArmyGroup => (Some(54.), 258., CARD_HEIGHT),
            FormationKind::Army => (Some(40.), 258., 94.),
            FormationKind::ArmyCorps => (Some(32.), 224., 88.),
            _ => (None, 190., COMPACT_CARD_HEIGHT),
        };
        Self {
            portrait,
            width,
            height,
        }
    }
}

fn card(
    body: &mut ChildSpawnerCommands,
    state: &ech_sim::GameState,
    theme: &OperationalUiTheme,
    id: FormationId,
    face: Face,
) {
    let Some(record) = state.oob().formation(id) else {
        return;
    };
    let Face {
        portrait: size,
        width,
        height,
    } = face;
    let mark = crate::military::symbol(record.kind());
    let accent = crate::military::accent(id);
    let mut holder = body.spawn((
        Name::new(format!("{} command card", record.technical_label())),
        Button,
        Action::Select(id),
        UiButtonEnabled(true),
        Node {
            width: px(width),
            height: px(height),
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
        card.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: px(3.),
                height: percent(100.),
                ..default()
            },
            BackgroundColor(accent),
        ));
        let left = size.map_or(9., |size| size + 18.);
        let spacing = (height - 88.).max(0.) * 0.25;
        let command = size.map(|size| {
            card.spawn(Node {
                position_type: PositionType::Absolute,
                left: px(9.),
                top: px(6.),
                width: px(size),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(2.),
                ..default()
            })
            .with_children(|p| {
                portrait(p, size);
                p.spawn(label(mark, 13., theme.accent));
            });
            let span = (width - left - 20.) * 0.5;
            let top = height - 27.;
            CommandDetails {
                commander: card_text(card, "", 12.5, theme.secondary, left, 17. + spacing),
                policy: card_text(card, "", 12., accent, width - 75., 32. + spacing * 2.),
                strength: gauge(card, theme, theme.strength, left, span, top),
                organisation: gauge(card, theme, theme.organisation, left + 9. + span, span, top),
            }
        });
        if command.is_none() {
            card_text(card, mark, 13., theme.accent, left, 2.);
        }
        let count_top = if command.is_some() {
            32. + spacing * 2.
        } else {
            20.
        };
        let status_top = if command.is_some() {
            46. + spacing * 3.
        } else {
            37.
        };
        let count = card_text(card, "", 12., theme.text, left, count_top);
        let status = card_text(card, "", 12., theme.accent, left, status_top);
        let balance = crate::strength::supports(state, id).then(|| Balance {
            parts: Segment::ALL.map(|part| {
                card.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(part.color()),
                ))
                .id()
            }),
            left,
            top: status_top,
        });
        let warnings = card_text(card, "", 12., theme.warning, width - 49., status_top);
        let readiness = command
            .is_none()
            .then(|| card_text(card, "", 12., theme.secondary, left, 56.));
        // The button's last direct text child is also its accessibility label.
        let title = if command.is_some() {
            card_text(card, "", 14., theme.text, left, 0.)
        } else {
            card_text(card, "", 13., theme.text, 38., 2.)
        };
        content = Some(CardLabel {
            id,
            facts: None,
            condition: None,
            command,
            count,
            readiness,
            status,
            balance,
            warnings,
            title,
            selected: false,
            assignment: None,
        });
    });
    if let Some(content) = content {
        holder.insert(content);
    }
}

fn creations(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    compact: bool,
    body_height: f32,
) {
    for (action, name) in [
        (None, "Organise"),
        (Some(HierarchyAction::FormArmy), "+  New Army"),
        (Some(HierarchyAction::CreateCorps), "+  New Corps"),
    ] {
        button(
            parent,
            theme,
            Action::Open(action),
            name,
            if compact { 126. } else { CREATE_WIDTH },
            if compact {
                36.
            } else {
                (body_height - 2. * GAP) / 3.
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
                .spawn(Node {
                    column_gap: px(4.),
                    ..row(BAR_HEIGHT)
                })
                .with_children(|bar| header(bar, &theme, sim.state(), &cache.tree, &page));
            if page.collapsed {
                return;
            }
            if page.cards.is_empty() {
                track
                    .spawn(row(36.))
                    .with_children(|body| creations(body, &theme, true, 36.));
                return;
            }
            let body_height = if page.compact_cards {
                COMPACT_CARD_HEIGHT
            } else {
                CARD_HEIGHT
            };
            track
                .spawn(Node {
                    align_items: AlignItems::FlexEnd,
                    ..row(body_height)
                })
                .with_children(|body| {
                    body.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(GAP),
                        flex_shrink: 0.,
                        width: px(CREATE_WIDTH),
                        ..default()
                    })
                    .with_children(|p| creations(p, &theme, false, body_height));
                    let faces = page.cards.iter().filter_map(|&id| {
                        let kind = sim.state().oob().formation(id)?.kind();
                        Some((id, kind, Face::for_kind(kind)))
                    });
                    let mut spare = page.width - CREATE_SPACE;
                    let mut groups = 0;
                    for (_, kind, face) in faces.clone() {
                        spare -= face.width + GAP;
                        groups += usize::from(kind == FormationKind::ArmyGroup);
                    }
                    for (id, kind, mut face) in faces {
                        if kind == FormationKind::ArmyGroup {
                            face.width += (spare / groups.max(1) as f32).clamp(0., 64.);
                        }
                        card(body, sim.state(), &theme, id, face);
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

    fn balance(&mut self, bar: &Balance, label: Entity, share: Option<f32>) {
        for (part, entity) in Segment::ALL.into_iter().zip(bar.parts) {
            let Ok(mut node) = self.bars.get_mut(entity) else {
                continue;
            };
            if let Some(value) = share {
                let (x, y, w, h) = part.rect(value, bar.left, bar.top);
                node.display = Display::Flex;
                node.left = px(x);
                node.top = px(y);
                node.width = px(w);
                node.height = px(h);
            } else {
                node.display = Display::None;
            }
        }
        if let Ok(mut node) = self.bars.get_mut(label) {
            node.left = px(bar.left + if share.is_some() { Segment::SPACE } else { 0. });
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
    tray: Option<Res<crate::command_tray::CommandTray>>,
    capture: Res<CorpsCommandCardPointerCapture>,
) {
    let refresh = sources.refresh(&selection, &units, &sim, roster.as_deref());
    for mut card in &mut labels {
        let Some(branch) = cache.tree.branches.get(&card.id) else {
            continue;
        };
        let selected = selection.contains(card.id) || cache.physical == Some(card.id);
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
                card.assignment
                    .as_ref()
                    .map_or("", |hint| Availability::of(hint).mark())
            };
            let mut name = branch.title(sim.state(), card.id);
            if card.command.is_none() {
                name = model::fit(&name, 17);
            }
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
            widgets.write(card.count, view.count);
            let share = facts.ratio.and_then(crate::strength::Ratio::share);
            if let Some(balance) = &card.balance {
                widgets.balance(balance, card.status, share);
            }
            let status = match facts.ratio {
                Some(ratio) if share.is_some() => ratio.label(),
                Some(ratio) => ratio.compact_caption(),
                None => view.status.to_owned(),
            };
            widgets.write(card.status, status);
            widgets.write(card.warnings, view.condition.warnings());
            if let Some(readiness) = card.readiness {
                widgets.write(
                    readiness,
                    format!(
                        "STR {}   ORG {}",
                        CommandCondition::percent(view.condition.strength),
                        CommandCondition::percent(view.condition.organisation)
                    ),
                );
            }
            if let Some(command) = &card.command {
                widgets.write(command.commander, view.commander);
                widgets.write(command.policy, facts.policy);
                widgets.gauge(command.strength, "STR", view.condition.strength);
                widgets.gauge(command.organisation, "ORG", view.condition.organisation);
            }
            card.condition = Some(view.condition);
            card.facts = Some(facts);
        }
    }
    for (entity, action, interaction, mut background, border) in &mut widgets.buttons {
        if refresh
            || interaction.is_changed()
            || selection.is_changed()
            || theme.is_changed()
            || matches!(
                action,
                Action::Independent | Action::Reports(_) | Action::Next | Action::Previous
            )
        {
            let active = tray.as_deref().and_then(|tray| tray.active());
            let selected = match action {
                Action::Select(id) => selection.contains(*id) || cache.physical == Some(*id),
                Action::Independent => active == Some(None),
                Action::Reports(id) => active == Some(Some(*id)),
                _ => false,
            };
            if let Some(mut border) = border {
                let hint = labels
                    .get(entity)
                    .ok()
                    .and_then(|label| label.assignment.as_ref());
                border.set_if_neq(BorderColor::all(if selected {
                    theme.accent
                } else {
                    hint.map_or(theme.button_normal, |hint| {
                        Availability::of(hint).color(&theme)
                    })
                }));
            }
            let hovered = match action {
                Action::Independent => capture.independent_at_point(),
                Action::Next | Action::Previous => {
                    capture.edge_scroll_direction() == Some(*action == Action::Next)
                }
                _ => false,
            };
            background.set_if_neq(BackgroundColor(theme.button_color(
                if hovered && *interaction == Interaction::None {
                    Interaction::Hovered
                } else {
                    *interaction
                },
                true,
                selected,
            )));
        }
    }
}

/// The tooltip is passive and sits clear of the order controls and cards.
#[allow(clippy::too_many_arguments)]
fn show_card_tip(
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    time: Option<Res<Time>>,
    mut hover: Local<(Option<FormationId>, std::time::Duration)>,
    cards: Query<(Entity, Ref<CardLabel>, &Interaction)>,
    focus: Option<Res<crate::ui_theme::UiInputCapture>>,
    mut tip: Query<(&mut Text, &mut Visibility, &mut Node), With<CardTip>>,
    sim: Res<SimulationResource>,
    roster: Option<Res<crate::personnel_ui::PersonnelUi>>,
) {
    let Ok((mut text, mut visibility, mut node)) = tip.single_mut() else {
        return;
    };
    if roster
        .as_deref()
        .and_then(crate::personnel_ui::dragging_formations)
        .is_some()
    {
        *hover = default();
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }
    let shelf = hud.rect(HudPanel::CommandCards);
    let focused = focus
        .as_deref()
        .and_then(|capture| capture.focused_button());
    let target = match focused {
        Some(entity) => cards.get(entity).ok(),
        None => cards
            .iter()
            .find(|(_, _, interaction)| **interaction == Interaction::Hovered),
    };
    let card = target.as_ref().map(|(_, card, _)| card);
    let current = card.map(|c| c.id);
    let changed = current != hover.0;
    if changed {
        *hover = (current, default());
    }
    hover.1 += time
        .as_ref()
        .map_or(theme.tooltip_delay, |time| time.delta());
    let Some((rect, condition)) = shelf
        .zip(card.and_then(|c| c.condition))
        .filter(|_| focused.is_some() || hover.1 >= theme.tooltip_delay)
    else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    if changed
        || *visibility != Visibility::Visible
        || sim.is_changed()
        || card.is_some_and(|card| card.is_changed())
    {
        let mut message = String::from("Sub  Direct reports     Bn  On-map battalions");
        if condition.staffing {
            message.push_str("\n!P   Personnel below establishment");
        }
        if condition.stock {
            message.push_str("\n!S   Unit supply stock below capacity");
        }
        let physical_unit = current.is_some_and(|id| {
            sim.state()
                .oob()
                .formation(id)
                .is_some_and(|r| r.unit().is_some())
        });
        let gesture = if physical_unit {
            "\nClick for this unit · Double-click to locate\nCtrl-click to toggle"
        } else {
            "\nClick for the whole command · Double-click to locate HQ\nCtrl-click to toggle · Shift-click for a range"
        };
        message.push_str(gesture);
        if let Some(hint) = card.and_then(|card| card.assignment.as_ref()) {
            message = match hint {
                Ok((summary, _)) => format!(
                    "{}{summary}\nRight-click or Shift+Enter to review a transfer. Ctrl-right-click for quick assignment or a Battalion loan.",
                    Availability::of(hint).mark()
                ),
                Err(reason) => format!("×  {reason}\nChoose another command or use Organise."),
            };
        }
        if let Some(id) = current
            && let Some(record) = sim.state().oob().formation(id)
        {
            let mark = crate::military::symbol(record.kind());
            let name = record.technical_label();
            let officer = sim
                .state()
                .commander_for_formation(id)
                .map_or_else(String::new, |officer| {
                    format!("\n{} {}", officer.rank.label(), officer.name)
                });
            let policy = crate::military::policy(sim.state(), id);
            let review = if policy.ends_with('!') {
                " · Review available"
            } else {
                ""
            };
            let state = sim.state();
            let parent = state.oob().effective_parent(id, state.clock().elapsed());
            let reporting = parent.map_or("Independent", |r| r.technical_label());
            let organic = record
                .administrative_parent()
                .and_then(|id| state.oob().formation(id));
            let relationship = if let Some(home) = organic.filter(|r| !r.is_active()) {
                format!(
                    "Reports to {reporting} · {} disbanded",
                    home.technical_label()
                )
            } else if parent.map(|r| r.id()) != record.administrative_parent() {
                format!(
                    "Reports to {reporting} · Organic command {}",
                    organic.map_or("Independent", |r| r.technical_label())
                )
            } else {
                format!("Reports to {reporting}")
            };
            message =
                format!("{mark}  {name}  ·  {policy}{review}{officer}\n{relationship}\n{message}");
            if let Some(ratio) = card.and_then(|c| c.facts.as_ref()?.ratio) {
                message.push_str(&format!(
                    "\n{} · {}\nGreen left = our attack   ·   Red right = estimated defence",
                    ratio.caption(),
                    operation_status(sim.state(), id),
                ));
            }
        }
        text.set_if_neq(Text::new(message));
    }
    let top = hud
        .rect(HudPanel::Toolbar)
        .map_or(rect.min.y, |bar| bar.min.y.min(rect.min.y));
    let mut left = rect.center().x - 195.;
    if let Some(tray) = hud.rect(HudPanel::CommandTray)
        && tray.max.x + 396. <= rect.max.x
    {
        left = tray.max.x + 6.;
    }
    let width = rect.width().min(390.);
    let left = px(left.clamp(rect.min.x, (rect.max.x - width).max(rect.min.x)));
    let top = px((top - 170.).max(0.));
    if (node.left, node.top, node.width) != (left, top, px(width)) {
        node.left = left;
        node.top = top;
        node.width = px(width);
    }
    visibility.set_if_neq(Visibility::Visible);
}
