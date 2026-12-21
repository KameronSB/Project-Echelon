//! Client-local march preview and direct orders. Admission always rechecks the proposal.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    FormationAdvanceReview, FormationId, FormationMarchReview, GameCommand, HexDirection,
    PlayerMarchBatch, PlayerMarchReview, RelocationCommandResult, RelocationPlanId,
    RelocationPreview, RelocationRequest, TacticalAdvanceMode,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    operational_ui::FormationSelection,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
};

mod march;

/// Both preview failures and later command receipts point to the same remedy.
pub(crate) fn rejection_hint(reason: &ech_sim::RelocationRejection) -> String {
    use ech_sim::RelocationRejection as R;
    match reason {
        R::UnknownFormation => "Command no longer exists. Select a current card.".into(),
        R::WrongFaction => "Select a command under your country's control.".into(),
        R::InvalidPhysicalHeadquarters(id) => format!("HQ {id} is unavailable. Check its counter before trying again."),
        R::NoParticipants => "No members can move. Check the formation roster.".into(),
        R::ParticipantLimit | R::GroupLimit => "Order too large. Select fewer commands or move a subordinate separately.".into(),
        R::CoordinateOverflow => "Choose an assembly point farther inside the map.".into(),
        R::UnknownPlan => "This march has ended. Reopen Relocate to see current orders.".into(),
        R::IdentityExhausted => "No new march IDs remain in this session.".into(),
        R::NoLocalDeployment { unit_id, .. } => format!("Choose a less crowded, reachable area. No local position for unit {unit_id}."),
        R::UnsafeAppend => "Check existing duties before queuing. Right-click without Shift to review a replacement.".into(),
        R::InsufficientMarchParticipants { excluded, .. } | R::NoMarchParticipants { excluded } => {
            let count = match reason {
                R::InsufficientMarchParticipants { mobile, total, .. } => format!("Only {mobile}/{total} Battalions can march."),
                _ => "No eligible Battalions.".into(),
            };
            excluded.first().map_or_else(
                || format!("{count} Check duties and destination access."),
                |first| format!("{count} Unit {} stayed. {}. Check duties and destination access.", first.unit_id, first.reason),
            )
        }
        _ => reason.to_string(),
    }
}

pub(crate) struct RelocationPlugin;

impl Plugin for RelocationPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<RelocationUi>()
            .init_session_resource::<RelocationGeometry>()
            .session_asset::<RelocationMaterial>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                Update,
                (observe_outcome, buttons, update_panel)
                    .chain()
                    .after(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied)
                    .before(crate::clock::GameplayCommandCollection::FrontLine),
            )
            .add_session_systems(
                PostUpdate,
                destination_input.in_set(crate::selection::MapToolInputResolved),
            )
            .add_session_systems(
                PostUpdate,
                (direct_destination_input, hover_destination)
                    .chain()
                    .after(crate::selection::DirectMapOrderResolved)
                    .in_set(crate::selection::ContextualOrderResolved)
                    .in_set(crate::clock::GameplayCommandCollection::Map),
            )
            .add_session_systems(
                PostUpdate,
                render_preview
                    .after(crate::selection::ContextualOrderResolved)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            );
    }
}

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
pub(crate) enum RelocationAction {
    Begin,
    AutoFace,
    Face(HexDirection),
    AdvanceMode(TacticalAdvanceMode),
    ReviewSuperior,
    Confirm,
    CancelPreview,
    CancelPlan,
    PreviousMembers,
    NextMembers,
}

#[derive(Default, Resource)]
pub(crate) struct RelocationUi {
    pub(crate) formation: Option<FormationId>,
    pub(crate) destination: Option<MicroHexCoord>,
    pub(crate) preview: Option<RelocationPreview>,
    pub(crate) march: Option<FormationMarchReview>,
    player: Option<PlayerMarchReview>,
    player_batch: Option<PlayerMarchBatch>,
    batch_targets: Vec<FormationId>,
    advance: Option<FormationAdvanceReview>,
    advance_target: bool,
    advance_mode: TacticalAdvanceMode,
    pub(crate) tracked_plan: Option<RelocationPlanId>,
    pub(crate) feedback: String,
    pub(crate) drafting: bool,
    pub(crate) queued: bool,
    pub(crate) preview_micros: u128,
    preview_runs: u64,
    outcome_revision: u64,
    pending_advance: Option<u64>,
    facing: Option<HexDirection>,
    append: bool,
    hover_anchor: Option<MicroHexCoord>,
    geometry_revision: u64,
    pointer_start: Option<Vec2>,
    march_members: Vec<String>,
    member_page: usize,
}

impl RelocationUi {
    pub(crate) const fn blocks_map_orders(&self) -> bool {
        self.drafting
    }

    #[cfg(debug_assertions)]
    pub(crate) fn probe_advance_review(&self) -> Option<&FormationAdvanceReview> {
        self.advance.as_ref()
    }

    /// The explicit request can be reviewed by the immediate effective superior
    /// only when that command also belongs to the controlled country.
    fn review_superior(&self, simulation: &SimulationResource) -> Option<FormationId> {
        if !self.drafting
            || !self.advance_target
            || self.advance.is_some()
            || self.batch_targets.len() != 1
        {
            return None;
        }
        let state = simulation.state();
        if !state
            .map()
            .get(self.destination?)
            .is_some_and(|tile| tile.is_traversable())
        {
            return None;
        }
        let country = simulation.strategic_country()?;
        let parent = state
            .oob()
            .effective_parent(self.formation?, state.clock().elapsed())?;
        (state.command_formation_country(parent.id()) == Some(country)
            && simulation.can_command_faction(parent.faction())
            && begin_unavailable(Some(parent), state).is_none())
        .then_some(parent.id())
    }

    fn advance_refusal(
        state: &ech_sim::GameState,
        record: &ech_sim::FormationRecord,
        destination: MicroHexCoord,
        reason: &str,
    ) -> String {
        let battalions = state
            .effective_operational_manoeuvre_battalion_ids(record.id())
            .len();
        let target = format!("({}, {})", destination.q(), destination.r());
        let scope = format!(
            "{} - {battalions} Battalions - target {target} - responsible command: ",
            record.technical_label()
        );
        // Delegated refusals already give the selected scope and actual
        // responsible command. Remove the exact repeated display prefix only;
        // the simulation's reason and admission decision remain unchanged.
        if let Some(detail) = reason.strip_prefix(&scope) {
            return format!(
                "Advance refused to {target}\n{battalions} Battalions\nResponsible command: {detail}"
            );
        }
        let superior = state
            .oob()
            .effective_parent(record.id(), state.clock().elapsed())
            .map_or("Independent", |parent| parent.technical_label());
        format!(
            "Advance refused to {target}\n{battalions} Battalions\nCurrent superior: {superior}\n{reason}"
        )
    }

