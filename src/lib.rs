mod drafting;
mod survey;
mod tools;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use drafting::{
    ensure_property_line_layer, extract_polyline, make_property_polyline, read_table, table_record,
    XDATA_APP, XDATA_META_APP,
};
use ocs_plugin_api::dialog::{
    DialogActionResponse, DialogControl, DialogDef, DialogEvent, DialogResponse, DialogRow,
    DialogValue, TableColumnKind, TextStyle,
};
use ocs_plugin_api::host::acadrust::LwPolyline;
use ocs_plugin_api::host::{
    BuiltinPlugin, CommandStep, EntityType, Handle, HostApi, InteractiveCommand, PreviewWire,
};
use ocs_plugin_api::manifest::{ApiVersion, PluginManifest};
use ocs_plugin_api::ribbon::{CadModule, IconKind, ModuleEvent, RibbonGroup, RibbonItem, ToolDef};

const TABLE_HEADER: &str = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n";
const GONS_TABLE_HEADER: &str = "Distance,Gons,Type,Radius,L/R\n";
const AZIMUTH_DEG_TABLE_HEADER: &str = "Distance,Azimuth (deg),Type,Radius,L/R\n";
const DIALOG_TABLE_ID: &str = "segments";
const DIALOG_CLOSE_ID: &str = "close";
const DIALOG_ANGLE_UNIT_ID: &str = "angle_unit";
const DIALOG_PREVIEW_ID: &str = "preview";
const DIALOG_SUMMARY_ID: &str = "live_summary";
const DIALOG_BOWDITCH_ID: &str = "bowditch";
const DIALOG_REFRESH_ID: &str = "refresh_ann";
const DIALOG_WIDTH: f32 = 880.0;
const TABLE_PREVIEW_W: f32 = 460.0;
const TABLE_PREVIEW_H: f32 = 165.0;

const DECLARATIONS_JSON: &str = r#"{
  "context_menu": [
    { "id": "pl_edit", "label": "Edit Property Line Table" },
    { "id": "pl_tag", "label": "Tag Segments" },
    { "id": "pl_area", "label": "Label Area" },
    { "id": "pl_table", "label": "Insert Data Table" },
    { "id": "pl_refresh", "label": "Refresh Linked Annotations" },
    { "id": "pl_reverse", "label": "Reverse Direction (CW/CCW)" },
    { "id": "pl_start", "label": "Set Station 1 Corner" },
    { "id": "pl_setback", "label": "Create Setback (Retranqueo)" },
    { "id": "pl_adjust", "label": "Adjust Closure (Bowditch)" },
    { "id": "pl_export", "label": "Export CSV / Closure Report" }
  ],
  "xdata_properties": [
    {
      "app": "OPENCAD_PROPERTY_LINES_META",
      "title": "Property Line",
      "separator": "=",
      "rows": [
        { "key": "status", "label": "Status" },
        { "key": "vertices", "label": "Vertices" },
        { "key": "perimeter", "label": "Perimeter" },
        { "key": "area_m2", "label": "Area (m²)" },
        { "key": "area_ha", "label": "Area (ha)" },
        { "key": "closure_gap", "label": "Closure Gap" },
        { "key": "precision", "label": "Precision" },
        { "key": "angle_unit", "label": "Angle Unit" }
      ]
    }
  ]
}"#;

static MANIFEST: PluginManifest = PluginManifest {
    id: "opencad.property_lines",
    name: "Property Lines",
    version: env!("CARGO_PKG_VERSION"),
    description: "Create, sketch, adjust, setback, tag, schedule, and export parametric property lines",
    api_version: ApiVersion::CURRENT,
    ribbon_order: 60,
    xdata_apps: &[XDATA_APP, XDATA_META_APP],
    command_prefixes: &["PL_"],
};

struct PropertyLinesModule;

impl CadModule for PropertyLinesModule {
    fn id(&self) -> &'static str {
        "property_lines"
    }
    fn title(&self) -> &'static str {
        "Property Lines"
    }
    fn ribbon_groups(&self) -> &[RibbonGroup] {
        static GROUPS: OnceLock<Vec<RibbonGroup>> = OnceLock::new();
        GROUPS.get_or_init(|| {
            vec![
                RibbonGroup {
                    title: "Create",
                    tools: vec![
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_CREATE",
                            label: "Property Line",
                            icon: IconKind::Svg(include_bytes!("../icons/property_line.svg")),
                            event: ModuleEvent::Command("PL_CREATE".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_TABLE_MODE",
                            label: "By Bearings",
                            icon: IconKind::Svg(include_bytes!("../icons/table_entry.svg")),
                            event: ModuleEvent::Command("PL_TABLE_MODE".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_SKETCH",
                            label: "Sketch",
                            icon: IconKind::Svg(include_bytes!("../icons/sketch.svg")),
                            event: ModuleEvent::Command("PL_SKETCH".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_SKETCH_RECT",
                            label: "Rectangle",
                            icon: IconKind::Svg(include_bytes!("../icons/rectangle.svg")),
                            event: ModuleEvent::Command("PL_SKETCH_RECT".to_string()),
                        }),
                    ],
                },
                RibbonGroup {
                    title: "Annotate",
                    tools: vec![
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_TAG",
                            label: "Tag Segments",
                            icon: IconKind::Svg(include_bytes!("../icons/tag_segments.svg")),
                            event: ModuleEvent::Command("PL_TAG".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_AREA",
                            label: "Area (m²)",
                            icon: IconKind::Svg(include_bytes!("../icons/area_label.svg")),
                            event: ModuleEvent::Command("PL_AREA".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_TABLE",
                            label: "Data Table",
                            icon: IconKind::Svg(include_bytes!("../icons/data_table.svg")),
                            event: ModuleEvent::Command("PL_TABLE".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_NORTH",
                            label: "North",
                            icon: IconKind::Svg(include_bytes!("../icons/north_arrow.svg")),
                            event: ModuleEvent::Command("PL_NORTH".to_string()),
                        }),
                    ],
                },
                RibbonGroup {
                    title: "Modify",
                    tools: vec![
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_EDIT",
                            label: "Edit Table",
                            icon: IconKind::Svg(include_bytes!("../icons/edit_table.svg")),
                            event: ModuleEvent::Command("PL_EDIT".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_ADJUST",
                            label: "Bowditch",
                            icon: IconKind::Svg(include_bytes!("../icons/adjust_bowditch.svg")),
                            event: ModuleEvent::Command("PL_ADJUST".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_REVERSE",
                            label: "Reverse / St.1",
                            icon: IconKind::Svg(include_bytes!("../icons/reverse_direction.svg")),
                            event: ModuleEvent::Command("PL_REVERSE".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_SETBACK",
                            label: "Setback",
                            icon: IconKind::Svg(include_bytes!("../icons/setback.svg")),
                            event: ModuleEvent::Command("PL_SETBACK".to_string()),
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_REFRESH",
                            label: "Refresh Tags",
                            icon: IconKind::Svg(include_bytes!("../icons/refresh_annotations.svg")),
                            event: ModuleEvent::Command("PL_REFRESH".to_string()),
                        }),
                    ],
                },
                RibbonGroup {
                    title: "Data",
                    tools: vec![
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_IMPORT",
                            label: "Import CSV",
                            icon: IconKind::Svg(include_bytes!("../icons/import_csv.svg")),
                            event: ModuleEvent::PluginFileDialog {
                                command: "PL_IMPORT".to_string(),
                                title: "Select Property Line CSV".to_string(),
                                filter_name: "Property Line CSV".to_string(),
                                extensions: vec!["csv".to_string()],
                            },
                        }),
                        RibbonItem::LargeTool(ToolDef {
                            id: "PL_EXPORT",
                            label: "Export / Report",
                            icon: IconKind::Svg(include_bytes!("../icons/export_csv.svg")),
                            event: ModuleEvent::Command("PL_EXPORT".to_string()),
                        }),
                    ],
                },
            ]
        })
    }
}

pub(crate) struct PendingEdit {
    pub handle: Handle,
    pub origin: [f64; 3],
    pub boundary: survey::Boundary,
    pub table_csv: String,
    pub refresh_annotations: bool,
}

#[derive(Clone)]
struct PendingTagApply {
    handle: Handle,
    text_height: f64,
    decimals: usize,
    unit_suffix: String,
    include_tick: bool,
    label_stations: bool,
    station_prefix: String,
    replace_existing: bool,
    angle_unit: survey::AngleUnit,
}

#[derive(Clone)]
struct PendingTableApply {
    handle: Handle,
    insertion: [f64; 3],
    title: String,
    text_height: f64,
    decimals: usize,
    compact_bearing: bool,
    label_stations: bool,
    replace_existing: bool,
    include_summary_row: bool,
    include_coordinates: bool,
    include_curve_column: bool,
    angle_unit: survey::AngleUnit,
    language: survey::OutputLanguage,
    station_prefix: String,
}

#[derive(Clone)]
struct PendingAreaApply {
    handle: Handle,
    insertion: [f64; 3],
    text: String,
    text_height: f64,
    replace_existing: bool,
    saved_cfg: tools::SavedAreaConfig,
}

#[derive(Clone)]
struct PendingNorthApply {
    owner: Option<Handle>,
    insertion: [f64; 3],
    scale: f64,
    rotation_deg: f64,
    style: survey::NorthStyle,
    dual_north: bool,
    true_north_offset_deg: f64,
    angle_unit: survey::AngleUnit,
    language: survey::OutputLanguage,
    replace_existing: bool,
}

struct PropertyLinesPlugin {
    pending_edit: Arc<Mutex<Option<PendingEdit>>>,
    pending_pick: Arc<Mutex<Vec<Handle>>>,
    pending_tag: Arc<Mutex<Option<PendingTagApply>>>,
    pending_table: Arc<Mutex<Option<PendingTableApply>>>,
    pending_area: Arc<Mutex<Option<PendingAreaApply>>>,
    pending_north: Arc<Mutex<Option<PendingNorthApply>>>,
    pending_export: Arc<Mutex<Option<tools::PendingExportApply>>>,
    pending_setback: Arc<Mutex<Option<tools::PendingSetbackApply>>>,
    angle_unit: Arc<Mutex<survey::AngleUnit>>,
    language: Arc<Mutex<survey::OutputLanguage>>,
}

impl Default for PropertyLinesPlugin {
    fn default() -> Self {
        Self {
            pending_edit: Arc::new(Mutex::new(None)),
            pending_pick: Arc::new(Mutex::new(Vec::new())),
            pending_tag: Arc::new(Mutex::new(None)),
            pending_table: Arc::new(Mutex::new(None)),
            pending_area: Arc::new(Mutex::new(None)),
            pending_north: Arc::new(Mutex::new(None)),
            pending_export: Arc::new(Mutex::new(None)),
            pending_setback: Arc::new(Mutex::new(None)),
            angle_unit: Arc::new(Mutex::new(survey::AngleUnit::default())),
            language: Arc::new(Mutex::new(survey::OutputLanguage::from_host_env())),
        }
    }
}

