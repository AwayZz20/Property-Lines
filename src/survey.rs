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
    /// Full-circle clockwise azimuth in degrees (`0°–360°`, `0°` = North, `90°` = East).
    AzimuthDeg,
}

impl AngleUnit {
    pub fn choice_index(self) -> usize {
        match self {
            Self::DmsBearings => 0,
            Self::Gons => 1,
            Self::AzimuthDeg => 2,
        }
    }

    pub fn from_choice_index(index: usize) -> Self {
        match index {
            1 => Self::Gons,
            2 => Self::AzimuthDeg,
            _ => Self::DmsBearings,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::DmsBearings => "Quadrant DMS (0°–90°)",
            Self::Gons => "GONS (0–400 gon)",
            Self::AzimuthDeg => "Azimuth Degrees (0°–360°)",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::DmsBearings => "dms",
            Self::Gons => "gons",
            Self::AzimuthDeg => "azdeg",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "gons" | "gon" => Self::Gons,
            "azdeg" | "azimuth_deg" | "deg" => Self::AzimuthDeg,
            _ => Self::DmsBearings,
        }
    }

    pub fn dialog_options() -> Vec<String> {
        vec![
            "Quadrant DMS (0°–90°, N/S E/W)".to_string(),
            "GONS (0–400 gon, 4 decimals)".to_string(),
            "Azimuth Degrees (0°–360°, DMS)".to_string(),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AreaUnit {
    #[default]
    SquareMeters,
    Hectares,
    SquareFeet,
    Acres,
    Tareas,
    SquareVaras,
}

impl AreaUnit {
    pub fn convert_from_m2(self, area_m2: f64) -> f64 {
        match self {
            Self::SquareMeters => area_m2,
            Self::Hectares => area_m2 / 10_000.0,
            Self::SquareFeet => area_m2 * 10.763_910_416_709_722,
            Self::Acres => area_m2 / 4_046.856_422_4,
            // Dominican / Caribbean tarea = 628.863452 m²
            Self::Tareas => area_m2 / 628.863_452,
            // Standard vara cuadrada = 0.6987371689 m²
            Self::SquareVaras => area_m2 / 0.698_737_168_9,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::SquareMeters => "m²",
            Self::Hectares => "ha",
            Self::SquareFeet => "ft²",
            Self::Acres => "ac",
            Self::Tareas => "tareas",
            Self::SquareVaras => "v²",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::SquareMeters => "m2",
            Self::Hectares => "ha",
            Self::SquareFeet => "ft2",
            Self::Acres => "ac",
            Self::Tareas => "tareas",
            Self::SquareVaras => "v2",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "ha" | "hectares" => Self::Hectares,
            "ft2" | "ft²" | "sqft" => Self::SquareFeet,
            "ac" | "acres" => Self::Acres,
            "tareas" | "tarea" => Self::Tareas,
            "v2" | "v²" | "varas2" => Self::SquareVaras,
            _ => Self::SquareMeters,
        }
    }

    pub fn choice_index(self) -> usize {
        match self {
            Self::SquareMeters => 0,
            Self::Hectares => 1,
            Self::SquareFeet => 2,
            Self::Acres => 3,
            Self::Tareas => 4,
            Self::SquareVaras => 5,
        }
    }

    pub fn from_choice_index(index: usize) -> Self {
        match index {
            1 => Self::Hectares,
            2 => Self::SquareFeet,
            3 => Self::Acres,
            4 => Self::Tareas,
            5 => Self::SquareVaras,
            _ => Self::SquareMeters,
        }
    }

    pub fn primary_dialog_options() -> Vec<String> {
        vec![
            "Square Meters (m²)".to_string(),
            "Hectares (ha)".to_string(),
            "Square Feet (ft²)".to_string(),
            "Acres (ac)".to_string(),
            "Tareas (628.86 m²)".to_string(),
            "Square Varas (v²)".to_string(),
        ]
    }

    pub fn secondary_dialog_options() -> Vec<String> {
        let mut opts = vec!["None".to_string()];
        opts.extend(Self::primary_dialog_options());
        opts
    }

    pub fn from_secondary_index(index: usize) -> Option<Self> {
        if index == 0 {
            None
        } else {
            Some(Self::from_choice_index(index - 1))
        }
    }

    pub fn to_secondary_index(opt: Option<Self>) -> usize {
        match opt {
            None => 0,
            Some(u) => u.choice_index() + 1,
        }
    }
}

/// Output language for CAD schedules, labels, station prefixes, and closure reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputLanguage {
    #[default]
    English,
    Spanish,
    Portuguese,
    French,
    German,
    Italian,
    Turkish,
}

impl OutputLanguage {
    pub fn from_host_tag(tag: &str) -> Self {
        let primary = tag
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match primary.as_str() {
            "es" => Self::Spanish,
            "pt" => Self::Portuguese,
            "fr" => Self::French,
            "de" => Self::German,
            "it" => Self::Italian,
            "tr" => Self::Turkish,
            _ => Self::English,
        }
    }

    pub fn from_host_env() -> Self {
        ocs_plugin_api::host_language()
            .map(|tag| Self::from_host_tag(&tag))
            .unwrap_or(Self::English)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
            Self::Portuguese => "pt",
            Self::French => "fr",
            Self::German => "de",
            Self::Italian => "it",
            Self::Turkish => "tr",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "es" | "spanish" | "español" => Self::Spanish,
            "pt" | "portuguese" | "português" => Self::Portuguese,
            "fr" | "french" | "français" => Self::French,
            "de" | "german" | "deutsch" => Self::German,
            "it" | "italian" | "italiano" => Self::Italian,
            "tr" | "turkish" | "türkçe" => Self::Turkish,
            _ => Self::English,
        }
    }

    pub fn choice_index(self) -> usize {
        match self {
            Self::English => 0,
            Self::Spanish => 1,
            Self::Portuguese => 2,
            Self::French => 3,
            Self::German => 4,
            Self::Italian => 5,
            Self::Turkish => 6,
        }
    }

    pub fn from_choice_index(index: usize) -> Self {
        match index {
            1 => Self::Spanish,
            2 => Self::Portuguese,
            3 => Self::French,
            4 => Self::German,
            5 => Self::Italian,
            6 => Self::Turkish,
            _ => Self::English,
        }
    }

    pub fn dialog_options() -> Vec<String> {
        vec![
            "English".to_string(),
            "Español".to_string(),
            "Português".to_string(),
            "Français".to_string(),
            "Deutsch".to_string(),
            "Italiano".to_string(),
            "Türkçe".to_string(),
        ]
    }

    pub fn default_table_title(self) -> &'static str {
        match self {
            Self::English => "Bearings and Distances",
            Self::Spanish => "Rumbos y Distancias",
            Self::Portuguese => "Rumos e Distâncias",
            Self::French => "Gisements et Distances",
            Self::German => "Richtungen und Strecken",
            Self::Italian => "Direzioni e Distanze",
            Self::Turkish => "Semt ve Mesafeler",
        }
    }

    pub fn is_default_table_title(title: &str) -> bool {
        let trimmed = title.trim();
        trimmed.is_empty()
            || [
                Self::English,
                Self::Spanish,
                Self::Portuguese,
                Self::French,
                Self::German,
                Self::Italian,
                Self::Turkish,
            ]
            .into_iter()
            .any(|lang| trimmed.eq_ignore_ascii_case(lang.default_table_title()))
    }

