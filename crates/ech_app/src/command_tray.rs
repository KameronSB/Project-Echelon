//! Compact command rosters. Stable identities are shared with the national manager.
//! Retain only a viewport of widgets and rebuild the list on membership changes.
use crate::{
    combat::CombatVisibilityPolicy,
    hierarchy_input::HierarchyAction,
    hud::{HudLayout, HudPanel},
    oob_panel::{BrowserFont, OobBrowserInput},
    operational_ui::{FormationSelection, InspectorState},
    personnel_ui,
    selection::{MapSelection, SelectionContext, SelectionModifiers, UnitSelectionAction},
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::{OperationalUiTheme, UiInputCapture, UiPointerSurface, UiScaleContext},
};
use bevy::{
    input::{ButtonState, keyboard::KeyboardInput, mouse::AccumulatedMouseScroll},
    prelude::*,
    window::PrimaryWindow,
};
use ech_sim::{CountryId, FormationId, FormationKind, GameState, UnitId, UnitRole};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct CommandTrayPlugin;
impl Plugin for CommandTrayPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<CommandTray>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PreUpdate,
                input
                    .after(OobBrowserInput)
                    .after(crate::hud::refresh_layout)
                    .before(crate::ui_theme::route_ui_input),
            )
            .add_session_systems(Update, paint.after(crate::hud::HudApplied));
    }
}

const POOL: usize = 10;
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp(CountryId, CombatVisibilityPolicy, u64, u64, u64, u64);
struct Row {
    id: FormationId,
    unit: Option<UnitId>,
    name: String,
    key: String,
    marker: &'static str,
    availability: &'static str,
    count: usize,
    eligible: bool,
    kind: FormationKind,
    assignable: bool,
}

/// Includes deliberately independent and top-level commands as well as the
/// authoritative attention roster. The latter remains available to national AI.
pub(crate) fn independent_roots(
    state: &GameState,
    owner: CountryId,
    policy: CombatVisibilityPolicy,
) -> Vec<FormationId> {
    let oob = state.oob();
    let now = state.clock().elapsed();
    oob.formations()
        .filter(|record| {
            record.is_active()
                && policy.permits(record.faction())
                && state.command_formation_country(record.id()) == Some(owner)
                && oob.effective_parent(record.id(), now).is_none()
                && record
                    .unit()
                    .is_none_or(|u| state.unit(u).is_some_and(|u| u.is_on_map()))
        })
        .map(ech_sim::FormationRecord::id)
        .collect()
}

