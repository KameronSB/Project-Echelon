//! Read-only microhex groups: stable physical identity stays in the simulation.
use std::collections::{BTreeMap, BTreeSet};

use bevy::{prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    CombatId, CombatProfileId, FactionId, GameState, MovementPlanSource, OrderStatus,
    ParticipantState, Unit, UnitDisposition, UnitDutyRole, UnitId,
};

use super::{COUNTER_LABEL_SIZE, CounterIdentityLabel, CounterLabelObstacle, CounterRegion};
use crate::{
    combat::CombatVisibilityPolicy,
    selection::{MapSelection, PointerUiGeometryResolved, StackTrayState},
    session::SessionAppExt,
    simulation::{PresentationInvalidations, SimulationResource},
};

const GROUPS_PER_HEX: usize = 3;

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
    pub(super) fn label(self) -> &'static str {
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
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct GroupKey {
    coordinate: MicroHexCoord,
    faction: FactionId,
    profile: CombatProfileId,
    activity: Activity,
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
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Group {
    units: BTreeSet<UnitId>,
    operational_reserves: usize,
    committed_reserves: usize,
    battle_reserves: usize,
    text: String,
    selected_text: String,
    description: String,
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
        let stamp = Stamp::new(state, policy);
        if self.stamp == Some(stamp) && changed.is_empty() && !authority_changed {
            return;
        }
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
        for key in dirty {
            if let Some(group) = self.groups.get_mut(&key) {
                group.text = group_text(key, group, false);
                group.selected_text = group_text(key, group, true);
                group.description = format!(
                    "\nGroup: {} physical {} | {}\nOperational reserve {} (committed {}) | battle reserve {}\nClick to inspect every member; this does not select a command group",
                    group.units.len(),
                    if key.profile == CombatProfileId::Headquarters {
                        "HQs"
                    } else {
                        "battalions"
                    },
                    key.activity.label(),
                    group.operational_reserves,
                    group.committed_reserves,
                    group.battle_reserves
                );
            }
        }
        self.stamp = Some(stamp);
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
            profile: unit.combat_profile_id(),
            activity,
        },
        operational_reserve: duty.role == UnitDutyRole::Reserve,
        committed_reserve: duty.role == UnitDutyRole::Reserve && duty.committed,
        battle_reserve,
    })
}