    pub fn default_station_prefix(self) -> &'static str {
        match self {
            Self::English => "St.",
            Self::Spanish => "E",
            Self::Portuguese => "E",
            Self::French => "St.",
            Self::German => "P",
            Self::Italian => "St.",
            Self::Turkish => "İst.",
        }
    }

    pub fn is_default_station_prefix(prefix: &str) -> bool {
        let trimmed = prefix.trim();
        ["St.", "E", "P", "İst.", ""]
            .into_iter()
            .any(|p| trimmed == p)
    }

    pub fn default_area_prefix(self) -> &'static str {
        match self {
            Self::English => "Area:",
            Self::Spanish => "Área:",
            Self::Portuguese => "Área:",
            Self::French => "Surface :",
            Self::German => "Fläche:",
            Self::Italian => "Area:",
            Self::Turkish => "Alan:",
        }
    }

    pub fn is_default_area_prefix(prefix: &str) -> bool {
        let trimmed = prefix.trim();
        [
            "Area:",
            "Área:",
            "Surface :",
            "Surface:",
            "Fläche:",
            "Alan:",
        ]
        .into_iter()
        .any(|p| trimmed.eq_ignore_ascii_case(p))
    }

    pub fn from_area_prefix_hint(prefix: &str) -> Self {
        let trimmed = prefix.trim();
        if trimmed.eq_ignore_ascii_case("Área:") {
            Self::Spanish
        } else if trimmed.eq_ignore_ascii_case("Surface :") || trimmed.eq_ignore_ascii_case("Surface:") {
            Self::French
        } else if trimmed.eq_ignore_ascii_case("Fläche:") {
            Self::German
        } else if trimmed.eq_ignore_ascii_case("Alan:") {
            Self::Turkish
        } else if trimmed.eq_ignore_ascii_case("Area:") {
            match Self::from_host_env() {
                Self::Italian => Self::Italian,
                _ => Self::English,
            }
        } else {
            Self::from_host_env()
        }
    }

    pub fn perimeter_prefix(self) -> &'static str {
        match self {
            Self::English => "Perimeter:",
            Self::Spanish => "Perímetro:",
            Self::Portuguese => "Perímetro:",
            Self::French => "Périmètre :",
            Self::German => "Umfang:",
            Self::Italian => "Perimetro:",
            Self::Turkish => "Çevre:",
        }
    }

    pub fn length_prefix(self) -> &'static str {
        match self {
            Self::English => "Length:",
            Self::Spanish => "Longitud:",
            Self::Portuguese => "Comprimento:",
            Self::French => "Longueur :",
            Self::German => "Länge:",
            Self::Italian => "Lunghezza:",
            Self::Turkish => "Uzunluk:",
        }
    }

    pub fn project_north_short(self) -> &'static str {
        match self {
            Self::English => "P.N.",
            Self::Spanish | Self::Portuguese | Self::French | Self::Italian => "N.P.",
            Self::German => "P.N.",
            Self::Turkish => "P.K.",
        }
    }

    pub fn true_north_short(self) -> &'static str {
        match self {
            Self::English => "T.N.",
            Self::Spanish | Self::Portuguese | Self::Italian => "N.R.",
            Self::French => "N.V.",
            Self::German => "R.N.",
            Self::Turkish => "G.K.",
        }
    }

    pub fn setback_area_label(self, formatted_area: &str) -> String {
        match self {
            Self::English => format!("Buildable area: {formatted_area} m²"),
            Self::Spanish => format!("Área edificable: {formatted_area} m²"),
            Self::Portuguese => format!("Área edificável: {formatted_area} m²"),
            Self::French => format!("Surface constructible : {formatted_area} m²"),
            Self::German => format!("Bebaubare Fläche: {formatted_area} m²"),
            Self::Italian => format!("Area edificabile: {formatted_area} m²"),
            Self::Turkish => format!("İnşaat alanı: {formatted_area} m²"),
        }
    }

    pub fn table_station_header(self) -> &'static str {
        match self {
            Self::English => "Station",
            Self::Spanish => "Estación",
            Self::Portuguese => "Estação",
            Self::French => "Station",
            Self::German => "Punkt",
            Self::Italian => "Stazione",
            Self::Turkish => "İstasyon",
        }
    }

    pub fn table_north_header(self) -> &'static str {
        match self {
            Self::English => "North (Y)",
            Self::Spanish => "Norte (Y)",
            Self::Portuguese => "Norte (Y)",
            Self::French => "Nord (Y)",
            Self::German => "Nord (Y)",
            Self::Italian => "Nord (Y)",
            Self::Turkish => "Kuzey (Y)",
        }
    }

    pub fn table_east_header(self) -> &'static str {
        match self {
            Self::English => "East (X)",
            Self::Spanish => "Este (X)",
            Self::Portuguese => "Este (X)",
            Self::French => "Est (X)",
            Self::German => "Ost (X)",
            Self::Italian => "Est (X)",
            Self::Turkish => "Doğu (X)",
        }
    }

    pub fn table_distance_header(self) -> &'static str {
        match self {
            Self::English => "Distance",
            Self::Spanish => "Distancia",
            Self::Portuguese => "Distância",
            Self::French => "Distance",
            Self::German => "Strecke",
            Self::Italian => "Distanza",
            Self::Turkish => "Mesafe",
        }
    }

    pub fn table_direction_header(self, angle_unit: AngleUnit) -> &'static str {
        match (self, angle_unit) {
            (Self::English, AngleUnit::DmsBearings) => "Bearing",
            (Self::English, AngleUnit::Gons) => "Azimuth (gon)",
            (Self::English, AngleUnit::AzimuthDeg) => "Azimuth (°)",
            (Self::Spanish, AngleUnit::DmsBearings) => "Rumbo",
            (Self::Spanish, AngleUnit::Gons) => "Azimut (gon)",
            (Self::Spanish, AngleUnit::AzimuthDeg) => "Azimut (°)",
            (Self::Portuguese, AngleUnit::DmsBearings) => "Rumo",
            (Self::Portuguese, AngleUnit::Gons) => "Azimute (gon)",
            (Self::Portuguese, AngleUnit::AzimuthDeg) => "Azimute (°)",
            (Self::French, AngleUnit::DmsBearings) => "Gisement",
            (Self::French, AngleUnit::Gons) => "Azimut (gon)",
            (Self::French, AngleUnit::AzimuthDeg) => "Azimut (°)",
            (Self::German, AngleUnit::DmsBearings) => "Richtung",
            (Self::German, AngleUnit::Gons) => "Azimut (gon)",
            (Self::German, AngleUnit::AzimuthDeg) => "Azimut (°)",
            (Self::Italian, AngleUnit::DmsBearings) => "Direzione",
            (Self::Italian, AngleUnit::Gons) => "Azimut (gon)",
            (Self::Italian, AngleUnit::AzimuthDeg) => "Azimut (°)",
            (Self::Turkish, AngleUnit::DmsBearings) => "Semt",
            (Self::Turkish, AngleUnit::Gons) => "Azimut (gon)",
            (Self::Turkish, AngleUnit::AzimuthDeg) => "Azimut (°)",
        }
    }

    pub fn table_curve_header(self) -> &'static str {
        match self {
            Self::English => "Curve (R / Δ / C)",
            Self::Spanish => "Curva (R / Δ / C)",
            Self::Portuguese => "Curva (R / Δ / C)",
            Self::French => "Courbe (R / Δ / C)",
            Self::German => "Bogen (R / Δ / C)",
            Self::Italian => "Curva (R / Δ / C)",
            Self::Turkish => "Kurb (R / Δ / C)",
        }
    }

    pub fn table_summary_closed(self, perim: &str, area_m2: &str, area_ha: &str) -> String {
        match self {
            Self::English => format!("Perimeter: {perim} m  |  Area: {area_m2} m² ({area_ha} ha)"),
            Self::Spanish => format!("Perímetro: {perim} m  |  Área: {area_m2} m² ({area_ha} ha)"),
            Self::Portuguese => format!("Perímetro: {perim} m  |  Área: {area_m2} m² ({area_ha} ha)"),
            Self::French => format!("Périmètre : {perim} m  |  Surface : {area_m2} m² ({area_ha} ha)"),
            Self::German => format!("Umfang: {perim} m  |  Fläche: {area_m2} m² ({area_ha} ha)"),
            Self::Italian => format!("Perimetro: {perim} m  |  Area: {area_m2} m² ({area_ha} ha)"),
            Self::Turkish => format!("Çevre: {perim} m  |  Alan: {area_m2} m² ({area_ha} ha)"),
        }
    }

    pub fn table_summary_open(self, perim: &str) -> String {
        match self {
            Self::English => format!("Perimeter: {perim} m  |  Open traverse"),
            Self::Spanish => format!("Perímetro: {perim} m  |  Poligonal abierta"),
            Self::Portuguese => format!("Perímetro: {perim} m  |  Poligonal aberta"),
            Self::French => format!("Périmètre : {perim} m  |  Polygonal ouvert"),
            Self::German => format!("Umfang: {perim} m  |  Offener Zug"),
            Self::Italian => format!("Perimetro: {perim} m  |  Poligonale aperta"),
            Self::Turkish => format!("Çevre: {perim} m  |  Açık poligon"),
        }
    }
}

/// Formats a vertex station marker like `E1`, `St.1`, `P1`, or `1` when prefix is empty.
pub fn format_station_label(prefix: &str, index_1_based: usize) -> String {
    let p = prefix.trim();
    if p.is_empty() {
        index_1_based.to_string()
    } else {
        format!("{p}{index_1_based}")
    }
}

/// Formats a segment station range like `E1-E2`, `St.1-St.2`, or `1-2` when prefix is empty.
pub fn format_segment_station(prefix: &str, start_1_based: usize, end_1_based: usize) -> String {
    let a = format_station_label(prefix, start_1_based);
    let b = format_station_label(prefix, end_1_based);
    if prefix.trim().ends_with('-') {
        format!("{a} / {b}")
    } else {
        format!("{a}-{b}")
    }
}

