//! Text and map geometry from an explicit simulation review or an admitted plan.
use std::collections::BTreeMap;

use ech_sim::{
    FormationMarchReview, GameState, RelocationArea, RelocationExclusion, RelocationPlan,
    RelocationStatus, UnitId, UnitRole,
};

use super::{MeshData, participant_status, position, stroke};

pub(super) const ROWS_PER_PAGE: usize = 3;

pub(super) fn review_summary(review: &FormationMarchReview) -> String {
    let total = review.preview.participants.len();
    let battalions = review
        .preview
        .participants
        .iter()
        .filter(|assignment| assignment.role == UnitRole::Battalion)
        .count();
    let headquarters = total - battalions;
    let excluded = review.excluded.len();
    let hq = if headquarters == 1 { "HQ" } else { "HQs" };
    let unit = if battalions == 1 {
        "Battalion"
    } else {
        "Battalions"
    };
    let summary =
        format!("{battalions} {unit} and {headquarters} {hq} ready · {excluded} staying behind.");
    let protection = if excluded == 0 {
        ""
    } else {
        " Members staying behind keep their orders."
    };
    format!(
        "{summary}\nEligible members travel when the clock runs and hold on arrival.{protection}"
    )
}

pub(super) fn area_row(state: &GameState, area: &RelocationArea) -> String {
    format!(
        "\n{} · area ({}, {}) · {} destinations",
        state
            .oob()
            .formation(area.formation)
            .map_or("Formation", |record| record.technical_label()),
        area.centre.q(),
        area.centre.r(),
        area.destinations.len(),
    )
}

fn unit_label(state: &GameState, id: UnitId) -> &str {
    state
        .unit(id)
        .map_or("Unavailable unit", |unit| unit.technical_label())
}

pub(super) fn review_member_rows(state: &GameState, review: &FormationMarchReview) -> Vec<String> {
    let mut rows = excluded_rows(state, &review.excluded);
    for area in &review.preview.areas {
        rows.push(area_row(state, area));
    }
    for assignment in &review.preview.participants {
        let duty = state.unit_duty(assignment.unit_id);
        rows.push(format!(
            "\n{} · moves to ({}, {})\n  Current duty · {}",
            unit_label(state, assignment.unit_id),
            assignment.destination.q(),
            assignment.destination.r(),
            duty.as_ref()
                .map_or("Unavailable", |duty| duty.role.label()),
        ));
    }
    rows
}

pub(super) fn excluded_rows(state: &GameState, excluded: &[RelocationExclusion]) -> Vec<String> {
    excluded
        .iter()
        .map(|exclusion| {
            let duty = state.unit_duty(exclusion.unit_id);
            let duty = duty
                .as_ref()
                .map_or("Unavailable", |duty| duty.role.label());
            format!(
                "\n{} · stays · {}\n  Current duty · {duty}",
                unit_label(state, exclusion.unit_id),
                exclusion.reason
            )
        })
        .collect()
}

pub(super) fn plan_status(status: RelocationStatus) -> &'static str {
    match status {
        RelocationStatus::Moving => "Travelling",
        RelocationStatus::Stalled => "Interrupted · review member progress",
        RelocationStatus::Completed => "Arrived · holding assigned positions",
        RelocationStatus::PartialCompletion => "Partial arrival · admitted members in position",
        RelocationStatus::Cancelled => "Cancelled",
    }
}

pub(super) fn plan_member_rows(state: &GameState, plan: &RelocationPlan) -> Vec<String> {
    use ech_sim::RelocationParticipantStatus as Status;

    let mut participants = plan.participants.iter().collect::<Vec<_>>();
    participants.sort_by_key(|participant| {
        let priority = match participant.status {
            Status::Stalled(_) | Status::Released(_) | Status::Excluded(_) => 0,
            Status::Moving => 1,
            Status::Arrived => 2,
        };
        (priority, participant.unit_id)
    });
    participants
        .into_iter()
        .map(|participant| {
            let name = unit_label(state, participant.unit_id);
            let status = participant_status(participant.status);
            if matches!(participant.status, Status::Excluded(_)) {
                return format!("\n{name} · {status}");
            }
            format!(
                "\n{name} · ({}, {}) · {status}",
                participant.destination.q(),
                participant.destination.r()
            )
        })
        .collect()
}

/// Draw only distinct edges returned by the authoritative review. A wider
/// stroke identifies the HQ route where it overlaps other displayed routes.
pub(super) fn draw_routes(mesh: &mut MeshData, state: &GameState, review: &FormationMarchReview) {
    let mut edges = BTreeMap::new();
    for assignment in &review.preview.participants {
        for edge in assignment.route.path().windows(2) {
            let endpoints = (edge[0].min(edge[1]), edge[0].max(edge[1]));
            let headquarters = Some(assignment.unit_id) == review.preview.headquarters;
            edges
                .entry(endpoints)
                .and_modify(|hq| *hq |= headquarters)
                .or_insert(headquarters);
        }
    }
    for ((from, to), headquarters) in edges {
        let from = position(state, from);
        let to = position(state, to);
        let width = if headquarters { 0.095 } else { 0.04 };
        for (start, end) in [(0.08, 0.42), (0.57, 0.91)] {
            stroke(mesh, from.lerp(to, start), from.lerp(to, end), width);
        }
    }
}
