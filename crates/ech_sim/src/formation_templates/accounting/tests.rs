use super::*;
use crate::{
    BattalionType::{CombatEngineer, Infantry, LightArtillery},
    CompanyAllocation::{
        Central, CentralBattalion, CentralPlatoon, Distributed, DistributedPlatoon, PerBattalion,
    },
    CompanyKind::{AntiTank, HeavyMachineGun, HqStaff, Medical, Mortar, Signals, Transport},
    CountryId, EquipmentFamily as Family,
    FormationKind::{Brigade, Division, Regiment},
    OrganicRole, TemplateBattalion, TemplateChange, TemplateLibrary, TemplateSlotId as Id,
};

fn group(
    id: u32,
    parent: Option<u32>,
    kind: FormationKind,
    battalions: &[BattalionType],
    support: &[(CompanyKind, CompanyAllocation)],
) -> TemplateGroup {
    TemplateGroup {
        id: Id(id),
        parent: parent.map(Id),
        kind,
        battalions: battalions
            .iter()
            .enumerate()
            .map(|(i, &kind)| TemplateBattalion {
                id: Id(id * 100 + i as u32),
                kind,
            })
            .collect(),
        companies: support
            .iter()
            .map(|&(kind, allocation)| SupportCompany { kind, allocation })
            .collect(),
    }
}

#[test]
fn scoped_custodians_conserve_each_rank_supply_and_pinned_production_item() {
    use TemplateScope::*;
    let draft = TemplateDraft {
        name: "Combined".into(),
        groups: vec![
            group(
                1,
                None,
                Division,
                &[CombatEngineer, Infantry],
                &[(HqStaff, Central), (Medical, CentralBattalion)],
            ),
            group(
                3,
                Some(2),
                Regiment,
                &[Infantry; 2],
                &[(Mortar, PerBattalion), (AntiTank, DistributedPlatoon)],
            ),
            group(2, Some(1), Brigade, &[], &[(Signals, CentralPlatoon)]),
            group(
                4,
                Some(2),
                Regiment,
                &[Infantry; 3],
                &[
                    (Mortar, Distributed),
                    (HeavyMachineGun, Central),
                    (AntiTank, PerBattalion),
                ],
            ),
        ],
    };
    let whole = draft.summary().unwrap();
    assert_eq!(draft.quote(Design).unwrap(), whole);
    assert_eq!(draft.quote(Group(Id(1))).unwrap(), whole);
    assert_eq!(whole.battalions, 7);
    assert_eq!(whole.companies, 8);
    assert_eq!(whole.organic_anti_tank, 2);
    assert_eq!(whole.families[&Family::Headquarters], 8);
    assert_eq!(whole.families[&Family::Mortar], 6 * 9 + 2 * 3 + 12);
    assert_eq!(whole.families[&Family::LightAntiTank], 3 + 3 * 3);
    assert_eq!(whole.families[&Family::MachineGun], 6 * 36 + 16);
    let hq = draft.quote(Headquarters(Id(1))).unwrap();
    assert_eq!(hq.personnel, PersonnelCounts::new(370, 74, 36));
    assert_eq!(hq.families[&Family::Medical], 18);
    assert_eq!(hq.families[&Family::Headquarters], 5);
    let column = draft.quote(Group(Id(2))).unwrap();
    assert_eq!(column.battalions, 5);
    assert_eq!(column.hq_personnel.total(), 200);
    assert_eq!(
        column.personnel.total(),
        whole.personnel.total()
            - hq.personnel.total()
            - Infantry.definition().personnel.total()
            - CombatEngineer.definition().personnel.total()
    );
    let support = draft.quote(Support(Id(3), 0)).unwrap();
    assert_eq!(support.personnel, PersonnelCounts::new(52, 10, 2));
    assert_eq!(support.supply_percent, 14);
    assert_eq!(support.families, BTreeMap::from([(Family::Mortar, 6)]));
    let direct = draft.quote(Battalion(Id(101))).unwrap();
    assert_eq!(direct.personnel, Infantry.definition().personnel);
    assert_eq!(direct.hq_personnel.total(), 0);
    for scope in [
        Support(Id(3), 2),
        Headquarters(Id(101)),
        Battalion(Id(2)),
        Group(Id(99)),
    ] {
        assert_eq!(draft.quote(scope), Err(TemplateError::InvalidSlot));
    }

    let mut library = TemplateLibrary::default();
    let owner = CountryId::new(100);
    let key = library
        .apply(owner, &TemplateChange::Create(draft.clone()))
        .unwrap();
    let pinned = library.get(key).unwrap().equipment_establishment();
    assert_eq!(pinned.len(), 11);
    let mut people = PersonnelCounts::default();
    let mut supply = 0;
    let mut items = BTreeMap::new();
    for (&id, row) in &pinned {
        let scope = if draft.groups.iter().any(|g| g.id == id) {
            Headquarters(id)
        } else {
            Battalion(id)
        };
        let q = draft.quote(scope).unwrap();
        people.add(q.personnel);
        supply += q.supply_percent;
        assert_eq!(
            q.families,
            row.iter().map(|(&k, &n)| (k, u32::from(n))).collect()
        );
        for (&family, &n) in row {
            *items.entry(family).or_insert(0_u32) += u32::from(n);
        }
    }
    assert_eq!(people, whole.personnel);
    assert_eq!(supply, whole.supply_percent);
    assert_eq!(items, whole.families);
    let mut changed = draft.clone();
    changed.groups[1].companies[0].allocation = Distributed;
    let next = library
        .apply(
            owner,
            &TemplateChange::Edit {
                base: key,
                draft: changed,
            },
        )
        .unwrap();
    assert_eq!(library.get(key).unwrap().equipment_establishment(), pinned);
    assert_ne!(library.get(next).unwrap().equipment_establishment(), pinned);
}

