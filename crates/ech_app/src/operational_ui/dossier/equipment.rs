//! The parent picker follows the simulation's standing reporting chain.
//! Inspecting an ancestor leaves orders, ownership and selection unchanged.
use super::*;
use crate::industry::Action;
use ech_sim::{
    CountryId, EquipmentFamily, EquipmentPriority, EquipmentTarget, EquipmentTotals, FormationKind,
    GameCommand, GameState,
};

#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub(crate) struct EquipmentBinding {
    actor: CountryId,
    subject: Subject,
    target: EquipmentTarget,
}

pub(super) fn eligible(sim: &SimulationResource, subject: Subject) -> bool {
    let state = sim.state();
    state.equipment_enabled()
        && sim.strategic_country().is_some_and(|owner| match subject {
            Subject::Unit(id) => {
                state.unit_country(id) == Some(owner) && sim.unit(id).is_some_and(|u| u.is_on_map())
            }
            Subject::Formation(id) => {
                state.command_formation_country(id) == Some(owner)
                    && state.oob().formation(id).is_some_and(|r| r.is_active())
            }
        })
}

pub(super) fn single(
    subject: Option<Subject>,
    selection: &MapSelection,
    formations: &FormationSelection,
) -> bool {
    match subject {
        Some(Subject::Unit(id)) => {
            formations.is_empty() && selection.single_selected_unit() == Some(id)
        }
        Some(Subject::Formation(id)) => {
            formations.iter().len() == 1 && formations.selected() == Some(id)
        }
        None => false,
    }
}

fn parents(
    state: &GameState,
    actor: CountryId,
    subject: Subject,
) -> impl Iterator<Item = FormationId> + '_ {
    let oob = state.oob();
    let selected = match subject {
        Subject::Unit(unit) => EquipmentTarget::Unit(unit),
        Subject::Formation(id) => EquipmentTarget::Formation(id),
    };
    std::iter::successors(state.equipment_parent(selected), |&id| {
        state.equipment_parent(EquipmentTarget::Formation(id))
    })
    .take(oob.formations().len())
    .filter_map(|id| oob.formation(id))
    .take_while(move |f| state.command_formation_country(f.id()) == Some(actor))
    .filter(|f| {
        f.is_active()
            && !matches!(
                f.kind(),
                FormationKind::BattalionFormation
                    | FormationKind::Force
                    | FormationKind::AdHocGroup
            )
    })
    .map(|f| f.id())
}

fn binding(sim: &SimulationResource, nav: Navigation) -> Option<EquipmentBinding> {
    let actor = sim.strategic_country()?;
    let subject = nav.subject?;
    if Some(actor) != nav.actor || !Page::Equipment.available(subject, sim) {
        return None;
    }
    let target = if let Some(parent) = nav.equipment_parent {
        parents(sim.state(), actor, subject)
            .any(|p| p == parent)
            .then_some(EquipmentTarget::Formation(parent))?
    } else {
        match subject {
            Subject::Formation(id) => EquipmentTarget::Formation(id),
            Subject::Unit(id) => EquipmentTarget::Unit(id),
        }
    };
    Some(EquipmentBinding {
        actor,
        subject,
        target,
    })
}

fn current(world: &World) -> Option<EquipmentBinding> {
    let nav = world.get_resource::<InspectorState>()?.dossier;
    if !single(
        nav.subject,
        world.get_resource::<MapSelection>()?,
        world.get_resource::<FormationSelection>()?,
    ) {
        return None;
    }
    binding(world.get_resource::<SimulationResource>()?, nav)
}

pub(crate) fn inspected_equipment(world: &World) -> Option<EquipmentTarget> {
    (world
        .get_resource::<HudLayout>()?
        .visible(HudPanel::Inspector)
        && world.get_resource::<InspectorState>()?.dossier.page == Page::Equipment)
        .then(|| current(world).map(|b| b.target))
        .flatten()
}

fn scroll_top(world: &mut World) {
    if let Ok(mut viewport) = world
        .query_filtered::<&mut ScrollPosition, With<InspectorViewport>>()
        .single_mut(world)
    {
        viewport.0.y = 0.;
    }
}

/// The national shortcut also works when a saved HUD preference closed the dock.
pub(crate) fn open_equipment(world: &mut World) {
    if current(world).is_none() {
        if let Some(actor) = world.resource::<SimulationResource>().strategic_country() {
            crate::industry::open_stockpiles(world, actor);
        }
        return;
    }
    let nav = &mut world.resource_mut::<InspectorState>().dossier;
    nav.page = Page::Equipment;
    nav.equipment_parent = None;
    nav.highlight = None;
    world
        .resource_mut::<HudLayout>()
        .open_details(crate::hud::HudDetails::Selection);
    scroll_top(world);
}

