//! Combat support follows the current command graph. A support relationship
//! grants neither movement authority nor membership in an operational plan.
use super::*;
use crate::{ArtilleryPhase, FireSupportPolicy};

impl GameState {
    /// Query an already identified friendly gun without enumerating any
    /// opposing units in the target's reach index.
    pub(super) fn artillery_covers(&self, id: UnitId, target: MicroHexCoord) -> bool {
        self.artillery_index
            .by_cell
            .get(&target)
            .is_some_and(|ids| ids.contains(&id))
    }

    /// The indirect-fire interface never accepts a direct support weapon.
    #[must_use]
    pub fn artillery_support_command(&self, id: UnitId) -> Option<FormationId> {
        self.unit(id)?.battalion_type()?.artillery()?;
        self.support_command(id)
    }

    /// Resolve effective support authority independently of physical readiness.
    /// A dedicated support Regiment passes through to its field command. Mixed
    /// executable commands and battle groups retain their own specialists.
    /// An unassigned reserve cannot claim the Army's other branches.
    #[must_use]
    pub fn support_command(&self, id: UnitId) -> Option<FormationId> {
        let source = self.unit(id).filter(|unit| unit.is_on_map())?;
        let kind = source.battalion_type()?;
        if kind.artillery().is_none() && kind.support().is_none() {
            return None;
        }
        let country = self.unit_country(id)?;
        let leaf = self.oob.battalion_formation_for_unit(id)?;
        let tick = self.clock.elapsed();
        if !leaf.is_active() || self.branch_handoff_pending(leaf.id()) {
            return None;
        }
        let mut current = self.oob.effective_parent(leaf.id(), tick)?;
        loop {
            let command = current.id();
            if !current.is_active() || current.faction() != source.faction() {
                return None;
            }
            if matches!(
                current.kind(),
                FormationKind::Army | FormationKind::ArmyGroup | FormationKind::Force
            ) {
                return None;
            }
            let group = self.battle_group_for_host(command);
            if group.is_some_and(|g| g.return_unresolved || g.expires_at.is_some_and(|t| t <= tick))
            {
                return None;
            }
            if current.capabilities().can_execute_operations()
                && (group.is_some() || !self.support_regiment(command))
            {
                return (self.command_formation_country(command) == Some(country)
                    && self.command_hq_live(command))
                .then_some(command);
            }
            current = self.oob.effective_parent(command, tick)?;
        }
    }

    /// Only direct Battalion children qualify. Use the live reverse OOB index
    /// so that a timed attachment takes effect even between summary refreshes.
    pub(super) fn support_regiment(&self, id: FormationId) -> bool {
        if self
            .oob
            .formation(id)
            .is_none_or(|f| f.kind() != FormationKind::Regiment)
        {
            return false;
        }
        let mut children = self
            .oob
            .current_children(id, self.clock.elapsed())
            .peekable();
        children.peek().is_some()
            && children.enumerate().all(|(index, child)| {
                index < crate::MAX_BATTLE_GROUP_ROSTER
                    && child
                        .unit()
                        .and_then(|unit| self.unit(unit))
                        .and_then(Unit::battalion_type)
                        .is_some_and(|kind| kind.artillery().is_some() || kind.support().is_some())
            })
    }

    pub(super) fn artillery_supports(&self, id: UnitId, participants: &[UnitId]) -> bool {
        self.unit(id)
            .and_then(Unit::battalion_type)
            .and_then(crate::BattalionType::artillery)
            .is_some()
            && self.supports_participants(id, participants)
    }

    /// At least one real participant on this side must still report to the
    /// recipient. Never infer a match from proximity or an organic ancestor.
    pub(super) fn supports_participants(&self, id: UnitId, participants: &[UnitId]) -> bool {
        let Some(command) = self.support_command(id) else {
            return false;
        };
        let country = self.unit_country(id);
        let tick = self.clock.elapsed();
        participants.iter().any(|&other| {
            other != id
                && self.unit_country(other) == country
                && self
                    .unit(other)
                    .is_some_and(unit_represents_manoeuvre_strength)
                && self
                    .oob
                    .battalion_formation_for_unit(other)
                    .is_some_and(|leaf| {
                        leaf.is_active()
                            && self.oob.is_effective_ancestor_of(command, leaf.id(), tick)
                    })
        })
    }

