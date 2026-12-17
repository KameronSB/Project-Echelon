//! Mission review and operational evidence use retained stable identities.
use super::*;
use ech_core::MicroHexCoord;
use ech_sim::{
    CombatId, FrontageMissionId, FrontageMissionKind as Kind, FrontageMissionPreview,
    FrontageMissionReason, FrontageMissionRequest, FrontageMissionStatus as Status, GameCommand,
    GameState, OffensivePlanId, OffensiveRecoveryStamp,
};

pub(super) const CONTROLS: usize = 10;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Navigation {
    #[default]
    Summary,
    Recovery {
        blocker: usize,
        option: usize,
    },
    Assign {
        focus: Focus,
        candidate: usize,
        kind: Kind,
    },
    Mission(FrontageMissionId),
    Release(FrontageMissionId),
    Missions(usize),
    Strength(super::strength_report::Page),
}

#[derive(Clone)]
pub(super) enum Action {
    Navigate(Navigation),
    Highlight(Focus),
    Confirm(FrontageMissionPreview),
    Release(FrontageMissionId, u64),
    Recover(OffensiveRecoveryStamp),
    Inspect(OffensivePlanId, Target),
    Strength(super::strength_report::Action),
}

#[derive(Clone, Copy)]
pub(super) enum Target {
    Hex(MicroHexCoord),
    Unit(UnitId),
    Battle(CombatId),
}

#[derive(Default)]
pub(super) struct View {
    pub(super) detail: String,
    pub(super) controls: Vec<(Action, String)>,
}

pub(super) fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Contain => "Contain pocket",
        Kind::Reduce => "Reduce pocket",
        Kind::HoldSecondary => "Hold secondary front",
    }
}

fn status_label(status: Status) -> &'static str {
    match status {
        Status::Active => "Active",
        Status::Suspended => "Suspended",
        Status::Completed => "Completed",
        Status::Released => "Released",
    }
}

fn candidates(state: &GameState, source_owner: FormationId) -> Vec<FormationId> {
    let country = state.command_formation_country(source_owner);
    let tick = state.clock().elapsed();
    let roots = country
        .into_iter()
        .flat_map(|country| state.independent_commands(country))
        .map(|row| row.formation);
    let child_corps = state
        .oob()
        .effective_children(source_owner, tick)
        .into_iter()
        .filter(|owner| owner.kind() == ech_sim::FormationKind::ArmyCorps)
        .map(ech_sim::FormationRecord::id);
    roots
        .chain(child_corps)
        .filter(|&owner| owner != source_owner)
        .filter(|&owner| {
            state.oob().formation(owner).is_some_and(|record| {
                record.is_active()
                    && record.capabilities().can_execute_operations()
                    && record.kind() != ech_sim::FormationKind::Army
            })
        })
        .collect()
}

fn reason_label(reason: FrontageMissionReason) -> &'static str {
    use FrontageMissionReason::*;
    match reason {
        CurrentContact => "Current contact",
        ProjectionPending => "Frontage update pending",
        TopologyChanged => "Contact changed",
        Reconnected => "Pocket reconnected",
        MergeNeedsAssignment => "Merged contact needs a new assignment",
        PocketCleared => "Pocket cleared",
        SourceRemoved => "Source frontage removed",
        OwnerUnavailable => "Command unavailable",
        ExplicitRelease => "Released by command",
    }
}

fn related_mission(
    game: &GameState,
    owner: FormationId,
    mission: &ech_sim::FrontageMission,
) -> bool {
    mission.request.owner == owner
        || game
            .front_line_order_for_formation(owner)
            .is_some_and(|line| line.id() == mission.request.source)
}

fn plan_for(game: &GameState, owner: FormationId) -> Option<OffensivePlanId> {
    let source = game.front_line_order_for_formation(owner)?.id();
    game.offensive_plan_for_source(source).map(|plan| plan.id)
}

impl View {
    pub(super) fn visible(&self) -> bool {
        !self.detail.is_empty() || !self.controls.is_empty()
    }

    pub(super) fn button(&mut self, action: Action, label: impl Into<String>) {
        self.controls.push((action, label.into()));
    }

    pub(super) fn navigation(&mut self, nav: Navigation, label: impl Into<String>) {
        self.button(Action::Navigate(nav), label);
    }

    fn close(&mut self) {
        self.navigation(Navigation::Summary, "Close review");
    }

