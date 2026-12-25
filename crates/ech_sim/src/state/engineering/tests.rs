use super::*;
use crate::{BattalionType, FrozenSimulation, OobStructuralPolicy, RiverCrossings};
use ech_core::{Elevation, MicroHexTile, TerrainClass};

const FIRST: UnitId = UnitId::new(1);
const SECOND: UnitId = UnitId::new(2);
const TEAM: UnitId = UnitId::new(3);
const OTHER: UnitId = UnitId::new(4);
const ENEMY: UnitId = UnitId::new(5);
const ORIGIN: MicroHexCoord = MicroHexCoord::new(-1, 0);
const END: MicroHexCoord = MicroHexCoord::new(0, 0);
const WATER: MicroHexCoord = MicroHexCoord::new(-1, -1);
const REAR: MicroHexCoord = MicroHexCoord::new(-2, 0);
const FLANK: MicroHexCoord = MicroHexCoord::new(-2, 1);

/// Three eligible marchers, one outside the command. In the defensive
/// variant the engineer is one cell behind two competing positions.
fn fixture(side: FactionId, kind: BattalionType, defence: bool) -> GameState {
    let mut map = MicroHexMap::new();
    let cells = (-4..=1)
        .map(|q| MicroHexCoord::new(q, 0))
        .chain([WATER, FLANK]);
    for cell in cells {
        map.insert(MicroHexTile::new(
            cell,
            TerrainClass::Plains,
            Elevation::new(0),
            cell != WATER,
        ))
        .unwrap();
    }
    let mut game = GameState::new(map);
    let sides = if defence {
        vec![([REAR, FLANK], 3)]
    } else {
        vec![
            ([ORIGIN, END], 3),
            ([ORIGIN, WATER], 3),
            ([REAR, ORIGIN], 0),
        ]
    };
    game.set_river_crossings(RiverCrossings::test_environment(game.map(), &sides))
        .unwrap();
    game.set_control(FLANK, TerritorialControl::Controlled(side))
        .unwrap();
    for q in -4..=1 {
        let owner = if defence && q >= 0 {
            side.opposite()
        } else {
            side
        };
        game.set_control(
            MicroHexCoord::new(q, 0),
            TerritorialControl::Controlled(owner),
        )
        .unwrap();
    }
    let mut formations = Vec::new();
    for (number, faction, hq, roster) in [
        (
            1,
            side,
            -4,
            vec![
                (FIRST, ORIGIN),
                (SECOND, if defence { FLANK } else { ORIGIN }),
                (TEAM, if defence { REAR } else { ORIGIN }),
            ],
        ),
        (
            2,
            side,
            -3,
            vec![
                (
                    OTHER,
                    if defence {
                        MicroHexCoord::new(-3, 0)
                    } else {
                        ORIGIN
                    },
                ),
                (UnitId::new(6), MicroHexCoord::new(-3, 0)),
            ],
        ),
        (
            3,
            side.opposite(),
            1,
            vec![(ENEMY, END), (UnitId::new(7), MicroHexCoord::new(1, 0))],
        ),
    ] {
        if !defence && faction != side {
            continue;
        }
        let root = FormationId::new(100 + number);
        let head = UnitId::new(10 + number);
        game.insert_unit(Unit::new_with_role(
            head,
            faction,
            "HQ",
            MicroHexCoord::new(hq, 0),
            MovementProfile::ProvisionalGround,
            UnitRole::Headquarters,
        ))
        .unwrap();
        formations.push(
            FormationRecord::new(
                root,
                FormationKind::Regiment,
                faction,
                "Field Regiment",
                None,
                number as u16,
                None,
                Some(head),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for (id, cell) in roster {
            let ty = if id == TEAM {
                kind
            } else {
                BattalionType::Infantry
            };
            game.insert_unit(Unit::new_battalion(
                id,
                faction,
                ty.definition().label,
                cell,
                ty,
            ))
            .unwrap();
            formations.push(FormationRecord::new(
                FormationId::new(id.value()),
                FormationKind::BattalionFormation,
                faction,
                "Battalion",
                Some(root),
                id.value() as u16,
                Some(id),
                None,
                true,
            ));
        }
    }
    game.install_order_of_battle(OrderOfBattleDefinition {
        policy: OobStructuralPolicy::provisional(),
        formations,
        operational_assignments: vec![],
    })
    .unwrap();
    game
}

fn march(state: &mut GameState, id: UnitId, target: MicroHexCoord) {
    let receipt = state.apply_command(&GameCommand::PlayerOrder {
        unit_ids: vec![id],
        target,
        append: false,
    });
    assert!(
        matches!(&receipt, CommandResult::GroupAreaMove(group) if group.assigned.len() == 1),
        "{receipt:?}"
    );
}

#[test]
fn transport_eta_and_execution_both_keep_full_crossing_cost() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut game = fixture(side, BattalionType::CombatEngineer, false);
        let price = game.adjacent_travel_cost(FIRST, ORIGIN, END).unwrap();
        assert_eq!(price.engineer, Some(TEAM));
        let result = game.apply_command(&GameCommand::Redeploy {
            unit_ids: vec![FIRST],
            target: END,
            append: false,
        });
        let CommandResult::GroupAreaMove(group) = result else {
            panic!("unexpected receipt {result:?}");
        };
        let [assignment] = group.assigned.as_slice() else {
            panic!("unexpected group {group:?}");
        };
        assert_eq!(assignment.destination, END);
        // Three ticks each to load and reassemble, two on the plain and
        // twelve across the river. Individual assistance would save six.
        let eta = assignment.estimated_arrival.unwrap().value();
        assert_eq!(eta, 20);
        for tick in 0..eta {
            let transit = game.redeployment(FIRST).unwrap();
            assert_eq!(transit.eta.value(), eta - tick);
            game.advance_one_tick();
        }
        assert_eq!(
            game.redeployment(FIRST).unwrap().phase,
            crate::RedeploymentPhase::Arrived
        );
        assert_eq!(game.unit(FIRST).unwrap().position(), END);
        assert_eq!(game.support_status(TEAM).unwrap().duties, 0);
    }
}

