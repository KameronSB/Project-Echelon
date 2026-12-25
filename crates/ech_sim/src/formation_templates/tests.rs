use super::*;
use crate::{
    BattalionType::{HeavyArtillery, Infantry, LightAntiTank},
    CompanyAllocation::{Central, Distributed},
    CompanyKind, CountryId,
    FormationKind::{Brigade, Division, Regiment},
    PersonnelCounts,
};

const A: CountryId = CountryId::new(100);
const B: CountryId = CountryId::new(200);

fn group(
    id: u32,
    parent: Option<u32>,
    kind: FormationKind,
    roles: &[BattalionType],
) -> TemplateGroup {
    TemplateGroup {
        id: TemplateSlotId(id),
        parent: parent.map(TemplateSlotId),
        kind,
        battalions: roles
            .iter()
            .enumerate()
            .map(|(i, &kind)| TemplateBattalion {
                id: TemplateSlotId(id * 1000 + i as u32),
                kind,
            })
            .collect(),
        companies: Vec::new(),
    }
}

fn regiment() -> TemplateDraft {
    TemplateDraft {
        name: "1st Infantry".into(),
        groups: vec![group(1, None, Regiment, &[Infantry; 3])],
    }
}

#[test]
fn five_by_five_artillery_is_legal_with_exact_costs_and_advice() {
    let mut groups = vec![group(1, None, Division, &[])];
    groups.extend((2..=6).map(|id| group(id, Some(1), Regiment, &[HeavyArtillery; 5])));
    let draft = TemplateDraft {
        name: "Artillery concentration".into(),
        groups,
    };
    let quote = draft.summary().unwrap();
    assert_eq!(quote.battalions, 25);
    assert_eq!(quote.personnel, PersonnelCounts::new(18_260, 2_682, 758));
    assert_eq!(quote.hq_personnel, PersonnelCounts::new(1460, 182, 58));
    assert_eq!(quote.artillery_guns, 300);
    assert_eq!(quote.ammunition, 400);
    assert_eq!(quote.supply_percent, 6550);
    assert_eq!(quote.movement_ticks, [9, 15, 28]);
    assert_eq!(
        quote.equipment[&TemplateEquipment::Headquarters(Regiment)],
        5
    );
    assert_eq!(
        quote.equipment[&TemplateEquipment::Battalion(HeavyArtillery)],
        300
    );
    assert_eq!(
        quote.warnings,
        [
            TemplateWarning::NoManoeuvre,
            TemplateWarning::HighSupply,
            TemplateWarning::LargeEstablishment
        ]
    );
    let mut library = TemplateLibrary::default();
    for owner in [A, B] {
        let key = library
            .apply(owner, &TemplateChange::Create(draft.clone()))
            .unwrap();
        assert_eq!(library.get(key).unwrap().summary, quote);
    }
}

#[test]
fn nested_direct_and_mixed_rosters_keep_all_catalogue_prices_and_best_ratings() {
    let allowed = TemplateBattalion::choices().collect::<Vec<_>>();
    assert_eq!(allowed.len(), BattalionType::ALL.len() - 1);
    let mut expected = PersonnelCounts::new(320, 64, 16);
    for kind in BattalionType::ALL {
        if kind == LightAntiTank {
            assert!(!allowed.contains(&kind));
            assert_eq!(kind.support().unwrap().authorised_equipment, 26);
        } else {
            assert!(allowed.contains(&kind));
            expected.add(kind.definition().personnel);
        }
    }
    let draft = TemplateDraft {
        name: "Mixed".into(),
        groups: vec![
            group(1, None, Division, &allowed[9..]),
            group(2, Some(3), Regiment, &allowed[1..8]),
            group(3, Some(1), Brigade, &allowed[8..9]),
            group(4, Some(1), Regiment, &allowed[..1]),
        ],
    };
    let quote = draft.summary().unwrap();
    assert_eq!(quote.battalions, 14);
    assert_eq!(quote.personnel, expected);
    assert_eq!(quote.hq_personnel, PersonnelCounts::new(320, 64, 16));
    assert_eq!(quote.movement_ticks, [12, 20, 36]);
    assert_eq!((quote.artillery_guns, quote.ammunition), (48, 66));
    assert_eq!(
        (quote.anti_tank, quote.engineering, quote.air_defence),
        (9, 100, 100)
    );
    assert_eq!(
        quote.equipment[&TemplateEquipment::Battalion(BattalionType::HeavyAntiTank)],
        45
    );
    assert!(
        quote
            .warnings
            .contains(&TemplateWarning::CommandSpan(TemplateSlotId(2)))
    );
    let mut draft = draft;
    draft.groups.swap(1, 2);
    assert_eq!(draft.summary().unwrap(), quote);
}

