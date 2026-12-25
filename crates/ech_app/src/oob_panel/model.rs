//! Read-only command browser model. Membership follows effective command edges;
//! each summary uses unique UnitIds, never averages of child averages.
use std::collections::{BTreeMap, BTreeSet};

use ech_sim::{
    FactionId, FormationId, FormationKind, GameState, UnitDuty, UnitDutyExecution, UnitDutyRole,
    UnitId, UnitRole,
};

use crate::readiness::{ReadinessSummary, derive_readiness};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Key {
    Formation(FormationId),
    Unit(UnitId),
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub key: Key,
    pub parent: Option<Key>,
    pub organic: Option<Key>,
    pub loan: bool,
    pub kind: Option<FormationKind>,
    pub role: Option<&'static str>,
    search: String,
    infantry: bool,
    hq: bool,
    pub depth: usize,
    pub name: String,
    pub unit_name: Option<String>,
    pub symbol: &'static str,
    pub faction: FactionId,
    pub unit: Option<UnitId>,
    pub host: Option<UnitId>,
    pub children: Vec<Key>,
    pub members: BTreeSet<UnitId>,
}

#[derive(Default)]
pub(super) struct Catalog {
    pub entries: BTreeMap<Key, Entry>,
    pub roots: Vec<Key>,
    formations: Vec<Key>,
    pub unit_keys: BTreeMap<UnitId, Key>,
}

impl Catalog {
    pub fn build(state: &GameState, visibility: crate::combat::CombatVisibilityPolicy) -> Self {
        let oob = state.oob();
        let tick = state.clock().elapsed();
        let mut result = Self::default();
        let loans = state
            .battle_groups()
            .flat_map(|group| group.loans.iter().map(|loan| loan.formation))
            .collect::<BTreeSet<_>>();
        for formation in oob
            .formations()
            .filter(|formation| formation.is_active() && visibility.permits(formation.faction()))
        {
            let key = Key::Formation(formation.id());
            let parent = oob
                .effective_parent(formation.id(), tick)
                .map(|p| Key::Formation(p.id()));
            let host = oob
                .command_node_formation(formation.id())
                .and_then(|f| f.hq_unit());
            result.entries.insert(
                key,
                Entry {
                    key,
                    parent,
                    organic: formation.administrative_parent().map(Key::Formation),
                    loan: loans.contains(&formation.id()),
                    kind: Some(formation.kind()),
                    role: formation
                        .unit()
                        .and_then(|id| state.unit(id))
                        .map(crate::military::role),
                    search: String::new(),
                    infantry: false,
                    hq: false,
                    depth: 0,
                    name: state.battle_group_for_host(formation.id()).map_or_else(
                        || formation.technical_label().to_owned(),
                        |group| format!("{} [BG: {}]", formation.technical_label(), group.name),
                    ),
                    unit_name: formation
                        .unit()
                        .and_then(|id| state.unit(id))
                        .map(|u| u.technical_label())
                        .filter(|label| !label.is_empty())
                        .map(str::to_owned),
                    symbol: crate::military::symbol(formation.kind()),
                    faction: formation.faction(),
                    unit: formation.unit(),
                    host,
                    children: Vec::new(),
                    members: BTreeSet::new(),
                },
            );
            if let Some(unit) = formation.unit() {
                result.unit_keys.insert(unit, key);
            }
        }
        // Physical HQs occur exactly once under their actual owner. A command
        // host is only an action target, never a duplicated subordinate.
        for unit in state.units().filter(|unit| {
            visibility.permits(unit.faction())
                && unit.disposition() != ech_sim::UnitDisposition::Disbanded
        }) {
            if result.unit_keys.contains_key(&unit.id()) {
                continue;
            }
            let key = Key::Unit(unit.id());
            let parent = oob
                .hq_formation_for_unit(unit.id())
                .map(|f| Key::Formation(f.id()));
            result.entries.insert(
                key,
                Entry {
                    key,
                    parent,
                    organic: parent,
                    loan: false,
                    kind: None,
                    role: Some(crate::military::role(unit)),
                    search: String::new(),
                    infantry: false,
                    hq: false,
                    depth: 0,
                    name: unit.technical_label().to_owned(),
                    unit_name: None,
                    symbol: if unit.role() == UnitRole::Headquarters {
                        "HQ"
                    } else {
                        "II"
                    },
                    faction: unit.faction(),
                    unit: Some(unit.id()),
                    host: None,
                    children: Vec::new(),
                    members: BTreeSet::new(),
                },
            );
            result.unit_keys.insert(unit.id(), key);
        }
        let mut ordered = result.entries.keys().copied().collect::<Vec<_>>();
        ordered.sort_by_key(|key| match key {
            Key::Formation(id) => oob
                .formation(*id)
                .map(|f| (f.faction(), 1, f.display_slot(), *key)),
            Key::Unit(id) => state.unit(*id).map(|u| (u.faction(), 0, 0, *key)),
        });
        // Stable echelon order keeps the higher commands discoverable even
        // when one subordinate contains thousands of physical leaves.
        result.formations = ordered
            .iter()
            .filter(|key| matches!(key, Key::Formation(_)))
            .copied()
            .collect();
        result
            .formations
            .sort_by_key(|key| result.entries.get(key).and_then(|entry| entry.kind));
        for key in ordered {
            let parent = result.entries.get(&key).and_then(|e| e.parent);
            if let Some(entry) = parent.and_then(|p| result.entries.get_mut(&p)) {
                entry.children.push(key);
            } else {
                result.roots.push(key);
            }
        }
        for key in result.entries.keys().copied().collect::<Vec<_>>() {
            let depth = result.ancestors(key).len();
            if let Some(entry) = result.entries.get_mut(&key) {
                entry.depth = depth;
                entry.search = format!(
                    "{} {} {} {}",
                    entry.name,
                    entry.unit_name.as_deref().unwrap_or(""),
                    entry.identity(),
                    entry
                        .unit
                        .and_then(|id| state.unit(id))
                        .and_then(|unit| unit.battalion_definition())
                        .map_or("", |profile| profile.label)
                )
                .to_lowercase();
            }
        }
        for (unit, key) in result.unit_keys.clone() {
            for ancestor in std::iter::once(key).chain(result.ancestors(key)) {
                if let Some(entry) = result.entries.get_mut(&ancestor) {
                    entry.members.insert(unit);
                    if let Some(u) = state.unit(unit) {
                        entry.infantry |= matches!(
                            u.battalion_type(),
                            Some(
                                ech_sim::BattalionType::Infantry
                                    | ech_sim::BattalionType::MotorisedInfantry
                            )
                        );
                        entry.hq |= u.role() == UnitRole::Headquarters;
                    }
                }
            }
        }
        result
    }

