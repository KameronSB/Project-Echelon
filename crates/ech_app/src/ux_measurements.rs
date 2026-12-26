//! Retained panel regression and opt-in CPU measurement. The two production
//! plugins handle actual button events and commands without layout or rendering.
use crate::{
    clock::{AuthoritativeFrameBoundary, apply_queued_commands},
    designer::{self, Action as Design},
    industry::{self, Action as Industry},
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    ui_button::{UiButton, UiInteraction},
    ui_theme::{OperationalUiTheme, UiButtonEnabled, UiInputCapture},
};
use bevy::{input::keyboard::KeyboardInput, prelude::*, window::PrimaryWindow};
use ech_sim::{
    BattalionType, CommandResult, CompanyAllocation, CompanyKind, CountryId, CountrySetup,
    CountryTemplate, EquipmentFamily, FactionId, FormationKind, FrozenSimulation, GameCommand,
    GameState, ProductionOrder, ProductionResult, ScenarioCountry, SupportCompany,
    TemplateBattalion, TemplateChange, TemplateDraft, TemplateGroup, TemplateSlotId,
};
use std::time::Instant;

fn guns(index: usize) -> TemplateDraft {
    let mut groups = vec![TemplateGroup {
        id: TemplateSlotId(1),
        parent: None,
        kind: FormationKind::Division,
        battalions: vec![],
        companies: vec![SupportCompany {
            kind: CompanyKind::HqStaff,
            allocation: CompanyAllocation::Central,
        }],
    }];
    for column in 0..5 {
        groups.push(TemplateGroup {
            id: TemplateSlotId(column + 2),
            parent: Some(TemplateSlotId(1)),
            kind: FormationKind::Brigade,
            battalions: (0..5)
                .map(|row| TemplateBattalion {
                    id: TemplateSlotId(7 + column * 5 + row),
                    kind: BattalionType::LightArtillery,
                })
                .collect(),
            companies: vec![],
        });
    }
    TemplateDraft {
        name: format!("Artillery Division {index:04}"),
        groups,
    }
}

fn fixture(side: FactionId, large: bool) -> App {
    let (capacity, supply, lines, templates) = if large {
        (10_000, 1_000, 32, 1_024)
    } else {
        (4, 3, 1, 16)
    };
    let map =
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration()).unwrap();
    let mut game = ech_sim::build_provisional_scenario(map).unwrap();
    let sources = ech_sim::personnel_command_supply_config();
    let mut catalogue = Vec::new();
    let mut setup = CountrySetup {
        version: 1,
        personnel: false,
        national_supply: true,
        countries: vec![],
        side_defaults: vec![],
        unit_owners: vec![],
        source_owners: vec![],
    };
    for source in &sources.sources {
        let faction = source.faction;
        let id = CountryId::legacy(faction);
        catalogue.push(CountryTemplate {
            id,
            name: format!("Country {faction:?}"),
            short_label: faction.technical_label().to_string(),
        });
        setup.countries.push(ScenarioCountry {
            id,
            faction,
            personnel: default(),
            automatic_conversion: false,
            national_supply: 10_000,
            civilian_factories: 0,
            military_factories: capacity,
        });
        setup.side_defaults.push((faction, id));
        setup.source_owners.push((source.id, id));
    }
    game.enable_supply(sources).unwrap();
    game.install_countries(&catalogue, &setup).unwrap();
    game.enable_equipment(&default()).unwrap();
    let actor = CountryId::legacy(side);
    let mut issue = |command| game.apply_country_command(actor, &command).unwrap();
    issue(GameCommand::SetSupplyFactories {
        issuing_faction: side,
        assigned: supply,
    });
    for index in 0..lines {
        let result = issue(GameCommand::EquipmentProduction {
            issuing_faction: side,
            order: ProductionOrder::Create {
                model: EquipmentFamily::InfantryEquipment.model(),
                factories: if index == 0 { capacity - supply } else { 0 },
                priority: 5,
            },
        });
        assert!(matches!(
            result,
            CommandResult::EquipmentProduction(ProductionResult::Applied(_))
        ));
    }
    for index in 0..templates {
        let result = issue(GameCommand::ChangeTemplate {
            issuing_faction: side,
            change: TemplateChange::Create(guns(index)),
        });
        assert!(matches!(result, CommandResult::TemplateChanged(_)));
    }
    assert_eq!(game.templates().latest(actor).count(), templates);
    let mut app = App::new();
    app.insert_resource(SimulationResource::for_player(game, side))
        .init_resource::<UiInputCapture>()
        .init_resource::<CommandQueue>()
        .init_resource::<CommandOutcome>()
        .init_resource::<OperationalUiTheme>()
        .init_resource::<UiScale>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_message::<KeyboardInput>()
        .add_plugins((designer::DesignerPlugin, industry::IndustryPlugin))
        .add_systems(
            PreUpdate,
            apply_queued_commands.in_set(AuthoritativeFrameBoundary),
        );
    let mut window = Window::default();
    window.resolution.set(1920., 1080.);
    app.world_mut().spawn((window, PrimaryWindow));
    app.world_mut().spawn((
        Design::Open,
        UiButton,
        UiButtonEnabled(true),
        BackgroundColor::default(),
    ));
    app.world_mut().spawn((
        Industry::Open,
        UiButton,
        UiButtonEnabled(true),
        BackgroundColor::default(),
    ));
    app.update();
    app
}

