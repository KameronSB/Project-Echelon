//! Lower formation point orders reuse the admitted offensive roster, fixed
//! lanes, local planner, safety assignments and reserve lifecycle.
use super::*;
use crate::{OffensiveParticipant, OffensivePlan};

/// Future staff inputs, expressed as signed adjustments to the neutral
/// command. V1 grants no extra information, actions, power or movement.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TacticalCapability {
    pub commander_experience: i16,
    pub staff_quality: i16,
    pub initiative: i16,
    pub caution: i16,
    pub communications: i16,
}

impl GameState {
    /// Eligibility alone grants no authority. Only reviewed order admission
    /// installs the groupings below. No commander progression is simulated.
    pub fn tactical_capability(&self, id: FormationId) -> Option<TacticalCapability> {
        let command = self.oob.formation(id)?;
        (command.is_active()
            && command.capabilities().is_independently_commandable()
            && command.capabilities().can_execute_operations()
            && matches!(
                command.kind(),
                FormationKind::Regiment | FormationKind::Brigade | FormationKind::Division
            ))
        .then(TacticalCapability::default)
    }

    /// Read the retained admission policy, including after loading a save.
    pub fn is_tactical_point(&self, id: crate::OffensivePlanId) -> bool {
        self.offensive_plan(id).is_some_and(|plan| {
            self.objective_for_source(plan.source).is_some_and(|o| {
                matches!(
                    o.policy_version,
                    crate::FrontLineObjectiveRules::TACTICAL_VERSION
                        | crate::FrontLineObjectiveRules::TACTICAL_REVIEW_VERSION
                ) && o.offensive_plan == Some(id)
                    && o.execution_owner == plan.owner
                    && o.phase != crate::FrontLineObjectivePhase::Cleared
            })
        })
    }

    pub(super) fn tactical_admission(&self, plan: &OffensivePlan) -> bool {
        plan.objective_cells.len() == 1 && plan.participant_scope.is_none()
            && self.tactical_capability(plan.owner).is_some()
            // Never replace explicit subordinate sectors with inferred groups.
            && self.front_line_order(plan.source).is_some_and(|line| line.participating_formations().is_empty())
            && self.committed_frontage_topology(plan.source).is_some_and(|t| t.sectors.is_empty())
    }

    /// Freeze the current operational chain, including the host of each loan.
    /// Going via the effective parent of each admitted leaf avoids resurveying
    /// all descendants for every Battalion. Direct loans work with their host.
    fn tactical_branch(&self, owner: FormationId, unit: UnitId) -> FormationId {
        self.oob
            .battalion_formation_for_unit(unit)
            .and_then(|leaf| self.oob.effective_parent(leaf.id(), self.clock.elapsed()))
            .filter(|parent| {
                matches!(
                    parent.kind(),
                    FormationKind::Regiment | FormationKind::Brigade | FormationKind::AdHocGroup
                )
            })
            .map_or(owner, FormationRecord::id)
    }

    /// Run once on the unpublished command candidate, before the first tick.
    /// The source anchor and target remain immutable. Save the shared local
    /// shoulder in the existing lane so normal dirty notifications, input
    /// equality, secondary exclusions and save/replay all see the same cells.
    pub(super) fn stage_tactical_point(
        &self,
        plan: &OffensivePlan,
        participants: &mut [OffensiveParticipant],
    ) {
        if !self.tactical_admission(plan) {
            return;
        }
        let Some(target) = plan.objective_cells.first().copied() else {
            return;
        };
        let excluded = self.secondary_frontage_contact_cells(plan.source);
        let mut shoulders = BTreeMap::<MicroHexCoord, Vec<MicroHexCoord>>::new();
        for p in participants {
            p.responsibility = self.tactical_branch(plan.owner, p.unit_id);
            let anchor = p.source_anchor;
            // At most six additional approach cells at the primary. Never
            // project a second hostile axis into an unrelated contact.
            let shoulder = shoulders.entry(anchor).or_insert_with(|| {
                anchor
                    .checked_neighbours()
                    .into_iter()
                    .flatten()
                    .filter(|&c| {
                        !excluded.contains(&c)
                            && c.distance_to(target) <= crate::FrontLineObjectiveRules::LOCAL_RADIUS
                            && self.coverage_friendly_cell(plan.faction, c)
                            && self.map.get(c).is_some_and(|tile| tile.is_traversable())
                    })
                    .collect()
            });
            p.lane.extend(shoulder.iter().copied());
        }
    }
}
