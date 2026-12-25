//! Retained designer panels. The only visual entities for company slots are
//! the bounded rows in the current page of this editor.
use super::*;
use crate::ui_theme::{BRASS, GRAPHITE, IVORY, NAVY, UiScaleContext, widgets::label};
use bevy::{
    input::mouse::AccumulatedMouseScroll,
    ui::{CalculatedClip, FocusPolicy},
    window::PrimaryWindow,
};
use ech_sim::{
    CompanyAllocation, TemplateBattalion, TemplateGroup, TemplateLibrary, TemplateSummary,
};
use model::{GROUPS, LIBRARY, SLOTS};

#[derive(Component)]
pub(super) struct Dialog;
#[derive(Component)]
pub(super) struct Scroller;

#[derive(Component, Clone, Copy, Default)]
pub(super) enum Tone {
    #[default]
    Normal,
    Active,
    Primary,
    Danger,
}
impl Tone {
    pub(super) fn color(self, t: &OperationalUiTheme, i: Interaction, enabled: bool) -> Color {
        match self {
            Self::Primary => t.primary(i, enabled),
            Self::Danger if enabled && i == Interaction::Hovered => crate::ui_theme::RED,
            _ => t.button_color(i, enabled, matches!(self, Self::Active)),
        }
    }
}

fn row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
        row_gap: px(gap),
        flex_wrap: FlexWrap::Wrap,
        flex_shrink: 0.,
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        min_width: px(0),
        ..default()
    }
}

fn text(
    parent: &mut ChildSpawnerCommands,
    value: impl Into<String>,
    size: f32,
    weight: u16,
    color: Color,
) {
    parent.spawn((
        Text::new(value),
        label(size, weight),
        TextColor(color),
        Node {
            max_width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
        FocusPolicy::Pass,
    ));
}

fn divider(parent: &mut ChildSpawnerCommands, t: &OperationalUiTheme) {
    parent.spawn((
        Node {
            height: px(1),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(t.border),
    ));
}

fn space(parent: &mut ChildSpawnerCommands) {
    parent.spawn(Node {
        flex_grow: 1.,
        ..default()
    });
}

fn active(selected: bool) -> Tone {
    if selected { Tone::Active } else { Tone::Normal }
}

fn button(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    action: Action,
    title: impl Into<String>,
    tone: Tone,
    enabled: bool,
) {
    let color = match tone {
        _ if !enabled => t.disabled_tint,
        Tone::Danger => t.critical,
        Tone::Primary => GRAPHITE,
        Tone::Active => t.focus,
        _ => t.text,
    };
    let large = matches!(action, Action::New(_));
    let grid = matches!(action, Action::Add(_) | Action::Company(_));
    let fill = matches!(
        action,
        Action::Rename | Action::Load(_) | Action::Select(_) | Action::Root | Action::New(_)
    );
    let action_width = if grid {
        percent(32.)
    } else if fill {
        px(95.)
    } else {
        Val::Auto
    };
    p.spawn((
        Button,
        action,
        tone,
        UiButtonEnabled(enabled),
        Node {
            min_height: px(if large { 54. } else { 30. }),
            width: action_width,
            flex_grow: if fill { 1. } else { 0. },
            padding: UiRect::axes(px(if grid { 5. } else { 8. }), px(4.)),
            border: UiRect::left(px(if matches!(tone, Tone::Active) { 3. } else { 0. })),
            justify_content: if grid || fill {
                JustifyContent::FlexStart
            } else {
                JustifyContent::Center
            },
            align_items: AlignItems::Center,
            column_gap: px(6.),
            ..default()
        },
        BackgroundColor(tone.color(t, Interaction::None, enabled)),
        BorderColor::all(t.accent),
    ))
    .with_children(|p| {
        if let Action::Add(kind) = action {
            symbol(p, kind);
        }
        p.spawn((
            Text::new(title),
            if grid || fill {
                TextLayout::default()
            } else {
                TextLayout::no_wrap()
            },
            label(if large { 16. } else { 13. }, 580),
            TextColor(color),
            Node {
                min_width: px(0.),
                flex_grow: if grid || fill { 1. } else { 0. },
                flex_basis: if grid || fill { px(0.) } else { Val::Auto },
                ..default()
            },
            FocusPolicy::Pass,
        ));
    });
}

/// Use the same tactical mark as the physical counter, without creating a map unit.
fn symbol(p: &mut ChildSpawnerCommands, kind: BattalionType) {
    p.spawn((
        Node {
            width: px(18.),
            height: px(12.),
            flex_shrink: 0.,
            ..default()
        },
        FocusPolicy::Pass,
    ))
    .with_children(|p| {
        for (x, y, u, v) in crate::counter_style::symbol_strokes(kind.into()) {
            let d = Vec2::new(u - x, v - y);
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px((x + u - d.length()) * 0.5),
                    top: px((y + v - 1.3) * 0.5),
                    width: px(d.length().max(1.2)),
                    height: px(1.3),
                    ..default()
                },
                UiTransform::from_rotation(Rot2::radians(d.y.atan2(d.x))),
                BackgroundColor(BRASS),
                FocusPolicy::Pass,
            ));
        }
    });
}

