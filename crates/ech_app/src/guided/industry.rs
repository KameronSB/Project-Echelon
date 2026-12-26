//! Lessons only read the production book, physical holdings and accepted commands.
use super::*;
use crate::industry::{self as ui, Action};
use ech_sim::{EquipmentFamily as Family, EquipmentPriority, EquipmentTarget as Target, GameState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Open,
    New,
    Create,
    Release,
    Assign,
    Close,
    Run,
    Switch,
    Change,
    Stock,
    Inspect,
    High,
}
const fn step(stage: Stage, title: &'static str, body: &'static str) -> Step {
    Step(Goal::Industry(stage), title, body)
}
const OPEN: Step = step(
    Stage::Open,
    "Open Production",
    "Choose Production on the top strip or press P. The national balance and each line share a single factory budget.",
);
const CLOSE: Step = step(
    Stage::Close,
    "Return to the map",
    "Close Production or press P. The line keeps its assigned factories.",
);
const STOCK: Step = step(
    Stage::Stock,
    "Check the stockpile",
    "Choose Stockpiles. Compare completed infantry equipment with kits issued to the field.",
);
const INSPECT: Step = step(
    Stage::Inspect,
    "Inspect the formation",
    "Choose Equipment on the top strip. Compare authorised, held and operational quantities for the selected formation.",
);

const STRIP: Step = step(
    Stage::Open,
    "Find Production",
    "Click Production on the strategic strip. If already open, close the panel and click the strip button.",
);
const MODEL: Step = step(
    Stage::New,
    "Choose a model",
    "Click New line to see equipment models and costs.",
);
const KIT: Step = step(
    Stage::Create,
    "Start a line",
    "Choose Infantry equipment. The line waits for a free factory.",
);
const FREE: Step = step(
    Stage::Release,
    "Release a supply factory",
    "Click the third factory icon on Supplies to leave three assigned.",
);
const STAFF: Step = step(
    Stage::Assign,
    "Assign the factory",
    "Click the first factory icon on Infantry equipment. Check the supply allocation above.",
);

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Stage::*;
    match key {
        "ux-production" => const { &[STRIP, MODEL, KIT] },
        "ux-orders" => {
            const {
                &[
                    OPEN,
                    CLOSE,
                    Step(
                        Goal::Order(FIRST, Cell::new(-11, 4)),
                        "Issue a march",
                        "With F110 still selected, right-click the marked hex at (-11, 4). Check the new route.",
                    ),
                ]
            }
        }
        "ux-country-b" => const { &[STRIP, MODEL, KIT, FREE, STAFF] },
        "industry-line" => {
            const {
                &[
                    OPEN,
                    step(
                        New,
                        "Choose a model",
                        "Click + New line to see the available models and their costs.",
                    ),
                    step(
                        Create,
                        "Start a line",
                        "Choose Infantry Equipment. The new line starts idle while all four factories make supplies.",
                    ),
                ]
            }
        }
        "industry-factories" | "ux-factories" => {
            const {
                &[
                    OPEN,
                    FREE,
                    STAFF,
                    CLOSE,
                    step(
                        Run,
                        "Produce a kit",
                        "Resume time for two hours. Each funded hour adds work and raises efficiency.",
                    ),
                    OPEN,
                    STOCK,
                ]
            }
        }
        "industry-switch" => {
            const {
                &[
                    step(
                        Run,
                        "Build experience",
                        "Resume until the first kit is complete and efficiency reaches 27%.",
                    ),
                    OPEN,
                    step(
                        Switch,
                        "Reassign tooling",
                        "Click Switch on the infantry line. Compare its current efficiency to the switching preview.",
                    ),
                    step(
                        Change,
                        "Switch models",
                        "Choose Light Artillery. Unfinished work is lost. Finished kits remain in stock.",
                    ),
                ]
            }
        }
        "industry-steel" => {
            const {
                &[
                    step(
                        Run,
                        "Wait for a shift",
                        "Resume for one hour. Both artillery factories need steel and the country starts with none.",
                    ),
                    OPEN,
                ]
            }
        }
        "industry-guns" => {
            const {
                &[
                    INSPECT,
                    step(
                        Run,
                        "Replace a missing gun",
                        "Resume for four hours. The line can fill one empty place. The damaged gun still needs repair.",
                    ),
                ]
            }
        }
        "industry-infantry" => {
            const {
                &[
                    INSPECT,
                    step(
                        Run,
                        "Issue twelve kits",
                        "Resume for four hours. Eight kits leave stock first. Two factories complete the remaining four.",
                    ),
                ]
            }
        }
        "industry-army" => {
            const {
                &[
                    INSPECT,
                    step(
                        High,
                        "Give this Army priority",
                        "Choose High for the selected Army. Its subordinate units inherit this setting.",
                    ),
                    step(
                        Run,
                        "Distribute eight kits",
                        "Resume for one hour. The priority Army receives all eight kits before the other Army can draw any.",
                    ),
                ]
            }
        }
        "industry-company" => {
            const {
                &[
                    INSPECT,
                    step(
                        Run,
                        "Complete the company",
                        "Resume for one hour. Two anti-tank guns are due to the short Battalion. Radios stay at headquarters.",
                    ),
                ]
            }
        }
        "industry-ai" => {
            const {
                &[
                    OPEN,
                    CLOSE,
                    step(
                        Run,
                        "Continue the AI line",
                        "After reviewing the AI decision, resume for another hour. The line stays assigned after takeover.",
                    ),
                    OPEN,
                    STOCK,
                ]
            }
        }
        "industry-reload" => {
            const {
                &[
                    OPEN,
                    CLOSE,
                    Step(
                        Goal::Fire(fire::Stage::Save),
                        "Save the partial shift",
                        "Open Save, enter a new name and save this paused game with 25 points on the line.",
                    ),
                    Step(
                        Goal::Fire(fire::Stage::Load),
                        "Restore the same shift",
                        "Open Load and choose the exact game you just saved.",
                    ),
                    step(
                        Run,
                        "Finish the first kit",
                        "Resume for one hour. The 25 saved points combine with the next shift.",
                    ),
                    OPEN,
                    STOCK,
                ]
            }
        }
        _ => &[],
    }
}
pub(super) fn reload_ready(state: &GameState) -> bool {
    state
        .unique_country_for_faction(FactionId::SideA)
        .and_then(|a| state.equipment_production(a))
        .and_then(|p| p.lines.values().next())
        .is_some_and(|l| {
            l.progress == 25 && l.completed == 0 && l.model == Family::InfantryEquipment.model()
        })
}

