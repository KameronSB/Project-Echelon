use ech_sim::{GameState, OrderStatus, UnitDisposition, UnitId, UnitRole};

const BASIS_POINTS_SCALE: u128 = 10_000;

/// Presentation-derived readiness for an exact stable unit-ID set.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ReadinessSummary {
    pub(crate) combat_unit_count: usize,
    pub(crate) headquarters_count: usize,
    pub(crate) current_personnel: u64,
    pub(crate) maximum_personnel: u64,
    pub(crate) personnel_strength_bps: u16,
    pub(crate) organisation_bps: u16,
    pub(crate) equipment_readiness_bps: Option<u16>,
    pub(crate) effective_strength_bps: u16,
    pub(crate) engaged_count: usize,
    pub(crate) moving_count: usize,
    pub(crate) blocked_count: usize,
    pub(crate) routed_count: usize,
    pub(crate) defeated_count: usize,
}

#[derive(Clone, Copy)]
struct ReadinessEntry {
    role: UnitRole,
    disposition: UnitDisposition,
    current_strength: u16,
    maximum_strength: u16,
    current_organisation: u16,
    maximum_organisation: u16,
    engaged: bool,
    order_status: Option<OrderStatus>,
}

pub(crate) fn derive_readiness(
    state: &GameState,
    unit_ids: impl IntoIterator<Item = UnitId>,
) -> ReadinessSummary {
    let mut ids = unit_ids.into_iter().collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    summarize_entries(ids.into_iter().filter_map(|id| {
        let unit = state.unit(id)?;
        Some(ReadinessEntry {
            role: unit.role(),
            disposition: unit.disposition(),
            current_strength: unit.strength().value(),
            maximum_strength: unit.maximum_strength().value(),
            current_organisation: unit.organisation().value(),
            maximum_organisation: unit.maximum_organisation().value(),
            engaged: state.engagement_for_unit(id).is_some(),
            order_status: state.order(id).map(|order| order.status()),
        })
    }))
}

fn summarize_entries(entries: impl IntoIterator<Item = ReadinessEntry>) -> ReadinessSummary {
    let mut summary = ReadinessSummary::default();
    let mut organisation_weighted = 0_u128;
    let mut organisation_weight = 0_u128;
    for entry in entries {
        if entry.disposition == UnitDisposition::Disbanded {
            continue;
        }
        if entry.disposition == UnitDisposition::Defeated {
            summary.defeated_count += 1;
            continue;
        }
        if entry.disposition == UnitDisposition::Routed {
            summary.routed_count += 1;
        }
        if entry.engaged {
            summary.engaged_count += 1;
        } else {
            match entry.order_status {
                Some(OrderStatus::Waiting | OrderStatus::Moving) => summary.moving_count += 1,
                Some(OrderStatus::Blocked) => summary.blocked_count += 1,
                _ => {}
            }
        }
        match entry.role {
            UnitRole::Headquarters => summary.headquarters_count += 1,
            UnitRole::Battalion => {
                summary.combat_unit_count += 1;
                summary.current_personnel = summary
                    .current_personnel
                    .saturating_add(u64::from(entry.current_strength));
                summary.maximum_personnel = summary
                    .maximum_personnel
                    .saturating_add(u64::from(entry.maximum_strength));
                if entry.maximum_organisation > 0 && entry.maximum_strength > 0 {
                    organisation_weighted = organisation_weighted.saturating_add(
                        u128::from(entry.current_organisation)
                            .saturating_mul(BASIS_POINTS_SCALE)
                            .saturating_mul(u128::from(entry.maximum_strength))
                            / u128::from(entry.maximum_organisation),
                    );
                    organisation_weight =
                        organisation_weight.saturating_add(u128::from(entry.maximum_strength));
                }
            }
        }
    }
    summary.personnel_strength_bps = ratio_bps(
        u128::from(summary.current_personnel),
        u128::from(summary.maximum_personnel),
    );
    summary.organisation_bps = organisation_weighted
        .checked_div(organisation_weight)
        .map(|basis_points| u16::try_from(basis_points).unwrap_or(10_000).min(10_000))
        .unwrap_or(0);
    summary.equipment_readiness_bps = None;
    summary.effective_strength_bps = summary.personnel_strength_bps;
    summary
}

