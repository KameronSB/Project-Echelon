# Project Echelon · Artillery and Fire Support V1 verification

[Walkthrough and screenshots](artillery-fire-support-v1.md) · [Command and AI rules](artillery-command-v1.md) · [Commands](evidence/artillery-fire-support-v1/commands.md) · [Changed files](evidence/artillery-fire-support-v1/files.txt) · [Observed results](evidence/artillery-fire-support-v1/observations.json)

Development branch `Artillery-Fire-Support-V1` starts from `52ee427fb32ed25157adfa9f4b578b885ea95b5c`. Main had integrated Specialised Battalion Roles V1 in PR #18. The merged tree and delivery tip `0530248` both resolve to tree `0c898d2750e49cbc629478379d42fa18b5ac1b90`. The former feature ref was absent. The final code commit is `cd863ad`. No changes to map assets, dependencies, existing save files or the original sandbox roster. A pre-existing whitespace-only working edit in `crates/ech_app/src/presentation_probe.rs` was left out of staging and formatting.

## Results

Windows x86-64, Rust 1.98.0, Bevy 0.20.0. The external Northern Italy V3 package was already installed. Each file exercise used an isolated directory. The desktop attempt and native input traces are distinguished below.

| Check | Outcome |
| --- | --- |
| Formatting | Workspace check and direct Rust 2024 format check for 41 included sources in a detached checkout of the code commit |
| Workspace | All-target check and all-feature strict Clippy passed. The mapgen binary printed its read-only usage and contract information. The standard suite reported 2,059 passing tests and 179 ignored across 58 result lines |
| Client | Macro filter 41 passed. Overview filter 32 passed and one opt-in ignored. Guided and redeployment filter 18 passed. App opt-ins 34 passed, including all 101 paused openings and ordinary Free Play reset |
| Release opt-ins | 154 passing results including child test output. The strategic run passed 14 parent tests and two child invocations. The separate corridor comparison passed |
| Legacy | Previous V3 traces matched exactly for three 600-tick cases, each repeated twice. The baseline 100-Division checkpoint continued for 256 ticks from tick 24 with the same final state and all 1,000 arrivals |
| Artillery | Both factions, all four classes, multiple simultaneous engagements, finite stores, operational gun losses, staffing, supply, deployment, lawful reassignment, timed return, AI and fresh-process replay passed |
| Renderer | Ten artillery guides, eight earlier role guides, eight transport guides and three additional lessons completed through native controls. All ten country movement and selection cases, two wheel runs and the V2 overview probe passed |

Test filters overlap. The counts above are per invocation. Fresh-process workers run under the parent tests. The legacy fixture writer was excluded to preserve its inputs. The non-client opt-in command also filtered legacy timing-only names. The release build emitted 31 unused-code/import warnings in the client, including debug-only probe helpers. The required all-target strict Clippy run was clean. The existing V3 river diagnostic still reports 66 unresolved candidate sides with mandatory Po topology complete.

## Simulation checks

The shared loss budget receives bounded power from committed physical Battalions on each side. Indirect sources never enter the engagement, occupation or advance rosters. The admission tests compare unsupported and supported direct losses, mixed policies, overlapping targets and changing command recipients. Both sides run as attacker. A fresh child process loads a V18 opening and compares every checkpoint in the remainder of the run. [Integration tests](../crates/ech_sim/tests/artillery_fire_support.rs)

The material tests check a low crew, no guns, depleted magazines, isolation and reconnection. Gun losses carry fractional damage. Restoring personnel cannot restore equipment. Supply conversion debits a real delivery, and the load checks reject a balanced but impossible replenishment beyond the completed supply cycles. The check bounds deliveries without reconstructing historical routes. The ordinary infantry path continues to encode earlier formats. Active historical tactical policies, previous opponent and handoff fixtures and supply-bound continuations ran in the release opt-ins.

The original 192-tick group admission horizon remains in force. Six super-heavy mountain edges cost 216 ticks. The updated movement test requires a rejection with no player hold, then checks five legal edges, transport and reload on both sides. The route experiment found that narrower search corridors lose reachable destinations on a map with a gap. No corridor restriction was added.

