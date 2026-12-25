//! Friendly-only strategic movement. The normal movement order owns the physical
//! route, waypoints and reservations. This overlay retains timing and queued
//! strategic routes so activation never repeats long-distance searches.
use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::*;

/// Only a pure loading or reassembly countdown can skip strength and
/// recovery refresh. Travel still passes through ordinary movement.
pub(super) enum TransportStep {
    Travel,
    Countdown,
    Changed,
}

/// Host rules for V1 transport. One tick is fifteen simulation minutes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RedeploymentRules {
    pub speed_multiplier: u16,
    pub preparation_ticks: u16,
    pub reassembly_ticks: u16,
    pub organisation_cap_percent: u16,
}

impl Default for RedeploymentRules {
    fn default() -> Self {
        Self {
            speed_multiplier: 3,
            preparation_ticks: 3,
            reassembly_ticks: 3,
            organisation_cap_percent: 30,
        }
    }
}

impl RedeploymentRules {
    fn cap(self, unit: &Unit) -> u16 {
        (u32::from(unit.maximum_organisation().value()) * u32::from(self.organisation_cap_percent)
            / 100)
            .max(1) as u16
    }

    fn valid(self) -> bool {
        self.speed_multiplier > 0
            && self.preparation_ticks > 0
            && self.reassembly_ticks > 0
            && (1..=100).contains(&self.organisation_cap_percent)
    }
}

/// A journey remains observable through its final manual hold.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RedeploymentPhase {
    Preparing,
    Travelling,
    Reassembling,
    Interrupted,
    Arrived,
}

