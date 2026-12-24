use super::*;
use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};

#[test]
#[ignore = "requires installed Northern Italy V3 terrain"]
fn specialised_recon_review_uses_installed_italy_and_real_deployment_orders() {
    let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
        || {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../map-generation/output/northern-italy-v3")
        },
        std::path::PathBuf::from,
    );
    let data = ech_core::imported_map::ImportedMap::load(&dir).unwrap();
    let rivers = crate::RiverCrossings::from_imported(
        &data.rivers,
        &data.map,
        crate::RiverCrossingRules::v1(),
    )
    .unwrap();
    let mut game = crate::build_mixed_northern_italy_free_play(data.map, rivers).unwrap();
    game.prepare_role_review(crate::RoleReview::Recon).unwrap();
    let army = FormationId::new(20049);
    let report = game.strength_report(army).unwrap();
    assert_eq!(
        report.enemy.confidence(),
        StrengthConfidence::Reconnaissance
    );
    assert!(report.enemy.recon_cells > 0);
    assert_eq!(
        report.enemy.recon_cells,
        report
            .sectors
            .iter()
            .map(|s| s.enemy.recon_cells)
            .sum::<usize>()
    );
    assert!(report.enemy.reserve.is_none() && !report.enemy.attack_observed);
    println!("{army:?} t{} {:?}", report.observed_at, report.enemy);
}

