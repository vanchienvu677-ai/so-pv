//! 停靠面板：布局单一来源于 `layouts/vessel_panel.json`（manifest 与运行时 describe 共用），
//! 运行时只负责往绑定路径写数据。

use crate::catalog;
use crate::craft::plugin::types::{PluginError, Value as Cell};
use crate::craft::plugin::ui::{
    self, ButtonSpec, Column, Datum, Declarations, DockZone, Layout, Node, PanelSpec,
    SelectionMode, Tab, TableSpec, Widget, WorkspaceSpec,
};
use crate::schema::{Attachment, Document, MainComponent};
use crate::store;
use crate::topology;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::f64::consts::PI;

pub const PANEL_ID: &str = "vessel";
const LAYOUT_JSON: &str = include_str!("../../layouts/vessel_panel.json");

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
    Table(TableFile),
    Text(String),
    EmptyState(String),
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
        WidgetFile::Text(s) => Widget::Text(s),
        WidgetFile::EmptyState(s) => Widget::EmptyState(s),
    }
}

/// 与 manifest `runtime.ui` 保持一致的运行时声明。
/// 面板布局来自同一个 JSON 文件，避免两处手改漂移。
pub fn declarations() -> Declarations {
    let parsed: LayoutFile = serde_json::from_str(LAYOUT_JSON).expect("布局文件必须是合法 JSON");
    let nodes: Vec<Node> = parsed
        .nodes
        .into_iter()
        .map(|n| Node {
            widget: convert_widget(n.widget),
        })
        .collect();

    Declarations {
        ui_version: 1,
        panels: vec![PanelSpec {
            id: PANEL_ID.into(),
            title: "压力容器".into(),
            zones: vec![DockZone::Right, DockZone::Bottom],
            layout: Layout {
                root: parsed.root,
                nodes,
            },
        }],
        workspaces: vec![WorkspaceSpec {
            id: "vessel".into(),
            name: "压力容器".into(),
            icon: "ws_design".into(),
            applies_to: vec![ui::DesignKind::Part, ui::DesignKind::Assembly],
            ribbon: vec![
                ui::RibbonTab {
                    name: "开始".into(),
                    groups: vec![
                        ui::RibbonGroup {
                            name: "设备".into(),
                            entries: vec!["pv-init".into(), "pv-selfcheck".into()],
                        },
                        ui::RibbonGroup {
                            name: "串联".into(),
                            entries: vec!["pv-sync".into()],
                        },
                    ],
                },
                ui::RibbonTab {
                    name: "主构件".into(),
                    groups: vec![ui::RibbonGroup {
                        name: "主构件".into(),
                        entries: vec![
                            "insert-shell".into(),
                            "insert-head".into(),
                            "insert-cone".into(),
                            "insert-dished-head".into(),
                            "insert-spherical-head".into(),
                            "insert-flat-head".into(),
                        ],
                    }],
                },
                ui::RibbonTab {
                    name: "附属件".into(),
                    groups: vec![
                        ui::RibbonGroup {
                            name: "管口与人孔".into(),
                            entries: vec!["insert-nozzle".into(), "insert-manhole".into()],
                        },
                        ui::RibbonGroup {
                            name: "补强与加强".into(),
                            entries: vec!["insert-repad".into(), "insert-stiffener".into()],
                        },
                        ui::RibbonGroup {
                            name: "支座".into(),
                            entries: vec![
                                "insert-support".into(),
                                "insert-vertical-support".into(),
                            ],
                        },
                        ui::RibbonGroup {
                            name: "工艺件与附件".into(),
                            entries: vec![
                                "insert-coil".into(),
                                "insert-internal".into(),
                                "insert-accessory".into(),
                                "insert-vessel-flange".into(),
                            ],
                        },
                    ],
                },
            ],
            panels: vec![(DockZone::Right, vec![PANEL_ID.to_string()])],
            builtin_panels: vec!["browser".into()],
            on_enter: Some("pv-ws-enter".into()),
            on_exit: Some("pv-ws-exit".into()),
        }],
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
        "demister" => "丝网除沫器",
        "impingement_plate" => "防冲板",
        "vortex_breaker" => "防涡板",
        "packing_support" => "填料格栅",
        "insulation_ring" => "保温支撑圈",
        "lifting_lug" => "吊耳",
        "nameplate" => "铭牌支架",
        "earthing_lug" => "接地板",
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
        "nozzle_manhole" => format!(
            "{} DN{:.0} ∠{:.0}° X={:.0}",
            params.get("tag").and_then(|v| v.as_str()).unwrap_or("N?"),
            g("dn").unwrap_or(0.0),
            g("angle_deg").unwrap_or(0.0),
            g("abs_x_mm").unwrap_or(0.0)
        ),
        "repad" => format!(
            "Ø{:.0} × L{:.0} × δ{:.0} ∠{:.0}°",
            g("repad_od_mm").unwrap_or(0.0),
            g("pad_width_mm").unwrap_or(0.0),
            g("thickness_mm").unwrap_or(0.0),
            g("angle_deg").unwrap_or(0.0)
        ),
        "stiffener_ring" => format!(
            "{} {:.0}×{:.0} X={:.0}",
            params
                .get("profile_type")
                .and_then(|v| v.as_str())
                .unwrap_or("tee"),
            g("web_height_mm").unwrap_or(0.0),
            g("web_thickness_mm").unwrap_or(0.0),
            g("abs_x_mm").unwrap_or(0.0)
        ),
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
            params
                .get("support_type")
                .and_then(|v| v.as_str())
                .unwrap_or("ear_lug"),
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
            params.get("placement").and_then(|v| v.as_str()).unwrap_or("internal"),
            g("coil_diameter_mm").unwrap_or(0.0),
            g("turns").unwrap_or(0.0)
        ),
        "demister" => format!("HG/T 21618 Ø{:.0}×{:.0}", g("diameter_mm").unwrap_or(0.0), g("height_mm").unwrap_or(100.0)),
        "impingement_plate" => format!("Ø{:.0}×δ{:.0}", g("diameter_mm").unwrap_or(0.0), g("thickness_mm").unwrap_or(10.0)),
        "vortex_breaker" => format!("{:.0}×{:.0}", g("diameter_mm").unwrap_or(0.0), g("height_mm").unwrap_or(120.0)),
        "packing_support" => format!("Ø{:.0}×{:.0}", g("diameter_mm").unwrap_or(0.0), g("height_mm").unwrap_or(50.0)),
        "insulation_ring" => format!("宽{:.0}×δ{:.0}", g("ring_width_mm").unwrap_or(65.0), g("thickness_mm").unwrap_or(6.0)),
        "dished_head" => format!("THA DN{:.0} × δ{:.0}", g("diameter_mm").unwrap_or(0.0), g("nominal_thickness_mm").unwrap_or(0.0)),
        "vessel_flange" => format!("{} DN{:.0}", params.get("standard").and_then(|v| v.as_str()).unwrap_or("NB/T 47023"), g("dn").unwrap_or(0.0)),
        "sight_glass" => format!("HG/T 21620 DN{:.0}", g("dn").unwrap_or(80.0)),
        "level_gauge" => format!("L={:.0} DN{:.0}", g("center_distance_mm").unwrap_or(800.0), g("dn").unwrap_or(20.0)),
        "earthing_lug" => format!("50×50×8 ∠{:.0}°", g("angle_deg").unwrap_or(0.0)),
        _ => String::new(),
    }
}

