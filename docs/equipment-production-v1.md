# Project Echelon · Equipment and Production V1

For the dock and factory icons see the [five-minute V1.1 guide](production-formation-ux-v1-1.md). The images below show the V1 layout.

## First production order

Start a fresh **Northern Italy — Free Play** session. Press **P** or click **Production**. The country begins with four military factories making supply, 96 steel and no spare equipment. Click **Release 1** beside supply, choose **+ New line**, pick **Infantry equipment**, then click **+** on that line. Close the panel with **P** or **Esc** and resume time. In two game hours the first kit is complete.

Open **Stockpiles** to see what remains after issue. A kit completed for an eligible short unit can go straight into the field in the same hour. Select a counter, stack member or command and open **Equipment** for authorised, held and operational quantities. The equipment counter on the top strip counts short families, so a single short family may represent many items. With no suitable selection it opens the national balance.

The layout draws on the [production lines and factory controls](https://www.gamepressure.com/heartsofiron4/production/z28fac), [logistics balances](https://www.gamepressure.com/heartsofiron4/logistics/z38fad) and [top-level navigation](https://www.gamepressure.com/heartsofiron4/interface/z78eb8) in Hearts of Iron IV. Echelon uses its own country, stock, personnel and order systems. Steel priority orders competing production lines. Replacement priority decides who gets finished items. These settings are independent.

## Ten walkthroughs

Go to **Scenarios → Developer / Legacy → Gameplay review → Equipment and Production V1**. Choose a review, then choose **Guided** for highlighted controls or **Free play** for the same paused opening without the guide. A guide reads actual command results, quantities and line state. Skipping a step does not satisfy its check. For exact numbers at the indicated hours, use speed 1 and pause at the first qualifying shift. Each hour takes four ticks. At higher speeds several shifts can complete before the next click.

[Open the scenario browser capture](evidence/equipment-production-v1/choice.png)

### 1. Create production line

Open **Production → + New line → Infantry equipment**. The line starts with zero factories and 25% efficiency. Supply still owns all four factories. An idle line uses no steel and produces nothing.

![The model chooser highlights infantry equipment](evidence/equipment-production-v1/line.png)

### 2. Allocate factories

Open **Production**. Click the **third factory** beside supply, then the **first factory** on the existing infantry line. Check the three remaining supply factories and one equipment factory. Close, resume for two hours, then open **Production → Stockpiles**. The first kit cost 50 work points. Two shifts earned 25 and 26, leaving one point on the line.

![Assigning the released factory to the infantry line](evidence/equipment-production-v1/factories.png)

### 3. Efficiency growth and switching

Resume for two hours. Open **Production** and check that the infantry line has reached 27% efficiency or more. Click **Switch**, review the preview, then choose **Light artillery**. At 27%, the new line starts at the floor of 25%. The factory stays assigned, completed kits stay in stock and the unfinished work is discarded. If you wait longer the preview reflects the higher starting efficiency.

![Changing the existing line to light artillery](evidence/equipment-production-v1/switch.png)

### 4. Resource shortage

Resume for one hour. Open **Production**. Both light artillery factories are blocked by the zero opening steel balance. No guns or work points accrue. In Free play, run through midnight to see a new steel delivery after the last shift of the day.

![Two assigned factories lack steel](evidence/equipment-production-v1/steel.png)

### 5. Replace artillery guns

With F170 selected, click **Equipment**. U1061 has 12 authorised light guns, 11 held and 10 operational. Resume for four hours. Two factories earn 212 points, enough for one gun. The Battalion now holds 12 with 11 operational. The damaged one remains on hand. Ammunition still has its own account.

![Light artillery holdings after issue](evidence/equipment-production-v1/guns.png)

### 6. Reinforce under-equipped infantry

Select **Equipment** for F110. U1001 starts 12 kits short. Resume for four hours. Eight reserve kits and four newly produced kits bring the Battalion back to 800. Use **Production → Stockpiles** to check the remaining national balance.

![Infantry equipment restored to the field](evidence/equipment-production-v1/infantry.png)

### 7. Prioritise one Army

Open **Equipment** for the preselected Army and choose **High**. Resume for one hour. U1001 under this Army receives all eight kits and still needs four. U1041 in the other Army still needs twelve. To compare, start the same review in Free play and leave both at Normal. Each eligible Battalion receives four.

![Army priority applies to standing subordinates](evidence/equipment-production-v1/army.png)

### 8. Regimental support equipment

Click **Equipment** for F112. Its existing Regiment is bound to a saved template revision. Resume one hour. U1010 draws two light anti-tank guns, bringing all three Battalion shares to four. The 16 radios remain at U1190, the HQ. Changing the library later leaves this deployed revision intact.

![Distributed guns and central equipment in the Regiment](evidence/equipment-production-v1/company.png)

### 9. AI production

At tick 32 you have taken over Country A after its national controller reviewed production at ticks 1 and 25. Open **Production**. Check the retained decision, one factory on infantry kits and three on supplies. Close and resume for one hour. Open **Production → Stockpiles** to verify completed kits are being issued against the original deficit of 80. The controller has already relinquished command. For continuous AI play choose the national opponent in a new Free Play session.

![The controller's production decision and line after takeover](evidence/equipment-production-v1/ai.png)

### 10. Save and reload

Open **Production**. Confirm 25 of 50 work points at tick 4, then close. Use **Menu → Save Game**, enter a new name, save and load that exact file. Resume for one hour. Open **Production → Stockpiles**. At tick 8 one finished kit is in stock. The next one starts with the remaining point. The guide resumes only from a matching saved state.

![Saved work becomes finished equipment after loading](evidence/equipment-production-v1/reload.png)

## Delivery and combat rules

- A new game starts with full issued equipment. Authorised quantities belong to individual physical units, including HQs. Command totals sum distinct custodians. The [catalogue and template binding rules](equipment-establishments-v1.md) explain what the quoted amounts mean.
- Choose **Low**, **Normal** or **High** for a unit or command. **Inherit** removes that override. The closest override wins, with Normal at the root. Permanent operational commands, including newly formed Corps and Armies, participate. A Battalion loan or temporary attachment retains its organic account. An allied host has no claim over the lender's stocks. Army Group priority uses an existing command where present. There is no new Army Group creation command.
- Each completed hour, supply connectivity is published before equipment issue. Eligible units must be on the map, stationary, out of battle, unrouted and connected if the scenario uses supply. A completed order no longer blocks issue. Delivery is an abstract same-hour transfer. There are no trains or item convoys.
- Within a country and family, High is filled first. Each rank shares scarce stock in equal rounds up to individual demand. A partial round resumes after the last successful stable unit ID, even across a save. Held but non-operational equipment occupies its place. It does not draw a second one.
- Direct combat uses the lower of staffing or strength effectiveness and equipment effectiveness. Infantry weights kits, machine guns and mortars 70/20/10. Motorised and cavalry reconnaissance use 80/20 kits and machine guns. Tank and armoured car power follow operational vehicles. Below 75% of required trucks or fighting vehicles the unit uses the existing slow heavy-artillery movement costs, keeping its original unit type. These are provisional thresholds.
- A completely unarmed unit cannot initiate or maintain an attack or take territory. It can still be attacked. Operational guns limit direct fire, indirect artillery and specialist duties. Ammunition, supply and personnel remain separate. Personnel recovery never issues equipment. Combat losses use carried whole-item fractions. Communications, medical and repair items have no new gameplay effects.
- See [industrial accounting and national reviews](equipment-production-industry.md) for shift timing, costs, line losses, daily steel and the controller's minimum commitment. Future recruitment can consume the establishment quote and reserve stock in a new transaction. No units are raised or converted by this release.

## Compatibility and evidence

The application explicitly enables equipment for new ordinary Free Play sessions and these ten reviews. Older starts retain their own fixtures. Callers of the historical Rust builder opt in with `GameState::enable_equipment` at opening. Saving an enabled game uses V21. Loading older campaigns preserves their original economy. Inventory indexes, cached combat limits and UI pages can be reconstructed. National balances, fractional work and losses, priority cursors, ownership and AI decision inputs survive reload.

[Verification and limitations](evidence/equipment-production-v1/README.md) · [Commands](evidence/equipment-production-v1/commands.md) · [Headless measurements](evidence/equipment-production-v1/headless.md)
