# Corps/Army compatibility for River Crossing Mechanics v1

Use **Main Menu -> Scenarios -> Developer / Legacy -> Northern Italy V2 - Command
sandbox -> Start Game** for command experiments. The existing `--scenario=italy`
alias starts that same multi-formation sandbox. The balanced encounter roster
has not been enlarged.

| Side A source | FormationId | Physical HQ UnitId | Manoeuvre Battalions |
| --- | --- | --- | --- |
| A Independent Regiment | 112 | 1190 | 3 |
| A Independent Brigade | 115 | 1290 | 4 |
| A 2nd Infantry Division | 130 | 1490 | 9 |
| A 3rd Infantry Division | 140 | 1590 | 9 |

A 1st Infantry Division (`110`, HQ `1090`) starts with defensive
responsibility. Its existing **Defence: Enable / Disable** control releases
that responsibility explicitly; pausing does not. Hierarchy eligibility and
minimum-source rules are unchanged.

## Working controls

1. Select physical HQ `1190`, then Ctrl-left HQs `1290` and `1490`. Ctrl-left
   again removes just that HQ; another Ctrl-left adds it again. Physical HQ
   selection remains a stable UnitId roster until command submission resolves
   each HQ to its represented FormationId.
2. Use **Inspect -> Create Corps** in the retained command toolbar (scroll
   within that panel if needed). The queue message precedes admission; success
   selects the new Corps and creates exactly one physical HQ. Its effective direct children
   are exactly `[112, 115, 130]`. Original administrative parents, Regiments
   and Battalions remain intact.
3. Select the new Corps HQ. Add HQ `1590` with Ctrl-left, or open **OOB** and
   Ctrl-left **A 3rd Infantry Division** while retaining that physical Corps
   HQ selection. Use **Form Army**. It preserves the existing Corps, creates
   one new Corps containing exactly `[140]`, then creates one Army HQ. The
   Army has exactly those two Corps and 25 unique manoeuvre Battalions.
4. The same command boundary admits legal transactions paused or running.
   Player-bound fixtures reject opponent sources. The existing unrestricted
   command sandbox permits either faction separately and advertises no fixed
   player side; this policy is preserved. Mixed-faction, incompatible raw
   sources, operational conflicts and
   directly commanded runtime-Corps children remain rejected. An ancestor and
   descendant count once under existing effective-membership normalization.
   Ctrl-right reports the existing hierarchy guard and never becomes Move.

The toolbar now reports **Create Corps queued for authoritative admission** /
**Form Army queued for authoritative admission**, admitted Corps/Army totals,
or the existing concrete rejection reason. No hierarchy/editor feature,
echelon exception or weaker validation was added.

## Verification provenance

`cargo test -p ech_app hierarchy -- --nocapture` includes legal sandbox
transactions through retained toolbar controls for both clock states, exact
child/roster/HQ checks, unchanged source units and movement intents, repeated
frame/click handling, faction failures, pending-command revalidation and
effective-assignment expiry.
Executed on 12 October 2026: **17 passed**, including the OOB pointer and
paused/running transaction regressions.

`cargo test -p ech_sim --test hierarchy_save_process -- --nocapture` executes
actual Corps and Army transactions before saving. Each writer exits, then two
fresh reader processes restore only immutable V2 map content plus the saved
snapshot; readers never invoke a scenario constructor. They compare exact
canonical boundaries and 24 continuation ticks, retain unique HQs and 25
Army Battalions, and reject repeated/unauthorized hierarchy commands. This is
a persistence fixture; its test-only content fingerprint is not a player save
binding.

`cargo test -p ech_sim --test hierarchy_save_process
hierarchy_v3_rivers_corps_and_army_exit_load_in_fresh_processes -- --ignored
--exact --nocapture` repeats both transactions using the existing validated
V3 package and canonical river index. `ECH_V3_ASSET_DIR` may identify that
package. Missing V3 assets fail explicitly. Readers use `restore_with_rivers`
and check the exact v1 tuning/binding; legacy readers use the version 1
river-off restore. No map assets are generated.
Both process suites were executed: the ordinary V2 case passed, and the
explicit ignored V3 river-on case passed (**1 test**). Each covers Corps and
Army saves with a writer exit and two independent readers.

The opt-in existing native probe uses
`ECH_COMMAND_INPUT_CAPTURE=<evidence directory>` and
`ECH_COMMAND_INPUT_NORMAL_SOURCES=1` with the V2 command sandbox or V3 River
Crossing Sandbox v1 (`--scenario=italy-v3-rivers`). It retains
ordinary scenario positions and defensive responsibilities. Framework
ButtonInput/Window cursor press-hold-release gestures select the first three
HQs, create a Corps, add the fourth source through a real OOB row, and form an
Army while the rendered Resume/Pause controls run the clock. Browser search
preparation is presentation-only. Zoom/scale sweeps compare retained logical
selection and cache work. These are framework inputs through production
handlers; they do not establish desktop/OS mouse gestures. Captures and raw
logs belong under `target/river-crossing-v1`, not in version control.

The final V3 river-on native route exited successfully with **24
checkpoints**. Evidence is in `target/river-crossing-v1/hierarchy-native-final.log`,
`hierarchy-native-final/assertions.txt`, `hierarchy-native-final/frame-times.csv`
and `hierarchy-native-final/step-09.ppm`. It used
HQs `[1190,1290,1490,1590]` without a fixture replacement. Corps `20049` / HQ
`2591` admitted while paused. After the rendered Resume control advanced the
ordinary authoritative clock from tick 0 to tick 1, Army `20050` admitted
with the clock in RUNNING at speed 1. Exact source HQs, Battalions, orders,
UnitIds and OOB remained intact before the Army click. The visible inspector
reported 25 unique Battalions and feedback
reported two Corps, one new. Physical units changed `78 -> 79 -> 81` and HQs
`10 -> 11 -> 13`. Seven zoom/resize checkpoints retained exact selection,
cache generations and zero camera source visits. The capture shows game time
00:15 and RUNNING, with 25 Battalions physically idle and zero moving. The
separate fresh-process tests also verify the subsequent 24-tick continuation.

The scenario browser regressions cover open, cancelled replacement and Back
without resetting progress, then a confirmed switch that clears runtime
Corps/Army IDs and client selection. River-on scenarios use the same
hierarchy commands and effective-membership authority; rivers do not change
command capability or administrative membership.
