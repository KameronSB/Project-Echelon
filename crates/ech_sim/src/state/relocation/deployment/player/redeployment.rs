//! Share the march layout and directed microhex fields without creating a march
//! owner. A box selection can span commands or omit their physical HQs.
use super::*;
use GroupUnitFailureReason as Failure;

type Routes = BTreeMap<UnitId, Result<PlannedRoute, Failure>>;

impl GameState {
    /// Plan only the admitted cohort, including queued origins. The caller
    /// owns eligibility, order replacement, strategic timing and execution.
    pub(in crate::state) fn redeployment_routes(
        &self,
        origins: &BTreeMap<UnitId, MicroHexCoord>,
        target: MicroHexCoord,
        faction: FactionId,
    ) -> Routes {
        let reject = |failure| origins.keys().map(|&id| (id, Err(failure))).collect();
        if origins.len() > RELOCATION_MAX_PARTICIPANTS {
            return reject(Failure::GroupSizeLimitExceeded);
        }
        let friendly = |cell| {
            self.control_at(cell) == Some(TerritorialControl::Controlled(faction))
                && self
                    .map()
                    .get(cell)
                    .is_some_and(|tile| tile.is_traversable())
                && self.remaining_capacity(cell, faction).is_some()
        };
        if !friendly(target) {
            return reject(Failure::InvalidTarget);
        }

        let mut routes = Routes::new();
        let mut units = BTreeMap::new();
        let mut tree = DeploymentBranch::default();
        let mut append = false;
        for (&id, &origin) in origins {
            let Some(mut unit) = self.unit(id).cloned() else {
                routes.insert(id, Err(Failure::UnknownUnit));
                continue;
            };
            if unit.faction() != faction {
                routes.insert(id, Err(Failure::WrongFaction));
                continue;
            }
            if !friendly(origin) {
                routes.insert(id, Err(Failure::NoRoute));
                continue;
            }
            if origin == target && origins.len() == 1 {
                return reject(Failure::CannotMove);
            }
            append |= origin != unit.position();
            unit.set_position(origin);
            let mut path = Vec::new();
            let mut cursor = assembly_group(self, &unit);
            while let Some(formation) = cursor {
                path.push(formation);
                cursor = self
                    .oob
                    .effective_parent(formation, self.clock.elapsed())
                    .map(FormationRecord::id);
            }
            path.reverse();
            tree.insert(&path, id, origin);
            units.insert(id, unit);
        }
        if units.is_empty() {
            return routes;
        }

        // Collapse common ancestry only above the addressed branch. Independent
        // roots remain siblings, and lone physical units need no OOB at all.
        let mut root = None;
        let mut branch = &tree;
        while branch.local.is_empty() && branch.children.len() == 1 {
            let Some((&parent, child)) = branch.children.first_key_value() else {
                break;
            };
            root = Some(parent);
            branch = child;
        }
        let headquarters = root
            .and_then(|formation| self.oob.formation(formation))
            .and_then(FormationRecord::hq_unit)
            .filter(|id| units.contains_key(id));
        // Unrelated roots need a private slot key for the parent footprint.
        // It cannot alias a real command and never leaves the temporary layout.
        let Some(formation) = root.or_else(|| {
            (0..=u32::MAX)
                .map(FormationId::new)
                .find(|&id| self.oob.formation(id).is_none())
        }) else {
            return reject(Failure::GroupSizeLimitExceeded);
        };
        let request = RelocationRequest {
            issuing_faction: faction,
            formation,
            hq_destination: target,
            facing: direction_towards(branch.positions.centre().unwrap_or(target), target, None),
        };
        let deployment = PlayerLayout::from_tree(self, request, branch, true).and_then(|layout| {
            self.allocate_player_layout(request, headquarters, &units, layout, append)
        });
        let Ok(deployment) = deployment else {
            return reject(Failure::InvalidTarget);
        };
        for participant in deployment.participants {
            routes.insert(participant.unit_id, Ok(participant.route));
        }
        for excluded in deployment.excluded {
            let reason = match excluded.reason {
                RelocationExclusionReason::SearchBudgetExhausted => Failure::OutsidePlanningHorizon,
                _ if origins.get(&excluded.unit_id) == Some(&target) => Failure::CannotMove,
                _ if origins.len() == 1 && !self.can_enter(excluded.unit_id, target) => {
                    Failure::NoAvailableStackSlot
                }
                _ => Failure::NoRoute,
            };
            routes.insert(excluded.unit_id, Err(reason));
        }
        routes
    }
}
