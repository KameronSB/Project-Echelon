//! Small Menu -> Loading -> Playing lifecycle; session caches reset at one boundary.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use crate::{
    scenario_catalogue::{ScenarioBrowser, ScenarioCatalogue, ScenarioGroup, reviews::Review},
    simulation::SimulationResource,
    ui_theme::OperationalUiTheme,
};
use bevy::{
    app::AppExit,
    ecs::{
        schedule::{ScheduleConfigs, ScheduleLabel},
        system::ScheduleSystem,
    },
    prelude::*,
};
use ech_core::imported_map::ImportedMap;
use ech_sim::DefensiveEncounterCase;
use std::path::PathBuf;

#[cfg(test)]
#[path = "scenario_browser_tests.rs"]
mod browser_tests;
#[path = "guided.rs"]
pub(crate) mod guided;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scenario {
    Original,
    Italy,
    ItalyEncounter,
    ItalyObjectives,
    ItalyCandidate,
    ItalyV3,
    ItalyV3Rivers,
    ItalyV3Supply,
    BattleGroupSupply,
    PersonnelCommand,
    NationalResources,
    ItalyFreePlay,
    ItalyV3Playable,
    ItalyV3Logistics,
    ItalyV3Defence(DefensiveEncounterCase),
}
impl Scenario {
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Italy => "italy",
            Self::ItalyEncounter => "italy-encounter",
            Self::ItalyObjectives => "italy-objectives",
            Self::ItalyCandidate => "italy-candidate",
            Self::ItalyV3 => "italy-v3",
            Self::ItalyV3Rivers => "italy-v3-rivers-v1",
            Self::ItalyV3Supply => "italy-v3-supply-v1",
            Self::BattleGroupSupply => ech_sim::BATTLE_GROUP_SUPPLY_DEMO_SCENARIO_ID,
            Self::PersonnelCommand => "italy-personnel-command-v1",
            Self::NationalResources => ech_sim::NATIONAL_RESOURCES_SCENARIO_ID,
            Self::ItalyFreePlay => ech_sim::FREE_PLAY_SCENARIO_ID,
            Self::ItalyV3Playable => ech_sim::V3_PLAYABLE_SCENARIO_ID,
            Self::ItalyV3Logistics => ech_sim::V3_LOGISTICS_SCENARIO_ID,
            Self::ItalyV3Defence(DefensiveEncounterCase::Adequate) => "italy-v3-defence-adequate",
            Self::ItalyV3Defence(DefensiveEncounterCase::Reinforcement) => "italy-v3-defence-gap",
            Self::ItalyV3Defence(DefensiveEncounterCase::Overextended) => {
                "italy-v3-defence-overextended"
            }
        }
    }

    pub(crate) fn is_v3(self) -> bool {
        matches!(
            self,
            Self::ItalyV3
                | Self::ItalyFreePlay
                | Self::ItalyV3Rivers
                | Self::ItalyV3Supply
                | Self::BattleGroupSupply
                | Self::ItalyV3Playable
                | Self::ItalyV3Logistics
                | Self::ItalyV3Defence(_)
        )
    }

    fn is_encounter(self) -> bool {
        matches!(
            self,
            Self::ItalyEncounter
                | Self::ItalyV3Playable
                | Self::ItalyV3Logistics
                | Self::ItalyObjectives
                | Self::ItalyV3Defence(_)
                | Self::ItalyV3Supply
                | Self::BattleGroupSupply
                | Self::PersonnelCommand
                | Self::NationalResources
        )
    }

    fn is_playable_encounter(self) -> bool {
        matches!(
            self,
            Self::ItalyEncounter | Self::ItalyV3Playable | Self::ItalyV3Logistics
        )
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Menu,
    Browsing,
    Replace(Scenario),
    Loading(Scenario, u8),
    Playing,
    Confirm,
}
#[derive(Resource)]
pub(crate) struct Session {
    phase: Phase,
    error: Option<String>,
    dirty: bool,
    direct: bool,
    active: Option<Scenario>,
}
#[derive(Resource, Default)]
struct Resets(Vec<fn(&mut World)>);
#[derive(ScheduleLabel, Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct SessionSetup;
#[derive(Component)]
struct Persistent;
#[derive(Component)]
struct MenuRoot;
#[derive(Component)]
struct MenuScrollViewport;
#[derive(Component)]
struct MenuCamera;
#[derive(Component)]
struct EncounterStatus;

fn intelligence_demo_enabled() -> bool {
    std::env::var("ECH_COMMANDER_DEMO").as_deref() == Ok("1")
}

fn free_play_opponent_requested() -> bool {
    std::env::var("ECH_FREE_PLAY_OPPONENT").as_deref() == Ok("1")
}

pub(crate) fn hud_objective_status(world: &World) -> String {
    let Some(simulation) = world.get_resource::<SimulationResource>() else {
        return String::new();
    };
    match active_scenario(world) {
        Some(choice) if choice.is_playable_encounter() => named_playable_status(
            simulation.state(),
            world.get_resource::<V3PlayablePresentation>(),
            world.get_resource::<crate::clock::ClockControl>().is_none_or(|clock| clock.is_paused()),
        ),
        Some(Scenario::ItalyObjectives) => objective_demo_status(simulation),
        Some(Scenario::ItalyFreePlay) if simulation.state().opponent().is_some() => crate::hud::opponent_status(simulation.state()),
        Some(Scenario::ItalyFreePlay) if intelligence_demo_enabled() => "COMMANDER INTELLIGENCE DEMO   ·   Free Play\nSelect 1st Infantry Division and open Intelligence. Choose Assisted, then advance one tick. The independent Regiment can request its Corps reserve.".into(),
        Some(Scenario::ItalyFreePlay) => "Free Play has no victory deadline. Open Country to manage your reserves or switch sides. Select a formation to give orders.".into(),
        Some(choice @ Scenario::ItalyV3Defence(_)) => encounter_status(choice, false),
        Some(Scenario::ItalyV3Supply) => crate::supply::scenario_description().into(),
        Some(Scenario::BattleGroupSupply) => battle_group_supply_description().into(),
        Some(Scenario::PersonnelCommand) => "PERSONNEL AND COMMAND SANDBOX v1\nUse Personnel for finite reserves and conversion, HQ for assignments, and Inspect for staffing and named command links. Replacements require a friendly connection and do not arrive during combat or routing. Explicit Sandbox controls permit A/B switching.".into(),
        Some(Scenario::NationalResources) => "COUNTRIES AND NATIONAL RESOURCES\nOpen Country to inspect the controlled country's reserves and convert raw manpower. Advance four ticks for the first supply cycle. Inspect unit 1001 at (-1,0) for connected replacements and unit 1040 at (-8,6) for isolation. Use the sandbox control in Country to inspect B.".into(),
        _ => "No scenario objective. Select a friendly frontline, then use Objectives to author an operation.".into(),
    }
}
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum Action {
    Scenarios,
    Group(ScenarioGroup),
    ToggleDetails,
    SelectScenario(Scenario),
    Back,
    Start(Scenario),
    Review(Review),
    GuidedReview(Review),
    SelectReview(Review),
    ReviewCategory(crate::scenario_catalogue::reviews::Category),
    ReviewSearch,
    ClearReviewSearch,
    BrowseBattleGroups,
    NextReview(Review),
    Quit,
    Return,
    Discard,
    Cancel,
    Overview,
    TerrainOnly,
    RestartEncounter,
    Save,
    Load,
    ChooseFaction(ech_sim::FactionId),
    ChooseOpponent(bool),
    ChooseOpponentPosture(ech_sim::ForcePosture),
}
#[derive(Resource, Default)]
pub(crate) struct ImportedTerrain(pub(crate) Option<ImportedMap>);

/// Client-local guidance for the current prepared opening; reset on replacement,
/// return to menu or saved-game installation.
#[derive(Resource, Default)]
pub(crate) struct ActiveReview(pub(crate) Option<Review>);

/// Derived once at session installation from validated immutable map records.
/// It is a display cache; simulation objectives retain their exact coordinates.
#[derive(Resource, Default)]
pub(crate) struct V3PlayablePresentation(pub(crate) Option<ech_sim::NamedObjectiveBinding>);

fn cache_v3_playable_presentation(world: &mut World, choice: Scenario) {
    let binding = if matches!(
        choice,
        Scenario::ItalyV3Playable | Scenario::ItalyV3Logistics
    ) {
        world
            .resource::<ImportedTerrain>()
            .0
            .as_ref()
            .and_then(|imported| ech_sim::v3_playable_objective(imported).ok())
    } else {
        None
    };
    // Fresh construction and isolated restore both validate this binding before
    // installation; this cache performs no routing, commands or state mutation.
    world.insert_resource(V3PlayablePresentation(binding));
}

pub(crate) fn base_session_playing(session: Option<Res<Session>>) -> bool {
    session.is_none_or(|s| s.phase == Phase::Playing)
}
pub(crate) fn playing(
    session: Option<Res<Session>>,
    saves: Option<Res<crate::save_load::SaveLoad>>,
) -> bool {
    base_session_playing(session) && saves.is_none_or(|s| !s.blocks_gameplay())
}

pub(crate) fn active_scenario(world: &World) -> Option<Scenario> {
    world.get_resource::<Session>().and_then(|s| s.active)
}

pub(crate) fn scenario_allows_sandbox_control(choice: Scenario) -> bool {
    matches!(
        choice,
        Scenario::PersonnelCommand | Scenario::NationalResources | Scenario::ItalyFreePlay
    ) || crate::scenario_catalogue::definition(choice)
        .player
        .is_none()
}

pub(crate) fn sandbox_control_allowed(world: &World) -> bool {
    active_scenario(world).is_some_and(scenario_allows_sandbox_control)
}

#[cfg(test)]
pub(crate) fn install_control_switch_test_session(world: &mut World) {
    world.insert_resource(Session {
        phase: Phase::Playing,
        error: None,
        dirty: false,
        direct: false,
        active: Some(Scenario::PersonnelCommand),
    });
    world.init_resource::<ScenarioBrowser>();
}

/// A local switch cannot revoke the opponent's grant. Only the explicit
/// handover below can admit the AI side as a new player.
pub(crate) fn switch_controlled_faction(world: &mut World, faction: ech_sim::FactionId) {
    if !sandbox_control_allowed(world)
        || world
            .resource::<SimulationResource>()
            .state()
            .opponent()
            .is_some()
    {
        return;
    }
    world
        .resource_mut::<SimulationResource>()
        .set_player_faction(faction);
    crate::personnel_ui::reset_controlled_faction(world);
    crate::command_tray::close(world);
    world.insert_resource(crate::command_cards::CorpsCommandCardCache::default());
    world.insert_resource(crate::command_cards::CorpsCommandCardPointerCapture::default());
    if let Some(mut browser) = world.get_resource_mut::<ScenarioBrowser>() {
        browser.controlled_faction = faction;
    }
    world.insert_resource(crate::selection::MapSelection::default());
    world.insert_resource(crate::selection::SelectionGroups::default());
    world.insert_resource(crate::operational_ui::FormationSelection::default());
    world.insert_resource(crate::operational_ui::InspectorState::default());
    world.insert_resource(crate::simulation::CommandQueue::default());
    world.insert_resource(crate::simulation::CommandOutcome::default());
    crate::hud::clear_controlled_faction_feedback(world);
    world.insert_resource(crate::toolbar::ToolbarState::default());
    world.insert_resource(crate::toolbar::ActiveMapTool::None);
    world.insert_resource(crate::frontline::FrontLineToolState::default());
    world.insert_resource(crate::offensive::OffensiveTool::default());
    world.insert_resource(crate::defensive::DefensivePanel::default());
    world.insert_resource(crate::relocation::RelocationUi::default());
    world.insert_resource(crate::battle_groups::BattleGroupUi::default());
    crate::designer::reset(world);
    crate::industry::reset(world);
    world.insert_resource(crate::frontline_objective::ObjectiveTool::default());
    world.insert_resource(crate::combat::CombatPanelState::default());
    world.insert_resource(crate::oob_panel::OobPanelState::for_player(faction));
    if let Some(mut input) = world.get_resource_mut::<crate::ui_theme::UiInputCapture>() {
        input.reset_session();
    }
    world.resource_mut::<Session>().dirty = true;
}

/// Recheck the paused host and current grant on the actual interaction.
/// A failed handover leaves the current session and queued commands intact.
pub(crate) fn take_over_opponent(
    world: &mut World,
    target: ech_sim::FactionId,
) -> Result<(), String> {
    if active_scenario(world) != Some(Scenario::ItalyFreePlay)
        || menu_visible(world)
        || !world
            .get_resource::<crate::clock::ClockControl>()
            .is_some_and(|clock| clock.is_paused())
    {
        return Err("Pause Free Play before taking control.".into());
    }
    world
        .resource_mut::<SimulationResource>()
        .take_over_opponent(target)?;
    switch_controlled_faction(world, target);
    Ok(())
}

pub(crate) fn menu_visible(world: &World) -> bool {
    world
        .get_resource::<Session>()
        .is_some_and(|s| s.phase != Phase::Playing)
}

pub(crate) fn menu_camera(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<Entity, With<MenuCamera>>()
        .iter(world)
        .next()
}
pub(crate) fn playing_encounter(world: &World) -> bool {
    world.get_resource::<Session>().is_some_and(|session| {
        session.phase == Phase::Playing
            && matches!(session.active, Some(Scenario::ItalyV3Defence(_)))
    })
}

pub(crate) fn restart_encounter(world: &mut World) {
    if let Some(choice) = world
        .resource::<Session>()
        .active
        .filter(|choice| choice.is_encounter())
    {
        let mut session = world.resource_mut::<Session>();
        session.phase = Phase::Loading(choice, 0);
        session.error = None;
        session.dirty = true;
    }
}
/// Tests without a Session retain ordinary Bevy Startup and always-on systems.
pub(crate) trait SessionAppExt {
    fn init_session_resource<R: Resource + FromWorld>(&mut self) -> &mut Self;
    fn session_asset<R: Resource>(&mut self) -> &mut Self;
    fn add_session_systems<M>(
        &mut self,
        schedule: impl ScheduleLabel,
        systems: impl IntoScheduleConfigs<ScheduleSystem, M>,
    ) -> &mut Self;
}
impl SessionAppExt for App {
    fn session_asset<R: Resource>(&mut self) -> &mut Self {
        if let Some(mut resets) = self.world_mut().get_resource_mut::<Resets>() {
            resets.0.push(|world| {
                world.remove_resource::<R>();
            });
        }
        self
    }

