//! 设备结构树、管口/焊缝列表、工程凭证（Receipts）投影与模型一致性状态判定。

use super::metrics::{estimate_metrics_with_measured, push_mass_chart, EngineeringMetrics, MeasuredBody};
use super::{int, num, round2, round3, text};
use crate::craft::plugin::ui::Datum;
use crate::schema::{Attachment, Document, MainComponent};
use crate::store;
use crate::topology;
use serde_json::json;
use std::collections::{HashMap, HashSet};

pub(super) fn kind_label(kind: &str) -> &'static str {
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
        "agitator" => "搅拌器总成",
        "tube_bundle" => "换热器管束",
        "demister" => "丝网除沫器",
        "impingement_plate" => "防冲板",
        "vortex_breaker" => "防涡板",
        "packing_support" => "填料格栅",
        "insulation_ring" => "保温支撑圈",
        "tray_support_ring" => "塔板支承圈",
        "liquid_distributor" => "液体分布器",
        "liquid_collector" => "受液盘",
        "lining" => "防腐衬里",
        "lifting_lug" => "吊耳",
        "nameplate" => "铭牌支架",
        "earthing_lug" => "接地板",
        "safety_valve" => "弹簧安全阀",
        "rupture_disc" => "爆破片安全装置",
        "breather_valve" => "呼吸阀",
        "flame_arrestor" => "阻火器",
        "elbow" => "90°对焊弯头",
        "tee" => "等径三通",
        "reducer" => "同心异径管",
        "pipe_cap" => "对焊管帽",
        "spectacle_blind" => "8字盲板",
        "steel_beam" => "热轧型钢",
        "platform" => "操作平台",
        "ladder" => "钢直梯",
        _ => "构件",
    }
}

