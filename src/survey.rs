//! Survey-table parsing and planar boundary geometry.
//! Bearings are measured from true north toward east or west.

#[derive(Debug, Clone)]
pub struct Vertex {
    pub x: f64,
    pub y: f64,
    /// DXF bulge for the segment that starts at this vertex.
    pub bulge: f64,
}

#[derive(Debug, Clone)]
pub struct Boundary {
    pub vertices: Vec<Vertex>,
    pub closed: bool,
    pub closure_gap: f64,
    pub area: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BearingFormat {
    /// Spaced quadrant bearing with zero-padded minutes/seconds (e.g. `S 90° 00' 00" E`).
    Spaced,
    /// Compact quadrant bearing for schedules/tables (e.g. `S68°49'18"E`).
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AngleUnit {
    /// Quadrant bearings in degrees, minutes, and seconds (`0°–90°`, `N/S ... E/W`).
    #[default]
    DmsBearings,
    /// Full-circle clockwise azimuth in gradians / gons (`0.0000–400.0000 gon`, `0` = North, `100` = East).
    Gons,
}

impl AngleUnit {
    pub fn choice_index(self) -> usize {
        match self {
            Self::DmsBearings => 0,
            Self::Gons => 1,
        }
    }

    pub fn from_choice_index(index: usize) -> Self {
        match index {
            1 => Self::Gons,
            _ => Self::DmsBearings,
        }
    }

    pub fn dialog_options() -> Vec<String> {
        vec![
            "Quadrant DMS (0°–90°, N/S E/W)".to_string(),
            "GONS (0–400 gon, 4 decimals)".to_string(),
        ]
    }
}

/// Converts a planar vector `(dx, dy)` (`+Y` = North `0`, `+X` = East `100`) to azimuth in gons `[0, 400)`.
pub fn azimuth_gons_from_delta(dx: f64, dy: f64) -> f64 {
    let az_rad = dx.atan2(dy).rem_euclid(std::f64::consts::TAU);
    az_rad * (400.0 / std::f64::consts::TAU)
}

/// Formats a planar vector `(dx, dy)` as a full-circle azimuth in gons (`0–400`) with 4 decimals.
pub fn format_azimuth_gons(dx: f64, dy: f64, format: BearingFormat) -> String {
    let gons = azimuth_gons_from_delta(dx, dy);
    let ten_thousandths = (gons * 10_000.0).round() as u64 % 4_000_000;
    let whole = ten_thousandths / 10_000;
    let frac = ten_thousandths % 10_000;
    match format {
        BearingFormat::Spaced => format!("{whole}.{frac:04} gon"),
        BearingFormat::Compact => format!("{whole}.{frac:04}g"),
    }
}

/// Formats a planar vector `(dx, dy)` in the requested [`AngleUnit`] and [`BearingFormat`].
pub fn format_direction(dx: f64, dy: f64, unit: AngleUnit, format: BearingFormat) -> String {
    match unit {
        AngleUnit::DmsBearings => format_quadrant_bearing(dx, dy, format),
        AngleUnit::Gons => format_azimuth_gons(dx, dy, format),
    }
}

/// Formats a planar vector `(dx, dy)` as a quadrant bearing in DMS.
pub fn format_quadrant_bearing(dx: f64, dy: f64, format: BearingFormat) -> String {
    let ns = if dy < 0.0 { 'S' } else { 'N' };
    let ew = if dx < 0.0 { 'W' } else { 'E' };
    let angle = dx.abs().atan2(dy.abs()).to_degrees();
    let total_sec = (angle * 3600.0).round() as u64;
    let deg = total_sec / 3600;
    let min = (total_sec % 3600) / 60;
    let sec = total_sec % 60;
    match format {
        BearingFormat::Spaced => format!("{ns} {deg}° {min:02}' {sec:02}\" {ew}"),
        BearingFormat::Compact => format!("{ns}{deg}°{min:02}'{sec:02}\"{ew}"),
    }
}

/// Builds a `Boundary` relative to `points[0]` from planar 3D vertices and bulges.
pub fn boundary_from_points(points: &[[f64; 3]], bulges: &[f64], closed: bool) -> Boundary {
    if points.is_empty() {
        return Boundary {
            vertices: Vec::new(),
            closed: false,
            closure_gap: 0.0,
            area: None,
        };
    }
    let origin = points[0];
    let vertices: Vec<Vertex> = points
        .iter()
        .enumerate()
        .map(|(i, p)| Vertex {
            x: p[0] - origin[0],
            y: p[1] - origin[1],
            bulge: bulges.get(i).copied().unwrap_or(0.0),
        })
        .collect();
    let closure_gap = if closed {
        0.0
    } else {
        vertices.last().map(|last| last.x.hypot(last.y)).unwrap_or(0.0)
    };
    let area = if closed && vertices.len() >= 3 {
        Some(signed_area(&vertices).abs())
    } else {
        None
    };
    Boundary {
        vertices,
        closed,
        closure_gap,
        area,
    }
}

enum Row {
    Segment {
        distance: f64,
        dx: f64,
        dy: f64,
        bulge: f64,
    },
    Close,
}

fn is_gons_header(col1: &str) -> bool {
    matches!(
        col1,
        "gon" | "gons" | "azimuth" | "azimuth (gon)" | "azimut" | "acimut" | "gradians"
    )
}

/// Returns `true` when the CSV header uses full-circle GONS azimuth (`Distance,Gons,...`).
pub fn csv_uses_gons(contents: &str) -> bool {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(contents.as_bytes());
    let Ok(headers) = reader.headers() else {
        return false;
    };
    let col0 = headers
        .get(0)
        .unwrap_or("")
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase();
    let col1 = headers.get(1).unwrap_or("").trim().to_ascii_lowercase();
    col0 == "distance" && is_gons_header(&col1)
}

pub fn from_csv(contents: &str) -> Result<Boundary, String> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(contents.as_bytes());
    let headers = reader.headers().map_err(|e| e.to_string())?;
    let col0 = headers
        .get(0)
        .unwrap_or("")
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase();
    let col1 = headers.get(1).unwrap_or("").trim().to_ascii_lowercase();
    let gons_mode = col0 == "distance" && is_gons_header(&col1);

    if gons_mode {
        let expected_tail = ["type", "radius", "l/r"];
        for (offset, name) in expected_tail.iter().enumerate() {
            let column = offset + 2;
            let actual = headers.get(column).unwrap_or("").to_ascii_lowercase();
            if actual != *name {
                return Err(format!(
                    "Column {}: expected '{}', found '{}'.",
                    column + 1,
                    name,
                    actual
                ));
            }
        }
    } else {
        let expected = ["distance", "n/s", "bearing", "e/w", "type", "radius", "l/r"];
        for (column, name) in expected.iter().enumerate() {
            let actual = headers
                .get(column)
                .unwrap_or("")
                .trim_start_matches('\u{feff}')
                .to_ascii_lowercase();
            if actual != *name {
                return Err(format!(
                    "Column {}: expected '{}', found '{}'.",
                    column + 1,
                    name,
                    actual
                ));
            }
        }
    }

    let mut rows = Vec::new();
    for (index, result) in reader.records().enumerate() {
        let record = result.map_err(|e| format!("Row {}: {e}", index + 2))?;
        if record.iter().all(|field| field.trim().is_empty()) {
            continue;
        }
        let field = |n: usize| record.get(n).unwrap_or("").trim();
        let (type_col, radius_col, lr_col) = if gons_mode {
            (2usize, 3usize, 4usize)
        } else {
            (4usize, 5usize, 6usize)
        };
        let kind_primary = field(type_col).to_uppercase();
        let kind_close_alt = if gons_mode {
            field(4).to_uppercase()
        } else {
            String::new()
        };
        if kind_primary == "CLOSE"
            || kind_primary == "CERRAR"
            || (gons_mode && (kind_close_alt == "CLOSE" || kind_close_alt == "CERRAR"))
        {
            rows.push(Row::Close);
            continue;
        }
        let kind = kind_primary;
        if kind != "LINE" && kind != "LINEA" && kind != "LÍNEA"
            && kind != "ARC" && kind != "ARCO" && !kind.is_empty()
        {
            return Err(format!(
                "Row {}: unknown type '{}'.",
                index + 2,
                field(type_col)
            ));
        }

        let distance = parse_positive(field(0), "distance", index + 2)?;
        let (dx, dy) = if gons_mode {
            let gons = parse_gon(field(1)).map_err(|msg| format!("Row {}: {msg}", index + 2))?;
            let radians = gons * (std::f64::consts::TAU / 400.0);
            (distance * radians.sin(), distance * radians.cos())
        } else if field(1).is_empty()
            && field(3).is_empty()
            && looks_like_gons_value(field(2))
        {
            let gons = parse_gon(field(2)).map_err(|msg| format!("Row {}: {msg}", index + 2))?;
            let radians = gons * (std::f64::consts::TAU / 400.0);
            (distance * radians.sin(), distance * radians.cos())
        } else {
            let degrees =
                parse_bearing(field(2)).map_err(|msg| format!("Row {}: {msg}", index + 2))?;
            let ns = match field(1).to_ascii_uppercase().as_str() {
                "N" => 1.0,
                "S" => -1.0,
                _ => return Err(format!("Row {}: N/S must be N or S.", index + 2)),
            };
            let ew = match field(3).to_ascii_uppercase().as_str() {
                "E" => 1.0,
                "W" | "O" => -1.0,
                _ => return Err(format!("Row {}: E/W must be E or W.", index + 2)),
            };
            let radians = degrees.to_radians();
            (ew * distance * radians.sin(), ns * distance * radians.cos())
        };
        let bulge = if kind == "ARC" || kind == "ARCO" {
            let radius = parse_positive(field(radius_col), "radius", index + 2)?;
            if radius <= distance / 2.0 {
                return Err(format!(
                    "Row {}: the radius must be greater than half the chord length.",
                    index + 2
                ));
            }
            let theta = 2.0 * (distance / (2.0 * radius)).asin();
            let sign = match field(lr_col).to_ascii_uppercase().as_str() {
                "R" | "D" => 1.0,
                "L" | "I" => -1.0,
                _ => return Err(format!("Row {}: L/R must be L or R.", index + 2)),
            };
            sign * (theta / 4.0).tan()
        } else {
            0.0
        };
        rows.push(Row::Segment {
            distance,
            dx,
            dy,
            bulge,
        });
    }
    if rows.is_empty() {
        return Err("The table contains no segments.".to_string());
    }

    let mut vertices = vec![Vertex {
        x: 0.0,
        y: 0.0,
        bulge: 0.0,
    }];
    let mut request_close = false;
    for (index, row) in rows.iter().enumerate() {
        match row {
            Row::Close => {
                if index != rows.len() - 1 || request_close {
                    return Err("The Close row must be the last row.".to_string());
                }
                request_close = true;
            }
            Row::Segment {
                distance,
                dx,
                dy,
                bulge,
            } => {
                let current = vertices.last_mut().expect("start vertex exists");
                current.bulge = *bulge;
                let x = current.x + dx;
                let y = current.y + dy;
                if !x.is_finite() || !y.is_finite() || *distance > 1.0e12 {
                    return Err("Coordinates are outside the supported range.".to_string());
                }
                vertices.push(Vertex { x, y, bulge: 0.0 });
            }
        }
    }
    if vertices.len() < 2 {
        return Err("The table contains no segments.".to_string());
    }

    let end = vertices.last().expect("end vertex exists");
    let gap = end.x.hypot(end.y);
    let total: f64 = rows
        .iter()
        .map(|row| match row {
            Row::Segment { distance, .. } => *distance,
            Row::Close => 0.0,
        })
        .sum();
    // 4-decimal GONS has max angle rounding 0.00005 gon (~7.85e-7 rad), so by
    // the triangle inequality a closed polygon's round-trip gap is <= ~1e-6 * total.
    let tolerance = 2.0e-6 * total.max(1.0);
    let naturally_closed = gap <= tolerance;
    let closed = request_close || naturally_closed;
    if naturally_closed {
        // The final vertex repeats the first. The bulge of the preceding
        // vertex still describes the final surveyed segment.
        vertices.pop();
    }
    if closed && vertices.len() < 3 {
        return Err("A closed property line requires at least three vertices.".to_string());
    }
    let area = if closed {
        Some(signed_area(&vertices).abs())
    } else {
        None
    };
    Ok(Boundary {
        vertices,
        closed,
        closure_gap: gap,
        area,
    })
}

fn parse_positive(value: &str, name: &str, row: usize) -> Result<f64, String> {
    let parsed: f64 = value
        .parse()
        .map_err(|_| format!("Row {row}: {name} must be a decimal number."))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("Row {row}: {name} must be greater than zero."));
    }
    Ok(parsed)
}

