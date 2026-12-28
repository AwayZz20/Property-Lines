# Property Lines for Open CAD Studio

Plugin for **Open CAD Studio `v2026.53` (API 108)** to create, sketch, adjust, offset, edit, annotate, schedule, and export property boundaries using survey distances, quadrant bearings, azimuths, gons, and arcs.

## Features

- **Property Line (`PL_CREATE`)**: Chooser dialog to create property boundaries by **Distances & Bearings** (`PL_TABLE_MODE`), **Interactive Sketch** (`PL_SKETCH`), or **2-Corner Rectangle** (`PL_SKETCH_RECT`), supporting **Quadrant DMS (`0°–90°`)**, **GONS (`0–400 gon`, 4 decimals)**, and **Azimuth Degrees (`0°–360°`)**.
- **Live 2D Preview & Typed Survey Table**: Interactive `TypedTable` with dropdown columns (`N/S`, `E/W`, `Line/Arc`, `R/L`), real-time 2D `Sketch` polygon preview, live Area / Perimeter / Closure Gap readout (`1:N`), and one-click **Bowditch Adjustment** directly inside the table dialog.
- **Sketch Mode (`PL_SKETCH`, `PL_SKETCH_RECT`)**: Live viewport preview showing segment distance and direction (`DMS`, `gon`, or `0°–360°`), mid-command `Ctrl+Z` vertex undo, Ortho/Polar tracking anchor (`drafting_base`), and smooth snap/close back to start or on `Enter`.
- **Edit Table (`PL_EDIT`) & Double-Click**: Double-click any property boundary polyline (or click **Edit Table**) to edit its survey table with automatic stale-XDATA detection after CAD grip/rotate/scale edits, live unit conversion, and optional automatic refresh of linked annotations.
- **Bowditch Closure Adjustment (`PL_ADJUST`)**: Applies Compass Rule adjustment to distribute traverse misclosure ($\Delta X, \Delta Y$) proportionally across all surveyed legs while preserving arc geometry.
- **Reverse Direction & Station 1 (`PL_REVERSE`, `PL_START_VERTEX`)**: Reverses traversal direction (CW ↔ CCW) preserving arc curvature and lets you pick which corner becomes Station `1`, with live preview.
- **Property Setbacks / Retranqueos (`PL_SETBACK`)**: Computes uniform or per-side inward setback polygons (supporting both straight and curved boundaries) with live buildable-area preview (`m²` & `%`) and optional buildable-area label on a dashed `Property Setback` layer.
- **Tag Segments (`PL_TAG`)**: Annotates boundary edges on the outward side with rotated `MText` direction + distance labels (including curve radius `R` on arcs), optional perpendicular midpoint tick marks, and optional corner station labels with configurable station prefix (`E1`, `St.1`, `P1`, etc.).
- **Multi-Unit Area & Perimeter Label (`PL_AREA`)**: Computes parcel area with guaranteed interior placement (Pole of Inaccessibility for concave L/U-shaped parcels), thousands grouping, selectable label language (`Area:` / `Área:`, etc.), primary + optional secondary units (`m²`, `ha`, `ft²`, `acres`, `tareas`, `v²`), optional perimeter line (`ml` / `m`), and linear length labeling on open boundaries.
- **Multi-Language Data Table & Stations (`PL_TABLE`)**: Inserts a formatted CAD `Table` in **English, Español, Português, Français, Deutsch, Italiano, or Türkçe** (auto-detected from Open CAD Studio's active language `OCS_LANGUAGE` or selectable in-dialog), with prefixed station cells & corner station labels (`E1, E2...` / `E1-E2` or `St.1, St.2...` / `St.1-St.2`), optional **coordinates (North/East)**, **Curve data (`R`, `Δ`, `C`)**, **bottom Perimeter & Area summary row**, and **Replace existing table**.
- **Refresh Linked Annotations (`PL_REFRESH`)**: Regenerates linked tags, area label, corner stations, and data table in one undo step using each parcel's saved formatting settings.
- **Proportional North Arrow & Dual North (`PL_NORTH`)**: Auto-scales proportionally to the selected or active property line, offers **3 symbol styles** (*Classic Survey*, *Compass Rose*, *Architectural Minimalist*), supports optional **Dual North (Project North + True North)** with angular offset arc and localized labels (`N.P.` / `N.R.` / `P.N.` / `T.N.`), rotation in `degrees` or `gons`, and live dialog + cursor preview.
- **Import / Export CSV & Closure Report (`PL_IMPORT`, `PL_EXPORT`)**: Imports `.csv` survey tables (see [examples/](examples/)) and exports `.csv` + multi-language technical `.txt` traverse closure reports ($\Delta X, \Delta Y$, closure gap, `1:N` precision, multi-unit area).
- **Native Integration**: Right-click context menu on Property Lines and read-only **"Property Line"** summary section in the native Properties palette (`OPENCAD_PROPERTY_LINES_META`) alongside backwards-compatible `OPENCAD_PROPERTY_LINES` XDATA.

## Installation

### Option 1: Open CAD Studio Plugin Manager (Recommended)

1. Open **Open CAD Studio** -> **Plugin Manager**.
2. Search for **Property Lines** in the **Plugins** list (or under **Add from GitHub**, enter `AwayZz20/Property-Lines` and click **Add repository**).
3. Select the latest compatible version (`v0.6.1+`) and click **Install**, then restart Open CAD Studio.

### Option 2: Manual Install (Windows x86_64)

1. Download `opencad.property_lines-windows-x86_64.dll` and `plugin.toml` (or `property-lines-v*-windows-manual.zip`) from the **Releases** page.
2. Place both files into `%APPDATA%\OpenCADStudio\plugins\opencad.property_lines\`.
3. Restart **Open CAD Studio** (`v2026.53` / API 108). The **Property Lines** tab will appear in the ribbon.

## CSV Format

Supports **Quadrant DMS** (`Distance,N/S,Bearing,E/W,Type,Radius,L/R`), **GONS (0–400, 4 decimals)** (`Distance,Gons,Type,Radius,L/R`, see [examples/gons.csv](examples/gons.csv)), and **Azimuth Degrees (0°–360°)** (`Distance,Azimuth (deg),Type,Radius,L/R`):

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

```csv
Distance,Azimuth (deg),Type,Radius,L/R
20,90° 00' 00",Line,,
15,180° 00' 00",Line,,
20,270° 00' 00",Line,,
,,Close,,
```

- Distances and arc radii use drawing units.
- Bearings accept decimal degrees or DMS (`0°`–`90°`) with quadrants `N`/`S` and `E`/`W` (`+Y` = North, `+X` = East).
- GONS accept clockwise azimuths from true North (`0.0000`–`400.0000`; `0` = North, `100` = East, `200` = South, `300` = West).
- Azimuth Degrees accept clockwise azimuths from true North (`0°`–`360°` DMS or decimal).
- `Type` accepts `Line` or `Arc` (`L/R` sets left/right arc curvature; radius must exceed half the chord).
- Append `,,,,Close,,` (DMS) or `,,Close,,` (GONS / Azimuth Degrees) as the final row to close the polygon automatically.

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

- [Open CAD Studio Plugin Template](https://github.com/HakanSeven12/OpenCADStudio/tree/v2026.53/docs/plugin-template-v2)
- [Open CAD Studio Plugin Architecture & API](https://github.com/HakanSeven12/OpenCADStudio/blob/v2026.53/docs/plugin-architecture.md)
- [API 108 Host Contract](https://github.com/HakanSeven12/OpenCADStudio/blob/v2026.53/crates/ocs_plugin_api/src/host.rs)
