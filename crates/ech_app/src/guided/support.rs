//! Observe physical units and actual combat reports at the gameplay boundary.
//! Brief arrivals and deployments may happen between presentation frames.
use super::*;
use ech_sim::ArtilleryPhase;

pub(super) const HEAVY: UnitId = UnitId::new(1085);
const LIGHT_AA: UnitId = UnitId::new(1082);
const HEAVY_AA: UnitId = UnitId::new(1086);
const SUPPORT_HQ: UnitId = UnitId::new(1080);
const GUN: UnitId = UnitId::new(1061);
const AT: UnitId = UnitId::new(1081);
const ENGINEER: UnitId = UnitId::new(1083);
const RIFLES: UnitId = UnitId::new(1001);
const EXIT: Cell = Cell::new(-1, -15);
const POSITION: Cell = Cell::new(0, 2);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Stage {
    Attack,
    Organic,
    Release,
    Assisted,
    Lead,
    Both,
    Prepared,
    Inspect(UnitId),
    Deployed,
    Continued,
}

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Goal::{Fire, Journey, Select, Support};
    use Stage::*;
    use redeployment::Stage::{Assembled, Mode, Moving, Send};
    match key {
        "support-armour" => &[
            Step(
                Select(RIFLES),
                "Face the armoured Battalion",
                "Stay paused. Click infantry U1001 at (0, 2). Light armour U2004 is across the border.",
            ),
            Step(
                Support(Attack),
                "Order the attack",
                "Right-click the enemy cell at (1, 2). U1001 must enter the battle against U2004.",
            ),
            Step(
                Support(Organic),
                "Watch the first exchange",
                "Press Space. At tick 164 the Regiment’s own anti-tank weapons reduce armoured return fire by two points. Check Atk AT in the battle.",
            ),
        ],
        "support-at" => &[
            Step(
                Select(AT),
                "Inspect the held guns",
                "Click light anti-tank U1081 at (0, 3). Its manual order kept it out of the first exchange. Atk AT was two.",
            ),
            Step(
                Support(Release),
                "Release the manual hold",
                "Stay paused. Click Resume plan to make U1081 available to 1st Division for the next exchange.",
            ),
            Step(
                Support(Assisted),
                "Compare the same battle",
                "Press Space. At tick 168 look for one duty on U1081. The battle’s Atk AT increases from two to seven.",
            ),
        ],
        "support-loan" => &[
            Step(
                Select(HEAVY),
                "Inspect the independent reserve",
                "Click heavy anti-tank U1085 at (0, 0). Its 45 guns belong to independent Regiment F186.",
            ),
            Step(
                Goal::Lend,
                "Lend the Battalion",
                "Ctrl-right-click HQ U1090 at (-5, -1). Choose 1st Division if prompted and confirm the temporary loan.",
            ),
            Step(
                Goal::Return,
                "Return the Battalion",
                "Check the assignment to F110. Click Preview dissolve and Confirm dissolve. All 45 guns must return to F186.",
            ),
        ],
        "support-crossing" => &[
            Step(
                Support(Lead),
                "Compare two river crossings",
                "Press Space. Both infantry orders start at tick 160. Watch U1001 cross with U1083’s help from (-2, -14) in 12 ticks.",
            ),
            Step(
                Support(Both),
                "Watch the second arrival",
                "Keep running. U1007 crosses from (-2, -15) in 18 ticks. Both Battalions finish stacked at (-1, -15).",
            ),
        ],
        "support-defence" => &[
            Step(
                Select(ENGINEER),
                "Check the defending team",
                "Click engineers U1083 at (-1, 3). Their local recipient is U1001, under attack at (0, 2).",
            ),
            Step(
                Support(Prepared),
                "Watch the prepared position",
                "Press Space. Look for one duty on U1083 and Eng +4 in the battle at (0, 2) after the first exchange.",
            ),
        ],
        "support-aa" => &[
            Step(
                Support(Inspect(LIGHT_AA)),
                "Inspect light anti-air",
                "Click U1082 at (-2, 4). Read the rating of 60 and 57 available guns. The rating is reserved for future air combat.",
            ),
            Step(
                Support(Inspect(HEAVY_AA)),
                "Compare heavy anti-air",
                "Click U1086 at (-2, 5). Its 24 guns rate 100 and take six ticks to deploy. Air combat is reserved for a future system.",
            ),
        ],
        "support-division" => &[
            Step(
                Select(SUPPORT_HQ),
                "Find the support Regiment",
                "Click HQ U1080 at (-3, 4). Regiment F185 belongs to 1st Division, F110.",
            ),
            Step(
                Support(Inspect(AT)),
                "Identify the anti-tank command",
                "Click U1081 at (-1, 4). Check that its supporting command is 1st Division.",
            ),
            Step(
                Support(Inspect(ENGINEER)),
                "Check engineering support",
                "Click U1083 at (-1, 3). It supports the same Division and can help one local recipient at a time.",
            ),
            Step(
                Support(Inspect(GUN)),
                "Compare indirect fire",
                "Click light artillery U1061 at (0, 1). Its own Regiment also supports F110. Check its separate ammunition and fire policy.",
            ),
        ],
        "support-transport" => &[
            Step(
                Select(HEAVY),
                "Move the heavy guns",
                "Click U1085 at (0, 0). Count 45 heavy anti-tank guns. They need five ticks to deploy after unloading.",
            ),
            Step(
                Journey(Mode),
                "Choose strategic transport",
                "Stay paused. Click Redeploy or press B.",
            ),
            Step(
                Journey(Send(MARCH)),
                "Choose the assembly point",
                "Right-click the friendly cell at (-7, 6) to order strategic redeployment.",
            ),
            Step(
                Journey(Moving),
                "Follow the transport",
                "Press Space. Wait for the first edge. U1085 cannot support a battle in transit.",
            ),
            Step(
                Journey(Assembled),
                "Wait for unloading",
                "Keep running through assembly at (-7, 6). Watch the status change to Deploying.",
            ),
            Step(
                Support(Deployed),
                "Check the guns after arrival",
                "Keep running until all 45 guns are deployed. The manual hold still protects your order.",
            ),
        ],
        "support-reload" => &[
            Step(
                Select(AT),
                "Inspect the first commitment",
                "Stay paused. Click U1081 at (0, 3). One duty is complete and the Battalion is recovering.",
            ),
            Step(
                Fire(fire::Stage::Save),
                "Save the battle",
                "Choose Menu, then Save Game. Enter a new name, click Save and close the notice. Close Menu if it stays open.",
            ),
            Step(
                Fire(fire::Stage::Load),
                "Load the same file",
                "Choose Menu, then Load Game. Pick the file you just saved, click Load saved game and close the notice.",
            ),
            Step(
                Support(Continued),
                "Resume the same battle",
                "The battle and equipment match. Press Space. At tick 168 U1081 should complete its second duty.",
            ),
        ],
        _ => &[],
    }
}

