//! Compare an untouched deployment with live editing, then replay the same
//! continuation in a second process from only immutable map data and bytes.
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

use ech_core::{MicroHexMap, imported_map::ImportedMap};
use ech_sim::*;

fn design(artillery: bool) -> TemplateDraft {
    let mut groups = vec![TemplateGroup {
        id: TemplateSlotId(1),
        parent: None,
        kind: FormationKind::Division,
        battalions: vec![],
        companies: vec![SupportCompany {
            kind: CompanyKind::HqStaff,
            allocation: CompanyAllocation::Central,
        }],
    }];
    for index in 0..5 {
        let brigade = TemplateSlotId(2 + index);
        let first = 100 + index * 5;
        let battalions = |range: std::ops::Range<u32>, kind| {
            range
                .map(|n| TemplateBattalion {
                    id: TemplateSlotId(first + n),
                    kind,
                })
                .collect()
        };
        groups.push(TemplateGroup {
            id: brigade,
            parent: Some(TemplateSlotId(1)),
            kind: FormationKind::Brigade,
            battalions: if artillery {
                battalions(0..5, BattalionType::LightArtillery)
            } else {
                vec![]
            },
            companies: vec![],
        });
        if !artillery {
            for (i, slots) in [0..2, 2..5].into_iter().enumerate() {
                groups.push(TemplateGroup {
                    id: TemplateSlotId(10 + 2 * index + i as u32),
                    parent: Some(brigade),
                    kind: FormationKind::Regiment,
                    battalions: battalions(slots, BattalionType::Infantry),
                    companies: vec![SupportCompany {
                        kind: CompanyKind::Mortar,
                        allocation: if i == 0 {
                            CompanyAllocation::PerBattalion
                        } else {
                            CompanyAllocation::Distributed
                        },
                    }],
                });
            }
        }
    }
    TemplateDraft {
        name: if artillery {
            "Light guns"
        } else {
            "Nested infantry"
        }
        .into(),
        groups,
    }
}

fn publish(
    state: &mut GameState,
    issuing_faction: FactionId,
    change: TemplateChange,
) -> TemplateKey {
    let actor = state.unique_country_for_faction(issuing_faction).unwrap();
    let command = GameCommand::ChangeTemplate {
        issuing_faction,
        change,
    };
    let bytes = bincode::serialize(&command).unwrap();
    let command = bincode::deserialize(&bytes).unwrap();
    let result = state.apply_country_command(actor, &command).unwrap();
    let CommandResult::TemplateChanged(key) = result else {
        panic!("publication failed {result:?}")
    };
    let entry = state.templates().get(key).unwrap();
    assert_eq!(entry.owner, actor);
    assert_eq!(entry.summary, entry.draft.summary().unwrap());
    assert_eq!(entry.summary.battalions, 25);
    key
}

fn exercise_both_sides(state: &mut GameState) {
    let before = state.clone();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let key = publish(state, faction, TemplateChange::Create(design(false)));
        let edit = publish(
            state,
            faction,
            TemplateChange::Edit {
                base: key,
                draft: design(true),
            },
        );
        assert_eq!(edit.id, key.id);
        assert_eq!(edit.version, key.version + 1);
        let mixed = &state.templates().get(key).unwrap().summary;
        assert_eq!(mixed.companies, 11);
        assert_eq!(
            mixed.families[&EquipmentFamily::Mortar],
            25 * 9 + 5 * (6 + 12)
        );
        let guns = &state.templates().get(edit).unwrap().summary;
        assert_eq!(guns.companies, 1);
        assert_eq!(guns.artillery_guns, 300);
        assert_eq!(guns.personnel.total(), 15_764);
    }
    assert_eq!(state.oob(), before.oob());
    assert_eq!(state.personnel_state(), before.personnel_state());
    assert!(state.units().eq(before.units()));
    for unit in before.units() {
        assert_eq!(state.order(unit.id()), before.order(unit.id()));
        assert_eq!(
            state.support_status(unit.id()),
            before.support_status(unit.id())
        );
        assert_eq!(
            state.artillery_status(unit.id()),
            before.artillery_status(unit.id())
        );
    }
    assert!(state.combats().eq(before.combats()));
    assert_eq!(state.clock(), before.clock());
}

