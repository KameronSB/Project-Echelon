//! Small retained primitives. Their entities are presentation slots only.
use super::*;
use bevy::ui::FocusPolicy;
mod backdrop;
pub(crate) use backdrop::chart;

/// Presentation intent shared by the national accounts and formation editor.
/// Keep the foreground, hover face and disabled state in one place.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tone {
    #[default]
    Normal,
    Active,
    Primary,
    Danger,
}

impl Tone {
    pub(crate) fn color(
        self,
        theme: &OperationalUiTheme,
        interaction: Interaction,
        enabled: bool,
    ) -> Color {
        match self {
            Self::Primary => theme.primary(interaction, enabled),
            Self::Danger if enabled && interaction == Interaction::Hovered => RED,
            _ => theme.button_color(interaction, enabled, self == Self::Active),
        }
    }

    pub(crate) fn ink(self, theme: &OperationalUiTheme, enabled: bool) -> Color {
        match self {
            _ if !enabled => theme.disabled_tint,
            Self::Primary => GRAPHITE,
            Self::Active => theme.focus,
            Self::Danger => theme.critical,
            Self::Normal => theme.text,
        }
    }

    pub(crate) fn button(self) -> Node {
        Node {
            min_height: px(30.),
            padding: UiRect::axes(px(8.), px(4.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            column_gap: px(6.),
            border: UiRect::bottom(px(if self == Self::Active { 2. } else { 0. })),
            ..default()
        }
    }
}

/// Wrap complete controls onto the next line in narrow panels.
pub(crate) fn row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        flex_wrap: FlexWrap::Wrap,
        flex_shrink: 0.,
        column_gap: px(gap),
        row_gap: px(gap),
        ..default()
    }
}

pub(crate) fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.,
        min_width: px(0.),
        row_gap: px(gap),
        ..default()
    }
}

/// Base for docked panels and centred popups. The caller supplies its bounds.
pub(crate) fn panel() -> Node {
    Node {
        padding: UiRect::all(px(12.)),
        border: UiRect::all(px(1.)),
        ..column(8.)
    }
}

pub(crate) fn icon(size: f32) -> Node {
    Node {
        width: px(size),
        height: px(size),
        flex_shrink: 0.,
        ..default()
    }
}

/// Use the existing OFL face for player text. A deliberately technical display
/// can retain the narrower debug face by opting out on its own text entity.
#[derive(Component)]
pub(crate) struct Technical;

pub(super) fn style_new(
    font: Option<Res<crate::oob_panel::BrowserFont>>,
    theme: Res<OperationalUiTheme>,
    mut added: Query<&mut TextFont, (Added<TextFont>, Without<Technical>)>,
    mut buttons: Query<&mut Node, Added<Button>>,
) {
    if let Some(font) = font {
        for mut face in &mut added {
            if face.font == default() {
                face.font = font.0.clone().into();
            }
            if matches!(face.font_size,FontSize::Px(n) if n>=17.) && face.weight == default() {
                face.weight = bevy::text::FontWeight::SEMIBOLD;
            }
        }
    }
    for mut node in &mut buttons {
        if node.border_radius == default() {
            node.border_radius = BorderRadius::all(px(theme.corner));
        }
    }
}

pub(crate) fn label(size: f32, weight: u16) -> TextFont {
    TextFont {
        font_size: FontSize::Px(size),
        weight: bevy::text::FontWeight(weight),
        ..default()
    }
}

/// A section heading and a short brass rule share one baseline.
pub(crate) fn heading(p: &mut ChildSpawnerCommands, title: &str, theme: &OperationalUiTheme) {
    p.spawn(Node {
        align_items: AlignItems::Center,
        column_gap: px(theme.spacing),
        flex_shrink: 0.,
        min_height: px(26.),
        ..default()
    })
    .with_children(|p| {
        p.spawn((
            Node {
                width: px(3.),
                height: px(16.),
                ..default()
            },
            BackgroundColor(theme.accent),
        ));
        p.spawn((
            Text::new(title),
            label(theme.heading_size, 620),
            TextColor(theme.text),
        ));
    });
}

