//! A lesson observes local edits and the resulting country-owned immutable
//! records. No step creates a design, changes gun policy or cancels combat.
use super::*;
use crate::designer::{self, Action};
use ech_sim::{
    BattalionType, CompanyAllocation, CompanyKind, FormationKind, TemplateId, TemplateKey,
};

const GUN: UnitId = UnitId::new(1061);
const LEAD: UnitId = UnitId::new(1001);
const ORIGINAL: TemplateKey = TemplateKey {
    id: TemplateId(1),
    version: 1,
};
const COPY: TemplateKey = TemplateKey {
    id: TemplateId(2),
    version: 1,
};
const UPDATED: TemplateKey = TemplateKey {
    id: TemplateId(2),
    version: 2,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Stage {
    Edit(Action, usize),
    Publish(TemplateKey),
    Named,
    Target,
    Halt,
    Held,
    Inspect,
}

const fn edit(action: Action, count: usize, title: &'static str, body: &'static str) -> Step {
    Step(Goal::Design(Stage::Edit(action, count)), title, body)
}
const OPEN: Step = edit(
    Action::Open,
    0,
    "Open Templates",
    "Choose Templates on the top strip or press F2. This library belongs to your country in this game.",
);
const DIV: Step = edit(
    Action::New(FormationKind::Division),
    0,
    "Start a Division",
    "Choose Division. Its HQ already has a personnel cost.",
);
const GROUP: Step = edit(
    Action::Group(FormationKind::Regiment),
    2,
    "Add a Regiment",
    "Choose + Regiment. New Battalions now belong to this Regiment.",
);
const REG: Step = edit(
    Action::New(FormationKind::Regiment),
    0,
    "Start a Regiment",
    "Choose Regiment. Check the cost of its HQ before adding troops.",
);
const ONE: Step = edit(
    Action::Add(BattalionType::Infantry),
    1,
    "Add infantry",
    "Choose Infantry. The slot adds a full Battalion to the quote.",
);
const TWO: Step = edit(
    Action::Add(BattalionType::Infantry),
    2,
    "Add a second Battalion",
    "Choose Infantry again. Each slot has its own identity.",
);
const THREE: Step = edit(
    Action::Add(BattalionType::Infantry),
    3,
    "Complete the Regiment",
    "Add a third Infantry Battalion. The HQ is charged once.",
);
const SAVE: Step = Step(
    Goal::Design(Stage::Publish(ORIGINAL)),
    "Save version one",
    "Click Save. The country library records this design. No personnel or equipment leave the reserve.",
);
const COPY_IT: Step = edit(
    Action::Duplicate,
    0,
    "Duplicate the design",
    "Choose Duplicate. The independent copy keeps the original pinned for comparison.",
);
const SUPPORT: Step = edit(
    Action::Support,
    0,
    "Open support slots",
    "Choose Support. Each company adds one establishment to this Regiment.",
);
const GUNS: Action = Action::Add(BattalionType::LightArtillery);

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Action::*;
    use BattalionType::*;
    use FormationKind::*;
    use Goal::{Design, Fire, Select as Pick};
    use Stage::*;
    match key {
        "ux-library" => {
            const {
                &[edit(
                    Open,
                    0,
                    "Find Templates",
                    "Click Templates on the strategic strip. If the library is already open, close it first.",
                )]
            }
        }
        "ux-infantry" => const { &[OPEN, DIV, GROUP, ONE, TWO, THREE, SAVE] },
        "ux-brigade" => {
            const {
                &[
                    OPEN,
                    DIV,
                    edit(
                        Group(Brigade),
                        2,
                        "Add a Brigade",
                        "Choose Brigade under the Division.",
                    ),
                    edit(
                        Expand(ech_sim::TemplateSlotId(2)),
                        0,
                        "Open the Brigade",
                        "Click the expansion control on the Brigade column.",
                    ),
                    edit(
                        Group(Regiment),
                        3,
                        "Nest a Regiment",
                        "Choose Regiment inside the expanded Brigade.",
                    ),
                    edit(
                        Add(MotorisedInfantry),
                        1,
                        "Equip the Regiment",
                        "Add Motorised infantry and check the cost of three headquarters.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-regiment" => {
            const {
                &[
                    OPEN,
                    REG,
                    ONE,
                    TWO,
                    THREE,
                    edit(
                        Rename,
                        0,
                        "Name the Regiment",
                        "Select the name field to replace its default title.",
                    ),
                    Step(
                        Design(Named),
                        "Give it a name",
                        "Type a new name and press Enter to confirm.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-division" => {
            const {
                &[
                    OPEN,
                    DIV,
                    GROUP,
                    ONE,
                    edit(
                        Add(LightArmour),
                        2,
                        "Mix the Regiment",
                        "Choose Light armour. Compare the equipment and mobility requirements.",
                    ),
                    edit(
                        Root,
                        0,
                        "Return to Division",
                        "Select the Division at the top of the hierarchy to add direct support.",
                    ),
                    edit(
                        GUNS,
                        1,
                        "Add direct artillery",
                        "Choose Light artillery here. This Battalion reports directly to the Division.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-guns" => {
            const {
                &[
                    OPEN,
                    DIV,
                    GROUP,
                    edit(
                        GUNS,
                        1,
                        "Start a gun Regiment",
                        "Add Light artillery. Each Battalion requires twelve guns.",
                    ),
                    edit(
                        GUNS,
                        2,
                        "Second Battalion",
                        "Add Light artillery again for 24 guns.",
                    ),
                    edit(
                        GUNS,
                        3,
                        "Third Battalion",
                        "Add Light artillery for 36 guns.",
                    ),
                    edit(
                        GUNS,
                        4,
                        "Fourth Battalion",
                        "Add Light artillery for 48 guns.",
                    ),
                    edit(
                        GUNS,
                        5,
                        "Fifth Battalion",
                        "Add Light artillery for 60 guns. Now repeat the entire Regiment.",
                    ),
                    edit(
                        RepeatGroup,
                        3,
                        "Ten Battalions",
                        "Repeat the Regiment. Its copy includes five new slots and another HQ.",
                    ),
                    edit(
                        RepeatGroup,
                        4,
                        "Fifteen Battalions",
                        "Repeat again. The Division now needs 180 guns.",
                    ),
                    edit(
                        RepeatGroup,
                        5,
                        "Twenty Battalions",
                        "Repeat again for four Regiments and 240 guns.",
                    ),
                    edit(
                        RepeatGroup,
                        6,
                        "Twenty-five Battalions",
                        "Repeat once more. Five Regiments need 300 guns. Review the warnings before saving.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-compare" => {
            const {
                &[
                    OPEN,
                    REG,
                    ONE,
                    TWO,
                    THREE,
                    SAVE,
                    COPY_IT,
                    SUPPORT,
                    edit(
                        Company(CompanyKind::Mortar),
                        1,
                        "Reinforce the copy",
                        "Add Mortar. Compare the additional 128 people and twelve mortars against the original.",
                    ),
                    Step(
                        Design(Publish(UPDATED)),
                        "Save the change",
                        "Save version two of the copy. The original Regiment stays at version one.",
                    ),
                ]
            }
        }
        "design-allocation" => {
            const {
                &[
                    OPEN,
                    REG,
                    ONE,
                    TWO,
                    THREE,
                    SUPPORT,
                    edit(
                        Company(CompanyKind::AntiTank),
                        1,
                        "Retain twelve guns",
                        "Add Anti-tank. It starts centrally with 120 people and twelve guns.",
                    ),
                    edit(
                        Allocate(0),
                        0,
                        "Share twelve guns",
                        "Switch Central to Distributed. Each Battalion receives four guns. Total cost stays the same.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-brigade" => {
            const {
                &[
                    OPEN,
                    DIV,
                    edit(
                        Group(Brigade),
                        2,
                        "Create a Brigade",
                        "Add a Brigade inside the Division. Keep it selected.",
                    ),
                    edit(
                        Group(Regiment),
                        3,
                        "Nest a Regiment",
                        "Add a Regiment inside the Brigade. Check the three HQ costs.",
                    ),
                    edit(
                        Add(MotorisedInfantry),
                        1,
                        "Equip the Regiment",
                        "Add Motorised infantry to the Regiment. Its equipment appears in the Division total.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-reload" => {
            const {
                &[
                    OPEN,
                    REG,
                    ONE,
                    SAVE,
                    COPY_IT,
                    edit(
                        Close,
                        0,
                        "Close Designer",
                        "Choose Close. Both versions are now in this game. Save the whole session next.",
                    ),
                    Step(
                        Fire(fire::Stage::Save),
                        "Save the game",
                        "Choose Menu, Save Game. Enter a new name, save and close the notice and menu.",
                    ),
                    Step(
                        Fire(fire::Stage::Load),
                        "Restore the game",
                        "Choose Menu, Load Game. Pick the same file, load and close the notice.",
                    ),
                    OPEN,
                    edit(
                        Load(COPY),
                        0,
                        "Check the copy",
                        "Open the second Regiment. Compare its slot and personnel with the original.",
                    ),
                ]
            }
        }
        "design-fire" => &[
            Step(
                Pick(GUN),
                "Find the guns",
                "Select U1061 at (0, 1). Keep the clock paused. The battle at (1, 2) is two hexes away.",
            ),
            Step(
                Fire(fire::Stage::PolicySet(
                    GUN,
                    ech_sim::FireSupportPolicy::Automatic,
                )),
                "Enable support",
                "Choose Auto in the inspector. Gold markers show eligible battles. Leave the Attack tool off.",
            ),
            Step(
                Design(Target),
                "Assign indirect fire",
                "Right-click the gold battle marker above (1, 2). The order should leave U1061 in place.",
            ),
            Step(
                Fire(fire::Stage::Support),
                "Watch the exchange",
                "Press Space. The guns must spend ammunition and contribute to this battle without moving.",
            ),
        ],
        "design-halt" => &[
            Step(
                Pick(LEAD),
                "Select the attacker",
                "Select U1001 at (0, 2). It is already attacking the next hex.",
            ),
            Step(
                Design(Halt),
                "Cancel the assault",
                "Click Halt in the command bar. The attacker stays at its origin under manual control.",
            ),
            Step(
                Design(Held),
                "Check the hold",
                "Press Space and watch through the next exchange. Resume plan can release the hold later.",
            ),
        ],
        "design-marker" => &[Step(
            Design(Inspect),
            "Inspect the battle",
            "Left-click the battle marker above (1, 2). Read the forces on each side in the battle inspector.",
        )],
        _ => &[],
    }
}

pub(super) fn reload_ready(state: &GameState) -> bool {
    let library = state.templates();
    library
        .get(ORIGINAL)
        .zip(library.get(COPY))
        .is_some_and(|(a, b)| {
            a.owner == b.owner && a.draft.groups == b.draft.groups && a.summary == b.summary
        })
}

/// Show only figures read at the successful observation boundary.
pub(super) fn result(world: &World, guide: &Guide) -> Option<String> {
    if !workflow(guide.key).starts_with("design-")
        && !matches!(guide.key, "ux-infantry" | "ux-library" | "ux-brigade")
    {
        return None;
    }
    let state = world.resource::<SimulationResource>().state();
    match workflow(guide.key) {
        "ux-library" => Some(
            "Choose a Regiment, Brigade or Division. You can also use F2 to return here.".into(),
        ),
        "design-fire" => {
            let report = state.fire_support_report(guide.fire.battle?)?;
            let gun = state.artillery_status(GUN)?;
            Some(format!(
                "At tick {} the attack received {} fire support. U1061 has {} ammunition remaining.",
                report.tick, report.attack, gun.ammunition
            ))
        }
        "design-marker" => Some(format!(
            "Battle {} opened at (1, 2). Switch sides in the inspector to see each roster.",
            guide.fire.battle?
        )),
        "design-halt" => Some(format!(
            "At tick {} U1001 is still at (0, 2) under manual control. Use Resume plan to release it.",
            state.clock().elapsed().value()
        )),
        _ => {
            let item = state.templates().get(designer::selected(world)?)?;
            let quote = &item.summary;
            let people = quote.personnel.total();
            Some(match workflow(guide.key) {
                "design-guns" => format!(
                    "Saved {} Battalions with {} guns and {} personnel. Review supply and command warnings.",
                    quote.battalions, quote.artillery_guns, people
                ),
                "design-reload" => format!(
                    "Both IDs restored. The copy has the same slots and all {people} required personnel."
                ),
                "design-compare" => format!(
                    "Copy v{} needs {} more people than the original. See Equipment for the additional mortars.",
                    item.key.version,
                    i128::from(people)
                        - i128::from(state.templates().get(ORIGINAL)?.summary.personnel.total())
                ),
                "design-allocation" => format!(
                    "Saved one company of {} people. Select Support and Shares to inspect the split.",
                    quote.company_personnel.total()
                ),
                _ => format!(
                    "Saved #{} at v{}. Total personnel required is {people}, including {} for command staff. Nothing was deployed.",
                    item.key.id.0,
                    item.key.version,
                    quote.hq_personnel.total()
                ),
            })
        }
    }
}

impl Stage {
    pub(super) fn reached(self, world: &World, guide: &Guide) -> bool {
        use Action::*;
        let sim = world.resource::<SimulationResource>();
        let state = sim.state();
        let selected = designer::selected(world);
        let published = |key| {
            selected == Some(key)
                && state.templates().get(key).is_some_and(|v| {
                    Some(v.owner) == sim.strategic_country()
                        && designer::draft(world) == Some(&v.draft)
                })
        };
        match self {
            Self::Inspect => {
                guide.fire.battle.is_some()
                    && world.resource::<ButtonInput<MouseButton>>().just_pressed(MouseButton::Left)
                    && world.resource::<crate::combat::CombatPointerCapture>().marker_under_pointer()==guide.fire.battle
                    && world
                        .resource::<crate::combat::CombatPanelState>()
                        .selected()
                        == guide.fire.battle
                    && state.active_combat_at(DEFENDED) == guide.fire.battle
            }
            Self::Halt | Self::Held => {
                guide.fire.battle.is_some()
                    && state.has_player_order(LEAD)
                    && state.engagement_for_unit(LEAD).is_none()
                    && state.occupants_at(Cell::new(0, 2)).contains(&LEAD)
                    && (self == Self::Halt || state.clock().elapsed().value() >= 168)
            }
            Self::Target => {
                guide.fire.battle.is_some()
                    && state.artillery_target(GUN) == guide.fire.battle
                    && state.occupants_at(Cell::new(0, 1)).contains(&GUN)
                    && state.engagement_for_unit(GUN).is_none()
            }
            Self::Publish(key) => {
                published(key) && (key != UPDATED || designer::comparison(world) == Some(ORIGINAL))
                    && state.templates().get(key).is_some_and(|v|{
                        let q=&v.summary;
                        let groups=&v.draft.groups;
                        match workflow(guide.key) {
                            "design-guns"=>q.battalions==25 && q.artillery_guns==300 && groups.len()==6,
                            "design-allocation"=>q.battalions==3 && q.companies==1 && q.organic_anti_tank==2 && q.company_personnel.total()==120,
                            "design-compare" if key==UPDATED=>q.battalions==3 && q.companies==1 && q.company_personnel.total()==128,
                            "design-brigade"|"ux-brigade"=>matches!(groups.as_slice(),[division,brigade,regiment] if division.kind==FormationKind::Division && brigade.kind==FormationKind::Brigade && regiment.parent==Some(brigade.id)),
                            "design-division"=>q.battalions==3 && groups.first().is_some_and(|g|g.battalions.iter().any(|b|b.kind==BattalionType::LightArtillery)),
                            "design-reload"=>q.battalions==1,
                            "ux-infantry"=>matches!(groups.as_slice(),[div,reg] if div.kind==FormationKind::Division && reg.kind==FormationKind::Regiment && reg.parent==Some(div.id) && reg.battalions.len()==3 && reg.battalions.iter().all(|b|b.kind==BattalionType::Infantry)),
                            _=>q.battalions==3 && q.companies==0 && groups.iter().flat_map(|g|&g.battalions).all(|b|b.kind==BattalionType::Infantry),
                        }
                    })
            }
            Self::Edit(Rename, _) => designer::renaming(world),
            Self::Named => {
                !designer::renaming(world)
                    && designer::draft(world)
                        .is_some_and(|d| !d.name.trim().is_empty() && d.name != "1st Regiment")
            }
            Self::Edit(Open, _) => designer::is_open(world),
            Self::Edit(Close, _) => !designer::is_open(world) && reload_ready(state),
            Self::Edit(Duplicate, _) => {
                published(COPY)
                    && designer::comparison(world) == Some(ORIGINAL)
                    && reload_ready(state)
            }
            Self::Edit(Load(key), _) => published(key) && reload_ready(state),
            Self::Edit(action, count) => {
                let Some(draft) = designer::draft(world) else {
                    return false;
                };
                let Some(group) = draft
                    .groups
                    .iter()
                    .find(|g| Some(g.id) == designer::focused(world))
                else {
                    return false;
                };
                match action {
                    New(kind) => group.parent.is_none() && group.kind == kind && selected.is_none(),
                    Group(kind) => {
                        draft.groups.len() == count && group.kind == kind && group.parent.is_some()
                    }
                    Expand(id) => designer::expanded(world,id),
                    Root => group.parent.is_none(),
                    RepeatGroup => {
                        draft.groups.len() == count
                            && draft.groups.iter().skip(1).all(|g| {
                                g.battalions.len() == 5
                                    && g.battalions
                                        .iter()
                                        .all(|b| b.kind == BattalionType::LightArtillery)
                            })
                    }
                    Add(kind) => {
                        group.battalions.len() == count
                            && group.battalions.last().is_some_and(|b| b.kind == kind)
                    }
                    Support => designer::support_tab(world),
                    Company(kind) => {
                        group.companies.len() == count
                            && group.companies.last().is_some_and(|c| {
                                c.kind == kind && c.allocation == CompanyAllocation::Central
                            })
                    }
                    Allocate(i) => group.companies.get(i).is_some_and(|c| {
                        c.kind == CompanyKind::AntiTank
                            && c.allocation == CompanyAllocation::Distributed
                            && group.battalions.len() == 3
                    }),
                    _ => false,
                }
            }
        }
    }

    pub(super) fn marker(self, world: &mut World) -> Option<Rect> {
        let action = match self {
            Self::Named => Action::Rename,
            Self::Edit(a, _) => a,
            Self::Publish(_) => Action::Save,
            Self::Inspect | Self::Target => {
                let id = world
                    .resource::<SimulationResource>()
                    .state()
                    .active_combat_at(DEFENDED)?;
                let center = crate::combat::probe_marker_point(world, id)?
                    / world.resource::<bevy::ui::UiScale>().0;
                return Some(Rect::from_center_size(center, Vec2::new(82., 42.)));
            }
            Self::Halt => return button_rect(world, ToolbarAction::Halt),
            Self::Held => return button_rect(world, ClockButtonAction::PauseToggle),
        };
        let id = designer::button(world, action)?;
        entity_rect(world, id)
    }
}
