//! Engine-independent restore validation; no simulation solvers run here.
use super::*;
use crate::SaveError;

const MAX_RECORDS: usize = 65_536;
const MAX_GEOMETRY: usize = 65_536;

fn invalid(message: impl Into<String>) -> SaveError {
    SaveError::InvalidState(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrozenSimulation, SaveMetadata, decode_save, encode_save, map_fingerprint};

    fn state() -> GameState {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = GameState::new(map);
        state
            .insert_unit(Unit::new(
                UnitId::new(7),
                FactionId::SideA,
                "save fixture",
                MicroHexCoord::new(-1, 0),
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
    }
    fn metadata(state: &GameState) -> SaveMetadata {
        SaveMetadata {
            name: "test".into(),
            scenario: "original".into(),
            map_fingerprint: map_fingerprint(state.map()),
            content_fingerprint: "a".repeat(64),
            player_faction: None,
            objective_demo: None,
        }
    }

    #[test]
    fn persistence_rebuilds_indexes_and_preserves_partial_route_progress() {
        let mut uninterrupted = state();
        uninterrupted.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(7),
            destination: MicroHexCoord::new(-3, 0),
        });
        uninterrupted.advance_ticks(2);
        let frozen = FrozenSimulation::capture(&uninterrupted).unwrap();
        let bytes = encode_save(&metadata(&uninterrupted), &frozen).unwrap();
        let (_, snapshot) = decode_save(&bytes).unwrap();
        let mut restored = snapshot.restore(uninterrupted.map.clone()).unwrap();
        assert_eq!(uninterrupted, restored);
        for _ in 0..24 {
            assert_eq!(
                uninterrupted.advance_one_tick_detailed(),
                restored.advance_one_tick_detailed()
            );
            assert_eq!(uninterrupted, restored);
        }
    }

    #[test]
    fn persistence_retains_pending_battle_group_host_and_member_loss_without_replaying_return() {
        for lost in [1190, 1001].map(UnitId::new) {
            let map =
                ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
                    .unwrap();
            let mut uninterrupted = crate::build_provisional_scenario(map).unwrap();
            let preview = uninterrupted
                .preview_battle_group(&crate::BattleGroupRequest {
                    issuing_faction: FactionId::SideA,
                    action: crate::BattleGroupAction::Create {
                        host: FormationId::new(112),
                        name: "Pending loss continuation".into(),
                        loan_units: [1001, 1020].map(UnitId::new).to_vec(),
                        duration_ticks: Some(16),
                    },
                })
                .unwrap();
            assert!(matches!(
                uninterrupted
                    .apply_faction_command(
                        FactionId::SideA,
                        &GameCommand::ApplyBattleGroup {
                            approved_handoffs: preview.required_handoffs.clone(),
                            preview: Box::new(preview),
                        }
                    )
                    .unwrap(),
                CommandResult::BattleGroup(crate::BattleGroupCommandResult::Created { .. })
            ));
            uninterrupted.defeat_unit(lost);
            assert!(
                uninterrupted
                    .battle_group(crate::BattleGroupId::new(1))
                    .is_some()
            );
            let frozen = FrozenSimulation::capture(&uninterrupted).unwrap();
            let before = frozen.canonical_bytes().unwrap();
            let bytes = encode_save(&metadata(&uninterrupted), &frozen).unwrap();
            let (_, loaded) = decode_save(&bytes).unwrap();
            let mut restored = loaded.restore(uninterrupted.map.clone()).unwrap();
            assert_eq!(
                FrozenSimulation::capture(&restored)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap(),
                before
            );
            for _ in 0..20 {
                uninterrupted.advance_one_tick();
                restored.advance_one_tick();
                assert_eq!(
                    FrozenSimulation::capture(&restored)
                        .unwrap()
                        .canonical_bytes()
                        .unwrap(),
                    FrozenSimulation::capture(&uninterrupted)
                        .unwrap()
                        .canonical_bytes()
                        .unwrap()
                );
            }
            assert!(
                restored
                    .battle_group(crate::BattleGroupId::new(1))
                    .is_none()
            );
        }
    }

    #[test]
    fn persistence_rejects_route_cursor_identity_and_ownership_corruption() {
        let mut state = state();
        state.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(7),
            destination: MicroHexCoord::new(-3, 0),
        });
        let mut snapshot = FrozenSimulation::capture(&state).unwrap();
        snapshot.state.next_unit_id = Some(UnitId::new(7));
        assert!(snapshot.restore(state.map.clone()).is_err());
        let mut snapshot = FrozenSimulation::capture(&state).unwrap();
        snapshot
            .state
            .front_line_assignment_by_unit
            .insert(UnitId::new(7), FrontLineOrderId::new(999));
        assert!(snapshot.restore(state.map.clone()).is_err());
        let mut snapshot = FrozenSimulation::capture(&state).unwrap();
        let value =
            serde_json::to_value(snapshot.state.orders.get(&UnitId::new(7)).unwrap()).unwrap();
        let mut value = value;
        value["active_route"]["edge_index"] = serde_json::json!(usize::MAX);
        let order: MovementOrder = serde_json::from_value(value).unwrap();
        snapshot.state.orders.insert(UnitId::new(7), order);
        assert!(snapshot.validate().is_err());
    }

    #[test]
    fn persistence_rejects_map_version_integrity_lengths_and_hostile_decode() {
        let state = state();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        assert_eq!(
            snapshot.clone().restore(MicroHexMap::new()),
            Err(SaveError::MapMismatch)
        );
        let valid = encode_save(&metadata(&state), &snapshot).unwrap();
        let mut bytes = valid.clone();
        let unsupported = crate::EQUIPMENT_SAVE_FORMAT_VERSION + 1;
        bytes[8..12].copy_from_slice(&unsupported.to_le_bytes());
        assert!(matches!(
            decode_save(&bytes),
            Err(SaveError::UnsupportedVersion(version)) if version == unsupported
        ));
        let mut bytes = valid.clone();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x80;
        assert_eq!(decode_save(&bytes), Err(SaveError::IntegrityMismatch));
        let mut bytes = valid.clone();
        bytes[12..20].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(decode_save(&bytes), Err(SaveError::InvalidHeader));
        let mut bytes = valid;
        // Forged checksum cannot turn a hostile first-string length into an allocation.
        bytes[52..60].copy_from_slice(&u64::MAX.to_le_bytes());
        let digest = blake3::hash(&bytes[52..]);
        bytes[20..52].copy_from_slice(digest.as_bytes());
        assert!(matches!(
            decode_save(&bytes),
            Err(SaveError::Codec(_) | SaveError::TooLarge)
        ));
    }

    #[test]
    fn persistence_rejects_valid_checksum_with_duplicate_map_keys() {
        use bincode::Options;
        let state = state();
        let frozen = FrozenSimulation::capture(&state).unwrap();
        let mut bytes = encode_save(&metadata(&state), &frozen).unwrap();
        let encoded_control = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .serialize(&state.control)
            .unwrap();
        let offset = bytes
            .windows(encoded_control.len())
            .position(|window| window == encoded_control)
            .unwrap();
        // Neutral control entries: eight-byte coordinate + four-byte enum discriminant.
        let first = bytes[offset + 8..offset + 16].to_vec();
        bytes[offset + 20..offset + 28].copy_from_slice(&first);
        let digest = blake3::hash(&bytes[52..]);
        bytes[20..52].copy_from_slice(digest.as_bytes());
        assert!(matches!(
            decode_save(&bytes),
            Err(SaveError::InvalidState(_))
        ));
    }
}

