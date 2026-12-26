# Project Echelon · Formation Designer V2 acceptance

Built on merged main `50d41ca9d2969321008203983fc0e268c0d528c1` in
`Formation-Designer-V2`. [Five-minute guide](../../formation-designer-v2.md) ·
[Establishments](../../formation-designer-v2-establishments.md) ·
[Exact commands](commands.md) · [Changed files](files.md) ·
[Measured work](headless.md) · [Rendered results](performance.md) ·
[Machine-readable checks](observations.json)

The source commit is `fb057b0`. The verifier accepted 61 native checks
across 12 new lessons, 22 regressions, 25 additional resolution and scale
runs, and two country zoom runs. The live lesson also ran via Cargo.

## Interface study

The [Paradox strategy guide](https://forumcontent.paradoxplaza.com/public/paradox/banners/HoI_IV_Strategy_Guide.pdf#page=15)
and the illustrated [division workflow](https://gamerempire.net/hearts-of-iron-4-divisions-guide/)
informed the path from a saved template through duplication, editing and review.
I checked slot editing and the support area against the
[division creation walkthrough](https://stratemgames.space/en/hearts-of-iron-iv/clusters/everything-about-divisions/complete-division-guide/division-basics/how-to-create-a-division)
and [designer overview](https://eip.gg/hoi4/guides/division-designer/).
The choices carried into Project Echelon are a compact library, visible columns,
a separate support lane, slot-specific choices and a live report. All tactical
marks are drawn with project primitives. No external artwork ships.

ECH retains a real command hierarchy. The Division may command single
Battalions directly. A Brigade can contain two Regiments. Expanded spans
require a funded staff establishment. A save creates a priced design,
without raising troops, reserving equipment or charging experience.

## Before and after

The first column uses the previous release's archived captures. The second
uses native V2 captures from the current checkout.

| Workflow | Previous | Current |
| --- | --- | --- |
| Top control and library | [Modal library](../production-formation-ux-v1-1/library.png) | [Docked library with historical version](library.png) |
| 25 light artillery Battalions | [Former five Regiments](../production-formation-ux-v1-1/guns.png) | [Five Brigades with expanded Division HQ](artillery.png) |
| Contextual choices | [Support](../production-formation-ux-v1-1/support.png) | [Role filter](roles.png) · [Mortar allocation](mortars.png) |
| Command structure | [Brigade](../production-formation-ux-v1-1/brigade.png) | [Nested Brigade](nested.png) · [Reinforced Regiment](reinforced.png) |
| Working on the map | [Old strip](../production-formation-ux-v1-1/strip.png) | [Live movement](march.png) · [Legacy proposal](legacy.png) |

![Designer with expanded headquarters and five funded Brigades](artillery.png)

## Rendered acceptance

The native driver starts at the real scenario browser. It reads the computed
bounds of enabled, visible controls, supplies Bevy cursor and input edges,
then waits for the player-facing guide to observe the result. It neither
advances the lesson directly nor moves the operating system pointer.
The harness uses the real renderer, client hit tests, clock and country
command path. This verifies application input routing. It does not exercise
the Windows mouse driver or physical monitors of each resolution.

At 1920 × 1080 and 100%, all twelve V2 lessons ran on the release executable.
At 1280 × 720, 1920 × 1080 and 2560 × 1440, both 100% and 125% were exercised
for artillery, the live map, support sizes, mortars and legacy conversion.
The additional matrix runs used the debug executable. See the
[compact artillery view](artillery-720-125.png), [compact march](live-720.png),
[1080p choices](choices-1080-125.png), [1440p replacements](replacements-1440.png)
and [1440p establishment sizes](costs-1440.png). The screenshots in the table
below link directly to the corresponding design or setup.

| Lesson key after `design-v2-` | Side | Stages | Observed result |
| --- | --- | ---: | --- |
| three | A | 9 | Three direct columns, 2,250 people including 200 in HQ. [Initial locks](staff.png) |
| five | A | 16 | Expanded HQ, five columns, 4,049 people |
| limit | A | 19 | [Five occupied support positions](limit.png), 2,044 people |
| roles | B | 7 | The Infantry column permits another Infantry Battalion and excludes armour |
| standalone | A | 13 | Three versions with 200, 250 then 300 HQ personnel |
| reinforce | A | 16 | Duplicate, funded fourth Battalion, 3,714 people |
| nested | A | 18 | Two Regiments of two, 3,680 people including 400 HQ staff |
| artillery | A | 22 | 25 light artillery Battalions, 300 guns, 15,764 people |
| mortars | A | 17 | Shared company, then dedicated platoons for three recipients, 2,846 people |
| size | B | 10 | Small medical Battalion, 1,316 people overall |
| live | A | 11 | Drag, roll up, resume, march, pause, restore and save the same 950-person Regiment |
| legacy | A | 4 | Review and save v2, 4,550 to 4,600 people with original v1 preserved |

The live run also verifies wheel capture on the title bar, a zoom and a
middle-button pan outside the window, selection of exposed terrain and exact
draft and player-order revision equality through those gestures. The visible
march receipt records 19/19 accepted. At compact scales the guide can overlap
the clock while explaining a design step. It moves away from required clock
controls and highlighted targets. The report and grid scroll independently.

The [recorded runs](observations.json) also exercise the ten earlier designer
lessons, the production/formation workflows, industrial support, a transfer,
a march, redeployment and both countries' overview transitions. Artillery
contributed six support with 18 ammunition remaining. Halt kept U1001 at
(0, 2) under manual control. Battle 1 opened at (1, 2).

## Authority, legacy and deterministic execution

Formatting passed across the workspace and 41 included files. The workspace
check, strict all-feature Clippy and release workspace build passed. Counts
below overlap where focused filters re-run existing tests. The first row's
195 ignored entries include opt-in suites, child workers, measurement tools
and historical fixture generators. The latter were left untouched.

| Check | Passed | Failed |
| --- | ---: | ---: |
| Standard workspace, all targets | 2,163 | 0 |
| App opt-in, including all 154 review starts | 36 | 0 |
| Release opt-in outside app | 140 | 0 |
| Macro and overview filters | 42 and 33 | 0 |
| Designer, combat and equipment replay group | 16 | 0 |
| Strategic redeployment and corridor checks | 14 and 1 | 0 |

Both binaries ran successfully. Mapgen printed usage and the app completed
the live lesson. The [verification script](verify.py) checks completion
markers, screen dimensions, command results and preserved authority.

- [Doctrine tests](../../../crates/ech_sim/tests/formation_designer_doctrine.rs)
  submit all 225 ordered role pairs per side, plus malformed creation,
  conversion, stale edits, duplication and capacity attacks. Structural tests
  cover direct specialists, repeated columns, nested limits, invalid ancestry,
  duplicate identities, library bounds and unsupported tags.
- [Accounting tests](../../../crates/ech_sim/src/formation_templates/accounting/tests.rs)
  reconcile ranks, production families and supply across HQs and recipients.
  They cover indivisible fixed pools, dedicated platoons, AT limits and towing.
  A shared company's presence count on several recipients is non-additive.
- [Replay tests](../../../crates/ech_sim/tests/formation_designer_replay.rs)
  retain historical save bytes and prices. The previous V21 library and its
  converted successor each matched 49 states across process boundaries.
  The latter runs active production. The older external samples stay local.
- Three 600-tick traces agree byte for byte with the preceding executable,
  with uncommanded, hold and capture-and-hold runs repeated twice. A 100-Division
  player checkpoint from that build resumed for 256 ticks to the same outcome
  and final authority digest. The new 20,000-unit fixtures intentionally carry
  different library contents. [Headless results](headless.md) separate the
  resulting digest change from physical work and within-version repeatability.

## Review ownership

The orchestration inventory advertised `gpt-6.3-astra` with High effort.
All four specialist launches explicitly requested those settings and succeeded.
No fallback was used. This is launch-level verification. Individual workers
had no independent backend model readout. The team agreed on stable slots,
support allocation and scope APIs, explicit conversion and test ownership
before parallel edits in separate detached worktrees at the same base.

- **A** implemented organisational validation, versioned storage and explicit
  conversion, then cross-reviewed accounting and support admission.
- **B** implemented establishments, equipment integration, scoped pricing,
  conservation tests and cost tables. Cross-review found the manual rebuild
  and library label issues fixed during integration.
- **C** implemented the movable grid, choices, icons, report, scrolling,
  editing and focused UI tests. The final manual path offers a choice of root
  and keeps the original template history.
- **D** implemented independent command and replay checks and the retained
  workload. Visual review covered 720p, 1080p and 1440p. Feedback led to
  clearer command labels, a scroll hint and padlocks only for unavailable
  staff capacity.
- **Lead** coordinated contracts, reviewed and integrated the changes, built
  the docked library, input and clock boundary, guide steps, native probes,
  production-compatible movement fixture, measurements and evidence.

## Scope and limits

Catalogue numbers are provisional. Regiment expansion applies outside
nested Brigades. A nested Brigade retains support centrally and delegates
distribution to its Regiments. The projected tow upgrade requires paid
transport for each recipient. Future systems are labeled in the catalogue.
No deployed roster conversion, recruitment, air combat, economy changes,
officer career progression or new map content is included. Local saves,
generated benchmark workers, raw screenshots and installed map packages
are excluded from Git. The application reported the pre-existing missing
optional overlay manifest and river overlay diagnostic during native runs.
