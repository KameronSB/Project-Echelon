//! A small, fresh command sandbox for individual Battalion loans and Basic Supply v1.
//! Terrain and river content belong to the caller's validated map package.

use ech_core::{MicroHexCoord, MicroHexMap};

use crate::{
    FactionId, FormationCapabilities, FormationId, FormationKind, FormationRecord, GameState,
    MovementProfile, OobStructuralPolicy, OrderOfBattleDefinition, SupplyConfig,
    TerritorialControl, Unit, UnitId, UnitRole,
};

pub const BATTLE_GROUP_SUPPLY_DEMO_SCENARIO_ID: &str = "italy-v3-battle-groups-supply-v1";
pub const BATTLE_GROUP_SUPPLY_DEMO_HOST: FormationId = FormationId::new(112);
pub const BATTLE_GROUP_SUPPLY_DEMO_CONNECTED: UnitId = UnitId::new(1010);
pub const BATTLE_GROUP_SUPPLY_DEMO_ISOLATED: UnitId = UnitId::new(1060);
pub const BATTLE_GROUP_SUPPLY_DEMO_ISOLATED_POSITION: MicroHexCoord = MicroHexCoord::new(-8, 6);

struct DemoUnit {
    id: u32,
    label: &'static str,
    position: MicroHexCoord,
    role: UnitRole,
}

impl DemoUnit {
    const fn battalion(id: u32, label: &'static str, q: i32, r: i32) -> Self {
        Self {
            id,
            label,
            position: MicroHexCoord::new(q, r),
            role: UnitRole::Battalion,
        }
    }

    const fn headquarters(id: u32, label: &'static str, q: i32, r: i32) -> Self {
        Self {
            id,
            label,
            position: MicroHexCoord::new(q, r),
            role: UnitRole::Headquarters,
        }
    }
}

const UNITS: [DemoUnit; 18] = [
    DemoUnit::battalion(1010, "A Host 1 - Connected low stock", -5, 1),
    DemoUnit::battalion(1011, "A Host 2", -4, 2),
    DemoUnit::battalion(1012, "A Host 3", -3, 2),
    DemoUnit::headquarters(1190, "A Battle Group Host HQ", -4, 0),
    DemoUnit::battalion(1020, "A North 1 - Borrow me", -8, -2),
    DemoUnit::battalion(1021, "A North 2", -8, -1),
    DemoUnit::battalion(1022, "A North 3", -7, -2),
    DemoUnit::headquarters(1490, "A North Donor HQ", -9, -1),
    DemoUnit::battalion(1040, "A South 1 - Borrow me", -6, 3),
    DemoUnit::battalion(1041, "A South 2", -7, 3),
    DemoUnit::battalion(1042, "A South 3", -5, 3),
    DemoUnit::headquarters(1590, "A South Donor HQ", -5, 4),
    DemoUnit::battalion(1060, "A Pocket 1 - Isolated low stock", -8, 6),
    DemoUnit::battalion(1061, "A Pocket 2", -7, 6),
    DemoUnit::headquarters(1690, "A Pocket HQ", -9, 6),
    DemoUnit::battalion(2010, "B Stationary 1", 5, 0),
    DemoUnit::battalion(2011, "B Stationary 2", 6, -1),
    DemoUnit::headquarters(2190, "B Stationary HQ", 5, -1),
];

struct DemoRegiment {
    id: u32,
    label: &'static str,
    hq: u32,
    battalions: &'static [u32],
}

const REGIMENTS: [DemoRegiment; 5] = [
    DemoRegiment {
        id: 112,
        label: "A Battle Group Host Regiment",
        hq: 1190,
        battalions: &[1010, 1011, 1012],
    },
    DemoRegiment {
        id: 130,
        label: "A North Donor Regiment",
        hq: 1490,
        battalions: &[1020, 1021, 1022],
    },
    DemoRegiment {
        id: 140,
        label: "A South Donor Regiment",
        hq: 1590,
        battalions: &[1040, 1041, 1042],
    },
    DemoRegiment {
        id: 160,
        label: "A Isolated Pocket Regiment",
        hq: 1690,
        battalions: &[1060, 1061],
    },
    DemoRegiment {
        id: 212,
        label: "B Stationary Regiment",
        hq: 2190,
        battalions: &[2010, 2011],
    },
];