#[cfg(test)]
#[test]
fn persistence_rejects_hierarchy_cycles_dangling_leases_and_hostile_stacks() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut state = GameState::new(map);
    state
        .insert_unit(Unit::new(
            UnitId::new(7),
            FactionId::SideA,
            "fixture",
            MicroHexCoord::new(-1, 0),
            MovementProfile::ProvisionalGround,
        ))
        .unwrap();
    let mut snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    snapshot.oob.formations = vec![
        FormationRecord::new(
            FormationId::new(1),
            FormationKind::Force,
            FactionId::SideA,
            "one",
            Some(FormationId::new(2)),
            0,
            None,
            None,
            true,
        ),
        FormationRecord::new(
            FormationId::new(2),
            FormationKind::Force,
            FactionId::SideA,
            "two",
            Some(FormationId::new(1)),
            0,
            None,
            None,
            true,
        ),
    ];
    assert!(
        snapshot
            .validate()
            .unwrap_err()
            .to_string()
            .contains("Cycle")
    );
    let mut snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    snapshot
        .state
        .relocations
        .owners
        .insert(UnitId::new(7), crate::RelocationPlanId(999));
    assert!(snapshot.restore(state.map.clone()).is_err());
    let mut snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    snapshot.state.units.insert(
        UnitId::new(8),
        Unit::new(
            UnitId::new(8),
            FactionId::SideB,
            "illegal hostile",
            MicroHexCoord::new(-1, 0),
            MovementProfile::ProvisionalGround,
        ),
    );
    snapshot.state.next_unit_id = Some(UnitId::new(9));
    assert!(snapshot.restore(state.map.clone()).is_err());
}

#[cfg(test)]
#[test]
fn persistence_rejects_forged_graph_endpoints_factions_and_hq_work() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let state = crate::build_provisional_scenario(map).unwrap();
    let friendly = state
        .oob
        .formations()
        .find(|formation| formation.faction() == FactionId::SideA)
        .unwrap()
        .id();
    let hostile = state
        .oob
        .formations()
        .find(|formation| formation.faction() == FactionId::SideB)
        .unwrap()
        .id();
    let mut snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    snapshot.state.command.parents.clear();
    snapshot.state.command.children.clear();
    snapshot
        .state
        .command
        .parents
        .insert(friendly, FormationId::new(999_999));
    assert!(
        snapshot
            .restore(state.map.clone())
            .unwrap_err()
            .to_string()
            .contains("absent")
    );
    let mut snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    snapshot.state.command.parents.clear();
    snapshot.state.command.children.clear();
    snapshot.state.command.parents.insert(friendly, hostile);
    snapshot
        .state
        .command
        .children
        .insert(hostile, vec![friendly]);
    assert!(
        snapshot
            .restore(state.map.clone())
            .unwrap_err()
            .to_string()
            .contains("cross-faction")
    );
    let mut snapshot = crate::FrozenSimulation::capture(&state).unwrap();
    snapshot
        .state
        .pending_headquarters_positioning
        .insert(FormationId::new(999_999));
    assert!(
        snapshot
            .restore(state.map.clone())
            .unwrap_err()
            .to_string()
            .contains("HQ pending")
    );
}

impl GameState {
    pub(crate) fn validate_persistence_bounds(&self) -> Result<(), SaveError> {
        self.validate_frontage_missions()
            .map_err(SaveError::InvalidState)?;
        self.offensive_recovery
            .validate_saved_storage()
            .map_err(SaveError::InvalidState)?;
        self.battle_groups
            .validate_bounds(self.clock.elapsed())
            .map_err(invalid)?;
        self.validate_supply_snapshot(&self.supply)
            .map_err(invalid)?;
        if let Some(logistics) = &self.logistics_commander {
            self.validate_logistics_commander_snapshot(logistics)
                .map_err(invalid)?;
        }
        if self.oob.definition().formations.len() > MAX_RECORDS
            || self.oob.definition().operational_assignments.len() > MAX_RECORDS
            || self
                .oob
                .definition()
                .formations
                .iter()
                .any(|f| f.technical_label().len() > 256)
        {
            return Err(invalid("OOB record/label budget exceeded"));
        }
        if self
            .player_orders
            .iter()
            .any(|id| !self.player_control_valid(*id))
        {
            return Err(invalid(
                "manual control references a missing, defeated or automatically moving unit",
            ));
        }
        for (name, len) in [
            ("units", self.units.len()),
            ("movement history", self.orders.len()),
            ("destination history", self.destination_intents.len()),
            ("combat history", self.combats.len()),
            ("frontlines", self.front_line_orders.len()),
            ("relocations", self.relocations.records.len()),
            ("offensive plans", self.offensive.records.len()),
            ("fallback plans", self.fallback.records.len()),
            ("defensive operations", self.defensive.records.len()),
            ("objectives", self.frontline_objectives.records.len()),
        ] {
            if len > MAX_RECORDS {
                return Err(invalid(format!("{name} exceeds record budget")));
            }
        }
        if self.control.len() > 1_048_576 {
            return Err(invalid("map/control cell budget exceeded"));
        }
        for unit in self.units.values() {
            if unit.technical_label().len() > 256 {
                return Err(invalid("unit label budget exceeded"));
            }
            if !unit.valid_profiles() {
                return Err(invalid(
                    "inconsistent unit role, movement or combat profile",
                ));
            }
        }
        for order in self.orders.values() {
            if order.waypoint_count() > MAX_GEOMETRY
                || order
                    .active_route()
                    .is_some_and(|leg| leg.route().path().len() > MAX_GEOMETRY)
            {
                return Err(invalid("movement geometry budget exceeded"));
            }
            if let Some(leg) = order.active_route()
                && (leg.route().path().is_empty() || leg.edge_index() >= leg.route().path().len())
            {
                return Err(invalid(
                    "movement route cursor is outside the retained route",
                ));
            }
        }
        self.validate_transport(MAX_GEOMETRY).map_err(invalid)?;
        for intent in self.destination_intents.values() {
            if intent.waypoint_count() > MAX_GEOMETRY {
                return Err(invalid("destination queue budget exceeded"));
            }
        }
        for order in self.front_line_orders.values() {
            if order.reference_edges().len() > MAX_GEOMETRY
                || order.deployment().unit_ids().len() > MAX_RECORDS
            {
                return Err(invalid("frontline geometry/roster budget exceeded"));
            }
        }
        for topology in self.front_line_topologies.values() {
            if topology.components.len() > MAX_RECORDS
                || topology.continuation.len() > MAX_RECORDS
                || topology.contact_frontier.len() > MAX_GEOMETRY
                || topology.sectors.len() > MAX_RECORDS
                || topology
                    .components
                    .iter()
                    .chain(&topology.continuation)
                    .any(|c| {
                        c.edges.len() > MAX_GEOMETRY
                            || c.vertices.len() > MAX_GEOMETRY.saturating_add(1)
                    })
            {
                return Err(invalid("topology geometry/record budget exceeded"));
            }
        }
        for combat in self.combats.values() {
            if combat.attackers().len() > MAX_RECORDS || combat.defenders().len() > MAX_RECORDS {
                return Err(invalid("combat participant budget exceeded"));
            }
        }
        for plan in self.relocations.records.values() {
            if plan.preview.participants.len() > crate::relocation::RELOCATION_MAX_PARTICIPANTS
                || plan.participants.len() > crate::relocation::RELOCATION_MAX_PARTICIPANTS
                || plan.preview.membership.len() > MAX_RECORDS
            {
                return Err(invalid("relocation participant budget exceeded"));
            }
            if plan
                .preview
                .participants
                .iter()
                .any(|p| p.route.path().len() > MAX_GEOMETRY)
            {
                return Err(invalid("relocation route budget exceeded"));
            }
        }
        if let Some(encounter) = &self.encounter
            && (encounter.commander.participants.len() > MAX_RECORDS
                || encounter.commander.decisions.len() > 128)
        {
            return Err(invalid("encounter roster/history budget exceeded"));
        }
        Ok(())
    }

