//! A column represents a real organic command. The left column of a
//! Division or Brigade holds its direct Battalions, outside its children.
use super::*;
use ech_sim::FormationKind::{Brigade, Division, Regiment};

fn compact_company(kind: CompanyKind) -> &'static str {
    match kind {
        CompanyKind::ArtilleryObservation => "Artillery obs.",
        CompanyKind::Reconnaissance => "Recon",
        CompanyKind::Maintenance => "Maint.",
        _ => kind.definition().label,
    }
}

fn role_name(kind: BattalionType) -> &'static str {
    use BattalionType::*;
    match kind {
        MotorisedInfantry => "Motorised",
        CavalryRecon => "Cav. recon",
        MotorisedRecon => "Mot. recon",
        ArmouredCarRecon => "Car recon",
        LightArmour => "Light armour",
        LightArtillery => "Light artillery",
        MediumArtillery => "Med. artillery",
        HeavyArtillery => "Heavy art.",
        SuperHeavyArtillery => "Super-hvy art.",
        HeavyAntiTank => "Heavy AT",
        LightAntiAir => "Light AA",
        HeavyAntiAir => "Heavy AA",
        CombatEngineer => "Engineers",
        _ => kind.definition().label,
    }
}

fn tile(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    action: Action,
    label_text: &str,
    mark: Option<BattalionType>,
    selected: bool,
    hint: String,
) {
    let tone = active(selected);
    p.spawn((
        Button,
        action,
        tone,
        UiButtonEnabled(true),
        ControlHint::new(hint, ""),
        Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            min_width: px(0.),
            padding: UiRect::axes(px(3.), px(2.)),
            column_gap: px(5.),
            ..tone.button()
        },
        BorderColor::all(t.accent),
        BackgroundColor(tone.color(t, Interaction::None, true)),
    ))
    .with_children(|p| {
        if let Some(kind) = mark {
            symbol(p, kind);
        }
        p.spawn((
            Text::new(label_text),
            TextLayout::justify(Justify::Center),
            label(12., 600),
            TextColor(tone.ink(t, true)),
            Node {
                min_width: px(0.),
                flex_grow: 1.,
                ..default()
            },
            FocusPolicy::Pass,
        ));
    });
}

fn strip(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::NoWrap,
        align_items: AlignItems::Stretch,
        ..row(gap)
    }
}

pub(super) fn catalogue(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    layout: Layout,
) {
    let verb = if ed.target.is_some() {
        "Replace with"
    } else {
        "Add"
    };
    if ed.support {
        for kinds in CompanyKind::ALL.chunks(4) {
            p.spawn(strip(4.)).with_children(|p| {
                for &kind in kinds {
                    let def = kind.definition();
                    let hint = format!(
                        "{verb} {} company. {} people, {} {}. {}",
                        def.label,
                        def.personnel.total(),
                        def.equipment,
                        def.equipment_label,
                        def.effect
                    );
                    tile(
                        p,
                        t,
                        Action::Company(kind),
                        if layout.tight() {
                            compact_company(kind)
                        } else {
                            def.label
                        },
                        None,
                        false,
                        hint,
                    );
                }
            });
        }
    } else {
        let all = TemplateBattalion::choices().collect::<Vec<_>>();
        for kinds in all.chunks(5) {
            p.spawn(strip(4.)).with_children(|p| {
                for &kind in kinds {
                    let def = kind.definition();
                    let hint = format!(
                        "{verb} {} Battalion. {} people. {}",
                        def.label,
                        def.personnel.total(),
                        def.purpose
                    );
                    tile(
                        p,
                        t,
                        Action::Add(kind),
                        role_name(kind),
                        Some(kind),
                        false,
                        hint,
                    );
                }
            });
        }
    }
}

fn roster_slot(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    group: &TemplateGroup,
    support: bool,
    i: usize,
    layout: Layout,
) {
    let selected = ed.focus == Some(group.id) && support == ed.support;
    let target = selected && ed.target == Some(i);
    let action = Action::Slot(group.id, support, i);
    let (name, mark, hint) = if support && let Some(item) = group.companies.get(i) {
        let def = item.kind.definition();
        let mode = if item.allocation == CompanyAllocation::Central {
            "Central"
        } else {
            "Distributed"
        };
        (
            compact_company(item.kind),
            None,
            format!(
                "{} company · {mode}. Select to change type, allocate, reorder or remove. {}",
                def.label, def.effect
            ),
        )
    } else if !support && let Some(item) = group.battalions.get(i) {
        let def = item.kind.definition();
        let hint = format!(
            "{} Battalion · {} people. Select to replace, reorder or remove. {}",
            def.label,
            def.personnel.total(),
            def.purpose
        );
        let name = if group.parent.is_none() && group.kind == Regiment {
            def.label
        } else {
            def.short_label
        };
        (name, Some(item.kind), hint)
    } else {
        let unit = if support { "company" } else { "Battalion" };
        let count = if support {
            group.companies.len()
        } else {
            group.battalions.len()
        };
        let next = selected && ed.target.is_none() && i == count;
        let hint = format!(
            "Choose a type below to add the next {unit} to {} {}.",
            group.kind.technical_label(),
            group.id.0
        );
        let tone = active(next);
        let id = control(
            p,
            t,
            action,
            if next { "+ Add" } else { "+" },
            tone,
            true,
            Node {
                min_height: px(if layout.tight() { 30. } else { 36. }),
                padding: UiRect::all(px(2.)),
                ..tone.button()
            },
        );
        p.commands().entity(id).insert(ControlHint::new(hint, ""));
        return;
    };
    p.spawn(Node {
        min_height: px(if layout.tight() { 30. } else { 36. }),
        ..strip(0.)
    })
    .with_children(|p| {
        tile(p, t, action, name, mark, target, hint);
    });
}

