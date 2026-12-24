use super::*;
use crate::relocation::RelocationReleaseReason;

#[derive(Clone, Copy, Eq, Ord, PartialOrd, PartialEq)]
enum Origin {
    Ground(MicroHexCoord),
    Node(RailNodeId),
}

/// One command can include several administrative or attached branches. The
/// route belongs to the journey, the batch to the issuing operational cohort.
#[derive(Default)]
struct Dispatch {
    searches: BTreeMap<(FactionId, Origin), Result<u64, RailRefusal>>,
    pairs: BTreeMap<(FactionId, MicroHexCoord, MicroHexCoord), u64>,
    batches: BTreeMap<(Option<FormationId>, u64), u64>,
}

impl GameState {
    pub(crate) fn issue_rail_redeployment(
        &mut self,
        unit_ids: &[UnitId],
        target: MicroHexCoord,
    ) -> RailReceipt {
        let mut receipt = RailReceipt::default();
        let mut dispatch = Dispatch::default();
        for id in unit_ids.iter().copied().collect::<BTreeSet<_>>() {
            match self.admit_rail_member(id, target, &mut dispatch) {
                Ok(()) => receipt.accepted.push(id),
                Err(reason) => receipt.excluded.push((id, reason)),
            }
        }
        receipt
    }

    fn rail_origin(
        &self,
        id: UnitId,
        target: MicroHexCoord,
    ) -> Result<(FactionId, Origin), RailRefusal> {
        let unit = self.unit(id).ok_or(RailRefusal::Unavailable)?;
        if self.engagement_for_unit(id).is_some() {
            return Err(RailRefusal::Engaged);
        }
        if unit.disposition() != UnitDisposition::Active {
            return Err(RailRefusal::Unavailable);
        }
        let faction = unit.faction();
        if !self.rail_cell_open(faction, target) {
            return Err(RailRefusal::FriendlyGround);
        }
        let origin = if unit.is_in_rail_transit() {
            let t = self.rail_transport(id).ok_or(RailRefusal::Unavailable)?;
            if t.phase == RailPhase::Unloading {
                return Err(RailRefusal::Unloading);
            }
            let node = self
                .rail_transport
                .routes
                .get(&t.route)
                .and_then(|route| route.nodes.get(t.cursor + usize::from(t.edge.is_some())))
                .ok_or(RailRefusal::NoStation)?;
            Origin::Node(*node)
        } else {
            Origin::Ground(unit.position())
        };
        Ok((faction, origin))
    }

    fn dispatch_route(
        &mut self,
        faction: FactionId,
        origin: Origin,
        target: MicroHexCoord,
        dispatch: &mut Dispatch,
    ) -> Result<u64, RailRefusal> {
        if let Some(result) = dispatch.searches.get(&(faction, origin)) {
            return *result;
        }
        let search = match origin {
            Origin::Ground(cell) => self.rail_route(faction, cell, target),
            Origin::Node(node) => self.rail_route_via(faction, node, target),
        };
        let result = search.map_err(RailRefusal::from).map(|route| {
            let key = (faction, route.embark, route.disembark);
            if let Some(&id) = dispatch.pairs.get(&key)
                && self.rail_transport.routes.get(&id) == Some(&route)
            {
                return id;
            }
            let id = self.rail_transport.allocate();
            self.rail_transport.routes.insert(id, route);
            dispatch.pairs.insert(key, id);
            id
        });
        dispatch.searches.insert((faction, origin), result);
        result
    }

    fn admit_rail_member(
        &mut self,
        id: UnitId,
        target: MicroHexCoord,
        dispatch: &mut Dispatch,
    ) -> Result<(), RailRefusal> {
        let (faction, origin) = self.rail_origin(id, target)?;
        let route_id = self.dispatch_route(faction, origin, target, dispatch)?;
        let route = self
            .rail_transport
            .routes
            .get(&route_id)
            .ok_or(RailRefusal::NoRoute)?;
        let mut eta = route
            .ticks
            .saturating_add(HANDLING)
            .saturating_add(route.disembark.distance_to(target).saturating_mul(6));
        if let Origin::Ground(cell) = origin {
            eta = eta.saturating_add(HANDLING + cell.distance_to(route.embark).saturating_mul(6));
        }
        let cohort = self
            .oob
            .battalion_formation_for_unit(id)
            .and_then(|leaf| self.oob.effective_parent(leaf.id(), self.clock.elapsed()))
            .or_else(|| self.oob.hq_formation_for_unit(id))
            .map(FormationRecord::id);
        let batch = *dispatch
            .batches
            .entry((cohort, route_id))
            .or_insert_with(|| self.rail_transport.allocate());
        // No previous owner or physical work is touched before route admission.
        let old = self.rail_transport.take(id);
        let now = self.clock.elapsed().value();
        let next = now.saturating_add(1);
        let ticket = if let Some(mut ticket) = old.clone().filter(RailTransport::aboard) {
            ticket.updated = now;
            ticket.batch = batch;
            ticket.cancelling = false;
            ticket.target = target;
            ticket.waiting = None;
            if ticket.edge.is_some() {
                ticket.redirect = Some(route_id);
                ticket.eta_ticks =
                    eta.saturating_add(ticket.due.saturating_sub(self.clock.elapsed().value()));
            } else {
                ticket.route = route_id;
                ticket.cursor = 0;
                ticket.due = next;
                ticket.eta_ticks = eta;
            }
            ticket
        } else {
            self.release_relocation_unit(id, RelocationReleaseReason::ManualOrder, false);
            self.release_mission_member(id);
            self.clear_order_for_engagement(id);
            self.cancel_destination_intent_only(
                id,
                DestinationIntentCancellationReason::ReplacedByMovement,
            );
            self.retain_player_order(
                id,
                Some(DestinationIntentCancellationReason::ReplacedByMovement),
            );
            self.refresh_recovery_candidate(id);
            let due = self.rail_transport.index.first_assembly_tick(next);
            RailTransport {
                unit_id: id,
                target,
                phase: RailPhase::Assembly,
                eta_ticks: eta.saturating_add(due.saturating_sub(now)),
                waiting: (due > next).then_some(RailRefusal::DispatchQueue),
                cancelling: false,
                batch,
                route: route_id,
                cursor: 0,
                redirect: None,
                edge: None,
                platform: None,
                assembly_slot: None,
                unstarted: true,
                updated: now,
                due,
            }
        };
        self.rail_transport.put(ticket);
        if let Some(old) = old {
            self.rail_transport.retire(&old);
        } else {
            self.rail_transport.index.revision =
                self.rail_transport.index.revision.saturating_add(1);
        }
        Ok(())
    }

    /// Ground cancellation is immediate. A committed train reaches the first
    /// safe station on its current path before returning physical control.
    pub(crate) fn cancel_rail_redeployment(&mut self, unit_ids: &[UnitId]) -> RailReceipt {
        let mut receipt = RailReceipt::default();
        for id in unit_ids.iter().copied().collect::<BTreeSet<_>>() {
            let Some(old) = self.rail_transport.take(id) else {
                receipt.excluded.push((id, RailRefusal::Inactive));
                continue;
            };
            if old.aboard() {
                let mut ticket = old.clone();
                ticket.cancelling = true;
                ticket.redirect = None;
                self.rail_transport.put(ticket);
            } else {
                self.clear_order_for_engagement(id);
                self.refresh_recovery_candidate(id);
                self.mark_assigned_front_line_pending(id);
            }
            self.rail_transport.retire(&old);
            receipt.accepted.push(id);
        }
        receipt
    }
}
