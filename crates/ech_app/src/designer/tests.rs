use super::*;
use bevy::window::PrimaryWindow;
use ech_sim::{
    BattalionType::{Infantry, LightArtillery},
    FactionId,
    FormationKind::{Brigade, Division, Regiment},
};

fn app(side: FactionId) -> App {
    let mut sim = SimulationResource::provisional();
    sim.set_player_faction(side);
    let mut app = App::new();
    app.insert_resource(sim)
        .init_resource::<UiInputCapture>()
        .init_resource::<CommandQueue>()
        .init_resource::<CommandOutcome>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<UiScale>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_message::<KeyboardInput>()
        .add_plugins(DesignerPlugin)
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
    let id = button(app.world_mut(), action)
        .unwrap_or_else(|| panic!("missing designer button {action:?}"));
    app.world_mut().entity_mut(id).insert(Interaction::Pressed);
    app.update();
    if let Ok(mut entity) = app.world_mut().get_entity_mut(id) {
        entity.insert(Interaction::None);
    }
    app.update();
}

#[test]
fn search_and_card_copy_preserve_history_and_cancel_keeps_the_draft() {
    let mut app = app(FactionId::SideA);
    for a in [
        Action::Open,
        Action::New(Regiment),
        Action::Slot(ROOT, false, 0),
        Action::Add(Infantry),
        Action::Save,
        Action::Library,
    ] {
        press(&mut app, a);
    }
    let original = TemplateKey {
        id: ech_sim::TemplateId(1),
        version: 1,
    };
    let filter = |app: &mut App, s: &str| {
        press(app, Action::Search);
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyM,
            logical_key: bevy::input::keyboard::Key::Character(s.into()),
            text: Some(s.into()),
            state: ButtonState::Pressed,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    };
    filter(&mut app, "gun");
    assert!(button(app.world_mut(), Action::Load(original)).is_none());
    filter(&mut app, "iNFanTry");
    assert!(button(app.world_mut(), Action::Load(original)).is_some());
    press(&mut app, Action::Copy(original));
    let copy = selected(app.world()).unwrap();
    assert_eq!(comparison(app.world()), Some(original));
    assert_ne!(original.id, copy.id);
    press(&mut app, Action::Slot(ROOT, false, 1));
    press(&mut app, Action::Add(Infantry));
    let before = draft(app.world()).cloned();
    press(&mut app, Action::Close);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    assert_eq!(draft(app.world()), before.as_ref());
    assert!(app.world().resource::<Designer>().discard.is_none());
    let library = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .templates();
    assert_eq!(library.revision(), 2);
    assert_eq!(
        library.get(original).unwrap().summary,
        library.get(copy).unwrap().summary
    );
}

#[test]
fn retained_controls_publish_duplicate_and_edit_both_countries() {
    for side in [FactionId::SideA, FactionId::SideB] {
        let mut app = app(side);
        let before = app.world().resource::<SimulationResource>().state().clone();
        for action in [
            Action::Open,
            Action::New(Regiment),
            Action::Slot(ROOT, false, 0),
            Action::Add(Infantry),
            Action::Slot(ROOT, false, 1),
            Action::Add(Infantry),
        ] {
            press(&mut app, action);
        }
        assert!(is_open(app.world()));
        assert_eq!(
            &before,
            app.world().resource::<SimulationResource>().state()
        );
        let id = button(app.world_mut(), Action::Save).unwrap();
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(Some(id), button(app.world_mut(), Action::Save));
        press(&mut app, Action::Save);
        let key = selected(app.world()).expect("admitted template");
        press(&mut app, Action::Duplicate);
        let copy = selected(app.world()).unwrap();
        assert_ne!(key.id, copy.id);
        assert_eq!(comparison(app.world()), Some(key));
        assert_eq!(focused(app.world()), Some(TemplateSlotId(1)));
        for action in [
            Action::Support,
            Action::Slot(ROOT, true, 0),
            Action::Company(CompanyKind::AntiTank),
            Action::Establish(ech_sim::CompanyAllocation::Distributed),
            Action::Save,
        ] {
            press(&mut app, action);
            assert_eq!(support_tab(app.world()), action != Action::Save);
        }
        let updated = selected(app.world()).unwrap();
        assert_eq!((updated.id, updated.version), (copy.id, 2));
        let sim = app.world().resource::<SimulationResource>();
        let library = sim.state().templates();
        let standard = library.get(key).unwrap();
        assert_eq!(Some(standard.owner), sim.strategic_country());
        assert_eq!(standard.summary.companies, 0);
        assert_eq!(library.get(copy).unwrap().summary, standard.summary);
        assert_eq!(library.get(updated).unwrap().summary.companies, 1);
        assert_eq!(sim.state().units().count(), before.units().count());
        press(&mut app, Action::Close);
        assert!(!is_open(app.world()));
        press(&mut app, Action::Open);
        press(&mut app, Action::Load(updated));
        assert!(draft(app.world()).is_some());
    }
}

