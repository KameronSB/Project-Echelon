# Project Echelon · Specialised Battalion Roles V1

## Try the mixed roster

Open **Scenarios → Developer / Legacy → Gameplay review → Specialised
Battalion Roles V1**. Pick a lesson, then **Guided play** for highlighted
controls or **Free play** for the same paused setup without prompts.
These exercises use Country A on the [Northern Italy V3 map](northern-italy-v3-package.md).
Starting an ordinary Northern Italy game keeps the original roster.

Choose **Find** to locate a target. Stay paused until the exercise asks
you to run. **Space** toggles the game clock. The guide's **Pause** and
**Restart** affect the instructions only. Open a fresh exercise to reset
units and time. **Skip** leaves a step unverified. Click any screenshot
link below for the full native frame.

## Choose a Battalion

Hover a friendly symbol or select it and open **Inspect → Overview**.
Check the personnel actually present, the terrain entry times and supply
demand. At wider zoom levels, open a stack or select the command to see
the effective roster. A commander can have nine Battalions even when
only a few are visible in the local area. A physical HQ counts separately.

| Battalion | Best use | Main constraint |
| --- | --- | --- |
| Infantry | Hold ground and cross varied terrain | Slower on open ground |
| Motorised infantry | Shift a line quickly on plains | 50% more supply, slower in mountains |
| Cavalry reconnaissance | Screen broken terrain on a small supply budget | Three-hex reach and limited combat power |
| Motorised reconnaissance | Reach a new four-hex screening position quickly | Lowest defence in the catalogue |
| Armoured car reconnaissance | Cover open ground with some protection | Expensive in mountains and in supply |
| Light armour | Lead a supported attack on plains | Double supply demand and only 35% of base attack in mountains |

[Personnel, combat, supply and provisional values](battalion-capabilities-v1.md)
and [movement, reserve and observation rules](battalion-mobility-v1.md)
give the exact figures.

## Eight exercises

### 1. Infantry versus motorised mobility

1. Click motorised infantry **U1002** at **(−2, −4)**. Check its four-tick plains entry cost.
2. Right-click **(−1, −9)** while paused. Infantry **U1008** already has the same destination.
3. Press **Space**. Watch the motorised unit arrive after 20 ticks and the infantry after 30. Both cross five plains edges.

[Motorised infantry and the destination](evidence/specialised-battalion-roles-v1/mobility.png)

### 2. Difficult terrain

1. Select cavalry **U1003** at **(−2, −3)**. Armoured cars **U1005** already have their orders.
2. Right-click **(−2, 0)**, then press **Space**. The cavalry needs 29 ticks for its three-edge route. The cars need 64. Their advantage on plains disappears on the mountain approach.

[Cavalry report and ridge target](evidence/specialised-battalion-roles-v1/terrain.png)

### 3. Recon force assessment

1. Read the selected Army's **Inspect → Operations → Force assessment**. At the opening, four of the 32 sampled cells come from the local screen.
2. Press **Space** and wait for a newer observation with reconnaissance confidence. The report can lag the physical positions.
3. In Free play, move a ready scout away from the primary front and compare later reviews. To screen, halt within one hex of the Corps' friendly edge and keep the scout out of combat, reserves and conflicting duties. Multiple scouts can cover the same cell only once.

[Screen contribution and report confidence](evidence/specialised-battalion-roles-v1/recon.png)

### 4. Light armour combat

1. Select light armour **U1004** at **(0, 2)**. Right-click the enemy at **(1, 2)**.
2. Check that the battle lists U1004 against infantry **U2004**. Press **Space**. In this setup the armour wins and advances. The guide checks physical occupation, friendly control and the end of combat.

[Light armour and active battle](evidence/specialised-battalion-roles-v1/armour.png)

### 5. Mixed Division movement

1. Keep **1st Division** selected. Its overview lists four infantry Battalions and one of every other type.
2. Right-click **(−7, 8)** once with Redeploy off. Check acceptance of nine Battalions and the HQ. Press **Space**.
3. Wait for all ten counters to reach their assigned hexes. The column uses six ticks for plains, ten for hills and 24 for mountains before other costs. Starting positions and stack capacity can separate arrivals.

[Effective composition and march target](evidence/specialised-battalion-roles-v1/division.png)

### 6. Attach and return reconnaissance

1. Click motorised scout **U1020** at **(−8, −2)**. Its home is 2nd Division.
2. **Ctrl-right-click** the HQ at **(−5, −1)**. Choose **1st Division (F110)** if a stack opens. Confirm the loan. Check the change of effective command.
3. Choose **Preview dissolve**, then **Confirm dissolve**. The same scout returns to 2nd Division. Each command counts it only during its own period of responsibility.

[Reviewing the return before confirmation](evidence/specialised-battalion-roles-v1/loan.png)

### 7. Mixed strategic redeployment

1. With **1st Division** selected, click **Redeploy** or press **B**. Right-click **(−7, 6)**. Check the receipt for ten accepted counters.
2. Press **Space**. Follow preparation, cyan route markers, minimum organisation and unloading. All ten must finish at their individual assembly positions.
3. They hold under manual control. **Resume plan** releases the hold. Press **B** to leave transport mode. See [Strategic Redeployment V1](strategic-redeployment-v1.md) for interruption, recovery and queue rules.

[Mixed transport in progress](evidence/specialised-battalion-roles-v1/transport.png)

### 8. Transfer last Corps and disband empty Army

1. Leave **F20050**, the only Corps under Army 1, selected. Keep the clock paused.
2. Choose **Organise → Transfer to → Army 2 (F20051)**. Leave retention off and confirm the transfer.
3. Check that F20050 and its 12 Battalions report to Army 2. Army 1 (F20049) leaves the active hierarchy, its HQ leaves the map and its staff return to the national reserve.

[Choosing the receiving Army](evidence/specialised-battalion-roles-v1/transfer.png)

## Keep an empty command

Reopen the last exercise in **Free play**. Select Army 1 before
transferring its Corps. Choose **Organise → Retain command**. Make the
transfer. Army 1 should still be available with its HQ. Select it again,
choose **Allow automatic disband**, then **Disband empty command** if
eligible. Removing retention alone does not issue a disband order.

This applies to player-created Corps, Armies and Army Groups with their own
live HQs. Shared HQs, temporary loans, scheduled returns, pending handoffs,
active operations and other outstanding duties can prevent release.
Resolve the duty shown in Organise before trying again. A completed
permanent transfer checks the source and any ancestors it empties. It
never disbands the transferred troops.

[Verification, benchmarks and limitations](specialised-battalion-roles-v1-verification.md)
