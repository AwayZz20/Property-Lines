use ocs_plugin_api::dialog::SketchItem;
use ocs_plugin_api::host::acadrust::entities::mtext::AttachmentPoint;
use ocs_plugin_api::host::acadrust::entities::table::{
    CellRange, CellStyle, CellStylePropertyFlags,
};
use ocs_plugin_api::host::acadrust::entities::{
    Circle, Insert, Line, LwPolyline, MText, Solid, Table, TableBuilder,
};
use ocs_plugin_api::host::acadrust::objects::CellAlignment;
use ocs_plugin_api::host::acadrust::xdata::{ExtendedDataRecord, XDataValue};
use ocs_plugin_api::host::acadrust::{Color, LineWeight, Vector2, Vector3};
use ocs_plugin_api::host::{EntityType, Handle, HostApi, HostSettingValue, LayerConfig, PreviewWire, TableOperation};

use crate::survey::{
    self, AngleUnit, AreaUnit, BearingFormat, Boundary, NorthStyle, OutputLanguage,
};

pub const XDATA_APP: &str = "OPENCAD_PROPERTY_LINES";
pub const XDATA_META_APP: &str = "OPENCAD_PROPERTY_LINES_META";
pub const PROPERTY_LINE_LINETYPE: &str = "PROPERTY_LINE";
pub const DEFAULT_PROPERTY_LINE_LAYER: &str = "Property Line";
pub const SETBACK_LINETYPE: &str = "PROPERTY_SETBACK";
pub const DEFAULT_SETBACK_LAYER: &str = "Property Setback";

const TAG_KIND_SEGMENT: &str = "tag";
const TAG_KIND_STATION: &str = "station";
const TAG_KIND_TABLE: &str = "table";
const TAG_KIND_AREA: &str = "area";
const TAG_KIND_NORTH: &str = "north";
const TAG_KIND_SETBACK: &str = "setback";

#[derive(Debug, Clone)]
pub struct SegmentGeometry {
    pub start_station: usize,
    pub end_station: usize,
    pub start: [f64; 3],
    pub bulge: f64,
    pub chord_length: f64,
    pub arc_length: f64,
    pub radius: Option<f64>,
    pub delta_rad: Option<f64>,
    pub dx: f64,
    pub dy: f64,
    pub midpoint: [f64; 3],
    pub outward_normal: [f64; 2],
    pub tangent_angle: f64,
}

impl SegmentGeometry {
    pub fn format_station(&self, prefix: &str) -> String {
        survey::format_segment_station(prefix, self.start_station, self.end_station)
    }

    pub fn display_distance(&self) -> f64 {
        if self.bulge.abs() > 1.0e-12 {
            self.arc_length
        } else {
            self.chord_length
        }
    }

    pub fn format_distance_cell(&self, decimals: usize, include_inline_radius: bool) -> String {
        if include_inline_radius {
            if let Some(r) = self.radius {
                return format!("{:.decimals$} (R={r:.decimals$})", self.display_distance());
            }
        }
        format!("{:.decimals$}", self.display_distance())
    }

    pub fn format_curve_cell(&self, decimals: usize) -> String {
        let (Some(r), Some(delta)) = (self.radius, self.delta_rad) else {
            return "-".to_string();
        };
        let total_sec = (delta.to_degrees() * 3600.0).round() as u64;
        let deg = total_sec / 3600;
        let min = (total_sec % 3600) / 60;
        let sec = total_sec % 60;
        format!(
            "R={r:.decimals$} Δ={deg}°{min:02}'{sec:02}\" C={:.decimals$}",
            self.chord_length
        )
    }

    pub fn format_direction(&self, unit: AngleUnit, format: BearingFormat) -> String {
        survey::format_direction(self.dx, self.dy, unit, format)
    }
}

pub fn active_layer_name(host: &dyn HostApi) -> String {
    match host.system_variable("CLAYER") {
        Some(HostSettingValue::Text(layer)) if !layer.trim().is_empty() => layer,
        _ => "0".to_string(),
    }
}

pub fn find_existing_property_layer_name<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let candidates = [
        "Property Line",
        "Linea de Propiedad",
        "Línea de Propiedad",
        "Property Lines",
        "Lineas de Propiedad",
        "Líneas de Propiedad",
    ];
    let existing: Vec<&'a str> = names.into_iter().collect();
    for preferred in candidates {
        if let Some(&found) = existing
            .iter()
            .find(|name| name.eq_ignore_ascii_case(preferred))
        {
            return Some(found);
        }
    }
    None
}

/// Ensures the `PROPERTY_LINE` linetype and a dedicated property line layer
/// (`Property Line` or an existing Spanish equivalent) exist in the drawing.
pub fn ensure_property_line_layer(host: &mut dyn HostApi) -> String {
    if !host.document().line_types.contains(PROPERTY_LINE_LINETYPE) {
        let _ = host.table_operation(TableOperation::LinetypeCreate {
            name: PROPERTY_LINE_LINETYPE.to_string(),
            description: "Property Line ____  __  __  ____".to_string(),
            pattern: vec![1.8, -0.45, 0.65, -0.45, 0.65, -0.45],
        });
    }

    let existing_name = find_existing_property_layer_name(
        host.document().layers.iter().map(|layer| layer.name.as_str()),
    )
    .map(str::to_string);

    let has_linetype = host.document().line_types.contains(PROPERTY_LINE_LINETYPE);
    if let Some(name) = existing_name {
        if has_linetype {
            let needs_linetype = host
                .document()
                .layers
                .get(&name)
                .is_some_and(|layer| {
                    layer.line_type.trim().is_empty()
                        || layer.line_type.eq_ignore_ascii_case("Continuous")
                });
            if needs_linetype {
                let _ = host.table_operation(TableOperation::LayerModify {
                    config: LayerConfig {
                        name: name.clone(),
                        linetype: Some(PROPERTY_LINE_LINETYPE.to_string()),
                        ..Default::default()
                    },
                });
            }
        }
        return name;
    }

    let config = LayerConfig {
        name: DEFAULT_PROPERTY_LINE_LAYER.to_string(),
        color: Some(Color::from_index(7)),
        linetype: has_linetype.then(|| PROPERTY_LINE_LINETYPE.to_string()),
        lineweight: Some(LineWeight::Value(30)),
        ..Default::default()
    };

    if host.add_layer(config).is_some()
        || host.document().layers.contains(DEFAULT_PROPERTY_LINE_LAYER)
    {
        return DEFAULT_PROPERTY_LINE_LAYER.to_string();
    }

    active_layer_name(host)
}

/// Ensures the dashed `PROPERTY_SETBACK` linetype and a dedicated setback layer
/// (`Property Setback` or an existing Spanish equivalent) exist in the drawing.
pub fn ensure_setback_layer(host: &mut dyn HostApi) -> String {
    if !host.document().line_types.contains(SETBACK_LINETYPE) {
        let _ = host.table_operation(TableOperation::LinetypeCreate {
            name: SETBACK_LINETYPE.to_string(),
            description: "Property Setback _ _ _ _ _".to_string(),
            pattern: vec![0.8, -0.4],
        });
    }
    let candidates = [
        "Property Setback",
        "Retranqueo",
        "Retranqueos",
        "Retiro",
        "Retiros",
    ];
    let existing = host
        .document()
        .layers
        .iter()
        .find_map(|layer| {
            candidates
                .iter()
                .any(|c| layer.name.eq_ignore_ascii_case(c))
                .then(|| layer.name.clone())
        });
    if let Some(name) = existing {
        return name;
    }
    let has_lt = host.document().line_types.contains(SETBACK_LINETYPE);
    let config = LayerConfig {
        name: DEFAULT_SETBACK_LAYER.to_string(),
        color: Some(Color::from_index(30)),
        linetype: has_lt.then(|| SETBACK_LINETYPE.to_string()),
        lineweight: Some(LineWeight::Value(18)),
        ..Default::default()
    };
    if host.add_layer(config).is_some()
        || host.document().layers.contains(DEFAULT_SETBACK_LAYER)
    {
        return DEFAULT_SETBACK_LAYER.to_string();
    }
    active_layer_name(host)
}

/// Builds the read-only Properties-panel metadata record (`OPENCAD_PROPERTY_LINES_META`)
/// while preserving any hidden `cfg_*` keys already attached to the entity.
pub fn build_meta_record(
    boundary: &Boundary,
    angle_unit: AngleUnit,
    existing_meta: Option<&ExtendedDataRecord>,
) -> ExtendedDataRecord {
    let report = survey::closure_report_from_boundary(boundary);
    let mut record = ExtendedDataRecord::new(XDATA_META_APP);
    let entries = [
        ("status", if report.closed { "Closed".to_string() } else { "Open".to_string() }),
        ("vertices", boundary.vertices.len().to_string()),
        ("perimeter", format!("{:.3} m", report.perimeter)),
        (
            "area_m2",
            report
                .area
                .map(|a| format!("{} m²", survey::format_grouped_number(a, 2, true)))
                .unwrap_or_else(|| "N/A".to_string()),
        ),
        (
            "area_ha",
            report
                .area
                .map(|a| {
                    format!(
                        "{} ha",
                        survey::format_grouped_number(AreaUnit::Hectares.convert_from_m2(a), 4, true)
                    )
                })
                .unwrap_or_else(|| "N/A".to_string()),
        ),
        ("closure_gap", format!("{:.4} m", report.closure_gap)),
        ("precision", report.precision_text()),
        ("angle_unit", angle_unit.display_name().to_string()),
    ];
    for (k, v) in entries {
        record.add_value(XDataValue::String(format!("{k}={v}")));
    }
    // Preserve hidden `cfg_*` entries (ignored by Properties panel, used by PL_REFRESH).
    if let Some(prev) = existing_meta {
        for value in &prev.values {
            if let XDataValue::String(s) = value {
                if s.starts_with("cfg_") {
                    record.add_value(XDataValue::String(s.clone()));
                }
            }
        }
    }
    record
}

