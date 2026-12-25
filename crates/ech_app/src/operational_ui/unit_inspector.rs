//! Retained unit detail sections. All role and execution facts come from ech_sim.
use super::*;
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use crate::{
    oob_panel::BrowserFont,
    toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
    ui_theme::{OperationalUiTheme, UiButtonEnabled},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Section {
    Current,
    Identity,
    Condition,
    Personnel,
    Task,
    Command,
    Execution,
    Details,
}
const SECTIONS: [(Section, &str); 8] = [
    (Section::Current, "CURRENT TASK"),
    (Section::Identity, "IDENTITY"),
    (Section::Execution, "DESTINATION / EXECUTION"),
    (Section::Condition, "CONDITION"),
    (Section::Task, "ROLE / TASK"),
    (Section::Command, "COMMAND RELATIONSHIP"),
    (Section::Personnel, "PERSONNEL"),
    (Section::Details, "DIAGNOSTIC DETAILS"),
];

#[derive(Clone, Copy, Debug, Component, Eq, PartialEq)]
pub(super) enum Action {
    Centre,
    Zoom,
    Reveal,
    Formation,
    Orders,
    Details,
    BackLocal,
    Command,
}
const ACTIONS: [(Action, &str, f32); 8] = [
    (Action::Centre, "Centre", 55.),
    (Action::Zoom, "Zoom micro", 85.),
    (Action::Reveal, "Reveal", 52.),
    (Action::Formation, "Formation", 70.),
    (Action::Orders, "Orders", 49.),
    (Action::Details, "Details +", 78.),
    (Action::BackLocal, "Local", 72.),
    (Action::Command, "Command", 75.),
];

#[derive(Component)]
pub(super) struct LegacyHint;
#[derive(Component)]
pub(super) enum Widget {
    SelectionSummary,
    Header,
    Controls,
    Body,
    ScrollHint,
    Section(Section),
}
#[derive(Component)]
pub(super) enum Content {
    Title,
    SelectionSummary,
    Section(Section),
    Action(Action),
}

#[derive(Default)]
pub(super) struct SelectionSummaryCache {
    key: Option<(
        Vec<UnitId>,
        usize,
        u64,
        crate::combat::CombatVisibilityPolicy,
    )>,
    text: String,
}

type UnitContentStamp = (
    Option<UnitId>,
    Option<ech_sim::FactionId>,
    Option<ech_sim::CountryId>,
    dossier::Page,
    bool,
    bool,
    usize,
    [u64; 10],
);
type MovementContentStamp = (
    u64,
    ech_sim::OrderStatus,
    ech_sim::MovementPlanSource,
    Option<ech_sim::MovementBlockReason>,
);
#[derive(Default)]
pub(super) struct UnitUpdateCache {
    summary: SelectionSummaryCache,
    previous: Option<(Option<UnitId>, bool)>,
    displayed: Option<UnitContentStamp>,
    retained_title: Option<Entity>,
    displayed_duty: Option<ech_sim::UnitDuty>,
    displayed_order: Option<MovementContentStamp>,
}

pub(super) fn is_unit_view(focus: Option<&InspectorState>, toolbar: Option<&ToolbarState>) -> bool {
    focus.is_none_or(|focus| focus.focus() == InspectorFocus::Unit)
        && toolbar.is_none_or(|toolbar| {
            matches!(
                toolbar.context(),
                ToolbarContext::Hidden | ToolbarContext::UnitSelection
            )
        })
}

fn font(browser_font: Option<&BrowserFont>, size: f32) -> TextFont {
    TextFont {
        font: browser_font
            .map(|font| font.0.clone().into())
            .unwrap_or_default(),
        font_size: FontSize::Px(size),
        ..default()
    }
}

pub(super) fn spawn_sections(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    browser_font: Option<&BrowserFont>,
) {
    parent
        .spawn((
            Widget::Body,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                width: percent(100.),
                row_gap: px(5.),
                flex_shrink: 0.,
                ..default()
            },
        ))
        .with_children(|body| {
            for (section, heading) in SECTIONS {
                body.spawn((
                    Widget::Section(section),
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: percent(100.),
                        flex_shrink: 0.,
                        padding: UiRect::all(px(7.)),
                        row_gap: px(3.),
                        ..default()
                    },
                    BackgroundColor(theme.row_alternate),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(heading),
                        font(browser_font, 11.),
                        TextColor(theme.accent),
                    ));
                    let mut content = row.spawn((
                        Content::Section(section),
                        Text::new(""),
                        font(browser_font, 13.),
                        TextColor(theme.text),
                        Node {
                            width: percent(100.),
                            flex_shrink: 0.,
                            ..default()
                        },
                    ));
                    if section == Section::Personnel {
                        content.insert((crate::personnel_ui::PersonnelTarget, Interaction::None));
                    }
                });
            }
        });
}

pub(super) fn spawn_controls(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    browser_font: Option<&BrowserFont>,
) {
    parent.spawn((
        Widget::SelectionSummary,
        Content::SelectionSummary,
        Text::new("Units 0  ·  Formations 0"),
        font(browser_font, 11.),
        TextColor(theme.text),
        BackgroundColor(theme.title_background),
        Node {
            position_type: PositionType::Absolute,
            left: px(-1.),
            top: px(-23.),
            width: percent(100.),
            height: px(21.),
            padding: UiRect::axes(px(8.), px(2.)),
            overflow: Overflow::clip(),
            ..default()
        },
    ));
    parent.spawn((
        Widget::ScrollHint,
        Text::new("Scroll for more"),
        font(browser_font, 11.),
        TextColor(theme.accent),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: px(10.),
            top: px(257.),
            ..default()
        },
    ));
    parent
        .spawn((
            Widget::Header,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(0.),
                top: px(0.),
                width: percent(100.),
                height: px(32.),
                padding: UiRect::axes(px(10.), px(6.)),
                ..default()
            },
            BackgroundColor(theme.title_background),
        ))
        .with_child((
            Content::Title,
            Text::new("UNIT INSPECTOR"),
            font(browser_font, 13.),
            TextColor(theme.accent),
        ));
    parent
        .spawn((
            Widget::Controls,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(10.),
                bottom: px(10.),
                height: px(52.),
                right: px(10.),
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(3.),
                column_gap: px(4.),
                ..default()
            },
        ))
        .with_children(|row| {
            for (action, label, width) in ACTIONS {
                row.spawn((
                    Button,
                    action,
                    UiButtonEnabled(false),
                    Node {
                        width: px(width),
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
                    Content::Action(action),
                    Text::new(label),
                    font(browser_font, 11.),
                    TextColor(theme.text),
                ));
            }
        });
}

