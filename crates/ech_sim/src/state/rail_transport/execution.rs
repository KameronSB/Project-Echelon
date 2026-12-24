use super::*;
use RailPhase::*;

impl GameState {
    /// Ordered due work only. In particular, a long leg has no per-tick
    /// passenger scan. All leases are released before the next event is chosen.
    pub(crate) fn advance_rail_transport(&mut self) -> Vec<UnitId> {
        let now = self.clock.elapsed().value();
        let mut changed = Vec::new();
        while let Some(&(due, id)) = self.rail_transport.index.due.first()
            && due <= now
            && now < u64::MAX
        {
            let Some(old) = self.rail_transport.take(id) else {
                break;
            };
            let mut ticket = old.clone();
            ticket.unstarted = false;
            ticket.updated = now;
            ticket.waiting = None;
            ticket.platform = None;
            match self.step_train(&mut ticket) {
                Ok(None) => {}
                result => {
                    let delay = match result {
                        Ok(delay) => delay.unwrap_or(1),
                        Err(reason) => {
                            ticket.waiting = Some(reason);
                            RETRY
                        }
                    };
                    ticket.due = now.saturating_add(delay.max(1));
                    self.rail_transport.put(ticket);
                }
            }
            self.rail_transport.retire(&old);
            changed.push(id);
        }
        changed
    }

    /// Some(delay) schedules a new event. None leaves the player hold in place.
    fn step_train(&mut self, t: &mut RailTransport) -> Result<Option<u64>, RailRefusal> {
        let id = t.unit_id;
        let Some(unit) = self.unit(id) else {
            return Ok(None);
        };
        let (faction, position) = (unit.faction(), unit.position());
        // A defender can lawfully enter combat while marching or loading.
        if !t.aboard()
            && (self.engagement_for_unit(id).is_some()
                || unit.disposition() != UnitDisposition::Active)
        {
            return Ok(None);
        }
        let Some(route) = self.rail_transport.routes.get(&t.route) else {
            return Err(RailRefusal::Closed);
        };
        match t.phase {
            Assembly if position != route.embark => {
                let remaining =
                    route.ticks + 2 * HANDLING + route.disembark.distance_to(t.target) * 6;
                let delay = self.rail_ground_leg(id, route.embark)?;
                t.eta_ticks = delay + remaining;
                Ok(Some(delay))
            }
            Assembly | Queued => {
                t.phase = Queued;
                if position != route.embark || !self.rail_route_open(faction, route) {
                    return Err(RailRefusal::Closed);
                }
                let station = self
                    .railway()
                    .station_at(position)
                    .ok_or(RailRefusal::NoStation)?;
                if self.rail_station_load(station.id) >= station.capacity {
                    return Err(RailRefusal::StationFull);
                }
                let edge = route
                    .edges
                    .first()
                    .and_then(|&e| self.railway().edge(e))
                    .ok_or(RailRefusal::Closed)?;
                if self.rail_edge_load(edge.id) >= edge.capacity {
                    return Err(RailRefusal::EdgeFull);
                }
                t.platform = Some(station.id);
                t.phase = Loading;
                t.eta_ticks =
                    route.ticks + 2 * HANDLING + route.disembark.distance_to(t.target) * 6;
                Ok(Some(HANDLING))
            }
            Loading => {
                t.phase = Queued;
                if position != route.embark || !self.rail_route_open(faction, route) {
                    return Err(RailRefusal::Closed);
                }
                let duration = self.start_segment(t, faction)?;
                self.board_passenger(id, position, faction)?;
                t.phase = Transit;
                t.eta_ticks = t.eta_ticks.saturating_sub(HANDLING);
                Ok(Some(duration))
            }
            Transit => self.progress_train(t, faction).map(Some),
            Unloading => {
                // The station or stack may have changed during the handling time.
                t.phase = Transit;
                let node = route
                    .nodes
                    .get(t.cursor)
                    .and_then(|&n| self.railway().node(n))
                    .ok_or(RailRefusal::NoStation)?;
                let dest = node.coord;
                self.land_passenger(id, dest, faction)?;
                t.phase = Reassembly;
                t.eta_ticks = dest.distance_to(t.target) * 6 + 1;
                Ok(Some(1))
            }
            Reassembly => self.reassemble(t, faction, position),
        }
    }

