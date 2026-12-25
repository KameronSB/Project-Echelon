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

/// The controller is a host capability and never a field of GameCommand.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Controller {
    Human,
    Opponent,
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
                    | Self::FormArmyGroup { .. }
                    | Self::AssignFormation { .. }
                    | Self::TransferFormations { .. }
                    | Self::SetCommandRetention { .. }
                    | Self::SetFireSupportPolicy { .. }
                    | Self::ClearMovementPlan { .. }
                    | Self::AssignArtillery { .. }
                    | Self::ChangeTemplate { .. }
                    | Self::DisbandEmptyCommand { .. }
                    | Self::Reorganise { .. }
                    | Self::CancelHandoff { .. }
                    | Self::SetForcePosture { .. }
                    | Self::SetCommanderPolicy { .. }
                    | Self::ReviewCommanderDecision { .. }
                    | Self::KeepFormationIndependent { .. }
                    | Self::AssignFrontageMission { .. }
                    | Self::ReleaseFrontageMission { .. }
                    | Self::RecoverOffensivePlan { .. }
                    | Self::MarchFormation { .. }
                    | Self::AppendFormationMarch { .. }
                    | Self::OrderFormationAdvance { .. }
                    | Self::PlayerFormationMarch { .. }
                    | Self::Redeploy { .. }
                    | Self::PlayerOrder { .. }
                    | Self::PlayerMove { .. }
                    | Self::PlayerAttack { .. }
                    | Self::ResumePlan { .. }
                    | Self::MarchFormations { .. }
            )
    }

    /// Tactical side asserted by a resource command, for routing and validation.
    fn personnel_side(&self) -> Option<FactionId> {
        match self {
            Self::EquipmentProduction {
                issuing_faction, ..
            }
            | Self::SetEquipmentPriority {
                issuing_faction, ..
            }
            | Self::SetSupplyFactories {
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
        self.dispatch_country_command(Controller::Human, actor, command)
    }

    /// Only the national scheduler may use the opponent's live grant. All
    /// national, ownership and order checks below are shared with the host.
    pub(crate) fn apply_opponent_command(
        &mut self,
        actor: CountryId,
        command: &GameCommand,
    ) -> Result<CommandResult, CountryCommandRejection> {
        self.dispatch_country_command(Controller::Opponent, actor, command)
    }

    fn dispatch_country_command(
        &mut self,
        controller: Controller,
        actor: CountryId,
        command: &GameCommand,
    ) -> Result<CommandResult, CountryCommandRejection> {
        if !self.authorises_country_command(controller, actor, command) {
            return Err(CountryCommandRejection {
                issuing_country: actor,
            });
        }
        Ok(self.apply_command_for_actor(Some(actor), command))
    }

    #[must_use]
    pub fn command_belongs_to_country(&self, actor: CountryId, command: &GameCommand) -> bool {
        self.authorises_country_command(Controller::Human, actor, command)
    }

    fn authorises_country_command(
        &self,
        controller: Controller,
        actor: CountryId,
        command: &GameCommand,
    ) -> bool {
        let Some(country) = self.country(actor) else {
            return false;
        };
        let granted = self.opponent().is_some_and(|ai| ai.country == actor);
        if granted != (controller == Controller::Opponent) {
            return false;
        }
        if let Some(side) = command.personnel_side() {
            return side == country.faction
                && match command {
                    GameCommand::SetEquipmentPriority { target, .. } => {
                        self.equipment_target_owner(*target) == Some(actor)
                    }
                    GameCommand::SetUnitReplacementsEnabled { unit_id, .. } => {
                        self.unit_country(*unit_id) == Some(actor)
                    }
                    _ => true,
                };
        }
        match command {
            GameCommand::Redeploy { unit_ids, .. }
            | GameCommand::PlayerOrder { unit_ids, .. }
            | GameCommand::PlayerMove { unit_ids, .. }
            | GameCommand::PlayerAttack {
                attacker_ids: unit_ids,
                ..
            }
            | GameCommand::ResumePlan { unit_ids } => {
                return controller == Controller::Human
                    && !unit_ids.is_empty()
                    && unit_ids
                        .iter()
                        .all(|id| self.unit_country(*id) == Some(actor));
            }
            GameCommand::PlayerFormationMarch { review } => {
                let preview = &review.march.preview;
                return country.faction == preview.request.issuing_faction
                    && self.command_formation_country(preview.request.formation) == Some(actor)
                    && preview
                        .participants
                        .iter()
                        .all(|p| self.unit_country(p.unit_id) == Some(actor));
            }
            GameCommand::MarchFormations { batch } => {
                return batch.reviews.iter().all(|review| {
                    let preview = &review.march.preview;
                    country.faction == preview.request.issuing_faction
                        && self.command_formation_country(preview.request.formation) == Some(actor)
                        && preview
                            .participants
                            .iter()
                            .all(|p| self.unit_country(p.unit_id) == Some(actor))
                });
            }
            GameCommand::OrderFormationAdvance { review } => {
                return country.faction == review.faction
                    && self.command_formation_country(review.formation) == Some(actor)
                    && self.command_formation_country(review.owner) == Some(actor)
                    && self.command_formation_country(review.execution_owner) == Some(actor)
                    && review
                        .members
                        .iter()
                        .all(|id| self.unit_country(*id) == Some(actor));
            }
            GameCommand::MarchFormation { review }
            | GameCommand::AppendFormationMarch { review } => {
                let preview = &review.preview;
                return country.faction == preview.request.issuing_faction
                    && self.command_formation_country(preview.request.formation) == Some(actor)
                    && preview
                        .participants
                        .iter()
                        .all(|p| self.unit_country(p.unit_id) == Some(actor));
            }
            GameCommand::AssignFrontageMission {
                issuing_faction,
                preview,
            } => {
                return country.faction == *issuing_faction
                    && self.command_formation_country(preview.request.owner) == Some(actor)
                    && self
                        .front_line_order(preview.request.source)
                        .is_some_and(|line| {
                            self.command_formation_country(line.commanding_formation())
                                == Some(actor)
                        });
            }
            GameCommand::ReleaseFrontageMission {
                issuing_faction,
                mission,
                ..
            } => {
                return country.faction == *issuing_faction
                    && self.mission_country(*mission) == Some(actor);
            }
            GameCommand::RecoverOffensivePlan {
                issuing_faction,
                stamp,
            } => {
                return country.faction == *issuing_faction
                    && self
                        .offensive_plan(stamp.plan)
                        .is_some_and(|p| self.command_formation_country(p.owner) == Some(actor));
            }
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
                        crate::HandoffAction::ReportTo(parent)
                        | crate::HandoffAction::ReportAndJoin {
                            superior: parent, ..
                        } => self.command_formation_country(parent) == Some(actor),
                        crate::HandoffAction::ReportToArmy { army, destinations } => {
                            self.command_formation_country(army) == Some(actor)
                                && destinations
                                    .iter()
                                    .take(preview.formations.len())
                                    .all(|&id| self.command_formation_country(id) == Some(actor))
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
            GameCommand::SetCommandRetention { formation, .. }
            | GameCommand::DisbandEmptyCommand { formation } => {
                return self.command_formation_country(*formation) == Some(actor);
            }
            GameCommand::ChangeTemplate {
                issuing_faction, ..
            } => {
                return controller == Controller::Human && *issuing_faction == country.faction;
            }
            GameCommand::AssignArtillery { unit_id, .. } => {
                return controller == Controller::Human
                    && self.unit_country(*unit_id) == Some(actor);
            }
            GameCommand::ClearMovementPlan { unit_id }
            | GameCommand::SetFireSupportPolicy { unit_id, .. } => {
                return self.unit_country(*unit_id) == Some(actor);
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
            GameCommand::SetForcePosture {
                issuing_faction,
                formation,
                ..
            }
            | GameCommand::SetCommanderPolicy {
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
        }
        | GameCommand::FormArmyGroup {
            issuing_faction,
            subordinate_formations,
        } = command
        {
            return country.faction == *issuing_faction
                && (self.opponent().is_none()
                    || subordinate_formations
                        .iter()
                        .all(|&id| self.command_formation_country(id) == Some(actor)))
                && self.command_headquarters_owner(*issuing_faction, subordinate_formations)
                    == Some(actor);
        }
        self.faction_owns_command(country.faction, command)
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
        Ok(self.apply_command_for_actor(None, command))
    }

    /// Read-only actor check. Detailed target validation remains in admission.
    #[must_use]
    pub fn command_belongs_to_faction(&self, faction: FactionId, command: &GameCommand) -> bool {
        self.opponent().is_none_or(|ai| ai.faction != faction)
            && self.faction_owns_command(faction, command)
    }

    fn faction_owns_command(&self, faction: FactionId, command: &GameCommand) -> bool {
        if self.countries.explicit && command.requires_country_authority() {
            return false;
        }
        // The issuing side alone cannot identify the controller of an Army
        // plan or nested preview. Check the live targets before dispatching a
        // transaction. Legacy sessions retain their ordinary typed rejections.
        if self.opponent().is_some() && !self.owns_operation_targets(faction, command) {
            return false;
        }
        use GameCommand::*;
        let owns = |id| self.unit(id).is_some_and(|unit| unit.faction() == faction);
        match command {
            GameCommand::SetSupplyFactories { .. }
            | GameCommand::EquipmentProduction { .. }
            | GameCommand::SetEquipmentPriority { .. } => false,
            AssignFrontageMission {
                issuing_faction,
                preview,
            } => {
                *issuing_faction == faction
                    && self
                        .front_line_order(preview.request.source)
                        .is_some_and(|line| line.owning_faction() == faction)
                    && self
                        .oob()
                        .formation(preview.request.owner)
                        .is_some_and(|f| f.faction() == faction)
            }
            ReleaseFrontageMission {
                issuing_faction,
                mission,
                ..
            } => {
                *issuing_faction == faction
                    && self
                        .frontage_mission(*mission)
                        .is_some_and(|m| m.faction == faction)
            }
            RecoverOffensivePlan {
                issuing_faction,
                stamp,
            } => {
                *issuing_faction == faction
                    && self
                        .offensive_plan(stamp.plan)
                        .is_some_and(|p| p.faction == faction)
            }
            GameCommand::ConvertPersonnel {
                issuing_faction, ..
            }
            | GameCommand::SetAutomaticPersonnelConversion {
                issuing_faction, ..
            }
            | GameCommand::SetUnitReplacementsEnabled {
                issuing_faction, ..
            } => !self.countries.explicit && *issuing_faction == faction,
            GameCommand::SetCommandRetention { formation, .. }
            | GameCommand::DisbandEmptyCommand { formation } => self
                .oob()
                .formation(*formation)
                .is_some_and(|f| f.faction() == faction),
            GameCommand::ChangeTemplate { .. } => false,
            GameCommand::AssignArtillery { unit_id, .. }
            | GameCommand::SetFireSupportPolicy { unit_id, .. } => {
                self.unit(*unit_id).is_some_and(|u| u.faction() == faction)
            }
            GameCommand::Reorganise { .. } | GameCommand::CancelHandoff { .. } => false,
            SetForcePosture {
                issuing_faction,
                formation,
                ..
            }
            | SetCommanderPolicy {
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
            OrderFormationAdvance { review } => review.faction == faction,
            PlayerFormationMarch { review } => {
                review.march.preview.request.issuing_faction == faction
            }
            MarchFormations { batch } => batch
                .reviews
                .iter()
                .all(|review| review.march.preview.request.issuing_faction == faction),
            ClearFrontLineObjective {
                issuing_faction, ..
            } => *issuing_faction == faction,
            RepositionFormation { preview } => preview.request.issuing_faction == faction,
            MarchFormation { review } | AppendFormationMarch { review } => {
                review.preview.request.issuing_faction == faction
            }
            CancelFormationRelocation {
                issuing_faction, ..
            } => *issuing_faction == faction,
            IssueAdvanceTo { unit_id, .. }
            | ReplaceMovementPlan { unit_id, .. }
            | ReplaceLocalMovementPlan { unit_id, .. }
            | AppendMovementWaypoint { unit_id, .. }
            | ClearMovementPlan { unit_id } => owns(*unit_id),
            Redeploy { unit_ids, .. }
            | PlayerOrder { unit_ids, .. }
            | PlayerMove { unit_ids, .. }
            | ResumePlan { unit_ids }
            | IssueGroupAreaAdvance { unit_ids, .. }
            | IssueGroupAreaMove { unit_ids, .. } => unit_ids.iter().all(|id| owns(*id)),
            IssueAttackOrder { attacker_ids, .. } | PlayerAttack { attacker_ids, .. } => {
                attacker_ids.iter().all(|id| owns(*id))
            }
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
            | FormArmyGroup {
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

    fn owns_operation_targets(&self, faction: FactionId, command: &GameCommand) -> bool {
        use GameCommand::*;
        let formation = |id| {
            self.oob()
                .formation(id)
                .is_some_and(|f| f.faction() == faction)
        };
        let unit = |id| self.unit(id).is_some_and(|u| u.faction() == faction);
        let line = |id| {
            self.front_line_order(id)
                .is_some_and(|l| l.owning_faction() == faction)
        };
        let operation = |id| {
            self.offensive_plan(id)
                .is_some_and(|p| p.faction == faction)
        };
        let relocation = |id| {
            self.relocation_plan(id)
                .is_some_and(|p| p.preview.request.issuing_faction == faction)
        };
        match command {
            CreateFrontLineOrder {
                commanding_formation,
                ..
            }
            | CreateDefensiveFrontLineOrder {
                commanding_formation,
                ..
            } => formation(*commanding_formation),
            SetReserveFormation {
                owner,
                formation: child,
                ..
            }
            | CommitReserveFormation {
                owner,
                formation: child,
                ..
            } => formation(*owner) && formation(*child),
            SetCorpsObjective { corps, .. } => formation(*corps),
            SetFrontLineParticipation {
                order_id,
                formation: child,
                ..
            } => line(*order_id) && formation(*child),
            DeleteFrontLineOrder { order_id, .. } | ReplaceFrontLineGeometry { order_id, .. } => {
                line(*order_id)
            }
            CreateFallbackLine { source, owner, .. } => line(*source) && formation(*owner),
            EditFallbackLine { plan_id, .. }
            | SetFallbackExecution { plan_id, .. }
            | SupersedeFallbackLine { plan_id, .. } => self
                .fallback_plan(*plan_id)
                .is_some_and(|p| p.faction == faction),
            CreateOffensivePlan { source, .. }
            | ReconsiderArmyResponsibility { source, .. }
            | SetDefensiveIntent { source, .. }
            | ClearFrontLineObjective { source, .. } => line(*source),
            SetOffensiveExecution { plan_id, .. }
            | SetOffensiveEnemyHandling { plan_id, .. }
            | SetOffensiveReservePolicy { plan_id, .. }
            | SetOffensiveExploitationPolicy { plan_id, .. }
            | SetOffensivePosture { plan_id, .. }
            | EditOffensivePlan { plan_id, .. }
            | DeleteOffensivePlan { plan_id, .. } => operation(*plan_id),
            CancelFormationRelocation { plan_id, .. } => relocation(*plan_id),
            RepositionFormation { preview } => {
                formation(preview.request.formation)
                    && preview.participants.iter().all(|p| unit(p.unit_id))
            }
            MarchFormation { review } | AppendFormationMarch { review } => {
                let preview = &review.preview;
                formation(preview.request.formation)
                    && preview.participants.iter().all(|p| unit(p.unit_id))
            }
            PlayerFormationMarch { review } => {
                let preview = &review.march.preview;
                formation(preview.request.formation)
                    && preview.participants.iter().all(|p| unit(p.unit_id))
            }
            MarchFormations { batch } => batch.reviews.iter().all(|review| {
                let preview = &review.march.preview;
                formation(preview.request.formation)
                    && preview.participants.iter().all(|p| unit(p.unit_id))
            }),
            OrderFormationAdvance { review } => {
                formation(review.formation)
                    && formation(review.owner)
                    && formation(review.execution_owner)
                    && review.members.iter().copied().all(unit)
            }
            SetFrontLineObjective { preview } => {
                line(preview.request.source)
                    && line(preview.execution_source)
                    && preview
                        .request
                        .offensive_handoff
                        .is_none_or(|(id, _)| operation(id))
                    && preview
                        .request
                        .relocation_handoffs
                        .iter()
                        .copied()
                        .all(relocation)
                    && preview.participants.iter().copied().all(unit)
            }
            ApplyBattleGroup {
                preview,
                approved_handoffs,
            } => {
                formation(preview.host)
                    && preview.affected_units.iter().copied().all(unit)
                    && approved_handoffs.iter().all(|handoff| match *handoff {
                        crate::BattleGroupHandoff::FrontLine(id) => line(id),
                        crate::BattleGroupHandoff::Relocation(id) => relocation(id),
                        crate::BattleGroupHandoff::ReserveFormation {
                            owner,
                            formation: child,
                        } => formation(owner) && formation(child),
                    })
            }
            _ => true,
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
