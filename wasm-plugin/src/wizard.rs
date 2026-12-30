//! 整机一键模板向导（`pv-wizard-horizontal-tank` 卧式双鞍座储罐）。
//!
//! 设计约束（与规划 v1.6 §5.4 一致）：
//! - 单表单轻量标量字段（无数组），内部串联调用既有标准件建模原语；
//! - 实时预览（`plugin.preview == true`）仅生成「左封头 + 筒节 + 右封头」包络体，保障 300 ms 防抖流畅；
//! - 正式执行补全双鞍座（左固定端 F + 右滑动端 S）、可选标准管口包（N1/N2/N3/M1）与技术特性表
//!   （自动按 TSG 21-2016 图 A-1/A-2 完成容器类别推导）。

use crate::builders::{accessory, internal, manhole, nozzle, saddle, shell_head, tube_bundle, vertical_support};
use crate::core::pipeline::check_cancelled;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store;
use crate::tech_spec;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct HorizontalTankPlan {
    pub vessel_preset: String, // horizontal_tank | vertical_vessel | packed_tower | bem_heat_exchanger
    pub vessel_tag: String,
    pub vessel_name: String,
    pub design_pressure_mpa: f64,
    pub design_temp_c: f64,
    pub medium_group: String,
    pub diameter_mm: f64,
    pub shell_length_mm: f64,
    pub nominal_thickness_mm: f64,
    pub head_type: String, // EHA / THA / EHS
    pub material: String,
    pub saddle_type: String,
    pub saddle_a_mm: f64,
    pub saddle_material: String,
    pub with_standard_nozzles: bool,
    pub with_bolt_holes: bool,
}

fn str_or<'a>(v: &'a Value, key: &str, default: &'a str) -> &'a str {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
}

fn num_or(v: &Value, key: &str, default: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(default)
}

