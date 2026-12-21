//! Manual Free Play pointer routes. Only the view and framework input are
//! supplied by the harness. Every order travels through a rendered control.
use super::*;
use crate::counter_access::AccessAction;
use crate::counter_ui_probe::command_input::{access_point, unit_group, unit_point};
use ech_core::MicroHexCoord as Cell;
use ech_sim::{FormationKind, FrontLineEdge, HexDirection, MovementPlanSource};
use std::collections::BTreeSet;

#[path = "v12.rs"]
mod v12;

const FIRST: FormationId = FormationId::new(110);
const SECOND: FormationId = FormationId::new(130);
const THIRD: FormationId = FormationId::new(140);
const ASSEMBLY: Cell = Cell::new(-7, 6);
const SECOND_ASSEMBLY: Cell = Cell::new(-5, 1);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Hq(FormationId, bool),
    HqArmy,
    OpenStack,
    Group,
    CloseStack,
    FirstCorps,
    OpenTray,
    LocateSelected,
    ChooseSuperior,
    Tray(FormationId, bool),
    TrayCorps(usize, bool),
    TrayArmy,
    Create(crate::hierarchy_input::HierarchyAction),
    ConfirmArmy,
    WaitDefensiveCorps,
    CheckFullArmyMarch,
    CheckFirstArmy,
    AssignArmy,
    AssignGroup,
    Independent,
    CheckGroup(bool),
    CheckLive,
    CheckArmyAssignment,
    HostileObjective,
    DepthTarget(Cell),
    PiacenzaStroke,
    V12(v12::Step),
    VerifyCapture(FormationId),
    InspectDivision,
    ScrollTactics,
    CheckObjective,
    ContactSpeed,
    WaitContact,
    PauseContact,
    PrepareOverride,
    OpenOverrideStack,
    OverrideGroup,
    SelectOverride,
    MoveTool,
    OverrideMove,
    CheckOverride,
    OpenSave,
    SubmitSave,
    WaitSaved,
    SelectLoad,
    SubmitLoad,
    WaitLoaded,
    CheckRestored,
    ContinueRestored,

    Root(FormationKind),
    Oob(FormationId, bool),
    OobArmy,
    CloseAssignment,
    Assign,
    VerifyTransfer,
    AcceptMarch,
    Withdraw,
    VerifyWithdrawal,
    Pending,
    Cancelled,
    CloseReports,
    Button(&'static str),
    Move(Cell),
    Speed,
    Pause,
    Arrive,
    Draw,
    Stroke,
    Connected,
    Undo,
    Fast,
    SameFrame,
    Commit,
    WaitFront(usize),
    CheckPair(FormationId, FormationId),
    CheckMarch(usize),
    Snapshot(&'static str),
    Finish,
}

#[derive(Resource)]
struct Run {
    steps: Vec<Step>,
    index: usize,
    phase: u32,
    frame: u32,
    directory: PathBuf,
    start: Instant,
    point: Option<Vec2>,
    stroke: Option<(Vec2, Vec2)>,
    before: Option<GameState>,
    paging: bool,
    objective: Option<(Cell, ech_sim::SimTick)>,
    intervention: Option<(UnitId, Cell)>,
    saved: Option<GameState>,
    advance_revision: u64,
}

pub(super) fn install(app: &mut App, directory: PathBuf, route: &str) {
    use Step::*;
    let mut steps = Vec::new();
    let transfer = [
        Assign,
        Snapshot("transfer-review"),
        Button("Confirm"),
        VerifyTransfer,
        Snapshot("transfer"),
    ];
    let travel = [Speed, Pause, Arrive, Pause, Snapshot("04-hold")];
    match route {
        "live-a" | "live-b" | "border-a" | "border-b" => {
            use crate::hierarchy_input::HierarchyAction::{CreateCorps, FormArmy, FormArmyGroup};
            let b = route.ends_with("-b");
            let id = |n| FormationId::new(if b { n + 100 } else { n });
            let live = route.starts_with("live");
            steps.extend([OpenTray, Tray(id(110), false), Tray(id(130), true)]);
            if live {
                let target = if b { Cell::new(9, -3) } else { SECOND_ASSEMBLY };
                steps.extend([
                    CloseReports,
                    Move(target),
                    CheckMarch(2),
                    OpenTray,
                    Snapshot("01-marching"),
                ]);
            }
            steps.extend([
                Create(CreateCorps),
                Snapshot("02-review"),
                Button("Confirm"),
                CloseReports,
                OpenTray,
                TrayCorps(0, false),
            ]);
            if live {
                steps.extend([
                    Create(FormArmy),
                    Button("Confirm"),
                    CloseReports,
                    OpenTray,
                    TrayArmy,
                    Create(FormArmyGroup),
                    Snapshot("03-group-review"),
                    Button("Confirm"),
                    CloseReports,
                    CheckLive,
                    CheckGroup(true),
                    Root(FormationKind::Army),
                    Independent,
                    Snapshot("04-independent"),
                    Button("Confirm"),
                    CheckGroup(false),
                    CloseAssignment,
                    CloseReports,
                    OpenTray,
                    TrayArmy,
                    CloseReports,
                    AssignGroup,
                    Snapshot("05-transfer"),
                    Button("Confirm"),
                    CheckGroup(true),
                    CheckLive,
                    Speed,
                    Pause,
                    Arrive,
                    Pause,
                    Snapshot("06-held"),
                ]);
            } else {
                steps.extend([
                    CloseReports,
                    Draw,
                    Connected,
                    Snapshot("03-connected"),
                    Undo,
                    SameFrame,
                    Undo,
                    Fast,
                    Snapshot("04-partial"),
                    Commit,
                    Speed,
                    Pause,
                    WaitDefensiveCorps,
                    Pause,
                    Snapshot("05-deployed"),
                    Withdraw,
                    Snapshot("06-release"),
                    Button("Confirm"),
                    VerifyWithdrawal,
                ]);
            }
        }
        "depth-a" | "depth-b" | "progress-a" | "resistance-a" | "resistance-b" => {
            let b = route.ends_with("-b");
            let resisted = route.starts_with("resistance");
            let id = FormationId::new(if b { 200 } else { 100 } + if resisted { 10 } else { 12 });
            let order = if resisted {
                HostileObjective
            } else if route == "progress-a" {
                DepthTarget(Cell::new(3, 5))
            } else {
                DepthTarget(Cell::new(if b { -2 } else { 3 }, 0))
            };
            steps.extend([
                OpenTray,
                Tray(id, false),
                CloseReports,
                order,
                Snapshot("01-admission"),
            ]);
            if resisted {
                steps.extend([
                    ContactSpeed,
                    Pause,
                    WaitContact,
                    PauseContact,
                    Snapshot("02-combat"),
                ]);
            }
            steps.extend([
                Speed,
                Pause,
                VerifyCapture(id),
                PauseContact,
                Snapshot("03-outcome"),
            ]);
        }
        "tactical-division" => steps.extend([
            OpenTray,
            Tray(FIRST, false),
            CloseReports,
            HostileObjective,
            ContactSpeed,
            Pause,
            WaitContact,
            PauseContact,
            InspectDivision,
            Button("Operations"),
            ScrollTactics,
            Snapshot("division-contact"),
        ]),
        route if v12::supports(route) => steps.extend(v12::steps(route)),
        "tactical-flow-a" | "tactical-flow-b" => {
            use crate::hierarchy_input::HierarchyAction::{CreateCorps, FormArmy};
            let side_b = route == "tactical-flow-b";
            let offset = if side_b { 100 } else { 0 };
            let id = |n: u32| FormationId::new(n + offset);
            let anchor = if side_b {
                Cell::new(9, -3)
            } else {
                SECOND_ASSEMBLY
            };
            steps.extend([
                OpenTray,
                Tray(id(110), false),
                Tray(id(130), true),
                Create(CreateCorps),
                Button("Confirm"),
                CloseReports,
                OpenTray,
                Tray(id(112), false),
                Tray(id(115), true),
                Tray(id(140), true),
                Create(CreateCorps),
                Button("Confirm"),
                CloseReports,
                OpenTray,
                TrayCorps(0, false),
                Create(FormArmy),
                Snapshot("01-create-army-review"),
                Button("Confirm"),
                CheckFirstArmy,
                CloseReports,
                OpenTray,
                TrayCorps(1, false),
                CloseReports,
                AssignArmy,
                // The idle assignment completes immediately with no blockers.
                Snapshot("02-reporting-accepted"),
                CheckArmyAssignment,
                CloseAssignment,
                Root(FormationKind::Army),
                CloseReports,
                Move(anchor),
                CheckFullArmyMarch,
                Speed,
                Pause,
                Arrive,
                Pause,
                Snapshot("03-assembled-army"),
                HostileObjective,
                Snapshot("04-hostile-objective-review"),
                AcceptMarch,
                CheckObjective,
                ContactSpeed,
                Pause,
                WaitContact,
                PauseContact,
                Snapshot("05-physical-contact"),
                PrepareOverride,
                OpenOverrideStack,
                OverrideGroup,
                SelectOverride,
                CloseStack,
                MoveTool,
                OverrideMove,
                CheckOverride,
                Snapshot("06-individual-override"),
                OpenSave,
                SubmitSave,
                WaitSaved,
                SelectLoad,
                SubmitLoad,
                WaitLoaded,
                CheckRestored,
                Snapshot("07-restored"),
                Pause,
                ContinueRestored,
                PauseContact,
                Snapshot("08-resumed"),
            ]);
        }
        "tray-actions" => steps.extend([
            OpenTray,
            Tray(FIRST, false),
            LocateSelected,
            Snapshot("independent"),
            Tray(SECOND, true),
            Create(crate::hierarchy_input::HierarchyAction::CreateCorps),
            Button("Confirm"),
            CloseReports,
            OpenTray,
            Tray(THIRD, false),
            ChooseSuperior,
            Snapshot("choose-superior"),
        ]),
        "army-full-shelf" | "army-full-oob" | "army-full-hq" | "army-full-tray" => {
            use crate::hierarchy_input::HierarchyAction::{CreateCorps, FormArmy};
            let side_b = matches!(route, "army-full-oob" | "army-full-tray");
            let offset = if side_b { 100 } else { 0 };
            let id = |n: u32| FormationId::new(n + offset);
            let (anchor, target) = if side_b {
                (Cell::new(7, -6), Cell::new(9, -3))
            } else {
                (ASSEMBLY, SECOND_ASSEMBLY)
            };
            steps.extend([
                OpenTray,
                Tray(id(110), false),
                Tray(id(130), true),
                Create(CreateCorps),
                Button("Confirm"),
                CloseReports,
                OpenTray,
                Tray(id(112), false),
                Tray(id(115), true),
                Tray(id(140), true),
                Create(CreateCorps),
                Button("Confirm"),
                CloseReports,
                OpenTray,
                TrayCorps(0, false),
                CloseReports,
                Draw,
                Stroke,
                Commit,
                Speed,
                Pause,
                WaitDefensiveCorps,
                Pause,
                Snapshot("01-defended-corps"),
                OpenTray,
                TrayCorps(1, false),
                CloseReports,
                Move(anchor),
                CheckMarch(1),
                Pause,
                Arrive,
                Pause,
                Snapshot("02-second-corps-hold"),
                OpenTray,
                TrayCorps(0, false),
                TrayCorps(1, true),
                Snapshot("02-corps-selected"),
                Create(FormArmy),
                Snapshot("03-army-review"),
                ConfirmArmy,
                CloseReports,
                Snapshot("04-army-created"),
                FirstCorps,
                CloseReports,
            ]);
            match route {
                "army-full-shelf" => steps.push(Root(FormationKind::Army)),
                "army-full-oob" => steps.extend([Button("OOB"), OobArmy, Button("OOB")]),
                "army-full-hq" => steps.extend([
                    OpenStack,
                    Group,
                    Snapshot("04-hq-stack"),
                    HqArmy,
                    CloseStack,
                ]),
                "army-full-tray" => steps.extend([OpenTray, TrayArmy, CloseReports]),
                _ => unreachable!(),
            }
            steps.extend([
                Move(target),
                Snapshot("05-army-march-review"),
                AcceptMarch,
                CheckFullArmyMarch,
                Pause,
                Arrive,
                Pause,
                Snapshot("06-army-physical-arrival"),
            ]);
        }
        "ux-active-transfer" | "ux-held-transfer" => {
            steps.extend([Snapshot("opening"), Button("Panels"), Snapshot("shelf")]);
            steps.extend(transfer);
            steps.extend(travel);
        }
        "ux-idle-army" => {
            steps.extend([
                Button("OOB"),
                OobArmy,
                Snapshot("oob"),
                Button("OOB"),
                Move(SECOND_ASSEMBLY),
                Snapshot("army"),
                AcceptMarch,
                CheckMarch(1),
            ]);
            steps.extend(travel);
        }
        "march-pending" => steps.extend([
            Pending,
            Button("Organise"),
            Snapshot("pending"),
            Button("Cancel pending handoff"),
            Cancelled,
            Snapshot("cancelled"),
        ]),
        "ux-hold-front" => steps.extend([Snapshot("04-hold"), Button("Panels")]),
        _ => {
            let pair = if route == "flow" {
                (SECOND, THIRD)
            } else {
                (FIRST, SECOND)
            };
            match route {
                "multi" => steps.extend([Hq(FIRST, false), Hq(SECOND, true)]),
                "ctrl" => {
                    steps.extend([OpenTray, Tray(FIRST, false), CloseReports, Hq(SECOND, true)])
                }
                "ux-multi" => steps.push(Hq(SECOND, true)),
                "oob" => steps.extend([Button("OOB"), Oob(FIRST, false), Oob(SECOND, true)]),
                "cards" | "corps" | "army" | "flow" => steps.extend([
                    OpenTray,
                    Tray(pair.0, false),
                    Tray(pair.1, true),
                    CloseReports,
                ]),
                _ => panic!("unknown stability route {route}"),
            }
            steps.extend([Snapshot("01-selected"), CheckPair(pair.0, pair.1)]);
            let command = matches!(route, "corps" | "army" | "flow");
            if command {
                let army = route == "army";
                steps.extend([
                    Button(if army { "+  New Army" } else { "+  New Corps" }),
                    Button("Confirm"),
                    Root(if army {
                        FormationKind::Army
                    } else {
                        FormationKind::ArmyCorps
                    }),
                    Snapshot("02-command"),
                ]);
            }
            if route == "flow" {
                steps.extend([CloseReports, OpenTray, Tray(FIRST, false), CloseReports]);
            }
            steps.extend([
                Move(ASSEMBLY),
                Snapshot("03-order"),
                CheckMarch(if command { 1 } else { 2 }),
            ]);
            steps.extend(travel);
            if route == "flow" {
                steps.extend(transfer);
                steps.push(Root(FormationKind::ArmyCorps));
            }
        }
    }
    if matches!(route, "corps" | "flow" | "ux-hold-front") {
        steps.extend([
            CloseReports,
            Draw,
            Stroke,
            Snapshot("05-review"),
            Commit,
            Speed,
            Pause,
            WaitFront(if route == "flow" { 27 } else { 18 }),
            Pause,
            Snapshot("06-held"),
        ]);
    }
    if route == "flow" {
        steps.extend([
            Withdraw,
            Snapshot("07-withdraw"),
            Button("Confirm"),
            VerifyWithdrawal,
            CloseAssignment,
            Root(FormationKind::ArmyCorps),
            CloseReports,
            Snapshot("07-ready"),
            Move(SECOND_ASSEMBLY),
            Snapshot("07-ordered"),
            CheckMarch(1),
            Pause,
            Arrive,
            Pause,
            Snapshot("08-remarch"),
        ]);
    }
    steps.push(Finish);
    fs::create_dir_all(&directory).unwrap();
    app.insert_resource(Run {
        steps,
        index: 0,
        phase: 0,
        frame: 0,
        directory,
        start: Instant::now(),
        point: None,
        stroke: None,
        before: None,
        paging: false,
        objective: None,
        intervention: None,
        saved: None,
        advance_revision: 0,
    })
    .insert_resource(v12::Evidence::default())
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, prepare_view)
    // Persistence dialogs freeze gameplay, including ordinary session
    // systems. The debug driver must still submit and observe the dialog.
    .add_systems(Last, verify.run_if(crate::session::base_session_playing))
    .add_systems(
        PreUpdate,
        inject
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
}

fn state(world: &World) -> &GameState {
    world.resource::<SimulationResource>().state()
}

fn hq(world: &World, id: FormationId) -> UnitId {
    state(world).oob().formation(id).unwrap().hq_unit().unwrap()
}

fn commands(world: &World, kind: FormationKind) -> Vec<FormationId> {
    let faction = world
        .resource::<SimulationResource>()
        .player_faction()
        .unwrap_or(FactionId::SideA);
    let mut ids: Vec<_> = state(world)
        .oob()
        .formations()
        .filter(|f| f.faction() == faction && f.kind() == kind)
        .map(|f| f.id())
        .collect();
    ids.sort_unstable();
    ids
}

fn command(world: &World, kind: FormationKind) -> FormationId {
    commands(world, kind)
        .into_iter()
        .max()
        .expect("formed command")
}

fn prepare_view(world: &mut World) {
    let mut run = world.resource_mut::<Run>();
    run.frame += 1;
    if run.frame == 1 {
        let compact = std::env::var("ECH_STRATEGIC_WIDTH").as_deref() == Ok("1280");
        let (width, height) = if compact {
            (1280., 720.)
        } else {
            (1920., 1080.)
        };
        let ui_scale = std::env::var("ECH_V12_UI_SCALE")
            .ok()
            .map_or(1., |value| value.parse().expect("V1.2 UI scale"));
        resize(world, width, height, ui_scale);
        let view = match std::env::var("ECH_V12_VIEW").as_deref() {
            Ok("macro") => crate::overview::ViewOverride::Macro,
            Ok("formations") => crate::overview::ViewOverride::Formations,
            Ok("auto") => crate::overview::ViewOverride::Auto,
            _ => crate::overview::ViewOverride::Micro,
        };
        world
            .resource_mut::<crate::overview::Overview>()
            .view_override = view;
        world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
        for mut projection in world
            .query_filtered::<&mut Projection, With<Camera3d>>()
            .iter_mut(world)
        {
            if let Projection::Orthographic(ref mut ortho) = *projection {
                ortho.scale = 0.60;
            }
        }
    }
    let run = world.resource::<Run>();
    if run.phase != 0 || run.index == 0 && run.frame != 2 {
        return;
    }
    let step = run.steps[run.index];
    if let Step::V12(step) = step {
        v12::prepare(world, step);
        return;
    }
    if matches!(step, Step::OobArmy | Step::Oob(..)) {
        let id = if let Step::Oob(id, _) = step {
            id
        } else {
            command(world, FormationKind::Army)
        };
        let formation = state(world).oob().formation(id).unwrap();
        let name = formation.technical_label().to_owned();
        let side = formation.faction();
        world
            .resource_mut::<crate::oob_panel::OobPanelState>()
            .configure_hierarchy_probe_for(&name, side);
    }
    if matches!(
        step,
        Step::Assign
            | Step::AssignArmy
            | Step::Draw
            | Step::Pending
            | Step::ConfirmArmy
            | Step::CheckMarch(2)
    ) {
        let before = state(world).clone();
        world.resource_mut::<Run>().before = Some(before);
    }
    if matches!(step, Step::HostileObjective | Step::DepthTarget(_)) {
        let faction = world
            .resource::<SimulationResource>()
            .player_faction()
            .unwrap();
        // The ordinary Free Play roster, including the opposing Battalion on
        // its actual imported-map cell. No terrain, control or units are staged.
        let opponent = if faction == FactionId::SideA {
            2004
        } else {
            1004
        };
        let cell = match step {
            Step::DepthTarget(target) => target,
            _ => state(world).unit(UnitId::new(opponent)).unwrap().position(),
        };
        assert_eq!(
            state(world).control_at(cell),
            Some(TerritorialControl::Controlled(faction.opposite()))
        );
        let before = state(world).clone();
        let tick = before.clock().elapsed();
        let mut run = world.resource_mut::<Run>();
        run.objective = Some((cell, tick));
        run.before = Some(before);
    }
    let point = match step {
        Step::Hq(id, _) => state(world).unit(hq(world, id)).unwrap().position(),
        Step::OpenStack => state(world)
            .unit(hq(world, command(world, FormationKind::Army)))
            .unwrap()
            .position(),
        Step::Move(c) => c,
        Step::HostileObjective | Step::DepthTarget(_) => {
            world.resource::<Run>().objective.unwrap().0
        }
        Step::OpenOverrideStack => state(world)
            .unit(world.resource::<Run>().intervention.unwrap().0)
            .unwrap()
            .position(),
        Step::OverrideMove => world.resource::<Run>().intervention.unwrap().1,
        Step::Draw => {
            if world
                .resource::<Run>()
                .steps
                .contains(&Step::PiacenzaStroke)
            {
                for mut projection in world
                    .query_filtered::<&mut Projection, With<Camera3d>>()
                    .iter_mut(world)
                {
                    if let Projection::Orthographic(ref mut ortho) = *projection {
                        ortho.scale = 0.90;
                    }
                }
            }
            Cell::new(0, 0)
        }
        _ => return,
    };
    focus(world, point);
}

fn center(world: &mut World, entity: Entity) -> Vec2 {
    let ratio = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor()
        * world.resource::<UiScale>().0;
    world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .affine()
        .translation
        / ratio
}

fn boundary(world: &mut World, r: i32, dr: i32) -> Vec2 {
    let edge = FrontLineEdge::new(
        Cell::new(0, r),
        Cell::new(1, r + dr),
        if dr == 0 {
            HexDirection::East
        } else {
            HexDirection::NorthEast
        },
    );
    let pos = crate::frontline::probe_midpoint(state(world), edge);
    let (cam, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .unwrap();
    cam.world_to_viewport(transform, pos).unwrap() / world.resource::<UiScale>().0
}

fn tray_point(world: &mut World, id: FormationId) -> Vec2 {
    if let Some(point) = crate::command_tray::probe_row(world, id) {
        return point;
    }
    world.resource_mut::<Run>().paging = true;
    crate::command_tray::probe_next(world)
        .unwrap_or_else(|| panic!("missing tray row {id:?} and no next page"))
}

fn locate(world: &mut World, step: Step) -> Vec2 {
    world.resource_mut::<Run>().paging = false;
    let entity = match step {
        Step::Hq(..) | Step::HqArmy => {
            let id = match step {
                Step::Hq(id, _) => id,
                _ => command(world, FormationKind::Army),
            };
            let unit = hq(world, id);
            if let Some(point) = access_point(world, AccessAction::Unit(unit)) {
                return point;
            }
            return world
                .resource::<MicroCounterDiagnostics>()
                .counters
                .iter()
                .find(|c| c.headquarters == Some(unit))
                .expect("visible physical HQ")
                .rect
                .center();
        }
        Step::Root(kind) => crate::command_cards::selection_entity(world, command(world, kind)),
        Step::FirstCorps => {
            crate::command_cards::card_entity(world, commands(world, FormationKind::ArmyCorps)[0])
        }
        Step::OpenTray => return crate::command_tray::probe_badge(world).unwrap(),
        Step::LocateSelected => return crate::command_tray::probe_locate(world).unwrap(),
        Step::ChooseSuperior => return crate::command_tray::probe_assign(world).unwrap(),
        Step::Tray(id, _) => return tray_point(world, id),
        Step::TrayCorps(index, _) => {
            return tray_point(world, commands(world, FormationKind::ArmyCorps)[index]);
        }
        Step::TrayArmy => return tray_point(world, command(world, FormationKind::Army)),
        Step::Create(action) => return crate::command_tray::probe_create(world, action).unwrap(),
        Step::ConfirmArmy => crate::hud_probe::rendered_button(world, "Confirm"),
        Step::Assign => {
            crate::command_cards::card_entity(world, command(world, FormationKind::ArmyCorps))
        }
        Step::AssignArmy => {
            crate::command_cards::card_entity(world, command(world, FormationKind::Army))
        }
        Step::AssignGroup => {
            crate::command_cards::card_entity(world, command(world, FormationKind::ArmyGroup))
        }
        Step::SelectOverride => {
            let unit = world.resource::<Run>().intervention.unwrap().0;
            return access_point(world, AccessAction::Unit(unit))
                .or_else(|| unit_point(world, unit))
                .expect("visible physical Battalion for override");
        }
        Step::HostileObjective | Step::DepthTarget(_) => {
            let target = world.resource::<Run>().objective.unwrap().0;
            return map_point(world, target).unwrap();
        }
        Step::OverrideMove => {
            let target = world.resource::<Run>().intervention.unwrap().1;
            return map_point(world, target).unwrap();
        }
        Step::MoveTool => return button_point(world, ToolbarAction::Move).unwrap(),
        Step::OobArmy => {
            return crate::oob_panel::probe_formation_row_point(
                world,
                command(world, FormationKind::Army),
            )
            .unwrap();
        }
        Step::AcceptMarch => return button_point(world, RelocationAction::Confirm).unwrap(),
        Step::Oob(id, _) => return crate::oob_panel::probe_formation_row_point(world, id).unwrap(),
        Step::CloseAssignment => crate::hud_probe::rendered_button(world, "Panels"),
        Step::Button(text) => crate::hud_probe::rendered_button(world, text),
        Step::Move(cell) => return map_point(world, cell).unwrap(),
        Step::Speed => {
            return button_point(world, ClockButtonAction::SelectSpeed(SpeedLevel::Five)).unwrap();
        }
        Step::ContactSpeed => {
            return button_point(world, ClockButtonAction::SelectSpeed(SpeedLevel::Three)).unwrap();
        }
        Step::Pause | Step::PauseContact => {
            return button_point(world, ClockButtonAction::PauseToggle).unwrap();
        }
        Step::CloseReports => return crate::command_tray::probe_close(world).unwrap(),
        Step::Draw => return button_point(world, ToolbarAction::FrontLine).unwrap(),
        Step::Commit => return button_point(world, ToolbarAction::ConfirmFrontLine).unwrap(),
        _ => unreachable!(),
    }
    .unwrap_or_else(|| panic!("missing visible action {step:?}"));
    center(world, entity)
}

fn inject(world: &mut World) {
    let run = world.resource::<Run>();
    let (step, phase, frame) = (run.steps[run.index], run.phase, run.frame);
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    if frame < 70 {
        return;
    }
    let double = matches!(step, Step::Hq(..) | Step::HqArmy);
    let press_phase = if matches!(step, Step::PauseContact) {
        0
    } else {
        8
    };
    let press = phase == press_phase || double && phase == 10;
    if press && matches!(step, Step::Withdraw) {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyV);
    }
    if press && matches!(step, Step::Independent) {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyU);
    }
    if press && matches!(step, Step::Undo) {
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::ControlLeft);
        keys.press(KeyCode::KeyZ);
    }
    let release = if matches!(step, Step::SameFrame) {
        press
    } else if matches!(step, Step::Stroke | Step::PiacenzaStroke) {
        phase == 16
    } else {
        phase == press_phase + 1 || double && phase == 11
    };
    let cursor = match step {
        Step::OpenStack
        | Step::Group
        | Step::CloseStack
        | Step::OpenOverrideStack
        | Step::OverrideGroup
            if press || release =>
        {
            if press {
                let unit = match step {
                    Step::OpenOverrideStack | Step::OverrideGroup => {
                        world.resource::<Run>().intervention.unwrap().0
                    }
                    _ => hq(world, command(world, FormationKind::Army)),
                };
                let point = if matches!(step, Step::CloseStack) {
                    access_point(world, AccessAction::Close)
                } else if let Some(key) = unit_group(world, unit) {
                    match step {
                        Step::OpenStack | Step::OpenOverrideStack => {
                            access_point(world, AccessAction::Open(key))
                        }
                        _ if access_point(world, AccessAction::Unit(unit)).is_some() => None,
                        _ => access_point(world, AccessAction::Group(key)),
                    }
                } else {
                    None
                };
                world.resource_mut::<Run>().point = point;
            }
            world.resource::<Run>().point
        }
        Step::CloseAssignment
            if !world
                .resource::<crate::hud::HudLayout>()
                .visible(crate::hud::HudPanel::Assignment) =>
        {
            None
        }
        Step::CloseReports if crate::command_tray::probe_open(world).is_none() => None,
        Step::OpenTray if crate::command_tray::probe_open(world) == Some(None) => None,
        Step::Connected if press || release => Some(boundary(world, 0, 0)),
        Step::SameFrame if press => {
            use bevy::{
                input::{ButtonState, mouse::MouseButtonInput},
                window::{CursorMoved, PrimaryWindow, WindowEvent},
            };
            let window = world
                .query_filtered::<Entity, With<PrimaryWindow>>()
                .single(world)
                .unwrap();
            let scale = world.resource::<UiScale>().0;
            let start = boundary(world, -4, -1);
            let end = boundary(world, 3, 0);
            for (point, state) in [(start, ButtonState::Pressed), (end, ButtonState::Released)] {
                world.write_message(WindowEvent::CursorMoved(CursorMoved {
                    window,
                    position: point * scale,
                    delta: None,
                }));
                world.write_message(WindowEvent::MouseButtonInput(MouseButtonInput {
                    window,
                    button: MouseButton::Left,
                    state,
                }));
            }
            Some(end)
        }
        Step::Fast if press || release => Some(if press {
            boundary(world, -4, -1) + Vec2::new(-4., 2.)
        } else {
            boundary(world, 3, 0) + Vec2::new(4., -2.)
        }),
        Step::Stroke | Step::PiacenzaStroke if (8..=16).contains(&phase) => {
            if press {
                let (first, last) = if step == Step::PiacenzaStroke {
                    (-6, 5)
                } else {
                    (-4, 3)
                };
                let ends = (boundary(world, first, -1), boundary(world, last, 0));
                world.resource_mut::<Run>().stroke = Some(ends);
            }
            let (start, end) = world.resource::<Run>().stroke.unwrap();
            Some(start.lerp(end, (phase - 8) as f32 / 8.))
        }
        Step::V12(step) if press || release => {
            if press {
                let point = v12::point(world, step);
                world.resource_mut::<Run>().point = point;
            }
            world.resource::<Run>().point
        }
        Step::Hq(..)
        | Step::HqArmy
        | Step::FirstCorps
        | Step::OpenTray
        | Step::LocateSelected
        | Step::ChooseSuperior
        | Step::Tray(..)
        | Step::TrayCorps(..)
        | Step::TrayArmy
        | Step::Create(..)
        | Step::ConfirmArmy
        | Step::Root(_)
        | Step::Assign
        | Step::AssignArmy
        | Step::AssignGroup
        | Step::HostileObjective
        | Step::DepthTarget(_)
        | Step::SelectOverride
        | Step::MoveTool
        | Step::OverrideMove
        | Step::ContactSpeed
        | Step::PauseContact
        | Step::OobArmy
        | Step::Oob(..)
        | Step::CloseAssignment
        | Step::AcceptMarch
        | Step::Button(_)
        | Step::Move(_)
        | Step::Speed
        | Step::Pause
        | Step::Draw
        | Step::CloseReports
        | Step::Commit
            if press || release =>
        {
            if press {
                let pos = locate(world, step);
                world.resource_mut::<Run>().point = Some(pos);
            }
            world.resource::<Run>().point
        }
        _ => None,
    };
    let scale = world.resource::<UiScale>().0;
    for mut w in world.query::<&mut Window>().iter_mut(world) {
        w.bypass_change_detection().focused = true;
        w.bypass_change_detection()
            .set_cursor_position(cursor.map(|p| p * scale));
    }
    if cursor.is_some() {
        if double && release {
            eprintln!(
                "HQ release {step:?} {:.4} s at {cursor:?}",
                world.resource::<Time>().elapsed_secs_f64()
            );
        }
        if (matches!(
            step,
            Step::Hq(_, true)
                | Step::Tray(_, true)
                | Step::TrayCorps(_, true)
                | Step::Oob(_, true)
                | Step::Assign
                | Step::AssignArmy
                | Step::AssignGroup
                | Step::Connected
        ) || matches!(step, Step::V12(step) if v12::ctrl(step)))
            && !world.resource::<Run>().paging
        {
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
        }
        let button = if matches!(
            step,
            Step::Move(_)
                | Step::Assign
                | Step::AssignArmy
                | Step::AssignGroup
                | Step::HostileObjective
                | Step::DepthTarget(_)
                | Step::OverrideMove
        ) || matches!(step, Step::V12(step) if v12::right(step))
        {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        if !press {
            mouse.clear();
        }
        if release {
            mouse.release(button);
        }
    }
}

