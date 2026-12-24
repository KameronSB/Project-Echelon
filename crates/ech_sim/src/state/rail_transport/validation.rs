use super::*;
use RailPhase::*;

impl GameState {
    /// Rebuild physical presence before restoring occupancy, contact and
    /// recovery. Nothing is inferred from a unit's last ground coordinate.
    pub(crate) fn restore_rail_transit(&mut self) -> Result<(), String> {
        let mut index = RailIndex::default();
        for (&id, t) in &self.rail_transport.active {
            if id != t.unit_id {
                return Err("rail passenger key mismatch".into());
            }
            let unit = self.units.get_mut(&id).ok_or("unknown rail passenger")?;
            if t.aboard() {
                unit.set_rail_transit(true);
            }
            index.track(t, true);
        }
        self.rail_transport.index = NonAuthoritative(index);
        Ok(())
    }

    /// Validate historical topology separately from current access. A
    /// legitimately interrupted trip must remain loadable while a line is cut.
    pub(crate) fn validate_rail_transport(&self) -> Result<(), String> {
        let state = &self.rail_transport;
        if state.active.len() > self.units.len()
            || state.routes.len() > state.active.len().saturating_mul(2)
            || state.sequence > u64::MAX / 2
            || (state.active.is_empty() && state.sequence != 0)
        {
            return Err("rail manifest budget or identity sequence invalid".into());
        }
        for (&id, route) in &state.routes {
            if id == 0 || id > state.sequence || !self.railway().validate_route(route) {
                return Err("invalid retained railway route".into());
            }
        }
        let mut rebuilt = RailIndex {
            revision: state.index.revision,
            ..Default::default()
        };
        let mut batches = BTreeMap::new();
        for (&id, t) in &state.active {
            let unit = self.unit(id).ok_or("unknown rail passenger")?;
            let key = (unit.faction(), t.target);
            if id != t.unit_id
                || t.batch == 0
                || t.batch > state.sequence
                || state.routes.contains_key(&t.batch)
                || batches
                    .insert(t.batch, key)
                    .is_some_and(|prior| prior != key)
                || !self.has_player_order(id)
                || !self.player_control_valid(id)
                || unit.is_in_rail_transit() != t.aboard()
                || unit.disposition() == UnitDisposition::Defeated
                || t.updated > self.clock.elapsed().value()
                || (t.unstarted
                    && (t.phase != Assembly
                        || self
                            .order(id)
                            .is_some_and(|order| order.status().is_active())))
                || (t.waiting == Some(RailRefusal::DispatchQueue))
                    != (t.unstarted && t.due > t.updated.saturating_add(1))
                || t.due <= self.clock.elapsed().value()
                || t.due - self.clock.elapsed().value() > MAX_GROUND_TICKS * 4
                || !self
                    .map
                    .get(t.target)
                    .is_some_and(|tile| tile.is_traversable())
            {
                return Err(format!(
                    "invalid railway owner, target or deadline for {id}"
                ));
            }
            self.validate_rail_ticket(t, unit)?;
            rebuilt.track(t, true);
        }
        if rebuilt != *state.index
            || rebuilt.references.len() != state.routes.len()
            || rebuilt
                .assembly
                .values()
                .any(|&n| n > ASSEMBLY_STARTS_PER_TICK)
            || rebuilt.edges.iter().any(|(&id, &n)| {
                self.railway()
                    .edge(id)
                    .is_none_or(|e| n > usize::from(e.capacity))
            })
            || rebuilt.stations.iter().any(|(&id, &n)| {
                self.railway()
                    .node(id)
                    .is_none_or(|s| n > usize::from(s.capacity))
            })
        {
            return Err("rail scheduler or capacity mismatch".into());
        }
        if self
            .units
            .values()
            .any(|u| u.is_in_rail_transit() && !state.active.contains_key(&u.id()))
        {
            return Err("unmanifested rail passenger".into());
        }
        Ok(())
    }

    fn validate_rail_ticket(&self, t: &RailTransport, unit: &Unit) -> Result<(), String> {
        let route = self
            .rail_transport
            .routes
            .get(&t.route)
            .ok_or("missing rail route")?;
        let node = route
            .nodes
            .get(t.cursor)
            .and_then(|&id| self.railway().node(id))
            .ok_or("invalid train position")?;
        let ground = matches!(t.phase, Assembly | Queued | Loading);
        if (ground && (t.cursor != 0 || !node.station || t.cancelling))
            || (matches!(t.phase, Queued | Loading) && unit.position() != node.coord)
            || (t.aboard()
                && (unit.disposition() != UnitDisposition::Active
                    || self.engagement_for_unit(t.unit_id).is_some()))
            || (t.phase != Transit && t.edge.is_some())
            || (t.edge.is_some() && route.edges.get(t.cursor).copied() != t.edge)
            || (t.phase != Reassembly && t.assembly_slot.is_some())
            || t.platform != matches!(t.phase, Loading | Unloading).then_some(node.id)
            || (matches!(t.phase, Unloading | Reassembly)
                && (!node.station || (!t.cancelling && t.cursor != route.edges.len())))
        {
            return Err(format!(
                "invalid railway phase or reservation for {}",
                t.unit_id
            ));
        }
        let mut destination = route.disembark;
        if let Some(id) = t.redirect {
            let alternate = self
                .rail_transport
                .routes
                .get(&id)
                .ok_or("missing rail diversion")?;
            if t.edge.is_none()
                || t.cancelling
                || alternate.nodes.first() != route.nodes.get(t.cursor + 1)
            {
                return Err("invalid diversion junction".into());
            }
            destination = alternate.disembark;
        }
        if (!t.cancelling && destination.distance_to(t.target) > 12)
            || t.assembly_slot.is_some_and(|slot| {
                slot.distance_to(t.target) > 7
                    || !self.map.get(slot).is_some_and(|tile| tile.is_traversable())
            })
        {
            return Err("invalid railway assembly area".into());
        }
        if self
            .destination_intent(t.unit_id)
            .is_some_and(|intent| intent.status().is_active())
        {
            return Err("rail passenger also owns an advance".into());
        }
        if let Some(order) = self
            .order(t.unit_id)
            .filter(|order| order.status().is_active())
        {
            let expected = match t.phase {
                Assembly => Some(route.embark),
                Reassembly => t.assembly_slot,
                _ => None,
            };
            if order.source() != MovementPlanSource::Direct
                || order.waypoint_count() != 1
                || order.destination() != expected
            {
                return Err("rail passenger also owns incompatible movement".into());
            }
        }
        Ok(())
    }
}
