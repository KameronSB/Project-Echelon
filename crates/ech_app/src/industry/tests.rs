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

#[test]
fn icon_allocations_are_absolute_retained_and_conserved_for_either_country() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut app = app(side);
        let actor = app
            .world()
            .resource::<SimulationResource>()
            .strategic_country()
            .unwrap();
        press(&mut app, Action::Open);
        press(&mut app, Action::New);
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
        let initial = app
            .world()
            .resource::<SimulationResource>()
            .state()
            .production_report(actor)
            .unwrap();
        let root = button(app.world_mut(), Action::Close).unwrap();
        // The national-resources fixture gives A two factories and B one.
        let release = Action::Allocate(None, 0);
        let supply = button(app.world_mut(), release).unwrap();
        let assign = Action::Allocate(Some(line), initial.capacity);
        assert!(button(app.world_mut(), assign).is_none());
        press(&mut app, release);
        press(&mut app, assign);
        let sim = app.world().resource::<SimulationResource>();
        let report = sim.state().production_report(actor).unwrap();
        assert_eq!(
            report.assigned + report.equipment_assigned,
            initial.capacity
        );
        assert_eq!(
            (report.equipment_assigned, report.unassigned()),
            (initial.capacity, 0)
        );
        assert!(command(sim, actor, Action::Allocate(None, initial.capacity)).is_none());
        assert!(command(sim, actor, Action::Allocate(Some(line), u32::MAX)).is_none());
        sim.state().validate_equipment().unwrap();
        assert_eq!(button(app.world_mut(), Action::Close), Some(root));
        assert!(app.world().get_entity(supply).is_ok());
        press(&mut app, Action::Allocate(Some(line), 0));
        press(&mut app, Action::Allocate(None, initial.capacity));
        let sim = app.world().resource::<SimulationResource>();
        assert_eq!(sim.state().production_report(actor).unwrap(), initial);
        sim.state().validate_equipment().unwrap();
    }
}

#[test]
fn visual_release_and_assignment_spend_only_the_funded_shift_on_each_side() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut app = app(side);
        let sim = app.world().resource::<SimulationResource>();
        let actor = sim.strategic_country().unwrap();
        let state = sim.state();
        let steel = state.equipment_production(actor).unwrap().steel;
        let supply = state.production_report(actor).unwrap();
        let top = button(app.world_mut(), Action::Open).unwrap();
        press(&mut app, Action::Open);
        // Empty-book shortcuts share the catalogue's ordinary Create action.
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
        press(&mut app, Action::Allocate(None, supply.capacity - 1));
        press(&mut app, Action::Allocate(Some(line), 1));
        app.world_mut().entity_mut(top).insert(Interaction::Pressed);
        app.update();
        assert!(!is_open(app.world()));
        for _ in 0..8 {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        let state = app.world().resource::<SimulationResource>().state();
        let book = state.equipment_production(actor).unwrap();
        assert_eq!((book.steel, book.consumed_steel), (steel - 2, 2));
        let data = book.lines[&line];
        assert_eq!((data.completed, data.progress, data.efficiency), (1, 1, 27));
        let after = state.production_report(actor).unwrap();
        assert_eq!(
            after.total_produced,
            u64::from(supply.capacity - 1) * u64::from(supply.daily_rate) / 12
        );
        state.validate_equipment().unwrap();
    }
}

#[test]
fn grouped_icons_reach_available_capacity_including_a_partial_group() {
    for capacity in [1, 4, 8, 9, 101, 10_000, u32::MAX] {
        for available in [0, 1, capacity / 3, capacity - 1, capacity] {
            let targets: Vec<_> = (0..=capacity.min(8))
                .map(|i| allocation::target(capacity, available, i))
                .collect();
            assert_eq!(targets.first(), Some(&0));
            assert!(targets.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(targets.contains(&available));
            assert!(targets.iter().all(|&n| n <= capacity));
        }
    }
    assert_eq!(allocation::target(10_000, 9_000, 7), 8_750);
    assert_eq!(allocation::target(10_000, 9_000, 8), 9_000);
}

#[test]
fn dock_clears_the_strip_and_windows_long_books() {
    for (width, height) in [(1280., 720.), (1920., 1080.), (2560., 1440.)] {
        let dock = view::bounds(Vec2::new(width, height), 130.);
        assert!((0.30..=0.35).contains(&(dock.width() / width)));
        assert!(dock.min.y > 130. && dock.max.y < height);
        let first = view::visible(0., dock.height(), 32);
        let last = view::visible(32. * 196. - dock.height(), dock.height(), 32);
        assert!(first.contains(&0) && first.len() < 12);
        assert!(last.contains(&31) && last.len() < 12);
    }
}