pub(super) fn activity(unit: &Unit, state: &GameState) -> Activity {
    let id = unit.id();
    let combat = state
        .engagement_for_unit(id)
        .and_then(|id| state.combat(id));
    let participant = combat.and_then(|combat| combat.participants().find(|p| p.unit_id() == id));
    if unit.disposition() == UnitDisposition::Routed {
        Activity::Routed
    } else if participant.is_some_and(|p| p.state() == ParticipantState::Active) {
        if combat.is_some_and(|combat| combat.attacking_faction() == unit.faction()) {
            Activity::Attacking
        } else {
            Activity::Defending
        }
    } else if let Some(order) = state.order(id).filter(|order| order.status().is_active()) {
        movement_activity(order.status(), order.source())
    } else {
        Activity::Holding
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
}

fn inspect_counter(filter: StackFilter, selection: &mut MapSelection, tray: &mut StackTrayState) {
    selection.set_selected(Some(filter.coordinate));
    tray.inspect_group(filter);
}

#[derive(Default, Resource)]
struct CrowdedStackNavigation {
    next: usize,
}

#[derive(Clone)]
struct Candidate {
    overflow: bool,
    filter: StackFilter,
    point: Vec2,
    selected: bool,
    activity: Activity,
    text: String,
    first: Option<UnitId>,
    description: String,
}

pub(super) fn register(app: &mut App) {
    app.init_session_resource::<MicroStackCache>()
        .init_session_resource::<MicroCounterHover>()
        .init_session_resource::<CrowdedStackNavigation>()
        .add_session_systems(
            PostUpdate,
            (refresh_cache, project_counters)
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

fn group_text(key: GroupKey, group: &Group, selected: bool) -> String {
    let side = match key.faction {
        FactionId::SideA => "A",
        FactionId::SideB => "B",
    };
    let symbol = match key.profile {
        CombatProfileId::InfantryBattalion => "[X] INF",
        CombatProfileId::Headquarters => "[+] HQ",
    };
    let reserve = if group.battle_reserves > 0 {
        format!(" | BR {}", group.battle_reserves)
    } else if group.operational_reserves > 0 {
        format!(" | R {}", group.operational_reserves)
    } else {
        String::new()
    };
    format!(
        "{}{side} {symbol} {}\n{}{reserve}",
        if selected { "* " } else { "" },
        group.units.len(),
        key.activity.label()
    )
}

fn local_candidates(
    groups: &[(GroupKey, &Group)],
    point: Vec2,
    selection: &MapSelection,
) -> Vec<Candidate> {
    let mut groups = groups.to_vec();
    groups.sort_by_key(|(key, group)| {
        (
            !group.units.iter().any(|id| selection.units().contains(*id)),
            key.activity,
            *key,
        )
    });
    let show = if groups.len() > GROUPS_PER_HEX {
        GROUPS_PER_HEX - 1
    } else {
        groups.len()
    };
    let mut output = Vec::new();
    for (key, group) in groups.iter().take(show) {
        let selected = group.units.iter().any(|id| selection.units().contains(*id));
        output.push(Candidate {
            overflow: false,
            filter: StackFilter {
                coordinate: key.coordinate,
                faction: key.faction,
                group: Some(*key),
            },
            point,
            selected,
            activity: key.activity,
            text: if selected {
                group.selected_text.clone()
            } else {
                group.text.clone()
            },
            first: selection
                .selected_unit()
                .filter(|id| group.units.contains(id))
                .or_else(|| group.units.first().copied()),
            description: group.description.clone(),
        });
    }
    if let Some((key, _)) = groups.first().filter(|_| show < groups.len()) {
        let remaining = &groups[show..];
        let count = remaining
            .iter()
            .map(|(_, group)| group.units.len())
            .sum::<usize>();
        let attention = remaining
            .iter()
            .any(|(key, _)| matches!(key.activity, Activity::Routed | Activity::Withdrawing));
        output.push(Candidate {
            overflow: false,
            filter: StackFilter {
                coordinate: key.coordinate,
                faction: key.faction,
                group: None,
            },
            point,
            selected: remaining
                .iter()
                .any(|(_, group)| group.units.iter().any(|id| selection.units().contains(*id))),
            activity: remaining
                .first()
                .map_or(Activity::Holding, |(key, _)| key.activity),
            text: format!(
                "{}+{} groups | {} units\nClick: all local members",
                if attention { "! " } else { "" },
                remaining.len(),
                count
            ),
            first: remaining
                .iter()
                .find_map(|(_, group)| group.units.first().copied()),
            description:
                "\nAdditional local groups; click to browse this faction's complete local stack"
                    .to_owned(),
        });
    }
    output
}

fn place_stack(
    point: Vec2,
    count: usize,
    viewport: Vec2,
    obstacles: &[CounterRegion],
    occupied: &[CounterRegion],
) -> Option<CounterRegion> {
    let height = count as f32 * (COUNTER_LABEL_SIZE.y + 2.0) - 2.0;
    let base = super::label_rect(point, viewport)?;
    // Try the opposite side and above before hiding a crowded annotation.
    let anchors = [
        base.min,
        base.min + Vec2::new(COUNTER_LABEL_SIZE.x * 0.6, 0.0),
        base.min - Vec2::new(COUNTER_LABEL_SIZE.x * 0.6, 0.0),
        base.min - Vec2::new(0.0, height + 52.0),
    ];
    anchors.into_iter().find_map(|anchor| {
        let min = anchor.clamp(
            Vec2::ZERO,
            (viewport - Vec2::new(COUNTER_LABEL_SIZE.x, height)).max(Vec2::ZERO),
        );
        let rect = CounterRegion {
            min,
            max: min + Vec2::new(COUNTER_LABEL_SIZE.x, height),
        };
        (!obstacles.iter().any(|obstacle| rect.overlaps(*obstacle))
            && !occupied.iter().any(|other| rect.overlaps(*other)))
        .then_some(rect)
    })
}

fn crowded_navigation_rect(viewport: Vec2, obstacles: &[CounterRegion]) -> CounterRegion {
    let anchors = [
        Vec2::new(
            (viewport.x - COUNTER_LABEL_SIZE.x) * 0.5,
            viewport.y - 158.0,
        ),
        Vec2::new((viewport.x - COUNTER_LABEL_SIZE.x) * 0.5, 90.0),
        Vec2::new(viewport.x - COUNTER_LABEL_SIZE.x - 12.0, viewport.y - 158.0),
    ];
    let available = (viewport - COUNTER_LABEL_SIZE).max(Vec2::ZERO);
    // The preferred slots can all be covered by a large inspector. Search a
    // fixed 25 x 17 viewport lattice before accepting a last-resort overlap;
    // ordinary open map gaps must not force this control over the clock.
    let search = (0..=16).flat_map(|row| {
        (0..=24).map(move |column| {
            Vec2::new(
                available.x * column as f32 / 24.0,
                available.y * row as f32 / 16.0,
            )
        })
    });
    anchors
        .into_iter()
        .chain(search)
        .map(|min| {
            let min = min.clamp(Vec2::ZERO, (viewport - COUNTER_LABEL_SIZE).max(Vec2::ZERO));
            CounterRegion {
                min,
                max: min + COUNTER_LABEL_SIZE,
            }
        })
        .find(|rect| !obstacles.iter().any(|obstacle| rect.overlaps(*obstacle)))
        .unwrap_or_else(|| {
            let min = Vec2::new((viewport.x - COUNTER_LABEL_SIZE.x).max(0.0), 0.0);
            CounterRegion {
                min,
                max: min + COUNTER_LABEL_SIZE,
            }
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
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut selection: ResMut<MapSelection>,
    mut tray: ResMut<StackTrayState>,
    mut hover: ResMut<MicroCounterHover>,
    mut input: ResMut<crate::ui_theme::UiInputCapture>,
    mut crowded: ResMut<CrowdedStackNavigation>,
    battle: Res<crate::combat::CombatPanelState>,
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
        ),
    >,
    mut labels: Query<(
        &CounterIdentityLabel,
        &mut Text,
        &mut Node,
        &mut Visibility,
        &mut BorderColor,
    )>,
) {
    hover.unit = None;
    hover.description.clear();
    let context = windows.single().ok().zip(cameras.single().ok());
    if overview.as_deref().is_some_and(|overview| overview.enabled) || context.is_none() {
        for (_, _, _, mut visibility, _) in &mut labels {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    let Some((window, (camera, transform))) = context else {
        return;
    };
    let ui = crate::ui_theme::UiScaleContext::from_window(
        window,
        ui_scale.as_deref().map_or(1.0, |scale| scale.0),
    );
    let viewport = ui.logical_size();
    let mut obstacles = surfaces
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
    let navigation_rect = crowded_navigation_rect(viewport, &obstacles);
    obstacles.push(navigation_rect);
    let mut by_hex = BTreeMap::<_, Vec<_>>::new();
    for (key, group) in &cache.groups {
        by_hex
            .entry((key.coordinate, key.faction))
            .or_default()
            .push((*key, group));
    }
    let mut stacks = Vec::new();
    for ((coordinate, faction), groups) in by_hex {
        let Some(tile) = simulation.tile(coordinate) else {
            continue;
        };
        let center = crate::map_layout::micro_hex_center_xz(coordinate);
        let world = Vec3::new(
            center.x,
            crate::terrain::elevation_to_world_height(tile.elevation()) + 0.7,
            center.y,
        );
        let Some(point) = camera
            .world_to_viewport(transform, world)
            .ok()
            .and_then(|point| ui.screen_to_ui(point))
        else {
            continue;
        };
        if super::label_rect(point, viewport).is_none() {
            continue;
        }
        let candidates = local_candidates(&groups, point, &selection);
        let selected = candidates.iter().any(|candidate| candidate.selected);
        let activity = candidates
            .iter()
            .map(|candidate| candidate.activity)
            .min()
            .unwrap_or(Activity::Holding);
        stacks.push((!selected, activity, coordinate, faction, candidates));
    }
    stacks.sort_by_key(|(unselected, activity, coordinate, faction, _)| {
        (*unselected, *activity, *coordinate, *faction)
    });
    let mut accepted = Vec::<(Candidate, CounterRegion)>::new();
    let mut suppressed = Vec::<Candidate>::new();
    for (_, _, _, _, candidates) in stacks {
        let Some(first) = candidates.first() else {
            continue;
        };
        let mut suppressed_candidate = first.clone();
        suppressed_candidate.activity = candidates
            .iter()
            .map(|candidate| candidate.activity)
            .min()
            .unwrap_or(Activity::Holding);
        if accepted.len() + candidates.len() >= super::MAX_COUNTER_LABELS {
            suppressed.push(suppressed_candidate);
            continue;
        }
        let occupied = accepted.iter().map(|(_, rect)| *rect).collect::<Vec<_>>();
        let placement = place_stack(
            first.point,
            candidates.len(),
            viewport,
            &obstacles,
            &occupied,
        );
        let Some(rect) = placement else {
            suppressed.push(suppressed_candidate);
            continue;
        };
        for (row, candidate) in candidates.into_iter().enumerate() {
            let min = rect.min + Vec2::Y * row as f32 * (COUNTER_LABEL_SIZE.y + 2.0);
            accepted.push((
                candidate,
                CounterRegion {
                    min,
                    max: min + COUNTER_LABEL_SIZE,
                },
            ));
        }
    }
    if !suppressed.is_empty() {
        let index = crowded.next % suppressed.len();
        let mut candidate = suppressed[index].clone();
        let attention = suppressed
            .iter()
            .any(|entry| matches!(entry.activity, Activity::Routed | Activity::Withdrawing));
        candidate.selected = suppressed.iter().any(|entry| entry.selected);
        candidate.filter.group = None;
        candidate.overflow = true;
        candidate.text = format!(
            "{}{}{} crowded stacks\nBrowse ({},{}) | side {}",
            if candidate.selected { "* " } else { "" },
            if attention { "! " } else { "" },
            suppressed.len(),
            candidate.filter.coordinate.q(),
            candidate.filter.coordinate.r(),
            if candidate.filter.faction == FactionId::SideA {
                "A"
            } else {
                "B"
            }
        );
        candidate.description = "\nCounter space is full. Each click opens the next local faction stack.\n* includes selected units; ! includes routing/withdrawal.\nBrowsing does not select units or issue orders.".to_owned();
        // Reserve one persistent navigation slot for all otherwise suppressed
        // local stacks. It is navigation, never an aggregate battalion count.
        accepted.push((candidate, navigation_rect));
    }
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let panel_hovered = battle.contains_pointer(window.cursor_position(), ui);
    for (slot, mut text, mut node, mut visibility, mut border) in &mut labels {
        let Some((candidate, rect)) = accepted.get(slot.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        text.set_if_neq(Text::new(&candidate.text));
        if node.left != px(rect.min.x) {
            node.left = px(rect.min.x);
        }
        if node.top != px(rect.min.y) {
            node.top = px(rect.min.y);
        }
        let over = !panel_hovered
            && cursor
                .is_some_and(|point| point.cmpge(rect.min).all() && point.cmple(rect.max).all());
        border.set_if_neq(BorderColor::all(if candidate.selected {
            theme.selection_highlight
        } else if over {
            Color::WHITE
        } else {
            match candidate.filter.faction {
                FactionId::SideA => Color::srgb(0.3, 0.6, 0.85),
                FactionId::SideB => Color::srgb(0.85, 0.35, 0.3),
            }
        }));
        visibility.set_if_neq(Visibility::Visible);
        if over {
            hover.unit = candidate.first;
            hover.description.clone_from(&candidate.description);
            input.capture_pointer();
            if mouse.just_pressed(MouseButton::Left) {
                inspect_counter(candidate.filter, &mut selection, &mut tray);
                if candidate.overflow {
                    crowded.next = crowded.next.wrapping_add(1);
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
            .filter(|(key, _)| key.profile == CombatProfileId::Headquarters)
            .map(|(_, group)| group.units.len())
            .sum::<usize>();
        assert_eq!(hqs, 1);
        assert_eq!(
            cache
                .groups
                .iter()
                .filter(|(key, _)| key.profile == CombatProfileId::InfantryBattalion)
                .map(|(_, group)| group.units.len())
                .sum::<usize>(),
            6
        );
        let before = state.clone();
        for _ in 0..20 {
            cache.refresh(
                &state,
                CombatVisibilityPolicy::default(),
                &BTreeSet::new(),
                false,
            );
            assert_eq!(cache.visited, 0);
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

    #[test]
    fn micro_stack_local_overflow_keeps_selection_and_routing_discoverable() {
        let coordinate = MicroHexCoord::new(-7, -2);
        let groups = [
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
                    profile: CombatProfileId::InfantryBattalion,
                    activity,
                },
                Group {
                    units: BTreeSet::from([UnitId::new(index as u32 + 1)]),
                    ..default()
                },
            )
        })
        .collect::<Vec<_>>();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1), FactionId::SideA, false);
        let candidates = local_candidates(
            &groups
                .iter()
                .map(|(key, group)| (*key, group))
                .collect::<Vec<_>>(),
            Vec2::ZERO,
            &selection,
        );
        assert_eq!(candidates.len(), GROUPS_PER_HEX);
        assert_eq!(
            candidates[0].filter.group.unwrap().activity,
            Activity::Holding
        );
        assert_eq!(
            candidates[1].filter.group.unwrap().activity,
            Activity::Routed
        );
        assert!(candidates[2].text.contains("! +3 groups"));
        assert!(candidates[2].filter.group.is_none());
        assert_eq!(selection.selected_unit(), Some(UnitId::new(1)));
        let mut tray = StackTrayState::default();
        inspect_counter(candidates[2].filter, &mut selection, &mut tray);
        assert_eq!(selection.selected_unit(), Some(UnitId::new(1)));
    }

    #[test]
    fn micro_stack_layout_avoids_engagement_and_other_stack_hit_regions() {
        let viewport = Vec2::new(1366.0, 768.0);
        let point = Vec2::new(650.0, 320.0);
        let rect = place_stack(point, 3, viewport, &[], &[]).unwrap();
        let marker = CounterRegion {
            min: Vec2::new(580.0, 280.0),
            max: Vec2::new(720.0, 333.0),
        };
        assert!(!rect.overlaps(marker));
        let shifted = place_stack(point, 3, viewport, &[rect], &[]).unwrap();
        assert!(!shifted.overlaps(rect));
        let covered = CounterRegion {
            min: Vec2::ZERO,
            max: viewport,
        };
        assert!(
            place_stack(point, 3, viewport, &[covered], &[]).is_none(),
            "a suppressed local stack is routed to crowded-stack navigation"
        );
        for viewport in [Vec2::new(1366.0, 768.0), Vec2::new(1920.0, 1080.0)] {
            let logical = viewport / 1.5;
            let placed = place_stack(logical * 0.5, 3, logical, &[], &[]).unwrap();
            assert!(placed.min.cmpge(Vec2::ZERO).all());
            assert!(placed.max.cmple(logical).all());
        }
    }

    #[test]
    fn micro_stack_overflow_searches_free_space_after_all_preferred_slots_are_blocked() {
        let viewport = Vec2::new(1366.0, 768.0) / 1.25;
        let preferred = [
            Vec2::new(
                (viewport.x - COUNTER_LABEL_SIZE.x) * 0.5,
                viewport.y - 158.0,
            ),
            Vec2::new((viewport.x - COUNTER_LABEL_SIZE.x) * 0.5, 90.0),
            Vec2::new(viewport.x - COUNTER_LABEL_SIZE.x - 12.0, viewport.y - 158.0),
        ];
        let mut obstacles = preferred
            .into_iter()
            .map(|min| CounterRegion {
                min,
                max: min + COUNTER_LABEL_SIZE,
            })
            .collect::<Vec<_>>();
        obstacles.extend([
            // Existing OOB and clock surfaces leave a usable top map gap.
            CounterRegion {
                min: Vec2::ZERO,
                max: Vec2::new(404.0, viewport.y),
            },
            CounterRegion {
                min: Vec2::new(viewport.x - 300.0, 0.0),
                max: Vec2::new(viewport.x, 80.0),
            },
        ]);
        let rect = crowded_navigation_rect(viewport, &obstacles);
        assert!(obstacles.iter().all(|obstacle| !rect.overlaps(*obstacle)));
        assert!(rect.min.cmpge(Vec2::ZERO).all());
        assert!(rect.max.cmple(viewport).all());
        assert_eq!(rect, crowded_navigation_rect(viewport, &obstacles));
        assert!(rect.min.x >= 404.0 && rect.max.x <= viewport.x - 300.0);
    }

    #[test]
    fn micro_stack_macro_visibility_hides_retained_widgets_without_mutating_authority() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut app = App::new();
        app.insert_resource(simulation);
        app.init_resource::<MicroStackCache>();
        app.init_resource::<MicroCounterHover>();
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
                Text::new("old"),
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
}
