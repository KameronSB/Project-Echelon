//! Command columns use the draft's actual organic hierarchy. Direct Division
//! Battalions occupy one column each and never create a Regiment HQ.
use super::*;
use ech_sim::FormationKind::{Brigade, Division, Regiment};

fn short(k: CompanyKind) -> &'static str {
    use CompanyKind::*;
    match k {
        HeavyMachineGun => "HMG",
        MilitaryPolice => "MP",
        Telephone => "Phone",
        AntiAir => "AA",
        AntiTank => "AT",
        Mortar => "Mortars",
        Signals => "Radio",
        Supply => "Logistics",
        Transport => "Trucks",
        HqStaff => "HQ staff",
        Medical => "Medical",
        Maintenance => "Maint.",
        FieldRepair => "Repair",
        ArtilleryObservation => "Observer",
        Engineers => "Eng.",
        Reconnaissance => "Recon",
    }
}

fn strip(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::NoWrap,
        align_items: AlignItems::Stretch,
        ..row(gap)
    }
}

fn lane(
    p: &mut ChildSpawnerCommands,
    v: &View<'_>,
    selected: bool,
    support: bool,
    draw: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn((
        Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            padding: UiRect::all(px(3.)),
            border: UiRect::top(px(3.)),
            ..column(if v.layout.tight() { 2. } else { 4. })
        },
        BackgroundColor(if support {
            Color::srgb_u8(37, 65, 67)
        } else {
            NAVY
        }),
        BorderColor::all(if selected {
            BRASS
        } else if support {
            v.t.ready
        } else {
            v.t.border
        }),
    ))
    .with_children(draw);
}

fn head(
    p: &mut ChildSpawnerCommands,
    v: &View<'_>,
    a: Action,
    name: impl Into<String>,
    selected: bool,
) {
    let tone = active(selected);
    control(
        p,
        v.t,
        a,
        name,
        tone,
        true,
        Node {
            min_height: px(if v.layout.tight() { 25. } else { 28. }),
            padding: UiRect::all(px(1.)),
            overflow: Overflow::clip(),
            ..tone.button()
        },
    );
}

