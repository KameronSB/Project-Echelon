//! Explicit national and local choices. Reports are disposable. The retained
//! controller proposal, review clock and pause ownership remain authoritative.
use super::*;
use crate::ForcePosture;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ForcePolicyState {
    pub(crate) national: Option<ForcePosture>,
    pub(super) local: BTreeMap<FormationId, ForcePosture>,
}

fn command(oob: &OrderOfBattle, id: FormationId) -> bool {
    oob.formation(id).is_some_and(|f| {
        f.is_active() && matches!(f.kind(), FormationKind::Army | FormationKind::ArmyCorps)
    })
}

impl ForcePolicyState {
    pub(crate) fn present(&self) -> bool {
        self.national.is_some() || !self.local.is_empty()
    }

    pub(in crate::state) fn retain_commands(&mut self, oob: &OrderOfBattle) {
        self.local.retain(|&id, _| command(oob, id));
    }
}

impl GameState {
    /// The default is also the preview used by commands with no local selection.
    pub fn force_posture(&self, id: FormationId) -> ForcePosture {
        self.configured_posture(id).unwrap_or_default()
    }

    pub fn force_posture_configured(&self, id: FormationId) -> bool {
        self.configured_posture(id).is_some()
    }

    fn configured_posture(&self, id: FormationId) -> Option<ForcePosture> {
        if let Some(ai) = self.opponent()
            && (ai.army == Some(id) || ai.corps.contains(&id))
        {
            return self.force_policy.national;
        }
        self.force_policy.local.get(&id).copied()
    }

    pub(in crate::state) fn set_force_posture(
        &mut self,
        actor: Option<CountryId>,
        side: FactionId,
        id: FormationId,
        posture: ForcePosture,
    ) -> IntelligenceResult {
        if !self.actor_controls(actor, side, id)
            || !command(&self.oob, id)
            || self.opponent().is_some_and(|ai| ai.faction == side)
        {
            return IntelligenceResult::Rejected(IntelligenceReason::Authority);
        }
        if self.force_policy.local.insert(id, posture) != Some(posture)
            && let Some(controller) = self.intelligence.controllers.get_mut(&id)
        {
            // Do not transfer a pending approval to a different doctrine.
            // Keep commitment, retry, and ownership of an existing suspension.
            controller.decision = None;
            controller.rejected = None;
            self.wake_commander(id);
        }
        IntelligenceResult::Configured
    }

    pub(crate) fn validate_force_policy(&self, oob: &OrderOfBattle) -> Result<(), String> {
        if self.force_policy.national.is_some()
            != self
                .opponent()
                .is_some_and(|ai| ai.version == opponent::DOCTRINE_VERSION)
            || self.force_policy.local.keys().any(|&id| {
                !command(oob, id)
                    || self.opponent().is_some_and(|ai| {
                        oob.formation(id).is_some_and(|f| f.faction() == ai.faction)
                    })
            })
        {
            return Err("Invalid national or local force posture".into());
        }
        Ok(())
    }
}