impl BuiltinPlugin for PropertyLinesPlugin {
    fn manifest(&self) -> &'static PluginManifest {
        &MANIFEST
    }
    fn ribbon(&self) -> Box<dyn CadModule> {
        Box::new(PropertyLinesModule)
    }
    fn declarations(&self) -> Option<&'static str> {
        Some(DECLARATIONS_JSON)
    }

    fn dispatch(&self, host: &mut dyn HostApi, command: &str) -> bool {
        let trimmed = command.trim();
        if trimmed.eq_ignore_ascii_case("PL_CREATE") {
            let layer = ensure_property_line_layer(host);
            let unit = self.current_angle_unit();
            host.start_interactive(Box::new(ChooseCreationModeCommand::new(
                layer,
                unit,
                Arc::clone(&self.angle_unit),
            )));
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_TABLE_MODE") {
            let header = header_for_angle_unit(self.current_angle_unit());
            return self.create_from_table(host, header);
        }
        if trimmed.eq_ignore_ascii_case("PL_SKETCH") {
            let layer = ensure_property_line_layer(host);
            let unit = self.current_angle_unit();
            host.start_interactive(Box::new(SketchBoundary::new(layer, unit)));
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_SKETCH_RECT") {
            let layer = ensure_property_line_layer(host);
            let unit = self.current_angle_unit();
            host.start_interactive(Box::new(SketchRectBoundary::new(layer, unit)));
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_IMPORT") {
            host.push_info("Choose Import CSV and select a bearings and distances table.");
            return true;
        }
        if trimmed.len() >= 10 && trimmed[..10].eq_ignore_ascii_case("PL_IMPORT ") {
            let path = trimmed[10..].trim().trim_matches('"');
            if path.is_empty() {
                host.push_info("Choose Import CSV and select a bearings and distances table.");
                return true;
            }
            return match std::fs::read_to_string(path) {
                Ok(csv) => self.create_from_table(host, &csv),
                Err(error) => {
                    host.push_error(&format!("Could not read {}: {error}", path));
                    true
                }
            };
        }
        if trimmed.eq_ignore_ascii_case("PL_EXPORT") {
            self.export_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_EXPORT_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_export_dialog(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_EXPORT") {
            self.apply_pending_export(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_ADJUST") {
            self.adjust_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_ADJUST_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_bowditch_dialog(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_REVERSE") {
            self.reverse_selected(host, true);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_REVERSE_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_reverse_dialog(host, handle, true);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_START_VERTEX") {
            self.reverse_selected(host, false);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_START_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_reverse_dialog(host, handle, false);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_SETBACK") {
            self.setback_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_SETBACK_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_setback_dialog(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_SETBACK") {
            self.apply_pending_setback(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_REFRESH") {
            self.refresh_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_REFRESH_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.refresh_annotations_for_handle(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_EDIT") {
            self.edit_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_EDIT_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.edit_handle(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_EDIT") {
            self.apply_pending_edit(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_TAG") {
            self.tag_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_TAG_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_tag_dialog(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_TAG") {
            self.apply_pending_tag(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_TABLE") {
            self.schedule_table_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_TABLE_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_schedule_table(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_TABLE") {
            self.apply_pending_table(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_AREA") {
            self.area_label_selected(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_AREA_PICKED") {
            let handles = self.take_pending_picks();
            if let Some(&handle) = handles.first() {
                self.start_area_label(host, handle);
            }
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_AREA") {
            self.apply_pending_area(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_NORTH") {
            self.start_north_arrow(host);
            return true;
        }
        if trimmed.eq_ignore_ascii_case("PL_APPLY_NORTH") {
            self.apply_pending_north(host);
            return true;
        }
        false
    }

    fn on_double_click(
        &mut self,
        host: &mut dyn HostApi,
        handle: Handle,
        _point: [f64; 3],
    ) -> bool {
        let is_property_line = host
            .document()
            .get_entity(handle)
            .and_then(|e| read_table(e.common().extended_data.get_record(XDATA_APP)))
            .is_some();
        if !is_property_line {
            return false;
        }
        self.edit_handle(host, handle);
        true
    }

    fn on_context_menu(&mut self, host: &mut dyn HostApi, id: &str, handles: &[Handle]) -> bool {
        let Some(target) = self.resolve_parcel_handle(host, handles) else {
            return false;
        };
        match id {
            "pl_edit" => self.edit_handle(host, target),
            "pl_tag" => self.start_tag_dialog(host, target),
            "pl_area" => self.start_area_label(host, target),
            "pl_table" => self.start_schedule_table(host, target),
            "pl_refresh" => self.refresh_annotations_for_handle(host, target),
            "pl_reverse" => self.start_reverse_dialog(host, target, true),
            "pl_start" => self.start_reverse_dialog(host, target, false),
            "pl_setback" => self.start_setback_dialog(host, target),
            "pl_adjust" => self.start_bowditch_dialog(host, target),
            "pl_export" => self.start_export_dialog(host, target),
            _ => return false,
        }
        true
    }
}

impl PropertyLinesPlugin {
    fn current_angle_unit(&self) -> survey::AngleUnit {
        self.angle_unit
            .lock()
            .ok()
            .map(|u| *u)
            .unwrap_or(survey::AngleUnit::DmsBearings)
    }

    fn resolve_north_context(
        &self,
        host: &dyn HostApi,
    ) -> (
        Option<Handle>,
        f64,
        survey::AngleUnit,
        survey::OutputLanguage,
    ) {
        let selection = host.selection();
        if let Some(handle) = self.resolve_parcel_handle(host, &selection) {
            if let Some(entity) = host.document().get_entity(handle) {
                if let Ok((points, _, _)) = extract_polyline(entity) {
                    let scale = drafting::default_north_scale(&points);
                    let unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
                        .map(|csv| survey::csv_angle_unit(&csv))
                        .unwrap_or_else(|| self.current_angle_unit());
                    let lang = self.language_for_entity(entity);
                    return (Some(handle), scale, unit, lang);
                }
            }
        }
        let mut combined_points = Vec::new();
        let mut first_parcel: Option<(Handle, survey::AngleUnit, survey::OutputLanguage)> = None;
        for entity in host.document().entities() {
            let rec = entity.common().extended_data.get_record(XDATA_APP);
            let Some(csv) = read_table(rec) else {
                continue;
            };
            if let Ok((points, _, _)) = extract_polyline(entity) {
                if first_parcel.is_none() {
                    first_parcel = Some((
                        entity.common().handle,
                        survey::csv_angle_unit(&csv),
                        self.language_for_entity(entity),
                    ));
                }
                combined_points.extend(points);
            }
        }
        if let Some((handle, unit, lang)) = first_parcel {
            let scale = drafting::default_north_scale(&combined_points);
            return (Some(handle), scale, unit, lang);
        }
        (
            None,
            1.0,
            self.current_angle_unit(),
            self.current_language(),
        )
    }

    fn current_language(&self) -> survey::OutputLanguage {
        self.language
            .lock()
            .ok()
            .map(|l| *l)
            .unwrap_or_else(survey::OutputLanguage::from_host_env)
    }

    fn language_for_entity(&self, entity: &EntityType) -> survey::OutputLanguage {
        let meta = entity.common().extended_data.get_record(XDATA_META_APP);
        drafting::read_meta_value(meta, "cfg_table")
            .and_then(tools::SavedTableConfig::decode)
            .map(|c| c.language)
            .unwrap_or_else(|| self.current_language())
    }

    fn station_prefix_for_entity(&self, entity: &EntityType) -> String {
        let meta = entity.common().extended_data.get_record(XDATA_META_APP);
        if let Some(tbl) = drafting::read_meta_value(meta, "cfg_table")
            .and_then(tools::SavedTableConfig::decode)
        {
            return tbl.station_prefix;
        }
        if let Some(tag) = drafting::read_meta_value(meta, "cfg_tag")
            .and_then(tools::SavedTagConfig::decode)
            .filter(|c| c.label_stations)
        {
            return tag.station_prefix;
        }
        self.current_language().default_station_prefix().to_string()
    }

    fn take_pending_picks(&self) -> Vec<Handle> {
        self.pending_pick
            .lock()
            .ok()
            .map(|mut slot| std::mem::take(&mut *slot))
            .unwrap_or_default()
    }

    fn create_from_table(&self, host: &mut dyn HostApi, initial: &str) -> bool {
        let layer = ensure_property_line_layer(host);
        host.start_interactive(Box::new(new_place_boundary(
            initial,
            layer,
            Arc::clone(&self.angle_unit),
        )));
        true
    }

    fn edit_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline to edit:",
                    "PL_EDIT_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.edit_handle(host, *handle),
            _ => host.push_error("Select a single polyline, then click Edit Table."),
        }
    }

    fn edit_handle(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists in the drawing.");
            return;
        };
        if host
            .document()
            .layers
            .get(&entity.common().layer)
            .is_some_and(|layer| layer.is_locked())
        {
            host.push_error(&format!(
                "Layer '{}' is locked; unlock it before editing the property line.",
                entity.common().layer
            ));
            return;
        }
        let (points, bulges, was_closed) = match extract_polyline(&entity) {
            Ok(geometry) => geometry,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let fallback_unit = self.current_angle_unit();
        let saved_csv = read_table(entity.common().extended_data.get_record(XDATA_APP));
        let csv = match saved_csv {
            Some(ref saved) if xdata_matches_geometry(saved, &points, &bulges, was_closed) => {
                saved.clone()
            }
            Some(ref saved) => {
                let unit = survey::csv_angle_unit(saved);
                host.push_info(
                    "Polyline geometry changed since last table edit; regenerated survey table from current geometry.",
                );
                table_from_polyline_with_unit(&points, &bulges, was_closed, unit)
            }
            None => table_from_polyline_with_unit(&points, &bulges, was_closed, fallback_unit),
        };
        let (angle_unit, rows, close_polygon) = csv_to_dialog_rows_with_unit(&csv);
        let has_linked = self.has_any_linked_annotations(host, handle);
        if let Ok(mut slot) = self.pending_edit.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(EditBoundary {
            handle,
            origin: points[0],
            rows,
            close_polygon,
            angle_unit,
            refresh_annotations: has_linked,
            show_refresh_option: has_linked,
            error: None,
            active: true,
            pending_edit: Arc::clone(&self.pending_edit),
            shared_unit: Arc::clone(&self.angle_unit),
        }));
    }

    fn apply_pending_edit(&self, host: &mut dyn HostApi) {
        let pending = self.pending_edit.lock().ok().and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        let Some(entity) = host.document().get_entity(pending.handle).cloned() else {
            host.push_error("The selected entity no longer exists in the drawing.");
            return;
        };
        if host
            .document()
            .layers
            .get(&entity.common().layer)
            .is_some_and(|layer| layer.is_locked())
        {
            host.push_error(&format!(
                "Layer '{}' is locked; unlock it before editing the property line.",
                entity.common().layer
            ));
            return;
        }
        let mut updated = LwPolyline::new();
        updated.common = entity.common().clone();
        updated.common.raw_record = None;
        updated.common.graphic_data = None;
        updated.elevation = pending.origin[2];
        updated.is_closed = pending.boundary.closed;
        for vertex in &pending.boundary.vertices {
            updated.add_point_with_bulge(
                ocs_plugin_api::host::acadrust::Vector2::new(
                    pending.origin[0] + vertex.x,
                    pending.origin[1] + vertex.y,
                ),
                vertex.bulge,
            );
        }
        let record = table_record(&pending.table_csv);
        let unit = survey::csv_angle_unit(&pending.table_csv);
        let meta_record = drafting::build_meta_record(
            &pending.boundary,
            unit,
            entity.common().extended_data.get_record(XDATA_META_APP),
        );
        updated.common.extended_data.upsert_record(record.clone());
        updated.common.extended_data.upsert_record(meta_record.clone());
        host.begin_undo_group("Edit Property Line Table");
        let updated_ok = host.update_entity(EntityType::LwPolyline(updated));
        if updated_ok {
            let xdata_ok = host.write_record(pending.handle, record);
            let _ = host.write_record(pending.handle, meta_record);
            if pending.refresh_annotations {
                let refreshed = self.refresh_linked_annotations_in_undo(host, pending.handle);
                if refreshed > 0 {
                    host.push_info(&format!("Refreshed {refreshed} linked annotation group(s)."));
                }
            }
            host.bump_geometry();
            host.set_dirty();
            host.push_info(&format_boundary_summary(&pending.boundary));
            if xdata_ok {
                host.push_info("Geometry and parameter table updated.");
            } else {
                host.push_error(
                    "Geometry updated, but the parameter table XDATA could not be saved (table may exceed DWG 32 KB XDATA limit).",
                );
            }
        } else {
            host.push_error("Open CAD Studio could not update the selected polyline.");
        }
        host.end_undo_group();
    }

    fn tag_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline to tag segments:",
                    "PL_TAG_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_tag_dialog(host, *handle),
            _ => host.push_error("Select a single polyline, then click Tag Segments."),
        }
    }

    fn start_tag_dialog(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let segments = drafting::extract_segments(&points, &bulges, closed);
        if segments.is_empty() {
            host.push_error("The selected polyline has no non-zero segments to tag.");
            return;
        }
        let default_height = drafting::default_annotation_height(&points);
        let default_unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
            .map(|csv| survey::csv_angle_unit(&csv))
            .unwrap_or_else(|| self.current_angle_unit());
        let saved = drafting::read_meta_value(
            entity.common().extended_data.get_record(XDATA_META_APP),
            "cfg_tag",
        )
        .and_then(tools::SavedTagConfig::decode);
        let lang = self.language_for_entity(&entity);
        let has_stations =
            drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_stations());
        if let Ok(mut slot) = self.pending_tag.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(TagOptionsCommand {
            handle,
            text_height: saved.as_ref().map(|c| c.text_height).unwrap_or(default_height),
            unit_suffix: saved
                .as_ref()
                .map(|c| c.unit_suffix.clone())
                .unwrap_or_else(|| "m".to_string()),
            decimals: saved.as_ref().map(|c| c.decimals).unwrap_or(2),
            include_tick: saved.as_ref().map(|c| c.include_tick).unwrap_or(true),
            label_stations: saved
                .as_ref()
                .map(|c| c.label_stations)
                .unwrap_or(has_stations),
            station_prefix: saved
                .as_ref()
                .map(|c| c.station_prefix.clone())
                .unwrap_or_else(|| self.station_prefix_for_entity(&entity)),
            language: lang,
            replace_existing: true,
            angle_unit: saved.as_ref().map(|c| c.angle_unit).unwrap_or(default_unit),
            error: None,
            active: true,
            pending_tag: Arc::clone(&self.pending_tag),
            shared_unit: Arc::clone(&self.angle_unit),
            shared_language: Arc::clone(&self.language),
        }));
    }

    fn apply_pending_tag(&self, host: &mut dyn HostApi) {
        let pending = self.pending_tag.lock().ok().and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        let Some(entity) = host.document().get_entity(pending.handle).cloned() else {
            host.push_error("The target polyline no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let segments = drafting::extract_segments(&points, &bulges, closed);
        if segments.is_empty() {
            host.push_error("No segments to tag.");
            return;
        }
        let layer = if entity.common().layer.trim().is_empty() {
            ensure_property_line_layer(host)
        } else {
            entity.common().layer.clone()
        };
        let mut new_entities = drafting::build_segment_tag_entities(
            pending.handle,
            &segments,
            &layer,
            pending.text_height,
            pending.decimals,
            &pending.unit_suffix,
            pending.include_tick,
            pending.angle_unit,
        );
        if pending.label_stations {
            new_entities.extend(drafting::build_vertex_station_labels(
                pending.handle,
                &points,
                &bulges,
                closed,
                &segments,
                &layer,
                pending.text_height,
                &pending.station_prefix,
            ));
        }
        let boundary = survey::boundary_from_points(&points, &bulges, closed);
        let cfg = tools::SavedTagConfig {
            text_height: pending.text_height,
            decimals: pending.decimals,
            unit_suffix: pending.unit_suffix.clone(),
            include_tick: pending.include_tick,
            angle_unit: pending.angle_unit,
            label_stations: pending.label_stations,
            station_prefix: pending.station_prefix.clone(),
        };
        let meta = drafting::upsert_meta_kv(
            entity.common().extended_data.get_record(XDATA_META_APP),
            &boundary,
            pending.angle_unit,
            "cfg_tag",
            &cfg.encode(),
        );
        host.begin_undo_group("Tag Property Line Segments");
        if pending.replace_existing {
            drafting::remove_existing_annotations(
                host,
                pending.handle,
                drafting::cleanup_kinds_for_tags(),
            );
            if pending.label_stations {
                drafting::remove_existing_annotations(
                    host,
                    pending.handle,
                    drafting::cleanup_kinds_for_stations(),
                );
            }
        }
        host.add_entities(new_entities);
        let _ = host.write_record(pending.handle, meta);
        host.bump_geometry();
        host.set_dirty();
        host.end_undo_group();
        host.push_info(&format!(
            "Tagged {} property line segments on layer '{layer}'.",
            segments.len()
        ));
    }

    fn schedule_table_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline for the bearings table:",
                    "PL_TABLE_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_schedule_table(host, *handle),
            _ => host.push_error("Select a single polyline, then click Data Table."),
        }
    }

    fn start_schedule_table(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let segments = drafting::extract_segments(&points, &bulges, closed);
        if segments.is_empty() {
            host.push_error("The selected polyline has no segments for the table.");
            return;
        }
        let default_height = drafting::default_annotation_height(&points);
        let default_unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
            .map(|csv| survey::csv_angle_unit(&csv))
            .unwrap_or_else(|| self.current_angle_unit());
        let has_arcs = segments.iter().any(|s| s.radius.is_some());
        let boundary = survey::boundary_from_points(&points, &bulges, closed);
        let total_perimeter = survey::boundary_perimeter(&boundary);
        let saved = drafting::read_meta_value(
            entity.common().extended_data.get_record(XDATA_META_APP),
            "cfg_table",
        )
        .and_then(tools::SavedTableConfig::decode);
        let lang = saved
            .as_ref()
            .map(|c| c.language)
            .unwrap_or_else(|| self.current_language());
        if let Ok(mut slot) = self.pending_table.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(ScheduleTableCommand {
            handle,
            segments,
            closed_area: boundary.area,
            total_perimeter,
            error: None,
            stage: ScheduleTableStage::Dialog,
            title: saved
                .as_ref()
                .map(|c| c.title.clone())
                .unwrap_or_else(|| lang.default_table_title().to_string()),
            text_height: saved.as_ref().map(|c| c.text_height).unwrap_or(default_height),
            decimals: saved.as_ref().map(|c| c.decimals).unwrap_or(2),
            compact_bearing: saved.as_ref().map(|c| c.compact_bearing).unwrap_or(true),
            label_stations: saved.as_ref().map(|c| c.label_stations).unwrap_or(true),
            replace_existing: true,
            include_summary_row: saved
                .as_ref()
                .map(|c| c.include_summary_row)
                .unwrap_or(true),
            include_coordinates: saved
                .as_ref()
                .map(|c| c.include_coordinates)
                .unwrap_or(false),
            include_curve_column: saved
                .as_ref()
                .map(|c| c.include_curve_column)
                .unwrap_or(has_arcs),
            angle_unit: saved.as_ref().map(|c| c.angle_unit).unwrap_or(default_unit),
            language: lang,
            station_prefix: saved
                .as_ref()
                .map(|c| c.station_prefix.clone())
                .unwrap_or_else(|| lang.default_station_prefix().to_string()),
            cached_layout: None,
            pending_table: Arc::clone(&self.pending_table),
            shared_unit: Arc::clone(&self.angle_unit),
            shared_language: Arc::clone(&self.language),
        }));
    }

    fn apply_pending_table(&self, host: &mut dyn HostApi) {
        let pending = self.pending_table.lock().ok().and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        let Some(entity) = host.document().get_entity(pending.handle).cloned() else {
            host.push_error("The target polyline no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let segments = drafting::extract_segments(&points, &bulges, closed);
        if segments.is_empty() {
            host.push_error("No segments found.");
            return;
        }
        let layer = if entity.common().layer.trim().is_empty() {
            ensure_property_line_layer(host)
        } else {
            entity.common().layer.clone()
        };
        let boundary = survey::boundary_from_points(&points, &bulges, closed);
        let opts = drafting::TableBuildOptions {
            title: &pending.title,
            text_height: pending.text_height,
            decimals: pending.decimals,
            compact_bearing: pending.compact_bearing,
            angle_unit: pending.angle_unit,
            language: pending.language,
            station_prefix: &pending.station_prefix,
            include_summary_row: pending.include_summary_row,
            include_coordinates: pending.include_coordinates,
            include_curve_column: pending.include_curve_column,
            closed_area: boundary.area,
            total_perimeter: survey::boundary_perimeter(&boundary),
        };
        let table = drafting::build_bearings_table_with_options(
            Some(pending.handle),
            &segments,
            &opts,
            pending.insertion,
            &layer,
            None,
        );
        let mut to_add = if pending.label_stations {
            drafting::build_vertex_station_labels(
                pending.handle,
                &points,
                &bulges,
                closed,
                &segments,
                &layer,
                pending.text_height,
                &pending.station_prefix,
            )
        } else {
            Vec::new()
        };
        to_add.push(EntityType::Table(Box::new(table)));

        let cfg = tools::SavedTableConfig {
            title: pending.title.clone(),
            text_height: pending.text_height,
            decimals: pending.decimals,
            compact_bearing: pending.compact_bearing,
            label_stations: pending.label_stations,
            angle_unit: pending.angle_unit,
            include_summary_row: pending.include_summary_row,
            include_coordinates: pending.include_coordinates,
            include_curve_column: pending.include_curve_column,
            language: pending.language,
            station_prefix: pending.station_prefix.clone(),
        };
        let meta = drafting::upsert_meta_kv(
            entity.common().extended_data.get_record(XDATA_META_APP),
            &boundary,
            pending.angle_unit,
            "cfg_table",
            &cfg.encode(),
        );

        host.begin_undo_group("Insert Property Line Data Table");
        if pending.replace_existing {
            drafting::remove_existing_annotations(
                host,
                pending.handle,
                drafting::cleanup_kinds_for_table(),
            );
        }
        if pending.label_stations {
            drafting::remove_existing_annotations(
                host,
                pending.handle,
                drafting::cleanup_kinds_for_stations(),
            );
        }
        host.add_entities(to_add);
        let _ = host.write_record(pending.handle, meta);
        host.bump_geometry();
        host.set_dirty();
        host.end_undo_group();
        host.push_info(&format!(
            "Placed '{}' ({} rows) on layer '{layer}'.",
            drafting::effective_table_title_for(&pending.title, pending.language),
            segments.len()
        ));
    }

    fn area_label_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline to label its area (m²) / perimeter (ml):",
                    "PL_AREA_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_area_label(host, *handle),
            _ => host.push_error("Select a single polyline, then click Area (m²)."),
        }
    }

    fn start_area_label(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let boundary = survey::boundary_from_points(&points, &bulges, closed);
        let endpoints_meet = points.len() >= 3
            && (points[0][0] - points.last().unwrap()[0])
                .hypot(points[0][1] - points.last().unwrap()[1])
                <= 1.0e-4;
        let is_closed_area = boundary.area.is_some() || endpoints_meet;
        let area_m2 = if let Some(area) = boundary.area {
            Some(area)
        } else if endpoints_meet {
            Some(survey::signed_area(&boundary.vertices).abs())
        } else {
            None
        };
        if let Some(area) = area_m2 {
            if !area.is_finite() || area <= 1.0e-9 {
                host.push_error("The selected polyline encloses zero area.");
                return;
            }
        }
        let perimeter_m = survey::boundary_perimeter(&boundary);
        if area_m2.is_none() && (!perimeter_m.is_finite() || perimeter_m <= 1.0e-6) {
            host.push_error("The selected polyline has zero length.");
            return;
        }
        let centroid = drafting::parcel_centroid_with_bulges(&points, &bulges)
            .unwrap_or_else(|| {
                let n = points.len().max(1) as f64;
                let (sx, sy, sz) = points.iter().fold((0.0, 0.0, 0.0), |(ax, ay, az), p| {
                    (ax + p[0], ay + p[1], az + p[2])
                });
                [sx / n, sy / n, sz / n]
            });
        let default_height = drafting::default_annotation_height(&points) * 1.25;
        let saved = drafting::read_meta_value(
            entity.common().extended_data.get_record(XDATA_META_APP),
            "cfg_area",
        )
        .and_then(tools::SavedAreaConfig::decode);
        let lang = saved
            .as_ref()
            .map(|c| c.language)
            .unwrap_or_else(|| self.language_for_entity(&entity));
        if let Ok(mut slot) = self.pending_area.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(AreaOptionsCommand {
            handle,
            stage: AreaStage::Dialog,
            area_m2,
            perimeter_m,
            closed: is_closed_area,
            centroid,
            prefix: saved
                .as_ref()
                .map(|c| c.prefix.clone())
                .unwrap_or_else(|| lang.default_area_prefix().to_string()),
            unit: saved
                .as_ref()
                .map(|c| c.custom_symbol.clone())
                .unwrap_or_default(),
            primary_unit: saved
                .as_ref()
                .map(|c| c.primary_unit)
                .unwrap_or(survey::AreaUnit::SquareMeters),
            secondary_unit: saved.as_ref().and_then(|c| c.secondary_unit),
            use_grouping: saved.as_ref().map(|c| c.use_grouping).unwrap_or(true),
            two_lines: saved.as_ref().map(|c| c.two_lines).unwrap_or(false),
            include_perimeter: saved
                .as_ref()
                .map(|c| c.include_perimeter)
                .unwrap_or(area_m2.is_none()),
            perimeter_unit: saved
                .as_ref()
                .map(|c| c.perimeter_unit.clone())
                .unwrap_or_else(|| "ml".to_string()),
            text_height: saved.as_ref().map(|c| c.text_height).unwrap_or(default_height),
            decimals: saved.as_ref().map(|c| c.decimals).unwrap_or(2),
            auto_center: false,
            replace_existing: true,
            language: lang,
            cached_text: String::new(),
            error: None,
            pending_area: Arc::clone(&self.pending_area),
            shared_language: Arc::clone(&self.language),
        }));
    }

    fn apply_pending_area(&self, host: &mut dyn HostApi) {
        let pending = self.pending_area.lock().ok().and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        let Some(entity) = host.document().get_entity(pending.handle).cloned() else {
            host.push_error("The target polyline no longer exists.");
            return;
        };
        let layer = if entity.common().layer.trim().is_empty() {
            ensure_property_line_layer(host)
        } else {
            entity.common().layer.clone()
        };
        let label_entity = drafting::build_area_label_entity(
            pending.handle,
            pending.insertion,
            &layer,
            &pending.text,
            pending.text_height,
        );
        let meta_opt = extract_polyline(&entity).ok().map(|(pts, bulges, closed)| {
            let boundary = survey::boundary_from_points(&pts, &bulges, closed);
            let unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
                .map(|csv| survey::csv_angle_unit(&csv))
                .unwrap_or_else(|| self.current_angle_unit());
            drafting::upsert_meta_kv(
                entity.common().extended_data.get_record(XDATA_META_APP),
                &boundary,
                unit,
                "cfg_area",
                &pending.saved_cfg.encode(),
            )
        });
        host.begin_undo_group("Label Property Line Area");
        if pending.replace_existing {
            drafting::remove_existing_annotations(
                host,
                pending.handle,
                drafting::cleanup_kinds_for_area(),
            );
        }
        host.add_entity(label_entity);
        if let Some(meta) = meta_opt {
            let _ = host.write_record(pending.handle, meta);
        }
        host.bump_geometry();
        host.set_dirty();
        host.end_undo_group();
        host.push_info(&format!(
            "Placed area label '{}' on layer '{layer}'.",
            pending.text
        ));
    }

    fn start_north_arrow(&self, host: &mut dyn HostApi) {
        if let Ok(mut slot) = self.pending_north.lock() {
            *slot = None;
        }
        let (owner, recommended_scale, unit, language) = self.resolve_north_context(host);
        host.start_interactive(Box::new(NorthArrowCommand {
            owner,
            stage: NorthArrowStage::Dialog,
            recommended_scale,
            scale: recommended_scale,
            rotation_deg: 0.0,
            style: survey::NorthStyle::Classic,
            dual_north: false,
            true_north_offset_deg: 15.0,
            replace_existing: owner.is_some(),
            angle_unit: unit,
            language,
            error: None,
            pending_north: Arc::clone(&self.pending_north),
            shared_unit: Arc::clone(&self.angle_unit),
            shared_language: Arc::clone(&self.language),
        }));
    }

    fn apply_pending_north(&self, host: &mut dyn HostApi) {
        let pending = self
            .pending_north
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        let layer = ensure_property_line_layer(host);
        host.begin_undo_group("Insert Property Line North Arrow");
        let block_name = match drafting::ensure_north_style_block(host, pending.style) {
            Ok(name) => name,
            Err(err) => {
                host.end_undo_group();
                host.push_error(&err);
                return;
            }
        };
        if pending.replace_existing {
            if let Some(owner) = pending.owner {
                drafting::remove_existing_annotations(
                    host,
                    owner,
                    drafting::cleanup_kinds_for_north(),
                );
            }
        }
        let mut to_add = vec![drafting::build_north_insert_for_block(
            &block_name,
            pending.owner,
            pending.insertion,
            &layer,
            pending.scale,
            pending.rotation_deg,
        )];
        if pending.dual_north {
            to_add.extend(drafting::build_dual_north_entities(
                pending.owner,
                pending.insertion,
                &layer,
                pending.scale,
                pending.rotation_deg,
                pending.true_north_offset_deg,
                pending.angle_unit,
                pending.language,
            ));
        }
        host.add_entities(to_add);
        host.bump_geometry();
        host.set_dirty();
        host.end_undo_group();
        let rot_text = match pending.angle_unit {
            survey::AngleUnit::DmsBearings | survey::AngleUnit::AzimuthDeg => {
                format!("{:.1}°", pending.rotation_deg)
            }
            survey::AngleUnit::Gons => {
                let gons = pending.rotation_deg * (400.0 / 360.0);
                format!("{gons:.4} gon ({:.1}°)", pending.rotation_deg)
            }
        };
        let dual_note = if pending.dual_north {
            format!(", dual offset {:.1}°", pending.true_north_offset_deg)
        } else {
            String::new()
        };
        host.push_info(&format!(
            "Inserted {} North block '{block_name}' on layer '{layer}' (scale {:.2}×, rotation {rot_text}{dual_note}).",
            pending.style.label_name(),
            pending.scale
        ));
    }

    fn resolve_parcel_handle(&self, host: &dyn HostApi, handles: &[Handle]) -> Option<Handle> {
        // 1. Prefer an entity carrying a Property Line CSV table directly.
        for &h in handles {
            if let Some(e) = host.document().get_entity(h) {
                if read_table(e.common().extended_data.get_record(XDATA_APP)).is_some() {
                    return Some(h);
                }
            }
        }
        // 2. If user right-clicked an annotation (tag/area/table/station), resolve its owner.
        for &h in handles {
            if let Some(e) = host.document().get_entity(h) {
                if let Some(owner) = drafting::resolve_annotation_owner(host, e) {
                    return Some(owner);
                }
            }
        }
        // 3. Fallback to any planar polyline in selection.
        for &h in handles {
            if let Some(e) = host.document().get_entity(h) {
                if extract_polyline(e).is_ok() {
                    return Some(h);
                }
            }
        }
        None
    }

    fn has_any_linked_annotations(&self, host: &dyn HostApi, handle: Handle) -> bool {
        drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_tags())
            || drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_area())
            || drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_table())
            || drafting::has_annotations_of_kind(
                host,
                handle,
                drafting::cleanup_kinds_for_stations(),
            )
    }

    fn export_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline to export CSV / closure report:",
                    "PL_EXPORT_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_export_dialog(host, *handle),
            _ => host.push_error("Select a single polyline, then click Export / Report."),
        }
    }

    fn start_export_dialog(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let saved_csv = read_table(entity.common().extended_data.get_record(XDATA_APP));
        let unit = saved_csv
            .as_deref()
            .map(survey::csv_angle_unit)
            .unwrap_or_else(|| self.current_angle_unit());
        let closure = saved_csv
            .as_deref()
            .filter(|csv| xdata_matches_geometry(csv, &points, &bulges, closed))
            .and_then(|csv| survey::closure_report_from_csv(csv).ok())
            .unwrap_or_else(|| {
                let b = survey::boundary_from_points(&points, &bulges, closed);
                survey::closure_report_from_boundary(&b)
            });
        let lang = self.language_for_entity(&entity);
        let station_prefix = self.station_prefix_for_entity(&entity);
        if let Ok(mut slot) = self.pending_export.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(tools::ExportReportCommand {
            points,
            bulges,
            closed,
            angle_unit: unit,
            language: lang,
            station_prefix,
            closure,
            csv_path: String::new(),
            save_txt: true,
            error: None,
            active: true,
            pending_export: Arc::clone(&self.pending_export),
            shared_unit: Arc::clone(&self.angle_unit),
            shared_language: Arc::clone(&self.language),
        }));
    }

    fn apply_pending_export(&self, host: &mut dyn HostApi) {
        let pending = self
            .pending_export
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        if let Err(err) = std::fs::write(&pending.csv_path, &pending.csv_content) {
            host.push_error(&format!("Could not write {}: {err}", pending.csv_path));
            return;
        }
        host.push_info(&format!("Exported Property Line CSV to '{}'.", pending.csv_path));
        if let Some((txt_path, txt_body)) = pending.report_txt {
            match std::fs::write(&txt_path, txt_body) {
                Ok(()) => host.push_info(&format!("Saved closure report to '{txt_path}'.")),
                Err(err) => host.push_error(&format!("CSV saved, but could not write '{txt_path}': {err}")),
            }
        }
    }

    fn adjust_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select an open or imperfect property line for Bowditch closure adjustment:",
                    "PL_ADJUST_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_bowditch_dialog(host, *handle),
            _ => host.push_error("Select a single polyline, then click Bowditch."),
        }
    }

    fn start_bowditch_dialog(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        if host
            .document()
            .layers
            .get(&entity.common().layer)
            .is_some_and(|layer| layer.is_locked())
        {
            host.push_error(&format!(
                "Layer '{}' is locked; unlock it before adjusting the property line.",
                entity.common().layer
            ));
            return;
        }
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let fallback_unit = self.current_angle_unit();
        let saved_csv = read_table(entity.common().extended_data.get_record(XDATA_APP));
        let csv = match saved_csv {
            Some(ref saved) if xdata_matches_geometry(saved, &points, &bulges, closed) => {
                saved.clone()
            }
            Some(ref saved) => {
                table_from_polyline_with_unit(&points, &bulges, closed, survey::csv_angle_unit(saved))
            }
            None => table_from_polyline_with_unit(&points, &bulges, closed, fallback_unit),
        };
        let (adjusted_csv, adjusted_boundary, before_report) = match survey::bowditch_adjust_csv(&csv) {
            Ok(res) => res,
            Err(err) => {
                host.push_error(&err);
                return;
            }
        };
        let has_linked = self.has_any_linked_annotations(host, handle);
        let station_prefix = self.station_prefix_for_entity(&entity);
        if let Ok(mut slot) = self.pending_edit.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(tools::BowditchAdjustCommand {
            handle,
            origin: points[0],
            adjusted_csv,
            adjusted_boundary,
            before_report,
            station_prefix,
            refresh_annotations: has_linked,
            active: true,
            pending_edit: Arc::clone(&self.pending_edit),
        }));
    }

    fn reverse_selected(&self, host: &mut dyn HostApi, reverse_default: bool) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                let cmd = if reverse_default {
                    "PL_REVERSE_PICKED"
                } else {
                    "PL_START_PICKED"
                };
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline to reverse direction or set Station 1:",
                    cmd,
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_reverse_dialog(host, *handle, reverse_default),
            _ => host.push_error("Select a single polyline, then click Reverse / St.1."),
        }
    }

    fn start_reverse_dialog(
        &self,
        host: &mut dyn HostApi,
        handle: Handle,
        reverse_default: bool,
    ) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        if host
            .document()
            .layers
            .get(&entity.common().layer)
            .is_some_and(|layer| layer.is_locked())
        {
            host.push_error(&format!(
                "Layer '{}' is locked; unlock it before modifying the property line.",
                entity.common().layer
            ));
            return;
        }
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let (clean_pts, clean_bulges) = drafting::dedup_polyline_points(&points, &bulges, closed);
        if clean_pts.len() < 2 {
            host.push_error("The selected polyline does not contain enough vertices.");
            return;
        }
        let unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
            .map(|csv| survey::csv_angle_unit(&csv))
            .unwrap_or_else(|| self.current_angle_unit());
        let has_linked = self.has_any_linked_annotations(host, handle);
        let station_prefix = self.station_prefix_for_entity(&entity);
        if let Ok(mut slot) = self.pending_edit.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(tools::ReverseDirectionCommand {
            handle,
            points: clean_pts,
            bulges: clean_bulges,
            closed,
            angle_unit: unit,
            station_prefix,
            reverse: reverse_default,
            start_index: 0,
            refresh_annotations: has_linked,
            active: true,
            pending_edit: Arc::clone(&self.pending_edit),
        }));
    }

    fn setback_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a closed property line polyline to create setbacks (retranqueos):",
                    "PL_SETBACK_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.start_setback_dialog(host, *handle),
            _ => host.push_error("Select a single closed polyline, then click Setback."),
        }
    }

    fn start_setback_dialog(&self, host: &mut dyn HostApi, handle: Handle) {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            host.push_error("The selected entity no longer exists.");
            return;
        };
        let (points, bulges, closed) = match extract_polyline(&entity) {
            Ok(geom) => geom,
            Err(error) => {
                host.push_error(&error);
                return;
            }
        };
        let (clean_pts, clean_bulges) = drafting::dedup_polyline_points(&points, &bulges, true);
        let endpoints_meet = points.len() >= 3
            && (points[0][0] - points.last().unwrap()[0])
                .hypot(points[0][1] - points.last().unwrap()[1])
                <= 1.0e-4;
        if !closed && !endpoints_meet {
            host.push_error("Setbacks require a closed property line polyline.");
            return;
        }
        let boundary = survey::boundary_from_points(&clean_pts, &clean_bulges, true);
        let Some(original_area_m2) = boundary.area.filter(|a| a.is_finite() && *a > 1.0e-9) else {
            host.push_error("The selected property line encloses zero area.");
            return;
        };
        let segments = drafting::extract_segments(&clean_pts, &clean_bulges, true);
        if segments.len() < 3 {
            host.push_error("At least 3 non-zero segments are required for setbacks.");
            return;
        }
        let unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
            .map(|csv| survey::csv_angle_unit(&csv))
            .unwrap_or_else(|| self.current_angle_unit());
        let min_seg = segments
            .iter()
            .map(|s| s.chord_length)
            .fold(f64::INFINITY, f64::min);
        let default_sb = ((min_seg * 0.15).clamp(0.5, 3.0) * 2.0).round() / 2.0;
        let lang = self.language_for_entity(&entity);
        let station_prefix = self.station_prefix_for_entity(&entity);
        let rows = tools::SetbackCommand::build_rows(&segments, unit, &station_prefix, default_sb);
        let text_height = drafting::default_annotation_height(&clean_pts);
        if let Ok(mut slot) = self.pending_setback.lock() {
            *slot = None;
        }
        host.start_interactive(Box::new(tools::SetbackCommand {
            handle,
            points: clean_pts,
            bulges: clean_bulges,
            original_area_m2,
            uniform_dist: default_sb,
            rows,
            replace_existing: true,
            label_area: true,
            text_height,
            language: lang,
            station_prefix,
            error: None,
            active: true,
            pending_setback: Arc::clone(&self.pending_setback),
            shared_language: Arc::clone(&self.language),
        }));
    }

    fn apply_pending_setback(&self, host: &mut dyn HostApi) {
        let pending = self
            .pending_setback
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let Some(pending) = pending else {
            return;
        };
        let layer = drafting::ensure_setback_layer(host);
        let poly = drafting::make_setback_polyline(
            pending.owner,
            &pending.points,
            &pending.bulges,
            &layer,
        );
        let mut to_add = vec![EntityType::LwPolyline(poly)];
        if pending.label_area {
            let center = drafting::parcel_centroid_with_bulges(&pending.points, &pending.bulges)
                .unwrap_or(pending.points[0]);
            let formatted = survey::format_grouped_number(pending.buildable_area_m2, 2, true);
            let text = pending.language.setback_area_label(&formatted);
            to_add.push(drafting::build_setback_area_label_entity(
                pending.owner,
                center,
                &layer,
                &text,
                pending.text_height,
            ));
        }
        host.begin_undo_group("Create Property Line Setback");
        if pending.replace_existing {
            drafting::remove_existing_annotations(
                host,
                pending.owner,
                drafting::cleanup_kinds_for_setback(),
            );
        }
        host.add_entities(to_add);
        host.bump_geometry();
        host.set_dirty();
        host.end_undo_group();
        host.push_info(&format!(
            "Created setback on layer '{layer}' (buildable area: {} m²).",
            survey::format_grouped_number(pending.buildable_area_m2, 2, true)
        ));
    }

    fn refresh_selected(&self, host: &mut dyn HostApi) {
        let handles = host.selection();
        match handles.as_slice() {
            [] => {
                host.start_interactive(Box::new(PickSingleBoundaryCommand::new(
                    "Select a property line polyline to refresh its linked annotations:",
                    "PL_REFRESH_PICKED",
                    Arc::clone(&self.pending_pick),
                )));
            }
            [handle] => self.refresh_annotations_for_handle(host, *handle),
            _ => host.push_error("Select a single polyline, then click Refresh Tags."),
        }
    }

    fn refresh_annotations_for_handle(&self, host: &mut dyn HostApi, handle: Handle) {
        if host.document().get_entity(handle).is_none() {
            host.push_error("The selected entity no longer exists.");
            return;
        }
        host.begin_undo_group("Refresh Property Line Annotations");
        let refreshed = self.refresh_linked_annotations_in_undo(host, handle);
        if refreshed > 0 {
            host.bump_geometry();
            host.set_dirty();
            host.push_info(&format!(
                "Refreshed {refreshed} linked annotation group(s) on the property line."
            ));
        } else {
            host.push_info("No linked tags, area label, stations, or table found on this property line.");
        }
        host.end_undo_group();
    }

    fn refresh_linked_annotations_in_undo(&self, host: &mut dyn HostApi, handle: Handle) -> usize {
        let Some(entity) = host.document().get_entity(handle).cloned() else {
            return 0;
        };
        let Ok((points, bulges, closed)) = extract_polyline(&entity) else {
            return 0;
        };
        let segments = drafting::extract_segments(&points, &bulges, closed);
        if segments.is_empty() {
            return 0;
        }
        let layer = if entity.common().layer.trim().is_empty() {
            ensure_property_line_layer(host)
        } else {
            entity.common().layer.clone()
        };
        let meta_rec = entity.common().extended_data.get_record(XDATA_META_APP);
        let default_height = drafting::default_annotation_height(&points);
        let default_unit = read_table(entity.common().extended_data.get_record(XDATA_APP))
            .map(|csv| survey::csv_angle_unit(&csv))
            .unwrap_or_else(|| self.current_angle_unit());
        let lang = self.current_language();
        let saved_tag = drafting::read_meta_value(meta_rec, "cfg_tag")
            .and_then(tools::SavedTagConfig::decode);
        let saved_table = drafting::read_meta_value(meta_rec, "cfg_table")
            .and_then(tools::SavedTableConfig::decode);
        let boundary = survey::boundary_from_points(&points, &bulges, closed);

        let mut groups_refreshed = 0usize;
        let mut to_add: Vec<EntityType> = Vec::new();

        // 1. Segment tags
        if drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_tags()) {
            let cfg = saved_tag.clone().unwrap_or(tools::SavedTagConfig {
                text_height: default_height,
                decimals: 2,
                unit_suffix: "m".to_string(),
                include_tick: true,
                angle_unit: default_unit,
                label_stations: false,
                station_prefix: lang.default_station_prefix().to_string(),
            });
            drafting::remove_existing_annotations(host, handle, drafting::cleanup_kinds_for_tags());
            to_add.extend(drafting::build_segment_tag_entities(
                handle,
                &segments,
                &layer,
                cfg.text_height,
                cfg.decimals,
                &cfg.unit_suffix,
                cfg.include_tick,
                cfg.angle_unit,
            ));
            groups_refreshed += 1;
        }

        // 2. Area / Perimeter label
        if drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_area()) {
            let perimeter_m = survey::boundary_perimeter(&boundary);
            let area_opt = boundary.area.filter(|a| a.is_finite() && *a > 1.0e-9);
            if area_opt.is_some() || (perimeter_m.is_finite() && perimeter_m > 1.0e-6) {
                let area_lang = saved_table
                    .as_ref()
                    .map(|c| c.language)
                    .unwrap_or(lang);
                let cfg = drafting::read_meta_value(meta_rec, "cfg_area")
                    .and_then(tools::SavedAreaConfig::decode)
                    .unwrap_or(tools::SavedAreaConfig {
                        text_height: default_height * 1.25,
                        decimals: 2,
                        prefix: area_lang.default_area_prefix().to_string(),
                        primary_unit: survey::AreaUnit::SquareMeters,
                        custom_symbol: String::new(),
                        secondary_unit: None,
                        use_grouping: true,
                        two_lines: false,
                        language: area_lang,
                        include_perimeter: area_opt.is_none(),
                        perimeter_unit: "ml".to_string(),
                    });
                let pos = drafting::parcel_centroid_with_bulges(&points, &bulges)
                    .or_else(|| drafting::find_existing_annotation_insertion(host, handle, "area"))
                    .unwrap_or(points[0]);
                drafting::remove_existing_annotations(
                    host,
                    handle,
                    drafting::cleanup_kinds_for_area(),
                );
                to_add.push(drafting::build_area_label_entity(
                    handle,
                    pos,
                    &layer,
                    &cfg.format_label(area_opt, perimeter_m, closed),
                    cfg.text_height,
                ));
                groups_refreshed += 1;
            }
        }

        // 3. Vertex station labels
        let has_stations =
            drafting::has_annotations_of_kind(host, handle, drafting::cleanup_kinds_for_stations());
        if has_stations {
            let st_height = saved_table
                .as_ref()
                .map(|c| c.text_height)
                .or_else(|| saved_tag.as_ref().map(|c| c.text_height))
                .unwrap_or(default_height);
            let st_prefix = saved_table
                .as_ref()
                .map(|c| c.station_prefix.as_str())
                .or_else(|| {
                    saved_tag
                        .as_ref()
                        .filter(|c| c.label_stations)
                        .map(|c| c.station_prefix.as_str())
                })
                .unwrap_or_else(|| lang.default_station_prefix());
            drafting::remove_existing_annotations(
                host,
                handle,
                drafting::cleanup_kinds_for_stations(),
            );
            to_add.extend(drafting::build_vertex_station_labels(
                handle,
                &points,
                &bulges,
                closed,
                &segments,
                &layer,
                st_height,
                st_prefix,
            ));
            groups_refreshed += 1;
        }

        // 4. Data Table (re-placed at its previous insertion point!)
        if let Some(table_pos) = drafting::find_existing_annotation_insertion(host, handle, "table") {
            let has_arcs = segments.iter().any(|s| s.radius.is_some());
            let cfg = saved_table.unwrap_or(tools::SavedTableConfig {
                title: lang.default_table_title().to_string(),
                text_height: default_height,
                decimals: 2,
                compact_bearing: true,
                label_stations: has_stations,
                angle_unit: default_unit,
                include_summary_row: true,
                include_coordinates: false,
                include_curve_column: has_arcs,
                language: lang,
                station_prefix: lang.default_station_prefix().to_string(),
            });
            let opts = drafting::TableBuildOptions {
                title: &cfg.title,
                text_height: cfg.text_height,
                decimals: cfg.decimals,
                compact_bearing: cfg.compact_bearing,
                angle_unit: cfg.angle_unit,
                language: cfg.language,
                station_prefix: &cfg.station_prefix,
                include_summary_row: cfg.include_summary_row,
                include_coordinates: cfg.include_coordinates,
                include_curve_column: cfg.include_curve_column,
                closed_area: boundary.area,
                total_perimeter: survey::boundary_perimeter(&boundary),
            };
            drafting::remove_existing_annotations(
                host,
                handle,
                drafting::cleanup_kinds_for_table(),
            );
            let table = drafting::build_bearings_table_with_options(
                Some(handle),
                &segments,
                &opts,
                table_pos,
                &layer,
                None,
            );
            to_add.push(EntityType::Table(Box::new(table)));
            groups_refreshed += 1;
        }

        if !to_add.is_empty() {
            host.add_entities(to_add);
        }
        groups_refreshed
    }
}