fn pages(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    page: usize,
    len: usize,
    limit: usize,
    action: fn(bool) -> Action,
) {
    if len <= limit {
        return;
    }
    let count = len.div_ceil(limit);
    p.spawn(row(4.)).with_children(|p| {
        button(p, t, action(false), "Prev", Tone::Normal, page > 0);
        text(p, format!("{} / {count}", page + 1), 13., 570, t.muted);
        button(p, t, action(true), "Next", Tone::Normal, page + 1 < count);
    });
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Layout {
    compact: bool,
    stacked: bool,
    guided: bool,
    width: f32,
    revision: usize,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    mut commands: Commands,
    mut ui: ResMut<Designer>,
    sim: Res<SimulationResource>,
    theme: Res<OperationalUiTheme>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    guide: Option<Res<crate::session::guided::Guide>>,
    mut previous: Local<Layout>,
    roots: Query<Entity, With<Dialog>>,
    scroll_positions: Query<&ScrollPosition, With<Dialog>>,
) {
    if ui.owner.is_none() && !ui.redraw {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let size = UiScaleContext::from_window(window, scale.0).logical_size();
    let library = sim.state().templates();
    let layout = Layout {
        stacked: size.x < 985.,
        compact: size.x < 650.,
        guided: guide.is_some(),
        width: size.x,
        revision: library.revision(),
    };
    if !ui.redraw && *previous == layout {
        return;
    }
    let stacked_scroll =
        if previous.stacked && layout.stacked && ui.editor.changed && ui.discard.is_none() {
            scroll_positions.single().cloned().unwrap_or_default()
        } else {
            ScrollPosition::default()
        };
    *previous = layout;
    ui.redraw = false;
    for entity in &roots {
        commands.entity(entity).despawn();
    }
    let Some(owner) = ui.owner else {
        return;
    };
    let t = &*theme;
    let guided_space = if layout.guided { 166. } else { 0. };
    let direction = if layout.stacked {
        FlexDirection::Column
    } else {
        FlexDirection::Row
    };
    let root = Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: percent(100),
        padding: UiRect::all(px(10.)),
        flex_direction: direction,
        column_gap: px(10.),
        row_gap: px(8.),
        overflow: if layout.stacked {
            Overflow::scroll_y()
        } else {
            Overflow::clip()
        },
        ..default()
    };
    let mut dialog = commands.spawn((
        Name::new("Formation designer"),
        Dialog,
        root,
        UiPointerSurface,
        GlobalZIndex(95),
        BackgroundColor(GRAPHITE),
        FocusPolicy::Block,
    ));
    if layout.stacked {
        dialog.insert((Scroller, stacked_scroll));
    }
    let side = sim
        .state()
        .country(owner)
        .map_or("—", |country| match country.faction {
            ech_sim::FactionId::SideA => "COUNTRY A",
            ech_sim::FactionId::SideB => "COUNTRY B",
        });
    dialog.with_children(|p| {
        p.spawn(Node {
            flex_grow: 1.,
            flex_shrink: 0.,
            flex_basis: if layout.stacked { Val::Auto } else { px(0.) },
            margin: UiRect::top(px(if layout.stacked { guided_space } else { 0. })),
            ..column(8.)
        })
        .with_children(|p| {
            header(p, t, &ui, side);
            if ui.discard.is_none() {
                if let Some(draft) = &ui.editor.draft
                    && let Some(group) = ui.editor.current()
                {
                    editor(p, t, &ui, draft, group, layout);
                } else {
                    panel(p, layout, Val::Auto, NAVY, |p| {
                        library_view(p, t, &ui.editor, library, owner)
                    });
                }
            }
        });
        if ui.discard.is_none() {
            let width = if layout.stacked {
                percent(100.)
            } else if layout.guided {
                px(354.)
            } else {
                px((layout.width * 0.27).clamp(304., 398.))
            };
            p.spawn(Node {
                width,
                margin: UiRect::top(px(if layout.stacked { 0. } else { guided_space })),
                flex_shrink: 0.,
                ..column(6.)
            })
            .with_children(|p| {
                let compare = ui
                    .editor
                    .compare
                    .and_then(|key| library.get(key))
                    .filter(|v| v.owner == owner);
                panel(p, layout, Val::Auto, t.panel_background, |p| {
                    if let Some(summary) = &ui.editor.summary {
                        report(p, t, &ui.editor, summary, compare);
                    } else {
                        notes(p, t, compare);
                    }
                });
            });
        }
    });
}

fn header(p: &mut ChildSpawnerCommands, t: &OperationalUiTheme, ui: &Designer, side: &str) {
    p.spawn((
        Node {
            padding: UiRect::axes(px(12.), px(8.)),
            border: UiRect::left(px(3.)),
            ..row(8.)
        },
        BackgroundColor(NAVY),
        BorderColor::all(BRASS),
    ))
    .with_children(|p| {
        text(p, "Formation designer", 22., 680, IVORY);
        text(p, format!("{side}    /    PAUSED"), 12., 640, t.accent);
        space(p);
        if ui.discard.is_none() {
            if ui.editor.draft.is_some() {
                button(p, t, Action::Library, "Library", Tone::Normal, true);
            }
            button(p, t, Action::Close, "Close  Esc", Tone::Normal, true);
        }
    });
    if ui.discard.is_some() {
        p.spawn((
            Node {
                padding: UiRect::all(px(16.)),
                ..row(8.)
            },
            BackgroundColor(t.surface),
        ))
        .with_children(|p| {
            text(p, "Discard unsaved changes?", 17., 600, t.warning);
            button(p, t, Action::Keep, "Keep editing", Tone::Primary, true);
            button(p, t, Action::Discard, "Discard draft", Tone::Danger, true);
        });
    }
}

fn notes(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    compare: Option<&ech_sim::FormationTemplate>,
) {
    text(p, "PLANNING NOTES", 13., 680, t.accent);
    text(p, "Designs stay in this game", 19., 650, t.text);
    text(
        p,
        "Save a template here, then use Menu > Save Game to keep the library on disk.",
        15.,
        450,
        t.secondary,
    );
    divider(p, t);
    text(p, "Organic structure", 16., 620, t.text);
    text(
        p,
        "A Division can contain Brigades, Regiments and direct Battalions. Select a Regiment to add support companies.",
        14.,
        430,
        t.secondary,
    );
    text(p, "Compare versions", 16., 620, t.text);
    text(
        p,
        "Pin a saved design, then open another. Duplicate keeps the original pinned automatically.",
        14.,
        430,
        t.secondary,
    );
    if let Some(item) = compare {
        text(
            p,
            format!("Pinned   {}   v{}", item.draft.name, item.key.version),
            14.,
            600,
            t.ready,
        );
    }
    divider(p, t);
    text(
        p,
        "Designs cost no reserves and deploy no units. Existing attachments and orders stay in place.",
        14.,
        500,
        t.muted,
    );
}

fn panel(
    p: &mut ChildSpawnerCommands,
    layout: Layout,
    width: Val,
    color: Color,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let mut panel = p.spawn((
        Node {
            width,
            flex_grow: if width == Val::Auto { 1. } else { 0. },
            flex_shrink: if layout.stacked || width != Val::Auto {
                0.
            } else {
                1.
            },
            min_height: px(0.),
            padding: UiRect::all(px(10.)),
            overflow: if layout.stacked {
                Overflow::visible()
            } else {
                Overflow::scroll_y()
            },
            ..column(7.)
        },
        BackgroundColor(color),
    ));
    if !layout.stacked {
        panel.insert((Scroller, ScrollPosition::default()));
    }
    panel.with_children(content);
}

fn library_view(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    library: &TemplateLibrary,
    owner: CountryId,
) {
    text(p, "NEW TEMPLATE", 13., 670, t.accent);
    p.spawn(row(8.)).with_children(|p| {
        for (kind, grade) in [
            (FormationKind::Regiment, "III"),
            (FormationKind::Brigade, "X"),
            (FormationKind::Division, "XX"),
        ] {
            button(
                p,
                t,
                Action::New(kind),
                format!("+   {grade}     {kind:?}"),
                Tone::Normal,
                true,
            );
        }
    });
    divider(p, t);
    let count = library.latest(owner).count();
    text(
        p,
        format!("SAVED DESIGNS     /     {count}"),
        13.,
        670,
        t.accent,
    );
    if count == 0 {
        text(p, "Choose an echelon to begin", 21., 620, t.text);
        text(
            p,
            "Try three infantry Battalions in a Regiment, or build a Division by repeating a subordinate group.",
            15.,
            450,
            t.secondary,
        );
    }
    for item in library
        .latest(owner)
        .skip(ed.library_page * LIBRARY)
        .take(LIBRARY)
    {
        let pin = ed.compare == Some(item.key);
        p.spawn((
            Node {
                padding: UiRect::all(px(6.)),
                ..row(8.)
            },
            BackgroundColor(t.row_alternate),
        ))
        .with_children(|p| {
            button(
                p,
                t,
                Action::Load(item.key),
                format!(
                    "#{}   {}   ·   v{}",
                    item.key.id.0, item.draft.name, item.key.version
                ),
                Tone::Normal,
                true,
            );
            text(
                p,
                format!(
                    "{} Bn    {} people",
                    item.summary.battalions,
                    item.summary.personnel.total()
                ),
                13.,
                500,
                t.secondary,
            );
            button(
                p,
                t,
                Action::Compare(item.key),
                if pin { "Pinned" } else { "Compare" },
                active(pin),
                true,
            );
        });
    }
    pages(p, t, ed.library_page, count, LIBRARY, Action::LibraryPage);
}

pub(super) fn scroll(
    wheel: Option<Res<AccumulatedMouseScroll>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            Option<&CalculatedClip>,
            &mut ScrollPosition,
        ),
        With<Scroller>,
    >,
) {
    let Some(delta) = wheel.map(|w| w.delta.y).filter(|&v| v != 0.) else {
        return;
    };
    let Some(point) = windows
        .single()
        .ok()
        .and_then(Window::physical_cursor_position)
    else {
        return;
    };
    for (node, transform, clip, mut pos) in &mut panels {
        if crate::ui_theme::ui_node_contains_point(node, transform, clip, point) {
            let max =
                ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.);
            pos.y = (pos.y - delta * 36.).clamp(0., max);
        }
    }
}
fn editor(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ui: &Designer,
    draft: &TemplateDraft,
    group: &TemplateGroup,
    layout: Layout,
) {
    let ed = &ui.editor;
    p.spawn(row(6.)).with_children(|p| {
        let status = ed.base.map_or_else(
            || "DRAFT".to_owned(),
            |k| format!("#{}   v{}", k.id.0, k.version),
        );
        text(p, status, 13., 680, t.accent);
        let name = match &ed.renaming {
            Some(name) if ui.select_name => format!("[ {name} ]   Type to replace"),
            Some(name) => format!("{name}|   Enter to finish"),
            None => format!("{}    ·    Rename", draft.name),
        };
        button(
            p,
            t,
            Action::Rename,
            name,
            active(ed.renaming.is_some()),
            true,
        );
        button(
            p,
            t,
            Action::Duplicate,
            "Duplicate",
            Tone::Normal,
            ed.base.is_some() && !ed.changed && ed.renaming.is_none(),
        );
        button(
            p,
            t,
            Action::Save,
            "Save template",
            Tone::Primary,
            (ed.changed || ed.renaming.is_some()) && ed.invalid.is_none(),
        );
    });
    let message = if !ui.message.is_empty() {
        ui.message.clone()
    } else if let Some(error) = ed.invalid {
        error.to_string()
    } else if ed.changed {
        "Unsaved changes   /   This plan creates no deployed units.".to_owned()
    } else {
        "Saved in this game   /   Edits will create a new version.".to_owned()
    };
    text(
        p,
        message,
        13.,
        500,
        if ed.invalid.is_some() {
            t.warning
        } else {
            t.secondary
        },
    );
    p.spawn(Node {
        flex_direction: if layout.compact {
            FlexDirection::Column
        } else {
            FlexDirection::Row
        },
        flex_grow: 1.,
        min_height: px(0.),
        column_gap: px(8.),
        row_gap: px(8.),
        ..default()
    })
    .with_children(|p| {
        panel(
            p,
            layout,
            if layout.compact {
                percent(100.)
            } else {
                px(207.)
            },
            NAVY,
            |p| hierarchy(p, t, ed, draft, group),
        );
        panel(p, layout, Val::Auto, t.panel_background, |p| {
            roster(p, t, ed, group)
        });
    });
}

