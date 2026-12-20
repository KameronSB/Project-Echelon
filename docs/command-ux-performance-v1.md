# Project Echelon · Player testing guide

Start with the [V1.1 corrective check](command-ux-v11.md) for the searchable
review browser, Ctrl-double-click, independent marches and deployment after
assembly. This earlier guide covers the wider V1 regression scenarios.

Use this checklist to try command changes, formation movement, frontline missions and force assessment together. Keep a note of the opening, country, tick, selected command and last receipt if something goes wrong. Times start with the game open.

## Start here

Install the [Northern Italy V3 package](northern-italy-v3-package.md) once. From PowerShell in `E:\Project-Echelon` run

```powershell
cargo run -p ech_app --locked
```

**Scenarios → Northern Italy — Free Play → Country A → Human vs human → Start Game** opens the manual sandbox paused. Use **Space** or **Resume** for travel. An accepted order can appear before anyone moves. Use **Menu → Save Game** before changing openings. **Menu → Load Game** or **Load Game** at startup restores a named save paused.

For a prepared position open **Scenarios → Developer / Legacy → Gameplay review**, scroll to the named row and press **Start Game**. These are ordinary Free Play positions. Use a fresh start for each check. To launch a manual Country A review directly, substitute its key below in a fresh PowerShell.

```powershell
$env:ECH_FRONTAGE_REVIEW = 'march-join'
cargo run -p ech_app --locked -- --scenario=free-play --faction=A
Remove-Item Env:ECH_FRONTAGE_REVIEW
```

Open **Keys F1** in the dock or press **F1**. Scroll for the command shortcuts. **F1** or **Esc** returns to the previous panel. Finish the current review or text entry first. **Panels** restores a hidden dock. At small sizes use the shelf page arrows or **Hide** to make room.

## Essential checks in 20 minutes

### 0–4 minutes · Select the right thing

1. In manual Free Play, leave time paused. Use the view button until it reads **Tactical**. Single-click a friendly Division HQ. Inspect shows one physical headquarters. Double-click that HQ without modifiers. The inspector now says **Whole formation**, with nine effective Battalions for a fresh Infantry Division. The HQ is separate.
2. Click another command on the bottom shelf. The OOB and inspector should follow. Check the five independent commands across pages. Ctrl-click a separate Division to add it, then Ctrl-click again to remove it. Click a stack to inspect one member. Changing selection alone should leave the clock and orders untouched.
3. Compare **Reports to**, the card's **Independent**, **Organic**, **Attached** or **Loaned** indication, and the current duty. Reports to is today's operational superior. Organic membership records the permanent parent. A march, frontline sector or reserve is a duty. Changing one need not change the others.

![Whole formation selected from the shelf](images/command-ux-performance-v1/command.png)

### 4–9 minutes · Send, extend and redirect a march

1. Select just the 1st Infantry Division. With no targeting tool active, **right-click** open friendly land a few hexes away. An intact command should accept a safe march directly. If a review opens, read who would leave duty before confirming.
2. **Shift-right-click** another friendly hex to extend the journey. Use **Relocate** to inspect members. A plain right-click replaces the remaining journey for accepted members. Try **Relocate → Plan formation march** to inspect an anchor and change facing. **Auto facing** follows nearby threats or the direction of travel. Cancel the preview to keep the previous order.
3. Resume, then pause. Select clear ground, then reselect the Division. Travel should continue when deselected and routes should return on selection. Compare Tactical, Formations and Macro. Dotted links show reporting, arrows show actual selected journeys and a cross marks a blocked destination. In an aggregate view a route can represent several units. Check individual members for exceptions. At arrival check the hold, then cancel the march or redirect it.

![Compact march review](images/command-ux-performance-v1/march.png)

### 9–13 minutes · Join and leave a sector