    fn init_session_resource<R: Resource + FromWorld>(&mut self) -> &mut Self {
        self.init_resource::<R>();
        if let Some(mut resets) = self.world_mut().get_resource_mut::<Resets>() {
            resets.0.push(|world| {
                world.remove_resource::<R>();
                world.init_resource::<R>();
            });
        }
        self
    }
    fn add_session_systems<M>(
        &mut self,
        schedule: impl ScheduleLabel,
        systems: impl IntoScheduleConfigs<ScheduleSystem, M>,
    ) -> &mut Self {
        let systems: ScheduleConfigs<ScheduleSystem> = systems.into_configs();
        if self.world().contains_resource::<Session>() && schedule.intern() == Startup.intern() {
            self.add_systems(SessionSetup, systems)
        } else {
            self.add_systems(
                schedule,
                systems.run_if(playing).run_if(crate::industry::inactive),
            )
        }
    }
}
pub(crate) struct SessionPlugin;
impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        let probe = std::env::vars_os().any(|(k, _)| {
            let key = k.to_string_lossy();
            key != "ECH_SCENARIO_PROBE"
                && key != "ECH_SAVE_LOAD_PROBE"
                && key.starts_with("ECH_")
                && (key.ends_with("_PROBE") || key == "ECH_BATTLE_DEMO")
        });
        let choice =
            std::env::args().find_map(|a| a.strip_prefix("--scenario=").map(str::to_owned));
        let direct = probe || choice.as_deref() == Some("original");
        let phase = if direct {
            Phase::Playing
        } else {
            imported_choice(choice.as_deref())
                .map_or(Phase::Menu, |choice| Phase::Loading(choice, 0))
        };
        let mut browser = ScenarioBrowser::default();
        // Explicit CLI defaults apply only to a fresh Free Play launch.
        // Restored games install their saved actor and controller together.
        if matches!(phase, Phase::Loading(Scenario::ItalyFreePlay, _)) {
            browser.computer_opponent = free_play_opponent_requested();
            if std::env::var("ECH_FREE_PLAY_SIDE").is_ok_and(|s| s.eq_ignore_ascii_case("B")) {
                browser.controlled_faction = ech_sim::FactionId::SideB;
            }
        }
        if let Some(faction) = std::env::args().find_map(|arg| {
            match arg
                .strip_prefix("--faction=")?
                .to_ascii_lowercase()
                .as_str()
            {
                "a" => Some(ech_sim::FactionId::SideA),
                "b" => Some(ech_sim::FactionId::SideB),
                _ => None,
            }
        }) {
            browser.controlled_faction = faction;
        }
        app.insert_resource(Session {
            phase,
            error: None,
            dirty: true,
            direct,
            active: direct.then_some(Scenario::Original),
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<V3PlayablePresentation>()
        .init_resource::<ScenarioCatalogue>()
        .insert_resource(browser)
        .init_schedule(SessionSetup)
        .add_systems(Startup, start)
        .add_systems(
            PreUpdate,
            (review_search_input, interact)
                .chain()
                .run_if(crate::industry::inactive)
                .after(bevy::ui::UiSystems::Focus)
                .after(crate::ui_theme::route_ui_input)
                .before(crate::clock::AuthoritativeFrameBoundary),
        )
        .add_systems(
            Update,
            (
                button_surfaces,
                scroll_menu,
                refresh_view_labels,
                refresh_encounter_status.after(crate::clock::AuthoritativeTick),
            ),
        )
        .add_systems(Last, transition)
        .add_plugins(crate::overview::OverviewPlugin);
        guided::install(app);
        if let Some(directory) = std::env::var_os("ECH_MARCH_REVIEW_CAPTURE") {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .insert_resource(ReviewCapture {
                    directory: directory.into(),
                    frame: 0,
                })
                .add_systems(Last, march_review_probe.after(transition));
        } else if let Some(directory) = std::env::var_os("ECH_REVIEW_BROWSER_CAPTURE")
            .or_else(|| std::env::var_os("ECH_GUIDED_CAPTURE"))
        {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .insert_resource(ReviewCapture {
                    directory: directory.into(),
                    frame: 0,
                })
                .init_resource::<ReviewBrowserProbe>()
                .add_systems(
                    PreUpdate,
                    review_browser_probe_input
                        .after(bevy::input::InputSystems)
                        .before(crate::designer::hit_test)
                        .before(bevy::ui::UiSystems::Focus)
                        .before(crate::ui_theme::route_ui_input),
                )
                .add_systems(Last, review_browser_probe.after(transition));
        } else if std::env::var_os("ECH_SCENARIO_PROBE").is_some() {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .init_resource::<NativeProbe>()
                .add_systems(Last, native_probe.after(transition));
        }
    }
}

fn imported_choice(choice: Option<&str>) -> Option<Scenario> {
    choice
        .and_then(crate::scenario_catalogue::from_alias)
        .filter(|choice| *choice != Scenario::Original)
}

pub(crate) fn scenario_from_slug(slug: &str) -> Result<Scenario, String> {
    if slug == "free-play" {
        return Err(format!(
            "Free Play saves require the versioned scenario ID {}",
            ech_sim::FREE_PLAY_SCENARIO_ID
        ));
    }
    if slug == "countries" {
        return Err(format!(
            "Country saves require the versioned scenario ID {}",
            ech_sim::NATIONAL_RESOURCES_SCENARIO_ID
        ));
    }
    if matches!(
        slug,
        "italy-v3-playable" | "italy-v3-rivers" | "italy-v3-supply" | "italy-v3-logistics"
    ) {
        return Err(format!(
            "V3 saves require explicit scenario version: {slug}-v1"
        ));
    }
    if slug == "original" {
        Ok(Scenario::Original)
    } else {
        imported_choice(Some(slug)).ok_or_else(|| format!("Unsupported saved scenario: {slug}"))
    }
}

pub(crate) fn asset_directory(choice: Scenario) -> Result<Option<PathBuf>, String> {
    if choice == Scenario::Original {
        return Ok(None);
    }
    if choice.is_v3()
        && let Some(preview) =
            std::env::args().find_map(|a| a.strip_prefix("--v3-preview=").map(str::to_owned))
    {
        return v3_preview_path(&preview).map(Some);
    }
    let relative = if choice.is_v3() {
        PathBuf::from("map-generation/output/northern-italy-v3")
    } else if choice == Scenario::ItalyCandidate {
        PathBuf::from("map-generation/output/northern-italy-candidate")
    } else {
        italy_path()
    };
    // Cargo's test worker runs from its crate directory. Resolve the same
    // repository package for fresh identity and isolated restore; paths remain
    // excluded from metadata/fingerprints. No alternate map is searched.
    Ok(Some(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(relative),
    ))
}

/// Reads immutable terrain only. A restore never constructs a new scenario or
/// re-admits its opening orders.
pub(crate) fn load_saved_assets(
    choice: Scenario,
) -> Result<(ech_core::MicroHexMap, Option<ImportedMap>, Option<PathBuf>), String> {
    let directory = asset_directory(choice)?;
    let Some(path) = directory.as_deref() else {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .map_err(|e| format!("Synthetic map unavailable: {e:?}"))?;
        return Ok((map, None, None));
    };
    let imported = ImportedMap::load(path)?;
    if choice == Scenario::ItalyCandidate && imported.metadata["candidate"]["schema_version"] != 1 {
        return Err("Saved scenario needs the validated Northern Italy candidate assets".into());
    }
    if choice.is_v3()
        && (imported.metadata["candidate"]["scenario_version"] != 3
            || imported
                .candidate_data
                .as_ref()
                .and_then(|d| d.places.as_ref())
                .is_none())
    {
        return Err("Saved scenario needs validated Northern Italy V3 assets with places".into());
    }
    if matches!(
        choice,
        Scenario::ItalyV3Playable | Scenario::ItalyV3Logistics
    ) {
        ech_sim::v3_playable_objective(&imported)?;
    }
    Ok((imported.map.clone(), Some(imported), directory))
}

fn install_scenario_resources(
    world: &mut World,
    choice: Scenario,
    simulation: SimulationResource,
    imported: Option<ImportedMap>,
) {
    clear_battle(world);
    if let Some(faction) = simulation.player_faction() {
        world.insert_resource(crate::oob_panel::OobPanelState::for_player(faction));
        if scenario_allows_sandbox_control(choice)
            && let Some(mut browser) = world.get_resource_mut::<ScenarioBrowser>()
        {
            browser.controlled_faction = faction;
        }
    }
    world.insert_resource(simulation);
    world.insert_resource(ImportedTerrain(imported));
    cache_v3_playable_presentation(world, choice);
    if choice != Scenario::Original {
        let mut camera = world.resource_mut::<crate::camera::OperationalCameraSettings>();
        camera.initial_yaw = -std::f32::consts::FRAC_PI_2;
        camera.maximum_zoom_scale = 5.0;
        camera.minimum_camera_height = 4.4;
    }
    if choice == Scenario::BattleGroupSupply {
        configure_battle_group_supply_camera(world);
    }
}

/// Called only after a background load has fully validated its isolated state.
pub(crate) fn install_saved_session(
    world: &mut World,
    choice: Scenario,
    simulation: SimulationResource,
    imported: Option<ImportedMap>,
) {
    install_scenario_resources(world, choice, simulation, imported);
    world.run_schedule(SessionSetup);
    if let Some(mut clock) = world.get_resource_mut::<crate::clock::ClockControl>() {
        *clock = crate::clock::ClockControl::default();
    }
    if let Some(mut input) = world.get_resource_mut::<ButtonInput<KeyCode>>() {
        input.reset_all();
    }
    if let Some(mut input) = world.get_resource_mut::<ButtonInput<MouseButton>>() {
        input.reset_all();
    }
    if let Some(mut motion) = world.get_resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
    {
        *motion = default();
    }
    if let Some(mut scroll) = world.get_resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
    {
        *scroll = default();
    }
    let mut session = world.resource_mut::<Session>();
    session.phase = Phase::Playing;
    session.active = Some(choice);
    session.error = None;
    session.dirty = true;
}

fn encounter_status(choice: Scenario, rejected: bool) -> String {
    let Scenario::ItalyV3Defence(case) = choice else {
        return String::new();
    };
    format!(
        "Defence: {}\nPlayer: Side A | scripted: Side B{}",
        case.slug(),
        if rejected {
            "\nOrder rejected: outside Side A command authority."
        } else {
            ""
        }
    )
}

fn battle_group_supply_description() -> &'static str {
    concat!(
        "Battle Groups and Supply | Side A\n",
        "Fresh paused sandbox. Side A only.\n",
        "No opponent AI or victory timer.\n",
        "1. Ctrl-select donor Battalions:\n",
        "   North 1020 at (-8,-2),\n",
        "   South 1040 at (-6,3).\n",
        "2. Create battle group -> host:\n",
        "   A Battle Group Host Regiment\n",
        "   (112), HQ at (-4,0).\n",
        "   Enter name and duration ticks;\n",
        "   review Preview, then Confirm.\n",
        "   Blank duration means no expiry.\n",
        "3. Select host for Reposition or\n",
        "   frontline Hold / Capture.\n",
        "   Manage in its inspector removes\n",
        "   loans or dissolves the group.\n",
        "4. Inspect low-stock examples:\n",
        "   Connected 1010 at (-5,1);\n",
        "   Isolated 1060 at (-8,6).\n",
        "   Both start at 12/120 stock.\n",
        "   Supply cycles every 4 ticks.\n",
        "5. Resume to advance, then pause.\n",
        "   Save Game retains the group,\n",
        "   stock and absolute expiry tick."
    )
}

fn configure_battle_group_supply_camera(world: &mut World) {
    let ground = crate::map_layout::micro_hex_center_xz(ech_core::MicroHexCoord::new(-6, 1));
    let mut camera = world.resource_mut::<crate::camera::OperationalCameraSettings>();
    camera.initial_target = Vec3::new(ground.x, 0.8, ground.y);
    camera.default_zoom_scale = 1.0;
}

fn refresh_encounter_status(
    session: Res<Session>,
    simulation: Res<SimulationResource>,
    clock: Option<Res<crate::clock::ClockControl>>,
    outcome: Option<Res<crate::simulation::CommandOutcome>>,
    named: Option<Res<V3PlayablePresentation>>,
    mut labels: Query<&mut Text, With<EncounterStatus>>,
) {
    let Some(choice) = session.active else { return };
    if labels.is_empty() {
        return;
    }
    if !session.is_changed()
        && (!choice.is_playable_encounter() || !simulation.is_changed())
        && outcome.as_ref().is_none_or(|o| !o.is_changed())
        && clock.as_ref().is_none_or(|c| !c.is_changed())
    {
        return;
    }
    let rejected = outcome
        .as_ref()
        .is_some_and(|o| o.authority_rejection.is_some());
    let label = if choice.is_playable_encounter() {
        named_playable_status(
            simulation.state(),
            named.as_deref(),
            clock.is_none_or(|c| c.is_paused()),
        )
    } else if choice == Scenario::ItalyObjectives {
        objective_demo_status(&simulation)
    } else if choice == Scenario::BattleGroupSupply {
        battle_group_supply_description().into()
    } else {
        encounter_status(choice, rejected)
    };
    for mut text in &mut labels {
        text.0.clone_from(&label);
    }
}

pub(crate) fn simulation_duration(ticks: u64) -> String {
    let minutes = ticks.saturating_mul(ech_sim::MINUTES_PER_SIMULATION_TICK);
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}

fn named_playable_status(
    state: &ech_sim::GameState,
    presentation: Option<&V3PlayablePresentation>,
    paused: bool,
) -> String {
    let binding = presentation.and_then(|cache| cache.0.as_ref());
    let mut text =
        playable_encounter_status(state, binding.map(|place| place.name.as_str()), paused);
    if let Some(binding) = binding {
        text.push_str(&format!(
            "\n\nNorthern Italy V{} | playable scenario v{}\n{} [{}] · global {}\nScope: this one loaded cell.",
            binding.map_version,
            binding.scenario_version,
            binding.name,
            binding.place_id,
            binding.target_global_id,
        ));
    }
    text
}

/// Normal-play information: objective facts only, never the commander's private reasoning.
fn playable_encounter_status(
    state: &ech_sim::GameState,
    place_name: Option<&str>,
    paused: bool,
) -> String {
    let Some(encounter) = state.playable_encounter() else {
        return String::new();
    };
    let rules = &encounter.rules;
    let remaining = rules
        .deadline_ticks
        .saturating_sub(state.clock().elapsed().value());
    let clock = state.clock();
    let goal = place_name.unwrap_or("the gold-ring hex");
    let required_hold = simulation_duration(rules.hold_ticks);
    let deadline = clock
        .calendar_at(ech_sim::SimTick::new(rules.deadline_ticks))
        .date_time_string();
    let heading = match encounter.outcome {
        Some(ech_sim::EncounterOutcome::AttackerVictory { tick }) => format!(
            "MISSION DEFEAT | {}\nSide B completed the required {required_hold} uninterrupted hold.",
            clock.calendar_at(tick).date_time_string()
        ),
        Some(ech_sim::EncounterOutcome::DefenderVictory { tick }) => format!(
            "MISSION VICTORY | {}\nThe deadline passed without Side B completing its {required_hold} hold.",
            clock.calendar_at(tick).date_time_string()
        ),
        None if paused && clock.elapsed() == ech_sim::SimTick::ZERO => {
            "MISSION BRIEFING | PAUSED".into()
        }
        None if paused => "MISSION | PAUSED".into(),
        None => "MISSION | RUNNING".into(),
    };
    let current = if state.active_combat_at(rules.objective).is_some() {
        "Combat at the objective"
    } else if encounter.hold_started_at.is_some() {
        "Side B is holding"
    } else {
        match state.control_at(rules.objective) {
            Some(ech_sim::TerritorialControl::Controlled(ech_sim::FactionId::SideA)) => {
                "Controlled by Side A"
            }
            Some(ech_sim::TerritorialControl::Controlled(ech_sim::FactionId::SideB)) => {
                "Controlled by Side B"
            }
            Some(ech_sim::TerritorialControl::Neutral) => "Neutral control",
            None => "Control unavailable",
        }
    };
    let mut text = format!(
        "{heading}\nDefend {goal} ({}, {}) as Side A.",
        rules.objective.q(),
        rules.objective.r(),
    );
    if !encounter.terminal() {
        text.push_str(&format!("\nLose if Side B holds for {required_hold} continuously. Otherwise win at the deadline."));
        if paused {
            text.push_str("\nPress Resume or Space to advance time.");
        }
    }
    text.push_str(&format!(
        "\n\n{current}\nEnemy hold  {} / {required_hold}\nTime remaining  {}\nDeadline  {deadline}",
        simulation_duration(encounter.hold_progress),
        simulation_duration(remaining)
    ));
    if encounter.terminal() {
        text.push_str("\n\nUse Restart encounter in Menu to play again.");
    } else {
        text.push_str("\n\nThe hold requires enemy control and an organised enemy battalion on the hex. An opposing unit or an active battle interrupts it.");
        if paused {
            text.push_str(
                "\n\nSelect a friendly battalion and right-click its destination to give an order.",
            );
        }
    }
    text
}