fn hierarchy(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    draft: &TemplateDraft,
    group: &TemplateGroup,
) {
    text(p, "COMMAND TREE", 13., 670, BRASS);
    let ids = ed.tree();
    for id in ids.iter().skip(ed.group_page * GROUPS).take(GROUPS) {
        if let Some(g) = draft.groups.iter().find(|g| g.id == *id) {
            let indent = g.parent.map_or(0., |parent| {
                if draft.groups.first().is_some_and(|r| r.id == parent) {
                    10.
                } else {
                    20.
                }
            });
            p.spawn(Node {
                padding: UiRect::left(px(indent)),
                ..row(4.)
            })
            .with_children(|p| {
                let action = if g.parent.is_none() {
                    Action::Root
                } else {
                    Action::Select(g.id)
                };
                let label = format!(
                    "{} {}    ·   {} Bn",
                    g.kind.technical_label(),
                    g.id.0,
                    g.battalions.len()
                );
                button(p, t, action, label, active(g.id == group.id), true);
            });
        }
    }
    pages(p, t, ed.group_page, ids.len(), GROUPS, Action::GroupPage);
    divider(p, t);
    let hq = group.hq_personnel();
    text(
        p,
        format!("HQ   ·   {} personnel", hq.total()),
        14.,
        600,
        t.text,
    );
    text(
        p,
        format!("{} reg   {} NCO   {} off", hq.regular, hq.ncos, hq.officers),
        13.,
        450,
        t.secondary,
    );
    if group.kind != FormationKind::Regiment {
        p.spawn(row(5.)).with_children(|p| {
            button(
                p,
                t,
                Action::Group(FormationKind::Regiment),
                "+ Regiment",
                Tone::Normal,
                true,
            );
            if group.kind == FormationKind::Division {
                button(
                    p,
                    t,
                    Action::Group(FormationKind::Brigade),
                    "+ Brigade",
                    Tone::Normal,
                    true,
                );
            }
        });
    }
    if group.parent.is_some() {
        p.spawn(row(4.)).with_children(|p| {
            button(
                p,
                t,
                Action::RepeatGroup,
                "Repeat group",
                Tone::Normal,
                true,
            );
            let siblings = draft.groups.iter().filter(|g| g.parent == group.parent);
            let index = siblings
                .clone()
                .position(|g| g.id == group.id)
                .unwrap_or_default();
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
        });
    }
    text(
        p,
        "Counts show direct Battalions. Select a group to edit its own slots.",
        13.,
        420,
        t.muted,
    );
}

