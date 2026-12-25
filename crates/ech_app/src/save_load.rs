//! Normal-player persistence controls. Workers own one frozen snapshot or one
//! isolated candidate; neither can access the live Bevy world.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};

use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
};
use ech_sim::{FrozenSimulation, SaveMetadata, SavedObjectiveDemo};

use crate::{
    save_files::{self, SaveEntry},
    session::{self, Scenario},
    simulation::{ObjectiveDemoContext, SimulationResource},
};

const PAGE_SIZE: usize = 6;
const MAX_NAME: usize = 48;

pub(crate) struct SaveLoadPlugin;
pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use Action::*;
    let action = target.get::<Action>()?;
    Some(tip(
        match action {
            Save => "Write a new saved game under the displayed name.",
            Overwrite => {
                "Replace the selected saved game. Choose Back to preserve the previous snapshot."
            }
            Select(_) => "Inspect the scenario, date and compatibility of this saved game.",
            Load => {
                "Load the selected game paused. Save unsaved progress before replacing the current session."
            }
            Previous | Next => "Browse another page of saved games.",
            Back => "Return without confirming the pending file operation.",
            Close => "Close the saved games panel and keep the current session.",
        },
        match action {
            Previous | Next => {
                "There are no more saves in this direction. Try the other page control."
            }
            Save => {
                "Start a game and enter a valid save name. Wait for any current write to finish."
            }
            _ => "Select a compatible saved game and wait for file operations to finish.",
        },
    ))
}

impl Plugin for SaveLoadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveLoad>()
            .add_systems(
                PreUpdate,
                interact
                    .after(session::interact)
                    .before(crate::clock::AuthoritativeFrameBoundary),
            )
            .add_systems(
                PreUpdate,
                edit_name
                    .after(interact)
                    .before(crate::clock::AuthoritativeFrameBoundary),
            )
            .add_systems(
                PreUpdate,
                capture_requested.after(crate::clock::AuthoritativeFrameBoundary),
            )
            .add_systems(Last, poll_job.before(session::transition))
            .add_systems(Last, rebuild_ui.after(session::transition).after(poll_job))
            .add_systems(
                Update,
                (button_surfaces, scroll_dialog)
                    .run_if(|saves: Res<SaveLoad>| saves.blocks_gameplay()),
            );
        if let Some(mode) = std::env::var_os("ECH_SAVE_LOAD_PROBE") {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .insert_resource(NativeProbe {
                    mode: mode.to_string_lossy().into_owned(),
                    frame: 0,
                    phase: 0,
                    checkpoint: None,
                })
                .add_systems(
                    Last,
                    native_probe
                        .after(rebuild_ui)
                        .in_set(crate::timing_capture::ProbeFrameComplete),
                );
        }
    }
}

#[derive(Resource)]
struct NativeProbe {
    mode: String,
    frame: u32,
    phase: u8,
    checkpoint: Option<ech_sim::GameState>,
}

fn probe_directory() -> PathBuf {
    std::env::var_os("ECH_SAVE_LOAD_EVIDENCE_DIRECTORY")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/save-load-v1/native"))
}
fn probe_name() -> String {
    std::env::var("ECH_SAVE_LOAD_PROBE_NAME").unwrap_or_else(|_| "Native Continuation".into())
}

fn probe_click(world: &mut World, predicate: impl Fn(Action) -> bool) {
    let button = world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| predicate(*action).then_some(entity))
        .expect("native persistence probe has the rendered normal-player control");
    assert!(
        crate::hud_probe::rendered_entity(world, button),
        "native persistence action must be fully rendered before activation"
    );
    world.entity_mut(button).insert(Interaction::Pressed);
    interact(world);
    if let Ok(mut button) = world.get_entity_mut(button) {
        button.insert(Interaction::None);
    }
}

/// Opt-in native framework evidence reuses the rendered production save flow.
pub(crate) fn probe_enter_save_name(world: &mut World, name: &str) {
    assert!(name.len() <= MAX_NAME, "bounded native evidence save name");
    let mut saves = world.resource_mut::<SaveLoad>();
    saves.name = name.to_owned();
    saves.dirty = true;
}

pub(crate) fn probe_submit_save(world: &mut World) {
    let overwrite = matches!(world.resource::<SaveLoad>().dialog, Dialog::Overwrite(_));
    probe_click(world, |action| {
        if overwrite {
            matches!(action, Action::Overwrite)
        } else {
            matches!(action, Action::Save)
        }
    });
}

pub(crate) fn probe_assert_save_rendered(world: &mut World) {
    let button = world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| matches!(action, Action::Save).then_some(entity))
        .expect("normal save dialog control");
    assert!(
        crate::hud_probe::rendered_entity(world, button),
        "visible save dialog control"
    );
}

pub(crate) fn probe_assert_notice_rendered(world: &mut World) {
    assert!(matches!(
        world.resource::<SaveLoad>().dialog,
        Dialog::Notice
    ));
    let button = world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| matches!(action, Action::Close).then_some(entity))
        .expect("normal notice close control");
    assert!(
        crate::hud_probe::rendered_entity(world, button),
        "visible notice close control"
    );
}

pub(crate) fn probe_saved_notice(world: &World) -> bool {
    let saves = world.resource::<SaveLoad>();
    matches!(saves.dialog, Dialog::Notice) && saves.message.starts_with("Saved ")
}

pub(crate) fn named_load_button(world: &mut World, name: &str) -> Option<Entity> {
    let index = world
        .resource::<SaveLoad>()
        .entries
        .iter()
        .position(|e| e.name == name && e.error.is_none())?;
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(id, a)| matches!(a,Action::Select(i) if *i==index).then_some(id))
}

pub(crate) fn probe_select_named_load(world: &mut World, name: &str) -> bool {
    let index = world
        .resource::<SaveLoad>()
        .entries
        .iter()
        .position(|entry| entry.name == name && entry.error.is_none());
    let Some(index) = index else {
        return false;
    };
    probe_click(
        world,
        |action| matches!(action, Action::Select(candidate) if candidate == index),
    );
    true
}

pub(crate) fn probe_submit_load(world: &mut World) {
    probe_click(world, |action| matches!(action, Action::Load));
}

pub(crate) fn probe_loaded_notice(world: &World) -> bool {
    let saves = world.resource::<SaveLoad>();
    matches!(saves.dialog, Dialog::Notice) && saves.message.starts_with("Loaded ")
}

pub(crate) fn probe_close_notice(world: &mut World) {
    assert!(matches!(
        world.resource::<SaveLoad>().dialog,
        Dialog::Notice
    ));
    probe_click(world, |action| matches!(action, Action::Close));
}

fn probe_session_button(world: &mut World, save: bool) {
    let expected = session::persistence_button(world, save)
        .expect("normal-player session Save Game / Load Game action");
    let entity =
        crate::hud_probe::rendered_button(world, if save { "Save Game" } else { "Load Game" })
            .expect("fully visible normal-player session Save Game / Load Game control");
    assert_eq!(entity, expected);
    world.entity_mut(entity).insert(Interaction::Pressed);
    session::interact(world);
    if let Ok(mut button) = world.get_entity_mut(entity) {
        button.insert(Interaction::None);
    }
}

fn probe_clock(world: &mut World, action: crate::clock::ClockButtonAction) {
    use bevy::ecs::system::RunSystemOnce;
    let entity = world
        .query::<(Entity, &crate::clock::ClockButtonAction)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))
        .expect("rendered clock control");
    world.entity_mut(entity).insert(Interaction::Pressed);
    world
        .run_system_once(crate::clock::handle_clock_click)
        .expect("production clock button handler");
    if let Ok(mut button) = world.get_entity_mut(entity) {
        button.insert(Interaction::None);
    }
}

fn probe_capture(world: &mut World, label: &str) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    let directory = probe_directory();
    std::fs::create_dir_all(&directory).expect("native evidence directory");
    let path = directory.join(format!("{label}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("renderer image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            std::fs::write(&path, bytes).expect("native renderer evidence");
        });
}

