# Personnel, Commanders and Command-Assignment Usability v1

## Audit and safeguards

Implementation branch: `feat/personnel-command-usability-v1`, based on clean
`main` at `a171b22b4a45f2a0ae516b7977915230ac8b1cf6`. Root `AGENT.md`
redirects to `AGENTS.md`; there are no additional tracked nested instruction
files. No dependencies or pinned versions change: Bevy 0.20.0, minimum Rust
1.97.1, installed Rust/Cargo 1.98.0.

The existing running game and its build are preserved. Task builds, saves,
preferences, protected-file SHA256 inventory and raw evidence use
`%TEMP%/ech-personnel-command-v1/`. A detached checkout at `baseline/` retains
the exact base for reproducible baseline checks. The original E: drive has
approximately 175 MiB free; C: has approximately 155 GiB free. No map, GIS
package, existing executable or player save is regenerated or replaced.

The initial workspace check found existing battle-group UI code using Bevy's
deprecated `Button` type alias as a constructor. This is a baseline build
failure. A minimal repair will use the existing project-owned UI compatibility
boundary; no new UI framework is introduced. Baseline and final check results
are recorded below as they are executed.

## Existing-system mapping and implementation sequence

1. `ech_sim::Unit` currently stores a 100-point Strength proxy; the only existing
   personnel-bearing profiles are Infantry Battalion and Headquarters. There
   are no armour, artillery, equipment-inventory or training-provider templates.
   Add opt-in typed personnel authority, finite pools and conservation around
   those actual profiles, preserving supply stock and Organisation separately.
2. Existing simultaneous combat loss budgets supply casualties. Adapt that
   transaction and the shared attack/defence strength hooks. Deliver replacements
   at fixed 15-minute ticks using current cached supply connection, with bounded
   entitlement and deterministic fair scarcity allocation.
3. The flat OOB already contains logical organic Regiments, real HQ references,
   stable formation IDs and separate operational assignments. Reuse it for
   bounded named billets and validated assignment; never duplicate a subtree or
   invent a map token for a logical grouping.
4. Extend `apply_faction_command`, retained HUD/inspectors and the scenario
   catalogue. Normal sessions have explicit faction authority. Side switching
   is a labelled sandbox operation that clears client input and selections.
5. Add a separate **Personnel and Command Sandbox v1** using unchanged checked-in
   Northern Italy V2 content, then verify persistence, gameplay, layout and
   reproducible release-mode scale measurements.

## Compatibility policy and chosen defaults

Personnel is opt-in. Existing scenarios and save envelopes v1-v5 retain their
legacy Strength and finite existing state exactly; loading them neither refills
damaged units nor adds reserves or named people. New personnel/commander state
uses a v6 side binding, following existing supply and battle-group persistence.
New command variants are appended to preserve earlier enum discriminants.

The initial intended establishment is 800 regulars, 80 NCOs and 20 officers
(900 people) per infantry Battalion, and 40 regulars, eight NCOs and two officers
(50 people) per physical HQ. These are configurable game defaults, not historical
claims. Logical grouping nodes have no extra personnel. A named billet refers
to one officer already present in a real container, including when shown on a
logical formation.

Conversion is immediate, lossless and typed: one raw person becomes one regular,
NCO or officer. Delivery is separate: default 2% of authorised establishment per
game hour, accumulated over 15-minute ticks with bounded credit. Automatic
conversion serves only eligible capped delivery demand after trained reserves.
Supply-enabled delivery requires an actual friendly replacement connection;
local pocket stock is insufficient. Supply-off sessions explicitly choose their
eligibility policy without enabling supply.

Basic training, NCO schools, officer academies, instructors, school capacity,
training duration, experience, promotions, detailed wounds/retirement, commander
traits/skill bonuses, portrait art and a recruitment market are deferred.

## Verification record

Implementation and verification are in progress. This document does not yet
claim delivery, passing checks, graphical verification or measured performance.
