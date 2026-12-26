# Project Echelon · Production and Formation UX V1.1

[Five-minute player guide](../../production-formation-ux-v1-1.md) · [Performance](performance.md) · [Commands](commands.md) · [Changed files](files.md) · [Automated checks](observations.json)

## Visual comparison

These are original Project Echelon render captures at 1920 × 1080. Open the images at full resolution to read the controls. The **before** images come from the archived Equipment and Production V1 client. Its factory frame matches the published V1 PNG byte for byte. The older standalone Formation Designer V1 images predate the production button.

| View | Before | V1.1 |
|---|---|---|
| Release one supply factory and assign it to infantry | [Full screen](before-factories.png) | [Left dock](factories.png) |
| Reopen the library after a disk load | [Library](before-library.png) | [Searchable cards](library.png) |
| Inspect a saved artillery Division | [Tree at the Division root](before-guns.png) | [Five full columns](guns.png) |

[Top strip](strip.png) · [Switch preview](switch.png) · [Steel shortage](steel.png) · [Country B](country-b.png) · [Support shares](support.png) · [Open Brigade](brigade.png) · [Return to orders](orders.png) · [Lesson picker](choice.png)

## Design references and decisions

- The stacked lines in the [HOI4 production walkthrough](https://www.gamepressure.com/heartsofiron4/production/z28fac) put equipment, staffing, output and efficiency together. Echelon uses that reading order in the left dock. Original factory silhouettes are cumulative selectors. Supply shares the factory budget and has a matching row. It retains the simulation's fixed rate, without a fictitious efficiency bar. Large economies use at most eight proportional bands, with a partial band for the available capacity and exact one-factory steps.
- The [logistics overview](https://www.gamepressure.com/heartsofiron4/logistics/z38fad) separates equipment availability and need. Echelon puts that comparison on **Stockpiles** and sorts shortages first. The daily figure on a line assumes full funding at current efficiency. Last shift, accumulated work, stock on hand, field deficits and steel shortfall report different quantities. A higher numeric priority gets steel first, with stable identity as the tie breaker. Switching uses the simulation's retention quote.
- The [Recruit & Deploy screen](https://sohg912.blog.fc2.com/blog-entry-5.html) and [template workflow](https://www.gamepressure.com/heartsofiron4/10-simple-steps-for-beginners/zb8f9d) guided the permanent navigation and Edit/Duplicate controls. The V1 Designer entry was a working compact button among map filters. It was easy to miss, particularly when the strip wrapped. The new national tile names the library and displays F2. Each card carries the owned stable template key that a future recruitment command could reference. There is no deployment action.
- The [Division Designer example](https://forum.paradoxplaza.com/forum/threads/icons-are-missing-in-division-designer.1578260/) and [slot workflow](https://stratemgames.space/en/hearts-of-iron-iv/clusters/everything-about-divisions/complete-division-guide/division-basics/how-to-create-a-division) informed the grid and live totals. The Direct column holds Battalion-level divisional support. Companies belong to Regiments. Expanding a Brigade changes the visible subtree while the quote still covers the whole formation. The editor keeps Echelon's independent mixed groups, organic company distribution and versioned publication. No XP, research, new unit types or recruitment rules were added.
- Shared Bevy nodes use the project's typeface, brass accents, original production marks and tactical counter strokes. Hover and keyboard focus expose effects and unavailable reasons. The clock displays the existing temporary edit suspension. Underlying commands stay visible where space permits and are blocked during editing. Long catalogues and narrow reports scroll vertically. The guide's **Find** action explicitly recentres a map target. Opening and closing panels do not request camera movement.

## Interaction counts

Counts start on the map unless otherwise stated. They exclude pointer travel, hover, running time and save-file entry. The runs reproduce the catalogue path. The shortcut card count and large economy comparison follow the enabled controls.

| Task | V1 | V1.1 |
|---|---:|---:|
| Open Production, release one supply factory, create infantry equipment, assign one | 5 | 4 via starter card, 5 via full catalogue |
| Staff an existing idle line, including opening | 3 | 3 |
| Raise 8,750 to 9,000 with 250 free, already open | 250 single steps | 1 icon |
| Open library without F2 | 1 filter-row button | 1 national tile |
| Duplicate from the library | 2 | 1 |
| Build and save 25 light artillery Battalions | 13 | 13 |
| Inspect all 25 after saving | 5 group selections | 0 |

## Responsibility and scope

All four requested gpt-6.3-astra specialists ran at High. The launch settings were checked at orchestration. The children could not introspect their own settings. There was no model or effort fallback. Each specialist audited before editing, used a separate detached worktree on the same base and handed off only owned files.

- **A** built the dock, original marks, virtual line list, allocation controls and conservation tests.
- **B** built the retained editor, group navigation, slot replacement, quote panes and hierarchy tests.
- **C** promoted Templates, implemented shared styles and hints, reviewed the guide targets and fixed the clock's edit indication.
- **D** wrote the independent workload and allocation worker, reviewed screenshots, traced movement costs and checked regressions.
- **Lead** integrated the changes, built the library and search, authored the lessons and observation checks, ran the release workflows and addressed findings from the independent review.

The requested `9d92a00` had advanced to `e9595e0` on origin/main. The intervening commit added the design-reference policy to AGENTS.md. This branch uses that integrated base and clarifies its compatible gameplay default. The only simulation edit shares the existing line-count and ID-exhaustion check with the view. The save version, command types, country grants, industrial accounting, physical rosters and movement algorithms are unchanged.


## What the runs established

The **final release** passed all 12 V1.1 lessons at 1920 × 1080 with the help audit enabled. It also repeated the three combat checks. The guide follows rendered button bounds and sends in-window pointer events through Bevy. The highlighted target must resolve and the guide must observe the corresponding change. The results include the following checks.

| Check | Observation |
|---|---|
| Production A | One factory finished a kit by tick 8. Switching left a finished kit in stock and put the light artillery line at 25%. Two unfunded factories made zero guns. |
| Production B | One B factory made infantry equipment, three remained on supplies and all four A factories remained on supplies. Both countries also have allocation, ledger and funded-shift tests. |
| Formation quotes | The infantry Division required 2,950 personnel. The five-by-five Division quoted 300 guns and 16,700 personnel. The distributed company retained its 120 people. A Brigade containing a Regiment saved successfully. |
| Restore and dispatch | An isolated disk save and load recovered both IDs and the copy's slots and 950 personnel. After closing Production, F110 received a march with 19 unit destinations. |
| Combat | At tick 168 U1061 had 19 ammunition after providing six support from range. Halt kept U1001 under manual control at (0, 2). Clicking the battle marker opened battle 1 at (1, 2). |
| Existing paths | All ten industry and ten design walkthroughs passed across the review and final clients. Separate trials passed for transfers, stack loans, direct marching and redeployment. Both countries' debug wheel trials preserved authority and selection through Tactical → Regional → Tactical. |
| Replay | Three 600-tick trajectories repeated twice and matched the previous executables byte for byte in their authority traces. A previous 100-Division checkpoint continued exactly for 256 ticks. V20 and V21 each matched 105 states. The separate legacy and Designer replay checks each matched 49. |

The [test record](observations.json) distinguishes `native` and `w` review runs from `accept` and `confirm` final runs. The first review exposed a Halt probe that exhausted its frame allowance at tick 166, even though Halt had been accepted. It now waits for the tick 168 observation within the overall timeout. The other review findings led to clearer projected output wording, retained disabled explanations, narrower controls, focus and wheel fixes, and a guide destination clear of an HQ marker. The earlier review did not serve as the final check of the new lessons.

## Screen review

The independent reviewer and lead inspected native captures at all three sizes. Factory allocation, the full artillery grid and reopening a saved copy completed at **both scales for every size**, first on the review build and then on the final build. The published candidate frames come from the final client. Images were converted from RGB captures to PNG without cropping or recomposition.

| Size | 100% | 125% |
|---|---|---|
| 1280 × 720 | [Dock](factories-720.png) | [25 slots](guns-720-125.png) |
| 1920 × 1080 | [Dock](factories.png) · [25 slots](guns.png) · [Library](library.png) | [Library](library-1080-125.png) |
| 2560 × 1440 | [Dock](factories-1440.png) | [25 slots](guns-1440-125.png) |

- The dock uses about 34% at desktop size. A width cap holds it to 840 pixels at 2560 × 1440 and 100%. The 398 logical pixel minimum takes about 39% of 1280 × 720 at 125%. All five groups and the Direct column remain visible without horizontal scrolling in the ordinary full design.
- At 720p with 125% scaling, scroll for advisory details and some explanatory text. At compact widths the dock can cover the start of a background formation title or part of Redeploy. Map orders are suspended while editing. Close the dock before issuing one. Larger UI scales and other aspect ratios were not tested.
- Windows desktop automation enumerated the windows and read the isolated B client at 1280 pixels after a foreground process lookup failed on the first attempt. No global mouse or keyboard events were sent. Click coverage comes from the native in-window driver. This was an automated review without a human playtest.
- The client logged the existing overlay manifest warning and 66 unresolved river sides with complete mandatory Po topology. There were no changes to map data. The [performance results](performance.md) include the remaining 20,000-unit movement limitation, costs to open the editor and the scope of allocation sampling.
