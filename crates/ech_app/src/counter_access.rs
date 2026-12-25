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
    units::micro_stacks::MicroStackCache,
};

const PAGE: usize = 6;
const WIDTH: f32 = 314.;
const ROW_HEIGHT: f32 = 54.;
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
                    .after(crate::selection::resolve_counter_overlaps)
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
    SelectAll(LocalInspection),
    Back,
    Previous,
    Next,
    Close,
    None,
}

impl AccessAction {
    pub(crate) fn help(self) -> &'static str {
        match self {
            Self::Open(_) => "Browse this stack without changing the selection.",
            Self::Group(_) => {
                "Inspect this location separately. Nearby counters keep their own members."
            }
            Self::Unit(_) => {
                "Click to select this unit. Ctrl-click toggles it. Double-click an HQ for its command. Parent selects the effective command."
            }
            Self::SelectAll(_) => {
                "Select all members in this list across pages. Ctrl or Shift adds them to a selection of the same side. Parent promotes the selection."
            }
            Self::Back => {
                "Choose another overlapping location. Available when several faces overlap."
            }
            Self::Previous => "Show the previous page. Unavailable on the first page.",
            Self::Next => "Show the next page. Unavailable on the last page.",
            Self::Close => "Dismiss this list and keep your selection. Click outside to close it.",
            Self::None => "",
        }
    }
}

#[derive(Component)]
pub(crate) struct AccessMarker;
#[derive(Component)]
struct SelectAllButton;

#[derive(Eq, PartialEq)]
struct RowsStamp {
    members: Option<LocalInspection>,
    page: usize,
    page_size: usize,
    facts: MemberFacts,
    macro_generation: u64,
}

/// All changes that can affect a visible member's identity, readiness or duty.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct MemberFacts {
    revisions: [u64; 10],
    policy: CombatVisibilityPolicy,
}
impl MemberFacts {
    pub(crate) fn new(
        state: &ech_sim::GameState,
        generation: u64,
        policy: CombatVisibilityPolicy,
    ) -> Self {
        Self {
            revisions: [
                generation,
                state.occupancy_revision(),
                state.unit_state_revision(),
                state.oob_structure_revision(),
                state.operational_membership_revision(),
                state.oob().operational_revision_at(state.clock().elapsed()),
                state.front_line_revision(),
                state.offensive_plan_revision(),
                state.combat_revision(),
                state.personnel_revision(),
            ],
            policy,
        }
    }
}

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
    all_pressed: Option<Vec<UnitId>>,
    pub(crate) open: Option<LocalInspection>,
    groups: Vec<LocalInspection>,
    members: Option<LocalInspection>,
    page: usize,
    displayed: bool,
    navigation: UiSelectionGesture<AccessAction>,
    hovered_coordinate: Option<ech_core::MicroHexCoord>,
    pointer_blocked: bool,
    clicks: CounterClickTracker,
    pub(crate) rectangle_visits: u64,
    pub(crate) layout_micros: u128,
    pub(crate) membership_source_visits: u64,
    rows_stamp: Option<RowsStamp>,
    total: usize,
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

fn button(
    parent: &mut ChildSpawnerCommands,
    action: AccessAction,
    label: &str,
    width: f32,
) -> Entity {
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
        ))
        .id()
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
                            height: px(ROW_HEIGHT),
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
                        TextLayout::no_wrap(),
                        bevy::text::LineHeight::Px(16.),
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
                    let all = button(row, AccessAction::None, "Select all", 76.);
                    row.commands().entity(all).insert(SelectAllButton);
                    button(row, AccessAction::Back, "Groups", 60.);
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
        // face and the normal overlap chooser, never to a missing unit.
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