fn refresh_view_labels(
    view: Res<crate::overview::Overview>,
    buttons: Query<(&Action, &Children)>,
    mut texts: Query<&mut Text>,
) {
    if !view.is_changed() {
        return;
    }
    for (action, children) in &buttons {
        let label = match action {
            Action::Overview => view.label().to_owned(),
            Action::TerrainOnly => format!(
                "Terrain only: {}",
                if view.terrain_only { "on" } else { "off" }
            ),
            _ => continue,
        };
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.0.clone_from(&label);
            }
        }
    }
}
fn start(world: &mut World) {
    let normal_original = std::env::args().any(|arg| arg == "--scenario=original")
        && !std::env::vars_os().any(|(key, _)| {
            let key = key.to_string_lossy();
            key.starts_with("ECH_")
                && (key.ends_with("_PROBE")
                    || key.ends_with("_CAPTURE")
                    || key == "ECH_BATTLE_DEMO")
        });
    if normal_original {
        world
            .resource_mut::<SimulationResource>()
            .set_player_faction(ech_sim::FactionId::SideA);
    }
    eprintln!(
        "Project Echelon session startup: {:?}",
        world.resource::<Session>().phase
    );
    world.spawn((
        Camera2d,
        Camera {
            is_active: !world.resource::<Session>().direct,
            order: 10,
            ..default()
        },
        Persistent,
        MenuCamera,
    ));
    if world.resource::<Session>().direct {
        crate::save_load::cache_identity(world, Scenario::Original);
        world.run_schedule(SessionSetup);
    }
    rebuild_ui(world);
}
fn clear_battle(world: &mut World) {
    crate::save_load::invalidate_session(world);
    eprintln!("Project Echelon: discarding session entities and caches");
    // Only app-owned roots are spawned outside the window/menu. Descendants despawn recursively.
    let roots = world
        .query_filtered::<Entity, (
            Without<Window>,
            Without<Persistent>,
            Without<ChildOf>,
            // Dormant pin identities have no transform until first selection.
            Or<(With<Node>, With<Transform>, With<crate::units::UnitMarker>)>,
        )>()
        .iter(world)
        .collect::<Vec<_>>();
    for e in roots {
        let _ = world.despawn(e);
    }
    let callbacks = world.resource::<Resets>().0.clone();
    for reset in callbacks {
        reset(world);
    }
    world.insert_resource(ImportedTerrain::default());
    world.insert_resource(ActiveReview::default());
    world.remove_resource::<guided::Guide>();
    world.insert_resource(V3PlayablePresentation::default());
    world.insert_resource(SimulationResource::new(ech_sim::GameState::new(
        ech_core::MicroHexMap::new(),
    )));
    // Setup-only assets/resources are replaced by SessionSetup, while handles held by
    // old entities/caches are released. Bevy performs the ordinary asset collection.
    world
        .resource_mut::<crate::ui_theme::UiInputCapture>()
        .reset_session();
}
fn italy_path() -> PathBuf {
    PathBuf::from("assets/scenarios/northern_italy")
}

fn parse_encounter_limit(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|ticks| *ticks > 0)
        .ok_or_else(|| {
            "Encounter limit must be a positive integer number of simulation ticks".to_owned()
        })
}
/// An explicit preview starts a new session; loaded sessions never watch files.
fn v3_preview_path(argument: &str) -> Result<PathBuf, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .map_err(|e| format!("Cannot resolve preview checkout: {e}"))?;
    let allowed = root
        .join("map-generation/output")
        .canonicalize()
        .map_err(|e| format!("Preview output directory unavailable: {e}"))?;
    let relative = std::path::Path::new(argument);
    if relative.is_absolute() {
        return Err("V3 preview must be a repository-relative output directory".into());
    }
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("V3 preview unavailable: {e}"))?;
    if path == allowed || !path.starts_with(&allowed) {
        return Err("V3 preview must stay within map-generation/output".into());
    }
    Ok(path)
}
pub(super) fn load_scenario(
    choice: Scenario,
) -> Result<(SimulationResource, Option<ImportedMap>), String> {
    let directory = asset_directory(choice)?;
    load_scenario_from(
        choice,
        directory.as_deref().unwrap_or(std::path::Path::new("")),
    )
    .map_err(|error| {
        format!(
            "{} unavailable: {error}. Restore its validated assets; no alternate map is loaded.",
            crate::scenario_catalogue::definition(choice).name
        )
    })
}
fn load_scenario_from(
    choice: Scenario,
    path: &std::path::Path,
) -> Result<(SimulationResource, Option<ImportedMap>), String> {
    match choice {
        Scenario::Original => Ok((SimulationResource::provisional(), None)),
        Scenario::Italy
        | Scenario::ItalyEncounter
        | Scenario::ItalyObjectives
        | Scenario::ItalyCandidate
        | Scenario::ItalyV3
        | Scenario::ItalyV3Rivers
        | Scenario::ItalyV3Supply
        | Scenario::BattleGroupSupply
        | Scenario::PersonnelCommand
        | Scenario::NationalResources
        | Scenario::ItalyFreePlay
        | Scenario::ItalyV3Playable
        | Scenario::ItalyV3Logistics
        | Scenario::ItalyV3Defence(_) => {
            let data = ImportedMap::load(path)?;
            if choice == Scenario::ItalyCandidate
                && data.metadata["candidate"]["schema_version"] != 1
            {
                return Err("selected map is not a validated Northern Italy candidate".into());
            }
            if choice.is_v3()
                && (data.metadata["candidate"]["scenario_version"] != 3
                    || data
                        .candidate_data
                        .as_ref()
                        .and_then(|d| d.places.as_ref())
                        .is_none())
            {
                return Err(
                    "selected map is not a validated Northern Italy V3 map with places".into(),
                );
            }
            if choice.is_v3() {
                let directory = path.canonicalize().map_err(|error| {
                    format!("Cannot resolve loaded V3 asset directory: {error}")
                })?;
                // The offline audit verifies these SHA-256 values against the
                // actual files. Logging the manifest is provenance, not a new
                // runtime hash implementation or an embedded-asset fallback.
                let manifest = std::fs::read_to_string(path.join("build_complete.json"))
                    .ok()
                    .and_then(|text| text.parse().ok())
                    .unwrap_or_else(|| data.metadata["missing_manifest"].clone());
                eprintln!(
                    "Project Echelon V3 external assets: {}; manifest canonical_content_hash={}; declared map SHA-256={}; declared places SHA-256={}; external files read once for this session, no embedded V3 fallback",
                    directory.display(),
                    manifest["canonical_content_hash"],
                    manifest["checksums_sha256"]["northern_italy.echmap"],
                    manifest["checksums_sha256"]["candidate-places.json"],
                );
            }
            let simulation = if choice == Scenario::NationalResources {
                SimulationResource::for_player(
                    ech_sim::build_national_resources_demo(data.map.clone())?,
                    ech_sim::FactionId::SideA,
                )
            } else if choice == Scenario::PersonnelCommand {
                SimulationResource::for_player(
                    ech_sim::build_personnel_command_demo(data.map.clone())?,
                    ech_sim::FactionId::SideA,
                )
            } else if choice == Scenario::ItalyObjectives {
                let demo = ech_sim::build_objective_encounter(data.map.clone())?;
                let context = crate::simulation::ObjectiveDemoContext {
                    player_formation: demo.player_formation,
                    player_source: demo.player_source,
                    focus: demo.focus,
                    hold_target: demo.hold_target,
                    capture_target: demo.capture_target,
                };
                let mut simulation =
                    SimulationResource::for_player(demo.state, ech_sim::FactionId::SideA);
                simulation.objective_demo = Some(context);
                simulation
            } else if choice == Scenario::ItalyV3Logistics {
                let encounter = ech_sim::build_v3_logistics_encounter(&data)?;
                SimulationResource::for_player(encounter.state, ech_sim::FactionId::SideA)
            } else if choice == Scenario::ItalyV3Playable {
                let rules = ech_sim::v3_playable_rules();
                let encounter = ech_sim::build_v3_playable_encounter(&data, rules)?;
                SimulationResource::for_player(encounter.state, ech_sim::FactionId::SideA)
            } else if choice == Scenario::ItalyEncounter {
                let mut rules = ech_sim::EncounterRules::default();
                if let Some(value) = std::env::args().find_map(|arg| {
                    arg.strip_prefix("--encounter-limit-ticks=")
                        .map(str::to_owned)
                }) {
                    rules.deadline_ticks = parse_encounter_limit(&value)?;
                }
                let encounter = ech_sim::build_playable_encounter(data.map.clone(), rules)?;
                SimulationResource::for_player(encounter.state, ech_sim::FactionId::SideA)
            } else if let Scenario::ItalyV3Defence(case) = choice {
                let encounter = ech_sim::build_defensive_encounter(data.map.clone(), case)?;
                SimulationResource::for_player(encounter.state, ech_sim::FactionId::SideA)
            } else if matches!(
                choice,
                Scenario::ItalyV3Rivers
                    | Scenario::ItalyV3Supply
                    | Scenario::BattleGroupSupply
                    | Scenario::ItalyFreePlay
            ) {
                let crossings = ech_sim::RiverCrossings::from_imported(
                    &data.rivers,
                    &data.map,
                    ech_sim::RiverCrossingRules::v1(),
                )?;
                let state = if choice == Scenario::ItalyFreePlay {
                    let mut game =
                        ech_sim::build_northern_italy_free_play(data.map.clone(), crossings)?;
                    if intelligence_demo_enabled() {
                        let ids = ech_sim::prepare_intelligence_demo(&mut game)?;
                        eprintln!(
                            "Project Echelon · Commander intelligence demo · all Manual · {ids:?}"
                        );
                    }
                    game
                } else if choice == Scenario::BattleGroupSupply {
                    let mut state = ech_sim::build_battle_group_supply_demo(data.map.clone())?;
                    state.set_river_crossings(crossings)?;
                    state
                } else if choice == Scenario::ItalyV3Supply {
                    ech_sim::build_northern_italy_supply_scenario(data.map.clone(), crossings)?
                } else {
                    ech_sim::build_northern_italy_river_scenario(data.map.clone(), crossings)?
                };
                if matches!(
                    choice,
                    Scenario::BattleGroupSupply | Scenario::ItalyFreePlay
                ) {
                    SimulationResource::for_player(state, ech_sim::FactionId::SideA)
                } else {
                    SimulationResource::new(state)
                }
            } else {
                SimulationResource::new(ech_sim::build_northern_italy_scenario(data.map.clone())?)
            };
            Ok((simulation, Some(data)))
        }
    }
}

#[cfg(test)]
#[test]
fn candidate_loading_does_not_fall_back_to_shipped_v2() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/northern_italy");
    assert!(
        load_scenario_from(Scenario::ItalyCandidate, &directory)
            .err()
            .is_some_and(|e| e.contains("not a validated Northern Italy candidate"))
    );
    assert!(
        load_scenario_from(
            Scenario::ItalyCandidate,
            &directory.join("missing-candidate")
        )
        .is_err()
    );
}

pub(crate) fn transition(world: &mut World) {
    let phase = world.resource::<Session>().phase;
    if let Phase::Loading(choice, frames) = phase {
        if frames < 2 {
            world.resource_mut::<Session>().phase = Phase::Loading(choice, frames + 1);
        } else {
            finish_load(world, choice, load_scenario(choice));
        }
    }
    if world.resource::<Session>().dirty {
        rebuild_ui(world);
    }
}
fn finish_load(
    world: &mut World,
    choice: Scenario,
    result: Result<(SimulationResource, Option<ImportedMap>), String>,
) {
    let guided = world.remove_resource::<guided::Requested>();
    let mut review = world
        .get_resource_mut::<ScenarioBrowser>()
        .and_then(|mut b| b.review.take());
    let result = result.and_then(|(mut simulation, import)| {
        let browser = world.get_resource::<ScenarioBrowser>();
        let mut player = browser.map_or(ech_sim::FactionId::SideA, |b| b.controlled_faction);
        let mut ai = browser.is_some_and(|b| b.computer_opponent);
        if choice == Scenario::ItalyFreePlay {
            if let Some(start) = review {
                player = start.human();
                ai = start.against_ai();
            } else if let Ok(key) = std::env::var("ECH_FRONTAGE_REVIEW") {
                review = Some(Review::from_launch(&key, player, ai)?);
            }
        }
        if choice == Scenario::ItalyFreePlay && review.is_none() {
            simulation.enable_equipment()?;
        }
        if choice == Scenario::ItalyFreePlay && ai {
            if let Some(start) = review {
                simulation.enable_free_play_opponent(player, start.legacy_opponent())?;
            } else {
                let posture =
                    browser.map_or(ech_sim::ForcePosture::Balanced, |b| b.opponent_posture);
                simulation.enable_free_play_opponent_v31(player, posture)?;
            }
        } else if scenario_allows_sandbox_control(choice) {
            simulation.set_player_faction(player);
        }
        let focus = if let Some(start) = review {
            simulation.prepare_frontage_review(start)?
        } else {
            None
        };
        Ok((simulation, import, focus))
    });
    match result {
        Ok((simulation, import, focus)) => {
            install_scenario_resources(world, choice, simulation, import);
            world.insert_resource(ActiveReview(review));
            crate::save_load::cache_identity(world, choice);
            eprintln!("Project Echelon loaded scenario: {choice:?}");
            world.run_schedule(SessionSetup);
            if matches!(choice, Scenario::ItalyV3Defence(_)) {
                focus_encounter(world);
            }
            if choice.is_playable_encounter() {
                focus_playable_encounter(world);
            }
            if choice == Scenario::ItalyObjectives {
                focus_objective_demo(world);
            }
            if let (Some(owner), Some(crate::scenario_catalogue::reviews::Opening::March(march))) =
                (focus, review.map(|start| start.opening))
            {
                focus_march_review(world, owner, march);
            } else if let (
                Some(owner),
                Some(crate::scenario_catalogue::reviews::Opening::Industry(_)),
            ) = (focus, review.map(|start| start.opening))
            {
                focus_march_review(world, owner, ech_sim::MarchReview::TransportComparison);
            } else if let (
                Some(owner),
                Some(crate::scenario_catalogue::reviews::Opening::Roles(roles)),
            ) = (focus, review.map(|start| start.opening))
            {
                focus_role_review(world, owner, roles);
            } else if let (
                Some(owner),
                Some(crate::scenario_catalogue::reviews::Opening::Fire(review)),
            ) = (focus, review.map(|start| start.opening))
            {
                focus_fire_review(world, owner, review);
            } else if let (
                Some(owner),
                Some(crate::scenario_catalogue::reviews::Opening::Support(review)),
            ) = (focus, review.map(|start| start.opening))
            {
                focus_support_review(world, owner, review);
            } else if let Some(owner) = focus {
                focus_strength_review(world, owner);
            } else if let Some(start) = review {
                focus_frontage_review(world, start.key);
            }
            if let Some(request) = guided
                && Some(request.0) == review
            {
                guided::start(world, request.0);
            }
            world.resource_mut::<Session>().phase = Phase::Playing;
            world.resource_mut::<Session>().active = Some(choice);
            world.resource_mut::<Session>().error = None;
        }
        Err(error) => {
            if world.resource::<Session>().active.is_none() {
                clear_battle(world);
            }
            let mut session = world.resource_mut::<Session>();
            session.phase = if session.active.is_some() {
                Phase::Browsing
            } else {
                Phase::Menu
            };
            session.error = Some(error);
        }
    }
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<Session>().dirty = true;
}