    pub(super) fn read(sim: &SimulationResource, owner: FormationId, nav: Navigation) -> Self {
        let game = sim.state();
        let mut view = Self::default();
        match nav {
            Navigation::Summary => {
                super::strength_report::summary(&mut view, game, owner);
                if plan_for(game, owner)
                    .and_then(|id| game.offensive_plan(id))
                    .is_some_and(|plan| {
                        plan.execution.phase == ech_sim::OffensiveExecutionPhase::Active
                    })
                {
                    view.navigation(
                        Navigation::Recovery {
                            blocker: 0,
                            option: 0,
                        },
                        "Review recovery",
                    );
                }
                if game
                    .frontage_missions()
                    .any(|mission| related_mission(game, owner, mission))
                {
                    view.navigation(Navigation::Missions(0), "Inspect missions");
                }
            }
            Navigation::Assign {
                focus,
                candidate,
                kind,
            } => {
                view.assignment(sim, owner, focus, candidate, kind);
            }
            Navigation::Missions(page) => {
                let mut missions: Vec<_> = game
                    .frontage_missions()
                    .filter(|mission| related_mission(game, owner, mission))
                    .collect();
                missions.sort_by_key(|mission| {
                    (
                        matches!(mission.status, Status::Completed | Status::Released),
                        mission.id,
                    )
                });
                if let Some(mission) = missions.get(page) {
                    view.detail = format!(
                        "Mission {} of {} · {} · {}",
                        page + 1,
                        missions.len(),
                        kind_label(mission.request.kind),
                        status_label(mission.status)
                    );
                    view.navigation(Navigation::Mission(mission.id), "Inspect mission");
                    if let Some(previous) = page.checked_sub(1) {
                        view.navigation(Navigation::Missions(previous), "Previous mission");
                    }
                    if page + 1 < missions.len() {
                        view.navigation(Navigation::Missions(page + 1), "Next mission");
                    }
                } else {
                    view.detail = "No retained missions for this command.".into();
                }
                view.close();
            }
            Navigation::Mission(id) | Navigation::Release(id) => {
                if let Some(mission) = game
                    .frontage_mission(id)
                    .filter(|mission| related_mission(game, owner, mission))
                {
                    let name = unit_inspector::formation_label(game, Some(mission.request.owner));
                    view.detail = format!(
                        "{} · {}
{name} · {} Bn · {} edges",
                        kind_label(mission.request.kind),
                        status_label(mission.status),
                        mission.participants.len(),
                        mission.edges.len()
                    );
                    view.detail
                        .push_str(&format!("\n{}", reason_label(mission.reason)));
                    if mission.status == Status::Active
                        && let Some(focus) = Focus::for_mission(game, mission)
                        && focus.current(sim, owner)
                    {
                        view.button(Action::Highlight(focus), "Highlight mission");
                    }
                    if matches!(mission.status, Status::Active | Status::Suspended) {
                        if nav == Navigation::Release(id) {
                            view.detail.push_str(
                                "
Release this mission and its automatic orders?",
                            );
                            view.button(Action::Release(id, mission.revision), "Confirm release");
                            view.navigation(Navigation::Mission(id), "Keep mission");
                        } else {
                            view.navigation(Navigation::Release(id), "Release mission");
                        }
                    }
                } else {
                    view.detail = "Mission unavailable.".into();
                }
                view.close();
            }
            Navigation::Recovery { blocker, option } => {
                view.recovery(game, owner, blocker, option);
            }
            Navigation::Strength(page) => {
                super::strength_report::read(&mut view, sim, owner, page);
            }
        }
        view
    }

