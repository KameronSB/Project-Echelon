//! Fixed UI strokes, authored in a 28 px square. No font glyphs or simulation data.
use bevy::{prelude::*, ui::FocusPolicy};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CommandIcon {
    Role(crate::offensive::RoleFilter),
    SelectReserves,
    SelectWaiting,
    Details,
    Units,
    Corps,
    Front,
    Offensive,
    Cautious,
    Balanced,
    Aggressive,
    NoReserve,
    AutoReserve,
    TenPercentReserve,
    TwentyPercentReserve,
    ThirtyPercentReserve,
    NoExploitation,
    LimitedExploitation,
    Execute,
    Pause,
    Resume,
    Stop,
    Edit,
    Delete,
    Close,
    Defence,
    Fallback,
    Hold,
    Capture,
    Relocate,
    Redeploy,
    Hierarchy,
    Confirm,
}

type Stroke = (f32, f32, f32, f32);

impl CommandIcon {
    pub(super) fn strokes(self) -> Vec<Stroke> {
        let mut lines = Vec::new();
        let mut rectangle = |x: f32, y: f32, w: f32, h: f32| {
            lines.extend([
                (x, y, x + w, y),
                (x + w, y, x + w, y + h),
                (x + w, y + h, x, y + h),
                (x, y + h, x, y),
            ]);
        };
        match self {
            Self::Defence => {
                lines.extend([
                    (4., 4., 24., 4.),
                    (4., 4., 6., 19.),
                    (6., 19., 14., 25.),
                    (14., 25., 22., 19.),
                    (22., 19., 24., 4.),
                    (14., 4., 14., 25.),
                    (5., 11., 23., 11.),
                ]);
            }
            Self::Hold | Self::Capture => {
                lines.extend([(5., 25., 5., 4.), (5., 4., 22., 7.), (22., 7., 5., 13.)]);
                if self == Self::Hold {
                    lines.push((2., 25., 15., 25.));
                } else {
                    lines.extend([
                        (10., 20., 25., 20.),
                        (19., 14., 25., 20.),
                        (19., 26., 25., 20.),
                    ]);
                }
            }
            Self::Fallback => lines.extend([
                (3., 23., 25., 23.),
                (8., 20., 3., 23.),
                (8., 26., 3., 23.),
                (8., 4., 8., 15.),
                (8., 15., 16., 15.),
                (16., 15., 16., 9.),
                (16., 9., 25., 9.),
            ]),
            Self::Redeploy => {
                // Paired chevrons distinguish transport from the single move arrow.
                lines.extend([
                    (2., 7., 9., 14.),
                    (9., 14., 2., 21.),
                    (12., 7., 19., 14.),
                    (19., 14., 12., 21.),
                    (25., 5., 25., 23.),
                ]);
            }
            Self::Relocate => {
                rectangle(2., 15., 9., 9.);
                rectangle(17., 3., 9., 9.);
                lines.extend([
                    (11., 23., 23., 23.),
                    (23., 23., 23., 14.),
                    (20., 17., 23., 14.),
                    (26., 17., 23., 14.),
                ]);
            }
            Self::Hierarchy => {
                rectangle(10., 2., 8., 6.);
                rectangle(2., 18., 8., 6.);
                rectangle(18., 18., 8., 6.);
                lines.extend([
                    (14., 8., 14., 13.),
                    (6., 13., 22., 13.),
                    (6., 13., 6., 18.),
                    (22., 13., 22., 18.),
                ]);
            }
            Self::Confirm => lines.extend([(3., 14., 10., 21.), (10., 21., 25., 5.)]),
            Self::Role(role) => {
                use crate::offensive::RoleFilter;
                // A corner frame means highlight; internal strokes give role identity.
                lines.extend([
                    (2., 8., 2., 2.),
                    (2., 2., 8., 2.),
                    (20., 26., 26., 26.),
                    (26., 26., 26., 20.),
                ]);
                lines.extend(match role {
                    RoleFilter::All => vec![
                        (7., 7., 21., 21.),
                        (7., 21., 21., 7.),
                        (14., 5., 14., 23.),
                        (5., 14., 23., 14.),
                    ],
                    RoleFilter::Hold => {
                        vec![(8., 6., 8., 22.), (20., 6., 20., 22.), (8., 14., 20., 14.)]
                    }
                    RoleFilter::Attack => vec![
                        (8., 22., 14., 6.),
                        (14., 6., 20., 22.),
                        (10., 16., 18., 16.),
                    ],
                    RoleFilter::Support => vec![
                        (20., 6., 8., 6.),
                        (8., 6., 8., 14.),
                        (8., 14., 20., 14.),
                        (20., 14., 20., 22.),
                        (20., 22., 8., 22.),
                    ],
                    RoleFilter::Reserve => vec![
                        (8., 22., 8., 6.),
                        (8., 6., 20., 6.),
                        (20., 6., 20., 14.),
                        (20., 14., 8., 14.),
                        (12., 14., 20., 22.),
                    ],
                    RoleFilter::Exploiting => vec![
                        (20., 6., 8., 6.),
                        (8., 6., 8., 22.),
                        (8., 22., 20., 22.),
                        (8., 14., 18., 14.),
                    ],
                });
            }
            Self::SelectReserves | Self::SelectWaiting => {
                rectangle(3., 3., 15., 11.);
                if self == Self::SelectReserves {
                    rectangle(7., 7., 15., 11.);
                }
                lines.extend([
                    (15., 14., 16., 26.),
                    (15., 14., 26., 20.),
                    (26., 20., 16., 26.),
                ]);
            }
            Self::Details => {
                rectangle(4., 3., 20., 22.);
                lines.extend([(8., 8., 20., 8.), (8., 13., 17., 13.), (8., 18., 14., 18.)]);
            }
            Self::NoReserve
            | Self::AutoReserve
            | Self::TenPercentReserve
            | Self::TwentyPercentReserve
            | Self::ThirtyPercentReserve => {
                rectangle(3., 4., 18., 10.);
                lines.extend([(7., 2., 25., 2.), (25., 2., 25., 11.)]);
                match self {
                    Self::NoReserve => lines.extend([(8., 18., 20., 26.), (8., 26., 20., 18.)]),
                    Self::AutoReserve => lines.extend([
                        (8., 26., 14., 17.),
                        (14., 17., 20., 26.),
                        (11., 22., 17., 22.),
                    ]),
                    _ => {
                        lines.extend([
                            (18., 18., 24., 18.),
                            (24., 18., 24., 26.),
                            (24., 26., 18., 26.),
                            (18., 26., 18., 18.),
                        ]);
                        match self {
                            Self::TenPercentReserve => lines.extend([
                                (7., 20., 11., 18.),
                                (11., 18., 11., 26.),
                                (7., 26., 15., 26.),
                            ]),
                            Self::TwentyPercentReserve => lines.extend([
                                (6., 18., 14., 18.),
                                (14., 18., 14., 22.),
                                (14., 22., 6., 22.),
                                (6., 22., 6., 26.),
                                (6., 26., 14., 26.),
                            ]),
                            Self::ThirtyPercentReserve => lines.extend([
                                (6., 18., 14., 18.),
                                (14., 18., 14., 26.),
                                (6., 22., 14., 22.),
                                (6., 26., 14., 26.),
                            ]),
                            _ => {}
                        }
                    }
                }
            }
            Self::NoExploitation | Self::LimitedExploitation => {
                lines.extend([
                    (3., 24., 25., 24.),
                    (14., 22., 14., 7.),
                    (8., 13., 14., 7.),
                    (14., 7., 20., 13.),
                ]);
                if self == Self::NoExploitation {
                    lines.extend([(4., 4., 24., 24.), (4., 24., 24., 4.)]);
                } else {
                    lines.extend([(4., 3., 11., 3.), (17., 3., 24., 3.)]);
                }
            }
            Self::Cautious => {
                lines.extend([
                    (5., 5., 23., 5.),
                    (23., 5., 21., 18.),
                    (21., 18., 14., 25.),
                    (14., 25., 7., 18.),
                    (7., 18., 5., 5.),
                    (10., 13., 18., 13.),
                ]);
            }
            Self::Balanced | Self::Aggressive => {
                lines.extend([
                    (5., 22., 23., 22.),
                    (14., 20., 14., 5.),
                    (7., 12., 14., 5.),
                    (14., 5., 21., 12.),
                ]);
                if self == Self::Aggressive {
                    lines.extend([(7., 19., 14., 12.), (14., 12., 21., 19.)]);
                } else {
                    lines.push((5., 25., 23., 25.));
                }
            }
            Self::Units => {
                rectangle(9., 4., 15., 11.);
                rectangle(3., 12., 15., 11.);
                lines.extend([(3., 12., 18., 23.), (3., 23., 18., 12.)]);
            }
            Self::Corps => {
                rectangle(3., 8., 14., 11.);
                lines.extend([
                    (7., 5., 20., 5.),
                    (20., 5., 20., 13.),
                    (7., 19., 7., 24.),
                    (16., 20., 26., 20.),
                    (21., 15., 21., 25.),
                ]);
            }
            Self::Front | Self::Offensive => {
                lines.extend([
                    (3., 20., 25., 20.),
                    (5., 20., 5., 25.),
                    (14., 20., 14., 25.),
                    (23., 20., 23., 25.),
                ]);
                if self == Self::Offensive {
                    lines.extend([(14., 20., 14., 3.), (8., 9., 14., 3.), (14., 3., 20., 9.)]);
                } else {
                    lines.extend([
                        (3., 14., 9., 14.),
                        (11., 14., 17., 14.),
                        (19., 14., 25., 14.),
                    ]);
                }
            }
            Self::Execute | Self::Resume => {
                lines.extend([(8., 4., 23., 14.), (23., 14., 8., 24.), (8., 24., 8., 4.)]);
                if self == Self::Resume {
                    lines.push((3., 5., 3., 23.));
                }
            }
            Self::Pause => {
                rectangle(5., 5., 5., 18.);
                rectangle(18., 5., 5., 18.);
            }
            Self::Stop => {
                rectangle(6., 6., 16., 16.);
            }
            Self::Edit => {
                lines.extend([
                    (5., 18., 18., 5.),
                    (18., 5., 23., 10.),
                    (23., 10., 10., 23.),
                    (10., 23., 4., 24.),
                    (4., 24., 5., 18.),
                    (15., 8., 20., 13.),
                ]);
            }
            Self::Delete => {
                lines.extend([
                    (4., 7., 24., 7.),
                    (10., 3., 18., 3.),
                    (7., 7., 8., 24.),
                    (8., 24., 20., 24.),
                    (20., 24., 21., 7.),
                    (11., 11., 12., 20.),
                    (17., 11., 16., 20.),
                ]);
            }
            Self::Close => {
                lines.extend([(24., 14., 4., 14.), (4., 14., 11., 7.), (4., 14., 11., 21.)]);
            }
        }
        lines
    }
}

