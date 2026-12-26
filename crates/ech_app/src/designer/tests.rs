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
    press(&mut app, Action::Add(LightArtillery));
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
            Action::Add(Infantry),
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
            Action::Company(CompanyKind::AntiTank),
            Action::Allocate(0),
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

#[test]
fn repeated_regiment_keeps_display_order_and_remainder_recipients() {
    let mut editor = Editor::default();
    editor.start(Division);
    editor.edit(Action::Group(Regiment)).unwrap();
    editor.edit(Action::Add(Infantry)).unwrap();
    for i in 0..12 {
        editor.edit(Action::Add(LightArtillery)).unwrap();
        editor.edit(Action::Move(i, true)).unwrap();
    }
    editor.edit(Action::Company(CompanyKind::AntiTank)).unwrap();
    editor.edit(Action::Allocate(0)).unwrap();
    editor.edit(Action::RepeatGroup).unwrap();
    let draft = editor.draft.as_ref().unwrap();
    assert_eq!(draft.summary().unwrap().battalions, 26);
    for group in draft.groups.iter().skip(1) {
        let infantry = group.battalions.last().unwrap();
        assert_eq!(infantry.kind, Infantry);
        let shares = group.company_shares(group.companies[0]);
        assert!(
            shares
                .iter()
                .any(|s| s.recipient == Some(infantry.id) && s.equipment == 1)
        );
    }
}

#[test]
fn five_by_five_artillery_is_editable_with_exact_ids() {
    let mut ed = Editor::default();
    ed.start(Division);
    assert!(ed.invalid.is_some());
    ed.edit(Action::Group(Regiment)).unwrap();
    for _ in 0..5 {
        ed.edit(Action::Add(LightArtillery)).unwrap();
    }
    for _ in 0..4 {
        ed.edit(Action::RepeatGroup).unwrap();
    }
    let summary = ed.summary.as_ref().unwrap();
    assert_eq!((summary.battalions, summary.artillery_guns), (25, 300));
    assert!(ed.invalid.is_none());
    assert!(!summary.warnings.is_empty());
    let last = ed.focus.unwrap();
    ed.edit(Action::MoveGroup(false)).unwrap();
    assert_eq!(
        ed.draft.as_ref().unwrap().groups.get(4).map(|g| g.id),
        Some(last)
    );
    ed.edit(Action::RemoveGroup).unwrap();
    assert_eq!(ed.summary.as_ref().unwrap().battalions, 20);
}

#[test]
fn deep_copies_preserve_organic_structure_and_slot_order() {
    let mut ed = Editor::default();
    ed.start(Division);
    ed.edit(Action::Group(Brigade)).unwrap();
    let brigade = ed.focus.unwrap();
    ed.edit(Action::Group(Regiment)).unwrap();
    ed.edit(Action::Add(Infantry)).unwrap();
    ed.edit(Action::Add(LightArtillery)).unwrap();
    ed.edit(Action::Move(1, false)).unwrap();
    assert_eq!(
        ed.current().unwrap().battalions.first().unwrap().kind,
        LightArtillery
    );
    ed.edit(Action::Company(CompanyKind::Medical)).unwrap();
    ed.select(brigade);
    ed.edit(Action::RepeatGroup).unwrap();
    assert_eq!(ed.summary.as_ref().unwrap().companies, 2);
    assert_eq!(ed.summary.as_ref().unwrap().battalions, 4);
    assert_ne!(ed.focus, Some(brigade));
    ed.edit(Action::RemoveGroup).unwrap();
    assert_eq!(ed.draft.as_ref().unwrap().groups.len(), 3);
    ed.select(brigade);
    let before = ed.draft.clone();
    assert!(ed.edit(Action::Group(Division)).is_err());
    assert_eq!(ed.draft, before);
}