    /// A planning observation never commits or resupplies a gun. The same
    /// physical gate and pulse value are used by combat. A held unit is not
    /// available for an autonomous order, even after its last march finishes.
    pub(super) fn available_artillery_power(&self, id: UnitId) -> u32 {
        let Some(status) = self.artillery_status(id) else {
            return 0;
        };
        if status.phase != ArtilleryPhase::Ready
            || status.combat.is_some()
            || status.unavailable.is_some()
            || matches!(
                status.policy,
                FireSupportPolicy::HoldFire | FireSupportPolicy::Defensive
            )
            || self.defensive_manual(id)
            || self.coherent_reserve_holds(id)
            || self.mission_owns_unit(id)
        {
            return 0;
        }
        self.artillery_attack_value(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BattalionType, BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest,
        RiverCrossings, build_northern_italy_free_play,
    };
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};

    #[test]
    fn combat_support_organic_review_counts_ready_specialists_outside_attack_totals() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        let initial = crate::build_support_northern_italy_free_play(map, rivers).unwrap();
        for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
            let mut game = initial.clone();
            let owner = game.unique_country_for_faction(side).unwrap();
            let command = GameCommand::FormArmy {
                issuing_faction: side,
                subordinate_formations: vec![
                    FormationId::new(base * 100 + 10),
                    FormationId::new(base * 100 + 30),
                ],
            };
            let result = game.apply_country_command(owner, &command).unwrap();
            let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) =
                result
            else {
                panic!("{result:?}")
            };
            let ready = game.assess_strength(army).unwrap().friendly;
            assert_eq!(ready.ready_anti_tank, 1);
            assert_eq!(ready.ready_anti_air, 1);
            assert_eq!(ready.ready_engineers, 1);
            let engineer = UnitId::new(base * 1000 + 83);
            let march = GameCommand::PlayerOrder {
                unit_ids: vec![engineer],
                target: game.unit(UnitId::new(base * 1000 + 1)).unwrap().position(),
                append: false,
            };
            game.apply_country_command(owner, &march).unwrap();
            assert!(game.has_player_order(engineer));
            let held = game.assess_strength(army).unwrap().friendly;
            assert_eq!(held.ready_engineers, 0);
            assert_eq!(held.ready_anti_tank, 1);
            assert_eq!(held.ready_anti_air, 1);
            assert_eq!(held.effective.attack, ready.effective.attack);
        }
    }

    #[test]
    fn combat_support_timed_loans_move_one_physical_source_between_effective_commands() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        let initial = crate::build_support_northern_italy_free_play(map, rivers).unwrap();
        for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
            let owner = initial.unique_country_for_faction(side).unwrap();
            let rival = initial.unique_country_for_faction(side.opposite()).unwrap();
            let division = FormationId::new(base * 100 + 10);
            let host = FormationId::new(base * 100 + 30);
            let peer = UnitId::new(base * 1000 + 1);
            let recipient = UnitId::new(base * 1000 + 20);
            let enemy = UnitId::new((3 - base) * 1000 + 20);
            assert_eq!(initial.support_command(peer), None);
            for number in [81, 82, 83, 85, 86] {
                let mut game = initial.clone();
                let id = UnitId::new(base * 1000 + number);
                let original = (number < 85).then_some(division);
                let before = game.support_status(id).unwrap();
                assert_eq!(before.assignment, original);
                assert_eq!(game.artillery_support_command(id), None);
                assert_eq!(game.supports_participants(id, &[peer]), original.is_some());
                assert!(!game.supports_participants(id, &[id, recipient, enemy]));
                let preview = game
                    .preview_battle_group(&BattleGroupRequest {
                        issuing_faction: side,
                        action: BattleGroupAction::Create {
                            host,
                            name: "Temporary specialists".into(),
                            loan_units: vec![id],
                            duration_ticks: Some(2),
                        },
                    })
                    .unwrap();
                let request = GameCommand::ApplyBattleGroup {
                    approved_handoffs: preview.required_handoffs.clone(),
                    preview: Box::new(preview),
                };
                assert!(game.apply_country_command(rival, &request).is_err());
                assert_eq!(game.support_command(id), original);
                assert!(matches!(
                    game.apply_country_command(owner, &request),
                    Ok(CommandResult::BattleGroup(
                        BattleGroupCommandResult::Created { .. }
                    ))
                ));
                game.advance_one_tick();
                assert_eq!(game.support_command(id), Some(host));
                assert!(game.supports_participants(id, &[recipient]));
                assert!(!game.supports_participants(id, &[id, peer, enemy]));
                assert!(!game.artillery_supports(id, &[recipient]));
                assert!(
                    !game
                        .effective_operational_manoeuvre_battalion_ids(host)
                        .contains(&id)
                );
                assert!(game.player_order_units(host).contains(&id));
                game.advance_one_tick();
                assert_eq!(game.support_command(id), original);
                assert!(!game.supports_participants(id, &[recipient]));
                assert_eq!(
                    game.support_status(id).unwrap().operational_equipment,
                    before.operational_equipment
                );
                assert_eq!(
                    game.oob.definition().formations,
                    initial.oob.definition().formations
                );
            }
        }
    }

    #[test]
    fn artillery_assessment_requires_ready_supplied_uncommitted_owned_support() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = RiverCrossings::test_environment(&map, &[]);
        let game = crate::build_artillery_northern_italy_free_play(map, rivers).unwrap();
        let gun = UnitId::new(1061);
        let country = game.unique_country_for_faction(FactionId::SideA).unwrap();
        assert_eq!(
            game.artillery_support_command(gun),
            Some(FormationId::new(110))
        );
        assert!(game.artillery_supports(gun, &[UnitId::new(1001)]));
        assert!(!game.artillery_supports(gun, &[UnitId::new(1020), UnitId::new(2001)]));
        assert!(game.available_artillery_power(gun) > 0);
        assert_eq!(
            game.available_artillery_power(gun),
            game.artillery_attack_value(gun)
        );
        for policy in [FireSupportPolicy::Defensive, FireSupportPolicy::HoldFire] {
            let mut restricted = game.clone();
            restricted
                .apply_country_command(
                    country,
                    &GameCommand::SetFireSupportPolicy {
                        unit_id: gun,
                        policy,
                    },
                )
                .unwrap();
            assert_eq!(restricted.available_artillery_power(gun), 0);
        }
        for phase in [
            ArtilleryPhase::Moving,
            ArtilleryPhase::Deploying,
            ArtilleryPhase::Supporting,
            ArtilleryPhase::Recovering,
        ] {
            let mut busy = game.clone();
            busy.artillery.records.get_mut(&gun).unwrap().phase = phase;
            assert_eq!(busy.available_artillery_power(gun), 0);
        }
        let mut held = game.clone();
        held.player_orders.insert(gun);
        assert_eq!(held.available_artillery_power(gun), 0);
        let mut depleted = game.clone();
        depleted.artillery.records.get_mut(&gun).unwrap().ammunition = 0;
        assert_eq!(depleted.available_artillery_power(gun), 0);
        let mut unsupplied = game;
        unsupplied.supply.stocks.get_mut(&gun).unwrap().stock = 0;
        assert_eq!(unsupplied.available_artillery_power(gun), 0);
    }

    #[test]
    #[ignore = "requires Northern Italy V3 assets"]
    fn artillery_opponent_assigns_one_finite_reserve_and_respects_explicit_policy() {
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
        let initial = crate::build_artillery_northern_italy_free_play(data.map, rivers).unwrap();
        for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
            let reserve = FormationId::new(base * 100 + 80);
            let gun = UnitId::new(base * 1000 + 71);
            let owner = initial.unique_country_for_faction(side).unwrap();
            let mut game = initial.clone();
            let mut held = initial.clone();
            assert_eq!(game.artillery_support_command(gun), None);
            let hold = GameCommand::SetFireSupportPolicy {
                unit_id: gun,
                policy: FireSupportPolicy::HoldFire,
            };
            assert!(matches!(
                held.apply_country_command(owner, &hold),
                Ok(CommandResult::FireSupportPolicySet { .. })
            ));
            for state in [&mut game, &mut held] {
                state
                    .enable_free_play_opponent_v31(side.opposite(), crate::ForcePosture::Balanced)
                    .unwrap();
                assert!(state.apply_country_command(owner, &hold).is_err());
                for _ in 0..12 {
                    let before = state.opponent().unwrap().submissions;
                    state.advance_one_tick();
                    let ai = state.opponent().unwrap();
                    assert!(ai.submissions <= before + 1);
                    assert_ne!(ai.reserve, Some(reserve));
                    assert_eq!(ai.rejections, 0);
                    if ai.source.is_some() {
                        break;
                    }
                }
                assert!(state.opponent().unwrap().source.is_some());
                state.validate_opponent().unwrap();
            }
            assert_eq!(held.artillery_support_command(gun), None);
            assert_eq!(
                held.artillery_status(gun).unwrap().policy,
                FireSupportPolicy::HoldFire
            );
            let command = game
                .artillery_support_command(gun)
                .expect("reserve assigned to a Corps");
            let policy = game.opponent().unwrap();
            assert!(policy.corps.contains(&command));
            assert_eq!(policy.submissions, held.opponent().unwrap().submissions + 1);
            let roster = game
                .oob
                .effective_descendant_unit_ids(reserve, game.clock.elapsed());
            assert_eq!(roster.len(), 2);
            for unit in roster {
                assert_eq!(game.artillery_support_command(unit), Some(command));
                assert_eq!(
                    game.artillery.records[&unit],
                    initial.artillery.records[&unit]
                );
                assert!(
                    !game
                        .effective_operational_manoeuvre_battalion_ids(command)
                        .contains(&unit)
                );
            }
            let mut resumed = crate::persistence::FrozenSimulation::capture(&game)
                .unwrap()
                .restore_with_supply_environment(
                    game.map().clone(),
                    game.river_crossings().clone(),
                    game.supply_config().unwrap().clone(),
                )
                .unwrap();
            for _ in 0..24 {
                assert_eq!(
                    game.advance_one_tick_detailed(),
                    resumed.advance_one_tick_detailed()
                );
            }
            assert!(game == resumed);
            assert_eq!(game.artillery_support_command(gun), Some(command));
            game.validate_combat_indexes().unwrap();
            println!(
                "{side:?} assigned {reserve} to {command}, replayed to tick {}",
                game.clock.elapsed().value()
            );
        }
    }

    #[test]
    fn artillery_timed_loan_changes_only_effective_support_and_returns_to_current_parent() {
        for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
            let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
            let rivers = RiverCrossings::test_environment(&map, &[]);
            let mut game = build_northern_italy_free_play(map, rivers).unwrap();
            let owner = game.unique_country_for_faction(side).unwrap();
            let rival = game.unique_country_for_faction(side.opposite()).unwrap();
            let gun = UnitId::new(base * 1000 + 20);
            let organic_peer = UnitId::new(base * 1000 + 21);
            let host_peer = UnitId::new(base * 1000 + 1);
            let host = FormationId::new(base * 100 + 10);
            let original = FormationId::new(base * 100 + 30);
            let position = game.unit(gun).unwrap().position();
            game.units.insert(
                gun,
                Unit::new_battalion(
                    gun,
                    side,
                    "Support",
                    position,
                    BattalionType::LightArtillery,
                ),
            );
            game.initialise_artillery(gun);
            let guns = game.artillery.records[&gun];
            let structural = game.oob.definition().formations.clone();
            assert_eq!(game.artillery_support_command(gun), Some(original));
            assert!(game.artillery_supports(gun, &[organic_peer]));
            assert!(!game.artillery_supports(gun, &[host_peer]));
            let preview = game
                .preview_battle_group(&BattleGroupRequest {
                    issuing_faction: side,
                    action: BattleGroupAction::Create {
                        host,
                        name: "Temporary support".into(),
                        loan_units: vec![gun],
                        duration_ticks: Some(2),
                    },
                })
                .unwrap();
            let request = GameCommand::ApplyBattleGroup {
                approved_handoffs: preview.required_handoffs.clone(),
                preview: Box::new(preview),
            };
            assert!(game.apply_country_command(rival, &request).is_err());
            assert_eq!(game.artillery_support_command(gun), Some(original));
            assert!(matches!(
                game.apply_country_command(owner, &request),
                Ok(CommandResult::BattleGroup(
                    BattleGroupCommandResult::Created { .. }
                ))
            ));
            game.advance_one_tick();
            assert_eq!(game.artillery_support_command(gun), Some(host));
            assert!(game.artillery_supports(gun, &[host_peer]));
            assert!(!game.artillery_supports(gun, &[organic_peer]));
            assert!(game.player_order_units(host).contains(&gun));
            assert!(
                !game
                    .effective_operational_manoeuvre_battalion_ids(host)
                    .contains(&gun)
            );
            game.advance_one_tick();
            assert_eq!(game.artillery_support_command(gun), Some(original));
            assert!(!game.artillery_supports(gun, &[host_peer]));
            assert_eq!(game.oob.definition().formations, structural);
            assert_eq!(game.artillery.records[&gun], guns);
        }
    }
}
