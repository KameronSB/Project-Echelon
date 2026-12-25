//! Finite national industry, scheduled shortages and fully funded issue waves.
//! Use ordinary commands after installing the scenario's national endowments.
use super::strategic::Case;
use ech_core::MicroHexCoord;
use ech_sim::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SIDES: [FactionId; 2] = [FactionId::SideA, FactionId::SideB];

/// Adjacent 3 x 9 lanes fill two supply regions. At 2,000 Divisions every
/// Battalion still fits in a single legal 256-cost field on its own side.
pub(super) fn centre(pair: i32, sign: i32) -> (i32, i32) {
    (sign * (2 + 3 * (pair % 32)), (pair / 32) * 9)
}

pub(super) fn install(state: &mut GameState, case: Case, divisions: u32) -> Result<(), String> {
    let mut setup = EquipmentSetup::default();
    let mut countries = CountrySetup {
        version: 1,
        personnel: false,
        national_supply: true,
        countries: vec![],
        side_defaults: vec![],
        unit_owners: vec![],
        source_owners: vec![],
    };
    let mut templates = Vec::new();
    let mut sources = Vec::new();
    for faction in SIDES {
        let id = CountryId::legacy(faction);
        let source = SupplySourceId::new(id.value());
        let sign = if faction == FactionId::SideA { -1 } else { 1 };
        let location = if case.stationary() {
            let pairs = divisions as i32 / 2;
            let (q, r) = centre((pairs / 64 * 32 + 15).min(pairs - 1), sign);
            MicroHexCoord::new(q, r)
        } else {
            state
                .units()
                .find(|u| u.faction() == faction)
                .ok_or("missing side")?
                .position()
        };
        sources.push(SupplySource {
            id: source,
            faction,
            location,
            output_per_cycle: 100_000,
            range_cost: 256,
        });
        let label = faction.technical_label().to_string();
        templates.push(CountryTemplate {
            id,
            name: format!("Country {label}"),
            short_label: label,
        });
        countries.countries.push(ScenarioCountry {
            id,
            faction,
            personnel: PersonnelPools::default(),
            automatic_conversion: false,
            national_supply: 10_000_000,
            civilian_factories: 0,
            military_factories: 4,
        });
        countries.side_defaults.push((faction, id));
        countries.source_owners.push((source, id));
        setup
            .steel
            .push((id, if case == Case::Shortage { 9 } else { 96 }));
    }
    let mut supply = SupplyConfig::v1(sources);
    supply.field_node_budget = 65_536;
    // Mixed movement and combat lanes are isolated. Units outside the first
    // pair can sustain the exercise on their own opening rations.
    supply.battalion_capacity = 4_096;
    supply.headquarters_capacity = 1_024;
    state.enable_supply(supply)?;
    state.install_countries(&templates, &countries)?;

    if case.stationary() {
        let mut funded = BTreeMap::new();
        for unit in state.units() {
            let (family, quantity) = unit
                .battalion_type()
                .and_then(|kind| kind.equipment_establishment().next())
                .unwrap_or((EquipmentFamily::Headquarters, 1));
            let missing = if case == Case::Burst {
                1
            } else {
                quantity.min(12)
            };
            setup.shortages.push((unit.id(), family, missing, 0));
            if case == Case::Burst {
                let country = state
                    .unit_country(unit.id())
                    .ok_or("missing equipment owner")?;
                *funded.entry((country, family)).or_insert(0_u64) += u64::from(missing);
            }
        }
        setup.stock.extend(
            funded
                .into_iter()
                .map(|((owner, family), count)| (owner, family, count)),
        );
    }
    state.enable_equipment(&setup)?;
    for issuing_faction in SIDES {
        let actor = CountryId::legacy(issuing_faction);
        let submit = |state: &mut GameState, command: GameCommand| {
            state
                .apply_country_command(actor, &command)
                .map_err(|e| format!("{e:?}"))
        };
        let result = submit(
            state,
            GameCommand::SetSupplyFactories {
                issuing_faction,
                assigned: 1,
            },
        )?;
        if !matches!(
            result,
            CommandResult::SupplyFactories(AllocationResult::Applied(1))
        ) {
            return Err(format!("supply reassignment failed: {result:?}"));
        }
        for (family, factories, priority) in [
            (EquipmentFamily::InfantryEquipment, 2, 8),
            (EquipmentFamily::LightArtillery, 1, 4),
        ] {
            let result = submit(
                state,
                GameCommand::EquipmentProduction {
                    issuing_faction,
                    order: ProductionOrder::Create {
                        model: family.model(),
                        factories,
                        priority,
                    },
                },
            )?;
            if !matches!(
                result,
                CommandResult::EquipmentProduction(ProductionResult::Applied(_))
            ) {
                return Err(format!("line admission failed: {result:?}"));
            }
        }
    }
    state.validate_equipment()
}

