//! Bounded presentation of the controlled country's authoritative independent roots.
use super::*;
use crate::hierarchy_input::HierarchyAction;
use crate::ui_theme::UiKeyboardSurface;

#[derive(Clone, Copy)]
pub(super) enum Field {
    Name,
    Leader,
    Forces,
    Availability,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum AssignmentStatus {
    #[default]
    All,
    Available,
    Blocked,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct AssignmentFilter {
    pub(super) echelon: Option<FormationKind>,
    status: AssignmentStatus,
}

impl AssignmentFilter {
    pub(super) fn next_status(&mut self) {
        self.status = match self.status {
            AssignmentStatus::All => AssignmentStatus::Available,
            AssignmentStatus::Available => AssignmentStatus::Blocked,
            AssignmentStatus::Blocked => AssignmentStatus::All,
        };
    }

    pub(super) fn next_echelon(&self, kinds: &[FormationKind]) -> Option<FormationKind> {
        match self.echelon {
            None => kinds.first().copied(),
            Some(kind) => kinds
                .iter()
                .position(|item| *item == kind)
                .and_then(|index| kinds.get(index + 1))
                .copied(),
        }
    }

    fn admits(self, kind: FormationKind, blocked: bool) -> bool {
        self.echelon.is_none_or(|wanted| wanted == kind)
            && match self.status {
                AssignmentStatus::All => true,
                AssignmentStatus::Available => !blocked,
                AssignmentStatus::Blocked => blocked,
            }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct AssignmentRosterStamp {
    owner: CountryId,
    revision: u64,
    pub(super) membership_revision: u64,
    filter: AssignmentFilter,
    search: String,
    chosen: Option<FormationId>,
    intent: Option<HierarchyAction>,
}

pub(super) fn setup(
    commands: &mut Commands,
    theme: &OperationalUiTheme,
    font: Option<Handle<Font>>,
) {
    let panel = commands
        .spawn((
            Name::new("Independent Commands"),
            HudPanel::Assignment,
            UiPointerSurface,
            UiKeyboardSurface,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(8.)),
                row_gap: px(4.),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            Visibility::Hidden,
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
        ))
        .with_children(|body| manager::setup(body, theme))
        .id();
    // Match the OOB's bundled typeface, including accents in officer names.
    if let Some(font) = font {
        commands.queue(move |world: &mut World| {
            let mut pending = vec![panel];
            while let Some(id) = pending.pop() {
                if let Some(children) = world.get::<Children>(id) {
                    pending.extend(children.iter());
                }
                if let Some(mut style) = world.get_mut::<TextFont>(id) {
                    style.font = font.clone().into();
                }
            }
        });
    }
}

pub(super) fn setup_roots(body: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    body.spawn(Node {
        flex_shrink: 0.,
        ..default()
    })
    .with_children(|row| manager::pick(row, manager::Source::Detach, theme));
    controls(
        body,
        theme,
        &[
            (Action::Echelon, "Echelon"),
            (Action::Status, "Status"),
            (Action::Previous, "<"),
            (Action::Next, ">"),
        ],
    );
    super::label(body, LabelKind::Page, theme);
    super::label(body, LabelKind::ParentPage, theme);
    for slot in 0..PAGE_SIZE {
        body.spawn((
            ParentRow(slot),
            Button,
            Action::Parent(slot),
            UiButtonEnabled(false),
            Node {
                padding: UiRect::all(px(5.)),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(theme.button_normal),
        ))
        .with_children(|row| super::label(row, LabelKind::Parent(slot), theme));
    }
    controls(
        body,
        theme,
        &[
            (Action::ParentPrevious, "Previous superiors"),
            (Action::ParentNext, "Next superiors"),
            (Action::Keep, "Keep independent"),
            (Action::CancelParent, "Close choices"),
        ],
    );
    for slot in 0..PAGE_SIZE {
        body.spawn((
            Row(slot),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                padding: UiRect::all(px(5.)),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(theme.row_alternate),
        ))
        .with_children(|row| {
            row.spawn(Node {
                flex_shrink: 0.,
                ..default()
            })
            .with_children(|line| manager::pick(line, manager::Source::Independent(slot), theme));
            controls(
                row,
                theme,
                &[
                    (Action::Inspect(slot), "Inspect"),
                    (Action::Locate(slot), "Locate"),
                    (Action::Choose(slot), "Assign / keep"),
                ],
            );
        });
    }
}

pub(super) fn candidate(ui: &PersonnelUi, slot: usize) -> Option<FormationId> {
    ui.candidates
        .get(ui.page * PAGE_SIZE + slot)
        .map(|row| row.0)
}

fn row_for(
    rows: &[ech_sim::IndependentCommandRow],
    id: FormationId,
) -> Option<&ech_sim::IndependentCommandRow> {
    rows.binary_search_by_key(&id, |row| row.formation)
        .ok()
        .and_then(|index| rows.get(index))
}

pub(super) fn refresh(
    world: &mut World,
    owner: CountryId,
    revision: u64,
    membership_revision: u64,
) {
    let ui = world.resource::<PersonnelUi>();
    let current_list = ui.stamp.as_ref().filter(|old| {
        old.owner == owner
            && old.revision == revision
            && old.membership_revision == membership_revision
            && old.search == ui.search
            && old.intent == ui.manager.intent
            && old.filter == ui.filter
    });
    if let Some(stamp) = current_list {
        if stamp.chosen == ui.chosen {
            return;
        }
        // Changing the target visits its indexed superior candidates only.
        let chosen = ui.chosen;
        let state = world.resource::<SimulationResource>().state();
        let parents = chosen.map_or_else(Vec::new, |id| state.country_command_parents(owner, id));
        let mut ui = world.resource_mut::<PersonnelUi>();
        if let Some(stamp) = &mut ui.stamp {
            stamp.chosen = chosen;
        }
        ui.parents = parents;
        ui.parent_page = 0;
        ui.displayed = None;
        if chosen.is_some() {
            // The parent picker is above the rows; reveal it after a choice made far down the page.
            for (role, mut scroll) in world
                .query::<(&HudPanel, &mut ScrollPosition)>()
                .iter_mut(world)
            {
                if *role == HudPanel::Assignment {
                    scroll.y = 0.;
                }
            }
        }
        return;
    }
    let state = world.resource::<SimulationResource>().state();
    let roots = state.independent_commands(owner);
    let ready = roots.iter().filter(|root| root.blocked.is_none()).count();
    let blocked = roots.len() - ready;
    let mut kinds = BTreeSet::new();
    let search = ui.search.to_lowercase();
    let candidates: Vec<_> = roots
        .iter()
        .filter_map(|root| {
            let record = state.oob().formation(root.formation)?;
            if ui
                .manager
                .intent
                .is_some_and(|intent| !manager::eligible(state, root.formation, intent))
            {
                return None;
            }
            kinds.insert(record.kind());
            let matches_name = search.is_empty()
                || record.technical_label().to_lowercase().contains(&search)
                || record
                    .unit()
                    .and_then(|id| state.unit(id))
                    .is_some_and(|unit| unit.technical_label().to_lowercase().contains(&search));
            (ui.filter.admits(record.kind(), root.blocked.is_some()) && matches_name)
                .then_some((root.formation, root.blocked.is_none()))
        })
        .collect();
    let chosen = ui.chosen.filter(|id| {
        candidates
            .binary_search_by_key(id, |row| row.0)
            .ok()
            .and_then(|index| candidates.get(index))
            .is_some_and(|(_, ready)| *ready || state.can_keep_independent(owner, *id))
    });
    let parents = chosen.map_or_else(Vec::new, |id| state.country_command_parents(owner, id));

    let mut ui = world.resource_mut::<PersonnelUi>();
    ui.stamp = Some(AssignmentRosterStamp {
        owner,
        revision,
        membership_revision,
        filter: ui.filter,
        search: ui.search.clone(),
        chosen,
        intent: ui.manager.intent,
    });
    ui.chosen = chosen;
    ui.manager.selection = None;
    ui.echelons = kinds.into_iter().collect();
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
    ui.displayed = None;
}

fn own_physical_unit<'a>(
    state: &'a ech_sim::GameState,
    record: &ech_sim::FormationRecord,
) -> Option<&'a ech_sim::Unit> {
    record
        .unit()
        .into_iter()
        .chain(record.hq_unit())
        .filter_map(|id| state.unit(id))
        .find(|unit| unit.is_on_map())
}

pub(super) fn select_command(world: &mut World, id: FormationId) {
    let state = world.resource::<SimulationResource>().state();
    let leaf = state
        .oob()
        .formation(id)
        .filter(|f| f.kind() == FormationKind::BattalionFormation)
        .and_then(|f| own_physical_unit(state, f))
        .map(|unit| (unit.id(), unit.faction(), unit.position()));
    if let Some((unit, side, coord)) = leaf {
        world.resource_mut::<FormationSelection>().clear();
        let mut selection = world.resource_mut::<MapSelection>();
        selection.select_unit(unit, side, false);
        selection.set_selected(Some(coord));
        world.resource_mut::<InspectorState>().focus_unit();
        world
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::UnitSelection);
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Selection);
    } else {
        inspect(world, id);
    }
}