    pub fn ancestors(&self, key: Key) -> Vec<Key> {
        let mut result = Vec::new();
        let mut cursor = self.entries.get(&key).and_then(|e| e.parent);
        while let Some(parent) = cursor {
            if result.contains(&parent) {
                break;
            }
            result.push(parent);
            cursor = self.entries.get(&parent).and_then(|e| e.parent);
        }
        result
    }
}

impl Entry {
    /// Short counter codes need context. Descriptive physical names already
    /// carry it and match what the inspector displays for that UnitId.
    pub fn row_name(&self) -> String {
        let Some(unit) = self.unit_name.as_deref() else {
            return display_name(&self.name);
        };
        if unit != self.name && !unit.contains(char::is_whitespace) && unit.chars().count() <= 9 {
            format!("{unit} · {}", display_name(&self.name))
        } else {
            unit.to_owned()
        }
    }

    pub fn identity(&self) -> String {
        match (self.key, self.unit) {
            (Key::Formation(id), Some(unit)) => format!("#F{id} #U{unit}"),
            (Key::Formation(id), None) => format!("#F{id}"),
            (Key::Unit(unit), _) => format!("#U{unit}"),
        }
    }

    pub fn relationship(&self) -> &'static str {
        if self.loan {
            "Loan"
        } else if self.parent.is_none() {
            if self.organic.is_some() {
                "Detached"
            } else {
                "Independent"
            }
        } else if self.parent != self.organic {
            "Attached"
        } else if self.symbol == "HQ" {
            "HQ of"
        } else {
            "Reports to"
        }
    }
}