pub(super) fn formation_label(state: &ech_sim::GameState, id: Option<FormationId>) -> String {
    id.and_then(|id| state.oob().formation(id)).map_or_else(
        || "None".to_owned(),
        |formation| formation.technical_label().to_owned(),
    )
}

pub(super) fn represented_formation(
    state: &ech_sim::GameState,
    unit: UnitId,
) -> Option<FormationId> {
    state
        .oob()
        .hq_formation_for_unit(unit)
        .or_else(|| state.oob().battalion_formation_for_unit(unit))
        .map(ech_sim::FormationRecord::id)
}

fn formation_target(
    state: &ech_sim::GameState,
    unit: UnitId,
    duty: &ech_sim::UnitDuty,
) -> Option<FormationId> {
    state
        .oob()
        .hq_formation_for_unit(unit)
        .map(ech_sim::FormationRecord::id)
        .or(duty.controller)
        .or_else(|| {
            represented_formation(state, unit).and_then(|formation| {
                state
                    .oob()
                    .effective_parent(formation, state.clock().elapsed())
                    .map(ech_sim::FormationRecord::id)
            })
        })
        .or_else(|| represented_formation(state, unit))
}

pub(super) fn command_chain(state: &ech_sim::GameState, unit: UnitId) -> Vec<String> {
    let mut chain = Vec::new();
    let mut cursor = represented_formation(state, unit);
    let mut seen = BTreeSet::new();
    while let Some(id) = cursor.filter(|id| seen.insert(*id)) {
        let Some(formation) = state.oob().formation(id) else {
            break;
        };
        chain.push(formation.technical_label().to_owned());
        cursor = state
            .oob()
            .effective_parent(id, state.clock().elapsed())
            .map(ech_sim::FormationRecord::id);
    }
    chain.reverse();
    chain
}

fn command_text(state: &ech_sim::GameState, unit: UnitId, duty: &ech_sim::UnitDuty) -> String {
    let chain = command_chain(state, unit);
    let administrative = represented_formation(state, unit)
        .and_then(|id| state.oob().administrative_parent(id))
        .map(ech_sim::FormationRecord::id);
    format!(
        "Controller: {}\nCurrent command: {}\nAdministrative parent: {}",
        formation_label(state, duty.controller),
        if chain.is_empty() {
            "Independent unit".to_owned()
        } else {
            chain.join(" > ")
        },
        formation_label(state, administrative)
    )
}

