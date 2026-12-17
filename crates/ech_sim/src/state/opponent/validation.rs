//! Validate retained national work without executing reviews or projecting fronts.
use super::*;
use OpponentPhase as Stage;

// V1 observes no more than eight rows for one objective.
const MAX_OBJECTIVE: usize = 8;

fn valid_stroke(cells: &[MicroHexCoord]) -> bool {
    cells.is_empty()
        || ((4..=MAX_OBJECTIVE).contains(&cells.len())
            && cells.windows(2).all(|w| w[0].distance_to(w[1]) == 1)
            && cells.iter().collect::<BTreeSet<_>>().len() == cells.len())
}

impl Opponent {
    /// Frozen data can prove sizes, time ordering and internal relationships
    /// before a runtime formation graph or any command indexes are available.
    pub(crate) fn validate_bounds(&self, tick: SimTick) -> Result<(), String> {
        let now = tick.value();
        if !matches!(
            self.version,
            1 | VERSION | ADAPTIVE_VERSION | DOCTRINE_VERSION
        ) || self.last_review > now
            || self.next_review <= now
            || self.next_review > self.last_review.saturating_add(96)
            || self.quiet_since > self.last_review
            || self.recover_until > self.last_review.saturating_add(48)
            || self.reviews > self.last_review
            || self.submissions > self.reviews
            || self.rejections > self.submissions
            || self.attempts > MAX_ATTEMPTS
            || (self.attempts == MAX_ATTEMPTS && self.phase != Stage::Hold)
            || (self.reviews == 0
                && (self.last_review != 0
                    || self.next_review != 1
                    || self.phase != Stage::Organise))
        {
            return Err("Invalid opponent version or review schedule".into());
        }
        if self.corps.len() > MAX_ROOTS
            || self.corps.windows(2).any(|w| w[0] >= w[1])
            || self.army.is_some() == self.corps.is_empty()
            || self.army.is_some_and(|id| self.corps.contains(&id))
            || self
                .reserve
                .is_some_and(|id| self.army == Some(id) || self.corps.contains(&id))
            || (self.reinforced && self.reserve.is_none())
            || (self.source.is_some() && self.army.is_none())
            || (self.plan.is_some() && self.source.is_none())
            || self.plan.is_some() == self.objective.is_empty()
            || !valid_stroke(&self.objective)
            || self
                .progress
                .is_some_and(|(held, _, _)| held > MAX_OBJECTIVE)
        {
            return Err("Invalid opponent command or objective bounds".into());
        }
        let valid_phase = match self.phase {
            Stage::Organise => self.army.is_none() && self.reserve.is_none(),
            Stage::Assign | Stage::Reserve => {
                self.army.is_some() && self.reserve.is_some() && self.source.is_none()
            }
            Stage::Defend => self.army.is_some() && self.source.is_none(),
            Stage::Select => self.source.is_some(),
            Stage::Hold => true,
            _ => self.plan.is_some(),
        };
        if !valid_phase {
            return Err("Opponent phase lacks the required command".into());
        }
        if let Some((_, children)) = &self.suspended
            && (!matches!(self.phase, Stage::Recover | Stage::Hold)
                || self.plan.is_none()
                || self.recover_until == 0
                || children.len() != self.corps.len()
                || children.iter().map(|c| c.0).ne(self.corps.iter().copied())
                || children.iter().map(|c| c.1).collect::<BTreeSet<_>>().len() != children.len())
        {
            return Err("Invalid opponent suspension stamp".into());
        }
        let valid_entry = |entry: &OpponentDecision| {
            use OpponentAction as A;
            entry.tick != 0
                && entry.tick <= self.last_review
                && valid_stroke(&entry.objective)
                && match entry.action {
                    A::LeadFirst | A::LeadSecond => {
                        self.version >= VERSION && self.corps.len() == 2
                    }
                    A::Secure => self.version >= VERSION,
                    A::AssignContainment | A::RecoverApproach => self.version >= ADAPTIVE_VERSION,
                    _ => true,
                }
                && (entry.admission == OpponentAdmission::Observed)
                    == matches!(entry.action, A::Assess | A::Rest | A::Contain | A::Secure)
        };
        if self.history.len() > TRACE_LIMIT
            || self.history.len() as u64 > self.reviews
            || self.history.is_empty() != (self.reviews == 0)
            || self.history.windows(2).any(|w| w[0].tick >= w[1].tick)
            || !self.history.iter().all(valid_entry)
            || self.last_command.is_none() != (self.submissions == 0)
            || self.last_command.as_ref().is_some_and(|entry| {
                !valid_entry(entry) || entry.admission == OpponentAdmission::Observed
            })
            || self
                .history
                .iter()
                .rev()
                .find(|entry| entry.admission != OpponentAdmission::Observed)
                .is_some_and(|entry| Some(entry) != self.last_command.as_ref())
        {
            return Err("Invalid opponent decision history".into());
        }
        Ok(())
    }
}

