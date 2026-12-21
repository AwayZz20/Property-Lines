//! Additional surveying commands (Export & Closure Report, Bowditch Adjustment,
//! Reverse Direction / Station 1, Property Setbacks) and persistent annotation
//! configuration codecs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ocs_plugin_api::dialog::{
    DialogActionResponse, DialogControl, DialogDef, DialogEvent, DialogResponse, DialogRow,
    DialogValue, TableColumnKind, TextStyle,
};
use ocs_plugin_api::host::{CommandStep, Handle, InteractiveCommand};

use crate::drafting::{self, SegmentGeometry};
use crate::survey::{
    self, AngleUnit, AreaUnit, BearingFormat, Boundary, ClosureReport, OutputLanguage,
};
use crate::{table_from_polyline_with_unit, PendingEdit};

const PREVIEW_W: f32 = 430.0;
const PREVIEW_H: f32 = 175.0;

// ---------------------------------------------------------------------------
// Persistent annotation configuration codecs (stored in OPENCAD_PROPERTY_LINES_META)
// ---------------------------------------------------------------------------

fn encode_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '|' => out.push_str("%7C"),
            '=' => out.push_str("%3D"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            other => out.push(other),
        }
    }
    out
}

fn decode_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte as char);
                    i += 3;
                    continue;
                }
            }
        }
        if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct SavedTagConfig {
    pub text_height: f64,
    pub decimals: usize,
    pub unit_suffix: String,
    pub include_tick: bool,
    pub angle_unit: AngleUnit,
    pub label_stations: bool,
    pub station_prefix: String,
}

impl SavedTagConfig {
    pub fn encode(&self) -> String {
        format!(
            "{:.4}|{}|{}|{}|{}|{}|{}",
            self.text_height,
            self.decimals,
            encode_field(&self.unit_suffix),
            usize::from(self.include_tick),
            self.angle_unit.code(),
            usize::from(self.label_stations),
            encode_field(&self.station_prefix),
        )
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let p: Vec<&str> = raw.split('|').collect();
        if p.len() < 5 {
            return None;
        }
        let text_height: f64 = p[0].parse().ok()?;
        let decimals: usize = p[1].parse().ok()?;
        let label_stations = p.get(5).is_some_and(|v| *v != "0");
        let station_prefix = p
            .get(6)
            .map(|v| decode_field(v))
            .unwrap_or_else(|| OutputLanguage::from_host_env().default_station_prefix().to_string());
        Some(Self {
            text_height: text_height.max(0.01),
            decimals: decimals.min(6),
            unit_suffix: decode_field(p[2]),
            include_tick: p[3] != "0",
            angle_unit: AngleUnit::from_code(p[4]),
            label_stations,
            station_prefix,
        })
    }
}

#[derive(Debug, Clone)]
pub struct SavedAreaConfig {
    pub text_height: f64,
    pub decimals: usize,
    pub prefix: String,
    pub primary_unit: AreaUnit,
    pub custom_symbol: String,
    pub secondary_unit: Option<AreaUnit>,
    pub use_grouping: bool,
    pub two_lines: bool,
    pub language: OutputLanguage,
    pub include_perimeter: bool,
    pub perimeter_unit: String,
}

impl SavedAreaConfig {
    pub fn encode(&self) -> String {
        let sec = self.secondary_unit.map(|u| u.code()).unwrap_or("none");
        format!(
            "{:.4}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.text_height,
            self.decimals,
            encode_field(&self.prefix),
            self.primary_unit.code(),
            encode_field(&self.custom_symbol),
            sec,
            usize::from(self.use_grouping),
            usize::from(self.two_lines),
            self.language.code(),
            usize::from(self.include_perimeter),
            encode_field(&self.perimeter_unit),
        )
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let p: Vec<&str> = raw.split('|').collect();
        if p.len() < 8 {
            return None;
        }
        let text_height: f64 = p[0].parse().ok()?;
        let decimals: usize = p[1].parse().ok()?;
        let prefix = decode_field(p[2]);
        let secondary_unit = if p[5].eq_ignore_ascii_case("none") || p[5].is_empty() {
            None
        } else {
            Some(AreaUnit::from_code(p[5]))
        };
        let language = p
            .get(8)
            .map(|c| OutputLanguage::from_code(c))
            .unwrap_or_else(|| OutputLanguage::from_area_prefix_hint(&prefix));
        let include_perimeter = p.get(9).is_some_and(|v| *v != "0");
        let perimeter_unit = p
            .get(10)
            .map(|v| decode_field(v))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ml".to_string());
        Some(Self {
            text_height: text_height.max(0.01),
            decimals: decimals.min(6),
            prefix,
            primary_unit: AreaUnit::from_code(p[3]),
            custom_symbol: decode_field(p[4]),
            secondary_unit,
            use_grouping: p[6] != "0",
            two_lines: p[7] != "0",
            language,
            include_perimeter,
            perimeter_unit,
        })
    }