#[derive(Default)]
pub(super) struct Evidence {
    lead: bool,
    both: bool,
    deploying: bool,
    pulse: Option<Stage>,
}

/// Summarise the observed step even if the clock has since moved on.
/// Only called after all required observations, including any reload.
pub(super) fn result(guide: &Guide) -> Option<&'static str> {
    use Stage::*;
    match guide.steps.last()?.0 {
        Goal::Support(Organic) => Some(
            "At tick 164 the Regiment reduced armoured return fire by two points without specialist help.",
        ),
        Goal::Support(Assisted) => Some(
            "U1081 joined the same battle at tick 168. The reduction rose from two points to seven.",
        ),
        Goal::Return if guide.loan_unit() == HEAVY => {
            Some("U1085 returned to independent command with all 45 guns.")
        }
        Goal::Support(Both) => Some(
            "U1001 arrived after 12 ticks. U1007 took 18. One engineering duty saved six ticks.",
        ),
        Goal::Support(Prepared) => {
            Some("U1083 completed one duty and added four defence points at tick 164.")
        }
        Goal::Support(Inspect(HEAVY_AA)) => {
            Some("The light and heavy ratings were 60 and 100. No air missions took place.")
        }
        Goal::Support(Inspect(GUN)) => {
            Some("Anti-tank, engineers and artillery all reported to 1st Division.")
        }
        Goal::Support(Deployed) => {
            Some("U1085 finished deployment with 45 guns. Resume plan releases the manual hold.")
        }
        Goal::Support(Continued) => {
            Some("The restored U1081 completed its second duty at tick 168 in the same battle.")
        }
        _ => None,
    }
}

pub(super) fn first_duty(state: &GameState) -> bool {
    state.clock().elapsed().value() == 164
        && state
            .active_combat_at(DEFENDED)
            .and_then(|id| state.combat_support_report(id))
            .is_some_and(|r| {
                r.tick == 164 && r.attacker_at == 7 && r.attacker_specialist == Some(AT)
            })
        && state
            .support_status(AT)
            .is_some_and(|s| s.duties == 1 && s.phase == ArtilleryPhase::Recovering)
}

