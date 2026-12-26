mod artillery_ui;
mod battle_groups;
mod battle_probe;
mod camera;
mod clock;
mod combat;
mod command_cards;
mod command_lines;
mod command_tray;
mod context_help;
mod control_presentation;
mod counter_access;
mod counter_style;
mod counter_ui_probe;
mod defensive;
mod defensive_encounter_probe;
mod designer;
mod diagnostics;
mod formation_overview_ui;
mod frontline;
mod frontline_objective;
mod generated_mesh;
mod geographic_labels;
mod geographic_probe;
mod hierarchy_input;
mod hud;
mod hud_probe;
mod industry;
mod macro_overview_probe;
mod macro_overview_ui;
mod macro_units;
mod map_layout;
mod military;
mod movement;
mod offensive;
mod oob_panel;
mod operational_ui;
mod overview;
mod personnel_ui;
mod picking;
mod playable_encounter;
mod playable_encounter_probe;
#[cfg(debug_assertions)]
mod presentation_probe;
#[cfg(test)]
mod presentation_regression;
mod product;
mod reachability;
mod readiness;
mod relocation;
mod river_probe;
mod rivers;
mod save_files;
mod save_load;
mod scenario_catalogue;
mod selection;
mod session;
mod simulation;
mod strategic_resources;
mod strength;
mod supply;
mod supply_probe;
mod supply_view;
mod terrain;
mod timing_capture;
mod toolbar;
mod ui_button;
mod ui_clipping;
mod ui_theme;
mod units;
#[cfg(test)]
mod ux_measurements;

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
        .add_plugins(session::SessionPlugin)
        .add_plugins(save_load::SaveLoadPlugin)
        .add_plugins(hud::PlayerHudPlugin)
        .add_plugins(personnel_ui::PersonnelCommandUiPlugin)
        .add_plugins(hud_probe::HudProbePlugin)
        .add_plugins(river_probe::RiverProbePlugin)
        .add_plugins(supply_probe::SupplyProbePlugin)
        .add_plugins(supply_view::SupplyViewPlugin)
        .add_plugins(supply_view::SupplyViewProbePlugin)
        .add_plugins((
            ui_button::UiButtonAccessibilityPlugin,
            context_help::HelpPlugin,
            #[cfg(debug_assertions)]
            presentation_probe::ZoomProbe,
        ))
        .add_plugins((
            simulation::SimulationPlugin,
            ui_theme::OperationalUiThemePlugin,
            clock::ClockPlugin,
            terrain::TerrainPlugin,
            control_presentation::TerritorialControlPresentationPlugin,
            camera::OperationalCameraPlugin,
            selection::MapSelectionPlugin,
            operational_ui::OperationalUiPlugin,
            toolbar::ContextualToolbarPlugin,
            oob_panel::OobPanelPlugin,
            movement::MovementPresentationPlugin,
            combat::CombatPresentationPlugin,
            units::UnitPresentationPlugin,
            reachability::ReachabilityPlugin,
            command_lines::CommandLinesPlugin,
        ))
        .add_plugins(artillery_ui::ArtilleryUiPlugin)
        .add_plugins(designer::DesignerPlugin)
        .add_plugins(industry::IndustryPlugin)
        .add_plugins(command_cards::CorpsCommandCardsPlugin)
        .add_plugins(command_tray::CommandTrayPlugin)
        .add_plugins(relocation::RelocationPlugin)
        .add_plugins(battle_groups::BattleGroupsPlugin)
        .add_plugins(counter_style::CounterStylePlugin)
        .add_plugins(counter_ui_probe::CounterUiProbePlugin)
        .add_plugins(macro_overview_ui::MacroOverviewUiPlugin)
        .add_plugins(formation_overview_ui::FormationOverviewUiPlugin)
        .add_plugins(counter_access::CounterAccessPlugin)
        .add_plugins(geographic_labels::GeographicLabelsPlugin)
        .add_plugins(geographic_probe::GeographicProbePlugin)
        .add_plugins(macro_overview_probe::MacroOverviewProbePlugin)
        .add_plugins(frontline::FrontLinePresentationPlugin)
        .add_plugins(offensive::OffensivePresentationPlugin)
        .add_plugins(frontline_objective::FrontLineObjectivePlugin)
        .add_plugins(defensive::DefensivePresentationPlugin)
        .add_plugins(defensive_encounter_probe::DefensiveEncounterProbePlugin)
        .add_plugins(playable_encounter::PlayableEncounterPlugin)
        .add_plugins(diagnostics::WorkDiagnosticsPlugin)
        .add_plugins(battle_probe::BattleProbePlugin)
        .add_plugins(timing_capture::TimingCapturePlugin)
        .run();
}
