//! Anchored access to real shared hexes and separate screen-overlapping counters.
//! Only published rectangles are queried during camera motion. Membership is
//! read from the existing caches when opening or refreshing the bounded list.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::UnitId;

use crate::{
    combat::CombatVisibilityPolicy,
    macro_units::MacroUnitCache,
    operational_ui::{InspectorState, LocalInspection},
    selection::{
        CounterClick, CounterClickTarget, CounterClickTracker, MapSelection, SelectionContext,
        SelectionGestureInput, UiSelectionGesture,
    },
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::{UiButtonEnabled, UiPointerSurface},
    units::micro_stacks::{MicroCounterRegions, MicroStackCache},
};

const PAGE: usize = 6;
const WIDTH: f32 = 266.;
const MAX_FACE_OFFSET: f32 = 150.;

pub(crate) struct CounterAccessPlugin;
impl Plugin for CounterAccessPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<CounterAccess>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PostUpdate,
                (input, project)
                    .chain()
                    .after(crate::selection::PointerUiGeometryResolved)
                    .before(crate::selection::MapHoverResolved)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Component)]
pub(crate) enum AccessAction {
    Open(LocalInspection),
    Group(LocalInspection),
    Unit(UnitId),
    Back,
    Previous,
    Next,
    Close,
    None,
}

#[derive(Component)]
pub(crate) struct AccessMarker;
#[derive(Component)]
struct AccessPanel;
#[derive(Component)]
struct AccessTitle;
#[derive(Component)]
struct AccessAnchor;
#[derive(Component)]
struct AccessRow(usize);

#[derive(Default, Resource)]
pub(crate) struct CounterAccess {
    markers: Vec<Entity>,
    hover: Option<(LocalInspection, Rect)>,
    pub(crate) open: Option<LocalInspection>,
    groups: Vec<LocalInspection>,
    members: Option<LocalInspection>,
    page: usize,
    anchor: Vec2,
    navigation: UiSelectionGesture<AccessAction>,
    hovered_coordinate: Option<ech_core::MicroHexCoord>,
    pointer_blocked: bool,
    clicks: CounterClickTracker,
    pub(crate) rectangle_visits: u64,
    pub(crate) layout_micros: u128,
    pub(crate) membership_source_visits: u64,
    rows_stamp: Option<(
        Option<LocalInspection>,
        u64,
        u64,
        u64,
        CombatVisibilityPolicy,
    )>,
    rows: Vec<(AccessAction, String)>,
}

impl CounterAccess {
    pub(crate) fn hovered_coordinate(&self) -> Option<ech_core::MicroHexCoord> {
        self.hovered_coordinate
    }

    /// Current access controls and panel geometry have priority over world tools.
    /// Physical counter faces are deliberately outside this dedicated blocker.
    pub(crate) fn blocks_map_pointer(&self) -> bool {
        self.pointer_blocked
    }
}

fn button(parent: &mut ChildSpawnerCommands, action: AccessAction, label: &str, width: f32) {
    parent
        .spawn((
            Button,
            action,
            UiButtonEnabled(true),
            Node {
                width: px(width),
                height: px(25.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.10, 0.15, 0.19)),
            BorderColor::all(Color::srgb(0.55, 0.66, 0.70)),
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(Color::srgb(1., 0.97, 0.91)),
        ));
}

fn setup(mut commands: Commands) {
    commands.spawn((
        AccessAnchor,
        GlobalZIndex(15),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            width: px(6.),
            height: px(6.),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BorderColor::all(Color::srgb(1., 0.89, 0.48)),
    ));
    commands
        .spawn((
            AccessPanel,
            UiPointerSurface,
            GlobalZIndex(17),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: px(WIDTH),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                padding: UiRect::all(px(6.)),
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.035, 0.055, 0.065)),
            BorderColor::all(Color::srgb(0.70, 0.78, 0.80)),
        ))
        .with_children(|panel| {
            panel.spawn((
                AccessTitle,
                Text::new("Counter access"),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
            ));
            for index in 0..PAGE {
                panel
                    .spawn((
                        Button,
                        AccessRow(index),
                        AccessAction::None,
                        UiButtonEnabled(false),
                        Node {
                            height: px(32.),
                            width: percent(100.),
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(5.)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.12, 0.18, 0.22)),
                    ))
                    .with_child((
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(12.),
                            ..default()
                        },
                    ));
            }
            panel
                .spawn(Node {
                    column_gap: px(4.),
                    ..default()
                })
                .with_children(|row| {
                    button(row, AccessAction::Back, "Groups", 64.);
                    button(row, AccessAction::Previous, "<", 35.);
                    button(row, AccessAction::Next, ">", 35.);
                    button(row, AccessAction::Close, "Close", 64.);
                });
        });
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

/// Keep one complete counter or stack in the playable rectangle. Only visible
/// anchors may pull an off-edge face inwards. Never move the world anchor.
pub(crate) fn keep_in_map(area: Rect, anchor: Vec2, rect: Rect) -> Rect {
    if !area.contains(anchor) || !area.size().cmpge(rect.size()).all() {
        return rect;
    }
    let delta = (area.min - rect.min).max(Vec2::ZERO) + (area.max - rect.max).min(Vec2::ZERO);
    Rect::from_corners(rect.min + delta, rect.max + delta)
}

/// Formations view projects physical HQs first, then formation presences.
/// Only screen rectangles enter these spatial bins. Accepted faces do not
/// overlap, bounding the number of comparisons per bin at any force size.
#[derive(Default)]
pub(crate) struct CounterSlots {
    occupied: std::collections::HashMap<IVec2, Vec<Rect>>,
}