fn header_for_angle_unit(unit: survey::AngleUnit) -> &'static str {
    match unit {
        survey::AngleUnit::DmsBearings => TABLE_HEADER,
        survey::AngleUnit::Gons => GONS_TABLE_HEADER,
        survey::AngleUnit::AzimuthDeg => AZIMUTH_DEG_TABLE_HEADER,
    }
}

fn set_shared_angle_unit(shared: &Arc<Mutex<survey::AngleUnit>>, unit: survey::AngleUnit) {
    if let Ok(mut slot) = shared.lock() {
        *slot = unit;
    }
}

fn extract_angle_unit(
    values: &HashMap<String, DialogValue>,
    fallback: survey::AngleUnit,
) -> survey::AngleUnit {
    match values.get(DIALOG_ANGLE_UNIT_ID) {
        Some(DialogValue::Choice { index, .. }) => survey::AngleUnit::from_choice_index(*index),
        _ => fallback,
    }
}

fn xdata_matches_geometry(
    csv: &str,
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
) -> bool {
    let Ok(expected) = survey::from_csv(csv) else {
        return false;
    };
    if expected.closed != closed {
        return false;
    }
    let (clean_pts, clean_bulges) = drafting::dedup_polyline_points(points, bulges, closed);
    if expected.vertices.len() != clean_pts.len() || clean_pts.is_empty() {
        return false;
    }
    let origin = clean_pts[0];
    let mut perimeter = 0.0_f64;
    let seg_count = if closed { clean_pts.len() } else { clean_pts.len() - 1 };
    for i in 0..seg_count {
        let next = (i + 1) % clean_pts.len();
        perimeter += (clean_pts[next][0] - clean_pts[i][0])
            .hypot(clean_pts[next][1] - clean_pts[i][1]);
    }
    // Absorbs 4-decimal GONS / 0.01" DMS rounding while catching real grip edits,
    // rotations, or scales (and allowing pure translations via relative origin).
    let pos_tol = 1.0e-4 * perimeter.max(1.0) + 1.0e-3;
    let last_idx = clean_pts.len() - 1;
    for (i, (v, (pt, &b))) in expected
        .vertices
        .iter()
        .zip(clean_pts.iter().zip(clean_bulges.iter()))
        .enumerate()
    {
        let dx = (pt[0] - origin[0]) - v.x;
        let dy = (pt[1] - origin[1]) - v.y;
        if dx.hypot(dy) > pos_tol {
            return false;
        }
        if (closed || i < last_idx) && (b - v.bulge).abs() > 1.0e-3 {
            return false;
        }
    }
    true
}

#[cfg(test)]
fn table_from_polyline(points: &[[f64; 3]], bulges: &[f64], closed: bool) -> String {
    table_from_polyline_with_unit(points, bulges, closed, survey::AngleUnit::DmsBearings)
}

pub(crate) fn table_from_polyline_with_unit(
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
    angle_unit: survey::AngleUnit,
) -> String {
    let mut csv = String::from(header_for_angle_unit(angle_unit));
    let (clean_pts, clean_bulges) = drafting::dedup_polyline_points(points, bulges, closed);
    if clean_pts.len() < 2 {
        return csv;
    }
    let segment_count = if closed { clean_pts.len() } else { clean_pts.len() - 1 };
    for index in 0..segment_count {
        let next = (index + 1) % clean_pts.len();
        let dx = clean_pts[next][0] - clean_pts[index][0];
        let dy = clean_pts[next][1] - clean_pts[index][1];
        let chord = dx.hypot(dy);
        if chord <= 1.0e-9 {
            continue;
        }
        let bulge = clean_bulges[index];
        let (kind, radius, side) = if bulge.abs() > 1.0e-12 {
            let included = 4.0 * bulge.abs().atan();
            let radius = chord / (2.0 * (included / 2.0).sin());
            ("Arc", format!("{radius:.12}"), if bulge > 0.0 { "R" } else { "L" })
        } else {
            ("Line", String::new(), "R")
        };
        match angle_unit {
            survey::AngleUnit::DmsBearings => {
                let angle = dx.abs().atan2(dy.abs()).to_degrees();
                let hundredths = (angle * 360_000.0).round() as u64;
                let degrees = hundredths / 360_000;
                let minutes = (hundredths % 360_000) / 6_000;
                let seconds = (hundredths % 6_000) as f64 / 100.0;
                let ns = if dy < 0.0 { "S" } else { "N" };
                let ew = if dx < 0.0 { "W" } else { "E" };
                csv.push_str(&format!(
                    "{chord:.12},{ns},{degrees}° {minutes:02}' {seconds:05.2}\",{ew},{kind},{radius},{side}\n"
                ));
            }
            survey::AngleUnit::Gons => {
                let gons = survey::azimuth_gons_from_delta(dx, dy);
                let ten_thousandths = (gons * 10_000.0).round() as u64 % 4_000_000;
                let whole = ten_thousandths / 10_000;
                let frac = ten_thousandths % 10_000;
                csv.push_str(&format!(
                    "{chord:.12},{whole}.{frac:04},{kind},{radius},{side}\n"
                ));
            }
            survey::AngleUnit::AzimuthDeg => {
                let deg_f = survey::azimuth_deg_from_delta(dx, dy);
                let hundredths = (deg_f * 360_000.0).round() as u64 % (360 * 360_000);
                let degrees = hundredths / 360_000;
                let minutes = (hundredths % 360_000) / 6_000;
                let seconds = (hundredths % 6_000) as f64 / 100.0;
                csv.push_str(&format!(
                    "{chord:.12},{degrees}° {minutes:02}' {seconds:05.2}\",{kind},{radius},{side}\n"
                ));
            }
        }
    }
    csv
}

fn format_boundary_summary(boundary: &survey::Boundary) -> String {
    let detail = if boundary.closed {
        format!("closed; area {:.3} square units", boundary.area.unwrap_or(0.0))
    } else {
        format!("open; endpoint gap {:.3} units", boundary.closure_gap)
    };
    let segments = if boundary.closed {
        boundary.vertices.len()
    } else {
        boundary.vertices.len() - 1
    };
    format!("Property line ready: {segments} segments; {detail}.")
}

fn starter_dialog_row_for_unit(unit: survey::AngleUnit) -> Vec<String> {
    match unit {
        survey::AngleUnit::DmsBearings => vec![
            String::new(),
            "N".to_string(),
            "0".to_string(),
            "0".to_string(),
            "0".to_string(),
            "E".to_string(),
            "Line".to_string(),
            String::new(),
            "R".to_string(),
        ],
        survey::AngleUnit::Gons => vec![
            String::new(),
            "0.0000".to_string(),
            "Line".to_string(),
            String::new(),
            "R".to_string(),
        ],
        survey::AngleUnit::AzimuthDeg => vec![
            String::new(),
            "0° 00' 00\"".to_string(),
            "Line".to_string(),
            String::new(),
            "R".to_string(),
        ],
    }
}

fn bearing_to_dms_cells(value: &str) -> [String; 3] {
    let cleaned: String = value
        .chars()
        .map(|c| match c {
            '°' | 'º' | '\'' | '"' | ':' | '′' | '″' => ' ',
            other => other,
        })
        .collect();
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    let deg = parts.first().copied().unwrap_or("0");
    let min = parts.get(1).copied().unwrap_or("0");
    let sec = parts.get(2).copied().unwrap_or("0");
    [
        if deg.is_empty() { "0" } else { deg }.to_string(),
        if min.is_empty() { "0" } else { min }.to_string(),
        if sec.is_empty() { "0" } else { sec }.to_string(),
    ]
}

fn format_gons_cell(gons: f64) -> String {
    let ten_thousandths = (gons * 10_000.0).round() as u64;
    if ten_thousandths >= 4_000_000 {
        if (gons - 400.0).abs() <= 1.0e-5 {
            return "400.0000".to_string();
        }
        let wrapped = ten_thousandths % 4_000_000;
        return format!("{}.{:04}", wrapped / 10_000, wrapped % 10_000);
    }
    format!(
        "{}.{:04}",
        ten_thousandths / 10_000,
        ten_thousandths % 10_000
    )
}

fn delta_to_dms_fields(dx: f64, dy: f64) -> (&'static str, String, String, String, &'static str) {
    let ns = if dy < 0.0 { "S" } else { "N" };
    let ew = if dx < 0.0 { "W" } else { "E" };
    let angle = dx.abs().atan2(dy.abs()).to_degrees();
    let hundredths = (angle * 360_000.0).round() as u64;
    let degrees = hundredths / 360_000;
    let minutes = (hundredths % 360_000) / 6_000;
    let seconds_hundredths = hundredths % 6_000;
    let sec_str = if seconds_hundredths % 100 == 0 {
        format!("{}", seconds_hundredths / 100)
    } else {
        format!("{:.2}", seconds_hundredths as f64 / 100.0)
    };
    (ns, degrees.to_string(), minutes.to_string(), sec_str, ew)
}

fn normalize_kind_cell(raw: &str) -> String {
    let upper = raw.trim().to_uppercase();
    if upper == "ARC" || upper == "ARCO" {
        "Arc".to_string()
    } else {
        "Line".to_string()
    }
}

fn normalize_lr_cell(raw: &str) -> String {
    let upper = raw.trim().to_uppercase();
    if upper == "L" || upper == "I" {
        "L".to_string()
    } else {
        "R".to_string()
    }
}

fn format_azimuth_deg_cell(deg: f64) -> String {
    let wrapped = deg.rem_euclid(360.0);
    let hundredths = (wrapped * 360_000.0).round() as u64 % (360 * 360_000);
    let d = hundredths / 360_000;
    let m = (hundredths % 360_000) / 6_000;
    let s_h = hundredths % 6_000;
    if s_h % 100 == 0 {
        format!("{d}° {m:02}' {:02}\"", s_h / 100)
    } else {
        format!("{d}° {m:02}' {:05.2}\"", s_h as f64 / 100.0)
    }
}

fn convert_dialog_rows(
    rows: &[Vec<String>],
    from: survey::AngleUnit,
    to: survey::AngleUnit,
) -> Vec<Vec<String>> {
    if from == to {
        return rows.to_vec();
    }
    let converted: Vec<Vec<String>> = rows
        .iter()
        .map(|raw| {
            let cell = |i: usize| raw.get(i).map(|s| s.trim()).unwrap_or("");
            // First decode source row into (distance, az_rad_opt, blank, kind, radius, lr)
            let (distance, az_rad, blank, kind, radius, lr) = match from {
                survey::AngleUnit::DmsBearings => {
                    let distance = cell(0);
                    let ns_raw = cell(1);
                    let deg_raw = cell(2);
                    let min_raw = cell(3);
                    let sec_raw = cell(4);
                    let ew_raw = cell(5);
                    let kind = normalize_kind_cell(cell(6));
                    let radius = cell(7);
                    let lr = normalize_lr_cell(cell(8));
                    let blank = distance.is_empty()
                        && radius.is_empty()
                        && (ns_raw.is_empty() || ns_raw.eq_ignore_ascii_case("N"))
                        && (ew_raw.is_empty() || ew_raw.eq_ignore_ascii_case("E"))
                        && (deg_raw.is_empty() || deg_raw == "0")
                        && (min_raw.is_empty() || min_raw == "0")
                        && (sec_raw.is_empty() || sec_raw == "0");
                    let deg = if deg_raw.is_empty() { "0" } else { deg_raw };
                    let min = if min_raw.is_empty() { "0" } else { min_raw };
                    let sec = if sec_raw.is_empty() { "0" } else { sec_raw };
                    let az = survey::parse_bearing(&format!("{deg}° {min}' {sec}\""))
                        .ok()
                        .map(|b_deg| {
                            let rad = b_deg.to_radians();
                            let ns_sign = if ns_raw.eq_ignore_ascii_case("S") {
                                -1.0
                            } else {
                                1.0
                            };
                            let ew_sign = if ew_raw.eq_ignore_ascii_case("W")
                                || ew_raw.eq_ignore_ascii_case("O")
                            {
                                -1.0
                            } else {
                                1.0
                            };
                            (ew_sign * rad.sin())
                                .atan2(ns_sign * rad.cos())
                                .rem_euclid(std::f64::consts::TAU)
                        });
                    (distance, az, blank, kind, radius, lr)
                }
                survey::AngleUnit::Gons => {
                    let distance = cell(0);
                    let gons_raw = cell(1);
                    let kind = normalize_kind_cell(cell(2));
                    let radius = cell(3);
                    let lr = normalize_lr_cell(cell(4));
                    let blank = distance.is_empty()
                        && radius.is_empty()
                        && (gons_raw.is_empty() || gons_raw == "0" || gons_raw == "0.0000");
                    let az = survey::parse_gon(gons_raw)
                        .ok()
                        .map(|g| g * (std::f64::consts::TAU / 400.0));
                    (distance, az, blank, kind, radius, lr)
                }
                survey::AngleUnit::AzimuthDeg => {
                    let distance = cell(0);
                    let deg_raw = cell(1);
                    let kind = normalize_kind_cell(cell(2));
                    let radius = cell(3);
                    let lr = normalize_lr_cell(cell(4));
                    let blank = distance.is_empty()
                        && radius.is_empty()
                        && (deg_raw.is_empty()
                            || deg_raw == "0"
                            || deg_raw == "0° 00' 00\""
                            || deg_raw == "0.0");
                    let az = survey::parse_azimuth_deg(deg_raw).ok().map(f64::to_radians);
                    (distance, az, blank, kind, radius, lr)
                }
            };

            match to {
                survey::AngleUnit::DmsBearings => {
                    if blank {
                        return vec![
                            String::new(),
                            "N".to_string(),
                            "0".to_string(),
                            "0".to_string(),
                            "0".to_string(),
                            "E".to_string(),
                            kind,
                            String::new(),
                            lr,
                        ];
                    }
                    let (ns, deg, min, sec, ew) = match az_rad {
                        Some(rad) => delta_to_dms_fields(rad.sin(), rad.cos()),
                        None => (
                            "N",
                            "0".to_string(),
                            "0".to_string(),
                            "0".to_string(),
                            "E",
                        ),
                    };
                    vec![
                        distance.to_string(),
                        ns.to_string(),
                        deg,
                        min,
                        sec,
                        ew.to_string(),
                        kind,
                        radius.to_string(),
                        lr,
                    ]
                }
                survey::AngleUnit::Gons => {
                    if blank {
                        return vec![
                            String::new(),
                            "0.0000".to_string(),
                            kind,
                            String::new(),
                            lr,
                        ];
                    }
                    let gons_str = match az_rad {
                        Some(rad) => format_gons_cell(rad * (400.0 / std::f64::consts::TAU)),
                        None => "0.0000".to_string(),
                    };
                    vec![distance.to_string(), gons_str, kind, radius.to_string(), lr]
                }
                survey::AngleUnit::AzimuthDeg => {
                    if blank {
                        return vec![
                            String::new(),
                            "0° 00' 00\"".to_string(),
                            kind,
                            String::new(),
                            lr,
                        ];
                    }
                    let deg_str = match az_rad {
                        Some(rad) => format_azimuth_deg_cell(rad.to_degrees()),
                        None => "0° 00' 00\"".to_string(),
                    };
                    vec![distance.to_string(), deg_str, kind, radius.to_string(), lr]
                }
            }
        })
        .collect();
    if converted.is_empty() {
        vec![starter_dialog_row_for_unit(to)]
    } else {
        converted
    }
}

#[cfg(test)]
fn csv_to_dialog_rows(csv_text: &str) -> (Vec<Vec<String>>, bool) {
    let (_unit, rows, close_polygon) = csv_to_dialog_rows_with_unit(csv_text);
    (rows, close_polygon)
}

fn csv_to_dialog_rows_with_unit(csv_text: &str) -> (survey::AngleUnit, Vec<Vec<String>>, bool) {
    let trimmed = csv_text.trim_start_matches('\u{feff}');
    let unit = survey::csv_angle_unit(trimmed);
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(trimmed.as_bytes());
    let mut rows = Vec::new();
    let mut close_polygon = false;
    for result in reader.records() {
        let Ok(record) = result else {
            continue;
        };
        if record.iter().all(|field| field.trim().is_empty()) {
            continue;
        }
        let field = |idx: usize| record.get(idx).unwrap_or("").trim();
        match unit {
            survey::AngleUnit::Gons => {
                let kind_upper = field(2).to_uppercase();
                let alt_close = field(4).to_uppercase();
                if kind_upper == "CLOSE"
                    || kind_upper == "CERRAR"
                    || alt_close == "CLOSE"
                    || alt_close == "CERRAR"
                {
                    close_polygon = true;
                    continue;
                }
                let distance = field(0).to_string();
                let gons_str = match survey::parse_gon(field(1)) {
                    Ok(g) => format_gons_cell(g),
                    Err(_) => {
                        if field(1).is_empty() {
                            "0.0000".to_string()
                        } else {
                            field(1).to_string()
                        }
                    }
                };
                let kind = normalize_kind_cell(field(2));
                let radius = field(3).to_string();
                let lr = normalize_lr_cell(field(4));
                rows.push(vec![distance, gons_str, kind, radius, lr]);
            }
            survey::AngleUnit::AzimuthDeg => {
                let kind_upper = field(2).to_uppercase();
                let alt_close = field(4).to_uppercase();
                if kind_upper == "CLOSE"
                    || kind_upper == "CERRAR"
                    || alt_close == "CLOSE"
                    || alt_close == "CERRAR"
                {
                    close_polygon = true;
                    continue;
                }
                let distance = field(0).to_string();
                let deg_str = match survey::parse_azimuth_deg(field(1)) {
                    Ok(d) => format_azimuth_deg_cell(d),
                    Err(_) => {
                        if field(1).is_empty() {
                            "0° 00' 00\"".to_string()
                        } else {
                            field(1).to_string()
                        }
                    }
                };
                let kind = normalize_kind_cell(field(2));
                let radius = field(3).to_string();
                let lr = normalize_lr_cell(field(4));
                rows.push(vec![distance, deg_str, kind, radius, lr]);
            }
            survey::AngleUnit::DmsBearings => {
                let kind_upper = field(4).to_uppercase();
                if kind_upper == "CLOSE" || kind_upper == "CERRAR" {
                    close_polygon = true;
                    continue;
                }
                let distance = field(0).to_string();
                let ns = if field(1).eq_ignore_ascii_case("S") {
                    "S".to_string()
                } else {
                    "N".to_string()
                };
                let [deg, min, sec] = bearing_to_dms_cells(field(2));
                let ew_upper = field(3).to_uppercase();
                let ew = if ew_upper == "W" || ew_upper == "O" {
                    "W".to_string()
                } else {
                    "E".to_string()
                };
                let kind = normalize_kind_cell(field(4));
                let radius = field(5).to_string();
                let lr = normalize_lr_cell(field(6));
                rows.push(vec![distance, ns, deg, min, sec, ew, kind, radius, lr]);
            }
        }
    }
    if rows.is_empty() {
        rows.push(starter_dialog_row_for_unit(unit));
    }
    (unit, rows, close_polygon)
}

