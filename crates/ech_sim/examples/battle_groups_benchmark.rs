//! Reproducible ordinary/larger legal group workloads; no timing pass thresholds.
use std::{fs, path::PathBuf, process::ExitCode, time::Instant};

use ech_core::{
    Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, SyntheticMapConfig, TerrainClass,
    generate_synthetic_map,
};
use ech_sim::{
    BattleGroupAction, BattleGroupCommandResult, BattleGroupId, BattleGroupRequest, CommandResult,
    FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    FrozenSimulation, GameCommand, GameState, MovementProfile, OobStructuralPolicy,
    OrderOfBattleDefinition, SupplyConfig, SupplySource, SupplySourceId, TerritorialControl, Unit,
    UnitId, UnitRole, build_provisional_scenario,
};
use serde_json::{Value, json};

type LoanRecipe = (FormationId, Vec<UnitId>);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon battle group benchmark: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let output = std::env::args().nth(1).map_or_else(
        || {
            PathBuf::from(
                "target/temporary-battle-groups-v1/evidence/battle-group-measurements.json",
            )
        },
        PathBuf::from,
    );
    let mut workloads = Vec::new();
    for (name, initial, recipes) in [ordinary()?, larger()?] {
        let empty = measure(&format!("{name}-empty"), &initial, 256)?;
        let (active, transactions) = create_groups(&initial, &recipes, None)?;
        if initial.units().cloned().collect::<Vec<_>>()
            != active.units().cloned().collect::<Vec<_>>()
            || initial.supply_state() != active.supply_state()
        {
            return Err("attachment changed physical state or supply endowment".into());
        }
        let active_samples = measure(&format!("{name}-active-idle"), &active, 256)?;
        let (expires, expiry_transactions) = create_groups(&initial, &recipes, Some(64))?;
        let expiry_samples = measure(&format!("{name}-due-expiry"), &expires, 96)?;
        let returns = measure_returns(&active)?;
        workloads.push(json!({
            "name":name, "physical_units":initial.units().len(), "map_cells":initial.map().len(),
            "formations":initial.oob().formations().len(), "groups":recipes.len(),
            "create_transactions":transactions,"expiry_create_transactions":expiry_transactions,
            "returns":returns, "empty":empty,"active":active_samples,"expiry":expiry_samples,
        }));
    }
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&output, serde_json::to_vec_pretty(&json!({
        "profile":if cfg!(debug_assertions) { "debug" } else { "release" },
        "input_provenance":"ordinary provisional scenario and authored 192-Regiment/768-unit legal synthetic fixture; group creation and return use faction commands; no framework or OS input",
        "timing_scope":"separate preview/admission, advance_one_tick, and 20000 paused host-index reads; snapshot hashing and setup excluded from tick timing",
        "memory_scope":"serialized authority and estimated resident group metadata/index bytes; external worker peak includes Rust runtime and whole scenario; estimates exclude transient allocations and renderer",
        "rule_policy":"unchanged Basic Supply v1; source amounts are fixture setup only; no map/rule assets modified",
        "compiled_game_state_bytes":std::mem::size_of::<GameState>(),
        "workloads":workloads,
    })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!(
        "Project Echelon battle group benchmark: {}",
        output.display()
    );
    Ok(())
}

fn ordinary() -> Result<(&'static str, GameState, Vec<LoanRecipe>), String> {
    let map =
        generate_synthetic_map(SyntheticMapConfig::demonstration()).map_err(|e| e.to_string())?;
    let mut state = build_provisional_scenario(map).map_err(|e| e.to_string())?;
    state.enable_supply(SupplyConfig::v1(vec![
        SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(-4, 0),
            output_per_cycle: 31,
            range_cost: 30,
        },
        SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: MicroHexCoord::new(4, 0),
            output_per_cycle: 31,
            range_cost: 30,
        },
    ]))?;
    Ok((
        "ordinary",
        state,
        vec![(
            FormationId::new(112),
            [1001, 1020].map(UnitId::new).to_vec(),
        )],
    ))
}