fn game(app: &App) -> &GameState {
    app.world().resource::<SimulationResource>().state()
}

// The isolated counting worker replaces this stub in its temporary copy.
fn allocation_totals() -> (u64, u64) {
    (0, 0)
}

#[derive(Default)]
struct Samples {
    elapsed: Vec<u128>,
    calls: u64,
    bytes: u64,
}

impl Samples {
    fn update(&mut self, app: &mut App) {
        let (calls, bytes) = allocation_totals();
        let start = Instant::now();
        app.update();
        let ns = start.elapsed().as_nanos();
        let (after_calls, after_bytes) = allocation_totals();
        self.elapsed.push(ns);
        self.calls += after_calls - calls;
        self.bytes += after_bytes - bytes;
    }

    fn press(&mut self, app: &mut App, id: Entity) {
        app.world_mut()
            .entity_mut(id)
            .insert(UiInteraction::Pressed);
        self.update(app);
        if let Ok(mut button) = app.world_mut().get_entity_mut(id) {
            button.insert(UiInteraction::None);
        }
        app.update();
    }

    fn industry(&mut self, app: &mut App, action: Industry) {
        let id = industry::button(app.world_mut(), action)
            .unwrap_or_else(|| panic!("missing {action:?}"));
        self.press(app, id);
    }

    fn design(&mut self, app: &mut App, action: Design) {
        let id = designer::button(app.world_mut(), action)
            .unwrap_or_else(|| panic!("missing {action:?}"));
        self.press(app, id);
    }

    fn report(mut self, phase: &str, app: &App) {
        self.elapsed.sort_unstable();
        let n = self.elapsed.len();
        let rank = |p: usize| self.elapsed[(n * p).div_ceil(100) - 1];
        let total: u128 = self.elapsed.iter().sum();
        let nodes = app.world().entities().len();
        println!(
            "UX phase={phase} n={n} total_ns={total} p50_ns={} p95_ns={} p99_ns={} max_ns={} entities={nodes} calls={} bytes={}",
            rank(50),
            rank(95),
            rank(99),
            rank(100),
            self.calls,
            self.bytes
        );
    }
}

fn retained(app: &mut App, phase: &str, frames: usize) {
    fn nodes(world: &mut World) -> Vec<Entity> {
        world
            .query_filtered::<Entity, With<Node>>()
            .iter(world)
            .collect()
    }
    let original = nodes(app.world_mut());
    let mut idle = Samples::default();
    for _ in 0..frames {
        idle.update(app);
    }
    assert_eq!(
        nodes(app.world_mut()),
        original,
        "idle {phase} rebuilt widgets"
    );
    idle.report(phase, app);
}

