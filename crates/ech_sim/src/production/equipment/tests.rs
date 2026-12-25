use super::*;
use crate::{
    AllocationResult, CommandResult, EquipmentFamily::*, EquipmentSetup, FactionId, GameCommand,
    RiverCrossings, build_northern_italy_free_play,
};
use ech_core::{SyntheticMapConfig, generate_synthetic_map};

const A: CountryId = CountryId::new(1);
const B: CountryId = CountryId::new(2);

fn game() -> GameState {
    let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
    let crossings = RiverCrossings::test_environment(&map, &[]);
    let mut game = build_northern_italy_free_play(map, crossings).unwrap();
    game.enable_equipment(&EquipmentSetup::default()).unwrap();
    game
}

fn supply(game: &mut GameState, id: CountryId, assigned: u32) -> AllocationResult {
    let command = GameCommand::SetSupplyFactories {
        issuing_faction: game.country(id).unwrap().faction,
        assigned,
    };
    let CommandResult::SupplyFactories(result) = game.apply_country_command(id, &command).unwrap()
    else {
        panic!()
    };
    result
}

fn apply(game: &mut GameState, id: CountryId, order: ProductionOrder) -> ProductionResult {
    let command = GameCommand::EquipmentProduction {
        issuing_faction: game.country(id).unwrap().faction,
        order,
    };
    let CommandResult::EquipmentProduction(result) =
        game.apply_country_command(id, &command).unwrap()
    else {
        panic!()
    };
    result
}

fn create(
    game: &mut GameState,
    id: CountryId,
    family: EquipmentFamily,
    factories: u32,
) -> ProductionLineId {
    let order = ProductionOrder::Create {
        model: family.model(),
        factories,
        priority: 5,
    };
    let ProductionResult::Applied(line) = apply(game, id, order) else {
        panic!()
    };
    line
}

#[test]
fn capacity_and_authority_cover_both_accounts_and_stale_ids() {
    let mut state = game();
    let order = ProductionOrder::Create {
        model: InfantryEquipment.model(),
        factories: 1,
        priority: 0,
    };
    let command = GameCommand::EquipmentProduction {
        issuing_faction: FactionId::SideA,
        order,
    };
    let saved = state.clone();
    assert!(state.apply_country_command(B, &command).is_err());
    assert!(
        state
            .apply_faction_command(FactionId::SideA, &command)
            .is_err()
    );
    assert_eq!(
        state.apply_command(&command),
        CommandResult::EquipmentProduction(ProductionResult::CountryRequired)
    );
    assert_eq!(apply(&mut state, A, order), ProductionResult::AboveCapacity);
    assert_eq!(state, saved);
    assert_eq!(supply(&mut state, A, 2), AllocationResult::Applied(2));
    let line = create(&mut state, A, InfantryEquipment, 2);
    let other = create(&mut state, B, InfantryEquipment, 0);
    assert_ne!(line, other);
    assert_eq!(state.production_report(A).unwrap().unassigned(), 0);
    let saved = state.clone();
    assert_eq!(supply(&mut state, A, 3), AllocationResult::AboveCapacity);
    assert_eq!(
        apply(
            &mut state,
            A,
            ProductionOrder::SetFactories {
                line,
                factories: u32::MAX
            }
        ),
        ProductionResult::AboveCapacity
    );
    assert_eq!(
        apply(&mut state, B, ProductionOrder::Close { line }),
        ProductionResult::UnknownLine
    );
    assert_eq!(
        apply(
            &mut state,
            A,
            ProductionOrder::Switch {
                line,
                model: EquipmentModelId(0)
            }
        ),
        ProductionResult::UnknownModel
    );
    assert_eq!(
        apply(
            &mut state,
            A,
            ProductionOrder::SetPriority { line, priority: 10 }
        ),
        ProductionResult::InvalidPriority
    );
    assert_eq!(state, saved);
    assert_eq!(
        apply(&mut state, A, ProductionOrder::Close { line }),
        ProductionResult::Applied(line)
    );
    let new = create(&mut state, A, LightArtillery, 2);
    assert_ne!(line, new);
    assert_eq!(
        apply(&mut state, A, ProductionOrder::Close { line }),
        ProductionResult::UnknownLine
    );
    state.validate_equipment_industry().unwrap();
}