pub fn read_meta_value<'a>(
    record: Option<&'a ExtendedDataRecord>,
    key: &str,
) -> Option<&'a str> {
    let record = record?;
    for value in &record.values {
        if let XDataValue::String(s) = value {
            if let Some((k, v)) = s.split_once('=') {
                if k == key {
                    return Some(v);
                }
            }
        }
    }
    None
}

pub fn upsert_meta_kv(
    existing: Option<&ExtendedDataRecord>,
    boundary: &Boundary,
    angle_unit: AngleUnit,
    key: &str,
    val: &str,
) -> ExtendedDataRecord {
    let mut record = build_meta_record(boundary, angle_unit, existing);
    let prefix = format!("{key}=");
    record.values.retain(|v| match v {
        XDataValue::String(s) => !s.starts_with(&prefix),
        _ => true,
    });
    record.add_value(XDataValue::String(format!("{key}={val}")));
    record
}

pub fn make_property_polyline(
    origin: [f64; 3],
    boundary: &Boundary,
    layer: &str,
    table_csv: &str,
) -> LwPolyline {
    let mut polyline = LwPolyline::new();
    polyline.common.layer = layer.to_string();
    polyline.common.linetype = "ByLayer".to_string();
    polyline.common.color = Color::ByLayer;
    polyline.common.line_weight = LineWeight::ByLayer;
    polyline.elevation = origin[2];
    polyline.is_closed = boundary.closed;
    for vertex in &boundary.vertices {
        polyline.add_point_with_bulge(
            Vector2::new(origin[0] + vertex.x, origin[1] + vertex.y),
            vertex.bulge,
        );
    }
    polyline
        .common
        .extended_data
        .upsert_record(table_record(table_csv));
    let unit = survey::csv_angle_unit(table_csv);
    polyline
        .common
        .extended_data
        .upsert_record(build_meta_record(boundary, unit, None));
    polyline
}

pub fn make_setback_polyline(
    owner: Handle,
    points: &[[f64; 3]],
    bulges: &[f64],
    layer: &str,
) -> LwPolyline {
    let mut polyline = LwPolyline::new();
    polyline.common.layer = layer.to_string();
    polyline.common.linetype = "ByLayer".to_string();
    polyline.common.color = Color::ByLayer;
    polyline.common.line_weight = LineWeight::ByLayer;
    polyline.elevation = points.first().map(|p| p[2]).unwrap_or(0.0);
    polyline.is_closed = true;
    for (i, pt) in points.iter().enumerate() {
        polyline.add_point_with_bulge(
            Vector2::new(pt[0], pt[1]),
            bulges.get(i).copied().unwrap_or(0.0),
        );
    }
    polyline
        .common
        .extended_data
        .upsert_record(annotation_record(TAG_KIND_SETBACK, owner));
    polyline
}

pub fn table_record(csv: &str) -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new(XDATA_APP);
    record.add_value(XDataValue::String("v1".to_string()));
    let mut chunk = String::new();
    for ch in csv.chars() {
        if !chunk.is_empty() && chunk.len() + ch.len_utf8() > 240 {
            record.add_value(XDataValue::String(std::mem::take(&mut chunk)));
        }
        chunk.push(ch);
    }
    if !chunk.is_empty() {
        record.add_value(XDataValue::String(chunk));
    }
    record
}

