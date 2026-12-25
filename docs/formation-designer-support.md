# Project Echelon | Formation Designer V1 support companies

A company is part of a Regiment's design. Saving or duplicating a design
does not spend personnel, change a deployed Regiment, issue orders or create
a counter. A Brigade or Division receives company costs through the
Regiments it contains. Each company slot costs a complete establishment,
even if another slot has the same type.

## Try a distributed anti-tank company

Add one anti-tank company to a Regiment of three infantry Battalions.
Select **Central** to retain the company's 120 people and 12 guns together
at the Regiment. Select **Distributed** to split the same resources among
the direct organic Battalions. For three slots with IDs 1, 2 and 3, the
allocation is as follows.

| Recipient | Regulars | NCOs | Officers | AT guns | Supply points per 100 of base demand |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 32 | 7 | 2 | 4 | 9 |
| 2 | 32 | 7 | 1 | 4 | 8 |
| 3 | 32 | 6 | 1 | 4 | 8 |
| **Company total** | **96** | **20** | **4** | **12** | **25** |

The designer charges the total once. The three rows show where that
establishment would go. In each column, equal whole shares come first and
the lowest stable slot IDs receive one remaining item apiece. Reordering
the slots keeps the allocation unchanged. Adding or removing a recipient
can change the split in a new design version. An unfinished draft with no
recipients retains everything centrally. Operational attachments never
enter this calculation.

The organic anti-tank preview uses the [Combat Support V2](combat-support-establishments.md)
readiness rule. Infantry and motorised infantry with a distributed share
can each cover up to two points, bounded by one point per allocated gun.
At six of twelve attack points a fully equipped share covers one point.
At full readiness all three rows together can cover **two** points. V2
takes the strongest eligible organic contribution on each side. More
companies still cost resources. They cannot raise this ceiling. Retained
guns and shares assigned to other roles give no organic contribution.

The preview assumes sufficient hostile armour. Actual exchanges require
the existing eligible combatants, crew readiness and effective reporting
links. The battlefield limits combined protection to half of adjusted
hostile armoured attack, rounded down. Earlier rosters keep their original
rules, including the existing embedded allowance for qualifying V2
infantry. The designer never adds a second allowance to deployed units.
New designs offer a heavy anti-tank Battalion for dedicated support.
Existing light anti-tank Battalions retain their identity, equipment,
casualties and orders. No conversion credit exists.

## Company catalogue

Values are provisional game costs. Supply is the percentage of an ordinary
Battalion's base demand added to the design. All company effects other
than the organic anti-tank preview are future work. The [immutable catalogue](../crates/ech_sim/src/support_companies.rs)
and [template accounting](../crates/ech_sim/src/formation_templates/accounting.rs)
are the authoritative sources.

| Company | Regulars / NCOs / officers | Equipment | Supply | Capability |
| --- | --- | --- | ---: | --- |
| Anti-tank | 96 / 20 / 4 | 12 AT guns | 25% | Organic anti-tank preview |
| Mortar | 104 / 20 / 4 | 12 mortars | 25% | Future mortar fire |
| Reconnaissance | 76 / 16 / 4 | 8 scout kits | 15% | Future scouting |
| Signals | 64 / 12 / 4 | 16 radio sets | 10% | Future communications |
| Medical | 56 / 10 / 6 | 6 aid stations | 10% | Future casualty care |
| Supply | 94 / 14 / 4 | 12 supply kits | 15% | Future distribution |
| Transport | 106 / 18 / 4 | 36 trucks | 30% | Future lift capacity |
| Maintenance | 74 / 18 / 4 | 8 workshops | 15% | Future servicing |
| Field repair | 60 / 16 / 4 | 6 repair kits | 20% | Future repairs |
| Engineers | 122 / 22 / 6 | 4 engineer sets | 25% | Future field works |
| Artillery observation | 48 / 10 / 6 | 8 observation kits | 10% | Future spotting |
| HQ staff | 42 / 12 / 10 | 4 staff kits | 10% | Future staff capacity |

A company cannot substitute for a required HQ. The optional HQ staff slot
adds 64 people to the ordinary HQ price. Scouting, engineer assistance and
indirect fire still depend on [reconnaissance](battalion-mobility-v1.md),
[engineers](engineering-and-air-defence-v2.md) and
[artillery](artillery-fire-support-v1.md) with actual positions, inventories
and duty eligibility. A mortar company cannot open a fire mission.
A supply company cannot create stock.

## Future deployment and reorganisation contract

These are design requirements for a future feature. V1 exposes no live
conversion, recruitment or promotion command.

1. Pin the design ID, version, owner and establishment rules at recruitment.
   Map each organic slot to one owned formation or physical unit. Debit real
   personnel by category, equipment by kind and initial stock once in a
   country-authorised transaction. Keep retained inventory at the owning
   Regiment and distributed inventory with its named recipients. Record
   losses and receipts against those accounts. Replacing people cannot
   restore guns. Never recalculate deployed inventory from the latest design.
2. To enlarge a Regiment into a Brigade, preview the exact original
   FormationId, proposed structure, funded HQ change, current organic roster,
   outstanding loans, combat commitments, existing orders and operation
   participants. Distinguish a Brigade that retains the original Regiment
   as a child from replacing the command itself. Keeping both requires
   both establishments. A standard new Regiment HQ costs 40 / 8 / 2 and
   a Brigade HQ 80 / 16 / 4. A dedicated artillery Regiment HQ costs
   260 / 30 / 10. A Division HQ costs 160 / 32 / 8. Use actual available
   staffing for transfers and refunds. An authorised vacancy has no value
   to return.
3. Revalidate country authority, revisions, active commitments, personnel,
   equipment, HQ placement and the complete deployed OOB at admission.
   The current deployed hierarchy is stricter than the design hierarchy.
   Reject unsupported arrangements until the relevant runtime policy exists.
   Keep [temporary loans](temporary-battle-groups-v1.md) separate and
   preserve their deadlines. Require explicit handoffs for affected plans.
   Preserve physical IDs, positions, readiness, equipment losses, ammunition
   and manual orders. Publish the full validated change atomically or
   leave the state untouched.
4. Persist the pinned revision, physical bindings, inventory accounts,
   authorised handoffs and any pending deadlines. Rebuild summaries from
   stable IDs on load. Template previews remain disposable and never drive
   a combat pulse, replacement or transfer.

## Future appointments and careers

[Existing named officers](personnel-command-usability-v1.md) occupy actual
officer slots. A designer requirement for two officers cannot create two
named people. Keep OfficerId, rank, billet and funding separate. The
current appointment policy normally selects a Colonel for a Regiment, a
Brigadier for Country A's Brigade and a Brigadier General for Country B's
Brigade. Faction overrides remain authoritative. Changing the command
does not promote its incumbent.

A future appointment transaction should require a surviving eligible
officer, a funded vacant slot and explicit release from any previous
billet. For succession, give a designated eligible deputy first priority,
then a qualified available staff officer under a versioned policy, with
stable OfficerId resolving equal priority. Record the acting appointment
and its effective tick. Leave the billet vacant if nobody qualifies.
Separate acting command from permanent appointment and promotion.

Track service, training, appointments, relief, promotion, reserve status
and loss as dated career events on the same identity. Staff quality would
need funded personnel, explicit qualifications and a versioned evaluation
rule. No V1 rank, name, company label or HQ count confers a staff-quality
or combat bonus.
