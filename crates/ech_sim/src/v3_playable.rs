//! One authored encounter bound to the unchanged, validated Northern Italy V3
//! package. Source IDs select real cells; labels never select gameplay locations.

use std::collections::BTreeMap;

use ech_core::{MicroHexCoord, imported_map::ImportedMap};

use crate::{
    AdvanceRoutePlan, CommandResult, DEFAULT_PLANNING_HORIZON, EncounterRules, EncounterState,
    FactionId, FormationId, FrontLineCommandResult, FrontLineEdge, FrontLineObjectiveMode,
    FrontLineObjectiveRequest, FrontLineObjectiveSpec, FrontLineOrderId, GameCommand, GameState,
    HexDirection, MovementProfile, OobStructuralPolicy, OrderOfBattleDefinition, RelocationRequest,
    TerritorialControl, Unit, UnitId, UnitRole,
};

pub const V3_PLAYABLE_MAP_VERSION: u32 = 3;
pub const V3_PLAYABLE_SCENARIO_VERSION: u32 = 1;
pub const V3_PLAYABLE_SCENARIO_ID: &str = "italy-v3-playable-v1";
pub const V3_PLAYABLE_PLACE_ID: &str = "geonames:3171058";
pub const V3_PLAYABLE_TARGET_GLOBAL_ID: u32 = 9_609_489;
pub const V3_PLAYABLE_TARGET: MicroHexCoord = MicroHexCoord::new(1, -5);
pub const V3_PLAYABLE_PLAYER: FormationId = FormationId::new(110);
pub const V3_PLAYABLE_OPPONENT: FormationId = FormationId::new(210);
pub const V3_PLAYABLE_PLAYER_HQ_DESTINATION: MicroHexCoord = MicroHexCoord::new(-3, -5);
/// Nearby hostile operational point. It is not a named city or the scenario
/// victory condition; ordinary Capture and Hold retains its one-cell scope.
pub const V3_PLAYABLE_CAPTURE_TARGET: MicroHexCoord = MicroHexCoord::new(2, -5);
/// Load-time route checks: all six potentially committed opponents against
/// all three existing alternate approach cells. No validation repeats per tick.
pub const V3_PLAYABLE_APPROACH_VALIDATIONS: usize = 18;

/// A single explicitly legal point, scoped by the loaded map's stable grid and
/// version. This does not claim ownership of any other urban member cell.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedObjectiveBinding {
    pub map_id: String,
    pub place_id: String,
    pub name: String,
    pub target_global_id: u32,
    pub target: MicroHexCoord,
    pub map_version: u32,
    pub scenario_version: u32,
}

/// Scenario victory retains the accepted defender/attacker contract. Operational
/// Hold and Capture and Hold remain separate optional player commands.
#[must_use]
pub fn v3_playable_rules() -> EncounterRules {
    EncounterRules {
        objective: V3_PLAYABLE_TARGET,
        hold_ticks: 16,
        deadline_ticks: 384,
    }
}

/// Resolve an immutable named point once at load. Missing, conflicting or
/// differently anchored evidence fails closed without moving the target.
pub fn v3_playable_objective(imported: &ImportedMap) -> Result<NamedObjectiveBinding, String> {
    if imported.metadata["candidate"]["scenario_version"] != V3_PLAYABLE_MAP_VERSION
        || imported.metadata["grid"]["grid_id"] != "echelon-spherical-mercator-odd-r-v1"
    {
        return Err("Playable V3 requires the Northern Italy V3 map/grid identity".into());
    }
    let places = imported
        .candidate_data
        .as_ref()
        .and_then(|data| data.places.as_ref())
        .ok_or("Playable V3 requires validated named places")?;
    let mut matches = places
        .cities
        .iter()
        .filter(|place| place.id == V3_PLAYABLE_PLACE_ID);
    let place = matches
        .next()
        .ok_or("Playable V3 Piacenza binding missing")?;
    if matches.next().is_some()
        || place.name != "Piacenza"
        || place.geoname_id != Some(3_171_058)
        || place.anchor_global_id != V3_PLAYABLE_TARGET_GLOBAL_ID
        || place.anchor_lonlat.is_some()
        || !place
            .member_global_ids
            .contains(&V3_PLAYABLE_TARGET_GLOBAL_ID)
        || place.source_reference != "https://www.geonames.org/3171058/"
    {
        return Err("Playable V3 Piacenza binding is invalid or ambiguous".into());
    }
    let matching_cells = imported
        .cells
        .iter()
        .filter(|(_, cell)| cell.global_id == V3_PLAYABLE_TARGET_GLOBAL_ID)
        .map(|(&coordinate, _)| coordinate)
        .collect::<Vec<_>>();
    if matching_cells.as_slice() != [V3_PLAYABLE_TARGET]
        || !imported
            .map
            .get(V3_PLAYABLE_TARGET)
            .is_some_and(|tile| tile.is_traversable())
    {
        return Err("Playable V3 Piacenza target cell is missing, ambiguous or illegal".into());
    }
    Ok(NamedObjectiveBinding {
        map_id: "echelon-spherical-mercator-odd-r-v1".into(),
        place_id: place.id.clone(),
        name: place.name.clone(),
        target_global_id: V3_PLAYABLE_TARGET_GLOBAL_ID,
        target: V3_PLAYABLE_TARGET,
        map_version: V3_PLAYABLE_MAP_VERSION,
        scenario_version: V3_PLAYABLE_SCENARIO_VERSION,
    })
}