#[test]
fn grid_shows_the_saved_division_and_changes_one_role_without_renumbering() {
    let mut app = app(FactionId::SideA);
    let root = TemplateSlotId(1);
    for action in [Action::Open, Action::New(Division), Action::Column(root)] {
        press(&mut app, action);
    }
    let palette = button(app.world_mut(), Action::Add(LightArtillery)).unwrap();
    for _ in 0..5 {
        press(&mut app, Action::Add(LightArtillery));
        assert_eq!(
            button(app.world_mut(), Action::Add(LightArtillery)),
            Some(palette)
        );
    }
    for _ in 0..4 {
        press(&mut app, Action::RepeatGroup);
    }
    press(&mut app, Action::Save);
    let original = draft(app.world()).unwrap().clone();
    for group in original.groups.iter().skip(1) {
        for i in 0..5 {
            assert!(button(app.world_mut(), Action::Slot(group.id, false, i)).is_some());
        }
    }
    let group = &original.groups[3];
    let different = Action::Slot(group.id, false, 2);
    press(&mut app, different);
    let before = draft(app.world()).unwrap().clone();
    assert_eq!(before, original);
    let quote = button(app.world_mut(), Action::Report(Report::Equipment)).unwrap();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert!(app.world().resource::<Designer>().editor.target.is_none());
    assert_eq!(
        button(app.world_mut(), Action::Report(Report::Equipment)),
        Some(quote)
    );
    press(&mut app, different);
    press(&mut app, Action::Add(Infantry));
    let mut expected = original;
    expected.groups[3].battalions[2].kind = Infantry;
    assert_eq!(draft(app.world()), Some(&expected));
    assert_eq!(
        app.world().resource::<Designer>().editor.summary.as_ref(),
        Some(&expected.summary().unwrap())
    );
    press(&mut app, Action::Save);
    assert_eq!(selected(app.world()).unwrap().version, 2);
}

#[test]
fn hierarchy_support_and_direct_slots_keep_separate_owners() {
    let mut app = app(FactionId::SideB);
    let root = TemplateSlotId(1);
    let brigade = TemplateSlotId(2);
    let regiment = TemplateSlotId(3);
    for action in [
        Action::Open,
        Action::New(Division),
        Action::Group(Brigade),
        Action::Expand(brigade),
        Action::Group(Regiment),
        Action::Slot(regiment, false, 0),
        Action::Add(Infantry),
        Action::Support,
        Action::Company(CompanyKind::AntiTank),
        Action::Allocate(0),
        Action::Slot(regiment, true, 0),
        Action::Company(CompanyKind::Medical),
        Action::Expand(brigade),
    ] {
        press(&mut app, action);
    }
    assert!(button(app.world_mut(), Action::Slot(regiment, false, 0)).is_none());
    assert!(button(app.world_mut(), Action::Support).is_none());
    press(&mut app, Action::Slot(root, false, 0));
    press(&mut app, Action::Add(LightArtillery));
    press(&mut app, Action::Expand(brigade));
    assert!(button(app.world_mut(), Action::Slot(regiment, false, 0)).is_some());
    press(&mut app, Action::Save);
    let design = draft(app.world()).unwrap();
    assert_eq!(design.groups[0].battalions[0].kind, LightArtillery);
    assert_eq!(design.groups[2].parent, Some(brigade));
    assert_eq!(design.groups[2].companies.len(), 1);
    let company = design.groups[2].companies[0];
    assert_eq!(company.kind, CompanyKind::Medical);
    assert_eq!(company.allocation, ech_sim::CompanyAllocation::Distributed);
}

#[test]
fn pages_bound_the_grid_without_losing_late_groups_or_battalions() {
    let mut app = app(FactionId::SideB);
    for action in [Action::Open, Action::New(Division), Action::Group(Regiment)] {
        press(&mut app, action);
    }
    for _ in 0..6 {
        press(&mut app, Action::Add(Infantry));
    }
    for _ in 0..5 {
        press(&mut app, Action::RepeatGroup);
    }
    let last = focused(app.world()).unwrap();
    assert!(button(app.world_mut(), Action::Slot(last, false, 0)).is_some());
    press(&mut app, Action::SlotPage(true));
    press(&mut app, Action::Slot(last, false, 5));
    press(&mut app, Action::Move(5, false));
    assert!(button(app.world_mut(), Action::Remove(4)).is_some());
    press(&mut app, Action::GroupPage(false));
    assert!(button(app.world_mut(), Action::Slot(last, false, 0)).is_none());
    press(&mut app, Action::GroupPage(true));
    press(&mut app, Action::Select(last));
    press(&mut app, Action::RemoveGroup);
    assert_eq!(
        draft(app.world()).unwrap().summary().unwrap().battalions,
        30
    );
    assert!(button(app.world_mut(), Action::GroupPage(true)).is_none());
}
