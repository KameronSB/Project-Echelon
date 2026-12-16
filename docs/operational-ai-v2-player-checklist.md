# Project Echelon · Player checklist for Operational AI V2

[What changed](operational-ai-v2-dynamic-frontlines.md) · [Native examples and test results](operational-ai-v2-verification.md)

For [V2.1](operational-ai-v2.1-stabilisation.md), open **Scenarios → Developer / Legacy → Gameplay review** and click any opening. The original V2 command-line routes below remain available.

## Set up once

Use a fresh PowerShell window, the installed [Northern Italy V3 package](northern-italy-v3-package.md) and stable Rust 1.97.1 or later. Run these commands in a checkout of the version you want to play. They leave the ordinary build, save and layout folders alone.

```powershell
Set-Location E:\Project-Echelon
$root='E:/Project-Echelon/target/v2-player'
$env:CARGO_TARGET_DIR="$root/build"
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
New-Item -ItemType Directory -Force -Path $root,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_TEST_ARTIFACT_DIRECTORY | Out-Null
cargo build --locked -p ech_app
function Start-EchelonReview {
    param([string]$View='', [string]$Side='a', [switch]$AgainstAI)
    $env:ECH_FRONTAGE_REVIEW=if ($View) { $View } else { $null }
    $env:ECH_FREE_PLAY_OPPONENT=if ($AgainstAI) { '1' } else { $null }
    cargo run --locked -p ech_app -- --scenario=free-play "--faction=$Side"
}
```

Close the game between commands. Each line below is a complete launch after setup. All routes use **Northern Italy → Free Play**, a fresh start, the real installed terrain and the fixed simulation clock. They open paused. Omitting `-AgainstAI` means **Human vs human · Manual sandbox**. The side parameter is the human country. The flag only chooses the other country's national controller. There is no need to enable diagnostics, press Execute again or load a supplied save. The review names replay the stated opening commands during startup. They do not modify the scenario list. A slower debug build can take a few seconds.

## Smoke test without diagnostics

1. Run `Start-EchelonReview milan a`. Keep the clock paused. Select **A Army 1 → Inspect → Operations** if the pane is hidden. **Show · Hostile pocket** outlines the amber loop. Click **Show · A Corps 1**, then **Show · A Corps 2**. The highlight moves between sectors while the 25 admitted Battalions stay put.
2. Press **Resume** at Speed 1. The fighting and movement continue. Pause again after the counters move. An immediate loss of both Corps duties at the first pocket is a failure.
3. Close the game and run `Start-EchelonReview coordination b -AgainstAI`. Open **AI A** on the top strip. Corps 1 holds, Corps 2 leads and the brief reports an ongoing battle. No command is required.

## 1 · Surviving Army orders and the later stall

```powershell
Start-EchelonReview milan a
Start-EchelonReview continued a
Start-EchelonReview stalled a
```

1. Use the first line for Country A, Manual. The opening forms an Army from the 1st and 2nd Infantry Divisions, independent Brigade and Regiment. It leaves the 3rd Division independent. The Army draws the sixteen northeast and east edges at q = 0, r = −6 through 1. It assigns (10,−6) through (10,−3), chooses Aggressive and 10% reserves, executes and pauses and resumes the offensive at tick 4. The review stops at 102. Country B receives no commands.
2. On **A Army 1 → Operations** look for **Continuing**, 2/2 Corps executing, 25 admitted, 15 moving and 3 engaged. The nine-edge and sixteen-edge rows partition the 25-edge primary. Click a **BATTLE** marker and read the two sides, then close its panel. Use the persistent **A Corps 1** and **A Corps 2** cards to inspect their own rosters. Return through the Army card. **Hide Corps → Show Corps** only changes the shelf.
3. Resume at Speed 1 or use the second launch for the exact tick-192 comparison. Look for 47 primary edges and two pockets. Their ten and six edges stay outside the primary sectors. Open **Advanced** for the selected command. Click **Offensive → Plan settings** on the selected Army line to inspect objectives and blockers.
4. Use the last launch at tick 384. Expect one of four objectives, two capacity blocks and a failed contact. The order has stalled. Completion, a new objective or a reset of the failed contact would be incorrect. Compare [before](images/operational-ai-v2/before-384.png) with [after](images/operational-ai-v2/after-384.png).

## 2 · Clearing the pocket or reconnecting it

```powershell
Start-EchelonReview relief a
Start-EchelonReview reduction a
Start-EchelonReview rejoin a
Start-EchelonReview merged a
```

1. All four are fresh Manual games as A. **relief** adds orders for A's independent 3rd Division at tick 102. Its nine manoeuvre Battalions alternate Advance To (1,−3) and (2,−3). The Army receives no replacement participants. Select **A 3rd Infantry Div.** in the OOB, inspect **Overview** and click **A Army 1 → Operations** again. Highlight **Hostile pocket**. Do not add another order.
2. Resume and watch or use **reduction** at tick 175. The original ten-edge loop disappears as the two cells become friendly. A different six-edge loop remains. Confirm the two original Corps duties remain. A duplicate assignment or a persisting original loop after the next committed projection is a failure.
3. **rejoin** takes the other branch at tick 102. Country B used its own actor to send eight unengaged members of its 3rd Division to (3,−3). The ninth is already fighting. Keep the A Army selected and resume. B retakes the link at 196. **merged** opens at 197. Expect 63 primary edges, two Corps, 25 assigned and one separate six-edge contact. See [the merged front](images/operational-ai-v2/merged.png). Loss of both pockets or a third attack lane would be wrong.
4. For either branch use **Show** and **Clear** on the responsibility rows. With a line selected, **[** and **]** cycle components. The amber loop is territorial evidence. **No separate Corps assigned** means there is no automatic Army pocket mission. Detailed event and generation evidence is in the [verification report](operational-ai-v2-verification.md).