impl GameState {
    /// Validate only live identities as authority. Old observations may describe
    /// superseded objectives, and stale pause revisions remain stale on load.
    pub(crate) fn validate_opponent(&self) -> Result<(), String> {
        let Some(ai) = self.opponent() else {
            return if self.opponent_force_posture().is_some() {
                Err("National doctrine requires an active opponent grant".into())
            } else {
                Ok(())
            };
        };
        ai.validate_bounds(self.clock.elapsed())?;
        let human = self.unique_country_for_faction(ai.faction.opposite());
        if (ai.version == DOCTRINE_VERSION) != self.opponent_force_posture().is_some()
            || !self.uses_explicit_countries()
            || self.playable_encounter().is_some()
            || self.unique_country_for_faction(ai.faction) != Some(ai.country)
            || self.production.len() != 2
            || !self.production.contains_key(&ai.country)
            || human.is_none_or(|id| !self.production.contains_key(&id))
            || self.oob().formations().any(|f| {
                f.faction() == ai.faction
                    && self.commander_policy(f.id()).mode != crate::CommanderMode::Manual
            })
        {
            return Err("Invalid or overlapping opponent country authority".into());
        }
        let owns = |id| {
            self.command_formation_country(id) == Some(ai.country)
                && self
                    .oob()
                    .formation(id)
                    .is_some_and(|f| f.faction() == ai.faction)
        };
        let parent = |id| {
            self.oob()
                .effective_parent(id, self.clock.elapsed())
                .map(FormationRecord::id)
        };
        if ai.army.is_some_and(|id| !owns(id) || !self.is_army(id))
            || ai.corps.iter().any(|&id| {
                !owns(id)
                    || parent(id) != ai.army
                    || self
                        .oob()
                        .formation(id)
                        .is_none_or(|f| f.kind() != FormationKind::ArmyCorps)
            })
            || ai.reserve.is_some_and(|id| {
                !owns(id)
                    || (!matches!(ai.phase, Stage::Assign | Stage::Hold)
                        && parent(id).is_none_or(|p| !ai.corps.contains(&p)))
            })
        {
            return Err("Invalid opponent Army, Corps or reserve ownership".into());
        }
        if let Some(source) = ai.source {
            let delegation = self
                .army_delegation(source)
                .ok_or("Missing opponent Army delegation")?;
            if Some(delegation.army) != ai.army
                || delegation
                    .children
                    .keys()
                    .copied()
                    .ne(ai.corps.iter().copied())
                || delegation.offensive != ai.plan
                || self.front_line_order(source).is_none_or(|l| {
                    l.owning_faction() != ai.faction || Some(l.commanding_formation()) != ai.army
                })
            {
                return Err("Invalid opponent frontage ownership".into());
            }
            if let Some(id) = ai.plan {
                let plan = self
                    .offensive_plan(id)
                    .ok_or("Missing opponent operation")?;
                if plan.source != source
                    || Some(plan.owner) != ai.army
                    || plan.faction != ai.faction
                    || plan.objective_cells != ai.objective
                    || crate::validate_offensive_objective(self.map(), &ai.objective).is_err()
                {
                    return Err("Invalid opponent operation ownership".into());
                }
                if let Some((revision, children)) = &ai.suspended
                    && (plan.execution.phase != Phase::Paused
                        || *revision > plan.revision
                        || children.iter().any(|&(corps, child, stamp)| {
                            delegation.child_objectives.get(&corps) != Some(&child)
                                || self
                                    .offensive_plan(child)
                                    .is_none_or(|p| p.owner != corps || stamp > p.revision)
                        }))
                {
                    return Err("Invalid opponent suspension ownership".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};

    #[test]
    fn opponent_validation_rejects_invalid_grants_schedules_and_foreign_records() {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap();
        let rivers = crate::RiverCrossings::test_environment(&map, &[]);
        let mut game = crate::build_northern_italy_free_play(map, rivers).unwrap();
        game.enable_free_play_opponent(FactionId::SideA).unwrap();
        for _ in 0..28 {
            game.validate_opponent().unwrap();
            game.advance_one_tick();
        }
        game.validate_opponent().unwrap();
        let ai = game.opponent().unwrap();
        assert!(ai.plan.is_some());
        let tick = game.clock.elapsed();
        assert_eq!(ai.version, VERSION);
        let mut legacy = ai.clone();
        legacy.version = 1;
        legacy.validate_bounds(tick).unwrap();
        let mut unknown = ai.clone();
        unknown.version = DOCTRINE_VERSION + 1;
        assert!(unknown.validate_bounds(tick).is_err());
        let mut wrong = game.clone();
        wrong.opponent.as_mut().unwrap().version = DOCTRINE_VERSION;
        assert!(wrong.validate_opponent().is_err());
        wrong.opponent.as_mut().unwrap().version = VERSION;
        wrong.force_policy.national = Some(ForcePosture::Balanced);
        assert!(wrong.validate_opponent().is_err());
        let mut bad = ai.clone();
        bad.next_review = tick.value();
        assert!(bad.validate_bounds(tick).is_err());
        bad.next_review = bad.last_review + 97;
        assert!(bad.validate_bounds(tick).is_err());
        bad = ai.clone();
        bad.history.last_mut().unwrap().tick = tick.value() + 1;
        assert!(bad.validate_bounds(tick).is_err());
        let mut wrong = game.clone();
        wrong.opponent.as_mut().unwrap().country =
            game.unique_country_for_faction(FactionId::SideA).unwrap();
        assert!(wrong.validate_opponent().is_err());
        let mut wrong = game.clone();
        wrong.opponent.as_mut().unwrap().army = Some(FormationId::new(110));
        assert!(wrong.validate_opponent().is_err());
        let mut wrong = game.clone();
        wrong.opponent.as_mut().unwrap().source = Some(FrontLineOrderId::new(u64::MAX));
        assert!(wrong.validate_opponent().is_err());
        let command = GameCommand::SetCommanderPolicy {
            issuing_faction: ai.faction,
            formation: ai.army.unwrap(),
            policy: crate::CommanderPolicy::assisted(),
        };
        let saved = ai.clone();
        game.take_over_opponent(
            game.unique_country_for_faction(FactionId::SideA).unwrap(),
            FactionId::SideB,
        )
        .unwrap();
        game.apply_country_command(saved.country, &command).unwrap();
        game.opponent = Some(saved);
        assert!(game.validate_opponent().is_err());
    }
}
