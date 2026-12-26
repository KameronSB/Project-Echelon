//! The strategic strip and map remain visible during the temporary pause.
//! Navigation changes the visible subtree. Allocation edits rebind retained
//! controls in place. The line list mounts the viewport plus an overscan band.
use super::*;
pub(super) use crate::ui_theme::widgets::Tone;
use crate::ui_theme::{
    GRAPHITE, UiScaleContext,
    widgets::{self, column, row},
};
use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    ui::FocusPolicy,
    window::PrimaryWindow,
};
use ech_sim::{GameState, ProductionLine, ProductionReport};

const STRIDE: f32 = 196.;
const INSET: f32 = 8.;

#[derive(Component)]
pub(super) struct Dialog;
#[derive(Component)]
pub(super) struct Body;
#[derive(Component)]
pub(super) struct ScrollControl;

#[derive(Component)]
pub(super) enum Readout {
    Feedback,
    Factories,
    Steel,
    Supply,
    Output(ProductionLineId),
}

pub(super) fn compact(value: u64) -> String {
    for (scale, suffix) in [
        (1_000_000_000_000_000_000, "E"),
        (1_000_000_000_000_000, "P"),
        (1_000_000_000_000, "T"),
        (1_000_000_000, "B"),
        (1_000_000, "M"),
        (1_000, "k"),
    ] {
        if value >= scale {
            let n = value as f64 / scale as f64;
            return if n < 10. {
                format!("{n:.1}{suffix}")
            } else {
                format!("{n:.0}{suffix}")
            };
        }
    }
    value.to_string()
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

fn readout(p: &mut ChildSpawnerCommands, key: Readout, size: f32) {
    p.spawn((
        key,
        Text::new(""),
        widgets::label(size, 560),
        TextColor::default(),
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
    let mut button = p.spawn((
        Button,
        ModalControl,
        action,
        tone,
        UiButtonEnabled(enabled),
        Node {
            min_width: px(28.),
            ..tone.button()
        },
        BorderColor::all(t.accent),
        BackgroundColor(tone.color(t, Interaction::None, enabled)),
    ));
    if matches!(action, Action::Scroll(_)) {
        button.insert(ScrollControl);
    }
    button.with_children(|p| text(p, title, 14., tone.ink(t, enabled)));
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
            padding: UiRect::axes(px(INSET), px(5.)),
            ..column(2.)
        },
        BackgroundColor(t.title_background),
    ))
    .with_children(body);
}

pub(super) fn bounds(size: Vec2, strip: f32) -> Rect {
    let width = (size.x * 0.34)
        .clamp(398., 840.)
        .min((size.x - INSET * 2.).max(1.));
    let top = strip + 6.;
    Rect::new(INSET, top, INSET + width, (size.y - INSET).max(top + 1.))
}

fn first_index(y: f32) -> usize {
    // Overscan covers the national summary and the fixed supply row.
    ((y / STRIDE) as usize).saturating_sub(2)
}