fn csv_escape_field(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

#[cfg(test)]
fn dialog_rows_to_boundary(
    rows: &[Vec<String>],
    close_polygon: bool,
) -> Result<(String, survey::Boundary), String> {
    dialog_rows_to_boundary_with_unit(rows, close_polygon, survey::AngleUnit::DmsBearings)
}

fn dialog_rows_to_boundary_with_unit(
    rows: &[Vec<String>],
    close_polygon: bool,
    angle_unit: survey::AngleUnit,
) -> Result<(String, survey::Boundary), String> {
    let mut csv = String::from(header_for_angle_unit(angle_unit));
    let mut segment_count = 0usize;

    for (index, raw_row) in rows.iter().enumerate() {
        let cell = |col: usize| raw_row.get(col).map(|s| s.trim()).unwrap_or("");
        let row_num = index + 1;
        match angle_unit {
            survey::AngleUnit::Gons => {
                let distance = cell(0);
                let gons_raw = cell(1);
                let kind_raw = cell(2);
                let radius_raw = cell(3);
                let lr_raw = cell(4);

                let all_default_or_blank = distance.is_empty()
                    && radius_raw.is_empty()
                    && (gons_raw.is_empty() || gons_raw == "0" || gons_raw == "0.0000");
                if all_default_or_blank {
                    continue;
                }
                let dist_num: f64 = distance
                    .parse()
                    .map_err(|_| format!("Row {row_num}: Distance must be a positive number."))?;
                if !dist_num.is_finite() || dist_num <= 0.0 {
                    return Err(format!(
                        "Row {row_num}: Distance must be greater than zero."
                    ));
                }
                let gons_text = if gons_raw.is_empty() { "0.0000" } else { gons_raw };
                let gons = survey::parse_gon(gons_text)
                    .map_err(|msg| format!("Row {row_num}: {msg}"))?;
                let gons_formatted = format_gons_cell(gons);
                let kind = match kind_raw.to_uppercase().as_str() {
                    "" | "LINE" | "LINEA" | "LÍNEA" => "Line",
                    "ARC" | "ARCO" => "Arc",
                    other => {
                        return Err(format!(
                            "Row {row_num}: Type must be Line or Arc (found '{other}')."
                        ))
                    }
                };
                let lr = match lr_raw.to_uppercase().as_str() {
                    "" | "R" | "D" => "R",
                    "L" | "I" => "L",
                    other => {
                        return Err(format!(
                            "Row {row_num}: L/R must be R or L (found '{other}')."
                        ))
                    }
                };
                let radius = if kind == "Arc" { radius_raw } else { "" };
                let line = [distance, gons_formatted.as_str(), kind, radius, lr]
                    .into_iter()
                    .map(csv_escape_field)
                    .collect::<Vec<_>>()
                    .join(",");
                csv.push_str(&line);
                csv.push('\n');
                segment_count += 1;
            }
            survey::AngleUnit::AzimuthDeg => {
                let distance = cell(0);
                let deg_raw = cell(1);
                let kind_raw = cell(2);
                let radius_raw = cell(3);
                let lr_raw = cell(4);

                let all_default_or_blank = distance.is_empty()
                    && radius_raw.is_empty()
                    && (deg_raw.is_empty()
                        || deg_raw == "0"
                        || deg_raw == "0° 00' 00\""
                        || deg_raw == "0.0");
                if all_default_or_blank {
                    continue;
                }
                let dist_num: f64 = distance
                    .parse()
                    .map_err(|_| format!("Row {row_num}: Distance must be a positive number."))?;
                if !dist_num.is_finite() || dist_num <= 0.0 {
                    return Err(format!(
                        "Row {row_num}: Distance must be greater than zero."
                    ));
                }
                let deg_text = if deg_raw.is_empty() { "0" } else { deg_raw };
                let deg = survey::parse_azimuth_deg(deg_text)
                    .map_err(|msg| format!("Row {row_num}: {msg}"))?;
                let deg_formatted = format_azimuth_deg_cell(deg);
                let kind = match kind_raw.to_uppercase().as_str() {
                    "" | "LINE" | "LINEA" | "LÍNEA" => "Line",
                    "ARC" | "ARCO" => "Arc",
                    other => {
                        return Err(format!(
                            "Row {row_num}: Type must be Line or Arc (found '{other}')."
                        ))
                    }
                };
                let lr = match lr_raw.to_uppercase().as_str() {
                    "" | "R" | "D" => "R",
                    "L" | "I" => "L",
                    other => {
                        return Err(format!(
                            "Row {row_num}: L/R must be R or L (found '{other}')."
                        ))
                    }
                };
                let radius = if kind == "Arc" { radius_raw } else { "" };
                let line = [distance, deg_formatted.as_str(), kind, radius, lr]
                    .into_iter()
                    .map(csv_escape_field)
                    .collect::<Vec<_>>()
                    .join(",");
                csv.push_str(&line);
                csv.push('\n');
                segment_count += 1;
            }
            survey::AngleUnit::DmsBearings => {
                let distance = cell(0);
                let ns_raw = cell(1);
                let deg_raw = cell(2);
                let min_raw = cell(3);
                let sec_raw = cell(4);
                let ew_raw = cell(5);
                let kind_raw = cell(6);
                let radius_raw = cell(7);
                let lr_raw = cell(8);

                let all_default_or_blank = distance.is_empty()
                    && radius_raw.is_empty()
                    && (deg_raw.is_empty() || deg_raw == "0")
                    && (min_raw.is_empty() || min_raw == "0")
                    && (sec_raw.is_empty() || sec_raw == "0");
                if all_default_or_blank {
                    continue;
                }

                let dist_num: f64 = distance
                    .parse()
                    .map_err(|_| format!("Row {row_num}: Distance must be a positive number."))?;
                if !dist_num.is_finite() || dist_num <= 0.0 {
                    return Err(format!(
                        "Row {row_num}: Distance must be greater than zero."
                    ));
                }

                let ns = match ns_raw.to_uppercase().as_str() {
                    "" | "N" => "N",
                    "S" => "S",
                    other => {
                        return Err(format!(
                            "Row {row_num}: N/S must be N or S (found '{other}')."
                        ))
                    }
                };
                let ew = match ew_raw.to_uppercase().as_str() {
                    "" | "E" => "E",
                    "W" | "O" => "W",
                    other => {
                        return Err(format!(
                            "Row {row_num}: E/W must be E, W, or O (found '{other}')."
                        ))
                    }
                };
                let kind = match kind_raw.to_uppercase().as_str() {
                    "" | "LINE" | "LINEA" | "LÍNEA" => "Line",
                    "ARC" | "ARCO" => "Arc",
                    other => {
                        return Err(format!(
                            "Row {row_num}: Type must be Line or Arc (found '{other}')."
                        ))
                    }
                };
                let lr = match lr_raw.to_uppercase().as_str() {
                    "" | "R" | "D" => "R",
                    "L" | "I" => "L",
                    other => {
                        return Err(format!(
                            "Row {row_num}: L/R must be R or L (found '{other}')."
                        ))
                    }
                };
                let deg = if deg_raw.is_empty() { "0" } else { deg_raw };
                let min = if min_raw.is_empty() { "0" } else { min_raw };
                let sec = if sec_raw.is_empty() { "0" } else { sec_raw };
                let bearing = format!("{deg}° {min}' {sec}\"");
                let radius = if kind == "Arc" { radius_raw } else { "" };

                let line = [distance, ns, &bearing, ew, kind, radius, lr]
                    .into_iter()
                    .map(csv_escape_field)
                    .collect::<Vec<_>>()
                    .join(",");
                csv.push_str(&line);
                csv.push('\n');
                segment_count += 1;
            }
        }
    }

    if segment_count == 0 {
        return Err("Enter at least one property-line segment.".to_string());
    }
    if close_polygon {
        match angle_unit {
            survey::AngleUnit::DmsBearings => csv.push_str(",,,,Close,,\n"),
            survey::AngleUnit::Gons | survey::AngleUnit::AzimuthDeg => csv.push_str(",,Close,,\n"),
        }
    }

    let boundary = survey::from_csv(&csv)?;
    Ok((csv, boundary))
}

fn live_table_preview_and_summary(
    rows: &[Vec<String>],
    close_polygon: bool,
    angle_unit: survey::AngleUnit,
) -> (Vec<ocs_plugin_api::dialog::SketchItem>, String) {
    let preview_prefix = survey::OutputLanguage::from_host_env().default_station_prefix();
    match dialog_rows_to_boundary_with_unit(rows, close_polygon, angle_unit) {
        Ok((_csv, boundary)) => {
            let report = survey::closure_report_from_boundary(&boundary);
            let items = drafting::build_dialog_sketch_preview(
                Some(&boundary),
                None,
                [0.0, 0.0],
                preview_prefix,
                TABLE_PREVIEW_W,
                TABLE_PREVIEW_H,
            );
            let summary = if report.closed {
                let area = report.area.unwrap_or(0.0);
                format!(
                    "Segments: {} | Perimeter: {:.2} m | Area: {} m² ({} ha) | Status: Closed",
                    report.segment_count,
                    report.perimeter,
                    survey::format_grouped_number(area, 2, true),
                    survey::format_grouped_number(
                        survey::AreaUnit::Hectares.convert_from_m2(area),
                        4,
                        true
                    ),
                )
            } else {
                format!(
                    "Segments: {} | Length: {:.2} m | Closure Gap: {:.3} m ({})",
                    report.segment_count,
                    report.perimeter,
                    report.closure_gap,
                    report.precision_text(),
                )
            };
            (items, summary)
        }
        Err(_) => (
            drafting::build_dialog_sketch_preview(
                None,
                None,
                [0.0, 0.0],
                preview_prefix,
                TABLE_PREVIEW_W,
                TABLE_PREVIEW_H,
            ),
            "Enter segment distances & angles to see live area, perimeter, and closure preview."
                .to_string(),
        ),
    }
}

fn extract_dialog_table_and_close(
    values: &HashMap<String, DialogValue>,
    fallback_rows: &[Vec<String>],
    fallback_close: bool,
) -> (Vec<Vec<String>>, bool) {
    let rows = match values.get(DIALOG_TABLE_ID) {
        Some(DialogValue::Table(rows)) => rows.clone(),
        _ => fallback_rows.to_vec(),
    };
    let close_polygon = match values.get(DIALOG_CLOSE_ID) {
        Some(DialogValue::Bool(checked)) => *checked,
        _ => fallback_close,
    };
    (rows, close_polygon)
}

fn build_table_dialog(
    title: &str,
    rows: &[Vec<String>],
    close_polygon: bool,
    angle_unit: survey::AngleUnit,
    refresh_option: Option<bool>,
    error: Option<&str>,
) -> DialogDef {
    let mut dialog = DialogDef::new(title)
        .width(DIALOG_WIDTH)
        .submit_label("Accept")
        .cancel_label("Cancel");
    if let Some(err) = error {
        dialog = dialog.with_row(DialogRow::single(DialogControl::StyledText {
            text: format!("Invalid input: {err}"),
            style: TextStyle::Danger,
            align_h: None,
        }));
    }
    let (headers, columns, col_widths, help_text) = match angle_unit {
        survey::AngleUnit::DmsBearings => (
            vec![
                "Distance".to_string(),
                "N/S".to_string(),
                "Deg".to_string(),
                "Min".to_string(),
                "Sec".to_string(),
                "E/W".to_string(),
                "Type".to_string(),
                "Radius".to_string(),
                "L/R".to_string(),
            ],
            vec![
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["N".to_string(), "S".to_string()],
                },
                TableColumnKind::Text,
                TableColumnKind::Text,
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["E".to_string(), "W".to_string()],
                },
                TableColumnKind::Choice {
                    options: vec!["Line".to_string(), "Arc".to_string()],
                },
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["R".to_string(), "L".to_string()],
                },
            ],
            vec![3, 2, 2, 2, 2, 2, 2, 3, 2],
            "Bearings: DMS 0°–90° from North (+Y) toward E/W (O = W). Right-click any cell to fill its column.",
        ),
        survey::AngleUnit::Gons => (
            vec![
                "Distance".to_string(),
                "Gons (0-400)".to_string(),
                "Type".to_string(),
                "Radius".to_string(),
                "L/R".to_string(),
            ],
            vec![
                TableColumnKind::Text,
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["Line".to_string(), "Arc".to_string()],
                },
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["R".to_string(), "L".to_string()],
                },
            ],
            vec![3, 4, 2, 3, 2],
            "Angles: GONS 0.0000–400.0000 clockwise from North (+Y; 100 = E, 200 = S, 300 = W). Right-click any cell to fill its column.",
        ),
        survey::AngleUnit::AzimuthDeg => (
            vec![
                "Distance".to_string(),
                "Azimuth (0°-360°)".to_string(),
                "Type".to_string(),
                "Radius".to_string(),
                "L/R".to_string(),
            ],
            vec![
                TableColumnKind::Text,
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["Line".to_string(), "Arc".to_string()],
                },
                TableColumnKind::Text,
                TableColumnKind::Choice {
                    options: vec!["R".to_string(), "L".to_string()],
                },
            ],
            vec![3, 4, 2, 3, 2],
            "Angles: Azimuth 0°–360° clockwise from North (+Y; 90° = E, 180° = S, 270° = W). Accepts DMS or decimal degrees.",
        ),
    };
    let (preview_items, summary_text) =
        live_table_preview_and_summary(rows, close_polygon, angle_unit);
    dialog = dialog
        .with_row(DialogRow::single(DialogControl::Choice {
            id: DIALOG_ANGLE_UNIT_ID.to_string(),
            label: "Angle unit".to_string(),
            options: survey::AngleUnit::dialog_options(),
            default_index: angle_unit.choice_index(),
        }))
        .with_row(DialogRow::single(DialogControl::TypedTable {
            id: DIALOG_TABLE_ID.to_string(),
            label: Some("Survey Segments".to_string()),
            headers,
            rows: rows.to_vec(),
            allow_add: true,
            allow_delete: true,
            columns,
        }))
        .column_widths(DIALOG_TABLE_ID, col_widths)
        .with_row(DialogRow::new(vec![
            DialogControl::Checkbox {
                id: DIALOG_CLOSE_ID.to_string(),
                label: "Add a final segment to close the polygon".to_string(),
                default: close_polygon,
            },
            DialogControl::Button {
                id: DIALOG_BOWDITCH_ID.to_string(),
                label: "Adjust Closure (Bowditch)".to_string(),
                action: None,
                align_h: None,
                width: None,
            },
        ]))
        .with_row(DialogRow::single(DialogControl::Label {
            id: DIALOG_SUMMARY_ID.to_string(),
            text: summary_text,
            align_h: None,
        }))
        .with_row(DialogRow::single(DialogControl::Sketch {
            id: DIALOG_PREVIEW_ID.to_string(),
            width: TABLE_PREVIEW_W,
            height: TABLE_PREVIEW_H,
            items: preview_items,
        }));
    if let Some(refresh_default) = refresh_option {
        dialog = dialog.with_row(DialogRow::single(DialogControl::Checkbox {
            id: DIALOG_REFRESH_ID.to_string(),
            label: "Refresh linked tags, area, stations & table".to_string(),
            default: refresh_default,
        }));
    }
    dialog = dialog.with_row(DialogRow::single(DialogControl::InfoText {
        text: help_text.to_string(),
        align_h: None,
    }));
    dialog
}

#[allow(clippy::too_many_arguments)]
fn handle_table_dialog_action(
    event: DialogEvent,
    rows: &mut Vec<Vec<String>>,
    close_polygon: &mut bool,
    angle_unit: &mut survey::AngleUnit,
    shared_unit: &Arc<Mutex<survey::AngleUnit>>,
    title: &str,
    refresh_option: Option<&mut bool>,
    error: Option<&str>,
) -> DialogActionResponse {
    if let Some(refresh_slot) = refresh_option {
        if let Some(DialogValue::Bool(val)) = event.current_values.get(DIALOG_REFRESH_ID) {
            *refresh_slot = *val;
        }
        return handle_table_dialog_action_inner(
            event,
            rows,
            close_polygon,
            angle_unit,
            shared_unit,
            title,
            Some(*refresh_slot),
            error,
        );
    }
    handle_table_dialog_action_inner(
        event,
        rows,
        close_polygon,
        angle_unit,
        shared_unit,
        title,
        None,
        error,
    )
}

#[allow(clippy::too_many_arguments)]
fn handle_table_dialog_action_inner(
    event: DialogEvent,
    rows: &mut Vec<Vec<String>>,
    close_polygon: &mut bool,
    angle_unit: &mut survey::AngleUnit,
    shared_unit: &Arc<Mutex<survey::AngleUnit>>,
    title: &str,
    refresh_option: Option<bool>,
    error: Option<&str>,
) -> DialogActionResponse {
    if event.control_id == DIALOG_TABLE_ID && event.action == "add_row" {
        let (mut live_rows, live_close) =
            extract_dialog_table_and_close(&event.current_values, rows, *close_polygon);
        *close_polygon = live_close;
        if let Some(last) = live_rows.last_mut() {
            if last.iter().all(|c| c.trim().is_empty()) {
                *last = starter_dialog_row_for_unit(*angle_unit);
            }
        }
        *rows = live_rows.clone();
        let (items, summary) =
            live_table_preview_and_summary(&live_rows, *close_polygon, *angle_unit);
        let mut updates = HashMap::new();
        updates.insert(DIALOG_TABLE_ID.to_string(), DialogValue::Table(live_rows));
        updates.insert(DIALOG_PREVIEW_ID.to_string(), DialogValue::Sketch(items));
        updates.insert(DIALOG_SUMMARY_ID.to_string(), DialogValue::Text(summary));
        return DialogActionResponse::UpdateValues(updates);
    }
    if event.control_id == DIALOG_BOWDITCH_ID {
        let (live_rows, live_close) =
            extract_dialog_table_and_close(&event.current_values, rows, *close_polygon);
        *close_polygon = live_close;
        let mut updates = HashMap::new();
        match dialog_rows_to_boundary_with_unit(&live_rows, live_close, *angle_unit)
            .and_then(|(csv, _)| survey::bowditch_adjust_csv(&csv))
        {
            Ok((adj_csv, _adj_boundary, before)) => {
                let (_u, adj_rows, _cl) = csv_to_dialog_rows_with_unit(&adj_csv);
                *rows = adj_rows.clone();
                *close_polygon = false;
                let (items, summary) =
                    live_table_preview_and_summary(&adj_rows, false, *angle_unit);
                updates.insert(DIALOG_TABLE_ID.to_string(), DialogValue::Table(adj_rows));
                updates.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(false));
                updates.insert(DIALOG_PREVIEW_ID.to_string(), DialogValue::Sketch(items));
                updates.insert(
                    DIALOG_SUMMARY_ID.to_string(),
                    DialogValue::Text(format!(
                        "Bowditch adjusted (was gap {:.4} m, {}) — {summary}",
                        before.closure_gap,
                        before.precision_text()
                    )),
                );
            }
            Err(msg) => {
                updates.insert(
                    DIALOG_SUMMARY_ID.to_string(),
                    DialogValue::Text(format!("Bowditch: {msg}")),
                );
            }
        }
        return DialogActionResponse::UpdateValues(updates);
    }
    if event.control_id == DIALOG_TABLE_ID || event.control_id == DIALOG_CLOSE_ID {
        let (live_rows, live_close) =
            extract_dialog_table_and_close(&event.current_values, rows, *close_polygon);
        *rows = live_rows.clone();
        *close_polygon = live_close;
        let (items, summary) =
            live_table_preview_and_summary(&live_rows, *close_polygon, *angle_unit);
        let mut updates = HashMap::new();
        updates.insert(DIALOG_PREVIEW_ID.to_string(), DialogValue::Sketch(items));
        updates.insert(DIALOG_SUMMARY_ID.to_string(), DialogValue::Text(summary));
        return DialogActionResponse::UpdateValues(updates);
    }
    if event.control_id != DIALOG_ANGLE_UNIT_ID {
        return DialogActionResponse::None;
    }
    let next_unit = match event.value {
        Some(DialogValue::Choice { index, .. }) => survey::AngleUnit::from_choice_index(index),
        _ => extract_angle_unit(&event.current_values, *angle_unit),
    };
    let (live_rows, live_close) =
        extract_dialog_table_and_close(&event.current_values, rows, *close_polygon);
    *close_polygon = live_close;
    *rows = convert_dialog_rows(&live_rows, *angle_unit, next_unit);
    *angle_unit = next_unit;
    set_shared_angle_unit(shared_unit, next_unit);
    DialogActionResponse::ReplaceDialog(Box::new(build_table_dialog(
        title,
        rows,
        *close_polygon,
        *angle_unit,
        refresh_option,
        error,
    )))
}

fn arc_preview_wire(from: [f64; 3], to: [f64; 3], bulge: f64) -> PreviewWire {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let chord = dx.hypot(dy);
    if chord <= 1.0e-9 || bulge.abs() <= 1.0e-12 {
        return PreviewWire::line(from, to, None);
    }
    let theta = 4.0 * bulge.atan();
    let offset = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
    let cx = (from[0] + to[0]) * 0.5 + (-dy / chord) * offset;
    let cy = (from[1] + to[1]) * 0.5 + (dx / chord) * offset;
    let radius = (from[0] - cx).hypot(from[1] - cy);
    let a_from = (from[1] - cy).atan2(from[0] - cx);
    let a_to = (to[1] - cy).atan2(to[0] - cx);
    let (start_angle_rad, end_angle_rad) = if bulge > 0.0 {
        (a_from, a_from + theta)
    } else {
        (a_to, a_to + theta.abs())
    };
    PreviewWire::arc([cx, cy, from[2]], radius, start_angle_rad, end_angle_rad, None)
}

fn preview_wires_for_boundary(boundary: &survey::Boundary, origin: [f64; 3]) -> Vec<PreviewWire> {
    let count = boundary.vertices.len();
    if count < 2 {
        return Vec::new();
    }
    let segments = if boundary.closed { count } else { count - 1 };
    let mut wires = Vec::with_capacity(segments);
    for i in 0..segments {
        let a = &boundary.vertices[i];
        let b = &boundary.vertices[(i + 1) % count];
        let from = [origin[0] + a.x, origin[1] + a.y, origin[2]];
        let to = [origin[0] + b.x, origin[1] + b.y, origin[2]];
        wires.push(arc_preview_wire(from, to, a.bulge));
    }
    wires
}

enum PlacementState {
    Editing {
        rows: Vec<Vec<String>>,
        close_polygon: bool,
        angle_unit: survey::AngleUnit,
        error: Option<String>,
    },
    Ready {
        boundary: survey::Boundary,
        table_csv: String,
    },
    Canceled,
}

fn new_place_boundary(
    initial: &str,
    layer: String,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
) -> PlaceBoundary {
    let (angle_unit, rows, close_polygon) = csv_to_dialog_rows_with_unit(initial);
    PlaceBoundary {
        state: PlacementState::Editing {
            rows,
            close_polygon,
            angle_unit,
            error: None,
        },
        layer,
        shared_unit,
    }
}

struct PlaceBoundary {
    state: PlacementState,
    layer: String,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
}

impl InteractiveCommand for PlaceBoundary {
    fn prompt(&self) -> String {
        match &self.state {
            PlacementState::Editing { .. } => {
                "Define the property line table in the dialog (Esc to cancel):".to_string()
            }
            PlacementState::Ready { boundary, .. } => format!(
                "{} Click the starting point:",
                format_boundary_summary(boundary)
            ),
            PlacementState::Canceled => "Table canceled.".to_string(),
        }
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        match &self.state {
            PlacementState::Editing {
                rows,
                close_polygon,
                angle_unit,
                error,
            } => Some(build_table_dialog(
                "New Property Line",
                rows,
                *close_polygon,
                *angle_unit,
                None,
                error.as_deref(),
            )),
            PlacementState::Ready { .. } | PlacementState::Canceled => None,
        }
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        let PlacementState::Editing {
            rows,
            close_polygon,
            angle_unit,
            error,
        } = &mut self.state
        else {
            return DialogActionResponse::None;
        };
        handle_table_dialog_action(
            event,
            rows,
            close_polygon,
            angle_unit,
            &self.shared_unit,
            "New Property Line",
            None,
            error.as_deref(),
        )
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.state = PlacementState::Canceled;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                let (fallback_rows, fallback_close, current_unit) = match &self.state {
                    PlacementState::Editing {
                        rows,
                        close_polygon,
                        angle_unit,
                        ..
                    } => (rows.as_slice(), *close_polygon, *angle_unit),
                    _ => (&[][..], false, survey::AngleUnit::DmsBearings),
                };
                let next_unit = extract_angle_unit(&values, current_unit);
                set_shared_angle_unit(&self.shared_unit, next_unit);
                let (raw_rows, close_polygon) =
                    extract_dialog_table_and_close(&values, fallback_rows, fallback_close);
                let rows = convert_dialog_rows(&raw_rows, current_unit, next_unit);
                match dialog_rows_to_boundary_with_unit(&rows, close_polygon, next_unit) {
                    Ok((table_csv, boundary)) => {
                        self.state = PlacementState::Ready {
                            boundary,
                            table_csv,
                        };
                        CommandStep::NeedPoint
                    }
                    Err(err) => {
                        self.state = PlacementState::Editing {
                            rows,
                            close_polygon,
                            angle_unit: next_unit,
                            error: Some(err),
                        };
                        CommandStep::NeedPoint
                    }
                }
            }
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        if point.iter().any(|coordinate| !coordinate.is_finite()) {
            return Vec::new();
        }
        let PlacementState::Ready { boundary, .. } = &self.state else {
            return Vec::new();
        };
        preview_wires_for_boundary(boundary, point)
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        if point.iter().any(|coordinate| !coordinate.is_finite()) {
            return CommandStep::Cancel;
        }
        let PlacementState::Ready {
            boundary,
            table_csv,
        } = &self.state
        else {
            return if matches!(self.state, PlacementState::Canceled) {
                CommandStep::Cancel
            } else {
                CommandStep::NeedPoint
            };
        };
        let polyline = make_property_polyline(point, boundary, &self.layer, table_csv);
        CommandStep::CommitAndEnd(EntityType::LwPolyline(polyline))
    }
}

struct EditBoundary {
    handle: Handle,
    origin: [f64; 3],
    rows: Vec<Vec<String>>,
    close_polygon: bool,
    angle_unit: survey::AngleUnit,
    refresh_annotations: bool,
    show_refresh_option: bool,
    error: Option<String>,
    active: bool,
    pending_edit: Arc<Mutex<Option<PendingEdit>>>,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
}

impl InteractiveCommand for EditBoundary {
    fn prompt(&self) -> String {
        "Edit the property line table in the dialog (Esc to cancel):".to_string()
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.active {
            Some(build_table_dialog(
                "Edit Property Line",
                &self.rows,
                self.close_polygon,
                self.angle_unit,
                self.show_refresh_option.then_some(self.refresh_annotations),
                self.error.as_deref(),
            ))
        } else {
            None
        }
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if !self.active {
            return DialogActionResponse::None;
        }
        let refresh_ref = self
            .show_refresh_option
            .then_some(&mut self.refresh_annotations);
        handle_table_dialog_action(
            event,
            &mut self.rows,
            &mut self.close_polygon,
            &mut self.angle_unit,
            &self.shared_unit,
            "Edit Property Line",
            refresh_ref,
            self.error.as_deref(),
        )
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.active = false;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                let next_unit = extract_angle_unit(&values, self.angle_unit);
                set_shared_angle_unit(&self.shared_unit, next_unit);
                let (raw_rows, close_polygon) =
                    extract_dialog_table_and_close(&values, &self.rows, self.close_polygon);
                if let Some(DialogValue::Bool(refresh)) = values.get(DIALOG_REFRESH_ID) {
                    self.refresh_annotations = *refresh;
                }
                self.rows = convert_dialog_rows(&raw_rows, self.angle_unit, next_unit);
                self.angle_unit = next_unit;
                self.close_polygon = close_polygon;
                match dialog_rows_to_boundary_with_unit(
                    &self.rows,
                    self.close_polygon,
                    self.angle_unit,
                ) {
                    Ok((table_csv, boundary)) => {
                        self.error = None;
                        self.active = false;
                        if let Ok(mut slot) = self.pending_edit.lock() {
                            *slot = Some(PendingEdit {
                                handle: self.handle,
                                origin: self.origin,
                                boundary,
                                table_csv,
                                refresh_annotations: self.show_refresh_option
                                    && self.refresh_annotations,
                            });
                        }
                        CommandStep::Dispatch("PL_APPLY_EDIT".to_string())
                    }
                    Err(err) => {
                        self.error = Some(err);
                        CommandStep::NeedPoint
                    }
                }
            }
        }
    }

    fn on_point(&mut self, _point: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}
enum CreationModeState {
    Choosing,
    Table(PlaceBoundary),
    Sketch(SketchBoundary),
    Rectangle(SketchRectBoundary),
    Done,
}

struct ChooseCreationModeCommand {
    layer: String,
    angle_unit: survey::AngleUnit,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
    state: CreationModeState,
}

impl ChooseCreationModeCommand {
    fn new(
        layer: String,
        angle_unit: survey::AngleUnit,
        shared_unit: Arc<Mutex<survey::AngleUnit>>,
    ) -> Self {
        Self {
            layer,
            angle_unit,
            shared_unit,
            state: CreationModeState::Choosing,
        }
    }
}

impl InteractiveCommand for ChooseCreationModeCommand {
    fn prompt(&self) -> String {
        match &self.state {
            CreationModeState::Choosing => {
                "Choose how to create the property line (Esc to cancel):".to_string()
            }
            CreationModeState::Table(cmd) => cmd.prompt(),
            CreationModeState::Sketch(cmd) => cmd.prompt(),
            CreationModeState::Rectangle(cmd) => cmd.prompt(),
            CreationModeState::Done => "Done.".to_string(),
        }
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        match &self.state {
            CreationModeState::Choosing => Some(
                DialogDef::new("Create Property Line")
                    .width(480.0)
                    .submit_label("Continue")
                    .cancel_label("Cancel")
                    .with_control(DialogControl::InfoText {
                        text: "How would you like to create the property lines?".to_string(),
                        align_h: None,
                    })
                    .with_control(DialogControl::Choice {
                        id: "mode".to_string(),
                        label: "Creation method".to_string(),
                        options: vec![
                            "Create by entering distances and bearings".to_string(),
                            "Create by sketching".to_string(),
                            "Create rectangle (2 corners)".to_string(),
                        ],
                        default_index: 0,
                    })
                    .with_control(DialogControl::Choice {
                        id: DIALOG_ANGLE_UNIT_ID.to_string(),
                        label: "Angle unit".to_string(),
                        options: survey::AngleUnit::dialog_options(),
                        default_index: self.angle_unit.choice_index(),
                    }),
            ),
            CreationModeState::Table(cmd) => cmd.modal_dialog(),
            CreationModeState::Sketch(cmd) => cmd.modal_dialog(),
            CreationModeState::Rectangle(cmd) => cmd.modal_dialog(),
            CreationModeState::Done => None,
        }
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        match &mut self.state {
            CreationModeState::Table(cmd) => cmd.on_dialog_action(event),
            _ => DialogActionResponse::None,
        }
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match &mut self.state {
            CreationModeState::Choosing => match response {
                DialogResponse::Cancelled => {
                    self.state = CreationModeState::Done;
                    CommandStep::Cancel
                }
                DialogResponse::Submitted(values) => {
                    let unit = extract_angle_unit(&values, self.angle_unit);
                    self.angle_unit = unit;
                    set_shared_angle_unit(&self.shared_unit, unit);
                    let idx = match values.get("mode") {
                        Some(DialogValue::Choice { index, .. }) => *index,
                        _ => 0,
                    };
                    match idx {
                        0 => {
                            let header = header_for_angle_unit(unit);
                            self.state = CreationModeState::Table(new_place_boundary(
                                header,
                                self.layer.clone(),
                                Arc::clone(&self.shared_unit),
                            ));
                            CommandStep::NeedPoint
                        }
                        1 => {
                            self.state = CreationModeState::Sketch(SketchBoundary::new(
                                self.layer.clone(),
                                unit,
                            ));
                            CommandStep::NeedPoint
                        }
                        _ => {
                            self.state = CreationModeState::Rectangle(SketchRectBoundary::new(
                                self.layer.clone(),
                                unit,
                            ));
                            CommandStep::NeedPoint
                        }
                    }
                }
            },
            CreationModeState::Table(cmd) => cmd.on_dialog_response(response),
            CreationModeState::Sketch(cmd) => cmd.on_dialog_response(response),
            CreationModeState::Rectangle(cmd) => cmd.on_dialog_response(response),
            CreationModeState::Done => CommandStep::Cancel,
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        match &mut self.state {
            CreationModeState::Table(cmd) => cmd.on_cursor_move(point),
            CreationModeState::Sketch(cmd) => cmd.on_cursor_move(point),
            CreationModeState::Rectangle(cmd) => cmd.on_cursor_move(point),
            CreationModeState::Choosing | CreationModeState::Done => Vec::new(),
        }
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        match &mut self.state {
            CreationModeState::Table(cmd) => cmd.on_point(point),
            CreationModeState::Sketch(cmd) => cmd.on_point(point),
            CreationModeState::Rectangle(cmd) => cmd.on_point(point),
            CreationModeState::Choosing | CreationModeState::Done => CommandStep::NeedPoint,
        }
    }

    fn on_enter(&mut self) -> CommandStep {
        match &mut self.state {
            CreationModeState::Table(cmd) => cmd.on_enter(),
            CreationModeState::Sketch(cmd) => cmd.on_enter(),
            CreationModeState::Rectangle(cmd) => cmd.on_enter(),
            CreationModeState::Choosing => CommandStep::NeedPoint,
            CreationModeState::Done => CommandStep::Done,
        }
    }

    fn on_undo_step(&mut self) -> Option<CommandStep> {
        match &mut self.state {
            CreationModeState::Table(cmd) => cmd.on_undo_step(),
            CreationModeState::Sketch(cmd) => cmd.on_undo_step(),
            CreationModeState::Rectangle(cmd) => cmd.on_undo_step(),
            CreationModeState::Choosing | CreationModeState::Done => None,
        }
    }

    fn drafting_base(&self) -> Option<[f64; 3]> {
        match &self.state {
            CreationModeState::Table(cmd) => cmd.drafting_base(),
            CreationModeState::Sketch(cmd) => cmd.drafting_base(),
            CreationModeState::Rectangle(cmd) => cmd.drafting_base(),
            CreationModeState::Choosing | CreationModeState::Done => None,
        }
    }
}

struct SketchBoundary {
    vertices: Vec<[f64; 3]>,
    cursor: Option<[f64; 3]>,
    layer: String,
    angle_unit: survey::AngleUnit,
}

impl SketchBoundary {
    fn new(layer: String, angle_unit: survey::AngleUnit) -> Self {
        Self {
            vertices: Vec::new(),
            cursor: None,
            layer,
            angle_unit,
        }
    }