/// Formats a finite number with fixed decimals and optional thousands grouping (`,`).
pub fn format_grouped_number(value: f64, decimals: usize, use_grouping: bool) -> String {
    let raw = format!("{value:.decimals$}");
    if !use_grouping {
        return raw;
    }
    let (neg, rest) = if let Some(r) = raw.strip_prefix('-') {
        ("-", r)
    } else {
        ("", raw.as_str())
    };
    let (int_part, frac_part) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3 + 1);
    let len = int_part.len();
    for (idx, ch) in int_part.chars().enumerate() {
        if idx > 0 && (len - idx) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac_part {
        Some(f) => format!("{neg}{grouped}.{f}"),
        None => format!("{neg}{grouped}"),
    }
}

/// Formats parcel area in primary and optional secondary units.
pub fn format_multi_unit_area(
    area_m2: f64,
    decimals: usize,
    prefix: &str,
    primary: AreaUnit,
    primary_custom_symbol: Option<&str>,
    secondary: Option<AreaUnit>,
    use_grouping: bool,
    two_lines: bool,
) -> String {
    let primary_val = primary.convert_from_m2(area_m2);
    let primary_num = format_grouped_number(primary_val, decimals, use_grouping);
    let sym = primary_custom_symbol
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| primary.symbol());
    let primary_text = if sym.is_empty() {
        primary_num
    } else {
        format!("{primary_num} {sym}")
    };
    let prefix_trimmed = prefix.trim();
    let base = if prefix_trimmed.is_empty() {
        primary_text
    } else {
        format!("{prefix_trimmed} {primary_text}")
    };
    let Some(sec_unit) = secondary else {
        return base;
    };
    let sec_decimals = match sec_unit {
        AreaUnit::Hectares | AreaUnit::Acres => decimals.max(4),
        _ => decimals,
    };
    let sec_val = sec_unit.convert_from_m2(area_m2);
    let sec_num = format_grouped_number(sec_val, sec_decimals, use_grouping);
    if two_lines {
        format!("{base}\\P({sec_num} {})", sec_unit.symbol())
    } else {
        format!("{base} ({sec_num} {})", sec_unit.symbol())
    }
}

/// Visual symbol style for inserted CAD North arrows (`PL_NORTH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NorthStyle {
    #[default]
    Classic,
    CompassRose,
    Architectural,
}

impl NorthStyle {
    pub fn choice_index(self) -> usize {
        match self {
            Self::Classic => 0,
            Self::CompassRose => 1,
            Self::Architectural => 2,
        }
    }

    pub fn from_choice_index(index: usize) -> Self {
        match index {
            1 => Self::CompassRose,
            2 => Self::Architectural,
            _ => Self::Classic,
        }
    }

    pub fn dialog_options() -> Vec<String> {
        vec![
            "Classic / Survey Arrow".to_string(),
            "Compass Rose (4-Point)".to_string(),
            "Architectural / Minimalist".to_string(),
        ]
    }

    pub fn block_name(self) -> &'static str {
        match self {
            Self::Classic => "OCS_NORTH_ARROW",
            Self::CompassRose => "OCS_NORTH_COMPASS",
            Self::Architectural => "OCS_NORTH_ARCH",
        }
    }

    pub fn label_name(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::CompassRose => "Compass Rose",
            Self::Architectural => "Architectural",
        }
    }
}

/// Formats a perimeter / linear length line such as `"Perímetro: 574.73 ml"`.
pub fn format_perimeter_line(
    perimeter_m: f64,
    decimals: usize,
    prefix: &str,
    unit_suffix: &str,
    use_grouping: bool,
) -> String {
    let num = format_grouped_number(perimeter_m, decimals, use_grouping);
    let unit = unit_suffix.trim();
    let val = if unit.is_empty() {
        num
    } else {
        format!("{num} {unit}")
    };
    let p = prefix.trim();
    if p.is_empty() {
        val
    } else {
        format!("{p} {val}")
    }
}

/// Converts a planar vector `(dx, dy)` (`+Y` = North `0°`, `+X` = East `90°`) to azimuth in degrees `[0, 360)`.
pub fn azimuth_deg_from_delta(dx: f64, dy: f64) -> f64 {
    let az_rad = dx.atan2(dy).rem_euclid(std::f64::consts::TAU);
    az_rad.to_degrees()
}

