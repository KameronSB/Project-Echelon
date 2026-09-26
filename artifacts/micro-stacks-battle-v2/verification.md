# Project Echelon verification record

Task: microhex stack counters and Battle Window V2. Baseline: commit
`1daf47ff0acace9253206665082138eec6e2876d`, clean working tree on entry.
No commit, dependency upgrade, terrain regeneration or simulation-rule change
was made. The recent clock and timing-capture implementation is unchanged.

## Implementation

- `crates/ech_app/src/units.rs`: replaces the permanent identity-label update
  with the pooled counter layer; retains unit geometry and hover identity.
- `crates/ech_app/src/units/micro_stacks.rs`: cached physical stack facts,
  engagement-revision invalidation, counter projection, overflow browsing and
  focused regression tests.
- `crates/ech_app/src/selection.rs`: filtered stack-tray browsing, current
  visibility/existence checks and shortcut capture.
- `crates/ech_app/src/combat.rs`: permitted battle facts, condition ratios,
  effective/organic labels, retained unavailable engagement identity and tests.
- `crates/ech_app/src/combat/inspector.rs`: structured retained battle widgets,
  terrain fallback, reserve sections, bars, paging and responsive placement.
- `crates/ech_app/src/ui_theme.rs`: opt-in battle-window keyboard focus and
  projected-widget pointer capture.
- `crates/ech_app/src/ui_theme_input_tests.rs`: shortcut-focus and release tests.
- `crates/ech_app/src/session.rs`: prevents battle-owned Escape from opening
  the return-to-menu confirmation.
- `crates/ech_app/src/battle_probe.rs`: dispatches the optional native probe.
- `crates/ech_app/src/battle_probe/performance.rs`: opt-in repeatable optimized
  renderer measurements, native captures and same-tick authority comparison.
- `docs/micro-stacks-battle-window-v2.md`: controls, semantics and limits.

## Checks

Exact Cargo commands used for focused and repository verification:

```powershell
cargo build -p ech_app --release
cargo check -p ech_app --all-targets
cargo test -p ech_app micro_stack -- --nocapture
cargo test -p ech_app selection::tests -- --nocapture
cargo test -p ech_app combat::inspector -- --nocapture
cargo test -p ech_app micro_stack_reserve_promotion -- --nocapture
cargo fmt --all
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
```

Final results: formatting, workspace check and Clippy with warnings denied
passed. The complete workspace suite passed **1,102 tests**: 445 app, 53 core,
1 mapgen and 603 simulation tests. The macro filter passed 13 tests; overview
passed 8. The focused reserve-promotion regression passed. All 29 directly
included Rust files passed the separate rustfmt check. Logs are in `checks/`.
PowerShell may label redirected native stderr as `NativeCommandError` in
these logs; results above use actual process exit codes and test summaries.
The suite includes the final same-click tray-opening guard, both input focus
fixes, scaled placement, single-line footer and crowded-counter placement
fixes. The final micro-stack filter passed 10 tests and inspector filter 9.

Include-loaded Rust files were also checked directly, using this discovery
and invocation (29 files):

```powershell
$includedRustFiles = @(rg -l 'include!\(' crates | ForEach-Object {
    $includingRustFile = $_
    [regex]::Matches((Get-Content -Raw -LiteralPath $includingRustFile), 'include!\("([^"]+)"\)') | ForEach-Object {
        Join-Path (Split-Path -Parent $includingRustFile) $_.Groups[1].Value
    }
})
rustfmt --edition 2024 --check $includedRustFiles
```

Intermediate iteration caught and corrected a test fixture exceeding HQ stack
capacity, a test ID using the wrong integer width, and an incomplete initial
shader warmup. The initial native measurements were discarded and replaced.

## Evidence and limits

See [measurements.md](measurements.md) for exact native build/launch commands,
before/after distributions, schedule-cost definitions and throughput. Native
renderer captures are separate from handler/headless tests. Both use the
unchanged simulation and existing command pathways.

Native capture QA found footer wrapping and a HUD overlap at increased scale.
The final layout reserves the top control band, reduces visible rows to fit
and uses single-line footer labels. A bounded placement search also keeps
the crowded-stacks browser out of the clock when its preferred slots are
covered. The final captures replace those earlier intermediate images.
Final native inspection covered the dense close view and battle window at
1920x1080 and 1366x768, plus 1366x768 at 25% larger configured UI scale.
The battle title, terrain banner, both side summaries and footer are visible
within the viewport; the larger UI uses two participant pages. The crowded
stacks control leaves the clock unobscured. These are rendered-frame checks,
not claims of successful live pointer interaction.

Live interaction was attempted using the bundled computer-use skill. The
test executable launched, but Windows screenshot capture failed twice with
`SetIsBorderRequired failed: No such interface supported (0x80004002)`.
Consequently, no successful live click/drag/scroll/keyboard gameplay check is
claimed. Input capture, stable row selection, same-click guards and paging
are covered by handler tests; layout is verified separately through the
native renderer captures. No test game process remained after cleanup.

The current model exposes infantry and HQ types only. Withdrawal counters
represent actual fallback movement; the UI adds no routing mechanism.
Observation permissions remain the existing faction-level policy. The
terrain banner uses real metadata with an original text/icon fallback; no
reference artwork was supplied.

Build products and the isolated baseline source under ignored `target/` are
not repository changes. [The complete changed-file manifest](changed-files.txt)
lists every changed source, document, capture, measurement and check log.
`git diff --check` also passed. No commit was created.