/// 纯函数校验与规划卧式双鞍座储罐参数（便于无宿主单元测试）。
pub fn plan_horizontal_tank(params: &Value) -> Result<HorizontalTankPlan, PluginError> {
    let diameter_mm = num_or(params, "diameter_mm", 2400.0);
    let shell_length_mm = num_or(params, "shell_length_mm", 4000.0);
    let nominal_thickness_mm = num_or(params, "nominal_thickness_mm", 14.0);
    let design_pressure_mpa = num_or(params, "design_pressure_mpa", 1.6);
    let design_temp_c = num_or(params, "design_temp_c", 100.0);

    if !(300.0..=5000.0).contains(&diameter_mm) {
        return Err(invalid("diameter_mm", "筒体内径应在 300 ~ 5000 mm 之间"));
    }
    if !(500.0..=30000.0).contains(&shell_length_mm) {
        return Err(invalid(
            "shell_length_mm",
            "筒节长度应在 500 ~ 30000 mm 之间",
        ));
    }
    if !(4.0..=200.0).contains(&nominal_thickness_mm) {
        return Err(invalid(
            "nominal_thickness_mm",
            "名义壁厚应在 4 ~ 200 mm 之间",
        ));
    }
    if design_pressure_mpa < 0.0 {
        return Err(invalid("design_pressure_mpa", "设计压力不能为负"));
    }

    let head_type = str_or(params, "head_type", "EHA").to_ascii_uppercase();
    if !matches!(head_type.as_str(), "EHA" | "THA" | "EHS") {
        return Err(invalid("head_type", "封头型式仅支持 EHA / THA / EHS"));
    }

    let ri = diameter_mm * 0.5;
    let a_limit = (0.2 * shell_length_mm).min(0.5 * ri);
    let recommended_a = if a_limit >= 200.0 {
        a_limit.round().max(200.0)
    } else {
        a_limit.floor().max(1.0)
    };
    let saddle_a_mm = params
        .get("saddle_a_mm")
        .and_then(|v| v.as_f64())
        .filter(|&v| v > 0.0)
        .unwrap_or(recommended_a);
    if saddle_a_mm * 2.0 >= shell_length_mm {
        return Err(invalid(
            "saddle_a_mm",
            format!(
                "双鞍座距切线距离 2×A={:.0} mm 不得大于等于筒长 {shell_length_mm:.0} mm",
                saddle_a_mm * 2.0
            ),
        ));
    }

    let vessel_preset = str_or(params, "vessel_preset", "horizontal_tank").to_ascii_lowercase();
    if !matches!(
        vessel_preset.as_str(),
        "horizontal_tank" | "vertical_vessel" | "packed_tower" | "bem_heat_exchanger"
    ) {
        return Err(invalid(
            "vessel_preset",
            "设备样板仅支持 horizontal_tank / vertical_vessel / packed_tower / bem_heat_exchanger",
        ));
    }
    let saddle_type = str_or(params, "saddle_type", "BI").to_ascii_uppercase();
    if matches!(vessel_preset.as_str(), "horizontal_tank" | "bem_heat_exchanger") {
        if saddle_a_mm > a_limit + 1e-6 {
            return Err(invalid(
                "saddle_a_mm",
                format!(
                    "NB/T 47065.1-2018 要求 A ≤ min(0.2L, 0.5Ri)={a_limit:.0} mm，当前 A={saddle_a_mm:.0} mm"
                ),
            ));
        }
        if matches!(saddle_type.as_str(), "A" | "BII") && diameter_mm < 999.5 {
            return Err(invalid(
                "saddle_type",
                format!(
                    "{saddle_type} 型鞍座适用于 DN1000~6000，DN{diameter_mm:.0} 请选用 BI/BIII/BIV/BV"
                ),
            ));
        }
        if matches!(saddle_type.as_str(), "BIII" | "BIV" | "BV") && diameter_mm > 950.5 {
            return Err(invalid(
                "saddle_type",
                format!(
                    "{saddle_type} 型鞍座适用于 DN168~950，DN{diameter_mm:.0} 请选用 A/BI/BII"
                ),
            ));
        }
    }
    let default_name = match vessel_preset.as_str() {
        "vertical_vessel" => "立式缓冲罐",
        "packed_tower" => "填料塔器",
        "bem_heat_exchanger" => "BEM 固定管板换热器",
        _ => "卧式储罐",
    };
    Ok(HorizontalTankPlan {
        vessel_preset,
        vessel_tag: str_or(params, "vessel_tag", "V-101").to_string(),
        vessel_name: str_or(params, "vessel_name", default_name).to_string(),
        design_pressure_mpa,
        design_temp_c,
        medium_group: str_or(params, "medium_group", "second").to_string(),
        diameter_mm,
        shell_length_mm,
        nominal_thickness_mm,
        head_type,
        material: str_or(params, "material", "Q345R").to_string(),
        saddle_type,
        saddle_a_mm,
        saddle_material: str_or(params, "saddle_material", "Q235B").to_string(),
        with_standard_nozzles: params
            .get("with_standard_nozzles")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        with_bolt_holes: params
            .get("with_bolt_holes")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
    })
}


/// HG/T 20592-2009 碳钢/低合金钢法兰的温度-压力折减系数。
fn pn_temp_derate(temp_c: f64) -> f64 {
    if temp_c <= 50.0 { 1.0 }
    else if temp_c <= 100.0 { 0.93 }
    else if temp_c <= 150.0 { 0.88 }
    else if temp_c <= 200.0 { 0.83 }
    else if temp_c <= 250.0 { 0.76 }
    else if temp_c <= 300.0 { 0.69 }
    else { 0.60 }
}

/// 按压力等级选择合法且通过 `validate_manhole_spec` 校验的向导人孔/手孔组合。
fn wizard_manhole_for_pn(pn: &str) -> (&'static str, u32, bool) {
    if pn == "PN63" {
        // HG/T 21532-2014 覆盖 DN250 × PN40/PN63 回转盖带颈对焊手孔
        ("HG/T 21532-2014", 250, true)
    } else {
        ("HG/T 21518-2014", 500, true)
    }
}

/// 按设计压力/温度反算所需 PN 等级，避免 1.6 MPa/100°C 误选 PN16。
fn standard_pn_for(plan: &HorizontalTankPlan) -> &'static str {
    let required = plan.design_pressure_mpa / pn_temp_derate(plan.design_temp_c);
    if required <= 1.6 { "PN16" }
    else if required <= 2.5 { "PN25" }
    else if required <= 4.0 { "PN40" }
    else { "PN63" }
}

