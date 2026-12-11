//! Opt-in renderer/production-handler evidence, not manual operating-system input.
use super::*;
use bevy::{
    app::AppExit,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::{fs, path::PathBuf, time::Instant};

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u32,
    baseline: Option<ech_sim::GameState>,
    previous: Instant,
    samples: Vec<(u32, u128)>,
    stage: u8,
    stage_frame: u32,
}
pub(super) fn install(app: &mut App) {
    let Some(directory) = std::env::var_os("ECH_PERSONNEL_CAPTURE") else {
        return;
    };
    assert!(
        std::env::var_os("ECH_SAVE_DIRECTORY").is_some(),
        "personnel capture requires isolated saves"
    );
    assert!(
        std::env::var_os("ECH_HUD_PREFS_DIRECTORY").is_some(),
        "personnel capture requires isolated preferences"
    );
    app.insert_resource(Probe {
        directory: directory.into(),
        frame: 0,
        baseline: None,
        previous: Instant::now(),
        samples: Vec::new(),
        stage: 0,
        stage_frame: 0,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_systems(Last, route);
}
fn capture(world: &mut World, name: &str) {
    let directory = world.resource::<Probe>().directory.clone();
    fs::create_dir_all(&directory).expect("isolated personnel evidence directory");
    let path = directory.join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("personnel renderer image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("personnel capture write");
        });
}
fn baseline(world: &mut World) {
    let state = world.resource::<SimulationResource>().state().clone();
    world.resource_mut::<Probe>().baseline = Some(state);
}
fn unchanged(world: &World) {
    assert_eq!(
        world.resource::<Probe>().baseline.as_ref(),
        Some(world.resource::<SimulationResource>().state()),
        "UI inspection changed authoritative state"
    );
}
fn press(world: &mut World, predicate: impl Fn(&Action) -> bool) {
    let entity = world
        .query::<(Entity, &Action, &UiButtonEnabled)>()
        .iter(world)
        .find_map(|(entity, action, enabled)| (enabled.0 && predicate(action)).then_some(entity))
        .expect("enabled personnel action");
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "personnel evidence action must be fully rendered"
    );
    world.entity_mut(entity).insert(Interaction::Pressed);
    super::interact(world);
    world.entity_mut(entity).insert(Interaction::None);
}
fn route(world: &mut World) {
    use crate::session::Scenario;
    let scenario = crate::session::active_scenario(world);
    if !matches!(
        scenario,
        Some(Scenario::PersonnelCommand | Scenario::NationalResources)
    ) {
        return;
    }
    world.resource_mut::<Probe>().frame += 1;
    let frame = world.resource::<Probe>().frame;
    {
        let mut probe = world.resource_mut::<Probe>();
        let now = Instant::now();
        let elapsed = now.duration_since(probe.previous).as_nanos();
        probe.previous = now;
        if frame > 40 {
            probe.samples.push((frame, elapsed));
        }
    }
    match frame {
        20 => {
            world
                .query::<&mut Window>()
                .single_mut(world)
                .expect("window")
                .resolution
                .set_scale_factor_override(Some(1.0));
            world
                .query::<&mut Window>()
                .single_mut(world)
                .expect("window")
                .resolution
                .set(1920., 1080.);
            world.resource_mut::<MapSelection>().select_unit(
                UnitId::new(1001),
                FactionId::SideA,
                false,
            );
            world.resource_mut::<InspectorState>().focus_unit();
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Selection);
            locate(world, FormationId::new(110));
            baseline(world);
        }
        60 => {
            unchanged(world);
            capture(world, "01-unit-inspector-1920");
        }
        80 => {
            press(world, |action| matches!(action, Action::OpenCommand));
        }
        110 => {
            unchanged(world);
            capture(world, "02-command-links-1920");
        }
        130 => {
            inspect(world, FormationId::new(110));
        }
        145 => {
            press(world, |action| matches!(action, Action::OpenCommand));
        }
        170 => {
            unchanged(world);
            capture(world, "03-division-organisation-1920");
        }
        190 => {
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Personnel);
        }
        380 => {
            unchanged(world);
            capture(world, "07-command-1280x720");
        }
        385 => {
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Personnel);
        }
        395 => {
            unchanged(world);
            capture(world, "08-personnel-summary-1280x720");
        }
        400 => {
            for (panel, mut scroll) in world
                .query::<(&HudPanel, &mut ScrollPosition)>()
                .iter_mut(world)
            {
                if *panel == HudPanel::Personnel {
                    scroll.y = 10_000.;
                }
            }
        }
        230 => {
            unchanged(world);
            capture(world, "04-faction-personnel-1920");
            press(world, |a| matches!(a, Action::Quantity(10)));
            press(world, |a| {
                matches!(a, Action::Convert(PersonnelCategory::Officer))
            });
        }
        250 => {
            assert!(world.resource::<CommandQueue>().is_empty());
            let pools = world
                .resource::<SimulationResource>()
                .state()
                .personnel_pools(FactionId::SideA)
                .expect("finite A pools");
            let before = world
                .resource::<Probe>()
                .baseline
                .as_ref()
                .expect("opening authority");
            let a = before
                .personnel_pools(FactionId::SideA)
                .expect("opening A pools");
            assert_eq!(
                pools,
                ech_sim::PersonnelPools::new(a.raw - 10, a.regular, a.ncos, a.officers + 10)
            );
            assert_eq!(
                world
                    .resource::<SimulationResource>()
                    .state()
                    .personnel_pools(FactionId::SideB),
                before.personnel_pools(FactionId::SideB)
            );
            baseline(world);
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Assignment);
        }
        290 => {
            unchanged(world);
            capture(world, "05-independent-hq-1920");
            let slot = world
                .resource::<PersonnelUi>()
                .candidates
                .iter()
                .position(|r| r.0 == FormationId::new(140))
                .expect("authored independent HQ");
            world.resource_mut::<PersonnelUi>().page = slot / PAGE_SIZE;
            press(
                world,
                |a| matches!(a,Action::Choose(i) if *i==slot%PAGE_SIZE),
            );
        }
        320 => {
            unchanged(world);
            capture(world, "06-eligible-parents-1920");
            press(world, |a| matches!(a, Action::Parent(0)));
        }
        300 => {
            for (panel, mut scroll) in world
                .query::<(&HudPanel, &mut ScrollPosition)>()
                .iter_mut(world)
            {
                if *panel == HudPanel::Assignment {
                    scroll.y = 10_000.;
                }
            }
        }
        340 => {
            assert!(
                !world
                    .resource::<SimulationResource>()
                    .state()
                    .independent_hq_alert(FactionId::SideA)
                    .ready
                    .contains(&FormationId::new(140))
            );
            baseline(world);
        }
        360 => {
            world
                .query::<&mut Window>()
                .single_mut(world)
                .expect("window")
                .resolution
                .set(1280., 720.);
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Command);
        }
        410 => {
            unchanged(world);
            capture(world, "09-personnel-controls-1280x720");
            press(world, |action| {
                matches!(action, Action::Switch(FactionId::SideB))
            });
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Assignment);
        }
        450 => {
            unchanged(world);
            capture(world, "10-side-b-hq-1280x720");
        }
        480 => {
            unchanged(world);
            crate::save_load::open_save(world);
            crate::save_load::probe_enter_save_name(world, "Personnel Native B");
            world.resource_mut::<Probe>().stage = 1;
        }
        _ => {}
    }
    let (stage, age) = {
        let probe = world.resource::<Probe>();
        (probe.stage, frame.saturating_sub(probe.stage_frame))
    };
    let next = match stage {
        1 if frame >= 500 => {
            crate::save_load::probe_submit_save(world);
            Some(2)
        }
        2 if age >= 20 && crate::save_load::probe_saved_notice(world) => {
            crate::save_load::probe_close_notice(world);
            crate::save_load::open_load(world);
            Some(3)
        }
        3 if age >= 20
            && crate::save_load::probe_select_named_load(world, "Personnel Native B") =>
        {
            Some(4)
        }
        4 if age >= 20 => {
            crate::save_load::probe_submit_load(world);
            Some(5)
        }
        5 if age >= 20 && crate::save_load::probe_loaded_notice(world) => {
            unchanged(world);
            assert_eq!(
                world.resource::<SimulationResource>().player_faction(),
                Some(FactionId::SideB)
            );
            crate::save_load::probe_close_notice(world);
            Some(6)
        }
        6 if age >= 20 => {
            // Load notices suspend ordinary session updates. Wait for the
            // restored HUD, then exercise its current-side assignment view.
            world
                .resource_mut::<HudLayout>()
                .open_details(HudDetails::Assignment);
            Some(7)
        }
        7 if age >= 20 => {
            unchanged(world);
            assert_eq!(world.resource::<PersonnelUi>().ready, 1);
            assert_eq!(
                world.resource::<PersonnelUi>().candidates,
                vec![(FormationId::new(240), true)]
            );
            let b_label = if scenario == Some(Scenario::NationalResources) {
                "B: Country"
            } else {
                "B: Personnel"
            };
            assert!(
                world
                    .query::<(&TopLabel, &Text)>()
                    .iter(world)
                    .any(|(label, text)| label.0 == HudDetails::Personnel && text.0 == b_label)
            );
            capture(world, "11-reloaded-side-b");
            Some(8)
        }
        8 if age >= 20 => {
            finish(world);
            None
        }
        _ => None,
    };
    if let Some(stage) = next {
        let mut probe = world.resource_mut::<Probe>();
        probe.stage = stage;
        probe.stage_frame = frame;
    }
    assert!(frame < 2400, "personnel capture/save/load timed out");
}