fn cell(
    p: &mut ChildSpawnerCommands,
    v: &View<'_>,
    a: Action,
    mark: &str,
    hint: String,
    selected: bool,
) {
    let t = v.t;
    let tone = active(selected);
    let compact = v.layout.tight();
    let size = if compact { 24. } else { 31. };
    let full = !mark.starts_with('+');
    let height = if compact { 30. } else { 51. };
    p.spawn((
        Button,
        a,
        tone,
        UiButtonEnabled(true),
        ControlHint::new(hint, ""),
        Node {
            height: px(height),
            padding: UiRect::all(px(0.)),
            flex_direction: if compact {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            column_gap: px(3.),
            overflow: Overflow::clip(),
            ..tone.button()
        },
        BackgroundColor(tone.color(t, Interaction::None, true)),
        BorderColor::all(t.accent),
    ))
    .with_children(|p| {
        if full {
            v.marks.draw(p, a, &v.ui.editor, size, BRASS);
        }
        text(
            p,
            mark,
            if full { 12. } else { 20. },
            620,
            if full { IVORY } else { t.ready },
        );
    });
}

fn slot(p: &mut ChildSpawnerCommands, v: &View<'_>, g: &TemplateGroup, support: bool, i: usize) {
    let ed = &v.ui.editor;
    let action = Action::Slot(g.id, support, i);
    let (name, hint) = match model::target_at(g, support, i) {
        Some(Target::Company(j)) => {
            let Some(c) = g.companies.get(j) else { return };
            let d = c.definition();
            (
                short(c.kind),
                format!(
                    "{} · {}. {} Choose to resize, reassign or replace.",
                    d.label,
                    c.allocation.label(),
                    d.effect
                ),
            )
        }
        Some(Target::Battalion(j)) => {
            let Some(b) = g.battalions.get(j) else { return };
            let d = b.kind.definition();
            (
                d.short_label,
                format!(
                    "{} Battalion · {} personnel before support. {} Inspect, replace, move or remove.",
                    d.label,
                    d.personnel.total(),
                    d.purpose
                ),
            )
        }
        None => (
            "+",
            format!(
                "Add {} to {} {}.",
                if support { "support" } else { "a Battalion" },
                g.kind.technical_label(),
                g.id.0
            ),
        ),
    };
    cell(
        p,
        v,
        action,
        name,
        hint,
        ed.focus == Some(g.id)
            && ed.support == support
            && (ed.target == Some(i)
                || ed.popup && !ed.column && ed.target.is_none() && name == "+"),
    );
}

fn vacancy(p: &mut ChildSpawnerCommands, v: &View<'_>, locked: bool, caption: &str) {
    p.spawn((
        Node {
            height: px(if v.layout.tight() { 30. } else { 51. }),
            flex_direction: if v.layout.tight() {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            column_gap: px(3.),
            border: UiRect::all(px(1.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..column(1.)
        },
        BorderColor::all(v.t.border),
        BackgroundColor(GRAPHITE),
        FocusPolicy::Pass,
    ))
    .with_children(|p| {
        if locked {
            v.marks.draw(
                p,
                Action::CloseChoices,
                &v.ui.editor,
                if v.layout.tight() { 15. } else { 20. },
                v.t.warning,
            );
        }
        if !caption.is_empty() {
            text(
                p,
                caption,
                12.,
                550,
                if locked { v.t.warning } else { v.t.muted },
            );
        }
    });
}

fn support_lane(
    p: &mut ChildSpawnerCommands,
    v: &View<'_>,
    draft: &TemplateDraft,
    g: &TemplateGroup,
) {
    let Some(c) = draft.capacity(g.id) else {
        return;
    };
    lane(p, v, v.ui.editor.support, true, |p| {
        let name = match g.kind {
            Division => "Div",
            Brigade => "Bde",
            _ => "Regt",
        };
        head(
            p,
            v,
            Action::Select(g.id),
            format!("{name} sup."),
            v.ui.editor.support,
        );
        for i in 0..c.support_limit {
            if i <= c.support {
                slot(p, v, g, true, i);
            } else {
                vacancy(p, v, false, "");
            }
        }
        text(
            p,
            format!("{} / {}", c.support, c.support_limit),
            13.,
            600,
            v.t.ready,
        );
    });
}

fn combat_lane(
    p: &mut ChildSpawnerCommands,
    v: &View<'_>,
    draft: &TemplateDraft,
    g: &TemplateGroup,
) {
    let ed = &v.ui.editor;
    let Some(c) = draft.capacity(g.id) else {
        return;
    };
    let selected = ed.focus == Some(g.id);
    let nested = draft
        .groups
        .iter()
        .filter(|child| child.parent == Some(g.id))
        .count();
    lane(p, v, selected, false, |p| {
        let kind = if g.kind == Brigade { "Bde" } else { "Regt" };
        head(
            p,
            v,
            Action::Select(g.id),
            format!("{kind} {}", g.id.0),
            selected,
        );
        if g.kind == Brigade && g.parent.is_some() {
            head(
                p,
                v,
                Action::Expand(g.id),
                if ed.expanded.is_some() {
                    "Back"
                } else {
                    "Open"
                },
                false,
            );
        }
        if nested > 0 {
            text(
                p,
                format!("{nested} Regt\n{} Bn", c.combat),
                14.,
                590,
                IVORY,
            );
        } else {
            let max = if g.kind == Regiment
                && !g.parent.is_some_and(|id| {
                    draft
                        .groups
                        .iter()
                        .any(|parent| parent.id == id && parent.kind == Brigade)
                }) {
                4
            } else {
                c.combat_limit
            };
            for i in 0..max {
                if i >= c.combat_limit {
                    vacancy(p, v, true, "HQ staff");
                } else if i <= c.combat {
                    slot(p, v, g, false, i);
                } else {
                    vacancy(p, v, false, "");
                }
            }
        }
        text(
            p,
            format!("{} / {} Bn", c.combat, c.combat_limit),
            12.,
            570,
            v.t.secondary,
        );
    });
}

fn new_column(
    p: &mut ChildSpawnerCommands,
    v: &View<'_>,
    scope: &TemplateGroup,
    num: usize,
    next: usize,
    limit: usize,
) {
    lane(p, v, false, false, |p| {
        text(p, format!("Slot {}", num + 1), 13., 540, v.t.muted);
        if num == next && num < limit {
            cell(
                p,
                v,
                Action::Column(scope.id),
                "+",
                "Choose an organic combat column.".into(),
                v.ui.editor.column,
            );
        } else {
            vacancy(
                p,
                v,
                num >= limit,
                if num >= limit { "HQ staff" } else { "Next" },
            );
        }
    });
}

fn tools(p: &mut ChildSpawnerCommands, v: &View<'_>, scope: &TemplateGroup, g: &TemplateGroup) {
    let t = v.t;
    let ed = &v.ui.editor;
    let Some(draft) = &ed.draft else { return };
    let Some(root) = draft.groups.first() else {
        return;
    };
    p.spawn(row(4.)).with_children(|p| {
        button(
            p,
            t,
            Action::Root,
            root.kind.technical_label(),
            active(root.id == g.id && !ed.headquarters),
            true,
        );
        if ed.expanded.is_some() {
            button(
                p,
                t,
                Action::Expand(scope.id),
                format!("‹  Bde {}", scope.id.0),
                Tone::Normal,
                true,
            );
        }
        button(
            p,
            t,
            Action::Headquarters,
            "HQ",
            active(ed.headquarters),
            true,
        );
        button(
            p,
            t,
            if ed.support {
                Action::Battalions
            } else {
                Action::Support
            },
            if ed.support {
                "Combat".into()
            } else {
                format!(
                    "{} {} support",
                    match g.kind {
                        Division => "Div",
                        Brigade => "Bde",
                        _ => "Regt",
                    },
                    g.id.0
                )
            },
            active(ed.support),
            true,
        );
        if g.kind == Regiment
            && let Ok(cost) = ed.preview(Action::Upgrade)
        {
            let old = ed.summary.as_ref().map_or(0, |s| s.personnel.total());
            let replaces_staff = g.companies.iter().any(|c| c.kind == CompanyKind::HqStaff);
            let delta = i128::from(cost.personnel.total()) - i128::from(old);
            button(
                p,
                t,
                Action::Upgrade,
                if replaces_staff {
                    format!("Replace HQ + staff with Brigade HQ   {delta:+} people")
                } else {
                    format!("To Brigade  {delta:+} HQ")
                },
                Tone::Normal,
                true,
            );
        }
        if g.parent.is_some() {
            button(
                p,
                t,
                Action::RepeatGroup,
                "Repeat",
                Tone::Normal,
                ed.preview(Action::RepeatGroup).is_ok(),
            );
            for (later, label) in [(false, "Earlier"), (true, "Later")] {
                let a = Action::MoveGroup(later);
                button(p, t, a, label, Tone::Normal, ed.preview(a).is_ok());
            }
            button(
                p,
                t,
                Action::RemoveGroup,
                "Remove group",
                Tone::Danger,
                true,
            );
        }
    });
    if let Some(c) = draft.capacity(scope.id) {
        let label = match scope.kind {
            Division => "combat columns",
            Brigade => "Bn · 5 recommended",
            _ => "Battalions",
        };
        let role = draft
            .role(g.id)
            .map_or_else(String::new, |r| format!("    ·    {}", r.label()));
        let staff = if (scope.kind == Division && c.combat_limit < 5)
            || (scope.kind == Regiment && c.combat_limit < 4)
        {
            "    ·    Expand HQ via support"
        } else {
            ""
        };
        text(
            p,
            format!("{} / {} {label}{role}{staff}", c.combat, c.combat_limit),
            13.,
            570,
            t.accent,
        );
    }
}

pub(super) fn composition(p: &mut ChildSpawnerCommands, v: &View<'_>) {
    let ed = &v.ui.editor;
    let (Some(draft), Some(scope), Some(g)) = (&ed.draft, ed.scope(), ed.current()) else {
        return;
    };
    if ed.legacy {
        text(p, "Legacy organisation", 18., 640, IVORY);
        match &ed.conversion {
            Some(Ok(_)) => {
                if let Ok(preview) = ed.preview(Action::Convert) {
                    text(
                        p,
                        format!(
                            "V2 proposal   ·   {} personnel   /   {} in headquarters",
                            preview.personnel.total(),
                            preview.hq_personnel.total()
                        ),
                        14.,
                        560,
                        v.t.accent,
                    );
                }
                button(
                    p,
                    v.t,
                    Action::Convert,
                    "Review V2 conversion",
                    Tone::Primary,
                    true,
                );
            }
            Some(Err(e)) => {
                text(
                    p,
                    format!(
                        "{e} Choose a blank draft below. A Division can keep different roles in separate columns. The original stays available for comparison."
                    ),
                    14.,
                    540,
                    v.t.warning,
                );
                p.spawn(row(5.)).with_children(|p| {
                    for kind in [Regiment, Brigade, Division] {
                        button(
                            p,
                            v.t,
                            Action::Rebuild(kind),
                            format!("Rebuild as {}", kind.technical_label()),
                            Tone::Normal,
                            true,
                        );
                    }
                });
            }
            None => {}
        }
        for group in &draft.groups {
            divider(p, v.t);
            text(
                p,
                format!(
                    "{} {}    /    {} Bn    /    {} companies",
                    group.kind.technical_label(),
                    group.id.0,
                    group.battalions.len(),
                    group.companies.len()
                ),
                14.,
                600,
                v.t.secondary,
            );
            let kinds = group
                .battalions
                .iter()
                .map(|b| b.kind.definition().label)
                .chain(group.companies.iter().map(|c| c.kind.definition().label))
                .collect::<Vec<_>>();
            text(p, kinds.join(" · "), 13., 500, v.t.text);
        }
        return;
    }
    tools(p, v, scope, g);
    p.spawn(strip(4.)).with_children(|p| {
        support_lane(p, v, draft, if ed.support { g } else { scope });
        let children = draft
            .groups
            .iter()
            .filter(|child| child.parent == Some(scope.id));
        match scope.kind {
            Division => {
                let Some(c) = draft.capacity(scope.id) else {
                    return;
                };
                for child in children {
                    combat_lane(p, v, draft, child);
                }
                for (i, _) in model::battalions(scope, false).enumerate() {
                    lane(p, v, false, false, |p| {
                        text(p, "Direct", 13., 620, v.t.accent);
                        slot(p, v, scope, false, i);
                        text(p, "To Div HQ", 12., 520, v.t.secondary);
                    });
                }
                for i in c.combat..5 {
                    new_column(p, v, scope, i, c.combat, c.combat_limit);
                }
            }
            Brigade => {
                let count = children.clone().count();
                if count == 0 {
                    combat_lane(p, v, draft, scope);
                }
                for child in children {
                    combat_lane(p, v, draft, child);
                }
                if scope.battalions.is_empty() && count < 2 {
                    new_column(p, v, scope, count, count, 2);
                }
            }
            _ => combat_lane(p, v, draft, scope),
        }
    });
    let tip = match scope.kind {
        Division => {
            "Select a command header for its HQ or support. A direct Battalion can form a Regiment."
        }
        Brigade => "Use direct Battalions or two Regiments with 2–3 Battalions each.",
        _ => "Select a filled slot to inspect, replace, move or remove it.",
    };
    if !v.layout.tight() {
        text(p, tip, 13., 450, v.t.secondary);
    }
}
