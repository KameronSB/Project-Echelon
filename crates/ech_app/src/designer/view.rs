//! Country template library and the centred, local composition editor.
//! Reuse the shell, palette and unaffected panes across draft edits.
use super::*;
pub(super) use crate::ui_theme::widgets::Tone;
use crate::{
    context_help::ControlHint,
    ui_theme::{
        BRASS, GRAPHITE, IVORY, NAVY, UiScaleContext,
        widgets::{column, icon, label, panel, row},
    },
};
use bevy::{
    input::mouse::AccumulatedMouseScroll,
    ui::{CalculatedClip, FocusPolicy},
    window::PrimaryWindow,
};
use ech_sim::{CompanyAllocation, TemplateBattalion, TemplateGroup, TemplateSummary};
use model::{GROUPS, SLOTS};
mod grid;
mod report;

#[derive(Component)]
pub(super) struct Dialog;
#[derive(Component)]
pub(super) struct Scroller;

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
    control(p, t, action, title, tone, enabled, tone.button());
}

#[allow(clippy::too_many_arguments)]
fn control(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    action: Action,
    title: impl Into<String>,
    tone: Tone,
    enabled: bool,
    node: Node,
) -> Entity {
    let mut cmd = p.spawn((
        Button,
        action,
        tone,
        UiButtonEnabled(enabled),
        node,
        BackgroundColor(tone.color(t, Interaction::None, enabled)),
        BorderColor::all(t.accent),
    ));
    cmd.with_children(|p| {
        p.spawn((
            Text::new(title),
            if action == Action::Rename {
                TextLayout::default()
            } else {
                TextLayout::no_wrap()
            },
            label(13., 580),
            TextColor(tone.ink(t, enabled)),
            Node {
                flex_grow: if action == Action::Rename { 1. } else { 0. },
                min_width: px(0.),
                ..default()
            },
            FocusPolicy::Pass,
        ));
    });
    cmd.id()
}

