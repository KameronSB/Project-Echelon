//! Opt-in native battle demo and repeatable presentation measurements.
//! All scenario preparation goes through ordinary commands and fixed ticks.
use std::{fmt::Write as _, path::PathBuf};

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{PresentMode, PrimaryWindow},
    winit::WinitSettings,
};
use ech_core::MicroHexCoord;
use ech_sim::{CombatId, CommandResult, GameCommand, GameState, UnitId};

use crate::{
    combat::{CombatOverlaySettings, CombatPanelState},
    simulation::SimulationResource,
};

const TARGET: MicroHexCoord = MicroHexCoord::new(1, 0);
const WARMUP: u32 = 120;
const SAMPLES: u32 = 300;
const COOLDOWN: u32 = 30;

pub(crate) struct BattleProbePlugin;

impl Plugin for BattleProbePlugin {
    fn build(&self, app: &mut App) {
        let oob_probe = std::env::var_os("ECH_OOB_PROBE").is_some();
        let profiling = oob_probe || std::env::var_os("ECH_BATTLE_PROBE").is_some();
        if !profiling && std::env::var_os("ECH_BATTLE_DEMO").is_none() {
            return;
        }
        let mut state = app.world().resource::<SimulationResource>().state().clone();
        let battle = match prepare_battle(&mut state) {
            Ok(battle) => battle,
            Err(reason) => {
                eprintln!("Project Echelon battle preparation failed: {reason}");
                return;
            }
        };
        let focus = state
            .unit(UnitId::new(2001))
            .and_then(|unit| crate::units::unit_world_position(unit, &state));
        let baseline = state.clone();
        app.insert_resource(SimulationResource::new(state));
        app.world_mut()
            .resource_mut::<crate::camera::CameraFocusRequest>()
            .0 = focus;
        app.world_mut()
            .resource_mut::<CombatPanelState>()
            .select(battle);
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .select_unit(UnitId::new(1001), ech_sim::FactionId::SideA, false);
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .set_selected(Some(MicroHexCoord::new(0, 0)));
        eprintln!(
            "Project Echelon battle demo ready: combat={battle}; target=(1,0); paused; Space resumes actual resolution"
        );
        if !profiling {
            return;
        }
        let output = PathBuf::from(if oob_probe {
            "target/oob-command-browser"
        } else {
            "target/first-playable-battle"
        });
        if let Err(error) = std::fs::create_dir_all(&output) {
            eprintln!("Project Echelon probe output unavailable: {error}");
            return;
        }
        app.insert_resource(WinitSettings::continuous())
            .insert_resource(Probe {
                battle,
                oob_probe,
                baseline,
                output,
                stage: 0,
                frame: 0,
                samples: Vec::with_capacity(SAMPLES as usize),
                csv: String::from("case,requested_width,requested_height,width,height,configured_ui_scale,ui_scale,zoom,overlay,inspector,frames,mean_ms,p50_ms,p95_ms,p99_ms,units,active_battles,ui_nodes,entities,tick\n"),
                finished: false,
            })
            .add_systems(Update, run_probe.after(crate::clock::AuthoritativeTick));
    }
}

/// Uses unchanged starting units, paths, capacity and combat rules. No winner is
/// selected: the renderer receives a genuine active local engagement.
fn prepare_battle(state: &mut GameState) -> Result<CombatId, String> {
    let destinations = [
        (1001, MicroHexCoord::new(0, 0)),
        (1002, MicroHexCoord::new(0, 0)),
        (1003, MicroHexCoord::new(0, 0)),
        (1004, MicroHexCoord::new(0, 0)),
        (2001, TARGET),
        (2002, TARGET),
    ];
    for (id, destination) in destinations {
        let result = state.apply_command(&GameCommand::IssueAdvanceTo {
            unit_id: UnitId::new(id),
            destination,
            append: false,
        });
        if !matches!(result, CommandResult::DestinationIntentSet { .. }) {
            return Err(format!("staging unit {id}: {result:?}"));
        }
    }
    for _ in 0..600 {
        if destinations.iter().all(|(id, destination)| {
            state
                .unit(UnitId::new(*id))
                .is_some_and(|unit| unit.position() == *destination)
        }) {
            break;
        }
        state.advance_one_tick();
    }
    if !destinations.iter().all(|(id, destination)| {
        state
            .unit(UnitId::new(*id))
            .is_some_and(|unit| unit.position() == *destination)
    }) {
        return Err(format!(
            "staging did not converge: {:?}",
            destinations.map(|(id, _)| (id, state.unit(UnitId::new(id)).map(|u| u.position())))
        ));
    }
    let result = state.apply_command(&GameCommand::IssueAttackOrder {
        attacker_ids: [1001, 1002, 1003, 1004].map(UnitId::new).to_vec(),
        target: TARGET,
    });
    let combat = state
        .active_combat_at(TARGET)
        .ok_or_else(|| format!("attack failed: {result:?}"))?;
    state.advance_ticks(4);
    state
        .validate_combat_indexes()
        .map_err(|error| format!("combat indexes: {error:?}"))?;
    Ok(combat)
}

