//! 停靠面板：布局单一来源于 `layouts/vessel_panel.json`（manifest 与运行时 describe 共用），
//! 运行时只负责往绑定路径写数据。

use crate::catalog;
use crate::craft::plugin::types::{PluginError, Value as Cell};
use crate::craft::plugin::ui::{
    self, ButtonSpec, Column, Datum, Declarations, DockZone, Layout, Node, PanelSpec,
    SelectionMode, Tab, TableSpec, Widget, WorkspaceSpec,
};
use crate::mass;
use crate::schema::{Attachment, Document, MainComponent};
use crate::store;
use crate::topology;
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};

pub const PANEL_ID: &str = "vessel";
const LAYOUT_JSON: &str = include_str!("../../layouts/vessel_panel.json");
const MANIFEST_JSON: &str = include_str!("../../plugin.json");

#[derive(Debug, Deserialize)]
struct ManifestFile {
    runtime: ManifestRuntime,
}

#[derive(Debug, Deserialize)]
struct ManifestRuntime {
    ui: ManifestUi,
}

#[derive(Debug, Deserialize)]
struct ManifestUi {
    ui_version: u32,
    workspaces: Vec<ManifestWorkspace>,
}

#[derive(Debug, Deserialize)]
struct ManifestWorkspace {
    id: String,
    name: String,
    icon: String,
    applies_to: Vec<String>,
    ribbon: Vec<ManifestRibbonTab>,
    panels: Vec<(String, Vec<String>)>,
    #[serde(default)]
    builtin_panels: Vec<String>,
    #[serde(default)]
    on_enter: Option<String>,
    #[serde(default)]
    on_exit: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ManifestRibbonTab {
    name: String,
    groups: Vec<ManifestRibbonGroup>,
}

#[derive(Debug, Deserialize)]
struct ManifestRibbonGroup {
    name: String,
    entries: Vec<String>,
}

fn parse_dock_zone(raw: &str) -> DockZone {
    match raw {
        "left" => DockZone::Left,
        "bottom" => DockZone::Bottom,
        _ => DockZone::Right,
    }
}

fn parse_design_kind(raw: &str) -> ui::DesignKind {
    match raw {
        "assembly" => ui::DesignKind::Assembly,
        "sketch" => ui::DesignKind::Sketch,
        "drawing" => ui::DesignKind::Drawing,
        _ => ui::DesignKind::Part,
    }
}

#[derive(Debug, Deserialize)]
struct LayoutFile {
    root: u32,
    nodes: Vec<NodeFile>,
}

#[derive(Debug, Deserialize)]
struct NodeFile {
    widget: WidgetFile,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WidgetFile {
    Group(Vec<u32>),
    Tabs(Vec<TabFile>),
    Split(SplitFile),
    Toolbar(Vec<ButtonFile>),
    Button(ButtonFile),
    Form(FormFile),
    ItemList(ListFile),
    ItemTree(ListFile),
    Table(TableFile),
    Chart(ChartFile),
    Text(String),
    Progress(String),
    EmptyState(String),
}

#[derive(Debug, Deserialize)]
struct ListFile {
    bind: String,
    #[serde(default)]
    on_select: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChartFile {
    kind: String,
    series: Vec<ChartSeriesFile>,
}

#[derive(Debug, Deserialize)]
struct ChartSeriesFile {
    label: String,
    role: String,
    x: String,
    y: String,
}

#[derive(Debug, Deserialize)]
struct TabFile {
    label: String,
    child: u32,
}

#[derive(Debug, Deserialize)]
struct SplitFile {
    vertical: bool,
    first: u32,
    second: u32,
}

#[derive(Debug, Deserialize)]
struct ButtonFile {
    label: String,
    #[serde(default)]
    icon: Option<String>,
    entry: String,
}

#[derive(Debug, Deserialize)]
struct FormFile {
    bind: String,
    fields: Vec<FieldFile>,
}

#[derive(Debug, Deserialize)]
struct FieldFile {
    key: String,
    label: String,
    kind: String,
    #[serde(default)]
    choices: Vec<String>,
    #[serde(default)]
    on_change: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TableFile {
    bind: String,
    row_id: String,
    columns: Vec<ColumnFile>,
    #[serde(default)]
    select: Option<String>,
    #[serde(default)]
    on_select: Option<String>,
    #[serde(default)]
    on_edit: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ColumnFile {
    key: String,
    label: String,
    #[serde(default)]
    unit: Option<String>,
}

fn field_kind(raw: &str) -> ui::FieldKind {
    match raw {
        "length" => ui::FieldKind::Length,
        "angle" => ui::FieldKind::Angle,
        "text" => ui::FieldKind::Text,
        "toggle" => ui::FieldKind::Toggle,
        "choice" => ui::FieldKind::Choice,
        "selection" => ui::FieldKind::Selection,
        _ => ui::FieldKind::Number,
    }
}

fn selection(raw: Option<&str>) -> SelectionMode {
    match raw {
        Some("single") => SelectionMode::Single,
        Some("multi") => SelectionMode::Multi,
        _ => SelectionMode::None,
    }
}

fn convert_widget(w: WidgetFile) -> Widget {
    match w {
        WidgetFile::Group(children) => Widget::Group(children),
        WidgetFile::Tabs(tabs) => Widget::Tabs(
            tabs.into_iter()
                .map(|t| Tab {
                    label: t.label,
                    child: t.child,
                })
                .collect(),
        ),
        WidgetFile::Split(s) => Widget::Split(ui::SplitSpec {
            vertical: s.vertical,
            first: s.first,
            second: s.second,
        }),
        WidgetFile::Toolbar(buttons) => Widget::Toolbar(
            buttons
                .into_iter()
                .map(|b| ButtonSpec {
                    label: b.label,
                    icon: b.icon,
                    entry: b.entry,
                })
                .collect(),
        ),
        WidgetFile::Button(b) => Widget::Button(ButtonSpec {
            label: b.label,
            icon: b.icon,
            entry: b.entry,
        }),
        WidgetFile::Form(f) => Widget::Form(ui::FormSpec {
            bind: f.bind,
            fields: f
                .fields
                .into_iter()
                .map(|x| ui::Field {
                    key: x.key,
                    label: x.label,
                    kind: field_kind(&x.kind),
                    choices: x.choices,
                    on_change: x.on_change,
                })
                .collect(),
        }),
        WidgetFile::ItemList(l) => Widget::ItemList(ui::ListSpec {
            bind: l.bind,
            on_select: l.on_select,
        }),
        WidgetFile::ItemTree(t) => Widget::ItemTree(ui::TreeSpec {
            bind: t.bind,
            on_select: t.on_select,
        }),
        WidgetFile::Table(t) => Widget::Table(TableSpec {
            bind: t.bind,
            row_id: t.row_id,
            columns: t
                .columns
                .into_iter()
                .map(|c| Column {
                    key: c.key,
                    label: c.label,
                    unit: c.unit,
                })
                .collect(),
            select: selection(t.select.as_deref()),
            on_select: t.on_select,
            on_edit: t.on_edit,
        }),
        WidgetFile::Chart(c) => Widget::Chart(ui::ChartSpec {
            kind: match c.kind.as_str() {
                "bar" => ui::ChartKind::Bar,
                "scatter" => ui::ChartKind::Scatter,
                _ => ui::ChartKind::Line,
            },
            series: c
                .series
                .into_iter()
                .map(|s| ui::ChartSeries {
                    label: s.label,
                    role: parse_color_role(&s.role),
                    x: s.x,
                    y: s.y,
                })
                .collect(),
        }),
        WidgetFile::Text(s) => Widget::Text(s),
        WidgetFile::Progress(s) => Widget::Progress(s),
        WidgetFile::EmptyState(s) => Widget::EmptyState(s),
    }
}

fn parse_color_role(raw: &str) -> crate::craft::plugin::types::ColorRole {
    use crate::craft::plugin::types::ColorRole;
    match raw {
        "ok" => ColorRole::Ok,
        "warn" => ColorRole::Warn,
        "danger" => ColorRole::Danger,
        "dim" => ColorRole::Dim,
        "series-1" | "series_1" => ColorRole::Series1,
        "series-2" | "series_2" => ColorRole::Series2,
        "series-3" | "series_3" => ColorRole::Series3,
        "series-4" | "series_4" => ColorRole::Series4,
        "series-5" | "series_5" => ColorRole::Series5,
        "series-6" | "series_6" => ColorRole::Series6,
        "series-7" | "series_7" => ColorRole::Series7,
        "series-8" | "series_8" => ColorRole::Series8,
        _ => ColorRole::Accent,
    }
}

/// 与 manifest `runtime.ui` 保持单一来源的运行时声明。
/// 面板布局来自 `layouts/vessel_panel.json`，工作区与 Ribbon 直接解析自 `plugin.json`，
/// 彻底消除两处手改漂移。
pub fn declarations() -> Declarations {
    let parsed: LayoutFile = serde_json::from_str(LAYOUT_JSON).expect("布局文件必须是合法 JSON");
    let manifest: ManifestFile =
        serde_json::from_str(MANIFEST_JSON).expect("plugin.json 必须是合法 JSON");
    let nodes: Vec<Node> = parsed
        .nodes
        .into_iter()
        .map(|n| Node {
            widget: convert_widget(n.widget),
        })
        .collect();
    let workspaces: Vec<WorkspaceSpec> = manifest
        .runtime
        .ui
        .workspaces
        .into_iter()
        .map(|ws| WorkspaceSpec {
            id: ws.id,
            name: ws.name,
            icon: ws.icon,
            applies_to: ws.applies_to.iter().map(|k| parse_design_kind(k)).collect(),
            ribbon: ws
                .ribbon
                .into_iter()
                .map(|tab| ui::RibbonTab {
                    name: tab.name,
                    groups: tab
                        .groups
                        .into_iter()
                        .map(|g| ui::RibbonGroup {
                            name: g.name,
                            entries: g.entries,
                        })
                        .collect(),
                })
                .collect(),
            panels: ws
                .panels
                .into_iter()
                .map(|(zone, ids)| (parse_dock_zone(&zone), ids))
                .collect(),
            builtin_panels: ws.builtin_panels,
            on_enter: ws.on_enter,
            on_exit: ws.on_exit,
        })
        .collect();

    Declarations {
        ui_version: manifest.runtime.ui.ui_version,
        panels: vec![PanelSpec {
            id: PANEL_ID.into(),
            title: "压力容器".into(),
            zones: vec![DockZone::Right, DockZone::Bottom],
            layout: Layout {
                root: parsed.root,
                nodes,
            },
        }],
        workspaces,
    }
}

fn text(path: String, v: impl Into<String>) -> Datum {
    Datum {
        path,
        value: Cell::Text(v.into()),
    }
}

fn int(path: String, v: u64) -> Datum {
    Datum {
        path,
        value: Cell::Integer(v as i64),
    }
}

fn num(path: String, v: f64) -> Datum {
    Datum {
        path,
        value: Cell::Number(v),
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "shell" => "筒节",
        "elliptical_head" => "椭圆封头",
        "spherical_head" => "球形封头",
        "flat_head" => "平盖封头",
        "dished_head" => "碟形封头",
        "vessel_flange" => "容器设备法兰",
        "sight_glass" => "带颈视镜",
        "level_gauge" => "液位计",
        "cone" => "锥段/锥封头",
        "nozzle_manhole" => "管口/人孔",
        "repad" => "补强圈",
        "stiffener_ring" => "加强圈",
        "saddle" => "鞍座",
        "vertical_support" => "立式支座",
        "heating_coil" => "加热盘管",
        "tube_bundle" => "换热器管束",
        "demister" => "丝网除沫器",
        "impingement_plate" => "防冲板",
        "vortex_breaker" => "防涡板",
        "packing_support" => "填料格栅",
        "insulation_ring" => "保温支撑圈",
        "tray_support_ring" => "塔板支承圈",
        "liquid_distributor" => "液体分布器",
        "liquid_collector" => "受液盘",
        "lifting_lug" => "吊耳",
        "nameplate" => "铭牌支架",
        "earthing_lug" => "接地板",
        "safety_valve" => "弹簧安全阀",
        "breather_valve" => "呼吸阀",
        "flame_arrestor" => "阻火器",
        "platform" => "操作平台",
        "ladder" => "钢直梯",
        _ => "构件",
    }
}

fn spec_of(kind: &str, params: &serde_json::Map<String, serde_json::Value>) -> String {
    let g = |k: &str| params.get(k).and_then(|v| v.as_f64());
    match kind {
        "shell" => format!(
            "{} DN{:.0} × δ{:.0} × L{:.0}",
            params
                .get("diameter_basis")
                .and_then(|v| v.as_str())
                .unwrap_or("ID"),
            g("diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0),
            g("length_mm").unwrap_or(0.0)
        ),
        "elliptical_head" => format!(
            "EHA({}) DN{:.0} × δ{:.0}",
            params
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or("+X"),
            g("diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0)
        ),
        "cone" => format!(
            "{} DN{:.0}→{:.0} × δ{:.0} α={:.0}°",
            params
                .get("cone_type")
                .and_then(|v| v.as_str())
                .unwrap_or("CHB"),
            g("large_diameter_mm").unwrap_or(0.0),
            g("small_diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0),
            g("half_apex_angle_deg").unwrap_or(30.0)
        ),
        "nozzle_manhole" => {
            let (axis_lbl, pos) = if let Some(z) = g("abs_z_mm") {
                ("Z", z)
            } else {
                ("X", g("abs_x_mm").unwrap_or(0.0))
            };
            format!(
                "{} DN{:.0} ∠{:.0}° {axis_lbl}={pos:.0}",
                params.get("tag").and_then(|v| v.as_str()).unwrap_or("N?"),
                g("dn").unwrap_or(0.0),
                g("angle_deg").unwrap_or(0.0),
            )
        }
        "repad" => format!(
            "Ø{:.0} × L{:.0} × δ{:.0} ∠{:.0}°",
            g("repad_od_mm").unwrap_or(0.0),
            g("pad_width_mm").unwrap_or(0.0),
            g("thickness_mm").unwrap_or(0.0),
            g("angle_deg").unwrap_or(0.0)
        ),
        "stiffener_ring" => {
            let (axis_lbl, pos) = if let Some(z) = g("abs_z_mm") {
                ("Z", z)
            } else {
                ("X", g("abs_x_mm").unwrap_or(0.0))
            };
            format!(
                "{} {:.0}×{:.0} {axis_lbl}={pos:.0}",
                match params.get("profile_type").and_then(|v| v.as_str()) {
                    Some("flat") => "扁钢",
                    _ => "T型钢",
                },
                g("web_height_mm").unwrap_or(0.0),
                g("web_thickness_mm").unwrap_or(0.0),
            )
        }
        "saddle" => format!(
            "{} {} A={:.0} H={:.0}",
            params
                .get("saddle_type")
                .and_then(|v| v.as_str())
                .unwrap_or("BI"),
            match params.get("end_kind").and_then(|v| v.as_str()) {
                Some("sliding") => "滑动",
                _ => "固定",
            },
            g("a_mm").unwrap_or(0.0),
            g("center_height_mm").unwrap_or(0.0)
        ),
        "vertical_support" => format!(
            "{} {}",
            match params.get("support_type").and_then(|v| v.as_str()) {
                Some("skirt") => "裙座",
                Some("leg") => "支腿",
                Some("bracket") => "支承式",
                Some("rigid_ring") => "刚性环",
                _ => "耳座",
            },
            params
                .get("ear_model")
                .and_then(|v| v.as_str())
                .unwrap_or("")
        ),
        "lifting_lug" => format!(
            "{} {:.1}t ∠{:.0}°",
            params
                .get("lug_style")
                .and_then(|v| v.as_str())
                .unwrap_or("SP"),
            g("load_ton").unwrap_or(5.0),
            g("angle_deg").unwrap_or(0.0)
        ),
        "nameplate" => format!(
            "支架 H={:.0} ∠{:.0}°",
            g("standoff_mm").unwrap_or(100.0),
            g("angle_deg").unwrap_or(0.0)
        ),
        "heating_coil" => format!(
            "{} Ø{:.0} × {:.0}圈",
            match params.get("placement").and_then(|v| v.as_str()) {
                Some("external") => "外盘管",
                _ => "内盘管",
            },
            g("coil_diameter_mm").unwrap_or(0.0),
            g("turns").unwrap_or(0.0)
        ),
        "tube_bundle" => format!(
            "Φ{:.0}×{:.1} × {:.0}根 ({:.1}m²)",
            g("tube_od_mm").unwrap_or(25.0),
            g("tube_wall_mm").unwrap_or(2.5),
            g("actual_tube_count").unwrap_or(0.0),
            g("heat_transfer_area_m2").unwrap_or(0.0)
        ),
        "demister" => format!(
            "HG/T 21618-1998 Ø{:.0}×{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("height_mm").unwrap_or(100.0)
        ),
        "impingement_plate" => format!(
            "Ø{:.0}×δ{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("thickness_mm").unwrap_or(10.0)
        ),
        "vortex_breaker" => format!(
            "{:.0}×{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("height_mm").unwrap_or(120.0)
        ),
        "packing_support" => format!(
            "Ø{:.0}×{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("height_mm").unwrap_or(50.0)
        ),
        "insulation_ring" => format!(
            "宽{:.0}×δ{:.0}",
            g("ring_width_mm").unwrap_or(65.0),
            g("thickness_mm").unwrap_or(6.0)
        ),
        "tray_support_ring" => format!(
            "JB/T 1205-2023 宽{:.0}×δ{:.0}",
            g("ring_width_mm").unwrap_or(65.0),
            g("thickness_mm").unwrap_or(10.0)
        ),
        "liquid_distributor" => format!(
            "HG/T 21513-2014 Ø{:.0}×H{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("height_mm").unwrap_or(200.0)
        ),
        "liquid_collector" => format!(
            "HG/T 21513-2014 Ø{:.0}×H{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("height_mm").unwrap_or(250.0)
        ),
        "dished_head" => format!(
            "THA DN{:.0} × δ{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0)
        ),
        "spherical_head" => format!(
            "SHA({}) DN{:.0} × δ{:.0}",
            params
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or("+X"),
            g("diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0)
        ),
        "flat_head" => format!(
            "FHA({}) DN{:.0} × δ{:.0}",
            params
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or("+X"),
            g("diameter_mm").unwrap_or(0.0),
            g("thickness_mm")
                .or_else(|| g("nominal_thickness_mm"))
                .unwrap_or(0.0)
        ),
        "vessel_flange" => format!(
            "{} DN{:.0}",
            params
                .get("standard")
                .and_then(|v| v.as_str())
                .unwrap_or("NB/T 47023-2012"),
            g("dn").unwrap_or(0.0)
        ),
        "sight_glass" => format!("HG/T 21620-1986 DN{:.0}", g("dn").unwrap_or(80.0)),
        "level_gauge" => format!(
            "L={:.0} DN{:.0}",
            g("center_distance_mm").unwrap_or(800.0),
            g("dn").unwrap_or(20.0)
        ),
        "earthing_lug" => format!("50×50×8 ∠{:.0}°", g("angle_deg").unwrap_or(0.0)),
        "safety_valve" => format!(
            "GB/T 12243-2021 DN{:.0}×{:.0}",
            g("dn").unwrap_or(50.0),
            g("outlet_dn_mm").unwrap_or(80.0)
        ),
        "breather_valve" => format!("SY/T 0511.1-2010 DN{:.0}", g("dn").unwrap_or(100.0)),
        "flame_arrestor" => format!("GB/T 13347-2010 DN{:.0}", g("dn").unwrap_or(100.0)),
        "platform" => format!(
            "GB 4053.3-2025 W={:.0} {:.0}° ({:.2}m²)",
            g("platform_width_mm").unwrap_or(800.0),
            g("platform_arc_deg").unwrap_or(180.0),
            g("platform_area_m2").unwrap_or(0.0)
        ),
        "ladder" => format!(
            "GB 4053.1-2025 L={:.0}{}",
            g("ladder_length_mm").unwrap_or(3600.0),
            if params.get("with_cage").and_then(|v| v.as_bool()) == Some(true) {
                " 含护笼"
            } else {
                ""
            }
        ),
        _ => String::new(),
    }
}

/// 单个实体的宿主 `inspect.measure` 真实几何测量结果。
#[derive(Debug, Clone, Copy, Default)]
struct MeasuredBody {
    volume_mm3: f64,
    surface_area_mm2: f64,
    centroid_mm: Option<[f64; 3]>,
}

/// 基于参数化几何 + 宿主 `inspect.measure` 实测混合计算的工程量。
#[derive(Debug, Default, PartialEq)]
struct EngineeringMetrics {
    total_length_mm: f64,
    volume_m3: f64,
    inner_area_m2: f64,
    metal_kg: f64,
    measured_bodies: usize,
    total_bodies: usize,
    cg_mm: Option<[f64; 3]>,
}

fn parse_measure_reply(
    requested: &[String],
    reply: &serde_json::Value,
) -> HashMap<String, MeasuredBody> {
    let mut out = HashMap::new();
    let Some(arr) = reply.get("bodies").and_then(|v| v.as_array()) else {
        return out;
    };
    for (idx, item) in arr.iter().enumerate() {
        let key = item
            .get("name")
            .or_else(|| item.get("body"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| requested.get(idx).cloned());
        let Some(name) = key else {
            continue;
        };
        let volume_mm3 = item
            .get("volume_mm3")
            .or_else(|| item.get("volume"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if volume_mm3 <= 0.0 {
            continue;
        }
        let surface_area_mm2 = item
            .get("surface_area_mm2")
            .or_else(|| item.get("surface_area"))
            .or_else(|| item.get("area"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let centroid_mm = item
            .get("centroid")
            .or_else(|| item.get("center_of_mass"))
            .and_then(|v| v.as_array())
            .and_then(|a| {
                if a.len() >= 3 {
                    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
                } else {
                    None
                }
            });
        out.insert(
            name,
            MeasuredBody {
                volume_mm3,
                surface_area_mm2,
                centroid_mm,
            },
        );
    }
    out
}

/// 单次批量调用宿主 `inspect.measure` 获取受管实体的真实 B-Rep 体积、表面积与质心。
fn measure_live_bodies(
    doc: &Document,
    live: Option<&HashSet<String>>,
) -> HashMap<String, MeasuredBody> {
    const MEASURE_CAP: usize = 128;
    let Some(a) = doc.assembly() else {
        return HashMap::new();
    };
    let mut bodies: Vec<String> = Vec::new();
    for c in &a.main_components {
        if bodies.len() >= MEASURE_CAP {
            break;
        }
        if let Some(live_set) = live {
            if !c.component.is_empty() && !live_set.contains(&c.component) {
                continue;
            }
        }
        if let Some(b) = c
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            bodies.push(b.to_string());
        }
    }
    for t in &a.attachments {
        if bodies.len() >= MEASURE_CAP {
            break;
        }
        if let Some(live_set) = live {
            if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
                if !live_set.contains(comp) {
                    continue;
                }
            }
        }
        if let Some(b) = t
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            bodies.push(b.to_string());
        }
    }
    if bodies.is_empty() {
        return HashMap::new();
    }
    match store::cmd("inspect.measure", json!({ "bodies": bodies })) {
        Ok(reply) => parse_measure_reply(&bodies, &reply),
        Err(_) => HashMap::new(),
    }
}

/// 供 `pv-selfcheck` 返回的真实几何量化核对摘要（B-Rep 实测 vs 参数化估算）。
pub fn measure_summary(doc: &Document) -> Option<serde_json::Value> {
    let live = live_component_names();
    let measured = measure_live_bodies(doc, live.as_ref());
    if measured.is_empty() {
        return None;
    }
    let param_m = estimate_metrics(doc);
    let real_m = estimate_metrics_with_measured(doc, &measured);
    let total_area_m2: f64 = measured.values().map(|b| b.surface_area_mm2).sum::<f64>() * 1e-6;
    let delta_pct = if param_m.metal_kg > 1e-6 {
        Some(round2(
            (real_m.metal_kg - param_m.metal_kg) / param_m.metal_kg * 100.0,
        ))
    } else {
        None
    };
    Some(json!({
        "measured_bodies": real_m.measured_bodies,
        "total_bodies": real_m.total_bodies,
        "measured_metal_kg": round2(real_m.metal_kg),
        "parametric_metal_kg": round2(param_m.metal_kg),
        "delta_pct": delta_pct,
        "surface_area_m2": round2(total_area_m2),
        "cg_mm": real_m.cg_mm.map(|c| [round2(c[0]), round2(c[1]), round2(c[2])]),
    }))
}

/// 返回设备当前几何内容积（m³），供 `pv-tech-spec` 按 TSG 21-2016 图 A-1/A-2 自动划类使用。
pub fn vessel_volume_m3(doc: &Document) -> f64 {
    estimate_metrics(doc).volume_m3
}

fn estimate_metrics(doc: &Document) -> EngineeringMetrics {
    estimate_metrics_with_measured(doc, &HashMap::new())
}

fn estimate_metrics_with_measured(
    doc: &Document,
    measured: &HashMap<String, MeasuredBody>,
) -> EngineeringMetrics {
    let Some(a) = doc.assembly() else {
        return EngineeringMetrics::default();
    };
    let mut m = EngineeringMetrics::default();
    let mut cg_weighted = [0.0_f64; 3];
    let mut cg_mass = 0.0_f64;
    let mut record_mass =
        |body: Option<&str>, rho: f64, param_kg: f64, m: &mut EngineeringMetrics| {
            if body.is_some() {
                m.total_bodies += 1;
            }
            if let Some(mb) = body.and_then(|b| measured.get(b)) {
                let real_kg = mb.volume_mm3 * 1e-9 * rho;
                m.metal_kg += real_kg;
                m.measured_bodies += 1;
                if let Some(c) = mb.centroid_mm {
                    cg_weighted[0] += c[0] * real_kg;
                    cg_weighted[1] += c[1] * real_kg;
                    cg_weighted[2] += c[2] * real_kg;
                    cg_mass += real_kg;
                }
            } else {
                m.metal_kg += param_kg;
            }
        };
    if let Ok(slots) = topology::layout(&a.main_components) {
        if let (Some(first), Some(last)) = (
            slots.iter().map(|s| s.start_mm).reduce(f64::min),
            slots.iter().map(|s| s.end_mm()).reduce(f64::max),
        ) {
            m.total_length_mm = (last - first).max(0.0);
        }
    }

    for c in &a.main_components {
        let rho = catalog::density_kg_m3(
            c.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );
        let body = c
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let geo = mass::main_component_metrics(c);
        m.volume_m3 += geo.volume_m3;
        m.inner_area_m2 += geo.inner_area_m2;
        record_mass(body, rho, geo.metal_kg, &mut m);
    }

    for att in &a.attachments {
        let rho = catalog::density_kg_m3(
            att.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );
        let body = att
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let param_kg = mass::attachment_mass_kg(att);
        record_mass(body, rho, param_kg, &mut m);
    }

    if cg_mass > 1e-9 {
        m.cg_mm = Some([
            cg_weighted[0] / cg_mass,
            cg_weighted[1] / cg_mass,
            cg_weighted[2] / cg_mass,
        ]);
    }
    m
}

/// 查询当前设计中真实存在的组件名集合（只含有实体的非根组件）；
/// 失败时返回 None（降级为仅按 storage 显示）。
fn live_component_names() -> Option<HashSet<String>> {
    let reply = store::cmd("component.list", json!({ "compact": true, "bodies": true })).ok()?;
    let arr = reply.get("components")?.as_array()?;
    let mut set = HashSet::with_capacity(arr.len());
    for item in arr {
        // 根组件（parent 为 null / 无实体）不算构件。
        if item.get("parent")?.is_null() {
            continue;
        }
        let bodies = item.get("bodies")?.as_array()?;
        if bodies.is_empty() {
            continue;
        }
        set.insert(item.get("name")?.as_str()?.to_string());
    }
    Some(set)
}

/// 未纳管组件名：有实体的非根组件且不属于受管集合。
/// 只调一次 `component.list`，不逐件扫几何——design.changed 回调有燃料预算。
fn unmanaged_names(live: Option<&HashSet<String>>, managed: &HashSet<String>) -> Vec<String> {
    let Some(names) = live else {
        return Vec::new();
    };
    let mut out: Vec<String> = names.difference(managed).cloned().collect();
    out.sort();
    out
}

/// 受管组件名集合（主构件 + 附属件的 component 字段）。
fn managed_component_names(doc: &Document) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Some(a) = doc.assembly() {
        for c in &a.main_components {
            if !c.component.is_empty() {
                set.insert(c.component.clone());
            }
        }
        for t in &a.attachments {
            if let Some(comp) = &t.component {
                if !comp.is_empty() {
                    set.insert(comp.clone());
                }
            }
        }
    }
    set
}

/// 在结构树末尾追加未纳管行：设备树可见、标注「未纳管」，插件不移动/不修改/不删除。
fn push_unmanaged_rows(data: &mut Vec<Datum>, start_row: usize, unmanaged: &[String]) -> usize {
    let mut row = start_row;
    for name in unmanaged {
        data.push(text(format!("/tree/{row}/id"), format!("unmanaged:{name}")));
        data.push(text(format!("/tree/{row}/label"), name.clone()));
        data.push(text(format!("/tree/{row}/type"), "外来构件".to_string()));
        data.push(text(format!("/tree/{row}/spec"), "—".to_string()));
        data.push(text(format!("/tree/{row}/status"), "未纳管"));
        data.push(int(format!("/tree/{row}/indent"), 0));
        row += 1;
    }
    row
}

fn main_status(c: &MainComponent, live: Option<&HashSet<String>>) -> &'static str {
    if let Some(names) = live {
        if !c.component.is_empty() && !names.contains(&c.component) {
            return "模型已删";
        }
    }
    "主构件"
}

fn attach_status(
    t: &Attachment,
    main_components: &[MainComponent],
    live: Option<&HashSet<String>>,
) -> &'static str {
    if let Some(names) = live {
        if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
            if !names.contains(comp) {
                return "模型已删";
            }
        }
    }
    match t.parent_id.as_deref() {
        None => "整机级",
        Some(pid) => match main_components.iter().find(|c| c.id == pid) {
            None => "孤儿(父件缺失)",
            Some(parent) => {
                if let Some(names) = live {
                    if !parent.component.is_empty() && !names.contains(&parent.component) {
                        return "孤儿(父件已删)";
                    }
                }
                "附属件"
            }
        },
    }
}

/// 把当前文档投影到面板：先清空旧数据避免缩容残留，再写入三层树与汇总结论。
/// 设计变更监听器的轻量刷新：不读文档、不重建结构树，只写一行提示。
/// 监听器预算只有 1,000,000 fuel / 16 MiB / 100 ms，全量 refresh 会超限。
pub fn refresh_hint() -> Result<(), PluginError> {
    ui::set_data(
        PANEL_ID,
        &[text(
            "/status/message".into(),
            "设计已更改 · 点工具栏「刷新」更新设备结构树",
        )],
    )
}

/// 外部链接零件变更监听器（`design.links_changed`）的轻量提示，同样控制在 1M fuel 预算内。
pub fn refresh_links_hint() -> Result<(), PluginError> {
    ui::set_data(
        PANEL_ID,
        &[text(
            "/status/message".into(),
            "外部链接零件已更新 · 点工具栏「刷新」同步设备结构树",
        )],
    )
}

/// 全量刷新面板（含 `inspect.measure` B-Rep 实测质量与质心）；适用于建模提交与手动点「刷新」。
pub fn refresh() -> Result<(), PluginError> {
    refresh_inner(true)
}

/// 工作区 `on_enter` 钩子专用超轻量刷新：严格控制在 SolidCraft 1,000,000 fuel / 1s 预算内。
/// 不调用 `component.list`、`inspect.measure`、`interference::analyze` 或 `strength::evaluate`，
/// 仅读取已存文档写入汇总卡片与状态提示；完整结构树与凭证由工具栏「刷新」或建模提交后加载。
pub fn refresh_workspace_enter() -> Result<(), PluginError> {
    let snap = store::load()?;
    ui::clear_data(PANEL_ID)?;
    let Some(doc) = snap.document else {
        let data = vec![
            text("/summary/vessel_tag".into(), "—"),
            text("/summary/design_code".into(), "GB/T 150-2024"),
            int("/summary/main_count".into(), 0),
            int("/summary/attach_count".into(), 0),
            int("/summary/weld_count".into(), 0),
            int("/summary/data_revision".into(), 0),
            text(
                "/status/message".into(),
                "已进入压力容器工作区 · 点「初始化」或「刷新」加载设备结构树",
            ),
        ];
        ui::set_data(PANEL_ID, &data)?;
        return Ok(());
    };
    let assembly = doc.assembly();
    let main_cnt = assembly
        .map(|a| a.main_components.len() as u64)
        .unwrap_or(0);
    let attach_cnt = assembly.map(|a| a.attachments.len() as u64).unwrap_or(0);
    let weld_cnt = assembly.map(|a| a.welds.len() as u64).unwrap_or(0);
    let vessel_tag = if doc.tech_spec.vessel_tag.trim().is_empty() {
        "未设位号"
    } else {
        doc.tech_spec.vessel_tag.as_str()
    };
    let mut data = vec![
        text("/summary/vessel_tag".into(), vessel_tag),
        text(
            "/summary/design_code".into(),
            doc.tech_spec.design_code.clone(),
        ),
        int("/summary/main_count".into(), main_cnt),
        int("/summary/attach_count".into(), attach_cnt),
        int("/summary/weld_count".into(), weld_cnt),
        int("/summary/data_revision".into(), doc.data_revision),
    ];
    if let Some(a) = assembly {
        data.push(text("/tree/0/id".into(), a.id.clone()));
        data.push(text("/tree/0/label".into(), a.name.clone()));
        data.push(text(
            "/tree/0/type".into(),
            if a.orientation.eq_ignore_ascii_case("vertical") {
                "立式装配"
            } else {
                "卧式装配"
            },
        ));
        data.push(text(
            "/tree/0/spec".into(),
            format!("{main_cnt} 主件 · {attach_cnt} 附属件"),
        ));
        data.push(text("/tree/0/status".into(), "点「刷新」展开"));
        data.push(int("/tree/0/indent".into(), 0));
    }
    data.push(text(
        "/status/message".into(),
        format!(
            "已进入压力容器工作区（{} · {main_cnt} 主件 / {attach_cnt} 附属件）· 点工具栏「刷新」核验 B-Rep 几何与强度/干涉",
            doc.tech_spec.vessel_name
        ),
    ));
    ui::set_data(PANEL_ID, &data)?;
    Ok(())
}

/// 快速刷新面板（跳过 `inspect.measure`，仅用参数化 `mass.rs` 估算）。
/// 专供卧式储罐向导等批量提交后的快速刷新使用。
pub fn refresh_fast() -> Result<(), PluginError> {
    refresh_inner(false)
}

fn refresh_inner(measure_brep: bool) -> Result<(), PluginError> {
    let snap = store::load()?;
    ui::clear_data(PANEL_ID)?;
    let Some(doc) = snap.document else {
        let mut data = vec![
            text("/summary/vessel_tag".into(), "—"),
            text("/summary/design_code".into(), "GB/T 150-2024"),
            num("/summary/total_length_mm".into(), 0.0),
            num("/summary/approx_volume_m3".into(), 0.0),
            num("/summary/approx_inner_area_m2".into(), 0.0),
            num("/summary/approx_metal_kg".into(), 0.0),
            int("/summary/main_count".into(), 0),
            int("/summary/attach_count".into(), 0),
            int("/summary/weld_count".into(), 0),
            int("/summary/data_revision".into(), 0),
        ];
        data.push(text("/tree/0/id".into(), "empty"));
        data.push(text("/tree/0/label".into(), "尚未建立设备数据"));
        data.push(text("/tree/0/type".into(), "—"));
        data.push(text("/tree/0/spec".into(), ""));
        data.push(text("/tree/0/status".into(), "只读"));
        data.push(int("/tree/0/indent".into(), 0));
        // 无插件数据 ≠ 空设计：人工建模的构件照样列出（只读展示，插件不碰）。
        let live = live_component_names();
        let unmanaged = unmanaged_names(live.as_ref(), &HashSet::new());
        let row = push_unmanaged_rows(&mut data, 1, &unmanaged);
        let note = if row > 1 {
            format!(
                "无 so-pv 数据 · 设计中有 {} 件外来构件（未纳管，插件不会改动）；点「初始化」接管，或跑 pv-adopt 识别",
                row - 1
            )
        } else {
            "无 so-pv 数据：点「初始化」建立 Schema v2，或点「筒节」直接开始".into()
        };
        data.push(text("/status/message".into(), note));
        ui::set_data(PANEL_ID, &data)?;
        return Ok(());
    };
    let live = live_component_names();
    let measured = if measure_brep {
        measure_live_bodies(&doc, live.as_ref())
    } else {
        HashMap::new()
    };
    ui::set_data(PANEL_ID, &project(&doc, live.as_ref(), &measured))?;
    Ok(())
}

/// 按六大工程类别汇总设备质量并写入 `/chart/mass/x` 与 `/chart/mass/y`（与 `estimate_metrics_with_measured` 同源）。
/// 类别编号：1 筒节 · 2 封头/锥段 · 3 管口/人孔/法兰 · 4 支座/加强圈 · 5 管束/盘管 · 6 内件/附件。
fn mass_bucket_index(kind: &str) -> usize {
    match kind {
        "shell" => 0,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head" | "cone" => 1,
        "nozzle_manhole" | "repad" | "vessel_flange" => 2,
        "saddle" | "vertical_support" | "stiffener_ring" => 3,
        "tube_bundle" | "heating_coil" => 4,
        _ => 5,
    }
}

fn push_mass_chart(
    doc: &Document,
    measured: &HashMap<String, MeasuredBody>,
    data: &mut Vec<Datum>,
) {
    let mut buckets = [0.0_f64; 6];
    if let Some(a) = doc.assembly() {
        for c in &a.main_components {
            let rho = catalog::density_kg_m3(
                c.params
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Q345R"),
            );
            let body = c
                .params
                .get("body")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let kg = body
                .and_then(|b| measured.get(b))
                .map(|mb| mb.volume_mm3 * 1e-9 * rho)
                .unwrap_or_else(|| mass::main_component_metrics(c).metal_kg);
            buckets[mass_bucket_index(&c.kind)] += kg;
        }
        for att in &a.attachments {
            let rho = catalog::density_kg_m3(
                att.params
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Q345R"),
            );
            let body = att
                .params
                .get("body")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let kg = body
                .and_then(|b| measured.get(b))
                .map(|mb| mb.volume_mm3 * 1e-9 * rho)
                .unwrap_or_else(|| mass::attachment_mass_kg(att));
            buckets[mass_bucket_index(&att.kind)] += kg;
        }
    }
    for (idx, kg) in buckets.iter().enumerate() {
        data.push(num(format!("/chart/mass/x/{idx}"), (idx + 1) as f64));
        data.push(num(format!("/chart/mass/y/{idx}"), round2(*kg)));
    }
}

fn project(
    doc: &Document,
    live: Option<&HashSet<String>>,
    measured: &HashMap<String, MeasuredBody>,
) -> Vec<Datum> {
    let assembly = doc.assembly();
    let metrics = estimate_metrics_with_measured(doc, measured);
    let vessel_tag = if doc.tech_spec.vessel_tag.trim().is_empty() {
        "未设位号"
    } else {
        doc.tech_spec.vessel_tag.as_str()
    };

    let mut data = vec![
        text("/summary/vessel_tag".into(), vessel_tag),
        text(
            "/summary/design_code".into(),
            doc.tech_spec.design_code.clone(),
        ),
        num(
            "/summary/total_length_mm".into(),
            round2(metrics.total_length_mm),
        ),
        num(
            "/summary/approx_volume_m3".into(),
            round3(metrics.volume_m3),
        ),
        num(
            "/summary/approx_inner_area_m2".into(),
            round2(metrics.inner_area_m2),
        ),
        num("/summary/approx_metal_kg".into(), round2(metrics.metal_kg)),
        int(
            "/summary/main_count".into(),
            assembly
                .map(|a| a.main_components.len() as u64)
                .unwrap_or(0),
        ),
        int(
            "/summary/attach_count".into(),
            assembly.map(|a| a.attachments.len() as u64).unwrap_or(0),
        ),
        int(
            "/summary/weld_count".into(),
            assembly.map(|a| a.welds.len() as u64).unwrap_or(0),
        ),
        int("/summary/data_revision".into(), doc.data_revision),
    ];

    let mut row = 0usize;
    let mut issue_count = 0usize;
    let mut nozzle_row = 0usize;
    let mut weld_row = 0usize;
    if let Some(a) = assembly {
        data.push(text(format!("/tree/{row}/id"), a.id.clone()));
        data.push(text(format!("/tree/{row}/label"), a.name.clone()));
        let orient_cn = if a.orientation.eq_ignore_ascii_case("vertical") {
            "立式装配"
        } else {
            "卧式装配"
        };
        data.push(text(format!("/tree/{row}/type"), orient_cn));
        data.push(text(
            format!("/tree/{row}/spec"),
            format!(
                "{} 件 · L={:.0}mm",
                a.main_components.len(),
                metrics.total_length_mm
            ),
        ));
        data.push(text(format!("/tree/{row}/status"), "装配点"));
        data.push(int(format!("/tree/{row}/indent"), 0));
        row += 1;

        for c in &a.main_components {
            let status = main_status(c, live);
            if status != "主构件" {
                issue_count += 1;
            }
            data.push(text(format!("/tree/{row}/id"), c.id.clone()));
            data.push(text(format!("/tree/{row}/label"), c.component.clone()));
            data.push(text(format!("/tree/{row}/type"), kind_label(&c.kind)));
            data.push(text(
                format!("/tree/{row}/spec"),
                spec_of(&c.kind, &c.params),
            ));
            data.push(text(format!("/tree/{row}/status"), status));
            data.push(int(format!("/tree/{row}/indent"), 1));
            row += 1;
        }
        for t in &a.attachments {
            let status = attach_status(t, &a.main_components, live);
            if status.starts_with("模型") || status.starts_with("孤儿") {
                issue_count += 1;
            }
            data.push(text(format!("/tree/{row}/id"), t.id.clone()));
            data.push(text(format!("/tree/{row}/label"), t.id.clone()));
            data.push(text(format!("/tree/{row}/type"), kind_label(&t.kind)));
            data.push(text(
                format!("/tree/{row}/spec"),
                spec_of(&t.kind, &t.params),
            ));
            data.push(text(format!("/tree/{row}/status"), status));
            data.push(int(format!("/tree/{row}/indent"), 2));
            row += 1;

            if t.kind == "nozzle_manhole" {
                let tag = t
                    .params
                    .get("tag")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&t.id);
                let dn = t.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let ang = t
                    .params
                    .get("angle_deg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let ax = if a.orientation.eq_ignore_ascii_case("vertical") {
                    t.params
                        .get("abs_z_mm")
                        .or_else(|| t.params.get("abs_x_mm"))
                } else {
                    t.params.get("abs_x_mm")
                }
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
                let open = match t.params.get("opening").and_then(|v| v.as_str()) {
                    Some("cut") => "已开孔",
                    _ => "贴合未开孔",
                };
                data.push(text(format!("/nozzles/{nozzle_row}/id"), t.id.clone()));
                data.push(text(format!("/nozzles/{nozzle_row}/tag"), tag));
                data.push(text(
                    format!("/nozzles/{nozzle_row}/dn"),
                    format!("DN{dn:.0}"),
                ));
                data.push(num(format!("/nozzles/{nozzle_row}/angle"), ang));
                data.push(num(format!("/nozzles/{nozzle_row}/axial"), ax));
                data.push(text(format!("/nozzles/{nozzle_row}/status"), open));
                nozzle_row += 1;
            }
        }
        for w in &a.welds {
            let kind_str = match w.kind.as_str() {
                "longitudinal" => "纵焊缝",
                "girth" => "环焊缝",
                "nozzle" => "接管角焊缝",
                other => other,
            };
            let target = if let Some(pair) = &w.joint {
                pair.join(" ↔ ")
            } else if let Some(cid) = &w.component_id {
                cid.clone()
            } else if let Some(aid) = &w.attachment_id {
                aid.clone()
            } else {
                "—".into()
            };
            let ang = w
                .angle_deg
                .map(|v| format!("{v:.0}°"))
                .unwrap_or_else(|| "—".into());
            data.push(text(format!("/welds/{weld_row}/id"), w.id.clone()));
            data.push(text(format!("/welds/{weld_row}/kind"), kind_str));
            data.push(text(format!("/welds/{weld_row}/target"), target));
            data.push(text(format!("/welds/{weld_row}/angle"), ang));
            weld_row += 1;
        }
    }

    push_mass_chart(doc, measured, &mut data);

    let issue_note = if issue_count > 0 {
        format!("存在 {issue_count} 项模型异常")
    } else if live.is_none() {
        "模型几何未核验".to_string()
    } else {
        "模型一致".to_string()
    };

    // 未纳管构件：可见、标注，插件不移动/不修改/不删除（混编共存）。
    let managed = managed_component_names(doc);
    let unmanaged = unmanaged_names(live, &managed);
    let row_end = push_unmanaged_rows(&mut data, row, &unmanaged);
    let unmanaged_note = if row_end > row {
        format!(" · 未纳管 {} 件", row_end - row)
    } else {
        String::new()
    };

    let measure_note = if metrics.measured_bodies > 0 {
        let cg_str = metrics
            .cg_mm
            .map(|c| format!(" · CG({:.0},{:.0},{:.0})", c[0], c[1], c[2]))
            .unwrap_or_default();
        format!(
            " · 实测 {}/{} 件{cg_str}",
            metrics.measured_bodies, metrics.total_bodies
        )
    } else {
        String::new()
    };

    let cat_note = if doc.tech_spec.vessel_category.trim().is_empty() {
        String::new()
    } else {
        format!(
            " · {}",
            crate::tech_spec::category_label(&doc.tech_spec.vessel_category)
        )
    };

    push_receipts(doc, issue_count, live.is_some(), &metrics, &mut data);

    let next_hint = next_step_hint(doc);
    data.push(text(
        "/status/message".into(),
        format!(
            "{} · {}{cat_note} · 总长 {:.0}mm · {:.2}m³ · {:.1}kg{measure_note} · {issue_note}{unmanaged_note} · {next_hint}",
            doc.tech_spec.vessel_name,
            doc.tech_spec.design_code,
            metrics.total_length_mm,
            metrics.volume_m3,
            metrics.metal_kg,
        ),
    ));
    data
}

/// 借鉴 vcad Fail-Closed Receipt 机制：每次面板投影自动实时重验 4 项工程校核凭证。
fn push_receipts(
    doc: &Document,
    issue_count: usize,
    geometry_checked: bool,
    metrics: &EngineeringMetrics,
    data: &mut Vec<Datum>,
) {
    let mut rows: Vec<(&str, &str, String, String)> = Vec::with_capacity(4);

    // 1) 几何与串联拓扑
    let topo_ok = doc
        .assembly()
        .map(|a| topology::layout(&a.main_components).is_ok())
        .unwrap_or(true);
    if !topo_ok || issue_count > 0 {
        rows.push((
            "r_topo",
            "几何与拓扑",
            "❌ 违背".into(),
            format!("存在 {issue_count} 项模型异常或串联断开"),
        ));
    } else if geometry_checked {
        rows.push((
            "r_topo",
            "几何与拓扑",
            "✅ 通过".into(),
            format!("修订 r{} · 无孤儿/缺体异常", doc.data_revision),
        ));
    } else {
        rows.push((
            "r_topo",
            "几何与拓扑",
            "⚠️ 未核验".into(),
            "无法读取宿主模型几何 · 点「刷新」重试".into(),
        ));
    }

    // 2) 干涉与规范筛查（纯只读解析包络法）
    let rep = crate::interference::analyze(doc, &crate::interference::CheckOptions::default());
    if rep.error_count > 0 {
        rows.push((
            "r_interf",
            "干涉与规范",
            "❌ 违背".into(),
            format!(
                "{} 项冲突 / {} 项告警（点「干涉」查明细）",
                rep.error_count, rep.warning_count
            ),
        ));
    } else if rep.warning_count > 0 {
        rows.push((
            "r_interf",
            "干涉与规范",
            "⚠️ 告警".into(),
            format!("0 冲突 · {} 项净距/PWHT 告警", rep.warning_count),
        ));
    } else {
        rows.push((
            "r_interf",
            "干涉与规范",
            "✅ 通过".into(),
            format!(
                "已核 {} 管口 / {} 焊缝 / {} 鞍座",
                rep.checked_nozzles, rep.checked_welds, rep.checked_saddles
            ),
        ));
    }

    // 3) TSG 21-2016 容器划类一致性（检测容积变化导致的凭证过期）
    let saved_cat = doc.tech_spec.vessel_category.trim();
    let max_p = doc
        .tech_spec
        .chambers
        .iter()
        .filter_map(|c| c.design_pressure_mpa)
        .filter(|p| p.is_finite() && *p > 0.0)
        .reduce(f64::max);
    let mg = doc
        .tech_spec
        .chambers
        .first()
        .and_then(|c| c.medium_group.as_deref())
        .unwrap_or("second");
    if saved_cat.is_empty() || max_p.is_none() {
        rows.push((
            "r_tsg21",
            "TSG 21-2016 划类",
            "⚠️ 待核定".into(),
            "尚未填写设计压力或生成容器类别".into(),
        ));
    } else if let Some(p) = max_p {
        let live_res = crate::tech_spec::classify_tsg21(mg, p, metrics.volume_m3.max(0.001));
        if doc.tech_spec.vessel_category_source != "override" && live_res.category != saved_cat {
            rows.push((
                "r_tsg21",
                "TSG 21-2016 划类",
                "⚠️ 已过期".into(),
                format!(
                    "容积已变为 {:.2}m³，当前应为{}（请重核特性表）",
                    metrics.volume_m3, live_res.label
                ),
            ));
        } else {
            rows.push((
                "r_tsg21",
                "TSG 21-2016 划类",
                "✅ 通过".into(),
                format!(
                    "{} · p={p:.2} MPa · V={:.2} m³",
                    crate::tech_spec::category_label(saved_cat),
                    metrics.volume_m3
                ),
            ));
        }
    }

    // 4) B-Rep 实测质量核对
    let param_kg = estimate_metrics(doc).metal_kg;
    if metrics.measured_bodies == 0 {
        rows.push((
            "r_mass",
            "B-Rep 实测质量",
            "⚠️ 待实测".into(),
            format!("当前仅参数估算 {:.1} kg（点「刷新」实测）", param_kg),
        ));
    } else {
        let delta_pct = if param_kg > 1e-6 {
            ((metrics.metal_kg - param_kg) / param_kg * 100.0).abs()
        } else {
            0.0
        };
        if delta_pct <= 5.0 {
            rows.push((
                "r_mass",
                "B-Rep 实测质量",
                "✅ 通过".into(),
                format!(
                    "实测 {:.1} kg vs 估算 {:.1} kg（偏差 {:.1}%）",
                    metrics.metal_kg, param_kg, delta_pct
                ),
            ));
        } else {
            rows.push((
                "r_mass",
                "B-Rep 实测质量",
                "⚠️ 需核对".into(),
                format!(
                    "实测 {:.1} kg vs 估算 {:.1} kg（偏差 {:.1}% > 5%）",
                    metrics.metal_kg, param_kg, delta_pct
                ),
            ));
        }
    }

    // 5) GB/T 150.3-2024 内压壁厚与法兰超压红线校核
    let str_rep = crate::strength::evaluate(doc);
    if !str_rep.has_design_pressure {
        rows.push((
            "r_strength",
            "GB/T 150.3-2024 强度",
            "⚠️ 待核定".into(),
            "尚未填写设计压力（请完善技术特性表）".into(),
        ));
    } else {
        let hard_errs = str_rep
            .findings
            .iter()
            .filter(|f| f.severity == "error")
            .count();
        let repad_warns = str_rep
            .findings
            .iter()
            .filter(|f| f.kind == "nozzle_needs_repad")
            .count();
        if hard_errs > 0 {
            let first_msg = str_rep
                .findings
                .iter()
                .find(|f| f.severity == "error")
                .map(|f| f.message.as_str())
                .unwrap_or("壁厚或法兰等级不足");
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "❌ 违背".into(),
                format!("{hard_errs} 项红线违背：{first_msg}"),
            ));
        } else if repad_warns > 0 {
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "⚠️ 需补强".into(),
                format!(
                    "壁厚/法兰通过（核 {} 主件 {} 法兰）· {} 个大管口待核等面积补强",
                    str_rep.checked_mains, str_rep.checked_flanges, repad_warns
                ),
            ));
        } else {
            let pt_str = str_rep
                .min_required_test_pressure_mpa
                .map(|v| format!(" · 最小试压 ≥ {v:.2} MPa"))
                .unwrap_or_default();
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "✅ 通过".into(),
                format!(
                    "已核 {} 主件 / {} 法兰（p={:.2} MPa）{pt_str}",
                    str_rep.checked_mains, str_rep.checked_flanges, str_rep.design_pressure_mpa
                ),
            ));
        }
    }

