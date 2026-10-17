# Project Echelon Temporary Battle Groups and Attach/Detach v1

A temporary battle group names the full effective roster of an existing friendly
Regiment, Brigade or Division that can execute commands and has its own physical
HQ. It adds individual Battalion loans through the existing operational-assignment
graph. It creates neither a formation nor an HQ, and does not rewrite administrative
parentage. The host's ordinary Hold, Capture and Reposition controls remain the
only formation execution path.

## Isolated launch

From `E:\Project-Echelon`:

```powershell
.\tools\launch_temporary_battle_groups.ps1
```

Use **Main Menu -> Scenarios -> Sandbox -> Northern Italy V3 - Supply and
Isolation Sandbox v1 -> Start selected scenario**. This reuses the existing
sandbox and unchanged V3 package. No new scenario, map, terrain or rule tuning
is introduced. The launcher sets only its child's saves/preferences to
`%TEMP%/Project-Echelon-temporary-battle-groups-v1/saves/play` and its
`hud-prefs/play`. Existing executables,
games and normal player data remain separate. This build is on the temporary
drive because the project drive had less than 0.5 GiB free at the audit. The
launcher now builds current source automatically through `launch_echelon.ps1`.
For the new smaller guided scenario, see
[Battle Groups and Supply demo](battle-groups-supply-demo.md). The verification
paths and measurements below describe the original v1 delivery.

## Command and ownership contract

Ctrl-select physical Battalions, choose **Create battle group**, select the host,
enter a name and optional positive whole tick duration, then review **Preview**.
The roster includes host organic members, pre-existing attachments and proposed
loans, with source counts and HQs excluded. Confirm after approving every listed
plan handoff. The transient dialog suspends tick delivery while open; closing it
restores the existing execution setting. Manage through the host's inspector.

`GameCommand::ApplyBattleGroup` crosses the existing faction command boundary.
Admission re-derives the passive preview and compares membership/group revisions,
observed tick, physical availability, operations and current unit order revisions.
Only then does an isolated transaction commit. Duplicate units, wrong faction,
unavailable hosts/Battalions, invalid names/durations, overlapping assignments,
nested groups, future-assignment conflicts and stale previews reject without
mutating the live state. The limits are 32 groups, 32 loans per group, 64 physical
Battalions per full roster and 64 UTF-8 bytes per name. An existing attachment
cannot be silently stolen or adopted as this group's loan.

Create/add previews identify affected donor and recipient frontline/relocation
plans and operational reserve assignments. Explicitly approving a listed handoff
deletes the entire listed authored frontline and its objective, defence and owned
automatic tasks, cancels the entire listed relocation, or releases the listed
reserve designation. It does not recover earlier orders. Army-delegated frontline
handoffs are rejected: cancel the Army operation through its existing controls
before retrying the group preview. New attachments never silently enlarge retained
operation participant snapshots. Issue a fresh host operation explicitly after
admission. Donor automatic participant ownership is released when the member
transfers. Manual orders and their stable UnitIds remain ordinary physical-unit
commands. Attachment changes themselves never move, heal or refill units.

Removal, dissolution and expiry match each loan's stable assignment ID, sequence,
assignee and host before removing it. They preserve newer assignments and manual
orders. Pre-existing host attachments and organic members are never loan records,
and dissolution never deletes them or the host HQ. Return exposes the current
valid effective parent; stored source parent is provenance, not a return-order
or location snapshot. No route is restored.

Expiry uses an absolute, exclusive simulation-tick deadline. A duration of 8
created at tick 10 ends at tick 18; pausing does not advance it. Due expiries use
an ordered index. Host/member loss notifications and explicit graph changes queue
focused reconciliation. Host HQ loss dissolves the group at ordinary processing;
member loss releases its loan. Structural changes are still validated by the OOB.
There is no fallback teleport, invented parent or resurrection.