1. Start **Ctrl-right a Corps sector** (`march-join`). Keep the selected independent Division. **Ctrl-right-click** a visible stretch of friendly frontage between counters. Inspect the proposed Corps and operation together. Cancel once, verify no change, then repeat and **Confirm**.
2. Press **V** or use **Leave front** where offered. Confirm the withdrawal. The Division should still report to its Corps. **Inspect → Go to parent** follows the current superior. **U** requests a reporting change instead. A protected sector may need replacement coverage first.
3. Click the rail without modifiers. Look for the highlighted command, responsible sector and physical coverage. Compare the selected line with the map at wider zoom. A post left empty, someone travelling to it and someone physically holding it are different states.

![A selected frontage and its responsibilities](images/command-ux-performance-v1/line.png)

### 13–17 minutes · Cover a pocket

Start **Assign the first pocket** (`contain`). Open **A Army 1 → Inspect → Operations → Hostile pocket → Review mission**. **Highlight contact** should trace the actual perimeter. Use **Next command** to see a refusal, then **Previous command** and **Confirm mission** with A 3rd Infantry Division. The nine Battalions get separate containment duty. The Army's offensive roster stays at 25. Use **Inspect assigned mission → Highlight mission**, then **Release mission → Confirm release** while paused.

![Independent containment alongside the Army offensive](images/command-ux-performance-v1/contain.png)

### 17–20 minutes · Check the force picture

Start **Local advantage** (`local`). Select the Army and open **Inspect → Operations → Force assessment → Compare sectors**. Use **Locate opportunity**. The overall comparison is 84 against 90 (0.93×), while one approach is 26 against 10 (2.60×). The report should leave orders alone. Save, reload and compare the selected command's report at the same tick.

![Local force assessment](images/command-ux-performance-v1/force.png)

## Extended checks

### Movement, hierarchy and intervention

| Opening | Action and expected result | Investigate if |
| --- | --- | --- |
| **Move an Army** · `march-army-move` | Right-click friendly ground. Follow each Corps, then its children. Inspect the grouped assembly and HQ positions. | The Army directly takes over Battalion execution, or creates an HQ. |
| **Two Divisions** · `march-two` | Ctrl-select two independent roots and choose a friendly anchor. Compare the two nearby assembly areas. | Only one root receives an accepted batch or either is duplicated. |
| **Regiment without HQ** · `march-organic`, **Move a Brigade** · `march-brigade`, **Move a Regiment** · `march-regiment` | Select through the OOB, order a march and compare anchor placement. Near threats an HQ can stay behind the approach. | An HQ appears for a virtual anchor, or an unrelated formation moves. |
| **Leave duty and assemble** · `march-release` | Read the eight routine releases. Cancel, repeat and confirm. Compare the old front, remaining participants and new travel. | Cancellation changed duties or protected members were silently pulled away. |
| **Protected Battalion** · `march-duty`, **Partial assembly** · `march-partial`, **Full HQ destination** · `march-full` | Check exclusions, existing individual orders and the refusal or partial result. Try a clear friendly point. | An engaged unit leaves combat, unsafe minority movement succeeds, or a refusal destroys the old queue. |
| **Capture and hold** · `march-advance` | Confirm the point at (1, 2). Resume through contact. Separately, in **Move a Division**, right-click nearby hostile land. Stage nearer before retrying a distant point. | The command teleports across contact, loses its hold or treats a hostile point as a friendly march. |
| **Reload mid-march** · `march-load` | Save, reload, compare members, endpoints and exclusions, then resume. | A queue restarts from scratch or arrival releases the hold without an order. |

For assignment in ordinary Free Play, Ctrl-select independent commands and use **+ New Corps** or **+ New Army**. Open **Reports** and follow a subordinate back to its parent. Ctrl-right-click a friendly Army or Corps portrait or exposed HQ. A lower command joins an Army through an eligible Corps. Review handoffs before confirmation. Check **Organise** for pending work. A fresh attachment must not quietly join an existing offensive. Use **Transfer or unassign** (`march-corps`), **Assign through Army** (`march-army`) and **Pending shared march handoff** (`march-pending`) to compare. A later manual order should survive cancellation of earlier automation.

