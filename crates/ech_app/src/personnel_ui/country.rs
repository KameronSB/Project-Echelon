//! Retained national ledger. Each bar compares actual staffing with that
//! category's establishment, never with another country's pool or a capacity.
use super::*;
use crate::ui_theme::widgets::{fill, heading, meter};

#[derive(Clone, Copy)]
pub(super) enum Field {
    Raw,
    Losses,
    Supply,
    Factories,
    Reserve(usize),
    Staffing(usize),
}

#[derive(Component)]
pub(super) struct StaffingBar(usize);

#[derive(Default)]
pub(crate) struct Ledger {
    raw: String,
    losses: String,
    supply: String,
    factories: String,
    reserve: [String; 3],
    staffing: [String; 3],
    fractions: [Option<f32>; 3],
}

impl Ledger {
    pub(super) fn describe(&self, key: Field) -> String {
        match key {
            Field::Raw => self.raw.clone(),
            Field::Losses => self.losses.clone(),
            Field::Supply => self.supply.clone(),
            Field::Factories => self.factories.clone(),
            Field::Reserve(i) => self.reserve.get(i).cloned().unwrap_or_default(),
            Field::Staffing(i) => self.staffing.get(i).cloned().unwrap_or_default(),
        }
    }
}

pub(crate) fn country_summary(state: &ech_sim::GameState, owner: CountryId) -> Ledger {
    let mut view = Ledger::default();
    let Some(country) = state.country(owner) else {
        return view;
    };
    if let Some(pools) = state.country_personnel_pools(owner) {
        let staffed = state.country_personnel_summary(owner);
        view.raw = format!("Raw manpower {}", pools.raw);
        view.losses = format!("Recorded losses {}", state.country_personnel_losses(owner));
        let a = staffed.actual;
        let b = staffed.authorised;
        for (index, (name, reserve, current, required)) in [
            ("Regular", pools.regular, a.regular, b.regular),
            ("NCO", pools.ncos, a.ncos, b.ncos),
            ("Officer", pools.officers, a.officers, b.officers),
        ]
        .into_iter()
        .enumerate()
        {
            view.reserve[index] = format!("{name} reserve {reserve}");
            view.staffing[index] = format!("{current} / {required}");
            view.fractions[index] = (required > 0).then(|| current as f32 / required as f32);
        }
    } else {
        view.raw = "Personnel accounting unavailable".into();
        view.reserve.fill("Unavailable".to_owned());
        view.staffing.fill("–".to_owned());
    }
    let reserve = country.national_supply;
    let status = if !state.national_supply_enabled() {
        " · backing disabled"
    } else if reserve == 0 {
        " · exhausted"
    } else {
        ""
    };
    view.supply = format!("National supply reserve {reserve}{status}");
    view.factories = format!(
        "Civilian {} · Military {}\nFactory capacity only. Production inactive.",
        country.civilian_factories, country.military_factories
    );
    if let Some(p) = state.production_report(owner) {
        let mut total = 0;
        let mut active = 0;
        let mut throughput = 0_u64;
        let mut pending = false;
        for source in state
            .supply_sources_status()
            .filter(|s| state.source_country(s.id) == Some(owner))
        {
            total += 1;
            pending |= source.reason == ech_sim::SupplyAccessReason::Pending;
            if source.active {
                active += 1;
                throughput += u64::from(source.output_per_cycle);
            }
        }
        let depot = if pending {
            "Depot access pending".into()
        } else {
            format!("Depots {active}/{total} active   Limit {throughput}/cycle")
        };
        view.factories = format!(
            "Civilian {} idle   Military {} total\n{} supply   {} equipment   {} unassigned\n{} supply per factory/day   {} planned/day\n{}\n{depot}",
            country.civilian_factories,
            p.capacity,
            p.assigned,
            p.equipment_assigned,
            p.unassigned(),
            p.daily_rate,
            p.daily_output(),
            crate::strategic_resources::flow_text(p, reserve)
        );
    }
    view
}