fn roster(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    group: &TemplateGroup,
    support: bool,
    layout: Layout,
    draft: &TemplateDraft,
) {
    let focused = Some(group.id) == ed.focus;
    let single = group.kind == Regiment && group.parent.is_none();
    let active_column = focused && (support == ed.support || !single);
    let page = if active_column { ed.slot_page } else { 0 };
    let gap = if layout.tight() { 3. } else { 5. };
    p.spawn((
        Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            padding: UiRect::all(px(3.)),
            border: UiRect::top(px(2.)),
            ..column(gap)
        },
        BackgroundColor(if active_column {
            t.panel_background
        } else {
            NAVY
        }),
        BorderColor::all(if active_column { BRASS } else { t.border }),
    ))
    .with_children(|p| {
        let (action, heading) = if single {
            if support {
                (
                    Action::Support,
                    format!("Support companies   ·   {}", group.companies.len()),
                )
            } else {
                (
                    Action::Battalions,
                    format!("Battalions   ·   {}", group.battalions.len()),
                )
            }
        } else if group.parent.is_none() {
            (Action::Root, "Direct".into())
        } else if ed.expanded == Some(group.id) {
            (Action::Select(group.id), "Direct".into())
        } else {
            let kind = if group.kind == Brigade { "Bde" } else { "Regt" };
            (Action::Select(group.id), format!("{kind} {}", group.id.0))
        };
        let tone = active(active_column);
        let id = control(
            p,
            t,
            action,
            heading,
            tone,
            true,
            Node {
                padding: UiRect::all(px(2.)),
                ..tone.button()
            },
        );
        if !single {
            let hint = format!(
                "Select {} {}. {} direct Battalions and {} HQ personnel.",
                group.kind.technical_label(),
                group.id.0,
                group.battalions.len(),
                group.hq_personnel().total()
            );
            p.commands().entity(id).insert(ControlHint::new(hint, ""));
        }
        for i in page * SLOTS..(page + 1) * SLOTS {
            roster_slot(p, t, ed, group, support, i, layout);
        }
        if single {
            return;
        }
        let (action, title) = if group.kind == Regiment {
            if support {
                (Action::Battalions, format!("{} Bn", group.battalions.len()))
            } else {
                let action = if focused {
                    Action::Support
                } else {
                    Action::Slot(group.id, true, group.companies.len())
                };
                (action, format!("Support {}", group.companies.len()))
            }
        } else if group.kind == Brigade && group.parent.is_some() {
            let n = draft
                .groups
                .iter()
                .filter(|g| g.parent == Some(group.id))
                .count();
            (
                Action::Expand(group.id),
                if ed.expanded.is_some() {
                    "Collapse".to_owned()
                } else {
                    format!("Open · {n}")
                },
            )
        } else {
            text(
                p,
                format!("{} Bn", group.battalions.len()),
                12.,
                560,
                t.secondary,
            );
            return;
        };
        control(
            p,
            t,
            action,
            title,
            Tone::Normal,
            true,
            Node {
                padding: UiRect::all(px(2.)),
                ..Tone::Normal.button()
            },
        );
    });
}