    fn review_notice(&self) -> &'static str {
        if self.advance_target && self.advance.is_none() {
            "Hostile advance refused. Read the movement panel for the responsible command and legal options."
        } else {
            "Review the movement and any changed duties before confirming."
        }
    }

    fn rebuild(&mut self, simulation: &SimulationResource) {
        self.pending_advance = None;
        self.preview = None;
        self.march = None;
        self.player = None;
        self.player_batch = None;
        self.advance = None;
        self.advance_target = false;
        self.march_members.clear();
        self.member_page = 0;
        self.geometry_revision = self.geometry_revision.saturating_add(1);
        let (Some(formation), Some(hq_destination)) = (self.formation, self.destination) else {
            self.feedback = "Right-click friendly terrain for an administrative march, or hostile terrain for a tactical advance.".into();
            return;
        };
        let Some(record) = simulation.state().oob().formation(formation) else {
            self.feedback =
                "The selected formation no longer exists. Cancel and select again.".into();
            return;
        };
        if !simulation.can_command_faction(record.faction()) {
            self.feedback = "This formation is outside your command authority.".into();
            return;
        }
        let state = simulation.state();
        self.advance_target = state.control_at(hq_destination)
            != Some(ech_sim::TerritorialControl::Controlled(record.faction()));
        if !state
            .map()
            .get(hq_destination)
            .is_some_and(|cell| cell.is_traversable())
        {
            self.feedback = if self.advance_target && state.map().get(hq_destination).is_some() {
                Self::advance_refusal(
                    state,
                    record,
                    hq_destination,
                    "Choose a traversable hostile destination.",
                )
            } else {
                self.advance_target = false;
                "Choose a loaded, traversable destination.".into()
            };
            return;
        }
        let started = std::time::Instant::now();
        self.preview_runs = self.preview_runs.saturating_add(1);
        if self.advance_target {
            if self.batch_targets.len() > 1 {
                self.feedback = format!(
                    "Hostile target ({}, {}). Select a common command to advance multiple formations.",
                    hq_destination.q(),
                    hq_destination.r()
                );
                return;
            }
            let result = state.preview_formation_advance_with_mode(
                formation,
                record.faction(),
                hq_destination,
                self.append,
                self.advance_mode,
            );
            self.preview_micros = started.elapsed().as_micros();
            match result {
                Ok(review) if simulation.permits_command(&review.command()) => {
                    self.feedback = format!("Hostile tactical advance\n{}", review.summary());
                    self.advance = Some(review);
                }
                Ok(_) => {
                    self.feedback = Self::advance_refusal(
                        state,
                        record,
                        hq_destination,
                        "This formation or its responsible superior is outside your command authority.",
                    );
                }
                Err(reason) => {
                    self.feedback = Self::advance_refusal(state, record, hq_destination, &reason);
                }
            }
            return;
        }
        if self.batch_targets.len() > 1 {
            let result = state.preview_player_marches(
                &self.batch_targets,
                record.faction(),
                hq_destination,
                self.append,
                self.facing,
            );
            self.preview_micros = started.elapsed().as_micros();
            match result {
                Ok(batch) if simulation.permits_command(&batch.command()) => {
                    self.feedback = format!("Friendly administrative march\n{}", batch.summary());
                    self.march_members = batch
                        .reviews
                        .iter()
                        .flat_map(|review| march::review_member_rows(state, &review.march))
                        .collect();
                    if let Some(first) = batch.reviews.first() {
                        self.preview = Some(first.march.preview.clone());
                        self.march = Some(first.march.clone());
                    }
                    self.player_batch = Some(batch);
                }
                Ok(_) => {
                    self.feedback = "These formations are outside your command authority.".into()
                }
                Err(reason) => {
                    self.feedback = format!("Cannot move the selected formations. {reason}")
                }
            }
            return;
        }
        let facing = match self.facing {
            Some(facing) => facing,
            None => match state.automatic_march_facing(
                formation,
                record.faction(),
                hq_destination,
                self.append,
            ) {
                Ok(facing) => facing,
                Err(reason) => {
                    self.feedback = format!("Cannot determine assembly facing. {reason}");
                    return;
                }
            },
        };
        let request = RelocationRequest {
            issuing_faction: record.faction(),
            formation,
            hq_destination,
            facing,
        };
        let result = state.preview_player_march(request, self.append);
        self.preview_micros = started.elapsed().as_micros();
        match result {
            Ok(review) => {
                if !simulation.permits_command(&review.command()) {
                    self.feedback = "This formation is outside your command authority.".into();
                    return;
                }
                self.feedback = format!(
                    "Friendly administrative march\n{}",
                    march::review_summary(&review.march)
                );
                let release = review.release_summary();
                if !release.is_empty() {
                    self.feedback.push('\n');
                    self.feedback.push_str(&release);
                }
                self.march_members = march::review_member_rows(state, &review.march);
                self.preview = Some(review.march.preview.clone());
                self.march = Some(review.march.clone());
                self.player = Some(review);
            }
            Err(reason) => {
                if let ech_sim::RelocationRejection::NoMarchParticipants { excluded }
                | ech_sim::RelocationRejection::InsufficientMarchParticipants {
                    excluded,
                    ..
                } = &reason
                {
                    self.march_members = march::excluded_rows(simulation.state(), excluded);
                }
                self.feedback = if reason
                    == ech_sim::RelocationRejection::InvalidHeadquartersDestination
                {
                    let state = simulation.state();
                    if !state
                        .map()
                        .get(hq_destination)
                        .is_some_and(|cell| cell.is_traversable())
                    {
                        "Assembly destination is outside traversable terrain. Choose a loaded land hex.".into()
                    } else if state.control_at(hq_destination)
                        != Some(ech_sim::TerritorialControl::Controlled(
                            request.issuing_faction,
                        ))
                    {
                        "Assembly destination is outside friendly control. Choose a friendly hex."
                            .into()
                    } else {
                        "No room for assembly at this destination. Choose another friendly hex or wait for traffic to clear.".into()
                    }
                } else {
                    rejection_hint(&reason)
                };
            }
        }
    }

    fn begin(
        &mut self,
        formation: FormationId,
        destination: Option<MicroHexCoord>,
        sim: &SimulationResource,
    ) {
        if self.formation != Some(formation) {
            self.advance_mode = TacticalAdvanceMode::Auto;
        }
        self.formation = Some(formation);
        self.batch_targets = vec![formation];
        self.append = false;
        self.drafting = true;
        self.destination = destination;
        self.facing = None;
        self.hover_anchor = None;
        self.pointer_start = None;
        self.rebuild(sim);
    }

    fn direct_move(
        &mut self,
        click: crate::selection::FormationMoveClick,
        simulation: &SimulationResource,
        queue: &mut CommandQueue,
        outcome: &CommandOutcome,
    ) {
        if self.drafting || self.queued || self.pending_advance.is_some() {
            self.feedback = "Finish the current movement request first.".into();
            return;
        }
        if self.formation != click.formations.first().copied() {
            self.advance_mode = TacticalAdvanceMode::Auto;
        }
        self.formation = click.formations.first().copied();
        self.batch_targets = click.formations;
        self.destination = Some(click.destination);
        self.facing = None;
        self.append = click.append;
        self.hover_anchor = None;
        self.pointer_start = None;
        self.rebuild(simulation);
        if let Some(review) = &self.advance {
            if review.requires_review() {
                self.drafting = true;
            } else {
                queue.push(review.command());
                self.pending_advance = Some(outcome.advance_revision);
                self.advance = None;
                self.feedback =
                    "Hostile tactical advance queued for authoritative validation.".into();
            }
            return;
        }
        if self.advance_target {
            // A full refusal remains visible in the ordinary movement review.
            // The player can cancel, change mode or choose another objective.
            self.drafting = true;
            return;
        }
        if let Some(batch) = &self.player_batch {
            if batch.requires_review() {
                self.drafting = true;
            } else {
                queue.push(batch.command());
                self.player_batch = None;
                self.queued = true;
                self.outcome_revision = outcome.relocation_revision;
                self.feedback = "Friendly march batch queued for authoritative validation.".into();
            }
            return;
        }
        let Some(review) = self.player.as_ref() else {
            self.restore_tracked(simulation.state());
            return;
        };
        if review.requires_review() || !review.march.excluded.is_empty() {
            self.drafting = true;
            return;
        }
        queue.push(review.command());
        self.queued = true;
        self.outcome_revision = outcome.relocation_revision;
        self.feedback =
            "Friendly march queued for authoritative validation, including while paused.".into();
    }

    fn cancel_review(&mut self, state: &ech_sim::GameState) {
        self.drafting = false;
        self.destination = None;
        self.pointer_start = None;
        self.restore_tracked(state);
        self.feedback = "Preview cancelled. Existing orders continue.".into();
    }

    fn restore_tracked(&mut self, state: &ech_sim::GameState) {
        self.march = None;
        self.player = None;
        self.player_batch = None;
        self.advance = None;
        self.advance_target = false;
        self.march_members.clear();
        self.member_page = 0;
        let plan = self.formation.and_then(|id| {
            let latest = state.formation_relocation(id)?;
            // A partial replacement can leave excluded members on an older
            // march. Keep that distinct lease reachable after cancelling the
            // new one, without implicitly releasing the protected members.
            let owned = latest
                .participants
                .iter()
                .filter_map(|member| state.relocation_owner(member.unit_id))
                .filter_map(|owner| state.relocation_plan(owner))
                .filter(|plan| plan.preview.request.formation == id)
                .max_by_key(|plan| plan.id);
            owned.or(Some(latest))
        });
        self.tracked_plan = plan.map(|plan| plan.id);
        self.preview = plan
            .filter(|plan| plan.status != ech_sim::RelocationStatus::Cancelled)
            .map(|plan| plan.preview.clone());
        self.geometry_revision = self.geometry_revision.saturating_add(1);
    }
}

/// Opens the ordinary formation movement panel for a Developer / Legacy review.
/// The canonical selection and read-only preview never submit an order.
pub(crate) fn open_march_review(
    world: &mut World,
    formation: FormationId,
    target: Option<MicroHexCoord>,
) {
    use bevy::ecs::system::RunSystemOnce;

    let selected = world.run_system_once(
        move |sim: Res<SimulationResource>,
              visibility: Res<crate::combat::CombatVisibilityPolicy>,
              mut units: ResMut<crate::selection::MapSelection>,
              mut inspector: ResMut<crate::operational_ui::InspectorState>,
              mut selection: crate::selection::SelectionContext| {
            selection.select_explicit_formation(
                formation,
                &sim,
                *visibility,
                &mut units,
                &mut inspector,
                false,
            )
        },
    );
    if !matches!(selected, Ok(true)) {
        return;
    }
    crate::hud::refresh_layout(world);
    world
        .resource_mut::<crate::hud::HudLayout>()
        .open_details(crate::hud::HudDetails::Relocation);
    world.resource_scope(|world, mut ui: Mut<RelocationUi>| {
        let simulation = world.resource::<SimulationResource>();
        if target.is_some() {
            ui.begin(formation, target, simulation);
        } else {
            ui.formation = Some(formation);
            ui.feedback.clear();
            ui.restore_tracked(simulation.state());
        }
    });
}

