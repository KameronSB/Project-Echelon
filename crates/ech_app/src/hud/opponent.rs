//! Read-only national brief. No selection, command dispatch or simulation work.
use crate::operational_ui::dossier::{component_name, priority};
use ech_sim::{GameState, Opponent};
use std::fmt::Write;

pub(super) fn caption(p: &Opponent) -> String {
    format!("AI {}  ·  {}  ·  t{}", p.faction, p.phase, p.next_review)
}

fn axis(cells: &[ech_core::MicroHexCoord]) -> String {
    match (cells.first(), cells.last()) {
        (Some(a), Some(b)) => format!("({},{}) to ({},{})", a.q(), a.r(), b.q(), b.r()),
        _ => "Pending".into(),
    }
}

pub(crate) fn opponent_status(game: &GameState) -> String {
    let Some(p) = game.opponent() else {
        return String::new();
    };
    let mut text = format!(
        "AI COUNTRY {}   /   {}\nNext review at tick {}\n",
        p.faction, p.phase, p.next_review
    );
    if let Some(posture) = game.opponent_force_posture() {
        let _ = writeln!(text, "Posture · {posture}");
    }
    if let Some(last) = &p.last_command {
        let _ = write!(
            text,
            "\nLATEST ORDER   ·   t{}\n{}   /   {}\n",
            last.tick, last.action, last.admission
        );
    }
    if let Some(latest) = p.history.last() {
        let assessment = p.assessment.map_or("Preparing the line", |r| r.label());
        let _ = write!(
            text,
            "\nREVIEW   ·   t{}\n{}   /   {}\n",
            p.last_review, latest.action, assessment
        );
        if p.threatened {
            text.push_str("Pressure on the defensive line\n");
        }
    }
    if p.army.is_some() {
        let _ = write!(text, "\nARMY   ·   {} CORPS\n", p.corps.len());
        let lead = game.opponent_lead_corps();
        for (index, &corps) in p.corps.iter().enumerate() {
            let source = game
                .front_line_order_for_formation(corps)
                .map(|line| line.id());
            let front = source.and_then(|key| game.physical_frontage_observation(key));
            let role = game
                .opponent_corps_role(corps)
                .map_or_else(|| "Awaiting orders".to_owned(), |role| role.to_string());
            let _ = write!(text, "Corps {}  ·  {role}  /  ", index + 1);
            match front {
                Some(f) if f.resolved => {
                    let _ = writeln!(
                        text,
                        "{}/{} held · {} incoming",
                        f.occupied(),
                        f.required(),
                        f.incoming()
                    );
                }
                Some(_) => text.push_str("Front unresolved\n"),
                None => text.push_str("Forming\n"),
            }
            if lead == Some(corps)
                && let Some(plan) = source.and_then(|s| game.offensive_plan_for_source(s))
            {
                let _ = writeln!(text, "Lead sector   {}", axis(&plan.objective_cells));
            }
            if let Some(record) = source.and_then(|s| game.defensive_operation(s))
                && (record.priority_threat().is_some() || record.active_reinforcements() > 0)
            {
                let _ = writeln!(
                    text,
                    "{}\n{} reinforcing  ·  {} unmet",
                    priority(record),
                    record.active_reinforcements(),
                    record.unmet_threats()
                );
            }
        }
        if let Some(r) = p.reserve.and_then(|id| game.reserve_formation(id)) {
            let _ = writeln!(
                text,
                "Reserve   /   {} of {} committed",
                r.committed.len(),
                r.participants.len()
            );
        }
        if let Some(source) = p.source {
            for scope in game
                .frontage_responsibilities(source)
                .iter()
                .filter(|scope| scope.kind != ech_sim::FrontageRole::Primary)
                .take(2)
            {
                let _ = writeln!(text, "{} · {}", component_name(scope.kind), scope.reason);
            }
        }
    }
    if let Some(f) = p.plan.and_then(|id| game.operational_facts(id)) {
        let label = if f.reason == ech_sim::ProgressReason::Completed && f.held < f.objectives {
            "Ground lost since completion"
        } else {
            f.reason.label()
        };
        let _ = write!(
            text,
            "\nOBJECTIVE   ·   {}\n{}   /   {} of {} held\n{} admitted · {} active\n{} ready · {} moving · {} engaged\n{} holding · {} recovering\n{} failed contacts\n",
            axis(&p.objective),
            label,
            f.held,
            f.objectives,
            f.participants,
            f.active_participants(),
            f.ready,
            f.moving,
            f.engaged,
            f.holding,
            f.recovering,
            f.failed_contacts
        );
    }
    text.push_str("\nF3 opens the decision history.\nPause and open Country to take over. Both sides then use manual control.");
    text
}

pub(crate) fn opponent_trace(p: &Opponent) -> String {
    let mut text = format!(
        "COUNTRY {}   /   AI V{}   /   {}\n{} reviews · {} orders · {} rejected\nNext review at tick {}\n",
        p.faction, p.version, p.phase, p.reviews, p.submissions, p.rejections, p.next_review
    );
    for e in p.history.iter().rev() {
        let _ = writeln!(
            text,
            "\nt{}   {}   /   {}{}\n{} · {} · {}",
            e.tick,
            e.phase,
            e.action,
            if e.threatened { " · pressure" } else { "" },
            e.admission,
            e.reason.map_or("Setup", |r| r.label()),
            axis(&e.objective)
        );
    }
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::imported_map::ImportedMap;
    use ech_sim::{FactionId, RiverCrossingRules, RiverCrossings, build_northern_italy_free_play};

    #[test]
    #[ignore = "needs the local V3 package"]
    fn opponent_brief_reads_only_current_evidence() {
        let data = ImportedMap::load(std::path::Path::new(
            &std::env::var_os("ECH_V3_ASSET_DIR").unwrap(),
        ))
        .unwrap();
        let crossings =
            RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1())
                .unwrap();
        let mut game = build_northern_italy_free_play(data.map, crossings).unwrap();
        assert!(opponent_status(&game).is_empty());
        game.enable_free_play_opponent(FactionId::SideA).unwrap();
        game.advance_ticks(35);
        let before = game.clone();
        let work = game.work_diagnostics();
        for _ in 0..3 {
            let brief = opponent_status(&game);
            for key in [
                "AI COUNTRY B",
                "2 CORPS",
                "34 admitted",
                "OBJECTIVE",
                "Next review",
                "Corps 1",
                "Corps 2",
                "recovering",
                "Launch offensive",
            ] {
                assert!(brief.contains(key), "{brief}");
            }
            assert!(!brief.contains(&game.opponent().unwrap().army.unwrap().to_string()));
            assert!(opponent_trace(game.opponent().unwrap()).contains("Deploy defence"));
        }
        assert!(game == before);
        assert_eq!(game.work_diagnostics(), work);
    }
}