    pub fn format_area(&self, area_m2: f64) -> String {
        let custom = (!self.custom_symbol.trim().is_empty()).then_some(self.custom_symbol.as_str());
        survey::format_multi_unit_area(
            area_m2,
            self.decimals,
            &self.prefix,
            self.primary_unit,
            custom,
            self.secondary_unit,
            self.use_grouping,
            self.two_lines,
        )
    }

    pub fn format_label(
        &self,
        area_m2: Option<f64>,
        perimeter_m: f64,
        closed: bool,
    ) -> String {
        let perim_suffix = if self.perimeter_unit.trim().is_empty() {
            "ml"
        } else {
            self.perimeter_unit.trim()
        };
        match area_m2 {
            Some(a) => {
                let area_text = self.format_area(a);
                if self.include_perimeter && perimeter_m.is_finite() && perimeter_m > 1.0e-9 {
                    let perim_line = survey::format_perimeter_line(
                        perimeter_m,
                        self.decimals,
                        self.language.perimeter_prefix(),
                        perim_suffix,
                        self.use_grouping,
                    );
                    format!("{area_text}\\P{perim_line}")
                } else {
                    area_text
                }
            }
            None => {
                let prefix = if closed {
                    self.language.perimeter_prefix()
                } else {
                    self.language.length_prefix()
                };
                survey::format_perimeter_line(
                    perimeter_m,
                    self.decimals,
                    prefix,
                    perim_suffix,
                    self.use_grouping,
                )
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct SavedTableConfig {
    pub title: String,
    pub text_height: f64,
    pub decimals: usize,
    pub compact_bearing: bool,
    pub label_stations: bool,
    pub angle_unit: AngleUnit,
    pub include_summary_row: bool,
    pub include_coordinates: bool,
    pub include_curve_column: bool,
    pub language: OutputLanguage,
    pub station_prefix: String,
}

impl SavedTableConfig {
    pub fn encode(&self) -> String {
        format!(
            "{}|{:.4}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            encode_field(&self.title),
            self.text_height,
            self.decimals,
            usize::from(self.compact_bearing),
            usize::from(self.label_stations),
            self.angle_unit.code(),
            usize::from(self.include_summary_row),
            usize::from(self.include_coordinates),
            usize::from(self.include_curve_column),
            self.language.code(),
            encode_field(&self.station_prefix),
        )
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let p: Vec<&str> = raw.split('|').collect();
        if p.len() < 9 {
            return None;
        }
        let text_height: f64 = p[1].parse().ok()?;
        let decimals: usize = p[2].parse().ok()?;
        let title = decode_field(p[0]);
        let language = p.get(9).map(|c| OutputLanguage::from_code(c)).unwrap_or_else(|| {
            if title.eq_ignore_ascii_case("Rumbos y Distancias") {
                OutputLanguage::Spanish
            } else {
                OutputLanguage::from_host_env()
            }
        });
        let station_prefix = p
            .get(10)
            .map(|v| decode_field(v))
            .unwrap_or_else(|| language.default_station_prefix().to_string());
        Some(Self {
            title,
            text_height: text_height.max(0.01),
            decimals: decimals.min(6),
            compact_bearing: p[3] != "0",
            label_stations: p[4] != "0",
            angle_unit: AngleUnit::from_code(p[5]),
            include_summary_row: p[6] != "0",
            include_coordinates: p[7] != "0",
            include_curve_column: p[8] != "0",
            language,
            station_prefix,
        })
    }
}

// ---------------------------------------------------------------------------
// Pending apply structs for new commands
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct PendingExportApply {
    pub csv_path: String,
    pub csv_content: String,
    pub report_txt: Option<(String, String)>,
}

#[derive(Clone)]
pub struct PendingSetbackApply {
    pub owner: Handle,
    pub points: Vec<[f64; 3]>,
    pub bulges: Vec<f64>,
    pub buildable_area_m2: f64,
    pub replace_existing: bool,
    pub label_area: bool,
    pub text_height: f64,
    pub language: OutputLanguage,
}

// ---------------------------------------------------------------------------
// 1. Export CSV & Closure Report Command (PL_EXPORT)
// ---------------------------------------------------------------------------

pub struct ExportReportCommand {
    pub points: Vec<[f64; 3]>,
    pub bulges: Vec<f64>,
    pub closed: bool,
    pub angle_unit: AngleUnit,
    pub language: OutputLanguage,
    pub station_prefix: String,
    pub closure: ClosureReport,
    pub csv_path: String,
    pub save_txt: bool,
    pub error: Option<String>,
    pub active: bool,
    pub pending_export: Arc<Mutex<Option<PendingExportApply>>>,
    pub shared_unit: Arc<Mutex<AngleUnit>>,
    pub shared_language: Arc<Mutex<OutputLanguage>>,
}

impl ExportReportCommand {
    fn build_report(&self) -> String {
        survey::format_technical_report(
            &self.points,
            &self.bulges,
            self.closed,
            self.angle_unit,
            &self.closure,
            self.language,
            &self.station_prefix,
        )
    }

    fn build_csv(&self) -> String {
        table_from_polyline_with_unit(&self.points, &self.bulges, self.closed, self.angle_unit)
    }
}

impl InteractiveCommand for ExportReportCommand {
    fn prompt(&self) -> String {
        "Review closure report or export Property Line CSV (Esc to close):".to_string()
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if !self.active {
            return None;
        }
        let mut dialog = DialogDef::new("Export Property Line CSV & Closure Report")
            .width(680.0)
            .submit_label("Save CSV")
            .cancel_label("Close");
        if let Some(err) = &self.error {
            dialog = dialog.with_control(DialogControl::StyledText {
                text: format!("Export error: {err}"),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        dialog = dialog
            .with_row(DialogRow::new(vec![
                DialogControl::Choice {
                    id: "language".to_string(),
                    label: "Report language".to_string(),
                    options: OutputLanguage::dialog_options(),
                    default_index: self.language.choice_index(),
                },
                DialogControl::Choice {
                    id: "angle_unit".to_string(),
                    label: "Export angle unit".to_string(),
                    options: AngleUnit::dialog_options(),
                    default_index: self.angle_unit.choice_index(),
                },
                DialogControl::Text {
                    id: "station_prefix".to_string(),
                    label: "Station prefix (e.g. E, St., P)".to_string(),
                    default: self.station_prefix.clone(),
                },
            ]))
            .with_control(DialogControl::TextArea {
                id: "report".to_string(),
                label: "Traverse & Closure Report (selectable)".to_string(),
                default: self.build_report(),
                lines: 12,
            })
            .with_control(DialogControl::FilePicker {
                id: "csv_path".to_string(),
                label: "Save CSV file".to_string(),
                default_path: self.csv_path.clone(),
                filter_name: "Property Line CSV".to_string(),
                extensions: vec!["csv".to_string()],
                save: true,
            })
            .with_control(DialogControl::Checkbox {
                id: "save_txt".to_string(),
                label: "Also save technical closure report (.txt) alongside CSV".to_string(),
                default: self.save_txt,
            });
        Some(dialog)
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if !self.active {
            return DialogActionResponse::None;
        }
        let mut updates = HashMap::new();
        let mut changed = false;

        if event.control_id == "language" {
            let next_lang = match event.value {
                Some(DialogValue::Choice { index, .. }) => OutputLanguage::from_choice_index(index),
                _ => self.language,
            };
            self.language = next_lang;
            if let Ok(mut slot) = self.shared_language.lock() {
                *slot = next_lang;
            }
            let current_prefix = match event.current_values.get("station_prefix") {
                Some(DialogValue::Text(s)) => s.clone(),
                _ => self.station_prefix.clone(),
            };
            if OutputLanguage::is_default_station_prefix(&current_prefix) {
                self.station_prefix = next_lang.default_station_prefix().to_string();
                updates.insert(
                    "station_prefix".to_string(),
                    DialogValue::Text(self.station_prefix.clone()),
                );
            } else {
                self.station_prefix = current_prefix;
            }
            changed = true;
        } else if event.control_id == "angle_unit" {
            let next = match event.value {
                Some(DialogValue::Choice { index, .. }) => AngleUnit::from_choice_index(index),
                _ => self.angle_unit,
            };
            self.angle_unit = next;
            if let Ok(mut slot) = self.shared_unit.lock() {
                *slot = next;
            }
            changed = true;
        } else if event.control_id == "station_prefix" {
            if let Some(DialogValue::Text(s)) = event.value {
                self.station_prefix = s;
                changed = true;
            }
        }

        if !changed {
            return DialogActionResponse::None;
        }
        updates.insert("report".to_string(), DialogValue::Text(self.build_report()));
        DialogActionResponse::UpdateValues(updates)
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.active = false;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                if let Some(DialogValue::Choice { index, .. }) = values.get("language") {
                    self.language = OutputLanguage::from_choice_index(*index);
                    if let Ok(mut slot) = self.shared_language.lock() {
                        *slot = self.language;
                    }
                }
                if let Some(DialogValue::Text(s)) = values.get("station_prefix") {
                    self.station_prefix = s.clone();
                }
                if let Some(DialogValue::Choice { index, .. }) = values.get("angle_unit") {
                    self.angle_unit = AngleUnit::from_choice_index(*index);
                    if let Ok(mut slot) = self.shared_unit.lock() {
                        *slot = self.angle_unit;
                    }
                }
                self.save_txt = matches!(values.get("save_txt"), Some(DialogValue::Bool(true)));
                let raw_path = match values.get("csv_path") {
                    Some(DialogValue::Text(p)) => p.trim().to_string(),
                    _ => String::new(),
                };
                self.csv_path = raw_path.clone();
                if raw_path.is_empty() {
                    self.error = Some("Choose a destination .csv file path first.".to_string());
                    return CommandStep::NeedPoint;
                }
                let csv_path = if raw_path.to_ascii_lowercase().ends_with(".csv") {
                    raw_path
                } else {
                    format!("{raw_path}.csv")
                };
                let report_txt = if self.save_txt {
                    let stem = csv_path.strip_suffix(".csv").unwrap_or(&csv_path);
                    Some((format!("{stem}_report.txt"), self.build_report()))
                } else {
                    None
                };
                self.error = None;
                self.active = false;
                if let Ok(mut slot) = self.pending_export.lock() {
                    *slot = Some(PendingExportApply {
                        csv_path,
                        csv_content: self.build_csv(),
                        report_txt,
                    });
                }
                CommandStep::Dispatch("PL_APPLY_EXPORT".to_string())
            }
        }
    }

    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}

// ---------------------------------------------------------------------------
// 2. Bowditch Closure Adjustment Command (PL_ADJUST)
// ---------------------------------------------------------------------------

pub struct BowditchAdjustCommand {
    pub handle: Handle,
    pub origin: [f64; 3],
    pub adjusted_csv: String,
    pub adjusted_boundary: Boundary,
    pub before_report: ClosureReport,
    pub station_prefix: String,
    pub refresh_annotations: bool,
    pub active: bool,
    pub pending_edit: Arc<Mutex<Option<PendingEdit>>>,
}

impl InteractiveCommand for BowditchAdjustCommand {
    fn prompt(&self) -> String {
        "Confirm Bowditch (Compass Rule) closure adjustment (Esc to cancel):".to_string()
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if !self.active {
            return None;
        }
        let after = survey::closure_report_from_boundary(&self.adjusted_boundary);
        let preview_items = drafting::build_dialog_sketch_preview(
            Some(&self.adjusted_boundary),
            None,
            [0.0, 0.0],
            &self.station_prefix,
            PREVIEW_W,
            PREVIEW_H,
        );
        let area_str = after
            .area
            .map(|a| format!("{} m²", survey::format_grouped_number(a, 2, true)))
            .unwrap_or_else(|| "N/A".to_string());
        let dialog = DialogDef::new("Bowditch Closure Adjustment (Compass Rule)")
            .width(500.0)
            .submit_label("Apply Adjustment")
            .cancel_label("Cancel")
            .with_control(DialogControl::StyledText {
                text: format!(
                    "Current Misclosure: dX = {:+.4}, dY = {:+.4} | Gap = {:.4} m ({})",
                    self.before_report.dx_error,
                    self.before_report.dy_error,
                    self.before_report.closure_gap,
                    self.before_report.precision_text(),
                ),
                style: TextStyle::Warning,
                align_h: None,
            })
            .with_control(DialogControl::StyledText {
                text: format!(
                    "After Bowditch Adjustment: Closed | Perimeter = {:.3} m | Area = {area_str}",
                    after.perimeter,
                ),
                style: TextStyle::Success,
                align_h: None,
            })
            .with_control(DialogControl::Sketch {
                id: "preview".to_string(),
                width: PREVIEW_W,
                height: PREVIEW_H,
                items: preview_items,
            })
            .with_control(DialogControl::Checkbox {
                id: "refresh".to_string(),
                label: "Refresh linked tags, area, stations & table".to_string(),
                default: self.refresh_annotations,
            });
        Some(dialog)
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.active = false;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                let refresh = matches!(values.get("refresh"), Some(DialogValue::Bool(true)));
                self.active = false;
                if let Ok(mut slot) = self.pending_edit.lock() {
                    *slot = Some(PendingEdit {
                        handle: self.handle,
                        origin: self.origin,
                        boundary: self.adjusted_boundary.clone(),
                        table_csv: self.adjusted_csv.clone(),
                        refresh_annotations: refresh,
                    });
                }
                CommandStep::Dispatch("PL_APPLY_EDIT".to_string())
            }
        }
    }

    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}

// ---------------------------------------------------------------------------
// 3. Reverse Direction & Set Station 1 Command (PL_REVERSE / PL_START_VERTEX)
// ---------------------------------------------------------------------------

pub struct ReverseDirectionCommand {
    pub handle: Handle,
    pub points: Vec<[f64; 3]>,
    pub bulges: Vec<f64>,
    pub closed: bool,
    pub angle_unit: AngleUnit,
    pub station_prefix: String,
    pub reverse: bool,
    pub start_index: usize,
    pub refresh_annotations: bool,
    pub active: bool,
    pub pending_edit: Arc<Mutex<Option<PendingEdit>>>,
}

impl ReverseDirectionCommand {
    fn preview_geometry(&self) -> (Vec<[f64; 3]>, Vec<f64>, Boundary) {
        let (pts1, bulges1) = if self.closed && self.start_index > 0 {
            survey::rotate_start_vertex(&self.points, &self.bulges, self.start_index)
        } else {
            (self.points.clone(), self.bulges.clone())
        };
        let (pts2, bulges2) = if self.reverse {
            survey::reverse_polyline(&pts1, &bulges1, self.closed)
        } else {
            (pts1, bulges1)
        };
        let boundary = survey::boundary_from_points(&pts2, &bulges2, self.closed);
        (pts2, bulges2, boundary)
    }

    fn summary_text(&self, boundary: &Boundary) -> String {
        let winding = if self.closed && boundary.vertices.len() >= 3 {
            if survey::signed_area(&boundary.vertices) >= 0.0 {
                "Counter-Clockwise (CCW)"
            } else {
                "Clockwise (CW)"
            }
        } else {
            "Open"
        };
        format!(
            "Resulting traversal: {winding} | Station 1 = original Vertex {}",
            self.start_index + 1
        )
    }
}

impl InteractiveCommand for ReverseDirectionCommand {
    fn prompt(&self) -> String {
        "Configure direction reversal or Station 1 vertex (Esc to cancel):".to_string()
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if !self.active {
            return None;
        }
        let (_pts, _bulges, boundary) = self.preview_geometry();
        let preview_items = drafting::build_dialog_sketch_preview(
            Some(&boundary),
            None,
            [0.0, 0.0],
            &self.station_prefix,
            PREVIEW_W,
            PREVIEW_H,
        );
        let mut dialog = DialogDef::new("Reverse Direction & Set Station 1")
            .width(500.0)
            .submit_label("Apply")
            .cancel_label("Cancel")
            .with_control(DialogControl::Label {
                id: "dir_summary".to_string(),
                text: self.summary_text(&boundary),
                align_h: None,
            })
            .with_control(DialogControl::Sketch {
                id: "preview".to_string(),
                width: PREVIEW_W,
                height: PREVIEW_H,
                items: preview_items,
            })
            .with_control(DialogControl::Checkbox {
                id: "reverse".to_string(),
                label: "Reverse traversal direction (CW ↔ CCW)".to_string(),
                default: self.reverse,
            });
        if self.closed && self.points.len() >= 3 {
            let options: Vec<String> = (0..self.points.len())
                .map(|i| {
                    if i == 0 {
                        "Vertex 1 (current start)".to_string()
                    } else {
                        format!("Vertex {}", i + 1)
                    }
                })
                .collect();
            dialog = dialog.with_control(DialogControl::Choice {
                id: "start_vertex".to_string(),
                label: "Station 1 corner".to_string(),
                options,
                default_index: self.start_index.min(self.points.len() - 1),
            });
        }
        dialog = dialog.with_control(DialogControl::Checkbox {
            id: "refresh".to_string(),
            label: "Refresh linked tags, area, stations & table".to_string(),
            default: self.refresh_annotations,
        });
        Some(dialog)
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if !self.active {
            return DialogActionResponse::None;
        }
        if event.control_id != "reverse" && event.control_id != "start_vertex" {
            return DialogActionResponse::None;
        }
        if let Some(DialogValue::Bool(rev)) = event.current_values.get("reverse") {
            self.reverse = *rev;
        }
        if let Some(DialogValue::Choice { index, .. }) = event.current_values.get("start_vertex") {
            self.start_index = (*index).min(self.points.len().saturating_sub(1));
        }
        let (_pts, _bulges, boundary) = self.preview_geometry();
        let preview_items = drafting::build_dialog_sketch_preview(
            Some(&boundary),
            None,
            [0.0, 0.0],
            &self.station_prefix,
            PREVIEW_W,
            PREVIEW_H,
        );
        let mut updates = HashMap::new();
        updates.insert(
            "dir_summary".to_string(),
            DialogValue::Text(self.summary_text(&boundary)),
        );
        updates.insert("preview".to_string(), DialogValue::Sketch(preview_items));
        DialogActionResponse::UpdateValues(updates)
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.active = false;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                if let Some(DialogValue::Bool(rev)) = values.get("reverse") {
                    self.reverse = *rev;
                }
                if let Some(DialogValue::Choice { index, .. }) = values.get("start_vertex") {
                    self.start_index = (*index).min(self.points.len().saturating_sub(1));
                }
                let refresh = matches!(values.get("refresh"), Some(DialogValue::Bool(true)));
                let (new_pts, new_bulges, boundary) = self.preview_geometry();
                let table_csv =
                    table_from_polyline_with_unit(&new_pts, &new_bulges, self.closed, self.angle_unit);
                self.active = false;
                if let Ok(mut slot) = self.pending_edit.lock() {
                    *slot = Some(PendingEdit {
                        handle: self.handle,
                        origin: new_pts[0],
                        boundary,
                        table_csv,
                        refresh_annotations: refresh,
                    });
                }
                CommandStep::Dispatch("PL_APPLY_EDIT".to_string())
            }
        }
    }

    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}

// ---------------------------------------------------------------------------
// 4. Property Setbacks / Retranqueos Command (PL_SETBACK)
// ---------------------------------------------------------------------------

pub struct SetbackCommand {
    pub handle: Handle,
    pub points: Vec<[f64; 3]>,
    pub bulges: Vec<f64>,
    pub original_area_m2: f64,
    pub uniform_dist: f64,
    pub rows: Vec<Vec<String>>,
    pub replace_existing: bool,
    pub label_area: bool,
    pub text_height: f64,
    pub language: OutputLanguage,
    pub station_prefix: String,
    pub error: Option<String>,
    pub active: bool,
    pub pending_setback: Arc<Mutex<Option<PendingSetbackApply>>>,
    pub shared_language: Arc<Mutex<OutputLanguage>>,
}

impl SetbackCommand {
    pub fn build_rows(
        segments: &[SegmentGeometry],
        angle_unit: AngleUnit,
        station_prefix: &str,
        default_setback: f64,
    ) -> Vec<Vec<String>> {
        segments
            .iter()
            .map(|seg| {
                vec![
                    seg.format_station(station_prefix),
                    format!("{:.2}", seg.display_distance()),
                    seg.format_direction(angle_unit, BearingFormat::Compact),
                    format!("{default_setback:.2}"),
                ]
            })
            .collect()
    }