/// Recheck the exact subject, actor and displayed ancestor on the press frame.
pub(crate) fn equipment_action(world: &mut World, action: Action, expected: EquipmentBinding) {
    if current(world) != Some(expected) || inspected_equipment(world) != Some(expected.target) {
        return;
    }
    let sim = world.resource::<SimulationResource>();
    match action {
        Action::Parent(id)
            if parents(sim.state(), expected.actor, expected.subject).any(|p| p == id) =>
        {
            world
                .resource_mut::<InspectorState>()
                .dossier
                .equipment_parent = Some(id);
            scroll_top(world);
        }
        Action::Selected => {
            world
                .resource_mut::<InspectorState>()
                .dossier
                .equipment_parent = None;
            scroll_top(world);
        }
        Action::Replacement(priority) if !sim.encounter_finished() => {
            let Some(actor) = sim.state().country(expected.actor) else {
                return;
            };
            let command = GameCommand::SetEquipmentPriority {
                issuing_faction: actor.faction,
                target: expected.target,
                priority,
            };
            if sim.permits_command(&command) {
                world
                    .resource_mut::<crate::simulation::CommandQueue>()
                    .push(command);
            }
        }
        _ => {}
    }
}

fn label(state: &GameState, target: EquipmentTarget) -> String {
    match target {
        EquipmentTarget::Unit(id) => format!("U{}", id.value()),
        EquipmentTarget::Formation(id) => {
            let kind = state
                .oob()
                .formation(id)
                .map_or("Command", |f| f.kind().technical_label());
            format!("{kind} F{}", id.value())
        }
    }
}

#[derive(Default, Eq, PartialEq)]
struct Inventory {
    rows: std::collections::BTreeMap<EquipmentFamily, EquipmentTotals>,
    units: usize,
    hqs: usize,
}

impl Inventory {
    fn read(state: &GameState, actor: CountryId, target: EquipmentTarget) -> Self {
        let mut result = Self::default();
        let mut add = |id: UnitId, hq: bool| {
            if state.unit_country(id) != Some(actor) {
                return;
            }
            let mut inventory = state.unit_equipment_inventory(id).peekable();
            if inventory.peek().is_none() {
                return;
            }
            result.units += 1;
            result.hqs += usize::from(hq);
            for (family, item) in inventory {
                let row = result.rows.entry(family).or_default();
                row.authorised += u64::from(item.authorised);
                row.held += u64::from(item.held);
                row.operational += u64::from(item.operational);
            }
        };
        let oob = state.oob();
        match target {
            EquipmentTarget::Unit(id) => add(id, oob.hq_formation_for_unit(id).is_some()),
            EquipmentTarget::Formation(id) => {
                for unit in state.equipment_members(id) {
                    add(unit, oob.hq_formation_for_unit(unit).is_some());
                }
            }
        }
        result
    }
}

#[derive(PartialEq, Eq)]
struct Stamp {
    root: Entity,
    scope: EquipmentBinding,
    revision: u64,
    hierarchy: u64,
    standing: u64,
    priority: (EquipmentPriority, Option<EquipmentTarget>),
    reason: Option<&'static str>,
    finished: bool,
}

#[derive(Default)]
pub(super) struct Panel(Option<Stamp>);

impl Panel {
    pub(super) fn sync(
        &mut self,
        commands: &mut Commands,
        root: Entity,
        nav: Navigation,
        sim: &SimulationResource,
        theme: &OperationalUiTheme,
    ) {
        let Some(scope) = binding(sim, nav) else {
            self.0 = None;
            commands.entity(root).despawn_children();
            return;
        };
        let state = sim.state();
        let stamp = Stamp {
            root,
            scope,
            revision: state.equipment_revision(),
            hierarchy: state.oob_structure_revision(),
            standing: state.operational_membership_revision(),
            priority: state.equipment_priority(scope.target),
            reason: match scope.target {
                EquipmentTarget::Unit(id) => Some(state.equipment_delivery(id).label()),
                EquipmentTarget::Formation(_) => None,
            },
            finished: sim.encounter_finished(),
        };
        if self.0.as_ref() == Some(&stamp) {
            return;
        }
        commands
            .entity(root)
            .despawn_children()
            .with_children(|body| draw(body, theme, state, &stamp));
        self.0 = Some(stamp);
    }
}

fn caption(p: &mut ChildSpawnerCommands, label: impl Into<String>, colour: Color) {
    p.spawn((
        Text::new(label),
        widgets::label(13., 540),
        TextColor(colour),
        Node {
            flex_shrink: 0.,
            max_width: percent(100.),
            ..default()
        },
    ));
}

