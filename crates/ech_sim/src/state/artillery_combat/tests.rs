use super::*;
use crate::{
    Organisation, PersonnelConfig, PersonnelCounts, PersonnelPools, Strength, SupplyConfig,
    SupplyOffReplacementPolicy, SupplySource, SupplySourceId,
};
use ech_core::{Elevation, MicroHexTile, TerrainClass};

const ID: UnitId = UnitId::new(1);
const ORIGIN: MicroHexCoord = MicroHexCoord::new(-2, 0);
const LINK: MicroHexCoord = MicroHexCoord::new(-1, 0);
const POSITION: MicroHexCoord = MicroHexCoord::new(0, 0);

fn fixture(kind: BattalionType, side: FactionId) -> GameState {
    let mut map = MicroHexMap::new();
    for at in [ORIGIN, LINK, POSITION] {
        map.insert(MicroHexTile::new(
            at,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let mut game = GameState::new(map);
    for at in [ORIGIN, LINK, POSITION] {
        game.set_control(at, TerritorialControl::Controlled(side))
            .unwrap();
    }
    game.insert_unit(Unit::new_battalion(
        ID,
        side,
        kind.definition().label,
        POSITION,
        kind,
    ))
    .unwrap();
    game
}

fn enable_supply(game: &mut GameState, side: FactionId) {
    game.enable_supply(SupplyConfig::v1(vec![SupplySource {
        id: SupplySourceId::new(1),
        faction: side,
        location: ORIGIN,
        output_per_cycle: 20,
        range_cost: 6,
    }]))
    .unwrap();
}

#[test]
fn every_class_charges_once_and_never_reloads_without_supply() {
    for side in [FactionId::SideA, FactionId::SideB] {
        for kind in BattalionType::ALL {
            let mut game = fixture(kind, side);
            let Some(class) = kind.artillery() else {
                assert_eq!(game.artillery_attack_value(ID), 0);
                assert!(!game.spend_artillery_ammunition(ID));
                continue;
            };
            let initial = class.ammunition_capacity - 1;
            let record = game.artillery.records.get_mut(&ID).unwrap();
            record.initial_ammunition = initial;
            record.ammunition = initial;
            for _ in 0..initial / class.ammunition_per_pulse {
                let before = game.artillery.clone();
                assert_eq!(game.artillery_attack_value(ID), u32::from(class.firepower));
                assert_eq!(before, game.artillery);
                assert!(game.spend_artillery_ammunition(ID));
            }
            let exhausted = game.artillery.clone();
            assert_eq!(game.artillery_attack_value(ID), 0);
            assert!(!game.spend_artillery_ammunition(ID));
            game.advance_ticks(8);
            assert_eq!(exhausted, game.artillery);
            let record = game.artillery.records[&ID];
            assert_eq!(record.ammunition, initial % class.ammunition_per_pulse);
            assert_eq!(
                record.ammunition_spent + u64::from(record.ammunition),
                u64::from(initial)
            );
        }
    }
}

#[test]
fn isolated_stock_cannot_create_ammunition_and_reconnection_debits_real_deliveries() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let kind = BattalionType::SuperHeavyArtillery;
        let class = kind.artillery().unwrap();
        let mut game = fixture(kind, side);
        enable_supply(&mut game, side);
        let initial_stock = game.unit_supply_status(ID).unwrap().stock;
        let record = game.artillery.records.get_mut(&ID).unwrap();
        record.initial_ammunition = class.ammunition_per_pulse;
        record.ammunition = record.initial_ammunition;
        assert!(game.spend_artillery_ammunition(ID));
        game.set_control(LINK, TerritorialControl::Controlled(side.opposite()))
            .unwrap();
        game.advance_ticks(8);
        assert_eq!(game.artillery.records[&ID].ammunition, 0);
        assert_eq!(game.supply_work_diagnostics().delivered, 0);
        game.set_control(LINK, TerritorialControl::Controlled(side))
            .unwrap();
        for cycle in 1..=class.ammunition_capacity + 1 {
            game.advance_ticks(4);
            let unit = game.unit_supply_status(ID).unwrap();
            let work = game.supply_work_diagnostics();
            let record = game.artillery.records[&ID];
            assert_eq!(record.ammunition, cycle.min(class.ammunition_capacity));
            assert_eq!(record.ammunition_resupplied, record.supply_spent);
            assert_eq!(
                u64::from(record.initial_ammunition) + record.ammunition_resupplied,
                u64::from(record.ammunition) + record.ammunition_spent
            );
            assert_eq!(
                u64::from(initial_stock) + work.delivered,
                u64::from(unit.stock) + work.consumed
            );
            assert_eq!(
                work.consumed,
                u64::from(cycle + 2) * u64::from(unit.last_consumed) + record.supply_spent
            );
            assert_eq!(
                game.artillery_attack_value(ID) > 0,
                cycle >= class.ammunition_per_pulse
            );
        }
    }
}

#[test]
fn firepower_scales_once_per_input_and_replacements_cannot_restore_guns() {
    let side = FactionId::SideA;
    let mut game = fixture(BattalionType::LightArtillery, side);
    enable_supply(&mut game, side);
    assert_eq!(game.artillery_attack_value(ID), 6);
    game.supply.stocks.get_mut(&ID).unwrap().stock = 15;
    assert_eq!(game.artillery_attack_value(ID), 5);
    game.supply.stocks.get_mut(&ID).unwrap().stock = 0;
    assert_eq!(game.artillery_attack_value(ID), 0);
    game.supply.stocks.get_mut(&ID).unwrap().stock = 120;
    let unit = game.units.get_mut(&ID).unwrap();
    unit.set_combat_state_for_test(
        Organisation::new(40),
        Strength::new(100),
        UnitDisposition::Active,
    );
    assert_eq!(game.artillery_attack_value(ID), 3);
    game.units.get_mut(&ID).unwrap().set_combat_state_for_test(
        Organisation::new(80),
        Strength::new(100),
        UnitDisposition::Active,
    );
    game.enable_personnel(PersonnelConfig::v1(
        [PersonnelPools::new(0, 600, 80, 20); 2],
        SupplyOffReplacementPolicy::Blocked,
    ))
    .unwrap();
    game.set_initial_unit_personnel(ID, PersonnelCounts::new(254, 72, 20))
        .unwrap();
    assert_eq!(game.artillery_attack_value(ID), 3);
    game.set_initial_unit_personnel(ID, PersonnelCounts::new(126, 72, 20))
        .unwrap();
    assert_eq!(game.artillery_attack_value(ID), 0);
    for _ in 0..50 {
        game.apply_artillery_gun_losses(ID, 1);
    }
    assert_eq!(game.artillery.records[&ID].operational_guns, 6);
    game.advance_ticks(200);
    let status = game.unit_personnel_status(ID).unwrap();
    assert_eq!(status.actual, status.authorised);
    assert_eq!(game.artillery_attack_value(ID), 3);
    game.apply_artillery_gun_losses(ID, u16::MAX);
    assert_eq!(game.artillery.records[&ID].operational_guns, 0);
    assert_eq!(game.artillery_attack_value(ID), 0);
}