#[test]
fn engineering_crossing_is_local_bounded_and_charged_once_across_restore() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut game = fixture(side, BattalionType::CombatEngineer, false);
        let paused = game.clone();
        let price = game.adjacent_travel_cost(FIRST, ORIGIN, END).unwrap();
        assert_eq!(price.engineer, Some(TEAM));
        assert_eq!(price.engineering_saving.value(), 6);
        assert_eq!(price.river_crossing.value(), 6);
        assert_eq!(price.total.value(), 12);
        for id in [SECOND, OTHER, TEAM] {
            let price = game.adjacent_travel_cost(id, ORIGIN, END).unwrap();
            assert_eq!(price.engineer, None);
            assert_eq!(price.total.value(), 18);
        }
        assert!(game.adjacent_travel_cost(FIRST, ORIGIN, WATER).is_none());
        assert!(
            game.adjacent_travel_cost(FIRST, ORIGIN, MicroHexCoord::new(0, -1))
                .is_none()
        );
        assert_eq!(
            game.adjacent_travel_cost(FIRST, ORIGIN, REAR)
                .unwrap()
                .engineer,
            None
        );
        assert_eq!(
            game.adjacent_travel_cost(FIRST, END, ORIGIN)
                .unwrap()
                .engineer,
            None
        );
        assert_eq!(game, paused);
        let field = crate::movement::formation_routing::SharedFormationApproach::search(
            &game,
            game.unit(FIRST).unwrap(),
            BTreeSet::from([ORIGIN]),
            &BTreeSet::from([END]),
            20,
        );
        assert_eq!(
            field.route_from(ORIGIN).unwrap().total_duration().value(),
            18
        );
        march(&mut game, SECOND, END);
        march(&mut game, FIRST, END);
        assert_eq!(
            game.order(FIRST)
                .unwrap()
                .active_route()
                .unwrap()
                .route()
                .total_duration()
                .value(),
            12
        );
        assert_eq!(game.support_status(TEAM).unwrap().duties, 0);
        game.advance_one_tick();
        assert_eq!(
            game.order(FIRST)
                .unwrap()
                .estimated_remaining(&game)
                .value(),
            11
        );
        assert_eq!(
            game.order(SECOND)
                .unwrap()
                .estimated_remaining(&game)
                .value(),
            17
        );
        assert_eq!(game.support_status(TEAM).unwrap().duties, 1);
        let mut restored = FrozenSimulation::capture(&game)
            .unwrap()
            .restore_with_rivers(game.map().clone(), game.river_crossings().clone())
            .unwrap();
        for tick in 2..=18 {
            game.advance_one_tick();
            restored.advance_one_tick();
            assert_eq!(game, restored);
            assert_eq!(
                game.unit(FIRST).unwrap().position(),
                if tick < 12 { ORIGIN } else { END }
            );
            assert_eq!(
                game.unit(SECOND).unwrap().position(),
                if tick < 18 { ORIGIN } else { END }
            );
        }
        assert_eq!(game.support_status(TEAM).unwrap().duties, 1);
    }
}

