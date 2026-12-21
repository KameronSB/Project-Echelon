//! App-only hierarchy intent adapters. Every source is explicit and revalidated;
//! accepted intents cross the ordinary authoritative GameCommand boundary.
use std::collections::BTreeSet;
pub(crate) mod gesture;

use ech_sim::{FormationId, FormationKind, GameCommand, UnitId, UnitRole};

use crate::{
    operational_ui::FormationSelection, selection::MapSelection, simulation::SimulationResource,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HierarchyAction {
    CreateCorps,
    FormArmy,
    FormArmyGroup,
}

impl HierarchyAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::CreateCorps => "Create Corps",
            Self::FormArmy => "Form Army",
            Self::FormArmyGroup => "Form Army Group",
        }
    }
}

/// Retain sources separately from any later destination/chooser selection.
/// Stable IDs are re-resolved at submission; this snapshot grants no authority.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct HierarchySources {
    pub(crate) formations: Vec<FormationId>,
    pub(crate) physical_units: Vec<UnitId>,
}
impl HierarchySources {
    pub(crate) fn capture(units: &MapSelection, formations: &FormationSelection) -> Self {
        Self {
            formations: formations.iter().collect(),
            physical_units: units.units().iter().collect(),
        }
    }
}

pub(crate) fn resolve(
    action: HierarchyAction,
    simulation: &SimulationResource,
    units: &MapSelection,
    formations: &FormationSelection,
) -> Result<GameCommand, String> {
    resolve_sources(
        action,
        simulation,
        &HierarchySources::capture(units, formations),
    )
}

pub(crate) fn resolve_sources(
    action: HierarchyAction,
    simulation: &SimulationResource,
    sources: &HierarchySources,
) -> Result<GameCommand, String> {
    preview_sources(action, simulation, sources).map(|(command, _)| command)
}