fn larger() -> Result<(&'static str, GameState, Vec<LoanRecipe>), String> {
    let mut map = MicroHexMap::new();
    for coordinate in MicroHexCoord::new(0, 0)
        .checked_within_radius(32)
        .ok_or("radius overflow")?
    {
        map.insert(MicroHexTile::new(
            coordinate,
            TerrainClass::Plains,
            Elevation::new(0),
            true,
        ))
        .map_err(|e| e.to_string())?;
    }
    let mut state = GameState::new(map);
    let coordinates = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    for &coordinate in &coordinates {
        state
            .set_control(coordinate, TerritorialControl::Controlled(FactionId::SideA))
            .map_err(|e| format!("{e:?}"))?;
    }
    let mut formations = Vec::new();
    for index in 0..192u32 {
        let base = 10_000 + index * 10;
        let host = FormationId::new(base);
        for member in 0..4u32 {
            let unit = UnitId::new(base + member);
            let coordinate = *coordinates
                .get((index * 4 + member) as usize)
                .ok_or("fixture placement exhausted")?;
            state
                .insert_unit(Unit::new_with_role(
                    unit,
                    FactionId::SideA,
                    "Battle group workload",
                    coordinate,
                    MovementProfile::ProvisionalGround,
                    if member == 0 {
                        UnitRole::Headquarters
                    } else {
                        UnitRole::Battalion
                    },
                ))
                .map_err(|e| e.to_string())?;
            if member > 0 {
                formations.push(FormationRecord::new(
                    FormationId::new(base + member),
                    FormationKind::BattalionFormation,
                    FactionId::SideA,
                    "Workload Battalion",
                    Some(host),
                    member as u16,
                    Some(unit),
                    None,
                    true,
                ));
            }
        }
        formations.push(
            FormationRecord::new(
                host,
                FormationKind::Regiment,
                FactionId::SideA,
                "Independent workload Regiment",
                None,
                index as u16,
                None,
                Some(UnitId::new(base)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|e| e.to_string())?;
    state.enable_supply(SupplyConfig::v1(vec![SupplySource {
        id: SupplySourceId::new(1),
        faction: FactionId::SideA,
        location: MicroHexCoord::new(0, 0),
        output_per_cycle: 256,
        range_cost: 80,
    }]))?;
    let recipes = (0..32u32)
        .map(|index| {
            let base = 10_000 + index * 30;
            (
                FormationId::new(base),
                vec![UnitId::new(base + 11), UnitId::new(base + 21)],
            )
        })
        .collect();
    Ok(("larger-legal", state, recipes))
}

fn create_groups(
    initial: &GameState,
    recipes: &[LoanRecipe],
    duration_ticks: Option<u64>,
) -> Result<(GameState, Value), String> {
    let mut state = initial.clone();
    let mut previews = Vec::new();
    let mut admissions = Vec::new();
    for (index, (host, loans)) in recipes.iter().enumerate() {
        let request = BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Create {
                host: *host,
                name: format!("Measured temporary group {index}"),
                loan_units: loans.clone(),
                duration_ticks,
            },
        };
        let start = Instant::now();
        let preview = state
            .preview_battle_group(&request)
            .map_err(|e| e.to_string())?;
        previews.push(start.elapsed().as_nanos());
        let start = Instant::now();
        let result = state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ApplyBattleGroup {
                    approved_handoffs: preview.required_handoffs.clone(),
                    preview: Box::new(preview),
                },
            )
            .map_err(|e| format!("{e:?}"))?;
        admissions.push(start.elapsed().as_nanos());
        if !matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ) {
            return Err(format!("creation rejected: {result:?}"));
        }
    }
    Ok((
        state,
        json!({"count":recipes.len(),"preview_ns":stats(previews),"admission_ns":stats(admissions)}),
    ))
}

fn measure_returns(initial: &GameState) -> Result<Value, String> {
    let mut state = initial.clone();
    let groups = state.battle_groups().cloned().collect::<Vec<_>>();
    let mut detaches = Vec::new();
    let mut dissolves = Vec::new();
    for group in &groups {
        let action = BattleGroupAction::Update {
            group_id: group.id,
            name: None,
            add_units: Vec::new(),
            remove_units: group
                .loans
                .first()
                .map(|loan| loan.unit_id)
                .into_iter()
                .collect(),
        };
        detaches.push(return_command(&mut state, action)?);
        dissolves.push(return_command(
            &mut state,
            BattleGroupAction::Dissolve { group_id: group.id },
        )?);
    }
    if initial.units().cloned().collect::<Vec<_>>() != state.units().cloned().collect::<Vec<_>>()
        || initial.supply_state() != state.supply_state()
    {
        return Err("return changed physical state or stock".into());
    }
    Ok(
        json!({"detach_count":detaches.len(),"detach_preview_and_admission_ns":stats(detaches),"dissolve_count":dissolves.len(),"dissolve_preview_and_admission_ns":stats(dissolves)}),
    )
}