    fn assignment(
        &mut self,
        sim: &SimulationResource,
        owner: FormationId,
        focus: Focus,
        candidate: usize,
        kind: Kind,
    ) {
        let responsibility::Target::Component(component) = focus.target else {
            return;
        };
        self.close();
        if !focus.current(sim, owner) {
            self.detail =
                "Frontage changed. Select the current contact to review a mission.".into();
            return;
        }
        let game = sim.state();
        if game.frontage_missions().any(|mission| {
            mission.request.source == focus.source
                && mission.request.component == component
                && matches!(mission.status, Status::Active | Status::Suspended)
        }) {
            self.detail = "This contact already has a mission.".into();
            self.navigation(Navigation::Missions(0), "Inspect missions");
            return;
        }
        let candidates = candidates(game, owner);
        let links = |candidate, kind| Navigation::Assign {
            focus,
            candidate,
            kind,
        };
        let Some(&candidate_id) = candidates.get(candidate) else {
            self.detail = "There are no independent commands available for review.".into();
            if !candidates.is_empty() {
                self.navigation(links(0, kind), "First command");
            }
            return;
        };
        self.detail = format!(
            "{} · command {} of {}
{}",
            kind_label(kind),
            candidate + 1,
            candidates.len(),
            unit_inspector::formation_label(game, Some(candidate_id))
        );
        let request = FrontageMissionRequest {
            source: focus.source,
            component,
            generation: focus.generation,
            owner: candidate_id,
            kind,
        };
        match game.preview_frontage_mission(request) {
            Ok(preview) => {
                self.detail.push_str(&format!(
                    "
{} Bn · {} exact contact edges",
                    preview.participants.len(),
                    preview.edges.len()
                ));
                self.button(Action::Confirm(preview), "Confirm mission");
            }
            Err(reason) => self.detail.push_str(&format!(
                "
{reason}"
            )),
        }
        self.button(Action::Highlight(focus), "Highlight contact");
        if let Some(previous) = candidate.checked_sub(1) {
            self.navigation(links(previous, kind), "Previous command");
        }
        if candidate + 1 < candidates.len() {
            self.navigation(links(candidate + 1, kind), "Next command");
        }
        match kind {
            Kind::Contain => self.navigation(links(candidate, Kind::Reduce), "Plan reduction"),
            Kind::Reduce => self.navigation(links(candidate, Kind::Contain), "Plan containment"),
            Kind::HoldSecondary => {}
        }
    }

    fn recovery(&mut self, game: &GameState, owner: FormationId, page: usize, option: usize) {
        self.close();
        let Some(preview) =
            plan_for(game, owner).and_then(|id| game.offensive_recovery_preview(id))
        else {
            self.detail = "Recovery evidence unavailable.".into();
            return;
        };
        let Some(blocker) = preview.blockers.get(page) else {
            self.detail = "No current blockers in this review.".into();
            return;
        };
        self.detail = format!(
            "Blocker {} of {} · {}",
            page + 1,
            preview.blockers.len(),
            blocker.kind.label()
        );
        if let Some(hex) = blocker.coordinate {
            self.detail
                .push_str(&format!(" · ({}, {})", hex.q(), hex.r()));
            self.button(
                Action::Inspect(blocker.plan, Target::Hex(hex)),
                "Locate hex",
            );
        }
        if let Some(unit) = blocker.unit {
            self.button(
                Action::Inspect(blocker.plan, Target::Unit(unit)),
                "Inspect unit",
            );
        }
        if let Some(battle) = blocker.battle {
            self.button(
                Action::Inspect(blocker.plan, Target::Battle(battle)),
                "Inspect battle",
            );
        }
        let options = preview.alternatives;
        let option = option.min(options.len().saturating_sub(1));
        if let Some(&stamp) = options.get(option) {
            let unit = stamp.action.unit();
            let target = stamp.action.coordinate();
            let command = game
                .offensive_plan(stamp.plan)
                .map_or_else(String::new, |plan| {
                    unit_inspector::formation_label(game, Some(plan.owner))
                });
            self.detail.push_str(&format!(
                "\n{} for {command}, unit {unit} \u{b7} affected hex ({}, {})",
                stamp.action.label(),
                target.q(),
                target.r()
            ));
            self.button(Action::Recover(stamp), stamp.action.label());
            if options.len() > 1 {
                self.detail.push_str(&format!(
                    "\nRecovery option {} of {}",
                    option + 1,
                    options.len()
                ));
            }
        }
        let navigation = |blocker, option| Navigation::Recovery { blocker, option };
        if let Some(previous) = page.checked_sub(1) {
            self.navigation(navigation(previous, option), "Previous blocker");
        }
        if page + 1 < preview.blockers.len() {
            self.navigation(navigation(page + 1, option), "Next blocker");
        }
        if let Some(previous) = option.checked_sub(1) {
            self.navigation(navigation(page, previous), "Previous recovery option");
        }
        if option + 1 < options.len() {
            self.navigation(navigation(page, option + 1), "Next recovery option");
        }
    }
}

