# Project Echelon · Strategic Redeployment V1

## Take a Division off the line

Start **Northern Italy → Free Play** as Country A, **Human vs human**.
Stay paused and zoom to Tactical. Double-click the 1st Infantry Division HQ
at **(−5, −1)**. If several HQs share a counter, use its named row. Check
the inspector for the Division and its nine Battalions.

Press **B** or click **Redeploy**. Check for **Redeploy ON**, then
right-click **(−7, 6)**. Read the accepted count. Press **Space** to
resume. The HQ and Battalions travel across the map to an assembly area.
Watch the cyan chevrons, ETA and minimum organisation. When the last member
finishes reassembly the command holds. Leave it stationary to recover.
Press **B** again to return to ordinary right-click orders.

Country B uses the same controls. Choose a destination in its own territory.
No line, parent permission or new command is required.

[Target under a counter](evidence/strategic-redeployment-v1/target.png) ·
[Selected route](evidence/strategic-redeployment-v1/route.png) ·
[Division assembled](evidence/strategic-redeployment-v1/division.png) ·
[Verification and measurements](strategic-redeployment-v1-verification.md)

## Orders and feedback

| Action | What happens |
| --- | --- |
| Click a physical unit, pick a stack row, drag a rectangle or use **Parent** | A single HQ travels alone. Selecting its command includes its current eligible subordinates and physical HQs. Overlapping selections count once. |
| **Redeploy** or plain **B** with a commandable selection | Toggle the mode. The toolbar shows its state. Modified keys, text entry and modal reviews retain their input. |
| Right-click friendly terrain in this mode | Give the group an assembly point. The terrain under a counter's overhanging artwork wins. Ctrl-right-click retains assignment gestures. |
| Right-click a different point without Shift | Replace an accepted journey from the unit's current physical hex. Preparation starts again. Rejected members keep their previous orders. |
| Shift-right-click | Queue transport after a friendly move or transport. Turn the mode off before queuing an ordinary onward march or attack. Resolve an outstanding attack before adding transport. |
| **Halt** or **H** | Stop the selected manual moves and clear onward orders. The members remain under manual control. |
| **Resume plan** | Release the selected manual holds and orders. Existing duties can take over again. |
| Normal right-click with Redeploy off | March on friendly ground or advance and fight on hostile ground under the [usual rules](player-command-authority-v1.md). |

Look for **»** on travelling counters and wider summaries. Zoom in or open
a stack to identify the affected units. Selected transport routes use cyan
paired chevrons. A formation can show representative paths. The percentage
counts completed edges, so it can reach 100% before reassembly ends.
ETA estimates the slowest current leg, including remaining staging time.
Future congestion, contact changes and later queued legs can change arrival.
Minimum ORG excludes HQs.

Read the receipt even if a route appears. A partial order may leave members
behind. Engaged or immobile units must become available first. A hostile,
neutral, impassable or disconnected destination needs a different friendly
approach. For an exhausted search budget or a command over 512 physical
recipients, try a nearer waypoint or smaller subordinate commands. A full
stack can delay an admitted move. Wait, clear the obstruction or redirect.

The simulation checks the current cell and next step each active tick.
If control is lost farther ahead, movement can continue to the approach.
An unsafe step interrupts the journey and clears its queue. The unit holds
at its physical location. Followers may still be waiting for space behind
it. Redirect them as needed. Transport never initiates an attack or
automatically bypasses a closed passage.

## Eight exercises

Open **Developer / Legacy → Gameplay review · Free Play → Strategic
Redeployment V1**. Select **Guided play** for prompts or **Free play** to
try the same opening without coaching. Use **Find** to centre a highlighted
target. Start paused, use **B** once to enter Redeploy and right-click
without Shift unless specified. **Space** starts and pauses the clock.

| Exercise and native capture | Steps | Required outcome and recovery if missed |
| --- | --- | --- |
| [March versus redeploy](evidence/strategic-redeployment-v1/compare.png) | Click U1002 at (−3, −1), press B and send it to (−7, 6). Run until U1008 arrives. | Both start seven hexes away at tick zero. U1002 must finish reassembly while U1008 is still marching. Restart if you unpaused early. |
| [Redeploy a Division](evidence/strategic-redeployment-v1/division.png) | Keep 1st Division selected, press B, send it to (−7, 6) and resume. | All ten members must occupy their assigned positions and hold. Check for a blocked approach if a member lags. |
| [Redeploy an Army](evidence/strategic-redeployment-v1/army.png) | Keep the Army selected, press B, send it to (−7, 6) and resume. Inspect both Corps. | The branches assemble around the target with their HQs. Selecting only the Army HQ would move just one unit. |
| [Leave frontline and redeploy](evidence/strategic-redeployment-v1/front.png) | Send the selected 3rd Division to (−7, 6) in Redeploy. Run until the hold appears. | The Corps 2 line and reporting relation survive. Expect a gap. Wait for completion before **Resume plan**. |
| [Redirect while travelling](evidence/strategic-redeployment-v1/redirect.png) | Send 1st Division to (−7, 6), resume and pause after the first physical move. With Redeploy on, right-click (−5, −7) and resume. | The replacement must be accepted in transit and the members must finish there. Shift queues a leg. Reopen if the first journey already ended. |
| [Interrupted journey](evidence/strategic-redeployment-v1/interrupt.png) | Select U1002 at (−3, −1), press B, send it to (0, 2) before unpausing, then run. | U2004 captures the destination. U1002 must stop on friendly ground. A late initial order is rejected. Restart to see the interruption. |
| [Recover combat readiness](evidence/strategic-redeployment-v1/recover.png) | Send U1002 from (−3, −1) to (−7, 6) with B. Run past reassembly. | Observe reduced organisation in transit and an increase above the arrival value. Further movement or combat can delay recovery. |
| [Redeploy a battle group](evidence/strategic-redeployment-v1/group.png) | Keep the host 1st Division selected, press B, send it to (−7, 6) and resume. Inspect U1020. | The borrowed Battalion must arrive with the same loan and organic parent. Do not return it during this exercise. |

Guidance follows the accepted IDs and their actual destinations, including
occupancy. Changing orders halfway through an exercise can prevent its
completion. Use a fresh opening to retry. Free play remains available for
experiments with cancellation, loans, queues and attacks.

## Provisional balance

One tick is 15 minutes. Default preparation and reassembly each cost three
ticks (45 minutes). Outside contact, divide terrain and elevation time by
three and round up per edge. River surcharges remain in full. Contact and
disengagement use ordinary movement costs. Short trips may be slower than
walking. There is no physical railway, rolling stock or infrastructure cost.

On the first preparation tick a Battalion loses any organisation above 30%
of its own maximum, rounded down with a minimum cap of one point. Lower
organisation stays lower. HQs travel physically but lack ordinary Battalion
recovery, so the cap exempts them. Existing stationary recovery applies
after reassembly. Hosts can change these provisional values through
`GameState::set_redeployment_rules` outside live and queued transport.

The admitted roster stays fixed. Later attachments do not join, and loan
expiry updates reporting without cancelling an accepted physical order.
A new selection uses current membership. Manual orders take precedence
over routine frontline, reserve and offensive automation through arrival.
See [architecture](architecture.md#strategic-redeployment-v1) for save
behaviour and possible future railway integration.