#[test]
fn distributing_every_company_preserves_one_whole_bill_and_obeys_the_side_cap() {
    let mut draft = regiment();
    let standard = draft.summary().unwrap();
    let mut people = PersonnelCounts::default();
    let mut supply = 0;
    for kind in CompanyKind::ALL {
        draft.groups[0].companies.push(SupportCompany {
            kind,
            allocation: Central,
        });
        people.add(kind.definition().personnel);
        supply += u32::from(kind.definition().supply_percent);
    }
    let central = draft.summary().unwrap();
    assert_eq!(central.companies, 12);
    assert_eq!(central.organic_anti_tank, 0);
    assert_eq!(central.company_personnel, people);
    assert_eq!(central.supply_percent, standard.supply_percent + supply);
    assert_eq!(
        central.personnel.total(),
        standard.personnel.total() + people.total()
    );
    for company in &mut draft.groups[0].companies {
        company.allocation = Distributed;
    }
    let distributed = draft.summary().unwrap();
    assert_eq!(distributed.organic_anti_tank, 2);
    assert_eq!(
        distributed,
        TemplateSummary {
            organic_anti_tank: 2,
            ..central
        }
    );
    let regiment = &mut draft.groups[0];
    for &company in &regiment.companies {
        let definition = company.kind.definition();
        let shares = regiment.company_shares(company);
        assert_eq!(shares.len(), 3);
        assert_eq!(
            shares.iter().map(|s| s.personnel.total()).sum::<u64>(),
            definition.personnel.total()
        );
        assert_eq!(
            shares.iter().map(|s| u32::from(s.equipment)).sum::<u32>(),
            distributed.equipment[&TemplateEquipment::Company(company.kind)]
        );
    }
    let anti_tank = regiment.companies[0];
    let before = regiment.company_shares(anti_tank);
    regiment.battalions.reverse();
    assert_eq!(regiment.company_shares(anti_tank), before);
    regiment.companies.push(anti_tank);
    let repeated = draft.summary().unwrap();
    assert_eq!(repeated.organic_anti_tank, 2);
    assert_eq!(
        repeated.equipment[&TemplateEquipment::Company(CompanyKind::AntiTank)],
        24
    );
    for battalion in &mut draft.groups[0].battalions {
        battalion.kind = HeavyArtillery;
    }
    let unsuitable = draft.summary().unwrap();
    assert_eq!(unsuitable.organic_anti_tank, 0);
    assert!(
        unsuitable
            .warnings
            .contains(&TemplateWarning::NoOrganicRecipient(TemplateSlotId(1)))
    );
}

#[test]
fn incomplete_work_can_be_previewed_but_cannot_be_published() {
    let mut draft = regiment();
    draft.name.clear();
    draft.groups[0].battalions.clear();
    assert_eq!(draft.preview().unwrap().hq_personnel.total(), 50);
    for name in [
        String::new(),
        "  ".into(),
        "bad\nname".into(),
        "é".repeat(33),
    ] {
        draft.name = name;
        assert_eq!(draft.summary(), Err(TemplateError::InvalidName));
    }
    draft.name = "é".repeat(32);
    assert_eq!(
        draft.summary(),
        Err(TemplateError::EmptyGroup(TemplateSlotId(1)))
    );
    draft.groups[0].battalions.push(TemplateBattalion {
        id: TemplateSlotId(u32::MAX),
        kind: Infantry,
    });
    assert!(draft.summary().is_ok());
    assert_eq!(draft.next_slot(), TemplateSlotId(2));
}

#[test]
fn invalid_hierarchy_duplicate_slots_and_legacy_choices_fail_atomically() {
    let mut library = TemplateLibrary::default();
    let key = library
        .apply(A, &TemplateChange::Create(regiment()))
        .unwrap();
    let before = library.clone();
    let root = group(1, None, Division, &[Infantry]);
    let regiment = group(2, Some(1), Regiment, &[Infantry]);
    let mut invalid_company = root.clone();
    invalid_company.companies.push(SupportCompany {
        kind: CompanyKind::Supply,
        allocation: Distributed,
    });
    let mut duplicate = regiment.clone();
    duplicate.battalions[0].id = root.battalions[0].id;
    let mut collision = regiment.clone();
    collision.battalions[0].id = root.id;
    for groups in [
        vec![],
        vec![
            root.clone(),
            group(2, Some(3), Brigade, &[]),
            group(3, Some(2), Regiment, &[Infantry]),
        ],
        vec![root.clone(), group(2, Some(2), Regiment, &[Infantry])],
        vec![root.clone(), group(2, Some(99), Brigade, &[Infantry])],
        vec![root.clone(), group(2, None, Regiment, &[Infantry])],
        vec![root.clone(), group(2, Some(1), Division, &[Infantry])],
        vec![root.clone(), group(2, Some(1), Brigade, &[])],
        vec![root.clone(), regiment.clone(), regiment],
        vec![root.clone(), duplicate],
        vec![root, collision],
        vec![group(0, None, Division, &[Infantry])],
        vec![group(1, None, FormationKind::Army, &[Infantry])],
        vec![group(1, None, Brigade, &[LightAntiTank])],
        vec![group(
            1,
            None,
            Regiment,
            &[Infantry; MAX_TEMPLATE_BATTALIONS + 1],
        )],
        vec![invalid_company],
    ] {
        let draft = TemplateDraft {
            name: "Invalid".into(),
            groups,
        };
        assert!(
            library
                .apply(A, &TemplateChange::Edit { base: key, draft })
                .is_err()
        );
        assert_eq!(library, before);
    }
}

