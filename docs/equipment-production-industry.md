# Project Echelon equipment industry V1

An equipment-enabled session starts with the existing national military
capacity. Northern Italy gives each country four military factories. All
four initially make supply. To start producing equipment, release one
or more supply factories, then assign the idle capacity to a line.
Creating an unstaffed line is also valid. Equipment output goes to the
same country's stockpile. Connected eligible units can draw from it in
the subsequent replacement phase of that tick.

## A quick check

With time paused, reduce supply to two and assign two factories to
infantry equipment. After four 15-minute ticks, the first shift makes
50 points of work and consumes two steel. One whole kit is complete.
Efficiency for the next shift is 26%. Watch the cumulative output when
a replacement immediately consumes the new stock.

On a fresh start, assign two factories to light artillery instead. In
four hours they spend 16 steel and produce 212 points. One gun is
complete, with 12 points toward the next. Change to infantry equipment.
The completed gun remains in the national accounts and the 12 points
are scrapped. The next shift starts at 25%. Switching a fully mature
line retains 50%.

## Provisional balance

The rates are gameplay values. Steel denotes abstract industrial inputs
in national stores. Its units do not represent historical tonnage. An
equipment country starts with 96 steel unless a scenario explicitly sets
a lower opening balance. Each midnight, **after** that day's last
production batch, the domestic allocation adds 96. Unused steel carries
forward. Four infantry factories can work continuously on the daily
allocation. Four light artillery factories need twice that amount.
There is no trade or factory construction. Civilian factories stay idle.
The [supply rules](free-play-sustainability-v1.md) retain their own
600 points per assigned factory-day. Steel, ammunition, personnel and
supply have distinct balances.

| Model family | Work per item | Steel per factory-hour |
| --- | ---: | ---: |
| Infantry equipment | 50 | 1 |
| Machine guns, communications, medical | 80 | 1 |
| Mortars, logistics, reconnaissance, observation | 100 | 1 |
| Maintenance, HQ, field repair | 120 | 1 |
| Engineering | 120 | 2 |
| Light AT, light AA, trucks | 150 | 2 |
| Light artillery | 200 | 2 |
| Heavy AT, heavy AA, armoured cars | 300 | 3 |
| Medium artillery | 400 | 3 |
| Heavy artillery, light tanks | 600 | 4 |
| Super-heavy artillery | 1,000 | 4 |

## Scheduling and accounting

A country may have at most 32 lines. Each has a stable country-qualified
serial. Closing one releases its factories and retires the serial. Any
attempt to overbook supply plus equipment is rejected without changing
either assignment. Priority 9 runs first, followed by 8 down to 0.
Equal priorities use the lowest serial first.

* Each hour the simulation settles actual assigned factory-ticks. Four
  factory-ticks buy one factory-hour of labour. Fractional labour remains
  on the line. A change in assignment settles the previous count to the
  current tick first. A factory borrowed for just one tick cannot supply a
  full factory-hour.
* Steel pays for as many whole factory-hours as possible, in priority
  order. Missing steel forfeits those unfunded hours. The shortage field
  reports the number of unfunded factory-hours in the last batch. Lower
  cost lines may still use the remaining steel.
* Each funded factory-hour earns work points equal to current efficiency,
  starting at 25. Whole items are credited when accumulated work reaches
  the cost. The line keeps the remainder. Each hour with any funded work
  increases efficiency by one percentage point, up to 100. Idle or fully
  stalled hours earn neither work nor efficiency.
* Changing model discards fractional labour and unfinished work. Efficiency
  halves, rounded down with a floor of 25%. A repeated selection of the
  current model has no effect. Closing discards unfinished work and gives
  no refund. Prior output and all steel debits survive both operations.

On load, the industry checks current commitments, retained labour, active
line identities and progress, funding, and the country set. Per family,
lifetime work equals completed quantity times cost plus active progress
plus scrapped work. Steel consumed equals the sum of funded hours times
each family's steel rate. Combined supply and equipment work must fit
the country's elapsed factory capacity. Integer accounting is shared by
both factions. Earlier supply-only saves remain supply-only.

## National production policy

Only a live host-granted national opponent reviews production. The
review runs at tick 1 and every 24 ticks thereafter. Its inputs are
cached own-country totals, steel, actual losses since the previous
review and commitments. It considers each of the 23 families once.
A deficit takes precedence over building a buffer. The target buffer
is 1% of authorised holdings rounded up, capped at 48, plus four
times the latest six-hour losses. Stockpile and estimated work already
committed through the next review reduce outstanding need. Among
affordable candidates the highest outstanding work wins, with catalogue
order breaking ties.

A review submits at most one ordinary country command. With four supply
factories it can first release one, then create or staff a line at the
next review. Three supply factories remain protected in the standard
opening. When all factories are committed, a model change requires
three days on the existing line and enough of its stock to cover
current missing items. Existing lines continue running between reviews.
Taking control stops future reviews while preserving commitments.
The retained review records the focus, observed quantities and attempted
decision for inspection. Future policies can read the same totals and
submit the same commands without gaining direct stockpile access.

## Focused verification

Run `cargo test -p ech_sim --lib production::equipment` from the workspace.
The tests exercise both country accounts, all 23 costs, mid-hour factory
changes, shortages and priority, switching, controller takeover and
invalid saved balances.
