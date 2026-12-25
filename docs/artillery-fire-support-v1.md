# Project Echelon · Artillery and Fire Support V1

Open **Scenarios → Developer / Legacy → Gameplay review → Artillery and Fire Support V1**.
Pick an exercise and choose **Guided play** for highlighted controls or **Free play** for the same opening without prompts. You command Country A. Each session starts paused on [Northern Italy V3](northern-italy-v3-package.md). Only **AI artillery allocation** grants Country B to the national opponent. For a fresh manual game with artillery, choose **Battalion organisation** and **Free play**.

Select one of your artillery Battalions and open **Inspect → Overview**. The amber border encloses terrain within its maximum range. Click a counted stack to choose an individual unit. Zoom out to see formation summaries and zoom in to locate the four class symbols. Use **Find** to locate the current lesson target. Keep the clock paused while following selection and order steps unless a step asks you to resume. **Skip** leaves that observation unverified.

[Rules and historical assumptions](#establishments-and-game-balance) · [Assignment and AI](artillery-command-v1.md) · [Verification and measurements](artillery-fire-support-v1-verification.md)

## Ten exercises

### 1. Battalion organisation

Click **U1061** at **(0, 1)**. Its establishment is 600 people and three four-gun batteries. The inspector shows 12 operational guns, an authorised 12, and 20 ammunition points. Choose **Hold fire** and check the reason, then **Auto**. No stock changes while paused. The Personnel tab shows regulars, NCOs and officers.

![Light Battalion, selected range, ammunition, crew and fire controls](evidence/artillery-fire-support-v1/organisation.png)

### 2. Infantry with and without support

Infantry U1001 is attacking **(1, 2)**. The opening pulse at tick 164 received no artillery. Click **U1061**, choose **Priority**, then press **Space**. At tick 168 the same battle receives six attack points. The Battalion spends two ammunition points and receives one from supply, leaving 19. Click the battle to inspect its last supported pulse. If you let the clock run, later pulses change the totals.

![Priority selected before the second exchange](evidence/artillery-fire-support-v1/compare.png)

### 3. Four artillery classes

Click **U1061** at **(0, 1)**, **U1064** at **(−1, 2)**, **U1071** at **(−2, 3)** and **U1072** at **(−2, 1)**. Compare the distances and ammunition as you switch. Choose **Defend** on the super-heavy Battalion. It still needs an assignment before it can support a defence. The heavy Battalion has the longest reach.

![Super-heavy reserve and the other class symbols](evidence/artillery-fire-support-v1/classes.png)

### 4. Geographic range

Click **U1062** at **(−1, 1)**. The centre of **(1, 2)** is 15,122 m away, outside the amber line. Click **U1061** at **(0, 1)**. The same centre is 9,896 m away, within the 11,000 m limit. Choose **Prepare**. This sets an opening attack policy. No battle starts from that button.

![The closer light Battalion covers the target](evidence/artillery-fire-support-v1/range.png)

### 5. Divisional artillery Regiment

Click HQ **U1060** at **(−3, 3)**, then medium Battalion **U1064** at **(−1, 2)**. The Regiment F170 has 48 guns. U1064 supports 1st Division F110 through that Regiment. Choose **Prepare**. Check the chain in the OOB and the support recipient in the inspector.

![Medium artillery reporting through the Regiment](evidence/artillery-fire-support-v1/regiment.png)

### 6. Army artillery reserve

Select heavy **U1071** at **(−2, 3)**. **Ctrl-right-click** HQ **U1090** at **(−5, −1)**. Choose **1st Division** if asked, inspect the temporary assignment and confirm it. Choose **Preview dissolve** and **Confirm dissolve**. The same Battalion returns to independent F180 with 12 guns and 16 ammunition points. No copy remains under F110. A timed loan can also expire normally.

![Temporary loan of a heavy Battalion](evidence/artillery-fire-support-v1/reserve.png)

### 7. Ammunition exhaustion

Click **U1061** at **(0, 1)**. This opening gives it three ammunition points just before the first combat pulse. By tick 164 it has spent two and received one, leaving two. Press **Space**. At tick 168 it has one point, below the two-point cost. It skips the next pulse. Regular deliveries can subsequently bring it back into action. Pause or use speed 1 to inspect this brief shortage.

![Short stock before the next pulse](evidence/artillery-fire-support-v1/ammo.png)

### 8. Heavy artillery redeployment

Click **U1071** at **(−2, 3)**, choose **Redeploy** or press **B**, then right-click **(−7, 6)**. Press **Space**. Watch the strategic journey and unloading. The heavy Battalion then spends eight further ticks deploying. A **Ready** Battalion can still be held by a manual order or lack a supporting command. Its transport order never gives the AI control of it.

![Heavy Battalion completing the strategic journey](evidence/artillery-fire-support-v1/heavy.png)

### 9. AI artillery allocation

Press **Space**. Country B has an explicit Balanced V3.1 opponent for this exercise. Its regular reviews assign reserve F280 to a Corps through the command transfer system. The guide checks the actual reporting link. It does not issue an order for Country B. This is a finite transfer of the existing reserve. Try the manual opening to keep both countries human-controlled.

![Country B reserve and the allocation exercise](evidence/artillery-fire-support-v1/ai.png)

### 10. Save and reload

Click **U1061** at **(0, 1)**. Stay paused at tick 164 with one supported pulse and 19 points. Choose **Menu → Save Game**, enter a new name and click **Save**. Close the notice and Menu. Choose **Menu → Load Game**, pick the same file, click **Load saved game** and close the notice. The guide continues only when the saved name and canonical simulation digest match. Press **Space**. At tick 168 the same mission has fired again and has 18 points. Other saves load normally without this lesson.

![Validated saved battle restored on the normal load path](evidence/artillery-fire-support-v1/reload.png)

## Establishments and game balance

The U.S. War Department's 1943 *Handbook on German Military Forces* describes an infantry division artillery regiment of about 2,700 personnel. Its table records 36 light pieces and a medium component of four guns and eight howitzers. The medium component had three batteries. [See the 1943 field artillery table and accompanying description](https://fallschirmjager.net/books/TM_E_30-451_Handbook_on_German_Military_Forces_%281_Sep_1943%29.pdf#page=113). The later handbook reports 2,451 personnel in a 1944 establishment and 2,013 in a reduced version. It also describes independent artillery assigned to higher commands and subsequently allocated to Corps or Divisions. [See the 1945 handbook, chapter II, field artillery and figure 106](https://www.nonstopsystems.com/radio/pdf-hell/article-hdbk-TM-E-30-451.pdf#page=116).

Those estimates describe different organisations. The game rounds the three light Battalions to 600 each and the medium to 700. The physical HQ includes 300 staff and support personnel, giving **2,800 people and 48 guns**. Country B mirrors Country A. Each reserve has a separate HQ, one heavy and one super-heavy Battalion. The twelve-gun standard for all classes, rank splits, ranges and combat values are provisional design choices. Batteries are internal counts. Only Battalions and HQs occupy cells.

| Class | Regular / NCO / officer | Total | Power | Range | Deploy / recover ticks | Stock / cost per pulse | Supply demand | Protection | Plains / hills / mountains ticks |
| --- | --- | ---: | ---: | ---: | --- | --- | ---: | ---: | --- |
| Light | 508 / 72 / 20 | 600 | 6 | 11 km | 2 / 1 | 20 / 2 | 150% | 0% | 6 / 10 / 18 |
| Medium | 590 / 86 / 24 | 700 | 9 | 15 km | 4 / 2 | 18 / 3 | 200% | 20% | 7 / 12 / 22 |
| Heavy | 672 / 100 / 28 | 800 | 12 | 23 km | 8 / 3 | 16 / 4 | 250% | 40% | 9 / 15 / 28 |
| Super-heavy | 924 / 138 / 38 | 1,100 | 16 | 18 km | 12 / 4 | 12 / 6 | 300% | 60% | 12 / 20 / 36 |

These are the immutable V1 definitions in [battalion.rs](../crates/ech_sim/src/battalion.rs). Movement costs precede climbs and crossings. Protection modifies local defence. Full stocks buy 10, 6, 4 or 2 pulses without resupply. A delivered supply point can convert to one ammunition point at most once per distribution, retaining a ration. That point leaves the supply ledger. A game with supply disabled has only its opening ammunition. A valid pulse requires an organised crew of at least 25%, functioning guns, enough ammunition and supply where enabled. Actual power scales with guns, staffing, organisation and supply.

## How fire is assigned

| Control | Effect |
| --- | --- |
| Auto | Support an eligible attack or defence under the current command. A manual hold blocks automatic fire. |
| Prepare | Support only the opening attack pulse at 125% of eligible power, rounded up. |
| Defend | Support only a defending formation. |
| Priority | Claim one of two support slots first. All ordinary eligibility checks still apply. |
| Hold fire | Release the current indirect commitment and conserve ammunition. |

Priority precedes preparation, continuing missions and ordinary support. Stable Battalion IDs break ties within each group. Active combat IDs determine processing order across simultaneous targets. A Battalion committed to one battle cannot fire into a second. Direct combat, departure or a lost reporting link interrupts support. Explicit policies can permit stationary fire after deployment while leaving manual movement orders intact. Only direct participants can advance or capture ground. The battle report identifies the tick of the last supported exchange.

Range uses physical cell centres, including an exact inclusive threshold. Imported maps use a spherical surface with millimetre-quantised Earth-centred coordinates and metre-rounded separation. Map projection and altitude do not supply range. Synthetic terrain uses the planar 3 km-side metric. There is no projectile, line-of-sight or individual gun simulation. See [geographic validation and workload limits](evidence/artillery-fire-support-v1/headless.md).

Losses reduce operational guns independently of personnel. Replacements cannot manufacture guns. Future equipment deliveries need an explicit stock debit, recipient capacity and a replayable receipt before increasing a physical record. The [command and AI notes](artillery-command-v1.md) cover future support factors and operational reviews. No industrial production, rail network, air support, dedicated counter-battery system, full fog of war or network transport is modelled here.