    fn build_polyline_step(&self, closed: bool) -> CommandStep {
        if self.vertices.len() < 2 || (closed && self.vertices.len() < 3) {
            return CommandStep::Cancel;
        }
        let bulges = vec![0.0; self.vertices.len()];
        let boundary = survey::boundary_from_points(&self.vertices, &bulges, closed);
        let csv = table_from_polyline_with_unit(&self.vertices, &bulges, closed, self.angle_unit);
        let polyline = make_property_polyline(self.vertices[0], &boundary, &self.layer, &csv);
        CommandStep::CommitAndEnd(EntityType::LwPolyline(polyline))
    }
}

impl InteractiveCommand for SketchBoundary {
    fn prompt(&self) -> String {
        if self.vertices.is_empty() {
            return "Sketch Property Line: Pick first corner point (Esc to cancel):".to_string();
        }
        let last = *self.vertices.last().unwrap();
        let live_segment = self.cursor.and_then(|c| {
            let dx = c[0] - last[0];
            let dy = c[1] - last[1];
            let dist = dx.hypot(dy);
            if dist <= 1.0e-6 {
                None
            } else {
                let bearing = survey::format_direction(
                    dx,
                    dy,
                    self.angle_unit,
                    survey::BearingFormat::Spaced,
                );
                Some(format!(" [{bearing}, {dist:.2}]"))
            }
        }).unwrap_or_default();

        if self.vertices.len() < 3 {
            format!(
                "Sketch Property Line ({} pts){live_segment}: Pick next point:",
                self.vertices.len()
            )
        } else {
            format!(
                "Sketch Property Line ({} pts){live_segment}: Pick next point, click Start, or Enter to close:",
                self.vertices.len()
            )
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        if !point.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        let snapped = if let Some(first) = self.vertices.first() {
            [point[0], point[1], first[2]]
        } else {
            point
        };
        self.cursor = Some(snapped);
        let mut wires = Vec::new();
        for pair in self.vertices.windows(2) {
            wires.push(PreviewWire::line(pair[0], pair[1], None));
        }
        if let Some(&last) = self.vertices.last() {
            if (snapped[0] - last[0]).hypot(snapped[1] - last[1]) > 1.0e-9 {
                wires.push(PreviewWire::line(last, snapped, None));
            }
            if self.vertices.len() >= 2 {
                let first = self.vertices[0];
                if (snapped[0] - first[0]).hypot(snapped[1] - first[1]) > 1.0e-9 {
                    wires.push(PreviewWire::line(
                        snapped,
                        first,
                        Some([0.45, 0.75, 1.0, 0.65]),
                    ));
                }
            }
        }
        wires
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        if !point.iter().all(|v| v.is_finite()) {
            return CommandStep::Cancel;
        }
        let z = self.vertices.first().map(|v| v[2]).unwrap_or(point[2]);
        let pt = [point[0], point[1], z];

        if let Some(&last) = self.vertices.last() {
            if (pt[0] - last[0]).hypot(pt[1] - last[1]) <= 1.0e-6 {
                return CommandStep::NeedPoint;
            }
        }
        if self.vertices.len() >= 3 {
            let first = self.vertices[0];
            if (pt[0] - first[0]).hypot(pt[1] - first[1]) <= 1.0e-3 {
                return self.build_polyline_step(true);
            }
        }
        self.vertices.push(pt);
        self.cursor = None;
        CommandStep::NeedPoint
    }

    fn on_enter(&mut self) -> CommandStep {
        if self.vertices.len() >= 3 {
            self.build_polyline_step(true)
        } else if self.vertices.len() == 2 {
            self.build_polyline_step(false)
        } else {
            CommandStep::Cancel
        }
    }

    fn on_undo_step(&mut self) -> Option<CommandStep> {
        if self.vertices.pop().is_some() {
            self.cursor = None;
            Some(CommandStep::NeedPoint)
        } else {
            None
        }
    }

    fn drafting_base(&self) -> Option<[f64; 3]> {
        self.vertices.last().copied()
    }
}

struct SketchRectBoundary {
    first: Option<[f64; 3]>,
    cursor: Option<[f64; 3]>,
    layer: String,
    angle_unit: survey::AngleUnit,
}

impl SketchRectBoundary {
    fn new(layer: String, angle_unit: survey::AngleUnit) -> Self {
        Self {
            first: None,
            cursor: None,
            layer,
            angle_unit,
        }
    }

    fn rect_corners(a: [f64; 3], b: [f64; 3]) -> Vec<[f64; 3]> {
        let min_x = a[0].min(b[0]);
        let max_x = a[0].max(b[0]);
        let min_y = a[1].min(b[1]);
        let max_y = a[1].max(b[1]);
        vec![
            [min_x, min_y, a[2]],
            [max_x, min_y, a[2]],
            [max_x, max_y, a[2]],
            [min_x, max_y, a[2]],
        ]
    }
}

impl InteractiveCommand for SketchRectBoundary {
    fn prompt(&self) -> String {
        let Some(first) = self.first else {
            return "Sketch Property Rectangle: Pick first corner (Esc to cancel):".to_string();
        };
        if let Some(c) = self.cursor {
            let w = (c[0] - first[0]).abs();
            let h = (c[1] - first[1]).abs();
            format!(
                "Sketch Property Rectangle [{w:.2} x {h:.2}, area {:.2}]: Pick opposite corner:",
                w * h
            )
        } else {
            "Sketch Property Rectangle: Pick opposite corner:".to_string()
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        if !point.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        let Some(first) = self.first else {
            return Vec::new();
        };
        self.cursor = Some([point[0], point[1], first[2]]);
        let corners = Self::rect_corners(first, point);
        (0..4)
            .map(|i| PreviewWire::line(corners[i], corners[(i + 1) % 4], None))
            .collect()
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        if !point.iter().all(|v| v.is_finite()) {
            return CommandStep::Cancel;
        }
        let Some(first) = self.first else {
            self.first = Some(point);
            return CommandStep::NeedPoint;
        };
        if (point[0] - first[0]).abs() <= 1.0e-6 || (point[1] - first[1]).abs() <= 1.0e-6 {
            return CommandStep::NeedPoint;
        }
        let corners = Self::rect_corners(first, point);
        let bulges = vec![0.0; 4];
        let boundary = survey::boundary_from_points(&corners, &bulges, true);
        let csv = table_from_polyline_with_unit(&corners, &bulges, true, self.angle_unit);
        let polyline = make_property_polyline(corners[0], &boundary, &self.layer, &csv);
        CommandStep::CommitAndEnd(EntityType::LwPolyline(polyline))
    }

    fn on_undo_step(&mut self) -> Option<CommandStep> {
        if self.first.take().is_some() {
            self.cursor = None;
            Some(CommandStep::NeedPoint)
        } else {
            None
        }
    }

    fn drafting_base(&self) -> Option<[f64; 3]> {
        self.first
    }
}

struct PickSingleBoundaryCommand {
    prompt_text: String,
    dispatch_cmd: &'static str,
    pending_pick: Arc<Mutex<Vec<Handle>>>,
}

impl PickSingleBoundaryCommand {
    fn new(
        prompt_text: impl Into<String>,
        dispatch_cmd: &'static str,
        pending_pick: Arc<Mutex<Vec<Handle>>>,
    ) -> Self {
        Self {
            prompt_text: prompt_text.into(),
            dispatch_cmd,
            pending_pick,
        }
    }
}

impl InteractiveCommand for PickSingleBoundaryCommand {
    fn prompt(&self) -> String {
        self.prompt_text.clone()
    }

    fn needs_object_pick(&self) -> bool {
        true
    }