#[test]
fn keyboard_rename_and_discard_keep_the_library_intact() {
    let mut app = app(FactionId::SideA);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F2);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert!(is_open(app.world()));
    press(&mut app, Action::New(Regiment));
    press(&mut app, Action::Slot(ROOT, false, 0));
    assert!(button(app.world_mut(), Action::Save).is_none());
    assert!(button(app.world_mut(), Action::Add(BattalionType::LightAntiTank)).is_none());
    press(&mut app, Action::Add(BattalionType::HeavyAntiTank));
    press(&mut app, Action::Rename);
    assert!(renaming(app.world()));
    let name = "3rd Alpine Regiment";
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::Digit3,
        logical_key: bevy::input::keyboard::Key::Character(name.into()),
        state: ButtonState::Pressed,
        text: Some(name.into()),
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
    press(&mut app, Action::Save);
    assert!(!renaming(app.world()));
    let key = selected(app.world()).unwrap();
    assert_eq!(draft(app.world()).unwrap().name, name);
    press(&mut app, Action::Slot(ROOT, false, 0));
    press(&mut app, Action::Remove(0));
    press(&mut app, Action::Close);
    press(&mut app, Action::Keep);
    assert!(button(app.world_mut(), Action::Save).is_none());
    press(&mut app, Action::Library);
    press(&mut app, Action::Discard);
    press(&mut app, Action::Load(key));
    assert_eq!(draft(app.world()).unwrap().summary().unwrap().battalions, 1);
    app.world_mut()
        .resource_mut::<SimulationResource>()
        .set_player_faction(FactionId::SideB);
    app.update();
    assert!(!is_open(app.world()));
    press(&mut app, Action::Open);
    assert!(button(app.world_mut(), Action::Load(key)).is_none());
}

const ROOT: TemplateSlotId = TemplateSlotId(1);

fn steps(app: &mut App, actions: impl IntoIterator<Item = Action>) {
    for action in actions {
        press(app, action);
    }
}

#[test]
fn direct_columns_form_real_regiments_then_upgrade_with_replacement_staff() {
    use Action::*;
    let mut app = app(FactionId::SideB);
    steps(&mut app, [Open, New(Division), Column(ROOT), Add(Infantry)]);
    let before = draft(app.world()).unwrap().clone();
    let first = before.groups[0].battalions[0].id;
    assert_eq!(before.summary().unwrap().hq_personnel.total(), 200);
    assert!(button(app.world_mut(), Add(Infantry)).is_none());
    steps(&mut app, [Slot(ROOT, false, 0), FormRegiment]);
    let regt = focused(app.world()).unwrap();
    assert!(button(app.world_mut(), Save).is_none());
    for i in 1..3 {
        press(&mut app, Slot(regt, false, i));
        assert!(button(app.world_mut(), Add(BattalionType::LightArmour)).is_none());
        press(&mut app, Add(Infantry));
    }
    assert!(button(app.world_mut(), Slot(regt, false, 3)).is_none());
    steps(
        &mut app,
        [
            Support,
            Slot(regt, true, 0),
            Company(CompanyKind::HqStaff),
            CloseChoices,
            Slot(regt, false, 3),
            Add(Infantry),
            Support,
            Slot(regt, true, 0),
        ],
    );
    assert!(button(app.world_mut(), Remove(0)).is_none());
    steps(&mut app, [CloseChoices, Upgrade, Save]);
    let updated = draft(app.world()).unwrap();
    assert_eq!(updated.groups[1].kind, Brigade);
    assert_eq!(updated.groups[1].battalions[0].id, first);
    assert_eq!(updated.summary().unwrap().hq_personnel.total(), 300);
    assert_eq!(updated.summary().unwrap().companies, 0);
}