#[derive(Clone, Default, Debug)]
pub(super) struct Summary {
    pub readiness: ReadinessSummary,
    pub battalions: usize,
    pub manual: usize,
    pub reserve_uncommitted: usize,
    pub reserve_committed: usize,
    pub reserve_direct: usize,
    pub reserve_descendant: usize,
    pub reserve_other_owner: usize,
    pub holding: usize,
    pub warning: bool,
    pub supply: bool,
    pub personnel: bool,
    pub pending: bool,
    pub front: bool,
    pub duty: Option<UnitDuty>,
}

impl Summary {
    pub fn attention(&self) -> bool {
        self.warning
            || self.supply
            || self.personnel
            || self
                .duty
                .as_ref()
                .is_some_and(|duty| duty.execution == UnitDutyExecution::Blocked)
            || self.readiness.blocked_count > 0
            || self.readiness.routed_count > 0
            || self.readiness.defeated_count > 0
    }

    pub fn badge(&self) -> String {
        if let Some(duty) = &self.duty {
            return match duty.execution {
                UnitDutyExecution::AtAssignedPosition => "At position",
                UnitDutyExecution::AwaitingOrders => "No target",
                UnitDutyExecution::AwaitingDeployment => "Awaiting deploy",
                UnitDutyExecution::Recovering => "Recovering",
                UnitDutyExecution::Holding => "Intentional hold",
                execution => execution.label(),
            }
            .into();
        }
        let r = self.readiness;
        if self.pending {
            "Handoff".into()
        } else if self.warning {
            "Critical gap".into()
        } else if r.blocked_count > 0 {
            format!("Blocked {}", r.blocked_count)
        } else if r.routed_count > 0 {
            format!("Routed {}", r.routed_count)
        } else if r.defeated_count > 0 {
            format!("Defeated {}", r.defeated_count)
        } else if r.engaged_count > 0 {
            format!("Combat {}", r.engaged_count)
        } else if r.moving_count > 0 {
            format!("Moving {}", r.moving_count)
        } else if self.manual > 0 {
            format!("Manual {}", self.manual)
        } else if self.reserve_count() > 0 {
            format!("Reserve {}", self.reserve_count())
        } else {
            "Holding".into()
        }
    }

    pub fn reserve_count(&self) -> usize {
        self.reserve_uncommitted + self.reserve_committed
    }

    pub fn condition(&self) -> String {
        if self.readiness.maximum_personnel == 0 {
            "STR N/A   ORG N/A".into()
        } else {
            format!(
                "STR {}%   ORG {}%",
                self.readiness.personnel_strength_bps / 100,
                self.readiness.organisation_bps / 100
            )
        }
    }
}

#[cfg(test)]
pub(super) fn summaries(state: &GameState, catalog: &Catalog) -> BTreeMap<Key, Summary> {
    summarize(state, catalog, catalog.entries.keys().copied())
}