    for (idx, (rid, item, status, detail)) in rows.into_iter().enumerate() {
        data.push(text(format!("/receipts/{idx}/id"), rid));
        data.push(text(format!("/receipts/{idx}/item"), item));
        data.push(text(format!("/receipts/{idx}/status"), status));
        data.push(text(format!("/receipts/{idx}/detail"), detail));
    }
}

fn next_step_hint(doc: &Document) -> &'static str {
    let Some(a) = doc.assembly() else {
        return "下一步：点「筒节」或「卧式储罐向导」开始建模";
    };
    if a.main_components.is_empty() {
        return "下一步：点「筒节」或「卧式储罐向导」开始建模";
    }
    let head_count = a
        .main_components
        .iter()
        .filter(|c| {
            matches!(
                c.kind.as_str(),
                "elliptical_head" | "spherical_head" | "dished_head" | "flat_head"
            )
        })
        .count();
    if head_count < 2 {
        return "下一步：补齐左右/上下封头";
    }
    let has_support = a
        .attachments
        .iter()
        .any(|t| matches!(t.kind.as_str(), "saddle" | "vertical_support"));
    if !has_support {
        return "下一步：安装支座落地";
    }
    if doc.tech_spec.chambers.is_empty() {
        return "下一步：填写「技术特性表」确定压力等级与划类";
    }
    let has_nozzle = a.attachments.iter().any(|t| t.kind == "nozzle_manhole");
    if !has_nozzle {
        return "下一步：开管口/人孔或添加附件";
    }
    "下一步：运行「模型自检 / 干涉」并导出 BOM"
}