/// Resolve the exact blocking plan, including an older partial order. Opening
/// the inspector is observational. Cancellation still uses the command queue.
pub(crate) fn open_existing_march(world: &mut World, plan_id: RelocationPlanId) -> bool {
    let sim = world.resource::<SimulationResource>();
    let Some(plan) = sim.state().relocation_plan(plan_id) else {
        return false;
    };
    let owner = plan.preview.request.formation;
    if !sim.can_command_faction(plan.preview.request.issuing_faction)
        || !plan
            .participants
            .iter()
            .any(|p| sim.state().relocation_owner(p.unit_id) == Some(plan_id))
        || world.resource::<RelocationUi>().blocks_map_orders()
        || world.resource::<RelocationUi>().queued
    {
        return false;
    }
    let preview = plan.preview.clone();
    open_march_review(world, owner, None);
    if world
        .resource::<crate::operational_ui::FormationSelection>()
        .selected()
        != Some(owner)
    {
        return false;
    }
    let mut ui = world.resource_mut::<RelocationUi>();
    ui.tracked_plan = Some(plan_id);
    ui.preview = Some(preview);
    ui.feedback = "This command owns the march. Cancel move releases its remaining members.".into();
    true
}

/// Choose stable grid facing from the approach to the anchor. A queued march
/// uses the retained prior assembly anchor; a physical HQ-less command uses
/// its actual manoeuvre members as the approach origins.
pub(crate) fn direct_facing(
    state: &ech_sim::GameState,
    formation: FormationId,
    destination: MicroHexCoord,
    append: bool,
) -> HexDirection {
    state
        .oob()
        .formation(formation)
        .and_then(|record| {
            state
                .automatic_march_facing(formation, record.faction(), destination, append)
                .ok()
        })
        .unwrap_or(HexDirection::East)
}

/// Cheap structural source check; full roster and route admission stays in ech_sim.
pub(crate) fn begin_unavailable(
    record: Option<&ech_sim::FormationRecord>,
    state: &ech_sim::GameState,
) -> Option<&'static str> {
    let Some(record) = record else {
        return Some("Select one existing formation.");
    };
    if !record.is_active() {
        return Some("This formation is inactive; select an active command formation.");
    }
    match state.formation_march_headquarters(record.id(), record.faction()) {
        Ok(_) => None,
        Err(
            ech_sim::RelocationRejection::UnsupportedScope
            | ech_sim::RelocationRejection::MarchRequiresDivision,
        ) => Some("Choose an eligible command formation with manoeuvre members."),
        Err(ech_sim::RelocationRejection::MissingPhysicalHeadquarters) => {
            Some("This formation has no eligible command host or physical HQ.")
        }
        Err(ech_sim::RelocationRejection::InvalidPhysicalHeadquarters(_)) => {
            Some("This formation's physical HQ is unavailable.")
        }
        Err(ech_sim::RelocationRejection::NotCommandable) => {
            Some("This formation cannot execute movement under its current command.")
        }
        Err(_) => Some("This formation is unavailable for coordinated movement."),
    }
}

/// Explicit coordination is available for lower operational commands and
/// subordinate formations with frontage. The simulation decides exact admission.
fn supports_advance_mode(record: &ech_sim::FormationRecord, state: &ech_sim::GameState) -> bool {
    matches!(
        record.kind(),
        ech_sim::FormationKind::Regiment
            | ech_sim::FormationKind::Brigade
            | ech_sim::FormationKind::Division
    ) && ((record.capabilities().can_execute_operations()
        && state.oob().command_node_formation(record.id()).is_some())
        || state.operation_source_for(record.id()).is_some())
}

/// Role and denominator come from the admitted snapshot, even after removal.
fn progress_text(plan: &ech_sim::RelocationPlan) -> String {
    let mut battalions = (0, 0);
    let mut subordinate_headquarters = (0, 0);
    for assignment in &plan.preview.participants {
        let arrived = usize::from(plan.participants.iter().any(|participant| {
            participant.unit_id == assignment.unit_id
                && participant.status == ech_sim::RelocationParticipantStatus::Arrived
        }));
        match assignment.role {
            ech_sim::UnitRole::Battalion => {
                battalions.0 += arrived;
                battalions.1 += 1;
            }
            ech_sim::UnitRole::Headquarters
                if Some(assignment.unit_id) != plan.preview.headquarters =>
            {
                subordinate_headquarters.0 += arrived;
                subordinate_headquarters.1 += 1;
            }
            ech_sim::UnitRole::Headquarters => {}
        }
    }
    let hq = plan
        .participants
        .iter()
        .find(|participant| Some(participant.unit_id) == plan.preview.headquarters);
    let mut text = format!(
        "\n{}\nBattalions {}/{} arrived.",
        march::plan_status(plan.status),
        battalions.0,
        battalions.1,
    );
    if let Some(headquarters) = plan.preview.headquarters {
        text.push_str(&format!(
            "\nHQ [{headquarters}] {}",
            hq.map_or_else(
                || "unavailable".into(),
                |participant| participant_status(participant.status)
            )
        ));
    } else {
        text.push_str("\nAssembly has no physical source HQ.");
    }
    if subordinate_headquarters.1 > 0 {
        text.push_str(&format!(
            "\nSubordinate HQs {}/{} arrived.",
            subordinate_headquarters.0, subordinate_headquarters.1
        ));
    }
    let excluded = plan
        .participants
        .iter()
        .filter(|participant| {
            matches!(
                participant.status,
                ech_sim::RelocationParticipantStatus::Excluded(_)
            )
        })
        .count();
    if excluded > 0 {
        text.push_str(&format!(
            "\n{excluded} stayed with their duties or had no route."
        ));
    }
    text
}

fn destination_is_click(
    start: Vec2,
    cursor: Vec2,
    coordinates: crate::ui_theme::UiScaleContext,
) -> bool {
    coordinates
        .screen_to_ui(start)
        .zip(coordinates.screen_to_ui(cursor))
        .is_some_and(|(start, cursor)| start.distance(cursor) <= 6.)
}

#[derive(Component)]
struct RelocationPanel;
#[derive(Component)]
struct RelocationText;
#[derive(Component)]
struct BeginLabel;
#[derive(Component)]
struct ConfirmLabel;
#[derive(Component)]
struct RelocationLayer;
#[derive(Resource)]
struct RelocationMaterial(Handle<StandardMaterial>);
#[derive(Default, Resource)]
struct RelocationGeometry {
    revision: Option<u64>,
    layer: ManagedMeshLayer,
}

fn setup(
    mut commands: Commands,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(RelocationMaterial(materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.78, 0.56),
        unlit: true,
        ..default()
    })));
    commands
        .spawn((
            Name::new("Formation relocation"),
            RelocationPanel,
            crate::hud::HudPanel::Relocation,
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            Node {
                position_type: PositionType::Absolute,
                right: px(268.),
                top: px(192.),
                width: px(380.),
                padding: UiRect::all(px(10.)),
                row_gap: px(8.),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(1.)),
                display: Display::None,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme.panel_background),
            theme.panel_border(),
            ScrollPosition::default(),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(5.),
                    row_gap: px(5.),
                    flex_shrink: 0.,
                    ..default()
                })
                .with_children(|row| {
                    let mut actions = vec![
                        (RelocationAction::Begin, "Plan formation march".to_owned()),
                        (RelocationAction::AutoFace, "Auto facing".to_owned()),
                        (
                            RelocationAction::AdvanceMode(TacticalAdvanceMode::Auto),
                            "Auto advance".to_owned(),
                        ),
                        (
                            RelocationAction::AdvanceMode(TacticalAdvanceMode::Broad),
                            "Broad front".to_owned(),
                        ),
                        (
                            RelocationAction::AdvanceMode(TacticalAdvanceMode::Concentrated),
                            "Concentrated".to_owned(),
                        ),
                    ];
                    actions.extend(
                        HexDirection::ALL
                            .into_iter()
                            .map(|f| (RelocationAction::Face(f), f.technical_label().to_owned())),
                    );
                    actions.extend([
                        (
                            RelocationAction::ReviewSuperior,
                            "Review through superior".into(),
                        ),
                        (RelocationAction::Confirm, "Confirm move".into()),
                        (RelocationAction::CancelPreview, "Cancel preview".into()),
                        (RelocationAction::CancelPlan, "Cancel move".into()),
                        (RelocationAction::PreviousMembers, "Previous page".into()),
                        (RelocationAction::NextMembers, "Next page".into()),
                    ]);
                    for (action, label) in actions {
                        row.spawn((
                            Button,
                            action,
                            crate::ui_theme::UiButtonEnabled(true),
                            Node {
                                min_height: px(30.),
                                padding: UiRect::axes(px(9.), px(5.)),
                                ..default()
                            },
                            BackgroundColor(theme.button_normal),
                        ))
                        .with_children(|button| {
                            let mut label = button.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: FontSize::Px(14.),
                                    ..default()
                                },
                                TextColor(theme.text),
                            ));
                            if action == RelocationAction::Begin {
                                label.insert(BeginLabel);
                            } else if action == RelocationAction::Confirm {
                                label.insert(ConfirmLabel);
                            }
                        });
                    }
                });
            panel.spawn((
                RelocationText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    flex_shrink: 0.,
                    ..default()
                },
            ));
        });
}