fn army_fixture() -> (GameState, FormationId) {
    let mut map = MicroHexMap::new();
    for q in -10..=10 {
        for r in -10..=10 {
            map.insert(MicroHexTile::new(
                MicroHexCoord::new(q, r),
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
    }
    let mut game = crate::build_provisional_scenario(map).unwrap();
    for q in -10..=10 {
        for r in -10..=10 {
            game.set_control(
                MicroHexCoord::new(q, r),
                TerritorialControl::Controlled(if q <= 0 {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            )
            .unwrap();
        }
    }
    let result = game.apply_command(&GameCommand::FormArmy {
        issuing_faction: FactionId::SideA,
        subordinate_formations: [110, 130, 140, 112, 115].map(FormationId::new).to_vec(),
    });
    let CommandResult::ArmyFormation(crate::ArmyFormationResult::Created { army, .. }) = result
    else {
        panic!("{result:?}");
    };
    (game, army)
}

fn open_front(game: &mut GameState, army: FormationId) -> FrontLineOrderId {
    let edges = (-6..=0)
        .flat_map(|r| {
            let friendly = MicroHexCoord::new(0, r);
            [
                FrontLineEdge::new(
                    friendly,
                    MicroHexCoord::new(1, r - 1),
                    HexDirection::NorthEast,
                ),
                FrontLineEdge::new(friendly, MicroHexCoord::new(1, r), HexDirection::East),
            ]
        })
        .collect();
    let result = game.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
        issuing_faction: FactionId::SideA,
        commanding_formation: army,
        edges,
    });
    let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) = result
    else {
        panic!("{result:?}");
    };
    order_id
}

#[test]
fn specialised_recon_extends_only_live_local_evidence_and_never_creates_targets() {
    let (mut game, army) = army_fixture();
    open_front(&mut game, army);
    game.advance_ticks(96);
    let (base, cells, work) = game.strength_observation(army).unwrap();
    let (mut screened, scout, extra) = game
        .player_order_units(army)
        .into_iter()
        .find_map(|id| {
            let unit = game.unit(id)?;
            if unit.role() != UnitRole::Battalion {
                return None;
            }
            let mut trial = game.clone();
            trial.units.insert(
                id,
                Unit::new_battalion(
                    id,
                    unit.faction(),
                    "Screen",
                    unit.position(),
                    crate::BattalionType::MotorisedRecon,
                ),
            );
            let (_, expanded, _) = trial.strength_observation(army)?;
            let extra = expanded
                .difference(&cells)
                .copied()
                .find(|&cell| trial.occupants_at(cell).is_empty())?;
            Some((trial, id, extra))
        })
        .expect("contact has an eligible forward Battalion");
    let (observed, _, extended_work) = screened.strength_observation(army).unwrap();
    assert_eq!(
        observed.enemy.confidence(),
        StrengthConfidence::Reconnaissance
    );
    assert_eq!(
        extended_work.cells_read,
        work.cells_read + observed.enemy.recon_cells as u64
    );
    assert!(observed.enemy.recon_cells <= 61);
    assert!(extra.distance_to(screened.unit(scout).unwrap().position()) <= 4);
    let defender = Unit::new_battalion(
        UnitId::new(90_001),
        FactionId::SideB,
        "Distant defence",
        extra,
        crate::BattalionType::LightArmour,
    );
    game.insert_unit(defender.clone()).unwrap();
    screened.insert_unit(defender).unwrap();
    assert_eq!(game.assess_strength(army).unwrap().enemy, base.enemy);
    let after = screened.assess_strength(army).unwrap();
    let expected = screened.estimate_enemy_strength(FactionId::SideA, extra);
    assert!(expected.defence_power > 0);
    assert_eq!(
        after.enemy.deployed.unwrap().minimum.defence,
        observed.enemy.deployed.unwrap().minimum.defence + u64::from(expected.defence_power)
    );
    assert_eq!(
        after.enemy.deployed.unwrap().minimum.defence,
        after
            .sectors
            .iter()
            .map(|sector| sector.enemy.deployed.unwrap().minimum.defence)
            .sum::<u64>()
    );
    assert!(after.opportunity(extra).is_none());
    assert!(!after.enemy.attack_observed && after.enemy.reserve.is_none());
    screened
        .units
        .get_mut(&scout)
        .unwrap()
        .apply_combat_losses(74, 0);
    assert_eq!(screened.assess_strength(army).unwrap().enemy, base.enemy);
}

#[test]
fn strength_delegated_enemy_overlap_is_counted_once() {
    let (mut game, army) = army_fixture();
    let source = open_front(&mut game, army);
    let before = game.assess_strength(army).unwrap();
    assert!(before.coverage.resolved);
    assert_eq!(before.sectors.len(), 2);
    let delegation = game.army_delegation(source).unwrap();
    let cells = |index| {
        let child = delegation.scope_order[index];
        delegation.scopes[&child]
            .iter()
            .flat_map(|edge| defensive::local_cells(edge.opposing(), CONTACT_RADIUS))
            .collect::<BTreeSet<_>>()
    };
    let cell = cells(0)
        .intersection(&cells(1))
        .copied()
        .find(|&cell| {
            game.control_at(cell) == Some(TerritorialControl::Controlled(FactionId::SideB))
                && game.occupants_at(cell).is_empty()
        })
        .unwrap();
    let enemy = Unit::new(
        UnitId::new(90_000),
        FactionId::SideB,
        "Observed infantry",
        cell,
        MovementProfile::ProvisionalGround,
    );
    let expected = u64::from(enemy.combat_profile().defence());
    game.insert_unit(enemy).unwrap();
    let after = game.assess_strength(army).unwrap();
    let total = after.enemy.deployed.unwrap().minimum.defence;
    assert_eq!(
        total,
        before.enemy.deployed.unwrap().minimum.defence + expected
    );
    assert_eq!(
        total,
        after
            .sectors
            .iter()
            .map(|sector| { sector.enemy.deployed.unwrap().minimum.defence })
            .sum::<u64>()
    );
    assert_eq!(after.enemy.reserve, None);
    assert_eq!(after.enemy.confidence(), StrengthConfidence::Local);
    assert!(!after.enemy.attack_observed);
}

#[test]
fn strength_unknown_without_own_scope_and_cache_is_passive() {
    let (mut game, army) = army_fixture();
    let fresh = game.assess_strength(army).unwrap();
    assert_eq!(fresh.friendly.ready_bp, Some(10_000));
    assert_eq!(fresh.friendly.nominal, fresh.friendly.effective);
    assert_eq!(fresh.friendly.available, fresh.friendly.ready);
    assert_eq!(fresh.friendly.deployed_ready, StrengthPower::default());
    assert_eq!(fresh.enemy.confidence(), StrengthConfidence::Unknown);
    assert!(fresh.attack_ratio_bp().is_none());
    assert!(!fresh.coverage.resolved);

    let before = game.clone();
    game.refresh_strength();
    let work = game.strength_work();
    assert!(work.assessments <= ASSESSMENTS_PER_TICK as u64);
    assert_eq!(game, before);
    assert_eq!(game.strength_report(army), Some(&fresh));
    for _ in 0..20 {
        assert_eq!(game.strength_report(army), Some(&fresh));
        assert_eq!(game.strength_work(), work);
    }
    assert!(!fresh.is_stale_at(STRENGTH_STALE_TICKS - 1));
    assert!(fresh.is_stale_at(STRENGTH_STALE_TICKS));
}

#[test]
fn strength_pending_projection_cannot_reuse_opposing_power() {
    let (mut game, army) = army_fixture();
    let source = open_front(&mut game, army);
    game.refresh_strength();
    let old = game.strength_report(army).cloned().unwrap();
    let target = game
        .committed_frontage_topology(source)
        .unwrap()
        .primary_component()
        .unwrap()
        .edges[0]
        .opposing();
    game.set_control(target, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    let fresh = game.assess_strength(army).unwrap();
    assert!(old.coverage.resolved);
    assert!(!fresh.coverage.resolved);
    assert_eq!(fresh.enemy.deployed, None);
    assert!(fresh.attack_ratio_bp().is_none());
    assert_eq!(game.strength_report(army), Some(&old));
}

#[test]
fn strength_observed_empty_contact_is_known_zero() {
    let (mut game, army) = army_fixture();
    let hostile: Vec<_> = game
        .units()
        .filter(|unit| unit.faction() == FactionId::SideB)
        .map(Unit::id)
        .collect();
    for id in hostile {
        game.defeat_unit(id);
    }
    open_front(&mut game, army);
    let report = game.assess_strength(army).unwrap();
    assert_eq!(report.enemy.confidence(), StrengthConfidence::Local);
    assert_eq!(
        report.enemy.deployed,
        Some(StrengthRange {
            minimum: StrengthPower::default(),
            maximum: Some(StrengthPower::default()),
        })
    );
    assert_eq!(report.enemy.reserve, None);
    assert!(report.attack_ratio_bp().is_none());
}

#[test]
fn strength_manual_queue_cannot_sustain_a_different_operation() {
    let (mut game, army) = army_fixture();
    let source = open_front(&mut game, army);
    game.advance_ticks(60);
    let baseline = game.assess_strength(army).unwrap();
    assert!(baseline.friendly.deployed_ready.defence > 0);
    let line = game.army_delegation(source).unwrap();
    let mut eligible = Vec::new();
    for child in line.children.values() {
        let order = game.front_line_order(*child).unwrap();
        eligible.extend(order.deployment().unit_ids().iter().copied());
    }
    let protected = eligible
        .into_iter()
        .find_map(|id| {
            let unit = game.unit(id)?;
            let destination = unit
                .position()
                .checked_neighbours()?
                .into_iter()
                .find(|&cell| {
                    game.control_at(cell) == Some(TerritorialControl::Controlled(FactionId::SideA))
                        && game.can_enter(id, cell)
                })?;
            let mut trial = game.clone();
            trial.apply_command(&GameCommand::IssueAdvanceTo {
                unit_id: id,
                destination,
                append: false,
            });
            let fresh = trial.assess_strength(army)?;
            let power = u64::from(game.aggregate_unit_combat_value(&[id], false));
            (trial.defensive_manual(id)
                && fresh.friendly.deployed_ready.defence + power
                    == baseline.friendly.deployed_ready.defence)
                .then_some((fresh, power))
        })
        .expect("a deployed Battalion can take an ordinary player move");
    assert_eq!(protected.0.friendly.ready, baseline.friendly.ready);
    assert_eq!(
        protected.0.friendly.deployed_ready.defence,
        baseline.friendly.deployed_ready.defence - protected.1
    );
}

#[test]
fn strength_reserve_command_power_is_owned_and_excluded_from_availability() {
    let (mut game, army) = army_fixture();
    let reserve = game
        .oob
        .current_children(army, game.clock.elapsed())
        .next()
        .unwrap()
        .id();
    let before = game.assess_strength(army).unwrap();
    let result = game.apply_command(&GameCommand::SetReserveFormation {
        issuing_faction: FactionId::SideA,
        owner: army,
        formation: reserve,
        designated: true,
    });
    assert_eq!(
        result,
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(reserve))
    );
    let staged = game.assess_strength(army).unwrap();
    assert_eq!(staged.reserve_commands, vec![reserve]);
    assert_eq!(staged.friendly.nominal, before.friendly.nominal);
    assert!(staged.friendly.reserve.defence > 0);
    assert_eq!(
        staged.friendly.available.defence + staged.friendly.reserve.defence,
        before.friendly.available.defence
    );
    let result = game.apply_command(&GameCommand::CommitReserveFormation {
        issuing_faction: FactionId::SideA,
        owner: army,
        formation: reserve,
    });
    assert_eq!(
        result,
        CommandResult::ReserveFormation(crate::ReserveFormationResult::Updated(reserve))
    );
    let deployed = game.assess_strength(army).unwrap();
    assert_eq!(deployed.friendly.usable_reserve, StrengthPower::default());
    assert_eq!(deployed.friendly.deployed_reserve, staged.friendly.reserve);
}

#[test]
fn strength_primary_does_not_borrow_a_nearby_secondary_cohort() {
    let (mut game, army) = army_fixture();
    open_front(&mut game, army);
    game.advance_ticks(60);
    let baseline = game.assess_strength(army).unwrap();
    let sector = baseline
        .sectors
        .iter()
        .find(|s| s.friendly.deployed_ready.defence > 0)
        .unwrap();
    // Isolate the responsibility input. Keep the physical locations, duty
    // indexes, player orders and combat attributes unchanged.
    let units = game.effective_operational_manoeuvre_battalion_ids(sector.formation);
    let topology = game.front_line_topologies.get_mut(&sector.source).unwrap();
    let secondary = crate::FrontComponentId::new(u64::MAX);
    assert_ne!(topology.primary, Some(secondary));
    for id in units {
        topology.responsibilities.insert(id, secondary);
    }
    let after = game.assess_strength(sector.formation).unwrap();
    assert_eq!(after.friendly.deployed_ready.defence, 0);
    assert_eq!(after.friendly.local_available.attack, 0);
    assert_eq!(after.friendly.nominal, sector.friendly.nominal);
}
