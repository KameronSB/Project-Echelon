# Objective-driven Frontline Orders v1 evidence

Normal play, using the unchanged checked-in Northern Italy V2 map:

```powershell
cargo run -p ech_app -- --scenario=italy-objectives
```

The [implementation report](../../docs/objective-driven-frontline-orders-v1.md)
describes the player workflow, exact rules, ownership contract and scope limits.

Authoritative comparisons execute the existing faction command boundary and
ordinary movement/combat. The comparable no-objective and Hold runs differ only
in the admitted Side A objective command. The Capture run starts from the same
scenario with an admitted Capture and Hold command. No evidence driver changes
unit positions, combat attributes, control or combat results.

Native captures use framework pointer/button input through production widgets,
map picking and command collection. They are not manual OS gestures. Camera-only
probe poses exercise the existing presentation controls; authoritative equality is
checked while paused at Macro, Formations and Tactical levels. Restart uses the
normal Restart encounter button and compares the full authoritative initial state,
empty command queue and reset objective authoring resource.

The resumed workspace did not retain the earlier ignored objective traces,
original local source archive or runner. Those historical claims are not used as
proof of this release. Fresh runs record tested source hashes, executable hashes,
exact commands, deterministic work and ordinary authoritative positions. Raw
logs and full per-tick traces stay outside the release under
`target/objective-frontline/fresh-authoritative-final-4/`.

The existing full V3 after-traces survive in
`artifacts/defensive-encounter-v1/after/`. They remain the immutable adequate,
gap and overextended comparison baseline. The accepted playable encounter's
retained authoritative summary, command feedback, final commander memory,
adaptation decision and work totals also survive. Its previous full headless
per-tick traces do not; exact equality to those missing rows is not claimed.
The fresh playable run independently repeats its complete trace and final state.
Every field retained in the accepted summary is compared exactly. In particular,
its curated decisions omit the commander's `friendly_positions` metadata, so
that unrecorded field cannot be compared to the historical summary. The complete
fresh decisions, including that metadata, are retained in the new evidence.

The eight checked-in V2 files match their existing HEAD Git blobs with the
repository's checkout filters applied. All 75 local V3 files match the retained
SHA256 asset manifest byte-for-byte. Fresh measurement records raw on-disk
hashes before and after running; no terrain assets are regenerated or edited.

Wall-clock samples cover `advance_one_tick` in the debug build. Command admission,
passive observations, index validation and trace writing occur outside those
samples. No other task-owned compiler, native application or encounter example
runs during the measured passes. These are comparable observations, not
performance guarantees or evidence of an optimisation.

Fresh authoritative evidence is in [authoritative-results.json](authoritative-results.json),
with [exact commands](authoritative-commands.json),
[tested source hashes](tested-source-sha256.json),
[asset hashes](assets-sha256.json) and
[V3 comparison](v3-comparison.json). All 182 Rust source hashes match the
successful required verification pass. The measurement driver and executable
hashes were recorded before the final sequential run.

| Run | Actual result through tick 600 | Tick median / p95 (microseconds) | Movement searches / visited nodes |
| --- | --- | ---: | ---: |
| No player objective | Target `(-2,-5)` has no eligible holder; all three frontage cells physically occupied | 53 / 1323 | 1 / 309 |
| Hold | Battalion 1004 physically holds `(-2,-5)` from tick 6; all three frontage cells physically occupied | 80 / 3756 | 1 / 39 |
| Capture and Hold | Real contact at tick 33; physical capture at tick 97; secured status at tick 98; Battalion 1006 still holds `(1,-3)` at tick 600 | 108 / 5250 | 54 / 1769 |

The sole final-position difference between the no-objective and Hold runs is
Battalion 1004: `(-3,-4)` without the point versus `(-2,-5)` with it. Mandatory
frontage holders 1001, 1002 and 1003 remain physically present. The 600-tick Hold
run admits one point-holder movement command, evaluates one candidate and retains
149 equivalent duties across both factions' point decisions. The opponent's
already-present holder accounts for 75 of the 150 total Hold reconsiderations.

The Capture run records 13 cadence reconsiderations, 54 ordinary offensive-plan
reconsiderations, seven candidate groups, 45 offensive path requests, 26 intent
writes and 112 identical intents avoided. It remains in Holding for 504 recorded
states, with no further offensive intent writes after the transition. The maximum
observed tick has ten movement searches and 1150 visited nodes. These are observed
global work counts; they are not a new per-query node guarantee or a claim that
the offensive executor admits only three commands per decision. At capture tick
97 the pending frontline projection reports `Waiting(SourceUnresolved)`; the
ordinary committed projection permits `Secured` at tick 98. The final securing
progress is 502 ticks, independently of scenario victory configuration.

Each objective case repeats all 601 observations, work deltas and complete final
authoritative state exactly. All map/OOB data remains unchanged, diagnostic reads
do not add planning work, and fresh restart restores the full initial state.