fn live_plans(game: &GameState) -> impl Iterator<Item = &ech_sim::RelocationPlan> {
    game.relocation_plans().filter(|p| {
        p.participants
            .iter()
            .any(|u| game.relocation_owner(u.unit_id) == Some(p.id))
    })
}

fn first_contact(game: &GameState, owner: FormationId) -> bool {
    let Some(source) = game.front_line_order_for_formation(owner) else {
        return false;
    };
    let Some(objective) = game.objective_for_source(source.id()) else {
        return false;
    };
    game.combats().any(|battle| {
        battle.attacking_faction() == objective.faction
            && battle
                .attackers()
                .any(|member| objective.participants.contains(&member.unit_id()))
    })
}

fn manual_intervention(game: &GameState, owner: FormationId) -> (UnitId, Cell) {
    let line = game.front_line_order_for_formation(owner).unwrap();
    let objective = game.objective_for_source(line.id()).unwrap();
    // Choose a non-engaged actual participant with an active planner route if
    // possible. Take one rear-facing, empty friendly neighbour with capacity.
    // The click still crosses ordinary movement admission.
    let candidates = objective.participants.iter().filter_map(|&id| {
        let unit = game.unit(id)?;
        if unit.role() != ech_sim::UnitRole::Battalion
            || !unit.is_on_map()
            || game.engagement_for_unit(id).is_some()
            || !unit.is_organised_combat_unit()
        {
            return None;
        }
        let origin = unit.position();
        let target = origin
            .checked_neighbours()?
            .into_iter()
            .filter(|&cell| {
                game.control_at(cell) == Some(TerritorialControl::Controlled(objective.faction))
                    && cell.distance_to(objective.objective.target)
                        > origin.distance_to(objective.objective.target)
                    && game
                        .map()
                        .get(cell)
                        .is_some_and(|tile| tile.is_traversable())
                    && game.occupants_at(cell).is_empty()
                    && game
                        .remaining_capacity(cell, objective.faction)
                        .is_some_and(|capacity| capacity.value() >= unit.stack_cost().value())
            })
            .min()?;
        let active = game
            .order(id)
            .is_some_and(|order| order.status().is_active());
        Some((!active, id, target))
    });
    let (_, unit, target) = candidates
        .min()
        .expect("non-engaged Battalion with a legal rear cell");
    (unit, target)
}