## 3 · Warning, breakthrough and response

```powershell
Start-EchelonReview approach a
Start-EchelonReview breakthrough a
```

1. Use Country A, Manual. A's 1st Infantry Division has a Preserve Line order on q = 0, r = −3 through 0. At 96 the B player gives its 1st Division Advance To (0,−2). No further player orders are needed. Select **A 1st Infantry Div. → Inspect → Operations**.
2. At 130 read **Serious · enemy approaching**, zero reinforcing and one unmet. Compare [the warning](images/operational-ai-v2/approach.png). Press **Resume**. Contact and an actual capture must precede the breakthrough warning. You can click the battle marker while combat is live.
3. Use **breakthrough** at 172. B has taken (0,−2). The priority is now **Critical · breakthrough** near (0,−1), one reinforcing and zero unmet. Keep the selection and resume toward day three. The replacement reaches (−1,−2) at 192 in this replay. A warning alone should never trigger withdrawal. If the forecast persists after the loss or a protected manual queue disappears, check **Defence**, **Operations** and **Advanced**.

## 4 · AI follow-up in either direction

```powershell
Start-EchelonReview coordination a -AgainstAI
Start-EchelonReview coordination b -AgainstAI
```

1. The first game has human A and AI B. The second reverses them. Both are fresh games after 295 ticks without human orders. Keep paused, click **AI** if the mission brief is closed and compare the roles, lead sector, formation reserve, live objective and next decision.
2. B's first Corps leads and its second holds. A's first holds and its second leads. A reports six moving and three engaged. The held Corps still belongs to its Army. One active lane with a secured sibling is expected. A second attack by the holding Corps or a new human order is a failure.
3. Press **F3 → Work / AI** to read the regroup, objective revision, chosen wing and accepted launch. Close that display, resume at Speed 1 and pause after the next decision. B commits its reserve at 329 and retains failed contact at 337. A regroups at 337 and launches another objective at 379. The two campaigns are intentionally different.
4. To start either side from day one, run `Start-EchelonReview -Side a -AgainstAI` or `Start-EchelonReview -Side b -AgainstAI`. Resume without issuing orders. The first battle opens at 137 for AI B and 88 for AI A. Select its map marker. A human intervention can change these times.

## 5 · Change the computer's choice

```powershell
Start-EchelonReview choice a -AgainstAI
Start-EchelonReview counter a -AgainstAI
Start-EchelonReview recapture a -AgainstAI
```

1. All three use Human A versus AI B. Open **AI B** and keep paused. The first two stop at tick 226. In **choice** the human waits. B advances with Corps 1 toward (−5,3), keeping the formation reserve back.
2. **counter** changes only the human orders after two days. At 192 A forms the same four-command Army as at Milan, draws northeast and east edges on q = −3, r = 0 through 3, draws the objective (0,0) through (0,3) and chooses Execute with default settings. The computer commits its own reserve and selects Corps 2 with a different objective. Expect **3 of 3 committed** and a lead sector from (−3,0) to (−2,0). There is no need to repeat the opening. Compare [waiting](images/operational-ai-v2/choice.png) and [counterattacking](images/operational-ai-v2/counter.png).
3. Resume or open **recapture** at 258. Look for **Contain**, **Ground lost since completion** and **4 of 5 held**. Compare the last accepted order with **F3 → Work / AI**. Repeating the old lead decision in both cases, renewing an offensive without review or claiming the lost ground is still held would indicate failure.

## 6 · Save, restoration, selection and authority

1. Run `Start-EchelonReview milan a`, fresh Manual. Pause at the supplied split and open **Menu → Save Game**. Enter a new name such as **Milan V2 102**, choose **Save**, then close the notice. Resume briefly and pause. Choose **Menu → Load Game → Milan V2 102 → Load saved game**. Close the notice. Select **A Army 1 → Inspect → Operations** again. Both lanes and the pocket return. Highlight and scroll positions can reset. Resume and compare with **continued**. No additional Execute should be needed.
2. In a separate `Start-EchelonReview milan a` game, select the independent 3rd Division, open **Organise**, then choose **Transfer to… → A Corps 1**. Read the affected duties and press **Escape** to cancel. The original command count and 25 admitted participants must be unchanged. Reopen the review and use **Confirm** only for an eligible transfer. Check **Command** and **Operations** separately. Additional command members cannot join the existing attack by selection alone. A pending transfer leaves ownership unchanged. See [live transfers and temporary attachments](live-command-handoff-v1.md) for the loan and return controls.
3. Run `Start-EchelonReview coordination b -AgainstAI`. Save and reload as above using a distinct name. Open **AI A** and check the same role, objective and next review. Pause and use **Country → Take over** for A. The AI strip disappears. The admitted Army orders survive. A new AI decision after takeover or a changed country before confirmation would be a failure.
4. To return to normal fresh Manual Free Play use `Start-EchelonReview -Side a`. Resume with no orders. Neither side should form an Army or start an attack. Use **Country** for local switching. **Hierarchy**, **Formations**, **Units** and **Independent** remain available. For the normal scenario browser, close the game and run the following.

```powershell
$env:ECH_FREE_PLAY_OPPONENT=$null
$env:ECH_FRONTAGE_REVIEW=$null
cargo run --locked -p ech_app
```

Choose **Scenarios → Northern Italy → Free Play**, country, **Human vs AI** or **Human vs human**, then **Start Game**. Existing specialised starts remain under **Developer / Legacy**. Close PowerShell to drop these process-local paths.