fn observe_outcome(
    outcome: Res<CommandOutcome>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
) {
    if ui
        .pending_advance
        .is_some_and(|previous| previous != outcome.advance_revision)
    {
        ui.pending_advance = None;
        if let Some((formation, message)) = &outcome.advance_receipt
            && ui.formation == Some(*formation)
        {
            ui.restore_tracked(simulation.state());
            ui.feedback = format!("Hostile tactical advance | {message}");
        }
    }
    if !ui.queued || outcome.relocation_revision == ui.outcome_revision {
        return;
    }
    ui.outcome_revision = outcome.relocation_revision;
    if let Some(Err(reason)) = &outcome.relocation_result {
        ui.queued = false;
        ui.feedback = format!(
            "Rejected by command authority for {}.",
            reason.issuing_faction
        );
        if !ui.drafting {
            ui.restore_tracked(simulation.state());
        }
    } else if let Some(Ok(result)) = &outcome.relocation_result {
        ui.queued = false;
        match result {
            RelocationCommandResult::Accepted { plan_id } => {
                ui.tracked_plan = Some(*plan_id);
                ui.drafting = false;
                ui.march = None;
                ui.march_members.clear();
                ui.member_page = 0;
                ui.feedback = "Friendly march accepted. Travel uses the simulation clock.".into();
            }
            RelocationCommandResult::Cancelled { plan_id } => {
                ui.restore_tracked(simulation.state());
                ui.feedback = if ui.tracked_plan.is_some_and(|id| id != *plan_id) {
                    "Move cancelled. Members on an earlier march still have orders, shown below."
                        .into()
                } else {
                    "Move cancelled at current positions. Later orders remain in effect. Automation may resume.".into()
                };
            }
            RelocationCommandResult::Rejected(reason) => {
                ui.feedback = rejection_hint(reason);
                ui.preview = None;
                ui.march = None;
                ui.march_members.clear();
                ui.member_page = 0;
                if !ui.drafting {
                    ui.restore_tracked(simulation.state());
                }
            }
        }
        ui.geometry_revision = ui.geometry_revision.saturating_add(1);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn buttons(
    interactions: Query<
        (
            &Interaction,
            &RelocationAction,
            &crate::ui_theme::UiButtonEnabled,
        ),
        Changed<Interaction>,
    >,
    mut formations: ResMut<FormationSelection>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
    mut queue: ResMut<CommandQueue>,
    mut tool: ResMut<crate::toolbar::ActiveMapTool>,
    outcome: Res<CommandOutcome>,
    mut frontline: ResMut<crate::frontline::FrontLineToolState>,
    mut offensive: ResMut<crate::offensive::OffensiveTool>,
    hud: Option<Res<crate::hud::HudLayout>>,
    mut contextual: Option<ResMut<crate::selection::ContextualOrderFeedback>>,
) {
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Relocation))
    {
        return;
    }
    for (interaction, action, enabled) in &interactions {
        if *interaction != Interaction::Pressed || !enabled.0 || ui.queued {
            continue;
        }
        match *action {
            RelocationAction::Begin => {
                if formations.iter().len() != 1 {
                    continue;
                }
                let Some(formation) = formations.selected() else {
                    continue;
                };
                if let Some(reason) = begin_unavailable(
                    simulation.state().oob().formation(formation),
                    simulation.state(),
                ) {
                    ui.feedback = reason.into();
                    continue;
                }
                *tool = crate::toolbar::ActiveMapTool::None;
                frontline.cancel();
                offensive.close();
                ui.begin(formation, None, &simulation);
            }
            RelocationAction::AutoFace => {
                ui.facing = None;
                ui.rebuild(&simulation);
            }
            RelocationAction::Face(facing) => {
                ui.facing = Some(facing);
                ui.rebuild(&simulation);
            }
            RelocationAction::AdvanceMode(mode) => {
                if ui
                    .formation
                    .and_then(|id| simulation.state().oob().formation(id))
                    .is_some_and(|record| supports_advance_mode(record, simulation.state()))
                {
                    ui.advance_mode = mode;
                    if ui.drafting && ui.advance_target {
                        ui.rebuild(&simulation);
                        if let Some(feedback) = contextual.as_deref_mut() {
                            feedback.set(ui.review_notice());
                        }
                    }
                }
            }
            RelocationAction::ReviewSuperior => {
                if let Some(superior) = ui.review_superior(&simulation) {
                    formations.select(superior);
                    ui.formation = Some(superior);
                    ui.batch_targets = vec![superior];
                    ui.advance_mode = TacticalAdvanceMode::Auto;
                    ui.rebuild(&simulation);
                    // A superior proposal always needs a new explicit confirmation
                    // even when the root command could ordinarily submit directly.
                    ui.drafting = true;
                    if let Some(feedback) = contextual.as_deref_mut() {
                        feedback.set(ui.review_notice());
                    }
                }
            }
            RelocationAction::Confirm => {
                if !ui.drafting {
                    continue;
                }
                if let Some(batch) = ui.player_batch.take() {
                    queue.push(batch.command());
                    ui.drafting = false;
                    ui.queued = true;
                    ui.outcome_revision = outcome.relocation_revision;
                    ui.feedback =
                        "Friendly march batch queued for authoritative validation.".into();
                    ui.geometry_revision = ui.geometry_revision.saturating_add(1);
                } else if let Some(review) = ui.advance.take() {
                    queue.push(review.command());
                    ui.pending_advance = Some(outcome.advance_revision);
                    ui.drafting = false;
                    ui.feedback =
                        "Hostile tactical advance queued for authoritative validation.".into();
                    if let Some(feedback) = contextual.as_deref_mut() {
                        feedback.set(ui.feedback.clone());
                    }
                    ui.geometry_revision = ui.geometry_revision.saturating_add(1);
                } else if let Some(command) = ui
                    .player
                    .as_ref()
                    .map(PlayerMarchReview::command)
                    .or_else(|| {
                        ui.preview
                            .clone()
                            .map(|preview| GameCommand::RepositionFormation {
                                preview: Box::new(preview),
                            })
                    })
                {
                    queue.push(command);
                    ui.queued = true;
                    ui.outcome_revision = outcome.relocation_revision;
                    ui.feedback =
                        "Friendly march queued for authoritative validation, including while paused.".into();
                }
            }
            RelocationAction::CancelPreview => {
                ui.cancel_review(simulation.state());
                if let Some(feedback) = contextual.as_deref_mut() {
                    feedback.set(ui.feedback.clone());
                }
            }
            RelocationAction::PreviousMembers => {
                ui.member_page = ui.member_page.saturating_sub(1);
            }
            RelocationAction::NextMembers => {
                ui.member_page = ui.member_page.saturating_add(1);
            }
            RelocationAction::CancelPlan => {
                if let Some(plan) = ui
                    .tracked_plan
                    .and_then(|id| simulation.state().relocation_plan(id))
                {
                    queue.push(GameCommand::CancelFormationRelocation {
                        issuing_faction: plan.preview.request.issuing_faction,
                        plan_id: plan.id,
                    });
                    ui.queued = true;
                    ui.feedback = "Cancellation queued for the next command boundary...".into();
                    ui.outcome_revision = outcome.relocation_revision;
                }
            }
        }
    }
}

/// Only completed terrain clicks enter this one-shot planning boundary.
fn direct_destination_input(
    mut click: ResMut<crate::selection::DirectFormationMove>,
    simulation: Res<SimulationResource>,
    outcome: Res<CommandOutcome>,
    mut ui: ResMut<RelocationUi>,
    mut queue: ResMut<CommandQueue>,
    mut feedback: ResMut<crate::selection::ContextualOrderFeedback>,
) {
    if let Some(click) = click.0.take() {
        ui.direct_move(click, &simulation, &mut queue, &outcome);
        feedback.set(if ui.drafting {
            ui.review_notice().into()
        } else {
            ui.feedback.clone()
        });
    }
}

