//! Client-only review of one selected command. Nothing here schedules work.
use super::*;
use crate::simulation::{CommandOutcome, CommandQueue};
use ech_sim::{
    CommanderAction, CommanderCandidate, CommanderMode, CommanderPolicy, DecisionOutcome,
    GameCommand, GameState, IntelligenceDecision, IntelligenceReason, IntelligenceResult,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Detail {
    #[default]
    Summary,
    Permissions,
    Staff,
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Control {
    Open,
    Up,
    Down,
    Mode(CommanderMode),
    Permissions,
    Manage,
    Suspend,
    Resume,
    Reserves,
    Requests,
    Approve,
    Dismiss,
    Staff,
}

use Control as C;

/// The proposal displayed when the player pressed the button. Never pick up
/// the latest decision ID at click time, even if the clock has advanced.
#[derive(Clone, Copy)]
struct Target {
    formation: FormationId,
    policy: CommanderPolicy,
    decision: Option<u64>,
}

#[derive(Component)]
pub(in crate::operational_ui) struct Binding {
    control: Control,
    target: Option<Target>,
}

impl Binding {
    pub(super) fn bind(&mut self, view: Option<&Briefing>) {
        self.target = view.map(|v| v.target);
    }

    pub(super) fn activate(
        &self,
        formation: FormationId,
        simulation: &SimulationResource,
        detail: &mut Detail,
        queue: Option<&mut CommandQueue>,
    ) {
        let Some(target) = self.target.filter(|t| t.formation == formation) else {
            return;
        };
        if matches!(self.control, C::Permissions | C::Staff) {
            let expand = if self.control == C::Staff {
                Detail::Staff
            } else {
                Detail::Permissions
            };
            *detail = if *detail == expand {
                Detail::Summary
            } else {
                expand
            };
            return;
        }
        let state = simulation.state();
        let Some(queue) = queue.filter(|_| !simulation.encounter_finished()) else {
            return;
        };
        let Some(record) = state.oob().formation(formation) else {
            return;
        };
        let issuing_faction = record.faction();
        let command = if matches!(self.control, C::Approve | C::Dismiss) {
            let Some(decision) = target.decision else {
                return;
            };
            GameCommand::ReviewCommanderDecision {
                issuing_faction,
                formation,
                decision,
                approve: self.control == C::Approve,
            }
        } else {
            let mut policy = target.policy;
            // A policy change replaces the entire record. Never overwrite
            // permissions that changed since the controls were drawn.
            if state.commander_policy(formation) != policy {
                return;
            }
            let p = &mut policy.permissions;
            match self.control {
                C::Mode(mode) if mode != policy.mode => policy.mode = mode,
                C::Manage => p.manage_operations = !p.manage_operations,
                C::Suspend => p.suspend = !p.suspend,
                C::Resume => p.resume = !p.resume,
                C::Reserves => p.commit_reserves = !p.commit_reserves,
                C::Requests => p.request_support = !p.request_support,
                _ => return,
            }
            GameCommand::SetCommanderPolicy {
                issuing_faction,
                formation,
                policy,
            }
        };
        if simulation.permits_command(&command) {
            queue.push(command);
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::operational_ui) enum Part {
    Body,
    Permissions,
    Review,
    Button(Control),
    Label(Control),
    Decision,
    Explanation,
    Rejection,
    Staff,
}

fn controls(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme, items: &[Control]) {
    parent
        .spawn(Node {
            column_gap: px(4.),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|row| {
            for &control in items {
                row.spawn((
                    Element::Intelligence(Part::Button(control)),
                    Button,
                    control,
                    Binding {
                        control,
                        target: None,
                    },
                    UiButtonEnabled(false),
                    button(),
                    BorderColor::all(Color::NONE),
                    BackgroundColor(theme.button_normal),
                ))
                .with_children(|p| {
                    text(
                        p,
                        Element::Intelligence(Part::Label(control)),
                        12.,
                        580,
                        theme.text,
                    );
                });
            }
        });
}

pub(super) fn spawn(parent: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    use CommanderMode::{Assisted, Delegated, Manual};
    use Element::Intelligence as Item;
    parent.spawn((
        Item(Part::Body),
        Node { display: Display::None, ..column() },
    )).with_children(|body| {
        controls(body, theme, &[C::Mode(Manual), C::Mode(Assisted), C::Mode(Delegated)]);
        controls(body, theme, &[C::Permissions, C::Staff]);
        body.spawn((Item(Part::Permissions), column())).with_children(|panel| {
            panel.spawn((
                Text::new("Only Delegated uses these permissions. Suspension and resumption also require operation management."),
                widgets::label(12., 470),
                TextColor(theme.secondary),
            ));
            controls(panel, theme, &[C::Manage]);
            controls(panel, theme, &[C::Suspend, C::Resume]);
            controls(panel, theme, &[C::Reserves, C::Requests]);
        });
        text(body, Item(Part::Decision), 14., 630, theme.accent);
        text(body, Item(Part::Explanation), 13., 480, theme.text);
        text(body, Item(Part::Rejection), 13., 580, theme.warning);
        body.spawn((Item(Part::Review), column())).with_children(|line| {
            controls(line, theme, &[C::Approve, C::Dismiss]);
        });
        text(body, Item(Part::Staff), 12., 470, theme.secondary);
    });
}

pub(super) struct Briefing {
    target: Target,
    detail: Detail,
    ended: bool,
    approve: bool,
    dismiss: bool,
    headline: String,
    explanation: String,
    rejection: String,
    staff: String,
}

impl Briefing {
    pub(super) fn read(
        simulation: &SimulationResource,
        formation: FormationId,
        detail: Detail,
        outcome: Option<&CommandOutcome>,
        sheet: &mut Sheet,
    ) -> Self {
        let state = simulation.state();
        let policy = state.commander_policy(formation);
        let manual = policy.mode == CommanderMode::Manual;
        let decision = state.commander_decision(formation).filter(|_| !manual);
        let (headline, explanation) = if let Some(d) = decision {
            let blocked = if d.outcome == DecisionOutcome::Blocked {
                d.candidates.iter().find(|c| blocker(c) == Some(d.reason))
            } else {
                None
            };
            let action = match blocked.map_or(d.action, |c| c.action) {
                CommanderAction::CommitReserve(id) => {
                    format!(
                        "Commit {}",
                        unit_inspector::formation_label(state, Some(id))
                    )
                }
                action => action.to_string(),
            };
            let mut reason = format!("Tick {}  ·  {}", d.tick, d.reason);
            if let Some(request) = d.request {
                reason.push_str(&format!("  ·  Request #{request}"));
            }
            if let Some(candidate) = blocked {
                reason.push_str(&format!("\n{}  ·  {}", d.action, candidate.reason));
            } else if matches!(d.action, CommanderAction::Request(_))
                && let Some(id) = d.assessment.superior
            {
                reason.push_str(&format!(
                    "\nTo {}",
                    unit_inspector::formation_label(state, Some(id))
                ));
            }
            if d.can_dismiss() && !d.can_approve() {
                reason.push_str("\nAdvice only. Review fallback orders in Defence.");
            }
            (format!("{}  ·  {action}", d.outcome), reason)
        } else if manual {
            ("You direct this command".into(),
             "Existing orders continue. Choose Assisted for recommendations or Delegated for actions you permit.".into())
        } else {
            (
                "Awaiting assessment".into(),
                "Advance the clock to let the commander review the current operation.".into(),
            )
        };
        let rejection = match outcome.and_then(|o| o.intelligence_result.as_ref()) {
            Some((id, IntelligenceResult::Rejected(reason))) if *id == formation => {
                format!("Last change declined  ·  {reason}")
            }
            _ => String::new(),
        };
        if !manual {
            sheet.row(
                "Next review",
                state
                    .commander_next_review(formation)
                    .map_or_else(|| "Awaiting a change".into(), |tick| format!("Tick {tick}")),
            );
            if let Some(last) = state.commander_last_action(formation)
                && decision.is_none_or(|d| d.id != last.id)
            {
                sheet.row(
                    "Last action",
                    format!(
                        "{}  ·  {}\nTick {}  ·  {}",
                        last.outcome, last.action, last.tick, last.reason
                    ),
                );
            }
        }
        request_rows(state, formation, sheet);
        if let Some(d) = decision {
            assessment_rows(sheet, d);
        } else {
            current_rows(state, formation, sheet);
        }
        let staff = if detail == Detail::Staff {
            staff_report(state, formation, decision)
        } else {
            String::new()
        };
        Self {
            target: Target {
                formation,
                policy,
                decision: decision.map(|d| d.id),
            },
            detail,
            ended: simulation.encounter_finished(),
            approve: decision.is_some_and(|d| d.can_approve()),
            dismiss: decision.is_some_and(|d| d.can_dismiss()),
            headline,
            explanation,
            rejection,
            staff,
        }
    }

    pub(super) fn shown(&self, part: Part) -> bool {
        match part {
            Part::Permissions
            | Part::Button(C::Manage | C::Suspend | C::Resume | C::Reserves | C::Requests) => {
                self.detail == Detail::Permissions
            }
            Part::Review => self.approve || self.dismiss,
            Part::Button(C::Approve) => self.approve,
            Part::Button(C::Dismiss) => self.dismiss,
            Part::Rejection => !self.rejection.is_empty(),
            Part::Staff => self.detail == Detail::Staff,
            _ => true,
        }
    }

    pub(super) fn enabled(&self, part: Part) -> bool {
        !self.ended || matches!(part, Part::Button(C::Permissions | C::Staff))
    }

    pub(super) fn selected(&self, part: Part) -> bool {
        let Part::Button(control) = part else {
            return false;
        };
        let p = self.target.policy.permissions;
        match control {
            C::Mode(mode) => mode == self.target.policy.mode,
            C::Permissions => self.detail == Detail::Permissions,
            C::Staff => self.detail == Detail::Staff,
            C::Manage => p.manage_operations,
            C::Suspend => p.suspend,
            C::Resume => p.resume,
            C::Reserves => p.commit_reserves,
            C::Requests => p.request_support,
            _ => false,
        }
    }

    pub(super) fn label(&self, part: Part) -> String {
        let control = match part {
            Part::Decision => return self.headline.clone(),
            Part::Explanation => return self.explanation.clone(),
            Part::Rejection => return self.rejection.clone(),
            Part::Staff => return self.staff.clone(),
            Part::Label(control) => control,
            _ => return String::new(),
        };
        let selected = self.selected(Part::Button(control));
        let mark = if selected { "> " } else { "" };
        let expand = if selected { "- " } else { "+ " };
        let toggle = if selected { "On" } else { "Off" };
        match control {
            C::Mode(mode) => format!("{mark}{mode}"),
            C::Permissions => {
                let p = self.target.policy.permissions;
                let count = [
                    p.manage_operations,
                    p.suspend,
                    p.resume,
                    p.commit_reserves,
                    p.request_support,
                ]
                .into_iter()
                .filter(|v| *v)
                .count();
                format!("{expand}Permissions  {count}/5")
            }
            C::Staff => format!("{expand}Staff assessment"),
            C::Manage => format!("Manage assigned operations  ·  {toggle}"),
            C::Suspend => format!("Suspend  ·  {toggle}"),
            C::Resume => format!("Resume  ·  {toggle}"),
            C::Reserves => format!("Use reserves  ·  {toggle}"),
            C::Requests => format!("Request aid  ·  {toggle}"),
            C::Approve => "Approve".into(),
            C::Dismiss => "Dismiss".into(),
            _ => String::new(),
        }
    }
}

fn percent_text(bp: Option<u16>) -> String {
    bp.map_or_else(|| "Unknown".into(), |bp| format!("{}%", bp / 100))
}

/// Before the first review (or in Manual), show only the ordinary cached
/// formation readings. An empty frontage never implies adequate coverage.
fn current_rows(state: &GameState, id: FormationId, sheet: &mut Sheet) {
    let summary = state.operational_summary(id);
    sheet.row(
        "Power",
        summary.map_or_else(
            || "Unknown".into(),
            |s| format!("{} ready  /  {} total", s.ready_power, s.power),
        ),
    );
    sheet.row("Organisation", percent_text(sheet.readings[1]));
    sheet.row(
        "Supply",
        sheet.readings[2].map_or_else(
            || "Unknown".into(),
            |bp| format!("{}% of stock capacity", bp / 100),
        ),
    );
    sheet.row(
        "Coverage",
        summary.filter(|s| s.frontage > 0).map_or_else(
            || "No reported windows".into(),
            |s| {
                format!(
                    "{} windows  ·  {} gaps\n{} critical  ·  {} thin",
                    s.frontage, s.coverage_gaps, s.critical_gaps, s.thin
                )
            },
        ),
    );
}

fn request_rows(state: &GameState, formation: FormationId, sheet: &mut Sheet) {
    let mut open = state
        .commander_requests(formation)
        .filter(|r| r.status.is_open());
    let mut lines = Vec::new();
    for r in open.by_ref().take(2) {
        let (direction, other) = if r.to == formation {
            ("From", r.from)
        } else {
            ("To", r.to)
        };
        let name = unit_inspector::formation_label(state, Some(other));
        let mut summary = format!(
            "#{}  ·  {direction} {name}\n{}  ·  {}\n{}",
            r.id, r.kind, r.status, r.reason
        );
        if let Some(reason) = r.resolution {
            summary.push_str(&format!("\n{reason}"));
        }
        lines.push(summary);
    }
    let more = open.count();
    if more > 0 {
        lines.push(format!("+ {more} in Staff assessment"));
    }
    if lines.is_empty() {
        lines.push("No open requests".into());
    }
    sheet.row("Requests", lines.join("\n"));
}

fn blocker(candidate: &CommanderCandidate) -> Option<IntelligenceReason> {
    candidate.blocker.or((!candidate.permitted
        && candidate.action != CommanderAction::ConsiderFallback)
        .then_some(IntelligenceReason::Permission))
}

fn assessment_rows(sheet: &mut Sheet, decision: &IntelligenceDecision) {
    let a = &decision.assessment;
    let mut blocked = decision
        .candidates
        .iter()
        .filter_map(|c| blocker(c).map(|reason| (c.action, reason)));
    if let Some((action, reason)) = blocked.next() {
        let first = format!("{action}  ·  {reason}");
        let remaining = blocked.count();
        sheet.row(
            "Blocked",
            if remaining > 0 {
                format!("{first}\n+ {remaining} in Staff assessment")
            } else {
                first
            },
        );
    }
    sheet.row(
        "Power",
        format!(
            "{} available  ·  {} ready\n{} total  ·  {} organisation",
            a.available_power,
            a.ready_power,
            a.power,
            percent_text(a.organisation_bp)
        ),
    );
    sheet.row(
        "Supply",
        a.supply.as_ref().map_or_else(
            || "Unknown".into(),
            |s| {
                let mut stock = format!(
                    "{}% held  ·  {} without access",
                    s.stock_bp / 100,
                    s.inaccessible
                );
                if s.unknown_access > 0 {
                    stock.push_str(&format!("\n{} awaiting access data", s.unknown_access));
                }
                stock
            },
        ),
    );
    let coverage = if a.projection_pending {
        "Awaiting frontline update".into()
    } else if a.source.is_some() && !a.geometry_valid {
        "Frontline geometry needs review".into()
    } else if let Some(c) = &a.coverage {
        format!(
            "{} windows  ·  {} gaps\n{} critical  ·  {} thin\n{} power present  ·  {} incoming",
            c.frontage, c.gaps, c.critical_gaps, c.thin, c.present_power, c.incoming_power
        )
    } else {
        "No reported windows".into()
    };
    sheet.row("Coverage", coverage);
    sheet.row(
        "Personnel",
        a.personnel.as_ref().map_or_else(
            || "Unknown".into(),
            |p| {
                format!(
                    "{} serving  ·  {} short",
                    p.actual.total(),
                    p.actual.deficit(p.authorised).total()
                )
            },
        ),
    );
    sheet.row(
        "Reserves",
        format!(
            "{} formations  ·  {} power",
            a.reserves.len(),
            a.reserve_power
        ),
    );
    if let Some(o) = &a.offensive {
        sheet.row(
            "Offensive",
            format!(
                "{} / {} objectives held\n{} participants  ·  {} failed contacts",
                o.satisfied, o.objectives, o.participants, o.failed_contacts
            ),
        );
    }
    if a.manual_orders > 0 || a.in_combat > 0 || a.pending_handoff {
        sheet.row(
            "Commitments",
            format!(
                "{} manual orders  ·  {} in combat{}",
                a.manual_orders,
                a.in_combat,
                if a.pending_handoff {
                    "\nHandoff pending"
                } else {
                    ""
                }
            ),
        );
    }
    debug_assert!(sheet.rows.len() <= ROWS);
}

fn staff_report(
    state: &GameState,
    formation: FormationId,
    decision: Option<&IntelligenceDecision>,
) -> String {
    let mut lines = Vec::new();
    if let Some(d) = decision {
        lines.push(format!("Decision #{}  ·  Tick {}", d.id, d.tick));
        for c in &d.candidates {
            let permission = if c.permitted {
                "Permitted"
            } else {
                "Outside permission"
            };
            let mut item = format!(
                "{}  ·  score {}  ·  {permission}\n{}",
                c.action, c.score, c.reason
            );
            if let Some(reason) = c.blocker {
                item.push_str(&format!("\nBlocked  ·  {reason}"));
            }
            lines.push(item);
        }
        if let Some(coverage) = &d.assessment.coverage {
            lines.push(format!("Coverage  ·  {} power assigned  /  {} required\n{} occupied windows  ·  {} with incoming units",
                coverage.assigned_power, coverage.required_power, coverage.occupied, coverage.incoming));
        }
    } else {
        lines.push("No current decision to inspect.".into());
    }
    let mut recent = 0;
    for request in state.commander_requests(formation) {
        if !request.status.is_open() {
            recent += 1;
            if recent > 3 {
                continue;
            }
        }
        let from = unit_inspector::formation_label(state, Some(request.from));
        let to = unit_inspector::formation_label(state, Some(request.to));
        let mut item = format!(
            "Request #{}  ·  {}  ·  priority {}\n{from} to {to}\nTick {}  ·  {}  ·  {}",
            request.id,
            request.kind,
            request.priority,
            request.created,
            request.status,
            request.reason
        );
        if let Some(reviewed) = request.reviewed {
            item.push_str(&format!("\nReviewed at tick {reviewed}"));
        }
        if let Some(reason) = request.resolution {
            item.push_str(&format!("  ·  {reason}"));
        }
        lines.push(item);
    }
    lines.join("\n\n")
}

#[cfg(debug_assertions)]
pub(crate) fn intelligence_button(world: &mut World, control: Control) -> Option<Entity> {
    let id = world
        .query::<(Entity, &Control)>()
        .iter(world)
        .find_map(|(id, action)| (*action == control).then_some(id))?;
    crate::hud_probe::rendered_entity(world, id).then_some(id)
}

#[test]
fn intelligence_review_preserves_the_pressed_id_and_refuses_a_changed_policy() {
    use ech_sim::{CommandResult, FactionId};
    let mut sim = SimulationResource::provisional();
    let formation = FormationId::new(110);
    let issuing_faction = FactionId::SideA;
    let policy = CommanderPolicy::assisted();
    let configure = |policy| GameCommand::SetCommanderPolicy {
        issuing_faction,
        formation,
        policy,
    };
    sim.apply_player_command(&configure(policy)).unwrap();
    for _ in 0..128 {
        sim.advance_one_tick();
        if sim.state().commander_decision(formation).is_some() {
            break;
        }
    }
    let decision = sim.state().commander_decision(formation).unwrap().id;
    let target = Some(Target {
        formation,
        policy,
        decision: Some(decision),
    });
    sim.apply_player_command(&configure(CommanderPolicy::default()))
        .unwrap();
    let before = sim.state().clone();
    let mut queue = CommandQueue::default();
    let mut detail = Detail::Summary;
    Binding {
        control: C::Suspend,
        target,
    }
    .activate(formation, &sim, &mut detail, Some(&mut queue));
    assert!(queue.is_empty());
    for control in [C::Approve, C::Dismiss] {
        Binding { control, target }.activate(formation, &sim, &mut detail, Some(&mut queue));
        let submitted = queue.drain();
        assert_eq!(
            submitted,
            [GameCommand::ReviewCommanderDecision {
                issuing_faction,
                formation,
                decision,
                approve: control == C::Approve,
            }]
        );
        assert!(matches!(
            sim.apply_player_command(submitted.first().unwrap())
                .unwrap(),
            CommandResult::Intelligence(IntelligenceResult::Rejected(_))
        ));
    }
    assert_eq!(sim.state(), &before);
}
