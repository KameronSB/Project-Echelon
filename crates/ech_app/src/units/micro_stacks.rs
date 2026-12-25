//! Read-only microhex groups: stable physical identity stays in the simulation.
use std::collections::{BTreeMap, BTreeSet};

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    CombatId, FactionId, GameState, MovementPlanSource, OrderStatus, ParticipantState, Unit,
    UnitDisposition, UnitId, UnitRole,
};

use super::{CounterIdentityLabel, CounterLabelObstacle, CounterRegion};
use crate::{
    combat::CombatVisibilityPolicy,
    counter_style::{
        CounterAnchor, CounterContent, CounterLayout, CounterSymbol, MAX_COMBAT_ROWS, STACK_GAP,
        TACTICAL_SIZE, counter_metrics, counter_size,
    },
    selection::{MapSelection, PointerUiGeometryResolved},
    session::SessionAppExt,
    simulation::{PresentationInvalidations, SimulationResource},
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct MicroCountersResolved;

/// Priority is deliberate: routing/withdrawal remain visible before ordinary holds.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Activity {
    Routed,
    Withdrawing,
    Attacking,
    Defending,
    Redeploying,
    Moving,
    Blocked,
    Holding,
}

impl Activity {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Routed => "! Routed",
            Self::Withdrawing => "< Withdrawing",
            Self::Attacking => "> Attacking",
            Self::Defending => "= Defending",
            Self::Redeploying => "» Redeploying",
            Self::Moving => "> Moving",
            Self::Blocked => "! Blocked",
            Self::Holding => "- Holding",
        }
    }

    pub(crate) fn mark(self) -> &'static str {
        match self {
            Self::Routed => "R",
            Self::Withdrawing => "<",
            Self::Attacking => "A",
            Self::Defending => "D",
            Self::Redeploying => "»",
            Self::Moving => ">",
            Self::Blocked => "!",
            Self::Holding => "-",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct GroupKey {
    coordinate: MicroHexCoord,
    faction: FactionId,
    profile: CounterSymbol,
    activity: Activity,
    /// Physical HQ identity never merges into a combat stack or another HQ.
    headquarters: Option<UnitId>,
}

/// A visual group is a browse filter, never an order roster or a new formation.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct StackFilter {
    pub(crate) coordinate: MicroHexCoord,
    faction: FactionId,
    group: Option<GroupKey>,
    headquarters_only: bool,
}

impl StackFilter {
    pub(crate) fn local(coordinate: MicroHexCoord, faction: FactionId) -> Self {
        Self {
            coordinate,
            faction,
            group: None,
            headquarters_only: false,
        }
    }
    pub(crate) fn faction(self) -> FactionId {
        self.faction
    }

