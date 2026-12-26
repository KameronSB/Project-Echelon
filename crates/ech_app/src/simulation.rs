use crate::session::SessionAppExt;
use std::collections::BTreeSet;

use bevy::prelude::*;
use ech_core::{
    Elevation, MicroHexCoord, MicroHexTile, SyntheticMapConfig, generate_synthetic_map,
};
use ech_sim::{
    CommandResult, ContactFrictionRule, CountryId, FactionId, GameCommand, GameState,
    MovementOrder, SimClock, TickOutcome, Unit, UnitId, build_provisional_scenario,
};

/// Cached presentation bounds derived from the authoritative map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SimulationMapBounds {
    pub(crate) minimum_q: i32,
    pub(crate) maximum_q: i32,
    pub(crate) minimum_r: i32,
    pub(crate) maximum_r: i32,
    pub(crate) minimum_elevation: Elevation,
    pub(crate) maximum_elevation: Elevation,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ObjectiveDemoContext {
    pub(crate) player_formation: ech_sim::FormationId,
    pub(crate) player_source: ech_sim::FrontLineOrderId,
    pub(crate) focus: MicroHexCoord,
    pub(crate) hold_target: MicroHexCoord,
    pub(crate) capture_target: MicroHexCoord,
}

/// Bevy resource wrapper around the pure-Rust authoritative simulation.
#[derive(Resource)]
pub(crate) struct SimulationResource {
    state: GameState,
    map_bounds: Option<SimulationMapBounds>,
    player_country: Option<CountryId>,
    pub(crate) objective_demo: Option<ObjectiveDemoContext>,
}

impl SimulationResource {
    pub(crate) fn provisional() -> Self {
        let map = generate_synthetic_map(SyntheticMapConfig::demonstration())
            .expect("the fixed radius-10 synthetic map is representable");
        let state = build_provisional_scenario(map)
            .expect("the provisional units have unique valid traversable placements");
        Self::new(state)
    }

    pub(crate) fn new(state: GameState) -> Self {
        let map_bounds = simulation_map_bounds(&state);
        Self {
            state,
            map_bounds,
            player_country: None,
            objective_demo: None,
        }
    }

    /// Opt-in encounters have a player actor; the ordinary sandbox stays open.
    pub(crate) fn for_player(state: GameState, faction: FactionId) -> Self {
        Self {
            player_country: Some(CountryId::legacy(faction)),
            ..Self::new(state)
        }
    }

    pub(crate) fn can_command_faction(&self, faction: FactionId) -> bool {
        self.player_country.is_none() || self.player_faction() == Some(faction)
    }

    /// Read-only actor boundary for client command adapters; admission still runs in ech_sim.
    pub(crate) fn permits_command(&self, command: &GameCommand) -> bool {
        if self.routes_to_country(command) {
            return self
                .strategic_country()
                .is_some_and(|country| self.state.command_belongs_to_country(country, command));
        }
        self.player_country.is_none()
            || self
                .player_faction()
                .is_some_and(|faction| self.state.command_belongs_to_faction(faction, command))
    }

    pub(crate) fn apply_player_command(
        &mut self,
        command: &GameCommand,
    ) -> Result<CommandResult, ech_sim::CommandAuthorityRejection> {
        if self.routes_to_country(command) {
            let rejection = ech_sim::CommandAuthorityRejection {
                issuing_faction: self.player_faction().unwrap_or(FactionId::SideA),
            };
            let country = self.strategic_country().ok_or(rejection)?;
            return self
                .state
                .apply_country_command(country, command)
                .map_err(|_| rejection);
        }
        match self.player_faction() {
            Some(faction) => self.state.apply_faction_command(faction, command),
            None if self.player_country.is_none() => Ok(self.state.apply_command(command)),
            None => Err(ech_sim::CommandAuthorityRejection {
                issuing_faction: FactionId::SideA,
            }),
        }
    }

    pub(crate) const fn state(&self) -> &GameState {
        &self.state
    }

