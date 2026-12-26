//! A transient picker replaces the inspector while a specific slot is open.
//! Every offered mutation is admitted by the simulation's draft preview.
use super::*;
use ech_sim::{
    FormationKind::{Brigade, Division, Regiment},
    SupportCompany,
};

struct Choice {
    action: Action,
    label: &'static str,
    hint: String,
}
fn tile(p: &mut ChildSpawnerCommands, v: &View<'_>, choice: &Choice) {
    let t = v.t;
    let tone = Tone::Normal;
    p.spawn((
        Button,
        choice.action,
        tone,
        UiButtonEnabled(true),
        ControlHint::new(&choice.hint, ""),
        Node {
            min_height: px(if v.layout.tight() { 34. } else { 46. }),
            flex_grow: 1.,
            flex_basis: px(0.),
            min_width: px(0.),
            padding: UiRect::axes(px(4.), px(if v.layout.tight() { 1. } else { 3. })),
            ..tone.button()
        },
        BackgroundColor(tone.color(t, Interaction::None, true)),
        BorderColor::all(t.accent),
    ))
    .with_children(|p| {
        v.marks.draw(
            p,
            choice.action,
            &v.ui.editor,
            if v.layout.tight() { 27. } else { 32. },
            BRASS,
        );
        p.spawn((
            Text::new(choice.label),
            label(13., 590),
            TextColor(IVORY),
            Node {
                flex_grow: 1.,
                min_width: px(0.),
                flex_basis: px(0.),
                ..default()
            },
            FocusPolicy::Pass,
        ));
    });
}

fn catalogue(ed: &Editor, group: &TemplateGroup) -> Vec<Choice> {
    let mut list = vec![];
    if ed.support {
        for kind in CompanyKind::ALL {
            let action = Action::Company(kind);
            if let Some(Target::Company(i)) = ed.target_slot()
                && group.companies.get(i).is_some_and(|c| c.kind == kind)
            {
                continue;
            }
            if ed.preview(action).is_err() {
                continue;
            }
            let item = SupportCompany {
                kind,
                allocation: CompanyAllocation::Central,
            };
            let def = item.definition();
            list.push(Choice {
                action,
                label: def.label,
                hint: format!(
                    "{} people, {} {}. {} Select to set size and allocation.",
                    def.personnel.total(),
                    def.equipment,
                    def.equipment_label,
                    def.effect
                ),
            });
        }
    }
    if !ed.support || group.kind == Division {
        for kind in TemplateBattalion::choices() {
            if let Some(Target::Battalion(i)) = ed.target_slot()
                && group.battalions.get(i).is_some_and(|b| b.kind == kind)
            {
                continue;
            }
            let action = Action::Add(kind);
            if ed.preview(action).is_err() {
                continue;
            }
            let def = kind.definition();
            list.push(Choice {
                action,
                label: def.label,
                hint: format!(
                    "Physical Battalion · {} people. {}",
                    def.personnel.total(),
                    def.purpose
                ),
            });
        }
    }
    list
}

fn establishment(p: &mut ChildSpawnerCommands, v: &View<'_>, item: SupportCompany) {
    let t = v.t;
    let ed = &v.ui.editor;
    let def = item.definition();
    text(
        p,
        format!("{}   /   {}", def.label, item.allocation.label()),
        15.,
        620,
        IVORY,
    );
    if let Some(quote) = ed
        .draft
        .as_ref()
        .and_then(|d| d.quote(ed.quote_scope()).ok())
    {
        let n: u32 = quote.families.values().sum();
        text(
            p,
            format!(
                "{} people   ·   {n} {}",
                quote.personnel.total(),
                def.equipment_label
            ),
            13.,
            550,
            t.accent,
        );
    }
    let choices: Vec<_> = ed.choices().filter(|c| c.kind == item.kind).collect();
    if choices.len() > 1 {
        text(p, "Size and allocation", 13., 640, t.secondary);
        p.spawn(row(3.)).with_children(|p| {
            for c in choices {
                let a = Action::Establish(c.allocation);
                if let Ok(cost) = ed.preview(a) {
                    let old = ed.summary.as_ref().map_or(0, |s| s.personnel.total());
                    let delta = i128::from(cost.personnel.total()) - i128::from(old);
                    let tone = active(c == item);
                    let id = control(
                        p,
                        t,
                        a,
                        c.allocation.label(),
                        tone,
                        true,
                        Node {
                            padding: UiRect::axes(px(5.), px(3.)),
                            ..tone.button()
                        },
                    );
                    p.commands().entity(id).insert(ControlHint::new(
                        format!(
                            "{delta:+} people for this design. {}",
                            c.definition().effect
                        ),
                        "",
                    ));
                }
            }
        });
    }
    text(p, def.effect, 13., 450, t.secondary);
}

