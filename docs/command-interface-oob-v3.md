# Project Echelon command interface and Order of Battle V3

[Commander shelf V3.1](autonomous-opponent-operational-ai-v1.md#commander-shelf-v31)
updates selection, expansion and paging. The V3 acceptance record below
describes the earlier focus behaviour.

## Delivery checklist

- [x] A. Inspect the V2 room, capture the starting point, establish identity and input contracts.
- [x] B. Group higher commands horizontally and open compact rosters above the shelf.
- [x] C. Browse the same force through four OOB views.
- [x] D. Unify selection, assignment, operational feedback and keyboard access.
- [x] E. Exercise the native routes, compare performance and run regression checks.

## Starting point and boundaries

Baseline `c02f65a` had a paged shelf with equal space for Regiments and Armies. Lower commands displaced useful destinations. Its independent notification opened the organisation manager, whose list intentionally omitted acknowledged roots. The OOB retained a bounded row pool but exposed only the hierarchy. A collapsed branch could hide a search or selection target. The initial 20,000-unit debug fixture measured 0.27 ms median idle and 161 ms for a quiet update with a full summary refresh. The simulation step alone took 0.074 ms. This fixture has no combat or rendering.

The shelf and manager tracked different presses. A unit report showed current duty, which can be unassigned even when the Battalion belongs to a Regiment. Transfer mode hid the detachment action. The manager already had a validated destination chooser and review, including pending handoffs and release of loans. Reuse those decisions.

- Render a command from its stable FormationId, actual kind and effective children. Count each manoeuvre UnitId once. Physical HQ ownership and shared hosting are distinct. Show a unit profile only from simulation data.
- Keep map and unit selections physical. Only the proposal adapter resolves a single physical Battalion to its existing command record. Preserve country checks, command revision checks and the authoritative preview at confirmation.
- Use one HUD rectangle per surface, clipped button geometry and one owner for a press through release. Search takes keyboard priority. A cancelled drag cannot issue an order.
- Keep selection, expansion, filtering, highlights and display colours local. Inspect retained state without executing plans. The simulation owns personnel, command appointments, operational duties, admission and persistence.

## Using the shelf

Click **Independent** on the shelf or the national **Independent Commands** alert. The alert counts outstanding decisions. The roster includes higher roots, Battalions and commands deliberately kept independent. **Form a command** means the current roster has no suitable superior. Select eligible formations and use **+ New Army** or **+ New Corps** to review creation. The alert can disappear while the roster remains useful.

Select an Army to see its Corps alongside it. Select a Corps for its direct reports. **Reports** also works on lower commands with children. A named “Independent” Brigade can be attached to a Corps. Read the reporting status beside its name. Use **All** on the shelf to go up, or **Close** on a roster to return to the order toolbar. At the shortest window size, close the roster and toggle **Panels** to expose the full shelf.

### Detach and restore a single Battalion

1. Select the **II** row of a Battalion still reporting to its organic Regiment. Check the inspector says one unit and zero formations.
2. In the right-hand **Overview**, look immediately below the tabs. Check **Reports to**, then click **Detach to independence**. The same action is in **Organise** above the Order of Battle. If choosing a destination, click **Cancel assignment** first.
3. Check the review names just the one Battalion and click **Confirm**. A pending request leaves the old duties in place until it completes.
4. The organisation panel stays open. Click **Return to organic command**, then **Confirm**. If you closed the panel, reselect that Battalion to find the same action in **Overview**. A temporary group loan uses **Release temporary attachment**.

A reassigned Battalion can already offer **Return to organic command**. If a handoff is pending, open **Organise** to inspect or cancel it. The inspector’s current duty and the command relationship are separate. A Battalion with no destination can still report to its Regiment.

## Finding the right row

| View | Rows | Use |
| --- | --- | --- |
| Hierarchy | Effective parent and children | Expand the small + beside a designation. **Reveal hidden** shows a hidden selection and its superiors. **Clear reveal** restores the filter. |
| Formations | Commands grouped by echelon | Filter to one echelon. Read the superior on the second line. |
| Units | Each physical Battalion or HQ once | Pick an actual unit. An HQ shared by commands has just one physical owner. |
| Independent | Roots with no effective superior | Includes deliberately independent commands. The national notification has a narrower meaning. |

Read **II** as Battalion, **III** as Regiment, **X** as Brigade, **XX** as Division, **XXX** as Corps, **XXXX** as Army and **XXXXX** as Army Group. **F** marks a Force, **Grp** a group, **[X]** infantry and **HQ** a headquarters.

Use the **+** and **−** beside search to adjust the dock. Hover a row for its full name, reporting line and displayed identity. Search for a name, designation or an exact ID such as `#F110` or `#U1001`. The unit overview shows its current superior and, if different, its organic parent. A physical unit range never silently selects whole commands.

| OOB keyboard focus | Action |
| --- | --- |
| O | Open or close the browser |
| Tab, Ctrl+F | Switch between list and search, or enter search directly |
| Ctrl+Tab | Cycle views |
| Ctrl+E, Ctrl+T, Ctrl+S, Ctrl+L | Cycle echelon, unit type, status or relationship. Hold Shift to cycle backwards. |
| Ctrl+Backspace | Clear the search while typing, or clear all filters in the list |
| Up, Down, Home, End, Page Up, Page Down | Move list focus |
| Left, Right | Collapse or expand a branch |
| Enter, Shift+Space | Select one row or a range |
| Space, double-click | Locate the unit or headquarters |
| Escape | Release list or search focus |

The browser retains the catalogue until identity, membership, group or visibility changes. It refreshes summaries for visible rows on demand. A status filter needs facts for the entire candidate list. Static name and identity filters reuse the catalogue. Switching tabs keeps separate scroll positions and follows a newly selected identity.

## Commands and shortcuts

| Input | What happens |
| --- | --- |
| Left-click | Select the row or counter. A physical selection remains a unit selection. |
| Ctrl+click, Shift+click | Toggle a selection, or select a range within a list. A physical range uses unit identities. |
| Double-click an OOB row, roster row or shelf card | Centre the physical unit or locate the command HQ if present. Map stacks retain their existing picker. |
| Right-click a destination, drag to it, or press Shift+Enter with it focused | Propose the selected sources to that command. The same review is available from **Organise** → **Transfer to…**. |
| Hold a drag over a collapsed command or at a list edge | Expand or page after a short delay. Point to the desired row again if it moved. |
| Drop onto **Independent** | Review detachment. Release in empty space or press Escape to cancel. |
| Up, Down, Page Up, Page Down, Enter in the roster | Click a row or the title first to focus the roster. Navigate and select. Ctrl+F focuses roster search. Escape leaves search or closes the roster. |
| Tab, Shift+Tab, Enter or Space | Move focus between visible buttons and activate the focused button outside list or text navigation. |
| Ctrl+0…9, Alt+0…9 | Store a selection in one of ten local slots or recall it. Store an empty selection to clear a slot. Country and session changes clear all slots. |
| 1…5, Space outside focused UI | Set speed or pause and resume. |

**Organise** provides **Select all eligible** and **Clear selection**. A + marks an available destination, ~ means an extra choice, handoff or separate operational admission, and × marks a rejection. Read the reason on the destination. Confirmation rechecks the actor, selection, membership and duties. A changed proposal needs a fresh review.

To try this in Free Play, select the first two Divisions, the independent Brigade and the independent Regiment. Review **+ New Army**. You should get one Army with two Corps and 25 manoeuvre battalions. Select the remaining 3rd Infantry Division and right-click the Army. Its Corps chooser suggests the smallest eligible roster and breaks ties by stable identity. Choose either eligible Corps, check the before and after counts, then confirm. The Army should now have 34 battalions.

Membership changes do not automatically add participants to a running operation. Use **Join frontline** when offered for a new reporting formation or **Organise** → **Join operation** for a supported handoff. **Remove from operation** changes duties while preserving the reporting line. The operations toolbar's **Participants** selects the units in the current plan. **Battalions** selects the command's effective manoeuvre units. Check the selection summary before issuing any order.

Command accents are deterministic. The coloured edge links a command to its counters without changing country colours or terrain. Commander policy indicators refer to the command's current authority. Open **Commander intelligence** to see retained recommendations, their status and permitted actions. A vacancy is shown explicitly.

## Screenshot walkthrough

These are unedited native window captures from Northern Italy Free Play at 1920 × 1080, except for the two compact examples. The baseline had one OOB tree. It had no separate flat or independent tabs.

| Task | Baseline | V3 |
| --- | --- | --- |
| Find higher commands | [Uniform cards](images/command-interface-oob-v3/before-shelf.png) | [Expanded Army and Corps](images/command-interface-oob-v3/shelf.png) · [Direct reports](images/command-interface-oob-v3/reports.png) |
| Find independent commands | [Organisation panel](images/command-interface-oob-v3/before-roster.png) | [Upward roster](images/command-interface-oob-v3/roster.png) |
| Browse the force | [Original browser](images/command-interface-oob-v3/before-browser.png) | [Hierarchy](images/command-interface-oob-v3/hierarchy.png) · [Formations](images/command-interface-oob-v3/formations.png) · [Units](images/command-interface-oob-v3/units.png) · [Independent](images/command-interface-oob-v3/independent.png) |
| Reinforce the Army | [Corps choice](images/command-interface-oob-v3/before-chooser.png) · [Review](images/command-interface-oob-v3/before-review.png) | [Choose a Corps](images/command-interface-oob-v3/chooser.png) · [Read the effect](images/command-interface-oob-v3/review.png) · [Check the 34 Bn Army](images/command-interface-oob-v3/army-34.png) |
| Detach one Battalion | Use **Organise** | [Selected Battalion](images/command-interface-oob-v3/battalion.png) · [Review](images/command-interface-oob-v3/detach.png) · [Independent and ready to return](images/command-interface-oob-v3/independent-battalion.png) · [Returned](images/command-interface-oob-v3/returned.png) |
| Check a special case | Existing authorities | [Temporary loans](images/command-interface-oob-v3/temporary-loan.png) · [Pending after reload](images/command-interface-oob-v3/pending.png) · [Assisted recommendation](images/command-interface-oob-v3/assisted.png) |
| Work at 1280 × 720, 2× | Shared dock | [Scrollable review](images/command-interface-oob-v3/compact-review.png) · [Two reports and a full receipt](images/command-interface-oob-v3/compact.png) |

## Native acceptance

The opt-in debug routes press Bevy buttons and inject pointer, modifier, wheel and keyboard events in a rendered window. The probes also use controlled selection, camera placement, fixed ticks, save handlers and sampled map strokes. They model an active window while injecting a pointer. These checks do not establish physical mouse, OS focus handover or screen-reader usability.

| Cases | Evidence and outcome |
| --- | --- |
| 1–5 | Fresh Country A at tick zero. Reached all five independent roots, Ctrl-selected four, confirmed one Army, verified two actual Corps with 25 manoeuvre Battalions, opened the horizontal tier and both direct-report pages. A valid synthetic Army Group tests the larger portrait, marker and navigation separately. |
| 6–9 | 3rd Infantry Division proposed to the Army by right-click, tray drop, OOB drop on the Army row and portrait, and Shift+Enter. Escaping the chooser left the simulation equal to its snapshot. Confirmed a manually chosen Corps, transferred to the other Corps, detached via Independent, then used the suggested Corps. Created a second Army from the detached Division. Moving 1st Infantry Division from Army 1 to Army 2 changed their counts from 25 and 9 to 16 and 18. [See the review](images/command-interface-oob-v3/army-transfer.png). The Corps-first route also passed as Country B. |
| 10–12 | Selected #U1048 at (−8, 5), compared physical and formation selections across map, tree, tabs, tray and shelf, detached via Overview and returned to Regiment 3. Effective Division count changed from 9 to 8 and back to 9. #U1001 and #U1002 went on loan to #F112, one returned individually and the other on dissolution. The fresh Units list exactly matched the 34 Battalion and 5 HQ IDs for Country A, including after filtering. |
| 13–15 | Reinforced a live Army. Compared participants, orders, objectives, sector generations, reserve records, physical units, country, stocks and appointments to the expected transaction. Joined, withdrew and rejoined separately. Transferred between Corps. A relocation kept a handoff pending through save/load. A repeated right-click on **Independent Commands** [explained the existing handoff](images/command-interface-oob-v3/blocked.png) and left state and queue unchanged. Cancellation preserved the relocation. A deliberately injected change of selection between review and the native Confirm press invalidated the old target. Automated tests also reject stale Army, Corps and additional Corps creation reviews. |
| 16–18 | Exercised Manual, Assisted, approval, Delegated, reserve request and commitment. Country switch refreshed the roster and national accounts. Ctrl+5 and Alt+5 restored the selection while bare 5 and 1 changed speed. Search, scrolling, abandoned drops and cancelled proposals left paused state and queues unchanged. Automated tests cover lost capture, scale, resize, modal ownership, country and hierarchy changes. |
| 19 | The creation and navigation route passed at 1280 × 720, 1920 × 1080, 2560 × 1440 and 3440 × 1440, each at 1, 1.25, 1.5 and 2. The shortest 2× layout was retested after adding scroll cues, fitting two direct reports and preserving more receipt text. Its four-tab browser route also passed. |
| 20 | Removed four factories, advanced until national stock was exhausted, then reassigned one. The next day’s report had 600 produced and 600 delivered. The production save envelope stayed at v10. Legacy v8 and v9 checks and the sustained Army integration passed. |

In the Country A reinforcement run the baseline and V3 wrote byte-identical 148,311-byte v10 saves. SHA-256 was `e7b7a2a0aea52eedfc00e71a9ec6d22b9ee0687aa0aaaef2158bd965f26bb6aa`. Both reloads returned the same authoritative digest. The pending and Country B files also had a v10 header. The work changes no save schema, geography, supply policy, combat balance or commander decisions.

## Performance and deterministic state

### Retained UI

A release test uses the same synthetic legal hierarchy on both sides, with two factions, one HQ and nine Battalions per Division, no movement and no combat. It includes only the browser test App. The two drop measurements time the shared handoff offer and preparation of its review. They exclude pointer travel and drawing. The native routes exercise the full pointer path.

The table gives **baseline median/p95 → V3 median/p95 in microseconds**. Each cell uses the median of three runs of each executable. Run order was baseline, V3, V3, baseline, baseline, V3. Each run uses 100 idle samples, 40 samples per drop action and 20 per other action. Percentiles use nearest rank. The simulation row times the fixed tick alone immediately before the UI refresh. Cache warmth and machine load can change this number. Simulation code is unchanged.

| Work | 1,000 physical units | 5,000 | 10,000 | 20,000 |
| --- | --- | --- | --- | --- |
| Idle | 65.3/81.5 → 45.6/73.4 | 44.1/63.8 → 47.1/69.5 | 42.7/59.0 → 43.1/66.4 | 51.6/74.0 → 50.0/79.5 |
| Scroll | 99.8/120.7 → 75.5/104.1 | 79.8/93.3 → 75.7/97.6 | 74.4/116.6 → 68.1/117.3 | 82.9/130.3 → 84.2/109.7 |
| Selection | 308.6/389.7 → 80.5/124.4 | 919.6/1210.8 → 88.0/105.5 | 1758.6/2070.3 → 84.6/107.7 | 5146.9/5649.6 → 100.2/129.3 |
| Expand or collapse | 289.6/346.8 → 137.0/190.9 | 910.9/1116.3 → 347.9/580.7 | 1717.7/1985.4 → 650.6/986.3 | 3634.8/3916.3 → 1313.6/1979.5 |
| Text filter | 226.9/305.9 → 121.2/166.4 | 863.6/1148.0 → 343.5/536.8 | 1451.8/1828.2 → 604.0/783.7 | 4112.9/4588.0 → 1756.1/2758.6 |
| UI after tick | 1145.5/1909.1 → 93.3/113.4 | 5872.9/6511.7 → 91.5/123.8 | 14614.8/17582.4 → 107.0/147.2 | 30082.0/37673.1 → 103.0/164.6 |
| Simulation only | 3.6/14.1 → 3.2/12.6 | 5.3/11.1 → 2.7/4.8 | 10.8/15.6 → 3.3/11.5 | 13.8/16.6 → 3.2/12.2 |
| Offer detachment | 1.0/2.3 → 1.0/1.4 | 1.3/1.8 → 0.9/1.5 | 1.0/1.7 → 1.0/1.6 | 1.0/1.9 → 1.0/2.0 |
| Prepare review | 4.0/4.5 → 2.6/3.3 | 3.7/4.2 → 2.7/3.3 | 2.5/3.4 → 2.8/3.8 | 2.6/3.6 → 2.7/3.6 |

At 20,000 units the catalogue contained 28,000 entries, with 14,000 expanded rows for the controlled side. Capacity of the visible-row index was 12,288 / 49,152 / 98,304 / 196,608 bytes in increasing workload order, unchanged. The test App grew from 256 to 512 entities and from 141 to 186 retained widgets, with 77 and 92 visible at 1920 × 1080. Entity and widget counts stayed constant as the roster grew. This is a capacity indicator, excluding string storage, tree nodes, renderer allocations and the simulation. There is no per-frame allocation trace.

There were zero additional catalogue builds in the sampled actions. The 20 quiet ticks invalidated the summaries 20 times. V3 restricts the refresh to visible rows in this workload. Selection no longer rebuilds the expanded result list for an already visible entry. Expansion and text filtering still scale with the candidate set. A live supply or status filter can need a full candidate refresh when the facts change. The small idle and scroll differences are mixed across sizes. The bounded widget pool costs more entities in exchange for persistent controls.

### Active-front comparison

The separate release `v3_playable_benchmark` ran three 600-tick repetitions per case on imported terrain with 20 units. Each pair below is the median of the runs’ median/p95 **ongoing** tick costs, in microseconds. Terminal ticks were excluded. All three per-tick authority digest files, non-timing fields, restart comparisons and work counts matched. This measures a small active simulation. It does not establish 20,000-unit combat performance.

| Case | Baseline | V3 | First combat | Result |
| --- | --- | --- | --- | --- |
| Uncommanded | 6.8/873.6 | 6.7/1597.0 | Tick 29 | Attacker victory at 81 |
| Hold | 202.3/3042.3 | 196.7/3022.7 | Tick 27 | Attacker victory at 71 |
| Capture and hold | 10.8/211.3 | 10.7/194.6 | None | Defender victory at 384 |

The first uncommanded p95 was elevated during concurrent verification. Repeating the same V3 benchmark on its own gave 6.2/767.3, 196.0/3145.7 and 10.15/175.3 respectively. The first case has only 81 active samples. No authoritative difference accompanied the timing variation.

### Native frame costs

The instrumented debug build ran Free Play at 1920 × 1080 with 78 units for three 240-frame captures per build. Each phase lasts 60 frames. Each cell shows the median of the three per-run medians and p95s, in milliseconds, **baseline → V3**. The schedule column runs from Bevy First to Last. The interval column measures the time between frames. Neither isolates GPU time.

| Phase | Main-world schedule | Frame interval |
| --- | --- | --- |
| Paused | 36.75/42.92 → 38.14/41.54 | 40.01/46.90 → 41.39/44.77 |
| Pan | 37.66/43.26 → 39.03/42.33 | 43.11/50.14 → 44.26/47.66 |
| Browser search | 37.18/46.60 → 38.44/48.81 | 40.42/52.15 → 41.69/54.88 |
| Running at speed 4 | 39.32/43.13 → 41.72/46.54 | 44.39/48.22 → 47.33/52.45 |

An initial 8.7% paused slowdown prompted repeat runs and a check of catalogue rebuilds, pool size and simulation work. The median schedule cost rose 1.39 ms paused and 2.40 ms running. The browser holds more controls even when idle, but its isolated idle cost stayed small and the catalogue did not rebuild. Speed 4 advanced 85–87 ticks in the baseline runs and 89–94 in V3 because the sample window is frame based. The fixed-work active simulation comparison above controls for this. The frame difference remains measurable. A release renderer profile separating UI layout, text and draw costs would help attribute it.

## Build and play on Windows

Use a fresh PowerShell window with the repository's Rust toolchain and existing Northern Italy V3 asset directory. Run from this checkout on `Command-Interface-OOB-V3`. Each launch below gets its own saves and preferences. Keep the same `$session` to return to them.

```powershell
Set-Location -LiteralPath 'E:\Project-Echelon'
$env:CARGO_TARGET_DIR = 'E:/Project-Echelon/target/interface-v3-player'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:ECH_V3_ASSET_DIR = 'E:/Project-Echelon/map-generation/output/northern-italy-v3'
$session = Join-Path $env:CARGO_TARGET_DIR ([guid]::NewGuid().ToString('N'))
$env:ECH_SAVE_DIRECTORY = Join-Path $session 'saves'
$env:ECH_HUD_PREFS_DIRECTORY = Join-Path $session 'prefs'
New-Item -ItemType Directory -Force -Path $env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
cargo build --locked -p ech_app
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
& "$env:CARGO_TARGET_DIR/debug/ech_app.exe" --scenario=free-play
```

### First five minutes

1. Stay paused as Country A. Click **Independent** and find the five starting commands.
2. Select the first two Divisions, Brigade and Regiment together. Leave the 3rd Division out. Choose **+ New Army**, review and confirm. Look for **XXXX** with **25 Bn**.
3. Click that Army, then either **XXX** Corps. Check the direct reports above the shelf.
4. Select the remaining 3rd Division. Right-click the Army, choose a Corps and confirm. Check for **34 Bn**. Membership alone leaves participation in an existing operation unchanged.
5. Open **Units** and search for `#U1048`. Follow [the Battalion steps](#detach-and-restore-a-single-battalion) above. Check the Division's count returns to nine.

### Limits

- A large UI scale at 720p uses a shared dock. Scroll clipped reviews, page the roster and use **Panels** to recover map space. Long names shorten on compact rows. Hover for the full designation.
- A live status filter can still need to examine all matching entries. Profiling the larger retained pool and full status filters remains useful.
- Army Group presentation uses existing records. Free Play has no Army Group creation action. Command colours are derived locally. There is no new multi-Army operational authority.
- The probes exercise instrumented native input. Physical mouse, assistive technology and extended human playtesting remain outstanding.

See the [verification log and changed files](command-interface-oob-v3-verification.md) for reproducible commands.