    pub(crate) fn restore_persistence_indexes(
        &mut self,
        map: MicroHexMap,
        definition: OrderOfBattleDefinition,
    ) -> Result<(), SaveError> {
        self.map = map;
        self.oob = OrderOfBattle::with_independence(
            definition,
            self.units.values(),
            &self.handoffs.independence,
        )
        .map_err(|e| invalid(e.to_string()))?;
        self.rebuild_battalion_composition();
        self.occupancy.clear();
        self.contact = ContactIndex::new();
        for unit in self.units.values().filter(|u| u.is_on_map()) {
            self.occupancy
                .entry(unit.position())
                .or_default()
                .push(unit.id());
            self.contact.add_influence(unit.position(), unit.faction());
        }
        self.active_movement_order_ids = self
            .orders
            .iter()
            .filter(|(_, o)| o.status().is_active())
            .map(|(&id, _)| id)
            .collect();
        self.movement_reservations =
            super::movement_reservations::MovementReservations::rebuild(&self.orders);
        self.active_destination_intent_ids = self
            .destination_intents
            .iter()
            .filter(|(_, o)| o.status().is_active())
            .map(|(&id, _)| id)
            .collect();
        self.active_combat_ids.clear();
        self.active_combat_by_target.clear();
        self.engagements.clear();
        for (&id, combat) in self
            .combats
            .iter()
            .filter(|(_, c)| c.status() == CombatStatus::Active)
        {
            self.active_combat_ids.insert(id);
            if self
                .active_combat_by_target
                .insert(combat.target(), id)
                .is_some()
            {
                return Err(invalid("multiple active combats own one target"));
            }
            for participant in combat.participants().filter(|p| {
                matches!(
                    p.state(),
                    ParticipantState::Active | ParticipantState::Reserve
                )
            }) {
                if self.engagements.insert(participant.unit_id(), id).is_some() {
                    return Err(invalid(
                        "multiple active combat participations own one unit",
                    ));
                }
            }
        }
        self.recovery_candidates = self
            .units
            .keys()
            .copied()
            .filter(|&id| self.recovery_eligible(id))
            .collect();
        Ok(())
    }