fn control(
    p: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    binding: EquipmentBinding,
    action: Action,
    title: &str,
    enabled: bool,
) {
    p.spawn((
        Button,
        binding,
        action,
        UiButtonEnabled(enabled),
        Node {
            padding: UiRect::axes(px(7.), px(5.)),
            min_height: px(28.),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(theme.button_color(Interaction::None, enabled, false)),
    ))
    .with_child((
        Text::new(title),
        widgets::label(12., 560),
        TextColor(if enabled {
            theme.text
        } else {
            theme.disabled_tint
        }),
    ));
}

fn row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: px(4.),
        row_gap: px(4.),
        flex_shrink: 0.,
        ..default()
    }
}

fn draw(p: &mut ChildSpawnerCommands, t: &OperationalUiTheme, state: &GameState, stamp: &Stamp) {
    use EquipmentPriority::*;
    let scope = stamp.scope;
    let target = scope.target;
    let (priority, source) = stamp.priority;
    let origin = match source {
        Some(id) if id == target => "override".to_owned(),
        Some(id) => format!("from {}", label(state, id)),
        None => "national default".to_owned(),
    };
    caption(
        p,
        format!(
            "{}    /    {priority:?} priority · {origin}",
            label(state, target)
        ),
        t.accent,
    );
    p.spawn(row()).with_children(|p| {
        for (value, title) in [
            (None, "Inherit"),
            (Some(Low), "Low"),
            (Some(Normal), "Normal"),
            (Some(High), "High"),
        ] {
            let current = (source == Some(target)).then_some(priority);
            control(
                p,
                t,
                scope,
                Action::Replacement(value),
                title,
                !stamp.finished && current != value,
            );
        }
    });
    let selected = match scope.subject {
        Subject::Unit(id) => EquipmentTarget::Unit(id),
        Subject::Formation(id) => EquipmentTarget::Formation(id),
    };
    p.spawn(row()).with_children(|p| {
        if target != selected {
            control(p, t, scope, Action::Selected, "Selection", true);
        }
        for id in parents(state, scope.actor, scope.subject) {
            let parent = EquipmentTarget::Formation(id);
            control(
                p,
                t,
                scope,
                Action::Parent(id),
                &label(state, parent),
                target != parent,
            );
        }
    });
    if let Some(reason) = stamp.reason {
        caption(p, format!("Delivery   ·   {reason}"), t.secondary);
    }
    let inventory = Inventory::read(state, scope.actor, target);
    if let EquipmentTarget::Formation(id) = target {
        caption(
            p,
            format!(
                "{} units including {} HQ. Loans stay with their original command.",
                inventory.units, inventory.hqs
            ),
            t.secondary,
        );
        if let Some(key) = state.equipment_template(id)
            && let Some(template) = state
                .templates()
                .get(key)
                .filter(|item| item.owner == scope.actor)
        {
            caption(
                p,
                format!(
                    "Template #{}   ·   revision {}   /   Company allowances",
                    key.id.0, key.version
                ),
                t.secondary,
            );
            for group in &template.draft.groups {
                for company in &group.companies {
                    let definition = company.definition();
                    let shares = group.company_shares(*company);
                    let (assignment, amount) = if company.allocation.is_distributed() {
                        let total = shares.iter().map(|s| u32::from(s.equipment)).sum();
                        let parts = shares
                            .iter()
                            .map(|s| s.equipment.to_string())
                            .collect::<Vec<_>>();
                        (format!("Distributed {}", parts.join(" + ")), total)
                    } else {
                        ("Held at HQ".to_owned(), u32::from(definition.equipment))
                    };
                    caption(
                        p,
                        format!(
                            "{}   ·   {} {}   ·   {assignment}",
                            definition.label, amount, definition.equipment_label
                        ),
                        t.secondary,
                    );
                }
            }
        }
    }
    caption(p, "Authorised   /   held   /   operational", t.accent);
    let mut rows = inventory.rows.into_iter().collect::<Vec<_>>();
    rows.sort_by_key(|(_, totals)| (totals.missing() == 0, totals.damaged() == 0));
    for (family, totals) in rows {
        let missing = totals.missing();
        let damaged = totals.damaged();
        let stock = state.equipment_totals(scope.actor, family).stockpile;
        p.spawn((
            Node {
                padding: UiRect::axes(px(7.), px(5.)),
                ..column()
            },
            BackgroundColor(t.row_alternate),
        ))
        .with_children(|p| {
            caption(
                p,
                format!(
                    "{}    {} / {} / {}",
                    family.label(),
                    totals.authorised,
                    totals.held,
                    totals.operational
                ),
                t.text,
            );
            if missing > 0 {
                let reason = if stock == 0 {
                    "No national stock".to_owned()
                } else {
                    format!("{stock} in stock · check unit delivery")
                };
                caption(p, format!("Short {missing}    ·    {reason}"), t.warning);
            }
            if damaged > 0 {
                caption(
                    p,
                    format!("{damaged} held offline · repair unavailable"),
                    t.critical,
                );
            }
        });
    }
    caption(
        p,
        "Only missing items draw replacements. Ammunition and personnel are separate.",
        t.muted,
    );
}