/// An inexpensive candidate anchor marker; full route/participant planning is
/// only run on a completed click (or explicit advanced review action).
#[allow(clippy::too_many_arguments)]
fn hover_destination(
    selection: Res<crate::selection::MapSelection>,
    formations: Res<FormationSelection>,
    inspector: Res<crate::operational_ui::InspectorState>,
    tool: Res<crate::toolbar::ActiveMapTool>,
    simulation: Res<SimulationResource>,
    capture: Res<crate::ui_theme::UiInputCapture>,
    micro_hover: Option<Res<crate::units::micro_stacks::MicroCounterHover>>,
    formation_hover: Option<Res<crate::formation_overview_ui::FormationCounterHover>>,
    macro_hover: Option<Res<crate::macro_overview_ui::MacroCounterHover>>,
    mut ui: ResMut<RelocationUi>,
) {
    let anchor = (|| {
        if ui.drafting
            || ui.queued
            || capture.blocks_map_pointer()
            || micro_hover.is_some_and(|hover| hover.target.is_some())
            || formation_hover.is_some_and(|hover| hover.target.is_some())
            || macro_hover.is_some_and(|hover| hover.target.is_some())
        {
            return None;
        }
        let formations = crate::selection::direct_march_sources(
            &selection,
            &formations,
            &inspector,
            Some(&tool),
            &simulation,
        )?;
        let coordinate = selection.hovered()?;
        let state = simulation.state();
        state.oob().formation(*formations.first()?)?;
        (state
            .map()
            .get(coordinate)
            .is_some_and(|tile| tile.is_traversable()))
        .then_some(coordinate)
    })();
    if ui.hover_anchor != anchor {
        ui.hover_anchor = anchor;
        ui.geometry_revision = ui.geometry_revision.saturating_add(1);
    }
}

