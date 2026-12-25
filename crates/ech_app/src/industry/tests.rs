use super::*;
use crate::strategic_resources::{NationalToolbar, ResourceKind};
use bevy::window::PrimaryWindow;
use ech_sim::{EquipmentFamily::*, EquipmentSetup, FactionId, UnitId};

fn sandbox(side: FactionId) -> SimulationResource {
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut state = ech_sim::build_national_resources_demo(map).unwrap();
    state
        .enable_equipment(&EquipmentSetup {
            shortages: vec![(UnitId::new(1001), InfantryEquipment, 4, 3)],
            ..default()
        })
        .unwrap();
    SimulationResource::for_player(state, side)
}

fn app(side: FactionId) -> App {
    let mut app = App::new();
    app.insert_resource(sandbox(side))
        .init_resource::<UiInputCapture>()
        .init_resource::<CommandQueue>()
        .init_resource::<CommandOutcome>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<UiScale>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(IndustryPlugin)
        .add_systems(
            PreUpdate,
            crate::clock::apply_queued_commands.in_set(crate::clock::AuthoritativeFrameBoundary),
        );
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.world_mut().spawn((
        Action::Open,
        Button,
        UiButtonEnabled(true),
        BackgroundColor::default(),
    ));
    app
}

fn press(app: &mut App, action: Action) {
    let id =
        button(app.world_mut(), action).unwrap_or_else(|| panic!("Missing control {action:?}"));
    app.world_mut().entity_mut(id).insert(Interaction::Pressed);
    app.update();
    if let Ok(mut entity) = app.world_mut().get_entity_mut(id) {
        entity.insert(Interaction::None);
    }
    app.update();
}

#[test]
fn equipment_production_controls_use_real_capacity_and_stockpiles_on_both_sides() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut app = app(side);
        let sim = app.world().resource::<SimulationResource>();
        let actor = sim.strategic_country().unwrap();
        let initial = sim.state().clone();
        let mut toolbar = NationalToolbar::default();
        assert!(toolbar.refresh(sim));
        assert!(!toolbar.refresh(sim));
        assert_eq!(
            toolbar.equipment_counter().unwrap().value,
            if side == FactionId::SideA {
                "1 short"
            } else {
                "Full"
            }
        );
        press(&mut app, Action::Open);
        assert!(is_open(app.world()));
        press(&mut app, Action::Stockpiles);
        assert!(on_stockpiles(app.world()));
        press(&mut app, Action::New);
        assert!(choosing(app.world()));
        for family in EquipmentFamily::ALL {
            assert!(button(app.world_mut(), Action::Create(family.model())).is_some());
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &initial
        );
        press(&mut app, Action::Create(InfantryEquipment.model()));
        let line = *app
            .world()
            .resource::<SimulationResource>()
            .state()
            .equipment_production(actor)
            .unwrap()
            .lines
            .keys()
            .next()
            .unwrap();
        assert!(button(app.world_mut(), Action::Factory(line, true)).is_none());
        press(&mut app, Action::Supply(false));
        press(&mut app, Action::Factory(line, true));
        press(&mut app, Action::Priority(line, true));
        let sim = app.world().resource::<SimulationResource>();
        let p = sim.state().production_report(actor).unwrap();
        assert_eq!((p.equipment_assigned, p.unassigned()), (1, 0));
        let data = &sim.state().equipment_production(actor).unwrap().lines[&line];
        assert_eq!((data.factories, data.priority), (1, 6));
        assert!(toolbar.refresh(sim));
        assert_eq!(
            toolbar.counter(ResourceKind::Military).unwrap().value,
            format!("{0}/{0}", p.capacity)
        );
        press(&mut app, Action::Close);
        for _ in 0..8 {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        press(&mut app, Action::Open);
        let state = app.world().resource::<SimulationResource>().state();
        let data = state.equipment_production(actor).unwrap().lines[&line];
        assert_eq!(data.completed, 1);
        assert_eq!(state.equipment_totals(actor, InfantryEquipment).produced, 1);
        press(&mut app, Action::Switch(line));
        assert!(
            button(
                app.world_mut(),
                Action::Change(line, InfantryEquipment.model())
            )
            .is_none()
        );
        press(&mut app, Action::Change(line, LightArtillery.model()));
        let switched = app
            .world()
            .resource::<SimulationResource>()
            .state()
            .equipment_production(actor)
            .unwrap()
            .lines[&line];
        assert_eq!(
            (switched.efficiency, switched.model),
            (data.switch_efficiency(), LightArtillery.model())
        );
        press(&mut app, Action::Retire(line));
        press(&mut app, Action::Confirm(line));
        let state = app.world().resource::<SimulationResource>().state();
        assert!(state.equipment_production(actor).unwrap().lines.is_empty());
        assert_eq!(state.production_report(actor).unwrap().unassigned(), 1);
        state.validate_equipment().unwrap();
    }
}

#[test]
fn equipment_production_closes_and_drops_stale_controls_on_actor_change() {
    let mut app = app(FactionId::SideA);
    press(&mut app, Action::Open);
    press(&mut app, Action::New);
    let stale = button(app.world_mut(), Action::Create(InfantryEquipment.model())).unwrap();
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .set_player_faction(FactionId::SideB);
    app.world_mut()
        .entity_mut(stale)
        .insert(Interaction::Pressed);
    app.update();
    assert!(!is_open(app.world()));
    assert!(app.world().get_entity(stale).is_err());
    let sim = app.world().resource::<SimulationResource>();
    assert!(
        sim.state()
            .equipment_production(sim.strategic_country().unwrap())
            .unwrap()
            .lines
            .is_empty()
    );
}
