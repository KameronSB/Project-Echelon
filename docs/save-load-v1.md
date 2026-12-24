# Project Echelon Save/Load v1

## Strategic Transportation V1

A nonempty railway selects envelope 16, even when there are no passengers.
The snapshot includes the versioned graph, operating flags and revision,
shared itineraries, transport sequence, manual holds and one ticket per
active passenger. The ticket retains its phase, deadline, reservations,
physical progress, planned diversion, assembly slot and cancellation state.
Restore derives presence before rebuilding occupancy and contact, checks
fixture provenance against Free Play and validates graph geometry against
the loaded map. It reconstructs the event index and capacity totals without
calling a planner. Interrupted journeys may be loaded while track is closed.

The previous formats keep their original decoding and canonical bytes.
An old Free Play save has no railway. Start a fresh game to use rail.
[Railway controls and limitations](strategic-transportation-v1.md)

## Tactical Formation AI V1.2

Envelope 14 adds the scoped advance records when present. The extension
keeps the selected formation and sector, execution line, committed positions
and invalidation stamps alongside the existing authoritative snapshot.
Restore checks source and command identity, country, effective branch and
committed scope. Policies 4 and 5 retain the resolved concentrated and
broad decisions. Participant lanes and terminals travel with execution.
Loading a save never reruns Auto to pick another mode.

States without the extension retain the applicable earlier envelope.
Legacy point policies 1 through 3 keep their previous execution rules.
Use the current executable for V14. An older executable may reject a new
save. The native load worker has extra stack space for nested campaign
values. See the [checkpoint and replay results](tactical-formation-ai-v12-acceptance.md).

## Formation Movement V1.1

[Direct marches and quick assignments](formation-movement-v1-1.md) use
the existing campaign envelopes. A coordinate-only Regiment encodes the
legacy HQ field with zero. The root membership record disambiguates a real
unit zero. Existing marches still carry their physical HQ. Queued legs use
ordinary movement waypoints and the latest admitted owner. The two
destination indexes are derived and validated on restore.

