use super::*;
use crate::{
    CommandResult, FrozenSimulation, GameCommand, PersonnelCategory, SaveMetadata,
    TerritorialControl, UnitRole, decode_save, encode_save, map_fingerprint,
};

fn state() -> GameState {
    crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap()
}

fn inputs() -> (Vec<CountryTemplate>, CountrySetup) {
    (
        serde_json::from_str(TEMPLATES).unwrap(),
        serde_json::from_str(DEMO_SETUP).unwrap(),
    )
}

#[test]
fn rejects_invalid_templates_and_setup_without_partially_installing_countries() {
    let mut game = state();
    game.enable_supply(crate::national_resources_supply_config())
        .unwrap();
    let original = game.clone();
    for case in 0..15 {
        let (mut catalog, mut setup) = inputs();
        match case {
            0 => catalog.push(catalog[0].clone()),
            1 => catalog[0].name = " ".into(),
            2 => catalog[0].short_label = "a".repeat(17),
            3 => setup.countries.push(setup.countries[0].clone()),
            4 => setup.countries[1].id = CountryId::new(42),
            5 => setup
                .unit_owners
                .push((UnitId::new(u32::MAX), CountryId::new(1))),
            6 => setup
                .unit_owners
                .push((UnitId::new(1001), CountryId::new(2))),
            7 => setup.side_defaults.push(setup.side_defaults[1]),
            8 => setup.source_owners[0].1 = CountryId::new(2),
            9 => setup.source_owners.clear(),
            10 => setup.source_owners.push(setup.source_owners[0]),
            11 => setup.countries[0].personnel.raw = u64::MAX,
            // Pools fit alone, but adding the starting roster would overflow the ledger.
            12 => setup.countries[0].personnel = PersonnelPools::new(u64::from(u32::MAX), 0, 0, 0),
            13 => setup.personnel = false,
            _ => setup.side_defaults.clear(),
        }
        assert!(
            game.install_countries(&catalog, &setup).is_err(),
            "accepted case {case}"
        );
        assert_eq!(game, original, "partially installed case {case}");
    }
    let invalid = DEMO_SETUP.replace("\"civilian_factories\": 3", "\"civilian_factories\": -1");
    assert!(serde_json::from_str::<CountrySetup>(&invalid).is_err());
    let invalid = DEMO_SETUP.replace(
        "\"military_factories\": 2",
        "\"military_factories\": 4294967296",
    );
    assert!(serde_json::from_str::<CountrySetup>(&invalid).is_err());
    let mut bare = state();
    let (templates, setup) = inputs();
    assert!(bare.install_countries(&templates, &setup).is_err());
}

#[test]
fn designer_legacy_library_prevents_rebinding_even_at_tick_zero() {
    use crate::{TemplateBattalion, TemplateChange, TemplateDraft, TemplateGroup, TemplateSlotId};
    let mut game = state();
    game.enable_supply(crate::national_resources_supply_config())
        .unwrap();
    let (templates, setup) = inputs();
    game.clone().install_countries(&templates, &setup).unwrap();
    let draft = TemplateDraft {
        name: "First".into(),
        groups: vec![TemplateGroup {
            id: TemplateSlotId(1),
            parent: None,
            kind: crate::FormationKind::Regiment,
            battalions: vec![TemplateBattalion {
                id: TemplateSlotId(2),
                kind: crate::BattalionType::Infantry,
            }],
            companies: vec![],
        }],
    };
    let command = GameCommand::ChangeTemplate {
        issuing_faction: FactionId::SideA,
        change: TemplateChange::Create(draft),
    };
    assert!(matches!(
        game.apply_country_command(CountryId::legacy(FactionId::SideA), &command),
        Ok(CommandResult::TemplateChanged(_))
    ));
    let before = game.clone();
    assert!(game.install_countries(&templates, &setup).is_err());
    assert_eq!(game, before);
    let bytes = save_bytes(&game);
    let restored = decode_save(&bytes)
        .unwrap()
        .1
        .restore_with_supply_environment(
            game.map().clone(),
            game.river_crossings().clone(),
            game.supply_config().unwrap().clone(),
        )
        .unwrap();
    assert_eq!(restored, game);
    assert_eq!(bytes, save_bytes(&restored));
}