pub(super) fn locate(world: &mut World, id: FormationId) {
    let simulation = world.resource::<SimulationResource>();
    let state = simulation.state();
    let Some(record) = state.oob().formation(id) else {
        return;
    };
    let unit = own_physical_unit(state, record).or_else(|| {
        state
            .oob()
            .effective_descendant_unit_ids(id, state.clock().elapsed())
            .into_iter()
            .filter_map(|member| state.unit(member))
            .find(|unit| unit.is_on_map())
    });
    let Some(coord) = unit.map(ech_sim::Unit::position) else {
        return;
    };
    let ground = crate::map_layout::micro_hex_center_xz(coord);
    let height = simulation.tile(coord).map_or(0., |tile| {
        crate::terrain::elevation_to_world_height(tile.elevation())
    });
    crate::playable_encounter::locate_on_map(world, Vec3::new(ground.x, height, ground.y));
}

/// Transfer explicit stable sources to the existing Create Corps / Form Army workflow.
pub(super) fn use_marked(world: &mut World) {
    let count = world.resource::<FormationSelection>().iter().len();
    if count == 0 {
        return;
    }
    let mut units = world.resource_mut::<MapSelection>();
    units.clear_units();
    units.set_selected(None);
    world.resource_mut::<InspectorState>().focus_formation();
    world
        .resource_mut::<crate::toolbar::ToolbarState>()
        .activate(if count > 1 {
            crate::toolbar::ToolbarContext::GroupingSelection
        } else {
            crate::toolbar::ToolbarContext::FormationSelection
        });
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Selection);
}

