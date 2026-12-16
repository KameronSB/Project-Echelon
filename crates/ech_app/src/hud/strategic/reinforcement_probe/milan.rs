//! Reproduce an Army offensive in Free Play without sending the other side
//! orders. The clock stays paused between explicit fixed-tick batches.
use super::*;
use crate::{combat::CombatPanelState, simulation::PresentationInvalidations};
use ech_sim::{CombatStatus, OffensiveExecutionPhase as Phase, OffensivePlan};

const END: u64 = 384;

#[derive(Resource, Default)]
pub(super) struct Trace {
    until: u64,
    settle_frames: u8,
    opening_control: u64,
    opening_geometry: Vec<(ech_sim::FrontLineOrderId, Option<u64>)>,
    captured: bool,
    projected: bool,
    battle: bool,
    event: Vec<&'static str>,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Trace>().add_systems(PreUpdate, drive);
}

pub(super) fn objective() -> Vec<MicroHexCoord> {
    // The last point is the loaded V3 Milan anchor, global cell 9654050.
    (-6..=-3).map(|r| MicroHexCoord::new(10, r)).collect()
}

fn plan(state: &GameState) -> &OffensivePlan {
    let army = case::unique(state, FactionId::SideA, FormationKind::Army);
    let line = state.front_line_order_for_formation(army).unwrap();
    state.offensive_plan_for_source(line.id()).unwrap()
}

/// Drive before Update, after First has cleared the frame's presentation
/// invalidations. Stop on actual events so even a brief battle can render.
fn drive(world: &mut World) {
    let mut trace = world.resource_mut::<Trace>();
    if trace.settle_frames > 0 {
        trace.settle_frames -= 1;
        return;
    }
    if trace.until == 0 || !trace.event.is_empty() {
        return;
    }
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    world.resource_scope(|world, mut trace: Mut<Trace>| {
        world.resource_mut::<CombatPanelState>().close();
        for _ in 0..8 {
            if game(world).clock().elapsed().value() >= trace.until {
                trace.until = 0;
                break;
            }
            let outcome = world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            world
                .resource_mut::<PresentationInvalidations>()
                .mark_units(outcome.changed_units());
            let state = game(world);
            if !trace.captured && state.control_revision() != trace.opening_control {
                trace.captured = true;
                trace.event.push("territory");
            }
            if trace.captured
                && !trace.projected
                && trace.opening_geometry.iter().any(|&(source, generation)| {
                    state.committed_frontage_topology(source).is_some()
                        && state.front_line_effective_generation(source) != generation
                })
            {
                trace.projected = true;
                trace.event.push("reprojection");
            }
            if !trace.battle {
                let battle = state
                    .combats()
                    .find(|combat| combat.status() == CombatStatus::Active)
                    .map(|combat| combat.id());
                if let Some(id) = battle {
                    trace.battle = true;
                    trace.event.push("battle");
                    world.resource_mut::<CombatPanelState>().select(id);
                }
            }
            if !trace.event.is_empty() {
                break;
            }
        }
    });
}

fn record(world: &mut World, stage: &str) {
    let state = game(world);
    let tick = state.clock().elapsed().value();
    let master = plan(state);
    let progress = state.operational_progress(master.id).unwrap();
    let delegation = state.army_delegation(master.source).unwrap();
    assert_eq!(delegation.child_objectives.len(), 2);
    assert!(master.execution.participants.is_empty());
    let mut admitted = 0;
    for (&corps, &id) in &delegation.child_objectives {
        let child = state.offensive_plan(id).unwrap();
        assert_eq!(child.owner, corps);
        assert_eq!(delegation.children.get(&corps), Some(&child.source));
        if stage == "execute" {
            assert_eq!(child.execution.phase, Phase::Active);
            assert!(!child.execution.participants.is_empty());
        }
        admitted += child.execution.participants.len();
        eprintln!(
            "Milan {tick} {stage} Corps {corps} source {:?} plan {id:?} {:?} roster {} generation {:?}",
            child.source,
            child.execution.phase,
            child.execution.participants.len(),
            state.front_line_effective_generation(child.source)
        );
    }
    if matches!(stage, "planned" | "execute") {
        assert_eq!(progress.participants, admitted);
        assert_eq!(admitted, if stage == "planned" { 0 } else { 25 });
    }
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    eprintln!(
        "Milan {tick} {stage} Army {:?} {} control {} generation {:?} digest {}\n{progress:?}",
        master.execution.phase,
        progress.reason.label(),
        state.control_revision(),
        state.front_line_effective_generation(master.source),
        digest(world)
    );
    capture_frame(world, &format!("milan-{tick:03}-{stage}"));
    // Let Bevy extract the requested screenshot before the next tick batch.
    world.resource_mut::<Trace>().settle_frames = 2;
}