pub(super) fn section_text(
    state: &ech_sim::GameState,
    unit: UnitId,
    duty: &ech_sim::UnitDuty,
    section: Section,
    viewer: Option<ech_sim::FactionId>,
) -> String {
    let Some(record) = state.unit(unit) else {
        return "Selected unit unavailable".to_owned();
    };
    let friendly = viewer.is_none_or(|faction| faction == record.faction());
    if !friendly && !matches!(section, Section::Identity | Section::Condition) {
        return "Outside your command. Operational details unavailable.".into();
    }
    match section {
        Section::Current => {
            let action = if record.role() == ech_sim::UnitRole::Headquarters
                && state.oob().hq_formation_for_unit(unit).is_some()
            {
                "Select Formation to command its members."
            } else if duty.source.is_some() {
                "Open Orders to inspect the assigned operation."
            } else if record.is_on_map()
                && duty.execution == ech_sim::UnitDutyExecution::AwaitingOrders
            {
                "Choose Move to preview a destination."
            } else if record.is_on_map() {
                "Use Centre to find this unit."
            } else {
                "Use Reveal to inspect its command entry."
            };
            format!(
                "{} | {}\n{}\n{}",
                record.technical_label(),
                duty.execution.label(),
                duty.reason,
                action
            )
        }
        Section::Identity => format!(
            "{}\n{} | Side {} | {} | {}",
            record.technical_label(),
            state
                .unit_country(unit)
                .and_then(|owner| state.country(owner))
                .map_or("Country unavailable", |country| country.name.as_str()),
            record.faction(),
            if record.role() == ech_sim::UnitRole::Headquarters {
                "Physical headquarters"
            } else {
                "Battalion"
            },
            if record.is_on_map() {
                format!(
                    "Position ({}, {})",
                    record.position().q(),
                    record.position().r()
                )
            } else {
                "Off map".to_owned()
            }
        ),
        Section::Condition => {
            let mut text = format!(
                "Strength {}/{} | Org {}/{}\nDisposition: {:?}",
                record.strength().value(),
                record.maximum_strength().value(),
                record.organisation().value(),
                record.maximum_organisation().value(),
                record.disposition()
            );
            let supply = crate::supply::unit_text(state, unit, viewer);
            if !supply.is_empty() {
                text.push_str("\n\n");
                text.push_str(&supply);
            }
            text
        }
        Section::Personnel if !state.personnel_state().enabled() => String::new(),
        Section::Personnel => crate::personnel_ui::personnel_text(state, unit),
        Section::Task => {
            let mut result = format!(
                "{} | {}\nManual priority: {}",
                duty.role.label(),
                if duty.committed {
                    "Committed to current task"
                } else {
                    "No active commitment"
                },
                if duty.manual_protected {
                    "Player orders protected"
                } else {
                    "No player override"
                }
            );
            if duty.role == ech_sim::UnitDutyRole::Reserve {
                result.push_str(&format!(
                    "\nReserve owner: {}",
                    formation_label(state, duty.reserve_owner)
                ));
                if duty.reserve_formation.is_some() {
                    result.push_str(&format!(
                        "\nReserve formation: {}",
                        formation_label(state, duty.reserve_formation)
                    ));
                }
            }
            if duty.role == ech_sim::UnitDutyRole::Headquarters {
                result.push_str(&format!(
                    "\nSupports: {}",
                    if duty.headquarters_formations.is_empty() {
                        "No supported formation".to_owned()
                    } else {
                        duty.headquarters_formations
                            .iter()
                            .map(|id| formation_label(state, Some(*id)))
                            .collect::<Vec<_>>()
                            .join("; ")
                    }
                ));
            }
            result
        }
        Section::Command => command_text(state, unit, duty),
        Section::Execution => {
            let mut text = format!(
                "{}\nDestination: {}\n{}",
                duty.execution.label(),
                duty.destination.map_or_else(
                    || "No destination assigned".to_owned(),
                    |cell| format!("({}, {})", cell.q(), cell.r())
                ),
                duty.reason
            );
            if let Some(frontage) = duty.frontage {
                text.push_str(&format!(
                    "\n\nFrontline association: {}\nComponent: {} | Sector: {}\nFrontage target: {}\n{}",
                    formation_label(state, Some(frontage.owner)),
                    frontage.component.map_or_else(|| "Pending".to_owned(), |id| id.to_string()),
                    formation_label(state, frontage.sector),
                    frontage.target.map_or_else(|| "No slot".to_owned(), |cell| format!("({}, {})", cell.q(), cell.r())),
                    frontage.status.label(),
                ));
            }
            if let Some(order) = state.order(unit).filter(|order| order.status().is_active()) {
                text.push_str(&format!(
                    "\n\nRoute: {} | {:?}",
                    movement_source_label(order.source()),
                    order.status()
                ));
                if let Some(leg) = order.active_route()
                    && let Some(next) = leg.next_coordinate()
                {
                    text.push_str(&format!(
                        "\nNext ({}, {}) | {} edges remaining",
                        next.q(),
                        next.r(),
                        leg.remaining_path().len().saturating_sub(1)
                    ));
                } else {
                    text.push_str("\nNo traversable route currently retained");
                }
            } else {
                text.push_str("\nNo active movement route");
            }
            if state.river_crossings().enabled() {
                if let Some(leg) = state
                    .order(unit)
                    .filter(|order| order.status().is_active())
                    .and_then(ech_sim::MovementOrder::active_route)
                    && let Some(next) = leg.next_coordinate()
                    && let Some(cost) = state.adjacent_travel_cost(unit, record.position(), next)
                {
                    text.push_str(&format!(
                        "\nNext edge ({}, {}) -> ({}, {})\nIf starting now · {} ticks\nTerrain/elevation {} + contact {} + river {}\nRiver: {} | edge remaining {} ticks",
                        record.position().q(), record.position().r(), next.q(), next.r(),
                        cost.total.value(), cost.terrain_and_elevation.value(),
                        cost.contact_friction.value(), cost.river_crossing.value(),
                        river_presence_label(cost.river_presence), leg.ticks_remaining_on_edge().value()
                    ));
                    if let Some(engineer) = cost.engineer {
                        text.push_str(&format!(
                            "\nEngineers U{} reduce the river delay by {} ticks",
                            engineer.value(),
                            cost.engineering_saving.value()
                        ));
                    }
                }
                if let Some(combat) = state
                    .engagement_for_unit(unit)
                    .and_then(|id| state.combat(id))
                    && let Some(participant) = combat.attackers().find(|p| p.unit_id() == unit)
                {
                    let rivers = state.river_crossings();
                    let remaining =
                        rivers.attack_remaining_basis_points(participant.origin(), combat.target());
                    text.push_str(&format!(
                        "\nAttack edge river: {} | attack value retained {}%",
                        river_presence_label(
                            rivers.presence(participant.origin(), combat.target())
                        ),
                        remaining / 100
                    ));
                }
            }
            text
        }
        Section::Details => format!(
            "Unit ID: {unit}\nController ID: {:?}\nReserve owner ID: {:?}\nFrontline: {:?}\nOffensive: {:?}\nMovement: {:?}\n\n{}",
            duty.controller,
            duty.reserve_owner,
            duty.source,
            duty.offensive,
            state
                .order(unit)
                .map(|order| (order.status(), order.source(), order.block_reason())),
            super::ownership_inspector_text(state, unit)
        ),
    }
}

pub(super) fn movement_source_label(source: ech_sim::MovementPlanSource) -> &'static str {
    use ech_sim::MovementPlanSource as Source;
    match source {
        Source::Direct => "Player movement",
        Source::GroupArea => "Player group movement",
        Source::FrontLine { .. } => "Frontline deployment",
        Source::FormationRelocation { .. } => "Formation relocation",
        Source::HeadquartersPositioning { .. } => "HQ positioning",
        Source::OperationalReserve { .. } => "Reserve staging",
        Source::OffensivePlan { .. } => "Offensive plan",
        Source::DefensiveResponse { .. } => "Defensive response",
        Source::Fallback { .. } => "Fallback",
        Source::ObjectiveHold { .. } => "Objective hold",
        Source::FrontageMission { .. } => "Independent frontage mission",
    }
}

fn river_presence_label(presence: ech_core::imported_rivers::RiverPresence) -> String {
    match presence {
        ech_core::imported_rivers::RiverPresence::Present { class } => {
            format!("proxy class {class}")
        }
        ech_core::imported_rivers::RiverPresence::Absent => "no selected river on this edge".into(),
        ech_core::imported_rivers::RiverPresence::Unresolved => {
            "unknown; no crossing effect applied".into()
        }
    }
}

#[cfg(test)]
mod river_tests {
    use super::*;
    use ech_core::imported_rivers::RiverPresence;

