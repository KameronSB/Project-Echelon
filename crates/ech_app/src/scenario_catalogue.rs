//! Shared launch/save identities and cheap, session-independent browser metadata.
pub(crate) mod reviews;
use crate::session::{self, Scenario};
use bevy::prelude::*;
use ech_sim::{DefensiveEncounterCase, FactionId};
use std::{collections::BTreeMap, io::Read, path::Path};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ScenarioGroup {
    #[default]
    NorthernItaly,
    DeveloperLegacy,
    Review,
}
impl ScenarioGroup {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::NorthernItaly => "Northern Italy",
            Self::DeveloperLegacy => "Developer / Legacy",
            Self::Review => "Gameplay review",
        }
    }
}

pub(crate) struct ScenarioDefinition {
    pub(crate) scenario: Scenario,
    pub(crate) aliases: &'static [&'static str],
    pub(crate) name: &'static str,
    pub(crate) group: ScenarioGroup,
    pub(crate) map_rules: &'static str,
    pub(crate) purpose: &'static str,
    pub(crate) player: Option<FactionId>,
}
impl ScenarioDefinition {
    pub(crate) fn player_label(&self) -> &'static str {
        if matches!(
            self.scenario,
            Scenario::ItalyFreePlay | Scenario::PersonnelCommand | Scenario::NationalResources
        ) {
            return "Side A or B (session selection)";
        }
        match self.player {
            Some(FactionId::SideA) => "Side A",
            Some(FactionId::SideB) => "Side B",
            None => "Side A or B (explicit sandbox control)",
        }
    }
}

