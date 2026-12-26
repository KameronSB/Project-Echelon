use super::*;
use crate::{
    CompanyAllocation, CompanyKind, EquipmentModelId, RiverCrossings, SupportCompany,
    TemplateBattalion, TemplateChange, TemplateDraft, TemplateGroup, TemplateSlotId,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

fn opening() -> GameState {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let crossings = RiverCrossings::test_environment(&map, &[]);
    let mut game = crate::build_support_northern_italy_free_play(map, crossings).unwrap();
    game.initialise_equipment().unwrap();
    game
}

fn design(companies: Vec<SupportCompany>) -> TemplateDraft {
    TemplateDraft {
        name: "Mixed Regiment".into(),
        groups: vec![TemplateGroup {
            id: TemplateSlotId(1),
            parent: None,
            kind: FormationKind::Regiment,
            battalions: [
                (4, BattalionType::CavalryRecon),
                (2, BattalionType::Infantry),
                (3, BattalionType::MotorisedInfantry),
            ]
            .into_iter()
            .map(|(id, kind)| TemplateBattalion {
                id: TemplateSlotId(id),
                kind,
            })
            .collect(),
            companies,
        }],
    }
}

// A reviewed conversion reorganises the design only. Physical equipment
// remains pegged to the original mixed V1 revision.
fn updated_regiment() -> TemplateDraft {
    let mut draft = design(Vec::new());
    for b in &mut draft.groups[0].battalions {
        b.kind = BattalionType::Infantry;
    }
    draft
}

#[test]
fn stable_models_cover_every_role_and_company() {
    let mut expected = BTreeSet::from([Family::Headquarters]);
    for kind in BattalionType::ALL {
        let rows: Vec<_> = kind.equipment_establishment().collect();
        assert!(!rows.is_empty());
        for (f, n) in rows {
            assert!(n > 0);
            expected.insert(f);
        }
    }
    for c in CompanyKind::ALL {
        expected.insert(c.equipment_family());
    }
    assert_eq!(expected.into_iter().collect::<Vec<_>>(), Family::ALL);
    for (i, f) in Family::ALL.into_iter().enumerate() {
        assert_eq!(f as usize, i);
        assert_eq!(f.model(), EquipmentModelId(i as u16 + 1));
        assert!(f.accepts(f.model()));
        assert!(!f.accepts(EquipmentModelId(0)));
        assert!(!f.accepts(EquipmentModelId(u16::MAX)));
        assert_eq!(
            Family::ALL
                .into_iter()
                .filter(|candidate| candidate.accepts(f.model()))
                .count(),
            1
        );
    }
}

#[test]
fn both_sides_bind_once_central_and_distributed_to_original_slots() {
    let mut game = opening();
    let mut conversions = Vec::new();
    for (base, regiment) in [(1000, 112), (2000, 212)] {
        let id = FormationId::new(regiment);
        let hq = UnitId::new(base + 190);
        let country = game.unit_country(hq).unwrap();
        let companies = CompanyKind::LEGACY
            .into_iter()
            .flat_map(|kind| {
                [CompanyAllocation::Central, CompanyAllocation::Distributed]
                    .map(|allocation| SupportCompany { kind, allocation })
            })
            .collect();
        let key = game
            .templates
            .import_legacy_opening(country, &design(companies))
            .unwrap();
        let quote = game.templates.get(key).unwrap().equipment_establishment();
        let original = game.equipment_totals(country, Family::LightAntiTank);
        game.bind_equipment_regiment(id, key).unwrap();
        assert_eq!(game.equipment_template(id), Some(key));
        for (slot, unit) in [
            (1, hq),
            (2, UnitId::new(base + 10)),
            (3, UnitId::new(base + 11)),
            (4, UnitId::new(base + 12)),
        ] {
            assert_eq!(
                game.unit_equipment_inventory(unit)
                    .map(|(f, q)| (f, q.held))
                    .collect::<BTreeMap<_, _>>(),
                quote[&TemplateSlotId(slot)]
            );
        }
        // Two implicit infantry allowances of 2 are replaced. Each
        // distributed share is counted once, including the cavalry share.
        let guns = game.equipment_totals(country, Family::LightAntiTank);
        assert_eq!(guns.held, original.held - 4 + 24);
        assert_eq!(game.unit_equipment(hq, Family::LightAntiTank).held, 12);
        for i in 10..=12 {
            assert_eq!(
                game.unit_equipment(UnitId::new(base + i), Family::LightAntiTank)
                    .held,
                4
            );
        }
        assert!(game.bind_equipment_regiment(id, key).is_err());
        conversions.push((country, id, key, guns));
    }
    for (country, id, key, guns) in conversions {
        let next = game
            .templates
            .apply(
                country,
                &TemplateChange::Convert {
                    base: key,
                    draft: updated_regiment(),
                },
            )
            .unwrap();
        assert_ne!(next, key);
        assert_eq!(game.equipment_template(id), Some(key));
        assert_eq!(game.equipment_totals(country, Family::LightAntiTank), guns);
    }
    game.validate_equipment().unwrap();
    let before = game.clone();
    let bytes = bincode::serialize(&game.equipment).unwrap();
    game.equipment = bincode::deserialize(&bytes).unwrap();
    game.restore_equipment().unwrap();
    assert_eq!(game, before);
    assert_eq!(bincode::serialize(&game.equipment).unwrap(), bytes);
}

#[test]
fn damages_do_not_bid_overdraw_or_cross_countries() {
    let mut game = opening();
    let f = Family::InfantryEquipment;
    let a = UnitId::new(1001);
    let b = UnitId::new(2001);
    let owner = game.unit_country(a).unwrap();
    game.opening_shortage(a, f, 23, 14).unwrap();
    game.opening_shortage(b, f, 11, 3).unwrap();
    game.opening_stock(owner, f, 10).unwrap();
    assert_eq!(
        game.equipment_deficits().collect::<Vec<_>>(),
        [(a, f, 23), (b, f, 11)]
    );
    let before = game.clone();
    assert!(!game.issue_equipment(a, f, 11));
    assert!(!game.issue_equipment(b, f, 1));
    assert!(!game.issue_equipment(a, Family::Truck, 1));
    assert!(!game.credit_equipment(owner, f, u64::MAX));
    assert!(game.opening_stock(owner, f, u64::MAX).is_err());
    assert!(game.opening_shortage(a, f, 1, 0).is_err());
    assert_eq!(game, before);
    assert!(game.credit_equipment(owner, f, 14));
    assert!(!game.issue_equipment(a, f, 24));
    assert!(game.issue_equipment(a, f, 23));
    let q = game.unit_equipment(a, f);
    assert_eq!(q.damaged(), 14);
    assert_eq!(q.missing(), 0);
    assert_eq!(game.equipment_totals(owner, f).stockpile, 1);
    assert_eq!(game.equipment_deficits().collect::<Vec<_>>(), [(b, f, 11)]);
    game.validate_equipment().unwrap();
}

#[test]
fn replacements_preserve_existing_artillery_and_specialist_losses_and_ammunition() {
    let mut game = opening();
    for base in [1000, 2000] {
        for slot in [61, 64, 71, 72, 81, 82, 83, 85, 86] {
            let id = UnitId::new(base + slot);
            let (family, authorised) = game
                .unit(id)
                .unwrap()
                .battalion_type()
                .unwrap()
                .dedicated_equipment()
                .unwrap();
            let owner = game.unit_country(id).unwrap();
            let ammo = game.artillery.records[&id].ammunition;
            let initial = game.equipment_totals(owner, family);
            game.apply_artillery_gun_losses(id, 51);
            let remaining = authorised - (u16::from(authorised) * 51 / 100) as u8;
            let fraction = game.artillery.records[&id].gun_loss_remainder;
            assert_eq!(game.unit_equipment(id, family).held, u16::from(remaining));
            assert_eq!(game.artillery.records[&id].operational_guns, remaining);
            assert!(game.credit_equipment(owner, family, 1));
            assert!(game.issue_equipment(id, family, 1));
            assert_eq!(game.artillery.records[&id].gun_loss_remainder, fraction);
            assert_eq!(game.artillery.records[&id].operational_guns, remaining + 1);
            game.validate_artillery_records().unwrap();
            game.apply_artillery_gun_losses(id, 49);
            let t = game.equipment_totals(owner, family);
            assert_eq!(t.lost - initial.lost, u64::from(authorised));
            assert_eq!(game.unit_equipment(id, family).held, 1);
            assert_eq!(game.artillery.records[&id].ammunition, ammo);
        }
    }
    game.validate_equipment().unwrap();
    game.validate_artillery_records().unwrap();
    let deficits = game.equipment_deficits().collect::<Vec<_>>();
    let bytes = bincode::serialize(&game.equipment).unwrap();
    game.equipment = bincode::deserialize(&bytes).unwrap();
    game.restore_equipment().unwrap();
    assert_eq!(game.equipment_deficits().collect::<Vec<_>>(), deficits);
}

#[test]
fn new_or_removed_custodians_cannot_mint_or_duplicate_stock() {
    let mut game = opening();
    let id = UnitId::new(1061);
    let owner = game.unit_country(id).unwrap();
    let family = Family::LightArtillery;
    game.opening_shortage(id, family, 2, 3).unwrap();
    game.defeat_unit(id);
    game.defeat_unit(id);
    let t = game.equipment_totals(owner, family);
    assert_eq!((t.lost, t.stockpile), (10, 0));
    assert_eq!(game.unit_equipment_inventory(id).count(), 0);
    assert!(!game.issue_equipment(id, family, 1));
    let hq = UnitId::new(1190);
    game.remove_unit_from_map(hq, true);
    assert_eq!(
        game.equipment_totals(owner, Family::Headquarters).stockpile,
        1
    );
    let new = UnitId::new(200_000);
    let pos = game.unit(id).unwrap().position();
    game.insert_unit_for_country(
        owner,
        Unit::new_battalion(
            new,
            crate::FactionId::SideA,
            "New",
            pos,
            BattalionType::LightArtillery,
        ),
    )
    .unwrap();
    assert_eq!(game.unit_equipment(new, family).missing(), 12);
    assert_eq!(game.artillery.records[&new].operational_guns, 0);
    game.validate_equipment().unwrap();
}

#[test]
fn forged_physical_or_national_balances_are_rejected() {
    let game = opening();
    let id = UnitId::new(1081);
    let owner = game.unit_country(id).unwrap();
    let mut altered = game.clone();
    altered
        .artillery
        .records
        .get_mut(&id)
        .unwrap()
        .operational_guns -= 1;
    assert!(altered.restore_equipment().is_err());
    let mut altered = game.clone();
    altered
        .artillery
        .records
        .get_mut(&id)
        .unwrap()
        .gun_loss_remainder = 1;
    assert!(altered.restore_equipment().is_err());
    let mut altered = game.clone();
    let rows = altered.equipment.inventories.get_mut(&id).unwrap();
    rows.push(rows[0]);
    assert!(altered.restore_equipment().is_err());
    let mut altered = game.clone();
    altered.equipment.national.get_mut(&owner).unwrap()[0].stockpile += 1;
    assert!(altered.restore_equipment().is_err());
    let mut altered = game;
    altered.equipment.version = 0;
    assert!(altered.validate_equipment().is_err());
}

#[test]
fn v21_continues_real_production_delivery_damage_and_pinned_demand() {
    use crate::{
        CommandResult, EquipmentSetup, FactionId, FrozenSimulation, GameCommand, ProductionOrder,
        ProductionResult, SaveMetadata, decode_save, encode_save,
    };
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let crossings = RiverCrossings::test_environment(&map, &[]);
    let mut game =
        crate::build_support_northern_italy_free_play(map.clone(), crossings.clone()).unwrap();
    let regiment = FormationId::new(112);
    let gun = UnitId::new(1061);
    let hq = UnitId::new(1190);
    let owner = game.unit_country(gun).unwrap();
    let family = Family::LightArtillery;
    let key = game
        .templates
        .import_legacy_opening(
            owner,
            &design(vec![
                SupportCompany {
                    kind: CompanyKind::Signals,
                    allocation: CompanyAllocation::Central,
                },
                SupportCompany {
                    kind: CompanyKind::AntiTank,
                    allocation: CompanyAllocation::Distributed,
                },
            ]),
        )
        .unwrap();
    let setup = EquipmentSetup {
        shortages: vec![(gun, family, 4, 1), (hq, Family::Communications, 3, 2)],
        regiments: vec![(regiment, key)],
        stock: vec![(owner, Family::Communications, 2)],
        ..Default::default()
    };
    game.enable_equipment(&setup).unwrap();
    game.templates
        .apply(
            owner,
            &TemplateChange::Convert {
                base: key,
                draft: updated_regiment(),
            },
        )
        .unwrap();
    let side = FactionId::SideA;
    game.apply_country_command(
        owner,
        &GameCommand::SetSupplyFactories {
            issuing_faction: side,
            assigned: 2,
        },
    )
    .unwrap();
    assert!(matches!(
        game.apply_country_command(
            owner,
            &GameCommand::EquipmentProduction {
                issuing_faction: side,
                order: ProductionOrder::Create {
                    model: family.model(),
                    factories: 2,
                    priority: 5
                }
            }
        )
        .unwrap(),
        CommandResult::EquipmentProduction(ProductionResult::Applied(_))
    ));
    for _ in 0..5 {
        game.advance_one_tick();
    }
    let meta = SaveMetadata {
        name: "Equipment continuation".into(),
        scenario: crate::FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: crate::map_fingerprint(&map),
        content_fingerprint: crate::free_play_content_fingerprint(),
        player_faction: Some(side),
        objective_demo: None,
    };
    let bytes = encode_save(&meta, &FrozenSimulation::capture(&game).unwrap()).unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        crate::EQUIPMENT_SAVE_FORMAT_VERSION
    );
    let (_, frozen) = decode_save(&bytes).unwrap();
    let mut restored = frozen
        .restore_with_supply_environment(map, crossings, crate::free_play_supply_config())
        .unwrap();
    assert_eq!(restored.equipment_template(regiment), Some(key));
    assert_eq!(
        restored
            .unit_equipment(hq, Family::Communications)
            .authorised,
        16
    );
    for _ in 0..24 {
        assert_eq!(
            game.advance_one_tick_detailed(),
            restored.advance_one_tick_detailed()
        );
    }
    let end = game.unit_equipment(gun, family);
    assert!(game.equipment_totals(owner, family).produced > 0);
    assert!(end.missing() < 4);
    assert_eq!(end.damaged(), 1);
    assert_eq!(
        u16::from(game.artillery_status(gun).unwrap().operational_guns),
        end.operational
    );
    game.validate_equipment().unwrap();
    assert_eq!(game, restored);
    assert_eq!(
        encode_save(&meta, &FrozenSimulation::capture(&game).unwrap()).unwrap(),
        encode_save(&meta, &FrozenSimulation::capture(&restored).unwrap()).unwrap()
    );
}

