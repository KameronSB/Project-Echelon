# Formation Relocation and Deployment v1

Project Echelon adds an explicit formation relocation command to the existing
simulation command boundary. The accepted counter artwork, inspector-first
interaction, force views and hierarchy workflows remain the baseline.

## Preserved controls and regression baseline

The original implementation baseline was inspected before editing at Git revision
`3e88051d1160b9872511523eee0dbef1d487f72f`, including the root `AGENTS.md`,
architecture, command-input compatibility, force presentation, movement,
defensive deployment and encounter documentation. No nested `AGENTS.md` or
`AGENT.md` was present. That original starting Git worktree was clean.

The completion audit began at `648b11e` with existing uncommitted changes in
`ech_app/src/relocation.rs`, `ech_app/src/relocation_probe.rs` and
`ech_sim/src/state/relocation/tests.rs`; all were preserved. It found and fixed
one authoritative defect: appended manual group Move planning used relocation's
old queue tail, although admission replaced that automation. Allocation and
arrival estimates now use current physical positions, just like replacement.
Focused tests also verify the existing separate Battalion/HQ progress, physical
HQ availability and scale-correct destination gesture. This completes relocation
without repeating the accepted counter or inspector milestones.

| Input | Existing meaning retained |
| --- | --- |
| Plain left-click Battalion or physical HQ | Inspect/select that physical UnitId. |
| Completed unmodified HQ double-click | Select its represented formation through the canonical FormationId path. |
| Formation summary single/double-click | Browse exact local presence / explicitly select the whole formation. |
| Ctrl-left physical counter, OOB unit or inspector member | Toggle the stable physical UnitId once. |
| Ctrl-left formation OOB row | Toggle an eligible FormationId through canonical selection. |
| Shift-left | Retain the existing surface-specific add/toggle behavior; Ctrl takes priority when both are held. |
| Plain right-click | Existing contextual physical-unit movement/advance/attack. Selecting an HQ does not turn this into formation relocation. |
| Shift-right | Append the ordinary movement/advance waypoint. |
| Ctrl-right | Consume the hierarchy-intended gesture without movement and show the existing unavailable-attachment feedback. No runtime attachment command was found in the baseline. |
| Ctrl-HQ with an eligible selected Corps frontline | Existing direct-subordinate line-participation shortcut gets first refusal. |
| Box drag; Shift-box drag | Replace / add physical units; cancelled gestures issue no commands. |
| Middle-button pan and keyboard/wheel camera controls | Existing camera behavior; camera motion cancels pending counter clicks. |
| Create Corps / Form Army | Existing explicit hierarchy transactions; no reparenting by relocation. |
| Space; 1-5 | Pause/resume; existing simulation speeds. |

Tactical, Formations and Macro remain presentation-only views. Automatic
projected-diameter thresholds remain 72/88 logical pixels between Tactical and
Formations and 36/44 between Formations and Macro. Explicit overrides retain
Auto, Macro, Formations and Tactical. Physical HQs stay separate from Battalion
counts, local summaries do not become command rosters, and camera motion does
not alter effective membership.

The relevant pre-existing regression surfaces include:

- `selection`: exact physical selection, HQ double-click, modifier capture,
  cancellation and effective descendant selection.
- `oob_panel`: completed Ctrl workflows and combined terrain/OOB/inspector
  physical selection.
- `hierarchy_input`, `hierarchy_toolbar`, `toolbar_grouping` and `command_cards`:
  actual eligible sources, rejected mixed sources, paused admission, Corps and
  Army creation, and retained command-card access.
- `frontline`: Ctrl-HQ direct-subordinate assignment and shared UI capture.
- `macro`, `overview`, `counter_access` and `operational_ui`: exact membership,
  attachment/expiry, physical HQ exclusion, all three views, hysteresis and
  command-free browsing.
- Outstanding manual regression: macro-counter click opening its member list
  remains unconfirmed. Automated membership/view tests do not establish that
  exact desktop interaction; it is not a reason to redesign the inspector.

## Existing command and persistence boundaries

`ech_sim` owns commands, formation/OOB records, effective operational membership,
physical units, occupancy, movement, combat and deployment. `ech_app` owns
selection, previews, widgets and render caches. Faction commands enter through
`GameState::apply_faction_command` and ordinary authoritative admission.

