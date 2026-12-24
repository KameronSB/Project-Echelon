//! Railway orders share the ordinary selection and country command boundary.
//! This view only reads retained transport evidence. Hover cannot request a route.
use crate::{
    hud::{HudLayout, HudPanel},
    operational_ui::FormationSelection,
    selection::{MapSelection, SelectionResolved, UnitSelection},
    session::SessionAppExt,
    simulation::{CommandOutcome, SimulationResource},
    toolbar::ActiveMapTool,
    ui_theme::{OperationalUiTheme, widgets::label},
};
use bevy::{prelude::*, ui::FocusPolicy};
use ech_core::MicroHexCoord as Cell;
use ech_sim::{FactionId, GameState, MINUTES_PER_SIMULATION_TICK, RailPhase, UnitId};
use std::collections::BTreeSet;

mod overlay;

pub(crate) struct RailUiPlugin;

impl Plugin for RailUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<RailView>()
            .init_session_resource::<overlay::Layers>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PostUpdate,
                (
                    refresh,
                    overlay::publish
                        .before(bevy::asset::AssetEventSystems)
                        .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
                )
                    .chain()
                    .after(SelectionResolved),
            );
    }
}

/// Match manual selection semantics, including a physical HQ alone, explicit
/// mixed selections and already embarked members unavailable on the map.
pub(crate) fn recipients(
    state: &GameState,
    map: &MapSelection,
    commands: Option<&FormationSelection>,
) -> Vec<UnitId> {
    let mut ids: Vec<_> = map.units().iter().collect();
    if let Some(commands) = commands.filter(|c| ids.is_empty() || map.explicit_mixed(c)) {
        ids.extend(commands.iter().flat_map(|id| state.rail_order_units(id)));
        ids.sort_unstable();
        ids.dedup();
    }
    ids
}

#[derive(Default, Resource)]
struct RailView {
    roster: Option<Roster>,
    selected: Vec<UnitId>,
    side: Option<FactionId>,
    revision: Option<(u64, u64, bool)>,
    routes: BTreeSet<ech_sim::RailEdgeId>,
    route_revision: u64,
    status: String,
    detail: String,
    advisory: String,
    previous: BTreeSet<UnitId>,
    cancelling: bool,
    hover: Option<Cell>,
    tooltip: String,
}

#[derive(PartialEq, Eq)]
struct Roster {
    physical: UnitSelection,
    commands: u64,
    mixed: bool,
    membership: (u64, u64, u64),
    player: Option<FactionId>,
}

#[derive(Component)]
struct Card;

#[derive(Component)]
enum Row {
    Service,
    Detail,
    Advisory,
    Station,
}

fn setup(mut commands: Commands, theme: Res<OperationalUiTheme>) {
    commands
        .spawn((
            Card,
            Name::new("Strategic redeployment"),
            Node {
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(12.), px(8.)),
                row_gap: px(3.),
                border: UiRect::left(px(3.)),
                ..default()
            },
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            Visibility::Hidden,
            FocusPolicy::Pass,
            BorderColor::all(theme.accent),
            BackgroundColor(theme.panel_background),
        ))
        .with_children(|p| {
            for (row, size, weight, color) in [
                (Row::Service, 15., 650, theme.accent),
                (Row::Detail, 14., 450, theme.text),
                (Row::Advisory, 13., 500, theme.warning),
                (Row::Station, 14., 550, theme.ready),
            ] {
                p.spawn((
                    row,
                    Text::default(),
                    label(size, weight),
                    TextColor(color),
                    Node::default(),
                    FocusPolicy::Pass,
                ));
            }
        });
}

impl RailView {
    fn update_roster(
        &mut self,
        sim: &SimulationResource,
        map: &MapSelection,
        commands: &FormationSelection,
    ) -> bool {
        let state = sim.state();
        let membership = (
            state.oob_structure_revision(),
            state.operational_membership_revision(),
            state.oob().operational_revision_at(state.clock().elapsed()),
        );
        if self.roster.as_ref().is_some_and(|old| {
            old.physical == *map.units()
                && old.commands == commands.revision()
                && old.mixed == map.explicit_mixed(commands)
                && old.membership == membership
                && old.player == sim.player_faction()
        }) {
            return false;
        }
        self.roster = Some(Roster {
            physical: map.units().clone(),
            commands: commands.revision(),
            mixed: map.explicit_mixed(commands),
            membership,
            player: sim.player_faction(),
        });
        self.selected = recipients(state, map, Some(commands));
        self.selected.retain(|&id| {
            state
                .unit(id)
                .is_some_and(|u| sim.can_command_faction(u.faction()))
        });
        self.previous.clear();
        self.cancelling = false;
        self.advisory.clear();
        true
    }