    fn parse_setbacks(rows: &[Vec<String>]) -> Result<Vec<f64>, String> {
        let mut out = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let raw = row.get(3).map(|s| s.trim()).unwrap_or("0");
            let val: f64 = if raw.is_empty() {
                0.0
            } else {
                raw.parse()
                    .map_err(|_| format!("Row {}: setback must be a number >= 0.", i + 1))?
            };
            if !val.is_finite() || val < 0.0 {
                return Err(format!("Row {}: setback cannot be negative.", i + 1));
            }
            out.push(val);
        }
        Ok(out)
    }

    fn compute_preview(
        &self,
        rows: &[Vec<String>],
    ) -> (Vec<ocs_plugin_api::dialog::SketchItem>, String) {
        let outer = survey::boundary_from_points(&self.points, &self.bulges, true);
        let origin = [self.points[0][0], self.points[0][1]];
        match Self::parse_setbacks(rows).and_then(|s| {
            survey::compute_setback_polygon(&self.points, &self.bulges, &s)
        }) {
            Ok((off_pts, off_bulges, buildable)) => {
                let pct = if self.original_area_m2 > 1.0e-9 {
                    (buildable / self.original_area_m2) * 100.0
                } else {
                    0.0
                };
                let items = drafting::build_dialog_sketch_preview(
                    Some(&outer),
                    Some((&off_pts, &off_bulges)),
                    origin,
                    &self.station_prefix,
                    PREVIEW_W,
                    PREVIEW_H,
                );
                let summary = format!(
                    "Parcel: {} m²  |  Buildable: {} m² ({pct:.1}%)",
                    survey::format_grouped_number(self.original_area_m2, 2, true),
                    survey::format_grouped_number(buildable, 2, true),
                );
                (items, summary)
            }
            Err(err) => {
                let items = drafting::build_dialog_sketch_preview(
                    Some(&outer),
                    None,
                    origin,
                    &self.station_prefix,
                    PREVIEW_W,
                    PREVIEW_H,
                );
                (items, format!("Invalid setback: {err}"))
            }
        }
    }
}