#[test]
fn motorised_towing_is_fully_priced_and_does_not_multiply_firepower() {
    let mut draft = TemplateDraft {
        name: "Towing".into(),
        groups: vec![group(1, None, Regiment, &[LightArtillery; 3], &[])],
    };
    let base = draft.summary().unwrap();
    assert_eq!(base.hq_personnel.total(), 300);
    assert_eq!(base.movement_ticks, [6, 10, 18]);
    for allocation in [Central, Distributed, PerBattalion] {
        draft.groups[0].companies = vec![SupportCompany {
            kind: Transport,
            allocation,
        }];
        let q = draft.summary().unwrap();
        assert_eq!((q.attack, q.defence, q.firepower), (9, 15, 18));
        assert_eq!((q.artillery_guns, q.ammunition), (36, 60));
        assert_eq!(q.families[&Family::Truck], 36);
        let b = draft.quote(TemplateScope::Battalion(Id(100))).unwrap();
        assert_eq!(q.movement_ticks, b.movement_ticks);
        if allocation == PerBattalion {
            assert_eq!(q.movement_ticks, [4, 8, 18]);
            assert_eq!(q.company_personnel, PersonnelCounts::new(81, 15, 3));
            assert_eq!(q.supply_percent, base.supply_percent + 24);
            assert_eq!(b.families[&Family::Truck], 12);
        } else {
            assert_eq!(q.movement_ticks, base.movement_ticks);
        }
    }
    for b in &mut draft.groups[0].battalions {
        b.kind = Infantry;
    }
    assert_eq!(
        draft.summary().unwrap().movement_ticks,
        Infantry.definition().movement_ticks
    );
}

#[test]
fn every_support_option_is_funded_stable_and_conserved_across_recipient_counts() {
    assert_eq!(size_of::<SupportCompany>(), 2);
    let mut seen = std::collections::BTreeSet::new();
    for kind in [Division, Brigade, Regiment] {
        for role in TemplateBattalion::choices().map(OrganicRole::of) {
            for company in SupportCompany::choices(kind, Some(role)) {
                seen.insert(company.kind);
                let def = company.definition();
                let family = company.kind.equipment_family();
                assert!(family.accepts(family.model()));
                assert!(def.equipment > 0 && def.personnel.total() > 0 && def.supply_percent > 0);
                for count in 1..=6 {
                    let mut slots: Vec<_> = (1..=count).collect();
                    let shares = company.distribute(&slots);
                    slots.reverse();
                    slots.extend_from_within(..);
                    assert_eq!(company.distribute(&slots), shares);
                    let pools = if company.allocation == PerBattalion {
                        count
                    } else {
                        1
                    };
                    let mut people = PersonnelCounts::default();
                    for share in &shares {
                        people.add(share.personnel);
                    }
                    let mut total = PersonnelCounts::default();
                    for _ in 0..pools {
                        total.add(def.personnel);
                    }
                    assert_eq!(people, total);
                    assert_eq!(
                        shares.iter().map(|s| s.equipment).sum::<u16>(),
                        pools * def.equipment
                    );
                    assert_eq!(
                        shares.iter().map(|s| s.supply_percent).sum::<u16>(),
                        pools * def.supply_percent
                    );
                }
            }
        }
    }
    for kind in CompanyKind::ALL {
        let legacy_only = matches!(kind, CompanyKind::Reconnaissance | CompanyKind::Engineers);
        assert_eq!(seen.contains(&kind), !legacy_only);
        for allocation in CompanyAllocation::ALL {
            let item = SupportCompany { kind, allocation };
            assert_eq!(
                item.is_legacy(),
                (kind as u8) < 12 && matches!(allocation, Central | Distributed)
            );
        }
    }
}
