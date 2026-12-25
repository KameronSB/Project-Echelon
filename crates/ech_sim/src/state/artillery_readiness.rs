//! Artillery setup is a physical consequence of movement. March, transport
//! and manual cancellation share the existing movement order lifecycle.
use super::{GameState, UnitId};
use crate::ArtilleryPhase;

impl GameState {
    /// Called after admission and order-index publication, including when paused.
    pub(super) fn synchronize_artillery_movement(&mut self, id: UnitId) {
        let Some(record) = self.artillery.records.get(&id) else {
            return;
        };
        let moving = self.active_movement_order_ids.contains(&id);
        if moving && record.phase != ArtilleryPhase::Moving {
            self.set_artillery_phase(id, ArtilleryPhase::Moving, 0);
        } else if !moving && record.phase == ArtilleryPhase::Moving {
            self.deploy_artillery(id);
        }
    }

    /// Retreat and victory entry can bypass movement orders. During transit
    /// the active order covers every intermediate edge and reassembly tick.
    pub(super) fn artillery_entered(&mut self, id: UnitId) {
        if self.artillery.records.contains_key(&id) && !self.active_movement_order_ids.contains(&id)
        {
            self.deploy_artillery(id);
        }
    }

    fn deploy_artillery(&mut self, id: UnitId) {
        if let Some(kind) = self.unit(id).and_then(crate::Unit::battalion_type)
            && let Some(delay) = kind
                .artillery()
                .map(|c| c.deployment_ticks)
                .or_else(|| kind.support().map(|c| c.deployment_ticks))
        {
            self.set_artillery_phase(id, ArtilleryPhase::Deploying, delay);
        }
    }

    /// Releasing a commitment cannot cancel an already admitted movement order.
    pub(super) fn artillery_recovery(&mut self, id: UnitId) {
        if self
            .artillery
            .records
            .get(&id)
            .is_some_and(|r| r.phase == ArtilleryPhase::Supporting)
            && let Some(class) = self.unit(id).and_then(|u| u.battalion_type()?.artillery())
        {
            self.set_artillery_phase(id, ArtilleryPhase::Recovering, class.recovery_ticks);
        }
    }

    pub(super) fn set_artillery_phase(&mut self, id: UnitId, phase: ArtilleryPhase, delay: u64) {
        self.clear_fire_target(id);
        let Some(record) = self.artillery.records.get_mut(&id) else {
            return;
        };
        let combat = record.combat.take();
        if record.until != 0 {
            self.artillery_index.deadlines.remove(&(record.until, id));
        }
        record.phase = phase;
        record.until = if delay == 0 {
            0
        } else {
            self.clock.elapsed().value().saturating_add(delay)
        };
        if record.until != 0 {
            self.artillery_index.deadlines.insert((record.until, id));
        }
        if let Some(combat) = combat {
            self.unlink_fire_support(combat, id);
        }
        self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        self.wake_specialist_observers(id);
    }