pub(super) fn show(p: &mut ChildSpawnerCommands, v: &View<'_>) {
    let t = v.t;
    let ed = &v.ui.editor;
    let Some(g) = ed.current() else { return };
    p.spawn(row(4.)).with_children(|p| {
        let heading = if ed.column {
            "New column"
        } else if ed.support {
            "Support"
        } else {
            "Battalion"
        };
        text(
            p,
            format!("{heading}    /    {}", g.id.0),
            16.,
            640,
            t.accent,
        );
        space(p);
        button(p, t, Action::CloseChoices, "Done", Tone::Primary, true);
    });
    if let Some(i) = ed.target {
        match ed.target_slot() {
            Some(Target::Company(j)) => {
                if let Some(c) = g.companies.get(j) {
                    establishment(p, v, *c);
                }
            }
            Some(Target::Battalion(j)) => {
                if let Some(b) = g.battalions.get(j) {
                    text(
                        p,
                        format!("{} · Bn {}", b.kind.definition().label, b.id.0),
                        15.,
                        620,
                        IVORY,
                    );
                    if let Some(quote) = ed
                        .draft
                        .as_ref()
                        .and_then(|d| d.quote(ed.quote_scope()).ok())
                    {
                        text(
                            p,
                            format!("{} personnel including shares", quote.personnel.total()),
                            13.,
                            530,
                            t.secondary,
                        );
                    }
                    if !ed.support
                        && g.kind == Division
                        && let Ok(total) = ed.preview(Action::FormRegiment)
                    {
                        let previous = ed.summary.as_ref().map_or(0, |s| s.hq_personnel.total());
                        let delta = i128::from(total.hq_personnel.total()) - i128::from(previous);
                        button(
                            p,
                            t,
                            Action::FormRegiment,
                            format!("Form Regiment   {delta:+} HQ   +1 kit"),
                            Tone::Primary,
                            true,
                        );
                        text(
                            p,
                            "This Battalion reports to Division HQ. Form a Regiment to add more to its column.",
                            13.,
                            470,
                            t.secondary,
                        );
                    }
                }
            }
            None => {}
        }
        p.spawn(row(4.)).with_children(|p| {
            button(p, t, Action::Inspect, "Inspect", Tone::Normal, true);
            let horizontal = g.kind == Division && !ed.support;
            for (later, label) in [
                (false, if horizontal { "Left" } else { "Up" }),
                (true, if horizontal { "Right" } else { "Down" }),
            ] {
                let a = Action::Move(i, later);
                button(p, t, a, label, Tone::Normal, ed.preview(a).is_ok());
            }
            let remove = Action::Remove(i);
            let result = ed.preview(remove);
            let id = control(
                p,
                t,
                remove,
                "Remove",
                Tone::Danger,
                result.is_ok(),
                Tone::Danger.button(),
            );
            if let Err(err) = result {
                p.commands().entity(id).insert(ControlHint::new(
                    "This slot is still required.",
                    err.to_string(),
                ));
            }
        });
    }
    if ed.column {
        for kind in [Regiment, Brigade] {
            let a = Action::Group(kind);
            if let Ok(total) = ed.preview(a) {
                let old = ed.summary.as_ref().map_or(0, |s| s.hq_personnel.total());
                let delta = i128::from(total.hq_personnel.total()) - i128::from(old);
                button(
                    p,
                    t,
                    a,
                    format!("+ {}   ·   {delta:+} HQ   +1 kit", kind.technical_label()),
                    Tone::Normal,
                    true,
                );
            }
        }
        if g.kind == Brigade {
            text(
                p,
                "Nested Brigades use two Regiments, each with 2–3 Battalions.",
                13.,
                480,
                t.secondary,
            );
            return;
        }
        text(
            p,
            "Or add a standalone Battalion reporting to Division HQ.",
            13.,
            470,
            t.secondary,
        );
    }
    let choices = catalogue(ed, g);
    divider(p, t);
    if choices.is_empty() {
        text(
            p,
            "No compatible alternatives. Check role and HQ requirements before removing this slot.",
            13.,
            490,
            t.secondary,
        );
        return;
    }
    let title = if ed.target.is_some() {
        "Replace with"
    } else if ed.support {
        "Choose support"
    } else {
        "Choose Battalion"
    };
    text(p, title, 13., 640, t.accent);
    for pair in choices.chunks(2) {
        p.spawn(Node {
            flex_wrap: FlexWrap::NoWrap,
            align_items: AlignItems::Stretch,
            ..row(4.)
        })
        .with_children(|p| {
            for choice in pair {
                tile(p, v, choice);
            }
        });
    }
}