fn focus_march_review(
    world: &mut World,
    owner: ech_sim::FormationId,
    review: ech_sim::MarchReview,
) {
    use ech_sim::MarchReview as Opening;
    if review == Opening::PhysicalHeadquarters {
        use bevy::ecs::system::RunSystemOnce;
        let _ = world.run_system_once(
            move |sim: Res<SimulationResource>,
                  policy: Res<crate::combat::CombatVisibilityPolicy>,
                  mut units: ResMut<crate::selection::MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>,
                  mut context: crate::selection::SelectionContext| {
                if let Some(unit) = sim.state().oob().formation(owner).and_then(|r| r.hq_unit()) {
                    context.select_physical_unit(
                        unit,
                        &sim,
                        *policy,
                        &mut units,
                        &mut inspector,
                        crate::selection::UnitSelectionAction::Replace,
                    );
                }
            },
        );
        world
            .resource_mut::<crate::overview::Overview>()
            .force_micro();
    } else if review == Opening::Headquarters {
        focus_frontage_review(world, "march-hq");
        // The wide framing must still show the physical command posts.
        world
            .resource_mut::<crate::overview::Overview>()
            .force_micro();
    } else {
        crate::relocation::open_march_review(world, owner, review.draft());
        if matches!(
            review,
            Opening::DirectDivision
                | Opening::TransportComparison
                | Opening::TransportInterception
                | Opening::TransportGroup
                | Opening::DirectRegiment
                | Opening::DirectBrigade
                | Opening::OrganicRegiment
                | Opening::Repeat
                | Opening::ArmyAllocation
                | Opening::ChangeCorps
                | Opening::PendingHandoff
                | Opening::JoinSector
                | Opening::ArmyMarch
                | Opening::HoldFront
                | Opening::ActiveTransfer
                | Opening::HeldTransfer
                | Opening::IdleArmy
                | Opening::ActiveCorps
                | Opening::SecondDivision
                | Opening::V12Vacant
                | Opening::V12Defended
                | Opening::V12Piacenza
                | Opening::V12Broad
                | Opening::V12Penetrate
                | Opening::V12Review
                | Opening::V12Loan
                | Opening::V12Transfer
                | Opening::TacticalRegiment
                | Opening::TacticalBrigade
                | Opening::TacticalContact
                | Opening::TacticalLive
                | Opening::TacticalBorder
                | Opening::TacticalGroup
                | Opening::TacticalPiacenza
                | Opening::TacticalAdvance
                | Opening::MultiRoot
        ) {
            world
                .resource_mut::<crate::hud::HudLayout>()
                .open_details(crate::hud::HudDetails::Selection);
        }
    }
    if matches!(
        review,
        Opening::MultiRoot
            | Opening::V12Vacant
            | Opening::V12Defended
            | Opening::V12Piacenza
            | Opening::V12Broad
            | Opening::V12Penetrate
            | Opening::V12Review
            | Opening::V12Transfer
            | Opening::TacticalRegiment
            | Opening::TacticalBrigade
            | Opening::TacticalContact
            | Opening::TacticalLive
            | Opening::TacticalBorder
            | Opening::TacticalPiacenza
            | Opening::TacticalAdvance
    ) {
        world
            .resource_mut::<crate::overview::Overview>()
            .force_micro();
    }
    let state = world.resource::<SimulationResource>().state();
    let Some(anchor) = state
        .oob()
        .formation(owner)
        .and_then(|record| record.hq_unit())
        .and_then(|unit| state.unit(unit))
        .or_else(|| {
            state
                .effective_operational_manoeuvre_battalion_ids(owner)
                .into_iter()
                .find_map(|unit| state.unit(unit).filter(|u| u.is_on_map()))
        })
    else {
        return;
    };
    let point = crate::offensive::world_cell(state, anchor.position());
    let target = review
        .draft()
        .or_else(|| match review {
            Opening::JoinSector | Opening::HoldFront | Opening::ActiveCorps => {
                Some(ech_core::MicroHexCoord::new(0, 0))
            }
            Opening::SecondDivision => Some(ech_core::MicroHexCoord::new(-2, 3)),
            Opening::TacticalBorder | Opening::TacticalPiacenza => {
                Some(ech_core::MicroHexCoord::new(0, -2))
            }
            Opening::V12Vacant => Some(ech_core::MicroHexCoord::new(1, 0)),
            Opening::TransportInterception => Some(ech_core::MicroHexCoord::new(0, 2)),
            Opening::TransportComparison | Opening::TransportGroup => {
                Some(ech_core::MicroHexCoord::new(-7, 6))
            }
            Opening::V12Defended => Some(ech_core::MicroHexCoord::new(1, 2)),
            Opening::V12Piacenza => Some(ech_core::MicroHexCoord::new(1, 1)),
            Opening::V12Broad => Some(ech_core::MicroHexCoord::new(2, 5)),
            Opening::V12Penetrate => Some(ech_core::MicroHexCoord::new(2, 5)),
            Opening::V12Review => Some(ech_core::MicroHexCoord::new(1, -4)),
            Opening::V12Loan => state
                .oob()
                .formation(ech_sim::FormationId::new(110))
                .and_then(|host| host.hq_unit())
                .and_then(|id| state.unit(id))
                .map(|u| u.position()),
            Opening::TacticalAdvance => Some(ech_core::MicroHexCoord::new(3, 5)),
            Opening::TacticalRegiment | Opening::TacticalBrigade | Opening::TacticalContact => {
                Some(ech_core::MicroHexCoord::new(1, 2))
            }
            Opening::IdleArmy => Some(ech_core::MicroHexCoord::new(-5, 1)),
            Opening::MultiRoot => state
                .oob()
                .formation(ech_sim::FormationId::new(130))
                .and_then(|second| second.hq_unit())
                .and_then(|id| state.unit(id))
                .map(|unit| unit.position()),
            _ => None,
        })
        .or_else(|| {
            state
                .formation_relocation(owner)
                .map(|p| p.preview.request.hq_destination)
        })
        .or_else(|| {
            state
                .headquarters_positioning_diagnostic(owner)?
                .active_destination
        })
        .and_then(|cell| crate::offensive::world_cell(state, cell));
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = point
        .zip(target)
        .map(|(a, b)| {
            // Free Play starts north-up (+X), with the inspector on the west.
            let offset = match review {
                ech_sim::MarchReview::Headquarters => Vec3::new(0., 0., -9.),
                ech_sim::MarchReview::Obstacle => Vec3::new(0., 0., -6.),
                _ => Vec3::new(0., 0., -4.),
            };
            a.lerp(b, 0.5) + offset
        })
        .or(point);
    if let Ok(mut camera) = world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .single_mut(world)
        && let Projection::Orthographic(projection) = &mut *camera
    {
        projection.scale = match review {
            Opening::V12Loan => 0.4,
            ech_sim::MarchReview::Headquarters => 0.91,
            ech_sim::MarchReview::Obstacle
            | Opening::HoldFront
            | Opening::MultiRoot
            | Opening::TacticalLive
            | Opening::TacticalBorder
            | Opening::TacticalGroup
            | Opening::TransportComparison
            | Opening::TransportInterception
            | Opening::TransportGroup
            | Opening::V12Vacant
            | Opening::V12Defended
            | Opening::V12Piacenza
            | Opening::V12Broad
            | Opening::V12Penetrate
            | Opening::V12Review
            | Opening::V12Transfer
            | Opening::TacticalPiacenza => 0.76,
            _ => 0.54,
        };
    }
}

fn focus_support_review(
    world: &mut World,
    owner: ech_sim::FormationId,
    review: ech_sim::SupportReview,
) {
    use ech_sim::SupportReview::*;
    focus_march_review(world, owner, ech_sim::MarchReview::TransportComparison);
    let anchor = match review {
        Crossing => (-2, -14, 0.38),
        Attachment => (-2, 0, 0.49),
        Transport => (-3, 3, 0.55),
        AntiAir | Division => (-2, 3, 0.38),
        _ => (0, 2, 0.38),
    };
    focus_specialist_cell(world, anchor);
}

fn focus_fire_review(world: &mut World, owner: ech_sim::FormationId, review: ech_sim::FireReview) {
    use ech_sim::FireReview::*;
    focus_march_review(world, owner, ech_sim::MarchReview::TransportComparison);
    let (q, r, scale) = match review {
        Reserve => (-4, 1, 0.49),
        Heavy => (-4, 4, 0.55),
        Ai => (4, -3, 0.56),
        Regiment | Classes => (-2, 2, 0.38),
        _ => (0, 1, 0.38),
    };
    focus_specialist_cell(world, (q, r, scale));
}
fn focus_specialist_cell(world: &mut World, (q, r, scale): (i32, i32, f32)) {
    let state = world.resource::<SimulationResource>().state();
    let focus = crate::offensive::world_cell(state, ech_core::MicroHexCoord::new(q, r));
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = focus;
    world
        .resource_mut::<crate::overview::Overview>()
        .force_micro();
    if let Ok(mut camera) = world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .single_mut(world)
        && let Projection::Orthographic(projection) = &mut *camera
    {
        projection.scale = scale;
    }
}

fn focus_role_review(world: &mut World, owner: ech_sim::FormationId, roles: ech_sim::RoleReview) {
    use ech_sim::RoleReview::*;
    if roles == Recon {
        focus_strength_review(world, owner);
        return;
    }
    focus_march_review(world, owner, ech_sim::MarchReview::TransportComparison);
    let anchor = match roles {
        Mobility => (-2, -6),
        Terrain => (-2, -2),
        Armour => (0, 2),
        Loan => (-6, -2),
        Transfer => (-6, -2),
        _ => return,
    };
    let state = world.resource::<SimulationResource>().state();
    let focus =
        crate::offensive::world_cell(state, ech_core::MicroHexCoord::new(anchor.0, anchor.1));
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = focus;
    if let Ok(mut camera) = world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .single_mut(world)
        && let Projection::Orthographic(projection) = &mut *camera
    {
        projection.scale = if roles == Mobility { 0.69 } else { 0.45 };
    }
}

fn focus_strength_review(world: &mut World, owner: ech_sim::FormationId) {
    let state = world.resource::<SimulationResource>().state();
    let point = state
        .strength_report(owner)
        .and_then(|report| report.sectors.iter().find_map(|sector| sector.anchor))
        .and_then(|coordinate| crate::offensive::world_cell(state, coordinate));
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = point;
    crate::operational_ui::dossier::open_strength_report(world, owner);
}

/// A paused, playable starting view. No input injection or changes to the
/// clock after this point. Loading a saved game bypasses new-game setup.
fn focus_frontage_review(world: &mut World, name: &str) {
    use crate::hud::{HudDetails, HudLayout};
    use crate::toolbar::{ToolbarContext, ToolbarState};
    let state = world.resource::<SimulationResource>().state();
    let line = state
        .front_line_orders()
        .find(|l| state.army_delegation(l.id()).is_some())
        .or_else(|| state.front_line_order_for_formation(ech_sim::FormationId::new(110)))
        .map(|l| {
            (
                l.id(),
                l.commanding_formation(),
                state.army_delegation(l.id()).is_some(),
            )
        });
    let focus = if let Some(ai) = state.opponent() {
        if ai.faction == ech_sim::FactionId::SideB {
            (-3, 0)
        } else {
            (3, -1)
        }
    } else if name == "sectors" {
        (2, -19)
    } else if name == "recover" || name == "stalled" {
        (7, -5)
    } else if line.is_some_and(|(_, _, army)| army) {
        (2, -3)
    } else {
        (0, -2)
    };
    let target =
        crate::offensive::world_cell(state, ech_core::MicroHexCoord::new(focus.0, focus.1));
    eprintln!(
        "Project Echelon · {name} review at tick {}",
        state.clock().elapsed().value()
    );
    if state.opponent().is_some() {
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Mission);
    } else if let Some((source, owner, army)) = line {
        world
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(owner);
        world
            .resource_mut::<crate::operational_ui::InspectorState>()
            .focus_formation();
        if army {
            world
                .resource_mut::<crate::frontline::FrontLineToolState>()
                .select_order(Some(source));
        }
        world.resource_mut::<ToolbarState>().activate(if army {
            ToolbarContext::FrontLineSelection
        } else {
            ToolbarContext::FormationSelection
        });
        world
            .resource_mut::<HudLayout>()
            .open_details(HudDetails::Selection);
    }
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = target;
    if let Ok(mut camera) = world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .single_mut(world)
        && let Projection::Orthographic(projection) = &mut *camera
    {
        projection.scale = 0.68;
    }
}

fn focus_objective_demo(world: &mut World) {
    let Some(context) = world.resource::<SimulationResource>().objective_demo else {
        return;
    };
    let ground = crate::map_layout::micro_hex_center_xz(context.focus);
    let height = world
        .resource::<SimulationResource>()
        .tile(context.focus)
        .map_or(0., |tile| {
            crate::terrain::elevation_to_world_height(tile.elevation())
        });
    world
        .resource_mut::<crate::operational_ui::FormationSelection>()
        .select(context.player_formation);
    world
        .resource_mut::<crate::operational_ui::InspectorState>()
        .focus_formation();
    world
        .resource_mut::<crate::frontline::FrontLineToolState>()
        .select_order(Some(context.player_source));
    world
        .resource_mut::<crate::toolbar::ToolbarState>()
        .activate(crate::toolbar::ToolbarContext::FrontLineSelection);
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(Vec3::new(ground.x, height, ground.y));
}

fn objective_demo_status(simulation: &SimulationResource) -> String {
    let Some(context) = simulation.objective_demo else {
        return String::new();
    };
    format!(
        "Frontline objective demo | Side A\nSelect Hold or Capture + hold, then click a loaded hex.\nTry Hold ({}, {}) or Capture and Hold ({}, {}).\nReview the target and Confirm objective.\nPress Resume for ordinary movement and combat.",
        context.hold_target.q(),
        context.hold_target.r(),
        context.capture_target.q(),
        context.capture_target.r()
    )
}

fn focus_playable_encounter(world: &mut World) {
    let context = world
        .resource::<SimulationResource>()
        .state()
        .playable_encounter()
        .map(|encounter| (encounter.player_formation, encounter.rules.objective));
    let Some((formation, objective)) = context else {
        return;
    };
    let ground = crate::map_layout::micro_hex_center_xz(objective);
    let height = world
        .resource::<SimulationResource>()
        .tile(objective)
        .map_or(0.0, |tile| {
            crate::terrain::elevation_to_world_height(tile.elevation())
        });
    world
        .resource_mut::<crate::operational_ui::FormationSelection>()
        .select(formation);
    world
        .resource_mut::<crate::operational_ui::InspectorState>()
        .focus_formation();
    world
        .resource_mut::<crate::toolbar::ToolbarState>()
        .activate(crate::toolbar::ToolbarContext::FormationSelection);
    if world
        .get_resource::<V3PlayablePresentation>()
        .is_some_and(|cache| cache.0.is_some())
        && let Some(source) = world
            .resource::<SimulationResource>()
            .state()
            .front_line_order_for_formation(formation)
            .map(ech_sim::FrontLineOrder::id)
    {
        world
            .resource_mut::<crate::frontline::FrontLineToolState>()
            .select_order(Some(source));
        world
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::FrontLineSelection);
    }
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(Vec3::new(ground.x, height, ground.y));
}

fn focus_encounter(world: &mut World) {
    let context = {
        let simulation = world.resource::<SimulationResource>();
        simulation
            .state()
            .front_line_orders()
            .find(|line| line.owning_faction() == ech_sim::FactionId::SideA)
            .and_then(|line| {
                let cell = line.edges().get(line.edges().len() / 2)?.friendly();
                let ground = crate::map_layout::micro_hex_center_xz(cell);
                let height =
                    crate::terrain::elevation_to_world_height(simulation.tile(cell)?.elevation());
                Some((
                    line.id(),
                    line.commanding_formation(),
                    Vec3::new(ground.x, height, ground.y),
                ))
            })
    };
    if let Some((source, owner, target)) = context {
        world
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(owner);
        world
            .resource_mut::<crate::operational_ui::InspectorState>()
            .focus_formation();
        world
            .resource_mut::<crate::frontline::FrontLineToolState>()
            .select_order(Some(source));
        world
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::FormationSelection);
        world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(target);
    }
}
fn review_search_input(
    mut session: ResMut<Session>,
    mut browser: ResMut<ScenarioBrowser>,
    mut events: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    use bevy::input::ButtonState;
    // The next system performs the ordinary session interaction. During search,
    // Escape closes text entry and is consumed before it can exit the browser.
    let mut changed = false;
    if session.phase != Phase::Browsing
        || browser.group != ScenarioGroup::Review
        || !browser.reviews.typing
    {
        events.clear();
        return;
    }
    for event in events
        .read()
        .filter(|event| event.state == ButtonState::Pressed)
    {
        match event.key_code {
            KeyCode::Escape | KeyCode::Enter => {
                browser.reviews.typing = false;
                keys.clear_just_pressed(event.key_code);
                changed = true;
                break;
            }
            KeyCode::Backspace => {
                if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
                    browser.reviews.query.clear();
                } else {
                    browser.reviews.query.pop();
                }
                browser.reviews.search_changed();
                changed = true;
            }
            _ => {
                if let Some(text) = &event.text {
                    for ch in text.chars().filter(|ch| !ch.is_control()) {
                        if browser.reviews.query.chars().count() < 80 {
                            browser.reviews.query.push(ch);
                            changed = true;
                        }
                    }
                    if changed {
                        browser.reviews.search_changed();
                    }
                }
            }
        }
    }
    if changed {
        session.dirty = true;
    }
}