#[test]
fn retained_grid_supports_25_guns_battalions_and_rejects_oversized_draft_copy() {
    use Action::*;
    let mut app = app(FactionId::SideA);
    steps(
        &mut app,
        [
            Open,
            New(Division),
            Slot(ROOT, true, 0),
            Company(CompanyKind::HqStaff),
            CloseChoices,
            Column(ROOT),
            Group(Brigade),
        ],
    );
    let first = focused(app.world()).unwrap();
    for i in 0..5 {
        steps(&mut app, [Slot(first, false, i), Add(LightArtillery)]);
    }
    for _ in 0..4 {
        press(&mut app, RepeatGroup);
    }
    assert!(button(app.world_mut(), RepeatGroup).is_none());
    let before = draft(app.world()).cloned();
    assert!(
        app.world_mut()
            .resource_mut::<Designer>()
            .editor
            .edit(RepeatGroup)
            .is_err()
    );
    assert_eq!(draft(app.world()), before.as_ref());
    press(&mut app, Save);
    let mut expected = draft(app.world()).unwrap().clone();
    let s = expected.summary().unwrap();
    assert_eq!((s.battalions, s.artillery_guns), (25, 300));
    assert!(!s.warnings.is_empty());
    for group in expected.groups.iter().skip(1) {
        for i in 0..5 {
            assert!(button(app.world_mut(), Slot(group.id, false, i)).is_some());
        }
    }
    let slot = Slot(expected.groups[3].id, false, 2);
    press(&mut app, slot);
    assert!(button(app.world_mut(), Add(Infantry)).is_none());
    let picker = button(app.world_mut(), Add(BattalionType::HeavyArtillery)).unwrap();
    app.update();
    assert_eq!(
        button(app.world_mut(), Add(BattalionType::HeavyArtillery)),
        Some(picker)
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert!(button(app.world_mut(), Add(BattalionType::HeavyArtillery)).is_none());
    assert_eq!(draft(app.world()), Some(&expected));
    steps(&mut app, [slot, Add(BattalionType::HeavyArtillery)]);
    expected.groups[3].battalions[2].kind = BattalionType::HeavyArtillery;
    assert_eq!(draft(app.world()), Some(&expected));
    steps(&mut app, [MoveGroup(false), RemoveGroup]);
    assert_eq!(
        draft(app.world()).unwrap().summary().unwrap().battalions,
        20
    );
}

#[test]
fn nested_brigade_requires_two_regiments_and_copies_support_without_renumbering() {
    use Action::*;
    use ech_sim::CompanyAllocation::{Distributed, PerBattalion};
    let mut app = app(FactionId::SideB);
    steps(
        &mut app,
        [Open, New(Division), Column(ROOT), Group(Brigade)],
    );
    let brigade = focused(app.world()).unwrap();
    steps(
        &mut app,
        [Expand(brigade), Column(brigade), Group(Regiment)],
    );
    let regiment = focused(app.world()).unwrap();
    steps(
        &mut app,
        [
            Slot(regiment, false, 0),
            Add(Infantry),
            Slot(regiment, false, 1),
            Add(Infantry),
            Slot(regiment, false, 1),
            Move(1, false),
            CloseChoices,
            Support,
            Slot(regiment, true, 0),
        ],
    );
    assert!(button(app.world_mut(), Company(CompanyKind::Medical)).is_none());
    assert!(button(app.world_mut(), Company(CompanyKind::HqStaff)).is_none());
    steps(
        &mut app,
        [Company(CompanyKind::Mortar), Establish(Distributed)],
    );
    let shared = draft(app.world()).unwrap().preview().unwrap();
    steps(
        &mut app,
        [Establish(PerBattalion), CloseChoices, RepeatGroup],
    );
    let twice = draft(app.world()).unwrap().summary().unwrap();
    assert_eq!((twice.companies, twice.battalions), (2, 4));
    assert!(twice.company_personnel.total() < 2 * shared.company_personnel.total());
    steps(
        &mut app,
        [Expand(brigade), Select(brigade), RepeatGroup, Save],
    );
    let d = draft(app.world()).unwrap();
    assert_eq!(d.summary().unwrap().battalions, 8);
    for group in d.groups.iter().filter(|g| g.kind == Regiment) {
        assert!(group.battalions[0].id > group.battalions[1].id);
        assert_eq!(group.companies[0].allocation, PerBattalion);
    }
}

#[test]
fn physical_support_uses_the_fifth_slot_and_does_not_displace_direct_battalions() {
    use Action::*;
    use ech_sim::CompanyAllocation::CentralBattalion;
    let mut app = app(FactionId::SideA);
    steps(
        &mut app,
        [
            Open,
            New(Division),
            Column(ROOT),
            Add(Infantry),
            Column(ROOT),
            Add(LightArtillery),
            Slot(ROOT, true, 0),
            Company(CompanyKind::Medical),
            Establish(CentralBattalion),
            CloseChoices,
        ],
    );
    for (i, k) in [
        CompanyKind::Signals,
        CompanyKind::Transport,
        CompanyKind::Supply,
    ]
    .into_iter()
    .enumerate()
    {
        steps(
            &mut app,
            [Slot(ROOT, true, i + 1), Company(k), CloseChoices],
        );
    }
    steps(
        &mut app,
        [Slot(ROOT, true, 4), Add(BattalionType::CombatEngineer)],
    );
    assert!(button(app.world_mut(), Slot(ROOT, true, 5)).is_none());
    steps(
        &mut app,
        [
            Slot(ROOT, false, 0),
            Move(0, true),
            Inspect,
            Action::Report(super::Report::Equipment),
            Collapse,
        ],
    );
    let d = draft(app.world()).cloned().unwrap();
    assert_eq!(d.groups[0].battalions[0].kind, LightArtillery);
    assert_eq!(d.capacity(ROOT).unwrap().support, 5);
    assert_eq!(d.capacity(ROOT).unwrap().combat, 2);
    assert!(button(app.world_mut(), Slot(ROOT, false, 0)).is_none());
    steps(&mut app, [Collapse, Save]);
    assert_eq!(draft(app.world()), Some(&d));
}

#[test]
fn scaled_drag_keeps_the_window_on_screen_and_preserves_a_picker() {
    use Action::*;
    let mut app = app(FactionId::SideB);
    app.init_resource::<ButtonInput<MouseButton>>();
    app.world_mut().resource_mut::<UiScale>().0 = 1.25;
    steps(&mut app, [Open, New(Regiment), Slot(ROOT, false, 0)]);
    let handle = button(app.world_mut(), Drag).unwrap();
    let before = draft(app.world()).cloned();
    let cursor = |app: &mut App, point| {
        let world = app.world_mut();
        world
            .query_filtered::<&mut Window, With<PrimaryWindow>>()
            .single_mut(world)
            .unwrap()
            .set_cursor_position(Some(point));
    };
    cursor(&mut app, Vec2::new(170., 68.));
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.world_mut()
        .entity_mut(handle)
        .insert(Interaction::Pressed);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
    cursor(&mut app, Vec2::new(1., 1.));
    app.update();
    assert_eq!(position(app.world()), Some(Vec2::new(0., 6.)));
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .blocks_map_pointer()
    );
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    app.world_mut().entity_mut(handle).insert(Interaction::None);
    app.update();
    assert_eq!(button(app.world_mut(), Drag), Some(handle));
    press(&mut app, Collapse);
    assert!(collapsed(app.world()));
    press(&mut app, Collapse);
    assert_eq!(popup(app.world()), Some((false, false, false)));
    assert_eq!(draft(app.world()), before.as_ref());
    assert_eq!(position(app.world()), Some(Vec2::new(0., 6.)));
    steps(&mut app, [Add(Infantry), Save]);
    assert_eq!(position(app.world()), Some(Vec2::new(0., 6.)));
}

