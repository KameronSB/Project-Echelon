use super::*;
use crate::{ArmyFormationResult, CommandAssignmentResult};

/// Keep the V1 artillery allocation and give ground support its own slot.
/// A mixed Regiment occupies both slots with one transfer.
#[derive(Default)]
struct SupportSlots {
    artillery: bool,
    specialist: bool,
}

impl SupportSlots {
    fn include(&mut self, game: &GameState, regiment: FormationId) {
        for kind in game
            .oob
            .current_children(regiment, game.clock.elapsed())
            .filter_map(|leaf| game.unit(leaf.unit()?)?.battalion_type())
        {
            self.artillery |= kind.artillery().is_some();
            self.specialist |= kind.support().is_some();
        }
    }
}

impl Opponent {
    pub(super) fn organise(&mut self, game: &mut GameState, now: u64) -> Option<OpponentAction> {
        use OpponentAction as A;
        use OpponentPhase as P;
        let issuing_faction = self.faction;
        match self.phase {
            P::Organise => {
                let mut rows = game
                    .independent_commands(self.country)
                    .iter()
                    .take(16)
                    .filter(|r| {
                        // A root without a current legal superior can still
                        // participate in creating a new command.
                        r.battalions > 0
                            && !game.support_regiment(r.formation)
                            && game
                                .validate_army_sources(issuing_faction, &[r.formation])
                                .is_ok()
                    })
                    .map(|r| (r.battalions, r.formation))
                    .take(MAX_ROOTS)
                    .collect::<Vec<_>>();
                // Reserve a small command for explicit transfer. A Corps is
                // preserved as a Corps and cannot be attached to its peer.
                rows.sort_unstable();
                if rows.len() == MAX_ROOTS
                    && let Some(i) = rows.iter().position(|&(_, id)| {
                        game.oob()
                            .formation(id)
                            .is_some_and(|f| f.kind() != FormationKind::ArmyCorps)
                    })
                {
                    self.reserve = Some(rows.remove(i).1);
                }
                // Keep a Division independent of the Army's roster and its
                // formation reserve. Mission admission chooses the actual owner.
                if self.version >= ADAPTIVE_VERSION
                    && rows.len() >= 4
                    && let Some(i) = rows.iter().rposition(|&(_, id)| {
                        game.oob()
                            .formation(id)
                            .is_some_and(|f| f.kind() == FormationKind::Division)
                    })
                {
                    rows.remove(i);
                }
                let subordinate_formations = rows.into_iter().map(|(_, id)| id).collect::<Vec<_>>();
                if subordinate_formations.is_empty() {
                    self.assessment = Some(Reason::NoParticipants);
                    return None;
                }
                let CommandResult::ArmyFormation(ArmyFormationResult::Created {
                    army, corps, ..
                }) = self.submit(
                    game,
                    A::Organise,
                    GameCommand::FormArmy {
                        issuing_faction,
                        subordinate_formations,
                    },
                )?
                else {
                    return None;
                };
                self.army = Some(army);
                self.corps = corps;
                self.phase = if self.reserve.is_some() {
                    P::Assign
                } else {
                    P::Defend
                };
                Some(A::Organise)
            }
            P::Assign => {
                let formation = self.reserve?;
                let command = self
                    .corps
                    .iter()
                    .copied()
                    .filter_map(|parent| {
                        let command = game
                            .preview_command_transfer(self.country, &[formation], Some(parent))
                            .ok()?;
                        Some((game.operational_summary(parent)?.power, parent, command))
                    })
                    .min_by_key(|(power, parent, _)| (*power, *parent))?
                    .2;
                let CommandResult::CommandAssignment(CommandAssignmentResult::Transferred {
                    ..
                }) = self.submit(game, A::Assign, command)?
                else {
                    return None;
                };
                self.phase = P::Reserve;
                Some(A::Assign)
            }
            P::Reserve => {
                let formation = self.reserve?;
                let owner = game
                    .oob()
                    .effective_parent(formation, game.clock.elapsed())?
                    .id();
                if !self.corps.contains(&owner)
                    || game
                        .check_reserve_designation(issuing_faction, owner, formation, true)
                        .is_err()
                {
                    self.assessment = Some(Reason::Protected);
                    return None;
                }
                let CommandResult::ReserveFormation(ReserveFormationResult::Updated(_)) = self
                    .submit(
                        game,
                        A::Reserve,
                        GameCommand::SetReserveFormation {
                            issuing_faction,
                            owner,
                            formation,
                            designated: true,
                        },
                    )?
                else {
                    return None;
                };
                self.phase = P::Defend;
                Some(A::Reserve)
            }
            P::Defend => {
                let edges = observation::front(
                    game,
                    issuing_faction,
                    (self.version >= VERSION).then_some(self.army?),
                );
                if edges.is_empty() {
                    self.assessment = Some(Reason::Topology);
                    return None;
                }
                // The optional transfer consumes this review's single
                // submission. Re-observe the front on the next due tick.
                if self.version == DOCTRINE_VERSION
                    && let Some(command) = self.support_assignment(game, &edges)
                {
                    let CommandResult::CommandAssignment(CommandAssignmentResult::Transferred {
                        ..
                    }) = self.submit(game, A::Assign, command)?
                    else {
                        return None;
                    };
                    return Some(A::Assign);
                }
                let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
                    order_id, ..
                }) = self.submit(
                    game,
                    A::Defend,
                    GameCommand::CreateDefensiveFrontLineOrder {
                        issuing_faction,
                        commanding_formation: self.army?,
                        edges,
                    },
                )?
                else {
                    return None;
                };
                self.source = Some(order_id);
                self.phase = P::Select;
                // Give the defensive coordinator time to stage the line.
                self.next_review = now + 16;
                Some(A::Defend)
            }
            _ => None,
        }
    }

    /// Use a finite, unattached Regiment before opening the Army's delegated
    /// front. Do not draw from another operation or reparent an existing loan.
    fn support_assignment(&self, game: &GameState, edges: &[FrontLineEdge]) -> Option<GameCommand> {
        const ROOT_LIMIT: usize = 16;
        const FRONT_LIMIT: usize = 10;
        let now = game.clock.elapsed();
        // Use live command authority. No retained display history decides
        // whether the next review can make another assignment.
        let mut taken = SupportSlots::default();
        for &corps in self.corps.iter().take(MAX_ROOTS) {
            for (n, child) in game.oob.current_children(corps, now).enumerate() {
                if n >= ROOT_LIMIT {
                    return None;
                }
                if game.support_regiment(child.id()) {
                    taken.include(game, child.id());
                    if taken.artillery && (taken.specialist || !game.has_specialists()) {
                        return None;
                    }
                }
            }
        }
        let edges = &edges[..edges.len().min(FRONT_LIMIT)];
        // A front edge can be close to many sources. Sample its opponent
        // at most once for the entire review.
        let mut armour = [None; FRONT_LIMIT];
        let mut reserves = Vec::new();
        for row in game
            .independent_commands(self.country)
            .iter()
            .take(ROOT_LIMIT)
        {
            let id = row.formation;
            if !game.support_regiment(id)
                || game.battle_group_for_host(id).is_some()
                || game.oob.effective_parent(id, now).is_some()
                || game
                    .oob
                    .formation(id)?
                    .hq_unit()
                    .is_none_or(|hq| game.defensive_manual(hq))
            {
                continue;
            }
            let mut power = 0_u64;
            let mut ground = 0_u64;
            let mut armour_contact = false;
            let usable = game.oob.current_children(id, now).all(|leaf| {
                let Some(unit) = leaf.unit() else {
                    return false;
                };
                if game.unit_country(unit) != Some(self.country)
                    || game.defensive_manual(unit)
                    || game
                        .oob
                        .active_operational_assignment(leaf.id(), now)
                        .is_some()
                {
                    return false;
                }
                if let Some(status) = game.support_status(unit) {
                    if taken.specialist
                        || status.assignment.is_some()
                        || status.phase != crate::ArtilleryPhase::Ready
                        || game.engagement_for_unit(unit).is_some()
                        || game.coherent_reserve_holds(unit)
                        || game.mission_owns_unit(unit)
                    {
                        return false;
                    }
                    let Some(source) = game.unit(unit) else {
                        return false;
                    };
                    let Some(def) = source
                        .battalion_type()
                        .and_then(crate::BattalionType::support)
                    else {
                        return false;
                    };
                    // AA travels with the Regiment but has no ground support
                    // mission. A reserve transfer by itself moves no units.
                    if status.capacity > 0 && (def.anti_tank > 0 || def.engineering > 0) {
                        let mut near = false;
                        for (edge, observation) in edges.iter().zip(&mut armour) {
                            if source.position().distance_to(edge.friendly()) <= 1 {
                                near = true;
                                if def.anti_tank > 0
                                    && *observation.get_or_insert_with(|| {
                                        game.observes_local_armour(self.faction, edge.opposing())
                                    })
                                {
                                    armour_contact = true;
                                    break;
                                }
                            }
                        }
                        if near {
                            ground += 1;
                        }
                    }
                    return true;
                }
                if taken.artillery
                    || game.artillery_status(unit).is_none_or(|status| {
                        status.policy != crate::FireSupportPolicy::Automatic
                            || status.combat.is_some()
                            || status.assignment.is_some()
                    })
                {
                    return false;
                }
                // Count a gun at most once across overlapping target disks.
                if edges
                    .iter()
                    .any(|edge| game.artillery_covers(unit, edge.opposing()))
                {
                    power += u64::from(game.available_artillery_power(unit));
                }
                true
            });
            if usable && (power > 0 || ground > 0) {
                reserves.push((Reverse((armour_contact, power, ground)), id));
            }
        }
        let (_, regiment) = reserves.into_iter().min()?;
        self.corps
            .iter()
            .take(MAX_ROOTS)
            .filter_map(|&parent| {
                let summary = game.operational_summary(parent)?;
                if summary.ready_power <= summary.reserve_power
                    || game
                        .oob
                        .effective_parent(parent, now)
                        .map(FormationRecord::id)
                        != self.army
                {
                    return None;
                }
                let command = game
                    .preview_command_transfer(self.country, &[regiment], Some(parent))
                    .ok()?;
                Some((summary.ready_power - summary.reserve_power, parent, command))
            })
            .min_by_key(|(power, parent, _)| (*power, *parent))
            .map(|(_, _, command)| command)
    }

    /// The same observed eligibility check used for local commander proposals.
    /// Commitment remains scoped to this formation's own direct superior.
    pub(super) fn support(&mut self, game: &mut GameState) -> Option<OpponentAction> {
        let formation = self.reserve?;
        let owner = game.reserve_formation(formation)?.owner;
        if self.reinforced
            || !self.corps.contains(&owner)
            || !game
                .observe_owned_reserve(self.faction, owner, formation)?
                .eligible
        {
            return None;
        }
        self.reinforced = true;
        let action = OpponentAction::Reinforce;
        match self.submit(
            game,
            action,
            GameCommand::CommitReserveFormation {
                issuing_faction: self.faction,
                owner,
                formation,
            },
        )? {
            CommandResult::ReserveFormation(ReserveFormationResult::Updated(_)) => Some(action),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires installed Northern Italy V3 terrain"]
    fn combat_support_opponent_allocates_once_per_role_and_protects_manual_orders() {
        let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
        let rivers = crate::RiverCrossings::from_imported(
            &data.rivers,
            &data.map,
            crate::RiverCrossingRules::v1(),
        )
        .unwrap();
        let initial = crate::build_support_northern_italy_free_play(data.map, rivers).unwrap();
        for (side, base) in [(FactionId::SideA, 1), (FactionId::SideB, 2)] {
            let mut game = initial.clone();
            let human = game.unique_country_for_faction(side.opposite()).unwrap();
            let reserve = FormationId::new(base * 100 + 86);
            let at = UnitId::new(base * 1000 + 85);
            let aa = UnitId::new(base * 1000 + 86);
            let artillery = UnitId::new(base * 1000 + 71);
            assert_eq!(game.support_command(at), None);
            game.enable_free_play_opponent_v31(side.opposite(), ForcePosture::Balanced)
                .unwrap();
            for _ in 0..12 {
                let before = game.opponent().unwrap().submissions;
                let previous = game.clone();
                game.advance_one_tick();
                let ai = game.opponent().unwrap();
                assert!(ai.submissions <= before + 1);
                assert_eq!(ai.rejections, 0);
                assert_ne!(ai.reserve, Some(reserve));
                if previous.support_command(at).is_none() && game.support_command(at).is_some() {
                    // A real player order on just the AA member protects the
                    // entire Regiment. Re-evaluate the same proposal read-only.
                    let mut manual = previous;
                    let proposal = manual.opponent().unwrap().clone();
                    let edges = observation::front(&manual, side, proposal.army);
                    let requested = proposal.support_assignment(&manual, &edges).unwrap();
                    manual.take_over_opponent(human, side).unwrap();
                    let order = GameCommand::PlayerOrder {
                        unit_ids: vec![aa],
                        target: manual.unit(artillery).unwrap().position(),
                        append: false,
                    };
                    manual
                        .apply_country_command(proposal.country, &order)
                        .unwrap();
                    assert!(manual.has_player_order(aa));
                    assert_ne!(
                        proposal.support_assignment(&manual, &edges),
                        Some(requested)
                    );
                    assert_eq!(manual.support_command(at), None);
                }
                if ai.source.is_some() {
                    break;
                }
            }
            game.validate_opponent().unwrap();
            let ai = game.opponent().unwrap();
            assert!(ai.source.is_some());
            for id in [at, aa, artillery] {
                let recipient = game.support_command(id).expect("assigned reserve");
                assert!(ai.corps.contains(&recipient));
                assert!(
                    !game
                        .effective_operational_manoeuvre_battalion_ids(recipient)
                        .contains(&id)
                );
            }
            // The V3.1 opening keeps one Division independent. Organic
            // support must follow that choice, never the national total.
            let army = ai.army.unwrap();
            let report = game.assess_strength(army).unwrap();
            let members = game
                .oob
                .effective_descendant_unit_ids(army, game.clock.elapsed());
            let engineer = UnitId::new(base * 1000 + 83);
            let organic = u16::from(members.contains(&engineer));
            assert_eq!(report.friendly.ready_anti_tank, 1 + organic);
            assert_eq!(report.friendly.ready_anti_air, 1 + organic);
            assert_eq!(report.friendly.ready_engineers, organic);
            println!(
                "{side:?} Army {army} · organic support {organic}, independent reserve {reserve} assigned"
            );
            let mut restored = crate::persistence::FrozenSimulation::capture(&game)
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
                    restored.advance_one_tick_detailed()
                );
            }
            assert!(game == restored);
        }
    }
}