pub(crate) fn root_assignable(state: &GameState, owner: CountryId, id: FormationId) -> bool {
    let roots = state.independent_commands(owner);
    match roots.binary_search_by_key(&id, |row| row.formation) {
        Ok(i) => roots[i].blocked.is_none(),
        Err(_) => !state.country_command_parents(owner, id).is_empty(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Eligibility {
    #[default]
    All,
    Available,
    Blocked,
}
impl Eligibility {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Available,
            Self::Available => Self::Blocked,
            Self::Blocked => Self::All,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::All => "Any assignment",
            Self::Available => "Direct assign",
            Self::Blocked => "Review / none",
        }
    }
    fn admits(self, assignable: bool) -> bool {
        match self {
            Self::All => true,
            Self::Available => assignable,
            Self::Blocked => !assignable,
        }
    }
}
#[derive(Resource, Default)]
pub(crate) struct CommandTray {
    view: Option<Option<FormationId>>,
    stamp: Option<Stamp>,
    rows: Vec<Row>,
    /// Echelons represented by live national headquarters. Refreshed during
    /// the existing structural roster scan, never by an action hover.
    superior_kinds: BTreeSet<FormationKind>,
    filtered: Vec<usize>,
    search: String,
    echelon: Option<FormationKind>,
    eligibility: Eligibility,
    action_stamp: Option<(Stamp, u64)>,
    actions: ActionAvailability,
    offset: usize,
    cursor: Option<usize>,
    anchor: Option<FormationId>,
    focus: bool,
    typing: bool,
    hover: Option<Part>,
    help: Option<(Rect, &'static str)>,
    keyboard_help: bool,
    last_pointer: Option<Vec2>,
    painted: Option<TrayPaint>,
    press: Option<(Part, Vec2, SelectionModifiers)>,
    last_click: Option<(FormationId, f64)>,
}

/// Visible row and control changes only. Assignment sources and duty revisions
/// invalidate separately, including when a closed tray is reopened.
#[derive(PartialEq)]
struct TrayPaint {
    area: Rect,
    offset: usize,
    hover: Option<Part>,
    cursor: Option<usize>,
    focus: bool,
    typing: bool,
    marks: [bool; POOL],
    actions: ActionAvailability,
}

impl CommandTray {
    pub(crate) fn contextual_help(&self) -> Option<(Rect, &'static str)> {
        self.help
    }

    fn help_at(&self, layout: Layout, actions: ActionAvailability) -> Option<(Rect, &'static str)> {
        let part = if self.keyboard_help && self.focus {
            if self.typing {
                Part::Search
            } else {
                Part::Row(
                    self.cursor
                        .unwrap_or(self.offset)
                        .checked_sub(self.offset)?,
                )
            }
        } else {
            self.hover?
        };
        let rect = layout.bounds(part)?;
        let anchor = Rect::from_corners(layout.area.min + rect.min, layout.area.min + rect.max);
        if let Some(reason) = actions.reason(part) {
            let help = match part {
                Part::CreateCorps => {
                    "Select at least two lower commands on the same side. Use Ctrl to add commands, then review forming a Corps."
                }
                Part::FormArmy => {
                    "Select Corps or lower commands with manoeuvre Battalions. Select Armies alone to review an Army Group."
                }
                Part::Assign
                    if actions.assign == Some("No available superior for this selection") =>
                {
                    "No suitable superior is available. Select lower commands or open Organise to review the hierarchy."
                }
                Part::Assign => "Select commands or a single Battalion, then choose a superior.",
                Part::Locate => {
                    "Select an on-map unit or a command with an available HQ or member."
                }
                _ => reason,
            };
            return Some((anchor, help));
        }
        let help = match part {
            Part::Title => {
                "This roster lists the filtered reports. Scrolling changes the visible rows and keeps the selection."
            }
            Part::Previous if self.offset == 0 => {
                "Already on the first page. Use the next arrow or Page Down to browse."
            }
            Part::Previous => "Show the previous page. Page Up moves keyboard focus up a page.",
            Part::Next if self.offset + layout.n >= self.filtered.len() => {
                "End of the roster. Click to return to the first page."
            }
            Part::Next => "Show the next page. Page Down moves keyboard focus down a page.",
            Part::Close => "Close the roster and keep the selection. Esc exits search first.",
            Part::Search => {
                "Click or press Ctrl+F in the roster to filter by name or ID. Backspace edits the search. Arrows move through matches and Enter selects."
            }
            Part::All if self.filtered.is_empty() => {
                "No matches. Broaden the filters or remove search text to select entries."
            }
            Part::All => {
                "Select eligible commands across all filtered pages. If none qualify, select the listed physical units."
            }
            Part::Clear => "Clear both unit and formation selections. Existing orders continue.",
            Part::Manage => {
                "Open Organise to review reporting relationships and assignment choices."
            }
            Part::Echelon => {
                "Cycle the available echelons or show all. This filters the roster without changing the selection."
            }
            Part::Eligibility => {
                "Cycle all, direct assignment or review required. Existing duties may need review before a transfer."
            }
            Part::CreateCorps => {
                "Review forming a Corps from at least two selected lower commands. Confirm the proposal to change their reporting command."
            }
            Part::FormArmy if actions.army_group => {
                "Review forming an Army Group from selected Armies. Confirm to change their reporting command."
            }
            Part::FormArmy => {
                "Review forming an Army from selected Corps and lower commands. The proposal can create missing Corps."
            }
            Part::Assign => {
                "Choose a superior for the selected commands or one Battalion. Review the assignment before confirming."
            }
            Part::Locate => {
                "Centre the map on the selection. A command can use its HQ or an on-map member."
            }
            Part::Row(i) => match self.row(self.offset + i) {
                None => "No matches. Clear search text or broaden the filters.",
                Some(row) if row.unit.is_some() => {
                    "Click or Enter selects this physical unit. Ctrl toggles and Shift selects a range. Double-click to locate."
                }
                Some(_) => {
                    "Click or Enter selects this command. Ctrl toggles and Shift selects a range. Double-click to locate. Shift+Enter proposes assignment to the focused command."
                }
            },
        };
        Some((anchor, help))
    }

    pub(crate) fn active(&self) -> Option<Option<FormationId>> {
        self.view
    }
    pub(crate) fn row_count(&self) -> usize {
        self.filtered.len()
    }
    fn row(&self, i: usize) -> Option<&Row> {
        self.rows.get(*self.filtered.get(i)?)
    }
    fn filter(&mut self) {
        self.painted = None;
        let query = self.search.trim().to_lowercase();
        self.filtered.clear();
        self.filtered
            .extend(self.rows.iter().enumerate().filter_map(|(i, row)| {
                (row.key.contains(&query)
                    && self.echelon.is_none_or(|kind| row.kind == kind)
                    && self.eligibility.admits(row.assignable))
                .then_some(i)
            }));
        self.cursor = None;
        self.press = None;
        self.hover = None;
        self.last_click = None;
    }
    fn actions(
        &mut self,
        sim: &SimulationResource,
        policy: CombatVisibilityPolicy,
        formations: &FormationSelection,
        units: &MapSelection,
    ) -> ActionAvailability {
        let stamp = self
            .stamp
            .filter(|_| units.units().is_empty())
            .map(|s| (s, formations.revision()));
        // A canonical selection can contain thousands of commands. Reuse its
        // readout while the roster and selection revisions agree.
        if stamp.is_none() || self.action_stamp != stamp {
            self.actions = ActionAvailability::read(sim, policy, Some(formations), units, self);
            self.action_stamp = stamp;
        }
        self.actions
    }
    fn double_release(&mut self, id: FormationId, mods: SelectionModifiers, seconds: f64) -> bool {
        let prior = self.last_click.take();
        if !mods.unmodified() {
            return false;
        }
        if prior.is_some_and(|(previous, at)| previous == id && seconds - at < 0.38) {
            return true;
        }
        self.last_click = Some((id, seconds));
        false
    }
    fn refresh(&mut self, sim: &SimulationResource, policy: CombatVisibilityPolicy) {
        let Some(parent) = self.view else {
            return;
        };
        let Some(owner) = sim.strategic_country() else {
            *self = default();
            return;
        };
        let state = sim.state();
        let stamp = Stamp(
            owner,
            policy,
            state.oob_structure_revision(),
            state.operational_membership_revision(),
            state.independent_commands_revision(),
            state.manoeuvre_roster_revision(),
        );
        if self.stamp == Some(stamp) {
            return;
        }
        let oob = state.oob();
        let now = state.clock().elapsed();
        let allowed = |r: &ech_sim::FormationRecord| {
            r.is_active()
                && policy.permits(r.faction())
                && state.command_formation_country(r.id()) == Some(owner)
        };
        if self.stamp.is_some_and(|s| s.0 != owner)
            || parent.is_some_and(|id| !oob.formation(id).is_some_and(allowed))
        {
            *self = default();
            return;
        }
        self.stamp = Some(stamp);
        self.superior_kinds.clear();
        let records = match parent {
            Some(id) => oob
                .effective_children(id, now)
                .into_iter()
                .filter(|r| allowed(r))
                .collect::<Vec<_>>(),
            None => {
                // Reuse the root walk rather than rescanning the hierarchy to
                // decide whether an Assign action has any possible recipient.
                let mut records = Vec::new();
                for record in oob.formations().filter(|record| allowed(record)) {
                    if record.kind() != FormationKind::BattalionFormation
                        && record.capabilities().is_independently_commandable()
                        && oob
                            .command_node_formation(record.id())
                            .and_then(ech_sim::FormationRecord::hq_unit)
                            .and_then(|id| state.unit(id))
                            .is_some_and(|unit| {
                                unit.role() == UnitRole::Headquarters && unit.is_on_map()
                            })
                    {
                        self.superior_kinds.insert(record.kind());
                    }
                    if oob.effective_parent(record.id(), now).is_none()
                        && record
                            .unit()
                            .is_none_or(|u| state.unit(u).is_some_and(|u| u.is_on_map()))
                    {
                        records.push(record);
                    }
                }
                records
            }
        };
        let roots = state.independent_commands(owner);
        self.rows.clear();
        for r in records {
            let id = r.id();
            let root = roots
                .binary_search_by_key(&id, |row| row.formation)
                .ok()
                .and_then(|i| roots.get(i));
            let unit = r.unit();
            if unit.is_some_and(|u| state.unit(u).is_none_or(|u| !u.is_on_map())) {
                continue;
            }
            let count = root.map_or_else(
                || {
                    state
                        .effective_operational_manoeuvre_battalion_ids(id)
                        .len()
                },
                |row| row.battalions,
            );
            let eligible = crate::operational_ui::formation_is_command_candidate(r);
            let assignable = parent.is_none() && root_assignable(state, owner, id);
            let availability = if parent.is_some() {
                if r.administrative_parent() != parent {
                    if state
                        .battle_groups()
                        .any(|g| g.loans.iter().any(|loan| loan.formation == id))
                    {
                        "Temp. loan"
                    } else {
                        "Attached"
                    }
                } else if r.capabilities().is_independently_commandable() {
                    "Reports · command"
                } else {
                    "Reports"
                }
            } else if state.formation_kept_independent(id) {
                "Kept independent"
            } else if root.is_some_and(|row| {
                matches!(
                    row.blocked,
                    Some(ech_sim::CommandAssignmentRejection::NoLegalSuperior)
                )
            }) {
                "No superior"
            } else if root.is_some_and(|row| row.blocked.is_some()) {
                "Blocked · review"
            } else if r.kind() == FormationKind::BattalionFormation {
                "Detached"
            } else if assignable {
                "Can assign"
            } else {
                "No superior"
            };
            let marker = crate::military::symbol(r.kind());
            let name = r.technical_label().to_owned();
            let key = format!(
                "{marker} {name} #{} {:?} {availability}",
                id.value(),
                r.kind()
            )
            .to_lowercase();
            let key = if let Some(unit) = unit.and_then(|u| state.unit(u)) {
                format!(
                    "{key} #f{} #u{} {}",
                    id.value(),
                    unit.id().value(),
                    unit.technical_label().to_lowercase()
                )
            } else {
                format!("{key} #f{}", id.value())
            };
            self.rows.push(Row {
                id,
                unit,
                name,
                key,
                marker,
                availability,
                count,
                eligible,
                kind: r.kind(),
                assignable,
            });
        }
        self.rows.sort_by_key(|row| row.id);
        self.filter();
    }

    fn plausible_root_assignment(&self, id: FormationId, kind: FormationKind) -> bool {
        if self
            .rows
            .binary_search_by_key(&id, |row| row.id)
            .is_ok_and(|index| self.rows[index].assignable)
        {
            return true;
        }
        // The reviewed handoff path supports these echelons. A direct transfer
        // may be blocked by existing duties, so a live potential host still
        // enables the consequential review.
        use FormationKind as Kind;
        self.superior_kinds.iter().any(|parent| match kind {
            Kind::ArmyCorps => matches!(parent, Kind::Army | Kind::Force),
            Kind::Division => matches!(parent, Kind::ArmyCorps | Kind::Force),
            Kind::Brigade => matches!(parent, Kind::ArmyCorps | Kind::Division | Kind::Force),
            Kind::Regiment => matches!(
                parent,
                Kind::ArmyCorps | Kind::Division | Kind::Brigade | Kind::AdHocGroup | Kind::Force
            ),
            Kind::BattalionFormation => {
                matches!(parent, Kind::ArmyCorps | Kind::Regiment | Kind::AdHocGroup)
            }
            Kind::Army => matches!(parent, Kind::ArmyGroup | Kind::Force),
            Kind::ArmyGroup => *parent == Kind::Force,
            Kind::AdHocGroup => matches!(parent, Kind::ArmyCorps | Kind::Force),
            _ => false,
        })
    }

    fn scroll(&mut self, step: isize, n: usize) {
        self.offset = self
            .offset
            .saturating_add_signed(step)
            .min(self.filtered.len().saturating_sub(n));
    }
    fn navigate(&mut self, delta: isize, n: usize) {
        if self.filtered.is_empty() {
            return;
        }
        let i = self
            .cursor
            .map_or(self.offset, |i| i.saturating_add_signed(delta))
            .min(self.filtered.len() - 1);
        self.cursor = Some(i);
        self.offset = self.offset.clamp((i + 1).saturating_sub(n), i);
    }
}

pub(crate) fn open(world: &mut World, parent: Option<FormationId>) {
    if !world.contains_resource::<CommandTray>() {
        return;
    }
    if let Some(mut cache) = world.get_resource_mut::<crate::command_cards::CorpsCommandCardCache>()
    {
        cache.expand_shelf();
    }
    world.resource_scope(|world, mut tray: Mut<CommandTray>| {
        if tray.view != Some(parent) {
            *tray = CommandTray {
                view: Some(parent),
                ..default()
            };
        }
        if let Some(sim) = world.get_resource::<SimulationResource>() {
            tray.refresh(
                sim,
                world
                    .get_resource::<CombatVisibilityPolicy>()
                    .copied()
                    .unwrap_or_default(),
            );
        }
    });
}
pub(crate) fn close(world: &mut World) {
    if let Some(mut tray) = world.get_resource_mut::<CommandTray>() {
        *tray = default();
    }
}

pub(crate) fn close_reports(world: &mut World) {
    if world
        .get_resource::<CommandTray>()
        .is_some_and(|tray| matches!(tray.active(), Some(Some(_))))
    {
        close(world);
    }
}

#[cfg(test)]
pub(crate) fn contains(world: &World, id: FormationId) -> bool {
    world
        .resource::<CommandTray>()
        .rows
        .iter()
        .any(|r| r.id == id)
}

pub(crate) fn toggle(world: &mut World, parent: Option<FormationId>) {
    if world
        .get_resource::<CommandTray>()
        .is_some_and(|t| t.view == Some(parent))
    {
        *world.resource_mut::<CommandTray>() = default();
    } else {
        open(world, parent);
    }
}
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Title,
    Previous,
    Next,
    Close,
    Search,
    All,
    Clear,
    Manage,
    Echelon,
    Eligibility,
    CreateCorps,
    FormArmy,
    Assign,
    Locate,
    Row(usize),
}
/// Presentation-only selection checks. Authority, protected duties and
/// placements remain part of the explicit command review after a valid click.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
struct ActionAvailability {
    corps: Option<&'static str>,
    army: Option<&'static str>,
    army_group: bool,
    assign: Option<&'static str>,
    locate: Option<&'static str>,
}

impl ActionAvailability {
    fn read(
        sim: &SimulationResource,
        policy: CombatVisibilityPolicy,
        formations: Option<&FormationSelection>,
        units: &MapSelection,
        tray: &CommandTray,
    ) -> Self {
        let state = sim.state();
        let owner = sim.strategic_country();
        let formation = |id| {
            state.oob().formation(id).filter(|r| {
                r.is_active()
                    && policy.permits(r.faction())
                    && owner.is_some()
                    && state.command_formation_country(id) == owner
            })
        };
        let live = |id| {
            state.unit(id).filter(|u| {
                u.is_on_map()
                    && policy.permits(u.faction())
                    && owner.is_some()
                    && state.unit_country(id) == owner
            })
        };
        let mut selected = formations
            .into_iter()
            .flat_map(FormationSelection::iter)
            .collect::<Vec<_>>();
        let valid_formations = selected.iter().all(|&id| formation(id).is_some());
        let assignable = if units.units().is_empty() {
            !selected.is_empty()
                && valid_formations
                && selected.iter().all(|&id| {
                    formation(id).is_some_and(|r| {
                        r.capabilities().is_independently_commandable()
                            && r.kind() != FormationKind::Force
                    })
                })
        } else {
            selected.is_empty()
                && units
                    .single_selected_unit()
                    .and_then(live)
                    .is_some_and(|u| state.oob().battalion_formation_for_unit(u.id()).is_some())
        };
        let can_propose = |id| {
            formation(id).is_some_and(|record| {
                state
                    .oob()
                    .effective_parent(id, state.clock().elapsed())
                    .is_some()
                    || tray.plausible_root_assignment(id, record.kind())
            })
        };
        let possible_destination = if !assignable {
            false
        } else if units.units().is_empty() {
            selected.iter().copied().all(can_propose)
                // The Army chooser can create a missing Corps for a legal
                // batch of lower commands even when the Army currently has none.
                || (selected.len() >= 2
                    && tray.superior_kinds.contains(&FormationKind::Army)
                    && selected.iter().all(|&id| formation(id).is_some_and(
                        crate::operational_ui::formation_is_corps_subordinate_candidate
                    )))
        } else {
            units
                .single_selected_unit()
                .and_then(|unit| state.oob().battalion_formation_for_unit(unit))
                .is_some_and(|leaf| can_propose(leaf.id()))
        };
        let locateable = units.single_selected_unit().and_then(live).is_some()
            || formations
                .and_then(FormationSelection::selected)
                .and_then(formation)
                .is_some_and(|r| {
                    r.hq_unit().or(r.unit()).and_then(live).is_some()
                        || match tray.rows.binary_search_by_key(&r.id(), |row| row.id) {
                            Ok(index) => tray.rows[index].count > 0,
                            Err(_) => state
                                .effective_operational_manoeuvre_battalion_ids(r.id())
                                .into_iter()
                                .any(|id| live(id).is_some()),
                        }
                });

        let valid_hqs = units.units().iter().all(|id| {
            let Some(r) = live(id)
                .filter(|u| u.role() == UnitRole::Headquarters)
                .and_then(|u| state.oob().hq_formation_for_unit(u.id()))
            else {
                return false;
            };
            selected.push(r.id());
            true
        });
        selected.sort_unstable();
        selected.dedup();
        // Canonical formation selection already removes overlapping ancestors.
        // Mixed explicit/HQ selection can introduce them, so count the same way
        // as the reviewed command.
        if !units.units().is_empty() {
            selected = state
                .oob()
                .canonicalise_operational_selection(&selected, state.clock().elapsed());
        }
        let lower = |id| {
            formation(id)
                .is_some_and(crate::operational_ui::formation_is_corps_subordinate_candidate)
        };
        let army_candidate = |id| {
            formation(id).is_some_and(|r| {
                crate::operational_ui::formation_is_corps_subordinate_candidate(r)
                    || (r.kind() == FormationKind::ArmyCorps
                        && r.capabilities().is_independently_commandable())
            }) && match tray.rows.binary_search_by_key(&id, |row| row.id) {
                Ok(index) => tray.rows[index].count > 0,
                Err(_) => !state
                    .effective_operational_manoeuvre_battalion_ids(id)
                    .is_empty(),
            }
        };
        let shape = valid_formations && valid_hqs;
        let corps = if !shape || !selected.iter().copied().all(lower) {
            Some("Select lower command formations")
        } else if selected.len() < 2 {
            Some("Select at least two lower commands")
        } else {
            None
        };
        let army_group = shape
            && !selected.is_empty()
            && selected.iter().all(|&id| {
                formation(id).is_some_and(|record| record.kind() == FormationKind::Army)
            });
        let army = if army_group {
            None
        } else if !shape || selected.is_empty() || !selected.iter().copied().all(army_candidate) {
            Some("Select Corps or lower commands")
        } else {
            None
        };
        Self {
            corps,
            army,
            army_group,
            assign: if !assignable {
                Some("Select commands or one Battalion")
            } else if !possible_destination {
                Some("No available superior for this selection")
            } else {
                None
            },
            locate: (!locateable).then_some("Select a command or one unit to locate"),
        }
    }

    fn reason(self, part: Part) -> Option<&'static str> {
        match part {
            Part::CreateCorps => self.corps,
            Part::FormArmy => self.army,
            Part::Assign => self.assign,
            Part::Locate => self.locate,
            _ => None,
        }
    }
}

