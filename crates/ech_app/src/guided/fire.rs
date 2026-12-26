//! Guided observations only. Commands, assignment, time and persistence all
//! pass through the normal controls, including the save worker and installer.
use super::*;
use ech_sim::{ArtilleryPhase, FireSupportPolicy as Policy, FrozenSimulation};

const REGIMENT_HQ: UnitId = UnitId::new(1060);
const DISTANT: UnitId = UnitId::new(1062);
const LIGHT: UnitId = UnitId::new(1061);
const MEDIUM: UnitId = UnitId::new(1064);
pub(super) const HEAVY: UnitId = UnitId::new(1071);
const SIEGE: UnitId = UnitId::new(1072);
const RESERVE: FormationId = FormationId::new(180);
const REGIMENT: FormationId = FormationId::new(170);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Stage {
    PolicySet(UnitId, Policy),
    Support,
    Empty,
    Deployed,
    Allocated,
    Save,
    Load,
    Continued,
}

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Goal::{Fire, Journey, Select};
    use Stage::*;
    use redeployment::Stage::{Assembled, Mode, Moving, Send};
    match key {
        "fire-organisation" => &[
            Step(
                Select(LIGHT),
                "Find a light Battalion",
                "Click U1061 at (0, 1). Read its 600 personnel, 12 guns, three batteries and 20 ammunition points.",
            ),
            Step(
                Fire(PolicySet(LIGHT, Policy::HoldFire)),
                "Withhold the guns",
                "Stay paused. Choose Hold fire in the inspector. Check the reason shown below the ammunition count.",
            ),
            Step(
                Fire(PolicySet(LIGHT, Policy::Automatic)),
                "Return to automatic support",
                "Choose Auto. U1061 may support 1st Division when a battle is in range.",
            ),
        ],
        "fire-compare" => &[
            Step(
                Select(LIGHT),
                "Inspect the unsupported attack",
                "Infantry U1001 has fought at (1, 2) without artillery. Click U1061 at (0, 1) and check its full ammunition stock.",
            ),
            Step(
                Fire(PolicySet(LIGHT, Policy::Priority)),
                "Give the next pulse priority",
                "Choose Priority. U1061 can now support the same fight. The other guns remain silent.",
            ),
            Step(
                Fire(Support),
                "Compare the next exchange",
                "Press Space. Watch U1061 spend two ammunition points. The battle inspector records attack support.",
            ),
        ],
        "fire-classes" => &[
            Step(
                Select(LIGHT),
                "Light artillery",
                "Click U1061 at (0, 1). Compare its 11 km reach and two deployment ticks with the following classes.",
            ),
            Step(
                Select(MEDIUM),
                "Medium artillery",
                "Click U1064 at (-1, 2). It takes four ticks to deploy and reaches 15 km.",
            ),
            Step(
                Select(HEAVY),
                "Heavy artillery",
                "Click U1071 at (-2, 3). This reserve reaches 23 km and needs eight deployment ticks.",
            ),
            Step(
                Select(SIEGE),
                "Super-heavy artillery",
                "Click U1072 at (-2, 1). It fires more powerfully but reaches only 18 km and takes twelve ticks to deploy.",
            ),
            Step(
                Fire(PolicySet(SIEGE, Policy::Defensive)),
                "Reserve for defence",
                "Choose Defend. Only a defending command may use these guns once they are assigned.",
            ),
        ],
        "fire-range" => &[
            Step(
                Select(DISTANT),
                "Start outside range",
                "Click U1062 at (-1, 1). The target (1, 2) is 15,122 m away, outside the amber 11 km outline.",
            ),
            Step(
                Select(LIGHT),
                "Check the closer position",
                "Click U1061 at (0, 1). The target at (1, 2) is 9,896 m away and inside this Battalion’s range.",
            ),
            Step(
                Fire(PolicySet(LIGHT, Policy::Preparation)),
                "Prepare the nearer guns",
                "Choose Prepare on U1061. It can fire on the opening attack pulse if the Division attacks within range.",
            ),
        ],
        "fire-regiment" => &[
            Step(
                Select(REGIMENT_HQ),
                "Inspect the Regiment HQ",
                "Click U1060 at (-3, 3). F170 has 300 HQ and support personnel, three light Battalions and one medium.",
            ),
            Step(
                Select(MEDIUM),
                "Check the medium Battalion",
                "Click U1064 at (-1, 2). Check the supporting command. All 48 guns belong to a Regiment under 1st Division.",
            ),
            Step(
                Fire(PolicySet(MEDIUM, Policy::Preparation)),
                "Set offensive preparation",
                "Choose Prepare. The medium Battalion stays within F170 and supports the Division on the opening attack pulse.",
            ),
        ],
        "fire-reserve" => &[
            Step(
                Select(HEAVY),
                "Inspect the Army reserve",
                "Click heavy U1071 at (-2, 3). It belongs to independent Regiment F180 and has no supporting assignment.",
            ),
            Step(
                Goal::Lend,
                "Lend the heavy Battalion",
                "Ctrl-right-click HQ U1090 at (-5, -1). Choose 1st Division if prompted and confirm the temporary loan.",
            ),
            Step(
                Goal::Return,
                "Return the guns",
                "Check the assignment to F110. Choose Preview dissolve and Confirm dissolve to return U1071 to F180.",
            ),
        ],
        "fire-ammo" => &[
            Step(
                Select(LIGHT),
                "Check the remaining rounds",
                "Click U1061 at (0, 1). This Battalion starts short of ammunition. A pulse costs two points.",
            ),
            Step(
                Fire(Empty),
                "Watch the last supported pulse",
                "Press Space. Watch the stock fall below two points. Support stops until deliveries cover a full pulse.",
            ),
        ],
        "fire-heavy" => &[
            Step(
                Select(HEAVY),
                "Move heavy artillery",
                "Click U1071 at (-2, 3). Check its eight deployment ticks before ordering transport.",
            ),
            Step(
                Journey(Mode),
                "Choose transport",
                "Choose Redeploy or press B while paused.",
            ),
            Step(
                Journey(Send(MARCH)),
                "Choose an assembly point",
                "Right-click the friendly cell at (-7, 6). U1071 must receive a strategic order.",
            ),
            Step(
                Journey(Moving),
                "Observe the journey",
                "Press Space and wait for the first edge. Moving guns cannot provide support.",
            ),
            Step(
                Journey(Assembled),
                "Wait through unloading",
                "Keep running. Arrival at (-7, 6) starts a separate deployment period.",
            ),
            Step(
                Fire(Deployed),
                "Wait for deployment",
                "Keep running until U1071 is Ready. The manual order still controls its position.",
            ),
        ],
        "fire-ai" => &[Step(
            Fire(Allocated),
            "Observe Country B",
            "Press Space. Watch the Balanced opponent assign independent reserve F280 to a Corps. You retain control of Country A.",
        )],
        "fire-reload" => &[
            Step(
                Select(LIGHT),
                "Inspect a live commitment",
                "Click U1061 at (0, 1). Note its ammunition, battle and rounds fired. Stay paused.",
            ),
            Step(
                Fire(Save),
                "Save the battle",
                "Choose Menu, then Save Game. Enter a new name, click Save and close the notice. Close Menu if it stays open.",
            ),
            Step(
                Fire(Load),
                "Load the same file",
                "Choose Menu, then Load Game. Pick the file you just saved, click Load saved game and close the notice.",
            ),
            Step(
                Fire(Continued),
                "Continue the same mission",
                "The saved battle and inventory match. Press Space. Wait for U1061 to support the next exchange.",
            ),
        ],
        _ => &[],
    }
}

