//! Fresh, finite personnel/command scenario over caller-owned Northern Italy V2 terrain.
use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    CommandResult, FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord,
    GameCommand, GameState, MovementProfile, OperationalAssignment, PersonnelConfig,
    PersonnelCounts, PersonnelPools, SimTick, SupplyConfig, SupplyOffReplacementPolicy,
    SupplySource, SupplySourceId, TerritorialControl, Unit, UnitId, UnitRole,
};

pub const PERSONNEL_COMMAND_SCENARIO_ID: &str = "italy-personnel-command-v1";
pub const NATIONAL_RESOURCES_SCENARIO_ID: &str = "italy-countries-v1";
pub const PERSONNEL_COMMAND_DEPLETED: UnitId = UnitId::new(1001);
pub const PERSONNEL_COMMAND_BOTTLENECK: UnitId = UnitId::new(1002);
pub const PERSONNEL_COMMAND_ISOLATED: UnitId = UnitId::new(1040);
pub const PERSONNEL_COMMAND_ASSIGNABLE: FormationId = FormationId::new(140);
pub const PERSONNEL_COMMAND_PARENT: FormationId = FormationId::new(102);
pub const PERSONNEL_COMMAND_POCKET: MicroHexCoord = MicroHexCoord::new(-8, 6);

/// Existing Basic Supply v1, explicitly enabled only for this new scenario.
#[must_use]
pub fn personnel_command_supply_config() -> SupplyConfig {
    SupplyConfig::v1(vec![
        SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(-5, 1),
            output_per_cycle: 256,
            range_cost: 32,
        },
        SupplySource {
            id: SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: MicroHexCoord::new(5, -1),
            output_per_cycle: 256,
            range_cost: 32,
        },
    ])
}

/// No opening orders or generated terrain. Higher-command HQs are authored once,
/// before the scenario's initial personnel endowment is counted.
pub fn build_personnel_command_demo(map: MicroHexMap) -> Result<GameState, String> {
    build_staffed_sandbox(map, |state| {
        state.enable_supply(personnel_command_supply_config())?;
        state.enable_personnel(PersonnelConfig::v1(
            [PersonnelPools::new(600, 60, 6, 2); 2],
            SupplyOffReplacementPolicy::Blocked,
        ))
    })
}

/// Country A has two local distribution points backed by its single national reserve.
#[must_use]
pub fn national_resources_supply_config() -> SupplyConfig {
    let mut config = personnel_command_supply_config();
    config.sources.push(SupplySource {
        id: SupplySourceId::new(3),
        faction: FactionId::SideA,
        location: MicroHexCoord::new(-2, 0),
        output_per_cycle: 256,
        range_cost: 32,
    });
    config
}

/// Checked-in V2 roster with independently funded prototype countries.
pub fn build_national_resources_demo(map: MicroHexMap) -> Result<GameState, String> {
    build_staffed_sandbox(map, |state| {
        state.enable_supply(national_resources_supply_config())?;
        crate::install_national_resources_demo(state)
    })
}