    pub(crate) fn validate_persistence(&self) -> Result<(), SaveError> {
        self.validate_countries().map_err(invalid)?;
        if self.equipment_enabled() {
            self.validate_equipment().map_err(invalid)?;
            self.validate_equipment_industry().map_err(invalid)?;
            self.validate_equipment_distribution().map_err(invalid)?;
        }
        self.validate_lifecycle(&self.oob).map_err(invalid)?;
        self.validate_intelligence().map_err(invalid)?;
        self.validate_opponent().map_err(invalid)?;
        self.validate_force_policy(&self.oob).map_err(invalid)?;
        self.validate_tactical_advance_scopes(&self.oob)
            .map_err(invalid)?;
        self.validate_tactical_advance_runtime().map_err(invalid)?;
        self.validate_persistence_bounds()?;
        self.validate_transport_map()?;
        self.validate_mission_formations(&self.oob)
            .map_err(invalid)?;
        for mission in self.frontage_missions().filter(|m| m.status.retains_duty()) {
            let source_country = self
                .front_line_order(mission.request.source)
                .and_then(|line| self.command_formation_country(line.commanding_formation()));
            if source_country != self.command_formation_country(mission.request.owner) {
                return Err(invalid("saved frontage mission country mismatch"));
            }
        }
        self.validate_personnel().map_err(invalid)?;
        self.validate_named_commanders().map_err(invalid)?;
        self.validate_battle_groups().map_err(invalid)?;
        if let Some(config) = self.supply_config() {
            config.validate_map(&self.map).map_err(invalid)?;
        }
        let epoch = self.clock.epoch();
        SimEpoch::new(
            epoch.year(),
            epoch.month(),
            epoch.day(),
            epoch.hour(),
            epoch.minute(),
        )
        .map_err(|e| invalid(e.to_string()))?;
        if !self.combat_rules.is_valid() || !self.recovery_rules.is_valid() {
            return Err(invalid("invalid combat/recovery policy"));
        }
        if self.map.len() != self.control.len()
            || self
                .map
                .iter()
                .any(|tile| !self.control.contains_key(&tile.coordinate()))
        {
            return Err(invalid(
                "territorial control does not exactly cover immutable map",
            ));
        }
        self.validate_handoffs().map_err(SaveError::InvalidState)?;
        OrderOfBattle::with_independence(
            self.oob.definition().clone(),
            self.units.values(),
            &self.handoffs.independence,
        )
        .map_err(|e| invalid(e.to_string()))?;
        let mut occupancy = BTreeMap::<MicroHexCoord, Vec<UnitId>>::new();
        let mut contact = ContactIndex::new();
        for (&id, unit) in &self.units {
            if id != unit.id()
                || id.value() == 0
                || unit.strength() > unit.maximum_strength()
                || unit.organisation() > unit.maximum_organisation()
                || self
                    .map
                    .get(unit.position())
                    .is_none_or(|t| !t.is_traversable())
            {
                return Err(invalid(format!(
                    "invalid unit identity/readiness/map position {id}"
                )));
            }
            if unit.is_on_map() {
                occupancy.entry(unit.position()).or_default().push(id);
                contact.add_influence(unit.position(), unit.faction());
            }
        }
        if occupancy != self.occupancy || contact != self.contact {
            return Err(invalid("occupancy/contact index mismatch"));
        }
        for (&coordinate, stack) in &occupancy {
            let Some(first) = stack.first().and_then(|id| self.units.get(id)) else {
                return Err(invalid("empty occupancy stack"));
            };
            if stack.iter().any(|id| {
                self.units
                    .get(id)
                    .is_none_or(|u| u.faction() != first.faction())
            }) || self.stack_load(coordinate).value() > self.stack_capacity(coordinate).value()
            {
                return Err(invalid("hostile or over-capacity occupancy stack"));
            }
        }
        if self.next_unit_id.is_some_and(|next| {
            next.value() == 0
                || self
                    .units
                    .keys()
                    .next_back()
                    .is_some_and(|max| next <= *max)
        }) || self.next_formation_id.is_some_and(|next| {
            next.value() == 0
                || self
                    .oob
                    .definition()
                    .formations
                    .iter()
                    .any(|f| f.id() >= next)
        }) || self
            .combats
            .keys()
            .any(|id| id.value() >= self.next_combat_id)
            || self
                .front_line_orders
                .keys()
                .any(|id| id.value() >= self.next_front_line_order_id)
            || self.next_combat_command_sequence == 0
        {
            return Err(invalid(
                "stable identity allocator would reuse an allocated identity",
            ));
        }
        for assignment in &self.oob.definition().operational_assignments {
            if self
                .next_operational_assignment_id
                .is_some_and(|next| assignment.assignment_id >= next)
                || self
                    .next_operational_assignment_sequence
                    .is_some_and(|next| assignment.sequence >= next)
            {
                return Err(invalid(
                    "operational assignment allocator would reuse identity/sequence",
                ));
            }
        }
        for (&id, order) in &self.orders {
            if id != order.unit_id()
                || (order.status().is_active() && !self.units.get(&id).is_some_and(Unit::is_on_map))
            {
                return Err(invalid("movement order identity/reference mismatch"));
            }
            for waypoint in order.waypoints() {
                self.validate_saved_coordinate(waypoint.coordinate())?;
            }
            if let Some(leg) = order.active_route() {
                self.validate_saved_route(leg.route())?;
                if order.status().is_active()
                    && self
                        .units
                        .get(&id)
                        .is_none_or(|unit| unit.position() != leg.route().path()[leg.edge_index()])
                {
                    return Err(invalid(
                        "active movement cursor disagrees with physical position",
                    ));
                }
            }
            if order.status().is_active() {
                self.validate_saved_movement_owner(id, order.source())?;
            }
        }
        for (&id, intent) in &self.destination_intents {
            if id != intent.unit_id()
                || (intent.status().is_active()
                    && !self.units.get(&id).is_some_and(Unit::is_on_map))
            {
                return Err(invalid("destination intent identity/reference mismatch"));
            }
            for coordinate in intent.destinations() {
                self.validate_saved_coordinate(coordinate)?;
            }
            if let DestinationIntentStatus::WaitingForCombat { combat_id, .. } = intent.status()
                && !self.combats.contains_key(&combat_id)
            {
                return Err(invalid("destination references absent combat"));
            }
        }
        for (&id, combat) in &self.combats {
            if id != combat.id()
                || id.value() == 0
                || combat.attacking_faction() == combat.defending_faction()
            {
                return Err(invalid("combat identity/faction mismatch"));
            }
            self.validate_saved_coordinate(combat.target())?;
            let mut participants = BTreeSet::new();
            for participant in combat.participants() {
                if !participants.insert(participant.unit_id()) {
                    return Err(invalid("duplicate combat participant"));
                }
                self.validate_saved_coordinate(participant.origin())?;
                if combat.status() == CombatStatus::Active
                    && matches!(
                        participant.state(),
                        ParticipantState::Active | ParticipantState::Reserve
                    )
                {
                    let Some(unit) = self.units.get(&participant.unit_id()) else {
                        return Err(invalid("active combat participant is absent"));
                    };
                    if unit.position() != participant.origin() || !unit.is_on_map() {
                        return Err(invalid(
                            "active combat participant position/disposition mismatch",
                        ));
                    }
                }
                if participant.command_sequence() >= self.next_combat_command_sequence {
                    return Err(invalid("combat command sequence would be reused"));
                }
            }
        }
        self.validate_movement_order_index()
            .map_err(|e| invalid(format!("{e:?}")))?;
        self.validate_destination_intent_index()
            .map_err(|e| invalid(format!("{e:?}")))?;
        self.validate_combat_indexes()
            .map_err(|e| invalid(format!("{e:?}")))?;
        self.validate_saved_operations()?;
        self.validate_saved_operation_references()?;
        Ok(())
    }

    fn validate_saved_unit_faction(
        &self,
        id: UnitId,
        faction: FactionId,
        historical_absence: bool,
    ) -> Result<(), SaveError> {
        match self.units.get(&id) {
            Some(unit) if unit.faction() == faction => Ok(()),
            None if historical_absence => Ok(()),
            _ => Err(invalid(
                "live unit ownership references an absent or cross-faction unit",
            )),
        }
    }

    fn validate_saved_formation_faction(
        &self,
        id: FormationId,
        faction: FactionId,
    ) -> Result<(), SaveError> {
        if self
            .oob
            .formation(id)
            .is_none_or(|f| f.faction() != faction)
        {
            return Err(invalid(
                "live formation ownership references an absent or cross-faction formation",
            ));
        }
        Ok(())
    }