#[test]
fn explicit_country_only_save_has_stable_ownership_and_inactive_factories() {
    let mut game = state();
    let (mut templates, mut setup) = inputs();
    setup.personnel = false;
    setup.national_supply = false;
    setup.source_owners.clear();
    for c in &mut setup.countries {
        c.personnel = PersonnelPools::default();
    }
    let extra = CountryId::new(71);
    templates.push(CountryTemplate {
        id: extra,
        name: "Third country".into(),
        short_label: "C".into(),
    });
    setup.countries.push(ScenarioCountry {
        id: extra,
        faction: FactionId::SideA,
        national_supply: 101,
        civilian_factories: 51,
        military_factories: 37,
        personnel: PersonnelPools::default(),
        automatic_conversion: false,
    });
    let unit = UnitId::new(1001);
    setup.unit_owners.push((unit, extra));
    game.install_countries(&templates, &setup).unwrap();
    let national = game.country(extra).unwrap().clone();
    let checkpoint = game.clone();
    assert!(game.install_countries(&templates, &setup).is_err());
    assert_eq!(game, checkpoint);
    game.advance_ticks(96);
    let bytes = save_bytes(&game);
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        crate::COUNTRY_SAVE_FORMAT_VERSION
    );
    let restored = decode_save(&bytes)
        .unwrap()
        .1
        .restore(game.map().clone())
        .unwrap();
    assert_eq!(restored, game);
    assert_eq!(restored.country(extra), Some(&national));
    assert_eq!(restored.unit_country(unit), Some(extra));
    assert!(!restored.personnel_state().enabled());
    assert!(restored.supply_config().is_none());
}

fn save_bytes(game: &GameState) -> Vec<u8> {
    let metadata = SaveMetadata {
        name: "Countries".into(),
        scenario: "countries-test".into(),
        map_fingerprint: map_fingerprint(game.map()),
        content_fingerprint: national_resources_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    encode_save(&metadata, &FrozenSimulation::capture(game).unwrap()).unwrap()
}

fn loan_to_host(game: &mut GameState, recipient: UnitId) {
    let preview = game
        .preview_battle_group(&crate::BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: crate::BattleGroupAction::Create {
                host: crate::FormationId::new(112),
                name: "Loan fixture".into(),
                loan_units: vec![recipient],
                duration_ticks: None,
            },
        })
        .unwrap();
    assert!(matches!(
        game.apply_country_command(
            CountryId::new(1),
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            }
        ),
        Ok(CommandResult::BattleGroup(
            crate::BattleGroupCommandResult::Created { .. }
        ))
    ));
}