impl CounterSlots {
    pub(crate) fn clear(&mut self) {
        self.occupied.values_mut().for_each(Vec::clear);
    }

    fn bins(rect: Rect) -> impl Iterator<Item = IVec2> {
        let cell = Vec2::new(96., 48.);
        let min = (rect.min / cell).floor().as_ivec2();
        let max = (rect.max / cell).floor().as_ivec2();
        (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| IVec2::new(x, y)))
    }

    fn blocker(&self, face: Rect) -> Option<Rect> {
        // Deterministic bin and insertion order, independent of hash order.
        let padded = face.inflate(2.);
        Self::bins(padded)
            .filter_map(|bin| self.occupied.get(&bin))
            .flatten()
            .copied()
            .find(|other| intersects(*other, padded))
    }

    fn occupy(&mut self, face: Rect) -> Rect {
        for bin in Self::bins(face) {
            self.occupied.entry(bin).or_default().push(face);
        }
        face
    }

    pub(crate) fn place(&mut self, area: Rect, anchor: Vec2, nominal: Rect) -> Rect {
        // A completely covered presence keeps its own location. Pulling it
        // into the playable view would create false edge stacks while panning.
        if !intersects(area, nominal) || !area.size().cmpge(nominal.size()).all() {
            return nominal;
        }
        let edge = anchor.clamp(area.min, area.max);
        let preferred = keep_in_map(area, edge, nominal);
        let Some(blocker) = self.blocker(preferred) else {
            return self.occupy(preferred);
        };
        let centre = preferred.center();
        let size = preferred.size();
        let separation = (size + blocker.size()) * 0.5 + Vec2::splat(3.);
        let difference = centre - blocker.center();
        // First separate nearly touching neighbours by the smallest local
        // correction, then try a bounded fan. Large moves expose the existing
        // CounterAnchor leader. A saturated fan falls back to the published
        // face and the normal + / Overlaps chooser, never to a missing unit.
        let dx = separation.x.copysign(difference.x) - difference.x;
        let dy = separation.y.copysign(difference.y) - difference.y;
        let nudge = if dx.abs() < dy.abs() {
            Vec2::new(dx, 0.)
        } else {
            Vec2::new(0., dy)
        };
        let row = size.y + 4.;
        let column = size.x + 4.;
        let steps = [
            (0., -1.),
            (0., 1.),
            (-0.5, -1.),
            (0.5, -1.),
            (-0.5, 1.),
            (0.5, 1.),
            (0., -2.),
            (0., 2.),
            (-1., 0.),
            (1., 0.),
            (-1., -1.),
            (1., -1.),
            (-1., 1.),
            (1., 1.),
            (-0.5, -2.),
            (0.5, -2.),
            (-0.5, 2.),
            (0.5, 2.),
            (-1., -2.),
            (1., -2.),
            (-1., 2.),
            (1., 2.),
            (0., -3.),
            (0., 3.),
            (-1.5, 0.),
            (1.5, 0.),
            (-1.5, -1.),
            (1.5, -1.),
            (-1.5, 1.),
            (1.5, 1.),
            (-1., -2.5),
            (1., -2.5),
            (-1., 2.5),
            (1., 2.5),
        ];
        let offsets = std::iter::once(nudge).chain(
            steps
                .into_iter()
                .map(|(x, y)| Vec2::new(x * column, y * row)),
        );
        for offset in offsets {
            let candidate = Rect::from_center_size(centre + offset, size);
            let face = keep_in_map(area, edge, candidate);
            if face.center().distance_squared(anchor) > MAX_FACE_OFFSET * MAX_FACE_OFFSET {
                continue;
            }
            let distance = anchor.distance(anchor.clamp(face.min, face.max));
            if distance > 0. && distance <= crate::counter_style::LEADER_DISTANCE {
                continue;
            }
            if self.blocker(face).is_none() {
                return self.occupy(face);
            }
        }
        preferred
    }
}

/// Keep the small + attached to the same face near a dock or deck. Prefer
/// the right edge, then the left, then a corner within the face itself.
fn access_marker(area: Rect, rect: Rect, slots: &CounterSlots) -> Vec2 {
    let default = Vec2::new(rect.max.x + 2., rect.min.y - 9.);
    if !intersects(area, rect) {
        return default;
    }
    let size = Vec2::new(27., 20.);
    let anchor = rect.center().clamp(area.min, area.max);
    for point in [default, Vec2::new(rect.min.x - size.x - 2., default.y)] {
        let candidate = keep_in_map(area, anchor, Rect::from_corners(point, point + size));
        if !intersects(rect, candidate) && slots.blocker(candidate).is_none() {
            return candidate.min;
        }
    }
    keep_in_map(area, anchor, Rect::from_corners(default, default + size)).min
}

fn overlapping_keys(
    selected: LocalInspection,
    rect: Rect,
    published: &[(LocalInspection, Rect)],
) -> Vec<LocalInspection> {
    let mut choices = vec![selected];
    for (key, candidate) in published {
        let same_local_block = match (selected, *key) {
            (LocalInspection::Micro(selected), LocalInspection::Micro(other)) => {
                selected
                    == crate::units::micro_stacks::StackFilter::local(
                        selected.coordinate,
                        selected.faction(),
                    )
                    && selected.coordinate == other.coordinate
                    && selected.faction() == other.faction()
            }
            _ => false,
        };
        if same_local_block {
            continue;
        }
        if intersects(rect, *candidate) && !choices.contains(key) {
            choices.push(*key);
        }
    }
    choices
}

