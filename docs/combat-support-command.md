# Project Echelon · Combat Support V2 command and inspection

## Read the counters

Select a friendly Battalion and open **Inspect → Overview**. The first line
shows its physical phase and current rating against its establishment rating.
The next line gives serviceable guns or engineering sets and staffing. The
**Personnel** tab breaks staffing down by rank. **Logistics** shows supply
access and consumption.

| Symbol | Meaning | How to use it |
| --- | --- | --- |
| Chevron with L or H | Light or heavy anti-tank | Station it within one hex of a battle involving friendly manoeuvre troops under its supporting command. Check for enemy armour. |
| U-shaped arc with L or H | Light or heavy anti-air | Compare mobility, guns and the air-defence rating. Movement, supply, staffing, equipment losses and local ground combat are active. There are no aircraft or air missions. |
| Bridge | Combat engineers | Check **Local recipient**. Share a hex before a river crossing or stand adjacent to a stationary defender on friendly ground. |
| Dot with L, M, H or S | Artillery | Use the [indirect fire controls](artillery-fire-support-v1.md). Only artillery uses these controls and the amber range outline. |

Click a counted stack to browse its members. At formation and regional
zoom, a plus marks mixed support presence. Hover for classes, for example
**Art LH · AT H · AA L · Eng**. The Battalion count still covers the local
force. Open the command overview for all current members, including troops
elsewhere. **Specialists** counts effective on-map Battalions, including
those moving or recovering.

## Assign support

1. Select a reserve Battalion. Check **Support for**. A ready independent
   reserve can still be unassigned.
2. Hold **Ctrl** through a right-click on a friendly receiving Division HQ.
   Choose the intended host if several commands share the cell. Read the
   [transfer review](command-interface-oob-v3.md) and confirm it.
3. Check the new recipient. The Battalion stays in the same place with
   its own people and equipment. To return it, use **Preview dissolve** and
   **Confirm dissolve** for the temporary battle group. A timed loan also
   ends at its exclusive expiry tick.

Support follows the current operational parent. A dedicated support
Regiment passes responsibility to the first eligible field command with
a live HQ. A mixed independently executable Regiment or a battle group
can keep support for its own members. A shared Army or country alone
grants no claim. A whole independent Regiment can also transfer through
the ordinary command review. The receiving command still needs eligible
troops within reach.

A manual movement order can hold a specialist after arrival. **Resume
plan** clears that hold and any remaining queued waypoints. Check
**Unavailable** for deployment, recovery, crew, supply or conflicting
duties. A Battalion fighting directly cannot lend its weapons elsewhere.
Artillery keeps its [own fire policy](artillery-command-v1.md).

## Check the result

Click the battle marker and hover the support line. **Atk AT** is fire
power removed from defending armour by the attacker's anti-tank weapons.
**Def AT** is the corresponding reduction to attacking armour. The numbers
include organic weapons. The tooltip identifies a contributing specialist
when one took part. **Eng +4** means four additional defence points on
that exchange. All three refer to the displayed tick. A separate artillery
line can retain an earlier tick.

For a crossing, inspect the marcher's remaining edge countdown. **If
starting now** shows the current price and identifies available engineering
assistance. Once an edge starts, the accepted countdown stands even if
the engineer begins recovery or changes command. The benefit applies
to the river surcharge on an eligible individual step. It does not open
water, discount an entire marching column or speed up strategic transport.

## National and local reviews

The default game stays manual. With the [V3.1 opponent](operational-ai-v31.md)
explicitly enabled, each opening review can submit one country command.
Before delegating its front, the Army can receive one independent
artillery Regiment and one specialist Regiment through its Corps. A mixed
support Regiment occupies both slots. The live command graph determines
which slots remain. The review checks up to 16 independent roots and
ten proposed front edges. A protected order or loan blocks transfer of
the affected Regiment.

An available anti-tank or engineering Battalion within one hex of a
friendly edge counts once. Anti-tank near observed opposing armour takes
priority, then usable artillery power, then the number of nearby ground
specialists. Stable formation IDs break ties. Anti-air can accompany
its Regiment without supplying an air mission or a ground support score.
The recipient is the eligible Corps with the least ready power outside
its reserve. A transfer allocates responsibility without marching troops.

**Inspect → Operations → Force assessment** shows ready support counts
inside the selected Army or Corps. A Division held independently stays
outside the Army total. Specialists contribute no automatic adjacent
attack or coverage donors. The faction-aware contact estimate includes
the actual applicable preparation bonus in enemy defence. It exposes
neither enemy support IDs nor private orders. This is a current estimate.
Readiness or competing duties can change before a combat pulse.