pub(super) fn switch_preview(world: &World) -> Option<(ech_sim::ProductionLineId, u32)> {
    let sim = world.resource::<SimulationResource>();
    let id = ui::switching(world)?;
    let line = sim
        .state()
        .equipment_production(sim.strategic_country()?)?
        .lines
        .get(&id)?;
    (line.model == Family::InfantryEquipment.model()).then_some((id, line.switch_efficiency()))
}
impl Stage {
    pub(super) fn reached(self, world: &World, guide: &Guide) -> bool {
        let sim = world.resource::<SimulationResource>();
        let state = sim.state();
        let Some(a) = sim.strategic_country() else {
            return false;
        };
        let Some(p) = state.equipment_production(a) else {
            return false;
        };
        let line = p.lines.values().next();
        let kits = state.equipment_totals(a, Family::InfantryEquipment);
        let qty = |id, f| state.unit_equipment(UnitId::new(id), f);
        let missing = |id| qty(id, Family::InfantryEquipment).missing();
        let inherited = state.equipment_priority(Target::Unit(UnitId::new(1001)));
        match self {
            Self::Open => {
                ui::is_open(world)
                    && match workflow(guide.key) {
                        "industry-ai" => {
                            p.review.is_some_and(|r| {
                                r.accepted && r.focus == Some(Family::InfantryEquipment.model())
                            }) && line.is_some_and(|l| l.factories > 0)
                        }
                        "industry-steel" => {
                            line.is_some_and(|l| l.shortage == 2 && l.completed == 0)
                        }
                        "industry-reload" if guide.index == 0 => reload_ready(state),
                        _ => true,
                    }
            }
            Self::New => ui::choosing(world) && ui::switching(world).is_none(),
            Self::Switch => switch_preview(world).is_some(),
            Self::Create => line
                .is_some_and(|l| l.model == Family::InfantryEquipment.model() && l.factories == 0),
            Self::Release => state
                .production_report(a)
                .is_some_and(|r| r.assigned == 3 && r.unassigned() == 1),
            Self::Assign => {
                line.is_some_and(|l| l.factories == 1)
                    && state.production_report(a).is_some_and(|r| {
                        r.assigned == 3 && r.equipment_assigned == 1 && r.unassigned() == 0
                    })
                    && (guide.key != "ux-country-b"
                        || state
                            .unique_country_for_faction(FactionId::SideA)
                            .is_some_and(|other| {
                                other != a
                                    && state
                                        .production_report(other)
                                        .is_some_and(|r| r.assigned == 4)
                                    && state
                                        .equipment_production(other)
                                        .is_some_and(|b| b.lines.is_empty())
                            }))
            }
            Self::Close => !ui::is_open(world),
            Self::Change => guide.switch_preview.is_some_and(|(id, expected)| {
                p.lines.get(&id).is_some_and(|l| {
                    l.model == Family::LightArtillery.model()
                        && l.efficiency == expected
                        && kits.stockpile >= 1
                })
            }),
            Self::Stock => ui::on_stockpiles(world) && kits.produced > 0,
            Self::Inspect => guide
                .owner
                .is_some_and(|id| ui::inspecting(world) == Some(Target::Formation(id))),
            Self::High => {
                inherited.0 == EquipmentPriority::High
                    && inherited.1 == guide.owner.map(Target::Formation)
                    && inherited.1 == ui::inspecting(world)
            }
            Self::Run => match workflow(guide.key) {
                "industry-switch" => line.is_some_and(|l| l.efficiency >= 27 && l.completed > 0),
                "industry-steel" => line.is_some_and(|l| l.shortage == 2 && l.completed == 0),
                "industry-guns" => {
                    let gun = qty(1061, Family::LightArtillery);
                    gun.held == 12 && gun.operational == 11 && line.is_some_and(|l| l.completed > 0)
                }
                "industry-infantry" => missing(1001) == 0 && kits.produced >= 4,
                "industry-army" => {
                    missing(1001) == 4
                        && missing(1041) == 12
                        && inherited.0 == EquipmentPriority::High
                }
                "industry-company" => {
                    [1010, 1011, 1012]
                        .into_iter()
                        .all(|id| qty(id, Family::LightAntiTank).operational == 4)
                        && qty(1190, Family::Communications).held == 16
                }
                "industry-ai" => {
                    state.clock().elapsed().value() >= 36 && kits.produced > 0 && missing(1001) < 80
                }
                _ => kits.stockpile > 0 && kits.produced > 0,
            },
        }
    }
    pub(super) fn marker(self, world: &mut World) -> Option<Rect> {
        let sim = world.resource::<SimulationResource>();
        let first = || {
            sim.state()
                .equipment_production(sim.strategic_country()?)?
                .lines
                .keys()
                .next()
                .copied()
        };
        let action = match self {
            Self::Open => Action::Open,
            Self::New => Action::New,
            Self::Create => Action::Create(Family::InfantryEquipment.model()),
            Self::Release => Action::Allocate(None, 3),
            Self::Assign => Action::Allocate(Some(first()?), 1),
            Self::Close => Action::Close,
            Self::Switch => Action::Switch(first()?),
            Self::Change => Action::Change(first()?, Family::LightArtillery.model()),
            Self::Stock => Action::Stockpiles,
            Self::Inspect => Action::Inspect,
            Self::High => Action::Replacement(Some(EquipmentPriority::High)),
            Self::Run => {
                return if world.resource::<ClockControl>().is_paused() {
                    button_rect(world, ClockButtonAction::PauseToggle)
                } else {
                    None
                };
            }
        };
        let id = ui::button(world, action)?;
        entity_rect(world, id)
    }
}