/// Returns the same validated intent and distinct source count used for admission.
pub(crate) fn preview_sources(
    action: HierarchyAction,
    simulation: &SimulationResource,
    sources: &HierarchySources,
) -> Result<(GameCommand, usize), String> {
    let state = simulation.state();
    let oob = state.oob();
    let tick = state.clock().elapsed();
    let mut selected = sources.formations.iter().copied().collect::<BTreeSet<_>>();
    for &id in &sources.physical_units {
        let unit = state.unit(id).ok_or_else(|| {
            "A selected unit is unavailable. Select its current command formation.".to_owned()
        })?;
        if unit.role() != UnitRole::Headquarters {
            return Err("The selection includes a Battalion. Clear physical Battalion selection before creating a command formation.".into());
        }
        if !unit.is_on_map() || !state.occupants_at(unit.position()).contains(&id) {
            return Err(
                "A selected HQ is no longer on the map. Select an active formation or physical HQ."
                    .into(),
            );
        }
        let formation = oob
            .hq_formation_for_unit(id)
            .ok_or_else(|| "A selected HQ does not represent a formation.".to_owned())?;
        selected.insert(formation.id());
    }
    if selected.is_empty() {
        return Err("Ctrl-select eligible formations or physical HQs first.".into());
    }
    let mut faction = None;
    for &id in &selected {
        let record = oob
            .formation(id)
            .ok_or("A selected formation is unavailable.")?;
        let name = record.technical_label();
        if !record.is_active() || !record.capabilities().is_independently_commandable() {
            return Err(format!(
                "{name} is not an active independently commandable formation. Select its command owner instead."
            ));
        }
        let lower = matches!(
            record.kind(),
            FormationKind::Division
                | FormationKind::Brigade
                | FormationKind::Regiment
                | FormationKind::AdHocGroup
        );
        let kind_allowed = match action {
            HierarchyAction::CreateCorps => lower,
            HierarchyAction::FormArmy => lower || record.kind() == FormationKind::ArmyCorps,
            HierarchyAction::FormArmyGroup => record.kind() == FormationKind::Army,
        };
        if !kind_allowed {
            return Err(format!(
                "{name} cannot be a source for {}. Clear incompatible selections.",
                action.label()
            ));
        }
        if action != HierarchyAction::CreateCorps
            && state
                .effective_operational_manoeuvre_battalion_ids(id)
                .is_empty()
        {
            return Err(format!(
                "{name} has no effective manoeuvre Battalions. Select an active command with manoeuvre units."
            ));
        }
        if faction.is_some_and(|f| f != record.faction()) {
            return Err(
                "Selected sources belong to different factions. Select commands from one faction."
                    .into(),
            );
        }
        faction = Some(record.faction());
        if action == HierarchyAction::CreateCorps
            && oob.effective_parent(id, tick).is_some_and(|parent| {
                parent.kind() == FormationKind::ArmyCorps && parent.is_runtime_created()
            })
        {
            return Err(format!(
                "{name} already belongs directly to a Corps. Select that Corps for Form Army instead."
            ));
        }
    }
    let Some(issuing_faction) = faction else {
        return Err("Select eligible command sources.".into());
    };
    let raw = selected.into_iter().collect::<Vec<_>>();
    // The live simulation owns normalisation and compatibility, including
    // scheduled overrides and existing delegated Army responsibility.
    let subordinate_formations = match action {
        HierarchyAction::CreateCorps => state.validate_corps_sources(issuing_faction, &raw).map_err(|reason| {
            if matches!(reason,ech_sim::CorpsCreationRejection::TooFewFormations {..}) {
                "Select at least two eligible lower commands. An ancestor and its descendant count once.".into()
            } else if let ech_sim::CorpsCreationRejection::OperationalConflict(id) = reason {
                operational_conflict_reason(state, id)
            } else {
                corps_rejection(&reason)
            }
        })?,
        HierarchyAction::FormArmy => state.validate_army_sources(issuing_faction, &raw).map_err(|reason| {
            if let ech_sim::CommandHierarchyRejection::OperationalConflict(id) = reason {
                operational_conflict_reason(state, id)
            } else {
                army_rejection(&reason)
            }
        })?,
        HierarchyAction::FormArmyGroup => state.validate_army_group_sources(issuing_faction, &raw).map_err(|reason| army_group_rejection(&reason))?,
    };
    let command = match action {
        HierarchyAction::CreateCorps => GameCommand::CreateCorps {
            issuing_faction,
            // Keep all explicit sources for admission to validate again before
            // authoritative ancestor normalization at the current tick.
            subordinate_formations: raw,
        },
        HierarchyAction::FormArmy => GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations: raw,
        },
        HierarchyAction::FormArmyGroup => GameCommand::FormArmyGroup {
            issuing_faction,
            subordinate_formations: raw,
        },
    };
    if !simulation.permits_command(&command) {
        return Err("You cannot issue hierarchy commands for the selected faction. Select your own formations.".into());
    }
    Ok((command, subordinate_formations.len()))
}

/// Explanatory reads only: admission is decided by the shared authoritative
/// predicate above, including responsibilities held by command relatives.
fn operational_conflict_reason(state: &ech_sim::GameState, id: FormationId) -> String {
    let name = state.oob().formation(id).map_or(
        "The selected command",
        ech_sim::FormationRecord::technical_label,
    );
    if let Some(line) = state.front_line_order_for_formation(id) {
        if state.defensive_operation(line.id()).is_some() {
            return format!(
                "{name} owns a defensive front line. Use Defence and Enable / Disable only to regroup this source."
            );
        }
        if state.offensive_plan_for_source(line.id()).is_some() {
            return format!(
                "{name} owns an offensive objective. Use Delete Objective only to regroup this source. To reinforce an Army, select the incoming formation first."
            );
        }
        if state
            .fallback_for_source(line.id())
            .is_some_and(|plan| plan.phase.holds_responsibility())
        {
            return format!(
                "{name} holds fallback responsibility. Use Cancel fallback before regrouping."
            );
        }
    }
    format!(
        "{name} has an operation or reserve responsibility in its command chain. Resolve it in the existing operation or reserve controls before regrouping."
    )
}