#[derive(Component)]
pub(super) struct Ink(Color);

/// Muted symbols distinguish unavailable tools, including at narrow scales.
pub(super) fn tint(
    buttons: Query<&super::ToolbarButtonState, Changed<super::ToolbarButtonState>>,
    symbols: Query<(&ChildOf, &Ink, &Children)>,
    mut strokes: Query<&mut BackgroundColor>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
) {
    if buttons.is_empty() {
        return;
    }
    for (button, ink, lines) in &symbols {
        if let Ok(state) = buttons.get(button.parent()) {
            let color = if state.enabled { ink.0 } else { theme.muted };
            for line in lines.iter() {
                if let Ok(mut stroke) = strokes.get_mut(line) {
                    stroke.set_if_neq(BackgroundColor(color));
                }
            }
        }
    }
}

pub(super) fn spawn_icon(parent: &mut ChildSpawnerCommands, icon: CommandIcon) {
    spawn_at(parent, icon, 28.0, Color::WHITE);
}

pub(super) fn spawn_at(
    parent: &mut ChildSpawnerCommands,
    icon: CommandIcon,
    size: f32,
    color: Color,
) {
    let scale = size / 28.;
    parent
        .spawn((
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            Ink(color),
            FocusPolicy::Pass,
        ))
        .with_children(|drawing| {
            for (x1, y1, x2, y2) in icon.strokes() {
                let delta = Vec2::new(x2 - x1, y2 - y1);
                drawing.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(scale * (x1 + x2 - delta.length()) / 2.),
                        top: px(scale * (y1 + y2) / 2. - 0.9),
                        width: px(scale * delta.length()),
                        height: px(1.8),
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::radians(delta.y.atan2(delta.x))),
                    BackgroundColor(color),
                    FocusPolicy::Pass,
                ));
            }
        });
}