    /// Resolve exact HQs on singleton and whole-stack faces, including mixed stacks.
    /// An ordinary combat aggregate does not imply a destination.
    pub(crate) fn headquarters_candidates(self, state: &GameState) -> Vec<UnitId> {
        if let Some(id) = self.group.and_then(|group| group.headquarters) {
            return vec![id];
        }
        if self.group.is_some() {
            return Vec::new();
        }
        state
            .occupants_at(self.coordinate)
            .iter()
            .copied()
            .filter(|&id| {
                state.unit(id).is_some_and(|unit| {
                    unit.role() == UnitRole::Headquarters && unit.faction() == self.faction
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Fact {
    key: GroupKey,
    operational_reserve: bool,
    committed_reserve: bool,
    battle_reserve: bool,
    readiness: (u16, u16, u16, u16),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Group {
    units: BTreeSet<UnitId>,
    operational_reserves: usize,
    committed_reserves: usize,
    battle_reserves: usize,
    text: String,
    description: String,
    bars: Option<(u16, u16)>,
    echelon: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    map: u64,
    occupancy: u64,
    unit: u64,
    combat: u64,
    frontline: u64,
    personnel: u64,
    unfocused_duty: bool,
    structure: u64,
    membership: u64,
    boundary: u64,
    policy: CombatVisibilityPolicy,
}

impl Stamp {
    fn new(state: &GameState, policy: CombatVisibilityPolicy) -> Self {
        Self {
            map: state.map_revision(),
            occupancy: state.occupancy_revision(),
            unit: state.unit_state_revision(),
            combat: state.combat_revision(),
            frontline: state.front_line_revision(),
            personnel: state.personnel_revision(),
            unfocused_duty: state.has_formation_reserves()
                || state.front_line_orders().len() > 0
                || state.offensive_plans().len() > 0
                || state.active_movement_order_ids().len() > 0,
            structure: state.oob_structure_revision(),
            membership: state.operational_membership_revision(),
            boundary: state.oob().operational_revision_at(state.clock().elapsed()),
            policy,
        }
    }
    fn structural(self, old: Self) -> bool {
        self.map != old.map
            || self.frontline != old.frontline
            || self.structure != old.structure
            || self.membership != old.membership
            || self.boundary != old.boundary
            || self.policy != old.policy
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CombatSnapshot {
    revision: u64,
    participants: BTreeSet<UnitId>,
}

/// Rebuilt facts are shared by every retained widget. Camera movement only
/// projects these summaries; duty/combat indexes are never read per widget.
#[derive(Default, Resource)]
pub(crate) struct MicroStackCache {
    stamp: Option<Stamp>,
    facts: BTreeMap<UnitId, Fact>,
    groups: BTreeMap<GroupKey, Group>,
    /// Occupied Battalion-only blocks whose tactical faces need rebuilding.
    /// Membership and activity remain current for open stack browsers.
    deferred: BTreeSet<(MicroHexCoord, FactionId)>,
    combats: BTreeMap<CombatId, CombatSnapshot>,
    entries: Vec<LocalEntry>,
    entry_scratch: Vec<LocalEntry>,
    /// Disposable presentation diagnostics, excluded from authoritative state.
    pub(crate) content_generation: u64,
    pub(crate) last_source_visits: usize,
    pub(crate) last_update_micros: u128,
    #[cfg(test)]
    visited: usize,
}

impl MicroStackCache {
    #[cfg(test)]
    pub(crate) fn refresh_for_test(&mut self, state: &GameState) {
        self.refresh(
            state,
            CombatVisibilityPolicy::default(),
            &BTreeSet::new(),
            true,
        );
    }

    #[cfg(test)]
    fn refresh(
        &mut self,
        state: &GameState,
        policy: CombatVisibilityPolicy,
        changed: &BTreeSet<UnitId>,
        authority_changed: bool,
    ) {
        self.refresh_for_view(state, policy, changed, authority_changed, true);
    }

    fn refresh_for_view(
        &mut self,
        state: &GameState,
        policy: CombatVisibilityPolicy,
        changed: &BTreeSet<UnitId>,
        authority_changed: bool,
        tactical: bool,
    ) {
        #[cfg(test)]
        {
            self.visited = 0;
        }
        self.last_source_visits = 0;
        self.last_update_micros = 0;
        let stamp = Stamp::new(state, policy);
        // Advancing time marks the simulation changed, even for an entirely
        // stationary world. Keep the conservative fallback wherever a plan
        // can change reserve duty or order activity without a focused ID.
        let unchanged = self.stamp == Some(stamp)
            && changed.is_empty()
            && (!authority_changed || !stamp.unfocused_duty);
        if unchanged && (!tactical || self.deferred.is_empty()) {
            return;
        }
        let started = std::time::Instant::now();
        // Reserve/duty transactions can change retained roles without moving a
        // unit. With no focused IDs supplied, a changed authority is a safe
        // bounded fallback; idle camera frames never enter this path.
        let all = self.stamp.is_none_or(|old| stamp.structural(old))
            || (changed.is_empty() && !unchanged);
        let mut ids = if all {
            self.facts
                .keys()
                .copied()
                .chain(state.units().map(Unit::id))
                .collect()
        } else {
            changed.clone()
        };
        // A pulse may promote a reserve after constructing its focused unit
        // change list. Battle participant revisions therefore own a separate
        // invalidation boundary. Compare each retained battle only when the
        // shared combat revision changes, never during camera projection.
        if self.stamp.is_none_or(|old| old.combat != stamp.combat) {
            let mut seen = BTreeSet::new();
            for combat in state.combats() {
                let id = combat.id();
                seen.insert(id);
                if self
                    .combats
                    .get(&id)
                    .is_some_and(|old| old.revision == combat.revision())
                {
                    continue;
                }
                let participants = combat
                    .participants()
                    .map(ech_sim::CombatParticipant::unit_id)
                    .collect::<BTreeSet<_>>();
                ids.extend(participants.iter().copied());
                if let Some(old) = self.combats.insert(
                    id,
                    CombatSnapshot {
                        revision: combat.revision(),
                        participants,
                    },
                ) {
                    ids.extend(old.participants);
                }
            }
            self.combats.retain(|id, old| {
                if seen.contains(id) {
                    true
                } else {
                    ids.extend(old.participants.iter().copied());
                    false
                }
            });
        }
        let mut dirty = BTreeSet::new();
        for id in ids {
            self.last_source_visits += 1;
            #[cfg(test)]
            {
                self.visited += 1;
            }
            let next = observe(state, id, policy);
            if self.facts.get(&id) == next.as_ref() {
                continue;
            }
            // Organisation and strength pulses leave membership intact.
            if let (Some(old), Some(new)) = (self.facts.get_mut(&id), next.as_ref())
                && old.key == new.key
                && old.operational_reserve == new.operational_reserve
                && old.committed_reserve == new.committed_reserve
                && old.battle_reserve == new.battle_reserve
            {
                old.readiness = new.readiness;
                dirty.insert(old.key);
                continue;
            }
            if let Some(old) = self.facts.remove(&id)
                && let Some(group) = self.groups.get_mut(&old.key)
            {
                dirty.insert(old.key);
                group.units.remove(&id);
                group.operational_reserves -= usize::from(old.operational_reserve);
                group.committed_reserves -= usize::from(old.committed_reserve);
                group.battle_reserves -= usize::from(old.battle_reserve);
                if group.units.is_empty() {
                    self.groups.remove(&old.key);
                }
            }
            if let Some(next) = next {
                dirty.insert(next.key);
                let group = self.groups.entry(next.key).or_default();
                group.units.insert(id);
                group.operational_reserves += usize::from(next.operational_reserve);
                group.committed_reserves += usize::from(next.committed_reserve);
                group.battle_reserves += usize::from(next.battle_reserve);
                self.facts.insert(id, next);
            }
        }
        if all {
            dirty.extend(self.groups.keys().copied());
        }
        let mut dirty_blocks: BTreeSet<_> = dirty
            .iter()
            .map(|key| (key.coordinate, key.faction))
            .collect();
        if tactical {
            for (coordinate, faction) in std::mem::take(&mut self.deferred) {
                dirty_blocks.insert((coordinate, faction));
                let filter = StackFilter::local(coordinate, faction);
                dirty.extend(self.local_groups(filter).map(|(&key, _)| key));
            }
        } else {
            for &block in &dirty_blocks {
                let filter = StackFilter::local(block.0, block.1);
                let mut occupied = false;
                let mut has_hq = false;
                for (key, _) in self.local_groups(filter) {
                    occupied = true;
                    has_hq |= key.headquarters.is_some();
                }
                if occupied && !has_hq {
                    self.deferred.insert(block);
                } else if self.deferred.remove(&block) {
                    // An arriving HQ needs the entire mixed layout now.
                    dirty.extend(self.local_groups(filter).map(|(&key, _)| key));
                }
            }
        }
        for key in dirty {
            if self.deferred.contains(&(key.coordinate, key.faction)) {
                continue;
            }
            if let Some(group) = self.groups.get_mut(&key) {
                let hq_formation = key
                    .headquarters
                    .and_then(|id| state.oob().hq_formation_for_unit(id));
                group.text = if key.headquarters.is_some() {
                    super::physical_hq_label(hq_formation.map(|f| f.kind())).to_owned()
                } else {
                    group.units.len().to_string()
                };
                let readiness =
                    crate::readiness::derive_readiness(state, group.units.iter().copied());
                group.bars = (readiness.combat_unit_count > 0)
                    .then_some((readiness.personnel_strength_bps, readiness.organisation_bps));
                group.echelon = hq_formation
                    .and_then(|formation| super::formation_echelon_marker(formation.kind()));
                if key.headquarters.is_none() {
                    // A local multi-Battalion display aggregate is not a new
                    // formation. Only a singleton carries Battalion echelon.
                    group.echelon = (group.units.len() == 1).then(|| {
                        crate::military::symbol(ech_sim::FormationKind::BattalionFormation)
                    });
                }
                group.description = if key.headquarters.is_some() {
                    hq_formation.map_or_else(
                        || "\nPhysical HQ; represented formation unavailable".to_owned(),
                        |formation| {
                            format!(
                                "\nPhysical HQ of {} {} [{}]",
                                crate::military::symbol(formation.kind()),
                                formation.technical_label(),
                                formation.id()
                            )
                        },
                    )
                } else if group.units.len() > 1 {
                    cached_combat_description(
                        state,
                        &group.units,
                        key.coordinate,
                        key.faction,
                        key.profile.label(),
                        key.activity.label(),
                        group.bars,
                    )
                } else {
                    String::new()
                };
                if group.operational_reserves + group.committed_reserves + group.battle_reserves > 0
                {
                    group.description.push_str(&format!(
                        "\nOperational reserve {} (committed {}) | battle reserve {}",
                        group.operational_reserves, group.committed_reserves, group.battle_reserves,
                    ));
                }
                group.description.push_str(if group.units.len() == 1 {
                    "\nClick: select this physical unit"
                } else {
                    "\nClick: browse and select local members"
                });
            }
        }
        if !dirty_blocks.is_empty() {
            // Both the source and published rows are ordered by occupied cell
            // and faction. Merge the changed blocks in one pass, moving clean
            // rows (including their owned strings and member sets) intact.
            let mut previous_entries = std::mem::take(&mut self.entries);
            let mut next_entries = std::mem::take(&mut self.entry_scratch);
            let mut previous = previous_entries.drain(..).peekable();
            for (coordinate, faction) in dirty_blocks {
                let block = (coordinate, faction);
                while previous
                    .peek()
                    .is_some_and(|entry| (entry.filter.coordinate, entry.filter.faction) < block)
                {
                    next_entries.extend(previous.next());
                }
                while previous
                    .peek()
                    .is_some_and(|entry| (entry.filter.coordinate, entry.filter.faction) == block)
                {
                    previous.next();
                }
                if self.deferred.contains(&block) {
                    continue;
                }
                let groups: Vec<_> = self
                    .local_groups(StackFilter::local(coordinate, faction))
                    .map(|(&key, group)| (key, group))
                    .collect();
                let mut rows = local_entries(&groups);
                for entry in rows
                    .iter_mut()
                    .filter(|entry| entry.filter.group.is_none() && !entry.filter.headquarters_only)
                {
                    let mut activities = BTreeMap::<Activity, usize>::new();
                    let mut types = BTreeSet::new();
                    let mut rows = BTreeSet::new();
                    for id in &entry.members {
                        if let Some(fact) = self.facts.get(id) {
                            *activities.entry(fact.key.activity).or_default() += 1;
                            types.insert(fact.key.profile);
                            rows.insert(fact.key);
                        }
                    }
                    let activities = activities
                        .iter()
                        .map(|(activity, count)| format!("{count} {}", activity.label()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let types = types
                        .into_iter()
                        .map(CounterSymbol::label)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let readiness =
                        crate::readiness::derive_readiness(state, entry.members.iter().copied());
                    entry.description = cached_combat_description(
                        state,
                        &entry.members,
                        entry.filter.coordinate,
                        entry.filter.faction,
                        &types,
                        &activities,
                        (readiness.combat_unit_count > 0).then_some((
                            readiness.personnel_strength_bps,
                            readiness.organisation_bps,
                        )),
                    );
                    entry.description.push_str(&format!("\nOverflow: {} hidden rows, {} battalions\nClick: browse this faction's complete local stack", rows.len(), entry.members.len()));
                }
                collapse_tactical_block(&mut rows, state);
                next_entries.extend(rows);
            }
            next_entries.extend(previous);
            self.entries = next_entries;
            self.entry_scratch = previous_entries;
            self.content_generation = self.content_generation.wrapping_add(1);
        }
        self.stamp = Some(stamp);
        self.last_update_micros = started.elapsed().as_micros();
    }

    /// The leading GroupKey fields are the occupied axial coordinate and faction.
    fn local_groups(&self, filter: StackFilter) -> impl Iterator<Item = (&GroupKey, &Group)> {
        let start = GroupKey {
            coordinate: filter.coordinate,
            faction: filter.faction,
            profile: CounterSymbol::Infantry,
            activity: Activity::Routed,
            headquarters: None,
        };
        self.groups.range(start..).take_while(move |(key, _)| {
            key.coordinate == filter.coordinate && key.faction == filter.faction
        })
    }

    pub(crate) fn members(&self, filter: StackFilter) -> Vec<UnitId> {
        if let Some(key) = filter.group {
            return self
                .groups
                .get(&key)
                .map_or_else(Vec::new, |group| group.units.iter().copied().collect());
        }
        self.local_groups(filter)
            .filter(|(key, _)| !filter.headquarters_only || key.headquarters.is_some())
            .flat_map(|(_, group)| group.units.iter().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Distinguishes exact browse keys when an on-map access list is rebuilt.
    /// This reads cached groups only; projection does not call it.
    pub(crate) fn access_label(&self, filter: StackFilter) -> String {
        if let Some(key) = filter.group {
            return self.groups.get(&key).map_or_else(
                || "Unavailable group".to_owned(),
                |group| {
                    if let Some(id) = key.headquarters {
                        format!(
                            "{} {} {}",
                            group.echelon.unwrap_or(""),
                            group.text,
                            id.value()
                        )
                    } else {
                        format!(
                            "{} BN {} {}",
                            group.units.len(),
                            key.profile.label(),
                            key.activity.label()
                        )
                    }
                },
            );
        }
        let mut hqs = 0;
        let mut battalions = 0;
        for (key, group) in self.local_groups(filter) {
            if key.headquarters.is_some() {
                hqs += group.units.len();
            } else {
                battalions += group.units.len();
            }
        }
        if filter.headquarters_only {
            format!("{hqs} physical HQs")
        } else {
            format!("Whole hex: {battalions} BN / {hqs} HQ")
        }
    }
}

/// Complete group detail is built with membership updates, never pointer/camera projection.
fn cached_combat_description(
    state: &GameState,
    members: &BTreeSet<UnitId>,
    coordinate: MicroHexCoord,
    faction: FactionId,
    unit_type: &str,
    activity: &str,
    bars: Option<(u16, u16)>,
) -> String {
    let mut description = format!(
        "Local {unit_type} | {} battalions | side {faction}\nMicrohex ({},{})\nActivity: {activity}",
        members.len(),
        coordinate.q(),
        coordinate.r()
    );
    if let Some((strength, organisation)) = bars {
        description.push_str(&format!(
            "\nGroup STR {}.{:02}% | ORG {}.{:02}%\nReadiness weighted by personnel capacity",
            strength / 100,
            strength % 100,
            organisation / 100,
            organisation % 100
        ));
    }
    let oob = state.oob();
    let parents = members
        .iter()
        .map(|id| {
            oob.battalion_formation_for_unit(*id)
                .and_then(|formation| oob.effective_parent(formation.id(), state.clock().elapsed()))
                .map(|formation| formation.id())
        })
        .collect::<BTreeSet<_>>();
    if parents.len() == 1
        && let Some(parent) = parents
            .first()
            .copied()
            .flatten()
            .and_then(|id| oob.formation(id))
    {
        description.push_str(&format!(
            "\nEffective parent: {} {} [{}]",
            crate::military::symbol(parent.kind()),
            super::bounded_unit_label(parent.technical_label(), 24),
            parent.id()
        ));
    } else if parents.len() > 1 {
        description.push_str("\nMultiple effective parents; browse members");
    } else {
        description.push_str("\nEffective parent unavailable; browse members");
    }
    description
}

fn observe(state: &GameState, id: UnitId, policy: CombatVisibilityPolicy) -> Option<Fact> {
    let unit = state
        .unit(id)
        .filter(|unit| unit.is_on_map() && policy.permits(unit.faction()))?;
    // Occupancy is authoritative; the moving mesh can be between this cell and
    // its destination, but a physical unit contributes to exactly this one cell.
    if state
        .occupants_at(unit.position())
        .binary_search(&id)
        .is_err()
    {
        return None;
    }
    let (operational_reserve, committed_reserve) = state.unit_reserve_status(id)?;
    let battle_reserve = state
        .engagement_for_unit(id)
        .and_then(|id| state.combat(id))
        .and_then(|combat| combat.participants().find(|p| p.unit_id() == id))
        .is_some_and(|participant| participant.state() == ParticipantState::Reserve);
    let activity = activity(unit, state);
    Some(Fact {
        key: GroupKey {
            coordinate: unit.position(),
            faction: unit.faction(),
            profile: CounterSymbol::for_unit(unit),
            activity,
            headquarters: (unit.role() == UnitRole::Headquarters).then_some(id),
        },
        operational_reserve,
        committed_reserve,
        battle_reserve,
        readiness: (
            unit.strength().value(),
            unit.maximum_strength().value(),
            unit.organisation().value(),
            unit.maximum_organisation().value(),
        ),
    })
}

pub(crate) fn activity(unit: &Unit, state: &GameState) -> Activity {
    let id = unit.id();
    let combat = state
        .engagement_for_unit(id)
        .and_then(|id| state.combat(id));
    let participant = combat.and_then(|combat| combat.participants().find(|p| p.unit_id() == id));
    let primary = primary_activity(
        unit.disposition(),
        state
            .order(id)
            .filter(|order| order.status().is_active())
            .map(|order| (order.status(), order.source())),
        participant
            .filter(|p| p.state() == ParticipantState::Active)
            .map(|_| combat.is_some_and(|combat| combat.attacking_faction() == unit.faction())),
    );
    if matches!(primary, Activity::Moving | Activity::Holding)
        && let Some(transport) = state.redeployment(id)
    {
        return match transport.phase {
            ech_sim::RedeploymentPhase::Interrupted => Activity::Blocked,
            ech_sim::RedeploymentPhase::Arrived => primary,
            _ => Activity::Redeploying,
        };
    }
    primary
}

/// One physical Battalion receives exactly one primary activity. Actual fallback
/// movement outranks a stale active engagement; reserve duty is supplemental.
fn primary_activity(
    disposition: UnitDisposition,
    order: Option<(OrderStatus, MovementPlanSource)>,
    active_attacker: Option<bool>,
) -> Activity {
    let movement = order.map(|(status, source)| movement_activity(status, source));
    if disposition == UnitDisposition::Routed {
        Activity::Routed
    } else if movement == Some(Activity::Withdrawing) {
        Activity::Withdrawing
    } else if let Some(attacker) = active_attacker {
        if attacker {
            Activity::Attacking
        } else {
            Activity::Defending
        }
    } else {
        movement.unwrap_or(Activity::Holding)
    }
}

fn movement_activity(status: OrderStatus, source: MovementPlanSource) -> Activity {
    if status == OrderStatus::Blocked {
        Activity::Blocked
    } else if matches!(source, MovementPlanSource::Fallback { .. }) {
        Activity::Withdrawing
    } else {
        Activity::Moving
    }
}

#[derive(Default, Resource)]
pub(crate) struct MicroCounterHover {
    pub(crate) target: Option<StackFilter>,
    pub(crate) rect: Option<Rect>,
    pub(crate) generation: u64,
    pub(crate) unit: Option<UnitId>,
    pub(crate) description: String,
    pub(crate) group_summary: bool,
}

/// Current-frame physical HQ hit regions, shared with operational projection.
#[derive(Default, Resource)]
pub(crate) struct MicroCounterRegions {
    pub(crate) hqs: Vec<(Vec2, Vec2)>,
    pub(crate) slots: crate::counter_access::CounterSlots,
    pub(crate) stacks: Vec<LocalStackRegion>,
    pub(crate) projected_units: Vec<(UnitId, Rect)>,
}

impl MicroCounterRegions {
    /// Current visible physical identities and their actual scaled UI faces.
    /// Shared and overflow rows expose every member using the same rectangle.
    pub(crate) fn visible_units(&self) -> impl Iterator<Item = (UnitId, Rect)> + '_ {
        self.projected_units.iter().copied()
    }
}

/// A real occupied faction/hex block; never a nearby screen-overlap group.
#[derive(Clone, Debug)]
pub(crate) struct LocalStackRegion {
    pub(crate) filter: StackFilter,
    pub(crate) members: usize,
    pub(crate) headquarters: usize,
}

/// Opt-in evidence only: exact identity reconciliation without changing authority.
#[derive(Default, Resource)]
pub(crate) struct MicroCounterDiagnostics {
    pub(crate) enabled: bool,
    pub(crate) cached: BTreeSet<UnitId>,
    pub(crate) eligible: BTreeSet<UnitId>,
    pub(crate) published: BTreeSet<UnitId>,
    pub(crate) offscreen: BTreeSet<UnitId>,
    pub(crate) legacy_published: BTreeSet<UnitId>,
    pub(crate) legacy_suppressed: BTreeSet<UnitId>,
    pub(crate) counters: Vec<PublishedMicroCounter>,
    pub(crate) projection_micros: u128,
}

#[derive(Clone, Debug)]
pub(crate) struct PublishedMicroCounter {
    pub(crate) members: BTreeSet<UnitId>,
    pub(crate) coordinate: MicroHexCoord,
    pub(crate) rect: Rect,
    pub(crate) anchor: Vec2,
    pub(crate) offset: Vec2,
    pub(crate) headquarters: Option<UnitId>,
}

/// Indices are valid only for the current source and camera revision. Keep
/// these allocations across pans without borrowing from the mutable cache.
#[derive(Default)]
struct ProjectedRows {
    stamp: Option<(u64, crate::ui_theme::UiScaleContext)>,
    rows: Vec<(usize, CounterRegion, Vec2)>,
}
struct ProjectedFaces<'a> {
    source: &'a [LocalEntry],
    rows: &'a [(usize, CounterRegion, Vec2)],
    formations: bool,
}
impl<'a> ProjectedFaces<'a> {
    fn get(&self, slot: usize) -> Option<(&'a LocalEntry, &'a CounterRegion, &'a Vec2)> {
        let (index, rect, point) = self.rows.get(slot)?;
        Some((self.source.get(*index)?.face(self.formations)?, rect, point))
    }
    fn iter(&self) -> impl Iterator<Item = (&'a LocalEntry, &'a CounterRegion, &'a Vec2)> + '_ {
        (0..self.rows.len()).filter_map(|slot| self.get(slot))
    }

    /// The atlas and ordinary widgets both draw in layer then stable slot order.
    fn hit(&self, cursor: Vec2, primary: Option<UnitId>) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, (_, rect, _))| contains(*rect, cursor))
            .filter_map(|(slot, _)| Some((self.get(slot)?.0.layer(primary), slot)))
            .max()
            .map(|(_, slot)| slot)
    }
}

#[derive(SystemParam)]
struct CounterOverlayState<'w, 's> {
    visible: Local<'s, ProjectedRows>,
    hover: ResMut<'w, MicroCounterHover>,
    regions: ResMut<'w, MicroCounterRegions>,
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    diagnostics: Option<ResMut<'w, MicroCounterDiagnostics>>,
    highlight: Option<Res<'w, super::FormationHighlight>>,
    batch: Option<ResMut<'w, crate::counter_style::batch::CounterBatch>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    projection: Option<Res<'w, VisibleAnchors>>,
}

#[cfg(test)]
fn inspect_counter(
    entry: &LocalEntry,
    selection: &mut MapSelection,
    inspector: &mut crate::operational_ui::InspectorState,
    additive: bool,
) {
    selection.set_selected(Some(entry.filter.coordinate));
    if entry.members.len() == 1 && entry.filter.group.is_some() {
        if let Some(id) = entry.members.first() {
            selection.select_unit(
                *id,
                entry.filter.faction,
                additive && entry.headquarters.is_none(),
            );
            inspector.focus_unit();
        }
    } else {
        inspector.focus_micro(entry.filter);
    }
}

/// Content and membership have no camera inputs. Entries are rebuilt only when
/// a source fact changes; camera projection borrows their cached strings.
#[derive(Clone, Debug, PartialEq)]
struct LocalEntry {
    filter: StackFilter,
    content: CounterContent,
    members: BTreeSet<UnitId>,
    description: String,
    slot: usize,
    offset: Vec2,
    headquarters: Option<UnitId>,
    layout: CounterLayout,
    hq_count: usize,
    tactical: TacticalFace,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum TacticalFace {
    #[default]
    Ordinary,
    Stack(Box<LocalEntry>),
    Covered,
}

/// Keep the separate HQ row for the operational layer. The tactical face
/// owns exactly the union of the rows of this faction on this occupied hex.
fn collapse_tactical_block(rows: &mut [LocalEntry], state: &GameState) {
    let Some((first, others)) = rows.split_first_mut() else {
        return;
    };
    let filter = StackFilter::local(first.filter.coordinate, first.filter.faction);
    if others.is_empty() {
        if first.members.len() > 1 && first.hq_count == 0 {
            first.filter = filter;
        }
        return;
    }
    let mut symbol = first.content.symbol;
    let mut members = first.members.clone();
    for row in others {
        if row.content.symbol != symbol {
            symbol = CounterSymbol::Mixed;
        }
        members.extend(&row.members);
        row.tactical = TacticalFace::Covered;
    }
    let hq_count = first.hq_count;
    let battalions = members.len() - hq_count;
    let transporting = members.iter().any(|&id| {
        state.redeployment(id).is_some_and(|s| {
            matches!(
                s.phase,
                ech_sim::RedeploymentPhase::Preparing
                    | ech_sim::RedeploymentPhase::Travelling
                    | ech_sim::RedeploymentPhase::Reassembling
            )
        })
    });
    let readiness = crate::readiness::derive_readiness(state, members.iter().copied());
    let bars = (readiness.combat_unit_count > 0).then_some((
        f32::from(readiness.personnel_strength_bps) / 10_000.,
        f32::from(readiness.organisation_bps) / 10_000.,
    ));
    first.tactical = TacticalFace::Stack(Box::new(LocalEntry {
        filter,
        content: CounterContent {
            faction: filter.faction,
            symbol,
            count: members.len().to_string(),
            activity: if transporting {
                "»"
            } else if hq_count > 0 {
                "H"
            } else {
                "*"
            },
            bars,
            ..default()
        },
        members,
        description: format!(
            "{battalions} BN and {hq_count} HQ at ({}, {}). Click to browse all local units.",
            filter.coordinate.q(),
            filter.coordinate.r()
        ),
        slot: 0,
        offset: Vec2::ZERO,
        headquarters: None,
        hq_count,
        layout: CounterLayout::default(),
        tactical: TacticalFace::Ordinary,
    }));
}

impl LocalEntry {
    fn face(&self, formations: bool) -> Option<&Self> {
        if formations {
            return (self.content.symbol == CounterSymbol::Headquarters).then_some(self);
        }
        match &self.tactical {
            TacticalFace::Ordinary => Some(self),
            TacticalFace::Stack(face) => Some(face),
            TacticalFace::Covered => None,
        }
    }

    /// A mixed block stores the HQ row separately for the Regiment view.
    /// Its collapsed tactical face contains the Battalions as well, whereas
    /// a pure HQ block needs no collapse, even for several physical HQs.
    fn eligible_face(&self, formations: bool, only_isolated_hqs: bool) -> Option<&Self> {
        if only_isolated_hqs && !matches!(self.tactical, TacticalFace::Ordinary) {
            return None;
        }
        self.face(formations)
    }

    /// Keep the primary selection above adjacent faces and below the overlap
    /// chooser. Unselected HQs still take priority over ordinary counters.
    fn layer(&self, primary: Option<UnitId>) -> i32 {
        if primary.is_some_and(|id| self.members.contains(&id)) {
            14
        } else if self.hq_count > 0 {
            13
        } else {
            8
        }
    }

    fn accent(
        &self,
        selection: &MapSelection,
        highlight: Option<&super::FormationHighlight>,
    ) -> Option<Option<Color>> {
        if !selection.units().is_empty() && self.selected(selection) {
            Some(None)
        } else {
            let h = highlight.filter(|h| !h.units.is_empty())?;
            h.accent_for(&self.members).map(Some)
        }
    }

    fn selected(&self, selection: &MapSelection) -> bool {
        self.members
            .iter()
            .any(|id| selection.units().contains(*id))
    }
    fn first(&self, selection: &MapSelection) -> Option<UnitId> {
        selection
            .selected_unit()
            .filter(|id| self.members.contains(id))
            .or_else(|| self.members.first().copied())
    }
}

pub(super) fn register(app: &mut App) {
    app.init_session_resource::<MicroStackCache>()
        .init_session_resource::<MicroCounterHover>()
        .init_session_resource::<VisibleAnchors>()
        .init_session_resource::<MicroCounterRegions>()
        .init_session_resource::<MicroCounterDiagnostics>()
        .add_session_systems(
            PostUpdate,
            (
                refresh_cache,
                cull_anchors,
                reconcile_counter_pool,
                project_counters,
            )
                .chain()
                .after(crate::overview::OverviewResolved)
                .after(bevy::camera::CameraUpdateSystems)
                .after(bevy::transform::TransformSystems::Propagate)
                .in_set(MicroCountersResolved)
                .before(bevy::ui::UiSystems::Layout)
                .in_set(PointerUiGeometryResolved),
        );
}

fn refresh_cache(
    simulation: Res<SimulationResource>,
    overview: Option<Res<crate::overview::Overview>>,
    policy: Res<CombatVisibilityPolicy>,
    invalidations: Res<PresentationInvalidations>,
    mut cache: ResMut<MicroStackCache>,
) {
    cache.refresh_for_view(
        simulation.state(),
        *policy,
        invalidations.changed_units(),
        simulation.is_changed(),
        overview.is_none_or(|view| view.level == crate::overview::RepresentationLevel::Tactical),
    );
}

/// Bounds of the orthographic viewport in axial coordinates. Project the
/// four corners onto both terrain extremes so raised tiles cannot disappear.
/// One extra cell covers floating-point error at negative and shared edges.
pub(crate) fn viewport_bounds(
    camera: &Camera,
    transform: &GlobalTransform,
    simulation: &SimulationResource,
) -> Option<(IVec2, IVec2)> {
    let map = simulation.map_bounds()?;
    let view = camera.logical_viewport_rect()?;
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for corner in [
        view.min,
        view.max,
        Vec2::new(view.min.x, view.max.y),
        Vec2::new(view.max.x, view.min.y),
    ] {
        let ray = camera.viewport_to_world(transform, corner).ok()?;
        if ray.direction.y.abs() < 1e-4 {
            return None;
        }
        for elevation in [map.minimum_elevation, map.maximum_elevation] {
            let y = crate::terrain::elevation_to_world_height(elevation);
            let point = ray.get_point((y - ray.origin.y) / ray.direction.y);
            let coord = crate::map_layout::world_xz_to_fractional_axial(point.xz())?;
            min = min.min(coord);
            max = max.max(coord);
        }
    }
    Some((
        (min.floor() - Vec2::ONE).as_ivec2(),
        (max.ceil() + Vec2::ONE).as_ivec2(),
    ))
}

/// Occupied rows are already in stable axial order. Binary-search q, then
/// r inside each nonempty column. Never iterate across empty map extents.
fn visit_window(
    entries: &[LocalEntry],
    bounds: Option<(IVec2, IVec2)>,
    mut visit: impl FnMut(usize, &LocalEntry),
) {
    let (min, max) = bounds.unwrap_or((IVec2::MIN, IVec2::MAX));
    let mut start = entries.partition_point(|entry| entry.filter.coordinate.q() < min.x);
    while let Some(first) = entries.get(start) {
        let q = first.filter.coordinate.q();
        if q > max.x {
            break;
        }
        let rest = &entries[start..];
        let end = rest.partition_point(|entry| entry.filter.coordinate.q() == q);
        let column = &rest[..end];
        let low = column.partition_point(|entry| entry.filter.coordinate.r() < min.y);
        let high = column.partition_point(|entry| entry.filter.coordinate.r() <= max.y);
        for (offset, entry) in column[low..high].iter().enumerate() {
            visit(start + low + offset, entry);
        }
        start += end;
    }
}

#[derive(PartialEq)]
struct AnchorStamp {
    content: u64,
    map: u64,
    formations: bool,
    only_isolated_hqs: bool,
    view: Rect,
    projection: Mat4,
    pose: Mat4,
}

#[derive(Default, Resource)]
struct VisibleAnchors {
    revision: u64,
    stamp: Option<AnchorStamp>,
    points: Vec<(usize, Vec2)>,
    elapsed_us: u128,
}

fn cull_anchors(
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    overview: Res<crate::overview::Overview>,
    simulation: Res<SimulationResource>,
    cache: Res<MicroStackCache>,
    mut anchors: ResMut<VisibleAnchors>,
) {
    anchors.elapsed_us = 0;
    let Some((camera, transform, view)) = cameras
        .single()
        .ok()
        .and_then(|(c, t)| Some((c, t, c.logical_viewport_rect()?)))
        .filter(|_| overview.shows_physical_hqs())
    else {
        anchors.stamp = None;
        anchors.points.clear();
        return;
    };
    let stamp = AnchorStamp {
        content: cache.content_generation,
        map: simulation.state().map_revision(),
        formations: overview.formations(),
        only_isolated_hqs: overview.only_isolated_hqs(),
        view,
        projection: camera.clip_from_view(),
        pose: transform.to_matrix(),
    };
    if anchors.stamp.as_ref() == Some(&stamp) {
        return;
    }
    let started = std::time::Instant::now();
    anchors.points.clear();
    let bounds = viewport_bounds(camera, transform, &simulation);
    visit_window(&cache.entries, bounds, |index, entry| {
        if entry
            .eligible_face(stamp.formations, stamp.only_isolated_hqs)
            .is_none()
        {
            return;
        }
        let coordinate = entry.filter.coordinate;
        let Some(tile) = simulation.tile(coordinate) else {
            return;
        };
        let center = crate::map_layout::micro_hex_center_xz(coordinate);
        let world = Vec3::new(
            center.x,
            crate::terrain::elevation_to_world_height(tile.elevation()),
            center.y,
        );
        if let Ok(point) = camera.world_to_viewport(transform, world)
            && point.cmpge(view.min).all()
            && point.cmple(view.max).all()
        {
            anchors.points.push((index, point));
        }
    });
    anchors.revision = anchors.revision.wrapping_add(1);
    anchors.stamp = Some(stamp);
    anchors.elapsed_us = started.elapsed().as_micros();
}

/// Reserve slots for this frame's visible anchors before paint and hit testing.
/// Retain small spare capacity across pans, releasing a crowded override's
/// thousands of nodes on return to a normal zoom.
fn reconcile_counter_pool(
    mut commands: Commands,
    cache: Res<MicroStackCache>,
    anchors: Option<Res<VisibleAnchors>>,
    labels: Query<(Entity, &CounterIdentityLabel)>,
    batch: Option<ResMut<crate::counter_style::batch::CounterBatch>>,
) {
    let current = labels.iter().len();
    let required = anchors
        .as_deref()
        .map_or(cache.entries.len(), |a| a.points.len())
        .max(32);
    let tactical = anchors
        .as_deref()
        .and_then(|a| a.stamp.as_ref())
        .is_some_and(|s| !s.formations);
    let batched = batch.is_some_and(|mut batch| {
        let active = tactical && required >= if batch.active { 192 } else { 256 };
        if active != batch.active {
            batch.toggle(active);
        }
        active
    });
    let capacity = if batched {
        32
    } else {
        required.div_ceil(16) * 16
    };
    if current > 512 && capacity < current / 3 {
        for (entity, slot) in &labels {
            if slot.0 >= capacity {
                commands.entity(entity).despawn();
            }
        }
    }
    for slot in current..capacity {
        let entity = crate::counter_style::spawn_counter(&mut commands, TACTICAL_SIZE);
        commands.entity(entity).insert((
            Name::new("Microhex type/activity counter"),
            CounterIdentityLabel(slot),
            GlobalZIndex(8),
            crate::ui_theme::UiPointerSurface,
        ));
    }
}

fn local_entries(groups: &[(GroupKey, &Group)]) -> Vec<LocalEntry> {
    // Stable type/activity/ID order, independent of readiness and selection.
    let mut groups = groups.to_vec();
    groups.sort_by_key(|(key, _)| *key);
    let combat = groups
        .iter()
        .filter(|(key, _)| key.headquarters.is_none())
        .collect::<Vec<_>>();
    let mut hqs = groups
        .iter()
        .filter(|(key, _)| key.headquarters.is_some())
        .collect::<Vec<_>>();
    hqs.sort_by_key(|(key, _)| key.headquarters);
    let mut output = Vec::new();
    let combat_limit = if hqs.is_empty() {
        MAX_COMBAT_ROWS
    } else {
        MAX_COMBAT_ROWS - 1
    };
    for (slot, (key, group)) in combat.iter().take(combat_limit).enumerate() {
        output.push(group_entry(*key, group, slot));
    }
    let remaining = &combat[combat.len().min(combat_limit)..];
    if let Some((key, _)) = remaining.first() {
        let members = remaining
            .iter()
            .flat_map(|(_, group)| group.units.iter().copied())
            .collect::<BTreeSet<_>>();
        let battalions = members.len();
        let rows = remaining.len();
        output.push(LocalEntry {
            filter: StackFilter::local(key.coordinate, key.faction),
            content: CounterContent {
                faction: key.faction,
                symbol: if remaining.iter().all(|(other, _)| other.profile == key.profile) {
                    key.profile
                } else {
                    CounterSymbol::Mixed
                },
                echelon: None,
                supplement: String::new(),
            count: format!("{battalions}B/{rows}R"),
                activity: "+",
                bars: None,
                selected: false,
            },
            members,
            description: format!("\nOverflow: {rows} hidden combat rows representing {battalions} Battalions.\nB = hidden Battalions; R = hidden rows.\nClick: browse this faction's complete local stack; select each unit explicitly."),
            hq_count: 0,
            tactical: TacticalFace::Ordinary,
            slot: MAX_COMBAT_ROWS,
            offset: Vec2::ZERO,
            headquarters: None,
            layout: CounterLayout::default(),
        });
    }
    if let Some((key, group)) = hqs.first() {
        let mut entry = group_entry(*key, group, 0);
        if hqs.len() > 1 {
            entry.members = hqs
                .iter()
                .flat_map(|(_, group)| group.units.iter().copied())
                .collect();
            entry.headquarters = None;
            entry.hq_count = hqs.len();
            entry.filter = StackFilter {
                headquarters_only: true,
                ..StackFilter::local(key.coordinate, key.faction)
            };
            entry.content.echelon = None;
            entry.content.count = format!("{} HQ", hqs.len());
            entry.content.activity = if hqs
                .iter()
                .any(|(key, _)| key.activity == Activity::Redeploying)
            {
                "»"
            } else {
                ""
            };
            entry.description = format!(
                "{} physical HQs at ({}, {}).\nOpen the on-map list to select each HQ individually.",
                hqs.len(),
                key.coordinate.q(),
                key.coordinate.r()
            );
        }
        output.insert(0, entry);
    }
    centre_local_entries(&mut output);
    output
}

/// One compact ordered block per faction and occupied microhex. The collapsed
/// block has at most three 20px rows, with a 2px gap; expansion is separate UI.
fn centre_local_entries(entries: &mut [LocalEntry]) {
    let mut coordinates = BTreeMap::<_, Vec<usize>>::new();
    for (index, entry) in entries.iter().enumerate() {
        coordinates
            .entry((entry.filter.coordinate, entry.filter.faction))
            .or_default()
            .push(index);
    }
    for indices in coordinates.values() {
        let last = indices.len().saturating_sub(1);
        for (index, slot) in indices.iter().enumerate() {
            entries[*slot].layout = CounterLayout(last > 0);
            entries[*slot].offset = Vec2::new(
                0.0,
                (index as f32 - last as f32 * 0.5)
                    * (crate::counter_style::COMPACT_ROW_SIZE.y + STACK_GAP),
            );
        }
    }
}

fn group_entry(key: GroupKey, group: &Group, slot: usize) -> LocalEntry {
    LocalEntry {
        filter: StackFilter {
            coordinate: key.coordinate,
            faction: key.faction,
            group: Some(key),
            headquarters_only: false,
        },
        content: CounterContent {
            faction: key.faction,
            symbol: key.profile,
            echelon: group.echelon,
            supplement: String::new(),
            count: group.text.clone(),
            activity: key.activity.mark(),
            bars: group.bars.map(|(strength, organisation)| {
                (
                    f32::from(strength) / 10_000.0,
                    f32::from(organisation) / 10_000.0,
                )
            }),
            selected: false,
        },
        members: group.units.clone(),
        description: group.description.clone(),
        slot,
        offset: Vec2::ZERO,
        headquarters: key.headquarters,
        hq_count: usize::from(key.headquarters.is_some()),
        tactical: TacticalFace::Ordinary,
        layout: CounterLayout::default(),
    }
}

/// A bounded local slot is fixed relative to its map anchor. It never searches
/// other stacks or clamps an off-screen anchor onto a viewport edge.
#[cfg(test)]
fn entry_rect(point: Vec2, entry: &LocalEntry, viewport: Vec2) -> Option<CounterRegion> {
    projected_entry_rect(point, entry, viewport, entry.offset)
}

#[cfg(test)]
fn projected_entry_rect(
    point: Vec2,
    entry: &LocalEntry,
    viewport: Vec2,
    offset: Vec2,
) -> Option<CounterRegion> {
    projected_entry_rect_layout(point, entry, viewport, offset, entry.layout)
}

fn projected_entry_rect_layout(
    point: Vec2,
    entry: &LocalEntry,
    viewport: Vec2,
    offset: Vec2,
    layout: CounterLayout,
) -> Option<CounterRegion> {
    if !point.is_finite() || !point.cmpge(Vec2::ZERO).all() || !point.cmple(viewport).all() {
        return None;
    }
    let size = counter_metrics(&entry.content, TACTICAL_SIZE, layout).size;
    // Metrics include the root border and HQ tab/staff; the block is anchored
    // independently from neighbouring screen-space overlaps.
    let min = point + offset - size * 0.5;
    let rect = CounterRegion {
        min,
        max: min + size,
    };
    (rect.max.cmpgt(Vec2::ZERO).all() && rect.min.cmplt(viewport).all()).then_some(rect)
}

/// Archived placement used solely by opt-in before/after diagnostics.
fn legacy_entry_rect(point: Vec2, entry: &LocalEntry, viewport: Vec2) -> Option<CounterRegion> {
    if !point.is_finite() || !point.cmpge(Vec2::ZERO).all() || !point.cmple(viewport).all() {
        return None;
    }
    let size = counter_size(&entry.content, TACTICAL_SIZE);
    let horizontal = match entry.filter.faction {
        FactionId::SideA => -size.x - STACK_GAP,
        FactionId::SideB => STACK_GAP,
    };
    let vertical = if entry.headquarters.is_some() {
        -size.y - STACK_GAP - entry.slot as f32 * (size.y + STACK_GAP)
    } else {
        8.0 + entry.slot as f32 * (size.y + STACK_GAP)
    };
    let min = point + Vec2::new(horizontal, vertical);
    let rect = CounterRegion {
        min,
        max: min + size,
    };
    (rect.max.cmpgt(Vec2::ZERO).all() && rect.min.cmplt(viewport).all()).then_some(rect)
}

fn contains(rect: CounterRegion, point: Vec2) -> bool {
    point.cmpge(rect.min).all() && point.cmple(rect.max).all()
}

fn click_target(entry: &LocalEntry) -> Option<crate::selection::CounterClickTarget> {
    if entry.members.len() == 1 && entry.filter.group.is_some() {
        entry
            .members
            .first()
            .copied()
            .map(crate::selection::CounterClickTarget::Unit)
    } else {
        Some(crate::selection::CounterClickTarget::Stack(entry.filter))
    }
}

#[cfg(test)]
fn counter_click_allowed(mouse: &ButtonInput<MouseButton>) -> bool {
    mouse.just_pressed(MouseButton::Left)
        && !mouse.pressed(MouseButton::Middle)
        && !mouse.pressed(MouseButton::Right)
}

/// Choose fixed geographical slots without relocating a single counter.
/// Selection and physical HQs win overlaps; published order remains stable.
fn legacy_cull_overlaps(
    projected: &[(&LocalEntry, CounterRegion, Vec2)],
    selection: &MapSelection,
    panels: &[CounterRegion],
) -> (Vec<usize>, Vec<usize>) {
    let mut priority = (0..projected.len()).collect::<Vec<_>>();
    priority.sort_by_key(|index| {
        let entry = projected[*index].0;
        (
            !entry.selected(selection),
            entry.headquarters.is_none(),
            *index,
        )
    });
    let mut visible = Vec::<usize>::new();
    let mut hidden = Vec::new();
    for index in priority {
        let rect = projected[index].1;
        if visible.len() < 256_usize.saturating_sub(1)
            && !panels.iter().any(|panel| rect.overlaps(*panel))
            && !visible
                .iter()
                .any(|other| rect.overlaps(projected[*other].1))
        {
            visible.push(index);
        } else {
            hidden.push(index);
        }
    }
    visible.sort_unstable();
    hidden.sort_unstable();
    (visible, hidden)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn project_counters(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    simulation: Res<SimulationResource>,
    cache: Res<MicroStackCache>,
    overview: Option<Res<crate::overview::Overview>>,
    gesture: crate::selection::SelectionGestureInput,
    mut clicks: Local<crate::selection::CounterClickTracker>,
    front_line_capture: Option<Res<crate::frontline::FrontLinePointerCapture>>,
    mut selection: ResMut<MapSelection>,
    overlays: CounterOverlayState,
    mut input: ResMut<crate::ui_theme::UiInputCapture>,
    mut context: crate::selection::SelectionContext,
    mut inspector: ResMut<crate::operational_ui::InspectorState>,
    surfaces: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Visibility,
            &Node,
        ),
        (
            Or<(
                With<crate::ui_theme::UiPointerSurface>,
                With<CounterLabelObstacle>,
            )>,
            Without<CounterIdentityLabel>,
            Without<crate::macro_overview_ui::MacroCounter>,
            Without<crate::formation_overview_ui::FormationCounter>,
        ),
    >,
    mut labels: Query<(
        &CounterIdentityLabel,
        &mut CounterContent,
        &mut Node,
        &mut Visibility,
        &mut BorderColor,
        &mut CounterAnchor,
        &mut GlobalZIndex,
        &mut CounterLayout,
    )>,
) {
    let CounterOverlayState {
        mut hover,
        mut regions,
        mut visible,
        hud,
        mut diagnostics,
        highlight,
        mut batch,
        images,
        projection,
    } = overlays;

    let started = std::time::Instant::now();
    if let Some(value) = diagnostics.as_deref_mut() {
        value.projection_micros = 0;
    }
    let diagnostic_enabled = diagnostics.as_deref_mut().filter(|d| d.enabled);
    hover.target = None;
    hover.rect = None;
    hover.generation = cache.content_generation;
    hover.unit = None;
    hover.description.clear();
    hover.group_summary = false;
    regions.slots.clear();
    let Some((window, (camera, transform))) = windows.single().ok().zip(cameras.single().ok())
    else {
        if let Some(overlaps) = context.overlaps.as_deref_mut() {
            overlaps.publish(crate::overview::RepresentationLevel::Tactical, []);
        }
        visible.stamp = None;
        regions.hqs.clear();
        regions.stacks.clear();
        regions.projected_units.clear();
        if let Some(batch) = batch.as_deref_mut().filter(|batch| batch.active) {
            batch.toggle(false);
        }
        for (_, _, mut node, mut visibility, _, _, _, _) in &mut labels {
            visibility.set_if_neq(Visibility::Hidden);
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(
        window,
        ui_scale.as_deref().map_or(1.0, |scale| scale.0),
    );
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let camera_rect = camera.logical_viewport_rect();
    let viewport_origin = camera_rect
        .and_then(|rect| ui.screen_to_ui(rect.min))
        .unwrap_or(Vec2::ZERO);
    let viewport = camera_rect
        .and_then(|rect| ui.screen_to_ui(rect.max))
        .map_or(ui.logical_size(), |max| max - viewport_origin);
    // UI and battle surfaces take priority over map counters. Their actual
    // bounds block input. Only shared HUD geometry constrains placement.
    let surface_regions = surfaces
        .iter()
        .filter(|_| cursor.is_some() || diagnostic_enabled.is_some())
        .filter_map(|(computed, transform, inherited, visibility, node)| {
            if *visibility == Visibility::Hidden
                || !inherited.get()
                || node.display == Display::None
            {
                return None;
            }
            let half = computed.size() * 0.5;
            let corners = [
                -half,
                half,
                Vec2::new(-half.x, half.y),
                Vec2::new(half.x, -half.y),
            ]
            .map(|point| transform.affine().transform_point2(point) / window.scale_factor())
            .map(|point| ui.screen_to_ui(point).unwrap_or(point));
            Some(CounterRegion {
                min: corners
                    .into_iter()
                    .fold(Vec2::splat(f32::INFINITY), Vec2::min),
                max: corners
                    .into_iter()
                    .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max),
            })
        })
        .collect::<Vec<_>>();
    let surface_hovered = cursor.is_some_and(|cursor| {
        surface_regions
            .iter()
            .any(|region| contains(*region, cursor))
    });
    let hidden = overview
        .as_deref()
        .is_some_and(|overview| !overview.shows_physical_hqs());
    let only_isolated_hqs = overview
        .as_deref()
        .is_some_and(crate::overview::Overview::only_isolated_hqs);
    let formation_view = overview
        .as_deref()
        .is_some_and(|overview| overview.formations());
    let view = Rect::from_corners(viewport_origin, viewport_origin + viewport);
    let map = hud
        .as_deref()
        .and_then(|layout| crate::playable_encounter::usable_map(view, |panel| layout.rect(panel)))
        .unwrap_or(view);
    let stamp = projection
        .as_deref()
        .filter(|a| a.stamp.is_some())
        .map(|a| (a.revision, ui));
    // Formation placement uses HUD slots rebuilt alongside the formation layer.
    // A session reset re-adds MicroCounterRegions even if the camera is equal.
    let rebuild = formation_view || stamp.is_none() || stamp != visible.stamp || regions.is_added();

    let mut legacy_projected = Vec::new();
    let mut eligible = BTreeSet::new();
    // Only the explicit legacy-comparison probe requests a complete roster.
    if diagnostic_enabled.is_some() {
        for entry in &cache.entries {
            if hidden {
                continue;
            }
            let Some(entry) = entry.eligible_face(formation_view, only_isolated_hqs) else {
                continue;
            };
            eligible.extend(entry.members.iter().copied());
            let world = simulation.tile(entry.filter.coordinate).map(|tile| {
                let center = crate::map_layout::micro_hex_center_xz(entry.filter.coordinate);
                Vec3::new(
                    center.x,
                    crate::terrain::elevation_to_world_height(tile.elevation()),
                    center.y,
                )
            });
            let legacy_world = entry
                .headquarters
                .and_then(|id| simulation.unit(id))
                .and_then(|unit| super::unit_world_position(unit, simulation.state()))
                .or_else(|| world.map(|point| point + Vec3::Y * 0.7));
            if let Some(point) = legacy_world
                .and_then(|world| camera.world_to_viewport(transform, world).ok())
                .and_then(|point| ui.screen_to_ui(point))
                && let Some(mut rect) = legacy_entry_rect(point - viewport_origin, entry, viewport)
            {
                rect.min += viewport_origin;
                rect.max += viewport_origin;
                legacy_projected.push((entry, rect, point));
            }
        }
    }
    if rebuild {
        visible.stamp = stamp;
        visible.rows.clear();
        regions.hqs.clear();
        regions.stacks.clear();
        regions.projected_units.clear();
        for &(index, screen) in projection.as_deref().into_iter().flat_map(|a| &a.points) {
            let Some((entry, point)) = cache
                .entries
                .get(index)
                .and_then(|row| row.face(formation_view))
                .zip(ui.screen_to_ui(screen))
            else {
                continue;
            };
            let layout = CounterLayout(entry.layout.0 && !formation_view);
            let offset = if formation_view {
                Vec2::ZERO
            } else {
                entry.offset
            };
            if let Some(mut rect) = projected_entry_rect_layout(
                point - viewport_origin,
                entry,
                viewport,
                offset,
                layout,
            ) {
                rect.min += viewport_origin;
                rect.max += viewport_origin;
                if formation_view {
                    // Reserve physical HQ faces before placing formation counters.
                    // The terrain projection remains the counter's leader endpoint.
                    let face =
                        regions
                            .slots
                            .place(map, point, Rect::from_corners(rect.min, rect.max));
                    rect.min = face.min;
                    rect.max = face.max;
                }
                visible.rows.push((index, rect, point));
            }
        }
    }
    let projected = ProjectedFaces {
        source: &cache.entries,
        rows: &visible.rows,
        formations: formation_view,
    };
    if let Some(diagnostics) = diagnostic_enabled {
        diagnostics.cached = cache
            .entries
            .iter()
            .flat_map(|e| e.members.iter().copied())
            .collect();
        diagnostics.eligible = eligible;
        diagnostics.published = projected
            .iter()
            .flat_map(|(e, _, _)| e.members.iter().copied())
            .collect();
        diagnostics.offscreen = diagnostics
            .eligible
            .difference(&diagnostics.published)
            .copied()
            .collect();
        diagnostics.counters = projected
            .iter()
            .map(|(e, r, p)| PublishedMicroCounter {
                members: e.members.clone(),
                coordinate: e.filter.coordinate,
                rect: Rect::from_corners(r.min, r.max),
                anchor: *p,
                offset: (r.min + r.max) * 0.5 - *p,
                headquarters: e.headquarters,
            })
            .collect();
        let (visible, hidden) =
            legacy_cull_overlaps(&legacy_projected, &selection, &surface_regions);
        diagnostics.legacy_published = visible
            .iter()
            .flat_map(|i| legacy_projected[*i].0.members.iter().copied())
            .collect();
        diagnostics.legacy_suppressed = hidden
            .iter()
            .flat_map(|i| legacy_projected[*i].0.members.iter().copied())
            .collect();
    }
    if rebuild {
        if let Some(overlaps) = context.overlaps.as_deref_mut() {
            overlaps.publish(
                crate::overview::RepresentationLevel::Tactical,
                projected.iter().map(|(entry, rect, _)| {
                    (
                        crate::operational_ui::LocalInspection::Micro(entry.filter),
                        Rect::from_corners(rect.min, rect.max),
                    )
                }),
            );
        }
        // Panel bounds block pointer input only. Optional labels and neighbouring
        // faces cannot erase an eligible group's representation.
        for (entry, rect, _) in projected.iter() {
            let face = Rect::from_corners(rect.min, rect.max);
            regions
                .projected_units
                .extend(entry.members.iter().map(|&id| (id, face)));
            let stack = LocalStackRegion {
                filter: if formation_view
                    || entry.hq_count > 1 && entry.hq_count == entry.members.len()
                {
                    entry.filter
                } else {
                    StackFilter::local(entry.filter.coordinate, entry.filter.faction)
                },
                members: entry.members.len(),
                headquarters: entry.hq_count,
            };
            if stack.headquarters > 0 {
                regions.hqs.push((rect.min, rect.max));
            }
            regions.stacks.push(stack);
        }
    }
    let panel_hovered = input.blocks_counter_click()
        || surface_hovered
        || context
            .combat
            .as_deref()
            .is_some_and(|battle| battle.contains_pointer(window.cursor_position(), ui));
    // Drawing and picking use the same selection snapshot. Later stable slots
    // break ties even if a click changes the selection in the loop below.
    let primary = selection.selected_unit();
    let hovered = cursor
        .filter(|_| !panel_hovered)
        .and_then(|cursor| projected.hit(cursor, primary));
    let target = hovered
        .and_then(|index| projected.get(index))
        .and_then(|(entry, _, _)| click_target(entry));
    let click = if context.terrain_drafting()
        || front_line_capture
            .as_deref()
            .is_some_and(|capture| capture.blocks_map_pointer())
    {
        clicks.cancel();
        None
    } else {
        gesture.observe(&mut clicks, target)
    };
    let batched = batch.as_deref().is_some_and(|b| b.active);
    if let Some(mut batch) = batch.filter(|b| b.active)
        && let Some(mut images) = images
    {
        let revision = projection.as_deref().map_or(0, |a| a.revision);
        let scale = ui_scale.as_deref().map_or(1., |s| s.0);
        let highlight_revision = highlight.as_deref().map_or(0, |h| h.rebuilds);
        if batch.needs_update(
            revision,
            hovered,
            scale,
            window.scale_factor(),
            selection.units(),
            highlight_revision,
        ) {
            batch.begin(
                revision,
                hovered,
                scale,
                window.scale_factor(),
                selection.units(),
                highlight_revision,
                &mut images,
            );
            for (i, (entry, rect, _)) in projected.iter().enumerate() {
                let accent = entry.accent(&selection, highlight.as_deref());
                batch.push(
                    &mut images,
                    &entry.content,
                    Rect::from_corners(rect.min, rect.max),
                    entry.layer(primary),
                    accent.as_ref(),
                    hovered == Some(i),
                );
            }
        }
    }
    for (
        slot,
        mut content,
        mut node,
        mut visibility,
        mut border,
        mut anchor,
        mut z_index,
        mut layout,
    ) in &mut labels
    {
        let Some((entry, rect, point)) = projected.get(slot.0).filter(|_| !batched) else {
            visibility.set_if_neq(Visibility::Hidden);
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        anchor.set_if_neq(CounterAnchor(Some(*point - rect.min)));
        layout.set_if_neq(CounterLayout(entry.layout.0 && !formation_view));
        z_index.set_if_neq(GlobalZIndex(entry.layer(primary)));
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
        let accent = entry.accent(&selection, highlight.as_deref());
        let accent = accent.as_ref();
        let selected = accent.is_some();
        if !content.same_summary(&entry.content) {
            *content = entry.content.clone();
            content.selected = selected;
        } else if content.selected != selected {
            content.selected = selected;
        }
        if node.left != px(rect.min.x) {
            node.left = px(rect.min.x);
        }
        if node.top != px(rect.min.y) {
            node.top = px(rect.min.y);
        }
        let over = hovered == Some(slot.0);
        border.set_if_neq(BorderColor::all(crate::counter_style::selection_outline(
            accent, over,
        )));
        visibility.set_if_neq(Visibility::Visible);
    }
    if let Some((entry, rect, _)) = hovered.and_then(|i| projected.get(i)) {
        hover.target = Some(entry.filter);
        hover.rect = Some(Rect::from_corners(rect.min, rect.max));
        hover.unit = entry.first(&selection);
        hover.description.clone_from(&entry.description);
        hover.group_summary = entry.headquarters.is_none()
            && (entry.members.len() > 1 || entry.filter.group.is_none());
        if !context.terrain_drafting()
            && !gesture.mouse.as_deref().is_some_and(|mouse| {
                crate::selection::direct_order_pointer(mouse, gesture.keys.as_deref())
            })
        {
            input.capture_counter_pointer(gesture.mouse.as_deref());
        }
        if let Some(click) = click {
            if let Some(overlaps) = context.overlaps.as_deref_mut() {
                overlaps.request(crate::operational_ui::LocalInspection::Micro(entry.filter));
            }
            let formation = entry
                .headquarters
                .and_then(|id| crate::selection::formation_for_hq(&simulation, id));
            let policy = cache.stamp.map(|stamp| stamp.policy).unwrap_or_default();
            if click.click == crate::selection::CounterClick::Double
                && let Some(formation) = formation
                && context.promote_hq(
                    formation,
                    &simulation,
                    policy,
                    &mut selection,
                    &mut inspector,
                    click.modifiers.control,
                )
            {
                // The second HQ click promotes the effective command.
            } else if entry.members.len() == 1 && entry.filter.group.is_some() {
                if let Some(id) = entry.members.first() {
                    context.select_physical_unit(
                        *id,
                        &simulation,
                        policy,
                        &mut selection,
                        &mut inspector,
                        click
                            .modifiers
                            .counter_unit_action(entry.headquarters.is_some()),
                    );
                }
            } else {
                selection.set_selected(Some(entry.filter.coordinate));
                inspector.focus_micro(entry.filter);
                context.activate_inspection();
            }
        }
    }
    if let Some(value) = diagnostics {
        value.into_inner().projection_micros =
            started.elapsed().as_micros() + projection.as_deref().map_or(0, |a| a.elapsed_us);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::{
        FormationId, GameCommand, MovementProfile, OperationalAssignment, SimTick, UnitDutyRole,
        UnitRole,
    };

    fn refresh(cache: &mut MicroStackCache, state: &GameState) {
        cache.refresh_for_test(state);
    }

    #[test]
    fn micro_stack_deferred_rows_keep_browsers_and_hq_faces_live_and_rejoin_tactical() {
        let (mut state, unit, coord) = super::super::tests::presentation_combat_state();
        let faction = state.unit(unit).unwrap().faction();
        let mut cache = MicroStackCache::default();
        let policy = CombatVisibilityPolicy::default();
        cache.refresh_for_view(&state, policy, &BTreeSet::new(), true, false);
        assert!(cache.deferred.contains(&(coord, faction)));
        assert!(cache.entries.is_empty());
        let hq = UnitId::new(99009);
        state
            .insert_unit(Unit::new_with_role(
                hq,
                faction,
                "HQ",
                coord,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        cache.refresh_for_view(&state, policy, &BTreeSet::from([hq]), true, false);
        assert!(!cache.deferred.contains(&(coord, faction)));
        assert!(!cache.deferred.is_empty());
        let mut full = MicroStackCache::default();
        refresh(&mut full, &state);
        assert_eq!(cache.facts, full.facts);
        for row in &full.entries {
            assert_eq!(cache.members(row.filter), full.members(row.filter));
            assert_eq!(
                cache.access_label(row.filter),
                full.access_label(row.filter)
            );
        }
        for isolated in [false, true] {
            let visible = |entry: &LocalEntry| entry.eligible_face(true, isolated).cloned();
            assert_eq!(
                cache.entries.iter().filter_map(visible).collect::<Vec<_>>(),
                full.entries.iter().filter_map(visible).collect::<Vec<_>>()
            );
        }
        let generation = cache.content_generation;
        cache.refresh_for_view(&state, policy, &BTreeSet::new(), false, true);
        assert_eq!(cache.last_source_visits, 0);
        assert!(cache.deferred.is_empty());
        assert_eq!(cache.entries, full.entries);
        assert_eq!(cache.groups, full.groups);
        assert_eq!(cache.content_generation, generation + 1);
        cache.refresh_for_view(&state, policy, &BTreeSet::new(), false, true);
        assert_eq!(cache.content_generation, generation + 1);
    }

    #[test]
    fn micro_stack_combat_activity_counts_only_actual_active_participants() {
        let (mut state, defender, target) = super::super::tests::presentation_combat_state();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        for (key, group) in &cache.groups {
            if key.headquarters.is_none() {
                assert_eq!(group.echelon, (group.units.len() == 1).then_some("II"));
            }
        }
        assert!(
            cache
                .groups
                .keys()
                .all(|key| key.activity == Activity::Holding)
        );
        state.apply_command(&super::super::tests::defeating_attack(target));
        let before = state.clone();
        refresh(&mut cache, &state);
        let attacking = cache
            .groups
            .iter()
            .filter(|(key, _)| key.activity == Activity::Attacking)
            .map(|(_, group)| group.units.len())
            .sum::<usize>();
        let defending = cache
            .groups
            .iter()
            .filter(|(key, _)| key.activity == Activity::Defending)
            .map(|(_, group)| group.units.len())
            .sum::<usize>();
        let combat = state
            .engagement_for_unit(defender)
            .and_then(|id| state.combat(id))
            .unwrap();
        assert_eq!(
            attacking,
            combat
                .attackers()
                .filter(|p| p.state() == ParticipantState::Active)
                .count()
        );
        assert_eq!(
            defending,
            combat
                .defenders()
                .filter(|p| p.state() == ParticipantState::Active)
                .count()
        );
        assert_eq!(
            cache
                .groups
                .values()
                .map(|group| group.units.len())
                .sum::<usize>(),
            6
        );
        assert_eq!(
            cache
                .groups
                .values()
                .map(|group| group.battle_reserves)
                .sum::<usize>(),
            combat
                .participants()
                .filter(|p| p.state() == ParticipantState::Reserve)
                .count()
        );
        assert_eq!(state, before);
        // Historical combat records must never keep a routed or removed unit
        // labelled as an active defender.
        for _ in 0..200 {
            state.advance_ticks(1);
        }
        refresh(&mut cache, &state);
        for (id, fact) in &cache.facts {
            let unit = state.unit(*id).unwrap();
            assert!(unit.is_on_map());
            if unit.disposition() == UnitDisposition::Routed {
                assert_eq!(fact.key.activity, Activity::Routed);
            }
        }
    }

    #[test]
    fn micro_stack_reserve_promotion_expands_incomplete_focused_unit_invalidations() {
        use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};
        let target = MicroHexCoord::new(0, 0);
        let neighbors = target.checked_neighbours().unwrap();
        let mut map = MicroHexMap::new();
        for coordinate in std::iter::once(target).chain(neighbors) {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for id in 1..=7 {
            let origin = if [1, 2, 3, 7].contains(&id) {
                neighbors[0]
            } else {
                neighbors[3]
            };
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("A{id}"),
                    origin,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        for id in 100..=103 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideB,
                    format!("D{id}"),
                    target,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        // Produce a wounded but still attack-eligible participant through real
        // combat, without mutating simulation internals or changing the rules.
        state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: vec![UnitId::new(1)],
            target,
        });
        let first = state.engagement_for_unit(UnitId::new(1)).unwrap();
        for _ in 0..100 {
            if state.unit(UnitId::new(1)).unwrap().organisation().value() <= 45 {
                break;
            }
            state.advance_ticks(1);
        }
        state.apply_command(&GameCommand::CancelCombat { combat_id: first });
        let result = state.apply_command(&GameCommand::IssueAttackOrder {
            attacker_ids: (1..=7).map(UnitId::new).collect(),
            target,
        });
        let ech_sim::CommandResult::AttackOrder(result) = result else {
            panic!("attack result");
        };
        assert_eq!(result.accepted_reserve, vec![UnitId::new(7)]);
        let combat_id = result.combat_id.unwrap();
        let mut focused = MicroStackCache::default();
        refresh(&mut focused, &state);
        assert!(focused.facts[&UnitId::new(7)].battle_reserve);
        let mut promoted = false;
        for _ in 0..400 {
            let outcome = state.advance_one_tick_detailed();
            let changed = outcome
                .changed_units()
                .iter()
                .copied()
                .collect::<BTreeSet<_>>();
            focused.refresh(&state, CombatVisibilityPolicy::default(), &changed, true);
            let mut full = MicroStackCache::default();
            refresh(&mut full, &state);
            assert_eq!(focused.facts, full.facts);
            assert_eq!(focused.groups, full.groups);
            if state
                .combat(combat_id)
                .unwrap()
                .attackers()
                .any(|p| p.unit_id() == UnitId::new(7) && p.state() == ParticipantState::Active)
            {
                assert!(!changed.is_empty());
                assert!(
                    !changed.contains(&UnitId::new(7)),
                    "promotion must exercise the incomplete focused change list"
                );
                assert_eq!(
                    focused.facts[&UnitId::new(7)].key.activity,
                    Activity::Attacking
                );
                assert!(!focused.facts[&UnitId::new(7)].battle_reserve);
                promoted = true;
                break;
            }
        }
        assert!(
            promoted,
            "the actual pulse should promote the reserve after the wounded attacker routes"
        );
    }

    #[test]
    fn micro_stack_arrival_uses_one_authoritative_cell_and_refreshes_focused_ids() {
        let (mut state, _, _) = super::super::tests::presentation_combat_state();
        let unit = UnitId::new(1);
        let origin = state.unit(unit).unwrap().position();
        let destination = MicroHexCoord::new(-1, 1);
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: unit,
            destination,
        });
        cache.refresh(
            &state,
            CombatVisibilityPolicy::default(),
            &BTreeSet::from([unit]),
            true,
        );
        assert_eq!(cache.visited, 1);
        assert_eq!(cache.facts[&unit].key.coordinate, origin);
        assert_eq!(cache.facts[&unit].key.activity, Activity::Moving);
        let mut fresh = MicroStackCache::default();
        refresh(&mut fresh, &state);
        assert_eq!(cache.entries, fresh.entries);
        let mut arrived = false;
        for _ in 0..100 {
            let outcome = state.advance_one_tick_detailed();
            cache.refresh(
                &state,
                CombatVisibilityPolicy::default(),
                &outcome.changed_units().iter().copied().collect(),
                true,
            );
            let mut fresh = MicroStackCache::default();
            refresh(&mut fresh, &state);
            assert_eq!(cache.entries, fresh.entries);
            let at = state.unit(unit).unwrap().position();
            assert_eq!(cache.facts[&unit].key.coordinate, at);
            assert_eq!(
                cache
                    .groups
                    .values()
                    .filter(|group| group.units.contains(&unit))
                    .count(),
                1
            );
            if at == destination {
                arrived = true;
                break;
            }
        }
        assert!(arrived);
        assert_eq!(cache.facts[&unit].key.activity, Activity::Holding);
    }

    #[test]
    fn micro_stack_real_occupancy_groups_shared_battalions_without_creating_hqs() {
        let (mut state, _, _) = super::super::tests::presentation_combat_state();
        let coord = state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .find(|coord| state.occupants_at(*coord).is_empty())
            .unwrap();
        let ids = [UnitId::new(91), UnitId::new(92)];
        for id in ids {
            state
                .insert_unit(Unit::new(
                    id,
                    FactionId::SideA,
                    "Shared Battalion",
                    coord,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        let before = state.clone();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        let entries = cache
            .entries
            .iter()
            .filter(|e| e.filter.coordinate == coord)
            .collect::<Vec<_>>();
        let represented = entries
            .iter()
            .flat_map(|e| e.members.iter().copied())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            represented,
            state.occupants_at(coord).iter().copied().collect()
        );
        assert!(entries.iter().any(|e| e.members.len() >= 2));
        assert!(entries.iter().all(|e| e.headquarters.is_none()));
        let entry = entries
            .iter()
            .find(|e| e.members.contains(&ids[0]))
            .unwrap();
        let mut selection = MapSelection::default();
        let mut inspector = crate::operational_ui::InspectorState::default();
        inspect_counter(entry, &mut selection, &mut inspector, false);
        assert_eq!(selection.selected(), Some(coord));
        assert!(selection.units().is_empty());
        assert_eq!(
            inspector.focus(),
            crate::operational_ui::InspectorFocus::Local
        );
        assert_eq!(state, before);
    }

    #[test]
    fn micro_stack_hq_visibility_removal_and_idle_projection_are_read_only() {
        let (mut state, _, _) = super::super::tests::presentation_combat_state();
        let hq = Unit::new_with_role(
            UnitId::new(90),
            FactionId::SideA,
            "HQ",
            MicroHexCoord::new(-1, 1),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        );
        state.insert_unit(hq).unwrap();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        let hqs = cache
            .groups
            .iter()
            .filter(|(key, _)| key.profile == CounterSymbol::Headquarters)
            .map(|(_, group)| group.units.len())
            .sum::<usize>();
        assert_eq!(hqs, 1);
        assert_eq!(
            cache
                .groups
                .iter()
                .filter(|(key, _)| key.profile == CounterSymbol::Infantry)
                .map(|(_, group)| group.units.len())
                .sum::<usize>(),
            6
        );
        let before = state.clone();
        let generation = cache.content_generation;
        let entries = cache.entries.clone();
        for _ in 0..20 {
            cache.refresh(
                &state,
                CombatVisibilityPolicy::default(),
                &BTreeSet::new(),
                false,
            );
            assert_eq!(cache.visited, 0);
            assert_eq!(cache.last_source_visits, 0);
            assert_eq!(cache.content_generation, generation);
            assert_eq!(cache.entries, entries);
        }
        assert_eq!(state, before);
        cache.refresh(
            &state,
            CombatVisibilityPolicy::for_factions(true, false),
            &BTreeSet::new(),
            false,
        );
        assert!(
            cache
                .groups
                .keys()
                .all(|key| key.faction == FactionId::SideA)
        );
        let mut remaining = GameState::new(state.map().clone());
        for unit in state.units().filter(|unit| unit.id() != UnitId::new(1)) {
            remaining.insert_unit(unit.clone()).unwrap();
        }
        cache.refresh(
            &remaining,
            CombatVisibilityPolicy::for_factions(true, false),
            &BTreeSet::new(),
            true,
        );
        assert!(!cache.facts.contains_key(&UnitId::new(1)));
    }

    #[test]
    fn micro_stack_effective_membership_and_expiry_never_duplicate_physical_units() {
        let mut state = SimulationResource::provisional().state().clone();
        let regiment = FormationId::new(112);
        let mut definition = state.oob().definition().clone();
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 999,
                assignee: regiment,
                operational_parent: FormationId::new(110),
                effective_tick: SimTick::ZERO,
                expiry_tick: Some(SimTick::new(2)),
                sequence: 999,
            });
        state.install_order_of_battle(definition).unwrap();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        let count = cache.facts.len();
        let result = state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner: FormationId::new(110),
            formation: regiment,
            designated: true,
        });
        assert!(
            matches!(
                result,
                ech_sim::CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(
                    _
                ))
            ),
            "{result:?}"
        );
        refresh(&mut cache, &state);
        assert_eq!(cache.facts.len(), count);
        assert!(
            cache
                .groups
                .values()
                .any(|group| group.operational_reserves > 0)
        );
        for (id, fact) in &cache.facts {
            assert_eq!(
                fact.operational_reserve,
                state.unit_duty(*id).unwrap().role == UnitDutyRole::Reserve
            );
        }
        state.advance_ticks(3);
        refresh(&mut cache, &state);
        assert_eq!(cache.facts.len(), count);
        assert_eq!(
            cache
                .groups
                .values()
                .map(|group| group.units.len())
                .sum::<usize>(),
            count
        );
    }

    fn fixture_groups(coordinate: MicroHexCoord) -> Vec<(GroupKey, Group)> {
        [
            Activity::Holding,
            Activity::Moving,
            Activity::Defending,
            Activity::Withdrawing,
            Activity::Routed,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, activity)| {
            (
                GroupKey {
                    coordinate,
                    faction: FactionId::SideA,
                    profile: CounterSymbol::Infantry,
                    activity,
                    headquarters: None,
                },
                Group {
                    units: BTreeSet::from([UnitId::new(index as u32 + 1)]),
                    text: "1".to_owned(),
                    ..default()
                },
            )
        })
        .collect()
    }

    #[test]
    fn micro_stack_actual_shared_hqs_and_battalions_have_one_bounded_partition() {
        for faction in [FactionId::SideA, FactionId::SideB] {
            for (hq_count, bn_count) in [(1, 1), (1, 3), (2, 2), (3, 1)] {
                let simulation = SimulationResource::provisional();
                let mut state = GameState::new(simulation.state().map().clone());
                let coordinate = MicroHexCoord::new(-1, -1);
                let hqs = (0..hq_count)
                    .map(|n| UnitId::new(90001 + n))
                    .collect::<Vec<_>>();
                let bns = (0..bn_count)
                    .map(|n| UnitId::new(90101 + n))
                    .collect::<Vec<_>>();
                for &id in &hqs {
                    state
                        .insert_unit(Unit::new_with_role(
                            id,
                            faction,
                            "Physical fixture HQ",
                            coordinate,
                            MovementProfile::ProvisionalGround,
                            UnitRole::Headquarters,
                        ))
                        .unwrap();
                }
                for &id in &bns {
                    state
                        .insert_unit(Unit::new(
                            id,
                            faction,
                            "Fixture Battalion",
                            coordinate,
                            MovementProfile::ProvisionalGround,
                        ))
                        .unwrap();
                }
                if bn_count == 3 {
                    let neighbours = coordinate.checked_neighbours().unwrap();
                    state
                        .insert_unit(Unit::new(
                            UnitId::new(90200),
                            faction.opposite(),
                            "Fixture defender",
                            neighbours[0],
                            MovementProfile::ProvisionalGround,
                        ))
                        .unwrap();
                    state.apply_command(&GameCommand::IssueAttackOrder {
                        attacker_ids: vec![bns[0]],
                        target: neighbours[0],
                    });
                    state.apply_command(&GameCommand::ReplaceMovementPlan {
                        unit_id: bns[1],
                        destination: neighbours[3],
                    });
                }
                let before = state.clone();
                let mut cache = MicroStackCache::default();
                refresh(&mut cache, &state);
                let entries = cache
                    .entries
                    .iter()
                    .filter(|entry| {
                        entry.filter.coordinate == coordinate && entry.filter.faction == faction
                    })
                    .collect::<Vec<_>>();
                // One local face in tactical, the exact physical HQ row in
                // operational. Both are presentations of the same cached facts.
                let tactical = entries
                    .iter()
                    .filter_map(|e| e.face(false))
                    .collect::<Vec<_>>();
                assert_eq!(tactical.len(), 1);
                let stack = tactical[0];
                assert_eq!(stack.filter, StackFilter::local(coordinate, faction));
                assert_eq!(stack.hq_count, hqs.len());
                assert_eq!(stack.filter.headquarters_candidates(&state), hqs);
                assert_eq!(stack.content.count, (hqs.len() + bns.len()).to_string());
                assert_eq!(
                    stack.members,
                    cache.members(stack.filter).into_iter().collect()
                );
                assert_eq!(stack.members.len(), hqs.len() + bns.len());
                assert!(stack.content.bars.is_some());
                assert_eq!(stack.content.echelon, None);
                let operational = entries
                    .iter()
                    .filter_map(|e| e.face(true))
                    .collect::<Vec<_>>();
                assert_eq!(operational.len(), 1);
                assert_eq!(operational[0].members, hqs.iter().copied().collect());
                assert!(
                    entries
                        .iter()
                        .all(|row| row.eligible_face(true, true).is_none())
                );
                assert!(entries[1].filter.headquarters_candidates(&state).is_empty());
                assert_eq!(entries.len(), if bn_count == 3 { 3 } else { 2 });
                if hq_count > 1 {
                    assert_eq!(entries[0].content.count, format!("{hq_count} HQ"));
                }
                assert_eq!(cache.members(entries[0].filter), hqs);
                assert_eq!(
                    cache.access_label(StackFilter::local(coordinate, faction)),
                    format!("Whole hex: {bn_count} BN / {hq_count} HQ")
                );
                assert_ne!(
                    cache.access_label(entries[0].filter),
                    cache.access_label(entries[1].filter)
                );
                if hq_count > 1 {
                    assert_eq!(
                        cache.access_label(entries[0].filter),
                        format!("{hq_count} physical HQs")
                    );
                }
                if bn_count == 3 {
                    assert_eq!(cache.facts[&bns[0]].key.activity, Activity::Attacking);
                    assert_eq!(cache.facts[&bns[1]].key.activity, Activity::Moving);
                    assert_eq!(cache.facts[&bns[2]].key.activity, Activity::Holding);
                    assert_eq!(entries[2].content.count, "2B/2R");
                    assert_eq!(entries[2].members, BTreeSet::from([bns[1], bns[2]]));
                } else {
                    assert_eq!(cache.members(entries[1].filter), bns);
                }
                assert_eq!(
                    entries
                        .iter()
                        .flat_map(|entry| entry.members.iter().copied())
                        .collect::<BTreeSet<_>>(),
                    state.occupants_at(coordinate).iter().copied().collect()
                );
                let anchor = Vec2::new(500., 400.);
                let rects = entries
                    .iter()
                    .map(|entry| entry_rect(anchor, entry, Vec2::splat(1000.)).unwrap())
                    .collect::<Vec<_>>();
                assert!(rects.windows(2).all(|pair| !pair[0].overlaps(pair[1])));
                assert_eq!(
                    rects.last().unwrap().max.y - rects[0].min.y,
                    if bn_count == 3 { 64. } else { 42. }
                );
                let generation = cache.content_generation;
                for _ in 0..20 {
                    cache.refresh(
                        &state,
                        CombatVisibilityPolicy::default(),
                        &BTreeSet::new(),
                        false,
                    );
                    assert_eq!(cache.last_source_visits, 0);
                }
                assert_eq!(cache.content_generation, generation);
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn micro_stack_faction_and_neighbour_keys_never_change_each_others_layout() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let groups = fixture_groups(coordinate);
        let mut entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        let original = entries.clone();
        let mut others = original.clone();
        for entry in &mut others {
            entry.filter.faction = FactionId::SideB;
        }
        entries.extend(others);
        let mut neighbour = group_entry(groups[0].0, &groups[0].1, 0);
        neighbour.filter.coordinate = MicroHexCoord::new(-6, -2);
        entries.push(neighbour);
        centre_local_entries(&mut entries);
        assert_eq!(&entries[..original.len()], original.as_slice());
        assert_eq!(entries.last().unwrap().offset, Vec2::ZERO);
        assert!(!entries.last().unwrap().layout.0);
        let anchor = Vec2::new(500., 400.);
        let rects = original
            .iter()
            .map(|entry| entry_rect(anchor, entry, Vec2::splat(1000.)).unwrap())
            .collect::<Vec<_>>();
        assert!(rects.windows(2).all(|pair| !pair[0].overlaps(pair[1])));
        assert!(rects.last().unwrap().max.y - rects[0].min.y <= 64.);
    }

    #[test]
    fn micro_stack_primary_selection_wins_overlapping_hq_without_moving_either() {
        let unit_position = MicroHexCoord::new(-7, -2);
        let hq_position = MicroHexCoord::new(-6, -2);
        let mut state = GameState::new(SimulationResource::provisional().state().map().clone());
        let primary = UnitId::new(1);
        let post = UnitId::new(2);
        state
            .insert_unit(Unit::new(
                primary,
                FactionId::SideA,
                "Battalion",
                unit_position,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
            .insert_unit(Unit::new_with_role(
                post,
                FactionId::SideA,
                "Headquarters",
                hq_position,
                MovementProfile::ProvisionalGround,
                UnitRole::Headquarters,
            ))
            .unwrap();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        let unit = cache
            .entries
            .iter()
            .find(|e| e.members.contains(&primary))
            .unwrap();
        let hq = cache
            .entries
            .iter()
            .find(|e| e.members.contains(&post))
            .unwrap();
        assert!(unit.eligible_face(true, true).is_none());
        assert_eq!(
            hq.eligible_face(true, true).unwrap().headquarters,
            Some(post)
        );
        assert_eq!(unit.face(false).unwrap().members.len(), 1);
        assert_eq!(hq.face(false).unwrap().members.len(), 1);
        let view = Vec2::splat(600.);
        let anchors = [Vec2::splat(200.), Vec2::new(223., 208.)];
        let faces = [unit, hq];
        let regions = || [0, 1].map(|i| entry_rect(anchors[i], faces[i], view).unwrap());
        let before = regions();
        let cursor = Vec2::new(214., 205.);
        assert!(before.iter().all(|rect| contains(*rect, cursor)));
        let source = [unit.clone(), hq.clone()];
        let rows = [0, 1].map(|i| (i, before[i], anchors[i]));
        let projected = ProjectedFaces {
            source: &source,
            rows: &rows,
            formations: false,
        };
        let hit = |selected| {
            projected
                .hit(cursor, selected)
                .and_then(|i| projected.get(i))
                .map(|(entry, _, _)| entry.filter.coordinate)
        };
        assert!(hq.layer(None) > unit.layer(None));
        assert!(unit.layer(Some(primary)) > hq.layer(Some(primary)));
        assert!(
            unit.layer(Some(primary)) < 15,
            "overlap chooser stays accessible"
        );
        assert_eq!(hit(None), Some(hq_position));
        assert_eq!(hit(Some(primary)), Some(unit_position));
        assert_eq!(hit(Some(post)), Some(hq_position));
        assert_eq!(regions(), before);
    }

    #[test]
    fn micro_stack_local_overflow_keeps_stable_order_and_selection_discoverable() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let groups = fixture_groups(coordinate);
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        assert_eq!(entries.len(), MAX_COMBAT_ROWS + 1);
        assert_eq!(entries[0].filter.group.unwrap().activity, Activity::Routed);
        assert_eq!(
            entries[1].filter.group.unwrap().activity,
            Activity::Withdrawing
        );
        assert_eq!(entries[2].content.count, "3B/3R");
        assert!(entries[2].filter.group.is_none());
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        assert!(!entries[0].selected(&selection));
        assert!(entries[2].selected(&selection));
        let before = entries.clone();
        let mut inspector = crate::operational_ui::InspectorState::default();
        inspect_counter(&entries[2], &mut selection, &mut inspector, false);
        assert_eq!(
            inspector.local_inspection(),
            Some(crate::operational_ui::LocalInspection::Micro(
                entries[2].filter
            ))
        );
        assert_eq!(
            inspector.focus(),
            crate::operational_ui::InspectorFocus::Local
        );
        assert_eq!(selection.selected_unit(), Some(UnitId::new(1)));
        assert_eq!(entries, before, "selection cannot reorder counter rows");
        assert_eq!(
            entries
                .iter()
                .flat_map(|entry| entry.members.iter())
                .copied()
                .collect::<BTreeSet<_>>(),
            (1..=5).map(UnitId::new).collect()
        );
        let cache = MicroStackCache {
            groups: groups.into_iter().collect(),
            ..default()
        };
        assert_eq!(
            cache.members(entries[2].filter),
            (1..=5).map(UnitId::new).collect::<Vec<_>>()
        );
    }

    #[test]
    fn micro_stack_rect_keeps_geographical_offset_and_culls_without_clamping() {
        let groups = fixture_groups(MicroHexCoord::new(-7, -2));
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        let viewport = Vec2::new(1366.0, 768.0);
        let anchor = Vec2::new(600.0, 300.0);
        let rect = entry_rect(anchor, &entries[0], viewport).unwrap();
        let pan = Vec2::new(81.0, -50.0);
        let panned = entry_rect(anchor + pan, &entries[0], viewport).unwrap();
        assert_eq!(panned.min - rect.min, pan);
        assert_eq!(rect, entry_rect(anchor, &entries[0], viewport).unwrap());
        assert_eq!(
            rect,
            entry_rect(anchor, &entries[0], viewport * 1.5).unwrap()
        );
        assert!(entry_rect(Vec2::new(-1.0, 300.0), &entries[0], viewport).is_none());
        assert!(entry_rect(Vec2::splat(f32::NAN), &entries[0], viewport).is_none());
        assert!(
            entry_rect(Vec2::new(1.0, 300.0), &entries[0], viewport).is_some(),
            "partially visible faces are retained without clamping"
        );
    }

    #[test]
    fn micro_stack_physical_hq_labels_and_hit_rects_follow_the_represented_formation() {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let before = state.clone();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, state);
        let mut seen = BTreeSet::new();
        for entry in cache
            .entries
            .iter()
            .filter(|entry| entry.headquarters.is_some())
        {
            let id = entry.headquarters.unwrap();
            let formation = state.oob().hq_formation_for_unit(id).unwrap();
            assert!(seen.insert(id));
            assert_eq!(
                entry.content.count,
                super::super::physical_hq_label(Some(formation.kind()))
            );
            assert_eq!(
                entry.content.echelon,
                super::super::formation_echelon_marker(formation.kind())
            );
            assert!(entry.content.bars.is_none());
            assert!(entry.description.contains(formation.technical_label()));
            let anchor = Vec2::new(600., 400.);
            let rect = entry_rect(anchor, entry, Vec2::new(1400., 1000.)).unwrap();
            assert_eq!(rect.max - rect.min, crate::counter_style::HQ_SIZE);
            assert!(contains(
                rect,
                rect.min + crate::counter_style::HQ_SIZE - Vec2::ONE
            ));
            assert!(!contains(rect, rect.max + Vec2::ONE));
            assert_eq!(entry.members, BTreeSet::from([id]));
        }
        assert_eq!(
            seen.len(),
            state
                .units()
                .filter(|u| u.is_on_map() && u.role() == UnitRole::Headquarters)
                .count()
        );
        assert!(!seen.is_empty());
        assert_eq!(state, &before);
    }

    #[test]
    fn micro_stack_group_hover_uses_cached_group_readiness_and_effective_parents() {
        let (state, _, _) = super::super::tests::presentation_combat_state();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        let group = cache
            .entries
            .iter()
            .find(|entry| entry.members.len() == 4)
            .unwrap();
        assert!(
            group
                .description
                .starts_with("Local infantry | 4 battalions")
        );
        assert!(group.description.contains("Activity: - Holding"));
        assert!(
            group
                .description
                .contains("Group STR 100.00% | ORG 100.00%")
        );
        assert!(group.description.contains("Effective parent:"));
        assert!(!group.description.contains("A-1"));
        let before = cache.entries.clone();
        cache.refresh(
            &state,
            CombatVisibilityPolicy::default(),
            &BTreeSet::new(),
            false,
        );
        assert_eq!(cache.visited, 0);
        assert_eq!(cache.entries, before);

        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let by_parent = state
            .units()
            .filter(|u| u.faction() == FactionId::SideA && u.role() == UnitRole::Battalion)
            .filter_map(|unit| {
                state
                    .oob()
                    .battalion_formation_for_unit(unit.id())
                    .and_then(|f| {
                        state
                            .oob()
                            .effective_parent(f.id(), state.clock().elapsed())
                    })
                    .map(|parent| (parent.id(), unit.id()))
            })
            .collect::<BTreeMap<_, _>>();
        let members = by_parent.values().copied().take(2).collect::<BTreeSet<_>>();
        assert_eq!(members.len(), 2);
        let mixed = cached_combat_description(
            state,
            &members,
            MicroHexCoord::new(-1, 0),
            FactionId::SideA,
            "infantry",
            "1 - Holding, 1 R Routed",
            Some((9876, 5432)),
        );
        assert!(mixed.contains("Group STR 98.76% | ORG 54.32%"));
        assert!(mixed.contains("Multiple effective parents; browse members"));
        assert!(!mixed.contains("Effective parent:"));
    }

    #[test]
    fn specialised_micro_stack_preserves_homogeneous_faces_and_marks_mixed_members() {
        let sim = SimulationResource::provisional();
        for kind in ech_sim::BattalionType::ALL {
            let symbol = CounterSymbol::from(kind);
            let make = |id, activity, profile| {
                let key = GroupKey {
                    coordinate: MicroHexCoord::new(-2, -5),
                    faction: FactionId::SideA,
                    profile,
                    activity,
                    headquarters: None,
                };
                let group = Group {
                    units: BTreeSet::from([UnitId::new(id)]),
                    ..default()
                };
                group_entry(key, &group, 0)
            };
            for other in [symbol, CounterSymbol::Infantry, CounterSymbol::LightArmour] {
                let mut rows = [
                    make(1001, Activity::Holding, symbol),
                    make(1002, Activity::Defending, other),
                ];
                collapse_tactical_block(&mut rows, sim.state());
                let face = rows[0].face(false).unwrap();
                assert_eq!(
                    face.content.symbol,
                    if symbol == other {
                        symbol
                    } else {
                        CounterSymbol::Mixed
                    }
                );
                assert_eq!(face.members.len(), 2);
                assert!(rows[1].face(false).is_none());
            }
        }
    }

    #[test]
    fn micro_stack_primary_activity_is_an_exclusive_partition() {
        let fallback = Some((
            OrderStatus::Moving,
            MovementPlanSource::Fallback {
                plan_id: ech_sim::FallbackPlanId(1),
            },
        ));
        assert_eq!(
            primary_activity(UnitDisposition::Routed, fallback, Some(false)),
            Activity::Routed
        );
        assert_eq!(
            primary_activity(UnitDisposition::Active, fallback, Some(false)),
            Activity::Withdrawing
        );
        // Two infantry activities and an armour group share the same hex.
        let coordinate = MicroHexCoord::new(-2, -5);
        let groups = [
            (
                CounterSymbol::Infantry,
                Activity::Defending,
                vec![1, 2, 3, 4],
            ),
            (CounterSymbol::LightArmour, Activity::Defending, vec![5, 6]),
            (CounterSymbol::Infantry, Activity::Withdrawing, vec![7]),
        ]
        .into_iter()
        .map(|(profile, activity, ids)| {
            let units = ids.into_iter().map(UnitId::new).collect::<BTreeSet<_>>();
            (
                GroupKey {
                    coordinate,
                    faction: FactionId::SideA,
                    profile,
                    activity,
                    headquarters: None,
                },
                Group {
                    text: units.len().to_string(),
                    units,
                    ..default()
                },
            )
        })
        .collect::<Vec<_>>();
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.members.len())
                .sum::<usize>(),
            7
        );
        assert_eq!(
            entries
                .iter()
                .flat_map(|entry| entry.members.iter().copied())
                .collect::<BTreeSet<_>>()
                .len(),
            7
        );
        assert_eq!(
            entries
                .iter()
                .find(|entry| entry.content.symbol == CounterSymbol::LightArmour)
                .unwrap()
                .content
                .count,
            "2B/1R"
        );
        assert_eq!(
            entries
                .iter()
                .find(|entry| entry.content.activity == "<")
                .unwrap()
                .members,
            BTreeSet::from([UnitId::new(7)])
        );
    }

    #[test]
    fn physical_hq_double_click_survives_activity_and_retained_slot_regrouping() {
        let id = UnitId::new(90);
        let make = |activity, slot| {
            let key = GroupKey {
                coordinate: MicroHexCoord::new(-7, -2),
                faction: FactionId::SideA,
                profile: CounterSymbol::Headquarters,
                activity,
                headquarters: Some(id),
            };
            group_entry(
                key,
                &Group {
                    units: BTreeSet::from([id]),
                    ..default()
                },
                slot,
            )
        };
        let before = make(Activity::Holding, 0);
        let regrouped = make(Activity::Moving, 7);
        assert_ne!(before.filter, regrouped.filter);
        assert_eq!(click_target(&before), click_target(&regrouped));
        let mut clicks = crate::selection::CounterClickTracker::default();
        let mut mouse = ButtonInput::<MouseButton>::default();
        for (index, expected) in [
            crate::selection::CounterClick::Single,
            crate::selection::CounterClick::Double,
        ]
        .into_iter()
        .enumerate()
        {
            mouse.clear();
            mouse.press(MouseButton::Left);
            assert_eq!(
                clicks.observe(
                    &mouse,
                    click_target(&before),
                    Some(Vec2::ZERO),
                    index as f64 * 0.1
                ),
                None
            );
            mouse.clear();
            mouse.release(MouseButton::Left);
            assert_eq!(
                clicks.observe(
                    &mouse,
                    click_target(&regrouped),
                    Some(Vec2::ZERO),
                    index as f64 * 0.1 + 0.02
                ),
                Some(expected)
            );
        }
    }

    #[test]
    fn micro_stack_singletons_select_stable_identity_without_expanding_groups() {
        let groups = fixture_groups(MicroHexCoord::new(-7, -2));
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        let mut selection = MapSelection::default();
        let mut inspector = crate::operational_ui::InspectorState::default();
        inspect_counter(&entries[0], &mut selection, &mut inspector, false);
        assert_eq!(selection.selected_unit(), Some(UnitId::new(5)));
        assert_eq!(
            inspector.focus(),
            crate::operational_ui::InspectorFocus::Unit
        );
        inspect_counter(&entries[1], &mut selection, &mut inspector, true);
        assert!(selection.units().contains(UnitId::new(4)));
        assert!(selection.units().contains(UnitId::new(5)));
    }

    #[test]
    fn micro_stack_physical_hqs_keep_unique_ids_outside_collapsed_combat_rows() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let mut groups = fixture_groups(coordinate);
        for (id, activity) in [(90, Activity::Holding), (91, Activity::Moving)] {
            groups.push((
                GroupKey {
                    coordinate,
                    faction: FactionId::SideA,
                    profile: CounterSymbol::Headquarters,
                    activity,
                    headquarters: Some(UnitId::new(id)),
                },
                Group {
                    units: BTreeSet::from([UnitId::new(id)]),
                    text: "1".to_owned(),
                    ..default()
                },
            ));
        }
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        assert_eq!(entries.len(), 3);
        let hqs = entries
            .iter()
            .filter(|entry| entry.content.symbol == CounterSymbol::Headquarters)
            .collect::<Vec<_>>();
        assert_eq!(
            hqs[0].members,
            BTreeSet::from([UnitId::new(90), UnitId::new(91)])
        );
        assert!(
            hqs.iter()
                .all(|entry| entry.headquarters.is_none() && entry.content.bars.is_none())
        );
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        inspect_counter(
            hqs[0],
            &mut selection,
            &mut crate::operational_ui::InspectorState::default(),
            true,
        );
        assert_eq!(selection.selected_unit(), Some(UnitId::new(1)));
        assert_eq!(
            selection.units().len(),
            1,
            "HQ multiplicity row is explicit browsing, never an arbitrary HQ selection"
        );
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.content.symbol != CounterSymbol::Headquarters)
                .map(|entry| entry.members.len())
                .sum::<usize>(),
            5
        );
        assert_eq!(entries[0].content.count, "2 HQ");
        assert_eq!(entries[2].content.count, "4B/4R");
        let cache = MicroStackCache {
            groups: groups.into_iter().collect(),
            ..default()
        };
        assert_eq!(
            cache.members(entries[0].filter),
            vec![UnitId::new(90), UnitId::new(91)]
        );
    }

    #[test]
    fn micro_stack_macro_visibility_hides_retained_widgets_without_mutating_authority() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut app = App::new();
        app.insert_resource(simulation);
        app.init_resource::<MicroStackCache>();
        app.init_resource::<MicroCounterHover>();
        app.init_resource::<MicroCounterRegions>();
        app.init_resource::<crate::ui_theme::UiInputCapture>();
        app.init_resource::<crate::ui_theme::OperationalUiTheme>();
        app.init_resource::<MapSelection>();
        app.init_resource::<crate::operational_ui::InspectorState>();
        app.init_resource::<crate::combat::CombatPanelState>();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.insert_resource(crate::overview::Overview {
            enabled: true,
            ..default()
        });
        let label = app
            .world_mut()
            .spawn((
                CounterIdentityLabel(0),
                CounterContent::default(),
                CounterLayout::default(),
                CounterAnchor::default(),
                GlobalZIndex(8),
                Node::default(),
                Visibility::Visible,
                BorderColor::default(),
            ))
            .id();
        app.add_systems(Update, project_counters);
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(label),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(app.world().resource::<MapSelection>().units().is_empty());
    }

    #[test]
    fn micro_stack_withdrawal_requires_actual_fallback_movement() {
        assert_eq!(
            movement_activity(OrderStatus::Moving, MovementPlanSource::Direct),
            Activity::Moving
        );
        assert_eq!(
            movement_activity(
                OrderStatus::Moving,
                MovementPlanSource::Fallback {
                    plan_id: ech_sim::FallbackPlanId(1)
                }
            ),
            Activity::Withdrawing
        );
        assert_eq!(
            movement_activity(
                OrderStatus::Blocked,
                MovementPlanSource::Fallback {
                    plan_id: ech_sim::FallbackPlanId(1)
                }
            ),
            Activity::Blocked
        );
    }

    #[test]
    fn micro_stack_click_rejects_camera_drags_and_release_only_input() {
        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Left);
        assert!(counter_click_allowed(&mouse));
        mouse.press(MouseButton::Middle);
        assert!(!counter_click_allowed(&mouse));
        mouse.release(MouseButton::Middle);
        mouse.press(MouseButton::Right);
        assert!(!counter_click_allowed(&mouse));
        mouse.release(MouseButton::Right);
        mouse.clear();
        mouse.release(MouseButton::Left);
        assert!(mouse.just_released(MouseButton::Left));
        assert!(!counter_click_allowed(&mouse));
    }

    #[test]
    fn micro_stack_reproduces_legacy_overlap_disappearance_by_unit_identity() {
        let groups = fixture_groups(MicroHexCoord::new(-7, -2));
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        let mut hq = entries[0].clone();
        hq.headquarters = Some(UnitId::new(90));
        hq.members = BTreeSet::from([UnitId::new(90)]);
        let occupied = CounterRegion {
            min: Vec2::new(300., 300.),
            max: Vec2::new(356., 332.),
        };
        let separate = CounterRegion {
            min: Vec2::new(400., 300.),
            max: Vec2::new(456., 332.),
        };
        let projected = vec![
            (&entries[0], occupied, Vec2::ZERO),
            (&hq, occupied, Vec2::ZERO),
            (&entries[1], separate, Vec2::ZERO),
        ];
        let mut selection = MapSelection::default();
        let all = projected
            .iter()
            .flat_map(|(entry, _, _)| entry.members.iter().copied())
            .collect::<BTreeSet<_>>();
        let (old_visible, _) = legacy_cull_overlaps(&projected, &selection, &[]);
        let old_ids = old_visible
            .iter()
            .flat_map(|i| projected[*i].0.members.iter().copied())
            .collect::<BTreeSet<_>>();
        assert!(
            !all.difference(&old_ids).collect::<Vec<_>>().is_empty(),
            "legacy overlap loses UnitIds, not only widgets"
        );
        assert_eq!(
            legacy_cull_overlaps(&projected, &selection, &[]),
            (vec![1, 2], vec![0])
        );
        selection.select_unit(
            entries[0].members.first().copied().unwrap(),
            FactionId::SideA,
            false,
        );
        assert_eq!(
            legacy_cull_overlaps(&projected, &selection, &[]),
            (vec![0, 2], vec![1])
        );
        assert_eq!(
            legacy_cull_overlaps(&projected, &selection, &[occupied]),
            (vec![2], vec![0, 1]),
            "command panels keep both drawing and input priority over counters"
        );
        assert_eq!(
            projected[0].1, occupied,
            "culling never relocates an anchor slot"
        );
    }

    #[test]
    fn micro_stack_singleton_and_shared_faces_are_centred_bounded_and_scale_invariant() {
        let groups = fixture_groups(MicroHexCoord::new(-7, -2));
        for hq in [false, true] {
            let mut entry = group_entry(groups[0].0, &groups[0].1, 0);
            if hq {
                entry.content.symbol = CounterSymbol::Headquarters;
            }
            for count in [1, 2, 3] {
                let mut entries = vec![entry.clone(); count];
                centre_local_entries(&mut entries);
                let centroid = entries.iter().map(|e| e.offset).sum::<Vec2>() / count as f32;
                assert!(centroid.length() < 0.001);
                for scale in [0.75, 1.0, 1.25, 2.0] {
                    let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1600., 1000.), scale);
                    // world_to_viewport already includes this nonzero origin.
                    let origin = Vec2::new(110., 70.);
                    let screen = Vec2::new(620., 450.);
                    let point = ui.screen_to_ui(screen).unwrap();
                    let origin = ui.screen_to_ui(origin).unwrap();
                    for e in &entries {
                        let mut rect =
                            entry_rect(point - origin, e, ui.logical_size() - origin).unwrap();
                        rect.min += origin;
                        rect.max += origin;
                        assert!(((rect.min + rect.max) * 0.5 - point - e.offset).length() < 0.001);
                        assert!(e.offset.length() <= 27.001);
                        for corner in [
                            rect.min,
                            rect.max,
                            Vec2::new(rect.min.x, rect.max.y),
                            Vec2::new(rect.max.x, rect.min.y),
                        ] {
                            let cursor = ui.ui_to_screen(corner).unwrap();
                            assert!(contains(rect, ui.cursor_to_ui(Some(cursor)).unwrap()));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn micro_stack_legacy_capacity_reproduction_accounts_for_each_lost_unit() {
        let groups = fixture_groups(MicroHexCoord::new(0, 0));
        let template = group_entry(groups[0].0, &groups[0].1, 0);
        let entries = (0..300_u32)
            .map(|n| {
                let mut entry = template.clone();
                entry.members = BTreeSet::from([UnitId::new(1000 + n)]);
                entry
            })
            .collect::<Vec<_>>();
        let projected = entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let min = Vec2::new(i as f32 * 100., 300.);
                (
                    entry,
                    CounterRegion {
                        min,
                        max: min + TACTICAL_SIZE,
                    },
                    min,
                )
            })
            .collect::<Vec<_>>();
        let (visible, hidden) = legacy_cull_overlaps(&projected, &MapSelection::default(), &[]);
        assert_eq!(visible.len(), 255);
        let missing = hidden
            .iter()
            .flat_map(|index| projected[*index].0.members.iter().copied())
            .collect::<BTreeSet<_>>();
        assert_eq!(missing, (1255..1300).map(UnitId::new).collect());
        let retained = projected
            .iter()
            .flat_map(|(entry, _, _)| entry.members.iter().copied())
            .collect::<BTreeSet<_>>();
        assert_eq!(retained, (1000..1300).map(UnitId::new).collect());
    }

    #[test]
    fn micro_stack_unchanged_ticks_skip_the_roster_and_preserve_all_facts() {
        let mut state = crate::personnel_ui::personnel_fixture::fixture(1_000).unwrap();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, &state);
        assert_eq!(cache.last_source_visits, 1_000);
        for _ in 0..5 {
            let tick = state.advance_one_tick_detailed();
            assert!(tick.changed_units().is_empty());
            refresh(&mut cache, &state);
            assert_eq!(cache.last_source_visits, 0);
        }
        let mut reference = MicroStackCache::default();
        refresh(&mut reference, &state);
        assert_eq!(cache.facts, reference.facts);
        assert_eq!(cache.entries, reference.entries);
    }

    #[test]
    fn micro_stack_culling_matches_full_projection_under_rotation_and_zoom() {
        use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};

        let simulation = SimulationResource::provisional();
        let mut cache = MicroStackCache::default();
        refresh(&mut cache, simulation.state());
        for (height, eye) in [
            (6., Vec3::new(-5., 60., -5.)),
            (14., Vec3::new(33., 40., 18.)),
            (80., Vec3::new(0., 80., 0.)),
        ] {
            let mut projection = OrthographicProjection {
                near: 0.,
                far: 200.,
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: height,
                },
                ..OrthographicProjection::default_3d()
            };
            projection.update(1920., 1080.);
            let camera = Camera {
                computed: ComputedCameraValues {
                    clip_from_view: projection.get_clip_from_view(),
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(1920, 1080),
                        scale_factor: 1.,
                    }),
                    ..default()
                },
                ..default()
            };
            let pose = GlobalTransform::from(
                Transform::from_translation(eye).looking_at(Vec3::new(-4., 0., 1.), Vec3::NEG_Z),
            );
            let bounds = viewport_bounds(&camera, &pose, &simulation).unwrap();
            let mut candidates = Vec::new();
            visit_window(&cache.entries, Some(bounds), |i, _| candidates.push(i));
            if height == 6. {
                assert!(candidates.len() < cache.entries.len());
            }
            let visible = |i: &usize| {
                let coord = cache.entries[*i].filter.coordinate;
                let center = crate::map_layout::micro_hex_center_xz(coord);
                let height = crate::terrain::elevation_to_world_height(
                    simulation.tile(coord).unwrap().elevation(),
                );
                camera
                    .world_to_viewport(&pose, Vec3::new(center.x, height, center.y))
                    .is_ok_and(|p| camera.logical_viewport_rect().unwrap().contains(p))
            };
            assert_eq!(
                candidates.into_iter().filter(visible).collect::<Vec<_>>(),
                (0..cache.entries.len()).filter(visible).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn micro_stack_counter_pool_grows_on_content_changes_and_retains_camera_idle_widgets() {
        let groups = fixture_groups(MicroHexCoord::new(-7, -2));
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        let mut app = App::new();
        app.insert_resource(MicroStackCache {
            entries: vec![entries[0].clone(); 48],
            content_generation: 1,
            ..default()
        });
        app.add_systems(Update, reconcile_counter_pool);
        app.update();
        let first = app
            .world_mut()
            .query_filtered::<Entity, With<CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(first.len(), 48);
        app.update();
        let retained = app
            .world_mut()
            .query_filtered::<Entity, With<CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(retained, first);
        {
            let mut cache = app.world_mut().resource_mut::<MicroStackCache>();
            cache.entries = vec![entries[0].clone(); 513];
            cache.content_generation += 1;
        }
        app.update();
        let grown = app
            .world_mut()
            .query_filtered::<Entity, With<CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(grown.len(), 528);
        assert!(first.is_subset(&grown));
        app.init_resource::<VisibleAnchors>();
        app.update();
        let reduced = app
            .world_mut()
            .query_filtered::<Entity, With<CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(reduced.len(), 32);
        assert!(reduced.is_subset(&first));
        assert_eq!(app.world().resource::<MicroStackCache>().entries.len(), 513);
    }
}