fn insert_head_by_type(plan: &HorizontalTankPlan, direction: &str) -> Result<Value, PluginError> {
    let req = json!({
        "diameter_basis": "ID",
        "diameter_mm": plan.diameter_mm,
        "nominal_thickness_mm": plan.nominal_thickness_mm,
        "direction": direction,
        "material": plan.material,
    });
    match plan.head_type.as_str() {
        "THA" => shell_head::insert_dished_head(&req),
        "EHS" => shell_head::insert_spherical_head(&req),
        _ => shell_head::insert_head(&req),
    }
}

fn rotate_vertical_bodies(bodies: &[(String, String)]) -> Result<(), PluginError> {
    if bodies.is_empty() {
        return Ok(());
    }
    // 按组件整组绕 Y 轴转 -90°，确保独立紧固件/附件子实体同步立起。
    let mut comps: Vec<String> = Vec::with_capacity(bodies.len());
    for (comp, _) in bodies {
        if !comp.is_empty() && !comps.contains(comp) {
            comps.push(comp.clone());
        }
    }
    if comps.is_empty() {
        let names: Vec<&str> = bodies.iter().map(|(_, body)| body.as_str()).collect();
        return crate::core::cad_ops::rotate_vertical_bodies(&names);
    }
    crate::reconcile::rotate_components_to_vertical(&comps, None)?;
    Ok(())
}

