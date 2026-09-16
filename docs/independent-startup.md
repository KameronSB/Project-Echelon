# Project Echelon: independent startup

The standard scenario now starts with five independent root formations per faction: three Infantry Divisions, one Brigade and one Regiment. Each retains its own HQ and organic subordinate structure. There is no A/B Force formation, Force HQ, shared administrative parent or initial operational assignment.

Removed from standard startup: FormationIds 100 and 200, and HQ UnitIds 1091 and 2091. They are absent from authoritative state, not hidden by rendering. All 68 combat Battalions, the other ten HQs, their stable IDs and starting positions are preserved. Startup now has 100 formation records and 78 units. Army and Corps remain absent until player creation. The generic Force type remains available to other scenarios and historical test fixtures; no hidden Force substitutes for the removed commands.

Create Corps accepts same-faction independent roots. Its transactional assignments preserve their `None` administrative parents. Form Army creates a root Army when there is no Force ancestor, retains existing Corps and creates required missing Corps. No Army directly executes Battalion operations. Existing commands under a common Army/Force in other scenarios remain supported. Display slots for newly created root commands are allocated deterministically within their faction, and the OOB sorts independent roots by faction/display slot/stable ID.

This only changes scenario construction, explicit creation transactions and cached OOB presentation. No recurring planner, dependency or subsystem was added. Manual orders, formation capabilities and pure-Rust authority remain intact.

## Verification

All commands passed:

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

Also passed direct `rustfmt --edition 2024 --check` on all 26 included Rust files and `git diff --check`. The workspace has 978 passing tests: 357 app, 43 core, 1 mapgen integration and 577 simulation. Updated tests verify ten authoritative rendered startup HQs, no Force/Army/Corps startup records, independent roots, deterministic creation without Force ancestry, preserved administrative parents, real Corps command links, OOB rows and existing frontage behavior. Intermediate test failures were old startup/Force fixture expectations, now corrected.

The old game was running, so it was left untouched. The normal application was compiled to a separate executable:

```powershell
cargo rustc -p ech_app --bin ech_app -- -o E:\Project-Echelon\target\debug\ech_app-independent-startup.exe
```

That command passed with two rustc output-path notices (`-o` adapts multiple output names and overrides `--out-dir`); the required Clippy invocation was clean. Native verification ran this freshly compiled application with `ECH_COMMAND_STABILISATION_PROBE=1`, using the normal toolbar, command queue, fixed ticks and renderer.

Observed startup: five separate rows per faction, ten physical HQs, `commands=[]`, and `phantom-markers=0`. Form Army created Army 20049/HQ 2591 and Corps 20050/HQ 2592 plus 20051/HQ 2593, with no Force above them. At tick 301, the delegated frontage settled at 8/8 and 13/13 physical holders, with zero incoming holders. All seven native captures reported zero phantom markers.

- [Independent startup](../artifacts/independent-startup/01-startup.png)
- [Player-created Army and Corps](../artifacts/independent-startup/02-created-hqs.png)
- [Settled frontage](../artifacts/independent-startup/07-coverage-settled.png)

Logs and audit files are local and Git-ignored under `logs/independent-startup/`. This verifies a new native scenario; it does not migrate the already-running game. Close the old game and use `cargo run -p ech_app` to rebuild the normal executable, or launch `target/debug/ech_app-independent-startup.exe` for the updated version. Existing unrelated OOB text wrapping is unchanged. No commit was created.

## Changed files

- `crates/ech_sim/src/scenario.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/oob.rs`
- `crates/ech_sim/src/state/command_hierarchy.rs`
- `crates/ech_sim/src/state/command_v13_tests.rs`
- `crates/ech_app/src/oob_panel.rs`
- `crates/ech_app/src/command_lines.rs` (tests)
- `crates/ech_app/src/selection.rs` (tests)
- `crates/ech_app/src/toolbar.rs` (tests)
- `crates/ech_app/src/units.rs` (tests)
- `README.md`
- `docs/architecture.md`
- `docs/prototype-scope.md`
- `docs/starting-oob-v1.3.md` (historical-report notice)
- `docs/hq-frontage-correctness-pass.md` (historical-report notice)
- `docs/independent-startup.md`
- Three native PNGs in `artifacts/independent-startup/`; ignored logs in `logs/independent-startup/`.
