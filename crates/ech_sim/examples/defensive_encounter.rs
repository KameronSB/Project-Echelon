//! Headless deterministic encounter runner. Timing columns are observations,
//! never decision inputs. Use the same map/package/profile for comparisons.
use std::{io::Write, path::PathBuf, process::ExitCode};

use ech_core::imported_map::ImportedMap;
use ech_sim::{
    DefensiveEncounterCase, DefensiveEncounterObservation, DefensiveResponseStatus,
    FrontageCoverageCondition, build_defensive_encounter, observe_defensive_encounter,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon defensive encounter: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut case = DefensiveEncounterCase::Adequate;
    let mut ticks = 600u32;
    let mut map = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../map-generation/output/northern-italy-v3");
    let mut output = None;
    for argument in std::env::args().skip(1) {
        if let Some(value) = argument.strip_prefix("--case=") {
            case = DefensiveEncounterCase::from_slug(value)
                .ok_or("--case must be adequate, gap or overextended")?;
        } else if let Some(value) = argument.strip_prefix("--ticks=") {
            ticks = value.parse().map_err(|_| "invalid --ticks")?;
            if ticks > 10000 {
                return Err("--ticks must be at most 10000".into());
            }
        } else if let Some(value) = argument.strip_prefix("--map=") {
            map = PathBuf::from(value);
        } else if let Some(value) = argument.strip_prefix("--output=") {
            output = Some(PathBuf::from(value));
        } else {
            return Err(format!("unknown argument: {argument}"));
        }
    }
    let imported = ImportedMap::load(&map)?;
    if imported.metadata["candidate"]["scenario_version"] != 3 {
        return Err("headless encounter requires the existing Northern Italy V3 package".into());
    }
    let mut encounter = build_defensive_encounter(imported.map.clone(), case)?;
    let mut writer: Box<dyn Write> = if let Some(output) = output {
        if let Some(parent) = output.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        Box::new(std::fs::File::create(output).map_err(|error| error.to_string())?)
    } else {
        Box::new(std::io::stdout())
    };
    writeln!(writer,"tick,tick_us,required,occupied,incoming,empty,covered,thin,gap,critical_gap,new_response_decisions,response_arrivals,new_incoming_targets,new_physical_arrivals,target_changes,order_revision_changes,order_replacements,active_combats,defensive_reconsiderations,defensive_routes,front_line_routes,coverage_repairs,headquarters_routes,physical_positions,unit_orders")
        .map_err(|error|error.to_string())?;
    let mut previous = observe_defensive_encounter(&encounter.state, encounter.source);
    write_row(&mut writer, &previous, &previous, 0)?;
    for _ in 0..ticks {
        let started = std::time::Instant::now();
        encounter.state.advance_one_tick();
        let tick_us = started.elapsed().as_micros();
        let current = observe_defensive_encounter(&encounter.state, encounter.source);
        encounter
            .state
            .validate_combat_indexes()
            .map_err(|error| format!("combat index: {error:?}"))?;
        encounter
            .state
            .validate_movement_order_index()
            .map_err(|error| format!("movement index: {error:?}"))?;
        write_row(&mut writer, &current, &previous, tick_us)?;
        previous = current;
    }
    if encounter.state.map() != &imported.map {
        return Err("encounter changed map data".into());
    }
    writer.flush().map_err(|error| error.to_string())?;
    eprintln!(
        "Project Echelon {}: {} ticks; map unchanged; ordinary opening commands={}; source={:?}; final physical={:?}",
        case.slug(),
        ticks,
        encounter.opening_commands.len(),
        encounter.source,
        previous.physical.as_ref().map(|physical| (
            physical.required(),
            physical.occupied(),
            physical.incoming(),
            physical.empty()
        ))
    );
    Ok(())
}

fn csv(value: String) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn write_row(
    writer: &mut dyn Write,
    current: &DefensiveEncounterObservation,
    previous: &DefensiveEncounterObservation,
    tick_us: u128,
) -> Result<(), String> {
    let physical = current.physical.as_ref();
    let coverage = current.coverage.as_ref();
    let decisions = current
        .responses
        .iter()
        .filter(|response| !previous.responses.iter().any(|old| old.id == response.id))
        .count();
    let arrivals = current
        .responses
        .iter()
        .filter(|response| {
            response.status == DefensiveResponseStatus::Satisfied
                && !previous.responses.iter().any(|old| {
                    old.id == response.id && old.status == DefensiveResponseStatus::Satisfied
                })
        })
        .count();
    let positions = physical.map_or(&[][..], |physical| physical.positions.as_slice());
    let previous_positions = previous
        .physical
        .as_ref()
        .map_or(&[][..], |physical| physical.positions.as_slice());
    let incoming = positions
        .iter()
        .filter(|position| {
            position.incoming.is_some()
                && !previous_positions.iter().any(|old| {
                    old.coordinate == position.coordinate && old.incoming == position.incoming
                })
        })
        .count();
    let occupied = positions
        .iter()
        .filter(|position| {
            position.primary.is_some()
                && !previous_positions.iter().any(|old| {
                    old.coordinate == position.coordinate && old.primary == position.primary
                })
        })
        .count();
    let targets = current
        .units
        .iter()
        .filter(|unit| {
            previous
                .units
                .iter()
                .find(|old| old.unit == unit.unit)
                .is_some_and(|old| {
                    old.order.and_then(|order| order.3) != unit.order.and_then(|order| order.3)
                })
        })
        .count();
    let revisions = current
        .units
        .iter()
        .filter(|unit| {
            previous
                .units
                .iter()
                .find(|old| old.unit == unit.unit)
                .is_some_and(|old| {
                    old.order.map(|order| order.0) != unit.order.map(|order| order.0)
                })
        })
        .count();
    let replacements = current
        .units
        .iter()
        .filter(|unit| {
            previous
                .units
                .iter()
                .find(|old| old.unit == unit.unit)
                .is_some_and(|old| {
                    old.order_issued_at.is_some()
                        && unit.order_issued_at.is_some()
                        && old.order_issued_at != unit.order_issued_at
                })
        })
        .count();
    let work = current.work.since(previous.work);
    let count = |condition| coverage.map_or(0, |coverage| coverage.count(condition));
    writeln!(
        writer,
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        current.tick.value(),
        tick_us,
        physical.map_or(0, |p| p.required()),
        physical.map_or(0, |p| p.occupied()),
        physical.map_or(0, |p| p.incoming()),
        physical.map_or(0, |p| p.empty()),
        count(FrontageCoverageCondition::Covered),
        count(FrontageCoverageCondition::Thin),
        count(FrontageCoverageCondition::Gap),
        count(FrontageCoverageCondition::CriticalGap),
        decisions,
        arrivals,
        incoming,
        occupied,
        targets,
        revisions,
        replacements,
        current.active_combats.len(),
        work.defensive_reconsiderations,
        work.defensive_routes,
        work.front_line_routes,
        work.coverage_repairs,
        work.headquarters_routes,
        csv(format!("{positions:?}")),
        csv(format!("{:?}", current.units))
    )
    .map_err(|error| error.to_string())
}