pub(super) fn advance(world: &mut World, step: u8) -> bool {
    use ToolbarAction as A;
    if !world.resource::<Trace>().event.is_empty() {
        let events = std::mem::take(&mut world.resource_mut::<Trace>().event);
        record(world, &events.join("-"));
        return false;
    }
    if world.resource::<Trace>().until != 0 {
        return false;
    }
    let state = game(world);
    let master = plan(state);
    match step {
        23 => {
            assert_eq!(master.objective_cells, objective());
            assert_eq!(master.execution.phase, Phase::Planned);
            assert_eq!(
                master.execution.posture,
                ech_sim::OffensivePosture::Aggressive
            );
            assert_eq!(
                master.execution.reserve_policy,
                ech_sim::OffensiveReservePolicy::Percent10
            );
            record(world, "planned");
        }
        24 => return action(world, A::ExecuteOffensive),
        25 => {
            assert_eq!(master.execution.phase, Phase::Active);
            let opening_control = state.control_revision();
            let opening_geometry = state
                .army_delegation(master.source)
                .unwrap()
                .children
                .values()
                .map(|&source| (source, state.front_line_effective_generation(source)))
                .collect();
            record(world, "execute");
            let mut trace = world.resource_mut::<Trace>();
            trace.opening_control = opening_control;
            trace.opening_geometry = opening_geometry;
            trace.until = 4;
        }
        26 => {
            assert_eq!(state.clock().elapsed().value(), 4);
            record(world, "approach");
        }
        27 => return action(world, A::PauseOffensive),
        28 => {
            assert_eq!(master.execution.phase, Phase::Paused);
            record(world, "paused");
        }
        29 => return action(world, A::ResumeOffensive),
        30 => {
            assert_eq!(master.execution.phase, Phase::Active);
            assert_eq!(state.clock().elapsed().value(), 4);
            record(world, "resumed");
            world.resource_mut::<Trace>().until = 96;
        }
        31 => {
            assert_eq!(state.clock().elapsed().value(), 96);
            record(world, "day-one");
            world.resource_mut::<Trace>().until = 102;
        }
        32 => {
            let report = state.operational_progress(master.id).unwrap();
            assert_eq!(report.active_lanes, 2);
            assert!(report.engaged > 0 && report.moving > 0);
            assert!(
                state
                    .frontage_responsibilities(master.source)
                    .iter()
                    .any(|r| r.kind == ech_sim::FrontageRole::HostilePocket)
            );
            record(world, "split");
            world.resource_mut::<Trace>().until = 112;
        }
        33 => {
            record(world, "continuation");
            world.resource_mut::<Trace>().until = END;
        }
        34 => {
            assert_eq!(state.clock().elapsed().value(), END);
            record(world, "day-four");
        }
        35 => return action(world, A::PlanSettings),
        36 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Operations));
            assert_eq!(
                state.operational_progress(master.id).unwrap().reason,
                ech_sim::ProgressReason::Stalled
            );
            record(world, "day-four-blockers");
        }
        _ => {
            let trace = world.resource::<Trace>();
            eprintln!(
                "Project Echelon Milan route PASS. Territory changed {}, reprojected {}, battle {}.",
                trace.captured, trace.projected, trace.battle
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}

/// Check the same frozen starts a player can open. Capture mode alone
/// injects clicks. All views must leave the complete authority unchanged.
pub(super) fn review(world: &mut World, step: u8, name: &str) -> bool {
    use crate::operational_ui::dossier::{Page, visible_page};
    let defence = matches!(name, "approach" | "breakthrough");
    let army = matches!(
        name,
        "milan" | "continued" | "stalled" | "reduction" | "relief" | "rejoin" | "merged"
    );
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    match step {
        0 => {
            configure(world);
            let before = digest(world);
            world.resource_mut::<Run>().digest = before;
        }
        1 if defence => {
            if visible_page(world) != Some(Page::Operations) {
                let button = world
                    .query::<(Entity, &Page)>()
                    .iter(world)
                    .find_map(|(e, p)| (*p == Page::Operations).then_some(e))
                    .expect("Operations tab");
                click(world, button, MouseButton::Left, false);
            }
        }
        1 => {}
        2 => {
            let state = game(world);
            if army || defence {
                assert_eq!(visible_page(world), Some(Page::Operations));
            }
            if army {
                let p = plan(state);
                eprintln!(
                    "Review {name} {:?} {:?}",
                    state.frontage_responsibilities(p.source),
                    state.operational_progress(p.id)
                );
            } else if defence {
                let line = state
                    .front_line_order_for_formation(FormationId::new(110))
                    .unwrap();
                let d = state.defensive_operation(line.id()).unwrap();
                eprintln!(
                    "Defensive review {name} priority {:?} reinforcing {} unmet {}",
                    d.priority_threat(),
                    d.active_reinforcements(),
                    d.unmet_threats()
                );
                assert!(d.priority_threat().is_some());
            } else {
                assert!(world.resource::<HudLayout>().visible(HudPanel::Encounter));
                if name == "recapture" {
                    let ai = state.opponent().unwrap();
                    let facts = state.operational_facts(ai.plan.unwrap()).unwrap();
                    assert!(facts.held < facts.objectives);
                    assert_eq!(ai.phase, ech_sim::OpponentPhase::Contain);
                } else {
                    assert!(state.opponent_lead_corps().is_some());
                }
            }
            capture_frame(world, name);
        }
        3 if name == "milan" => return inspector_control(world, "Focus responsibility 1"),
        4 if name == "milan" => capture_frame(world, "milan-pocket"),
        5 if name == "milan" => return inspector_control(world, "Focus responsibility 2"),
        6 if name == "milan" => capture_frame(world, "milan-corps"),
        7 if name == "milan" => return inspector_control(world, "Focus responsibility 2"),
        3 if name == "continued" => return inspector_control(world, "Next sectors"),
        4 if name == "continued" => return inspector_control(world, "Focus responsibility 1"),
        5 if name == "continued" => {
            let plan = plan(game(world));
            let corps = game(world)
                .army_delegation(plan.source)
                .unwrap()
                .scope_order[1];
            let inspector = world.resource::<crate::operational_ui::InspectorState>();
            assert_eq!(
                inspector.responsibility_highlight(world.resource(), plan.owner),
                Some(crate::operational_ui::dossier::Target::Corps(corps)),
            );
            world.resource_mut::<Run>().destination = Some(corps);
            capture_frame(world, "continued-responsibility-page-two");
        }
        6 if name == "continued" => return inspector_control(world, "Inspect responsibility 1"),
        7 if name == "continued" => {
            assert_selection(world, &[world.resource::<Run>().destination.unwrap()]);
            assert_eq!(visible_page(world), Some(Page::Operations));
            capture_frame(world, "continued-inspected-corps");
        }
        8.. if name == "milan"
            && std::env::var("ECH_MILAN_TRANSFER_REVIEW").as_deref() == Ok("1") =>
        {
            return transfer_review(world, step);
        }
        _ => finish_review(world, name),
    }
    true
}

fn inspector_control(world: &mut World, name: &str) -> bool {
    let button = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find_map(|(e, n)| (n.as_str() == name).then_some(e))
        .expect("named inspector control");
    if !reveal(world, button, HudPanel::Inspector) {
        return false;
    }
    click(world, button, MouseButton::Left, false);
    true
}

fn finish_review(world: &mut World, name: &str) {
    assert_eq!(world.resource::<Run>().digest, digest(world));
    assert!(world.resource::<CommandQueue>().is_empty());
    eprintln!("Project Echelon {name} review PASS {}", digest(world));
    world.write_message(AppExit::Success);
}

fn transfer_review(world: &mut World, step: u8) -> bool {
    use crate::command_tray;
    let division = case::roots(FactionId::SideA)[4];
    let state = game(world);
    let master = plan(state);
    let army = master.owner;
    let corps = state.army_delegation(master.source).unwrap().scope_order[0];
    if step < 20 {
        assert_eq!(world.resource::<Run>().digest, digest(world));
        assert!(world.resource::<CommandQueue>().is_empty());
    }
    match step {
        8 | 14 => {
            if step == 8 {
                assert_eq!(
                    state.operational_progress(master.id).unwrap().participants,
                    25
                );
                assert!(
                    state
                        .oob()
                        .effective_parent(division, state.clock().elapsed())
                        .is_none()
                );
                world.resource_mut::<Run>().before = Some(state.clone());
            }
            open_roster(world);
        }
        9 | 15 => {
            let Some(point) = command_tray::probe_row(world, division) else {
                let next = command_tray::probe_next(world).expect("independent Division page");
                click_tray(world, next, false);
                return false;
            };
            click_tray(world, point, false);
        }
        10 | 16 => {
            assert_selection(world, &[division]);
            let card = command_cards::card_entity(world, army).expect("Army portrait");
            click(world, card, MouseButton::Right, false);
        }
        11 | 17 => {
            let entry = personnel_ui::destination_row_entity(world, corps)
                .expect("eligible Corps in chooser");
            if !reveal(world, entry, HudPanel::Assignment) {
                return false;
            }
            capture_frame(world, "milan-transfer-destinations");
            click(world, entry, MouseButton::Left, false);
        }
        12 => {
            let Some(confirm) = rendered_button(world, "Confirm") else {
                return scroll_confirm(world);
            };
            assert!(rendered_entity(world, confirm));
            capture_frame(world, "milan-transfer-review");
            world.resource_mut::<Run>().escape = true;
        }
        13 => {
            assert!(rendered_button(world, "Confirm").is_none());
            capture_frame(world, "milan-transfer-cancelled");
        }
        18 => assert_selection(world, &[division]),
        19 => {
            let Some(confirm) = rendered_button(world, "Confirm") else {
                return scroll_confirm(world);
            };
            click(world, confirm, MouseButton::Left, false);
        }
        21.. => {
            // Allow the asynchronous renderer to deliver the confirmation.
            if !world
                .resource::<Run>()
                .path
                .join("milan-transfer-confirmed.ppm")
                .is_file()
            {
                return false;
            }
            world.write_message(AppExit::Success);
        }
        _ => {
            let before = world.resource::<Run>().before.as_ref().unwrap();
            assert_eq!(master, plan(before));
            assert_eq!(state.clock(), before.clock());
            let attached = state
                .oob()
                .effective_parent(division, state.clock().elapsed());
            assert_eq!(attached.map(|parent| parent.id()), Some(corps));
            assert_eq!(
                state
                    .oob()
                    .administrative_parent(division)
                    .map(|parent| parent.id()),
                before
                    .oob()
                    .administrative_parent(division)
                    .map(|parent| parent.id())
            );
            for unit in before.effective_operational_manoeuvre_battalion_ids(division) {
                assert_eq!(before.unit(unit), state.unit(unit));
            }
            assert_eq!(
                state.execution_plans(master),
                before.execution_plans(plan(before))
            );
            assert_eq!(case::battalions(state, army), 34);
            assert_eq!(
                state.operational_progress(master.id).unwrap().participants,
                25
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            state.validate_combat_indexes().unwrap();
            capture_frame(world, "milan-transfer-confirmed");
            eprintln!(
                "Project Echelon Milan transfer PASS. Cancel preserved the digest; confirmed membership added nine Battalions without changing the 25 admitted participants."
            );
        }
    }
    true
}

fn scroll_confirm(world: &mut World) -> bool {
    let confirm = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .find_map(|(text, node)| {
            let button = node.parent();
            (text.as_str() == "Confirm"
                && world.get::<UiButtonEnabled>(button).is_some_and(|b| b.0)
                && world
                    .get::<Node>(button)
                    .is_some_and(|n| n.display != Display::None))
            .then_some(button)
        })
        .expect("enabled transfer confirmation");
    reveal(world, confirm, HudPanel::Assignment);
    false
}