/// 将结构树中选中的行映射为其所属建模/特性表入口与预填参数，供 `forms@0.1` 打开原生表单。
pub fn form_target_for_row(
    doc: &Document,
    row_id: &str,
) -> Option<(&'static str, serde_json::Value)> {
    let a = doc.assembly()?;
    if row_id == a.id {
        return Some((
            "pv-tech-spec",
            json!({
                "vessel_tag": doc.tech_spec.vessel_tag,
                "vessel_name": doc.tech_spec.vessel_name,
                "design_code": doc.tech_spec.design_code,
            }),
        ));
    }
    if let Some(c) = a.main_components.iter().find(|c| c.id == row_id) {
        let entry = match c.kind.as_str() {
            "shell" => "insert-shell",
            "elliptical_head" => "insert-head",
            "cone" => "insert-cone",
            "spherical_head" => "insert-spherical-head",
            "flat_head" => "insert-flat-head",
            "dished_head" => "insert-dished-head",
            _ => return None,
        };
        let mut p = c.params.clone();
        p.insert("edit_id".to_string(), json!(c.id));
        p.insert("if_revision".to_string(), json!(doc.data_revision));
        return Some((entry, serde_json::Value::Object(p)));
    }
    if let Some(t) = a.attachments.iter().find(|t| t.id == row_id) {
        let is_manhole = t
            .params
            .get("is_manhole")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let entry = match t.kind.as_str() {
            "nozzle_manhole" if is_manhole => "insert-manhole",
            "nozzle_manhole" => "insert-nozzle",
            "repad" => "insert-repad",
            "stiffener_ring" => "insert-stiffener",
            "saddle" => "insert-support",
            "vertical_support" => "insert-vertical-support",
            "heating_coil" => "insert-coil",
            "tube_bundle" => "insert-tube-bundle",
            "vessel_flange" => "insert-vessel-flange",
            "demister" | "impingement_plate" | "vortex_breaker" | "packing_support"
            | "insulation_ring" | "tray_support_ring" | "liquid_distributor"
            | "liquid_collector" => "insert-internal",
            "lifting_lug" | "nameplate" | "earthing_lug" | "sight_glass" | "level_gauge"
            | "safety_valve" | "breather_valve" | "flame_arrestor" | "platform" | "ladder" => {
                "insert-accessory"
            }
            _ => return None,
        };
        let mut p = t.params.clone();
        p.insert("edit_id".to_string(), json!(t.id));
        p.insert("if_revision".to_string(), json!(doc.data_revision));
        if t.kind == "nozzle_manhole" {
            let cut = t.params.get("opening").and_then(serde_json::Value::as_str) == Some("cut");
            p.insert("cut_opening".to_string(), json!(cut));
        }
        if let Some(ref pid) = t.parent_id {
            p.entry("parent_id".to_string())
                .or_insert_with(|| json!(pid));
        }
        return Some((entry, serde_json::Value::Object(p)));
    }
    None
}

