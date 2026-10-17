//! Opt-in measurements of the real retained widgets; no renderer is installed.
use super::*;
use bevy::{ecs::system::RunSystemOnce, ui::UiScale, window::PrimaryWindow};
use ech_sim::{
    FormationCapabilities, FormationKind, FormationRecord, FrozenSimulation, GameState,
    PersonnelConfig, PersonnelPools, SupplyOffReplacementPolicy,
};
use std::{path::PathBuf, time::Instant};

#[path = "../../../ech_sim/examples/support/personnel_fixture.rs"]
mod personnel_fixture;

const CHANGED_UPDATES: usize = 20;
const PAUSED_UPDATES: usize = 500;

fn scale_state(count: usize) -> GameState {
    let mut state = personnel_fixture::fixture(count).unwrap();
    let mut definition = state.oob().definition().clone();
    let hq = UnitId::new(count as u32 + 1);
    state
        .insert_unit(ech_sim::Unit::new_with_role(
            hq,
            FactionId::SideA,
            "UI scale parent HQ",
            ech_core::MicroHexCoord::new(0, 0),
            ech_sim::MovementProfile::ProvisionalGround,
            ech_sim::UnitRole::Headquarters,
        ))
        .unwrap();
    definition.formations.push(
        FormationRecord::new(
            FormationId::new(1_000_000),
            FormationKind::ArmyCorps,
            FactionId::SideA,
            "UI scale parent Corps",
            None,
            u16::MAX,
            None,
            Some(hq),
            true,
        )
        .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
    );
    state.install_order_of_battle(definition).unwrap();
    state
        .enable_personnel(PersonnelConfig::v1(
            [PersonnelPools::new(count as u64 * 100, 100, 10, 10); 2],
            SupplyOffReplacementPolicy::FriendlyTerritory,
        ))
        .unwrap();
    state.enable_named_commanders(0x0045_4348).unwrap();
    state
}

fn scale_world(state: GameState) -> (World, u128) {
    let mut world = World::new();
    world.insert_resource(SimulationResource::for_player(state, FactionId::SideA));
    world.init_resource::<HudLayout>();
    world.init_resource::<OperationalUiTheme>();
    world.init_resource::<PersonnelUi>();
    world.init_resource::<MapSelection>();
    world.init_resource::<FormationSelection>();
    world.init_resource::<InspectorState>();
    world.init_resource::<CommandQueue>();
    world.init_resource::<CommandOutcome>();
    world.init_resource::<crate::toolbar::ToolbarState>();
    world.init_resource::<UiInputCapture>();
    world.init_resource::<ButtonInput<KeyCode>>();
    world.insert_resource(UiScale(1.));
    let mut window = Window::default();
    window.resolution.set(1280., 720.);
    world.spawn((window, PrimaryWindow));
    world
        .resource_mut::<MapSelection>()
        .select_unit(UnitId::new(1), FactionId::SideA, false);
    world
        .resource_mut::<FormationSelection>()
        .select(FormationId::new(1));
    world.resource_mut::<InspectorState>().focus_formation();
    let start = Instant::now();
    world.run_system_once(setup).unwrap();
    crate::hud::refresh_layout(&mut world);
    (world, start.elapsed().as_nanos())
}

fn authority_digest(world: &World) -> String {
    FrozenSimulation::capture(world.resource::<SimulationResource>().state())
        .unwrap()
        .canonical_digest()
        .unwrap()
}

fn elapsed_update(world: &mut World) -> u128 {
    let start = Instant::now();
    update(world);
    start.elapsed().as_nanos()
}

fn samples_json(values: &[u128]) -> String {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let raw = values
        .iter()
        .map(u128::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"count\":{},\"median_ns\":{},\"p95_ns\":{},\"max_ns\":{},\"samples_ns\":[{}]}}",
        sorted.len(),
        sorted[sorted.len() / 2],
        sorted[sorted.len() * 95 / 100],
        sorted[sorted.len() - 1],
        raw
    )
}