impl Evidence {
    pub(super) fn observe(
        &mut self,
        state: &GameState,
        stage: Option<Goal>,
        battle: Option<ech_sim::CombatId>,
    ) {
        let tick = state.clock().elapsed().value();
        match stage {
            Some(Goal::Support(Stage::Lead | Stage::Both)) => {
                let units = state.occupants_at(EXIT);
                let peer = units.contains(&UnitId::new(1007));
                if tick == 172 {
                    self.lead = units.contains(&RIFLES)
                        && !peer
                        && state
                            .support_status(ENGINEER)
                            .is_some_and(|s| s.duties == 1);
                }
                if tick == 178 {
                    self.both = self.lead && units.contains(&RIFLES) && peer;
                }
            }
            Some(Goal::Journey(_) | Goal::Support(Stage::Deployed)) => {
                self.deploying |= state.occupants_at(MARCH).contains(&HEAVY)
                    && state
                        .support_status(HEAVY)
                        .is_some_and(|s| s.phase == ArtilleryPhase::Deploying);
            }
            Some(Goal::Support(
                stage @ (Stage::Organic | Stage::Prepared | Stage::Assisted | Stage::Continued),
            )) => {
                let target = if stage == Stage::Prepared {
                    POSITION
                } else {
                    DEFENDED
                };
                let Some(id) = state.active_combat_at(target) else {
                    return;
                };
                let Some(r) = state.combat_support_report(id).filter(|r| r.tick == tick) else {
                    return;
                };
                let observed = match stage {
                    Stage::Organic => {
                        tick == 164 && r.attacker_at == 2 && r.attacker_specialist.is_none()
                    }
                    Stage::Prepared => {
                        tick == 164
                            && r.prepared_defence == 4
                            && r.engineer == Some(ENGINEER)
                            && state
                                .support_status(ENGINEER)
                                .is_some_and(|s| s.duties == 1)
                    }
                    _ => {
                        tick == 168
                            && Some(id) == battle
                            && r.attacker_at == 7
                            && r.attacker_specialist == Some(AT)
                            && state.support_status(AT).is_some_and(|s| {
                                s.duties == if stage == Stage::Continued { 2 } else { 1 }
                            })
                    }
                };
                if observed {
                    self.pulse = Some(stage);
                }
            }
            _ => {}
        }
    }
}

impl Stage {
    pub(super) fn reached(self, world: &World, guide: &Guide) -> bool {
        let state = world.resource::<SimulationResource>().state();
        let evidence = &guide.specialists;
        match self {
            Self::Attack => {
                state.has_player_order(RIFLES)
                    && state
                        .active_combat_at(DEFENDED)
                        .and_then(|id| state.combat(id))
                        .is_some_and(|c| {
                            c.attackers().any(|p| p.unit_id() == RIFLES)
                                && c.participants().any(|p| p.unit_id() == UnitId::new(2004))
                        })
            }
            Self::Release => {
                !state.has_player_order(AT)
                    && state
                        .active_combat_at(DEFENDED)
                        .and_then(|id| state.combat_support_report(id))
                        .is_some_and(|r| {
                            r.tick == 164 && r.attacker_at == 2 && r.attacker_specialist.is_none()
                        })
                    && state
                        .support_status(AT)
                        .is_some_and(|s| s.unavailable.is_none() && s.assignment == Some(FIRST))
            }
            Self::Organic | Self::Assisted | Self::Continued | Self::Prepared => {
                evidence.pulse == Some(self)
            }
            Self::Lead => evidence.lead,
            Self::Both => evidence.both,
            Self::Inspect(id) => {
                world.resource::<MapSelection>().single_selected_unit() == Some(id)
                    && match id.value() {
                        1082 | 1086 => state.air_defence_status(id).is_some_and(|a| {
                            a.available == a.rated
                                && a.support.duties == 0
                                && (a.rated, a.support.operational_equipment)
                                    == if id.value() == 1082 {
                                        (60, 57)
                                    } else {
                                        (100, 24)
                                    }
                        }),
                        _ => state.support_command(id) == Some(FIRST),
                    }
            }
            Self::Deployed => {
                evidence.deploying
                    && state.has_player_order(HEAVY)
                    && state.occupants_at(MARCH).contains(&HEAVY)
                    && state.support_status(HEAVY).is_some_and(|s| {
                        s.phase == ArtilleryPhase::Ready && s.operational_equipment == 45
                    })
            }
        }
    }
    pub(super) fn anchor(self, state: &GameState) -> Option<Cell> {
        match self {
            Self::Inspect(id) => state.unit(id).map(|u| u.position()),
            Self::Lead | Self::Both => Some(EXIT),
            Self::Prepared => Some(POSITION),
            Self::Deployed => Some(MARCH),
            _ => Some(DEFENDED),
        }
    }
    pub(super) fn marker(self, world: &mut World) -> Option<Rect> {
        match self {
            Self::Attack => cell_rect(world, DEFENDED),
            Self::Release => button_rect(world, ToolbarAction::ResumePlan),
            Self::Inspect(id) => unit_rect(world, id),
            _ => button_rect(world, ClockButtonAction::PauseToggle),
        }
    }
}