The browser test explicitly checks the V3.1 opponent's internal version 4 in the allocation exercise, version 3 for existing adaptive exercises and version 2 for legacy ones. The first run assumed every non-legacy opponent was version 3. The corrected check also verifies the presence or absence of all four artillery classes for both factions at every opening.

## Native input evidence

The opt-in driver supplies cursor positions and button edges to the normal UI and map input systems. It selects the rendered browser rows, plays at the normal command boundary and requires real simulation observations. The save probe supplies the test name directly to the dialog model. It clicks the rendered save, load, file and confirmation controls. The actual file contained 103,398 bytes. Loading replaced the session at tick 164, matched the canonical digest and fired the next pulse at 168. The guide stores no progress in the save.

| Production pointer path | Country A | Country B |
| --- | --- | --- |
| Division on a Corps line | Capture 86, held 134 | Capture 88, held 136 |
| Division without a line | Capture 86, held 134 | Capture 84, held 132 |
| Stacked HQ selection | F130 captured 180, held 228 | F210 captured 84, held 132 |
| Single, box, clear, double-click and return control | Capture 86, held 134 | Capture 84, held 132 |
| Ten-member strategic move and Resume plan | Assembled 75, held 123 | Assembled 48, held 96 |

Each attack receipt identified exactly ten members. Selection and pre-tick admission preserved the physical positions. The wheel went from Tactical through Regiment, Division and Corps to Regional and back on each side with the same selection and simulation state. The separate V2 capture exercised dense overview, local breakdown, terrain-only and return to the close view. The original redeployment race ended once without a final observation while other desktop probes were starting. Fresh release and debug runs passed all six observations at ticks 108 and 114. The driver observes outcomes, so the rendered completion tick can fall after the event.

The first mirrored trial exposed two probe errors. The old Side A stacked test sought a stack on F110. It also failed unchanged on the retained pre-feature debug executable. F130 shares the new Corps HQ cell on A, while F210 does on B. The Side B rectangle originally projected Side A cells behind the HUD. The revised debug-only probe selects the actual shared HQ and projects the drag and clear within the correct country. All four affected paths were rerun.

Windows Computer Use selected only the newly launched passive game by its exact process path. A screenshot-bound OS click selected U1090 on (−5, −1), as recorded by the game. The next capture showed another window. Desktop input stopped there and only the temporary test worker was closed. The subsequent movement and box gestures are verified by in-client pointer injection. Full end-to-end OS automation was not established.

## Review and ownership

The model list supported `gpt-6.3-astra` with high reasoning effort. Four specialists used those settings, without fallback or nested delegation. They audited in parallel before editing in isolated worktrees. The lead integrated reviewed changes on the development branch.

- **A** defined the four capabilities, typed establishments, material costs and losses. Added fresh-process and authority tests and fixed stale commitments and invalid refill admission.
- **B** retained physical centres, indexed loaded macro membership and scheduled readiness. Measured the headless workload matrix and six-role controls.
- **C** extended effective support relationships, bounded estimates and V3.1 reserve assignment. Built and verified the ten simulation openings.
- **D** implemented counter symbols, retained inspector controls, range geometry and client scale fixtures. Independently confirmed the two guide distances using haversine calculations on the V3 CSV.
- **Lead** defined the integration contracts, pulse allocation, V18 boundary and Free Play roster. Implemented the browser lessons, matching saved-session resumption and probe corrections. Ran and reviewed final verification, captured evidence and prepared the branch.

Review found that losing the last eligible participant in one command could leave stale supporting guns during a continuing battle. The fix rechecks that battle immediately and handles direct admission, withdrawal, HQ loss, handoff and manual overrides. It also refreshes withdrawal recovery eligibility. Other findings led to a supply-cycle limit on restored ammunition, an effective-descendant check on returning heavy artillery, clearer policy tooltips and a distinct unassigned inspector reason. The independent reviewer checked the integrated corrections.

## Performance

