# Project Echelon | Command Interaction and Reinforcement V3

The [live handoff extension](live-command-handoff-v1.md) adds reviewed
withdrawal, transfer, independent command and operation admission. The
membership-only path below and its separate **Join frontline** action
remain available. The current transfer button reads **Transfer to…**.

In **Northern Italy — Free Play**, select an independent Division, right-click
the Army card on the bottom shelf, choose a Corps and confirm. The Army keeps
its frontline, delegated sectors, objective and active plan. The arriving
Division reports to that Corps immediately. Its battalions keep their existing
orders.

## Controls

| Action | How to do it |
| --- | --- |
| Select a formation | Click the row body in Independent Commands, the hierarchy or the Order of Battle, or click its shelf card. |
| Change a group | Ctrl-click to toggle commands. Shift-click a list row for a range. The group counts each battalion once, even when a superior and subordinate overlap. |
| Work with the filtered roster | Use **Select all eligible** and **Clear selection**. An empty **New Army** or **New Corps** action opens the relevant roster. |
| Inspect the map | A single click on a formation presence opens its local members. Double-click for the command or Ctrl-click to toggle the command. Individual HQ and battalion counters select physical units. Use the usual stack picker on overlaps. |
| Propose an assignment | Right-click a card or drag a selected command from a list or the shelf onto it. A green **+** indicates an available destination. Hover over **×** for the reason. |
| Use buttons or keys | Choose **Organise**, **Transfer to…** and a row, or focus a destination card with Tab and press Shift+Enter. Use Tab or Shift+Tab to reach a choice and Enter or Space to activate it. Escape cancels. |
| Review the proposal | The chooser suggests the eligible Corps with the fewest effective battalions. A stable formation ID breaks ties. Pick any available Corps. **Confirm** submits the reviewed change. |
| Check current duties | Select the incoming formation and open **Inspect**. **Join frontline** requests Corps frontage separately. Check the acceptance message and current orders. |

**Can join** counts independent commands with at least one legal existing
superior. A formation can still help create an Army or Corps when no current
superior fits. **Assign / keep** and **Keep independent** acknowledge a
deliberate independent command. Find it later in the hierarchy.

**New Army** accepts one or more eligible sources, including existing Corps and
loose formations. It preserves existing Corps and generates only the missing
commands. **New Corps** needs at least two eligible lower formations.
**Create additional Corps** in the chooser starts a separate creation review.
Afterwards, select that independent Corps and right-click the Army to propose
its membership. The new Corps has no sector on the Army's existing line.

## Manual acceptance

Use a fresh game and a new save name. No diagnostics are needed.

1. Run `.\tools\launch_echelon.ps1 -Scenario free-play` from the repository
   root. Stay paused as Country A. Open **Independent Commands**.
2. Select the 1st and 2nd Infantry Divisions, Independent Brigade and Independent
   Regiment. Leave the 3rd Infantry Division out. Choose **New Army**. Review
   the two proposed Corps and confirm. Select the Army card and check **25 Bn**.
3. Choose **Draw front**. Trace several connected edges along the friendly
   border and confirm. Check that both Corps have sectors. Draw and confirm
   an offensive line a short distance beyond the front. Choose **Execute**.
   Let the clock run briefly, then pause. Note the Army name, objective,
   Corps, national balances and current orders.
4. Select only the independent 3rd Infantry Division. Close the docks with
   **Panels** if desired. Right-click the Army card. Verify that the Division
   stays selected. Cancel once and check that no order has changed.
5. Open the chooser again. Expect **25 to 34 Bn**. In the starting arrangement
   the smaller Corps goes from 12 to 21, the other from 13 to 22. Pick one,
   read the membership notice and confirm. Only the chosen Corps gains nine.
6. Check **34 Bn** on the same Army, two original Corps, the same line and
   objective, and unchanged balances at the paused tick. Inspect the Division.
   It should be outside its superior's frontline. Save via **Menu**, load that
   save, then check the membership and duties again.
