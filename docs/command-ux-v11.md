# Project Echelon command UX V1.1 player testing guide

This guide covers the command transition fixes in the Northern Italy Free Play sandbox. The prepared openings start paused and use the ordinary scenario, terrain, command system and save identity. Each test is repeatable from a fresh opening. The 15-minute smoke check covers the five failures reported during manual play. The extended checks exercise the same systems together.

## Open the tests

Install the [Northern Italy V3 package](northern-italy-v3-package.md). From the repository root, launch the game with `cargo run -p ech_app --locked`.

Choose **Scenarios → Developer / Legacy → Gameplay review · Free Play**. Expand **Command UX V1.1** to see the five corrective openings. You can also search by the key in the table below. Click the opening to read its starting state, controls, expected result and duration, then click **Start test**. In a current game, confirm **Replace session and Start**. Choose **Back to current session** if you want to retain your current position, orders and pause setting.

![Collapsed review categories](images/command-ux-v11/browser.png)

![Selected opening with its key and test instructions](images/command-ux-v11/brief.png)

Press **F1** or use **Keys F1** to read the current test and command shortcuts. Scroll the guide if the window is short. **F1** or **Esc** returns to the previous panel. **Next test** in the guide or the **Menu** advances to the next opening within its category after replacement confirmation. Finish or cancel a draft before switching panels. You can also return to the browser and select any other test.

For a direct launch, set the opening key in a fresh PowerShell session. All five corrective openings are manual Country A games.

```powershell
$env:ECH_FRONTAGE_REVIEW = 'ux-hold-front'
cargo run -p ech_app --locked -- --scenario=free-play --faction=A
Remove-Item Env:ECH_FRONTAGE_REVIEW
```

Use **Space** or **Resume** to run the simulation, and pause before reviewing orders. Plain **1** to **5** change clock speed. Speed 5 is useful for long rear-area marches. It advances up to 96 simulation ticks per real second. Use a lower speed when inspecting contact and individual Battalion progress. Use **WASD** or middle-mouse drag to pan, the mouse wheel to zoom, and **Home** to return to the startup view. The **Tactical** view exposes individual HQs and Battalions. Click a stack badge to select a specific member when counters overlap. Use **O** for the Order of Battle (OOB), and search by stable formation ID, such as `#F110`, if a card is out of view.

Coordinates in this guide are micro-hex axial coordinates `(q, r)`. Click a clear map hex to read its coordinate before selecting the command and issuing an order to that location. For the frontline test, locate the two ends before entering the drawing tool and keep the friendly border visible. Selection of clear ground can change the current selection, so reselect the intended command before issuing an order.

## 15-minute corrective smoke check

All five openings are under **Gameplay review → Command UX V1.1**. The times are approximate and start with the game open. Keep a note of the selected formation, the current tick and its latest order receipt. An accepted command and a physical arrival are separate observations. Inspect both before moving to the next test.

| Minutes | Opening | Key | Starting state |
| --- | --- | --- | --- |
| 0–4 | Deploy after assembly | `ux-hold-front` | Tick 600, selected Corps at (-7, 6) with 18 assembled Battalions and the retained arrival hold |
| 4–6 | Transfer during a march | `ux-active-transfer` | Tick 12, independent 1st Infantry Division marching, Corps 2 available |
| 6–8 | Transfer after arrival | `ux-held-transfer` | Tick 600, independent 1st Infantry Division assembled and holding, Corps 2 available |
| 8–11 | Move an idle Army | `ux-idle-army` | Tick 600, Army with no frontage and a subordinate Corps holding at (-7, 6) |
| 11–15 | Move independent Divisions together | `ux-multi` | Tick 0, independent 1st and 2nd Infantry Divisions, 1st selected |

### Deploy after assembly