    fn start_segment(&self, t: &mut RailTransport, faction: FactionId) -> Result<u64, RailRefusal> {
        let edge = self
            .rail_transport
            .routes
            .get(&t.route)
            .and_then(|r| r.edges.get(t.cursor))
            .and_then(|&id| self.railway().edge(id))
            .ok_or(RailRefusal::Closed)?;
        if !self.rail_edge_open(faction, edge.id) {
            return Err(RailRefusal::Closed);
        }
        if self.rail_edge_load(edge.id) >= edge.capacity {
            return Err(RailRefusal::EdgeFull);
        }
        t.edge = Some(edge.id);
        Ok(edge.ticks)
    }

    fn progress_train(
        &self,
        t: &mut RailTransport,
        faction: FactionId,
    ) -> Result<u64, RailRefusal> {
        if let Some(edge) = t.edge {
            // Completion requires a continuous legal segment. If the segment
            // closes, hold its capacity until access returns. Cancellation can
            // fall back to the last confirmed friendly station after this leg.
            if self.rail_edge_open(faction, edge) {
                t.cursor += 1;
                if let Some(next) = t.redirect.take() {
                    t.route = next;
                    t.cursor = 0;
                }
            } else {
                let can_stop = t.cancelling
                    && self
                        .rail_transport
                        .routes
                        .get(&t.route)
                        .and_then(|route| route.nodes.get(t.cursor))
                        .and_then(|&n| self.railway().node(n))
                        .is_some_and(|node| {
                            node.station && self.rail_cell_open(faction, node.coord)
                        });
                if !can_stop {
                    return Err(RailRefusal::Closed);
                }
            }
            t.edge = None;
            t.eta_ticks = t
                .eta_ticks
                .saturating_sub(self.railway().edge(edge).map_or(0, |e| e.ticks));
        }
        let route = self
            .rail_transport
            .routes
            .get(&t.route)
            .ok_or(RailRefusal::Closed)?;
        let node = route
            .nodes
            .get(t.cursor)
            .and_then(|&n| self.railway().node(n))
            .ok_or(RailRefusal::Closed)?;
        if !self.rail_cell_open(faction, node.coord) {
            return Err(RailRefusal::Closed);
        }
        if node.station && (t.cancelling || t.cursor == route.edges.len()) {
            if self.rail_station_load(node.id) >= node.capacity {
                return Err(RailRefusal::StationFull);
            }
            if self.blocking_occupant_for(t.unit_id, node.coord).is_some() {
                return Err(RailRefusal::GroundBlocked);
            }
            t.platform = Some(node.id);
            t.phase = Unloading;
            t.eta_ticks = HANDLING
                + if t.cancelling {
                    0
                } else {
                    node.coord.distance_to(t.target) * 6
                };
            return Ok(HANDLING);
        }
        self.start_segment(t, faction)
    }

    fn board_passenger(
        &mut self,
        id: UnitId,
        at: MicroHexCoord,
        faction: FactionId,
    ) -> Result<(), RailRefusal> {
        let stack = self
            .occupancy
            .get_mut(&at)
            .ok_or(RailRefusal::Unavailable)?;
        let index = stack
            .binary_search(&id)
            .map_err(|_| RailRefusal::Unavailable)?;
        let unit = self.units.get_mut(&id).ok_or(RailRefusal::Unavailable)?;
        unit.set_rail_transit(true);
        stack.remove(index);
        if stack.is_empty() {
            self.occupancy.remove(&at);
        }
        self.contact.remove_influence(at, faction);
        self.recovery_candidates.remove(&id);
        self.rail_presence_changed(id, at);
        Ok(())
    }

    fn land_passenger(
        &mut self,
        id: UnitId,
        at: MicroHexCoord,
        faction: FactionId,
    ) -> Result<(), RailRefusal> {
        if !self.rail_cell_open(faction, at) {
            return Err(RailRefusal::Closed);
        }
        if self.blocking_occupant_for(id, at).is_some() {
            return Err(RailRefusal::GroundBlocked);
        }
        let stack = self.occupancy.entry(at).or_default();
        let index = stack
            .binary_search(&id)
            .err()
            .ok_or(RailRefusal::Unavailable)?;
        let unit = self.units.get_mut(&id).ok_or(RailRefusal::Unavailable)?;
        unit.set_position(at);
        unit.set_rail_transit(false);
        stack.insert(index, id);
        self.contact.add_influence(at, faction);
        self.rail_presence_changed(id, at);
        Ok(())
    }