fn build_staffed_sandbox(
    map: MicroHexMap,
    install_resources: impl FnOnce(&mut GameState) -> Result<(), String>,
) -> Result<GameState, String> {
    let template = crate::build_provisional_scenario(
        ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let mut state = GameState::new(map);
    let coordinates: Vec<_> = state.map().iter().map(|tile| tile.coordinate()).collect();
    for coordinate in coordinates {
        let faction = if coordinate.q() > 0 || coordinate.distance_to(PERSONNEL_COMMAND_POCKET) == 2
        {
            FactionId::SideB
        } else {
            FactionId::SideA
        };
        state
            .set_control(coordinate, TerritorialControl::Controlled(faction))
            .map_err(|error| format!("personnel sandbox control: {error:?}"))?;
    }
    // Reserve purposeful demonstration locations before other ordinary units.
    let fixed = [
        (1001, MicroHexCoord::new(-1, 0)),
        (1002, MicroHexCoord::new(-2, 0)),
        (1003, MicroHexCoord::new(0, 0)),
        (1040, PERSONNEL_COMMAND_POCKET),
        (2001, MicroHexCoord::new(1, 0)),
        (2002, MicroHexCoord::new(1, -1)),
    ];
    for (id, position) in fixed {
        let unit = template
            .unit(UnitId::new(id))
            .ok_or("missing personnel demo template unit")?;
        insert_from_template(&mut state, unit, position)?;
    }
    for unit in template
        .units()
        .filter(|unit| !fixed.iter().any(|(id, _)| *id == unit.id().value()))
    {
        let position = placement(&state, unit.faction(), unit.position())?;
        insert_from_template(&mut state, unit, position)?;
    }
    let mut definition = template.oob().definition().clone();
    for (faction, base, unit_base, side, sign) in [
        (FactionId::SideA, 100, 1000, "A", -1),
        (FactionId::SideB, 200, 2000, "B", 1),
    ] {
        let army = FormationId::new(base + 1);
        let corps = FormationId::new(base + 2);
        for (formation, kind, hq, parent, q, slot, name) in [
            (
                army,
                FormationKind::Army,
                unit_base + 92,
                None,
                sign * 7,
                8,
                "Personnel Army",
            ),
            (
                corps,
                FormationKind::ArmyCorps,
                unit_base + 91,
                Some(army),
                sign * 6,
                0,
                "Personnel Corps",
            ),
        ] {
            let position = placement(&state, faction, MicroHexCoord::new(q, 0))?;
            state
                .insert_unit(Unit::new_with_role(
                    UnitId::new(hq),
                    faction,
                    format!("{side} {name} HQ"),
                    position,
                    MovementProfile::ProvisionalGround,
                    UnitRole::Headquarters,
                ))
                .map_err(|error| error.to_string())?;
            definition.formations.push(
                FormationRecord::new(
                    formation,
                    kind,
                    faction,
                    format!("{side} {name}"),
                    parent,
                    slot,
                    None,
                    Some(UnitId::new(hq)),
                    true,
                )
                .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
            );
        }
        for (offset, child) in [base + 10, base + 30].into_iter().enumerate() {
            let id = base + offset as u32;
            definition
                .operational_assignments
                .push(OperationalAssignment {
                    assignment_id: id,
                    assignee: FormationId::new(child),
                    operational_parent: corps,
                    effective_tick: SimTick::ZERO,
                    expiry_tick: None,
                    sequence: u64::from(id),
                });
        }
    }
    state
        .install_order_of_battle(definition)
        .map_err(|error| error.to_string())?;
    install_resources(&mut state)?;
    state.set_initial_unit_personnel(
        PERSONNEL_COMMAND_DEPLETED,
        PersonnelCounts::new(480, 48, 12),
    )?;
    state.set_initial_unit_personnel(
        PERSONNEL_COMMAND_BOTTLENECK,
        PersonnelCounts::new(800, 8, 2),
    )?;
    state.set_initial_unit_personnel(
        PERSONNEL_COMMAND_ISOLATED,
        PersonnelCounts::new(400, 40, 10),
    )?;
    // Both factions have actual eligible demand; the same rules run independently.
    state.set_initial_unit_personnel(UnitId::new(2001), PersonnelCounts::new(640, 64, 16))?;
    state.enable_named_commanders(0x4543_4820_3501)?;
    for (faction, formations) in [
        (FactionId::SideA, [112, 115]),
        (FactionId::SideB, [212, 215]),
    ] {
        let country = state
            .unique_country_for_faction(faction)
            .ok_or_else(|| format!("personnel sandbox has no unique country for side {faction}"))?;
        for id in formations {
            let result = state
                .apply_country_command(
                    country,
                    &GameCommand::KeepFormationIndependent {
                        issuing_faction: faction,
                        formation: FormationId::new(id),
                        keep: true,
                    },
                )
                .map_err(|error| format!("personnel sandbox independence authority: {error:?}"))?;
            if !matches!(
                result,
                CommandResult::CommandAssignment(
                    crate::CommandAssignmentResult::IndependenceRetained { keep: true, .. }
                )
            ) {
                return Err(format!("personnel sandbox independence: {result:?}"));
            }
        }
    }
    state.validate_personnel()?;
    state.validate_named_commanders()?;
    Ok(state)
}

fn placement(
    state: &GameState,
    faction: FactionId,
    desired: MicroHexCoord,
) -> Result<MicroHexCoord, String> {
    state
        .map()
        .iter()
        .filter(|tile| tile.is_traversable())
        .map(|tile| tile.coordinate())
        .filter(|&coordinate| {
            state.control_at(coordinate) == Some(TerritorialControl::Controlled(faction))
                && state.occupants_at(coordinate).is_empty()
        })
        .min_by_key(|coordinate| (coordinate.distance_to(desired), *coordinate))
        .ok_or_else(|| "no legal personnel sandbox placement".into())
}

fn insert_from_template(
    state: &mut GameState,
    unit: &Unit,
    position: MicroHexCoord,
) -> Result<(), String> {
    state
        .insert_unit(Unit::new_with_role(
            unit.id(),
            unit.faction(),
            unit.technical_label(),
            position,
            unit.movement_profile(),
            unit.role(),
        ))
        .map_err(|error| error.to_string())
}
