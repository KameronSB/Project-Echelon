//! Country template library and the floating, local composition editor.
//! Reuse the shell and unaffected panes across draft edits.
use super::*;
pub(super) use crate::ui_theme::widgets::Tone;
use crate::{
    context_help::ControlHint,
    ui_theme::{
        BRASS, GRAPHITE, IVORY, NAVY, UiScaleContext,
        widgets::{column, label, panel, row},
    },
};
use bevy::{
    input::mouse::AccumulatedMouseScroll,
    ui::{CalculatedClip, FocusPolicy},
    window::PrimaryWindow,
};
use ech_sim::{CompanyAllocation, TemplateBattalion, TemplateGroup, TemplateSummary};
use model::Target;
mod choices;
mod grid;
mod marks;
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
            TextLayout::no_wrap(),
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
    top: f32,
    guided: bool,
    collapsed: bool,
    surface: Surface,
    revision: usize,
}
impl Layout {
    fn bounds(self) -> Vec2 {
        if self.collapsed {
            return Vec2::new(self.size.x.min(580.), 50.);
        }
        let available = if self.guided && self.size.x >= 1170. {
            self.size.x - 386.
        } else {
            (self.size.x - 18.).min((self.size.x * 0.88).max(820.))
        };
        Vec2::new(available, self.size.y - self.top - 8.).clamp(Vec2::ONE, Vec2::new(1040., 610.))
    }
    fn origin(self, position: Option<Vec2>) -> Vec2 {
        let free = (self.size - self.bounds()).max(Vec2::ZERO);
        let min = Vec2::new(0., self.top.min(free.y));
        let center = Vec2::new(
            if self.guided && self.size.x >= 1170. {
                8.
            } else {
                free.x * 0.5
            },
            (free.y + min.y) * 0.5,
        );
        position.unwrap_or(center).clamp(min, free)
    }
    fn report_width(self) -> f32 {
        (self.bounds().x * 0.34).max(265.)
    }
    fn stacked(self) -> bool {
        self.bounds().x < 730.
    }
    fn tight(self) -> bool {
        self.bounds().y < 580. || self.bounds().x < 880.
    }
}

#[derive(Component, Clone, Copy)]
pub(super) enum Pane {
    Title,
    Grid,
    Quote,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Stamp {
    revision: u64,
    focus: Option<TemplateSlotId>,
    expanded: Option<TemplateSlotId>,
    target: Option<usize>,
    support: bool,
    popup: bool,
    column: bool,
    headquarters: bool,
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
            popup: ed.popup,
            column: ed.column,
            headquarters: ed.headquarters,
            report: ed.report,
            compare: ed.compare,
        }
    }
}
impl Pane {
    fn changed(self, a: Stamp, b: Stamp) -> bool {
        match self {
            Self::Title => true,
            Self::Grid => {
                a != Stamp {
                    report: a.report,
                    compare: a.compare,
                    ..b
                }
            }
            Self::Quote => a != b,
        }
    }
}

