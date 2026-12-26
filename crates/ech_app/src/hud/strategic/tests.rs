use super::*;
use bevy::ecs::system::RunSystemOnce;

#[test]
fn strip_and_tooltips_stay_inside_the_view_at_supported_scales() {
    for (w, h) in [
        (2560., 1440.),
        (1920., 1080.),
        (1280., 720.),
        (1024., 720.),
        (800., 600.),
    ] {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let size = Vec2::new(w, h) / scale;
            let mut strip = StripGeometry::default();
            strip.resize(size.x);
            let screen = Rect::from_corners(Vec2::ZERO, size);
            let clock = Rect::new((size.x - 388.).max(96.), 4., size.x - 8., 64.);
            for (index, (_, rect)) in strip.slots.iter().enumerate() {
                assert!(rect.intersect(clock).is_empty());
                assert!(screen.contains(rect.min) && screen.contains(rect.max));
                assert!(
                    strip.slots[..index]
                        .iter()
                        .all(|(_, other)| rect.intersect(*other).is_empty())
                );
                let tip = tooltip::bounds(*rect, size);
                assert!(screen.contains(tip.min) && screen.contains(tip.max));
                assert!(tip.height() > 0. && tip.width() > 0.);
            }
        }
    }
}

#[test]
fn templates_and_production_remain_neighbours_across_density_changes() {
    let mut strip = StripGeometry::default();
    for width in 640..=2560 {
        strip.resize(width as f32);
        let templates = strip.rect(TopControl::Designer).unwrap();
        let production = strip
            .rect(TopControl::Strategic(StrategicControl::Resource(
                ResourceKind::Military,
            )))
            .unwrap();
        assert_eq!(templates.min.y, production.min.y);
        assert_eq!(templates.min.x, production.max.x + 3.);
        assert_eq!(templates.height(), production.height());
        assert!(templates.height() >= 46. && templates.width() >= 76.);
        let clock = Rect::new(width as f32 - 388., 4., width as f32 - 8., 64.);
        for (index, (_, rect)) in strip.slots.iter().enumerate() {
            assert!(rect.intersect(clock).is_empty(), "clock at {width}");
            assert!(
                strip.slots[..index]
                    .iter()
                    .all(|(_, other)| rect.intersect(*other).is_empty()),
                "strip at {width}"
            );
        }
    }
}

#[test]
fn production_keeps_its_own_toggle_and_excludes_other_map_actions_from_tab() {
    use crate::industry::{self, Action};
    let mut world = World::new();
    let mut state = ech_sim::build_national_resources_demo(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    state
        .enable_equipment(&ech_sim::EquipmentSetup::default())
        .unwrap();
    let simulation = SimulationResource::for_player(state.clone(), ech_sim::FactionId::SideA);
    let owner = simulation.strategic_country().unwrap();
    let mut resources = NationalToolbar::default();
    resources.refresh(&simulation);
    world.insert_resource(resources);
    world.insert_resource(simulation);
    world.init_resource::<HudLayout>();
    world.init_resource::<OperationalUiTheme>();
    world.init_resource::<UiInputCapture>();
    world.init_resource::<ButtonInput<MouseButton>>();
    world.init_resource::<ButtonInput<KeyCode>>();
    world.init_resource::<industry::Industry>();
    let mut make = |role, y| {
        world
            .spawn((
                Button,
                role,
                UiButtonEnabled(true),
                BackgroundColor::default(),
                ComputedNode {
                    size: Vec2::new(100., 30.),
                    ..default()
                },
                UiGlobalTransform::from_xy(100., y),
                InheritedVisibility::VISIBLE,
            ))
            .id()
    };
    let map = make(TopControl::View, 10.);
    let templates = make(TopControl::Designer, 40.);
    let production = make(
        TopControl::Strategic(StrategicControl::Resource(ResourceKind::Military)),
        70.,
    );
    world
        .entity_mut(templates)
        .insert(crate::designer::Action::Open);
    world.entity_mut(production).insert(Action::Open);
    industry::open_stockpiles(&mut world, owner);
    world.run_system_once(workspace_buttons).unwrap();
    assert!(!world.get::<UiButtonEnabled>(templates).unwrap().0);
    assert!(world.get::<UiButtonEnabled>(production).unwrap().0);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Tab);
    world
        .run_system_once(crate::ui_theme::route_ui_input)
        .unwrap();
    assert_eq!(
        world.resource::<UiInputCapture>().focused_button(),
        Some(production)
    );
    assert_eq!(world.get::<Interaction>(map), Some(&Interaction::None));
    industry::reset(&mut world);
    world.run_system_once(workspace_buttons).unwrap();
    assert_eq!(
        crate::designer::button(&mut world, crate::designer::Action::Open),
        Some(templates)
    );
    assert_eq!(world.resource::<SimulationResource>().state(), &state);
}

