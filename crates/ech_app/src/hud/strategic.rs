//! Retained national counters and persistent conditions for the session's controlled country.
use super::*;
use crate::{
    simulation::SimulationResource,
    strategic_resources::{NationalToolbar, ResourceKind},
    ui_theme::{UiButtonEnabled, UiInputCapture, UiPointerSurface},
};
use bevy::ui::FocusPolicy;
use ech_sim::CountryId;

#[cfg(debug_assertions)]
mod probe;
#[cfg(test)]
mod tests;
mod tooltip;
pub(super) use tooltip::scroll_outside_tooltip;

pub(super) fn install(app: &mut App) {
    #[cfg(debug_assertions)]
    probe::install(app);
    app.init_session_resource::<NationalToolbar>()
        .init_session_resource::<Notifications>()
        .init_session_resource::<tooltip::TooltipState>()
        .add_session_systems(Startup, tooltip::setup)
        .add_session_systems(
            Update,
            (refresh, display)
                .chain()
                .after(HudApplied)
                .after(crate::personnel_ui::interact),
        )
        .add_systems(
            PreUpdate,
            tooltip::dismiss
                .after(crate::ui_theme::route_ui_input)
                .before(super::handle_actions),
        )
        .add_systems(
            PostUpdate,
            tooltip::update.before(bevy::ui::UiSystems::Layout),
        );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum NotificationKind {
    IndependentCommands,
}

struct NotificationDefinition {
    kind: NotificationKind,
    priority: u8,
    title: &'static str,
    description: &'static str,
    destination: HudDetails,
}

const INDEPENDENT: NotificationDefinition = NotificationDefinition {
    kind: NotificationKind::IndependentCommands,
    priority: 1,
    title: "Independent Commands",
    description: "Command roots awaiting an operational assignment.",
    destination: HudDetails::Assignment,
};
const DEFINITIONS: &[NotificationDefinition] = &[INDEPENDENT];

struct Notification {
    kind: NotificationKind,
    priority: u8,
    count: usize,
    label: String,
    tooltip: String,
}

#[derive(Default, Resource)]
struct Notifications {
    stamp: Option<(CountryId, u64)>,
    visible: Vec<Notification>,
}

impl Notifications {
    fn refresh(&mut self, simulation: &SimulationResource) -> bool {
        let state = simulation.state();
        let stamp = simulation
            .strategic_country()
            .map(|country| (country, state.independent_commands_revision()));
        if self.stamp == stamp {
            return false;
        }
        self.stamp = stamp;
        self.visible.clear();
        let Some((country, _)) = stamp else {
            return true;
        };
        for def in DEFINITIONS {
            let (count, details) = match def.kind {
                NotificationKind::IndependentCommands => {
                    let rows = state.independent_commands(country);
                    if rows.is_empty() {
                        continue;
                    }
                    let blocked = rows.iter().filter(|r| r.blocked.is_some()).count();
                    (
                        rows.len(),
                        format!(
                            "Potential superior HQ  {}\nNo eligible HQ  {}",
                            rows.len() - blocked,
                            blocked
                        ),
                    )
                }
            };
            self.visible.push(Notification {
                kind: def.kind,
                priority: def.priority,
                count,
                label: format!("{}  {count}", def.title),
                tooltip: format!(
                    "{}\n{}\n\n{details}\n\nOpen command management",
                    def.title, def.description
                ),
            });
        }
        self.visible.sort_by_key(|n| (n.priority, n.kind));
        true
    }

    fn get(&self, kind: NotificationKind) -> Option<&Notification> {
        self.visible.iter().find(|n| n.kind == kind && n.count > 0)
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StrategicControl {
    Resource(ResourceKind),
    Notification(NotificationKind),
}

impl StrategicControl {
    fn destination(self) -> HudDetails {
        match self {
            Self::Resource(kind) => kind.destination(),
            Self::Notification(NotificationKind::IndependentCommands) => INDEPENDENT.destination,
        }
    }

    fn text<'a>(
        self,
        resources: &'a NationalToolbar,
        notifications: &'a Notifications,
    ) -> Option<(&'a str, &'a str)> {
        match self {
            Self::Resource(kind) => resources
                .counter(kind)
                .map(|c| (c.value.as_str(), c.tooltip.as_str())),
            Self::Notification(kind) => notifications
                .get(kind)
                .map(|n| (n.label.as_str(), n.tooltip.as_str())),
        }
    }
}

/// Geometry is recomputed only when the logical window width changes. Two rows
/// reserve the clock and session controls. Counters stay together on the right.
#[derive(Default)]
pub(super) struct StripGeometry {
    width: f32,
    height: f32,
    slots: Vec<(TopControl, Rect)>,
}

impl StripGeometry {
    pub(super) fn height(&self) -> f32 {
        self.height
    }
    pub(super) fn rect(&self, key: TopControl) -> Option<Rect> {
        self.slots
            .iter()
            .find(|(role, _)| *role == key)
            .map(|(_, r)| *r)
    }
    fn place(&mut self, role: TopControl, x: f32, y: f32, width: f32) {
        self.slots.push((
            role,
            Rect::from_corners(Vec2::new(x, y), Vec2::new(x + width, y + 28.)),
        ));
        self.height = self.height.max(y + 32.);
    }
    pub(super) fn resize(&mut self, width: f32) {
        let width = width.max(24.);
        if self.width == width {
            return;
        }
        self.width = width;
        self.slots.clear();
        self.height = 68.;
        let widths = ResourceKind::ALL.map(|kind| match kind {
            ResourceKind::Country => 112.,
            ResourceKind::Manpower | ResourceKind::Deployed => 122.,
            ResourceKind::Supply => 94.,
            ResourceKind::Civilian | ResourceKind::Military => 72.,
        });
        let total = widths.iter().sum::<f32>() + 4. * (widths.len() - 1) as f32;
        let mut y = if width >= 490. + total + 8. { 4. } else { 68. };
        let mut first = 0;
        while first < widths.len() {
            let mut end = first + 1;
            let mut used = widths[first];
            while end < widths.len() && used + 4. + widths[end] <= width - 16. {
                used += 4. + widths[end];
                end += 1;
            }
            let mut x = (width - 8. - used).max(8.);
            for (&kind, &w) in ResourceKind::ALL[first..end]
                .iter()
                .zip(&widths[first..end])
            {
                self.place(
                    TopControl::Strategic(StrategicControl::Resource(kind)),
                    x,
                    y,
                    w,
                );
                x += w + 4.;
            }
            first = end;
            y += 32.;
        }
        // Pack remaining controls into free stretches, retaining declaration order.
        for (role, w, right_aligned) in DEFINITIONS
            .iter()
            .map(|def| {
                (
                    TopControl::Strategic(StrategicControl::Notification(def.kind)),
                    206.,
                    true,
                )
            })
            .chain([
                (TopControl::View, 180., false),
                (TopControl::Tint, 147., false),
                (TopControl::Supply, 114., false),
                (TopControl::Objectives, 228., false),
            ])
        {
            let w = f32::min(w, (width - 16.).max(1.));
            let mut y = 4.;
            loop {
                let mut x: f32 = if y < 68. { 484. } else { 8. };
                if right_aligned {
                    x = x.max(width - 8. - w);
                }
                while x + w <= width - 7. {
                    let bounds =
                        Rect::from_corners(Vec2::new(x - 3., y), Vec2::new(x + w + 3., y + 28.));
                    if let Some((_, other)) = self
                        .slots
                        .iter()
                        .find(|(_, r)| !bounds.intersect(*r).is_empty())
                    {
                        x = other.max.x + 4.;
                    } else {
                        break;
                    }
                }
                if x + w <= width - 7. {
                    self.place(role, x, y, w);
                    break;
                }
                y += 32.;
            }
        }
    }
}

#[derive(Component)]
struct CounterText(StrategicControl);
#[derive(Component)]
struct CountryColour;

pub(super) fn spawn_controls(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    font: Option<&crate::oob_panel::BrowserFont>,
) {
    for key in ResourceKind::ALL
        .into_iter()
        .map(StrategicControl::Resource)
        .chain(
            DEFINITIONS
                .iter()
                .map(|d| StrategicControl::Notification(d.kind)),
        )
    {
        parent
            .spawn((
                Button,
                key,
                TopControl::Strategic(key),
                HudAction::Details(key.destination()),
                UiButtonEnabled(false),
                UiPointerSurface,
                Node {
                    position_type: PositionType::Absolute,
                    height: px(28.),
                    display: Display::None,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: px(4.),
                    ..default()
                },
                BackgroundColor(theme.button_normal),
            ))
            .with_children(|p| {
                spawn_icon(p, key, theme);
                p.spawn((
                    CounterText(key),
                    Text::default(),
                    TextLayout::no_wrap(),
                    TextFont {
                        font: font.map_or_else(default, |font| font.0.clone().into()),
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(theme.text),
                    FocusPolicy::Pass,
                ));
            });
    }
}

// Solid, font-independent pictograms in a 14 px square, following the command strip's drawn icons.
fn spawn_icon(
    parent: &mut ChildSpawnerCommands,
    key: StrategicControl,
    theme: &OperationalUiTheme,
) {
    use ResourceKind::*;
    let pieces: &[(u8, u8, u8, u8)] = match key {
        StrategicControl::Resource(Country) => &[(1, 1, 2, 13), (3, 1, 10, 6)],
        StrategicControl::Resource(Manpower) => &[(5, 1, 4, 4), (3, 7, 8, 6)],
        StrategicControl::Resource(Deployed) => {
            &[(2, 2, 3, 3), (9, 2, 3, 3), (0, 7, 7, 5), (8, 7, 6, 5)]
        }
        StrategicControl::Resource(Supply) => &[(1, 3, 12, 2), (2, 6, 10, 7), (6, 5, 2, 4)],
        StrategicControl::Resource(Civilian) => {
            &[(1, 7, 12, 6), (2, 2, 3, 5), (7, 5, 2, 2), (11, 4, 2, 3)]
        }
        StrategicControl::Resource(Military) => {
            &[(1, 8, 12, 5), (2, 1, 2, 7), (6, 2, 2, 6), (10, 4, 2, 4)]
        }
        StrategicControl::Notification(_) => &[(5, 1, 4, 8), (5, 11, 4, 3)],
    };
    parent
        .spawn((
            Node {
                width: px(14.),
                height: px(14.),
                flex_shrink: 0.,
                ..default()
            },
            FocusPolicy::Pass,
        ))
        .with_children(|icon| {
            for &(x, y, w, h) in pieces {
                let mut stroke = icon.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(x as f32),
                        top: px(y as f32),
                        width: px(w as f32),
                        height: px(h as f32),
                        ..default()
                    },
                    BackgroundColor(if matches!(key, StrategicControl::Notification(_)) {
                        theme.focus
                    } else {
                        theme.accent
                    }),
                    FocusPolicy::Pass,
                ));
                if key == StrategicControl::Resource(Country) {
                    stroke.insert(CountryColour);
                }
            }
        });
}