If a structural conflict prevents a safe return, the group retains its exact loan
ownership and a persisted unresolved-return notification. Matching owned automatic
work stops; newer assignments and manual orders remain protected. The ordinary
tick worker retries this bounded pending item. It neither fabricates a parent nor
silently discards ownership. Host removal while paused can be saved with that
pending loss and is reconciled on the next tick. An administrative parent change
returns a loan to the currently valid graph, not the original recorded donor.

## Persistence, summaries and supply

Save envelope version 5 retains group IDs/names, assignment ownership/revisions,
absolute deadlines, ID allocation and pending loss notifications alongside the
existing full authority. Restore validates cross-links and rebuilds lookup/due
indexes without replaying transfers, planning or ticking. Once a group has existed,
its allocator/history continues to use v5 even after dissolution. Pristine sessions
retain the existing v1-v4 encodings and immutable environment bindings.

OOB labels and host inspection use group revisions. Existing effective-membership
and occupancy revisions update the same macro/local physical-member caches.
Camera movement does not construct rosters. Preview work runs on explicit actions;
rows are paged. No permanent panel or counter redesign is added.

Supply remains owned by physical `UnitId`. Neither group metadata nor assignments
contain stock. Existing demand and delivery process each physical unit once;
formation summaries include each effective physical member once. Group creation
and return do not change readiness, position or stock.

## Five exact play checks

Use the single isolated launch/menu path above. Start a fresh paused V3 Supply
sandbox; coordinates below are axial `(q, r)`. Select physical Battalion rows or
counters, using Ctrl for the second selection; do not select their whole formation.

1. Select **A2-01 [1020]** at `(-8, -2)` and Ctrl-select **A 3rd Division 1
   [1040]** at `(-6, 3)`. Open **Inspect** and scroll the command cards if needed.
   Choose **Create battle group**, host **A Independent
   Regiment [112]** (physical HQ **1190** at `(-4, 0)`), name **Birch Group**,
   duration **20**, then **Preview / refresh**. Expect five Battalions: three
   existing host members and one loan from each of two donor Regiments. The HQ is
   excluded from that count. Confirm; positions, readiness and stock must not
   change. The dialog stays open for inspection; close it to use host commands.
2. With that host selected, use **Relocate -> Reposition Formation**, destination `(-9, 0)`,
   facing **East**, review and confirm. Expect six physical participants including
   the HQ and both loans. Resume at speed 1 to tick 2, then pause. Both loans have
   progressed two ticks along their normal routes; their hexes need not change
   before the travel duration completes. This is a whole-host operation.
3. Open **Manage battle group** in the host inspector. Toggle loan **1020** for
   removal, preview and confirm. Expect four host Battalions, including loan 1040;
   1020 resolves back under its current donor hierarchy. Check unchanged physical
   stock across the command and membership invalidation of its owned host work.
4. Close the dialog. Select physical **1040**, issue an ordinary manual move to
   `(-5, 3)`, then use **Menu -> Save Game** with name **Temporary
   Battle Group Native**. Exit and relaunch with the same script; use **Load Game**.
   Expect a paused tick-2 session, the same group ID/name, one loan, absolute expiry
   tick 20, physical stock and later manual order. Loading must not replay a loan.
5. Resume beyond tick 20. The group expires, 1040 returns to its current valid
   parent, and HQ/organic members remain. The manual route completes normally;
   expiry does not restore the host route. Pause, create another group with no
   duration, then use the host inspector's **Preview dissolve** and **Confirm dissolve**.
   Expect the same physical host, organic members and stock after dissolution.

## Verification and measurements

Verification uses isolated Cargo outputs, test artifacts, saves and preferences.
The original v1 verification used `$taskBuild` equal to
`Join-Path ([System.IO.Path]::GetTempPath()) 'Project-Echelon-temporary-battle-groups-v1'`.
Evidence remains
local under that root and `target/temporary-battle-groups-v1/checks`; it is not
committed. No normal executable or player data is overwritten.

