//! One explicit, stable-ID review for HUD, shelf, roster and drag proposals.
use super::*;
use crate::hierarchy_input::{self, HierarchyAction};
use ech_sim::{CommandCreationFailure as Failure, CommandCreationPreview, GameState};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Review {
    command: GameCommand,
    owner: Option<CountryId>,
    membership: u64,
    creation: Option<CommandCreationPreview>,
    frontage_leases: Vec<(UnitId, ech_sim::RelocationPlanId)>,
    frontage_revision: Option<(u64, u64)>,
    pub(super) description: Briefing,
}

/// Only a bounded page of headings and changes is bound to UI entities.
/// The complete typed proposal stays in Review for the admission check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Briefing {
    pub(super) title: String,
    pub(super) scope: String,
    pub(super) lines: Vec<String>,
    pub(super) staffing: String,
    pub(super) impact: String,
}

impl Review {
    // Running replacement cycles may change the available counts between
    // clicks. Re-review structural changes and newly short categories, while
    // leaving ordinary non-binding balance fluctuations alone.
    fn equivalent(&self, old: &Self) -> bool {
        if self.command != old.command
            || self.owner != old.owner
            || self.membership != old.membership
            || self.frontage_leases != old.frontage_leases
            || self.frontage_revision != old.frontage_revision
        {
            return false;
        }
        match (&self.creation, &old.creation) {
            (Some(new), Some(old)) => {
                new.nodes == old.nodes
                    && new.retained_hqs == old.retained_hqs
                    && new.required == old.required
                    && shortages(new) == shortages(old)
            }
            (None, None) => self.description == old.description,
            _ => false,
        }
    }
}

fn shortages(preview: &CommandCreationPreview) -> [bool; 3] {
    match (preview.required, preview.available) {
        (Some(need), Some(pool)) => [
            u64::from(need.regular) > pool.regular,
            u64::from(need.ncos) > pool.ncos,
            u64::from(need.officers) > pool.officers,
        ],
        _ => [false; 3],
    }
}

fn name(state: &GameState, id: FormationId) -> &str {
    state
        .oob()
        .formation(id)
        .map_or("Unavailable", |f| f.technical_label())
}

fn explain(reason: Failure) -> String {
    match reason {
        Failure::Army(r) => hierarchy_input::army_rejection(&r),
        Failure::ArmyGroup(r) => hierarchy_input::army_group_rejection(&r),
        Failure::Corps(r) => hierarchy_input::corps_rejection(&r),
        Failure::Unauthorized => "Select formations belonging to your country.".into(),
        Failure::EncounterFinished => "This encounter has ended.".into(),
        Failure::Unsupported => "This command cannot be formed here.".into(),
    }
}