impl Stage {
    pub(super) fn reached(self, world: &World, guide: &Guide) -> bool {
        let state = world.resource::<SimulationResource>().state();
        match self {
            Self::PolicySet(id, policy) => {
                world.resource::<MapSelection>().single_selected_unit() == Some(id)
                    && state
                        .artillery_status(id)
                        .is_some_and(|s| s.policy == policy)
                    && match id {
                        LIGHT
                            if guide
                                .steps
                                .first()
                                .is_some_and(|s| s.0 == Goal::Select(DISTANT)) =>
                        {
                            state.artillery_in_range(DEFENDED).contains(&LIGHT)
                                && !state
                                    .artillery_in_range(DEFENDED)
                                    .contains(&UnitId::new(1062))
                        }
                        MEDIUM => {
                            parent(state, REGIMENT) == Some(FIRST)
                                && (61..=64).all(|slot| {
                                    state
                                        .artillery_status(UnitId::new(1000 + slot))
                                        .is_some_and(|s| {
                                            s.operational_guns == 12 && s.assignment == Some(FIRST)
                                        })
                                })
                        }
                        _ => true,
                    }
            }
            Self::Support | Self::Continued => state.artillery_status(LIGHT).is_some_and(|s| {
                s.pulses > guide.fire.opening_pulses
                    && guide
                        .fire
                        .battle
                        .and_then(|id| state.fire_support_report(id))
                        .is_some_and(|report| report.attack > 0 && report.tick > guide.fire.tick)
            }),
            Self::Empty => guide.fire.exhausted,
            Self::Deployed => {
                state
                    .artillery_status(HEAVY)
                    .is_some_and(|s| s.phase == ArtilleryPhase::Ready)
                    && state.has_player_order(HEAVY)
                    && state.occupants_at(MARCH).contains(&HEAVY)
                    && guide.fire.deploying
            }
            Self::Allocated => {
                state.opponent().is_some()
                    && parent(state, FormationId::new(280))
                        .and_then(|id| state.oob().formation(id))
                        .is_some_and(|f| {
                            f.kind() == ech_sim::FormationKind::ArmyCorps
                                && f.faction() == FactionId::SideB
                        })
            }
            Self::Save => guide.fire.checkpoint.is_some(),
            Self::Load => false, // completed only by a validated replacement session
        }
    }
    pub(super) fn marker(self, world: &mut World) -> Option<Rect> {
        match self {
            Self::PolicySet(_, policy) => crate::operational_ui::fire_policy_button(world, policy)
                .and_then(|id| entity_rect(world, id)),
            Self::Save | Self::Load => menu_rect(world),
            _ => button_rect(world, ClockButtonAction::PauseToggle),
        }
    }
}