pub(crate) fn army_rejection(reason: &ech_sim::CommandHierarchyRejection) -> String {
    hierarchy_rejection(
        reason,
        "Army",
        "Select active independent commands with manoeuvre Battalions.",
    )
}

pub(crate) fn army_group_rejection(reason: &ech_sim::CommandHierarchyRejection) -> String {
    hierarchy_rejection(
        reason,
        "Army Group",
        "Select active independent Armies with manoeuvre Battalions.",
    )
}

fn hierarchy_rejection(
    reason: &ech_sim::CommandHierarchyRejection,
    echelon: &str,
    selection: &str,
) -> String {
    use ech_sim::CommandHierarchyRejection as R;
    match reason {
        R::EmptySelection => format!("Form {echelon} rejected: select eligible formations or physical HQs first."),
        R::IneligibleFormation(_) => selection.into(),
        R::WrongFaction => format!("Form {echelon} rejected: select formations from your own faction."),
        R::AmbiguousCountryOwner => format!("Select formations belonging to one country to fund the new {echelon} headquarters."),
        R::CountryAuthorityRequired => format!("Use the owning country's controls to form this {echelon}."),
        R::OperationalConflict(id) => format!("Formation #{} has a conflicting operation or reserve responsibility. Review its current duty before regrouping.", id.value()),
        R::RequiresReviewedHandoff(id) => format!("Formation #{} reports to another command. Review its independence using Organise before forming this {echelon}.", id.value()),
        R::PendingHandoff(id) => format!("Formation #{} has a pending handoff. Complete or cancel that review first.", id.value()),
        R::TimedReporting(id) => format!("Formation #{} has a timed reporting assignment. Wait for it to expire or review its release first.", id.value()),
        R::IndependentMission(id) => format!("Formation #{} has an independent containment mission. Finish or release that mission before reporting to the new {echelon}.", id.value()),
        R::MissingHeadquarters(id) => format!("Formation #{} needs its existing physical headquarters to report to the new {echelon}.", id.value()),
        R::InvalidHierarchy => "Check administrative roots and existing attachments. Select a detached formation separately from its former superior.".into(),
        R::NoHeadquartersPlacement => format!("Form {echelon} rejected: no friendly traversable cell has room for the required physical HQs."),
        R::IdentityExhausted => "No more command identities are available.".into(),
        _ => format!("Unable to form the {echelon}. Check the selected commands and their current responsibilities."),
    }
}

