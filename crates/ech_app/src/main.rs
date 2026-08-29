mod camera;
mod clock;
mod combat;
mod command_lines;
mod map_layout;
mod movement;
mod oob_panel;
mod operational_ui;
mod picking;
mod product;
mod reachability;
mod selection;
mod simulation;
mod terrain;
mod units;

use bevy::{
    DefaultPlugins,
    app::{App, PluginGroup},
    window::{Window, WindowPlugin},
};

fn main() {
    eprintln!(
        "Starting Project Echelon with ech_core {}.",
        ech_core::version()
    );

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: product::window_title().to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        }))
        .add_plugins((
            simulation::SimulationPlugin,
            clock::ClockPlugin,
            terrain::TerrainPlugin,
            camera::OperationalCameraPlugin,
            selection::MapSelectionPlugin,
            operational_ui::OperationalUiPlugin,
            oob_panel::OobPanelPlugin,
            movement::MovementPresentationPlugin,
            combat::CombatPresentationPlugin,
            units::UnitPresentationPlugin,
            reachability::ReachabilityPlugin,
            command_lines::CommandLinesPlugin,
        ))
        .run();
}
