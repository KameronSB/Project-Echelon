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
    assert_eq!(ed.tree().get(4), Some(&last));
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
    assert_eq!(ed.tree().len(), 3);
    ed.select(brigade);
    let before = ed.draft.clone();
    assert!(ed.edit(Action::Group(Division)).is_err());
    assert_eq!(ed.draft, before);
}