#[allow(clippy::too_many_arguments)]
fn destination_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    capture: Res<crate::ui_theme::UiInputCapture>,
    motion: Res<crate::selection::CameraGestureMotion>,
    scale: Option<Res<bevy::ui::UiScale>>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
) {
    if !ui.drafting || ui.queued {
        ui.pointer_start = None;
        return;
    }
    if keys.just_pressed(KeyCode::Escape) && !capture.keyboard_focused() {
        ui.cancel_review(simulation.state());
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    if capture.blocks_map_pointer()
        || motion.moving
        || !window.focused
        || [
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ]
        .into_iter()
        .any(|key| keys.pressed(key))
        || mouse.pressed(MouseButton::Middle)
        || mouse.pressed(MouseButton::Left)
    {
        ui.pointer_start = None;
        return;
    }
    if mouse.just_pressed(MouseButton::Right) {
        ui.pointer_start = window.cursor_position();
    }
    let coordinates = crate::ui_theme::UiScaleContext::from_window(
        window,
        scale.as_deref().map_or(1., |scale| scale.0),
    );
    if ui.pointer_start.is_some_and(|start| {
        !window
            .cursor_position()
            .is_some_and(|cursor| destination_is_click(start, cursor, coordinates))
    }) {
        ui.pointer_start = None;
    }
    if !mouse.just_released(MouseButton::Right) {
        return;
    }
    let Some(_) = ui.pointer_start.take() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok((camera, transform)) = cameras.single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(transform, cursor) else {
        return;
    };
    if let Some(destination) =
        crate::picking::pick_visible_micro_hex(ray.origin, *ray.direction, &simulation)
    {
        ui.destination = Some(destination);
        ui.rebuild(&simulation);
    } else {
        ui.destination = None;
        ui.rebuild(&simulation);
        ui.feedback = "Choose a loaded map cell for the assembly destination.".into();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_panel(
    formations: Res<FormationSelection>,
    inspector: Res<crate::operational_ui::InspectorState>,
    simulation: Res<SimulationResource>,
    mut ui: ResMut<RelocationUi>,
    mut panels: Query<&mut Node, With<RelocationPanel>>,
    mut texts: Query<
        &mut Text,
        (
            With<RelocationText>,
            Without<BeginLabel>,
            Without<ConfirmLabel>,
        ),
    >,
    mut begin_labels: Query<
        &mut Text,
        (
            With<BeginLabel>,
            Without<RelocationText>,
            Without<ConfirmLabel>,
        ),
    >,
    mut confirm_labels: Query<
        &mut Text,
        (
            With<ConfirmLabel>,
            Without<RelocationText>,
            Without<BeginLabel>,
        ),
    >,
    mut buttons: Query<
        (
            &RelocationAction,
            &mut Node,
            &mut crate::ui_theme::UiButtonEnabled,
            &mut BackgroundColor,
        ),
        Without<RelocationPanel>,
    >,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    let selected = formations.selected().filter(|_| {
        formations.iter().len() == 1
            && inspector.focus() == crate::operational_ui::InspectorFocus::Formation
    });
    if !ui.drafting && !ui.queued && ui.formation != selected {
        ui.advance_mode = TacticalAdvanceMode::Auto;
        ui.formation = selected;
        ui.batch_targets = selected.into_iter().collect();
        ui.feedback.clear();
        ui.restore_tracked(simulation.state());
    }
    let record = ui
        .formation
        .and_then(|id| simulation.state().oob().formation(id));
    let unavailable = begin_unavailable(record, simulation.state()).or_else(|| {
        record
            .filter(|record| !simulation.can_command_faction(record.faction()))
            .map(|_| "This formation is outside your command authority.")
    });
    for mut node in &mut panels {
        node.set_if_neq(Node {
            display: if record.is_some() || ui.drafting {
                Display::Flex
            } else {
                Display::None
            },
            ..node.clone()
        });
    }
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Relocation))
    {
        return;
    }
    let plan = ui
        .tracked_plan
        .and_then(|id| simulation.state().relocation_plan(id));
    let cancellable = plan.is_some_and(|p| {
        p.status != ech_sim::RelocationStatus::Cancelled
            && simulation.can_command_faction(p.preview.request.issuing_faction)
    });
    let mut content = format!(
        "{}\n{}\n",
        "FORMATION MOVEMENT",
        record.map_or("Select one formation", |r| r.technical_label())
    );
    if let Some(reason) = unavailable {
        content.push_str(reason);
        content.push('\n');
    }
    let mode_supported =
        record.is_some_and(|record| supports_advance_mode(record, simulation.state()));
    if !ui.drafting && mode_supported {
        content.push_str("Advance mode applies to the next hostile right-click.\n");
    }
    if ui.drafting && !ui.advance_target {
        content.push_str(&format!(
            "Assembly anchor {} · facing {}\n",
            ui.destination.map_or_else(
                || "choose destination".into(),
                |cell| format!("({}, {})", cell.q(), cell.r())
            ),
            if let Some(facing) = ui.facing {
                facing.technical_label()
            } else if let Some(preview) = &ui.preview {
                preview.request.facing.technical_label()
            } else {
                "Automatic"
            }
        ));
    }
    content.push_str(&ui.feedback);
    let review_superior = ui.review_superior(&simulation);
    if let Some(parent) = review_superior.and_then(|id| simulation.state().oob().formation(id)) {
        content.push_str(&format!(
            "\nReview this target through {} if appropriate.",
            parent.technical_label()
        ));
    }
    let mut result_rows = Vec::new();
    if ui.drafting
        && let Some(preview) = &ui.preview
    {
        if ui.march.is_some() {
            content.push_str("\nGold lines show proposed routes. Rings mark destinations.");
        } else {
            for area in preview.areas.iter().take(4) {
                content.push_str(&march::area_row(simulation.state(), area));
            }
            if preview.areas.len() > 4 {
                content.push_str(&format!(
                    "\n+{} areas shown on the map",
                    preview.areas.len() - 4
                ));
            }
        }
    }
    if !ui.drafting
        && let Some(plan) = plan
    {
        content.push_str(&format!(
            "\nAssembly destination ({}, {}) | grid facing {}",
            plan.preview.request.hq_destination.q(),
            plan.preview.request.hq_destination.r(),
            plan.preview.request.facing.technical_label()
        ));
        if plan.status == ech_sim::RelocationStatus::Cancelled {
            content.push_str("\nCancelled. Deployment progress tracking ended.");
        } else {
            content.push_str(&progress_text(plan));
        }
        if plan.status != ech_sim::RelocationStatus::Cancelled {
            result_rows = march::plan_member_rows(simulation.state(), plan);
        }
    }
    let rows = if ui.drafting {
        &ui.march_members
    } else {
        &result_rows
    };
    let pages = rows.len().div_ceil(march::ROWS_PER_PAGE);
    let page = ui.member_page.min(pages.saturating_sub(1));
    if pages > 0 {
        content.push_str(&format!(
            "\n\nReview details · page {} of {pages}",
            page + 1
        ));
        for row in rows
            .iter()
            .skip(page * march::ROWS_PER_PAGE)
            .take(march::ROWS_PER_PAGE)
        {
            content.push_str(row);
        }
    }
    for mut label in &mut begin_labels {
        let title = "Plan formation march";
        if label.0 != title {
            label.0 = title.into();
        }
    }
    for mut label in &mut confirm_labels {
        let title = match ui.advance.as_ref() {
            Some(review) if review.requires_review() => "Approve advance",
            Some(_) => "Confirm advance",
            None => "Confirm move",
        };
        if label.0 != title {
            label.0 = title.into();
        }
    }
    for mut text in &mut texts {
        if text.0 != content {
            text.0.clone_from(&content);
        }
    }
    for (action, mut node, mut enabled, mut background) in &mut buttons {
        let visible = match action {
            RelocationAction::Begin => !ui.drafting,
            RelocationAction::CancelPlan => !ui.drafting && cancellable,
            RelocationAction::PreviousMembers | RelocationAction::NextMembers => pages > 1,
            RelocationAction::AutoFace | RelocationAction::Face(_) => {
                ui.drafting && !ui.advance_target
            }
            RelocationAction::AdvanceMode(_) => {
                mode_supported && (!ui.drafting || ui.advance_target)
            }
            RelocationAction::ReviewSuperior => review_superior.is_some(),
            RelocationAction::Confirm => {
                ui.drafting && (!ui.advance_target || ui.advance.is_some())
            }
            _ => ui.drafting,
        };
        let usable = visible
            && !ui.queued
            && match action {
                RelocationAction::Begin | RelocationAction::AdvanceMode(_) => {
                    unavailable.is_none() && selected.is_some()
                }
                RelocationAction::Confirm => ui.preview.is_some() || ui.advance.is_some(),
                RelocationAction::PreviousMembers => page > 0,
                RelocationAction::NextMembers => page + 1 < pages,
                _ => true,
            };
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if enabled.0 != usable {
            enabled.0 = usable;
        }
        let color = if !usable {
            theme.button_disabled
        } else if matches!(action, RelocationAction::Face(f) if Some(*f) == ui.facing)
            || (*action == RelocationAction::AutoFace && ui.facing.is_none())
            || matches!(action, RelocationAction::AdvanceMode(mode) if *mode == ui.advance_mode)
        {
            theme.selection_highlight
        } else {
            theme.button_normal
        };
        if background.0 != color {
            background.0 = color;
        }
    }
}

fn participant_status(status: ech_sim::RelocationParticipantStatus) -> String {
    use ech_sim::{
        RelocationBlockReason as Block, RelocationParticipantStatus as Status,
        RelocationReleaseReason as Release,
    };
    match status {
        Status::Moving => "travelling".into(),
        Status::Arrived => "arrived at assigned destination".into(),
        Status::Stalled(Block::Engaged) => "stalled: engaged in combat".into(),
        Status::Stalled(Block::Ineligible) => "stalled: no longer eligible to move".into(),
        Status::Stalled(Block::Interrupted) => "stalled: route interrupted before arrival".into(),
        Status::Stalled(Block::DestinationNoLongerFriendly) => {
            "stalled: destination is no longer friendly".into()
        }
        Status::Stalled(Block::MovementBlocked(reason)) => {
            format!("stalled: movement blocked ({reason:?})")
        }
        Status::Released(Release::ManualOrder) => "released to a later manual order".into(),
        Status::Released(Release::Superseded) => "released to a later relocation".into(),
        Status::Released(Release::MembershipChanged) => {
            "released: effective membership changed".into()
        }
        Status::Released(Release::Cancelled) => "cancelled".into(),
        Status::Excluded(reason) => format!("stayed · {reason}"),
    }
}

fn position(state: &ech_sim::GameState, coordinate: MicroHexCoord) -> Vec3 {
    let xz = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = state.map().get(coordinate).map_or(0., |tile| {
        crate::terrain::elevation_to_world_height(tile.elevation())
    });
    Vec3::new(xz.x, height + 0.24, xz.y)
}

fn stroke(mesh: &mut MeshData, a: Vec3, b: Vec3, width: f32) {
    let side = (b - a).cross(Vec3::Y).normalize_or_zero() * width;
    let Ok(base) = u32::try_from(mesh.positions.len()) else {
        return;
    };
    mesh.positions
        .extend([a - side, a + side, b + side, b - side].map(|point| point.to_array()));
    mesh.normals.extend([[0., 1., 0.]; 4]);
    mesh.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn ring(mesh: &mut MeshData, centre: Vec3, radius: f32) {
    for step in 0..12 {
        let angle = step as f32 * std::f32::consts::TAU / 12.;
        let end = angle + std::f32::consts::TAU / 18.;
        stroke(
            mesh,
            centre + Vec3::new(angle.cos() * radius, 0., angle.sin() * radius),
            centre + Vec3::new(end.cos() * radius, 0., end.sin() * radius),
            0.035,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_preview(
    ui: Res<RelocationUi>,
    simulation: Res<SimulationResource>,
    mut geometry: ResMut<RelocationGeometry>,
    material: Res<RelocationMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut visibility: Query<&mut Visibility, With<RelocationLayer>>,
) {
    if geometry.revision == Some(ui.geometry_revision) {
        return;
    }
    geometry.revision = Some(ui.geometry_revision);
    let mut mesh = MeshData::default();
    if ui.drafting {
        if let Some(batch) = &ui.player_batch {
            for review in &batch.reviews {
                march::draw_routes(&mut mesh, simulation.state(), &review.march);
            }
        } else if let Some(review) = &ui.march {
            march::draw_routes(&mut mesh, simulation.state(), review);
        }
    }
    if let Some(anchor) = ui.hover_anchor {
        ring(&mut mesh, position(simulation.state(), anchor), 1.0);
    }
    if ui.drafting
        && ui.advance.is_some()
        && let Some(destination) = ui.destination
    {
        ring(&mut mesh, position(simulation.state(), destination), 1.0);
    }
    let previews: Vec<_> = if let Some(batch) = &ui.player_batch {
        batch.reviews.iter().map(|r| &r.march.preview).collect()
    } else {
        ui.preview.iter().collect()
    };
    for preview in previews.into_iter().filter(|_| ui.drafting) {
        for assignment in &preview.participants {
            ring(
                &mut mesh,
                position(simulation.state(), assignment.destination),
                if Some(assignment.unit_id) == preview.headquarters {
                    0.85
                } else {
                    0.55
                },
            );
        }
        let hq = position(simulation.state(), preview.request.hq_destination);
        stroke(&mut mesh, hq - Vec3::X * 0.6, hq + Vec3::X * 0.6, 0.05);
        stroke(&mut mesh, hq - Vec3::Z * 0.6, hq + Vec3::Z * 0.6, 0.05);
        for area in &preview.areas {
            let centre = position(simulation.state(), area.centre);
            ring(&mut mesh, centre, 1.35);
            for destination in &area.destinations {
                if *destination == area.centre {
                    continue;
                }
                stroke(
                    &mut mesh,
                    centre,
                    position(simulation.state(), *destination),
                    0.018,
                );
            }
        }
        if ui.facing.is_some()
            && let Some(neighbours) = preview.request.hq_destination.checked_neighbours()
        {
            let tip = position(
                simulation.state(),
                neighbours[preview.request.facing as usize],
            );
            stroke(&mut mesh, hq, tip, 0.075);
            let back = (hq - tip).normalize_or_zero();
            let side = back.cross(Vec3::Y);
            stroke(&mut mesh, tip, tip + back * 0.65 + side * 0.4, 0.075);
            stroke(&mut mesh, tip, tip + back * 0.65 - side * 0.4, 0.075);
        }
    }
    match geometry
        .layer
        .apply(GeneratedGeometry::from_mesh_data(mesh), &mut meshes)
    {
        ManagedMeshChange::None => {}
        ManagedMeshChange::Hide(entity) | ManagedMeshChange::Show(entity) => {
            if let Ok(mut visible) = visibility.get_mut(entity) {
                *visible = if (ui.drafting && (ui.preview.is_some() || ui.advance.is_some()))
                    || ui.hover_anchor.is_some()
                {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
        }
        ManagedMeshChange::Spawn(handle) => {
            let entity = commands
                .spawn((
                    Name::new("Proposed relocation destinations"),
                    RelocationLayer,
                    Mesh3d(handle),
                    bevy::light::NotShadowCaster,
                    MeshMaterial3d(material.0.clone()),
                    Transform::IDENTITY,
                ))
                .id();
            geometry.layer.set_entity(entity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relocation_preview_strokes_face_up_toward_operational_camera() {
        let mut mesh = MeshData::default();
        stroke(&mut mesh, Vec3::ZERO, Vec3::X, 0.1);
        ring(&mut mesh, Vec3::ZERO, 1.0);
        assert!(mesh.is_valid());
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let a = Vec3::from_array(mesh.positions[triangle[0] as usize]);
            let b = Vec3::from_array(mesh.positions[triangle[1] as usize]);
            let c = Vec3::from_array(mesh.positions[triangle[2] as usize]);
            assert!((b - a).cross(c - a).y > 0.0);
        }
    }

    fn fixture() -> (SimulationResource, RelocationPreview) {
        let mut map = ech_core::MicroHexMap::new();
        for q in -12..=12 {
            for r in -12..=12 {
                map.insert(ech_core::MicroHexTile::new(
                    MicroHexCoord::new(q, r),
                    ech_core::TerrainClass::Plains,
                    ech_core::Elevation::new(0),
                    true,
                ))
                .unwrap();
            }
        }
        let state = ech_sim::build_provisional_scenario(map).unwrap();
        let preview = state
            .preview_formation_relocation(RelocationRequest {
                issuing_faction: ech_sim::FactionId::SideA,
                formation: FormationId::new(110),
                hq_destination: MicroHexCoord::new(-8, 0),
                facing: HexDirection::East,
            })
            .unwrap();
        (SimulationResource::new(state), preview)
    }

    fn app(simulation: SimulationResource) -> App {
        let mut app = App::new();
        app.insert_resource(simulation)
            .init_resource::<RelocationUi>()
            .init_resource::<FormationSelection>()
            .init_resource::<crate::operational_ui::InspectorState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<crate::offensive::OffensiveTool>()
            .init_resource::<crate::ui_theme::OperationalUiTheme>()
            .init_resource::<CommandQueue>()
            .init_resource::<CommandOutcome>()
            .add_systems(Update, (observe_outcome, buttons, update_panel).chain());
        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(FormationId::new(110));
        app.world_mut()
            .resource_mut::<crate::operational_ui::InspectorState>()
            .focus_formation();
        app
    }

    #[test]
    fn relocation_action_accepts_loaded_eligible_formations() {
        let (simulation, preview) = fixture();
        let state = simulation.state();
        let source = state.oob().formation(preview.request.formation).unwrap();
        assert_eq!(begin_unavailable(Some(source), state), None);
        assert!(begin_unavailable(None, state).is_some());
    }

    #[test]
    fn hostile_refusal_keeps_scope_visible_once_for_detailed_and_generic_reasons() {
        let (simulation, preview) = fixture();
        let state = simulation.state();
        let record = state.oob().formation(preview.request.formation).unwrap();
        let battalions = state
            .effective_operational_manoeuvre_battalion_ids(record.id())
            .len();
        let target = MicroHexCoord::new(1, -4);
        let detailed = format!(
            "{} - {battalions} Battalions - target (1, -4) - responsible command: Corps 2. Choose an assigned sector.",
            record.technical_label()
        );
        let feedback = RelocationUi::advance_refusal(state, record, target, &detailed);
        assert_eq!(feedback.matches("(1, -4)").count(), 1);
        assert_eq!(feedback.matches("Battalions").count(), 1);
        assert!(feedback.contains("Responsible command: Corps 2. Choose an assigned sector."));
        let generic =
            RelocationUi::advance_refusal(state, record, target, "Finish protected orders first.");
        assert!(generic.contains("(1, -4)"));
        assert!(generic.contains(&format!("{battalions} Battalions")));
        assert!(generic.contains("Current superior"));
        assert!(generic.contains("Finish protected orders first."));
    }

    #[test]
    fn direct_move_queues_a_routine_march_and_requires_review_for_protected_members() {
        let (mut simulation, preview) = fixture();
        let before = simulation.state().clone();
        let click = crate::selection::FormationMoveClick {
            formations: vec![preview.request.formation],
            destination: preview.request.hq_destination,
            append: false,
        };
        let mut ui = RelocationUi::default();
        let mut queue = CommandQueue::default();
        ui.direct_move(
            click.clone(),
            &simulation,
            &mut queue,
            &CommandOutcome::default(),
        );
        assert!(ui.queued && !ui.drafting);
        assert!(matches!(
            queue.drain().as_slice(),
            [GameCommand::PlayerFormationMarch { .. }]
        ));
        assert_eq!(simulation.state(), &before);
        let member = preview
            .participants
            .iter()
            .find(|member| member.role == ech_sim::UnitRole::Battalion)
            .unwrap();
        let target = member
            .origin
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|&cell| {
                simulation.state().control_at(cell)
                    == Some(ech_sim::TerritorialControl::Controlled(
                        ech_sim::FactionId::SideA,
                    ))
                    && simulation.state().occupants_at(cell).is_empty()
            })
            .unwrap();
        simulation.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: member.unit_id,
            destination: target,
        });
        let before = simulation.state().clone();
        let mut ui = RelocationUi::default();
        ui.direct_move(click, &simulation, &mut queue, &CommandOutcome::default());
        assert!(ui.drafting && !ui.queued);
        assert!(queue.is_empty());
        assert!(
            ui.march
                .as_ref()
                .unwrap()
                .excluded
                .iter()
                .any(|row| row.unit_id == member.unit_id)
        );
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn shift_right_uses_the_formation_append_command() {
        let (simulation, preview) = fixture();
        let mut ui = RelocationUi::default();
        let mut queue = CommandQueue::default();
        ui.direct_move(
            crate::selection::FormationMoveClick {
                formations: vec![preview.request.formation],
                destination: preview.request.hq_destination,
                append: true,
            },
            &simulation,
            &mut queue,
            &CommandOutcome::default(),
        );
        assert!(ui.queued);
        assert!(matches!(
            queue.drain().as_slice(),
            [GameCommand::PlayerFormationMarch { .. }]
        ));
    }

    #[test]
    fn relocation_progress_counts_admitted_battalions_and_physical_hqs_separately() {
        use ech_sim::{
            RelocationParticipant, RelocationParticipantStatus as Status, RelocationPlan,
            RelocationReleaseReason, RelocationStatus, UnitRole,
        };

        let (simulation, mut preview) = fixture();
        let source_hq = preview.headquarters.unwrap();
        let battalions: Vec<_> = preview
            .participants
            .iter()
            .filter(|assignment| assignment.role == UnitRole::Battalion)
            .map(|assignment| assignment.unit_id)
            .collect();
        assert_eq!(battalions.len(), 9);

        // This is a display-record fixture, not evidence of simulated movement.
        // A second actual physical HQ checks the distinct subordinate-HQ total.
        let subordinate_hq = simulation
            .state()
            .units()
            .find(|unit| {
                unit.role() == UnitRole::Headquarters
                    && unit.id() != source_hq
                    && unit.faction() == preview.request.issuing_faction
            })
            .unwrap();
        let mut subordinate_assignment = preview
            .participants
            .iter()
            .find(|assignment| assignment.unit_id == source_hq)
            .unwrap()
            .clone();
        subordinate_assignment.unit_id = subordinate_hq.id();
        preview.participants.push(subordinate_assignment);
        let participants = preview
            .participants
            .iter()
            .map(|assignment| RelocationParticipant {
                unit_id: assignment.unit_id,
                destination: assignment.destination,
                status: if assignment.unit_id == source_hq
                    || battalions[..6].contains(&assignment.unit_id)
                {
                    Status::Arrived
                } else if assignment.unit_id == battalions[6] {
                    Status::Released(RelocationReleaseReason::MembershipChanged)
                } else {
                    Status::Moving
                },
            })
            .collect();
        let mut plan = RelocationPlan {
            id: RelocationPlanId(1),
            preview,
            participants,
            status: RelocationStatus::Stalled,
            issued_at: simulation.clock().elapsed(),
        };
        let progress = progress_text(&plan);
        assert!(progress.contains("Battalions 6/9 arrived."));
        assert!(progress.contains(&format!("HQ [{source_hq}] arrived at assigned destination")));
        assert!(progress.contains("Subordinate HQs 0/1 arrived."));

        // A missing current status must never shrink the admitted denominator.
        plan.participants.retain(|p| p.unit_id != battalions[6]);
        assert!(progress_text(&plan).contains("Battalions 6/9 arrived"));
        plan.participants.retain(|p| p.unit_id != source_hq);
        assert!(progress_text(&plan).contains(&format!("HQ [{source_hq}] unavailable")));
    }

    #[test]
    fn relocation_destination_gesture_uses_logical_pixel_tolerance() {
        for scale in [0.75, 1.0, 1.25, 2.0] {
            let coordinates = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.), scale);
            let start = coordinates.ui_to_screen(Vec2::new(100., 100.)).unwrap();
            for (offset, expected) in [(Vec2::new(0., 6.), true), (Vec2::new(4., 5.), false)] {
                let end = coordinates
                    .ui_to_screen(Vec2::new(100., 100.) + offset)
                    .unwrap();
                assert_eq!(destination_is_click(start, end, coordinates), expected);
            }
            assert!(!destination_is_click(start, Vec2::NAN, coordinates));
            assert!(!destination_is_click(Vec2::NAN, start, coordinates));
        }
    }

    #[test]
    fn relocation_escape_respects_text_focus_before_cancelling_the_draft() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut app = app(simulation);
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<crate::ui_theme::UiInputCapture>()
            .init_resource::<crate::selection::CameraGestureMotion>()
            .add_systems(PostUpdate, destination_input);
        app.insert_resource(RelocationUi {
            formation: Some(preview.request.formation),
            preview: Some(preview),
            drafting: true,
            ..default()
        });
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .set_browser_keyboard(true);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert!(app.world().resource::<RelocationUi>().drafting);
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.world_mut()
            .resource_mut::<crate::ui_theme::UiInputCapture>()
            .set_browser_keyboard(false);
        app.update();
        assert!(!app.world().resource::<RelocationUi>().drafting);
        assert!(
            app.world()
                .resource::<RelocationUi>()
                .feedback
                .contains("cancelled")
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn hidden_hud_relocation_skips_formatting_and_cannot_admit_stale_button_input() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut app = app(simulation);
        app.insert_resource(crate::hud::HudLayout::default());
        app.insert_resource(RelocationUi {
            formation: Some(preview.request.formation),
            preview: Some(preview),
            drafting: true,
            ..default()
        });
        let text = app
            .world_mut()
            .spawn((RelocationText, Text::new("retained hidden content")))
            .id();
        app.world_mut().spawn((
            RelocationAction::Confirm,
            Interaction::Pressed,
            crate::ui_theme::UiButtonEnabled(true),
        ));
        app.update();
        assert_eq!(
            app.world().get::<Text>(text).unwrap().0,
            "retained hidden content"
        );
        assert!(app.world().resource::<RelocationUi>().drafting);
        assert!(!app.world().resource::<RelocationUi>().queued);
        assert!(app.world().resource::<CommandQueue>().is_empty());
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn march_rejection_identifies_a_protected_member_and_offers_a_remedy() {
        use ech_sim::{RelocationExclusion, RelocationExclusionReason, RelocationRejection};
        let hint = rejection_hint(&RelocationRejection::InsufficientMarchParticipants {
            mobile: 2,
            total: 9,
            excluded: vec![RelocationExclusion {
                unit_id: ech_sim::UnitId::new(90),
                origin: None,
                reason: RelocationExclusionReason::Engaged,
            }],
        });
        assert!(hint.contains("2/9") && hint.contains("90") && hint.contains("Check duties"));
        assert!(rejection_hint(&RelocationRejection::WrongFaction).contains("control"));
    }

    #[test]
    fn relocation_preview_facing_and_rejection_do_not_mutate_or_queue() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut ui = RelocationUi {
            formation: Some(preview.request.formation),
            destination: Some(preview.request.hq_destination),
            drafting: true,
            ..default()
        };
        ui.rebuild(&simulation);
        let march = simulation
            .state()
            .preview_player_march(
                RelocationRequest {
                    facing: direct_facing(
                        simulation.state(),
                        preview.request.formation,
                        preview.request.hq_destination,
                        false,
                    ),
                    ..preview.request
                },
                false,
            )
            .unwrap()
            .march;
        assert_eq!(ui.preview.as_ref(), Some(&march.preview));
        assert!(ui.march.is_some());
        ui.facing = Some(HexDirection::West);
        ui.rebuild(&simulation);
        assert_eq!(
            ui.preview.as_ref().unwrap().request.facing,
            HexDirection::West
        );
        ui.destination = Some(MicroHexCoord::new(200, 200));
        ui.rebuild(&simulation);
        assert!(ui.preview.is_none());
        assert!(ui.march.is_none());
        assert!(ui.feedback.contains("destination"));
        assert_eq!(simulation.state(), &before);
    }

    #[test]
    fn division_march_routes_reviewed_command_and_keeps_protected_battalion_order() {
        let (mut simulation, preview) = fixture();
        let protected = preview
            .participants
            .iter()
            .find(|assignment| assignment.role == ech_sim::UnitRole::Battalion)
            .unwrap();
        let protected_unit = protected.unit_id;
        let target = protected
            .origin
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|target| {
                simulation.state().control_at(*target)
                    == Some(ech_sim::TerritorialControl::Controlled(
                        ech_sim::FactionId::SideA,
                    ))
                    && simulation.state().occupants_at(*target).is_empty()
            })
            .unwrap();
        simulation.apply_command(&GameCommand::ReplaceMovementPlan {
            unit_id: protected_unit,
            destination: target,
        });
        let previous_order = simulation.state().order(protected_unit).cloned().unwrap();
        let baseline = simulation.state().clone();
        let mut ui = RelocationUi::default();
        ui.begin(
            preview.request.formation,
            Some(preview.request.hq_destination),
            &simulation,
        );
        let review = ui.march.clone().unwrap();
        let command = ui.player.as_ref().unwrap().command();
        assert!(
            review
                .excluded
                .iter()
                .any(|member| member.unit_id == protected_unit)
        );
        assert!(ui.feedback.contains("Friendly administrative march"));
        assert!(ui.feedback.contains("staying behind"));
        assert!(ui.march_members.iter().any(|row| row.contains("stays")));
        assert_eq!(simulation.state(), &baseline);
        let mut app = app(simulation);
        app.insert_resource(ui);
        app.world_mut().spawn((
            RelocationAction::Confirm,
            Interaction::Pressed,
            crate::ui_theme::UiButtonEnabled(true),
        ));
        app.update();
        let commands = app.world_mut().resource_mut::<CommandQueue>().drain();
        assert_eq!(commands, vec![command]);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &baseline
        );
        app.world_mut()
            .resource_mut::<CommandQueue>()
            .push(commands[0].clone());
        app.add_systems(PreUpdate, crate::clock::apply_queued_commands);
        app.update();
        let state = app.world().resource::<SimulationResource>().state();
        let plan = state
            .formation_relocation(preview.request.formation)
            .unwrap();
        assert!(
            plan.participants
                .iter()
                .any(|member| member.unit_id == protected_unit
                    && matches!(
                        member.status,
                        ech_sim::RelocationParticipantStatus::Excluded(_)
                    ))
        );
        assert_eq!(state.order(protected_unit), Some(&previous_order));
        assert_eq!(state.clock(), baseline.clock());
    }

    #[test]
    fn relocation_confirm_shows_queued_then_accepts_while_paused_and_keeps_batched_feedback() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut app = app(simulation);
        app.insert_resource(RelocationUi {
            formation: Some(preview.request.formation),
            preview: Some(preview),
            drafting: true,
            ..default()
        });
        app.world_mut().spawn((
            RelocationAction::Confirm,
            Interaction::Pressed,
            crate::ui_theme::UiButtonEnabled(true),
        ));
        app.update();
        assert!(
            app.world()
                .resource::<RelocationUi>()
                .feedback
                .starts_with("Friendly march queued")
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        app.world_mut()
            .resource_mut::<CommandQueue>()
            .push(GameCommand::ClearMovementPlan {
                unit_id: ech_sim::UnitId::new(1201),
            });
        app.add_systems(PreUpdate, crate::clock::apply_queued_commands);
        app.update();
        let ui = app.world().resource::<RelocationUi>();
        assert!(!ui.queued);
        assert!(ui.tracked_plan.is_some());
        assert!(ui.feedback.starts_with("Friendly march accepted"));
        assert_eq!(
            app.world().resource::<SimulationResource>().clock(),
            before.clock()
        );
    }

    #[test]
    fn relocation_idle_panel_does_not_replan_and_cancel_preview_preserves_simulation() {
        let (simulation, preview) = fixture();
        let before = simulation.state().clone();
        let mut app = app(simulation);
        app.insert_resource(RelocationUi {
            formation: Some(preview.request.formation),
            preview: Some(preview.clone()),
            drafting: true,
            ..default()
        });
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(app.world().resource::<RelocationUi>().preview_runs, 0);
        assert_eq!(
            app.world().resource::<RelocationUi>().preview.as_ref(),
            Some(&preview)
        );
        app.world_mut().spawn((
            RelocationAction::CancelPreview,
            Interaction::Pressed,
            crate::ui_theme::UiButtonEnabled(true),
        ));
        app.update();
        assert!(!app.world().resource::<RelocationUi>().drafting);
        assert!(
            app.world_mut()
                .resource_mut::<CommandQueue>()
                .drain()
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn relocation_is_hidden_when_inspecting_physical_or_local_members() {
        let (simulation, _) = fixture();
        let mut app = app(simulation);
        let panel = app
            .world_mut()
            .spawn((RelocationPanel, Node::default()))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::Flex
        );
        app.world_mut()
            .resource_mut::<crate::operational_ui::InspectorState>()
            .focus_unit();
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::None
        );
    }
}
