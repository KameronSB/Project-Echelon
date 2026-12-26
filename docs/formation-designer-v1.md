# Project Echelon · Formation Designer V1

For current controls, capacity limits and legacy conversion, see the
[five-minute V2 guide](formation-designer-v2.md). This page describes the
original V1 workflow. Its guided openings now use the V2 editor.

Open **Templates** on the strategic strip or press **F2** in Northern Italy Free Play. The game pauses while the editor is open. The library belongs to the current country in this game. **Save template** records a version in memory. **Close → Menu → Save Game** keeps it on disk. Loading that game restores the library. Starting another game gives you a fresh library.

Use **Scenarios → Developer / Legacy → Gameplay review → Formation Designer V1** for practice. Choose **Guided play** to highlight the next control or **Free play** to explore the same paused position independently. Search by the keys below. These are openings of the existing Northern Italy V3 sandbox. They use its assets, countries and normal commands. The seven design exercises start at tick zero with the mixed support roster. The last three start at tick 164 with a live battle. The [browser screenshot](evidence/formation-designer-v1/choice.png) shows both launch buttons.

## Building a formation

1. Choose **Regiment**, **Brigade** or **Division**. The grid shows direct Battalions in the first column and subordinate groups alongside it. Select the intended parent before adding a group or Battalion. **+ Brigade** under a Division and **+ Regiment** under that Brigade create three levels. The right column always prices the whole design.
2. Fill a slot by clicking a type. Click a filled slot to replace it, reorder it with **Up** or **Down**, or choose **Remove**. **Earlier** and **Later** reorder sibling commands. **Repeat group** copies the selected group and all its children under the same parent with new slot IDs. Removing a group removes its draft subtree. Page large rosters and scroll the composition and report panes independently.
3. Select a Regiment and choose **Support**. Add a company and click **Central** to distribute it. **Shares** shows recipients and equipment. Click **Distributed** to retain the company centrally again. A company has one price in either mode.
4. Check **Overview** for people by rank, HQ and company subtotals, movement, supply and projected capabilities. **Equipment** lists the required items. An advisory permits saving. An incomplete group or invalid name must be fixed first. Hover over controls to read their effects.
5. Select the name field, type a name and press **Enter**. **Esc** cancels a rename. Save to publish. **Duplicate** creates a second ID and keeps the original for comparison. A later save adds a revision to the open design. Use **Templates** and **Compare** to pin a different baseline. The browser lists the latest owned versions. Earlier versions remain addressable by ID and version in the simulation.

Nothing here recruits people, consumes stock, modifies a deployed command or changes a loan. The physical OOB remains separate. Light anti-tank Battalions remain valid in older forces. New designs offer heavy anti-tank Battalions and organic anti-tank companies. The other eleven company effects are marked as future work. An engineer company cannot perform a deployed engineer Battalion's duty.

![Five Regiments under a Division with 300 guns, the rank breakdown and advisories](evidence/formation-designer-v1/guns.png)

## Ten walkthroughs

Each link opens a full-resolution screenshot of the release client. The results below came from the authoritative records after the controls were used. Skipping a step leaves it unobserved. **Restart** restarts the instructions while retaining your session. For a new empty library or the original battle, relaunch the exercise from Gameplay review.