fn ratio_bps(numerator: u128, denominator: u128) -> u16 {
    if denominator == 0 {
        return 0;
    }
    u16::try_from(numerator.saturating_mul(BASIS_POINTS_SCALE) / denominator)
        .unwrap_or(10_000)
        .min(10_000)
}

pub(crate) fn readiness_text(summary: ReadinessSummary) -> String {
    format!(
        "Combat {}  HQ {}  Personnel {}%  Org {}%  Equipment N/A\nEngaged {}  Moving {}  Blocked {}  Routed {}  Defeated {}",
        summary.combat_unit_count,
        summary.headquarters_count,
        summary.personnel_strength_bps / 100,
        summary.organisation_bps / 100,
        summary.engaged_count,
        summary.moving_count,
        summary.blocked_count,
        summary.routed_count,
        summary.defeated_count,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(
        role: UnitRole,
        disposition: UnitDisposition,
        strength: (u16, u16),
        organisation: (u16, u16),
    ) -> ReadinessEntry {
        ReadinessEntry {
            role,
            disposition,
            current_strength: strength.0,
            maximum_strength: strength.1,
            current_organisation: organisation.0,
            maximum_organisation: organisation.1,
            engaged: false,
            order_status: None,
        }
    }

    #[test]
    fn personnel_and_weighted_organisation_are_deterministic() {
        let entries = [
            entry(
                UnitRole::Battalion,
                UnitDisposition::Active,
                (80, 100),
                (50, 100),
            ),
            entry(
                UnitRole::Battalion,
                UnitDisposition::Routed,
                (20, 50),
                (10, 50),
            ),
        ];
        let forward = summarize_entries(entries);
        let reverse = summarize_entries(entries.into_iter().rev());
        assert_eq!(forward, reverse);
        assert_eq!(forward.personnel_strength_bps, 6_666);
        assert_eq!(forward.organisation_bps, 4_000);
        assert_eq!(forward.routed_count, 1);
    }

    #[test]
    fn headquarters_and_defeated_units_do_not_distort_combat_readiness() {
        let summary = summarize_entries([
            entry(
                UnitRole::Battalion,
                UnitDisposition::Active,
                (50, 100),
                (75, 100),
            ),
            entry(
                UnitRole::Headquarters,
                UnitDisposition::Active,
                (100, 100),
                (100, 100),
            ),
            entry(
                UnitRole::Headquarters,
                UnitDisposition::Disbanded,
                (0, 100),
                (0, 100),
            ),
            entry(
                UnitRole::Battalion,
                UnitDisposition::Defeated,
                (100, 100),
                (100, 100),
            ),
        ]);
        assert_eq!(summary.combat_unit_count, 1);
        assert_eq!(summary.headquarters_count, 1);
        assert_eq!(summary.defeated_count, 1);
        assert_eq!(summary.personnel_strength_bps, 5_000);
        assert_eq!(summary.organisation_bps, 7_500);
        assert_eq!(summary.equipment_readiness_bps, None);
        assert_eq!(summary.effective_strength_bps, 5_000);
    }

    #[test]
    fn zero_units_and_zero_maxima_are_safe() {
        assert_eq!(summarize_entries([]).personnel_strength_bps, 0);
        let summary = summarize_entries([entry(
            UnitRole::Battalion,
            UnitDisposition::Active,
            (0, 0),
            (0, 0),
        )]);
        assert_eq!(summary.personnel_strength_bps, 0);
        assert_eq!(summary.organisation_bps, 0);
    }
}
