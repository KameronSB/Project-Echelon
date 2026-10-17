//! Personnel envelope, migration and identity-reference regressions.
use super::*;
use crate::{
    AppointmentRankPolicy, BattleGroupAction, BattleGroupRequest, CommandAssignmentResult,
    CommandResult, GameCommand, OfficerBillet, OfficerRank, OfficerStatus, PersonnelConfig,
    PersonnelCounts, PersonnelPools, SupplyOffReplacementPolicy, UnitId,
};

fn fixture() -> GameState {
    let mut state = crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    state
        .enable_personnel(PersonnelConfig::v1(
            [PersonnelPools::new(3, 0, 0, 0); 2],
            SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    let mut ranks = AppointmentRankPolicy::default();
    ranks.overrides.insert(
        (
            FactionId::SideA,
            crate::FormationKind::BattalionFormation,
            OfficerBillet::Commander,
        ),
        OfficerRank::Major,
    );
    state
        .enable_named_commanders_with_policy(5721, ranks)
        .unwrap();
    state
        .set_initial_unit_personnel(UnitId::new(1001), PersonnelCounts::new(700, 70, 19))
        .unwrap();
    state
        .set_initial_unit_personnel(UnitId::new(1002), PersonnelCounts::new(700, 20, 5))
        .unwrap();
    assert!(matches!(
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::KeepFormationIndependent {
                    issuing_faction: FactionId::SideA,
                    formation: FormationId::new(140),
                    keep: true,
                }
            )
            .unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::IndependenceRetained { .. })
    ));
    state.advance_ticks(3);
    state
}

fn metadata(state: &GameState) -> SaveMetadata {
    SaveMetadata {
        name: "Personnel envelope regression".into(),
        scenario: "personnel-envelope-test-v1".into(),
        map_fingerprint: map_fingerprint(state.map()),
        content_fingerprint: "c".repeat(64),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    }
}

