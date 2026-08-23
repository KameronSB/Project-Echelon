# Architecture

Project Echelon uses a three-crate Cargo workspace with one-way dependency flow:

```text
ech_app -> ech_core
ech_mapgen -> ech_core
```

`ech_core` owns authoritative, engine-independent domain code and must not depend on Bevy.

`ech_app` owns Bevy presentation, platform integration, input, and rendering. The development-facing window title is isolated in its `product` module so later public-title selection does not require crate or API renames.

`ech_mapgen` owns offline map-generation tools. GIS dependencies and ingestion are deliberately deferred.

Bevy is pinned at the workspace level but enabled only by `ech_app`, with unused UI, audio, scene, and picking feature collections disabled.
