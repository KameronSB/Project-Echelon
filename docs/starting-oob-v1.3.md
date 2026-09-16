# Project Echelon - V1.3 starting OOB correction

Historical report: the later [independent startup correction](independent-startup.md) removes the Force formations and HQs described here. Standard startup now has five independent roots per faction.

## 1. Cause and correction

The expanded V1.3 scenario retained the older unconditional Force -> Army -> Corps construction in `scenario.rs`. Its higher physical HQ was owned by the scenario Corps; the Force and Army resolved command authority through that Corps as their `command_host`. There was no separate physical Force HQ to retain alongside it.

Standard startup now omits those Army and Corps formation records, attaches the five loose formations directly to Force, and rebinds the existing higher physical HQ directly to Force. It clears the former command-host relationship and changes that unit's label to `A-FORCE-HQ` / `B-FORCE-HQ`. No hidden Corps is created. Explicit historical two-Division test fixtures retain their original hierarchy for geometry/workload regression coverage; they are not playable startup or a production fallback.

Force remains an independent organisational command context. Serializable `COMMAND_CONTAINER` capability preserves selection and HQ identity while `can_execute_operations()` excludes it from operational frontage and reserve ownership. This is a capability check at command admission, not a nominal-echelon workaround in planners. Explicit manual unit commands retain their normal priority.

## 2. Files changed in this follow-up

This inventory is measured against hashes captured at the start of this follow-up, excluding the already modified V1.3 worktree:

- [crates/ech_app/src/clock.rs](../crates/ech_app/src/clock.rs)
- [crates/ech_app/src/combat.rs](../crates/ech_app/src/combat.rs)
- [crates/ech_app/src/command_lines.rs](../crates/ech_app/src/command_lines.rs)
- [crates/ech_app/src/diagnostics.rs](../crates/ech_app/src/diagnostics.rs)
- [crates/ech_app/src/frontline.rs](../crates/ech_app/src/frontline.rs)
- [crates/ech_app/src/frontline_integrity_tests.rs](../crates/ech_app/src/frontline_integrity_tests.rs)
- [crates/ech_app/src/offensive.rs](../crates/ech_app/src/offensive.rs)
- [crates/ech_app/src/oob_panel.rs](../crates/ech_app/src/oob_panel.rs)
- [crates/ech_app/src/selection.rs](../crates/ech_app/src/selection.rs)
- [crates/ech_app/src/simulation.rs](../crates/ech_app/src/simulation.rs)
- [crates/ech_app/src/toolbar.rs](../crates/ech_app/src/toolbar.rs)
- [crates/ech_app/src/units.rs](../crates/ech_app/src/units.rs)
- [crates/ech_sim/src/frontline.rs](../crates/ech_sim/src/frontline.rs)
- [crates/ech_sim/src/offensive.rs](../crates/ech_sim/src/offensive.rs)
- [crates/ech_sim/src/oob.rs](../crates/ech_sim/src/oob.rs)
- [crates/ech_sim/src/scenario.rs](../crates/ech_sim/src/scenario.rs)
- [crates/ech_sim/src/state.rs](../crates/ech_sim/src/state.rs)
- [crates/ech_sim/src/state/command_v13_tests.rs](../crates/ech_sim/src/state/command_v13_tests.rs)
- [crates/ech_sim/src/state/reserve_formations.rs](../crates/ech_sim/src/state/reserve_formations.rs)
- [docs/architecture.md](../docs/architecture.md)
- [docs/prototype-scope.md](../docs/prototype-scope.md)
- [README.md](../README.md)
- [docs/starting-oob-v1.3.md](starting-oob-v1.3.md) (this report).

Simulation changes cover startup construction, Force container capability, direct loose administrative children, Create Corps admission under a common Force, and operational ownership validation. Presentation changes render Force HQs, derive direct higher-command HQ links and support the startup capture flag. The participation selector now uses membership lookup rather than binary search on display-ordered children. Remaining application changes update fixtures and expectations to create real Corps through commands or use valid Division owners. Dependencies and pinned versions are unchanged.

## 3. Exact standard starting OOB

All listed lower formations are direct administrative and effective children of their side's Force, in the displayed order below. Startup has no operational assignments.

| Command | A FormationId / HQ UnitId | B FormationId / HQ UnitId | Combat Battalions per side |
| --- | --- | --- | --- |
| Force | 100 / 1091 | 200 / 2091 | container |
| 1st Infantry Division | 110 / 1090 | 210 / 2090 | 9 |
| 2nd Infantry Division | 130 / 1490 | 230 / 2490 | 9 |
| 3rd Infantry Division | 140 / 1590 | 240 / 2590 | 9 |
| Independent Brigade | 115 / 1290 | 215 / 2290 | 4 |
| Independent Regiment | 112 / 1190 | 212 / 2190 | 3 |

Each Division retains three organic three-Battalion Regiments. The Brigade retains two organic two-Battalion Regiments. Overall startup contains 102 formation records, 68 combat Battalions and 12 physical HQs (80 units). There are zero Army formations, zero Corps formations and zero Army/Corps HQs. The two Force HQs are the only higher-command HQs. Force counters display HQ without an Army/Corps echelon symbol.

## 4. Startup operational state

Inspection found no Corps-owned starting frontline in normal playable startup. The optional `install_provisional_front_lines` helper creates Division-owned demonstration lines for explicit tests/tools; the application does not invoke it.