#[test]
fn company_at_uses_only_operational_distributed_guns() {
    use crate::CompanyAllocation::{Central, Distributed};
    let formation = FormationId::new(112);
    let infantry = UnitId::new(1010);
    let tank = UnitId::new(2004);
    for (allocation, expected) in [(Central, 0), (Distributed, 2)] {
        let mut game = opening();
        let owner = game.unit_country(infantry).unwrap();
        let key = game
            .templates
            .import_legacy_opening(
                owner,
                &design(vec![SupportCompany {
                    kind: CompanyKind::AntiTank,
                    allocation,
                }]),
            )
            .unwrap();
        game.bind_equipment_regiment(formation, key).unwrap();
        let target = game.unit(infantry).unwrap().position();
        let power = |state: &GameState| state.estimate_anti_tank(target, &[infantry], &[tank]);
        assert_eq!(power(&game), (expected, None));
        if allocation == Distributed {
            game.opening_shortage(infantry, Family::LightAntiTank, 2, 1)
                .unwrap();
            assert_eq!(power(&game), (1, None));
            game.apply_artillery_gun_losses(infantry, 25);
            assert_eq!(power(&game), (0, None));
            game.opening_stock(owner, Family::LightAntiTank, 2).unwrap();
            assert!(game.issue_equipment(infantry, Family::LightAntiTank, 2));
            assert!(power(&game).0 > 0);
        }
        game.validate_equipment().unwrap();
    }
}