1. Keep the Corps selected. Open **Relocate** and inspect the arrival status and member destinations. The Corps contains the 1st and 2nd Infantry Divisions. Their 18 Battalions have reached assembly positions and the HQs are counted separately.
2. Return to the selected Corps. Choose **Draw front** on the toolbar or **Draw frontline** in the inspector. Use **Freehand** to drag along the friendly border on the east side of `q = 0`, beginning at the northeast edge of `(0, -4)` and ending at the east edge of `(0, 3)`. The intended boundary follows the northeast and east edges of the eight consecutive friendly hexes. You can alternatively choose **Endpoints**, click the first edge and then the last edge, and inspect the connected preview.
3. Read the review and choose **Confirm** (or press **Enter** when the drawing preview owns the keyboard). The accepted line should have the intended Corps as owner. The compatible assembly hold releases. Cancel before confirming if the selected owner or preview is wrong.
4. Resume, then pause and click the committed line away from counter faces. Inspect its deployed staffing and physical coverage. Some posts may initially be empty or incoming as units travel. Run until at least eight friendly coverage positions are physically held. In **Tactical**, follow several of the former assembly Battalions and check that they occupy the assigned friendly cells. The previous assembly position should cease to be their retained movement duty.

![Reviewed frontline after assembly](images/command-ux-v11/review.png)

![Battalions physically holding the new line](images/command-ux-v11/held.png)

The failure returns if the line claims members while those same eligible Battalions remain permanently behind it on the completed assembly hold. A coverage gap can still exist for valid reasons. Use the inspector to read the actual reason.

### Transfer during a march and transfer after arrival

Run the next two openings separately. For each, use these same selection and transfer controls.

1. Select the **1st Infantry Division** (formation 110) from its card or OOB. Open **Relocate** to see whether the march is active or has completed. In the active case it is already underway at tick 12. In the completed case the Division has arrived and is still holding its assigned positions at tick 600.
2. If the shelf is narrow, click **Panels** to free space. With the Division still selected, hold **Ctrl** and right-click the **Corps 2** portrait or exposed friendly Corps HQ. Keep Ctrl held through release. The review should identify the source Division, the destination Corps and the treatment of its march. Choose **Confirm** after checking that it is a reporting transfer.
3. Inspect the Division's **Reports to** value and parent link. Resume and check that the reviewed transfer resolves without waiting indefinitely for its routine movement or arrival hold. Expect the compatible journey or completed hold to retain its original destinations and duties until another admitted order replaces them. Changing the reporting relationship alone does not deploy the Division to a new frontage.
4. Repeat the test with **Transfer after arrival**. Check the same reporting relationship and physical position. Try cancelling the review once before confirming. Cancellation should preserve reporting, the existing march and physical positions.

![Reporting transfer review](images/command-ux-v11/transfer.png)

If a transfer is genuinely blocked, open **Organise** and read the pending reason. Use **Review blocking march** to inspect the owning operation. Cancel it explicitly through **Relocate → Cancel move** only when you intend to release that whole march. **Cancel pending handoff** abandons the waiting change and retains the prior command.

![A shared march blocks an active join. The two buttons lead to different outcomes.](images/command-ux-v11/pending.png)

### Move an idle Army

1. Start **Move an idle Army**. Select the Army card or its OOB row. It has no active frontline. Its subordinate Corps is already holding at `(-7, 6)`.
2. In the default map tool, right-click friendly `(-5, 1)`. Review the transfer of the compatible Corps hold to the new Army march and choose **Confirm move**. Resume.
3. Open the Army subordinate roster, inspect each Corps and its own members, and follow their HQs. The Army should have an admitted journey and its Corps should execute their assigned assembly areas. The previous compatible Corps hold should no longer keep those members at the old destination. Wait for physical arrival and inspect the new hold.

![Army assembly movement](images/command-ux-v11/army.png)

### Move independent Divisions together