pub fn read_table(record: Option<&ExtendedDataRecord>) -> Option<String> {
    let record = record?;
    let mut values = record.values.iter();
    match values.next()? {
        XDataValue::String(version) if version == "v1" => {}
        _ => return None,
    }
    let csv = values
        .map(|value| match value {
            XDataValue::String(text) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(csv.concat())
}

fn annotation_record(kind: &str, owner: Handle) -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new(XDATA_APP);
    record.add_value(XDataValue::String(format!("ann:{kind}:{owner:?}")));
    record
}

fn entity_matches_annotation_owner(
    entity: &EntityType,
    owner_tag: &str,
    kinds: &[&str],
) -> bool {
    let Some(record) = entity.common().extended_data.get_record(XDATA_APP) else {
        return false;
    };
    let Some(XDataValue::String(tag)) = record.values.first() else {
        return false;
    };
    let Some(rest) = tag.strip_prefix("ann:") else {
        return false;
    };
    let Some((kind, owner_part)) = rest.split_once(':') else {
        return false;
    };
    owner_part == owner_tag && kinds.contains(&kind)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn entity_belongs_to_annotation(
    entity: &EntityType,
    owner: Handle,
    kinds: &[&str],
) -> bool {
    let owner_tag = format!("{owner:?}");
    entity_matches_annotation_owner(entity, &owner_tag, kinds)
}

pub fn has_annotations_of_kind(
    host: &dyn HostApi,
    owner: Handle,
    kinds: &[&str],
) -> bool {
    let owner_tag = format!("{owner:?}");
    host.document()
        .entities()
        .any(|entity| entity_matches_annotation_owner(entity, &owner_tag, kinds))
}

pub fn find_existing_annotation_insertion(
    host: &dyn HostApi,
    owner: Handle,
    kind: &str,
) -> Option<[f64; 3]> {
    let owner_tag = format!("{owner:?}");
    host.document()
        .entities()
        .find(|entity| entity_matches_annotation_owner(entity, &owner_tag, &[kind]))
        .and_then(|entity| match entity {
            EntityType::MText(m) => Some([m.insertion_point.x, m.insertion_point.y, m.insertion_point.z]),
            EntityType::Table(t) => Some([t.insertion_point.x, t.insertion_point.y, t.insertion_point.z]),
            _ => None,
        })
}

/// If `entity` is a plugin annotation (`ann:<kind>:<owner>`), resolves its owning polyline [`Handle`].
pub fn resolve_annotation_owner(host: &dyn HostApi, entity: &EntityType) -> Option<Handle> {
    let record = entity.common().extended_data.get_record(XDATA_APP)?;
    let XDataValue::String(tag) = record.values.first()? else {
        return None;
    };
    let rest = tag.strip_prefix("ann:")?;
    let (_kind, owner_part) = rest.split_once(':')?;
    host.document()
        .entities()
        .find(|e| format!("{:?}", e.common().handle) == owner_part)
        .map(|e| e.common().handle)
}

pub fn remove_existing_annotations(
    host: &mut dyn HostApi,
    owner: Handle,
    kinds: &[&str],
) -> usize {
    let owner_tag = format!("{owner:?}");
    let to_remove: Vec<Handle> = host
        .document()
        .entities()
        .filter(|entity| entity_matches_annotation_owner(entity, &owner_tag, kinds))
        .map(|entity| entity.common().handle)
        .collect();
    if to_remove.is_empty() {
        return 0;
    }
    host.remove_entities(to_remove)
        .into_iter()
        .filter(|&removed| removed)
        .count()
}

pub fn extract_polyline(entity: &EntityType) -> Result<(Vec<[f64; 3]>, Vec<f64>, bool), String> {
    if let EntityType::LwPolyline(polyline) = entity {
        if polyline.constant_width.abs() > 1.0e-9
            || polyline
                .vertices
                .iter()
                .any(|v| v.start_width.abs() > 1.0e-9 || v.end_width.abs() > 1.0e-9)
        {
            return Err(
                "Polylines with segment widths cannot be converted without changing their appearance."
                    .to_string(),
            );
        }
    }
    if let EntityType::Polyline2D(polyline) = entity {
        if polyline.start_width.abs() > 1.0e-9
            || polyline.end_width.abs() > 1.0e-9
            || polyline
                .vertices
                .iter()
                .any(|v| v.start_width.abs() > 1.0e-9 || v.end_width.abs() > 1.0e-9)
        {
            return Err(
                "Polylines with segment widths cannot be converted without changing their appearance."
                    .to_string(),
            );
        }
    }
    let (points, bulges, closed): (Vec<[f64; 3]>, Vec<f64>, bool) = match entity {
        EntityType::LwPolyline(polyline) => (
            polyline
                .vertices
                .iter()
                .map(|v| [v.location.x, v.location.y, polyline.elevation])
                .collect(),
            polyline.vertices.iter().map(|v| v.bulge).collect(),
            polyline.is_closed,
        ),
        EntityType::Polyline2D(polyline) => {
            if polyline.normal.x.abs() > 1.0e-9
                || polyline.normal.y.abs() > 1.0e-9
                || (polyline.normal.z - 1.0).abs() > 1.0e-9
            {
                return Err(
                    "Only polylines in the drawing XY plane can be edited as property lines."
                        .to_string(),
                );
            }
            (
                polyline
                    .vertices
                    .iter()
                    .map(|v| [v.location.x, v.location.y, polyline.elevation])
                    .collect(),
                polyline.vertices.iter().map(|v| v.bulge).collect(),
                polyline.is_closed(),
            )
        }
        EntityType::Polyline(polyline) => (
            polyline
                .vertices
                .iter()
                .map(|v| [v.location.x, v.location.y, v.location.z])
                .collect(),
            vec![0.0; polyline.vertices.len()],
            polyline.is_closed(),
        ),
        EntityType::Polyline3D(polyline) => (
            polyline
                .vertices
                .iter()
                .map(|v| [v.position.x, v.position.y, v.position.z])
                .collect(),
            vec![0.0; polyline.vertices.len()],
            polyline.is_closed(),
        ),
        _ => return Err("Select a 2D or planar polyline.".to_string()),
    };
    if points.len() < 2 || (closed && points.len() < 3) {
        return Err("The selected polyline does not contain enough vertices.".to_string());
    }
    if points.iter().flatten().any(|value| !value.is_finite())
        || bulges.iter().any(|value| !value.is_finite())
    {
        return Err("The selected polyline contains invalid coordinates.".to_string());
    }
    let z0 = points[0][2];
    if points.iter().any(|point| (point[2] - z0).abs() > 1.0e-7) {
        return Err("Only planar polylines can be used as property lines.".to_string());
    }
    Ok((points, bulges, closed))
}

/// Collapses consecutive near-coincident vertices (`<= 1e-9`) while keeping
/// the outgoing bulge of each collapsed position, and removes a trailing
/// closing duplicate on closed polylines.
pub fn dedup_polyline_points(
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
) -> (Vec<[f64; 3]>, Vec<f64>) {
    let mut clean_pts: Vec<[f64; 3]> = Vec::with_capacity(points.len());
    let mut clean_bulges: Vec<f64> = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let b = bulges.get(i).copied().unwrap_or(0.0);
        if let Some(&prev) = clean_pts.last() {
            if (p[0] - prev[0]).hypot(p[1] - prev[1]) <= 1.0e-9 {
                if let Some(last_b) = clean_bulges.last_mut() {
                    *last_b = b;
                }
                continue;
            }
        }
        clean_pts.push(p);
        clean_bulges.push(b);
    }
    if closed && clean_pts.len() > 2 {
        let first = clean_pts[0];
        if let Some(&last) = clean_pts.last() {
            if (last[0] - first[0]).hypot(last[1] - first[1]) <= 1.0e-9 {
                clean_pts.pop();
                clean_bulges.pop();
            }
        }
    }
    (clean_pts, clean_bulges)
}

pub fn extract_segments(points: &[[f64; 3]], bulges: &[f64], closed: bool) -> Vec<SegmentGeometry> {
    let (clean_pts, clean_bulges) = dedup_polyline_points(points, bulges, closed);
    if clean_pts.len() < 2 {
        return Vec::new();
    }
    let vertices: Vec<survey::Vertex> = clean_pts
        .iter()
        .enumerate()
        .map(|(i, p)| survey::Vertex {
            x: p[0],
            y: p[1],
            bulge: clean_bulges[i],
        })
        .collect();
    let area = if closed && vertices.len() >= 3 {
        survey::signed_area(&vertices)
    } else {
        -1.0
    };
    let ccw = area >= 0.0;

    let count = clean_pts.len();
    let seg_count = if closed { count } else { count - 1 };
    let mut segments = Vec::with_capacity(seg_count);
    for i in 0..seg_count {
        let next = (i + 1) % count;
        let a = clean_pts[i];
        let b = clean_pts[next];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let chord = dx.hypot(dy);
        if chord <= 1.0e-9 {
            continue;
        }
        let bulge = clean_bulges[i];
        let (arc_length, radius, delta_rad) = if bulge.abs() > 1.0e-12 {
            let theta = 4.0 * bulge.abs().atan();
            let sin_half = (theta / 2.0).sin().abs();
            if sin_half > 1.0e-12 {
                let r = chord / (2.0 * sin_half);
                (r * theta, Some(r), Some(theta))
            } else {
                (chord, None, None)
            }
        } else {
            (chord, None, None)
        };
        // Arc sagitta along right perpendicular (dy, -dx) weighted by bulge
        let mid_x = (a[0] + b[0]) * 0.5 + 0.5 * bulge * dy;
        let mid_y = (a[1] + b[1]) * 0.5 - 0.5 * bulge * dx;
        let outward_normal = if closed {
            if ccw {
                [dy / chord, -dx / chord]
            } else {
                [-dy / chord, dx / chord]
            }
        } else {
            [-dy / chord, dx / chord]
        };
        let station_start = i + 1;
        let station_end = if closed && next == 0 { 1 } else { next + 1 };
        segments.push(SegmentGeometry {
            start_station: station_start,
            end_station: station_end,
            start: a,
            bulge,
            chord_length: chord,
            arc_length,
            radius,
            delta_rad,
            dx,
            dy,
            midpoint: [mid_x, mid_y, a[2]],
            outward_normal,
            tangent_angle: dy.atan2(dx),
        });
    }
    segments
}

pub fn default_annotation_height(points: &[[f64; 3]]) -> f64 {
    if points.len() < 2 {
        return 0.5;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in points {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    let diag = (max_x - min_x).hypot(max_y - min_y);
    let raw = (diag * 0.015).clamp(0.25, 25.0);
    (raw * 20.0).round() / 20.0
}

/// Computes a proportional North arrow scale factor from polygon points (~4.5% of diagonal,
/// in 0.25 steps so small garden plots and large multi-hectare estates both look balanced).
pub fn default_north_scale(points: &[[f64; 3]]) -> f64 {
    if points.len() < 2 {
        return 1.0;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in points {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    let diag = (max_x - min_x).hypot(max_y - min_y);
    if !diag.is_finite() || diag <= 1.0e-6 {
        return 1.0;
    }
    let raw = (diag * 0.045).clamp(0.5, 60.0);
    ((raw * 4.0).round() / 4.0).max(0.5)
}

/// Computes a readable CAD text angle in `(-pi/2, pi/2]` and chooses whether the
/// MText baseline sits bottom-center or top-center relative to the outward side.
pub fn readable_label_orientation(
    tangent_angle: f64,
    outward_normal: [f64; 2],
) -> (f64, AttachmentPoint) {
    let mut rot = tangent_angle.rem_euclid(std::f64::consts::TAU);
    if rot > std::f64::consts::PI {
        rot -= std::f64::consts::TAU;
    }
    let half_pi = std::f64::consts::FRAC_PI_2;
    if rot > half_pi + 1.0e-6 {
        rot -= std::f64::consts::PI;
    } else if rot <= -half_pi + 1.0e-6 {
        rot += std::f64::consts::PI;
    }
    let text_up = [-rot.sin(), rot.cos()];
    let dot = outward_normal[0] * text_up[0] + outward_normal[1] * text_up[1];
    let attach = if dot >= 0.0 {
        AttachmentPoint::BottomCenter
    } else {
        AttachmentPoint::TopCenter
    };
    (rot, attach)
}

pub fn build_segment_tag_entities(
    owner: Handle,
    segments: &[SegmentGeometry],
    layer: &str,
    text_height: f64,
    decimals: usize,
    unit_suffix: &str,
    include_tick: bool,
    angle_unit: AngleUnit,
) -> Vec<EntityType> {
    let mut entities = Vec::with_capacity(segments.len() * if include_tick { 2 } else { 1 });
    let tick_len = text_height * 0.9;
    let text_gap = if include_tick {
        tick_len + text_height * 0.35
    } else {
        text_height * 0.45
    };
    let suffix = if unit_suffix.is_empty() {
        String::new()
    } else if unit_suffix.starts_with(' ') {
        unit_suffix.to_string()
    } else {
        format!(" {unit_suffix}")
    };

    for seg in segments {
        let [nx, ny] = seg.outward_normal;
        if include_tick {
            let tick_end = [
                seg.midpoint[0] + nx * tick_len,
                seg.midpoint[1] + ny * tick_len,
                seg.midpoint[2],
            ];
            let mut tick = Line::from_coords(
                seg.midpoint[0],
                seg.midpoint[1],
                seg.midpoint[2],
                tick_end[0],
                tick_end[1],
                tick_end[2],
            );
            tick.common.layer = layer.to_string();
            tick.common.linetype = "Continuous".to_string();
            tick.common
                .extended_data
                .upsert_record(annotation_record(TAG_KIND_SEGMENT, owner));
            entities.push(EntityType::Line(tick));
        }

        let bearing = seg.format_direction(angle_unit, BearingFormat::Spaced);
        let dist = format!("{:.decimals$}{suffix}", seg.display_distance());
        let label = if let Some(radius) = seg.radius {
            format!("{bearing}\\PL={dist}  R={radius:.decimals$}{suffix}")
        } else {
            format!("{bearing}\\P{dist}")
        };
        let (rotation, attachment) = readable_label_orientation(seg.tangent_angle, [nx, ny]);
        let pos = Vector3::new(
            seg.midpoint[0] + nx * text_gap,
            seg.midpoint[1] + ny * text_gap,
            seg.midpoint[2],
        );
        let mut mtext = MText::with_value(&label, pos).with_height(text_height);
        mtext.common.layer = layer.to_string();
        mtext.common.linetype = "Continuous".to_string();
        mtext.rotation = rotation;
        mtext.attachment_point = attachment;
        mtext.rectangle_width = 0.0;
        mtext
            .common
            .extended_data
            .upsert_record(annotation_record(TAG_KIND_SEGMENT, owner));
        entities.push(EntityType::MText(Box::new(mtext)));
    }
    entities
}

pub fn build_vertex_station_labels(
    owner: Handle,
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
    segments: &[SegmentGeometry],
    layer: &str,
    text_height: f64,
    station_prefix: &str,
) -> Vec<EntityType> {
    let (clean_pts, _) = dedup_polyline_points(points, bulges, closed);
    if clean_pts.len() < 2 {
        return Vec::new();
    }
    let count = clean_pts.len();
    let mut entities = Vec::with_capacity(count);
    let label_h = text_height * 0.9;

    for (i, pt) in clean_pts.iter().enumerate() {
        let prev_normal = if i > 0 {
            segments.get(i - 1).map(|s| s.outward_normal)
        } else if closed {
            segments.last().map(|s| s.outward_normal)
        } else {
            None
        };
        let next_normal = segments.get(i).map(|s| s.outward_normal);
        let dir = match (prev_normal, next_normal) {
            (Some(a), Some(b)) => {
                let sx = a[0] + b[0];
                let sy = a[1] + b[1];
                let len = sx.hypot(sy);
                if len > 1.0e-6 {
                    [sx / len, sy / len]
                } else {
                    a
                }
            }
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => [1.0, 1.0],
        };
        let text_val = survey::format_station_label(station_prefix, i + 1);
        let extra_horiz =
            (text_val.chars().count().saturating_sub(1) as f64) * 0.25 * dir[0].abs();
        let offset = text_height * (1.0 + extra_horiz);
        let mut label = MText::with_value(
            &text_val,
            Vector3::new(
                pt[0] + dir[0] * offset,
                pt[1] + dir[1] * offset,
                pt[2],
            ),
        )
        .with_height(label_h);
        label.common.layer = layer.to_string();
        label.common.linetype = "Continuous".to_string();
        label.attachment_point = AttachmentPoint::MiddleCenter;
        label.rectangle_width = 0.0;
        label
            .common
            .extended_data
            .upsert_record(annotation_record(TAG_KIND_STATION, owner));
        entities.push(EntityType::MText(Box::new(label)));
    }
    entities
}

pub fn effective_table_title_for(title: &str, language: OutputLanguage) -> &str {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        language.default_table_title()
    } else {
        trimmed
    }
}

#[cfg(test)]
pub fn effective_table_title(title: &str) -> &str {
    effective_table_title_for(title, OutputLanguage::Spanish)
}

#[derive(Debug, Clone)]
pub struct TableBuildOptions<'a> {
    pub title: &'a str,
    pub language: OutputLanguage,
    pub station_prefix: &'a str,
    pub text_height: f64,
    pub decimals: usize,
    pub compact_bearing: bool,
    pub angle_unit: AngleUnit,
    pub include_summary_row: bool,
    pub include_coordinates: bool,
    pub include_curve_column: bool,
    pub closed_area: Option<f64>,
    pub total_perimeter: f64,
}

fn format_table_summary_text(opts: &TableBuildOptions<'_>) -> String {
    let perim = survey::format_grouped_number(opts.total_perimeter, opts.decimals, true);
    if let Some(area) = opts.closed_area {
        let area_m2 = survey::format_grouped_number(area, opts.decimals, true);
        let area_ha = survey::format_grouped_number(
            AreaUnit::Hectares.convert_from_m2(area),
            opts.decimals.max(4),
            true,
        );
        opts.language.table_summary_closed(&perim, &area_m2, &area_ha)
    } else {
        opts.language.table_summary_open(&perim)
    }
}

fn table_headers(opts: &TableBuildOptions<'_>) -> Vec<&'static str> {
    let mut headers: Vec<&'static str> = vec![opts.language.table_station_header()];
    if opts.include_coordinates {
        headers.push(opts.language.table_north_header());
        headers.push(opts.language.table_east_header());
    }
    headers.push(opts.language.table_distance_header());
    headers.push(opts.language.table_direction_header(opts.angle_unit));
    if opts.include_curve_column {
        headers.push(opts.language.table_curve_header());
    }
    headers
}

pub fn table_layout_metrics_with_options(
    segments: &[SegmentGeometry],
    opts: &TableBuildOptions<'_>,
) -> (Vec<f64>, Vec<f64>) {
    let bearing_fmt = if opts.compact_bearing {
        BearingFormat::Compact
    } else {
        BearingFormat::Spaced
    };
    let headers = table_headers(opts);

    let mut max_chars: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    let mut min_mults: Vec<f64> = Vec::with_capacity(headers.len());
    min_mults.push(9.0); // Station
    if opts.include_coordinates {
        min_mults.push(11.0); // North
        min_mults.push(11.0); // East
    }
    min_mults.push(10.0); // Distance
    min_mults.push(13.5); // Direction
    if opts.include_curve_column {
        min_mults.push(16.0); // Curve
    }

    for seg in segments {
        let mut col = 0usize;
        let st = seg.format_station(opts.station_prefix);
        max_chars[col] = max_chars[col].max(st.chars().count());
        col += 1;
        if opts.include_coordinates {
            let north = format!("{:.*}", opts.decimals, seg.start[1]);
            let east = format!("{:.*}", opts.decimals, seg.start[0]);
            max_chars[col] = max_chars[col].max(north.chars().count());
            col += 1;
            max_chars[col] = max_chars[col].max(east.chars().count());
            col += 1;
        }
        let d = seg.format_distance_cell(opts.decimals, !opts.include_curve_column);
        max_chars[col] = max_chars[col].max(d.chars().count());
        col += 1;
        let b = seg.format_direction(opts.angle_unit, bearing_fmt);
        max_chars[col] = max_chars[col].max(b.chars().count());
        col += 1;
        if opts.include_curve_column {
            let c = seg.format_curve_cell(opts.decimals);
            max_chars[col] = max_chars[col].max(c.chars().count());
        }
    }

    let h_margin = opts.text_height * 0.65;
    let char_w = opts.text_height * 0.92;
    let mut col_widths: Vec<f64> = max_chars
        .iter()
        .zip(min_mults.iter())
        .map(|(&chars, &min_m)| (chars as f64 * char_w + 2.0 * h_margin).max(opts.text_height * min_m))
        .collect();

    let title_text = effective_table_title_for(opts.title, opts.language);
    let mut wide_min =
        title_text.chars().count() as f64 * (opts.text_height * 1.15 * 0.95) + 2.0 * h_margin;
    if opts.include_summary_row {
        let summary = format_table_summary_text(opts);
        let summary_min = summary.chars().count() as f64 * char_w + 2.0 * h_margin;
        wide_min = wide_min.max(summary_min);
    }
    let total: f64 = col_widths.iter().sum();
    if wide_min > total && !col_widths.is_empty() {
        let extra = (wide_min - total) / col_widths.len() as f64;
        for w in &mut col_widths {
            *w += extra;
        }
    }

    let title_h = opts.text_height * 2.4;
    let header_h = opts.text_height * 2.0;
    let data_h = opts.text_height * 1.85;
    let extra_rows = usize::from(opts.include_summary_row);
    let mut row_heights = Vec::with_capacity(segments.len() + 2 + extra_rows);
    row_heights.push(title_h);
    row_heights.push(header_h);
    for _ in segments {
        row_heights.push(data_h);
    }
    if opts.include_summary_row {
        row_heights.push(opts.text_height * 2.1);
    }

    (col_widths, row_heights)
}

pub fn table_preview_wires(
    insertion: [f64; 3],
    col_widths: &[f64],
    row_heights: &[f64],
) -> Vec<PreviewWire> {
    let total_w: f64 = col_widths.iter().sum();
    let total_h: f64 = row_heights.iter().sum();
    let x0 = insertion[0];
    let y0 = insertion[1];
    let z = insertion[2];
    let mut wires = vec![
        PreviewWire::line([x0, y0, z], [x0 + total_w, y0, z], None),
        PreviewWire::line([x0 + total_w, y0, z], [x0 + total_w, y0 - total_h, z], None),
        PreviewWire::line([x0 + total_w, y0 - total_h, z], [x0, y0 - total_h, z], None),
        PreviewWire::line([x0, y0 - total_h, z], [x0, y0, z], None),
    ];
    let mut y_acc = y0;
    for h in row_heights.iter().take(2) {
        y_acc -= *h;
        wires.push(PreviewWire::line(
            [x0, y_acc, z],
            [x0 + total_w, y_acc, z],
            None,
        ));
    }
    if let Some(&title_h) = row_heights.first() {
        let mut x_acc = x0;
        for w in col_widths.iter().take(col_widths.len().saturating_sub(1)) {
            x_acc += *w;
            wires.push(PreviewWire::line(
                [x_acc, y0 - title_h, z],
                [x_acc, y0 - total_h, z],
                None,
            ));
        }
    }
    wires
}

fn cell_style_with(text_height: f64, alignment: CellAlignment, margin: f64) -> CellStyle {
    let flags = CellStylePropertyFlags::ALIGNMENT
        | CellStylePropertyFlags::TEXT_HEIGHT
        | CellStylePropertyFlags::MARGIN_LEFT
        | CellStylePropertyFlags::MARGIN_RIGHT
        | CellStylePropertyFlags::MARGIN_TOP
        | CellStylePropertyFlags::MARGIN_BOTTOM;
    let mut style = CellStyle::new();
    style.property_flags = flags;
    style.override_flags = flags.bits() as i32;
    style.margin_override_flags = 1;
    style.text_height = text_height;
    style.alignment = alignment as i32;
    style.margin_left = margin;
    style.margin_right = margin;
    style.margin_top = margin * 0.6;
    style.margin_bottom = margin * 0.6;
    style
}

fn set_styled_cell(
    table: &mut Table,
    row: usize,
    col: usize,
    text: &str,
    text_height: f64,
    alignment: CellAlignment,
    margin: f64,
) {
    table.set_cell_text(row, col, text);
    if let Some(cell) = table.cell_mut(row, col) {
        cell.style = Some(cell_style_with(text_height, alignment, margin));
        let content_flags = (CellStylePropertyFlags::ALIGNMENT
            | CellStylePropertyFlags::TEXT_HEIGHT)
            .bits() as i32;
        let override_flags = (CellStylePropertyFlags::ALIGNMENT
            | CellStylePropertyFlags::TEXT_HEIGHT
            | CellStylePropertyFlags::DATA_TYPE)
            .bits() as i32;
        for content in &mut cell.contents {
            content.text_height = text_height;
            content.alignment = alignment as i32;
            content.format_value_data_type = 4;
            content.format_property_flags |= content_flags;
            content.format_override_flags |= override_flags;
        }
    }
}

pub fn build_bearings_table_with_options(
    owner: Option<Handle>,
    segments: &[SegmentGeometry],
    opts: &TableBuildOptions<'_>,
    insertion: [f64; 3],
    layer: &str,
    table_style_handle: Option<Handle>,
) -> Table {
    let extra_rows = usize::from(opts.include_summary_row);
    let total_rows = segments.len() + 2 + extra_rows;
    let (col_widths, row_heights) = table_layout_metrics_with_options(segments, opts);
    let num_cols = col_widths.len();

    let mut table = TableBuilder::new(total_rows, num_cols)
        .at(Vector3::new(insertion[0], insertion[1], insertion[2]))
        .row_height(opts.text_height * 1.85)
        .column_width(col_widths[0])
        .build();
    table.common.layer = layer.to_string();
    table.common.linetype = "Continuous".to_string();
    table.table_style_handle = table_style_handle;
    if let Some(owner_handle) = owner {
        table
            .common
            .extended_data
            .upsert_record(annotation_record(TAG_KIND_TABLE, owner_handle));
    }

    let margin = opts.text_height * 0.45;
    table.base_style = Some(cell_style_with(
        opts.text_height,
        CellAlignment::MiddleCenter,
        margin,
    ));

    for (col, width) in table.columns.iter_mut().zip(col_widths.iter()) {
        col.width = *width;
    }
    for (idx, (row, height)) in table.rows.iter_mut().zip(row_heights.iter()).enumerate() {
        row.height = *height;
        let row_text_height = match idx {
            0 => opts.text_height * 1.15,
            1 => opts.text_height * 1.05,
            _ => opts.text_height,
        };
        row.style = Some(cell_style_with(
            row_text_height,
            CellAlignment::MiddleCenter,
            margin,
        ));
    }

    let title_text = effective_table_title_for(opts.title, opts.language);
    set_styled_cell(
        &mut table,
        0,
        0,
        title_text,
        opts.text_height * 1.15,
        CellAlignment::MiddleCenter,
        margin,
    );
    table.merge_cells(CellRange::new(0, 0, 0, num_cols - 1));

    let headers = table_headers(opts);
    for (col_idx, header) in headers.iter().enumerate() {
        set_styled_cell(
            &mut table,
            1,
            col_idx,
            header,
            opts.text_height * 1.05,
            CellAlignment::MiddleCenter,
            margin,
        );
    }

    let bearing_fmt = if opts.compact_bearing {
        BearingFormat::Compact
    } else {
        BearingFormat::Spaced
    };
    for (idx, seg) in segments.iter().enumerate() {
        let row_idx = idx + 2;
        let mut col = 0usize;
        let station_str = seg.format_station(opts.station_prefix);
        set_styled_cell(
            &mut table,
            row_idx,
            col,
            &station_str,
            opts.text_height,
            CellAlignment::MiddleCenter,
            margin,
        );
        col += 1;
        if opts.include_coordinates {
            set_styled_cell(
                &mut table,
                row_idx,
                col,
                &format!("{:.*}", opts.decimals, seg.start[1]),
                opts.text_height,
                CellAlignment::MiddleRight,
                margin,
            );
            col += 1;
            set_styled_cell(
                &mut table,
                row_idx,
                col,
                &format!("{:.*}", opts.decimals, seg.start[0]),
                opts.text_height,
                CellAlignment::MiddleRight,
                margin,
            );
            col += 1;
        }
        set_styled_cell(
            &mut table,
            row_idx,
            col,
            &seg.format_distance_cell(opts.decimals, !opts.include_curve_column),
            opts.text_height,
            CellAlignment::MiddleRight,
            margin,
        );
        col += 1;
        set_styled_cell(
            &mut table,
            row_idx,
            col,
            &seg.format_direction(opts.angle_unit, bearing_fmt),
            opts.text_height,
            CellAlignment::MiddleLeft,
            margin,
        );
        col += 1;
        if opts.include_curve_column {
            set_styled_cell(
                &mut table,
                row_idx,
                col,
                &seg.format_curve_cell(opts.decimals),
                opts.text_height,
                CellAlignment::MiddleLeft,
                margin,
            );
        }
    }

    if opts.include_summary_row {
        let summary_row = segments.len() + 2;
        let summary_text = format_table_summary_text(opts);
        set_styled_cell(
            &mut table,
            summary_row,
            0,
            &summary_text,
            opts.text_height * 1.02,
            CellAlignment::MiddleCenter,
            margin,
        );
        table.merge_cells(CellRange::new(summary_row, 0, summary_row, num_cols - 1));
    }

    table
}

#[cfg(test)]
pub fn build_bearings_table(
    owner: Option<Handle>,
    segments: &[SegmentGeometry],
    title: &str,
    insertion: [f64; 3],
    layer: &str,
    text_height: f64,
    decimals: usize,
    compact_bearing: bool,
    angle_unit: AngleUnit,
    table_style_handle: Option<Handle>,
) -> Table {
    let opts = TableBuildOptions {
        title,
        language: OutputLanguage::Spanish,
        station_prefix: "",
        text_height,
        decimals,
        compact_bearing,
        angle_unit,
        include_summary_row: false,
        include_coordinates: false,
        include_curve_column: false,
        closed_area: None,
        total_perimeter: 0.0,
    };
    build_bearings_table_with_options(owner, segments, &opts, insertion, layer, table_style_handle)
}

pub fn cleanup_kinds_for_tags() -> &'static [&'static str] {
    &[TAG_KIND_SEGMENT]
}

pub fn cleanup_kinds_for_stations() -> &'static [&'static str] {
    &[TAG_KIND_STATION]
}

pub fn cleanup_kinds_for_area() -> &'static [&'static str] {
    &[TAG_KIND_AREA]
}

pub fn cleanup_kinds_for_table() -> &'static [&'static str] {
    &[TAG_KIND_TABLE]
}

