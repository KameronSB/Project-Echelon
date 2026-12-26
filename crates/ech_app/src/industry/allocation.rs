//! One bounded, cumulative factory strip for both kinds of production.
//! Every button resolves to one ordinary absolute order, never a transfer.
use super::*;
use crate::{
    context_help::ControlHint,
    ui_theme::widgets::{self, Tone, row},
};
use ech_sim::{NationalIndustry, ProductionReport};

const GROUPS: u32 = 8;
type Line = Option<ProductionLineId>;

/// Keep the final partially available group actionable. At large capacities
/// compute in u64 so even u32::MAX can be reached in one click.
pub(super) fn target(capacity: u32, available: u32, index: u32) -> u32 {
    let boundary = |i: u32| (u64::from(capacity) * u64::from(i)).div_ceil(u64::from(GROUPS)) as u32;
    if capacity <= GROUPS || index == 0 {
        index
    } else if boundary(index - 1) < available {
        boundary(index).min(available)
    } else {
        boundary(index)
    }
}

#[derive(Component)]
pub(super) struct Slot {
    line: Line,
    kind: Kind,
    label: Entity,
    icon: Option<Entity>,
    previous: Option<(u32, bool, bool)>,
}

#[derive(Clone, Copy)]
enum Kind {
    Step(bool),
    Set(u32),
}

pub(super) fn strip(p: &mut ChildSpawnerCommands, line: Line, capacity: u32) {
    let slots = capacity.min(GROUPS);
    let wide = line.is_none() && slots <= 4;
    p.spawn(Node {
        flex_wrap: FlexWrap::NoWrap,
        ..row(3.)
    })
    .with_children(|p| {
        let mut add = |kind: Kind| {
            let symbol = matches!(kind, Kind::Set(i) if i != 0);
            let mut slot = p.spawn((
                Button,
                ModalControl,
                UiButtonEnabled(false),
                BackgroundColor::default(),
                Node {
                    flex_grow: if symbol { 1. } else { 0. },
                    flex_basis: px(match kind {
                        Kind::Step(_) if wide => 74.,
                        Kind::Set(0) => 26.,
                        _ => 28.,
                    }),
                    min_width: px(0.),
                    max_width: px(if wide { 78. } else { 58. }),
                    height: px(37.),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));
            let (mut label, mut icon) = (Entity::PLACEHOLDER, None);
            slot.with_children(|p| {
                if symbol {
                    icon = Some(symbols::factory(p));
                }
                label = p
                    .spawn((
                        Text::new(""),
                        widgets::label(if symbol { 12. } else { 14. }, 600),
                        TextColor::default(),
                        bevy::ui::FocusPolicy::Pass,
                    ))
                    .id();
            });
            slot.insert(Slot {
                line,
                kind,
                label,
                icon,
                previous: None,
            });
        };
        add(Kind::Step(false));
        add(Kind::Set(0));
        for index in 1..=slots {
            add(Kind::Set(index));
        }
        add(Kind::Step(true));
    });
}

impl Slot {
    pub(super) fn update(
        &mut self,
        commands: &mut Commands,
        entity: Entity,
        theme: &OperationalUiTheme,
        book: &NationalIndustry,
        report: ProductionReport,
        finished: bool,
    ) {
        let count = match self.line {
            None => report.assigned,
            Some(id) => {
                let Some(line) = book.lines.get(&id) else {
                    return;
                };
                line.factories
            }
        };
        let available = count + report.unassigned();
        let (action, amount) = match self.kind {
            Kind::Set(index) => {
                let amount = target(report.capacity, available, index);
                (Action::Allocate(self.line, amount), amount)
            }
            Kind::Step(raise) => {
                let action = self
                    .line
                    .map_or(Action::Supply(raise), |id| Action::Factory(id, raise));
                let amount = if raise {
                    count.saturating_add(1)
                } else {
                    count.saturating_sub(1)
                };
                (action, amount)
            }
        };
        let enabled = !finished && count != amount && amount <= available;
        let filled = self.icon.is_some() && amount <= count;
        let stamp = (amount, enabled, filled);
        if self.previous == Some(stamp) {
            return;
        }
        self.previous = Some(stamp);
        let wide = self.line.is_none() && report.capacity <= 4;
        let label = match self.kind {
            Kind::Step(true) => if wide { "Assign 1" } else { "+" }.to_owned(),
            Kind::Step(false) => if wide { "Release 1" } else { "−" }.to_owned(),
            Kind::Set(_) => view::compact(u64::from(amount)),
        };
        let tone = if filled { Tone::Active } else { Tone::Normal };
        let ink = if filled {
            theme.accent
        } else {
            tone.ink(theme, enabled)
        };
        let line = self
            .line
            .map_or_else(|| "supply".to_owned(), |id| format!("line {}", id.value()));
        let reason = if finished {
            "The encounter has ended."
        } else if amount > available || matches!(self.kind, Kind::Step(true)) {
            "Release factories from another line first. Existing assignments are protected."
        } else if matches!(self.kind, Kind::Step(false)) {
            "No factories are assigned here."
        } else {
            "This is the current allocation."
        };
        let hint = ControlHint::new(
            format!(
                "Set {line} to {amount} factories in total. Icons include all slots to their left. Use + or − for single factories."
            ),
            reason,
        );
        commands.entity(entity).insert((
            action,
            UiButtonEnabled(enabled),
            tone,
            hint,
            BackgroundColor(tone.color(theme, Interaction::None, enabled)),
        ));
        commands
            .entity(self.label)
            .insert((Text::new(label), TextColor(ink)));
        if let Some(icon) = self.icon {
            commands.entity(icon).insert(BackgroundColor(ink));
        }
    }
}