/// 结构树选中一行后，把该构件的只读详情写进面板；`open_form=true` 时同步通过 `forms@0.1` 打开预填表单。
pub fn inspect_with_options(row_id: &str, open_form: bool) -> Result<(bool, bool), PluginError> {
    let found = inspect(row_id)?;
    if !found || !open_form {
        return Ok((found, false));
    }
    let snap = store::load()?;
    if let Some(doc) = snap.document.as_ref() {
        if let Some((entry, params)) = form_target_for_row(doc, row_id) {
            let opened = store::open_form(entry, &params)?;
            return Ok((true, opened));
        }
    }
    Ok((true, false))
}

/// 结构树选中一行后，把该构件的只读详情写进面板；不改几何、不写存储。
/// 返回是否找到了对应的装配点/主构件/附属件。
pub fn inspect(row_id: &str) -> Result<bool, PluginError> {
    let snap = store::load()?;
    let live = live_component_names();
    let mut data: Vec<Datum> = Vec::with_capacity(8);
    let mut found = false;

    if let Some(a) = snap.document.as_ref().and_then(|d| d.assembly()) {
        if row_id == a.id {
            found = true;
            let name = labelled(&a.id, &a.name);
            push_detail(
                &mut data,
                &name,
                "装配点",
                &format!(
                    "{} 件主构件 · {} 件附属件",
                    a.main_components.len(),
                    a.attachments.len()
                ),
                "—",
                "",
                "装配点",
            );
        } else if let Some(c) = a.main_components.iter().find(|c| c.id == row_id) {
            found = true;
            let name = labelled(&c.id, &c.component);
            push_detail(
                &mut data,
                &name,
                kind_label(&c.kind),
                &spec_of(&c.kind, &c.params),
                if a.name.is_empty() {
                    "装配点"
                } else {
                    a.name.as_str()
                },
                &params_summary(&c.params),
                main_status(c, live.as_ref()),
            );
        } else if let Some(t) = a.attachments.iter().find(|t| t.id == row_id) {
            found = true;
            let parent = t.parent_id.as_deref().unwrap_or("整机级（不挂靠主构件）");
            let name = labelled(&t.id, t.component.as_deref().unwrap_or(""));
            push_detail(
                &mut data,
                &name,
                kind_label(&t.kind),
                &spec_of(&t.kind, &t.params),
                parent,
                &params_summary(&t.params),
                attach_status(t, &a.main_components, live.as_ref()),
            );
        }
    }

    // 注意：inspect 仅由 read 入口 pv-inspect 调用，宿主禁止 read 入口写 user-storage，
    // 因此这里不能记录 last_selected_row 偏好（该偏好的写入只能在 edit 入口进行）。
    if !found {
        push_detail(
            &mut data,
            "未选中构件",
            "—",
            "—",
            "—",
            "",
            "点结构树中的一行查看详情",
        );
    }
    ui::set_data(PANEL_ID, &data)?;
    Ok(found)
}

