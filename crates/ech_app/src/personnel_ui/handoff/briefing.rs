//! Compact consequences for the existing paged command review.
use super::super::review::Briefing;
use super::*;
use ech_sim::{BattleGroupPreview, HandoffPreview};

pub(in crate::personnel_ui) fn handoff_text(
    state: &GameState,
    country: CountryId,
    preview: &HandoffPreview,
) -> Result<Briefing, String> {
    let fresh = state
        .preview_handoff(country, &preview.formations, preview.action)
        .map_err(|e| e.to_string())?;
    if &fresh != preview {
        return Err("Duties changed. Review the handoff again.".into());
    }
    let d = preview.duties;
    let retained = counts(HandoffDuties {
        manual: d.manual,
        engaged: d.engaged,
        ..Default::default()
    });
    let duties = counts(HandoffDuties {
        manual: 0,
        engaged: 0,
        ..d
    });
    let mut scope = format!(
        "{} selected  ·  {} Bn  ·  {}",
        preview.formations.len(),
        preview.battalions,
        preview.waiting.map_or_else(
            || "Immediate on acceptance".into(),
            |reason| format!("Deferred · {reason}")
        )
    );
    let mut lines = Vec::new();
    for &id in &preview.formations {
        let old = state
            .oob()
            .effective_parent(id, state.clock().elapsed())
            .map_or("Independent", |r| r.technical_label());
        let home = state
            .oob()
            .administrative_parent(id)
            .map_or("No organic superior", |r| r.technical_label());
        let to = match preview.action {
            HandoffAction::Independent => "Independent",
            HandoffAction::Organic => home,
            HandoffAction::ReportTo(target)
            | HandoffAction::ReportAndJoin {
                superior: target, ..
            } => name(state, target),
            HandoffAction::ReportToArmy { .. } => name(
                state,
                preview
                    .destination_for(id)
                    .ok_or("Missing Corps allocation.")?,
            ),
            HandoffAction::Join(_) | HandoffAction::Withdraw(_) | HandoffAction::LeaveOwned(_) => {
                old
            }
        };
        let change = if old == to {
            format!("Stays under {old}")
        } else {
            format!("{old}  ›  {to}")
        };
        lines.push(format!(
            "{}  ·  {} Bn\n{change}",
            reinforcement::marked_name(state, id),
            reinforcement::size(state, id)
        ));
    }
    let mut impact = match preview.action {
        HandoffAction::Join(source) if state.army_delegation(source).is_some() => {
            "Allocate a Corps sector. Active attack lanes and existing attackers stay in place.".into()
        }
        HandoffAction::Join(source) => {
            let mut roles = vec!["frontage"];
            if state.defensive_operation(source).is_some() {
                roles.push("defence");
            }
            if let Some(plan)=state.offensive_plan_for_source(source) {
                match plan.execution.phase {
                    ech_sim::OffensiveExecutionPhase::Active => roles.push("active offensive"),
                    ech_sim::OffensiveExecutionPhase::Paused => roles.push("paused offensive"),
                    _=>()
                }
            }
            format!("Join {} under the current Corps. Other participants keep their duties.", roles.join(" / "))
        }
        HandoffAction::Withdraw(source) if state.army_delegation(source).is_some() => {
            "Return this sector to the remaining Corps. The Army front and reporting lines stay in place.".into()
        }
        HandoffAction::ReportAndJoin { source, .. } => format!("Release previous duties, change command and join line {source}, including its active defence or attack. All changes apply together."),
        HandoffAction::LeaveOwned(_) => "Delete this command’s line and its delegated sectors. End their automatic operations and retain all reporting relationships.".into(),
        HandoffAction::Withdraw(_) => {
            "Withdraw from this operation. Reporting lines and other commands' orders stay in place.".into()
        }
        other => {
            if let HandoffAction::ReportTo(target) = other {
                scope.push('\n');
                scope.push_str(&reinforcement::membership(state,target,&preview.formations));
            }
            if matches!(other, HandoffAction::ReportToArmy { .. }) {
                scope.push_str("\nCorps allocation balances current Battalion strength. No new HQs.");
            }
            let mut summary = if duties.is_empty() { String::new() } else { String::from("Resolve the listed duties during reporting. ") };
            if d.relocation > 0 {
                summary.push_str("Compatible marches and assembly holds continue under their current authorised owner. Members departing that owner's command lose the old march lease. ");
            }
            if other==HandoffAction::Independent {
                summary.push_str("Operate independently.");
                if preview.formations.iter().all(|&id| state.oob().administrative_parent(id).is_some_and(|home| home.is_active())) {
                    summary.push_str(" Use Return to organic command to rejoin.");
                }
            }else{
                summary.push_str("Membership only. Use Join frontline separately to deploy.");
            }
            summary
        }
    };
    if matches!(
        preview.action,
        HandoffAction::Join(_) | HandoffAction::ReportAndJoin { .. }
    ) && d.relocation > 0
    {
        impact.push_str("\nEligible routine marches and assembly holds end when the reviewed frontage assignment succeeds. Protected higher marches require a separate release.");
    }
    if let Some(reason) = preview.waiting {
        impact.push('\n');
        impact.push_str(wait_guidance(reason));
        impact.push_str(" Current duties continue while pending. Cancel from Organise.");
    }
    let staffing = if duties.is_empty() {
        String::new()
    } else if matches!(preview.action, HandoffAction::Join(_)) {
        format!("Current duties · {duties}")
    } else {
        format!("Duties affected at handoff · {duties}")
    };
    if !retained.is_empty() {
        impact.push_str(&format!("\nProtected · {retained}"));
    }
    if matches!(
        preview.action,
        HandoffAction::ReportTo(_)
            | HandoffAction::ReportToArmy { .. }
            | HandoffAction::ReportAndJoin { .. }
    ) {
        warn_empty_source(state, &preview.formations, &mut impact);
    }
    impact.push_str("\nUnits keep their positions, stocks, personnel and organic records.");
    Ok(Briefing {
        title: destination(state, preview.action),
        scope,
        lines,
        staffing,
        impact,
    })
}

