//! A faction boundary for encounter players and scripted command producers.
//!
//! This checks the caller before ordinary command admission. It does not grant
//! movement, combat, formation, or operational authority on its own.
use crate::{CommandResult, CountryId, FactionId, GameCommand, GameState};
use serde::{Deserialize, Serialize};

/// The caller cannot act for the faction or units named by this command.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CommandAuthorityRejection {
    pub issuing_faction: FactionId,
}

/// A host-bound country actor does not own the named resource or side.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CountryCommandRejection {
    pub issuing_country: CountryId,
}

impl GameCommand {
    /// These commands can spend national reserves or create a future claim
    /// for a physical HQ's staffing or supply. Explicit country sessions bind a host actor.
    pub fn requires_country_authority(&self) -> bool {
        self.personnel_side().is_some()
            || matches!(
                self,
                Self::CreateCorps { .. }
                    | Self::FormArmy { .. }
                    | Self::AssignFormation { .. }
                    | Self::TransferFormations { .. }
                    | Self::Reorganise { .. }
                    | Self::CancelHandoff { .. }
                    | Self::SetCommanderPolicy { .. }
                    | Self::ReviewCommanderDecision { .. }
                    | Self::KeepFormationIndependent { .. }
            )
    }

    /// Tactical side asserted by a resource command, for routing and validation.
    fn personnel_side(&self) -> Option<FactionId> {
        match self {
            Self::SetSupplyFactories {
                issuing_faction, ..
            }
            | Self::ConvertPersonnel {
                issuing_faction, ..
            }
            | Self::SetAutomaticPersonnelConversion {
                issuing_faction, ..
            }
            | Self::SetUnitReplacementsEnabled {
                issuing_faction, ..
            } => Some(*issuing_faction),
            _ => None,
        }
    }
}

impl GameState {
    /// The host supplies the authenticated national actor separately from the command.
    pub fn apply_country_command(
        &mut self,
        actor: CountryId,
        command: &GameCommand,
    ) -> Result<CommandResult, CountryCommandRejection> {
        if !self.command_belongs_to_country(actor, command) {
            return Err(CountryCommandRejection {
                issuing_country: actor,
            });
        }
        Ok(self.apply_command_for_actor(Some(actor), command))
    }

    #[must_use]
    pub fn command_belongs_to_country(&self, actor: CountryId, command: &GameCommand) -> bool {
        let Some(country) = self.country(actor) else {
            return false;
        };
        if let Some(side) = command.personnel_side() {
            return side == country.faction
                && match command {
                    GameCommand::SetUnitReplacementsEnabled { unit_id, .. } => {
                        self.unit_country(*unit_id) == Some(actor)
                    }
                    _ => true,
                };
        }
        match command {
            GameCommand::Reorganise {
                issuing_faction,
                preview,
            } => {
                return country.faction == *issuing_faction
                    && preview.country == actor
                    && preview
                        .formations
                        .iter()
                        .all(|&id| self.command_formation_country(id) == Some(actor))
                    && match preview.action {
                        crate::HandoffAction::ReportTo(parent) => {
                            self.command_formation_country(parent) == Some(actor)
                        }
                        _ => true,
                    };
            }
            GameCommand::CancelHandoff {
                issuing_faction,
                id,
            } => {
                return country.faction == *issuing_faction
                    && self
                        .handoffs
                        .records
                        .get(id)
                        .is_some_and(|r| r.preview.country == actor);
            }
            GameCommand::TransferFormations {
                issuing_faction,
                formations,
                parent,
                ..
            } => {
                return country.faction == *issuing_faction
                    && formations
                        .iter()
                        .chain(parent)
                        .all(|id| self.command_formation_country(*id) == Some(actor));
            }
            GameCommand::AssignFormation {
                issuing_faction,
                formation,
                parent,
                ..
            } => {
                return country.faction == *issuing_faction
                    && self.command_formation_country(*formation) == Some(actor)
                    && self.command_formation_country(*parent) == Some(actor);
            }
            GameCommand::SetCommanderPolicy {
                issuing_faction,
                formation,
                ..
            }
            | GameCommand::ReviewCommanderDecision {
                issuing_faction,
                formation,
                ..
            }
            | GameCommand::KeepFormationIndependent {
                issuing_faction,
                formation,
                ..
            } => {
                return country.faction == *issuing_faction
                    && self.command_formation_country(*formation) == Some(actor);
            }
            _ => {}
        }
        if let GameCommand::CreateCorps {
            issuing_faction,
            subordinate_formations,
        }
        | GameCommand::FormArmy {
            issuing_faction,
            subordinate_formations,
        } = command
        {
            return country.faction == *issuing_faction
                && self.command_headquarters_owner(*issuing_faction, subordinate_formations)
                    == Some(actor);
        }
        self.command_belongs_to_faction(country.faction, command)
    }

