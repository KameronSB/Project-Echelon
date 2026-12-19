//! Developer starts are ordinary Free Play sessions. Keep the CLI and browser
//! on the same opening commands, host grants and stopping ticks.
use super::{BrowserMenu, ScenarioCatalogue, ScenarioGroup};
use crate::session::{Action, Scenario};
use ech_sim::{FactionId, FrontageDemo, MarchReview, StrengthReview};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Opening {
    Manual(FrontageDemo),
    Observe(FactionId),
    Counterattack,
    Adaptive(FactionId),
    Strength(StrengthReview),
    March(MarchReview),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Review {
    pub key: &'static str,
    pub title: &'static str,
    pub tick: u64,
    pub opening: Opening,
}

impl Review {
    const fn new(key: &'static str, title: &'static str, tick: u64, opening: Opening) -> Self {
        Self {
            key,
            title,
            tick,
            opening,
        }
    }

    const fn march(key: &'static str, title: &'static str, review: MarchReview) -> Self {
        Self::new(key, title, review.tick(), Opening::March(review))
    }

    const fn strength(key: &'static str, title: &'static str, review: StrengthReview) -> Self {
        Self::new(key, title, review.tick(), Opening::Strength(review))
    }

    pub fn human(self) -> FactionId {
        match self.opening {
            Opening::Observe(side) | Opening::Adaptive(side) => side,
            _ => FactionId::SideA,
        }
    }

    pub fn against_ai(self) -> bool {
        matches!(
            self.opening,
            Opening::Observe(_) | Opening::Counterattack | Opening::Adaptive(_)
        )
    }

    pub fn legacy_opponent(self) -> bool {
        matches!(self.opening, Opening::Observe(_) | Opening::Counterattack)
    }

    pub fn from_launch(key: &str, player: FactionId, ai: bool) -> Result<Self, String> {
        REVIEWS.iter().copied().find(|r| r.key == key && r.human() == player && r.against_ai() == ai)
            .ok_or_else(|| format!("Unknown Free Play review or incompatible country and opponent for '{key}'. See Developer / Legacy → Gameplay review for supported starts."))
    }
}

use FrontageDemo::{
    Breakthrough, ContestLink, Disconnected, Milan, Recovery, ReducePocket, Reduction, Rejoin,
};
use Opening::{Adaptive, Counterattack, Manual, Observe};

pub(crate) const REVIEWS: &[Review] = &[
    Review::march(
        "march-single",
        "Select the HQ alone",
        MarchReview::PhysicalHeadquarters,
    ),
    Review::march(
        "march-direct",
        "Move a Division",
        MarchReview::DirectDivision,
    ),
    Review::march(
        "march-brigade",
        "Move a Brigade",
        MarchReview::DirectBrigade,
    ),
    Review::march(
        "march-regiment",
        "Move a Regiment",
        MarchReview::DirectRegiment,
    ),
    Review::march(
        "march-organic",
        "Regiment without HQ",
        MarchReview::OrganicRegiment,
    ),
    Review::march("march-repeat", "Redirect or queue", MarchReview::Repeat),
    Review::march(
        "march-release",
        "Leave duty and assemble",
        MarchReview::ReleaseFront,
    ),
    Review::march(
        "march-join",
        "Ctrl-right a Corps sector",
        MarchReview::JoinSector,
    ),
    Review::march("march-army-move", "Move an Army", MarchReview::ArmyMarch),
    Review::march(
        "march-advance",
        "Capture and hold",
        MarchReview::LocalAdvance,
    ),
    Review::march(
        "march-army",
        "Assign through Army",
        MarchReview::ArmyAllocation,
    ),
    Review::march(
        "march-corps",
        "Transfer or unassign",
        MarchReview::ChangeCorps,
    ),
    Review::march(
        "march-pending",
        "Pending withdrawal",
        MarchReview::PendingHandoff,
    ),
    Review::march("march", "Intact Division", MarchReview::Intact),
    Review::march("march-terrain", "Mountain approach", MarchReview::Obstacle),
    Review::march("march-full", "Full HQ destination", MarchReview::Congestion),
    Review::march("march-duty", "Protected Battalion", MarchReview::Protected),
    Review::march("march-split", "Split arrival", MarchReview::Split),
    Review::march("march-partial", "Partial assembly", MarchReview::Partial),
    Review::march("march-override", "Manual override", MarchReview::Override),
    Review::march(
        "march-transfer",
        "After Corps transfer",
        MarchReview::Transfer,
    ),
    Review::march("march-load", "Reload mid-march", MarchReview::Reload),
    Review::march("march-two", "Two Divisions", MarchReview::Two),
    Review::march(
        "march-hq",
        "HQs follow the front",
        MarchReview::Headquarters,
    ),
    Review::strength("weak", "Understrength defence", StrengthReview::Defence),
    Review::strength("local", "Local advantage", StrengthReview::Local),
    Review::strength(
        "reinforce",
        "Reinforcement and recovery",
        StrengthReview::Recovery,
    ),
    Review::strength(
        "advantage",
        "Major offensive eligibility",
        StrengthReview::Advantage,
    ),
    Review::strength(
        "contact",
        "Estimates change on contact",
        StrengthReview::Contact,
    ),
    Review::strength("reserve", "Held command reserve", StrengthReview::Reserve),
    Review::new("contain", "Assign the first pocket", 102, Manual(Milan)),
    Review::new("reduce", "3rd Division · reduce", 102, Manual(ReducePocket)),
    Review::new("reconnect", "Contest the link", 102, Manual(ContestLink)),
    Review::new(
        "sectors",
        "Detached northern front",
        191,
        Manual(Disconnected),
    ),
    Review::new("recover", "Milan · approach revised", 384, Manual(Recovery)),
    Review::new(
        "dual",
        "Two pockets · two commands",
        89,
        Manual(FrontageDemo::DualPockets),
    ),
    Review::new("milan", "Milan · first split", 102, Manual(Milan)),
    Review::new("continued", "Two pockets", 192, Manual(Milan)),
    Review::new("stalled", "Stalled advance", 384, Manual(Milan)),
    Review::new("relief", "3rd Division sent in", 102, Manual(Reduction)),
    Review::new("reduction", "First pocket cleared", 175, Manual(Reduction)),
    Review::new("rejoin", "B tries to reconnect", 102, Manual(Rejoin)),
    Review::new("merged", "Link restored", 197, Manual(Rejoin)),
    Review::new("approach", "Approach warning", 130, Manual(Breakthrough)),
    Review::new("breakthrough", "Breakthrough", 172, Manual(Breakthrough)),
    Review::new(
        "adaptive",
        "B assigns containment · play A",
        79,
        Adaptive(FactionId::SideA),
    ),
    Review::new(
        "adaptive",
        "A assigns containment · play B",
        111,
        Adaptive(FactionId::SideB),
    ),
    Review::new(
        "coordination",
        "B leads · play A",
        295,
        Observe(FactionId::SideA),
    ),
    Review::new(
        "coordination",
        "A leads · play B",
        295,
        Observe(FactionId::SideB),
    ),
    Review::new("choice", "A waits", 226, Observe(FactionId::SideA)),
    Review::new("counter", "A counterattacks", 226, Counterattack),
    Review::new("recapture", "B loses ground", 258, Counterattack),
];

pub(super) fn menu(catalogue: &ScenarioCatalogue) -> BrowserMenu {
    let mut details = vec!["Choose a paused Free Play opening. Review orders, then Resume to play. You control A unless marked otherwise.".into()];
    if let Some(Err(reason)) = catalogue
        .0
        .iter()
        .find(|e| e.definition.scenario == Scenario::ItalyFreePlay)
        .map(|e| &e.availability)
    {
        details.push(format!(
            "Map unavailable. {reason}. See docs/northern-italy-v3-package.md."
        ));
    }
    let mut buttons = REVIEWS
        .iter()
        .map(|&review| {
            (
                format!("{}   ·   tick {}", review.title, review.tick),
                Action::Review(review),
            )
        })
        .collect::<Vec<_>>();
    buttons.push((
        "Back to Developer / Legacy".into(),
        Action::Group(ScenarioGroup::DeveloperLegacy),
    ));
    buttons.push((
        "Back to Northern Italy".into(),
        Action::Group(ScenarioGroup::NorthernItaly),
    ));
    BrowserMenu {
        title: ScenarioGroup::Review.label(),
        details,
        buttons,
    }
}