/// Inspect after the measured loop. No inventory traversal contributes to
/// timings, allocation counts or the decisions exercised by the benchmark.
pub(super) fn audit(state: &GameState, case: Case) -> Result<Value, String> {
    if !state.equipment_enabled() {
        return Ok(Value::Null);
    }
    state.validate_equipment()?;
    let mut articles = BTreeMap::new();
    for unit in state.units() {
        let owner = state.unit_country(unit.id()).ok_or("missing owner")?;
        for (family, q) in state.unit_equipment_inventory(unit.id()) {
            if q.operational > q.held || q.held > q.authorised {
                return Err(format!("invalid quantity {:?} {family:?}", unit.id()));
            }
            let (held, operational) = articles.entry((owner, family)).or_insert((0_u64, 0_u64));
            *held += u64::from(q.held);
            *operational += u64::from(q.operational);
        }
    }
    let mut nations = Vec::new();
    for side in SIDES {
        let owner = CountryId::legacy(side);
        let mut produced = 0;
        let mut missing = 0;
        let mut lost = 0;
        for family in EquipmentFamily::ALL {
            let t = state.equipment_totals(owner, family);
            if t.initial + t.produced != t.held + t.stockpile + t.lost
                || (t.held, t.operational) != articles.remove(&(owner, family)).unwrap_or_default()
            {
                return Err(format!("conservation failed {side:?} {family:?}: {t:?}"));
            }
            produced += t.produced;
            missing += t.missing();
            lost += t.lost;
        }
        let industry = state
            .equipment_production(owner)
            .ok_or("missing industry")?;
        let report = state.production_report(owner).ok_or("missing output")?;
        if produced == 0
            || industry.consumed_steel == 0
            || report.unassigned() != 0
            || report.equipment_assigned != 3
            || report.assigned != 1
            || (case == Case::Burst && missing != 0)
            || (case == Case::Shortage && missing == 0)
        {
            return Err(format!(
                "invalid {case:?} outcome for {side:?}: {report:?}, {missing} missing, {produced} produced"
            ));
        }
        nations.push(json!({"owner":owner.value(), "produced":produced, "missing":missing,
            "lost":lost, "steel_consumed":industry.consumed_steel, "steel_remaining":industry.steel}));
    }
    let work = state.equipment_allocation_work();
    let supply = state.supply_work_diagnostics();
    if work.reviews != state.clock().elapsed().value() / 4
        || (case.stationary() && work.items == 0)
        || (case == Case::Burst
            && (work.items != state.units().len() as u64 || work.visited != work.items))
        || (case == Case::Mixed && work.visited != 0)
        || (case == Case::Mixed && supply.obstruction_cells_checked > state.units().len() as u64)
        || (case == Case::Shortage && work.visited > work.reviews * state.units().len() as u64)
        || supply.budget_limited_sources != 0
    {
        return Err(format!(
            "invalid allocation work {work:?}, supply {supply:?}"
        ));
    }
    Ok(
        json!({"nations":nations,"reviews":work.reviews,"visited":work.visited,
        "recipients":work.units_supplied,"issued":work.items,
        "supply_visits":supply.cycle_unit_visits,"supply_rebuilds":supply.field_rebuilds,
        "obstruction_cells_checked":supply.obstruction_cells_checked,
        "supply_nodes":supply.visited_nodes,"supply_delivered":supply.delivered}),
    )
}
