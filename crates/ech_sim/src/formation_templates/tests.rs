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
fn historical_five_by_five_artillery_preserves_exact_costs_and_advice() {
    let mut groups = vec![group(1, None, Division, &[])];
    groups.extend((2..=6).map(|id| group(id, Some(1), Regiment, &[HeavyArtillery; 5])));
    let draft = TemplateDraft {
        name: "Artillery concentration".into(),
        groups,
    };
    let quote = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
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
    assert!(draft.preview().is_err());
    let mut library = TemplateLibrary::default();
    let mut keys = vec![];
    for owner in [A, B] {
        let key = library.import_legacy_opening(owner, &draft).unwrap();
        assert_eq!(library.get(key).unwrap().summary, quote);
        keys.push((owner, key));
    }
    for (owner, base) in keys {
        let proposal = library.get(base).unwrap().conversion_draft().unwrap();
        assert_eq!(proposal.groups[0].companies, [staff()]);
        assert!(
            proposal
                .groups
                .iter()
                .skip(1)
                .all(|g| g.kind == Brigade && g.battalions.len() == 5)
        );
        let successor = library
            .apply(
                owner,
                &TemplateChange::Convert {
                    base,
                    draft: proposal,
                },
            )
            .unwrap();
        let current = library.get(successor).unwrap();
        assert_eq!(current.rules, TemplateRules::V2);
        assert_eq!(current.summary.battalions, 25);
        assert_eq!(current.summary.artillery_guns, 300);
        assert_eq!(current.summary.hq_personnel.total(), 700);
        assert_eq!(current.summary.company_personnel.total(), 64);
        assert_eq!(library.get(base).unwrap().summary, quote);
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
    let quote = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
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
    assert_eq!(
        draft.evaluate(true, TemplateRules::LegacyV1).unwrap(),
        quote
    );
}

#[test]
fn distributing_every_company_preserves_one_whole_bill_and_obeys_the_side_cap() {
    let mut draft = regiment();
    let standard = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
    let mut people = PersonnelCounts::default();
    let mut supply = 0;
    for kind in CompanyKind::LEGACY {
        draft.groups[0].companies.push(SupportCompany {
            kind,
            allocation: Central,
        });
        people.add(kind.definition().personnel);
        supply += u32::from(kind.definition().supply_percent);
    }
    let central = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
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
    let distributed = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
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
    let repeated = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
    assert_eq!(repeated.organic_anti_tank, 2);
    assert_eq!(
        repeated.equipment[&TemplateEquipment::Company(CompanyKind::AntiTank)],
        24
    );
    for battalion in &mut draft.groups[0].battalions {
        battalion.kind = HeavyArtillery;
    }
    let unsuitable = draft.evaluate(true, TemplateRules::LegacyV1).unwrap();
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
    changed.groups[0].battalions.truncate(1);
    changed.groups[0].battalions[0].kind = HeavyArtillery;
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
    // Keep exercising the V1 byte cap, which V2 cannot reach in 4096 small revisions.
    let entry_size = {
        library.import_legacy_opening(A, &large).unwrap();
        bincode::serialized_size(&library).unwrap() - 8
    };
    let capacity = (8 * 1024 * 1024 - 8) / entry_size;
    assert!(capacity < 4096);
    for _ in 1..capacity {
        library.import_legacy_opening(A, &large).unwrap();
    }
    assert_eq!(
        library.import_legacy_opening(A, &large),
        Err(TemplateError::LibraryFull)
    );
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

fn staff() -> SupportCompany {
    SupportCompany {
        kind: CompanyKind::HqStaff,
        allocation: Central,
    }
}

#[test]
fn v2_counts_direct_slots_specialists_and_staff_once() {
    use BattalionType::{CombatEngineer, MotorisedRecon};
    let mut draft = TemplateDraft {
        name: "Division".into(),
        groups: vec![group(
            1,
            None,
            Division,
            &[Infantry, CombatEngineer, MotorisedRecon],
        )],
    };
    let q = draft.summary().unwrap();
    assert_eq!(q.battalions, 3);
    assert_eq!(q.hq_personnel, PersonnelCounts::new(160, 32, 8));
    draft
        .groups
        .extend((2..=4).map(|id| group(id, Some(1), Regiment, &[Infantry; 2])));
    assert_eq!(
        draft.preview(),
        Err(TemplateError::CombatCapacity(TemplateSlotId(1)))
    );
    draft.groups[0].companies.push(staff());
    draft
        .groups
        .push(group(5, Some(1), Brigade, &[Infantry; 5]));
    draft.groups[0]
        .companies
        .extend(
            [CompanyKind::Supply, CompanyKind::Medical].map(|kind| SupportCompany {
                kind,
                allocation: Central,
            }),
        );
    assert_eq!(
        draft.capacity(TemplateSlotId(1)),
        Some(TemplateCapacity {
            combat: 5,
            combat_limit: 5,
            support: 5,
            support_limit: 5
        })
    );
    assert!(draft.summary().is_ok());
    draft.groups[0].companies.push(SupportCompany {
        kind: CompanyKind::Signals,
        allocation: Central,
    });
    assert_eq!(
        draft.preview(),
        Err(TemplateError::SupportCapacity(TemplateSlotId(1)))
    );
    draft.groups[0].companies.pop();
    draft
        .groups
        .push(group(6, Some(1), Regiment, &[Infantry; 2]));
    assert!(draft.preview().is_err());
    draft.groups.pop();
    draft.groups[0].companies[1] = staff();
    assert_eq!(
        draft.preview(),
        Err(TemplateError::DuplicateSupport(TemplateSlotId(1)))
    );
}

#[test]
fn v2_enforces_direct_or_two_homogeneous_regiments_even_when_children_precede_parent() {
    let mut draft = TemplateDraft {
        name: "Infantry Brigade".into(),
        groups: vec![
            group(1, None, Division, &[]),
            group(3, Some(2), Regiment, &[Infantry; 3]),
            group(2, Some(1), Brigade, &[]),
        ],
    };
    assert!(draft.preview().is_ok());
    assert!(draft.summary().is_err());
    draft.groups.push(group(4, Some(2), Regiment, &[]));
    assert_eq!(draft.role(TemplateSlotId(4)), Some(OrganicRole::Infantry));
    for count in 0..=4 {
        draft.groups[3] = group(4, Some(2), Regiment, &vec![Infantry; count]);
        assert_eq!(draft.preview().is_ok(), count <= 3);
        assert_eq!(draft.summary().is_ok(), (2..=3).contains(&count));
    }
    draft.groups[3] = group(4, Some(2), Regiment, &[Infantry; 3]);
    assert!(
        draft
            .summary()
            .unwrap()
            .warnings
            .contains(&TemplateWarning::CommandSpan(TemplateSlotId(2)))
    );
    draft.groups[3].companies.push(staff());
    assert!(draft.preview().is_err());
    draft.groups[3] = group(4, Some(2), Regiment, &[BattalionType::MotorisedInfantry; 2]);
    assert!(draft.preview().is_err());
    draft.groups[3] = group(4, Some(2), Regiment, &[Infantry; 2]);
    draft.groups[2].companies.push(SupportCompany {
        kind: CompanyKind::Mortar,
        allocation: Distributed,
    });
    assert!(draft.preview().is_err());
    draft.groups[2].companies[0].allocation = Central;
    assert!(draft.summary().is_ok());
    draft.groups[2].battalions.push(TemplateBattalion {
        id: TemplateSlotId(40),
        kind: Infantry,
    });
    assert!(draft.preview().is_err());
    draft.groups[2].battalions.clear();
    draft.groups.push(group(5, Some(2), Regiment, &[]));
    assert!(draft.preview().is_err());
}

#[test]
fn v2_exhaustive_role_pairs_and_funded_limits() {
    let mut draft = regiment();
    for first in TemplateBattalion::choices() {
        for second in TemplateBattalion::choices() {
            draft.groups[0] = group(1, None, Regiment, &[first, second]);
            assert_eq!(
                draft.summary().is_ok(),
                OrganicRole::of(first) == OrganicRole::of(second)
            );
        }
    }
    for count in 1..=7 {
        draft.groups[0] = group(1, None, Regiment, &vec![Infantry; count]);
        assert_eq!(draft.summary().is_ok(), count <= 3);
        draft.groups[0].companies.push(staff());
        assert_eq!(draft.summary().is_ok(), count <= 4);
        draft.groups[0].companies[0].allocation = Distributed;
        assert!(draft.preview().is_err());
        draft.groups[0] = group(1, None, Brigade, &vec![Infantry; count]);
        assert_eq!(draft.summary().is_ok(), count <= 6);
    }
}

#[test]
fn v1_cannot_admit_current_tags_or_bypass_review_and_wire_downgrades_fail() {
    let base = TemplateKey {
        id: TemplateId(1),
        version: 1,
    };
    let mut mixed = regiment();
    mixed.groups[0].battalions[1].kind = BattalionType::LightArmour;
    let legacy_bytes = bincode::serialize(&vec![(base, A, &mixed)]).unwrap();
    let mut library: TemplateLibrary = bincode::deserialize(&legacy_bytes).unwrap();
    assert_eq!(bincode::serialize(&library).unwrap(), legacy_bytes);
    assert_eq!(library.design_rules_version(), 1);
    let legacy = library.get(base).unwrap();
    let proposal = legacy.conversion_draft().unwrap();
    assert_eq!(proposal.summary().unwrap().battalions, 3);
    assert_eq!(proposal.groups[0].kind, Division);
    let convert = TemplateChange::Convert {
        base,
        draft: proposal.clone(),
    };
    for change in [
        TemplateChange::Create(mixed.clone()),
        TemplateChange::Edit {
            base,
            draft: proposal,
        },
        TemplateChange::Convert {
            base,
            draft: mixed.clone(),
        },
        TemplateChange::Duplicate {
            source: base,
            name: "Copy".into(),
        },
    ] {
        assert!(library.apply(A, &change).is_err());
    }
    assert_eq!(library.apply(B, &convert), Err(TemplateError::WrongOwner));
    assert_eq!(bincode::serialize(&library).unwrap(), legacy_bytes);
    let newer = library.apply(A, &convert).unwrap();
    assert_eq!(newer.version, 2);
    assert_eq!(library.apply(A, &convert), Err(TemplateError::StaleVersion));
    assert_eq!(library.design_rules_version(), 2);
    assert_eq!(library.get(base).unwrap().draft, mixed);
    let bytes = bincode::serialize(&library).unwrap();
    assert_eq!(
        bincode::deserialize::<TemplateLibrary>(&bytes).unwrap(),
        library
    );
    let mut entries: Vec<(TemplateKey, CountryId, TemplateDraft)> =
        bincode::deserialize(&bytes).unwrap();
    entries.push((TemplateKey { version: 3, ..base }, A, regiment()));
    assert!(
        bincode::deserialize::<TemplateLibrary>(&bincode::serialize(&entries).unwrap()).is_err()
    );
    for support in [
        SupportCompany {
            kind: CompanyKind::MilitaryPolice,
            allocation: Central,
        },
        SupportCompany {
            kind: CompanyKind::Mortar,
            allocation: crate::CompanyAllocation::PerBattalion,
        },
    ] {
        let mut forged = regiment();
        forged.groups[0].companies.push(support);
        let bytes = bincode::serialize(&vec![(base, A, forged)]).unwrap();
        assert!(bincode::deserialize::<TemplateLibrary>(&bytes).is_err());
    }
}
