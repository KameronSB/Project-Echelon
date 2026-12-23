//! Run the production camera, Auto policy, command boundary, clock and
//! regional cache without a display. Only the render target is synthetic.
use crate::{
    camera::{CameraFocusRequest, OperationalCameraPlugin, OperationalCameraSettings},
    clock::{ClockButtonAction, ClockControl, ClockPlugin, SpeedLevel, apply_clock_button},
    combat::CombatVisibilityPolicy,
    frontline::FrontLineToolState,
    macro_units::{MacroUnitCache, update_macro_cache},
    oob_panel::BrowserFont,
    operational_ui::FormationSelection,
    overview::{Overview, OverviewPlugin, OverviewResolved, ViewOverride, ZoomTier},
    selection::{MapSelection, player_order_recipients},
    session::ImportedTerrain,
    simulation::{CommandOutcome, CommandQueue, SimulationPlugin, SimulationResource},
    ui_theme::OperationalUiTheme,
};
use bevy::{
    camera::{CameraProjection, CameraUpdateSystems, ComputedCameraValues, RenderTargetInfo},
    input::{
        InputPlugin,
        mouse::{MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
    },
    prelude::*,
    window::PrimaryWindow,
};
use ech_sim::{
    FactionId, FormationId, FrozenSimulation, GameCommand, GameState, SaveMetadata, UnitId,
    decode_save, encode_save,
};
use std::time::Duration;

fn headless_target(mut query: Query<(&mut Camera, &mut Projection), With<Camera3d>>) {
    let (mut camera, mut projection) = query.single_mut().unwrap();
    let Projection::Orthographic(view) = &mut *projection else {
        panic!("orthographic camera")
    };
    view.update(1920., 1080.);
    camera.computed = ComputedCameraValues {
        clip_from_view: view.get_clip_from_view(),
        target_info: Some(RenderTargetInfo {
            physical_size: UVec2::new(1920, 1080),
            scale_factor: 1.,
        }),
        ..default()
    };
}

fn fixture(faction: FactionId, owner: FormationId) -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<FrontLineToolState>()
        .init_resource::<MapSelection>()
        .init_resource::<FormationSelection>()
        .init_resource::<CombatVisibilityPolicy>()
        .init_resource::<MacroUnitCache>()
        .insert_resource(BrowserFont(Handle::default()))
        .insert_resource(OperationalCameraSettings {
            default_zoom_scale: 0.4,
            maximum_zoom_scale: 5.,
            ..default()
        })
        .add_plugins((
            TransformPlugin,
            InputPlugin,
            SimulationPlugin,
            ClockPlugin,
            OperationalCameraPlugin,
            OverviewPlugin,
        ))
        .add_systems(PostUpdate, headless_target.in_set(CameraUpdateSystems))
        .add_systems(PostUpdate, update_macro_cache.before(OverviewResolved));
    let mut window = Window::default();
    window.resolution.set(1920., 1080.);
    let window = app.world_mut().spawn((window, PrimaryWindow)).id();
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .set_player_faction(faction);
    app.world_mut()
        .resource_mut::<FormationSelection>()
        .select(owner);
    app.update();
    (app, window)
}

fn game(world: &World) -> &GameState {
    world.resource::<SimulationResource>().state()
}

fn recipients(world: &World) -> Vec<UnitId> {
    player_order_recipients(
        game(world),
        world.resource::<FormationSelection>().iter(),
        world.resource::<MapSelection>().units().iter(),
    )
}

/// Exercise the public envelope as well as snapshot reconstruction. The
/// fixture is in-memory and never touches the player's save directory.
fn reload(state: &GameState, side: FactionId) -> GameState {
    let snapshot = FrozenSimulation::capture(state).unwrap();
    let metadata = SaveMetadata {
        name: "Offscreen movement".into(),
        scenario: "original".into(),
        map_fingerprint: snapshot.map_fingerprint().into(),
        content_fingerprint: "a".repeat(64),
        player_faction: Some(side),
        objective_demo: None,
    };
    let bytes = encode_save(&metadata, &snapshot).unwrap();
    let (decoded, frozen) = decode_save(&bytes).unwrap();
    assert_eq!(decoded, metadata);
    assert_eq!(encode_save(&decoded, &frozen).unwrap(), bytes);
    let restored = frozen.restore(state.map().clone()).unwrap();
    assert_eq!(&restored, state);
    restored
}

fn visible(world: &mut World, id: UnitId) -> bool {
    let state = game(world);
    let point = crate::offensive::world_cell(state, state.unit(id).unwrap().position()).unwrap();
    let (camera, pose) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    camera
        .world_to_viewport(pose, point)
        .is_ok_and(|p| camera.logical_viewport_rect().unwrap().contains(p))
}

