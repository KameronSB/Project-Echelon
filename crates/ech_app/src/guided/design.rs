//! A lesson observes local edits and the resulting country-owned immutable
//! records. No step creates a design, changes gun policy or cancels combat.
use super::*;
use crate::designer::{self, Action};
use ech_sim::{
    BattalionType, CompanyAllocation, CompanyKind, FormationKind, TemplateId, TemplateKey,
    TemplateSlotId as Id,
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
    Running,
    Stopped,
    Target,
    Halt,
    Held,
    Inspect,
}

const fn edit(action: Action, count: usize, title: &'static str, body: &'static str) -> Step {
    Step(Goal::Design(Stage::Edit(action, count)), title, body)
}
const ROOT_ID: Id = Id(1);
const CHILD: Id = Id(2);
const SECOND_VERSION: TemplateKey = TemplateKey {
    id: ORIGINAL.id,
    version: 2,
};
const THIRD_VERSION: TemplateKey = TemplateKey {
    id: ORIGINAL.id,
    version: 3,
};

const OPEN: Step = edit(
    Action::Open,
    0,
    "Open Unit Template",
    "Choose Unit Template on the top strip. Time follows your clock while editing.",
);
const DIV: Step = edit(
    Action::New(FormationKind::Division),
    0,
    "Create a Division",
    "Choose + Division. The left lane holds divisional support.",
);
const REG: Step = edit(
    Action::New(FormationKind::Regiment),
    0,
    "Create a Regiment",
    "Choose + Regiment. Its headquarters is included.",
);
const PLUS: Step = column(ROOT_ID);
const INF: Step = add(BattalionType::Infantry, 1);
const GROUP: Step = regiment(2);
const STAFF: Step = company(CompanyKind::HqStaff, 1);
const DONE: Step = edit(
    Action::CloseChoices,
    0,
    "Back to the grid",
    "Close the slot choices. The cost is already in the projected establishment.",
);
const SAVE: Step = publish(ORIGINAL);
const COPY_IT: Step = edit(
    Action::Duplicate,
    0,
    "Duplicate",
    "Keep the original as the comparison. Make changes on a separate ID.",
);
const FIRST_GUN: Step = empty(CHILD, 0);
const fn column(id: Id) -> Step {
    edit(
        Action::Column(id),
        0,
        "Choose a column",
        "Click + in the next combat column. A standalone Battalion in a Division needs no Regiment HQ.",
    )
}
const fn regiment(n: usize) -> Step {
    edit(
        Action::Group(FormationKind::Regiment),
        n,
        "Add a Regiment",
        "Choose Regiment. Fund its HQ and put at least two Battalions under it.",
    )
}
const fn empty(id: Id, index: usize) -> Step {
    edit(
        Action::Slot(id, false, index),
        0,
        "Open a Battalion slot",
        "Click the next + in this command. Its role limits the available Battalions.",
    )
}
const fn support(i: usize) -> Step {
    edit(
        Action::Slot(ROOT_ID, true, i),
        0,
        "Open a support slot",
        "Click the next + in the left support lane. Five slots share one hard limit.",
    )
}
const fn add(kind: BattalionType, n: usize) -> Step {
    let label = match kind {
        BattalionType::LightArtillery => "Add Light artillery",
        BattalionType::LightArmour => "Add Light armour",
        BattalionType::MotorisedInfantry => "Add Motorised infantry",
        BattalionType::CombatEngineer => "Add Combat engineers",
        BattalionType::HeavyAntiTank => "Add Heavy anti-tank",
        _ => "Add Infantry",
    };
    edit(
        Action::Add(kind),
        n,
        label,
        "Select the marked type. Compare personnel and equipment. No field unit changes.",
    )
}
const fn gun(n: usize) -> Step {
    add(BattalionType::LightArtillery, n)
}
const fn repeat(n: usize) -> Step {
    edit(
        Action::RepeatGroup,
        n,
        "Repeat the Brigade",
        "Repeat the selected Brigade. Its five Battalions and HQ each carry their full cost.",
    )
}
const fn company(kind: CompanyKind, n: usize) -> Step {
    let label = match kind {
        CompanyKind::HqStaff => "Add Expanded HQ",
        CompanyKind::Mortar => "Add Heavy mortars",
        CompanyKind::Medical => "Add Medical",
        CompanyKind::MilitaryPolice => "Add Military police",
        CompanyKind::Signals => "Add Radio signals",
        _ => "Add Anti-tank",
    };
    edit(
        Action::Company(kind),
        n,
        label,
        "Choose the marked support. Its central company costs people and equipment, even before distribution.",
    )
}
const fn assign(mode: CompanyAllocation, title: &'static str, body: &'static str) -> Step {
    edit(Action::Establish(mode), 0, title, body)
}
const fn publish(key: TemplateKey) -> Step {
    Step(
        Goal::Design(Stage::Publish(key)),
        "Save the design",
        "Save this version in the current game. The library records the quote without withdrawing people or stock.",
    )
}

