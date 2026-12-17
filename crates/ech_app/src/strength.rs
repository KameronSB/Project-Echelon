//! Read-only labels shared by the OOB, commander shelf and Operations.
use ech_sim::{
    EnemyStrength, ForcePosture, FormationId, FormationKind, GameState, StrengthConfidence,
    StrengthRange,
};

pub(crate) const POSTURES: [ForcePosture; 4] = [
    ForcePosture::Preservation,
    ForcePosture::Defensive,
    ForcePosture::Balanced,
    ForcePosture::Offensive,
];

pub(crate) fn posture_label(posture: ForcePosture) -> &'static str {
    match posture {
        ForcePosture::Preservation => "Preservation",
        ForcePosture::Defensive => "Defensive",
        ForcePosture::Balanced => "Balanced",
        ForcePosture::Offensive => "Offensive",
    }
}

pub(crate) fn supports(state: &GameState, formation: FormationId) -> bool {
    state.oob().formation(formation).is_some_and(|record| {
        matches!(
            record.kind(),
            FormationKind::Army | FormationKind::ArmyCorps
        )
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ratio {
    Estimate(u64),
    NoContact,
    Unknown,
    Stale,
    HeldReserve,
}

impl Ratio {
    pub(crate) fn new(
        state: &GameState,
        id: FormationId,
        ratio_bp: Option<u64>,
        enemy: &EnemyStrength,
    ) -> Self {
        if Self::held_reserve(state, id) {
            Self::HeldReserve
        } else if let Some(ratio) = ratio_bp {
            Self::Estimate(ratio)
        } else if enemy.complete
            && enemy.deployed.is_some_and(|range| {
                range.minimum.defence == 0 && range.maximum.is_some_and(|power| power.defence == 0)
            })
        {
            Self::NoContact
        } else {
            Self::Unknown
        }
    }

    pub(crate) fn read(state: &GameState, id: FormationId) -> Option<Self> {
        supports(state, id).then(|| {
            if Self::held_reserve(state, id) {
                Self::HeldReserve
            } else {
                state.strength_report(id).map_or(Self::Unknown, |report| {
                    if report.is_stale_at(state.clock().elapsed().value()) {
                        Self::Stale
                    } else {
                        Self::new(state, id, report.attack_ratio_bp(), &report.enemy)
                    }
                })
            }
        })
    }

    fn held_reserve(state: &GameState, id: FormationId) -> bool {
        state.reserve_formation(id).is_some_and(|reserve| {
            use ech_sim::ReserveFormationState::{Coherent, Staging};
            matches!(reserve.state, Staging | Coherent) && reserve.committed.is_empty()
        })
    }

    pub(crate) fn label(self) -> String {
        match self {
            Self::Estimate(bp) => {
                let hundredths = bp.saturating_add(50) / 100;
                format!("{}.{:02}×", hundredths / 100, hundredths % 100)
            }
            Self::NoContact => "no contact".into(),
            Self::Unknown => "unknown".into(),
            Self::Stale => "stale".into(),
            Self::HeldReserve => "Held reserve".into(),
        }
    }

    pub(crate) fn caption(self) -> String {
        match self {
            Self::HeldReserve => "Held command reserve".into(),
            _ => format!("Force ratio {}", self.label()),
        }
    }

    pub(crate) fn compact_caption(self) -> String {
        match self {
            Self::HeldReserve => self.label(),
            _ => format!("Ratio {}", self.label()),
        }
    }
}

pub(crate) fn confidence(enemy: &EnemyStrength) -> &'static str {
    match enemy.confidence() {
        StrengthConfidence::Unknown => "unknown",
        StrengthConfidence::Partial => "partial local observation",
        StrengthConfidence::Local => "local observation",
    }
}

pub(crate) fn defence_range(range: Option<StrengthRange>) -> String {
    let Some(range) = range else {
        return "unknown".into();
    };
    let low = range.minimum.defence;
    match range.maximum.map(|power| power.defence) {
        Some(high) if low == high => low.to_string(),
        Some(high) => format!("{low}–{high}"),
        None if low > 0 => format!("at least {low}"),
        None => "unknown".into(),
    }
}
