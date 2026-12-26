# Project Echelon · Formation Designer V2 establishments

The quote projects a fully staffed and equipped design. The **HQ** row
includes central support. Each **Battalion** row includes its distributed
shares. Add these rows once across the formation to recover the full bill.
The **support** and **column** views show where those same resources go.
A column includes all its subordinate groups.

Saving pins the design and its rule version. It spends nothing and changes
no deployed unit. A future recruitment transaction must resolve the owned
revision and fund people by rank, equipment by family and ammunition once.
Use the [production catalogue](equipment-establishments-v1.md) and the
revision's equipment breakdown by slot. Actual field holdings, readiness
and orders stay with the deployed force.

## Command costs

Every group requires one HQ kit and 50 supply points. An ordinary stationary
infantry Battalion uses 100 points. Personnel columns are separate counts.

| Command | Regulars | NCOs | Officers |
| --- | ---: | ---: | ---: |
| Division | 160 | 32 | 8 |
| Brigade | 80 | 16 | 4 |
| Regiment | 40 | 8 | 2 |
| All-artillery Regiment including gun support staff | 260 | 30 | 10 |

A standalone combat Battalion directly under the Division incurs just
its Battalion cost. Forming a Regiment adds the applicable HQ. Replacing
an ordinary Regiment with a direct Brigade adds 40 regulars, eight NCOs
and two officers. A Brigade that retains two Regiments pays for three HQs.

**Expanded HQ** uses one of five support slots. Only a full central staff
company unlocks five Division columns or a fourth Battalion in a Regiment.
A Regiment under a Brigade stays at two or three Battalions. A Brigade
can command up to six Battalions in total, with five recommended.

## Eligibility

Each command has five support slots and may select a given abstract
establishment once. A Division also spends a slot for each direct physical
combat engineer or reconnaissance Battalion. These use their normal
Battalion personnel, equipment and capabilities. Abstract support has no
separate map counter. Historical [V1 companies](formation-designer-support.md)
retain their original identities and bills.

| Command or organic role | Eligible abstract support |
| --- | --- |
| Division | Expanded HQ, radio, telephone, logistics, transport, maintenance, medical, military police |
| All Regiment and Brigade roles | Radio, telephone, logistics, transport, anti-air |
| Regiment outside a Brigade | Expanded HQ |
| Infantry and motorised infantry | Heavy machine guns, heavy mortars, anti-tank |
| Infantry, motorised infantry, artillery and reconnaissance | Artillery observers |
| Motorised infantry, armour, artillery, anti-tank, anti-air, engineers and reconnaissance | Maintenance and field repair |

Division support stays central. A Brigade with subordinate Regiments also
retains its own support centrally. Each Regiment can distribute to its own
direct organic Battalions. A Brigade with direct Battalions can do the same.
Loans and temporary battle groups receive no shares.

## Whole-company costs

These are provisional game values. The [catalogue](../crates/ech_sim/src/support_companies.rs)
defines each price. Telephone teams draw common communications equipment
for radio links. Ammunition remains a separate supply requirement.

| Support | Regulars / NCOs / officers | Production items | Supply |
| --- | --- | --- | ---: |
| Expanded HQ | 42 / 12 / 10 | 4 HQ kits | 10 |
| Radio signals | 64 / 12 / 4 | 16 radio sets | 10 |
| Telephone signals | 76 / 16 / 4 | 12 radio sets | 12 |
| Logistics | 94 / 14 / 4 | 12 supply kits | 15 |
| Transport | 106 / 18 / 4 | 36 trucks | 30 |
| Maintenance | 74 / 18 / 4 | 8 workshops | 15 |
| Field repair | 60 / 16 / 4 | 6 repair kits | 20 |
| Medical | 56 / 10 / 6 | 6 aid stations | 10 |
| Military police | 88 / 16 / 4 | 88 infantry kits | 15 |
| Heavy machine guns | 92 / 16 / 4 | 16 machine guns | 20 |
| Heavy mortars | 104 / 20 / 4 | 12 mortars | 25 |
| Anti-tank | 96 / 20 / 4 | 12 light AT guns | 25 |
| Anti-air | 112 / 20 / 4 | 12 light AA guns | 25 |
| Artillery observers | 48 / 10 / 6 | 8 observation kits | 10 |

- **HQ platoon or company** keeps the whole pool at the group HQ.
  A platoon costs one quarter of a company rounded up separately for each
  rank, equipment quantity and supply. A transport platoon needs 12 trucks.
- **HQ Battalion** costs three companies. This small abstract establishment
  is available to Division medical, police, logistics, transport and maintenance.
- **Shared platoon or company** divides a fixed pool. Each resource goes
  first in equal whole shares. Lowest stable Battalion IDs receive any
  remainder, so reordering a roster preserves every share.
- **Platoon per Bn** buys a complete platoon for every direct recipient.
  Adding one recipient to heavy mortar support adds 26 regulars, five NCOs,
  one officer, three mortars and seven supply points.

For three infantry Battalions, the standard Regiment needs **2,750 people**
and **27 mortars**. A shared heavy mortar company brings those totals to
**2,878 and 39**. Three dedicated platoons bring them to **2,846 and 36**.
Either choice uses one support slot.

## Reading the projections

- **Attack and defence** sum direct catalogue attack and protected defence.
  **Firepower** adds installed indirect capacity. Real missions still require
  ammunition, eligible duty, range and an available participation slot.
- **Specialists** show peak capability. Distributed AT shares use the
  existing readiness curve for infantry and motorised infantry. Each gun
  covers at most one point, with a two-point ceiling across the entire side.
  Central guns confer no organic allowance. Additional support never grants
  a second allowance to a deployed unit.
- **Movement** shows the slowest Battalion in plains, hills and mountains.
  Horse towing is included in base artillery costs. Dedicated transport
  platoons project motorised towing at 4 / 8 / 18 ticks. A three-Battalion
  light artillery Regiment starts at 6 / 10 / 18. Assigning one platoon per
  Battalion adds 81 regulars, 15 NCOs, three officers, 36 trucks and 24 supply
  points. Central and shared transport reserve cargo capacity only.
- **Future effects** include air defence, extra machine-gun and mortar fire,
  communications, medical care, policing, spotting and repairs. The equipment
  and people are priced now. Logistics consumes supply and creates no stock.
  All projections leave existing combat and movement rules unchanged.
