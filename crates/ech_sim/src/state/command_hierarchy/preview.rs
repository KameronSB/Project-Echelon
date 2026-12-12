//! Disposable readout of a proposed structural transaction.
use super::*;
use crate::{CountryId, PersonnelCounts, PersonnelPools};

/// The proposed root, followed by its directly reporting Corps for an Army.
/// IDs for new records are tentative until ordinary command admission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandCreationPreview {
    pub root: FormationId,
    pub nodes: Vec<CommandCreationNode>,
    /// Existing physical HQs in the entire resulting operational subtree.
    pub retained_hqs: Vec<UnitId>,
    /// Combined establishment of new HQs. Staffing draws from replacement
    /// pools over time. Creation itself does not reserve or award personnel.
    pub required: Option<PersonnelCounts>,
    pub available: Option<PersonnelPools>,
}

/// A new or retained command with its immediate effective subordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandCreationNode {
    pub id: FormationId,
    pub name: String,
    pub kind: FormationKind,
    pub hq: Option<UnitId>,
    pub created: bool,
    pub children: Vec<FormationId>,
}

/// Preserve the same typed rejection a submitted creation command receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandCreationFailure {
    Corps(CorpsCreationRejection),
    Army(Rejection),
    Unauthorized,
    EncounterFinished,
    Unsupported,
}