/// Opt-in evidence uses rendered production buttons and the normal clock driver;
/// it is separate from the always-available normal-player Save/Load workflow.
fn native_probe(world: &mut World) {
    world.resource_mut::<NativeProbe>().frame += 1;
    let (mode, frame, phase) = {
        let probe = world.resource::<NativeProbe>();
        (probe.mode.clone(), probe.frame, probe.phase)
    };
    assert!(frame < 20_000, "native persistence probe timed out");
    let dialog = world.resource::<SaveLoad>().dialog.clone();
    if mode == "save" {
        match phase {
            0 if frame >= 180 && session::active_scenario(world).is_some() => {
                probe_clock(
                    world,
                    crate::clock::ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Five),
                );
                probe_clock(world, crate::clock::ClockButtonAction::PauseToggle);
                world.resource_mut::<NativeProbe>().phase = 1;
            }
            1 if if session::active_scenario(world) == Some(Scenario::ItalyV3Playable) {
                world
                    .resource::<SimulationResource>()
                    .state()
                    .combats()
                    .any(|combat| combat.status() == ech_sim::CombatStatus::Active)
            } else {
                world
                    .resource::<SimulationResource>()
                    .clock()
                    .elapsed()
                    .value()
                    >= 50
            } =>
            {
                if matches!(
                    session::active_scenario(world),
                    Some(Scenario::ItalyV3Playable | Scenario::ItalyEncounter)
                ) {
                    // Keep the reference encounters running at a reproducible,
                    // nonterminal point while the Save dialog lays out.
                    probe_clock(world, crate::clock::ClockButtonAction::PauseToggle);
                }
                assert!(
                    crate::hud_probe::click_hud_button(world, "Menu"),
                    "visible HUD Menu"
                );
                world.resource_mut::<NativeProbe>().phase = 8;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            8 if frame >= 20 => {
                probe_session_button(world, true);
                world.resource_mut::<SaveLoad>().name = probe_name();
                world.resource_mut::<SaveLoad>().dirty = true;
                world.resource_mut::<NativeProbe>().phase = 2;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            2 if frame >= 20 => {
                let checkpoint = world.resource::<SimulationResource>().state().clone();
                if session::active_scenario(world) == Some(Scenario::ItalyV3Playable) {
                    assert!(
                        checkpoint
                            .combats()
                            .any(|combat| { combat.status() == ech_sim::CombatStatus::Active }),
                        "V3 native save is taken during ordinary combat"
                    );
                }
                world.resource_mut::<NativeProbe>().checkpoint = Some(checkpoint);
                probe_capture(world, "01-save-dialog");
                probe_click(world, |action| matches!(action, Action::Save));
                world.resource_mut::<NativeProbe>().phase = 3;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            3 if frame >= 20 && matches!(dialog, Dialog::Overwrite(_)) => {
                probe_capture(world, "07-overwrite-confirmation");
                probe_click(world, |action| matches!(action, Action::Overwrite));
            }
            3 if matches!(dialog, Dialog::Notice) => {
                assert!(
                    world.resource::<SaveLoad>().message.starts_with("Saved "),
                    "{}",
                    world.resource::<SaveLoad>().message
                );
                let checkpoint = world
                    .resource::<NativeProbe>()
                    .checkpoint
                    .as_ref()
                    .expect("saved boundary");
                assert_eq!(world.resource::<SimulationResource>().state(), checkpoint);
                let digest = FrozenSimulation::capture(checkpoint)
                    .expect("valid native checkpoint")
                    .canonical_digest()
                    .expect("canonical digest");
                std::fs::write(
                    probe_directory().join("checkpoint.txt"),
                    format!("{}\n{}\n", checkpoint.clock().elapsed().value(), digest),
                )
                .expect("cross-process checkpoint evidence");
                let identity = world
                    .resource::<SaveLoad>()
                    .identity
                    .as_ref()
                    .expect("native scenario identity")
                    .as_ref()
                    .expect("valid identity");
                std::fs::write(
                    probe_directory().join("save-identity.txt"),
                    format!(
                        "scenario={}\nmap_fingerprint={}\ncontent_fingerprint={}\n",
                        identity.scenario.slug(),
                        identity.map_fingerprint,
                        identity.content_fingerprint
                    ),
                )
                .expect("native immutable scenario identity evidence");
                world.resource_mut::<NativeProbe>().phase = 4;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            4 if frame == 20 => probe_capture(world, "02-save-complete"),
            4 if frame >= 90 => {
                eprintln!(
                    "Project Echelon native Save/Load SAVE process PASS: disk save completed, exact saved boundary, process exit follows."
                );
                world.write_message(bevy::app::AppExit::Success);
            }
            _ => {}
        }
    } else if mode == "load" {
        match phase {
            0 if frame >= 180 => {
                assert!(
                    session::active_scenario(world).is_none(),
                    "load process starts in the normal main menu"
                );
                probe_capture(world, "03-new-process-menu");
                probe_session_button(world, false);
                world.resource_mut::<NativeProbe>().phase = 1;
            }
            1 if matches!(dialog, Dialog::Load) => {
                world.resource_mut::<NativeProbe>().phase = 7;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            7 if frame >= 20 && matches!(dialog, Dialog::Load) => {
                let index = world
                    .resource::<SaveLoad>()
                    .entries
                    .iter()
                    .position(|entry| entry.name == probe_name())
                    .expect("disk save listed after process restart");
                probe_click(
                    world,
                    |action| matches!(action, Action::Select(candidate) if candidate == index),
                );
                world.resource_mut::<NativeProbe>().phase = 2;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            2 if frame >= 20 && matches!(dialog, Dialog::ConfirmLoad(_)) => {
                probe_capture(world, "04-load-confirmation");
                probe_click(world, |action| matches!(action, Action::Load));
                world.resource_mut::<NativeProbe>().phase = 3;
            }
            3 if matches!(dialog, Dialog::Notice) => {
                assert!(
                    world.resource::<SaveLoad>().message.starts_with("Loaded "),
                    "{}",
                    world.resource::<SaveLoad>().message
                );
                let evidence = std::fs::read_to_string(probe_directory().join("checkpoint.txt"))
                    .expect("prior process checkpoint");
                let mut lines = evidence.lines();
                let tick = lines
                    .next()
                    .expect("checkpoint tick")
                    .parse::<u64>()
                    .expect("tick integer");
                let digest = lines.next().expect("checkpoint digest");
                let state = world.resource::<SimulationResource>().state().clone();
                assert_eq!(state.clock().elapsed().value(), tick);
                assert_eq!(
                    FrozenSimulation::capture(&state)
                        .expect("loaded state valid")
                        .canonical_digest()
                        .expect("loaded digest"),
                    digest
                );
                assert!(world.resource::<crate::clock::ClockControl>().is_paused());
                assert!(
                    world
                        .resource::<crate::simulation::CommandQueue>()
                        .is_empty()
                );
                world.resource_mut::<NativeProbe>().checkpoint = Some(state);
                world.resource_mut::<NativeProbe>().phase = 4;
                world.resource_mut::<NativeProbe>().frame = 0;
            }
            4 if frame == 20 => probe_capture(world, "05-restored-paused"),
            4 if frame >= 90 => {
                probe_click(world, |action| matches!(action, Action::Close));
                if session::active_scenario(world) == Some(Scenario::ItalyEncounter) {
                    let mut probe = world.resource_mut::<NativeProbe>();
                    probe.phase = 9;
                    probe.frame = 0;
                } else {
                    probe_clock(world, crate::clock::ClockButtonAction::PauseToggle);
                    world.resource_mut::<NativeProbe>().phase = 5;
                }
            }
            9 if frame == 20 => {
                let label = world
                    .query::<&Text>()
                    .iter(world)
                    .find(|text| text.starts_with("Mission | "))
                    .expect("restored mission status")
                    .0
                    .clone();
                assert!(crate::hud_probe::click_hud_button(world, &label));
            }
            9 if frame >= 40 => {
                let text = session::hud_objective_status(world);
                assert!(text.contains("MISSION | PAUSED"));
                assert!(
                    world
                        .query::<(&Text, &InheritedVisibility)>()
                        .iter(world)
                        .any(|(shown, visibility)| visibility.get() && shown.0 == text)
                );
                assert!(
                    world
                        .resource::<crate::selection::ContextualOrderFeedback>()
                        .message()
                        .is_empty()
                );
                assert!(crate::hud_probe::rendered_button(world, "Locate objective").is_some());
                probe_capture(world, "05b-restored-mission");
                probe_clock(world, crate::clock::ClockButtonAction::PauseToggle);
                world.resource_mut::<NativeProbe>().phase = 5;
            }
            5 => {
                let start = world
                    .resource::<NativeProbe>()
                    .checkpoint
                    .as_ref()
                    .expect("restored checkpoint")
                    .clock()
                    .elapsed()
                    .value();
                let current = world
                    .resource::<SimulationResource>()
                    .clock()
                    .elapsed()
                    .value();
                if current >= start + 3 {
                    let mut uninterrupted = world
                        .resource::<NativeProbe>()
                        .checkpoint
                        .as_ref()
                        .expect("baseline")
                        .clone();
                    for _ in start..current {
                        uninterrupted.advance_one_tick();
                    }
                    let actual =
                        FrozenSimulation::capture(world.resource::<SimulationResource>().state())
                            .expect("actual continuation")
                            .canonical_digest()
                            .expect("actual digest");
                    assert_eq!(
                        actual,
                        FrozenSimulation::capture(&uninterrupted)
                            .expect("expected continuation")
                            .canonical_digest()
                            .expect("expected digest")
                    );
                    probe_capture(world, "06-restored-resumed");
                    eprintln!(
                        "Project Echelon native Save/Load LOAD process PASS: new-process main-menu disk restore, exact canonical checkpoint, paused tick {start}, ordinary resumed continuation through {current} equals uninterrupted run."
                    );
                    world.resource_mut::<NativeProbe>().phase = 6;
                    world.resource_mut::<NativeProbe>().frame = 0;
                }
            }
            6 if frame >= 90 => {
                world.write_message(bevy::app::AppExit::Success);
            }
            _ => {}
        }
    } else {
        panic!("ECH_SAVE_LOAD_PROBE must be save or load");
    }
}

#[derive(Clone, Debug)]
enum Dialog {
    Closed,
    Save,
    Overwrite(PathBuf),
    Load,
    ConfirmLoad(usize),
    Busy,
    Notice,
}

#[derive(Clone)]
struct Identity {
    scenario: Scenario,
    map_fingerprint: String,
    content_fingerprint: String,
}

struct LoadedSession {
    choice: Scenario,
    simulation: SimulationResource,
    imported: Option<ech_core::imported_map::ImportedMap>,
    identity: Identity,
    tick: u64,
    name: String,
    load_ms: f64,
}

enum JobResult {
    Listed(Result<Vec<SaveEntry>, String>),
    Saved(Result<(String, u64, save_files::SaveFileReport), String>),
    Loaded(Result<Box<LoadedSession>, String>),
}

struct Job {
    generation: u64,
    receive: Mutex<mpsc::Receiver<JobResult>>,
    cancel: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// Persistent adapter state, excluded from authoritative snapshots.
#[derive(Resource)]
pub(crate) struct SaveLoad {
    dialog: Dialog,
    name: String,
    message: String,
    entries: Vec<SaveEntry>,
    page: usize,
    pending_save: Option<(PathBuf, bool)>,
    identity: Option<Result<Identity, String>>,
    job: Option<Job>,
    generation: u64,
    dirty: bool,
}
impl Default for SaveLoad {
    fn default() -> Self {
        Self {
            dialog: Dialog::Closed,
            name: "Save 1".into(),
            message: String::new(),
            entries: Vec::new(),
            page: 0,
            pending_save: None,
            identity: None,
            job: None,
            generation: 0,
            dirty: true,
        }
    }
}
impl SaveLoad {
    pub(crate) fn blocks_gameplay(&self) -> bool {
        !matches!(self.dialog, Dialog::Closed)
    }

    fn notice(&mut self, text: String) {
        self.dialog = Dialog::Notice;
        self.message = text;
        self.dirty = true;
    }
}

pub(crate) fn invalidate_session(world: &mut World) {
    if let Some(mut saves) = world.get_resource_mut::<SaveLoad>() {
        saves.generation = saves.generation.wrapping_add(1);
        if let Some(job) = &saves.job {
            job.cancel.store(true, Ordering::Release);
        }
        saves.pending_save = None;
        saves.identity = None;
        saves.dialog = Dialog::Closed;
        saves.dirty = true;
    }
}

/// Fingerprints are computed once at session installation, never per frame.
pub(crate) fn cache_identity(world: &mut World, choice: Scenario) {
    if !world.contains_resource::<SaveLoad>() {
        return;
    }
    let result = session::asset_directory(choice).and_then(|directory| {
        Ok(Identity {
            scenario: choice,
            map_fingerprint: ech_sim::map_fingerprint(
                world.resource::<SimulationResource>().state().map(),
            ),
            content_fingerprint: scenario_content_fingerprint(choice, directory.as_deref())?,
        })
    });
    world.resource_mut::<SaveLoad>().identity = Some(result);
}

#[cfg(test)]
pub(crate) fn cached_identity_for_test(world: &World) -> Option<(Scenario, String, String)> {
    let identity = world
        .get_resource::<SaveLoad>()?
        .identity
        .as_ref()?
        .as_ref()
        .ok()?;
    Some((
        identity.scenario,
        identity.map_fingerprint.clone(),
        identity.content_fingerprint.clone(),
    ))
}

pub(crate) fn open_save(world: &mut World) {
    let Some(mut saves) = world.get_resource_mut::<SaveLoad>() else {
        return;
    };
    if saves.job.is_some() {
        return;
    }
    saves.dialog = Dialog::Save;
    saves.message = "Type a save name (letters, numbers, spaces, _ or -).\nConfirmed commands are included; unfinished previews are excluded.".into();
    saves.dirty = true;
}

pub(crate) fn open_load(world: &mut World) {
    let Some(mut saves) = world.get_resource_mut::<SaveLoad>() else {
        return;
    };
    if saves.job.is_some() {
        return;
    }
    saves.dialog = Dialog::Busy;
    saves.message = "Reading saved games...".into();
    saves.dirty = true;
    launch_job(&mut saves, |_, _| {
        JobResult::Listed(save_files::list_saves())
    });
}

fn launch_job(
    saves: &mut SaveLoad,
    work: impl FnOnce(Arc<AtomicBool>, mpsc::Sender<JobResult>) -> JobResult + Send + 'static,
) {
    if saves.job.is_some() {
        saves.notice("Save/load work is still finishing. Please try again shortly.".into());
        return;
    }
    let (send, receive) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    match std::thread::Builder::new()
        .name("ech-save-load".into())
        // Match the nested restore worker used for scenario reviews. The
        // versioned payload and validated snapshot coexist during decoding.
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let result = work(Arc::clone(&worker_cancel), send.clone());
            if !worker_cancel.load(Ordering::Acquire) {
                let _ = send.send(result);
            }
        }) {
        Ok(handle) => {
            saves.job = Some(Job {
                generation: saves.generation,
                receive: Mutex::new(receive),
                cancel,
                handle: Some(handle),
            })
        }
        Err(error) => saves.notice(format!("Could not start save/load work: {error}")),
    }
}

#[derive(Component)]
struct SaveLoadRoot;
#[derive(Component)]
struct SaveLoadViewport;
#[derive(Component, Clone, Copy)]
enum Action {
    Save,
    Overwrite,
    Select(usize),
    Load,
    Previous,
    Next,
    Back,
    Close,
}

fn interact(world: &mut World) {
    if !world.resource::<SaveLoad>().blocks_gameplay() {
        return;
    }
    let actions = world
        .query_filtered::<(&Interaction, &Action), Changed<Interaction>>()
        .iter(world)
        .filter_map(|(interaction, action)| {
            (*interaction == Interaction::Pressed).then_some(*action)
        })
        .collect::<Vec<_>>();
    let escape = world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Escape);
    let mut actions = actions;
    if escape && world.resource::<SaveLoad>().job.is_none() {
        actions.push(Action::Close);
    }
    for action in actions {
        match action {
            Action::Save => {
                let name = world.resource::<SaveLoad>().name.trim().to_owned();
                match save_files::save_path(&name) {
                    Ok(path) if path.exists() => {
                        let mut saves = world.resource_mut::<SaveLoad>();
                        saves.dialog = Dialog::Overwrite(path);
                        saves.message = format!(
                            "Overwrite '{name}'? The previous save is replaced only after the new file is complete."
                        );
                        saves.dirty = true;
                    }
                    Ok(path) => request_save(world, path, false),
                    Err(error) => {
                        let mut saves = world.resource_mut::<SaveLoad>();
                        saves.message = error;
                        saves.dirty = true;
                    }
                }
            }
            Action::Overwrite => {
                let dialog = world.resource::<SaveLoad>().dialog.clone();
                if let Dialog::Overwrite(path) = dialog {
                    request_save(world, path, true);
                }
            }
            Action::Select(index) => {
                let mut saves = world.resource_mut::<SaveLoad>();
                if let Some(entry) = saves.entries.get(index) {
                    if let Some(error) = &entry.error {
                        let text = format!("Cannot load '{}': {error}", entry.name);
                        saves.notice(text);
                    } else {
                        let name = entry.name.clone();
                        saves.dialog = Dialog::ConfirmLoad(index);
                        saves.message = format!(
                            "Load '{name}'? The current battle is replaced only after validation.\nThe loaded battle starts paused at its saved tick."
                        );
                        saves.dirty = true;
                    }
                }
            }
            Action::Load => start_load(world),
            Action::Previous | Action::Next => {
                let mut saves = world.resource_mut::<SaveLoad>();
                if matches!(action, Action::Previous) {
                    saves.page = saves.page.saturating_sub(1);
                } else if (saves.page + 1) * PAGE_SIZE < saves.entries.len() {
                    saves.page += 1;
                }
                saves.dirty = true;
            }
            Action::Back => {
                let mut saves = world.resource_mut::<SaveLoad>();
                saves.dialog = if matches!(saves.dialog, Dialog::Overwrite(_)) {
                    Dialog::Save
                } else {
                    Dialog::Load
                };
                saves.message.clear();
                saves.dirty = true;
            }
            Action::Close => {
                let mut saves = world.resource_mut::<SaveLoad>();
                if saves.job.is_none() {
                    saves.dialog = Dialog::Closed;
                    saves.dirty = true;
                }
            }
        }
    }
    // Consume transition keys and presses through this frame, including the
    // button that closes a modal, so they cannot issue map or clock commands.
    if let Some(mut capture) = world.get_resource_mut::<crate::ui_theme::UiInputCapture>() {
        capture.capture_pointer();
    }
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    // KeyboardInput text messages are handled by the independent reader below.
    if !matches!(world.resource::<SaveLoad>().dialog, Dialog::Save) {
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }
}

fn request_save(world: &mut World, path: PathBuf, overwrite: bool) {
    let mut saves = world.resource_mut::<SaveLoad>();
    if saves.job.is_some() || saves.pending_save.is_some() {
        return;
    }
    saves.pending_save = Some((path, overwrite));
    saves.dialog = Dialog::Busy;
    saves.message = "Capturing the current command boundary...".into();
    saves.dirty = true;
}

fn capture_requested(world: &mut World) {
    let Some((path, overwrite)) = world.resource_mut::<SaveLoad>().pending_save.take() else {
        return;
    };
    let started = Instant::now();
    let identity = world.resource::<SaveLoad>().identity.clone();
    let result: Result<(SaveMetadata, FrozenSimulation, u64), String> = (|| {
        let identity = identity
            .ok_or_else(|| "No active scenario identity; start a scenario first".to_owned())??;
        let simulation = world.resource::<SimulationResource>();
        if !world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
        {
            return Err("Save command boundary has pending commands; please try again".into());
        }
        let metadata = SaveMetadata {
            name: world.resource::<SaveLoad>().name.trim().to_owned(),
            scenario: identity.scenario.slug().into(),
            map_fingerprint: identity.map_fingerprint,
            content_fingerprint: identity.content_fingerprint,
            player_faction: simulation.player_faction(),
            objective_demo: simulation.objective_demo.map(|context| SavedObjectiveDemo {
                player_formation: context.player_formation,
                player_source: context.player_source,
                focus: context.focus,
                hold_target: context.hold_target,
                capture_target: context.capture_target,
            }),
        };
        let snapshot =
            FrozenSimulation::capture(simulation.state()).map_err(|error| error.to_string())?;
        Ok((metadata, snapshot, simulation.clock().elapsed().value()))
    })();
    let capture_ms = started.elapsed().as_secs_f64() * 1000.0;
    match result {
        Ok((metadata, snapshot, tick)) => {
            eprintln!("Project Echelon save snapshot: tick={tick}, snapshot_ms={capture_ms:.3}");
            let mut saves = world.resource_mut::<SaveLoad>();
            saves.message = format!(
                "Saving '{}' at tick {tick}...\nEncoding and writing in the background.",
                metadata.name
            );
            saves.dirty = true;
            launch_job(&mut saves, move |cancel, _| {
                let name = metadata.name.clone();
                JobResult::Saved(
                    save_files::write_save_cancellable(
                        &path, &metadata, &snapshot, overwrite, &cancel,
                    )
                    .map(|report| (name, tick, report)),
                )
            });
        }
        Err(error) => world.resource_mut::<SaveLoad>().notice(format!(
            "Save failed: {error}\nThe previous save and current battle are preserved."
        )),
    }
}

fn start_load(world: &mut World) {
    let mut saves = world.resource_mut::<SaveLoad>();
    let Dialog::ConfirmLoad(index) = saves.dialog else {
        return;
    };
    let Some(entry) = saves.entries.get(index) else {
        return;
    };
    let path = entry.path.clone();
    saves.dialog = Dialog::Busy;
    saves.message =
        "Loading... checking save integrity, immutable assets and simulation invariants.".into();
    saves.dirty = true;
    launch_job(&mut saves, move |_, _| {
        JobResult::Loaded(load_candidate(&path).map(Box::new))
    });
}

/// Preserve every existing v1 identity. Separately named V3 options add their
/// versioned configuration to the immutable asset/rule digest.
fn scenario_content_fingerprint(
    choice: Scenario,
    directory: Option<&std::path::Path>,
) -> Result<String, String> {
    Ok(fingerprint_with_setup(
        choice,
        save_files::content_fingerprint(directory)?,
        ech_sim::free_play_content_fingerprint,
    ))
}

fn fingerprint_with_setup(
    choice: Scenario,
    assets: String,
    free_play_setup: fn() -> String,
) -> String {
    if choice == Scenario::NationalResources {
        let mut hash = blake3::Hasher::new();
        hash.update(b"ech-countries-national-resources-v1\0");
        hash.update(assets.as_bytes());
        hash.update(ech_sim::national_resources_content_fingerprint().as_bytes());
        hash.update(
            ech_sim::national_resources_supply_config()
                .fingerprint()
                .as_bytes(),
        );
        return hash.finalize().to_hex().to_string();
    }
    if choice == Scenario::PersonnelCommand {
        let mut hash = blake3::Hasher::new();
        hash.update(b"ech-personnel-command-sandbox-v1\0");
        hash.update(assets.as_bytes());
        hash.update(
            ech_sim::personnel_command_supply_config()
                .fingerprint()
                .as_bytes(),
        );
        return hash.finalize().to_hex().to_string();
    }
    if choice == Scenario::ItalyV3Logistics {
        let mut hash = blake3::Hasher::new();
        hash.update(b"ech-v3-logistics-encounter-v1\0");
        hash.update(assets.as_bytes());
        hash.update(ech_sim::V3_LOGISTICS_SCENARIO_ID.as_bytes());
        hash.update(
            ech_sim::v3_logistics_supply_config()
                .fingerprint()
                .as_bytes(),
        );
        hash.update(ech_sim::LogisticsCommanderRules::fingerprint().as_bytes());
        let rules = ech_sim::v3_logistics_rules();
        hash.update(&rules.hold_ticks.to_le_bytes());
        hash.update(&rules.deadline_ticks.to_le_bytes());
        hash.update(&rules.objective.q().to_le_bytes());
        hash.update(&rules.objective.r().to_le_bytes());
        let crossings = ech_sim::RiverCrossingRules::v1();
        hash.update(&crossings.version.to_le_bytes());
        for value in crossings.movement_extra_ticks {
            hash.update(&value.to_le_bytes());
        }
        for value in crossings.attack_remaining_basis_points {
            hash.update(&value.to_le_bytes());
        }
        return hash.finalize().to_hex().to_string();
    }
    if matches!(
        choice,
        Scenario::ItalyV3Rivers
            | Scenario::ItalyV3Supply
            | Scenario::BattleGroupSupply
            | Scenario::ItalyFreePlay
    ) {
        let rules = ech_sim::RiverCrossingRules::v1();
        let mut hash = blake3::Hasher::new();
        hash.update(match choice {
            Scenario::ItalyFreePlay => b"ech-northern-italy-free-play-v1\0",
            Scenario::BattleGroupSupply => b"ech-v3-battle-groups-supply-integration-v1\0",
            Scenario::ItalyV3Supply => b"ech-v3-basic-supply-integration-v1\0",
            _ => b"ech-v3-river-crossing-integration-v1\0",
        });
        hash.update(assets.as_bytes());
        hash.update(choice.slug().as_bytes());
        hash.update(&rules.version.to_le_bytes());
        for value in rules.movement_extra_ticks {
            hash.update(&value.to_le_bytes());
        }
        for value in rules.attack_remaining_basis_points {
            hash.update(&value.to_le_bytes());
        }
        if choice == Scenario::ItalyFreePlay {
            hash.update(free_play_setup().as_bytes());
            hash.update(ech_sim::free_play_supply_config().fingerprint().as_bytes());
        }
        if choice == Scenario::ItalyV3Supply {
            hash.update(
                ech_sim::northern_italy_supply_config()
                    .fingerprint()
                    .as_bytes(),
            );
        }
        if choice == Scenario::BattleGroupSupply {
            hash.update(
                ech_sim::battle_group_supply_demo_config()
                    .fingerprint()
                    .as_bytes(),
            );
        }
        return hash.finalize().to_hex().to_string();
    }
    if choice != Scenario::ItalyV3Playable {
        return assets;
    }
    let mut hash = blake3::Hasher::new();
    hash.update(b"ech-v3-playable-integration-v1\0");
    hash.update(assets.as_bytes());
    hash.update(ech_sim::V3_PLAYABLE_SCENARIO_ID.as_bytes());
    hash.update(ech_sim::V3_PLAYABLE_PLACE_ID.as_bytes());
    hash.update(&ech_sim::V3_PLAYABLE_TARGET_GLOBAL_ID.to_le_bytes());
    hash.update(&ech_sim::V3_PLAYABLE_MAP_VERSION.to_le_bytes());
    hash.update(&ech_sim::V3_PLAYABLE_SCENARIO_VERSION.to_le_bytes());
    hash.finalize().to_hex().to_string()
}

fn load_candidate(path: &std::path::Path) -> Result<LoadedSession, String> {
    let started = Instant::now();
    let (metadata, snapshot) = save_files::read_save(path)?;
    let choice = session::scenario_from_slug(&metadata.scenario)?;
    let expected_player = crate::scenario_catalogue::definition(choice).player;
    if metadata.player_faction != expected_player
        && !session::scenario_allows_sandbox_control(choice)
    {
        return Err("Saved player authority does not match its scenario".into());
    }
    if metadata.objective_demo.is_some() != (choice == Scenario::ItalyObjectives) {
        return Err("Saved objective-demo context does not match its scenario".into());
    }
    let expected_directory = session::asset_directory(choice)?;
    // Both setup encodings must bind to the very same asset read.
    let assets = save_files::content_fingerprint(expected_directory.as_deref())?;
    let content_before = fingerprint_with_setup(
        choice,
        assets.clone(),
        ech_sim::free_play_content_fingerprint,
    );
    if content_before != metadata.content_fingerprint
        && (choice != Scenario::ItalyFreePlay
            || fingerprint_with_setup(choice, assets, ech_sim::free_play_legacy_crlf_fingerprint)
                != metadata.content_fingerprint)
    {
        return Err("Content fingerprint mismatch; restore the exact saved scenario assets".into());
    }
    let (map, imported, directory) = session::load_saved_assets(choice)?;
    if ech_sim::map_fingerprint(&map) != metadata.map_fingerprint {
        return Err("Map fingerprint mismatch; restore the exact saved map assets".into());
    }
    if scenario_content_fingerprint(choice, directory.as_deref())? != content_before {
        return Err("Content fingerprint mismatch; restore the exact saved scenario assets".into());
    }
    let state = if choice == Scenario::NationalResources {
        snapshot.restore_with_supply_environment(
            map,
            Default::default(),
            ech_sim::national_resources_supply_config(),
        )
    } else if choice == Scenario::PersonnelCommand {
        snapshot.restore_with_supply_environment(
            map,
            Default::default(),
            ech_sim::personnel_command_supply_config(),
        )
    } else if matches!(
        choice,
        Scenario::ItalyV3Rivers
            | Scenario::ItalyV3Supply
            | Scenario::ItalyV3Logistics
            | Scenario::BattleGroupSupply
            | Scenario::ItalyFreePlay
    ) {
        let imported = imported
            .as_ref()
            .ok_or("River crossing saves require their V3 imported map")?;
        let crossings = ech_sim::RiverCrossings::from_imported(
            &imported.rivers,
            &map,
            ech_sim::RiverCrossingRules::v1(),
        )?;
        if choice == Scenario::ItalyV3Logistics {
            snapshot.restore_with_logistics_environment(
                map,
                crossings,
                ech_sim::v3_logistics_supply_config(),
            )
        } else if choice == Scenario::ItalyFreePlay {
            snapshot.restore_with_supply_environment(
                map,
                crossings,
                ech_sim::free_play_supply_config(),
            )
        } else if choice == Scenario::ItalyV3Supply {
            snapshot.restore_with_supply_environment(
                map,
                crossings,
                ech_sim::northern_italy_supply_config(),
            )
        } else if choice == Scenario::BattleGroupSupply {
            snapshot.restore_with_supply_environment(
                map,
                crossings,
                ech_sim::battle_group_supply_demo_config(),
            )
        } else {
            snapshot.restore_with_rivers(map, crossings)
        }
    } else {
        snapshot.restore(map)
    }
    .map_err(|error| error.to_string())?;
    validate_demo_context(&metadata, &state)?;
    let national_scenario = matches!(
        choice,
        Scenario::NationalResources | Scenario::ItalyFreePlay
    );
    if state.uses_explicit_countries() != national_scenario {
        return Err("Saved national ownership does not match the scenario".into());
    }
    if national_scenario
        && (!state.national_supply_enabled()
            || !state.personnel_state().enabled()
            || !state.named_commanders_enabled()
            || metadata.player_faction.is_none()
            || [ech_sim::FactionId::SideA, ech_sim::FactionId::SideB]
                .into_iter()
                .any(|side| {
                    state
                        .country(ech_sim::CountryId::legacy(side))
                        .is_none_or(|country| country.faction != side)
                }))
    {
        return Err(
            "This scenario requires its saved country, supply, personnel and player setup".into(),
        );
    }
    if choice == Scenario::ItalyFreePlay && state.playable_encounter().is_some() {
        return Err("Free Play saves cannot contain encounter authority".into());
    }
    if let Some(ai) = state.opponent()
        && (choice != Scenario::ItalyFreePlay
            || metadata.player_faction != Some(ai.faction.opposite())
            || state.unique_country_for_faction(ai.faction) != Some(ai.country))
    {
        return Err("Saved opponent conflicts with the scenario or player country".into());
    }
    if choice == Scenario::PersonnelCommand
        && (!state.named_commanders_enabled()
            || state.personnel_pools(ech_sim::FactionId::SideA).is_none()
            || state.personnel_pools(ech_sim::FactionId::SideB).is_none())
    {
        return Err("Saved Personnel and Command Sandbox requires its finite personnel and named commander authority".into());
    }
    if choice == Scenario::ItalyV3Playable {
        validate_v3_playable_context(&state, imported.as_ref())?;
    }
    if choice == Scenario::ItalyV3Logistics {
        let imported = imported
            .as_ref()
            .ok_or("Logistics encounter requires its V3 package")?;
        let objective = ech_sim::v3_playable_objective(imported)?;
        let encounter = state
            .playable_encounter()
            .ok_or("Missing logistics encounter authority")?;
        if encounter.rules != ech_sim::v3_logistics_rules()
            || encounter.rules.objective != objective.target
            || encounter.player_formation != ech_sim::V3_PLAYABLE_PLAYER
            || encounter.opponent_formation != ech_sim::V3_PLAYABLE_OPPONENT
            || state.logistics_commander().is_none()
        {
            return Err("Saved logistics encounter context does not match its scenario".into());
        }
    }
    let tick = state.clock().elapsed().value();
    let mut simulation = match metadata.player_faction {
        Some(faction) => SimulationResource::for_player(state, faction),
        None => SimulationResource::for_player(state, ech_sim::FactionId::SideA),
    };
    simulation.objective_demo = metadata.objective_demo.map(|context| ObjectiveDemoContext {
        player_formation: context.player_formation,
        player_source: context.player_source,
        focus: context.focus,
        hold_target: context.hold_target,
        capture_target: context.capture_target,
    });
    Ok(LoadedSession {
        choice,
        simulation,
        imported,
        identity: Identity {
            scenario: choice,
            map_fingerprint: metadata.map_fingerprint,
            content_fingerprint: content_before,
        },
        tick,
        name: metadata.name,
        load_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

fn validate_v3_playable_context(
    state: &ech_sim::GameState,
    imported: Option<&ech_core::imported_map::ImportedMap>,
) -> Result<(), String> {
    let imported = imported.ok_or("V3 playable save requires its exact imported map package")?;
    let objective = ech_sim::v3_playable_objective(imported)?;
    let encounter = state
        .playable_encounter()
        .ok_or("V3 playable save has no retained encounter authority")?;
    if encounter.rules.objective != objective.target
        || encounter.rules.hold_ticks == 0
        || encounter.rules.deadline_ticks == 0
        || encounter.player_formation != ech_sim::V3_PLAYABLE_PLAYER
        || encounter.opponent_formation != ech_sim::V3_PLAYABLE_OPPONENT
        || !state
            .oob()
            .formation(encounter.player_formation)
            .is_some_and(|f| f.faction() == ech_sim::FactionId::SideA)
        || !state
            .oob()
            .formation(encounter.opponent_formation)
            .is_some_and(|f| f.faction() == ech_sim::FactionId::SideB)
    {
        return Err("V3 playable saved encounter does not match its named target/actors".into());
    }
    Ok(())
}

fn validate_demo_context(
    metadata: &SaveMetadata,
    state: &ech_sim::GameState,
) -> Result<(), String> {
    if let Some(context) = &metadata.objective_demo
        && (state.oob().formation(context.player_formation).is_none()
            || state
                .front_line_order(context.player_source)
                .is_some_and(|source| {
                    source.commanding_formation() != context.player_formation
                        || source.owning_faction() != ech_sim::FactionId::SideA
                })
            || [context.focus, context.hold_target, context.capture_target]
                .into_iter()
                .any(|coordinate| state.map().get(coordinate).is_none()))
    {
        return Err("Saved objective-demo context has invalid stable references".into());
    }
    Ok(())
}

fn poll_job(world: &mut World) {
    let stale_finished = world
        .resource::<SaveLoad>()
        .job
        .as_ref()
        .is_some_and(|job| {
            job.generation != world.resource::<SaveLoad>().generation
                && job
                    .handle
                    .as_ref()
                    .is_none_or(std::thread::JoinHandle::is_finished)
        });
    if stale_finished {
        if let Some(mut job) = world.resource_mut::<SaveLoad>().job.take()
            && let Some(handle) = job.handle.take()
        {
            let _ = handle.join();
        }
        return;
    }
    let result = {
        let saves = world.resource::<SaveLoad>();
        let Some(job) = &saves.job else { return };
        if job.generation != saves.generation {
            return;
        }
        match job.receive.lock() {
            Ok(receive) => match receive.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(JobResult::Listed(Err(
                    "Save/load worker stopped before completing".into(),
                ))),
            },
            Err(_) => Some(JobResult::Listed(
                Err("Save/load result unavailable".into()),
            )),
        }
    };
    let Some(result) = result else { return };
    if let Some(mut job) = world.resource_mut::<SaveLoad>().job.take()
        && let Some(handle) = job.handle.take()
    {
        let _ = handle.join();
    }
    match result {
        JobResult::Listed(Ok(entries)) => {
            let mut saves = world.resource_mut::<SaveLoad>();
            saves.entries = entries;
            saves.page = 0;
            saves.dialog = Dialog::Load;
            saves.message = if saves.entries.is_empty() {
                "No saved games yet. Start a scenario and choose Save Game.".into()
            } else {
                "Choose a saved game. Loading validates a separate candidate before replacing your battle.".into()
            };
            saves.dirty = true;
        }
        JobResult::Saved(Ok((name, tick, report))) => {
            session::guided::fire::saved(world, &name, tick);
            let directory = save_files::save_directory()
                .map_or_else(|error| error, |path| path.display().to_string());
            eprintln!(
                "Project Echelon saved: name={name:?}, tick={tick}, bytes={}, encode_ms={:.3}, write_ms={:.3}",
                report.bytes, report.encode_ms, report.write_ms
            );
            world.resource_mut::<SaveLoad>().notice(format!("Saved '{name}' at tick {tick}.\n{} bytes\n{directory}\nClose to continue the battle.", report.bytes));
        }
        JobResult::Loaded(Ok(loaded)) => {
            let LoadedSession {
                choice,
                simulation,
                imported,
                identity,
                tick,
                name,
                load_ms,
            } = *loaded;
            let lesson = session::guided::fire::reload_lesson(world, &name, simulation.state());
            session::install_saved_session(world, choice, simulation, imported);
            if let Some(key) = lesson {
                session::guided::fire::resumed(world, key);
            }
            let mut saves = world.resource_mut::<SaveLoad>();
            saves.identity = Some(Ok(identity));
            saves.name = name.clone();
            saves.notice(format!("Loaded '{name}' at tick {tick}.\nThe battle is paused. Close, then press Resume or Space.\nCompleted encounter outcomes remain final."));
            eprintln!("Project Echelon loaded: name={name:?}, tick={tick}, load_ms={load_ms:.3}");
        }
        JobResult::Listed(Err(error))
        | JobResult::Saved(Err(error))
        | JobResult::Loaded(Err(error)) => {
            world.resource_mut::<SaveLoad>().notice(format!(
                "Save/load failed: {error}\nThe current battle and existing saves are preserved."
            ));
        }
    }
}

#[derive(Component)]
struct SaveName;

fn edit_name(
    mut text: MessageReader<KeyboardInput>,
    mut field: Query<&mut Text, With<SaveName>>,
    mut saves: ResMut<SaveLoad>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if !matches!(saves.dialog, Dialog::Save) {
        text.clear();
        return;
    }
    let mut edited = false;
    for event in text
        .read()
        .filter(|event| event.state == ButtonState::Pressed)
    {
        if event.key_code == KeyCode::Backspace {
            saves.name.pop();
            edited = true;
        } else if let Some(value) = &event.text {
            for character in value.chars() {
                if saves.name.len() < MAX_NAME
                    && (character.is_ascii_alphanumeric() || matches!(character, ' ' | '_' | '-'))
                {
                    saves.name.push(character);
                    edited = true;
                }
            }
        }
    }
    if edited && let Ok(mut label) = field.single_mut() {
        label.0 = format!("{}_", saves.name);
    }
    keys.reset_all();
}

fn rebuild_ui(world: &mut World) {
    if !world.resource::<SaveLoad>().dirty {
        return;
    }
    let roots = world
        .query_filtered::<Entity, With<SaveLoadRoot>>()
        .iter(world)
        .collect::<Vec<_>>();
    for root in roots {
        let _ = world.despawn(root);
    }
    let saves = world.resource::<SaveLoad>();
    let dialog = saves.dialog.clone();
    let message = saves.message.clone();
    let name = saves.name.clone();
    let page = saves.page;
    let entries = saves
        .entries
        .iter()
        .enumerate()
        .skip(page * PAGE_SIZE)
        .take(PAGE_SIZE)
        .map(|(index, entry)| {
            (
                index,
                entry.name.clone(),
                session::scenario_from_slug(&entry.scenario).map_or_else(
                    |_| entry.scenario.clone(),
                    |choice| {
                        crate::scenario_catalogue::definition(choice)
                            .name
                            .to_owned()
                    },
                ),
                entry.tick,
                entry.error.is_some(),
            )
        })
        .collect::<Vec<_>>();
    let count = saves.entries.len();
    world.resource_mut::<SaveLoad>().dirty = false;
    if matches!(dialog, Dialog::Closed) {
        return;
    }
    let theme = world
        .resource::<crate::ui_theme::OperationalUiTheme>()
        .clone();
    let font = world.resource::<crate::oob_panel::BrowserFont>().0.clone();
    let root = world
        .spawn((
            SaveLoadRoot,
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(2000),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.035, 0.055, 0.08, 0.83)),
        ))
        .id();
    if session::menu_visible(world)
        && let Some(camera) = session::menu_camera(world)
    {
        world.entity_mut(root).insert(UiTargetCamera(camera));
    }
    let panel = world
        .spawn((
            SaveLoadViewport,
            ScrollPosition::default(),
            Node {
                width: px(660),
                max_width: percent(95),
                max_height: percent(95),
                overflow: Overflow::scroll_y(),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: UiRect::all(px(24)),
                border_radius: BorderRadius::all(px(theme.corner)),
                border: UiRect::top(px(3)),
                ..default()
            },
            BorderColor::all(theme.accent),
            BackgroundColor(theme.panel_background),
        ))
        .id();
    world.entity_mut(root).add_child(panel);
    let title = match dialog {
        Dialog::Save | Dialog::Overwrite(_) => "Save Game",
        Dialog::Load | Dialog::ConfirmLoad(_) => "Load Game",
        Dialog::Busy => "Save / Load",
        _ => "Project Echelon",
    };
    let mut labels = vec![
        ("SESSION ARCHIVE".to_owned(), 12.),
        (title.to_owned(), 24.0),
    ];
    if !message.is_empty() {
        labels.push((message, 15.));
    }
    if matches!(dialog, Dialog::Save) {
        labels.push((format!("Save name   /   up to {MAX_NAME} characters"), 14.));
        labels.push((format!("{name}_"), 18.));
    }
    if matches!(dialog, Dialog::Load) && count > PAGE_SIZE {
        labels.push((
            format!("Page {} / {}", page + 1, count.div_ceil(PAGE_SIZE)),
            14.0,
        ));
    }
    for (label, size) in labels {
        let child = world
            .spawn((
                Text::new(label),
                Node {
                    flex_shrink: 0.,
                    ..default()
                },
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(size),
                    ..default()
                },
                TextColor(theme.text),
            ))
            .id();
        if size == 18. {
            world.entity_mut(child).insert((
                SaveName,
                BackgroundColor(crate::ui_theme::GRAPHITE),
                Node {
                    padding: UiRect::all(px(12.)),
                    flex_shrink: 0.,
                    border: UiRect::bottom(px(2.)),
                    ..default()
                },
                BorderColor::all(theme.accent),
            ));
        } else if size <= 14. {
            world.entity_mut(child).insert(TextColor(theme.accent));
        }
        world.entity_mut(panel).add_child(child);
    }
    let mut buttons = Vec::new();
    match dialog {
        Dialog::Save => buttons.push(("Save".into(), Action::Save)),
        Dialog::Overwrite(_) => {
            buttons.push(("Overwrite save".into(), Action::Overwrite));
            buttons.push(("Back to name".into(), Action::Back));
        }
        Dialog::ConfirmLoad(_) => {
            buttons.push(("Load saved game".into(), Action::Load));
            buttons.push(("Back to saves".into(), Action::Back));
        }
        Dialog::Load => {
            for (index, name, scenario, tick, invalid) in entries {
                buttons.push((
                    format!(
                        "{name}\n{scenario}    ·    Tick {tick}{}",
                        if invalid { " | unavailable" } else { "" }
                    ),
                    Action::Select(index),
                ));
            }
            if page > 0 {
                buttons.push(("Previous page".into(), Action::Previous));
            }
            if (page + 1) * PAGE_SIZE < count {
                buttons.push(("Next page".into(), Action::Next));
            }
        }
        _ => {}
    }
    if !matches!(dialog, Dialog::Busy) {
        buttons.push(("Close [Esc]".into(), Action::Close));
    }
    for (label, action) in buttons {
        let button = world
            .spawn((
                Button,
                action,
                crate::ui_theme::UiButtonEnabled(true),
                crate::ui_theme::UiPointerSurface,
                Node {
                    padding: UiRect::axes(px(14), px(9)),
                    min_height: px(theme.control_height),
                    justify_content: if matches!(action, Action::Select(_)) {
                        JustifyContent::FlexStart
                    } else {
                        JustifyContent::Center
                    },
                    flex_shrink: 0.,
                    ..default()
                },
                BackgroundColor(theme.button_normal),
            ))
            .id();
        let child = world
            .spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(if matches!(action, Action::Save | Action::Load) {
                    crate::ui_theme::GRAPHITE
                } else {
                    theme.text
                }),
            ))
            .id();
        world.entity_mut(button).add_child(child);
        world.entity_mut(panel).add_child(button);
    }
}