fn refresh(
    sim: Res<SimulationResource>,
    mut resources: ResMut<NationalToolbar>,
    mut notifications: ResMut<Notifications>,
) {
    if resources.bypass_change_detection().refresh(&sim) {
        resources.set_changed();
    }
    if notifications.bypass_change_detection().refresh(&sim) {
        notifications.set_changed();
    }
}

fn display(
    resources: Res<NationalToolbar>,
    notifications: Res<Notifications>,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    mut labels: Query<(&CounterText, &mut Text)>,
    mut colours: Query<&mut BackgroundColor, With<CountryColour>>,
    mut buttons: Query<
        (
            &StrategicControl,
            &Interaction,
            &mut UiButtonEnabled,
            &mut BackgroundColor,
            &mut Node,
        ),
        Without<CountryColour>,
    >,
) {
    if resources.is_changed() || notifications.is_changed() {
        for (key, mut text) in &mut labels {
            let label =
                key.0
                    .text(&resources, &notifications)
                    .map_or_else(String::new, |(value, _)| match key.0 {
                        StrategicControl::Resource(ResourceKind::Civilian) => {
                            format!("Civ {value}")
                        }
                        StrategicControl::Resource(ResourceKind::Military) => {
                            format!("Mil {value}")
                        }
                        StrategicControl::Resource(ResourceKind::Country)
                        | StrategicControl::Notification(_) => value.to_owned(),
                        StrategicControl::Resource(kind) => format!("{} {value}", kind.label()),
                    });
            if label != text.as_str() {
                text.0 = label;
            }
        }
    }
    for mut colour in &mut colours {
        colour.set_if_neq(BackgroundColor(
            resources
                .faction()
                .map_or(theme.accent, crate::counter_style::faction_color),
        ));
    }
    for (key, interaction, mut enabled, mut colour, mut node) in &mut buttons {
        let visible = key.text(&resources, &notifications).is_some();
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if enabled.0 != visible {
            enabled.0 = visible;
        }
        let selected = match key {
            StrategicControl::Notification(_) => hud.visible(HudPanel::Assignment),
            _ => hud.visible(HudPanel::Personnel),
        };
        let status = match key {
            StrategicControl::Resource(kind) => resources.counter(*kind).and_then(|c| c.status),
            _ => None,
        };
        let normal = if status == Some("Inactive") && *interaction == Interaction::None && !selected
        {
            theme.button_disabled
        } else {
            theme.button_color(*interaction, visible, selected)
        };
        colour.set_if_neq(BackgroundColor(normal));
    }
}
