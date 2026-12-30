//! 停靠面板：布局单一来源于 `layouts/vessel_panel.json`（manifest 与运行时 describe 共用），
//! 运行时只负责往绑定路径写数据。

mod inspect;
mod layout;
mod metrics;
mod tree;

#[allow(unused_imports)]
pub use inspect::{form_target_for_row, inspect_with_options};
pub use layout::declarations;
#[allow(unused_imports)]
pub use metrics::{measure_summary, vessel_volume_m3};

use crate::craft::plugin::types::{PluginError, Value as Cell};
use crate::craft::plugin::ui::{self, Datum};
use crate::store;
use metrics::{managed_body_count, measure_live_bodies, AUTO_MEASURE_BODY_LIMIT};
use std::collections::{HashMap, HashSet};
use tree::{live_component_names, project, push_unmanaged_rows, unmanaged_names};

pub const PANEL_ID: &str = "vessel";

pub(super) fn text(path: String, v: impl Into<String>) -> Datum {
    Datum {
        path,
        value: Cell::Text(v.into()),
    }
}

pub(super) fn int(path: String, v: u64) -> Datum {
    Datum {
        path,
        value: Cell::Integer(v as i64),
    }
}

pub(super) fn num(path: String, v: f64) -> Datum {
    Datum {
        path,
        value: Cell::Number(v),
    }
}

pub(super) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub(super) fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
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

/// 工作区 `on_enter` 钩子专用超轻量刷新：宿主给 listener / workspace hook 的固定预算只有
/// 1,000,000 fuel / 1 s / 32 MiB（清单里申请的 500 亿 fuel 不生效）。读一次 `storage.get`
/// 再反序列化整份 `Document`（大设备文档可达几百 KB）就会撞穿 1M fuel，因此这里零存储读取，
/// 只写静态占位汇总与提示；真实结构树与校核凭证由工具栏「刷新」或建模提交后加载。
pub fn refresh_workspace_enter() -> Result<(), PluginError> {
    ui::clear_data(PANEL_ID)?;
    let data = vec![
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
        text("/tree/0/id".into(), "empty"),
        text("/tree/0/label".into(), "点「刷新」加载设备结构树"),
        text("/tree/0/type".into(), "—"),
        text("/tree/0/spec".into(), ""),
        text("/tree/0/status".into(), "待刷新"),
        int("/tree/0/indent".into(), 0),
        text(
            "/status/message".into(),
            "已进入压力容器工作区 · 点工具栏「刷新」加载设备结构树与校核凭证",
        ),
    ];
    ui::set_data(PANEL_ID, &data)?;
    Ok(())
}

/// 建模提交后的自动刷新：受管实体不超过单批实测上限时照常做 B-Rep 实测；
/// 大设备（实测要拆多批）自动降级为参数化快速刷新，避免每次插入都整船重测。
/// 手动点「刷新」、`pv-refresh` 与 `pv-selfcheck` 仍会做全量实测。
pub fn refresh_after_edit() -> Result<(), PluginError> {
    let snap = store::load()?;
    let measure_brep = snap
        .document
        .as_ref()
        .map(|doc| managed_body_count(doc) <= AUTO_MEASURE_BODY_LIMIT)
        .unwrap_or(true);
    refresh_snapshot(snap, measure_brep)
}

/// 快速刷新面板（跳过 `inspect.measure`，仅用参数化 `mass.rs` 估算）。
/// 专供卧式储罐向导等批量提交后的快速刷新使用。
pub fn refresh_fast() -> Result<(), PluginError> {
    refresh_inner(false)
}

fn refresh_inner(measure_brep: bool) -> Result<(), PluginError> {
    refresh_snapshot(store::load()?, measure_brep)
}

fn refresh_snapshot(snap: store::Snapshot, measure_brep: bool) -> Result<(), PluginError> {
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
    let mut data = project(&doc, live.as_ref(), &measured);
    if let Some(row) = store::pref_get_str("panel_edit_row")
        .or_else(|| store::pref_get_str("last_selected_row"))
    {
        append_nozzle_edit_fields(&mut data, &doc, &row);
    }
    ui::set_data(PANEL_ID, &data)?;
    Ok(())
}

