use std::path::PathBuf;

use ech_core::imported_map::ImportedMap;
use ech_sim::{
    CommandAssignmentResult, CommandResult, FactionId, FormationId, FrozenSimulation, GameCommand,
    PERSONNEL_COMMAND_ASSIGNABLE, PERSONNEL_COMMAND_BOTTLENECK, PERSONNEL_COMMAND_DEPLETED,
    PERSONNEL_COMMAND_ISOLATED, PERSONNEL_COMMAND_PARENT, PERSONNEL_COMMAND_SCENARIO_ID,
    PERSONNEL_SAVE_FORMAT_VERSION, PersonnelCategory, PersonnelCommandResult, ReplacementReason,
    SaveMetadata, UnitId, build_personnel_command_demo, decode_save, encode_save, map_fingerprint,
    personnel_command_supply_config,
};

fn scenario() -> ech_sim::GameState {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy");
    let data = ImportedMap::load(&path).expect("checked-in V2 terrain");
    build_personnel_command_demo(data.map).expect("valid personnel demonstration")
}

fn bytes(state: &ech_sim::GameState) -> Vec<u8> {
    FrozenSimulation::capture(state)
        .unwrap()
        .canonical_bytes()
        .unwrap()
}

#[test]
fn demonstration_has_purposeful_hqs_finite_pools_and_preserved_logical_hierarchy() {
    let state = scenario();
    assert_eq!(state.units().count(), 82);
    for side in [FactionId::SideA, FactionId::SideB] {
        let pools = state.personnel_pools(side).unwrap();
        assert_eq!(
            (pools.raw, pools.regular, pools.ncos, pools.officers),
            (600, 60, 6, 2)
        );
        let alert = state.independent_hq_alert(side);
        assert_eq!(
            alert.ready,
            vec![FormationId::new(if side == FactionId::SideA {
                140
            } else {
                240
            })]
        );
        assert!(alert.no_legal_parent.is_empty());
    }
    let division = FormationId::new(110);
    let regiments: Vec<_> = state.oob().children(division).collect();
    assert_eq!(regiments.len(), 3);
    assert!(
        regiments
            .iter()
            .all(|regiment| state.oob().children(regiment.id()).count() == 3)
    );
    assert_eq!(
        state
            .formation_personnel_summary(division)
            .unwrap()
            .containers,
        10
    );
    assert!(state.commander_for_formation(division).is_some());
    assert!(
        regiments
            .iter()
            .all(|regiment| state.commander_for_formation(regiment.id()).is_some())
    );
    assert!(
        state
            .unit_personnel_status(PERSONNEL_COMMAND_BOTTLENECK)
            .unwrap()
            .leadership_factor_basis_points
            < 10_000
    );
}

