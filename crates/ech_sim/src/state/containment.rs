//! Independent frontage mission admission and bounded execution.
use super::*;
use crate::containment::{
    MAX_ACTIVE_MISSIONS, MAX_CONTACT_EDGES, MAX_MISSIONS, MAX_PARTICIPANTS, MAX_POCKET_CELLS,
    REVIEW_TICKS, ROUTE_CANDIDATES, ROUTE_HORIZON, ROUTE_SEARCH_BUDGET,
};
use crate::{
    FrontComponent, FrontComponentId, FrontComponentInterior, FrontComponentKind,
    FrontTopologyChange, FrontageMission, FrontageMissionId, FrontageMissionKind as Kind,
    FrontageMissionPreview, FrontageMissionReason as Reason, FrontageMissionRejection as Reject,
    FrontageMissionRequest, FrontageMissionResult as Outcome, FrontageMissionStatus as Status,
};

impl GameState {
    #[must_use]
    pub fn frontage_mission(&self, id: FrontageMissionId) -> Option<&FrontageMission> {
        self.frontage_missions.records.get(&id)
    }

    pub fn frontage_missions(&self) -> impl Iterator<Item = &FrontageMission> {
        self.frontage_missions.records.values()
    }

    /// The active or suspended duty assigned to this exact command.
    #[must_use]
    pub fn frontage_mission_for_owner(&self, owner: FormationId) -> Option<&FrontageMission> {
        self.frontage_missions()
            .find(|m| m.request.owner == owner && m.status.retains_duty())
    }

    pub(super) fn mission_for_unit(&self, unit: UnitId) -> Option<&FrontageMission> {
        self.frontage_missions().find(|mission| {
            mission.status.retains_duty() && mission.participants.binary_search(&unit).is_ok()
        })
    }

    pub(super) fn mission_owns_unit(&self, unit: UnitId) -> bool {
        self.mission_for_unit(unit).is_some()
    }

