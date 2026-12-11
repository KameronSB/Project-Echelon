//! Contextual supply presentation. Read-only diagnostics never rebuild fields.
use ech_sim::{FactionId, FormationId, GameState, UnitId};

pub(crate) fn scenario_description() -> &'static str {
    "Supply and Isolation Sandbox v1. Finite faction sources are scenario abstractions, not historical infrastructure. Inspect physical units or formations for supply. No scenario victory objective."
}

pub(crate) fn unit_text(state: &GameState, unit: UnitId, viewer: Option<FactionId>) -> String {
    if state.supply_config().is_some()
        && state
            .unit(unit)
            .is_some_and(|unit| viewer.is_some_and(|viewer| viewer != unit.faction()))
    {
        return "Supply details unavailable for opposing units.".into();
    }
    let Some(status) = state.unit_supply_status(unit) else {
        return String::new();
    };
    let Some(config) = state.supply_config() else {
        return String::new();
    };
    let connected_source = status
        .source
        .and_then(|id| config.sources.iter().find(|source| source.id == id));
    let source = connected_source.or_else(|| {
        state.unit(unit).and_then(|unit| {
            config.sources.iter().find(|source| {
                source.faction == unit.faction()
                    && state.source_country(source.id) == state.unit_country(unit.id())
            })
        })
    });
    let source_text = source.map_or_else(
        || "No current source".into(),
        |source| {
            format!(
                "{} abstract source {} at ({}, {})\nOutput {} / cycle; range {} weighted cost",
                if connected_source.is_some() {
                    "Connected"
                } else {
                    "Authored faction"
                },
                source.id.value(),
                source.location.q(),
                source.location.r(),
                source.output_per_cycle,
                source.range_cost,
            )
        },
    );
    let refill_limit = state
        .unit(unit)
        .map_or(0, |unit| config.refill_limit(unit.role()));
    let funding = if status.national_reserve_exhausted {
        " (national supply reserve exhausted)"
    } else {
        ""
    };
    format!(
        "Supply stock {}/{}\nDemand {} / {} ticks; refill limit {}\nLast cycle: consumed {}, refill {}\n{}\nAccess: {}{}\nAttack retained {}.{:02}%; Organisation recovery {}.{:02}%\nSources are scenario abstractions. Connection alone does not guarantee refill.",
        status.stock,
        status.capacity,
        status.demand_per_cycle,
        config.cycle_ticks,
        refill_limit,
        status.last_consumed,
        status.last_refill,
        source_text,
        status.reason.label(),
        funding,
        status.attack_basis_points / 100,
        status.attack_basis_points % 100,
        status.recovery_basis_points / 100,
        status.recovery_basis_points % 100,
    )
}

pub(crate) fn formation_text(
    state: &GameState,
    formation: FormationId,
    viewer: Option<FactionId>,
) -> String {
    if state.supply_config().is_some()
        && state
            .oob()
            .formation(formation)
            .is_some_and(|formation| viewer.is_some_and(|viewer| viewer != formation.faction()))
    {
        return "Supply details unavailable for opposing formations.".into();
    }
    let Some(summary) = state.formation_supply_summary(formation) else {
        return String::new();
    };
    format!(
        "Supply stock {}.{:02}% (demand weighted)\n{} unique physical units; demand {} / cycle\nLast cycle refill {}\nEach stock/capacity fraction is weighted by current demand. Effective members and their physical HQs count once; HQs consume only their own demand.",
        summary.stock_basis_points / 100,
        summary.stock_basis_points % 100,
        summary.units,
        summary.demand_per_cycle,
        summary.last_refill,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supply_inspector_is_absent_in_existing_scenarios() {
        let state = crate::simulation::SimulationResource::provisional();
        assert!(unit_text(state.state(), UnitId::new(1010), None).is_empty());
        assert!(formation_text(state.state(), FormationId::new(112), None).is_empty());
    }

    #[test]
    fn supply_inspector_reads_stock_and_unique_hq_demand_without_solver_work() {
        let mut state = crate::simulation::SimulationResource::provisional()
            .state()
            .clone();
        state
            .enable_supply(ech_sim::northern_italy_supply_config())
            .unwrap();
        let mut simulation = crate::simulation::SimulationResource::new(state);
        simulation.advance_one_tick();
        let before = simulation.state().clone();
        let work = simulation.state().supply_work_diagnostics();
        let text = unit_text(simulation.state(), UnitId::new(1010), None);
        assert!(text.contains("Supply stock 120/120"), "{text}");
        assert!(text.contains("scenario abstractions"), "{text}");
        assert!(text.contains("Demand 2 / 4 ticks"), "{text}");
        let text = formation_text(simulation.state(), FormationId::new(112), None);
        assert!(text.contains("demand weighted"), "{text}");
        assert!(
            text.contains("4 unique physical units; demand 7 / cycle"),
            "{text}"
        );
        assert_eq!(simulation.state(), &before);
        assert_eq!(simulation.state().supply_work_diagnostics(), work);
    }

    #[test]
    fn supply_inspector_filters_opposing_stock_sources_and_formation_refill() {
        let mut state = crate::simulation::SimulationResource::provisional()
            .state()
            .clone();
        state
            .enable_supply(ech_sim::northern_italy_supply_config())
            .unwrap();
        let before = state.clone();
        assert_eq!(
            unit_text(&state, UnitId::new(2010), Some(FactionId::SideA)),
            "Supply details unavailable for opposing units."
        );
        assert_eq!(
            formation_text(&state, FormationId::new(212), Some(FactionId::SideA)),
            "Supply details unavailable for opposing formations."
        );
        assert!(
            unit_text(&state, UnitId::new(1010), Some(FactionId::SideA))
                .contains("Last cycle: consumed 0, refill 0")
        );
        assert_eq!(state, before);
    }
}