    fn summarize(&mut self, state: &GameState, outcome: &CommandOutcome, armed: bool) {
        if self
            .revision
            .is_some_and(|(_, receipt, _)| outcome.rail_revision != receipt)
            && let Some(receipt) = &outcome.rail_receipt
        {
            self.advisory.clear();
            if receipt
                .accepted
                .iter()
                .any(|id| self.selected.binary_search(id).is_ok())
            {
                self.cancelling = outcome.rail_target.is_none();
                self.previous.clear();
                self.previous.extend(
                    receipt
                        .accepted
                        .iter()
                        .copied()
                        .filter(|id| self.selected.binary_search(id).is_ok()),
                );
            }
            if let Some((unit, reason)) = receipt
                .excluded
                .iter()
                .find(|(id, _)| self.selected.binary_search(id).is_ok())
            {
                self.advisory = format!(
                    "{} excluded   ·   {unit}   ·   {reason}",
                    receipt.excluded.len()
                );
            }
        }
        self.routes.clear();
        self.route_revision = self.route_revision.saturating_add(1);
        let mut phases = [0usize; 6];
        let mut eta = 0;
        let mut waiting = None;
        let mut first = None;
        let mut batches = BTreeSet::new();
        for &id in &self.selected {
            let Some(order) = state.rail_transport(id) else {
                continue;
            };
            self.previous.insert(id);
            self.cancelling |= order.cancelling;
            phases[match order.phase {
                _ if order.waiting.is_some() => 1,
                RailPhase::Assembly => 0,
                RailPhase::Queued => 1,
                RailPhase::Loading => 2,
                RailPhase::Transit => 3,
                RailPhase::Unloading => 4,
                RailPhase::Reassembly => 5,
            }] += 1;
            eta = eta.max(order.remaining_ticks(state.clock().elapsed()));
            waiting = waiting.or(order.waiting.as_ref());
            if batches.insert(order.batch)
                && let Some(route) = state.rail_transport_route(id)
            {
                first.get_or_insert((route, order.target));
                self.routes.extend(route.edges.iter().copied());
            }
        }
        let active = phases.iter().sum::<usize>();
        self.side = self
            .selected
            .first()
            .filter(|_| active > 0 || armed)
            .and_then(|&id| state.unit(id))
            .map(|u| u.faction());
        if self.side.is_none() {
            return;
        }
        let held = self
            .previous
            .iter()
            .filter(|&&id| {
                state.rail_transport(id).is_none()
                    && state.has_player_order(id)
                    && state.unit(id).is_some_and(|u| u.is_on_map())
            })
            .count();
        self.status = if active == 0 {
            if held > 0 {
                let verb = if self.cancelling {
                    "Stopped"
                } else {
                    "Arrived"
                };
                format!("{verb}   ·   {held} holding   ·   Resume plan to release")
            } else {
                format!(
                    "Strategic redeployment   ·   {} selected",
                    self.selected.len()
                )
            }
        } else {
            let [march, queued, loading, transit, unload, regroup] = phases;
            let counts: Vec<_> = [
                ("marching", march),
                ("waiting", queued),
                ("loading", loading),
                ("in transit", transit),
                ("unloading", unload),
                ("regrouping", regroup),
                ("holding", held),
            ]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(verb, n)| format!("{n} {verb}"))
            .collect();
            let title = if self.cancelling { "Stopping" } else { "Rail" };
            format!("{title}   ·   {}", counts.join("   ·   "))
        };
        self.detail = if let Some((route, target)) = first {
            let station = |cell| {
                state.railway().station_at(cell).map_or_else(
                    || format!("({},{})", cell.q(), cell.r()),
                    |s| s.name.clone(),
                )
            };
            let minutes = eta.saturating_mul(MINUTES_PER_SIMULATION_TICK);
            let prefix = if batches.len() > 1 {
                format!("{} groups   ·   First route   ", batches.len())
            } else {
                String::new()
            };
            format!(
                "{prefix}{} to {}   ·   Capacity {}\nTarget ({}, {})   ·   Last ETA at least {}h {:02}m before delays",
                station(route.embark),
                station(route.disembark),
                route.capacity,
                target.q(),
                target.r(),
                minutes / 60,
                minutes % 60
            )
        } else {
            "Gold stations   ·   Light track open   ·   Red closed   ·   Hover a station for capacity".into()
        };
        if let Some(reason) = waiting {
            self.detail.push_str(&format!("\nWaiting   ·   {reason}"));
        }
    }
}