impl InteractiveCommand for SetbackCommand {
    fn prompt(&self) -> String {
        "Configure property line setbacks / retranqueos (Esc to cancel):".to_string()
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if !self.active {
            return None;
        }
        let (preview_items, summary) = self.compute_preview(&self.rows);
        let mut dialog = DialogDef::new("Property Line Setbacks (Retranqueos)")
            .width(620.0)
            .submit_label("Create Setback")
            .cancel_label("Cancel");
        if let Some(err) = &self.error {
            dialog = dialog.with_control(DialogControl::StyledText {
                text: format!("Invalid setback: {err}"),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        dialog = dialog
            .with_control(DialogControl::Label {
                id: "setback_summary".to_string(),
                text: summary,
                align_h: None,
            })
            .with_control(DialogControl::Sketch {
                id: "preview".to_string(),
                width: PREVIEW_W,
                height: PREVIEW_H,
                items: preview_items,
            })
            .with_row(DialogRow::new(vec![
                DialogControl::Number {
                    id: "uniform".to_string(),
                    label: "Uniform setback".to_string(),
                    default: self.uniform_dist,
                    min: Some(0.0),
                    max: Some(1000.0),
                    step: Some(0.5),
                },
                DialogControl::Button {
                    id: "apply_uniform".to_string(),
                    label: "Apply to all sides".to_string(),
                    action: None,
                    align_h: None,
                    width: None,
                },
            ]))
            .with_control(DialogControl::TypedTable {
                id: "setbacks".to_string(),
                label: Some("Per-Side Setbacks (drawing units)".to_string()),
                headers: vec![
                    "Station".to_string(),
                    "Length".to_string(),
                    "Direction".to_string(),
                    "Setback".to_string(),
                ],
                rows: self.rows.clone(),
                allow_add: false,
                allow_delete: false,
                columns: vec![
                    TableColumnKind::ReadOnly,
                    TableColumnKind::ReadOnly,
                    TableColumnKind::ReadOnly,
                    TableColumnKind::Text,
                ],
            })
            .column_widths("setbacks", vec![2, 2, 4, 2])
            .with_control(DialogControl::Checkbox {
                id: "replace".to_string(),
                label: "Replace existing setback on this parcel".to_string(),
                default: self.replace_existing,
            })
            .with_control(DialogControl::Checkbox {
                id: "label_area".to_string(),
                label: "Place buildable area label inside setback".to_string(),
                default: self.label_area,
            })
            .with_control(DialogControl::Choice {
                id: "language".to_string(),
                label: "Buildable area label language".to_string(),
                options: OutputLanguage::dialog_options(),
                default_index: self.language.choice_index(),
            });
        Some(dialog)
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if !self.active {
            return DialogActionResponse::None;
        }
        if event.control_id == "language" {
            if let Some(DialogValue::Choice { index, .. }) = event.value {
                let prev_default = self.language.default_station_prefix().to_string();
                self.language = OutputLanguage::from_choice_index(index);
                if let Ok(mut slot) = self.shared_language.lock() {
                    *slot = self.language;
                }
                if self.station_prefix == prev_default
                    || OutputLanguage::is_default_station_prefix(&self.station_prefix)
                {
                    let next_prefix = self.language.default_station_prefix().to_string();
                    self.station_prefix = next_prefix.clone();
                    let segments =
                        drafting::extract_segments(&self.points, &self.bulges, true);
                    for (row, seg) in self.rows.iter_mut().zip(segments.iter()) {
                        if let Some(cell) = row.first_mut() {
                            *cell = seg.format_station(&next_prefix);
                        }
                    }
                    let (items, summary) = self.compute_preview(&self.rows);
                    let mut updates = HashMap::new();
                    updates.insert("setbacks".to_string(), DialogValue::Table(self.rows.clone()));
                    updates.insert("preview".to_string(), DialogValue::Sketch(items));
                    updates.insert("setback_summary".to_string(), DialogValue::Text(summary));
                    return DialogActionResponse::UpdateValues(updates);
                }
            }
            return DialogActionResponse::None;
        }
        if let Some(DialogValue::Number(u)) = event.current_values.get("uniform") {
            if u.is_finite() && *u >= 0.0 {
                self.uniform_dist = *u;
            }
        }
        if let Some(DialogValue::Table(live)) = event.current_values.get("setbacks") {
            self.rows = live.clone();
        }
        if event.control_id == "apply_uniform" {
            let txt = format!("{:.2}", self.uniform_dist);
            for row in &mut self.rows {
                if row.len() > 3 {
                    row[3] = txt.clone();
                }
            }
            let (items, summary) = self.compute_preview(&self.rows);
            let mut updates = HashMap::new();
            updates.insert("setbacks".to_string(), DialogValue::Table(self.rows.clone()));
            updates.insert("preview".to_string(), DialogValue::Sketch(items));
            updates.insert("setback_summary".to_string(), DialogValue::Text(summary));
            return DialogActionResponse::UpdateValues(updates);
        }
        if event.control_id == "setbacks" {
            let (items, summary) = self.compute_preview(&self.rows);
            let mut updates = HashMap::new();
            updates.insert("preview".to_string(), DialogValue::Sketch(items));
            updates.insert("setback_summary".to_string(), DialogValue::Text(summary));
            return DialogActionResponse::UpdateValues(updates);
        }
        DialogActionResponse::None
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.active = false;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                if let Some(DialogValue::Choice { index, .. }) = values.get("language") {
                    self.language = OutputLanguage::from_choice_index(*index);
                    if let Ok(mut slot) = self.shared_language.lock() {
                        *slot = self.language;
                    }
                }
                if let Some(DialogValue::Number(u)) = values.get("uniform") {
                    if u.is_finite() && *u >= 0.0 {
                        self.uniform_dist = *u;
                    }
                }
                if let Some(DialogValue::Table(live)) = values.get("setbacks") {
                    self.rows = live.clone();
                }
                self.replace_existing =
                    matches!(values.get("replace"), Some(DialogValue::Bool(true)) | None);
                self.label_area = matches!(values.get("label_area"), Some(DialogValue::Bool(true)));

                match Self::parse_setbacks(&self.rows).and_then(|s| {
                    survey::compute_setback_polygon(&self.points, &self.bulges, &s)
                }) {
                    Ok((off_pts, off_bulges, buildable_area_m2)) => {
                        self.error = None;
                        self.active = false;
                        if let Ok(mut slot) = self.pending_setback.lock() {
                            *slot = Some(PendingSetbackApply {
                                owner: self.handle,
                                points: off_pts,
                                bulges: off_bulges,
                                buildable_area_m2,
                                replace_existing: self.replace_existing,
                                label_area: self.label_area,
                                text_height: self.text_height,
                                language: self.language,
                            });
                        }
                        CommandStep::Dispatch("PL_APPLY_SETBACK".to_string())
                    }
                    Err(err) => {
                        self.error = Some(err);
                        CommandStep::NeedPoint
                    }
                }
            }
        }
    }

    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}