fn digest(state: &GameState) -> String {
    FrozenSimulation::capture(state)
        .unwrap()
        .canonical_digest()
        .unwrap()
}

#[test]
fn nested_and_direct_both_owners_and_no_deployment() {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut state = build_provisional_scenario(map).unwrap();
    exercise_both_sides(&mut state);
    let before = digest(&state);
    let mut draft = design(false);
    draft.groups[2].battalions[0].kind = BattalionType::LightAntiTank;
    let side = FactionId::SideA;
    let actor = state.unique_country_for_faction(side).unwrap();
    let other = state.unique_country_for_faction(side.opposite()).unwrap();
    let foreign = state.templates().latest(other).next().unwrap().key;
    for change in [
        TemplateChange::Create(draft),
        TemplateChange::Duplicate {
            source: foreign,
            name: "Foreign".into(),
        },
    ] {
        let command = GameCommand::ChangeTemplate {
            issuing_faction: side,
            change,
        };
        assert!(!matches!(
            state.apply_country_command(actor, &command),
            Ok(CommandResult::TemplateChanged(_))
        ));
        assert_eq!(digest(&state), before);
    }
}

fn environment() -> (MicroHexMap, RiverCrossings) {
    let root = env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        PathBuf::from,
    );
    let data = ImportedMap::load(&root).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    (data.map, rivers)
}

fn restore(bytes: &[u8], version: u32) -> GameState {
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        version
    );
    let (metadata, snapshot) = decode_save(bytes).unwrap();
    let (map, rivers) = environment();
    let state = snapshot
        .restore_with_supply_environment(map, rivers, free_play_supply_config())
        .unwrap();
    assert_eq!(
        encode_save(&metadata, &FrozenSimulation::capture(&state).unwrap()).unwrap(),
        bytes
    );
    state
}

fn trace(mut state: GameState, inspect: bool) -> Vec<String> {
    let specialist = UnitId::new(1081);
    let duties = state.support_status(specialist).unwrap().duties;
    let gun = UnitId::new(1061);
    let attacker = UnitId::new(1001);
    let origin = state.unit(attacker).unwrap().position();
    let battle = state.engagement_for_unit(attacker).unwrap();
    assert_eq!(state.artillery_target(gun), Some(battle));
    let shots = state.artillery_status(gun).unwrap().pulses;
    let mut digests = Vec::new();
    for elapsed in 0..=48 {
        if elapsed > 0 {
            state.advance_one_tick();
        }
        if elapsed == 4 {
            assert!(state.artillery_status(gun).unwrap().pulses > shots);
            for side in [FactionId::SideA, FactionId::SideB] {
                let owner = state.unique_country_for_faction(side).unwrap();
                let latest = state.templates().latest(owner).next().unwrap().key;
                let source = TemplateKey {
                    id: latest.id,
                    version: 1,
                };
                let copy = publish(
                    &mut state,
                    side,
                    TemplateChange::Duplicate {
                        source,
                        name: "Reinforced".into(),
                    },
                );
                assert_ne!(copy.id, source.id);
                assert_eq!(
                    state.templates().get(copy).unwrap().summary,
                    state.templates().get(source).unwrap().summary
                );
            }
        }
        if elapsed == 5 {
            let actor = state.unit_country(attacker).unwrap();
            let result = state.apply_country_command(
                actor,
                &GameCommand::ClearMovementPlan { unit_id: attacker },
            );
            assert!(matches!(
                result,
                Ok(CommandResult::MovementPlanCleared { .. })
            ));
        }
        if elapsed >= 5 {
            assert_eq!(state.unit(attacker).unwrap().position(), origin);
            assert_eq!(state.engagement_for_unit(attacker), None);
            assert!(state.has_player_order(attacker));
            assert_eq!(state.artillery_target(gun), None);
        }
        if inspect {
            for side in [FactionId::SideA, FactionId::SideB] {
                for entry in state
                    .templates()
                    .latest(state.unique_country_for_faction(side).unwrap())
                {
                    assert_eq!(entry.draft.summary().unwrap(), entry.summary);
                }
            }
        }
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        digests.push(digest(&state));
    }
    assert!(state.support_status(specialist).unwrap().duties > duties);
    digests
}

