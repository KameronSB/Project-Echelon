# Install the Northern Italy V3 map

Free Play and Defence of Piacenza both need the registered Northern Italy V3 map.
A clean clone needs one additional local installation. If you already play a V3
scenario in this checkout, run the verification commands below. Otherwise, use
your own previously acquired V3 package or build it from the frozen sources.

## Copy an existing package

From the new checkout, point the installer at a package you are entitled to use.
Replace the example path with your local source directory. Python's standard
library is sufficient.

```powershell
python tools/northern_italy_v3_package.py install "D:\Previous checkout\map-generation\output\northern-italy-v3"
python tools/northern_italy_v3_package.py verify
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
```

The installer stages ten runtime files and the original producer's two metadata
files, verifies the copy, and publishes it at `map-generation/output/northern-italy-v3`.
The frozen installation is 3,436,626 bytes. Repeating the command verifies an
existing installation. A mismatch reports the offending file and preserves both
directories. The Rust loader should report **2,230 cells, 16 parents and 247
canonical river edges**. The 66 optional unresolved sides and complete mandatory
Po path are part of the authored package. Restart an open browser after
installation to refresh its availability cache.

The installer checks the binary map, metadata, macro boundaries, membership,
catalogue, rules, population and settlement records, place anchors, river
sidecar and urban observations against their registered SHA-256 hashes.
`candidate-sources.json` carries the source, grid, environment and builder
provenance. `build_complete.json` carries the producer's checksums and full
export identity. The original full export hash is
`66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33`.
That digest also covers offline audit layers which gameplay does not load.
Existing V3 saves bind the same runtime bytes and the absence of the V2
`rivers.json`. [Registered file hashes](../map-generation/reports/v3-geographic-labels/source-audit.json)
and [geographic validation](northern-italy-v3-registration.md).

## Why the runtime data is installed locally

The canonical river file contains source reach identifiers, downstream
relationships and original HydroRIVERS attributes. HydroRIVERS v1 permits
commercial use. Its incorporated HydroSHEDS licence, Appendix A §§2.1.2–3,
conditions distribution to end users and distributors on protective agreements
and restricts standalone distribution. Permission to put this package in an
unrestricted Git checkout has not been established. RiverATLAS is a separately
published dataset with its own licence. The recorded input for this map is the
HydroRIVERS v1 global shapefile. [HydroRIVERS](https://www.hydrosheds.org/products/hydrorivers),
[licence and required attribution](https://data.hydrosheds.org/file/technical-documentation/HydroSHEDS_TechDoc_v1_4.pdf#page=24)
and [RiverATLAS](https://www.hydrosheds.org/products/hydroatlas).

River source credit belongs to Lehner and Grill (2013), with HydroSHEDS data
from WWF and contributors. Po naming evidence credits OpenStreetMap
contributors. The map uses USGS/NGA GMTED2010 elevation in the Christopher
Holmes NetCDF conversion, Copernicus C3S 2020 land cover, European Commission
JRC GHS-POP and GHS-BUILT-S R2023A, Wessel and Smith GSHHG 2.3.7 shorelines,
GeoNames settlements, and Natural Earth country masks. The frozen acquisition
records identify the products, notices, URLs and checksums by layer.
[Source inventory](../map-generation/README.md#selected-sources-and-references),
[GeoNames](https://www.geonames.org/export/) and
[OpenStreetMap attribution](https://www.openstreetmap.org/copyright).

## Rebuild without a previous V3 export

The recovery path uses the existing offline compiler. Work in a separate
checkout. It needs the 76 inputs recorded on 29 September 2026
(4,001,978,662 bytes), a repository-local raw store and 22 GB of free workspace
after source acquisition. The original environment used Python 3.10.7, NumPy
2.2.6, Rasterio 1.4.4, Fiona 1.10.1, Shapely 2.1.2 and pyproj 3.7.1.
[Frozen source receipts](../map-generation/reports/raw-data-inspection.json)
and [offline compiler](../map-generation/README.md#candidate-commands-and-contracts).

1. Use an archived licensed raw store with its receipts and frozen tile
   catalogue, or acquire the published products through the existing downloader.
   In a fresh clone with only the example store pointer and an empty raw
   directory, archive that pointer before first-time acquisition so the
   downloader can initialise its own store. For a populated store follow the
   documented relocation procedure. [Raw store setup](../map-generation/README.md#migrating-from-the-external-drive-version).
2. Run the checks below with the GIS environment active. For a populated store
   begin at `verify`. `verify-raw` compares actual file bytes with the frozen
   76-file inventory. GeoNames updates its downloads regularly. The required
   `cities500.zip` SHA-256 is
   `12ee80f3497790fab8b90102682313bf1e0a740fcbd5950d1463a617df093baa`.
   A changed file requires access to that archived revision. Availability of
   every historical revision at the current public URLs is unverified.

```powershell
python map-generation/download_raw_data.py plan
python map-generation/download_raw_data.py fetch
python map-generation/download_raw_data.py verify
python tools/northern_italy_v3_package.py verify-raw
```

3. Build the original observation layers, validate them, and write a local
   configuration for V3. Builder 0.2.0 records different build metadata than
   the original 0.1.0 observation producer. `rebuild-config` checks the input
   binary grid, terrain measurements, population, settlements, both river layers
   and source inventory against the frozen observations before pinning the new
   build's digest. The tracked scenario configuration keeps the original digest.
4. Reclassify to a separate directory. Install only after the resulting ten
   runtime files match the registered map byte for byte. The package retains
   the rebuild's own producer metadata, including its distinct full export
   digest. The final Rust validation exercises the same loader as the game.

```powershell
python map-generation/build_northern_italy_candidate.py build --resume
python map-generation/build_northern_italy_candidate.py validate
python tools/northern_italy_v3_package.py rebuild-config
python map-generation/build_northern_italy_candidate.py reclassify --variant v3 --config map-generation/northern-italy/v3-rebuild.local.json --output map-generation/output/northern-italy-v3-rebuilt
python tools/northern_italy_v3_package.py install map-generation/output/northern-italy-v3-rebuilt
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
```

For the original reviewed observation export at digest
`056ad57b4f31eb441351095c978bd107ace72a73113d61475f60b4b293295fb6`,
the existing V3 configuration already pins the correct input.
[V3 build and policy guide](northern-italy-v3.md#build-tune-and-explicitly-reload).
