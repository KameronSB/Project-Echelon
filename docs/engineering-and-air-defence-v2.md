# Project Echelon · Combat engineering and air defence

## Use a combat engineer

Assign the engineer to the same operational command as the Battalion it will help. Use the command transfer or temporary loan controls. Moving a unit does not change its reporting link. After moving the engineer manually, let it deploy and use **Resume plan** to release the manual hold.

* For a crossing, put the engineer and the marching Battalion in the same hex. Order the Battalion across a known river side. Leave the engineer in place.
* For defence, position the engineer one hex behind a friendly position. Leave the defending Battalion on controlled ground. Check that the team has no eligible recipient in its own cell. The next eligible defensive combat pulse can benefit.

An engineer first selects the lowest eligible Battalion ID in its own stack. If the stack has no eligible recipient, it selects the lowest eligible ID across the six neighbouring stacks. Other specialists, artillery and physical HQs cannot receive this assistance. The current operational reporting link applies to the actual recipient. Losing it through reassignment or expiry ends eligibility for future duties. A team can therefore be in range without being available for a particular unit.

The simulation uses the same support readiness record for both duties. Moving, strategic transport, recovery, direct engagement, manual protection and conflicting duties can prevent assistance. If several engineers qualify, the highest current engineering rating wins and the lowest stable ID breaks ties. Only the winning team spends a duty. The team then recovers for three ticks. Neither a preview nor an inspector spends a duty.

## Crossing times

The [V1 crossing rules](river-crossing-mechanics-v1.md) supply the original delay on the validated shared side. The maximum relief is 50% of that delay. Multiply by the engineer's available rating divided by 100 and round the saving down to whole ticks. At full readiness the table gives the following results.

| River class | Ordinary delay | Assisted delay | Ticks saved |
| --- | ---: | ---: | ---: |
| 1 | 3 | 2 | 1 |
| 2 | 6 | 3 | 3 |
| 3 | 12 | 6 | 6 |

Infantry entering level plains over a class 3 side takes 12 ticks with full assistance or 18 ticks without it, before contact friction. Terrain, slope, contact, entry checks, capacity and the combat crossing penalty are unchanged. Absent or unresolved sides have no crossing delay to reduce. Engineers cannot open impassable terrain.

Individual route searches price assistance only from the recipient's actual location. A later edge can receive help if the conditions hold when it starts. Strategic transport, formation relocation and fixed mixed columns retain their unassisted crossing costs. Shared route fields ignore individual discounts. The movement executor commits the price once when it starts an edge. Subsequent changes to membership, readiness or occupancy leave the saved countdown intact. A fresh cost query shows what starting now would cost. Read the remaining countdown to check an existing journey.

## Prepared positions

The game has defensive deployment and physical positions. Combat Support V2 applies field preparation to a stationary active defender on friendly ground with an adjacent available engineer. A team committed to direct combat cannot also help from the rear. The estimator and combat pulse add up to four defence points once to the defender total, scaled by the available rating divided by 100 and rounded down. The ordinary simultaneous loss calculation uses this total. A zero effect costs no duty.

These provisional values are simulation tuning in [engineering.rs](../crates/ech_sim/src/state/engineering.rs). Preparation is local to the exchange. It creates no entrenchment level, new order, bridge, construction project or infrastructure repair.

## Air-defence readiness

Light and heavy anti-air Battalions use ordinary movement, strategic redeployment, personnel, supply, equipment losses and direct ground combat. Their capability ratings remain available for a future air system.

| Battalion | Authorised guns | Full rating | Plains / hills / mountains ticks | Supply demand | Deployment ticks |
| --- | ---: | ---: | --- | ---: | ---: |
| Light anti-air | 57 | 60 | 6 / 10 / 18 | 150% | 3 |
| Heavy anti-air | 24 | 100 | 9 / 15 / 28 | 200% | 6 |

`GameState::air_defence_status(UnitId)` returns the rated and currently available values alongside the physical support record. A unit without an air-defence capability returns `None`. Repeated reads do not spend stock or schedule work. There are no aircraft, air battles, air-defence ranges or interception outcomes. The rating grants no additional ground bonus.

Future designs can use the [immutable Battalion capabilities](../crates/ech_sim/src/battalion.rs) for establishment values and query live readiness by physical ID. Creating a formation or changing its reporting links must preserve the original equipment and personnel account. A future air mission will need explicit admission, duty ownership, resource debits and persisted continuation before it can affect play.

## Reproduce the simulation checks

Run these commands in the integrated workspace. The final command needs the installed Northern Italy V3 assets. Set `ECH_V3_ASSET_DIR` to their directory if it is outside the worktree.

```powershell
cargo test -p ech_sim --lib engineering -- --test-threads=2 --nocapture
cargo test -p ech_sim --lib -- engineering rivers movement formation_routing redeployment combat_support fire_support artillery --test-threads=2
cargo test -p ech_sim --lib -- engineering rivers movement formation_routing redeployment combat_support fire_support artillery --ignored --test-threads=1
```

The [engineering tests](../crates/ech_sim/src/state/engineering/tests.rs) cover both factions, competitive claims on one team, effective command and loan expiry, supply, equipment loss, strategic movement and the absence of air missions. They compare the observed defence bonus with the actual combat report and check saved movement tick by tick through arrival.
