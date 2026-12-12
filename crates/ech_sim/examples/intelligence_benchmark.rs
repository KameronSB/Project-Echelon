//! Same workloads as intelligence_baseline, with every eligible commander
//! explicitly opted into Assisted through its own country.
#[path = "support/intelligence_workloads.rs"]
mod workloads;

use ech_sim::{CommandResult, CommanderPolicy, GameCommand, GameState, IntelligenceResult};
use serde_json::{Value, json};

#[derive(Default)]
struct Assisted {
    start_backlog: usize,
    peak_backlog: usize,
    ticks_backlogged: usize,
    previous_evaluations: u64,
    peak_evaluations: u64,
    ticks_evaluated: usize,
}

impl workloads::Probe for Assisted {
    fn configure(game: &mut GameState) -> Result<(), String> {
        let commands = game
            .oob()
            .formations()
            .filter(|record| game.commander_eligible(record.id()))
            .map(|record| (record.id(), record.faction()))
            .collect::<Vec<_>>();
        for &(formation, issuing_faction) in &commands {
            let country = game
                .command_formation_country(formation)
                .ok_or("missing command owner")?;
            let result = game
                .apply_country_command(
                    country,
                    &GameCommand::SetCommanderPolicy {
                        issuing_faction,
                        formation,
                        policy: CommanderPolicy::assisted(),
                    },
                )
                .map_err(|e| format!("commander actor: {e:?}"))?;
            if !matches!(
                result,
                CommandResult::Intelligence(IntelligenceResult::Configured)
            ) {
                return Err(format!("enable {formation:?}: {result:?}"));
            }
        }
        if commands.is_empty() || game.intelligence_diagnostics().controllers != commands.len() {
            return Err("expected one controller per eligible command".into());
        }
        Ok(())
    }

    fn begin(&mut self, game: &mut GameState) {
        game.reset_intelligence_diagnostics();
        self.start_backlog = game.intelligence_diagnostics().backlog;
        self.peak_backlog = self.start_backlog;
    }

    fn observe(&mut self, game: &GameState) {
        let work = game.intelligence_diagnostics();
        let evaluations = work.evaluations - self.previous_evaluations;
        self.previous_evaluations = work.evaluations;
        self.peak_evaluations = self.peak_evaluations.max(evaluations);
        self.ticks_evaluated += usize::from(evaluations > 0);
        self.ticks_backlogged += usize::from(work.backlog > 0);
        self.peak_backlog = self.peak_backlog.max(work.backlog);
    }

    fn report(self, game: &GameState) -> Result<Value, String> {
        let work = game.intelligence_diagnostics();
        // Count retained payload capacity directly. Do not infer allocator
        // traffic or resident memory from the number of candidates scored.
        let mut retained = 0;
        let mut inline_bytes = 0;
        let mut buffer_bytes = 0;
        let mut buffers = 0;
        for decision in game
            .oob()
            .formations()
            .filter_map(|r| game.commander_decision(r.id()))
        {
            retained += 1;
            inline_bytes += std::mem::size_of_val(decision);
            let assessment = &decision.assessment;
            for bytes in [
                capacity_bytes(&decision.candidates),
                capacity_bytes(&assessment.subordinates),
                capacity_bytes(&assessment.reserves),
                assessment
                    .offensive
                    .as_ref()
                    .map_or(0, |plan| capacity_bytes(&plan.children)),
            ] {
                buffers += usize::from(bytes > 0);
                buffer_bytes += bytes;
            }
        }
        if retained != work.controllers {
            return Err(format!(
                "only {retained} decisions for {} controllers",
                work.controllers
            ));
        }
        Ok(json!({
            "controllers": work.controllers, "requests": work.requests,
            "retained_decisions": retained, "inline_decision_bytes": inline_bytes,
            "retained_vec_buffers": buffers, "retained_vec_capacity_bytes": buffer_bytes,
            "evaluations": work.evaluations, "candidates": work.candidates,
            "ticks_evaluated": self.ticks_evaluated, "peak_evaluations_per_tick": self.peak_evaluations,
            "summary_reads": work.summary_reads, "affected": work.affected,
            "submissions": work.submissions, "rejected": work.rejected,
            "scheduled": work.due, "start_backlog": self.start_backlog,
            "peak_backlog": self.peak_backlog.max(work.peak_backlog),
            "ticks_ending_backlogged": self.ticks_backlogged, "final_backlog": work.backlog,
        }))
    }
}

fn capacity_bytes<T>(records: &Vec<T>) -> usize {
    records.capacity() * std::mem::size_of::<T>()
}

fn main() -> Result<(), String> {
    workloads::run::<Assisted>("assisted")
}
