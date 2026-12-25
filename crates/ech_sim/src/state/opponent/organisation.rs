use super::*;
use crate::{ArmyFormationResult, CommandAssignmentResult};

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
                            && !game.artillery_regiment(r.formation)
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
                    && let Some(command) = self.artillery_assignment(game, &edges)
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
    fn artillery_assignment(
        &self,
        game: &GameState,
        edges: &[FrontLineEdge],
    ) -> Option<GameCommand> {
        const ROOT_LIMIT: usize = 16;
        const FRONT_LIMIT: usize = 10;
        let now = game.clock.elapsed();
        // One independent Regiment at most per opening. Derive this from
        // current command authority rather than diagnostic decision history.
        for &corps in self.corps.iter().take(MAX_ROOTS) {
            if game
                .oob
                .current_children(corps, now)
                .enumerate()
                .any(|(n, f)| n >= ROOT_LIMIT || game.artillery_regiment(f.id()))
            {
                return None;
            }
        }
        let mut reserves = Vec::new();
        for row in game
            .independent_commands(self.country)
            .iter()
            .take(ROOT_LIMIT)
        {
            let id = row.formation;
            if !game.artillery_regiment(id)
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
                    .take(FRONT_LIMIT)
                    .any(|edge| game.artillery_covers(unit, edge.opposing()))
                {
                    power += u64::from(game.available_artillery_power(unit));
                }
                true
            });
            if usable && power > 0 {
                reserves.push((Reverse(power), id));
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
