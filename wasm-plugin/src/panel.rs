//! 停靠面板：布局单一来源于 `layouts/vessel_panel.json`（manifest 与运行时 describe 共用），
//! 运行时只负责往绑定路径写数据。

use crate::schema::Document;
use crate::store;
use crate::craft::plugin::ui::{
    self, ButtonSpec, Column, Datum, Declarations, DockZone, Layout, Node, PanelSpec,
    SelectionMode, Tab, TableSpec, Widget, WorkspaceSpec,
};
use crate::craft::plugin::types::{PluginError, Value as Cell};
use serde::Deserialize;
use serde_json::json;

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
                        entries: vec!["insert-shell".into(), "insert-head".into()],
                    }],
                },
                ui::RibbonTab {
                    name: "附属件".into(),
                    groups: vec![
                        ui::RibbonGroup {
                            name: "管口".into(),
                            entries: vec!["insert-nozzle".into()],
                        },
                        ui::RibbonGroup {
                            name: "补强圈".into(),
                            entries: vec!["insert-repad".into()],
                        },
                        ui::RibbonGroup {
                            name: "支座".into(),
                            entries: vec!["insert-support".into()],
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

fn spec_of(kind: &str, params: &serde_json::Map<String, serde_json::Value>) -> String {
    let g = |k: &str| params.get(k).and_then(|v| v.as_f64());
    match kind {
        "shell" => format!(
            "DN{:.0} × δ{:.0} × {:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0),
            g("length_mm").unwrap_or(0.0)
        ),
        "elliptical_head" => format!(
            "EHA DN{:.0} × δ{:.0}",
            g("diameter_mm").unwrap_or(0.0),
            g("nominal_thickness_mm").unwrap_or(0.0)
        ),
        "nozzle_manhole" => format!(
            "{} DN{:.0} ∠{:.0}°",
            params.get("tag").and_then(|v| v.as_str()).unwrap_or("N?"),
            g("dn").unwrap_or(0.0),
            g("angle_deg").unwrap_or(0.0)
        ),
        "repad" => format!(
            "补强圈 DN{:.0} × δ{:.0} ∠{:.0}°",
            g("repad_od_mm").unwrap_or(0.0),
            g("thickness_mm").unwrap_or(0.0),
            g("angle_deg").unwrap_or(0.0)
        ),
        "saddle" => format!(
            "{} {} A={:.0}",
            params
                .get("saddle_type")
                .and_then(|v| v.as_str())
                .unwrap_or("BI"),
            match params.get("end_kind").and_then(|v| v.as_str()) {
                Some("sliding") => "滑动",
                _ => "固定",
            },
            g("a_mm").unwrap_or(0.0)
        ),
        _ => String::new(),
    }
}

/// 把当前文档投影到面板：三层树 + 汇总结论。
pub fn refresh() -> Result<(), PluginError> {
    let snap = store::load()?;
    let Some(doc) = snap.document else {
        let mut data = vec![
            text("/status/message".into(), "无 so-pv 数据：点「初始化」建立 Schema v2，或点「筒节」直接开始"),
            int("/summary/schema_version".into(), 0),
            int("/summary/data_revision".into(), 0),
            int("/summary/main_count".into(), 0),
            int("/summary/attach_count".into(), 0),
            int("/summary/weld_count".into(), 0),
        ];
        data.push(text("/tree/0/id".into(), "empty"));
        data.push(text("/tree/0/label".into(), "尚未建立设备数据"));
        data.push(text("/tree/0/type".into(), "—"));
        data.push(text("/tree/0/spec".into(), ""));
        data.push(text("/tree/0/status".into(), "只读"));
        data.push(int("/tree/0/indent".into(), 0));
        ui::set_data(PANEL_ID, &data)?;
        return Ok(());
    };
    ui::set_data(PANEL_ID, &project(&doc))?;
    Ok(())
}

fn project(doc: &Document) -> Vec<Datum> {
    let assembly = doc.assembly();
    let mut data = vec![
        int("/summary/schema_version".into(), doc.schema_version as u64),
        int("/summary/data_revision".into(), doc.data_revision),
        int(
            "/summary/main_count".into(),
            assembly.map(|a| a.main_components.len() as u64).unwrap_or(0),
        ),
        int(
            "/summary/attach_count".into(),
            assembly.map(|a| a.attachments.len() as u64).unwrap_or(0),
        ),
        int(
            "/summary/weld_count".into(),
            assembly.map(|a| a.welds.len() as u64).unwrap_or(0),
        ),
        text(
            "/status/message".into(),
            format!(
                "{} · {} · 类别 {}",
                doc.tech_spec.vessel_name,
                doc.tech_spec.design_code,
                if doc.tech_spec.vessel_category.is_empty() {
                    "未评定"
                } else {
                    &doc.tech_spec.vessel_category
                }
            ),
        ),
    ];

    let mut row = 0usize;
    if let Some(a) = assembly {
        data.push(text(format!("/tree/{row}/id"), a.id.clone()));
        data.push(text(format!("/tree/{row}/label"), a.name.clone()));
        data.push(text(format!("/tree/{row}/type"), a.orientation.clone()));
        data.push(text(format!("/tree/{row}/spec"), format!("{} 件", a.main_components.len())));
        data.push(text(format!("/tree/{row}/status"), "装配点"));
        data.push(int(format!("/tree/{row}/indent"), 0));
        row += 1;

        for c in &a.main_components {
            data.push(text(format!("/tree/{row}/id"), c.id.clone()));
            data.push(text(format!("/tree/{row}/label"), c.component.clone()));
            data.push(text(format!("/tree/{row}/type"), c.kind.clone()));
            data.push(text(format!("/tree/{row}/spec"), spec_of(&c.kind, &c.params)));
            data.push(text(format!("/tree/{row}/status"), "主构件"));
            data.push(int(format!("/tree/{row}/indent"), 1));
            row += 1;
        }
        for t in &a.attachments {
            data.push(text(format!("/tree/{row}/id"), t.id.clone()));
            data.push(text(format!("/tree/{row}/label"), t.id.clone()));
            data.push(text(format!("/tree/{row}/type"), t.kind.clone()));
            data.push(text(format!("/tree/{row}/spec"), spec_of(&t.kind, &t.params)));
            data.push(text(
                format!("/tree/{row}/status"),
                if t.parent_id.is_none() { "整机级" } else { "附属件" },
            ));
            data.push(int(format!("/tree/{row}/indent"), 2));
            row += 1;
        }
    }
    data
}

/// 面板行点击 → 打开原命令表单（不回填历史几何引用）。
pub fn open_row_form(row_id: &str) -> Result<(), PluginError> {
    let snap = store::load()?;
    let Some(doc) = snap.document else {
        return Err(crate::error::invalid("row", "当前设计还没有 so-pv 数据"));
    };
    let Some(assembly) = doc.assembly() else {
        return Err(crate::error::invalid("row", "装配点缺失"));
    };
    for c in &assembly.main_components {
        if c.id == row_id {
            let mut params = json!({ "if_revision": doc.data_revision });
            if let Some(obj) = params.as_object_mut() {
                for (k, v) in &c.params {
                    if k.starts_with("param_") || k == "body" || k == "component_name" || k == "start_x_mm" {
                        continue;
                    }
                    obj.insert(k.clone(), v.clone());
                }
            }
            let entry = match c.kind.as_str() {
                "shell" => "insert-shell",
                "elliptical_head" => "insert-head",
                other => {
                    return Err(crate::error::invalid(
                        "row",
                        format!("{other} 的表单回改将在后续增量交付"),
                    ))
                }
            };
            return crate::craft::plugin::forms::open(entry, &params.to_string());
        }
    }
    for t in &assembly.attachments {
        if t.id == row_id {
            let entry = match t.kind.as_str() {
                "saddle" => "insert-support",
                "repad" => "insert-repad",
                "nozzle_manhole" => "insert-nozzle",
                other => {
                    return Err(crate::error::invalid(
                        "row",
                        format!("{other} 的表单回改将在后续增量交付"),
                    ))
                }
            };
            let mut params = json!({ "if_revision": doc.data_revision });
            if let Some(obj) = params.as_object_mut() {
                for (k, v) in &t.params {
                    if k == "body"
                        || k == "component_name"
                        || k == "abs_x_mm"
                        || k == "opening"
                        || k == "representation"
                        || k == "axial_ref"
                        || k == "axial_pos_mm"
                    {
                        continue;
                    }
                    obj.insert(k.clone(), v.clone());
                }
                if let Some(p) = t.parent_id.clone() {
                    obj.insert("parent_id".into(), json!(p));
                }
            }
            return crate::craft::plugin::forms::open(entry, &params.to_string());
        }
    }
    Err(crate::error::invalid("row", format!("未找到构件 {row_id}")))
}
