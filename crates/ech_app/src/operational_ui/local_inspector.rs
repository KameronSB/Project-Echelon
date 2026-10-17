//! Local counter membership inside the existing operational inspector.
//! Browse filters are presentation identities, never implicit command rosters.
use super::*;
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use crate::{
    combat::CombatVisibilityPolicy,
    macro_units::MacroUnitCache,
    oob_panel::BrowserFont,
    ui_theme::{OperationalUiTheme, UiButtonEnabled},
    units::micro_stacks::MicroStackCache,
};

const PAGE_SIZE: usize = super::LOCAL_INSPECTOR_PAGE_SIZE;
#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
pub(super) enum Action {
    Previous,
    Next,
    Members,
    Formations,
    Overlaps,
    Overlap(LocalInspection),
    SelectLocal,
    Centre,
    Zoom,
    Unit(UnitId),
    Local(Option<FormationId>),
    Whole(FormationId),
    None,
}
#[derive(Component)]
pub(super) struct LocalWidget;
#[derive(Component)]
pub(super) struct LocalHeader;
#[derive(Clone, Copy, Component)]
pub(super) enum Content {
    Title,
    Summary,
    Row(usize),
    Local(usize),
    Whole(usize),
    Page,
    FormationAction,
}
#[derive(Clone, Debug)]
struct Row {
    text: String,
    action: Action,
    formation: Option<FormationId>,
}
#[derive(Default)]
pub(super) struct Model {
    stamp: Option<Stamp>,
    title: String,
    summary: String,
    rows: Vec<Row>,
    members: Vec<UnitId>,
    anchor: Option<Vec3>,
    page_stamp: Option<(usize, usize)>,
    page_text: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    request: Option<LocalInspection>,
    micro: u64,
    macro_generation: u64,
    units: u64,
    formations: bool,
    overlaps: bool,
    overlap_revision: u64,
    filter: Option<Option<FormationId>>,
    policy: CombatVisibilityPolicy,
}