#[test]
fn conversion_review_is_local_until_save_and_preserves_the_legacy_revision() {
    use Action::*;
    let side = FactionId::SideA;
    let mut app = app(side);
    let mut state = app.world().resource::<SimulationResource>().state().clone();
    let base = state.seed_legacy_regiment(CountryId::legacy(side)).unwrap();
    let old = state.templates().get(base).unwrap().draft.clone();
    app.insert_resource(SimulationResource::for_player(state, side));
    steps(&mut app, [Open, Load(base)]);
    assert_eq!(conversion(app.world()), Some((true, false)));
    assert!(button(app.world_mut(), Rename).is_none());
    assert!(button(app.world_mut(), Save).is_none());
    assert!(button(app.world_mut(), Duplicate).is_none());
    press(&mut app, Convert);
    assert_eq!(comparison(app.world()), Some(base));
    assert_eq!(conversion(app.world()), Some((false, true)));
    assert_eq!(draft(app.world()).unwrap().groups[0].kind, Brigade);
    assert_eq!(
        app.world()
            .resource::<SimulationResource>()
            .state()
            .templates()
            .revision(),
        1
    );
    press(&mut app, Save);
    assert_eq!(conversion(app.world()), Some((false, false)));
    let library = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .templates();
    assert_eq!(library.get(base).unwrap().draft, old);
    let key = selected(app.world()).unwrap();
    assert_eq!((key.id, key.version), (base.id, 2));
}