fn members<'a>(
    key: LocalInspection,
    micro: &MicroStackCache,
    macros: &'a MacroUnitCache,
) -> std::borrow::Cow<'a, [UnitId]> {
    use std::borrow::Cow;
    match key {
        LocalInspection::Micro(filter) => Cow::Owned(micro.members(filter)),
        LocalInspection::Formation(key) => Cow::Borrowed(
            macros
                .local_presence(&key)
                .map_or(&[], |p| p.units.as_slice()),
        ),
        LocalInspection::Macro(key) => Cow::Borrowed(
            macros
                .summaries
                .get(&key)
                .map_or(&[], |p| p.units.as_slice()),
        ),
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
        LocalInspection::Formation(key) => macros.local_presence(&key).map_or_else(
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

/// Shared by the delayed map hint and the bounded panel. Read only the visible rows.
pub(crate) fn member_label(state: &ech_sim::GameState, unit: &ech_sim::Unit) -> String {
    use crate::units::bounded_unit_label;
    let grade = crate::units::physical_grade(unit, state);
    let role = crate::military::role(unit);
    let oob = state.oob();
    let hq = oob.hq_formation_for_unit(unit.id());
    let name = hq.map_or_else(|| unit.technical_label(), |f| f.technical_label());
    let parent = hq
        .or_else(|| oob.battalion_formation_for_unit(unit.id()))
        .and_then(|child| oob.effective_parent(child.id(), state.clock().elapsed()))
        .map_or_else(
            || "Independent".to_owned(),
            |p| {
                format!(
                    "F{} {}",
                    p.id().value(),
                    bounded_unit_label(p.technical_label(), 21)
                )
            },
        );
    let duty = state.unit_duty(unit.id());
    let duty = if let Some(journey) = state.redeployment(unit.id()) {
        use ech_sim::RedeploymentPhase::*;
        match journey.phase {
            Preparing => "Preparing",
            Travelling => "Transport",
            Reassembling => "Reassembling",
            Interrupted => "Interrupted",
            Arrived => "Arrived",
        }
    } else {
        duty.as_ref().map_or("Unknown", |d| {
            if d.manual_protected {
                "Manual"
            } else {
                d.role.label()
            }
        })
    };
    let position = unit.position();
    let strength = u32::from(unit.strength().value()) * 100
        / u32::from(unit.maximum_strength().value()).max(1);
    let organisation = match unit.maximum_organisation().value() {
        0 => "N/A".to_owned(),
        max => format!(
            "{}%",
            u32::from(unit.organisation().value()) * 100 / u32::from(max)
        ),
    };
    format!(
        "{grade} {role}  #U{}  {}\nParent  {parent}  @ {},{}\nSTR {strength}%   ORG {organisation}   {} / {}",
        unit.id().value(),
        bounded_unit_label(name, 23),
        position.q(),
        position.r(),
        bounded_unit_label(duty, 12),
        crate::units::micro_stacks::activity(unit, state).label()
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
    battle: Option<Res<crate::combat::CombatPointerCapture>>,
    gesture: SelectionGestureInput,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Query<(
        &AccessAction,
        &Interaction,
        &ComputedNode,
        &UiGlobalTransform,
        &Node,
        &InheritedVisibility,
        Option<&UiButtonEnabled>,
    )>,
    surfaces: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &Node,
            &InheritedVisibility,
        ),
        With<AccessPanel>,
    >,
    mut access: ResMut<CounterAccess>,
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    micro: Res<MicroStackCache>,
    macros: Res<MacroUnitCache>,
    scroll: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    mut selection: ResMut<MapSelection>,
    mut inspector: ResMut<InspectorState>,
    mut context: SelectionContext,
) {
    access.hovered_coordinate = None;
    access.pointer_blocked = false;
    if battle
        .as_deref()
        .is_some_and(|b| b.marker_under_pointer().is_some())
    {
        access.clicks.cancel();
        return;
    }
    let Some(mouse) = gesture.mouse.as_deref() else {
        return;
    };
    let physical = windows
        .single()
        .ok()
        .and_then(|w| w.physical_cursor_position());
    let action = buttons.iter().find_map(
        |(action, interaction, computed, transform, node, visibility, enabled)| {
            (*action != AccessAction::None
                && enabled.is_none_or(|state| state.0)
                && node.display != Display::None
                && visibility.get()
                && *interaction != Interaction::None
                && physical.is_some_and(|p| computed.contains_point(*transform, p)))
            .then_some(*action)
        },
    );
    // World faces stay transparent to drawing tools. The panel always captures its interior.
    access.pointer_blocked = action
        .is_some_and(|a| !context.terrain_drafting() || !matches!(a, AccessAction::Open(_)))
        || physical.is_some_and(|point| {
            surfaces.iter().any(|(computed, transform, node, visible)| {
                node.display != Display::None
                    && visible.get()
                    && computed.contains_point(*transform, point)
            })
        });
    if !access.pointer_blocked
        && (mouse.just_pressed(MouseButton::Left) || mouse.just_pressed(MouseButton::Right))
    {
        access.open = None;
    }
    if access.pointer_blocked
        && let Some(scroll) = scroll.as_deref()
        && scroll.delta.y != 0.
    {
        access.page = if scroll.delta.y < 0. {
            access.page.saturating_add(1)
        } else {
            access.page.saturating_sub(1)
        };
        access.navigation.cancel();
        access.clicks.cancel();
        return;
    }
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
    // The renderer has already applied the canonical singleton / HQ gesture.
    // Open a list only for a shared face or genuinely distinct overlaps.
    if let Some(overlaps) = context.overlaps.as_deref()
        && let Some(key) = overlaps.clicked
        && (overlaps.choices.len() > 1
            || matches!(key, LocalInspection::Micro(filter) if micro.members(filter).len() > 1))
    {
        access.open = Some(key);
        access.groups.clone_from(&overlaps.choices);
        access.members = (access.groups.len() == 1).then_some(key);
        access.page = 0;
        access.rows_stamp = None;
        access.navigation.cancel();
        access.clicks.cancel();
        return;
    }
    // Tab focus synthesises Pressed on one enabled button without moving
    // the pointer. Route it through the same live membership checks.
    let keyboard = gesture
        .keyboard_activation()
        .then(|| {
            buttons
                .iter()
                .find_map(|(action, interaction, _, _, node, visible, enabled)| {
                    (*interaction == Interaction::Pressed
                        && *action != AccessAction::None
                        && node.display != Display::None
                        && visible.get()
                        && enabled.is_none_or(|state| state.0))
                    .then_some(*action)
                })
        })
        .flatten();
    access.hovered_coordinate = match action {
        Some(AccessAction::Unit(id)) => simulation.unit(id).map(|u| u.position()),
        Some(AccessAction::Open(LocalInspection::Micro(filter))) => Some(filter.coordinate),
        _ => None,
    };
    let action = keyboard.or(action);
    if mouse.just_pressed(MouseButton::Left) || keyboard.is_some() {
        access.all_pressed = match action {
            Some(AccessAction::SelectAll(key)) => Some(members(key, &micro, &macros).into_owned()),
            _ => None,
        };
    }
    let navigation = keyboard
        .map(|key| (key, gesture.modifiers()))
        .or_else(|| gesture.complete_action(&mut access.navigation, action));
    let target = match action {
        Some(AccessAction::Unit(id)) => Some(CounterClickTarget::Unit(id)),
        _ => None,
    };
    let completed = if keyboard.is_some() {
        access.navigation.cancel();
        access.clicks.cancel();
        Some(crate::selection::CompletedSelectionClick {
            click: CounterClick::Single,
            modifiers: gesture.modifiers(),
        })
    } else {
        gesture.observe(&mut access.clicks, target)
    };
    if let (Some(AccessAction::Unit(id)), Some(completed)) = (action, completed) {
        // Revalidate exact cached local membership at release, including visibility.
        if simulation
            .unit(id)
            .is_some_and(|unit| unit.is_on_map() && policy.permits(unit.faction()))
            && access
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
    let Some((pressed, modifiers)) = navigation else {
        return;
    };
    match pressed {
        AccessAction::Open(key) => {
            access.groups = vec![key];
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
        AccessAction::SelectAll(key) => {
            let ids = members(key, &micro, &macros);
            if access.members == Some(key)
                && access.all_pressed.take().as_deref() == Some(ids.as_ref())
                && let Some(&primary) = ids.first()
                && ids.iter().all(|&id| {
                    simulation
                        .unit(id)
                        .is_some_and(|unit| unit.is_on_map() && policy.permits(unit.faction()))
                })
            {
                context.select_physical_range(
                    primary,
                    ids.iter().copied(),
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    modifiers.control || modifiers.shift,
                );
            }
        }
        AccessAction::Back => {
            access.members = None;
            access.page = 0;
        }
        AccessAction::Previous => access.page = access.page.saturating_sub(1),
        AccessAction::Next => access.page = access.page.saturating_add(1),
        AccessAction::Close => {
            access.open = None;
            access.members = None;
        }
        AccessAction::Unit(_) | AccessAction::None => {}
    }
}

/// No per-face UI or world traversal while closed. An open list projects one
/// published face and reads at most one page of labels, even on a large macro.
fn project(world: &mut World) {
    let started = std::time::Instant::now();
    world.resource_scope(|world, mut access: Mut<CounterAccess>| {
        let source = access.open.and_then(|key| {
            let mut published = world
                .resource::<crate::selection::CounterOverlapState>()
                .published();
            published.find(|(candidate, _)| {
                access.rectangle_visits += 1;
                *candidate == key
            })
        });
        if let Some((key, face)) = source {
            project_open(world, &mut access, key, face);
        } else {
            // Zoom, departure and removal dismiss stale lists without touching the roster.
            access.open = None;
            if access.displayed {
                for mut node in world
                    .query_filtered::<&mut Node, Or<(With<AccessPanel>, With<AccessAnchor>)>>()
                    .iter_mut(world)
                {
                    node.display = Display::None;
                }
                access.displayed = false;
                access.members = None;
                access.all_pressed = None;
                access.rows_stamp = None;
                access.rows.clear();
                access.groups.clear();
                access.clicks.cancel();
                access.navigation.cancel();
            }
        }
        access.layout_micros = started.elapsed().as_micros();
    });
}

fn project_open(
    world: &mut World,
    access: &mut CounterAccess,
    source: LocalInspection,
    face: Rect,
) {
    let Ok(window) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
    else {
        return;
    };
    let viewport = Vec2::new(window.width(), window.height()) / world.resource::<UiScale>().0;
    let view = Rect::from_corners(Vec2::ZERO, viewport);
    let area = world
        .get_resource::<crate::hud::HudLayout>()
        .and_then(|layout| crate::playable_encounter::usable_map(view, |panel| layout.rect(panel)))
        .unwrap_or(view);
    let page_size = (((area.height() - 66.) / (ROW_HEIGHT + 3.)).floor() as usize).clamp(1, PAGE);
    let state = world.resource::<SimulationResource>().state();
    let micro = world.resource::<MicroStackCache>();
    let macros = world.resource::<MacroUnitCache>();
    let policy = *world.resource::<CombatVisibilityPolicy>();
    let mut stamp = RowsStamp {
        members: access.members,
        page: access.page,
        page_size,
        facts: MemberFacts::new(state, micro.content_generation, policy),
        macro_generation: macros.generation,
    };
    if access.rows_stamp.as_ref() != Some(&stamp) {
        let ids = access.members.map(|key| members(key, micro, macros));
        access.total = ids.as_deref().map_or(access.groups.len(), <[UnitId]>::len);
        access.page = access.page.min(access.total.saturating_sub(1) / page_size);
        stamp.page = access.page;
        let start = access.page * page_size;
        let range = start..(start + page_size).min(access.total);
        access.rows.clear();
        if let Some(ids) = ids {
            access
                .rows
                .extend(ids.get(range).unwrap_or_default().iter().filter_map(|&id| {
                    let unit = state
                        .unit(id)
                        .filter(|u| u.is_on_map() && policy.permits(u.faction()))?;
                    Some((AccessAction::Unit(id), member_label(state, unit)))
                }));
        } else {
            access.rows.extend(
                access
                    .groups
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .map(|&key| (AccessAction::Group(key), group_label(key, micro, macros))),
            );
        }
        access.membership_source_visits += access.rows.len() as u64;
        access.rows_stamp = Some(stamp);
        let description = if access.members.is_some() {
            "Members"
        } else {
            "Overlapping locations"
        };
        let title = format!(
            "{description} ({})   {}/{}   {}",
            access.total,
            access.page + 1,
            access.total.div_ceil(page_size).max(1),
            if access.members.is_some() {
                "Ctrl toggles   2x HQ promotes"
            } else {
                "Choose one"
            }
        );
        for mut text in world
            .query_filtered::<&mut Text, With<AccessTitle>>()
            .iter_mut(world)
        {
            if text.0 != title {
                text.0.clone_from(&title);
            }
        }
    }
    let rows = &access.rows;
    let size = Vec2::new(WIDTH, 66. + (ROW_HEIGHT + 3.) * rows.len() as f32);
    let bounds = if area.size().cmpge(size).all() {
        area
    } else {
        view
    };
    let left = if face.max.x + 7. + WIDTH <= bounds.max.x {
        face.max.x + 7.
    } else {
        face.min.x - WIDTH - 7.
    };
    let point = Vec2::new(left, face.min.y).clamp(bounds.min, (bounds.max - size).max(bounds.min));
    for (mut node, anchor) in world.query_filtered::<(&mut Node,Has<AccessAnchor>),Or<(With<AccessPanel>,With<AccessAnchor>)>>().iter_mut(world) {
        let point = if anchor {face.center() - Vec2::splat(3.)} else {point};
        if (node.display,node.left,node.top) != (Display::Flex,px(point.x),px(point.y)) {
            node.display=Display::Flex;
            node.left=px(point.x);
            node.top=px(point.y);
        }
    }
    access.displayed = true;
    for (mut action, mut enabled, all, mut background) in world
        .query_filtered::<(
            &mut AccessAction,
            &mut UiButtonEnabled,
            Has<SelectAllButton>,
            &mut BackgroundColor,
        ), Without<AccessRow>>()
        .iter_mut(world)
    {
        if all {
            action.set_if_neq(AccessAction::SelectAll(access.members.unwrap_or(source)));
        }
        let active = match *action {
            AccessAction::SelectAll(_) => access.members.is_some() && !rows.is_empty(),
            AccessAction::Back => access.members.is_some() && access.groups.len() > 1,
            AccessAction::Previous => access.page > 0,
            AccessAction::Next => (access.page + 1) * page_size < access.total,
            _ => true,
        };
        if enabled.0 != active {
            enabled.0 = active;
        }
        background.set_if_neq(BackgroundColor(if !active {
            Color::srgb(0.06, 0.08, 0.09)
        } else if all {
            Color::srgb(0.10, 0.31, 0.33)
        } else {
            Color::srgb(0.10, 0.15, 0.19)
        }));
    }
    let widgets = world
        .query::<(Entity, &AccessRow, &Children)>()
        .iter(world)
        .map(|(entity, row, children)| (entity, row.0, children.first().copied()))
        .collect::<Vec<_>>();
    for (entity, index, child) in widgets {
        let item = rows.get(index);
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
}

#[cfg(test)]
pub(crate) fn install_pointer_input_for_test(app: &mut App) {
    app.add_systems(PostUpdate, input.before(crate::selection::MapHoverResolved));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        macro_units::LocalFormationKey,
        units::micro_stacks::{MicroCounterRegions, StackFilter},
    };
    use ech_core::MicroHexCoord;
    use ech_sim::{FactionId, FormationId};

    #[test]
    fn stack_face_keeps_exact_mixed_members_and_reuses_hq_and_control_gestures() {
        use crate::operational_ui::FormationSelection;
        use crate::selection::{CounterOverlapState, resolve_counter_overlaps};
        use crate::simulation::CommandQueue;
        use ech_sim::{MovementProfile, Unit};
        for (side, hq) in [
            (FactionId::SideA, UnitId::new(1090)),
            (FactionId::SideB, UnitId::new(2090)),
        ] {
            let mut state = SimulationResource::provisional().state().clone();
            let hex = state.unit(hq).unwrap().position();
            let formation = state.oob().hq_formation_for_unit(hq).unwrap().id();
            let bn = UnitId::new(99101);
            state
                .insert_unit(Unit::new(
                    bn,
                    side,
                    "Independent BN",
                    hex,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            let mut cache = MicroStackCache::default();
            cache.refresh_for_test(&state);
            let key = LocalInspection::Micro(StackFilter::local(hex, side));
            let mut overlaps = CounterOverlapState::default();
            overlaps.publish(
                crate::overview::RepresentationLevel::Tactical,
                [(key, Rect::new(120., 90., 210., 128.))],
            );
            overlaps.request(key);
            let mut app = App::new();
            app.insert_resource(SimulationResource::new(state.clone()))
                .insert_resource(cache)
                .insert_resource(overlaps)
                .init_resource::<CounterAccess>()
                .init_resource::<MacroUnitCache>()
                .init_resource::<MapSelection>()
                .init_resource::<FormationSelection>()
                .init_resource::<InspectorState>()
                .init_resource::<CommandQueue>()
                .init_resource::<CombatVisibilityPolicy>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .add_systems(PostUpdate, (resolve_counter_overlaps, input).chain());
            let mut window = Window {
                focused: true,
                ..default()
            };
            window.set_cursor_position(Some(Vec2::splat(100.)));
            let window = app.world_mut().spawn((window, PrimaryWindow)).id();
            let button = app
                .world_mut()
                .spawn((
                    AccessAction::None,
                    Interaction::None,
                    ComputedNode {
                        size: Vec2::new(80., 25.),
                        ..default()
                    },
                    UiGlobalTransform::from_xy(100., 100.),
                    Node::default(),
                    InheritedVisibility::VISIBLE,
                ))
                .id();
            app.update();
            assert_eq!(app.world().resource::<CounterAccess>().members, Some(key));
            assert!(app.world().resource::<MapSelection>().units().is_empty());
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .set_cursor_position(None);
            app.world_mut()
                .entity_mut(button)
                .insert((AccessAction::Unit(bn), Interaction::Pressed));
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Enter);
            app.update();
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .single_selected_unit(),
                Some(bn)
            );
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .set_cursor_position(Some(Vec2::splat(100.)));
            let click = |app: &mut App, action, ctrl| {
                *app.world_mut().get_mut::<AccessAction>(button).unwrap() = action;
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.reset_all();
                if ctrl {
                    keys.press(KeyCode::ControlLeft);
                }
                for pressed in [true, false] {
                    *app.world_mut().get_mut::<Interaction>(button).unwrap() = if pressed {
                        Interaction::Pressed
                    } else {
                        Interaction::Hovered
                    };
                    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                    mouse.clear();
                    if pressed {
                        mouse.press(MouseButton::Left);
                    } else {
                        mouse.release(MouseButton::Left);
                    }
                    app.update();
                }
            };
            click(&mut app, AccessAction::SelectAll(key), false);
            assert!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .eq(state.occupants_at(hex).iter().copied())
            );
            click(&mut app, AccessAction::Unit(bn), true);
            assert!(!app.world().resource::<MapSelection>().units().contains(bn));
            click(&mut app, AccessAction::Unit(hq), false);
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .single_selected_unit(),
                Some(hq)
            );
            click(&mut app, AccessAction::Unit(hq), false);
            assert_eq!(
                app.world().resource::<FormationSelection>().selected(),
                Some(formation)
            );
            assert!(app.world().resource::<MapSelection>().units().is_empty());
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .set_cursor_position(Some(Vec2::splat(350.)));
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.press(MouseButton::Right);
            app.update();
            assert!(app.world().resource::<CounterAccess>().open.is_none());
            assert_eq!(
                app.world().resource::<FormationSelection>().selected(),
                Some(formation)
            );
            assert!(app.world().resource::<CommandQueue>().is_empty());
            assert_eq!(app.world().resource::<SimulationResource>().state(), &state);
        }
    }

    #[test]
    fn stack_access_identifies_each_physical_member_by_grade_profile_and_unit() {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let before = state.clone();
        let mut hqs = 0;
        for unit in state.units().filter(|unit| unit.is_on_map()) {
            let text = member_label(state, unit);
            assert_eq!(text.lines().count(), 3);
            assert!(text.contains("Parent ") && text.contains("STR ") && text.contains("ORG "));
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
    fn occupied_stack_clamps_as_one_face() {
        let area = Rect::new(300., 75., 940., 515.);
        let anchor = Vec2::new(938., 510.);
        let block = Rect::from_center_size(anchor, Vec2::new(112., 78.));
        let adjusted = keep_in_map(area, anchor, block);
        assert_eq!(adjusted.max, area.max);
        assert_eq!(adjusted.size(), block.size());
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
        assert!(
            app.world_mut()
                .query::<&AccessMarker>()
                .iter(app.world())
                .next()
                .is_none()
        );
        // Closed and open panels both retain their rows. Neither may dirty
        // layout or text on idle frames after its first projection settles.
        for open in [false, true] {
            if open {
                let mut access = app.world_mut().resource_mut::<CounterAccess>();
                access.open = Some(local_key);
                access.members = Some(macro_key);
                access.groups = vec![local_key, macro_key];
                app.world_mut()
                    .resource_mut::<CounterOverlapState>()
                    .publish(
                        crate::overview::RepresentationLevel::Tactical,
                        [(local_key, Rect::new(100., 100., 180., 132.))],
                    );
                app.update();
                let access = app.world().resource::<CounterAccess>();
                assert!(!access.rows.is_empty());
                assert!(access.rows.len() <= PAGE);
                assert_eq!(access.membership_source_visits, access.rows.len() as u64);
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
        // A camera-only geometry publication moves just the panel and the
        // occupied-hex anchor; cached rows, text, and admission remain unchanged.
        {
            let rect = Rect::new(120., 100., 200., 132.);
            app.world_mut()
                .resource_mut::<CounterOverlapState>()
                .publish(
                    crate::overview::RepresentationLevel::Tactical,
                    [(local_key, rect)],
                );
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
        // Off-screen stacks dismiss the panel and stay idle.
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1090),
            FactionId::SideA,
            false,
        );
        app.world_mut()
            .resource_mut::<CounterOverlapState>()
            .publish(crate::overview::RepresentationLevel::Tactical, []);
        app.world_mut()
            .resource_mut::<MicroCounterRegions>()
            .stacks
            .clear();
        app.update();
        assert!(app.world().resource::<CounterAccess>().open.is_none());
        assert_eq!(
            app.world()
                .resource::<MapSelection>()
                .single_selected_unit(),
            Some(UnitId::new(1090))
        );
        app.update();
        assert_eq!(
            *app.world().resource::<AccessChanges>(),
            AccessChanges::default()
        );
        assert!(
            app.world_mut()
                .query::<&AccessMarker>()
                .iter(app.world())
                .next()
                .is_none()
        );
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
                tier: crate::overview::ZoomTier::Regiment,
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
        let mut overlaps = crate::selection::CounterOverlapState::default();
        overlaps.publish(crate::overview::RepresentationLevel::Tactical, published);
        overlaps.request(a);
        overlaps.resolve();
        assert_eq!(overlaps.choices, vec![a, b, c, d]);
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