// These identities are shared by CLI admission, the browser, and save authority.
pub(crate) const SCENARIOS: &[ScenarioDefinition] = &[
    ScenarioDefinition {
        scenario: Scenario::ItalyFreePlay,
        aliases: &["free-play", ech_sim::FREE_PLAY_SCENARIO_ID],
        name: "Free Play",
        group: ScenarioGroup::NorthernItaly,
        map_rules: "Map V3 · river crossings, personnel and national supply · free play v1",
        purpose: "Recommended. Choose a country, manage its reserves and command its formations against the AI or another player.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Logistics,
        aliases: &["italy-v3-logistics", "italy-v3-logistics-v1"],
        name: "Defence of Piacenza",
        group: ScenarioGroup::NorthernItaly,
        map_rules: "Map V3 · crossing v1 + supply v1 · opponent logistics policy v1",
        purpose: "Command the defenders against a computer opponent. Prevent a sustained enemy hold on Piacenza before the deadline.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::NationalResources,
        aliases: &["countries", ech_sim::NATIONAL_RESOURCES_SCENARIO_ID],
        name: "Countries and National Resources",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V2 · personnel v1 · country-funded supply",
        purpose: "Compare Country A and B, convert finite manpower, and watch two local sources draw from Country A’s shared stockpile. Starts paused.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::PersonnelCommand,
        aliases: &["personnel-command", "italy-personnel-command-v1"],
        name: "Personnel and Command Sandbox v1",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V2 · personnel v1 · finite reserves · supply connection required",
        purpose: "Inspect staffing and named command links, convert finite manpower, observe bounded replacements and assign an independent HQ. Starts paused; choose A or B.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyEncounter,
        aliases: &["italy-encounter"],
        name: "Northern Italy V2 - Objective encounter",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V2 · scenario v1 · rules v1 · rivers off",
        purpose: "Defend one objective as Side A. Read the mission briefing, locate the target and give your first order while paused.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Playable,
        aliases: &["italy-v3-playable", "italy-v3-playable-v1"],
        name: "Northern Italy V3 - Piacenza encounter",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · scenario v1 · rules v1 · rivers off",
        purpose: "Defend Piacenza; uses the existing balanced encounter roster.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::Italy,
        aliases: &["italy"],
        name: "Northern Italy V2 - Command sandbox",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V2 · rules v1 · rivers display only",
        purpose: "Existing multi-formation roster for Corps, Army and manual command experiments.",
        player: None,
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Rivers,
        aliases: &["italy-v3-rivers", "italy-v3-rivers-v1"],
        name: "Northern Italy V3 - River Crossing Sandbox v1",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · rules v1 + crossing v1 · rivers on",
        purpose: "Existing multi-formation roster; resolved shared-side rivers affect movement and attacks.",
        player: None,
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Supply,
        aliases: &["italy-v3-supply", "italy-v3-supply-v1"],
        name: "Northern Italy V3 - Supply and Isolation Sandbox v1",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · rules v1 + crossing v1 + supply v1 · rivers on",
        purpose: "Finite abstract faction sources, capped unit stock and gradual isolation effects; scenario abstractions, not historical infrastructure.",
        player: None,
    },
    ScenarioDefinition {
        scenario: Scenario::BattleGroupSupply,
        aliases: &["battle-groups-supply", "italy-v3-battle-groups-supply-v1"],
        name: "Battle Groups and Supply - Guided Sandbox",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · rules v1 + crossing v1 + supply v1 · guided roster v1",
        purpose: "Ctrl-select North donor 1020 (-8,-2) and South donor 1040 (-6,3), then create a group hosted by A Battle Group Host Regiment (112). Compare low-stock connected 1010 (-5,1) and isolated 1060 (-8,6). Starts paused; Objectives contains the guide.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyObjectives,
        aliases: &["italy-objectives"],
        name: "Northern Italy V2 - Frontline objective demo",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V2 · rules v1 · rivers off",
        purpose: "Author Hold and Capture and Hold operations as Side A.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3,
        aliases: &["italy-v3"],
        name: "Northern Italy V3 - Terrain sandbox",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · rules v1 · rivers display only",
        purpose: "Preserved experimental urban preset, named places and existing roster.",
        player: None,
    },
    ScenarioDefinition {
        scenario: Scenario::Original,
        aliases: &["original"],
        name: "Original Test Scenario",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Synthetic radius-10 map v1 · rules v1 · rivers off",
        purpose: "Synthetic regression map and independent formations.",
        player: None,
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyCandidate,
        aliases: &["italy-candidate"],
        name: "Northern Italy candidate - Legacy terrain",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Candidate schema v1 · rules v1 · rivers display only",
        purpose: "Preserved developer candidate package; requires its own assets.",
        player: None,
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Defence(DefensiveEncounterCase::Adequate),
        aliases: &["italy-v3-defence-adequate"],
        name: "Northern Italy V3 - Adequate defence fixture",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · defence fixture v1 · rules v1 · rivers off",
        purpose: "Developer defence encounter with adequate coverage.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Defence(DefensiveEncounterCase::Reinforcement),
        aliases: &["italy-v3-defence-gap"],
        name: "Northern Italy V3 - Reinforcement gap fixture",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · defence fixture v1 · rules v1 · rivers off",
        purpose: "Developer reinforcement and coverage-gap encounter.",
        player: Some(FactionId::SideA),
    },
    ScenarioDefinition {
        scenario: Scenario::ItalyV3Defence(DefensiveEncounterCase::Overextended),
        aliases: &["italy-v3-defence-overextended"],
        name: "Northern Italy V3 - Overextended defence fixture",
        group: ScenarioGroup::DeveloperLegacy,
        map_rules: "Map V3 · defence fixture v1 · rules v1 · rivers off",
        purpose: "Developer overextension warning encounter.",
        player: Some(FactionId::SideA),
    },
];

pub(crate) fn from_alias(alias: &str) -> Option<Scenario> {
    SCENARIOS
        .iter()
        .find(|entry| entry.aliases.contains(&alias))
        .map(|entry| entry.scenario)
}
pub(crate) fn definition(scenario: Scenario) -> &'static ScenarioDefinition {
    // Scenario is closed and every variant has a tested immutable catalogue
    // entry. A missing programming-time registration must never select a map.
    SCENARIOS
        .iter()
        .find(|entry| entry.scenario == scenario)
        .expect("every Scenario variant has a catalogue entry")
}