struct View<'a> {
    ui: &'a Designer,
    t: &'a OperationalUiTheme,
    layout: Layout,
    side: &'static str,
    faction: ech_sim::FactionId,
    baseline: Option<&'a ech_sim::FormationTemplate>,
    marks: &'a marks::Marks,
}
impl View<'_> {
    fn content(&self, p: &mut ChildSpawnerCommands, pane: Pane) {
        let ed = &self.ui.editor;
        match pane {
            Pane::Title => title(p, self.t, self.ui, self.side),
            Pane::Grid => grid::composition(p, self),
            Pane::Quote if ed.popup => choices::show(p, self),
            Pane::Quote => report::show(p, self),
        }
    }
    fn pane(&self, p: &mut ChildSpawnerCommands, pane: Pane) {
        let scroll = !matches!(pane, Pane::Title);
        let right = matches!(pane, Pane::Quote);
        let mut item = p.spawn((
            pane,
            Node {
                flex_grow: if scroll && !right { 1. } else { 0. },
                min_height: px(0),
                min_width: px(0),
                flex_basis: if scroll && !right { px(0) } else { Val::Auto },
                width: if right && self.layout.stacked() {
                    percent(100.)
                } else if right {
                    px(self.layout.report_width())
                } else {
                    Val::Auto
                },
                overflow: if scroll {
                    Overflow::scroll_y()
                } else {
                    Overflow::clip()
                },
                padding: UiRect::all(px(if right { 8. } else { 0. })),
                ..column(if self.layout.tight() { 4. } else { 6. })
            },
        ));
        if scroll {
            item.insert((Scroller, ScrollPosition::default()));
        }
        if right {
            item.insert(BackgroundColor(self.t.panel_background));
        }
        item.with_children(|p| self.content(p, pane));
    }
    fn popup(&self, p: &mut ChildSpawnerCommands) {
        self.pane(p, Pane::Title);
        if self.layout.collapsed {
            return;
        }
        let stacked = self.layout.stacked();
        p.spawn(Node {
            flex_grow: 1.,
            flex_basis: px(0),
            min_height: px(0),
            column_gap: px(8.),
            row_gap: px(5.),
            flex_direction: if stacked {
                FlexDirection::Column
            } else {
                FlexDirection::Row
            },
            ..default()
        })
        .with_children(|p| {
            self.pane(p, Pane::Grid);
            if stacked {
                p.spawn(Node {
                    height: percent(47.),
                    flex_direction: FlexDirection::Row,
                    ..default()
                })
                .with_children(|p| self.pane(p, Pane::Quote));
            } else {
                self.pane(p, Pane::Quote);
            }
        });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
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
    mut panes: Query<(Entity, &Pane, Option<&mut ScrollPosition>)>,
    mut marks: Local<marks::Marks>,
    images: Option<ResMut<Assets<Image>>>,
) {
    if ui.owner.is_none() && !ui.redraw {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let size = UiScaleContext::from_window(window, scale.0).logical_size();
    let library = sim.state().templates();
    let layout = Layout {
        guided: guide.is_some(),
        collapsed: ui.editor.collapsed,
        size,
        top: if guide.is_some() && size.x < 1170. && !ui.editor.collapsed {
            (ui.strip_height + 6.).max(168.)
        } else {
            ui.strip_height + 6.
        },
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
    let Some(country) = sim.state().country(owner) else {
        return;
    };
    let side = match country.faction {
        ech_sim::FactionId::SideA => "COUNTRY A",
        ech_sim::FactionId::SideB => "COUNTRY B",
    };
    if layout.surface == Surface::Editor
        && let Some(mut images) = images
    {
        marks.prepare(&mut images);
    }
    let view = View {
        ui: &ui,
        t: &theme,
        layout,
        side,
        faction: country.faction,
        marks: &marks,
        baseline: ui
            .editor
            .compare
            .and_then(|key| library.get(key))
            .filter(|v| v.owner == owner),
    };
    if layout == before && layout.surface == Surface::Editor && !panes.is_empty() {
        for (entity, &pane, scroll) in &mut panes {
            if pane.changed(old, stamp) {
                if matches!(pane, Pane::Quote)
                    && let Some(mut pos) = scroll
                {
                    pos.y = 0.;
                }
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
    let mut root = commands.spawn((Dialog, GlobalZIndex(95)));
    match layout.surface {
        Surface::Editor => {
            let pos = layout.origin(ui.editor.position);
            let bounds = layout.bounds();
            root.insert((
                Name::new("Formation designer"),
                Panel,
                UiPointerSurface,
                FocusPolicy::Block,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(pos.x),
                    top: px(pos.y),
                    width: px(bounds.x),
                    height: px(bounds.y),
                    padding: UiRect::all(px(8.)),
                    row_gap: px(5.),
                    overflow: Overflow::clip(),
                    ..panel()
                },
                BackgroundColor(GRAPHITE),
                BorderColor::all(theme.accent),
            ))
            .with_children(|p| view.popup(p));
        }
        Surface::Library => {
            root.insert((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: px(0),
                    height: px(0),
                    ..default()
                },
                FocusPolicy::Pass,
            ))
            .with_children(|p| {
                super::library::draw(p, &theme, &ui, library, owner, side, size, layout.guided)
            });
        }
        Surface::Discard => {
            root.insert((
                Panel,
                UiPointerSurface,
                FocusPolicy::Block,
                Node {
                    position_type: PositionType::Absolute,
                    left: px((size.x - 350.).max(0.) * 0.5),
                    top: px((size.y - 140.).max(0.) * 0.5),
                    width: px(350.),
                    ..panel()
                },
                BackgroundColor(NAVY),
                BorderColor::all(theme.warning),
            ))
            .with_children(|p| {
                text(p, "Discard unsaved changes?", 18., 650, theme.warning);
                text(
                    p,
                    "Saved versions stay in the library.",
                    14.,
                    450,
                    theme.secondary,
                );
                p.spawn(row(8.)).with_children(|p| {
                    button(p, &theme, Action::Keep, "Keep editing", Tone::Primary, true);
                    button(
                        p,
                        &theme,
                        Action::Discard,
                        "Discard draft",
                        Tone::Danger,
                        true,
                    );
                });
            });
        }
        Surface::Closed => {}
    }
}

/// Capture the origin once. Continue following the pointer beyond the title,
/// even when travelling faster than a single frame of retained layout.
#[allow(clippy::too_many_arguments)]
pub(super) fn drag(
    mut ui: ResMut<Designer>,
    mut capture: ResMut<UiInputCapture>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut anchor: Local<Option<(Entity, Vec2)>>,
    handles: Query<(&Action, &Interaction), Changed<Interaction>>,
    mut roots: Query<(Entity, &mut Node), With<Dialog>>,
) {
    let Some(mouse) = mouse else { return };
    let Ok((id, mut node)) = roots.single_mut() else {
        *anchor = None;
        return;
    };
    if anchor.is_some() {
        capture.capture_pointer();
    }
    if !mouse.pressed(MouseButton::Left)
        || !ui.open()
        || ui.editor.draft.is_none()
        || ui.discard.is_some()
    {
        *anchor = None;
        return;
    }
    let Ok(w) = windows.single() else { return };
    let screen = UiScaleContext::from_window(w, scale.0);
    let Some(cursor) = w.cursor_position().and_then(|v| screen.screen_to_ui(v)) else {
        return;
    };
    let (Val::Px(x), Val::Px(y), Val::Px(width), Val::Px(height)) =
        (node.left, node.top, node.width, node.height)
    else {
        return;
    };
    if mouse.just_pressed(MouseButton::Left)
        && handles
            .iter()
            .any(|(a, i)| *a == Action::Drag && *i == Interaction::Pressed)
    {
        *anchor = Some((id, cursor - Vec2::new(x, y)));
    }
    let Some((active, offset)) = *anchor else {
        return;
    };
    if id != active {
        *anchor = None;
        return;
    }
    capture.capture_pointer();
    let free = (screen.logical_size() - Vec2::new(width, height)).max(Vec2::ZERO);
    let position = (cursor - offset).clamp(Vec2::new(0., (ui.strip_height + 6.).min(free.y)), free);
    if position != Vec2::new(x, y) {
        node.left = px(position.x);
        node.top = px(position.y);
        ui.editor.position = Some(position);
    }
}

fn title(p: &mut ChildSpawnerCommands, t: &OperationalUiTheme, ui: &Designer, side: &str) {
    let ed = &ui.editor;
    let Some(draft) = &ed.draft else { return };
    p.spawn(row(5.)).with_children(|p| {
        control(
            p,
            t,
            Action::Drag,
            format!("=   Formation designer     /     {side}     ·     Drag to move"),
            Tone::Normal,
            true,
            Node {
                flex_grow: 1.,
                justify_content: JustifyContent::FlexStart,
                overflow: Overflow::clip(),
                flex_basis: px(200.),
                ..Tone::Normal.button()
            },
        );
        button(
            p,
            t,
            Action::Collapse,
            if ed.collapsed { "Restore" } else { "Roll up" },
            Tone::Normal,
            true,
        );
        button(p, t, Action::Library, "Library", Tone::Normal, true);
        button(p, t, Action::Close, "Close  Esc", Tone::Normal, true);
    });
    if ed.collapsed {
        return;
    }
    p.spawn(row(5.)).with_children(|p| {
        let status = ed.base.map_or_else(
            || "DRAFT".to_owned(),
            |k| format!("#{}  v{}", k.id.0, k.version),
        );
        text(p, status, 13., 680, t.accent);
        let name = match &ed.renaming {
            Some(name) if ui.select_name => format!("[ {name} ]   Type to replace"),
            Some(name) => format!("{name}|   Enter to finish"),
            None if ed.legacy => draft.name.clone(),
            None => format!("{}    ·    Rename", draft.name),
        };
        let tone = active(ed.renaming.is_some());
        control(
            p,
            t,
            Action::Rename,
            name,
            tone,
            !ed.legacy,
            Node {
                flex_grow: 1.,
                flex_basis: px(95.),
                min_width: px(0),
                overflow: Overflow::clip(),
                justify_content: JustifyContent::FlexStart,
                ..tone.button()
            },
        );
        if let Some(s) = &ed.summary {
            text(
                p,
                format!(
                    "{} Bn   /   {} personnel",
                    s.battalions,
                    s.personnel.total()
                ),
                14.,
                650,
                IVORY,
            );
        }
        if !ed.legacy {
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
                if ed.converting {
                    "Save V2"
                } else {
                    "Save template"
                },
                Tone::Primary,
                (ed.changed || ed.renaming.is_some())
                    && (ed.invalid.is_none()
                        || ed.renaming.is_some()
                            && ed.invalid == Some(ech_sim::TemplateError::InvalidName)),
            );
        }
    });
    let (message, color) = if !ui.message.is_empty() {
        (
            ui.message.clone(),
            if ui.message.starts_with("Saved") {
                t.ready
            } else {
                t.critical
            },
        )
    } else if ed.legacy {
        (
            "Legacy V1    /    Read only. Review before converting.".into(),
            t.warning,
        )
    } else if let Some(error) = ed.invalid {
        (format!("Cannot save    /    {error}"), t.critical)
    } else if ed.converting {
        ("Review V2 changes against the original before saving. The legacy revision is preserved.".into(),t.warning)
    } else if ed.changed && ed.summary.as_ref().is_some_and(|s| !s.warnings.is_empty()) {
        (
            "Unsaved    /    Review advisories in the full design. Saving is allowed.".into(),
            t.warning,
        )
    } else if ed.changed {
        (
            "Unsaved changes    /    Projected full strength. No deployed units will change."
                .into(),
            t.secondary,
        )
    } else {
        (
            "Saved in this game    /    Edits create a new version.".into(),
            t.ready,
        )
    };
    p.spawn(row(5.)).with_children(|p| {
        text(p, message, 13., 520, color);
        space(p);
        text(p, "Scroll grid or details", 12., 530, t.muted);
    });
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

/// Find an enabled guide target. A false result means it is unavailable or
/// the next layout pass must publish the requested scroll before interaction.
pub(crate) fn reveal(world: &mut World, action: Action) -> bool {
    let Some(target) = super::button(world, action) else {
        return false;
    };
    let Ok(window) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
    else {
        return false;
    };
    let viewport = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    let (Some(button), Some(transform)) = (
        world.get::<ComputedNode>(target),
        world.get::<UiGlobalTransform>(target),
    ) else {
        return false;
    };
    if crate::ui_clipping::fully_visible(
        button,
        transform,
        world.get::<CalculatedClip>(target),
        viewport,
    ) {
        return true;
    }
    // Use the unclipped button centre even if the inherited clip has no
    // visible area. Only the owning scroll face may move.
    let Some(bounds) = crate::ui_clipping::visible_bounds(button, transform, None) else {
        return false;
    };
    let mut panel = target;
    while let Some(parent) = world.get::<ChildOf>(panel) {
        panel = parent.parent();
        if world.get::<Scroller>(panel).is_none() {
            continue;
        }
        let (Some(node), Some(transform)) = (
            world.get::<ComputedNode>(panel),
            world.get::<UiGlobalTransform>(panel),
        ) else {
            return false;
        };
        let Some(area) =
            crate::ui_clipping::visible_bounds(node, transform, world.get::<CalculatedClip>(panel))
        else {
            return false;
        };
        // Computed layout uses physical pixels, ScrollPosition uses logical
        // units. Start from the offset actually rendered, including clamping.
        let max = (node.content_size().y - node.size().y).max(0.);
        let y = (node.scroll_position.y + bounds.center().y - area.center().y).clamp(0., max)
            * node.inverse_scale_factor();
        if let Some(mut offset) = world.get_mut::<ScrollPosition>(panel) {
            offset.y = y;
        }
        break;
    }
    false
}