fn members(key: LocalInspection, micro: &MicroStackCache, macros: &MacroUnitCache) -> Vec<UnitId> {
    match key {
        LocalInspection::Micro(filter) => micro.members(filter),
        LocalInspection::Formation(key) => macros
            .local_formations
            .get(&key)
            .map_or_else(Vec::new, |p| p.units.clone()),
        LocalInspection::Macro(key) => macros
            .summaries
            .get(&key)
            .map_or_else(Vec::new, |p| p.units.clone()),
    }
}

fn group_label(key: LocalInspection, micro: &MicroStackCache, macros: &MacroUnitCache) -> String {
    match key {
        LocalInspection::Micro(filter) => format!(
            "{} | {:?} {},{}",
            micro.access_label(filter),
            filter.faction(),
            filter.coordinate.q(),
            filter.coordinate.r()
        ),
        LocalInspection::Formation(key) => macros.local_formations.get(&key).map_or_else(
            || "Unavailable presence".into(),
            |p| {
                format!(
                    "{} {}\n@ {},{} ({} local)",
                    p.echelon.unwrap_or(""),
                    crate::units::bounded_unit_label(&p.label, 24),
                    p.anchor.q(),
                    p.anchor.r(),
                    p.units.len()
                )
            },
        ),
        LocalInspection::Macro(key) => format!("{:?} macro {}", key.faction, key.macro_id),
    }
}

/// The first line identifies the physical unit. The second keeps its stable
/// ID and location readable even if two long designations abbreviate alike.
fn member_label(state: &ech_sim::GameState, unit: &ech_sim::Unit) -> String {
    let grade = crate::units::physical_grade(unit, state);
    let role = crate::military::role(unit);
    let name = state
        .oob()
        .hq_formation_for_unit(unit.id())
        .map_or_else(|| unit.technical_label(), |f| f.technical_label());
    let position = unit.position();
    format!(
        "{grade} {role}  {}\n#U{}  @ {},{}",
        crate::units::bounded_unit_label(name, 21),
        unit.id().value(),
        position.q(),
        position.r()
    )
}

fn inspect(inspector: &mut InspectorState, key: LocalInspection) {
    match key {
        LocalInspection::Micro(filter) => inspector.focus_micro(filter),
        LocalInspection::Formation(key) => inspector.focus_local_formation(key),
        LocalInspection::Macro(key) => inspector.focus_macro(key),
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    gesture: SelectionGestureInput,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Query<(
        &AccessAction,
        &Interaction,
        &ComputedNode,
        &UiGlobalTransform,
        &Node,
        &InheritedVisibility,
    )>,
    surfaces: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &Node,
            &InheritedVisibility,
        ),
        Or<(With<AccessPanel>, With<AccessMarker>)>,
    >,
    mut access: ResMut<CounterAccess>,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    micro: Res<MicroStackCache>,
    macros: Res<MacroUnitCache>,
    regions: Res<MicroCounterRegions>,
    mut selection: ResMut<MapSelection>,
    mut inspector: ResMut<InspectorState>,
    mut context: SelectionContext,
) {
    access.hovered_coordinate = None;
    access.pointer_blocked = false;
    let Some(mouse) = gesture.mouse.as_deref() else {
        return;
    };
    let physical = windows
        .single()
        .ok()
        .and_then(|w| w.physical_cursor_position());
    let action = buttons.iter().find_map(
        |(action, interaction, computed, transform, node, visibility)| {
            (*action != AccessAction::None
                && node.display != Display::None
                && visibility.get()
                && *interaction != Interaction::None
                && physical.is_some_and(|p| computed.contains_point(*transform, p)))
            .then_some(*action)
        },
    );
    // Access markers on the map are transparent to a terrain tool. Actual
    // popup surfaces continue to capture the whole gesture.
    access.pointer_blocked = action
        .is_some_and(|a| !context.terrain_drafting() || !matches!(a, AccessAction::Open(_)))
        || physical.is_some_and(|point| {
            surfaces.iter().any(|(computed, transform, node, visible)| {
                node.display != Display::None
                    && visible.get()
                    && computed.contains_point(*transform, point)
            })
        });
    if context.terrain_drafting() {
        access.navigation.cancel();
        access.clicks.cancel();
        return;
    }
    // These are dedicated UI actions. A world tool's capture cannot veto their
    // completed gesture; canonical inspection/selection cancels that context.
    if !gesture.allowed() || mouse.pressed(MouseButton::Middle) || mouse.pressed(MouseButton::Right)
    {
        access.navigation.cancel();
        access.clicks.cancel();
        if !gesture.allowed() {
            access.open = None;
        }
        return;
    }
    access.hovered_coordinate = match action {
        Some(AccessAction::Unit(id)) => simulation.unit(id).map(|u| u.position()),
        Some(AccessAction::Open(LocalInspection::Micro(filter))) => Some(filter.coordinate),
        _ => None,
    };
    let navigation = gesture.complete_action(&mut access.navigation, action);
    let target = match action {
        Some(AccessAction::Unit(id)) => Some(CounterClickTarget::Unit(id)),
        _ => None,
    };
    let completed = gesture.observe(&mut access.clicks, target);
    if let (Some(AccessAction::Unit(id)), Some(completed)) = (action, completed) {
        // Revalidate exact cached local membership at release, including visibility.
        if access
            .members
            .is_some_and(|key| members(key, &micro, &macros).contains(&id))
        {
            if completed.click == CounterClick::Double
                && let Some(formation) = simulation.state().oob().hq_formation_for_unit(id)
            {
                context.promote_hq(
                    formation.id(),
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    completed.modifiers.control,
                );
            } else {
                context.select_physical_unit(
                    id,
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    completed.modifiers.counter_unit_action(
                        simulation
                            .unit(id)
                            .is_some_and(|unit| unit.role() == ech_sim::UnitRole::Headquarters),
                    ),
                );
            }
        }
    }
    let Some((pressed, _)) = navigation else {
        return;
    };
    match pressed {
        AccessAction::Open(key) => {
            let published = context
                .overlaps
                .as_deref()
                .map(|o| o.published().collect::<Vec<_>>())
                .unwrap_or_default();
            let rect = published
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, r)| *r)
                .or_else(|| {
                    regions
                        .stacks
                        .iter()
                        .find(|s| LocalInspection::Micro(s.filter) == key)
                        .map(|s| s.rect)
                })
                .or_else(|| access.hover.filter(|(k, _)| *k == key).map(|(_, r)| r));
            access.groups = vec![key];
            if let Some(rect) = rect {
                access.groups = overlapping_keys(key, rect, &published);
                access.anchor = Vec2::new(rect.max.x + 7., rect.min.y);
            }
            access.open = Some(key);
            access.page = 0;
            access.rows_stamp = None;
            access.members = (access.groups.len() == 1).then_some(key);
            context.activate_inspection();
            inspect(&mut inspector, key);
        }
        AccessAction::Group(key) => {
            if !members(key, &micro, &macros).is_empty() {
                access.members = Some(key);
                access.page = 0;
                context.activate_inspection();
                inspect(&mut inspector, key);
            }
        }
        AccessAction::Back => {
            access.members = None;
            access.page = 0;
        }
        AccessAction::Previous => access.page = access.page.saturating_sub(1),
        AccessAction::Next => access.page += 1,
        AccessAction::Close => {
            access.open = None;
            access.members = None;
        }
        AccessAction::Unit(_) | AccessAction::None => {}
    }
}