    pub(crate) fn player_faction(&self) -> Option<FactionId> {
        self.player_country
            .and_then(|id| self.state.country(id))
            .map(|country| country.faction)
    }

    /// Sessions select their trusted country independently of map selection and orders.
    pub(crate) fn controlled_country(&self) -> CountryId {
        self.player_country
            .unwrap_or(CountryId::legacy(FactionId::SideA))
    }

    /// Explicit national accounts require the session's trusted player country.
    /// Older open sandboxes have one default account per tactical side.
    pub(crate) fn strategic_country(&self) -> Option<CountryId> {
        let country = self.player_country.or_else(|| {
            (!self.state.uses_explicit_countries()).then_some(CountryId::legacy(FactionId::SideA))
        })?;
        self.state.country(country).map(|_| country)
    }

    pub(crate) fn can_inspect_unit_personnel(&self, unit: UnitId) -> bool {
        self.strategic_country()
            .is_some_and(|owner| self.state.unit_country(unit) == Some(owner))
    }

    fn routes_to_country(&self, command: &GameCommand) -> bool {
        matches!(
            command,
            GameCommand::ChangeTemplate { .. }
                | GameCommand::Reorganise { .. }
                | GameCommand::CancelHandoff { .. }
                | GameCommand::SetCommandRetention { .. }
                | GameCommand::DisbandEmptyCommand { .. }
        ) || (self.state.uses_explicit_countries() && command.requires_country_authority())
    }

    /// Session-owned local actor; changing it never changes authoritative ownership.
    pub(crate) fn set_player_faction(&mut self, faction: FactionId) {
        if self.state.opponent().is_none_or(|ai| ai.faction != faction) {
            self.player_country = Some(CountryId::legacy(faction));
        }
    }

    pub(crate) fn enable_equipment(&mut self) -> Result<(), String> {
        self.state
            .enable_equipment(&ech_sim::EquipmentSetup::default())
    }

    pub(crate) fn enable_free_play_opponent(
        &mut self,
        human: FactionId,
        legacy_review: bool,
    ) -> Result<(), String> {
        if legacy_review {
            self.state.enable_free_play_opponent(human)?;
        } else {
            self.state.enable_free_play_opponent_v3(human)?;
        }
        self.set_player_faction(human);
        Ok(())
    }

    pub(crate) fn enable_free_play_opponent_v31(
        &mut self,
        human: FactionId,
        posture: ech_sim::ForcePosture,
    ) -> Result<(), String> {
        self.state.enable_free_play_opponent_v31(human, posture)?;
        self.set_player_faction(human);
        Ok(())
    }

