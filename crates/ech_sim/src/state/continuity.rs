//! Bounded geometric continuity observations; deliberately independent of logistics.
use super::defensive::{local_cells, migrated_component};
use super::*;
use crate::defensive::*;

impl GameState {
    fn friendly_local(&self, faction: FactionId, cell: MicroHexCoord) -> bool {
        self.control_at(cell) == Some(TerritorialControl::Controlled(faction))
    }
    fn local_connection(
        &self,
        faction: FactionId,
        start: MicroHexCoord,
        domain: &BTreeSet<MicroHexCoord>,
        excluded: Option<MicroHexCoord>,
    ) -> BTreeSet<MicroHexCoord> {
        let mut seen = BTreeSet::new();
        let mut frontier = BTreeSet::from([start]);
        while let Some(cell) = frontier.pop_first() {
            if Some(cell) == excluded
                || !domain.contains(&cell)
                || !self.friendly_local(faction, cell)
                || !seen.insert(cell)
            {
                continue;
            }
            frontier.extend(
                local_cells(cell, 1)
                    .into_iter()
                    .filter(|c| c.distance_to(cell) == 1 && !seen.contains(c)),
            );
        }
        seen
    }
    pub(super) fn continuity_observation(
        &self,
        faction: FactionId,
        anchor: MicroHexCoord,
        losses: &BTreeMap<MicroHexCoord, u64>,
    ) -> (DefensiveSeverity, usize, usize, bool) {
        let neighbours = local_cells(anchor, 1)
            .into_iter()
            .filter(|c| c.distance_to(anchor) == 1)
            .collect::<Vec<_>>();
        let friendly = neighbours
            .iter()
            .filter(|c| self.friendly_local(faction, **c))
            .count();
        let hostile = neighbours.iter().filter(|c| matches!(self.control_at(**c), Some(TerritorialControl::Controlled(f)) if f != faction)).count();
        let domain = local_cells(
            anchor,
            crate::DefensivePosture::Balanced.rules().continuity_radius,
        )
        .into_iter()
        .collect();
        let connected = self.local_connection(faction, anchor, &domain, None);
        // A rear anchor has no hostile neighbour and at least four actual friendly neighbours.
        let rear = connected.iter().any(|c| c.distance_to(anchor) >= 2 && {
            let around = local_cells(*c, 1);
            around.iter().filter(|n| n.distance_to(*c) == 1 && self.friendly_local(faction, **n)).count() >= 4
                && around.iter().all(|n| !matches!(self.control_at(*n), Some(TerritorialControl::Controlled(f)) if f != faction))
        });
        let recent = losses.keys().filter(|c| c.distance_to(anchor) <= 2).count();
        let severity = if neighbours.iter().all(|c| self.map.get(*c).is_some())
            && hostile >= 3
            && friendly <= 2
        {
            if !rear || (friendly <= 1 && recent > 0) || recent >= 2 {
                DefensiveSeverity::Critical
            } else {
                DefensiveSeverity::Serious
            }
        } else {
            DefensiveSeverity::Watch
        };
        (severity, friendly, hostile, rear)
    }
    pub(super) fn assess_continuity(
        &self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        now: u64,
    ) {
        let mut observations = BTreeMap::new();
        for component in &topology.components {
            // Owned responsibility and its immediate shoulders only, never arbitrary search contacts.
            for anchor in self
                .defensive_positions(record.source, component)
                .into_iter()
                .flat_map(|c| local_cells(c, 1))
                .filter(|c| self.friendly_local(record.faction, *c))
                .collect::<BTreeSet<_>>()
            {
                self.record_work(crate::WorkMetric::ContinuityEvaluations, 1);
                let (severity, friendly, hostile, rear) =
                    self.continuity_observation(record.faction, anchor, &record.losses);
                if severity != DefensiveSeverity::Watch {
                    observations.entry(anchor).or_insert(ContinuityRisk {
                        anchor,
                        component: component.id,
                        severity,
                        friendly_neighbours: friendly,
                        hostile_shoulders: hostile,
                        rear_connection: rear,
                        started_at: now,
                        quiet_since: None,
                    });
                }
            }
        }
        let quiet_ticks = record.intent.posture.rules().quiet_ticks;
        for (&anchor, previous) in &record.continuity {
            let Some(component) = migrated_component(topology, previous.component, anchor) else {
                continue;
            };
            if let Some(current) = observations.get_mut(&anchor) {
                current.started_at = previous.started_at;
                if current.severity < previous.severity {
                    current.quiet_since = Some(previous.quiet_since.unwrap_or(now));
                    if now.saturating_sub(current.quiet_since.unwrap_or(now)) < quiet_ticks {
                        current.severity = previous.severity;
                    }
                }
            } else {
                let mut retained = previous.clone();
                retained.component = component;
                retained.quiet_since = Some(previous.quiet_since.unwrap_or(now));
                if now.saturating_sub(retained.quiet_since.unwrap_or(now)) < quiet_ticks {
                    observations.insert(anchor, retained);
                }
            }
        }
        record.continuity = observations;
        for risk in record.continuity.values() {
            let Some(component) = topology.component(risk.component) else {
                continue;
            };
            let Some(anchor) = self
                .defensive_positions(record.source, component)
                .into_iter()
                .min_by_key(|c| (c.distance_to(risk.anchor), *c))
            else {
                continue;
            };
            let threat = record.threats.entry(anchor).or_insert(DefensiveThreat {
                started_at: risk.started_at,
                anchor,
                component: risk.component,
                kind: DefensiveThreatKind::Continuity,
                severity: risk.severity,
                friendly_power: 0,
                enemy_power: 0,
                recent_losses: 0,
                peak_depth: 0,
                quiet_since: risk.quiet_since,
            });
            if risk.severity >= threat.severity {
                threat.kind = DefensiveThreatKind::Continuity;
                threat.severity = risk.severity;
                threat.started_at = risk.started_at;
            }
        }
    }
    /// Recapturing this one cell joins locally disconnected friendly shoulders.
    pub(super) fn restores_local_continuity(
        &self,
        faction: FactionId,
        target: MicroHexCoord,
    ) -> bool {
        let neighbours = local_cells(target, 1)
            .into_iter()
            .filter(|c| c.distance_to(target) == 1 && self.friendly_local(faction, *c))
            .collect::<Vec<_>>();
        let Some(first) = neighbours.first() else {
            return false;
        };
        let domain = local_cells(target, 2).into_iter().collect();
        let connected = self.local_connection(faction, *first, &domain, Some(target));
        neighbours.iter().any(|cell| !connected.contains(cell))
            || (neighbours.len() >= 2 && neighbours.iter().any(|cell| {
                let around = local_cells(*cell, 1).into_iter().filter(|c| c.distance_to(*cell) == 1).collect::<Vec<_>>();
                around.iter().all(|c| self.map.get(*c).is_some())
                    && around.iter().filter(|c| self.friendly_local(faction, **c)).count() <= 2
                    && around.iter().filter(|c| matches!(self.control_at(**c), Some(TerritorialControl::Controlled(f)) if f != faction)).count() >= 3
            }))
    }
    pub(super) fn consider_automatic_fallback(
        &mut self,
        record: &DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
        now: u64,
    ) {
        if record.intent.policy != DefensivePolicy::AllowLocalWithdrawal
            || self.fallback_for_source(record.source).is_some()
            || self.player_offensive_reserves(record.source)
            || !record.active_responses.is_empty()
            || record.reserves.keys().any(|id| !self.defensive_manual(*id))
            || !record.continuity.values().any(|r| {
                r.severity == DefensiveSeverity::Critical
                    && r.quiet_since.is_none()
                    && now.saturating_sub(r.started_at) >= record.intent.posture.rules().quiet_ticks
            })
        {
            return;
        }
        let Some(component) = topology
            .primary_component()
            .filter(|_| topology.components.len() == 1)
        else {
            return;
        };
        let positions = component.positions();
        if positions.len() > 16 {
            return;
        }
        // At most twelve one/two-cell translations of the owned position chain.
        let Some(first) = positions.first().copied() else {
            return;
        };
        for (offset, depth) in local_cells(first, 1)
            .into_iter()
            .filter(|c| c.distance_to(first) == 1)
            .flat_map(|c| [(c, 1_i64), (c, 2_i64)])
        {
            self.record_work(crate::WorkMetric::FallbackCandidates, 1);
            let dq = (i64::from(offset.q()) - i64::from(first.q())) * depth;
            let dr = (i64::from(offset.r()) - i64::from(first.r())) * depth;
            let cells = positions
                .iter()
                .map(|c| {
                    Some(MicroHexCoord::new(
                        i32::try_from(i64::from(c.q()) + dq).ok()?,
                        i32::try_from(i64::from(c.r()) + dr).ok()?,
                    ))
                })
                .collect::<Option<Vec<_>>>();
            let Some(cells) = cells else {
                continue;
            };
            if cells.iter().any(|c| {
                !self.friendly_local(record.faction, *c)
                    || self
                        .continuity_observation(record.faction, *c, &record.losses)
                        .0
                        != DefensiveSeverity::Watch
            }) {
                continue;
            }
            if let crate::FallbackCommandResult::Created(id) =
                self.create_fallback(record.faction, record.owner, record.source, &cells, true)
            {
                self.set_fallback_execution(record.faction, id, crate::FallbackAction::Execute);
                break;
            }
        }
    }
}