/// Command creation and transfer are separate opportunities. Only label an
/// arrival as joining existing orders when that admission has really happened.
fn availability(
    state: &ech_sim::GameState,
    owner: CountryId,
    row: &ech_sim::IndependentCommandRow,
) -> String {
    let mut label = match row.blocked.as_ref() {
        Some(ech_sim::CommandAssignmentRejection::NoLegalSuperior) => {
            "No suitable superior".to_owned()
        }
        Some(reason) => assignment_reason(state, reason),
        None => {
            let parents = state.country_command_parents(owner, row.formation);
            if parents.is_empty() {
                "No suitable superior".to_owned()
            } else if parents
                .iter()
                .all(|&id| state.command_has_retained_orders(id))
            {
                "Available for assignment · membership only".to_owned()
            } else {
                "Available for assignment".to_owned()
            }
        }
    };
    let army = manager::eligible(state, row.formation, HierarchyAction::FormArmy);
    let corps = manager::eligible(state, row.formation, HierarchyAction::CreateCorps);
    if manager::eligible(state, row.formation, HierarchyAction::FormArmyGroup) {
        label.push_str(" · Army Group candidate");
    }
    label.push_str(match (army, corps) {
        (true, true) => " · Army or Corps candidate",
        (true, false) => " · Army candidate",
        (false, true) => " · Corps candidate",
        _ => "",
    });
    label
}

