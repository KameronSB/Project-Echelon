# Project Echelon · Player Command Authority V1

## Take a Division across the border

Start **Northern Italy → Free Play** as Country A in the manual sandbox.
Stay paused. Use **Tactical** view and find the **A 1st Infantry Division**
HQ at **(−5, −1)**. If the counter lists several HQs, open its local list and
use the named HQ row. Double-click the HQ. The inspector should show the
whole Division and nine effective Battalions.

Right-click **(1, 2)**, the defended red cell near Piacenza. Read the
accepted count at the bottom. Press **Space** to run. Watch the approaches,
the battle and the change of ownership when a surviving Battalion moves in.
The order can be given while the Division serves on a Corps line. It needs
no superior approval. Moving those units can leave a gap.

[Selected Division](evidence/player-command-authority-v1/windows-selected.png) ·
[Manual receipt](evidence/player-command-authority-v1/windows-order.png) ·
[Physical occupation](evidence/player-command-authority-v1/windows-held.png)

## Controls

| Gesture | Effect |
| --- | --- |
| Left-click a Battalion or an individual HQ | Replace the current selection with that physical unit. Click empty terrain to clear. |
| Double-click a physical HQ | Select the represented formation. Ctrl-double-click adds a command. The first click's temporary HQ recipient drops out. |
| Ctrl-click | Toggle a unit or an eligible command. Repeated clicks less than half a second apart on the same HQ can promote it. |
| Drag from open ground | Select units in the rectangle. Shift adds and Ctrl toggles. Tactical selection uses the visible counter faces, including the members of a grouped face. |
| **Parent** | Promote to the next available effective command. Repeat for Regiment, Division, Corps, Army or an existing Army Group. A shared parent counts once. |
| Right-click friendly ground | March to positions around the destination. Right-click again to redirect. |
| Right-click hostile ground | Advance toward the point and fight if contact requires it. An HQ cannot initiate combat. |
| Shift-right-click | Append a waypoint for each unit that accepts the order. This can queue a waypoint beyond an unresolved contact. |
| **Move only** or **Attack only** | Use the selected physical units for the restricted order. Attack requires an eligible adjacent engagement. Click the tool again for contextual orders. |
| **Resume plan** | Release selected manual orders and holds. Outstanding manual waypoints are cleared. An existing battle continues. |
| Right-click a destination commander portrait | Offer an assignment for the selection. The current command's own portrait exposes its command options. |
| Ctrl-right-click a friendly HQ or portrait | Change reporting command or propose a temporary loan for selected Battalions. Pick the exact host if several share a hex. Confirm reviewed changes. |
| Ctrl-right-click a friendly line | Review joining that sector. **U** requests independence. **V** reviews leaving the front. |

### Read the result

An accepted order reserves manual control of its admitted members. The
toolbar separates executing, engaged, blocked and holding members. A
blocked route can clear as other units leave. Redirect if the route stays
blocked. For a refused attack check organisation, engagement and terrain.
A partial order leaves rejected members' previous work intact.

The simulation assigns destinations from the available positions and
approach direction. The HQ uses friendly ground. Physical units obey
crossing costs, combat, disengagement, readiness and stack capacity.
Acceptance while paused does not move a counter or transfer control.
Save and reload retains manual control. **Resume plan** makes the selected
members available for surviving duties. It cannot recreate a finished
mission, a cancelled relocation or an expired loan.

### Deliberate plans

Choose **Draw front**, drag a connected boundary and confirm to establish
a line. Use the frontline tools for offensive planning. For a reviewed
formation advance choose **Relocate**, the desired mode, then **Plan
formation march** and right-click the objective. Check the proposal and
approve it. This is where the older reviewed advance and parent-sector
rules still apply. A normal terrain order never draws a line, creates a
point objective or starts a persistent offensive.

## Guided smoke tests

Open **Scenarios → Developer / Legacy → Gameplay review · Free Play**.
Find a key below and choose **Guided play** or **Free play**.
The guide highlights the current target. **Find** helps locate it.
**Pause** stops the guide, while **Space** controls the simulation.
**Back** revisits an instruction paused. **Skip** moves past it without
credit. **Restart** resets the guide's progress and keeps the current
game. Reopen the review for a fresh starting state. **Exit** closes the guide.

| Review key | Actions and outcome to observe |
| --- | --- |
| `march-direct` | Select HQ 1090, box at least two friendly units, double-click the HQ, order a march to (−7, 6) and run until a member arrives. |
| `v12-defended` | With 1st Division selected, right-click (1, 2) and resume. Look for a friendly holder after combat. |
| `v12-piacenza` | Send 3rd Division to (1, 1) from its existing Corps sector. Look for occupation while the Army and Corps lines remain. |
| `v12-broad` | Use **Relocate → Broad front → Plan formation march**, aim at (2, 5) and approve. Look for friendly holders in multiple lanes. |
| `tactical-border` | Activate **Draw front**, trace the marked boundary east of (0, −3) to (0, 0) and confirm. Check the Corps owns the line. |
| `v12-transfer` | Transfer the marching Division to Corps 2. Check the new effective parent and that the original march continues. |
| `v12-loan` | Select 1020, Ctrl-right-click the HQs at (−5, −1), choose F110, confirm, then dissolve the group and verify the return. |

[Review choice](evidence/player-command-authority-v1/guide-choice.png) ·
[Rectangle lesson](evidence/player-command-authority-v1/guide-box.png) ·
[Observed capture](evidence/player-command-authority-v1/guide-complete.png)

The interaction reference was the separation of direct destination clicks
and drawn plans in this [Hearts of Iron IV controls guide](https://steamcommunity.com/sharedfiles/filedetails/?id=1226393187).
Project Echelon keeps its own hierarchy gestures, persistent manual holds
and explicit handback.

See [verification and performance](player-command-authority-v1-verification.md)
for the conditions behind these examples.