pub(crate) fn interact(world: &mut World) {
    if world
        .get_resource::<crate::save_load::SaveLoad>()
        .is_some_and(|s| s.blocks_gameplay())
    {
        return;
    }
    let mut actions = world
        .query_filtered::<(
            &Interaction,
            &Action,
            Option<&crate::ui_theme::UiButtonEnabled>,
        ), Changed<Interaction>>()
        .iter(world)
        .filter_map(|(i, a, enabled)| {
            (*i == Interaction::Pressed && enabled.is_none_or(|enabled| enabled.0)).then_some(*a)
        })
        .collect::<Vec<_>>();
    let phase = world.resource::<Session>().phase;
    let review_search_owns_escape =
        phase == Phase::Browsing && world.resource::<ScenarioBrowser>().reviews.typing;
    let window_owns_escape = review_search_owns_escape
        || phase == Phase::Playing
            && (world
                .get_resource::<crate::frontline::FrontLineToolState>()
                .is_some_and(|tool| tool.blocks_map_orders())
                || world
                    .get_resource::<crate::offensive::OffensiveTool>()
                    .is_some_and(|tool| tool.drawing)
                || world
                    .get_resource::<crate::defensive::DefensivePanel>()
                    .is_some_and(|panel| panel.is_drawing()))
        || phase == Phase::Playing
            && (world
                .get_resource::<crate::ui_theme::UiInputCapture>()
                .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
                || world
                    .get_resource::<crate::combat::CombatPanelState>()
                    .is_some_and(|panel| panel.selected().is_some())
                || world
                    .get_resource::<crate::relocation::RelocationUi>()
                    .is_some_and(|relocation| relocation.drafting || relocation.queued)
                || world
                    .get_resource::<crate::toolbar::ToolbarState>()
                    .is_some_and(|toolbar| {
                        toolbar.context() == crate::toolbar::ToolbarContext::FrontLineObjective
                    }));
    if world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Escape)
        && !window_owns_escape
    {
        actions.push(match phase {
            Phase::Playing => Action::Return,
            Phase::Browsing => Action::Back,
            _ => Action::Cancel,
        });
    }
    for action in actions {
        match (phase, action) {
            (Phase::Menu | Phase::Playing, Action::Scenarios) => {
                world.init_resource::<ScenarioCatalogue>();
                world.init_resource::<ScenarioBrowser>();
                world
                    .resource_mut::<ScenarioBrowser>()
                    .open_group(ScenarioGroup::NorthernItaly);
                let mut session = world.resource_mut::<Session>();
                session.phase = Phase::Browsing;
                session.dirty = true;
                session.error = None;
            }
            (Phase::Browsing, Action::Group(group)) => {
                world.resource_mut::<ScenarioBrowser>().open_group(group);
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Browsing, Action::ReviewCategory(category)) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                browser.reviews.typing = false;
                browser.reviews.toggle(category);
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Browsing, Action::SelectReview(review)) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                browser.reviews.typing = false;
                browser.reviews.selected = Some(review);
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Browsing, Action::ReviewSearch) => {
                world.resource_mut::<ScenarioBrowser>().reviews.typing = true;
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Browsing, Action::ClearReviewSearch) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                browser.reviews.query.clear();
                browser.reviews.search_changed();
                browser.reviews.typing = false;
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Browsing, Action::BrowseBattleGroups) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                browser.open_group(ScenarioGroup::DeveloperLegacy);
                browser.selected = Some(Scenario::BattleGroupSupply);
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Playing, Action::NextReview(next)) => {
                if world
                    .get_resource::<ActiveReview>()
                    .and_then(|guide| guide.0)
                    .and_then(Review::next)
                    != Some(next)
                {
                    continue;
                }
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                browser.open_group(ScenarioGroup::Review);
                browser.reviews.selected = Some(next);
                browser.review = Some(next);
                let mut session = world.resource_mut::<Session>();
                session.phase = Phase::Replace(Scenario::ItalyFreePlay);
                session.error = None;
                session.dirty = true;
            }
            (Phase::Browsing, Action::ToggleDetails) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                browser.show_details = !browser.show_details;
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Browsing, Action::SelectScenario(choice)) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                if crate::scenario_catalogue::definition(choice).group == browser.group {
                    browser.selected = Some(choice);
                    world.resource_mut::<Session>().dirty = true;
                }
            }
            (Phase::Browsing, Action::ChooseFaction(faction)) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                if browser
                    .selected
                    .is_some_and(scenario_allows_sandbox_control)
                {
                    browser.controlled_faction = faction;
                    world.resource_mut::<Session>().dirty = true;
                }
            }
            (Phase::Browsing, Action::ChooseOpponent(enabled)) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                if browser.selected == Some(Scenario::ItalyFreePlay) {
                    browser.computer_opponent = enabled;
                    world.resource_mut::<Session>().dirty = true;
                }
            }
            (Phase::Browsing, Action::ChooseOpponentPosture(posture)) => {
                let mut browser = world.resource_mut::<ScenarioBrowser>();
                if browser.selected == Some(Scenario::ItalyFreePlay) && browser.computer_opponent {
                    browser.opponent_posture = posture;
                    world.resource_mut::<Session>().dirty = true;
                }
            }
            (Phase::Browsing, Action::Start(_) | Action::Review(_) | Action::GuidedReview(_)) => {
                let browser = world.resource::<ScenarioBrowser>();
                let (choice, review) = match action {
                    Action::Start(choice) if browser.selected == Some(choice) => (choice, None),
                    Action::Review(start) | Action::GuidedReview(start)
                        if browser.group == ScenarioGroup::Review
                            && browser.reviews.selected == Some(start)
                            && (!matches!(action, Action::GuidedReview(_))
                                || guided::supports(start)) =>
                    {
                        (Scenario::ItalyFreePlay, Some(start))
                    }
                    _ => continue,
                };
                let available =
                    world.resource::<ScenarioCatalogue>().0.iter().any(|entry| {
                        entry.definition.scenario == choice && entry.availability.is_ok()
                    });
                if !available {
                    continue;
                }
                world.resource_mut::<ScenarioBrowser>().review = review;
                if let Action::GuidedReview(start) = action {
                    world.insert_resource(guided::Requested(start));
                } else {
                    world.remove_resource::<guided::Requested>();
                }
                let mut s = world.resource_mut::<Session>();
                s.phase = if s.active.is_some() {
                    Phase::Replace(choice)
                } else {
                    Phase::Loading(choice, 0)
                };
                s.error = None;
                s.dirty = true;
            }
            (Phase::Replace(choice), Action::Discard) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Loading(choice, 0);
                s.error = None;
                s.dirty = true;
            }
            (Phase::Replace(_), Action::Cancel) => {
                world.remove_resource::<guided::Requested>();
                world.resource_mut::<ScenarioBrowser>().review = None;
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Browsing;
                s.dirty = true;
            }
            (Phase::Browsing, Action::Back | Action::Cancel) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = if s.active.is_some() {
                    Phase::Playing
                } else {
                    Phase::Menu
                };
                s.error = None;
                s.dirty = true;
            }
            (_, Action::Quit) => {
                crate::save_load::invalidate_session(world);
                world.write_message(AppExit::Success);
            }
            (Phase::Playing, Action::Return) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Confirm;
                s.dirty = true;
            }
            (Phase::Playing, Action::RestartEncounter) => {
                restart_encounter(world);
            }
            (Phase::Confirm, Action::Cancel) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Playing;
                s.dirty = true;
            }
            (Phase::Confirm, Action::Discard) => {
                clear_battle(world);
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Menu;
                s.active = None;
                s.dirty = true;
            }
            (Phase::Playing, Action::Overview) => {
                world.resource_mut::<crate::overview::Overview>().toggle();
                if !world.contains_resource::<crate::hud::HudLayout>() {
                    world.resource_mut::<Session>().dirty = true;
                }
            }
            (Phase::Playing, Action::TerrainOnly) => {
                let mut view = world.resource_mut::<crate::overview::Overview>();
                view.terrain_only = !view.terrain_only;
                if !world.contains_resource::<crate::hud::HudLayout>() {
                    world.resource_mut::<Session>().dirty = true;
                }
            }
            (Phase::Playing, Action::Save) => crate::save_load::open_save(world),
            (Phase::Menu | Phase::Playing, Action::Load) => crate::save_load::open_load(world),
            _ => {}
        }
    }
    // Menu/confirmation input and the click that dismisses them never reach map commands.
    if phase != Phase::Playing
        || world.resource::<Session>().phase != Phase::Playing
        || world.resource::<Session>().dirty
    {
        world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }
}
fn primary_action(action: Action, playing: bool) -> bool {
    matches!(
        action,
        Action::Start(_) | Action::GuidedReview(_) | Action::Review(_) | Action::Cancel
    ) || (!playing && action == Action::Scenarios)
}

