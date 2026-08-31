use std::collections::BTreeSet;

use bevy::prelude::*;
use ech_core::{
    Elevation, MicroHexCoord, MicroHexTile, SyntheticMapConfig, generate_synthetic_map,
};
use ech_sim::{
    CommandResult, ContactFrictionRule, FactionId, GameCommand, GameState, MovementOrder, SimClock,
    TickOutcome, Unit, UnitId, build_provisional_scenario,
};

/// Cached presentation bounds derived from the authoritative map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SimulationMapBounds {
    pub(crate) minimum_q: i32,
    pub(crate) maximum_q: i32,
    pub(crate) minimum_r: i32,
    pub(crate) maximum_r: i32,
    pub(crate) minimum_elevation: Elevation,
    pub(crate) maximum_elevation: Elevation,
}

/// Bevy resource wrapper around the pure-Rust authoritative simulation.
#[derive(Resource)]
pub(crate) struct SimulationResource {
    state: GameState,
    map_bounds: Option<SimulationMapBounds>,
    /// Monotonically increasing version bumped whenever authoritative structure
    /// changes (units move, orders change status, commands accepted/rejected).
    /// Presentation systems key their rebuilds on this to avoid per-frame work.
    structure_version: u64,
    /// Changes only when authoritative OOB content changes. Runtime OOB edits
    /// are deferred, but the separate version keeps panel rebuilds decoupled
    /// from movement and clock updates.
    oob_version: u64,
}

impl SimulationResource {
    pub(crate) fn provisional() -> Self {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration())
            .expect("the fixed radius-10 synthetic map is representable");
        let state = build_provisional_scenario(map)
            .expect("the provisional units have unique valid traversable placements");
        Self::new(state)
    }

    pub(crate) fn new(state: GameState) -> Self {
        let map_bounds = simulation_map_bounds(&state);
        Self {
            state,
            map_bounds,
            structure_version: 0,
            oob_version: 0,
        }
    }

    pub(crate) const fn state(&self) -> &GameState {
        &self.state
    }

    /// Returns the authoritative simulation clock.
    #[must_use]
    pub(crate) const fn clock(&self) -> &SimClock {
        self.state.clock()
    }

    /// Advances authoritative simulation time by exactly one tick. Returns
    /// `true` when any unit moved or any order changed status, so presentation
    /// can refresh only when authoritative structure changed.
    pub(crate) fn advance_one_tick(&mut self) -> TickOutcome {
        let outcome = self.state.advance_one_tick_detailed();
        if outcome.has_unit_changes() {
            self.structure_version = self.structure_version.saturating_add(1);
        }
        outcome
    }

    /// Applies an authoritative command and returns its deterministic result.
    /// Bumps `structure_version` when the command changes authoritative state.
    pub(crate) fn apply_command(&mut self, command: &GameCommand) -> CommandResult {
        let result = self.state.apply_command(command);
        match &result {
            CommandResult::MovementPlanReplaced { .. }
            | CommandResult::MovementWaypointAppended { .. }
            | CommandResult::MovementPlanCleared { .. }
            | CommandResult::GroupAreaMove(_)
            | CommandResult::AttackOrder(_)
            | CommandResult::CombatCancelled { .. }
            | CommandResult::FrontLineOrder(_) => {
                self.structure_version = self.structure_version.saturating_add(1);
            }
            _ => {}
        }
        result
    }

    pub(crate) fn tile(&self, coordinate: MicroHexCoord) -> Option<&MicroHexTile> {
        self.state.map().get(coordinate)
    }

    pub(crate) fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.state.unit(id)
    }

    pub(crate) fn order(&self, id: UnitId) -> Option<&MovementOrder> {
        self.state.order(id)
    }

    #[allow(dead_code)]
    pub(crate) fn has_hostile_adjacent(&self, faction: FactionId, coord: MicroHexCoord) -> bool {
        self.state.has_hostile_adjacent(faction, coord)
    }

    #[allow(dead_code)]
    pub(crate) const fn contact_friction(&self) -> ContactFrictionRule {
        self.state.contact_friction()
    }

    pub(crate) const fn structure_version(&self) -> u64 {
        self.structure_version
    }

    pub(crate) const fn oob_version(&self) -> u64 {
        self.oob_version
    }

    pub(crate) const fn map_bounds(&self) -> Option<SimulationMapBounds> {
        self.map_bounds
    }
}

/// Client-local change set used to invalidate presentation caches once per frame.
#[derive(Resource, Default)]
pub(crate) struct PresentationInvalidations {
    changed_units: BTreeSet<UnitId>,
}

impl PresentationInvalidations {
    pub(crate) fn mark_unit(&mut self, id: UnitId) {
        self.changed_units.insert(id);
    }

    pub(crate) fn mark_units(&mut self, ids: &[UnitId]) {
        self.changed_units.extend(ids.iter().copied());
    }

    pub(crate) const fn changed_units(&self) -> &BTreeSet<UnitId> {
        &self.changed_units
    }
}

fn clear_presentation_invalidations(mut invalidations: ResMut<PresentationInvalidations>) {
    invalidations.changed_units.clear();
}

/// Ordered queue of authoritative commands awaiting application at the next
/// deterministic boundary. Drained and applied in insertion order before the
/// simulation clock advances each frame.
#[derive(Resource, Default)]
pub(crate) struct CommandQueue {
    commands: Vec<GameCommand>,
}

impl CommandQueue {
    pub(crate) fn push(&mut self, command: GameCommand) {
        self.commands.push(command);
    }

    pub(crate) fn drain(&mut self) -> Vec<GameCommand> {
        std::mem::take(&mut self.commands)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// Latest command outcome relevant to the selected unit, for display.
#[derive(Resource, Default, Clone, Debug)]
pub(crate) struct CommandOutcome {
    pub(crate) result: Option<CommandResult>,
}

fn simulation_map_bounds(state: &GameState) -> Option<SimulationMapBounds> {
    let mut tiles = state.map().iter();
    let first = *tiles.next()?;
    let first_coordinate = first.coordinate();
    let mut bounds = SimulationMapBounds {
        minimum_q: first_coordinate.q(),
        maximum_q: first_coordinate.q(),
        minimum_r: first_coordinate.r(),
        maximum_r: first_coordinate.r(),
        minimum_elevation: first.elevation(),
        maximum_elevation: first.elevation(),
    };

    for tile in tiles {
        let coordinate = tile.coordinate();
        bounds.minimum_q = bounds.minimum_q.min(coordinate.q());
        bounds.maximum_q = bounds.maximum_q.max(coordinate.q());
        bounds.minimum_r = bounds.minimum_r.min(coordinate.r());
        bounds.maximum_r = bounds.maximum_r.max(coordinate.r());
        bounds.minimum_elevation = bounds.minimum_elevation.min(tile.elevation());
        bounds.maximum_elevation = bounds.maximum_elevation.max(tile.elevation());
    }

    Some(bounds)
}

pub(crate) struct SimulationPlugin;

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SimulationResource::provisional())
            .init_resource::<CommandQueue>()
            .init_resource::<CommandOutcome>()
            .init_resource::<PresentationInvalidations>()
            .add_systems(First, clear_presentation_invalidations);
    }
}

#[cfg(test)]
mod tests {
    use super::SimulationResource;

    #[test]
    fn playable_startup_does_not_install_hidden_demonstration_frontlines() {
        let simulation = SimulationResource::provisional();

        assert_eq!(simulation.state().front_line_orders().count(), 0);
    }
}
