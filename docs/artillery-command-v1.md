# Project Echelon artillery command and operational review

## Assign a reserve

Select an independent artillery Regiment by its HQ. Use the usual reporting
review to place it under a Corps or a Division with space. A whole Regiment
under a Corps can support that Corps' manoeuvre Battalions. Transferring the
Regiment leaves the guns in their current positions. A distant battery may
need a separate march and time to deploy.

For a temporary loan, select the physical artillery Battalion and
Ctrl-right-click the destination Division's HQ. Check the named receiver
and any plan handoffs before confirming. Return it with **Release temporary
attachment**. The [existing command controls](command-interface-oob-v3.md)
also let you review the current superior. A battle group needs an eligible
Regiment, Brigade or Division HQ. Adding a loan across a delegated Army front
requires resolving that front first.

## What the assignment permits

The effective reporting chain determines support at the time of the pulse.
An organic Regiment passes support up to its Division. A mixed independent
Regiment or a battle group can support its own members. A dedicated artillery
Regiment reports through to its executable field command. An independent
artillery reserve awaits assignment. Shared Army, Force or country membership
alone grants no fire support.

At least one manoeuvre participant on the supported side must currently
belong to the recipient and share the gun's country. Losing that relationship
removes eligibility. Battle-group loans expire at their exclusive deadline.
The original administrative record survives and the current reporting chain
determines the next recipient. Personnel, guns, ammunition and player orders
stay with each physical Battalion. Indirect support has no place in the
manoeuvre roster, the attack axes or the list of advancing units.

## National review

The explicitly enabled [V3.1 opponent](operational-ai-v31.md) can transfer
one independent artillery Regiment before it orders its Army to defend.
It checks up to 16 independent commands and ten proposed primary edges.
Each ready Battalion covering any of those edges contributes its pulse
value once. The strongest eligible Regiment wins, with ties settled by
formation ID. A manual order, explicit fire policy override or existing
commitment protects the reserve. The recipient is the eligible Corps with
the least ready manoeuvre power outside its reserve. The transfer uses the
ordinary country command, preview and admission checks. It consumes that
review's single submission. The next review observes the front again.

During a force assessment, each complete Corps sector can count up to 32
ready artillery Battalions against its first 16 primary edges. For each
gun the assessment checks reach and a friendly manoeuvre recipient on that
edge. Launch and retention assess their own eligible participants. Each
comparison counts a gun at most once and reserves at most two support
slots per target. Priority wins first choice. Preparation contributes its
opening bonus to launch only. The indirect share in
`FriendlyStrength::artillery_attack` is already included in local attack.
The estimate does not spend ammunition or promise a future shot.
Movement, depletion, commitments, hold fire, defensive-only orders and
player holds remove offensive availability. The enemy estimate continues
to use the existing faction-aware local observation.

## Operational AI V4 extension points

Future reviews could compare several eligible receiving sectors, stage
artillery through ordinary movement orders and revisit allocations after
losses. Any retained request, commitment deadline or estimate that affects
future decisions must enter the versioned simulation state and replay
checks first. Commander quality, HQ staffing, observation and communications
could modify the common eligibility or pulse-value calculation. V1 grants
no such bonuses and reads no enemy reserve, ammunition or order records.