The [headless tables](evidence/artillery-fire-support-v1/headless.md) report all 16 paired workloads including memory, tick percentiles, admission, executed work, reserve returns and limitations. The [final executable reruns](evidence/artillery-fire-support-v1/confirmed.json) matched all 16 reference digests, outcome fields and artillery counters. At 20,000 units the battle fixture ran 1,000 simultaneous fights. Each support query visited four candidates. The mass movement fixture assembled all 20,000 units at tick 144. The mixed workload completed at 209. The slowest active mixed tick took 90.92 ms.

The six-role control retained all 7,361,893 route node visits at admission and performed no route searches during execution. Active p99 rose from 59.70–71.75 ms in the two baseline runs to 77.36–90.10 ms in the two control runs. The control, including the new geography index, used 22.7 MiB more peak working set on the 858,000-cell fixture. The index allocation was not measured separately. The workload ran alongside other project work. These observations do not isolate causation or establish a speedup. The 20,000-unit bottleneck remains.

## Native rendering and zoom

Each Windows release run covers 900 frames at 1920 × 1080 with 368 delivered simulation ticks. The native artillery mix has one HQ, one artillery Battalion and eight manoeuvre Battalions per Division. The four classes are equally represented. A fixed script exercises strategic, operational, tactical and crowded views, repeated wheel input, selection, a burst of movement orders, assembly and combat. Of all counters, 48% use strategic transport. This synthetic scale fixture is separate from the V3 gameplay checks. Each workload uses one rendering run per scale. Comparisons use the same script and display size. [Native samples, frame and tick distributions, work counts and hashes](evidence/artillery-fire-support-v1/native.json)

| Units | Strategic FPS | Operational | Tactical | Crowded | Wheel | Active movement | Combat | Admission ms | Peak MiB |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 263.6 | 246.0 | 240.5 | 243.4 | 163.2 | 121.5 | 185.7 | 25.7 | 816.7 |
| 5,000 | 225.5 | 170.2 | 189.6 | 182.4 | 86.8 | 53.1 | 100.4 | 102.9 | 898.4 |
| 10,000 | 177.2 | 131.2 | 171.2 | 145.7 | 57.2 | 28.9 | 66.3 | 216.2 | 993.2 |
| 20,000 | 143.3 | 112.9 | 139.4 | 114.2 | 49.2 | 17.6 | 40.0 | 411.1 | 1,136.9 |

Latency in milliseconds, in p50 / p95 / p99 / maximum order. The active movement phase has 36 frame samples. With short phases p99 can coincide with the maximum. Memory is the peak sampled process working set. Admission is a separate single-frame cost of issuing the batch.

| Units | Active movement frame | Active movement tick | Wheel frame | Combat frame |
| ---: | --- | --- | --- | --- |
| 1,000 | 6.93 / 15.30 / 17.36 / 17.36 | 0.40 / 1.83 / 2.29 / 2.29 | 5.78 / 7.85 / 18.55 / 18.55 | 4.60 / 8.05 / 9.08 / 9.08 |
| 5,000 | 15.98 / 39.94 / 48.93 / 48.93 | 2.35 / 8.18 / 9.91 / 9.91 | 10.90 / 19.03 / 22.48 / 22.48 | 6.14 / 22.11 / 25.88 / 25.88 |
| 10,000 | 27.60 / 83.35 / 89.04 / 89.04 | 5.05 / 19.16 / 20.43 / 20.43 | 15.59 / 32.73 / 36.00 / 36.00 | 7.15 / 40.03 / 41.51 / 41.51 |
| 20,000 | 43.39 / 151.38 / 161.65 / 161.65 | 9.90 / 38.17 / 41.42 / 41.42 | 17.07 / 39.08 / 52.16 / 52.16 | 8.64 / 73.54 / 93.09 / 93.09 |

At 20,000 physical counters, the application represented 24,000 guns on 2,000 artillery Battalions, ran 9,600 strategic journeys and observed 100 simultaneous battles. There were 1,600 support queries, 18,848 candidate visits, 1,400 contributions and 3,800 range builds including initial deployment. Ammunition fell from 33,000 to 29,400. Wheel frames had zero macro visits and 81 image writes. No sample reported a tick backlog or discarded time. The benchmark uses scheduled ticks, so this result does not guarantee a particular real-time speed at 20,000 units.

### Like-for-like controls