pub fn cleanup_kinds_for_setback() -> &'static [&'static str] {
    &[TAG_KIND_SETBACK]
}

pub fn cleanup_kinds_for_north() -> &'static [&'static str] {
    &[TAG_KIND_NORTH]
}

pub fn parcel_centroid_with_bulges(points: &[[f64; 3]], bulges: &[f64]) -> Option<[f64; 3]> {
    survey::visual_interior_center(points, bulges)
}

#[cfg(test)]
pub fn parcel_centroid(points: &[[f64; 3]]) -> Option<[f64; 3]> {
    survey::visual_interior_center(points, &[])
}

#[cfg(test)]
pub fn format_parcel_area(area_m2: f64, decimals: usize, prefix: &str, unit: &str) -> String {
    let number = format!("{area_m2:.decimals$}");
    let prefix = prefix.trim();
    let unit = unit.trim();
    let value = if unit.is_empty() {
        number
    } else {
        format!("{number} {unit}")
    };
    if prefix.is_empty() {
        value
    } else {
        format!("{prefix} {value}")
    }
}

pub fn area_preview_wires(insertion: [f64; 3], text: &str, text_height: f64) -> Vec<PreviewWire> {
    let line_count = text.split("\\P").count().max(1) as f64;
    let max_chars = text
        .split("\\P")
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(6)
        .max(6);
    let half_w = (max_chars as f64 * text_height * 0.85) * 0.5;
    let half_h = text_height * (0.9 * line_count);
    let [x, y, z] = insertion;
    let cross = text_height * 0.45;
    vec![
        PreviewWire::line([x - half_w, y - half_h, z], [x + half_w, y - half_h, z], None),
        PreviewWire::line([x + half_w, y - half_h, z], [x + half_w, y + half_h, z], None),
        PreviewWire::line([x + half_w, y + half_h, z], [x - half_w, y + half_h, z], None),
        PreviewWire::line([x - half_w, y + half_h, z], [x - half_w, y - half_h, z], None),
        PreviewWire::line([x - cross, y, z], [x + cross, y, z], None),
        PreviewWire::line([x, y - cross, z], [x, y + cross, z], None),
    ]
}

