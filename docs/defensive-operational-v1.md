# Defensive Operational AI V1

Historical V1 report. [Defensive Operations V1.1](defensive-operations-v1.1.md)
supersedes its keyboard-primary UI, opt-in interactive default, 16-tick response
route budget and exclusions for local continuity/fallback. The verification
results below describe the original V1 baseline.

Project Echelon now has an opt-in, retained local defensive response planner in
`ech_sim`. It assesses danger, retains physical reserves, reinforces local
frontage, rotates depleted defenders after a replacement arrives, and can issue
bounded counterattacks through Offensive Execution. It does not alter combat
resolution, territorial capture rules, frontline geometry solvers or HQ movement.

## Player controls

Select a committed frontline, then use:

| Key | Action |
| --- | --- |
| F5 | Enable defence with Balanced / Auto / counterattacks allowed, or disable it |
| F6 | Cycle Conservative, Balanced, Active |
| F7 | Cycle Auto, 10%, 20%, 30% reserve power policy |
| F8 | Toggle counterattack permission |
| F9 | Print retained threat and response details to the diagnostic log |

These controls queue `GameCommand::SetDefensiveIntent` at the existing command
boundary. Selecting, inspecting or logging an operation cannot advance it.
The frontline inspector reports posture, reserve policy, available/target reserve
power, the strongest threat, response count, suspension and counterattack reason.
Controls are disabled while drawing/editing a line. Defence is initially off;
Auto is the default reserve policy once enabled. Existing scenarios and player
offensive plans are not automatically rewritten.

## Authority and retained state

`DefensiveOperation` is stored in `GameState`, keyed by `FrontLineOrderId`, with
stable owner `FormationId` and an explicit `UnitId` admission snapshot. Validation
reuses the existing capability/command-node owner validator. Execution does not
branch on Corps, Division, Regiment or other formation names.

The existing resolved `front_line_assignment_by_unit` selects the current
responsibility owner. An operation permanently drops a snapshot participant when
that participant leaves its effective operational membership or resolved source
responsibility. Later attachments require an explicit disable/enable to take a
new snapshot. Neither administrative parentage nor operational assignments are
changed. This permits future capable ad-hoc formations to use the same mechanism.
It does not implement a second, competing planner for each subordinate HQ.

New serializable types include `DefensiveIntent`, `DefensivePosture`,
`DefensiveOperation`, `DefensiveThreat`, `DefensiveReserve`, `DefensiveResponse`,
their lifecycle/reason enums and `DefensiveCommandResult`. Private retained state
includes exact retry observations, local territorial losses, manual-control
leases, response identities/counts, active mission indexes, coordinate
subscriptions and due timers. These participate in authoritative equality.
Coordinate-keyed maps use ordered-pair serialization, including JSON round trips.
No save format, network transport or Bevy-owned decision state is introduced.

## Threats and continuity

Assessment visits committed component frontage and indexed occupants in local
one-cell windows. The faction-aware observation adapter uses the same
Strength-scaled attack/defence values as combat. Threat concentration and actual
attack-admission odds are separate observations. Friendly units under manual
orders are excluded from available local defensive power.

Version 1 distinguishes pressure, depleted defenders, coverage gaps and recent
penetration. Ordinary balanced pressure is Watch. Hostile local attack power
above 150% of friendly local defence, or a defender below 30% Organisation under
pressure, is Serious; above 250% is Critical. A recent hostile capture makes a
local threat Serious; two nearby retained lost cells make it Critical. Both
explicit control changes and ordinary movement/combat-advance capture publish
losses. Friendly recapture removes a loss immediately; unrecovered loss memory
expires after 48 ticks.

Threats retain their local anchor, start tick, component affinity and peak local
displacement through elastic migration. They do not permanently compare against
the authored front. Lower severity must persist for 12 ticks before de-escalation;
renewed escalation clears that quiet interval. Expired quiet records are removed.
The retained depth is a bounded geometric observation, not a complete breach
width, neck-connectivity or logistical analysis.

## Reserves, reinforcement and relief

Reserve policy reuses `OffensiveReservePolicy`, but deliberately does not call the
offensive whole-Battalion count allocator. Defensive selection totals actual
manoeuvre defence power. Auto uses the existing posture policy percentages
(Conservative 30%, Balanced 20%, Active 10%). A lower 5-percentage-point band and
upper 10-point tolerance accommodate indivisible units and retain valid choices.
Thin frontage can correctly have a reserve deficit rather than lose its only
defender.

Selection and emergency donor checks require another eligible same-component
local defender and enough remaining local defence against observed pressure.
V1 never authorizes unsafe line stripping, even for Critical threats. Selection
does not refill during a Serious/Critical crisis; commitment also records a
12-tick refill delay. Identity is retained while valid and inside the policy band.