#[test]
fn third_country_restores_its_own_staffing_and_continues_on_a_shared_side() {
    let mut game = state();
    let (mut templates, mut setup) = inputs();
    setup.national_supply = false;
    setup.source_owners.clear();
    let extra = CountryId::new(71);
    let mut third = setup.countries[0].clone();
    third.id = extra;
    third.personnel = PersonnelPools::new(4, 2, 0, 0);
    setup.countries.push(third);
    templates.push(CountryTemplate {
        id: extra,
        name: "Third country".into(),
        short_label: "C".into(),
    });
    let recipient = UnitId::new(1001);
    setup.unit_owners.push((recipient, extra));
    game.install_countries(&templates, &setup).unwrap();
    // A tactical loan to Country A's host must keep this third-country
    // battalion drawing from its original national account, including on load.
    loan_to_host(&mut game, recipient);
    let position = game.unit(recipient).unwrap().position();
    game.set_control(position, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    game.set_initial_unit_personnel(recipient, crate::PersonnelCounts::new(700, 80, 20))
        .unwrap();
    let a = CountryId::new(1);
    let a_pools = game.country_personnel_pools(a);
    let mut restored = decode_save(&save_bytes(&game))
        .unwrap()
        .1
        .restore(game.map().clone())
        .unwrap();
    for state in [&mut game, &mut restored] {
        state.advance_ticks(4);
        assert_eq!(state.unit_country(recipient), Some(extra));
        assert_eq!(
            state.country_personnel_pools(extra),
            Some(PersonnelPools::new(4, 0, 0, 0))
        );
        assert_eq!(state.country_personnel_pools(a), a_pools);
        assert_eq!(
            state
                .unit_personnel_status(recipient)
                .unwrap()
                .actual
                .regular,
            702
        );
    }
    assert_eq!(save_bytes(&restored), save_bytes(&game));
}

#[test]
fn independent_commands_use_the_owning_country_even_for_allies_on_one_side() {
    let mut game = state();
    let (mut templates, mut setup) = inputs();
    setup.national_supply = false;
    setup.source_owners.clear();
    let a = CountryId::new(1);
    let allied = CountryId::new(71);
    let side = FactionId::SideA;
    let regiment = crate::FormationId::new(112);
    let division = crate::FormationId::new(110);
    let hq = game.oob().formation(regiment).unwrap().hq_unit().unwrap();
    setup.unit_owners.push((hq, allied));
    let mut third = setup.countries[0].clone();
    third.id = allied;
    setup.countries.push(third);
    templates.push(CountryTemplate {
        id: allied,
        name: "Third country".into(),
        short_label: "C".into(),
    });
    game.install_countries(&templates, &setup).unwrap();
    game.enable_named_commanders(1).unwrap();
    assert_eq!(game.independent_commands(a).len(), 4);
    assert_eq!(game.independent_commands(allied).len(), 1);
    assert_eq!(game.independent_commands(allied)[0].formation, regiment);
    assert!(game.independent_commands(allied)[0].blocked.is_some());
    assert!(game.country_command_parents(a, regiment).is_empty());
    assert!(game.country_command_parents(allied, regiment).is_empty());
    let assign = GameCommand::AssignFormation {
        issuing_faction: side,
        formation: regiment,
        parent: division,
        expected_membership_revision: game.operational_membership_revision(),
    };
    let prior = game.clone();
    assert!(game.apply_country_command(a, &assign).is_err());
    assert!(game.apply_country_command(allied, &assign).is_err());
    assert!(game.apply_faction_command(side, &assign).is_err());
    assert_eq!(
        game.apply_command(&assign),
        CommandResult::CommandAssignment(crate::CommandAssignmentResult::Rejected(
            crate::CommandAssignmentRejection::CountryAuthorityRequired
        ))
    );
    assert_eq!(game, prior);
    let keep = GameCommand::KeepFormationIndependent {
        issuing_faction: side,
        formation: regiment,
        keep: true,
    };
    assert!(game.apply_country_command(a, &keep).is_err());
    game.apply_country_command(allied, &keep).unwrap();
    assert!(game.independent_commands(allied).is_empty());
    assert_eq!(game.independent_commands(a).len(), 4);
}

#[test]
fn demo_resources_follow_units_through_assignment_exhaustion_and_encoded_resume() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/northern_italy");
    let map = ech_core::imported_map::ImportedMap::load(&path)
        .unwrap()
        .map;
    let mut game = crate::build_national_resources_demo(map).unwrap();
    let a = CountryId::new(1);
    let b = CountryId::new(2);
    let b_pools = game.country_personnel_pools(b);
    let owners = game.countries.unit_owners.clone();
    let a_summary = game.country_personnel_summary(a);
    let hq = game
        .units()
        .find(|u| u.role() == UnitRole::Headquarters && game.unit_country(u.id()) == Some(a))
        .unwrap()
        .id();
    assert_eq!(game.unit_country(hq), Some(a));
    assert!(matches!(
        game.apply_country_command(
            a,
            &GameCommand::AssignFormation {
                issuing_faction: FactionId::SideA,
                formation: crate::PERSONNEL_COMMAND_ASSIGNABLE,
                parent: crate::PERSONNEL_COMMAND_PARENT,
                expected_membership_revision: game.operational_membership_revision(),
            }
        ),
        Ok(CommandResult::CommandAssignment(
            crate::CommandAssignmentResult::Assigned { .. }
        ))
    ));
    loan_to_host(&mut game, UnitId::new(1001));
    assert_eq!(game.country_personnel_summary(a), a_summary);
    assert_eq!(owners, game.countries.unit_owners);
    game.apply_country_command(
        a,
        &GameCommand::ConvertPersonnel {
            issuing_faction: FactionId::SideA,
            category: PersonnelCategory::Officer,
            quantity: 2,
        },
    )
    .unwrap();
    assert_eq!(game.country_personnel_pools(b), b_pools);
    let isolated = crate::PERSONNEL_COMMAND_ISOLATED;
    let blocked = game.unit_personnel_status(isolated).unwrap().actual;
    game.advance_ticks(2);
    let mut restored = decode_save(&save_bytes(&game))
        .unwrap()
        .1
        .restore_with_supply_environment(
            game.map().clone(),
            Default::default(),
            crate::national_resources_supply_config(),
        )
        .unwrap();
    for _ in 0..18 {
        assert_eq!(
            restored.advance_one_tick_detailed(),
            game.advance_one_tick_detailed()
        );
        assert_eq!(save_bytes(&restored), save_bytes(&game));
    }
    assert_eq!(game.country(a).unwrap().national_supply, 0);
    assert_eq!(game.country(a).unwrap().delivered_supply, 24);
    assert_eq!(
        game.unit_personnel_status(isolated).unwrap().actual,
        blocked
    );
    assert!(game.unit_supply_status(isolated).unwrap().stock > 0);
    assert_eq!(game.unit_country(isolated), Some(a));
    assert_eq!(
        game.control_at(game.unit(isolated).unwrap().position()),
        Some(TerritorialControl::Controlled(FactionId::SideA))
    );
}