    /// A quiet tick reads just the first deadline. Stable IDs break ties.
    pub(super) fn process_artillery_readiness(&mut self) -> Vec<UnitId> {
        let now = self.clock.elapsed().value();
        let mut changed = Vec::new();
        while let Some(&(until, id)) = self.artillery_index.deadlines.first()
            && until <= now
        {
            self.artillery_index.deadlines.pop_first();
            if self.artillery.records.get(&id).is_some_and(|r| {
                r.until == until
                    && matches!(
                        r.phase,
                        ArtilleryPhase::Deploying | ArtilleryPhase::Recovering
                    )
            }) {
                self.set_artillery_phase(id, ArtilleryPhase::Ready, 0);
                changed.push(id);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BattalionType, CombatId, FactionId, GameCommand, RedeploymentPhase, TerritorialControl,
        Unit,
    };
    use ech_core::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};

    const ID: UnitId = UnitId::new(7);
    fn at(q: i32) -> MicroHexCoord {
        MicroHexCoord::new(q, 0)
    }

    fn fixture(side: FactionId, kind: BattalionType) -> GameState {
        let mut map = MicroHexMap::new();
        for q in -1..=4 {
            map.insert(MicroHexTile::new(
                at(q),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut game = GameState::new(map);
        for q in -1..=4 {
            game.set_control(at(q), TerritorialControl::Controlled(side))
                .unwrap();
        }
        game.insert_unit(Unit::new_battalion(ID, side, "Artillery", at(-1), kind))
            .unwrap();
        game
    }

    fn march(q: i32) -> GameCommand {
        GameCommand::PlayerMove {
            unit_ids: vec![ID],
            target: at(q),
            append: false,
        }
    }
    fn transport(q: i32, append: bool) -> GameCommand {
        GameCommand::Redeploy {
            unit_ids: vec![ID],
            target: at(q),
            append,
        }
    }
    fn phase(game: &GameState) -> ArtilleryPhase {
        game.artillery_status(ID).unwrap().phase
    }
    fn setup(game: &mut GameState, ticks: u64) {
        assert_eq!(phase(game), ArtilleryPhase::Deploying);
        assert_eq!(
            game.artillery_status(ID).unwrap().until,
            game.clock().elapsed().value() + ticks
        );
        assert_eq!(game.artillery_index.deadlines.len(), 1);
        game.advance_ticks(ticks - 1);
        assert_eq!(phase(game), ArtilleryPhase::Deploying);
        assert!(game.advance_one_tick());
        assert_eq!(phase(game), ArtilleryPhase::Ready);
        assert!(game.artillery_index.deadlines.is_empty());
        assert_eq!(game.artillery_status(ID).unwrap().until, 0);
    }

    #[test]
    fn all_classes_march_then_deploy_for_their_own_duration_on_both_sides() {
        for side in [FactionId::SideA, FactionId::SideB] {
            let mut previous = (0, 0);
            for kind in BattalionType::ALL {
                let Some(class) = kind.artillery() else {
                    continue;
                };
                let mut game = fixture(side, kind);
                let cost = u64::from(kind.definition().movement_ticks[0]);
                assert!(cost > previous.0 && class.deployment_ticks > previous.1);
                previous = (cost, class.deployment_ticks);
                assert_eq!(phase(&game), ArtilleryPhase::Ready);
                game.apply_command(&march(0));
                assert_eq!(phase(&game), ArtilleryPhase::Moving);
                game.advance_ticks(cost - 1);
                assert_eq!(game.unit(ID).unwrap().position(), at(-1));
                game.advance_one_tick();
                assert_eq!(game.unit(ID).unwrap().position(), at(0));
                setup(&mut game, class.deployment_ticks);
                assert!(game.has_player_order(ID));
                game.validate_movement_order_index().unwrap();
            }
        }
    }

    #[test]
    fn queued_transport_waits_through_reassembly_and_interruption_restarts_setup() {
        let kind = BattalionType::SuperHeavyArtillery;
        let delay = kind.artillery().unwrap().deployment_ticks;
        let mut game = fixture(FactionId::SideB, kind);
        game.apply_command(&march(0));
        game.apply_command(&transport(3, true));
        let mut saw_reassembly = false;
        for _ in 0..80 {
            if phase(&game) != ArtilleryPhase::Moving {
                break;
            }
            assert!(game.artillery_index.deadlines.is_empty());
            saw_reassembly |= game
                .redeployment(ID)
                .is_some_and(|s| s.phase == RedeploymentPhase::Reassembling);
            game.advance_one_tick();
        }
        assert!(saw_reassembly);
        assert_eq!(game.unit(ID).unwrap().position(), at(3));
        assert_eq!(
            game.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Arrived
        );
        setup(&mut game, delay);
        game.apply_command(&transport(-1, false));
        assert_eq!(phase(&game), ArtilleryPhase::Moving);
        game.set_control(at(2), TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        game.advance_one_tick();
        assert_eq!(
            game.redeployment(ID).unwrap().phase,
            RedeploymentPhase::Interrupted
        );
        setup(&mut game, delay);
    }

    fn commit(game: &mut GameState) -> CombatId {
        let combat = CombatId::new(8);
        let record = game.artillery.records.get_mut(&ID).unwrap();
        record.phase = ArtilleryPhase::Supporting;
        record.combat = Some(combat);
        game.artillery_index
            .by_combat
            .entry(combat)
            .or_default()
            .insert(ID);
        combat
    }

    #[test]
    fn rejected_orders_preserve_support_and_accepted_orders_cancel_old_timers() {
        let kind = BattalionType::HeavyArtillery;
        let mut game = fixture(FactionId::SideA, kind);
        let combat = commit(&mut game);
        game.apply_command(&march(9));
        assert_eq!(phase(&game), ArtilleryPhase::Supporting);
        assert!(game.artillery_index.by_combat[&combat].contains(&ID));
        game.apply_command(&march(3));
        assert_eq!(phase(&game), ArtilleryPhase::Moving);
        assert_eq!(game.artillery_status(ID).unwrap().combat, None);
        assert!(!game.artillery_index.by_combat.contains_key(&combat));
        game.artillery_recovery(ID);
        assert_eq!(phase(&game), ArtilleryPhase::Moving);
        game.apply_command(&GameCommand::ClearMovementPlan { unit_id: ID });
        game.advance_one_tick();
        game.apply_command(&march(4));
        assert!(game.artillery_index.deadlines.is_empty());
        game.advance_ticks(12);
        assert_eq!(phase(&game), ArtilleryPhase::Moving);
        game.apply_command(&GameCommand::ClearMovementPlan { unit_id: ID });
        setup(&mut game, kind.artillery().unwrap().deployment_ticks);
        commit(&mut game);
        game.artillery_recovery(ID);
        game.advance_ticks(kind.artillery().unwrap().recovery_ticks - 1);
        assert_eq!(phase(&game), ArtilleryPhase::Recovering);
        game.advance_one_tick();
        assert_eq!(phase(&game), ArtilleryPhase::Ready);
    }
}