impl GameState {
    /// Evaluate an explicit confirmation request on an unpublished copy.
    /// This runs ordinary authority, grouping, placement and OOB checks once
    /// per request. Never poll it from a rendering or diagnostics loop. Only
    /// the original command can be submitted, so every check runs again.
    pub fn preview_command_creation(
        &self,
        actor: Option<CountryId>,
        command: &GameCommand,
    ) -> Result<CommandCreationPreview, CommandCreationFailure> {
        use CommandCreationFailure as Failure;
        if !matches!(
            command,
            GameCommand::CreateCorps { .. } | GameCommand::FormArmy { .. }
        ) {
            return Err(Failure::Unsupported);
        }
        let mut draft = self.clone();
        let result = match actor {
            Some(country) => draft
                .apply_country_command(country, command)
                .map_err(|_| Failure::Unauthorized)?,
            None => draft.apply_command(command),
        };
        let (root, corps) = match result {
            CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => {
                (corps_id, Vec::new())
            }
            CommandResult::ArmyFormation(ArmyFormationResult::Created { army, corps, .. }) => {
                (army, corps)
            }
            CommandResult::CorpsCreation(CorpsCreationResult::Rejected(reason)) => {
                return Err(Failure::Corps(reason));
            }
            CommandResult::ArmyFormation(ArmyFormationResult::Rejected(reason)) => {
                return Err(Failure::Army(reason));
            }
            CommandResult::EncounterFinished => return Err(Failure::EncounterFinished),
            _ => return Err(Failure::Unsupported),
        };
        let tick = draft.clock.elapsed();
        let mut required = None;
        let mut available = None;
        let mut nodes = Vec::with_capacity(1 + corps.len());
        for id in std::iter::once(root).chain(corps) {
            let record = draft.oob.formation(id).ok_or(Failure::Unsupported)?;
            let created = self.oob.formation(id).is_none();
            let hq = record.hq_unit();
            if created
                && let Some(unit) = hq
                && let Some(status) = draft.unit_personnel_status(unit)
            {
                required
                    .get_or_insert_with(PersonnelCounts::default)
                    .add(status.authorised);
                available = draft
                    .unit_country(unit)
                    .and_then(|owner| self.country_personnel_pools(owner));
            }
            nodes.push(CommandCreationNode {
                id,
                name: record.technical_label().to_owned(),
                kind: record.kind(),
                hq,
                created,
                children: draft
                    .oob
                    .effective_children(id, tick)
                    .into_iter()
                    .map(FormationRecord::id)
                    .collect(),
            });
        }
        let retained_hqs = self
            .oob
            .formations()
            .filter(|f| {
                f.hq_unit().is_some() && draft.oob.is_effective_ancestor_of(root, f.id(), tick)
            })
            .filter_map(FormationRecord::hq_unit)
            .collect();
        Ok(CommandCreationPreview {
            root,
            nodes,
            retained_hqs,
            required,
            available,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RiverCrossings, build_northern_italy_free_play};
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};

    fn free_play() -> (GameState, CountryId) {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        let state = build_northern_italy_free_play(map, rivers).unwrap();
        let country = state.unique_country_for_faction(FactionId::SideA).unwrap();
        (state, country)
    }

    fn preview_and_commit(
        state: &mut GameState,
        country: CountryId,
        command: GameCommand,
    ) -> CommandCreationPreview {
        let before = state.clone();
        let plan = state
            .preview_command_creation(Some(country), &command)
            .unwrap();
        assert_eq!(*state, before);
        assert_eq!(
            state.independent_commands_revision(),
            before.independent_commands_revision()
        );
        assert_eq!(plan.available, before.country_personnel_pools(country));
        let result = state.apply_country_command(country, &command).unwrap();
        match result {
            CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) => {
                assert_eq!(army, plan.root)
            }
            CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) => {
                assert_eq!(corps_id, plan.root)
            }
            other => panic!("accepted preview failed at unchanged state: {other:?}"),
        }
        assert_eq!(state.country_personnel_pools(country), plan.available);
        assert_eq!(
            state.command_personnel_state(),
            before.command_personnel_state()
        );
        for unit in before.units() {
            assert_eq!(state.unit(unit.id()), Some(unit));
            assert_eq!(
                state.unit_country(unit.id()),
                before.unit_country(unit.id())
            );
        }
        let mut required = PersonnelCounts::default();
        for node in &plan.nodes {
            let record = state.oob.formation(node.id).unwrap();
            assert_eq!(record.technical_label(), node.name);
            assert_eq!(record.hq_unit(), node.hq);
            assert_eq!(record.kind(), node.kind);
            assert_eq!(
                state
                    .oob
                    .effective_children(node.id, state.clock.elapsed())
                    .into_iter()
                    .map(FormationRecord::id)
                    .collect::<Vec<_>>(),
                node.children
            );
            let hq = node.hq.unwrap();
            assert_eq!(state.unit_country(hq), Some(country));
            if node.created {
                assert!(before.unit(hq).is_none());
                assert!(state.commander_for_formation(node.id).is_none());
                let status = state.unit_personnel_status(hq).unwrap();
                assert_eq!(status.actual.total(), 0);
                required.add(status.authorised);
            } else {
                assert!(plan.retained_hqs.contains(&hq));
            }
        }
        assert_eq!(plan.required, Some(required));
        state.validate_countries().unwrap();
        plan
    }

    #[test]
    fn free_play_army_first_previews_exact_corps_and_empty_hqs_without_a_line() {
        let (state, country) = free_play();
        verify_army_first(state, country);
    }

    #[test]
    #[ignore = "requires the Northern Italy V3 package"]
    fn free_play_v3_preview_followed_by_army_frontage_delegation() {
        let directory = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ech_core::imported_map::ImportedMap::load(&directory).unwrap();
        let rivers =
            RiverCrossings::from_imported(&data.rivers, &data.map, crate::RiverCrossingRules::v1())
                .unwrap();
        let state = build_northern_italy_free_play(data.map, rivers).unwrap();
        let country = state.unique_country_for_faction(FactionId::SideA).unwrap();
        verify_army_first(state, country);
    }

    fn verify_army_first(mut state: GameState, country: CountryId) {
        let selected = state
            .independent_commands(country)
            .iter()
            .map(|r| r.formation)
            .collect::<Vec<_>>();
        let plan = preview_and_commit(
            &mut state,
            country,
            GameCommand::FormArmy {
                issuing_faction: FactionId::SideA,
                subordinate_formations: selected.clone(),
            },
        );
        assert_eq!(plan.retained_hqs.len(), 5);
        assert_eq!(plan.nodes.len(), 3);
        assert!(plan.nodes.iter().all(|node| node.created));
        assert_eq!(plan.required, Some(PersonnelCounts::new(120, 24, 6)));
        let mut grouped = plan
            .nodes
            .iter()
            .skip(1)
            .flat_map(|n| n.children.iter().copied())
            .collect::<Vec<_>>();
        grouped.sort_unstable();
        assert_eq!(grouped, selected);
        assert!(state.independent_commands(country).is_empty());
        assert!(state.front_line_orders().next().is_none());

        // The same central contact chain used for the Italy demonstration
        // sectors. Author it only after creation and leave defence off.
        let edges = (-3..=0)
            .flat_map(|r| {
                let friendly = MicroHexCoord::new(0, r);
                [
                    FrontLineEdge::new(
                        friendly,
                        MicroHexCoord::new(1, r - 1),
                        HexDirection::NorthEast,
                    ),
                    FrontLineEdge::new(friendly, MicroHexCoord::new(1, r), HexDirection::East),
                ]
            })
            .collect();
        let result = state
            .apply_country_command(
                country,
                &GameCommand::CreateFrontLineOrder {
                    issuing_faction: FactionId::SideA,
                    commanding_formation: plan.root,
                    edges,
                },
            )
            .unwrap();
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("initial Army line: {result:?}");
        };
        let delegation = state.army_delegation(order_id).unwrap();
        assert_eq!(delegation.children.len(), 2);
        assert!(
            state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .is_empty()
        );
        let mut participants = BTreeSet::new();
        for (&child, &line) in &delegation.children {
            for &unit in state
                .front_line_order(line)
                .unwrap()
                .deployment()
                .unit_ids()
            {
                assert!(participants.insert(unit));
            }
            assert_eq!(
                state.validate_army_sources(FactionId::SideA, &[child]),
                Err(Rejection::OperationalConflict(child))
            );
        }
        assert_eq!(participants.len(), 34);
    }

    #[test]
    fn free_play_corps_first_retains_corps_hq_and_names_only_new_nodes() {
        let (mut state, country) = free_play();
        let corps = preview_and_commit(
            &mut state,
            country,
            GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: [112, 115].map(FormationId::new).to_vec(),
            },
        );
        assert_eq!(corps.retained_hqs.len(), 2);
        assert_eq!(state.independent_commands(country).len(), 4);
        // No tick or subsequent Form Army should be needed to publish the
        // new command's summary. Seven battalions and three HQs count once.
        assert_eq!(state.clock().elapsed(), SimTick::ZERO);
        assert_eq!(state.operational_summary(corps.root).unwrap().line_units, 7);
        let staff = state.formation_personnel_summary(corps.root).unwrap();
        assert_eq!(staff.containers, 10);
        assert_eq!(staff.actual.total(), 6_400);
        assert_eq!(staff.authorised.total(), 6_450);
        crate::FrozenSimulation::capture(&state).unwrap();
        let army = preview_and_commit(
            &mut state,
            country,
            GameCommand::FormArmy {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![corps.root, FormationId::new(140)],
            },
        );
        assert_eq!(army.retained_hqs.len(), 4);
        assert_eq!(army.required, Some(PersonnelCounts::new(80, 16, 4)));
        let names = army
            .nodes
            .iter()
            .map(|node| node.name.as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            names,
            BTreeSet::from(["A Army 1", "A Corps 1", "A Corps 2"])
        );
        let retained = army.nodes.iter().find(|node| !node.created).unwrap();
        assert_eq!(retained.id, corps.root);
        assert_eq!(retained.children, corps.nodes[0].children);
        assert_eq!(state.independent_commands(country).len(), 2);
    }

    #[test]
    fn free_play_creation_checks_country_and_revalidates_hq_capacity_on_commit() {
        let (mut state, country) = free_play();
        let other = state.unique_country_for_faction(FactionId::SideB).unwrap();
        let command = GameCommand::FormArmy {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(112)],
        };
        assert_eq!(
            state.validate_corps_sources(FactionId::SideA, &[FormationId::new(112)]),
            Err(CorpsCreationRejection::TooFewFormations {
                minimum: 2,
                actual: 1
            })
        );
        assert_eq!(
            state.preview_command_creation(Some(other), &command),
            Err(CommandCreationFailure::Unauthorized)
        );
        assert_eq!(
            state.preview_command_creation(None, &command),
            Err(CommandCreationFailure::Army(
                Rejection::CountryAuthorityRequired
            ))
        );
        assert!(
            state
                .preview_command_creation(Some(country), &command)
                .is_ok()
        );
        let cells = state.control().map(|(coord, _)| coord).collect::<Vec<_>>();
        for coord in cells {
            state
                .set_control(coord, TerritorialControl::Neutral)
                .unwrap();
        }
        let before = state.clone();
        assert_eq!(
            state.preview_command_creation(Some(country), &command),
            Err(CommandCreationFailure::Army(
                Rejection::NoHeadquartersPlacement
            ))
        );
        assert_eq!(
            state.apply_country_command(country, &command).unwrap(),
            CommandResult::ArmyFormation(ArmyFormationResult::Rejected(
                Rejection::NoHeadquartersPlacement
            ))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn future_assignment_blocks_single_candidate_and_both_creation_paths() {
        let (mut state, country) = free_play();
        let mut definition = state.oob().definition().clone();
        let reserved = FormationId::new(112);
        definition
            .operational_assignments
            .push(OperationalAssignment {
                assignment_id: 1,
                assignee: reserved,
                operational_parent: FormationId::new(110),
                effective_tick: SimTick::new(5),
                expiry_tick: None,
                sequence: 1,
            });
        state.install_order_of_battle(definition).unwrap();
        let faction = FactionId::SideA;
        let before = state.clone();
        let reason = CorpsCreationRejection::FutureOperationalAssignment(reserved);
        assert_eq!(
            state.validate_corps_sources(faction, &[reserved]),
            Err(reason)
        );
        assert_eq!(
            state.validate_army_sources(faction, &[reserved]),
            Err(Rejection::InvalidHierarchy)
        );
        let selected = vec![reserved, FormationId::new(130)];
        let corps = GameCommand::CreateCorps {
            issuing_faction: faction,
            subordinate_formations: selected.clone(),
        };
        let army = GameCommand::FormArmy {
            issuing_faction: faction,
            subordinate_formations: selected,
        };
        assert_eq!(
            state.preview_command_creation(Some(country), &corps),
            Err(CommandCreationFailure::Corps(reason))
        );
        assert_eq!(
            state.preview_command_creation(Some(country), &army),
            Err(CommandCreationFailure::Army(Rejection::InvalidHierarchy))
        );
        assert_eq!(state, before);
    }
}