/// Fresh encounter data, including the one existing Division-owned command
/// source used by the accepted operational objective controls.
pub struct V3PlayableEncounter {
    pub state: GameState,
    pub player_formation: FormationId,
    pub player_source: FrontLineOrderId,
    pub focus: MicroHexCoord,
    pub objective: NamedObjectiveBinding,
}

// Authored from the loaded V3 records around Piacenza, not translated V2 spawns.
// The final entry is the sole actual Division HQ. Stable source IDs are resolved
// once; absence or any changed geographic coordinate rejects construction.
const SIDE_A_CELLS: [(u32, MicroHexCoord); 10] = [
    (9_609_489, MicroHexCoord::new(1, -5)),
    (9_604_539, MicroHexCoord::new(0, -7)),
    (9_604_535, MicroHexCoord::new(0, -3)),
    (9_594_633, MicroHexCoord::new(-2, -4)),
    (9_594_634, MicroHexCoord::new(-2, -5)),
    (9_594_635, MicroHexCoord::new(-2, -6)),
    (9_594_636, MicroHexCoord::new(-2, -7)),
    (9_599_589, MicroHexCoord::new(-1, -8)),
    (9_599_584, MicroHexCoord::new(-1, -3)),
    (9_589_685, MicroHexCoord::new(-3, -7)),
];
const SIDE_B_CELLS: [(u32, MicroHexCoord); 10] = [
    (9_624_344, MicroHexCoord::new(4, -6)),
    (9_624_342, MicroHexCoord::new(4, -4)),
    (9_619_394, MicroHexCoord::new(3, -7)),
    (9_629_297, MicroHexCoord::new(5, -7)),
    (9_629_295, MicroHexCoord::new(5, -5)),
    (9_634_247, MicroHexCoord::new(6, -6)),
    (9_634_245, MicroHexCoord::new(6, -4)),
    (9_639_200, MicroHexCoord::new(7, -7)),
    (9_639_198, MicroHexCoord::new(7, -5)),
    (9_639_196, MicroHexCoord::new(7, -3)),
];

/// Build only from the caller's already validated V3 package. Neither this
/// function nor the recurring commander edits terrain or writes runtime positions.
pub fn build_v3_playable_encounter(
    imported: &ImportedMap,
    rules: EncounterRules,
) -> Result<V3PlayableEncounter, String> {
    build_v3_playable_encounter_with_environment(imported, rules, None)
}

