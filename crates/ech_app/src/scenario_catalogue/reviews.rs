//! Developer starts are ordinary Free Play sessions. Keep the CLI and browser
//! on the same opening commands, host grants and stopping ticks.
use super::{BrowserMenu, ScenarioBrowser, ScenarioCatalogue, ScenarioGroup};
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
    Roles(ech_sim::RoleReview),
    Fire(ech_sim::FireReview),
    Industry(ech_sim::EquipmentReview),
    Support(ech_sim::SupportReview),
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

    const fn industry(
        key: &'static str,
        title: &'static str,
        review: ech_sim::EquipmentReview,
    ) -> Self {
        Self::new(key, title, review.tick(), Opening::Industry(review))
    }
    const fn support(
        key: &'static str,
        title: &'static str,
        review: ech_sim::SupportReview,
    ) -> Self {
        Self::new(key, title, review.tick(), Opening::Support(review))
    }

    const fn fire(key: &'static str, title: &'static str, review: ech_sim::FireReview) -> Self {
        Self::new(key, title, review.tick(), Opening::Fire(review))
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
            Opening::Industry(_)
                if matches!(
                    self.key,
                    "ux-country-b" | "design-v2-roles" | "design-v2-size"
                ) =>
            {
                FactionId::SideB
            }
            _ => FactionId::SideA,
        }
    }

    pub fn against_ai(self) -> bool {
        matches!(
            self.opening,
            Opening::Observe(_)
                | Opening::Counterattack
                | Opening::Adaptive(_)
                | Opening::Fire(ech_sim::FireReview::Ai)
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
    Review::industry(
        "design-v2-three",
        "Three combat columns",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-five",
        "Expand Division HQ",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-limit",
        "Five support elements",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-roles",
        "Organic roles",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-standalone",
        "From Battalion to Brigade",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-reinforce",
        "Reinforce a Regiment",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-nested",
        "Inside a Brigade",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-artillery",
        "A Division with 25 artillery Battalions",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-mortars",
        "Distributed heavy mortars",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-size",
        "Support sizes",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-live",
        "Design while troops march",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "design-v2-legacy",
        "Review a legacy template",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-production",
        "Open Production from the top bar",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-factories",
        "Visually allocate factories",
        ech_sim::EquipmentReview::Factories,
    ),
    Review::industry(
        "ux-switch",
        "Switch equipment",
        ech_sim::EquipmentReview::Switch,
    ),
    Review::industry(
        "ux-shortage",
        "Inspect shortages",
        ech_sim::EquipmentReview::Steel,
    ),
    Review::industry(
        "ux-library",
        "Open the template library without F2",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-infantry",
        "Create an infantry Division",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-guns",
        "Create a 25-Battalion artillery Division",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-support",
        "Configure support companies",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-brigade",
        "Expand a Brigade hierarchy",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-reload",
        "Save, duplicate and reload",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-orders",
        "Return to the map and issue orders",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "ux-country-b",
        "Run production for Country B",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "industry-line",
        "Create production line",
        ech_sim::EquipmentReview::Line,
    ),
    Review::industry(
        "industry-factories",
        "Allocate factories",
        ech_sim::EquipmentReview::Factories,
    ),
    Review::industry(
        "industry-switch",
        "Efficiency growth and switching",
        ech_sim::EquipmentReview::Switch,
    ),
    Review::industry(
        "industry-steel",
        "Resource shortage",
        ech_sim::EquipmentReview::Steel,
    ),
    Review::industry(
        "industry-guns",
        "Replace artillery guns",
        ech_sim::EquipmentReview::Guns,
    ),
    Review::industry(
        "industry-infantry",
        "Reinforce under-equipped infantry",
        ech_sim::EquipmentReview::Infantry,
    ),
    Review::industry(
        "industry-army",
        "Prioritise one Army",
        ech_sim::EquipmentReview::Army,
    ),
    Review::industry(
        "industry-company",
        "Regimental support equipment",
        ech_sim::EquipmentReview::Company,
    ),
    Review::industry(
        "industry-ai",
        "AI production",
        ech_sim::EquipmentReview::Opponent,
    ),
    Review::industry(
        "industry-reload",
        "Save and reload",
        ech_sim::EquipmentReview::Reload,
    ),
    Review::support(
        "design-regiment",
        "Create Infantry Regiment",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "design-division",
        "Design mixed Division",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "design-guns",
        "Create 25-Battalion artillery Division",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "design-compare",
        "Compare standard and reinforced Regiments",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "design-allocation",
        "Configure support allocation",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "design-brigade",
        "Design Brigade hierarchy",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "design-reload",
        "Save, duplicate and reload a template",
        ech_sim::SupportReview::Division,
    ),
    Review::fire(
        "design-fire",
        "Artillery support selection",
        ech_sim::FireReview::Compare,
    ),
    Review::fire(
        "design-halt",
        "Cancel active attack",
        ech_sim::FireReview::Compare,
    ),
    Review::fire(
        "design-marker",
        "Inspect battle marker",
        ech_sim::FireReview::Compare,
    ),
    Review::support(
        "support-armour",
        "Infantry versus armour",
        ech_sim::SupportReview::Armour,
    ),
    Review::support(
        "support-at",
        "Anti-tank support comparison",
        ech_sim::SupportReview::AntiTank,
    ),
    Review::support(
        "support-loan",
        "Independent specialist attachment",
        ech_sim::SupportReview::Attachment,
    ),
    Review::support(
        "support-crossing",
        "Engineer terrain comparison",
        ech_sim::SupportReview::Crossing,
    ),
    Review::support(
        "support-defence",
        "Defensive preparation",
        ech_sim::SupportReview::Defence,
    ),
    Review::support(
        "support-aa",
        "Anti-air capability inspection",
        ech_sim::SupportReview::AntiAir,
    ),
    Review::support(
        "support-division",
        "Mixed support Division",
        ech_sim::SupportReview::Division,
    ),
    Review::support(
        "support-transport",
        "Strategic redeployment of support forces",
        ech_sim::SupportReview::Transport,
    ),
    Review::support(
        "support-reload",
        "Save and reload",
        ech_sim::SupportReview::Reload,
    ),
    Review::fire(
        "fire-organisation",
        "Battalion organisation",
        ech_sim::FireReview::Organisation,
    ),
    Review::fire(
        "fire-compare",
        "Infantry with and without support",
        ech_sim::FireReview::Compare,
    ),
    Review::fire(
        "fire-classes",
        "Four artillery classes",
        ech_sim::FireReview::Classes,
    ),
    Review::fire("fire-range", "Geographic range", ech_sim::FireReview::Range),
    Review::fire(
        "fire-regiment",
        "Divisional artillery Regiment",
        ech_sim::FireReview::Regiment,
    ),
    Review::fire(
        "fire-reserve",
        "Army artillery reserve",
        ech_sim::FireReview::Reserve,
    ),
    Review::fire(
        "fire-ammo",
        "Ammunition exhaustion",
        ech_sim::FireReview::Ammo,
    ),
    Review::fire(
        "fire-heavy",
        "Heavy artillery redeployment",
        ech_sim::FireReview::Heavy,
    ),
    Review::fire(
        "fire-ai",
        "AI artillery allocation",
        ech_sim::FireReview::Ai,
    ),
    Review::fire(
        "fire-reload",
        "Save and reload",
        ech_sim::FireReview::Reload,
    ),
    Review::new(
        "roles-mobility",
        "Infantry versus motorised mobility",
        80,
        Opening::Roles(ech_sim::RoleReview::Mobility),
    ),
    Review::new(
        "roles-terrain",
        "Difficult terrain",
        0,
        Opening::Roles(ech_sim::RoleReview::Terrain),
    ),
    Review::new(
        "roles-recon",
        "Recon force assessment",
        52,
        Opening::Roles(ech_sim::RoleReview::Recon),
    ),
    Review::new(
        "roles-armour",
        "Light armour combat",
        80,
        Opening::Roles(ech_sim::RoleReview::Armour),
    ),
    Review::new(
        "roles-division",
        "Mixed Division movement",
        0,
        Opening::Roles(ech_sim::RoleReview::Division),
    ),
    Review::new(
        "roles-loan",
        "Attach and return reconnaissance",
        0,
        Opening::Roles(ech_sim::RoleReview::Loan),
    ),
    Review::new(
        "roles-transport",
        "Mixed strategic redeployment",
        0,
        Opening::Roles(ech_sim::RoleReview::Transport),
    ),
    Review::new(
        "roles-transfer",
        "Transfer last Corps and disband empty Army",
        0,
        Opening::Roles(ech_sim::RoleReview::Transfer),
    ),
    Review::march(
        "redeploy-compare",
        "March versus redeploy",
        MarchReview::TransportComparison,
    ),
    Review::march(
        "redeploy-division",
        "Redeploy a Division",
        MarchReview::DirectDivision,
    ),
    Review::march("redeploy-army", "Redeploy an Army", MarchReview::ArmyMarch),
    Review::march(
        "redeploy-front",
        "Leave frontline and redeploy",
        MarchReview::V12Piacenza,
    ),
    Review::march(
        "redeploy-redirect",
        "Redirect while travelling",
        MarchReview::DirectDivision,
    ),
    Review::march(
        "redeploy-interrupt",
        "Interrupted journey",
        MarchReview::TransportInterception,
    ),
    Review::march(
        "redeploy-recover",
        "Recover combat readiness",
        MarchReview::DirectDivision,
    ),
    Review::march(
        "redeploy-group",
        "Redeploy a battle group",
        MarchReview::TransportGroup,
    ),
    Review::march(
        "v12-vacant",
        "Take a vacant border cell",
        MarchReview::V12Vacant,
    ),
    Review::march(
        "v12-defended",
        "Win a defended point",
        MarchReview::V12Defended,
    ),
    Review::march(
        "v12-piacenza",
        "Attack while assigned to Corps 2",
        MarchReview::V12Piacenza,
    ),
    Review::march(
        "v12-broad",
        "Advance across several lanes",
        MarchReview::V12Broad,
    ),
    Review::march(
        "v12-penetrate",
        "Concentrate and guard the flanks",
        MarchReview::V12Penetrate,
    ),
    Review::march(
        "v12-review",
        "Attack outside the assigned sector",
        MarchReview::V12Review,
    ),
    Review::march(
        "v12-loan",
        "Lend Battalions and return them (Auto, stacks and Parent)",
        MarchReview::V12Loan,
    ),
    Review::march(
        "v12-transfer",
        "Transfer a marching Division",
        MarchReview::V12Transfer,
    ),
    Review::march(
        "tactical-live",
        "Form a Corps during two marches",
        MarchReview::TacticalLive,
    ),
    Review::march(
        "tactical-border",
        "Draw a continuous or partial front",
        MarchReview::TacticalBorder,
    ),
    Review::march(
        "tactical-group",
        "Form an Army Group and transfer",
        MarchReview::TacticalGroup,
    ),
    Review::march(
        "tactical-piacenza",
        "Inspect the Piacenza reserves",
        MarchReview::TacticalPiacenza,
    ),
    Review::march(
        "tactical-advance",
        "Advance beyond immediate contact",
        MarchReview::TacticalAdvance,
    ),
    Review::march(
        "tactical-regiment",
        "Order a Regiment forward",
        MarchReview::TacticalRegiment,
    ),
    Review::march(
        "tactical-brigade",
        "Inspect a Brigade approach",
        MarchReview::TacticalBrigade,
    ),
    Review::march(
        "tactical-contact",
        "Intervene during combat",
        MarchReview::TacticalContact,
    ),
    Review::march(
        "tactical-army",
        "Form an Army over active Corps",
        MarchReview::ActiveCorps,
    ),
    Review::march(
        "tactical-depth",
        "Inspect the 2nd Division",
        MarchReview::SecondDivision,
    ),
    Review::march(
        "ux-hold-front",
        "Deploy after assembly",
        MarchReview::HoldFront,
    ),
    Review::march(
        "ux-active-transfer",
        "Transfer during a march",
        MarchReview::ActiveTransfer,
    ),
    Review::march(
        "ux-held-transfer",
        "Transfer after arrival",
        MarchReview::HeldTransfer,
    ),
    Review::march("ux-idle-army", "Move an idle Army", MarchReview::IdleArmy),
    Review::march(
        "ux-multi",
        "Move independent Divisions together",
        MarchReview::MultiRoot,
    ),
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
        "Pending shared march handoff",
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Category {
    Essential,
    Doctrine,
    ProductionUx,
    Industry,
    Designer,
    Support,
    Fire,
    Roles,
    Redeployment,
    Tactical12,
    Tactical11,
    Tactical,
    CommandUx,
    Movement,
    OperationalV3,
    OperationalV31,
    OperationalV2,
    BattleGroups,
}

impl Category {
    pub(crate) const ALL: [Self; 18] = [
        Self::Essential,
        Self::Doctrine,
        Self::ProductionUx,
        Self::Industry,
        Self::Designer,
        Self::Support,
        Self::Fire,
        Self::Roles,
        Self::Redeployment,
        Self::Tactical12,
        Self::Tactical11,
        Self::Tactical,
        Self::CommandUx,
        Self::Movement,
        Self::OperationalV3,
        Self::OperationalV31,
        Self::OperationalV2,
        Self::BattleGroups,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Essential => "Essential tests",
            Self::Doctrine => "Formation Designer V2",
            Self::ProductionUx => "Production and Formation UX V1.1",
            Self::Industry => "Equipment and Production V1",
            Self::Designer => "Formation Designer V1",
            Self::Support => "Combat Support V2",
            Self::Fire => "Artillery and Fire Support V1",
            Self::Roles => "Specialised Battalion Roles V1",
            Self::Redeployment => "Strategic Redeployment V1",
            Self::Tactical12 => "Tactical Formation AI V1.2",
            Self::Tactical11 => "Tactical Formation AI V1.1",
            Self::Tactical => "Tactical Formation AI V1",
            Self::CommandUx => "Command UX V1.1",
            Self::Movement => "Formation Movement",
            Self::OperationalV3 => "Operational AI V3",
            Self::OperationalV31 => "Operational AI V3.1",
            Self::OperationalV2 => "Operational AI V2 / V2.1",
            Self::BattleGroups => "Battle groups",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Guide {
    pub(crate) category: Category,
    pub(crate) milestone: &'static str,
    pub(crate) start: &'static str,
    pub(crate) controls: &'static str,
    pub(crate) expected: &'static str,
    pub(crate) minutes: u8,
}

impl Review {
    pub(crate) fn guide(self) -> Guide {
        use Category::*;
        let (category, milestone, start, controls, expected, minutes) = match self.key {
            "design-v2-three" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Start a Division. Add three direct Battalions with +.",
                "Each reports to Division HQ. The fourth column is locked.",
                3,
            ),
            "design-v2-five" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Use a support slot for Expanded HQ. Fill five combat columns.",
                "One staff establishment unlocks two more columns.",
                3,
            ),
            "design-v2-limit" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Combine specialist Battalions and central support in a Division.",
                "Staff and specialists share the five-slot limit.",
                3,
            ),
            "design-v2-roles" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Build Country B's Infantry Regiment. Inspect the next slot.",
                "Infantry remains eligible. Armour belongs in another column.",
                3,
            ),
            "design-v2-standalone" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Save a direct Battalion. Form a Regiment, then upgrade it.",
                "Three reviewed versions have distinct HQ costs.",
                3,
            ),
            "design-v2-reinforce" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Save three Battalions. Duplicate and fund an expanded HQ.",
                "The reinforced copy has four Battalions. Compare the original.",
                3,
            ),
            "design-v2-nested" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Expand a Brigade and form two Regiments of two.",
                "All four headquarters and every Battalion are counted once.",
                3,
            ),
            "design-v2-artillery" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Expand HQ. Repeat a five-Battalion Brigade four times.",
                "Five Brigades require 300 light guns. No units are raised.",
                3,
            ),
            "design-v2-mortars" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Compare sharing one company with buying one platoon per Battalion.",
                "Changing recipient count changes the platoon bill.",
                3,
            ),
            "design-v2-size" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Size a medical establishment for Country B.",
                "The projected total changes. No hospital counter is deployed.",
                3,
            ),
            "design-v2-live" => (
                Doctrine,
                Doctrine.label(),
                "A paused Free Play session is ready.",
                "Move the editor, run time and give F110 an order outside it.",
                "The same draft and the Division's march survive.",
                3,
            ),
            "design-v2-legacy" => (
                Doctrine,
                Doctrine.label(),
                "A saved V1 Regiment has five Battalions.",
                "Inspect the V1 Regiment. Review its Brigade proposal and save V2.",
                "Version one retains every original slot. Deployed troops are unchanged.",
                3,
            ),
            "ux-production" => (
                ProductionUx,
                ProductionUx.label(),
                "Four factories make supplies.",
                "Click Production, then create an infantry equipment line.",
                "The line starts with zero factories.",
                2,
            ),
            "ux-factories" => (
                ProductionUx,
                ProductionUx.label(),
                "One idle line waits for factories.",
                "Click the third supply icon and first infantry icon. Run two hours.",
                "One factory produces kits while three keep making supplies.",
                2,
            ),
            "ux-switch" => (
                ProductionUx,
                ProductionUx.label(),
                "The infantry line is about to complete a kit.",
                "Run two hours, view Switch and choose Light artillery.",
                "The factory stays assigned and completed kits stay in stock.",
                2,
            ),
            "ux-shortage" => (
                ProductionUx,
                ProductionUx.label(),
                "Two artillery factories need steel.",
                "Run one hour and inspect Production.",
                "Both factories report a steel shortage and no output.",
                2,
            ),
            "ux-library" => (
                ProductionUx,
                ProductionUx.label(),
                "Your country has an empty library.",
                "Click Templates on the strategic strip.",
                "Regiment, Brigade and Division are available.",
                2,
            ),
            "ux-infantry" => (
                ProductionUx,
                ProductionUx.label(),
                "A blank library is ready.",
                "Add a Regiment under a Division, add three Infantry Battalions and save.",
                "The quote covers three Battalions and both headquarters.",
                2,
            ),
            "ux-guns" => (
                ProductionUx,
                ProductionUx.label(),
                "Plan a large specialist formation.",
                "Expand Division HQ and repeat one five-Battalion artillery Brigade four times.",
                "Five full columns require 300 guns.",
                2,
            ),
            "ux-support" => (
                ProductionUx,
                ProductionUx.label(),
                "Build a Regiment with three Infantry Battalions.",
                "Add an anti-tank company, distribute its equipment and save.",
                "One 120-person company serves the three Battalions.",
                2,
            ),
            "ux-brigade" => (
                ProductionUx,
                ProductionUx.label(),
                "Start with a Division headquarters.",
                "Expand a Brigade and create two motorised Regiments inside it.",
                "Four headquarters belong to a single design.",
                2,
            ),
            "ux-reload" => (
                ProductionUx,
                ProductionUx.label(),
                "The template library is empty.",
                "Create and duplicate a Regiment, then save and reload the game.",
                "Both designs survive with matching costs.",
                2,
            ),
            "ux-orders" => (
                ProductionUx,
                ProductionUx.label(),
                "F110 is selected and the clock is paused.",
                "Open and close Production. Right-click the marked destination.",
                "The selected Division receives a movement order.",
                2,
            ),
            "ux-country-b" => (
                ProductionUx,
                ProductionUx.label(),
                "Country B has four supply factories.",
                "Create an infantry line, release one supply factory and assign it.",
                "B has three supply factories and one infantry factory. A stays unchanged.",
                2,
            ),
            "industry-line" => (
                Industry,
                Industry.label(),
                "All four factories supply the Army.",
                "Open Production, choose New line and pick infantry equipment.",
                "The new line waits for an available factory.",
                2,
            ),
            "industry-factories" => (
                Industry,
                Industry.label(),
                "An infantry line has no factories.",
                "Release one supply factory, add it to the line and run for two hours.",
                "The first finished kit reaches the national stockpile.",
                2,
            ),
            "industry-switch" => (
                Industry,
                Industry.label(),
                "One factory produces infantry equipment.",
                "Run for two hours. Switch the line to light artillery.",
                "Efficiency falls to 25%. Completed kits stay in stock.",
                2,
            ),
            "industry-steel" => (
                Industry,
                Industry.label(),
                "Two artillery factories have no steel.",
                "Run for one hour and inspect Production.",
                "Both factories are short of steel. No guns are made.",
                2,
            ),
            "industry-guns" => (
                Industry,
                Industry.label(),
                "One light gun is missing and one is damaged.",
                "Inspect Equipment, then run four hours.",
                "All twelve are held. Only eleven are operational.",
                2,
            ),
            "industry-infantry" => (
                Industry,
                Industry.label(),
                "A Battalion lacks twelve kits. Eight are in stock.",
                "Inspect Equipment, then run four hours.",
                "The reserve and four new kits fill the gap.",
                2,
            ),
            "industry-army" => (
                Industry,
                Industry.label(),
                "Two Armies lack twelve kits each. Eight are in stock.",
                "Inspect Equipment, choose High for the selected Army and run one hour.",
                "The selected Army gets eight. The other still needs twelve.",
                2,
            ),
            "industry-company" => (
                Industry,
                Industry.label(),
                "A distributed anti-tank company is missing two guns.",
                "Inspect the Regiment and run one hour.",
                "The three Battalions hold four guns each. HQ keeps the radios.",
                2,
            ),
            "industry-ai" => (
                Industry,
                Industry.label(),
                "You have taken over A after two national reviews.",
                "Inspect the AI line and its result, then run another hour.",
                "The retained infantry line continues to equip A.",
                2,
            ),
            "industry-reload" => (
                Industry,
                Industry.label(),
                "One hour of work is already in the line.",
                "Check progress, save, load the same file and run one hour.",
                "The first kit finishes using the saved 25 points.",
                2,
            ),
            "design-regiment" => (
                Designer,
                Designer.label(),
                "Begin with an empty country library.",
                "Open Designer, choose Regiment, add three Infantry Battalions and save.",
                "The new version includes its HQ. No units are raised.",
                2,
            ),
            "design-division" => (
                Designer,
                Designer.label(),
                "Start with the current deployed force.",
                "Put infantry and armour in a Regiment. Return to the Division and add direct artillery.",
                "One Regiment, one direct artillery Battalion and two HQs.",
                2,
            ),
            "design-guns" => (
                Designer,
                Designer.label(),
                "Explore a specialised design.",
                "Expand HQ. Build a Brigade of five light artillery Battalions and repeat it four times.",
                "Five Brigades, 25 Battalions and 300 guns. Read the warnings.",
                4,
            ),
            "design-compare" => (
                Designer,
                Designer.label(),
                "Begin with a three-Battalion Regiment.",
                "Save the original, duplicate it and add a mortar company to the copy.",
                "The comparison shows the cost of 128 additional personnel and 12 mortars.",
                2,
            ),
            "design-allocation" => (
                Designer,
                Designer.label(),
                "Try one company across three Battalions.",
                "Add an anti-tank company. Change Central to Distributed and review the shares.",
                "Twelve guns and 120 people in all. Each Battalion receives four guns.",
                2,
            ),
            "design-brigade" => (
                Designer,
                Designer.label(),
                "Build a Brigade inside a Division.",
                "Add two motorised Regiments with two Battalions each. Save the design.",
                "Three command levels, each with a separate HQ bill.",
                2,
            ),
            "design-reload" => (
                Designer,
                Designer.label(),
                "Use two designs in one saved session.",
                "Save a Regiment and its copy. Close Designer, save the game, load it and open the copy.",
                "Both IDs, costs and original slots survive the reload.",
                4,
            ),
            "design-fire" => (
                Designer,
                Designer.label(),
                "A battle at (1, 2) is beyond adjacent range. U1061 is holding fire.",
                "Select U1061, choose Auto and right-click the gold battle marker. Resume time.",
                "The guns fire on the selected battle without marching or joining close combat.",
                2,
            ),
            "design-halt" => (
                Designer,
                Designer.label(),
                "U1001 is attacking from (0, 2).",
                "Select U1001, choose Halt and run past the next exchange.",
                "U1001 stays at its origin under manual orders. Resume plan releases the hold.",
                2,
            ),
            "design-marker" => (
                Designer,
                Designer.label(),
                "U1001 is attacking an occupied hex.",
                "Left-click the battle marker above (1, 2).",
                "The inspector opens the same battle without changing the attack.",
                2,
            ),
            "support-armour" => (
                Support,
                Support.label(),
                "Infantry U1001 faces light armour U2004 on the border.",
                "Select U1001, right-click (1, 2) and press Space.",
                "Only the Regiment's two organic anti-tank points reduce the counterattack.",
                3,
            ),
            "support-at" => (
                Support,
                Support.label(),
                "The first pulse used the Regiment's own anti-tank weapons.",
                "Select U1081 at (0, 3), choose Resume plan and press Space.",
                "U1081 joins the next exchange, raising the reduction from two to seven.",
                3,
            ),
            "support-loan" => (
                Support,
                Support.label(),
                "Heavy anti-tank U1085 starts under independent Regiment F186.",
                "Ctrl-right-click the Division HQ with U1085, confirm the loan, then dissolve it.",
                "The same 45 guns return to the independent Regiment.",
                3,
            ),
            "support-crossing" => (
                Support,
                Support.label(),
                "Two infantry Battalions have orders to cross the same class of river.",
                "Press Space. Watch the approaches to (-1, -15).",
                "U1001 crosses in 12 ticks with engineers. U1007 takes 18 ticks.",
                3,
            ),
            "support-defence" => (
                Support,
                Support.label(),
                "Light armour is attacking infantry at (0, 2).",
                "Select engineers U1083, then press Space.",
                "A ready adjacent team provides four defence points.",
                3,
            ),
            "support-aa" => (
                Support,
                Support.label(),
                "Inspect the equipment of two anti-air Battalions.",
                "Select U1082 and U1086 in turn. Compare their available ratings.",
                "Air defence is a reserved capability. No air combat takes place.",
                3,
            ),
            "support-division" => (
                Support,
                Support.label(),
                "F110 has infantry, artillery and local specialists.",
                "Select its support HQ, light AT, engineers and a light artillery Battalion.",
                "All three capabilities report through the same Division.",
                3,
            ),
            "support-transport" => (
                Support,
                Support.label(),
                "Heavy anti-tank U1085 starts at (0, 0).",
                "Select U1085, press B, right-click (-7, 6) and press Space.",
                "Deployment follows unloading. The same 45 weapons arrive under manual control.",
                3,
            ),
            "support-reload" => (
                Support,
                Support.label(),
                "Save a live battle after the first anti-tank duty.",
                "Save while paused, load that same file and resume with Space.",
                "At tick 168 U1081 completes its next duty in the same battle.",
                3,
            ),
            "fire-organisation" => (
                Fire,
                Fire.label(),
                "Inspect a light artillery Battalion in 1st Division.",
                "Select U1061, choose Hold fire and then Auto.",
                "Twelve guns in three batteries remain with their 600 personnel.",
                3,
            ),
            "fire-compare" => (
                Fire,
                Fire.label(),
                "U1001 has fought one pulse without artillery at (1, 2).",
                "Select U1061, choose Priority and press Space.",
                "The same battle receives attack support and U1061 spends ammunition.",
                3,
            ),
            "fire-classes" => (
                Fire,
                Fire.label(),
                "Two reserve classes complement the divisional guns.",
                "Click U1061, U1064, U1071 and U1072 in order. Choose Defend.",
                "Heavy reaches 23 km. Super-heavy reaches 18 km and needs longer to deploy.",
                3,
            ),
            "fire-range" => (
                Fire,
                Fire.label(),
                "Two light Battalions face the same target at (1, 2).",
                "Compare the amber outlines of U1062 and U1061, then choose Prepare.",
                "Only U1061 reaches the target. The range limit is 11,000 metres.",
                3,
            ),
            "fire-regiment" => (
                Fire,
                Fire.label(),
                "1st Division has an organic artillery Regiment at F170.",
                "Select HQ U1060, then medium U1064 and choose Prepare.",
                "Four Battalions contribute 48 guns. F110 remains the supporting command.",
                3,
            ),
            "fire-reserve" => (
                Fire,
                Fire.label(),
                "Independent F180 can lend a heavy Battalion to a Division.",
                "Click U1071, Ctrl-right-click U1090, confirm the loan and dissolve it.",
                "The heavy guns return to F180 without losing ammunition.",
                3,
            ),
            "fire-ammo" => (
                Fire,
                Fire.label(),
                "One light artillery Battalion has a short supply of ammunition.",
                "Select U1061 and press Space. Watch the ammunition count.",
                "Fire stops below the two-point cost. New deliveries can restore it.",
                3,
            ),
            "fire-heavy" => (
                Fire,
                Fire.label(),
                "Move a heavy Battalion without changing its command.",
                "Click U1071, press B, right-click (-7, 6) and press Space.",
                "Travel and unloading precede eight more ticks of deployment.",
                3,
            ),
            "fire-ai" => (
                Fire,
                Fire.label(),
                "Country B uses the Balanced national opponent in this exercise.",
                "Press Space. Follow the assignment of the independent B reserve.",
                "The opponent assigns its existing F280 to a Corps.",
                3,
            ),
            "fire-reload" => (
                Fire,
                Fire.label(),
                "U1061 is supporting an active battle. The clock is paused.",
                "Select U1061. Use Menu to save and load the same file, then resume.",
                "The exact saved commitment returns and spends ammunition on the next pulse.",
                3,
            ),
            "roles-mobility" => (
                Roles,
                Roles.label(),
                "Two Battalions face five plains edges. Infantry U1008 already has its order.",
                "While paused, click U1002 at (-2, -4), right-click (-1, -9) and press Space.",
                "Motorised infantry arrives after 20 ticks. Infantry takes 30.",
                3,
            ),
            "roles-terrain" => (
                Roles,
                Roles.label(),
                "Armoured cars U1005 are ordered across rough ground.",
                "Select cavalry U1003 at (-2, -3). Right-click (-2, 0) before pressing Space.",
                "Cavalry covers three edges in 29 ticks. Armoured cars take 64.",
                3,
            ),
            "roles-recon" => (
                Roles,
                Roles.label(),
                "The Army strength report has a local reconnaissance screen.",
                "Read the extra observed cells and confidence. Run until the observation updates.",
                "A fresh Army observation still includes screened ground. The estimate is local.",
                3,
            ),
            "roles-armour" => (
                Roles,
                Roles.label(),
                "Light armour U1004 faces infantry U2004 on the plain.",
                "Select U1004 at (0, 2), right-click the enemy at (1, 2) and press Space.",
                "Light armour fights and advances onto the objective.",
                3,
            ),
            "roles-division" => (
                Roles,
                Roles.label(),
                "1st Division has all six roles, nine Battalions and an HQ.",
                "Right-click (-7, 8) with 1st Division selected. Press Space to march.",
                "All ten counters reach their assigned positions at the mixed column pace.",
                3,
            ),
            "roles-loan" => (
                Roles,
                Roles.label(),
                "Motorised reconnaissance U1020 belongs to 2nd Division.",
                "Select U1020, Ctrl-right-click the HQ at (-5, -1) and confirm the loan to F110. Preview and confirm dissolution.",
                "The scout returns to 2nd Division. Each command counts it only while it reports there.",
                3,
            ),
            "roles-transport" => (
                Roles,
                Roles.label(),
                "1st Division has a common friendly destination.",
                "Choose Redeploy or press B. Right-click (-7, 6) and press Space.",
                "All nine Battalions and the HQ finish unloading at their assigned positions.",
                3,
            ),
            "roles-transfer" => (
                Roles,
                Roles.label(),
                "Army 1 has one Corps, F20050. That Corps is selected.",
                "Use Organise to transfer the Corps to Army 2 (F20051). Leave retention off.",
                "The Corps joins Army 2 intact. Army 1 and its empty HQ leave the active roster.",
                3,
            ),
            "redeploy-compare" => (
                Redeployment,
                Redeployment.label(),
                "U1008 has orders to march to (-7, 6). U1002 is also seven hexes away.",
                "Click U1002 at (-3, -1), press B and right-click (-7, 6) while paused. Press Space.",
                "U1002 arrives first with reduced organisation. Keep the clock running until U1008 joins it.",
                3,
            ),
            "redeploy-division" => (
                Redeployment,
                Redeployment.label(),
                "1st Division is selected with its HQ and nine Battalions.",
                "Choose Redeploy or B, right-click (-7, 6) and run the clock.",
                "The Division assembles on friendly ground and holds. A red cross marks a blocked approach.",
                3,
            ),
            "redeploy-army" => (
                Redeployment,
                Redeployment.label(),
                "An Army and its two Corps are selected through their Army HQ.",
                "Choose Redeploy, right-click (-7, 6) and press Space. Inspect both Corps.",
                "Each branch assembles near the target with its physical HQ. The Army keeps its chain of command.",
                3,
            ),
            "redeploy-front" => (
                Redeployment,
                Redeployment.label(),
                "3rd Division covers part of Corps 2's line under Army 1.",
                "Choose Redeploy and right-click (-7, 6). Resume and watch the gap in the line.",
                "Your order takes priority. The command still reports to Corps 2. Resume plan hands the members back.",
                3,
            ),
            "redeploy-redirect" => (
                Redeployment,
                Redeployment.label(),
                "1st Division is selected for a two-stage exercise.",
                "Redeploy to (-7, 6). Run until the first move, pause, then right-click (-5, -7) in Redeploy without Shift. Resume.",
                "The new order replaces the first from current positions. A rejected replacement leaves the old order intact.",
                3,
            ),
            "redeploy-interrupt" => (
                Redeployment,
                Redeployment.label(),
                "Country B has ordered U2004 into the vacant border hex (0, 2).",
                "While paused select U1002, choose Redeploy and right-click (0, 2). Press Space.",
                "The enemy takes the point. U1002 stops on friendly ground. Choose another friendly destination to continue.",
                3,
            ),
            "redeploy-recover" => (
                Redeployment,
                Redeployment.label(),
                "U1002 is available at (-3, -1).",
                "Select U1002, press B and right-click (-7, 6). Resume and leave it stationary after arrival.",
                "Organisation drops in transit and rises again after reassembly. Engagement or movement interrupts recovery.",
                3,
            ),
            "redeploy-group" => (
                Redeployment,
                Redeployment.label(),
                "1st Division has borrowed U1020 from 2nd Division.",
                "Choose Redeploy and right-click (-7, 6). Resume and inspect the loaned Battalion.",
                "U1020 travels with its host. The loan and original administrative parent survive the journey.",
                3,
            ),
            "v12-vacant" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "Independent Regiment 112 is selected. B controls the vacant cell (1, 0).",
                "Right-click (1, 0) in Select mode and resume. Inspect the Regiment's three Battalions.",
                "The manual order sends a Battalion onto (1, 0). Its colour changes to A on physical capture.",
                3,
            ),
            "v12-defended" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "A 1st Infantry Division is selected. B defends (1, 2).",
                "Right-click (1, 2), resume, then click the battle. Follow the Division until it takes or loses contact.",
                "The order is accepted. A fights for the point through normal combat and a surviving participant must occupy it to secure it.",
                3,
            ),
            "v12-piacenza" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "A 3rd Infantry Division (F140) is selected as a whole. Its nine Battalions hold part of Corps 2's sector for Army 1.",
                "Right-click (1, 1) and resume. Check the coverage gap left by the Division. Resume plan returns control to the Corps.",
                "The Army keeps its line. Manually ordered members of F140 advance and hold. The Corps cannot reclaim them during the order.",
                3,
            ),
            "v12-broad" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "A 1st Infantry Division is selected. The objective lies beyond a stretch of open front.",
                "Open Relocate, select Broad front and choose Plan formation march. Right-click (2, 5), approve the planned advance and resume.",
                "A broad order distributes effort over related edges. Observe distinct occupied gains, a reserve and the protected HQ.",
                3,
            ),
            "v12-penetrate" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "A 1st Infantry Division is ready to advance in the same area as the broad attack.",
                "Open Relocate, select Concentrated and choose Plan formation march. Right-click (2, 5), approve the planned advance and resume.",
                "The lead effort moves toward (2, 5). Neighbours secure its shoulders. Check actual positions and coverage while it advances.",
                3,
            ),
            "v12-review" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "F140 reports to Corps 2. The target (1, -4) faces a different Corps on Army 1's line.",
                "Right-click (1, -4). Check the manual order receipt, resume and inspect coverage on the previous sector.",
                "The Division may leave its assigned sector on a player order. Its parent and the existing line remain in place.",
                3,
            ),
            "v12-loan" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "A 2nd Infantry Division is selected. A 1st Infantry Division is the host. Guided play starts with Auto zoom, the shared HQ stack and Parent.",
                "Select 1020 at (-8, -2) and Ctrl-select 1021 at (-8, -1). Ctrl-right-click (-5, -1), choose F110 and confirm the loan. Choose Dissolve and confirm the return.",
                "The loan receipt changes effective command only. Check that both Battalions return to the 2nd Division and each keeps one counter.",
                3,
            ),
            "v12-transfer" => (
                Tactical12,
                "Tactical Formation AI V1.2",
                "The 1st Division in Corps 1 is marching toward (-7, 6). Corps 2 has two other Divisions.",
                "Right-click the Corps 2 portrait or Ctrl-right-click its HQ. Confirm the reporting change and resume.",
                "The transfer retains the march. Corps 2 gains nine Battalions and the selected Division finishes its original assembly.",
                3,
            ),
            "tactical-live" => (
                Tactical11,
                "Tactical Formation AI V1.1",
                "The independent 1st and 2nd Divisions are marching to separate assembly areas near (-7, 6).",
                "Open Independent, select 1st and Ctrl-click 2nd. Choose Form Corps, inspect the review and confirm. Resume and inspect both Divisions' marches.",
                "Existing Battalions and HQs keep their destinations and travel. One new Corps HQ appears with 18 reporting Battalions; both assembly holds remain on arrival.",
                3,
            ),
            "tactical-border" => (
                Tactical11,
                "Tactical Formation AI V1.1",
                "A new 18-Battalion Corps is selected, with the friendly contact near Piacenza in view.",
                "Choose Draw front in Freehand mode. Ctrl-click on the border between (0, -2) and (1, -2). Click Replace, drag a partial line rapidly from (0, -3) NE through (0, 0) E, adjust an endpoint and confirm.",
                "The proposed boundary is connected. The partial stroke follows the boundary without fragments; endpoints stay editable. Resume to see both Divisions deploy into their sectors.",
                3,
            ),
            "tactical-group" => (
                Tactical11,
                "Tactical Formation AI V1.1",
                "Two independent Armies are ready, the first with 18 Battalions and the second with 16.",
                "Open Independent. Select Army 1, choose Army Gp and confirm. Select Army 2 and right-click the Army Group portrait. Check Army 2's parent link, then use U to make it independent.",
                "One real Army Group HQ forms. Each Army retains its Corps, existing HQs and Battalion positions. U releases reporting, preserving Army 2's own hierarchy.",
                3,
            ),
            "tactical-piacenza" => (
                Tactical11,
                "Tactical Formation AI V1.1",
                "A 25-Battalion Corps defends four Piacenza frontage positions from (0, -3) through (0, 0) at tick 600.",
                "Inspect the Corps line and its direct-subordinate sectors. Select its reserve and rear-support Battalions; compare their Operations destination, sector and current route. Resume at speed 3.",
                "Defenders cover frontage; surplus and reserve support use legal rear positions near their responsibility. Stable suitable destinations should hold while duties and coverage remain unchanged.",
                3,
            ),
            "tactical-advance" => (
                Tactical11,
                "Tactical Formation AI V1.1",
                "A's independent Regiment (112) is ready to advance toward the hostile point (3, 5).",
                "Open Relocate and choose Plan formation march. Right-click (3, 5), approve the planned advance and resume. Inspect Operations and any battles.",
                "Battalions approach the planned objective, capture traversable hostile ground and fight where opposed. Inspect the objective and any failure or recovery status.",
                3,
            ),
            "tactical-regiment" => (
                Tactical,
                "Tactical Formation AI V1",
                "Country A's independent Regiment is idle. Country B occupies (1, 2).",
                "Open Relocate and choose Plan formation march. Right-click (1, 2), approve the planned advance and resume. Use Inspect → Operations to follow the three Battalions.",
                "The Regiment approaches, fights and holds the objective. A friendly destination instead starts a march.",
                2,
            ),
            "tactical-brigade" => (
                Tactical,
                "Tactical Formation AI V1",
                "A's independent Brigade is moving to capture (1, 2). Combat has yet to begin.",
                "Open Operations. Compare the four Battalions with the Brigade HQ. Resume to contact and inspect the battle.",
                "Local roles change with the approach. The HQ remains behind the attackers. The Brigade takes and holds the point.",
                2,
            ),
            "tactical-contact" => (
                Tactical,
                "Tactical Formation AI V1",
                "A's 1st Division is fighting at (1, 2). Its three Regiments share one capture order.",
                "Inspect Operations and the battle. Order an unengaged Battalion to a friendly rear hex. Save and reload while paused.",
                "The battle and objective persist. Resume to see the individual order take priority while the other members continue.",
                3,
            ),
            "tactical-army" => (
                Tactical,
                "Tactical Formation AI V1",
                "Corps 1 defends eight positions. Corps 2 has a Brigade in reserve. Combined strength is 34 Battalions.",
                "Open Independent. Select Corps 1, Ctrl-click Corps 2, choose Form Army and confirm. Inspect both Corps while paused.",
                "Both HQs, the line, reserve and orders remain. Only the new Army HQ is added.",
                3,
            ),
            "tactical-depth" => (
                Tactical,
                "Tactical Formation AI V1",
                "The 1st and 2nd Divisions defend six Corps positions from (0, 2) to (0, 7). Battalion 1028 started at (-10, 0).",
                "Find 1028 in OOB Units. Compare its physical position, task and route with a frontline holder.",
                "1028 moves up to rear support. The Corps covers six positions without putting all 18 Battalions on the line.",
                2,
            ),
            "ux-hold-front" => (
                CommandUx,
                "Command UX V1.1 · b67f600 follow-up",
                "Corps assembled at (-7, 6). Arrival hold remains.",
                "Use Draw front. Drag along q=0 from (0, -4) NE to (0, 3) E. Confirm and resume at speed 5.",
                "The compatible hold releases. Battalions travel to and physically hold their assigned sectors.",
                3,
            ),
            "ux-active-transfer" => (
                CommandUx,
                "Command UX V1.1 · b67f600 follow-up",
                "Independent 1st Division is marching. Corps 2 is available.",
                "Keep 1st selected. Use Panels to show the shelf. Right-click the Corps 2 portrait, confirm the transfer and resume.",
                "1st reports to Corps 2 immediately and continues its journey.",
                2,
            ),
            "ux-held-transfer" => (
                CommandUx,
                "Command UX V1.1 · b67f600 follow-up",
                "1st Division has arrived and is holding its assembly. Corps 2 is available.",
                "Keep 1st selected. Use Panels to show the shelf. Right-click the Corps 2 portrait, confirm the transfer and resume.",
                "1st reports to Corps 2 immediately and keeps its assembly positions.",
                2,
            ),
            "ux-idle-army" => (
                CommandUx,
                "Command UX V1.1 · b67f600 follow-up",
                "Army without frontage. Subordinate Corps holds its assembly at (-7, 6).",
                "Select Army on the shelf or OOB. Open Relocate and choose Plan formation march. Right-click (-5, 1), review transferring the Corps hold, confirm and resume.",
                "The Corps are allocated assembly areas and their eligible units march.",
                3,
            ),
            "ux-multi" => (
                CommandUx,
                "Command UX V1.1 · b67f600 follow-up",
                "Independent 1st and 2nd Divisions, with 1st selected.",
                "Ctrl-double-click the second HQ or Ctrl-click its Independent row. Right-click friendly (-7, 6), then resume.",
                "Both commands receive manual destinations around the target. Their reporting relationships stay independent.",
                3,
            ),
            "march-single" => (
                Essential,
                "Formation Movement V1.1 · ba16929",
                "Physical HQ alone selected.",
                "Right-click nearby friendly ground. Then double-click HQ.",
                "First move is for the HQ alone. Double-click selects its command.",
                2,
            ),
            "march-direct" => (
                Essential,
                "Formation Movement V1.1 · ba16929",
                "Independent Division selected.",
                "Double-click the Division HQ, right-click friendly (-7, 6) and resume.",
                "Eligible members march together and hold their destinations until redirected or returned to their plan.",
                3,
            ),
            "march-join" => (
                Essential,
                "Formation Movement V1.2 · PR #10",
                "Independent Division and Army sector available.",
                "Ctrl-right-click exposed friendly Corps sector, confirm, resume. Press V to review withdrawal.",
                "Reporting and operation are assigned together. V leaves the front and retains parent.",
                4,
            ),
            "march-release" => (
                Essential,
                "Formation Movement V1.2 · PR #10",
                "A frontline Division has a movement review open.",
                "Read exclusions. Confirm move and resume to arrival. Right-click another hex to replace the march with manual orders.",
                "Eligible units leave routine duty and assemble while protections survive.",
                4,
            ),
            "march-army-move" => (
                Movement,
                "Formation Movement V1.2 · PR #10",
                "Army formed from four commands, idle.",
                "Select Army, open Relocate and choose Plan formation march. Right-click friendly ground, confirm and resume. Inspect the Corps.",
                "Subordinate Corps have separate assembly areas and HQs march.",
                3,
            ),
            "march-advance" => (
                Movement,
                "Formation Movement V1.2 · PR #10",
                "Free command with a nearby enemy point.",
                "Confirm point (1, 2), resume, inspect View task.",
                "Capture and hold progresses through local contact and coverage checks.",
                4,
            ),
            "march-brigade" | "march-regiment" | "march-organic" => (
                Movement,
                "Formation Movement V1.1 · ba16929",
                "Lower command selected. The organic Regiment has no HQ.",
                "Right-click nearby friendly terrain, resume and inspect the route.",
                "Command moves with its effective members. HQ-less anchor uses actual units.",
                3,
            ),
            "march-repeat" => (
                Movement,
                "Formation Movement V1.1 · ba16929",
                "March already active.",
                "Right-click a new friendly anchor, then Shift-right-click another.",
                "The direct order replaces the earlier march for admitted units. Shift queues another leg.",
                3,
            ),
            "march-army" => (
                Movement,
                "Formation Movement V1.1 · ba16929",
                "Independent Division selected. Army with two Corps available.",
                "Right-click the Army portrait. Review its Corps allocation and confirm.",
                "Division receives an eligible Corps parent. Reporting alone does not join a frontline.",
                3,
            ),
            "march-corps" => (
                Movement,
                "Formation Movement V1.1 · ba16929",
                "Division already reports through a Corps.",
                "Right-click another Corps portrait, review and confirm. Press U to review independence.",
                "Effective parent changes. Administrative parent stays recorded.",
                3,
            ),
            "march-pending" => (
                Movement,
                "Formation Movement V1.1 · ba16929",
                "Protected shared Corps march. Division transfer is pending.",
                "Inspect Division, open Organise to read the waiting reason. Cancel the waiting transfer or resolve the shared march at its owning Corps.",
                "Pending change retains current authority and protected duties. Cancel preserves prior orders.",
                3,
            ),
            "march" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Assembly preview for 1st Division and its three Regiments.",
                "Relocate, rotate facing, Confirm move, resume.",
                "All nine Battalions and HQ receive eligible destinations.",
                3,
            ),
            "march-terrain" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Mountain march preview toward Genoa.",
                "Inspect route and facing, confirm the destination (-12, 12), resume.",
                "Routes remain traversable and assembly avoids blocked terrain.",
                3,
            ),
            "march-full" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Four units fill the requested HQ destination (-8, -3).",
                "Inspect the open Relocate preview. Right-click a nearby friendly cell and confirm.",
                "The full location cannot admit another HQ. A legal destination can be chosen.",
                3,
            ),
            "march-duty" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "A-01 holds its own manual destination.",
                "Inspect Relocate exclusions, Confirm move, resume.",
                "Eight eligible Battalions and HQ march. A-01 retains the manual order.",
                3,
            ),
            "march-split" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Four members have arrived, six are moving.",
                "Inspect Relocate progress, resume until all arrive.",
                "Physical members complete the assembly without prematurely holding the journey.",
                3,
            ),
            "march-partial" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Nine admitted members have arrived. One Battalion was excluded.",
                "Inspect Relocate roster. Compare the excluded Battalion in Inspect.",
                "Completed hold covers admitted members. The excluded Battalion keeps its earlier duty.",
                3,
            ),
            "march-override" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "One Battalion received a manual override in an active march.",
                "Inspect Relocate roster, then Cancel move and examine original Battalion.",
                "Only the current owned routes are released. The manual override survives.",
                3,
            ),
            "march-transfer" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "New preview after releasing an old march and transferring to a Corps.",
                "Inspect parent card and Relocate, confirm the fresh draft if desired.",
                "The Division has its new effective parent. Previous march is not reused silently.",
                3,
            ),
            "march-load" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Active march restored through the save encoder and decoder.",
                "Inspect Relocate, resume. Optionally Menu → Save Game then Load Game.",
                "Restored participant routes and ownership continue from the saved tick.",
                3,
            ),
            "march-two" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "First and Second Divisions travel independently.",
                "Select one command card. Open Relocate and Cancel move. Inspect the other command.",
                "Only the selected plan ends. The other continues.",
                3,
            ),
            "march-hq" => (
                Movement,
                "Formation Movement V1 · PR #9",
                "Army and Corps have a distant defensive front.",
                "Resume and follow physical HQs behind the front. Inspect HQ destination.",
                "HQs approach acceptable supporting positions behind their owned frontage.",
                4,
            ),
            "weak" => (
                OperationalV31,
                "Operational AI V3.1 · PR #8",
                "84 available attack against 110 estimated defence.",
                "Inspect → Operations → Force assessment. Change force posture.",
                "0.76× remains below Preservation requirement. Review reason changes with posture.",
                2,
            ),
            "local" => (
                OperationalV31,
                "Operational AI V3.1 · PR #8",
                "0.76× overall with a stronger local opportunity.",
                "Inspect → Operations → Force assessment → Locate opportunity.",
                "Local 26 against 10 gives 2.60×. No automatic general offensive.",
                2,
            ),
            "reinforce" => (
                OperationalV31,
                "Operational AI V3.1 · PR #8",
                "Reinforcement transferred at tick 96.",
                "Inspect → Operations → Force assessment. Compare available power.",
                "192 effective attack, 108 available locally. 1.08× falls short of Preservation.",
                2,
            ),
            "advantage" => (
                OperationalV31,
                "Operational AI V3.1 · PR #8",
                "Major offensive eligible. Four-cell plan drawn.",
                "Inspect → Operations → Force assessment. Review objective and Execute if desired.",
                "48 against 30 gives 1.60×. Offensive posture permits the major attack.",
                2,
            ),
            "contact" => (
                OperationalV31,
                "Operational AI V3.1 · PR #8",
                "Early enemy observation retained.",
                "Inspect Force assessment, resume to tick 21 and pause.",
                "Enemy defence estimate increases from 30 to 50. Observation age resets.",
                2,
            ),
            "reserve" => (
                OperationalV31,
                "Operational AI V3.1 · PR #8",
                "Held Corps reserve and two defensive sectors.",
                "Inspect → Operations → Force assessment → Review reserve commands.",
                "Held Corps has 144 attack but zero local available attack.",
                2,
            ),
            "contain" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "Independent Third Division and Army primary sector with first pocket.",
                "Select A Army 1 → Inspect → Operations. Hostile pocket → Review mission. Confirm mission.",
                "Pocket containment has independent orders and participants. Primary Corps retain their objectives.",
                4,
            ),
            "reduce" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "Third Division has accepted pocket reduction.",
                "Inspect assigned mission then resume. Watch cells (1, -3) and (2, -3).",
                "Both entries into hostile territory use the accepted independent reduction intent.",
                4,
            ),
            "reconnect" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "B advances toward (3, -3) while A contains the pocket.",
                "Inspect containment mission, resume until link restored.",
                "Restored friendly link ends the separate containment duty.",
                4,
            ),
            "sectors" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "Separate command holds a detached open map-edge span.",
                "Inspect assigned mission → Highlight mission. Compare the 12 detached edges and 23 primary edges.",
                "Detached open sector has its own command and holds without merging into primary.",
                4,
            ),
            "recover" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "Milan alternate approach amendment already accepted.",
                "Inspect Army → Operations → Review recovery, locate approach, resume.",
                "Unit 1027 uses revised approach. Failed contact and existing objective remain.",
                4,
            ),
            "dual" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "Two separate pocket missions at tick 89.",
                "Inspect missions → Next mission. Inspect both commands 112 and 130.",
                "Missions own distinct contact and participant sets.",
                3,
            ),
            "adaptive" => (
                OperationalV3,
                "Operational AI V3 · PR #7",
                "Opposing AI has assigned containment.",
                "Open AI header, inspect latest review. F3 for history. Pause and Country → Take over if desired.",
                "Containment stays separate. Takeover preserves admitted orders.",
                3,
            ),
            "milan" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "First Milan pocket at tick 102.",
                "Inspect Army → Operations and inspect Corps. Resume to watch split.",
                "Primary and secondary contact are separate. Only explicit primary pursues objectives.",
                4,
            ),
            "continued" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Two pockets coexist with current primary.",
                "Inspect Army → Operations, Next sectors then Show on map and Inspect Corps.",
                "Secondary contacts remain distinct. Parent card returns to Army.",
                3,
            ),
            "stalled" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Milan holds one of four targets after capacity blocks and failed contact.",
                "Inspect Army → Operations → Review recovery. Page blockers and Locate hex.",
                "Capacity block at (6, -5) and retained failed contact at (7, -5) explain the stop.",
                3,
            ),
            "relief" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Third Division sent in with independent pocket orders.",
                "Inspect Third Division orders and resume.",
                "Its own mission addresses the pocket. Compare with Milan opening.",
                4,
            ),
            "reduction" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "First pocket cleared after independent reduction.",
                "Inspect Army → Operations and compare current components with Milan.",
                "Cleared pocket no longer needs a containment mission.",
                3,
            ),
            "rejoin" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "B is trying to reconnect through the split.",
                "Resume and inspect the Army Operations frontage generations.",
                "When the link restores, the merged component preserves primary lineage.",
                4,
            ),
            "merged" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Link restored. Component 2 merged into 1.",
                "Inspect Army → Operations and page all sectors.",
                "Component 3 still remains separate after the merger.",
                3,
            ),
            "approach" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Approach warning before breakthrough.",
                "Inspect involved Corps → Operations. Review defensive priority and reinforcement demand.",
                "Order evidence identifies the threatened sector and reinforcement need.",
                3,
            ),
            "breakthrough" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Breakthrough checkpoint after approach warning.",
                "Inspect involved Corps → Operations and open active battle.",
                "The active battle shows where the breakthrough changed defensive priority.",
                3,
            ),
            "coordination" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "Opponent has lead and holding Corps.",
                "Open AI header to compare Corps. Pause and Country → Take over if desired.",
                "Takeover preserves admitted orders. Lead and holding Corps have separate duties.",
                3,
            ),
            "choice" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "A waits at day-two position.",
                "Open AI header and observe selected lead and objective. Compare counter opening.",
                "With no counterattack, AI selects different lead intent from counter opening.",
                3,
            ),
            "counter" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "A counterattacks at day-two position.",
                "Open AI header and inspect latest order. Compare choice opening.",
                "Reactive selection changes the AI lead and objective.",
                3,
            ),
            "recapture" => (
                OperationalV2,
                "Operational AI V2.1 · PR #6",
                "B has lost previously captured ground.",
                "Open AI header and Operations. Compare completed objective and currently held cells.",
                "Current held ground reflects recapture. Earlier completion is retained as history.",
                3,
            ),
            _ => (
                Movement,
                "Formation Movement",
                "Paused Free Play review.",
                "Inspect selection and resume.",
                "Check actual movement and duty ownership.",
                3,
            ),
        };
        Guide {
            category,
            milestone,
            start,
            controls,
            expected,
            minutes,
        }
    }

    pub(crate) fn briefing(self) -> String {
        let guide = self.guide();
        format!(
            "{} · {} · ~{} min\nKey {} · Country {} · paused tick {} · {}\nOpening · {}\nControls · {}\nExpected · {}",
            self.title,
            guide.milestone,
            guide.minutes,
            self.key,
            if self.human() == FactionId::SideA {
                "A"
            } else {
                "B"
            },
            self.tick,
            if self.against_ai() {
                "versus AI"
            } else {
                "manual sandbox"
            },
            guide.start,
            guide.controls,
            guide.expected
        )
    }

    pub(crate) fn next(self) -> Option<Self> {
        let category = self.guide().category;
        let slot = REVIEWS.iter().position(|entry| *entry == self)?;
        REVIEWS[slot + 1..]
            .iter()
            .copied()
            .find(|review| review.guide().category == category)
    }

    fn matches(self, query: &str) -> bool {
        let guide = self.guide();
        let text = format!(
            "{} {} {} {} country {} tick {} {} {} {} {} {}",
            self.title,
            self.key,
            guide.category.label(),
            guide.milestone,
            if self.human() == FactionId::SideA {
                "A"
            } else {
                "B"
            },
            self.tick,
            if self.against_ai() {
                "versus AI"
            } else {
                "manual sandbox"
            },
            guide.start,
            guide.controls,
            guide.expected,
            if crate::session::guided::supports(self) {
                "guided"
            } else {
                ""
            }
        )
        .to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    }
}