1. Start **Move independent Divisions together**. Use **Tactical** if the counters are aggregated. Double-click the 1st Infantry Division HQ (110), keeping modifiers released. The resulting selection is the whole formation. Single-click on that HQ alone to verify that it selects the physical unit, and double-click again to restore formation selection.
2. Hold Ctrl and double-click the 2nd Infantry Division HQ (130). Both independently commanded Divisions should appear in the selected formation set. Keep Ctrl held through both complete clicks. You can perform the equivalent toggle with **Ctrl-click** on its card or OOB row. Ctrl-click its card once to remove the command, then repeat to restore both. Ctrl-double-click adds a whole formation and keeps an already selected formation selected.
3. With both selected, right-click friendly `(-7, 6)` in the default tool. Confirm any review and resume. Compare both formations in the inspector. Each gets a separate coherent assembly area and the effective command roster remains independent. Both physical HQs and eligible Battalion units should move. Check that their destinations and routes survive a change of camera zoom and reselection.

![Two independent whole formations selected for movement](images/command-ux-v11/selected.png)

## Extended player checks

### One continuous fresh Free Play game

This sequence starts without prepared movements, hierarchy changes or frontlines. Allow additional time to inspect physical movement, wait for arrival and make a save.

1. Choose **Scenarios → Northern Italy → Free Play**, **Play as Country A**, **Human vs human**, then **Start Game**. Remain paused. Open the OOB **Independent** view or use the independent command cards. Select 2nd Infantry Division (130), then Ctrl-click the 3rd Infantry Division (140). Choose **+ New Corps**, review the selected subordinates and choose **Confirm**. A new Corps portrait should appear and both Divisions should report to it. The 1st Infantry Division should still be independent.
2. Double-click the physical HQ of the 1st Infantry Division (110), or select its card. Right-click `(-7, 6)`. Inspect **Relocate** and confirm a review if one is offered. Resume at a suitable speed until the HQ and eligible Battalions arrive at their own nearby assembly cells. Pause and check the completed hold.
3. Select the 1st Division, hold Ctrl and right-click the new Corps portrait. Review the reporting transfer and confirm. Open **Inspect** and check **Reports to**. Check the 1st Division's retained hold and confirm that its administrative history remains available. Use **Go to parent** or select the Corps card.
4. With the Corps selected, choose **Draw front** and trace the northeast and east edges of `(0, -4)` through `(0, 3)` as in the smoke test. Confirm this new Corps-owned line and resume. Check the old assembly hold and the current deployed staffing. Follow the selected units in Tactical until actual friendly contact positions are occupied. Inspect the line and all three Divisions' sectors. The authored Corps now has three Divisions and 27 assigned Battalions in this test. Wait until at least eight coverage positions are physically held and check actual member positions. Read the available strength and reserve roles for each sector.
5. Pause. With the Corps still selected, press **V** or use **Organise → Leave Frontline [V]**. Review ending the Corps-owned line and its delegated sectors, then confirm. Check that the reporting relationships persist, that the line ends, and that eligible members have left the corresponding frontline duty.
6. Close **Organise** using **Panels** if it remains open. Select the Corps card again and close any reports tray. Right-click friendly `(-5, 1)` and resume. Inspect the new march and physical movement from the former line toward the assembly area. Wait for completed assembly and record positions. The new movement should operate as a separate admitted order. Save this state with **Menu → Save Game** and reload it. Verify the same command relationships, current destinations and positions. Resume or issue a fresh order when ready.

![V review for the Corps with 27 Battalions and eight physically held positions](images/command-ux-v11/withdraw.png)

![The same Corps assembled after the second march](images/command-ux-v11/remarch.png)

Repeat the flow in a fresh manual sandbox as Country B. Use the corresponding founding commands 210, 230 and 240 and friendly territory on B's side. B's border is the reverse of A's east-facing line. Choose legal empty B-controlled rear cells and confirm the actual position and duty outcomes.

### Commands, transfer protections and replacements

Open each category under **Scenarios → Developer / Legacy → Gameplay review**. The browser brief gives the starting state and full key. Try both paused and running orders at close Tactical view, Formations view and Macro view. Repeat with a compact window and enlarged UI. Use the stack list when counters overlap. OOB row and command card selection should agree.