/// Use the same tactical mark as the physical counter, without creating a map unit.
fn symbol(p: &mut ChildSpawnerCommands, kind: BattalionType) {
    p.spawn((
        Node {
            height: px(12.),
            ..icon(18.)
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Surface {
    #[default]
    Closed,
    Library,
    Editor,
    Discard,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Layout {
    size: Vec2,
    guided: bool,
    surface: Surface,
    revision: usize,
}

impl Layout {
    fn bounds(self) -> Vec2 {
        (self.size - Vec2::splat(24.)).clamp(Vec2::ONE, Vec2::new(1140., 660.))
    }
    fn stacked(self) -> bool {
        self.bounds().x < if self.guided { 935. } else { 860. }
    }
    fn report_width(self) -> f32 {
        if self.guided {
            354.
        } else {
            (self.bounds().x * 0.30).max(278.)
        }
    }
    fn grid_width(self) -> f32 {
        self.bounds().x
            - 22.
            - if self.stacked() {
                0.
            } else {
                self.report_width() + 10.
            }
    }
    fn tight(self) -> bool {
        self.bounds().y < 600. || self.grid_width() < 670.
    }
    fn guide_gap(self) -> f32 {
        if self.guided {
            (166. - (self.size.y - self.bounds().y) * 0.5).max(0.)
        } else {
            0.
        }
    }
}

#[derive(Component, Clone, Copy)]
pub(super) enum Pane {
    Title,
    Grid,
    Tools,
    Catalogue,
    Quote,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Stamp {
    revision: u64,
    focus: Option<TemplateSlotId>,
    expanded: Option<TemplateSlotId>,
    target: Option<usize>,
    support: bool,
    slot_page: usize,
    group_page: usize,
    report: Report,
    compare: Option<TemplateKey>,
}

impl From<&Editor> for Stamp {
    fn from(ed: &Editor) -> Self {
        Self {
            revision: ed.revision,
            focus: ed.focus,
            expanded: ed.expanded,
            target: ed.target,
            support: ed.support,
            slot_page: ed.slot_page,
            group_page: ed.group_page,
            report: ed.report,
            compare: ed.compare,
        }
    }
}

impl Pane {
    fn changed(self, a: Stamp, b: Stamp) -> bool {
        match self {
            Self::Title => true,
            Self::Grid | Self::Tools => {
                a != Stamp {
                    report: a.report,
                    compare: a.compare,
                    ..b
                }
            }
            Self::Catalogue => a.support != b.support || a.target != b.target,
            Self::Quote => {
                a.revision != b.revision
                    || a.report != b.report
                    || a.compare != b.compare
                    || (b.report == Report::Allocation
                        && (a.focus != b.focus || a.slot_page != b.slot_page))
            }
        }
    }
}

struct View<'a> {
    ui: &'a Designer,
    theme: &'a OperationalUiTheme,
    layout: Layout,
    side: &'static str,
    baseline: Option<&'a ech_sim::FormationTemplate>,
}

impl View<'_> {
    fn content(&self, p: &mut ChildSpawnerCommands, pane: Pane) {
        let ed = &self.ui.editor;
        let t = self.theme;
        match pane {
            Pane::Title => title(p, t, self.ui, self.side, self.layout),
            Pane::Grid => grid::composition(p, t, ed, self.layout),
            Pane::Tools => grid::tools(p, t, ed, self.layout),
            Pane::Catalogue => grid::catalogue(p, t, ed, self.layout),
            Pane::Quote => {
                if let Some(summary) = &ed.summary {
                    report::show(p, t, ed, summary, self.baseline);
                }
            }
        }
    }

    fn pane(&self, p: &mut ChildSpawnerCommands, pane: Pane) {
        p.spawn((pane, column(if self.layout.tight() { 3. } else { 5. })))
            .with_children(|p| self.content(p, pane));
    }

    fn popup(&self, p: &mut ChildSpawnerCommands) {
        let t = self.theme;
        let layout = self.layout;
        let bounds = layout.bounds();
        let mut shell = p.spawn((
            Name::new("Formation designer"),
            Node {
                width: px(bounds.x),
                height: px(bounds.y),
                padding: UiRect::all(px(10.)),
                flex_direction: if layout.stacked() {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                },
                column_gap: px(10.),
                overflow: if layout.stacked() {
                    Overflow::scroll_y()
                } else {
                    Overflow::clip()
                },
                ..panel()
            },
            BackgroundColor(GRAPHITE),
            BorderColor::all(t.accent),
            FocusPolicy::Block,
        ));
        if layout.stacked() {
            shell.insert((Scroller, ScrollPosition::default()));
        }
        shell.with_children(|p| {
            let mut left = p.spawn(Node {
                width: px(layout.grid_width()),
                margin: UiRect::top(px(if layout.stacked() {
                    layout.guide_gap()
                } else {
                    0.
                })),
                overflow: if layout.stacked() {
                    Overflow::visible()
                } else {
                    Overflow::scroll_y()
                },
                ..column(if layout.tight() { 5. } else { 9. })
            });
            if !layout.stacked() {
                left.insert((Scroller, ScrollPosition::default()));
            }
            left.with_children(|p| {
                for pane in [Pane::Title, Pane::Grid, Pane::Tools, Pane::Catalogue] {
                    self.pane(p, pane);
                }
            });
            let mut right = p.spawn((
                Node {
                    width: if layout.stacked() {
                        percent(100.)
                    } else {
                        px(layout.report_width())
                    },
                    margin: UiRect::top(px(if layout.stacked() {
                        0.
                    } else {
                        layout.guide_gap()
                    })),
                    overflow: if layout.stacked() {
                        Overflow::visible()
                    } else {
                        Overflow::scroll_y()
                    },
                    padding: UiRect::all(px(10.)),
                    ..column(0.)
                },
                BackgroundColor(t.panel_background),
            ));
            if !layout.stacked() {
                right.insert((Scroller, ScrollPosition::default()));
            }
            right.with_children(|p| self.pane(p, Pane::Quote));
        });
    }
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
    mut previous: Local<(Layout, Stamp)>,
    roots: Query<Entity, With<Dialog>>,
    panes: Query<(Entity, &Pane)>,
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
        guided: guide.is_some(),
        size,
        revision: library.revision(),
        surface: if ui.owner.is_none() {
            Surface::Closed
        } else if ui.discard.is_some() {
            Surface::Discard
        } else if ui.editor.draft.is_some() {
            Surface::Editor
        } else {
            Surface::Library
        },
    };
    if !ui.redraw && previous.0 == layout {
        return;
    }
    ui.redraw = false;
    let stamp = Stamp::from(&ui.editor);
    let (before, old) = std::mem::replace(&mut *previous, (layout, stamp));
    let Some(owner) = ui.owner else {
        for entity in &roots {
            commands.entity(entity).despawn();
        }
        return;
    };
    let side = sim
        .state()
        .country(owner)
        .map_or("—", |country| match country.faction {
            ech_sim::FactionId::SideA => "COUNTRY A",
            ech_sim::FactionId::SideB => "COUNTRY B",
        });
    let view = View {
        ui: &ui,
        theme: &theme,
        layout,
        side,
        baseline: ui
            .editor
            .compare
            .and_then(|key| library.get(key))
            .filter(|v| v.owner == owner),
    };
    if layout == before && layout.surface == Surface::Editor && !panes.is_empty() {
        for (entity, &pane) in &panes {
            if pane.changed(old, stamp) {
                commands
                    .entity(entity)
                    .despawn_children()
                    .with_children(|p| view.content(p, pane));
            }
        }
        return;
    }
    for entity in &roots {
        commands.entity(entity).despawn();
    }
    commands
        .spawn((
            Name::new("Template backdrop"),
            Dialog,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            UiPointerSurface,
            GlobalZIndex(95),
            BackgroundColor(Color::srgba(0.03, 0.06, 0.09, 0.63)),
            FocusPolicy::Block,
        ))
        .with_children(|p| match layout.surface {
            Surface::Editor => view.popup(p),
            Surface::Library => {
                super::library::draw(p, &theme, &ui, library, owner, side, size, layout.guided)
            }
            Surface::Discard => discard(p, &theme),
            Surface::Closed => {}
        });
}

fn discard(p: &mut ChildSpawnerCommands, t: &OperationalUiTheme) {
    p.spawn((panel(), BackgroundColor(NAVY), BorderColor::all(t.warning)))
        .with_children(|p| {
            text(p, "Discard unsaved changes?", 18., 650, t.warning);
            text(
                p,
                "Saved versions will stay in your library.",
                14.,
                450,
                t.secondary,
            );
            p.spawn(row(8.)).with_children(|p| {
                button(p, t, Action::Keep, "Keep editing", Tone::Primary, true);
                button(p, t, Action::Discard, "Discard draft", Tone::Danger, true);
            });
        });
}

fn title(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ui: &Designer,
    side: &str,
    layout: Layout,
) {
    let ed = &ui.editor;
    let Some(draft) = &ed.draft else { return };
    p.spawn(row(6.)).with_children(|p| {
        text(p, "Formation designer", 18., 680, IVORY);
        text(p, format!("{side}   /   PAUSED"), 12., 600, BRASS);
        space(p);
        button(p, t, Action::Library, "Templates", Tone::Normal, true);
        button(p, t, Action::Close, "Close  Esc", Tone::Normal, true);
    });
    p.spawn(row(5.)).with_children(|p| {
        let status = ed.base.map_or_else(
            || "DRAFT".to_owned(),
            |k| format!("#{}  v{}", k.id.0, k.version),
        );
        text(p, status, 13., 680, t.accent);
        let name = match &ed.renaming {
            Some(name) if ui.select_name => format!("[ {name} ]   Type to replace"),
            Some(name) => format!("{name}|   Enter to finish"),
            None => format!("{}    ·    Rename", draft.name),
        };
        let tone = active(ed.renaming.is_some());
        control(
            p,
            t,
            Action::Rename,
            name,
            tone,
            true,
            Node {
                flex_grow: 1.,
                flex_basis: px(120.),
                min_width: px(0.),
                justify_content: JustifyContent::FlexStart,
                ..tone.button()
            },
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
            (ed.changed || ed.renaming.is_some())
                && (ed.invalid.is_none()
                    || (ed.renaming.is_some()
                        && ed.invalid == Some(ech_sim::TemplateError::InvalidName))),
        );
    });
    let warnings = ed.summary.as_ref().map_or(0, |s| s.warnings.len());
    let (message, color) = if !ui.message.is_empty() {
        (
            ui.message.clone(),
            if ui.message.starts_with("Saved") {
                t.ready
            } else {
                t.critical
            },
        )
    } else if let Some(error) = ed.invalid {
        (format!("Cannot save   /   {error}"), t.critical)
    } else if ed.changed && warnings > 0 {
        (
            format!("Unsaved   /   Advisories {warnings}   /   Save allowed"),
            t.warning,
        )
    } else if ed.changed {
        (
            "Unsaved changes   /   This plan creates no deployed units.".into(),
            t.secondary,
        )
    } else {
        (
            "Saved in this game   /   Edits will create a new version.".into(),
            t.ready,
        )
    };
    text(
        p,
        message,
        if layout.tight() { 12. } else { 13. },
        520,
        color,
    );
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
    let Some(wheel) = wheel.filter(|w| w.delta.y != 0.) else {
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
            let delta = wheel.delta.y
                * match wheel.unit {
                    bevy::input::mouse::MouseScrollUnit::Line => 36.,
                    bevy::input::mouse::MouseScrollUnit::Pixel => 1.,
                };
            pos.y = (pos.y - delta).clamp(0., max);
        }
    }
}
