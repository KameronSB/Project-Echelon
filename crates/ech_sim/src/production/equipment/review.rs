//! Bounded own-country demand review. The only writer of commitments is
//! the same command dispatcher used by the human controller.
use super::*;
use crate::{AllocationResult, CommandResult, GameCommand};

pub(super) const REVIEW: u64 = DAY / 4;
const HOLD: u64 = DAY * 3;

/// Evidence of one completed national review, never used as a command input.
/// Losses cover the interval since the preceding review.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ProductionReview {
    pub tick: u64,
    pub focus: Option<EquipmentModelId>,
    pub missing: u64,
    pub losses: u64,
    pub stockpile: u64,
    pub order: Option<ProductionOrder>,
    pub released_supply: bool,
    pub accepted: bool,
}

impl GameState {
    pub(super) fn review_production(&mut self, now: u64) {
        if (now - 1).is_multiple_of(REVIEW)
            && let Some(ai) = self.opponent()
            && let Some(industry) = self.equipment_production(ai.country)
        {
            let owner = ai.country;
            let faction = ai.faction;
            let mut evidence = ProductionReview {
                tick: now,
                focus: None,
                missing: 0,
                losses: 0,
                stockpile: 0,
                order: None,
                released_supply: false,
                accepted: false,
            };
            let mut previous_losses = [0; FAMILIES];
            // Estimate already allocated work over the next review interval.
            let mut committed = [0u64; FAMILIES];
            for line in industry.lines.values() {
                if let Some(family) = line.model.family() {
                    committed[family as usize] += u64::from(line.progress)
                        + (REVIEW / HOUR) * u64::from(line.factories) * u64::from(line.efficiency);
                }
            }
            let mut best = 0;
            for family in EquipmentFamily::ALL {
                let index = family as usize;
                let totals = self.equipment_totals(owner, family);
                previous_losses[index] = totals.lost;
                let losses = totals.lost.saturating_sub(industry.previous_losses[index]);
                // Aim for 1% of establishment in reserve, plus one day's
                // projected attrition. Actual missing items take precedence.
                let reserve = totals.authorised.div_ceil(100).min(48);
                let need = totals
                    .missing()
                    .saturating_add(reserve)
                    .saturating_add(losses.saturating_mul(4))
                    .saturating_sub(totals.stockpile);
                let work = need
                    .saturating_mul(u64::from(family.production_cost()))
                    .saturating_sub(committed[index]);
                let score = (totals.missing() > totals.stockpile, work);
                let current = (evidence.missing > evidence.stockpile, best);
                if work > 0
                    && score > current
                    && industry.steel >= u64::from(family.steel_per_factory())
                {
                    best = work;
                    evidence.focus = Some(family.model());
                    evidence.losses = losses;
                    evidence.stockpile = totals.stockpile;
                    evidence.missing = totals.missing();
                }
            }
            let Some(report) = self.production_report(owner) else {
                return;
            };
            let command = match evidence.focus {
                Some(model) if report.unassigned() > 0 => {
                    let order = industry
                        .lines
                        .iter()
                        .find(|(_, line)| line.model == model)
                        .map_or(
                            ProductionOrder::Create {
                                model,
                                factories: 1,
                                priority: 5,
                            },
                            |(&line, entry)| ProductionOrder::SetFactories {
                                line,
                                factories: entry.factories + 1,
                            },
                        );
                    evidence.order = Some(order);
                    Some(GameCommand::EquipmentProduction {
                        issuing_faction: faction,
                        order,
                    })
                }
                Some(_) if report.assigned > 3 => {
                    evidence.released_supply = true;
                    Some(GameCommand::SetSupplyFactories {
                        issuing_faction: faction,
                        assigned: report.assigned - 1,
                    })
                }
                Some(model) => {
                    let candidate = industry
                        .lines
                        .iter()
                        .filter(|(_, line)| {
                            line.factories > 0 && now.saturating_sub(line.started) >= HOLD
                        })
                        .find(|(_, line)| {
                            line.model != model
                                && line.model.family().is_some_and(|family| {
                                    let totals = self.equipment_totals(owner, family);
                                    totals.stockpile >= totals.missing()
                                })
                        });
                    candidate.map(|(&line, _)| {
                        let order = ProductionOrder::Switch { line, model };
                        evidence.order = Some(order);
                        GameCommand::EquipmentProduction {
                            issuing_faction: faction,
                            order,
                        }
                    })
                }
                None => None,
            };
            if let Some(command) = command {
                evidence.accepted = matches!(
                    self.apply_opponent_command(owner, &command),
                    Ok(
                        CommandResult::EquipmentProduction(ProductionResult::Applied(_))
                            | CommandResult::SupplyFactories(AllocationResult::Applied(_))
                    )
                );
            }
            if let Some(industry) = self.equipment_industry.get_mut(&owner) {
                industry.previous_losses = previous_losses;
                industry.review = Some(evidence);
            }
        }
    }
}