| Category and opening | Procedure and expected result |
| --- | --- |
| Essential tests → Select the HQ alone (`march-single`) | Right-click friendly ground with one physical HQ selected. Double-click the same HQ to select the whole command. Check which participants are admitted on the next order. |
| Essential tests → Move a Division (`march-direct`) | Send it to a friendly anchor, Shift-right-click a second leg, then plain right-click another destination. Check the retained and replaced pieces of its journey. |
| Essential tests → Ctrl-right a Corps sector (`march-join`) | Ctrl-right-click exposed friendly frontage. Review joining the sector and reporting together, cancel once, then confirm. Press V, review withdrawal and confirm. Inspect its retained parent. Rejoin explicitly. |
| Essential tests → Leave duty and assemble (`march-release`) | Review the proposed routine releases, cancel and repeat. Confirm, run to arrival, then redirect. Inspect protected members and former sector duty. |
| Formation Movement → Transfer or unassign (`march-corps`) | Change to another Corps with Ctrl-right-click, then press U and confirm unassignment. Check effective reporting, existing movement and organic parent. |
| Formation Movement → Pending shared march handoff (`march-pending`) | Inspect the protected shared march and pending handoff in Organise. Cancel the pending request, or review the actual blocking march and explicitly release its owner before trying again. |
| Formation Movement → Move an Army (`march-army-move`) | Start with a freshly formed Army and no frontage. Right-click friendly land. Check Corps delegation, physical HQs and unique participant membership. |
| Formation Movement → Move a Brigade (`march-brigade`), Move a Regiment (`march-regiment`), Regiment without HQ (`march-organic`) | Compare a physical HQ anchor with the member-based anchor of the HQ-less Regiment. Issue a nearby friendly march and check actual member movement. |
| Formation Movement → Protected Battalion (`march-duty`), Full HQ destination (`march-full`), Partial assembly (`march-partial`) | Inspect the individual order exclusion, full stack and partial arrival. Attempt an unsafe replacement to see the refusal. Check that protected or rejected recipients retain their earlier work. |
| Formation Movement → Reload mid-march (`march-load`), Redirect or queue (`march-repeat`), Manual override (`march-override`) | Save and load an active parent journey, then redirect and queue. Give one Battalion a manual order and cancel the parent. Verify the later manual order survives. |

Use **Organise → Resume frontage** when a retained compatible march is holding eligible members away from an assigned line. Read the release review and confirm only if you intend those members to return to their frontline. If the blocker is a higher command's shared march, **Review blocking march** opens its actual owner. The owner can explicitly cancel the move if you want all affected branches to release. Combat engagements, manual orders, attachments and pending protected handoffs must retain their explicit safeguards. If a request is rejected or cancelled, compare both the previous movement and duty before retrying.

### Existing battle groups and loans

Choose **Gameplay review → Battle groups → Battle Groups and Supply · guided sandbox**. This opens the legacy scenario detail. Click **Start Game**. The same scenario remains directly available from **Developer / Legacy → Battle Groups and Supply - Guided Sandbox**.

1. In Tactical, select Battalion 1020 at `(-8, -2)`, then Ctrl-click Battalion 1040 at `(-6, 3)`. Choose **Inspect → Create battle group** and select **A Battle Group Host Regiment** (112). Give the group a name and duration of 20 ticks. Choose **Preview / refresh**, then confirm. The preview should show three organic Battalions and two temporary loans. Creation should preserve their prior physical positions, stock and administrative ancestry.
2. Select the host and issue a formation march to friendly territory. Inspect the five Battalions and separate HQ. Resume and check that eligible current members travel.
3. Open **Manage battle group**, detach 1020 and confirm. Give 1040 a manual order. Save the game while the loan and manual order remain active, then load and resume beyond expiry. Check the donor relationship resumes and the later manual order persists. The host and organic members remain. Repeat with an unlimited loan and use **Preview dissolve → Confirm dissolve**. See [the guided sandbox examples](battle-groups-supply-demo.md).

### Operational AI, containment and intelligence