/// 详情里的构件名：`行 ID · 组件名`，填 parent_id 时可以直接照抄前面的 ID。
fn labelled(id: &str, name: &str) -> String {
    if name.is_empty() || name == id {
        id.to_string()
    } else {
        format!("{id} · {name}")
    }
}

fn push_detail(
    data: &mut Vec<Datum>,
    name: &str,
    kind: &str,
    spec: &str,
    parent: &str,
    params: &str,
    status: &str,
) {
    data.push(text("/detail/name".into(), name));
    data.push(text("/detail/kind".into(), kind));
    data.push(text("/detail/spec".into(), spec));
    data.push(text("/detail/parent".into(), parent));
    data.push(text("/detail/params".into(), params));
    data.push(text("/detail/status".into(), status));
}

fn param_key_label(key: &str) -> &str {
    match key {
        "diameter_basis" => "直径基准",
        "diameter_mm" => "直径",
        "large_diameter_mm" => "大端直径",
        "small_diameter_mm" => "小端直径",
        "nominal_thickness_mm" | "thickness_mm" => "壁厚",
        "min_formed_thickness_mm" => "最小成形厚",
        "straight_flange_mm" => "直边高",
        "length_mm" => "长度",
        "material" => "材质",
        "direction" => "朝向",
        "tag" => "位号",
        "dn" => "DN",
        "angle_deg" => "方位角",
        "axial_pos_mm" => "轴向位置",
        "abs_x_mm" => "X坐标",
        "projection_mm" => "外伸高",
        "pressure_rating" => "压力等级",
        "flange_standard" | "standard" => "标准",
        "saddle_type" => "鞍座型式",
        "support_type" => "支座型式",
        "tube_od_mm" => "换热管径",
        "tube_wall_mm" => "管壁厚",
        "actual_tube_count" => "管数",
        "heat_transfer_area_m2" => "换热面积",
        "baffle_count" => "折流板数",
        "total_mass_kg" | "mass_kg" => "质量",
        "platform_width_mm" => "平台宽度",
        "platform_arc_deg" => "平台包角",
        "platform_area_m2" => "平台面积",
        "ladder_length_mm" => "梯高",
        "rung_count" => "踏棍数",
        "with_cage" => "含护笼",
        "opening" => "开孔",
        _ => key,
    }
}