    fn validate_saved_operation_references(&self) -> Result<(), SaveError> {
        for order in self.front_line_orders.values() {
            // Authored intent can outlive a removed owner as blocked history.
            // The absent owner must not still hold physical execution leases.
            if self.oob.formation(order.commanding_formation()).is_none()
                && self
                    .front_line_assignment_by_unit
                    .values()
                    .any(|source| *source == order.id())
            {
                return Err(invalid("live frontline execution has an absent owner"));
            }
            for &unit in order.deployment().unit_ids() {
                self.validate_saved_unit_faction(unit, order.owning_faction(), false)?;
            }
        }
        for plan in self.relocations.records.values() {
            if self
                .relocations
                .owners
                .values()
                .any(|owner| *owner == plan.id)
            {
                self.validate_saved_formation_faction(
                    plan.preview.request.formation,
                    plan.preview.request.issuing_faction,
                )?;
                if let Some(headquarters) = plan.preview.headquarters {
                    let hq = self
                        .units
                        .get(&headquarters)
                        .ok_or_else(|| invalid("relocation physical HQ is absent"))?;
                    if hq.role() != UnitRole::Headquarters
                        || hq.faction() != plan.preview.request.issuing_faction
                    {
                        return Err(invalid("relocation physical HQ role/faction mismatch"));
                    }
                } else if self
                    .oob
                    .formation(plan.preview.request.formation)
                    .is_none_or(|record| {
                        record.kind() != FormationKind::Regiment || record.hq_unit().is_some()
                    })
                {
                    return Err(invalid(
                        "coordinate assembly must belong to an HQ-less Regiment",
                    ));
                }
            }
            for participant in &plan.participants {
                self.validate_saved_unit_faction(
                    participant.unit_id,
                    plan.preview.request.issuing_faction,
                    matches!(
                        participant.status,
                        crate::RelocationParticipantStatus::Released(_)
                            | crate::RelocationParticipantStatus::Excluded(_)
                    ),
                )?;
            }
        }
        for plan in self.offensive.records.values() {
            for participant in &plan.execution.participants {
                self.validate_saved_unit_faction(
                    participant.unit_id,
                    plan.faction,
                    participant.status == crate::OffensiveParticipantStatus::Removed,
                )?;
            }
            if self.offensive.controllers.values().any(|id| *id == plan.id) {
                self.validate_saved_formation_faction(plan.owner, plan.faction)?;
                if self
                    .front_line_orders
                    .get(&plan.source)
                    .is_none_or(|source| source.owning_faction() != plan.faction)
                {
                    return Err(invalid("offensive live source/faction reference mismatch"));
                }
            }
        }
        for (&unit, &plan_id) in &self.offensive.controllers {
            let plan = self
                .offensive
                .records
                .get(&plan_id)
                .ok_or_else(|| invalid("offensive controller plan is absent"))?;
            self.validate_saved_unit_faction(unit, plan.faction, false)?;
        }
        for objective in self
            .frontline_objectives
            .records
            .values()
            .filter(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
        {
            // Suspended records retain author intent after source invalidation.
            let owns_work = !objective.assigned_holders.is_empty()
                || objective.offensive_plan.is_some_and(|id| {
                    self.offensive
                        .controllers
                        .values()
                        .any(|owned| *owned == id)
                });
            if owns_work {
                self.validate_saved_formation_faction(objective.owner, objective.faction)?;
                self.validate_saved_formation_faction(
                    objective.execution_owner,
                    objective.faction,
                )?;
            }
            for (source, owner) in [
                (objective.source, objective.owner),
                (objective.execution_source, objective.execution_owner),
            ] {
                if self.front_line_orders.get(&source).is_none_or(|line| {
                    line.owning_faction() != objective.faction
                        || line.commanding_formation() != owner
                }) {
                    return Err(invalid("objective owner/faction disagrees with its source"));
                }
            }
            for &unit in &objective.participants {
                self.validate_saved_unit_faction(
                    unit,
                    objective.faction,
                    objective.released.contains(&unit),
                )?;
            }
        }
        for plan in self
            .fallback
            .records
            .values()
            .filter(|p| p.phase.holds_responsibility())
        {
            // A suspended source can retain history with no executing movement.
            let owns_work = self.orders.values().any(|order| {
                order.status().is_active()
                    && order.source() == MovementPlanSource::Fallback { plan_id: plan.id }
            });
            if owns_work {
                self.validate_saved_formation_faction(plan.owner, plan.faction)?;
            }
            if self
                .front_line_orders
                .get(&plan.source)
                .is_none_or(|line| line.owning_faction() != plan.faction)
            {
                return Err(invalid("fallback live source/faction mismatch"));
            }
            for segment in &plan.segments {
                if owns_work {
                    self.validate_saved_formation_faction(segment.formation, plan.faction)?;
                }
                for &unit in &segment.participants {
                    self.validate_saved_unit_faction(
                        unit,
                        plan.faction,
                        plan.released.contains(&unit),
                    )?;
                }
                if segment
                    .targets
                    .keys()
                    .any(|unit| !segment.participants.contains(unit))
                {
                    return Err(invalid("fallback target lacks participant ownership"));
                }
            }
        }
        for defence in self.defensive.records.values() {
            if !defence.suspended {
                self.validate_saved_formation_faction(defence.owner, defence.faction)?;
            }
            for &unit in defence.missions.keys() {
                self.validate_saved_unit_faction(unit, defence.faction, false)?;
            }
        }
        for (&child, &parent) in &self.command.parents {
            let faction = self
                .oob
                .formation(parent)
                .ok_or_else(|| invalid("command graph parent is absent"))?
                .faction();
            self.validate_saved_formation_faction(child, faction)?;
            if self
                .command
                .children
                .get(&parent)
                .is_none_or(|children| !children.contains(&child))
            {
                return Err(invalid("command graph parent has no matching child index"));
            }
        }
        for (&parent, children) in &self.command.children {
            let faction = self
                .oob
                .formation(parent)
                .ok_or_else(|| invalid("command graph child-list owner is absent"))?
                .faction();
            let mut seen = BTreeSet::new();
            for &child in children {
                self.validate_saved_formation_faction(child, faction)?;
                if !seen.insert(child) || self.command.parents.get(&child) != Some(&parent) {
                    return Err(invalid("command graph child/parent indexes disagree"));
                }
            }
        }
        for (&unit, &formation) in &self.command.unit_formations {
            let record = self
                .oob
                .formation(formation)
                .ok_or_else(|| invalid("command unit formation is absent"))?;
            self.validate_saved_unit_faction(unit, record.faction(), false)?;
        }
        for &formation in self
            .command
            .depths
            .keys()
            .chain(self.command.summaries.keys())
        {
            if self.oob.formation(formation).is_none() {
                return Err(invalid("command depth/summary formation is absent"));
            }
        }
        for (&source, army) in &self.command.armies {
            let line = self
                .front_line_orders
                .get(&source)
                .ok_or_else(|| invalid("Army delegation source is absent"))?;
            if army.source != source || line.commanding_formation() != army.army {
                return Err(invalid("Army delegation source identity mismatch"));
            }
            self.validate_saved_formation_faction(army.army, line.owning_faction())?;
            for (&child, &child_source) in &army.children {
                self.validate_saved_formation_faction(child, line.owning_faction())?;
                if self
                    .front_line_orders
                    .get(&child_source)
                    .is_none_or(|source| {
                        source.commanding_formation() != child
                            || source.owning_faction() != line.owning_faction()
                    })
                {
                    return Err(invalid("Army child source ownership mismatch"));
                }
            }
            for child in army
                .scope_order
                .iter()
                .chain(army.scopes.keys())
                .chain(army.retained_scopes.keys())
            {
                self.validate_saved_formation_faction(*child, line.owning_faction())?;
            }
            if army
                .offensive
                .is_some_and(|id| !self.offensive.records.contains_key(&id))
                || army
                    .child_objectives
                    .values()
                    .chain(army.overrides.values())
                    .any(|id| !self.offensive.records.contains_key(id))
                || army
                    .fallback
                    .values()
                    .any(|id| !self.fallback.records.contains_key(id))
            {
                return Err(invalid("Army delegated plan reference is absent"));
            }
        }
        for (&formation, reserve) in &self.command.reserves {
            let faction = self
                .oob
                .formation(reserve.owner)
                .ok_or_else(|| invalid("reserve owner is absent"))?
                .faction();
            if formation != reserve.formation {
                return Err(invalid("reserve formation key mismatch"));
            }
            self.validate_saved_formation_faction(formation, faction)?;
            if !reserve.committed.is_subset(&reserve.participants)
                || !reserve.manual_units.is_subset(&reserve.participants)
            {
                return Err(invalid("reserve commitment/roster mismatch"));
            }
            for &unit in &reserve.participants {
                self.validate_saved_unit_faction(
                    unit,
                    faction,
                    reserve.manual_units.contains(&unit),
                )?;
            }
            for &unit in reserve
                .destinations
                .keys()
                .chain(reserve.withdrawing.keys())
            {
                if !reserve.participants.contains(&unit) {
                    return Err(invalid("reserve destination/withdrawal ownership mismatch"));
                }
            }
        }
        for (&unit, &formation) in &self.command.reserve_by_unit {
            let reserve = self
                .command
                .reserves
                .get(&formation)
                .ok_or_else(|| invalid("reserve unit lease source is absent"))?;
            let faction = self
                .oob
                .formation(reserve.owner)
                .ok_or_else(|| invalid("reserve unit lease owner is absent"))?
                .faction();
            self.validate_saved_unit_faction(unit, faction, false)?;
        }
        for (&child_source, &army_source) in &self.command.army_by_child_source {
            if self
                .command
                .armies
                .get(&army_source)
                .is_none_or(|army| !army.children.values().any(|source| *source == child_source))
            {
                return Err(invalid("Army child source reverse index mismatch"));
            }
        }
        if self
            .command
            .army_pending
            .iter()
            .any(|source| !self.command.armies.contains_key(source))
            || self
                .command
                .reserve_pending
                .iter()
                .chain(self.command.reserve_due.values().flatten())
                .any(|formation| !self.command.reserves.contains_key(formation))
            || self
                .command
                .offensive_due
                .values()
                .flatten()
                .any(|id| !self.offensive.records.contains_key(id))
        {
            return Err(invalid(
                "pending command/timer work references an absent retained operation",
            ));
        }
        for &formation in self
            .pending_headquarters_positioning
            .iter()
            .chain(self.headquarters_manual_preferences.keys())
            .chain(self.headquarters_retry_regions.keys())
        {
            if self.oob.formation(formation).is_none() {
                return Err(invalid("HQ pending/preference/retry formation is absent"));
            }
        }
        Ok(())
    }

    pub(super) fn validate_saved_coordinate(
        &self,
        coordinate: MicroHexCoord,
    ) -> Result<(), SaveError> {
        if self.map.get(coordinate).is_none_or(|t| !t.is_traversable()) {
            return Err(invalid("operation coordinate is absent or untraversable"));
        }
        Ok(())
    }
    pub(super) fn validate_saved_route(&self, route: &PlannedRoute) -> Result<(), SaveError> {
        if route.path().is_empty() || route.path().len() > MAX_GEOMETRY {
            return Err(invalid("invalid route length"));
        }
        for &coordinate in route.path() {
            self.validate_saved_coordinate(coordinate)?;
        }
        if route
            .path()
            .windows(2)
            .any(|pair| pair[0].distance_to(pair[1]) != 1)
        {
            return Err(invalid("route contains non-adjacent edges"));
        }
        Ok(())
    }

    fn validate_saved_movement_owner(
        &self,
        unit: UnitId,
        owner: MovementPlanSource,
    ) -> Result<(), SaveError> {
        let valid = match owner {
            MovementPlanSource::Direct | MovementPlanSource::GroupArea => true,
            MovementPlanSource::FrontageMission { mission } => {
                self.frontage_mission(mission).is_some_and(|m| {
                    m.status == crate::FrontageMissionStatus::Active
                        && m.participants.binary_search(&unit).is_ok()
                })
            }
            MovementPlanSource::FormationRelocation { plan_id } => {
                self.relocations.owners.get(&unit) == Some(&plan_id)
            }
            MovementPlanSource::OffensivePlan { plan_id } => {
                self.offensive.controllers.get(&unit) == Some(&plan_id)
            }
            MovementPlanSource::ObjectiveHold { source, revision } => self
                .frontline_objectives
                .records
                .get(&source)
                .is_some_and(|objective| {
                    objective.revision == revision
                        && objective.assigned_holders.contains(&unit)
                        && !objective.released.contains(&unit)
                }),
            MovementPlanSource::OperationalReserve { formation } => {
                self.command.reserves.contains_key(&formation)
            }
            MovementPlanSource::Fallback { plan_id } => {
                self.fallback.records.contains_key(&plan_id)
            }
            MovementPlanSource::DefensiveResponse { source } => {
                self.defensive.records.contains_key(&source)
            }
            MovementPlanSource::FrontLine { order_id, .. } => {
                self.front_line_orders.contains_key(&order_id)
            }
            MovementPlanSource::HeadquartersPositioning { formation_id, .. } => self
                .oob
                .formation(formation_id)
                .is_some_and(FormationRecord::is_active),
        };
        if !valid {
            return Err(invalid("active movement has no matching command owner"));
        }
        Ok(())
    }

    fn validate_saved_operations(&self) -> Result<(), SaveError> {
        for (&id, order) in &self.front_line_orders {
            if id != order.id()
                || id.value() == 0
                || self
                    .front_line_by_formation
                    .get(&order.commanding_formation())
                    != Some(&id)
            {
                return Err(invalid("frontline identity/owner index mismatch"));
            }
            if let Some(formation) = self.oob.formation(order.commanding_formation())
                && formation.faction() != order.owning_faction()
            {
                return Err(invalid("cross-faction frontline owner"));
            }
            self.validate_saved_edges(order.reference_edges())?;
            let roster: BTreeSet<_> = order.deployment().unit_ids().iter().copied().collect();
            if roster.len() != order.deployment().unit_ids().len() {
                return Err(invalid("duplicate frontline participant"));
            }
        }
        for (&formation, &source) in &self.front_line_by_formation {
            if self
                .front_line_orders
                .get(&source)
                .is_none_or(|o| o.commanding_formation() != formation)
            {
                return Err(invalid("invalid frontline owner index"));
            }
        }
        for (&unit, &source) in &self.front_line_assignment_by_unit {
            if !self.units.contains_key(&unit)
                || self
                    .front_line_orders
                    .get(&source)
                    .is_none_or(|o| !o.deployment().unit_ids().contains(&unit))
            {
                return Err(invalid("invalid frontline participant index"));
            }
        }
        for source in self
            .pending_front_line_reconciliation
            .keys()
            .chain(self.front_line_projections.keys())
            .chain(self.front_line_continuation_seeds.keys())
            .chain(self.front_line_topologies.keys())
            .chain(self.front_line_contact_continuations.keys())
        {
            if !self.front_line_orders.contains_key(source) {
                return Err(invalid("frontline history/work references absent source"));
            }
        }
        for seed in self.front_line_continuation_seeds.values() {
            self.validate_saved_edges(&seed.edges)?;
        }
        for topology in self.front_line_topologies.values() {
            let mut component_ids = BTreeSet::new();
            for component in &topology.components {
                if !component_ids.insert(component.id) || component.id.value() == 0 {
                    return Err(invalid("duplicate/zero component identity"));
                }
                self.validate_saved_component_geometry(component)?;
            }
            if topology
                .primary
                .is_some_and(|primary| !component_ids.contains(&primary))
            {
                return Err(invalid(
                    "primary component absent from committed generation",
                ));
            }
            for component in &topology.continuation {
                self.validate_saved_component_geometry(component)?;
            }
            let max_identity = topology
                .components
                .iter()
                .chain(&topology.continuation)
                .flat_map(|c| std::iter::once(c.id).chain(c.parents.iter().copied()))
                .map(|id| id.value())
                .max()
                .unwrap_or(0);
            if topology
                .next_id
                .is_some_and(|next| next == 0 || next <= max_identity)
            {
                return Err(invalid("component allocator would reuse lineage identity"));
            }
            for &component in topology.responsibilities.values() {
                if !component_ids.contains(&component) && topology.unresolved.is_none() {
                    return Err(invalid("responsibility references absent component"));
                }
            }
        }
        for (&unit, &plan_id) in &self.relocations.owners {
            let Some(plan) = self.relocations.records.get(&plan_id) else {
                return Err(invalid("relocation lease references absent plan"));
            };
            if !self.units.contains_key(&unit)
                || !plan.participants.iter().any(|p| {
                    p.unit_id == unit
                        && !matches!(
                            p.status,
                            crate::RelocationParticipantStatus::Released(_)
                                | crate::RelocationParticipantStatus::Excluded(_)
                        )
                })
                || plan.status == crate::RelocationStatus::Cancelled
            {
                return Err(invalid("invalid relocation participant lease"));
            }
        }
        for (&id, plan) in &self.relocations.records {
            if plan.id != id || id.0 == 0 || id.0 > self.relocations.next_id {
                return Err(invalid("relocation identity/allocator mismatch"));
            }
            let participants: BTreeSet<_> = plan.participants.iter().map(|p| p.unit_id).collect();
            if participants.len() != plan.participants.len() {
                return Err(invalid("duplicate relocation participant"));
            }
            let admitted = plan
                .participants
                .iter()
                .filter(|p| !matches!(p.status, crate::RelocationParticipantStatus::Excluded(_)))
                .map(|p| (p.unit_id, p.destination))
                .collect::<BTreeMap<_, _>>();
            let proposed = plan
                .preview
                .participants
                .iter()
                .map(|p| (p.unit_id, p.destination))
                .collect::<BTreeMap<_, _>>();
            if admitted != proposed || proposed.len() != plan.preview.participants.len() {
                return Err(invalid(
                    "relocation participants differ from admitted deployment",
                ));
            }
            for participant in &plan.preview.participants {
                self.validate_saved_route(&participant.route)?;
            }
        }
        self.offensive.validate_saved_storage().map_err(invalid)?;
        for plan in self.offensive.records.values() {
            if plan.objective_cells.len() > MAX_GEOMETRY
                || plan.execution.participants.len() > MAX_RECORDS
            {
                return Err(invalid("offensive geometry/roster budget exceeded"));
            }
            for &coordinate in &plan.objective_cells {
                self.validate_saved_coordinate(coordinate)?;
            }
            if plan
                .execution
                .participants
                .iter()
                .map(|p| p.unit_id)
                .collect::<BTreeSet<_>>()
                .len()
                != plan.execution.participants.len()
            {
                return Err(invalid("duplicate offensive participant"));
            }
        }
        for (&source, objective) in &self.frontline_objectives.records {
            if source != objective.source
                || !matches!(
                    objective.policy_version,
                    crate::FrontLineObjectiveRules::VERSION
                        | crate::FrontLineObjectiveRules::TACTICAL_VERSION
                        | crate::FrontLineObjectiveRules::TACTICAL_REVIEW_VERSION
                        | crate::FrontLineObjectiveRules::TACTICAL_CONCENTRATED_VERSION
                        | crate::FrontLineObjectiveRules::TACTICAL_BROAD_VERSION
                )
                || !(1..=MAX_UNITS_PER_HEX as u16).contains(&objective.objective.minimum_holders)
                || !objective.released.is_subset(&objective.participants)
                || !objective
                    .assigned_holders
                    .is_subset(&objective.participants)
                || !objective.holders.is_subset(&objective.participants)
            {
                return Err(invalid("invalid objective identity/policy/roster"));
            }
            self.validate_saved_coordinate(objective.objective.target)?;
            if objective.phase != crate::FrontLineObjectivePhase::Cleared
                && (!self.front_line_orders.contains_key(&source)
                    || !self
                        .front_line_orders
                        .contains_key(&objective.execution_source)
                    || self
                        .frontline_objectives
                        .by_execution
                        .get(&objective.execution_source)
                        != Some(&source))
            {
                return Err(invalid(
                    "active objective source/ownership reference mismatch",
                ));
            }
        }
        for (&execution, &source) in &self.frontline_objectives.by_execution {
            if self
                .frontline_objectives
                .records
                .get(&source)
                .is_none_or(|o| {
                    o.execution_source != execution
                        || o.phase == crate::FrontLineObjectivePhase::Cleared
                })
            {
                return Err(invalid("invalid objective execution index"));
            }
        }
        for (&id, plan) in &self.fallback.records {
            if id != plan.id || id.0 == 0 || id.0 > self.fallback.next_id {
                return Err(invalid("fallback identity/allocator mismatch"));
            }
            for &coordinate in &plan.cells {
                self.validate_saved_coordinate(coordinate)?;
            }
            if plan.cells.len() > MAX_GEOMETRY || plan.segments.len() > MAX_RECORDS {
                return Err(invalid("fallback geometry budget exceeded"));
            }
            if plan
                .predecessor
                .is_some_and(|p| !self.fallback.records.contains_key(&p))
                || plan
                    .successor
                    .is_some_and(|p| !self.fallback.records.contains_key(&p))
            {
                return Err(invalid("fallback continuation reference missing"));
            }
        }
        for (&source, defence) in &self.defensive.records {
            if source != defence.source || !self.front_line_orders.contains_key(&source) {
                return Err(invalid("defensive source reference mismatch"));
            }
            for (&unit, &mission) in &defence.missions {
                if !defence.participants.contains(&unit)
                    || !defence.responses.contains_key(&mission)
                {
                    return Err(invalid("defensive mission ownership mismatch"));
                }
            }
        }
        for (&unit, &formation) in &self.command.reserve_by_unit {
            if self
                .command
                .reserves
                .get(&formation)
                .is_none_or(|r| !r.participants.contains(&unit))
            {
                return Err(invalid("reserve ownership reference mismatch"));
            }
        }
        let mut checked = BTreeSet::new();
        for &child in self.command.parents.keys() {
            let mut seen = BTreeSet::new();
            let mut cursor = child;
            loop {
                if checked.contains(&cursor) {
                    break;
                }
                if !seen.insert(cursor) {
                    return Err(invalid("operational command graph cycle"));
                }
                let Some(&next) = self.command.parents.get(&cursor) else {
                    break;
                };
                cursor = next;
            }
            checked.extend(seen);
        }
        if let Some(encounter) = &self.encounter {
            self.validate_saved_coordinate(encounter.rules.objective)?;
            if encounter.rules.hold_ticks == 0
                || encounter.rules.deadline_ticks == 0
                || encounter.commander.policy_version != crate::CommanderRules::VERSION
                || self
                    .oob
                    .formation(encounter.player_formation)
                    .is_none_or(|f| f.faction() != FactionId::SideA)
                || self
                    .oob
                    .formation(encounter.opponent_formation)
                    .is_none_or(|f| f.faction() != FactionId::SideB)
                || encounter.commander.participants.iter().any(|id| {
                    self.units
                        .get(id)
                        .is_none_or(|u| u.faction() != FactionId::SideB)
                })
            {
                return Err(invalid("invalid encounter authority/rules/roster"));
            }
            encounter
                .commander
                .validate_saved_history()
                .map_err(invalid)?;
            if let Some(outcome) = encounter.outcome {
                let tick = match outcome {
                    crate::EncounterOutcome::AttackerVictory { tick }
                    | crate::EncounterOutcome::DefenderVictory { tick } => tick,
                };
                if tick != self.clock.elapsed() {
                    return Err(invalid("terminal encounter tick disagrees with clock"));
                }
            }
        }
        Ok(())
    }

    fn validate_saved_edges(&self, edges: &[FrontLineEdge]) -> Result<(), SaveError> {
        if edges.is_empty() || edges.len() > MAX_GEOMETRY {
            return Err(invalid("invalid frontline edge count"));
        }
        let mut identities = BTreeSet::new();
        for edge in edges {
            if self.map.get(edge.friendly()).is_none()
                || self.map.get(edge.opposing()).is_none()
                || edge.friendly().distance_to(edge.opposing()) != 1
                || edge
                    .physical_edge()
                    .is_none_or(|identity| !identities.insert(identity))
            {
                return Err(invalid("invalid/repeated frontline physical identity"));
            }
        }
        Ok(())
    }

    fn validate_saved_component_geometry(
        &self,
        component: &crate::FrontComponent,
    ) -> Result<(), SaveError> {
        self.validate_saved_edges(&component.edges)?;
        let closed = component.kind == crate::FrontComponentKind::Closed;
        if component.vertices.len() != component.edges.len().saturating_add(1)
            || (component.vertices.first() == component.vertices.last()) != closed
        {
            return Err(invalid("incomplete frontline component cycle/chain"));
        }
        for (edge, pair) in component.edges.iter().zip(component.vertices.windows(2)) {
            let Some(identity) = edge.physical_edge() else {
                return Err(invalid("invalid component edge"));
            };
            if pair[0] == pair[1]
                || !identity.endpoints().contains(&pair[0])
                || !identity.endpoints().contains(&pair[1])
            {
                return Err(invalid(
                    "component vertices disagree with physical contact edges",
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn freeze_persistence_state(&self) -> Self {
        Self {
            countries: Default::default(),
            handoffs: self.handoffs.clone(),
            production: self.production.clone(),
            equipment: self.equipment.clone(),
            equipment_industry: self.equipment_industry.clone(),
            equipment_distribution: self.equipment_distribution.clone(),
            equipment_work: Default::default(),
            opponent: self.opponent.clone(),
            force_policy: self.force_policy.clone(),
            player_orders: self.player_orders.clone(),
            transport: self.transport.clone(),
            composition: Default::default(),
            lifecycle: self.lifecycle.clone(),
            templates: self.templates.clone(),
            artillery: self.artillery.clone(),
            artillery_index: Default::default(),
            tactical_advance_scopes: self.tactical_advance_scopes.clone(),
            strength: Default::default(),
            frontage_missions: self.frontage_missions.clone(),
            offensive_recovery: self.offensive_recovery.clone(),
            intelligence: self.intelligence.clone(),
            intelligence_work: Default::default(),
            personnel: Default::default(),
            command_personnel: Default::default(),
            battle_groups: Default::default(),
            logistics_commander: None,
            frontline_objectives: self.frontline_objectives.clone(),
            encounter: self.encounter.clone(),
            relocations: self.relocations.clone(),
            relocation_checked_membership: NonAuthoritative::default(),
            relocation_active_ids: NonAuthoritative::default(),
            command: self.command.clone(),
            gap_diagnostics: Default::default(),
            reintegration: self.reintegration.clone(),
            defensive: self.defensive.clone(),
            fallback: self.fallback.clone(),
            offensive: self.offensive.clone(),
            progress: Default::default(),
            map: Default::default(),
            river_crossings: Default::default(),
            supply: Default::default(),
            control: self.control.clone(),
            control_revision: self.control_revision,
            units: self.units.clone(),
            next_unit_id: self.next_unit_id,
            occupancy: Default::default(),
            occupancy_revision: self.occupancy_revision,
            orders: self.orders.clone(),
            active_movement_order_ids: Default::default(),
            movement_reservations: Default::default(),
            destination_intents: self.destination_intents.clone(),
            active_destination_intent_ids: Default::default(),
            combats: self.combats.clone(),
            active_combat_ids: Default::default(),
            active_combat_by_target: Default::default(),
            engagements: Default::default(),
            next_combat_id: self.next_combat_id,
            next_combat_command_sequence: self.next_combat_command_sequence,
            combat_rules: self.combat_rules,
            combat_revision: self.combat_revision,
            recovery_rules: self.recovery_rules,
            recovery_candidates: Default::default(),
            unit_state_revision: self.unit_state_revision,
            front_line_orders: self.front_line_orders.clone(),
            front_line_by_formation: self.front_line_by_formation.clone(),
            front_line_assignment_by_unit: self.front_line_assignment_by_unit.clone(),
            pending_front_line_reconciliation: self.pending_front_line_reconciliation.clone(),
            pending_headquarters_positioning: self.pending_headquarters_positioning.clone(),
            headquarters_manual_preferences: self.headquarters_manual_preferences.clone(),
            headquarters_retry_regions: self.headquarters_retry_regions.clone(),
            headquarters_positioning_policy: self.headquarters_positioning_policy,
            headquarters_positioning_outcomes: Default::default(),
            work_diagnostics: Default::default(),
            front_line_occupancy_dependencies: self.front_line_occupancy_dependencies.clone(),
            front_line_dependency_coordinates: self.front_line_dependency_coordinates.clone(),
            front_line_projection_revisions: self.front_line_projection_revisions.clone(),
            front_line_continuation_seeds: self.front_line_continuation_seeds.clone(),
            front_line_projections: self.front_line_projections.clone(),
            front_line_topologies: self.front_line_topologies.clone(),
            front_line_contact_continuations: self.front_line_contact_continuations.clone(),
            front_line_contact_audits: Default::default(),
            front_line_sector_partition_cache: Default::default(),
            oob_structure_revision: self.oob_structure_revision,
            operational_membership_revision: self.operational_membership_revision,
            manoeuvre_roster_revision: self.manoeuvre_roster_revision,
            observed_oob_operational_boundary_revision: self
                .observed_oob_operational_boundary_revision,
            next_formation_id: self.next_formation_id,
            next_operational_assignment_id: self.next_operational_assignment_id,
            next_operational_assignment_sequence: self.next_operational_assignment_sequence,
            next_front_line_order_id: self.next_front_line_order_id,
            front_line_revision: self.front_line_revision,
            contact: Default::default(),
            contact_friction: self.contact_friction,
            movement_rule_revision: self.movement_rule_revision,
            clock: self.clock,
            oob: Default::default(),
            #[cfg(test)]
            front_line_route_search_count: Default::default(),
            #[cfg(test)]
            effective_front_line_recomputation_count: Default::default(),
            #[cfg(test)]
            front_line_sector_partition_recomputation_count: Default::default(),
            #[cfg(test)]
            front_line_reconciliation_work_count: Default::default(),
            #[cfg(test)]
            headquarters_positioning_work_count: Default::default(),
            #[cfg(test)]
            headquarters_positioning_route_search_count: Default::default(),
            #[cfg(test)]
            destination_intent_route_search_count: Default::default(),
            #[cfg(test)]
            destination_intent_work_count: Default::default(),
            #[cfg(test)]
            destination_contact_submission_count: Default::default(),
        }
    }
}