fn menu_rect(world: &mut World) -> Option<Rect> {
    let id = world
        .query::<(Entity, &crate::hud::HudAction)>()
        .iter(world)
        .find_map(|(id, a)| matches!(a, crate::hud::HudAction::Menu).then_some(id))?;
    entity_rect(world, id)
}

#[derive(Default)]
pub(super) struct Evidence {
    tick: u64,
    opening_pulses: u64,
    pub(super) battle: Option<ech_sim::CombatId>,
    deploying: bool,
    exhausted: bool,
    checkpoint: Option<(String, String)>,
}

impl Evidence {
    pub(super) fn opening(state: &GameState) -> Self {
        Self {
            tick: state.clock().elapsed().value(),
            opening_pulses: state.artillery_status(LIGHT).map_or(0, |s| s.pulses),
            battle: state.active_combat_at(DEFENDED),
            ..default()
        }
    }
    pub(super) fn reset(&mut self) {
        self.checkpoint = None;
        self.deploying = false;
        self.exhausted = false;
    }
    pub(super) fn observe(&mut self, state: &GameState) {
        // A brief deployment or empty magazine can fall between render frames.
        self.deploying |= state
            .artillery_status(HEAVY)
            .is_some_and(|s| s.phase == ArtilleryPhase::Deploying)
            && state.occupants_at(MARCH).contains(&HEAVY);
        self.exhausted |= state
            .artillery_status(LIGHT)
            .is_some_and(|s| s.pulses > self.opening_pulses && s.ammunition < 2);
    }
}

impl Guide {
    pub(super) fn reserve_lesson(&self) -> bool {
        self.steps
            .first()
            .is_some_and(|s| s.0 == Goal::Select(HEAVY))
            && self.steps.iter().any(|s| s.0 == Goal::Lend)
    }
    pub(super) fn loan_unit(&self) -> UnitId {
        if self
            .steps
            .first()
            .is_some_and(|s| s.0 == Goal::Select(support::HEAVY))
        {
            support::HEAVY
        } else if self.reserve_lesson() {
            HEAVY
        } else {
            LOAN
        }
    }
    pub(super) fn loan_origin(&self) -> FormationId {
        if self.loan_unit() == support::HEAVY {
            FormationId::new(186)
        } else if self.reserve_lesson() {
            RESERVE
        } else {
            SECOND
        }
    }
}

/// Check only a successful write at this lesson's paused command boundary.
/// This evidence is client-local and never enters a save or controls a command.
pub(crate) fn saved(world: &mut World, name: &str, tick: u64) {
    if !world
        .get_resource::<Guide>()
        .is_some_and(|g| g.current() == Some(Goal::Fire(Stage::Save)) && !g.paused)
    {
        return;
    }
    let state = world.resource::<SimulationResource>().state();
    if state.clock().elapsed().value() == tick
        && (if world.resource::<Guide>().key == "industry-reload" {
            industry::reload_ready(state)
        } else if workflow(world.resource::<Guide>().key) == "design-reload" {
            design::reload_ready(state)
        } else if specialist_reload(state) {
            support::first_duty(state)
        } else {
            state
                .artillery_status(LIGHT)
                .is_some_and(|s| s.combat.is_some())
        })
        && let Ok(digest) = FrozenSimulation::capture(state).and_then(|s| s.canonical_digest())
    {
        world.resource_mut::<Guide>().fire.checkpoint = Some((name.into(), digest));
    }
}