    fn on_object_pick(&mut self, handle: Handle, _pt: [f64; 3]) -> CommandStep {
        if let Ok(mut slot) = self.pending_pick.lock() {
            *slot = vec![handle];
        }
        CommandStep::Dispatch(self.dispatch_cmd.to_string())
    }

    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}

struct TagOptionsCommand {
    handle: Handle,
    text_height: f64,
    unit_suffix: String,
    decimals: usize,
    include_tick: bool,
    label_stations: bool,
    station_prefix: String,
    language: survey::OutputLanguage,
    replace_existing: bool,
    angle_unit: survey::AngleUnit,
    error: Option<String>,
    active: bool,
    pending_tag: Arc<Mutex<Option<PendingTagApply>>>,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
    shared_language: Arc<Mutex<survey::OutputLanguage>>,
}

impl InteractiveCommand for TagOptionsCommand {
    fn prompt(&self) -> String {
        "Configure property line segment tags (Esc to cancel):".to_string()
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if !self.active {
            return None;
        }
        let mut dialog = DialogDef::new("Tag Property Line Segments")
            .width(480.0)
            .submit_label("Apply Tags")
            .cancel_label("Cancel");
        if let Some(err) = &self.error {
            dialog = dialog.with_control(DialogControl::StyledText {
                text: format!("Invalid option: {err}"),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        dialog = dialog
            .with_control(DialogControl::Choice {
                id: DIALOG_ANGLE_UNIT_ID.to_string(),
                label: "Angle unit".to_string(),
                options: survey::AngleUnit::dialog_options(),
                default_index: self.angle_unit.choice_index(),
            })
            .with_row(DialogRow::new(vec![
                DialogControl::Number {
                    id: "height".to_string(),
                    label: "Text height".to_string(),
                    default: self.text_height,
                    min: Some(0.01),
                    max: Some(1000.0),
                    step: Some(0.1),
                },
                DialogControl::Text {
                    id: "unit".to_string(),
                    label: "Distance unit".to_string(),
                    default: self.unit_suffix.clone(),
                },
                DialogControl::Number {
                    id: "decimals".to_string(),
                    label: "Decimals".to_string(),
                    default: self.decimals as f64,
                    min: Some(0.0),
                    max: Some(6.0),
                    step: Some(1.0),
                },
            ]))
            .with_control(DialogControl::Checkbox {
                id: "tick".to_string(),
                label: "Draw midpoint perpendicular tick line".to_string(),
                default: self.include_tick,
            })
            .with_row(DialogRow::new(vec![
                DialogControl::Checkbox {
                    id: "label_stations".to_string(),
                    label: "Label corner stations (e.g. E1, St.1)".to_string(),
                    default: self.label_stations,
                },
                DialogControl::Text {
                    id: "station_prefix".to_string(),
                    label: "Station prefix".to_string(),
                    default: self.station_prefix.clone(),
                },
            ]))
            .with_control(DialogControl::Checkbox {
                id: "replace".to_string(),
                label: "Replace existing segment tags on this boundary".to_string(),
                default: self.replace_existing,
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
                self.decimals = match values.get("decimals") {
                    Some(DialogValue::Number(v)) if v.is_finite() && *v >= 0.0 => {
                        (*v as usize).min(6)
                    }
                    _ => self.decimals,
                };
                if let Some(DialogValue::Text(s)) = values.get("unit") {
                    self.unit_suffix = s.trim().to_string();
                }
                self.include_tick =
                    matches!(values.get("tick"), Some(DialogValue::Bool(true)) | None);
                if let Some(DialogValue::Bool(ls)) = values.get("label_stations") {
                    self.label_stations = *ls;
                }
                if let Some(DialogValue::Text(p)) = values.get("station_prefix") {
                    self.station_prefix = p.trim().to_string();
                }
                self.replace_existing =
                    matches!(values.get("replace"), Some(DialogValue::Bool(true)) | None);
                self.angle_unit = extract_angle_unit(&values, self.angle_unit);
                set_shared_angle_unit(&self.shared_unit, self.angle_unit);
                if let Ok(mut slot) = self.shared_language.lock() {
                    *slot = self.language;
                }

                let height = match values.get("height") {
                    Some(DialogValue::Number(v)) if v.is_finite() && *v > 0.0 => *v,
                    _ => {
                        self.error = Some("Text height must be positive.".to_string());
                        return CommandStep::NeedPoint;
                    }
                };
                self.text_height = height;

                self.error = None;
                self.active = false;
                if let Ok(mut slot) = self.pending_tag.lock() {
                    *slot = Some(PendingTagApply {
                        handle: self.handle,
                        text_height: self.text_height,
                        decimals: self.decimals,
                        unit_suffix: self.unit_suffix.clone(),
                        include_tick: self.include_tick,
                        label_stations: self.label_stations,
                        station_prefix: self.station_prefix.clone(),
                        replace_existing: self.replace_existing,
                        angle_unit: self.angle_unit,
                    });
                }
                CommandStep::Dispatch("PL_APPLY_TAG".to_string())
            }
        }
    }

    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScheduleTableStage {
    Dialog,
    PlacePoint,
    Done,
}

struct ScheduleTableCommand {
    handle: Handle,
    segments: Vec<drafting::SegmentGeometry>,
    closed_area: Option<f64>,
    total_perimeter: f64,
    error: Option<String>,
    stage: ScheduleTableStage,
    title: String,
    text_height: f64,
    decimals: usize,
    compact_bearing: bool,
    label_stations: bool,
    replace_existing: bool,
    include_summary_row: bool,
    include_coordinates: bool,
    include_curve_column: bool,
    angle_unit: survey::AngleUnit,
    language: survey::OutputLanguage,
    station_prefix: String,
    cached_layout: Option<(Vec<f64>, Vec<f64>)>,
    pending_table: Arc<Mutex<Option<PendingTableApply>>>,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
    shared_language: Arc<Mutex<survey::OutputLanguage>>,
}

impl ScheduleTableCommand {
    fn table_options(&self) -> drafting::TableBuildOptions<'_> {
        drafting::TableBuildOptions {
            title: &self.title,
            text_height: self.text_height,
            decimals: self.decimals,
            compact_bearing: self.compact_bearing,
            angle_unit: self.angle_unit,
            language: self.language,
            station_prefix: &self.station_prefix,
            include_summary_row: self.include_summary_row,
            include_coordinates: self.include_coordinates,
            include_curve_column: self.include_curve_column,
            closed_area: self.closed_area,
            total_perimeter: self.total_perimeter,
        }
    }
}

impl InteractiveCommand for ScheduleTableCommand {
    fn prompt(&self) -> String {
        match self.stage {
            ScheduleTableStage::Dialog => {
                "Configure Property Line data table (Esc to cancel):".to_string()
            }
            ScheduleTableStage::PlacePoint => format!(
                "Click top-left insertion point for '{}' ({} rows):",
                self.title,
                self.segments.len()
            ),
            ScheduleTableStage::Done => "Table inserted.".to_string(),
        }
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.stage != ScheduleTableStage::Dialog {
            return None;
        }
        let mut dialog = DialogDef::new("Bearings and Distances Table")
            .width(520.0)
            .submit_label("Place Table")
            .cancel_label("Cancel");
        if let Some(err) = &self.error {
            dialog = dialog.with_control(DialogControl::StyledText {
                text: format!("Invalid option: {err}"),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        dialog = dialog
            .with_row(DialogRow::new(vec![
                DialogControl::Choice {
                    id: "language".to_string(),
                    label: "Table & label language".to_string(),
                    options: survey::OutputLanguage::dialog_options(),
                    default_index: self.language.choice_index(),
                },
                DialogControl::Choice {
                    id: DIALOG_ANGLE_UNIT_ID.to_string(),
                    label: "Angle unit".to_string(),
                    options: survey::AngleUnit::dialog_options(),
                    default_index: self.angle_unit.choice_index(),
                },
            ]))
            .with_row(DialogRow::new(vec![
                DialogControl::Text {
                    id: "title".to_string(),
                    label: "Table title".to_string(),
                    default: self.title.clone(),
                },
                DialogControl::Text {
                    id: "station_prefix".to_string(),
                    label: "Station prefix (e.g. E, St., P)".to_string(),
                    default: self.station_prefix.clone(),
                },
            ]))
            .with_row(DialogRow::new(vec![
                DialogControl::Number {
                    id: "height".to_string(),
                    label: "Text height".to_string(),
                    default: self.text_height,
                    min: Some(0.01),
                    max: Some(1000.0),
                    step: Some(0.1),
                },
                DialogControl::Number {
                    id: "decimals".to_string(),
                    label: "Distance decimals".to_string(),
                    default: self.decimals as f64,
                    min: Some(0.0),
                    max: Some(6.0),
                    step: Some(1.0),
                },
            ]))
            .with_control(DialogControl::Checkbox {
                id: "compact".to_string(),
                label: "Compact format (e.g. S68°49'18\"E / 125.4321g)".to_string(),
                default: self.compact_bearing,
            })
            .with_control(DialogControl::Checkbox {
                id: "stations".to_string(),
                label: "Label corner stations (e.g. E1, St.1) on drawing".to_string(),
                default: self.label_stations,
            })
            .with_control(DialogControl::Checkbox {
                id: "summary".to_string(),
                label: "Include bottom summary row (Perimeter & Area)".to_string(),
                default: self.include_summary_row,
            })
            .with_control(DialogControl::Checkbox {
                id: "coords".to_string(),
                label: "Include vertex coordinates (North / East columns)".to_string(),
                default: self.include_coordinates,
            })
            .with_control(DialogControl::Checkbox {
                id: "curves".to_string(),
                label: "Include curve data column (R, Δ, Chord)".to_string(),
                default: self.include_curve_column,
            })
            .with_control(DialogControl::Checkbox {
                id: "replace_table".to_string(),
                label: "Replace existing data table on this boundary".to_string(),
                default: self.replace_existing,
            });
        Some(dialog)
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if self.stage != ScheduleTableStage::Dialog || event.control_id != "language" {
            return DialogActionResponse::None;
        }
        let next_lang = match event.value {
            Some(DialogValue::Choice { index, .. }) => {
                survey::OutputLanguage::from_choice_index(index)
            }
            _ => self.language,
        };
        self.language = next_lang;
        if let Ok(mut slot) = self.shared_language.lock() {
            *slot = next_lang;
        }
        let mut updates = HashMap::new();
        let current_title = match event.current_values.get("title") {
            Some(DialogValue::Text(s)) => s.clone(),
            _ => self.title.clone(),
        };
        if survey::OutputLanguage::is_default_table_title(&current_title) {
            self.title = next_lang.default_table_title().to_string();
            updates.insert("title".to_string(), DialogValue::Text(self.title.clone()));
        } else {
            self.title = current_title;
        }
        let current_prefix = match event.current_values.get("station_prefix") {
            Some(DialogValue::Text(s)) => s.clone(),
            _ => self.station_prefix.clone(),
        };
        if survey::OutputLanguage::is_default_station_prefix(&current_prefix) {
            self.station_prefix = next_lang.default_station_prefix().to_string();
            updates.insert(
                "station_prefix".to_string(),
                DialogValue::Text(self.station_prefix.clone()),
            );
        } else {
            self.station_prefix = current_prefix;
        }
        if updates.is_empty() {
            DialogActionResponse::None
        } else {
            DialogActionResponse::UpdateValues(updates)
        }
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.stage = ScheduleTableStage::Done;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                if let Some(DialogValue::Choice { index, .. }) = values.get("language") {
                    self.language = survey::OutputLanguage::from_choice_index(*index);
                    if let Ok(mut slot) = self.shared_language.lock() {
                        *slot = self.language;
                    }
                }
                if let Some(DialogValue::Text(p)) = values.get("station_prefix") {
                    self.station_prefix = p.trim().to_string();
                }
                self.decimals = match values.get("decimals") {
                    Some(DialogValue::Number(v)) if v.is_finite() && *v >= 0.0 => {
                        (*v as usize).min(6)
                    }
                    _ => self.decimals,
                };
                if let Some(DialogValue::Text(t)) = values.get("title") {
                    let trimmed = t.trim();
                    if !trimmed.is_empty() {
                        self.title = trimmed.to_string();
                    } else {
                        self.title = self.language.default_table_title().to_string();
                    }
                }
                self.compact_bearing =
                    matches!(values.get("compact"), Some(DialogValue::Bool(true)) | None);
                self.label_stations =
                    matches!(values.get("stations"), Some(DialogValue::Bool(true)) | None);
                self.include_summary_row =
                    matches!(values.get("summary"), Some(DialogValue::Bool(true)) | None);
                self.include_coordinates =
                    matches!(values.get("coords"), Some(DialogValue::Bool(true)));
                self.include_curve_column =
                    matches!(values.get("curves"), Some(DialogValue::Bool(true)));
                self.replace_existing = matches!(
                    values.get("replace_table"),
                    Some(DialogValue::Bool(true)) | None
                );
                self.angle_unit = extract_angle_unit(&values, self.angle_unit);
                set_shared_angle_unit(&self.shared_unit, self.angle_unit);

                let height = match values.get("height") {
                    Some(DialogValue::Number(v)) if v.is_finite() && *v > 0.0 => *v,
                    _ => {
                        self.error = Some("Text height must be positive.".to_string());
                        return CommandStep::NeedPoint;
                    }
                };
                self.text_height = height;
                self.cached_layout = Some(drafting::table_layout_metrics_with_options(
                    &self.segments,
                    &self.table_options(),
                ));
                self.error = None;
                self.stage = ScheduleTableStage::PlacePoint;
                CommandStep::NeedPoint
            }
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        if self.stage != ScheduleTableStage::PlacePoint || !point.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        if self.cached_layout.is_none() {
            let opts = self.table_options();
            self.cached_layout = Some(drafting::table_layout_metrics_with_options(
                &self.segments,
                &opts,
            ));
        }
        let (col_widths, row_heights) = self.cached_layout.as_ref().unwrap();
        drafting::table_preview_wires(point, col_widths, row_heights)
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        if self.stage != ScheduleTableStage::PlacePoint || !point.iter().all(|v| v.is_finite()) {
            return CommandStep::NeedPoint;
        }
        self.stage = ScheduleTableStage::Done;
        if let Ok(mut slot) = self.pending_table.lock() {
            *slot = Some(PendingTableApply {
                handle: self.handle,
                insertion: point,
                title: self.title.clone(),
                text_height: self.text_height,
                decimals: self.decimals,
                compact_bearing: self.compact_bearing,
                label_stations: self.label_stations,
                replace_existing: self.replace_existing,
                include_summary_row: self.include_summary_row,
                include_coordinates: self.include_coordinates,
                include_curve_column: self.include_curve_column,
                angle_unit: self.angle_unit,
                language: self.language,
                station_prefix: self.station_prefix.clone(),
            });
        }
        CommandStep::Dispatch("PL_APPLY_TABLE".to_string())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AreaStage {
    Dialog,
    PlacePoint,
    Done,
}

struct AreaOptionsCommand {
    handle: Handle,
    stage: AreaStage,
    area_m2: Option<f64>,
    perimeter_m: f64,
    closed: bool,
    centroid: [f64; 3],
    prefix: String,
    unit: String,
    primary_unit: survey::AreaUnit,
    secondary_unit: Option<survey::AreaUnit>,
    use_grouping: bool,
    two_lines: bool,
    include_perimeter: bool,
    perimeter_unit: String,
    text_height: f64,
    decimals: usize,
    auto_center: bool,
    replace_existing: bool,
    language: survey::OutputLanguage,
    cached_text: String,
    error: Option<String>,
    pending_area: Arc<Mutex<Option<PendingAreaApply>>>,
    shared_language: Arc<Mutex<survey::OutputLanguage>>,
}

impl AreaOptionsCommand {
    fn saved_config(&self) -> tools::SavedAreaConfig {
        tools::SavedAreaConfig {
            text_height: self.text_height,
            decimals: self.decimals,
            prefix: self.prefix.clone(),
            primary_unit: self.primary_unit,
            custom_symbol: self.unit.clone(),
            secondary_unit: self.secondary_unit,
            use_grouping: self.use_grouping,
            two_lines: self.two_lines,
            language: self.language,
            include_perimeter: self.include_perimeter,
            perimeter_unit: self.perimeter_unit.clone(),
        }
    }

    fn formatted_text(&self) -> String {
        self.saved_config()
            .format_label(self.area_m2, self.perimeter_m, self.closed)
    }

    fn preview_line(&self) -> String {
        let single_line = self.formatted_text().replace("\\P", "  |  ");
        format!("Label preview: {single_line}")
    }

    fn sync_from_values(&mut self, values: &HashMap<String, DialogValue>) -> bool {
        let mut prefix_updated_by_language = false;
        if let Some(DialogValue::Choice { index, .. }) = values.get("language") {
            let next_lang = survey::OutputLanguage::from_choice_index(*index);
            let lang_changed = next_lang != self.language;
            self.language = next_lang;
            if let Ok(mut slot) = self.shared_language.lock() {
                *slot = next_lang;
            }
            if lang_changed {
                let current_prefix = values
                    .get("prefix")
                    .and_then(|v| match v {
                        DialogValue::Text(p) => Some(p.trim()),
                        _ => None,
                    })
                    .unwrap_or(self.prefix.as_str());
                if survey::OutputLanguage::is_default_area_prefix(current_prefix) {
                    self.prefix = next_lang.default_area_prefix().to_string();
                    prefix_updated_by_language = true;
                }
            }
        }
        if let Some(DialogValue::Number(v)) = values.get("decimals") {
            if v.is_finite() && *v >= 0.0 {
                self.decimals = (*v as usize).min(6);
            }
        }
        if !prefix_updated_by_language {
            if let Some(DialogValue::Text(p)) = values.get("prefix") {
                self.prefix = p.trim().to_string();
            }
        }
        if let Some(DialogValue::Text(u)) = values.get("unit") {
            self.unit = u.trim().to_string();
        }
        if let Some(DialogValue::Choice { index, .. }) = values.get("primary_unit") {
            self.primary_unit = survey::AreaUnit::from_choice_index(*index);
        }
        if let Some(DialogValue::Choice { index, .. }) = values.get("secondary_unit") {
            self.secondary_unit = survey::AreaUnit::from_secondary_index(*index);
        }
        if let Some(DialogValue::Bool(g)) = values.get("grouping") {
            self.use_grouping = *g;
        }
        if let Some(DialogValue::Bool(tl)) = values.get("two_lines") {
            self.two_lines = *tl;
        }
        if let Some(DialogValue::Bool(ip)) = values.get("include_perimeter") {
            self.include_perimeter = *ip;
        }
        if let Some(DialogValue::Text(pu)) = values.get("perimeter_unit") {
            self.perimeter_unit = pu.trim().to_string();
        }
        if let Some(DialogValue::Bool(c)) = values.get("center") {
            self.auto_center = *c;
        }
        if let Some(DialogValue::Bool(r)) = values.get("replace") {
            self.replace_existing = *r;
        }
        prefix_updated_by_language
    }

    fn queue_apply(&self, insertion: [f64; 3]) {
        let text = if self.cached_text.is_empty() {
            self.formatted_text()
        } else {
            self.cached_text.clone()
        };
        if let Ok(mut slot) = self.pending_area.lock() {
            *slot = Some(PendingAreaApply {
                handle: self.handle,
                insertion,
                text,
                text_height: self.text_height,
                replace_existing: self.replace_existing,
                saved_cfg: self.saved_config(),
            });
        }
    }
}

impl InteractiveCommand for AreaOptionsCommand {
    fn prompt(&self) -> String {
        match self.stage {
            AreaStage::Dialog => {
                "Configure parcel area & perimeter label and click Place Label:".to_string()
            }
            AreaStage::PlacePoint => {
                "Click location in drawing to place the parcel label:".to_string()
            }
            AreaStage::Done => String::new(),
        }
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.stage != AreaStage::Dialog {
            return None;
        }
        let dlg_title = if self.area_m2.is_some() {
            "Property Line Area & Perimeter Label"
        } else {
            "Property Line Perimeter / Length Label"
        };
        let mut dialog = DialogDef::new(dlg_title)
            .width(540.0)
            .submit_label("Place Label")
            .cancel_label("Cancel");
        if let Some(err) = &self.error {
            dialog = dialog.with_control(DialogControl::StyledText {
                text: format!("Invalid option: {err}"),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        let summary_header = match self.area_m2 {
            Some(area) => format!(
                "Area: {} m²  ({} ha | {} tareas)  •  Perimeter: {} ml",
                survey::format_grouped_number(area, 2, true),
                survey::format_grouped_number(
                    survey::AreaUnit::Hectares.convert_from_m2(area),
                    4,
                    true
                ),
                survey::format_grouped_number(
                    survey::AreaUnit::Tareas.convert_from_m2(area),
                    4,
                    true
                ),
                survey::format_grouped_number(self.perimeter_m, 2, true),
            ),
            None => format!(
                "Open boundary length: {} ml",
                survey::format_grouped_number(self.perimeter_m, 2, true),
            ),
        };
        dialog = dialog
            .with_control(DialogControl::StyledText {
                text: summary_header,
                style: TextStyle::Strong,
                align_h: None,
            })
            .with_control(DialogControl::Label {
                id: "area_preview".to_string(),
                text: self.preview_line(),
                align_h: None,
            })
            .with_control(DialogControl::Choice {
                id: "language".to_string(),
                label: "Label language".to_string(),
                options: survey::OutputLanguage::dialog_options(),
                default_index: self.language.choice_index(),
            });
        if self.area_m2.is_some() {
            dialog = dialog
                .with_row(DialogRow::new(vec![
                    DialogControl::Choice {
                        id: "primary_unit".to_string(),
                        label: "Primary unit".to_string(),
                        options: survey::AreaUnit::primary_dialog_options(),
                        default_index: self.primary_unit.choice_index(),
                    },
                    DialogControl::Choice {
                        id: "secondary_unit".to_string(),
                        label: "Secondary unit".to_string(),
                        options: survey::AreaUnit::secondary_dialog_options(),
                        default_index: survey::AreaUnit::to_secondary_index(self.secondary_unit),
                    },
                ]))
                .with_row(DialogRow::new(vec![
                    DialogControl::Text {
                        id: "prefix".to_string(),
                        label: "Area prefix".to_string(),
                        default: self.prefix.clone(),
                    },
                    DialogControl::Text {
                        id: "unit".to_string(),
                        label: "Custom symbol (optional)".to_string(),
                        default: self.unit.clone(),
                    },
                ]));
        }
        dialog = dialog
            .with_row(DialogRow::new(vec![
                DialogControl::Number {
                    id: "height".to_string(),
                    label: "Text height".to_string(),
                    default: self.text_height,
                    min: Some(0.01),
                    max: Some(1000.0),
                    step: Some(0.1),
                },
                DialogControl::Number {
                    id: "decimals".to_string(),
                    label: "Decimals".to_string(),
                    default: self.decimals as f64,
                    min: Some(0.0),
                    max: Some(6.0),
                    step: Some(1.0),
                },
            ]))
            .with_row(DialogRow::new(vec![
                DialogControl::Checkbox {
                    id: "grouping".to_string(),
                    label: "Thousands separator (1,250.00)".to_string(),
                    default: self.use_grouping,
                },
                DialogControl::Checkbox {
                    id: "two_lines".to_string(),
                    label: "Secondary unit on second line".to_string(),
                    default: self.two_lines,
                },
            ]));
        if self.area_m2.is_some() {
            dialog = dialog.with_row(DialogRow::new(vec![
                DialogControl::Checkbox {
                    id: "include_perimeter".to_string(),
                    label: "Include perimeter in label (ml / m)".to_string(),
                    default: self.include_perimeter,
                },
                DialogControl::Text {
                    id: "perimeter_unit".to_string(),
                    label: "Perimeter unit (ml / m)".to_string(),
                    default: self.perimeter_unit.clone(),
                },
            ]));
        } else {
            dialog = dialog.with_control(DialogControl::Text {
                id: "perimeter_unit".to_string(),
                label: "Linear unit (ml / m)".to_string(),
                default: self.perimeter_unit.clone(),
            });
        }
        dialog = dialog
            .with_control(DialogControl::Checkbox {
                id: "center".to_string(),
                label: "Place automatically inside parcel center (supports L/U shapes)".to_string(),
                default: self.auto_center,
            })
            .with_control(DialogControl::Checkbox {
                id: "replace".to_string(),
                label: "Replace existing label on this boundary".to_string(),
                default: self.replace_existing,
            });
        Some(dialog)
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if self.stage != AreaStage::Dialog {
            return DialogActionResponse::None;
        }
        let prefix_updated = self.sync_from_values(&event.current_values);
        let mut updates = HashMap::new();
        if prefix_updated {
            updates.insert("prefix".to_string(), DialogValue::Text(self.prefix.clone()));
        }
        updates.insert(
            "area_preview".to_string(),
            DialogValue::Text(self.preview_line()),
        );
        DialogActionResponse::UpdateValues(updates)
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.stage = AreaStage::Done;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                self.sync_from_values(&values);
                let height = match values.get("height") {
                    Some(DialogValue::Number(v)) if v.is_finite() && *v > 0.0 => *v,
                    _ => {
                        self.error = Some("Text height must be positive.".to_string());
                        return CommandStep::NeedPoint;
                    }
                };
                self.text_height = height;
                self.cached_text = self.formatted_text();
                self.error = None;
                if self.auto_center {
                    self.stage = AreaStage::Done;
                    self.queue_apply(self.centroid);
                    CommandStep::Dispatch("PL_APPLY_AREA".to_string())
                } else {
                    self.stage = AreaStage::PlacePoint;
                    CommandStep::NeedPoint
                }
            }
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        if self.stage != AreaStage::PlacePoint || !point.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        if self.cached_text.is_empty() {
            self.cached_text = self.formatted_text();
        }
        drafting::area_preview_wires(point, &self.cached_text, self.text_height)
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        if self.stage != AreaStage::PlacePoint || !point.iter().all(|v| v.is_finite()) {
            return CommandStep::NeedPoint;
        }
        self.stage = AreaStage::Done;
        self.queue_apply(point);
        CommandStep::Dispatch("PL_APPLY_AREA".to_string())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NorthArrowStage {
    Dialog,
    PlacePoint,
    Done,
}

struct NorthArrowCommand {
    owner: Option<Handle>,
    stage: NorthArrowStage,
    recommended_scale: f64,
    scale: f64,
    rotation_deg: f64,
    style: survey::NorthStyle,
    dual_north: bool,
    true_north_offset_deg: f64,
    replace_existing: bool,
    angle_unit: survey::AngleUnit,
    language: survey::OutputLanguage,
    error: Option<String>,
    pending_north: Arc<Mutex<Option<PendingNorthApply>>>,
    shared_unit: Arc<Mutex<survey::AngleUnit>>,
    shared_language: Arc<Mutex<survey::OutputLanguage>>,
}

impl NorthArrowCommand {
    fn angle_to_display(deg: f64, unit: survey::AngleUnit) -> f64 {
        match unit {
            survey::AngleUnit::DmsBearings | survey::AngleUnit::AzimuthDeg => deg,
            survey::AngleUnit::Gons => {
                let g = deg * (400.0 / 360.0);
                (g * 10_000.0).round() / 10_000.0
            }
        }
    }

    fn display_to_deg(raw: f64, unit: survey::AngleUnit) -> f64 {
        match unit {
            survey::AngleUnit::DmsBearings | survey::AngleUnit::AzimuthDeg => raw,
            survey::AngleUnit::Gons => raw * (360.0 / 400.0),
        }
    }

    fn preview_items(&self) -> Vec<ocs_plugin_api::dialog::SketchItem> {
        drafting::build_north_dialog_sketch(
            self.style,
            self.rotation_deg,
            self.dual_north,
            self.true_north_offset_deg,
            self.angle_unit,
            self.language,
            self.scale,
            420.0,
            155.0,
        )
    }

    fn sync_live_fields(&mut self, values: &HashMap<String, DialogValue>) {
        if let Some(DialogValue::Choice { index, .. }) = values.get("style") {
            self.style = survey::NorthStyle::from_choice_index(*index);
        }
        if let Some(DialogValue::Choice { index, .. }) = values.get("language") {
            self.language = survey::OutputLanguage::from_choice_index(*index);
            if let Ok(mut slot) = self.shared_language.lock() {
                *slot = self.language;
            }
        }
        if let Some(DialogValue::Number(s)) = values.get("scale") {
            if s.is_finite() && *s > 0.0 {
                self.scale = *s;
            }
        }
        if let Some(DialogValue::Number(r)) = values.get("rotation") {
            if r.is_finite() {
                self.rotation_deg = Self::display_to_deg(*r, self.angle_unit);
            }
        }
        if let Some(DialogValue::Bool(dn)) = values.get("dual_north") {
            self.dual_north = *dn;
        }
        if let Some(DialogValue::Number(off)) = values.get("true_north_offset") {
            if off.is_finite() {
                self.true_north_offset_deg = Self::display_to_deg(*off, self.angle_unit);
            }
        }
        if let Some(DialogValue::Bool(rep)) = values.get("replace") {
            self.replace_existing = *rep;
        }
    }
}

impl InteractiveCommand for NorthArrowCommand {
    fn prompt(&self) -> String {
        match self.stage {
            NorthArrowStage::Dialog => {
                "Configure North Arrow symbol, scale, and orientation (Esc to cancel):".to_string()
            }
            NorthArrowStage::PlacePoint => {
                "Click location in drawing to place the North Arrow symbol:".to_string()
            }
            NorthArrowStage::Done => String::new(),
        }
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.stage != NorthArrowStage::Dialog {
            return None;
        }
        let mut dialog = DialogDef::new("Property Line North Arrow")
            .width(500.0)
            .submit_label("Place North")
            .cancel_label("Cancel");
        if let Some(err) = &self.error {
            dialog = dialog.with_control(DialogControl::StyledText {
                text: format!("Invalid option: {err}"),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        let (rot_label, off_label, rot_min, rot_max, rot_step) = match self.angle_unit {
            survey::AngleUnit::DmsBearings | survey::AngleUnit::AzimuthDeg => (
                "Rotation (degrees, CCW)",
                "True North offset (degrees, CCW)",
                -360.0,
                360.0,
                5.0,
            ),
            survey::AngleUnit::Gons => (
                "Rotation (gons 0–400, CCW)",
                "True North offset (gons, CCW)",
                -400.0,
                400.0,
                5.0,
            ),
        };
        let auto_msg = if self.owner.is_some() {
            format!(
                "Auto-sized to parcel: {:.2}× (symbol height ≈ {:.1} m). 0 = North (+Y).",
                self.recommended_scale,
                self.recommended_scale * 2.0
            )
        } else {
            "No property line found in drawing (default scale 1.00×). 0 = North (+Y).".to_string()
        };
        dialog = dialog
            .with_control(DialogControl::InfoText {
                text: auto_msg,
                align_h: None,
            })
            .with_control(DialogControl::Sketch {
                id: "north_preview".to_string(),
                width: 420.0,
                height: 155.0,
                items: self.preview_items(),
            })
            .with_row(DialogRow::new(vec![
                DialogControl::Choice {
                    id: "style".to_string(),
                    label: "North symbol style".to_string(),
                    options: survey::NorthStyle::dialog_options(),
                    default_index: self.style.choice_index(),
                },
                DialogControl::Choice {
                    id: "language".to_string(),
                    label: "Dual label language".to_string(),
                    options: survey::OutputLanguage::dialog_options(),
                    default_index: self.language.choice_index(),
                },
            ]))
            .with_control(DialogControl::Choice {
                id: DIALOG_ANGLE_UNIT_ID.to_string(),
                label: "Angle unit".to_string(),
                options: vec![
                    "Degrees (0°–360°)".to_string(),
                    "GONS (0–400 gon, 4 decimals)".to_string(),
                    "Azimuth Degrees (0°–360°)".to_string(),
                ],
                default_index: self.angle_unit.choice_index(),
            })
            .with_row(DialogRow::new(vec![
                DialogControl::Number {
                    id: "scale".to_string(),
                    label: "Symbol scale factor".to_string(),
                    default: self.scale,
                    min: Some(0.05),
                    max: Some(1000.0),
                    step: Some(0.25),
                },
                DialogControl::Number {
                    id: "rotation".to_string(),
                    label: rot_label.to_string(),
                    default: Self::angle_to_display(self.rotation_deg, self.angle_unit),
                    min: Some(rot_min),
                    max: Some(rot_max),
                    step: Some(rot_step),
                },
            ]))
            .with_row(DialogRow::new(vec![
                DialogControl::Checkbox {
                    id: "dual_north".to_string(),
                    label: "Dual display (Project North + True North)".to_string(),
                    default: self.dual_north,
                },
                DialogControl::Number {
                    id: "true_north_offset".to_string(),
                    label: off_label.to_string(),
                    default: Self::angle_to_display(self.true_north_offset_deg, self.angle_unit),
                    min: Some(rot_min),
                    max: Some(rot_max),
                    step: Some(rot_step),
                },
            ]));
        if self.owner.is_some() {
            dialog = dialog.with_control(DialogControl::Checkbox {
                id: "replace".to_string(),
                label: "Replace previous North arrow linked to this parcel".to_string(),
                default: self.replace_existing,
            });
        }
        Some(dialog)
    }

    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        if self.stage != NorthArrowStage::Dialog {
            return DialogActionResponse::None;
        }
        self.sync_live_fields(&event.current_values);
        if event.control_id == DIALOG_ANGLE_UNIT_ID {
            let next_unit = match event.value {
                Some(DialogValue::Choice { index, .. }) => {
                    survey::AngleUnit::from_choice_index(index)
                }
                _ => extract_angle_unit(&event.current_values, self.angle_unit),
            };
            self.angle_unit = next_unit;
            set_shared_angle_unit(&self.shared_unit, next_unit);
            return match self.modal_dialog() {
                Some(def) => DialogActionResponse::ReplaceDialog(Box::new(def)),
                None => DialogActionResponse::None,
            };
        }
        if matches!(
            event.control_id.as_str(),
            "style" | "language" | "scale" | "rotation" | "dual_north" | "true_north_offset"
        ) {
            let mut updates = HashMap::new();
            updates.insert(
                "north_preview".to_string(),
                DialogValue::Sketch(self.preview_items()),
            );
            return DialogActionResponse::UpdateValues(updates);
        }
        DialogActionResponse::None
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        match response {
            DialogResponse::Cancelled => {
                self.stage = NorthArrowStage::Done;
                CommandStep::Cancel
            }
            DialogResponse::Submitted(values) => {
                let unit = extract_angle_unit(&values, self.angle_unit);
                self.angle_unit = unit;
                set_shared_angle_unit(&self.shared_unit, unit);
                self.sync_live_fields(&values);
                let scale = match values.get("scale") {
                    Some(DialogValue::Number(v)) if v.is_finite() && *v > 0.0 => *v,
                    _ => {
                        self.error = Some("Scale factor must be positive.".to_string());
                        return CommandStep::NeedPoint;
                    }
                };
                self.scale = scale;
                let rotation_raw = match values.get("rotation") {
                    Some(DialogValue::Number(v)) if v.is_finite() => *v,
                    _ => {
                        self.error = Some("Rotation must be a valid angle.".to_string());
                        return CommandStep::NeedPoint;
                    }
                };
                self.rotation_deg = Self::display_to_deg(rotation_raw, unit);
                if self.dual_north {
                    let off_raw = match values.get("true_north_offset") {
                        Some(DialogValue::Number(v)) if v.is_finite() => *v,
                        _ => {
                            self.error =
                                Some("True North offset must be a valid angle.".to_string());
                            return CommandStep::NeedPoint;
                        }
                    };
                    self.true_north_offset_deg = Self::display_to_deg(off_raw, unit);
                }
                self.error = None;
                self.stage = NorthArrowStage::PlacePoint;
                CommandStep::NeedPoint
            }
        }
    }

    fn on_cursor_move(&mut self, point: [f64; 3]) -> Vec<PreviewWire> {
        if self.stage != NorthArrowStage::PlacePoint || !point.iter().all(|v| v.is_finite()) {
            return Vec::new();
        }
        drafting::north_preview_wires_ex(
            point,
            self.scale,
            self.rotation_deg,
            self.style,
            self.dual_north,
            self.true_north_offset_deg,
        )
    }

    fn on_point(&mut self, point: [f64; 3]) -> CommandStep {
        if self.stage != NorthArrowStage::PlacePoint || !point.iter().all(|v| v.is_finite()) {
            return CommandStep::NeedPoint;
        }
        self.stage = NorthArrowStage::Done;
        if let Ok(mut slot) = self.pending_north.lock() {
            *slot = Some(PendingNorthApply {
                owner: self.owner,
                insertion: point,
                scale: self.scale,
                rotation_deg: self.rotation_deg,
                style: self.style,
                dual_north: self.dual_north,
                true_north_offset_deg: self.true_north_offset_deg,
                angle_unit: self.angle_unit,
                language: self.language,
                replace_existing: self.replace_existing,
            });
        }
        CommandStep::Dispatch("PL_APPLY_NORTH".to_string())
    }
}

ocs_plugin_api::export_plugin!(PropertyLinesPlugin::default());


#[cfg(test)]
mod existing_polyline_tests {
    use super::*;
    use ocs_plugin_api::host::acadrust::entities::mtext::AttachmentPoint;
    use ocs_plugin_api::host::acadrust::xdata::XDataValue;
    use ocs_plugin_api::host::acadrust::Vector2;

    #[test]
    fn imports_closed_existing_polyline_as_survey_table() {
        let mut polyline = LwPolyline::new();
        polyline.is_closed = true;
        polyline.add_point_with_bulge(Vector2::new(0.0, 0.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(10.0, 0.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(10.0, 5.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(0.0, 5.0), 0.0);
        let entity = EntityType::LwPolyline(polyline);

        let (points, bulges, closed) = extract_polyline(&entity).unwrap();
        let table = table_from_polyline(&points, &bulges, closed);
        let boundary = survey::from_csv(&table).unwrap();
        assert!(boundary.closed);
        assert_eq!(boundary.vertices.len(), 4);
        assert!((boundary.area.unwrap() - 50.0).abs() < 1.0e-8);
    }

    #[test]
    fn preserves_existing_arc_bulge_through_table_conversion() {
        let mut polyline = LwPolyline::new();
        polyline.is_closed = true;
        polyline.add_point_with_bulge(Vector2::new(0.0, 0.0), 0.25);
        polyline.add_point_with_bulge(Vector2::new(10.0, 0.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(5.0, 5.0), 0.0);
        let entity = EntityType::LwPolyline(polyline);

        let (points, bulges, closed) = extract_polyline(&entity).unwrap();
        let table = table_from_polyline(&points, &bulges, closed);
        let boundary = survey::from_csv(&table).unwrap();
        assert!(boundary.closed);
        assert!((boundary.vertices[0].bulge - 0.25).abs() < 1.0e-10);
    }

    #[test]
    fn skips_near_zero_chords_when_converting_polyline() {
        let mut polyline = LwPolyline::new();
        polyline.is_closed = true;
        polyline.add_point_with_bulge(Vector2::new(0.0, 0.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(1.0e-13, 0.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(10.0, 0.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(10.0, 5.0), 0.0);
        polyline.add_point_with_bulge(Vector2::new(0.0, 5.0), 0.0);
        let entity = EntityType::LwPolyline(polyline);

        let (points, bulges, closed) = extract_polyline(&entity).unwrap();
        let table = table_from_polyline(&points, &bulges, closed);
        let boundary = survey::from_csv(&table).unwrap();
        assert!(boundary.closed);
        assert_eq!(boundary.vertices.len(), 4);
        assert!((boundary.area.unwrap() - 50.0).abs() < 1.0e-8);
    }

    #[test]
    fn table_record_chunks_by_utf8_byte_length() {
        let csv = "20,N,45° 00' 00\",E,Line,,\n".repeat(25);
        let record = table_record(&csv);
        for value in &record.values {
            if let XDataValue::String(text) = value {
                assert!(text.len() <= 240);
            }
        }
        assert_eq!(read_table(Some(&record)).as_deref(), Some(csv.as_str()));
    }

    #[test]
    fn preview_wires_cover_lines_and_arcs() {
        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   10,N,90,E,Arc,10,L\n\
                   10,S,90,W,Line,,\n\
                   1,N,0,E,Line,,\n";
        let boundary = survey::from_csv(csv).unwrap();
        let wires = preview_wires_for_boundary(&boundary, [5.0, 6.0, 1.0]);
        assert_eq!(wires.len(), 3);
        assert!(matches!(wires[0], PreviewWire::Arc { .. }));
        assert!(matches!(wires[1], PreviewWire::Polyline { .. }));
        assert!(matches!(wires[2], PreviewWire::Polyline { .. }));
    }

    #[test]
    fn csv_and_native_dialog_rows_roundtrip_including_spanish_fields() {
        let csv = "\u{feff}Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20,N,82° 30' 15\",E,Línea,,\n\
                   15,S,0,O,Arco,10,I\n\
                   ,,,,Cerrar,,\n";
        let (rows, close_polygon) = csv_to_dialog_rows(csv);
        assert!(close_polygon);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], vec!["20", "N", "82", "30", "15", "E", "Line", "", "R"]);
        assert_eq!(rows[1], vec!["15", "S", "0", "0", "0", "W", "Arc", "10", "L"]);

        let (generated_csv, boundary) = dialog_rows_to_boundary(&rows, close_polygon).unwrap();
        assert!(boundary.closed);
        assert_eq!(boundary.vertices.len(), 3);
        let parsed = survey::from_csv(&generated_csv).unwrap();
        assert!(parsed.closed);
    }

    #[test]
    fn edit_boundary_dialog_dispatches_apply_when_valid() {
        let pending = Arc::new(Mutex::new(None));
        let (rows, close_polygon) = csv_to_dialog_rows(
            "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
             10,N,90,E,Line,,\n\
             10,S,0,E,Line,,\n\
             10,S,90,W,Line,,\n",
        );
        let mut cmd = EditBoundary {
            handle: Handle::new(42),
            origin: [1.0, 2.0, 0.0],
            rows,
            close_polygon,
            angle_unit: survey::AngleUnit::DmsBearings,
            refresh_annotations: false,
            show_refresh_option: false,
            error: None,
            active: true,
            pending_edit: Arc::clone(&pending),
            shared_unit: Arc::new(Mutex::new(survey::AngleUnit::DmsBearings)),
        };
        assert!(cmd.modal_dialog().is_some());

        let mut values = HashMap::new();
        values.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(cmd.rows.clone()),
        );
        values.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(true));

        let step = cmd.on_dialog_response(DialogResponse::Submitted(values));
        assert!(matches!(step, CommandStep::Dispatch(ref s) if s == "PL_APPLY_EDIT"));
        assert!(cmd.modal_dialog().is_none());
        let saved = pending.lock().unwrap().take().expect("pending edit saved");
        assert_eq!(saved.handle, Handle::new(42));
        assert!(saved.boundary.closed);
    }

    #[test]
    fn place_boundary_dialog_preserves_rows_on_error_and_commits_when_valid() {
        let (rows, close_polygon) = csv_to_dialog_rows(TABLE_HEADER);
        assert_eq!(rows.len(), 1);
        assert!(!close_polygon);

        let mut cmd = PlaceBoundary {
            state: PlacementState::Editing {
                rows,
                close_polygon,
                angle_unit: survey::AngleUnit::DmsBearings,
                error: None,
            },
            layer: "PROP".to_string(),
            shared_unit: Arc::new(Mutex::new(survey::AngleUnit::DmsBearings)),
        };
        assert!(cmd.modal_dialog().is_some());

        // Submit an invalid arc row (radius too small); dialog must stay open with user's row.
        let mut bad_values = HashMap::new();
        bad_values.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(vec![vec![
                "20".into(), "N".into(), "90".into(), "".into(), "".into(), "E".into(), "Arc".into(), "5".into(), "".into(),
            ]]),
        );
        bad_values.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(true));
        let step = cmd.on_dialog_response(DialogResponse::Submitted(bad_values));
        assert!(matches!(step, CommandStep::NeedPoint));
        let reopened = cmd.modal_dialog().expect("dialog should reopen on validation error");
        assert!(reopened.rows.len() >= 3);

        // Fix the row to a valid rectangle and submit.
        let mut good_values = HashMap::new();
        good_values.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(vec![
                vec!["20".into(), "N".into(), "90".into(), "".into(), "".into(), "E".into(), "".into(), "".into(), "".into()],
                vec!["15".into(), "S".into(), "".into(), "".into(), "".into(), "E".into(), "Line".into(), "".into(), "".into()],
                vec!["20".into(), "S".into(), "90".into(), "".into(), "".into(), "O".into(), "Línea".into(), "".into(), "".into()],
            ]),
        );
        good_values.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(true));
        let step = cmd.on_dialog_response(DialogResponse::Submitted(good_values));
        assert!(matches!(step, CommandStep::NeedPoint));
        assert!(cmd.modal_dialog().is_none());
        assert_eq!(cmd.on_cursor_move([0.0, 0.0, 0.0]).len(), 4);

        let commit = cmd.on_point([10.0, 20.0, 0.0]);
        let CommandStep::CommitAndEnd(EntityType::LwPolyline(poly)) = commit else {
            panic!("expected committed LwPolyline");
        };
        assert_eq!(poly.common.layer, "PROP");
        assert!(poly.is_closed);
        assert_eq!(poly.vertices.len(), 4);
    }

    #[test]
    fn layer_name_detection_matches_english_and_spanish_names() {
        assert_eq!(
            drafting::find_existing_property_layer_name(["0", "Defpoints", "Linea de Propiedad"]),
            Some("Linea de Propiedad")
        );
        assert_eq!(
            drafting::find_existing_property_layer_name(["0", "Property Line"]),
            Some("Property Line")
        );
        assert_eq!(
            drafting::find_existing_property_layer_name(["0", "Línea de Propiedad"]),
            Some("Línea de Propiedad")
        );
        assert_eq!(
            drafting::find_existing_property_layer_name(["0", "Walls"]),
            None
        );
    }

    #[test]
    fn sketch_mode_previews_and_closes_on_start_or_enter() {
        let mut sketch = SketchBoundary::new(
            "Property Line".to_string(),
            survey::AngleUnit::DmsBearings,
        );
        assert!(matches!(sketch.on_point([0.0, 0.0, 0.0]), CommandStep::NeedPoint));
        assert!(matches!(sketch.on_point([13.5, 0.0, 0.0]), CommandStep::NeedPoint));
        assert_eq!(sketch.on_cursor_move([13.5, -18.7, 0.0]).len(), 3);
        assert!(matches!(sketch.on_point([13.5, -18.7, 0.0]), CommandStep::NeedPoint));
        assert!(matches!(sketch.on_point([0.0, -18.7, 0.0]), CommandStep::NeedPoint));

        // Clicking back on start snaps and closes polygon with survey XDATA
        let commit = sketch.on_point([0.0, 0.0, 0.0]);
        let CommandStep::CommitAndEnd(EntityType::LwPolyline(poly)) = commit else {
            panic!("expected closed property polyline on start click");
        };
        assert_eq!(poly.common.layer, "Property Line");
        assert!(poly.is_closed);
        assert_eq!(poly.vertices.len(), 4);
        assert!(read_table(poly.common.extended_data.get_record(XDATA_APP)).is_some());

        // Enter also closes when >= 3 vertices
        let mut sketch2 = SketchBoundary::new(
            "Property Line".to_string(),
            survey::AngleUnit::DmsBearings,
        );
        sketch2.on_point([0.0, 0.0, 0.0]);
        sketch2.on_point([10.0, 0.0, 0.0]);
        sketch2.on_point([10.0, 10.0, 0.0]);
        let CommandStep::CommitAndEnd(EntityType::LwPolyline(poly2)) = sketch2.on_enter() else {
            panic!("expected closed polygon on Enter");
        };
        assert!(poly2.is_closed);
        assert_eq!(poly2.vertices.len(), 3);
    }

    #[test]
    fn sketch_rect_creates_closed_rectangle_with_xdata() {
        let mut rect = SketchRectBoundary::new(
            "Property Line".to_string(),
            survey::AngleUnit::DmsBearings,
        );
        assert!(matches!(rect.on_point([0.0, 0.0, 0.0]), CommandStep::NeedPoint));
        assert_eq!(rect.on_cursor_move([13.5, -18.7, 0.0]).len(), 4);
        let CommandStep::CommitAndEnd(EntityType::LwPolyline(poly)) =
            rect.on_point([13.5, -18.7, 0.0])
        else {
            panic!("expected rectangle polyline");
        };
        assert_eq!(poly.common.layer, "Property Line");
        assert!(poly.is_closed);
        assert_eq!(poly.vertices.len(), 4);
        assert!(read_table(poly.common.extended_data.get_record(XDATA_APP)).is_some());
    }

    #[test]
    fn formats_bearings_tags_and_bearings_table_correctly() {
        assert_eq!(
            survey::format_quadrant_bearing(13.5, 0.0, survey::BearingFormat::Spaced),
            "N 90° 00' 00\" E"
        );
        assert_eq!(
            survey::format_quadrant_bearing(13.5, -1.0e-6, survey::BearingFormat::Spaced),
            "S 90° 00' 00\" E"
        );
        let theta = (68.0 + 49.0 / 60.0 + 18.0 / 3600.0_f64).to_radians();
        assert_eq!(
            survey::format_quadrant_bearing(
                11.21 * theta.sin(),
                -11.21 * theta.cos(),
                survey::BearingFormat::Compact,
            ),
            "S68°49'18\"E"
        );

        // Closed CCW lot 13.5 x 18.7
        let pts = vec![
            [0.0, 0.0, 0.0],
            [13.5, 0.0, 0.0],
            [13.5, 18.7, 0.0],
            [0.0, 18.7, 0.0],
        ];
        let bulges = vec![0.0; 4];
        let segments = drafting::extract_segments(&pts, &bulges, true);
        assert_eq!(segments.len(), 4);
        // Bottom edge outward normal is (0, -1), top edge is (0, 1), right edge is (1, 0)
        assert!((segments[0].outward_normal[1] + 1.0).abs() < 1.0e-9);
        assert!((segments[1].outward_normal[0] - 1.0).abs() < 1.0e-9);
        assert!((segments[2].outward_normal[1] - 1.0).abs() < 1.0e-9);

        let (_rot, attach_top) = drafting::readable_label_orientation(
            segments[2].tangent_angle,
            segments[2].outward_normal,
        );
        assert_eq!(attach_top, AttachmentPoint::BottomCenter);

        let owner = Handle::new(99);
        let tag_entities = drafting::build_segment_tag_entities(
            owner,
            &segments,
            "Property Line",
            0.5,
            2,
            "m",
            true,
            survey::AngleUnit::DmsBearings,
        );
        assert_eq!(tag_entities.len(), 8);
        assert!(tag_entities
            .iter()
            .all(|e| drafting::entity_belongs_to_annotation(e, owner, drafting::cleanup_kinds_for_tags())));
        let EntityType::Line(first_tick) = &tag_entities[0] else {
            panic!("expected continuous tick line");
        };
        assert_eq!(first_tick.common.linetype, "Continuous");

        let table = drafting::build_bearings_table(
            Some(owner),
            &segments,
            "Rumbos y Distancias",
            [25.0, 18.7, 0.0],
            "Property Line",
            0.5,
            2,
            true,
            survey::AngleUnit::DmsBearings,
            None,
        );
        assert_eq!(table.rows.len(), 6);
        assert_eq!(table.columns.len(), 3);
        assert_eq!(table.cell_text(0, 0), Some("Rumbos y Distancias"));
        assert_eq!(table.cell_text(1, 0), Some("Estación"));
        assert_eq!(table.cell_text(1, 1), Some("Distancia"));
        assert_eq!(table.cell_text(1, 2), Some("Rumbo"));
        assert_eq!(table.cell_text(2, 0), Some("1-2"));
        assert_eq!(table.cell_text(2, 1), Some("13.50"));
        assert_eq!(table.cell_text(5, 0), Some("4-1"));
        assert_eq!(table.merged_ranges.len(), 1);
        assert!(table.table_style_handle.is_none());
        assert!(table.base_style.is_some());

        let title_cell = table.cell(0, 0).expect("title cell");
        let title_style = title_cell.style.as_ref().expect("title cell style");
        assert_ne!(title_style.override_flags, 0);
        assert!((title_style.text_height - 0.5 * 1.15).abs() < 1.0e-9);
        assert!((title_cell.contents[0].text_height - 0.5 * 1.15).abs() < 1.0e-9);
        assert_ne!(title_cell.contents[0].format_property_flags, 0);
        assert_ne!(title_cell.contents[0].format_override_flags, 0);

        let data_cell = table.cell(2, 2).expect("data bearing cell");
        let data_style = data_cell.style.as_ref().expect("data cell style");
        assert!((data_style.text_height - 0.5).abs() < 1.0e-9);
        assert!((data_cell.contents[0].text_height - 0.5).abs() < 1.0e-9);
        assert!(table.columns.iter().map(|c| c.width).sum::<f64>() >= 16.0);

        let area_text = drafting::format_parcel_area(252.45, 2, "Área:", "m²");
        assert_eq!(area_text, "Área: 252.45 m²");
        let centroid = drafting::parcel_centroid(&pts).expect("centroid");
        assert!((centroid[0] - 6.75).abs() < 1.0e-6);
        assert!((centroid[1] - 9.35).abs() < 1.0e-6);
        let area_ent = drafting::build_area_label_entity(owner, centroid, "Property Line", &area_text, 0.7);
        assert!(drafting::entity_belongs_to_annotation(
            &area_ent,
            owner,
            drafting::cleanup_kinds_for_area()
        ));
    }

    #[test]
    fn creation_chooser_and_annotation_dialogs_dispatch_cleanly() {
        let mut command_ids = Vec::new();
        for group in PropertyLinesModule.ribbon_groups() {
            for item in &group.tools {
                let tool = match item {
                    RibbonItem::LargeTool(t) => t,
                    RibbonItem::Tool(_) | RibbonItem::LabeledTool(_) => {
                        panic!("expected LargeTool ribbon item for clear 32px icons");
                    }
                    _ => continue,
                };
                command_ids.push(tool.id);
                match tool.icon {
                    IconKind::Svg(bytes) => {
                        let s = std::str::from_utf8(bytes).expect("utf-8 svg");
                        assert!(s.contains("<svg"), "missing <svg for {}", tool.id);
                    }
                    IconKind::Glyph(_) => panic!("expected native SVG icon for {}", tool.id),
                }
            }
        }
        assert!(command_ids.contains(&"PL_AREA"));
        assert!(command_ids.contains(&"PL_TABLE"));
        assert!(!command_ids.contains(&"PL_PICK_LINES"));

        // First run: sketch mode
        let shared_unit = Arc::new(Mutex::new(survey::AngleUnit::DmsBearings));
        let mut chooser_sketch = ChooseCreationModeCommand::new(
            drafting::DEFAULT_PROPERTY_LINE_LAYER.to_string(),
            survey::AngleUnit::DmsBearings,
            Arc::clone(&shared_unit),
        );
        let first_dlg = chooser_sketch.modal_dialog().expect("chooser dialog");
        assert!(matches!(
            &first_dlg.rows[1].controls[0],
            DialogControl::Choice { default_index: 0, .. }
        ));
        let mut vals = HashMap::new();
        vals.insert(
            "mode".to_string(),
            DialogValue::Choice {
                index: 1,
                text: "Create by sketching".to_string(),
            },
        );
        let step = chooser_sketch.on_dialog_response(DialogResponse::Submitted(vals));
        assert!(matches!(step, CommandStep::NeedPoint));
        assert!(chooser_sketch.modal_dialog().is_none());
        assert!(matches!(chooser_sketch.on_point([0.0, 0.0, 0.0]), CommandStep::NeedPoint));

        // Subsequent run: bearings & distances opens directly in-command without Dispatch
        let mut chooser_table = ChooseCreationModeCommand::new(
            drafting::DEFAULT_PROPERTY_LINE_LAYER.to_string(),
            survey::AngleUnit::DmsBearings,
            Arc::clone(&shared_unit),
        );
        let mut tmode = HashMap::new();
        tmode.insert(
            "mode".to_string(),
            DialogValue::Choice {
                index: 0,
                text: "Create by entering distances and bearings".to_string(),
            },
        );
        let step_table = chooser_table.on_dialog_response(DialogResponse::Submitted(tmode));
        assert!(matches!(step_table, CommandStep::NeedPoint));
        let table_dlg = chooser_table.modal_dialog().expect("table dialog should open");
        assert_eq!(table_dlg.title, "New Property Line");
        assert_eq!(table_dlg.submit_label, "Accept");

        let pending_tag = Arc::new(Mutex::new(None));
        let mut tag_cmd = TagOptionsCommand {
            handle: Handle::new(10),
            text_height: 0.5,
            unit_suffix: "m".to_string(),
            decimals: 2,
            include_tick: true,
            label_stations: true,
            station_prefix: "E".to_string(),
            language: survey::OutputLanguage::Spanish,
            replace_existing: true,
            angle_unit: survey::AngleUnit::DmsBearings,
            error: None,
            active: true,
            pending_tag: Arc::clone(&pending_tag),
            shared_unit: Arc::clone(&shared_unit),
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::Spanish)),
        };
        let tag_dlg = tag_cmd.modal_dialog().expect("tag dialog");
        assert_eq!(tag_dlg.rows.len(), 5);
        assert_eq!(tag_dlg.submit_label, "Apply Tags");
        assert_eq!(tag_dlg.cancel_label, "Cancel");

        let mut tvals = HashMap::new();
        tvals.insert("height".to_string(), DialogValue::Number(0.4));
        tvals.insert("unit".to_string(), DialogValue::Text("m".to_string()));
        tvals.insert("decimals".to_string(), DialogValue::Number(2.0));
        tvals.insert("tick".to_string(), DialogValue::Bool(true));
        tvals.insert("replace".to_string(), DialogValue::Bool(true));
        let tstep = tag_cmd.on_dialog_response(DialogResponse::Submitted(tvals));
        assert!(matches!(tstep, CommandStep::Dispatch(ref s) if s == "PL_APPLY_TAG"));
        assert!(pending_tag.lock().unwrap().is_some());

        let pending_area = Arc::new(Mutex::new(None));
        let mut area_cmd = AreaOptionsCommand {
            handle: Handle::new(11),
            stage: AreaStage::Dialog,
            area_m2: Some(252.45),
            perimeter_m: 64.20,
            closed: true,
            centroid: [6.75, 9.35, 0.0],
            prefix: "Área:".to_string(),
            unit: "m²".to_string(),
            primary_unit: survey::AreaUnit::SquareMeters,
            secondary_unit: None,
            use_grouping: true,
            two_lines: false,
            include_perimeter: false,
            perimeter_unit: "ml".to_string(),
            text_height: 0.7,
            decimals: 2,
            auto_center: false,
            replace_existing: true,
            language: survey::OutputLanguage::Spanish,
            cached_text: String::new(),
            error: None,
            pending_area: Arc::clone(&pending_area),
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::Spanish)),
        };
        let area_dlg = area_cmd.modal_dialog().expect("area dialog");
        assert_eq!(area_dlg.title, "Property Line Area & Perimeter Label");
        let mut avals = HashMap::new();
        avals.insert("prefix".to_string(), DialogValue::Text("Área:".to_string()));
        avals.insert("unit".to_string(), DialogValue::Text("m²".to_string()));
        avals.insert("height".to_string(), DialogValue::Number(0.65));
        avals.insert("decimals".to_string(), DialogValue::Number(2.0));
        avals.insert("include_perimeter".to_string(), DialogValue::Bool(true));
        avals.insert("perimeter_unit".to_string(), DialogValue::Text("ml".to_string()));
        avals.insert("center".to_string(), DialogValue::Bool(false));
        avals.insert("replace".to_string(), DialogValue::Bool(true));
        let astep = area_cmd.on_dialog_response(DialogResponse::Submitted(avals));
        assert!(matches!(astep, CommandStep::NeedPoint));
        assert!(!area_cmd.on_cursor_move([5.0, 5.0, 0.0]).is_empty());
        let aplace = area_cmd.on_point([6.75, 9.35, 0.0]);
        assert!(matches!(aplace, CommandStep::Dispatch(ref s) if s == "PL_APPLY_AREA"));
        let queued = pending_area.lock().unwrap().take().expect("queued area apply");
        assert_eq!(queued.text, "Área: 252.45 m²\\PPerímetro: 64.20 ml");
    }

    #[test]
    fn north_arrow_block_and_table_title_work_cleanly() {
        assert_eq!(
            drafting::effective_table_title("   "),
            "Rumbos y Distancias"
        );

        let large_lot = [
            [0.0, 0.0, 0.0],
            [150.0, 0.0, 0.0],
            [150.0, 120.0, 0.0],
            [0.0, 120.0, 0.0],
        ];
        let rec_scale = drafting::default_north_scale(&large_lot);
        assert!(rec_scale > 5.0, "expected proportional North scale for 150x120m lot, got {rec_scale}");

        let pending_north = Arc::new(Mutex::new(None));
        let mut north_cmd = NorthArrowCommand {
            owner: Some(Handle::new(50)),
            stage: NorthArrowStage::Dialog,
            recommended_scale: rec_scale,
            scale: rec_scale,
            rotation_deg: 0.0,
            style: survey::NorthStyle::Classic,
            dual_north: false,
            true_north_offset_deg: 15.0,
            replace_existing: true,
            angle_unit: survey::AngleUnit::DmsBearings,
            language: survey::OutputLanguage::Spanish,
            error: None,
            pending_north: Arc::clone(&pending_north),
            shared_unit: Arc::new(Mutex::new(survey::AngleUnit::DmsBearings)),
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::Spanish)),
        };
        let dlg = north_cmd.modal_dialog().expect("north dialog");
        assert_eq!(dlg.title, "Property Line North Arrow");
        // Live action switch to CompassRose + Dual North updates preview Sketch
        let mut action_vals = HashMap::new();
        action_vals.insert(
            "style".to_string(),
            DialogValue::Choice {
                index: survey::NorthStyle::CompassRose.choice_index(),
                text: "Compass Rose (4-Point)".to_string(),
            },
        );
        action_vals.insert("dual_north".to_string(), DialogValue::Bool(true));
        action_vals.insert("true_north_offset".to_string(), DialogValue::Number(18.5));
        let act = north_cmd.on_dialog_action(DialogEvent {
            control_id: "dual_north".to_string(),
            action: "change".to_string(),
            value: Some(DialogValue::Bool(true)),
            current_values: action_vals,
        });
        assert!(matches!(act, DialogActionResponse::UpdateValues(ref u) if u.contains_key("north_preview")));

        let mut nvals = HashMap::new();
        nvals.insert("scale".to_string(), DialogValue::Number(1.5));
        nvals.insert("rotation".to_string(), DialogValue::Number(15.0));
        nvals.insert(
            "style".to_string(),
            DialogValue::Choice {
                index: survey::NorthStyle::Architectural.choice_index(),
                text: "Architectural / Minimalist".to_string(),
            },
        );
        nvals.insert("dual_north".to_string(), DialogValue::Bool(true));
        nvals.insert("true_north_offset".to_string(), DialogValue::Number(12.0));
        let nstep = north_cmd.on_dialog_response(DialogResponse::Submitted(nvals));
        assert!(matches!(nstep, CommandStep::NeedPoint));
        assert!(!north_cmd.on_cursor_move([2.0, 3.0, 0.0]).is_empty());
        let nplace = north_cmd.on_point([2.0, 3.0, 0.0]);
        assert!(matches!(nplace, CommandStep::Dispatch(ref s) if s == "PL_APPLY_NORTH"));
        let queued_north = pending_north
            .lock()
            .unwrap()
            .take()
            .expect("queued north insert");
        assert_eq!(queued_north.style, survey::NorthStyle::Architectural);
        assert!(queued_north.dual_north);
        assert!((queued_north.true_north_offset_deg - 12.0).abs() < 1.0e-9);
        let insert_entity = drafting::build_north_insert_for_block(
            queued_north.style.block_name(),
            queued_north.owner,
            queued_north.insertion,
            "Property Line",
            queued_north.scale,
            queued_north.rotation_deg,
        );
        let EntityType::Insert(ins) = insert_entity else {
            panic!("expected Insert entity");
        };
        assert_eq!(ins.block_name, "OCS_NORTH_ARCH");
        assert!((ins.x_scale() - 1.5).abs() < 1.0e-9);
        assert!((ins.rotation - 15.0_f64.to_radians()).abs() < 1.0e-9);
        let dual_entities = drafting::build_dual_north_entities(
            queued_north.owner,
            queued_north.insertion,
            "Property Line",
            queued_north.scale,
            queued_north.rotation_deg,
            queued_north.true_north_offset_deg,
            queued_north.angle_unit,
            queued_north.language,
        );
        assert!(dual_entities.iter().any(|e| matches!(e, EntityType::MText(m) if m.value.contains("N.R.") && m.value.contains("+12°"))));

        let groups = PropertyLinesModule.ribbon_groups();
        let has_north_svg = groups.iter().flat_map(|g| g.tools.iter()).any(|item| {
            matches!(item, RibbonItem::LargeTool(t) if t.id == "PL_NORTH" && matches!(t.icon, IconKind::Svg(_)))
        });
        assert!(has_north_svg);
    }

    #[test]
    fn gons_0_to_400_with_4_decimals_end_to_end() {
        // 1. PlaceBoundary switches live from DMS to GONS via on_dialog_action, keeping & converting rows.
        let shared_unit = Arc::new(Mutex::new(survey::AngleUnit::DmsBearings));
        let mut place = new_place_boundary(
            TABLE_HEADER,
            "Property Line".to_string(),
            Arc::clone(&shared_unit),
        );
        let mut cur_vals = HashMap::new();
        cur_vals.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(vec![
                vec!["20".into(), "N".into(), "90".into(), "0".into(), "0".into(), "E".into(), "Line".into(), "".into(), "R".into()],
                vec!["15".into(), "S".into(), "0".into(), "0".into(), "0".into(), "E".into(), "Line".into(), "".into(), "R".into()],
            ]),
        );
        cur_vals.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(true));
        let action_resp = place.on_dialog_action(DialogEvent {
            control_id: DIALOG_ANGLE_UNIT_ID.to_string(),
            action: "change".to_string(),
            value: Some(DialogValue::Choice {
                index: 1,
                text: survey::AngleUnit::dialog_options()[1].clone(),
            }),
            current_values: cur_vals,
        });
        let DialogActionResponse::ReplaceDialog(replaced) = action_resp else {
            panic!("expected ReplaceDialog on angle unit change");
        };
        let DialogControl::TypedTable { headers, rows, .. } = &replaced.rows[1].controls[0] else {
            panic!("expected TypedTable control");
        };
        assert_eq!(headers, &vec!["Distance", "Gons (0-400)", "Type", "Radius", "L/R"]);
        assert_eq!(rows[0][1], "100.0000");
        assert_eq!(rows[1][1], "200.0000");

        // Submit 4-decimal GONS values and close to form a 20x15 rectangle.
        let mut gons_submit = HashMap::new();
        gons_submit.insert(
            DIALOG_ANGLE_UNIT_ID.to_string(),
            DialogValue::Choice {
                index: 1,
                text: survey::AngleUnit::dialog_options()[1].clone(),
            },
        );
        gons_submit.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(vec![
                vec!["20".into(), "100.0000".into(), "Line".into(), "".into(), "R".into()],
                vec!["15".into(), "200.0000".into(), "Line".into(), "".into(), "R".into()],
                vec!["20".into(), "300.0000".into(), "Line".into(), "".into(), "R".into()],
            ]),
        );
        gons_submit.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(true));
        assert!(matches!(
            place.on_dialog_response(DialogResponse::Submitted(gons_submit)),
            CommandStep::NeedPoint
        ));
        let CommandStep::CommitAndEnd(EntityType::LwPolyline(poly)) =
            place.on_point([0.0, 0.0, 0.0])
        else {
            panic!("expected committed LwPolyline from GONS table");
        };
        let saved_csv = read_table(poly.common.extended_data.get_record(XDATA_APP)).unwrap();
        assert!(survey::csv_uses_gons(&saved_csv));

        // 2. EditBoundary auto-detects GONS XDATA.
        let (detected_unit, edit_rows, edit_close) = csv_to_dialog_rows_with_unit(&saved_csv);
        assert_eq!(detected_unit, survey::AngleUnit::Gons);
        assert!(edit_close);
        assert_eq!(edit_rows[0][1], "100.0000");

        // 3. SketchBoundary prompt shows live GONS reading (4 decimals).
        let mut sketch = SketchBoundary::new("Property Line".to_string(), survey::AngleUnit::Gons);
        sketch.on_point([0.0, 0.0, 0.0]);
        sketch.on_cursor_move([10.0, 10.0, 0.0]);
        assert!(sketch.prompt().contains("50.0000 gon"));

        // 4. Tag segments & schedule table format GONS with 4 decimals.
        let (pts, bulges, closed) = extract_polyline(&EntityType::LwPolyline(poly)).unwrap();
        let segments = drafting::extract_segments(&pts, &bulges, closed);
        let tags = drafting::build_segment_tag_entities(
            Handle::new(50),
            &segments,
            "Property Line",
            0.5,
            2,
            "m",
            false,
            survey::AngleUnit::Gons,
        );
        let EntityType::MText(first_tag) = &tags[0] else {
            panic!("expected MText tag");
        };
        assert!(first_tag.value.contains("100.0000 gon"));

        let table = drafting::build_bearings_table(
            Some(Handle::new(50)),
            &segments,
            "Rumbos y Distancias",
            [30.0, 0.0, 0.0],
            "Property Line",
            0.5,
            2,
            true,
            survey::AngleUnit::Gons,
            None,
        );
        assert_eq!(table.cell_text(1, 2), Some("Azimut (gon)"));
        assert_eq!(table.cell_text(2, 2), Some("100.0000g"));
        assert_eq!(table.cell_text(3, 2), Some("200.0000g"));

        // 5. North arrow converts 100.0000 gons rotation -> 90 degrees.
        let pending_north = Arc::new(Mutex::new(None));
        let mut north_gons = NorthArrowCommand {
            owner: None,
            stage: NorthArrowStage::Dialog,
            recommended_scale: 1.0,
            scale: 1.0,
            rotation_deg: 0.0,
            style: survey::NorthStyle::Classic,
            dual_north: false,
            true_north_offset_deg: 0.0,
            replace_existing: false,
            angle_unit: survey::AngleUnit::Gons,
            language: survey::OutputLanguage::English,
            error: None,
            pending_north: Arc::clone(&pending_north),
            shared_unit: Arc::new(Mutex::new(survey::AngleUnit::Gons)),
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::English)),
        };
        let mut nvals = HashMap::new();
        nvals.insert(
            DIALOG_ANGLE_UNIT_ID.to_string(),
            DialogValue::Choice {
                index: 1,
                text: "GONS (0–400 gon, 4 decimals)".to_string(),
            },
        );
        nvals.insert("scale".to_string(), DialogValue::Number(1.0));
        nvals.insert("rotation".to_string(), DialogValue::Number(100.0));
        assert!(matches!(
            north_gons.on_dialog_response(DialogResponse::Submitted(nvals)),
            CommandStep::NeedPoint
        ));
        north_gons.on_point([0.0, 0.0, 0.0]);
        let queued = pending_north.lock().unwrap().take().unwrap();
        assert!((queued.rotation_deg - 90.0).abs() < 1.0e-9);
    }