pub(in crate::personnel_ui) fn loan_text(
    state: &GameState,
    preview: &BattleGroupPreview,
) -> Result<Briefing, String> {
    let BattleGroupAction::Update {
        add_units,
        remove_units,
        name: None,
        ..
    } = &preview.request.action
    else {
        return Err("Use the host's battle group controls.".into());
    };
    let [unit] = remove_units.as_slice() else {
        return Err("Select one temporary attachment.".into());
    };
    if !add_units.is_empty() || !preview.required_handoffs.is_empty() {
        return Err("Review the affected plans from the host's battle group controls.".into());
    }
    let fresh = state
        .preview_battle_group(&preview.request)
        .map_err(|e| e.to_string())?;
    if &fresh != preview {
        return Err("Battle group changed. Pause and review the return again.".into());
    }
    let formation = state
        .oob()
        .battalion_formation_for_unit(*unit)
        .ok_or("This Battalion is unavailable.")?;
    let group = state
        .battle_group_for_host(preview.host)
        .ok_or("This battle group has ended.")?;
    let home = state
        .oob()
        .administrative_parent(formation.id())
        .map_or("Independent", |r| r.technical_label());
    Ok(Briefing{
        title:"Release temporary attachment".into(),
        scope:format!("1 Bn  ·  Immediate on acceptance  ·  {}",group.name),
        lines:vec![format!("II  {}\n{}  ›  {home}",formation.technical_label(),name(state,preview.host))],
        staffing:"End this loan and release its host duties. The effective reporting line resumes.".into(),
        impact:"Other loans, organic records and physical positions stay in place. Pause while confirming the battle group update.".into(),
    })
}