7. Optional after reload, select the Division, choose **Join frontline** and
   check the receipt. The Corps may redistribute frontage. The existing
   offensive execution still has its original roster.
8. Repeat in a fresh game. Create a Corps from the 1st Division and Regiment
   first, then form the Army from that Corps, the Brigade and the 2nd Division.
   Check the original Corps survives. Try dragging onto the Army and cancelling
   before right-clicking. Repeat both starts for Country B using the country
   control. Try a narrow window and an enlarged interface.

## Admission and limits

At the original failure, the roster offered two superiors for the 3rd
Division. Direct Army attachment failed the echelon rule. Both Corps failed
the blanket conflict check against their Army's existing line. The Army card
now chooses a proper Corps. The roster, destination previews and national
admission all validate the actual change of reporting line.

An idle independent Division, Brigade or Regiment can reinforce a Corps. An
idle independent Corps can reinforce an Army. Both changes preserve the
existing command nodes, administrative relationships, reserves, country
ownership and manual orders. Transfers from a busy branch, temporary loans,
conflicting relocation or fallback responsibilities and capacity failures
still require resolution. Rejections leave the original state intact.

Corps participation lists, Army delegation and accepted plan rosters already
survive a save. No save version change is needed. New arrivals do not enter
the current execution through a tick, reload or automatic defensive retry.
The separate **Join frontline** action uses existing Corps admission. It can
change deployment and leaves accepted execution snapshots fixed. There is
no live transfer of conflicting duties or insertion into an active attack.
A new Corps needs separate Army frontage planning.

## Reproducing the automated checks

The standard Rust suite covers source validation, hierarchy selection,
review, cancellation and unallocated Corps arrivals. Run these opt-in tests
with the checked-in V3 package for the real map and save continuation.

```powershell
cargo test -p ech_sim --test command_reinforcement -- --include-ignored --nocapture
cargo test -p ech_app reinforcement_free_play -- --ignored --nocapture
```

To run the instrumented native route in a fresh PowerShell session, use a
new output directory. The optional country, creation order and scale settings
are shown for the compact Corps-first case. Omit those three lines for
Country A, Army-first at the default UI scale.

```powershell
$dir = Join-Path $PWD ("target/reinforcement-v3/" + [guid]::NewGuid())
$env:ECH_REINFORCEMENT_CAPTURE = $dir
$env:ECH_STRATEGIC_WIDTH = '1280'
$env:ECH_REINFORCEMENT_COUNTRY = 'B'
$env:ECH_REINFORCEMENT_CORPS_FIRST = '1'
$env:ECH_REINFORCEMENT_SCALE = '1.25'
.\tools\launch_echelon.ps1 -BuildDirectory "$env:TEMP/ech-northern-italy-unified-v1/build" -Scenario free-play -SaveDirectory "$dir/saves" -PreferenceDirectory "$dir/prefs" -Wait
```

The probe drives the rendered controls with framework input. It supplies
sampled map strokes, steps two ticks, uses the save browser handlers and
focuses the reinforcement after reload. It compares the paused result with
one authorised country command and checks the reloaded digest before testing
frontline admission. The manual checklist covers physical mouse behaviour.

## Verification observations

The native route passed in both countries, Army-first and Corps-first, at
1920×1080 and 1280×720 across the four runs. Country A used 100% UI scale and
Country B used 125%. In all four cases the saved state reloaded identically.
The regression compares both delegated sources, accepted participants,
controller duties, commanders, all physical units and orders, personnel and
supply against the paused pre-transfer state. The opt-in continuation test
also compares the next eight tick outcomes with the uninterrupted session.

The independent command rows used to scan the OOB to find each command's
children. The reverse assignment index now limits those reads to the relevant
branches. In the Windows debug retained-widget benchmark at 20,001 synthetic
units, three runs gave changed-update p95 values of 266.58–288.52 ms before
indexing and 0.86–0.90 ms afterwards. Each run used 20 changed and 500 paused
updates. The indexed paused median was 0.009 ms. The measurement covers the
widget update only. It excludes the triggering command, layout, rendering and
input latency. The figures are local observations.