    #[test]
    fn xdata_geometry_sync_allows_move_and_detects_grip_or_rotation_edits() {
        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20,N,90,E,Line,,\n\
                   15,S,0,E,Line,,\n\
                   20,S,90,W,Line,,\n\
                   ,,,,Close,,\n";
        let shifted_pts = [
            [100.0, 200.0, 0.0],
            [120.0, 200.0, 0.0],
            [120.0, 185.0, 0.0],
            [100.0, 185.0, 0.0],
        ];
        let bulges = [0.0; 4];
        assert!(xdata_matches_geometry(csv, &shifted_pts, &bulges, true));

        // Stretched corner must be detected as stale XDATA.
        let mut stretched = shifted_pts;
        stretched[1][0] = 125.0;
        assert!(!xdata_matches_geometry(csv, &stretched, &bulges, true));

        // Changed arc bulge must be detected as stale XDATA.
        let arc_bulges = [0.2, 0.0, 0.0, 0.0];
        assert!(!xdata_matches_geometry(csv, &shifted_pts, &arc_bulges, true));
    }

    #[test]
    fn sketch_and_rect_support_mid_command_undo_and_drafting_base() {
        let mut sketch = SketchBoundary::new(
            "Property Line".to_string(),
            survey::AngleUnit::DmsBearings,
        );
        assert_eq!(sketch.drafting_base(), None);
        assert!(sketch.on_undo_step().is_none());

        sketch.on_point([1.0, 2.0, 0.0]);
        assert_eq!(sketch.drafting_base(), Some([1.0, 2.0, 0.0]));
        sketch.on_point([11.0, 2.0, 0.0]);
        assert_eq!(sketch.drafting_base(), Some([11.0, 2.0, 0.0]));

        assert!(matches!(sketch.on_undo_step(), Some(CommandStep::NeedPoint)));
        assert_eq!(sketch.drafting_base(), Some([1.0, 2.0, 0.0]));

        let mut rect = SketchRectBoundary::new(
            "Property Line".to_string(),
            survey::AngleUnit::Gons,
        );
        assert_eq!(rect.drafting_base(), None);
        rect.on_point([5.0, 6.0, 0.0]);
        assert_eq!(rect.drafting_base(), Some([5.0, 6.0, 0.0]));
        assert!(matches!(rect.on_undo_step(), Some(CommandStep::NeedPoint)));
        assert_eq!(rect.drafting_base(), None);
    }