fn exercise(side: FactionId, large: bool, pairs: usize, frames: usize) {
    let mut app = fixture(side, large);
    let actor = CountryId::legacy(side);
    let before = game(&app).clone();
    let industry = before.equipment_production(actor).unwrap();
    let (&line, initial) = industry.lines.first_key_value().unwrap();
    let assigned = initial.factories;
    let digest = FrozenSimulation::capture(&before)
        .unwrap()
        .canonical_digest()
        .unwrap();
    println!("UX large={large} side={side:?} digest={digest}");
    retained(&mut app, "closed", frames);
    let mut open = Samples::default();
    let mut close = Samples::default();
    for _ in 0..pairs {
        open.industry(&mut app, Industry::Open);
        assert!(industry::is_open(app.world()));
        close.industry(&mut app, Industry::Close);
        assert!(!industry::is_open(app.world()));
    }
    close.report("production_close", &app);
    open.industry(&mut app, Industry::Open);
    open.report("production_open", &app);
    retained(&mut app, "production_idle", frames);
    let mut edit = Samples::default();
    for _ in 0..pairs {
        for add in [false, true] {
            edit.industry(&mut app, Industry::Factory(line, add));
            let report = game(&app).production_report(actor).unwrap();
            assert_eq!(report.unassigned(), u32::from(!add));
            assert_eq!(report.equipment_assigned, assigned - u32::from(!add));
        }
    }
    edit.report("factory_edit", &app);
    // V1.1 grouped controls. Exercise the last partial band as well as a full one.
    if large {
        let switch = industry::button(app.world_mut(), Industry::Switch(line)).unwrap();
        let mut grouped = Samples::default();
        for _ in 0..pairs {
            for target in [8_750, 9_000] {
                grouped.industry(&mut app, Industry::Allocate(Some(line), target));
                let report = game(&app).production_report(actor).unwrap();
                assert_eq!(report.equipment_assigned, target);
                assert_eq!(report.unassigned(), assigned - target);
                assert_eq!(
                    industry::button(app.world_mut(), Industry::Switch(line)),
                    Some(switch)
                );
            }
        }
        grouped.report("grouped_allocation", &app);
    }
    Samples::default().industry(&mut app, Industry::Close);
    game(&app).validate_equipment().unwrap();

    let mut open = Samples::default();
    let mut close = Samples::default();
    for _ in 0..pairs {
        open.design(&mut app, Design::Open);
        assert!(designer::is_open(app.world()));
        close.design(&mut app, Design::Close);
        assert!(!designer::is_open(app.world()));
    }
    close.report("library_close", &app);
    open.design(&mut app, Design::Open);
    open.report("library_open", &app);
    retained(&mut app, "library_idle", frames);
    let mut page = Samples::default();
    for _ in 0..pairs {
        page.design(&mut app, Design::LibraryPage(true));
        page.design(&mut app, Design::LibraryPage(false));
    }
    page.report("library_page", &app);
    // V1.1 filtered library. The only match is outside the original page.
    if large {
        let mut search = Samples::default();
        let mut clear = Samples::default();
        let last = before.templates().latest(actor).last().unwrap();
        for _ in 0..pairs {
            Samples::default().design(&mut app, Design::Search);
            let query = "Division 1023";
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyD,
                logical_key: bevy::input::keyboard::Key::Character(query.into()),
                state: bevy::input::ButtonState::Pressed,
                text: Some(query.into()),
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            search.update(&mut app);
            assert!(designer::button(app.world_mut(), Design::Load(last.key)).is_some());
            assert!(designer::button(app.world_mut(), Design::LibraryPage(true)).is_none());
            clear.design(&mut app, Design::Clear);
            assert!(designer::button(app.world_mut(), Design::LibraryPage(true)).is_some());
        }
        search.report("library_search", &app);
        clear.report("library_clear", &app);
    }
    let world = app.world_mut();
    let visible: Vec<_> = world
        .query::<&Design>()
        .iter(world)
        .filter_map(|a| {
            if let Design::Load(key) = a {
                Some(*key)
            } else {
                None
            }
        })
        .collect();
    assert!(
        (1..=16).contains(&visible.len()),
        "library rows must be bounded"
    );
    let key = visible[0];
    let mut open = Samples::default();
    let mut back = Samples::default();
    for _ in 0..pairs {
        open.design(&mut app, Design::Load(key));
        assert_eq!(designer::selected(app.world()), Some(key));
        back.design(&mut app, Design::Library);
        assert!(designer::draft(app.world()).is_none());
    }
    back.report("designer_back", &app);
    open.design(&mut app, Design::Load(key));
    open.report("designer_open", &app);
    retained(&mut app, "designer_idle", frames);
    let mut focus = Samples::default();
    for _ in 0..pairs {
        focus.design(&mut app, Design::Select(TemplateSlotId(2)));
        assert_eq!(designer::focused(app.world()), Some(TemplateSlotId(2)));
        focus.design(&mut app, Design::Root);
        assert_eq!(designer::focused(app.world()), Some(TemplateSlotId(1)));
    }
    focus.report("designer_focus", &app);
    let draft = designer::draft(app.world()).unwrap();
    assert_eq!(draft.summary().unwrap().artillery_guns, 300);
    assert_eq!(draft.summary().unwrap().personnel.total(), 15_764);

    // Keep the 25-Battalion design at full capacity. Price changes must
    // come from replacing one existing occupant, preserving its stable ID.
    let mut popup = Samples::default();
    let mut replace = Samples::default();
    let column = TemplateSlotId(2);
    for pair in 0..pairs {
        for kind in [BattalionType::HeavyArtillery, BattalionType::LightArtillery] {
            popup.design(&mut app, Design::Slot(column, false, 0));
            assert_eq!(designer::popup(app.world()), Some((false, false, true)));
            if pair == 0 && kind == BattalionType::HeavyArtillery {
                retained(&mut app, "designer_popup_idle", frames);
            }
            replace.design(&mut app, Design::Add(kind));
            assert_eq!(designer::popup(app.world()), None);
            let draft = designer::draft(app.world()).unwrap();
            let slot = draft.groups[1].battalions[0];
            assert_eq!((slot.id, slot.kind), (TemplateSlotId(7), kind));
            assert_eq!(draft.summary().unwrap().artillery_guns, 300);
        }
    }
    popup.report("designer_popup", &app);
    replace.report("designer_replace", &app);
    assert_eq!(
        designer::draft(app.world()),
        Some(&before.templates().get(key).unwrap().draft)
    );
    Samples::default().design(&mut app, Design::Close);
    if designer::is_open(app.world()) {
        Samples::default().design(&mut app, Design::Discard);
    }
    assert!(!designer::is_open(app.world()));
    assert!(app.world().resource::<CommandQueue>().is_empty());
    assert_eq!(game(&app), &before);
}

#[test]
fn production_and_designer_retain_widgets_and_preserve_both_countries() {
    exercise(FactionId::SideA, false, 1, 4);
    exercise(FactionId::SideB, true, 1, 4);
}

#[test]
#[ignore = "opt-in retained production and designer CPU measurements"]
fn retained_panel_measurement() {
    for large in [false, true] {
        exercise(FactionId::SideA, large, 100, 500);
    }
}