#[test]
fn engineering_assignment_follows_timed_command_and_excludes_manual_or_unready_teams() {
    let mut game = fixture(FactionId::SideA, BattalionType::CombatEngineer, false);
    assert_eq!(game.engineering_recipient(TEAM), Some(FIRST));
    let preview = game
        .preview_battle_group(&crate::BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: crate::BattleGroupAction::Create {
                host: FormationId::new(102),
                name: "Crossing team".into(),
                loan_units: vec![TEAM],
                duration_ticks: Some(2),
            },
        })
        .unwrap();
    let request = GameCommand::ApplyBattleGroup {
        approved_handoffs: preview.required_handoffs.clone(),
        preview: Box::new(preview),
    };
    let owner = game.unique_country_for_faction(FactionId::SideA).unwrap();
    assert!(matches!(
        game.apply_country_command(owner, &request),
        Ok(CommandResult::BattleGroup(
            crate::BattleGroupCommandResult::Created { .. }
        ))
    ));
    game.advance_one_tick();
    assert_eq!(game.engineering_recipient(TEAM), Some(OTHER));
    assert_eq!(
        game.adjacent_travel_cost(OTHER, ORIGIN, END)
            .unwrap()
            .engineer,
        Some(TEAM)
    );
    assert_eq!(
        game.adjacent_travel_cost(FIRST, ORIGIN, END)
            .unwrap()
            .engineer,
        None
    );
    game.advance_one_tick();
    assert_eq!(game.engineering_recipient(TEAM), Some(FIRST));
    let mut empty = fixture(FactionId::SideA, BattalionType::CombatEngineer, false);
    empty
        .enable_supply(crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: crate::SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: REAR,
            output_per_cycle: 1,
            range_cost: 10,
        }]))
        .unwrap();
    empty.supply.stocks.get_mut(&TEAM).unwrap().stock = 0;
    assert_eq!(empty.engineering_recipient(TEAM), None);
    march(&mut game, FIRST, END);
    march(&mut game, TEAM, REAR);
    assert_eq!(game.engineering_recipient(TEAM), None);
    game.advance_one_tick();
    assert_eq!(
        game.order(FIRST)
            .unwrap()
            .estimated_remaining(&game)
            .value(),
        17
    );
    assert_eq!(game.support_status(TEAM).unwrap().duties, 0);
}

#[test]
fn engineering_prepared_position_uses_one_adjacent_team_in_estimator_and_actual_pulse() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut game = fixture(side, BattalionType::CombatEngineer, true);
        let mut held = game.clone();
        held.player_orders.insert(TEAM);
        assert_eq!(game.prepared_defence(ORIGIN, &[FIRST]), (4, Some(TEAM)));
        assert_eq!(game.prepared_defence(FLANK, &[SECOND]), (0, None));
        assert_eq!(game.prepared_defence(ORIGIN, &[]), (0, None));
        assert_eq!(held.prepared_defence(ORIGIN, &[FIRST]), (0, None));
        assert_eq!(
            game.estimate_enemy_strength(side.opposite(), ORIGIN)
                .defence_power,
            held.estimate_enemy_strength(side.opposite(), ORIGIN)
                .defence_power
                + 4
        );
        for state in [&mut game, &mut held] {
            state.apply_command(&GameCommand::IssueAttackOrder {
                attacker_ids: vec![ENEMY],
                target: ORIGIN,
            });
            assert!(state.active_combat_at(ORIGIN).is_some());
            state.advance_ticks(4);
            state.validate_combat_indexes().unwrap();
            assert!(state.engagement_for_unit(TEAM).is_none());
        }
        assert!(
            game.unit(FIRST).unwrap().organisation().value()
                > held.unit(FIRST).unwrap().organisation().value()
        );
        assert_eq!(game.support_status(TEAM).unwrap().duties, 1);
        assert_eq!(held.support_status(TEAM).unwrap().duties, 0);
        assert_eq!(game.prepared_defence(ORIGIN, &[FIRST]), (0, None));
        assert_eq!(
            game.estimate_enemy_strength(side.opposite(), ORIGIN)
                .defence_power,
            game.aggregate_unit_combat_value(&[FIRST], false)
        );
        let id = game.active_combat_at(ORIGIN).unwrap();
        let report = game.combat_support_report(id).unwrap();
        assert_eq!((report.engineer, report.prepared_defence), (Some(TEAM), 4));
    }
}

