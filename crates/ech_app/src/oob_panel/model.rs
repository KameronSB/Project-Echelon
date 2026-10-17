//! Read-only command browser model. Membership follows effective command edges;
//! each summary uses unique UnitIds, never averages of child averages.
use std::collections::{BTreeMap, BTreeSet};

use ech_sim::{
    FactionId, FormationId, GameState, UnitDuty, UnitDutyExecution, UnitDutyRole, UnitId, UnitRole,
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
    pub unit_keys: BTreeMap<UnitId, Key>,
}

impl Catalog {
    pub fn build(state: &GameState, visibility: crate::combat::CombatVisibilityPolicy) -> Self {
        let oob = state.oob();
        let tick = state.clock().elapsed();
        let mut result = Self::default();
        for formation in oob
            .formations()
            .filter(|formation| visibility.permits(formation.faction()))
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
                    symbol: crate::units::formation_echelon_marker(formation.kind()).unwrap_or(
                        if formation.kind() == ech_sim::FormationKind::Force {
                            "F"
                        } else {
                            "Grp"
                        },
                    ),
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
        for unit in state
            .units()
            .filter(|unit| visibility.permits(unit.faction()))
        {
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
            }
        }
        for (unit, key) in result.unit_keys.clone() {
            for ancestor in std::iter::once(key).chain(result.ancestors(key)) {
                if let Some(entry) = result.entries.get_mut(&ancestor) {
                    entry.members.insert(unit);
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
    pub duty: Option<UnitDuty>,
}

impl Summary {
    pub fn attention(&self) -> bool {
        self.warning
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
        if self.warning {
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

pub(super) fn summaries(state: &GameState, catalog: &Catalog) -> BTreeMap<Key, Summary> {
    let duties = catalog
        .unit_keys
        .keys()
        .filter_map(|id| state.unit_duty(*id).map(|d| (*id, d)))
        .collect::<BTreeMap<_, _>>();
    catalog
        .entries
        .iter()
        .map(|(key, entry)| {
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
            let mut summary = Summary {
                battalions: combat_ids.len(),
                readiness: derive_readiness(state, combat_ids.iter().copied()),
                duty: entry.unit.and_then(|id| duties.get(&id).cloned()),
                ..Default::default()
            };
            for id in combat_ids {
                if let Some(d) = duties.get(&id) {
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
                        if d.reserve_owner.map(Key::Formation) == Some(*key) {
                            summary.reserve_direct += 1;
                        } else if d.reserve_owner.is_some_and(|owner| {
                            catalog.ancestors(Key::Formation(owner)).contains(key)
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
                    .operational_summary(*id)
                    .is_some_and(|s| s.critical_gaps > 0);
            }
            (*key, summary)
        })
        .collect()
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Combat,
    Reserve,
    Attention,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VisibleRow {
    pub key: Key,
    pub context: bool,
}

pub(super) fn visible_rows(
    catalog: &Catalog,
    summaries: &BTreeMap<Key, Summary>,
    expanded: &BTreeSet<Key>,
    scope: Option<FactionId>,
    search: &str,
    filter: Filter,
    revealed: Option<Key>,
) -> Vec<VisibleRow> {
    let query = search.trim().to_lowercase();
    let filtering = !query.is_empty() || filter != Filter::All;
    let matches = catalog
        .entries
        .iter()
        .filter(|(key, entry)| {
            scope.is_none_or(|f| f == entry.faction)
                && (entry.name.to_lowercase().contains(&query)
                    || entry
                        .unit_name
                        .as_ref()
                        .is_some_and(|name| name.to_lowercase().contains(&query)))
                && summaries.get(key).is_some_and(|s| match filter {
                    Filter::All => true,
                    Filter::Combat => s.readiness.engaged_count > 0,
                    Filter::Reserve => s.reserve_count() > 0,
                    Filter::Attention => s.attention(),
                })
        })
        .map(|(key, _)| *key)
        .collect::<BTreeSet<_>>();
    let mut included = matches.clone();
    if filtering {
        for key in &matches {
            included.extend(catalog.ancestors(*key));
        }
    }
    if let Some(key) = revealed.filter(|key| {
        catalog
            .entries
            .get(key)
            .is_some_and(|entry| scope.is_none_or(|faction| faction == entry.faction))
    }) {
        included.insert(key);
        included.extend(catalog.ancestors(key));
    }
    let mut result = Vec::new();
    let mut stack = catalog.roots.iter().rev().copied().collect::<Vec<_>>();
    while let Some(key) = stack.pop() {
        let Some(entry) = catalog.entries.get(&key) else {
            continue;
        };
        if !included.contains(&key) {
            continue;
        }
        result.push(VisibleRow {
            key,
            context: !matches.contains(&key),
        });
        if filtering || expanded.contains(&key) {
            stack.extend(entry.children.iter().rev().copied());
        }
    }
    result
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
