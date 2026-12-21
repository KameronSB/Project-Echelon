# Tactical Formation AI V1

Use **Scenarios → Northern Italy — Free Play** for a normal game. Select
**Human vs human** for manual control and start as Country A. The game
opens paused. Country B has the same controls. See the [V3 package setup](northern-italy-v3-package.md)
for the required local map.

## Give a formation a destination

Select **Independent Commands** in the HUD. Filter by echelon or assignment
availability, or search the list. Each entry shows the effective Battalion
count and current duty. Select one command and use **Locate** to centre the
view. Ctrl-click adds or removes a command. The same selection works in the
OOB, the tray and on the commander shelf. **Close** collapses the tray.
The shelf keeps the organised command path and the active selection available.

| Where you right-click | What happens |
| --- | --- |
| Friendly ground | The formation marches to an assembly area. Physical units and HQs travel over time. A completed march holds its positions. |
| A traversable hostile point within four hexes of friendly contact | The formation tries to establish or reuse a coherent local front and capture and hold the point. Review changes to existing duties before confirming. |
| A superior's card with Ctrl held | The selected commands request a reporting change. An uncomplicated change can complete immediately. Review any consequential handoff. |

Use a plain right-click for a new tactical objective. Shift-right-click
queues a waypoint where permitted. A single click on a physical HQ selects
that unit alone. Double-click it to select its formation. Open a stacked
counter first if the HQ is sharing a hex.

[Independent commands](images/tactical-formation-v1/tray.png) ·
[Two selected Corps at 1280 × 720](images/tactical-formation-v1/two-corps.png) ·
[Army preview](images/tactical-formation-v1/army-review.png)

## Try a short review

Open **Developer / Legacy → Gameplay review · Free Play → Tactical Formation AI V1**.
Search by key, or expand the category. Each starts a separate paused Free Play
session with manual Country A control. **F1** shows the current brief.

| Key | Opening | Try it |
| --- | --- | --- |
| `tactical-regiment` | Tick 0, A's independent Regiment selected | Right-click (1, 2) and resume. Track three Battalions approaching and fighting for the point. |
| `tactical-brigade` | Tick 40, four Battalions approaching (1, 2) | Open Operations and compare the two Regiments. Resume to contact. The HQ stays behind the manoeuvre elements. |
| `tactical-contact` | Tick 82, A's 1st Division fighting at (1, 2) | Compare the three Regiments in Operations. Inspect the battle. Give one unengaged Battalion a rear destination, save and reload, then resume. |
| `tactical-army` | Tick 12, one independent Corps defending and one with a designated Brigade reserve | Select both in the tray and **Form Army**. The preview reports 34 Battalions, seven existing HQs and one new HQ. Confirm. Both Corps keep their positions and duties. |
| `tactical-depth` | Tick 600, two Divisions assigned to six Corps positions from (0, 2) through (0, 7) | Select #U1028 in OOB Units. Inspect → Operations shows rear support at (−2, 3), its 2nd Division sector and no outstanding route. All six frontline positions have defenders. |

![A Division in combat with the participant roles of all three Regiments](images/tactical-formation-v1/roles.png)

The roles show the last local review. **Attack** leads movement or contact.
**Support** can be moving up behind the lead or supporting combat. Check the
battle participants to see who is actually fighting. **Hold** can protect an
exposed position or wait for a legal step. **Reserve** withholds strength.
Small formations can have zero reserves. A failed contact needs explicit
reactivation. The formation does not silently choose a new objective.

A rear Battalion without a line slot can still have a real task. The
[unit report](images/tactical-formation-v1/rear-support.png) separates current
position, destination, movement route, responsible sector and the reason
for waiting. A gap, protected order, loss of organisation or unavailable
friendly route can prevent a move.

## Play through Army creation, combat and intervention

Start **ordinary Free Play** again, with no prepared review. Keep the game
paused for the first four steps. These instructions follow the native run.

1. Open the tray, select the 1st and 2nd Infantry Divisions and choose
   **Form Corps**. Confirm. Corps 1 has 18 Battalions.
2. Form Corps 2 from the independent Regiment, independent Brigade and
   3rd Infantry Division. It has 16 Battalions.
3. Select Corps 1 alone and choose **Form Army**, then confirm. Select the
   independent Corps 2 and Ctrl-right-click the Army card. Verify that the
   [OOB shows 34 Battalions under the Army](images/tactical-formation-v1/reporting.png).
   To create the Army in a single transaction instead, select both Corps
   before choosing **Form Army**.
4. Select the Army. Right-click friendly (−5, 1) and resume. Wait for all
   34 Battalions and eight HQs to finish assembling. Pause. If using Country
   B, march to (9, −3) instead.
5. Right-click the occupied hostile point (1, 2) for A or (−1, −2) for B.
   [Review ending the Army assembly hold](images/tactical-formation-v1/objective.png).
   Confirm. The Army retains the objective and delegates execution to a
   Corps. In these openings Corps 2 supplies 16 participants.
6. Resume at speed 3 and pause at [first contact](images/tactical-formation-v1/contact.png).
   Inspect the attacking and defending Battalions. Observe physical movement
   and combat before intervening.
7. Pick an unengaged participant, choose **Move** and select a nearby friendly
   rear hex with room. The [A run](images/tactical-formation-v1/override.png)
   sent #U1013 to (−5, 0). The B run sent #U2014 to (2, −4). If timing
   differs, choose an available participant. The objective and the existing
   engagement remain in place.
8. Save to a fresh slot, load that save while paused and inspect the same
   orders. Resume and check the [physical arrival](images/tactical-formation-v1/resumed.png).
   A later automatic duty can resume once a manual queue finishes.

### When an order cannot proceed

A Corps with its own defence, combat, march or reserve can keep those duties
under a new Army. The new superior alone does not release a line. A later
march or objective can require a separate review. Resolve a pending transfer
at either end first. Use the existing handoff controls to release or transfer
an incompatible superior, or finish the separate containment mission. Review
timed assignments before reparenting. The game has no runtime **Form Army
Group** command.

An independent tactical formation keeps the admitted participant list.
Battle groups use the existing host. Expiring loans return to their normal
chain. A later attachment does not automatically join an ongoing attack.
Existing combat and manual queues can block a new objective. Commander
assistance and national control still require their own permissions.

[Verification, current limits and measurements](tactical-formation-ai-v1-acceptance.md)
