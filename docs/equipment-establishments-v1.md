# Project Echelon equipment establishments V1

An establishment is the equipment a physical unit should hold at full issue.
Open a unit and compare its three counts. A light artillery Battalion with
**12 authorised, 8 held and 7 operational** can receive four guns. One of
its existing guns is out of service. Issuing four raises it to 12 held and
11 operational. No repair or ammunition accompanies that delivery.

## Provisional catalogue

Both countries use the same [V1 catalogue](../crates/ech_sim/src/equipment.rs).
The following numbers are game tuning. An infantry equipment item represents
one personal kit. A gun, mortar, vehicle or grouped support kit counts as one
whole item. No equipment piece has its own position or counter.

| Physical custodian | V1 establishment |
| --- | --- |
| Infantry | 800 personal kits, 36 machine guns, 9 mortars |
| Motorised infantry | 720 personal kits, 36 machine guns, 9 mortars, 90 trucks |
| Cavalry reconnaissance | 440 personal kits, 12 machine guns, 8 scout kits |
| Motorised reconnaissance | 342 personal kits, 12 machine guns, 48 trucks, 8 scout kits |
| Armoured car reconnaissance | 36 armoured cars, 8 scout kits |
| Light armour | 45 light tanks |
| Light, medium, heavy or super-heavy artillery | 12 guns of the matching class |
| Light or heavy anti-tank | 26 light or 45 heavy AT guns |
| Light or heavy anti-air | 57 light or 24 heavy AA guns |
| Combat engineers | 12 engineering sets |
| Each physical HQ | 1 HQ kit |

An older infantry or motorised infantry roster without a designer binding
includes two light AT guns for its embedded Combat Support V2 allowance.
When a scenario binds a design, the actual company shares replace that
allowance. Only operational guns with eligible infantry can contribute,
subject to the original reporting, readiness and per-side limits.
Other specialist equipment counts come directly from the
[Battalion definitions](../crates/ech_sim/src/battalion.rs). The artillery
record remains authoritative for operational guns and engineer sets. The
inventory holds any additional company equipment of the same family.
Extra sets cannot lift a specialist above its existing capacity.

## National accounts and losses

For each country and family, the following equality must hold.

```text
opening endowment + completed production = unissued stock + deployed holdings + losses
```

The opening endowment includes deployed equipment. An opening shortage
reduces that endowment. Damaged items stay in deployed holdings and cannot
request replacements. They are reserved for future repair rules.

A combat Strength loss adds the unit's authorised quantity times the
Strength loss to a running numerator. Divide by maximum Strength to obtain
whole items lost and carry the remainder into the next pulse. Losses consume
operational items first and stop at zero holdings. The remainder clears when
the last item is lost. Personnel replacement and equipment receipts leave
the accumulated fraction unchanged. Artillery's ammunition, supply costs
and firing commitments continue to use their existing accounts.

Defeat writes off remaining holdings and removes future demand. An orderly
HQ disbandment returns serviceable equipment to its owner's stockpile and
writes off damaged items. A newly created physical HQ starts with an empty
equipment account. A command that shares an existing HQ adds no duplicate
inventory.

## Template revisions and organic ownership

A published `FormationTemplate::equipment_establishment()` quotes the
requirements by stable slot ID across all groups in a design. Each group
has one HQ price. Battalion slots receive their base equipment plus any
distributed shares. Each [support company](formation-designer-support.md)
adds its complete equipment price exactly once, even with repeated slots.
The existing company rule gives integer remainders to the lowest direct
organic Battalion slot IDs. Its central shares stay with the Regiment HQ.

A scenario can pin a published Regiment version to an existing Regiment
with a physical HQ. Ascending Battalion slot IDs must match ascending
direct organic UnitIds by type and country. A Regiment with three eligible
slots and one distributed AT company therefore charges 12 guns, four per
Battalion. Adding a central AT company puts another 12 guns on the HQ.
Editing the design creates a new revision and leaves all 24 guns where
they were. Attachments, loans and battle groups never recompute shares.
A lost custodian's equipment is written off without redistributing it.

The opening transaction creates no additional companies as map units,
personnel or appointments. This equipment-only binding does not implement
recruitment, training, template conversion or live reorganisation.
Existing scenarios without the V1 opening keep their former inventories
and combat rules. Loading a legacy save grants no stock.

## Save and extension boundaries

The V1 equipment envelope records the catalogue version, original
`TemplateKey` and physical bindings, country balances, compact lines and
fractional losses. It uses one model per family. The stable
`EquipmentModelId` resolves to its compatible `EquipmentFamily`. A future
mixed-model inventory will need a new save revision to retain separate
model quantities. Unknown models have no eligible establishment.

Validation reconstructs the expected roster, checks fractions and country
balances against physical holdings, and rejects inconsistent templates or
duplicate custodians. The scheduled allocator reads a sparse index of missing
items rebuilt on load. Presentation revisions and derived combat capability
caches have no saved decision authority.

Designers can quote a future recruitment transaction from the pinned
publication before funding people, HQs and equipment. Communications,
medical, maintenance, field repair, logistics, observation and staff kits
reserve real equipment without adding an independent battlefield effect.
No repair, air warfare or recruitment system is enabled by this catalogue.
