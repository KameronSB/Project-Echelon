//! Exercises observe the ordinary country commands, published reports and
//! physical map. No guide action has command or clock authority.
use super::*;

const MOTOR: UnitId = UnitId::new(1002);
const CAVALRY: UnitId = UnitId::new(1003);
const ARMOUR: UnitId = UnitId::new(1004);
const PLAIN: Cell = Cell::new(-1, -9);
const HILL: Cell = Cell::new(-2, 0);
// Leave a full cell between the ground target and the neighbouring HQ artwork.
const COLUMN: Cell = Cell::new(-7, 8);
const HOME: FormationId = FormationId::new(20049);
const CORPS: FormationId = FormationId::new(20050);
const RECEIVER: FormationId = FormationId::new(20051);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Race(UnitId),
    Lead(UnitId),
    Both(UnitId),
    Report,
    Engage,
    Secure,
    Column,
    Transfer,
}

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Goal::{Journey, Order, Role, Select};
    use Stage::*;
    match key {
        "roles-mobility" => &[
            Step(
                Select(MOTOR),
                "Compare two infantry types",
                "Stay paused. Click motorised infantry U1002 at (-2, -4). Hover its symbol for movement costs and supply demand.",
            ),
            Step(
                Role(Race(MOTOR)),
                "Give the same destination",
                "Right-click (-1, -9) while paused. Standard infantry U1008 already has a five-edge march to the same hex.",
            ),
            Step(
                Role(Lead(MOTOR)),
                "Compare plains speed",
                "Press Space. Watch U1002 cross the plains first. Its four ticks per edge cost more supply than ordinary infantry.",
            ),
            Step(
                Role(Both(MOTOR)),
                "Watch the infantry arrive",
                "Keep running until U1008 joins U1002. The same five plains edges take 30 ticks on foot and 20 by motor.",
            ),
        ],
        "roles-terrain" => &[
            Step(
                Select(CAVALRY),
                "Compare the scouts",
                "Stay paused. Click cavalry reconnaissance U1003 at (-2, -3). Armoured cars U1005 already have orders into the mountains.",
            ),
            Step(
                Role(Race(CAVALRY)),
                "Climb the ridge",
                "Right-click (-2, 0). Compare both three-edge journeys to the same mountain hex.",
            ),
            Step(
                Role(Lead(CAVALRY)),
                "Watch the cavalry arrive",
                "Press Space. The cavalry can cross broken ground more quickly than the armoured cars.",
            ),
            Step(
                Role(Both(CAVALRY)),
                "Wait for the cars",
                "Keep running. Light protection helps in a fight but the steeper route costs the armoured cars 64 ticks against 29 for cavalry.",
            ),
        ],
        "roles-recon" => &[Step(
            Role(Report),
            "Read the Army estimate",
            "Read the local screen and extra cells in the strength report. Press Space and wait for a newer sample. A screen improves local evidence only.",
        )],
        "roles-armour" => &[
            Step(
                Select(ARMOUR),
                "Check the light armour",
                "Click light armour U1004 at (0, 2). Its strong plains attack and protection come with double the infantry supply demand.",
            ),
            Step(
                Role(Engage),
                "Attack the adjacent infantry",
                "Right-click the hostile counter on (1, 2) while paused. The battle must include U1004 and the defending infantry.",
            ),
            Step(
                Role(Secure),
                "Watch the advance",
                "Press Space. Wait for light armour to occupy (1, 2) after the battle. Mountains would sharply reduce its attack.",
            ),
        ],
        "roles-division" => &[
            Step(
                Order(FIRST, COLUMN),
                "March a mixed Division",
                "Check the six roles in the selected 1st Division. Right-click (-7, 8) to give one march order to all ten counters.",
            ),
            Step(
                Role(Column),
                "Follow all ten counters",
                "Press Space. On each terrain the slowest type sets the pace. Different starting points and stacking can still separate arrivals.",
            ),
        ],
        "roles-loan" => &[
            Step(
                Select(LOAN),
                "Find the motorised scout",
                "Click U1020 at (-8, -2). It reports to 2nd Division and brings a local reconnaissance screen.",
            ),
            Step(
                Goal::Lend,
                "Lend to 1st Division",
                "Ctrl-right-click the HQ at (-5, -1). Choose 1st Division (F110) if prompted, then confirm the temporary loan.",
            ),
            Step(
                Goal::Return,
                "Return the scout",
                "Check the loan to F110. Choose Preview dissolve and Confirm dissolve. U1020 returns to 2nd Division without a second copy.",
            ),
        ],
        "roles-transport" => &[
            Step(
                Journey(redeployment::Stage::Mode),
                "Choose Redeploy",
                "1st Division has six roles. Choose Redeploy or press B to transport its HQ and nine Battalions.",
            ),
            Step(
                Journey(redeployment::Stage::Send(MARCH)),
                "Set the assembly area",
                "Right-click (-7, 6). Everyone needs a friendly route. Check that all ten counters were accepted.",
            ),
            Step(
                Journey(redeployment::Stage::Moving),
                "Observe departure",
                "Press Space and watch preparation and the first move. Fast members still travel at the mixed column pace.",
            ),
            Step(
                Journey(redeployment::Stage::Assembled),
                "Wait for all ten",
                "Keep running through unloading. The Division holds its new positions until you issue another order or resume the plan.",
            ),
        ],
        "roles-transfer" => &[Step(
            Role(Transfer),
            "Transfer the last Corps",
            "With F20050 selected, choose Organise, Transfer to and Army 2 (F20051). Confirm if asked. Leave retention off so Army 1 releases its HQ.",
        )],
        _ => &[],
    }
}