#[test]
fn outside_press_closes_command_management_and_owns_map_gesture() {
    let mut w = World::new();
    let mut hud = HudLayout::default();
    hud.open_details(HudDetails::Assignment);
    hud.rects.insert(
        HudPanel::Assignment,
        Rect::from_corners(Vec2::new(8., 140.), Vec2::new(388., 700.)),
    );
    w.insert_resource(hud);
    w.init_resource::<tooltip::TooltipState>();
    w.init_resource::<UiInputCapture>();
    w.init_resource::<ButtonInput<KeyCode>>();
    let mut mouse = ButtonInput::default();
    mouse.press(MouseButton::Right);
    w.insert_resource(mouse);
    w.insert_resource(UiScale(1.));
    let mut window = Window::default();
    window.resolution.set(1280., 720.);
    window.set_cursor_position(Some(Vec2::new(800., 360.)));
    w.spawn((window, PrimaryWindow));
    w.run_system_once(tooltip::dismiss).unwrap();
    assert!(w.resource::<HudLayout>().browser_pane);
    assert!(w.resource::<UiInputCapture>().blocks_map_pointer());
}

#[test]
fn inspecting_a_notification_keeps_its_condition_and_country_context() {
    use ech_sim::FactionId;
    let (mut sim, _) =
        crate::session::load_scenario(crate::session::Scenario::PersonnelCommand).unwrap();
    let before = sim.state().clone();
    let mut notifications = Notifications::default();
    assert!(notifications.refresh(&sim, default()));
    let a = sim.strategic_country().unwrap();
    assert_eq!(notifications.stamp.unwrap().0, a);
    let n = notifications
        .get(NotificationKind::IndependentCommands)
        .unwrap();
    assert_eq!(
        n.count,
        crate::command_tray::independent_roots(sim.state(), a, default()).len()
    );
    let mut hud = HudLayout::default();
    hud.open_details(INDEPENDENT.destination);
    hud.open_browser();
    assert!(!notifications.refresh(&sim, default()));
    assert!(
        notifications
            .get(NotificationKind::IndependentCommands)
            .is_some()
    );
    sim.set_player_faction(FactionId::SideB);
    assert!(notifications.refresh(&sim, default()));
    assert_ne!(notifications.stamp.unwrap().0, a);
    assert_eq!(&before, sim.state());
}

#[test]
fn resource_keyboard_focus_shows_exact_value_and_activates_the_country_dock() {
    let (sim, _) =
        crate::session::load_scenario(crate::session::Scenario::NationalResources).unwrap();
    let original = sim.state().clone();
    let mut w = World::new();
    w.insert_resource(sim);
    w.init_resource::<HudLayout>();
    w.init_resource::<OperationalUiTheme>();
    w.init_resource::<Notifications>();
    w.init_resource::<NationalToolbar>();
    w.init_resource::<tooltip::TooltipState>();
    w.init_resource::<UiInputCapture>();
    w.init_resource::<ButtonInput<MouseButton>>();
    w.init_resource::<ButtonInput<KeyCode>>();
    w.init_resource::<Time>();
    w.init_resource::<AccumulatedMouseScroll>();
    w.insert_resource(UiScale(1.));
    w.spawn((Window::default(), PrimaryWindow));
    super::super::refresh_layout(&mut w);
    w.run_system_once(tooltip::setup).unwrap();
    w.run_system_once(refresh).unwrap();
    let id = w
        .spawn((
            Button,
            StrategicControl::Resource(ResourceKind::Manpower),
            HudAction::Details(HudDetails::Personnel),
            ComputedNode {
                size: Vec2::new(108., 28.),
                ..default()
            },
            UiGlobalTransform::from_xy(600., 15.),
            InheritedVisibility::VISIBLE,
            UiButtonEnabled(true),
        ))
        .id();
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
    w.run_system_once(crate::ui_theme::route_ui_input).unwrap();
    w.run_system_once(tooltip::update).unwrap();
    assert_eq!(w.resource::<UiInputCapture>().focused_button(), Some(id));
    assert_eq!(
        *w.query_filtered::<&Visibility, With<tooltip::Tooltip>>()
            .single(&w)
            .unwrap(),
        Visibility::Visible
    );
    assert!(
        w.query_filtered::<&Text, With<tooltip::TooltipText>>()
            .single(&w)
            .unwrap()
            .contains("Raw manpower  40")
    );
    w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    w.resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    w.run_system_once(crate::ui_theme::route_ui_input).unwrap();
    w.run_system_once(tooltip::dismiss).unwrap();
    super::super::handle_actions(&mut w);
    assert_eq!(w.resource::<HudLayout>().details(), HudDetails::Personnel);
    w.run_system_once(tooltip::update).unwrap();
    assert_eq!(
        *w.query_filtered::<&Visibility, With<tooltip::Tooltip>>()
            .single(&w)
            .unwrap(),
        Visibility::Hidden
    );
    assert_eq!(w.resource::<SimulationResource>().state(), &original);
}

