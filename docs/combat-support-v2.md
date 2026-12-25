# Project Echelon · Combat Support V2

Open **Scenarios → Developer / Legacy → Gameplay review → Combat Support V2**.
Choose **Mixed support Division → Free play** to start with a full roster on both sides at tick zero. To see an immediate combat effect, try **Anti-tank support comparison → Guided play**. The exercises use the installed [Northern Italy V3 package](northern-italy-v3-package.md).

Each opening puts you in charge of Country A and starts paused. **Free play** removes the prompts and uses the same troops, orders and clock. All nine are manual. The national opponent remains a separate opt-in choice. The ordinary sandbox and earlier exercises keep their previous rosters.

In a guide, follow the gold outline. **Find** brings the current target into view. If counters overlap, choose the named unit in the list. **Pause** on the guide suspends observation. **Space** controls the game clock. **Skip** leaves a step unverified. **Restart** repeats instructions in the current game. Reopen the exercise to repeat a timed comparison from its initial state. After the last observation, choose **Exit** to keep playing.

![The comparison in Gameplay review, with Guided play and Free play](evidence/combat-support-v2/choice.png)

[Reading the counters and assigning support](combat-support-command.md) · [Personnel, weapons and balance](combat-support-establishments.md) · [Engineering and air defence](engineering-and-air-defence-v2.md) · [Verification](combat-support-v2-verification.md)

## 1. Infantry versus armour

Select infantry **U1001** at **(0, 2)**. While paused, right-click light armour **U2004** at **(1, 2)**. A battle marker appears. Press **Space**. The first exchange at tick 164 uses only the Regiment’s organic anti-tank weapons. They remove two points of armoured return fire. Select the battle and look for **Atk AT**. This is the reduction credited to the attacking side. Later exchanges replace the report.

![U1001 selected with the opposing cell outlined for a right-click attack](evidence/combat-support-v2/armour.png)

## 2. Anti-tank support comparison

The attack is already in progress. The artillery has orders to hold fire. At tick 164, **U1081** is close enough to help, but its manual movement order still protects it. Select the light anti-tank Battalion at **(0, 3)**. Read **Unavailable** in **Inspect → Overview**. Click **Resume plan** on the bottom toolbar and then press **Space**.

![The highlighted Resume plan control and the reason the 26 guns are unavailable](evidence/combat-support-v2/at.png)

At tick 168, the same battle records seven points instead of two. U1081 supplies five points and starts recovery. Scroll the unit overview for its duty count. Against infantry alone the anti-tank reduction is zero. The guns still have ordinary ground combat values.

![The guide reports the observed increase, with U1081 recovering](evidence/combat-support-v2/supported.png)

## 3. Independent specialist attachment

Click heavy anti-tank **U1085** at **(0, 0)**. It has 45 guns in independent Regiment F186. Hold **Ctrl** through a right-click on HQ **U1090** at **(-5, -1)**. Choose **1st Division** if prompted. Read the proposed roster and click **Confirm**. The loan puts the Battalion under F110. It does not move the weapons.

Choose **Preview dissolve**, then **Confirm dissolve**. U1085 returns to its original command with 45 guns. In free play, set a finite duration before confirming a loan to see expiry instead.

![A temporary battle group preview with one borrowed specialist and 16 existing Battalions](evidence/combat-support-v2/loan.png)

## 4. Engineer terrain comparison

Press **Space**. Two infantry orders start at tick 160 on matched approaches to **(-1, -15)**. Engineers **U1083** share **(-2, -14)** with **U1001**. Their one crossing duty reduces the river delay from 12 ticks to six. The six ordinary movement ticks still apply. U1001 arrives at tick 172. **U1007** crosses from **(-2, -15)** without help and arrives at 178. Click the resulting stack to inspect both units.

![The two arrivals at the same destination after 12 and 18 ticks](evidence/combat-support-v2/crossing.png)

## 5. Defensive preparation

Light armour is attacking **U1001** at **(0, 2)**. Select engineers **U1083** at **(-1, 3)**. Check **Local recipient** and the 12 equipment sets. Press **Space**. On the first defensive exchange the engineers add four defence points. Click the battle and inspect **Eng +4**. The bonus belongs to that exchange. The team must recover before it can assist again.

![The adjacent engineering team names U1001 as its current recipient](evidence/combat-support-v2/defence.png)

## 6. Anti-air capability inspection

Select light anti-air **U1082** at **(-2, 4)**, then heavy **U1086** at **(-2, 5)**. Compare the 57 light guns rated 60 with 24 heavy guns rated 100. The heavy unit takes six ticks to deploy, twice as long as the light one. The inspector shows personnel, equipment and available rating. Both can move, consume supplies, take losses and fight on the ground. There are no aircraft, interceptions or air missions.

![Light anti-air readiness and the highlighted heavy Battalion](evidence/combat-support-v2/aa.png)

## 7. Mixed support Division

Select support HQ **U1080** at **(-3, 4)**, then **U1081** at **(-1, 4)**, **U1083** at **(-1, 3)** and light artillery **U1061** at **(0, 1)**. Look for **Support for** in the unit inspector. The anti-tank and engineer Battalions report through F185. The artillery belongs to F170. All three support 1st Division. Only the artillery has the [indirect fire controls](artillery-fire-support-v1.md) and ammunition account.

![U1081 ready for the Division and the next engineering counter highlighted](evidence/combat-support-v2/division.png)

## 8. Strategic redeployment of support forces

Select **U1085** at **(0, 0)**. Click **Redeploy** or press **B**. Right-click **(-7, 6)** on friendly ground and press **Space**. Watch loading, transit and reassembly. The guns then deploy for another five ticks. All 45 remain accounted for. The manual hold persists until **Resume plan**. A ready independent Battalion still needs a receiving command to support another unit.

![The heavy guns deploying after strategic arrival, with the order still held](evidence/combat-support-v2/transport.png)

## 9. Save and reload

Stay paused at tick 164. Click **U1081** at **(0, 3)**. Check the completed duty and recovery deadline. Choose **Menu → Save Game**, enter a new name and click **Save**. Close the notice and the menu if necessary. Choose **Menu → Load Game**, select that file and click **Load saved game**. Close the notice.

The guide checks the name and the entire saved simulation. Press **Space** after loading. At tick 168 U1081 completes duty two in the same battle. Loading another save cannot satisfy this step. Opening a save in a new process restores the game without the local coaching panel.

![The Windows client confirms the named save loaded at tick 164](evidence/combat-support-v2/reload.png)