pub(crate) fn corps_rejection(reason: &ech_sim::CorpsCreationRejection) -> String {
    use ech_sim::CorpsCreationRejection as R;
    match reason {
        R::TooFewFormations {..} => "Create Corps rejected: select at least two eligible independent formations after ancestor normalization.".into(),
        R::WrongFaction {..} => "Create Corps rejected: select formations from your own faction.".into(),
        R::AmbiguousCountryOwner => "Select formations belonging to one country to fund the new Corps headquarters.".into(),
        R::CountryAuthorityRequired => "Use the owning country's controls to create this Corps.".into(),
        R::NoHeadquartersPlacement => "Create Corps rejected: no friendly traversable cell has room for its physical HQ.".into(),
        R::OperationalConflict(_) => "A selected command has an active operation or reserve responsibility. Resolve that responsibility first.".into(),
        R::AlreadyDirectlyCommandedByRuntimeCorps { .. } => "A selected command already reports to a Corps. Use Form Army with that Corps.".into(),
        R::NoCommonAdministrativeCommand => "Create Corps rejected: selected sources have different administrative command roots.".into(),
        R::UnknownFormation(_) | R::InactiveFormation(_) => "A selected command is unavailable. Reselect active formations.".into(),
        R::FormationNotIndependentlyCommandable(_) | R::UnsupportedFormationKind { .. } => "Choose independent Divisions, Brigades or Regiments for the new Corps.".into(),
        R::FutureOperationalAssignment(_) => "A scheduled assignment prevents the selected commands from regrouping.".into(),
        R::RequiresReviewedHandoff(id) => format!("Formation #{} reports to another command. Review its transfer or independence using Organise.", id.value()),
        R::PendingHandoff(id) => format!("Formation #{} has a pending handoff. Complete or cancel it first.", id.value()),
        R::TimedReporting(id) => format!("Formation #{} has a timed reporting assignment. Review its release first.", id.value()),
        R::IndependentMission(id) => format!("Formation #{} holds a separate containment mission. Finish or release it first.", id.value()),
        R::AmbiguousEffectiveSelection => "An effective branch also reports through another command. Review the selection and detachments.".into(),
        R::MissingCommandHost => "The selection needs a valid command headquarters.".into(),
        R::InvalidResultingOrderOfBattle => "These commands cannot report to the same Corps. Check their reporting lines.".into(),
        _ => "No more command identities or positions are available.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::{FactionId, OperationalAssignment, SimTick};

    fn sources(formations: &[u32], physical_units: &[u32]) -> HierarchySources {
        HierarchySources {
            formations: formations.iter().copied().map(FormationId::new).collect(),
            physical_units: physical_units.iter().copied().map(UnitId::new).collect(),
        }
    }

    fn italy_startup() -> ech_sim::GameState {
        let map = ech_core::imported_map::ImportedMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/northern_italy"),
        )
        .expect("checked-in V2 map")
        .map;
        ech_sim::build_northern_italy_scenario(map).expect("normal Italy startup")
    }

    #[test]
    fn hierarchy_normal_italy_defence_rejects_before_submission_and_explicit_disable_releases_it() {
        let state = italy_startup();
        let mut simulation = SimulationResource::new(state.clone());
        let owner = FormationId::new(110);
        let source = state.front_line_order_for_formation(owner).unwrap().id();
        assert!(state.defensive_operation(source).is_some());
        for action in [HierarchyAction::CreateCorps, HierarchyAction::FormArmy] {
            for selected in [
                sources(&[110, 112, 115], &[]),
                sources(&[], &[1090, 1190, 1290]),
            ] {
                let reason = resolve_sources(action, &simulation, &selected).unwrap_err();
                assert!(reason.contains(state.oob().formation(owner).unwrap().technical_label()));
                assert!(reason.contains("defensive front line"));
                assert!(reason.contains("Enable / Disable"));
                assert_eq!(simulation.state(), &state, "preflight is passive");
            }
            let ids = vec![owner, FormationId::new(112), FormationId::new(115)];
            let command = match action {
                HierarchyAction::CreateCorps => GameCommand::CreateCorps {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations: ids,
                },
                HierarchyAction::FormArmy => GameCommand::FormArmy {
                    issuing_faction: FactionId::SideA,
                    subordinate_formations: ids,
                },
                HierarchyAction::FormArmyGroup => unreachable!(),
            };
            let mut authoritative = state.clone();
            let result = authoritative.apply_command(&command);
            assert!(matches!(result,
                ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Rejected(ech_sim::CorpsCreationRejection::OperationalConflict(id)))
                | ech_sim::CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Rejected(ech_sim::CommandHierarchyRejection::OperationalConflict(id))) if id == owner
            ));
            assert_eq!(authoritative, state);
        }
        assert!(
            matches!(simulation.apply_command(&GameCommand::SetDefensiveIntent {
            issuing_faction: FactionId::SideA, source, intent: None
        }), ech_sim::CommandResult::Defensive(ech_sim::DefensiveCommandResult::Disabled(id)) if id == source)
        );
        assert!(!simulation.state().formation_has_operational_conflict(owner));
        assert!(
            simulation.state().front_line_order(source).is_some(),
            "disable retains the authored line"
        );
        for action in [HierarchyAction::CreateCorps, HierarchyAction::FormArmy] {
            let command =
                resolve_sources(action, &simulation, &sources(&[110, 112, 115], &[])).unwrap();
            let mut candidate = simulation.state().clone();
            assert!(matches!(
                candidate.apply_command(&command),
                ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created { .. })
                    | ech_sim::CommandResult::ArmyFormation(
                        ech_sim::ArmyFormationResult::Created { .. }
                    )
            ));
        }
    }

    #[test]
    fn hierarchy_normal_italy_defence_survives_creation_preflight_and_admission() {
        let mut state = italy_startup();
        state
            .enable_personnel(ech_sim::PersonnelConfig::v1(
                [ech_sim::PersonnelPools::new(0, 50_000, 5_000, 2_000); 2],
                ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
            ))
            .unwrap();
        state.enable_named_commanders(17).unwrap();
        let simulation = SimulationResource::new(state.clone());
        let owner = FormationId::new(110);
        let source = state.front_line_order_for_formation(owner).unwrap().id();
        let defence = state.defensive_operation(source).unwrap().clone();
        for action in [HierarchyAction::CreateCorps, HierarchyAction::FormArmy] {
            for selected in [
                sources(&[110, 112, 115], &[]),
                sources(&[], &[1090, 1190, 1290]),
            ] {
                let command = resolve_sources(action, &simulation, &selected).unwrap();
                assert_eq!(simulation.state(), &state, "preflight is passive");
                let mut candidate = state.clone();
                let result = candidate.apply_command(&command);
                assert!(
                    matches!(
                        result,
                        ech_sim::CommandResult::CorpsCreation(
                            ech_sim::CorpsCreationResult::Created { .. }
                        ) | ech_sim::CommandResult::ArmyFormation(
                            ech_sim::ArmyFormationResult::Created { .. }
                        )
                    ),
                    "{result:?}"
                );
                assert_eq!(candidate.defensive_operation(source), Some(&defence));
                assert_eq!(
                    candidate.front_line_order(source),
                    state.front_line_order(source)
                );
                for unit in state.units() {
                    assert_eq!(
                        candidate.unit(unit.id()).unwrap().position(),
                        unit.position()
                    );
                }
            }
        }
    }

    #[test]
    fn hierarchy_normal_italy_independent_regiment_brigade_and_division_are_available() {
        let state = italy_startup();
        let simulation = SimulationResource::new(state.clone());
        let expected = [
            (112, FormationKind::Regiment),
            (115, FormationKind::Brigade),
            (130, FormationKind::Division),
        ];
        for (id, kind) in expected {
            let f = state.oob().formation(FormationId::new(id)).unwrap();
            assert_eq!(f.kind(), kind);
            assert!(f.capabilities().is_independently_commandable());
            assert!(!state.formation_has_operational_conflict(f.id()));
        }
        for ids in [
            vec![112, 115],
            vec![112, 130],
            vec![115, 130],
            vec![112, 115, 130],
        ] {
            for action in [HierarchyAction::CreateCorps, HierarchyAction::FormArmy] {
                let command = resolve_sources(action, &simulation, &sources(&ids, &[])).unwrap();
                assert_eq!(simulation.state(), &state);
                let mut candidate = state.clone();
                let result = candidate.apply_command(&command);
                let selected = ids
                    .iter()
                    .copied()
                    .map(FormationId::new)
                    .collect::<BTreeSet<_>>();
                match result {
                    ech_sim::CommandResult::CorpsCreation(
                        ech_sim::CorpsCreationResult::Created {
                            direct_subordinates,
                            ..
                        },
                    ) => assert_eq!(
                        direct_subordinates.into_iter().collect::<BTreeSet<_>>(),
                        selected
                    ),
                    ech_sim::CommandResult::ArmyFormation(
                        ech_sim::ArmyFormationResult::Created { corps, .. },
                    ) => {
                        let actual = corps
                            .into_iter()
                            .flat_map(|id| {
                                candidate
                                    .oob()
                                    .effective_children(id, candidate.clock().elapsed())
                                    .into_iter()
                                    .map(|f| f.id())
                            })
                            .collect::<BTreeSet<_>>();
                        assert_eq!(actual, selected);
                    }
                    other => panic!("normal Italy {action:?} {ids:?}: {other:?}"),
                }
            }
        }
        assert_eq!(simulation.state(), &state);
    }

    #[test]
    fn hierarchy_sources_combine_physical_hq_and_explicit_formations_once() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        assert_eq!(
            resolve_sources(
                HierarchyAction::CreateCorps,
                &simulation,
                &sources(&[112, 110, 112], &[1190, 1090, 1190]),
            )
            .unwrap(),
            GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
            }
        );
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn hierarchy_sources_reject_every_incompatible_raw_source_without_filtering() {
        let simulation = SimulationResource::provisional();
        let before = simulation.state().clone();
        for (sources, message) in [
            (sources(&[110, 112], &[1001]), "Battalion"),
            (sources(&[110, 112], &[u32::MAX]), "unavailable"),
            (sources(&[110, 112, 111], &[]), "independently commandable"),
            (sources(&[110, 112, 100], &[]), "unavailable"),
            (sources(&[110, 112, u32::MAX], &[]), "unavailable"),
            (sources(&[110, 112, 210], &[]), "different factions"),
        ] {
            let reason = resolve_sources(HierarchyAction::CreateCorps, &simulation, &sources)
                .expect_err("one incompatible raw source rejects the whole intent");
            assert!(reason.contains(message), "{reason}");
            assert_eq!(simulation.state(), &before);
        }
    }

    #[test]
    fn hierarchy_sources_recheck_actor_and_keep_captured_selection_independent() {
        let simulation = SimulationResource::provisional();
        let mut units = MapSelection::default();
        units.select_unit(UnitId::new(1090), FactionId::SideA, false);
        let mut formations = FormationSelection::default();
        formations.select(FormationId::new(112));
        let pending = HierarchySources::capture(&units, &formations);
        // A later destination or inspector focus must not alter retained sources.
        units.select_unit(UnitId::new(2090), FactionId::SideB, false);
        formations.select(FormationId::new(210));
        assert_eq!(pending, sources(&[112], &[1090]));
        assert!(resolve_sources(HierarchyAction::CreateCorps, &simulation, &pending).is_ok());
        let restricted =
            SimulationResource::for_player(simulation.state().clone(), FactionId::SideB);
        let before = restricted.state().clone();
        assert!(
            resolve_sources(HierarchyAction::CreateCorps, &restricted, &pending)
                .unwrap_err()
                .contains("cannot issue")
        );
        assert_eq!(restricted.state(), &before);
    }

    #[test]
    fn hierarchy_ancestor_normalization_uses_effective_membership_but_preserves_raw_admission_ids()
    {
        let mut state = SimulationResource::provisional().state().clone();
        let mut definition = state.oob().definition().clone();
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 500,
                assignee: FormationId::new(112),
                operational_parent: FormationId::new(110),
                effective_tick: SimTick::ZERO,
                expiry_tick: Some(SimTick::new(1)),
                sequence: 500,
            });
        state.install_order_of_battle(definition).unwrap();
        let mut simulation = SimulationResource::new(state);
        let submitted = sources(&[130, 112, 110], &[]);
        let command =
            resolve_sources(HierarchyAction::CreateCorps, &simulation, &submitted).unwrap();
        assert_eq!(
            command,
            GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![
                    FormationId::new(110),
                    FormationId::new(112),
                    FormationId::new(130)
                ],
            }
        );
        assert!(
            resolve_sources(
                HierarchyAction::CreateCorps,
                &simulation,
                &sources(&[110, 112], &[])
            )
            .unwrap_err()
            .contains("ancestor")
        );
        // The authoritative boundary normalizes at admission, after the expiry.
        // Expiry is inclusive in the existing authoritative assignment contract.
        simulation.advance_one_tick();
        simulation.advance_one_tick();
        let result = simulation.apply_player_command(&command).unwrap();
        assert!(
            matches!(result, ech_sim::CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            direct_subordinates, ..
        }) if direct_subordinates == vec![FormationId::new(110), FormationId::new(112), FormationId::new(130)])
        );
    }
}