    /// Opt-in developer openings use the same host choice as ordinary play.
    pub(crate) fn prepare_frontage_review(
        &mut self,
        review: crate::scenario_catalogue::reviews::Review,
    ) -> Result<Option<ech_sim::FormationId>, String> {
        use crate::scenario_catalogue::reviews::Opening;
        if self.clock().elapsed().value() != 0
            || self.player_faction() != Some(review.human())
            || self.state.opponent().is_some() != review.against_ai()
        {
            return Err(
                "Review requires a fresh Free Play session with the specified countries".into(),
            );
        }
        let mut focus = None;
        match review.opening {
            Opening::Manual(demo) => ech_sim::prepare_frontage_demo(&mut self.state, demo)?,
            Opening::Observe(_) | Opening::Adaptive(_) => {}
            Opening::Counterattack => {
                self.state.advance_ticks(192);
                ech_sim::prepare_counteroffensive_demo(&mut self.state)?;
            }
            Opening::Industry(review) => {
                let (game, owner) = review.build(
                    self.state.map().clone(),
                    self.state.river_crossings().clone(),
                )?;
                self.state = game;
                focus = Some(
                    if self.player_faction() == Some(ech_sim::FactionId::SideB) {
                        ech_sim::FormationId::new(210)
                    } else {
                        owner
                    },
                );
            }
            Opening::Support(review) => {
                let mut game = ech_sim::build_support_northern_italy_free_play(
                    self.state.map().clone(),
                    self.state.river_crossings().clone(),
                )?;
                game.prepare_support_review(review)?;
                self.state = game;
                focus = Some(ech_sim::FormationId::new(110));
            }
            Opening::Fire(review) => {
                let mut game = ech_sim::build_artillery_northern_italy_free_play(
                    self.state.map().clone(),
                    self.state.river_crossings().clone(),
                )?;
                game.prepare_fire_review(review)?;
                self.state = game;
                focus = Some(ech_sim::FormationId::new(110));
            }
            Opening::Roles(roles) => {
                use ech_sim::RoleReview::*;
                let mut mixed = ech_sim::build_mixed_northern_italy_free_play(
                    self.state.map().clone(),
                    self.state.river_crossings().clone(),
                )?;
                mixed.prepare_role_review(roles)?;
                self.state = mixed;
                focus = Some(ech_sim::FormationId::new(match roles {
                    Recon => 20049,
                    Transfer => 20050,
                    Loan => 130,
                    _ => 110,
                }));
            }
            Opening::March(review) => {
                // Restoring the nested save envelope inside Bevy's session
                // transition exceeds the Windows debug main-thread stack.
                // Join before publishing, with no asynchronous simulation ticks.
                focus = Some(if review == ech_sim::MarchReview::Reload {
                    std::thread::scope(|scope| {
                        std::thread::Builder::new()
                            .name("ech-march-restore".into())
                            .stack_size(8 * 1024 * 1024)
                            .spawn_scoped(scope, || self.state.prepare_march_review(review))
                            .map_err(|error| format!("Cannot start march restore worker. {error}"))?
                            .join()
                            .map_err(|_| "March restore worker failed".to_owned())?
                    })?
                } else {
                    self.state.prepare_march_review(review)?
                });
            }
            Opening::Strength(review) => focus = Some(self.state.prepare_strength_review(review)?),
        }
        if review.key == "design-v2-legacy" {
            let actor = self.strategic_country().ok_or("Missing template owner")?;
            self.state
                .seed_legacy_regiment(actor)
                .map_err(|e| e.to_string())?;
        }
        let remaining = review
            .tick
            .checked_sub(self.clock().elapsed().value())
            .ok_or("Opening passed the review tick")?;
        self.state.advance_ticks(remaining);
        Ok(focus)
    }

    pub(crate) fn take_over_opponent(&mut self, target: FactionId) -> Result<(), String> {
        let actor = self.player_country.ok_or("No player country is active.")?;
        self.state.take_over_opponent(actor, target)
    }

    /// A completed encounter stays inspectable but cannot resume gameplay.
    pub(crate) fn encounter_finished(&self) -> bool {
        self.state
            .playable_encounter()
            .is_some_and(ech_sim::EncounterState::terminal)
    }

    /// Returns the authoritative simulation clock.
    #[must_use]
    pub(crate) const fn clock(&self) -> &SimClock {
        self.state.clock()
    }

    /// Advances authoritative simulation time by exactly one tick and returns
    /// the focused unit change set consumed by presentation invalidation.
    pub(crate) fn advance_one_tick(&mut self) -> TickOutcome {
        self.state.advance_one_tick_detailed()
    }

    /// Applies an authoritative command and returns its deterministic result.
    #[cfg(any(debug_assertions, test))]
    pub(crate) fn apply_command(&mut self, command: &GameCommand) -> CommandResult {
        self.state.apply_command(command)
    }

    pub(crate) fn tile(&self, coordinate: MicroHexCoord) -> Option<&MicroHexTile> {
        self.state.map().get(coordinate)
    }

    pub(crate) fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.state.unit(id)
    }

    pub(crate) fn order(&self, id: UnitId) -> Option<&MovementOrder> {
        self.state.order(id)
    }

    #[allow(dead_code)]
    pub(crate) fn has_hostile_adjacent(&self, faction: FactionId, coord: MicroHexCoord) -> bool {
        self.state.has_hostile_adjacent(faction, coord)
    }

    #[allow(dead_code)]
    pub(crate) const fn contact_friction(&self) -> ContactFrictionRule {
        self.state.contact_friction()
    }

    pub(crate) const fn oob_version(&self) -> u64 {
        self.state.oob_structure_revision()
    }

    pub(crate) const fn map_bounds(&self) -> Option<SimulationMapBounds> {
        self.map_bounds
    }
}