fn vacant(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    parent: TemplateSlotId,
    layout: Layout,
) {
    let gap = if layout.tight() { 3. } else { 5. };
    p.spawn((
        Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            padding: UiRect::all(px(3.)),
            border: UiRect::top(px(2.)),
            ..column(gap)
        },
        BackgroundColor(NAVY),
        BorderColor::all(t.border),
    ))
    .with_children(|p| {
        control(
            p,
            t,
            Action::Column(parent),
            "+ Regt",
            Tone::Normal,
            true,
            Node {
                padding: UiRect::all(px(2.)),
                ..Tone::Normal.button()
            },
        );
        for _ in 0..SLOTS {
            p.spawn((
                Node {
                    height: px(if layout.tight() { 30. } else { 36. }),
                    border: UiRect::all(px(1.)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BorderColor::all(t.border),
                BackgroundColor(GRAPHITE),
                FocusPolicy::Pass,
            ));
        }
    });
}

pub(super) fn composition(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    layout: Layout,
) {
    let (Some(draft), Some(scope), Some(group)) = (&ed.draft, ed.scope(), ed.current()) else {
        return;
    };
    let Some(root) = draft.groups.first() else {
        return;
    };
    let children = draft.groups.iter().filter(|g| g.parent == Some(scope.id));
    p.spawn(row(4.)).with_children(|p| {
        button(
            p,
            t,
            Action::Root,
            root.kind.technical_label(),
            active(group.id == root.id),
            true,
        );
        if ed.expanded.is_some() {
            button(
                p,
                t,
                Action::Select(scope.id),
                format!("› Brigade {}", scope.id.0),
                active(group.id == scope.id),
                true,
            );
        }
        if group.kind != Regiment {
            button(
                p,
                t,
                Action::Group(Regiment),
                "+ Regiment",
                Tone::Normal,
                true,
            );
            if group.kind == Division {
                button(
                    p,
                    t,
                    Action::Group(Brigade),
                    "+ Brigade",
                    Tone::Normal,
                    true,
                );
            }
        }
        space(p);
        if group.parent.is_some() {
            let siblings = draft.groups.iter().filter(|g| g.parent == group.parent);
            let index = siblings
                .clone()
                .position(|g| g.id == group.id)
                .unwrap_or_default();
            button(
                p,
                t,
                Action::RepeatGroup,
                "Repeat group",
                Tone::Normal,
                true,
            );
            button(
                p,
                t,
                Action::MoveGroup(false),
                "Earlier",
                Tone::Normal,
                index > 0,
            );
            button(
                p,
                t,
                Action::MoveGroup(true),
                "Later",
                Tone::Normal,
                index + 1 < siblings.count(),
            );
            button(
                p,
                t,
                Action::RemoveGroup,
                "Remove group",
                Tone::Danger,
                true,
            );
        } else if layout.grid_width() > 670. {
            text(p, "Select a slot to change its type", 13., 480, t.secondary);
        }
    });
    pages(
        p,
        t,
        ed.group_page,
        children.clone().count(),
        GROUPS,
        Action::GroupPage,
    );
    p.spawn(strip(4.)).with_children(|p| {
        roster(p, t, ed, scope, false, layout, draft);
        if scope.kind == Regiment {
            roster(p, t, ed, scope, true, layout, draft);
        } else {
            let mut visible = children.skip(ed.group_page * GROUPS);
            for _ in 0..GROUPS {
                if let Some(child) = visible.next() {
                    roster(
                        p,
                        t,
                        ed,
                        child,
                        ed.focus == Some(child.id) && ed.support,
                        layout,
                        draft,
                    );
                } else {
                    vacant(p, t, scope.id, layout);
                }
            }
        }
    });
}

pub(super) fn tools(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    layout: Layout,
) {
    let Some(g) = ed.current() else { return };
    let count = ed.slot_count();
    let command = format!("{} {}", g.kind.technical_label(), g.id.0);
    let role = if ed.support { "company" } else { "Battalion" };
    p.spawn(row(4.)).with_children(|p| {
        if let Some(i) = ed.target {
            let label = if ed.support {
                g.companies.get(i).map(|c| compact_company(c.kind))
            } else {
                g.battalions.get(i).map(|b| role_name(b.kind))
            }
            .unwrap_or(role);
            text(
                p,
                format!("Replace {label}   ·   {command}"),
                13.,
                630,
                BRASS,
            );
            button(
                p,
                t,
                if ed.support {
                    Action::Support
                } else {
                    Action::Battalions
                },
                "Cancel",
                Tone::Normal,
                true,
            );
        } else {
            text(p, format!("+ Add {role}   ·   {command}"), 13., 630, BRASS);
            if layout.grid_width() >= 670. && (!ed.support || count == 0) {
                text(
                    p,
                    format!("HQ   {}", g.hq_personnel().total()),
                    12.,
                    500,
                    t.secondary,
                );
            }
        }
        space(p);
        if let Some(i) = ed.target.or_else(|| count.checked_sub(1)) {
            if ed.support
                && let Some(company) = g.companies.get(i)
            {
                let central = company.allocation == CompanyAllocation::Central;
                button(
                    p,
                    t,
                    Action::Allocate(i),
                    if central { "Central" } else { "Distributed" },
                    active(!central),
                    true,
                );
            }
            button(p, t, Action::Move(i, false), "Up", Tone::Normal, i > 0);
            button(
                p,
                t,
                Action::Move(i, true),
                "Down",
                Tone::Normal,
                i + 1 < count,
            );
            button(
                p,
                t,
                Action::Remove(i),
                if ed.target.is_some() {
                    "Remove"
                } else {
                    "Remove last"
                },
                Tone::Danger,
                true,
            );
        }
    });
    pages(p, t, ed.slot_page, count, SLOTS, Action::SlotPage);
}
