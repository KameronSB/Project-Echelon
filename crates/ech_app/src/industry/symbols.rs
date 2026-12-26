//! Original, small silhouettes drawn from rectangles in a 32 × 24 design grid.
use super::*;
use crate::ui_theme::{GRAPHITE, widgets};
use bevy::ui::FocusPolicy;
use ech_sim::EquipmentFamily::*;

fn block(p: &mut ChildSpawnerCommands, [x, y, w, h]: [u8; 4], c: Color) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: percent(f32::from(x) * 100. / 32.),
            top: percent(f32::from(y) * 100. / 24.),
            width: percent(f32::from(w) * 100. / 32.),
            height: percent(f32::from(h) * 100. / 24.),
            ..default()
        },
        BackgroundColor(c),
        FocusPolicy::Pass,
    ));
}

/// The central wall changes colour with the slot's assignment.
pub(super) fn factory(p: &mut ChildSpawnerCommands) -> Entity {
    let mut wall = Entity::PLACEHOLDER;
    p.spawn((
        Node {
            width: px(21.),
            height: px(16.),
            flex_shrink: 0.,
            ..default()
        },
        FocusPolicy::Pass,
    ))
    .with_children(|p| {
        for rect in [[2, 1, 5, 15], [10, 7, 5, 8], [18, 9, 11, 6]] {
            block(p, rect, crate::ui_theme::IVORY);
        }
        wall = p
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(8.),
                    left: px(1.),
                    width: px(19.),
                    height: px(8.),
                    ..default()
                },
                BackgroundColor::default(),
                FocusPolicy::Pass,
            ))
            .with_children(|p| {
                for x in [4, 13, 22] {
                    block(p, [x, 7, 5, 8], GRAPHITE);
                }
            })
            .id();
    });
    wall
}

pub(super) fn product(p: &mut ChildSpawnerCommands, model: Option<EquipmentFamily>, tint: Color) {
    let rects: &[[u8; 4]] = match model {
        Some(InfantryEquipment | MachineGun) => &[
            [1, 11, 7, 6],
            [7, 9, 14, 5],
            [21, 9, 10, 2],
            [13, 13, 4, 5],
            [16, 6, 2, 3],
            [28, 7, 2, 3],
        ],
        Some(LightTank | ArmouredCar) => &[
            [2, 13, 26, 6],
            [5, 11, 18, 2],
            [8, 6, 12, 5],
            [19, 7, 12, 2],
            [6, 19, 18, 2],
        ],
        Some(Truck) => &[
            [2, 6, 15, 10],
            [19, 8, 6, 8],
            [24, 12, 5, 4],
            [5, 17, 5, 4],
            [21, 17, 5, 4],
        ],
        Some(Medical) => &[[12, 2, 8, 20], [5, 8, 22, 8]],
        Some(Communications) => &[[5, 7, 22, 14], [23, 2, 2, 6], [9, 4, 8, 2]],
        Some(Headquarters) => &[[6, 2, 2, 20], [8, 3, 18, 9], [4, 20, 6, 2]],
        Some(Observation | Reconnaissance) => &[
            [5, 6, 7, 10],
            [20, 6, 7, 10],
            [12, 11, 8, 4],
            [3, 15, 11, 4],
            [18, 15, 11, 4],
        ],
        Some(Engineering | Maintenance | FieldRepair) => &[
            [7, 3, 4, 10],
            [17, 3, 4, 10],
            [10, 9, 9, 5],
            [12, 14, 4, 8],
            [24, 11, 3, 11],
        ],
        Some(
            Mortar | LightArtillery | MediumArtillery | HeavyArtillery | SuperHeavyArtillery
            | LightAntiTank | HeavyAntiTank | LightAntiAir | HeavyAntiAir,
        ) => &[
            [2, 17, 9, 2],
            [8, 13, 14, 4],
            [12, 10, 12, 4],
            [18, 7, 9, 3],
            [23, 4, 7, 3],
            [10, 16, 8, 5],
        ],
        Some(Logistics) | None => &[[3, 5, 26, 4], [4, 10, 10, 10], [17, 10, 11, 10]],
    };
    p.spawn((
        Node {
            height: px(24.),
            ..widgets::icon(32.)
        },
        BackgroundColor(GRAPHITE),
        FocusPolicy::Pass,
    ))
    .with_children(|p| {
        for &r in rects {
            block(p, r, tint);
        }
    });
}
