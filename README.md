# Project Echelon

Project Echelon is the development name for a top-down 3D operational wargame written in Rust.

The public title is undecided. Current candidates are:

- Iron Echelon
- Echelon: Iron Front

These candidates are provisional and are not used in package names or technical interfaces.

## Workspace

- `ech_core`: engine-independent authoritative domain code.
- `ech_app`: the Bevy presentation application.
- `ech_mapgen`: offline map-generation tooling.

The initial scaffold intentionally contains no hex logic, GIS ingestion, combat systems, or final branding.

## Running Project Echelon

Install a stable Rust toolchain with Cargo, then run commands from the repository root (the directory containing this README and the root `Cargo.toml`). Cargo uses the workspace `Cargo.lock`; the first run may take longer while it downloads and compiles dependencies.

### Launch the application

```bash
cargo run -p ech_app
```

This builds and runs the Bevy presentation application. The current scaffold opens a basic window titled `Project Echelon` and continues running until you close the window or press `Ctrl+C` in the terminal.

### Run the map-generation placeholder

```bash
cargo run -p ech_mapgen
```

This builds and runs the offline map-generation command. GIS generation is not implemented yet, so the command prints a placeholder message and exits successfully.

### Verify the workspace

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

These commands, in order:

1. Check Rust formatting without changing files.
2. Type-check every workspace crate and target without running the applications.
3. Run Clippy across the workspace and fail on any warning.
4. Run all workspace tests, including the `ech_core` version-function test.
