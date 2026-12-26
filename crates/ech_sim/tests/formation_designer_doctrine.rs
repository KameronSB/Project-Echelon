//! Exercise the public save and country-command boundaries without the editor.
use ech_sim::{
    BattalionType::{self, Infantry, LightArmour},
    CompanyAllocation::{Central, Distributed},
    CompanyKind::{self, HqStaff},
    FormationKind::{self, Brigade, Division, Regiment},
    *,
};

fn node(id: u32, parent: Option<u32>, kind: FormationKind, count: u32) -> TemplateGroup {
    TemplateGroup {
        id: TemplateSlotId(id),
        parent: parent.map(TemplateSlotId),
        kind,
        battalions: (0..count)
            .map(|i| TemplateBattalion {
                id: TemplateSlotId(id * 100 + i),
                kind: Infantry,
            })
            .collect(),
        companies: vec![],
    }
}

fn plan(groups: Vec<TemplateGroup>) -> TemplateDraft {
    TemplateDraft {
        name: "Reviewed roster".into(),
        groups,
    }
}

fn issue(game: &mut GameState, side: FactionId, change: TemplateChange) -> CommandResult {
    let actor = game.unique_country_for_faction(side).unwrap();
    let command = GameCommand::ChangeTemplate {
        issuing_faction: side,
        change,
    };
    let message = bincode::serialize(&command).unwrap();
    game.apply_country_command(actor, &bincode::deserialize(&message).unwrap())
        .unwrap()
}

fn repack(payload: &[u8]) -> Vec<u8> {
    let mut save = b"ECHSAVE1".to_vec();
    save.extend(20u32.to_le_bytes());
    save.extend((payload.len() as u64).to_le_bytes());
    save.extend(blake3::hash(payload).as_bytes());
    save.extend(payload);
    save
}

#[test]
fn both_countries_admit_only_catalogue_pairs_from_the_same_organic_role() {
    use BattalionType::*;
    let roles: &[&[BattalionType]] = &[
        &[Infantry],
        &[MotorisedInfantry],
        &[LightArmour],
        &[
            LightArtillery,
            MediumArtillery,
            HeavyArtillery,
            SuperHeavyArtillery,
        ],
        &[HeavyAntiTank],
        &[LightAntiAir, HeavyAntiAir],
        &[CavalryRecon, MotorisedRecon, ArmouredCarRecon],
        &[CombatEngineer],
    ];
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut game = build_provisional_scenario(map).unwrap();
    for side in [FactionId::SideA, FactionId::SideB] {
        for first in BattalionType::ALL {
            for second in BattalionType::ALL {
                let mut group = node(1, None, Regiment, 2);
                group.battalions[0].kind = first;
                group.battalions[1].kind = second;
                let accepted = roles
                    .iter()
                    .any(|row| row.contains(&first) && row.contains(&second));
                let revision = game.templates().revision();
                let result = issue(&mut game, side, TemplateChange::Create(plan(vec![group])));
                assert_eq!(
                    matches!(result, CommandResult::TemplateChanged(_)),
                    accepted,
                    "{side:?} {first:?} {second:?}"
                );
                assert_eq!(
                    game.templates().revision(),
                    revision + usize::from(accepted)
                );
            }
        }
    }
}

#[test]
fn legacy_wire_requires_explicit_conversion_and_keeps_previous_prices() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let initial = build_provisional_scenario(map.clone()).unwrap();
    let frozen = FrozenSimulation::capture(&initial).unwrap();
    let metadata = SaveMetadata {
        name: "Historical regiment".into(),
        scenario: "synthetic".into(),
        map_fingerprint: frozen.map_fingerprint().into(),
        content_fingerprint: "0".repeat(64),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let inner = encode_save(&metadata, &frozen).unwrap();
    let version = u32::from_le_bytes(inner[8..12].try_into().unwrap());
    // The old template payload is deliberately built from V1 primitives.
    // Regiment = 6, Infantry = 0, no companies, empty fire-target map.
    let battalions: Vec<_> = (2u32..=6).map(|id| (id, 0u32)).collect();
    let regiment = (1u32, None::<u32>, 6u32, battalions, 0u64);
    let entries = vec![(1u32, 1u32, 1u32, "Old", vec![regiment])];
    let payload = bincode::serialize(&(1u32, version, &inner[52..], entries, 0u64)).unwrap();
    let legacy = repack(&payload);
    let (_, snapshot) = decode_save(&legacy).unwrap();
    let mut game = snapshot.restore(map.clone()).unwrap();
    let save = |game: &GameState| {
        encode_save(&metadata, &FrozenSimulation::capture(game).unwrap()).unwrap()
    };
    assert_eq!(save(&game), legacy);

    let side = FactionId::SideA;
    let base = TemplateKey {
        id: TemplateId(1),
        version: 1,
    };
    let original = game.templates().get(base).unwrap().clone();
    assert_eq!(original.rules, TemplateRules::LegacyV1);
    assert_eq!(original.summary.personnel.total(), 4550);
    assert!(original.draft.summary().is_err());
    let draft = original.conversion_draft().unwrap();
    let convert = TemplateChange::Convert {
        base,
        draft: draft.clone(),
    };
    for (actor, change) in [
        (side, TemplateChange::Create(original.draft.clone())),
        (side, TemplateChange::Edit { base, draft }),
        (
            side,
            TemplateChange::Duplicate {
                source: base,
                name: "Duplicate".into(),
            },
        ),
        (
            side,
            TemplateChange::Convert {
                base,
                draft: original.draft.clone(),
            },
        ),
        (side.opposite(), convert.clone()),
    ] {
        assert!(matches!(
            issue(&mut game, actor, change),
            CommandResult::TemplateRejected(_)
        ));
        assert_eq!(save(&game), legacy);
    }
    let key = TemplateKey { version: 2, ..base };
    assert_eq!(
        issue(&mut game, side, convert.clone()),
        CommandResult::TemplateChanged(key)
    );
    let mixed = save(&game);
    assert_eq!(&mixed[52..56], &2u32.to_le_bytes());
    let (_, snapshot) = decode_save(&mixed).unwrap();
    let mut restored = snapshot.restore(map).unwrap();
    assert_eq!(save(&restored), mixed);
    assert_eq!(restored.templates().get(base), Some(&original));
    let current = restored.templates().get(key).unwrap();
    assert_eq!(current.rules, TemplateRules::V2);
    assert_eq!(current.summary.battalions, 5);
    assert_eq!(current.draft.groups[0].kind, Brigade);
    assert_eq!(restored.oob(), initial.oob());
    assert!(restored.units().eq(initial.units()));
    assert!(matches!(
        issue(&mut restored, side, convert),
        CommandResult::TemplateRejected(_)
    ));
    assert_eq!(save(&restored), mixed);
    // Recompute the integrity field so these exercise the rules check.
    for (bytes, wrong) in [(legacy, 2u32), (mixed, 1u32)] {
        let mut payload = bytes[52..].to_vec();
        payload[..4].copy_from_slice(&wrong.to_le_bytes());
        assert!(decode_save(&repack(&payload)).is_err());
    }
}