    /// Applies a command from a known faction, then uses the normal admission
    /// path. Unowned or mixed-faction batches fail without replacing any orders.
    pub fn apply_faction_command(
        &mut self,
        faction: FactionId,
        command: &GameCommand,
    ) -> Result<CommandResult, CommandAuthorityRejection> {
        if !self.command_belongs_to_faction(faction, command) {
            return Err(CommandAuthorityRejection {
                issuing_faction: faction,
            });
        }
        Ok(self.apply_command(command))
    }

    /// Read-only actor check. Detailed target validation remains in admission.
    #[must_use]
    pub fn command_belongs_to_faction(&self, faction: FactionId, command: &GameCommand) -> bool {
        if self.countries.explicit && command.requires_country_authority() {
            return false;
        }
        use GameCommand::*;
        let owns = |id| self.unit(id).is_some_and(|unit| unit.faction() == faction);
        match command {
            GameCommand::SetSupplyFactories { .. } => false,
            GameCommand::ConvertPersonnel {
                issuing_faction, ..
            }
            | GameCommand::SetAutomaticPersonnelConversion {
                issuing_faction, ..
            }
            | GameCommand::SetUnitReplacementsEnabled {
                issuing_faction, ..
            } => !self.countries.explicit && *issuing_faction == faction,
            GameCommand::Reorganise { .. } | GameCommand::CancelHandoff { .. } => false,
            SetCommanderPolicy {
                issuing_faction,
                formation,
                ..
            }
            | ReviewCommanderDecision {
                issuing_faction,
                formation,
                ..
            } => {
                *issuing_faction == faction
                    && self
                        .oob()
                        .formation(*formation)
                        .is_some_and(|f| f.faction() == faction)
            }
            GameCommand::AssignFormation {
                issuing_faction, ..
            }
            | GameCommand::TransferFormations {
                issuing_faction, ..
            }
            | GameCommand::KeepFormationIndependent {
                issuing_faction, ..
            } => *issuing_faction == faction,
            ApplyBattleGroup { preview, .. } => preview.request.issuing_faction == faction,
            SetFrontLineObjective { preview } => preview.request.issuing_faction == faction,
            ClearFrontLineObjective {
                issuing_faction, ..
            } => *issuing_faction == faction,
            RepositionFormation { preview } => preview.request.issuing_faction == faction,
            CancelFormationRelocation {
                issuing_faction, ..
            } => *issuing_faction == faction,
            IssueAdvanceTo { unit_id, .. }
            | ReplaceMovementPlan { unit_id, .. }
            | ReplaceLocalMovementPlan { unit_id, .. }
            | AppendMovementWaypoint { unit_id, .. }
            | ClearMovementPlan { unit_id } => owns(*unit_id),
            IssueGroupAreaAdvance { unit_ids, .. } | IssueGroupAreaMove { unit_ids, .. } => {
                unit_ids.iter().all(|id| owns(*id))
            }
            IssueAttackOrder { attacker_ids, .. } => attacker_ids.iter().all(|id| owns(*id)),
            // CancelCombat cancels the attack, not just one defending member.
            CancelCombat { combat_id } => self
                .combat(*combat_id)
                .is_some_and(|combat| combat.attacking_faction() == faction),
            ReconsiderArmyResponsibility {
                issuing_faction, ..
            }
            | SetReserveFormation {
                issuing_faction, ..
            }
            | CommitReserveFormation {
                issuing_faction, ..
            }
            | SetCorpsObjective {
                issuing_faction, ..
            }
            | FormArmy {
                issuing_faction, ..
            }
            | CreateDefensiveFrontLineOrder {
                issuing_faction, ..
            }
            | CreateFallbackLine {
                issuing_faction, ..
            }
            | EditFallbackLine {
                issuing_faction, ..
            }
            | SupersedeFallbackLine {
                issuing_faction, ..
            }
            | SetOffensiveEnemyHandling {
                issuing_faction, ..
            }
            | SetFallbackExecution {
                issuing_faction, ..
            }
            | SetDefensiveIntent {
                issuing_faction, ..
            }
            | SetOffensiveReservePolicy {
                issuing_faction, ..
            }
            | SetOffensiveExploitationPolicy {
                issuing_faction, ..
            }
            | SetOffensivePosture {
                issuing_faction, ..
            }
            | SetOffensiveExecution {
                issuing_faction, ..
            }
            | CreateOffensivePlan {
                issuing_faction, ..
            }
            | EditOffensivePlan {
                issuing_faction, ..
            }
            | DeleteOffensivePlan {
                issuing_faction, ..
            }
            | CreateCorps {
                issuing_faction, ..
            }
            | CreateFrontLineOrder {
                issuing_faction, ..
            }
            | SetFrontLineParticipation {
                issuing_faction, ..
            }
            | ReplaceFrontLineGeometry {
                issuing_faction, ..
            }
            | DeleteFrontLineOrder {
                issuing_faction, ..
            } => *issuing_faction == faction,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MovementProfile, Unit, UnitId};
    use ech_core::{MicroHexCoord, SyntheticMapConfig, generate_synthetic_map};

    fn fixture() -> GameState {
        let mut state =
            GameState::new(generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap());
        for (id, faction, q) in [(1, FactionId::SideA, -2), (2, FactionId::SideB, 2)] {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    faction,
                    format!("Encounter {id}"),
                    MicroHexCoord::new(q, 0),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state
    }

    #[test]
    fn encounter_actor_cannot_replace_opponent_or_mixed_orders() {
        let mut state = fixture();
        let command = GameCommand::ReplaceMovementPlan {
            unit_id: UnitId::new(2),
            destination: MicroHexCoord::new(3, 0),
        };
        assert!(
            state
                .apply_faction_command(FactionId::SideB, &command)
                .is_ok()
        );
        let before = state.clone();
        for command in [
            GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(2),
            },
            GameCommand::IssueGroupAreaAdvance {
                unit_ids: vec![UnitId::new(1), UnitId::new(2)],
                target: MicroHexCoord::new(0, 0),
                append: false,
            },
            GameCommand::CreateCorps {
                issuing_faction: FactionId::SideB,
                subordinate_formations: vec![],
            },
        ] {
            assert!(
                state
                    .apply_faction_command(FactionId::SideA, &command)
                    .is_err()
            );
            assert_eq!(state, before);
        }
    }

    #[test]
    fn encounter_actor_preserves_ordinary_admission_and_manual_queues() {
        let mut state = fixture();
        let mut direct = state.clone();
        for command in [
            GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(-3, 0),
                append: false,
            },
            GameCommand::IssueAdvanceTo {
                unit_id: UnitId::new(1),
                destination: MicroHexCoord::new(-4, 0),
                append: true,
            },
        ] {
            assert_eq!(
                state.apply_faction_command(FactionId::SideA, &command),
                Ok(direct.apply_command(&command))
            );
            assert_eq!(state, direct);
        }
    }

    #[test]
    fn encounter_defender_cannot_cancel_opponents_shared_combat() {
        let mut state = fixture();
        let target = MicroHexCoord::new(0, 0);
        for (id, faction, position) in [
            (3, FactionId::SideA, target),
            (4, FactionId::SideB, MicroHexCoord::new(1, 0)),
        ] {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    faction,
                    "Actor test",
                    position,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        state
            .apply_faction_command(
                FactionId::SideB,
                &GameCommand::IssueAttackOrder {
                    attacker_ids: vec![UnitId::new(4)],
                    target,
                },
            )
            .unwrap();
        let combat_id = state.active_combat_at(target).unwrap();
        let before = state.clone();
        let command = GameCommand::CancelCombat { combat_id };
        assert!(
            state
                .apply_faction_command(FactionId::SideA, &command)
                .is_err()
        );
        assert_eq!(state, before);
        assert!(matches!(
            state.apply_faction_command(FactionId::SideB, &command),
            Ok(CommandResult::CombatCancelled { .. })
        ));
        assert_eq!(state.validate_combat_indexes(), Ok(()));
    }
}