/// Linear published-geometry query for the pointer, never an all-pairs solver.
fn project(world: &mut World) {
    let started = std::time::Instant::now();
    let viewport = {
        let Ok(window) = world
            .query_filtered::<&Window, With<PrimaryWindow>>()
            .single(world)
        else {
            return;
        };
        let scale = world.resource::<UiScale>().0;
        Vec2::new(window.width(), window.height()) / scale
    };
    let view = Rect::from_corners(Vec2::ZERO, viewport);
    let area = world
        .get_resource::<crate::hud::HudLayout>()
        .and_then(|layout| crate::playable_encounter::usable_map(view, |panel| layout.rect(panel)))
        .unwrap_or(view);
    let published = world
        .resource::<crate::selection::CounterOverlapState>()
        .published()
        .collect::<Vec<_>>();
    let mut markers = world
        .resource::<MicroCounterRegions>()
        .stacks
        .iter()
        .filter(|s| s.members > 1)
        .map(|s| (LocalInspection::Micro(s.filter), s.rect, "+".to_owned()))
        .collect::<Vec<_>>();
    // Freeze the access target during a press; pooled geometry may change while held.
    let holding = world
        .resource::<ButtonInput<MouseButton>>()
        .pressed(MouseButton::Left);
    // Reuse the production layer resolver, including HQ priority over summaries.
    let micro_hover = world.resource::<crate::units::micro_stacks::MicroCounterHover>();
    let resolved_hover = micro_hover
        .target
        .zip(micro_hover.rect)
        .map(|(key, rect)| (LocalInspection::Micro(key), rect))
        .or_else(|| {
            world
                .resource::<crate::formation_overview_ui::FormationCounterHover>()
                .target
                .map(|hover| {
                    (
                        LocalInspection::Formation(hover.key),
                        Rect::from_corners(hover.min, hover.max),
                    )
                })
        })
        .or_else(|| {
            world
                .resource::<crate::macro_overview_ui::MacroCounterHover>()
                .target
                .map(|hover| {
                    (
                        LocalInspection::Macro(hover.key),
                        Rect::from_corners(hover.min, hover.max),
                    )
                })
        });
    if !holding
        && world.resource::<CounterAccess>().open.is_none()
        && let Some((key, rect)) = resolved_hover
    {
        world.resource_mut::<CounterAccess>().hover = Some((key, rect));
    }
    let hover = world
        .resource::<CounterAccess>()
        .hover
        .and_then(|(key, _)| published.iter().find(|(k, _)| *k == key).copied());
    world.resource_mut::<CounterAccess>().hover = hover;
    if let Some((key, rect)) = hover {
        if published.iter().any(|(candidate, _)| *candidate == key) {
            let count = published
                .iter()
                .filter(|(_, other)| intersects(rect, *other))
                .count();
            if count > 1 && !markers.iter().any(|(k, _, _)| *k == key) {
                markers.push((key, rect, format!("+{count}")));
            }
        } else {
            world.resource_mut::<CounterAccess>().hover = None;
        }
    }
    let old = world.resource::<CounterAccess>().markers.len();
    for _ in old..markers.len() {
        let entity = world
            .spawn((
                AccessMarker,
                Button,
                AccessAction::None,
                UiButtonEnabled(true),
                UiPointerSurface,
                GlobalZIndex(15),
                Node {
                    position_type: PositionType::Absolute,
                    width: px(27.),
                    height: px(20.),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.035, 0.06, 0.08)),
            ))
            .with_child((
                Text::new("+"),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
            ))
            .id();
        world.resource_mut::<CounterAccess>().markers.push(entity);
    }
    let entities = world.resource::<CounterAccess>().markers.clone();
    for (index, entity) in entities.into_iter().enumerate() {
        let Some((key, rect, label)) = markers.get(index) else {
            let mut node = world
                .get_mut::<Node>(entity)
                .expect("retained access marker");
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        let point = access_marker(area, *rect, &world.resource::<MicroCounterRegions>().slots);
        let mut node = world
            .get_mut::<Node>(entity)
            .expect("retained access marker");
        let left = px(point.x);
        let top = px(point.y);
        if (node.display, node.left, node.top) != (Display::Flex, left, top) {
            node.display = Display::Flex;
            node.left = left;
            node.top = top;
        }
        world
            .get_mut::<AccessAction>(entity)
            .expect("marker action")
            .set_if_neq(AccessAction::Open(*key));
        let child = world
            .get::<Children>(entity)
            .and_then(|children| children.first())
            .copied();
        if let Some(child) = child {
            let mut text = world.get_mut::<Text>(child).expect("marker label");
            if text.0 != *label {
                text.0.clone_from(label);
            }
        }
    }
    let (open, requested, page, anchor, groups) = {
        let access = world.resource::<CounterAccess>();
        (
            access.open,
            access.members,
            access.page,
            access.anchor,
            access.groups.clone(),
        )
    };
    let occupied_anchor = open.and_then(|key| {
        world
            .resource::<MicroCounterRegions>()
            .stacks
            .iter()
            .find(|s| LocalInspection::Micro(s.filter) == key)
            .map(|s| s.anchor)
    });
    for mut node in world
        .query_filtered::<&mut Node, With<AccessAnchor>>()
        .iter_mut(world)
    {
        let display = if occupied_anchor.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if let Some(point) = occupied_anchor {
            let left = px(point.x - 3.);
            let top = px(point.y - 3.);
            if (node.left, node.top) != (left, top) {
                node.left = left;
                node.top = top;
            }
        }
    }
    let rows_stamp = (
        requested,
        world.resource::<MicroStackCache>().content_generation,
        world.resource::<MacroUnitCache>().generation,
        world
            .resource::<SimulationResource>()
            .state()
            .unit_state_revision(),
        *world.resource::<CombatVisibilityPolicy>(),
    );
    if world.resource::<CounterAccess>().rows_stamp != Some(rows_stamp) {
        let rows = if let Some(key) = requested {
            members(
                key,
                world.resource::<MicroStackCache>(),
                world.resource::<MacroUnitCache>(),
            )
            .into_iter()
            .filter_map(|id| {
                let simulation = world.resource::<SimulationResource>();
                let unit = simulation.unit(id)?;
                if !unit.is_on_map()
                    || !world
                        .resource::<CombatVisibilityPolicy>()
                        .permits(unit.faction())
                {
                    return None;
                }
                Some((
                    AccessAction::Unit(id),
                    member_label(simulation.state(), unit),
                ))
            })
            .collect::<Vec<_>>()
        } else {
            groups
                .into_iter()
                .map(|key| {
                    (
                        AccessAction::Group(key),
                        group_label(
                            key,
                            world.resource::<MicroStackCache>(),
                            world.resource::<MacroUnitCache>(),
                        ),
                    )
                })
                .collect()
        };
        let mut access = world.resource_mut::<CounterAccess>();
        access.membership_source_visits += rows.len() as u64;
        access.rows = rows;
        access.rows_stamp = Some(rows_stamp);
    }
    let rows = world.resource::<CounterAccess>().rows.clone();
    // Short viewports show fewer rows so navigation stays above the deck.
    let page_size = (((area.height() - 66.) / 35.).floor() as usize).clamp(1, PAGE);
    let page = page.min(rows.len().saturating_sub(1) / page_size);
    world.resource_mut::<CounterAccess>().page = page;
    for mut node in world
        .query_filtered::<&mut Node, With<AccessPanel>>()
        .iter_mut(world)
    {
        let display = if open.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        let occupied = rows.len().saturating_sub(page * page_size).min(page_size);
        let size = Vec2::new(WIDTH, 66. + 35. * occupied as f32);
        let bounds = if area.size().cmpge(size).all() {
            area
        } else {
            view
        };
        let point = keep_in_map(
            bounds,
            anchor.clamp(bounds.min, bounds.max),
            Rect::from_corners(anchor, anchor + size),
        )
        .min;
        let left = px(point.x);
        let top = px(point.y);
        if (node.display, node.left, node.top) != (display, left, top) {
            node.display = display;
            node.left = left;
            node.top = top;
        }
    }
    let title = if requested.is_some() {
        "Members | Ctrl toggles"
    } else {
        "Separate counters / locations"
    };
    let title = format!(
        "{title}   {}/{}",
        page + 1,
        rows.len().div_ceil(page_size).max(1)
    );
    for mut text in world
        .query_filtered::<&mut Text, With<AccessTitle>>()
        .iter_mut(world)
    {
        if text.0 != title {
            text.0.clone_from(&title);
        }
    }
    let widgets = world
        .query::<(Entity, &AccessRow, &Children)>()
        .iter(world)
        .map(|(entity, row, children)| (entity, row.0, children.first().copied()))
        .collect::<Vec<_>>();
    for (entity, index, child) in widgets {
        let item = rows
            .get(page * page_size + index)
            .filter(|_| index < page_size);
        let selected = item.is_some_and(|(action, _)| match action {
            AccessAction::Unit(id) => world.resource::<MapSelection>().units().contains(*id),
            _ => false,
        });
        world
            .get_mut::<BackgroundColor>(entity)
            .expect("access row background")
            .set_if_neq(BackgroundColor(if selected {
                Color::srgb(0.18, 0.36, 0.38)
            } else {
                Color::srgb(0.12, 0.18, 0.22)
            }));
        let display = if item.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        let mut node = world.get_mut::<Node>(entity).expect("access row");
        if node.display != display {
            node.display = display;
        }
        world
            .get_mut::<AccessAction>(entity)
            .expect("row action")
            .set_if_neq(item.map_or(AccessAction::None, |(action, _)| *action));
        let mut enabled = world
            .get_mut::<UiButtonEnabled>(entity)
            .expect("row admission");
        if enabled.0 != item.is_some() {
            enabled.0 = item.is_some();
        }
        if let Some(child) = child {
            let label = item.map_or("", |(_, label)| label.as_str());
            let mut text = world.get_mut::<Text>(child).expect("row label");
            if text.0 != label {
                text.0.clear();
                text.0.push_str(label);
            }
        }
    }
    let mut access = world.resource_mut::<CounterAccess>();
    access.rectangle_visits += published.len() as u64;
    access.layout_micros = started.elapsed().as_micros();
}