/// `pv-wizard-horizontal-tank` 运行时入口：一键生成卧式储罐 / 立式容器 / 填料塔器 / BEM 换热器。
pub fn horizontal_tank(params: &Value) -> Result<Value, PluginError> {
    let plan = plan_horizontal_tank(params)?;
    let preview = store::is_preview();
    let is_vertical = matches!(
        plan.vessel_preset.as_str(),
        "vertical_vessel" | "packed_tower"
    );

    if !preview {
        let mut doc = store::open(None)?;
        doc.assembly_mut().orientation = if is_vertical {
            "vertical"
        } else {
            "horizontal"
        }
        .into();
        store::save(&mut doc)?;
    }
    if is_vertical {
        crate::core::context::with_mut(|ctx| ctx.defer_vertical_transform = true);
    }

    // 逐件立起，旋转特征保存在各自组件内。
    let mut vertical_bodies = Vec::new();
    let mut push_body = |v: &Value| {
        if is_vertical {
            if let (Some(component), Some(body)) = (
                v.get("component").and_then(Value::as_str),
                v.get("body").and_then(Value::as_str),
            ) {
                vertical_bodies.push((component.to_string(), body.to_string()));
            }
        }
    };

    check_cancelled()?;
    control::progress(0.10, "生成主壳体（封头与筒节）");
    // 1) 左/下封头 (-X)
    let left_head = insert_head_by_type(&plan, "-X")?;
    push_body(&left_head);
    // 2) 筒节
    let shell = shell_head::insert_shell(&json!({
        "diameter_basis": "ID",
        "diameter_mm": plan.diameter_mm,
        "nominal_thickness_mm": plan.nominal_thickness_mm,
        "length_mm": plan.shell_length_mm,
        "longitudinal_seam_angle_deg": 45.0,
        "material": plan.material,
    }))?;
    push_body(&shell);
    let shell_id = shell
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("shell_1")
        .to_string();
    // 3) 右/上封头 (+X)
    let right_head = insert_head_by_type(&plan, "+X")?;
    push_body(&right_head);

    let mut created_ids = vec![
        left_head
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        shell_id.clone(),
        right_head
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    ];

    // 实时预览模式只生成主体包络（封头 + 筒节 + 封头），立式样板同步立起沿 +Z 预览
    if preview {
        crate::core::context::with_mut(|ctx| ctx.defer_vertical_transform = false);
        rotate_vertical_bodies(&vertical_bodies)?;
        return Ok(json!({
            "ok": true,
            "preview": true,
            "vessel_tag": plan.vessel_tag,
            "shell_id": shell_id,
            "orientation": if is_vertical { "vertical" } else { "horizontal" },
            "components_created": created_ids.len(),
            "created_ids": created_ids,
        }));
    }

    check_cancelled()?;
    control::progress(0.48, "生成支座与核心内件");
    // 4) 按设备样板配置支座与核心内件/附件
    match plan.vessel_preset.as_str() {
        "vertical_vessel" | "packed_tower" => {
            let vs = vertical_support::insert(&json!({
                "parent_id": shell_id,
                "support_type": "skirt",
                "skirt_length_mm": if plan.vessel_preset == "packed_tower" { 2200.0 } else { 1400.0 },
                "direction": "-X",
                "with_access_hole": true,
                "material": plan.saddle_material,
            }))?;
            push_body(&vs);
            if let Some(id) = vs.get("id").and_then(|v| v.as_str()) {
                created_ids.push(id.to_string());
            }
            if plan.vessel_preset == "packed_tower" {
                let l = plan.shell_length_mm;
                for (itype, ax) in [
                    ("packing_support", (l * 0.25).round()),
                    ("demister", (l * 0.85).round()),
                ] {
                    let it = internal::insert(&json!({
                        "parent_id": shell_id,
                        "internal_type": itype,
                        "axial_pos_mm": ax,
                        "axial_ref": "left_tl",
                        "material": plan.material,
                    }))?;
                    push_body(&it);
                    if let Some(id) = it.get("id").and_then(|v| v.as_str()) {
                        created_ids.push(id.to_string());
                    }
                }
                let plat_ax = (l * 0.72).round();
                let sk_len = 2200.0_f64;
                // 直梯避开 180° 平台（-90°..+90°）端头及 Ø700 护笼半径，并在 +90° 端头开敞口出入口 + 过渡舌板无缝对接（GB 4053.1/.3-2025）
                let r_lad = plan.diameter_mm * 0.5 + plan.nominal_thickness_mm + 200.0;
                let lad_ang = (90.0 + (350.0_f64 / r_lad).asin().to_degrees() + 2.0).round();
                let bridge_mm =
                    ((r_lad * (lad_ang - 90.0).to_radians().sin()) - 255.0).max(0.0);
                let plat = accessory::insert(&json!({
                    "parent_id": shell_id,
                    "accessory_type": "platform",
                    "angle_deg": 0.0,
                    "axial_pos_mm": plat_ax,
                    "axial_ref": "left_tl",
                    "platform_width_mm": 800.0,
                    "platform_arc_deg": 180.0,
                    "open_end": "end",
                    "entry_bridge_mm": bridge_mm.round(),
                }))?;
                push_body(&plat);
                if let Some(id) = plat.get("id").and_then(|v| v.as_str()) {
                    created_ids.push(id.to_string());
                }
                let lad_start_below = sk_len - 100.0;
                let lad = accessory::insert(&json!({
                    "parent_id": shell_id,
                    "accessory_type": "ladder",
                    "angle_deg": lad_ang,
                    "axial_pos_mm": -lad_start_below,
                    "axial_ref": "left_tl",
                    "ladder_length_mm": (lad_start_below + plat_ax).clamp(1500.0, 15000.0).round(),
                    "exit_side": "left",
                }))?;
                push_body(&lad);
                if let Some(id) = lad.get("id").and_then(|v| v.as_str()) {
                    created_ids.push(id.to_string());
                }
            }
        }
        _ => {
            // 卧式储罐 / BEM 固定管板换热器：左固定端鞍座 + 右滑动端鞍座
            let with_wear = crate::standards::saddle::default_saddle_with_wear(&plan.saddle_type);
            let s_left = saddle::insert(&json!({
                "parent_id": shell_id,
                "saddle_type": plan.saddle_type,
                "end_kind": "fixed",
                "ref_end": "left_tl",
                "a_mm": plan.saddle_a_mm,
                "use_standard_table": true,
                "with_wear_plate": with_wear,
                "material": plan.saddle_material,
            }))?;
            let s_right = saddle::insert(&json!({
                "parent_id": shell_id,
                "saddle_type": plan.saddle_type,
                "end_kind": "sliding",
                "ref_end": "right_tl",
                "a_mm": plan.saddle_a_mm,
                "use_standard_table": true,
                "with_wear_plate": with_wear,
                "material": plan.saddle_material,
            }))?;
            for s in [&s_left, &s_right] {
                push_body(s);
                if let Some(id) = s.get("id").and_then(|v| v.as_str()) {
                    created_ids.push(id.to_string());
                }
            }
            if plan.vessel_preset == "bem_heat_exchanger" {
                let tb = tube_bundle::insert(&json!({
                    "parent_id": shell_id,
                    "tube_od_mm": 25.0,
                    "tube_wall_mm": 2.5,
                    "tube_pitch_mm": 32.0,
                    "layout_pattern": "triangular",
                    "tube_passes": 2,
                    "baffle_count": 5,
                    "material": plan.material,
                }))?;
                push_body(&tb);
                if let Some(id) = tb.get("id").and_then(|v| v.as_str()) {
                    created_ids.push(id.to_string());
                }
            }
        }
    }

    // 5) 可选标准管口包（避开双鞍座与 45° 纵焊缝；卧式正上方 270° / 正下方 90°，立式 0° / 180°）
    if plan.with_standard_nozzles {
        let l = plan.shell_length_mm;
        let (top_ang, bottom_ang) = if is_vertical {
            (0.0, 180.0)
        } else {
            (270.0, 90.0)
        };
        let nozzles = [
            ("N1", 100.0, top_ang, (l * 0.25).round(), 220.0),
            ("N2", 80.0, bottom_ang, (l * 0.50).round(), 220.0),
            ("N3", 50.0, top_ang, (l * 0.78).round(), 200.0),
        ];
        check_cancelled()?;
        control::progress(0.70, "生成标准管口与人孔");
        for (tag, dn, ang, ax, proj) in nozzles {
            let n = nozzle::insert_nozzle(&json!({
                "parent_id": shell_id,
                "dn": dn,
                "tag": tag,
                "angle_deg": ang,
                "axial_pos_mm": ax,
                "axial_ref": "left_tl",
                "projection_mm": proj,
                "flange_standard": "HG/T 20592-2009",
                "pressure_rating": standard_pn_for(&plan),
                "flange_type": "WN",
                "facing": "RF",
                "with_flange": true,
                "with_bolt_holes": plan.with_bolt_holes,
                "cut_opening": true,
                "material": plan.material,
            }))?;
            push_body(&n);
            if let Some(id) = n.get("id").and_then(|v| v.as_str()) {
                created_ids.push(id.to_string());
            }
        }
        if plan.diameter_mm >= 1000.0 && l >= 2000.0 {
            let pn = standard_pn_for(&plan);
            let (mh_std, mh_dn, mh_davit) = wizard_manhole_for_pn(pn);
            let mh = manhole::insert(&json!({
                "parent_id": shell_id,
                "standard": mh_std,
                "dn": mh_dn,
                "pressure_rating": pn,
                "tag": "M1",
                "angle_deg": top_ang,
                "axial_pos_mm": (l * 0.52).round(),
                "axial_ref": "left_tl",
                "projection_mm": 260.0,
                "with_davit": mh_davit,
                "with_bolt_holes": plan.with_bolt_holes,
                "cut_opening": true,
                "material": plan.material,
            }))?;
            push_body(&mh);
            if let Some(id) = mh.get("id").and_then(|v| v.as_str()) {
                created_ids.push(id.to_string());
            }
        }
    }

    check_cancelled()?;
    control::progress(0.92, "完成姿态整理与技术特性表");
    crate::core::context::with_mut(|ctx| ctx.defer_vertical_transform = false);
    rotate_vertical_bodies(&vertical_bodies)?;

    // 立式样板经 -90° Y 轴旋转后原 +X 轴坐标即为 +Z 轴标高：同步写入 start_z_mm / abs_z_mm，
    // 保证后续 pv-sync 重排、干涉检查与右侧面板标高显示完全一致。
    if is_vertical {
        let mut doc = store::open(None)?;
        if crate::reconcile::sync_vertical_z_metadata(&mut doc) {
            store::save(&mut doc)?;
        }
    }

    // 6) 写入技术特性表并自动推导 TSG 21-2016 容器类别
    let ts_reply = tech_spec::update(&json!({
        "vessel_tag": plan.vessel_tag,
        "vessel_name": plan.vessel_name,
        "design_code": "GB/T 150-2024",
        "chamber_id": "ch_1",
        "chamber_name": "主腔",
        "design_pressure_mpa": plan.design_pressure_mpa,
        "design_temp_c": plan.design_temp_c,
        "medium_group": plan.medium_group,
        "vessel_category_mode": "auto",
    }))?;

    Ok(json!({
        "ok": true,
        "preview": false,
        "vessel_tag": plan.vessel_tag,
        "vessel_name": plan.vessel_name,
        "orientation": if is_vertical { "vertical" } else { "horizontal" },
        "shell_id": shell_id,
        "saddle_a_mm": plan.saddle_a_mm,
        "selected_pn": standard_pn_for(&plan),
        "vessel_category": ts_reply.get("vessel_category").cloned().unwrap_or(Value::Null),
        "vessel_category_label": ts_reply.get("vessel_category_label").cloned().unwrap_or(Value::Null),
        "components_created": created_ids.len(),
        "created_ids": created_ids,
        "data_revision": ts_reply.get("data_revision").cloned().unwrap_or(Value::Null),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_default_horizontal_tank_and_recommends_saddle_a() {
        let p = plan_horizontal_tank(&json!({
            "vessel_tag": "V-301",
            "diameter_mm": 2400.0,
            "shell_length_mm": 4000.0
        }))
        .unwrap();
        assert_eq!(p.saddle_a_mm, 600.0);
        assert_eq!(p.head_type, "EHA");
    }

    #[test]
    fn rejects_invalid_saddle_span() {
        let err = plan_horizontal_tank(&json!({
            "diameter_mm": 2000.0,
            "shell_length_mm": 1000.0,
            "saddle_a_mm": 600.0
        }));
        assert!(err.is_err());
    }

    #[test]
    fn wizard_manhole_specs_pass_validation_across_all_pn_tiers() {
        for (p, t, expect_pn) in [
            (1.0, 50.0, "PN16"),
            (2.0, 50.0, "PN25"),
            (3.0, 50.0, "PN40"),
            (4.0, 100.0, "PN63"),
        ] {
            let plan = plan_horizontal_tank(&json!({
                "diameter_mm": 2400.0,
                "shell_length_mm": 4000.0,
                "design_pressure_mpa": p,
                "design_temp_c": t
            }))
            .unwrap();
            let pn = standard_pn_for(&plan);
            assert_eq!(pn, expect_pn);
            let (mh_std, mh_dn, _) = wizard_manhole_for_pn(pn);
            assert!(
                crate::standards::spec::validate_manhole_spec(mh_std, mh_dn as f64, pn).is_ok(),
                "向导组合 {mh_std} DN{mh_dn} {pn} 必须通过标准表校验"
            );
        }
    }

    #[test]
    fn small_short_vessel_saddle_a_respects_standard_limit() {
        let plan = plan_horizontal_tank(&json!({
            "diameter_mm": 500.0,
            "shell_length_mm": 800.0
        }))
        .unwrap();
        // min(0.2 * 800 = 160, 0.5 * 250 = 125) = 125
        assert_eq!(plan.saddle_a_mm, 125.0);
        assert!(plan.saddle_a_mm <= 0.2 * 800.0 + 1e-6);
        assert!(plan.saddle_a_mm <= 0.5 * 250.0 + 1e-6);

        assert!(plan_horizontal_tank(&json!({
            "diameter_mm": 600.0,
            "shell_length_mm": 2000.0,
            "saddle_type": "A"
        }))
        .is_err());
        assert!(plan_horizontal_tank(&json!({
            "diameter_mm": 2000.0,
            "shell_length_mm": 4000.0,
            "saddle_type": "BIII"
        }))
        .is_err());
    }
}