pub fn build_area_label_entity(
    owner: Handle,
    insertion: [f64; 3],
    layer: &str,
    text: &str,
    text_height: f64,
) -> EntityType {
    let mut mtext = MText::with_value(text, Vector3::new(insertion[0], insertion[1], insertion[2]))
        .with_height(text_height);
    mtext.common.layer = layer.to_string();
    mtext.common.linetype = "Continuous".to_string();
    mtext.attachment_point = AttachmentPoint::MiddleCenter;
    mtext.rectangle_width = 0.0;
    mtext
        .common
        .extended_data
        .upsert_record(annotation_record(TAG_KIND_AREA, owner));
    EntityType::MText(Box::new(mtext))
}

pub fn build_setback_area_label_entity(
    owner: Handle,
    insertion: [f64; 3],
    layer: &str,
    text: &str,
    text_height: f64,
) -> EntityType {
    let mut mtext = MText::with_value(text, Vector3::new(insertion[0], insertion[1], insertion[2]))
        .with_height(text_height);
    mtext.common.layer = layer.to_string();
    mtext.common.linetype = "Continuous".to_string();
    mtext.attachment_point = AttachmentPoint::MiddleCenter;
    mtext.rectangle_width = 0.0;
    mtext
        .common
        .extended_data
        .upsert_record(annotation_record(TAG_KIND_SETBACK, owner));
    EntityType::MText(Box::new(mtext))
}

fn block_line(start: [f64; 2], end: [f64; 2]) -> EntityType {
    let mut line = Line::from_points(
        Vector3::new(start[0], start[1], 0.0),
        Vector3::new(end[0], end[1], 0.0),
    );
    line.common.layer = "0".to_string();
    line.common.color = Color::ByBlock;
    line.common.linetype = "Continuous".to_string();
    EntityType::Line(line)
}

