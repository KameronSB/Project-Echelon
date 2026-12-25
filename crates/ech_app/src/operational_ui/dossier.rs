//! Retained selection sheets. Tab changes and scrolling are purely local.
use super::*;
use crate::{
    combat::CombatVisibilityPolicy,
    hud::{HudLayout, HudPanel},
    toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
    ui_button::{UiButton as Button, UiInteraction as Interaction},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, widgets},
};
mod directives;
mod equipment;
pub(crate) use equipment::{
    EquipmentBinding, equipment_action, inspected_equipment, open_equipment,
};
mod intelligence;
mod model;
mod responsibility;
mod strength_report;
use responsibility::{Focus, FocusButton, InspectCorps};
pub(crate) use responsibility::{Target, component_name, priority};
#[cfg(test)]
mod tests;
use ech_sim::FireSupportPolicy;
pub(crate) use intelligence::Control as IntelligenceControl;
#[cfg(debug_assertions)]
pub(crate) use intelligence::intelligence_button;
use model::Sheet;
pub(super) use model::Stocks;
pub(super) use model::delegated_rows;

#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Page {
    #[default]
    Overview,
    Operations,
    Personnel,
    Logistics,
    Equipment,
    Command,
    Advanced,
    Intelligence,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Operations => "Operations",
            Self::Personnel => "Personnel",
            Self::Logistics => "Logistics",
            Self::Equipment => "Equipment",
            Self::Command => "Command",
            Self::Advanced => "Advanced",
            Self::Intelligence => "Commander intelligence",
        }
    }
    fn available(self, subject: Subject, simulation: &SimulationResource) -> bool {
        if self == Self::Overview {
            return true;
        }
        let state = simulation.state();
        if !subject.owned(simulation) {
            return false;
        }
        match self {
            Self::Intelligence => {
                let Subject::Formation(id) = subject else {
                    return false;
                };
                state.commander_eligible(id)
                    && (!state.uses_explicit_countries()
                        || simulation.strategic_country().is_some_and(|owner| {
                            state.command_formation_country(id) == Some(owner)
                        }))
            }
            Self::Personnel => {
                state.personnel_state().enabled()
                    && match subject {
                        Subject::Unit(id) => simulation.can_inspect_unit_personnel(id),
                        Subject::Formation(id) => {
                            simulation.strategic_country().is_some_and(|owner| {
                                state.command_formation_country(id) == Some(owner)
                            })
                        }
                    }
            }
            Self::Equipment => equipment::eligible(simulation, subject),
            Self::Logistics => state.supply_config().is_some(),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Subject {
    Formation(FormationId),
    Unit(UnitId),
}

impl Subject {
    fn owned(self, simulation: &SimulationResource) -> bool {
        match self {
            Self::Formation(id) => simulation
                .state()
                .oob()
                .formation(id)
                .is_some_and(|r| simulation.can_command_faction(r.faction())),
            Self::Unit(id) => simulation
                .unit(id)
                .is_some_and(|u| simulation.can_command_faction(u.faction())),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Navigation {
    pub(super) subject: Option<Subject>,
    pub(super) page: Page,
    equipment_parent: Option<FormationId>,
    delegated_front: Option<ech_sim::FrontLineOrderId>,
    join_front: Option<ech_sim::FrontLineOrderId>,
    actor: Option<ech_sim::CountryId>,
    detail: intelligence::Detail,
    highlight: Option<Focus>,
    responsibility_page: usize,
    directives: directives::Navigation,
}

/// Open the selected formation's existing command actions from a portrait context click.
pub(crate) fn show_formation_command(world: &mut World, id: FormationId) {
    let sim = world.resource::<SimulationResource>();
    let actor = sim.strategic_country();
    let join_front = sim.state().reinforcement_front(id);
    world.resource_mut::<InspectorState>().dossier = Navigation {
        subject: Some(Subject::Formation(id)),
        actor,
        join_front,
        page: Page::Command,
        ..default()
    };
    if let Ok(mut scroll) = world
        .query_filtered::<&mut bevy::ui::ScrollPosition, With<InspectorViewport>>()
        .single_mut(world)
    {
        scroll.0.y = 0.;
    }
}

#[cfg(debug_assertions)]
pub(crate) fn show_unit_operations(world: &mut World) {
    world.resource_mut::<InspectorState>().dossier.page = Page::Operations;
}

#[cfg(any(debug_assertions, test))]
pub(crate) fn visible_page(world: &World) -> Option<Page> {
    let nav = world.resource::<InspectorState>().dossier;
    nav.subject.map(|_| nav.page)
}

impl Navigation {
    pub(super) fn advanced(self) -> bool {
        self.page == Page::Advanced
    }
}

impl InspectorState {
    /// A map accent is local to a current, visible Operations sheet.
    pub(crate) fn responsibility_highlight(
        &self,
        simulation: &SimulationResource,
        owner: FormationId,
    ) -> Option<Target> {
        let nav = self.dossier;
        let focus = nav.highlight?;
        (self.focus == InspectorFocus::Formation
            && nav.page == Page::Operations
            && nav.subject == Some(Subject::Formation(owner))
            && nav.actor == simulation.strategic_country()
            && focus.current(simulation, owner))
        .then_some(focus.target)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare(
    hud: Option<Res<HudLayout>>,
    mut inspector: ResMut<InspectorState>,
    toolbar: Option<Res<ToolbarState>>,
    front: Option<Res<crate::frontline::FrontLineToolState>>,
    policy: Option<Res<CombatVisibilityPolicy>>,
    selection: Res<MapSelection>,
    formations: Res<FormationSelection>,
    simulation: Res<SimulationResource>,
    mut viewport: Query<&mut ScrollPosition, With<InspectorViewport>>,
) {
    if hud.is_none() {
        return;
    }
    let policy = policy.as_deref().copied().unwrap_or_default();
    let delegated_front = toolbar
        .as_deref()
        .filter(|t| t.context() == ToolbarContext::FrontLineSelection)
        .and_then(|_| front.as_deref()?.selected_order())
        .filter(|id| {
            simulation.state().army_delegation(*id).is_some_and(|d| {
                inspector.focus == InspectorFocus::Formation
                    && formations.selected() == Some(d.army)
                    && Subject::Formation(d.army).owned(&simulation)
            })
        });
    let subject = match inspector.focus {
        InspectorFocus::Formation
            if toolbar.as_deref().is_none_or(|toolbar| {
                delegated_front.is_some()
                    || matches!(
                        toolbar.context(),
                        ToolbarContext::FormationSelection
                            | ToolbarContext::GroupingSelection
                            | ToolbarContext::FrontLineDrawing
                            | ToolbarContext::FrontLineEditing
                            | ToolbarContext::Hidden
                    )
            }) =>
        {
            formations
                .selected()
                .filter(|id| {
                    simulation
                        .state()
                        .oob()
                        .formation(*id)
                        .is_some_and(|r| policy.permits(r.faction()))
                })
                .map(Subject::Formation)
        }
        InspectorFocus::Unit
            if unit_inspector::is_unit_view(Some(&inspector), toolbar.as_deref()) =>
        {
            selection
                .selected_unit()
                .filter(|id| {
                    simulation
                        .unit(*id)
                        .is_some_and(|unit| policy.permits(unit.faction()))
                })
                .map(Subject::Unit)
        }
        _ => None,
    };
    let join_front = match subject {
        Some(Subject::Formation(id)) => simulation.state().reinforcement_front(id),
        _ => None,
    };
    let old = inspector.dossier;
    let actor = simulation.strategic_country();
    if old.subject != subject
        || old.actor != actor
        || old.delegated_front != delegated_front
        || (old.page == Page::Intelligence && formations.iter().len() != 1)
        || (old.page == Page::Equipment && !equipment::single(subject, &selection, &formations))
        || subject.is_some_and(|s| !old.page.available(s, &simulation))
    {
        inspector.dossier = Navigation {
            subject,
            actor,
            delegated_front,
            join_front,
            equipment_parent: None,
            detail: default(),
            highlight: None,
            responsibility_page: 0,
            directives: default(),
            page: if delegated_front.is_some() {
                Page::Operations
            } else {
                Page::Overview
            },
        };
        if let Ok(mut scroll) = viewport.single_mut() {
            scroll.0.y = 0.;
        }
    } else if old.join_front != join_front {
        inspector.dossier.join_front = join_front;
    }
}

#[derive(Component, Clone, Copy)]
pub(super) struct Front;

/// Bind the retained control to the unit that was displayed at the last sync.
#[derive(Component, Default)]
pub(super) struct FireBinding(Option<UnitId>);

pub(crate) fn fire_policy_button(world: &mut World, policy: FireSupportPolicy) -> Option<Entity> {
    world
        .query::<(Entity, &Element, &FireBinding, &UiButtonEnabled)>()
        .iter(world)
        .find_map(|(entity, element, binding, enabled)| {
            (enabled.0
                && binding.0.is_some()
                && matches!(element, Element::FirePolicy(p) if *p == policy))
            .then_some(entity)
        })
}

pub(crate) fn fire_label(policy: FireSupportPolicy) -> &'static str {
    use FireSupportPolicy::*;
    match policy {
        Automatic => "Auto",
        Preparation => "Prepare",
        Defensive => "Defend",
        Priority => "Priority",
        HoldFire => "Hold fire",
    }
}

#[derive(Component, Default)]
pub(super) struct HandoffButton(Option<crate::personnel_ui::InspectorHandoff>);

#[derive(Component, Default)]
pub(super) struct ResponsibilityPage(Option<usize>);

#[derive(Clone)]
enum OperationLink {
    Command(crate::personnel_ui::CommandShortcut),
    Plan(ech_sim::FrontLineOrderId),
    Reserves(ech_sim::FrontLineOrderId),
    Battle(ech_sim::CombatId),
    Directive(directives::Action),
}

#[derive(Component, Default)]
pub(super) struct OperationLinkButton(Option<OperationLink>);

impl OperationLink {
    fn open(self, world: &mut World, owner: FormationId) {
        if let Self::Command(action) = self {
            action.open(world, owner);
            return;
        }
        if let Self::Directive(action) = self {
            action.open(world, owner);
            return;
        }
        let game = world.resource::<SimulationResource>().state();
        let Some(line) = game.front_line_order_for_formation(owner) else {
            return;
        };
        let source = line.id();
        match self {
            Self::Plan(expected)
                if source == expected && game.offensive_plan_for_source(source).is_some() =>
            {
                crate::toolbar::open_plan(world, owner);
            }
            Self::Reserves(expected) if source == expected => {
                crate::toolbar::open_reserves(world);
            }
            Self::Battle(id) if model::battles(game, source).contains(&id) => {
                world
                    .resource_mut::<crate::combat::CombatPanelState>()
                    .select(id);
                world
                    .resource_mut::<HudLayout>()
                    .open_details(crate::hud::HudDetails::Battle);
            }
            _ => {}
        }
    }
}

fn inspect_corps(world: &mut World, corps: FormationId, actor: Option<ech_sim::CountryId>) {
    crate::personnel_ui::inspect(world, corps);
    world.resource_mut::<InspectorState>().dossier = Navigation {
        subject: Some(Subject::Formation(corps)),
        page: Page::Operations,
        actor,
        ..default()
    };
    for mut scroll in world
        .query_filtered::<&mut ScrollPosition, With<InspectorViewport>>()
        .iter_mut(world)
    {
        scroll.y = 0.;
    }
}

pub(crate) fn open_strength_report(world: &mut World, formation: FormationId) {
    let actor = world.resource::<SimulationResource>().strategic_country();
    inspect_corps(world, formation, actor);
    world.resource_mut::<InspectorState>().dossier.directives =
        directives::Navigation::Strength(strength_report::Page::Overview);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn input(
    mut commands: Commands,
    selection: Res<MapSelection>,
    hud: Option<Res<HudLayout>>,
    simulation: Res<SimulationResource>,
    mut queue: Option<ResMut<crate::simulation::CommandQueue>>,
    formations: Res<FormationSelection>,
    mut inspector: ResMut<InspectorState>,
    mut toolbar: Option<ResMut<ToolbarState>>,
    mut front: Option<ResMut<crate::frontline::FrontLineToolState>>,
    mut tool: Option<ResMut<ActiveMapTool>>,
    buttons: Query<
        (
            &Interaction,
            &UiButtonEnabled,
            Option<&Page>,
            Has<Front>,
            Option<&HandoffButton>,
            Option<&intelligence::Binding>,
            Option<&FocusButton>,
            Option<&InspectCorps>,
            Option<&ResponsibilityPage>,
            Option<&OperationLinkButton>,
            Option<&FireBinding>,
            Option<&Element>,
        ),
        Changed<Interaction>,
    >,
    mut viewport: Query<&mut ScrollPosition, With<InspectorViewport>>,
) {
    if !hud
        .as_deref()
        .is_some_and(|h| h.visible(HudPanel::Inspector))
    {
        return;
    }
    let Some(subject) = inspector.dossier.subject else {
        return;
    };
    if inspector.dossier.actor != simulation.strategic_country() {
        return;
    }
    for (
        interaction,
        enabled,
        page,
        primary,
        handoff,
        binding,
        map,
        corps,
        paging,
        link,
        fire,
        field,
    ) in &buttons
    {
        if *interaction != Interaction::Pressed || !enabled.0 {
            continue;
        }
        if let Some(Element::FirePolicy(policy)) = field {
            if let Subject::Unit(unit_id) = subject
                && inspector.dossier.page == Page::Overview
                && inspector.focus == InspectorFocus::Unit
                && formations.is_empty()
                && selection.single_selected_unit() == Some(unit_id)
                && fire.and_then(|binding| binding.0) == Some(unit_id)
                && !simulation.encounter_finished()
                && crate::artillery_ui::controlled_guns(&simulation, unit_id).is_some()
                && let Some(queue) = queue.as_deref_mut()
            {
                let command = ech_sim::GameCommand::SetFireSupportPolicy {
                    unit_id,
                    policy: *policy,
                };
                if simulation.permits_command(&command) {
                    queue.push(command);
                }
            }
            break;
        } else if map.is_some() || corps.is_some() || paging.is_some() || link.is_some() {
            if let Subject::Formation(owner) = subject
                && (inspector.dossier.page == Page::Operations
                    || matches!(inspector.dossier.page, Page::Overview | Page::Command)
                        && link.is_some_and(|button| {
                            matches!(button.0, Some(OperationLink::Command(_)))
                        }))
                && inspector.focus == InspectorFocus::Formation
                && formations.selected() == Some(owner)
                && formations.iter().len() == 1
                && subject.owned(&simulation)
            {
                if let Some(focus) = map.and_then(|button| button.0)
                    && focus.current(&simulation, owner)
                {
                    let active = &mut inspector.dossier.highlight;
                    *active = (*active != Some(focus)).then_some(focus);
                } else if let Some(button) = corps.and_then(|button| button.0)
                    && button.current(&simulation, owner)
                {
                    let actor = simulation.strategic_country();
                    commands
                        .queue(move |world: &mut World| inspect_corps(world, button.corps, actor));
                } else if let Some(page) = paging.and_then(|button| button.0) {
                    inspector.dossier.responsibility_page = page;
                    inspector.dossier.highlight = None;
                } else if let Some(link) = link.and_then(|button| button.0.clone()) {
                    commands.queue(move |world: &mut World| link.open(world, owner));
                }
            }
            break;
        } else if let Some(binding) = binding {
            if let Subject::Formation(id) = subject
                && inspector.dossier.page == Page::Intelligence
                && inspector.focus == InspectorFocus::Formation
                && formations.selected() == Some(id)
                && formations.iter().len() == 1
                && Page::Intelligence.available(subject, &simulation)
            {
                binding.activate(
                    id,
                    &simulation,
                    &mut inspector.dossier.detail,
                    queue.as_deref_mut(),
                );
            }
            break;
        } else if let Some(page) = page.filter(|p| p.available(subject, &simulation)) {
            inspector.dossier.page = *page;
            inspector.dossier.equipment_parent = None;
            inspector.dossier.highlight = None;
            inspector.dossier.responsibility_page = 0;
            inspector.dossier.detail = default();
            inspector.dossier.directives = default();
            if let Ok(mut scroll) = viewport.single_mut() {
                scroll.0.y = 0.;
            }
        } else if primary
            && let Subject::Unit(_) = subject
            && let Some(expected) = handoff.and_then(|button| button.0)
            && inspector.focus == InspectorFocus::Unit
        {
            commands.queue(move |world: &mut World| {
                crate::personnel_ui::review_inspector_handoff(world, expected)
            });
        } else if primary
            && handoff.is_none_or(|button| button.0.is_none())
            && let Subject::Formation(id) = subject
            && subject.owned(&simulation)
            && !simulation.encounter_finished()
            && inspector.focus == InspectorFocus::Formation
            && formations.selected() == Some(id)
            && formations.iter().len() == 1
            && let (Some(front), Some(toolbar), Some(tool)) = (
                front.as_deref_mut(),
                toolbar.as_deref_mut(),
                tool.as_deref_mut(),
            )
            && toolbar.context() == ToolbarContext::FormationSelection
        {
            // A stale Join button can never turn into Draw or join a replacement
            // sector. The current command boundary checks this same source again.
            let state = simulation.state();
            if state.reinforcement_front(id) != inspector.dossier.join_front {
                continue;
            }
            if let Some(source) = inspector.dossier.join_front {
                if let Some(queue) = queue.as_deref_mut()
                    && let Some(owner) = state.oob().formation(id)
                    && let Ok(command) = state.preview_front_line_join(owner.faction(), source, id)
                    && simulation.permits_command(&command)
                {
                    queue.push(command);
                }
                continue;
            }
            crate::toolbar::activate_formation_front_line(
                simulation.state(),
                id,
                front,
                toolbar,
                tool,
            );
        }
    }
}

const ROWS: usize = 18;

#[derive(Component, Clone, Copy)]
pub(super) enum Element {
    FirePanel,
    Equipment,
    FirePolicy(FireSupportPolicy),
    Root,
    Portrait,
    Heading,
    Title,
    Leader,
    Brief,
    Readings,
    Value(usize),
    Meter(usize),
    Tab(Page),
    TabLabel(Page),
    Intelligence(intelligence::Part),
    ResponsibilityNavigation,
    ResponsibilityRange,
    ResponsibilityPage(bool),
    Responsibility(usize),
    ResponsibilityName(usize),
    ResponsibilityDetail(usize),
    Focus(usize),
    FocusLabel(usize),
    InspectCorps(usize),
    OperationLinks,
    OperationLink(usize),
    OperationLinkLabel(usize),
    DirectivePanel,
    DirectiveText,
    Directive(usize),
    DirectiveLabel(usize),
    ReviewMission(usize),
    ReviewMissionLabel(usize),
    Primary,
    Action,
    Row(usize),
    Key(usize),
    Detail(usize),
}

fn column() -> Node {
    Node {
        width: percent(100.),
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.,
        row_gap: px(5.),
        ..default()
    }
}

fn text(p: &mut ChildSpawnerCommands, element: Element, size: f32, weight: u16, color: Color) {
    p.spawn((
        element,
        Text::default(),
        widgets::label(size, weight),
        TextColor(color),
        Node {
            max_width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}

fn button() -> Node {
    Node {
        min_height: px(28.),
        flex_basis: px(0.),
        flex_grow: 1.,
        min_width: px(0.),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border: UiRect::bottom(px(2.)),
        ..default()
    }
}

pub(super) fn spawn(viewport: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    viewport
        .spawn((
            Name::new("Selection dossier"),
            Element::Root,
            Node {
                display: Display::None,
                padding: UiRect::bottom(px(6.)),
                ..column()
            },
        ))
        .with_children(|body| {
            body.spawn((
                Node {
                    column_gap: px(10.),
                    align_items: AlignItems::Center,
                    padding: UiRect::all(px(9.)),
                    flex_shrink: 0.,
                    ..default()
                },
                BackgroundColor(theme.title_background),
            ))
            .with_children(|row| {
                let portrait = widgets::portrait(row, 56.);
                row.commands().entity(portrait).insert(Element::Portrait);
                row.spawn(Node {
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    width: Val::Auto,
                    row_gap: px(2.),
                    ..column()
                })
                .with_children(|labels| {
                    text(labels, Element::Heading, 12., 600, theme.accent);
                    text(labels, Element::Title, 17., 630, theme.text);
                    text(labels, Element::Leader, 13., 450, theme.secondary);
                });
            });
            text(body, Element::Brief, 13., 530, theme.text);
            body.spawn((
                Element::FirePanel,
                Node {
                    display: Display::None,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(3.),
                    row_gap: px(3.),
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .with_children(|row| {
                use FireSupportPolicy::*;
                for policy in [Automatic, Preparation, Defensive, Priority, HoldFire] {
                    row.spawn((
                        Element::FirePolicy(policy),
                        FireBinding::default(),
                        Button,
                        UiButtonEnabled(false),
                        Node {
                            flex_basis: px(55.),
                            ..button()
                        },
                        BorderColor::all(Color::NONE),
                        BackgroundColor(theme.button_normal),
                    ))
                    .with_child((
                        Text::new(fire_label(policy)),
                        widgets::label(12., 570),
                        TextColor(theme.text),
                    ));
                }
            });
            body.spawn((
                Element::Readings,
                Node {
                    column_gap: px(5.),
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .with_children(|row| {
                for (i, (label, color)) in [
                    ("Strength", theme.strength),
                    ("Organisation", theme.organisation),
                    ("Stock held", theme.ready),
                ]
                .into_iter()
                .enumerate()
                {
                    row.spawn((
                        Node {
                            flex_basis: px(0.),
                            min_width: px(0.),
                            flex_grow: 1.,
                            width: Val::Auto,
                            row_gap: px(2.),
                            padding: UiRect::all(px(6.)),
                            ..column()
                        },
                        BackgroundColor(theme.surface),
                    ))
                    .with_children(|tile| {
                        tile.spawn((
                            Text::new(label),
                            widgets::label(12., 530),
                            TextColor(theme.secondary),
                        ));
                        text(tile, Element::Value(i), 18., 640, theme.text);
                        let meter = widgets::meter(tile, color, percent(100.));
                        tile.commands().entity(meter).insert(Element::Meter(i));
                    });
                }
            });
            for pages in [
                [Page::Overview, Page::Operations, Page::Command],
                [Page::Personnel, Page::Logistics, Page::Advanced],
            ] {
                body.spawn(Node {
                    column_gap: px(4.),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|row| {
                    for page in pages {
                        row.spawn((
                            Element::Tab(page),
                            Button,
                            page,
                            UiButtonEnabled(false),
                            button(),
                            BorderColor::all(Color::NONE),
                            BackgroundColor(theme.button_normal),
                        ))
                        .with_child((
                            Element::TabLabel(page),
                            Text::new(page.label()),
                            widgets::label(12., 570),
                            TextColor(theme.text),
                        ));
                    }
                });
            }
            body.spawn((
                Element::Tab(Page::Equipment),
                Button,
                Page::Equipment,
                UiButtonEnabled(false),
                Node {
                    display: Display::None,
                    flex_basis: Val::Auto,
                    flex_grow: 0.,
                    flex_shrink: 0.,
                    ..button()
                },
                BorderColor::all(Color::NONE),
                BackgroundColor(theme.button_normal),
            ))
            .with_child((
                Element::TabLabel(Page::Equipment),
                Text::new(Page::Equipment.label()),
                widgets::label(13., 600),
                TextColor(theme.accent),
            ));
            body.spawn((
                Element::Equipment,
                Node {
                    display: Display::None,
                    ..column()
                },
            ));
            body.spawn((
                Element::Tab(Page::Intelligence),
                intelligence::Control::Open,
                Button,
                Page::Intelligence,
                UiButtonEnabled(false),
                Node {
                    display: Display::None,
                    flex_basis: Val::Auto,
                    flex_grow: 0.,
                    flex_shrink: 0.,
                    ..button()
                },
                BorderColor::all(Color::NONE),
                BackgroundColor(theme.button_normal),
            ))
            .with_child((
                Element::TabLabel(Page::Intelligence),
                Text::new(Page::Intelligence.label()),
                widgets::label(13., 600),
                TextColor(theme.accent),
            ));
            intelligence::spawn(body, theme);
            body.spawn((
                Element::OperationLinks,
                Node {
                    column_gap: px(4.),
                    row_gap: px(4.),
                    flex_wrap: FlexWrap::Wrap,
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .with_children(|row| {
                for slot in 0..4 {
                    row.spawn((
                        Element::OperationLink(slot),
                        OperationLinkButton::default(),
                        Button,
                        UiButtonEnabled(false),
                        Node {
                            flex_basis: px(116.),
                            ..button()
                        },
                        BackgroundColor(theme.button_normal),
                    ))
                    .with_children(|b| {
                        text(b, Element::OperationLinkLabel(slot), 12., 570, theme.text)
                    });
                }
            });
            body.spawn((Element::DirectivePanel, column()))
                .with_children(|panel| {
                    text(panel, Element::DirectiveText, 12., 570, theme.text);
                    panel
                        .spawn(Node {
                            align_items: AlignItems::Center,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: px(4.),
                            row_gap: px(4.),
                            flex_shrink: 0.,
                            ..default()
                        })
                        .with_children(|row| {
                            for slot in 0..directives::CONTROLS {
                                row.spawn((
                                    Element::Directive(slot),
                                    OperationLinkButton::default(),
                                    Button,
                                    UiButtonEnabled(false),
                                    Node {
                                        flex_basis: percent(48.),
                                        flex_shrink: 0.,
                                        padding: UiRect::axes(px(5.), px(3.)),
                                        ..button()
                                    },
                                    BackgroundColor(theme.button_normal),
                                ))
                                .with_children(|b| {
                                    text(b, Element::DirectiveLabel(slot), 12., 570, theme.text);
                                });
                            }
                        });
                });
            body.spawn((
                Element::ResponsibilityNavigation,
                Node {
                    column_gap: px(4.),
                    align_items: AlignItems::Center,
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .with_children(|row| {
                for (forward, label) in [(false, "Previous sectors"), (true, "Next sectors")] {
                    row.spawn((
                        Name::new(label),
                        Element::ResponsibilityPage(forward),
                        ResponsibilityPage::default(),
                        Button,
                        UiButtonEnabled(false),
                        button(),
                        BackgroundColor(theme.button_normal),
                    ))
                    .with_child((
                        Text::new(label),
                        widgets::label(12., 570),
                        TextColor(theme.text),
                    ));
                }
                text(row, Element::ResponsibilityRange, 12., 570, theme.secondary);
            });
            for slot in 0..responsibility::PAGE_SIZE {
                body.spawn((
                    Element::Responsibility(slot),
                    Node {
                        padding: UiRect::axes(px(7.), px(5.)),
                        row_gap: px(3.),
                        ..column()
                    },
                    BackgroundColor(if slot % 2 == 0 {
                        theme.row_alternate
                    } else {
                        theme.panel_background
                    }),
                ))
                .with_children(|row| {
                    text(
                        row,
                        Element::ResponsibilityName(slot),
                        13.,
                        620,
                        theme.accent,
                    );
                    text(
                        row,
                        Element::ResponsibilityDetail(slot),
                        12.,
                        520,
                        theme.text,
                    );
                    row.spawn(Node {
                        column_gap: px(4.),
                        row_gap: px(4.),
                        flex_wrap: FlexWrap::Wrap,
                        flex_shrink: 0.,
                        ..default()
                    })
                    .with_children(|actions| {
                        actions
                            .spawn((
                                Name::new(format!("Focus responsibility {}", slot + 1)),
                                Element::Focus(slot),
                                FocusButton::default(),
                                Button,
                                UiButtonEnabled(false),
                                button(),
                                BorderColor::all(Color::NONE),
                                BackgroundColor(theme.button_normal),
                            ))
                            .with_children(|b| {
                                text(b, Element::FocusLabel(slot), 12., 580, theme.text)
                            });
                        actions
                            .spawn((
                                Name::new(format!("Inspect responsibility {}", slot + 1)),
                                Element::InspectCorps(slot),
                                InspectCorps::default(),
                                Button,
                                UiButtonEnabled(false),
                                button(),
                                BackgroundColor(theme.button_normal),
                            ))
                            .with_child((
                                Text::new("Inspect Corps"),
                                widgets::label(12., 570),
                                TextColor(theme.text),
                            ));
                        actions
                            .spawn((
                                Element::ReviewMission(slot),
                                OperationLinkButton::default(),
                                Button,
                                UiButtonEnabled(false),
                                button(),
                                BackgroundColor(theme.button_normal),
                            ))
                            .with_children(|button| {
                                text(
                                    button,
                                    Element::ReviewMissionLabel(slot),
                                    12.,
                                    570,
                                    theme.text,
                                );
                            });
                    });
                });
            }
            body.spawn((
                Element::Primary,
                HandoffButton::default(),
                Front,
                Button,
                UiButtonEnabled(false),
                Node {
                    min_height: px(34.),
                    flex_basis: Val::Auto,
                    flex_grow: 0.,
                    flex_shrink: 0.,
                    ..button()
                },
                BorderColor::all(theme.accent),
                BackgroundColor(theme.selection_highlight),
            ))
            .with_children(|row| text(row, Element::Action, 14., 630, theme.text));
            for slot in 0..ROWS {
                body.spawn((
                    Element::Row(slot),
                    Node {
                        align_items: AlignItems::Center,
                        padding: UiRect::all(px(7.)),
                        column_gap: px(6.),
                        flex_shrink: 0.,
                        ..default()
                    },
                    BackgroundColor(if slot % 2 == 0 {
                        theme.row_alternate
                    } else {
                        theme.panel_background
                    }),
                ))
                .with_children(|row| {
                    row.spawn((
                        Element::Key(slot),
                        Text::default(),
                        widgets::label(12., 580),
                        TextColor(theme.accent),
                        Node {
                            width: px(92.),
                            flex_shrink: 0.,
                            ..default()
                        },
                    ));
                    row.spawn((
                        Element::Detail(slot),
                        Text::default(),
                        widgets::label(13., 470),
                        TextColor(theme.text),
                        Node {
                            min_width: px(0.),
                            flex_grow: 1.,
                            flex_basis: px(0.),
                            ..default()
                        },
                    ));
                });
            }
        });
}

#[derive(Default)]
pub(super) struct Retained {
    equipment: equipment::Panel,
    stamp: Option<(Navigation, u64, bool, bool, Option<UnitId>, Entity)>,
    display: (Option<Focus>, usize),
    handoff: Option<crate::personnel_ui::InspectorHandoff>,
    sheet: Option<Sheet>,
    briefing: Option<intelligence::Briefing>,
    directives: Option<directives::View>,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn sync(
    mut commands: Commands,
    selection: Res<MapSelection>,
    hud: Option<Res<HudLayout>>,
    inspector: Res<InspectorState>,
    simulation: Res<SimulationResource>,
    outcome: Option<Res<crate::simulation::CommandOutcome>>,
    theme: Res<OperationalUiTheme>,
    cache: Res<FormationSummaryCache>,
    formations: Res<FormationSelection>,
    toolbar: Option<Res<ToolbarState>>,
    mut retained: Local<Retained>,
    mut fields: Query<(
        Entity,
        &Element,
        &mut Node,
        Option<&mut Text>,
        Option<&mut UiButtonEnabled>,
        Option<&Interaction>,
        Option<&mut BackgroundColor>,
        Option<&mut BorderColor>,
        Option<&mut intelligence::Binding>,
        Option<&mut HandoffButton>,
        Option<&mut FocusButton>,
        Option<&mut InspectCorps>,
        Option<&mut ResponsibilityPage>,
        Option<&mut OperationLinkButton>,
        Option<&mut FireBinding>,
    )>,
) {
    if !hud
        .as_deref()
        .is_some_and(|h| h.visible(HudPanel::Inspector))
    {
        // The simulation can change while this dock is closed.
        retained.stamp = None;
        return;
    }
    let nav = inspector.dossier;
    let Some((entity, _, mut root, ..)) = fields
        .iter_mut()
        .find(|(_, e, ..)| matches!(e, Element::Root))
    else {
        return;
    };
    let front_action = formations.iter().len() == 1
        && toolbar
            .as_deref()
            .is_some_and(|t| t.context() == ToolbarContext::FormationSelection);
    let single = formations.iter().len() == 1;
    let physical = selection
        .single_selected_unit()
        .filter(|_| formations.is_empty());
    // Paging and highlighting change bindings, not the observed command.
    let next = (
        Navigation {
            highlight: None,
            responsibility_page: 0,
            ..nav
        },
        cache.rebuild_count,
        front_action,
        single,
        physical,
        entity,
    );
    let rebuild = retained.stamp != Some(next)
        || simulation.is_changed()
        || (nav.page == Page::Intelligence && outcome.as_ref().is_some_and(|o| o.is_changed()));
    let display = (nav.highlight, nav.responsibility_page);
    let changed = rebuild || retained.display != display;
    retained.display = display;
    if rebuild {
        retained.stamp = Some(next);
        retained.sheet = match nav.subject {
            Some(Subject::Formation(id)) => cache
                .summary
                .as_ref()
                .filter(|s| s.formation == id)
                .and_then(|s| Sheet::formation(&simulation, s, nav.page, front_action)),
            Some(Subject::Unit(unit)) => Sheet::unit(&simulation, unit, nav.page),
            None => None,
        };
        retained.handoff = physical
            .filter(|&id| {
                nav.subject == Some(Subject::Unit(id))
                    && matches!(nav.page, Page::Overview | Page::Command)
            })
            .and_then(|id| crate::personnel_ui::inspector_handoff(&simulation, id));
        if let (Some(expected), Some(sheet)) = (retained.handoff, retained.sheet.as_mut()) {
            sheet.action = Some(expected.label());
        }
        retained.briefing = match (nav.subject, retained.sheet.as_mut()) {
            (Some(subject @ Subject::Formation(id)), Some(sheet))
                if single
                    && nav.page == Page::Intelligence
                    && nav.page.available(subject, &simulation) =>
            {
                Some(intelligence::Briefing::read(
                    &simulation,
                    id,
                    nav.detail,
                    outcome.as_deref(),
                    sheet,
                ))
            }
            _ => None,
        };
        retained.directives = match nav.subject {
            Some(subject @ Subject::Formation(id))
                if single && nav.page == Page::Operations && subject.owned(&simulation) =>
            {
                Some(directives::View::read(&simulation, id, nav.directives))
            }
            _ => None,
        };
        let desired = if retained.sheet.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if root.display != desired {
            root.display = desired;
        }
        if nav.page == Page::Equipment
            && let Some((id, ..)) = fields
                .iter_mut()
                .find(|(_, e, ..)| matches!(e, Element::Equipment))
        {
            retained
                .equipment
                .sync(&mut commands, id, nav, &simulation, &theme);
        }
    }
    let Some((sheet, subject)) = retained.sheet.as_ref().zip(nav.subject) else {
        return;
    };
    let briefing = retained.briefing.as_ref();
    let fire_unit =
        physical.filter(|&id| subject == Subject::Unit(id) && sheet.fire_policy.is_some());
    let directives = retained.directives.as_ref();
    let eligible = changed && single && Page::Intelligence.available(subject, &simulation);
    let last = responsibility::last_page(sheet.responsibilities.len());
    let page = nav.responsibility_page.min(last);
    let visible_rows = responsibility::page(&sheet.responsibilities, page);
    let page_target = |forward| {
        if forward {
            (page < last).then_some(page + 1)
        } else {
            page.checked_sub(1)
        }
    };
    for (
        _,
        field,
        mut node,
        text,
        enabled,
        interaction,
        background,
        border,
        binding,
        handoff,
        map,
        corps,
        paging,
        link,
        fire,
    ) in &mut fields
    {
        let selected = match *field {
            Element::FirePolicy(policy) => sheet.fire_policy == Some(policy),
            Element::Focus(slot) | Element::FocusLabel(slot) => visible_rows
                .get(slot)
                .and_then(|row| row.focus)
                .is_some_and(|focus| Some(focus) == nav.highlight),
            Element::Tab(page) => page == nav.page,
            Element::Intelligence(part) => briefing.is_some_and(|view| view.selected(part)),
            _ => false,
        };
        let mission_action = match *field {
            Element::ReviewMission(slot) if changed => visible_rows.get(slot).and_then(|row| {
                let next = if let Some(id) = row.assigned_mission {
                    directives::Navigation::Mission(id)
                } else {
                    directives::Navigation::Assign {
                        focus: row.focus?,
                        candidate: 0,
                        kind: row.mission?,
                    }
                };
                Some(directives::Action::Navigate(next))
            }),
            _ => None,
        };
        let active = match *field {
            Element::FirePolicy(_) => !simulation.encounter_finished(),
            Element::Intelligence(part) => briefing.is_some_and(|view| view.enabled(part)),
            Element::ResponsibilityPage(forward) => page_target(forward).is_some(),
            _ => true,
        };
        if let (Some(input), Some(mut color)) = (interaction, background) {
            color.set_if_neq(BackgroundColor(theme.button_color(
                *input,
                active,
                selected || matches!(field, Element::Primary),
            )));
        }
        if !changed {
            continue;
        }
        if let Some(mut button) = handoff {
            button.0 = retained.handoff;
        }
        if let Some(mut fire) = fire {
            fire.0 = fire_unit;
        }
        let shown = match *field {
            Element::FirePanel | Element::FirePolicy(_) => fire_unit.is_some(),
            Element::OperationLinks => single && !sheet.links.is_empty(),
            Element::OperationLink(slot) => single && slot < sheet.links.len(),
            Element::DirectivePanel => directives.is_some_and(directives::View::visible),
            Element::DirectiveText => directives.is_some_and(|view| !view.detail.is_empty()),
            Element::Directive(slot) => {
                directives.is_some_and(|view| view.controls.get(slot).is_some())
            }
            Element::ReviewMission(_) => single && mission_action.is_some(),
            Element::ResponsibilityNavigation => last > 0,
            Element::Responsibility(slot) => slot < visible_rows.len(),
            Element::Focus(slot) => {
                single
                    && visible_rows
                        .get(slot)
                        .is_some_and(|row| row.focus.is_some())
            }
            Element::InspectCorps(slot) => {
                single
                    && visible_rows
                        .get(slot)
                        .is_some_and(|row| row.inspect.is_some())
            }
            Element::Tab(Page::Intelligence) => eligible,
            Element::Tab(Page::Equipment) => {
                equipment::single(Some(subject), &selection, &formations)
                    && Page::Equipment.available(subject, &simulation)
            }
            Element::Equipment => nav.page == Page::Equipment,
            Element::Tab(page) => page.available(subject, &simulation),
            Element::Intelligence(part) => briefing.is_some_and(|view| view.shown(part)),
            Element::Row(slot) => slot < sheet.rows.len(),
            Element::Primary => sheet.action.is_some(),
            Element::Brief => !sheet.brief.is_empty(),
            Element::Portrait => {
                matches!(subject, Subject::Formation(_)) && nav.page == Page::Overview
            }
            Element::Readings => nav.page == Page::Overview,
            _ => true,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        if let Some(mut enabled) = enabled
            && enabled.0 != (shown && active)
        {
            enabled.0 = shown && active;
        }
        if let Some(mut binding) = binding {
            binding.bind(briefing.filter(|_| shown && active));
        }
        if let (Some(mut button), Element::Focus(slot)) = (map, *field) {
            button.0 = visible_rows
                .get(slot)
                .filter(|_| shown)
                .and_then(|row| row.focus);
        }
        if let (Some(mut button), Element::InspectCorps(slot)) = (corps, *field) {
            button.0 = visible_rows
                .get(slot)
                .filter(|_| shown)
                .and_then(|row| row.inspect);
        }
        if let (Some(mut button), Element::ResponsibilityPage(forward)) = (paging, *field) {
            button.0 = page_target(forward);
        }
        if let Some(mut button) = link {
            button.0 = if shown {
                match *field {
                    Element::OperationLink(slot) => {
                        sheet.links.get(slot).map(|(link, _)| link.clone())
                    }
                    Element::Directive(slot) => directives
                        .and_then(|view| view.controls.get(slot))
                        .map(|(action, _)| OperationLink::Directive(action.clone())),
                    Element::ReviewMission(_) => mission_action.map(OperationLink::Directive),
                    _ => None,
                }
            } else {
                None
            };
        }
        if let Some(mut border) = border
            && matches!(
                field,
                Element::Tab(_)
                    | Element::Intelligence(_)
                    | Element::Focus(_)
                    | Element::FirePolicy(_)
            )
        {
            border.set_if_neq(BorderColor::all(if selected {
                theme.accent
            } else {
                Color::NONE
            }));
        }
        if let Element::Meter(slot) = *field {
            widgets::fill(
                &mut node,
                sheet
                    .readings
                    .get(slot)
                    .copied()
                    .flatten()
                    .map(|n| f32::from(n) / 10_000.),
            );
        }
        let Some(mut text) = text else {
            continue;
        };
        let formatted;
        let label = match *field {
            Element::FocusLabel(_) => {
                if selected {
                    "Clear highlight"
                } else {
                    "Show on map"
                }
            }
            Element::ReviewMissionLabel(slot) => {
                if visible_rows
                    .get(slot)
                    .is_some_and(|row| row.assigned_mission.is_some())
                {
                    "Inspect assigned mission"
                } else {
                    "Review mission"
                }
            }
            Element::ResponsibilityName(slot) => {
                visible_rows.get(slot).map_or("", |row| row.name.as_str())
            }
            Element::ResponsibilityDetail(slot) => {
                visible_rows.get(slot).map_or("", |row| row.detail.as_str())
            }
            Element::ResponsibilityRange => {
                formatted = format!("Page {} / {}", page + 1, last + 1);
                &formatted
            }
            Element::DirectiveText => directives.map_or("", |view| view.detail.as_str()),
            Element::DirectiveLabel(slot) => directives
                .and_then(|view| view.controls.get(slot))
                .map_or("", |(_, label)| label.as_str()),
            Element::OperationLinkLabel(slot) => sheet
                .links
                .get(slot)
                .map_or("", |(_, label)| label.as_str()),
            Element::Intelligence(part) => {
                formatted = briefing.map_or_else(String::new, |view| view.label(part));
                &formatted
            }
            Element::TabLabel(page) if page == nav.page => {
                formatted = format!("> {}", page.label());
                &formatted
            }
            Element::TabLabel(Page::Intelligence) if eligible => {
                let Subject::Formation(id) = subject else {
                    continue;
                };
                let game = simulation.state();
                let mode = game.commander_policy(id).mode;
                let review = if game.commander_decision(id).is_some_and(|d| d.can_dismiss()) {
                    "  ·  Review"
                } else {
                    ""
                };
                formatted = format!("Commander intelligence  ·  {mode}{review}");
                &formatted
            }
            Element::TabLabel(page) => page.label(),
            Element::Title => sheet.title.as_str(),
            Element::Heading => sheet.heading.as_str(),
            Element::Leader => sheet.leader.as_str(),
            Element::Brief => sheet.brief.as_str(),
            Element::Action => sheet.action.unwrap_or_default(),
            Element::Key(slot) => sheet.rows.get(slot).map_or("", |r| r.0),
            Element::Detail(slot) => sheet.rows.get(slot).map_or("", |r| r.1.as_str()),
            Element::Value(slot) => {
                formatted = sheet
                    .readings
                    .get(slot)
                    .copied()
                    .flatten()
                    .map_or_else(|| "N/A".to_owned(), |n| format!("{}%", n / 100));
                &formatted
            }
            _ => continue,
        };
        if text.as_str() != label {
            text.0.clear();
            text.0.push_str(label);
        }
    }
}

/// Visible scroll targets outside the clipped content use the same native
/// focus, keyboard activation and pointer capture as the tabs.
#[derive(Component, Clone, Copy)]
pub(super) enum ScrollStep {
    Up,
    Down,
}

pub(super) fn spawn_scroll_buttons(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    for (step, label, right) in [(ScrollStep::Up, "Up", 68.), (ScrollStep::Down, "Down", 10.)] {
        parent
            .spawn((
                step,
                match step {
                    ScrollStep::Up => intelligence::Control::Up,
                    ScrollStep::Down => intelligence::Control::Down,
                },
                Button,
                UiButtonEnabled(false),
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    right: px(right),
                    width: px(54.),
                    height: px(24.),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border: UiRect::all(px(1.)),
                    ..default()
                },
                theme.panel_border(),
                BackgroundColor(theme.button_normal),
            ))
            .with_child((
                Text::new(label),
                widgets::label(12., 560),
                TextColor(theme.text),
            ));
    }
}

pub(super) fn scroll_buttons(
    hud: Option<Res<HudLayout>>,
    inspector: Res<InspectorState>,
    theme: Res<OperationalUiTheme>,
    mut viewport: Query<(&ComputedNode, &mut ScrollPosition), With<InspectorViewport>>,
    mut controls: Query<(
        &ScrollStep,
        Ref<Interaction>,
        &mut Node,
        &mut UiButtonEnabled,
        &mut BackgroundColor,
    )>,
) {
    if !hud
        .as_deref()
        .is_some_and(|h| h.visible(HudPanel::Inspector))
    {
        return;
    }
    let Ok((view, mut scroll)) = viewport.single_mut() else {
        return;
    };
    let scale = view.inverse_scale_factor();
    let max = ((view.content_size().y - view.size().y) * scale).max(0.);
    let show = max > 1.0 && inspector.dossier.subject.is_some();
    if show {
        let jump = view.size().y * scale * 0.7;
        for (step, input, _, enabled, _) in &controls {
            if enabled.0 && input.is_changed() && *input == Interaction::Pressed {
                let delta = match step {
                    ScrollStep::Up => -jump,
                    ScrollStep::Down => jump,
                };
                scroll.y = (scroll.y + delta).clamp(0., max);
                break;
            }
        }
    }
    // Unit controls occupy the footer, formation controls leave the right
    // side of that footer free. Keep both click targets away from the text.
    let (top, bottom) = if matches!(inspector.dossier.subject, Some(Subject::Unit(_))) {
        (px(25.), Val::Auto)
    } else {
        (Val::Auto, px(6.))
    };
    let display = if show { Display::Flex } else { Display::None };
    for (step, input, mut node, mut enabled, mut background) in &mut controls {
        let active = show
            && match step {
                ScrollStep::Up => scroll.y > 0.,
                ScrollStep::Down => scroll.y < max,
            };
        if enabled.0 != active {
            enabled.0 = active;
        }
        background.set_if_neq(BackgroundColor(theme.button_color(*input, active, false)));
        if (node.display, node.top, node.bottom) != (display, top, bottom) {
            node.display = display;
            node.top = top;
            node.bottom = bottom;
        }
    }
}