/// Resolve only displayed or filtered rows and their unique physical roster.
/// A Battalion shown under several ancestors still has just one duty lookup.
pub(super) fn summarize(
    state: &GameState,
    catalog: &Catalog,
    keys: impl IntoIterator<Item = Key>,
) -> BTreeMap<Key, Summary> {
    let mut duties = BTreeMap::new();
    keys.into_iter()
        .filter_map(|key| {
            let entry = catalog.entries.get(&key)?;
            for id in &entry.members {
                duties.entry(*id).or_insert_with(|| state.unit_duty(*id));
            }
            let combat_ids = entry
                .members
                .iter()
                .copied()
                .filter(|id| {
                    state
                        .unit(*id)
                        .is_some_and(|u| u.role() == UnitRole::Battalion)
                })
                .collect::<Vec<_>>();
            // A depleted or defeated Battalion remains inspectable and contributes
            // to readiness evidence, even when it no longer represents manoeuvre
            // strength. Use the simulation's roster for the displayed command count.
            let mut summary = Summary {
                battalions: match key {
                    Key::Formation(id) => state
                        .effective_operational_manoeuvre_battalion_ids(id)
                        .len(),
                    Key::Unit(_) => combat_ids.len(),
                },
                readiness: derive_readiness(state, combat_ids.iter().copied()),
                duty: entry.unit.and_then(|id| duties.get(&id)?.clone()),
                supply: entry.members.iter().any(|id| {
                    state
                        .unit_supply_status(*id)
                        .is_some_and(|stock| stock.stock < stock.capacity)
                }),
                personnel: entry.members.iter().any(|id| {
                    state.unit_personnel_status(*id).is_some_and(|p| {
                        p.actual.regular < p.authorised.regular
                            || p.actual.ncos < p.authorised.ncos
                            || p.actual.officers < p.authorised.officers
                    })
                }),
                ..Default::default()
            };
            for id in combat_ids {
                if let Some(Some(d)) = duties.get(&id) {
                    summary.manual += usize::from(d.manual_protected);
                    summary.holding += usize::from(
                        state.unit(id).is_some_and(|unit| unit.is_on_map())
                            && !matches!(
                                d.execution,
                                UnitDutyExecution::Moving
                                    | UnitDutyExecution::Blocked
                                    | UnitDutyExecution::Engaged
                            ),
                    );
                    if d.role == UnitDutyRole::Reserve {
                        summary.reserve_uncommitted += usize::from(!d.committed);
                        summary.reserve_committed += usize::from(d.committed);
                        if d.reserve_owner.map(Key::Formation) == Some(key) {
                            summary.reserve_direct += 1;
                        } else if d.reserve_owner.is_some_and(|owner| {
                            catalog.ancestors(Key::Formation(owner)).contains(&key)
                        }) {
                            summary.reserve_descendant += 1;
                        } else {
                            summary.reserve_other_owner += 1;
                        }
                    }
                }
            }
            if let Key::Formation(id) = key {
                summary.warning = state
                    .operational_summary(id)
                    .is_some_and(|s| s.critical_gaps > 0);
                summary.front = state.front_line_order_for_formation(id).is_some();
                summary.pending = state
                    .handoff_for(id)
                    .is_some_and(|h| matches!(h.status, ech_sim::HandoffStatus::Waiting(_)));
            }
            Some((key, summary))
        })
        .collect()
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Hierarchy,
    Formations,
    Units,
    Independent,
}
impl View {
    pub const ALL: [Self; 4] = [
        Self::Hierarchy,
        Self::Formations,
        Self::Units,
        Self::Independent,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Hierarchy => "Hierarchy",
            Self::Formations => "Formations",
            Self::Units => "Units",
            Self::Independent => "Independent",
        }
    }

    pub fn includes(self, entry: &Entry) -> bool {
        match self {
            Self::Hierarchy => true,
            Self::Formations => entry.kind.is_some(),
            Self::Units => entry.unit.is_some(),
            Self::Independent => entry.parent.is_none(),
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Combat,
    Moving,
    Front,
    Reserve,
    Committed,
    Supply,
    Personnel,
    Attention,
    Pending,
}

impl Filter {
    pub const ALL: [Self; 10] = [
        Self::All,
        Self::Combat,
        Self::Moving,
        Self::Front,
        Self::Reserve,
        Self::Committed,
        Self::Supply,
        Self::Personnel,
        Self::Attention,
        Self::Pending,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Status",
            Self::Combat => "Combat",
            Self::Moving => "Moving",
            Self::Front => "On front",
            Self::Reserve => "Reserve",
            Self::Committed => "Committed",
            Self::Supply => "Supply !",
            Self::Personnel => "Staff !",
            Self::Attention => "Attention",
            Self::Pending => "Handoff",
        }
    }
    fn matches(self, s: &Summary) -> bool {
        match self {
            Self::All => true,
            Self::Combat => s.readiness.engaged_count > 0,
            Self::Moving => s.readiness.moving_count > 0,
            Self::Front => s.front,
            Self::Reserve => s.reserve_count() > 0,
            Self::Committed => s.reserve_committed > 0,
            Self::Supply => s.supply,
            Self::Personnel => s.personnel,
            Self::Attention => s.attention(),
            Self::Pending => s.pending,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum KindFilter {
    #[default]
    All,
    Infantry,
    Hq,
}
impl KindFilter {
    pub const ALL: [Self; 3] = [Self::All, Self::Infantry, Self::Hq];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Type",
            Self::Infantry => "[X] Inf.",
            Self::Hq => "HQ",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum LinkFilter {
    #[default]
    All,
    Independent,
    Reporting,
    Attached,
    Loan,
}
impl LinkFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Independent,
        Self::Reporting,
        Self::Attached,
        Self::Loan,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Command",
            Self::Independent => "Independent",
            Self::Reporting => "Reporting",
            Self::Attached => "Attached",
            Self::Loan => "Loan",
        }
    }
}

pub(super) const ECHELONS: [Option<FormationKind>; 10] = {
    use FormationKind::*;
    [
        None,
        Some(Division),
        Some(Brigade),
        Some(Regiment),
        Some(BattalionFormation),
        Some(ArmyCorps),
        Some(Army),
        Some(ArmyGroup),
        Some(Force),
        Some(AdHocGroup),
    ]
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VisibleRow {
    pub key: Key,
    pub context: bool,
}

pub(super) fn browse(
    catalog: &Catalog,
    summaries: &BTreeMap<Key, Summary>,
    panel: &super::OobPanelState,
) -> Vec<VisibleRow> {
    let query = panel.search.trim().to_lowercase();
    let matches = |e: &Entry| {
        let name = if query.starts_with('#') {
            e.search.split_whitespace().any(|word| word == query)
        } else {
            e.search.contains(&query)
        };
        name && (panel.echelon.is_none() || e.kind == panel.echelon)
            && match panel.kind {
                KindFilter::All => true,
                KindFilter::Infantry => e.infantry,
                KindFilter::Hq => e.hq,
            }
            && match panel.link {
                LinkFilter::All => true,
                LinkFilter::Independent => e.parent.is_none(),
                LinkFilter::Reporting => e.parent.is_some(),
                LinkFilter::Attached => e.parent.is_some() && e.parent != e.organic,
                LinkFilter::Loan => e.loan,
            }
            && (panel.filter == Filter::All
                || summaries
                    .get(&e.key)
                    .is_some_and(|s| panel.filter.matches(s)))
    };
    let filtering = panel.filtering();
    let tree = panel.view == View::Hierarchy;
    let in_scope = |entry: &Entry| panel.scope.is_none_or(|side| side == entry.faction);
    if panel.view == View::Formations {
        return catalog
            .formations
            .iter()
            .filter_map(|key| {
                let entry = catalog.entries.get(key).filter(|e| in_scope(e))?;
                let context = filtering && !matches(entry);
                (!context || panel.revealed == Some(*key))
                    .then_some(VisibleRow { key: *key, context })
            })
            .collect();
    }
    let mut included = BTreeSet::new();
    if tree && filtering {
        // Walk only the path up to the first already retained ancestor.
        for entry in catalog
            .entries
            .values()
            .filter(|e| in_scope(e) && (panel.revealed == Some(e.key) || matches(e)))
        {
            let mut cursor = Some(entry.key);
            while let Some(key) = cursor {
                if !included.insert(key) {
                    break;
                }
                cursor = catalog.entries.get(&key).and_then(|e| e.parent);
            }
        }
    }
    let mut result = Vec::new();
    let mut stack = catalog.roots.iter().rev().copied().collect::<Vec<_>>();
    while let Some(key) = stack.pop() {
        let Some(entry) = catalog.entries.get(&key).filter(|e| in_scope(e)) else {
            continue;
        };
        if tree && filtering && !included.contains(&key) {
            continue;
        }
        if panel.view.includes(entry) {
            let context = filtering && !matches(entry);
            if tree || !context || panel.revealed == Some(key) {
                result.push(VisibleRow { key, context });
            }
        }
        if panel.view != View::Independent && (!tree || panel.expanded_for_view(key)) {
            stack.extend(entry.children.iter().rev().copied());
        }
    }
    result
}

#[cfg(test)]
pub(super) fn visible_rows(
    catalog: &Catalog,
    summaries: &BTreeMap<Key, Summary>,
    expanded: &BTreeSet<Key>,
    scope: Option<FactionId>,
    search: &str,
    filter: Filter,
    revealed: Option<Key>,
) -> Vec<VisibleRow> {
    browse(
        catalog,
        summaries,
        &super::OobPanelState {
            expanded: expanded.clone(),
            scope,
            search: search.into(),
            filter,
            revealed,
            ..Default::default()
        },
    )
}

/// Identity-preserving abbreviations, with full names retained in tooltips.
pub(super) fn display_name(name: &str) -> String {
    name.replace("Infantry Division", "Infantry Div.")
        .replace("Division Regiment", "Div. Regt.")
        .replace("Division Battalion", "Div. Bn.")
        .replace("Infantry Battalion", "Infantry Bn.")
        .replace("Independent Regiment", "Independent Regt.")
        .replace("Independent Brigade", "Independent Bde.")
}