pub(super) fn label(
    kind: LabelKind,
    state: &ech_sim::GameState,
    owner: CountryId,
    ui: &PersonnelUi,
) -> String {
    let name = |id| {
        state
            .oob()
            .formation(id)
            .map_or("Unavailable", |record| record.technical_label())
    };
    match kind {
        LabelKind::Echelon => ui
            .filter
            .echelon
            .map_or("All ranks", FormationKind::technical_label)
            .into(),
        LabelKind::Status => match ui.filter.status {
            AssignmentStatus::All => "Any status",
            AssignmentStatus::Available => "Can join",
            AssignmentStatus::Blocked => "Cannot join",
        }
        .into(),
        LabelKind::Search if ui.searching => format!("Search: {} | Enter to finish", ui.search),
        LabelKind::Search if !ui.search.is_empty() => format!("Search: {}", ui.search),
        LabelKind::Search => String::new(),
        LabelKind::Page if ui.candidates.is_empty() => "No matching independent commands.".into(),
        LabelKind::Page if ui.manager.intent.is_some() => format!(
            "Creation candidates  ·  {}  ·  Page {} / {}",
            ui.candidates.len(),
            ui.page + 1,
            ui.candidates.len().div_ceil(PAGE_SIZE).max(1)
        ),
        LabelKind::Page => format!(
            "{} can join   ·   {} cannot join   ·   Filtered {}   ·   {}/{}",
            ui.ready,
            ui.blocked,
            ui.candidates.len(),
            ui.page + 1,
            ui.candidates.len().div_ceil(PAGE_SIZE).max(1)
        ),
        LabelKind::Row(slot, field) => {
            let Some(id) = candidate(ui, slot) else {
                return String::new();
            };
            let Some(root) = row_for(state.independent_commands(owner), id) else {
                return String::new();
            };
            let Some(record) = state.oob().formation(id) else {
                return String::new();
            };
            match field {
                Field::Name => {
                    let marker = if ui.marked.contains(&id) { "> " } else { "" };
                    let mark =
                        crate::military::symbol(record.kind());
                    format!("{marker}{mark}    {}", name(id))
                }
                Field::Leader => state.commander_for_formation(id).map_or_else(
                    || {
                        if state.named_commanders_enabled() {
                            "Commander vacant"
                        } else {
                            "Unnamed command"
                        }
                        .to_owned()
                    },
                    |o| format!("{} {}", o.rank.label(), o.name),
                ),
                Field::Forces => {
                    let count = match root.battalions {
                        1 => "1 Battalion".into(),
                        n => format!("{n} Battalions"),
                    };
                    let children = state
                        .oob()
                        .effective_children(id, state.clock().elapsed())
                        .len();
                    let units = state.effective_operational_manoeuvre_battalion_ids(id);
                    let summary = formation_summary(state, id, &units).summary();
                    format!("{children} direct  ·  {count}  ·  {summary}")
                }
                Field::Availability => manager::destination(ui, Some(id))
                    .unwrap_or_else(|| availability(state, owner, root)),
            }
        }
        LabelKind::ParentPage => ui.chosen.map_or_else(String::new, |id| {
            let count=manager::selected_ids(ui,id).len();
            if count>1{
                return format!("Assign {count} selected commands\nChoose a shared superior or close choices to adjust selection.");
            }
            if ui.parents.is_empty() {
                return format!(
                    "{}\nNo legal superior. You may explicitly keep this command independent.",
                    name(id)
                );
            }
            format!(
                "Assign {}\n{} possible superiors  |  Page {} of {}",
                name(id),
                ui.parents.len(),
                ui.parent_page + 1,
                ui.parents.len().div_ceil(PAGE_SIZE).max(1)
            )
        }),
        LabelKind::Parent(slot) => ui
            .parents
            .get(ui.parent_page * PAGE_SIZE + slot)
            .zip(ui.chosen)
            .map_or_else(String::new, |(id, child)| {
                match manager::target(state,owner, &manager::selected_ids(ui,child), Some(*id)) {
                    Ok(_) if state.command_has_retained_orders(*id) => format!("Assign to {} · membership only",name(*id)),
                    Ok(_) => format!("Assign to {}", name(*id)),
                    Err(why) => format!("{}  |  {why}", name(*id)),
                }
            }),
        _ => String::new(),
    }
}