pub(super) fn spec_of(kind: &str, params: &serde_json::Map<String, serde_json::Value>) -> String {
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
        "agitator" => format!(
            "{} {:.1}kW · {} · Ø{:.0}",
            params
                .get("motor_model")
                .and_then(|v| v.as_str())
                .unwrap_or("YE3"),
            g("motor_power_kw").unwrap_or(0.0),
            params
                .get("reducer_model")
                .and_then(|v| v.as_str())
                .unwrap_or("BLD"),
            g("impeller_diam_mm").unwrap_or(0.0)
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
            "THA({}) DN{:.0} × δ{:.0}",
            params
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or("+X"),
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
        "lining" => format!(
            "{} δ{:.1} mm",
            params
                .get("lining_material")
                .or_else(|| params.get("material"))
                .and_then(|v| v.as_str())
                .unwrap_or("防腐衬里"),
            g("lining_thickness_mm")
                .or_else(|| g("thickness_mm"))
                .unwrap_or(4.0)
        ),
        "sight_glass" => format!("NB/T 47017-2011 DN{:.0}", g("dn").unwrap_or(80.0)),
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
        "rupture_disc" => format!(
            "GB/T 567.1-2012 DN{:.0} PN{}",
            g("dn").unwrap_or(80.0),
            params.get("pn_bar").and_then(|v| v.as_i64()).unwrap_or(16)
        ),
        "breather_valve" => format!("SY/T 0511.1-2010 DN{:.0}", g("dn").unwrap_or(100.0)),
        "flame_arrestor" => format!("GB 5908-2024 DN{:.0}", g("dn").unwrap_or(100.0)),
        "elbow" => format!(
            "GB/T 12459-2025 {} DN{:.0} R={:.0}",
            params
                .get("elbow_radius_kind")
                .and_then(|v| v.as_str())
                .unwrap_or("LR"),
            g("dn").unwrap_or(100.0),
            g("bend_radius_mm").unwrap_or(152.0)
        ),
        "tee" => format!(
            "GB/T 12459-2025 T DN{:.0} C={:.0}",
            g("dn").unwrap_or(100.0),
            g("center_to_end_c_mm").unwrap_or(105.0)
        ),
        "reducer" => format!(
            "GB/T 12459-2025 R(C) DN{:.0}×{:.0} H={:.0}",
            g("dn").unwrap_or(150.0),
            g("small_dn").unwrap_or(100.0),
            g("length_h_mm").unwrap_or(140.0)
        ),
        "pipe_cap" => format!(
            "GB/T 12459-2025 CAP DN{:.0} E={:.0}",
            g("dn").unwrap_or(100.0),
            g("length_e_mm").unwrap_or(64.0)
        ),
        "spectacle_blind" => format!(
            "HG/T 21547-2016 DN{:.0} PN{} t={:.0}",
            g("dn").unwrap_or(100.0),
            params.get("pn_bar").and_then(|v| v.as_i64()).unwrap_or(16),
            g("thickness_t_mm").unwrap_or(10.0)
        ),
        "steel_beam" => format!(
            "{} {} L={:.0}",
            params
                .get("steel_category")
                .and_then(|v| v.as_str())
                .unwrap_or("型钢"),
            params
                .get("steel_designation")
                .and_then(|v| v.as_str())
                .unwrap_or("[10"),
            g("beam_length_mm").unwrap_or(1000.0)
        ),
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

/// 查询当前设计中真实存在的组件名集合（只含有实体的非根组件）；
/// 失败时返回 None（降级为仅按 storage 显示）。
pub(super) fn live_component_names() -> Option<HashSet<String>> {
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
pub(super) fn unmanaged_names(live: Option<&HashSet<String>>, managed: &HashSet<String>) -> Vec<String> {
    let Some(names) = live else {
        return Vec::new();
    };
    let mut out: Vec<String> = names.difference(managed).cloned().collect();
    out.sort();
    out
}

/// 受管组件名集合（主构件 + 附属件的 component 字段）。
pub(super) fn managed_component_names(doc: &Document) -> HashSet<String> {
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
pub(super) fn push_unmanaged_rows(data: &mut Vec<Datum>, start_row: usize, unmanaged: &[String]) -> usize {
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

pub(super) fn main_status(c: &MainComponent, live: Option<&HashSet<String>>) -> &'static str {
    if let Some(names) = live {
        if !c.component.is_empty() && !names.contains(&c.component) {
            return "模型已删";
        }
    }
    if c.params.get("dirty").and_then(|v| v.as_bool()) == Some(true) {
        return "待同步";
    }
    "主构件"
}

pub(super) fn attach_status(
    t: &Attachment,
    main_components: &[MainComponent],
    live: Option<&HashSet<String>>,
) -> &'static str {
    attach_status_with(t, live, |pid| main_components.iter().find(|c| c.id == pid))
}

/// 与 [`attach_status`] 同逻辑，但父件查找由调用方提供（结构树投影一次建好索引，避免 O(附属件×主件)）。
fn attach_status_with<'a>(
    t: &Attachment,
    live: Option<&HashSet<String>>,
    find_parent: impl Fn(&str) -> Option<&'a MainComponent>,
) -> &'static str {
    if let Some(names) = live {
        if let Some(comp) = t.component.as_deref().filter(|s| !s.is_empty()) {
            if !names.contains(comp) {
                return "模型已删";
            }
        }
    }
    if t.params.get("dirty").and_then(|v| v.as_bool()) == Some(true) {
        return "待同步";
    }
    let parent_status = match t.parent_id.as_deref() {
        None => "整机级",
        Some(pid) => match find_parent(pid) {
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
    };
    if parent_status.starts_with("孤儿") {
        return parent_status;
    }
    if t.params.get("opening").and_then(|v| v.as_str()) == Some("pending") {
        return "开孔待补";
    }
    parent_status
}

pub(super) fn project(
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
        let main_by_id: HashMap<&str, &MainComponent> = a
            .main_components
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();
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
            let main_label = if c.component.trim().is_empty() {
                c.id.as_str()
            } else {
                c.component.as_str()
            };
            data.push(text(format!("/tree/{row}/id"), c.id.clone()));
            data.push(text(format!("/tree/{row}/label"), main_label));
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
            let status = attach_status_with(t, live, |pid| main_by_id.get(pid).copied());
            if status.starts_with("模型") || status.starts_with("孤儿") {
                issue_count += 1;
            }
            let att_label = t
                .component
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&t.id);
            data.push(text(format!("/tree/{row}/id"), t.id.clone()));
            data.push(text(format!("/tree/{row}/label"), att_label));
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
                    Some("pending") => "开孔待补",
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

    let receipt_badge = push_receipts(doc, issue_count, live.is_some(), &metrics, &mut data);

    let next_hint = next_step_hint(doc);
    data.push(text(
        "/status/message".into(),
        format!(
            "{receipt_badge} · {} · {}{cat_note} · 总长 {:.0}mm · {:.2}m³ · {:.1}kg{measure_note} · {issue_note}{unmanaged_note} · {next_hint}",
            doc.tech_spec.vessel_name,
            doc.tech_spec.design_code,
            metrics.total_length_mm,
            metrics.volume_m3,
            metrics.metal_kg,
        ),
    ));
    data
}

/// 借鉴 vcad Fail-Closed Receipt 机制：每次面板投影自动实时重验 5 项工程校核凭证。
fn push_receipts(
    doc: &Document,
    issue_count: usize,
    geometry_checked: bool,
    metrics: &EngineeringMetrics,
    data: &mut Vec<Datum>,
) -> String {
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

    // 3) TSG 21-2016 容器划类一致性（多腔设备按各腔取最高类别，检测容积变化导致的凭证过期）
    let saved_cat = doc.tech_spec.vessel_category.trim();
    let chamber_count = doc.tech_spec.chambers.len();
    let has_pos = doc
        .tech_spec
        .chambers
        .iter()
        .any(|c| c.design_pressure_mpa.is_some_and(|v| v.is_finite() && v > 0.0));
    let has_neg = doc
        .tech_spec
        .chambers
        .iter()
        .any(|c| c.design_pressure_mpa.is_some_and(|v| v.is_finite() && v < 0.0));
    let has_atm_only = !has_pos
        && !has_neg
        && doc
            .tech_spec
            .chambers
            .iter()
            .any(|c| c.design_pressure_mpa.is_some_and(|v| v.is_finite() && v == 0.0));
    let has_vac_only = has_neg && !has_pos;
    let vac_suffix = if has_pos && has_neg {
        " · 含负压腔外压待核"
    } else {
        ""
    };
    let live_worst = doc
        .tech_spec
        .chambers
        .iter()
        .filter_map(|c| {
            let p = c.design_pressure_mpa.filter(|v| v.is_finite() && *v > 0.0)?;
            let mg = c.medium_group.as_deref().unwrap_or("second");
            let eff_mg = if matches!(c.toxicity_hazard.as_deref(), Some("extreme" | "high")) {
                "first"
            } else {
                mg
            };
            let ch_vol = c
                .extra
                .get("volume_m3")
                .and_then(|v| v.as_f64())
                .filter(|&v| v.is_finite() && v > 0.0)
                .unwrap_or_else(|| metrics.volume_m3.max(0.001));
            Some((p, ch_vol, crate::tech_spec::classify_tsg21(eff_mg, p, ch_vol)))
        })
        .max_by_key(|(p, _, r)| (crate::tech_spec::category_rank(r.category), (*p * 1000.0) as i64));
    if has_vac_only {
        rows.push((
            "r_tsg21",
            "TSG 21-2016 划类",
            "⚠️ 外压待核".into(),
            "负压/真空容器不适用内压图 A-1/A-2 划类，请按外压容器核定".into(),
        ));
    } else if has_atm_only {
        rows.push((
            "r_tsg21",
            "TSG 21-2016 划类",
            "✅ 常压非监检".into(),
            "设计压力 0 MPa，不适用 TSG 21 监检划类".into(),
        ));
    } else if saved_cat.is_empty() || live_worst.is_none() {
        rows.push((
            "r_tsg21",
            "TSG 21-2016 划类",
            "⚠️ 待核定".into(),
            "尚未填写设计压力或生成容器类别".into(),
        ));
    } else if let Some((p, ch_vol, live_res)) = live_worst {
        let ch_note = if chamber_count >= 2 {
            format!(" · {chamber_count}腔就高")
        } else {
            String::new()
        };
        if doc.tech_spec.vessel_category_source != "override" && live_res.category != saved_cat {
            rows.push((
                "r_tsg21",
                "TSG 21-2016 划类",
                "⚠️ 已过期".into(),
                format!(
                    "容积已变为 {ch_vol:.2}m³，当前应为{}{ch_note}（请重核特性表）",
                    live_res.label
                ),
            ));
        } else {
            rows.push((
                "r_tsg21",
                "TSG 21-2016 划类",
                "✅ 通过".into(),
                format!(
                    "{} · p={p:.2} MPa · V={ch_vol:.2} m³{ch_note}",
                    crate::tech_spec::category_label(saved_cat)
                ),
            ));
        }
    }

    // 4) B-Rep 实测质量核对（纯参数化估算值已在 estimate_metrics_with_measured 里累加，无需重估）
    let param_kg = metrics.parametric_metal_kg;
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
    let has_ext_warn = str_rep
        .findings
        .iter()
        .any(|f| f.kind == "external_pressure_unverified");
    if !str_rep.has_design_pressure {
        if has_ext_warn {
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "⚠️ 外压待核".into(),
                "负压/真空容器须按 GB/T 150.3 第 4 章另行完成外压失稳校核".into(),
            ));
        } else if has_atm_only {
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "✅ 常压免内压".into(),
                "设计压力 0 MPa，仅需核对静液柱与结构刚度".into(),
            ));
        } else {
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "⚠️ 待核定".into(),
                "尚未填写设计压力（请完善技术特性表）".into(),
            ));
        }
    } else {
        let hard_errs = str_rep
            .findings
            .iter()
            .filter(|f| f.severity == "error")
            .count();
        let repad_warns = str_rep
            .findings
            .iter()
            .filter(|f| {
                f.severity == "warning"
                    && matches!(f.kind, "nozzle_needs_repad" | "crmo_forbid_repad")
            })
            .count();
        let has_crmo_warn = str_rep
            .findings
            .iter()
            .any(|f| f.severity == "warning" && f.kind == "crmo_forbid_repad");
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
                format!("{hard_errs} 项红线违背：{first_msg}{vac_suffix}"),
            ));
        } else if repad_warns > 0 {
            let crmo_tip = if has_crmo_warn {
                "（含铬钼钢禁补强圈，应改用整体锻件）"
            } else {
                ""
            };
            rows.push((
                "r_strength",
                "GB/T 150.3-2024 强度",
                "⚠️ 需补强".into(),
                format!(
                    "壁厚/法兰通过（核 {} 主件 {} 法兰）· {} 个大管口待核补强{crmo_tip}{vac_suffix}",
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
                if has_ext_warn { "⚠️ 外压待核" } else { "✅ 通过" }.into(),
                format!(
                    "已核 {} 主件 / {} 法兰（p={:.2} MPa）{pt_str}{vac_suffix}",
                    str_rep.checked_mains, str_rep.checked_flanges, str_rep.design_pressure_mpa
                ),
            ));
        }
    }

    let total = rows.len();
    let mut err_n = 0usize;
    let mut warn_n = 0usize;
    for (idx, (rid, item, status, detail)) in rows.into_iter().enumerate() {
        if status.starts_with('❌') {
            err_n += 1;
        } else if status.starts_with('⚠') {
            warn_n += 1;
        }
        data.push(text(format!("/receipts/{idx}/id"), rid));
        data.push(text(format!("/receipts/{idx}/item"), item));
        data.push(text(format!("/receipts/{idx}/status"), status));
        data.push(text(format!("/receipts/{idx}/detail"), detail));
    }
    if err_n > 0 {
        format!("校核 ❌{err_n}违背/{warn_n}告警")
    } else if warn_n > 0 {
        format!("校核 ⚠️{warn_n}项待核")
    } else {
        format!("校核 ✅{total}/{total}")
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
