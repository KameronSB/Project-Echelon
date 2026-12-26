//! One raster per original tactical mark. A reusable image includes its
//! echelon, so a platoon or company never needs its own simulation entity.
use super::*;
use crate::counter_style::{Stroke, glyph_image, symbol_strokes};
use ech_sim::SupportSize;
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::designer) struct Marks {
    battalions: BTreeMap<BattalionType, Handle<Image>>,
    support: BTreeMap<(CompanyKind, u8), Handle<Image>>,
    lock: Option<Handle<Image>>,
}

fn tactical(mut lines: Vec<Stroke>, size: SupportSize) -> Image {
    for line in &mut lines {
        line.1 += 5.;
        line.3 += 5.;
    }
    match size {
        SupportSize::Platoon => lines.extend([6., 9., 12.].map(|x| (x, 2., x, 2.))),
        SupportSize::Company => lines.push((9., 1., 9., 3.5)),
        SupportSize::Battalion => lines.extend([7., 11.].map(|x| (x, 1., x, 3.5))),
    }
    glyph_image(UVec2::new(18, 17), &lines)
}

fn support(kind: CompanyKind) -> Vec<Stroke> {
    use CompanyKind::*;
    let mut s = vec![
        (1., 1., 17., 1.),
        (1., 1., 1., 11.),
        (1., 11., 17., 11.),
        (17., 11., 17., 1.),
    ];
    let mark: &[Stroke] = match kind {
        AntiTank => &[(3., 10., 9., 2.), (9., 2., 15., 10.)],
        AntiAir => &[(3., 9., 6., 5.), (6., 5., 12., 5.), (12., 5., 15., 9.)],
        Mortar => &[(4., 9., 14., 9.), (8., 9., 12., 3.), (10., 3., 13., 4.)],
        Reconnaissance => &[(2., 10., 16., 2.)],
        Signals => &[(4., 9., 8., 3.), (8., 3., 10., 9.), (10., 9., 14., 3.)],
        Telephone => &[(4., 3., 6., 8.), (6., 8., 12., 8.), (12., 8., 14., 3.)],
        Medical => &[(9., 3., 9., 9.), (5., 6., 13., 6.)],
        Supply => &[(3., 6., 15., 6.), (11., 3., 15., 6.), (11., 9., 15., 6.)],
        Transport => &[(3., 6., 15., 6.), (5., 8., 6., 8.), (12., 8., 13., 8.)],
        Maintenance => &[(6., 3., 12., 9.), (6., 3., 4., 5.), (12., 9., 14., 7.)],
        FieldRepair => &[(6., 8., 12., 3.), (6., 3., 12., 8.), (4., 9., 14., 9.)],
        Engineers => &[
            (4., 8., 4., 4.),
            (4., 4., 14., 4.),
            (9., 4., 9., 8.),
            (14., 4., 14., 8.),
        ],
        ArtilleryObservation => &[(2., 10., 16., 2.), (6., 4., 7., 4.)],
        HqStaff => &[(5., 3., 5., 9.), (5., 6., 12., 6.), (12., 3., 12., 9.)],
        HeavyMachineGun => &[
            (9., 9., 9., 3.),
            (5., 6., 13., 6.),
            (6., 4., 9., 2.),
            (9., 2., 12., 4.),
        ],
        MilitaryPolice => &[
            (4., 9., 4., 3.),
            (4., 3., 9., 7.),
            (9., 7., 14., 3.),
            (14., 3., 14., 9.),
        ],
    };
    s.extend_from_slice(mark);
    s
}

impl Marks {
    pub(super) fn prepare(&mut self, assets: &mut Assets<Image>) {
        if self.lock.is_some() {
            return;
        }
        let lock = &[
            (5., 8., 5., 15.),
            (5., 15., 13., 15.),
            (13., 15., 13., 8.),
            (13., 8., 5., 8.),
            (6., 8., 6., 4.),
            (6., 4., 9., 2.),
            (9., 2., 12., 4.),
            (12., 4., 12., 8.),
            (9., 11., 9., 12.),
        ];
        self.lock = Some(assets.add(glyph_image(UVec2::new(18, 17), lock)));
        for k in TemplateBattalion::choices() {
            self.battalions.insert(
                k,
                assets.add(tactical(symbol_strokes(k.into()), SupportSize::Battalion)),
            );
        }
        for k in CompanyKind::ALL {
            for size in [
                SupportSize::Platoon,
                SupportSize::Company,
                SupportSize::Battalion,
            ] {
                self.support
                    .insert((k, size as u8), assets.add(tactical(support(k), size)));
            }
        }
    }

    pub(super) fn draw(
        &self,
        p: &mut ChildSpawnerCommands,
        action: Action,
        ed: &Editor,
        width: f32,
        color: Color,
    ) {
        let mark = match action {
            Action::Add(kind) => self.battalions.get(&kind),
            Action::Company(kind) => self.support.get(&(kind, SupportSize::Company as u8)),
            Action::Slot(id, support, index) => ed
                .draft
                .as_ref()
                .and_then(|d| d.groups.iter().find(|g| g.id == id))
                .and_then(|g| match model::target_at(g, support, index)? {
                    Target::Company(i) => g
                        .companies
                        .get(i)
                        .and_then(|c| self.support.get(&(c.kind, c.size() as u8))),
                    Target::Battalion(i) => g
                        .battalions
                        .get(i)
                        .and_then(|b| self.battalions.get(&b.kind)),
                }),
            _ => self.lock.as_ref(),
        };
        if let Some(mark) = mark {
            p.spawn((
                ImageNode {
                    color,
                    ..ImageNode::new(mark.clone())
                },
                Node {
                    width: px(width),
                    height: px(width * 17. / 18.),
                    flex_shrink: 0.,
                    ..default()
                },
                FocusPolicy::Pass,
            ));
        }
    }
}