#[derive(Default)]
pub(super) struct PageActions {
    pub(super) previous: bool,
    pub(super) next: bool,
    pub(super) choosing: bool,
    pub(super) can_keep: bool,
    pub(super) parent_previous: bool,
    pub(super) parent_next: bool,
    pub(super) has_echelons: bool,
    pub(super) has_marks: bool,
    pub(super) assignable: [bool; PAGE_SIZE],
    pub(super) destinations: [bool; PAGE_SIZE],
    pub(super) locatable: [bool; PAGE_SIZE],
}

impl PageActions {
    pub(super) fn new(ui: &PersonnelUi, state: &ech_sim::GameState, owner: CountryId) -> Self {
        let mut actions = Self {
            previous: ui.page > 0,
            next: (ui.page + 1) * PAGE_SIZE < ui.candidates.len(),
            choosing: ui.chosen.is_some(),
            can_keep: ui.chosen.is_some_and(|id| {
                manager::selected_ids(ui, id).len() == 1 && state.can_keep_independent(owner, id)
            }),
            parent_previous: ui.parent_page > 0,
            parent_next: (ui.parent_page + 1) * PAGE_SIZE < ui.parents.len(),
            has_echelons: !ui.echelons.is_empty() || ui.filter.echelon.is_some(),
            has_marks: !ui.marked.is_empty()
                && ui.marked.iter().all(|&id| {
                    state
                        .oob()
                        .formation(id)
                        .is_some_and(|r| r.kind() != FormationKind::BattalionFormation)
                }),
            assignable: [false; PAGE_SIZE],
            destinations: std::array::from_fn(|slot| {
                ui.chosen
                    .zip(ui.parents.get(ui.parent_page * PAGE_SIZE + slot))
                    .is_some_and(|(id, parent)| {
                        manager::target(state, owner, &manager::selected_ids(ui, id), Some(*parent))
                            .is_ok()
                    })
            }),
            locatable: [false; PAGE_SIZE],
        };
        for slot in 0..PAGE_SIZE {
            let Some(id) = candidate(ui, slot) else {
                break;
            };
            let Some(record) = state.oob().formation(id) else {
                continue;
            };
            let Some(row) = row_for(state.independent_commands(owner), id) else {
                continue;
            };
            actions.assignable[slot] =
                state.can_keep_independent(owner, id) || row.blocked.is_none();
            actions.locatable[slot] =
                row.battalions > 0 || own_physical_unit(state, record).is_some();
        }
        actions
    }
}

/// Let keyboard users reach controls below the visible part of either national dock.
pub(super) fn scroll_with_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    hud: Res<HudLayout>,
    ui: Res<PersonnelUi>,
    mut panels: Query<(&HudPanel, &ComputedNode, &mut ScrollPosition)>,
) {
    if ui.searching {
        return;
    }
    let direction = match (
        keys.just_pressed(KeyCode::PageDown),
        keys.just_pressed(KeyCode::PageUp),
    ) {
        (true, false) => 1.,
        (false, true) => -1.,
        _ => return,
    };
    for (role, node, mut position) in &mut panels {
        if matches!(role, HudPanel::Assignment | HudPanel::Personnel) && hud.visible(*role) {
            let scale = node.inverse_scale_factor();
            let limit = ((node.content_size().y - node.size().y) * scale).max(0.);
            let jump = node.size().y * scale * 0.8;
            position.y = (position.y + direction * jump).clamp(0., limit);
        }
    }
}

