use super::*;

fn metric(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    title: &str,
    value: u64,
    old: Option<u64>,
) {
    p.spawn(row(6.)).with_children(|p| {
        text(p, title, 13., 470, t.secondary);
        space(p);
        text(p, value.to_string(), 14., 620, IVORY);
        if let Some(old) = old {
            let difference = i128::from(value) - i128::from(old);
            text(
                p,
                format!("{difference:+}"),
                13.,
                520,
                if difference != 0 { t.accent } else { t.muted },
            );
        }
    });
}

use ech_sim::{AppointmentRankPolicy, OfficerBillet, TemplateScope};

fn overview(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    s: &TemplateSummary,
    old: Option<&TemplateSummary>,
) {
    let mut show = |title: &str, read: fn(&TemplateSummary) -> u64| {
        metric(p, t, title, read(s), old.map(read))
    };
    show("Regulars", |s| s.personnel.regular.into());
    show("NCOs", |s| s.personnel.ncos.into());
    show("Officers", |s| s.personnel.officers.into());
    show("HQ staff included", |s| s.hq_personnel.total());
    show("Support included", |s| s.company_personnel.total());
    show("Supply demand (%)", |s| s.supply_percent.into());
    show("Direct attack", |s| s.attack.into());
    show("Defence", |s| s.defence.into());
    show("Indirect firepower", |s| s.firepower.into());
    show("Artillery guns", |s| s.artillery_guns.into());
    show("Ammunition", |s| s.ammunition.into());
    show("Peak dedicated AT", |s| s.anti_tank.into());
    show("Peak organic AT", |s| s.organic_anti_tank.into());
    show("Engineering", |s| s.engineering.into());
    show("Observation (hexes)", |s| s.observation_radius.into());
    show("Air defence · future", |s| s.air_defence.into());
    if s.battalions > 0 {
        let [a, b, c] = s.movement_ticks;
        text(
            p,
            format!("Entry ticks    {a} plains   /   {b} hills   /   {c} mountains"),
            13.,
            530,
            t.secondary,
        );
    }
    text(
        p,
        "100% supply equals one ordinary Battalion. Movement uses the slowest member. Combat depends on actual readiness and participation.",
        12.,
        470,
        t.muted,
    );
}

fn equipment(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    s: &TemplateSummary,
    old: Option<&TemplateSummary>,
) {
    let mut families = s
        .families
        .keys()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if let Some(base) = old {
        families.extend(base.families.keys().copied());
    }
    for family in families {
        let count =
            |s: &TemplateSummary| u64::from(s.families.get(&family).copied().unwrap_or_default());
        metric(p, t, family.label(), count(s), old.map(count));
    }
    let cost = |s: &TemplateSummary| {
        s.families
            .iter()
            .map(|(k, n)| u64::from(k.production_cost()) * u64::from(*n))
            .sum()
    };
    divider(p, t);
    metric(p, t, "Production work", cost(s), old.map(cost));
    metric(
        p,
        t,
        "Ammunition points",
        s.ammunition.into(),
        old.map(|s| s.ammunition.into()),
    );
    text(
        p,
        "Production families at full issue. No stock is drawn or production scheduled.",
        13.,
        450,
        t.muted,
    );
}

fn shares(p: &mut ChildSpawnerCommands, t: &OperationalUiTheme, ed: &Editor) {
    let Some(g) = ed.current().filter(|g| !g.companies.is_empty()) else {
        text(
            p,
            "Select a command with support to see its HQ and direct Battalion shares.",
            13.,
            500,
            t.secondary,
        );
        return;
    };
    text(
        p,
        format!(
            "{} {}   ·   Regulars / NCOs / officers",
            g.kind.technical_label(),
            g.id.0
        ),
        13.,
        570,
        t.accent,
    );
    for &item in &g.companies {
        let def = if ed.legacy {
            *item.kind.definition()
        } else {
            item.definition()
        };
        text(
            p,
            format!("{}   /   {}", def.label, item.allocation.label()),
            14.,
            600,
            t.text,
        );
        let shares = g.company_shares(item);
        for share in shares {
            let at = share
                .recipient
                .map_or_else(|| "HQ".to_owned(), |id| format!("Bn {}", id.0));
            let people = share.personnel;
            text(
                p,
                format!(
                    "{at}   {} / {} / {}   ·   {} {}",
                    people.regular,
                    people.ncos,
                    people.officers,
                    share.equipment,
                    def.equipment_label
                ),
                13.,
                470,
                t.secondary,
            );
        }
        text(p, def.effect, 12., 460, t.muted);
        divider(p, t);
    }
}

pub(super) fn show(p: &mut ChildSpawnerCommands, v: &View<'_>) {
    let t = v.t;
    let ed = &v.ui.editor;
    let (Some(whole), Some(draft), Some(g)) = (&ed.summary, &ed.draft, ed.current()) else {
        return;
    };
    let scope = ed.quote_scope();
    let heading = match scope {
        TemplateScope::Design => "Full design".to_owned(),
        TemplateScope::Group(id) => format!("{} {}", g.kind.technical_label(), id.0),
        TemplateScope::Headquarters(id) => format!("HQ {} + central support", id.0),
        TemplateScope::Battalion(id) => format!("Battalion {} + shares", id.0),
        TemplateScope::Support(_, i) => g
            .companies
            .get(i)
            .map_or_else(|| "Support".into(), |c| c.definition().label.to_owned()),
    };
    let scoped;
    let s = if scope == TemplateScope::Design {
        whole
    } else {
        let Ok(value) = draft.quote(scope) else {
            return;
        };
        scoped = value;
        &scoped
    };
    text(
        p,
        format!("PROJECTED    /    {heading}"),
        13.,
        650,
        t.accent,
    );
    text(
        p,
        format!("{} personnel", s.personnel.total()),
        22.,
        670,
        IVORY,
    );
    if let Some(base) = v.baseline {
        text(
            p,
            format!(
                "Design vs {} v{}   {:+} people",
                base.draft.name,
                base.key.version,
                i128::from(whole.personnel.total()) - i128::from(base.summary.personnel.total())
            ),
            13.,
            540,
            t.accent,
        );
    }
    p.spawn(row(4.)).with_children(|p| {
        for (report, title) in [
            (Report::Overview, "Overview"),
            (Report::Equipment, "Equipment"),
            (Report::Allocation, "Shares"),
        ] {
            button(
                p,
                t,
                Action::Report(report),
                title,
                active(ed.report == report),
                true,
            );
        }
    });
    let old = v
        .baseline
        .filter(|_| scope == TemplateScope::Design)
        .map(|b| &b.summary);
    divider(p, t);
    match ed.report {
        Report::Overview => {
            if ed.headquarters {
                let rank = AppointmentRankPolicy::default().rank(
                    v.faction,
                    g.kind,
                    OfficerBillet::Commander,
                );
                text(
                    p,
                    format!(
                        "Typical commander rank · {}. No appointment or successor is assigned.",
                        rank.label()
                    ),
                    13.,
                    520,
                    t.secondary,
                );
            }
            overview(p, t, s, old);
        }
        Report::Equipment => equipment(p, t, s, old),
        Report::Allocation => shares(p, t, ed),
    }
    if !s.warnings.is_empty() {
        divider(p, t);
        text(p, "ADVISORIES", 13., 650, t.warning);
        for warning in &s.warnings {
            text(p, warning.to_string(), 13., 490, t.warning);
        }
    }
}
