//! Indirect fire follows the current command graph. A support relationship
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

    /// Resolve the first executable recipient of this Battalion's support.
    /// An artillery Regiment passes support up to its field command. A mixed
    /// independent Regiment (including a loan host) keeps its own guns.
    /// Army reserves need an explicit transfer before they can cover a Corps.
    #[must_use]
    pub fn artillery_support_command(&self, id: UnitId) -> Option<FormationId> {
        let gun = self.unit(id).filter(|unit| unit.is_on_map())?;
        gun.battalion_type()?.artillery()?;
        let country = self.unit_country(id)?;
        let leaf = self.oob.battalion_formation_for_unit(id)?;
        let tick = self.clock.elapsed();
        if !leaf.is_active() || self.branch_handoff_pending(leaf.id()) {
            return None;
        }
        let mut current = self.oob.effective_parent(leaf.id(), tick)?;
        loop {
            let command = current.id();
            if !current.is_active() || current.faction() != gun.faction() {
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
                && (group.is_some() || !self.artillery_regiment(command))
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
    pub(super) fn artillery_regiment(&self, id: FormationId) -> bool {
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
                        .and_then(|kind| kind.artillery())
                        .is_some()
            })
    }

    /// At least one real participant on this side must still report to the
    /// recipient. Never infer a match from proximity or an organic ancestor.
    pub(super) fn artillery_supports(&self, id: UnitId, participants: &[UnitId]) -> bool {
        let Some(command) = self.artillery_support_command(id) else {
            return false;
        };
        let tick = self.clock.elapsed();
        participants.iter().any(|&other| {
            other != id
                && self.unit_country(other) == self.unit_country(id)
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
            || (self.supply_config().is_some()
                && self
                    .supply
                    .stocks
                    .get(&id)
                    .is_none_or(|stock| stock.stock == 0))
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