#[cfg(test)]
pub(crate) fn install_pointer_input_for_test(app: &mut App) {
    app.add_systems(PostUpdate, input.before(crate::selection::MapHoverResolved));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{macro_units::LocalFormationKey, units::micro_stacks::StackFilter};
    use ech_core::MicroHexCoord;
    use ech_sim::{FactionId, FormationId};

    #[test]
    fn stack_access_identifies_each_physical_member_by_grade_profile_and_unit() {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let before = state.clone();
        let mut hqs = 0;
        for unit in state.units().filter(|unit| unit.is_on_map()) {
            let text = member_label(state, unit);
            assert_eq!(text.lines().count(), 2);
            assert!(text.contains(&format!("#U{} ", unit.id().value())));
            if let Some(formation) = state.oob().hq_formation_for_unit(unit.id()) {
                hqs += 1;
                let grade = crate::military::symbol(formation.kind());
                assert!(text.starts_with(&format!("{grade} HQ")));
            } else {
                assert!(text.starts_with("II [X]"));
            }
        }
        assert!(hqs > 0);
        assert_eq!(state, &before);
    }

    #[test]
    fn bounded_slots_keep_dense_hq_and_formation_rows_above_the_deck() {
        use crate::counter_style::{HQ_SIZE as HQ, OPERATIONAL_SIZE as REGIMENT};
        let area = Rect::new(388., 70., 1532., 814.);
        let projected = [
            (HQ, 1045., 684.),
            (HQ, 1066., 719.),
            (HQ, 1109., 719.),
            (HQ, 1024., 788.),
            (HQ, 896., 788.),
            (REGIMENT, 960., 682.),
            (REGIMENT, 1110., 683.),
            (REGIMENT, 939., 717.),
            (REGIMENT, 1045., 752.),
            (REGIMENT, 980., 790.),
            (REGIMENT, 1110., 790.),
            (REGIMENT, 1066., 805.),
        ];
        let mut slots = CounterSlots::default();
        let mut first = Vec::new();
        for attempt in 0..2 {
            slots.clear();
            let mut drawn = Vec::new();
            for (size, x, y) in projected {
                let anchor = Vec2::new(x, y);
                let nominal = Rect::from_center_size(anchor, size);
                let placed = slots.place(area, anchor, nominal);
                assert!(area.contains(placed.min) && area.contains(placed.max));
                assert_eq!(size, placed.size());
                assert!(placed.center().distance(anchor) <= MAX_FACE_OFFSET);
                assert!(
                    !drawn.iter().any(|other| intersects(*other, placed)),
                    "{drawn:?} vs {placed:?}"
                );
                drawn.push(placed);
            }
            if attempt == 0 {
                first = drawn;
            } else {
                assert_eq!(drawn, first);
            }
        }
    }

    #[test]
    fn occupied_stack_clamps_as_one_face_and_its_access_marker_stays_reachable() {
        let area = Rect::new(300., 75., 940., 515.);
        let anchor = Vec2::new(938., 510.);
        let block = Rect::from_center_size(anchor, Vec2::new(112., 78.));
        let adjusted = keep_in_map(area, anchor, block);
        assert_eq!(adjusted.max, area.max);
        assert_eq!(adjusted.size(), block.size());
        let plus = access_marker(area, adjusted, &CounterSlots::default());
        assert!(plus.x + 27. <= adjusted.min.x && area.contains(plus + Vec2::new(27., 20.)));
        assert_eq!(block, keep_in_map(area, area.max + Vec2::ONE, block));
        let oversized = Rect::from_center_size(anchor, area.size() + Vec2::ONE);
        assert_eq!(oversized, keep_in_map(area, anchor, oversized));
    }

    #[test]
    fn saturated_formation_fan_preserves_face_for_the_overlap_chooser() {
        let area = Rect::new(200., 240., 288., 278.);
        let mut slots = CounterSlots::default();
        for _ in 0..128 {
            assert_eq!(slots.place(area, area.center(), area), area);
        }
        // Repeated overflow does not increase the work to place another face.
        assert!(slots.occupied.values().all(|v| v.len() == 1));
        let hidden = Rect::new(100., 100., 180., 132.);
        assert_eq!(slots.place(area, hidden.center(), hidden), hidden);
    }

    #[derive(Default, Debug, Eq, PartialEq, Resource)]
    struct AccessChanges {
        nodes: usize,
        texts: usize,
        admission: usize,
    }

    fn count_access_changes(
        nodes: Query<(), Changed<Node>>,
        texts: Query<(), Changed<Text>>,
        admission: Query<(), Changed<UiButtonEnabled>>,
        mut changes: ResMut<AccessChanges>,
    ) {
        *changes = AccessChanges {
            nodes: nodes.iter().count(),
            texts: texts.iter().count(),
            admission: admission.iter().count(),
        };
    }

    #[test]
    fn access_projection_keeps_idle_widgets_clean_and_reprojects_without_membership_work() {
        use crate::{
            formation_overview_ui::FormationCounterHover,
            macro_overview_ui::MacroCounterHover,
            selection::CounterOverlapState,
            units::micro_stacks::{LocalStackRegion, MicroCounterHover},
        };
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut macros = MacroUnitCache::default();
        macros.refresh(&before, None, CombatVisibilityPolicy::default());
        let macro_key = LocalInspection::Macro(
            *macros
                .summaries
                .iter()
                .max_by_key(|(_, summary)| summary.units.len())
                .expect("fixture has cached macro members")
                .0,
        );
        let local_key = LocalInspection::Micro(StackFilter::local(
            MicroHexCoord::new(-2, 1),
            FactionId::SideA,
        ));
        let LocalInspection::Micro(filter) = local_key else {
            unreachable!()
        };
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(macros)
            .insert_resource(MicroCounterRegions {
                stacks: vec![LocalStackRegion {
                    filter,
                    rect: Rect::from_corners(Vec2::new(100., 100.), Vec2::new(180., 132.)),
                    anchor: Vec2::new(140., 116.),
                    members: 2,
                    headquarters: 1,
                }],
                ..default()
            })
            .init_resource::<CounterAccess>()
            .init_resource::<CounterOverlapState>()
            .init_resource::<MicroStackCache>()
            .init_resource::<MicroCounterHover>()
            .init_resource::<FormationCounterHover>()
            .init_resource::<MacroCounterHover>()
            .init_resource::<CombatVisibilityPolicy>()
            .init_resource::<MapSelection>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<UiScale>()
            .init_resource::<AccessChanges>()
            .add_systems(Startup, setup)
            .add_systems(PostUpdate, project)
            .add_systems(Last, count_access_changes);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        assert_eq!(app.world().resource::<CounterAccess>().markers.len(), 1);
        // Closed and open panels both retain their rows. Neither may dirty
        // layout or text on idle frames after its first projection settles.
        for open in [false, true] {
            if open {
                let mut access = app.world_mut().resource_mut::<CounterAccess>();
                access.open = Some(local_key);
                access.members = Some(macro_key);
                access.groups = vec![local_key, macro_key];
                access.anchor = Vec2::new(180., 132.);
                app.update();
                assert!(!app.world().resource::<CounterAccess>().rows.is_empty());
            }
            let visits = app
                .world()
                .resource::<CounterAccess>()
                .membership_source_visits;
            for _ in 0..8 {
                app.update();
                assert_eq!(
                    *app.world().resource::<AccessChanges>(),
                    AccessChanges::default(),
                    "unchanged retained widgets must stay clean (open={open})"
                );
                assert_eq!(
                    app.world()
                        .resource::<CounterAccess>()
                        .membership_source_visits,
                    visits
                );
            }
        }
        let visits = app
            .world()
            .resource::<CounterAccess>()
            .membership_source_visits;
        // A camera-only geometry publication moves just the marker and the
        // occupied-hex anchor; cached rows, text, and admission remain unchanged.
        {
            let mut regions = app.world_mut().resource_mut::<MicroCounterRegions>();
            let stack = &mut regions.stacks[0];
            stack.rect.min.x += 20.;
            stack.rect.max.x += 20.;
            stack.anchor.x += 20.;
        }
        app.update();
        assert_eq!(
            *app.world().resource::<AccessChanges>(),
            AccessChanges {
                nodes: 2,
                ..default()
            }
        );
        assert_eq!(
            app.world()
                .resource::<CounterAccess>()
                .membership_source_visits,
            visits
        );
        app.update();
        assert_eq!(
            *app.world().resource::<AccessChanges>(),
            AccessChanges::default()
        );
        // Off-screen markers stay retained and clean after being hidden once.
        app.world_mut()
            .resource_mut::<MicroCounterRegions>()
            .stacks
            .clear();
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<AccessChanges>(),
            AccessChanges::default()
        );
        assert_eq!(app.world().resource::<CounterAccess>().markers.len(), 1);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn access_overlap_keeps_neighbouring_hexes_and_split_presences_distinct() {
        let a = LocalInspection::Micro(StackFilter::local(
            MicroHexCoord::new(-2, 1),
            FactionId::SideA,
        ));
        let b = LocalInspection::Micro(StackFilter::local(
            MicroHexCoord::new(-1, 1),
            FactionId::SideA,
        ));
        let formation = |id| {
            LocalInspection::Formation(LocalFormationKey {
                faction: FactionId::SideA,
                formation: Some(FormationId::new(110)),
                component: UnitId::new(id),
            })
        };
        let c = formation(1001);
        let d = formation(1004);
        let rect = Rect::from_corners(Vec2::ZERO, Vec2::new(80., 32.));
        let nearby = Rect::from_corners(Vec2::new(60., 0.), Vec2::new(140., 32.));
        let far = Rect::from_corners(Vec2::new(300., 0.), Vec2::new(380., 32.));
        let published = [
            (a, rect),
            (b, nearby),
            (c, rect),
            (d, rect),
            (a, rect),
            (formation(1007), far),
        ];
        assert_eq!(overlapping_keys(a, rect, &published), vec![a, b, c, d]);
        // Identical screen anchors do not merge distinct local presence identities.
        assert_ne!(c, d);
    }

    #[test]
    fn access_navigation_cancels_if_pool_row_changes_or_pointer_drags() {
        use crate::selection::SelectionModifiers;
        let mut gesture = UiSelectionGesture::<AccessAction>::default();
        let mut mouse = ButtonInput::default();
        let first = Some(AccessAction::Unit(UnitId::new(1001)));
        let replacement = Some(AccessAction::Unit(UnitId::new(1002)));
        mouse.press(MouseButton::Left);
        assert!(
            gesture
                .observe(
                    &mouse,
                    first,
                    Some(Vec2::ZERO),
                    SelectionModifiers::default(),
                    true
                )
                .is_none()
        );
        mouse.clear();
        mouse.release(MouseButton::Left);
        assert!(
            gesture
                .observe(
                    &mouse,
                    replacement,
                    Some(Vec2::ZERO),
                    SelectionModifiers::default(),
                    true
                )
                .is_none()
        );
        mouse.clear();
        mouse.press(MouseButton::Left);
        gesture.observe(
            &mouse,
            first,
            Some(Vec2::ZERO),
            SelectionModifiers::default(),
            true,
        );
        mouse.clear();
        gesture.observe(
            &mouse,
            first,
            Some(Vec2::new(20., 0.)),
            SelectionModifiers::default(),
            true,
        );
        mouse.release(MouseButton::Left);
        assert!(
            gesture
                .observe(
                    &mouse,
                    first,
                    Some(Vec2::ZERO),
                    SelectionModifiers::default(),
                    true
                )
                .is_none()
        );
    }

    #[test]
    fn completed_access_browse_clears_armed_tools_and_preserves_exact_sources() {
        use crate::{
            operational_ui::{FormationSelection, InspectorFocus},
            simulation::CommandQueue,
            toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
        };
        for armed in [ActiveMapTool::Move, ActiveMapTool::Attack] {
            for choose_group in [false, true] {
                let simulation = SimulationResource::provisional();
                let before = simulation.state().clone();
                let mut macros = MacroUnitCache::default();
                macros.refresh(&before, None, CombatVisibilityPolicy::default());
                let key = LocalInspection::Macro(
                    *macros
                        .summaries
                        .iter()
                        .find(|(_, summary)| summary.units.contains(&UnitId::new(1090)))
                        .expect("fixture HQ has cached macro membership")
                        .0,
                );
                let action = if choose_group {
                    AccessAction::Group(key)
                } else {
                    AccessAction::Open(key)
                };
                let mut selection = MapSelection::default();
                selection.select_unit(UnitId::new(1090), FactionId::SideA, false);
                selection.select_unit(UnitId::new(1190), FactionId::SideA, true);
                let mut formations = FormationSelection::default();
                formations.select(FormationId::new(130));
                let mut toolbar = ToolbarState::default();
                toolbar.activate(ToolbarContext::UnitSelection);
                let mut front_line = crate::frontline::FrontLineToolState::default();
                front_line.select_order(Some(ech_sim::FrontLineOrderId::new(123)));
                let access = if choose_group {
                    CounterAccess {
                        open: Some(key),
                        groups: vec![key],
                        ..default()
                    }
                } else {
                    CounterAccess::default()
                };
                let mut app = App::new();
                app.insert_resource(simulation)
                    .insert_resource(macros)
                    .insert_resource(selection)
                    .insert_resource(formations)
                    .insert_resource(toolbar)
                    .insert_resource(front_line)
                    .insert_resource(access)
                    .insert_resource(armed)
                    .init_resource::<MicroStackCache>()
                    .init_resource::<MicroCounterRegions>()
                    .init_resource::<CombatVisibilityPolicy>()
                    .init_resource::<InspectorState>()
                    .init_resource::<CommandQueue>()
                    .init_resource::<ButtonInput<MouseButton>>()
                    .init_resource::<ButtonInput<KeyCode>>()
                    .add_systems(PostUpdate, input);
                let mut window = Window {
                    focused: true,
                    ..default()
                };
                window.set_cursor_position(Some(Vec2::new(100., 100.)));
                app.world_mut().spawn((window, PrimaryWindow));
                let button = app
                    .world_mut()
                    .spawn((
                        action,
                        Interaction::Pressed,
                        ComputedNode {
                            size: Vec2::new(80., 25.),
                            ..default()
                        },
                        UiGlobalTransform::from_xy(100., 100.),
                        Node::default(),
                        InheritedVisibility::VISIBLE,
                    ))
                    .id();
                app.world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(MouseButton::Left);
                app.update();
                assert_eq!(
                    *app.world().resource::<ActiveMapTool>(),
                    armed,
                    "press alone does not browse"
                );
                assert_eq!(
                    app.world().resource::<InspectorState>().focus(),
                    InspectorFocus::Unit
                );
                {
                    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                    mouse.clear();
                    mouse.release(MouseButton::Left);
                }
                *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Hovered;
                app.update();
                assert_eq!(
                    *app.world().resource::<ActiveMapTool>(),
                    ActiveMapTool::None
                );
                assert_eq!(
                    app.world().resource::<ToolbarState>().context(),
                    ToolbarContext::Hidden
                );
                assert_eq!(
                    app.world()
                        .resource::<crate::frontline::FrontLineToolState>()
                        .selected_order(),
                    None
                );
                assert_eq!(
                    app.world().resource::<InspectorState>().focus(),
                    InspectorFocus::Local
                );
                assert_eq!(
                    app.world()
                        .resource::<MapSelection>()
                        .units()
                        .iter()
                        .collect::<Vec<_>>(),
                    [UnitId::new(1090), UnitId::new(1190)]
                );
                assert_eq!(
                    app.world()
                        .resource::<FormationSelection>()
                        .iter()
                        .collect::<Vec<_>>(),
                    [FormationId::new(130)]
                );
                assert!(app.world().resource::<CommandQueue>().is_empty());
                assert_eq!(
                    app.world().resource::<SimulationResource>().state(),
                    &before
                );
            }
        }
    }
}