Ordinary movement preserves stable UnitIds and rechecks occupancy/capacity at
each step. HQs use friendly-control movement. The existing stacking limit is
four points; current Battalions and physical HQs each cost one. Existing direct
player movement and queues take precedence over defensive automation. Plan
ownership must remain explicit after an early participant arrives.

The repository has serializable command/domain records and deterministic cloned
GameState continuation, but no complete save-file or replay transport. This
milestone does not add a second persistence framework or claim a complete
save/load workflow.

## Player workflow

Select one formation through its existing OOB/inspector formation action or
completed HQ double-click. In the contextual **Formation Relocation** panel,
choose **Reposition Formation**, click a loaded terrain cell for the physical
HQ destination, and choose one of the six explicit grid-facing buttons. Facing
is independent of camera rotation. Inspect the dashed proposed destinations,
HQ cross/facing arrow and formation areas, then **Confirm**. **Cancel preview**
or Escape discards only the draft.

Confirmation visibly queues authoritative revalidation, including while paused.
An accepted command does not move any unit until ordinary simulation ticks run;
Space resumes the clock. The panel reports participant arrivals and physical HQ
arrival separately. **Cancel relocation** releases a retained admitted plan.
Plain right-click continues to order physical units after leaving the preview.

Corps, Army and other unsupported levels explain the v1 scope and direct the
player to an eligible child Regiment, Brigade or Division. An eligible source
must be active, independently commandable and own an actual physical HQ.
HQ-less organic Regiments do not receive invented HQs or borrowed command-host
substitutes.

## Layout and admission

`GameCommand::RepositionFormation` carries a serializable proposal with stable
formation/unit identities, exact effective membership, physical HQ identity,
explicit facing, destinations, ordinary routes and observed order revisions.
The read-only preview and admission call the same deterministic planner.
Admission re-derives the whole proposal before any order, ownership or ID
allocator changes. Changed membership/HQ identity or a changed proposal requires
an explicit fresh preview. A preview is neither a reservation nor a promise.

The source HQ is fixed at the chosen destination. Effective descendants and
actual subordinate physical HQs are included once. Battalions belong to their
nearest actual Regiment; without one, their nearest actual Brigade or the
selected formation supplies the fallback cohort. Direct and ad hoc attachments
therefore remain actual members without fictional formation records.

Groups are ordered by stable FormationId. The common three-Regiment Division
gets three forward areas distributed across the requested facing, with coherent
nearby destinations inside each area's bounded Voronoi region. One group is
centred; two groups split across the facing; additional groups form further
rows of at most three. Subordinate physical HQs prefer the rear of their own
area. Existing role and friendly-movement restrictions still apply. This is a
default arrangement rather than an immutable ring or a requirement that every
Division contain nine Battalions.

V1 bounds are 64 physical participants, 16 groups, a radius-two candidate area,
4,096 visited route nodes per participant and 65,536 total route nodes per
proposal. The planner reuses the existing friendly-control deployment route
solver and its bounded detour corridor. It respects current terrain, hostile
occupancy, stack capacity and unrelated inbound destination reservations, and
assigns distinct participant destination cells. Greedy bounded allocation can
reject a layout that a wider or different search could find. Search-budget
exhaustion and failure to find a complete local deployment explicitly describe
that limit; neither proves global impossibility.

## Execution and ownership

Admission installs ordinary `MovementOrder` records with
`MovementPlanSource::FormationRelocation { plan_id }`. There is no teleport,
position write, combat immunity or synthetic arrival. Coherence applies to
destinations, not to a rigid marching pattern. Participants must be currently
eligible; existing engagement, routing, defeat and blocked-order restrictions
are not a new withdrawal mechanism.

The plan retains per-unit ownership through travel and arrival so frontline,
defensive, reserve, offensive and HQ automation cannot immediately overwrite it.
Completion requires every admitted participant physically at its own valid
destination; HQ arrival or an empty movement queue is insufficient. Completed
plans retain the player's hold until explicit cancellation or later accepted
manual supersession.

An accepted later manual Move, Advance, Attack, append or clear releases only
the admitted affected units. Rejected manual commands preserve their prior
relocation ownership. Released participants are retained as explicit history
and are never automatically reclaimed. The remaining plan is inspectable and
cannot report complete while an admitted participant is released or stalled.
Cancelling a plan clears only movement still owned by that plan, preserving
later manual orders and unrelated formations.

