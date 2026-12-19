//! Stable, non-overlapping roots share one unpublished reservation view.
use super::*;
use serde::{Deserialize, Serialize};

const MAX_ROOTS: usize = 16;

/// One player gesture. Each command keeps its own destination and lease.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlayerMarchBatch {
    pub reviews: Vec<PlayerMarchReview>,
}

impl PlayerMarchBatch {
    pub fn command(&self) -> GameCommand {
        GameCommand::MarchFormations {
            batch: Box::new(self.clone()),
        }
    }

    pub fn requires_review(&self) -> bool {
        self.reviews.iter().any(PlayerMarchReview::requires_review)
    }

    pub fn summary(&self) -> String {
        let count = |f: fn(&PlayerMarchReview) -> usize| self.reviews.iter().map(f).sum::<usize>();
        format!(
            "{} commands · {} moving · {} excluded · {} leaving routine duty · {} withdrawals · {} reserve releases · {} offensive pauses",
            self.reviews.len(),
            count(|r| r.march.preview.participants.len()),
            count(|r| r.march.excluded.len()),
            count(|r| r.released_duties.len()),
            count(|r| usize::from(r.withdrawal.is_some())),
            count(|r| r.reserve_releases.len()),
            count(|r| usize::from(r.pause_offensive.is_some()))
        )
    }
}

impl GameState {
    /// Build one bounded batch in stable ID order. Previously admitted roots'
    /// inbound reservations are visible when allocating the next assembly.
    pub fn preview_player_marches(
        &self,
        selected: &[FormationId],
        faction: FactionId,
        target: MicroHexCoord,
        append: bool,
        facing: Option<HexDirection>,
    ) -> Result<PlayerMarchBatch, String> {
        let roots = self
            .oob
            .canonicalise_formation_selection(selected, self.clock.elapsed());
        if roots.len() != selected.len() || !(2..=MAX_ROOTS).contains(&roots.len()) {
            return Err(
                "Choose 2–16 separate commands without a shared ancestor in the selection.".into(),
            );
        }
        if self.control_at(target) != Some(TerritorialControl::Controlled(faction))
            || !self
                .map()
                .get(target)
                .is_some_and(|tile| tile.is_traversable())
        {
            return Err("Choose a traversable friendly assembly area.".into());
        }
        let mut cells = target
            .checked_within_radius(6)
            .ok_or("Invalid coordinate.")?
            .filter(|&c| {
                self.control_at(c) == Some(TerritorialControl::Controlled(faction))
                    && self.map().get(c).is_some_and(|tile| tile.is_traversable())
            })
            .collect::<Vec<_>>();
        let mut next = self.clone();
        let mut centres = Vec::new();
        let mut reviews = Vec::new();
        for formation in roots {
            let destination = cells
                .iter()
                .copied()
                .min_by_key(|&cell| {
                    let separation = centres
                        .iter()
                        .map(|&c| cell.distance_to(c))
                        .min()
                        .unwrap_or(3);
                    (
                        3_u64.saturating_sub(separation),
                        cell.distance_to(target),
                        cell,
                    )
                })
                .ok_or("No distinct assembly area left near this point.")?;
            centres.push(destination);
            cells.retain(|&cell| cell != destination);
            let request = RelocationRequest {
                issuing_faction: faction,
                formation,
                hq_destination: destination,
                facing: match facing {
                    Some(direction) => direction,
                    None => next
                        .automatic_march_facing(formation, faction, destination, append)
                        .map_err(|r| r.to_string())?,
                },
            };
            let (review, released) = next
                .prepare_player_march(request, append)
                .map_err(|reason| format!("Formation {formation} · {reason}"))?;
            if let Some(released) = released {
                next = released;
            }
            if let RelocationCommandResult::Rejected(reason) = next.install_formation_relocation(
                review.march.preview.clone(),
                &review.march.excluded,
                append,
            ) {
                return Err(reason.to_string());
            }
            reviews.push(review);
        }
        Ok(PlayerMarchBatch { reviews })
    }

    pub(in crate::state) fn admit_player_marches(
        &mut self,
        batch: &PlayerMarchBatch,
    ) -> RelocationCommandResult {
        let invalid = RelocationCommandResult::Rejected(RelocationRejection::PreviewChanged);
        let Some(first) = batch.reviews.first() else {
            return invalid;
        };
        let ids = batch
            .reviews
            .iter()
            .map(|r| r.march.preview.request.formation)
            .collect::<Vec<_>>();
        if !(2..=MAX_ROOTS).contains(&ids.len())
            || self
                .oob
                .canonicalise_formation_selection(&ids, self.clock.elapsed())
                != ids
            || batch.reviews.iter().any(|r| {
                r.append != first.append
                    || r.march.preview.request.issuing_faction
                        != first.march.preview.request.issuing_faction
            })
        {
            return invalid;
        }
        let mut next = self.clone();
        let mut receipt = None;
        for review in &batch.reviews {
            let result = next.admit_player_march(review);
            if !matches!(result, RelocationCommandResult::Accepted { .. }) {
                return result;
            }
            receipt.get_or_insert(result);
        }
        *self = next;
        receipt.unwrap_or(invalid)
    }
}
