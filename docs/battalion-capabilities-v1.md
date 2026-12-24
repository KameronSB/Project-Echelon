# Project Echelon Battalion capabilities V1

Choose infantry to hold difficult ground. Motorised infantry covers open
ground faster, but entering mountains takes three more ticks. Cavalry is
the cheapest screen and crosses mountains fastest. Motorised scouts and
armoured cars screen farther. Cars have better protection and need more
supply. Light armour leads a well-supplied attack on plains. Its attack
falls from 20 to 7 in mountains before any river penalty.

## Provisional catalogue

The [typed catalogue](../crates/ech_sim/src/battalion.rs) sets the V1
rules at build time. Each unit refers to one shared immutable definition.
The personnel columns give regulars, NCOs and officers at establishment.
Defence shows the final value after the protection bonus.

| ID | Battalion | Personnel | Total | Attack | Base defence | Protection | Defence | Max organisation |
|---:|---|---|---:|---:|---:|---:|---:|---:|
| 0 | Infantry | 800 / 80 / 20 | 900 | 12 | 10 | 0% | 10 | 100 |
| 1 | Motorised infantry | 720 / 80 / 20 | 820 | 12 | 10 | 0% | 10 | 95 |
| 2 | Cavalry reconnaissance | 440 / 48 / 12 | 500 | 6 | 6 | 0% | 6 | 80 |
| 3 | Motorised reconnaissance | 342 / 46 / 12 | 400 | 5 | 4 | 0% | 4 | 75 |
| 4 | Armoured car reconnaissance | 294 / 44 / 12 | 350 | 8 | 6 | 34% | 8 | 85 |
| 5 | Light armour | 452 / 78 / 20 | 550 | 20 | 10 | 50% | 15 | 100 |

Terrain triples follow plains, hills and mountains. Movement shows entry
ticks before elevation and crossing costs. Supply triples show points per
cycle while stationary, moving and engaged under Basic Supply V1.

| Battalion | Movement | Attack retained (%) | Supply factor | Supply points | Screening radius (hexes) |
|---|---|---|---:|---|---:|
| Infantry | 6 / 9 / 15 | 100 / 100 / 100 | 100% | 2 / 4 / 8 | — |
| Motorised infantry | 4 / 8 / 18 | 100 / 90 / 75 | 150% | 3 / 6 / 12 | — |
| Cavalry reconnaissance | 5 / 7 / 12 | 100 / 100 / 100 | 50% | 1 / 2 / 4 | 3 |
| Motorised reconnaissance | 3 / 7 / 18 | 100 / 85 / 65 | 100% | 2 / 4 / 8 | 4 |
| Armoured car reconnaissance | 3 / 8 / 21 | 100 / 75 / 50 | 150% | 3 / 6 / 12 | 4 |
| Light armour | 4 / 10 / 24 | 100 / 65 / 35 | 200% | 4 / 8 / 16 | — |

## Existing rules and integration

The baseline at `ae2519e` distinguished a physical HQ from a manoeuvre
Battalion. Every Battalion had a 12/10 infantry combat profile, 100
Strength, 100 Organisation and the same ground movement costs. HQs keep
their separate command, staffing, supply and non-combat rules. The
Battalion subtype adds no new echelon, headquarters, stack cost or
authority. Attachments and returns move responsibility for the original
unit ID. They carry its personnel, losses and supply with it.

The [personnel system](personnel-command-usability-v1.md) already keeps
physical containers, three staffing categories, named appointments,
national pools, replacement credit and fractional casualty accounting.
The scenario sets each type before initial staffing. Custom legacy
infantry and HQ establishments still apply. A later insertion into a
staffed game starts empty. Countries deliver replacements from their
own finite pools under the previous combat and connection restrictions.

Each point of Strength lost consumes one hundredth of the authorised
headcount with fractional carry. A full armoured car unit losing two
points therefore loses seven people. Staffing scales power once, using
regular strength and the existing leadership factor. Personnel-disabled
games use the earlier Strength fraction. Account checks reconcile
survivors, reserves and recorded losses with each country's endowment.

Protection adds the integer part of base defence times the percentage
before staffing. The shared attack estimator and combat pulse use the
same active slots, per-attacker staffing and supply, target terrain
and river effects, then the same multi-axis bonus. Terrain and crossing
scales each round positive contributions up. A combat reserve contributes
once admitted to an active slot. Protection affects the existing loss
budget through defence. There is no additional casualty reduction.

Supply demand multiplies the scenario rate, rounds up and caps at the
existing million-point rationing limit. Engaged demand takes precedence
over movement. Stock, refill limits, production and distribution still
use the scenario's supply rules. For example, a light armour unit using
16 points in combat can refill only eight per cycle at the default cap.

## Persistence and extension

`Unit::new_battalion` selects a canonical movement and combat profile
pair. Original infantry and HQs retain their old enum values and unit
wire layout. Specialised profiles encode the same appended, stable
`BattalionType` in both fields. Decode checks the role, profile pair,
maximum Strength and Organisation. Restoration also checks staffing
against the authorised establishment and supply demand against the
unit's possible rates. The catalogue has no runtime editor. Preserve
published V1 records and wire order in future rule versions.

The audited simulation has no per-unit inventory of weapons, vehicles
or mounts. Their impact here comes from movement, supply and protection.
There are no separate fuel, ammunition, armour penetration, vehicle loss
or equipment replacement ledgers. Future engineers, anti-tank, anti-air
or artillery units can append a stable type and a capability record.
Any new crossing, target eligibility or ranged-fire rules need explicit
simulation policies, shared estimator support and their own tests.

## Isolated verification

The following commands ran from the capability worktree on Windows with
Rust 1.98.0. These checks cover simulation changes only. The integration
report covers the complete workspace.

```powershell
$env:CARGO_BUILD_JOBS='2'
cargo +1.98.0 check -p ech_sim --tests --offline --target-dir E:/Project-Echelon/target/sbr1/abuild
cargo +1.98.0 test -p ech_sim --lib battalion::tests --offline --target-dir E:/Project-Echelon/target/sbr1/abuild -- --nocapture
cargo +1.98.0 test -p ech_sim --lib battalion --offline --target-dir E:/Project-Echelon/target/sbr1/abuild -- --nocapture
cargo +1.98.0 test -p ech_sim --lib --offline --target-dir E:/Project-Echelon/target/sbr1/abuild -- battalion personnel supply combat --test-threads=2
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
cargo +1.98.0 test -p ech_sim --lib --offline --target-dir E:/Project-Echelon/target/sbr1/abuild -- battalion personnel supply combat --ignored --test-threads=1
cargo +1.98.0 clippy -p ech_sim --lib --tests --offline --target-dir E:/Project-Echelon/target/sbr1/abuild -- -D warnings
cargo +1.98.0 fmt --all -- --check
git diff --check
```

The combined filter passed 175 tests. Both opt-in V3 cases also passed
using the installed package, including 30 days of Free Play supply and
connected versus isolated battle-group consumers. The new tests compare
the legacy infantry unit encoding, reject inconsistent profile pairs,
deliver replacements to all six types on both sides, exercise reserve
promotion and verify demand bounds. The combat test compares the first
pulse with estimates on each terrain, reloads the live battle and checks
state equality after each of 40 more ticks. The final format, compile,
Clippy and whitespace checks passed.