    fn rail_presence_changed(&mut self, id: UnitId, at: MicroHexCoord) {
        self.occupancy_revision = self.occupancy_revision.saturating_add(1);
        self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        self.wake_front_lines_waiting_on_occupancy(&[at]);
        self.mark_assigned_front_line_pending(id);
        self.wake_offensives_at(&[at]);
    }

    fn rail_ground_leg(&mut self, id: UnitId, dest: MicroHexCoord) -> Result<u64, RailRefusal> {
        if let Some(order) = self.order(id).filter(|order| order.status().is_active()) {
            if order.status() != OrderStatus::Blocked {
                return Ok(order.estimated_remaining(self).value().max(1));
            }
            self.clear_order_for_engagement(id);
        }
        let unit = self.unit(id).ok_or(RailRefusal::Unavailable)?;
        let horizon = TravelTicks::new(MAX_GROUND_TICKS);
        let route = if let Some(leg) = PlannedRoute::direct_station_leg(self, unit, dest, horizon) {
            leg
        } else {
            let Ok(RoutePlan::Found(route)) =
                crate::movement::plan_friendly_route_from(self, id, unit.position(), dest, horizon)
            else {
                return Err(RailRefusal::GroundBlocked);
            };
            route
        };
        let delay = route.total_duration().value();
        let revision = self
            .order(id)
            .map_or(1, |order| order.revision().saturating_add(1));
        let order = MovementOrder::new(
            id,
            dest,
            route,
            self.clock.elapsed(),
            revision,
            UnitEntryCause::OrdinaryMovement,
            MovementPlanSource::Direct,
        );
        self.orders.insert(id, order);
        self.synchronize_movement_order_index(id);
        self.recovery_candidates.remove(&id);
        Ok(delay)
    }

    /// Retain a clear station exit. Choose a nearby friendly assembly space
    /// when several units share a click. Bound the ground search independently
    /// of formation size and honour existing final-waypoint reservations.
    fn reassemble(
        &mut self,
        t: &mut RailTransport,
        faction: FactionId,
        at: MicroHexCoord,
    ) -> Result<Option<u64>, RailRefusal> {
        let id = t.unit_id;
        if t.cancelling || t.assembly_slot == Some(at) {
            return Ok(None);
        }
        if let Some(order) = self.order(id) {
            if order.status().is_active() && order.status() != OrderStatus::Blocked {
                return Ok(Some(order.estimated_remaining(self).value().max(1)));
            }
            if order.status() == OrderStatus::Blocked {
                self.clear_order_for_engagement(id);
            }
        }
        if !self.rail_cell_open(faction, t.target) {
            return Err(RailRefusal::FriendlyGround);
        }
        let mut seen = BTreeSet::from([t.target]);
        let mut cells = std::collections::VecDeque::from([t.target]);
        let mut attempts = 0;
        while let Some(cell) = cells.pop_front() {
            if cell.distance_to(t.target) > 7 {
                break;
            }
            if !self.rail_cell_open(faction, cell) {
                continue;
            }
            if let Some(neighbours) = cell.checked_neighbours() {
                cells.extend(neighbours.into_iter().filter(|&next| seen.insert(next)));
            }
            let limit = if self.railway().station_at(cell).is_some() {
                1
            } else {
                3
            };
            let inbound = self.inbound_movement_order_ids_at(cell).take(limit).count();
            if self
                .occupants_at(cell)
                .iter()
                .filter(|&&other| other != id)
                .count()
                + inbound
                >= limit
            {
                continue;
            }
            if cell == at {
                return Ok(None);
            }
            if let Ok(delay) = self.rail_ground_leg(id, cell) {
                t.assembly_slot = Some(cell);
                t.eta_ticks = delay;
                return Ok(Some(delay));
            }
            attempts += 1;
            if attempts >= 4 {
                break;
            }
        }
        Err(RailRefusal::GroundBlocked)
    }
}