fn looks_like_gons_value(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.ends_with("gon")
        || lower.ends_with("gons")
        || lower.ends_with("grad")
        || lower.ends_with("grads")
        || lower.ends_with('g')
        || value.trim().ends_with('ᵍ')
}

/// Parses an azimuth angle in gradians / gons (`0–400`).
pub fn parse_gon(value: &str) -> Result<f64, String> {
    let mut trimmed = value.trim();
    if let Some(stripped) = trimmed.strip_suffix('ᵍ') {
        trimmed = stripped.trim();
    } else {
        let lower = trimmed.to_ascii_lowercase();
        for suffix in ["gradians", "grads", "grad", "gons", "gon", "g"] {
            if lower.ends_with(suffix) {
                trimmed = trimmed[..trimmed.len() - suffix.len()].trim();
                break;
            }
        }
    }
    let gons: f64 = trimmed
        .parse()
        .map_err(|_| "Angle in GONS must be a decimal number between 0 and 400.".to_string())?;
    if !gons.is_finite() || !(0.0..=400.0 + 1.0e-10).contains(&gons) {
        return Err("Angle in GONS must be between 0 and 400.".to_string());
    }
    Ok(gons.min(400.0))
}

pub fn parse_bearing(value: &str) -> Result<f64, String> {
    let cleaned: String = value
        .chars()
        .map(|c| match c {
            '°' | 'º' | '\'' | '"' | ':' | '′' | '″' => ' ',
            other => other,
        })
        .collect();
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err("Invalid bearing; use DMS or decimal degrees.".to_string());
    }
    let mut values = Vec::new();
    for part in parts {
        let number: f64 = part
            .parse()
            .map_err(|_| "The bearing must contain numeric degrees, minutes, and seconds.")?;
        if !number.is_finite() {
            return Err("The bearing must be finite.".to_string());
        }
        values.push(number);
    }
    let degrees = values[0];
    let minutes = *values.get(1).unwrap_or(&0.0);
    let seconds = *values.get(2).unwrap_or(&0.0);
    if !(0.0..60.0).contains(&minutes) || !(0.0..60.0).contains(&seconds)
        || degrees < 0.0
    {
        return Err("Minutes and seconds must be between 0 and 60.".to_string());
    }
    let bearing = degrees + minutes / 60.0 + seconds / 3600.0;
    if bearing > 90.0 + 1.0e-10 {
        return Err("A quadrant bearing must be between 0 and 90 degrees.".to_string());
    }
    Ok(bearing.min(90.0))
}