fn return_command(state: &mut GameState, action: BattleGroupAction) -> Result<u128, String> {
    let start = Instant::now();
    let preview = state
        .preview_battle_group(&BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action,
        })
        .map_err(|e| e.to_string())?;
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            },
        )
        .map_err(|e| format!("{e:?}"))?;
    let elapsed = start.elapsed().as_nanos();
    if !matches!(
        result,
        CommandResult::BattleGroup(
            BattleGroupCommandResult::Updated { .. } | BattleGroupCommandResult::Dissolved { .. }
        )
    ) {
        return Err(format!("return rejected: {result:?}"));
    }
    Ok(elapsed)
}

fn stock(state: &GameState) -> u64 {
    state
        .units()
        .filter_map(|unit| state.unit_supply_status(unit.id()))
        .map(|status| u64::from(status.stock))
        .sum()
}

fn measure(name: &str, initial: &GameState, ticks: u64) -> Result<Value, String> {
    let initial_snapshot = FrozenSimulation::capture(initial)
        .map_err(|e| e.to_string())?
        .canonical_bytes()
        .map_err(|e| e.to_string())?;
    let mut samples = Vec::new();
    let mut previous = None;
    let host = initial
        .battle_groups()
        .next()
        .map_or(FormationId::new(0), |group| group.host);
    for repeat in 0..3 {
        let mut state = initial.clone();
        state.reset_supply_work_diagnostics();
        state.reset_battle_group_work_diagnostics();
        let initial_stock = stock(&state);
        let before = state.battle_group_work_diagnostics();
        let start = Instant::now();
        for _ in 0..20_000 {
            std::hint::black_box(state.battle_group_for_host(host));
            std::hint::black_box(state.battle_group(BattleGroupId::new(1)));
            std::hint::black_box(state.battle_group_revision());
        }
        let paused_read_ns = start.elapsed().as_nanos();
        if state.battle_group_work_diagnostics() != before
            || FrozenSimulation::capture(&state)
                .map_err(|e| e.to_string())?
                .canonical_bytes()
                .map_err(|e| e.to_string())?
                != initial_snapshot
        {
            return Err(format!("{name} paused reads changed authority or did work"));
        }
        let estimated_initial_group_bytes = state.battle_group_estimated_bytes();
        let mut elapsed = Vec::new();
        for _ in 0..ticks {
            let start = Instant::now();
            state.advance_one_tick();
            elapsed.push(start.elapsed().as_nanos());
        }
        let supply = state.supply_work_diagnostics();
        if initial_stock + supply.delivered != stock(&state) + supply.consumed {
            return Err(format!("{name} supply was not conserved"));
        }
        let work = state.battle_group_work_diagnostics();
        let snapshot = FrozenSimulation::capture(&state).map_err(|e| e.to_string())?;
        let digest = snapshot.canonical_digest().map_err(|e| e.to_string())?;
        let equivalent = (
            digest.clone(),
            work.changed_members,
            work.expiry_visits,
            work.loss_visits,
            supply.delivered,
            supply.consumed,
        );
        if previous.as_ref().is_some_and(|last| last != &equivalent) {
            return Err(format!("{name} repeated authority/work differs"));
        }
        previous = Some(equivalent);
        samples.push(json!({
            "repeat":repeat,"ticks":ticks,"tick_ns":stats(elapsed),"paused_20000_reads_ns":paused_read_ns,
            "initial_authority_bytes":initial_snapshot.len(),"final_authority_bytes":snapshot.canonical_bytes().map_err(|e|e.to_string())?.len(),
            "estimated_initial_group_bytes":estimated_initial_group_bytes,"estimated_final_group_bytes":state.battle_group_estimated_bytes(),
            "changed_members":work.changed_members,"expiry_visits":work.expiry_visits,"loss_visits":work.loss_visits,
            "initial_stock":initial_stock,"final_stock":stock(&state),"delivered":supply.delivered,"consumed":supply.consumed,
            "supply_cache_input_checks":supply.cache_input_checks,"supply_field_rebuilds":supply.field_rebuilds,"authority_digest":digest,
        }));
    }
    Ok(json!({"name":name,"samples":samples}))
}

fn stats(mut samples: Vec<u128>) -> Value {
    samples.sort_unstable();
    json!({"count":samples.len(),"total":samples.iter().sum::<u128>(),"median":samples.get(samples.len()/2).copied().unwrap_or(0),"p95":samples.get(samples.len()*95/100).copied().unwrap_or(0)})
}