Standard startup retains territorial control, its derived visible territorial/contact boundary, terrain, combat-unit IDs, placements and physical formation HQs. It starts with no operational frontage orders or ownership, defensive/fallback intent, offensive plans, formation reserve designations, queued orders or destination intents. Therefore no old Corps operational intent needs migration. A test advances twenty ticks and checks those states stay empty and territorial control stays unchanged.

HQ responsibility at startup is direct ownership by the six listed commands per side. Forces have no command hosts and no Corps-backed responsibility. The player supplies operational frontage and intent through normal commands after constructing the desired command hierarchy.

## 5. Creation after startup

Manual Create Corps now accepts a shared administrative Army or, for loose startup formations, their shared Force. The existing transaction still validates the roster, creates an authoritative physical HQ, installs operational attachments and preserves all administrative parents. Deterministic tests verify real creation, HQ placement/identity, unchanged administration, invalid-roster rejection and presentation reconciliation.

Corps and Army capabilities remain implemented, including Army/Corps offensive and defensive delegation, coherent reserves, subordinate objectives, reorganisation/culmination, summaries and Critical-gap prioritisation. Future ad hoc compatibility remains covered by the existing command tests.

## 6. Form Army and delegation

Form Army from all five loose A formations creates Army 20049 and Corps 20050 / 20051, with deterministic allocation and real authoritative HQ units. Reversing and duplicating the submitted selection produces equal state and identical IDs. Valid pre-existing Corps are preserved. Every ordinary effective child of the resulting Army is a Corps; lower combat formations are under those Corps operationally.

The strengthened flat-Army test creates a real Army, redirects an existing Division assignment directly to it and checks the exact `Army operational children must be Corps` rejection, with no mutation. Delegation tests verify Corps child execution rather than flat Army Battalion ownership. Army still requires Corps and Form Army still creates missing Corps.

## 7. Stable IDs and boundaries

Removed startup FormationIds are A Army 101, A Corps 102, B Army 201 and B Corps 202. They are absent rather than reassigned to another formation. Original combat UnitIds, leaf FormationIds and positions are unchanged. Physical HQ UnitIds 1091 / 2091 persist, now owned by Force 100 / 200. This ownership rebind is intentional: the old data represented the Force's higher-command presence through the Corps-owned HQ.

The first new physical HQ allocation remains UnitId 2591; the first runtime formation allocation remains FormationId 20049. No save-file migration is implemented because runtime saves/network transport are outside this slice. The new capability field is authoritative, equality/serde-derived and defaults to false when omitted from older capability data; that default preserves old capability semantics rather than silently rewriting old scenario data. The Create Corps rejection name now refers to a common administrative command rather than requiring an Army.

No hidden/fake Corps, planner echelon workaround, dependency upgrade, networking infrastructure or disposable-cache authority was added. Deterministic stable IDs, command transactions, manual-order precedence and the pure-Rust simulation boundary remain intact. Existing deterministic replay, focused-work and performance-bound regression tests remain part of verification.

## 8. Verification

Final verification completed with exit code 0 for every required command:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <all 24 include! files>` | Passed; exact expanded command linked below |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed, no warnings |
| `cargo test --workspace --all-targets` | Passed: 949 tests (347 app, 43 core, 1 mapgen, 558 sim); none failed or ignored |

Formatting was applied using `cargo fmt --all` and direct `rustfmt --edition 2024` on the included files. [Exact verification commands](../target/oob-start-verification/exact-verification-commands.txt), [machine-readable results](../target/oob-start-verification/check-results.json), and [full final test log](../target/oob-start-verification/final-4.log) record the executed checks.

During development, `cargo test --workspace --all-targets --no-fail-fast`, `cargo test -p ech_app --all-targets` and a focused hover test exposed and resolved old startup assumptions and label expectations. The final workspace run supersedes those intermediate failures. `cargo run -p ech_mapgen` was not run because map generation was unchanged; its workspace test passed.

## 9. Native verification

Both native runs completed successfully with `cargo run -p ech_app`, once with `ECH_COMMAND_UI_PROBE=startup` and once with `ECH_COMMAND_UI_PROBE=1`. These explicit debug flags enable bounded local capture/interaction and exit; ordinary startup receives no scripted commands.

- [Startup screenshot](../target/oob-start-verification/startup.png): visually inspected the A and B OOB and map. Both have Force and the five loose formations; neither has an Army/Corps node or counter. [Startup log](../target/oob-start-verification/native-cargo-run.log) records exactly Force 100/HQ 1091 and Force 200/HQ 2091, both without a command host, and no runtime formations.
- [After Form Army](../target/oob-start-verification/created-150.png): visually inspected Army and two Corps command cards after the actual toolbar dispatch. [Creation log](../target/oob-start-verification/native-creation.log) records Army 20049 and Corps 20050/20051.
- [After reserve designation](../target/oob-start-verification/created-250.png): native toolbar dispatch designates Brigade 115 as Corps 20050's coherent reserve with its four original Battalions.

The capture also shows existing OOB text wrapping beyond its panel background; this focused startup correction does not redesign that layout. The scripted native checks are not a full manual pointer or sustained gameplay playtest. No commits were created and pre-existing work was preserved. Generated logs/captures are under `target/oob-start-verification/`.