fn block_solid(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> EntityType {
    let mut solid = Solid::triangle(
        Vector3::new(a[0], a[1], 0.0),
        Vector3::new(b[0], b[1], 0.0),
        Vector3::new(c[0], c[1], 0.0),
    );
    solid.common.layer = "0".to_string();
    solid.common.color = Color::ByBlock;
    solid.common.linetype = "Continuous".to_string();
    EntityType::Solid(solid)
}

fn block_circle(radius: f64) -> EntityType {
    let mut circle = Circle::from_center_radius(Vector3::ZERO, radius);
    circle.common.layer = "0".to_string();
    circle.common.color = Color::ByBlock;
    circle.common.linetype = "Continuous".to_string();
    EntityType::Circle(circle)
}

fn block_mtext(pos: [f64; 2], value: &str, height: f64, align: AttachmentPoint) -> EntityType {
    let mut label = MText::with_value(value, Vector3::new(pos[0], pos[1], 0.0)).with_height(height);
    label.common.layer = "0".to_string();
    label.common.color = Color::ByBlock;
    label.common.linetype = "Continuous".to_string();
    label.attachment_point = align;
    label.rectangle_width = 0.0;
    EntityType::MText(Box::new(label))
}

pub fn ensure_north_style_block(
    host: &mut dyn HostApi,
    style: NorthStyle,
) -> Result<String, String> {
    let block_name = style.block_name();
    if host.document().block_records.contains(block_name) {
        return Ok(block_name.to_string());
    }

    let seed_radius = match style {
        NorthStyle::Classic => 0.72,
        NorthStyle::CompassRose => 0.78,
        NorthStyle::Architectural => 0.68,
    };
    let seed = host.add_entity(block_circle(seed_radius));
    if seed.is_null() {
        return Err("Could not create seed geometry for the North block.".to_string());
    }

    host.table_operation(TableOperation::BlockCreate {
        name: block_name.to_string(),
        entities: vec![seed],
        base_point: [0.0, 0.0, 0.0],
        erase_originals: true,
        description: Some(format!("North arrow block ({}) for property lines", style.label_name())),
    })
    .map_err(|err| format!("Could not create North block: {err}"))?;

    let extras: Vec<EntityType> = match style {
        NorthStyle::Classic => vec![
            block_solid([0.0, 0.95], [0.38, -0.35], [0.0, -0.18]),
            block_line([0.0, 0.95], [-0.38, -0.35]),
            block_line([-0.38, -0.35], [0.0, -0.18]),
            block_line([0.0, 0.95], [0.0, -0.92]),
            block_line([-0.92, 0.0], [-0.56, 0.0]),
            block_line([0.56, 0.0], [0.92, 0.0]),
            block_mtext([0.0, 1.12], "N", 0.42, AttachmentPoint::BottomCenter),
        ],
        NorthStyle::CompassRose => {
            let mut e = vec![
                block_circle(0.56),
                // North pointer (right half solid)
                block_solid([0.0, 0.0], [0.0, 1.04], [0.18, 0.18]),
                block_line([0.0, 1.04], [-0.18, 0.18]),
                block_line([0.0, 1.04], [0.18, 0.18]),
                // East pointer (lower half solid)
                block_solid([0.0, 0.0], [0.88, 0.0], [0.18, -0.18]),
                block_line([0.88, 0.0], [0.18, 0.18]),
                block_line([0.88, 0.0], [0.18, -0.18]),
                // South pointer (left half solid)
                block_solid([0.0, 0.0], [0.0, -0.88], [-0.18, -0.18]),
                block_line([0.0, -0.88], [-0.18, -0.18]),
                block_line([0.0, -0.88], [0.18, -0.18]),
                // West pointer (upper half solid)
                block_solid([0.0, 0.0], [-0.88, 0.0], [-0.18, 0.18]),
                block_line([-0.88, 0.0], [-0.18, 0.18]),
                block_line([-0.88, 0.0], [-0.18, -0.18]),
                block_line([0.0, -0.88], [0.0, 1.04]),
                block_line([-0.88, 0.0], [0.88, 0.0]),
                block_mtext([0.0, 1.16], "N", 0.42, AttachmentPoint::BottomCenter),
                block_mtext([0.0, -1.06], "S", 0.24, AttachmentPoint::TopCenter),
                block_mtext([1.06, 0.0], "E", 0.24, AttachmentPoint::MiddleLeft),
                block_mtext([-1.06, 0.0], "W", 0.24, AttachmentPoint::MiddleRight),
            ];
            e.retain(|_| true);
            e
        }
        NorthStyle::Architectural => vec![
            block_solid([0.0, 0.96], [0.34, 0.08], [-0.34, 0.08]),
            block_line([0.0, 0.96], [0.0, -0.90]),
            block_line([-0.86, 0.0], [0.86, 0.0]),
            block_line([-0.14, 0.08], [0.14, 0.08]),
            block_mtext([0.0, 1.10], "N", 0.44, AttachmentPoint::BottomCenter),
        ],
    };
    for entity in extras {
        host.table_operation(TableOperation::BlockEntityAdd {
            block: block_name.to_string(),
            entity,
        })
        .map_err(|err| format!("Could not populate North block geometry: {err}"))?;
    }

    Ok(block_name.to_string())
}

fn north_local_to_world(
    insertion: [f64; 3],
    scale: f64,
    rotation_deg: f64,
    lx: f64,
    ly: f64,
) -> [f64; 3] {
    let rad = rotation_deg.to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let sx = lx * scale;
    let sy = ly * scale;
    [
        insertion[0] + sx * cos_r - sy * sin_r,
        insertion[1] + sx * sin_r + sy * cos_r,
        insertion[2],
    ]
}

fn format_north_offset_angle(offset_deg: f64, unit: AngleUnit) -> String {
    let sign = if offset_deg > 1.0e-6 {
        "+"
    } else if offset_deg < -1.0e-6 {
        "-"
    } else {
        ""
    };
    let mag = offset_deg.abs();
    match unit {
        AngleUnit::DmsBearings => {
            let total_sec = (mag * 3600.0).round() as u64;
            let d = total_sec / 3600;
            let m = (total_sec % 3600) / 60;
            let s = total_sec % 60;
            if s == 0 && m == 0 {
                format!("{sign}{d}°")
            } else if s == 0 {
                format!("{sign}{d}°{m:02}'")
            } else {
                format!("{sign}{d}°{m:02}'{s:02}\"")
            }
        }
        AngleUnit::Gons => {
            let gons = mag * (400.0 / 360.0);
            format!("{sign}{gons:.4}g")
        }
        AngleUnit::AzimuthDeg => format!("{sign}{mag:.2}°"),
    }
}

pub fn north_preview_wires_ex(
    insertion: [f64; 3],
    scale: f64,
    rotation_deg: f64,
    style: NorthStyle,
    dual_north: bool,
    true_north_offset_deg: f64,
) -> Vec<PreviewWire> {
    let xform = |lx: f64, ly: f64| north_local_to_world(insertion, scale, rotation_deg, lx, ly);
    let mut wires = Vec::new();
    let add_circle = |out: &mut Vec<PreviewWire>, r: f64, steps: usize| {
        for i in 0..steps {
            let a0 = (i as f64 / steps as f64) * std::f64::consts::TAU;
            let a1 = ((i + 1) as f64 / steps as f64) * std::f64::consts::TAU;
            out.push(PreviewWire::line(
                xform(r * a0.cos(), r * a0.sin()),
                xform(r * a1.cos(), r * a1.sin()),
                None,
            ));
        }
    };

    match style {
        NorthStyle::Classic => {
            add_circle(&mut wires, 0.72, 16);
            let arrow_pts = [[0.0, 0.95], [0.38, -0.35], [0.0, -0.18], [-0.38, -0.35]];
            for i in 0..arrow_pts.len() {
                let a = arrow_pts[i];
                let b = arrow_pts[(i + 1) % arrow_pts.len()];
                wires.push(PreviewWire::line(xform(a[0], a[1]), xform(b[0], b[1]), None));
            }
            wires.push(PreviewWire::line(xform(0.0, 0.95), xform(0.0, -0.92), None));
            wires.push(PreviewWire::line(xform(-0.92, 0.0), xform(-0.56, 0.0), None));
            wires.push(PreviewWire::line(xform(0.56, 0.0), xform(0.92, 0.0), None));
        }
        NorthStyle::CompassRose => {
            add_circle(&mut wires, 0.78, 18);
            add_circle(&mut wires, 0.56, 14);
            let star = [
                [0.0, 1.04],
                [0.18, 0.18],
                [0.88, 0.0],
                [0.18, -0.18],
                [0.0, -0.88],
                [-0.18, -0.18],
                [-0.88, 0.0],
                [-0.18, 0.18],
            ];
            for i in 0..star.len() {
                let a = star[i];
                let b = star[(i + 1) % star.len()];
                wires.push(PreviewWire::line(xform(a[0], a[1]), xform(b[0], b[1]), None));
            }
            wires.push(PreviewWire::line(xform(0.0, 1.04), xform(0.0, -0.88), None));
            wires.push(PreviewWire::line(xform(-0.88, 0.0), xform(0.88, 0.0), None));
        }
        NorthStyle::Architectural => {
            add_circle(&mut wires, 0.68, 16);
            wires.push(PreviewWire::line(xform(0.0, 0.96), xform(0.34, 0.08), None));
            wires.push(PreviewWire::line(xform(0.34, 0.08), xform(-0.34, 0.08), None));
            wires.push(PreviewWire::line(xform(-0.34, 0.08), xform(0.0, 0.96), None));
            wires.push(PreviewWire::line(xform(0.0, 0.96), xform(0.0, -0.90), None));
            wires.push(PreviewWire::line(xform(-0.86, 0.0), xform(0.86, 0.0), None));
        }
    }

    // Tiny 'N' glyph above tip
    wires.push(PreviewWire::line(xform(-0.14, 1.14), xform(-0.14, 1.50), None));
    wires.push(PreviewWire::line(xform(-0.14, 1.50), xform(0.14, 1.14), None));
    wires.push(PreviewWire::line(xform(0.14, 1.14), xform(0.14, 1.50), None));

    if dual_north {
        // Project North stem extension + True North ray + arc
        wires.push(PreviewWire::line(xform(0.0, 1.60), xform(0.0, 1.98), None));
        let tx = |lx: f64, ly: f64| {
            north_local_to_world(insertion, scale, rotation_deg + true_north_offset_deg, lx, ly)
        };
        wires.push(PreviewWire::line(tx(0.0, 0.84), tx(0.0, 2.02), None));
        wires.push(PreviewWire::line(tx(0.0, 2.02), tx(-0.13, 1.74), None));
        wires.push(PreviewWire::line(tx(0.0, 2.02), tx(0.13, 1.74), None));
        if true_north_offset_deg.abs() >= 0.05 {
            let arc_steps = 12usize;
            for i in 0..arc_steps {
                let f0 = i as f64 / arc_steps as f64;
                let f1 = (i + 1) as f64 / arc_steps as f64;
                let p0 = north_local_to_world(
                    insertion,
                    scale,
                    rotation_deg + true_north_offset_deg * f0,
                    0.0,
                    1.76,
                );
                let p1 = north_local_to_world(
                    insertion,
                    scale,
                    rotation_deg + true_north_offset_deg * f1,
                    0.0,
                    1.76,
                );
                wires.push(PreviewWire::line(p0, p1, None));
            }
        }
    }
    wires
}

pub fn build_north_insert_for_block(
    block_name: &str,
    owner: Option<Handle>,
    insertion: [f64; 3],
    layer: &str,
    scale: f64,
    rotation_deg: f64,
) -> EntityType {
    let mut insert = Insert::new(
        block_name,
        Vector3::new(insertion[0], insertion[1], insertion[2]),
    );
    insert.common.layer = layer.to_string();
    insert.common.linetype = "Continuous".to_string();
    insert.set_x_scale(scale);
    insert.set_y_scale(scale);
    insert.set_z_scale(scale);
    insert.rotation = rotation_deg.to_radians();
    insert
        .common
        .extended_data
        .upsert_record(annotation_record(TAG_KIND_NORTH, owner.unwrap_or(Handle::NULL)));
    EntityType::Insert(insert)
}

/// Builds secondary CAD entities for Dual North mode (Project North vs True North ray,
/// angular arc, and localized N.P. / N.R. angle labels).
pub fn build_dual_north_entities(
    owner: Option<Handle>,
    insertion: [f64; 3],
    layer: &str,
    scale: f64,
    rotation_deg: f64,
    true_north_offset_deg: f64,
    angle_unit: AngleUnit,
    language: OutputLanguage,
) -> Vec<EntityType> {
    let mut out = Vec::new();
    let owner_handle = owner.unwrap_or(Handle::NULL);
    let world_line = |a: [f64; 3], b: [f64; 3]| -> EntityType {
        let mut line = Line::from_points(Vector3::new(a[0], a[1], a[2]), Vector3::new(b[0], b[1], b[2]));
        line.common.layer = layer.to_string();
        line.common.linetype = "Continuous".to_string();
        line.common
            .extended_data
            .upsert_record(annotation_record(TAG_KIND_NORTH, owner_handle));
        EntityType::Line(line)
    };
    let make_label = |pos: [f64; 3], value: String, align: AttachmentPoint| -> EntityType {
        let mut m = MText::with_value(&value, Vector3::new(pos[0], pos[1], pos[2]))
            .with_height((0.28 * scale).max(0.05));
        m.common.layer = layer.to_string();
        m.common.linetype = "Continuous".to_string();
        m.attachment_point = align;
        m.rectangle_width = 0.0;
        m.common
            .extended_data
            .upsert_record(annotation_record(TAG_KIND_NORTH, owner_handle));
        EntityType::MText(Box::new(m))
    };

    // Project North reference ray & label
    let pn0 = north_local_to_world(insertion, scale, rotation_deg, 0.0, 1.60);
    let pn1 = north_local_to_world(insertion, scale, rotation_deg, 0.0, 1.98);
    out.push(world_line(pn0, pn1));
    let pn_lbl_pos = north_local_to_world(insertion, scale, rotation_deg, 0.0, 2.12);
    out.push(make_label(
        pn_lbl_pos,
        language.project_north_short().to_string(),
        AttachmentPoint::MiddleCenter,
    ));

    // True North pointer ray & open arrowhead
    let true_rot = rotation_deg + true_north_offset_deg;
    let tn_start = north_local_to_world(insertion, scale, true_rot, 0.0, 0.84);
    let tn_tip = north_local_to_world(insertion, scale, true_rot, 0.0, 2.02);
    let tn_l = north_local_to_world(insertion, scale, true_rot, -0.13, 1.74);
    let tn_r = north_local_to_world(insertion, scale, true_rot, 0.13, 1.74);
    out.push(world_line(tn_start, tn_tip));
    out.push(world_line(tn_tip, tn_l));
    out.push(world_line(tn_tip, tn_r));

    if true_north_offset_deg.abs() >= 0.05 {
        let mut arc = LwPolyline::new();
        arc.common.layer = layer.to_string();
        arc.common.linetype = "Continuous".to_string();
        arc.elevation = insertion[2];
        arc.is_closed = false;
        let steps = 16usize;
        for i in 0..=steps {
            let frac = i as f64 / steps as f64;
            let p = north_local_to_world(
                insertion,
                scale,
                rotation_deg + true_north_offset_deg * frac,
                0.0,
                1.76,
            );
            arc.add_point(Vector2::new(p[0], p[1]));
        }
        arc.common
            .extended_data
            .upsert_record(annotation_record(TAG_KIND_NORTH, owner_handle));
        out.push(EntityType::LwPolyline(arc));
    }

    let angle_str = format_north_offset_angle(true_north_offset_deg, angle_unit);
    let tn_lbl_pos = north_local_to_world(insertion, scale, true_rot, 0.0, 2.34);
    out.push(make_label(
        tn_lbl_pos,
        format!("{} ({angle_str})", language.true_north_short()),
        AttachmentPoint::MiddleCenter,
    ));

    out
}

/// Builds a live 2D `DialogControl::Sketch` preview for the North arrow dialog,
/// reflecting style, rotation, optional Dual North (Project vs True North), and scale.
#[allow(clippy::too_many_arguments)]
pub fn build_north_dialog_sketch(
    style: NorthStyle,
    rotation_deg: f64,
    dual_north: bool,
    true_north_offset_deg: f64,
    angle_unit: AngleUnit,
    language: OutputLanguage,
    scale: f64,
    width: f32,
    height: f32,
) -> Vec<SketchItem> {
    let mut items = Vec::new();
    items.push(SketchItem::Polyline {
        points: vec![
            [1.0, 1.0],
            [width - 1.0, 1.0],
            [width - 1.0, height - 1.0],
            [1.0, height - 1.0],
        ],
        closed: true,
        color: Some([110, 120, 135]),
    });

    let cx = width as f64 * 0.5;
    let cy = height as f64 * 0.56;
    let px_scale = (height as f64 * (if dual_north { 0.19 } else { 0.27 })).max(18.0);
    let to_screen = |rot_d: f64, lx: f64, ly: f64| -> [f32; 2] {
        let rad = rot_d.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let wx = lx * cos_r - ly * sin_r;
        let wy = lx * sin_r + ly * cos_r;
        [
            (cx + wx * px_scale) as f32,
            (cy - wy * px_scale) as f32,
        ]
    };

    let primary_color = Some([85, 200, 255]);
    let accent_color = Some([245, 185, 75]);
    let add_ring = |out: &mut Vec<SketchItem>, r: f64, color: Option<[u8; 3]>| {
        let steps = 28usize;
        let pts: Vec<[f32; 2]> = (0..steps)
            .map(|i| {
                let a = (i as f64 / steps as f64) * std::f64::consts::TAU;
                to_screen(rotation_deg, r * a.cos(), r * a.sin())
            })
            .collect();
        out.push(SketchItem::Polyline {
            points: pts,
            closed: true,
            color,
        });
    };

    match style {
        NorthStyle::Classic => {
            add_ring(&mut items, 0.72, primary_color);
            items.push(SketchItem::Polyline {
                points: vec![
                    to_screen(rotation_deg, 0.0, 0.95),
                    to_screen(rotation_deg, 0.38, -0.35),
                    to_screen(rotation_deg, 0.0, -0.18),
                    to_screen(rotation_deg, -0.38, -0.35),
                ],
                closed: true,
                color: primary_color,
            });
            // Shaded right wing hatch lines
            for frac in [0.25, 0.5, 0.75] {
                items.push(SketchItem::Line {
                    from: to_screen(rotation_deg, 0.0, 0.95 * (1.0 - frac) - 0.18 * frac),
                    to: to_screen(rotation_deg, 0.38 * frac, 0.95 * (1.0 - frac) - 0.35 * frac),
                    color: primary_color,
                });
            }
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, 0.0, 0.95),
                to: to_screen(rotation_deg, 0.0, -0.92),
                color: primary_color,
            });
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, -0.92, 0.0),
                to: to_screen(rotation_deg, -0.56, 0.0),
                color: primary_color,
            });
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, 0.56, 0.0),
                to: to_screen(rotation_deg, 0.92, 0.0),
                color: primary_color,
            });
        }
        NorthStyle::CompassRose => {
            add_ring(&mut items, 0.78, primary_color);
            add_ring(&mut items, 0.56, Some([130, 155, 185]));
            let star = [
                [0.0, 1.04],
                [0.18, 0.18],
                [0.88, 0.0],
                [0.18, -0.18],
                [0.0, -0.88],
                [-0.18, -0.18],
                [-0.88, 0.0],
                [-0.18, 0.18],
            ];
            items.push(SketchItem::Polyline {
                points: star.iter().map(|p| to_screen(rotation_deg, p[0], p[1])).collect(),
                closed: true,
                color: primary_color,
            });
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, 0.0, 1.04),
                to: to_screen(rotation_deg, 0.0, -0.88),
                color: primary_color,
            });
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, -0.88, 0.0),
                to: to_screen(rotation_deg, 0.88, 0.0),
                color: primary_color,
            });
        }
        NorthStyle::Architectural => {
            add_ring(&mut items, 0.68, primary_color);
            items.push(SketchItem::Polyline {
                points: vec![
                    to_screen(rotation_deg, 0.0, 0.96),
                    to_screen(rotation_deg, 0.34, 0.08),
                    to_screen(rotation_deg, -0.34, 0.08),
                ],
                closed: true,
                color: primary_color,
            });
            for lx in [-0.14, 0.0, 0.14] {
                items.push(SketchItem::Line {
                    from: to_screen(rotation_deg, 0.0, 0.96),
                    to: to_screen(rotation_deg, lx, 0.08),
                    color: primary_color,
                });
            }
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, 0.0, 0.96),
                to: to_screen(rotation_deg, 0.0, -0.90),
                color: primary_color,
            });
            items.push(SketchItem::Line {
                from: to_screen(rotation_deg, -0.86, 0.0),
                to: to_screen(rotation_deg, 0.86, 0.0),
                color: primary_color,
            });
        }
    }

    let n_pt = to_screen(rotation_deg, 0.0, 1.24);
    items.push(SketchItem::Text {
        at: [n_pt[0] - 4.0, n_pt[1] - 5.0],
        text: "N".to_string(),
        size: 11.0,
        color: primary_color,
    });

    if dual_north {
        let true_rot = rotation_deg + true_north_offset_deg;
        items.push(SketchItem::Line {
            from: to_screen(rotation_deg, 0.0, 1.56),
            to: to_screen(rotation_deg, 0.0, 1.98),
            color: primary_color,
        });
        let pn_pt = to_screen(rotation_deg, 0.0, 2.12);
        items.push(SketchItem::Text {
            at: [pn_pt[0] - 9.0, pn_pt[1] - 6.0],
            text: language.project_north_short().to_string(),
            size: 9.5,
            color: primary_color,
        });

        items.push(SketchItem::Line {
            from: to_screen(true_rot, 0.0, 0.84),
            to: to_screen(true_rot, 0.0, 2.02),
            color: accent_color,
        });
        items.push(SketchItem::Polyline {
            points: vec![
                to_screen(true_rot, -0.13, 1.74),
                to_screen(true_rot, 0.0, 2.02),
                to_screen(true_rot, 0.13, 1.74),
            ],
            closed: false,
            color: accent_color,
        });
        if true_north_offset_deg.abs() >= 0.05 {
            let arc_steps = 16usize;
            let arc_pts: Vec<[f32; 2]> = (0..=arc_steps)
                .map(|i| {
                    let frac = i as f64 / arc_steps as f64;
                    to_screen(rotation_deg + true_north_offset_deg * frac, 0.0, 1.76)
                })
                .collect();
            items.push(SketchItem::Polyline {
                points: arc_pts,
                closed: false,
                color: accent_color,
            });
        }
        let tn_pt = to_screen(true_rot, 0.0, 2.26);
        let ang = format_north_offset_angle(true_north_offset_deg, angle_unit);
        items.push(SketchItem::Text {
            at: [tn_pt[0] - 18.0, tn_pt[1] - 6.0],
            text: format!("{} ({ang})", language.true_north_short()),
            size: 9.5,
            color: accent_color,
        });
    }

    items.push(SketchItem::Text {
        at: [10.0, height - 16.0],
        text: format!("Scale: {scale:.2}×  ({} m symbol)", format!("{:.1}", scale * 2.0)),
        size: 9.0,
        color: Some([175, 185, 200]),
    });

    items
}

