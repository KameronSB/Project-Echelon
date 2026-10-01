//! Read-only contracts and validation for the offline Python candidate builder.
use ech_core::imported_map::ImportedMap;
use std::{path::Path, process::ExitCode};

fn run(arguments: &[String]) -> Result<(), String> {
    match arguments {
        [] => println!(
            "Project Echelon offline map contracts\n\
             grid-contract [directory]  Print validated V2 lattice JSON (default checked-in V2)\n\
             validate <directory>      Validate imported terrain and required candidate sidecars\n\
             Python performs candidate generation; this command never writes map assets."
        ),
        [help] if matches!(help.as_str(), "--help" | "-h" | "help") => run(&[])?,
        [command] if command == "grid-contract" => {
            run(&[command.clone(), "assets/scenarios/northern_italy".into()])?
        }
        [command, directory] if command == "grid-contract" || command == "validate" => {
            let map = ImportedMap::load(Path::new(directory))?;
            if command == "grid-contract" {
                println!("{}", map.grid_contract()?);
            } else {
                if !map.metadata["candidate"].is_null() {
                    for edge in &map.rivers.edges {
                        let [a, b] = edge.cells;
                        let forward = map.rivers.river_between(a, b);
                        if forward != map.rivers.river_between(b, a)
                            || !matches!(
                                forward,
                                ech_core::imported_rivers::RiverPresence::Present { .. }
                            )
                        {
                            return Err("candidate river query is asymmetric or unresolved".into());
                        }
                    }
                }
                println!(
                    "Project Echelon imported map validated: {} cells, {} parents, {} canonical river edges, candidate={}",
                    map.cells.len(),
                    map.macros.len(),
                    map.rivers.edges.len(),
                    !map.metadata["candidate"].is_null()
                );
                if let Some(warning) = &map.rivers.warning {
                    println!("{warning}");
                }
            }
        }
        _ => return Err("expected grid-contract [directory] or validate <directory>".into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Project Echelon map validation: {error}");
            ExitCode::FAILURE
        }
    }
}