pub(crate) fn matching_reload(world: &World, name: &str, state: &GameState) -> bool {
    let Some(guide) = world.get_resource::<Guide>() else {
        return false;
    };
    guide.current() == Some(Goal::Fire(Stage::Load))
        && !guide.paused
        && guide.observed.iter().take(guide.index).all(|seen| *seen)
        && guide
            .fire
            .checkpoint
            .as_ref()
            .is_some_and(|(file, digest)| {
                file == name
                    && FrozenSimulation::capture(state)
                        .and_then(|s| s.canonical_digest())
                        .is_ok_and(|value| &value == digest)
            })
}

fn specialist_reload(state: &GameState) -> bool {
    state.support_status(support::HEAVY).is_some()
}
pub(crate) fn reload_lesson(world: &World, name: &str, state: &GameState) -> Option<&'static str> {
    matching_reload(world, name, state).then(|| world.resource::<Guide>().key)
}

pub(crate) fn resumed(world: &mut World, key: &str) {
    let Ok(review) = Review::from_launch(key, FactionId::SideA, false) else {
        return;
    };
    if key == "support-reload" {
        super::super::focus_support_review(world, FIRST, ech_sim::SupportReview::Reload);
    } else if key == "fire-reload" {
        super::super::focus_fire_review(world, FIRST, ech_sim::FireReview::Reload);
    }
    super::start(world, review);
    let mut guide = world.resource_mut::<Guide>();
    guide.index = guide
        .steps
        .iter()
        .position(|s| s.0 == Goal::Fire(Stage::Load))
        .map_or(0, |i| i + 1);
    let index = guide.index;
    guide
        .observed
        .iter_mut()
        .take(index)
        .for_each(|v| *v = true);
}

/// The opt-in native capture clicks actual rendered controls. It injects the
/// name into the text field and never writes outside an isolated save root.
pub(super) fn persistence_input(
    world: &mut World,
    goal: Goal,
    directory: &std::path::Path,
) -> bool {
    use crate::save_load as files;
    let name = if world.resource::<Guide>().key == "industry-reload" {
        "Equipment continuation"
    } else if workflow(world.resource::<Guide>().key) == "design-reload" {
        "Formation library"
    } else if specialist_reload(world.resource::<SimulationResource>().state()) {
        "Specialist continuation"
    } else {
        "Artillery continuation"
    };
    assert!(
        std::env::var_os("ECH_SAVE_DIRECTORY").is_some(),
        "Native save probe requires an isolated directory"
    );
    let modal = world.resource::<files::SaveLoad>().blocks_gameplay();
    let menu = world.resource::<HudLayout>().visible(HudPanel::Menu);

    let rect = if modal {
        if files::probe_loaded_notice(world) || files::probe_saved_notice(world) {
            crate::hud_probe::save_screenshot(
                world,
                directory.join(if files::probe_loaded_notice(world) {
                    "loaded.ppm"
                } else {
                    "saved.ppm"
                }),
            );
            crate::hud_probe::rendered_button(world, "Close [Esc]")
                .and_then(|id| entity_rect(world, id))
        } else if let Some(id) = crate::hud_probe::rendered_button(world, "Save") {
            files::probe_enter_save_name(world, name);
            entity_rect(world, id)
        } else {
            crate::hud_probe::rendered_button(world, "Load saved game")
                .or_else(|| files::named_load_button(world, name))
                .and_then(|id| entity_rect(world, id))
        }
    } else if menu {
        match goal {
            Goal::Fire(Stage::Save) if world.resource::<Guide>().fire.checkpoint.is_none() => {
                button_rect(world, crate::session::Action::Save)
            }
            Goal::Fire(Stage::Load) => button_rect(world, crate::session::Action::Load),
            _ => menu_rect(world),
        }
    } else {
        menu_rect(world)
    };
    if let Some(rect) = rect {
        probe_point(world, rect.center(), None);
        world
            .resource_mut::<crate::session::ReviewBrowserProbe>()
            .settle = 10;
    }
    false
}