/// `/edit/*` 管口内联编辑表单数据：双击表格行或选中管口后回填当前 tag/dn/angle/轴向绝对坐标。
fn nozzle_edit_datums(doc: &crate::schema::Document, row_id: &str) -> Option<Vec<Datum>> {
    let a = doc.assembly()?;
    let t = a
        .attachments
        .iter()
        .find(|t| t.id == row_id && t.kind == "nozzle_manhole")?;
    let tag = t.params.get("tag").and_then(|v| v.as_str()).unwrap_or(&t.id);
    let dn = t.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let ang = t
        .params
        .get("angle_deg")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let slots = crate::topology::layout(&a.main_components).unwrap_or_default();
    let ax = crate::topology::attachment_target(&a.orientation, t, &slots, &a.origin_mm)
        .or_else(|| {
            if a.orientation.eq_ignore_ascii_case("vertical") {
                t.params.get("abs_z_mm").or_else(|| t.params.get("abs_x_mm"))
            } else {
                t.params.get("abs_x_mm")
            }
            .and_then(|v| v.as_f64())
        })
        .unwrap_or(0.0);
    Some(vec![
        text("/edit/target".into(), format!("{} · {} DN{:.0}", t.id, tag, dn)),
        text("/edit/tag".into(), tag.to_string()),
        num("/edit/dn".into(), dn),
        num("/edit/angle".into(), ang),
        num("/edit/axial".into(), ax),
    ])
}

fn append_nozzle_edit_fields(data: &mut Vec<Datum>, doc: &crate::schema::Document, row_id: &str) {
    if let Some(mut edit) = nozzle_edit_datums(doc, row_id) {
        data.append(&mut edit);
    }
}

/// 直接写入 `/edit/*` 管口编辑表单数据（供 pv-inspect / pv-sync 面板事件回填）。
pub fn set_nozzle_edit_fields(
    doc: &crate::schema::Document,
    row_id: &str,
) -> Result<bool, PluginError> {
    if let Some(data) = nozzle_edit_datums(doc, row_id) {
        ui::set_data(PANEL_ID, &data)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::inspect::labelled;
    use super::tree::{attach_status, main_status};
    use crate::schema::{Attachment, MainComponent};
    use serde_json::Map;
    use std::collections::HashSet;

    /// 运行时 describe() 的 ribbon 必须与 plugin.json 完全一致（含顺序），
    /// 否则宿主会拒绝所有入口：ui-provider.describe differs from the manifest。
    #[test]
    fn declarations_ribbon_matches_manifest() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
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
                    .map(|group| group.entries.to_vec())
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
            let row = super::tree::project(&doc, live, &HashMap::new())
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
            super::tree::live_component_names,
        );
        assert_eq!(status(live.as_ref()), "⚠️ 未核验");
        let missing = HashSet::new();
        assert_eq!(status(Some(&missing)), "❌ 违背");
        let present = HashSet::from(["SHELL_1".to_string()]);
        assert_eq!(status(Some(&present)), "✅ 通过");
    }

    #[test]
    fn engineering_metrics_estimates_volume_area_and_mass() {
        use super::metrics::estimate_metrics;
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
        use super::metrics::{estimate_metrics_with_measured, parse_measure_reply};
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
        use super::declarations;
        use super::tree::project;
        use crate::craft::plugin::types::Value as Cell;
        use crate::craft::plugin::ui::Widget;
        use crate::schema::Document;
        use serde_json::json;
        use std::collections::HashMap;

        let decl = declarations();
        let has_mass_table = decl.panels[0]
            .layout
            .nodes
            .iter()
            .any(|n| matches!(&n.widget, Widget::Table(t) if t.bind == "/chart/mass_rows"));
        assert!(has_mass_table, "vessel_panel.json 应包含 /chart/mass_rows 各部质量汇总表节点");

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
