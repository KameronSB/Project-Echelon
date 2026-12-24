//! Optional final 180 frames of the release render probe. Retain 900 frames
//! and 368 ticks overall. The ordinary V2 comparison never enables this.
use super::scale;
use crate::simulation::SimulationResource;
use bevy::prelude::*;

#[path = "../../../ech_sim/examples/support/rail_fixture.rs"]
pub(super) mod fixture;

pub(super) fn enabled() -> bool {
    std::env::var("ECH_RAIL_SCALE").as_deref() == Ok("1")
}

/// Runs in Last. Events configure the next measured frame. Return true when
/// setup itself should be timed separately from the update and tick costs.
pub(super) fn exercise(world: &mut World, next: usize) -> Result<bool, String> {
    match next - 720 {
        0 => {
            scale::camera(world, 0.85);
            let mut sim = world.resource_mut::<SimulationResource>();
            let count = sim.state().units().len();
            fixture::dispatch(count, |_, cmd| sim.apply_player_command(cmd))?;
            scale::pause(world, false);
            Ok(true)
        }
        fixture::CLOSE => {
            let mut sim = world.resource_mut::<SimulationResource>();
            fixture::switch(sim.rail_probe_state_mut(), false)?;
            let count = sim.state().units().len();
            fixture::attack(count, |_, cmd| sim.apply_player_command(cmd))?;
            Ok(true)
        }
        fixture::REOPEN => {
            fixture::switch(
                world
                    .resource_mut::<SimulationResource>()
                    .rail_probe_state_mut(),
                true,
            )?;
            Ok(true)
        }
        fixture::WINDOW => {
            scale::pause(world, true);
            Ok(false)
        }
        180.. => {
            world.write_message(AppExit::Success);
            Ok(false)
        }
        _ => Ok(false),
    }
}