#[test]
#[ignore = "opt-in retained UI scale measurement; writes isolated TEMP JSON"]
fn personnel_retained_ui_scale_measurement() {
    let mut measurements = Vec::new();
    let mut retained_entities = None;
    for count in [1_000, 10_000, 20_000] {
        let initial = scale_state(count);
        let named = initial.command_personnel_state().officers().count();
        for repeat in 0..3 {
            let (mut world, setup_ns) = scale_world(initial.clone());
            let entities = world.entities().len();
            assert!(entities < 1_000);
            assert_eq!(*retained_entities.get_or_insert(entities), entities);
            assert_eq!(world.query::<&Row>().iter(&world).count(), PAGE_SIZE);
            assert_eq!(world.query::<&ParentRow>().iter(&world).count(), PAGE_SIZE);
            assert_eq!(
                world
                    .query::<&Action>()
                    .iter(&world)
                    .filter(|a| matches!(a, Action::Child(_)))
                    .count(),
                PAGE_SIZE
            );
            for (panel, label) in [
                (HudDetails::Personnel, "Personnel"),
                (HudDetails::Command, "Command"),
                (HudDetails::Assignment, "Assignment"),
            ] {
                let before = authority_digest(&world);
                {
                    let mut ui = world.resource_mut::<PersonnelUi>();
                    ui.displayed = None;
                    ui.stamp = None;
                    ui.inspector_stamp = None;
                    ui.chosen = Some(FormationId::new(1));
                }
                let start = Instant::now();
                world.resource_mut::<HudLayout>().open_details(panel);
                crate::hud::refresh_layout(&mut world);
                update(&mut world);
                let cold_open_ns = start.elapsed().as_nanos();
                assert_eq!(before, authority_digest(&world));
                assert_eq!(selected_formation(&world), Some(FormationId::new(1)));
                if panel == HudDetails::Assignment {
                    let ui = world.resource::<PersonnelUi>();
                    assert!(!ui.candidates.is_empty());
                    assert_eq!(ui.parents, [FormationId::new(1_000_000)]);
                }

                // Mirror only the explicit commands. Equality after all widget
                // updates proves they add no authority or identity generation.
                let mut expected = world.resource::<SimulationResource>().state().clone();
                let mut changed = Vec::new();
                for _ in 0..CHANGED_UPDATES {
                    let command = GameCommand::ConvertPersonnel {
                        issuing_faction: FactionId::SideA,
                        category: PersonnelCategory::Officer,
                        quantity: 1,
                    };
                    let result = world
                        .resource_mut::<SimulationResource>()
                        .apply_player_command(&command)
                        .unwrap();
                    assert_eq!(
                        expected
                            .apply_faction_command(FactionId::SideA, &command)
                            .unwrap(),
                        result
                    );
                    changed.push(elapsed_update(&mut world));
                }
                assert_eq!(world.resource::<SimulationResource>().state(), &expected);
                let builds = world.resource::<PersonnelUi>().render_builds;
                let mut paused = Vec::new();
                for _ in 0..PAUSED_UPDATES {
                    paused.push(elapsed_update(&mut world));
                }
                assert_eq!(world.resource::<PersonnelUi>().render_builds, builds);
                assert_eq!(world.resource::<SimulationResource>().state(), &expected);
                assert_eq!(world.entities().len(), entities);
                assert!(world.resource::<CommandQueue>().is_empty());
                measurements.push(format!(
                    "{{\"physical_units\":{},\"named_officers\":{},\"repeat\":{},\"panel\":\"{}\",\"retained_entities\":{},\"row_pool\":{},\"parent_row_pool\":{},\"child_row_pool\":{},\"setup_ns\":{},\"cold_open_ns\":{},\"changed_revision\":{},\"unchanged_paused\":{},\"authority_unchanged_except_explicit_commands\":true}}",
                    count+1,named,repeat,label,entities,PAGE_SIZE,PAGE_SIZE,PAGE_SIZE,setup_ns,cold_open_ns,samples_json(&changed),samples_json(&paused)
                ));
            }
        }
    }
    let destination = std::env::var_os("ECH_PERSONNEL_UI_SCALE_OUTPUT").map_or_else(
        || std::env::temp_dir().join("ech-personnel-command-v1/personnel-ui-scale-debug.json"),
        PathBuf::from,
    );
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let result = format!(
        "{{\"profile\":\"{}\",\"conditions\":\"Windows x64, Rust 1.98.0 MSVC; 1280x720 configured window, UI scale 1; three repeats; timings are observations\",\"scope\":\"Actual personnel_ui::setup/update and HUD cold-open visibility refresh with retained Bevy Text/Node/Button entities. Changed revisions use explicit faction-authorised conversions before the timed widget update. Setup, cloning, simulation commands, equality and digest checks are outside update timings. No Bevy UI Layout, text shaping, rendering, GPU, input latency or large-world native GUI measurement.\",\"samples\":[{}]}}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        measurements.join(",\n")
    );
    std::fs::write(&destination, result).unwrap();
    println!(
        "Project Echelon retained UI measurement: {}",
        destination.display()
    );
}
