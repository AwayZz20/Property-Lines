# Property Lines for Open CAD Studio

Plugin for **Open CAD Studio `v2026.49` (API 46)** to create, sketch, edit, annotate, and schedule property boundaries using survey distances, quadrant bearings, and arcs.

## Features

- **Property Line (`PL_CREATE`)**: Chooser dialog to create property boundaries by **Distances & Bearings** (`PL_TABLE_MODE`), **Interactive Sketch** (`PL_SKETCH`), or **2-Corner Rectangle** (`PL_SKETCH_RECT`), supporting both **Quadrant DMS (`0°–90°`)** and **GONS (`0–400 gon`, 4 decimals)** angle units.
- **Sketch Mode (`PL_SKETCH`, `PL_SKETCH_RECT`)**: Live viewport preview showing segment distance and bearing/azimuth (`DMS` or `gon`), snapping/closing smoothly back to the start point or on `Enter`.
- **Edit Table (`PL_EDIT`)**: Opens any property boundary polyline in the survey table editor to modify bearings/azimuths, distances, or arc parameters while keeping XDATA synchronized (with live switching between DMS and GONS).
- **Tag Segments (`PL_TAG`)**: Annotates boundary edges on the outward side with rotated `MText` bearing/GONS + distance labels and optional perpendicular midpoint tick marks.
- **Area Label (`PL_AREA`)**: Computes parcel area in `m²` and places a customizable `MText` area annotation (`Área: ... m²`) with cursor preview or automatic centroid placement.
- **Data Table (`PL_TABLE`)**: Inserts a formatted **"Rumbos y Distancias"** CAD `Table` entity (`Estación | Distancia | Rumbo` or `Azimut (gon)`) with live placement preview and optional station vertex numbers (`1, 2, 3...`).
- **North Arrow Block (`PL_NORTH`)**: Creates and inserts a CAD North arrow block (`OCS_NORTH_ARROW`) with configurable scale, rotation (`degrees` or `gons`), and live viewport preview.
- **Import CSV (`PL_IMPORT`)**: Imports survey tables directly from `.csv` files (see [examples/](examples/)).
- **Persistent XDATA**: Survey definitions are stored in `OPENCAD_PROPERTY_LINES` XDATA on the polyline so drawings remain editable across save/reopen cycles.

## Installation

### Option 1: Open CAD Studio Plugin Manager (Recommended)

1. Open **Open CAD Studio** -> **Plugin Manager**.
2. Search for **Property Lines** in the **Plugins** list (or under **Add from GitHub**, enter `AwayZz20/Property-Lines` and click **Add repository**).
3. Select the latest compatible version (`v0.4.6+`) and click **Install**, then restart Open CAD Studio.

### Option 2: Manual Install (Windows x86_64)

1. Download `opencad.property_lines-windows-x86_64.dll` and `plugin.toml` (or `property-lines-v*-windows-manual.zip`) from the **Releases** page.
2. Place both files into `%APPDATA%\OpenCADStudio\plugins\opencad.property_lines\`.
3. Restart **Open CAD Studio** (`v2026.49` / API 46). The **Property Lines** tab will appear in the ribbon.

## CSV Format

Supports **Quadrant DMS** (`Distance,N/S,Bearing,E/W,Type,Radius,L/R`) and **GONS (0–400, 4 decimals)** (`Distance,Gons,Type,Radius,L/R`, see [examples/gons.csv](examples/gons.csv)):

```csv
Distance,N/S,Bearing,E/W,Type,Radius,L/R
20,N,90,E,Line,,
15,S,0,E,Line,,
20,S,90,W,Line,,
15,N,0,E,Line,,
```

```csv
Distance,Gons,Type,Radius,L/R
20,100.0000,Line,,
15,200.0000,Line,,
20,300.0000,Line,,
,,Close,,
```

- Distances and arc radii use drawing units.
- Bearings accept decimal degrees or degrees/minutes/seconds (`0`–`90`) with quadrants `N`/`S` and `E`/`W` (`+Y` = North, `+X` = East).
- GONS accept clockwise azimuths from true North (`0.0000`–`400.0000`; `0` = North, `100` = East, `200` = South, `300` = West).
- `Type` accepts `Line` or `Arc` (`L/R` sets left/right arc curvature; radius must exceed half the chord).
- Append `,,,,Close,,` (DMS) or `,,Close,,` (GONS) as the final row to close the polygon automatically.

## Build from Source

Requires Rust (`1.98.1`, see `rust-toolchain.toml`) and Windows MSVC build tools (Visual Studio 2022 + Windows SDK):

```powershell
cargo test --locked
cargo build --release --locked
```

Then copy `target\release\ocs_property_lines.dll` as `opencad.property_lines-windows-x86_64.dll`, alongside `plugin.toml`, into `%APPDATA%\OpenCADStudio\plugins\opencad.property_lines\`.

## License

Licensed under **GPL-3.0-only**. See [LICENSE](LICENSE).

## References

- [Open CAD Studio Plugin Template](https://github.com/HakanSeven12/OpenCADStudio/tree/v2026.49/docs/plugin-template-v2)
- [Open CAD Studio Plugin Architecture & API](https://github.com/HakanSeven12/OpenCADStudio/blob/v2026.49/docs/plugin-architecture.md)
- [API 46 Host Contract](https://github.com/HakanSeven12/OpenCADStudio/blob/v2026.49/crates/ocs_plugin_api/src/host.rs)