#[test]
fn equipment_shortcuts_follow_the_current_account_and_restore_legacy_destinations() {
    use crate::industry::{self, Action};
    let state = ech_sim::build_national_resources_demo(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap(),
    )
    .unwrap();
    let mut world = World::new();
    world.init_resource::<NationalToolbar>();
    world.init_resource::<Notifications>();
    world.init_resource::<HudLayout>();
    world.init_resource::<OperationalUiTheme>();
    let mut game = state.clone();
    game.enable_equipment(&ech_sim::EquipmentSetup::default())
        .unwrap();
    world.insert_resource(SimulationResource::for_player(
        game,
        ech_sim::FactionId::SideA,
    ));
    let pairs = [
        (ResourceKind::Civilian, Action::Inspect),
        (ResourceKind::Military, Action::Open),
    ]
    .map(|(kind, action)| {
        let id = world
            .spawn((
                Button,
                StrategicControl::Resource(kind),
                HudAction::Details(kind.destination()),
                UiButtonEnabled(false),
                BackgroundColor::default(),
            ))
            .id();
        (id, action)
    });
    world.run_system_once(refresh).unwrap();
    world.run_system_once(display).unwrap();
    for (id, action) in pairs {
        assert_eq!(industry::button(&mut world, action), Some(id));
        assert!(world.get::<HudAction>(id).is_none());
    }
    world.insert_resource(SimulationResource::for_player(
        state,
        ech_sim::FactionId::SideA,
    ));
    world.run_system_once(refresh).unwrap();
    world.run_system_once(display).unwrap();
    for (id, action) in pairs {
        assert!(industry::button(&mut world, action).is_none());
        assert!(matches!(
            world.get::<HudAction>(id),
            Some(HudAction::Details(HudDetails::Personnel))
        ));
    }
}

#[test]
fn industry_alerts_need_sustained_draw_and_clear_after_interruption() {
    let mut p = ech_sim::ProductionReport {
        capacity: 4,
        assigned: 3,
        equipment_assigned: 0,
        daily_rate: 600,
        total_produced: 1800,
        recent: ech_sim::SupplyFlow {
            produced: 1800,
            delivered: 2000,
        },
        observed_ticks: 96,
        stable_ticks: 96,
        delivery_cycles: 24,
    };
    assert_eq!(IndustryAlert::new(p, 600).idle, 1);
    assert!(IndustryAlert::new(p, 600).critical);
    assert!(!IndustryAlert::new(p, 601).critical);
    assert!(IndustryAlert::new(p, 0).empty);
    assert!(!IndustryAlert::new(p, 0).critical);
    p.delivery_cycles = 23;
    assert!(p.endurance_days(1).is_none());
    p.delivery_cycles = 24;
    p.stable_ticks = 95;
    assert!(p.endurance_days(1).is_none());
    assert_eq!(
        StrategicControl::Notification(NotificationKind::Industry).destination(),
        HudDetails::Personnel
    );
}
