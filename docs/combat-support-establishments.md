# Project Echelon · Combat Support V2 establishments

## Historical basis

The U.S. War Department’s [*Handbook on German Military Forces*, TM-E 30-451,
15 March 1945](https://www.ibiblio.org/hyperwar/USA/ref/TM/pdfs/TME30-451.PDF#page=2)
gives wartime intelligence estimates of German units. The tables are dated
1 March. Each link opens the relevant scan, labelled with its printed page. Project Echelon uses these
establishments for both countries. Actual field strengths varied. The game
maps privates to regulars and includes the officials listed in the officer
column in that personnel category.

| Game class | Comparable historical organisation | Table and page | Regulars | NCOs | Officers | Total |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Light anti-tank | Infantry Division, 1944 pattern | [Fig. 123, II–73](https://www.ibiblio.org/hyperwar/USA/ref/TM/pdfs/TME30-451.PDF#page=154) | 344 | 123 | 17 | 484 |
| Heavy anti-tank | Tiger-P anti-tank Battalion | [Fig. 127, II–76](https://www.ibiblio.org/hyperwar/USA/ref/TM/pdfs/TME30-451.PDF#page=157) | 632 | 260 | 23 | 915 |
| Light anti-air | Non-motorised light anti-aircraft Battalion | [Fig. 149, II–88](https://www.ibiblio.org/hyperwar/USA/ref/TM/pdfs/TME30-451.PDF#page=169) | 524 | 134 | 19 | 677 |
| Heavy anti-air | Non-motorised heavy anti-aircraft Battalion | [Fig. 150, II–89](https://www.ibiblio.org/hyperwar/USA/ref/TM/pdfs/TME30-451.PDF#page=170) | 391 | 104 | 16 | 511 |
| Combat engineers | Infantry Division, 1944 pattern | [Fig. 133, II–81](https://www.ibiblio.org/hyperwar/USA/ref/TM/pdfs/TME30-451.PDF#page=162) | 510 | 92 | 18 | 620 |

Light and heavy describe relative game roles. The lighter anti-tank example
combines 12 towed and 14 self-propelled weapons. Its historical anti-air
company contributes to the staffing total but grants no second capability.
The heavy example counts 45 main weapons. A note to figure 127 estimates
that reorganisation reduced its strength to about 700. The catalogue
uses the full table because it provides a rank breakdown.

The lighter anti-air example has more personnel than the heavy one. It
fields 36 single mounts, nine quadruple mounts and 12 larger guns. Each
mount counts once. The heavy class counts the 24 main guns and omits
auxiliary light guns. The engineer Battalion’s 12 equipment sets are a
balancing choice. They represent grouped tools used for crossing and
defensive preparation.

## Provisional game values

The [immutable catalogue](../crates/ech_sim/src/battalion.rs) defines the
following values. Each class occupies one ordinary Battalion slot. The
personnel totals above include the internal staff. Moving or lending a
Battalion transfers its existing identity, equipment losses and personnel.

| Class | Equipment | Capability at full readiness | Local attack / defence | Max organisation | Supply demand | Entry ticks on plains / hills / mountains | Deploy / recover ticks |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| Light anti-tank | 26 guns | 5 anti-tank | 4 / 6 | 85 | 150% | 6 / 10 / 18 | 3 / 3 |
| Heavy anti-tank | 45 guns | 9 anti-tank | 4 / 7 | 80 | 250% | 8 / 13 / 25 | 5 / 4 |
| Light anti-air | 57 guns | 60 air defence | 3 / 5 | 80 | 150% | 6 / 10 / 18 | 3 / 3 |
| Heavy anti-air | 24 guns | 100 air defence | 3 / 5 | 75 | 200% | 9 / 15 / 28 | 6 / 4 |
| Combat engineers | 12 sets | 100 engineering | 8 / 8 | 90 | 150% | 6 / 9 / 15 | 3 / 3 |

Supply percentages multiply the ordinary stationary, moving or engaged
rate. Equipment and staffing draw on separate accounts. Each point of
Strength lost in direct combat costs one hundredth of established equipment,
with fractions carried forward. Fifty points of total Strength loss leave
13 of 26 light anti-tank guns or 23 of 45 heavy guns. Replacing personnel
cannot replace those guns. No individual equipment pieces move on the map.

Anti-air Battalions can move, defend themselves, take losses and draw
supply. Their air-defence ratings are reserved for a future air system.
They never intercept aircraft, generate air attacks or suppress armour.

## Anti-tank combat

An active infantry or motorised infantry Battalion reporting to an effective
Regiment can bring its organic weapons to the fight. This allowance is
embedded in the infantry establishment. All participating Regiments together
can counter up to two attack points per side in a Combat Support V2 pulse.
Earlier rosters retain their original combat rules.

An active anti-tank Battalion can use its own weapons. A nearby one can
support manoeuvre troops under its current command if available. The
[allocator](../crates/ech_sim/src/state/combat_support.rs) considers only
the battle hex and six neighbours. The strongest eligible specialist wins
the single slot on each side. The lowest physical unit ID breaks a tie.
Recovery starts immediately, preventing a second duty at a simultaneous
battle. A specialist outside the direct fight adds no occupation, advance
or attack axis.

Only active light armour and armoured cars count towards the threat.
The reduction cannot exceed half their direct attack rounded down, after
staffing and supply and any applicable terrain and river penalties.
Against 20 points from light armour on open ground, full infantry support
can remove 2 points organically, 7 with light anti-tank or 10 with heavy
anti-tank. Adding infantry to that armoured force leaves the cap at 10.
Against infantry alone, the reduction is zero and no specialist duty is
spent. Shielded artillery, reserves and indirect fire add nothing to the cap.