fn creation_text(
    state: &GameState,
    selected: &[FormationId],
    preview: &CommandCreationPreview,
) -> Briefing {
    let names = |ids: &[FormationId]| {
        ids.iter()
            .map(|id| {
                preview
                    .nodes
                    .iter()
                    .find(|n| n.id == *id)
                    .map_or_else(|| name(state, *id), |n| n.name.as_str())
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut lines = Vec::new();
    for node in &preview.nodes {
        let status = if node.created { "New" } else { "Retained" };
        let mark = crate::military::symbol(node.kind);
        lines.push(format!(
            "{mark}    {}     ·     {status} HQ\nReports from    {}",
            node.name,
            names(&node.children)
        ));
    }
    let new = preview
        .nodes
        .iter()
        .filter(|n| n.created && n.hq.is_some())
        .count();
    let retained = preview
        .retained_hqs
        .iter()
        .filter_map(|id| state.unit(*id))
        .map(|u| u.technical_label())
        .collect::<Vec<_>>();
    let group = preview
        .nodes
        .first()
        .is_some_and(|node| node.kind == FormationKind::ArmyGroup);
    let scope = if preview.nodes.len() > 1 && preview.nodes.iter().skip(1).all(|n| !n.created) {
        // Count disjoint canonical Corps in the validated result. A raw
        // selection can also include one of their subordinate formations.
        let battalions: usize = preview
            .nodes
            .iter()
            .skip(1)
            .map(|node| {
                state
                    .effective_operational_manoeuvre_battalion_ids(node.id)
                    .len()
            })
            .sum();
        format!(
            "{} {}   ·   {battalions} Battalions   ·   {new} new HQ   ·   {} retained HQs\nFriendly placement and capacity checked.",
            preview.nodes.len() - 1,
            if group && preview.nodes.len() == 2 {
                "Army"
            } else if group {
                "Armies"
            } else {
                "Corps"
            },
            retained.len()
        )
    } else {
        format!(
            "{} selected   ·   {}\nHQs    {new} new   /   {} retained    {}\nFriendly placement and capacity checked.",
            selected.len(),
            names(selected),
            retained.len(),
            retained.join(", ")
        )
    };
    let mut impact = String::new();
    let mut staffing = String::new();
    if let (Some(need), Some(pool)) = (preview.required, preview.available) {
        staffing = format!(
            "New HQs    ·    Required / reserve\nRegulars   {} / {}          NCOs   {} / {}          Officers   {} / {}",
            need.regular, pool.regular, need.ncos, pool.ncos, need.officers, pool.officers
        );
        if shortages(preview).contains(&true) {
            impact.push_str("! Shortage in trained reserves. ");
        }
        impact.push_str("New HQs start vacant and draw replacements over time. Commanders need officers on site.");
    }
    if group {
        if !impact.is_empty() {
            impact.push('\n');
        }
        impact.push_str("Existing Armies keep their orders, responsibilities and positions under the new Army Group.");
    } else if preview.nodes.iter().skip(1).any(|node| !node.created) {
        if !impact.is_empty() {
            impact.push('\n');
        }
        impact.push_str("Existing Corps keep their current orders, responsibilities and positions. The new Army provides their reporting authority.");
    } else if preview.nodes.len() > 1 {
        if !impact.is_empty() {
            impact.push('\n');
        }
        impact.push_str("Existing lower commands keep compatible duties. Draw a new front to review further sector assignments.");
    }
    Briefing {
        title: preview.nodes.first().map_or_else(
            || "Form command".into(),
            |root| format!("Form {}", root.name),
        ),
        scope,
        lines,
        staffing,
        impact,
    }
}

fn propose(sim: &SimulationResource, command: GameCommand) -> Result<Review, String> {
    let state = sim.state();
    let owner = sim.strategic_country();
    let membership = state.operational_membership_revision();
    let mut creation = None;
    let mut frontage_leases = Vec::new();
    let mut frontage_revision = None;
    let description = match &command {
        GameCommand::CreateCorps {
            subordinate_formations,
            ..
        }
        | GameCommand::FormArmy {
            subordinate_formations,
            ..
        }
        | GameCommand::FormArmyGroup {
            subordinate_formations,
            ..
        } => {
            let actor = sim.player_faction().and(owner);
            let preview = state
                .preview_command_creation(actor, &command)
                .map_err(explain)?;
            let text = creation_text(state, subordinate_formations, &preview);
            creation = Some(preview);
            text
        }
        GameCommand::SetCommandRetention { formation, retain } => {
            if !state.can_retain_command(*formation)
                || state.command_retained(*formation) == *retain
            {
                return Err("Retention changed. Review this command again.".into());
            }
            Briefing {
                title: if *retain { "Retain command" } else { "Allow automatic disband" }.into(),
                scope: name(state, *formation).to_owned(),
                lines: vec![if *retain {
                    "Keep this command and its HQ even after the last subordinate transfers away."
                } else {
                    "Allow disbandment when a completed transfer leaves this command empty and eligible."
                }.into()],
                staffing: String::new(),
                impact: "Existing reporting lines and orders stay in place.".into(),
            }
        }
        GameCommand::DisbandEmptyCommand { formation } => {
            state.can_disband_empty_command(*formation)?;
            let hq = state
                .oob()
                .formation(*formation)
                .and_then(|record| record.hq_unit());
            let staffing = hq
                .and_then(|id| state.unit_personnel_status(id))
                .map_or_else(String::new, |status| {
                    format!("Return {} HQ personnel to reserve.", status.actual.total())
                });
            Briefing {
                title: "Disband empty command".into(),
                scope: name(state, *formation).to_owned(),
                lines: vec![hq.map_or_else(
                    || "Remove this command from the hierarchy.".into(),
                    |id| format!("Remove this command and physical HQ #U{}.", id.value()),
                )],
                staffing,
                impact: "Release the command appointments. All combat units remain in play.".into(),
            }
        }
        GameCommand::Reorganise { preview, .. } => handoff::handoff_text(
            state,
            owner.ok_or("Select a country before reorganising.")?,
            preview,
        )?,
        GameCommand::ApplyBattleGroup {
            preview,
            approved_handoffs,
        } if approved_handoffs.is_empty() => handoff::loan_text(state, preview)?,
        GameCommand::SetFrontLineParticipation {
            issuing_faction,
            order_id,
            formation,
            participating: true,
        } => {
            if handoff::resume_frontline_source(state, *formation) != Some(*order_id)
                || state
                    .preview_front_line_join(*issuing_faction, *order_id, *formation)
                    .as_ref()
                    != Ok(&command)
            {
                return Err(
                    "The assigned frontage or march changed. Review the command again.".into(),
                );
            }
            frontage_leases = handoff::march_leases(state, &[*formation]);
            let (holding, active) = state.frontline_march_release(*formation);
            let line = state
                .front_line_order(*order_id)
                .ok_or("The frontage ended.")?;
            frontage_revision = Some((line.revision(), line.participation_revision()));
            Briefing {
                title: "Resume assigned frontage".into(),
                scope: format!("{} · {} holding · {} travelling", name(state, *formation), holding, active),
                lines: vec![format!("Deploy under {}", name(state, line.commanding_formation()))],
                staffing: format!("{} march members in this review", holding + active),
                impact: "Release the reviewed routine marches and assembly holds so eligible members can deploy. Combat and protected individual orders remain governed by their current requirements.".into(),
            }
        }
        GameCommand::TransferFormations {
            formations,
            parent,
            expected_membership_revision,
            ..
        } => {
            if membership != *expected_membership_revision {
                return Err(ech_sim::CommandAssignmentRejection::StaleMembership.to_string());
            }
            let owner = owner.ok_or("Choose a country before assigning commands.")?;
            state
                .preview_command_transfer(owner, formations, *parent)
                .map_err(|r| assignment_reason(state, &r))?;
            let destination = parent.map_or("Independent", |p| name(state, p));
            let mut lines = Vec::new();
            for &id in formations {
                let old = state.oob().effective_parent(id, state.clock().elapsed());
                let organic = state.oob().administrative_parent(id);
                lines.push(format!(
                    "{}  ·  From {}\nOrganic parent stays {}",
                    reinforcement::marked_name(state, id),
                    old.map_or("Independent", |r| r.technical_label()),
                    organic.map_or("unassigned", |r| r.technical_label())
                ));
            }
            let retained = parent.is_some_and(|id| state.command_has_retained_orders(id));
            let mut scope = format!(
                "{} selected   ·   {} Bn   ·   Immediate on acceptance",
                formations.len(),
                formations
                    .iter()
                    .map(|&id| reinforcement::size(state, id))
                    .sum::<usize>()
            );
            if let Some(parent) = *parent {
                scope.push('\n');
                scope.push_str(&reinforcement::membership(state, parent, formations));
                if let Some(army) = state
                    .oob()
                    .effective_parent(parent, state.clock().elapsed())
                    .filter(|r| r.kind() == FormationKind::Army)
                {
                    scope.push('\n');
                    scope.push_str(&reinforcement::membership(state, army.id(), formations));
                }
            }
            let mut impact = String::from(
                "Transferred units keep their locations, ownership and manual orders.",
            );
            if parent.is_some() {
                handoff::warn_empty_source(state, formations, &mut impact);
            }
            if retained {
                impact.push_str("\nMembership only. Orders and participants stay in place. Use Join frontline or Join operation separately when available.");
            }
            Briefing {
                title: format!("Operational assignment   ›   {destination}"),
                scope,
                lines,
                staffing: String::new(),
                impact,
            }
        }
        _ => return Err("Unavailable command.".into()),
    };
    if !sim.permits_command(&command) {
        return Err("This country cannot issue the proposed command.".into());
    }
    Ok(Review {
        command,
        owner,
        membership,
        creation,
        frontage_leases,
        frontage_revision,
        description,
    })
}

pub(crate) fn review_command(world: &mut World, command: GameCommand) {
    let proposal = propose(world.resource::<SimulationResource>(), command);
    let mut ui = world.resource_mut::<PersonnelUi>();
    ui.manager.assigning = false;
    ui.manager.chooser = None;
    ui.manager.review_page = 0;
    ui.manager.press = None;
    ui.displayed = None;
    ui.searching = false;
    match proposal {
        Ok(review) => {
            ui.manager.review = Some(review);
            ui.feedback.clear();
        }
        Err(reason) => {
            ui.manager.review = None;
            ui.feedback = reason;
        }
    }
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Assignment);
    manager::scroll_top(world);
}

pub(crate) fn confirm_review(world: &mut World) {
    let Some(old) = world.resource_mut::<PersonnelUi>().manager.review.take() else {
        return;
    };
    let same_creation = |action| {
        hierarchy_input::resolve(action, world.resource(), world.resource(), world.resource())
            .as_ref()
            == Ok(&old.command)
    };
    let same_selection = match &old.command {
        GameCommand::CreateCorps { .. } => same_creation(HierarchyAction::CreateCorps),
        GameCommand::FormArmy { .. } => same_creation(HierarchyAction::FormArmy),
        GameCommand::FormArmyGroup { .. } => same_creation(HierarchyAction::FormArmyGroup),
        GameCommand::TransferFormations { formations, .. } => {
            *formations == handoff::sources(world)
        }
        GameCommand::Reorganise { preview, .. } => preview.formations == handoff::sources(world),
        GameCommand::SetFrontLineParticipation { formation, .. }
        | GameCommand::SetCommandRetention { formation, .. }
        | GameCommand::DisbandEmptyCommand { formation } => handoff::sources(world) == [*formation],
        GameCommand::ApplyBattleGroup { preview, .. } => matches!(
            &preview.request.action,
            ech_sim::BattleGroupAction::Update{remove_units,..}
            if world.resource::<FormationSelection>().is_empty()
                && world.resource::<MapSelection>().single_selected_unit().as_ref().is_some_and(|unit|remove_units.as_slice()==[*unit])
        ),
        _ => true,
    };
    if !same_selection {
        let mut ui = world.resource_mut::<PersonnelUi>();
        ui.feedback = "Selection changed. Choose the destination again.".into();
        ui.displayed = None;
        manager::scroll_top(world);
        return;
    }
    let sim = world.resource::<SimulationResource>();
    let current = propose(sim, old.command.clone());
    world.resource_mut::<PersonnelUi>().displayed = None;
    match current {
        Ok(new) if new.equivalent(&old) => {
            let message = match &new.command {
                GameCommand::CreateCorps { .. } => {
                    Some("Create Corps queued for authoritative admission.")
                }
                GameCommand::FormArmy { .. } => {
                    Some("Form Army queued for authoritative admission.")
                }
                GameCommand::FormArmyGroup { .. } => {
                    Some("Form Army Group queued for authoritative admission.")
                }
                _ => None,
            };
            queued(world, new.command);
            if let Some(message) = message {
                if let Some(mut feedback) =
                    world.get_resource_mut::<crate::selection::ContextualOrderFeedback>()
                {
                    feedback.set(message);
                }
                world
                    .resource_mut::<HudLayout>()
                    .open_details(HudDetails::Selection);
            } else {
                world.resource_mut::<PersonnelUi>().chosen = None;
            }
        }
        Ok(new) if new.owner == old.owner && new.membership == old.membership => {
            let mut ui = world.resource_mut::<PersonnelUi>();
            ui.manager.review = Some(new);
            ui.manager.review_page = 0;
            ui.feedback = "The proposal changed. Review the updated plan before confirming.".into();
        }
        Ok(_) => {
            world.resource_mut::<PersonnelUi>().feedback =
                "The hierarchy changed. Select the current commands again.".into()
        }
        Err(reason) => world.resource_mut::<PersonnelUi>().feedback = reason,
    }
    manager::scroll_top(world);
}

/// Entry from the shelf and Order of Battle. A creation card can only propose
/// a command from an explicit selection, never from the first visible row.
pub(crate) fn open_organisation(world: &mut World, action: Option<HierarchyAction>) {
    world
        .resource_mut::<HudLayout>()
        .open_details(HudDetails::Assignment);
    if world.resource::<HudLayout>().details() != HudDetails::Assignment {
        return;
    }
    let mut ui = world.resource_mut::<PersonnelUi>();
    ui.manager = manager::Manager {
        expanded: action.is_none(),
        intent: action,
        ..default()
    };
    ui.search.clear();
    ui.searching = false;
    ui.chosen = None;
    ui.filter = default();
    ui.page = 0;
    ui.feedback.clear();
    ui.displayed = None;
    manager::scroll_top(world);
    if let Some(intent) = action {
        match hierarchy_input::resolve(intent, world.resource(), world.resource(), world.resource())
        {
            Ok(command) => review_command(world, command),
            Err(reason) => world.resource_mut::<PersonnelUi>().feedback = reason,
        }
    }
}

/// The same read-only work as hovering the Independent drop target, then
/// preparing its confirmation. Pointer travel and rendering are measured
/// separately in native Free Play. The proposal must never apply the order.
#[test]
#[ignore = "opt-in command drag proposal measurement"]
fn drag_preview_scale_measurement() {
    use std::time::Instant;
    for count in [1_000, 5_000, 10_000, 20_000] {
        let mut state = personnel_fixture::fixture(count).unwrap();
        state
            .enable_personnel(ech_sim::PersonnelConfig::v1(
                [ech_sim::PersonnelPools::new(100, 10, 10, 10); 2],
                ech_sim::SupplyOffReplacementPolicy::FriendlyTerritory,
            ))
            .unwrap();
        state.enable_named_commanders(17).unwrap();
        let sim = SimulationResource::for_player(state, FactionId::SideA);
        let before = sim.state().clone();
        let owner = sim.strategic_country().unwrap();
        let mut hover = Vec::new();
        let mut drop_preview = Vec::new();
        for i in 0..40 {
            let id = FormationId::new(3 + 40 * (i % 10));
            let start = Instant::now();
            let offer = manager::target(sim.state(), owner, &[id], None).unwrap();
            std::hint::black_box(offer);
            hover.push(start.elapsed().as_nanos());
            let start = Instant::now();
            let command = manager::target(sim.state(), owner, &[id], None).unwrap();
            let review = propose(&sim, command).unwrap();
            drop_preview.push(start.elapsed().as_nanos());
            assert_eq!(review.description.lines.len(), 1);
            assert!(review.description.scope.contains("1 Bn"));
        }
        for (action, mut samples) in [("drag_offer", hover), ("drop_review", drop_preview)] {
            samples.sort_unstable();
            let n = samples.len();
            println!(
                "OOB units={count} action={action} n={n} median_ns={} p95_ns={}",
                (samples[(n - 1) / 2] + samples[n / 2]) / 2,
                samples[(95 * n).div_ceil(100) - 1]
            );
        }
        assert!(sim.state() == &before);
    }
}
