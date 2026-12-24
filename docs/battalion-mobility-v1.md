# Project Echelon Battalion movement and reconnaissance V1

## Moving a mixed command

Select one Battalion to use its own [terrain costs](battalion-capabilities-v1.md).
Send several together on a friendly march, reviewed relocation or strategic
redeployment to use the slowest terrain entry time among the recipients.
The physical HQ contributes its normal foot pace. Infantry and light armour
therefore take six ticks per plains edge, ten on hills and 24 in mountains
before ascent, river and contact delays. Assembly destinations, starting
points, congestion and crossings can still separate arrivals.

Each mixed waypoint retains its own three terrain costs. A queued order,
loan expiry or later change in reporting authority leaves the current leg
intact. Replacing an order for one member restores that member's independent
pace. Direct attacks and ongoing combat approaches still use individual
mobility. The [transport rules](strategic-redeployment-v1.md) apply their
speed multiplier after the terrain and ascent calculation. Contact cancels
the speedup and rivers always charge their full surcharge.

The shared assembly search prices directed edges at the column pace.
Compatible stack costs and faction share the same approach field even when
the roster contains all six Battalion types. A partially accepted deployment
can retain a route chosen for the proposed group. Execution prices only
the admitted group. There is no per-tick roster walk to keep the pace.

## Reading a screen

Place a ready reconnaissance Battalion at or within one hex of its Corps'
primary friendly edge. A stationary manual hold can observe while staying
under player control. Moving, engaged, reserve and unready scouts contribute
no screen. Other assignments, secondary pockets and pending handoffs remain
excluded. For a new offensive reserve vacancy, equally ready candidates
favour keeping scouts forward and using a mobile response on the local
terrain. Existing commitments and player overrides retain priority.

Open **Inspect → Operations → Force assessment**. Cavalry can sample hostile
ground within three hexes of its physical position. Motorised and armoured
car reconnaissance reach four. Up to eight distinct positions per sector
share one observation footprint. Overlaps count once, with original contact
cells retaining their sector. The report includes added cells in its total.

[Operational AI V3.1](operational-ai-v31.md) has exact local defender
evidence. Reconnaissance confidence means a complete sample covering
additional ground. A stronger opposing estimate can make an offensive
less attractive. Missing or partial information stays unknown or partial.
The same faction-aware estimator supplies defence without revealing enemy
orders, attack potential or private reserves. Screens create no additional
attack targets. Command reviews read current evidence. The inspector reads
the retained report and can lag a physical move.

## Focused verification

Run from the B worktree on Windows with the installed Northern Italy V3
package. The role tests use ordinary country orders on the mixed roster.
The five-edge plains comparison took 20 ticks by motorised infantry and
30 by infantry. The three-edge routes to the same mountain cell took 29
ticks by cavalry and 64 by armoured car. The reconnaissance opening at
tick 52 showed a tick 49 report with four extra cells among 32 sampled.

```powershell
$env:CARGO_BUILD_JOBS='2'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/sbr1/bbuild -p ech_sim --lib specialised -- --include-ignored --nocapture
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/sbr1/bbuild -p ech_sim --lib -- movement redeployment strength reserve relocation --test-threads=2
cargo +1.98.0 clippy --offline --target-dir E:/Project-Echelon/target/sbr1/bbuild -p ech_sim --lib --tests -- -D warnings
cargo +1.98.0 fmt --all -- --check
rustfmt +1.98.0 --edition 2024 --check crates/ech_sim/src/state/offensive_reserve_tests.rs
```