const CONTROLS: [Part; 14] = [
    Part::Title,
    Part::Previous,
    Part::Next,
    Part::Close,
    Part::Search,
    Part::All,
    Part::Clear,
    Part::Manage,
    Part::Echelon,
    Part::Eligibility,
    Part::CreateCorps,
    Part::FormArmy,
    Part::Assign,
    Part::Locate,
];

#[derive(Clone, Copy)]
struct Layout {
    area: Rect,
    n: usize,
    step: f32,
    independent: bool,
}
impl Layout {
    fn new(area: Rect, independent: bool) -> Self {
        let body = (area.height() - if independent { 90. } else { 62. }).max(12.);
        // Keep both direct reports visible in the shortest 1280 x 720
        // layout at 2x scale, with 31 logical pixels per hit area.
        let n = ((body / 33.) as usize).clamp(1, POOL);
        Self {
            area,
            n,
            step: (body / n as f32).min(38.),
            independent,
        }
    }
    fn bounds(self, p: Part) -> Option<Rect> {
        let w = self.area.width() - 5.;
        let (x, y, x2, y2) = match p {
            Part::Title => (5., 4., w - 129., 30.),
            Part::Previous => (w - 126., 4., w - 96., 30.),
            Part::Next => (w - 93., 4., w - 63., 30.),
            Part::Close => (w - 60., 4., w, 30.),
            Part::Search if self.independent => (5., 32., w - 220., 57.),
            Part::Echelon if self.independent => (w - 217., 32., w - 113., 57.),
            Part::Eligibility if self.independent => (w - 110., 32., w, 57.),
            Part::Search => (5., 32., w - 190., 57.),
            Part::All if !self.independent => (w - 187., 32., w - 141., 57.),
            Part::Clear if !self.independent => (w - 138., 32., w - 86., 57.),
            Part::Manage if !self.independent => (w - 83., 32., w, 57.),
            Part::CreateCorps
            | Part::FormArmy
            | Part::Assign
            | Part::Locate
            | Part::All
            | Part::Clear
            | Part::Manage
                if self.independent =>
            {
                let index = match p {
                    Part::CreateCorps => 0,
                    Part::FormArmy => 1,
                    Part::Assign => 2,
                    Part::Locate => 3,
                    Part::All => 4,
                    Part::Clear => 5,
                    _ => 6,
                };
                let spans = [1.35, 1.35, 1., 1., 0.65, 0.75, 1.];
                let slot = (w - 5.) / spans.iter().sum::<f32>();
                let x = 5. + spans[..index].iter().sum::<f32>() * slot;
                (x, 59., x + spans[index] * slot - 2., 84.)
            }
            Part::Row(i) if i < self.n => {
                let y = if self.independent { 88. } else { 60. } + i as f32 * self.step;
                (5., y, w, y + self.step - 2.)
            }
            _ => return None,
        };
        Some(Rect::new(x, y, x2, y2))
    }
    fn at(self, point: Vec2) -> Option<Part> {
        CONTROLS
            .into_iter()
            .chain((0..self.n).map(Part::Row))
            .find(|p| {
                self.bounds(*p)
                    .is_some_and(|r| r.contains(point - self.area.min))
            })
    }
    #[cfg(any(debug_assertions, test))]
    fn centre(self, p: Part) -> Option<Vec2> {
        Some(self.area.min + self.bounds(p)?.center())
    }
}
fn layout(world: &World) -> Option<Layout> {
    Some(Layout::new(
        world
            .get_resource::<HudLayout>()?
            .rect(HudPanel::CommandTray)?,
        world.get_resource::<CommandTray>()?.active()?.is_none(),
    ))
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_open(world: &World) -> Option<Option<FormationId>> {
    world.get_resource::<CommandTray>()?.active()
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_row(world: &World, id: FormationId) -> Option<Vec2> {
    let tray = world.get_resource::<CommandTray>()?;
    let l = layout(world)?;
    let i = (0..l.n).find(|i| tray.row(tray.offset + i).is_some_and(|row| row.id == id))?;
    l.centre(Part::Row(i))
}
#[cfg(debug_assertions)]
pub(crate) fn probe_row_text(world: &mut World, id: FormationId) -> Option<String> {
    let tray = world.get_resource::<CommandTray>()?;
    let l = layout(world)?;
    let i = (0..l.n).find(|i| tray.row(tray.offset + i).is_some_and(|row| row.id == id))?;
    world
        .query::<(&Part, &Text)>()
        .iter(world)
        .find_map(|(part, text)| (*part == Part::Row(i)).then(|| text.0.clone()))
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_next(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Next)
}
pub(crate) fn hit(world: &World, point: Vec2) -> Option<Option<FormationId>> {
    let tray = world.get_resource::<CommandTray>()?;
    match layout(world)?.at(point)? {
        Part::Title => tray.view,
        Part::Row(i) => Some(Some(tray.row(tray.offset + i)?.id)),
        _ => None,
    }
}
pub(crate) fn cancel_click(world: &mut World) {
    if let Some(mut tray) = world.get_resource_mut::<CommandTray>() {
        tray.press = None;
        tray.last_click = None;
    }
}
pub(crate) fn pressed_row(world: &World) -> Option<FormationId> {
    let tray = world.get_resource::<CommandTray>()?;
    let (Part::Row(index), _, _) = tray.press? else {
        return None;
    };
    Some(tray.row(tray.offset + index)?.id)
}
pub(crate) fn drag_scroll(world: &mut World, point: Vec2) {
    if let Some(l) = layout(world)
        && l.area.contains(point)
        && let Some(mut tray) = world.get_resource_mut::<CommandTray>()
    {
        if point.y < l.area.min.y + if l.independent { 105. } else { 77. } {
            tray.scroll(-1, l.n);
        } else if point.y > l.area.max.y - 18. {
            tray.scroll(1, l.n);
        }
    }
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_manage(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Manage)
}
#[cfg(debug_assertions)]
pub(crate) fn probe_badge(world: &mut World) -> Option<Vec2> {
    crate::hud::probe_independent_badge(world)
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_close(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Close)
}
#[cfg(debug_assertions)]
pub(crate) fn probe_create(world: &World, action: HierarchyAction) -> Option<Vec2> {
    layout(world)?.centre(match action {
        HierarchyAction::CreateCorps => Part::CreateCorps,
        HierarchyAction::FormArmy | HierarchyAction::FormArmyGroup => Part::FormArmy,
    })
}
#[cfg(debug_assertions)]
pub(crate) fn probe_assign(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Assign)
}
#[cfg(debug_assertions)]
pub(crate) fn probe_locate(world: &World) -> Option<Vec2> {
    layout(world)?.centre(Part::Locate)
}

#[derive(bevy::ecs::system::SystemParam)]
struct Select<'w> {
    sim: Res<'w, SimulationResource>,
    policy: Res<'w, CombatVisibilityPolicy>,
    selection: SelectionContext<'w>,
    units: ResMut<'w, MapSelection>,
    inspector: ResMut<'w, InspectorState>,
    camera: ResMut<'w, crate::camera::CameraFocusRequest>,
}
impl Select<'_> {
    fn row(&mut self, t: &mut CommandTray, index: usize, mods: SelectionModifiers, seconds: f64) {
        let Some(row) = t.row(index) else {
            return;
        };
        let (id, unit) = (row.id, row.unit);
        let double = t.double_release(id, mods, seconds);
        let anchor = t
            .anchor
            .and_then(|a| t.filtered.iter().position(|i| t.rows[*i].id == a));
        if mods.shift
            && let Some(a) = anchor
        {
            let list = t.filtered[a.min(index)..=a.max(index)]
                .iter()
                .map(|i| &t.rows[*i]);
            if let Some(primary) = unit {
                self.selection.select_physical_range(
                    primary,
                    list.filter_map(|r| r.unit),
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    mods.control,
                );
            } else {
                self.selection.select_command_range(
                    id,
                    list.filter(|r| r.unit.is_none()).map(|r| r.id),
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    mods.control,
                );
            }
        } else {
            if let Some(u) = unit {
                self.selection.select_physical_unit(
                    u,
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    if mods.control {
                        UnitSelectionAction::Toggle
                    } else {
                        UnitSelectionAction::Replace
                    },
                );
            } else {
                self.selection.select_explicit_formation(
                    id,
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    mods.control,
                );
            }
            t.anchor = Some(id);
        }
        t.cursor = Some(index);
        if double {
            self.locate_target(Some(id), unit);
        }
    }
    fn all(&mut self, t: &CommandTray) {
        let mut ids = t
            .filtered
            .iter()
            .map(|i| &t.rows[*i])
            .filter(|r| r.eligible)
            .map(|r| r.id)
            .peekable();
        if let Some(id) = ids.peek().copied() {
            self.selection.select_command_range(
                id,
                ids,
                &self.sim,
                *self.policy,
                &mut self.units,
                &mut self.inspector,
                false,
            );
        } else {
            let mut units = t.filtered.iter().filter_map(|i| t.rows[*i].unit).peekable();
            if let Some(primary) = units.peek().copied() {
                self.selection.select_physical_range(
                    primary,
                    units,
                    &self.sim,
                    *self.policy,
                    &mut self.units,
                    &mut self.inspector,
                    false,
                );
            }
        }
    }
    fn action_enabled(&self, tray: &CommandTray, part: Part) -> bool {
        !matches!(
            part,
            Part::CreateCorps | Part::FormArmy | Part::Assign | Part::Locate
        ) || ActionAvailability::read(
            &self.sim,
            *self.policy,
            self.selection.formations.as_deref(),
            &self.units,
            tray,
        )
        .reason(part)
        .is_none()
    }
    fn locate(&mut self) {
        let id = self
            .selection
            .formations
            .as_deref()
            .and_then(FormationSelection::selected);
        self.locate_target(id, self.units.single_selected_unit());
    }
    fn locate_target(&mut self, id: Option<FormationId>, physical: Option<UnitId>) {
        let state = self.sim.state();
        let live = |id| self.sim.unit(id).filter(|unit| unit.is_on_map());
        let unit = physical.and_then(live).or_else(|| {
            let record = state.oob().formation(id?)?;
            record
                .hq_unit()
                .or(record.unit())
                .and_then(live)
                .or_else(|| {
                    state
                        .effective_operational_manoeuvre_battalion_ids(record.id())
                        .into_iter()
                        .find_map(live)
                })
        });
        if let Some(unit) = unit {
            self.camera.0 = crate::units::unit_world_position(unit, state);
        }
    }
    fn clear(&mut self) {
        self.units.clear_units();
        self.units.set_selected(None);
        if let Some(formations) = self.selection.formations.as_deref_mut() {
            formations.clear();
        }
        self.selection.activate_hq_selection(false);
        self.inspector.focus_unit();
    }
}