impl Action {
    pub(super) fn open(self, world: &mut World, owner: FormationId) {
        let sim = world.resource::<SimulationResource>();
        let actor = sim.strategic_country();
        let nav = world.resource::<InspectorState>().dossier;
        if nav.subject != Some(Subject::Formation(owner))
            || nav.page != Page::Operations
            || nav.actor != actor
            || !Subject::Formation(owner).owned(sim)
        {
            return;
        }
        let game = sim.state();
        if let Self::Navigate(next) = self {
            if let Navigation::Assign { focus, .. } = next {
                if !focus.current(sim, owner) {
                    return;
                }
                world.resource_mut::<InspectorState>().dossier.highlight = Some(focus);
            } else if matches!(nav.directives, Navigation::Assign { .. }) {
                world.resource_mut::<InspectorState>().dossier.highlight = None;
            }
            world.resource_mut::<InspectorState>().dossier.directives = next;
            if matches!(
                next,
                Navigation::Assign { .. }
                    | Navigation::Mission(_)
                    | Navigation::Strength(_)
                    | Navigation::Recovery {
                        blocker: 0,
                        option: 0
                    }
            ) {
                for mut scroll in world
                    .query_filtered::<&mut ScrollPosition, With<InspectorViewport>>()
                    .iter_mut(world)
                {
                    scroll.y = 0.;
                }
            }
            return;
        }
        if let Self::Highlight(focus) = self {
            if focus.current(sim, owner) {
                let mut inspector = world.resource_mut::<InspectorState>();
                inspector.dossier.highlight =
                    (inspector.dossier.highlight != Some(focus)).then_some(focus);
            }
            return;
        }
        if let Self::Strength(action) = self {
            if matches!(nav.directives, Navigation::Strength(_)) {
                action.open(world, owner);
            }
            return;
        }
        if let Self::Inspect(plan, target) = self {
            let current = plan_for(game, owner)
                .and_then(|id| game.offensive_recovery_preview(id))
                .is_some_and(|preview| {
                    preview.blockers.iter().any(|blocker| {
                        blocker.plan == plan
                            && match target {
                                Target::Hex(hex) => blocker.coordinate == Some(hex),
                                Target::Unit(unit) => blocker.unit == Some(unit),
                                Target::Battle(battle) => blocker.battle == Some(battle),
                            }
                    })
                });
            if current {
                target.inspect(world);
            }
            return;
        }
        let Some(issuing_faction) = sim.player_faction().or_else(|| {
            actor
                .and_then(|id| game.country(id))
                .map(|country| country.faction)
        }) else {
            return;
        };
        let command = match self {
            Self::Confirm(preview)
                if matches!(nav.directives, Navigation::Assign { focus, .. }
                if focus.source == preview.request.source && focus.generation == preview.request.generation) =>
            {
                GameCommand::AssignFrontageMission {
                    issuing_faction,
                    preview: Box::new(preview),
                }
            }
            Self::Release(mission, expected_revision)
                if nav.directives == Navigation::Release(mission)
                    && game
                        .frontage_mission(mission)
                        .is_some_and(|mission| related_mission(game, owner, mission)) =>
            {
                GameCommand::ReleaseFrontageMission {
                    issuing_faction,
                    mission,
                    expected_revision,
                }
            }
            Self::Recover(stamp) if matches!(nav.directives, Navigation::Recovery { .. }) => {
                GameCommand::RecoverOffensivePlan {
                    issuing_faction,
                    stamp,
                }
            }
            _ => return,
        };
        if sim.permits_command(&command)
            && let Some(mut queue) = world.get_resource_mut::<crate::simulation::CommandQueue>()
        {
            queue.push(command);
        }
    }
}

impl Target {
    pub(super) fn inspect(self, world: &mut World) {
        match self {
            Self::Hex(hex) => {
                let game = world.resource::<SimulationResource>().state();
                let point = crate::offensive::world_cell(game, hex);
                if let Some(point) = point {
                    if let Some(mut camera) =
                        world.get_resource_mut::<crate::camera::CameraFocusRequest>()
                    {
                        camera.0 = Some(point);
                    }
                    world.resource_mut::<MapSelection>().set_selected(Some(hex));
                }
            }
            Self::Unit(unit) => {
                use crate::selection::{SelectionContext, UnitSelectionAction};
                use bevy::ecs::system::SystemState;
                let mut resources = SystemState::<(
                    SelectionContext,
                    Res<SimulationResource>,
                    Res<CombatVisibilityPolicy>,
                    ResMut<MapSelection>,
                    ResMut<InspectorState>,
                )>::new(world);
                if let Ok((mut context, sim, policy, mut selection, mut inspector)) =
                    resources.get_mut(world)
                {
                    context.select_physical_unit(
                        unit,
                        &sim,
                        *policy,
                        &mut selection,
                        &mut inspector,
                        UnitSelectionAction::Replace,
                    );
                }
            }
            Self::Battle(id) => {
                if let Some(mut panel) = world.get_resource_mut::<crate::combat::CombatPanelState>()
                {
                    panel.select(id);
                    world
                        .resource_mut::<HudLayout>()
                        .open_details(crate::hud::HudDetails::Battle);
                }
            }
        }
    }
}