#[test]
fn manual_rebuild_can_split_roles_and_save_the_same_history_from_a_child() {
    use Action::*;
    let side = FactionId::SideB;
    let mut app = app(side);
    let mut state = app.world().resource::<SimulationResource>().state().clone();
    let base = state.seed_legacy_regiment(CountryId::legacy(side)).unwrap();
    let original = state.templates().get(base).unwrap().clone();

    // The fixed opening only seeds a uniform Regiment. Exercise the manual
    // review path with a mixed local copy, leaving the publication untouched.
    let mut mixed = original.clone();
    let regiment = &mut mixed.draft.groups[0];
    regiment.battalions.truncate(3);
    regiment.battalions[2].kind = LightArtillery;
    regiment.companies.push(ech_sim::SupportCompany {
        kind: CompanyKind::Mortar,
        allocation: ech_sim::CompanyAllocation::Central,
    });
    assert_eq!(
        mixed.conversion_draft(),
        Err(ech_sim::TemplateError::ManualConversion)
    );
    app.insert_resource(SimulationResource::for_player(state, side));
    press(&mut app, Open);
    {
        let mut ui = app.world_mut().resource_mut::<Designer>();
        ui.editor.load(&mixed);
        ui.redraw = true;
    }
    app.update();
    assert!(button(app.world_mut(), Convert).is_none());
    for kind in [Regiment, Brigade, Division] {
        assert!(button(app.world_mut(), Rebuild(kind)).is_some());
    }
    steps(
        &mut app,
        [
            Rebuild(Division),
            Column(ROOT),
            Add(LightArtillery),
            Column(ROOT),
            Group(Regiment),
        ],
    );
    let child = focused(app.world()).unwrap();
    assert_ne!(child, ROOT);
    steps(
        &mut app,
        [
            Slot(child, false, 0),
            Add(Infantry),
            Slot(child, false, 1),
            Add(Infantry),
            Support,
            Slot(child, true, 0),
            Company(CompanyKind::Mortar),
            CloseChoices,
        ],
    );
    assert_eq!(focused(app.world()), Some(child));
    assert_eq!(selected(app.world()), Some(base));
    assert_eq!(comparison(app.world()), Some(base));
    assert_eq!(conversion(app.world()), Some((false, true)));
    press(&mut app, Save);
    let key = selected(app.world()).unwrap();
    assert_eq!((key.id, key.version), (base.id, 2));
    let library = app
        .world()
        .resource::<SimulationResource>()
        .state()
        .templates();
    assert_eq!(library.get(base), Some(&original));
    let revised = library.get(key).unwrap();
    assert_eq!(revised.rules, ech_sim::TemplateRules::V2);
    assert_eq!(revised.draft.groups[0].kind, Division);
    assert_eq!(
        revised.draft.groups[1].companies,
        mixed.draft.groups[0].companies
    );
    assert_eq!(revised.summary.battalions, 3);
}