/// Client-local change set used to invalidate presentation caches once per frame.
#[derive(Resource, Default)]
pub(crate) struct PresentationInvalidations {
    changed_units: BTreeSet<UnitId>,
}

impl PresentationInvalidations {
    pub(crate) fn mark_unit(&mut self, id: UnitId) {
        self.changed_units.insert(id);
    }

    pub(crate) fn mark_units(&mut self, ids: &[UnitId]) {
        self.changed_units.extend(ids.iter().copied());
    }

    pub(crate) const fn changed_units(&self) -> &BTreeSet<UnitId> {
        &self.changed_units
    }
}

fn clear_presentation_invalidations(mut invalidations: ResMut<PresentationInvalidations>) {
    invalidations.changed_units.clear();
}

/// Ordered queue of authoritative commands awaiting application at the next
/// deterministic boundary. Drained and applied in insertion order before the
/// simulation clock advances each frame.
#[derive(Resource, Default)]
pub(crate) struct CommandQueue {
    commands: Vec<GameCommand>,
}

impl CommandQueue {
    pub(crate) fn push(&mut self, command: GameCommand) {
        self.commands.push(command);
    }

    pub(crate) fn drain(&mut self) -> Vec<GameCommand> {
        std::mem::take(&mut self.commands)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// Latest command outcome relevant to the selected unit, for display.
#[derive(Resource, Default, Clone, Debug)]
pub(crate) struct CommandOutcome {
    /// A concurrent map order cannot overwrite the editor's publication receipt.
    pub(crate) template_result: Option<CommandResult>,
    pub(crate) intelligence_result: Option<(ech_sim::FormationId, ech_sim::IntelligenceResult)>,
    pub(crate) result: Option<CommandResult>,
    pub(crate) authority_rejection: Option<ech_sim::CommandAuthorityRejection>,
    /// Retain relocation feedback when another command shares this frame boundary.
    pub(crate) relocation_result:
        Option<Result<ech_sim::RelocationCommandResult, ech_sim::CommandAuthorityRejection>>,
    pub(crate) relocation_revision: u64,
    pub(crate) advance_receipt: Option<(ech_sim::FormationId, String)>,
    pub(crate) advance_revision: u64,
    /// The clicked point can differ from every assigned flank position.
    /// Keep this receipt through unrelated commands at the same boundary.
    pub(crate) player_order_target: Option<MicroHexCoord>,
    pub(crate) player_order_redeploy: bool,
    pub(crate) player_order_append: bool,
    /// Captured immediately before replacement, while the previous leg exists.
    pub(crate) redirected_in_transit: bool,
    pub(crate) player_order: Option<ech_sim::GroupAreaMoveResult>,
    pub(crate) player_order_revision: u64,
    /// Dedicated outcome survives unrelated commands at the same boundary.
    pub(crate) objective_result: Option<
        Result<ech_sim::FrontLineObjectiveCommandResult, ech_sim::CommandAuthorityRejection>,
    >,
    pub(crate) objective_revision: u64,
    /// Retain attachment admission feedback across unrelated command results.
    pub(crate) battle_group_result:
        Option<Result<ech_sim::BattleGroupCommandResult, ech_sim::CommandAuthorityRejection>>,
    pub(crate) battle_group_revision: u64,
    pub(crate) personnel_result: Option<Result<CommandResult, ech_sim::CommandAuthorityRejection>>,
    pub(crate) personnel_revision: u64,
}

fn simulation_map_bounds(state: &GameState) -> Option<SimulationMapBounds> {
    let mut tiles = state.map().iter();
    let first = *tiles.next()?;
    let first_coordinate = first.coordinate();
    let mut bounds = SimulationMapBounds {
        minimum_q: first_coordinate.q(),
        maximum_q: first_coordinate.q(),
        minimum_r: first_coordinate.r(),
        maximum_r: first_coordinate.r(),
        minimum_elevation: first.elevation(),
        maximum_elevation: first.elevation(),
    };

    for tile in tiles {
        let coordinate = tile.coordinate();
        bounds.minimum_q = bounds.minimum_q.min(coordinate.q());
        bounds.maximum_q = bounds.maximum_q.max(coordinate.q());
        bounds.minimum_r = bounds.minimum_r.min(coordinate.r());
        bounds.maximum_r = bounds.maximum_r.max(coordinate.r());
        bounds.minimum_elevation = bounds.minimum_elevation.min(tile.elevation());
        bounds.maximum_elevation = bounds.maximum_elevation.max(tile.elevation());
    }

    Some(bounds)
}

pub(crate) struct SimulationPlugin;

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(if crate::session::starts_in_menu(app) {
            SimulationResource::new(GameState::new(ech_core::MicroHexMap::new()))
        } else if let Some(state) = crate::timing_capture::scale_roster() {
            SimulationResource::new(state)
        } else {
            SimulationResource::provisional()
        })
        .init_session_resource::<CommandQueue>()
        .init_session_resource::<CommandOutcome>()
        .init_session_resource::<PresentationInvalidations>()
        .add_session_systems(First, clear_presentation_invalidations);
    }
}