/// Scroll only the rendered modal body; the full-screen root retains input capture.
fn scroll_dialog(
    scroll: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut panels: Query<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        With<SaveLoadViewport>,
    >,
) {
    let Some(scroll) = scroll else { return };
    if scroll.delta.y == 0. {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Some(point) = window.cursor_position().map(|p| p * window.scale_factor()) else {
        return;
    };
    for (node, transform, mut position) in &mut panels {
        let max = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
        position.y = position.y.clamp(0., max);
        if node.contains_point(*transform, point) {
            position.y = (position.y - scroll.delta.y * 28.).clamp(0., max);
        }
    }
}

type SaveLoadButtonSurfaces<'world, 'state> = Query<
    'world,
    'state,
    (
        &'static Action,
        &'static Interaction,
        &'static mut BackgroundColor,
    ),
    (With<Action>, Changed<Interaction>),
>;

fn button_surfaces(
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut buttons: SaveLoadButtonSurfaces<'_, '_>,
) {
    for (action, interaction, mut background) in &mut buttons {
        background.set_if_neq(BackgroundColor(
            if matches!(action, Action::Save | Action::Load) {
                theme.primary(*interaction, true)
            } else if matches!(action, Action::Overwrite) && *interaction == Interaction::None {
                theme.enemy
            } else {
                theme.button_color(*interaction, true, false)
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::{CommandOutcome, CommandQueue};

    fn test_artifact_directory(suffix: &str) -> PathBuf {
        std::env::var_os("ECH_TEST_ARTIFACT_DIRECTORY").map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target")
                    .join(suffix)
            },
            |root| PathBuf::from(root).join(suffix),
        )
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SaveLoad>()
            .insert_resource(SimulationResource::provisional())
            .init_resource::<CommandQueue>()
            .init_resource::<CommandOutcome>()
            .init_resource::<crate::clock::ClockControl>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<crate::ui_theme::UiInputCapture>();
        cache_identity(app.world_mut(), Scenario::Original);
        app
    }

    #[test]
    fn v3_playable_identity_keeps_existing_v1_scenario_fingerprints() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy");
        let old = save_files::content_fingerprint(Some(&assets)).unwrap();
        for choice in [
            Scenario::Italy,
            Scenario::ItalyEncounter,
            Scenario::ItalyObjectives,
        ] {
            assert_eq!(
                scenario_content_fingerprint(choice, Some(&assets)).unwrap(),
                old
            );
        }
        assert_ne!(
            scenario_content_fingerprint(Scenario::ItalyV3Playable, Some(&assets)).unwrap(),
            old
        );
        assert_ne!(
            scenario_content_fingerprint(Scenario::ItalyV3Rivers, Some(&assets)).unwrap(),
            old
        );
        assert_ne!(
            scenario_content_fingerprint(Scenario::ItalyV3Supply, Some(&assets)).unwrap(),
            scenario_content_fingerprint(Scenario::ItalyV3Rivers, Some(&assets)).unwrap()
        );
        assert_ne!(
            scenario_content_fingerprint(Scenario::BattleGroupSupply, Some(&assets)).unwrap(),
            scenario_content_fingerprint(Scenario::ItalyV3Supply, Some(&assets)).unwrap()
        );
        assert_eq!(ech_sim::SAVE_FORMAT_VERSION, 1);
    }

    #[test]
    #[ignore = "requires unchanged external Northern Italy V3 package"]
    fn battle_group_supply_demo_save_load_preserves_loans_stock_and_tick_expiry() {
        use ech_sim::{
            BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CommandResult,
            FactionId, GameCommand, UnitId,
        };
        let choice = Scenario::BattleGroupSupply;
        let (map, imported, directory) = session::load_saved_assets(choice).unwrap();
        let imported = imported.unwrap();
        let mut state = ech_sim::build_battle_group_supply_demo(map.clone()).unwrap();
        state
            .set_river_crossings(
                ech_sim::RiverCrossings::from_imported(
                    &imported.rivers,
                    &map,
                    ech_sim::RiverCrossingRules::v1(),
                )
                .unwrap(),
            )
            .unwrap();
        let preview = state
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: FactionId::SideA,
                action: BattleGroupAction::Create {
                    host: ech_sim::BATTLE_GROUP_SUPPLY_DEMO_HOST,
                    name: "Supply trial group".into(),
                    loan_units: vec![UnitId::new(1020), UnitId::new(1040)],
                    duration_ticks: Some(12),
                },
            })
            .unwrap();
        assert!(preview.required_handoffs.is_empty());
        assert!(matches!(
            state
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::ApplyBattleGroup {
                        preview: Box::new(preview),
                        approved_handoffs: vec![],
                    }
                )
                .unwrap(),
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ));
        state.advance_ticks(8);
        let identity = SaveMetadata {
            name: "Battle group supply adapter".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(&map),
            content_fingerprint: scenario_content_fingerprint(choice, directory.as_deref())
                .unwrap(),
            player_faction: Some(FactionId::SideA),
            objective_demo: None,
        };
        let directory = test_artifact_directory("battle-group-supply-demo/app-save");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("demo-{}.echsave", std::process::id()));
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        std::fs::write(&path, ech_sim::encode_save(&identity, &snapshot).unwrap()).unwrap();
        let mut loaded = load_candidate(&path).unwrap();
        assert_eq!(loaded.choice, choice);
        assert_eq!(loaded.simulation.player_faction(), Some(FactionId::SideA));
        assert_eq!(
            FrozenSimulation::capture(loaded.simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            snapshot.canonical_bytes().unwrap()
        );
        assert_eq!(
            loaded
                .simulation
                .state()
                .battle_groups()
                .next()
                .unwrap()
                .expires_at,
            Some(ech_sim::SimTick::new(12))
        );
        state.advance_ticks(8);
        for _ in 0..8 {
            loaded.simulation.advance_one_tick();
        }
        assert!(loaded.simulation.state().battle_groups().next().is_none());
        assert_eq!(
            FrozenSimulation::capture(loaded.simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
        let mut wrong_actor = identity;
        wrong_actor.player_faction = None;
        std::fs::write(
            &path,
            ech_sim::encode_save(&wrong_actor, &snapshot).unwrap(),
        )
        .unwrap();
        assert!(
            load_candidate(&path)
                .err()
                .unwrap()
                .contains("player authority")
        );
    }

    #[test]
    #[ignore = "requires existing Northern Italy V3 assets; never falls back or regenerates"]
    fn basic_supply_v3_save_load_identity_and_legacy_environment_guard() {
        let choice = Scenario::ItalyV3Supply;
        let (map, imported, directory) = session::load_saved_assets(choice).unwrap();
        let imported = imported.unwrap();
        let crossings = ech_sim::RiverCrossings::from_imported(
            &imported.rivers,
            &map,
            ech_sim::RiverCrossingRules::v1(),
        )
        .unwrap();
        let supply_off =
            ech_sim::build_northern_italy_river_scenario(map.clone(), crossings.clone()).unwrap();
        let mut state =
            ech_sim::build_northern_italy_supply_scenario(map.clone(), crossings).unwrap();
        state.advance_ticks(9);
        let identity = SaveMetadata {
            name: "Supply adapter guard".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(&map),
            content_fingerprint: scenario_content_fingerprint(choice, directory.as_deref())
                .unwrap(),
            player_faction: None,
            objective_demo: None,
        };
        let directory = test_artifact_directory("basic-supply-v1/app-save-guard");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("supply-{}.echsave", std::process::id()));
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        std::fs::write(&path, ech_sim::encode_save(&identity, &snapshot).unwrap()).unwrap();
        let loaded = load_candidate(&path).unwrap();
        assert_eq!(loaded.choice, choice);
        assert_eq!(
            FrozenSimulation::capture(loaded.simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            snapshot.canonical_bytes().unwrap()
        );
        assert_eq!(
            loaded.simulation.state().clock().elapsed(),
            state.clock().elapsed()
        );
        let mut old_identity = identity.clone();
        old_identity.scenario = Scenario::ItalyV3Rivers.slug().into();
        old_identity.content_fingerprint = scenario_content_fingerprint(
            Scenario::ItalyV3Rivers,
            session::asset_directory(Scenario::ItalyV3Rivers)
                .unwrap()
                .as_deref(),
        )
        .unwrap();
        std::fs::write(
            &path,
            ech_sim::encode_save(&old_identity, &snapshot).unwrap(),
        )
        .unwrap();
        assert!(load_candidate(&path).err().unwrap().contains("supply"));
        // Forged supply scenario metadata cannot upgrade a genuine river-only save.
        std::fs::write(
            &path,
            ech_sim::encode_save(&identity, &FrozenSimulation::capture(&supply_off).unwrap())
                .unwrap(),
        )
        .unwrap();
        assert!(load_candidate(&path).err().unwrap().contains("supply"));
    }

    #[test]
    #[ignore = "requires unchanged external Northern Italy V3 package"]
    fn logistics_encounter_save_load_binds_policy_and_preserves_completed_inputs() {
        let choice = Scenario::ItalyV3Logistics;
        let (map, imported, directory) = session::load_saved_assets(choice).unwrap();
        let imported = imported.unwrap();
        let mut state = ech_sim::build_v3_logistics_encounter(&imported)
            .unwrap()
            .state;
        state.advance_ticks(40);
        let metadata = SaveMetadata {
            name: "Logistics adapter guard".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(&map),
            content_fingerprint: scenario_content_fingerprint(choice, directory.as_deref())
                .unwrap(),
            player_faction: Some(ech_sim::FactionId::SideA),
            objective_demo: None,
        };
        let directory = test_artifact_directory("logistics/app-save-guard");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("guard-{}.echsave", std::process::id()));
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let bytes = ech_sim::encode_save(&metadata, &snapshot).unwrap();
        assert_eq!(
            &bytes[8..12],
            &ech_sim::LOGISTICS_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        std::fs::write(&path, bytes).unwrap();
        let loaded = load_candidate(&path).unwrap();
        assert_eq!(loaded.choice, choice);
        assert_eq!(
            FrozenSimulation::capture(loaded.simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            snapshot.canonical_bytes().unwrap()
        );
        assert_eq!(
            loaded.simulation.state().logistics_commander(),
            state.logistics_commander()
        );
        let mut restored = loaded.simulation;
        for _ in 0..80 {
            state.advance_one_tick();
            restored.advance_one_tick();
            assert_eq!(
                FrozenSimulation::capture(restored.state())
                    .unwrap()
                    .canonical_bytes()
                    .unwrap(),
                FrozenSimulation::capture(&state)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap()
            );
        }
        let mut policy_off = ech_sim::build_v3_logistics_encounter(&imported)
            .unwrap()
            .state;
        policy_off.disable_logistics_commander().unwrap();
        std::fs::write(
            &path,
            ech_sim::encode_save(&metadata, &FrozenSimulation::capture(&policy_off).unwrap())
                .unwrap(),
        )
        .unwrap();
        assert!(load_candidate(&path).err().unwrap().contains("logistics"));
        let mut forged = metadata;
        forged.scenario = Scenario::ItalyV3Supply.slug().into();
        forged.player_faction = None;
        forged.content_fingerprint = scenario_content_fingerprint(
            Scenario::ItalyV3Supply,
            Some(
                &session::asset_directory(Scenario::ItalyV3Supply)
                    .unwrap()
                    .unwrap(),
            ),
        )
        .unwrap();
        std::fs::write(&path, ech_sim::encode_save(&forged, &snapshot).unwrap()).unwrap();
        assert!(load_candidate(&path).is_err());
    }

    #[test]
    #[ignore = "fresh-process helper, invoked by the river V3 continuation test"]
    fn river_crossing_v3_fresh_process_worker() {
        let Some(path) = std::env::var_os("ECH_RIVER_CONTINUATION_SAVE") else {
            // Explicit broad --ignored filters also discover this helper. The
            // parent continuation test supplies its fresh-process inputs.
            return;
        };
        let output = std::env::var_os("ECH_RIVER_CONTINUATION_OUTPUT").expect("worker output");
        let loaded = load_candidate(std::path::Path::new(&path)).unwrap();
        assert_eq!(loaded.choice, Scenario::ItalyV3Rivers);
        assert!(loaded.simulation.state().river_crossings().enabled());
        let mut simulation = loaded.simulation;
        for _ in 0..48 {
            simulation.advance_one_tick();
        }
        std::fs::write(
            output,
            FrozenSimulation::capture(simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
        )
        .unwrap();
    }

    #[test]
    #[ignore = "requires the unchanged external Northern Italy V3 package; run explicitly"]
    fn river_crossing_v3_save_mid_crossing_fresh_process_continuation() {
        use ech_core::imported_rivers::RiverPresence;
        use ech_sim::{CommandResult, GameCommand, RoutePlan, TravelTicks};
        let choice = Scenario::ItalyV3Rivers;
        let directory = session::asset_directory(choice).unwrap().unwrap();
        let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
        assert_eq!(
            ech_sim::map_fingerprint(&imported.map),
            "28306f2d83c47a9ab193acf2055df9c1c402de420f6ee7be18ada8279c4b7f95"
        );
        assert_eq!(
            scenario_content_fingerprint(Scenario::ItalyV3Playable, Some(&directory)).unwrap(),
            "69c5bfe4fcce0d44624a929cbe1155456fd55043c739a803ec5009b97c92047f"
        );
        let rivers = ech_sim::RiverCrossings::from_imported(
            &imported.rivers,
            &imported.map,
            ech_sim::RiverCrossingRules::v1(),
        )
        .unwrap();
        let mut state =
            ech_sim::build_northern_italy_river_scenario(imported.map.clone(), rivers).unwrap();
        let mut candidates = Vec::new();
        for unit in state
            .units()
            .filter(|unit| unit.role() == ech_sim::UnitRole::Battalion)
        {
            for tile in state.map().iter().filter(|tile| {
                tile.is_traversable() && unit.position().distance_to(tile.coordinate()) <= 6
            }) {
                candidates.push((
                    unit.position().distance_to(tile.coordinate()),
                    unit.id(),
                    tile.coordinate(),
                ));
            }
        }
        candidates.sort_unstable();
        let (unit_id, destination) = candidates
            .into_iter()
            .find_map(|(_, unit_id, destination)| {
                let RoutePlan::Found(route) =
                    ech_sim::plan_route(&state, unit_id, destination, TravelTicks::new(120))
                        .ok()?
                else {
                    return None;
                };
                route
                    .path()
                    .windows(2)
                    .any(|pair| {
                        matches!(
                            state.river_crossings().presence(pair[0], pair[1]),
                            RiverPresence::Present { .. }
                        )
                    })
                    .then_some((unit_id, destination))
            })
            .expect("existing V3 roster has a legal ordinary route through a resolved river side");
        assert!(matches!(
            state.apply_command(&GameCommand::ReplaceMovementPlan {
                unit_id,
                destination
            }),
            CommandResult::MovementPlanReplaced { .. }
        ));
        let mut crossing = None;
        for _ in 0..120 {
            state.advance_one_tick();
            if let Some(leg) = state.order(unit_id).and_then(|plan| plan.active_route())
                && let Some(next) = leg.next_coordinate()
                && leg.ticks_remaining_on_edge() > TravelTicks::ZERO
                && matches!(
                    state
                        .river_crossings()
                        .presence(leg.current_coordinate(), next),
                    RiverPresence::Present { .. }
                )
            {
                crossing = Some((
                    leg.current_coordinate(),
                    next,
                    leg.ticks_remaining_on_edge(),
                ));
                break;
            }
        }
        let crossing = crossing.expect("ordinary executor enters the crossing before snapshot");
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let metadata = SaveMetadata {
            name: "V3 river continuation".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(state.map()),
            content_fingerprint: scenario_content_fingerprint(choice, Some(&directory)).unwrap(),
            player_faction: None,
            objective_demo: None,
        };
        let scratch = test_artifact_directory("river-crossing-v1/save-continuation");
        std::fs::create_dir_all(&scratch).unwrap();
        let path = scratch.join("mid-crossing.echsave");
        let output = scratch.join("fresh-process.canonical");
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let encoded = std::fs::read(&path).unwrap();
        assert_eq!(
            &encoded[8..12],
            &ech_sim::RIVER_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        let loaded = load_candidate(&path).unwrap();
        assert_eq!(
            FrozenSimulation::capture(loaded.simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            snapshot.canonical_bytes().unwrap()
        );
        for _ in 0..48 {
            state.advance_one_tick();
        }
        let expected = FrozenSimulation::capture(&state)
            .unwrap()
            .canonical_bytes()
            .unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "--nocapture",
                "save_load::tests::river_crossing_v3_fresh_process_worker",
            ])
            .env("ECH_RIVER_CONTINUATION_SAVE", &path)
            .env("ECH_RIVER_CONTINUATION_OUTPUT", &output)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        assert_eq!(std::fs::read(&output).unwrap(), expected);
        let mut legacy = metadata;
        legacy.scenario = Scenario::ItalyV3.slug().into();
        legacy.content_fingerprint =
            scenario_content_fingerprint(Scenario::ItalyV3, Some(&directory)).unwrap();
        save_files::write_save(&path, &legacy, &snapshot, true).unwrap();
        assert!(
            load_candidate(&path).is_err(),
            "river-on snapshot cannot become a legacy river-off save"
        );
        eprintln!(
            "V3 river continuation: unit {unit_id:?}, destination {destination:?}, crossing {crossing:?}, saved tick {}, map {}, content {}",
            state.clock().elapsed().value() - 48,
            legacy.map_fingerprint,
            scenario_content_fingerprint(choice, Some(&directory)).unwrap()
        );
    }

    #[test]
    #[ignore = "requires the unchanged external Northern Italy V3 package"]
    fn v3_playable_restore_validates_scenario_identity_and_named_target() {
        let choice = Scenario::ItalyV3Playable;
        let directory = session::asset_directory(choice).unwrap().unwrap();
        let imported = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
        let mut encounter =
            ech_sim::build_v3_playable_encounter(&imported, ech_sim::v3_playable_rules()).unwrap();
        encounter.state.advance_ticks(16);
        let expected = FrozenSimulation::capture(&encounter.state).unwrap();
        let metadata = SaveMetadata {
            name: "V3 playable restored".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(encounter.state.map()),
            content_fingerprint: scenario_content_fingerprint(choice, Some(&directory)).unwrap(),
            player_faction: Some(ech_sim::FactionId::SideA),
            objective_demo: None,
        };
        let scratch = test_artifact_directory("v3-playable-integration-v1/app-save-validation");
        std::fs::create_dir_all(&scratch).unwrap();
        let path = scratch.join("v3-identity.echsave");
        save_files::write_save(&path, &metadata, &expected, true).unwrap();
        let loaded = load_candidate(&path).unwrap();
        assert_eq!(loaded.choice, choice);
        assert_eq!(
            FrozenSimulation::capture(loaded.simulation.state())
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            expected.canonical_bytes().unwrap()
        );
        let mut wrong = metadata.clone();
        wrong.scenario = Scenario::ItalyV3.slug().into();
        save_files::write_save(&path, &wrong, &expected, true).unwrap();
        // Sandbox Side A is valid, but relabelling must preserve the exact content binding.
        let error = load_candidate(&path)
            .err()
            .expect("a playable save cannot be relabelled as a sandbox save");
        eprintln!("V3 playable scenario relabel rejected: {error}");
        assert!(error.contains("fingerprint"), "{error}");
        let mut wrong = metadata.clone();
        wrong.scenario = Scenario::ItalyEncounter.slug().into();
        save_files::write_save(&path, &wrong, &expected, true).unwrap();
        assert!(load_candidate(&path).err().unwrap().contains("fingerprint"));
        let mut wrong = metadata;
        wrong.content_fingerprint = save_files::content_fingerprint(Some(&directory)).unwrap();
        save_files::write_save(&path, &wrong, &expected, true).unwrap();
        assert!(load_candidate(&path).err().unwrap().contains("fingerprint"));
        let wrong_state = ech_sim::build_playable_encounter(
            imported.map.clone(),
            ech_sim::EncounterRules::default(),
        )
        .unwrap()
        .state;
        assert!(validate_v3_playable_context(&wrong_state, Some(&imported)).is_err());
    }

    #[test]
    fn save_boundary_admits_confirmed_queue_once_before_owned_snapshot() {
        let mut app = app();
        let coordinate = app
            .world()
            .resource::<SimulationResource>()
            .unit(ech_sim::UnitId::new(1001))
            .unwrap()
            .position();
        app.world_mut()
            .resource_mut::<CommandQueue>()
            .push(ech_sim::GameCommand::IssueAdvanceTo {
                unit_id: ech_sim::UnitId::new(1001),
                destination: coordinate,
                append: false,
            });
        let directory = test_artifact_directory("save-load-v1/app-boundary");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("boundary-{}.echsave", std::process::id()));
        request_save(app.world_mut(), path.clone(), true);
        app.add_systems(
            Update,
            (crate::clock::apply_queued_commands, capture_requested).chain(),
        );
        app.update();
        let expected = app.world().resource::<SimulationResource>().state().clone();
        assert!(app.world().resource::<CommandQueue>().is_empty());
        for _ in 0..1_000 {
            poll_job(app.world_mut());
            if app.world().resource::<SaveLoad>().job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(
            app.world()
                .resource::<SaveLoad>()
                .message
                .starts_with("Saved "),
            "{}",
            app.world().resource::<SaveLoad>().message
        );
        let (_, snapshot) = save_files::read_save(&path).unwrap();
        let loaded = snapshot.restore(expected.map().clone()).unwrap();
        assert_eq!(
            FrozenSimulation::capture(&loaded)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            FrozenSimulation::capture(&expected)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
        app.update();
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &expected
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn failed_isolated_load_retains_exact_current_battle_and_pending_commands() {
        let mut app = app();
        for _ in 0..7 {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        app.world_mut().resource_mut::<CommandQueue>().push(
            ech_sim::GameCommand::ClearMovementPlan {
                unit_id: ech_sim::UnitId::new(1001),
            },
        );
        let before = app.world().resource::<SimulationResource>().state().clone();
        let (send, receive) = mpsc::channel();
        send.send(JobResult::Loaded(Err("integrity check failed".into())))
            .unwrap();
        app.world_mut().resource_mut::<SaveLoad>().job = Some(Job {
            generation: 0,
            receive: Mutex::new(receive),
            cancel: Arc::new(AtomicBool::new(false)),
            handle: None,
        });
        poll_job(app.world_mut());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(!app.world().resource::<CommandQueue>().is_empty());
        assert!(
            app.world()
                .resource::<SaveLoad>()
                .message
                .contains("integrity check failed")
        );
    }

    #[test]
    fn stale_job_result_cannot_install_or_start_a_second_worker() {
        let mut app = app();
        let before = app.world().resource::<SimulationResource>().state().clone();
        let (send, receive) = mpsc::channel();
        send.send(JobResult::Loaded(Err("stale candidate".into())))
            .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        app.world_mut().resource_mut::<SaveLoad>().job = Some(Job {
            generation: 0,
            receive: Mutex::new(receive),
            cancel: Arc::clone(&cancel),
            handle: None,
        });
        invalidate_session(app.world_mut());
        assert!(cancel.load(Ordering::Acquire));
        open_load(app.world_mut());
        assert!(matches!(
            app.world().resource::<SaveLoad>().dialog,
            Dialog::Closed
        ));
        poll_job(app.world_mut());
        assert!(app.world().resource::<SaveLoad>().job.is_none());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn save_name_input_is_bounded_and_consumes_gameplay_shortcuts() {
        let mut app = app();
        app.add_message::<KeyboardInput>()
            .add_systems(Update, edit_name);
        open_save(app.world_mut());
        app.world_mut().resource_mut::<SaveLoad>().name.clear();
        let window = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Space,
            logical_key: bevy::input::keyboard::Key::Character("a".into()),
            state: ButtonState::Pressed,
            text: Some(format!("o1 path/../invalid:{}", "x".repeat(90)).into()),
            repeat: false,
            window,
        });
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        let saves = app.world().resource::<SaveLoad>();
        assert_eq!(saves.name.len(), MAX_NAME);
        assert!(!saves.name.contains(['/', ':', '.']));
        assert!(
            !app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Space)
        );
        assert!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused()
        );
    }

    #[test]
    #[ignore = "requires the validated Northern Italy V3 package"]
    fn free_play_opponent_restores_only_for_the_saved_human_country() {
        use ech_sim::FactionId;
        let choice = Scenario::ItalyFreePlay;
        let (mut game, _) = session::load_scenario(choice).unwrap();
        assert!(game.state().opponent().is_none());
        let human = FactionId::SideA;
        game.enable_free_play_opponent(human, false).unwrap();
        for _ in 0..16 {
            game.advance_one_tick();
        }
        let assets = session::asset_directory(choice).unwrap();
        let mut metadata = SaveMetadata {
            name: "Free Play opponent".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(game.state().map()),
            content_fingerprint: scenario_content_fingerprint(choice, assets.as_deref()).unwrap(),
            player_faction: game.player_faction(),
            objective_demo: None,
        };
        let directory = test_artifact_directory("free-play/ai-save");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("opponent.echsave");
        let snapshot = FrozenSimulation::capture(game.state()).unwrap();
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let mut loaded = load_candidate(&path).unwrap().simulation;
        assert_eq!(loaded.player_faction(), Some(human));
        assert_eq!(loaded.state().opponent(), game.state().opponent());
        for _ in 0..8 {
            assert_eq!(loaded.advance_one_tick(), game.advance_one_tick());
            assert_eq!(loaded.state(), game.state());
        }
        let canonical = metadata.content_fingerprint.clone();
        metadata.content_fingerprint = fingerprint_with_setup(
            choice,
            save_files::content_fingerprint(assets.as_deref()).unwrap(),
            ech_sim::free_play_legacy_crlf_fingerprint,
        );
        assert_ne!(metadata.content_fingerprint, canonical);
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let old = load_candidate(&path).unwrap();
        assert_eq!(old.identity.content_fingerprint, canonical);
        assert_eq!(old.simulation.player_faction(), Some(human));
        let mut changed = metadata.clone();
        changed.content_fingerprint = "f".repeat(64);
        let other = directory.join("changed-setup.echsave");
        save_files::write_save(&other, &changed, &snapshot, true).unwrap();
        assert!(load_candidate(&other).is_err());
        metadata.player_faction = Some(human.opposite());
        assert!(save_files::write_save(&path, &metadata, &snapshot, true).is_err());
        assert_eq!(
            load_candidate(&path).unwrap().simulation.player_faction(),
            Some(human)
        );
    }

    #[test]
    #[ignore = "requires the validated Northern Italy V3 package"]
    fn free_play_restores_battalion_loan_national_supply_and_selected_country() {
        use ech_sim::{
            BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CommandResult,
            FactionId, FormationId, GameCommand, UnitId,
        };
        let choice = Scenario::ItalyFreePlay;
        let (mut game, _) = session::load_scenario(choice).unwrap();
        let a = FactionId::SideA;
        let country = ech_sim::CountryId::legacy(a);
        let opening_supply = game.state().country(country).unwrap().national_supply;
        let loan = game
            .state()
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: a,
                action: BattleGroupAction::Create {
                    host: FormationId::new(112),
                    name: "Temporary regiment".into(),
                    loan_units: vec![UnitId::new(1001)],
                    duration_ticks: Some(12),
                },
            })
            .unwrap();
        assert!(loan.required_handoffs.is_empty());
        assert!(matches!(
            game.apply_player_command(&GameCommand::ApplyBattleGroup {
                preview: Box::new(loan),
                approved_handoffs: vec![],
            })
            .unwrap(),
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ));
        game.set_player_faction(FactionId::SideB);
        for _ in 0..5 {
            game.advance_one_tick();
        }
        let ledger = game.state().country(country).unwrap();
        let output = game
            .state()
            .production_report(country)
            .unwrap()
            .total_produced;
        assert!(output > 0 && ledger.delivered_supply() > 0);
        assert_eq!(
            ledger.national_supply + ledger.delivered_supply(),
            opening_supply + output
        );
        let assets = session::asset_directory(choice).unwrap();
        let mut metadata = SaveMetadata {
            name: "Free Play continuation".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(game.state().map()),
            content_fingerprint: scenario_content_fingerprint(choice, assets.as_deref()).unwrap(),
            player_faction: game.player_faction(),
            objective_demo: None,
        };
        let directory = test_artifact_directory("free-play/app-save");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("partial-cycle.echsave");
        let snapshot = FrozenSimulation::capture(game.state()).unwrap();
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let mut loaded = load_candidate(&path).unwrap();
        assert_eq!(loaded.choice, choice);
        assert_eq!(loaded.simulation.player_faction(), Some(FactionId::SideB));
        assert!(loaded.simulation.state().playable_encounter().is_none());
        assert_eq!(loaded.simulation.state().battle_groups().count(), 1);
        for _ in 0..12 {
            assert_eq!(loaded.simulation.state(), game.state());
            assert_eq!(
                loaded.simulation.advance_one_tick(),
                game.advance_one_tick()
            );
        }
        assert_eq!(loaded.simulation.state(), game.state());
        assert_eq!(loaded.simulation.state().battle_groups().count(), 0);
        metadata.scenario = Scenario::NationalResources.slug().into();
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        assert!(load_candidate(&path).err().unwrap().contains("fingerprint"));
    }

    #[test]
    fn country_sandbox_loads_spent_reserves_and_continues_its_partial_cycle() {
        use ech_sim::{CountryId, FactionId, GameCommand, PersonnelCategory, UnitId};
        let choice = crate::scenario_catalogue::from_alias("countries").unwrap();
        assert_eq!(session::scenario_from_slug(choice.slug()).unwrap(), choice);
        let assets = session::asset_directory(choice).unwrap().unwrap();
        assert!(assets.ends_with("assets/scenarios/northern_italy"));
        let imported = ech_core::imported_map::ImportedMap::load(&assets).unwrap();
        let mut state = ech_sim::build_national_resources_demo(imported.map).unwrap();
        let a = CountryId::legacy(FactionId::SideA);
        state
            .apply_country_command(
                a,
                &GameCommand::ConvertPersonnel {
                    issuing_faction: FactionId::SideA,
                    category: PersonnelCategory::Nco,
                    quantity: 1,
                },
            )
            .unwrap();
        let opening = state
            .unit_personnel_status(UnitId::new(1001))
            .unwrap()
            .actual;
        state.advance_ticks(5);
        let depleted = state.unit_personnel_status(UnitId::new(1001)).unwrap();
        assert!(depleted.actual.total() > opening.total());
        assert_eq!(state.country_personnel_pools(a).unwrap().raw, 39);
        assert_eq!(state.country(a).unwrap().national_supply, 0);
        assert!(state.unit_supply_status(UnitId::new(1001)).unwrap().stock > 0);
        assert_eq!(
            state.unit_supply_status(UnitId::new(1040)).unwrap().reason,
            ech_sim::SupplyAccessReason::NoConnection
        );
        let metadata = SaveMetadata {
            name: "Country B after supply cycle".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(state.map()),
            content_fingerprint: scenario_content_fingerprint(choice, Some(&assets)).unwrap(),
            player_faction: Some(FactionId::SideB),
            objective_demo: None,
        };
        let directory = test_artifact_directory("national-resources-v1/app-save");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("partial-cycle.echsave");
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let mut loaded = load_candidate(&path).unwrap().simulation;
        assert_eq!(
            loaded.controlled_country(),
            CountryId::legacy(FactionId::SideB)
        );
        for _ in 0..12 {
            assert_eq!(loaded.state(), &state);
            assert_eq!(state.advance_one_tick_detailed(), loaded.advance_one_tick());
        }
        assert_eq!(loaded.state(), &state);
    }

    #[test]
    fn actor_mismatch_rejects_even_integrity_valid_save_before_install() {
        // Sandbox saves intentionally allow either explicit actor. The fixed
        // encounter still binds its authored player to Side A.
        let choice = Scenario::ItalyEncounter;
        let assets = session::asset_directory(choice).unwrap().unwrap();
        let imported = ech_core::imported_map::ImportedMap::load(&assets).unwrap();
        let encounter =
            ech_sim::build_playable_encounter(imported.map, ech_sim::EncounterRules::default())
                .unwrap();
        let state = &encounter.state;
        let snapshot = FrozenSimulation::capture(state).unwrap();
        let mut metadata = SaveMetadata {
            name: "Wrong actor".into(),
            scenario: choice.slug().into(),
            map_fingerprint: ech_sim::map_fingerprint(state.map()),
            content_fingerprint: scenario_content_fingerprint(choice, Some(&assets)).unwrap(),
            player_faction: Some(ech_sim::FactionId::SideB),
            objective_demo: None,
        };
        let directory = test_artifact_directory("save-load-v1/app-validation");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("wrong-actor.echsave");
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        assert!(
            load_candidate(&path)
                .err()
                .expect("fixed-player encounter must reject the wrong actor")
                .contains("authority")
        );
        metadata.player_faction = Some(ech_sim::FactionId::SideA);
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let loaded = load_candidate(&path)
            .expect("the same integrity-valid encounter accepts its authored actor");
        assert_eq!(
            loaded.simulation.player_faction(),
            Some(ech_sim::FactionId::SideA)
        );
        assert_eq!(loaded.simulation.state(), state);
    }

    #[test]
    fn deleted_demo_source_round_trips_without_recreating_opening_orders() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy");
        let imported = ech_core::imported_map::ImportedMap::load(&assets).unwrap();
        let demo = ech_sim::build_objective_encounter(imported.map.clone()).unwrap();
        let context = SavedObjectiveDemo {
            player_formation: demo.player_formation,
            player_source: demo.player_source,
            focus: demo.focus,
            hold_target: demo.hold_target,
            capture_target: demo.capture_target,
        };
        let mut state = demo.state;
        state
            .apply_faction_command(
                ech_sim::FactionId::SideA,
                &ech_sim::GameCommand::DeleteFrontLineOrder {
                    issuing_faction: ech_sim::FactionId::SideA,
                    order_id: context.player_source,
                },
            )
            .unwrap();
        assert!(state.front_line_order(context.player_source).is_none());
        let metadata = SaveMetadata {
            name: "Deleted demo source".into(),
            scenario: "italy-objectives".into(),
            map_fingerprint: ech_sim::map_fingerprint(state.map()),
            content_fingerprint: save_files::content_fingerprint(Some(&assets)).unwrap(),
            player_faction: Some(ech_sim::FactionId::SideA),
            objective_demo: Some(context),
        };
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let directory = test_artifact_directory("save-load-v1/app-validation");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("deleted-demo-source.echsave");
        save_files::write_save(&path, &metadata, &snapshot, true).unwrap();
        let (decoded_metadata, decoded) = save_files::read_save(&path).unwrap();
        let restored = decoded.restore(imported.map).unwrap();
        validate_demo_context(&decoded_metadata, &restored).unwrap();
        assert!(
            restored
                .front_line_order(decoded_metadata.objective_demo.unwrap().player_source)
                .is_none()
        );
        assert_eq!(
            FrozenSimulation::capture(&restored)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            snapshot.canonical_bytes().unwrap()
        );
    }

    #[test]
    #[ignore = "opt-in wall-time evidence, without renderer or input device claims"]
    fn measure_save_load_idle_and_tick_adapter_overhead() {
        fn measured_app(state: ech_sim::GameState, enabled: bool, running: bool) -> App {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_millis(16),
                ))
                .add_message::<KeyboardInput>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<crate::simulation::CommandQueue>()
                .init_resource::<crate::simulation::CommandOutcome>()
                .init_resource::<crate::ui_theme::OperationalUiTheme>()
                .insert_resource(SimulationResource::new(state))
                .add_plugins(crate::clock::ClockPlugin);
            if enabled {
                app.add_plugins(SaveLoadPlugin);
            }
            if running {
                crate::clock::apply_clock_button(
                    &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
                    crate::clock::ClockButtonAction::SelectSpeed(crate::clock::SpeedLevel::Five),
                );
                crate::clock::apply_clock_button(
                    &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
                    crate::clock::ClockButtonAction::PauseToggle,
                );
            }
            for _ in 0..10 {
                app.update();
            }
            app
        }
        let ordinary = SimulationResource::provisional().state().clone();
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::new(30)).unwrap();
        let mut larger = ech_sim::build_provisional_scenario(map).unwrap();
        let occupied = larger
            .units()
            .map(ech_sim::Unit::position)
            .collect::<std::collections::BTreeSet<_>>();
        let coordinates = larger
            .map()
            .iter()
            .filter(|tile| tile.is_traversable() && !occupied.contains(&tile.coordinate()))
            .take(1_000)
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>();
        for (index, coordinate) in coordinates.into_iter().enumerate() {
            larger
                .insert_unit(ech_sim::Unit::new(
                    ech_sim::UnitId::new(50_000 + index as u32),
                    ech_sim::FactionId::SideA,
                    format!("Larger {index}"),
                    coordinate,
                    ech_sim::MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        FrozenSimulation::capture(&larger).unwrap();
        let mut csv =
            "fixture,mode,run,adapter_enabled,frames,cells,units,ticks,wall_ns,ns_per_frame\n"
                .to_owned();
        for (fixture, state) in [("ordinary", ordinary), ("larger", larger)] {
            for running in [false, true] {
                for run in 1..=3 {
                    let mut baseline_final = None;
                    for enabled in [false, true] {
                        let mut app = measured_app(state.clone(), enabled, running);
                        let before = app.world().resource::<SimulationResource>().state().clone();
                        let started = Instant::now();
                        for _ in 0..1_000 {
                            app.update();
                        }
                        let elapsed = started.elapsed().as_nanos();
                        let after = app.world().resource::<SimulationResource>().state();
                        if !running {
                            assert_eq!(after, &before);
                        }
                        if let Some(expected) = &baseline_final {
                            assert_eq!(after, expected);
                        } else {
                            baseline_final = Some(after.clone());
                        }
                        if enabled {
                            assert!(app.world().resource::<SaveLoad>().job.is_none());
                        }
                        let ticks =
                            after.clock().elapsed().value() - before.clock().elapsed().value();
                        csv.push_str(&format!(
                            "{fixture},{},{run},{enabled},1000,{},{},{ticks},{elapsed},{}\n",
                            if running { "ticking" } else { "paused" },
                            state.map().len(),
                            state.units().count(),
                            elapsed / 1_000
                        ));
                    }
                }
            }
        }
        let directory = test_artifact_directory("save-load-v1");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("app-adapter-overhead.csv"), &csv).unwrap();
        eprintln!("{csv}");
    }
}