pub(crate) struct CatalogueEntry {
    pub(crate) definition: &'static ScenarioDefinition,
    pub(crate) availability: Result<(), String>,
}
#[derive(Resource)]
pub(crate) struct ScenarioCatalogue(pub(crate) Vec<CatalogueEntry>);
impl FromWorld for ScenarioCatalogue {
    fn from_world(_: &mut World) -> Self {
        let mut families = BTreeMap::new();
        Self(
            SCENARIOS
                .iter()
                .map(|definition| {
                    let availability =
                        session::asset_directory(definition.scenario).and_then(|path| match path {
                            None => Ok(()),
                            Some(path) => families
                                .entry(path.clone())
                                .or_insert_with(|| inspect_package(&path, definition.scenario))
                                .clone(),
                        });
                    CatalogueEntry {
                        definition,
                        availability,
                    }
                })
                .collect(),
        )
    }
}

/// Browse only checks package metadata, required filenames, and the eight-byte
/// binary magic. Full geometry/canonical-edge validation belongs to Start/Load.
fn inspect_package(directory: &Path, scenario: Scenario) -> Result<(), String> {
    let metadata = ech_core::imported_map::ImportedPackageIdentity::read(directory)?;
    let mut magic = [0_u8; 8];
    std::fs::File::open(directory.join("northern_italy.echmap"))
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|error| format!("Required map binary unavailable: {error}"))?;
    if &magic != b"ECHMAP02" || metadata.map_format != "ECHMAP02" || metadata.map_version != 2 {
        return Err("Package does not identify validated Northern Italy V2/V3 terrain".into());
    }
    let mut required = vec![
        "northern_italy_macrohexes.geojson",
        "macro_membership.json",
        "terrain_catalogue.json",
        "terrain_rules_used.json",
    ];
    if scenario == Scenario::ItalyCandidate || scenario.is_v3() {
        if metadata.candidate_schema_version != Some(1) {
            return Err("Required candidate schema v1 metadata is missing".into());
        }
        required.extend(["candidate-data.json", "candidate-rivers.json"]);
    }
    if scenario.is_v3() {
        if metadata.candidate_scenario_version != Some(3) {
            return Err("Required V3 package metadata is missing; V2 is not a fallback".into());
        }
        required.extend(["candidate-places.json", "urban-observations.json"]);
    }
    for name in required {
        if !directory.join(name).is_file() {
            return Err(format!("Required asset is missing: {name}"));
        }
    }
    Ok(())
}

#[derive(Resource)]
pub(crate) struct ScenarioBrowser {
    pub(crate) group: ScenarioGroup,
    pub(crate) selected: Option<Scenario>,
    pub(crate) show_details: bool,
    pub(crate) controlled_faction: FactionId,
    pub(crate) computer_opponent: bool,
    pub(crate) opponent_posture: ech_sim::ForcePosture,
    pub(crate) review: Option<reviews::Review>,
    pub(crate) reviews: reviews::ReviewBrowser,
}
impl Default for ScenarioBrowser {
    fn default() -> Self {
        Self {
            group: ScenarioGroup::NorthernItaly,
            selected: Some(Scenario::ItalyFreePlay),
            show_details: false,
            controlled_faction: FactionId::SideA,
            computer_opponent: false,
            opponent_posture: ech_sim::ForcePosture::Balanced,
            review: None,
            reviews: reviews::ReviewBrowser::open(),
        }
    }
}

impl ScenarioBrowser {
    pub(crate) fn open_group(&mut self, group: ScenarioGroup) {
        self.group = group;
        self.review = None;
        self.reviews = reviews::ReviewBrowser::open();
        self.selected = (group == ScenarioGroup::NorthernItaly).then_some(Scenario::ItalyFreePlay);
        self.show_details = false;
    }
}

