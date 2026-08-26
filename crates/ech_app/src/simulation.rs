use bevy::prelude::*;
use ech_core::{
    Elevation, MicroHexCoord, MicroHexTile, SyntheticMapConfig, generate_synthetic_map,
};
use ech_sim::{GameState, Unit, UnitId, build_provisional_scenario};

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
}

impl SimulationResource {
    fn provisional() -> Self {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration())
            .expect("the fixed radius-10 synthetic map is representable");
        let state = build_provisional_scenario(map)
            .expect("the provisional units have unique valid traversable placements");
        Self::new(state)
    }

    pub(crate) fn new(state: GameState) -> Self {
        let map_bounds = simulation_map_bounds(&state);
        Self { state, map_bounds }
    }

    pub(crate) const fn state(&self) -> &GameState {
        &self.state
    }

    pub(crate) fn tile(&self, coordinate: MicroHexCoord) -> Option<&MicroHexTile> {
        self.state.map().get(coordinate)
    }

    pub(crate) fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.state.unit(id)
    }

    pub(crate) const fn map_bounds(&self) -> Option<SimulationMapBounds> {
        self.map_bounds
    }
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
        app.insert_resource(SimulationResource::provisional());
    }
}