#[test]
#[ignore = "requires Northern Italy V3 and a native V19 support reload save"]
fn previous_v19_and_designer_in_fresh_process() {
    const WORKER: &str = "ECH_TEMPLATE_REPLAY_WORKER";
    if env::var_os(WORKER).is_some() {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).unwrap();
        let state = restore(&bytes, FORMATION_DESIGNER_SAVE_FORMAT_VERSION);
        println!(
            "template-trace={}",
            serde_json::to_string(&trace(state, true)).unwrap()
        );
        return;
    }
    let legacy = std::fs::read(env::var_os("ECH_SUPPORT_V19_SAMPLE").unwrap()).unwrap();
    let (metadata, _) = decode_save(&legacy).unwrap();
    let mut control = restore(&legacy, COMBAT_SUPPORT_SAVE_FORMAT_VERSION);
    assert!(control.templates().is_empty());
    let (map, rivers) = environment();
    let mut live = build_support_northern_italy_free_play(map, rivers).unwrap();
    live.prepare_support_review(SupportReview::Reload).unwrap();
    let mut editing = live.clone();
    for elapsed in 0..=48 {
        if elapsed > 0 {
            live.advance_one_tick();
            control.advance_one_tick();
        }
        assert_eq!(digest(&control), digest(&live), "legacy tick {elapsed}");
    }
    let gun = UnitId::new(1061);
    let actor = editing.unit_country(gun).unwrap();
    let combat_id = editing.engagement_for_unit(UnitId::new(1001)).unwrap();
    let mission = GameCommand::AssignArtillery {
        unit_id: gun,
        combat_id,
    };
    assert!(matches!(
        editing.apply_country_command(actor, &mission),
        Ok(CommandResult::FireSupportRejected(_))
    ));
    let policy = GameCommand::SetFireSupportPolicy {
        unit_id: gun,
        policy: FireSupportPolicy::Priority,
    };
    editing.apply_country_command(actor, &policy).unwrap();
    let target = editing.combat(combat_id).unwrap().target();
    assert!(editing.unit(gun).unwrap().position().distance_to(target) > 1);
    let result = editing.apply_country_command(actor, &mission);
    assert!(
        matches!(result, Ok(CommandResult::FireSupportAssigned { .. })),
        "{result:?}"
    );
    exercise_both_sides(&mut editing);
    let bytes = encode_save(&metadata, &FrozenSimulation::capture(&editing).unwrap()).unwrap();
    let expected = trace(editing, false);
    let actual = compare_worker(
        "previous_v19_and_designer_in_fresh_process",
        WORKER,
        &bytes,
        expected,
    );
    println!(
        "49 legacy and 49 designer states matched, final digest {}",
        actual.last().unwrap()
    );
}