pub(super) fn result(world: &World, guide: &Guide) -> Option<String> {
    if !workflow(guide.key).starts_with("industry-")
        && !matches!(
            guide.key,
            "ux-production" | "ux-orders" | "ux-country-b" | "ux-factories"
        )
    {
        return None;
    }
    let sim = world.resource::<SimulationResource>();
    let state = sim.state();
    let a = sim.strategic_country()?;
    let line = state.equipment_production(a)?.lines.values().next();
    let kits = state.equipment_totals(a, Family::InfantryEquipment);
    let qty = |id, f| state.unit_equipment(UnitId::new(id), f);
    let short = |id| qty(id, Family::InfantryEquipment).missing();
    Some(match workflow(guide.key) {
        "ux-country-b" => "B has one infantry factory and three on supply. All four A factories still make supplies.".into(),
        "ux-orders" => format!("F110 received a march. {} units have destinations.",guide.admitted.len()),
        "industry-line" | "ux-production" => format!(
            "Infantry equipment line created with {} factories.",
            line?.factories
        ),
        "industry-switch" => format!(
            "Light artillery at {}% efficiency. Finished kits retained {}.",
            line?.efficiency, kits.stockpile
        ),
        "industry-steel" => format!(
            "{} factories short of steel. {} guns completed.",
            line?.shortage, line?.completed
        ),
        "industry-guns" => {
            let gun = qty(1061, Family::LightArtillery);
            format!(
                "{} guns held, {} operational. One still needs repair.",
                gun.held, gun.operational
            )
        }
        "industry-infantry" => format!(
            "{} kits held in the Battalion. {} kits still needed.",
            qty(1001, Family::InfantryEquipment).held,
            short(1001)
        ),
        "industry-army" => format!(
            "Priority Battalion needs {} more kits. The other still needs {}.",
            short(1001),
            short(1041)
        ),
        "industry-company" => format!(
            "{} distributed guns operational and {} radios held at HQ.",
            [1010, 1011, 1012]
                .into_iter()
                .map(|id| u32::from(qty(id, Family::LightAntiTank).operational))
                .sum::<u32>(),
            qty(1190, Family::Communications).held
        ),
        "industry-ai" => format!(
            "AI line retained. Kits made {}. Still needed {}.",
            kits.produced,
            short(1001)
        ),
        _ => format!(
            "Infantry kits produced {}. In stock {}.",
            kits.produced, kits.stockpile
        ),
    })
}
