//! Cross-process equipment continuation with an independently loaded V3 map.
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

use EquipmentFamily::{InfantryEquipment, Mortar};
use ech_core::{
    Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass, imported_map::ImportedMap,
};
use ech_sim::*;

const A: CountryId = CountryId::legacy(FactionId::SideA);
const B: CountryId = CountryId::legacy(FactionId::SideB);

fn submit(state: &mut GameState, order: ProductionOrder) -> ProductionLineId {
    let command = GameCommand::EquipmentProduction {
        issuing_faction: FactionId::SideA,
        order,
    };
    let bytes = bincode::serialize(&command).unwrap();
    let command = bincode::deserialize(&bytes).unwrap();
    let result = state.apply_country_command(A, &command).unwrap();
    let CommandResult::EquipmentProduction(ProductionResult::Applied(line)) = result else {
        panic!("production rejected {result:?}")
    };
    line
}

#[test]
fn only_in_transit_deficits_wait_and_arrival_hold_does_not_block_issue() {
    let mut map = MicroHexMap::new();
    let cell = |q| MicroHexCoord::new(q, -1);
    for q in -3..=3 {
        map.insert(MicroHexTile::new(
            cell(q),
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .unwrap();
    }
    let side = FactionId::SideA;
    let mut game = GameState::new(map);
    for q in -3..=3 {
        game.set_control(cell(q), TerritorialControl::Controlled(side))
            .unwrap();
    }
    let id = UnitId::new(1);
    game.insert_unit(Unit::new_battalion(
        id,
        side,
        "Column",
        cell(-3),
        BattalionType::Infantry,
    ))
    .unwrap();
    let source = SupplySourceId::new(1);
    game.enable_supply(SupplyConfig::v1(vec![SupplySource {
        id: source,
        faction: side,
        location: cell(-3),
        output_per_cycle: 40,
        range_cost: 12,
    }]))
    .unwrap();
    game.install_countries(
        &[CountryTemplate {
            id: A,
            name: "Country A".into(),
            short_label: "A".into(),
        }],
        &CountrySetup {
            version: 1,
            personnel: false,
            national_supply: true,
            countries: vec![ScenarioCountry {
                id: A,
                faction: side,
                personnel: PersonnelPools::default(),
                automatic_conversion: false,
                national_supply: 10_000,
                civilian_factories: 0,
                military_factories: 4,
            }],
            side_defaults: vec![(side, A)],
            unit_owners: vec![],
            source_owners: vec![(source, A)],
        },
    )
    .unwrap();
    game.enable_equipment(&EquipmentSetup {
        shortages: vec![(id, InfantryEquipment, 7, 3)],
        stock: vec![(A, InfantryEquipment, 10)],
        ..Default::default()
    })
    .unwrap();
    let result = game
        .apply_country_command(
            A,
            &GameCommand::Redeploy {
                unit_ids: vec![id],
                target: cell(3),
                append: false,
            },
        )
        .unwrap();
    assert!(
        matches!(&result,CommandResult::GroupAreaMove(g) if g.assigned.len()==1),
        "{result:?}"
    );
    for _ in 0..48 {
        let before = game.equipment_allocation_work();
        game.advance_one_tick();
        if !game.clock().elapsed().value().is_multiple_of(4) {
            assert_eq!(game.equipment_allocation_work(), before);
        }
        if game.redeployment(id).unwrap().phase != RedeploymentPhase::Arrived {
            assert_eq!(game.equipment_delivery(id), EquipmentDelivery::Moving);
            assert_eq!(game.unit_equipment(id, InfantryEquipment).missing(), 7);
        }
    }
    assert_eq!(
        game.redeployment(id).unwrap().phase,
        RedeploymentPhase::Arrived
    );
    assert!(game.has_player_order(id));
    assert_eq!(
        game.equipment_delivery(id),
        EquipmentDelivery::NonOperational
    );
    let quantity = game.unit_equipment(id, InfantryEquipment);
    assert_eq!((quantity.missing(), quantity.damaged()), (0, 3));
    assert_eq!(game.equipment_totals(A, InfantryEquipment).stockpile, 3);
    let work = game.equipment_allocation_work();
    assert_eq!((work.reviews, work.units_supplied, work.items), (12, 1, 7));
    game.advance_ticks(24);
    assert_eq!(game.equipment_allocation_work().visited, work.visited);
    game.validate_equipment().unwrap();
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

fn encode(game: &GameState, metadata: &SaveMetadata) -> Vec<u8> {
    encode_save(metadata, &FrozenSimulation::capture(game).unwrap()).unwrap()
}

fn restore(bytes: &[u8]) -> (SaveMetadata, GameState) {
    let (metadata, frozen) = decode_save(bytes).unwrap();
    let (map, rivers) = environment();
    let game = frozen
        .restore_with_supply_environment(map, rivers, free_play_supply_config())
        .unwrap();
    assert_eq!(encode(&game, &metadata), bytes);
    (metadata, game)
}

fn opening() -> GameState {
    let (map, rivers) = environment();
    let mut game = build_support_northern_italy_free_play(map, rivers).unwrap();
    let shortages = game
        .units()
        .filter(|unit| unit.battalion_type() == Some(BattalionType::Infantry))
        .map(|u| (u.id(), InfantryEquipment, 60, 2))
        .collect();
    game.enable_equipment(&EquipmentSetup {
        shortages,
        steel: vec![(A, 12)],
        ..Default::default()
    })
    .unwrap();
    let issuing_faction = FactionId::SideA;
    let result = game
        .apply_country_command(
            A,
            &GameCommand::SetSupplyFactories {
                issuing_faction,
                assigned: 2,
            },
        )
        .unwrap();
    assert_eq!(
        result,
        CommandResult::SupplyFactories(AllocationResult::Applied(2))
    );
    let line = submit(
        &mut game,
        ProductionOrder::Create {
            model: InfantryEquipment.model(),
            factories: 2,
            priority: 8,
        },
    );
    game.enable_free_play_opponent(issuing_faction).unwrap();
    game.advance_ticks(13);
    let industry = game.equipment_production(A).unwrap();
    assert_eq!(
        (industry.lines[&line].progress, industry.consumed_steel),
        (6, 6)
    );
    assert_eq!(game.equipment_totals(A, InfantryEquipment).produced, 3);
    assert_eq!(game.equipment_allocation_work().items, 3);
    assert!(
        game.equipment_production(B)
            .unwrap()
            .review
            .unwrap()
            .accepted
    );
    // Bank a partial shift in addition to the fractional item above.
    submit(
        &mut game,
        ProductionOrder::SetFactories { line, factories: 1 },
    );
    game
}

fn trace(mut game: GameState, inspect: bool) -> Vec<String> {
    let mut digests = Vec::new();
    let enabled = game.equipment_enabled();
    let mut shortage = false;
    for elapsed in 0..=104 {
        if elapsed > 0 {
            game.advance_one_tick();
        }
        if enabled {
            if elapsed == 4 {
                let target = EquipmentTarget::Formation(FormationId::new(110));
                let command = GameCommand::SetEquipmentPriority {
                    issuing_faction: FactionId::SideA,
                    target,
                    priority: Some(EquipmentPriority::High),
                };
                assert_eq!(
                    game.apply_country_command(A, &command).unwrap(),
                    CommandResult::EquipmentPriority(EquipmentPriorityResult::Applied)
                );
                assert_eq!(
                    game.equipment_priority(EquipmentTarget::Unit(UnitId::new(1001))),
                    (EquipmentPriority::High, Some(target))
                );
            }
            let line = *game
                .equipment_production(A)
                .unwrap()
                .lines
                .keys()
                .next()
                .unwrap();
            if elapsed == 8 {
                submit(
                    &mut game,
                    ProductionOrder::Switch {
                        line,
                        model: Mortar.model(),
                    },
                );
                let entry = game.equipment_production(A).unwrap().lines[&line];
                assert_eq!((entry.progress, entry.efficiency), (0, 25));
            }
            shortage |= game.equipment_production(A).unwrap().lines[&line].shortage > 0;
            if inspect {
                let work = game.equipment_allocation_work();
                for unit in game.units() {
                    let _ = game.equipment_delivery(unit.id());
                    let _ = game.equipment_priority(EquipmentTarget::Unit(unit.id()));
                }
                game.validate_equipment().unwrap();
                assert_eq!(game.equipment_allocation_work(), work);
            }
        }
        game.validate_movement_order_index().unwrap();
        game.validate_combat_indexes().unwrap();
        digests.push(
            FrozenSimulation::capture(&game)
                .unwrap()
                .canonical_digest()
                .unwrap(),
        );
    }
    if enabled {
        assert!(shortage);
        assert!(game.equipment_totals(A, Mortar).produced > 0);
        let industry = game.equipment_production(B).unwrap();
        assert!(industry.consumed_steel > 0 && !industry.lines.is_empty());
        assert_eq!(industry.review.unwrap().tick, 97);
        for owner in [A, B] {
            for family in EquipmentFamily::ALL {
                let t = game.equipment_totals(owner, family);
                assert_eq!(t.initial + t.produced, t.held + t.stockpile + t.lost);
            }
        }
    } else {
        assert!(!game.templates().is_empty());
    }
    digests
}

const WORKER: &str = "ECH_EQUIPMENT_REPLAY_CHILD";

fn compare(live: GameState, bytes: &[u8], version: u32) {
    assert_eq!(bytes[8..12], version.to_le_bytes());
    let expected = trace(live, false);
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "native_v20_and_equipment_continue_in_fresh_processes",
            "--ignored",
            "--nocapture",
        ])
        .env(WORKER, "1")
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
    let trace = output
        .lines()
        .find_map(|line| line.strip_prefix("continuation="))
        .unwrap();
    let actual: Vec<String> = serde_json::from_str(trace).unwrap();
    assert_eq!(actual, expected);
    println!(
        "V{version} {} bytes, {} states matched, final {}",
        bytes.len(),
        actual.len(),
        actual.last().unwrap()
    );
}

#[test]
#[ignore = "requires installed V3 data and ECH_DESIGNER_V20_SAMPLE from the previous client"]
fn native_v20_and_equipment_continue_in_fresh_processes() {
    if env::var_os(WORKER).is_some() {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).unwrap();
        let (_, game) = restore(&bytes);
        println!(
            "continuation={}",
            serde_json::to_string(&trace(game, true)).unwrap()
        );
        return;
    }
    let legacy = std::fs::read(env::var_os("ECH_DESIGNER_V20_SAMPLE").unwrap()).unwrap();
    let (metadata, prior) = restore(&legacy);
    assert!(!prior.equipment_enabled());
    compare(prior, &legacy, FORMATION_DESIGNER_SAVE_FORMAT_VERSION);
    let live = opening();
    let bytes = encode(&live, &metadata);
    compare(live, &bytes, EQUIPMENT_SAVE_FORMAT_VERSION);
}