| Exercise and search key | Actions | Observed result |
|---|---|---|
| [Create Infantry Regiment](evidence/formation-designer-v1/regiment.png) · `design-regiment` | Choose Regiment, add Infantry three times, rename and save. | 2,750 people including the 50-person HQ. The totals are 2,440 regulars, 248 NCOs and 62 officers. |
| [Design mixed Division](evidence/formation-designer-v1/division.png) · `design-division` | Add a Regiment to a Division. Add Infantry and Light armour inside it. Select the Division again, add Light artillery directly and save. | 2,300 people including 250 HQ personnel. The direct gun Battalion stays outside the Regiment. |
| [Create 25-Battalion artillery Division](evidence/formation-designer-v1/guns.png) · `design-guns` | Add one Regiment, add five Light artillery Battalions, repeat the Regiment four times and save. | Five Regiments, 25 Battalions, 300 guns, 500 ammunition and 16,700 personnel including 1,700 in six HQs. It saves with screening, supply and size warnings. |
| [Compare standard and reinforced Regiments](evidence/formation-designer-v1/compare.png) · `design-compare` | Save a three-Infantry Regiment. Duplicate it, add Mortar under Support and save the copy again. | The original remains at v1. Copy v2 costs 2,878 people, an increase of 104 regulars, 20 NCOs, four officers and 12 mortars. |
| [Configure support allocation](evidence/formation-designer-v1/allocation.png) · `design-allocation` | Add Anti-tank under Support to three Infantry Battalions. Switch Central to Distributed, check Shares and save. | A single 120-person company allocates 41, 40 and 39 people and four guns apiece. The whole Regiment costs 2,870 people. |
| [Design Brigade hierarchy](evidence/formation-designer-v1/brigade.png) · `design-brigade` | Add a Brigade under a Division, a Regiment under the Brigade and Motorised infantry under the Regiment. Save. | 820 field personnel plus 50, 100 and 200 HQ personnel total 1,170. |
| [Save, duplicate and reload a template](evidence/formation-designer-v1/reload.png) · `design-reload` | Save one Infantry Battalion under a Regiment. Duplicate, close, save the game under a fresh name, load the same file and reopen the second design. | Two IDs, identical slots and 950 people each. The guide resumes only after a successful write and a matching loaded snapshot. |
| [Artillery support selection](evidence/formation-designer-v1/fire.png) · `design-fire` | Select U1061 at (0, 1), choose Auto, right-click the gold marker above (1, 2), then resume time. | [Battle 1 is assigned](evidence/formation-designer-v1/assigned.png) at tick 164. At [tick 168](evidence/formation-designer-v1/pulse.png) it receives six attack support points. The gun stays in place with 19 ammunition after expenditure and resupply. |
| [Cancel active attack](evidence/formation-designer-v1/halt.png) · `design-halt` | Select U1001 at (0, 2). Click Halt and resume. | [At tick 168](evidence/formation-designer-v1/withdrawn.png) U1001 remains at the origin, disengaged under manual control. |
| [Inspect battle marker](evidence/formation-designer-v1/target.png) · `design-marker` | Left-click the label above (1, 2). | [Battle 1 opens](evidence/formation-designer-v1/marker.png) with the two active sides and the attacking Regiment. |

## Three combat gestures

**Right-click for fire support.** With a gun Battalion selected, leave the Move and Attack tools off. Gold outlines mark eligible battles and a green outline marks the requested battle. Right-click its label or the active battle hex. A refused request cannot become a march. A right-click on other friendly ground orders movement. Use **Attack only** for deliberate adjacent combat. Mixed selections and formation orders keep their existing meaning. A selection consisting entirely of guns submits one request per gun in stable order. Inspect one gun at a time for coloured targets and detailed status.

An assignment reserves a place on that side of that battle. No ammunition is spent until the next eligible exchange. Policy, range, inventory, operational command, duty, readiness and the two-gun-Battalion limit still apply. Selecting a fire policy clears the explicit choice. Existing automatic support can still operate according to that policy. A gun's own engagement, departure, reassignment outside the supporting command, depletion or the end of the battle can also release it.

**Halt an attacker.** Select the attacker directly or open the battle and check the selected attackers. Click **Halt** or press **H**. Attackers withdraw at their current origins. Other participants continue while a valid attack remains. A defender still holds the occupied cell and follows ordinary retreat rules. Use **Resume plan** when you want automation to take over again.

**Left-click to inspect.** The battle label has priority over projected counters underneath it. Clicking overlapping labels cycles the battles by stable ID. Open panels and active drawing tools keep their input priority.

## Design references and limits

The [Hearts of Iron IV strategy guide](https://forumcontent.paradoxplaza.com/public/paradox/banners/HoI_IV_Strategy_Guide.pdf#page=15) and [Division Designer overview](https://eip.gg/hoi4/guides/division-designer/) informed the use of selectable slots, a distinct support catalogue, duplication and a running cost comparison. Project Echelon uses its own tactical symbols, command tree and game values. A provisional establishment is a planning estimate. For classes without itemised equipment, the quote uses class-specific kits.

- [Versioning, validation, equipment and future recruitment](formation-template-architecture-v1.md)
- [Company prices, distribution, prospective reorganisation and officer careers](formation-designer-support.md)
- [Performance, verification and limitations](evidence/formation-designer-v1/acceptance.md)
- [Commands, logs and contributing work](evidence/formation-designer-v1/commands.md)
