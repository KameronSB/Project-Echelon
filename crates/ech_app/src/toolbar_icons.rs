//! Fixed UI strokes, authored in a 28 px square. No font glyphs or simulation data.
use bevy::{prelude::*, ui::FocusPolicy};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CommandIcon {
    Units,
    Corps,
    Front,
    Offensive,
    Cautious,
    Balanced,
    Aggressive,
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