/// Builds a live 2D `DialogControl::Sketch` preview for a property boundary
/// (and optional inner setback polygon) in screen coordinates (`+Y` down, North up).
pub fn build_dialog_sketch_preview(
    boundary: Option<&Boundary>,
    setback_overlay: Option<(&[[f64; 3]], &[f64])>,
    origin_offset: [f64; 2],
    station_prefix: &str,
    width: f32,
    height: f32,
) -> Vec<SketchItem> {
    let mut items = Vec::new();
    let frame_color = Some([110, 120, 135]);
    items.push(SketchItem::Polyline {
        points: vec![
            [1.0, 1.0],
            [width - 1.0, 1.0],
            [width - 1.0, height - 1.0],
            [1.0, height - 1.0],
        ],
        closed: true,
        color: frame_color,
    });
    // Compact North indicator in top-right corner
    let nx = width - 16.0;
    items.push(SketchItem::Line {
        from: [nx, 24.0],
        to: [nx, 11.0],
        color: Some([140, 195, 245]),
    });
    items.push(SketchItem::Polyline {
        points: vec![[nx - 3.5, 15.0], [nx, 10.5], [nx + 3.5, 15.0]],
        closed: false,
        color: Some([140, 195, 245]),
    });
    items.push(SketchItem::Text {
        at: [nx - 4.0, 25.0],
        text: "N".to_string(),
        size: 9.0,
        color: Some([140, 195, 245]),
    });

    let Some(boundary) = boundary else {
        items.push(SketchItem::Text {
            at: [14.0, height * 0.5 - 6.0],
            text: "Enter segment distances & angles to preview boundary".to_string(),
            size: 11.0,
            color: Some([150, 158, 170]),
        });
        return items;
    };
    if boundary.vertices.len() < 2 {
        return items;
    }

    let pts3: Vec<[f64; 3]> = boundary
        .vertices
        .iter()
        .map(|v| [v.x + origin_offset[0], v.y + origin_offset[1], 0.0])
        .collect();
    let bulges: Vec<f64> = boundary.vertices.iter().map(|v| v.bulge).collect();
    let main_ring = survey::sample_polygon_ring(&pts3, &bulges, boundary.closed, 16);
    if main_ring.len() < 2 {
        return items;
    }

    let setback_ring = setback_overlay.map(|(sp, sb)| survey::sample_polygon_ring(sp, sb, true, 16));

    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &main_ring {
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    if let Some(sr) = &setback_ring {
        for p in sr {
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_y = min_y.min(p[1]);
            max_y = max_y.max(p[1]);
        }
    }

    let pad = 22.0_f64;
    let span_x = (max_x - min_x).max(1.0e-6);
    let span_y = (max_y - min_y).max(1.0e-6);
    let avail_w = (width as f64 - 2.0 * pad - 18.0).max(10.0);
    let avail_h = (height as f64 - 2.0 * pad).max(10.0);
    let scale = (avail_w / span_x).min(avail_h / span_y);
    let draw_w = span_x * scale;
    let draw_h = span_y * scale;
    let left = pad + (avail_w - draw_w) * 0.5;
    let top = pad + (avail_h - draw_h) * 0.5;

    let to_screen = |x: f64, y: f64| -> [f32; 2] {
        [
            (left + (x - min_x) * scale) as f32,
            (top + (max_y - y) * scale) as f32,
        ]
    };

    let main_color = if boundary.closed {
        Some([80, 195, 255])
    } else {
        Some([235, 195, 85])
    };
    let screen_main: Vec<[f32; 2]> = main_ring.iter().map(|p| to_screen(p[0], p[1])).collect();
    items.push(SketchItem::Polyline {
        points: screen_main,
        closed: boundary.closed,
        color: main_color,
    });

    // Draw closing gap indicator in coral-red when traverse is open
    if !boundary.closed && boundary.vertices.len() >= 2 {
        let p_first = to_screen(pts3[0][0], pts3[0][1]);
        let last = pts3.last().unwrap();
        let p_last = to_screen(last[0], last[1]);
        items.push(SketchItem::Line {
            from: p_last,
            to: p_first,
            color: Some([245, 105, 95]),
        });
    }

    // Draw inner setback polygon when provided
    if let Some(sr) = setback_ring {
        if sr.len() >= 3 {
            let screen_sb: Vec<[f32; 2]> = sr.iter().map(|p| to_screen(p[0], p[1])).collect();
            items.push(SketchItem::Polyline {
                points: screen_sb,
                closed: true,
                color: Some([245, 175, 65]),
            });
        }
    }

    // Highlight Station 1 and label vertices (up to 24 to stay legible)
    let p0 = to_screen(pts3[0][0], pts3[0][1]);
    let s = 3.0_f32;
    items.push(SketchItem::Polyline {
        points: vec![
            [p0[0] - s, p0[1] - s],
            [p0[0] + s, p0[1] - s],
            [p0[0] + s, p0[1] + s],
            [p0[0] - s, p0[1] + s],
        ],
        closed: true,
        color: Some([80, 220, 130]),
    });

    if pts3.len() <= 24 {
        for (i, pt) in pts3.iter().enumerate() {
            let sp = to_screen(pt[0], pt[1]);
            items.push(SketchItem::Text {
                at: [sp[0] + 4.0, (sp[1] - 10.0).max(2.0)],
                text: survey::format_station_label(station_prefix, i + 1),
                size: 9.5,
                color: if i == 0 {
                    Some([80, 220, 130])
                } else {
                    Some([200, 210, 225])
                },
            });
        }
    }

    items
}