Reserves have real positions, component affinities, anchors and movement plans.
Staging keeps an acceptable current rear position; otherwise it considers local
friendly, traversable, non-contact, capacity-safe candidates within three cells
of the anchor. Geometric movement/locality ranking chooses at most four route
candidates. Actual routes use the existing friendly-only movement solver with a
16-tick horizon, including existing terrain and contact friction. This is bounded
reachability, not a complete response-time optimization.

Responses prefer a nearby reserve on the affected component, then another local
reserve, then a safe local surplus donor belonging to the same authority. They
do not redistribute the rest of the front. A Serious threat can retain one local
response; escalation to Critical allows a second. Monotonic source-scoped response
IDs and threat-lifetime counts suppress duplicate missions. Response history is
retained; active response and unit-mission indexes drive lifecycle/eligibility
work. `MovementPlanSource::DefensiveResponse` distinguishes these non-capturing
movements from deployment and player orders.

When a replacement physically reaches its target, a local unengaged depleted
defender can become the new reserve and move rearward. The replacement remains
on the line through a retention interval. No personnel/equipment replenishment or
extra recovery model is added. Failed or cancelled movement releases only owned
automatic work; changed hostile targets cancel the stale response.

## Counterattacks and Offensive Execution

Opportunity is evaluated separately from threat severity. This first bounded
implementation considers recently lost cells on the explicit primary component,
within three cells of the threat anchor, with at least two friendly territorial
neighbours. It ranks these local shoulders deterministically and considers at
most four. Only already adjacent, eligible reserve/safe-donor participants enter
the counterattack snapshot. Estimated attack/defence must meet 200%, 150% or 120%
for Conservative, Balanced or Active respectively. Actual execution also applies
the existing offensive posture readiness, coordination and exposure rules.

A successful proposal creates an ordinary offensive plan containing a friendly
anchor and one hostile objective. The new optional `OffensivePlan.participant_scope`
contains an explicit unit/anchor snapshot. Ordinary authored plans leave this
field absent and retain their original allocation. Scoped participants share the
single hostile objective; the existing execution assigns Hold/Attack/Support,
validates orders, admits shared combat and resolves its outcome. Exploitation is
disabled. Defensive planning never directly changes territory or topology.

The repository permits one offensive plan per source. An existing player plan
blocks an automatic counterattack. A completed automatic plan can be retired
when another defensive counterattack is proposed; its defensive response and
combat histories remain. Failed/paused plans are not silently recreated or
resumed. Existing explicit offensive reactivation remains necessary after failed
contact. Disabling counterattack permission pauses owned active counterattacks;
it does not cancel player attacks. Disabling the whole defensive operation or
deleting its source releases its automatic plans and movements.

## Components and manual priority

Every component can be assessed and reinforced. Reserve and response affinities
follow existing component identity, split parents, merge transitions and nearest
retained anchors. Invalid affinity does not erase independently valid components
or reset the operation's participant snapshot. Secondary containment receives no
offensive objective. Pending/unresolved topology suspends new defensive planning;
historical display geometry is never used as planning authority.

Manual Move, Advance and Attack remain authoritative. Entire Shift queues are
excluded. Shift-Move over an automatic defensive route starts a manual queue
without importing the old automatic destination. A rejected command leaves the
existing ownership intact. Active manual reserve power is unavailable to the
planner. After manual control ends, a 12-tick lease prevents immediate automatic
repositioning; a still-useful reserve position can then be retained. The frontline
deployer respects defensive missions and leases as well as offensive ownership.

## Work and verification

Coordinate subscriptions wake only affected sources; source/membership changes
and accepted order changes reuse the existing revision notifications. Timed
de-escalation, loss expiry and manual retention use an ordered due index rather
than polling every formation each tick. Exact retained input equality suppresses
unchanged retries. Local donor lookup uses the occupancy index, not a scan of the
enemy army. No full-map analysis is run by this planner.

`SimulationWorkDiagnostics` adds defensive reconsideration, assessed-frontage-cell
and route-request counters. Existing movement counters include actual search
nodes. Diagnostic counters are disposable and never influence commands. Tests
assert zero defensive reconsiderations/routes over a settled 80-tick interval and
over an unrelated distant event plus redundant wakeup.

Focused tests cover physical/stable reserves, donor safety on thin frontage,
ordinary pressure and escalation, loss memory/de-escalation, manual Move/Attack
and Shift, relief into a different physical reserve, source deletion, late
attachments, scoped counterattack combat, permission/odds/player-plan rejection,
unchanged topology during planning, split/merge continuity, JSON state/command
round trips, negative/extreme coordinates and deterministic cloned progression.
A headless Bevy test verifies keyboard input queues a command without mutating
the simulation. Final verification results are recorded below.