#[test]
fn forged_commands_are_atomic_for_both_countries() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut game = build_provisional_scenario(map).unwrap();
    let expanded = SupportCompany {
        kind: HqStaff,
        allocation: Central,
    };
    let mut unpaid = node(1, None, Regiment, 4);
    unpaid.companies.push(SupportCompany {
        allocation: Distributed,
        ..expanded
    });
    let mut fourth = node(2, Some(1), Regiment, 4);
    fourth.companies.push(expanded);
    let mut overstaffed = node(1, None, Division, 2);
    overstaffed.battalions[1].kind = BattalionType::CombatEngineer;
    overstaffed.companies = [
        HqStaff,
        CompanyKind::Medical,
        CompanyKind::Signals,
        CompanyKind::Transport,
        CompanyKind::Supply,
    ]
    .map(|kind| SupportCompany {
        kind,
        allocation: Central,
    })
    .to_vec();
    let mut tanks = node(3, Some(1), Regiment, 2);
    for slot in &mut tanks.battalions {
        slot.kind = LightArmour;
    }
    let mut mixed = node(1, None, Regiment, 3);
    mixed.battalions[2].kind = LightArmour;
    let mut repeated = node(1, None, Division, 0);
    repeated.companies.push(expanded);
    let mut columns = vec![repeated];
    columns.extend((2..=7).map(|i| node(i, Some(1), Regiment, 3)));
    let invalid = [
        vec![unpaid],
        vec![overstaffed],
        vec![mixed],
        columns,
        vec![node(1, None, Division, 3), node(2, Some(1), Regiment, 2)],
        vec![node(1, None, Division, 0), node(2, Some(1), Regiment, 1)],
        vec![node(1, None, Brigade, 7)],
        vec![
            node(1, None, Brigade, 0),
            fourth,
            node(3, Some(1), Regiment, 2),
        ],
        vec![
            node(1, None, Brigade, 0),
            tanks,
            node(2, Some(1), Regiment, 3),
        ],
        vec![
            node(1, None, Brigade, 1),
            node(2, Some(1), Regiment, 2),
            node(3, Some(1), Regiment, 3),
        ],
    ];
    for side in [FactionId::SideA, FactionId::SideB] {
        let valid = plan(vec![node(1, None, Regiment, 3)]);
        let CommandResult::TemplateChanged(base) =
            issue(&mut game, side, TemplateChange::Create(valid.clone()))
        else {
            panic!("valid command rejected")
        };
        let before = game.clone();
        for groups in &invalid {
            let draft = plan(groups.clone());
            for change in [
                TemplateChange::Create(draft.clone()),
                TemplateChange::Edit { base, draft },
            ] {
                assert!(
                    matches!(
                        issue(&mut game, side, change),
                        CommandResult::TemplateRejected(_)
                    ),
                    "{groups:?}"
                );
                assert_eq!(game, before);
            }
        }
        let edit = TemplateChange::Edit { base, draft: valid };
        assert!(matches!(
            issue(&mut game, side, edit.clone()),
            CommandResult::TemplateChanged(_)
        ));
        let before = game.clone();
        assert_eq!(
            issue(&mut game, side, edit),
            CommandResult::TemplateRejected(TemplateError::StaleVersion)
        );
        assert_eq!(game, before);
    }
}
