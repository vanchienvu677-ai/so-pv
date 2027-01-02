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
    let _ = ui::clear_data(PANEL_ID);
    let bom = compute_project_bom(doc);
    let mut summary_parts = vec![format!(
        "{}：{} 座槽体",
        doc.project_name,
        doc.basins.len()
    )];
    if bom.summary.cs_total_kg > 0.0 {
        summary_parts.push(format!("碳钢 {:.1} kg", bom.summary.cs_total_kg));
    }
    if bom.summary.ss304_kg > 0.0 {
        summary_parts.push(format!("不锈钢 {:.1} kg", bom.summary.ss304_kg));
    }
    if bom.summary.pp_m2 > 0.0 {
        summary_parts.push(format!("PP {:.1} m²", bom.summary.pp_m2));
    }
    if bom.summary.frp_m2 > 0.0 {
        summary_parts.push(format!("FRP {:.1} m²", bom.summary.frp_m2));
    }
    summary_parts.push(format!("底座 {:.1} kg", bom.summary.frame_kg));
    summary_parts.push(format!("衬里 {:.1} m²", bom.summary.lining_m2));
    summary_parts.push(format!(
        "{} 搅拌 / {} 刮泥",
        bom.summary.agitator_sets, bom.summary.scraper_sets
    ));

    let mut data = vec![Datum {
        path: "/status/message".into(),
        value: Cell::Text(summary_parts.join(" | ")),
    }];
    // 按 SolidCraft Table 规范逐行逐格写入 /rows/{idx}/{col}
    for (idx, (b, br)) in doc.basins.iter().zip(bom.basins.iter()).enumerate() {
        data.push(Datum {
            path: format!("/rows/{idx}/id"),
            value: Cell::Text(b.id.clone()),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/tag"),
            value: Cell::Text(b.tag.clone()),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/name"),
            value: Cell::Text(b.name.clone()),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/size"),
            value: Cell::Text(format!(
                "{:.0}×{:.0}×{:.0}",
                b.length_mm, b.width_mm, b.height_mm
            )),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/material"),
            value: Cell::Text(b.material.clone()),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/cs_kg"),
            value: Cell::Number(br.summary.cs_total_kg),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/frame_kg"),
            value: Cell::Number(br.summary.frame_kg),
        });
        data.push(Datum {
            path: format!("/rows/{idx}/lining_m2"),
            value: Cell::Number(br.summary.lining_m2),
        });
    }
    let _ = ui::set_data(PANEL_ID, &data);
    Ok(())
}