An Army handoff stores the chosen superior for each ordered root in the
new trailing handoff action. Pending withdrawals resume with those choices.
An older executable cannot be assumed to understand new variants. See the
[V1 checkpoint comparisons](formation-movement-v1-1-performance.md#legacy-replay-and-saves).

## Division march continuity

[Formation Movement V1](formation-movement-v1.md) retains the existing
relocation record and save envelope. The new exclusion and partial-completion
variants follow the old enum discriminants. A read validates the executable
assignments against the admitted member IDs and destinations. Excluded rows
are historical explanations with no execution lease. They cannot take
ownership during restore. Completed holds, interruptions and manual releases
continue through the normal relocation state.

The comparison of operational and OOB revisions, shared route fields,
unconfirmed review and UI page are disposable. Restore resumes the saved
individual routes and progress. A previous build can lack the enum variants
used by a new partial march. Backward reading of existing saves is covered
by the [replay evidence](formation-movement-v1-verification.md).

## Force posture extension

Format 13 adds a national posture for policy 4 and an ordered map of local
Army and Corps choices to the format 12 operational envelope. It permits an
empty mission history. A save must contain at least one explicit choice to
use this format. The national posture requires the matching country grant.
Local choices must identify active commands outside the opponent country.
The decoder checks identities against the reconstructed OOB. The canonical
digest covers the extension. Existing commander recommendations, pause
ownership, cooldowns, national phases and review deadlines continue in their
own records.

Strength publications, watched cells and measurement counters are disposable.
The simulation rebuilds them without advancing time or executing a policy.
Loading formats 1–12 leaves the earlier authority untouched. Takeover removes
only the national grant and posture. Any explicit local choices remain, and
the smallest applicable envelope is selected on the next save.

Free Play saves now use the repository's LF encoding of the embedded
`italy-free-play-v1.json` setup. Older Windows builds also shipped a CRLF
copy. The loader accepts the precise digest of either encoding against
the same asset read and writes the canonical binding on the next save.
Country templates, installed assets, the map and rule fingerprints retain
their existing exact checks. No files in the asset package are rewritten.

## National production extension

Fresh manual Northern Italy Free Play without explicit posture or mission history uses format 10. The original immutable country
setup, V3 map, rivers and distribution policy still bind the session. The
format selects the production rule and validates its per-factory rate. Its
payload extends the handoff envelope with intelligence (including Manual)
and a country-keyed production table. Allocation, last change tick, remainder,
lifetime credits and the trailing day of observations survive restore. The
decoder checks country coverage, capacity, history bounds, totals and the
national balance. Restore never runs a production tick.

Older games have no production table. They keep their original capacity-only
economy and v1 through v9 selection rules, including v8 handoffs and v9
commander recommendations. Loading an old Free Play save does not opt it in.
Start a fresh session for [production](free-play-sustainability-v1.md).

## Command handoff extension

[Live Command Reorganisation V1](live-command-handoff-v1.md) selects format
eight once a campaign has a handoff record or an explicit independence
history. The payload retains the applicable environment bindings and
the legacy personnel or explicit country binding. It adds half-open
independence periods, the generation and sequence counters, and up to 64
review records including up to 16 pending requests. Saved records include
their actor, proposal, original duties, requested tick, next check, deadline
and status. Load validates the history and rebuilds effective membership
before restoring command indexes. It never runs a pending action on load.
A game without the extension still writes its existing format. Earlier
readers cannot load version eight.

## Original format

Save/Load v1 restores full host simulation authority from a versioned disk file.
Imported scenarios require their external immutable assets; Original uses its
versioned compiled synthetic recipe and map digest. This is not
a fog-filtered client packet, replay file, networking implementation or map
generation workflow.

The later [River Crossing Mechanics v1](river-crossing-mechanics-v1.md) adds a
version-two envelope only for its explicitly river-enabled V3 scenario. Legacy
river-off saves retain this version-one layout and identity; loading either
requires its matching immutable environment.

## Normal player workflow

From `E:\Project-Echelon`, run `cargo run -p ech_app`. The tested map is the
checked-in Northern Italy V2, selected through **Main Menu → Scenarios →
Developer / Legacy → Northern Italy V2 - Objective encounter → Start Game**.
The [Scenario Browser v1](scenario-browser-v1.md) keeps Load separate and
preserves existing save identities.

Player saves use `%LOCALAPPDATA%\Project Echelon\saves\<name>.echsave`.
On the tested machine this resolves to
`C:\Users\KameronDesktop\AppData\Local\Project Echelon\saves`.
`ECH_SAVE_DIRECTORY` can select an isolated directory for tests or a portable
installation; it is not required for normal play.

The named **Save Game** and **Load Game** controls are available in **Menu** during play;
**Load Game** is also available from the main menu after restarting the process.
The [Player HUD Consolidation v1](player-hud-v1.md) relocates these controls
without changing this save format or transaction boundary.
The save dialog accepts a name of 1–48 ASCII letters, numbers, spaces,
underscores or hyphens. Existing filenames require explicit overwrite
confirmation. Windows device names and path separators are rejected.
Loading starts paused at the saved authoritative tick. Use the existing
**Resume** control or Space to continue; a terminal encounter remains terminal.
The existing selection, movement, hierarchy, relocation, objective, camera,
speed and view gestures keep their meanings outside the dialog.

1. Start the encounter, then choose **Menu** → **Save Game**, enter a name and choose
   **Save**. An existing name requires **Overwrite save**.
2. Wait for the saved notice, choose **Close**, open **Menu** if needed, **Return to Menu**,
   **Discard battle and return**, then **Quit**.
3. Relaunch with the command above.
4. In the main menu choose **Load Game**, select the named save, confirm
   **Load saved game**, then choose **Close** after the loaded notice.
5. Choose **Resume** or press Space. The simulation continues from the saved
   tick; a terminal encounter keeps its recorded result.

## Consistent boundary and queued commands

The app captures an owned snapshot in `PreUpdate`, after
`AuthoritativeFrameBoundary` admits the previously confirmed command queue in
insertion order, and before authoritative ticks advance. The command queue is
not serialized or replayed. Commands confirmed before this boundary become
their ordinary retained simulation records exactly once. Unconfirmed UI drafts
are excluded. The modal blocks new gameplay gestures and tick delivery while
its operation is pending. Closing a save dialog restores the prior execution
control; successful loading always resets execution control to paused.

The worker receives owned data, never a live `World`, simulation reference or
simulation lock. There is one bounded job at a time. Job identity and
cancellation guard stale completions across session replacement and exit.
Save encoding/write, save-list decoding and isolated load/restore run on the
worker. Snapshot copying is synchronous and measured separately. Content identity
is cached once when a fresh session is installed; that initial asset read/hash
and the save-name existence check are synchronous. No save serialization or
content hashing happens on ordinary idle/tick frames.

## State classification

| Retained simulation authority | Rebuilt derived data | Reset client state |
| --- | --- | --- |
| Clock epoch/tick; all units, physical HQs, readiness/disposition and allocators | Dense validated OOB traversal indexes | Selection, hover, picking/input gestures |
| Administrative records; operational assignments, attachment intervals/expiry, stable IDs | Occupancy, hostile contact and active movement/combat indexes | Counter/OOB/overview/render pools |
| Territorial control and revisions | Map bounds and presentation meshes | Routes, previews and unconfirmed drafts |
| Partial movement, queues, destination intents, combat history and current participation | Recovery candidates | Clock accumulator, pause/speed control |
| Frontline authored/effective geometry, committed topology, component allocators, continuation seeds and lineage | Disposable diagnostics and partition observations | Battle/inspector pins and browser state |
| Offensive/defensive/fallback plans, objectives and holder duties, relocation holds, controllers, supersession and manual leases | Frontend membership/summary caches | Camera setup and stale wall-clock catch-up |
| Retry inputs, due queues, dependency watches, reserve identities/depth history, command summaries consumed by planners |  |  |
| Encounter rules, recurring commander memory/timers, hold interval, terminal result and player actor |  |  |

Pending simulation work and decision history are retained even when existing
code calls them caches. Restore does not reissue opening orders, re-admit plans,
run planners, project frontlines, route units or advance a tick. No simulation
RNG currently exists; deterministic topology/continuation seed history is retained.
Temporary/ad hoc command relationships stay temporary operational records;
restore never replaces them with permanent administrative parenting.

The application also retains stable scenario identity, optional player faction
and the objective demonstration's display context. Bevy entity IDs and absolute
asset paths are excluded.

## File format and validation

`ECHSAVE1` is followed by little-endian format version 1, a 64-bit payload
length, a 32-byte BLAKE3 payload digest and the payload. The payload uses pinned
`bincode 1.3.3`, fixed integer encoding and deterministic ordered records.
Metadata and state are covered by the integrity digest. Maximum input is
64 MiB; the decoder rejects trailing bytes, unsupported versions, malformed
lengths and integrity failures before exposing state. Logical collection and
geometry bounds supplement the codec byte limit. There is no migration fallback.
Canonical re-encoding also rejects duplicate map keys and noncanonical key
ordering, even when an altered file has a matching checksum.

`ech_sim::FrozenSimulation` and the codec/validation are pure Rust. The
application's `save_files` adapter owns paths and filesystem behavior; the
`save_load` adapter owns jobs and UI.

The map digest covers ordered gameplay coordinates, terrain, elevation and
traversability. The content digest covers actual immutable map/metadata,
membership, terrain catalogue/rules, geometry, river and candidate/place/urban
sidecars, including filename and missing-file markers. It uses no absolute path.
Synthetic content has an explicit version identity and gameplay-map digest.
The content digest includes the actual immutable combat-profile table, tick
duration and stacking limit. Runtime rule policies are saved with the state.
Missing/mismatched required assets fail; the loader never regenerates maps or
substitutes another map version. Changing optional loaded display content also
changes the fingerprint. Versioned saved combat/recovery/movement/planner policy
values remain in simulation state.

Decode and restore build isolated state. Validation checks structural OOB and
operational cycles, unit/HQ IDs and references, allocators, map/control coverage,
occupancy, movement/combat indexes and retained ownership relationships before
the successful session swap. Failed loads retain the current simulation.
Successful swaps rebuild registered presentation caches and clear stale input
and real-time accumulation, while retaining simulation progress.

## Safe writes

The adapter creates a unique adjacent temporary file with exclusive creation,
writes encoded bytes, flushes and calls `sync_all`, then closes it. Overwrite
uses `std::fs::rename` replacement semantics; the last good file is never
deleted first. On Windows this maps to the platform's replacement operation.
A new save uses exclusive hard-link publication so another creator cannot be
silently overwritten. Cancellation is checked before publication. Temporary
files are removed after failure; abandoned temporary files from process crashes
are ignored by the save list. Windows directory-flush support and storage-device
power-loss guarantees are outside the application's portable Rust guarantee.
The adapter does not claim protection against filesystem/hardware failure.
New-file publication requires hard-link support; NTFS was tested. Unsupported
filesystems return an explicit error without replacing an existing save.

Write tests cover exclusive publication, write/prepublication fault injection,
flushed successful writes, cancelled publication, a destination directory and a Windows sharing-locked
save. They check preservation of the last good bytes and temporary cleanup.

The pinned codec is the only new resolved dependency. BLAKE3 reuses the existing
locked `1.8.7` package. No engine or previously pinned version is upgraded.

## Verification and measurements

Measured on Windows x64 with Rust/Cargo 1.98.0 in the unoptimized debug profile.
The ordinary fixture has 78 units on 331 cells. The larger legal fixture has
2,048 units on 2,791 cells, including 128 active twelve-cell movement plans.
Twelve consecutive disk roundtrips were measured per fixture; these are observed
development-machine costs, not timing assertions or general speed guarantees.
With twelve samples, nearest-rank p95 equals the observed maximum.

| Phase (milliseconds, median / maximum) | Ordinary | Larger |
| --- | ---: | ---: |
| Synchronous capture, validation, size preflight and map digest | 1.303 / 1.964 | 20.280 / 38.365 |
| Encode and integrity digest | 0.937 / 1.737 | 5.726 / 11.695 |
| Disk write and file flush | 25.588 / 33.651 | 21.698 / 41.390 |
| Read | 0.188 / 0.304 | 0.267 / 0.521 |
| Decode, canonical check and structural validation | 2.299 / 3.425 | 15.722 / 17.525 |
| Isolated restore and derived-index rebuild | 1.778 / 2.763 | 28.024 / 45.378 |
| Uninterrupted authoritative tick | 0.055 / 0.127 | 0.250 / 15.337 |
| Restored authoritative tick | 0.010 / 0.047 | 0.148 / 16.137 |

Files were 31,649 and 214,639 bytes respectively. Whole-worker peak working
sets were 12,996,608 and 15,642,624 bytes; sampled private-memory maxima were
1,667,072 and 5,599,232 bytes. The PowerShell sampler polls every 10 ms; it can
miss short peaks and does not measure GPU memory or renderer overhead. Workers
hold the original state, owned snapshot, encoded/read buffers and restored state
during the measured roundtrip. The write/flush fixture measures disk phases
directly; native adapter publication was tested separately.

A separate real Bevy scheduler/ClockPlugin benchmark compares SaveLoadPlugin
disabled/enabled with no job active. Each row below spans three 1,000-frame
runs; ticking runs execute 1,536 ticks and compare exact resulting authority.
No worker starts and no serialization/hash executes in these idle adapter runs.
The larger adapter fixture has 1,078 units on 2,791 cells. This minimal-app
measurement excludes rendering and desktop input.

| Fixture/mode | Disabled ms/frame range | Enabled ms/frame range |
| --- | ---: | ---: |
| Ordinary paused | 0.411-0.448 | 0.481-0.511 |
| Ordinary ticking | 0.477-0.492 | 0.475-0.545 |
| Larger paused | 0.426-0.440 | 0.469-0.488 |
| Larger ticking | 0.463-0.474 | 0.502-0.515 |

The primitive 100-clock-read floor was 1.650 us median / 13.800 us maximum
(ordinary) and 2.150 / 7.100 us (larger); it is not an app idle-overhead claim.
Timing samples vary with scheduling, allocation and filesystem activity. The
apparently shorter restored tick samples do not establish a speedup.

The disk/process test has ten normal fixtures: partial movement, live combat,
Hold, Capture and Hold, moving and held relocation, live and terminal encounter,
temporary hierarchy/expiry with later ID allocation, and Army-authored delegated
Corps offensive execution with a designated reserve. Each writer saves to disk
and exits before two new readers load it. Each reader compares the exact saved
boundary and 140 subsequent same-tick commands/results and canonical states.
Two explicit external V3 fixtures save at ticks 100 and 300 and repeat the same
process proof: twelve fixtures and 36 child processes in total.

Raw work diagnostics are retained. All counters compare exactly except
`front_line_partitions`: dropping the derived sector cache causes cold-cache
partition computations after load. The Army case added one then two such
computations without any authoritative state, command, retry or other work
counter difference. No planner decisions or scheduling state are normalized.

Codec/adapter tests reject corruption, unsupported versions, hostile lengths,
duplicate map keys, map/content/actor mismatches, invalid graph IDs/factions and
cycles, dangling leases, illegal stacks and route cursors. Filesystem tests cover
failed writes/replacement, Windows sharing locks, cancellation and temp-file
collisions. App tests cover exactly-once admission, failed-load isolation,
stale jobs, repeated loads, input/cache clearing, terminal outcomes and deletion
of an old objective-demo source without recreating opening orders.

The final graphical save process ran the normal V2 encounter at speed 5, invoked
**Save Game**, named **Native Continuation**, confirmed **Overwrite save**, saved
tick 53 and exited with status 0. A distinct `cargo run -p ech_app` process opened
the main menu, invoked **Load Game** and **Load saved game**, and verified the
exact canonical checkpoint, paused tick 53, empty admission queue and calendar
13:15. After **Close** and ordinary **Resume**, state through tick 56 matched an
uninterrupted continuation. That process also exited with status 0.

Native capture measured 3.266 ms snapshot, 1.394 ms encoding and 5.660 ms
write/publication for a 46,812-byte file; isolated load measured 132.939 ms
including imported content reads. These are single observations. Seven rendered
captures were visually inspected: save/name, overwrite, saved notice, new-process
menu, load confirmation, paused notice and resumed battle. Capture timing waits
for settled UI. The clock now initializes from restored simulation time rather
than a provisional fresh clock, including while the modal blocks normal updates.

| Executed command | Final result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check @includedFiles` | Passed for all 33 `include!` targets, discovered with `rg --json 'include!' crates --glob '*.rs'` |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 1,366 passed, 0 failed, 6 opt-in/worker entries ignored |
| `cargo build --workspace --all-targets` | Passed |
| `cargo test -p ech_app macro -- --nocapture` | 30 passed |
| `cargo test -p ech_app overview -- --nocapture` | 22 passed |
| `cargo test -p ech_sim persistence -- --nocapture` | 6 passed |
| `cargo test -p ech_app save_files -- --nocapture` | Initial 7 passed; final added collision test also passed in the workspace suite |
| `cargo test -p ech_app save_load -- --nocapture` | Initial 5 passed, 1 opt-in ignored; later cases passed in the workspace suite |
| `cargo test -p ech_sim --test save_load_process -- --nocapture` | Ten fixtures, 30 fresh child processes passed |
| `cargo test -p ech_sim --test save_load_process external_v3_disk_process_frontline_continuation -- --ignored --nocapture` | Two V3 fixtures, 6 fresh child processes passed |
| `cargo test -p ech_sim --lib -- --ignored --nocapture` | Both existing external V3 defence regressions passed |
| `cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture` | Existing V3 movement/combat river regression passed |
| `cargo test -p ech_app measure_save_load_idle_and_tick_adapter_overhead --locked -- --ignored --nocapture` | Passed; 24 adapter samples recorded |
| `.\tools\measure_save_load.ps1 -TestExecutable E:\Project-Echelon\target\debug\deps\save_load_process-3a720832c834983f.exe` | Both 12-sample phase/memory fixtures passed |
| `cargo run -p ech_mapgen` | Passed; printed offline contracts, wrote no map assets |
| `cargo run -p ech_app -- --scenario=italy-encounter` with `ECH_SAVE_LOAD_PROBE=save` | Graphical disk save and process exit passed |
| `cargo run -p ech_app` with `ECH_SAVE_LOAD_PROBE=load` | Fresh main-menu restore and resumed continuation passed |
| `git diff --check` | Passed |

`@includedFiles` was populated from the exact resolved `include!` paths and saved
to ignored `target/save-load-v1/included-files.txt`; it does not include guessed
or generated source paths. The worker entrypoint remains intentionally ignored
for ordinary invocation and is invoked explicitly by its process parent.

Preserved pre-change binaries, traces and asset hashes were compared against the
final gameplay runners: all 1,803 V3 defence rows, both V2 encounter traces
(85/82 rows) and all three objective traces (601 rows each) match excluding
wall-clock timing. All 33 immutable V2/V3 asset SHA256 hashes match, with zero
missing or changed files. External V3 assets were available here; explicit V3
tests reject their absence instead of substituting V2 or generating content.

Raw saves, binaries, captures, traces and asset manifests remain under ignored
`target/save-load-v1`; they are not part of the delivered source. The native
test save remains in the normal AppData location for inspection. No existing
unrelated player save was replaced.

## Changed files

The delivery changes exactly these 26 files:

- `.gitignore`
- `Cargo.lock`
- `README.md`
- `crates/ech_app/Cargo.toml`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/simulation.rs`
- `crates/ech_app/src/save_files.rs`
- `crates/ech_app/src/save_load.rs`
- `crates/ech_sim/Cargo.toml`
- `crates/ech_sim/src/clock.rs`
- `crates/ech_sim/src/combat.rs`
- `crates/ech_sim/src/contact.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/offensive.rs`
- `crates/ech_sim/src/playable_encounter.rs`
- `crates/ech_sim/src/recovery.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/unit.rs`
- `crates/ech_sim/src/persistence.rs`
- `crates/ech_sim/src/state/persistence.rs`
- `crates/ech_sim/tests/save_load_process.rs`
- `docs/architecture.md`
- `docs/save-load-v1.md`
- `tools/measure_save_load.ps1`

## Limits

Version 1 loads only version 1 saves against exactly matching immutable content.
It makes no compatibility promise for arbitrary later gameplay-schema changes.
The format contains full authority for both factions and must remain on the host.
It must never be sent directly as a client visibility-filtered packet.

Native verification uses the existing Bevy probe approach to invoke real UI
handlers and inspect rendered captures. It does not establish a full desktop
mouse/keyboard playtest. Existing documented input-test limits remain in force.