fn roster(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    group: &TemplateGroup,
) {
    let companies = group.kind == FormationKind::Regiment;
    p.spawn(row(5.)).with_children(|p| {
        text(
            p,
            format!("{} {}", group.kind.technical_label(), group.id.0),
            16.,
            620,
            t.text,
        );
        space(p);
        button(
            p,
            t,
            Action::Battalions,
            format!("Battalions  {}", group.battalions.len()),
            active(!ed.support),
            true,
        );
        button(
            p,
            t,
            Action::Support,
            format!("Support  {}", group.companies.len()),
            active(ed.support),
            companies,
        );
    });
    let count = ed.slot_count();
    // Hold the palette still while the player fills a page with repeated clicks.
    for index in (ed.slot_page * SLOTS)..((ed.slot_page + 1) * SLOTS) {
        if index >= count {
            p.spawn((
                Node {
                    height: px(34.),
                    border: UiRect::all(px(1.)),
                    padding: UiRect::horizontal(px(6.)),
                    ..row(8.)
                },
                BackgroundColor(t.row_alternate),
                BorderColor::all(t.border),
            ))
            .with_children(|p| {
                text(p, format!("{:02}", index + 1), 12., 620, t.muted);
                if index == count {
                    text(
                        p,
                        "Choose a type below to fill this slot",
                        13.,
                        460,
                        t.secondary,
                    );
                }
            });
            continue;
        }
        p.spawn((
            Node {
                padding: UiRect::axes(px(6.), px(2.)),
                ..row(5.)
            },
            BackgroundColor(NAVY),
        ))
        .with_children(|p| {
            text(p, format!("{:02}", index + 1), 12., 650, t.accent);
            if ed.support {
                if let Some(item) = group.companies.get(index) {
                    let def = item.kind.definition();
                    text(p, def.label, 14., 550, t.text);
                    space(p);
                    let central = item.allocation == CompanyAllocation::Central;
                    button(
                        p,
                        t,
                        Action::Allocate(index),
                        if central { "Central" } else { "Distributed" },
                        active(!central),
                        true,
                    );
                }
            } else if let Some(slot) = group.battalions.get(index) {
                symbol(p, slot.kind);
                let def = slot.kind.definition();
                text(p, def.label, 14., 550, t.text);
                space(p);
                text(
                    p,
                    format!("{} pers", def.personnel.total()),
                    13.,
                    420,
                    t.muted,
                );
            }
            button(
                p,
                t,
                Action::Move(index, false),
                "Up",
                Tone::Normal,
                index > 0,
            );
            button(
                p,
                t,
                Action::Move(index, true),
                "Dn",
                Tone::Normal,
                index + 1 < count,
            );
            button(p, t, Action::Remove(index), "×", Tone::Danger, true);
        });
    }
    pages(p, t, ed.slot_page, count, SLOTS, Action::SlotPage);
    divider(p, t);
    text(
        p,
        if ed.support {
            "+   ADD SUPPORT COMPANY"
        } else {
            "+   ADD DIRECT BATTALION"
        },
        13.,
        650,
        t.accent,
    );
    p.spawn(row(4.)).with_children(|p| {
        if ed.support {
            for kind in CompanyKind::ALL {
                button(
                    p,
                    t,
                    Action::Company(kind),
                    kind.definition().label,
                    Tone::Normal,
                    true,
                );
            }
        } else {
            for kind in TemplateBattalion::choices() {
                button(
                    p,
                    t,
                    Action::Add(kind),
                    kind.definition().label,
                    Tone::Normal,
                    true,
                );
            }
        }
    });
    let tip = if ed.support {
        "Switch between Central and Distributed to change shares. Hover a company to see its effects."
    } else if companies {
        "For organic anti-tank guns choose Support. Heavy anti-tank is a dedicated Battalion."
    } else {
        "Add direct Battalions here, or add a subordinate command in the tree. Companies belong to Regiments."
    };
    text(p, tip, 13., 450, t.secondary);
}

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

fn report(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ed: &Editor,
    s: &TemplateSummary,
    baseline: Option<&ech_sim::FormationTemplate>,
) {
    text(p, "ESTABLISHMENT", 13., 670, t.accent);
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
                for (i, item) in g.companies.iter().enumerate() {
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
        text(p, "ADVISORIES   /   SAVE ALLOWED", 12., 660, t.warning);
        for warning in &s.warnings {
            text(p, warning.to_string(), 13., 500, t.warning);
        }
    }
}