const BATTLE_GROUP_SEARCH: &str = "battle groups and supply guided sandbox battle-groups-supply 55b8d3d loan attach detach group expiry";

#[derive(Default)]
pub(crate) struct ReviewBrowser {
    pub(crate) query: String,
    pub(crate) typing: bool,
    pub(crate) selected: Option<Review>,
    collapsed: Vec<Category>,
}

impl ReviewBrowser {
    pub(crate) fn open() -> Self {
        Self {
            collapsed: Category::ALL[1..].to_vec(),
            ..Default::default()
        }
    }

    pub(crate) fn toggle(&mut self, category: Category) {
        if let Some(index) = self.collapsed.iter().position(|&entry| entry == category) {
            self.collapsed.remove(index);
        } else {
            self.collapsed.push(category);
        }
    }

    pub(crate) fn expanded(&self, category: Category) -> bool {
        !self.collapsed.contains(&category)
    }

    pub(crate) fn search_changed(&mut self) {
        self.collapsed.clear();
        if self.query.trim().is_empty() {
            self.collapsed.extend_from_slice(&Category::ALL[1..]);
        }
        self.selected = None;
    }
}

pub(super) fn menu(
    catalogue: &ScenarioCatalogue,
    browser: &ScenarioBrowser,
    active: bool,
) -> BrowserMenu {
    let state = &browser.reviews;
    let mut details = vec!["Choose a paused test. Search for guided to find interactive lessons. Free play opens the same setup without prompts.".into()];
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
    let mut buttons = vec![
        (
            if active {
                "Back to current session [Esc]"
            } else {
                "Back to Main Menu [Esc]"
            }
            .into(),
            Action::Back,
        ),
        (
            "Back to Developer / Legacy".into(),
            Action::Group(ScenarioGroup::DeveloperLegacy),
        ),
        (
            "Back to Northern Italy".into(),
            Action::Group(ScenarioGroup::NorthernItaly),
        ),
        (
            if state.typing {
                format!("Search: {} | Enter to finish", state.query)
            } else if state.query.is_empty() {
                "Search tests…".into()
            } else {
                format!("Search: {}", state.query)
            },
            Action::ReviewSearch,
        ),
    ];
    if !state.query.is_empty() {
        buttons.push(("Clear search".into(), Action::ClearReviewSearch));
    }
    if let Some(review) = state.selected {
        details.push(review.briefing());
        if crate::session::guided::supports(review) {
            buttons.push(("Guided play".into(), Action::GuidedReview(review)));
        }
        buttons.push(("Free play".into(), Action::Review(review)));
    }
    let query = state.query.trim().to_lowercase();
    // One bounded pass over the immutable catalogue per dirty browser rebuild.
    // No map, simulation, routing or per-frame filtering is needed.
    let matching: Vec<_> = REVIEWS
        .iter()
        .copied()
        .filter(|review| query.is_empty() || review.matches(&query))
        .collect();
    for category in Category::ALL {
        let rows: Vec<_> = matching
            .iter()
            .copied()
            .filter(|review| review.guide().category == category)
            .collect();
        let battle = category == Category::BattleGroups
            && query
                .split_whitespace()
                .all(|word| BATTLE_GROUP_SEARCH.contains(word));
        let count = rows.len() + usize::from(battle);
        if count == 0 && !query.is_empty() {
            continue;
        }
        let expanded = state.expanded(category);
        buttons.push((
            format!(
                "{} {} · {count}",
                if expanded { "−" } else { "+" },
                category.label()
            ),
            Action::ReviewCategory(category),
        ));
        if expanded {
            buttons.extend(rows.into_iter().map(|review| {
                (
                    format!(
                        "{}{} · {} · tick {}",
                        if crate::session::guided::supports(review) {
                            "Guided · "
                        } else {
                            ""
                        },
                        review.title,
                        review.key,
                        review.tick
                    ),
                    Action::SelectReview(review),
                )
            }));
            if battle {
                buttons.push((
                    "Battle Groups and Supply · guided sandbox".into(),
                    Action::BrowseBattleGroups,
                ));
            }
        }
    }
    if matching.is_empty()
        && !query
            .split_whitespace()
            .all(|word| BATTLE_GROUP_SEARCH.contains(word))
    {
        details.push("No tests match this search.".into());
    }
    BrowserMenu {
        title: ScenarioGroup::Review.label(),
        details,
        buttons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::{FromWorld, World};
    use std::{hint::black_box, time::Instant};

    #[test]
    #[ignore = "paired static browser model timing; run separately from build and native capture"]
    fn review_browser_model_timing() {
        // Keep the original b67f600 labels and actions for the reference list.
        // This times model construction only, with the same in-process catalogue.
        let catalogue = ScenarioCatalogue::from_world(&mut World::new());
        let mut browser = ScenarioBrowser::default();
        browser.open_group(ScenarioGroup::Review);
        let baseline = || {
            let mut buttons = REVIEWS
                .iter()
                .filter(|review| {
                    !review.key.starts_with("ux-")
                        && !review.key.starts_with("tactical-")
                        && !review.key.starts_with("v12-")
                        && !review.key.starts_with("redeploy-")
                        && !review.key.starts_with("roles-")
                        && !review.key.starts_with("fire-")
                        && !review.key.starts_with("design-")
                        && !review.key.starts_with("industry-")
                        && !review.key.starts_with("ux-")
                        && !review.key.starts_with("support-")
                })
                .copied()
                .map(|review| {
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
            buttons
        };
        let old_rows = baseline().len();
        let new_rows = menu(&catalogue, &browser, false).buttons.len();
        let mut filtered = ScenarioBrowser::default();
        filtered.open_group(ScenarioGroup::Review);
        filtered.reviews.query = "ux-multi".into();
        filtered.reviews.search_changed();
        let filtered_rows = menu(&catalogue, &filtered, false).buttons.len();
        let mut old = Vec::new();
        let mut new = Vec::new();
        let mut search = Vec::new();
        for _ in 0..101 {
            let start = Instant::now();
            black_box(baseline());
            old.push(start.elapsed().as_nanos());
            let start = Instant::now();
            black_box(menu(&catalogue, &browser, false));
            new.push(start.elapsed().as_nanos());
            let start = Instant::now();
            black_box(menu(&catalogue, &filtered, false));
            search.push(start.elapsed().as_nanos());
        }
        for (name, rows, samples) in [
            ("b67f600 list", old_rows, &mut old),
            ("Current collapsed", new_rows, &mut new),
            ("Current exact search", filtered_rows, &mut search),
        ] {
            samples.sort_unstable();
            eprintln!(
                "{name}: {} rows, median {} ns p95 {} ns p99 {} ns max {} ns",
                rows, samples[50], samples[95], samples[99], samples[100]
            );
        }
        assert_eq!(old_rows, 54);
        assert!(new_rows < old_rows && filtered_rows < new_rows);
    }
}