#[test]
fn every_model_spends_finite_steel_and_credits_whole_items() {
    let mut state = game();
    for id in [A, B] {
        supply(&mut state, id, 3);
    }
    for (i, family) in EquipmentFamily::ALL.into_iter().enumerate() {
        let id = if i % 2 == 0 { A } else { B };
        let line = create(&mut state, id, family, 1);
        let before = state.equipment_production(id).unwrap().consumed_steel;
        state.advance_ticks(2 * DAY);
        let industry = state.equipment_production(id).unwrap();
        let item = industry.lines[&line];
        let totals = state.equipment_totals(id, family);
        let points = (START..START + 48).sum::<u32>();
        assert_eq!(item.completed, u64::from(points / family.production_cost()));
        assert!(item.completed > 0);
        assert_eq!(item.progress, points % family.production_cost());
        assert_eq!(totals.produced, item.completed);
        assert_eq!(totals.stockpile, item.completed);
        assert_eq!(
            industry.consumed_steel - before,
            48 * u64::from(family.steel_per_factory())
        );
        apply(&mut state, id, ProductionOrder::Close { line });
        state.validate_equipment_industry().unwrap();
    }
}

#[test]
fn partial_shifts_survive_idling_without_double_booking_supply() {
    let mut state = game();
    state.advance_ticks(3);
    supply(&mut state, A, 2);
    let line = create(&mut state, A, InfantryEquipment, 2);
    state.advance_ticks(1);
    let status = |state: &GameState| state.equipment_production(A).unwrap().lines[&line];
    assert_eq!(status(&state).progress, 0);
    assert_eq!(status(&state).pending_factory_ticks, 2);
    apply(
        &mut state,
        A,
        ProductionOrder::SetFactories { line, factories: 0 },
    );
    supply(&mut state, A, 4);
    state.advance_ticks(7);
    supply(&mut state, A, 2);
    apply(
        &mut state,
        A,
        ProductionOrder::SetFactories { line, factories: 2 },
    );
    state.advance_one_tick();
    assert_eq!(status(&state).progress, START);
    assert_eq!(status(&state).efficiency, START + 1);
    assert_eq!(state.equipment_production(A).unwrap().consumed_steel, 1);
    state.validate_equipment_industry().unwrap();
}

#[test]
fn steel_priority_partial_shifts_and_stalls_charge_only_productive_hours() {
    let mut state = game();
    state.opening_steel(A, 5).unwrap();
    supply(&mut state, A, 0);
    let low = create(&mut state, A, InfantryEquipment, 2);
    let high = create(&mut state, A, LightArtillery, 2);
    apply(
        &mut state,
        A,
        ProductionOrder::SetPriority {
            line: high,
            priority: 9,
        },
    );
    state.advance_ticks(HOUR);
    let national = state.equipment_production(A).unwrap();
    assert_eq!((national.steel, national.consumed_steel), (0, 5));
    assert_eq!(
        (
            national.lines[&high].progress,
            national.lines[&low].progress
        ),
        (50, 25)
    );
    assert_eq!(national.lines[&low].shortage, 1);
    state.advance_ticks(DAY - HOUR);
    let national = state.equipment_production(A).unwrap();
    assert_eq!(national.steel, STEEL);
    assert_eq!(national.lines[&high].shortage, 2);
    assert_eq!(national.lines[&high].efficiency, START + 1);
    assert_eq!(national.lines[&low].progress, 25);
    state.advance_ticks(3 * HOUR);
    assert_eq!(state.equipment_totals(A, LightArtillery).produced, 1);
    assert_eq!(state.equipment_totals(B, LightArtillery).produced, 0);
    state.validate_equipment_industry().unwrap();
}

#[test]
fn switching_scraps_progress_without_refunds_or_free_output() {
    let mut state = game();
    supply(&mut state, A, 3);
    let line = create(&mut state, A, LightArtillery, 1);
    state.advance_ticks(4 * DAY);
    let original = state.equipment_production(A).unwrap().clone();
    assert_eq!(original.lines[&line].efficiency, FULL);
    assert_eq!(original.lines[&line].progress, 150);
    apply(
        &mut state,
        A,
        ProductionOrder::Switch {
            line,
            model: LightArtillery.model(),
        },
    );
    assert_eq!(state.equipment_production(A).unwrap(), &original);
    apply(
        &mut state,
        A,
        ProductionOrder::Switch {
            line,
            model: InfantryEquipment.model(),
        },
    );
    let after = state.equipment_production(A).unwrap();
    assert_eq!(after.consumed_steel, original.consumed_steel);
    let changed = after.lines[&line];
    assert_eq!(
        (changed.efficiency, changed.progress, changed.completed),
        (50, 0, 0)
    );
    assert_eq!(
        state.equipment_totals(A, LightArtillery).produced,
        original.lines[&line].completed
    );
    assert_eq!(state.equipment_totals(A, InfantryEquipment).produced, 0);
    state.validate_equipment_industry().unwrap();
}