/// 参数一栏的紧凑摘要：`中文名=值` 用顿号连接，最多 12 项、240 字。
fn params_summary(params: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut parts = Vec::new();
    for (key, value) in params {
        if value.is_null() || matches!(key.as_str(), "body" | "component_name") {
            continue;
        }
        let rendered = match value {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Bool(true) => "是".to_string(),
            serde_json::Value::Bool(false) => "否".to_string(),
            serde_json::Value::Number(n) => n
                .as_f64()
                .map(|v| {
                    let s = format!("{v:.3}");
                    s.trim_end_matches('0').trim_end_matches('.').to_string()
                })
                .unwrap_or_else(|| n.to_string()),
            other => other.to_string(),
        };
        parts.push(format!("{}={rendered}", param_key_label(key)));
        if parts.len() >= 12 {
            break;
        }
    }
    let joined = parts.join("、");
    if joined.chars().count() > 240 {
        let mut cut: String = joined.chars().take(240).collect();
        cut.push('…');
        cut
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::{attach_status, labelled, main_status};
    use crate::schema::{Attachment, MainComponent};
    use serde_json::Map;
    use std::collections::HashSet;

    /// 运行时 describe() 的 ribbon 必须与 plugin.json 完全一致（含顺序），
    /// 否则宿主会拒绝所有入口：ui-provider.describe differs from the manifest。
    #[test]
    fn declarations_ribbon_matches_manifest() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../plugin.json")).unwrap();
        let declared = &manifest["runtime"]["ui"];
        let actual = super::declarations();

        assert_eq!(
            actual.ui_version as u64,
            declared["ui_version"].as_u64().unwrap()
        );
        assert_eq!(actual.panels[0].id, "vessel");

        let expected: Vec<Vec<Vec<String>>> = declared["workspaces"][0]["ribbon"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tab| {
                tab["groups"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|group| {
                        group["entries"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|entry| entry.as_str().unwrap().to_string())
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let from_component: Vec<Vec<Vec<String>>> = actual.workspaces[0]
            .ribbon
            .iter()
            .map(|tab| {
                tab.groups
                    .iter()
                    .map(|group| group.entries.iter().cloned().collect())
                    .collect()
            })
            .collect();
        assert_eq!(from_component, expected);
    }

    #[test]
    fn detail_name_leads_with_row_id() {
        assert_eq!(
            labelled("shell_1", "SHELL_DN2400_c5"),
            "shell_1 · SHELL_DN2400_c5"
        );
        assert_eq!(labelled("shell_1", ""), "shell_1");
        assert_eq!(labelled("shell_1", "shell_1"), "shell_1");
    }

    fn mc(id: &str, comp: &str) -> MainComponent {
        MainComponent {
            id: id.into(),
            kind: "shell".into(),
            component: comp.into(),
            params: Map::new(),
            extra: Map::new(),
        }
    }

    fn att(id: &str, parent: Option<&str>, comp: Option<&str>) -> Attachment {
        Attachment {
            id: id.into(),
            kind: "nozzle_manhole".into(),
            parent_id: parent.map(str::to_string),
            component: comp.map(str::to_string),
            params: Map::new(),
            extra: Map::new(),
        }
    }

    #[test]
    fn reconciliation_flags_deleted_and_orphan_components() {
        let mains = vec![mc("shell_1", "SHELL_1"), mc("shell_2", "SHELL_2")];
        let mut live = HashSet::new();
        live.insert("SHELL_1".to_string());
        live.insert("NOZZLE_1".to_string());

        assert_eq!(main_status(&mains[0], Some(&live)), "主构件");
        assert_eq!(main_status(&mains[1], Some(&live)), "模型已删");

        let ok_att = att("n1", Some("shell_1"), Some("NOZZLE_1"));
        assert_eq!(attach_status(&ok_att, &mains, Some(&live)), "附属件");

        let orphan_missing = att("n2", Some("shell_9"), Some("NOZZLE_1"));
        assert_eq!(
            attach_status(&orphan_missing, &mains, Some(&live)),
            "孤儿(父件缺失)"
        );

        let orphan_deleted = att("n3", Some("shell_2"), Some("NOZZLE_1"));
        assert_eq!(
            attach_status(&orphan_deleted, &mains, Some(&live)),
            "孤儿(父件已删)"
        );

        let att_deleted = att("n4", Some("shell_1"), Some("NOZZLE_GONE"));
        assert_eq!(attach_status(&att_deleted, &mains, Some(&live)), "模型已删");
    }

    #[test]
    fn topology_receipt_requires_live_geometry() {
        use crate::craft::plugin::types::Value as PanelValue;
        use crate::error::failed;
        use crate::schema::Document;
        use crate::store;
        use serde_json::json;
        use std::collections::HashMap;

        let mut doc = Document::default();
        let mut shell = mc("shell_1", "SHELL_1");
        shell.params.insert("length_mm".into(), json!(3000.0));
        doc.assembly_mut().main_components.push(shell);
        let status = |live| {
            let row = super::project(&doc, live, &HashMap::new())
                .into_iter()
                .find(|row| row.path == "/receipts/0/status")
                .unwrap();
            let PanelValue::Text(status) = row.value else {
                panic!("缺少凭证状态")
            };
            status
        };
        let live = store::with_test_commands(
            |name, _| Err(failed(name, "组件查询超限")),
            super::live_component_names,
        );
        assert_eq!(status(live.as_ref()), "⚠️ 未核验");
        let missing = HashSet::new();
        assert_eq!(status(Some(&missing)), "❌ 违背");
        let present = HashSet::from(["SHELL_1".to_string()]);
        assert_eq!(status(Some(&present)), "✅ 通过");
    }

    #[test]
    fn engineering_metrics_estimates_volume_area_and_mass() {
        use super::estimate_metrics;
        use crate::schema::Document;
        use serde_json::json;

        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN2000_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 4000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });

        let m = estimate_metrics(&doc);
        assert!((m.total_length_mm - 4000.0).abs() < 1e-6);
        // V = pi * 1^2 * 4 = 12.56637 m3
        assert!((m.volume_m3 - 4.0 * std::f64::consts::PI).abs() < 1e-3);
        // A = pi * 2 * 4 = 25.1327 m2
        assert!((m.inner_area_m2 - 8.0 * std::f64::consts::PI).abs() < 1e-3);
        // M = pi * (1.01^2 - 1^2) * 4 * 7850 = 1982.89 kg
        assert!((m.metal_kg - 1982.89).abs() < 1.0);
    }

    #[test]
    fn measured_body_overrides_parametric_mass_and_computes_cg() {
        use super::{estimate_metrics_with_measured, parse_measure_reply};
        use crate::schema::Document;
        use serde_json::json;

        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN2000_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 4000.0,
                "material": "Q345R",
                "body": "SHELL_Body_1"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let reply = json!({
            "bodies": [{
                "name": "SHELL_Body_1",
                "volume": 2.0e8,
                "surface_area": 5.0e7,
                "centroid": [2000.0, 0.0, 0.0]
            }]
        });
        let measured = parse_measure_reply(&["SHELL_Body_1".into()], &reply);
        let m = estimate_metrics_with_measured(&doc, &measured);
        assert_eq!(m.measured_bodies, 1);
        assert_eq!(m.total_bodies, 1);
        // 2.0e8 mm3 * 1e-9 * 7850 = 1570.0 kg
        assert!((m.metal_kg - 1570.0).abs() < 1e-6);
        assert_eq!(m.cg_mm, Some([2000.0, 0.0, 0.0]));
    }

    #[test]
    fn mass_chart_buckets_and_layout_contains_chart() {
        use super::{declarations, project};
        use crate::craft::plugin::types::Value as Cell;
        use crate::craft::plugin::ui::Widget;
        use crate::schema::Document;
        use serde_json::json;
        use std::collections::HashMap;

        let decl = declarations();
        let has_chart = decl.panels[0]
            .layout
            .nodes
            .iter()
            .any(|n| matches!(n.widget, Widget::Chart(_)));
        assert!(has_chart, "vessel_panel.json 应包含质量分布柱状图节点");

        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN2000_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 4000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let data = project(&doc, None, &HashMap::new());
        let shell_y = data
            .iter()
            .find(|d| d.path == "/chart/mass/y/0")
            .and_then(|d| match d.value {
                Cell::Number(v) => Some(v),
                _ => None,
            })
            .unwrap_or(0.0);
        assert!((shell_y - 1982.89).abs() < 1.0);
    }

    #[test]
    fn form_target_maps_components_to_entries() {
        use super::form_target_for_row;
        use crate::schema::Document;
        use serde_json::json;

        let mut doc = Document::default();
        let asm_id = doc.assembly_mut().id.clone();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params:
                json!({ "diameter_mm": 2000.0, "nominal_thickness_mm": 12.0, "length_mm": 4000.0 })
                    .as_object()
                    .cloned()
                    .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "tb_1".into(),
            kind: "tube_bundle".into(),
            parent_id: Some("shell_1".into()),
            component: Some("TB_1".into()),
            params: json!({ "tube_od_mm": 25.0 }).as_object().cloned().unwrap(),
            extra: Map::new(),
        });

        let (asm_entry, _) = form_target_for_row(&doc, &asm_id).unwrap();
        assert_eq!(asm_entry, "pv-tech-spec");

        let (sh_entry, sh_p) = form_target_for_row(&doc, "shell_1").unwrap();
        assert_eq!(sh_entry, "insert-shell");
        assert_eq!(sh_p["diameter_mm"], json!(2000.0));

        let (tb_entry, tb_p) = form_target_for_row(&doc, "tb_1").unwrap();
        assert_eq!(tb_entry, "insert-tube-bundle");
        assert_eq!(tb_p["parent_id"], json!("shell_1"));
    }
}