Cancellation stops at each participant's current occupied hex. Any unfinished
owned movement leg and its accumulated progress are discarded; no stale queue
or old position is restored. Once the lease is released, existing automation
may resume on ordinary ticks. Completed holds use the same cancellation policy.

Changed effective membership or HQ identity releases the old snapshot and its
owned routes; a fresh plan is required and new attachments are not silently
absorbed. Interrupted routes, contact, eligibility loss or a destination losing
friendly control produce inspectable stalled reasons. V1 performs no automatic
route repair or target oscillation. Normal movement retains its existing
capacity-block retry behavior.

The state labels have these meanings:

| State | Meaning |
| --- | --- |
| Queued | Confirmation awaits the existing next-frame command boundary, including while paused. |
| Accepted | The entire proposal was revalidated and ordinary movement orders installed; no immediate physical movement. |
| Moving | At least one retained participant is still travelling to its stable assignment. |
| Stalled | A participant was interrupted, became ineligible, lost a valid destination, or was released by membership change/manual supersession; inspect its reason. |
| Completed | Every admitted participant physically occupies its valid destination; the explicit player hold remains. |
| Cancelled | Only this plan's remaining leases/routes were released at current occupied cells. |

Queued and Accepted are command feedback; the retained plan owns Moving,
Stalled, Completed and Cancelled. The inspector counts Battalions from the
admitted role snapshot, with source HQ and any subordinate HQs reported
separately. A removed participant cannot silently shrink the denominator into
an apparent completion.

Proposal counters report candidate cells, route requests and visited nodes
separately from ordinary movement execution. Preview planning runs on explicit
destination/facing changes and admission, not each render frame. Progress reads
perform no routing. Fully released historical plans do not retain active
per-tick ownership work. Bevy owns only draft/panel/mesh caches.

## Defensive regression launches

The existing finite encounters use the existing local V3 package; they do not
regenerate maps or install an opponent planner. Their exact commands are:

```powershell
cargo run -p ech_app -- --scenario=italy-v3-defence-adequate
cargo run -p ech_app -- --scenario=italy-v3-defence-gap
cargo run -p ech_app -- --scenario=italy-v3-defence-overextended
cargo run -p ech_sim --example defensive_encounter -- --case=adequate --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/formation-relocation-v1/adequate.csv
cargo run -p ech_sim --example defensive_encounter -- --case=gap --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/formation-relocation-v1/gap.csv
cargo run -p ech_sim --example defensive_encounter -- --case=overextended --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/formation-relocation-v1/overextended.csv
```

The package at `map-generation/output/northern-italy-v3` is a pre-existing
ignored local output. Missing assets must be reported, never regenerated or
silently replaced for this verification.

## Baseline defensive verification

Before simulation edits, the three 600-tick headless commands above ran against
the current freshly built source with exit code 0. CSVs, logs and a copy of the
baseline runner are retained locally in `target/relocation-checks/baseline/`.
The final `(required, occupied, incoming, empty)` physical-position tuples were
`(4, 4, 0, 0)` for Adequate and Gap and `(8, 3, 0, 5)` for Overextended. The latter
count is the evolved 600-tick frontage, not its six initial positions.

## Completion verification, 4 October 2026