All 1803 non-timing V3 rows match the preserved baseline exactly. Final physical
coverage remains adequate `4/4`, gap `4/4` and overextended `3/8` with five empty
positions. The accepted playable cases retain contact/capture/outcome ticks
`36/68/84`, `37/65/81` and defender timeout `384`, respectively. At tick 25,
the ordinary tick-8 reinforcement still changes the observed defence from one
holder/power 10 to two/power 20 and changes the commander from Advance to
CommitReserve, admitting units 2004, 2005 and 2006. Outcome rules and deterministic
work totals match the retained accepted summary.

The failed pre-measurement CIM inventory attempt and the initial summary
comparison failure remain under ignored `target/objective-frontline/`. The latter
was caused by comparing a full fresh object to a historical object with omitted
metadata. No accepted baseline was edited. The final run uses ordinary
`Get-Process` inventory, records its driver before measurement and completes
all comparison guards successfully. Earlier measured sets and the first failed
native captures are preserved. After the production objective-picking and status
reason fixes and the probe-only camera/selection corrections, the final source
hashes match
`target/objective-frontline/checks-push-final-20261011/tested-source-sha256.json`.

All six final native jobs passed through their normal CLI scenarios. The
[native result manifest](native-results.json) records their exact commands,
separate evidence environment, exit codes, executable hashes and matching
source guards. The twelve lossless PNGs below were inspected, including all
three rendered Auto views. No manual OS gestures were used.

| Native run | Exit | Wall seconds |
| --- | ---: | ---: |
| Objective workflow, manual supersession, cancel and restart | 0 | 33.458 |
| Existing italy relocation | 0 | 37.027 |
| Existing italy normal-source input/hierarchy | 0 | 37.236 |
| Existing playable baseline | 0 | 16.284 |
| Existing playable reinforced | 0 | 15.948 |
| Existing playable fortified | 0 | 41.530 |

The [objective native trace](native/objective-trace.txt) first observes Hold
secured at tick 6. After the ordinary Edit objective action, it observes real
combat contact at the exact Capture target at tick 43, Holding at tick 99 and
Secured at tick 100, then at least twenty continuous secured ticks. This normal
UI sequence first executes Hold before editing to Capture and Hold; it has
different starting orders from the independent authoritative Capture comparison.

The production draft resolves exactly `(-2,-5)` and `(1,-3)`, retaining
Formation 110 and source 1 while queuing no commands until confirmation. The
occupied Capture target is picked beneath its counter without selecting that
counter. Paused Macro, Formations and Tactical views measure respectively
24, 64 and 112 logical pixels per microhex and retain the identical full
authoritative state and fixed target.

The probe explicitly selects physical Battalion 1005 through the existing
counter membership browser, presses Move and right-clicks a legal friendly
destination. Admission produces a Direct movement order and permanently releases
that participant. An ordinary visible OOB Formation 110 row selects the actual
formation; Front Line, Add objective and Cancel objective then clear only the
operation's owned tasks, preserving the exact later manual order. Restart
encounter restores the complete authoritative initial state, paused clock,
empty command queue and reset objective UI.

The [compact legacy assertions](native/legacy-regression-assertions.txt) retain
actual selection/Corps/Army and membership checks, real relocation travel,
in-transit cancellation and manual supersession. The three unchanged playable
native runs finish at attacker victory ticks 84 and 81 and defender timeout
tick 384; each uses the rendered Restart encounter button to restore its exact
initial state.

Three failed native attempts remain under ignored `target/` and are diagnosed
in the manifest. The first exposed counter interception of the new objective
draft; ObjectivePick now uses the existing bounded terrain ray picker while
preserving real panel blocking and all ordinary counter controls. The second
exposed a hardcoded probe scale assumption; camera-only poses now use actual
projected diameter, retaining real Auto hysteresis and state assertions. The
third used an optional physical-HQ helper backed by a disabled diagnostic cache.
Its empty eligibility/publication flags are not gameplay eligibility or visibility
claims: MicroCounterDiagnostics is opt-in and defaults disabled. Actual HQs are
visible in the final screenshots, and the separate legacy input probe enables
that cache and verifies physical HQ gestures. The final objective sequence uses
the normal typed OOB formation row. No production HQ controls were changed.

Reviewed screenshots:

- [Paused formation/frontline](native/01-paused-frontline.png),
  [Hold draft](native/02-hold-preview.png),
  [actual Hold](native/03-hold-secured.png).
- [Occupied Capture target draft](native/04-capture-preview.png),
  [actual capture and hold](native/05-capture-and-hold.png),
  [continued holding](native/06-held-operation.png).
- [Macro](native/06-zoom-Macro.png),
  [Formations](native/06-zoom-Formations.png),
  [Tactical](native/06-zoom-Tactical.png).
- [Later manual supersession](native/07-manual-supersession.png),
  [accepted cancellation](native/07-cancelled.png),
  [fresh restart](native/08-restarted.png).