pub(super) fn visible(y: f32, height: f32, count: usize) -> std::ops::Range<usize> {
    let first = first_index(y).min(count);
    first..(((y + height) / STRIDE).ceil() as usize + 1).min(count)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    mut commands: Commands,
    mut ui: ResMut<Industry>,
    sim: Res<SimulationResource>,
    t: Res<OperationalUiTheme>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    hud: Option<Res<HudLayout>>,
    mut last: Local<Option<Rect>>,
    dialogs: Query<Entity, With<Dialog>>,
    body: Query<&ScrollPosition, With<Body>>,
) {
    if !ui.redraw && !ui.open() {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let size = UiScaleContext::from_window(window, scale.0).logical_size();
    let strip = hud
        .as_deref()
        .and_then(|h| h.rect(HudPanel::Strip))
        .map_or(0., |r| r.max.y);
    let dock = bounds(size, strip);
    if !ui.redraw && *last == Some(dock) {
        return;
    }
    *last = Some(dock);
    ui.redraw = false;
    for id in &dialogs {
        commands.entity(id).despawn();
    }
    let Some(owner) = ui.owner.filter(|&id| Some(id) == sim.strategic_country()) else {
        return;
    };
    let state = sim.state();
    let production = state
        .equipment_production(owner)
        .zip(state.production_report(owner));
    let mut lines = production
        .map(|(book, _)| {
            book.lines
                .iter()
                .map(|(&id, line)| (id, line))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    lines.sort_unstable_by_key(|(id, line)| (std::cmp::Reverse(line.priority), *id));
    let mut scroll = if ui.reset_scroll {
        ScrollPosition::default()
    } else {
        body.single().cloned().unwrap_or_default()
    };
    if let Some(id) = ui.reveal.take()
        && let Some(index) = lines.iter().position(|(key, _)| *key == id)
    {
        scroll.y = index as f32 * STRIDE;
    }
    ui.reset_scroll = false;
    ui.refresh = true;
    let can_add =
        production.is_some_and(|(book, _)| book.can_create_line()) && !sim.encounter_finished();
    let country = state.country(owner).map_or("", |c| c.name.as_str());
    let width = dock.width() - 2. * (INSET + 1.);
    let mut root = commands.spawn((
        Name::new("Production dock"),
        Dialog,
        UiPointerSurface,
        GlobalZIndex(95),
        FocusPolicy::Block,
        BackgroundColor(GRAPHITE),
        t.panel_border(),
        Node {
            position_type: PositionType::Absolute,
            left: px(dock.min.x),
            top: px(dock.min.y),
            width: px(dock.width()),
            // A short production book leaves the lower map visible. The
            // body, not the header or receipt, scrolls once the dock fills.
            max_height: px(dock.height()),
            padding: UiRect::all(px(INSET)),
            row_gap: px(5.),
            ..widgets::panel()
        },
    ));
    root.with_children(|p| {
        p.spawn(row(6.)).with_children(|p| {
            text(p, "Production", 18., t.text);
            text(p, country, 14., t.accent);
            space(p);
            text(p, "PAUSED", 12., t.secondary);
            control(p, &t, Action::Close, "Close", Tone::Normal, true);
        });
        p.spawn(row(4.)).with_children(|p| {
            for (action, label, page) in [
                (Action::Lines, "Lines", Page::Lines),
                (Action::Stockpiles, "Stockpiles", Page::Stockpiles),
            ] {
                control(
                    p,
                    &t,
                    action,
                    label,
                    if ui.page == page {
                        Tone::Active
                    } else {
                        Tone::Normal
                    },
                    true,
                );
            }
            if production.is_some() {
                control(p, &t, Action::New, "+ New line", Tone::Primary, can_add);
            }
            space(p);
            control(p, &t, Action::Scroll(false), "Up", Tone::Normal, false);
            control(p, &t, Action::Scroll(true), "Dn", Tone::Normal, false);
        });
        let y = scroll.y;
        p.spawn((
            Body,
            scroll,
            Node {
                overflow: Overflow::scroll_y(),
                min_height: px(0.),
                flex_shrink: 1.,
                ..column(6.)
            },
        ))
        .with_children(|p| {
            body_content(
                p,
                &t,
                state,
                owner,
                ui.page,
                &lines,
                y,
                dock.height(),
                width,
            );
        });
        readout(p, Readout::Feedback, 13.);
    });
}

#[allow(clippy::too_many_arguments)]
fn body_content(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    state: &GameState,
    owner: CountryId,
    page: Page,
    lines: &[(ProductionLineId, &ProductionLine)],
    y: f32,
    height: f32,
    width: f32,
) {
    let Some((book, report)) = state
        .equipment_production(owner)
        .zip(state.production_report(owner))
    else {
        text(
            p,
            "This scenario has no industrial capacity.",
            14.,
            t.secondary,
        );
        stockpiles(p, t, state, owner);
        return;
    };
    match page {
        Page::Lines => {
            summary(p, t, state, owner, report);
            if lines.is_empty() && book.can_create_line() {
                text(p, "Start an equipment line", 16., t.text);
                text(
                    p,
                    "Choose a model below or open New line for the full catalogue. Free a supply factory, then click the first factory on your new line.",
                    14.,
                    t.secondary,
                );
                choices(
                    p,
                    t,
                    state,
                    owner,
                    None,
                    &[
                        EquipmentFamily::InfantryEquipment,
                        EquipmentFamily::LightArtillery,
                        EquipmentFamily::Truck,
                        EquipmentFamily::LightTank,
                    ],
                    width,
                );
            } else {
                let range = visible(y, height, lines.len());
                p.spawn(column(0.)).with_children(|p| {
                    spacer(p, range.start);
                    for &(id, line) in lines.iter().skip(range.start).take(range.len()) {
                        if let Some(f) = line.model.family() {
                            line_card(p, t, id, line, f, report, state.equipment_totals(owner, f));
                        }
                    }
                    spacer(p, lines.len() - range.end);
                });
                text(
                    p,
                    "Daily rates assume current efficiency and full steel funding. Higher priority uses steel first. Ties go to the lower line number.",
                    13.,
                    t.secondary,
                );
            }
            if let Some(r) = book.review {
                let model = r
                    .focus
                    .and_then(|m| m.family())
                    .map_or("No model", EquipmentFamily::label);
                let decision = match r.order {
                    _ if !r.accepted && (r.order.is_some() || r.released_supply) => {
                        "Order rejected"
                    }
                    _ if r.released_supply => "Released a supply factory",
                    Some(ProductionOrder::Create { .. }) => "Started a line",
                    Some(ProductionOrder::SetFactories { .. }) => "Assigned a factory",
                    Some(ProductionOrder::Switch { .. }) => "Switched a line",
                    _ => "Kept existing lines",
                };
                text(
                    p,
                    format!(
                        "Last AI review · tick {} · {decision}\n{model} · {} missing · {} in stock · {} losses",
                        r.tick, r.missing, r.stockpile, r.losses
                    ),
                    13.,
                    t.accent,
                );
            }
        }
        Page::Stockpiles => stockpiles(p, t, state, owner),
        Page::Catalogue(id) => {
            let current = id.and_then(|id| book.lines.get(&id).map(|line| (id, line)));
            if let Some((id, line)) = current {
                text(
                    p,
                    format!(
                        "Switch line {} · Efficiency {}% to {}%",
                        id.value(),
                        line.efficiency,
                        line.switch_efficiency()
                    ),
                    16.,
                    t.warning,
                );
                text(
                    p,
                    format!(
                        "Switching costs {} work and partial hours. You keep factories, priority and finished items. Select Lines to cancel.",
                        line.progress
                    ),
                    14.,
                    t.secondary,
                );
            } else {
                text(
                    p,
                    "Choose a model. New lines start without factories.",
                    14.,
                    t.secondary,
                );
            }
            choices(p, t, state, owner, current, &EquipmentFamily::ALL, width);
        }
        Page::Retire(id) => {
            if let Some(line) = book.lines.get(&id) {
                band(p, t, |p| {
                    text(p, format!("Close line {}?", id.value()), 18., t.warning);
                    text(
                        p,
                        format!(
                            "Release {} factories and discard {} work points and partial hours. Finished items stay in stock or in the field.",
                            line.factories, line.progress
                        ),
                        14.,
                        t.text,
                    );
                    p.spawn(row(6.)).with_children(|p| {
                        control(p, t, Action::Lines, "Keep line", Tone::Normal, true);
                        control(p, t, Action::Confirm(id), "Close line", Tone::Danger, true);
                    });
                });
            }
        }
    }
}

fn spacer(p: &mut ChildSpawnerCommands, count: usize) {
    if count > 0 {
        p.spawn(Node {
            height: px(count as f32 * STRIDE),
            flex_shrink: 0.,
            ..default()
        });
    }
}

fn summary(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    state: &GameState,
    owner: CountryId,
    report: ProductionReport,
) {
    p.spawn(column(2.)).with_children(|p| {
        readout(p, Readout::Factories, 15.);
        readout(p, Readout::Steel, 13.);
    });
    band(p, t, |p| {
        p.spawn(row(6.)).with_children(|p| {
            symbols::product(p, None, t.accent);
            text(p, "Supply", 16., t.text);
            space(p);
            readout(p, Readout::Supply, 14.);
        });
        allocation::strip(p, None, report.capacity);
        let stock = state.country(owner).map_or(0, |c| c.national_supply);
        text(
            p,
            format!(
                "{} in stock   ·   {} per factory/day   ·   No steel",
                compact(stock),
                report.daily_rate
            ),
            13.,
            t.secondary,
        );
    });
}

fn metric(p: &mut ChildSpawnerCommands, label: String, fraction: f32, ink: Color) {
    p.spawn(Node {
        flex_grow: 1.,
        flex_basis: px(0.),
        ..column(3.)
    })
    .with_children(|p| {
        text(p, label, 13., ink);
        let fill = widgets::meter(p, ink, percent(100.));
        p.commands().entity(fill).insert(Node {
            height: percent(100.),
            width: percent(100. * fraction.clamp(0., 1.)),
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
    p.spawn(Node {
        height: px(STRIDE),
        flex_shrink: 0.,
        flex_direction: FlexDirection::Column,
        ..default()
    })
    .with_children(|p| {
        band(p, t, |p| {
            p.spawn(row(5.)).with_children(|p| {
                symbols::product(p, Some(f), t.accent);
                text(p, format!("{:02}", id.value()), 13., t.accent);
                text(p, f.label(), 15., t.text);
                space(p);
                control(p, t, Action::Switch(id), "Switch", Tone::Normal, true);
                control(p, t, Action::Retire(id), "End", Tone::Danger, true);
            });
            allocation::strip(p, Some(id), report.capacity);
            readout(p, Readout::Output(id), 13.);
            p.spawn(row(4.)).with_children(|p| {
                text(
                    p,
                    format!(
                        "Stock {} · Short {}",
                        compact(total.stockpile),
                        compact(total.missing())
                    ),
                    13.,
                    if total.missing() > 0 {
                        t.warning
                    } else {
                        t.secondary
                    },
                );
                space(p);
                text(p, format!("Priority {}", line.priority), 13., t.text);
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
            });
            p.spawn(row(10.)).with_children(|p| {
                metric(
                    p,
                    format!("Efficiency {}%", line.efficiency),
                    line.efficiency as f32 / 100.,
                    t.strength,
                );
                metric(
                    p,
                    format!("Next item {}/{}", line.progress, f.production_cost()),
                    line.progress as f32 / f.production_cost() as f32,
                    t.organisation,
                );
            });
            if line.shortage > 0 {
                text(
                    p,
                    format!(
                        "Steel shortage last hour · {} unfunded factory-hours",
                        line.shortage
                    ),
                    13.,
                    t.critical,
                );
            } else {
                text(
                    p,
                    format!(
                        "Last hour {} · {} completed · {} steel/factory-hour",
                        compact(u64::from(line.last_output)),
                        compact(line.completed),
                        f.steel_per_factory()
                    ),
                    13.,
                    t.secondary,
                );
            }
        });
    });
}

fn choices(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    state: &GameState,
    owner: CountryId,
    current: Option<(ProductionLineId, &ProductionLine)>,
    families: &[EquipmentFamily],
    width: f32,
) {
    let cols = if width >= 700. {
        3.
    } else if width >= 354. {
        2.
    } else {
        1.
    };
    p.spawn(row(5.)).with_children(|p| {
        for &f in families {
            let model = f.model();
            let total = state.equipment_totals(owner, f);
            let active = current.is_some_and(|(_, line)| line.model == model);
            let action = current.map_or(Action::Create(model), |(id, _)| Action::Change(id, model));
            let tone = Tone::Normal;
            p.spawn((
                Button,
                ModalControl,
                action,
                tone,
                UiButtonEnabled(!active),
                Node {
                    width: px(((width + 5.) / cols - 6.).floor()),
                    padding: UiRect::all(px(6.)),
                    ..column(3.)
                },
                BackgroundColor(tone.color(t, Interaction::None, !active)),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    flex_wrap: FlexWrap::NoWrap,
                    ..row(5.)
                })
                .with_children(|p| {
                    symbols::product(p, Some(f), t.accent);
                    p.spawn((
                        Text::new(f.label()),
                        widgets::label(14., 600),
                        TextColor(tone.ink(t, !active)),
                        Node {
                            flex_grow: 1.,
                            flex_shrink: 1.,
                            min_width: px(0.),
                            ..default()
                        },
                        FocusPolicy::Pass,
                    ));
                });
                text(
                    p,
                    format!(
                        "{} work · {} steel/h each",
                        f.production_cost(),
                        f.steel_per_factory()
                    ),
                    12.,
                    t.secondary,
                );
                text(
                    p,
                    format!(
                        "Stock {} · Short {}",
                        compact(total.stockpile),
                        compact(total.missing())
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
) {
    text(
        p,
        "Short compares authorised and held. Offline items are held but unavailable. Stock awaits issue.",
        13.,
        t.secondary,
    );
    let mut families = EquipmentFamily::ALL.map(|f| (f, state.equipment_totals(owner, f)));
    families.sort_by_key(|(_, q)| std::cmp::Reverse(q.missing()));
    for (f, q) in families {
        band(p, t, |p| {
            p.spawn(row(5.)).with_children(|p| {
                symbols::product(p, Some(f), t.accent);
                text(p, f.label(), 14., t.text);
                space(p);
                text(
                    p,
                    format!("Stock {} · Short {}", q.stockpile, q.missing()),
                    14.,
                    if q.missing() > 0 { t.warning } else { t.ready },
                );
            });
            text(
                p,
                format!(
                    "{} authorised · {} held · {} operational\n{} offline · {} made · {} lost",
                    q.authorised,
                    q.held,
                    q.operational,
                    q.damaged(),
                    q.produced,
                    q.lost
                ),
                13.,
                t.secondary,
            );
        });
    }
}

/// Daily equipment output is an instantaneous funded rate. The only actual
/// completed quantity reported per shift comes from the authoritative line.
fn output(line: &ProductionLine) -> String {
    let Some(f) = line.model.family() else {
        return String::new();
    };
    let steel = u64::from(line.factories) * u64::from(f.steel_per_factory());
    let rate = f64::from(line.factories) * f64::from(line.efficiency) * 24.
        / f64::from(f.production_cost());
    let daily = if rate < 1000. {
        format!("{rate:.1}")
    } else {
        compact(rate as u64)
    };
    format!(
        "{} assigned   ·   {daily}/day if funded   ·   {} steel/h",
        compact(u64::from(line.factories)),
        compact(steel)
    )
}

pub(super) fn refresh(
    mut commands: Commands,
    mut ui: ResMut<Industry>,
    sim: Res<SimulationResource>,
    t: Res<OperationalUiTheme>,
    mut slots: Query<(Entity, &mut allocation::Slot)>,
    mut labels: Query<(&Readout, &mut Text, &mut TextColor)>,
) {
    if !ui.refresh {
        return;
    }
    ui.refresh = false;
    let Some(owner) = ui.owner else { return };
    let state = sim.state();
    let Some((book, report)) = state
        .equipment_production(owner)
        .zip(state.production_report(owner))
    else {
        return;
    };
    for (id, mut slot) in &mut slots {
        slot.update(
            &mut commands,
            id,
            &t,
            book,
            report,
            sim.encounter_finished(),
        );
    }
    for (key, mut label, mut ink) in &mut labels {
        let (value, color) = match *key {
            Readout::Feedback if ui.message.is_empty() => (
                "Close to resume the previous clock setting.".into(),
                t.muted,
            ),
            Readout::Feedback => (ui.message.clone(), t.accent),
            Readout::Factories => (
                format!(
                    "{} military factories  ·  {} idle  ·  {} on equipment",
                    compact(u64::from(report.capacity)),
                    compact(u64::from(report.unassigned())),
                    compact(u64::from(report.equipment_assigned))
                ),
                if report.unassigned() > 0 {
                    t.warning
                } else {
                    t.text
                },
            ),
            Readout::Steel => {
                let demand: u64 = book
                    .lines
                    .values()
                    .filter_map(|line| {
                        Some(
                            u64::from(line.factories)
                                * u64::from(line.model.family()?.steel_per_factory()),
                        )
                    })
                    .sum();
                let short = demand > book.steel;
                let heading = if short { "Steel shortage" } else { "Steel" };
                (
                    format!(
                        "{heading} {} · +{}/day · {} needed/h · {} used",
                        compact(book.steel),
                        compact(book.daily_steel),
                        compact(demand),
                        compact(book.consumed_steel)
                    ),
                    if short { t.critical } else { t.ready },
                )
            }
            Readout::Supply => (
                format!(
                    "{} assigned · {}/day",
                    compact(u64::from(report.assigned)),
                    compact(report.daily_output())
                ),
                t.ready,
            ),
            Readout::Output(id) => {
                let Some(line) = book.lines.get(&id) else {
                    continue;
                };
                if line.factories == 0 {
                    (
                        "Idle · Assign a factory to start production".into(),
                        t.warning,
                    )
                } else {
                    (output(line), t.text)
                }
            }
        };
        if label.0 != value {
            label.0 = value
        }
        ink.set_if_neq(TextColor(color));
    }
}

#[allow(clippy::type_complexity)]
pub(super) fn scroll(
    mut ui: ResMut<Industry>,
    wheel: Option<Res<AccumulatedMouseScroll>>,
    (keys, windows): (
        Res<ButtonInput<KeyCode>>,
        Query<&Window, With<PrimaryWindow>>,
    ),
    mut captions: Query<&mut TextColor>,
    mut panels: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<Body>>,
    mut buttons: Query<
        (
            &Action,
            &mut UiButtonEnabled,
            &mut BackgroundColor,
            &Interaction,
            &Children,
        ),
        With<ScrollControl>,
    >,
    t: Res<OperationalUiTheme>,
) {
    if !ui.open() || ui.reset_scroll {
        return;
    }
    let Ok((node, transform, mut position)) = panels.single_mut() else {
        return;
    };
    let height = node.size().y * node.inverse_scale_factor();
    let max = (node.content_size().y * node.inverse_scale_factor() - height).max(0.);
    let mut delta = 0.;
    if let Some(w) = wheel.filter(|w| w.delta.y != 0.)
        && let Some(point) = windows
            .single()
            .ok()
            .and_then(Window::physical_cursor_position)
        && crate::ui_theme::ui_node_contains_point(node, transform, None, point)
    {
        delta = -w.delta.y
            * match w.unit {
                MouseScrollUnit::Line => 42.,
                MouseScrollUnit::Pixel => 1.,
            };
    }
    let request = ui.scroll;
    if request.is_some() {
        ui.scroll = None;
    }
    if request == Some(true) || keys.just_pressed(KeyCode::PageDown) {
        delta += height * 0.8;
    }
    if request == Some(false) || keys.just_pressed(KeyCode::PageUp) {
        delta -= height * 0.8;
    }
    let y = (position.y + delta).clamp(0., max);
    if position.y != y {
        if ui.page == Page::Lines && (position.y / STRIDE).floor() != (y / STRIDE).floor() {
            ui.redraw = true;
        }
        position.y = y;
    }
    for (action, mut enabled, mut color, interaction, children) in &mut buttons {
        if let Action::Scroll(down) = action {
            let active = if *down { y + 0.5 < max } else { y > 0.5 };
            if active != enabled.0 {
                enabled.0 = active;
                color.0 = t.button_color(*interaction, active, false);
                for child in children {
                    let Ok(mut caption) = captions.get_mut(*child) else {
                        continue;
                    };
                    caption.0 = Tone::Normal.ink(&t, active);
                }
            }
        }
    }
}
