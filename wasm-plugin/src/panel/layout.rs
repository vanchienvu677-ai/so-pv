//! 停靠面板布局声明与 Manifest Ribbon 解析。

use super::PANEL_ID;
use crate::craft::plugin::ui::{
    self, ButtonSpec, Column, Declarations, DockZone, Layout, Node, PanelSpec, SelectionMode, Tab,
    TableSpec, Widget, WorkspaceSpec,
};
use serde::Deserialize;

const LAYOUT_JSON: &str = include_str!("../../../layouts/vessel_panel.json");
const MANIFEST_JSON: &str = include_str!("../../../plugin.json");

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