#[derive(Resource)]
struct Probe {
    battle: CombatId,
    oob_probe: bool,
    baseline: GameState,
    output: PathBuf,
    stage: usize,
    frame: u32,
    samples: Vec<f64>,
    csv: String,
    finished: bool,
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    width: u32,
    height: u32,
    scale: f32,
    zoom: f32,
    overlay: bool,
    inspector: bool,
}

const CASES: [Case; 6] = [
    Case {
        name: "01-overlay-off",
        width: 1920,
        height: 1080,
        scale: 1.0,
        zoom: 0.7,
        overlay: false,
        inspector: false,
    },
    Case {
        name: "02-overlay-on",
        width: 1920,
        height: 1080,
        scale: 1.0,
        zoom: 0.7,
        overlay: true,
        inspector: false,
    },
    Case {
        name: "03-inspector-open",
        width: 1920,
        height: 1080,
        scale: 1.0,
        zoom: 0.7,
        overlay: true,
        inspector: true,
    },
    Case {
        name: "04-1366",
        width: 1366,
        height: 768,
        scale: 1.0,
        zoom: 0.7,
        overlay: true,
        inspector: true,
    },
    Case {
        name: "05-1366-scale125",
        width: 1366,
        height: 768,
        scale: 1.25,
        zoom: 0.7,
        overlay: true,
        inspector: true,
    },
    Case {
        name: "06-wide",
        width: 1920,
        height: 1080,
        scale: 1.0,
        zoom: 1.8,
        overlay: true,
        inspector: true,
    },
];