Executed in the isolated environment above, with
`ECH_TEST_ARTIFACT_DIRECTORY=$taskBuild/test-artifacts`,
`ECH_SAVE_DIRECTORY=$taskBuild/saves/test` and
`ECH_HUD_PREFS_DIRECTORY=$taskBuild/hud-prefs/test`:

| Exact command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check @taskIncludes` (all 34 `include!` files; list in local `checks/included-files.txt`) | Passed |
| `cargo check --workspace --all-targets --locked` | Passed |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | Passed |
| `cargo build --workspace --all-targets --locked` | Passed |
| `cargo test --workspace --all-targets --locked` | Passed: 1508; 39 opt-ins separately below |
| `cargo test --workspace --all-targets --locked -- --ignored --nocapture` | Passed: 39 |
| `cargo test -p ech_app macro --locked -- --nocapture` | Passed: 31 |
| `cargo test -p ech_app overview --locked -- --nocapture` | Passed: 22 |
| `cargo run -p ech_mapgen --locked` | Passed; contract help only, no assets written |
| `git diff --check` | Passed |

The final native probe used the actual renderer and production toolbar, host
manager, relocation, manual map order, Save Game and Load Game handlers. Selection
uses the existing canonical Ctrl-selection adapter; pointer/keyboard events are
framework input, not OS gestures. The writer ran the isolated
`build-debug/debug/ech_app.exe --scenario=italy-v3-supply` with
`ECH_BATTLE_GROUP_MODE=save`, then exited. A new process ran that executable with
no arguments and `ECH_BATTLE_GROUP_MODE=load`, using the ordinary Main Menu load
control. Both used `ECH_BATTLE_GROUP_CAPTURE_DIR=$taskBuild/native5`, saves in
`$taskBuild/saves/native5` and preferences in `$taskBuild/hud-prefs/native5`.

Both processes passed (36.49 / 18.81 seconds). The writer borrowed 1020 and 1040,
admitted six host relocation participants, observed two ticks of real route
progress for both loans, detached 1020 without changing stock, then issued a later
manual route for 1040. Normal disk save produced an 86,156-byte tick-2 snapshot
with expiry 20. Fresh load restored the exact canonical digest paused, including
stock, manual order and group identity/deadline. Normal clock execution through
tick 21 matched uninterrupted same-input authority exactly. Recreate/dissolve
preserved the physical host, organic members and stock. Rendered preview, loaded
scene and dissolution screenshots were inspected. Idle 120 frames (3904 ms) caused
zero preview solves, dialog rebuilds or simulation ticks. Snapshot/encode/write
were 3.425 / 2.363 / 2.044 ms; load was 196.230 ms.

The added tests cover stale/repeated/wrong-faction/invalid/bounded requests,
unchanged rejected state, existing attachments, explicit plan/reserve handoffs,
Army delegation conflicts, host/member loss, changed return parent, newer
assignments/manual orders, unresolved returns, paused expiry and independent
fresh-process continuation. Existing hierarchy/input/HUD, HQ double-click,
Corps/Army, macro overview, supply/logistics, objective, relocation and save tests
remain in the full and opt-in runs; no accepted baseline was weakened.

Final deterministic comparisons used these executables from
`$taskBuild/build-debug/debug/examples`, all with exit 0:

```powershell
foreach ($case in @('adequate', 'gap', 'overextended')) {
    & "$taskBuild/build-debug/debug/examples/defensive_encounter.exe" "--case=$case" '--map=E:/Project-Echelon/map-generation/output/northern-italy-v3' "--output=$taskBuild/final-defence-$case.csv"
}
& "$taskBuild/build-debug/debug/examples/frontline_objectives.exe" '--map=E:/Project-Echelon/assets/scenarios/northern_italy' "--output=$taskBuild/final-objectives"
& "$taskBuild/build-debug/debug/examples/playable_encounter.exe" '--map=E:/Project-Echelon/assets/scenarios/northern_italy' "--output=$taskBuild/final-encounter"
python target/temporary-battle-groups-v1/compare.py
```

Against an isolated archive/build of starting commit `80ebf1e`, all six 601-row
defensive/objective traces and both 85/82-row playable traces are identical after
excluding only measured `tick_us`. Hold secures at tick 6; Capture contacts at 33,
captures at 97 and secures at 98. Playable outcomes remain victory at 84 / 81.
The same comparator confirms unchanged hashes for 24 assets, three protected
executables and two existing player save/preference files.

The temporary compatibility harness ran
`cargo run --manifest-path "$taskBuild/final-wire-source/Cargo.toml" --offline`
with `ECH_COMPAT_PROJECT_ROOT=E:/Project-Echelon`,
`ECH_COMPAT_OUTPUT=$taskBuild/final-wire` and
`ECH_COMPAT_BASELINE=$taskBuild/baseline-wire`. It passed exact v1/v2/v3/v4 file
equality at tick 76 (82429 / 81862 / 83588 / 55843 bytes) against the starting
source, followed by 80 identical continuation ticks from each old envelope.
The harness and its lockfile are isolated evidence, not repository dependencies.

Development checks exposed invalid test fixtures, toolbar bounds, native-probe
timing and deleted-operation timer cleanup. Those were corrected in implementation
or fixtures; final checks above supersede those failed runs. No map/rule retuning
or weakened test baselines was used. The remaining input limitation is OS-level
gesture verification, explicitly separate from the passing framework/native flow.

The benchmark uses 78 physical units with one two-loan group, then a legal larger
workload of 768 units, 192 Regiments and 32 groups with 64 loans. Each empty, active
and expiry workload repeats three times and compares exact canonical state, work
and supply accounting. These are observations on this machine, not timing limits.
Final measurements ran serially after compilation, tests and native processes had
exited. Release was built with `CARGO_PROFILE_RELEASE_DEBUG=0`,
`CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG_ASSERTIONS=true` and
`CARGO_INCREMENTAL=0`:

```powershell
cargo build --target-dir "$taskBuild/build-release" -p ech_sim --example battle_groups_benchmark --release --locked
& "$taskBuild/build-debug/debug/examples/battle_groups_benchmark.exe" "$taskBuild/evidence/battle-groups-debug-delivery.json"
& "$taskBuild/build-release/release/examples/battle_groups_benchmark.exe" "$taskBuild/evidence/battle-groups-release-delivery.json"
```

Both executables were invoked through the local `measure.ps1` worker to sample
process memory and preserve stdout/stderr. No artifact, save or build dump is
included in the commit.

| Measurement | Debug ordinary / larger | Release ordinary / larger |
| --- | ---: | ---: |
| Create preview, microseconds | 229.5 / 446.6 | 57.4 / 68.2 |
| Create admission, microseconds | 856.5 / 6504.0 | 210.1 / 999.2 |
| Detach preview + admission, microseconds | 864.3 / 6820.7 | 162.7 / 936.9 |
| Dissolve, microseconds | 812.9 / 6813.5 | 120.4 / 941.1 |
| Median empty tick, microseconds | 6.0 / 7.4 | 0.4 / 0.7 |
| Median active tick, microseconds | 6.2 / 7.7 | 0.4 / 0.6 |
| Active tick p95, microseconds | 274.1 / 2936.4 | 22.1 / 394.4 |
| 20,000 lookup-triplet iterations, microseconds | 1470.3 / 2365.6 | 97.6 / 148.1 |
| 256 ticks, empty, milliseconds | 20.0116 / 211.8120 | 1.7441 / 30.8373 |
| 256 ticks, active, milliseconds | 19.7586 / 207.7342 | 1.7621 / 27.9567 |
| 96 ticks including due expiry, milliseconds | 8.8419 / 140.2350 | 0.9265 / 18.4182 |

Tick/lookup figures are medians across three repeats; admission/return figures
are command medians. Estimated owned group data is 394 / 7174 bytes, excluding
allocator overhead. At tick 256 the added serialized authority is 225 / 6137
bytes. Whole benchmark worker peak working set was 16,412,672 bytes debug and
11,288,576 bytes release; sampled private bytes were 6,631,424 / 6,475,776. Memory
polling was every 10 ms and may miss short peaks; it excludes the renderer.

Active idle ticks visited zero group members, expiries or losses. Due processing
visited exactly 1 / 32 groups and changed 2 / 64 loans. Supply conservation was
identical with and without groups: ordinary `8560 + 3968 = 3184 + 9344`, larger
`76800 + 16384 = 9472 + 83712` (initial + delivered = final + consumed). All repeat
digests and work counts matched. Camera/UI lookups do not perform roster scans.

## Scope and limits

The host remains the executor; membership edits do not admit loans to an already
running operation. Duration is fixed at creation. The modal offers rename,
individual add/remove and dissolve; nested groups and whole-formation loans are
unsupported. Army-delegated frontline conflicts require explicit cancellation
through the Army controls first. Unresolved return preserves authority for retry.
No networking, new AI, map regeneration, supply rules or permanent HQ creation is
included. Framework input/rendering evidence is distinct from desktop/OS input;
the automated native checks do not establish an OS gesture playtest.

## Changed-file inventory

- `crates/ech_sim/src/battle_groups.rs`: stable IDs, requests, previews, ownership,
  errors, bounds and serializable records.
- `crates/ech_sim/src/state/battle_groups.rs`: transactional admission, existing
  assignment graph integration, handoffs, exact return, expiry/loss and validation.
- `crates/ech_sim/src/state/battle_groups/tests.rs`: behaviour and rejection tests.
- `crates/ech_sim/src/{lib.rs,orders.rs,command_authority.rs,state.rs}`: exports,
  command/result boundary, revision invalidation and tick/loss integration.
- `crates/ech_sim/src/state/{frontline_objective.rs,relocation.rs}`: existing
  participant-release helpers shared with group return.
- `crates/ech_sim/src/state/{army_operations.rs,reserve_formations.rs}` and
  `crates/ech_sim/src/offensive.rs`:
  remove only deleted operation IDs from pending/due work, including when a whole
  source is deleted, so explicit handoffs followed by a paused save remain valid.
- `crates/ech_sim/src/{persistence.rs,state/persistence.rs}`: optional v5 envelope,
  strict restore validation, old encoding preservation and continuation tests.
- `crates/ech_sim/tests/battle_groups_save_process.rs`: writer exit and independent
  readers, paused reads, expiry/dissolve and exact same-input continuation.
- `crates/ech_sim/examples/battle_groups_benchmark.rs`: reproducible legal workload,
  work, memory-size and supply-accounting measurements.
- `crates/ech_app/src/{battle_groups.rs,battle_groups_tests.rs,battle_groups_probe.rs}`:
  transient controls, authority/visibility tests and opt-in native framework probe.
- `crates/ech_app/src/{main.rs,clock.rs,simulation.rs}`: plugin, modal tick gate,
  queued results and affected-unit presentation invalidation.
- `crates/ech_app/src/{toolbar.rs,operational_ui.rs,oob_panel.rs,oob_panel/model.rs}`:
  contextual create, host inspector and revision-cached small OOB label.
- `crates/ech_app/src/macro_units.rs`: exact borrowed physical-member summaries,
  HQ exclusion, fractions, cache and expiry regression.
- `tools/launch_temporary_battle_groups.ps1`: one isolated main-menu launcher.
- `README.md`, `docs/architecture.md`, `docs/temporary-battle-groups-v1.md`: entry
  points, architecture and this contract/play/verification report.