pub(super) fn render(world: &mut World, ledger: &Ledger) {
    for (bar, mut node) in world.query::<(&StaffingBar, &mut Node)>().iter_mut(world) {
        fill(&mut node, ledger.fractions.get(bar.0).copied().flatten());
    }
}

pub(super) fn setup(body: &mut ChildSpawnerCommands, theme: &OperationalUiTheme) {
    label(body, LabelKind::Actor, theme);
    body.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(theme.spacing)),
            row_gap: px(5.),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(theme.title_background),
    ))
    .with_children(|p| {
        label(p, LabelKind::Ledger(Field::Raw), theme);
        label(p, LabelKind::Ledger(Field::Losses), theme);
    });
    heading(body, "Personnel", theme);
    body.spawn(Node {
        flex_shrink: 0.,
        padding: UiRect::horizontal(px(6.)),
        ..default()
    })
    .with_children(|row| {
        for (title, ratio) in [("Trained reserve", 55.), ("Deployed / Required", 45.)] {
            row.spawn(Node {
                width: percent(ratio),
                ..default()
            })
            .with_children(|cell| text(cell, title, theme));
        }
    });
    for i in 0..3 {
        body.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(6.)),
                row_gap: px(4.),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(theme.surface),
        ))
        .with_children(|p| {
            p.spawn(Node {
                flex_shrink: 0.,
                ..default()
            })
            .with_children(|row| {
                for (field, ratio) in [(Field::Reserve(i), 55.), (Field::Staffing(i), 45.)] {
                    row.spawn(Node {
                        width: percent(ratio),
                        ..default()
                    })
                    .with_children(|cell| label(cell, LabelKind::Ledger(field), theme));
                }
            });
            let bar = meter(p, theme.strength, percent(100.));
            p.commands().entity(bar).insert(StaffingBar(i));
        });
    }
    heading(body, "Supply & industry", theme);
    label(body, LabelKind::Ledger(Field::Supply), theme);
    label(body, LabelKind::Ledger(Field::Factories), theme);
    controls(
        body,
        theme,
        &[
            (Action::SupplyFactory(false), "Remove 1"),
            (Action::SupplyFactory(true), "Assign 1"),
        ],
    );
    heading(body, "Train reserves", theme);
    text(
        body,
        "One raw recruit becomes one trained reservist. Conversion is permanent.",
        theme,
    );
    label(body, LabelKind::Quantity, theme);
    controls(
        body,
        theme,
        &[
            (Action::Quantity(1), "1"),
            (Action::Quantity(10), "10"),
            (Action::Quantity(100), "100"),
            (Action::Quantity(1000), "1,000"),
        ],
    );
    controls(
        body,
        theme,
        &[
            (Action::Convert(PersonnelCategory::Regular), "To regular"),
            (Action::Convert(PersonnelCategory::Nco), "To NCO"),
            (Action::Convert(PersonnelCategory::Officer), "To officer"),
        ],
    );
    label(body, LabelKind::Auto, theme);
    controls(
        body,
        theme,
        &[(Action::Auto, "Toggle automatic conversion")],
    );
    label(body, LabelKind::Feedback, theme);
    heading(body, "Replacements", theme);
    label(body, LabelKind::Replacement, theme);
    controls(
        body,
        theme,
        &[(Action::Replacements, "Toggle unit replacements")],
    );
    controls(
        body,
        theme,
        &[
            (Action::Switch(FactionId::SideA), "Control A"),
            (Action::Switch(FactionId::SideB), "Control B"),
            (Action::TakeOver(FactionId::SideA), "Take over A"),
            (Action::TakeOver(FactionId::SideB), "Take over B"),
        ],
    );
    label(body, LabelKind::Sandbox, theme);
    controls(body, theme, &[(Action::Back, "Order of battle")]);
}
