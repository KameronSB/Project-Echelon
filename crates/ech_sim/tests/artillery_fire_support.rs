//! Public-command acceptance on a small board with two overlapping battles.
use ech_core::{Elevation, MicroHexCoord as Hex, MicroHexMap, MicroHexTile, TerrainClass};
use ech_sim::*;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const AUTO: UnitId = UnitId::new(3);
const PREPARE: UnitId = UnitId::new(4);
const PRIORITY: UnitId = UnitId::new(5);
const DEFENCE: UnitId = UnitId::new(13);
const HELD: UnitId = UnitId::new(14);
const TARGETS: [Hex; 2] = [Hex::new(0, 0), Hex::new(0, 1)];

fn board() -> MicroHexMap {
    let mut map = MicroHexMap::new();
    for q in -3..=2 {
        for r in -1..=2 {
            map.insert(MicroHexTile::new(
                Hex::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    map
}

fn issue(game: &mut GameState, side: FactionId, command: GameCommand) -> CommandResult {
    let actor = game.unique_country_for_faction(side).unwrap();
    game.apply_country_command(actor, &command).unwrap()
}

fn policy(game: &mut GameState, side: FactionId, unit_id: UnitId, policy: FireSupportPolicy) {
    assert!(matches!(
        issue(
            game,
            side,
            GameCommand::SetFireSupportPolicy { unit_id, policy }
        ),
        CommandResult::FireSupportPolicySet { .. }
    ));
}

fn battles(attacking: FactionId, loan: bool) -> (GameState, [CombatId; 2]) {
    use BattalionType::*;
    let mut game = GameState::new(board());
    for q in -3..=2 {
        for r in -1..=2 {
            let side = if q < 0 {
                attacking
            } else {
                attacking.opposite()
            };
            game.set_control(Hex::new(q, r), TerritorialControl::Controlled(side))
                .unwrap();
        }
    }
    let mut formations = Vec::new();
    for (base, side, front, gun, hq, kinds) in [
        (
            0,
            attacking,
            -1,
            Hex::new(-2, 1),
            Hex::new(-3, 0),
            &[
                Infantry,
                Infantry,
                LightArtillery,
                MediumArtillery,
                SuperHeavyArtillery,
            ][..],
        ),
        (
            10,
            attacking.opposite(),
            0,
            Hex::new(1, 0),
            Hex::new(2, 0),
            &[Infantry, Infantry, HeavyArtillery, MediumArtillery][..],
        ),
        (
            20,
            attacking,
            -3,
            Hex::new(-3, 0),
            Hex::new(-3, 1),
            &[Infantry, Infantry][..],
        ),
    ] {
        if base == 20 && !loan {
            continue;
        }
        let root = FormationId::new(100 + base);
        let command = UnitId::new(base + 9);
        game.insert_unit(Unit::new_with_role(
            command,
            side,
            "HQ",
            hq,
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
        formations.push(
            FormationRecord::new(
                root,
                FormationKind::Regiment,
                side,
                "Mixed",
                None,
                base as u16,
                None,
                Some(command),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for (index, &kind) in kinds.iter().enumerate() {
            let id = UnitId::new(base + index as u32 + 1);
            let at = if index < 2 {
                Hex::new(front, index as i32)
            } else {
                gun
            };
            game.insert_unit(Unit::new_battalion(
                id,
                side,
                kind.definition().label,
                at,
                kind,
            ))
            .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(id.value()),
                FormationKind::BattalionFormation,
                side,
                "Battalion",
                Some(if id == AUTO && loan {
                    FormationId::new(120)
                } else {
                    root
                }),
                index as u16,
                Some(id),
                None,
                true,
            ));
        }
    }
    game.install_order_of_battle(OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments: if loan {
            vec![OperationalAssignment {
                assignment_id: 1,
                assignee: FormationId::new(AUTO.value()),
                operational_parent: FormationId::new(100),
                effective_tick: SimTick::ZERO,
                expiry_tick: Some(SimTick::new(6)),
                sequence: 1,
            }]
        } else {
            Vec::new()
        },
    })
    .unwrap();
    game.enable_personnel(PersonnelConfig::v1(
        [PersonnelPools::new(0, 0, 0, 0); 2],
        SupplyOffReplacementPolicy::Blocked,
    ))
    .unwrap();
    policy(
        &mut game,
        attacking,
        PREPARE,
        FireSupportPolicy::Preparation,
    );
    policy(&mut game, attacking, PRIORITY, FireSupportPolicy::Priority);
    policy(
        &mut game,
        attacking.opposite(),
        DEFENCE,
        FireSupportPolicy::Defensive,
    );
    policy(
        &mut game,
        attacking.opposite(),
        HELD,
        FireSupportPolicy::HoldFire,
    );
    let ids = TARGETS.map(|target| {
        assert!(game.artillery_in_range(target).contains(&AUTO));
        let attacker = UnitId::new(1 + target.r() as u32);
        let result = issue(
            &mut game,
            attacking,
            GameCommand::PlayerAttack {
                attacker_ids: vec![attacker],
                target,
            },
        );
        assert!(
            matches!(result, CommandResult::AttackOrder(ref a) if a.accepted_active == [attacker]),
            "{result:?}"
        );
        game.active_combat_at(target).unwrap()
    });
    (game, ids)
}

fn save(game: &GameState) -> Vec<u8> {
    let snapshot = FrozenSimulation::capture(game).unwrap();
    let metadata = SaveMetadata {
        name: "Artillery replay".into(),
        scenario: "artillery-test".into(),
        map_fingerprint: snapshot.map_fingerprint().into(),
        content_fingerprint: snapshot.map_fingerprint().into(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &snapshot).unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        ARTILLERY_SAVE_FORMAT_VERSION
    );
    bytes
}

fn restore(bytes: &[u8]) -> GameState {
    let (metadata, snapshot) = decode_save(bytes).unwrap();
    assert_eq!(encode_save(&metadata, &snapshot).unwrap(), bytes);
    snapshot.restore(board()).unwrap()
}

fn conserved(game: &GameState) {
    game.validate_combat_indexes().unwrap();
    game.validate_movement_order_index().unwrap();
    for id in [AUTO, PREPARE, PRIORITY, DEFENCE, HELD] {
        let unit = game.unit(id).unwrap();
        let definition = unit.battalion_type().unwrap().artillery().unwrap();
        let status = game.artillery_status(id).unwrap();
        assert_eq!(
            status.pulses * u64::from(definition.ammunition_per_pulse)
                + u64::from(status.ammunition),
            u64::from(definition.ammunition_capacity)
        );
        assert_eq!(status.operational_guns, definition.authorised_guns);
        assert!(game.engagement_for_unit(id).is_none());
        assert!(!TARGETS.contains(&unit.position()));
    }
}

#[test]
fn overlapping_pulses_exhaust_once_and_respect_policy_and_country() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let (mut game, [first, second]) = battles(side, false);
        let enemy = game.unique_country_for_faction(side.opposite()).unwrap();
        let before = save(&game);
        assert!(
            game.apply_country_command(
                enemy,
                &GameCommand::SetFireSupportPolicy {
                    unit_id: AUTO,
                    policy: FireSupportPolicy::HoldFire
                }
            )
            .is_err()
        );
        assert_eq!(before, save(&game));
        game.advance_ticks(4);
        conserved(&game);
        assert_eq!(
            game.fire_support_report(first),
            Some(&FireSupportReport {
                attack: 28,
                defence: 12,
                tick: 4
            })
        );
        assert_eq!(
            game.fire_support_report(second),
            Some(&FireSupportReport {
                attack: 6,
                defence: 0,
                tick: 4
            })
        );
        assert_eq!(game.artillery_status(AUTO).unwrap().combat, Some(second));
        assert_eq!(game.artillery_status(PRIORITY).unwrap().combat, Some(first));
        assert_eq!(
            game.artillery_status(PREPARE).unwrap().phase,
            ArtilleryPhase::Recovering
        );
        assert_eq!(game.artillery_status(HELD).unwrap().pulses, 0);
        assert!(restore(&save(&game)) == game);
        game.advance_ticks(4);
        conserved(&game);
        let exhausted = game.artillery_status(PRIORITY).unwrap();
        assert_eq!(
            (exhausted.pulses, exhausted.ammunition, exhausted.combat),
            (2, 0, None)
        );
        policy(&mut game, side, AUTO, FireSupportPolicy::HoldFire);
        assert_eq!(game.artillery_status(AUTO).unwrap().combat, None);
        game.advance_ticks(8);
        conserved(&game);
        assert_eq!(game.artillery_status(PREPARE).unwrap().pulses, 1);
        assert_eq!(game.artillery_status(AUTO).unwrap().pulses, 2);
        assert_eq!(game.artillery_status(PRIORITY).unwrap().pulses, 2);
        assert_eq!(game.artillery_status(DEFENCE).unwrap().pulses, 4);
    }
}

#[test]
fn policy_gates_and_ground_losses_use_the_same_combat() {
    let side = FactionId::SideA;
    let (mut supported, ids) = battles(side, false);
    let mut unsupported = supported.clone();
    policy(
        &mut unsupported,
        side,
        PRIORITY,
        FireSupportPolicy::Defensive,
    );
    for id in [AUTO, PREPARE] {
        policy(&mut unsupported, side, id, FireSupportPolicy::HoldFire);
    }
    policy(
        &mut unsupported,
        side.opposite(),
        DEFENCE,
        FireSupportPolicy::Preparation,
    );
    supported.advance_ticks(4);
    unsupported.advance_ticks(4);
    for combat in ids {
        assert!(unsupported.fire_support_report(combat).is_none());
        assert!(supported.fire_support_report(combat).is_some());
    }
    for id in [AUTO, PREPARE, PRIORITY, DEFENCE, HELD] {
        assert_eq!(unsupported.artillery_status(id).unwrap().pulses, 0);
    }
    for id in [1, 11, 12].map(UnitId::new) {
        assert!(
            supported.unit(id).unwrap().organisation()
                < unsupported.unit(id).unwrap().organisation()
        );
    }
    conserved(&supported);
    conserved(&unsupported);
}

#[test]
fn expiring_a_loan_ends_the_live_commitment_across_reload() {
    let (mut game, [_, second]) = battles(FactionId::SideB, true);
    game.advance_ticks(4);
    assert_eq!(game.artillery_status(AUTO).unwrap().combat, Some(second));
    let mut reloaded = restore(&save(&game));
    for tick in 5..=12 {
        assert_eq!(
            game.advance_one_tick_detailed(),
            reloaded.advance_one_tick_detailed()
        );
        assert!(game == reloaded);
        let status = game.artillery_status(AUTO).unwrap();
        // A timed OOB assignment includes its expiry tick.
        if tick <= 6 {
            assert_eq!(status.assignment, Some(FormationId::new(100)));
            assert_eq!(status.combat, Some(second));
        } else {
            assert_eq!(status.assignment, Some(FormationId::new(120)));
            assert_eq!(status.combat, None);
            assert_eq!(status.pulses, 1);
        }
        conserved(&game);
    }
}

fn continue_from_opening(mut game: GameState) -> String {
    let side = game.unit(AUTO).unwrap().faction();
    let mut trace = blake3::Hasher::new();
    for tick in 4..=28 {
        assert_eq!(game.clock().elapsed().value(), tick);
        if tick == 5 {
            issue(
                &mut game,
                side,
                GameCommand::PlayerMove {
                    unit_ids: vec![AUTO],
                    target: Hex::new(-2, 0),
                    append: false,
                },
            );
            let status = game.artillery_status(AUTO).unwrap();
            assert_eq!(status.phase, ArtilleryPhase::Moving);
            assert_eq!(status.combat, None);
            assert!(!game.artillery_in_range(TARGETS[0]).contains(&AUTO));
        }
        if tick == 11 {
            let status = game.artillery_status(AUTO).unwrap();
            assert_eq!(game.unit(AUTO).unwrap().position(), Hex::new(-2, 0));
            assert_eq!(
                (status.phase, status.until),
                (ArtilleryPhase::Deploying, 13)
            );
        }
        if tick == 13 {
            let status = game.artillery_status(AUTO).unwrap();
            assert_eq!((status.phase, status.pulses), (ArtilleryPhase::Ready, 1));
            assert!(game.has_player_order(AUTO));
            assert_eq!(status.unavailable, Some("Manual order"));
        }
        if tick == 17 {
            assert_eq!(game.artillery_status(AUTO).unwrap().pulses, 1);
            policy(&mut game, side, AUTO, FireSupportPolicy::Priority);
            policy(
                &mut game,
                side.opposite(),
                HELD,
                FireSupportPolicy::Defensive,
            );
        }
        conserved(&game);
        let bytes = save(&game);
        trace.update(&bytes);
        if matches!(tick, 5 | 11 | 13 | 17) {
            let restored = restore(&bytes);
            assert!(restored == game, "state mismatch at {tick}");
            assert_eq!(
                restored.artillery_in_range(TARGETS[0]),
                game.artillery_in_range(TARGETS[0])
            );
        }
        game.advance_one_tick();
    }
    assert!(game.artillery_status(HELD).unwrap().pulses > 0);
    assert!(game.has_player_order(AUTO));
    assert!(game.artillery_status(AUTO).unwrap().pulses > 1);
    trace.finalize().to_hex().to_string()
}

#[test]
fn replay_in_a_fresh_process() {
    const CHILD: &str = "ECH_ARTILLERY_REPLAY_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).unwrap();
        let trace = continue_from_opening(restore(&bytes));
        println!("replay={trace}");
        return;
    }
    let (mut game, _) = battles(FactionId::SideB, false);
    game.advance_ticks(4);
    let bytes = save(&game);
    let expected = continue_from_opening(game);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "replay_in_a_fresh_process", "--nocapture"])
        .env(CHILD, "1")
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
    assert!(output.contains(&format!("replay={expected}")), "{output}");
}
