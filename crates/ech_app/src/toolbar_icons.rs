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

pub(super) fn spawn_icon(parent: &mut ChildSpawnerCommands, icon: CommandIcon) {
    parent
        .spawn((
            Node {
                width: px(28.),
                height: px(28.),
                ..default()
            },
            FocusPolicy::Pass,
        ))
        .with_children(|drawing| {
            for (x1, y1, x2, y2) in icon.strokes() {
                let delta = Vec2::new(x2 - x1, y2 - y1);
                drawing.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px((x1 + x2 - delta.length()) / 2.),
                        top: px((y1 + y2) / 2. - 1.),
                        width: px(delta.length()),
                        height: px(2.),
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::radians(delta.y.atan2(delta.x))),
                    BackgroundColor(Color::WHITE),
                    FocusPolicy::Pass,
                ));
            }
        });
}