    #[test]
    fn typed_table_add_row_fills_defaults_and_convert_preserves_south_without_distance() {
        let shared_unit = Arc::new(Mutex::new(survey::AngleUnit::DmsBearings));
        let mut place = new_place_boundary(
            TABLE_HEADER,
            "Property Line".to_string(),
            Arc::clone(&shared_unit),
        );
        let mut cur_vals = HashMap::new();
        cur_vals.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(vec![
                starter_dialog_row_for_unit(survey::AngleUnit::DmsBearings),
                vec![String::new(); 9],
            ]),
        );
        let resp = place.on_dialog_action(DialogEvent {
            control_id: DIALOG_TABLE_ID.to_string(),
            action: "add_row".to_string(),
            value: None,
            current_values: cur_vals,
        });
        let DialogActionResponse::UpdateValues(updates) = resp else {
            panic!("expected UpdateValues on add_row");
        };
        let Some(DialogValue::Table(updated_rows)) = updates.get(DIALOG_TABLE_ID) else {
            panic!("expected updated Table value");
        };
        assert_eq!(updated_rows.len(), 2);
        assert_eq!(updated_rows[1][1], "N");
        assert_eq!(updated_rows[1][5], "E");
        assert_eq!(updated_rows[1][6], "Line");
        assert_eq!(updated_rows[1][8], "R");

        // Due South with empty distance must convert to 200.0000 gon, not 0.0000.
        let south_rows = vec![vec![
            "".into(), "S".into(), "0".into(), "0".into(), "0".into(), "E".into(), "Line".into(), "".into(), "R".into(),
        ]];
        let gons_rows = convert_dialog_rows(
            &south_rows,
            survey::AngleUnit::DmsBearings,
            survey::AngleUnit::Gons,
        );
        assert_eq!(gons_rows[0][1], "200.0000");
    }

    #[test]
    fn dedup_segments_station_labels_and_arc_radius_annotations() {
        // Coincident duplicate vertex at start plus an arc on segment 1-2.
        let pts = [
            [0.0, 0.0, 0.0],
            [1.0e-12, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let bulges = [0.0, 0.2679491924311227, 0.0, 0.0, 0.0]; // 60° arc (R = 10.0)
        let segments = drafting::extract_segments(&pts, &bulges, true);
        assert_eq!(segments.len(), 4);
        assert_eq!(segments[0].format_station(""), "1-2");
        assert_eq!(segments[3].format_station(""), "4-1");
        assert_eq!(segments[0].format_station("E"), "E1-E2");
        assert_eq!(segments[3].format_station("E"), "E4-E1");
        assert!((segments[0].radius.unwrap() - 10.0).abs() < 1.0e-6);

        let owner = Handle::new(77);
        let stations = drafting::build_vertex_station_labels(
            owner,
            &pts,
            &bulges,
            true,
            &segments,
            "Property Line",
            0.5,
            "E",
        );
        assert_eq!(stations.len(), 4);
        let EntityType::MText(first_station) = &stations[0] else {
            panic!("expected centered MText station label");
        };
        assert_eq!(first_station.value, "E1");
        assert_eq!(first_station.attachment_point, AttachmentPoint::MiddleCenter);

        let tags = drafting::build_segment_tag_entities(
            owner,
            &segments,
            "Property Line",
            0.5,
            2,
            "m",
            false,
            survey::AngleUnit::DmsBearings,
        );
        let EntityType::MText(arc_tag) = &tags[0] else {
            panic!("expected MText tag for arc segment");
        };
        assert!(arc_tag.value.contains("R=10.00 m"), "arc tag was: {}", arc_tag.value);

        let table = drafting::build_bearings_table(
            Some(owner),
            &segments,
            "Rumbos y Distancias",
            [20.0, 10.0, 0.0],
            "Property Line",
            0.5,
            2,
            true,
            survey::AngleUnit::DmsBearings,
            None,
        );
        assert!(
            table.cell_text(2, 1).unwrap().contains("R=10.00"),
            "arc distance cell was: {:?}",
            table.cell_text(2, 1)
        );
    }

    #[test]
    fn options_dialogs_preserve_inputs_on_validation_error() {
        let shared_unit = Arc::new(Mutex::new(survey::AngleUnit::DmsBearings));
        let mut tag_cmd = TagOptionsCommand {
            handle: Handle::new(10),
            text_height: 0.5,
            unit_suffix: "m".to_string(),
            decimals: 2,
            include_tick: true,
            label_stations: false,
            station_prefix: "St.".to_string(),
            language: survey::OutputLanguage::English,
            replace_existing: true,
            angle_unit: survey::AngleUnit::DmsBearings,
            error: None,
            active: true,
            pending_tag: Arc::new(Mutex::new(None)),
            shared_unit,
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::English)),
        };
        let mut bad = HashMap::new();
        bad.insert("height".to_string(), DialogValue::Number(0.0));
        bad.insert("unit".to_string(), DialogValue::Text("ft".to_string()));
        bad.insert("decimals".to_string(), DialogValue::Number(3.0));
        bad.insert("tick".to_string(), DialogValue::Bool(false));
        bad.insert("replace".to_string(), DialogValue::Bool(false));
        assert!(matches!(
            tag_cmd.on_dialog_response(DialogResponse::Submitted(bad)),
            CommandStep::NeedPoint
        ));
        assert!(tag_cmd.error.is_some());
        assert_eq!(tag_cmd.unit_suffix, "ft");
        assert_eq!(tag_cmd.decimals, 3);
        assert!(!tag_cmd.include_tick);
        assert!(!tag_cmd.replace_existing);
    }

    #[test]
    fn declarations_json_and_metadata_xdata_are_valid() {
        let plugin = PropertyLinesPlugin::default();
        let decl = plugin.declarations().expect("declarations JSON present");
        assert!(decl.contains("\"context_menu\""));
        assert!(decl.contains("\"xdata_properties\""));
        assert!(decl.contains("OPENCAD_PROPERTY_LINES_META"));
        assert!(MANIFEST.xdata_apps.contains(&XDATA_META_APP));

        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20,N,90,E,Line,,\n\
                   15,S,0,E,Line,,\n\
                   20,S,90,W,Line,,\n\
                   ,,,,Close,,\n";
        let boundary = survey::from_csv(csv).unwrap();
        let poly = make_property_polyline([0.0, 0.0, 0.0], &boundary, "Property Line", csv);
        let meta = poly.common.extended_data.get_record(XDATA_META_APP);
        assert_eq!(drafting::read_meta_value(meta, "status"), Some("Closed"));
        assert_eq!(drafting::read_meta_value(meta, "vertices"), Some("4"));
        assert_eq!(drafting::read_meta_value(meta, "area_m2"), Some("300.00 m²"));

        // Hidden annotation config codecs round-trip cleanly and stay preserved across meta rebuilds.
        let tag_cfg = tools::SavedTagConfig {
            text_height: 0.65,
            decimals: 3,
            unit_suffix: "m | ft".to_string(),
            include_tick: false,
            angle_unit: survey::AngleUnit::AzimuthDeg,
            label_stations: true,
            station_prefix: "Est.".to_string(),
        };
        let decoded_tag = tools::SavedTagConfig::decode(&tag_cfg.encode()).unwrap();
        assert_eq!(decoded_tag.unit_suffix, "m | ft");
        assert_eq!(decoded_tag.angle_unit, survey::AngleUnit::AzimuthDeg);
        assert!(decoded_tag.label_stations);
        assert_eq!(decoded_tag.station_prefix, "Est.");

        let area_cfg = tools::SavedAreaConfig {
            text_height: 0.8,
            decimals: 2,
            prefix: "Área=".to_string(),
            primary_unit: survey::AreaUnit::SquareMeters,
            custom_symbol: String::new(),
            secondary_unit: Some(survey::AreaUnit::Tareas),
            use_grouping: true,
            two_lines: true,
            language: survey::OutputLanguage::Spanish,
            include_perimeter: true,
            perimeter_unit: "ml".to_string(),
        };
        let decoded_area = tools::SavedAreaConfig::decode(&area_cfg.encode()).unwrap();
        assert_eq!(decoded_area.prefix, "Área=");
        assert_eq!(decoded_area.secondary_unit, Some(survey::AreaUnit::Tareas));
        assert!(decoded_area.include_perimeter);
        assert_eq!(decoded_area.perimeter_unit, "ml");
        assert_eq!(
            decoded_area.format_label(None, 120.5, false),
            "Longitud: 120.50 ml"
        );

        let table_cfg = tools::SavedTableConfig {
            title: "Cuadro | Rumbos".to_string(),
            text_height: 0.5,
            decimals: 2,
            compact_bearing: false,
            label_stations: true,
            angle_unit: survey::AngleUnit::Gons,
            include_summary_row: true,
            include_coordinates: true,
            include_curve_column: true,
            language: survey::OutputLanguage::Spanish,
            station_prefix: "E".to_string(),
        };
        let decoded_table = tools::SavedTableConfig::decode(&table_cfg.encode()).unwrap();
        assert_eq!(decoded_table.title, "Cuadro | Rumbos");
        assert!(decoded_table.include_coordinates);
        assert!(decoded_table.include_curve_column);
        assert_eq!(decoded_table.language, survey::OutputLanguage::Spanish);
        assert_eq!(decoded_table.station_prefix, "E");
        let legacy_table =
            tools::SavedTableConfig::decode("Rumbos y Distancias|0.5000|2|1|1|dms|1|0|0").unwrap();
        assert_eq!(legacy_table.language, survey::OutputLanguage::Spanish);
        assert_eq!(legacy_table.station_prefix, "E");
    }

    #[test]
    fn live_sketch_preview_bowditch_button_and_azimuth_deg_in_table_dialog() {
        let shared_unit = Arc::new(Mutex::new(survey::AngleUnit::DmsBearings));
        let mut place = new_place_boundary(
            TABLE_HEADER,
            "Property Line".to_string(),
            Arc::clone(&shared_unit),
        );

        // Imperfect 4-sided traverse: pressing Bowditch button inside dialog adjusts and closes it!
        let mut vals = HashMap::new();
        vals.insert(
            DIALOG_TABLE_ID.to_string(),
            DialogValue::Table(vec![
                vec!["20.20".into(), "N".into(), "90".into(), "0".into(), "0".into(), "E".into(), "Line".into(), "".into(), "R".into()],
                vec!["15.10".into(), "S".into(), "0".into(), "0".into(), "0".into(), "E".into(), "Line".into(), "".into(), "R".into()],
                vec!["20.00".into(), "S".into(), "90".into(), "0".into(), "0".into(), "W".into(), "Line".into(), "".into(), "R".into()],
                vec!["15.00".into(), "N".into(), "0".into(), "0".into(), "0".into(), "E".into(), "Line".into(), "".into(), "R".into()],
            ]),
        );
        vals.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(false));

        let resp = place.on_dialog_action(DialogEvent {
            control_id: DIALOG_BOWDITCH_ID.to_string(),
            action: "click".to_string(),
            value: None,
            current_values: vals,
        });
        let DialogActionResponse::UpdateValues(updates) = resp else {
            panic!("expected UpdateValues from Bowditch button");
        };
        assert!(matches!(updates.get(DIALOG_PREVIEW_ID), Some(DialogValue::Sketch(items)) if !items.is_empty()));
        let Some(DialogValue::Text(summary)) = updates.get(DIALOG_SUMMARY_ID) else {
            panic!("expected live summary text");
        };
        assert!(summary.contains("Bowditch adjusted") && summary.contains("Closed"), "got: {summary}");

        // Switch live to Azimuth Degrees (0-360°)
        let Some(DialogValue::Table(adj_rows)) = updates.get(DIALOG_TABLE_ID) else {
            panic!("expected adjusted rows");
        };
        let mut switch_vals = HashMap::new();
        switch_vals.insert(DIALOG_TABLE_ID.to_string(), DialogValue::Table(adj_rows.clone()));
        switch_vals.insert(DIALOG_CLOSE_ID.to_string(), DialogValue::Bool(false));
        let sw = place.on_dialog_action(DialogEvent {
            control_id: DIALOG_ANGLE_UNIT_ID.to_string(),
            action: "change".to_string(),
            value: Some(DialogValue::Choice {
                index: 2,
                text: survey::AngleUnit::dialog_options()[2].clone(),
            }),
            current_values: switch_vals,
        });
        let DialogActionResponse::ReplaceDialog(replaced) = sw else {
            panic!("expected ReplaceDialog switching to Azimuth Degrees");
        };
        let DialogControl::TypedTable { headers, rows, .. } = &replaced.rows[1].controls[0] else {
            panic!("expected TypedTable for Azimuth Degrees");
        };
        assert_eq!(headers[1], "Azimuth (0°-360°)");
        assert_eq!(rows.len(), 4);
    }

    #[test]
    fn enhanced_table_with_coords_curves_and_summary_row_works() {
        let pts = [
            [100.0, 200.0, 0.0],
            [110.0, 200.0, 0.0],
            [110.0, 210.0, 0.0],
            [100.0, 210.0, 0.0],
        ];
        let bulges = [0.2679491924311227, 0.0, 0.0, 0.0];
        let segments = drafting::extract_segments(&pts, &bulges, true);
        let boundary = survey::boundary_from_points(&pts, &bulges, true);
        let opts = drafting::TableBuildOptions {
            title: "Cuadro Técnico",
            text_height: 0.5,
            decimals: 2,
            compact_bearing: true,
            angle_unit: survey::AngleUnit::AzimuthDeg,
            language: survey::OutputLanguage::Spanish,
            station_prefix: "E",
            include_summary_row: true,
            include_coordinates: true,
            include_curve_column: true,
            closed_area: boundary.area,
            total_perimeter: survey::boundary_perimeter(&boundary),
        };
        let table = drafting::build_bearings_table_with_options(
            Some(Handle::new(5)),
            &segments,
            &opts,
            [130.0, 210.0, 0.0],
            "Property Line",
            None,
        );
        // 6 columns: Estación, Norte (Y), Este (X), Distancia, Azimut (°), Curva (R / Δ / C)
        assert_eq!(table.columns.len(), 6);
        // 2 header rows + 4 data rows + 1 summary row = 7 rows
        assert_eq!(table.rows.len(), 7);
        assert_eq!(table.cell_text(1, 1), Some("Norte (Y)"));
        assert_eq!(table.cell_text(1, 2), Some("Este (X)"));
        assert_eq!(table.cell_text(1, 4), Some("Azimut (°)"));
        assert_eq!(table.cell_text(1, 5), Some("Curva (R / Δ / C)"));
        assert_eq!(table.cell_text(2, 0), Some("E1-E2"));
        assert_eq!(table.cell_text(2, 1), Some("200.00"));
        assert_eq!(table.cell_text(2, 2), Some("100.00"));
        assert!(table.cell_text(2, 5).unwrap().contains("R=10.00"));
        assert!(table.cell_text(6, 0).unwrap().contains("Perímetro:"));
        assert!(table.cell_text(6, 0).unwrap().contains("Área:"));
        assert_eq!(table.merged_ranges.len(), 2); // Title row + Summary row
    }

    #[test]
    fn setback_reverse_and_export_commands_work_end_to_end() {
        let pts = vec![
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 15.0, 0.0],
            [0.0, 15.0, 0.0],
        ];
        let bulges = vec![0.0; 4];
        let segs = drafting::extract_segments(&pts, &bulges, true);

        // 1. Setback command: apply uniform 2m and submit -> buildable 176 m²
        let pending_sb = Arc::new(Mutex::new(None));
        let mut sb_cmd = tools::SetbackCommand {
            handle: Handle::new(21),
            points: pts.clone(),
            bulges: bulges.clone(),
            original_area_m2: 300.0,
            uniform_dist: 2.0,
            rows: tools::SetbackCommand::build_rows(
                &segs,
                survey::AngleUnit::DmsBearings,
                "E",
                2.0,
            ),
            replace_existing: true,
            label_area: true,
            text_height: 0.5,
            language: survey::OutputLanguage::Spanish,
            station_prefix: "E".to_string(),
            error: None,
            active: true,
            pending_setback: Arc::clone(&pending_sb),
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::Spanish)),
        };
        assert!(sb_cmd.modal_dialog().is_some());
        assert_eq!(sb_cmd.rows[0][0], "E1-E2");
        let mut sb_vals = HashMap::new();
        sb_vals.insert("uniform".to_string(), DialogValue::Number(2.0));
        sb_vals.insert("setbacks".to_string(), DialogValue::Table(sb_cmd.rows.clone()));
        sb_vals.insert("replace".to_string(), DialogValue::Bool(true));
        sb_vals.insert("label_area".to_string(), DialogValue::Bool(true));
        assert!(matches!(
            sb_cmd.on_dialog_response(DialogResponse::Submitted(sb_vals)),
            CommandStep::Dispatch(ref s) if s == "PL_APPLY_SETBACK"
        ));
        let sb_res = pending_sb.lock().unwrap().take().unwrap();
        assert!((sb_res.buildable_area_m2 - 176.0).abs() < 1.0e-6);
        assert_eq!(sb_res.language, survey::OutputLanguage::Spanish);

        // 2. Reverse / Station 1 command: rotate to vertex 2 and reverse
        let pending_edit = Arc::new(Mutex::new(None));
        let mut rev_cmd = tools::ReverseDirectionCommand {
            handle: Handle::new(22),
            points: pts.clone(),
            bulges: bulges.clone(),
            closed: true,
            angle_unit: survey::AngleUnit::DmsBearings,
            station_prefix: "E".to_string(),
            reverse: true,
            start_index: 1,
            refresh_annotations: true,
            active: true,
            pending_edit: Arc::clone(&pending_edit),
        };
        let mut rvals = HashMap::new();
        rvals.insert("reverse".to_string(), DialogValue::Bool(true));
        rvals.insert(
            "start_vertex".to_string(),
            DialogValue::Choice {
                index: 1,
                text: "Vertex 2".to_string(),
            },
        );
        rvals.insert("refresh".to_string(), DialogValue::Bool(true));
        assert!(matches!(
            rev_cmd.on_dialog_response(DialogResponse::Submitted(rvals)),
            CommandStep::Dispatch(ref s) if s == "PL_APPLY_EDIT"
        ));
        let rev_edit = pending_edit.lock().unwrap().take().unwrap();
        assert_eq!(rev_edit.origin, [20.0, 0.0, 0.0]);
        assert!(rev_edit.refresh_annotations);
        assert!((rev_edit.boundary.area.unwrap() - 300.0).abs() < 1.0e-6);

        // 3. Export & Closure Report command generates valid report & queues CSV + TXT
        let pending_exp = Arc::new(Mutex::new(None));
        let closure = survey::closure_report_from_boundary(&survey::boundary_from_points(
            &pts, &bulges, true,
        ));
        let mut exp_cmd = tools::ExportReportCommand {
            points: pts,
            bulges,
            closed: true,
            angle_unit: survey::AngleUnit::DmsBearings,
            language: survey::OutputLanguage::English,
            station_prefix: "St.".to_string(),
            closure,
            csv_path: String::new(),
            save_txt: true,
            error: None,
            active: true,
            pending_export: Arc::clone(&pending_exp),
            shared_unit: Arc::new(Mutex::new(survey::AngleUnit::DmsBearings)),
            shared_language: Arc::new(Mutex::new(survey::OutputLanguage::English)),
        };
        let mut evals = HashMap::new();
        evals.insert(
            "csv_path".to_string(),
            DialogValue::Text("parcel_out".to_string()),
        );
        evals.insert("save_txt".to_string(), DialogValue::Bool(true));
        assert!(matches!(
            exp_cmd.on_dialog_response(DialogResponse::Submitted(evals)),
            CommandStep::Dispatch(ref s) if s == "PL_APPLY_EXPORT"
        ));
        let exp_res = pending_exp.lock().unwrap().take().unwrap();
        assert_eq!(exp_res.csv_path, "parcel_out.csv");
        assert!(exp_res.csv_content.starts_with("Distance,N/S,Bearing,E/W"));
        let (txt_path, txt_body) = exp_res.report_txt.unwrap();
        assert_eq!(txt_path, "parcel_out_report.txt");
        assert!(txt_body.contains("Perimeter: 70.0000 m"));
        assert!(txt_body.contains("St.1-St.2"));
    }

    #[test]
    fn multilanguage_tables_stations_and_reports_work() {
        assert_eq!(
            survey::OutputLanguage::from_host_tag("es-DO"),
            survey::OutputLanguage::Spanish
        );
        assert_eq!(
            survey::OutputLanguage::from_host_tag("en-US"),
            survey::OutputLanguage::English
        );
        assert_eq!(
            survey::OutputLanguage::from_host_tag("pt-BR"),
            survey::OutputLanguage::Portuguese
        );
        assert_eq!(
            survey::OutputLanguage::from_host_tag("fr-FR"),
            survey::OutputLanguage::French
        );
        assert_eq!(
            survey::OutputLanguage::from_host_tag("de-DE"),
            survey::OutputLanguage::German
        );
        assert_eq!(
            survey::OutputLanguage::from_host_tag("it-IT"),
            survey::OutputLanguage::Italian
        );
        assert_eq!(
            survey::OutputLanguage::from_host_tag("tr-TR"),
            survey::OutputLanguage::Turkish
        );

        let pts = [
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 15.0, 0.0],
            [0.0, 15.0, 0.0],
        ];
        let bulges = [0.0; 4];
        let segments = drafting::extract_segments(&pts, &bulges, true);
        let boundary = survey::boundary_from_points(&pts, &bulges, true);
        let perim = survey::boundary_perimeter(&boundary);

        for (lang, expected_title, expected_st_col, expected_dir_col, expected_cell0, expected_summary) in [
            (
                survey::OutputLanguage::English,
                "Bearings and Distances",
                "Station",
                "Bearing",
                "St.1-St.2",
                "Perimeter:",
            ),
            (
                survey::OutputLanguage::Portuguese,
                "Rumos e Distâncias",
                "Estação",
                "Rumo",
                "E1-E2",
                "Perímetro:",
            ),
            (
                survey::OutputLanguage::French,
                "Gisements et Distances",
                "Station",
                "Gisement",
                "St.1-St.2",
                "Périmètre :",
            ),
            (
                survey::OutputLanguage::German,
                "Richtungen und Strecken",
                "Punkt",
                "Richtung",
                "P1-P2",
                "Umfang:",
            ),
            (
                survey::OutputLanguage::Italian,
                "Direzioni e Distanze",
                "Stazione",
                "Direzione",
                "St.1-St.2",
                "Perimetro:",
            ),
            (
                survey::OutputLanguage::Turkish,
                "Semt ve Mesafeler",
                "İstasyon",
                "Semt",
                "İst.1-İst.2",
                "Çevre:",
            ),
        ] {
            let prefix = lang.default_station_prefix();
            let opts = drafting::TableBuildOptions {
                title: lang.default_table_title(),
                text_height: 0.5,
                decimals: 2,
                compact_bearing: true,
                angle_unit: survey::AngleUnit::DmsBearings,
                language: lang,
                station_prefix: prefix,
                include_summary_row: true,
                include_coordinates: false,
                include_curve_column: false,
                closed_area: boundary.area,
                total_perimeter: perim,
            };
            let table = drafting::build_bearings_table_with_options(
                Some(Handle::new(50)),
                &segments,
                &opts,
                [0.0, 0.0, 0.0],
                "Property Line",
                None,
            );
            assert_eq!(table.cell_text(0, 0), Some(expected_title));
            assert_eq!(table.cell_text(1, 0), Some(expected_st_col));
            assert_eq!(table.cell_text(1, 2), Some(expected_dir_col));
            assert_eq!(table.cell_text(2, 0), Some(expected_cell0));
            assert!(
                table.cell_text(6, 0).unwrap().contains(expected_summary),
                "lang {:?} summary was: {:?}",
                lang,
                table.cell_text(6, 0)
            );
        }

        // Spanish report uses localized headings and prefixed segment names.
        let es_report = survey::format_technical_report(
            &pts,
            &bulges,
            true,
            survey::AngleUnit::DmsBearings,
            &survey::closure_report_from_boundary(&boundary),
            survey::OutputLanguage::Spanish,
            "E",
        );
        assert!(es_report.contains("=== REPORTE TOPOGRÁFICO DE LINDEROS Y CIERRE ==="));
        assert!(es_report.contains("Perímetro: 70.0000 m"));
        assert!(es_report.contains("E1-E2"));

        // Live language switch in ScheduleTableCommand updates default title & station prefix,
        // while preserving custom values.
        let shared_lang = Arc::new(Mutex::new(survey::OutputLanguage::Spanish));
        let mut tbl_cmd = ScheduleTableCommand {
            handle: Handle::new(99),
            segments,
            closed_area: boundary.area,
            total_perimeter: perim,
            error: None,
            stage: ScheduleTableStage::Dialog,
            title: "Rumbos y Distancias".to_string(),
            text_height: 0.5,
            decimals: 2,
            compact_bearing: true,
            label_stations: true,
            replace_existing: true,
            include_summary_row: true,
            include_coordinates: false,
            include_curve_column: false,
            angle_unit: survey::AngleUnit::DmsBearings,
            language: survey::OutputLanguage::Spanish,
            station_prefix: "E".to_string(),
            cached_layout: None,
            pending_table: Arc::new(Mutex::new(None)),
            shared_unit: Arc::new(Mutex::new(survey::AngleUnit::DmsBearings)),
            shared_language: Arc::clone(&shared_lang),
        };
        let mut curr = HashMap::new();
        curr.insert(
            "title".to_string(),
            DialogValue::Text("Rumbos y Distancias".to_string()),
        );
        curr.insert("station_prefix".to_string(), DialogValue::Text("E".to_string()));
        let act = tbl_cmd.on_dialog_action(DialogEvent {
            control_id: "language".to_string(),
            action: "change".to_string(),
            value: Some(DialogValue::Choice {
                index: survey::OutputLanguage::English.choice_index(),
                text: "English".to_string(),
            }),
            current_values: curr,
        });
        let DialogActionResponse::UpdateValues(upd) = act else {
            panic!("expected UpdateValues on language switch");
        };
        assert_eq!(
            upd.get("title"),
            Some(&DialogValue::Text("Bearings and Distances".to_string()))
        );
        assert_eq!(
            upd.get("station_prefix"),
            Some(&DialogValue::Text("St.".to_string()))
        );
        assert_eq!(*shared_lang.lock().unwrap(), survey::OutputLanguage::English);

        // Custom user title and station prefix are preserved across language switches.
        let mut custom_curr = HashMap::new();
        custom_curr.insert("title".to_string(), DialogValue::Text("Lote A-12".to_string()));
        custom_curr.insert("station_prefix".to_string(), DialogValue::Text("Mo".to_string()));
        let custom_act = tbl_cmd.on_dialog_action(DialogEvent {
            control_id: "language".to_string(),
            action: "change".to_string(),
            value: Some(DialogValue::Choice {
                index: survey::OutputLanguage::Portuguese.choice_index(),
                text: "Português".to_string(),
            }),
            current_values: custom_curr,
        });
        assert!(matches!(custom_act, DialogActionResponse::None));
        assert_eq!(tbl_cmd.title, "Lote A-12");
        assert_eq!(tbl_cmd.station_prefix, "Mo");
    }
}