pub(super) fn style_buttons(
    ui: Res<PersonnelUi>,
    theme: Res<OperationalUiTheme>,
    mut buttons: Query<(
        &Action,
        Ref<Interaction>,
        Ref<UiButtonEnabled>,
        &mut BackgroundColor,
    )>,
) {
    for (action, interaction, enabled, mut color) in &mut buttons {
        if ui.is_changed() || interaction.is_changed() || enabled.is_changed() {
            if let Action::Manage(manager::Control::Pick(source)) = *action {
                color.set_if_neq(BackgroundColor(manager::row_color(
                    &ui,
                    source,
                    &theme,
                    *interaction,
                )));
                continue;
            }
            let selected = match *action {
                Action::Choose(slot) => ui.chosen.is_some() && candidate(&ui, slot) == ui.chosen,
                Action::Quantity(quantity) => ui.quantity.max(1) == quantity,
                Action::Echelon => ui.filter.echelon.is_some(),
                Action::Status => ui.filter.status != AssignmentStatus::All,
                Action::Search => ui.searching,
                _ => false,
            };
            color.set_if_neq(BackgroundColor(theme.button_color(
                *interaction,
                enabled.0,
                selected,
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_paging_scrolls_only_the_visible_national_dock_in_scaled_coordinates() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<HudLayout>();
        world.init_resource::<PersonnelUi>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.insert_resource(bevy::ui::UiScale(1.));
        world.spawn((Window::default(), bevy::window::PrimaryWindow));
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Assignment);
        crate::hud::refresh_layout(&mut world);
        let spawn = |world: &mut World, role| {
            world
                .spawn((
                    role,
                    ComputedNode {
                        size: Vec2::new(400., 200.),
                        content_size: Vec2::new(400., 400.),
                        inverse_scale_factor: 0.5,
                        ..default()
                    },
                    ScrollPosition::default(),
                ))
                .id()
        };
        let visible = spawn(&mut world, HudPanel::Assignment);
        let hidden = spawn(&mut world, HudPanel::Personnel);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::PageDown);
        world.run_system_once(scroll_with_keyboard).unwrap();
        assert_eq!(world.get::<ScrollPosition>(visible).unwrap().y, 80.);
        assert_eq!(world.get::<ScrollPosition>(hidden).unwrap().y, 0.);
        world.run_system_once(scroll_with_keyboard).unwrap();
        assert_eq!(world.get::<ScrollPosition>(visible).unwrap().y, 100.);
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(KeyCode::PageUp);
        world.run_system_once(scroll_with_keyboard).unwrap();
        assert_eq!(world.get::<ScrollPosition>(visible).unwrap().y, 20.);
    }

    #[test]
    fn blocked_independent_headquarters_can_open_its_explicit_retention_action() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = ech_sim::build_provisional_scenario(map).unwrap();
        state
            .enable_personnel(ech_sim::PersonnelConfig::v1(
                [ech_sim::PersonnelPools::new(100, 10, 10, 10); 2],
                ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
            ))
            .unwrap();
        state.enable_named_commanders(17).unwrap();
        let country = state.unique_country_for_faction(FactionId::SideA).unwrap();
        let revision = state.independent_commands_revision();
        let membership = state.operational_membership_revision();
        let mut world = World::new();
        world.insert_resource(SimulationResource::for_player(state, FactionId::SideA));
        world.init_resource::<PersonnelUi>();
        let id = FormationId::new(140);
        world.resource_mut::<PersonnelUi>().search = "3rd Infantry Division".into();
        refresh(&mut world, country, revision, membership);
        let ui = world.resource::<PersonnelUi>();
        assert_eq!(ui.candidates, [(id, false)]);
        let state = world.resource::<SimulationResource>().state();
        assert!(PageActions::new(ui, state, country).assignable[0]);
        world.resource_mut::<PersonnelUi>().chosen = Some(id);
        refresh(&mut world, country, revision, membership);
        let ui = world.resource::<PersonnelUi>();
        assert_eq!(ui.chosen, Some(id));
        assert!(ui.parents.is_empty());
        assert!(
            label(
                LabelKind::ParentPage,
                world.resource::<SimulationResource>().state(),
                country,
                ui
            )
            .contains("keep this command independent")
        );
    }
}