#[test]
fn overview_wheel_keeps_both_sides_orders_through_offscreen_movement_and_reload() {
    use ZoomTier::*;
    for (side, division, defender) in [(FactionId::SideA, 110, 2004), (FactionId::SideB, 210, 1004)]
    {
        let owner = FormationId::new(division);
        let (mut app, window) = fixture(side, owner);
        let state = game(app.world());
        let roster = state.player_order_units(owner);
        assert_eq!(roster.len(), 10);
        assert_eq!(recipients(app.world()), roster);
        let target = state.unit(UnitId::new(defender)).unwrap().position();
        let command = GameCommand::PlayerOrder {
            unit_ids: roster.clone(),
            target,
            append: false,
        };
        let mut replay = SimulationResource::for_player(state.clone(), side);
        replay.apply_player_command(&command).unwrap();
        app.world_mut().resource_mut::<CommandQueue>().push(command);
        app.update();
        assert_eq!(game(app.world()), replay.state());
        let group = app
            .world()
            .resource::<CommandOutcome>()
            .player_order
            .as_ref()
            .unwrap();
        let admitted: Vec<_> = group.assigned.iter().map(|a| a.unit_id).collect();
        assert!(group.assigned.iter().any(|a| a.destination == target));
        assert!(
            admitted
                .iter()
                .all(|&id| replay.state().has_player_order(id))
        );
        let origin = replay.state().clone();
        assert!(
            admitted
                .iter()
                .copied()
                .any(|id| visible(app.world_mut(), id))
        );

        // Put all orders beyond even the regional viewport.
        app.world_mut().resource_mut::<CameraFocusRequest>().0 = Some(Vec3::new(-600., 1., 600.));
        app.update();
        assert_eq!(app.world().resource::<Overview>().tier(), Tactical);
        let mut visited = vec![Tactical];
        let mut moved = false;
        for i in 0..64 {
            if i == 4 {
                let mut clock = app.world_mut().resource_mut::<ClockControl>();
                apply_clock_button(&mut clock, ClockButtonAction::SelectSpeed(SpeedLevel::Four));
                apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
            }
            if i < 48 {
                app.world_mut().write_message(MouseWheel {
                    window,
                    unit: MouseScrollUnit::Line,
                    x: 0.,
                    y: if i < 24 { -1. } else { 1. },
                    phase: TouchPhase::Moved,
                });
            }
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_nanos(31_250_000));
            app.update();
            if i >= 4 {
                replay.advance_one_tick();
            }
            if i == 8 {
                replay = SimulationResource::for_player(reload(replay.state(), side), side);
            }
            assert_eq!(game(app.world()), replay.state(), "{side:?} frame {i}");
            assert_eq!(recipients(app.world()), roster);
            assert!(app.world().resource::<CommandQueue>().is_empty());
            assert!(
                app.world()
                    .resource::<FormationSelection>()
                    .iter()
                    .eq([owner])
            );
            let view = app.world().resource::<Overview>();
            assert_eq!(view.view_override, ViewOverride::Auto);
            if visited.last() != Some(&view.tier()) {
                visited.push(view.tier());
            }
            assert!(
                admitted
                    .iter()
                    .copied()
                    .all(|id| !visible(app.world_mut(), id))
            );
            let state = game(app.world());
            assert_eq!(state.front_line_orders().count(), 0);
            moved |= admitted.iter().any(|&id| {
                state.unit(id).unwrap().position() != origin.unit(id).unwrap().position()
            });
            // Rebuild a reference without focused invalidations, including
            // movements on the far side of the map and approaching contact.
            let mut fresh = MacroUnitCache::default();
            fresh.refresh(state, None, CombatVisibilityPolicy::default());
            let cached = app.world().resource::<MacroUnitCache>();
            assert_eq!(cached.summaries, fresh.summaries);
            assert_eq!(cached.local_formations, fresh.local_formations);
        }
        assert!(moved);
        assert_eq!(
            visited,
            [
                Tactical, Regiment, Division, Corps, Regional, Corps, Division, Regiment, Tactical
            ]
        );
        let mut clock = app.world_mut().resource_mut::<ClockControl>();
        apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
        app.world_mut().resource_mut::<CameraFocusRequest>().0 = Some(Vec3::ZERO);
        let resume = GameCommand::ResumePlan { unit_ids: roster };
        replay.apply_player_command(&resume).unwrap();
        app.world_mut().resource_mut::<CommandQueue>().push(resume);
        app.update();
        assert_eq!(game(app.world()), replay.state());
        assert!(
            admitted
                .iter()
                .all(|&id| !replay.state().has_player_order(id))
        );
        assert!(
            admitted
                .iter()
                .copied()
                .any(|id| visible(app.world_mut(), id))
        );
    }
}