pub fn signed_area(vertices: &[Vertex]) -> f64 {
    let mut twice_area = 0.0;
    let mut arc_area = 0.0;
    for i in 0..vertices.len() {
        let a = &vertices[i];
        let b = &vertices[(i + 1) % vertices.len()];
        twice_area += a.x * b.y - b.x * a.y;
        if a.bulge.abs() > 1.0e-12 {
            let chord = (b.x - a.x).hypot(b.y - a.y);
            if chord > 1.0e-12 {
                let theta = 4.0 * a.bulge.atan();
                let sin_half = (theta / 2.0).sin().abs();
                if sin_half > 1.0e-12 {
                    let radius = chord / (2.0 * sin_half);
                    arc_area += radius * radius * (theta - theta.sin()) / 2.0;
                }
            }
        }
    }
    twice_area / 2.0 + arc_area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_from_quadrant_bearings() {
        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20,N,90,E,Line,,\n\
                   15,S,0,E,Line,,\n\
                   20,S,90,W,Line,,\n\
                   15,N,0,E,Line,,\n";
        let shape = from_csv(csv).unwrap();
        assert!(shape.closed);
        assert_eq!(shape.vertices.len(), 4);
        assert!((shape.area.unwrap() - 300.0).abs() < 1.0e-8);
    }

    #[test]
    fn closing_row_adds_last_side() {
        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20,N,90,E,Line,,\n\
                   15,S,0,E,Line,,\n\
                   20,S,90,W,Line,,\n\
                   ,,,,Close,,\n";
        let shape = from_csv(csv).unwrap();
        assert!(shape.closed);
        assert!((shape.closure_gap - 15.0).abs() < 1.0e-8);
        assert!((shape.area.unwrap() - 300.0).abs() < 1.0e-8);
    }

    #[test]
    fn arc_radius_and_side() {
        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   10,N,90,E,Arc,10,L\n\
                   10,S,90,W,Line,,\n\
                   1,N,0,E,Line,,\n";
        // A superfluous final side leaves an open loop; the arc still
        // generates a negative bulge for a left-of-chord curve.
        let shape = from_csv(csv).unwrap();
        assert!(!shape.closed);
        assert!(shape.vertices[0].bulge < 0.0);

        let invalid = csv.replace("Arc,10,L", "Arc,5,L");
        assert!(from_csv(&invalid).is_err());
    }

    #[test]
    fn dms_bearing() {
        assert!((parse_bearing("82° 30' 00\"").unwrap() - 82.5).abs() < 1.0e-10);
        assert!(parse_bearing("91°").is_err());
    }

    #[test]
    fn utf8_spanish_types_bom_and_optional_fields() {
        let csv = "\u{feff}Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20,N,90,E,Línea,,\n\
                   15,S,0,E,línea,,\n\
                   20,S,90,O,,,\n\
                   ,,,,Cerrar,,\n";
        let shape = from_csv(csv).unwrap();
        assert!(shape.closed);
        assert_eq!(shape.vertices.len(), 4);
        assert!((shape.area.unwrap() - 300.0).abs() < 1.0e-8);
    }

    #[test]
    fn tiny_bulge_signed_area_never_nan() {
        let vertices = vec![
            Vertex { x: 0.0, y: 0.0, bulge: 1.0e-20 },
            Vertex { x: 10.0, y: 0.0, bulge: 0.0 },
            Vertex { x: 10.0, y: 10.0, bulge: 0.0 },
            Vertex { x: 0.0, y: 10.0, bulge: 0.0 },
        ];
        let area = signed_area(&vertices);
        assert!(area.is_finite());
        assert!((area - 100.0).abs() < 1.0e-8);
    }

    #[test]
    fn gons_formatting_parsing_and_csv_roundtrip() {
        assert!((parse_gon("0").unwrap() - 0.0).abs() < 1.0e-12);
        assert!((parse_gon("125.4321 gon").unwrap() - 125.4321).abs() < 1.0e-12);
        assert!((parse_gon("400g").unwrap() - 400.0).abs() < 1.0e-12);
        assert!(parse_gon("-0.0001").is_err());
        assert!(parse_gon("400.0001").is_err());

        assert_eq!(
            format_azimuth_gons(0.0, 10.0, BearingFormat::Spaced),
            "0.0000 gon"
        );
        assert_eq!(
            format_azimuth_gons(10.0, 0.0, BearingFormat::Spaced),
            "100.0000 gon"
        );
        assert_eq!(
            format_azimuth_gons(0.0, -10.0, BearingFormat::Compact),
            "200.0000g"
        );
        assert_eq!(
            format_azimuth_gons(-10.0, 0.0, BearingFormat::Spaced),
            "300.0000 gon"
        );
        // 45° = 50.0000 gon
        assert_eq!(
            format_azimuth_gons(10.0, 10.0, BearingFormat::Spaced),
            "50.0000 gon"
        );

        let csv = "Distance,Gons,Type,Radius,L/R\n\
                   20,100.0000,Line,,\n\
                   15,200.0000,Line,,\n\
                   20,300.0000,Line,,\n\
                   ,,Close,,\n";
        assert!(csv_uses_gons(csv));
        let shape = from_csv(csv).unwrap();
        assert!(shape.closed);
        assert_eq!(shape.vertices.len(), 4);
        assert!((shape.area.unwrap() - 300.0).abs() < 1.0e-8);
    }

    #[test]
    fn parse_gon_is_case_insensitive_and_compact_dms_is_zero_padded() {
        assert!((parse_gon("100 Gon").unwrap() - 100.0).abs() < 1.0e-12);
        assert!((parse_gon("200 GRAD").unwrap() - 200.0).abs() < 1.0e-12);
        assert!((parse_gon("50.5 Gradians").unwrap() - 50.5).abs() < 1.0e-12);
        assert!((parse_gon("75.1234ᵍ").unwrap() - 75.1234).abs() < 1.0e-12);

        assert_eq!(
            format_quadrant_bearing(10.0, 0.0, BearingFormat::Compact),
            "N90°00'00\"E"
        );
        let rad = (5.0 / 60.0 + 3.0 / 3600.0_f64).to_radians();
        assert_eq!(
            format_quadrant_bearing(rad.sin(), rad.cos(), BearingFormat::Compact),
            "N0°05'03\"E"
        );
    }

    #[test]
    fn non_axis_aligned_4dec_gons_triangle_stays_closed() {
        // Exact triangle (0,0) -> (10,0) -> (3,7) -> (0,0) rounded to 4-decimal GONS.
        let d2 = (-7.0_f64).hypot(7.0);
        let d3 = (-3.0_f64).hypot(-7.0);
        let az3 = (azimuth_gons_from_delta(-3.0, -7.0) * 10_000.0).round() / 10_000.0;
        let csv = format!(
            "Distance,Gons,Type,Radius,L/R\n\
             10.000000000000,100.0000,Line,,R\n\
             {d2:.12},350.0000,Line,,R\n\
             {d3:.12},{az3:.4},Line,,R\n"
        );
        let shape = from_csv(&csv).unwrap();
        assert!(shape.closed, "expected 4-decimal GONS triangle to stay closed (gap={})", shape.closure_gap);
        assert_eq!(shape.vertices.len(), 3);
        assert!((shape.area.unwrap() - 35.0).abs() < 1.0e-4);
    }
}