#[test]
fn pinned_versions_duplicates_and_rejections_survive_round_trip() {
    let mut library = TemplateLibrary::default();
    let first = library
        .apply(A, &TemplateChange::Create(regiment()))
        .unwrap();
    let other = library
        .apply(B, &TemplateChange::Create(regiment()))
        .unwrap();
    let mut changed = regiment();
    changed.name = "Renamed and reinforced".into();
    changed.groups[0].battalions[1].kind = HeavyArtillery;
    let edit = TemplateChange::Edit {
        base: first,
        draft: changed,
    };
    let newer = library.apply(A, &edit).unwrap();
    let copy = TemplateChange::Duplicate {
        source: first,
        name: "Copy of version one".into(),
    };
    let duplicate = library.apply(A, &copy).unwrap();
    assert_eq!(first.id, newer.id);
    assert_eq!(newer.version, 2);
    assert_ne!(first.id, duplicate.id);
    assert_eq!(library.get(first).unwrap().draft, regiment());
    assert_eq!(
        library.get(duplicate).unwrap().summary,
        regiment().summary().unwrap()
    );
    assert_eq!(library.get(newer).unwrap().summary.artillery_guns, 12);
    assert_eq!(
        library.latest(A).map(|t| t.key).collect::<Vec<_>>(),
        [newer, duplicate]
    );
    assert_eq!(library.latest(B).next().unwrap().key, other);
    assert_eq!(library.revision(), 4);
    let before = library.clone();
    assert_eq!(library.apply(A, &edit), Err(TemplateError::StaleVersion));
    assert_eq!(library.apply(B, &edit), Err(TemplateError::WrongOwner));
    assert_eq!(library.apply(B, &copy), Err(TemplateError::WrongOwner));
    assert_eq!(
        library.validate(|id| id == A),
        Err(TemplateError::WrongOwner)
    );
    assert_eq!(library, before);
    let bytes = bincode::serialize(&library).unwrap();
    let mut restored: TemplateLibrary = bincode::deserialize(&bytes).unwrap();
    assert_eq!(library, restored);
    assert_eq!(bincode::serialize(&restored).unwrap(), bytes);
    assert_eq!(library.apply(A, &copy), restored.apply(A, &copy));
    assert_eq!(library, restored);
}

#[test]
fn decoder_rejects_duplicate_missing_out_of_order_or_cross_country_revisions() {
    let entry = |id, version, owner| {
        (
            TemplateKey {
                id: TemplateId(id),
                version,
            },
            owner,
            regiment(),
        )
    };
    let first = entry(1, 1, A);
    for sequence in [
        vec![entry(0, 1, A)],
        vec![entry(1, 0, A)],
        vec![entry(2, 1, A)],
        vec![first.clone(), first.clone()],
        vec![first.clone(), entry(1, 2, B)],
        vec![first.clone(), entry(1, 3, A)],
        vec![first, entry(2, 1, B), entry(1, 2, A)],
    ] {
        let bytes = bincode::serialize(&sequence).unwrap();
        assert!(bincode::deserialize::<TemplateLibrary>(&bytes).is_err());
    }
    assert!(bincode::deserialize::<TemplateLibrary>(&u64::MAX.to_le_bytes()).is_err());
}

#[test]
fn library_storage_bounds_reject_without_consuming_a_revision() {
    let mut large = TemplateDraft {
        name: "Large".into(),
        groups: vec![group(1, None, Division, &[])],
    };
    for id in 2..=MAX_TEMPLATE_GROUPS as u32 {
        let mut regiment = group(id, Some(1), Regiment, &[Infantry; 4]);
        regiment.companies = vec![
            SupportCompany {
                kind: CompanyKind::Supply,
                allocation: Central,
            };
            MAX_TEMPLATE_COMPANIES
        ];
        large.groups.push(regiment);
    }
    let mut library = TemplateLibrary::default();
    let change = TemplateChange::Create(large);
    let entry_size = {
        library.apply(A, &change).unwrap();
        bincode::serialized_size(&library).unwrap() - 8
    };
    let capacity = (8 * 1024 * 1024 - 8) / entry_size;
    assert!(capacity < 4096);
    for _ in 1..capacity {
        library.apply(A, &change).unwrap();
    }
    assert_eq!(library.apply(A, &change), Err(TemplateError::LibraryFull));
    assert_eq!(library.revision() as u64, capacity);
    assert_eq!(
        bincode::serialized_size(&library).unwrap(),
        8 + capacity * entry_size
    );
    let mut small = TemplateLibrary::default();
    let change = TemplateChange::Create(regiment());
    for _ in 0..4096 {
        small.apply(A, &change).unwrap();
    }
    assert_eq!(small.apply(A, &change), Err(TemplateError::LibraryFull));
    assert_eq!(small.revision(), 4096);
}