pub(super) fn lesson(key: &str) -> &'static [Step] {
    use Action::*;
    use BattalionType::*;
    use CompanyAllocation as Mode;
    use CompanyKind as K;
    use FormationKind::*;
    use Goal::{Design, Fire, Select as Pick};
    use Stage::{Halt, Held, Inspect, Named, Target};
    match key {
        "ux-library" => const { &[OPEN] },
        "ux-infantry" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    GROUP,
                    empty(CHILD, 0),
                    INF,
                    empty(CHILD, 1),
                    add(Infantry, 2),
                    empty(CHILD, 2),
                    add(Infantry, 3),
                    SAVE,
                ]
            }
        }
        "design-regiment" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    empty(ROOT_ID, 1),
                    add(Infantry, 2),
                    empty(ROOT_ID, 2),
                    add(Infantry, 3),
                    edit(
                        Rename,
                        0,
                        "Name this Regiment",
                        "Select the name field to replace the default.",
                    ),
                    Step(
                        Design(Named),
                        "Confirm a name",
                        "Type a different name and press Enter.",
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
                    PLUS,
                    GROUP,
                    empty(CHILD, 0),
                    INF,
                    empty(CHILD, 1),
                    add(Infantry, 2),
                    PLUS,
                    gun(1),
                    SAVE,
                ]
            }
        }
        "design-compare" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    empty(ROOT_ID, 1),
                    add(Infantry, 2),
                    empty(ROOT_ID, 2),
                    add(Infantry, 3),
                    SAVE,
                    COPY_IT,
                    support(0),
                    company(K::Mortar, 1),
                    DONE,
                    publish(UPDATED),
                ]
            }
        }
        "design-allocation" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    empty(ROOT_ID, 1),
                    add(Infantry, 2),
                    empty(ROOT_ID, 2),
                    add(Infantry, 3),
                    support(0),
                    company(K::AntiTank, 1),
                    assign(
                        Mode::Distributed,
                        "Distribute one company",
                        "Choose the fixed company pool. Each of three recipients gets four guns.",
                    ),
                    DONE,
                    SAVE,
                ]
            }
        }
        "design-v2-three" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    INF,
                    PLUS,
                    add(LightArmour, 2),
                    PLUS,
                    gun(3),
                    SAVE,
                ]
            }
        }
        "design-v2-five" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    INF,
                    PLUS,
                    add(LightArmour, 2),
                    PLUS,
                    gun(3),
                    support(0),
                    STAFF,
                    DONE,
                    PLUS,
                    add(HeavyAntiTank, 4),
                    PLUS,
                    add(MotorisedInfantry, 5),
                    SAVE,
                ]
            }
        }
        "design-v2-limit" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    INF,
                    support(0),
                    STAFF,
                    DONE,
                    support(1),
                    company(K::Medical, 2),
                    DONE,
                    support(2),
                    company(K::MilitaryPolice, 3),
                    DONE,
                    support(3),
                    company(K::Signals, 4),
                    DONE,
                    support(4),
                    add(CombatEngineer, 2),
                    SAVE,
                ]
            }
        }
        "design-v2-roles" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    empty(ROOT_ID, 1),
                    edit(
                        Add(Infantry),
                        2,
                        "Check organic roles",
                        "This is now an Infantry Regiment. Tanks require their own column. Choose Infantry again.",
                    ),
                    SAVE,
                ]
            }
        }
        "design-v2-standalone" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    INF,
                    SAVE,
                    edit(
                        Slot(ROOT_ID, false, 0),
                        1,
                        "Check direct reporting",
                        "Open the direct Battalion. Only the Division employs an HQ so far.",
                    ),
                    edit(
                        FormRegiment,
                        0,
                        "Form a Regiment",
                        "Review the extra 50 HQ staff. Form a Regiment to add a second Battalion to this column.",
                    ),
                    empty(Id(3), 1),
                    add(Infantry, 2),
                    publish(SECOND_VERSION),
                    edit(
                        Select(Id(3)),
                        0,
                        "Select your Regiment",
                        "Choose the Regiment header to see its reorganisation controls.",
                    ),
                    edit(
                        Upgrade,
                        0,
                        "Reorganise as a Brigade",
                        "Replace the draft Regiment HQ with a 100-person Brigade HQ. No officer is promoted.",
                    ),
                    publish(THIRD_VERSION),
                ]
            }
        }
        "design-v2-reinforce" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    empty(ROOT_ID, 1),
                    add(Infantry, 2),
                    empty(ROOT_ID, 2),
                    add(Infantry, 3),
                    SAVE,
                    COPY_IT,
                    support(0),
                    STAFF,
                    DONE,
                    empty(ROOT_ID, 3),
                    add(Infantry, 4),
                    publish(UPDATED),
                ]
            }
        }
        "design-v2-nested" | "ux-brigade" | "design-brigade" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    edit(
                        Group(Brigade),
                        2,
                        "Create a Brigade",
                        "Add a Brigade under Division HQ.",
                    ),
                    edit(
                        Expand(CHILD),
                        0,
                        "Expand the Brigade",
                        "Choose Open to see the subordinate columns.",
                    ),
                    column(CHILD),
                    regiment(3),
                    empty(Id(3), 0),
                    add(MotorisedInfantry, 1),
                    empty(Id(3), 1),
                    add(MotorisedInfantry, 2),
                    column(CHILD),
                    regiment(4),
                    empty(Id(6), 0),
                    add(MotorisedInfantry, 1),
                    empty(Id(6), 1),
                    add(MotorisedInfantry, 2),
                    SAVE,
                ]
            }
        }
        "design-v2-artillery" | "design-guns" => {
            const {
                &[
                    OPEN,
                    DIV,
                    support(0),
                    STAFF,
                    DONE,
                    PLUS,
                    edit(
                        Group(Brigade),
                        2,
                        "Choose Brigade",
                        "Five Battalions require a Brigade. Use its direct slots.",
                    ),
                    FIRST_GUN,
                    gun(1),
                    empty(CHILD, 1),
                    gun(2),
                    empty(CHILD, 2),
                    gun(3),
                    empty(CHILD, 3),
                    gun(4),
                    empty(CHILD, 4),
                    gun(5),
                    repeat(3),
                    repeat(4),
                    repeat(5),
                    repeat(6),
                    SAVE,
                ]
            }
        }
        "design-v2-mortars" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    empty(ROOT_ID, 1),
                    add(Infantry, 2),
                    support(0),
                    company(K::Mortar, 1),
                    assign(
                        Mode::Distributed,
                        "Share a fixed pool",
                        "Distribute a company. Two Battalions share 12 mortars and 128 personnel.",
                    ),
                    DONE,
                    SAVE,
                    edit(
                        Slot(ROOT_ID, true, 0),
                        1,
                        "Inspect Heavy mortars",
                        "Open the saved support slot to change its establishment.",
                    ),
                    assign(
                        Mode::PerBattalion,
                        "Buy a platoon per Battalion",
                        "Choose one platoon per Battalion. Two platoons cost six mortars and 64 people.",
                    ),
                    DONE,
                    empty(ROOT_ID, 2),
                    add(Infantry, 3),
                    publish(SECOND_VERSION),
                ]
            }
        }
        "design-v2-size" => {
            const {
                &[
                    OPEN,
                    DIV,
                    PLUS,
                    INF,
                    support(0),
                    company(K::Medical, 1),
                    assign(
                        Mode::CentralPlatoon,
                        "Size a platoon",
                        "Choose the medical platoon. Check its reduced equipment cost.",
                    ),
                    assign(
                        Mode::CentralBattalion,
                        "Size a small Battalion",
                        "Choose the small medical Battalion. This is a personnel and equipment allowance only.",
                    ),
                    DONE,
                    SAVE,
                ]
            }
        }
        "design-v2-legacy" => {
            const {
                &[
                    OPEN,
                    edit(
                        Load(ORIGINAL),
                        0,
                        "Inspect the old Regiment",
                        "Choose Review V1. Its five infantry slots and original HQ are preserved.",
                    ),
                    edit(
                        Convert,
                        0,
                        "Review the proposal",
                        "Review V2 conversion. A Brigade can command all five Battalions. Compare HQ costs before saving.",
                    ),
                    publish(SECOND_VERSION),
                ]
            }
        }
        "design-v2-live" => {
            const {
                &[
                    OPEN,
                    REG,
                    empty(ROOT_ID, 0),
                    INF,
                    edit(
                        Drag,
                        0,
                        "Move the designer",
                        "Drag the title bar across the map and release it. Your unsaved Battalion stays in place.",
                    ),
                    edit(
                        Collapse,
                        1,
                        "Roll up the window",
                        "Use the title control to reveal the map without losing the draft.",
                    ),
                    Step(
                        Design(Stage::Running),
                        "Run the clock",
                        "Resume time using the clock. Keep the designer open for at least one tick.",
                    ),
                    Step(
                        Goal::Order(FIRST, Cell::new(-11, 4)),
                        "March on the map",
                        "Use Find and right-click the highlighted hex with F110 still selected.",
                    ),
                    Step(
                        Design(Stage::Stopped),
                        "Pause the game",
                        "Pause with the clock. The order and draft should still be present.",
                    ),
                    edit(
                        Collapse,
                        0,
                        "Restore the draft",
                        "Restore the designer from its title bar. Verify your Battalion is still present.",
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
                    empty(ROOT_ID, 0),
                    INF,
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
                "design-v2-artillery" | "design-guns" => format!(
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
                        let capacity=groups.first().and_then(|g|v.draft.capacity(g.id));
                        match workflow(guide.key) {
                            "design-v2-three"=>q.battalions==3 && groups.len()==1 && capacity.is_some_and(|c|c.combat==3 && c.combat_limit==3),
                            "design-v2-five"=>q.battalions==5 && capacity.is_some_and(|c|c.combat==5 && c.combat_limit==5 && c.support==1) && q.company_personnel.total()==64,
                            "design-v2-limit"=>capacity.is_some_and(|c|c.support==5 && c.combat==1) && q.companies==4 && q.engineering>0,
                            "design-v2-roles"=>q.battalions==2 && groups.iter().flat_map(|g|&g.battalions).all(|b|b.kind==BattalionType::Infantry),
                            "design-v2-standalone"=> match key.version {
                                1=>groups.len()==1 && q.battalions==1 && q.hq_personnel.total()==200,
                                2=>q.battalions==2 && q.hq_personnel.total()==250,
                                3=>q.battalions==2 && q.hq_personnel.total()==300 && state.templates().get(ORIGINAL).is_some_and(|old|old.summary.battalions==1),
                                _=>false,
                            },
                            "design-v2-reinforce"=> if key==ORIGINAL {q.battalions==3 && q.companies==0} else {q.battalions==4 && q.company_personnel.total()==64 && capacity.is_some_and(|c| c.combat_limit==4)},
                            "design-v2-nested"|"design-brigade"|"ux-brigade"=>matches!(groups.as_slice(), [div,bde,r1,r2] if div.kind==FormationKind::Division && bde.kind==FormationKind::Brigade && r1.parent==Some(bde.id) && r2.parent==Some(bde.id) && r1.battalions.len()==2 && r2.battalions.len()==2 && q.hq_personnel.total()==400),
                            "design-v2-artillery"|"design-guns"=>q.battalions==25 && q.artillery_guns==300 && groups.len()==6 && groups.iter().skip(1).all(|g|g.kind==FormationKind::Brigade && g.battalions.len()==5) && capacity.is_some_and(|c|c.combat_limit==5),
                            "design-v2-mortars"=>groups.first().is_some_and(|g| g.companies.first().is_some_and(|c| {
                                let shares=g.company_shares(*c);
                                c.kind==CompanyKind::Mortar && if key==ORIGINAL {
                                    c.allocation==CompanyAllocation::Distributed && q.company_personnel.total()==128 && shares.len()==2 && shares.iter().all(|s|s.equipment==6)
                                } else {
                                    c.allocation==CompanyAllocation::PerBattalion && q.company_personnel.total()==96 && shares.len()==3 && shares.iter().all(|s|s.equipment==3)
                                }
                            })),
                            "design-v2-size"=>q.company_personnel.total()==216 && groups.first().is_some_and(|g|g.companies.iter().any(|c|c.kind==CompanyKind::Medical && c.allocation==CompanyAllocation::CentralBattalion)),
                            "design-v2-live"=>q.battalions==1 && state.clock().elapsed().value()>0 && world.resource::<ClockControl>().is_paused() && !guide.admitted.is_empty() && guide.admitted.iter().any(|(id,_)|state.has_player_order(*id)),
                            "design-v2-legacy"=>v.rules==ech_sim::TemplateRules::V2 && state.templates().get(ORIGINAL).is_some_and(|a|a.rules==ech_sim::TemplateRules::LegacyV1 && a.draft.groups.first().zip(groups.first()).is_some_and(|(from,to)|from.kind==FormationKind::Regiment && to.kind==FormationKind::Brigade && from.battalions==to.battalions && to.battalions.len()==5)),
                            "design-allocation"=>q.battalions==3 && q.companies==1 && q.organic_anti_tank==2 && q.company_personnel.total()==120,
                            "design-compare" if key==UPDATED=>q.battalions==3 && q.companies==1 && q.company_personnel.total()==128,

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
            Self::Edit(Load(key), _) => published(key) && (if guide.key=="design-v2-legacy" {designer::conversion(world)==Some((true,false))} else {reload_ready(state)}),
            Self::Running | Self::Stopped => designer::collapsed(world) && state.clock().elapsed().value()>0 && (self==Self::Stopped)==world.resource::<ClockControl>().is_paused(),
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
                    Drag => designer::position(world).is_some() && !world.resource::<ButtonInput<MouseButton>>().pressed(MouseButton::Left),
                    Collapse => designer::collapsed(world)==(count>0),
                    Select(id) => group.id==id && guide.activated,
                    Convert=>designer::conversion(world)==Some((false,true)) && group.kind==FormationKind::Brigade,
                    FormRegiment=>group.kind==FormationKind::Regiment && group.battalions.len()==1 && group.parent==Some(ROOT_ID),
                    Upgrade=>group.kind==FormationKind::Brigade && group.battalions.len()==2,
                    Column(id)=>group.id==id && designer::popup(world).is_some_and(|(col,..)|col),
                    Slot(id,support,_)=>group.id==id && designer::popup(world)==Some((false,support,count>0)),
                    CloseChoices => designer::popup(world).is_none(),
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
                    Establish(mode)=>group.companies.last().is_some_and(|c|c.allocation==mode),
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
            Self::Running | Self::Stopped | Self::Held => {
                return button_rect(world, ClockButtonAction::PauseToggle);
            }
        };
        let id = designer::button(world, action)?;
        entity_rect(world, id)
    }
}
