//! Local navigation over retained strategic observations.
use super::{Subject, directives, open_strength_report, unit_inspector};
use crate::{
    simulation::{CommandQueue, SimulationResource},
    strength::{self, Ratio},
};
use bevy::prelude::World;
use ech_core::MicroHexCoord;
use ech_sim::{
    CountryId, EnemyStrength, ForcePosture, FormationId, FriendlyStrength, GameCommand, GameState,
    SectorStrength, StrengthOpportunity, StrengthReport, assess_doctrine,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Page {
    Overview,
    Sector(usize),
    Reserves(usize),
    Posture,
}

#[derive(Clone, Copy)]
pub(super) enum Place {
    Anchor,
    Opportunity,
}

#[derive(Clone, Copy)]
pub(super) struct SectorRef {
    slot: usize,
    formation: FormationId,
    source: ech_sim::FrontLineOrderId,
    generation: Option<u64>,
}

impl SectorRef {
    fn new(slot: usize, sector: &SectorStrength) -> Self {
        Self {
            slot,
            formation: sector.formation,
            source: sector.source,
            generation: sector.generation,
        }
    }

    fn sector(self, report: &StrengthReport) -> Option<&SectorStrength> {
        report.sectors.get(self.slot).filter(|sector| {
            sector.formation == self.formation
                && sector.source == self.source
                && sector.generation == self.generation
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    SetPosture {
        formation: FormationId,
        actor: Option<CountryId>,
        current: ForcePosture,
        configured: bool,
        posture: ForcePosture,
    },
    Locate(Option<SectorRef>, Place, MicroHexCoord),
    Inspect(SectorRef),
    InspectReserve(FormationId),
}

fn navigation(view: &mut directives::View, page: Page, label: &'static str) {
    view.navigation(directives::Navigation::Strength(page), label);
}

fn button(view: &mut directives::View, action: Action, label: impl Into<String>) {
    view.button(directives::Action::Strength(action), label);
}

pub(super) fn summary(view: &mut directives::View, game: &GameState, owner: FormationId) {
    if let Some(ratio) = Ratio::read(game, owner) {
        view.detail = ratio.caption();
        navigation(view, Page::Overview, "Force assessment");
    }
}

pub(super) fn read(
    view: &mut directives::View,
    sim: &SimulationResource,
    owner: FormationId,
    page: Page,
) {
    let game = sim.state();
    if !strength::supports(game, owner) {
        return;
    }
    let report = game.strength_report(owner);
    let posture = game.force_posture(owner);
    let configured = game.force_posture_configured(owner);
    if page == Page::Posture {
        view.detail = if configured {
            format!("Current posture · {}", strength::posture_label(posture))
        } else {
            "Balanced preview · Choose a posture to apply this assessment".into()
        };
        view.detail.push_str("\nPosture guides offensive decisions. Change command authority in Commander intelligence.");
        for next in strength::POSTURES {
            let label = strength::posture_label(next);
            button(
                view,
                Action::SetPosture {
                    formation: owner,
                    actor: sim.strategic_country(),
                    current: posture,
                    configured,
                    posture: next,
                },
                if configured && posture == next {
                    format!("{label} · Current")
                } else {
                    label.into()
                },
            );
        }
        navigation(view, Page::Overview, "Back to force assessment");
        return;
    }
    let Some(report) = report else {
        let ratio = Ratio::read(game, owner).unwrap_or(Ratio::Unknown);
        view.detail = format!("{} · Awaiting the first observation", ratio.caption());
        navigation(view, Page::Posture, "Set force posture");
        view.navigation(directives::Navigation::Summary, "Close force assessment");
        return;
    };
    let tick = game.clock().elapsed().value();
    let age = report.age_at(tick);
    let topology_changed = report_topology_changed(game, report);
    let historical = report.is_stale_at(tick) || topology_changed;
    let freshness = if topology_changed {
        " · Front changed"
    } else if report.is_stale_at(tick) {
        " · Stale"
    } else {
        ""
    };
    let age = if age == 1 {
        "1 tick old".into()
    } else {
        format!("{age} ticks old")
    };
    if let Page::Sector(slot) = page
        && let Some(sector) = report.sectors.get(slot)
    {
        let reference = SectorRef::new(slot, sector);
        let name = if sector.formation == owner {
            "Local sector".into()
        } else {
            unit_inspector::formation_label(game, Some(sector.formation))
        };
        let ratio = Ratio::new(
            game,
            sector.formation,
            sector.attack_ratio_bp(),
            &sector.enemy,
        );
        view.detail = format!(
            "{name} · Sector {} of {}\n{} · {age}{freshness}\n{}\n{}",
            slot + 1,
            report.sectors.len(),
            ratio.caption(),
            forces(&sector.friendly, &sector.enemy, &sector.reserve_commands),
            coverage(&sector.coverage),
        );
        if let Some(point) = sector.anchor {
            button(
                view,
                Action::Locate(Some(reference), Place::Anchor, point),
                "Locate sector",
            );
        }
        if sector.formation != owner && strength::supports(game, sector.formation) {
            button(view, Action::Inspect(reference), "Inspect sector command");
        }
        opportunity(view, Some(reference), &sector.opportunities);
        if let Some(previous) = slot.checked_sub(1) {
            navigation(view, Page::Sector(previous), "Previous strength sector");
        }
        if slot + 1 < report.sectors.len() {
            navigation(view, Page::Sector(slot + 1), "Next strength sector");
        }
        navigation(view, Page::Overview, "Back to force assessment");
        return;
    }
    if let Page::Reserves(slot) = page
        && let Some(&reserve) = report.reserve_commands.get(slot)
    {
        let name = unit_inspector::formation_label(game, Some(reserve));
        view.detail = format!(
            "{name} · Reserve command {} of {}\nHeld reserve power is accounted for separately from available attack.",
            slot + 1,
            report.reserve_commands.len(),
        );
        if Subject::Formation(reserve).owned(sim) {
            button(
                view,
                Action::InspectReserve(reserve),
                "Inspect reserve command",
            );
        }
        if let Some(previous) = slot.checked_sub(1) {
            navigation(view, Page::Reserves(previous), "Previous reserve command");
        }
        if slot + 1 < report.reserve_commands.len() {
            navigation(view, Page::Reserves(slot + 1), "Next reserve command");
        }
        navigation(view, Page::Overview, "Back to force assessment");
        return;
    }

    let ratio = Ratio::new(game, owner, report.attack_ratio_bp(), &report.enemy);
    let doctrine = assess_doctrine(report, posture);
    let preview = if configured { "" } else { " preview" };
    let eligibility = if historical {
        "awaiting review"
    } else if doctrine.admit {
        "eligible"
    } else {
        "held"
    };
    view.detail = format!(
        "{} · {age}{freshness}\n{}\n{}\n{}{} · Major offensive {eligibility} ({}% required)",
        ratio.caption(),
        forces(&report.friendly, &report.enemy, &report.reserve_commands),
        coverage(&report.coverage),
        strength::posture_label(posture),
        preview,
        doctrine.required_percent,
    );
    if !historical && !doctrine.admit {
        view.detail.push_str(&format!("\n{}", doctrine.reason));
    }
    if !historical && !doctrine.sustain && doctrine.sustain_reason != doctrine.reason {
        view.detail
            .push_str(&format!("\nSustainment · {}", doctrine.sustain_reason));
    }
    opportunity(view, None, &report.opportunities);
    if !report.sectors.is_empty() {
        navigation(view, Page::Sector(0), "Compare sectors");
    }
    if !report.reserve_commands.is_empty() {
        navigation(view, Page::Reserves(0), "Review reserve commands");
    }
    navigation(view, Page::Posture, "Set force posture");
    view.navigation(directives::Navigation::Summary, "Close force assessment");
}

fn report_topology_changed(game: &GameState, report: &StrengthReport) -> bool {
    let source = game
        .front_line_order_for_formation(report.formation)
        .map(|line| line.id());
    let generation = |source| {
        game.committed_frontage_topology(source)
            .map(|front| front.generation)
    };
    source != report.source
        || source.and_then(generation) != report.generation
        || report
            .sectors
            .iter()
            .any(|sector| generation(sector.source) != sector.generation)
}

fn forces(
    own: &FriendlyStrength,
    enemy: &EnemyStrength,
    reserve_commands: &[FormationId],
) -> String {
    let percent =
        |bp: Option<u16>| bp.map_or_else(|| "unknown".into(), |value| format!("{}%", value / 100));
    let recon = if enemy.recon_cells > 0 {
        format!(", {} from recon", enemy.recon_cells)
    } else {
        String::new()
    };
    let commands = match reserve_commands.len() {
        0 => String::new(),
        1 => " · 1 reserve command".into(),
        count => format!(" · {count} reserve commands"),
    };
    let specialists = if own.ready_anti_tank + own.ready_engineers + own.ready_anti_air > 0 {
        format!(
            "\nReady support · AT {} / Eng {} / AA {} (future air)",
            own.ready_anti_tank, own.ready_engineers, own.ready_anti_air
        )
    } else {
        String::new()
    };
    format!(
        "{} local attack ÷ upper enemy defence estimate\nOwn attack · {} effective / {} nominal / {} committed\nDefence {} · ready {} · stocks {}{specialists}\nEnemy defence {} · {} ({} cells{recon})\nReserve attack · {} total / {} usable / {} deployed{commands}\nEnemy reserve defence {}",
        own.local_available.attack,
        own.effective.attack,
        own.nominal.attack,
        own.committed.attack,
        own.effective.defence,
        percent(own.ready_bp),
        percent(own.supply_bp),
        strength::defence_range(enemy.deployed),
        strength::confidence(enemy),
        enemy.sampled_cells,
        own.reserve.attack,
        own.usable_reserve.attack,
        own.deployed_reserve.attack,
        strength::defence_range(enemy.reserve),
    )
}

fn coverage(coverage: &ech_sim::StrengthCoverage) -> String {
    if !coverage.resolved || coverage.windows == 0 {
        return "Coverage unknown".into();
    }
    format!(
        "Coverage · {} windows / {} gaps ({} critical) / {} thin",
        coverage.windows, coverage.gaps, coverage.critical_gaps, coverage.thin,
    )
}

fn opportunity(
    view: &mut directives::View,
    sector: Option<SectorRef>,
    opportunities: &[StrengthOpportunity],
) {
    if let Some(opportunity) = opportunities.iter().max_by_key(|o| o.ratio_bp) {
        let target = opportunity.target;
        let ratio = opportunity.ratio_bp.map_or(Ratio::Unknown, Ratio::Estimate);
        view.detail.push_str(&format!(
            "\nLocal opportunity ({}, {}) · {} ({} attack / {} defence)",
            target.q(),
            target.r(),
            ratio.label(),
            opportunity.friendly_attack,
            strength::defence_range(Some(opportunity.enemy_defence)),
        ));
        button(
            view,
            Action::Locate(sector, Place::Opportunity, target),
            "Locate opportunity",
        );
    }
}

impl Action {
    pub(super) fn open(self, world: &mut World, owner: FormationId) {
        let sim = world.resource::<SimulationResource>();
        let game = sim.state();
        match self {
            Self::SetPosture {
                formation,
                actor,
                current,
                configured,
                posture,
            } => {
                if formation != owner
                    || actor != sim.strategic_country()
                    || current != game.force_posture(owner)
                    || configured != game.force_posture_configured(owner)
                    || !strength::supports(game, owner)
                {
                    return;
                }
                let Some(issuing_faction) = sim.player_faction().or_else(|| {
                    sim.strategic_country()
                        .and_then(|actor| game.country(actor))
                        .map(|country| country.faction)
                }) else {
                    return;
                };
                let command = GameCommand::SetForcePosture {
                    issuing_faction,
                    formation: owner,
                    posture,
                };
                if sim.permits_command(&command)
                    && let Some(mut queue) = world.get_resource_mut::<CommandQueue>()
                {
                    queue.push(command);
                }
            }
            Self::Locate(reference, place, point) => {
                let Some(report) = game.strength_report(owner) else {
                    return;
                };
                let sector = reference.and_then(|reference| reference.sector(report));
                let valid = match (sector, reference, place) {
                    (Some(sector), _, Place::Anchor) => sector.anchor == Some(point),
                    (Some(sector), _, Place::Opportunity) => {
                        sector.opportunities.iter().any(|o| o.target == point)
                    }
                    (None, None, Place::Opportunity) => {
                        report.opportunities.iter().any(|o| o.target == point)
                    }
                    _ => false,
                };
                if valid {
                    directives::Target::Hex(point).inspect(world);
                }
            }
            Self::Inspect(reference) => {
                if game
                    .strength_report(owner)
                    .and_then(|report| reference.sector(report))
                    .is_some()
                    && Subject::Formation(reference.formation).owned(sim)
                {
                    open_strength_report(world, reference.formation);
                }
            }
            Self::InspectReserve(reserve) => {
                if game
                    .strength_report(owner)
                    .is_some_and(|report| report.reserve_commands.contains(&reserve))
                    && Subject::Formation(reserve).owned(sim)
                {
                    if strength::supports(game, reserve) {
                        open_strength_report(world, reserve);
                    } else {
                        crate::personnel_ui::inspect(world, reserve);
                    }
                }
            }
        }
    }
}
