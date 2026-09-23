# Project Echelon — Northern Italy 250 km MVP map compiler

## Current runtime and legacy compiler scope

This document describes the legacy MVP compiler and its output/loader example.
The shipped Northern Italy scenario now loads the checked-in **ECHMAP02 V2**
package through `ech_core::imported_map::ImportedMap`; it does not run Python or
regenerate terrain at startup. See the [runtime asset contract](../../../assets/scenarios/northern_italy/README.md).

V2 retains 2,230 active microhexes but uses 16 radius-eight macro parents with
23..217 active children, including clipped parents. The older macro-multiplier
and approximately 165-parent descriptions below describe the legacy compiler,
not current V2 membership. The synthetic map's 61-cell partition is also a
separate layout.

Zoom-based Macro Unit Overview V1 is entirely in `ech_app`: it reads V2 stored
membership plus authoritative occupancy/effective formation membership and
renders cached, bounded faction summaries. It introduces no compiler output,
asset-format, terrain-classification or simulation changes. Terrain-only display
only hides territorial tint. Do not run the legacy generation commands below to
implement or verify overview UI; use the [overview checks and native capture probe](../../../docs/zoom-macro-unit-overview-v1.md).

## Legacy recommendation

Use **Python for the offline GIS compiler** and **Rust for the shipped game/runtime**.

Python never runs as part of the game. It turns large GIS sources into one compact
`northern_italy.echmap` file. The Rust game loads that file into a `Vec<HexCell>`.

## 1. Install

```powershell
py -m venv .venv
.venv\Scripts\activate
python -m pip install -r requirements_map_compiler.txt
```

## 2. Source files

The script accepts:

- Copernicus DEM as a GeoTIFF or GDAL VRT (`--dem`)
- CORINE Land Cover 2018 100 m GeoTIFF (`--clc`)
- Geofabrik OSM GeoPackage (`--osm-gpkg`)

All processing is offline after those files are downloaded.

If Copernicus DEM arrives as multiple tiles, make a VRT without copying the raster:

```powershell
gdalbuildvrt data\dem_northern_italy.vrt data\dem_tiles\*.tif
```

## 3. First test with no GIS data

This verifies the final global IDs, projection, micro/macro hierarchy and game loader:

```powershell
python build_northern_italy_mvp.py --out-dir generated\northern_italy
```

## 4. Real terrain build

```powershell
python build_northern_italy_mvp.py ^
  --dem data\dem_northern_italy.vrt ^
  --clc data\U2018_CLC2018_V2020_20u1.tif ^
  --osm-gpkg data\nord-ovest-latest-free.gpkg ^
  --out-dir generated\northern_italy
```

## 5. Output

- `northern_italy.echmap` — load this in the Rust game.
- `northern_italy_microhexes.csv` — inspect numeric cell values.
- `northern_italy_microhexes.geojson` — inspect micro hexes in QGIS.
- `northern_italy_macrohexes.geojson` — inspect macro hierarchy in QGIS.
- `northern_italy_metadata.json` — build and projection metadata.

The script uses a centre-in-region rule, giving about **2,230 active micro hexes**
for the chosen globally aligned 250 km square.

The default macro side is four times the micro side. A complete macro has
16 times the area of a micro cell. Because the regional boundary cuts through
macro cells, the generated map has roughly 140 full-macro equivalents and about
165 parent macro cells when partial edge parents are retained.

Use `--macro-multiplier 8` if you want a much coarser operational overview.
The global 4,952-column seam closes cleanly for multipliers 2, 4 and 8.

## Historical warning

The DEM is suitable as physical terrain. CORINE 2018 and current OSM are modern.
For a 1930s scenario, keep physical topography but later replace/correct roads,
railways, urbanisation, airfields and similar infrastructure with a scenario-era
overlay.
