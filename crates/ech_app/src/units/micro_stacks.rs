//! Read-only microhex groups: stable physical identity stays in the simulation.
use std::collections::{BTreeMap, BTreeSet};

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    CombatId, CombatProfileId, FactionId, GameState, MovementPlanSource, OrderStatus,
    ParticipantState, Unit, UnitDisposition, UnitDutyRole, UnitId,
};

use super::{CounterIdentityLabel, CounterLabelObstacle, CounterRegion};
use crate::{
    combat::CombatVisibilityPolicy,
    counter_style::{
        CounterAnchor, CounterContent, CounterSymbol, MAX_COMBAT_ROWS, STACK_GAP, TACTICAL_SIZE,
        counter_size,
    },
    selection::{MapSelection, PointerUiGeometryResolved, StackTrayState},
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
            Self::Moving => ">",
            Self::Blocked => "!",
            Self::Holding => "-",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum CounterType {
    Infantry,
    Headquarters,
    Mixed,
}

impl CounterType {
    fn label(self) -> &'static str {
        match self {
            Self::Infantry => "infantry",
            Self::Headquarters => "HQ",
            Self::Mixed => "mixed/unknown type",
        }
    }

    fn from_profile(profile: CombatProfileId) -> Self {
        match profile {
            CombatProfileId::InfantryBattalion => Self::Infantry,
            CombatProfileId::Headquarters => Self::Headquarters,
        }
    }

    fn symbol(self) -> CounterSymbol {
        match self {
            Self::Infantry => CounterSymbol::Infantry,
            Self::Headquarters => CounterSymbol::Headquarters,
            Self::Mixed => CounterSymbol::Mixed,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct GroupKey {
    coordinate: MicroHexCoord,
    faction: FactionId,
    profile: CounterType,
    activity: Activity,
    /// Physical HQ identity never merges into a combat stack or another HQ.
    headquarters: Option<UnitId>,
}

/// A visual group is a browse filter, never an order roster or a new formation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StackFilter {
    pub(crate) coordinate: MicroHexCoord,
    faction: FactionId,
    group: Option<GroupKey>,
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
    combats: BTreeMap<CombatId, CombatSnapshot>,
    entries: Vec<LocalEntry>,
    /// Disposable presentation diagnostics, excluded from authoritative state.
    pub(crate) content_generation: u64,
    pub(crate) last_source_visits: usize,
    pub(crate) last_update_micros: u128,
    #[cfg(test)]
    visited: usize,
}

impl MicroStackCache {
    fn refresh(
        &mut self,
        state: &GameState,
        policy: CombatVisibilityPolicy,
        changed: &BTreeSet<UnitId>,
        authority_changed: bool,
    ) {
        #[cfg(test)]
        {
            self.visited = 0;
        }
        self.last_source_visits = 0;
        let stamp = Stamp::new(state, policy);
        if self.stamp == Some(stamp) && changed.is_empty() && !authority_changed {
            return;
        }
        let started = std::time::Instant::now();
        // Reserve/duty transactions can change retained roles without moving a
        // unit. With no focused IDs supplied, a changed authority is a safe
        // bounded fallback; idle camera frames never enter this path.
        let all = self.stamp.is_none_or(|old| stamp.structural(old))
            || (changed.is_empty() && (self.stamp != Some(stamp) || authority_changed));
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
        let content_changed = !dirty.is_empty();
        for key in dirty {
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
                    group.echelon = (group.units.len() == 1).then_some("II");
                }
                group.description = if key.headquarters.is_some() {
                    hq_formation.map_or_else(
                        || "\nPhysical HQ; represented formation unavailable".to_owned(),
                        |formation| {
                            format!(
                                "\nPhysical HQ of {} [{}]",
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
        if content_changed {
            let mut by_hex = BTreeMap::<_, Vec<_>>::new();
            for (key, group) in &self.groups {
                by_hex
                    .entry((key.coordinate, key.faction))
                    .or_default()
                    .push((*key, group));
            }
            self.entries = by_hex
                .values()
                .flat_map(|groups| local_entries(groups))
                .collect();
            for entry in self
                .entries
                .iter_mut()
                .filter(|entry| entry.filter.group.is_none())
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
                    .map(CounterType::label)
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
                    (readiness.combat_unit_count > 0)
                        .then_some((readiness.personnel_strength_bps, readiness.organisation_bps)),
                );
                entry.description.push_str(&format!("\nOverflow: {} hidden rows, {} battalions\nClick: browse this faction's complete local stack", rows.len(), entry.members.len()));
            }
            self.content_generation = self.content_generation.wrapping_add(1);
        }
        self.stamp = Some(stamp);
        self.last_update_micros = started.elapsed().as_micros();
    }

    pub(crate) fn members(&self, filter: StackFilter) -> Vec<UnitId> {
        if let Some(key) = filter.group {
            return self
                .groups
                .get(&key)
                .map_or_else(Vec::new, |group| group.units.iter().copied().collect());
        }
        self.groups
            .iter()
            .filter(|(key, _)| {
                key.coordinate == filter.coordinate
                    && key.faction == filter.faction
                    && filter.group.is_none_or(|group| **key == group)
            })
            .flat_map(|(_, group)| group.units.iter().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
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
            "\nEffective parent: {} [{}]",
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
    let duty = state.unit_duty(id)?;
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
            profile: CounterType::from_profile(unit.combat_profile_id()),
            activity,
            headquarters: (unit.combat_profile_id() == CombatProfileId::Headquarters).then_some(id),
        },
        operational_reserve: duty.role == UnitDutyRole::Reserve,
        committed_reserve: duty.role == UnitDutyRole::Reserve && duty.committed,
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
    primary_activity(
        unit.disposition(),
        state
            .order(id)
            .filter(|order| order.status().is_active())
            .map(|order| (order.status(), order.source())),
        participant
            .filter(|p| p.state() == ParticipantState::Active)
            .map(|_| combat.is_some_and(|combat| combat.attacking_faction() == unit.faction())),
    )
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
    pub(crate) unit: Option<UnitId>,
    pub(crate) description: String,
    pub(crate) group_summary: bool,
}

/// Current-frame physical HQ hit regions, shared with operational projection.
#[derive(Default, Resource)]
pub(crate) struct MicroCounterRegions {
    pub(crate) hqs: Vec<(Vec2, Vec2)>,
    pub(crate) navigation: Option<(Vec2, Vec2)>,
}

#[derive(Default, Resource)]
struct CrowdedStackNavigation {
    next: usize,
}

#[derive(SystemParam)]
struct CounterOverlayState<'w> {
    hover: ResMut<'w, MicroCounterHover>,
    regions: ResMut<'w, MicroCounterRegions>,
    navigation: ResMut<'w, CrowdedStackNavigation>,
}

fn inspect_counter(
    entry: &LocalEntry,
    selection: &mut MapSelection,
    tray: &mut StackTrayState,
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
        }
    } else {
        tray.inspect_group(entry.filter);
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
    headquarters: Option<UnitId>,
}

impl LocalEntry {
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
        .init_session_resource::<MicroCounterRegions>()
        .init_session_resource::<CrowdedStackNavigation>()
        .add_session_systems(
            PostUpdate,
            (refresh_cache, reconcile_counter_pool, project_counters)
                .chain()
                .after(crate::overview::OverviewResolved)
                .after(bevy::camera::CameraUpdateSystems)
                .in_set(MicroCountersResolved)
                .before(bevy::ui::UiSystems::Layout)
                .in_set(PointerUiGeometryResolved),
        );
}

fn refresh_cache(
    simulation: Res<SimulationResource>,
    policy: Res<CombatVisibilityPolicy>,
    invalidations: Res<PresentationInvalidations>,
    mut cache: ResMut<MicroStackCache>,
) {
    cache.refresh(
        simulation.state(),
        *policy,
        invalidations.changed_units(),
        simulation.is_changed(),
    );
}

/// Grow only after source-content changes, retaining widgets through every
/// camera move. The extra slot belongs to overlapping-stack navigation.
fn reconcile_counter_pool(
    mut commands: Commands,
    cache: Res<MicroStackCache>,
    labels: Query<&CounterIdentityLabel>,
    mut observed_generation: Local<Option<u64>>,
) {
    if *observed_generation == Some(cache.content_generation) {
        return;
    }
    *observed_generation = Some(cache.content_generation);
    let current = labels.iter().len();
    let required = cache
        .entries
        .len()
        .saturating_add(1)
        .clamp(32, super::MAX_COUNTER_LABELS);
    if current >= required {
        return;
    }
    let capacity = (required.div_ceil(16) * 16).min(super::MAX_COUNTER_LABELS);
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
    for (slot, (key, group)) in combat.iter().take(MAX_COMBAT_ROWS).enumerate() {
        output.push(group_entry(*key, group, slot));
    }
    let remaining = &combat[combat.len().min(MAX_COMBAT_ROWS)..];
    if let Some((key, _)) = remaining.first() {
        let members = remaining
            .iter()
            .flat_map(|(_, group)| group.units.iter().copied())
            .collect::<BTreeSet<_>>();
        let battalions = members.len();
        let rows = remaining.len();
        output.push(LocalEntry {
            filter: StackFilter { coordinate: key.coordinate, faction: key.faction, group: None },
            content: CounterContent {
                faction: key.faction,
                symbol: CounterType::Mixed.symbol(),
                echelon: None,
                count: format!("{battalions}B/{rows}R"),
                activity: "+",
                bars: None,
                selected: false,
            },
            members,
            description: format!("\nOverflow: {rows} hidden combat rows representing {battalions} Battalions.\nB = hidden Battalions; R = hidden rows.\nClick: browse this faction's complete local stack; select each unit explicitly."),
            slot: MAX_COMBAT_ROWS,
            headquarters: None,
        });
    }
    for (slot, (key, group)) in hqs.iter().enumerate() {
        output.push(group_entry(*key, group, slot));
    }
    output
}

fn group_entry(key: GroupKey, group: &Group, slot: usize) -> LocalEntry {
    LocalEntry {
        filter: StackFilter {
            coordinate: key.coordinate,
            faction: key.faction,
            group: Some(key),
        },
        content: CounterContent {
            faction: key.faction,
            symbol: key.profile.symbol(),
            echelon: group.echelon,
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
        headquarters: key.headquarters,
    }
}

/// A bounded local slot is fixed relative to its map anchor. It never searches
/// other stacks or clamps an off-screen anchor onto a viewport edge.
fn entry_rect(point: Vec2, entry: &LocalEntry, viewport: Vec2) -> Option<CounterRegion> {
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

fn counter_click_allowed(mouse: &ButtonInput<MouseButton>) -> bool {
    mouse.just_pressed(MouseButton::Left)
        && !mouse.pressed(MouseButton::Middle)
        && !mouse.pressed(MouseButton::Right)
}

fn select_hq_formation(
    formation: &ech_sim::FormationRecord,
    toggle: bool,
    state: &GameState,
    selection: &mut crate::operational_ui::FormationSelection,
) {
    if toggle && crate::operational_ui::formation_is_corps_subordinate_candidate(formation) {
        selection.toggle_corps_candidate(formation.id(), state.oob(), state.clock().elapsed());
    } else {
        selection.select(formation.id());
    }
}

/// Choose fixed geographical slots without relocating a single counter.
/// Selection and physical HQs win overlaps; published order remains stable.
fn cull_overlaps(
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
        if visible.len() < super::MAX_COUNTER_LABELS.saturating_sub(1)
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

/// The navigation control is ordinary UI, explicitly separate from map anchors.
/// Search only for its small free UI rectangle; map counters are never moved.
fn navigation_rect(viewport: Vec2, blocked: &[CounterRegion]) -> Option<CounterRegion> {
    let available = (viewport - TACTICAL_SIZE).max(Vec2::ZERO);
    let anchors = [
        Vec2::new(available.x * 0.5, 46.0),
        Vec2::new(available.x * 0.5, (viewport.y - 130.0).max(0.0)),
    ];
    anchors
        .into_iter()
        .chain((0..=12).flat_map(|row| {
            (0..=18).map(move |column| {
                Vec2::new(
                    available.x * column as f32 / 18.0,
                    available.y * row as f32 / 12.0,
                )
            })
        }))
        .map(|min| CounterRegion {
            min,
            max: min + TACTICAL_SIZE,
        })
        .find(|rect| {
            rect.min.cmpge(Vec2::ZERO).all()
                && rect.max.cmple(viewport).all()
                && !blocked.iter().any(|blocked| rect.overlaps(*blocked))
        })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn project_counters(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    simulation: Res<SimulationResource>,
    cache: Res<MicroStackCache>,
    overview: Option<Res<crate::overview::Overview>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Option<Res<ButtonInput<KeyCode>>>,
    mut selection: ResMut<MapSelection>,
    mut tray: ResMut<StackTrayState>,
    overlays: CounterOverlayState,
    mut input: ResMut<crate::ui_theme::UiInputCapture>,
    mut context: crate::selection::SelectionContext,
    mut inspector: Option<ResMut<crate::operational_ui::InspectorState>>,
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
    )>,
) {
    let CounterOverlayState {
        mut hover,
        mut regions,
        mut navigation,
    } = overlays;
    hover.unit = None;
    hover.description.clear();
    hover.group_summary = false;
    regions.hqs.clear();
    regions.navigation = None;
    let Some((window, (camera, transform))) = windows.single().ok().zip(cameras.single().ok())
    else {
        for (_, _, mut node, mut visibility, _, _, _) in &mut labels {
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
    // bounds block input only; they never displace a geographical counter.
    let surface_regions = surfaces
        .iter()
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
    let macro_view = overview.as_deref().is_some_and(|overview| overview.enabled);
    let mut projected = Vec::new();
    for entry in &cache.entries {
        if macro_view && entry.headquarters.is_none() {
            continue;
        }
        let world = if let Some(id) = entry.headquarters {
            simulation
                .unit(id)
                .and_then(|unit| super::unit_world_position(unit, simulation.state()))
        } else {
            simulation.tile(entry.filter.coordinate).map(|tile| {
                let center = crate::map_layout::micro_hex_center_xz(entry.filter.coordinate);
                Vec3::new(
                    center.x,
                    crate::terrain::elevation_to_world_height(tile.elevation()) + 0.7,
                    center.y,
                )
            })
        };
        let Some(point) = world
            .and_then(|world| camera.world_to_viewport(transform, world).ok())
            .and_then(|point| ui.screen_to_ui(point))
        else {
            continue;
        };
        if let Some(mut rect) = entry_rect(point - viewport_origin, entry, viewport) {
            rect.min += viewport_origin;
            rect.max += viewport_origin;
            projected.push((entry, rect, point));
        }
    }
    let (visible, hidden) = cull_overlaps(&projected, &selection, &surface_regions);
    let mut suppressed = BTreeMap::new();
    for index in &hidden {
        let entry = projected[*index].0;
        suppressed
            .entry((entry.filter.coordinate, entry.filter.faction))
            .or_insert(entry);
    }
    let mut accepted = visible
        .iter()
        .map(|index| projected[*index])
        .collect::<Vec<_>>();
    for (entry, rect, _) in &accepted {
        if entry.headquarters.is_some() {
            regions.hqs.push((rect.min, rect.max));
        }
    }
    let mut navigation_entry = None;
    let mut navigation_placement = None;
    if !suppressed.is_empty() {
        let target = suppressed
            .values()
            .nth(navigation.next % suppressed.len())
            .copied();
        let mut blocked = surface_regions.clone();
        blocked.extend(accepted.iter().map(|(_, rect, _)| *rect));
        if let (Some(target), Some(rect)) = (target, navigation_rect(ui.logical_size(), &blocked)) {
            navigation_entry = Some(LocalEntry {
                filter: StackFilter {
                    group: None,
                    ..target.filter
                },
                content: CounterContent {
                    faction: target.filter.faction,
                    symbol: CounterSymbol::Mixed,
                    echelon: None,
                    count: format!("{} stacks", suppressed.len()),
                    activity: "Browse",
                    bars: None,
                    selected: false,
                },
                members: target.members.clone(),
                description: format!(
                    "\n{} local stacks have overlapping counters.\nBrowse {}/{}: ({},{}) side {}.\nEach click opens the next complete local stack.\nCounters keep their map positions; this is a browser control.",
                    suppressed.len(),
                    navigation.next % suppressed.len() + 1,
                    suppressed.len(),
                    target.filter.coordinate.q(),
                    target.filter.coordinate.r(),
                    target.filter.faction
                ),
                slot: 0,
                headquarters: None,
            });
            navigation_placement = Some(rect);
            regions.navigation = Some((rect.min, rect.max));
        }
    }
    let navigation_slot = accepted.len();
    if let (Some(entry), Some(rect)) = (navigation_entry.as_ref(), navigation_placement) {
        accepted.push((entry, rect, rect.min));
    }
    let projected = accepted;
    let panel_hovered = surface_hovered
        || context
            .combat
            .as_deref()
            .is_some_and(|battle| battle.contains_pointer(window.cursor_position(), ui))
        || tray.blocks_map_pointer(window.cursor_position(), ui);
    // Later stable slots draw on top. Exactly the same current-frame rectangle
    // supplies deterministic hit priority, including counter overlaps.
    let hovered = (!panel_hovered)
        .then(|| {
            cursor.and_then(|cursor| {
                projected
                    .iter()
                    .rposition(|(_, rect, _)| contains(*rect, cursor))
            })
        })
        .flatten();
    for (slot, mut content, mut node, mut visibility, mut border, mut anchor, mut z_index) in
        &mut labels
    {
        let Some((entry, rect, point)) = projected.get(slot.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        let is_navigation = navigation_entry.is_some() && slot.0 == navigation_slot;
        anchor.set_if_neq(CounterAnchor((!is_navigation).then_some(*point - rect.min)));
        z_index.set_if_neq(GlobalZIndex(
            if entry.headquarters.is_some() || is_navigation {
                14
            } else {
                8
            },
        ));
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
        let selected = entry.selected(&selection);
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
        border.set_if_neq(BorderColor::all(crate::counter_style::outline(
            selected, over,
        )));
        visibility.set_if_neq(Visibility::Visible);
        if over {
            hover.unit = entry.first(&selection);
            hover.description.clone_from(&entry.description);
            hover.group_summary = entry.headquarters.is_none()
                && (entry.members.len() > 1 || entry.filter.group.is_none());
            input.capture_pointer();
            if counter_click_allowed(&mouse) {
                let additive = keyboard.as_deref().is_some_and(|keys| {
                    keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
                });
                inspect_counter(entry, &mut selection, &mut tray, additive);
                if is_navigation {
                    navigation.next = navigation.next.wrapping_add(1);
                }
                if entry.members.len() == 1
                    && entry.filter.group.is_some()
                    && let Some(id) = entry.members.first().copied()
                {
                    if let Some(formation) = simulation
                        .state()
                        .oob()
                        .hq_formation_for_unit(id)
                        .filter(|formation| formation.is_active())
                    {
                        if let Some(formations) = context.formations.as_deref_mut() {
                            let toggle = keyboard.as_deref().is_some_and(|keys| {
                                keys.pressed(KeyCode::ControlLeft)
                                    || keys.pressed(KeyCode::ControlRight)
                            });
                            select_hq_formation(formation, toggle, simulation.state(), formations);
                        }
                        if let Some(inspector) = inspector.as_deref_mut() {
                            inspector.focus_formation();
                        }
                        let preserve_front_line =
                            context.front_line.as_deref().is_some_and(|tool| {
                                crate::frontline::selected_front_line_accepts_formation(
                                    tool,
                                    simulation.state(),
                                    formation.id(),
                                )
                            });
                        context.activate_hq_selection(preserve_front_line);
                    } else {
                        if let Some(inspector) = inspector.as_deref_mut() {
                            inspector.focus_unit();
                        }
                        context.activate_unit_selection(!selection.units().is_empty());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::{
        FormationId, GameCommand, MovementProfile, OperationalAssignment, SimTick, UnitRole,
    };

    fn refresh(cache: &mut MicroStackCache, state: &GameState) {
        cache.refresh(
            state,
            CombatVisibilityPolicy::default(),
            &BTreeSet::new(),
            true,
        );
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
        let mut arrived = false;
        for _ in 0..100 {
            let outcome = state.advance_one_tick_detailed();
            cache.refresh(
                &state,
                CombatVisibilityPolicy::default(),
                &outcome.changed_units().iter().copied().collect(),
                true,
            );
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
            .filter(|(key, _)| key.profile == CounterType::Headquarters)
            .map(|(_, group)| group.units.len())
            .sum::<usize>();
        assert_eq!(hqs, 1);
        assert_eq!(
            cache
                .groups
                .iter()
                .filter(|(key, _)| key.profile == CounterType::Infantry)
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
                    profile: CounterType::Infantry,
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
        assert_eq!(
            entries[2].filter.group.unwrap().activity,
            Activity::Defending
        );
        assert_eq!(entries[3].content.count, "2B/2R");
        assert!(entries[3].filter.group.is_none());
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        assert!(!entries[0].selected(&selection));
        assert!(entries[3].selected(&selection));
        let before = entries.clone();
        let mut tray = StackTrayState::default();
        inspect_counter(&entries[3], &mut selection, &mut tray, false);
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
            cache.members(entries[3].filter),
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
        assert_eq!(
            entry_rect(Vec2::new(1.0, 300.0), &entries[0], viewport),
            None,
            "a fully off-screen slot is culled, never pulled onto the edge"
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
        // A neutral view-model type exercises mixed stacks without adding a
        // simulation armour type. The actual grouping/layout sees three groups.
        let coordinate = MicroHexCoord::new(-2, -5);
        let groups = [
            (CounterType::Infantry, Activity::Defending, vec![1, 2, 3, 4]),
            (CounterType::Mixed, Activity::Defending, vec![5, 6]),
            (CounterType::Infantry, Activity::Withdrawing, vec![7]),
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
                .find(|entry| entry.content.symbol == CounterSymbol::Mixed)
                .unwrap()
                .content
                .count,
            "2"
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
    fn micro_stack_singletons_select_stable_identity_without_expanding_groups() {
        let groups = fixture_groups(MicroHexCoord::new(-7, -2));
        let entries = local_entries(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
        );
        let mut selection = MapSelection::default();
        let mut tray = StackTrayState::default();
        inspect_counter(&entries[0], &mut selection, &mut tray, false);
        assert_eq!(selection.selected_unit(), Some(UnitId::new(5)));
        inspect_counter(&entries[1], &mut selection, &mut tray, true);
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
                    profile: CounterType::Headquarters,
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
        assert_eq!(entries.len(), MAX_COMBAT_ROWS + 1 + 2);
        let hqs = entries
            .iter()
            .filter(|entry| entry.headquarters.is_some())
            .collect::<Vec<_>>();
        assert_eq!(
            hqs.iter()
                .map(|entry| entry.headquarters.unwrap())
                .collect::<Vec<_>>(),
            vec![UnitId::new(90), UnitId::new(91)]
        );
        assert!(
            hqs.iter()
                .all(|entry| entry.members.len() == 1 && entry.content.bars.is_none())
        );
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        inspect_counter(hqs[0], &mut selection, &mut StackTrayState::default(), true);
        assert_eq!(selection.selected_unit(), Some(UnitId::new(90)));
        assert_eq!(
            selection.units().len(),
            1,
            "physical HQ click retains its own identity even with Shift held"
        );
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.headquarters.is_none())
                .map(|entry| entry.members.len())
                .sum::<usize>(),
            5
        );
        assert_eq!(entries[3].content.count, "2B/2R");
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
        app.init_resource::<CrowdedStackNavigation>();
        app.init_resource::<crate::ui_theme::UiInputCapture>();
        app.init_resource::<crate::ui_theme::OperationalUiTheme>();
        app.init_resource::<MapSelection>();
        app.init_resource::<StackTrayState>();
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
    fn micro_stack_overlap_culling_preserves_slots_and_prioritises_selected_then_hq() {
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
        assert_eq!(
            cull_overlaps(&projected, &selection, &[]),
            (vec![1, 2], vec![0])
        );
        selection.select_unit(
            entries[0].members.first().copied().unwrap(),
            FactionId::SideA,
            false,
        );
        assert_eq!(
            cull_overlaps(&projected, &selection, &[]),
            (vec![0, 2], vec![1])
        );
        assert_eq!(
            cull_overlaps(&projected, &selection, &[occupied]),
            (vec![2], vec![0, 1]),
            "command panels keep both drawing and input priority over counters"
        );
        assert_eq!(
            projected[0].1, occupied,
            "culling never relocates an anchor slot"
        );
        let viewport = Vec2::new(1200., 800.);
        let navigation = navigation_rect(viewport, &[occupied, separate]).unwrap();
        assert!(!navigation.overlaps(occupied));
        assert!(!navigation.overlaps(separate));
        assert_eq!(
            navigation_rect(
                viewport,
                &[CounterRegion {
                    min: Vec2::ZERO,
                    max: viewport
                }]
            ),
            None
        );
    }

    #[test]
    fn micro_stack_hq_ctrl_selection_reuses_independent_formation_admission() {
        let simulation = SimulationResource::provisional();
        let state = simulation.state();
        let before = state.clone();
        let mut selection = crate::operational_ui::FormationSelection::default();
        let division = state.oob().formation(FormationId::new(110)).unwrap();
        let independent = state.oob().formation(FormationId::new(112)).unwrap();
        let ordinary = state.oob().formation(FormationId::new(111)).unwrap();
        select_hq_formation(division, false, state, &mut selection);
        select_hq_formation(independent, true, state, &mut selection);
        assert!(selection.contains(division.id()));
        assert!(selection.contains(independent.id()));
        select_hq_formation(independent, true, state, &mut selection);
        assert!(selection.contains(division.id()));
        assert!(!selection.contains(independent.id()));
        select_hq_formation(ordinary, true, state, &mut selection);
        assert_eq!(selection.selected(), Some(ordinary.id()));
        assert!(!selection.contains(division.id()));
        assert_eq!(state, &before);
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
        assert_eq!(first.len(), 64);
        app.update();
        let retained = app
            .world_mut()
            .query_filtered::<Entity, With<CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(retained, first);
        {
            let mut cache = app.world_mut().resource_mut::<MicroStackCache>();
            cache.entries = vec![entries[0].clone(); 65];
            cache.content_generation += 1;
        }
        app.update();
        let grown = app
            .world_mut()
            .query_filtered::<Entity, With<CounterIdentityLabel>>()
            .iter(app.world())
            .collect::<BTreeSet<_>>();
        assert_eq!(grown.len(), 80);
        assert!(first.is_subset(&grown));
    }
}