    #[test]
    fn river_inspector_preserves_unknown_and_does_not_invent_crossing_details() {
        assert_eq!(
            river_presence_label(RiverPresence::Present { class: 3 }),
            "proxy class 3"
        );
        assert!(
            river_presence_label(RiverPresence::Unresolved).contains("unknown; no crossing effect")
        );
        assert!(river_presence_label(RiverPresence::Absent).contains("on this edge"));
    }

    #[test]
    #[ignore = "requires unchanged external Northern Italy V3 package"]
    fn river_movement_inspector_reports_authoritative_edge_cost_without_planning() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../map-generation/output/northern-italy-v3");
        let imported =
            ech_core::imported_map::ImportedMap::load(&path).expect("existing V3 assets");
        // An explicit small fixture supplements the production native-control route.
        let mut state = ech_sim::GameState::new(imported.map.clone());
        state
            .set_river_crossings(
                ech_sim::RiverCrossings::from_imported(
                    &imported.rivers,
                    &imported.map,
                    ech_sim::RiverCrossingRules::v1(),
                )
                .unwrap(),
            )
            .unwrap();
        let a = ech_core::MicroHexCoord::new(0, 8);
        let b = ech_core::MicroHexCoord::new(1, 7);
        let id = UnitId::new(1);
        for cell in [a, b] {
            state
                .set_control(
                    cell,
                    ech_sim::TerritorialControl::Controlled(ech_sim::FactionId::SideA),
                )
                .unwrap();
        }
        state
            .insert_unit(ech_sim::Unit::new(
                id,
                ech_sim::FactionId::SideA,
                "river fixture",
                a,
                ech_sim::MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state.apply_command(&ech_sim::GameCommand::IssueAdvanceTo {
            unit_id: id,
            destination: b,
            append: false,
        });
        let before = state.clone();
        let work = state.work_diagnostics();
        let text = section_text(
            &state,
            id,
            &state.unit_duty(id).unwrap(),
            Section::Execution,
            None,
        );
        assert!(text.contains("river 12"), "{text}");
        assert!(text.contains("proxy class 3"), "{text}");
        assert_eq!(state, before);
        assert_eq!(state.work_diagnostics(), work);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    formations: Option<Res<FormationSelection>>,
    mut cache: Local<UnitUpdateCache>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    focus: Res<InspectorState>,
    overlaps: Option<Res<crate::selection::CounterOverlapState>>,
    toolbar: Option<Res<ToolbarState>>,
    mut content: Query<(Entity, &Content, &mut Text)>,
    mut widgets: Query<(&Widget, &mut Node), Without<InspectorText>>,
    mut legacy: Query<&mut Node, (With<InspectorText>, Without<Widget>)>,
    mut hint: Query<&mut Visibility, With<LegacyHint>>,
    mut buttons: Query<(&Action, &mut UiButtonEnabled)>,
    mut viewport: Query<&mut ScrollPosition, With<InspectorViewport>>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    let UnitUpdateCache {
        summary,
        previous,
        displayed,
        retained_title,
        displayed_duty,
        displayed_order,
    } = &mut *cache;
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Inspector))
    {
        return;
    }
    let ids = selection.units().iter().collect::<Vec<_>>();
    let count = formations
        .as_deref()
        .map_or(0, |formations| formations.iter().count());
    let policy_value = policy.as_deref().copied().unwrap_or_default();
    let key = (ids, count, simulation.oob_version(), policy_value);
    if summary.key.as_ref() != Some(&key) {
        let visible = key.0.iter().all(|id| {
            simulation
                .unit(*id)
                .is_some_and(|unit| policy_value.permits(unit.faction()))
        });
        let hqs = if visible {
            key.0
                .iter()
                .filter(|id| {
                    simulation
                        .unit(**id)
                        .is_some_and(|unit| unit.role() == ech_sim::UnitRole::Headquarters)
                })
                .count()
        } else {
            0
        };
        summary.text = if visible && key.0.len() == 1 && hqs == 1 && count == 0 {
            "Physical HQ only | 1 selected unit".into()
        } else if visible && key.0.is_empty() && count == 1 {
            "Whole formation | effective command membership".into()
        } else if visible {
            format!(
                "Units {}  ·  HQs {}  ·  Formations {}",
                key.0.len(),
                hqs,
                count
            )
        } else {
            format!(
                "Units {}  ·  Formations {}  ·  Restricted",
                key.0.len(),
                count
            )
        };
        summary.key = Some(key);
    }
    let visible = is_unit_view(Some(&focus), toolbar.as_deref());
    let selected = selection.selected_unit().filter(|id| {
        simulation.unit(*id).is_some_and(|unit| {
            policy
                .as_deref()
                .is_none_or(|policy| policy.permits(unit.faction()))
        })
    });
    let restricted = selection.selected_unit().is_some() && selected.is_none();
    let friendly = selected
        .and_then(|id| simulation.unit(id))
        .is_some_and(|unit| simulation.can_command_faction(unit.faction()));
    let duty = selected
        .filter(|_| visible)
        .and_then(|unit| simulation.state().unit_duty(unit));
    let stamp = (
        selected,
        simulation.player_faction(),
        simulation.strategic_country(),
        focus.dossier.page,
        visible,
        focus.ownership_details,
        selection.units().len(),
        [
            simulation.state().unit_state_revision(),
            simulation.state().operational_membership_revision(),
            simulation.oob_version(),
            simulation.state().front_line_revision(),
            simulation.state().offensive_plan_revision(),
            simulation.clock().elapsed().value(),
            simulation.state().combat_revision(),
            simulation.state().supply_revision(),
            simulation.state().personnel_revision(),
            simulation.state().command_personnel_revision(),
        ],
    );
    let order = selected.filter(|_| visible).and_then(|id| {
        simulation.order(id).map(|order| {
            (
                order.revision(),
                order.status(),
                order.source(),
                order.block_reason(),
            )
        })
    });
    // The system-local stamp survives session teardown. Entity generations also
    // detect widgets that were replaced while this pane was hidden after load.
    let title = content
        .iter_mut()
        .find_map(|(entity, kind, _)| matches!(kind, Content::Title).then_some(entity));
    let content_changed = *displayed != Some(stamp)
        || *retained_title != title
        || displayed_duty.as_ref() != duty.as_ref()
        || *displayed_order != order;
    *displayed = Some(stamp);
    *retained_title = title;
    if content_changed {
        displayed_duty.clone_from(&duty);
        *displayed_order = order;
    }
    let identity = (selected, visible);
    if previous.as_ref() != Some(&identity) {
        if let Ok(mut scroll) = viewport.single_mut() {
            scroll.0.y = 0.;
        }
        *previous = Some(identity);
    }
    if let Ok(mut node) = legacy.single_mut() {
        let desired = if visible
            || focus.focus() == InspectorFocus::Local
            || (hud.is_some() && focus.dossier.subject.is_some() && !focus.dossier.advanced())
        {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != desired {
            node.display = desired;
        }
    }
    for mut hint in &mut hint {
        hint.set_if_neq(
            if visible || focus.focus() == InspectorFocus::Local || focus.dossier.subject.is_some()
            {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        );
    }
    for (widget, mut node) in &mut widgets {
        let shown = matches!(widget, Widget::SelectionSummary)
            || visible
                && match widget {
                    Widget::Section(section) => {
                        if duty.is_none() {
                            *section == Section::Identity
                        } else if hud.is_some()
                            && matches!(focus.dossier.subject, Some(dossier::Subject::Unit(_)))
                        {
                            friendly
                                && focus.dossier.advanced()
                                && (*section != Section::Personnel
                                    || simulation.state().personnel_state().enabled())
                        } else {
                            match section {
                                Section::Current | Section::Identity | Section::Condition => true,
                                Section::Personnel => {
                                    friendly && simulation.state().personnel_state().enabled()
                                }
                                Section::Details => {
                                    friendly && focus.ownership_details && hud.is_none()
                                }
                                _ => friendly,
                            }
                        }
                    }
                    Widget::Controls | Widget::ScrollHint => duty.is_some(),
                    _ => true,
                };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let top = match widget {
            Widget::SelectionSummary => Some(if hud.is_some() { 0.0 } else { -23.0 }),
            Widget::Header => Some(if hud.is_some() { 21.0 } else { 0.0 }),
            _ => None,
        };
        if let Some(top) = top
            && node.top != px(top)
        {
            node.top = px(top);
        }
        if matches!(widget, Widget::ScrollHint) && hud.is_some() {
            if node.top != Val::Auto {
                node.top = Val::Auto;
            }
            if node.bottom != px(66.0) {
                node.bottom = px(66.0);
            }
        }
    }
    for (_, text_kind, mut text) in &mut content {
        if !visible && !matches!(text_kind, Content::SelectionSummary) {
            continue;
        }
        if !content_changed
            // A command-side switch clears personnel even while this pane is
            // hidden. Reopening the same unit must repopulate that cleared text.
            && !(matches!(text_kind, Content::Section(Section::Personnel))
                && simulation.state().personnel_state().enabled() && text.0.is_empty())
            && !matches!(
                text_kind,
                Content::SelectionSummary | Content::Action(Action::BackLocal)
            )
        {
            continue;
        }
        let output = match text_kind {
            Content::SelectionSummary => summary.text.clone(),
            Content::Title if selection.units().len() > 1 => format!("{} UNITS SELECTED", selection.units().len()),
            Content::Title if selected.is_some() && !friendly => "OBSERVED UNIT".into(),
            Content::Title if focus.dossier.subject.is_some()=> "Unit report".into(),
            Content::Title => duty.as_ref().map_or_else(|| "UNIT INSPECTOR".to_owned(), |duty| format!("{} | {}", duty.role.label().to_uppercase(), duty.execution.label())),
            Content::Section(Section::Details) if duty.is_some() && !focus.ownership_details && !focus.dossier.advanced() => continue,
            Content::Section(Section::Personnel) if selected.is_some_and(|unit| !simulation.can_inspect_unit_personnel(unit)) => "Staffing details belong to the unit’s country.".into(),
            Content::Section(section) => selected.zip(duty.as_ref()).map_or_else(|| if restricted { "Unit details unavailable for the current viewing policy.".to_owned() } else { "Select a battalion or physical HQ.\nMap, stack and battle rows share selection.".to_owned() },
                |(unit, duty)| section_text(simulation.state(), unit, duty, *section, simulation.player_faction())),
            Content::Action(Action::BackLocal) => if overlaps.as_deref().is_some_and(|state| state.choices.len() > 1) { "Overlaps".to_owned() } else { "Local".to_owned() },
            Content::Action(Action::Details) => if hud.is_some() { "Developer".into() } else if focus.ownership_details { "Details −".to_owned() } else { "Details +".to_owned() },
            Content::Action(_) => continue,
        };
        if text.as_str() != output {
            **text = output;
        }
    }
    for (action, mut enabled) in &mut buttons {
        enabled.0 = visible
            && selected
                .zip(duty.as_ref())
                .is_some_and(|(unit, duty)| match action {
                    Action::Centre | Action::Zoom => {
                        simulation.unit(unit).is_some_and(ech_sim::Unit::is_on_map)
                    }
                    Action::Reveal | Action::Details => true,
                    Action::Formation => formation_target(simulation.state(), unit, duty).is_some(),
                    Action::Command => {
                        friendly && represented_formation(simulation.state(), unit).is_some()
                    }
                    Action::Orders => friendly && duty.source.is_some(),
                    Action::BackLocal => focus.local.is_some(),
                });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn interact(
    simulation: Res<SimulationResource>,
    mut selection: ResMut<MapSelection>,
    policy: Option<Res<crate::combat::CombatVisibilityPolicy>>,
    theme: Res<OperationalUiTheme>,
    mut inspector: ResMut<InspectorState>,
    mut context: crate::selection::SelectionContext,
    gesture_input: crate::selection::SelectionGestureInput,
    mut gesture: Local<crate::selection::UiSelectionGesture<Action>>,
    mut browser: ResMut<OobPanelState>,
    mut camera: ResMut<crate::camera::CameraFocusRequest>,
    mut offensive: Option<ResMut<crate::offensive::OffensiveTool>>,
    mut overview: Option<ResMut<crate::overview::Overview>>,
    settings: Option<Res<crate::camera::OperationalCameraSettings>>,
    mut cameras: Query<&mut Projection, With<Camera3d>>,
    mut buttons: Query<(
        Ref<Interaction>,
        &Action,
        &UiButtonEnabled,
        &mut BackgroundColor,
    )>,
    mut hud: Option<ResMut<crate::hud::HudLayout>>,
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
            (enabled.0 && *interaction != Interaction::None).then_some(*action)
        });
    let completed = gesture_input.complete_action(&mut gesture, hovered);
    for (interaction, action, enabled, mut background) in &mut buttons {
        background.0 = theme.button_color(*interaction, enabled.0, false);
        if !enabled.0
            || !(completed.is_some_and(|(target, _)| target == *action)
                || (gesture_input.keyboard_activation()
                    && interaction.is_changed()
                    && *interaction == Interaction::Pressed))
        {
            continue;
        }
        let modifiers =
            completed.map_or_else(|| gesture_input.modifiers(), |(_, modifiers)| modifiers);
        let Some(unit) = selection.selected_unit() else {
            continue;
        };
        if simulation.unit(unit).is_none_or(|unit| {
            policy
                .as_deref()
                .is_some_and(|policy| !policy.permits(unit.faction()))
                || (matches!(action, Action::Command | Action::Orders)
                    && !simulation.can_command_faction(unit.faction()))
        }) {
            continue;
        }
        let Some(duty) = simulation.state().unit_duty(unit) else {
            continue;
        };
        match action {
            Action::Command => {
                if let Some(hud) = hud.as_deref_mut() {
                    hud.open_details(crate::hud::HudDetails::Command);
                }
            }
            Action::BackLocal => {
                inspector.back_to_local();
                inspector.local_overlaps = context
                    .overlaps
                    .as_deref()
                    .is_some_and(|state| state.choices.len() > 1);
                if inspector.local_overlaps {
                    inspector.local_formations = false;
                }
                inspector.local_page = 0;
                context.activate_inspection();
            }
            Action::Centre | Action::Zoom => {
                camera.0 = simulation.unit(unit).and_then(|record| {
                    crate::units::unit_world_position(record, simulation.state())
                });
                if *action == Action::Zoom && camera.0.is_some() {
                    if let Some(overview) = overview.as_deref_mut() {
                        overview.zoom_micro();
                    }
                    if let Some(settings) = settings.as_deref()
                        && let Ok(mut projection) = cameras.single_mut()
                        && let Projection::Orthographic(ortho) = &mut *projection
                    {
                        ortho.scale = settings.minimum_zoom_scale;
                    }
                }
            }
            Action::Reveal => {
                browser.request_reveal_selected();
                if let Some(hud) = hud.as_deref_mut() {
                    hud.open_browser();
                }
            }
            Action::Details => {
                if let Some(hud) = hud.as_deref_mut() {
                    hud.open_ownership();
                } else {
                    inspector.ownership_details = !inspector.ownership_details;
                }
            }
            Action::Formation => {
                if let Some(formation) = formation_target(simulation.state(), unit, &duty) {
                    context.select_explicit_formation(
                        formation,
                        &simulation,
                        policy.as_deref().copied().unwrap_or_default(),
                        &mut selection,
                        &mut inspector,
                        modifiers.control,
                    );
                }
            }
            Action::Orders => {
                if let Some(source) = duty.source {
                    let Some(front) = context.front_line.as_deref_mut() else {
                        continue;
                    };
                    front.cancel();
                    let opened = duty.offensive.is_some_and(|id| {
                        offensive.as_deref_mut().is_some_and(|offensive| {
                            if offensive.open(simulation.state(), source) {
                                offensive.selected = Some(id);
                                true
                            } else {
                                false
                            }
                        })
                    });
                    front.select_order((!opened).then_some(source));
                    if let Some(toolbar) = context.toolbar.as_deref_mut() {
                        toolbar.activate(if opened {
                            ToolbarContext::OffensivePlan
                        } else {
                            ToolbarContext::FrontLineSelection
                        });
                    }
                    if let Some(tool) = context.map_tool.as_deref_mut() {
                        *tool = ActiveMapTool::None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inspector_app() -> App {
        let mut app = App::new();
        app.insert_resource(SimulationResource::provisional())
            .init_resource::<OperationalUiTheme>()
            .init_resource::<MapSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<FormationSelection>()
            .init_resource::<OobPanelState>()
            .init_resource::<crate::camera::CameraFocusRequest>()
            .init_resource::<ToolbarState>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<ActiveMapTool>()
            .add_systems(Startup, super::super::setup_operational_ui)
            .add_systems(
                Update,
                (interact, super::super::update_inspector_layout, update).chain(),
            );
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            ech_sim::FactionId::SideA,
            false,
        );
        app.update();
        app
    }

    fn press(app: &mut App, action: Action) {
        for (candidate, mut interaction) in app
            .world_mut()
            .query::<(&Action, &mut Interaction)>()
            .iter_mut(app.world_mut())
        {
            *interaction = if *candidate == action {
                Interaction::Pressed
            } else {
                Interaction::None
            };
        }
        app.update();
    }

    #[test]
    fn cleared_personnel_text_repopulates_for_the_same_cached_unit() {
        let mut app = inspector_app();
        let imported = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let state = ech_sim::build_personnel_command_demo(imported.map).unwrap();
        app.insert_resource(SimulationResource::for_player(
            state,
            ech_sim::FactionId::SideA,
        ));
        app.update();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let (entity, expected) = app
            .world_mut()
            .query_filtered::<(Entity, &Text), With<crate::personnel_ui::PersonnelTarget>>()
            .single(app.world())
            .map(|(entity, text)| (entity, text.0.clone()))
            .unwrap();
        assert!(expected.contains("Actual / Authorised"));
        crate::personnel_ui::reset_controlled_faction(app.world_mut());
        assert!(app.world().get::<Text>(entity).unwrap().0.is_empty());
        app.update();
        assert_eq!(app.world().get::<Text>(entity).unwrap().0, expected);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn respawned_unit_inspector_refreshes_same_identity_and_revision() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = inspector_app();
        app.update();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let mut expected = app
            .world_mut()
            .query::<(&Content, &Text)>()
            .iter(app.world())
            .filter(|(kind, _)| matches!(kind, Content::Title | Content::Section(_)))
            .map(|(_, text)| text.0.clone())
            .collect::<Vec<_>>();
        expected.sort();
        app.init_resource::<crate::hud::HudLayout>();
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        crate::hud::refresh_layout(app.world_mut());
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_browser();
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<InspectorPanel>>()
            .single(app.world())
            .unwrap();
        app.world_mut().despawn(root);
        app.world_mut()
            .run_system_once(super::super::setup_operational_ui)
            .unwrap();
        app.update();
        app.update();
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let mut actual = app
            .world_mut()
            .query::<(&Content, &Text)>()
            .iter(app.world())
            .filter(|(kind, _)| matches!(kind, Content::Title | Content::Section(_)))
            .map(|(_, text)| text.0.clone())
            .collect::<Vec<_>>();
        actual.sort();
        assert_eq!(actual, expected);
        assert!(actual.iter().any(|text| text.contains("A-01")));
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn paused_movement_commands_refresh_unit_duty_at_the_same_tick() {
        let mut app = inspector_app();
        app.update();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let unit = UnitId::new(1001);
        let position = before.unit(unit).unwrap().position();
        let destination = before
            .map()
            .iter()
            .find_map(|tile| {
                let destination = tile.coordinate();
                if destination == position {
                    return None;
                }
                let mut probe = before.clone();
                matches!(
                    probe.apply_command(&ech_sim::GameCommand::ReplaceMovementPlan {
                        unit_id: unit,
                        destination
                    }),
                    ech_sim::CommandResult::MovementPlanReplaced { .. }
                )
                .then_some(destination)
            })
            .unwrap();
        let result = app
            .world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&ech_sim::GameCommand::ReplaceMovementPlan {
                unit_id: unit,
                destination,
            });
        assert!(matches!(
            result,
            ech_sim::CommandResult::MovementPlanReplaced { .. }
        ));
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .unit_state_revision(),
            before.unit_state_revision()
        );
        app.update();
        let execution = app
            .world_mut()
            .query::<(&Content, &Text)>()
            .iter(app.world())
            .find_map(|(kind, text)| {
                matches!(kind, Content::Section(Section::Execution)).then_some(text)
            })
            .unwrap();
        assert!(execution.contains(&format!("({}, {})", destination.q(), destination.r())));
        assert!(!execution.contains("No destination assigned"));
        // The provisional map has no river rules. Route details must still be
        // visible on the ordinary inspector and refresh on paused commands.
        assert!(execution.contains("Route: Player movement"));
        assert!(execution.contains("edges remaining"));

        app.init_resource::<crate::hud::HudLayout>();
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        crate::hud::refresh_layout(app.world_mut());
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_browser();
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&ech_sim::GameCommand::ClearMovementPlan { unit_id: unit });
        app.update();
        app.update();
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        assert!(
            app.world_mut()
                .query::<(&Content, &Text)>()
                .iter(app.world())
                .any(
                    |(kind, text)| matches!(kind, Content::Section(Section::Execution))
                        && text.contains("No destination assigned")
                        && text.contains("No active movement route")
                )
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .clock()
                .elapsed(),
            before.clock().elapsed()
        );
    }

    #[test]
    fn retained_unit_sections_keep_scroll_and_details_until_identity_changes() {
        let mut app = inspector_app();
        let count = app.world_mut().query::<&Widget>().iter(app.world()).count();
        let viewport = app
            .world_mut()
            .query_filtered::<&Node, With<InspectorViewport>>()
            .single(app.world())
            .unwrap();
        assert_eq!(viewport.left, px(10.));
        assert_eq!(viewport.max_height, px(216.));
        app.world_mut()
            .query_filtered::<&mut ScrollPosition, With<InspectorViewport>>()
            .single_mut(app.world_mut())
            .unwrap()
            .0
            .y = 80.;
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<&ScrollPosition, With<InspectorViewport>>()
                .single(app.world())
                .unwrap()
                .0
                .y,
            80.
        );
        press(&mut app, Action::Details);
        assert!(app.world().resource::<InspectorState>().ownership_details);
        assert!(
            app.world_mut()
                .query::<(&Widget, &Node)>()
                .iter(app.world())
                .any(
                    |(widget, node)| matches!(widget, Widget::Section(Section::Details))
                        && node.display == Display::Flex
                )
        );
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(2001),
            ech_sim::FactionId::SideB,
            false,
        );
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<&ScrollPosition, With<InspectorViewport>>()
                .single(app.world())
                .unwrap()
                .0
                .y,
            0.
        );
        assert_eq!(
            app.world_mut().query::<&Widget>().iter(app.world()).count(),
            count
        );
    }

    #[test]
    fn physical_hq_inspector_opens_own_formation_only_after_explicit_action() {
        let mut app = inspector_app();
        let hq = UnitId::new(1090);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            hq,
            ech_sim::FactionId::SideA,
            false,
        );
        app.update();
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Unit
        );
        assert!(app.world().resource::<FormationSelection>().is_empty());
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.init_resource::<crate::overview::Overview>()
            .init_resource::<crate::camera::OperationalCameraSettings>();
        app.world_mut()
            .resource_mut::<crate::overview::Overview>()
            .enabled = true;
        press(&mut app, Action::Zoom);
        assert_eq!(
            app.world()
                .resource::<crate::overview::Overview>()
                .view_override,
            crate::overview::ViewOverride::Auto
        );
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_some()
        );
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(hq)
        );
        press(&mut app, Action::Formation);
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            before
                .oob()
                .hq_formation_for_unit(hq)
                .map(ech_sim::FormationRecord::id)
        );
        assert_eq!(app.world().resource::<MapSelection>().selected_unit(), None);
        assert!(app.world().resource::<MapSelection>().units().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }
    #[test]
    fn inspector_navigation_changes_only_client_state_and_centre_is_explicit() {
        let mut app = inspector_app();
        let before = app.world().resource::<SimulationResource>().state().clone();
        press(&mut app, Action::Reveal);
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        press(&mut app, Action::Details);
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        press(&mut app, Action::Centre);
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_some()
        );
        press(&mut app, Action::Formation);
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Formation
        );
        assert!(
            app.world()
                .resource::<FormationSelection>()
                .selected()
                .is_some()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn restricted_unit_clears_facts_and_rejects_stale_navigation_without_changing_selection() {
        let mut app = inspector_app();
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(2001),
            ech_sim::FactionId::SideB,
            false,
        );
        app.update();
        press(&mut app, Action::Details);
        assert!(
            app.world_mut()
                .query::<(&Content, &Text)>()
                .iter(app.world())
                .any(|(_, text)| text.contains("B-01"))
        );
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.insert_resource(crate::combat::CombatVisibilityPolicy::for_factions(
            true, false,
        ));
        // Enabled was true in the preceding frame; interaction must revalidate
        // the current policy before the display update disables its controls.
        press(&mut app, Action::Centre);
        assert!(
            app.world()
                .resource::<crate::camera::CameraFocusRequest>()
                .0
                .is_none()
        );
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(UnitId::new(2001))
        );
        assert!(
            app.world_mut()
                .query::<(&Action, &UiButtonEnabled)>()
                .iter(app.world())
                .all(|(_, enabled)| !enabled.0)
        );
        for (content, text) in app
            .world_mut()
            .query::<(&Content, &Text)>()
            .iter(app.world())
        {
            if matches!(content, Content::Section(_)) {
                assert_eq!(
                    text.as_str(),
                    "Unit details unavailable for the current viewing policy."
                );
            }
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.insert_resource(crate::combat::CombatVisibilityPolicy::default());
        app.update();
        assert!(
            app.world_mut()
                .query::<(&Content, &Text)>()
                .iter(app.world())
                .any(|(_, text)| text.contains("B-01"))
        );
    }

    #[test]
    fn sections_report_shared_facts_and_do_not_run_simulation_work() {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let before = state.clone();
        let work = state.work_diagnostics();
        for unit in state.units() {
            let duty = state.unit_duty(unit.id()).unwrap();
            let task = section_text(state, unit.id(), &duty, Section::Task, None);
            let execution = section_text(state, unit.id(), &duty, Section::Execution, None);
            assert!(task.contains(duty.role.label()));
            assert!(execution.contains(duty.execution.label()));
            if duty.destination.is_none() {
                assert!(execution.contains("No destination assigned"));
            }
            let identity = section_text(state, unit.id(), &duty, Section::Identity, None);
            assert!(identity.contains(unit.technical_label()));
            assert!(!identity.contains("Unit ID"));
            assert!(
                section_text(state, unit.id(), &duty, Section::Details, None).contains("Unit ID")
            );
        }
        assert_eq!(state, &before);
        assert_eq!(state.work_diagnostics(), work);
    }

    #[test]
    fn encounter_ux_unit_first_section_reports_recorded_duty_and_hides_inactive_or_opposing_systems()
     {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let hq = UnitId::new(1090);
        let duty = state.unit_duty(hq).unwrap();
        assert_eq!(SECTIONS[0].0, Section::Current);
        let current = section_text(
            state,
            hq,
            &duty,
            Section::Current,
            Some(ech_sim::FactionId::SideA),
        );
        assert!(current.contains(&duty.reason));
        assert!(current.contains("Select Formation"));
        assert!(section_text(state, hq, &duty, Section::Personnel, None).is_empty());
        let imported = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let mut opt_in = ech_sim::build_personnel_command_demo(imported.map).unwrap();
        opt_in.advance_ticks(4);
        let unit = UnitId::new(1040);
        let duty = opt_in.unit_duty(unit).unwrap();
        let work = opt_in.work_diagnostics();
        let friendly = Some(ech_sim::FactionId::SideA);
        let own = section_text(&opt_in, unit, &duty, Section::Personnel, friendly);
        assert!(own.contains("Regular 400/800") && own.contains("Isolated:"));
        let supply = section_text(&opt_in, unit, &duty, Section::Condition, friendly);
        assert!(supply.contains("Supply stock") && supply.contains("Access:"));
        let other = Some(ech_sim::FactionId::SideB);
        assert!(
            !section_text(&opt_in, unit, &duty, Section::Personnel, other).contains("Shortages")
        );
        assert!(
            !section_text(&opt_in, unit, &duty, Section::Condition, other).contains("Supply stock")
        );
        assert_eq!(work, opt_in.work_diagnostics());
    }

    #[test]
    fn unit_view_preserves_non_unit_inspector_contexts() {
        let unit = InspectorState::default();
        let mut toolbar = ToolbarState::default();
        assert!(is_unit_view(Some(&unit), Some(&toolbar)));
        for context in [
            ToolbarContext::FormationSelection,
            ToolbarContext::FrontLineSelection,
            ToolbarContext::FrontLineDrawing,
            ToolbarContext::FrontLineEditing,
            ToolbarContext::CombatSelection,
            ToolbarContext::OffensivePlan,
        ] {
            toolbar.activate(context);
            assert!(!is_unit_view(Some(&unit), Some(&toolbar)));
        }
    }
}
