# Project Echelon · Tactical Formation AI V1.1

Open **Scenarios → Developer / Legacy → Gameplay review · Free Play → Tactical Formation AI V1.1**.
The five entries below open paused. Search by key, use **F1** for the brief
and **Next test** to move on. These exercises use the installed Northern Italy
V3 package. The regular sandbox still starts with manual control.

## 1. Keep two marches moving · `tactical-live`

1. In **Independent Commands**, select A 1st Infantry Division and Ctrl-click
   A 2nd Infantry Division. Both already have assembly destinations near
   (−7, 6). Inspect the routes before changing command.
2. Choose **Form Corps**, check the new HQ cost and retained commands, then
   confirm. Select the new Corps in the tray and form an Army the same way.
3. Resume. Follow individual Battalion counters and the original Division HQs.
   They finish the two marches and hold their respective assembly areas. The
   new command has 18 manoeuvre Battalions. Existing HQs keep their identities.

![Two marching Divisions selected for command creation](evidence/tactical-formation-v11/live.png)

## 2. Draw a connected or partial border · `tactical-border`

1. With the Corps selected, open **Draw front** and choose **Freehand**.
   Ctrl-click the contact between (0, −2) and (1, −2). Inspect the connected
   proposal before confirming. An ambiguous junction stops expansion.
2. Choose **Replace** or undo with Ctrl-Z. Drag quickly from the northeast
   edge of (0, −3) to the east edge of (0, 0). Expect eight connected edges.
   Zoom in, drag the end handle, then undo and redo. The longer example
   below goes from (0, −4) northeast to (0, 3) east.
3. Try starting off the border and ending with a tiny fragment, then try an
   unrelated component. Check the hint and disabled confirmation for an
   incomplete draft. Replace it with the intended continuous stroke.
4. Confirm and resume. Watch the two Divisions take up their sectors. Pause,
   select the Corps, press **V**, check the release and confirm. The line
   leaves the map. The Divisions still report to the Corps.

![Fast two-sample drag with 16 exact edges and editable handles](evidence/tactical-formation-v11/border.png)

## 3. Change an Army's parent · `tactical-group`

1. Select the first independent Army and form an Army Group. Check the
   personnel charge and the new HQ before confirming.
2. Select the second Army. Ctrl-right-click the Group portrait or its physical
   HQ. In a stack, expose the intended HQ first. Confirm any duty review.
   Inspect the reporting chain. The two Armies retain 18 and 16 Battalions.
3. Right-click the selected command portrait to reach its contextual actions.
   Use **Transfer** to choose a superior or the parent control to inspect it.
   **U** makes the selected command independent. Check the proposal and
   confirm if asked. Its own Corps and their orders stay together.

The same gestures assign a Corps to an Army. The **Independent Commands**
badge only opens the tray. Clicking it cannot detach anyone. Bringing an
existing command under a new parent does not add it to the parent's active
front. Review **Join frontline** separately. A command already bound to
another operation can need an explicit release first.

![Army Group review with one new HQ and retained lower headquarters](evidence/tactical-formation-v11/group.png)

## 4. Inspect the Piacenza rear area · `tactical-piacenza`

The Corps has 25 Battalions at tick 600. Inspect its four friendly positions
from (0, −3) through (0, 0). Compare the direct sectors with the Battalion
duties in **Operations**. A surplus defender, a formation reserve, a local
reserve and an HQ perform different jobs. Check the command that owns each
duty, its destination and the current route. Resume at speed 3 and compare
again after the next reviews. Suitable rear positions should remain stable.
Terrain, supply, local space and the supported sector can justify an uneven
distribution. The report also gives the mirrored B-side example.

![Piacenza defence and rear formations at the review opening](evidence/tactical-formation-v11/piacenza.png)

For a second example, this [A 2nd Infantry Division inspection](evidence/tactical-formation-v11/rear-duty.png)
shows a Battalion at (−2, 5) with a matching destination and a rear duty
supporting (0, 5). When a counter seems stationary, compare these fields
with the active route, the command that owns the duty and any manual override.

## 5. Confirm physical capture · `tactical-advance`

1. With A Independent Regiment 112 selected, right-click enemy cell (3, 5)
   in normal map mode. Inspect the proposed objective and resume.
2. Look for a participating Battalion on the cell, friendly control and a
   secured objective. Check that the HQ stays behind the fighting units.
3. In a new manual B game use Regiment 212 and (−2, 0). In another fresh A
   game try Regiment 112 at (3, 0). Inspect the reported hold if removing a
   defender would open a gap. A retained objective can wait indefinitely.
4. For resisted contact, select A 1st Division and right-click (1, 2), or
   B 1st Division and (−1, −2). Open the battle, watch the actual attackers,
   and check the holder and territorial colour after resolution. Give a
   participant an explicit manual move during combat to exercise the override.

![A live Division attack in ordinary Free Play](evidence/tactical-formation-v11/contact.png)

[Acceptance evidence and exact verification commands](tactical-formation-ai-v11-acceptance.md)