#[test]
fn engineering_crossing_and_defensive_pulse_cannot_spend_one_team_twice() {
    let mut game = fixture(FactionId::SideA, BattalionType::CombatEngineer, true);
    march(&mut game, SECOND, REAR);
    game.advance_ticks(25);
    assert_eq!(game.unit(SECOND).unwrap().position(), REAR);
    assert_eq!(game.engineering_recipient(TEAM), Some(SECOND));
    game.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: vec![ENEMY],
        target: ORIGIN,
    });
    let combat = game.active_combat_at(ORIGIN).unwrap();
    game.advance_ticks(3);
    march(&mut game, SECOND, FLANK);
    game.advance_one_tick();
    let report = game.combat_support_report(combat).unwrap();
    assert_eq!((report.engineer, report.prepared_defence), (None, 0));
    assert_eq!(
        game.order(SECOND)
            .unwrap()
            .estimated_remaining(&game)
            .value(),
        11
    );
    assert_eq!(game.support_status(TEAM).unwrap().duties, 1);
    assert!(game.engagement_for_unit(TEAM).is_none());
    game.validate_combat_indexes().unwrap();
}

#[test]
fn engineering_lost_equipment_reduces_help_without_changing_an_edge_already_started() {
    let mut game = fixture(FactionId::SideA, BattalionType::CombatEngineer, false);
    game.apply_artillery_gun_losses(TEAM, 50);
    assert_eq!(game.support_status(TEAM).unwrap().operational_equipment, 6);
    assert_eq!(
        game.adjacent_travel_cost(FIRST, ORIGIN, END)
            .unwrap()
            .engineering_saving
            .value(),
        3
    );
    march(&mut game, FIRST, END);
    game.advance_one_tick();
    game.apply_artillery_gun_losses(TEAM, 50);
    assert_eq!(game.support_status(TEAM).unwrap().operational_equipment, 0);
    let mut restored = FrozenSimulation::capture(&game)
        .unwrap()
        .restore_with_rivers(game.map().clone(), game.river_crossings().clone())
        .unwrap();
    for _ in 0..14 {
        game.advance_one_tick();
        restored.advance_one_tick();
        assert_eq!(game, restored);
    }
    assert_eq!(game.unit(FIRST).unwrap().position(), END);
    assert_eq!(game.support_status(TEAM).unwrap().duties, 1);
    assert_eq!(game.engineering_recipient(TEAM), None);
}

#[test]
fn engineering_and_air_defence_are_inactive_during_strategic_transport() {
    use BattalionType::{CombatEngineer, HeavyAntiAir, LightAntiAir};
    for kind in [CombatEngineer, LightAntiAir, HeavyAntiAir] {
        let mut game = fixture(FactionId::SideB, kind, false);
        let paused = game.clone();
        assert!(game.air_defence_status(FIRST).is_none());
        if kind != CombatEngineer {
            let status = game.air_defence_status(TEAM).unwrap();
            assert_eq!(status.rated, if kind == LightAntiAir { 60 } else { 100 });
            assert_eq!(status.available, status.rated);
            assert_eq!(game.engineering_recipient(TEAM), None);
        } else {
            assert_eq!(game.air_defence_status(TEAM), None);
            let mut strategic = game.clone();
            strategic.apply_command(&GameCommand::Redeploy {
                unit_ids: vec![FIRST],
                target: END,
                append: false,
            });
            assert!(strategic.redeployment(FIRST).is_some());
            assert_eq!(
                strategic
                    .adjacent_travel_cost(FIRST, ORIGIN, END)
                    .unwrap()
                    .river_crossing
                    .value(),
                12
            );
            strategic.advance_ticks(30);
            assert_eq!(strategic.support_status(TEAM).unwrap().duties, 0);
        }
        assert_eq!(paused, game);
        game.apply_command(&GameCommand::Redeploy {
            unit_ids: vec![TEAM],
            target: END,
            append: false,
        });
        assert!(game.redeployment(TEAM).is_some());
        assert_eq!(game.engineering_recipient(TEAM), None);
        if kind != CombatEngineer {
            assert_eq!(game.air_defence_status(TEAM).unwrap().available, 0);
        }
        game.advance_ticks(48);
        assert_eq!(game.support_status(TEAM).unwrap().duties, 0);
        assert_eq!(game.combats().len(), 0);
    }
}
