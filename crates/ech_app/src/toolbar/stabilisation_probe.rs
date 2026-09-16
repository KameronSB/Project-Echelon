//! Explicit opt-in native verification using ordinary toolbar/command boundaries.
use super::*;
use crate::clock::{ClockButtonAction, ClockControl, SpeedLevel, apply_clock_button};
use ech_sim::{FormationKind, GameCommand};

#[derive(Default)]
pub(super) struct Probe {
    frame: u32,
    army: Option<ech_sim::FormationId>,
    corps: Vec<ech_sim::FormationId>,
    started: bool,
    finished: bool,
    finished_frame: Option<u32>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut probe: Local<Probe>,
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    mut queue: ResMut<crate::simulation::CommandQueue>,
    mut formations: ResMut<FormationSelection>,
    mut inspector: ResMut<InspectorState>,
    mut toolbar: ResMut<ToolbarState>,
    mut interactions: Query<(&ToolbarAction, &mut Interaction)>,
    mut clock: ResMut<ClockControl>,
    mut defence: ResMut<crate::defensive::DefensivePanel>,
    mut exit: MessageWriter<AppExit>,
    markers: Query<&crate::units::UnitMarker>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    probe.frame += 1;
    // Allow the native renderer's initial mesh pipelines to become visible
    // before capturing startup or issuing the first toolbar interaction.
    let frame = probe.frame.saturating_sub(120);
    let state = simulation.state();
    if frame == 30 {
        formations.clear();
        for id in [110, 130, 140, 112, 115] {
            formations.toggle_corps_candidate(
                ech_sim::FormationId::new(id),
                state.oob(),
                state.clock().elapsed(),
            );
        }
        inspector.focus_formation();
        toolbar.activate(ToolbarContext::FormationSelection);
    }
    if [60, 61].contains(&frame) {
        for (action, mut interaction) in &mut interactions {
            if *action == ToolbarAction::FormArmy {
                *interaction = if frame == 60 {
                    Interaction::Pressed
                } else {
                    Interaction::None
                };
            }
        }
    }
    if frame == 100 {
        probe.army = state
            .oob()
            .formations()
            .find(|f| f.kind() == FormationKind::Army)
            .map(ech_sim::FormationRecord::id);
        if let Some(army) = probe.army {
            probe.corps = state
                .oob()
                .effective_children(army, state.clock().elapsed())
                .iter()
                .map(|f| f.id())
                .collect();
        }
    }
    if frame == 120
        && let Some(army) = probe.army
    {
        let edges = crate::frontline::army_sectors::verification_frontage(state);
        eprintln!(
            "Project Echelon native authored Army frontage: {} edges",
            edges.len()
        );
        queue.push(GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction: ech_sim::FactionId::SideA,
            commanding_formation: army,
            edges,
        });
    }
    let select = match frame {
        170 => probe.corps.first().copied(),
        220 => probe.corps.get(1).copied(),
        270 => probe.army,
        _ => None,
    };
    if let Some(selected) = select {
        formations.select(selected);
        inspector.focus_formation();
        toolbar.activate(ToolbarContext::FormationSelection);
    }
    if frame == 270 {
        defence.enable_coverage_probe();
    }
    if frame == 320 {
        apply_clock_button(&mut clock, ClockButtonAction::SelectSpeed(SpeedLevel::Five));
        if clock.is_paused() {
            apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
        }
        probe.started = true;
    }
    let mut capture = match frame {
        20 => Some("01-startup"),
        105 => Some("02-created-hqs"),
        150 => Some("03-army-spans"),
        200 => Some("04-first-corps"),
        250 => Some("05-second-corps"),
        300 => Some("06-coverage-initial"),
        _ => None,
    };
    if probe.started && !probe.finished && state.clock().elapsed().value() >= 300 {
        if !clock.is_paused() {
            apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
        }
        probe.finished = true;
        probe.finished_frame = Some(frame);
    }
    if probe.finished_frame.is_some_and(|last| frame == last + 15) {
        capture = Some("07-coverage-settled");
    }
    if probe.finished_frame.is_some_and(|last| frame >= last + 50) {
        exit.write(AppExit::Success);
    }
    if let Some(name) = capture {
        let rendered = markers
            .iter()
            .map(|m| m.0)
            .collect::<std::collections::BTreeSet<_>>();
        for unit in state
            .units()
            .filter(|u| u.role() == ech_sim::UnitRole::Headquarters)
        {
            let owner = state.oob().hq_formation_for_unit(unit.id());
            eprintln!(
                "HQ-AUDIT {name}: unit={} owner={:?} kind={:?} name={:?} position={:?} authoritative={} rendered={}",
                unit.id(),
                owner.map(|f| f.id()),
                owner.map(|f| f.kind()),
                owner.map(|f| f.technical_label()),
                unit.position(),
                unit.is_on_map(),
                rendered.contains(&unit.id())
            );
        }
        eprintln!(
            "HQ-AUDIT {name}: phantom-markers={}",
            rendered
                .iter()
                .filter(|id| state.unit(**id).is_none())
                .count()
        );
        let higher = state
            .oob()
            .formations()
            .filter(|f| {
                matches!(
                    f.kind(),
                    FormationKind::Force | FormationKind::Army | FormationKind::ArmyCorps
                )
            })
            .map(|f| {
                (
                    f.id(),
                    f.kind(),
                    f.hq_unit(),
                    f.hq_unit()
                        .and_then(|id| state.unit(id))
                        .map(|u| u.position()),
                )
            })
            .collect::<Vec<_>>();
        eprintln!(
            "Project Echelon {name}: tick={} commands={higher:?}",
            state.clock().elapsed().value()
        );
        if let Some(line) = probe
            .army
            .and_then(|a| state.front_line_order_for_formation(a))
        {
            eprintln!(
                "Project Echelon audit: {:?}",
                state.army_frontage_audit(line.id())
            );
            if let Some(d) = state.army_delegation(line.id()) {
                for (corps, child) in &d.children {
                    eprintln!(
                        "PHYSICAL {name} Corps {corps}: {:?}",
                        state.physical_frontage_observation(*child)
                    );
                    eprintln!(
                        "Project Echelon Corps {corps} coverage {:?}; reasons {:?}; HQ {:?}",
                        state.frontage_coverage_observation(*child),
                        state.critical_gap_diagnostics(*child),
                        state.headquarters_positioning_diagnostic(*corps)
                    );
                }
            }
        }
        let path = format!("target/command-stabilisation-verification/{name}.ppm");
        commands.spawn(Screenshot::primary_window()).observe(
            move |event: On<ScreenshotCaptured>| {
                if let Ok(image) = event.image.clone().try_into_dynamic() {
                    let rgb = image.to_rgb8();
                    let mut bytes =
                        format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
                    bytes.extend_from_slice(rgb.as_raw());
                    if let Err(error) = std::fs::write(&path, bytes) {
                        eprintln!("Project Echelon capture failed: {error}");
                    }
                }
            },
        );
    }
}
