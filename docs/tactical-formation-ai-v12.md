# Project Echelon · Tactical Formation AI V1.2

## Try the Piacenza order

Open **Developer / Legacy → Gameplay review · Free Play → Tactical Formation AI V1.2**
and choose **Request an attack through Corps 2**. All eight openings use
Country A and the installed Northern Italy V3 terrain. They start paused.
Day and hour on the clock correspond to the simulation tick in the table.

1. At tick 600 check the highlighted **A 3rd Infantry Division** in the
   Order of Battle. Army 1 is its senior command and Corps 2 its immediate
   superior. Click the Division row to recover the whole command if needed.
   Selecting nine individual counters issues a different kind of order.
2. Exit any drawing tool. Right-click hostile terrain at **(1, 1)**.
   The movement panel should show nine of nine eligible Battalions, the
   target, the existing line and approval via Army 1 through Corps 2.
   No order has changed yet.
3. Click **Approve advance**. Look for **Capture and hold accepted on
   line 1**. This is the Army source. The review also identifies the
   Corps execution line. The order stays with the original chain of command.
4. Click **Resume**. Watch the occupied cells at (1, 0) and (1, 1).
   Inspect the point objective and the physical Battalion on the target.
   The Division HQ remains behind the line. The exact moment of capture can
   change if the simulation runs during review or other orders are issued.

[See the command and its required approval](evidence/tactical-formation-v12/delegated.png) ·
[View the occupied sector](evidence/tactical-formation-v12/held.png) ·
[See the compact Formations view](evidence/tactical-formation-v12/compact.png)

## Playable openings

Coordinates are microhex (q, r). Use **Select** with the whole named command,
then right-click the target. Where a review is already open, check it and
approve before resuming. A clean independent command can accept the order
immediately. For an explicit mode open **Relocate**, choose the mode and
right-click the hostile cell.

| Opening | Tick and selection | Actions | Receipt and physical check |
| --- | --- | --- | --- |
| Take a vacant border cell | 0 · Regiment F112 | Right-click (1, 0) and resume | Capture and hold accepted. A Battalion moves onto the empty B cell, changes control and holds it. The HQ remains behind. |
| Win a defended point | 0 · 1st Division F110 | Right-click (1, 2), resume and inspect the battle | Accepted. Look for real combat, then an organised A participant occupying (1, 2). |
| Request an attack through Corps 2 | 600 · 3rd Division F140 | Right-click (1, 1), approve and resume | Army 1 retains the objective. Corps 2 directs the selected nine. Check both occupied cells above. |
| Advance across several lanes | 0 · F110 | Relocate → Broad front, right-click (2, 5), resume | Accepted. Five central and four neighbouring assignments. Check holders on (2, 5) and (1, 6). |
| Concentrate and guard the flanks | 0 · F110 | Relocate → Concentrated, right-click (2, 5), resume | Accepted. Seven central and two neighbouring assignments. The shoulder at (1, 6) is secured before the tip reaches (2, 5). |
| Review a target outside the sector | 600 · F140 | Right-click (1, −4). Click **Review through superior** twice, then **Cancel preview** | The local request is refused. The Army proposal shows 18 of 34 eligible. Cancelling leaves orders, control and all physical positions unchanged. |
| Lend Battalions and return them | 48 · 2nd Division F130 | Select 1020 at (−8, −2), Ctrl-select 1021 at (−8, −1) and Ctrl-right-click (−5, −1). Choose F110, then Confirm. Follow the return steps below. | Created, Updated and Dissolved for group 1. Both original Battalions return to F130. No counter moves on confirmation. |
| Transfer a marching Division | 12 · F110 under Corps 1 | Ctrl-right-click the Corps 2 portrait or HQ at (−7, −3), confirm and resume | Completed handoff. The existing march toward (−7, 6) continues. Follow the assigned assembly positions, including the HQ. All ten arrive by tick 133 in the unmodified review. |

The mode counts include support, reserve and frontage duties within each
assignment. The game chooses from the actual roster. These examples do
not prescribe a fixed Division structure. The [acceptance report](tactical-formation-ai-v12-acceptance.md)
gives the physical outcomes and limitations.

## Choose the scope before committing

**Auto advance** favours broader movement where a staffed front has
multiple vacant approaches and enough ready units. Resistance, a new or
thin line and difficult approaches favour concentration. A broad order
needs a related legal second approach. A concentrated order can use a
single route on narrow frontage. A retained exposed shoulder needs a
physical holder before the lead pushes past it. Combat, failed contact,
supply, stacking and route availability can still stop progress. Inspect
the reason before issuing another order. A lost lane may need a fresh
review. Renew a failed attack explicitly when conditions allow.

A parent proposal can involve other units. Check the new name and count
before approving. **Review through superior** moves up one command
level where available. It prepares a separate proposal and never sends
a request to another player. If a parent has a conflicting accepted
operation, resolve that responsibility first. A friendly right-click
continues to order a march. Ctrl-right reviews a command change or
frontline assignment. **U** requests independence and **V** reviews
frontline release. Existing drag/drop and inspector controls remain available.

## Lend or return a Battalion

Use the physical unit rows or counters. Ctrl adds a second Battalion.
Ctrl-right-click the host's portrait or exposed HQ. When more than one
HQ is under the pointer, use the [named destination list](evidence/tactical-formation-v12/overlap.png).
For this opening select **A 1st Infantry Division F110** with HQ **1090**.
Review affected duties and any desired duration in the [group dialog](evidence/tactical-formation-v12/loan.png).
Leaving the duration blank permits explicit return. Confirm only the
handoffs you intend.

For the two-member example, go to the next roster page, toggle 1020,
click **Preview** and **Confirm**. Only 1021 remains on loan. Choose
**Dissolve** and **Confirm dissolve** to return it. You can also select
current loans and Ctrl-right-click their own host to review their return.
A timed loan expires through the existing assignment system. Selecting a
new member does not silently add it to an existing attack.

A reviewed formation transfer changes operational reporting until
another order changes it. A temporary group borrows Battalions. Neither
operation rewrites the administrative tree. The game has no supported
permanent administrative reparenting transaction. A command without an
on-map HQ has no HQ counter to pick. Use a valid portrait or roster path
where the existing command rules allow it.