/// Original service cap, face, collar and shoulder silhouettes, drawn in UI
/// coordinates. The neutral emblem conveys no invented officer identity.
pub(crate) fn portrait(parent: &mut ChildSpawnerCommands, size: f32) -> Entity {
    parent
        .spawn((
            Node {
                flex_shrink: 0.,
                width: px(size),
                height: px(size * 1.17),
                overflow: Overflow::clip(),
                border_radius: BorderRadius::all(px(3)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(73, 91, 99)),
            FocusPolicy::Pass,
        ))
        .with_children(|p| {
            let coat = Color::srgb_u8(21, 35, 46);
            let shade = Color::srgb_u8(38, 54, 63);
            let stone = Color::srgb_u8(147, 156, 151);
            for (x, y, w, h, r, c) in [
                (7, 4, 86, 85, 50, Color::srgb_u8(83, 104, 114)),
                (39, 49, 22, 27, 4, stone),
                (28, 29, 44, 17, 50, stone),
                (32, 16, 36, 43, 46, Color::srgb_u8(190, 190, 173)),
                (25, 10, 50, 21, 42, coat),
                (32, 23, 36, 8, 5, shade),
                (30, 29, 40, 5, 40, GRAPHITE),
                (47, 18, 6, 6, 40, BRASS),
                (-2, 67, 104, 62, 43, coat),
                (27, 62, 46, 16, 35, coat),
                (38, 65, 24, 14, 50, stone),
                (46, 69, 8, 23, 8, shade),
                (11, 77, 18, 3, 10, BRASS),
                (71, 77, 18, 3, 10, BRASS),
            ] {
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(x as f32),
                        top: percent(y as f32),
                        width: percent(w as f32),
                        height: percent(h as f32),
                        border_radius: BorderRadius::all(percent(r as f32)),
                        ..default()
                    },
                    BackgroundColor(c),
                    FocusPolicy::Pass,
                ));
            }
        })
        .id()
}

pub(crate) fn meter(parent: &mut ChildSpawnerCommands, color: Color, width: Val) -> Entity {
    let mut inner = Entity::PLACEHOLDER;
    parent
        .spawn((
            Node {
                height: px(5.),
                width,
                flex_shrink: 0.,
                border_radius: BorderRadius::all(px(2)),
                ..default()
            },
            BackgroundColor(GRAPHITE),
            FocusPolicy::Pass,
        ))
        .with_children(|p| {
            inner = p
                .spawn((
                    Node {
                        width: px(0),
                        height: percent(100.),
                        border_radius: BorderRadius::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(color),
                    FocusPolicy::Pass,
                ))
                .id();
        });
    inner
}

pub(crate) fn fill(node: &mut Node, value: Option<f32>) {
    let width = percent(100. * value.filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 1.));
    if node.width != width {
        node.width = width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_tones_keep_disabled_controls_quiet_even_on_hover() {
        let theme = OperationalUiTheme::default();
        for tone in [Tone::Normal, Tone::Active, Tone::Danger, Tone::Primary] {
            assert_eq!(
                tone.color(&theme, Interaction::Hovered, false),
                theme.button_disabled
            );
            assert_eq!(tone.ink(&theme, false), theme.disabled_tint);
            assert_eq!(tone.button().min_height, px(30.));
        }
        assert_eq!(Tone::Primary.ink(&theme, true), GRAPHITE);
        assert_eq!(Tone::Active.ink(&theme, true), theme.focus);
    }
    #[test]
    fn unavailable_and_bad_samples_never_show_full_readiness() {
        let mut node = Node::default();
        for (n, p) in [
            (None, 0.),
            (Some(f32::NAN), 0.),
            (Some(-1.), 0.),
            (Some(0.6), 60.),
            (Some(3.), 100.),
        ] {
            fill(&mut node, n);
            assert!(matches!(node.width,Val::Percent(x) if (x-p).abs()<0.001));
        }
    }
}