/// Formats a planar vector `(dx, dy)` as a full-circle clockwise azimuth in degrees DMS (`0°–360°`).
pub fn format_azimuth_deg(dx: f64, dy: f64, format: BearingFormat) -> String {
    let deg_f = azimuth_deg_from_delta(dx, dy);
    let total_sec = (deg_f * 3600.0).round() as u64 % (360 * 3600);
    let deg = total_sec / 3600;
    let min = (total_sec % 3600) / 60;
    let sec = total_sec % 60;
    match format {
        BearingFormat::Spaced => format!("{deg}° {min:02}' {sec:02}\""),
        BearingFormat::Compact => format!("{deg}°{min:02}'{sec:02}\""),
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
        AngleUnit::AzimuthDeg => format_azimuth_deg(dx, dy, format),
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

fn is_azimuth_deg_header(col1: &str) -> bool {
    matches!(
        col1,
        "azimuth (deg)"
            | "azimuth_deg"
            | "azimut (deg)"
            | "acimut (deg)"
            | "azimuth deg"
            | "deg"
            | "degrees"
    )
}

/// Detects the [`AngleUnit`] declared by a CSV header.
pub fn csv_angle_unit(contents: &str) -> AngleUnit {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(contents.as_bytes());
    let Ok(headers) = reader.headers() else {
        return AngleUnit::DmsBearings;
    };
    let col0 = headers
        .get(0)
        .unwrap_or("")
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase();
    let col1 = headers.get(1).unwrap_or("").trim().to_ascii_lowercase();
    if col0 == "distance" && is_azimuth_deg_header(&col1) {
        AngleUnit::AzimuthDeg
    } else if col0 == "distance" && is_gons_header(&col1) {
        AngleUnit::Gons
    } else {
        AngleUnit::DmsBearings
    }
}

/// Returns `true` when the CSV header uses full-circle GONS azimuth (`Distance,Gons,...`).
#[cfg(test)]
pub fn csv_uses_gons(contents: &str) -> bool {
    csv_angle_unit(contents) == AngleUnit::Gons
}

fn parse_csv_rows(contents: &str) -> Result<(AngleUnit, Vec<Row>), String> {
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
    let unit = if col0 == "distance" && is_azimuth_deg_header(&col1) {
        AngleUnit::AzimuthDeg
    } else if col0 == "distance" && is_gons_header(&col1) {
        AngleUnit::Gons
    } else {
        AngleUnit::DmsBearings
    };
    let compact_5col = matches!(unit, AngleUnit::Gons | AngleUnit::AzimuthDeg);

    if compact_5col {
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
        let (type_col, radius_col, lr_col) = if compact_5col {
            (2usize, 3usize, 4usize)
        } else {
            (4usize, 5usize, 6usize)
        };
        let kind_primary = field(type_col).to_uppercase();
        let kind_close_alt = if compact_5col {
            field(4).to_uppercase()
        } else {
            String::new()
        };
        if kind_primary == "CLOSE"
            || kind_primary == "CERRAR"
            || (compact_5col && (kind_close_alt == "CLOSE" || kind_close_alt == "CERRAR"))
        {
            rows.push(Row::Close);
            continue;
        }
        let kind = kind_primary;
        if kind != "LINE"
            && kind != "LINEA"
            && kind != "LÍNEA"
            && kind != "ARC"
            && kind != "ARCO"
            && !kind.is_empty()
        {
            return Err(format!(
                "Row {}: unknown type '{}'.",
                index + 2,
                field(type_col)
            ));
        }

        let distance = parse_positive(field(0), "distance", index + 2)?;
        let (dx, dy) = match unit {
            AngleUnit::Gons => {
                let gons =
                    parse_gon(field(1)).map_err(|msg| format!("Row {}: {msg}", index + 2))?;
                let radians = gons * (std::f64::consts::TAU / 400.0);
                (distance * radians.sin(), distance * radians.cos())
            }
            AngleUnit::AzimuthDeg => {
                let deg = parse_azimuth_deg(field(1))
                    .map_err(|msg| format!("Row {}: {msg}", index + 2))?;
                let radians = deg.to_radians();
                (distance * radians.sin(), distance * radians.cos())
            }
            AngleUnit::DmsBearings => {
                if field(1).is_empty() && field(3).is_empty() && looks_like_gons_value(field(2)) {
                    let gons =
                        parse_gon(field(2)).map_err(|msg| format!("Row {}: {msg}", index + 2))?;
                    let radians = gons * (std::f64::consts::TAU / 400.0);
                    (distance * radians.sin(), distance * radians.cos())
                } else {
                    let degrees = parse_bearing(field(2))
                        .map_err(|msg| format!("Row {}: {msg}", index + 2))?;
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
                }
            }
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
    Ok((unit, rows))
}

pub fn from_csv(contents: &str) -> Result<Boundary, String> {
    let (_unit, rows) = parse_csv_rows(contents)?;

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

/// Parses a full-circle clockwise azimuth in degrees (`0°–360°`, DMS or decimal).
pub fn parse_azimuth_deg(value: &str) -> Result<f64, String> {
    let cleaned: String = value
        .chars()
        .map(|c| match c {
            '°' | 'º' | '\'' | '"' | ':' | '′' | '″' => ' ',
            other => other,
        })
        .collect();
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err("Invalid azimuth; use DMS or decimal degrees (0–360).".to_string());
    }
    let mut values = Vec::with_capacity(parts.len());
    for part in parts {
        let number: f64 = part
            .parse()
            .map_err(|_| "Azimuth must contain numeric degrees, minutes, and seconds.")?;
        if !number.is_finite() {
            return Err("Azimuth must be finite.".to_string());
        }
        values.push(number);
    }
    let degrees = values[0];
    let minutes = *values.get(1).unwrap_or(&0.0);
    let seconds = *values.get(2).unwrap_or(&0.0);
    if !(0.0..60.0).contains(&minutes) || !(0.0..60.0).contains(&seconds) || degrees < 0.0 {
        return Err("Minutes and seconds must be between 0 and 60.".to_string());
    }
    let az = degrees + minutes / 60.0 + seconds / 3600.0;
    if az > 360.0 + 1.0e-10 {
        return Err("Azimuth in degrees must be between 0 and 360.".to_string());
    }
    Ok(az.min(360.0))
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

#[derive(Debug, Clone)]
pub struct ClosureReport {
    pub segment_count: usize,
    pub perimeter: f64,
    pub dx_error: f64,
    pub dy_error: f64,
    pub closure_gap: f64,
    pub relative_precision: Option<f64>,
    pub area: Option<f64>,
    pub closed: bool,
}

impl ClosureReport {
    pub fn precision_text(&self) -> String {
        match self.relative_precision {
            Some(ratio) if ratio.is_finite() => format!("1:{:.0}", ratio.round()),
            _ => "Closed".to_string(),
        }
    }
}

pub fn boundary_perimeter(boundary: &Boundary) -> f64 {
    let n = boundary.vertices.len();
    if n < 2 {
        return 0.0;
    }
    let segs = if boundary.closed { n } else { n - 1 };
    let mut total = 0.0;
    for i in 0..segs {
        let a = &boundary.vertices[i];
        let b = &boundary.vertices[(i + 1) % n];
        let chord = (b.x - a.x).hypot(b.y - a.y);
        if a.bulge.abs() > 1.0e-12 && chord > 1.0e-12 {
            let theta = 4.0 * a.bulge.abs().atan();
            let sin_half = (theta / 2.0).sin().abs();
            if sin_half > 1.0e-12 {
                total += (chord / (2.0 * sin_half)) * theta;
            } else {
                total += chord;
            }
        } else {
            total += chord;
        }
    }
    total
}

/// Computes closure metrics for an already-constructed [`Boundary`].
pub fn closure_report_from_boundary(boundary: &Boundary) -> ClosureReport {
    let perimeter = boundary_perimeter(boundary);
    let n = boundary.vertices.len();
    let segment_count = if n < 2 {
        0
    } else if boundary.closed {
        n
    } else {
        n - 1
    };
    let (dx_error, dy_error) = if boundary.closed || n < 2 {
        (0.0, 0.0)
    } else {
        let last = boundary.vertices.last().unwrap();
        (last.x, last.y)
    };
    let gap = if boundary.closed {
        boundary.closure_gap
    } else {
        dx_error.hypot(dy_error)
    };
    let relative_precision = if gap > 1.0e-6 * perimeter.max(1.0) && perimeter > 1.0e-9 {
        Some(perimeter / gap)
    } else {
        None
    };
    ClosureReport {
        segment_count,
        perimeter,
        dx_error,
        dy_error,
        closure_gap: gap,
        relative_precision,
        area: boundary.area,
        closed: boundary.closed,
    }
}

/// Computes traverse closure metrics directly from raw surveyed CSV rows (before any `Close` leg).
pub fn closure_report_from_csv(csv: &str) -> Result<ClosureReport, String> {
    let (_unit, rows) = parse_csv_rows(csv)?;
    let boundary = from_csv(csv)?;
    let mut dx_sum = 0.0;
    let mut dy_sum = 0.0;
    let mut surveyed_len = 0.0;
    let mut surveyed_count = 0usize;
    for row in &rows {
        if let Row::Segment {
            distance,
            dx,
            dy,
            bulge,
        } = row
        {
            dx_sum += *dx;
            dy_sum += *dy;
            surveyed_count += 1;
            if bulge.abs() > 1.0e-12 {
                let theta = 4.0 * bulge.abs().atan();
                let sin_half = (theta / 2.0).sin().abs();
                if sin_half > 1.0e-12 {
                    surveyed_len += (*distance / (2.0 * sin_half)) * theta;
                } else {
                    surveyed_len += *distance;
                }
            } else {
                surveyed_len += *distance;
            }
        }
    }
    let gap = dx_sum.hypot(dy_sum);
    let perimeter = if boundary.closed {
        boundary_perimeter(&boundary)
    } else {
        surveyed_len
    };
    let relative_precision = if gap > 1.0e-6 * surveyed_len.max(1.0) && surveyed_len > 1.0e-9 {
        Some(surveyed_len / gap)
    } else {
        None
    };
    Ok(ClosureReport {
        segment_count: if boundary.closed {
            boundary.vertices.len()
        } else {
            surveyed_count
        },
        perimeter,
        dx_error: dx_sum,
        dy_error: dy_sum,
        closure_gap: gap,
        relative_precision,
        area: boundary.area,
        closed: boundary.closed,
    })
}

/// Formats a human-readable technical traverse & closure report for display or `.txt` export.
pub fn format_technical_report(
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
    unit: AngleUnit,
    report: &ClosureReport,
    language: OutputLanguage,
    station_prefix: &str,
) -> String {
    let (
        banner,
        lbl_status,
        val_closed,
        val_open,
        lbl_unit,
        lbl_verts,
        lbl_segs,
        lbl_perim,
        lbl_area,
        val_na,
        lbl_err,
        lbl_gap,
        lbl_prec,
        col_seg,
        col_dist,
        col_dir,
        col_type,
        col_rad,
    ) = match language {
        OutputLanguage::English => (
            "=== PROPERTY LINE SURVEY & CLOSURE REPORT ===",
            "Status",
            "Closed",
            "Open",
            "Angle Unit",
            "Vertices",
            "Segments",
            "Perimeter",
            "Area",
            "N/A (open traverse)",
            "Closure Error",
            "Linear Gap",
            "Relative Precision",
            "Station",
            "Distance",
            "Direction",
            "Type",
            "Radius",
        ),
        OutputLanguage::Spanish => (
            "=== REPORTE TOPOGRÁFICO DE LINDEROS Y CIERRE ===",
            "Estado",
            "Cerrado",
            "Abierto",
            "Unidad angular",
            "Vértices",
            "Tramos",
            "Perímetro",
            "Área",
            "N/D (poligonal abierta)",
            "Error de cierre",
            "Brecha lineal",
            "Precisión relativa",
            "Estación",
            "Distancia",
            "Dirección",
            "Tipo",
            "Radio",
        ),
        OutputLanguage::Portuguese => (
            "=== RELATÓRIO TOPOGRÁFICO DE DIVISAS E FECHAMENTO ===",
            "Estado",
            "Fechado",
            "Aberto",
            "Unidade angular",
            "Vértices",
            "Segmentos",
            "Perímetro",
            "Área",
            "N/D (poligonal aberta)",
            "Erro de fechamento",
            "Erro linear",
            "Precisão relativa",
            "Estação",
            "Distância",
            "Direção",
            "Tipo",
            "Raio",
        ),
        OutputLanguage::French => (
            "=== RAPPORT TOPOGRAPHIQUE DE LIMITES ET FERMETURE ===",
            "Statut",
            "Fermé",
            "Ouvert",
            "Unité angulaire",
            "Sommets",
            "Segments",
            "Périmètre",
            "Surface",
            "N/D (polygonal ouvert)",
            "Erreur de fermeture",
            "Écart linéaire",
            "Précision relative",
            "Station",
            "Distance",
            "Direction",
            "Type",
            "Rayon",
        ),
        OutputLanguage::German => (
            "=== GRENZVERMESSUNGS- UND ABSCHLUSSBERICHT ===",
            "Status",
            "Geschlossen",
            "Offen",
            "Winkeleinheit",
            "Punkte",
            "Abschnitte",
            "Umfang",
            "Fläche",
            "N/V (offener Zug)",
            "Abschlussfehler",
            "Lineare Abweichung",
            "Relative Genauigkeit",
            "Punkt",
            "Strecke",
            "Richtung",
            "Typ",
            "Radius",
        ),
        OutputLanguage::Italian => (
            "=== RELAZIONE TOPOGRAFICA CONFINI E CHIUSURA ===",
            "Stato",
            "Chiuso",
            "Aperto",
            "Unità angolare",
            "Vertici",
            "Tratti",
            "Perimetro",
            "Area",
            "N/D (poligonale aperta)",
            "Errore di chiusura",
            "Scarto lineare",
            "Precisione relativa",
            "Stazione",
            "Distanza",
            "Direzione",
            "Tipo",
            "Raggio",
        ),
        OutputLanguage::Turkish => (
            "=== PARSEL SINIRI ÖLÇÜM VE KAPANMA RAPORU ===",
            "Durum",
            "Kapalı",
            "Açık",
            "Açı Birimi",
            "Köşe",
            "Kenar",
            "Çevre",
            "Alan",
            "Yok (açık poligon)",
            "Kapanma Hatası",
            "Doğrusal Fark",
            "Bağıl Hassasiyet",
            "İstasyon",
            "Mesafe",
            "Yön",
            "Tür",
            "Yarıçap",
        ),
    };

    let mut out = String::new();
    out.push_str(banner);
    out.push('\n');
    out.push_str(&format!(
        "{lbl_status}: {}\n",
        if report.closed { val_closed } else { val_open }
    ));
    out.push_str(&format!("{lbl_unit}: {}\n", unit.display_name()));
    out.push_str(&format!(
        "{lbl_verts}: {} | {lbl_segs}: {}\n",
        points.len(),
        report.segment_count
    ));
    out.push_str(&format!("{lbl_perim}: {:.4} m\n", report.perimeter));
    if let Some(area) = report.area {
        out.push_str(&format!(
            "{lbl_area}: {} m² | {} ha | {} tareas | {} ft²\n",
            format_grouped_number(area, 2, true),
            format_grouped_number(AreaUnit::Hectares.convert_from_m2(area), 4, true),
            format_grouped_number(AreaUnit::Tareas.convert_from_m2(area), 4, true),
            format_grouped_number(AreaUnit::SquareFeet.convert_from_m2(area), 2, true),
        ));
    } else {
        out.push_str(&format!("{lbl_area}: {val_na}\n"));
    }
    out.push_str(&format!(
        "{lbl_err}: dX = {:+.4}, dY = {:+.4}, {lbl_gap} = {:.4}\n",
        report.dx_error, report.dy_error, report.closure_gap
    ));
    let prec = if report.relative_precision.is_none() {
        val_closed.to_string()
    } else {
        report.precision_text()
    };
    out.push_str(&format!("{lbl_prec}: {prec}\n\n"));

    out.push_str(&format!(
        "{col_seg:<11} | {col_dist:<11} | {col_dir:<23} | {col_type:<4} | {col_rad}\n"
    ));
    out.push_str("------------+-------------+-------------------------+------+----------\n");
    let count = points.len();
    let seg_count = if count < 2 {
        0
    } else if closed {
        count
    } else {
        count - 1
    };
    for i in 0..seg_count {
        let next = (i + 1) % count;
        let dx = points[next][0] - points[i][0];
        let dy = points[next][1] - points[i][1];
        let chord = dx.hypot(dy);
        if chord <= 1.0e-9 {
            continue;
        }
        let bulge = bulges.get(i).copied().unwrap_or(0.0);
        let (dist, kind, radius_str) = if bulge.abs() > 1.0e-12 {
            let theta = 4.0 * bulge.abs().atan();
            let sin_half = (theta / 2.0).sin().abs();
            if sin_half > 1.0e-12 {
                let r = chord / (2.0 * sin_half);
                (r * theta, "Arc ", format!("{r:.3}"))
            } else {
                (chord, "Line", "-".to_string())
            }
        } else {
            (chord, "Line", "-".to_string())
        };
        let st_end = if closed && next == 0 { 1 } else { next + 1 };
        let station = format_segment_station(station_prefix, i + 1, st_end);
        let dir = format_direction(dx, dy, unit, BearingFormat::Spaced);
        out.push_str(&format!(
            "{station:<11} | {dist:>11.3} | {dir:<23} | {kind} | {radius_str}\n"
        ));
    }
    out
}

/// Applies the Bowditch (Compass Rule) closure adjustment to a surveyed CSV traverse.
///
/// Distributes linear misclosure `(dx_error, dy_error)` proportionally to each leg's length,
/// keeping all arc bulges valid and returning the adjusted CSV in the same [`AngleUnit`].
pub fn bowditch_adjust_csv(csv: &str) -> Result<(String, Boundary, ClosureReport), String> {
    let (unit, rows) = parse_csv_rows(csv)?;
    let has_close = rows.iter().any(|r| matches!(r, Row::Close));
    if has_close {
        return Err(
            "Bowditch adjustment requires all surveyed sides around the loop (uncheck 'Add a final segment to close' first)."
                .to_string(),
        );
    }
    let segs: Vec<(f64, f64, f64, f64)> = rows
        .iter()
        .filter_map(|r| match *r {
            Row::Segment {
                distance,
                dx,
                dy,
                bulge,
            } => Some((distance, dx, dy, bulge)),
            Row::Close => None,
        })
        .collect();
    if segs.len() < 3 {
        return Err("Bowditch adjustment requires at least 3 surveyed segments.".to_string());
    }
    let total_len: f64 = segs.iter().map(|s| s.0).sum();
    if total_len <= 1.0e-9 {
        return Err("Traverse length must be positive.".to_string());
    }
    let ex: f64 = segs.iter().map(|s| s.1).sum();
    let ey: f64 = segs.iter().map(|s| s.2).sum();
    let initial_gap = ex.hypot(ey);
    if initial_gap <= 1.0e-9 {
        return Err("The traverse is already closed (zero misclosure gap).".to_string());
    }
    let before = ClosureReport {
        segment_count: segs.len(),
        perimeter: total_len,
        dx_error: ex,
        dy_error: ey,
        closure_gap: initial_gap,
        relative_precision: Some(total_len / initial_gap),
        area: None,
        closed: false,
    };

    let mut out_csv = String::from(match unit {
        AngleUnit::DmsBearings => "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n",
        AngleUnit::Gons => "Distance,Gons,Type,Radius,L/R\n",
        AngleUnit::AzimuthDeg => "Distance,Azimuth (deg),Type,Radius,L/R\n",
    });

    for (distance, dx, dy, bulge) in segs {
        let weight = distance / total_len;
        let adj_dx = dx - ex * weight;
        let adj_dy = dy - ey * weight;
        let adj_chord = adj_dx.hypot(adj_dy);
        if adj_chord <= 1.0e-7 {
            return Err("Closure error is too large: an adjusted segment collapsed to zero.".to_string());
        }
        let (kind, radius_str, side) = if bulge.abs() > 1.0e-12 {
            let theta = 4.0 * bulge.abs().atan();
            let sin_half = (theta / 2.0).sin().abs();
            let radius = adj_chord / (2.0 * sin_half);
            ("Arc", format!("{radius:.12}"), if bulge > 0.0 { "R" } else { "L" })
        } else {
            ("Line", String::new(), "R")
        };
        match unit {
            AngleUnit::DmsBearings => {
                let angle = adj_dx.abs().atan2(adj_dy.abs()).to_degrees();
                let hundredths = (angle * 360_000.0).round() as u64;
                let degrees = hundredths / 360_000;
                let minutes = (hundredths % 360_000) / 6_000;
                let seconds = (hundredths % 6_000) as f64 / 100.0;
                let ns = if adj_dy < 0.0 { "S" } else { "N" };
                let ew = if adj_dx < 0.0 { "W" } else { "E" };
                out_csv.push_str(&format!(
                    "{adj_chord:.12},{ns},{degrees}° {minutes:02}' {seconds:05.2}\",{ew},{kind},{radius_str},{side}\n"
                ));
            }
            AngleUnit::Gons => {
                let gons = azimuth_gons_from_delta(adj_dx, adj_dy);
                let ten_thousandths = (gons * 10_000.0).round() as u64 % 4_000_000;
                let whole = ten_thousandths / 10_000;
                let frac = ten_thousandths % 10_000;
                out_csv.push_str(&format!(
                    "{adj_chord:.12},{whole}.{frac:04},{kind},{radius_str},{side}\n"
                ));
            }
            AngleUnit::AzimuthDeg => {
                let deg_f = azimuth_deg_from_delta(adj_dx, adj_dy);
                let hundredths = (deg_f * 360_000.0).round() as u64 % (360 * 360_000);
                let degrees = hundredths / 360_000;
                let minutes = (hundredths % 360_000) / 6_000;
                let seconds = (hundredths % 6_000) as f64 / 100.0;
                out_csv.push_str(&format!(
                    "{adj_chord:.12},{degrees}° {minutes:02}' {seconds:05.2}\",{kind},{radius_str},{side}\n"
                ));
            }
        }
    }

    let boundary = from_csv(&out_csv)?;
    Ok((out_csv, boundary, before))
}

/// Reverses polyline vertex order (CW ↔ CCW) while preserving exact arc geometry and bulges.
/// For closed polylines, Station 1 (`points[0]`) stays at index 0.
pub fn reverse_polyline(
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
) -> (Vec<[f64; 3]>, Vec<f64>) {
    let n = points.len();
    if n < 2 {
        return (points.to_vec(), bulges.to_vec());
    }
    let get_b = |idx: usize| bulges.get(idx).copied().unwrap_or(0.0);
    if closed {
        let mut new_pts = Vec::with_capacity(n);
        let mut new_bulges = Vec::with_capacity(n);
        new_pts.push(points[0]);
        new_bulges.push(-get_b(n - 1));
        for j in 1..n {
            let src = n - j;
            new_pts.push(points[src]);
            new_bulges.push(-get_b(src - 1));
        }
        (new_pts, new_bulges)
    } else {
        let mut new_pts = Vec::with_capacity(n);
        let mut new_bulges = Vec::with_capacity(n);
        for j in 0..n {
            let src = n - 1 - j;
            new_pts.push(points[src]);
            if src > 0 {
                new_bulges.push(-get_b(src - 1));
            } else {
                new_bulges.push(0.0);
            }
        }
        (new_pts, new_bulges)
    }
}

/// Rotates a closed polyline so that `start_index` becomes vertex 0 (Station 1).
pub fn rotate_start_vertex(
    points: &[[f64; 3]],
    bulges: &[f64],
    start_index: usize,
) -> (Vec<[f64; 3]>, Vec<f64>) {
    let n = points.len();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    let k = start_index % n;
    let mut new_pts = points.to_vec();
    let mut new_bulges: Vec<f64> = (0..n)
        .map(|i| bulges.get(i).copied().unwrap_or(0.0))
        .collect();
    new_pts.rotate_left(k);
    new_bulges.rotate_left(k);
    (new_pts, new_bulges)
}

#[derive(Clone, Copy)]
enum OffsetPrimitive {
    Line {
        p: [f64; 2],
        dir: [f64; 2],
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        ccw: bool,
    },
}

fn closest_point_choice(candidates: &[[f64; 2]], reference: [f64; 2]) -> [f64; 2] {
    candidates
        .iter()
        .copied()
        .min_by(|a, b| {
            let da = (a[0] - reference[0]).hypot(a[1] - reference[1]);
            let db = (b[0] - reference[0]).hypot(b[1] - reference[1]);
            da.total_cmp(&db)
        })
        .unwrap_or(reference)
}

fn intersect_line_circle(
    p: [f64; 2],
    dir: [f64; 2],
    center: [f64; 2],
    radius: f64,
    reference: [f64; 2],
) -> Result<[f64; 2], String> {
    let fx = p[0] - center[0];
    let fy = p[1] - center[1];
    let b = fx * dir[0] + fy * dir[1];
    let c = fx * fx + fy * fy - radius * radius;
    let disc = b * b - c;
    if disc < -1.0e-5 * radius.max(1.0) {
        return Err("Setback distance is too large: offset line and curve do not intersect.".to_string());
    }
    let root = disc.max(0.0).sqrt();
    let t1 = -b - root;
    let t2 = -b + root;
    let c1 = [p[0] + t1 * dir[0], p[1] + t1 * dir[1]];
    let c2 = [p[0] + t2 * dir[0], p[1] + t2 * dir[1]];
    Ok(closest_point_choice(&[c1, c2], reference))
}

fn intersect_primitives(
    prev: OffsetPrimitive,
    next: OffsetPrimitive,
    reference: [f64; 2],
) -> Result<[f64; 2], String> {
    match (prev, next) {
        (
            OffsetPrimitive::Line { p: p1, dir: d1 },
            OffsetPrimitive::Line { p: p2, dir: d2 },
        ) => {
            let det = d1[0] * d2[1] - d1[1] * d2[0];
            if det.abs() <= 1.0e-9 {
                // Nearly collinear adjacent edges: average projection of reference onto both lines.
                let t1 = (reference[0] - p1[0]) * d1[0] + (reference[1] - p1[1]) * d1[1];
                let t2 = (reference[0] - p2[0]) * d2[0] + (reference[1] - p2[1]) * d2[1];
                let q1 = [p1[0] + t1 * d1[0], p1[1] + t1 * d1[1]];
                let q2 = [p2[0] + t2 * d2[0], p2[1] + t2 * d2[1]];
                Ok([(q1[0] + q2[0]) * 0.5, (q1[1] + q2[1]) * 0.5])
            } else {
                let rx = p2[0] - p1[0];
                let ry = p2[1] - p1[1];
                let t = (rx * d2[1] - ry * d2[0]) / det;
                Ok([p1[0] + t * d1[0], p1[1] + t * d1[1]])
            }
        }
        (
            OffsetPrimitive::Line { p, dir },
            OffsetPrimitive::Arc { center, radius, .. },
        )
        | (
            OffsetPrimitive::Arc { center, radius, .. },
            OffsetPrimitive::Line { p, dir },
        ) => intersect_line_circle(p, dir, center, radius, reference),
        (
            OffsetPrimitive::Arc {
                center: c1,
                radius: r1,
                ..
            },
            OffsetPrimitive::Arc {
                center: c2,
                radius: r2,
                ..
            },
        ) => {
            let dx = c2[0] - c1[0];
            let dy = c2[1] - c1[1];
            let d = dx.hypot(dy);
            if d <= 1.0e-9 || d > r1 + r2 + 1.0e-5 || d < (r1 - r2).abs() - 1.0e-5 {
                return Err("Setback distance is too large: adjacent offset arcs do not intersect.".to_string());
            }
            let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let h_sq = (r1 * r1 - a * a).max(0.0);
            let h = h_sq.sqrt();
            let xm = c1[0] + a * dx / d;
            let ym = c1[1] + a * dy / d;
            let rx = -dy * (h / d);
            let ry = dx * (h / d);
            Ok(closest_point_choice(
                &[[xm + rx, ym + ry], [xm - rx, ym - ry]],
                reference,
            ))
        }
    }
}

/// Computes an inward setback (retranqueo) polygon for a closed property line,
/// supporting both uniform and per-segment setback distances (lines and arcs).
/// Returns `(offset_points, offset_bulges, buildable_area_m2)`.
pub fn compute_setback_polygon(
    points: &[[f64; 3]],
    bulges: &[f64],
    setbacks: &[f64],
) -> Result<(Vec<[f64; 3]>, Vec<f64>, f64), String> {
    let n = points.len();
    if n < 3 {
        return Err("A closed property line with at least 3 vertices is required for setbacks.".to_string());
    }
    let orig_verts: Vec<Vertex> = points
        .iter()
        .enumerate()
        .map(|(i, p)| Vertex {
            x: p[0],
            y: p[1],
            bulge: bulges.get(i).copied().unwrap_or(0.0),
        })
        .collect();
    let orig_signed = signed_area(&orig_verts);
    let orig_area = orig_signed.abs();
    if !orig_area.is_finite() || orig_area <= 1.0e-9 {
        return Err("The selected property line encloses zero area.".to_string());
    }
    let ccw = orig_signed >= 0.0;
    let z = points[0][2];

    let mut primitives = Vec::with_capacity(n);
    let mut orig_dirs = Vec::with_capacity(n);
    let mut any_positive = false;

    for i in 0..n {
        let s = setbacks.get(i).copied().unwrap_or(0.0);
        if !s.is_finite() || s < 0.0 {
            return Err(format!("Segment {}: setback must be zero or positive.", i + 1));
        }
        if s > 1.0e-9 {
            any_positive = true;
        }
        let a = points[i];
        let b = points[(i + 1) % n];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let chord = dx.hypot(dy);
        if chord <= 1.0e-9 {
            return Err("Polyline contains a zero-length segment.".to_string());
        }
        let ux = dx / chord;
        let uy = dy / chord;
        orig_dirs.push([ux, uy]);
        let bulge = bulges.get(i).copied().unwrap_or(0.0);
        if bulge.abs() > 1.0e-12 {
            let offset = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
            let cx = (a[0] + b[0]) * 0.5 + (-uy) * offset;
            let cy = (a[1] + b[1]) * 0.5 + ux * offset;
            let r = (a[0] - cx).hypot(a[1] - cy);
            let arc_ccw = bulge > 0.0;
            // Arc bulges outward from the polygon when its sense matches polygon winding.
            let outward_bulge = arc_ccw == ccw;
            let new_r = if outward_bulge { r - s } else { r + s };
            if new_r <= 1.0e-6 {
                return Err(format!(
                    "Segment {}: setback ({s:.2}) exceeds arc radius ({r:.2}).",
                    i + 1
                ));
            }
            primitives.push(OffsetPrimitive::Arc {
                center: [cx, cy],
                radius: new_r,
                ccw: arc_ccw,
            });
        } else {
            // Inward normal: left of directed edge for CCW, right of directed edge for CW.
            let (nx, ny) = if ccw { (-uy, ux) } else { (uy, -ux) };
            primitives.push(OffsetPrimitive::Line {
                p: [a[0] + nx * s, a[1] + ny * s],
                dir: [ux, uy],
            });
        }
    }

    let mut new_pts_2d = Vec::with_capacity(n);
    for i in 0..n {
        let prev_idx = (i + n - 1) % n;
        let ref_pt = [points[i][0], points[i][1]];
        let corner = intersect_primitives(primitives[prev_idx], primitives[i], ref_pt)?;
        if !corner[0].is_finite() || !corner[1].is_finite() {
            return Err("Setback geometry became non-finite.".to_string());
        }
        new_pts_2d.push(corner);
    }

    let mut new_bulges = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = new_pts_2d[i];
        let p1 = new_pts_2d[(i + 1) % n];
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let seg_len = dx.hypot(dy);
        if seg_len <= 1.0e-6 {
            return Err(format!(
                "Setback distance is too large (segment {}-{} collapsed).",
                i + 1,
                if i + 1 == n { 1 } else { i + 2 }
            ));
        }
        match primitives[i] {
            OffsetPrimitive::Line { .. } => {
                // Reject inverted (flipped) straight edges caused by excessive setback.
                let dot = dx * orig_dirs[i][0] + dy * orig_dirs[i][1];
                if dot <= 1.0e-6 {
                    return Err(format!(
                        "Setback distance is too large (segment {}-{} inverted).",
                        i + 1,
                        if i + 1 == n { 1 } else { i + 2 }
                    ));
                }
                new_bulges.push(0.0);
            }
            OffsetPrimitive::Arc { center, ccw: arc_ccw, .. } => {
                let a0 = (p0[1] - center[1]).atan2(p0[0] - center[0]);
                let a1 = (p1[1] - center[1]).atan2(p1[0] - center[0]);
                let delta = if arc_ccw {
                    (a1 - a0).rem_euclid(std::f64::consts::TAU)
                } else {
                    (a0 - a1).rem_euclid(std::f64::consts::TAU)
                };
                if delta <= 1.0e-6 || delta >= std::f64::consts::PI - 1.0e-4 {
                    return Err(format!(
                        "Setback distance is too large for curved segment {}.",
                        i + 1
                    ));
                }
                let sign = if arc_ccw { 1.0 } else { -1.0 };
                new_bulges.push(sign * (delta / 4.0).tan());
            }
        }
    }

    let new_verts: Vec<Vertex> = new_pts_2d
        .iter()
        .enumerate()
        .map(|(i, p)| Vertex {
            x: p[0],
            y: p[1],
            bulge: new_bulges[i],
        })
        .collect();
    let new_signed = signed_area(&new_verts);
    let new_area = new_signed.abs();
    if new_signed * orig_signed <= 0.0 || new_area <= 1.0e-6 {
        return Err("Setback distance leaves no valid buildable area.".to_string());
    }
    if any_positive && new_area >= orig_area {
        return Err("Setback produced a non-shrinking or self-intersecting polygon.".to_string());
    }
    let out_pts: Vec<[f64; 3]> = new_pts_2d.into_iter().map(|p| [p[0], p[1], z]).collect();
    Ok((out_pts, new_bulges, new_area))
}

/// Samples a planar polyline (with optional arc bulges) into a dense 2D point ring.
pub fn sample_polygon_ring(
    points: &[[f64; 3]],
    bulges: &[f64],
    closed: bool,
    arc_steps: usize,
) -> Vec<[f64; 2]> {
    let n = points.len();
    if n == 0 {
        return Vec::new();
    }
    let seg_count = if closed { n } else { n.saturating_sub(1) };
    let steps = arc_steps.max(4);
    let mut ring = Vec::with_capacity(n * 2);
    for i in 0..seg_count {
        let a = points[i];
        let b = points[(i + 1) % n];
        ring.push([a[0], a[1]]);
        let bulge = bulges.get(i).copied().unwrap_or(0.0);
        if bulge.abs() > 1.0e-12 {
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let chord = dx.hypot(dy);
            if chord > 1.0e-9 {
                let theta = 4.0 * bulge.atan();
                let offset = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
                let cx = (a[0] + b[0]) * 0.5 + (-dy / chord) * offset;
                let cy = (a[1] + b[1]) * 0.5 + (dx / chord) * offset;
                let r = (a[0] - cx).hypot(a[1] - cy);
                let a_start = (a[1] - cy).atan2(a[0] - cx);
                for s in 1..steps {
                    let frac = s as f64 / steps as f64;
                    let ang = a_start + theta * frac;
                    ring.push([cx + r * ang.cos(), cy + r * ang.sin()]);
                }
            }
        }
    }
    if !closed {
        if let Some(&last) = points.last() {
            ring.push([last[0], last[1]]);
        }
    }
    ring
}

/// Ray-casting point-in-polygon test on a closed 2D ring.
pub fn point_in_ring(px: f64, py: f64, ring: &[[f64; 2]]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let xi = ring[i][0];
        let yi = ring[i][1];
        let xj = ring[j][0];
        let yj = ring[j][1];
        let intersects = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / (yj - yi) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Signed distance from `(px, py)` to a closed ring: positive inside, negative outside.
fn signed_distance_to_ring(px: f64, py: f64, ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    let mut min_dist_sq = f64::INFINITY;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        let abx = b[0] - a[0];
        let aby = b[1] - a[1];
        let len_sq = abx * abx + aby * aby;
        let t = if len_sq > 1.0e-18 {
            (((px - a[0]) * abx + (py - a[1]) * aby) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let proj_x = a[0] + t * abx;
        let proj_y = a[1] + t * aby;
        let d_sq = (px - proj_x).powi(2) + (py - proj_y).powi(2);
        if d_sq < min_dist_sq {
            min_dist_sq = d_sq;
        }
    }
    let dist = min_dist_sq.sqrt();
    if point_in_ring(px, py, ring) {
        dist
    } else {
        -dist
    }
}

/// Computes a guaranteed interior label point for any closed parcel (including
/// curved boundaries and concave L/U-shaped lots via Pole of Inaccessibility).
pub fn visual_interior_center(points: &[[f64; 3]], bulges: &[f64]) -> Option<[f64; 3]> {
    if points.is_empty() {
        return None;
    }
    let z = points.iter().map(|p| p[2]).sum::<f64>() / points.len() as f64;
    if points.len() < 3 {
        let n = points.len() as f64;
        let sx: f64 = points.iter().map(|p| p[0]).sum();
        let sy: f64 = points.iter().map(|p| p[1]).sum();
        return Some([sx / n, sy / n, z]);
    }
    let ring = sample_polygon_ring(points, bulges, true, 16);
    if ring.len() < 3 {
        return Some(points[0]);
    }

    // Bounding box & geometric centroid of the sampled ring
    let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f64::INFINITY, f64::NEG_INFINITY);
    let origin = ring[0];
    let mut twice_area = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        min_x = min_x.min(a[0]);
        max_x = max_x.max(a[0]);
        min_y = min_y.min(a[1]);
        max_y = max_y.max(a[1]);
        let ax = a[0] - origin[0];
        let ay = a[1] - origin[1];
        let bx = b[0] - origin[0];
        let by = b[1] - origin[1];
        let cross = ax * by - bx * ay;
        twice_area += cross;
        cx += (ax + bx) * cross;
        cy += (ay + by) * cross;
    }
    let width = max_x - min_x;
    let height = max_y - min_y;
    let cell_size = width.min(height);
    if cell_size <= 1.0e-9 {
        return Some([(min_x + max_x) * 0.5, (min_y + max_y) * 0.5, z]);
    }

    let centroid = if twice_area.abs() > 1.0e-9 {
        let f = 1.0 / (3.0 * twice_area);
        [origin[0] + cx * f, origin[1] + cy * f]
    } else {
        [(min_x + max_x) * 0.5, (min_y + max_y) * 0.5]
    };

    let centroid_dist = signed_distance_to_ring(centroid[0], centroid[1], &ring);
    // Keep the exact geometric centroid whenever it sits comfortably inside the parcel.
    if centroid_dist > 0.05 * cell_size {
        return Some([centroid[0], centroid[1], z]);
    }

    // Quadtree Pole of Inaccessibility (Polylabel) for concave L/U-shaped lots.
    #[derive(Clone, Copy)]
    struct Cell {
        x: f64,
        y: f64,
        h: f64,
        dist: f64,
        max_dist: f64,
    }
    let make_cell = |x: f64, y: f64, h: f64| -> Cell {
        let dist = signed_distance_to_ring(x, y, &ring);
        Cell {
            x,
            y,
            h,
            dist,
            max_dist: dist + h * std::f64::consts::SQRT_2,
        }
    };

    let precision = (cell_size * 0.005).max(1.0e-6);
    let mut best = make_cell(centroid[0], centroid[1], 0.0);
    let bbox_cell = make_cell((min_x + max_x) * 0.5, (min_y + max_y) * 0.5, 0.0);
    if bbox_cell.dist > best.dist {
        best = bbox_cell;
    }

    let mut queue: Vec<Cell> = Vec::new();
    let step = (cell_size * 0.25).max(precision);
    let h0 = step * 0.5;
    let mut x = min_x;
    while x < max_x {
        let mut y = min_y;
        while y < max_y {
            queue.push(make_cell(x + h0, y + h0, h0));
            y += step;
        }
        x += step;
    }

    let mut iterations = 0usize;
    while !queue.is_empty() && iterations < 512 {
        iterations += 1;
        // Pop cell with highest upper bound `max_dist`.
        let best_idx = queue
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.max_dist.total_cmp(&b.max_dist))
            .map(|(idx, _)| idx)
            .unwrap();
        let cell = queue.swap_remove(best_idx);
        if cell.dist > best.dist {
            best = cell;
        }
        if cell.max_dist - best.dist <= precision {
            continue;
        }
        let nh = cell.h * 0.5;
        queue.push(make_cell(cell.x - nh, cell.y - nh, nh));
        queue.push(make_cell(cell.x + nh, cell.y - nh, nh));
        queue.push(make_cell(cell.x - nh, cell.y + nh, nh));
        queue.push(make_cell(cell.x + nh, cell.y + nh, nh));
    }

    Some([best.x, best.y, z])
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

    #[test]
    fn azimuth_degrees_parsing_formatting_and_csv_roundtrip() {
        assert!((parse_azimuth_deg("0° 00' 00\"").unwrap() - 0.0).abs() < 1.0e-12);
        assert!((parse_azimuth_deg("135° 30' 00\"").unwrap() - 135.5).abs() < 1.0e-12);
        assert!((parse_azimuth_deg("359.75").unwrap() - 359.75).abs() < 1.0e-12);
        assert!(parse_azimuth_deg("361").is_err());

        assert_eq!(
            format_azimuth_deg(10.0, 0.0, BearingFormat::Spaced),
            "90° 00' 00\""
        );
        assert_eq!(
            format_azimuth_deg(0.0, -10.0, BearingFormat::Compact),
            "180°00'00\""
        );
        assert_eq!(
            format_azimuth_deg(-10.0, 0.0, BearingFormat::Spaced),
            "270° 00' 00\""
        );

        let csv = "Distance,Azimuth (deg),Type,Radius,L/R\n\
                   20,90° 00' 00\",Line,,\n\
                   15,180° 00' 00\",Line,,\n\
                   20,270° 00' 00\",Line,,\n\
                   15,0° 00' 00\",Line,,\n";
        assert_eq!(csv_angle_unit(csv), AngleUnit::AzimuthDeg);
        let shape = from_csv(csv).unwrap();
        assert!(shape.closed);
        assert_eq!(shape.vertices.len(), 4);
        assert!((shape.area.unwrap() - 300.0).abs() < 1.0e-8);
    }

    #[test]
    fn bowditch_adjust_closes_imperfect_traverse() {
        // Imperfect 20x15 rectangle with 0.25m east & 0.15m south closure error.
        let csv = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                   20.25,N,90,E,Line,,\n\
                   15.15,S,0,E,Line,,\n\
                   20.00,S,90,W,Line,,\n\
                   15.00,N,0,E,Line,,\n";
        let (adj_csv, adj_boundary, before) = bowditch_adjust_csv(csv).unwrap();
        assert!((before.dx_error - 0.25).abs() < 1.0e-6);
        assert!((before.dy_error + 0.15).abs() < 1.0e-6);
        assert!(before.closure_gap > 0.28);
        assert!(adj_boundary.closed);
        assert_eq!(adj_boundary.vertices.len(), 4);
        assert!(adj_boundary.closure_gap < 1.0e-4);
        // Re-parsing adjusted CSV must also be closed.
        assert!(from_csv(&adj_csv).unwrap().closed);

        // Must reject a traverse that still has a Close row.
        let with_close = "Distance,N/S,Bearing,E/W,Type,Radius,L/R\n\
                          20,N,90,E,Line,,\n\
                          15,S,0,E,Line,,\n\
                          20,S,90,W,Line,,\n\
                          ,,,,Close,,\n";
        assert!(bowditch_adjust_csv(with_close).is_err());
    }

    #[test]
    fn reverse_and_rotate_preserve_area_and_arc_geometry() {
        let pts = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let bulges = [0.25, 0.0, 0.0, 0.0];
        let orig_area = boundary_from_points(&pts, &bulges, true).area.unwrap();

        let (rev_pts, rev_bulges) = reverse_polyline(&pts, &bulges, true);
        assert_eq!(rev_pts[0], pts[0]);
        assert_eq!(rev_pts[1], pts[3]);
        assert!((rev_bulges[3] + 0.25).abs() < 1.0e-12);
        let rev_area = boundary_from_points(&rev_pts, &rev_bulges, true).area.unwrap();
        assert!((orig_area - rev_area).abs() < 1.0e-8);

        let (rot_pts, rot_bulges) = rotate_start_vertex(&pts, &bulges, 2);
        assert_eq!(rot_pts[0], pts[2]);
        assert!((rot_bulges[2] - 0.25).abs() < 1.0e-12);
        let rot_area = boundary_from_points(&rot_pts, &rot_bulges, true).area.unwrap();
        assert!((orig_area - rot_area).abs() < 1.0e-8);
    }

    #[test]
    fn setback_computes_uniform_per_side_and_curved_offsets() {
        // 20 x 15 rectangle -> uniform 2m setback = 16 x 11 = 176 m²
        let rect = [
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 15.0, 0.0],
            [0.0, 15.0, 0.0],
        ];
        let (_, _, area_u) = compute_setback_polygon(&rect, &[0.0; 4], &[2.0; 4]).unwrap();
        assert!((area_u - 176.0).abs() < 1.0e-6);

        // Per-side setbacks: front 5, right 2, back 3, left 2 -> 16 x 7 = 112 m²
        let (_, _, area_p) =
            compute_setback_polygon(&rect, &[0.0; 4], &[5.0, 2.0, 3.0, 2.0]).unwrap();
        assert!((area_p - 112.0).abs() < 1.0e-6);

        // Excessive setback (10m on 15m height) must fail cleanly instead of inverting!
        assert!(compute_setback_polygon(&rect, &[0.0; 4], &[10.0; 4]).is_err());

        // Curved frontage: outward arc R=10, chord=10 on bottom edge, uniform 1m setback
        let curved_bulges = [0.2679491924311227, 0.0, 0.0, 0.0];
        let sq = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let orig_a = boundary_from_points(&sq, &curved_bulges, true).area.unwrap();
        let (off_pts, off_bulges, off_a) =
            compute_setback_polygon(&sq, &curved_bulges, &[1.0; 4]).unwrap();
        assert_eq!(off_pts.len(), 4);
        assert!(off_bulges[0] > 0.0);
        assert!(off_a > 0.0 && off_a < orig_a);
    }

    #[test]
    fn visual_interior_center_stays_inside_concave_l_shape() {
        // L-shaped parcel whose geometric centroid falls outside the concave corner (6, 6).
        let l_pts = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 2.0, 0.0],
            [2.0, 2.0, 0.0],
            [2.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let center = visual_interior_center(&l_pts, &[0.0; 6]).unwrap();
        let ring = sample_polygon_ring(&l_pts, &[0.0; 6], true, 8);
        assert!(
            point_in_ring(center[0], center[1], &ring),
            "expected interior center inside L-shape, got {:?}",
            center
        );
    }

    #[test]
    fn multi_unit_area_formatting_works() {
        let txt = format_multi_unit_area(
            1250.0,
            2,
            "Área:",
            AreaUnit::SquareMeters,
            None,
            Some(AreaUnit::Hectares),
            true,
            false,
        );
        assert_eq!(txt, "Área: 1,250.00 m² (0.1250 ha)");

        let two_line = format_multi_unit_area(
            628.863452,
            2,
            "Área:",
            AreaUnit::SquareMeters,
            None,
            Some(AreaUnit::Tareas),
            false,
            true,
        );
        assert_eq!(two_line, "Área: 628.86 m²\\P(1.00 tareas)");
    }
}