#[allow(clippy::too_many_arguments)]
fn input(
    mut commands: Commands,
    mut t: ResMut<CommandTray>,
    hud: Res<HudLayout>,
    mut select: Select,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut text: MessageReader<KeyboardInput>,
    mut capture: ResMut<UiInputCapture>,
    time: Res<Time>,
    save: Option<Res<crate::save_load::SaveLoad>>,
    group: Option<Res<crate::battle_groups::BattleGroupUi>>,
) {
    t.help = None;
    if t.view.is_none() {
        text.clear();
        return;
    }
    let Some(area) = hud.rect(HudPanel::CommandTray) else {
        text.clear();
        *t = default();
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    let ui = UiScaleContext::from_window(window, scale.0);
    let cursor = ui.cursor_to_ui(window.cursor_position());
    if !window.focused
        || save.is_some_and(|s| s.blocks_gameplay())
        || group.is_some_and(|g| g.blocks_simulation())
        || crate::hierarchy_input::gesture::over_menu(Some(&hud), cursor)
        || select
            .selection
            .combat
            .as_deref()
            .is_some_and(|b| b.contains_pointer(window.cursor_position(), ui))
    {
        t.press = None;
        t.focus = false;
        t.typing = false;
        t.last_click = None;
        t.hover = None;
        text.clear();
        return;
    }
    t.refresh(&select.sim, *select.policy);
    if t.view.is_none() {
        return;
    }
    let l = Layout::new(area, t.view == Some(None));
    if t.last_pointer != cursor
        || mouse.get_just_pressed().next().is_some()
        || scroll.delta != Vec2::ZERO
    {
        t.keyboard_help = false;
        t.last_pointer = cursor;
    } else if t.focus && keys.get_just_pressed().next().is_some() {
        t.keyboard_help = true;
    }
    let hover = cursor.and_then(|point| l.at(point));
    t.hover = hover;
    t.scroll(0, l.n);
    let mods = SelectionModifiers::from_keys(Some(&keys));
    if cursor.is_some_and(|p| area.contains(p)) && scroll.delta.y != 0. {
        t.scroll(if scroll.delta.y < 0. { 1 } else { -1 }, l.n);
        t.press = None;
        t.last_click = None;
        capture.capture_pointer();
    }
    if mouse.just_pressed(MouseButton::Left) {
        t.press = hover
            .filter(|&p| select.action_enabled(&t, p))
            .zip(cursor)
            .map(|(p, x)| (p, x, mods));
        if !matches!(hover, Some(Part::Row(_))) {
            t.last_click = None;
        }
        t.focus = hover.is_some();
        t.typing = hover == Some(Part::Search);
    }
    if mouse.just_pressed(MouseButton::Right) {
        t.focus = false;
        t.typing = false;
        t.press = None;
        t.last_click = None;
    }
    if let Some((p, origin, m)) = t.press {
        if cursor.is_none_or(|x| x.distance_squared(origin) > 36.) {
            t.press = None;
            t.last_click = None;
        } else if mouse.just_released(MouseButton::Left) {
            t.press = None;
            if hover == Some(p) && select.action_enabled(&t, p) {
                match p {
                    Part::Row(i) => {
                        let index = t.offset + i;
                        select.row(&mut t, index, m, time.elapsed_secs_f64());
                    }
                    Part::All => select.all(&t),
                    Part::Clear => select.clear(),
                    Part::Next => {
                        if t.offset + l.n >= t.filtered.len() {
                            t.offset = 0;
                        } else {
                            t.scroll(l.n as isize, l.n);
                        }
                    }
                    Part::Previous => t.scroll(-(l.n as isize), l.n),
                    Part::Close => *t = default(),
                    Part::Manage => {
                        *t = default();
                        commands.queue(|world: &mut World| {
                            world
                                .resource_mut::<HudLayout>()
                                .open_details(crate::hud::HudDetails::Assignment);
                            personnel_ui::open_independent(world)
                        });
                    }
                    Part::Echelon => {
                        let mut kinds = t.rows.iter().map(|row| row.kind).collect::<Vec<_>>();
                        kinds.sort_unstable();
                        kinds.dedup();
                        t.echelon = match t.echelon {
                            None => kinds.first().copied(),
                            Some(kind) => kinds
                                .iter()
                                .position(|&k| k == kind)
                                .and_then(|i| kinds.get(i + 1))
                                .copied(),
                        };
                        t.offset = 0;
                        t.filter();
                    }
                    Part::Eligibility => {
                        t.eligibility = t.eligibility.next();
                        t.offset = 0;
                        t.filter();
                    }
                    Part::CreateCorps | Part::FormArmy => {
                        let action = if p == Part::CreateCorps {
                            HierarchyAction::CreateCorps
                        } else if ActionAvailability::read(
                            &select.sim,
                            *select.policy,
                            select.selection.formations.as_deref(),
                            &select.units,
                            &t,
                        )
                        .army_group
                        {
                            HierarchyAction::FormArmyGroup
                        } else {
                            HierarchyAction::FormArmy
                        };
                        *t = default();
                        commands.queue(move |world: &mut World| {
                            personnel_ui::open_organisation(world, Some(action))
                        });
                    }
                    Part::Assign => {
                        *t = default();
                        commands.queue(personnel_ui::open_assignment_choices);
                    }
                    Part::Locate => select.locate(),
                    Part::Search | Part::Title => {}
                }
            } else {
                t.last_click = None;
            }
        }
    }
    let typing = t.typing;
    let mut consume = typing;
    if typing {
        let mut changed = false;
        if keys.just_pressed(KeyCode::Backspace) {
            changed = t.search.pop().is_some();
        }
        for event in text.read() {
            if event.state == ButtonState::Pressed
                && let Some(value) = &event.text
            {
                for c in value.chars().filter(|c| !c.is_control()) {
                    if t.search.len() < 96 {
                        t.search.push(c);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            t.offset = 0;
            t.filter();
        }
    } else {
        text.clear();
    }
    if keys.just_pressed(KeyCode::Escape)
        && !mouse.pressed(MouseButton::Left)
        && t.view.is_some()
        && (t.focus || !capture.keyboard_focused())
    {
        if typing {
            t.typing = false;
        } else {
            *t = default();
        }
        consume = true;
    } else if t.focus {
        for (key, delta) in [
            (KeyCode::ArrowDown, 1),
            (KeyCode::ArrowUp, -1),
            (KeyCode::PageDown, l.n as isize),
            (KeyCode::PageUp, -(l.n as isize)),
        ] {
            if keys.just_pressed(key) {
                t.navigate(delta, l.n);
                t.typing = false;
                consume = true;
            }
        }
        if keys.just_pressed(KeyCode::Enter) && mods.shift && !typing {
            if let Some(row) = t.row(t.cursor.unwrap_or(t.offset)) {
                let target = row.id;
                commands.queue(move |world: &mut World| {
                    personnel_ui::propose_card_assignment(world, target);
                });
            }
            consume = true;
        } else if keys.just_pressed(KeyCode::Enter) && !mods.shift {
            let index = t.cursor.unwrap_or(t.offset);
            select.row(&mut t, index, mods, time.elapsed_secs_f64());
            t.typing = false;
            consume = true;
        }
        if keys.just_pressed(KeyCode::KeyF) && mods.control {
            t.typing = true;
            consume = true;
        }
    }
    if consume {
        capture.set_browser_keyboard(true);
        keys.clear();
    }
}

fn setup(mut commands: Commands, font: Res<BrowserFont>, theme: Res<OperationalUiTheme>) {
    commands
        .spawn((
            Name::new("Command roster"),
            HudPanel::CommandTray,
            UiPointerSurface,
            Node {
                display: Display::None,
                overflow: Overflow::clip(),
                ..default()
            },
            GlobalZIndex(27),
            Visibility::Hidden,
            BackgroundColor(theme.panel_background),
        ))
        .with_children(|p| {
            for part in CONTROLS.into_iter().chain((0..POOL).map(Part::Row)) {
                p.spawn((
                    part,
                    Text::new(""),
                    TextFont {
                        font: font.0.clone().into(),
                        font_size: if matches!(part, Part::Title) {
                            15.0.into()
                        } else {
                            13.0.into()
                        },
                        ..default()
                    },
                    TextLayout::no_wrap(),
                    TextColor(theme.text),
                    Node {
                        position_type: PositionType::Absolute,
                        overflow: Overflow::clip(),
                        padding: UiRect::axes(px(6.), px(4.)),
                        border: UiRect::left(px(3.)),
                        ..default()
                    },
                    BackgroundColor(theme.surface),
                    BorderColor::all(theme.surface),
                ));
            }
        });
}

fn fit(s: &str, len: usize) -> String {
    if s.chars().count() <= len {
        return s.to_owned();
    }
    let left = len.saturating_sub(6);
    format!(
        "{}…{}",
        s.chars().take(left).collect::<String>(),
        s.chars()
            .skip(s.chars().count().saturating_sub(5))
            .collect::<String>()
    )
}

/// A short window can lend the entire shelf to this tray. Preserve the
/// reporting line even while its parent portrait is covered.
fn reports_title(state: &GameState, view: Option<FormationId>, limit: usize) -> String {
    let Some(record) = view.and_then(|id| state.oob().formation(id)) else {
        return fit("Independent Commands", limit);
    };
    let name = record.technical_label();
    if matches!(
        record.kind(),
        FormationKind::ArmyCorps | FormationKind::Army
    ) && let Some(parent) = state
        .oob()
        .effective_parent(record.id(), state.clock().elapsed())
    {
        let parent = parent.technical_label();
        let available = limit.saturating_sub(3);
        let half = available / 2;
        let path = format!("{} > {}", fit(parent, half), fit(name, available - half));
        if path.chars().count() + 10 <= limit {
            return format!("Reports · {path}");
        }
        return path;
    }
    fit(&format!("Reports · {name}"), limit)
}

fn duty_status(state: &GameState, id: FormationId, independent: bool) -> &'static str {
    let duty = crate::command_cards::operation_status(state, id);
    if !independent || duty != "No front" {
        return duty;
    }
    let children = state.oob().effective_children(id, state.clock().elapsed());
    let mut statuses = Vec::new();
    if state
        .oob()
        .formation(id)
        .is_some_and(|r| matches!(r.kind(), FormationKind::ArmyCorps | FormationKind::Army))
    {
        for child in &children {
            statuses.push(crate::command_cards::operation_status(state, child.id()));
            // A Corps can itself be idle while one of its lower commands is
            // on a physical march. Inspect at most the two delegated levels.
            if child.kind() == FormationKind::ArmyCorps {
                statuses.extend(
                    state
                        .oob()
                        .effective_children(child.id(), state.clock().elapsed())
                        .iter()
                        .map(|r| crate::command_cards::operation_status(state, r.id())),
                );
            }
        }
    }
    if statuses.contains(&"Marching") {
        "Subordinate march"
    } else if statuses.contains(&"March blocked") {
        "Subordinate march blocked"
    } else if statuses
        .iter()
        .any(|s| matches!(*s, "In place" | "Partly in place"))
    {
        "Subordinate holding"
    } else if children
        .iter()
        .any(|child| state.reserve_formation(child.id()).is_some())
        || statuses.contains(&"Reserve")
    {
        "Reserve responsibility"
    } else if children
        .iter()
        .any(|child| state.command_has_retained_orders(child.id()))
    {
        "Subordinate front"
    } else {
        duty
    }
}

fn line(
    state: &GameState,
    row: &Row,
    width: f32,
    selected: bool,
    independent: bool,
    duty: &str,
) -> String {
    let name = fit(&row.name, ((width - 235.) / 7.4).clamp(10., 38.) as usize);
    let indicator = if selected { ">" } else { " " };
    let role = row
        .unit
        .and_then(|u| state.unit(u))
        .map(crate::military::role)
        .unwrap_or("");
    if independent {
        let name = fit(&row.name, ((width - 100.) / 7.4).clamp(10., 58.) as usize);
        let details = if row.assignable {
            if row.availability == "Can assign" {
                "Can assign".to_owned()
            } else {
                format!("Can assign | {}", row.availability)
            }
        } else if row.availability == "No superior" {
            row.availability.to_owned()
        } else {
            format!("Review | {}", row.availability)
        };
        return format!(
            "{indicator} {}{role}  {name}   {} Bn\n    {duty} | {details}",
            row.marker, row.count
        );
    }
    let activity = if duty == "No front" || duty == "Holding" {
        String::new()
    } else {
        format!("  ·  {duty}")
    };
    format!(
        "{indicator} {}{role}  {name}    {} Bn    {}{activity}",
        row.marker, row.count, row.availability
    )
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn paint(
    mut t: ResMut<CommandTray>,
    hud: Res<HudLayout>,
    sim: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    theme: Res<OperationalUiTheme>,
    formations: Res<FormationSelection>,
    units: Res<MapSelection>,
    roster: Option<Res<personnel_ui::PersonnelUi>>,
    mut sources: Local<crate::command_cards::AssignmentSources>,
    mut duties: Local<BTreeMap<(FormationId, bool), &'static str>>,
    mut parts: Query<(
        &Part,
        &mut Node,
        &mut Text,
        &mut TextColor,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    // The system keeps running while the tray is closed. Consume the change
    // here so reopening it while paused cannot reuse pre-order duties.
    if sim.is_changed() {
        duties.clear();
    }
    let Some(area) = hud.rect(HudPanel::CommandTray) else {
        return;
    };
    t.refresh(&sim, *policy);
    let Some(view) = t.view else {
        return;
    };
    let l = Layout::new(area, t.view == Some(None));
    t.scroll(0, l.n);
    let state = sim.state();
    let sources_changed = sources.refresh(&formations, &units, &sim, roster.as_deref());
    let actions = if l.independent {
        t.actions(&sim, *policy, &formations, &units)
    } else {
        ActionAvailability::default()
    };
    t.help = t.help_at(l, actions);
    let paint = TrayPaint {
        area,
        offset: t.offset,
        hover: t.hover,
        cursor: t.cursor,
        focus: t.focus,
        typing: t.typing,
        actions,
        marks: std::array::from_fn(|i| {
            i < l.n
                && t.row(t.offset + i).is_some_and(|row| {
                    formations.contains(row.id)
                        || row.unit.is_some_and(|u| units.units().contains(u))
                })
        }),
    };
    if !sources_changed
        && !sim.is_changed()
        && !theme.is_changed()
        && t.painted.as_ref() == Some(&paint)
    {
        return;
    }
    t.painted = Some(paint);
    duties.retain(|(id, independent), _| {
        *independent == l.independent
            && (0..l.n).any(|i| t.row(t.offset + i).is_some_and(|row| row.id == *id))
    });
    for (&part, mut node, mut text, mut color, mut bg, mut border) in &mut parts {
        let row = if let Part::Row(i) = part {
            t.row(t.offset + i)
        } else {
            None
        };
        let visible = !matches!(part, Part::Row(_)) || row.is_some() || part == Part::Row(0);
        let Some(r) = l.bounds(part).filter(|_| visible) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        if node.display != Display::Flex
            || node.left != px(r.min.x)
            || node.top != px(r.min.y)
            || node.width != px(r.width())
            || node.height != px(r.height())
        {
            node.display = Display::Flex;
            node.left = px(r.min.x);
            node.top = px(r.min.y);
            node.width = px(r.width());
            node.height = px(r.height());
            let content_height = if l.independent && matches!(part, Part::Row(_)) {
                30.
            } else {
                17.
            };
            node.padding.top = px(((r.height() - content_height) * 0.5).max(0.));
        }
        let selected = row.is_some_and(|row| {
            formations.contains(row.id) || row.unit.is_some_and(|u| units.units().contains(u))
        });
        let focus = matches!(part,Part::Row(i) if t.focus&&t.cursor==Some(t.offset+i))
            || part == Part::Search && t.typing;
        let disabled = actions.reason(part);
        let active = disabled.is_none() && (t.hover == Some(part) || focus);
        let availability = row.and_then(|row| sources.level(&sim, row.id));
        let label = match part {
            Part::Title => {
                let n = t.filtered.len();
                let suffix = if n > l.n {
                    format!("{}–{}/{n}", t.offset + 1, (t.offset + l.n).min(n))
                } else {
                    n.to_string()
                };
                let limit = ((r.width() - 33.) / 8.) as usize;
                if let Some(reason) = t.hover.and_then(|p| actions.reason(p)) {
                    fit(reason, limit)
                } else {
                    let title =
                        reports_title(state, view, limit.saturating_sub(suffix.chars().count()));
                    format!("{title}   {suffix}")
                }
            }
            Part::Search if t.typing => format!("{}|", t.search),
            Part::Search if t.search.is_empty() => "Search roster…".into(),
            Part::Search => t.search.clone(),
            Part::All => "All".into(),
            Part::Clear => "Clear".into(),
            Part::Manage => "Organise".into(),
            Part::Echelon => t
                .echelon
                .map_or("All echelons", FormationKind::technical_label)
                .into(),
            Part::Eligibility => t.eligibility.label().into(),
            Part::CreateCorps => if r.width() >= 74. {
                "Form Corps"
            } else {
                "Corps"
            }
            .into(),
            Part::FormArmy if actions.army_group => if r.width() >= 106. {
                "Form Army Group"
            } else {
                "Army Gp"
            }
            .into(),
            Part::FormArmy => if r.width() >= 68. {
                "Form Army"
            } else {
                "Army"
            }
            .into(),
            Part::Assign => "Assign".into(),
            Part::Locate => "Locate".into(),
            Part::Previous => "<".into(),
            Part::Next => ">".into(),
            Part::Close => "Close".into(),
            Part::Row(_) => row.map_or_else(
                || "No matching commands".into(),
                |row| {
                    let prefix = availability.map_or("", |a| a.mark());
                    format!(
                        "{prefix}{}",
                        line(
                            state,
                            row,
                            r.width() - if prefix.is_empty() { 0. } else { 14. },
                            selected,
                            l.independent,
                            duties
                                .entry((row.id, l.independent))
                                .or_insert_with(|| duty_status(state, row.id, l.independent))
                        )
                    )
                },
            ),
        };
        if text.0 != label {
            text.0 = label;
        }
        let surface = if disabled.is_some() {
            theme.button_disabled
        } else if selected {
            theme.selection_highlight
        } else if active {
            theme.button_hovered
        } else if part == Part::Title {
            theme.panel_background
        } else if row.is_some() {
            theme.surface
        } else {
            theme.button_normal
        };
        let accent = if focus || selected {
            theme.focus
        } else {
            availability.map_or_else(
                || row.map_or(surface, |row| crate::military::accent(row.id)),
                |a| a.color(&theme),
            )
        };
        let ink = if disabled.is_some() {
            theme.disabled_tint
        } else if selected || part == Part::Title {
            theme.accent
        } else {
            theme.text
        };
        if color.0 != ink {
            color.0 = ink;
        }
        if bg.0 != surface {
            bg.0 = surface;
        }
        if border.left != accent {
            *border = BorderColor::all(accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contextual_help_covers_each_tray_control_and_keyboard_target() {
        let mut tray = CommandTray::default();
        let actions = ActionAvailability {
            corps: Some("Select at least two lower commands"),
            ..default()
        };
        for independent in [true, false] {
            let layout = Layout::new(Rect::new(60., 80., 510., 440.), independent);
            for part in CONTROLS.into_iter().chain([Part::Row(0)]) {
                let Some(point) = layout.centre(part) else {
                    continue;
                };
                tray.hover = Some(part);
                let (bounds, help) = tray.help_at(layout, actions).unwrap();
                assert!(bounds.contains(point) && !help.is_empty());
                if part == Part::CreateCorps {
                    assert!(help.contains("at least two"));
                }
            }
            tray.keyboard_help = true;
            tray.focus = true;
            tray.typing = true;
            assert!(tray.help_at(layout, actions).unwrap().1.contains("Ctrl+F"));
            tray.typing = false;
            tray.cursor = Some(1);
            assert!(
                tray.help_at(layout, actions)
                    .unwrap()
                    .0
                    .contains(layout.centre(Part::Row(1)).unwrap())
            );
            tray.focus = false;
        }
    }

    #[test]
    fn roster_double_click_only_locates_after_two_unmodified_releases() {
        let mut tray = CommandTray::default();
        let id = FormationId::new(110);
        let ctrl = SelectionModifiers {
            control: true,
            ..default()
        };
        assert!(!tray.double_release(id, ctrl, 0.0));
        assert!(!tray.double_release(id, default(), 0.1));
        assert!(tray.double_release(id, default(), 0.2));
        assert!(!tray.double_release(id, default(), 1.0));
        tray.filter();
        assert!(!tray.double_release(id, default(), 1.1));
    }

    #[test]
    fn independent_actions_require_eligible_current_recipients() {
        use ech_sim::FactionId;
        let sim = SimulationResource::provisional();
        let mut tray = CommandTray {
            view: Some(None),
            ..default()
        };
        tray.refresh(&sim, default());
        let mut formations = FormationSelection::default();
        let mut units = MapSelection::default();
        let initial = sim.state().clone();
        let actions = tray.actions(&sim, default(), &formations, &units);
        for part in [
            Part::CreateCorps,
            Part::FormArmy,
            Part::Assign,
            Part::Locate,
        ] {
            assert!(actions.reason(part).is_some());
        }
        formations.select(FormationId::new(110));
        let actions = tray.actions(&sim, default(), &formations, &units);
        assert!(actions.reason(Part::CreateCorps).is_some());
        assert!(actions.reason(Part::Assign).is_some());
        for part in [Part::FormArmy, Part::Locate] {
            assert!(actions.reason(part).is_none());
        }
        formations.select(FormationId::new(112));
        assert!(
            tray.actions(&sim, default(), &formations, &units)
                .reason(Part::Assign)
                .is_none()
        );
        formations.toggle_corps_candidate(
            FormationId::new(110),
            sim.state().oob(),
            sim.clock().elapsed(),
        );
        assert!(
            tray.actions(&sim, default(), &formations, &units)
                .reason(Part::CreateCorps)
                .is_none()
        );

        // A current physical Battalion may be assigned or located, but is
        // never treated as an eligible HQ for command creation.
        formations.clear();
        let battalion = sim
            .state()
            .effective_operational_manoeuvre_battalion_ids(FormationId::new(110))[0];
        units.select_unit(battalion, FactionId::SideA, false);
        let actions = tray.actions(&sim, default(), &formations, &units);
        assert!(actions.reason(Part::FormArmy).is_some());
        assert!(actions.reason(Part::CreateCorps).is_some());
        assert!(actions.reason(Part::Assign).is_none());
        assert!(actions.reason(Part::Locate).is_none());

        // A stale or foreign command ID cannot re-enable the button.
        units.clear_units();
        formations.select(FormationId::new(210));
        let actions = tray.actions(&sim, default(), &formations, &units);
        for part in [
            Part::CreateCorps,
            Part::FormArmy,
            Part::Assign,
            Part::Locate,
        ] {
            assert!(actions.reason(part).is_some());
        }
        assert_eq!(sim.state(), &initial);
    }

    #[test]
    fn independent_assignment_disables_an_army_without_superior_but_keeps_busy_corps_review() {
        use ech_sim::{
            ArmyFormationResult, CommandResult, CorpsCreationResult, FactionId, GameCommand,
        };
        let mut sim = SimulationResource::provisional();
        let faction = FactionId::SideA;
        let CommandResult::CorpsCreation(CorpsCreationResult::Created {
            corps_id: corps, ..
        }) = sim.apply_command(&GameCommand::CreateCorps {
            issuing_faction: faction,
            subordinate_formations: [110, 130].map(FormationId::new).to_vec(),
        })
        else {
            panic!("expected Corps");
        };
        let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = sim
            .apply_command(&GameCommand::FormArmy {
                issuing_faction: faction,
                subordinate_formations: [112, 115, 140].map(FormationId::new).to_vec(),
            })
        else {
            panic!("expected Army");
        };
        assert!(matches!(
            sim.apply_command(&GameCommand::SetReserveFormation {
                issuing_faction: faction,
                owner: corps,
                formation: FormationId::new(130),
                designated: true,
            }),
            CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(_))
        ));
        let baseline = sim.state().clone();
        let mut tray = CommandTray {
            view: Some(None),
            ..default()
        };
        tray.refresh(&sim, default());
        let mut selection = FormationSelection::default();
        selection.select(army);
        let group_action = tray.actions(&sim, default(), &selection, &MapSelection::default());
        assert!(group_action.army_group);
        assert!(group_action.reason(Part::FormArmy).is_none());
        assert!(
            tray.actions(&sim, default(), &selection, &MapSelection::default())
                .reason(Part::Assign)
                .is_some()
        );
        selection.select(corps);
        assert!(
            tray.actions(&sim, default(), &selection, &MapSelection::default())
                .reason(Part::Assign)
                .is_none()
        );
        assert_eq!(sim.state(), &baseline);
    }

    #[test]
    fn idle_corps_reports_its_subordinate_physical_march() {
        use ech_sim::{CommandResult, CorpsCreationResult, FactionId, GameCommand};
        let mut map = ech_core::MicroHexMap::new();
        for q in -12..=12 {
            for r in -12..=12 {
                map.insert(ech_core::MicroHexTile::new(
                    ech_core::MicroHexCoord::new(q, r),
                    ech_core::TerrainClass::Plains,
                    ech_core::Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        let mut state = ech_sim::build_provisional_scenario(map).unwrap();
        let formation = FormationId::new(110);
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = state
            .apply_command(&GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![formation, FormationId::new(112)],
            })
        else {
            panic!("Corps creation");
        };
        assert_eq!(duty_status(&state, corps_id, true), "No front");
        let review = state
            .preview_player_march(
                ech_sim::RelocationRequest {
                    issuing_faction: FactionId::SideA,
                    formation,
                    hq_destination: ech_core::MicroHexCoord::new(-8, 0),
                    facing: ech_sim::HexDirection::East,
                },
                false,
            )
            .unwrap();
        let CommandResult::FormationRelocation(ech_sim::RelocationCommandResult::Accepted {
            plan_id,
        }) = state.apply_command(&review.command())
        else {
            panic!("march must be admitted");
        };
        let before = state.clone();
        assert_eq!(duty_status(&state, corps_id, true), "Subordinate march");
        assert_eq!(state, before);
        for _ in 0..400 {
            if state.relocation_plan(plan_id).unwrap().status
                == ech_sim::RelocationStatus::Completed
            {
                break;
            }
            state.advance_ticks(1);
        }
        assert_eq!(
            state.relocation_plan(plan_id).unwrap().status,
            ech_sim::RelocationStatus::Completed
        );
        assert_eq!(duty_status(&state, corps_id, true), "Subordinate holding");
        for participant in &state.relocation_plan(plan_id).unwrap().participants {
            if state.relocation_owner(participant.unit_id) == Some(plan_id) {
                assert_eq!(
                    state.unit(participant.unit_id).unwrap().position(),
                    participant.destination
                );
            }
        }
        let participants = state
            .relocation_plan(plan_id)
            .unwrap()
            .participants
            .iter()
            .map(|p| p.unit_id)
            .collect::<Vec<_>>();
        for &id in &participants {
            state.apply_command(&GameCommand::ClearMovementPlan { unit_id: id });
        }
        assert_eq!(duty_status(&state, corps_id, true), "No front");
    }

    #[test]
    fn independent_tray_selects_two_corps_with_reserve_duty_for_either_country() {
        use ech_sim::{CommandResult, CorpsCreationResult, FactionId, GameCommand};
        for (faction, first, second) in [
            (FactionId::SideA, [110, 112, 115], [130, 140]),
            (FactionId::SideB, [210, 212, 215], [230, 240]),
        ] {
            let mut sim = SimulationResource::provisional();
            sim.set_player_faction(faction);
            let mut create = |sources: &[u32]| {
                let result = sim.apply_command(&GameCommand::CreateCorps {
                    issuing_faction: faction,
                    subordinate_formations: sources.iter().copied().map(FormationId::new).collect(),
                });
                let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
                    result
                else {
                    panic!("expected Corps, got {result:?}");
                };
                corps_id
            };
            let first_corps = create(&first);
            let second_corps = create(&second);
            assert!(matches!(
                sim.apply_command(&GameCommand::SetReserveFormation {
                    issuing_faction: faction,
                    owner: first_corps,
                    formation: FormationId::new(first[1]),
                    designated: true,
                }),
                CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(_))
            ));
            let before = sim.state().clone();
            let mut tray = CommandTray {
                view: Some(None),
                ..default()
            };
            tray.refresh(&sim, default());
            assert_eq!(tray.row_count(), 2);
            assert_eq!(tray.rows.iter().map(|row| row.count).sum::<usize>(), 34);
            let first_index = tray
                .rows
                .iter()
                .position(|row| row.id == first_corps)
                .unwrap();
            assert!(
                duty_status(sim.state(), tray.rows[first_index].id, true)
                    == "Reserve responsibility"
            );
            tray.echelon = Some(FormationKind::ArmyCorps);
            tray.filter();
            assert_eq!(tray.row_count(), 2);
            tray.eligibility = Eligibility::Available;
            tray.filter();
            assert_eq!(tray.row_count(), 0);
            tray.eligibility = Eligibility::Blocked;
            tray.filter();
            assert_eq!(tray.row_count(), 2);

            let mut world = World::new();
            world.insert_resource(sim);
            world.init_resource::<CombatVisibilityPolicy>();
            world.init_resource::<FormationSelection>();
            world.init_resource::<MapSelection>();
            world.init_resource::<InspectorState>();
            world.init_resource::<crate::camera::CameraFocusRequest>();
            let mut params = bevy::ecs::system::SystemState::<Select>::new(&mut world);
            {
                let mut select = params.get_mut(&mut world).unwrap();
                select.row(&mut tray, 0, default(), 0.);
                select.row(
                    &mut tray,
                    1,
                    SelectionModifiers {
                        control: true,
                        shift: false,
                    },
                    0.1,
                );
                select.locate();
            }
            params.apply(&mut world);
            let selection = world.resource::<FormationSelection>();
            let actions = ActionAvailability::read(
                world.resource(),
                default(),
                Some(selection),
                world.resource(),
                &tray,
            );
            assert!(actions.reason(Part::CreateCorps).is_some());
            assert!(actions.reason(Part::FormArmy).is_none());
            assert_eq!(
                selection.iter().collect::<std::collections::BTreeSet<_>>(),
                [first_corps, second_corps].into_iter().collect()
            );
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert!(
                world
                    .resource::<crate::camera::CameraFocusRequest>()
                    .0
                    .is_some()
            );
            let sim = world.resource::<SimulationResource>();
            let command = crate::hierarchy_input::resolve(
                HierarchyAction::FormArmy,
                sim,
                world.resource(),
                selection,
            )
            .unwrap();
            let review = sim
                .state()
                .preview_command_creation(sim.strategic_country(), &command)
                .unwrap();
            assert_eq!(review.nodes.iter().filter(|node| node.created).count(), 1);
            assert_eq!(review.nodes.iter().filter(|node| !node.created).count(), 2);
            assert_eq!(sim.state(), &before);
        }
    }

    #[test]
    fn independent_controls_and_rows_share_the_exact_displayed_rectangles() {
        for width in [394., 556.] {
            for height in [123., 256., 472.] {
                let layout = Layout::new(Rect::new(5., 5., 5. + width, 5. + height), true);
                for part in CONTROLS.into_iter().chain((0..layout.n).map(Part::Row)) {
                    let point = layout.centre(part).unwrap();
                    assert!(layout.area.contains(point));
                    assert_eq!(layout.at(point), Some(part));
                }
            }
        }
    }

    #[test]
    fn roster_pages_clamp_and_every_click_round_trips_in_bounded_space() {
        for height in [82., 104., 164., 256., 446.] {
            let layout = Layout::new(Rect::new(42., 188., 598., 188. + height), false);
            let mut tray = CommandTray {
                filtered: (0..20_000).collect(),
                ..default()
            };
            assert!(layout.n <= POOL);
            tray.scroll(30_000, layout.n);
            assert_eq!(tray.offset + layout.n, 20_000);
            tray.navigate(1, layout.n);
            tray.navigate(-20_000, layout.n);
            assert_eq!(tray.cursor, Some(0));
            assert_eq!(tray.offset, 0);
            for part in CONTROLS.into_iter().chain((0..layout.n).map(Part::Row)) {
                let Some(centre) = layout.centre(part) else {
                    continue;
                };
                assert!(layout.area.contains(centre));
                assert_eq!(layout.at(centre), Some(part));
            }
            assert!(layout.centre(Part::Row(layout.n)).is_none());
        }
    }
}
