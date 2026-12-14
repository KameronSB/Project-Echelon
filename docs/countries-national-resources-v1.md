# Countries and National Resources V1

The sandbox runs on the checked-in Northern Italy V2 terrain. It starts paused
with 82 physical units on two tactical sides. All numbers below are prototype
test values. A country owns one set of reserves across all of its forces.

## Run the demonstration

From the repository root in PowerShell, use the existing launcher with isolated directories.

```powershell
$run = Join-Path $env:TEMP 'ech-countries-v1'
.\tools\launch_echelon.ps1 -Scenario countries -BuildDirectory "$run/build" -SaveDirectory "$run/saves" -PreferenceDirectory "$run/prefs"
```

| Opening resource | Country A | Country B | Unit |
| --- | ---: | ---: | --- |
| Raw manpower | 40 | 75 | Unassigned people available for 1:1 conversion |
| Regular reserve | 8 | 16 | Trained regulars available for delivery |
| NCO reserve | 1 | 3 | NCOs available for delivery |
| Officer reserve | 0 | 2 | Officers available for delivery |
| National supply | 24 | 60 | Whole abstract supply points |
| Civilian factories | 3 | 5 | Aggregate civilian capacity count |
| Military factories | 2 | 1 | Aggregate military capacity count |

1. Open **A: Country** in the top strip. With the simulation paused, convert
   one raw person into one officer. A now has 39 raw and one reserve officer.
   Its deployed roster still has 26,760 regulars, 2,632 NCOs and 658 officers.
   The 900 recorded losses came from the scenario's opening staffing deficits.
   Use the sandbox side switch to inspect B's 75 raw and two officers.
   Return to A. Both countries start with automatic conversion off.
2. Inspect A Battalion **1001** at `(-1, 0)` and **1002** at `(-2, 0)`.
   Both have staffing deficits. Battalion **1040** at `(-8, 6)` starts in
   a pocket. Resume and pause after one game hour (four ticks). The connected
   units can receive replacements and exhaust individual typed reserves.
   The pocket retains its staffing. The unit inspector shows the local
   connection and the supply already held by that unit.
3. Inspect the national reserve again. Country A's two sources have distributed
   its 24 points from one opening balance. Units still hold supplies and will
   spend them on later cycles. Factory counts stay at three and two.
4. Open the **HQ** list for A and assign Division **140** to Corps **102**.
   Its physical units retain their owners and the country's personnel totals
   stay the same while paused. To loan a single Battalion, select **1001**,
   choose **Create battle group** in Inspect, choose host Regiment **112**,
   name the group, preview and confirm. Inspect **1001** again to see its
   country alongside its new operational assignment. Selecting another unit changes the inspector.
   The sandbox side switch controls which national account receives commands.
5. In **Menu → Save Game**, save the paused session. Switch sides or advance
   time, then load the save. Check the saved country context, typed reserves,
   remaining national supply and local stocks. Resume to continue the next
   scheduled delivery.

## Author another country

Give the country a unique positive integer `id`, a display `name` (1–80 bytes)
and a `short_label` (1–16 bytes) in the template list. Register that ID in the
scenario's `countries` array with `faction`, the four personnel quantities,
`automatic_conversion`, `national_supply`, `civilian_factories` and
`military_factories`. The registry supports up to 256 countries. Multiple IDs
can use the same `SideA` or `SideB` value. Those side IDs still determine
combat allegiance and territorial control. [Country templates](../assets/countries/templates.json)
and [sandbox setup](../assets/scenarios/national-resources-v1.json).

The version-one setup has two feature switches. `personnel` enables staffing,
conversion and replacement delivery. A disabled setup requires empty pools
and automatic conversion off. `national_supply` enables finite backing and
requires an installed local supply configuration. An unbacked country's
stored points can remain idle. New scenario builders install the authored
units and local supply sources, then call `GameState::install_countries`.
Template and setup JSON are compiled into this demonstration. Rebuild after editing.

Use `unit_owners` pairs of `[unit ID, country ID]` for explicit assignments.
`side_defaults` pairs of `[side, country ID]` fill the rest of the initial
roster once. Every local source requires a `source_owners` pair of
`[source ID, country ID]`. Every unit and source must resolve to an owner
on its tactical side. Setup validates references, duplicate IDs, accounting
bounds and feature compatibility before it replaces a session's state.
The demonstration's A/B switch is a local sandbox control. Country
registration and national allocation are independent of that switch.

## Personnel and supply accounting

The national personnel ledger contains the remaining unassigned raw and typed
pools, initial head count, losses, conversion policy and rounding residuals.
Each physical unit keeps its own actual staffing, authorised staffing,
losses, replacement policy and fractional progress. Starting reserves are
additional to the starting roster. The demonstration's authored staffing
deficits count as historical losses under the existing personnel rules. For
each country, the opening total equals remaining reserves plus deployed
survivors plus recorded losses. The combined total must fit an unsigned
32-bit head count. Named commanders occupy already-counted officer slots.

Manual conversion moves whole people between raw and one typed category.
The host supplies the trusted country actor separately from the command.
Replacement delivery uses the unit's stable owner, current local connection,
per-unit rate and existing fair allocation. A newly created physical HQ starts
empty and draws from its country's normal replacement stream. Logical command
assignments and temporary battalion loans transfer no people.

In finite mode a source's throughput caps what it can deliver in a cycle.
Sources serve connected units of their own country. When funds are scarce,
the allocator shares the remaining national supply between sources according
to connected demand, capped by each source's throughput and actual requests.
The existing unit allocator then applies its demand weights, refill limits,
capacity and retained rounding remainders. The country pays for points actually
credited to unit stocks. Each country's remaining supply plus cumulative
deliveries equals its opening supply plus actual production. Unit consumption spends local stocks.
Territorial capture can disable a source and leaves its national account intact.
National-to-source transport is abstract.

Legacy scenarios retain their existing source throughput and local stocks.
Their faction-to-country mapping reproduces the original A/B ownership.
The existing V1–V5 save layouts remain in use. V6 reads and writes the original
two-account personnel layout and maps saved balances and residuals into the
country-keyed runtime ledger. All six legacy formats acquire zero national
supply and zero factory capacities. V7 stores explicit country identities,
unit and source owners, national balances, factory counts, supply mode and
personnel continuation. Loading restores current authority. The demo binds
template/setup bytes, local supply policy and terrain content to the save
and rejects a changed content fingerprint.

**Factory capacity.** The national resources demo retains inactive capacity.
New Northern Italy Free Play sessions enable [aggregate military supply
production](free-play-sustainability-v1.md). The authenticated country owns
the allocation and receives the output. No factory is a map unit. Civilian
capacity remains inactive.

## Verification on Windows

The release compatibility fixtures reproduced every pre-change authority digest
in 36 personnel samples and 18 supply samples. A historical 90,922-byte V6 save
restored and re-encoded byte-for-byte. The V7 tests resume a partially completed
supply cycle and retain a third country's personnel account when its Battalion
is on loan to another country on the same tactical side.

The native renderer probe converted ten raw people to officers, assigned Division
140 to Corps 102, switched the controlled country to B and saved and reloaded its
91,778-byte session. The probe verified full authority equality after reload.
The 1920×1080 and 1280×720 captures include the country dock and its controls.
These actions used the production handlers through framework input. Physical
mouse and keyboard acceptance remains open because the Windows capture and
accessibility attempts returned no usable window state.