On a small screen, look above the selected Division for the links to its Army and Corps. Try both links. They should change selection without moving anyone. If you see only one link, follow it one level at a time.

![A Division with both superior commands in the header at 1280 × 720 and 125% scale](images/command-ux-performance-v1/compact.png)

### Loans and existing battle groups

1. Choose **Scenarios → Developer / Legacy → Battle Groups and Supply - Guided Sandbox → Start Game**. In Tactical select Battalion 1020 at (−8, −2), then Ctrl-select 1040 at (−6, 3).
2. Choose **Inspect → Create battle group**, select **A Battle Group Host Regiment** (#112), give it a name and a 20-tick duration. **Preview / refresh** should show three organic Battalions and two loans. Confirm. No position, stock, parent record or physical HQ should change.
3. Inspect the host's formation move. Expect six participants including the HQ. Remove 1020 through **Manage battle group** and confirm. Give 1040 a manual move, save and reload. Run past expiry. The loan returns and its later manual order survives. The host remains. Repeat without a duration and use **Preview dissolve → Confirm dissolve**. See the [guided map and supply checks](battle-groups-supply-demo.md).

### Fronts, recovery and the opponent

- **Read a line.** Rear T marks point into friendly territory. Outward chevrons mark an active offensive primary. Diamonds distinguish a closed component and short bars a detached open span. Ivory picks out selection. Read the mission label to tell containment from reduction. Held counts use physical positions. On a selected source, an empty-position cross or inbound marker describes coverage. Use **Inspect → Operations** for exact assignments, reserves and gaps when labels give way to counters.
- **Compare duties.** Resume **3rd Division · reduce** (`reduce`), **Contest the link** (`reconnect`), **Detached northern front** (`sectors`) and **Two pockets · two commands** (`dual`) separately. Check independent participants, the end of containment on reconnection and separation from the Army's primary. A secondary must never acquire the primary objective.
- **Recover one approach.** In **Stalled advance** (`stalled`) choose **Review recovery → Locate hex**. Use **Next blocker** for evidence and **Next recovery option** for the action. Choose **Reconsider blocked approach** for A Corps 1, unit 1027, (6, −5). Read the receipt and resume. Compare **Milan · approach revised** (`recover`). Expect movement or engagement while the original failure at (7, −5) stays recorded.

![Locating a failed contact before recovery](images/command-ux-performance-v1/recovery.png)

- **Compare force estimates.** In **Understrength defence** (`weak`) change posture and inspect the reason. Compare **Reinforcement and recovery** (`reinforce`) at 1.20× and **Major offensive eligibility** (`advantage`) at 1.60×. In **Held command reserve** (`reserve`) the held Corps has 144 attack and contributes zero locally. In **Estimates change on contact** (`contact`) run from tick 8 to 21 and check enemy defence rises from 30 to 50 and observation age resets. Ratios describe planning evidence, never guaranteed combat results.
- **Test each country.** Start Free Play twice with **Human vs AI**, once per country. Confirm only the other side has an AI grant. For a pending operation use **B assigns containment · play A** and **A assigns containment · play B**. Check **AI** for country, last order and next review, then save and reload. Pause and choose **Country → Take over**. Existing orders should remain while new national reviews stop. Start a fresh **Human vs human** session and check neither side has inherited control.

If a click seems ignored, first check whether a panel, stack, review or drawing tool owns the pointer. Then check the selected country, physical unit versus command, current superior and pending handoff. Record the exact message with a screenshot. Report stale highlights, an old queue lost after a rejected replacement, missing counters or a changed order after simply opening a report.

[Verification and before/after screenshots](command-ux-performance-v1-acceptance.md) · [Simulation measurements](command-ux-performance-v1-simulation.md) · [Rendering measurements](command-ux-performance-v1-rendering.md)