/// Install an explicitly new scenario environment before frontage/opening
/// commands. The ordinary playable constructor retains its original path.
pub(crate) fn build_v3_playable_encounter_with_environment(
    imported: &ImportedMap,
    rules: EncounterRules,
    environment: Option<(crate::RiverCrossings, crate::SupplyConfig)>,
) -> Result<V3PlayableEncounter, String> {
    let objective = v3_playable_objective(imported)?;
    if rules.objective != objective.target || rules.hold_ticks == 0 || rules.deadline_ticks == 0 {
        return Err(
            "Playable V3 requires its bound Piacenza point and positive tick durations".into(),
        );
    }
    let by_id: BTreeMap<_, _> = imported
        .cells
        .iter()
        .map(|(&coordinate, cell)| (cell.global_id, coordinate))
        .collect();
    if by_id.len() != imported.cells.len() {
        return Err("Playable V3 map contains duplicate stable cell IDs".into());
    }
    let mut state = GameState::new(imported.map.clone());
    for tile in imported.map.iter() {
        let coordinate = tile.coordinate();
        state
            .set_control(
                coordinate,
                TerritorialControl::Controlled(if coordinate.q() <= objective.target.q() {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            )
            .map_err(|error| format!("Playable V3 control: {error:?}"))?;
    }
    let mut formations = Vec::new();
    for (faction, side, base, formation, cells) in [
        (FactionId::SideA, "A", 1000, 110, SIDE_A_CELLS),
        (FactionId::SideB, "B", 2000, 210, SIDE_B_CELLS),
    ] {
        crate::scenario::add_standard_division(
            &mut formations,
            faction,
            None,
            side,
            crate::scenario::StandardDivisionSpec {
                division: formation,
                regiments: [formation + 1, formation + 3, formation + 4],
                leaves: std::array::from_fn(|i| base * 10 + 1 + i as u32),
                battalions: std::array::from_fn(|i| base + 1 + i as u32),
                hq: base + 90,
                designation: "1st",
                display_order: 0,
            },
        );
        for (index, (global_id, coordinate)) in cells.into_iter().enumerate() {
            if by_id.get(&global_id) != Some(&coordinate)
                || !state
                    .map()
                    .get(coordinate)
                    .is_some_and(|tile| tile.is_traversable())
                || state.control_at(coordinate) != Some(TerritorialControl::Controlled(faction))
            {
                return Err(format!(
                    "Playable V3 spawn {global_id} at {coordinate:?} is invalid"
                ));
            }
            let (id, role) = if index == 9 {
                (base + 90, UnitRole::Headquarters)
            } else {
                (base + 1 + index as u32, UnitRole::Battalion)
            };
            state
                .insert_unit(Unit::new_with_role(
                    UnitId::new(id),
                    faction,
                    format!("{side} Piacenza {id}"),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                    role,
                ))
                .map_err(|error| format!("Playable V3 spawn capacity: {error}"))?;
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| format!("Playable V3 hierarchy: {error}"))?;
    if let Some((crossings, supply)) = environment {
        state.set_river_crossings(crossings)?;
        state.enable_supply(supply)?;
    }

    // Admission proves actual HQ identity, friendly destinations, complete
    // cohort layout and friendly routes before installing any scenario source.
    for (faction, formation, hq_destination, facing) in [
        (
            FactionId::SideA,
            V3_PLAYABLE_PLAYER,
            V3_PLAYABLE_PLAYER_HQ_DESTINATION,
            HexDirection::East,
        ),
        (
            FactionId::SideB,
            V3_PLAYABLE_OPPONENT,
            MicroHexCoord::new(6, -3),
            HexDirection::West,
        ),
    ] {
        state
            .preview_formation_relocation(RelocationRequest {
                issuing_faction: faction,
                formation,
                hq_destination,
                facing,
            })
            .map_err(|error| format!("Playable V3 friendly HQ deployment: {error:?}"))?;
    }
    let approaches = crate::playable_encounter::encounter_approaches(objective.target)
        .ok_or("Playable V3 approach overflow")?;
    for unit_id in (2001..=2006).map(UnitId::new) {
        for approach in approaches {
            if !matches!(
                crate::plan_advance_route(&state, unit_id, approach, DEFAULT_PLANNING_HORIZON),
                Ok(AdvanceRoutePlan::Found(_))
            ) {
                return Err(format!(
                    "Playable V3 approach {approach:?} is not reachable by {unit_id}"
                ));
            }
        }
    }
    let result = state
        .apply_faction_command(
            FactionId::SideA,
            &GameCommand::CreateFrontLineOrder {
                issuing_faction: FactionId::SideA,
                commanding_formation: V3_PLAYABLE_PLAYER,
                edges: vec![FrontLineEdge::new(
                    objective.target,
                    MicroHexCoord::new(2, -5),
                    HexDirection::East,
                )],
            },
        )
        .map_err(|error| format!("Playable V3 source authority: {error:?}"))?;
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
        order_id: player_source,
        ..
    }) = result
    else {
        return Err(format!("Playable V3 frontage: {result:?}"));
    };
    for (mode, target) in [
        (FrontLineObjectiveMode::Hold, objective.target),
        (
            FrontLineObjectiveMode::CaptureAndHold,
            V3_PLAYABLE_CAPTURE_TARGET,
        ),
    ] {
        state
            .preview_frontline_objective(FrontLineObjectiveRequest {
                issuing_faction: FactionId::SideA,
                source: player_source,
                execution_source: None,
                objective: FrontLineObjectiveSpec {
                    target,
                    mode,
                    minimum_holders: 1,
                    secure_ticks: 0,
                },
                relocation_handoffs: Vec::new(),
                offensive_handoff: None,
            })
            .map_err(|error| format!("Playable V3 objective eligibility: {error}"))?;
    }
    state.encounter = Some(EncounterState::new(
        rules,
        V3_PLAYABLE_PLAYER,
        V3_PLAYABLE_OPPONENT,
        state.effective_operational_manoeuvre_battalion_ids(V3_PLAYABLE_OPPONENT),
    ));
    Ok(V3PlayableEncounter {
        state,
        player_formation: V3_PLAYABLE_PLAYER,
        player_source,
        focus: objective.target,
        objective,
    })
}
