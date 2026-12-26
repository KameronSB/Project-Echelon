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

pub(super) fn show(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    s: &TemplateSummary,
    baseline: Option<&ech_sim::FormationTemplate>,
) {
    p.spawn(row(6.)).with_children(|p| {
        text(p, "ESTABLISHMENT", 12., 670, t.accent);
        space(p);
        if !s.warnings.is_empty() {
            text(
                p,
                format!("Advisories {}", s.warnings.len()),
                12.,
                600,
                t.warning,
            );
        }
    });
    text(
        p,
        format!("{} personnel", s.personnel.total()),
        22.,
        650,
        t.text,
    );
    text(
        p,
        format!(
            "{} {}    /    {} {}",
            s.battalions,
            if s.battalions == 1 {
                "Battalion"
            } else {
                "Battalions"
            },
            s.companies,
            if s.companies == 1 {
                "company"
            } else {
                "companies"
            }
        ),
        14.,
        530,
        t.secondary,
    );
    if let Some(base) = baseline {
        text(
            p,
            format!(
                "vs {}  v{}    {:+} people",
                base.draft.name,
                base.key.version,
                i128::from(s.personnel.total()) - i128::from(base.summary.personnel.total())
            ),
            14.,
            550,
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
    let old = baseline.map(|base| &base.summary);
    divider(p, t);
    match ed.report {
        Report::Overview => {
            let mut show = |title: &str, read: fn(&TemplateSummary) -> u64| {
                metric(p, t, title, read(s), old.map(read))
            };
            show("Regulars", |s| s.personnel.regular.into());
            show("NCOs", |s| s.personnel.ncos.into());
            show("Officers", |s| s.personnel.officers.into());
            show("HQs included", |s| s.hq_personnel.total());
            show("Companies included", |s| s.company_personnel.total());
            show("Supply demand (%)", |s| s.supply_percent.into());
            let [a, b, c] = s.movement_ticks;
            text(
                p,
                format!("Entry ticks    {a} plains   /   {b} hills   /   {c} mountains"),
                13.,
                510,
                t.secondary,
            );
            text(
                p,
                "100% supply equals one ordinary Battalion. Movement uses the slowest member.",
                12.,
                440,
                t.muted,
            );
            divider(p, t);
            text(
                p,
                format!(
                    "Indirect fire    {} guns    /    {} ammo",
                    s.artillery_guns, s.ammunition
                ),
                14.,
                570,
                t.text,
            );
            text(
                p,
                format!(
                    "Peak AT   {} dedicated   /   {} organic\nEngineers   {}     Recon   {} hexes\nAir defence   {}   ·   future use",
                    s.anti_tank,
                    s.organic_anti_tank,
                    s.engineering,
                    s.observation_radius,
                    s.air_defence
                ),
                13.,
                490,
                t.secondary,
            );
        }
        Report::Equipment => {
            let mut items = s
                .equipment
                .keys()
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            if let Some(base) = old {
                items.extend(base.equipment.keys().copied());
            }
            for item in items {
                let count = |v: &TemplateSummary| {
                    u64::from(v.equipment.get(&item).copied().unwrap_or_default())
                };
                metric(p, t, &item.to_string(), count(s), old.map(count));
            }
            metric(
                p,
                t,
                "Ammunition points",
                s.ammunition.into(),
                old.map(|v| v.ammunition.into()),
            );
            text(
                p,
                "A kit covers the full establishment where individual equipment counts are unavailable.",
                13.,
                430,
                t.muted,
            );
        }
        Report::Allocation => {
            if let Some(g) = ed.current().filter(|g| !g.companies.is_empty()) {
                text(
                    p,
                    "Personnel  /  equipment by recipient",
                    13.,
                    580,
                    t.secondary,
                );
                if g.companies.len() > SLOTS {
                    text(
                        p,
                        "Choose Support and page the companies to see more shares.",
                        12.,
                        450,
                        t.muted,
                    );
                }
                for (i, item) in g
                    .companies
                    .iter()
                    .enumerate()
                    .skip(if ed.support { ed.slot_page * SLOTS } else { 0 })
                    .take(SLOTS)
                {
                    let def = item.kind.definition();
                    text(
                        p,
                        format!(
                            "{}   {}   ·   {} {}",
                            i + 1,
                            def.label,
                            def.equipment,
                            def.equipment_label
                        ),
                        14.,
                        620,
                        t.text,
                    );
                    let mut lines = vec![];
                    for share in g.company_shares(*item) {
                        let label = share
                            .recipient
                            .and_then(|id| {
                                g.battalions
                                    .iter()
                                    .enumerate()
                                    .find(|(_, slot)| slot.id == id)
                            })
                            .map_or_else(
                                || "Central".to_string(),
                                |(index, slot)| {
                                    format!("{}  {}", index + 1, slot.kind.definition().short_label)
                                },
                            );
                        lines.push(format!(
                            "{label}    {} people   /   {}",
                            share.personnel.total(),
                            share.equipment
                        ));
                    }
                    text(p, lines.join("\n"), 13., 450, t.secondary);
                    text(p, def.effect, 13., 440, t.muted);
                }
            } else {
                text(
                    p,
                    "Select a Regiment with companies to review the allocation of its people and equipment.",
                    14.,
                    500,
                    t.muted,
                );
            }
        }
    }
    if !s.warnings.is_empty() {
        divider(p, t);
        text(
            p,
            if ed.invalid.is_some() {
                "ADVISORIES"
            } else {
                "ADVISORIES   /   SAVE ALLOWED"
            },
            12.,
            660,
            t.warning,
        );
        for warning in &s.warnings {
            text(p, warning.to_string(), 13., 500, t.warning);
        }
    }
}