#[test]
fn production_policy_obeys_country_grant_review_period_and_takeover() {
    let mut state = game();
    state.enable_free_play_opponent(FactionId::SideA).unwrap();
    state.advance_one_tick();
    let review = state.equipment_production(B).unwrap().review.unwrap();
    assert!(review.released_supply && review.accepted);
    assert_eq!(state.production_report(B).unwrap().assigned, 3);
    assert_eq!(state.equipment_production(A).unwrap().review, None);
    state.advance_ticks(review::REVIEW);
    let national = state.equipment_production(B).unwrap();
    let order = national.review.unwrap().order.unwrap();
    let command = GameCommand::EquipmentProduction {
        issuing_faction: FactionId::SideB,
        order,
    };
    assert!(state.apply_country_command(B, &command).is_err());
    let (&id, &line) = state
        .equipment_production(B)
        .unwrap()
        .lines
        .first_key_value()
        .unwrap();
    state.advance_ticks(DAY);
    let national = state.equipment_production(B).unwrap();
    assert_eq!(national.lines[&id].model, line.model);
    assert!(national.consumed_steel > 0);
    let last = national.review;
    state.validate_equipment_industry().unwrap();
    state.take_over_opponent(A, FactionId::SideB).unwrap();
    state.advance_ticks(DAY);
    assert_eq!(state.equipment_production(B).unwrap().review, last);
    state.validate_equipment_industry().unwrap();
}

#[test]
fn shared_industry_resumes_mid_shift_with_opponent_and_both_countries() {
    use crate::{
        FREE_PLAY_SCENARIO_ID, FrozenSimulation, SaveMetadata, decode_save, encode_save,
        free_play_content_fingerprint, free_play_supply_config, map_fingerprint,
    };
    let mut state = game();
    state.enable_free_play_opponent(FactionId::SideA).unwrap();
    supply(&mut state, A, 2);
    let line = create(&mut state, A, LightArtillery, 2);
    state.advance_ticks(29);
    apply(
        &mut state,
        A,
        ProductionOrder::SetFactories { line, factories: 1 },
    );
    state.advance_ticks(2);
    let map = state.map().clone();
    let crossings = RiverCrossings::test_environment(&map, &[]);
    let meta = SaveMetadata {
        name: "Project Echelon industry".into(),
        scenario: FREE_PLAY_SCENARIO_ID.into(),
        map_fingerprint: map_fingerprint(&map),
        content_fingerprint: free_play_content_fingerprint(),
        player_faction: Some(FactionId::SideA),
        objective_demo: None,
    };
    let bytes = encode_save(&meta, &FrozenSimulation::capture(&state).unwrap()).unwrap();
    let (_, snapshot) = decode_save(&bytes).unwrap();
    let mut restored = snapshot
        .restore_with_supply_environment(map, crossings, free_play_supply_config())
        .unwrap();
    assert!(restored == state);
    for _ in 0..DAY {
        assert_eq!(
            state.advance_one_tick_detailed(),
            restored.advance_one_tick_detailed()
        );
    }
    assert!(restored == state);
    restored.validate_equipment_industry().unwrap();
}

#[test]
fn restore_rejects_unfunded_progress_invalid_models_and_overbooking() {
    let mut state = game();
    supply(&mut state, A, 2);
    let line = create(&mut state, A, InfantryEquipment, 2);
    state.advance_ticks(HOUR);
    state.validate_equipment_industry().unwrap();
    for corrupt in [
        (|n: &mut NationalIndustry| n.steel += 1) as fn(&mut NationalIndustry),
        |n| n.assigned += 1,
        |n| n.lines.values_mut().next().unwrap().progress += 1,
        |n| n.lines.values_mut().next().unwrap().efficiency = FULL,
        |n| n.lines.values_mut().next().unwrap().accounted_until += 1,
        |n| n.lines.values_mut().next().unwrap().model = EquipmentModelId(u16::MAX),
        |n| n.work[0].scrapped = u64::MAX,
    ] {
        let mut copy = state.clone();
        corrupt(copy.equipment_industry.get_mut(&A).unwrap());
        assert!(copy.validate_equipment_industry().is_err());
    }
    assert_eq!(
        state.equipment_production(A).unwrap().lines[&line].completed,
        1
    );
}