fn station_tip(state: &GameState, side: FactionId, cell: Cell) -> Option<String> {
    let station = state.railway().station_at(cell)?;
    if !state.rail_cell_open(side, cell) {
        return Some(format!(
            "{} ({}, {})   ·   Closed to your side",
            station.name,
            cell.q(),
            cell.r()
        ));
    }
    let load = state.rail_station_load(station.id);
    let status = if load >= station.capacity {
        "full · wait or redirect"
    } else {
        "open"
    };
    Some(format!(
        "{} ({}, {})   ·   {load}/{} occupied   ·   {status}",
        station.name,
        cell.q(),
        cell.r(),
        station.capacity
    ))
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    sim: Res<SimulationResource>,
    outcome: Res<CommandOutcome>,
    map: Res<MapSelection>,
    commands: Res<FormationSelection>,
    tool: Res<ActiveMapTool>,
    hud: Res<HudLayout>,
    mut view: ResMut<RailView>,
    mut card: Query<(&mut Node, &mut Visibility), With<Card>>,
    mut rows: Query<(&Row, &mut Text, &mut Node), Without<Card>>,
) {
    let Ok((mut panel, mut visible)) = card.single_mut() else {
        return;
    };
    let armed = *tool == ActiveMapTool::Rail;
    let state = sim.state();
    let toolbar = hud.rect(HudPanel::Toolbar);
    if toolbar.is_none() || (!armed && state.rail_transport_stats().active == 0) {
        if view.revision.is_some() {
            *view = RailView::default();
            *visible = Visibility::Hidden;
        }
        return;
    }
    let roster_changed =
        (view.roster.is_none() || map.is_changed() || commands.is_changed() || sim.is_changed())
            && view.update_roster(&sim, &map, &commands);
    let revision = (
        state.rail_transport_revision(),
        outcome.rail_revision,
        armed,
    );
    let changed = roster_changed || view.revision != Some(revision);
    if changed {
        view.summarize(state, &outcome, armed);
        view.revision = Some(revision);
    }
    let Some(side) = view.side else {
        visible.set_if_neq(Visibility::Hidden);
        return;
    };
    let Some(toolbar) = toolbar else { return };
    let top = hud
        .rect(HudPanel::Strip)
        .map_or(8., |strip| strip.max.y + 8.);
    let width = toolbar.width().min(486.);
    let placement = (px(toolbar.min.x), px(top), px(width));
    if (panel.left, panel.top, panel.width) != placement {
        (panel.left, panel.top, panel.width) = placement;
    }
    visible.set_if_neq(Visibility::Visible);
    if !changed && view.hover == map.hovered() && !sim.is_changed() {
        return;
    }
    view.hover = map.hovered();
    view.tooltip = view
        .hover
        .and_then(|cell| station_tip(state, side, cell))
        .unwrap_or_default();
    for (row, mut text, mut node) in &mut rows {
        let line = match row {
            Row::Service => &view.status,
            Row::Detail => &view.detail,
            Row::Advisory => &view.advisory,
            Row::Station => &view.tooltip,
        };
        let display = if line.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        if text.as_str() != line.as_str() {
            text.0.clone_from(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::{CommandResult, FormationId, GameCommand};

    #[test]
    fn roster_separates_a_physical_hq_from_its_command_and_reuses_camera_independent_membership() {
        let sim = SimulationResource::provisional();
        let before = sim.state().clone();
        let mut commands = FormationSelection::default();
        let division = FormationId::new(110);
        let hq = before.oob().formation(division).unwrap().hq_unit().unwrap();
        commands.select(division);
        let mut map = MapSelection::default();
        let mut view = RailView::default();
        assert!(view.update_roster(&sim, &map, &commands));
        assert_eq!(view.selected, before.player_order_units(division));
        assert!(view.selected.contains(&hq));
        assert!(!view.update_roster(&sim, &map, &commands));
        map.select_unit(hq, FactionId::SideA, false);
        assert!(view.update_roster(&sim, &map, &commands));
        assert_eq!(view.selected, [hq]);
        assert_eq!(
            station_tip(&before, FactionId::SideA, Cell::new(-4, 8)),
            None
        );
        assert_eq!(sim.state(), &before);
    }

    fn free_play() -> SimulationResource {
        let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let imported = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
        let rivers = ech_sim::RiverCrossings::from_imported(
            &imported.rivers,
            &imported.map,
            ech_sim::RiverCrossingRules::v1(),
        )
        .unwrap();
        let state = ech_sim::build_free_play_with_railway(imported.map, rivers).unwrap();
        SimulationResource::for_player(state, FactionId::SideA)
    }

    #[test]
    #[ignore = "uses the installed Northern Italy V3 map"]
    fn railway_singleton_keeps_its_identity_but_loses_its_selected_hex_while_aboard() {
        let mut sim = free_play();
        let id = UnitId::new(1090);
        let target = Cell::new(-4, 8);
        let mut map = MapSelection::default();
        map.select_unit(id, FactionId::SideA, false);
        map.set_selected(Some(sim.unit(id).unwrap().position()));
        let result = sim
            .apply_player_command(&GameCommand::RailRedeploy {
                unit_ids: vec![id],
                target,
            })
            .unwrap();
        assert!(
            matches!(result, CommandResult::RailRedeployment(receipt) if receipt.accepted == [id])
        );
        for _ in 0..256 {
            if sim.unit(id).unwrap().is_in_rail_transit() {
                break;
            }
            sim.advance_one_tick();
        }
        assert!(map.passengers_only(&sim));
        let before = sim.state().clone();
        let mut app = App::new();
        app.insert_resource(sim)
            .insert_resource(map)
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>();
        crate::selection::install_terrain_selection_test_input(&mut app);
        app.update();
        let map = app.world().resource::<MapSelection>();
        assert_eq!(map.single_selected_unit(), Some(id));
        assert_eq!(map.selected(), None);
        assert_eq!(recipients(&before, map, None), [id]);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    #[ignore = "uses the installed Northern Italy V3 map"]
    fn railway_readouts_follow_dispatch_and_stop_without_changing_authority() {
        let side = FactionId::SideA;
        let mut sim = free_play();
        let target = Cell::new(-4, 8);
        let mut formations = FormationSelection::default();
        formations.select(FormationId::new(110));
        let mut view = RailView::default();
        let map = MapSelection::default();
        assert!(view.update_roster(&sim, &map, &formations));
        assert!(
            station_tip(sim.state(), side, target)
                .unwrap()
                .contains("South Fields")
        );
        let mut outcome = CommandOutcome::default();
        view.revision = Some((sim.state().rail_transport_revision(), 0, true));
        for stop in [false, true] {
            let unit_ids = view.selected.clone();
            let command = if stop {
                GameCommand::CancelRailRedeployment { unit_ids }
            } else {
                GameCommand::RailRedeploy { unit_ids, target }
            };
            let CommandResult::RailRedeployment(receipt) =
                sim.apply_player_command(&command).unwrap()
            else {
                panic!("expected a railway receipt");
            };
            assert!(!receipt.accepted.is_empty());
            outcome.rail_revision += 1;
            outcome.rail_target = (!stop).then_some(target);
            outcome.rail_receipt = Some(receipt);
            let before = sim.state().clone();
            view.summarize(sim.state(), &outcome, true);
            if stop {
                assert!(view.routes.is_empty());
                assert!(view.status.contains("Stopped"));
            } else {
                assert!(!view.routes.is_empty());
                assert!(view.detail.contains("ETA"));
                assert!(view.detail.contains("Capacity"));
            }
            view.revision = Some((
                sim.state().rail_transport_revision(),
                outcome.rail_revision,
                true,
            ));
            assert_eq!(sim.state(), &before);
        }
    }
}