fn finish(world: &mut World) {
    unchanged(world);
    let probe = world.resource::<Probe>();
    let directory = probe.directory.clone();
    let mut csv = String::from("frame,inter_frame_ns\n");
    for (frame, elapsed) in &probe.samples {
        csv.push_str(&format!("{frame},{elapsed}\n"));
    }
    fs::write(directory.join("frame-times.csv"), csv).expect("frame timings");
    let mut samples = probe
        .samples
        .iter()
        .map(|(_, elapsed)| *elapsed)
        .collect::<Vec<_>>();
    samples.sort_unstable();
    let percentile = |fraction: usize| {
        samples
            .get(samples.len().saturating_sub(1) * fraction / 100)
            .copied()
            .unwrap_or(0) as f64
            / 1_000_000.
    };
    let report = format!(
        "PASS production personnel/assignment handlers, officer conversion, HQ assignment, controlled-faction switch, 1920x1080 and 1280x720 rendered captures.\nPASS authoritative equality across inspection, paging, resizing and side switching.\nPASS actual production Save/Load, unchanged full state and controlled Side B.\n{} render-frame intervals after warmup: median {:.3} ms, p95 {:.3} ms, max {:.3} ms. Includes resizing, screenshots and async persistence; one diagnostic route, not a universal frame-rate claim.\nFramework-injected handlers; manual OS input not tested.\n",
        samples.len(),
        percentile(50),
        percentile(95),
        percentile(100)
    );
    fs::write(directory.join("checks.txt"), report).expect("probe report");
    world.write_message(AppExit::Success);
}
