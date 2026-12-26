//! Retained national counters and persistent conditions for the session's controlled country.
use super::*;
use crate::{
    combat::CombatVisibilityPolicy,
    simulation::SimulationResource,
    strategic_resources::{NationalToolbar, ResourceKind},
    ui_theme::{UiButtonEnabled, UiInputCapture, UiPointerSurface, widgets},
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
        .add_systems(
            Update,
            (fit_icons, workspace_buttons)
                .after(HudApplied)
                .after(display)
                .run_if(crate::session::playing),
        )
        .add_systems(
            Update,
            (refresh, display)
                .chain()
                .run_if(crate::session::playing)
                .run_if(crate::designer::inactive)
                .after(HudApplied)
                .after(crate::personnel_ui::interact),
        )
        .add_systems(
            PreUpdate,
            tooltip::dismiss
                .run_if(crate::designer::inactive)
                .run_if(crate::industry::inactive)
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
    Industry,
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
    description: "Open the independent roster, select commands, locate them, form an Army or Corps, or review a reporting assignment.",
    destination: HudDetails::Assignment,
};
const INDUSTRY: NotificationDefinition = NotificationDefinition {
    kind: NotificationKind::Industry,
    priority: 0,
    title: "Supply & industry",
    description: "Open national accounts to manage military factories.",
    destination: HudDetails::Personnel,
};
const DEFINITIONS: &[NotificationDefinition] = &[INDEPENDENT, INDUSTRY];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct IndustryAlert {
    empty: bool,
    critical: bool,
    idle: u32,
}
impl IndustryAlert {
    fn new(report: ech_sim::ProductionReport, stock: u64) -> Self {
        Self {
            empty: stock == 0,
            critical: stock > 0 && report.endurance_days(stock).is_some_and(|d| d <= 3.),
            idle: report.unassigned(),
        }
    }
}

struct Notification {
    kind: NotificationKind,
    priority: u8,
    count: usize,
    label: String,
    tooltip: String,
}

type RootStamp = (CountryId, (u64, u64, u64, u64, CombatVisibilityPolicy));

#[derive(Default, Resource)]
struct Notifications {
    stamp: Option<RootStamp>,
    independent: (usize, usize),
    industry: IndustryAlert,
    visible: Vec<Notification>,
}

impl Notifications {
    fn refresh(&mut self, simulation: &SimulationResource, policy: CombatVisibilityPolicy) -> bool {
        let state = simulation.state();
        let stamp = simulation.strategic_country().map(|country| {
            (
                country,
                (
                    state.independent_commands_revision(),
                    state.oob_structure_revision(),
                    state.operational_membership_revision(),
                    state.manoeuvre_roster_revision(),
                    policy,
                ),
            )
        });
        let industry = stamp
            .and_then(|(id, _)| {
                Some(IndustryAlert::new(
                    state.production_report(id)?,
                    state.country(id)?.national_supply,
                ))
            })
            .unwrap_or_default();
        if self.stamp == stamp && industry == self.industry {
            return false;
        }
        self.industry = industry;
        if self.stamp != stamp {
            self.independent = stamp.map_or((0, 0), |(country, _)| {
                let roots = crate::command_tray::independent_roots(state, country, policy);
                let assignable = roots
                    .iter()
                    .filter(|&&id| crate::command_tray::root_assignable(state, country, id))
                    .count();
                (roots.len(), assignable)
            });
        }
        self.stamp = stamp;
        self.visible.clear();
        if stamp.is_none() {
            return true;
        }
        for def in DEFINITIONS {
            let (count, details) = match def.kind {
                NotificationKind::Industry => {
                    if industry == IndustryAlert::default() {
                        continue;
                    }
                    let (label, reason) = if industry.empty {
                        (
                            "Reserve empty".into(),
                            "National stock is exhausted. New output can still fund deliveries.",
                        )
                    } else if industry.critical {
                        (
                            "Supply critical".into(),
                            "At most three days of national supply remain at the last day's net draw.",
                        )
                    } else {
                        (
                            format!("Military idle  {}", industry.idle),
                            "Military factories are available for assignment.",
                        )
                    };
                    self.visible.push(Notification {
                        kind: def.kind,
                        priority: def.priority,
                        count: 1,
                        label,
                        tooltip: format!("{}\n{reason}\nUnassigned military factories  {}\n{}\nLocal shortages may also reflect isolation or depot limits.",def.title,industry.idle,def.description),
                    });
                    continue;
                }
                NotificationKind::IndependentCommands => {
                    let (count, assignable) = self.independent;
                    if count == 0 {
                        continue;
                    }
                    (
                        count,
                        format!(
                            "Direct assignment available  {}\nReview or no destination  {}\nCreation is checked separately.",
                            assignable,
                            count - assignable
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

/// Logical UI position of the built-in roster badge for native pointer probes.
#[cfg(debug_assertions)]
pub(crate) fn probe_independent_badge(world: &mut World) -> Option<Vec2> {
    let entity = world
        .query::<(Entity, &StrategicControl, &UiButtonEnabled)>()
        .iter(world)
        .find_map(|(id, control, enabled)| {
            (*control == StrategicControl::Notification(NotificationKind::IndependentCommands)
                && enabled.0)
                .then_some(id)
        })?;
    let position = world.get::<UiGlobalTransform>(entity)?.translation;
    let window = world
        .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>()
        .single(world)
        .ok()?;
    Some(position / (window.scale_factor() * world.resource::<UiScale>().0))
}

impl StrategicControl {
    fn destination(self) -> HudDetails {
        match self {
            Self::Resource(kind) => kind.destination(),
            Self::Notification(NotificationKind::IndependentCommands) => INDEPENDENT.destination,
            Self::Notification(NotificationKind::Industry) => INDUSTRY.destination,
        }
    }

    fn text<'a>(
        self,
        resources: &'a NationalToolbar,
        notifications: &'a Notifications,
    ) -> Option<(&'a str, &'a str)> {
        match self {
            Self::Resource(ResourceKind::Civilian) if resources.equipment_counter().is_some() => {
                resources
                    .equipment_counter()
                    .map(|c| (c.value.as_str(), c.tooltip.as_str()))
            }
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
    fn place(&mut self, role: TopControl, x: f32, y: f32, width: f32, height: f32) {
        self.slots
            .push((role, Rect::new(x, y, x + width, y + height)));
        self.height = self.height.max(y + height + 5.);
    }

    /// A single instrument rail on a wide window. Preserve whole groups as
    /// the map controls and then the accounts fold below the clock.
    pub(super) fn resize(&mut self, width: f32) {
        let width = width.max(24.);
        if self.width == width {
            return;
        }
        self.width = width;
        self.slots.clear();
        self.height = 70.;
        let wide = width >= 1840.;
        let inline = width >= 1016.;
        let mut x = if inline { 100. } else { 8. };
        let mut y = if inline { 6. } else { 70. };
        let h = if inline { 56. } else { 46. };
        // Templates is a national workspace alongside Production. Reserve the
        // clock's 388 px before choosing a density for all seven buttons.
        let widths = if width >= 1940. {
            [136., 122., 122., 106., 112., 112., 116.]
        } else if width >= 1256. || (!inline && width >= 780.) {
            [122., 106., 106., 98., 100., 100., 106.]
        } else if !inline || width >= 1104. {
            [92., 85., 82., 76., 75., 78., 88.]
        } else {
            [88., 70., 70., 60., 67., 73., 76.]
        };
        let national = ResourceKind::ALL
            .into_iter()
            .map(|kind| TopControl::Strategic(StrategicControl::Resource(kind)))
            .chain([TopControl::Designer]);
        for (role, w) in national.zip(widths) {
            if x + w > width - 5. {
                x = 8.;
                y += h + 3.;
            }
            self.place(role, x, y, w, h);
            x += w + 3.;
        }
        // View controls are adjacent, always distinct from national supply.
        let map_x = if wide { x + 10. } else { 8. };
        if !wide {
            y = if inline { 68. } else { y + h + 4. };
        }
        x = map_x;
        for (i, (role, w)) in [
            (
                TopControl::View,
                if wide || width < 425. { 138. } else { 164. },
            ),
            (TopControl::Tint, if width < 425. { 132. } else { 143. }),
            (TopControl::Supply, if wide { 153. } else { 164. }),
            (TopControl::Objectives, if wide { 185. } else { 206. }),
        ]
        .into_iter()
        .enumerate()
        {
            if wide && i == 2 {
                x = map_x;
                y += 30.;
            }
            if x + w > width - 5. {
                x = 8.;
                y += 30.;
            }
            self.place(role, x, y, w, 27.);
            x += w + 3.;
        }
        // Stack both alerts in the existing wide slot, or share the map row.
        let mut nx = width - if wide { 606. } else { 413. };
        if nx < x {
            y += 31.;
            nx = 8.;
        }
        for def in DEFINITIONS {
            let w = if wide || def.kind == NotificationKind::IndependentCommands {
                211.
            } else {
                190.
            };
            if nx + w > width - 5. {
                y += 31.;
                nx = 8.;
            }
            self.place(
                TopControl::Strategic(StrategicControl::Notification(def.kind)),
                nx,
                if wide {
                    if def.kind == NotificationKind::Industry {
                        36.
                    } else {
                        6.
                    }
                } else {
                    y
                },
                w,
                27.,
            );
            if !wide {
                nx += w + 4.;
            }
        }
    }
}

#[derive(Component)]
struct CounterText(StrategicControl);
#[derive(Component)]
struct CounterTitle(ResourceKind);
#[derive(Component)]
struct CountryColour;
#[derive(Component)]
struct AccountIcon;

pub(super) fn spawn_controls(
    parent: &mut ChildSpawnerCommands,
    theme: &OperationalUiTheme,
    mut images: Option<&mut Assets<Image>>,
    equipment: bool,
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
                Name::new(match key {
                    StrategicControl::Resource(kind) => kind.label(),
                    StrategicControl::Notification(_) => "Command alerts",
                }),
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
                BackgroundColor(theme.surface),
                BorderColor::all(theme.accent),
            ))
            .with_children(|p| {
                // Equipment-enabled sessions repurpose the two factory counters.
                // The factory must follow Production, the shield Equipment.
                let icon = match key {
                    StrategicControl::Resource(ResourceKind::Military) if equipment => {
                        StrategicControl::Resource(ResourceKind::Civilian)
                    }
                    StrategicControl::Resource(ResourceKind::Civilian) if equipment => {
                        StrategicControl::Resource(ResourceKind::Military)
                    }
                    _ => key,
                };
                spawn_icon(p, icon, theme, images.as_deref_mut());
                let mut stack = p.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        ..default()
                    },
                    FocusPolicy::Pass,
                ));
                stack.with_children(|p| {
                    if let StrategicControl::Resource(kind) = key {
                        let title = match kind {
                            ResourceKind::Country => "COMMAND",
                            ResourceKind::Manpower => "MANPOWER",
                            ResourceKind::Deployed => "DEPLOYED",
                            ResourceKind::Supply => "SUPPLY",
                            ResourceKind::Civilian => "CIV · IDLE",
                            ResourceKind::Military => "MILITARY",
                        };
                        p.spawn((
                            CounterTitle(kind),
                            Text::new(title),
                            crate::ui_theme::widgets::label(10.5, 650),
                            TextColor(theme.secondary),
                            TextLayout::no_wrap(),
                            FocusPolicy::Pass,
                        ));
                    }
                    p.spawn((
                        CounterText(key),
                        Text::default(),
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Px(
                                if matches!(key, StrategicControl::Notification(_)) {
                                    13.
                                } else {
                                    16.
                                },
                            ),
                            weight: bevy::text::FontWeight::SEMIBOLD,
                            ..default()
                        },
                        TextColor(if matches!(key, StrategicControl::Notification(_)) {
                            theme.warning
                        } else {
                            theme.text
                        }),
                        FocusPolicy::Pass,
                    ));
                });
            });
    }
    parent
        .spawn((
            Name::new("Templates"),
            Button,
            TopControl::Designer,
            crate::designer::Action::Open,
            UiButtonEnabled(true),
            UiPointerSurface,
            Node {
                position_type: PositionType::Absolute,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: px(4.),
                border: UiRect::bottom(px(2.)),
                ..default()
            },
            BackgroundColor(theme.button_normal),
            BorderColor::all(theme.accent),
        ))
        .with_children(|p| {
            if let Some(images) = images {
                // Stacked formation cards with an infantry mark on the cover.
                let icon = images.add(crate::counter_style::glyph_image(
                    UVec2::splat(20),
                    &[
                        (2., 5., 2., 17.),
                        (2., 17., 16., 17.),
                        (16., 17., 16., 5.),
                        (16., 5., 2., 5.),
                        (2., 5., 16., 17.),
                        (16., 5., 2., 17.),
                        (5., 2., 19., 2.),
                        (19., 2., 19., 14.),
                    ],
                ));
                p.spawn((
                    AccountIcon,
                    ImageNode::new(icon).with_color(theme.accent),
                    widgets::icon(19.),
                    FocusPolicy::Pass,
                ));
            }
            p.spawn((widgets::column(1.), FocusPolicy::Pass))
                .with_children(|p| {
                    for (text, size, color) in [
                        ("Templates", 14., theme.text),
                        ("Library · F2", 11., theme.accent),
                    ] {
                        p.spawn((
                            Text::new(text),
                            TextLayout::no_wrap(),
                            widgets::label(size, 640),
                            TextColor(color),
                            FocusPolicy::Pass,
                        ));
                    }
                });
        });
}

// Symbology is drawn in a common 20 point square. Use the same supersampled
// ink as deployed map counters and retain the resulting image per session.
fn spawn_icon(
    parent: &mut ChildSpawnerCommands,
    key: StrategicControl,
    theme: &OperationalUiTheme,
    images: Option<&mut Assets<Image>>,
) {
    use ResourceKind::*;
    let pieces: &[(u8, u8, u8, u8)] = match key {
        StrategicControl::Resource(Country) => &[(1, 1, 2, 15), (3, 1, 13, 9)],
        StrategicControl::Notification(_) => &[(5, 1, 4, 8), (5, 11, 4, 3)],
        StrategicControl::Resource(kind) => {
            let Some(images) = images else {
                return;
            };
            let strokes: &[crate::counter_style::Stroke] = match kind {
                Manpower => &[
                    (8., 2., 12., 2.),
                    (12., 2., 13., 4.),
                    (13., 4., 12., 8.),
                    (12., 8., 10., 9.),
                    (10., 9., 8., 8.),
                    (8., 8., 7., 4.),
                    (7., 4., 8., 2.),
                    (7., 11., 3., 13.),
                    (3., 13., 2., 18.),
                    (2., 18., 18., 18.),
                    (18., 18., 17., 13.),
                    (17., 13., 13., 11.),
                    (13., 11., 10., 14.),
                    (10., 14., 7., 11.),
                ],
                Deployed => &[
                    (2., 3., 18., 3.),
                    (18., 3., 18., 14.),
                    (18., 14., 2., 14.),
                    (2., 14., 2., 3.),
                    (2., 3., 18., 14.),
                    (18., 3., 2., 14.),
                    (6., 17., 6., 18.),
                    (10., 17., 10., 18.),
                    (14., 17., 14., 18.),
                ],
                Supply => &[
                    (2., 5., 10., 2.),
                    (10., 2., 18., 5.),
                    (18., 5., 18., 15.),
                    (18., 15., 10., 18.),
                    (10., 18., 2., 15.),
                    (2., 15., 2., 5.),
                    (2., 5., 10., 8.),
                    (10., 8., 18., 5.),
                    (10., 8., 10., 18.),
                    (6., 4., 14., 7.),
                    (14., 7., 14., 11.),
                ],
                Civilian => &[
                    (2., 18., 2., 3.),
                    (2., 3., 5., 3.),
                    (5., 3., 5., 10.),
                    (5., 10., 11., 6.),
                    (11., 6., 11., 10.),
                    (11., 10., 18., 6.),
                    (18., 6., 18., 18.),
                    (18., 18., 2., 18.),
                    (6., 13., 6., 14.),
                    (10., 13., 10., 14.),
                    (14., 13., 14., 14.),
                ],
                Military => &[
                    (10., 2., 18., 5.),
                    (18., 5., 17., 13.),
                    (17., 13., 10., 18.),
                    (10., 18., 3., 13.),
                    (3., 13., 2., 5.),
                    (2., 5., 10., 2.),
                    (6., 8., 10., 11.),
                    (10., 11., 14., 8.),
                    (6., 11., 10., 14.),
                    (10., 14., 14., 11.),
                ],
                Country => return,
            };
            let icon = images.add(crate::counter_style::glyph_image(UVec2::splat(20), strokes));
            parent.spawn((
                AccountIcon,
                ImageNode::new(icon).with_color(theme.accent),
                widgets::icon(19.),
                FocusPolicy::Pass,
            ));
            return;
        }
    };
    parent
        .spawn((
            Node {
                width: px(16.),
                height: px(16.),
                flex_shrink: 0.,
                ..default()
            },
            FocusPolicy::Pass,
        ))
        .insert(AccountIcon)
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

fn fit_icons(hud: Res<HudLayout>, mut icons: Query<&mut Node, With<AccountIcon>>) {
    let target = if hud
        .strip
        .rect(TopControl::Designer)
        .is_some_and(|r| r.width() >= 100.)
    {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut icons {
        if node.display != target {
            node.display = target;
        }
    }
}

/// Keep the visible rail in sync while ordinary map systems are suspended.
/// Production itself remains reachable to toggle the dock closed.
fn workspace_buttons(
    resources: Res<NationalToolbar>,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    industry: Option<Res<crate::industry::Industry>>,
    groups: Option<Res<crate::battle_groups::BattleGroupUi>>,
    mut buttons: Query<(
        &TopControl,
        &Interaction,
        &mut UiButtonEnabled,
        &mut BackgroundColor,
    )>,
) {
    let open = !crate::industry::inactive(industry);
    let available = resources.faction().is_some()
        && !hud.menu_open
        && !groups.is_some_and(|g| g.blocks_simulation());
    for (role, interaction, mut enabled, mut color) in &mut buttons {
        let active = match role {
            TopControl::Designer => false,
            TopControl::Strategic(StrategicControl::Resource(kind))
                if resources.equipment_counter().is_some()
                    && matches!(kind, ResourceKind::Civilian | ResourceKind::Military) =>
            {
                *kind == ResourceKind::Military && open
            }
            _ => continue,
        };
        let allowed = available && (!open || active);
        if enabled.0 != allowed {
            enabled.0 = allowed;
        }
        color.set_if_neq(BackgroundColor(theme.button_color(
            *interaction,
            allowed,
            active,
        )));
    }
}

fn refresh(
    sim: Res<SimulationResource>,
    policy: Option<Res<CombatVisibilityPolicy>>,
    mut resources: ResMut<NationalToolbar>,
    mut notifications: ResMut<Notifications>,
) {
    if resources.bypass_change_detection().refresh(&sim) {
        resources.set_changed();
    }
    if notifications
        .bypass_change_detection()
        .refresh(&sim, policy.as_deref().copied().unwrap_or_default())
    {
        notifications.set_changed();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn display(
    mut commands: Commands,
    resources: Res<NationalToolbar>,
    notifications: Res<Notifications>,
    hud: Res<HudLayout>,
    theme: Res<OperationalUiTheme>,
    mut labels: Query<(&CounterText, &mut Text), Without<CounterTitle>>,
    mut titles: Query<(&CounterTitle, &mut Text)>,
    mut colours: Query<&mut BackgroundColor, With<CountryColour>>,
    mut buttons: Query<
        (
            Entity,
            &StrategicControl,
            Has<crate::industry::Action>,
            &Interaction,
            &mut UiButtonEnabled,
            &mut BackgroundColor,
            &mut Node,
        ),
        Without<CountryColour>,
    >,
) {
    let industry = resources.equipment_counter().is_some();
    if resources.is_changed() || notifications.is_changed() {
        for (kind, mut title) in &mut titles {
            let label = match (kind.0, industry) {
                (ResourceKind::Civilian, true) => "EQUIPMENT",
                (ResourceKind::Military, true) => "PRODUCTION",
                (ResourceKind::Civilian, false) => "CIV · IDLE",
                (ResourceKind::Military, false) => "MILITARY",
                _ => continue,
            };
            if title.as_str() != label {
                title.0 = label.into();
            }
        }
        for (key, mut text) in &mut labels {
            let label = key
                .0
                .text(&resources, &notifications)
                .map_or("", |(v, _)| v);
            if label != text.as_str() {
                text.0 = label.to_owned();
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
    for (id, key, bound, interaction, mut enabled, mut colour, mut node) in &mut buttons {
        let shortcut = match key {
            StrategicControl::Resource(ResourceKind::Civilian) => {
                Some(crate::industry::Action::Inspect)
            }
            StrategicControl::Resource(ResourceKind::Military) => {
                Some(crate::industry::Action::Open)
            }
            _ => None,
        };
        if let Some(action) = shortcut
            && industry != bound
        {
            if industry {
                commands.entity(id).remove::<HudAction>().insert(action);
            } else {
                commands
                    .entity(id)
                    .remove::<crate::industry::Action>()
                    .insert(HudAction::Details(key.destination()));
            }
        }
        let visible = key.text(&resources, &notifications).is_some();
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if enabled.0 != visible && !(industry && shortcut.is_some() && bound) {
            enabled.0 = visible;
        }
        if shortcut.is_some() && industry {
            // The active workspace remains interactive during its own pause.
            continue;
        }
        let selected = match key {
            StrategicControl::Notification(NotificationKind::IndependentCommands) => {
                hud.visible(HudPanel::Assignment) || hud.visible(HudPanel::CommandTray)
            }
            _ => hud.visible(HudPanel::Personnel),
        };
        let status = match key {
            StrategicControl::Resource(kind) => resources.counter(*kind).and_then(|c| c.status),
            _ => None,
        };
        let normal = if *interaction == Interaction::None
            && !selected
            && matches!(key, StrategicControl::Notification(_))
        {
            Color::srgb_u8(69, 56, 40)
        } else if status == Some("Inactive") && *interaction == Interaction::None && !selected {
            theme.button_disabled
        } else if *interaction == Interaction::None && !selected {
            theme.surface
        } else {
            theme.button_color(*interaction, visible, selected)
        };
        colour.set_if_neq(BackgroundColor(normal));
    }
}