/// Read-only progress for the current leg. ETA excludes future congestion.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RedeploymentStatus {
    pub phase: RedeploymentPhase,
    pub destination: MicroHexCoord,
    pub eta: TravelTicks,
    pub completed_edges: usize,
    pub total_edges: usize,
    /// Occupied edge during travel or the first unsafe cell after interruption.
    pub blocked_at: Option<MicroHexCoord>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FriendlyEdge {
    revision: u64,
    from: MicroHexCoord,
    next: Option<MicroHexCoord>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Transit {
    phase: RedeploymentPhase,
    delay: u16,
    travel: TravelTicks,
    #[serde(skip)]
    friendly: NonAuthoritative<Option<FriendlyEdge>>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Transport {
    rules: RedeploymentRules,
    active: BTreeMap<UnitId, Transit>,
    queued: BTreeMap<UnitId, VecDeque<PlannedRoute>>,
    held: BTreeMap<UnitId, RedeploymentStatus>,
}

impl Transport {
    pub(crate) fn present(&self) -> bool {
        !self.active.is_empty()
            || !self.queued.is_empty()
            || !self.held.is_empty()
            || self.rules != RedeploymentRules::default()
    }

    pub(super) fn active(&self, id: UnitId) -> bool {
        self.active.contains_key(&id)
    }

    pub(super) fn clear(&mut self, id: UnitId) {
        self.active.remove(&id);
        self.queued.remove(&id);
        self.held.remove(&id);
    }

    /// Called at the ordinary movement index publication boundary. Keep the
    /// overlay across appends, release it on accepted replacement or combat.
    pub(super) fn synchronize(&mut self, id: UnitId, order: Option<&MovementOrder>) {
        if self.held.is_empty() && self.active.is_empty() && self.queued.is_empty() {
            return;
        }
        self.held.remove(&id);
        if order.and_then(MovementOrder::front_entry_cause) != Some(UnitEntryCause::Redeployment) {
            self.active.remove(&id);
        }
        if self.queued.contains_key(&id)
            && !order.is_some_and(|o| {
                o.waypoints()
                    .skip(1)
                    .any(|w| w.entry_cause() == UnitEntryCause::Redeployment)
            })
        {
            self.queued.remove(&id);
        }
    }
}

impl GameState {
    /// Changes host tuning only outside live strategic journeys.
    pub fn set_redeployment_rules(&mut self, rules: RedeploymentRules) -> bool {
        if !rules.valid() || !self.transport.active.is_empty() || !self.transport.queued.is_empty()
        {
            return false;
        }
        self.transport.rules = rules;
        true
    }

    #[must_use]
    pub fn redeployment_rules(&self) -> RedeploymentRules {
        self.transport.rules
    }

    /// Stable active IDs, excluding finished holds and future waypoints.
    pub fn redeploying_units(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.transport.active.keys().copied()
    }

    /// Uses the retained leg and countdown only, independent of route length.
    #[must_use]
    pub fn redeployment(&self, id: UnitId) -> Option<RedeploymentStatus> {
        if let Some(status) = self.transport.held.get(&id) {
            return Some(*status);
        }
        let transit = self.transport.active.get(&id)?;
        let order = self.order(id)?;
        let leg = order.active_route()?;
        let mut ticks = u64::from(transit.delay);
        if transit.phase != RedeploymentPhase::Reassembling {
            ticks += u64::from(self.transport.rules.reassembly_ticks);
            ticks = ticks.saturating_add(
                transit
                    .travel
                    .value()
                    .saturating_sub(leg.progress_ticks().value())
                    .max(leg.ticks_remaining_on_edge().value()),
            );
        }
        Some(RedeploymentStatus {
            phase: transit.phase,
            destination: order.front_waypoint()?,
            eta: TravelTicks::new(ticks),
            completed_edges: leg.edge_index(),
            total_edges: leg.route().path().len().saturating_sub(1),
            blocked_at: (order.status() == OrderStatus::Blocked)
                .then(|| leg.next_coordinate())
                .flatten(),
        })
    }

    pub(super) fn redeploy(
        &mut self,
        ids: &[UnitId],
        target: MicroHexCoord,
        append: bool,
    ) -> CommandResult {
        use GroupUnitFailureReason as Failure;
        let mut result = GroupAreaMoveResult::default();
        let ids: BTreeSet<_> = ids.iter().copied().collect();
        let side = ids.iter().find_map(|id| self.unit(*id).map(Unit::faction));
        let reject = if ids.len() > crate::RELOCATION_MAX_PARTICIPANTS {
            Some(Failure::GroupSizeLimitExceeded)
        } else if ids
            .iter()
            .filter_map(|id| self.unit(*id))
            .any(|u| Some(u.faction()) != side)
        {
            Some(Failure::WrongFaction)
        } else if self
            .map
            .get(target)
            .is_none_or(|tile| !tile.is_traversable())
            || self.control_at(target) != side.map(TerritorialControl::Controlled)
        {
            Some(Failure::InvalidTarget)
        } else {
            None
        };
        let mut origins = BTreeMap::new();
        for id in ids {
            let failed = match (self.unit(id), reject) {
                (None, _) => Failure::UnknownUnit,
                (_, Some(reason)) => reason,
                (Some(_), _) if self.engagement_for_unit(id).is_some() => Failure::AlreadyEngaged,
                (Some(unit), _) if !unit.may_manoeuvre() => Failure::CannotMove,
                (Some(unit), _) => {
                    if append
                        && self.destination_intent(id).is_some_and(|i| {
                            i.status().is_active()
                                && !matches!(
                                    i.source(),
                                    DestinationIntentSource::OffensivePlan { .. }
                                )
                        })
                    {
                        Failure::CannotMove
                    } else {
                        let origin = self
                            .appendable_plan(id, append)
                            .and_then(MovementOrder::destination)
                            .unwrap_or(unit.position());
                        if self.control_at(origin)
                            != Some(TerritorialControl::Controlled(unit.faction()))
                        {
                            Failure::NoRoute
                        } else {
                            origins.insert(id, origin);
                            continue;
                        }
                    }
                }
            };
            result.unassigned.push(GroupUnitFailure {
                unit_id: id,
                reason: failed,
            });
        }
        if let Some(side) = side.filter(|_| !origins.is_empty()) {
            let mut routes = self.redeployment_routes(&origins, target, side);
            let pace = crate::movement::mixed_pace(routes.iter().filter_map(|(&id, result)| {
                let path = result.as_ref().ok()?.path();
                (path.len() > 1 && path.first() == origins.get(&id))
                    .then(|| self.unit(id))
                    .flatten()
            }));
            for (id, origin) in origins {
                let route = routes.remove(&id).unwrap_or(Err(Failure::NoRoute));
                match route {
                    Ok(route)
                        if route.path().first() == Some(&origin) && route.path().len() > 1 =>
                    {
                        if let Some(assignment) = self.install_transport(id, route, append, pace) {
                            result.assigned.push(assignment);
                        } else {
                            result.unassigned.push(GroupUnitFailure {
                                unit_id: id,
                                reason: Failure::CannotMove,
                            });
                        }
                    }
                    other => result.unassigned.push(GroupUnitFailure {
                        unit_id: id,
                        reason: other.err().unwrap_or(Failure::CannotMove),
                    }),
                }
            }
        }
        result
            .unassigned
            .sort_unstable_by_key(|failure| failure.unit_id);
        CommandResult::GroupAreaMove(result)
    }

    fn appendable_plan(&self, id: UnitId, append: bool) -> Option<&MovementOrder> {
        self.order(id).filter(|order| {
            append
                && order.status().is_active()
                && matches!(
                    order.source(),
                    MovementPlanSource::Direct | MovementPlanSource::GroupArea
                )
        })
    }

    fn install_transport(
        &mut self,
        unit_id: UnitId,
        route: PlannedRoute,
        append: bool,
        pace: Option<[u16; 3]>,
    ) -> Option<GroupUnitAssignment> {
        let destination = *route.path().last()?;
        let travel = self.transport_travel(unit_id, &route, pace);
        let rules = self.transport.rules;
        let eta = TravelTicks::new(
            travel
                .value()
                .saturating_add(u64::from(rules.preparation_ticks))
                .saturating_add(u64::from(rules.reassembly_ticks)),
        );
        let cause = pace.map_or(
            UnitEntryCause::Redeployment,
            UnitEntryCause::PacedRedeployment,
        );
        let source = MovementPlanSource::GroupArea;
        let result = if self.appendable_plan(unit_id, append).is_some() {
            let order = self.orders.get_mut(&unit_id)?;
            order.append(destination, cause, source);
            self.transport
                .queued
                .entry(unit_id)
                .or_default()
                .push_back(route);
            CommandResult::MovementWaypointAppended {
                unit_id,
                destination,
                waypoint_count: order.waypoint_count(),
                revision: order.revision(),
            }
        } else {
            self.cancel_destination_intent_only(
                unit_id,
                DestinationIntentCancellationReason::ReplacedByMovement,
            );
            let issued_at = self.clock.elapsed();
            let revision = self
                .order(unit_id)
                .map_or(1, |order| order.revision().saturating_add(1));
            self.orders.insert(
                unit_id,
                MovementOrder::new(
                    unit_id,
                    destination,
                    route,
                    issued_at,
                    revision,
                    cause,
                    source,
                ),
            );
            self.transport.clear(unit_id);
            self.begin_transport(unit_id, travel);
            CommandResult::MovementPlanReplaced {
                unit_id,
                destination,
                issued_at,
                revision,
            }
        };
        self.synchronize_movement_order_index(unit_id);
        self.recovery_candidates.remove(&unit_id);
        self.mark_assigned_front_line_pending(unit_id);
        self.note_manual_headquarters_destination(unit_id, destination);
        Some(GroupUnitAssignment {
            unit_id,
            destination,
            result: Box::new(result),
            estimated_arrival: Some(eta),
        })
    }

    fn begin_transport(&mut self, unit_id: UnitId, travel: TravelTicks) {
        self.transport.active.insert(
            unit_id,
            Transit {
                phase: RedeploymentPhase::Preparing,
                delay: self.transport.rules.preparation_ticks,
                travel,
                friendly: NonAuthoritative::default(),
            },
        );
    }

    pub(super) fn activate_queued_redeployment(&mut self, id: UnitId) {
        let Some(route) = self
            .transport
            .queued
            .get_mut(&id)
            .and_then(VecDeque::pop_front)
        else {
            self.clear_movement_plan(id);
            return;
        };
        if self
            .transport
            .queued
            .get(&id)
            .is_some_and(VecDeque::is_empty)
        {
            self.transport.queued.remove(&id);
        }
        let travel = self.transport_travel(
            id,
            &route,
            self.order(id).and_then(MovementOrder::march_pace),
        );
        if let Some(order) = self.orders.get_mut(&id) {
            order.set_active_route(Some(route));
            order.set_status(OrderStatus::Waiting);
            order.set_block_reason(None);
        }
        self.begin_transport(id, travel);
    }

    fn transport_travel(
        &self,
        id: UnitId,
        route: &PlannedRoute,
        pace: Option<[u16; 3]>,
    ) -> TravelTicks {
        TravelTicks::new(route.path().windows(2).fold(0u64, |cost, pair| {
            cost.saturating_add(
                self.transport_edge_duration(id, pair[0], pair[1], pace)
                    .value(),
            )
        }))
    }

    /// Keep full friction and crossing costs. In contact, use ordinary speed
    /// for the whole edge, including the departure from a defended sector.
    pub(super) fn transport_edge_duration(
        &self,
        id: UnitId,
        from: MicroHexCoord,
        to: MicroHexCoord,
        pace: Option<[u16; 3]>,
    ) -> TravelTicks {
        // Admission prices the route before the transport order exists. Use
        // the full river charge even when a local engineer is ready.
        let Some(cost) = self.adjacent_travel_cost_for(id, from, to, false) else {
            return TravelTicks::new(1);
        };
        let delay = pace
            .and_then(|pace| {
                Some(crate::movement::pace_delay(
                    self.unit(id)?,
                    self.map.get(to)?.terrain(),
                    pace,
                ))
            })
            .unwrap_or_default();
        if cost.contact_friction != TravelTicks::ZERO
            || (self.contact_friction().delay() == TravelTicks::ZERO
                && self.unit(id).is_some_and(|unit| {
                    self.has_hostile_adjacent(unit.faction(), from)
                        || self.has_hostile_adjacent(unit.faction(), to)
                }))
        {
            return TravelTicks::new(cost.total.value().saturating_add(delay));
        }
        let speed = u64::from(self.transport.rules.speed_multiplier);
        TravelTicks::new(
            cost.terrain_and_elevation
                .value()
                .saturating_add(delay)
                .div_ceil(speed)
                .saturating_add(cost.river_crossing.value()),
        )
    }

    /// Consume loading and unloading here. Travelling units use the same
    /// adjacent movement, occupancy retry and engagement code as a march.
    pub(super) fn step_redeployment(
        &mut self,
        id: UnitId,
        next: Option<MicroHexCoord>,
    ) -> TransportStep {
        let Some(transit) = self.transport.active.get_mut(&id) else {
            self.clear_movement_plan(id);
            return TransportStep::Changed;
        };
        let Some(unit) = self.units.get(&id) else {
            return TransportStep::Changed;
        };
        let faction = unit.faction();
        let friendly = Some(TerritorialControl::Controlled(faction));
        let position = unit.position();
        // During a countdown the unit's faction is immutable. Recheck the
        // exact cells on an edge change, a control edit or a cold restore.
        // Saturating revision counters cease to certify unchanged input.
        let edge = FriendlyEdge {
            revision: self.control_revision,
            from: position,
            next,
        };
        let unsafe_cell = if edge.revision != u64::MAX && *transit.friendly == Some(edge) {
            None
        } else {
            let lost = std::iter::once(position)
                .chain(next)
                .find(|cell| self.control.get(cell).copied() != friendly);
            if lost.is_none() {
                *transit.friendly = Some(edge);
            }
            lost
        };
        // Placement, entry and restore reject mixed-faction stacks. The
        // mover witnesses the origin. Always test the next stack live,
        // including a hostile arrival without a change in territory.
        let unsafe_cell = unsafe_cell.or_else(|| {
            next.filter(|cell| {
                self.occupancy
                    .get(cell)
                    .and_then(|stack| stack.first())
                    .and_then(|other| self.units.get(other))
                    .is_some_and(|other| other.faction() != faction)
            })
        });
        if let Some(cell) = unsafe_cell {
            if let Some(mut status) = self.redeployment(id) {
                status.phase = RedeploymentPhase::Interrupted;
                status.blocked_at = Some(cell);
                status.eta = TravelTicks::ZERO;
                self.clear_movement_plan(id);
                self.transport.held.insert(id, status);
            }
            return TransportStep::Changed;
        }
        if transit.phase == RedeploymentPhase::Travelling {
            return TransportStep::Travel;
        }
        let loading = transit.phase == RedeploymentPhase::Preparing
            && transit.delay == self.transport.rules.preparation_ticks;
        if loading {
            self.apply_transport_cap(id);
        }
        if let Some(stage) = self.transport.active.get_mut(&id) {
            stage.delay = stage.delay.saturating_sub(1);
            if stage.delay != 0 {
                return if loading {
                    TransportStep::Changed
                } else {
                    TransportStep::Countdown
                };
            }
            if stage.phase == RedeploymentPhase::Preparing {
                stage.phase = RedeploymentPhase::Travelling;
                if let Some(order) = self.orders.get_mut(&id) {
                    order.bump_revision();
                }
                return TransportStep::Changed;
            }
        }
        let completed = self.redeployment(id);
        self.transport.active.remove(&id);
        self.finish_waypoint(id, position);
        if let Some(mut status) = completed
            && self
                .order(id)
                .is_some_and(|order| order.status() == OrderStatus::Completed)
            && !self.has_active_destination_intent(id)
        {
            status.phase = RedeploymentPhase::Arrived;
            status.eta = TravelTicks::ZERO;
            self.transport.held.insert(id, status);
        }
        TransportStep::Changed
    }

    pub(super) fn start_reassembly(&mut self, id: UnitId) {
        if let Some(stage) = self.transport.active.get_mut(&id) {
            stage.phase = RedeploymentPhase::Reassembling;
            stage.delay = self.transport.rules.reassembly_ticks;
        }
        if let Some(order) = self.orders.get_mut(&id) {
            order.set_status(OrderStatus::Moving);
            order.set_block_reason(None);
        }
    }

    fn apply_transport_cap(&mut self, id: UnitId) {
        let Some(unit) = self.units.get_mut(&id) else {
            return;
        };
        // Physical HQs have no ordinary organisation recovery by default.
        if unit.role() == UnitRole::Headquarters {
            return;
        }
        let position = unit.position();
        let cap = self.transport.rules.cap(unit);
        let loss = unit.organisation().value().saturating_sub(cap);
        if loss > 0 {
            unit.apply_combat_losses(loss, 0);
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
            self.mark_assigned_front_line_pending(id);
            self.wake_offensives_at(&[position]);
        }
    }

    /// Validate before restoring movement indexes. Do not require a presently
    /// friendly future route. Control can change between ticks and a reload
    /// must reproduce the same interruption on the next attempted step.
    pub(super) fn validate_transport(&self, max_path: usize) -> Result<(), &'static str> {
        let transport = &self.transport;
        let rules = transport.rules;
        if !rules.valid()
            || transport
                .active
                .keys()
                .chain(transport.queued.keys())
                .chain(transport.held.keys())
                .any(|id| !self.has_player_order(*id) || !self.orders.contains_key(id))
        {
            return Err("invalid transport rules or ownership");
        }
        for (&id, order) in &self.orders {
            if order
                .waypoints()
                .filter_map(crate::MovementWaypoint::march_pace)
                .any(|pace| {
                    self.unit(id)
                        .is_none_or(|unit| !crate::movement::valid_pace(unit, pace))
                })
            {
                return Err("invalid mixed column pace");
            }
            let active = order.front_entry_cause() == Some(UnitEntryCause::Redeployment);
            if transport.active(id) != active {
                return Err("strategic waypoint has inconsistent transport authority");
            }
            if let Some(stage) = transport.active.get(&id) {
                let Some(leg) = order.active_route() else {
                    return Err("missing transport route");
                };
                let valid_phase = match stage.phase {
                    RedeploymentPhase::Preparing => {
                        order.status() == OrderStatus::Waiting
                            && (1..=rules.preparation_ticks).contains(&stage.delay)
                            && leg.progress_ticks() == TravelTicks::ZERO
                            && leg.edge_index() == 0
                    }
                    RedeploymentPhase::Travelling => {
                        stage.delay == 0
                            && match order.status() {
                                OrderStatus::Waiting => {
                                    leg.progress_ticks() == TravelTicks::ZERO
                                        && leg.ticks_remaining_on_edge() == TravelTicks::ZERO
                                        && leg.edge_index() == 0
                                }
                                OrderStatus::Moving => {
                                    leg.progress_ticks() != TravelTicks::ZERO
                                        && leg.ticks_remaining_on_edge() != TravelTicks::ZERO
                                }
                                OrderStatus::Blocked => {
                                    leg.ticks_remaining_on_edge() == TravelTicks::ZERO
                                        && matches!(order.block_reason(), Some(MovementBlockReason::OccupiedEdge { coordinate, .. })
                                    if Some(coordinate) == leg.next_coordinate())
                                }
                                _ => false,
                            }
                    }
                    RedeploymentPhase::Reassembling => {
                        order.status() == OrderStatus::Moving
                            && (1..=rules.reassembly_ticks).contains(&stage.delay)
                            && leg.ticks_remaining_on_edge() == TravelTicks::ZERO
                    }
                    _ => false,
                };
                let loaded = stage.phase != RedeploymentPhase::Preparing
                    || stage.delay < rules.preparation_ticks;
                let above_cap = loaded
                    && self.unit(id).is_some_and(|unit| {
                        unit.role() == UnitRole::Battalion
                            && unit.organisation().value() > rules.cap(unit)
                    });
                if !valid_phase
                    || above_cap
                    || stage.travel == TravelTicks::ZERO
                    || leg.route().path().len() < 2
                    || leg.route().path().last().copied() != order.front_waypoint()
                    || leg.has_remaining_edges() == (stage.phase == RedeploymentPhase::Reassembling)
                {
                    return Err("invalid transport cursor or phase");
                }
            }
            let queued = transport.queued.get(&id);
            if queued.is_some_and(|routes| routes.is_empty() || !order.status().is_active()) {
                return Err("invalid queued transport ownership");
            }
            let mut routes = queued.into_iter().flatten();
            let mut previous = order.front_waypoint();
            for waypoint in order.waypoints().skip(1) {
                if waypoint.entry_cause() == UnitEntryCause::Redeployment {
                    let Some(route) = routes.next() else {
                        return Err("missing queued transport route");
                    };
                    if !(2..=max_path).contains(&route.path().len())
                        || route.path().first().copied() != previous
                        || route.path().last().copied() != Some(waypoint.coordinate())
                    {
                        return Err("queued transport endpoints disagree with waypoints");
                    }
                }
                previous = Some(waypoint.coordinate());
            }
            if routes.next().is_some() {
                return Err("unowned transport route");
            }
            if let Some(status) = transport.held.get(&id) {
                let valid_hold = match status.phase {
                    RedeploymentPhase::Arrived => {
                        order.status() == OrderStatus::Completed
                            && status.blocked_at.is_none()
                            && status.completed_edges == status.total_edges
                            && self
                                .unit(id)
                                .is_some_and(|unit| unit.position() == status.destination)
                    }
                    RedeploymentPhase::Interrupted => {
                        order.status() == OrderStatus::Cancelled && status.blocked_at.is_some()
                    }
                    _ => false,
                };
                if !valid_hold
                    || status.total_edges == 0
                    || status.total_edges >= max_path
                    || status.completed_edges > status.total_edges
                    || status.eta != TravelTicks::ZERO
                {
                    return Err("invalid completed transport");
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_transport_map(&self) -> Result<(), crate::SaveError> {
        for route in self.transport.queued.values().flatten() {
            self.validate_saved_route(route)?;
        }
        for status in self.transport.held.values() {
            self.validate_saved_coordinate(status.destination)?;
            if let Some(cell) = status.blocked_at {
                self.validate_saved_coordinate(cell)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrozenSimulation, SaveMetadata, decode_save, encode_save, map_fingerprint};
    use ech_core::{Elevation, MicroHexTile, TerrainClass};

    const ID: UnitId = UnitId::new(1);

    fn cell(q: i32) -> MicroHexCoord {
        MicroHexCoord::new(q, -1)
    }

    fn fixture() -> GameState {
        let mut map = MicroHexMap::new();
        for q in -4..=8 {
            map.insert(MicroHexTile::new(
                cell(q),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = GameState::new(map);
        for q in -4..=8 {
            state
                .set_control(cell(q), TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state
            .insert_unit(Unit::new(
                ID,
                FactionId::SideA,
                "transport",
                cell(-4),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
    }

    fn send(state: &mut GameState, q: i32, append: bool) -> bool {
        let command = GameCommand::Redeploy {
            unit_ids: vec![ID],
            target: cell(q),
            append,
        };
        matches!(state.apply_command(&command), CommandResult::GroupAreaMove(group)
            if group.assigned.len() == 1 && group.assigned[0].destination == cell(q))
    }

    #[test]
    fn transport_countdowns_keep_observable_progress_and_skip_unchanged_summaries() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = crate::build_provisional_scenario(map).unwrap();
        let id = UnitId::new(1002);
        let target = MicroHexCoord::new(-4, 1);
        let command = GameCommand::Redeploy {
            unit_ids: vec![id],
            target,
            append: false,
        };
        let result = state.apply_command(&command);
        assert!(
            matches!(&result, CommandResult::GroupAreaMove(group) if group.assigned.len() == 1),
            "{result:?}"
        );
        let mut checked = [false; 2];
        for _ in 0..96 {
            let before = state.redeployment(id).unwrap();
            if before.phase == RedeploymentPhase::Arrived {
                break;
            }
            let work = state.work_diagnostics();
            let outcome = state.advance_one_tick_detailed();
            let after = state.redeployment(id).unwrap();
            let index = match before.phase {
                RedeploymentPhase::Preparing if state.clock().elapsed().value() > 1 => 0,
                RedeploymentPhase::Reassembling => 1,
                _ => continue,
            };
            if before.phase == after.phase {
                assert!(outcome.changed_units().contains(&id));
                assert!(after.eta < before.eta);
                assert_eq!(
                    state.work_diagnostics().since(work).command_summary_units,
                    0
                );
                let leaf = state.oob().battalion_formation_for_unit(id).unwrap();
                assert_eq!(
                    state.operational_summary(leaf.id()).unwrap().anchor,
                    Some(state.unit(id).unwrap().position())
                );
                checked[index] = true;
            }
        }
        assert_eq!(checked, [true; 2]);
        assert_eq!(
            state.redeployment(id).unwrap().phase,
            RedeploymentPhase::Arrived
        );
        assert_eq!(state.unit(id).unwrap().position(), target);
    }

    #[test]
    fn specialised_mixed_orders_keep_leg_pace_through_queues_and_replay() {
        let fast = UnitId::new(2);
        let mut game = fixture();
        game.insert_unit(Unit::new_battalion(
            fast,
            FactionId::SideA,
            "Scout",
            cell(-4),
            crate::BattalionType::MotorisedRecon,
        ))
        .unwrap();
        let expected = Some([6, 9, 18]);
        let mut single = game.clone();
        single.apply_command(&GameCommand::PlayerOrder {
            unit_ids: vec![fast],
            target: cell(1),
            append: false,
        });
        single.advance_ticks(3);
        assert_eq!(single.unit(fast).unwrap().position(), cell(-3));
        assert_eq!(single.order(fast).unwrap().march_pace(), None);
        let result = game.apply_command(&GameCommand::PlayerOrder {
            unit_ids: vec![fast, ID],
            target: cell(1),
            append: false,
        });
        assert!(
            matches!(result, CommandResult::GroupAreaMove(ref group) if group.assigned.len()==2),
            "{result:?}"
        );
        game.advance_ticks(3);
        for id in [ID, fast] {
            assert_eq!(game.unit(id).unwrap().position(), cell(-4));
            let order = game.order(id).unwrap();
            assert_eq!(order.march_pace(), expected);
            assert_eq!(
                order.estimated_remaining(&game).value(),
                order
                    .active_route()
                    .unwrap()
                    .route()
                    .total_duration()
                    .value()
                    - 3
            );
        }
        let result = game.apply_command(&GameCommand::Redeploy {
            unit_ids: vec![fast, ID],
            target: cell(7),
            append: true,
        });
        assert!(
            matches!(result, CommandResult::GroupAreaMove(ref group) if group.assigned.len()==2),
            "{result:?}"
        );
        game.apply_command(&GameCommand::PlayerMove {
            unit_ids: vec![fast],
            target: cell(-2),
            append: true,
        });
        let legs = game.order(fast).unwrap().waypoints().collect::<Vec<_>>();
        assert_eq!(
            legs.iter().map(|leg| leg.march_pace()).collect::<Vec<_>>(),
            vec![expected, expected, None]
        );
        assert_eq!(legs[1].entry_cause(), UnitEntryCause::Redeployment);
        assert!(!legs[1].entry_cause().permits_territorial_capture());
        let mut replay = FrozenSimulation::capture(&game)
            .unwrap()
            .restore(game.map.clone())
            .unwrap();
        let mut saw_transport = false;
        for _ in 0..115 {
            game.advance_one_tick();
            replay.advance_one_tick();
            assert_eq!(game, replay);
            if let Some(status) = game.redeployment(fast)
                && status.phase == RedeploymentPhase::Preparing
            {
                saw_transport = true;
                let order = game.order(fast).unwrap();
                assert_eq!(order.march_pace(), expected);
                let edges = order.active_route().unwrap().route().path().len() - 1;
                assert_eq!(
                    game.transport.active[&fast].travel.value(),
                    2 * edges as u64
                );
            }
        }
        assert!(saw_transport);
        assert_eq!(game.unit(fast).unwrap().position(), cell(-2));
        assert!(game.has_player_order(fast));
        game.validate_movement_order_index().unwrap();
    }

    fn restart(state: &GameState) -> GameState {
        let frozen = FrozenSimulation::capture(state).unwrap();
        let metadata = SaveMetadata {
            name: "transport".into(),
            scenario: "original".into(),
            map_fingerprint: map_fingerprint(state.map()),
            content_fingerprint: "b".repeat(64),
            player_faction: None,
            objective_demo: None,
        };
        let bytes = encode_save(&metadata, &frozen).unwrap();
        assert_eq!(
            bytes[8..12],
            crate::REDEPLOYMENT_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        let (_, snapshot) = decode_save(&bytes).unwrap();
        let restored = snapshot.restore(state.map.clone()).unwrap();
        assert_eq!(state, &restored);
        restored
    }

    #[test]
    fn warm_transport_edge_observes_territory_and_occupancy_changes_after_restore() {
        for change in 0..3 {
            let mut game = fixture();
            assert!(send(&mut game, 4, false));
            game.advance_one_tick();
            let blocked = cell(if change == 0 { -4 } else { -3 });
            if change == 2 {
                game.insert_unit(Unit::new(
                    UnitId::new(2),
                    FactionId::SideB,
                    "Screen",
                    blocked,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
            } else {
                game.set_control(blocked, TerritorialControl::Controlled(FactionId::SideB))
                    .unwrap();
            }
            let mut cold = restart(&game);
            assert_eq!(
                game.advance_one_tick_detailed(),
                cold.advance_one_tick_detailed()
            );
            assert_eq!(game, cold);
            let status = game.redeployment(ID).unwrap();
            assert_eq!(status.phase, RedeploymentPhase::Interrupted);
            assert_eq!(status.blocked_at, Some(blocked));
        }
    }

    #[test]
    fn redeployment_physical_edges_queue_handback_and_restore() {
        let mut state = fixture();
        let full = state.unit(ID).unwrap().organisation();
        assert!(send(&mut state, 0, false));
        assert!(send(&mut state, 4, true));
        assert_eq!(state.unit(ID).unwrap().organisation(), full);
        assert_eq!(state.redeployment(ID).unwrap().eta.value(), 14);
        assert!(state.has_player_order(ID));
        assert!(!state.set_redeployment_rules(RedeploymentRules::default()));
        let mut replay = restart(&state);
        for tick in 1..=28 {
            let outcome = state.advance_one_tick_detailed();
            assert_eq!(outcome, replay.advance_one_tick_detailed());
            assert_eq!(state, replay);
            assert!(outcome.changed_units().contains(&ID));
            if [1, 5, 11, 14, 18, 27, 28].contains(&tick) {
                replay = restart(&state);
            }
            assert_eq!(
                state.unit(ID).unwrap().position(),
                cell(-4 + 4 * ((tick - 1) / 14) + ((((tick - 1) % 14 + 1) - 3) / 2).clamp(0, 4))
            );
        }
        assert_eq!(
            state.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Arrived
        );
        assert!(state.has_player_order(ID));
        assert!(state.unit(ID).unwrap().organisation() < full);
        state.advance_ticks(240);
        assert_eq!(state.unit(ID).unwrap().organisation(), full);
        state.apply_command(&GameCommand::ResumePlan { unit_ids: vec![ID] });
        assert!(!state.has_player_order(ID));
        assert_eq!(state.redeployment(ID), None);
        assert!(!state.transport.present());
    }

    #[test]
    fn redeployment_rejection_preserves_progress_and_interruption_drops_onward_queue() {
        let mut state = fixture();
        assert!(send(&mut state, 4, false));
        state.advance_ticks(6);
        assert!(matches!(
            state.apply_command(&GameCommand::PlayerMove {
                unit_ids: vec![ID],
                target: cell(6),
                append: true
            }),
            CommandResult::MovementWaypointAppended { .. }
        ));
        state
            .set_control(cell(-2), TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        let prior = state.clone();
        assert!(!send(&mut state, -2, false));
        assert_eq!(state, prior);
        let mut replay = restart(&state);
        state.advance_ticks(30);
        replay.advance_ticks(30);
        assert_eq!(state, replay);
        assert_eq!(state.unit(ID).unwrap().position(), cell(-3));
        let halt = state.redeployment(ID).unwrap();
        assert_eq!(halt.phase, RedeploymentPhase::Interrupted);
        assert_eq!(halt.blocked_at, Some(cell(-2)));
        assert!(state.has_player_order(ID));
        assert_eq!(state.order(ID).unwrap().waypoint_count(), 0);
        assert!(state.validate_movement_order_index().is_ok());
        let mut redirected = restart(&state);
        assert!(send(&mut redirected, -4, false));
        redirected.apply_command(&GameCommand::ClearMovementPlan { unit_id: ID });
        assert!(redirected.has_player_order(ID));
        assert_eq!(redirected.redeployment(ID), None);
    }

    #[test]
    fn redeployment_mixed_queue_obeys_speeds_and_low_organisation() {
        let mut state = fixture();
        let unit = state.units.get_mut(&ID).unwrap();
        unit.set_combat_state_for_test(
            crate::Organisation::new(3),
            unit.strength(),
            UnitDisposition::Active,
        );
        let ordinary = |q, append| GameCommand::PlayerMove {
            unit_ids: vec![ID],
            target: cell(q),
            append,
        };
        state.apply_command(&ordinary(-3, false));
        assert!(send(&mut state, 1, true));
        state.apply_command(&ordinary(2, true));
        assert!(state.redeployment(ID).is_none());
        let mut state = restart(&state);
        state.advance_ticks(6);
        assert_eq!(
            state.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Preparing
        );
        state.advance_ticks(13);
        assert_eq!(
            state.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Reassembling
        );
        assert_eq!(state.unit(ID).unwrap().organisation().value(), 3);
        state.advance_ticks(6);
        assert_eq!(state.unit(ID).unwrap().position(), cell(1));
        assert_eq!(state.redeployment(ID), None);
        state.advance_one_tick();
        assert_eq!(state.unit(ID).unwrap().position(), cell(2));
        assert!(state.has_player_order(ID));
    }

    fn queue_attack(state: &mut GameState) {
        state
            .set_control(cell(1), TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(2),
                FactionId::SideB,
                "defender",
                cell(1),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        assert!(send(state, 0, false));
        assert!(matches!(state.apply_command(&GameCommand::PlayerOrder {
            unit_ids: vec![ID],
            target: cell(1),
            append: true,
        }), CommandResult::GroupAreaAdvance(result) if result.assigned.len() == 1));
    }

    #[test]
    fn redeployment_contact_and_queued_attack_wait_for_reassembly() {
        let mut state = fixture();
        let rules = RedeploymentRules {
            preparation_ticks: 2,
            reassembly_ticks: 5,
            speed_multiplier: 6,
            organisation_cap_percent: 20,
        };
        assert!(state.set_redeployment_rules(rules));
        assert!(!state.set_redeployment_rules(RedeploymentRules {
            speed_multiplier: 0,
            ..rules
        }));
        queue_attack(&mut state);
        // Three clear one-tick edges, then a full six plus eight in contact.
        assert_eq!(state.redeployment(ID).unwrap().eta.value(), 24);
        state.advance_ticks(23);
        assert_eq!(
            state.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Reassembling
        );
        assert_eq!(state.engagement_for_unit(ID), None);
        let mut state = restart(&state);
        assert_eq!(state.redeployment_rules(), rules);
        assert_eq!(
            state.unit(ID).unwrap().organisation().value(),
            rules.cap(state.unit(ID).unwrap())
        );
        state.advance_one_tick();
        assert_eq!(state.redeployment(ID), None);
        assert!(state.engagement_for_unit(ID).is_some());
        let prior = state.clone();
        assert!(!send(&mut state, -1, false));
        assert_eq!(state, prior);
        assert!(state.validate_combat_indexes().is_ok());
    }

    #[test]
    fn redeployment_queue_cannot_turn_a_congested_transport_edge_into_an_attack() {
        let mut state = fixture();
        queue_attack(&mut state);
        for id in 3..=6 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    "blocking",
                    cell(-3),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state.advance_ticks(5);
        assert_eq!(state.redeployment(ID).unwrap().blocked_at, Some(cell(-3)));
        let mut state = restart(&state);
        for id in 3..=6 {
            state.defeat_unit(UnitId::new(id));
        }
        state
            .set_control(cell(-3), TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
        state
            .insert_unit(Unit::new(
                UnitId::new(7),
                FactionId::SideB,
                "intercept",
                cell(-3),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        // Reproduce a change after movement, before the same tick's intent pass.
        assert!(state.process_destination_intent(ID).is_empty());
        state.advance_one_tick();
        assert_eq!(
            state.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Interrupted
        );
        assert_eq!(state.engagement_for_unit(ID), None);
        assert!(!state.has_active_destination_intent(ID));
    }

    #[test]
    fn redeployment_rejects_forged_timing_and_orphaned_queued_routes() {
        let mut state = fixture();
        assert!(send(&mut state, 1, false));
        assert!(send(&mut state, 4, true));
        let mut forged = state.clone();
        forged.transport.active.get_mut(&ID).unwrap().delay = u16::MAX;
        assert!(FrozenSimulation::capture(&forged).is_err());
        forged.transport.active.get_mut(&ID).unwrap().delay = 1;
        assert!(FrozenSimulation::capture(&forged).is_err());
        state.transport.queued.clear();
        assert!(FrozenSimulation::capture(&state).is_err());
    }
}
