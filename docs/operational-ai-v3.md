# Project Echelon · Operational AI V3

Independent missions give a second command responsibility for one pocket or detached front. The Army continues to delegate its primary to its Corps. Recovery lets a player reconsider a particular obstruction without restarting the offensive.

[Gameplay review menu](images/operational-ai-v3/reviews.png) · [Architecture](architecture.md#independent-frontage-and-local-recovery) · [Headless comparisons and replay](operational-ai-v3-verification.md) · [Commands and changed files](operational-ai-v3-acceptance.md)

## Play it

Install the [Northern Italy V3 package](northern-italy-v3-package.md), run `cargo run -p ech_app --locked` and open **Scenarios → Developer / Legacy → Gameplay review**. Scroll for the lower rows. Every opening pauses in ordinary Northern Italy Free Play. All use the same scenario identity, map and saving rules. No snapshots of desired outcomes are installed. A failed command prevents publication of the opening.

| New opening | CLI key | Tick | What to check |
| --- | --- | ---: | --- |
| Assign the first pocket | `contain` | 102 | Compare the independent 3rd Division with the two Corps already executing Milan. |
| 3rd Division · reduce | `reduce` | 102 | Inspect the accepted reduction and follow both entries into hostile territory. |
| Contest the link | `reconnect` | 102 | B advances to (3, −3) while A contains. See how a restored link ends the duty. |
| Detached northern front | `sectors` | 191 | A separate command holds the detached open span after a real march to the map edge. |
| Milan · approach revised | `recover` | 384 | Resume an admitted alternate approach. Compare with the original **Stalled advance** at the same tick. |
| Two pockets · two commands | `dual` | 89 | Inspect both missions and their separate participants. |
| B assigns containment · play A | `adaptive`, human A | 79 | Open the AI brief for B's accepted order. |
| A assigns containment · play B | `adaptive`, human B | 111 | Inspect A's order, then take over while paused. |

The original fourteen rows remain available. The original AI openings retain policy 2. The **Human vs AI** option in a new Free Play game and the two adaptive rows use policy 3. **Human vs human** remains the manual default. For direct launch from PowerShell, use one of the following in a fresh shell.

```powershell
$env:ECH_FRONTAGE_REVIEW='contain'
cargo run -p ech_app --locked -- --scenario=free-play --faction=a
```

```powershell
$env:ECH_FRONTAGE_REVIEW='adaptive'
$env:ECH_FREE_PLAY_OPPONENT='1'
cargo run -p ech_app --locked -- --scenario=free-play --faction=b
```

For normal play close that shell or clear both variables. The manual rows use Country A with no AI flag. To see the other adaptive opening, change the faction to `a`.

### Assign and release

1. Start **Assign the first pocket**. Select **A Army 1 → Inspect → Operations**. Find **Hostile pocket** and choose **Review mission**. The proposed A 3rd Infantry Division has nine available Battalions and the contact has ten edges. **Highlight contact** shows the exact perimeter.
2. Use **Next command** to see why an ineligible command has no confirmation button. Return with **Previous command**. **Close review** abandons the preview without sending an order.
3. Choose **Confirm mission** for containment. **Inspect assigned mission → Highlight mission** shows the accepted duty. Resume and follow the independent approach. Its members stay outside the Army's 25 admitted participants. An accepted player order takes precedence over mission work for that Battalion.
4. Pause, choose **Release mission** and **Confirm release**. Inspect the former duty through **Inspect missions**. Reassign a still-valid pocket if desired. To authorise reduction, use **Plan reduction** before confirming.

[Compact preview](images/operational-ai-v3/mission-preview.png) · [Assigned](images/operational-ai-v3/mission-assigned.png) · [Release](images/operational-ai-v3/mission-release.png)

### Compare the independent fronts

* **3rd Division · reduce** starts just after confirmation. Inspect the mission, resume and watch (1, −3) and (2, −3). Both start B-controlled and vacant. They change hands through ordinary entry. The mission completes when clearance is proved. An occupied target requires adjacent eligible attackers and the existing faction-aware estimate. A defended target and partial withdrawal were tested separately on a synthetic fixture. The playable reduction demonstrates movement and capture.
* **Contest the link** adds B's ordinary advance orders. Inspect the approach and any battle in its path. When B restores the link at (3, −3), the isolated contact rejoins the primary. The separate duty ends. There is no scripted combat on the bridge.
* **Detached northern front** begins after Battalion 1012 advances through six waypoints ending at (3, −22). Use **Inspect assigned mission → Highlight mission**. Compare the twelve detached edges with the 23 primary edges. The Corps scopes cover only the primary. A separate boundary regression exercises an open split where dropping the independent duty must suspend delegation.
* **Two pockets · two commands** uses a different Army roster. Use **Inspect missions → Next mission**. Formations 112 and 130 each have an independent order. Releasing one does not enrol either in the Army.

[Reduction](images/operational-ai-v3/reduction.png) · [Contest the link](images/operational-ai-v3/reconnection.png) · [Detached front](images/operational-ai-v3/secondary.png)

### Diagnose Milan and change one approach

Start **Stalled advance**. Select A Army 1 and compare the OOB, shelf, Offensive Plan and **Inspect → Operations**. Both Corps still have orders. The original position at tick 384 has **1 of 4 targets, 25 ready, 0 moving, 0 fighting, 2 blocked routes, one failed contact and critical gaps**. It has 3,000 of 3,000 local stock and no low-supply units. The paused native digest remains `74a66947246678d16a26e8a9b536062136e3b451d50125e92c03f9d4edf2dfa8`.

A full stack at (6, −5), a failed contact at (7, −5) and coverage obligations are real constraints. A ready Battalion may be holding, in reserve or unable to enter the next cell. The defect was that one blocked approach could have no way around the stack inside its narrow lane, even where adjacent friendly transit was available. Neither the active-order flag nor the readiness count showed this.

1. Choose **Review recovery**. Use **Locate hex** on the failed contact. **Next blocker** pages through the evidence. **Inspect unit** and **Inspect battle** appear where an ID is available. Browsing does not submit a command.
2. Read the proposed action on its own line. It names the affected Corps, Battalion and hex. **Next recovery option** changes this choice independently of the evidence page. For the reproducible run select **Reconsider blocked approach**, A Corps 1, unit 1027, (6, −5).
3. Press that named action. Check the receipt, resume and watch 1027. In the native run it moved or engaged by tick 390. The simulation replay put it at (7, −6) by tick 408, from (5, −5). The original objectives and the failure at (7, −5) remained. **Milan · approach revised** starts just after step 2's chosen amendment is accepted.
4. To try commander review, restart **Stalled advance**, open **Inspect Corps** for A Corps 1, then **Commander intelligence**. Select **Assisted**, advance a tick and examine the proposal before approving. **Delegated** can act only with both operation management and resume enabled. **Manual** waits for a player command.

**Seek another approach** avoids the failed hex. **Reactivate this contact** is a distinct request against the indicated hex when a sole failed participant can retry its own objective. Admission checks current adjacency, exposure and estimated support. A refusal leaves the failed contact intact. A change in posture or a ready reserve alone cannot authorise that retry. Held reserves, obligations to cover gaps, player queues, existing engagements, handoffs, local tasks and existing exploitation commitments constrain who can act. The existing reserve and defensive systems still make their own decisions. The review does not promise a route, an attack or a victory.

[Stall and blockers](images/operational-ai-v3/milan-stalled.png) · [Activity after admission](images/operational-ai-v3/milan-recovery.png)

### Review the national opponent

Open either adaptive row. Press the **AI** header control and read the country, latest order, admission, Army progress and next review. F3 opens decision history. Pause and open **Country → Take over**. The host ends AI control, preserving admitted orders. Save during an approach or battle and reload to compare the active mission and next deadline.

For these starting forces policy 3 sets aside the small reserve and keeps a Division independent, leaving three roots for one Corps. The earlier policy groups four roots into two Corps. This changes the opening and first-contact times by design. V3 AI B assigns formation 240 at tick 79. AI A assigns 140 at tick 111. Each assignment is **Contain**, which cannot initiate reduction. The original two-Corps coordination reviews remain playable. On the observed six-day paths both countries chose containment. The recovery command path is exercised directly at Milan and through the Corps policies. A national review can request it when there is no remaining activity and the specific recovery conditions are met.

[AI A](images/operational-ai-v3/ai-a.png) · [AI B](images/operational-ai-v3/ai-b.png)

## Boundaries

* Maximum eight retained active or suspended missions, 32 records, 32 participants and 96 contact edges per mission. A pocket flood is limited to 256 cells. Reviews occur on observed topology change, membership transition or an eight-tick deadline. A rotating cursor caps staging at eight searches per mission review and two alternatives per Battalion, with a 192-tick route horizon. Reduction also checks direct adjacent entry. National review considers up to four secondary contacts and four independent candidates each.
* A mission cannot acquire a child automatically after a split. Only the original stable identity with proved overlap can continue. A secondary merger stops both duties pending explicit reassignment. A pending projection grants no execution. Reconnection and clearance use the committed topology and actual control. Source deletion, accepted overrides and explicit release clean up owned work.
* Recovery lists up to 32 blockers and 32 options. The amendment carries the current local source, generation, plan revision, participant, origin and obstacle. An alternate approach can use currently friendly neighbours of the original lane within four hexes of the origin. It excludes failed and secondary contacts, rechecks entry and retains the objective and breach limits. Recovery remembers up to 16 attempts per plan and 64 plans with an eight-tick duplicate guard. Inspections run no route solver.
* Earlier saves and the installed terrain package remain usable. Sessions with mission or recovery history use V12, including after takeover. A game with neither retains its existing envelope. The branch introduces no dependencies or map changes.
