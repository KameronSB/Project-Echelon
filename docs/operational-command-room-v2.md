# Operational Command Room V2

Project Echelon opens **Northern Italy → Free Play** paused. Select a country in
the scenario browser, then choose **Start Game**. **Developer / Legacy** keeps
the specialised fixtures, including the V2 scenarios. The first click on a
command card selects a formation. Issuing an order takes a separate action.

For current controls, see [Command interface and Order of Battle V3](command-interface-oob-v3.md).
The V3 shelf groups Army Groups, Armies and Corps horizontally. The **Independent**
and **Reports** lists open above it. A single Battalion has a handoff shortcut on
its **Overview** tab. The following sections describe the original room.

## Finding a command

| Region | What to do |
| --- | --- |
| Top strip | Hover or Tab to a national account for exact figures. Open a counter to review that country. In new Free Play sessions Military shows assigned factories over capacity. Click Supply or Military for [allocation controls](free-play-sustainability-v1.md). Civilian capacity stays idle. The supply overlay changes the map display only. |
| Order of Battle | Search or filter the tree, expand a branch, select a row and use **Locate HQ**. Physical HQ rows have their own duty and position. Formation rows summarise effective membership. |
| Inspector | Read the headline and bars first. **Operations** shows duties and delegated sectors. **Command** shows reporting lines. **Personnel** separates actual staffing, establishment and shortages. **Logistics** separates stock held, national balances, deliveries and connection. **Advanced** keeps detailed observations. |
| Commander shelf | Use **All**, the breadcrumbs and page arrows to browse commands. Select an Army to see its Corps. **!P** means personnel below establishment and **!S** means stock below capacity. A vacancy remains visible until the command has an appointed officer. |
| Order strip | Read the selected subject and scope above the buttons. Hover a control for its effect, binding where supported and any reason it cannot run. Draft controls replace unrelated orders while drawing. |
| Battlefield | Change force view or terrain tint in the map group. Select an overlapping counter through its **+** or overlap list. A leader connects a displaced face to its actual presence. Click a battle to compare the sides, then select a side for participating units and modifiers. |

**Panels** toggles the docks. The tree and shelf each have their own **Hide**
control. **Close** dismisses the current detail view. **OOB** and **Inspect**
switch panes when the screen is too narrow for both. Use the wheel on the
panel containing the desired control. Tab and Shift+Tab move button focus.
Enter and Space activate the focused control. Escape cancels the current
interaction. **Menu** contains the archive, layout reset and developer access.
**F3** also opens the developer drawer. Its **Ownership** page includes the
full Army sector audit.

## Free Play walkthrough

1. Inspect **Manpower** and **Deployed**. Open **Independent Commands** and
   Ctrl-select several roots or select all eligible formations. Review **Form
   Army** and confirm. The preview shows retained HQs, new HQs and personnel
   requirements. An alternative start is to create a Corps first, then include
   that Corps in an Army. The existing Corps keeps its identity.
2. Select the Army card. To hold a whole Corps in reserve, open **Reserves**
   and **Designate** an eligible Corps before giving it a conflicting operation.
   At Corps level the same panel lists its current eligible subordinates.
   The panel shows the owner, staging, held and committed participants, manual
   detachments and ready power. Use **Remove** to release a designation when
   permitted. Automatic allocation is a separate policy.
3. **Draw front** on connected friendly boundary edges and confirm. **View
   front** returns to that order. Check the actual Corps sectors in Operations.
   Use **Defence** for coverage, withdrawal, fallback and defensive allocation.
   The defensive reserve target is a share of eligible combat power. The
   offensive policy operates on eligible participants under the plan rules.
4. Choose **Offensive**, draw the objective and confirm. Select a posture,
   allocation, enemy-handling policy and exploitation setting. The panel shows
   the objective, current control, blockers and subordinate plans. Use **Inspect
   Corps** and **Army plan** to move between levels. **Hold** and **Capture +
   hold** remain separate point-objective tools where available.
5. **Execute** admits a participant snapshot. Use **Commit** for a designated
   reserve when eligible. **Pause**, **Resume** and **Stop** follow the
   operation lifecycle, independently of the game clock. Manual orders retain
   their precedence. Inspect an active battle and check the unit's staffing and
   supply. Use **Organise** to review a transfer by dragging a formation onto
   a superior or selecting **Assign to…**. Confirmations recheck eligibility.
6. Save, load and switch control from the country panel. A restored session
   opens paused. See the [Free Play guide](northern-italy-free-play.md) for
   the starting roster, national balances and rules on intentional independence.

## Presentation and authority

The shared theme uses the existing [Noto Sans font and licence](../assets/fonts/README.md).
Resource symbols, order icons, placeholder portraits and the menu's contour
pattern are original procedural artwork. The pattern contains no terrain data.
No new packages, fonts, external artwork, scenario IDs or save fields are needed.