fn page_range(total: usize, page: &mut usize) -> std::ops::Range<usize> {
    *page = (*page).min(total.saturating_sub(1) / PAGE_SIZE);
    let start = *page * PAGE_SIZE;
    start..(start + PAGE_SIZE).min(total)
}
fn font(browser: Option<&BrowserFont>, size: f32) -> TextFont {
    TextFont {
        font: browser.map(|f| f.0.clone().into()).unwrap_or_default(),
        font_size: FontSize::Px(size),
        ..default()
    }
}
fn button(
    parent: &mut ChildSpawnerCommands,
    action: Action,
    label: &str,
    width: f32,
    content: Option<Content>,
    theme: &OperationalUiTheme,
    browser: Option<&BrowserFont>,
) {
    let mut entity = parent.spawn((
        Button,
        action,
        UiButtonEnabled(false),
        Node {
            width: px(width),
            min_height: px(24.),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(px(1.)),
            ..default()
        },
        theme.panel_border(),
        BackgroundColor(theme.button_normal),
    ));
    if let Some(content) = content {
        entity.insert(content);
    }
    entity.with_children(|children| {
        let mut label =
            children.spawn((Text::new(label), font(browser, 11.), TextColor(theme.text)));
        if let Some(content) = content {
            label.insert(content);
        }
    });
}
pub(super) fn spawn_sections(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    browser: Option<&BrowserFont>,
) {
    parent
        .spawn((
            LocalWidget,
            Node {
                display: Display::None,
                width: percent(100.),
                flex_direction: FlexDirection::Column,
                row_gap: px(5.),
                flex_shrink: 0.,
                ..default()
            },
        ))
        .with_children(|body| {
            body.spawn((
                Content::Summary,
                Text::new(""),
                font(browser, 12.),
                TextColor(theme.text),
                Node {
                    width: percent(100.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            for index in 0..PAGE_SIZE {
                body.spawn((
                    Node {
                        width: percent(100.),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(2.),
                        padding: UiRect::all(px(4.)),
                        flex_shrink: 0.,
                        ..default()
                    },
                    BackgroundColor(theme.row_alternate),
                ))
                .with_children(|row| {
                    row.spawn((
                        Button,
                        Action::None,
                        Content::Row(index),
                        UiButtonEnabled(false),
                        Node {
                            width: percent(100.),
                            min_height: px(32.),
                            padding: UiRect::all(px(2.)),
                            ..default()
                        },
                        BackgroundColor(theme.button_normal),
                    ))
                    .with_child((
                        Content::Row(index),
                        Text::new(""),
                        font(browser, 12.),
                        TextColor(theme.text),
                        Node {
                            width: percent(100.),
                            ..default()
                        },
                    ));
                    row.spawn(Node {
                        column_gap: px(5.),
                        ..default()
                    })
                    .with_children(|actions| {
                        button(
                            actions,
                            Action::None,
                            "Local members",
                            120.,
                            Some(Content::Local(index)),
                            theme,
                            browser,
                        );
                        button(
                            actions,
                            Action::None,
                            "Whole formation",
                            140.,
                            Some(Content::Whole(index)),
                            theme,
                            browser,
                        );
                    });
                });
            }
        });
}
pub(super) fn spawn_controls(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    browser: Option<&BrowserFont>,
) {
    parent
        .spawn((
            LocalWidget,
            LocalHeader,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(10.),
                top: px(9.),
                right: px(10.),
                ..default()
            },
        ))
        .with_child((
            Content::Title,
            Text::new("LOCAL MEMBERS"),
            font(browser, 14.),
            TextColor(theme.text),
        ));
    parent
        .spawn((
            LocalWidget,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(10.),
                bottom: px(8.),
                right: px(10.),
                height: px(54.),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                ..default()
            },
        ))
        .with_children(|footer| {
            footer
                .spawn(Node {
                    column_gap: px(4.),
                    ..default()
                })
                .with_children(|row| {
                    button(row, Action::Members, "Members", 60., None, theme, browser);
                    button(
                        row,
                        Action::Formations,
                        "Formations",
                        75.,
                        Some(Content::FormationAction),
                        theme,
                        browser,
                    );
                    button(
                        row,
                        Action::SelectLocal,
                        "Select local BN",
                        105.,
                        None,
                        theme,
                        browser,
                    );
                    button(row, Action::Overlaps, "Overlaps", 68., None, theme, browser);
                });
            footer
                .spawn(Node {
                    column_gap: px(4.),
                    ..default()
                })
                .with_children(|row| {
                    button(row, Action::Previous, "Prev", 40., None, theme, browser);
                    button(row, Action::Next, "Next", 40., None, theme, browser);
                    row.spawn((
                        Content::Page,
                        Text::new(""),
                        font(browser, 11.),
                        TextColor(theme.text),
                        Node {
                            width: px(79.),
                            align_self: AlignSelf::Center,
                            ..default()
                        },
                    ));
                    button(row, Action::Centre, "Centre", 60., None, theme, browser);
                    button(row, Action::Zoom, "Zoom micro", 80., None, theme, browser);
                });
        });
}

fn local_members(
    request: LocalInspection,
    filter: Option<Option<FormationId>>,
    micro: &MicroStackCache,
    macros: &MacroUnitCache,
) -> Vec<UnitId> {
    match request {
        LocalInspection::Micro(key) => micro.members(key),
        LocalInspection::Formation(key) => macros
            .local_formations
            .get(&key)
            .map_or_else(Vec::new, |presence| presence.units.clone()),
        LocalInspection::Macro(key) => {
            macros.summaries.get(&key).map_or_else(Vec::new, |summary| {
                filter.map_or_else(
                    || summary.units.clone(),
                    |formation| {
                        summary
                            .formations
                            .iter()
                            .find(|presence| presence.formation == formation)
                            .map_or_else(Vec::new, |presence| presence.units.clone())
                    },
                )
            })
        }
    }
}
fn anchor(
    request: LocalInspection,
    state: &ech_sim::GameState,
    macros: &MacroUnitCache,
) -> Option<Vec3> {
    match request {
        LocalInspection::Macro(key) => macros.geometry.get(&key.macro_id).map(|g| g.center),
        LocalInspection::Formation(key) => macros
            .local_formations
            .get(&key)
            .map(|presence| presence.world_anchor),
        LocalInspection::Micro(filter) => state.map().get(filter.coordinate).map(|tile| {
            let point = crate::map_layout::micro_hex_center_xz(filter.coordinate);
            Vec3::new(
                point.x,
                crate::terrain::elevation_to_world_height(tile.elevation()),
                point.y,
            )
        }),
    }
}
impl Model {
    fn refresh(
        &mut self,
        focus: &InspectorState,
        state: &ech_sim::GameState,
        micro: &MicroStackCache,
        macros: &MacroUnitCache,
        policy: CombatVisibilityPolicy,
        overlaps: Option<&crate::selection::CounterOverlapState>,
    ) {
        let stamp = Stamp {
            request: focus.local,
            micro: micro.content_generation,
            macro_generation: macros.generation,
            units: state.unit_state_revision(),
            formations: focus.local_formations,
            overlaps: focus.local_overlaps,
            overlap_revision: overlaps.map_or(0, |state| state.revision),
            filter: focus.local_formation,
            policy,
        };
        if self.stamp == Some(stamp) {
            return;
        }
        self.stamp = Some(stamp);
        self.rows.clear();
        self.members.clear();
        self.anchor = None;
        let Some(request) = focus.local else {
            return;
        };
        self.members = local_members(request, focus.local_formation, micro, macros)
            .into_iter()
            .filter(|id| {
                state
                    .unit(*id)
                    .is_some_and(|unit| unit.is_on_map() && policy.permits(unit.faction()))
            })
            .collect();
        self.members.sort_unstable();
        self.members.dedup();
        self.anchor = anchor(request, state, macros);
        if focus.local_overlaps {
            self.title = "OVERLAPPING COUNTERS".into();
            self.summary = "Choose a counter to inspect its current members.\nThese are separate local groups, not one command formation.".into();
            self.rows = overlaps
                .into_iter()
                .flat_map(|state| state.choices.iter())
                .filter_map(|key| {
                    let members = local_members(*key, None, micro, macros)
                        .into_iter()
                        .filter_map(|id| state.unit(id))
                        .filter(|unit| unit.is_on_map() && policy.permits(unit.faction()))
                        .collect::<Vec<_>>();
                    let first = members.first()?;
                    let label = match key {
                        LocalInspection::Micro(filter) => format!(
                            "Stack ({}, {}) | {}",
                            filter.coordinate.q(),
                            filter.coordinate.r(),
                            first.technical_label()
                        ),
                        LocalInspection::Formation(key) => {
                            macros.local_formations.get(key)?.label.clone()
                        }
                        LocalInspection::Macro(key) => {
                            format!("Macro {} | {}", key.macro_id, key.faction)
                        }
                    };
                    Some(Row {
                        text: format!("{label}\n{} current local members", members.len()),
                        action: Action::Overlap(*key),
                        formation: None,
                    })
                })
                .collect();
            self.members.clear();
            self.anchor = None;
            return;
        }
        if let LocalInspection::Formation(key) = request
            && !policy.permits(key.faction)
        {
            self.title = "LOCAL FORMATION".into();
            self.summary = "Formation details unavailable for the current viewing policy.".into();
            self.anchor = None;
            return;
        }
        let battalions = self
            .members
            .iter()
            .filter(|id| {
                state
                    .unit(**id)
                    .is_some_and(|u| u.role() == ech_sim::UnitRole::Battalion)
            })
            .count();
        self.title = match request {
            LocalInspection::Micro(filter) => format!(
                "LOCAL STACK ({}, {})",
                filter.coordinate.q(),
                filter.coordinate.r()
            ),
            LocalInspection::Macro(key) => format!("MACRO {} | {}", key.macro_id, key.faction),
            LocalInspection::Formation(key) => macros.local_formations.get(&key).map_or_else(
                || "LOCAL FORMATION".into(),
                |presence| presence.label.to_uppercase(),
            ),
        };
        self.summary = format!(
            "{battalions} combat BN | {} physical HQ\nCurrent local occupants. Select a row to inspect.",
            self.members.len() - battalions
        );
        if let LocalInspection::Formation(key) = request
            && let Some(presence) = macros.local_formations.get(&key)
        {
            self.summary = format!(
                "{} local / {} effective BN\n{}\nFormation selects the represented formation, including distant members.",
                self.members.len(),
                presence
                    .total_battalions
                    .map_or_else(|| "unknown".into(), |n| n.to_string()),
                crate::macro_units::profile_composition(&presence.profile_counts)
            );
        }
        if self.members.is_empty() {
            self.summary = "No currently visible members remain here.\nSelection retained; Centre locates the selected unit.".into();
        }
        if focus.local_formations
            && let LocalInspection::Macro(key) = request
        {
            self.summary.push_str("\nFractions: local / all known on-map effective combat BN. HQs excluded. Whole formation can include distant members.");
            if policy.permits(key.faction)
                && let Some(summary) = macros.summaries.get(&key)
            {
                self.rows = summary
                    .formations
                    .iter()
                    .map(|p| Row {
                        text: format!(
                            "{}\n{} local / {} effective BN",
                            p.label,
                            p.local_battalions,
                            p.total_battalions
                                .map_or_else(|| "unknown".into(), |n| n.to_string())
                        ),
                        action: Action::Local(p.formation),
                        formation: p.formation,
                    })
                    .collect();
            }
        } else {
            self.rows = self
                .members
                .iter()
                .filter_map(|id| {
                    state.unit(*id).map(|unit| Row {
                        text: format!(
                            "{} [{}]\n{} | {}",
                            unit.technical_label(),
                            id,
                            if unit.role() == ech_sim::UnitRole::Headquarters {
                                "Physical HQ"
                            } else {
                                "Battalion"
                            },
                            crate::units::micro_stacks::activity(unit, state).label()
                        ),
                        action: Action::Unit(*id),
                        formation: None,
                    })
                })
                .collect();
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    simulation: Res<SimulationResource>,
    micro: Res<MicroStackCache>,
    macros: Res<MacroUnitCache>,
    policy: Option<Res<CombatVisibilityPolicy>>,
    overlaps: Option<Res<crate::selection::CounterOverlapState>>,
    mut focus: ResMut<InspectorState>,
    mut model: Local<Model>,
    mut previous: Local<Option<LocalInspection>>,
    mut widgets: Query<(&mut Node, Has<LocalHeader>), With<LocalWidget>>,
    mut text: Query<(&Content, &mut Text)>,
    mut buttons: Query<
        (
            &mut Action,
            Option<&Content>,
            &mut UiButtonEnabled,
            &mut Node,
        ),
        Without<LocalWidget>,
    >,
    mut viewport: Query<&mut ScrollPosition, With<InspectorViewport>>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Inspector))
    {
        return;
    }
    let visible = focus.focus == InspectorFocus::Local;
    for (mut node, header) in &mut widgets {
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if header {
            let top = px(if hud.is_some() { 30.0 } else { 9.0 });
            if node.top != top {
                node.top = top;
            }
        }
    }
    if !visible {
        return;
    }
    model.refresh(
        &focus,
        simulation.state(),
        &micro,
        &macros,
        policy.as_deref().copied().unwrap_or_default(),
        overlaps.as_deref(),
    );
    if *previous != focus.local {
        if let Ok(mut scroll) = viewport.single_mut() {
            scroll.0.y = 0.;
        }
        *previous = focus.local;
    }
    let mut page = focus.local_page;
    let range = page_range(model.rows.len(), &mut page);
    if focus.local_page != page {
        focus.local_page = page;
    }
    let page_stamp = (page, model.rows.len());
    if model.page_stamp != Some(page_stamp) {
        model.page_text = format!(
            "Page {}/{}",
            page + 1,
            model.rows.len().div_ceil(PAGE_SIZE).max(1)
        );
        model.page_stamp = Some(page_stamp);
    }
    for (kind, mut text) in &mut text {
        let output = match kind {
            Content::Title => model.title.as_str(),
            Content::Summary => model.summary.as_str(),
            Content::Row(index) => model
                .rows
                .get(range.start + index)
                .map_or("", |r| r.text.as_str()),
            Content::Page => model.page_text.as_str(),
            Content::FormationAction => {
                if matches!(focus.local, Some(LocalInspection::Formation(_))) {
                    "Formation"
                } else {
                    "Formations"
                }
            }
            _ => continue,
        };
        if text.as_str() != output {
            **text = output.to_owned();
        }
    }
    for (mut action, kind, mut enabled, mut node) in &mut buttons {
        let mut shown = true;
        if let Some(kind) = kind
            && !matches!(kind, Content::FormationAction)
        {
            let (index, mode) = match kind {
                Content::Row(i) => (*i, 0),
                Content::Local(i) => (*i, 1),
                Content::Whole(i) => (*i, 2),
                _ => continue,
            };
            let row = model.rows.get(range.start + index);
            shown = row.is_some()
                && (mode == 0
                    || (mode == 1 && focus.local_formations)
                    || row.is_some_and(|r| r.formation.is_some()));
            let next_action = row.map_or(Action::None, |row| match mode {
                1 => Action::Local(row.formation),
                2 => row.formation.map_or(Action::None, Action::Whole),
                _ => row.action,
            });
            action.set_if_neq(next_action);
        }
        enabled.0 = shown
            && match *action {
                Action::None => false,
                Action::Overlaps => overlaps
                    .as_deref()
                    .is_some_and(|state| state.choices.len() > 1),
                Action::Previous => focus.local_page > 0,
                Action::Next => range.end < model.rows.len(),
                Action::Formations => match focus.local {
                    Some(LocalInspection::Macro(_)) => true,
                    Some(LocalInspection::Formation(key)) => {
                        key.formation.is_some() && !model.members.is_empty()
                    }
                    _ => false,
                },
                Action::SelectLocal => model.members.iter().any(|id| {
                    simulation
                        .unit(*id)
                        .is_some_and(|u| u.role() == ech_sim::UnitRole::Battalion)
                }),
                Action::Centre | Action::Zoom => model.anchor.is_some(),
                _ => true,
            };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Input<'w> {
    simulation: Res<'w, SimulationResource>,
    micro: Res<'w, MicroStackCache>,
    macros: Res<'w, MacroUnitCache>,
    policy: Option<Res<'w, CombatVisibilityPolicy>>,
    selection: ResMut<'w, MapSelection>,
    inspector: ResMut<'w, InspectorState>,
    context: crate::selection::SelectionContext<'w>,
    camera: ResMut<'w, crate::camera::CameraFocusRequest>,
    overview: ResMut<'w, crate::overview::Overview>,
    settings: Res<'w, crate::camera::OperationalCameraSettings>,
}
pub(super) fn interact(
    mut input: Input,
    gesture_input: crate::selection::SelectionGestureInput,
    mut gesture: Local<crate::selection::UiSelectionGesture<Action>>,
    theme: Res<OperationalUiTheme>,
    mut cameras: Query<&mut Projection, With<Camera3d>>,
    mut buttons: Query<(
        Ref<Interaction>,
        &Action,
        &UiButtonEnabled,
        &mut BackgroundColor,
    )>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Inspector))
    {
        gesture.cancel();
        return;
    }
    let hovered = buttons
        .iter()
        .find_map(|(interaction, action, enabled, _)| {
            (input.inspector.focus == InspectorFocus::Local
                && enabled.0
                && *interaction != Interaction::None)
                .then_some(*action)
        });
    let completed = gesture_input.complete_action(&mut gesture, hovered);
    for (interaction, action, enabled, mut color) in &mut buttons {
        let selected = match *action {
            Action::Unit(id) => input.selection.units().contains(id),
            Action::Whole(id) => input
                .context
                .formations
                .as_deref()
                .is_some_and(|selection| selection.contains(id)),
            _ => false,
        };
        color.set_if_neq(BackgroundColor(theme.button_color(
            *interaction,
            enabled.0,
            selected,
        )));
        if input.inspector.focus != InspectorFocus::Local
            || !enabled.0
            || !(completed.is_some_and(|(target, _)| target == *action)
                || (gesture_input.keyboard_activation()
                    && interaction.is_changed()
                    && *interaction == Interaction::Pressed))
        {
            continue;
        }
        let modifiers =
            completed.map_or_else(|| gesture_input.modifiers(), |(_, modifiers)| modifiers);
        let Some(request) = input.inspector.local else {
            continue;
        };
        let visible = |id| {
            input.simulation.unit(id).is_some_and(|u| {
                u.is_on_map()
                    && input
                        .policy
                        .as_deref()
                        .is_none_or(|p| p.permits(u.faction()))
            })
        };
        match *action {
            Action::Previous => {
                input.inspector.local_page = input.inspector.local_page.saturating_sub(1)
            }
            Action::Next => {
                input.inspector.local_page = input.inspector.local_page.saturating_add(1)
            }
            Action::Members => {
                input.inspector.local_overlaps = false;
                input.inspector.local_formations = false;
                input.inspector.local_formation = None;
                input.inspector.local_page = 0;
            }
            Action::Overlaps => {
                input.inspector.local_formations = false;
                input.inspector.local_overlaps = true;
                input.inspector.local_page = 0;
            }
            Action::Overlap(key) => {
                let members = local_members(key, None, &input.micro, &input.macros);
                if !input
                    .context
                    .overlaps
                    .as_deref()
                    .is_some_and(|state| state.choices.contains(&key))
                    || !members.into_iter().any(visible)
                {
                    continue;
                }
                input.context.activate_inspection();
                input.inspector.open_local(key);
                input.inspector.local_overlaps = false;
                input.inspector.local_page = 0;
            }
            Action::Formations => {
                input.inspector.local_overlaps = false;
                if let LocalInspection::Formation(key) = request {
                    if let Some(id) = key.formation {
                        let policy = input.policy.as_deref().copied().unwrap_or_default();
                        input.context.select_explicit_formation(
                            id,
                            &input.simulation,
                            policy,
                            &mut input.selection,
                            &mut input.inspector,
                            modifiers.control,
                        );
                    }
                } else {
                    input.inspector.local_formations = true;
                    input.inspector.local_formation = None;
                    input.inspector.local_page = 0;
                }
            }
            Action::Local(id) => {
                input.inspector.local_overlaps = false;
                input.inspector.local_formation = Some(id);
                input.inspector.local_formations = false;
                input.inspector.local_page = 0;
            }
            Action::Whole(id) => {
                let policy = input.policy.as_deref().copied().unwrap_or_default();
                input.context.select_explicit_formation(
                    id,
                    &input.simulation,
                    policy,
                    &mut input.selection,
                    &mut input.inspector,
                    modifiers.control,
                );
            }
            Action::Unit(id) => {
                if !visible(id) {
                    continue;
                }
                input.context.select_physical_unit(
                    id,
                    &input.simulation,
                    input.policy.as_deref().copied().unwrap_or_default(),
                    &mut input.selection,
                    &mut input.inspector,
                    modifiers.unit_action(crate::selection::UnitSelectionAction::Replace),
                );
            }
            Action::SelectLocal => {
                let ids = local_members(
                    request,
                    input.inspector.local_formation,
                    &input.micro,
                    &input.macros,
                )
                .into_iter()
                .filter(|id| {
                    visible(*id)
                        && input
                            .simulation
                            .unit(*id)
                            .is_some_and(|u| u.role() == ech_sim::UnitRole::Battalion)
                })
                .collect::<Vec<_>>();
                input.selection.select_units(&ids, &input.simulation, false);
                input.inspector.focus_unit();
                input.context.activate_unit_selection(!ids.is_empty());
            }
            Action::Centre | Action::Zoom => {
                input.camera.0 = anchor(request, input.simulation.state(), &input.macros);
                if *action == Action::Zoom && input.camera.0.is_some() {
                    if let Ok(mut projection) = cameras.single_mut()
                        && let Projection::Orthographic(ortho) = &mut *projection
                    {
                        ortho.scale = input.settings.default_zoom_scale.clamp(
                            input.settings.minimum_zoom_scale,
                            input.settings.maximum_zoom_scale,
                        );
                    }
                    input.overview.force_micro();
                }
            }
            Action::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_inspector_pages_reach_every_member_and_clamp_removed_rows() {
        let seen = (0..27_usize.div_ceil(PAGE_SIZE))
            .flat_map(|mut page| page_range(27, &mut page))
            .collect::<Vec<_>>();
        assert_eq!(seen, (0..27).collect::<Vec<_>>());
        let mut page = usize::MAX;
        assert_eq!(page_range(3, &mut page), 0..3);
    }
    #[test]
    fn local_inspector_keeps_browse_identity_across_unit_and_zoom_focus() {
        let key = crate::macro_units::MacroKey {
            macro_id: crate::macro_units::MacroId::Synthetic { q: -1, r: 2 },
            faction: ech_sim::FactionId::SideA,
        };
        let mut inspector = InspectorState::default();
        inspector.focus_macro(key);
        inspector.local_page = 2;
        inspector.focus_unit();
        assert_eq!(
            inspector.local_inspection(),
            Some(LocalInspection::Macro(key))
        );
        inspector.back_to_local();
        assert_eq!(inspector.focus(), InspectorFocus::Local);
        assert_eq!(inspector.local_page, 2);
    }
    fn app_for_macro() -> (App, crate::macro_units::MacroKey) {
        let simulation = SimulationResource::provisional();
        let mut macros = MacroUnitCache::default();
        macros.refresh(simulation.state(), None, CombatVisibilityPolicy::default());
        let key = *macros
            .summaries
            .iter()
            .find(|(key, summary)| {
                key.faction == ech_sim::FactionId::SideA && !summary.formations.is_empty()
            })
            .map(|(key, _)| key)
            .unwrap();
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(macros)
            .init_resource::<MicroStackCache>()
            .init_resource::<OperationalUiTheme>()
            .init_resource::<MapSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<FormationSelection>()
            .init_resource::<crate::camera::CameraFocusRequest>()
            .init_resource::<crate::camera::OperationalCameraSettings>()
            .init_resource::<crate::overview::Overview>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .add_systems(Startup, super::super::setup_operational_ui)
            .add_systems(
                Update,
                (
                    interact,
                    super::super::update_inspector_layout,
                    super::super::unit_inspector::update,
                    update,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<InspectorState>()
            .focus_macro(key);
        app.update();
        (app, key)
    }
    fn press(app: &mut App, action: Action) {
        let entity = app
            .world_mut()
            .query::<(Entity, &Action)>()
            .iter(app.world())
            .find(|(_, candidate)| **candidate == action)
            .map(|(entity, _)| entity)
            .expect("visible action exists");
        *app.world_mut().get_mut::<Interaction>(entity).unwrap() = Interaction::Pressed;
        app.update();
        *app.world_mut().get_mut::<Interaction>(entity).unwrap() = Interaction::None;
        app.update();
    }
    #[test]
    fn local_inspector_browsing_does_not_select_or_issue_orders_and_local_choice_excludes_hqs() {
        let (mut app, key) = app_for_macro();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let expected = app.world().resource::<MacroUnitCache>().summaries[&key]
            .units
            .iter()
            .copied()
            .filter(|id| {
                before
                    .unit(*id)
                    .is_some_and(|unit| unit.role() == ech_sim::UnitRole::Battalion)
            })
            .collect::<Vec<_>>();
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert!(app.world().resource::<FormationSelection>().is_empty());
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        press(&mut app, Action::Members);
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        press(&mut app, Action::SelectLocal);
        assert_eq!(
            app.world()
                .resource::<MapSelection>()
                .units()
                .iter()
                .collect::<Vec<_>>(),
            expected
        );
        assert!(app.world().resource::<FormationSelection>().is_empty());
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Unit
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
    #[test]
    fn local_inspector_whole_formation_requires_explicit_action_and_preserves_unit_ids() {
        let (mut app, key) = app_for_macro();
        press(&mut app, Action::Formations);
        let formation = app.world().resource::<MacroUnitCache>().summaries[&key]
            .formations
            .iter()
            .find_map(|p| p.formation)
            .unwrap();
        let before = app.world().resource::<SimulationResource>().state().clone();
        press(&mut app, Action::Whole(formation));
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(formation)
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Formation
        );
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
    #[test]
    fn overlap_inspector_exposes_covered_groups_with_exact_members_and_no_selection() {
        let (mut app, macro_key) = app_for_macro();
        let key = *app
            .world()
            .resource::<MacroUnitCache>()
            .local_formations
            .keys()
            .find(|key| key.faction == ech_sim::FactionId::SideA && key.formation.is_some())
            .unwrap();
        let expected = app.world().resource::<MacroUnitCache>().local_formations[&key]
            .units
            .clone();
        let choices = vec![
            LocalInspection::Macro(macro_key),
            LocalInspection::Formation(key),
        ];
        let mut overlaps = crate::selection::CounterOverlapState::default();
        overlaps.choices.extend(choices.iter().copied());
        overlaps.revision = 1;
        app.insert_resource(overlaps);
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.update();
        press(&mut app, Action::Overlaps);
        let displayed = app
            .world_mut()
            .query::<&Action>()
            .iter(app.world())
            .filter_map(|a| {
                if let Action::Overlap(key) = a {
                    Some(*key)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(displayed, choices);
        press(&mut app, Action::Overlap(LocalInspection::Formation(key)));
        assert_eq!(
            app.world().resource::<InspectorState>().local_inspection(),
            Some(LocalInspection::Formation(key))
        );
        assert_eq!(
            local_members(
                LocalInspection::Formation(key),
                None,
                app.world().resource::<MicroStackCache>(),
                app.world().resource::<MacroUnitCache>()
            ),
            expected
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert!(app.world().resource::<FormationSelection>().is_empty());
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn overlap_inspector_revalidates_hidden_targets_and_pages_every_choice() {
        let (mut app, macro_key) = app_for_macro();
        let choices = app
            .world()
            .resource::<MacroUnitCache>()
            .local_formations
            .keys()
            .filter(|key| key.faction == ech_sim::FactionId::SideA)
            .copied()
            .map(LocalInspection::Formation)
            .collect::<Vec<_>>();
        assert!(choices.len() > PAGE_SIZE);
        let mut overlaps = crate::selection::CounterOverlapState::default();
        overlaps.choices.extend(choices.iter().copied());
        overlaps.revision = 1;
        app.insert_resource(overlaps);
        app.update();
        press(&mut app, Action::Overlaps);
        let mut seen = Vec::new();
        for page in 0..choices.len().div_ceil(PAGE_SIZE) {
            if page > 0 {
                press(&mut app, Action::Next);
            }
            seen.extend(
                app.world_mut()
                    .query::<&Action>()
                    .iter(app.world())
                    .filter_map(|a| {
                        if let Action::Overlap(key) = a {
                            Some(*key)
                        } else {
                            None
                        }
                    }),
            );
        }
        assert_eq!(seen, choices);
        let pending = *seen.last().unwrap();
        app.insert_resource(CombatVisibilityPolicy::for_factions(false, true));
        press(&mut app, Action::Overlap(pending));
        assert_eq!(
            app.world().resource::<InspectorState>().local_inspection(),
            Some(LocalInspection::Macro(macro_key))
        );
        assert!(
            !app.world_mut()
                .query::<&Action>()
                .iter(app.world())
                .any(|a| matches!(a, Action::Overlap(_)))
        );
    }

    #[test]
    fn local_formation_inspector_keeps_exact_presence_and_selects_actual_formation() {
        let (mut app, _) = app_for_macro();
        let key = *app
            .world()
            .resource::<MacroUnitCache>()
            .local_formations
            .keys()
            .find(|key| key.faction == ech_sim::FactionId::SideA && key.formation.is_some())
            .unwrap();
        let expected = app.world().resource::<MacroUnitCache>().local_formations[&key]
            .units
            .clone();
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.world_mut()
            .resource_mut::<InspectorState>()
            .focus_local_formation(key);
        app.update();
        let members = local_members(
            LocalInspection::Formation(key),
            None,
            app.world().resource::<MicroStackCache>(),
            app.world().resource::<MacroUnitCache>(),
        );
        assert_eq!(members, expected);
        assert!(app.world().resource::<FormationSelection>().is_empty());
        press(&mut app, Action::Formations);
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            key.formation
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert_eq!(
            app.world().resource::<InspectorState>().local_inspection(),
            Some(LocalInspection::Formation(key))
        );
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn local_formation_selection_revalidates_viewing_policy_at_action_time() {
        let (mut app, _) = app_for_macro();
        let key = *app
            .world()
            .resource::<MacroUnitCache>()
            .local_formations
            .keys()
            .find(|key| key.faction == ech_sim::FactionId::SideA && key.formation.is_some())
            .unwrap();
        app.world_mut()
            .resource_mut::<InspectorState>()
            .focus_local_formation(key);
        app.update();
        // This action was visible before the policy changed; admission still
        // rejects it even before retained button enablement catches up.
        app.insert_resource(CombatVisibilityPolicy::for_factions(false, true));
        press(&mut app, Action::Formations);
        assert!(app.world().resource::<FormationSelection>().is_empty());
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Local
        );
    }

    #[test]
    fn local_inspector_revalidates_hidden_member_action_and_clears_hidden_rows() {
        let (mut app, _) = app_for_macro();
        press(&mut app, Action::Members);
        let id = app
            .world_mut()
            .query::<&Action>()
            .iter(app.world())
            .find_map(|action| match action {
                Action::Unit(id) => Some(*id),
                _ => None,
            })
            .unwrap();
        app.insert_resource(CombatVisibilityPolicy::for_factions(false, true));
        press(&mut app, Action::Unit(id));
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert!(
            !app.world_mut()
                .query::<(&Content, &Text)>()
                .iter(app.world())
                .any(|(kind, text)| matches!(kind, Content::Row(_)) && !text.is_empty())
        );
    }
    #[test]
    fn local_inspector_model_and_panel_stay_retained_on_idle_camera_frames() {
        let (mut app, key) = app_for_macro();
        let before_count = app.world().entities().len();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let mut model = Model::default();
        let focus = *app.world().resource::<InspectorState>();
        model.refresh(
            &focus,
            &before,
            app.world().resource::<MicroStackCache>(),
            app.world().resource::<MacroUnitCache>(),
            CombatVisibilityPolicy::default(),
            None,
        );
        assert!(model.summary.lines().count() <= 2);
        let allocation = model.rows.as_ptr();
        model.refresh(
            &focus,
            &before,
            app.world().resource::<MicroStackCache>(),
            app.world().resource::<MacroUnitCache>(),
            CombatVisibilityPolicy::default(),
            None,
        );
        assert_eq!(model.rows.as_ptr(), allocation);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().entities().len(), before_count);
        assert_eq!(
            app.world().resource::<InspectorState>().local_inspection(),
            Some(LocalInspection::Macro(key))
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        for scale in [0.75, 1.0, 1.5, 2.0] {
            let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.), scale);
            let point = ui
                .ui_to_screen(Vec2::new(
                    INSPECTOR_LEFT + 10.,
                    ui.logical_size().y - INSPECTOR_BOTTOM - 10.,
                ))
                .unwrap();
            assert!(cursor_over_inspector(Some(point), ui));
        }
    }
    #[test]
    fn inspector_ctrl_member_clicks_complete_once_and_preserve_existing_hq() {
        let (mut app, key) = app_for_macro();
        let hq = UnitId::new(1090);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            hq,
            ech_sim::FactionId::SideA,
            false,
        );
        app.init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::simulation::CommandQueue>();
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::new(100., 100.)));
        app.world_mut().spawn((window, bevy::window::PrimaryWindow));
        let before = app.world().resource::<SimulationResource>().state().clone();
        let member = app.world().resource::<MacroUnitCache>().summaries[&key]
            .units
            .iter()
            .copied()
            .find(|id| {
                *id != hq
                    && before
                        .unit(*id)
                        .is_some_and(|unit| unit.faction() == ech_sim::FactionId::SideA)
            })
            .unwrap();
        for selected in [true, false, true] {
            app.world_mut()
                .resource_mut::<InspectorState>()
                .focus_macro(key);
            // Locate the member through the same cached page used by real inspector rows.
            let members = local_members(
                LocalInspection::Macro(key),
                None,
                app.world().resource::<MicroStackCache>(),
                app.world().resource::<MacroUnitCache>(),
            );
            let index = members.iter().position(|id| *id == member).unwrap();
            app.world_mut().resource_mut::<InspectorState>().local_page = index / PAGE_SIZE;
            app.update();
            let entity = app
                .world_mut()
                .query::<(Entity, &Action)>()
                .iter(app.world())
                .find(|(_, action)| **action == Action::Unit(member))
                .map(|(entity, _)| entity)
                .unwrap();
            let prior = app.world().resource::<MapSelection>().units().clone();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            *app.world_mut().get_mut::<Interaction>(entity).unwrap() = Interaction::Pressed;
            app.update();
            assert_eq!(app.world().resource::<MapSelection>().units(), &prior);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            {
                let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                mouse.clear();
                mouse.release(MouseButton::Left);
            }
            *app.world_mut().get_mut::<Interaction>(entity).unwrap() = Interaction::Hovered;
            app.update();
            let mut expected = if selected { vec![hq, member] } else { vec![hq] };
            expected.sort();
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .collect::<Vec<_>>(),
                expected
            );
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
            *app.world_mut().get_mut::<Interaction>(entity).unwrap() = Interaction::None;
            app.update();
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        assert!(app.world().resource::<FormationSelection>().is_empty());
    }
}
