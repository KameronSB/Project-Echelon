//! Paused exercises on one optional Free Play roster. Staging uses the
//! country's normal orders and clock. No lesson writes an outcome.
use super::{intelligence_demo::issue, role_review::march};
use crate::{
    BattalionType, CommandResult, FactionId, FireSupportPolicy, GameCommand, GameState, UnitId,
};
use ech_core::MicroHexCoord as Cell;

const STAGING: u64 = 160;
const INFANTRY: UnitId = UnitId::new(1001);
const TANK: UnitId = UnitId::new(2004);
const AT: UnitId = UnitId::new(1081);
const TEAM: UnitId = UnitId::new(1083);
const ORIGIN: Cell = Cell::new(0, 2);
const TARGET: Cell = Cell::new(1, 2);
const BANK: Cell = Cell::new(-2, -14);
const OTHER_BANK: Cell = Cell::new(-2, -15);
const EXIT: Cell = Cell::new(-1, -15);

/// Guided and free play versions share these exact simulation openings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SupportReview {
    Armour,
    AntiTank,
    Attachment,
    Crossing,
    Defence,
    AntiAir,
    Division,
    Transport,
    Reload,
}

impl SupportReview {
    #[must_use]
    pub const fn tick(self) -> u64 {
        match self {
            Self::Armour | Self::Crossing | Self::Defence => STAGING,
            Self::AntiTank | Self::Reload => STAGING + 4,
            _ => 0,
        }
    }
}

fn release(game: &mut GameState, id: UnitId) -> Result<(), String> {
    let owner = game.unit_country(id).ok_or("No specialist country")?;
    issue(game, owner, GameCommand::ResumePlan { unit_ids: vec![id] })?;
    if game.has_player_order(id) {
        return Err(format!("Manual order still held by {id}"));
    }
    Ok(())
}

fn crossing(game: &mut GameState) -> Result<(), String> {
    march(game, TEAM.value(), BANK)?;
    march(game, INFANTRY.value(), BANK)?;
    march(game, 1007, OTHER_BANK)?;
    game.advance_ticks(STAGING);
    release(game, TEAM)?;
    let peer = UnitId::new(1007);
    let price = |id, at| {
        game.unit(id)
            .filter(|u| u.position() == at)
            .and_then(|_| game.adjacent_travel_cost(id, at, EXIT))
            .ok_or_else(|| format!("Missing crossing approach for {id} at {at:?}"))
    };
    let helped = price(INFANTRY, BANK)?;
    let ordinary = price(peer, OTHER_BANK)?;
    if helped.engineer != Some(TEAM)
        || ordinary.engineer.is_some()
        || helped.total.value() + helped.engineering_saving.value() != ordinary.total.value()
    {
        return Err(format!(
            "Crossing comparison requires matched approaches {helped:?} {ordinary:?} {:?}",
            game.support_status(TEAM)
        ));
    }
    march(game, 1007, EXIT)?;
    march(game, INFANTRY.value(), EXIT)
}

fn engagement(game: &mut GameState, review: SupportReview) -> Result<(), String> {
    // Isolate ground support without deleting the artillery establishment.
    for id in game.artillery.records.keys().copied().collect::<Vec<_>>() {
        if game.artillery_status(id).is_none() {
            continue;
        }
        let owner = game.unit_country(id).ok_or("No artillery country")?;
        let receipt = issue(
            game,
            owner,
            GameCommand::SetFireSupportPolicy {
                unit_id: id,
                policy: FireSupportPolicy::HoldFire,
            },
        )?;
        if !matches!(receipt, CommandResult::FireSupportPolicySet { .. }) {
            return Err(format!("Could not withhold artillery {receipt:?}"));
        }
    }
    march(game, INFANTRY.value(), ORIGIN)?;
    let compare = matches!(review, SupportReview::AntiTank | SupportReview::Reload);
    if compare {
        march(game, AT.value(), Cell::new(0, 3))?;
    }
    game.advance_ticks(STAGING);
    if game.unit(INFANTRY).is_none_or(|u| u.position() != ORIGIN)
        || game.unit(TANK).is_none_or(|u| u.position() != TARGET)
        || (compare
            && game
                .unit(AT)
                .is_none_or(|u| u.position() != Cell::new(0, 3)))
    {
        return Err("Specialist staging failed".into());
    }
    if review == SupportReview::Armour {
        return Ok(());
    }
    if review == SupportReview::Reload {
        release(game, AT)?;
    }
    let (attacker, target) = if review == SupportReview::Defence {
        (TANK, ORIGIN)
    } else {
        (INFANTRY, TARGET)
    };
    let actor = game.unit_country(attacker).ok_or("Missing country")?;
    let receipt = issue(
        game,
        actor,
        GameCommand::PlayerOrder {
            unit_ids: vec![attacker],
            target,
            append: false,
        },
    )?;
    let combat = game
        .active_combat_at(target)
        .ok_or_else(|| format!("Attack not admitted {receipt:?}"))?;
    if compare {
        game.advance_ticks(4);
        let report = game
            .combat_support_report(combat)
            .ok_or("Missing initial armoured exchange")?;
        if report.attacker_at == 0
            || report.attacker_specialist != (review == SupportReview::Reload).then_some(AT)
            || game.active_combat_at(target) != Some(combat)
        {
            return Err(format!("Unexpected opening pulse {report:?}"));
        }
    } else if game.engineering_recipient(TEAM) != Some(INFANTRY) {
        return Err(format!(
            "Defensive team unavailable {:?}, recipient {:?}",
            game.support_status(TEAM),
            game.engineering_recipient(TEAM)
        ));
    }
    Ok(())
}

impl GameState {
    /// Build a complete opening locally and publish only after all country
    /// admissions and physical staging checks succeed.
    pub fn prepare_support_review(&mut self, review: SupportReview) -> Result<(), String> {
        if self.clock().elapsed().value() != 0
            || self.front_line_orders().len() != 0
            || self.opponent().is_some()
            || self.production.len() != 2
            || self.combats().len() != 0
            || self.battle_groups().next().is_some()
            || !self.player_orders.is_empty()
            || self.active_movement_order_ids().len() != 0
            || self.unit(AT).and_then(crate::Unit::battalion_type)
                != Some(BattalionType::LightAntiTank)
            || self.unit(TANK).and_then(crate::Unit::battalion_type)
                != Some(BattalionType::LightArmour)
            || self.unique_country_for_faction(FactionId::SideA).is_none()
        {
            return Err("Requires fresh Combat Support V2 Free Play".into());
        }
        if review.tick() == 0 {
            return Ok(());
        }
        let mut game = self.clone();
        if review == SupportReview::Crossing {
            crossing(&mut game)?;
        } else {
            engagement(&mut game, review)?;
        }
        game.validate_artillery_records()?;
        *self = game;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