fn compare_worker(name: &str, worker: &str, bytes: &[u8], expected: Vec<String>) -> Vec<String> {
    let mut child = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--ignored", "--nocapture"])
        .env(worker, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let encoded = output
        .lines()
        .find_map(|s| s.strip_prefix("template-trace="))
        .unwrap();
    let actual: Vec<String> = serde_json::from_str(encoded).unwrap();
    assert_eq!(actual, expected);
    actual
}

fn industry_trace(mut game: GameState, inspect: bool) -> Vec<String> {
    let mut trace = Vec::new();
    let owner = game.unique_country_for_faction(FactionId::SideA).unwrap();
    let key = TemplateKey {
        id: TemplateId(1),
        version: 1,
    };
    assert_eq!(
        game.templates().get(key).unwrap().rules,
        TemplateRules::LegacyV1
    );
    assert_eq!(
        game.templates().get(key).unwrap().summary.personnel.total(),
        950
    );
    for tick in 0..=48 {
        if tick > 0 {
            game.advance_one_tick();
        }
        if tick == 2 {
            let next = publish(
                &mut game,
                FactionId::SideA,
                TemplateChange::Edit {
                    base: TemplateKey {
                        id: key.id,
                        version: 2,
                    },
                    draft: design(true),
                },
            );
            assert_eq!(next.version, 3);
        }
        if tick == 4 {
            let created = publish(
                &mut game,
                FactionId::SideB,
                TemplateChange::Create(design(false)),
            );
            assert_eq!(created.id, TemplateId(3));
        }
        if inspect {
            for side in [FactionId::SideA, FactionId::SideB] {
                let country = game.unique_country_for_faction(side).unwrap();
                for record in game.templates().latest(country) {
                    let mut totals = std::collections::BTreeMap::new();
                    for row in record.equipment_establishment().values() {
                        for (&family, &quantity) in row {
                            *totals.entry(family).or_insert(0u32) += u32::from(quantity);
                        }
                    }
                    if record.rules == TemplateRules::V2 {
                        assert_eq!(totals, record.summary.families);
                    }
                }
            }
        }
        game.validate_equipment().unwrap();
        trace.push(digest(&game));
    }
    assert!(
        game.equipment_totals(owner, EquipmentFamily::Mortar)
            .produced
            > 0
    );
    trace
}

// The V1.1 ux-reload lesson saves two single-Battalion Regiments on an
// equipment-enabled V19 map. Fingerprint the whole unedited continuation.
#[test]
#[ignore = "requires Northern Italy V3 and ECH_DESIGNER_V21_SAMPLE from V1.1 ux-reload"]
fn previous_v21_library_in_fresh_process() {
    const WORKER: &str = "ECH_CONVERTED_TEMPLATE_WORKER";
    if env::var_os(WORKER).is_some() {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).unwrap();
        let game = restore(&bytes, EQUIPMENT_SAVE_FORMAT_VERSION);
        println!(
            "template-trace={}",
            serde_json::to_string(&industry_trace(game, true)).unwrap()
        );
        return;
    }
    let legacy = std::fs::read(env::var_os("ECH_DESIGNER_V21_SAMPLE").unwrap()).unwrap();
    let mut control = restore(&legacy, EQUIPMENT_SAVE_FORMAT_VERSION);
    let mut editing = control.clone();
    assert_eq!(control.templates().revision(), 2);
    let mut hasher = blake3::Hasher::new();
    for tick in 0..=48 {
        if tick > 0 {
            control.advance_one_tick();
        }
        control.validate_equipment().unwrap();
        hasher.update(digest(&control).as_bytes());
    }
    // Original executable source at 50d41ca, native V1.1 acceptance save.
    let reference = blake3::hash(&legacy).to_hex();
    if reference.as_str() == "67faf8984489e4ab658720d2f9490ffb54e4e9a9ec69e9a248178b5dbe4fa8e2" {
        assert_eq!(
            hasher.finalize().to_hex().as_str(),
            "5498624cdea6f15be3745d1313308c128f2ca14729ea07cead218f32756f39be"
        );
    }
    println!("V21 fixture={reference} trace={}", hasher.finalize());

    let side = FactionId::SideA;
    let owner = editing.unique_country_for_faction(side).unwrap();
    let base = editing.templates().latest(owner).next().unwrap().key;
    let original = editing.templates().get(base).unwrap().clone();
    let next = publish(
        &mut editing,
        side,
        TemplateChange::Convert {
            base,
            draft: design(false),
        },
    );
    assert_eq!(
        next,
        TemplateKey {
            id: base.id,
            version: 2
        }
    );
    assert_eq!(editing.templates().get(base), Some(&original));
    let result = editing.apply_country_command(
        owner,
        &GameCommand::SetSupplyFactories {
            issuing_faction: side,
            assigned: 3,
        },
    );
    assert!(matches!(
        result,
        Ok(CommandResult::SupplyFactories(AllocationResult::Applied(3)))
    ));
    let result = editing.apply_country_command(
        owner,
        &GameCommand::EquipmentProduction {
            issuing_faction: side,
            order: ProductionOrder::Create {
                model: EquipmentFamily::Mortar.model(),
                factories: 1,
                priority: 5,
            },
        },
    );
    assert!(matches!(
        result,
        Ok(CommandResult::EquipmentProduction(
            ProductionResult::Applied(_)
        ))
    ));
    let (metadata, _) = decode_save(&legacy).unwrap();
    let bytes = encode_save(&metadata, &FrozenSimulation::capture(&editing).unwrap()).unwrap();
    let expected = industry_trace(editing, false);
    let actual = compare_worker(
        "previous_v21_library_in_fresh_process",
        WORKER,
        &bytes,
        expected,
    );
    println!(
        "Converted V21 matched {} states, final {}",
        actual.len(),
        actual.last().unwrap()
    );
}
