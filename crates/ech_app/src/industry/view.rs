//! Bounded national reports. This paused workspace redraws only after an edit,
//! navigation, a guide state change or a resize.
use super::*;
use crate::ui_theme::{GRAPHITE, UiScaleContext, widgets};
use bevy::{input::mouse::AccumulatedMouseScroll, ui::FocusPolicy, window::PrimaryWindow};
use ech_sim::{GameState, NationalIndustry, ProductionLine, ProductionReport};

#[derive(Component)]
pub(super) struct Dialog;

#[derive(Component)]
pub(super) struct Backdrop;

#[derive(Component, Copy, Clone)]
pub(super) enum Tone {
    Normal,
    Highlight,
    Primary,
    Danger,
}
impl Tone {
    pub(super) fn color(self, t: &OperationalUiTheme, i: Interaction, enabled: bool) -> Color {
        match self {
            Self::Primary => t.primary(i, enabled),
            Self::Danger if enabled && i == Interaction::Hovered => crate::ui_theme::RED,
            _ => t.button_color(i, enabled, matches!(self, Self::Highlight)),
        }
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.,
        min_width: px(0.),
        row_gap: px(gap),
        ..default()
    }
}

fn row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        flex_wrap: FlexWrap::Wrap,
        flex_shrink: 0.,
        column_gap: px(gap),
        row_gap: px(gap),
        ..default()
    }
}

