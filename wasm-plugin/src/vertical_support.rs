//! 立式容器支座四件套 —— `insert-vertical-support`：
//! 1. 耳式支座（`ear_lug`，NB/T 47065.3-2018 A1~A8 / B1~B8 / C1~C8，含贴壁垫板 + 左右双筋板 + 盖板 + 底板 + 地脚螺栓孔）
//! 2. 裙式支座（`skirt`，NB/T 47065 / HG/T 20582，含基础环板 + 地脚螺栓座盖板/筋板 + 检查孔 SM + 排气孔 SV）
//! 3. 腿式支座（`leg`，NB/T 47065.2-2018 AN/A、BN/B、CN/C，3~6 根支腿 + 方形底板 + 垫板 + 螺栓孔）
//! 4. 支承式支座（`bracket`，NB/T 47065.4-2018 A1~A6 钢板焊制 / B1~B8 钢管焊制）

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, radial_dir};
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct VerticalSupportInput {
    parent_id: String,
    support_type: String,
    #[serde(default)]
    ear_model: Option<String>,
    #[serde(default)]
    count: Option<u32>,
    #[serde(default)]
    start_angle_deg: Option<f64>,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    skirt_length_mm: Option<f64>,
    #[serde(default)]
    skirt_thickness_mm: Option<f64>,
    #[serde(default)]
    base_ring_width_mm: Option<f64>,
    #[serde(default)]
    base_ring_thickness_mm: Option<f64>,
    #[serde(default)]
    anchor_bolt_count: Option<u32>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    with_access_hole: Option<bool>,
    #[serde(default)]
    leg_type: Option<String>,
    #[serde(default)]
    leg_od_mm: Option<f64>,
    #[serde(default)]
    leg_length_mm: Option<f64>,
    #[serde(default)]
    bracket_model: Option<String>,
    #[serde(default)]
    ring_series: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn radial_box_yz(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    s_min: f64,
    s_max: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_in, s_min),
        pt(r_out, s_min),
        pt(r_out, s_max),
        pt(r_in, s_max),
    ];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    if x_start.abs() > 1e-9 {
        args["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: VerticalSupportInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let stype = input.support_type.trim().to_ascii_lowercase();
    if !matches!(stype.as_str(), "ear_lug" | "skirt" | "leg" | "bracket" | "rigid_ring") {
        return Err(invalid(
            "support_type",
            "立式支座类型只能是 ear_lug（耳座）/ skirt（裙座）/ leg（支腿）/ bracket（支承式支座）/ rigid_ring（刚性环支座）",
        ));
    }

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, t_shell) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid("parent_id", "立式支座当前只支持挂在筒节（shell）上"));
        }
        let slot = slots
            .iter()
            .find(|s| s.id == comp.id)
            .cloned()
            .ok_or_else(|| invalid("parent_id", "父件缺少串联槽位"))?;
        let d = comp
            .params
            .get("diameter_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少直径参数"))?;
        let t = comp
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少壁厚参数"))?;
        let basis = comp
            .params
            .get("diameter_basis")
            .and_then(|v| v.as_str())
            .unwrap_or("ID");
        let di = if basis.eq_ignore_ascii_case("OD") {
            d - 2.0 * t
        } else {
            d
        };
        (slot, di, t)
    };

    let r_out = di / 2.0 + t_shell;
    let grade = input.material.as_deref().unwrap_or("Q235B");
    let host_material = catalog::host_material(grade)?;
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let axial_pos = input.axial_pos_mm.unwrap_or(slot.length_mm * 0.5);
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos
    } else {
        slot.start_mm + axial_pos
    };
    let preview = store::is_preview();

    let id = doc.next_id(&stype);
    let mut params = Map::new();
    params.insert("support_type".into(), json!(stype));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("shell_od_mm".into(), json!(2.0 * r_out));
    params.insert("material".into(), json!(grade));

    let (comp_name, body, summary_spec) = match stype.as_str() {
        "ear_lug" => {
            let model = input
                .ear_model
                .as_deref()
                .unwrap_or("B6")
                .trim()
                .to_ascii_uppercase();
            let count = input.count.unwrap_or(4);
            if !(2..=8).contains(&count) {
                return Err(invalid("count", "耳式支座数量需在 2 ~ 8 个之间"));
            }
            let start_ang = input.start_angle_deg.unwrap_or(45.0);
            let dims = catalog::ear_lug_dims(&model);
            control::progress(0.2, &format!("创建耳式支座 {id}：{count}×{model}"));
            let (comp_id, cname, bname) = create_component(&format!("EAR_{model}_x{count}"))?;

            let mut first = true;
            for i in 0..count {
                let ang = (start_ang + (360.0 / count as f64) * (i as f64)) % 360.0;
                let op = if first { "new" } else { "join" };
                let hw = dims.base_width_mm / 2.0;
                let pad_hw = dims.pad_width_mm / 2.0;
                // 1) 底板（b1 × l1 × δ1）
                radial_box_yz(
                    &format!("Sk_EarBase_{comp_id}_{i}"),
                    r_out + dims.pad_thk_mm - 2.0,
                    r_out + dims.pad_thk_mm + dims.base_depth_mm,
                    -hw,
                    hw,
                    ang,
                    x_abs - dims.base_thk_mm / 2.0,
                    dims.base_thk_mm,
                    op,
                    &bname,
                )?;
                first = false;
                if !preview {
                    // 2) 贴壁垫板（b3 × l3 × δ3）
                    radial_box_yz(
                        &format!("Sk_EarPad_{comp_id}_{i}"),
                        r_out - 2.0,
                        r_out + dims.pad_thk_mm,
                        -pad_hw,
                        pad_hw,
                        ang,
                        x_abs - dims.base_thk_mm / 2.0 - 30.0,
                        dims.pad_height_mm,
                        "join",
                        &bname,
                    )?;
                    // 3) 左右双筋板（l2 × δ2 × H）
                    let web_offset = hw * 0.62;
                    for (side_idx, s_center) in [-web_offset, web_offset].iter().enumerate() {
                        radial_box_yz(
                            &format!("Sk_EarWeb_{comp_id}_{i}_{side_idx}"),
                            r_out + dims.pad_thk_mm - 2.0,
                            r_out + dims.pad_thk_mm + dims.web_depth_mm.min(dims.base_depth_mm),
                            s_center - dims.web_thk_mm / 2.0,
                            s_center + dims.web_thk_mm / 2.0,
                            ang,
                            x_abs + dims.base_thk_mm / 2.0 - 1.0,
                            dims.height_mm - dims.base_thk_mm,
                            "join",
                            &bname,
                        )?;
                    }
                    // 4) 盖板（6~8 号或 C 型，b4 × δ4）
                    if dims.cover_thk_mm > 0.0 {
                        radial_box_yz(
                            &format!("Sk_EarCover_{comp_id}_{i}"),
                            r_out + dims.pad_thk_mm + dims.base_depth_mm - dims.cover_width_mm,
                            r_out + dims.pad_thk_mm + dims.base_depth_mm,
                            -hw,
                            hw,
                            ang,
                            x_abs + dims.height_mm - dims.base_thk_mm / 2.0 - dims.cover_thk_mm,
                            dims.cover_thk_mm,
                            "join",
                            &bname,
                        )?;
                    }
                    // 5) 底板地脚螺栓孔（s1；双孔时 ±c/2）
                    let d = radial_dir(ang);
                    let t_dir = [0.0, d[2], -d[1]];
                    let r_hole = r_out + dims.pad_thk_mm + dims.base_depth_mm - dims.bolt_radial_offset_mm;
                    let offsets: Vec<f64> = if dims.bolt_pitch_mm > 1.0 {
                        vec![-dims.bolt_pitch_mm / 2.0, dims.bolt_pitch_mm / 2.0]
                    } else {
                        vec![0.0]
                    };
                    for s_off in offsets {
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": dims.bolt_hole_mm / 2.0,
                                "height": dims.base_thk_mm + 30.0,
                                "base": [
                                    x_abs - dims.base_thk_mm / 2.0 - 15.0,
                                    d[1] * r_hole + t_dir[1] * s_off,
                                    d[2] * r_hole + t_dir[2] * s_off,
                                ],
                                "axis": [1.0, 0.0, 0.0],
                                "operation": "cut",
                                "targets": [bname],
                            }),
                        )?;
                    }
                }
            }
            params.insert("ear_model".into(), json!(model));
            params.insert("count".into(), json!(count));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
            params.insert("standard".into(), json!("NB/T 47065.3-2018"));
            (cname, bname, format!("{count}×{model}"))
        }
        "skirt" => {
            let sk_len = input.skirt_length_mm.unwrap_or(2000.0);
            let sk_thk = input.skirt_thickness_mm.unwrap_or(t_shell.max(12.0));
            let default_bolt_spec = if di <= 1200.0 {
                "M24"
            } else if di <= 1800.0 {
                "M30"
            } else if di <= 2400.0 {
                "M36"
            } else if di <= 3200.0 {
                "M42"
            } else {
                "M48"
            };
            let chair = crate::process_rules_data::find_skirt_chair_dim(default_bolt_spec);
            let br_w = input
                .base_ring_width_mm
                .unwrap_or_else(|| chair.map(|c| c.cap_width_d_mm).unwrap_or(180.0));
            let br_t = input
                .base_ring_thickness_mm
                .unwrap_or_else(|| chair.map(|c| c.base_ring_ref_thk_mm).unwrap_or(28.0));
            let n_bolts = input.anchor_bolt_count.unwrap_or(12).clamp(4, 36);
            let dir = input
                .direction
                .as_deref()
                .unwrap_or("-X")
                .to_ascii_uppercase();
            let with_hole = input.with_access_hole.unwrap_or(true);
            if !(300.0..=10000.0).contains(&sk_len) {
                return Err(invalid("skirt_length_mm", "裙座高度需在 300 ~ 10000 mm 之间"));
            }
            let x0 = if dir == "+X" {
                slot.end_mm()
            } else {
                slot.start_mm - sk_len
            };
            control::progress(0.2, &format!("创建裙座 {id}：DN{di:.0} × H{sk_len:.0}"));
            let (comp_id, cname, bname) = create_component(&format!("SKIRT_DN{di:.0}"))?;

            // 1) 裙座筒体
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_out,
                    "height": sk_len,
                    "base": [x0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": (r_out - sk_thk).max(50.0),
                    "height": sk_len + 20.0,
                    "base": [x0 - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;

            if !preview {
                // 2) 基础环板 + 盖环板（地脚螺栓座）
                let br_x = if dir == "+X" { x0 + sk_len - br_t } else { x0 };
                let r_br_out = r_out + br_w * 0.7;
                let r_br_in = (r_out - sk_thk - br_w * 0.3).max(50.0);
                let br_body = format!("{bname}_base");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_br_out,
                        "height": br_t,
                        "base": [br_x, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": br_body,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_br_in,
                        "height": br_t + 20.0,
                        "base": [br_x - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [br_body],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [br_body],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;

                // 地脚螺栓座盖板与竖筋（高 220mm）
                let chair_h = 220.0;
                let cap_x = if dir == "+X" {
                    x0 + sk_len - chair_h
                } else {
                    x0 + chair_h - 18.0
                };
                let cap_body = format!("{bname}_cap");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_br_out,
                        "height": 18.0,
                        "base": [cap_x, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": cap_body,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_out - 2.0,
                        "height": 38.0,
                        "base": [cap_x - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [cap_body],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [cap_body],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;

                // 环向均布地脚螺栓孔 + 筋板
                let r_bolt = r_out + br_w * 0.38;
                let rib_x0 = if dir == "+X" {
                    x0 + sk_len - chair_h
                } else {
                    x0 + br_t - 1.0
                };
                for i in 0..n_bolts {
                    let ang = (360.0 / n_bolts as f64) * (i as f64) + (180.0 / n_bolts as f64);
                    let d = radial_dir(ang);
                    // 螺栓孔
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": chair.map(|c| c.bolt_hole_d2_mm * 0.5).unwrap_or(20.0),
                            "height": chair_h + 40.0,
                            "base": [rib_x0 - 20.0, d[1] * r_bolt, d[2] * r_bolt],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                    // 螺栓座侧筋板
                    radial_box_yz(
                        &format!("Sk_SkirtRib_{comp_id}_{i}"),
                        r_out - 2.0,
                        r_br_out - 2.0,
                        chair.map(|c| c.rib_clear_span_l3_mm * 0.5).unwrap_or(35.0),
                        chair.map(|c| c.rib_clear_span_l3_mm * 0.5 + c.rib_thickness_mm).unwrap_or(47.0),
                        ang,
                        rib_x0,
                        chair_h - br_t,
                        "join",
                        &bname,
                    )?;
                }

                // 3) 检查孔 SM（DN500）与顶部 2×Ø80 排气孔 SV
                if with_hole && sk_len >= 900.0 {
                    let hole_x = x0 + sk_len * 0.5;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": 250.0,
                            "height": r_out * 1.4,
                            "base": [hole_x, 0.0, 0.0],
                            "axis": [0.0, 1.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                    // 排气孔 SV（距顶部切线 200 mm，0°/180° 穿透）
                    let sv_x = if dir == "+X" {
                        x0 + 200.0
                    } else {
                        x0 + sk_len - 200.0
                    };
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": 40.0,
                            "height": r_out * 2.4,
                            "base": [sv_x, -r_out * 1.2, 0.0],
                            "axis": [0.0, 1.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
            }
            params.insert("skirt_length_mm".into(), json!(sk_len));
            params.insert("skirt_thickness_mm".into(), json!(sk_thk));
            params.insert("base_ring_width_mm".into(), json!(br_w));
            params.insert("base_ring_thickness_mm".into(), json!(br_t));
            params.insert("anchor_bolt_count".into(), json!(n_bolts));
            if let Some(ch) = chair {
                params.insert("anchor_bolt_spec".into(), json!(ch.bolt_spec));
                params.insert("chair_height_mm".into(), json!(ch.height_a_mm));
            }
            params.insert("direction".into(), json!(dir));
            params.insert("with_access_hole".into(), json!(with_hole));
            params.insert("standard".into(), json!("NB/T 47065 / HG/T 20582"));
            (cname, bname, format!("裙座 H={sk_len:.0}×δ{sk_thk:.0} ({n_bolts}螺栓)"))
        }
        "leg" => {
            let leg_type = input
                .leg_type
                .as_deref()
                .unwrap_or("BN")
                .trim()
                .to_ascii_uppercase();
            let std_leg = catalog::leg_support_dims_for(&leg_type, di);
            let count = input.count.unwrap_or(std_leg.count);
            if !(3..=6).contains(&count) {
                return Err(invalid("count", "支腿数量需在 3 ~ 6 根之间"));
            }
            let leg_od = input.leg_od_mm.unwrap_or(std_leg.pipe_od_mm);
            let leg_len = input.leg_length_mm.unwrap_or(std_leg.max_len_mm);
            let start_ang = input.start_angle_deg.unwrap_or(45.0);
            let dir = input
                .direction
                .as_deref()
                .unwrap_or("-X")
                .to_ascii_uppercase();
            let x0 = if dir == "+X" {
                slot.end_mm() - 250.0
            } else {
                slot.start_mm - leg_len + 250.0
            };
            control::progress(0.2, &format!("创建支腿 {id}：{count}×{leg_type} Ø{leg_od:.0}×L{leg_len:.0}"));
            let (comp_id, cname, bname) = create_component(&format!("LEG_{leg_type}_x{count}"))?;

            let mut first = true;
            for i in 0..count {
                let ang = (start_ang + (360.0 / count as f64) * (i as f64)) % 360.0;
                let d = radial_dir(ang);
                let r_leg = r_out + leg_od * 0.35;
                let op = if first { "new" } else { "join" };
                if leg_type.starts_with('A') {
                    // AN/A 角钢支腿（L 型两肢：leg_od × wall）
                    let w = leg_od;
                    let tw = std_leg.pipe_wall_mm.max(6.0);
                    radial_box_yz(
                        &format!("Sk_LegA1_{comp_id}_{i}"),
                        r_leg - w * 0.5,
                        r_leg + w * 0.5,
                        -w * 0.5,
                        -w * 0.5 + tw,
                        ang,
                        x0,
                        leg_len,
                        op,
                        &bname,
                    )?;
                    first = false;
                    radial_box_yz(
                        &format!("Sk_LegA2_{comp_id}_{i}"),
                        r_leg - w * 0.5,
                        r_leg - w * 0.5 + tw,
                        -w * 0.5,
                        w * 0.5,
                        ang,
                        x0,
                        leg_len,
                        "join",
                        &bname,
                    )?;
                } else if leg_type.starts_with('C') {
                    // CN/C H 型钢支腿（两翼缘 + 中间腹板）
                    let w = leg_od;
                    let tf = std_leg.pipe_wall_mm.max(10.0);
                    let tw = 8.0;
                    radial_box_yz(
                        &format!("Sk_LegCF1_{comp_id}_{i}"),
                        r_leg - w * 0.5,
                        r_leg - w * 0.5 + tf,
                        -w * 0.5,
                        w * 0.5,
                        ang,
                        x0,
                        leg_len,
                        op,
                        &bname,
                    )?;
                    first = false;
                    radial_box_yz(
                        &format!("Sk_LegCF2_{comp_id}_{i}"),
                        r_leg + w * 0.5 - tf,
                        r_leg + w * 0.5,
                        -w * 0.5,
                        w * 0.5,
                        ang,
                        x0,
                        leg_len,
                        "join",
                        &bname,
                    )?;
                    radial_box_yz(
                        &format!("Sk_LegCW_{comp_id}_{i}"),
                        r_leg - w * 0.5 + tf - 1.0,
                        r_leg + w * 0.5 - tf + 1.0,
                        -tw * 0.5,
                        tw * 0.5,
                        ang,
                        x0,
                        leg_len,
                        "join",
                        &bname,
                    )?;
                } else {
                    // BN/B 钢管支腿
                    let base_pt = [x0, d[1] * r_leg, d[2] * r_leg];
                    if first {
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": leg_od / 2.0,
                                "height": leg_len,
                                "base": base_pt,
                                "axis": [1.0, 0.0, 0.0],
                                "operation": "new",
                                "body_name": bname,
                            }),
                        )?;
                        first = false;
                    } else {
                        let leg_i = format!("{bname}_{i}");
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": leg_od / 2.0,
                                "height": leg_len,
                                "base": base_pt,
                                "axis": [1.0, 0.0, 0.0],
                                "operation": "new",
                                "body_name": leg_i,
                            }),
                        )?;
                        cmd(
                            "solid.combine",
                            json!({
                                "target": bname,
                                "tools": [leg_i],
                                "operation": "join",
                                "touching": "one_body",
                                "keep_tools": false,
                            }),
                        )?;
                    }
                }
                // 支腿方形底板（B × B × δb）+ 地脚螺栓孔（db）+ 贴壁垫板（Ax × Aφ）
                if !preview {
                    let foot_x = if dir == "+X" { x0 + leg_len - std_leg.base_thk_mm } else { x0 };
                    let hb = std_leg.base_width_mm / 2.0;
                    radial_box_yz(
                        &format!("Sk_LegFoot_{comp_id}_{i}"),
                        r_leg - hb,
                        r_leg + hb,
                        -hb,
                        hb,
                        ang,
                        foot_x,
                        std_leg.base_thk_mm,
                        "join",
                        &bname,
                    )?;
                    let pad_x = if dir == "+X" { x0 } else { x0 + leg_len - std_leg.wear_h_mm };
                    radial_box_yz(
                        &format!("Sk_LegPad_{comp_id}_{i}"),
                        r_out - 2.0,
                        r_out + 8.0,
                        -std_leg.wear_w_mm / 2.0,
                        std_leg.wear_w_mm / 2.0,
                        ang,
                        pad_x,
                        std_leg.wear_h_mm,
                        "join",
                        &bname,
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": std_leg.bolt_hole_mm / 2.0,
                            "height": std_leg.base_thk_mm + 20.0,
                            "base": [foot_x - 10.0, d[1] * r_leg, d[2] * r_leg],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
            }
            params.insert("leg_type".into(), json!(leg_type));
            params.insert("count".into(), json!(count));
            params.insert("leg_od_mm".into(), json!(leg_od));
            params.insert("leg_length_mm".into(), json!(leg_len));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("standard".into(), json!("NB/T 47065.2-2018"));
            (cname, bname, format!("{count}×{leg_type} Ø{leg_od:.0} L={leg_len:.0}"))
        }
        "bracket" => {
            let model = input
                .bracket_model
                .as_deref()
                .or(input.ear_model.as_deref())
                .unwrap_or("A")
                .trim()
                .to_ascii_uppercase();
            let count = input.count.unwrap_or(4);
            if !(2..=8).contains(&count) {
                return Err(invalid("count", "支承式支座数量需在 2 ~ 8 个之间"));
            }
            let start_ang = input.start_angle_deg.unwrap_or(45.0);
            let dir = input
                .direction
                .as_deref()
                .unwrap_or("-X")
                .to_ascii_uppercase();
            let dims = catalog::bracket_support_dims(&model, di);
            let x_foot = if dir == "+X" {
                slot.end_mm() + dims.height_mm - dims.base_thk_mm
            } else {
                slot.start_mm - dims.height_mm
            };
            let x_col0 = if dir == "+X" { slot.end_mm() } else { x_foot + dims.base_thk_mm };
            let col_h = (dims.height_mm - dims.base_thk_mm).max(80.0);
            let x_pad = if dir == "+X" { slot.end_mm() - dims.pad_thk_mm } else { slot.start_mm };
            control::progress(0.2, &format!("创建支承式支座 {id}：{count}×{model}"));
            let (comp_id, cname, bname) = create_component(&format!("BRACKET_{model}_x{count}"))?;

            let mut first = true;
            for i in 0..count {
                let ang = (start_ang + (360.0 / count as f64) * (i as f64)) % 360.0;
                let d = radial_dir(ang);
                let op = if first { "new" } else { "join" };
                let r_center = r_out * 0.78;
                let hb = dims.base_b_mm * 0.5;
                let hl = dims.base_l_mm * 0.5;
                // 1) 底板
                radial_box_yz(
                    &format!("Sk_BrkBase_{comp_id}_{i}"),
                    r_center - hl,
                    r_center + hl,
                    -hb,
                    hb,
                    ang,
                    x_foot,
                    dims.base_thk_mm,
                    op,
                    &bname,
                )?;
                first = false;
                if !preview {
                    // 2) 贴壁/封头垫板（pad_w × pad_h × δ3）
                    radial_box_yz(
                        &format!("Sk_BrkPad_{comp_id}_{i}"),
                        r_center - dims.pad_h_mm * 0.5,
                        r_center + dims.pad_h_mm * 0.5,
                        -dims.pad_w_mm * 0.5,
                        dims.pad_w_mm * 0.5,
                        ang,
                        x_pad,
                        dims.pad_thk_mm,
                        "join",
                        &bname,
                    )?;
                    if dims.is_pipe {
                        // B 型：圆管支柱
                        let col_name = format!("{bname}_col_{i}");
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": dims.col_od_mm * 0.5,
                                "height": col_h + 2.0,
                                "base": [x_col0 - 1.0, d[1] * r_center, d[2] * r_center],
                                "axis": [1.0, 0.0, 0.0],
                                "operation": "new",
                                "body_name": col_name,
                            }),
                        )?;
                        cmd(
                            "solid.combine",
                            json!({
                                "target": bname,
                                "tools": [col_name],
                                "operation": "join",
                                "touching": "one_body",
                                "keep_tools": false,
                            }),
                        )?;
                    } else {
                        // A 型：主腹板 + 左右双侧筋板
                        radial_box_yz(
                            &format!("Sk_BrkWeb_{comp_id}_{i}"),
                            r_center - hl * 0.85,
                            r_center + hl * 0.85,
                            -dims.web_thk_mm * 0.5,
                            dims.web_thk_mm * 0.5,
                            ang,
                            x_col0 - 1.0,
                            col_h + 2.0,
                            "join",
                            &bname,
                        )?;
                        let side_s = hb * 0.65;
                        for (s_idx, s_pos) in [-side_s, side_s].iter().enumerate() {
                            radial_box_yz(
                                &format!("Sk_BrkRib_{comp_id}_{i}_{s_idx}"),
                                r_center - hl * 0.75,
                                r_center + hl * 0.75,
                                s_pos - dims.web_thk_mm * 0.5,
                                s_pos + dims.web_thk_mm * 0.5,
                                ang,
                                x_col0 - 1.0,
                                col_h + 2.0,
                                "join",
                                &bname,
                            )?;
                        }
                    }
                    // 地脚螺栓孔
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": dims.bolt_hole_mm * 0.5,
                            "height": dims.base_thk_mm + 20.0,
                            "base": [x_foot - 10.0, d[1] * r_center, d[2] * r_center],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
            }
            params.insert("bracket_model".into(), json!(model));
            params.insert("count".into(), json!(count));
            params.insert("height_mm".into(), json!(dims.height_mm));
            params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("standard".into(), json!("NB/T 47065.4-2018"));
            (cname, bname, format!("{count}×{model} H={:.0}", dims.height_mm))
        }
        "rigid_ring" => {
            let series = input
                .ring_series
                .as_deref()
                .unwrap_or("A")
                .trim()
                .to_ascii_uppercase();
            let dims = catalog::ring_support_dims(&series, di);
            let start_ang = input.start_angle_deg.unwrap_or(45.0);
            control::progress(0.2, &format!("创建刚性环支座 {id}：{}-DN{:.0}", dims.series, dims.di_mm));
            let (comp_id, cname, bname) =
                create_component(&format!("RIGID_RING_{}_DN{:.0}", dims.series, dims.di_mm))?;

            let r_ring_out = r_out + dims.ring_width_mm;
            let x_bot = x_abs - dims.height_h_mm * 0.5;
            let x_top = x_abs + dims.height_h_mm * 0.5 - dims.ring_thk_mm;

            // 底环
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_ring_out,
                    "height": dims.ring_thk_mm,
                    "base": [x_bot, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_out - 2.0,
                    "height": dims.ring_thk_mm + 20.0,
                    "base": [x_bot - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;

            if !preview {
                // 顶环
                let top_b = format!("{bname}_top");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_ring_out,
                        "height": dims.ring_thk_mm,
                        "base": [x_top, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": top_b,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_out - 2.0,
                        "height": dims.ring_thk_mm + 20.0,
                        "base": [x_top - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [top_b],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [top_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
                // 环向均布支耳双筋板
                for i in 0..dims.ear_count {
                    let ang = (start_ang + (360.0 / dims.ear_count as f64) * (i as f64)) % 360.0;
                    for (side_idx, s_off) in [-70.0_f64, 70.0_f64].iter().enumerate() {
                        radial_box_yz(
                            &format!("Sk_RRRib_{comp_id}_{i}_{side_idx}"),
                            r_out - 2.0,
                            r_ring_out - 2.0,
                            s_off - dims.ring_thk_mm * 0.5,
                            s_off + dims.ring_thk_mm * 0.5,
                            ang,
                            x_bot + dims.ring_thk_mm - 1.0,
                            dims.height_h_mm - 2.0 * dims.ring_thk_mm + 2.0,
                            "join",
                            &bname,
                        )?;
                    }
                }
            }

            params.insert("ring_series".into(), json!(dims.series));
            params.insert("ear_count".into(), json!(dims.ear_count));
            params.insert("height_mm".into(), json!(dims.height_h_mm));
            params.insert("ring_width_mm".into(), json!(dims.ring_width_mm));
            params.insert("bolt_dia_mm".into(), json!(dims.bolt_dia_mm));
            params.insert("mass_kg".into(), json!(dims.mass_kg));
            params.insert("standard".into(), json!("NB/T 47065.5-2018"));
            (
                cname,
                bname,
                format!("刚性环 {}{:.0} ({}支耳 M{})", dims.series, dims.di_mm, dims.ear_count, dims.bolt_dia_mm),
            )
        }
        _ => unreachable!(),
    };

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "vertical_support".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "vertical_support",
        "support_type": stype,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "spec": summary_spec,
        "data_revision": revision,
    }))
}