| Category and opening | Procedure and expected result |
| --- | --- |
| Operational AI V3 → Assign the first pocket (`contain`) | Select A Army 1, **Inspect → Operations → Hostile pocket → Review mission**. Highlight the contact, confirm the independent 3rd Division's mission, resume, then inspect and release it. Its participants remain separate from the Army offensive. |
| Operational AI V3 → 3rd Division · reduce (`reduce`), Contest the link (`reconnect`), Detached northern front (`sectors`), Two pockets · two commands (`dual`) | Use **Inspect assigned mission → Highlight mission** and **Inspect missions → Next mission**. Observe clearance, reconnection and separate duties. Ending one secondary mission must preserve the other and the primary's objectives. |
| Operational AI V2 / V2.1 → Stalled advance (`stalled`) and Operational AI V3 → Milan · approach revised (`recover`) | In the stalled case use **Inspect → Operations → Review recovery**, **Locate hex** and **Next blocker**, then review the option to reconsider approach for unit 1027 at `(6, -5)`. Compare the accepted revision with the prepared recovery. The contact failure at `(7, -5)` remains recorded. |
| Operational AI V3.1 → Understrength defence (`weak`), Local advantage (`local`), Reinforcement and recovery (`reinforce`), Major offensive eligibility (`advantage`) | Select Army or Corps, **Inspect → Operations → Force assessment**. Use **Compare sectors**, **Locate opportunity** and **Set force posture**. Compare 0.93× overall, 2.60× local opportunity, 1.20× recovery and 1.60× eligible case. Inspection alone leaves orders intact. |
| Operational AI V3.1 → Held command reserve (`reserve`), Estimates change on contact (`contact`) | Review reserve commands. The held Corps has 144 attack power and contributes zero to available local attack. In the contact case run from tick 8 to tick 21 and compare observations. The enemy defence estimate rises from 30 to 50. |
| Operational AI V3 → B assigns containment · play A and A assigns containment · play B (`adaptive`) | Open the AI header, inspect the country and latest order, check history with F3. Save and reload while the opponent is active. Pause and use **Country → Take over**. The host grant changes and existing admitted orders persist. |

In the manual Free Play sandbox, choose **Human vs AI** explicitly for a new game. Run one session as A and another as B. Only the opposing country should have the national AI grant. For local intelligence, select a formation with assigned operations and open **Commander intelligence** in Inspect. Try **Assisted**, advance a tick and review the resulting proposal before approving. **Manual** remains the default and **Delegated** requires the matching permissions. A fresh Human vs human session should restore explicit player control of the manual sandbox.

## Read the result in the inspector

**Reports to** is the current operational superior. The organic parent records the permanent administrative structure. An active march, completed hold, frontier assignment, reserve role or manual unit order describes a current duty. A player can change the reporting relationship while eligible units continue a compatible journey. A frontline assignment reviews and releases incompatible routine march duties before deploying eligible units.

**Assigned** and staffing counts describe responsibility and available personnel. **Held** counts positions with physical defenders. **Incoming** identifies marching defenders, and empty coverage positions need additional deployment. Inspect actual Battalion counters and their coordinates when checking whether a front has been occupied. A tally of 18 assigned Battalions cannot establish the positions of those units on its own.

**Force ratio** divides available local attack by the upper deployed enemy defence estimate. 1.00× is approximate parity. The figures may be rounded and observations can be partial, outdated or entirely unknown. A held reserve contributes separately and must receive an eligible commitment order before it joins the available local attack. Read the observation age, posture and eligibility reason in **Force assessment**. Combat results depend on the actual contact, participating units, readiness and terrain.

If an expected order is blocked, read the latest receipt or pending reason in **Inspect**, **Organise** or **Relocate**. Record the frame or screenshot, selected command and faction, scenario key, current tick, requested destination, actual member positions and earlier duty. For a failed replacement, check that the old order and protected members are preserved. For a claimed arrival, check that the member has physically reached its destination. These observations make a failed test reproducible.

The previous [Formation Movement V1.2 control reference](formation-movement-v1-2.md), [command UX player guide](command-ux-performance-v1.md), [frontline authoring guide](frontline-authoring-v2.md) and [Operational AI V3.1 player guide](operational-ai-v31.md) provide further background and older checkpoint-specific controls.