`HudLayout` publishes one set of rectangles in logical UI coordinates. Two docks
require a height of at least 700 and a width of at least the larger of 1460
and twice the dock width plus 744. The shelf and toolbar centre on the remaining
map. The organisation review can temporarily use a wider pane. Locate requests
use the visible map rectangle after the camera applies that frame's zoom and
resize. A bounded screen-space search separates formation faces from HQs.
Tactical counters keep their geographic anchors. The primary selected unit
takes drawing and picking priority, followed by physical HQs. At extreme
density the overlap chooser remains necessary, especially along the shelf
edge. It stays above the selected counter.

The hierarchy, dossier pages and order panels use retained controls and typed
summaries. The simulation exposes read-only checks for designation, release
and commitment that also serve command admission. Army commands retain their
delegated Corps owners. Overlays, tabs, input focus, cached labels, selection
and the menu background are presentation state. The renderer still reports
the existing V3 river warning on 66 shared sides. No map was regenerated.

## Verification on Windows

All launches used the isolated debug target and disposable local settings. The
supported launcher built with its locked dependency graph. A fresh PowerShell
session from the repository root can reproduce the Army run with empty output
and save directories.

```powershell
$build = "$env:TEMP/ech-northern-italy-unified-v1/build"
$dir = Join-Path $PWD "target/command-room/new-run"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$env:ECH_ROOM_CAPTURE = $dir
$env:ECH_STRATEGIC_WIDTH = '1920'
.\tools\launch_echelon.ps1 -BuildDirectory $build -Scenario free-play -SaveDirectory "$dir/saves" -PreferenceDirectory "$dir/prefs" -Wait
```

The debug route uses framework pointer events on rendered order buttons and
tabs, existing management handlers, sampled hex strokes and direct tick steps
while the wall clock is paused. It creates an Army with two Corps, checks both
sectors, sets Aggressive and 10%, executes, commits the Corps, pauses, inspects
the child plan, returns and resumes. A normal queued manual advance produced
contact at tick 30. The battle was inspected, saved and loaded with identical
canonical digest, then control changed to Country B. An independent strategic
run exercises Corps-first creation, drag cancellation, a reviewed transfer,
a stale rejection and country-specific state. This is instrumented native
coverage. It does not measure physical mouse accuracy.

The focused V3 regression compares complete game state with equivalent direct
commands, including a Corps objective override. Separate native runs test the
compact layout, the 1920 and 2560 strategic views, 1.25× shelf paging, a 2×
save browser and both imported-map zoom paths. The HUD capture projects the
selected terrain anchor back into the rendered viewport. It checks centring
within two logical UI pixels at both window sizes, scales 1 and 1.25, and
all three force views. The full command and screenshot index is in the local
build output at `target/command-room/verification.md`.

## Rendered timing observations

The baseline was the local command-organisation build at `d8f2631` with
the timing driver enabled. The final run used the same Windows debug target,
1920×1080, scale override 1, FIFO presentation, focused window, Free Play
and five-second warm-up. Both native sessions recorded 240 frames, in four
consecutive groups of 60. The camera receives the same sinusoidal focus
requests. Its final framing now accounts for occupied panes. The hierarchy
workload changes search filters every four frames. Each pair below gives the
nearest-rank median and 95th percentile in milliseconds, including transitions.

| Workload | Baseline frame | V2 frame | Baseline main schedule | V2 main schedule |
| --- | ---: | ---: | ---: | ---: |
| Idle | 39.135 / 50.808 | 38.416 / 39.964 | 34.240 / 45.361 | 35.243 / 36.726 |
| Camera pan | 39.716 / 43.340 | 40.920 / 42.618 | 33.200 / 35.975 | 35.644 / 37.685 |
| OOB search | 37.724 / 46.773 | 38.191 / 49.464 | 33.014 / 41.227 | 34.996 / 44.339 |
| Speed 4 | 38.551 / 40.551 | 42.294 / 44.661 | 33.818 / 35.525 | 37.563 / 39.985 |

The first three groups were paused. At Speed 4 the driver requested 32 ticks
per second. Actual simulation tick durations were **0.052 / 0.533 ms**
across 74 ticks at baseline and **0.050 / 0.482 ms** across 82 ticks in V2.
Both recorded zero backlog ticks. The fixed-step driver saw different amounts
of elapsed time across the two 60-frame windows.

The median frame interval changes were -1.8%, +3.0%, +1.2%, +9.7%
in table order. The preceding V2 run before the Locate and selection fixes
recorded 41.116, 44.890, 45.516 and 47.940 ms in the same order.
Frame intervals include rendering and OS scheduling. The main schedule is
First-to-Last wall time and includes game work. These short single-machine
runs cannot isolate GPU cost or establish performance at larger force sizes.
The raw CSV and environment records are under `target/command-room` in
`perf-before`, `perf-verified`, `perf-framed`, in chronological order.
