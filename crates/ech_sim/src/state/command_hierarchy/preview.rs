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
    ArmyGroup(Rejection),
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
            GameCommand::CreateCorps { .. }
                | GameCommand::FormArmy { .. }
                | GameCommand::FormArmyGroup { .. }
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
            CommandResult::ArmyGroupFormation(crate::ArmyGroupFormationResult::Created {
                army_group,
                armies,
            }) => (army_group, armies),
            CommandResult::ArmyGroupFormation(crate::ArmyGroupFormationResult::Rejected(
                reason,
            )) => {
                return Err(Failure::ArmyGroup(reason));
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

    include!("preview/live_v11_tests.rs");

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
            CommandResult::ArmyGroupFormation(crate::ArmyGroupFormationResult::Created {
                army_group,
                ..
            }) => {
                assert_eq!(army_group, plan.root)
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
                Err(Rejection::RequiresReviewedHandoff(child))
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
    fn army_preserves_active_independent_corps() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        verify_active_corps(&map, &rivers);
    }

    #[test]
    #[ignore = "requires the Northern Italy V3 package"]
    fn free_play_v3_army_preserves_active_independent_corps() {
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
        verify_active_corps(&data.map, &rivers);
    }

    fn verify_active_corps(map: &MicroHexMap, rivers: &RiverCrossings) {
        for side in [FactionId::SideA, FactionId::SideB] {
            let mut state = build_northern_italy_free_play(map.clone(), rivers.clone()).unwrap();
            let actor = state.unique_country_for_faction(side).unwrap();
            let roots = state
                .independent_commands(actor)
                .iter()
                .map(|row| row.formation)
                .collect::<Vec<_>>();
            assert_eq!(roots.len(), 5);
            let mut corps = Vec::new();
            for members in [&roots[..2], &roots[2..]] {
                let result = state
                    .apply_country_command(
                        actor,
                        &GameCommand::CreateCorps {
                            issuing_faction: side,
                            subordinate_formations: members.to_vec(),
                        },
                    )
                    .unwrap();
                let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
                    result
                else {
                    panic!("{side:?}: {result:?}");
                };
                corps.push(corps_id);
            }
            assert_eq!(state.independent_commands(actor).len(), 2);
            assert_eq!(
                corps
                    .iter()
                    .map(|&id| state
                        .effective_operational_manoeuvre_battalion_ids(id)
                        .len())
                    .sum::<usize>(),
                34
            );
            let edges = (-3..=0)
                .flat_map(|r| {
                    if side == FactionId::SideA {
                        let cell = MicroHexCoord::new(0, r);
                        [
                            FrontLineEdge::new(
                                cell,
                                MicroHexCoord::new(1, r - 1),
                                HexDirection::NorthEast,
                            ),
                            FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
                        ]
                    } else {
                        let cell = MicroHexCoord::new(1, r);
                        [
                            FrontLineEdge::new(cell, MicroHexCoord::new(0, r), HexDirection::West),
                            FrontLineEdge::new(
                                cell,
                                MicroHexCoord::new(0, r + 1),
                                HexDirection::SouthWest,
                            ),
                        ]
                    }
                })
                .collect();
            let result = state
                .apply_country_command(
                    actor,
                    &GameCommand::CreateDefensiveFrontLineOrder {
                        issuing_faction: side,
                        commanding_formation: corps[0],
                        edges,
                    },
                )
                .unwrap();
            let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
                result
            else {
                panic!("{side:?}: {result:?}");
            };
            assert!(state.defensive_operation(order_id).is_some());
            let mut marching = state.clone();
            let reserve = roots[2];
            let result = state
                .apply_country_command(
                    actor,
                    &GameCommand::SetReserveFormation {
                        issuing_faction: side,
                        owner: corps[1],
                        formation: reserve,
                        designated: true,
                    },
                )
                .unwrap();
            assert!(
                matches!(
                    result,
                    CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(_))
                ),
                "{side:?}: {result:?}"
            );
            let before = state.clone();
            let command = GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: corps.clone(),
            };
            println!(
                "{side:?}: two independent Corps, 34 Battalions, retained defence and reserve; admission {:?}",
                state.validate_army_sources(side, &corps)
            );
            let preview = state
                .preview_command_creation(Some(actor), &command)
                .unwrap();
            assert_eq!(state, before);
            assert_eq!(preview.nodes.len(), 3);
            assert_eq!(preview.nodes.iter().filter(|node| node.created).count(), 1);
            let result = state.apply_country_command(actor, &command).unwrap();
            let CommandResult::ArmyFormation(ArmyFormationResult::Created {
                army,
                corps: retained,
                created_corps,
            }) = result
            else {
                panic!("{side:?}: {result:?}");
            };
            assert_eq!(retained, corps);
            assert!(created_corps.is_empty());
            assert_eq!(
                state
                    .effective_operational_manoeuvre_battalion_ids(army)
                    .len(),
                34
            );
            assert_eq!(state.units().len(), before.units().len() + 1);
            assert!(state.front_line_orders().eq(before.front_line_orders()));
            assert_eq!(state.defensive.records, before.defensive.records);
            assert_eq!(state.command.reserves, before.command.reserves);
            assert!(state.orders().eq(before.orders()));
            assert!(state.combats().eq(before.combats()));
            for unit in before.units() {
                assert_eq!(state.unit(unit.id()), Some(unit));
                assert_eq!(
                    state.relocation_owner(unit.id()),
                    before.relocation_owner(unit.id())
                );
            }
            for &id in &corps {
                assert_eq!(state.oob.formation(id), before.oob.formation(id));
                assert_eq!(
                    state
                        .oob
                        .effective_parent(id, state.clock.elapsed())
                        .map(FormationRecord::id),
                    Some(army)
                );
                assert_eq!(
                    state.oob.effective_children(id, state.clock.elapsed()),
                    before.oob.effective_children(id, before.clock.elapsed())
                );
            }
            state.validate_movement_order_index().unwrap();
            state.validate_combat_indexes().unwrap();
            let restored = crate::FrozenSimulation::capture(&state)
                .unwrap()
                .restore_with_supply_environment(
                    map.clone(),
                    rivers.clone(),
                    crate::free_play_supply_config(),
                )
                .unwrap();
            assert_eq!(state, restored);
            // Existing reporting responsibilities require a separate reviewed handoff.
            let before = state.clone();
            assert!(
                state
                    .apply_country_command(actor, &command)
                    .is_ok_and(|result| matches!(
                        result,
                        CommandResult::ArmyFormation(ArmyFormationResult::Rejected(_))
                    ))
            );
            assert_eq!(state, before);

            // A routine march belongs to its Corps, even after adding the Army.
            let commander = marching.oob.formation(corps[1]).unwrap();
            let anchor = marching
                .unit(commander.hq_unit().unwrap())
                .unwrap()
                .position();
            let request = crate::RelocationRequest {
                issuing_faction: side,
                formation: corps[1],
                hq_destination: anchor,
                facing: marching
                    .automatic_march_facing(corps[1], side, anchor, false)
                    .unwrap(),
            };
            let review = marching.preview_player_march(request, false).unwrap();
            let result = marching
                .apply_country_command(actor, &review.command())
                .unwrap();
            let CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted {
                plan_id,
            }) = result
            else {
                panic!("{side:?}: {result:?}");
            };
            let before = marching.clone();
            let result = marching.apply_country_command(actor, &command).unwrap();
            assert!(
                matches!(
                    result,
                    CommandResult::ArmyFormation(ArmyFormationResult::Created { .. })
                ),
                "{side:?}: {result:?}"
            );
            assert_eq!(
                marching.relocation_plan(plan_id),
                before.relocation_plan(plan_id)
            );
            assert!(marching.orders().eq(before.orders()));
            for participant in &review.march.preview.participants {
                assert_eq!(
                    marching.relocation_owner(participant.unit_id),
                    Some(plan_id)
                );
                assert_eq!(
                    marching.unit(participant.unit_id),
                    before.unit(participant.unit_id)
                );
            }
            marching.advance_ticks(4);
            for participant in &review.march.preview.participants {
                assert_eq!(
                    marching.relocation_owner(participant.unit_id),
                    Some(plan_id)
                );
            }
            marching.validate_movement_order_index().unwrap();
        }
    }

    fn detached_organic_division() -> (GameState, CountryId, FormationId, FormationId) {
        let (mut state, actor) = free_play();
        let side = FactionId::SideA;
        let division = FormationId::new(110);
        let corps = preview_and_commit(
            &mut state,
            actor,
            GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: vec![division, FormationId::new(130)],
            },
        )
        .root;
        // An organic Division is supported in scenario OOBs. Use the existing
        // physical records and put this Division's administrative parent in the
        // scenario hierarchy, then exercise the real detach and creation paths.
        let mut definition = state.oob.definition().clone();
        let record = definition
            .formations
            .iter_mut()
            .find(|record| record.id() == division)
            .unwrap();
        *record = FormationRecord::new(
            record.id(),
            record.kind(),
            record.faction(),
            record.technical_label(),
            Some(corps),
            record.display_slot(),
            record.unit(),
            record.hq_unit(),
            record.is_active(),
        )
        .with_capabilities(record.capabilities())
        .with_provenance(record.provenance());
        definition
            .operational_assignments
            .retain(|assignment| assignment.assignee != division);
        state.install_order_of_battle(definition).unwrap();
        assert_eq!(
            state.validate_army_sources(side, &[division, corps, division]),
            Ok(vec![corps])
        );
        let review = state
            .preview_handoff(actor, &[division], crate::HandoffAction::Independent)
            .unwrap();
        assert!(matches!(
            state
                .apply_country_command(actor, &review.command())
                .unwrap(),
            CommandResult::Handoff(crate::HandoffResult::Completed(_))
        ));
        assert!(state.oob.is_administrative_ancestor_of(corps, division));
        assert!(
            state
                .oob
                .effective_parent(division, state.clock.elapsed())
                .is_none()
        );
        assert_eq!(state.validate_army_sources(side, &[corps]), Ok(vec![corps]));
        assert_eq!(
            state.validate_army_sources(side, &[division]),
            Ok(vec![division])
        );
        (state, actor, corps, division)
    }

    #[test]
    fn army_creation_rejects_administratively_nested_but_operationally_detached_selection() {
        let (mut state, actor, corps, division) = detached_organic_division();
        let side = FactionId::SideA;
        let before = state.clone();
        for selection in [vec![corps, division], vec![division, corps, division]] {
            let command = GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: selection.clone(),
            };
            assert_eq!(
                state.validate_army_sources(side, &selection),
                Err(Rejection::InvalidHierarchy)
            );
            assert_eq!(
                state.preview_command_creation(Some(actor), &command),
                Err(CommandCreationFailure::Army(Rejection::InvalidHierarchy))
            );
            assert_eq!(
                state.apply_country_command(actor, &command).unwrap(),
                CommandResult::ArmyFormation(ArmyFormationResult::Rejected(
                    Rejection::InvalidHierarchy
                ))
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn forming_army_protects_the_pending_organic_receiver() {
        let (mut state, actor, corps, division) = detached_organic_division();
        let side = FactionId::SideA;
        let attacker = UnitId::new(1001);
        let defender = UnitId::new(2001);
        let target = MicroHexCoord::new(1, 0);
        for (id, cell) in [(attacker, MicroHexCoord::new(0, 0)), (defender, target)] {
            for next in state.unit(id).unwrap().position().line_to(cell).skip(1) {
                state
                    .enter_unit_coordinate(
                        id,
                        state.unit(id).unwrap().position(),
                        next,
                        UnitEntryCause::FrontlineDeployment,
                    )
                    .unwrap();
            }
        }
        let attack = state
            .apply_country_command(
                actor,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![attacker],
                    target,
                },
            )
            .unwrap();
        let combat = state
            .engagement_for_unit(attacker)
            .unwrap_or_else(|| panic!("{attack:?}"));
        assert_eq!(state.engagement_for_unit(defender), Some(combat));
        let review = state
            .preview_handoff(actor, &[division], crate::HandoffAction::Organic)
            .unwrap();
        assert_eq!(review.waiting, Some(crate::HandoffWait::Combat));
        assert_eq!(review.destination_for(division), None);
        let result = state
            .apply_country_command(actor, &review.command())
            .unwrap();
        let CommandResult::Handoff(crate::HandoffResult::Pending(
            ticket,
            crate::HandoffWait::Combat,
        )) = result
        else {
            panic!("{result:?}");
        };

        // The detached branch is neither the selected Corps nor an effective
        // descendant. Its reviewed organic destination still needs protection.
        assert!(
            !state
                .oob
                .is_effective_ancestor_of(corps, division, state.clock.elapsed())
        );
        let command = GameCommand::FormArmy {
            issuing_faction: side,
            subordinate_formations: vec![corps],
        };
        let before = state.clone();
        assert_eq!(
            state.validate_army_sources(side, &[corps]),
            Err(Rejection::PendingHandoff(corps))
        );
        assert_eq!(
            state.preview_handoff(actor, &[corps], crate::HandoffAction::Independent),
            Err(crate::HandoffRejection::Pending)
        );
        // The pending Organic Return has no explicit destination in the
        // command, but its administrative receiver is protected on arrival too.
        assert_eq!(
            state.preview_handoff(
                actor,
                &[FormationId::new(140)],
                crate::HandoffAction::ReportTo(corps),
            ),
            Err(crate::HandoffRejection::Pending)
        );
        assert_eq!(
            state.preview_command_creation(Some(actor), &command),
            Err(CommandCreationFailure::Army(Rejection::PendingHandoff(
                corps
            )))
        );
        assert_eq!(
            state.apply_country_command(actor, &command).unwrap(),
            CommandResult::ArmyFormation(ArmyFormationResult::Rejected(Rejection::PendingHandoff(
                corps
            )))
        );
        assert_eq!(state, before);

        let result = state
            .apply_country_command(
                actor,
                &GameCommand::CancelHandoff {
                    issuing_faction: side,
                    id: ticket,
                },
            )
            .unwrap();
        assert_eq!(
            result,
            CommandResult::Handoff(crate::HandoffResult::Cancelled(ticket))
        );
        assert_eq!(state.validate_army_sources(side, &[corps]), Ok(vec![corps]));
        assert_eq!(state.engagement_for_unit(attacker), Some(combat));
    }

    #[test]
    fn existing_army_reporting_requires_review_before_new_army_creation() {
        let (mut state, actor) = free_play();
        let side = FactionId::SideA;
        let corps = preview_and_commit(
            &mut state,
            actor,
            GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: [110, 130].map(FormationId::new).to_vec(),
            },
        )
        .root;
        let administration = state.oob.formation(corps).unwrap().clone();
        let command = GameCommand::FormArmy {
            issuing_faction: side,
            subordinate_formations: vec![corps],
        };
        preview_and_commit(&mut state, actor, command.clone());
        let before = state.clone();
        let next_id = state.next_operational_assignment_id;
        let next_sequence = state.next_operational_assignment_sequence;
        assert_eq!(
            state.validate_army_sources(side, &[corps]),
            Err(Rejection::RequiresReviewedHandoff(corps))
        );
        assert_eq!(
            state.apply_country_command(actor, &command).unwrap(),
            CommandResult::ArmyFormation(ArmyFormationResult::Rejected(
                Rejection::RequiresReviewedHandoff(corps)
            ))
        );
        assert_eq!(state, before);
        let review = state
            .preview_handoff(actor, &[corps], crate::HandoffAction::Independent)
            .unwrap();
        assert!(matches!(
            state
                .apply_country_command(actor, &review.command())
                .unwrap(),
            CommandResult::Handoff(crate::HandoffResult::Completed(_))
        ));
        assert!(
            state
                .oob
                .effective_parent(corps, state.clock.elapsed())
                .is_none()
        );
        let replacement = preview_and_commit(&mut state, actor, command);
        assert_eq!(replacement.nodes[1].id, corps);
        assert_eq!(state.oob.formation(corps), Some(&administration));
        let assignment = state
            .oob
            .active_operational_assignment(corps, state.clock.elapsed())
            .unwrap();
        assert_eq!(Some(assignment.assignment_id), next_id);
        assert_eq!(Some(assignment.sequence), next_sequence);
    }

    #[test]
    #[ignore = "requires the Northern Italy V3 package"]
    fn free_play_v3_army_creation_requires_release_of_independent_containment_mission() {
        use crate::{FrontageMissionKind, FrontageMissionRequest, FrontageMissionResult};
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
        let mut state = build_northern_italy_free_play(data.map, rivers).unwrap();
        let faction = FactionId::SideA;
        let actor = state.unique_country_for_faction(faction).unwrap();
        // Form a real Corps over the spare Division via the existing single-root
        // Army command and reviewed independence. It has its own physical HQ.
        let initial = preview_and_commit(
            &mut state,
            actor,
            GameCommand::FormArmy {
                issuing_faction: faction,
                subordinate_formations: vec![FormationId::new(140)],
            },
        );
        let corps = initial.nodes[1].id;
        let review = state
            .preview_handoff(actor, &[corps], crate::HandoffAction::Independent)
            .unwrap();
        assert!(matches!(
            state
                .apply_country_command(actor, &review.command())
                .unwrap(),
            CommandResult::Handoff(crate::HandoffResult::Completed(_))
        ));
        crate::prepare_frontage_demo(&mut state, crate::FrontageDemo::Milan).unwrap();
        let source = FrontLineOrderId::new(1);
        state.advance_ticks(98);
        let mut mission = None;
        for _ in 0..64 {
            if let Some(topology) = state.committed_frontage_topology(source)
                && let Some(pocket) = topology
                    .components
                    .iter()
                    .find(|c| c.kind == crate::FrontComponentKind::Closed)
                && let Ok(preview) = state.preview_frontage_mission(FrontageMissionRequest {
                    source,
                    component: pocket.id,
                    generation: topology.generation,
                    owner: corps,
                    kind: FrontageMissionKind::Contain,
                })
            {
                mission = Some(preview);
                break;
            }
            state.advance_one_tick();
        }
        let mission = mission.expect("current Milan pocket and available independent Corps");
        let result = state
            .apply_country_command(
                actor,
                &GameCommand::AssignFrontageMission {
                    issuing_faction: faction,
                    preview: Box::new(mission),
                },
            )
            .unwrap();
        let CommandResult::FrontageMission(FrontageMissionResult::Assigned(id)) = result else {
            panic!("{result:?}");
        };
        let command = GameCommand::FormArmy {
            issuing_faction: faction,
            subordinate_formations: vec![corps],
        };
        let before = state.clone();
        assert_eq!(
            state.validate_army_sources(faction, &[corps]),
            Err(Rejection::IndependentMission(corps))
        );
        assert_eq!(
            state.preview_command_creation(Some(actor), &command),
            Err(CommandCreationFailure::Army(Rejection::IndependentMission(
                corps
            )))
        );
        assert_eq!(
            state.apply_country_command(actor, &command).unwrap(),
            CommandResult::ArmyFormation(ArmyFormationResult::Rejected(
                Rejection::IndependentMission(corps)
            ))
        );
        assert_eq!(state, before);
        let expected_revision = state.frontage_mission(id).unwrap().revision;
        assert_eq!(
            state
                .apply_country_command(
                    actor,
                    &GameCommand::ReleaseFrontageMission {
                        issuing_faction: faction,
                        mission: id,
                        expected_revision,
                    }
                )
                .unwrap(),
            CommandResult::FrontageMission(FrontageMissionResult::Released(id))
        );
        assert_eq!(
            state.validate_army_sources(faction, &[corps]),
            Ok(vec![corps])
        );
        assert!(matches!(
            state.apply_country_command(actor, &command).unwrap(),
            CommandResult::ArmyFormation(ArmyFormationResult::Created { .. })
        ));
    }

    #[test]
    fn forming_army_preserves_active_combat_and_pending_handoff_protects_both_branches() {
        let (mut state, actor) = free_play();
        let faction = FactionId::SideA;
        let opponent = state.unique_country_for_faction(FactionId::SideB).unwrap();
        let mut selected = Vec::new();
        for (country, side, groups) in [
            (actor, faction, [[110, 130], [112, 115]]),
            (opponent, faction.opposite(), [[210, 230], [212, 215]]),
        ] {
            let mut corps = Vec::new();
            for members in groups {
                let result = state
                    .apply_country_command(
                        country,
                        &GameCommand::CreateCorps {
                            issuing_faction: side,
                            subordinate_formations: members.map(FormationId::new).to_vec(),
                        },
                    )
                    .unwrap();
                let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) =
                    result
                else {
                    panic!("{side:?}: {result:?}");
                };
                corps.push(corps_id);
            }
            selected.push(corps);
        }
        // Known adjacent combat fixture. Use ordinary entry validation and the
        // real attack command, then exercise both committed battle participants.
        let attacker = UnitId::new(1001);
        let defender = UnitId::new(2001);
        let target = MicroHexCoord::new(1, 0);
        for (id, cell) in [(attacker, MicroHexCoord::new(0, 0)), (defender, target)] {
            let from = state.unit(id).unwrap().position();
            for next in from.line_to(cell).skip(1) {
                state
                    .enter_unit_coordinate(
                        id,
                        state.unit(id).unwrap().position(),
                        next,
                        UnitEntryCause::FrontlineDeployment,
                    )
                    .unwrap();
            }
        }
        let attack = state
            .apply_country_command(
                actor,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![attacker],
                    target,
                },
            )
            .unwrap();
        let combat = state
            .engagement_for_unit(attacker)
            .unwrap_or_else(|| panic!("{attack:?}"));
        let original = state.combat(combat).unwrap().clone();
        assert_eq!(state.engagement_for_unit(defender), Some(combat));
        let leaf = state
            .oob
            .battalion_formation_for_unit(attacker)
            .unwrap()
            .id();
        let receiver = selected[0][1];
        let handoff = state
            .preview_handoff(actor, &[leaf], crate::HandoffAction::ReportTo(receiver))
            .unwrap();
        assert_eq!(handoff.waiting, Some(crate::HandoffWait::Combat));
        let result = state
            .apply_country_command(actor, &handoff.command())
            .unwrap();
        let CommandResult::Handoff(crate::HandoffResult::Pending(
            ticket,
            crate::HandoffWait::Combat,
        )) = result
        else {
            panic!("{result:?}");
        };
        let waiting = state.clone();
        for &id in &selected[0] {
            let command = GameCommand::FormArmy {
                issuing_faction: faction,
                subordinate_formations: vec![id],
            };
            assert_eq!(
                state.validate_army_sources(faction, &[id]),
                Err(Rejection::PendingHandoff(id))
            );
            assert_eq!(
                state.apply_country_command(actor, &command).unwrap(),
                CommandResult::ArmyFormation(ArmyFormationResult::Rejected(
                    Rejection::PendingHandoff(id)
                ))
            );
            assert_eq!(state, waiting);
        }
        let cancelled = state
            .apply_country_command(
                actor,
                &GameCommand::CancelHandoff {
                    issuing_faction: faction,
                    id: ticket,
                },
            )
            .unwrap();
        assert!(
            matches!(cancelled, CommandResult::Handoff(crate::HandoffResult::Cancelled(id)) if id == ticket)
        );
        assert_eq!(state.combat(combat), Some(&original));
        for (country, side, ids) in [
            (actor, faction, &selected[0]),
            (opponent, faction.opposite(), &selected[1]),
        ] {
            let command = GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: ids.clone(),
            };
            let before = state.clone();
            let result = state.apply_country_command(country, &command).unwrap();
            let CommandResult::ArmyFormation(ArmyFormationResult::Created { army, .. }) = result
            else {
                panic!("{side:?}: {result:?}");
            };
            assert!(
                state
                    .effective_operational_manoeuvre_battalion_ids(army)
                    .contains(&if side == faction { attacker } else { defender })
            );
            assert_eq!(state.combat(combat), Some(&original));
            assert_eq!(state.engagement_for_unit(attacker), Some(combat));
            assert_eq!(state.engagement_for_unit(defender), Some(combat));
            assert!(state.orders().eq(before.orders()));
            for unit in before.units() {
                assert_eq!(state.unit(unit.id()), Some(unit));
            }
            state.validate_combat_indexes().unwrap();
            state.validate_movement_order_index().unwrap();
        }
    }

    #[test]
    fn legacy_faction_army_preserves_corps_defence() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let mut state = crate::build_provisional_scenario(map).unwrap();
        let side = FactionId::SideA;
        let result = state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: side,
            subordinate_formations: [110, 130].map(FormationId::new).to_vec(),
        });
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("{result:?}");
        };
        let edges = (-3..=0)
            .flat_map(|r| {
                let cell = MicroHexCoord::new(0, r);
                [
                    FrontLineEdge::new(cell, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                    FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
                ]
            })
            .collect();
        let result = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: side,
            commanding_formation: corps_id,
            edges,
        });
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("{result:?}");
        };
        let before = state.clone();
        let result = state.apply_command(&GameCommand::FormArmy {
            issuing_faction: side,
            subordinate_formations: vec![corps_id],
        });
        assert!(
            matches!(
                result,
                CommandResult::ArmyFormation(ArmyFormationResult::Created { .. })
            ),
            "{result:?}"
        );
        assert_eq!(
            state.defensive_operation(order_id),
            before.defensive_operation(order_id)
        );
        assert_eq!(
            state.front_line_order(order_id),
            before.front_line_order(order_id)
        );
        assert!(state.orders().eq(before.orders()));
        for unit in before.units() {
            assert_eq!(state.unit(unit.id()), Some(unit));
        }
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

    #[test]
    fn live_creation_keeps_lower_marches_and_reports_armies_through_real_group() {
        use crate::{
            ArmyGroupFormationResult, HandoffAction, HandoffResult, RelocationCommandResult,
        };
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        let mut state = build_northern_italy_free_play(map.clone(), rivers.clone()).unwrap();
        for (side, ids) in [
            (FactionId::SideA, [110, 130, 140]),
            (FactionId::SideB, [210, 230, 240]),
        ] {
            let country = state.unique_country_for_faction(side).unwrap();
            let roots = ids.map(FormationId::new);
            for id in [roots[0], roots[2]] {
                let headquarters = state.oob().formation(id).unwrap().hq_unit().unwrap();
                let anchor = state.unit(headquarters).unwrap().position();
                let review = state
                    .preview_player_march(
                        crate::RelocationRequest {
                            issuing_faction: side,
                            formation: id,
                            hq_destination: anchor,
                            facing: state
                                .automatic_march_facing(id, side, anchor, false)
                                .unwrap(),
                        },
                        false,
                    )
                    .unwrap();
                assert!(matches!(
                    state
                        .apply_country_command(country, &review.command())
                        .unwrap(),
                    CommandResult::FormationRelocation(RelocationCommandResult::Accepted { .. })
                ));
            }
            let before = state.clone();
            let corps = preview_and_commit(
                &mut state,
                country,
                GameCommand::CreateCorps {
                    issuing_faction: side,
                    subordinate_formations: roots[..2].to_vec(),
                },
            )
            .root;
            assert!(state.orders().eq(before.orders()));
            assert_eq!(state.relocations, before.relocations);

            let army = preview_and_commit(
                &mut state,
                country,
                GameCommand::FormArmy {
                    issuing_faction: side,
                    subordinate_formations: vec![corps, roots[2]],
                },
            )
            .root;
            assert!(state.orders().eq(before.orders()));
            assert_eq!(state.relocations, before.relocations);
            let command = GameCommand::FormArmyGroup {
                issuing_faction: side,
                subordinate_formations: vec![army],
            };
            let opponent = state.unique_country_for_faction(side.opposite()).unwrap();
            assert_eq!(
                state.preview_command_creation(Some(opponent), &command),
                Err(CommandCreationFailure::Unauthorized)
            );
            let group = preview_and_commit(&mut state, country, command.clone()).root;
            let record = state.oob().formation(group).unwrap();
            assert_eq!(record.kind(), FormationKind::ArmyGroup);
            assert_eq!(
                record.capabilities(),
                FormationCapabilities::COMMAND_CONTAINER
            );
            assert_eq!(
                state
                    .oob()
                    .effective_parent(army, state.clock.elapsed())
                    .unwrap()
                    .id(),
                group
            );
            assert!(state.orders().eq(before.orders()));
            assert_eq!(state.relocations, before.relocations);
            let after = state.clone();
            assert_eq!(
                state.apply_country_command(country, &command).unwrap(),
                CommandResult::ArmyGroupFormation(ArmyGroupFormationResult::Rejected(
                    Rejection::RequiresReviewedHandoff(army)
                ))
            );
            assert_eq!(state, after);

            for (action, parent) in [
                (HandoffAction::Independent, None),
                (HandoffAction::ReportTo(group), Some(group)),
            ] {
                let review = state.preview_handoff(country, &[army], action).unwrap();
                assert_eq!(review.waiting, None);
                assert!(matches!(
                    state
                        .apply_country_command(country, &review.command())
                        .unwrap(),
                    CommandResult::Handoff(HandoffResult::Completed(_))
                ));
                assert_eq!(
                    state
                        .oob()
                        .effective_parent(army, state.clock.elapsed())
                        .map(FormationRecord::id),
                    parent
                );
                assert!(state.orders().eq(before.orders()));
                assert_eq!(state.relocations, before.relocations);
            }
            state.validate_movement_order_index().unwrap();
            state.validate_combat_indexes().unwrap();
            let restored = crate::FrozenSimulation::capture(&state)
                .unwrap()
                .restore_with_supply_environment(
                    map.clone(),
                    rivers.clone(),
                    crate::free_play_supply_config(),
                )
                .unwrap();
            assert_eq!(restored, state);
        }
    }

    #[test]
    fn live_creation_retains_own_defence_and_combat_through_every_reporting_level() {
        let (mut state, actor) = free_play();
        let side = FactionId::SideA;
        let division = FormationId::new(110);
        let edges = (-3..=0)
            .flat_map(|r| {
                let cell = MicroHexCoord::new(0, r);
                [
                    FrontLineEdge::new(cell, MicroHexCoord::new(1, r - 1), HexDirection::NorthEast),
                    FrontLineEdge::new(cell, MicroHexCoord::new(1, r), HexDirection::East),
                ]
            })
            .collect();
        let result = state
            .apply_country_command(
                actor,
                &GameCommand::CreateDefensiveFrontLineOrder {
                    issuing_faction: side,
                    commanding_formation: division,
                    edges,
                },
            )
            .unwrap();
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("{result:?}");
        };
        let attacker = UnitId::new(1001);
        let defender = UnitId::new(2001);
        let target = MicroHexCoord::new(1, 0);
        for (id, cell) in [(attacker, MicroHexCoord::new(0, 0)), (defender, target)] {
            let from = state.unit(id).unwrap().position();
            for next in from.line_to(cell).skip(1) {
                state
                    .enter_unit_coordinate(
                        id,
                        state.unit(id).unwrap().position(),
                        next,
                        UnitEntryCause::FrontlineDeployment,
                    )
                    .unwrap();
            }
        }
        let attack = state
            .apply_country_command(
                actor,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![attacker],
                    target,
                },
            )
            .unwrap();
        let combat = state
            .engagement_for_unit(attacker)
            .unwrap_or_else(|| panic!("{attack:?}"));
        let before = state.clone();
        let corps = preview_and_commit(
            &mut state,
            actor,
            GameCommand::CreateCorps {
                issuing_faction: side,
                subordinate_formations: vec![division, FormationId::new(130)],
            },
        )
        .root;
        let army = preview_and_commit(
            &mut state,
            actor,
            GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: vec![corps],
            },
        )
        .root;
        let group = preview_and_commit(
            &mut state,
            actor,
            GameCommand::FormArmyGroup {
                issuing_faction: side,
                subordinate_formations: vec![army],
            },
        )
        .root;
        assert_eq!(
            state.front_line_order(order_id),
            before.front_line_order(order_id)
        );
        assert_eq!(
            state.defensive_operation(order_id),
            before.defensive_operation(order_id)
        );
        assert!(state.orders().eq(before.orders()));
        assert_eq!(state.combat(combat), before.combat(combat));
        assert_eq!(state.engagement_for_unit(defender), Some(combat));
        assert_eq!(state.engagement_for_unit(attacker), Some(combat));
        assert!(
            state
                .oob()
                .is_effective_ancestor_of(group, division, state.clock.elapsed())
        );
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
    }
}
