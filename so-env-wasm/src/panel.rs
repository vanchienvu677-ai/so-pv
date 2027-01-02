//! `so-env` 停靠面板声明与轻量状态刷新（布局来自 `so-env/layouts/env_panel.json`）。

use crate::craft::plugin::types::{PluginError, Value as Cell};
use crate::craft::plugin::ui::{
    self, ButtonSpec, Column, Datum, Declarations, DesignKind, DockZone, Layout, Node, PanelSpec,
    RibbonGroup, RibbonTab, SelectionMode, TableSpec, Widget, WorkspaceSpec,
};
use env_schema::{compute_project_bom, EnvProjectDoc};

pub const PANEL_ID: &str = "envbasin";

pub fn declarations() -> Declarations {
    Declarations {
        ui_version: 1,
        panels: vec![PanelSpec {
            id: PANEL_ID.into(),
            title: "环保非标槽".into(),
            zones: vec![DockZone::Right, DockZone::Bottom],
            layout: Layout {
                root: 0,
                nodes: vec![
                    Node {
                        widget: Widget::Group(vec![1, 2, 3]),
                    },
                    Node {
                        widget: Widget::Toolbar(vec![
                            ButtonSpec {
                                label: "向导".into(),
                                entry: "env-wizard".into(),
                                icon: None,
                            },
                            ButtonSpec {
                                label: "建槽".into(),
                                entry: "env-insert-basin".into(),
                                icon: None,
                            },
                            ButtonSpec {
                                label: "校核".into(),
                                entry: "env-check".into(),
                                icon: None,
                            },
                            ButtonSpec {
                                label: "导出BOM".into(),
                                entry: "env-export".into(),
                                icon: None,
                            },
                            ButtonSpec {
                                label: "刷新".into(),
                                entry: "env-refresh".into(),
                                icon: None,
                            },
                        ]),
                    },
                    Node {
                        widget: Widget::Form(crate::craft::plugin::ui::FormSpec {
                            bind: "/status".into(),
                            fields: vec![crate::craft::plugin::ui::Field {
                                key: "message".into(),
                                label: "状态".into(),
                                kind: crate::craft::plugin::ui::FieldKind::Text,
                                choices: Vec::new(),
                                on_change: None,
                            }],
                        }),
                    },
                    Node {
                        widget: Widget::Table(TableSpec {
                            bind: "/rows".into(),
                            row_id: "id".into(),
                            columns: vec![
                                Column { key: "tag".into(), label: "位号".into(), unit: None },
                                Column { key: "name".into(), label: "名称".into(), unit: None },
                                Column { key: "size".into(), label: "尺寸(mm)".into(), unit: None },
                                Column { key: "material".into(), label: "材质".into(), unit: None },
                                Column { key: "cs_kg".into(), label: "碳钢(kg)".into(), unit: None },
                                Column { key: "frame_kg".into(), label: "底座(kg)".into(), unit: None },
                                Column { key: "lining_m2".into(), label: "衬里(m²)".into(), unit: None },
                            ],
                            select: SelectionMode::Single,
                            on_select: None,
                            on_edit: None,
                        }),
                    },
                ],
            },
        }],
        workspaces: vec![WorkspaceSpec {
            id: PANEL_ID.into(),
            name: "环保非标槽".into(),
            icon: "ws_design".into(),
            applies_to: vec![DesignKind::Part, DesignKind::Assembly],
            ribbon: vec![
                RibbonTab {
                    name: "向导与工程".into(),
                    groups: vec![RibbonGroup {
                        name: "快速构建".into(),
                        entries: vec!["env-init".into(), "env-wizard".into(), "env-delete".into()],
                    }],
                },
                RibbonTab {
                    name: "箱体与钢构".into(),
                    groups: vec![RibbonGroup {
                        name: "主体结构".into(),
                        entries: vec![
                            "env-insert-basin".into(),
                            "env-insert-stiffener-grid".into(),
                            "env-insert-skid-frame".into(),
                            "env-insert-lining".into(),
                        ],
                    }],
                },
                RibbonTab {
                    name: "动设备与内件".into(),
                    groups: vec![RibbonGroup {
                        name: "水处理与工艺".into(),
                        entries: vec![
                            "env-insert-agitator-beam".into(),
                            "env-insert-scraper".into(),
                            "env-insert-internal".into(),
                        ],
                    }],
                },
                RibbonTab {
                    name: "接管与通行".into(),
                    groups: vec![RibbonGroup {
                        name: "附件".into(),
                        entries: vec!["env-insert-nozzle".into(), "env-insert-access".into()],
                    }],
                },
                RibbonTab {
                    name: "校核与导出".into(),
                    groups: vec![RibbonGroup {
                        name: "交付".into(),
                        entries: vec!["env-check".into(), "env-export".into(), "env-refresh".into()],
                    }],
                },
            ],
            panels: vec![(DockZone::Right, vec![PANEL_ID.into()])],
            builtin_panels: vec!["browser".into()],
            on_enter: Some("env-ws-enter".into()),
            on_exit: None,
        }],
    }
}

pub fn refresh_hint(msg: &str) -> Result<(), PluginError> {
    ui::set_data(
        PANEL_ID,
        &[Datum {
            path: "/status/message".into(),
            value: Cell::Text(msg.into()),
        }],
    )
}

pub fn refresh_with_doc(doc: &EnvProjectDoc) -> Result<(), PluginError> {
    let bom = compute_project_bom(doc);
    let mut data = vec![Datum {
        path: "/status/message".into(),
        value: Cell::Text(format!(
            "{}：{} 座槽体 | 碳钢 {:.1} kg | 底座 {:.1} kg | 衬里 {:.1} m² | {} 搅拌 / {} 刮泥",
            doc.project_name,
            doc.basins.len(),
            bom.summary.cs_total_kg,
            bom.summary.frame_kg,
            bom.summary.lining_m2,
            bom.summary.agitator_sets,
            bom.summary.scraper_sets
        )),
    }];
    let rows_json = serde_json::json!(doc
        .basins
        .iter()
        .zip(bom.basins.iter())
        .map(|(b, br)| serde_json::json!({
            "id": b.id,
            "tag": b.tag,
            "name": b.name,
            "size": format!("{:.0}×{:.0}×{:.0}", b.length_mm, b.width_mm, b.height_mm),
            "material": b.material,
            "cs_kg": br.summary.cs_total_kg,
            "frame_kg": br.summary.frame_kg,
            "lining_m2": br.summary.lining_m2
        }))
        .collect::<Vec<_>>());
    data.push(Datum {
        path: "/rows".into(),
        value: Cell::Text(rows_json.to_string()),
    });
    let _ = ui::set_data(PANEL_ID, &data);
    Ok(())
}