#[allow(clippy::too_many_arguments)]
fn run_probe(
    mut commands: Commands,
    mut probe: ResMut<Probe>,
    time: Res<Time<Real>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    mut theme: ResMut<crate::ui_theme::OperationalUiTheme>,
    mut projections: Query<&mut Projection, With<Camera3d>>,
    mut overlay: ResMut<CombatOverlaySettings>,
    mut panel: ResMut<CombatPanelState>,
    simulation: Res<SimulationResource>,
    nodes: Query<(), With<Node>>,
    entities: Query<Entity>,
    mut exit: MessageWriter<AppExit>,
    mut browser: ResMut<crate::oob_panel::OobPanelState>,
    browser_diagnostics: crate::oob_panel::BrowserDiagnostics,
) {
    if probe.finished {
        return;
    }
    let Some(mut case) = CASES.get(probe.stage).copied() else {
        let unchanged = simulation.state() == &probe.baseline;
        eprintln!("Project Echelon frozen battle authoritative equality: {unchanged}");
        eprintln!(
            "Project Echelon frozen work: {:?}",
            simulation.state().work_diagnostics()
        );
        let result = std::fs::write(probe.output.join("frame-times.csv"), &probe.csv);
        if let Err(error) = result {
            eprintln!("Project Echelon probe CSV failed: {error}");
        }
        if probe.oob_probe {
            eprintln!(
                "Project Echelon browser (entries, visible rows, structure builds, summary batches): {:?}",
                browser_diagnostics.counts()
            );
        }
        probe.finished = true;
        exit.write(if unchanged {
            AppExit::Success
        } else {
            AppExit::error()
        });
        return;
    };
    if probe.oob_probe {
        case.name = [
            "01-browser",
            "02-search",
            "03-empty",
            "04-1366",
            "05-1366-scale125",
            "06-debug",
        ][probe.stage];
        case.overlay = true;
        case.inspector = true;
        case.zoom = 0.7;
    }
    if probe.frame == 0 {
        if probe.oob_probe {
            browser.configure_probe(probe.stage);
        }
        if let Ok(mut window) = windows.single_mut() {
            window.present_mode = PresentMode::AutoNoVsync;
            window.resolution.set_scale_factor_override(Some(1.0));
            window.resolution.set(case.width as f32, case.height as f32);
            if probe.oob_probe {
                window.set_physical_cursor_position(if probe.stage == 5 {
                    Some(bevy::math::DVec2::new(120.0, 200.0))
                } else {
                    None
                });
            }
        }
        theme.configured_scale = case.scale;
        for mut projection in &mut projections {
            if let Projection::Orthographic(projection) = &mut *projection {
                projection.scale = case.zoom;
            }
        }
        overlay.enabled = case.overlay;
        if case.inspector {
            panel.select(probe.battle);
        } else {
            panel.close();
        }
        probe.samples.clear();
        eprintln!(
            "Project Echelon probe {}: {}x{}, UI {}, zoom {}, warmup={WARMUP}, samples={SAMPLES}, dense stack=4",
            case.name, case.width, case.height, case.scale, case.zoom
        );
    }
    probe.frame += 1;
    if probe.frame > WARMUP && probe.frame <= WARMUP + SAMPLES {
        probe.samples.push(time.delta_secs_f64() * 1000.0);
    }
    if probe.frame == WARMUP + SAMPLES {
        let mut sorted = probe.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
        let percentile = |percent: usize| sorted[((sorted.len() - 1) * percent) / 100];
        let (width, height) = windows
            .single()
            .map_or((0.0, 0.0), |window| (window.width(), window.height()));
        let line = format!(
            "{},{},{},{},{},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{},{},{},{},{}\n",
            case.name,
            case.width,
            case.height,
            width,
            height,
            case.scale,
            ui_scale.0,
            case.zoom,
            case.overlay,
            case.inspector,
            sorted.len(),
            mean,
            percentile(50),
            percentile(95),
            percentile(99),
            simulation.state().units().len(),
            simulation
                .state()
                .combats()
                .filter(|c| c.status() == ech_sim::CombatStatus::Active)
                .count(),
            nodes.iter().count(),
            entities.iter().count(),
            simulation.clock().elapsed().value()
        );
        eprintln!("Project Echelon frame result: {}", line.trim());
        let _ = write!(probe.csv, "{line}");
        let path = probe.output.join(format!("{}.ppm", case.name));
        commands.spawn(Screenshot::primary_window()).observe(
            move |event: On<ScreenshotCaptured>| {
                if let Ok(image) = event.image.clone().try_into_dynamic() {
                    let rgb = image.to_rgb8();
                    let mut bytes =
                        format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
                    bytes.extend_from_slice(rgb.as_raw());
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("Project Echelon battle capture failed: {error}");
                    }
                }
            },
        );
    }
    if probe.frame >= WARMUP + SAMPLES + COOLDOWN {
        probe.stage += 1;
        probe.frame = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_battle_demo_stages_real_units_without_rewriting_scenario_membership() {
        let mut state = SimulationResource::provisional().state().clone();
        let oob = state.oob().definition().clone();
        let combat = prepare_battle(&mut state).unwrap();
        assert_eq!(state.oob().definition(), &oob);
        assert_eq!(state.combat(combat).unwrap().active_attackers().count(), 4);
        assert_eq!(state.combat(combat).unwrap().active_defenders().count(), 2);
        assert_eq!(state.occupants_at(MicroHexCoord::new(0, 0)).len(), 4);
        assert_eq!(state.validate_combat_indexes(), Ok(()));
        assert!(
            state.unit(UnitId::new(1001)).unwrap().organisation()
                < state
                    .unit(UnitId::new(1001))
                    .unwrap()
                    .maximum_organisation()
        );
    }
}