#[test]
fn typed_conversion_assignment_and_queries_preserve_people_and_subtrees() {
    let mut state = scenario();
    let before = state.personnel_pools(FactionId::SideA).unwrap();
    let names = state.command_personnel_state().clone();
    let unit_count = state.units().count();
    let organic_parent = state
        .oob()
        .formation(PERSONNEL_COMMAND_ASSIGNABLE)
        .unwrap()
        .administrative_parent();
    assert!(matches!(
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ConvertPersonnel {
                    issuing_faction: FactionId::SideA,
                    category: PersonnelCategory::Officer,
                    quantity: 10,
                }
            )
            .unwrap(),
        CommandResult::Personnel(PersonnelCommandResult::Converted { quantity: 10, .. })
    ));
    let after = state.personnel_pools(FactionId::SideA).unwrap();
    assert_eq!(after.raw, before.raw - 10);
    assert_eq!(after.officers, before.officers + 10);
    assert_eq!((after.regular, after.ncos), (before.regular, before.ncos));
    assert_eq!(before.checked_total(), after.checked_total());
    assert!(matches!(
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::AssignFormation {
                    issuing_faction: FactionId::SideA,
                    formation: PERSONNEL_COMMAND_ASSIGNABLE,
                    parent: PERSONNEL_COMMAND_PARENT,
                    expected_membership_revision: state.operational_membership_revision(),
                }
            )
            .unwrap(),
        CommandResult::CommandAssignment(CommandAssignmentResult::Assigned { .. })
    ));
    assert_eq!(state.units().count(), unit_count);
    assert_eq!(
        state
            .oob()
            .formation(PERSONNEL_COMMAND_ASSIGNABLE)
            .unwrap()
            .administrative_parent(),
        organic_parent
    );
    assert_eq!(
        state
            .command_personnel_state()
            .officers()
            .collect::<Vec<_>>(),
        names.officers().collect::<Vec<_>>()
    );
    assert!(
        state
            .independent_hq_alert(FactionId::SideA)
            .ready
            .is_empty()
    );
    let checkpoint = bytes(&state);
    for _ in 0..5 {
        let _ = state.independent_hq_alert(FactionId::SideA);
        let _ = state.eligible_command_parents(FactionId::SideA, PERSONNEL_COMMAND_ASSIGNABLE);
        let _ = state.commanders_for_formation(FormationId::new(110));
        let _ = state.formation_personnel_summary(FormationId::new(101));
    }
    assert_eq!(checkpoint, bytes(&state));
}

#[test]
fn actual_v2_connection_blocks_pocket_replacements_and_v6_resumes_exactly() {
    let mut state = scenario();
    let pocket = state
        .unit_personnel_status(PERSONNEL_COMMAND_ISOLATED)
        .unwrap()
        .actual;
    let depleted = state
        .unit_personnel_status(PERSONNEL_COMMAND_DEPLETED)
        .unwrap()
        .actual;
    state.advance_ticks(5);
    assert_eq!(
        state
            .unit_personnel_status(PERSONNEL_COMMAND_ISOLATED)
            .unwrap()
            .actual,
        pocket
    );
    assert_eq!(
        state
            .unit_personnel_status(PERSONNEL_COMMAND_ISOLATED)
            .unwrap()
            .reason,
        ReplacementReason::Isolated
    );
    assert!(
        state
            .unit_personnel_status(PERSONNEL_COMMAND_DEPLETED)
            .unwrap()
            .actual
            .total()
            > depleted.total()
    );
    let metadata = SaveMetadata {
        name: "Personnel continuation".into(),
        scenario: PERSONNEL_COMMAND_SCENARIO_ID.into(),
        map_fingerprint: map_fingerprint(state.map()),
        content_fingerprint: "b".repeat(64),
        player_faction: Some(FactionId::SideB),
        objective_demo: None,
    };
    let encoded = encode_save(&metadata, &FrozenSimulation::capture(&state).unwrap()).unwrap();
    assert_eq!(
        &encoded[8..12],
        &PERSONNEL_SAVE_FORMAT_VERSION.to_le_bytes()
    );
    let (loaded_metadata, frozen) = decode_save(&encoded).unwrap();
    assert_eq!(loaded_metadata, metadata);
    let mut restored = frozen
        .restore_with_supply_environment(
            state.map().clone(),
            Default::default(),
            personnel_command_supply_config(),
        )
        .unwrap();
    assert_eq!(bytes(&restored), bytes(&state));
    for _ in 0..40 {
        assert_eq!(
            state.advance_one_tick_detailed(),
            restored.advance_one_tick_detailed()
        );
        assert_eq!(bytes(&restored), bytes(&state));
    }
    // Inspecting an enemy does not authorize orders or reserve conversions.
    let checkpoint = bytes(&state);
    assert!(
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ClearMovementPlan {
                    unit_id: UnitId::new(2001)
                }
            )
            .is_err()
    );
    assert!(
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ConvertPersonnel {
                    issuing_faction: FactionId::SideB,
                    category: PersonnelCategory::Regular,
                    quantity: 1,
                }
            )
            .is_err()
    );
    assert_eq!(checkpoint, bytes(&state));
}