The same baseline binaries were run again when the co-resident game present during the first measurements had closed. The table gives baseline → branch FPS for the original all-foot roster and the six-role mixed transport roster. Compare each row within the same roster. Changes in frame time across different mixes cannot isolate the cost of support.

| Roster and units | Strategic | Operational | Tactical | Crowded | Wheel | Active movement | Combat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| All-foot 1,000 | 262.2 → 272.5 | 207.9 → 245.7 | 244.7 → 251.2 | 249.2 → 259.4 | 166.3 → 170.3 | 146.4 → 133.9 | 223.4 → 225.2 |
| All-foot 5,000 | 220.6 → 228.6 | 171.2 → 165.3 | 175.1 → 203.8 | 189.9 → 191.8 | 88.7 → 88.5 | 61.0 → 57.1 | 177.0 → 177.1 |
| All-foot 10,000 | 188.4 → 186.9 | 139.7 → 132.7 | 176.5 → 176.6 | 149.3 → 151.4 | 58.6 → 60.2 | 32.3 → 35.2 | 140.4 → 140.8 |
| All-foot 20,000 | 148.9 → 143.4 | 108.9 → 118.8 | 157.3 → 156.2 | 112.3 → 116.0 | 48.3 → 48.9 | 21.5 → 21.4 | 110.8 → 106.2 |
| Six roles 1,000 | 246.1 → 260.2 | 242.8 → 251.0 | 212.3 → 248.1 | 201.7 → 252.1 | 152.8 → 163.3 | 91.9 → 93.4 | 146.8 → 187.9 |
| Six roles 5,000 | 204.1 → 220.4 | 151.4 → 164.8 | 172.6 → 174.2 | 171.0 → 182.0 | 84.3 → 87.9 | 37.4 → 37.1 | 99.2 → 96.1 |
| Six roles 10,000 | 181.7 → 177.2 | 134.3 → 135.4 | 169.6 → 171.8 | 142.6 → 135.5 | 54.8 → 59.6 | 22.0 → 22.1 | 59.3 → 66.8 |
| Six roles 20,000 | 150.0 → 147.0 | 125.8 → 126.3 | 152.8 → 155.4 | 116.6 → 115.7 | 48.9 → 49.7 | 11.4 → 12.3 | 37.3 → 39.7 |

All eight pairs passed the frame-by-frame check for camera zoom, ticks, selection, movement, stacks and combat. The opening and ending authority digests matched within each pair. The first 5,000-unit mixed baseline held the camera at 0.4 during the wheel phase. The analyser rejected it. The replacement covered 0.3 to 2.5 in 51 distinct steps.

The number of micro and macro source visits and counter roots added matched in every tabulated phase. Image writes and clone bytes varied only during zoom. At 10,000 and 20,000 the all-foot counts went from 31 to 29 and 29 to 27. At 1,000, 10,000 and 20,000 the six-role counts went from 73 to 77, 71 to 68 and 66 to 64. All other counts of image writes matched. The controls preserve the cached presentation work at scale. The short measurements show variation in both directions, especially with small rosters.

### Reading the map

The [regional screenshot](evidence/artillery-fire-support-v1/regional.png) comes from a separate, unscored 1,000-unit capture. A dot with a plus marks a mixed group containing artillery. The badge retains the local Battalion and HQ counts. Hover over the counter to read the class or a list of initials. **L**, **M**, **H** and **S** stand for light, medium, heavy and super-heavy. Click through to see members. The tactical exercise shows the [individual class symbols](evidence/artillery-fire-support-v1/classes.png). Forcing Tactical at regional scale in the crowded stress test produces overlapping counters. Automatic zoom and the stack breakdown keep the members accessible.

## Remaining limits

Testing used Windows on one machine. The geographic fixtures cover latitude changes, longitude wrap and the poles. Cross-platform bitwise agreement has not been demonstrated. The artillery roster is opt-in. The ordinary manual sandbox and its existing opponents keep their previous openings. The AI chooses from bounded eligible reserves and does not stage a new artillery campaign. The [command notes](artillery-command-v1.md#operational-ai-v4-extension-points) describe the next decisions that would need explicit saved state. The [equipment notes](artillery-fire-support-v1.md#how-fire-is-assigned) cover future replacements.