## Deliberately deferred and follow-up risks

- Broad penetration width/depth/neck analysis, marching counterattack assembly,
  and coordinated attacks along multiple shoulders. Current opportunity detection
  is restricted to adjacent attacks on recent losses.
- Separate boundary-gap classification, unsafe emergency donor doctrine, richer
  posture-specific reinforcement policy and higher-HQ reserve arbitration.
- Per-component dirty queues within one very long source. Current dirty work is
  source-local; exact observations and retained history still incur copying costs
  on that source. Large-battle profiling should precede further optimization.
- Clickable posture/reserve controls and richer per-response inspector browsing.
  The current UI uses keyboard controls and an explicit diagnostic dump.
- Supply, logistical isolation, surrender, pocket reduction, breakout, fallback
  lines, delay doctrine, strategic AI, logistics/replacements and networking.

Closed frontage remains a geometric fact, never proof of supply isolation.

## Changed files

| File | Change |
| --- | --- |
| `crates/ech_sim/src/defensive.rs` | Intent, rules, retained operational/observation state and serialization |
| `crates/ech_sim/src/state/defensive.rs` | Local assessment, reserves, responses, relief, counterattack admission and invalidation |
| `crates/ech_sim/src/state/defensive_tests.rs` | Seventeen deterministic simulation integration tests |
| `crates/ech_sim/src/state.rs` | State/command/tick integration, capture notifications, deployment/manual ownership |
| `crates/ech_sim/src/orders.rs` | Defensive intent command/result and movement provenance |
| `crates/ech_sim/src/offensive.rs` | Optional explicit participant/anchor scope on offensive plans |
| `crates/ech_sim/src/state/offensive_execution.rs` | Scoped allocation, shared hostile objective and local wakeup integration |
| `crates/ech_sim/src/diagnostics.rs` | Disposable defensive work counters |
| `crates/ech_sim/src/lib.rs` | Public defensive types |
| `crates/ech_app/src/frontline.rs` | F5–F9 input and a headless command-boundary test |
| `crates/ech_app/src/operational_ui.rs` | Passive compact defence inspection |
| `crates/ech_app/src/clock.rs` | Paused-command route/combat presentation invalidation |
| `crates/ech_app/src/toolbar.rs` | Existing offensive test fixture updated for the optional scope |
| `README.md` | Current status and controls |
| `docs/architecture.md` | Response-layer ownership and integration |
| `docs/prototype-scope.md` | Bounded defensive scope and historical-milestone clarification |
| `docs/defensive-operational-v1.md` | Implementation, limits, files and verification report |

No dependencies or pinned versions changed. No commit was created.

## Verification results

Final verification on 11 September 2026:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check` with all 18 Rust paths referenced by `include!` | Passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | Passed: 335 app, 43 core, 1 mapgen library, 476 sim; 855 total |
| `cargo test -p ech_sim defensive_ -- --nocapture` | Focused development checks; final full suite covers all cases |
| `cargo test -p ech_sim defensive_counterattack -- --nocapture` | Passed after wiring ordinary capture notifications |
| `cargo test -p ech_sim defensive_replacement -- --nocapture` | Passed, including physical arrival and a different reserve identity |
| `cargo test -p ech_app defensive_keyboard -- --nocapture` | Passed; input only queues authority commands |
| `cargo run -p ech_app` | Built, opened a responsive Project Echelon window and exited with code 0 after a normal window-close request |
| `git diff --check` | Passed |

There are 19 new tests: seventeen included simulation integrations, one local
negative/extreme-coordinate test and one headless Bevy command-boundary test.
Full test output is retained locally in
`target/defensive-v1-verification/workspace-tests.log`.

Intermediate checks caught missing new enum/struct integration, a Clippy map-entry
warning, missing ordinary-capture notification and a relief test that initially
waited less than the existing 14-tick contact-friction travel time. Those were
corrected and the full suite rerun. The earlier `cargo check -p ech_sim --all-targets`
and `cargo clippy -p ech_sim --all-targets -- -D warnings` development checks were
superseded by the passing workspace checks above.

Native startup/close was smoke-tested. Native visual interaction with F5–F9 and
sustained defensive gameplay were not manually verified; automated/headless
tests do not establish those results. No map-generation behaviour changed, so
`cargo run -p ech_mapgen` was not needed or run.

## Boundary confirmation

The defensive implementation contains no nominal-echelon behaviour switches.
Resolved source responsibility prevents competing defensive HQ control of the
same Battalion. All decisions and future-affecting memory live in pure Rust
authority. Planning uses focused local work, not whole-battlefield scans every
tick. Manual orders and complete Shift queues take precedence. Counterattacks
use the existing offensive/attack engine. The planner does not manufacture
frontage topology, and closed components acquire no supply/isolation effects.