    pub(super) fn note_mission_player_override(&mut self, result: &CommandResult) {
        if !self.frontage_missions.present() {
            return;
        }
        match result {
            CommandResult::DestinationIntentSet { unit_id, .. }
            | CommandResult::DestinationIntentAppended { unit_id, .. }
            | CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. } => {
                self.release_mission_member(*unit_id);
            }
            CommandResult::GroupAreaMove(group) | CommandResult::GroupAreaAdvance(group) => {
                for assignment in &group.assigned {
                    self.note_mission_player_override(&assignment.result);
                }
            }
            CommandResult::AttackOrder(attack) => {
                for &id in attack
                    .accepted_active
                    .iter()
                    .chain(&attack.accepted_reserve)
                {
                    self.release_mission_member(id);
                }
            }
            _ => {}
        }
    }

    pub(super) fn release_mission_member(&mut self, id: UnitId) -> bool {
        let Some(mut mission) = self.mission_for_unit(id).cloned() else {
            return false;
        };
        self.stop_mission_unit(&mut mission, id);
        mission.participants.retain(|&unit| unit != id);
        if mission.participants.is_empty() {
            mission.status = Status::Completed;
            mission.reason = Reason::OwnerUnavailable;
        }
        mission.revision = mission.revision.saturating_add(1);
        let source = mission.request.source;
        let still_assigned = mission.status.retains_duty();
        self.frontage_missions.records.insert(mission.id, mission);
        if !still_assigned {
            self.refresh_mission_parent_scope(source);
        }
        true
    }

    pub(super) fn mission_conflicts_with_formation(&self, owner: FormationId) -> bool {
        let now = self.clock.elapsed();
        self.frontage_missions().any(|mission| {
            if !mission.status.retains_duty() {
                return false;
            }
            let other = mission.request.owner;
            other == owner
                || self.oob.is_effective_ancestor_of(owner, other, now)
                || self.oob.is_effective_ancestor_of(other, owner, now)
        })
    }

    pub(super) fn eligible_mission_formation(
        &self,
        owner: FormationId,
        faction: FactionId,
    ) -> bool {
        self.oob.formation(owner).is_some_and(|formation| {
            formation.is_active()
                && formation.faction() == faction
                && formation.capabilities().is_independently_commandable()
                && !matches!(
                    formation.kind(),
                    FormationKind::Force
                        | FormationKind::ArmyGroup
                        | FormationKind::Army
                        | FormationKind::BattalionFormation
                )
        }) && self
            .oob
            .effective_parent(owner, self.clock.elapsed())
            .is_none_or(|parent| {
                matches!(
                    parent.kind(),
                    FormationKind::Force | FormationKind::ArmyGroup
                )
            })
    }

    pub(super) fn mission_component_supported(
        &self,
        component: &FrontComponent,
        primary: Option<FrontComponentId>,
        faction: FactionId,
        kind: Kind,
    ) -> bool {
        Some(component.id) != primary
            && !component.edges.is_empty()
            && component.edges.len() <= MAX_CONTACT_EDGES
            && component.edges.iter().any(|edge| {
                self.map
                    .get(edge.friendly())
                    .is_some_and(|tile| tile.is_traversable())
            })
            && crate::frontline::component_validation::validate_component(self, faction, component)
                .is_ok()
            && component.edges.iter().all(|edge| {
                self.control_at(edge.friendly()) == Some(TerritorialControl::Controlled(faction))
                    && self.control_at(edge.opposing())
                        == Some(TerritorialControl::Controlled(faction.opposite()))
            })
            && match kind {
                Kind::HoldSecondary => component.kind == FrontComponentKind::Open,
                Kind::Contain | Kind::Reduce => {
                    component.kind == FrontComponentKind::Closed
                        && component.interior
                            == Some(FrontComponentInterior::Controlled(faction.opposite()))
                }
            }
    }

    pub(super) fn mission_contact_conflict(
        &self,
        faction: FactionId,
        edges: &[FrontLineEdge],
        before: Option<FrontageMissionId>,
    ) -> bool {
        self.frontage_missions().any(|candidate| {
            before.is_none_or(|id| candidate.id < id)
                && candidate.faction == faction
                && candidate.status.retains_duty()
                && candidate.edges.iter().any(|edge| edges.contains(edge))
        })
    }

    /// Validate existing authority and list eligible current members without running a solver.
    pub fn preview_frontage_mission(
        &self,
        request: FrontageMissionRequest,
    ) -> Result<FrontageMissionPreview, Reject> {
        let source = self
            .front_line_order(request.source)
            .ok_or(Reject::UnknownSource)?;
        let faction = source.owning_faction();
        let topology = self
            .committed_frontage_topology(request.source)
            .filter(|t| t.unresolved.is_none() && t.generation == request.generation)
            .ok_or(Reject::StaleTopology)?;
        let component = topology
            .component(request.component)
            .ok_or(Reject::UnsupportedComponent)?;
        if !self.mission_component_supported(component, topology.primary, faction, request.kind) {
            return Err(Reject::UnsupportedComponent);
        }
        if !self.eligible_mission_formation(request.owner, faction) {
            return Err(Reject::IneligibleFormation);
        }
        if self.command_formation_country(source.commanding_formation())
            != self.command_formation_country(request.owner)
        {
            return Err(Reject::WrongCountry);
        }
        if topology
            .responsibilities
            .values()
            .any(|&id| id == component.id)
            || self.branch_handoff_pending(request.owner)
            || self.formation_has_operation(request.owner)
            || self.front_line_order_for_formation(request.owner).is_some()
            || self.mission_conflicts_with_formation(request.owner)
            || self.mission_contact_conflict(faction, &component.edges, None)
        {
            return Err(Reject::ExistingDuty);
        }
        if self
            .frontage_missions()
            .filter(|m| m.status.retains_duty())
            .count()
            >= MAX_ACTIVE_MISSIONS
        {
            return Err(Reject::LimitExceeded);
        }
        let mut participants = self.effective_operational_manoeuvre_battalion_ids(request.owner);
        participants.retain(|id| {
            !self.mission_owns_unit(*id)
                && !self.front_line_assignment_by_unit.contains_key(id)
                && !self.offensive.controllers.contains_key(id)
                && !self.command.reserve_by_unit.contains_key(id)
                && !self
                    .defensive
                    .records
                    .values()
                    .any(|d| d.participants.contains(id))
                && self.relocation_owner(*id).is_none()
                && !self
                    .battle_groups()
                    .any(|group| group.loans.iter().any(|loan| loan.unit_id == *id))
                && !self.defensive_manual(*id)
                && self.engagement_for_unit(*id).is_none()
                && self.order(*id).is_none_or(|o| !o.status().is_active())
                && self
                    .destination_intent(*id)
                    .is_none_or(|d| !d.status().is_active())
        });
        participants.sort_unstable();
        participants.dedup();
        if participants.is_empty() {
            return Err(Reject::NoEligibleParticipants);
        }
        if participants.len() > MAX_PARTICIPANTS {
            return Err(Reject::LimitExceeded);
        }
        Ok(FrontageMissionPreview {
            request,
            edges: component.edges.clone(),
            participants,
        })
    }

    pub(super) fn assign_frontage_mission(
        &mut self,
        actor: Option<crate::CountryId>,
        faction: FactionId,
        preview: &FrontageMissionPreview,
    ) -> Outcome {
        if self.countries.explicit && actor.is_none() {
            return Outcome::Rejected(Reject::CountryAuthorityRequired);
        }
        if self
            .front_line_order(preview.request.source)
            .is_some_and(|source| {
                source.owning_faction() != faction
                    || actor.is_some_and(|country| {
                        self.command_formation_country(source.commanding_formation())
                            != Some(country)
                            || self.command_formation_country(preview.request.owner)
                                != Some(country)
                    })
            })
        {
            return Outcome::Rejected(Reject::WrongCountry);
        }
        match self.preview_frontage_mission(preview.request) {
            Ok(current) if &current == preview => {}
            Ok(_) => return Outcome::Rejected(Reject::StalePreview),
            Err(reason) => return Outcome::Rejected(reason),
        }
        let pocket_cells = if preview.request.kind == Kind::HoldSecondary {
            Vec::new()
        } else {
            let Some(cells) = self.mission_pocket_cells(&preview.edges) else {
                return Outcome::Rejected(Reject::LimitExceeded);
            };
            cells
        };
        let Some(value) = self.frontage_missions.last_id.checked_add(1) else {
            return Outcome::Rejected(Reject::LimitExceeded);
        };
        if self.frontage_missions.records.len() >= MAX_MISSIONS {
            let retired = self
                .frontage_missions()
                .find(|m| !m.status.retains_duty())
                .map(|m| m.id);
            let Some(retired) = retired else {
                return Outcome::Rejected(Reject::LimitExceeded);
            };
            self.frontage_missions.records.remove(&retired);
        }
        let id = FrontageMissionId::new(value);
        self.frontage_missions.last_id = value;
        self.frontage_missions.records.insert(
            id,
            FrontageMission {
                id,
                request: preview.request,
                status: Status::Active,
                reason: Reason::CurrentContact,
                edges: preview.edges.clone(),
                participants: preview.participants.clone(),
                faction,
                revision: 1,
                next_review: self.clock.elapsed(),
                engagements: BTreeMap::new(),
                failed_contacts: BTreeMap::new(),
                observed_generation: Some(preview.request.generation),
                pocket_cells,
                route_cursor: 0,
            },
        );
        self.refresh_mission_parent_scope(preview.request.source);
        Outcome::Assigned(id)
    }

    // Flood only the bounded interior. The validated cut supplies every
    // prohibited adjacency. This runs at assignment, without a map-wide scan.
    fn mission_pocket_cells(&self, edges: &[FrontLineEdge]) -> Option<Vec<MicroHexCoord>> {
        let start = edges.first()?.opposing();
        let mut queued = BTreeSet::from([start]);
        let mut frontier = std::collections::VecDeque::from([start]);
        let exterior: BTreeSet<_> = edges.iter().map(|edge| edge.friendly()).collect();
        while let Some(cell) = frontier.pop_front() {
            if exterior.contains(&cell) {
                return None;
            }
            for next in cell.checked_neighbours()? {
                if self.map.get(next).is_none()
                    || edges
                        .iter()
                        .any(|edge| edge.opposing() == cell && edge.friendly() == next)
                    || !queued.insert(next)
                {
                    continue;
                }
                if queued.len() > MAX_POCKET_CELLS {
                    return None;
                }
                frontier.push_back(next);
            }
        }
        edges
            .iter()
            .all(|edge| queued.contains(&edge.opposing()))
            .then(|| queued.into_iter().collect())
    }

    pub(super) fn release_frontage_mission(
        &mut self,
        actor: Option<crate::CountryId>,
        faction: FactionId,
        id: FrontageMissionId,
        expected_revision: u64,
    ) -> Outcome {
        if self.countries.explicit && actor.is_none() {
            return Outcome::Rejected(Reject::CountryAuthorityRequired);
        }
        let Some(mission) = self.frontage_mission(id) else {
            return Outcome::Rejected(Reject::UnknownMission);
        };
        if mission.faction != faction
            || actor.is_some_and(|country| {
                self.command_formation_country(mission.request.owner) != Some(country)
            })
        {
            return Outcome::Rejected(Reject::WrongCountry);
        }
        if mission.revision != expected_revision || !mission.status.retains_duty() {
            return Outcome::Rejected(Reject::StaleMission);
        }
        let mut mission = mission.clone();
        self.stop_mission_actions(&mut mission);
        mission.status = Status::Released;
        mission.reason = Reason::ExplicitRelease;
        mission.revision = mission.revision.saturating_add(1);
        let source = mission.request.source;
        self.frontage_missions.records.insert(id, mission);
        self.refresh_mission_parent_scope(source);
        Outcome::Released(id)
    }

    pub(crate) fn mission_country(&self, id: FrontageMissionId) -> Option<crate::CountryId> {
        self.command_formation_country(self.frontage_mission(id)?.request.owner)
    }

    pub(super) fn mission_step_permitted(
        &self,
        id: FrontageMissionId,
        unit: UnitId,
        origin: MicroHexCoord,
        target: MicroHexCoord,
        cause: UnitEntryCause,
    ) -> bool {
        let Some(mission) = self.frontage_mission(id) else {
            return false;
        };
        if mission.status != Status::Active
            || mission.participants.binary_search(&unit).is_err()
            || !self.unit(unit).is_some_and(Unit::is_organised_combat_unit)
            || !self
                .oob
                .battalion_formation_for_unit(unit)
                .is_some_and(|formation| {
                    mission.request.owner == formation.id()
                        || self.oob.is_effective_ancestor_of(
                            mission.request.owner,
                            formation.id(),
                            self.clock.elapsed(),
                        )
                })
        {
            return false;
        }
        match cause {
            UnitEntryCause::FrontlineDeployment => {
                self.control_at(target) == Some(TerritorialControl::Controlled(mission.faction))
                    && self
                        .order(unit)
                        .and_then(MovementOrder::destination)
                        .is_some_and(|post| {
                            mission.edges.iter().any(|edge| edge.friendly() == post)
                        })
            }
            UnitEntryCause::OrdinaryMovement => {
                mission.request.kind == Kind::Reduce
                    && self.control_at(origin)
                        == Some(TerritorialControl::Controlled(mission.faction))
                    && self.control_at(target)
                        == Some(TerritorialControl::Controlled(mission.faction.opposite()))
                    && self
                        .committed_frontage_topology(mission.request.source)
                        .is_some_and(|topology| {
                            topology.unresolved.is_none()
                                && topology.generation == mission.request.generation
                        })
                    && mission
                        .edges
                        .iter()
                        .any(|edge| edge.friendly() == origin && edge.opposing() == target)
            }
            _ => false,
        }
    }

    pub(super) fn complete_missions_for_removed_source(&mut self, source: FrontLineOrderId) {
        let affected: Vec<_> = self
            .frontage_missions()
            .filter(|m| m.request.source == source && m.status.retains_duty())
            .map(|m| m.id)
            .collect();
        for id in affected {
            let mut mission = self.frontage_missions.records[&id].clone();
            self.stop_mission_actions(&mut mission);
            mission.status = Status::Completed;
            mission.reason = Reason::SourceRemoved;
            mission.revision = mission.revision.saturating_add(1);
            self.frontage_missions.records.insert(id, mission);
        }
    }

    pub(crate) fn validate_mission_formations(&self, oob: &OrderOfBattle) -> Result<(), String> {
        for mission in self.frontage_missions().filter(|m| m.status.retains_duty()) {
            let request = mission.request;
            let roster = oob.effective_descendant_unit_ids(request.owner, self.clock.elapsed());
            if mission.participants.iter().any(|id| !roster.contains(id)) {
                return Err("saved frontage mission has a participant outside its owner".into());
            }
            if oob
                .effective_parent(request.owner, self.clock.elapsed())
                .is_some_and(|owner| {
                    !matches!(
                        owner.kind(),
                        FormationKind::Force | FormationKind::ArmyGroup
                    )
                })
                || !oob.formation(request.owner).is_some_and(|owner| {
                    owner.faction() == mission.faction
                        && owner.is_active()
                        && owner.capabilities().is_independently_commandable()
                        && !matches!(
                            owner.kind(),
                            FormationKind::Force
                                | FormationKind::ArmyGroup
                                | FormationKind::Army
                                | FormationKind::BattalionFormation
                        )
                })
            {
                return Err("saved frontage mission has an ineligible formation".into());
            }
        }
        Ok(())
    }

    pub(super) fn validate_frontage_missions(&self) -> Result<(), String> {
        let invalid = || "invalid independent frontage mission authority".to_owned();
        let mut owned = BTreeSet::new();
        let mut owned_edges = BTreeSet::new();
        let active = self
            .frontage_missions()
            .filter(|m| m.status.retains_duty())
            .count();
        let store = &self.frontage_missions;
        if active > MAX_ACTIVE_MISSIONS
            || store.records.len() > MAX_MISSIONS
            || store.present() == store.records.is_empty()
            || store
                .records
                .last_key_value()
                .is_some_and(|(id, _)| id.value() != store.last_id)
        {
            return Err(invalid());
        }
        for (id, mission) in &store.records {
            if mission.status.retains_duty() {
                let request = mission.request;
                let Some(source) = self.front_line_orders.get(&request.source) else {
                    return Err(invalid());
                };
                let current = self.front_line_topologies.get(&request.source);
                if source.owning_faction() != mission.faction
                    || mission.participants.iter().any(|unit| {
                        self.units.get(unit).is_none_or(|u| {
                            u.faction() != mission.faction || u.role() != UnitRole::Battalion
                        })
                    })
                    || current.is_none_or(|t| t.generation < request.generation)
                    || (mission.status == Status::Active
                        && current.is_some_and(|t| {
                            t.generation == request.generation
                                && (t.unresolved.is_some()
                                    || t.primary == Some(request.component)
                                    || t.component(request.component).is_none_or(|component| {
                                        component.edges != mission.edges
                                            || match request.kind {
                                                Kind::HoldSecondary => {
                                                    component.kind != FrontComponentKind::Open
                                                }
                                                Kind::Contain | Kind::Reduce => {
                                                    component.kind != FrontComponentKind::Closed
                                                        || component.interior
                                                            != Some(
                                                                FrontComponentInterior::Controlled(
                                                                    mission.faction.opposite(),
                                                                ),
                                                            )
                                                }
                                            }
                                    }))
                        }))
                {
                    return Err(invalid());
                }
            }
            if *id != mission.id
                || id.value() == 0
                || mission.revision == 0
                || mission.edges.is_empty()
                || mission.edges.len() > MAX_CONTACT_EDGES
                || mission.participants.len() > MAX_PARTICIPANTS
                || mission.failed_contacts.len() > MAX_PARTICIPANTS
                || usize::from(mission.route_cursor) >= MAX_PARTICIPANTS
                || mission.pocket_cells.len() > MAX_POCKET_CELLS
                || mission
                    .pocket_cells
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
                || (mission.request.kind == Kind::HoldSecondary) != mission.pocket_cells.is_empty()
                || mission
                    .participants
                    .windows(2)
                    .any(|pair| pair[0] >= pair[1])
                || mission
                    .edges
                    .iter()
                    .any(|edge| edge.physical_edge().is_none())
                || mission.next_review.value()
                    > self.clock.elapsed().value().saturating_add(REVIEW_TICKS)
                || (mission.status.retains_duty()
                    && (mission.participants.is_empty()
                        || mission.participants.iter().any(|unit| !owned.insert(*unit))))
                || (mission.status == Status::Active
                    && mission
                        .edges
                        .iter()
                        .any(|edge| !owned_edges.insert((mission.faction, *edge))))
                || (mission.status != Status::Active && !mission.engagements.is_empty())
                || mission.engagements.iter().any(|(unit, combat)| {
                    mission.participants.binary_search(unit).is_err()
                        || !self.combats.get(combat).is_some_and(|c| {
                            c.attacking_faction() == mission.faction
                                && c.attackers().any(|p| p.unit_id() == *unit)
                        })
                })
            {
                return Err(invalid());
            }
        }
        if self.orders.iter().any(|(unit, order)| {
            let MovementPlanSource::FrontageMission { mission } = order.source() else {
                return false;
            };
            order.status().is_active()
                && self.frontage_mission(mission).is_none_or(|m| {
                    m.status != Status::Active
                        || m.participants.binary_search(unit).is_err()
                        || order.waypoint_count() != 1
                        || match order.front_entry_cause() {
                            Some(UnitEntryCause::FrontlineDeployment) => false,
                            Some(UnitEntryCause::OrdinaryMovement) => {
                                m.request.kind != Kind::Reduce
                            }
                            _ => true,
                        }
                })
        }) {
            return Err(invalid());
        }
        Ok(())
    }

    fn stop_mission_unit(&mut self, mission: &mut FrontageMission, id: UnitId) {
        if self.order(id).is_some_and(|order| {
            order.status().is_active()
                && order.source()
                    == (MovementPlanSource::FrontageMission {
                        mission: mission.id,
                    })
        }) {
            self.clear_order_for_engagement(id);
            self.refresh_recovery_candidate(id);
        }
        if let Some(combat) = mission.engagements.remove(&id)
            && self.engagement_for_unit(id) == Some(combat)
        {
            self.withdraw_offensive_attacker(combat, id);
        }
    }

    fn stop_mission_actions(&mut self, mission: &mut FrontageMission) {
        for id in mission.participants.clone() {
            self.stop_mission_unit(mission, id);
        }
    }

    pub(super) fn check_mission_combat_advance(
        &self,
        combat: CombatId,
        unit: UnitId,
        origin: MicroHexCoord,
        target: MicroHexCoord,
    ) -> bool {
        self.frontage_missions()
            .find(|m| m.engagements.get(&unit) == Some(&combat))
            .is_none_or(|m| {
                self.mission_step_permitted(
                    m.id,
                    unit,
                    origin,
                    target,
                    UnitEntryCause::OrdinaryMovement,
                )
            })
    }

    pub(super) fn note_mission_topology_merge(&mut self, source: FrontLineOrderId) {
        if !self.frontage_missions.present() {
            return;
        }
        let Some(topology) = self.committed_frontage_topology(source) else {
            return;
        };
        let affected = self.frontage_missions().filter_map(|mission| {
            (mission.status.retains_duty() && mission.request.generation < topology.generation
                && mission.request.source == source
                && topology.changes.iter().any(|change| {
                    matches!(change, FrontTopologyChange::Merged { survivor, retired }
                        if Some(*survivor) != topology.primary
                            && (*survivor == mission.request.component || retired.contains(&mission.request.component)))
                }))
                .then_some(mission.id)
        }).collect::<Vec<_>>();
        for id in affected {
            let mut mission = self.frontage_missions.records[&id].clone();
            self.stop_mission_actions(&mut mission);
            mission.status = Status::Suspended;
            mission.reason = Reason::MergeNeedsAssignment;
            mission.revision = mission.revision.saturating_add(1);
            self.frontage_missions.records.insert(id, mission);
        }
    }

    pub(super) fn mission_continues_component(
        &self,
        mission: &FrontageMission,
        topology: &crate::EffectiveFrontageTopology,
        component: &FrontComponent,
    ) -> bool {
        mission.reason != Reason::MergeNeedsAssignment
            && (topology.generation == mission.request.generation
                || (component
                    .edges
                    .iter()
                    .any(|edge| mission.edges.contains(edge))
                    && !topology.changes.iter().any(|change| {
                        matches!(change, FrontTopologyChange::Merged { survivor, .. }
                        if *survivor == mission.request.component)
                    })))
            && self.mission_component_supported(
                component,
                topology.primary,
                mission.faction,
                mission.request.kind,
            )
            && !topology
                .responsibilities
                .values()
                .any(|&id| id == component.id)
            && !self.mission_contact_conflict(mission.faction, &component.edges, Some(mission.id))
    }

    fn update_mission_geometry(&self, mission: &mut FrontageMission) {
        let request = mission.request;
        if self.front_line_order(request.source).is_none() {
            mission.status = Status::Completed;
            mission.reason = Reason::SourceRemoved;
            return;
        }
        if !self.eligible_mission_formation(request.owner, mission.faction) {
            mission.status = Status::Completed;
            mission.reason = Reason::OwnerUnavailable;
            return;
        }
        let Some(topology) = self
            .committed_frontage_topology(request.source)
            .filter(|t| t.unresolved.is_none())
        else {
            mission.status = Status::Suspended;
            if mission.reason != Reason::MergeNeedsAssignment {
                mission.reason = Reason::ProjectionPending;
            }
            return;
        };
        let merged_into_primary = topology.changes.iter().any(|change| {
            matches!(change, FrontTopologyChange::Merged { survivor, retired }
                if Some(*survivor) == topology.primary && retired.contains(&request.component))
        });
        if merged_into_primary || Some(request.component) == topology.primary {
            mission.status = Status::Completed;
            mission.reason = Reason::Reconnected;
            return;
        }
        if mission.reason == Reason::MergeNeedsAssignment {
            return;
        }
        let Some(component) = topology
            .component(request.component)
            .filter(|c| self.mission_continues_component(mission, topology, c))
        else {
            let retired = topology.changes.iter().any(|change| {
                matches!(change, FrontTopologyChange::Disappeared(id) if *id == request.component)
            });
            let cleared = request.kind != Kind::HoldSecondary
                && retired
                && !topology
                    .components
                    .iter()
                    .any(|candidate| candidate.parents.contains(&request.component))
                && mission.pocket_cells.iter().all(|&cell| {
                    self.control_at(cell) == Some(TerritorialControl::Controlled(mission.faction))
                });
            if cleared {
                mission.status = Status::Completed;
                mission.reason = Reason::PocketCleared;
            } else {
                mission.status = Status::Suspended;
                mission.reason = Reason::TopologyChanged;
            }
            return;
        };
        mission.edges.clone_from(&component.edges);
        mission.request.generation = topology.generation;
        mission.status = Status::Active;
        mission.reason = Reason::CurrentContact;
    }

    pub(super) fn wake_missions_for_membership_change(&mut self) {
        let now = self.clock.elapsed();
        for mission in self
            .frontage_missions
            .records
            .values_mut()
            .filter(|m| m.status.retains_duty())
        {
            mission.next_review = now;
        }
    }

    pub(super) fn process_frontage_missions(&mut self) -> Vec<UnitId> {
        if !self.frontage_missions.present() {
            return Vec::new();
        }
        let now = self.clock.elapsed();
        let ids: Vec<_> = self
            .frontage_missions()
            .filter(|m| m.status.retains_duty())
            .map(|m| m.id)
            .collect();
        let mut changed = Vec::new();
        for id in ids {
            let record = &self.frontage_missions.records[&id];
            let stamp = self
                .committed_frontage_topology(record.request.source)
                .filter(|topology| topology.unresolved.is_none())
                .map(|topology| topology.generation);
            if record.next_review > now && stamp == record.observed_generation {
                continue;
            }
            let mut mission = record.clone();
            let prior = (mission.status, mission.reason, mission.request.generation);
            mission.observed_generation = stamp;
            mission.next_review = SimTick::new(now.value().saturating_add(REVIEW_TICKS));
            self.update_mission_geometry(&mut mission);
            if mission.status.retains_duty() {
                let current =
                    self.effective_operational_manoeuvre_battalion_ids(mission.request.owner);
                let removed: Vec<_> = mission
                    .participants
                    .iter()
                    .copied()
                    .filter(|id| !current.contains(id))
                    .collect();
                for id in removed {
                    self.stop_mission_unit(&mut mission, id);
                    mission.participants.retain(|unit| *unit != id);
                    mission.revision = mission.revision.saturating_add(1);
                    changed.push(id);
                }
                if mission.participants.is_empty() {
                    mission.status = Status::Completed;
                    mission.reason = Reason::OwnerUnavailable;
                }
            }
            let after = (mission.status, mission.reason, mission.request.generation);
            if prior != after {
                mission.revision = mission.revision.saturating_add(1);
            }
            if mission.status == Status::Active {
                self.execute_frontage_mission(&mut mission, &mut changed);
            } else {
                self.stop_mission_actions(&mut mission);
                if prior != after {
                    changed.extend(&mission.participants);
                }
            }
            let source = mission.request.source;
            self.frontage_missions.records.insert(id, mission);
            if prior != after || !self.frontage_missions.records[&id].status.retains_duty() {
                self.refresh_mission_parent_scope(source);
            }
        }
        changed
    }

    fn execute_frontage_mission(
        &mut self,
        mission: &mut FrontageMission,
        changed: &mut Vec<UnitId>,
    ) {
        let mut available = Vec::new();
        for id in mission.participants.clone() {
            if let Some(combat_id) = mission.engagements.get(&id).copied() {
                let Some(combat) = self.combat(combat_id) else {
                    mission.engagements.remove(&id);
                    continue;
                };
                if self.engagement_for_unit(id) == Some(combat_id) {
                    let owns_contact = combat.attackers().any(|attacker| {
                        attacker.unit_id() == id
                            && mission.edges.iter().any(|edge| {
                                edge.friendly() == attacker.origin()
                                    && edge.opposing() == combat.target()
                            })
                    });
                    if !owns_contact {
                        self.stop_mission_unit(mission, id);
                        changed.push(id);
                    }
                    continue;
                }
                if !matches!(
                    combat.completion_reason(),
                    Some(
                        CombatCompletionReason::DefendersRetreated
                            | CombatCompletionReason::DefendersDefeated
                    )
                ) && self.control_at(combat.target())
                    != Some(TerritorialControl::Controlled(mission.faction))
                {
                    mission.failed_contacts.insert(id, combat.target());
                }
                mission.engagements.remove(&id);
            }
            if !self.defensive_manual(id)
                && self.engagement_for_unit(id).is_none()
                && !self.front_line_assignment_by_unit.contains_key(&id)
                && !self.offensive.controllers.contains_key(&id)
                && !self.command.reserve_by_unit.contains_key(&id)
                && let Some(unit) = self.unit(id).filter(|u| u.is_organised_combat_unit())
            {
                available.push((id, unit.position()));
            }
        }
        let source = MovementPlanSource::FrontageMission {
            mission: mission.id,
        };
        let mut posts = BTreeMap::<MicroHexCoord, usize>::new();
        available.retain(|&(id, _)| {
            let Some(order) = self.order(id).filter(|order| order.status().is_active()) else {
                return true;
            };
            if order.source() != source {
                return false;
            }
            if let Some(target) = order.destination()
                && mission.edges.iter().any(|edge| {
                    edge.friendly() == target
                        || (mission.request.kind == Kind::Reduce && edge.opposing() == target)
                })
            {
                *posts.entry(target).or_default() += 1;
                return false;
            }
            self.stop_mission_unit(mission, id);
            true
        });
        if mission.request.kind == Kind::Reduce {
            self.reduce_mission_contact(mission, source, &mut available, &posts, changed);
        }
        let defended_target = if mission.request.kind == Kind::Reduce {
            mission
                .edges
                .iter()
                .map(|edge| edge.opposing())
                .filter(|target| {
                    !mission.failed_contacts.values().any(|cell| cell == target)
                        && self.occupants_at(*target).iter().any(|&id| {
                            self.unit(id).is_some_and(|unit| {
                                unit.faction() != mission.faction && unit.is_organised_combat_unit()
                            })
                        })
                })
                .min()
        } else {
            None
        };
        let valid_post =
            |edge: &&FrontLineEdge| defended_target.is_none_or(|target| edge.opposing() == target);
        let mut route_searches = 0;
        let start = usize::from(mission.route_cursor);
        let available_count = available.len();
        if available_count > 0 {
            available.rotate_left(start % available_count);
        }
        for (id, position) in available {
            if route_searches >= ROUTE_SEARCH_BUDGET {
                break;
            }
            mission.route_cursor = (mission.route_cursor + 1) % MAX_PARTICIPANTS as u8;
            if mission
                .edges
                .iter()
                .filter(valid_post)
                .any(|edge| edge.friendly() == position)
            {
                *posts.entry(position).or_default() += 1;
                continue;
            }
            let mut candidates: Vec<_> = mission
                .edges
                .iter()
                .filter(valid_post)
                .map(|edge| edge.friendly())
                .filter(|target| self.blocking_occupant_for(id, *target).is_none())
                .collect();
            candidates.sort_unstable_by_key(|target| {
                (
                    posts.get(target).copied().unwrap_or(0),
                    position.distance_to(*target),
                    *target,
                )
            });
            candidates.dedup();
            let limit = ROUTE_CANDIDATES.min(ROUTE_SEARCH_BUDGET - route_searches);
            for target in candidates.into_iter().take(limit) {
                route_searches += 1;
                if self.mission_move(id, target, source, false) {
                    *posts.entry(target).or_default() += 1;
                    changed.push(id);
                    break;
                }
            }
        }
    }

    fn reduce_mission_contact(
        &mut self,
        mission: &mut FrontageMission,
        source: MovementPlanSource,
        available: &mut Vec<(UnitId, MicroHexCoord)>,
        posts: &BTreeMap<MicroHexCoord, usize>,
        changed: &mut Vec<UnitId>,
    ) {
        // Failed contact belongs to the mission as well as the unsuccessful member.
        // A replacement does not retry that contact without a new explicit assignment.
        let mut approaches = BTreeMap::<_, Vec<_>>::new();
        for edge in &mission.edges {
            let target = edge.opposing();
            if posts.contains_key(&target)
                || mission.failed_contacts.values().any(|&cell| cell == target)
            {
                continue;
            }
            for &(id, _) in available
                .iter()
                .filter(|&&(_, origin)| origin == edge.friendly())
            {
                approaches.entry(target).or_default().push(id);
            }
        }
        let mut submitted = BTreeSet::new();
        for (target, mut units) in approaches {
            units.sort_unstable();
            units.dedup();
            units.retain(|id| !submitted.contains(id));
            if self.occupants_at(target).is_empty() {
                if let Some(unit) = units
                    .into_iter()
                    .find(|&id| self.mission_move(id, target, source, true))
                {
                    submitted.insert(unit);
                }
                continue;
            }
            units.retain(|id| self.attack_eligibility(*id, target).is_ok());
            let Some(&primary) = units.first() else {
                continue;
            };
            let friendly = self.estimate_friendly_attack(&units, target);
            let enemy = self.estimate_enemy_strength(mission.faction, target);
            if friendly.active_attackers == 0 || friendly.attack_power < enemy.defence_power {
                continue;
            }
            let result = self.issue_attack_order(
                &units,
                target,
                AttackOrderProvenance::CoordinatedOffensive { primary },
            );
            if let Some(combat) = result.combat_id {
                for id in result
                    .accepted_active
                    .into_iter()
                    .chain(result.accepted_reserve)
                {
                    mission.engagements.insert(id, combat);
                    submitted.insert(id);
                }
            }
        }
        changed.extend(submitted.iter().copied());
        available.retain(|(id, _)| !submitted.contains(id));
    }

    fn mission_move(
        &mut self,
        id: UnitId,
        target: MicroHexCoord,
        source: MovementPlanSource,
        attack_step: bool,
    ) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let origin = unit.position();
        // Reduction can cross only its exact local contact, never route through other fronts.
        let route = if attack_step && origin.distance_to(target) == 1 {
            plan_route_from(self, id, origin, target, TravelTicks::new(ROUTE_HORIZON))
        } else if attack_step {
            return false;
        } else {
            crate::movement::plan_friendly_route_from(
                self,
                id,
                origin,
                target,
                TravelTicks::new(ROUTE_HORIZON),
            )
        };
        let Ok(RoutePlan::Found(route)) = route else {
            return false;
        };
        if attack_step && route.path() != [origin, target] {
            return false;
        }
        let revision = self
            .order(id)
            .map_or(1, |order| order.revision().saturating_add(1));
        self.orders.insert(
            id,
            MovementOrder::new(
                id,
                target,
                route,
                self.clock.elapsed(),
                revision,
                if attack_step {
                    UnitEntryCause::OrdinaryMovement
                } else {
                    UnitEntryCause::FrontlineDeployment
                },
                source,
            ),
        );
        self.synchronize_movement_order_index(id);
        self.recovery_candidates.remove(&id);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{Elevation, MicroHexTile, TerrainClass};

    #[test]
    fn synthetic_reduction_uses_shared_combat_and_preserves_unrelated_attacker_on_release() {
        let faction = FactionId::SideA;
        let target = MicroHexCoord::new(-2, -3);
        let positions = [
            MicroHexCoord::new(-3, -3),
            MicroHexCoord::new(-2, -2),
            MicroHexCoord::new(-1, -3),
            target,
        ];
        let mut map = MicroHexMap::new();
        for pos in positions {
            map.insert(MicroHexTile::new(
                pos,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut game = GameState::new(map);
        for (i, pos) in positions.into_iter().enumerate() {
            let id = UnitId::new((i + 1) as u32);
            let side = if pos == target {
                faction.opposite()
            } else {
                faction
            };
            game.set_control(pos, TerritorialControl::Controlled(side))
                .unwrap();
            game.insert_unit(Unit::new(
                id,
                side,
                format!("Synthetic {i}"),
                pos,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        }
        let unit_ids = [1, 2, 3, 4].map(UnitId::new);
        let id = FrontageMissionId::new(1);
        let edges = positions[..2]
            .iter()
            .copied()
            .map(|origin| {
                FrontLineEdge::new(
                    origin,
                    target,
                    HexDirection::from_origin(origin, target).unwrap(),
                )
            })
            .collect();
        let mut mission = FrontageMission {
            id,
            request: FrontageMissionRequest {
                source: FrontLineOrderId::new(1),
                component: FrontComponentId::new(2),
                generation: 1,
                owner: FormationId::new(1),
                kind: Kind::Contain,
            },
            revision: 1,
            status: Status::Active,
            reason: Reason::CurrentContact,
            edges,
            participants: unit_ids[..2].to_vec(),
            faction,
            next_review: SimTick::ZERO,
            observed_generation: Some(1),
            pocket_cells: vec![target],
            route_cursor: 0,
            engagements: BTreeMap::new(),
            failed_contacts: BTreeMap::new(),
        };
        let mut changed = Vec::new();
        game.execute_frontage_mission(&mut mission, &mut changed);
        assert!(game.active_combat_at(target).is_none());
        mission.request.kind = Kind::Reduce;
        game.execute_frontage_mission(&mut mission, &mut changed);
        let combat = game
            .active_combat_at(target)
            .expect("two mission Battalions can attack one defender");
        assert_eq!(mission.engagements.len(), 2);
        assert_eq!(game.engagement_for_unit(unit_ids[3]), Some(combat));
        let joined =
            game.issue_attack_order(&[unit_ids[2]], target, AttackOrderProvenance::Explicit);
        assert_eq!(joined.combat_id, Some(combat));
        game.frontage_missions.last_id = id.value();
        game.frontage_missions.records.insert(id, mission);
        assert_eq!(
            game.release_frontage_mission(None, faction, id, 1),
            Outcome::Released(id)
        );
        assert_eq!(game.engagement_for_unit(unit_ids[2]), Some(combat));
        assert_eq!(game.engagement_for_unit(unit_ids[3]), Some(combat));
        for unit in &unit_ids[..2] {
            assert_eq!(game.engagement_for_unit(*unit), None);
        }
        assert!(game.validate_combat_indexes().is_ok());
    }

    #[test]
    #[ignore = "requires the installed Northern Italy V3 package"]
    fn persisted_mission_rejects_forged_primary_owner_edges_and_duplicate_members() {
        use ech_core::imported_map::ImportedMap;
        let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let imported = ImportedMap::load(&directory).unwrap();
        let rivers = crate::RiverCrossings::from_imported(
            &imported.rivers,
            &imported.map,
            crate::RiverCrossingRules::v1(),
        )
        .unwrap();
        let mut state = crate::build_northern_italy_free_play(imported.map, rivers).unwrap();
        crate::prepare_frontage_demo(&mut state, crate::FrontageDemo::Milan).unwrap();
        state.advance_ticks(98);
        let faction = FactionId::SideA;
        let actor = state.unique_country_for_faction(faction).unwrap();
        let source = FrontLineOrderId::new(1);
        let topology = state.committed_frontage_topology(source).unwrap();
        let primary = topology.primary.unwrap();
        let component = topology
            .components
            .iter()
            .find(|component| component.kind == FrontComponentKind::Closed)
            .unwrap()
            .id;
        let preview = state
            .preview_frontage_mission(FrontageMissionRequest {
                source,
                component,
                generation: topology.generation,
                owner: FormationId::new(140),
                kind: Kind::Reduce,
            })
            .unwrap();
        let Outcome::Assigned(id) = state.assign_frontage_mission(Some(actor), faction, &preview)
        else {
            panic!("expected the ordinary mission admission");
        };
        assert!(crate::FrozenSimulation::capture(&state).is_ok());
        for edit in [
            (|m: &mut FrontageMission, _: FrontComponentId| m.request.owner = FormationId::new(240))
                as fn(&mut FrontageMission, FrontComponentId),
            |m, _| m.request.owner = FormationId::new(110),
            |m, primary| m.request.component = primary,
            |m, _| {
                m.edges.reverse();
            },
            |m, _| m.participants.insert(0, m.participants[0]),
            |m, _| m.faction = m.faction.opposite(),
        ] {
            let mut forged = state.clone();
            edit(
                forged.frontage_missions.records.get_mut(&id).unwrap(),
                primary,
            );
            assert!(crate::FrozenSimulation::capture(&forged).is_err());
        }
        state.advance_one_tick();
        assert!(matches!(
            state.apply_country_command(
                actor,
                &GameCommand::DeleteFrontLineOrder {
                    issuing_faction: faction,
                    order_id: source,
                }
            ),
            Ok(CommandResult::FrontLineOrder(
                FrontLineCommandResult::Deleted { .. }
            ))
        ));
        let mission = state.frontage_mission(id).unwrap();
        assert_eq!(mission.reason, Reason::SourceRemoved);
        assert!(mission.participants.iter().all(|&unit| {
            state.order(unit).is_none_or(|order| {
                !order.status().is_active()
                    || order.source() != (MovementPlanSource::FrontageMission { mission: id })
            })
        }));
        assert!(crate::FrozenSimulation::capture(&state).is_ok());
    }
}