fn verify(world: &mut World) {
    let run = world.resource::<Run>();
    assert!(
        run.start.elapsed().as_secs() < 240,
        "native workflow timed out"
    );
    if run.frame < 70 {
        return;
    }
    let (step, phase) = (run.steps[run.index], run.phase);
    if let Step::V12(step) = step {
        let done = v12::verify(world, step, phase);
        let mut run = world.resource_mut::<Run>();
        if done {
            run.phase = 0;
            run.index += 1;
        } else if phase >= 16 && run.paging {
            // Compact browser exposure uses real dock/page controls. Retry
            // the exact row only after their layout has settled.
            run.paging = false;
            run.phase = 0;
        } else {
            run.phase = run.phase.saturating_add(1);
        }
        return;
    }
    let game = state(world);
    let tick = game.clock().elapsed().value();
    if matches!(step, Step::Arrive) {
        assert!(live_plans(game).next().is_some());
        assert!(
            live_plans(game).all(|p| tick < p.issued_at.value() + 750),
            "march did not complete"
        );
        if !live_plans(game).all(|plan| plan.status == RelocationStatus::Completed) {
            return;
        }
        for plan in live_plans(game) {
            for p in &plan.participants {
                assert_eq!(game.unit(p.unit_id).unwrap().position(), p.destination);
                assert_eq!(game.relocation_owner(p.unit_id), Some(plan.id));
            }
        }
    } else if let Step::VerifyCapture(owner) = step {
        let (target, started) = run.objective.unwrap();
        let source = game
            .front_line_order_for_formation(owner)
            .expect("objective source");
        let objective = game
            .objective_for_source(source.id())
            .expect("retained objective");
        assert_eq!(objective.objective.target, target);
        if tick < started.value() + 480
            && objective.status != ech_sim::FrontLineObjectiveStatus::Secured
        {
            return;
        }
        let occupied = game
            .occupants_at(target)
            .iter()
            .any(|unit| objective.participants.contains(unit));
        eprintln!(
            "Physical point {owner} {target:?} t{tick} status={:?} control={:?} occupied={occupied}",
            objective.status,
            game.control_at(target)
        );
        assert!(
            objective
                .participants
                .iter()
                .any(|&id| game.unit(id).unwrap().position()
                    != run.before.as_ref().unwrap().unit(id).unwrap().position())
        );
        if target == Cell::new(3, 0) && owner == FormationId::new(112) {
            assert!(matches!(
                objective.status,
                ech_sim::FrontLineObjectiveStatus::Waiting(_)
            ));
            assert!(!occupied);
            assert_eq!(
                game.control_at(target),
                Some(TerritorialControl::Controlled(objective.faction.opposite()))
            );
        } else {
            assert_eq!(
                game.control_at(target),
                Some(TerritorialControl::Controlled(objective.faction))
            );
            assert!(occupied);
            assert_eq!(objective.status, ech_sim::FrontLineObjectiveStatus::Secured);
        }
        game.validate_combat_indexes().unwrap();
    } else if matches!(step, Step::WaitContact) {
        let (_, started) = run.objective.unwrap();
        assert!(
            tick < started.value() + 750,
            "objective never reached physical combat"
        );
        let owner = commands(world, FormationKind::Army)
            .first()
            .copied()
            .unwrap_or_else(|| {
                if world.resource::<SimulationResource>().player_faction() == Some(FactionId::SideB)
                {
                    FormationId::new(210)
                } else {
                    FIRST
                }
            });
        if !first_contact(game, owner) {
            return;
        }
        let before = run.before.as_ref().unwrap();
        let moved = game
            .effective_operational_manoeuvre_battalion_ids(owner)
            .iter()
            .any(|&id| before.unit(id).unwrap().position() != game.unit(id).unwrap().position());
        assert!(
            moved,
            "admitted objective did not move any Battalion physically"
        );
        game.validate_combat_indexes().unwrap();
        game.validate_movement_order_index().unwrap();
    } else if matches!(step, Step::ContinueRestored) {
        let saved = run.saved.as_ref().unwrap();
        let (unit, destination) = run.intervention.unwrap();
        let elapsed = tick - saved.clock().elapsed().value();
        assert!(
            elapsed < 300,
            "restored manual intervention never physically arrived"
        );
        if elapsed < 24 || game.unit(unit).unwrap().position() != destination {
            return;
        }
        let mut replay = saved.clone();
        replay.advance_ticks(elapsed);
        assert!(
            replay == *game,
            "restored continuation differs from same-input replay"
        );
    } else if (matches!(step, Step::WaitSaved) && !crate::save_load::probe_saved_notice(world))
        || (matches!(step, Step::WaitLoaded) && !crate::save_load::probe_loaded_notice(world))
    {
        return;
    } else if matches!(step, Step::WaitDefensiveCorps) {
        let before = run.before.as_ref().unwrap();
        assert!(
            tick < before.clock().elapsed().value() + 1000,
            "Corps defence never physically deployed"
        );
        let line = game.front_line_orders().next().expect("authored line");
        if game
            .physical_frontage_observation(line.id())
            .is_none_or(|o| o.occupied() < 8)
        {
            return;
        }
        assert!(game.defensive_operation(line.id()).is_some());
        assert_eq!(
            line.commanding_formation(),
            commands(world, FormationKind::ArmyCorps)[0]
        );
    } else if let Step::WaitFront(expected) = step {
        let before = run.before.as_ref().unwrap();
        assert!(
            tick < before.clock().elapsed().value() + 1000,
            "front never physically deployed"
        );
        let line = game.front_line_orders().next().expect("authored line");
        if game
            .physical_frontage_observation(line.id())
            .is_none_or(|o| o.occupied() < 8)
        {
            return;
        }
        assert_eq!(line.deployment().unit_ids().len(), expected);
        assert!(live_plans(game).next().is_none());
        let moved = before
            .effective_operational_manoeuvre_battalion_ids(FIRST)
            .into_iter()
            .filter(|&id| before.unit(id).unwrap().position() != game.unit(id).unwrap().position())
            .count();
        eprintln!(
            "Physical frontage held={} assigned={expected} First Division moved={moved} live marches=0",
            game.physical_frontage_observation(line.id())
                .unwrap()
                .occupied()
        );
        assert!(moved > 0);
        assert!(
            line.deployment()
                .unit_ids()
                .iter()
                .all(|&id| game.relocation_owner(id).is_none())
        );
    } else if phase
        < if matches!(step, Step::Stroke | Step::PiacenzaStroke) {
            23
        } else {
            16
        }
    {
        world.resource_mut::<Run>().phase += 1;
        return;
    }
    if run.paging {
        let mut run = world.resource_mut::<Run>();
        run.paging = false;
        run.phase = 0;
        return;
    }
    let selected = world
        .resource::<FormationSelection>()
        .iter()
        .collect::<Vec<_>>();
    eprintln!(
        "Project Echelon {step:?} t{tick} selected={selected:?}, physical={:?} plans={} {}",
        world.resource::<MapSelection>().units(),
        game.relocation_plans().count(),
        world.resource::<RelocationUi>().feedback
    );
    match step {
        Step::Snapshot(name) => {
            let path = run.directory.join(format!("{name}.ppm"));
            if name == "02-corps-selected" {
                assert_eq!(selected.len(), 2);
                for (&id, expected) in selected.iter().zip(["Defence", "In place"]) {
                    let label = crate::command_tray::probe_row_text(world, id).unwrap();
                    assert!(
                        label.contains(expected),
                        "Reopened tray for {id:?}: {label}"
                    );
                }
            }
            crate::hud_probe::save_screenshot(world, path)
        }
        Step::LocateSelected => {
            assert_eq!(selected, [FIRST]);
            assert!(world.resource::<CommandQueue>().is_empty());
        }
        Step::ChooseSuperior => {
            assert_eq!(selected, [THIRD]);
            assert!(
                world
                    .resource::<crate::hud::HudLayout>()
                    .visible(crate::hud::HudPanel::Assignment)
            );
            assert!(world.resource::<CommandQueue>().is_empty());
        }
        Step::CheckPair(a, b) => {
            assert_eq!(selected, [a, b]);
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert!(world.resource::<CommandQueue>().is_empty());
        }
        Step::PiacenzaStroke => {
            let tool = world.resource::<crate::frontline::FrontLineToolState>();
            assert_eq!(tool.probe_edges().len(), 24);
            assert!(tool.proposal_ready());
        }
        Step::Connected | Step::Fast | Step::SameFrame | Step::Undo => {
            let tool = world.resource::<crate::frontline::FrontLineToolState>();
            let edges = tool.probe_edges().len();
            eprintln!("Preview edges={edges} ready={}", tool.proposal_ready());
            match step {
                Step::Connected => assert!(tool.proposal_ready() && edges > 16),
                Step::Fast | Step::SameFrame => assert!(tool.proposal_ready() && edges == 16),
                _ => assert_eq!(edges, 0),
            }
        }
        Step::CheckLive => {
            let before = run.before.as_ref().unwrap();
            assert_eq!(live_plans(game).count(), 2);
            assert!(game.relocation_plans().eq(before.relocation_plans()));
            for unit in live_plans(before).flat_map(|p| &p.participants) {
                let id = unit.unit_id;
                assert_eq!(game.relocation_owner(id), before.relocation_owner(id));
                assert_eq!(game.order(id), before.order(id));
                assert_eq!(
                    game.unit(id).unwrap().position(),
                    before.unit(id).unwrap().position()
                );
            }
        }
        Step::CheckGroup(attached) => {
            let group = command(world, FormationKind::ArmyGroup);
            let army = command(world, FormationKind::Army);
            assert!(game.unit(hq(world, group)).is_some());
            assert_eq!(
                game.oob()
                    .effective_parent(army, game.clock().elapsed())
                    .is_some_and(|p| p.id() == group),
                attached
            );
            assert_eq!(
                game.effective_operational_manoeuvre_battalion_ids(army)
                    .len(),
                18
            );
            assert_eq!(
                game.effective_operational_manoeuvre_battalion_ids(group)
                    .len(),
                if attached { 18 } else { 0 }
            );
        }
        Step::CheckMarch(n) => {
            let roots = live_plans(game)
                .map(|p| p.preview.request.formation)
                .collect::<Vec<_>>();
            assert_eq!(roots.len(), n);
            assert_eq!(roots, selected);
            assert_eq!(
                live_plans(game)
                    .map(|p| p.preview.request.hq_destination)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                n
            );
            for plan in live_plans(game) {
                assert!(
                    plan.participants
                        .iter()
                        .all(|p| game.relocation_owner(p.unit_id) == Some(plan.id))
                );
            }
        }
        Step::FirstCorps => {
            assert_eq!(selected, [commands(world, FormationKind::ArmyCorps)[0]]);
        }
        Step::OobArmy | Step::HqArmy | Step::TrayArmy => {
            assert_eq!(selected, [command(world, FormationKind::Army)]);
            assert!(world.resource::<MapSelection>().units().is_empty());
        }
        Step::ConfirmArmy => {
            let owner = command(world, FormationKind::Army);
            let before = run.before.as_ref().unwrap();
            let corps = commands(world, FormationKind::ArmyCorps);
            assert_eq!(corps.len(), 2);
            assert_eq!(
                game.effective_operational_manoeuvre_battalion_ids(owner)
                    .len(),
                34
            );
            for child in corps {
                assert_eq!(
                    game.oob()
                        .effective_parent(child, game.clock().elapsed())
                        .unwrap()
                        .id(),
                    owner
                );
            }
            for unit in before.units() {
                let id = unit.id();
                assert_eq!(game.unit(id).unwrap().position(), unit.position());
                assert_eq!(game.order(id), before.order(id));
                assert_eq!(game.relocation_owner(id), before.relocation_owner(id));
            }
            let line = before.front_line_orders().next().unwrap();
            assert_eq!(game.front_line_order(line.id()), Some(line));
        }
        Step::CheckFirstArmy => {
            let owner = command(world, FormationKind::Army);
            let corps = commands(world, FormationKind::ArmyCorps);
            assert_eq!(corps.len(), 2);
            assert_eq!(
                game.oob()
                    .effective_children(owner, game.clock().elapsed())
                    .iter()
                    .map(|child| child.id())
                    .collect::<Vec<_>>(),
                [corps[0]]
            );
            assert!(
                game.oob()
                    .effective_parent(corps[1], game.clock().elapsed())
                    .is_none()
            );
            assert_eq!(
                game.effective_operational_manoeuvre_battalion_ids(owner)
                    .len(),
                18
            );
        }
        Step::CheckArmyAssignment => {
            let owner = command(world, FormationKind::Army);
            let corps = commands(world, FormationKind::ArmyCorps);
            let before = run.before.as_ref().unwrap();
            let child = corps[1];
            assert_eq!(
                game.oob()
                    .effective_parent(child, game.clock().elapsed())
                    .unwrap()
                    .id(),
                owner
            );
            assert_eq!(
                game.effective_operational_manoeuvre_battalion_ids(owner)
                    .len(),
                34
            );
            for unit in before.units() {
                assert_eq!(game.unit(unit.id()).unwrap().position(), unit.position());
                assert_eq!(game.order(unit.id()), before.order(unit.id()));
                assert_eq!(
                    game.relocation_owner(unit.id()),
                    before.relocation_owner(unit.id())
                );
            }
        }
        Step::InspectDivision => {
            assert_eq!(selected, [FIRST]);
            let source = game.front_line_order_for_formation(FIRST).unwrap();
            let objective = game.objective_for_source(source.id()).unwrap();
            let plan = game
                .offensive_plan(objective.offensive_plan.unwrap())
                .unwrap();
            assert!(game.is_tactical_point(plan.id));
            assert_eq!(
                plan.execution
                    .participants
                    .iter()
                    .map(|p| p.responsibility)
                    .collect::<BTreeSet<_>>()
                    .len(),
                3
            );
            assert!(first_contact(game, FIRST));
            world
                .resource_mut::<crate::hud::HudLayout>()
                .open_details(crate::hud::HudDetails::Selection);
        }
        Step::ScrollTactics => {
            assert_eq!(
                crate::operational_ui::dossier::visible_page(world),
                Some(crate::operational_ui::dossier::Page::Operations)
            );
            let mut scroll = world.query_filtered::<&mut ScrollPosition, With<crate::operational_ui::InspectorViewport>>();
            scroll.single_mut(world).unwrap().y = 560.;
        }
        Step::CheckObjective => {
            let owner = command(world, FormationKind::Army);
            let before = run.before.as_ref().unwrap();
            let march = before.formation_relocation(owner).unwrap();
            assert_eq!(march.preview.participants.len(), 42);
            assert!(live_plans(game).next().is_none());
            let source = game.front_line_order_for_formation(owner).unwrap();
            let objective = game.objective_for_source(source.id()).unwrap();
            assert_eq!(objective.owner, owner);
            assert_eq!(objective.objective.target, run.objective.unwrap().0);
            assert_ne!(objective.execution_source, source.id());
            assert_eq!(
                game.oob()
                    .formation(objective.execution_owner)
                    .unwrap()
                    .kind(),
                FormationKind::ArmyCorps
            );
            assert_eq!(
                game.oob()
                    .effective_parent(objective.execution_owner, game.clock().elapsed())
                    .unwrap()
                    .id(),
                owner
            );
            assert!(!objective.participants.is_empty());
            assert!(game.offensive_plan_for_source(source.id()).is_none());
            let executing: BTreeSet<_> = game
                .effective_operational_manoeuvre_battalion_ids(objective.execution_owner)
                .into_iter()
                .collect();
            assert!(objective.participants.is_subset(&executing));
            assert_eq!(
                game.relocation_plan(march.id).unwrap().status,
                RelocationStatus::Cancelled
            );
            eprintln!(
                "Army objective {:?}, delegated to {:?}, {} participants",
                objective.objective.target,
                objective.execution_owner,
                objective.participants.len()
            );
        }
        Step::PauseContact => {
            assert!(world.resource::<ClockControl>().is_paused());
        }
        Step::PrepareOverride => {
            assert!(world.resource::<ClockControl>().is_paused());
            let owner = command(world, FormationKind::Army);
            let intervention = manual_intervention(game, owner);
            let before = game.clone();
            eprintln!(
                "Manual intervention unit {} to {:?}",
                intervention.0, intervention.1
            );
            let mut run = world.resource_mut::<Run>();
            run.intervention = Some(intervention);
            run.before = Some(before);
        }
        Step::SelectOverride => {
            assert!(selected.is_empty());
            assert_eq!(
                world.resource::<MapSelection>().single_selected_unit(),
                Some(run.intervention.unwrap().0)
            );
        }
        Step::CheckOverride => {
            let (unit, destination) = run.intervention.unwrap();
            let before = run.before.as_ref().unwrap();
            let order = game.order(unit).expect("explicit unit movement order");
            assert_eq!(order.destination(), Some(destination));
            assert_eq!(order.source(), MovementPlanSource::Direct);
            assert_ne!(game.order(unit), before.order(unit));
            let owner = command(world, FormationKind::Army);
            let source = game.front_line_order_for_formation(owner).unwrap();
            let objective = game.objective_for_source(source.id()).unwrap();
            assert_eq!(objective.objective.target, run.objective.unwrap().0);
            assert!(game.combats().eq(before.combats()));
            game.validate_movement_order_index().unwrap();
            game.validate_combat_indexes().unwrap();
        }
        Step::OpenSave => {
            assert!(world.resource::<ClockControl>().is_paused());
            let saved = game.clone();
            world.resource_mut::<Run>().saved = Some(saved);
            crate::save_load::open_save(world);
            crate::save_load::probe_enter_save_name(world, "Tactical formation flow");
        }
        Step::SubmitSave => {
            crate::save_load::probe_assert_save_rendered(world);
            crate::save_load::probe_submit_save(world);
        }
        Step::WaitSaved => {
            crate::save_load::probe_close_notice(world);
            crate::save_load::open_load(world);
        }
        Step::SelectLoad => {
            if !crate::save_load::probe_select_named_load(world, "Tactical formation flow") {
                return;
            }
        }
        Step::SubmitLoad => crate::save_load::probe_submit_load(world),
        Step::WaitLoaded => crate::save_load::probe_close_notice(world),
        Step::CheckRestored => {
            assert!(world.resource::<ClockControl>().is_paused());
            let saved = run.saved.as_ref().unwrap();
            assert_eq!(
                ech_sim::FrozenSimulation::capture(saved)
                    .unwrap()
                    .canonical_digest()
                    .unwrap(),
                ech_sim::FrozenSimulation::capture(game)
                    .unwrap()
                    .canonical_digest()
                    .unwrap()
            );
            game.validate_movement_order_index().unwrap();
            game.validate_combat_indexes().unwrap();
        }
        Step::CheckFullArmyMarch => {
            let owner = command(world, FormationKind::Army);
            assert_eq!(selected, [owner]);
            assert_eq!(live_plans(game).count(), 1);
            let plan = game.formation_relocation(owner).unwrap();
            assert_eq!(
                plan.preview
                    .participants
                    .iter()
                    .filter(|p| p.role == ech_sim::UnitRole::Battalion)
                    .count(),
                34
            );
            assert_eq!(
                plan.preview
                    .participants
                    .iter()
                    .filter(|p| p.role == ech_sim::UnitRole::Headquarters)
                    .count(),
                8
            );
            assert_eq!(plan.participants.len(), 42);
            assert!(
                plan.participants
                    .iter()
                    .all(|p| game.relocation_owner(p.unit_id) == Some(plan.id))
            );
        }
        Step::VerifyTransfer => {
            let before = run.before.as_ref().unwrap();
            let corps = command(world, FormationKind::ArmyCorps);
            assert_eq!(
                game.oob()
                    .effective_parent(FIRST, game.clock().elapsed())
                    .unwrap()
                    .id(),
                corps
            );
            assert_eq!(
                game.handoff_for(FIRST).unwrap().status,
                ech_sim::HandoffStatus::Completed
            );
            let plan = before.formation_relocation(FIRST).unwrap();
            assert_eq!(game.formation_relocation(FIRST), Some(plan));
            for p in &plan.participants {
                assert_eq!(game.relocation_owner(p.unit_id), Some(plan.id));
                assert_eq!(
                    game.unit(p.unit_id).unwrap().position(),
                    before.unit(p.unit_id).unwrap().position()
                );
                assert_eq!(game.order(p.unit_id), before.order(p.unit_id));
            }
        }
        Step::VerifyWithdrawal => {
            let corps = command(world, FormationKind::ArmyCorps);
            let division = if world.resource::<SimulationResource>().player_faction()
                == Some(FactionId::SideB)
            {
                FormationId::new(210)
            } else {
                FIRST
            };
            assert_eq!(
                game.oob()
                    .effective_parent(division, game.clock().elapsed())
                    .unwrap()
                    .id(),
                corps
            );
            assert_eq!(game.front_line_orders().count(), 0);
            assert_eq!(
                game.handoff_for(corps).unwrap().status,
                ech_sim::HandoffStatus::Completed
            );
        }
        Step::Pending => {
            assert_eq!(
                game.handoff_for(FIRST).unwrap().status,
                ech_sim::HandoffStatus::Waiting(ech_sim::HandoffWait::Relocation)
            );
        }
        Step::Cancelled => {
            assert_eq!(
                game.handoff_for(FIRST).unwrap().status,
                ech_sim::HandoffStatus::Cancelled
            );
            let before = run.before.as_ref().unwrap();
            assert!(game.relocation_plans().eq(before.relocation_plans()));
            for p in &live_plans(before).next().unwrap().participants {
                assert_eq!(
                    game.relocation_owner(p.unit_id),
                    before.relocation_owner(p.unit_id)
                );
                assert_eq!(game.order(p.unit_id), before.order(p.unit_id));
            }
        }
        Step::Finish => {
            assert!(world.resource::<ClockControl>().is_paused());
            eprintln!("Project Echelon stability route PASS");
            world.write_message(AppExit::Success);
            return;
        }
        _ => {}
    }
    let mut run = world.resource_mut::<Run>();
    run.phase = 0;
    run.index += 1;
}