fn rebuild_ui(world: &mut World) {
    let roots = world
        .query_filtered::<Entity, With<MenuRoot>>()
        .iter(world)
        .collect::<Vec<_>>();
    for root in roots {
        let _ = world.despawn(root);
    }
    let phase = world.resource::<Session>().phase;
    let error = world.resource::<Session>().error.clone();
    let active = world.resource::<Session>().active;
    let playable_status = if active == Some(Scenario::ItalyObjectives) {
        Some(objective_demo_status(
            world.resource::<SimulationResource>(),
        ))
    } else {
        active
            .filter(|choice| choice.is_playable_encounter())
            .map(|_| {
                named_playable_status(
                    world.resource::<SimulationResource>().state(),
                    world.get_resource::<V3PlayablePresentation>(),
                    world
                        .get_resource::<crate::clock::ClockControl>()
                        .is_none_or(|c| c.is_paused()),
                )
            })
    };
    let camera = world
        .query_filtered::<(Entity, &mut Camera), With<MenuCamera>>()
        .iter_mut(world)
        .map(|(e, mut c)| {
            c.is_active = phase != Phase::Playing;
            e
        })
        .next();
    let theme = world.resource::<OperationalUiTheme>().clone();
    let playing = phase == Phase::Playing;
    let mut node = Node {
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        row_gap: px(if phase == Phase::Browsing { 8 } else { 14 }),
        padding: UiRect::all(px(26)),
        ..default()
    };
    if playing {
        if matches!(
            active,
            Some(
                Scenario::ItalyEncounter
                    | Scenario::ItalyV3Playable
                    | Scenario::ItalyV3Logistics
                    | Scenario::ItalyObjectives
            )
        ) {
            node.left = px(400);
        } else {
            node.right = px(416);
        }
        node.top = px(12);
        node.padding = UiRect::all(px(theme.panel_padding));
        node.border = UiRect::top(px(3.));
        node.row_gap = px(5);
        node.overflow = Overflow::scroll_y();
    } else {
        node.width = percent(100);
        node.height = percent(100);
        node.align_items = AlignItems::Center;
        node.justify_content = JustifyContent::FlexStart;
        node.padding.top = if phase == Phase::Browsing {
            vh(9.)
        } else {
            vh(20.)
        };
        node.overflow = Overflow::scroll_y();
    }
    let root = world
        .spawn((
            node,
            BackgroundColor(if playing {
                theme.panel_background
            } else {
                crate::ui_theme::GRAPHITE
            }),
            BorderColor::all(theme.accent),
            GlobalZIndex(1000),
            Persistent,
            MenuRoot,
            crate::ui_theme::UiPointerSurface,
        ))
        .id();
    if playing && world.contains_resource::<crate::hud::HudLayout>() {
        world.entity_mut(root).insert((
            crate::hud::HudPanel::Menu,
            Visibility::Hidden,
            bevy::ui::ScrollPosition::default(),
        ));
    }
    if !playing {
        world
            .entity_mut(root)
            .insert((MenuScrollViewport, ScrollPosition::default()));
        crate::ui_theme::widgets::chart(world, root);
    }
    if !playing && let Some(camera) = camera {
        world.entity_mut(root).insert(UiTargetCamera(camera));
    }
    let font = world.resource::<crate::oob_panel::BrowserFont>().0.clone();
    let hud_present = world.contains_resource::<crate::hud::HudLayout>();
    let browser_menu = (phase == Phase::Browsing).then(|| {
        world.init_resource::<ScenarioCatalogue>();
        world.init_resource::<ScenarioBrowser>();
        crate::scenario_catalogue::browser_menu(
            world.resource::<ScenarioCatalogue>(),
            world.resource::<ScenarioBrowser>(),
            active.is_some(),
        )
    });
    let review = world
        .get_resource::<ScenarioBrowser>()
        .and_then(|b| b.review);
    let active_review = world
        .get_resource::<ActiveReview>()
        .and_then(|guide| guide.0);
    let mut add_text = |text: String, size: f32| {
        let heading = size >= 24.;
        let eyebrow = size <= 12.;
        let alert = text.starts_with("Could not") || text.starts_with("Map unavailable");
        let e = world
            .spawn((
                Text::new(text),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(size),
                    weight: if heading || eyebrow {
                        bevy::text::FontWeight::SEMIBOLD
                    } else {
                        default()
                    },
                    ..default()
                },
                TextColor(if alert {
                    theme.critical
                } else if eyebrow {
                    theme.accent
                } else if heading {
                    theme.text
                } else {
                    theme.secondary
                }),
                Node {
                    flex_shrink: 0.,
                    margin: UiRect::bottom(px(if heading { 6. } else { 0. })),
                    max_width: px(
                        if playing
                            && matches!(
                                active,
                                Some(
                                    Scenario::ItalyEncounter
                                        | Scenario::ItalyV3Playable
                                        | Scenario::ItalyV3Logistics
                                        | Scenario::ItalyObjectives
                                )
                            )
                        {
                            296
                        } else {
                            660
                        },
                    ),
                    ..default()
                },
            ))
            .id();
        world.entity_mut(root).add_child(e);
        e
    };
    if !playing && phase != Phase::Browsing {
        add_text("O P E R A T I O N A L    C O M M A N D".into(), 12.);
        add_text("Project Echelon".into(), 44.);
    }
    let mut buttons = Vec::new();
    match phase {
        Phase::Menu => {
            add_text("Northern Italy   /   Po Valley".into(), 16.);
            if let Some(error) = error {
                add_text(
                    format!("Could not load the selected scenario.\n{error}"),
                    14.0,
                );
            }
            buttons.push(("Scenarios".into(), Action::Scenarios));
            buttons.push(("Load Game".into(), Action::Load));
            buttons.push(("Quit".into(), Action::Quit));
        }
        Phase::Browsing => {
            if let Some(menu) = browser_menu {
                add_text("PROJECT ECHELON     /     SCENARIOS".into(), 12.);
                add_text(menu.title.into(), 32.0);
                for detail in menu.details {
                    add_text(detail, 14.0);
                }
                if let Some(error) = error {
                    add_text(format!("Could not start the scenario. {error}"), 14.0);
                }
                buttons = menu.buttons;
            }
        }
        Phase::Replace(choice) => {
            let name = review.map_or_else(
                || crate::scenario_catalogue::definition(choice).name,
                |start| start.title,
            );
            add_text(
                format!(
                    "Replace the current session with {name}? Unsaved progress will be discarded after the new scenario validates."
                ),
                18.0,
            );
            buttons.push(("Replace session and Start".into(), Action::Discard));
            buttons.push(("Back to Scenarios".into(), Action::Cancel));
        }
        Phase::Loading(..) => {
            add_text(
                "Loading scenario… validating terrain and preparing formations.".into(),
                18.0,
            );
        }
        Phase::Confirm => {
            add_text(
                "Return to Menu? The current battle will be discarded.".into(),
                18.0,
            );
            buttons.push(("Discard battle and return".into(), Action::Discard));
            buttons.push(("Continue battle".into(), Action::Cancel));
        }
        Phase::Playing => {
            add_text("SESSION".into(), 12.);
            if let Some(scenario) = active {
                add_text(
                    crate::scenario_catalogue::definition(scenario)
                        .name
                        .to_owned(),
                    18.,
                );
            }
            if let Some(review) = active_review {
                add_text(
                    format!(
                        "Current test · {}\nF1 for controls and expected result.",
                        review.title
                    ),
                    14.,
                );
                if let Some(next) = review.next() {
                    buttons.push((
                        format!("Next test · {}", next.title),
                        Action::NextReview(next),
                    ));
                }
            }
            let status = playable_status
                .or_else(|| {
                    active
                        .filter(|choice| matches!(choice, Scenario::ItalyV3Defence(_)))
                        .map(|choice| encounter_status(choice, false))
                })
                .or_else(|| {
                    (active == Some(Scenario::ItalyV3Supply))
                        .then(|| crate::supply::scenario_description().into())
                })
                .or_else(|| {
                    (active == Some(Scenario::BattleGroupSupply))
                        .then(|| battle_group_supply_description().into())
                });
            if let Some(status) = status {
                if !hud_present {
                    let label = add_text(status, 13.0);
                    world.entity_mut(label).insert(EncounterStatus);
                }
                buttons.push((
                    if active == Some(Scenario::BattleGroupSupply) {
                        "Restart guided sandbox"
                    } else if active == Some(Scenario::ItalyV3Supply) {
                        "Restart supply sandbox"
                    } else if matches!(
                        active,
                        Some(
                            Scenario::ItalyEncounter
                                | Scenario::ItalyV3Playable
                                | Scenario::ItalyV3Logistics
                                | Scenario::ItalyObjectives
                        )
                    ) {
                        "Restart encounter"
                    } else {
                        "Restart encounter (discard current)"
                    }
                    .into(),
                    Action::RestartEncounter,
                ));
            }
            buttons.push(("Return to Menu [Esc]".into(), Action::Return));
            buttons.push(("Scenarios".into(), Action::Scenarios));
            buttons.push(("Save Game".into(), Action::Save));
            buttons.push(("Load Game".into(), Action::Load));
            let view = world.resource::<crate::overview::Overview>();
            if !world.contains_resource::<crate::hud::HudLayout>() {
                buttons.push((view.label().into(), Action::Overview));
                buttons.push((
                    format!(
                        "Terrain only: {}",
                        if view.terrain_only { "on" } else { "off" }
                    ),
                    Action::TerrainOnly,
                ));
            }
        }
    }
    if playing && world.contains_resource::<crate::hud::HudLayout>() {
        buttons.sort_by_key(|(_, action)| match action {
            Action::Save => 0,
            Action::Load => 1,
            Action::Scenarios => 2,
            Action::Return => 3,
            _ => 4,
        });
    }
    #[derive(Clone, Copy, PartialEq)]
    enum BrowserRow {
        Scenarios,
        ReviewCategory,
        ReviewRows,
        ReviewControls,
        Countries,
        Opponent,
        OpponentPosture,
        Launch,
        Options,
    }
    let browsing = phase == Phase::Browsing;
    let mut current_row = None;
    for (label, action) in buttons {
        let enabled = match action {
            Action::Review(_) | Action::GuidedReview(_) => {
                world.resource::<ScenarioCatalogue>().0.iter().any(|entry| {
                    entry.definition.scenario == Scenario::ItalyFreePlay
                        && entry.availability.is_ok()
                })
            }
            Action::Start(choice) => {
                world
                    .get_resource::<ScenarioBrowser>()
                    .is_some_and(|browser| browser.selected == Some(choice))
                    && world
                        .get_resource::<ScenarioCatalogue>()
                        .is_some_and(|catalogue| {
                            catalogue.0.iter().any(|entry| {
                                entry.definition.scenario == choice && entry.availability.is_ok()
                            })
                        })
            }
            _ => true,
        };
        let button = world
            .spawn((
                Button,
                crate::ui_theme::UiButtonEnabled(enabled),
                action,
                Node {
                    width: if matches!(action,Action::ReviewCategory(_) | Action::ReviewSearch) {px(704.)} else if browsing {px(348.)}else if playing{percent(100.)}else{px(358.)},
                    max_width:percent(100.),
                    min_height:px(if playing{34.}else if browsing{40.}else{50.}),
                    align_items:AlignItems::Center,
                    justify_content:if matches!(action,Action::SelectScenario(_) | Action::SelectReview(_) | Action::ReviewCategory(_) | Action::ReviewSearch) || playing{JustifyContent::FlexStart}else{JustifyContent::Center},
                    border:UiRect::left(px(if matches!(action,Action::SelectScenario(_)){3.}else{0.})),
                    flex_shrink:0.,
                    padding:UiRect::axes(px(14.),px(if playing{5.}else{9.})),
                    ..default()
                },
                BackgroundColor(theme.button_normal),
                BorderColor::all(if matches!(action,Action::SelectScenario(c) if world.resource::<ScenarioBrowser>().selected==Some(c)) {theme.accent}else{theme.border}),
                crate::ui_theme::UiPointerSurface,
            ))
            .id();
        let text = world
            .spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(if playing || browsing { 14.0 } else { 17.0 }),
                    weight: if primary_action(action, playing) {
                        bevy::text::FontWeight::BOLD
                    } else {
                        bevy::text::FontWeight::MEDIUM
                    },
                    ..default()
                },
                TextColor(if !enabled {
                    theme.disabled_tint
                } else if primary_action(action, playing) {
                    crate::ui_theme::GRAPHITE
                } else {
                    theme.text
                }),
            ))
            .id();
        world.entity_mut(button).add_child(text);
        let parent = if browsing {
            let group = match action {
                Action::ReviewCategory(_) => BrowserRow::ReviewCategory,
                Action::SelectReview(_) | Action::BrowseBattleGroups => BrowserRow::ReviewRows,
                Action::Review(_)
                | Action::GuidedReview(_)
                | Action::ReviewSearch
                | Action::ClearReviewSearch => BrowserRow::ReviewControls,
                Action::SelectScenario(_) => BrowserRow::Scenarios,
                Action::ChooseFaction(_) => BrowserRow::Countries,
                Action::ChooseOpponent(_) => BrowserRow::Opponent,
                Action::ChooseOpponentPosture(_) => BrowserRow::OpponentPosture,
                Action::Start(_) | Action::Back => BrowserRow::Launch,
                _ => BrowserRow::Options,
            };
            match current_row {
                Some((previous, row)) if previous == group => row,
                _ => {
                    let row = world
                        .spawn(Node {
                            width: px(704),
                            max_width: percent(100),
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            flex_shrink: 0.,
                            column_gap: px(8),
                            row_gap: px(6),
                            ..default()
                        })
                        .id();
                    if let Some(title) = match group {
                        BrowserRow::Scenarios => Some("CHOOSE A SCENARIO"),
                        BrowserRow::Countries => Some("COMMAND COUNTRY"),
                        BrowserRow::Opponent => Some("OPPONENT"),
                        BrowserRow::OpponentPosture => Some("AI POSTURE"),
                        _ => None,
                    } {
                        let label = world
                            .spawn((
                                Text::new(title),
                                crate::ui_theme::widgets::label(12., 650),
                                TextColor(theme.accent),
                                Node {
                                    width: px(704.),
                                    max_width: percent(100.),
                                    margin: UiRect::top(px(5.)),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                            ))
                            .id();
                        world.entity_mut(root).add_child(label);
                    }
                    world.entity_mut(root).add_child(row);
                    current_row = Some((group, row));
                    row
                }
            }
        } else {
            root
        };
        world.entity_mut(parent).add_child(button);
    }
    if playing && hud_present {
        crate::hud::add_restore_button(world, root, &theme);
    }
    world.resource_mut::<Session>().dirty = false;
}

pub(crate) fn starts_in_menu(app: &App) -> bool {
    app.world()
        .get_resource::<Session>()
        .is_some_and(|s| !s.direct)
}

/// Native input evidence resolves the same rendered restart button as a player.
pub(crate) fn encounter_restart_button(world: &mut World) -> Option<Entity> {
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| (*action == Action::RestartEncounter).then_some(entity))
}

pub(crate) fn persistence_button(world: &mut World, save: bool) -> Option<Entity> {
    let expected = if save { Action::Save } else { Action::Load };
    world
        .query::<(Entity, &Action)>()
        .iter(world)
        .find_map(|(entity, action)| (*action == expected).then_some(entity))
}

#[derive(Resource, Default)]
struct NativeProbe {
    frame: u32,
    baseline: Option<ech_sim::GameState>,
}

/// Exercise the rendered menu without supplying the CLI scenario or review.
#[derive(Resource)]
struct ReviewCapture {
    directory: PathBuf,
    frame: u32,
}