/// The existing sandbox's sources and unchanged Basic Supply v1 rules.
/// The separate function gives scenario save/restore a stable environment binding.
#[must_use]
pub fn battle_group_supply_demo_config() -> SupplyConfig {
    crate::northern_italy_supply_config()
}

/// Construct eighteen physical units with no opening orders, groups or commander.
///
/// The host keeps its three organic Battalions; the two labelled donors expose
/// individual loans from distinct parents. A hostile two-cell ring encloses the
/// friendly pocket. Two authored twelve-point initial endowments make ordinary
/// connection/refill and isolation/depletion visible within the first six cycles.
/// These values are assigned only during fresh construction, before any tick.
/// The caller may bind canonical rivers before publishing the fresh session.
pub fn build_battle_group_supply_demo(map: MicroHexMap) -> Result<GameState, String> {
    let mut state = GameState::new(map);
    let coordinates = state
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    for coordinate in coordinates {
        let faction = if coordinate.q() > 0
            || coordinate.distance_to(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED_POSITION) == 2
        {
            FactionId::SideB
        } else {
            FactionId::SideA
        };
        state
            .set_control(coordinate, TerritorialControl::Controlled(faction))
            .map_err(|error| format!("battle group supply demo control: {error:?}"))?;
    }
    for unit in &UNITS {
        state
            .insert_unit(Unit::new_with_role(
                UnitId::new(unit.id),
                unit_faction(unit.id),
                unit.label,
                unit.position,
                MovementProfile::ProvisionalGround,
                unit.role,
            ))
            .map_err(|error| format!("battle group supply demo unit {}: {error}", unit.id))?;
    }
    let mut formations = Vec::new();
    for (slot, regiment) in REGIMENTS.iter().enumerate() {
        let faction = unit_faction(regiment.hq);
        let id = FormationId::new(regiment.id);
        formations.push(
            FormationRecord::new(
                id,
                FormationKind::Regiment,
                faction,
                regiment.label,
                None,
                slot as u16,
                None,
                Some(UnitId::new(regiment.hq)),
                true,
            )
            .with_capabilities(FormationCapabilities::INDEPENDENTLY_COMMANDABLE),
        );
        for (battalion_slot, &unit) in regiment.battalions.iter().enumerate() {
            let physical = state
                .unit(UnitId::new(unit))
                .ok_or_else(|| format!("battle group supply demo missing Battalion {unit}"))?;
            formations.push(FormationRecord::new(
                FormationId::new(10_000 + unit),
                FormationKind::BattalionFormation,
                faction,
                physical.technical_label(),
                Some(id),
                battalion_slot as u16,
                Some(physical.id()),
                None,
                true,
            ));
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| format!("battle group supply demo OOB: {error}"))?;
    state.enable_supply(battle_group_supply_demo_config())?;
    // A fresh scenario endowment is not a transfer or a runtime refill. No API
    // for changing an existing session's stock is introduced by this authoring.
    for id in [
        BATTLE_GROUP_SUPPLY_DEMO_CONNECTED,
        BATTLE_GROUP_SUPPLY_DEMO_ISOLATED,
    ] {
        let stock = state
            .supply
            .stocks
            .get_mut(&id)
            .ok_or_else(|| format!("battle group supply demo has no initial stock for {id}"))?;
        stock.stock = 12;
    }
    Ok(state)
}

const fn unit_faction(id: u32) -> FactionId {
    if id >= 2000 {
        FactionId::SideB
    } else {
        FactionId::SideA
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BattleGroupAction, BattleGroupCommandResult, BattleGroupRequest, CommandResult,
        GameCommand, SimTick, SupplyAccessReason,
    };
    use ech_core::{Elevation, MicroHexTile, TerrainClass};

    fn map() -> MicroHexMap {
        let mut map = MicroHexMap::new();
        for coordinate in MicroHexCoord::new(0, 0).checked_within_radius(16).unwrap() {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        map
    }

    fn stock_total(state: &GameState) -> u64 {
        state
            .units()
            .map(|unit| u64::from(state.unit_supply_status(unit.id()).unwrap().stock))
            .sum()
    }

    #[test]
    fn battle_group_supply_demo_starts_fresh_with_bounded_named_physical_rosters() {
        let state = build_battle_group_supply_demo(map()).unwrap();
        assert_eq!(state, build_battle_group_supply_demo(map()).unwrap());
        assert_eq!(state.clock().elapsed(), SimTick::ZERO);
        assert_eq!(state.units().count(), 18);
        for unit in state.units() {
            assert_eq!(
                state.control_at(unit.position()),
                Some(TerritorialControl::Controlled(unit.faction()))
            );
        }
        assert_eq!(state.front_line_orders().count(), 0);
        assert!(state.battle_groups().next().is_none());
        assert!(state.oob().definition().operational_assignments.is_empty());
        assert_eq!(
            state.effective_operational_manoeuvre_battalion_ids(BATTLE_GROUP_SUPPLY_DEMO_HOST),
            [1010, 1011, 1012].map(UnitId::new)
        );
        for regiment in [112, 130, 140] {
            assert_eq!(
                state
                    .formation_supply_summary(FormationId::new(regiment))
                    .unwrap()
                    .units,
                4
            );
        }
        for id in [
            BATTLE_GROUP_SUPPLY_DEMO_CONNECTED,
            BATTLE_GROUP_SUPPLY_DEMO_ISOLATED,
        ] {
            let supply = state.unit_supply_status(id).unwrap();
            assert_eq!(
                (supply.stock, supply.capacity, supply.last_refill),
                (12, 120, 0)
            );
            assert_eq!(supply.reason, SupplyAccessReason::Pending);
        }
    }

    #[test]
    fn battle_group_supply_demo_normal_cycles_refill_connected_and_deplete_isolated() {
        let mut state = build_battle_group_supply_demo(map()).unwrap();
        let initial_stock = stock_total(&state);
        let initial_positions = state
            .units()
            .map(|unit| (unit.id(), unit.position()))
            .collect::<Vec<_>>();
        state.reset_supply_work_diagnostics();
        state.advance_ticks(4);
        let connected = state
            .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_CONNECTED)
            .unwrap();
        let isolated = state
            .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED)
            .unwrap();
        assert_eq!(connected.reason, SupplyAccessReason::Connected);
        assert_eq!((connected.stock, connected.last_refill), (18, 8));
        assert_eq!(isolated.reason, SupplyAccessReason::NoConnection);
        assert_eq!((isolated.stock, isolated.last_refill), (10, 0));
        state.advance_ticks(20);
        assert_eq!(
            state
                .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED)
                .unwrap()
                .stock,
            0
        );
        assert_eq!(
            state
                .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_CONNECTED)
                .unwrap()
                .stock,
            48
        );
        assert_eq!(
            state
                .units()
                .map(|unit| (unit.id(), unit.position()))
                .collect::<Vec<_>>(),
            initial_positions
        );
        let work = state.supply_work_diagnostics();
        assert_eq!(
            initial_stock + work.delivered,
            stock_total(&state) + work.consumed
        );
        assert!(work.delivered <= 6 * 192);
        assert_eq!(state.validate_battle_groups(), Ok(()));
    }

    #[test]
    fn battle_group_supply_demo_two_parent_loans_and_expiry_preserve_stock_and_return() {
        let mut grouped = build_battle_group_supply_demo(map()).unwrap();
        let mut plain = grouped.clone();
        let original_units = grouped.units().cloned().collect::<Vec<_>>();
        let original_supply = grouped.supply_state().clone();
        let request = BattleGroupRequest {
            issuing_faction: FactionId::SideA,
            action: BattleGroupAction::Create {
                host: BATTLE_GROUP_SUPPLY_DEMO_HOST,
                name: "Demo Birch".into(),
                loan_units: [1020, 1040].map(UnitId::new).into(),
                duration_ticks: Some(8),
            },
        };
        let preview = grouped.preview_battle_group(&request).unwrap();
        assert!(preview.required_handoffs.is_empty());
        let CommandResult::BattleGroup(BattleGroupCommandResult::Created { group_id }) = grouped
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ApplyBattleGroup {
                    preview: Box::new(preview),
                    approved_handoffs: Vec::new(),
                },
            )
            .unwrap()
        else {
            panic!("fresh demo must admit the labelled loans");
        };
        assert_eq!(grouped.units().cloned().collect::<Vec<_>>(), original_units);
        assert_eq!(grouped.supply_state(), &original_supply);
        assert_eq!(
            grouped
                .battle_group(group_id)
                .unwrap()
                .loans
                .iter()
                .map(|loan| loan.source_parent)
                .collect::<Vec<_>>(),
            [FormationId::new(130), FormationId::new(140)]
        );
        assert_eq!(
            grouped
                .formation_supply_summary(BATTLE_GROUP_SUPPLY_DEMO_HOST)
                .unwrap()
                .units,
            6
        );
        assert_eq!(
            grouped.effective_operational_manoeuvre_battalion_ids(BATTLE_GROUP_SUPPLY_DEMO_HOST),
            [1010, 1011, 1012, 1020, 1040].map(UnitId::new)
        );
        // Read-only interaction while paused cannot advance the expiry deadline.
        for _ in 0..10 {
            assert_eq!(
                grouped.battle_group(group_id).unwrap().expires_at,
                Some(SimTick::new(8))
            );
        }
        grouped.advance_ticks(7);
        plain.advance_ticks(7);
        assert!(grouped.battle_group(group_id).is_some());
        assert_eq!(grouped.supply_state(), plain.supply_state());
        grouped.advance_ticks(1);
        plain.advance_ticks(1);
        assert!(grouped.battle_group(group_id).is_none());
        assert_eq!(grouped.supply_state(), plain.supply_state());
        assert_eq!(
            grouped.effective_operational_manoeuvre_battalion_ids(BATTLE_GROUP_SUPPLY_DEMO_HOST),
            [1010, 1011, 1012].map(UnitId::new)
        );
        for (parent, member) in [(130, 1020), (140, 1040)] {
            assert!(
                grouped
                    .effective_operational_manoeuvre_battalion_ids(FormationId::new(parent))
                    .contains(&UnitId::new(member))
            );
        }
        assert_eq!(grouped.validate_battle_groups(), Ok(()));
    }

    #[test]
    fn battle_group_supply_demo_rejects_a_map_without_its_authored_cells() {
        assert!(build_battle_group_supply_demo(MicroHexMap::new()).is_err());
    }

    #[test]
    fn battle_group_supply_demo_empty_pocket_unit_can_return_and_refill_by_ordinary_command() {
        let mut state = build_battle_group_supply_demo(map()).unwrap();
        state.advance_ticks(24);
        assert_eq!(
            state
                .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED)
                .unwrap()
                .stock,
            0
        );
        let destination = MicroHexCoord::new(-5, 1);
        state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::IssueAdvanceTo {
                    unit_id: BATTLE_GROUP_SUPPLY_DEMO_ISOLATED,
                    destination,
                    append: false,
                },
            )
            .unwrap();
        state.advance_ticks(96);
        assert_eq!(
            state
                .unit(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED)
                .unwrap()
                .position(),
            destination
        );
        let recovered = state
            .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED)
            .unwrap();
        assert_eq!(recovered.reason, SupplyAccessReason::Connected);
        assert!(recovered.stock > 30);
        assert!(recovered.last_refill > 0);
        assert_eq!(recovered.attack_basis_points, 10_000);
        state.validate_movement_order_index().unwrap();
    }

    #[test]
    #[ignore = "requires existing Northern Italy V3 assets; run explicitly with --ignored"]
    fn battle_group_supply_demo_existing_v3_package_has_real_connected_and_isolated_consumers() {
        let path = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let imported = ech_core::imported_map::ImportedMap::load(&path).unwrap();
        assert_eq!(imported.metadata["candidate"]["scenario_version"], 3);
        let mut state = build_battle_group_supply_demo(imported.map.clone()).unwrap();
        state
            .set_river_crossings(
                crate::RiverCrossings::from_imported(
                    &imported.rivers,
                    &imported.map,
                    crate::RiverCrossingRules::v1(),
                )
                .unwrap(),
            )
            .unwrap();
        state.advance_ticks(24);
        let connected = state
            .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_CONNECTED)
            .unwrap();
        let isolated = state
            .unit_supply_status(BATTLE_GROUP_SUPPLY_DEMO_ISOLATED)
            .unwrap();
        assert_eq!(
            (connected.reason, connected.stock),
            (SupplyAccessReason::Connected, 48)
        );
        assert_eq!(
            (isolated.reason, isolated.stock, isolated.last_refill),
            (SupplyAccessReason::NoConnection, 0, 0)
        );
        assert_eq!(state.units().count(), 18);
    }
}