/// Creates a Corps explicitly for tests which exercise operational ownership.
#[cfg(test)]
pub(crate) fn create_test_corps(state: &mut GameState, faction: FactionId) -> ech_sim::FormationId {
    let base = if faction == FactionId::SideA { 0 } else { 100 };
    let result = state.apply_command(&GameCommand::CreateCorps {
        issuing_faction: faction,
        subordinate_formations: [110, 130, 140, 115, 112]
            .map(|id| ech_sim::FormationId::new(id + base))
            .to_vec(),
    });
    match result {
        CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
            corps_id, ..
        }) => corps_id,
        other => panic!("explicit fixture Corps creation failed: {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use ech_sim::{CommandResult, GameCommand, UnitId};

    use super::SimulationResource;

    #[test]
    fn defensive_encounter_player_commands_reject_opponent_but_sandbox_remains_open() {
        let state = SimulationResource::provisional().state;
        let mut encounter =
            SimulationResource::for_player(state.clone(), ech_sim::FactionId::SideA);
        let mut sandbox = SimulationResource::new(state);
        let command = GameCommand::ClearMovementPlan {
            unit_id: UnitId::new(2001),
        };
        let before = encounter.state().clone();
        assert!(encounter.apply_player_command(&command).is_err());
        assert_eq!(encounter.state(), &before);
        assert!(sandbox.apply_player_command(&command).is_ok());
    }

    #[test]
    fn playable_startup_does_not_install_hidden_demonstration_frontlines() {
        let simulation = SimulationResource::provisional();

        assert_eq!(simulation.state().front_line_orders().count(), 0);
    }

    #[test]
    fn rejected_command_does_not_change_focused_authoritative_revisions() {
        let mut simulation = SimulationResource::provisional();
        let before = (
            simulation.state().occupancy_revision(),
            simulation.state().control_revision(),
            simulation.state().movement_rule_revision(),
            simulation.state().unit_state_revision(),
            simulation.state().combat_revision(),
            simulation.state().front_line_revision(),
        );

        assert_eq!(
            simulation.apply_command(&GameCommand::ClearMovementPlan {
                unit_id: UnitId::new(u32::MAX),
            }),
            CommandResult::UnknownUnit(UnitId::new(u32::MAX))
        );
        assert_eq!(
            before,
            (
                simulation.state().occupancy_revision(),
                simulation.state().control_revision(),
                simulation.state().movement_rule_revision(),
                simulation.state().unit_state_revision(),
                simulation.state().combat_revision(),
                simulation.state().front_line_revision(),
            )
        );
    }
}