/// Capture the initial paused session using the normal Free Play launch path.
fn march_review_probe(world: &mut World) {
    let mut probe = world.resource_mut::<ReviewCapture>();
    probe.frame += 1;
    let frame = probe.frame;
    use crate::clock::{ClockButtonAction as Action, ClockControl, SpeedLevel, apply_clock_button};
    match frame {
        48 => {
            let path = world
                .resource::<ReviewCapture>()
                .directory
                .join("opening.ppm");
            assert_eq!(active_scenario(world), Some(Scenario::ItalyFreePlay));
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            let state = world.resource::<SimulationResource>().state();
            eprintln!(
                "Project Echelon review tick {} plans {}",
                state.clock().elapsed().value(),
                state.relocation_plans().count()
            );
            crate::hud_probe::save_screenshot(world, path);
        }
        58 if std::env::var("ECH_FRONTAGE_REVIEW").as_deref() == Ok("march-hq") => {
            let mut clock = world.resource_mut::<ClockControl>();
            apply_clock_button(&mut clock, Action::SelectSpeed(SpeedLevel::Five));
            apply_clock_button(&mut clock, Action::PauseToggle);
        }
        72 if world.resource::<ClockControl>().is_paused() => {
            world.write_message(AppExit::Success);
        }
        72..=1500 => {
            let state = world.resource::<SimulationResource>().state();
            if state.clock().elapsed().value() >= 384 {
                for front in state.front_line_orders() {
                    let Some(hq) =
                        state.headquarters_positioning_diagnostic(front.commanding_formation())
                    else {
                        continue;
                    };
                    assert!(hq.current_position_acceptable);
                    eprintln!(
                        "Project Echelon HQ {:?} arrived at {:?} behind front {:?}",
                        hq.unit_id, hq.current_position, hq.distance_to_front
                    );
                }
                apply_clock_button(
                    &mut world.resource_mut::<ClockControl>(),
                    Action::PauseToggle,
                );
                world.resource_mut::<ReviewCapture>().frame = 1501;
            } else {
                assert!(frame < 1500, "HQ follow did not reach tick 384");
            }
        }
        1512 => {
            let path = world
                .resource::<ReviewCapture>()
                .directory
                .join("arrived.ppm");
            crate::hud_probe::save_screenshot(world, path);
        }
        1536 => {
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

/// Native rendered browser exercise. Pointer coordinates come from retained UI
/// layout; keyboard and mouse input enter before the actual Bevy focus system.
#[derive(Resource, Default)]
struct ReviewBrowserProbe {
    step: u8,
    settle: u8,
    attempts: u16,
    pointer: Option<Vec2>,
    click: bool,
    gesture: Option<(MouseButton, guided::Edge)>,
    guided: bool,
    opening_fronts: Vec<ech_sim::FrontLineOrderId>,
    guided_frames: u8,
    wheel: f32,
    motion: Vec2,
    text: Option<&'static str>,
    key: Option<KeyCode>,
}

fn review_browser_probe_input(world: &mut World) {
    use bevy::input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    };
    let (point, click, wheel, text, key) = {
        let mut probe = world.resource_mut::<ReviewBrowserProbe>();
        (
            probe.pointer.take(),
            std::mem::take(&mut probe.click),
            std::mem::take(&mut probe.wheel),
            probe.text.take(),
            probe.key.take(),
        )
    };
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    let Ok((entity, mut window)) = world
        .query_filtered::<(Entity, &mut Window), With<bevy::window::PrimaryWindow>>()
        .single_mut(world)
    else {
        return;
    };
    if point.is_some() {
        window.bypass_change_detection().focused = true;
    }
    let scale = window.scale_factor();
    window
        .bypass_change_detection()
        .set_cursor_position(point.map(|point| point / scale));
    if let Some(key) = key {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
    }
    if click {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
    }
    if let Some((button, edge)) = world.resource_mut::<ReviewBrowserProbe>().gesture.take() {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        if !matches!(edge, guided::Edge::Down) {
            mouse.clear();
            if matches!(edge, guided::Edge::Up) {
                mouse.release(button);
            }
        }
    }
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::new(0., wheel);
    let motion = std::mem::take(&mut world.resource_mut::<ReviewBrowserProbe>().motion);
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = motion;
    if let Some(value) = text {
        world.write_message(KeyboardInput {
            key_code: KeyCode::KeyM,
            logical_key: Key::Character(value.into()),
            state: ButtonState::Pressed,
            text: Some(value.into()),
            repeat: false,
            window: entity,
        });
    }
}

fn review_probe_click(world: &mut World, action: Action) -> bool {
    let buttons: Vec<_> = world
        .query::<(Entity, &Action, &UiGlobalTransform)>()
        .iter(world)
        .filter(|(_, candidate, _)| **candidate == action)
        .map(|(entity, _, transform)| (entity, transform.affine().translation))
        .collect();
    if let Some((_, point)) = buttons
        .iter()
        .find(|(entity, _)| crate::hud_probe::rendered_entity(world, *entity))
    {
        let mut probe = world.resource_mut::<ReviewBrowserProbe>();
        probe.pointer = Some(*point);
        probe.click = true;
        return true;
    }
    if let Some((_, point)) = buttons.first() {
        let viewport = world
            .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<MenuScrollViewport>>()
            .iter(world)
            .next()
            .map(|(node, transform)| (transform.affine().translation, node.size().y));
        if let Some((center, height)) = viewport {
            let mut probe = world.resource_mut::<ReviewBrowserProbe>();
            probe.pointer = Some(center);
            probe.wheel = if point.y > center.y + height * 0.25 {
                -4.
            } else {
                4.
            };
        }
    }
    false
}

fn review_browser_probe(world: &mut World) {
    let mut capture = world.resource_mut::<ReviewCapture>();
    capture.frame += 1;
    if capture.frame == 1 {
        std::fs::create_dir_all(&capture.directory).expect("browser capture directory");
        let guided = std::env::var_os("ECH_GUIDED_CAPTURE").is_some();
        world.resource_mut::<ReviewBrowserProbe>().guided = guided;
        if guided {
            if let Some(width @ (1280 | 1920 | 2560)) = std::env::var("ECH_UX_WIDTH")
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                && let Ok(mut window) = world
                    .query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>()
                    .single_mut(world)
            {
                window.resolution.set_scale_factor_override(Some(1.));
                window.resolution.set(width as f32, (width * 9 / 16) as f32);
            }
            if let Some(scale) = std::env::var("ECH_UX_SCALE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
            {
                world
                    .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                    .configured_scale = scale.clamp(0.5, 2.);
            }
        }
        return;
    }
    if capture.frame < 25 {
        return;
    }
    let directory = capture.directory.clone();
    let step = {
        let mut run = world.resource_mut::<ReviewBrowserProbe>();
        if run.settle > 0 {
            run.settle -= 1;
            return;
        }
        run.attempts += 1;
        assert!(
            run.attempts
                < if run.guided && matches!(run.step, 14 | 29) {
                    2400
                } else {
                    160
                },
            "browser pointer step {} unavailable",
            run.step
        );
        run.step
    };
    let milan = Review::from_launch("milan", ech_sim::FactionId::SideA, false).unwrap();
    use crate::scenario_catalogue::reviews::Category;
    let success = match step {
        6.. if world.resource::<ReviewBrowserProbe>().guided => {
            guided::smoke(world, step, &directory)
        }
        0 => review_probe_click(world, Action::Scenarios),
        1 => review_probe_click(world, Action::Group(ScenarioGroup::DeveloperLegacy)),
        2 => review_probe_click(world, Action::Group(ScenarioGroup::Review)),
        3 => {
            assert!(
                world
                    .resource::<ScenarioBrowser>()
                    .reviews
                    .expanded(Category::Essential)
            );
            crate::hud_probe::save_screenshot(world, directory.join("reviews.ppm"));
            review_probe_click(world, Action::ReviewCategory(Category::Essential))
        }
        4 => {
            assert!(
                !world
                    .resource::<ScenarioBrowser>()
                    .reviews
                    .expanded(Category::Essential)
            );
            review_probe_click(world, Action::ReviewCategory(Category::Essential))
        }
        5 => {
            assert!(
                world
                    .resource::<ScenarioBrowser>()
                    .reviews
                    .expanded(Category::Essential)
            );
            review_probe_click(world, Action::ReviewSearch)
        }
        6 => {
            assert!(world.resource::<ScenarioBrowser>().reviews.typing);
            world.resource_mut::<ReviewBrowserProbe>().text = Some("milan");
            true
        }
        7 => {
            assert_eq!(world.resource::<ScenarioBrowser>().reviews.query, "milan");
            crate::hud_probe::save_screenshot(world, directory.join("filtered.ppm"));
            review_probe_click(world, Action::SelectReview(milan))
        }
        8 => {
            assert_eq!(
                world.resource::<ScenarioBrowser>().reviews.selected,
                Some(milan)
            );
            crate::hud_probe::save_screenshot(world, directory.join("brief.ppm"));
            review_probe_click(world, Action::Review(milan))
        }
        9 => {
            if active_scenario(world) != Some(Scenario::ItalyFreePlay) {
                return;
            }
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            let simulation = world.resource::<SimulationResource>();
            assert_eq!(simulation.clock().elapsed().value(), 102);
            assert!(simulation.state().opponent().is_none());
            assert_eq!(world.resource::<ActiveReview>().0, Some(milan));
            crate::hud_probe::save_screenshot(world, directory.join("milan.ppm"));
            world.resource_mut::<ReviewBrowserProbe>().key = Some(KeyCode::F1);
            true
        }
        10 => {
            assert!(
                world
                    .resource::<crate::hud::HudLayout>()
                    .visible(crate::hud::HudPanel::Reference)
            );
            crate::hud_probe::save_screenshot(world, directory.join("keys.ppm"));
            true
        }
        11 => {
            world.write_message(AppExit::Success);
            return;
        }
        _ => unreachable!(),
    };
    if success {
        let mut run = world.resource_mut::<ReviewBrowserProbe>();
        run.step += 1;
        run.attempts = 0;
        run.settle = if run
            .gesture
            .is_some_and(|(_, edge)| !matches!(edge, guided::Edge::Up))
            || (run.guided && run.step == 22)
        {
            0
        } else {
            8
        };
    }
}
fn native_probe(world: &mut World) {
    world.resource_mut::<NativeProbe>().frame += 1;
    let frame = world.resource::<NativeProbe>().frame;
    let action = match frame {
        40 | 190 | 305 | 490 | 590 => Some(Action::Scenarios),
        310 => Some(Action::Back),
        45 | 195 | 495 => Some(Action::Group(ScenarioGroup::DeveloperLegacy)),
        50 | 500 => Some(Action::SelectScenario(Scenario::Original)),
        200 => Some(Action::SelectScenario(Scenario::Italy)),
        60 => Some(Action::Start(Scenario::Original)),
        140 | 460 => Some(Action::Return),
        160 | 480 => Some(Action::Discard),
        210 => Some(Action::Start(Scenario::Italy)),
        290 | 350 => Some(Action::Overview),
        510 => Some(Action::Start(Scenario::Original)),
        600 => Some(Action::ChooseFaction(ech_sim::FactionId::SideB)),
        603 if free_play_opponent_requested() => Some(Action::ChooseOpponent(true)),
        610 => {
            let entry = world
                .resource::<ScenarioCatalogue>()
                .0
                .iter()
                .find(|entry| entry.definition.scenario == Scenario::ItalyFreePlay)
                .expect("Free Play catalogue entry");
            if let Err(reason) = &entry.availability {
                eprintln!(
                    "Project Echelon scenario probe: skipped Free Play launch because the V3 package is unavailable: {reason}"
                );
                assert!(
                    world
                        .query::<(&Action, &crate::ui_theme::UiButtonEnabled)>()
                        .iter(world)
                        .any(
                            |(action, enabled)| *action == Action::Start(Scenario::ItalyFreePlay)
                                && !enabled.0
                        )
                );
                world.write_message(AppExit::Success);
                return;
            }
            Some(Action::Start(Scenario::ItalyFreePlay))
        }
        625 => Some(Action::Discard),
        715 => {
            world.write_message(AppExit::Success);
            None
        }
        _ => None,
    };
    if let Some(action) = action {
        let button = world
            .query::<(Entity, &Action)>()
            .iter(world)
            .find_map(|(e, a)| (*a == action).then_some(e))
            .expect("native probe button exists");
        if matches!(frame, 600 | 603 | 610 | 625) {
            assert!(
                crate::hud_probe::rendered_entity(world, button),
                "Free Play control must be visible and enabled at frame {frame}"
            );
        }
        world.entity_mut(button).insert(Interaction::Pressed);
        // Exercise the production interaction handler while the synthetic press is retained.
        interact(world);
        if let Ok(mut button) = world.get_entity_mut(button) {
            button.insert(Interaction::None);
        }
    }
    if matches!(frame, 120 | 270 | 570) {
        let sim = world.resource::<SimulationResource>();
        assert_eq!(sim.clock().elapsed(), ech_sim::SimTick::ZERO);
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        assert!(
            world
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        assert_eq!(
            sim.state().map().len(),
            if frame == 270 { 2230 } else { 331 }
        );
        assert!(
            world
                .resource::<crate::selection::MapSelection>()
                .selected()
                .is_none()
        );
        if frame != 270 {
            assert_eq!(sim.state(), SimulationResource::provisional().state());
        }
        if frame != 270 {
            assert_eq!(
                world
                    .query_filtered::<Entity, With<crate::rivers::RiverOverlay>>()
                    .iter(world)
                    .count(),
                0
            );
        }
        if frame == 270 {
            let terrain = world.resource::<ImportedTerrain>().0.as_ref().unwrap();
            assert_eq!(terrain.metadata["format"], "ECHMAP02");
            assert_eq!(terrain.macros.len(), 16);
            assert_eq!(terrain.rivers.edges.len(), 1042);
            assert!(terrain.rivers.warning.is_none());
            assert_eq!(
                world
                    .query_filtered::<Entity, With<crate::rivers::RiverOverlay>>()
                    .iter(world)
                    .count(),
                1
            );
            world.resource_mut::<NativeProbe>().baseline =
                Some(world.resource::<SimulationResource>().state().clone());
        }
    }
    if frame == 280 {
        world
            .resource_mut::<crate::selection::MapSelection>()
            .set_selected(Some(ech_core::MicroHexCoord::new(0, 0)));
    }
    if frame == 340 {
        assert!(
            world
                .query_filtered::<&Visibility, With<crate::overview::MacroBoundary>>()
                .iter(world)
                .all(|v| *v == Visibility::Visible)
        );
        assert!(world.resource::<crate::overview::Overview>().enabled);
        assert_eq!(
            world.resource::<SimulationResource>().state(),
            world.resource::<NativeProbe>().baseline.as_ref().unwrap()
        );
    }
    if frame == 315 {
        assert_eq!(world.resource::<Session>().phase, Phase::Playing);
        assert_eq!(
            world.resource::<SimulationResource>().state(),
            world.resource::<NativeProbe>().baseline.as_ref().unwrap()
        );
        assert_eq!(
            world
                .resource::<crate::selection::MapSelection>()
                .selected(),
            Some(ech_core::MicroHexCoord::new(0, 0))
        );
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    }
    if frame == 370 {
        for _ in 0..400 {
            world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        let position = world
            .resource::<SimulationResource>()
            .unit(ech_sim::UnitId::new(1001))
            .unwrap()
            .position();
        world
            .resource_mut::<crate::selection::MapSelection>()
            .set_selected(Some(position));
        let line = world
            .resource::<SimulationResource>()
            .state()
            .front_line_orders()
            .next()
            .unwrap()
            .id();
        world
            .resource_mut::<crate::frontline::FrontLineToolState>()
            .select_order(Some(line));
    }
    if frame == 690 {
        assert_eq!(
            world.resource::<Session>().active,
            Some(Scenario::ItalyFreePlay)
        );
        let sim = world.resource::<SimulationResource>();
        assert_eq!(sim.player_faction(), Some(ech_sim::FactionId::SideB));
        assert_eq!(
            sim.state().opponent().map(|ai| ai.faction),
            free_play_opponent_requested().then_some(ech_sim::FactionId::SideA)
        );
        assert_eq!(sim.clock().elapsed(), ech_sim::SimTick::ZERO);
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        assert!(sim.state().river_crossings().enabled());
        assert!(sim.state().supply_config().is_some());
        assert!(
            sim.state()
                .personnel_pools(ech_sim::FactionId::SideB)
                .is_some()
        );
        assert!(sim.state().playable_encounter().is_none());
        assert!(sim.state().logistics_commander().is_none());
        // V3 renders a faction selector and separate hierarchy rows.
        let mut labels = world.query::<&Text>();
        assert!(labels.iter(world).any(|text| text.as_str() == "B  ›"));
        assert!(
            labels
                .iter(world)
                .any(|text| text.starts_with("B 1st Infantry"))
        );
        assert!(
            !labels
                .iter(world)
                .any(|text| text.starts_with("A 1st Infantry"))
        );
        eprintln!("Project Echelon scenario probe: Free Play opened paused as Country B");
    }
    let name = match frame {
        30 => Some("01-menu"),
        43 => Some("08-northern-italy"),
        120 => Some("02-original"),
        180 => Some("03-returned-menu"),
        205 => Some("09-developer-legacy"),
        270 => Some("04-italy-local"),
        330 => Some("05-italy-overview"),
        430 => Some("06-italy-deployed"),
        570 => Some("07-original-fresh"),
        605 => Some("10-free-play-country-b"),
        690 => Some("11-free-play-paused"),
        _ => None,
    };
    if let Some(name) = name {
        use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
        let directory = std::env::var_os("ECH_SCENARIO_CAPTURE_DIRECTORY")
            .map_or_else(|| PathBuf::from("target/scenario-menu-v2"), PathBuf::from);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("{name}.ppm"));
        world
            .spawn(Screenshot::primary_window())
            .observe(move |event: On<ScreenshotCaptured>| {
                let image = event.image.clone().try_into_dynamic().unwrap().to_rgb8();
                let mut bytes =
                    format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
                bytes.extend_from_slice(image.as_raw());
                std::fs::write(&path, bytes).unwrap();
            });
        let zoom = world
            .query_filtered::<&Projection, With<Camera3d>>()
            .iter(world)
            .find_map(|p| match p {
                Projection::Orthographic(p) => Some(p.scale),
                _ => None,
            });
        eprintln!(
            "Project Echelon scenario probe: {name}, zoom={zoom:?}, phase={:?}, tick={}",
            world.resource::<Session>().phase,
            world
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value()
        );
    }
}

fn button_surfaces(
    theme: Res<OperationalUiTheme>,
    browser: Res<ScenarioBrowser>,
    session: Res<Session>,
    mut buttons: Query<(
        &Action,
        &Interaction,
        &crate::ui_theme::UiButtonEnabled,
        &mut BackgroundColor,
    )>,
) {
    for (action, interaction, enabled, mut color) in &mut buttons {
        let selected = match action {
            Action::ChooseFaction(faction) => browser.controlled_faction == *faction,
            Action::ChooseOpponent(enabled) => browser.computer_opponent == *enabled,
            Action::ChooseOpponentPosture(posture) => browser.opponent_posture == *posture,
            Action::SelectScenario(choice) => browser.selected == Some(*choice),
            Action::SelectReview(review) => browser.reviews.selected == Some(*review),
            Action::ReviewSearch => browser.reviews.typing,
            _ => false,
        };
        color.set_if_neq(BackgroundColor(
            if primary_action(*action, session.phase == Phase::Playing) {
                theme.primary(*interaction, enabled.0)
            } else {
                theme.button_color(*interaction, enabled.0, selected)
            },
        ));
    }
}

/// The main menu scrolls at the same configured scale as play. No session is active.
fn scroll_menu(
    scroll: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut panels: Query<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        With<MenuScrollViewport>,
    >,
) {
    let Some(scroll) = scroll else {
        return;
    };
    if scroll.delta.y == 0. {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(point) = window.cursor_position().map(|p| p * window.scale_factor()) else {
        return;
    };
    for (node, transform, mut position) in &mut panels {
        if node.contains_point(*transform, point) {
            let max =
                ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
            position.y = (position.y - scroll.delta.y * 28.).clamp(0., max);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playable_encounter_has_separate_v2_launch_and_strict_time_limit() {
        assert_eq!(
            imported_choice(Some("italy-encounter")),
            Some(Scenario::ItalyEncounter)
        );
        assert!(!Scenario::ItalyEncounter.is_v3());
        for value in ["0", "-1", "1.5", "oops", "18446744073709551616"] {
            assert!(parse_encounter_limit(value).is_err(), "{value}");
        }
        assert_eq!(parse_encounter_limit("384"), Ok(384));
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy");
        let (encounter, map) = load_scenario_from(Scenario::ItalyEncounter, &path).unwrap();
        let (sandbox, original_map) = load_scenario_from(Scenario::Italy, &path).unwrap();
        assert_eq!(encounter.state().map(), sandbox.state().map());
        assert_eq!(map.unwrap().metadata["format"], "ECHMAP02");
        assert_eq!(original_map.unwrap().metadata["format"], "ECHMAP02");
        assert!(sandbox.state().playable_encounter().is_none());
        let text = playable_encounter_status(encounter.state(), None, true);
        assert!(text.contains("4h 00m"));
        assert!(text.contains("96h 00m"));
        assert!(!text.contains("Prepare"));
    }

    #[test]
    fn playable_encounter_restart_uses_existing_full_reload_boundary() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: false,
            active: Some(Scenario::ItalyEncounter),
        });
        restart_encounter(app.world_mut());
        assert_eq!(
            app.world().resource::<Session>().phase,
            Phase::Loading(Scenario::ItalyEncounter, 0)
        );
    }

    #[test]
    fn v3_playable_choice_and_restart_preserve_old_scenario_routes() {
        assert_eq!(
            imported_choice(Some("italy-v3-playable")),
            Some(Scenario::ItalyV3Playable)
        );
        assert_eq!(Scenario::ItalyV3Playable.slug(), "italy-v3-playable-v1");
        assert!(scenario_from_slug("italy-v3-playable").is_err());
        assert_eq!(
            scenario_from_slug("italy-v3-playable-v1"),
            Ok(Scenario::ItalyV3Playable)
        );
        assert!(Scenario::ItalyV3Playable.is_v3());
        assert!(Scenario::ItalyV3Playable.is_encounter());
        assert_eq!(Scenario::ItalyEncounter.slug(), "italy-encounter");
        assert_eq!(Scenario::ItalyV3.slug(), "italy-v3");
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: false,
            active: Some(Scenario::ItalyV3Playable),
        });
        restart_encounter(app.world_mut());
        assert_eq!(
            app.world().resource::<Session>().phase,
            Phase::Loading(Scenario::ItalyV3Playable, 0)
        );
    }

    #[test]
    fn v3_playable_loading_never_substitutes_v2_or_missing_assets() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy");
        assert!(
            load_scenario_from(Scenario::ItalyV3Playable, &directory)
                .err()
                .is_some_and(|e| e.contains("not a validated Northern Italy V3"))
        );
        assert!(
            load_scenario_from(Scenario::ItalyV3Playable, &directory.join("missing-v3")).is_err()
        );
    }

    #[test]
    #[ignore = "requires the existing external Northern Italy V3 package; run explicitly"]
    fn v3_playable_external_package_hud_cache_and_exact_restart() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../map-generation/output/northern-italy-v3");
        let (simulation, imported) =
            load_scenario_from(Scenario::ItalyV3Playable, &directory).unwrap();
        let (restart, _) = load_scenario_from(Scenario::ItalyV3Playable, &directory).unwrap();
        assert_eq!(simulation.state(), restart.state());
        assert_eq!(simulation.player_faction(), Some(ech_sim::FactionId::SideA));
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(ImportedTerrain(imported));
        let before = app.world().resource::<SimulationResource>().state().clone();
        cache_v3_playable_presentation(app.world_mut(), Scenario::ItalyV3Playable);
        let cache = app.world().resource::<V3PlayablePresentation>();
        let text = named_playable_status(&before, Some(cache), false);
        for expected in [
            "Northern Italy V3",
            "scenario v1",
            "Piacenza",
            "geonames:3171058",
            "9609489",
            "(1, -5)",
            "this one loaded cell",
        ] {
            assert!(text.contains(expected), "missing {expected}: {text}");
        }
        assert!(!text.contains("Prepare"));
        assert!(!text.contains("CommanderObservation"));
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn defensive_encounter_choices_use_v3_without_fallback() {
        for case in DefensiveEncounterCase::ALL {
            let choice =
                imported_choice(Some(&format!("italy-v3-defence-{}", case.slug()))).unwrap();
            assert_eq!(choice, Scenario::ItalyV3Defence(case));
            assert!(choice.is_v3());
            let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy");
            assert!(
                load_scenario_from(choice, &directory)
                    .err()
                    .unwrap()
                    .contains("not a validated Northern Italy V3")
            );
        }
    }

    #[test]
    fn defensive_encounter_restart_reloads_same_case_without_advancing_old_state() {
        let choice = Scenario::ItalyV3Defence(DefensiveEncounterCase::Reinforcement);
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: false,
            active: Some(choice),
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .insert_resource(SimulationResource::provisional());
        let before = app.world().resource::<SimulationResource>().state().clone();
        app.world_mut()
            .spawn((Interaction::Pressed, Action::RestartEncounter));
        interact(app.world_mut());
        assert_eq!(
            app.world().resource::<Session>().phase,
            Phase::Loading(choice, 0)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn preview_paths_cannot_escape_generated_output() {
        for path in [
            "assets/scenarios/northern_italy",
            "map-generation/output",
            "map-generation/output/../../data/raw",
        ] {
            assert!(v3_preview_path(path).is_err());
        }
    }
    #[test]
    fn v3_cli_and_menu_are_distinct_from_preserved_italy_routes() {
        assert_eq!(imported_choice(Some("italy-v3")), Some(Scenario::ItalyV3));
        assert_eq!(imported_choice(Some("italy")), Some(Scenario::Italy));
        assert_eq!(
            imported_choice(Some("italy-candidate")),
            Some(Scenario::ItalyCandidate)
        );
        assert_eq!(imported_choice(None), None);
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Menu,
            error: None,
            dirty: true,
            direct: false,
            active: None,
        })
        .init_resource::<OperationalUiTheme>()
        .insert_resource(crate::oob_panel::BrowserFont(Handle::default()));
        rebuild_ui(app.world_mut());
        let actions = app
            .world_mut()
            .query::<&Action>()
            .iter(app.world())
            .copied()
            .collect::<Vec<_>>();
        assert!(actions.contains(&Action::Scenarios));
        assert!(actions.contains(&Action::Load));
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, Action::Start(_)))
        );
        app.world_mut().resource_mut::<Session>().phase = Phase::Browsing;
        app.init_resource::<ScenarioBrowser>();
        app.world_mut()
            .resource_mut::<ScenarioBrowser>()
            .open_group(ScenarioGroup::DeveloperLegacy);
        rebuild_ui(app.world_mut());
        let actions = app
            .world_mut()
            .query::<&Action>()
            .iter(app.world())
            .copied()
            .collect::<Vec<_>>();
        for scenario in [
            Scenario::Original,
            Scenario::Italy,
            Scenario::ItalyV3,
            Scenario::ItalyV3Rivers,
        ] {
            assert_eq!(
                actions
                    .iter()
                    .filter(|&&action| action == Action::SelectScenario(scenario))
                    .count(),
                1
            );
        }
        assert!(actions.contains(&Action::SelectScenario(Scenario::ItalyCandidate)));
        assert!(!actions.contains(&Action::SelectScenario(Scenario::ItalyFreePlay)));
    }
    #[test]
    fn v3_loading_rejects_missing_assets_and_shipped_v2() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy");
        assert!(
            load_scenario_from(Scenario::ItalyV3, &directory)
                .err()
                .is_some_and(|e| e.contains("not a validated Northern Italy V3"))
        );
        assert!(load_scenario_from(Scenario::ItalyV3, &directory.join("missing-v3")).is_err());
    }
    #[test]
    fn escape_owned_by_battle_does_not_open_session_confirmation() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: true,
            active: Some(Scenario::Original),
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<crate::combat::CombatPanelState>();
        app.world_mut()
            .resource_mut::<crate::combat::CombatPanelState>()
            .select(ech_sim::CombatId::new(999));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        interact(app.world_mut());
        assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Escape),
            "battle handler still receives the key"
        );
        app.world_mut()
            .resource_mut::<crate::combat::CombatPanelState>()
            .close();
        interact(app.world_mut());
        assert_eq!(app.world().resource::<Session>().phase, Phase::Confirm);
    }

    #[derive(Resource, Default)]
    struct Sentinel(u32);

    #[test]
    fn escape_owned_by_relocation_does_not_open_session_confirmation() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: true,
            active: Some(Scenario::Original),
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<crate::relocation::RelocationUi>();
        app.world_mut()
            .resource_mut::<crate::relocation::RelocationUi>()
            .drafting = true;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        interact(app.world_mut());
        assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Escape)
        );
        app.world_mut()
            .resource_mut::<crate::relocation::RelocationUi>()
            .drafting = false;
        interact(app.world_mut());
        assert_eq!(app.world().resource::<Session>().phase, Phase::Confirm);
    }
    #[test]
    fn session_switches_clear_entities_resources_selection_queue_and_clock() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Menu,
            error: None,
            dirty: false,
            direct: false,
            active: None,
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<crate::ui_theme::UiInputCapture>();
        app.init_session_resource::<Sentinel>()
            .init_session_resource::<crate::clock::ClockControl>()
            .init_session_resource::<crate::selection::MapSelection>()
            .init_session_resource::<crate::simulation::CommandQueue>();
        for choice in [Scenario::Original, Scenario::Italy, Scenario::Original] {
            let (simulation, import) = load_scenario_from(
                choice,
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets/scenarios/northern_italy"),
            )
            .unwrap();
            assert_eq!(simulation.clock().elapsed(), ech_sim::SimTick::ZERO);
            app.insert_resource(simulation)
                .insert_resource(ImportedTerrain(import));
            app.world_mut().resource_mut::<Sentinel>().0 = 99;
            app.world_mut()
                .resource_mut::<crate::selection::MapSelection>()
                .set_selected(Some(ech_core::MicroHexCoord::new(0, 0)));
            app.world_mut()
                .resource_mut::<crate::simulation::CommandQueue>()
                .push(ech_sim::GameCommand::IssueAdvanceTo {
                    unit_id: ech_sim::UnitId::new(1001),
                    destination: ech_core::MicroHexCoord::new(0, 0),
                    append: false,
                });
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            let entity = app.world_mut().spawn(Transform::default()).id();
            let dormant = app
                .world_mut()
                .spawn(crate::units::UnitMarker(ech_sim::UnitId::new(1001)))
                .id();
            clear_battle(app.world_mut());
            assert!(app.world().get_entity(entity).is_err());
            assert!(app.world().get_entity(dormant).is_err());
            assert_eq!(app.world().resource::<Sentinel>().0, 0);
            assert!(
                app.world()
                    .resource::<crate::selection::MapSelection>()
                    .selected()
                    .is_none()
            );
            assert!(
                app.world()
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            assert!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .map()
                    .is_empty()
            );
            assert!(
                app.world()
                    .resource::<crate::clock::ClockControl>()
                    .is_paused()
            );
        }
    }

    #[test]
    fn saved_install_preserves_tick_and_authority_while_clearing_drafts_and_caches() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: false,
            active: Some(Scenario::Original),
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<crate::ui_theme::UiInputCapture>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<bevy::input::mouse::AccumulatedMouseMotion>()
        .init_resource::<bevy::input::mouse::AccumulatedMouseScroll>()
        .init_schedule(SessionSetup)
        .insert_resource(SimulationResource::provisional());
        app.init_session_resource::<Sentinel>()
            .init_session_resource::<crate::clock::ClockControl>()
            .init_session_resource::<crate::selection::MapSelection>()
            .init_session_resource::<crate::operational_ui::FormationSelection>()
            .init_session_resource::<crate::relocation::RelocationUi>()
            .init_session_resource::<crate::frontline_objective::ObjectiveTool>()
            .init_session_resource::<crate::selection::ContextualOrderFeedback>()
            .init_session_resource::<crate::simulation::CommandQueue>();
        for _ in 0..11 {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        let expected = app.world().resource::<SimulationResource>().state().clone();
        let snapshot = ech_sim::FrozenSimulation::capture(&expected).unwrap();
        let state = snapshot.restore(expected.map().clone()).unwrap();
        app.world_mut().resource_mut::<Sentinel>().0 = 99;
        app.world_mut()
            .resource_mut::<crate::selection::ContextualOrderFeedback>()
            .set_receipt("Previous command".into(), "Previous admission".into());
        app.world_mut()
            .resource_mut::<crate::relocation::RelocationUi>()
            .drafting = true;
        app.world_mut()
            .resource_mut::<crate::frontline_objective::ObjectiveTool>()
            .drawing = true;
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .set_selected(Some(ech_core::MicroHexCoord::new(0, 0)));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        crate::clock::apply_clock_button(
            &mut app.world_mut().resource_mut::<crate::clock::ClockControl>(),
            crate::clock::ClockButtonAction::PauseToggle,
        );
        install_saved_session(
            app.world_mut(),
            Scenario::Original,
            SimulationResource::new(state),
            None,
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value(),
            11
        );
        assert_eq!(
            ech_sim::FrozenSimulation::capture(
                app.world().resource::<SimulationResource>().state()
            )
            .unwrap()
            .canonical_bytes()
            .unwrap(),
            ech_sim::FrozenSimulation::capture(&expected)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
        assert_eq!(app.world().resource::<Sentinel>().0, 0);
        let receipt = app
            .world()
            .resource::<crate::selection::ContextualOrderFeedback>();
        assert!(receipt.message().is_empty() && receipt.receipt_detail().is_empty());
        assert!(
            !app.world()
                .resource::<crate::relocation::RelocationUi>()
                .drafting
        );
        assert!(
            !app.world()
                .resource::<crate::frontline_objective::ObjectiveTool>()
                .drawing
        );
        assert!(
            app.world()
                .resource::<crate::selection::MapSelection>()
                .selected()
                .is_none()
        );
        assert!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused()
        );
        assert!(
            !app.world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::Space)
        );
        assert!(
            !app.world()
                .resource::<ButtonInput<MouseButton>>()
                .pressed(MouseButton::Right)
        );
        assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
        // A repeated restore rebuilds fresh derived/frontend state each time.
        let state = ech_sim::FrozenSimulation::capture(&expected)
            .unwrap()
            .restore(expected.map().clone())
            .unwrap();
        install_saved_session(
            app.world_mut(),
            Scenario::Original,
            SimulationResource::new(state),
            None,
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value(),
            11
        );
        assert!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused()
        );
    }

    #[test]
    fn restored_terminal_encounter_stays_paused_and_clock_resume_is_inert() {
        use bevy::ecs::system::RunSystemOnce;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/northern_italy");
        let (mut simulation, imported) =
            load_scenario_from(Scenario::ItalyEncounter, &path).unwrap();
        for _ in 0..400 {
            simulation.advance_one_tick();
        }
        assert!(simulation.encounter_finished());
        assert!(
            playable_encounter_status(simulation.state(), None, true).starts_with("MISSION DEFEAT")
        );
        let expected = simulation.state().clone();
        let state = ech_sim::FrozenSimulation::capture(&expected)
            .unwrap()
            .restore(expected.map().clone())
            .unwrap();
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: false,
            active: Some(Scenario::ItalyEncounter),
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<crate::ui_theme::UiInputCapture>()
        .init_resource::<crate::clock::ClockControl>()
        .init_resource::<crate::camera::OperationalCameraSettings>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_schedule(SessionSetup);
        install_saved_session(
            app.world_mut(),
            Scenario::ItalyEncounter,
            SimulationResource::for_player(state, ech_sim::FactionId::SideA),
            imported,
        );
        assert!(
            app.world()
                .resource::<SimulationResource>()
                .encounter_finished()
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .player_faction(),
            Some(ech_sim::FactionId::SideA)
        );
        assert!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused()
        );
        app.world_mut().spawn((
            Button,
            Interaction::Pressed,
            crate::clock::ClockButtonAction::PauseToggle,
        ));
        app.world_mut()
            .run_system_once(crate::clock::handle_clock_click)
            .unwrap();
        assert!(
            app.world()
                .resource::<crate::clock::ClockControl>()
                .is_paused()
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .playable_encounter(),
            expected.playable_encounter()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().clock(),
            expected.clock()
        );
        let debrief = hud_objective_status(app.world());
        assert!(debrief.starts_with("MISSION DEFEAT"));
        assert!(debrief.contains("Side B completed the required 4h 00m uninterrupted hold."));
        assert!(!debrief.contains("Press Resume"));
        let rules = ech_sim::EncounterRules {
            deadline_ticks: 1,
            ..default()
        };
        let mut short = ech_sim::build_playable_encounter(expected.map().clone(), rules).unwrap();
        short.state.advance_one_tick();
        let victory = playable_encounter_status(&short.state, None, true);
        assert!(victory.starts_with("MISSION VICTORY"));
        assert!(victory.contains("deadline passed without Side B completing its 4h 00m hold."));
    }
    #[test]
    fn missing_and_corrupt_assets_recover_to_menu_then_original() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Loading(Scenario::Italy, 2),
            error: None,
            dirty: false,
            direct: false,
            active: None,
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<crate::ui_theme::UiInputCapture>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_schedule(SessionSetup);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/scenario-corrupt-test");
        std::fs::create_dir_all(&root).unwrap();
        for name in [
            "northern_italy.echmap",
            "northern_italy_metadata.json",
            "northern_italy_macrohexes.geojson",
        ] {
            std::fs::write(root.join(name), b"{}").unwrap();
        }
        for path in [root.join("missing"), root] {
            let before = app
                .world()
                .get_resource::<SimulationResource>()
                .map(|simulation| simulation.state().clone());
            let active = app.world().resource::<Session>().active;
            finish_load(
                app.world_mut(),
                Scenario::Italy,
                load_scenario_from(Scenario::Italy, &path),
            );
            assert_eq!(
                app.world().resource::<Session>().phase,
                if active.is_some() {
                    Phase::Browsing
                } else {
                    Phase::Menu
                }
            );
            assert!(app.world().resource::<Session>().error.is_some());
            if let Some(before) = before {
                assert_eq!(
                    app.world().resource::<SimulationResource>().state(),
                    &before
                );
            } else {
                assert!(
                    app.world()
                        .resource::<SimulationResource>()
                        .state()
                        .map()
                        .is_empty()
                );
            }
            finish_load(
                app.world_mut(),
                Scenario::Original,
                load_scenario(Scenario::Original),
            );
            assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
            assert_eq!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .map()
                    .len(),
                331
            );
        }
    }
    #[test]
    fn menu_and_loading_do_not_run_game_systems() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Menu,
            error: None,
            dirty: false,
            direct: false,
            active: None,
        })
        .init_resource::<Sentinel>();
        app.add_session_systems(Update, |mut s: ResMut<Sentinel>| s.0 += 1);
        app.update();
        assert_eq!(app.world().resource::<Sentinel>().0, 0);
        app.world_mut().resource_mut::<Session>().phase = Phase::Loading(Scenario::Italy, 0);
        app.update();
        assert_eq!(app.world().resource::<Sentinel>().0, 0);
        app.world_mut().resource_mut::<Session>().phase = Phase::Playing;
        app.update();
        assert_eq!(app.world().resource::<Sentinel>().0, 1);
    }
}