The final source passed the following commands. Logs and exact argument vectors,
including all 31 directly formatted `include!` files, are under
`target/relocation-completion/checks/`; the durable
[results manifest](../artifacts/formation-relocation-v1/results.json) includes
those vectors and exit codes.

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check` plus all 31 included-file paths in the manifest | Passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 1,284 passed, 0 failed, 3 existing external-V3 tests ignored |
| `cargo test -p ech_app macro -- --nocapture` | 30 passed |
| `cargo test -p ech_app overview -- --nocapture` | 22 passed |
| `cargo test -p ech_sim relocation -- --nocapture` | 24 passed |
| `cargo test -p ech_app relocation -- --nocapture` | 9 passed |
| `cargo test -p ech_sim group_ -- --nocapture` | 15 passed |
| `cargo build -p ech_app` | Passed; ordinary default executable rebuilt |
| `git diff --check` | Passed |

Workspace totals are 571 app, 70 core, 2 mapgen and 641 simulation passes.
The full suite includes selection, hierarchy commands, counter membership,
three-level zoom, ordinary movement/combat and defensive regressions. The new
manual-group-append regression first failed (66/54 versus 6/30 estimated ticks),
then passed after the one-arm movement-source correction. Partial group/attack
admission, defeated participants and superseded completed holds are covered.

Other authoritative relocation cases cover three-Regiment physical arrival,
irregular Brigade/Regiment sizes, real subordinate HQs, effective attachments
and expiry, all six facings, legal map edges, blocked terrain/capacity, bounded
unreachable/budget failures, authority, forged/stale previews, exact rejected
state equality, cancellation, interruption and defensive/HQ automation priority.
Commands and retained relocation records round-trip through existing serde;
continuation is compared with a cloned GameState. There is no complete save-file
facility, so this is explicitly not a full save/load test.

Defensive verification used the existing local V3 package only. These commands
passed:

```powershell
cargo build -p ech_sim --example defensive_encounter
target/debug/examples/defensive_encounter.exe --case=adequate --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/relocation-completion/defensive/adequate.csv
target/debug/examples/defensive_encounter.exe --case=gap --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/relocation-completion/defensive/gap.csv
target/debug/examples/defensive_encounter.exe --case=overextended --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/relocation-completion/defensive/overextended.csv
python tools/analyse_defensive_encounter.py target/relocation-checks/baseline target/relocation-completion/defensive --output=target/relocation-completion/defensive/comparison.json
cargo test -p ech_sim defensive_encounter -- --nocapture
cargo test -p ech_sim defensive_encounter_italy_v3 -- --ignored --nocapture
cargo test -p ech_app defensive_encounter -- --nocapture
cargo test -p ech_app defence_ -- --nocapture
```

All 1,803 snapshots match the pre-relocation baseline in every non-timing field.
The focused filters passed 6 (+2 ignored), 2 explicitly enabled, 4 and 7 tests,
respectively. No maps, scenario forces or dependency versions changed.

## Native movement evidence

The standard executable ran the unchanged Northern Italy **V2** scenario:
`target/debug/ech_app.exe --scenario=italy`. The relocation route passed
29 checkpoints, exited 0, and took 35.1846769s. The same executable
passed the existing normal-Italy selection/hierarchy route: 23 checkpoints,
exit 0. Both were launched with `Start-Process -WindowStyle Hidden -PassThru -Wait`;
the child exit codes were checked explicitly. Capture switches were respectively
`ECH_RELOCATION_CAPTURE=target/relocation-completion/native-relocation-final` and
`ECH_COMMAND_INPUT_CAPTURE=target/relocation-completion/native-regression-final`
with `ECH_COMMAND_INPUT_NORMAL_SOURCES=1`. These switches are diagnostic only.

The relocation route double-clicked the physical 2nd Division HQ, opened
**Reposition Formation**, selected an invalid destination and read its rejection,
cancelled the draft with Escape, then chose HQ `(-9,-3)` and grid facing **E**.
**Confirm** travelled through the real command queue and authoritative admission
while paused. **3** and **Resume** advanced the ordinary simulation clock.
The HQ was first observed arrived at tick 31; all nine Battalions
and the HQ were first observed at their exact destinations at tick
77. Their three actual Regiment cohorts remained intact.

A second confirmed plan physically advanced before **Pause** and
**Cancel relocation**. Assertions compare all physical unit records and the OOB
at cancellation, check that only this plan's routes/owners were cleared, and
continue checking that no stale route returns. A third plan yields the physical
HQ to an ordinary single-unit right-click order and never reclaims it; formation
reinspection shows its retained stalled reason.

| Evidence | Meaning |
| --- | --- |
| [Preview](../artifacts/formation-relocation-v1/preview.png) | Exact proposed destinations, existing HQ, three actual Regiment areas and explicit grid-facing buttons. |
| [Travel](../artifacts/formation-relocation-v1/travel.png) | Ordinary physical movement; separate Battalion and HQ progress. |
| [Final deployment](../artifacts/formation-relocation-v1/arrived.png) | 9/9 Battalions plus HQ at their retained legal destinations. |
| [Rejected destination](../artifacts/formation-relocation-v1/rejected.png) | Invalid proposal, reason shown, confirmation unavailable; authoritative state unchanged. |
| [In-transit cancellation](../artifacts/formation-relocation-v1/cancelled.png) | Actual positions retained and owned unfinished movement stopped. |
| [Manual override](../artifacts/formation-relocation-v1/manual-override.png) | Released HQ remains outside relocation ownership after further ticks. |

The [authoritative trace](../artifacts/formation-relocation-v1/authoritative-trace.csv)
records physical coordinates, exact destinations, stable IDs/cohorts, plan and
participant states, ownership and ordinary movement source. The
[assertions](../artifacts/formation-relocation-v1/assertions.txt) and
[results](../artifacts/formation-relocation-v1/results.json) support the screenshots;
preview images alone are not movement proof. Renderer-frame sampling may skip
intermediate ticks. Native captures were visually inspected and losslessly
converted to PNG without changing their pixels.

Input provenance is **framework-injected cursor/ButtonInput** through production
Bevy picking, buttons and command dispatch. No positions/orders/clock values
were assigned by the probe. This is not a manual OS mouse test. The regression
route covers Ctrl HQ selection, stable selection across all three views and
resize, exact membership, Create Corps, Form Army and the existing guarded
Ctrl-right gesture. The unconfirmed manual macro-counter-click/member-list
interaction remains on the checklist above.

Production UI preview times were **12971 / 10922 / 9725 microseconds** in the debug build.
Each visited 172 candidate cells and ran 10 route searches, with **691 / 553 / 531**
visited route nodes. This measures explicit CPU planning, not rendering, GPU
time or movement execution, and is not a cross-machine performance claim.
The deterministic fixture separately checks zero new movement searches during
240 ordinary relocation/hold ticks. Camera-only and idle UI updates do not replan.

## Five-step manual test

Recommended launch from the repository root, using the tested Northern Italy V2:

```powershell
cargo run -p ech_app -- --scenario=italy
```

1. While paused, click **A 2nd Infantry Div.** in the OOB, or double-click its
   physical HQ. Confirm the inspector shows the whole formation and nine Battalions.
2. Click **Reposition Formation**, then a hostile/impassable HQ destination.
   Read the reason; **Confirm** is disabled. Click **Cancel preview**.
3. Click **Reposition Formation** again, choose friendly HQ cell `(-9,-3)`
   (hover shows axial coordinates), then **E**. Inspect dashed destinations and
   the three Regiment areas; click **Confirm**. Escape also cancels an unconfirmed draft.
4. Click **3**, then **Resume**. Watch actual counters travel and wait for
   **Completed**, **Battalions: 9/9 arrived**, and HQ arrival. Click **Pause**.
5. Create and confirm another nearby valid relocation. Click **Resume**, allow
   physical movement, then **Pause** and **Cancel relocation**. Units retain their
   current occupied cells; no old orders are restored.

No capture environment variables are required. Corps/Army-wide relocation,
automatic repair, rigid marching geometry and a full save-file facility remain
outside v1. A bounded failure requires a different destination or fresh plan.
No counter redesign, map regeneration, opponent AI or river work was added.

## Files changed in this completion audit

This is the delta from `648b11e`, including the preserved starting uncommitted
work. The earlier authoritative command/UI implementation was already in that
revision. Nothing was committed, reset, pushed, merged or discarded.

- `crates/ech_sim/src/state.rs`: appended manual group planning starts from
  physical positions when superseding relocation.
- `crates/ech_sim/src/state/relocation/tests.rs`: preserved manual-group,
  partial-admission, defeat and completed-hold lifecycle regressions; formatting.
- `crates/ech_app/src/relocation.rs`: preserved HQ availability, separated
  progress and logical-pixel input changes; added focused tests and truthful
  cancelled-plan presentation without nonexistent outlines/active progress.
- `crates/ech_app/src/relocation_probe.rs`: preserved and executed real-travel
  cancellation, position/ownership checks and subsequent non-reclamation checks.
- `docs/formation-relocation-v1.md`: current contract, verification and manual test.
- `artifacts/formation-relocation-v1/README.md`
- `artifacts/formation-relocation-v1/travel.png` (new)
- `artifacts/formation-relocation-v1/arrived.png`
- `artifacts/formation-relocation-v1/cancelled.png` (new)
- `artifacts/formation-relocation-v1/manual-override.png`
- `artifacts/formation-relocation-v1/authoritative-trace.csv`
- `artifacts/formation-relocation-v1/assertions.txt`
- `artifacts/formation-relocation-v1/results.json`

Raw logs, captures, runners and the starting-worktree patch remain local under
ignored `target/relocation-completion/`. The refreshed `preview.png` and
`rejected.png` captures are byte-identical to their checked-in images and have
no file delta.