/// 基于参数化几何尺寸估算工程量（总长、理论内容积 m³、内表面积 m²、金属重 kg）。
#[derive(Debug, Default, PartialEq)]
struct EngineeringMetrics {
    total_length_mm: f64,
    volume_m3: f64,
    inner_area_m2: f64,
    metal_kg: f64,
}

fn inner_diameter_mm(params: &serde_json::Map<String, serde_json::Value>) -> f64 {
    let d = params
        .get("diameter_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let t = params
        .get("nominal_thickness_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let basis = params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    if basis.eq_ignore_ascii_case("OD") {
        (d - 2.0 * t).max(0.0)
    } else {
        d.max(0.0)
    }
}

fn estimate_metrics(doc: &Document) -> EngineeringMetrics {
    let Some(a) = doc.assembly() else {
        return EngineeringMetrics::default();
    };
    let mut m = EngineeringMetrics::default();
    if let Ok(slots) = topology::layout(&a.main_components) {
        if let (Some(first), Some(last)) = (
            slots.iter().map(|s| s.start_mm).reduce(f64::min),
            slots.iter().map(|s| s.end_mm()).reduce(f64::max),
        ) {
            m.total_length_mm = (last - first).max(0.0);
        }
    }

    // 2:1 标准椭圆封头表面积因子：1 + ln(2 + sqrt(3)) / (2*sqrt(3)) ≈ 1.380173
    const ELL_AREA_FACTOR: f64 = 1.380_172_998;

    for c in &a.main_components {
        let di = inner_diameter_mm(&c.params);
        let ri = di / 2.0;
        let t = c
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let ro = ri + t;
        let rho = catalog::density_kg_m3(
            c.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );

        match c.kind.as_str() {
            "shell" => {
                let len = c
                    .params
                    .get("length_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                m.volume_m3 += PI * ri * ri * len * 1e-9;
                m.inner_area_m2 += PI * di * len * 1e-6;
                let metal_mm3 = PI * (ro * ro - ri * ri) * len;
                m.metal_kg += metal_mm3 * 1e-9 * rho;
            }
            "elliptical_head" => {
                let h2 = c
                    .params
                    .get("straight_flange_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(40.0);
                let bi = di / 4.0;
                let bo = bi + t;
                let v_in_mm3 = (2.0 / 3.0) * PI * ri * ri * bi + PI * ri * ri * h2;
                let v_out_mm3 = (2.0 / 3.0) * PI * ro * ro * bo + PI * ro * ro * h2;
                m.volume_m3 += v_in_mm3 * 1e-9;
                m.inner_area_m2 += (PI * ri * ri * ELL_AREA_FACTOR + PI * di * h2) * 1e-6;
                m.metal_kg += (v_out_mm3 - v_in_mm3).max(0.0) * 1e-9 * rho;
            }
            "spherical_head" => {
                let h2 = c
                    .params
                    .get("straight_flange_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(25.0);
                let v_in_mm3 = (2.0 / 3.0) * PI * ri.powi(3) + PI * ri * ri * h2;
                let v_out_mm3 = (2.0 / 3.0) * PI * ro.powi(3) + PI * ro * ro * h2;
                m.volume_m3 += v_in_mm3 * 1e-9;
                m.inner_area_m2 += (2.0 * PI * ri * ri + PI * di * h2) * 1e-6;
                m.metal_kg += (v_out_mm3 - v_in_mm3).max(0.0) * 1e-9 * rho;
            }
            "dished_head" => {
                let h2 = c.params.get("straight_flange_mm").and_then(|v| v.as_f64()).unwrap_or(25.0);
                let hi = di * 0.1938;
                let v_in = PI * hi * (3.0 * ri * ri + hi * hi) / 6.0 + PI * ri * ri * h2;
                let v_out = PI * (hi + t) * (3.0 * ro * ro + (hi + t).powi(2)) / 6.0 + PI * ro * ro * h2;
                m.volume_m3 += v_in * 1e-9;
                m.inner_area_m2 += (PI * (ri * ri + hi * hi) + PI * di * h2) * 1e-6;
                m.metal_kg += (v_out - v_in).max(0.0) * 1e-9 * rho;
            }
            "flat_head" => {
                let thk = c
                    .params
                    .get("thickness_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(t);
                let ro_flat = ri + thk;
                m.inner_area_m2 += PI * ri * ri * 1e-6;
                m.metal_kg += PI * ro_flat * ro_flat * thk * 1e-9 * rho;
            }
            "cone" => {
                let basis = c
                    .params
                    .get("diameter_basis")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ID");
                let dl = c.params.get("large_diameter_mm").and_then(|v| v.as_f64()).unwrap_or(di);
                let ds = c.params.get("small_diameter_mm").and_then(|v| v.as_f64()).unwrap_or(di * 0.5);
                let r_li = if basis.eq_ignore_ascii_case("OD") { (dl - 2.0 * t).max(0.0) / 2.0 } else { dl / 2.0 };
                let r_si = if basis.eq_ignore_ascii_case("OD") { (ds - 2.0 * t).max(0.0) / 2.0 } else { ds / 2.0 };
                let r_lo = r_li + t;
                let r_so = r_si + t;
                let len = c.params.get("length_mm").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let v_in = (PI * len / 3.0) * (r_li * r_li + r_li * r_si + r_si * r_si);
                let v_out = (PI * len / 3.0) * (r_lo * r_lo + r_lo * r_so + r_so * r_so);
                let slant = ((r_li - r_si).powi(2) + len * len).sqrt();
                m.volume_m3 += v_in * 1e-9;
                m.inner_area_m2 += PI * (r_li + r_si) * slant * 1e-6;
                m.metal_kg += (v_out - v_in).max(0.0) * 1e-9 * rho;
            }
            _ => {}
        }
    }

    for att in &a.attachments {
        let rho = catalog::density_kg_m3(
            att.params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("Q345R"),
        );
        match att.kind.as_str() {
            "nozzle_manhole" => {
                let od = att
                    .params
                    .get("pipe_od_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let wall = att
                    .params
                    .get("pipe_thickness_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let len = att
                    .params
                    .get("projection_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    + att
                        .params
                        .get("inner_protrusion_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                let r_out = od / 2.0;
                let r_in = (r_out - wall).max(0.0);
                let metal_mm3 = PI * (r_out * r_out - r_in * r_in) * len;
                m.metal_kg += metal_mm3 * 1e-9 * rho;
            }
            "repad" => {
                let d_pad = att
                    .params
                    .get("repad_od_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let t_pad = att
                    .params
                    .get("thickness_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                // 环面积约按 0.75 * pi * (D/2)^2 估算（扣减典型接管孔）
                let metal_mm3 = 0.75 * PI * (d_pad / 2.0).powi(2) * t_pad;
                m.metal_kg += metal_mm3 * 1e-9 * rho;
            }
            "saddle" => {
                let width = att
                    .params
                    .get("saddle_width_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let web_t = att
                    .params
                    .get("web_thickness_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let base_t = att
                    .params
                    .get("base_plate_thickness_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let base_w = att
                    .params
                    .get("base_width_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let h = att
                    .params
                    .get("center_height_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let r_shell = att
                    .params
                    .get("shell_od_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    / 2.0;
                let approx_h = (h - r_shell * 0.7).max(100.0);
                let v_base = base_w * base_t * width;
                let v_webs = 2.0 * (base_w * 0.7) * approx_h * web_t;
                m.metal_kg += (v_base + v_webs) * 1e-9 * rho;
            }
            "stiffener_ring" => {
                let r_shell = att.params.get("shell_od_mm").and_then(|v| v.as_f64()).unwrap_or(2000.0) / 2.0;
                let web_h = att.params.get("web_height_mm").and_then(|v| v.as_f64()).unwrap_or(100.0);
                let web_t = att.params.get("web_thickness_mm").and_then(|v| v.as_f64()).unwrap_or(10.0);
                let flg_w = att.params.get("flange_width_mm").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let flg_t = att.params.get("flange_thickness_mm").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let area_sec = web_h * web_t + flg_w * flg_t;
                let circ = 2.0 * PI * (r_shell + web_h * 0.5);
                m.metal_kg += area_sec * circ * 1e-9 * rho;
            }
            "vertical_support" => {
                let stype = att.params.get("support_type").and_then(|v| v.as_str()).unwrap_or("");
                match stype {
                    "skirt" => {
                        let r_shell = att.params.get("shell_od_mm").and_then(|v| v.as_f64()).unwrap_or(2000.0) / 2.0;
                        let sk_len = att.params.get("skirt_length_mm").and_then(|v| v.as_f64()).unwrap_or(2000.0);
                        let sk_t = att.params.get("skirt_thickness_mm").and_then(|v| v.as_f64()).unwrap_or(12.0);
                        let br_w = att.params.get("base_ring_width_mm").and_then(|v| v.as_f64()).unwrap_or(180.0);
                        let br_t = att.params.get("base_ring_thickness_mm").and_then(|v| v.as_f64()).unwrap_or(28.0);
                        let v_cyl = 2.0 * PI * (r_shell - sk_t * 0.5).max(50.0) * sk_t * sk_len;
                        let v_ring = 2.0 * PI * r_shell * br_w * br_t;
                        m.metal_kg += (v_cyl + v_ring) * 1e-9 * rho;
                    }
                    "ear_lug" => {
                        let count = att.params.get("count").and_then(|v| v.as_f64()).unwrap_or(4.0);
                        let model = att.params.get("ear_model").and_then(|v| v.as_str()).unwrap_or("B6");
                        let dims = catalog::ear_lug_dims(model);
                        let v_one = dims.base_width_mm * dims.base_depth_mm * dims.base_thk_mm
                            + 2.0 * dims.height_mm * dims.base_depth_mm * 0.6 * dims.web_thk_mm
                            + (dims.base_width_mm + 70.0) * (dims.height_mm + 80.0) * dims.pad_thk_mm;
                        m.metal_kg += count * v_one * 1e-9 * rho;
                    }
                    "leg" => {
                        let count = att.params.get("count").and_then(|v| v.as_f64()).unwrap_or(4.0);
                        let od = att.params.get("leg_od_mm").and_then(|v| v.as_f64()).unwrap_or(114.3);
                        let len = att.params.get("leg_length_mm").and_then(|v| v.as_f64()).unwrap_or(1200.0);
                        let wall = 6.0_f64;
                        let r_o = od / 2.0;
                        let r_i = (r_o - wall).max(0.0);
                        m.metal_kg += count * PI * (r_o * r_o - r_i * r_i) * len * 1e-9 * rho;
                    }
                    _ => {}
                }
            }
            "heating_coil" => {
                let d_coil = att.params.get("coil_diameter_mm").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let tube_od = att.params.get("tube_od_mm").and_then(|v| v.as_f64()).unwrap_or(57.0);
                let turns = att.params.get("turns").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let wall = 3.5_f64;
                let r_o = tube_od / 2.0;
                let r_i = (r_o - wall).max(0.0);
                let len = PI * d_coil * turns;
                m.metal_kg += PI * (r_o * r_o - r_i * r_i) * len * 1e-9 * rho;
            }
            "lifting_lug" => {
                let load_t = att.params.get("load_ton").and_then(|v| v.as_f64()).unwrap_or(5.0);
                let dims = catalog::lifting_lug_dims(load_t);
                let vol = dims.width_mm * dims.height_mm * dims.thickness_mm
                    + dims.pad_width_mm * dims.pad_width_mm * 0.5 * dims.pad_thk_mm;
                m.metal_kg += vol * 1e-9 * rho;
            }
            "insulation_ring" => {
                let w = att.params.get("ring_width_mm").and_then(|v| v.as_f64()).unwrap_or(65.0);
                let t_r = att.params.get("thickness_mm").and_then(|v| v.as_f64()).unwrap_or(6.0);
                m.metal_kg += 2.0 * PI * 1000.0 * w * t_r * 1e-9 * rho;
            }
            _ => {}
        }
    }

    m
}

/// 查询当前设计中真实存在的组件名集合（只含有实体的非根组件）；
/// 失败时返回 None（降级为仅按 storage 显示）。
fn live_component_names() -> Option<HashSet<String>> {
    let reply = store::cmd(
        "component.list",
        json!({ "compact": true, "bodies": true }),
    )
    .ok()?;
    let arr = reply.get("components")?.as_array()?;
    let mut set = HashSet::with_capacity(arr.len());
    for item in arr {
        // 根组件（parent 为 null / 无实体）不算构件。
        if item.get("parent").map(|p| p.is_null()).unwrap_or(true) {
            continue;
        }
        let has_bodies = item
            .get("bodies")
            .and_then(|v| v.as_array())
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        if !has_bodies {
            continue;
        }
        if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
            set.insert(name.to_string());
        }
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
fn push_unmanaged_rows(
    data: &mut Vec<Datum>,
    start_row: usize,
    unmanaged: &[String],
) -> usize {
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

pub fn refresh() -> Result<(), PluginError> {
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
    ui::set_data(PANEL_ID, &project(&doc, live.as_ref()))?;
    Ok(())
}

fn project(doc: &Document, live: Option<&HashSet<String>>) -> Vec<Datum> {
    let assembly = doc.assembly();
    let metrics = estimate_metrics(doc);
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
        data.push(text(format!("/tree/{row}/type"), a.orientation.clone()));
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
                let ax = t
                    .params
                    .get("abs_x_mm")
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

    let issue_note = if issue_count > 0 {
        format!("存在 {issue_count} 项模型异常")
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

    data.push(text(
        "/status/message".into(),
        format!(
            "{} · {} · 总长 {:.0}mm · {:.2}m³ · {:.1}kg · {issue_note}{unmanaged_note}",
            doc.tech_spec.vessel_name,
            doc.tech_spec.design_code,
            metrics.total_length_mm,
            metrics.volume_m3,
            metrics.metal_kg,
        ),
    ));
    data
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
                &format!("{} 件主构件 · {} 件附属件", a.main_components.len(), a.attachments.len()),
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
                if a.name.is_empty() { "装配点" } else { a.name.as_str() },
                &params_summary(&c.params),
                main_status(c, live.as_ref()),
            );
        } else if let Some(t) = a.attachments.iter().find(|t| t.id == row_id) {
            found = true;
            let parent = t
                .parent_id
                .as_deref()
                .unwrap_or("整机级（不挂靠主构件）");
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

fn push_detail(    data: &mut Vec<Datum>,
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

/// 参数一栏的紧凑摘要：`k=v` 用顿号连接，最多 12 项、240 字。
fn params_summary(params: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut parts = Vec::new();
    for (key, value) in params {
        if value.is_null() {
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
        parts.push(format!("{key}={rendered}"));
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

        assert_eq!(actual.ui_version as u64, declared["ui_version"].as_u64().unwrap());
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
        assert_eq!(labelled("shell_1", "SHELL_DN2400_c5"), "shell_1 · SHELL_DN2400_c5");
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
}
