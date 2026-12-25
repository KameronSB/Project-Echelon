# Project Echelon · Formation template architecture V1

## Publication and ownership

The designer edits a local `TemplateDraft`. A preview permits incomplete
names and empty groups. Publishing through `GameCommand::ChangeTemplate`
requires a nonblank name of at most 64 UTF-8 bytes without control
characters, a complete hierarchy and the country's authority. A published
design belongs to that country in this saved session. Saving a design
does not recruit personnel, debit reserves, create equipment, schedule a
tick, move a unit or change a deployed command.

The [library](../crates/ech_sim/src/formation_templates/library.rs) assigns
a new `TemplateId` at version one. Rename and structural edits append
versions to the same ID. An edit must cite the latest version. Duplicate
can copy any owned revision into a new ID, retaining its slot layout.
Equal display names are legal. Always resolve a specific design by
`TemplateKey`, the ID and version together. The latest list is for
browsing. A stale editor cannot overwrite a newer publication.

The wire form contains only typed keys, owners and drafts in increasing
ID and version order. Each history starts at one with a fixed owner.
The decoder validates ordering, continuity, structure and prices before
publication. The enclosing game checks owners against the session.
IDs and versions derive from append-only history lengths. A rejected
command consumes neither. The library accepts up to 4,096 revisions
across all countries and 8 MiB in fixed-integer bincode, including the
sequence header. These are storage limits, independent of command span.

Each committed revision has an immutable shared record and a cached
summary. Adding a revision prices that design only. Queries resolve a
key by two checked lookups. The library revision changes only on a
successful write. Snapshot clones share records. Load reconstructs the
quotes once. Neither map rendering nor the tick loop needs to price
companies or iterate the library.

## Organic hierarchy

The [draft](../crates/ech_sim/src/formation_templates.rs) stores a flat
ordered list of groups. The first is the sole root. A Division can
contain Brigades and Regiments together. A Brigade can contain Regiments.
Any group can own direct Battalions, including support Battalions.
Regiments alone hold companies. Every published group needs at least
one Battalion or child group. A valid parent edge strictly ascends in
echelon, so no cycle or disconnected chain can survive validation.

Group IDs and Battalion IDs share a nonzero namespace within one design.
Each Battalion occurs exactly once. Reordering changes display order
while retaining IDs, parent references and the recipients of distributed
remainders. The validation bounds are 64 groups and 256 Battalions per
design and 24 companies per Regiment. Multiple companies of one type pay
multiple full prices.

These IDs are local to a version. Physical `FormationId` and `UnitId`
remain separate. The [live OOB](architecture.md#flat-authoritative-order-of-battle)
continues to enforce its own structural policy. Temporary
[battle groups](temporary-battle-groups-v1.md), attachments and expiry
affect effective command independently of any design.

## Reading the quote

[Accounting](../crates/ech_sim/src/formation_templates/accounting.rs)
adds one establishment per Battalion, group HQ and company. Regulars
exclude NCOs and officers. The HQ and company subtotals are already
included in total personnel. A provisional HQ kit is charged once per
group, including nested groups. This is a planning allowance, with no
change to existing logical groups or physical HQs.

| Group | Regulars | NCOs | Officers | Basis |
| --- | ---: | ---: | ---: | --- |
| Regiment | 40 | 8 | 2 | Existing ordinary physical HQ |
| All-artillery Regiment | 260 | 30 | 10 | [Artillery V1](artillery-fire-support-v1.md) HQ and support staff |
| Brigade | 80 | 16 | 4 | Provisional V1 planning value |
| Division | 160 | 32 | 8 | Provisional V1 planning value |

An all-artillery Regiment has at least one Battalion, all with indirect
fire definitions. Changing its composition can change its HQ price.
An optional staff company adds a separate allowance.

- The [Battalion catalogue](../crates/ech_sim/src/battalion.rs) supplies
  staffing, movement and supply. Specialist equipment uses authorised
  guns or engineering sets. Other classes have one abstract Battalion
  kit each because the existing model lacks itemised inventories.
  Ammunition is the supply-point cost to fill the artillery magazines.
- Each [support company](../crates/ech_sim/src/support_companies.rs)
  contributes its price once. Distributed shares split each rank,
  equipment and supply independently across the Regiment's direct
  organic Battalions, in ascending ID order for remainders. A central
  company retains its whole allowance. Shares are a breakdown of the
  same charge. No parent counts a child's resources again.
- Heavy anti-tank remains a dedicated Battalion. The light anti-tank
  Battalion is available to existing scenarios and saves only. New
  designs can distribute organic anti-tank guns. Old deployed equipment
  and the existing [Combat Support V2](combat-support-establishments.md)
  infantry allowance keep their original accounting.
- Movement is the slowest Battalion entry cost for each terrain before
  crossings and climbs. Supply is additive, with 100 points per standard
  stationary infantry Battalion and 50 per HQ, matching the baseline
  demand ratio. Actual costs depend on scenario, movement and engagement.
- Ratings show the peak full-readiness provider. Distributed organic
  anti-tank support shares the V2 cap across providers. Air defence is
  reserved for a future system. Neither projected ratings nor warnings
  modify combat, movement or planning.

The designer warns about no manoeuvre Battalions, more than five direct
subordinates, distributed anti-tank guns without an eligible recipient,
more than 10,000 people or projected demand above 20 baseline Battalions
or twice the standard rate per Battalion. A Division with five Regiments
of five heavy artillery Battalions each is valid. Its quote totals 18,260
regulars, 2,682 NCOs, 758 officers, 300 guns, 400 ammunition points and
6,550 supply percentage points. The six HQs are included.

## Future recruitment boundary

A future recruitment command should present an owned, exact `TemplateKey`
and a reviewed resource quote. The host must resolve that revision, check
current funds and placement, reserve people by rank and equipment by class,
then validate a new physical OOB and material records as a single
transaction. Persist the source key and explicit slot-to-instance map.
An unsuccessful transaction must leave all balances and IDs intact.
Reorganisation of a live unit would require separate admission and an
explicit reconciliation of existing resources and duties.

For editable Battalion establishments, extend the slot with a versioned
catalogue reference and preserve the immutable V1 definitions for earlier
publications. Reprice new revisions explicitly. Never resolve saved
quotes through an implicitly changing current establishment. The current
release provides design and costing only.
