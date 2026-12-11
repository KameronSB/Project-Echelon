# Northern Italy — Free Play

Free Play starts paused. Choose Country A or Country B in the theatre browser. The Country panel also lets you switch control during play. Each side waits for your orders. You choose the frontlines, objectives and timing. For a timed game against an opponent, choose Defence of Piacenza.

Direct launch uses `cargo run -p ech_app -- --scenario=free-play`. Append
`--faction=b` to start as Country B. The selected country appears in the HUD
and its formations open in the Order of Battle. The browser's **Scenario
details** control shows the map, rules and saved scenario ID.
[V3 installation and source credits](northern-italy-v3-package.md)

## Starting forces

The upper-right counters follow the country selected in the Country panel.
Hover or keyboard-focus Manpower to see raw manpower and each trained reserve.
Deployed shows actual staffing, establishment and vacancies. The Supply counter
shows national points distributed between observed supply cycles. Both factory
counters open the country panel, where production capacity is listed as inactive.

Open **Independent Commands** to filter by echelon or assignment status, or
search by name. Select opens the inspector and Locate frames the command on the
map. Manage lists its eligible superiors. Mark several commands and use the
marked selection to reach the ordinary Create Corps or Form Army controls.
Closing the panel keeps unresolved commands on the strip. An explicit Keep
independent decision records intentional autonomy. Use Tab and Shift+Tab to move
between visible buttons, Enter or Space to activate, and Escape to leave a panel.

Each country fields three independent Infantry Divisions of nine battalions, one independent four-battalion Brigade and one independent three-battalion Regiment. Each of these five formations has one physical HQ. The 34 battalions and five HQs per side use the existing Northern Italy deployment, territorial split and administrative roster. Both sides start fully staffed. Named officers occupy existing officer slots.

Select independently commandable formations to create a Corps or an Army. Operational assignments and temporary battle groups draw on the same physical units. A newly created physical HQ draws staffing from its country's reserves through the ordinary replacement system.

## Starting resources

Both countries use the same provisional endowment so you can compare the same rules from either side. The trained pool covers three full battalion establishments, with another 4,000 raw personnel available for manual conversion. Each country's 30,850 deployed people are counted separately.

| Opening national balance | Per country |
| --- | ---: |
| Raw manpower | 4,000 |
| Trained regulars | 2,400 |
| Trained NCOs | 240 |
| Trained officers | 60 |
| National supply points | 32,000 |
| Civilian factories | 6 |
| Military factories | 4 |

Automatic personnel conversion starts off. The Civilian and Military counts record factory capacity. Production is unimplemented. Replacements spend the country's typed personnel, and each supply delivery spends its national stockpile. Edit these balances in the [Free Play country setup](../assets/scenarios/italy-free-play-v1.json). It binds Country A to side A and depot 1, and Country B to side B and depot 2. A rebuild picks up changes. Saves bind the country templates, opening setup bytes, supply policy and V3 environment.

## Supply endurance in game time

Each side has a depot with throughput of 288 supply points per hour and a weighted range of 40. The game checks supply every four 15-minute ticks. An idle, moving or engaged battalion requests 2, 4 or 8 points per hour respectively. An idle HQ uses 1 and an active HQ uses 2. Each physical unit consumes according to its own activity.

| Activity sustained by one side | Points/hour | Points/day | Days covered by 32,000 national points |
| --- | ---: | ---: | ---: |
| 34 idle battalions, 5 idle HQs | 73 | 1,752 | 18.26 |
| 34 moving battalions, 5 active HQs | 146 | 3,504 | 9.13 |
| 10 idle, 12 moving, 12 engaged battalions, 3 idle and 2 active HQs | 171 | 4,104 | 7.80 |
| 34 engaged battalions, 5 active HQs | 282 | 6,768 | 4.73 |

These estimates assume a connected starting roster and an active depot. All demand cases fit the depot's hourly cap. Local stocks start at a further 4,280 per side, with 120 per battalion and 40 per HQ. Local stock can sustain an isolated unit until it runs out. Terrain and river crossings affect the supply range. A captured or contested depot stops distributing. Only actual deliveries debit the national balance.

The V3 opening-roster test runs three game days with both sides idle. All 78 units stay in place, connected and fully supplied, and each national balance falls to 26,744. You can repeat the integration check against an installed V3 package with the following command.

```powershell
cargo test -p ech_sim free_play --lib -- --include-ignored --nocapture
```

## Verification

The 11 December 2026 Windows build passed workspace formatting, all-target
checking, Clippy with warnings denied and 1,619 workspace tests. A separate
run passed all 45 normally ignored tests. The focused Free Play run included
both tests requiring the installed V3 package. It
covered the three-day balance, country ownership after Corps and Army creation,
and a V7 save with an active battalion loan resuming through its expiry.

The native scenario browser opened Free Play as Country B, paused at tick zero,
with Side B's command tree visible. In a separate process, the game loaded a
Free Play save at tick 130 and matched uninterrupted simulation through tick
133. A Country B save written by the previous national-resources build also
matched its saved checkpoint and continuation. The Piacenza browser route
verified supply visibility, save/load and a fresh restart. These checks drove
the retained UI controls in the Windows renderer.
