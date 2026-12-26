# Project Echelon · Production and Formation UX V1.1

The production instructions still apply. The template examples and images
record the V1.1 layout. See [Formation Designer V2](formation-designer-v2.md)
for the docked library, current rules and movable editor.

## Five minutes in Northern Italy

Start **Northern Italy — Free Play** as either country. Leave the game paused. All panels open with the mouse. Typing is optional.

### Minute 1 · Move one factory

Click **Production** on the top strip. In **Supply**, click the third factory to leave three on supplies. Under **Start an equipment line**, click **Infantry equipment**. Click its first factory. Check for three on supply, one on equipment and none idle.

Each icon sets a **total**, including icons to its left. Hover to see the exact number. Larger economies group factories into at most eight icons. Use the step buttons for a single factory, or zero to clear an assignment. A grey slot may need a factory released elsewhere.

![One factory available for the infantry line](evidence/production-formation-ux-v1-1/factories.png)

### Minute 2 · Read a shift

Close Production, resume for two game hours, then pause. Reopen it. A fully funded infantry factory starts at 25% efficiency. Two shifts earn 25 and 26 work points. One kit costs 50. Check **Stockpiles** for national stock and unmet field demand. A finished kit may already have gone to a Battalion.

The daily rate assumes enough steel at the current efficiency. Check actual output and steel before adding factories. Higher line priority gets steel first. **Switch** shows the cost of changing equipment. Select **Lines** to cancel, or choose another model to commit. The factory stays on the line. Unfinished work is lost.

### Minute 3 · Design a Division

Close Production. Click **Templates** next to it, then **+ Division**. Choose **+ Regiment**. Add **Infantry** three times. Read the total of 2,950 people, including 250 in the two headquarters. Click a filled slot to replace, move or remove it. Click an empty slot to add. The **Direct** column belongs to the Division.

Select the Regiment and use **Repeat group** to copy it. To build a deeper chain, select the Division, add a Brigade and click **Open** on its column. Add a Regiment inside it. The breadcrumb returns to the parent. A number beside a command identifies it in this draft. Reordering commands preserves those identities.

### Minute 4 · Check support and cost

Click **Support** under a Regiment, choose **Anti-tank**, then click **Central** to distribute one company. Check **Shares**. For three Infantry Battalions the shares are 41, 40 and 39 people and four guns each. Click **Distributed** to return to central allocation. Select a specific slot before reordering it. In add mode the adjacent actions operate on the last entry.

Read **Overview** and **Equipment**. Amber advisories allow saving. A red error gives a reason to fix the design first. Scroll the report for detail on small screens. Try five light artillery Battalions in one Regiment and repeat it four times to see all 25 at once.

![Twenty-five light artillery Battalions and the full establishment](evidence/production-formation-ux-v1-1/guns.png)

### Minute 5 · Keep a version and return

Click the name to rename. Enter accepts and Esc cancels typing. **Save template** publishes a version in this campaign. **Duplicate** creates a separate design and pins the original for comparison. Click **Templates** to search by name, echelon, Battalion or company. Use **Compare** to pin a different design, or **Edit** to start a new version.

![Two distinct templates in the restored library](evidence/production-formation-ux-v1-1/library.png)

Use **Close** to restore the previous clock setting. A changed draft offers **Keep editing** and **Discard draft**. The same formation remains selected. Right-click clear terrain to move it. **Menu → Save Game** preserves the library on disk. Templates themselves neither deploy units nor draw people or equipment.

**P** and **F2** are optional shortcuts for Production and Templates. Esc first cancels a text edit, a slot replacement or a discard prompt, as applicable.

## Guided practice

Choose **Scenarios → Developer / Legacy → Gameplay review → Production and Formation UX V1.1**. Search by key and choose **Guided play** for highlights, or **Free play** for the same paused opening. Restart resets the instructions. Relaunch for a fresh game.

| Key | What to check |
|---|---|
| `ux-production` | Click the top strip, then create an idle infantry line. |
| `ux-factories` | Use the factory icons and check the first finished kit. |
| `ux-switch` | Review the efficiency change and keep the completed kits. |
| `ux-shortage` | Two factories lack steel and complete no guns. |
| `ux-library` | Click Templates on the top strip. |
| `ux-infantry` | Save a Division containing one three-Battalion Regiment. |
| `ux-guns` | Save 25 Battalions, 300 guns and 16,700 people despite advisories. |
| `ux-support` | Distribute a 120-person anti-tank company. |
| `ux-brigade` | Expand the Brigade and save a nested Regiment. |
| `ux-reload` | Save and duplicate, save the game, load that file, open the copy. |
| `ux-orders` | Close Production and send the selected Division to (−11, 4). Use **Find** to centre the target. |
| `ux-country-b` | Create and staff B's line. A keeps its four supply factories. |

[Design and acceptance record](evidence/production-formation-ux-v1-1/README.md) · [Production rules](equipment-production-industry.md) · [Template rules](formation-template-architecture-v1.md)