fn race(id: UnitId) -> (Cell, UnitId, u64) {
    if id == MOTOR {
        (PLAIN, UnitId::new(1008), 80)
    } else {
        (HILL, UnitId::new(1005), 0)
    }
}

impl Guide {
    // Both scouts can arrive within a single rendered frame. Remember the
    // physical lead at tick resolution without changing clock or order state.
    pub(crate) fn observe_race_tick(&mut self, state: &ech_sim::GameState) {
        if !self.paused
            && matches!(
                self.current(),
                Some(
                    Goal::Fire(fire::Stage::Empty)
                        | Goal::Journey(_)
                        | Goal::Fire(fire::Stage::Deployed)
                )
            )
        {
            self.fire.observe(state);
        }
        if !self.paused
            && (matches!(self.current(), Some(Goal::Support(_)))
                || (matches!(self.current(), Some(Goal::Journey(_)))
                    && self.loan_unit() == support::HEAVY))
        {
            self.specialists
                .observe(state, self.current(), self.fire.battle);
        }
        if !self.paused
            && !self.saw_lead
            && let Some(Goal::Role(Stage::Lead(id))) = self.current()
        {
            let (cell, other, _) = race(id);
            let occupants = state.occupants_at(cell);
            self.saw_lead = occupants.contains(&id) && !occupants.contains(&other);
        }
    }
}

impl Stage {
    pub(super) fn anchor(self) -> Cell {
        match self {
            Self::Race(id) | Self::Lead(id) | Self::Both(id) => race(id).0,
            Self::Column => COLUMN,
            Self::Engage | Self::Secure => DEFENDED,
            Self::Transfer => Cell::new(-7, -3),
            Self::Report => Cell::new(0, -2),
        }
    }
    pub(super) fn reached(self, world: &World, guide: &Guide) -> bool {
        let state = world.resource::<SimulationResource>().state();
        let at = |id, cell| {
            state
                .unit(id)
                .is_some_and(|u| u.is_on_map() && u.position() == cell)
        };
        match self {
            Self::Race(id) | Self::Lead(id) | Self::Both(id) => {
                let (cell, other, tick) = race(id);
                if ![id, other].into_iter().all(|u| {
                    state.has_player_order(u)
                        && state.order(u).is_some_and(|o| {
                            o.issued_at().value() == tick
                                && (o.destination() == Some(cell) || at(u, cell))
                        })
                }) {
                    return false;
                }
                match self {
                    Self::Race(_) => {
                        let out = world.resource::<CommandOutcome>();
                        out.player_order_revision > guide.order_revision
                            && !out.player_order_redeploy
                            && !out.player_order_append
                            && out.player_order_target == Some(cell)
                            && out.player_order.as_ref().is_some_and(|r| {
                                r.assigned.len() == 1
                                    && r.assigned
                                        .first()
                                        .is_some_and(|a| a.unit_id == id && a.destination == cell)
                            })
                    }
                    Self::Lead(_) => at(id, cell) && (guide.saw_lead || !at(other, cell)),
                    _ => at(id, cell) && at(other, cell),
                }
            }
            Self::Report => state.strength_report(HOME).is_some_and(|r| {
                r.observed_at > 52
                    && r.enemy.recon_cells > 0
                    && r.enemy.confidence() == ech_sim::StrengthConfidence::Reconnaissance
            }),
            Self::Engage => state
                .active_combat_at(DEFENDED)
                .and_then(|id| state.combat(id))
                .is_some_and(|c| {
                    c.attackers().any(|p| p.unit_id() == ARMOUR)
                        && c.participants().any(|p| p.unit_id() == UnitId::new(2004))
                }),
            Self::Secure => {
                at(ARMOUR, DEFENDED)
                    && state.control_at(DEFENDED)
                        == Some(TerritorialControl::Controlled(FactionId::SideA))
                    && state.active_combat_at(DEFENDED).is_none()
            }
            Self::Column => {
                guide.admitted.len() == 10
                    && guide.march_revision
                        == world.resource::<CommandOutcome>().player_order_revision
                    && guide.admitted.iter().all(|&(id, cell)| {
                        at(id, cell)
                            && state.occupants_at(cell).contains(&id)
                            && state.has_player_order(id)
                            && state.redeployment(id).is_none()
                            && state
                                .order(id)
                                .is_some_and(|o| o.status() == ech_sim::OrderStatus::Completed)
                    })
            }
            Self::Transfer => {
                parent(state, CORPS) == Some(RECEIVER)
                    && state.oob().formation(HOME).is_some_and(|f| {
                        !f.is_active()
                            && f.hq_unit()
                                .and_then(|u| state.unit(u))
                                .is_some_and(|hq| !hq.is_on_map())
                    })
                    && state.battalion_composition(CORPS).iter().sum::<u32>() == 12
            }
        }
    }

    pub(super) fn marker(self, world: &mut World) -> Option<Rect> {
        match self {
            Self::Transfer => crate::personnel_ui::assignment_picker(world, RECEIVER)
                .and_then(|id| entity_rect(world, id))
                .or_else(|| {
                    crate::command_cards::card_entity(world, RECEIVER)
                        .and_then(|id| entity_rect(world, id))
                })
                .or_else(|| unit_rect(world, UnitId::new(2593))),
            Self::Race(_) | Self::Engage => cell_rect(world, self.anchor()),
            _ if world.resource::<ClockControl>().is_paused() => {
                button_rect(world, ClockButtonAction::PauseToggle)
            }
            _ => cell_rect(world, self.anchor()),
        }
    }
}