/// A deliberately forged checksum-correct payload exercises validation, rather
/// than encode_save's preflight rejecting the fixture before decoding begins.
fn unvalidated_v6(metadata: &SaveMetadata, snapshot: &FrozenSimulation) -> Vec<u8> {
    let payload = codec()
        .serialize(&(
            metadata,
            snapshot,
            &snapshot.river_binding,
            &snapshot.supply_binding,
            &snapshot.logistics_binding,
            &snapshot.battle_group_binding,
            snapshot.personnel_binding.as_ref().unwrap(),
        ))
        .unwrap();
    let mut bytes = Vec::with_capacity(HEADER_BYTES + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&PERSONNEL_SAVE_FORMAT_VERSION.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    bytes
}

fn rejects_before_exposing_authority(state: &GameState, snapshot: &FrozenSimulation) {
    let original = FrozenSimulation::capture(state)
        .unwrap()
        .canonical_bytes()
        .unwrap();
    if let Ok((_, decoded)) = decode_save(&unvalidated_v6(&metadata(state), snapshot)) {
        assert!(decoded.restore(state.map().clone()).is_err());
    }
    assert_eq!(
        FrozenSimulation::capture(state)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        original
    );
}

#[test]
fn v6_roundtrip_keeps_people_ranks_names_appointments_and_allocation_residuals() {
    let state = fixture();
    assert!(!state.command_personnel.casualty_cursors.is_empty());
    assert!(!state.personnel.allocation_debts.is_empty());
    let frozen = FrozenSimulation::capture(&state).unwrap();
    let bytes = encode_save(&metadata(&state), &frozen).unwrap();
    assert_eq!(&bytes[8..12], &PERSONNEL_SAVE_FORMAT_VERSION.to_le_bytes());
    let (_, decoded) = decode_save(&bytes).unwrap();
    let mut restored = decoded.restore(state.map().clone()).unwrap();
    assert_eq!(restored.command_personnel, state.command_personnel);
    assert_eq!(restored.personnel, state.personnel);
    assert_eq!(
        FrozenSimulation::capture(&restored)
            .unwrap()
            .canonical_bytes()
            .unwrap(),
        frozen.canonical_bytes().unwrap()
    );
    assert!(restored.formation_kept_independent(FormationId::new(140)));
    let mut uninterrupted = state.clone();
    for _ in 0..32 {
        assert_eq!(
            restored.advance_one_tick_detailed(),
            uninterrupted.advance_one_tick_detailed()
        );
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
}

#[test]
fn v6_rejects_forged_ledger_reserves_missing_deficits_and_personnel_references() {
    let state = fixture();
    let frozen = FrozenSimulation::capture(&state).unwrap();
    let mut bad = frozen.clone();
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .personnel
        .ledger
        .losses[0] += 1;
    rejects_before_exposing_authority(&state, &bad);
    let mut bad = frozen.clone();
    bad.personnel_binding.as_mut().unwrap().personnel.reserves[0].officers += 1;
    rejects_before_exposing_authority(&state, &bad);
    let mut bad = frozen.clone();
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .personnel
        .deficits
        .remove(&UnitId::new(1002));
    rejects_before_exposing_authority(&state, &bad);
    let mut bad = frozen.clone();
    let record = bad
        .personnel_binding
        .as_mut()
        .unwrap()
        .personnel
        .records
        .remove(&UnitId::new(1001))
        .unwrap();
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .personnel
        .records
        .insert(UnitId::new(u32::MAX), record);
    rejects_before_exposing_authority(&state, &bad);
    let mut bad = frozen;
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .personnel
        .ledger
        .initial[0] = u64::MAX;
    assert!(decode_save(&unvalidated_v6(&metadata(&state), &bad)).is_err());
}

#[test]
fn v6_rejects_invalid_or_uncounted_named_officer_assignments() {
    let state = fixture();
    let frozen = FrozenSimulation::capture(&state).unwrap();
    let id = state
        .command_personnel
        .records
        .values()
        .find(|officer| officer.status == OfficerStatus::Active)
        .unwrap()
        .id;
    for case in 0..6 {
        let mut bad = frozen.clone();
        let officer = bad
            .personnel_binding
            .as_mut()
            .unwrap()
            .command
            .records
            .get_mut(&id)
            .unwrap();
        match case {
            0 => officer.personnel_slot = u32::MAX,
            1 => officer.container = UnitId::new(u32::MAX),
            2 => {
                officer.formation = Some(FormationId::new(u32::MAX));
                officer.last_formation = FormationId::new(u32::MAX);
            }
            3 => officer.faction = officer.faction.opposite(),
            4 => officer.birth_date.month = 0,
            _ => officer.name = "x".repeat(97),
        }
        rejects_before_exposing_authority(&state, &bad);
    }
    let mut bad = frozen.clone();
    let names = state
        .command_personnel
        .records
        .values()
        .filter(|officer| {
            officer.status == OfficerStatus::Active && officer.container == UnitId::new(1001)
        })
        .map(|officer| officer.id)
        .collect::<Vec<_>>();
    assert!(names.len() > 1);
    let slot = bad.personnel_binding.as_ref().unwrap().command.records[&names[0]].personnel_slot;
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .command
        .records
        .get_mut(&names[1])
        .unwrap()
        .personnel_slot = slot;
    rejects_before_exposing_authority(&state, &bad);
    let mut bad = frozen;
    let officer = bad
        .personnel_binding
        .as_mut()
        .unwrap()
        .command
        .records
        .values_mut()
        .find(|officer| {
            officer.status == OfficerStatus::Active
                && officer.formation == Some(FormationId::new(10001))
                && officer.billet == OfficerBillet::Deputy
        })
        .unwrap();
    officer.billet = OfficerBillet::ChiefOfStaff;
    rejects_before_exposing_authority(&state, &bad);
}

#[test]
fn v6_rejects_missing_independence_or_casualty_cursor_targets() {
    let state = fixture();
    let frozen = FrozenSimulation::capture(&state).unwrap();
    let mut bad = frozen.clone();
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .command
        .retained_independent
        .insert(FormationId::new(u32::MAX));
    rejects_before_exposing_authority(&state, &bad);
    let mut bad = frozen;
    bad.personnel_binding
        .as_mut()
        .unwrap()
        .command
        .casualty_cursors
        .insert(UnitId::new(u32::MAX), 1);
    rejects_before_exposing_authority(&state, &bad);
}

#[derive(Serialize, Deserialize)]
struct LegacyUnitPayload {
    id: UnitId,
    faction: FactionId,
    technical_label: String,
    position: MicroHexCoord,
    movement_profile: crate::MovementProfile,
    role: crate::UnitRole,
    combat_profile: crate::CombatProfileId,
    strength: crate::Strength,
    maximum_strength: crate::Strength,
    organisation: crate::Organisation,
    maximum_organisation: crate::Organisation,
    disposition: crate::UnitDisposition,
}

#[test]
fn personnel_derived_unit_fields_leave_the_original_unit_wire_layout_exact() {
    let state = fixture();
    for unit in state.units() {
        let original = LegacyUnitPayload {
            id: unit.id(),
            faction: unit.faction(),
            technical_label: unit.technical_label().into(),
            position: unit.position(),
            movement_profile: unit.movement_profile(),
            role: unit.role(),
            combat_profile: unit.combat_profile_id(),
            strength: unit.strength(),
            maximum_strength: unit.maximum_strength(),
            organisation: unit.organisation(),
            maximum_organisation: unit.maximum_organisation(),
            disposition: unit.disposition(),
        };
        let bytes = codec().serialize(unit).unwrap();
        assert_eq!(bytes, codec().serialize(&original).unwrap());
        let _: LegacyUnitPayload = codec().deserialize(&bytes).unwrap();
    }
}

#[test]
fn personnel_off_sessions_keep_exact_legacy_envelope_shapes_and_do_not_acquire_people() {
    let mut state = crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    let snapshot = FrozenSimulation::capture(&state).unwrap();
    let saved = metadata(&state);
    let encoded = encode_save(&saved, &snapshot).unwrap();
    assert_eq!(&encoded[8..12], &SAVE_FORMAT_VERSION.to_le_bytes());
    assert_eq!(
        &encoded[HEADER_BYTES..],
        codec().serialize(&(&saved, &snapshot)).unwrap()
    );
    let (_, decoded) = decode_save(&encoded).unwrap();
    let restored = decoded.restore(state.map().clone()).unwrap();
    assert!(!restored.personnel_state().enabled());
    assert!(!restored.named_commanders_enabled());
    assert!(restored.personnel_pools(FactionId::SideA).is_none());
    let preview = state
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Create {
                host: FormationId::new(112),
                name: "Legacy host".into(),
                loan_units: vec![UnitId::new(1001)],
                duration_ticks: None,
            },
        })
        .unwrap();
    state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )
        .unwrap();
    let snapshot = FrozenSimulation::capture(&state).unwrap();
    assert!(snapshot.personnel_binding.is_none());
    let encoded = encode_save(&saved, &snapshot).unwrap();
    assert_eq!(
        &encoded[8..12],
        &BATTLE_GROUP_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    let expected = codec()
        .serialize(&(
            &saved,
            &snapshot,
            &snapshot.river_binding,
            &snapshot.supply_binding,
            &snapshot.logistics_binding,
            snapshot.battle_group_binding.as_ref().unwrap(),
        ))
        .unwrap();
    assert_eq!(&encoded[HEADER_BYTES..], expected);
    let (_, decoded) = decode_save(&encoded).unwrap();
    let restored = decoded.restore(state.map().clone()).unwrap();
    assert!(!restored.personnel_state().enabled());
    assert!(!restored.named_commanders_enabled());
}
