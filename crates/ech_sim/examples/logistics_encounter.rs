//! Pure-Rust authored encounter probe. All post-construction actions are normal
//! faction-validated commands; this does not establish framework or OS input.
use std::{path::PathBuf, process::ExitCode};

use ech_core::{MicroHexCoord, imported_map::ImportedMap};
use ech_sim::{
    FactionId, GameCommand, UnitId, V3_LOGISTICS_OPPONENT_SOURCE, V3_PLAYABLE_TARGET,
    build_v3_logistics_encounter,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon logistics encounter: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../map-generation/output/northern-italy-v3");
    let imported = ImportedMap::load(&directory)?;
    for case in ["idle", "reinforce", "cut-source", "isolate-player"] {
        let mut state = build_v3_logistics_encounter(&imported)?.state;
        let command = match case {
            "reinforce" => Some(GameCommand::IssueGroupAreaAdvance {
                unit_ids: (1002..=1009).map(UnitId::new).collect(),
                target: V3_PLAYABLE_TARGET,
                append: false,
            }),
            "cut-source" => Some(GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1009),
                destination: V3_LOGISTICS_OPPONENT_SOURCE,
                append: false,
            }),
            "isolate-player" => Some(GameCommand::ReplaceMovementPlan {
                unit_id: UnitId::new(1004),
                destination: MicroHexCoord::new(0, 20),
            }),
            _ => None,
        };
        if let Some(command) = command {
            println!(
                "{case}: {:#?}",
                state.apply_faction_command(FactionId::SideA, &command)
            );
        }
        for _ in 0..768 {
            state.advance_one_tick();
            let tick = state.clock().elapsed().value();
            if tick % 32 == 0 {
                let stocks: Vec<_> = [1001, 1004, 1009, 2001, 2002, 2003, 2004]
                    .into_iter()
                    .filter_map(|id| {
                        let id = UnitId::new(id);
                        Some((
                            id.value(),
                            state.unit(id)?.position(),
                            state.unit_supply_status(id)?,
                        ))
                    })
                    .collect();
                println!("{case} tick {tick}: {stocks:?}");
            }
            if state.playable_encounter().is_some_and(|e| e.terminal()) {
                break;
            }
        }
        println!(
            "{case} terminal {:?}; recent decisions {:#?}; work {:?}; supply {:?}",
            state.playable_encounter().map(|e| e.outcome),
            state.logistics_commander().map(|policy| policy
                .decisions
                .iter()
                .rev()
                .take(3)
                .collect::<Vec<_>>()),
            state.logistics_commander_work_diagnostics(),
            state.supply_work_diagnostics()
        );
    }
    Ok(())
}