fn text(p: &mut ChildSpawnerCommands, value: impl Into<String>, size: f32, colour: Color) {
    p.spawn((
        Text::new(value),
        widgets::label(size, if size >= 15. { 640 } else { 510 }),
        TextColor(colour),
        Node {
            max_width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
        FocusPolicy::Pass,
    ));
}

fn control(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    action: Action,
    title: &str,
    tone: Tone,
    enabled: bool,
) {
    let color = match tone {
        _ if !enabled => t.disabled_tint,
        Tone::Primary => GRAPHITE,
        Tone::Danger => t.critical,
        Tone::Highlight => t.focus,
        _ => t.text,
    };
    p.spawn((
        Button,
        ModalControl,
        action,
        tone,
        UiButtonEnabled(enabled),
        Node {
            min_width: px(32.),
            min_height: px(32.),
            padding: UiRect::axes(px(10.), px(5.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(tone.color(t, Interaction::None, enabled)),
    ))
    .with_children(|p| text(p, title, 14., color));
}

fn space(p: &mut ChildSpawnerCommands) {
    p.spawn(Node {
        flex_grow: 1.,
        ..default()
    });
}

fn band(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    body: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn((
        Node {
            padding: UiRect::all(px(12.)),
            ..column(8.)
        },
        BackgroundColor(t.title_background),
    ))
    .with_children(body);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    mut commands: Commands,
    mut ui: ResMut<Industry>,
    sim: Res<SimulationResource>,
    t: Res<OperationalUiTheme>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    guide: Option<Res<crate::session::guided::Guide>>,
    mut last: Local<(Vec2, bool)>,
    dialogs: Query<(Entity, &ScrollPosition), With<Dialog>>,
    backdrop: Query<Entity, With<Backdrop>>,
) {
    if !ui.redraw && !ui.open() {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let size = UiScaleContext::from_window(window, scale.0).logical_size();
    let guided = guide.is_some();
    if !ui.redraw && *last == (size, guided) {
        return;
    }
    *last = (size, guided);
    ui.redraw = false;
    let mut scroll = ScrollPosition::default();
    for (id, previous) in &dialogs {
        if !ui.reset_scroll {
            scroll = previous.clone();
        }
        commands.entity(id).despawn();
    }
    for id in &backdrop {
        commands.entity(id).despawn();
    }
    ui.reset_scroll = false;
    let Some(owner) = ui.owner.filter(|&id| Some(id) == sim.strategic_country()) else {
        return;
    };
    let state = sim.state();
    let country = state.country(owner).map_or("", |c| c.name.as_str());
    // Keep the guide clear of the entire scroll surface, including on narrow windows.
    let side = guided && size.x >= 915.;
    let inset = if side { 364. } else { 0. };
    let width = size.x - inset;
    let gutter = ((width - 1090.) * 0.5).max(10.);
    if guided {
        commands.spawn((
            Backdrop,
            UiPointerSurface,
            GlobalZIndex(94),
            FocusPolicy::Block,
            BackgroundColor(GRAPHITE),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
        ));
    }
    let mut dialog = commands.spawn((
        Name::new("Equipment and production"),
        Dialog,
        UiPointerSurface,
        GlobalZIndex(95),
        FocusPolicy::Block,
        BackgroundColor(GRAPHITE),
        scroll,
        Node {
            position_type: PositionType::Absolute,
            left: px(0.),
            right: px(inset),
            top: px(if guided && !side { 170. } else { 0. }),
            bottom: px(0.),
            padding: UiRect {
                left: px(gutter),
                right: px(gutter),
                top: px(12.),
                bottom: px(28.),
            },
            overflow: Overflow::scroll_y(),
            ..column(10.)
        },
    ));
    dialog.with_children(|p| {
        p.spawn(row(10.)).with_children(|p| {
            text(p, format!("{country}   /   Production"), 21., t.text);
            space(p);
            text(p, "TIME PAUSED", 12., t.accent);
            control(p, &t, Action::Close, "Close   Esc", Tone::Normal, true);
        });
        content(p, &t, state, owner, width, &ui);
    });
}

fn content(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    state: &GameState,
    owner: CountryId,
    width: f32,
    ui: &Industry,
) {
    let production = state
        .equipment_production(owner)
        .zip(state.production_report(owner));
    p.spawn(row(6.)).with_children(|p| {
        let tabs = [
            (Action::Lines, "Production lines", Page::Lines),
            (Action::Stockpiles, "Stockpiles", Page::Stockpiles),
        ];
        for (action, title, page) in tabs {
            let tone = if ui.page == page {
                Tone::Highlight
            } else {
                Tone::Normal
            };
            control(p, t, action, title, tone, true);
        }
        if production.is_some() {
            control(p, t, Action::New, "+ New line", Tone::Primary, true);
        }
        if !ui.message.is_empty() {
            text(p, &ui.message, 14., t.warning);
        }
    });
    let Some((industry, report)) = production else {
        text(
            p,
            "No industrial capacity in this scenario. National equipment holdings are shown below.",
            14.,
            t.secondary,
        );
        stockpiles(p, t, state, owner, width);
        return;
    };
    match ui.page {
        Page::Lines => {
            summary(p, t, report, industry);
            if let Some(review) = industry.review {
                let model = review
                    .focus
                    .and_then(|m| m.family())
                    .map_or("No change requested", EquipmentFamily::label);
                let change = match review.order {
                    _ if !review.accepted && (review.order.is_some() || review.released_supply) => {
                        "Order rejected"
                    }
                    _ if review.released_supply => "Released a supply factory",
                    Some(ProductionOrder::Create { .. }) => "Started a line",
                    Some(ProductionOrder::SetFactories { .. }) => "Assigned a factory",
                    Some(ProductionOrder::Switch { .. }) => "Switched a line",
                    _ => "Kept existing lines",
                };
                let evidence = format!(
                    "Last AI review   /   tick {}   ·   {model}   ·   {} missing   ·   {} in stock   ·   {} losses   /   {change}",
                    review.tick, review.missing, review.stockpile, review.losses
                );
                text(p, evidence, 14., t.accent);
            }
            if industry.lines.is_empty() {
                band(p, t, |p| {
                    text(p, "No equipment lines", 18., t.text);
                    text(
                        p,
                        "Choose New line and select a model. Release a supply factory if all factories are occupied. Assign it to the new line, close this panel and resume time.",
                        15.,
                        t.secondary,
                    );
                });
            }
            for (&id, line) in &industry.lines {
                if let Some(family) = line.model.family() {
                    line_card(
                        p,
                        t,
                        id,
                        line,
                        family,
                        report,
                        state.equipment_totals(owner, family),
                    );
                }
            }
            text(
                p,
                "Steel goes to higher priorities first, then lower line numbers. Efficiency grows each funded hour. Completed items enter the national stockpile.",
                14.,
                t.muted,
            );
        }
        Page::Stockpiles => stockpiles(p, t, state, owner, width),
        Page::Catalogue(line) => catalogue(p, t, state, owner, industry, line, width),
        Page::Retire(id) => {
            if let Some(line) = industry.lines.get(&id) {
                band(p, t, |p| {
                    text(p, format!("Close line {}?", id.value()), 19., t.warning);
                    let cost = format!(
                        "Release {} factories and discard {} work points. Completed equipment stays in stock or in the field.",
                        line.factories, line.progress
                    );
                    text(p, cost, 15., t.text);
                    p.spawn(row(8.)).with_children(|p| {
                        control(p, t, Action::Lines, "Keep line", Tone::Normal, true);
                        control(p, t, Action::Confirm(id), "Close line", Tone::Danger, true);
                    });
                });
            }
        }
    }
}

fn summary(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    report: ProductionReport,
    industry: &NationalIndustry,
) {
    let steel: u64 = industry
        .lines
        .values()
        .filter_map(|line| {
            Some(u64::from(line.factories) * u64::from(line.model.family()?.steel_per_factory()))
        })
        .sum();
    band(p, t, |p| {
        p.spawn(row(9.)).with_children(|p| {
            text(
                p,
                format!("{} military factories", report.capacity),
                17.,
                t.text,
            );
            text(
                p,
                format!("{} idle", report.unassigned()),
                16.,
                if report.unassigned() > 0 {
                    t.warning
                } else {
                    t.muted
                },
            );
            text(
                p,
                format!("{} equipment", report.equipment_assigned),
                15.,
                t.secondary,
            );
            space(p);
            text(p, format!("{} supply", report.assigned), 15., t.secondary);
            control(
                p,
                t,
                Action::Supply(false),
                "Release 1",
                Tone::Normal,
                report.assigned > 0,
            );
            control(
                p,
                t,
                Action::Supply(true),
                "Assign 1",
                Tone::Normal,
                report.unassigned() > 0,
            );
        });
        p.spawn(row(12.)).with_children(|p| {
            text(
                p,
                format!("Steel   {}", industry.steel),
                17.,
                if steel > industry.steel {
                    t.critical
                } else {
                    t.ready
                },
            );
            text(
                p,
                format!(
                    "+{} / day    ·    {steel} required / hour    ·    {} used",
                    industry.daily_steel, industry.consumed_steel
                ),
                14.,
                t.secondary,
            );
            if steel > industry.steel {
                text(p, "Steel shortage", 15., t.critical);
            }
            space(p);
            text(
                p,
                format!("Supply   {} / day", report.daily_output()),
                14.,
                t.secondary,
            );
        });
    });
}

fn metric(p: &mut ChildSpawnerCommands, title: String, fraction: f32, colour: Color) {
    p.spawn(Node {
        flex_grow: 1.,
        flex_basis: px(168.),
        ..column(5.)
    })
    .with_children(|p| {
        text(p, title, 14., colour);
        let fill = widgets::meter(p, colour, percent(100.));
        p.commands().entity(fill).insert(Node {
            height: percent(100.),
            width: percent(fraction.clamp(0., 1.) * 100.),
            ..default()
        });
    });
}

fn line_card(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    id: ProductionLineId,
    line: &ProductionLine,
    f: EquipmentFamily,
    report: ProductionReport,
    total: ech_sim::EquipmentTotals,
) {
    band(p, t, |p| {
        p.spawn(row(9.)).with_children(|p| {
            text(p, format!("{:02}", id.value()), 16., t.accent);
            text(p, f.label(), 19., t.text);
            text(p, format!("{} in stock", total.stockpile), 14., t.secondary);
            if total.missing() > 0 {
                text(p, format!("{} missing", total.missing()), 14., t.warning);
            }
            space(p);
            control(p, t, Action::Switch(id), "Switch", Tone::Normal, true);
            control(p, t, Action::Retire(id), "Close line", Tone::Danger, true);
        });
        p.spawn(row(7.)).with_children(|p| {
            text(p, format!("Factories   {}", line.factories), 15., t.text);
            control(
                p,
                t,
                Action::Factory(id, false),
                "−",
                Tone::Normal,
                line.factories > 0,
            );
            control(
                p,
                t,
                Action::Factory(id, true),
                "+",
                Tone::Primary,
                report.unassigned() > 0,
            );
            text(
                p,
                format!("   Steel priority   {}", line.priority),
                15.,
                t.secondary,
            );
            control(
                p,
                t,
                Action::Priority(id, false),
                "−",
                Tone::Normal,
                line.priority > 0,
            );
            control(
                p,
                t,
                Action::Priority(id, true),
                "+",
                Tone::Normal,
                line.priority < 9,
            );
            space(p);
            text(
                p,
                format!(
                    "{} last hour    ·    {} completed",
                    line.last_output, line.completed
                ),
                15.,
                t.ready,
            );
        });
        p.spawn(row(15.)).with_children(|p| {
            metric(
                p,
                format!("Efficiency   {}%", line.efficiency),
                line.efficiency as f32 / 100.,
                t.strength,
            );
            metric(
                p,
                format!(
                    "Next item   {} / {} work",
                    line.progress,
                    f.production_cost()
                ),
                line.progress as f32 / f.production_cost() as f32,
                t.organisation,
            );
            text(
                p,
                format!("{} steel / factory-hour", f.steel_per_factory()),
                14.,
                t.muted,
            );
        });
        if line.shortage > 0 {
            text(
                p,
                format!(
                    "Steel shortage last hour   ·   {} unfunded factory-hours",
                    line.shortage
                ),
                14.,
                t.critical,
            );
        } else if line.factories == 0 {
            text(
                p,
                "Idle line   ·   Assign a factory with + to begin.",
                14.,
                t.warning,
            );
        }
    });
}

fn catalogue(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    state: &GameState,
    owner: CountryId,
    industry: &NationalIndustry,
    switch: Option<ProductionLineId>,
    width: f32,
) {
    let current = switch.and_then(|id| industry.lines.get(&id));
    if let Some((id, line)) = switch.zip(current) {
        text(
            p,
            format!(
                "Switch line {}   /   Efficiency {}% to {}%   ·   discard {} work points",
                id.value(),
                line.efficiency,
                line.switch_efficiency(),
                line.progress
            ),
            17.,
            t.warning,
        );
        text(
            p,
            "Choose a model to confirm, or return to Production lines to cancel. Factories and priority remain assigned.",
            14.,
            t.secondary,
        );
    } else {
        text(
            p,
            "Choose a model to create a line with no factories assigned.",
            16.,
            t.secondary,
        );
    }
    let columns = if width < 500. {
        1
    } else if width < 740. {
        2
    } else if width < 1000. {
        3
    } else {
        4
    };
    p.spawn(row(6.)).with_children(|p| {
        for family in EquipmentFamily::ALL {
            let model = family.model();
            let total = state.equipment_totals(owner, family);
            let active = current.is_some_and(|line| line.model == model);
            let action = switch.map_or(Action::Create(model), |id| Action::Change(id, model));
            let tone = Tone::Normal;
            p.spawn((
                Button,
                action,
                ModalControl,
                tone,
                UiButtonEnabled(!active),
                Node {
                    width: percent(100. / columns as f32 - 1.8),
                    padding: UiRect::all(px(9.)),
                    ..column(3.)
                },
                BackgroundColor(tone.color(t, Interaction::None, !active)),
            ))
            .with_children(|p| {
                text(
                    p,
                    family.label(),
                    15.,
                    if active { t.disabled_tint } else { t.text },
                );
                text(
                    p,
                    format!(
                        "{} work   ·   {} steel / factory-hour",
                        family.production_cost(),
                        family.steel_per_factory()
                    ),
                    13.,
                    t.secondary,
                );
                text(
                    p,
                    format!(
                        "{} missing   ·   {} in stock",
                        total.missing(),
                        total.stockpile
                    ),
                    13.,
                    if total.missing() > 0 {
                        t.warning
                    } else {
                        t.ready
                    },
                );
            });
        }
    });
}

fn stockpiles(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    state: &GameState,
    owner: CountryId,
    width: f32,
) {
    text(
        p,
        "Missing compares authorised with held. Offline items are held but unavailable. Unissued stock is separate.",
        14.,
        t.secondary,
    );
    let narrow = width < 895.;
    let mut families = EquipmentFamily::ALL;
    families.sort_by_key(|&f| std::cmp::Reverse(state.equipment_totals(owner, f).missing()));
    p.spawn(column(2.)).with_children(|p| {
        if !narrow {
            p.spawn(row(0.)).with_children(|p| {
                let labels = ["Equipment", "Stock", "Missing", "Authorised",
                    "Held", "Operational", "Offline", "Made", "Lost"];
                for (i, title) in labels.into_iter().enumerate() {
                    cell(p, i, title.to_owned(), t.accent);
                }
            });
        }
        for (i, family) in families.into_iter().enumerate() {
            let v = state.equipment_totals(owner, family);
            let shade = if i % 2 == 0 {t.row_alternate} else {t.title_background};
            let mut record = p.spawn((
                Node {padding: UiRect::vertical(px(6.)), ..row(0.)},
                BackgroundColor(shade)
            ));
            record.with_children(|p| {
                if narrow {
                    let value = format!(
                        "{}   /   {} in stock   ·   {} missing\n{} authorised   ·   {} held   ·   {} operational\n{} offline   ·   {} made   ·   {} lost",
                        family.label(), v.stockpile, v.missing(), v.authorised, v.held,
                        v.operational, v.damaged(), v.produced, v.lost
                    );
                    text(p, value, 14., if v.missing() > 0 {t.warning} else {t.text});
                } else {
                    cell(p, 0, family.label().to_owned(), t.text);
                    let counts = [v.stockpile, v.missing(), v.authorised, v.held,
                        v.operational, v.damaged(), v.produced, v.lost];
                    for (i,n) in counts.into_iter().enumerate() {
                        let colour = match i {
                            0 => t.ready,
                            1 | 5 if n > 0 => t.warning,
                            _ => t.secondary
                        };
                        cell(p, i+1, n.to_string(), colour);
                    }
                }
            });
        }
    });
}

fn cell(p: &mut ChildSpawnerCommands, index: usize, value: String, colour: Color) {
    p.spawn(Node {
        width: percent(if index == 0 { 22. } else { 9.7 }),
        padding: UiRect::horizontal(px(4.)),
        ..default()
    })
    .with_children(|p| text(p, value, 13., colour));
}

pub(super) fn scroll(
    wheel: Option<Res<AccumulatedMouseScroll>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<Dialog>>,
) {
    let Ok((node, transform, mut position)) = panels.single_mut() else {
        return;
    };
    let height = node.size().y * node.inverse_scale_factor();
    let max = (node.content_size().y * node.inverse_scale_factor() - height).max(0.);
    let mut delta = 0.;
    if let Some(point) = windows
        .single()
        .ok()
        .and_then(Window::physical_cursor_position)
        && crate::ui_theme::ui_node_contains_point(node, transform, None, point)
    {
        delta = wheel.map_or(0., |w| -w.delta.y * 36.);
    }
    if keys.just_pressed(KeyCode::PageDown) {
        delta += height * 0.8;
    }
    if keys.just_pressed(KeyCode::PageUp) {
        delta -= height * 0.8;
    }
    if delta != 0. {
        position.y = (position.y + delta).clamp(0., max);
    }
}