pub(crate) struct BrowserMenu {
    pub(crate) title: &'static str,
    pub(crate) details: Vec<String>,
    pub(crate) buttons: Vec<(String, session::Action)>,
}

/// Render from the bounded package checks cached when the catalogue was opened.
pub(crate) fn browser_menu(
    catalogue: &ScenarioCatalogue,
    browser: &ScenarioBrowser,
    active: bool,
) -> BrowserMenu {
    use session::Action;

    if browser.group == ScenarioGroup::Review {
        return reviews::menu(catalogue, browser, active);
    }
    let theatre = browser.group == ScenarioGroup::NorthernItaly;
    let mut details = vec![
        if theatre {
            "Command formations across the Po Valley, its cities and Alpine foothills."
        } else {
            "Choose an older scenario or a test fixture to inspect its map and rules."
        }
        .into(),
    ];
    let mut buttons = Vec::new();
    if !theatre {
        buttons.push((
            "Gameplay review · Free Play".into(),
            Action::Group(ScenarioGroup::Review),
        ));
    }
    let mut selected = None;
    for entry in &catalogue.0 {
        let definition = entry.definition;
        if definition.group != browser.group {
            continue;
        }
        let is_selected = browser.selected == Some(definition.scenario);
        if is_selected {
            selected = Some(entry);
        }
        let mut label = if is_selected {
            format!("{}  ·  Selected", definition.name)
        } else {
            definition.name.to_owned()
        };
        if theatre {
            label.push('\n');
            label.push_str(definition.purpose);
        }
        if entry.availability.is_err() {
            label.push_str("\nMap unavailable");
        }
        buttons.push((label, Action::SelectScenario(definition.scenario)));
    }
    if let Some(entry) = selected {
        let definition = entry.definition;
        if !theatre {
            details.push(definition.purpose.into());
        }
        if definition.scenario == Scenario::BattleGroupSupply {
            details.push("Battle Groups and Supply · 55b8d3d · ~5 min\nKey battle-groups-supply · Country A · paused tick 0\nOpening · Host Regiment with three organic Battalions, no group.\nControls · Tactical, Ctrl-select units 1020 and 1040, Inspect → Create battle group, select host 112, Preview and Confirm.\nExpected · Five Battalions and a separate HQ. Inspect, detach or resume to expiry. Loans return without losing manual orders.".into());
        }
        if let Err(reason) = &entry.availability {
            let help = if definition.scenario.is_v3() {
                " Installation instructions are in docs/northern-italy-v3-package.md."
            } else {
                ""
            };
            details.push(format!("Map unavailable. {reason}.{help}"));
        }
        if browser.show_details || !theatre {
            details.push(format!(
                "{} · {}\n{}",
                definition.map_rules,
                definition.player_label(),
                definition.scenario.slug()
            ));
        }
        if session::scenario_allows_sandbox_control(definition.scenario) {
            for (faction, country) in [(FactionId::SideA, "A"), (FactionId::SideB, "B")] {
                let state = if faction == browser.controlled_faction {
                    "  ·  Selected"
                } else {
                    ""
                };
                buttons.push((
                    format!("Play as Country {country}{state}"),
                    Action::ChooseFaction(faction),
                ));
            }
        }
        if definition.scenario == Scenario::ItalyFreePlay {
            for (enabled, label) in [
                (false, "Human vs human · Manual sandbox"),
                (true, "Human vs AI"),
            ] {
                let suffix = if browser.computer_opponent == enabled {
                    "  ·  Selected"
                } else {
                    ""
                };
                buttons.push((format!("{label}{suffix}"), Action::ChooseOpponent(enabled)));
            }
            if browser.computer_opponent {
                for posture in crate::strength::POSTURES {
                    let label = crate::strength::posture_label(posture);
                    let suffix = if browser.opponent_posture == posture {
                        "  ·  Selected"
                    } else {
                        ""
                    };
                    buttons.push((
                        format!("{label}{suffix}"),
                        Action::ChooseOpponentPosture(posture),
                    ));
                }
            }
        }
        buttons.push(("Start Game".into(), Action::Start(definition.scenario)));
    }
    buttons.push((
        (if active {
            "Back to current session [Esc]"
        } else {
            "Back to Main Menu [Esc]"
        })
        .into(),
        Action::Back,
    ));
    if theatre {
        buttons.push((
            (if browser.show_details {
                "Hide scenario details"
            } else {
                "Scenario details"
            })
            .into(),
            Action::ToggleDetails,
        ));
        buttons.push((
            "Developer / Legacy".into(),
            Action::Group(ScenarioGroup::DeveloperLegacy),
        ));
    } else {
        buttons.push((
            "Back to Northern Italy".into(),
            Action::Group(ScenarioGroup::NorthernItaly),
        ));
    }
    BrowserMenu {
        title: browser.group.label(),
        details,
        buttons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scenario_catalogue_preserves_all_aliases_and_saved_ids() {
        let mut aliases = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        for entry in SCENARIOS {
            assert!(ids.insert(entry.scenario.slug()));
            assert_eq!(
                session::scenario_from_slug(entry.scenario.slug()).unwrap(),
                entry.scenario
            );
            for alias in entry.aliases {
                assert!(aliases.insert(*alias));
                assert_eq!(from_alias(alias), Some(entry.scenario));
            }
        }
        assert_eq!(from_alias("italy"), Some(Scenario::Italy));
        assert_eq!(
            from_alias("italy-v3-playable"),
            Some(Scenario::ItalyV3Playable)
        );
        assert!(session::scenario_from_slug("italy-v3-playable").is_err());
        assert!(session::scenario_from_slug("italy-v3-rivers").is_err());
        assert!(session::scenario_from_slug("italy-v3-supply").is_err());
        assert_eq!(from_alias("italy-v3-supply"), Some(Scenario::ItalyV3Supply));
        assert_eq!(
            from_alias("battle-groups-supply"),
            Some(Scenario::BattleGroupSupply)
        );
        assert_eq!(
            definition(Scenario::BattleGroupSupply).group,
            ScenarioGroup::DeveloperLegacy
        );
        assert_eq!(
            definition(Scenario::BattleGroupSupply).player,
            Some(FactionId::SideA)
        );
        assert_eq!(
            definition(Scenario::Italy).group,
            ScenarioGroup::DeveloperLegacy
        );
        assert_eq!(from_alias("free-play"), Some(Scenario::ItalyFreePlay));
        assert_eq!(
            definition(Scenario::ItalyV3Logistics).aliases,
            &["italy-v3-logistics", "italy-v3-logistics-v1"]
        );
        assert_eq!(
            SCENARIOS
                .iter()
                .filter(|entry| entry.group == ScenarioGroup::NorthernItaly)
                .map(|entry| entry.scenario)
                .collect::<Vec<_>>(),
            [Scenario::ItalyFreePlay, Scenario::ItalyV3Logistics]
        );
        assert_eq!(
            ScenarioBrowser::default().selected,
            Some(Scenario::ItalyFreePlay)
        );
    }
    #[test]
    fn scenario_catalogue_checks_versions_without_loading_map() {
        let v2 =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy");
        assert!(inspect_package(&v2, Scenario::Italy).is_ok());
        assert!(
            inspect_package(&v2, Scenario::ItalyV3Rivers)
                .unwrap_err()
                .contains("schema")
        );
        assert!(
            inspect_package(&v2.join("missing-v3"), Scenario::ItalyV3Rivers)
                .unwrap_err()
                .contains("metadata")
        );
        let v3 = session::asset_directory(Scenario::ItalyFreePlay)
            .unwrap()
            .unwrap();
        if v3.is_dir() {
            assert!(inspect_package(&v3, Scenario::ItalyV3Rivers).is_ok());
        }
    }
}
