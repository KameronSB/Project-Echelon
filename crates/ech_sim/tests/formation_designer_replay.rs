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
        companies: vec![],
    }];
    if !artillery {
        groups.push(TemplateGroup {
            id: TemplateSlotId(2),
            parent: Some(TemplateSlotId(1)),
            kind: FormationKind::Brigade,
            battalions: vec![],
            companies: vec![],
        });
    }
    let mut kinds = BattalionType::ALL
        .into_iter()
        .filter(|kind| *kind != BattalionType::LightAntiTank)
        .cycle();
    for index in 0..5 {
        let battalions = (0..5)
            .map(|offset| TemplateBattalion {
                id: TemplateSlotId(10 + index * 5 + offset),
                kind: if artillery {
                    BattalionType::HeavyArtillery
                } else {
                    kinds.next().unwrap()
                },
            })
            .collect();
        let companies = if artillery {
            vec![]
        } else {
            CompanyKind::ALL
                .into_iter()
                .map(|kind| SupportCompany {
                    kind,
                    allocation: if index % 2 == 0 {
                        CompanyAllocation::Distributed
                    } else {
                        CompanyAllocation::Central
                    },
                })
                .collect()
        };
        groups.push(TemplateGroup {
            id: TemplateSlotId(3 + index),
            parent: Some(TemplateSlotId(if artillery || index > 1 { 1 } else { 2 })),
            kind: FormationKind::Regiment,
            battalions,
            companies,
        });
    }
    TemplateDraft {
        name: if artillery {
            "Heavy guns"
        } else {
            "Mixed division"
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
        assert_eq!(state.templates().get(key).unwrap().summary.companies, 60);
        assert_eq!(state.templates().get(edit).unwrap().summary.companies, 0);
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
fn complete_catalogue_both_owners_and_no_deployment() {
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
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "previous_v19_and_designer_in_fresh_process",
            "--ignored",
            "--nocapture",
        ])
        .env(WORKER, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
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
    println!(
        "49 legacy and 49 designer states matched, final digest {}",
        actual.last().unwrap()
    );
}
