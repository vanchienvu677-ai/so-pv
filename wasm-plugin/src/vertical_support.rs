//! 立式容器支座四件套 —— `insert-vertical-support`：
//! 1. 耳式支座（`ear_lug`，NB/T 47065.3-2018 A1~A8 / B1~B8 / C1~C8，含贴壁垫板 + 左右双筋板 + 盖板 + 底板 + 地脚螺栓孔）
//! 2. 裙式支座（`skirt`，NB/T 47041-2014，含基础环板 + 地脚螺栓座盖板/筋板 + 检查孔 SM + 排气孔 SV）
//! 3. 腿式支座（`leg`，NB/T 47065.2-2018 AN/A、BN/B、CN/C，3~6 根支腿 + 方形底板 + 垫板 + 螺栓孔）
//! 4. 支承式支座（`bracket`，NB/T 47065.4-2018 A1~A6 钢板焊制 / B1~B8 钢管焊制）

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, cut_bolt_circle_pattern, radial_dir};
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
    radial_box_yz_feature(
        sk_name, r_in, r_out, s_min, s_max, angle_deg, x_start, x_len, operation, body,
    )
    .map(|_| ())
}

/// 同 `radial_box_yz`，但返回 extrude 特征名，便于用 `solid.pattern.circular` 复制成一圈筋板。
fn radial_box_yz_feature(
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
) -> Result<String, PluginError> {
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
    let reply = cmd("solid.extrude", args)?;
    Ok(reply
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(sk_name)
        .to_string())
}

/// 弧形贴壁垫板：在 YZ 平面画“外弧 + 径向边 + 内弧 + 径向边”的环扇区，沿 +X 拉伸。
/// 用于支腿/支承式支座与圆筒贴合的真实弧面垫板，而不是平板。
fn extrude_arc_pad(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    angle_deg: f64,
    half_angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let a0 = (angle_deg - half_angle_deg).to_radians();
    let a1 = (angle_deg + half_angle_deg).to_radians();
    let p = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [0.0, 0.0],
            "start": p(r_out, a0),
            "end": p(r_out, a1),
            "clockwise": false,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [p(r_out, a1), p(r_in, a1)] }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [0.0, 0.0],
            "start": p(r_in, a1),
            "end": p(r_in, a0),
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [p(r_in, a0), p(r_out, a0)] }),
    )?;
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

/// 径向-轴向平面内的三角形筋板：平面 x 轴指向径向、y 轴指向支腿轴向，法向为切向。
/// 通过自定义草图平面 + 拉伸厚度生成真实三角筋，而不是矩形板。
#[allow(clippy::too_many_arguments)]
fn extrude_radial_rib(
    sk_name: &str,
    angle_deg: f64,
    x_base: f64,
    axial_sign: f64,
    r_leg: f64,
    leg_r: f64,
    base_half: f64,
    rib_h: f64,
    rib_t: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let plane = json!({
        "origin": [x_base, 0.0, 0.0],
        "x_dir": [0.0, d[1], d[2]],
        "y_dir": [axial_sign, 0.0, 0.0],
    });
    cmd("sketch.create", json!({ "plane": plane, "name": sk_name }))?;
    let r0 = (r_leg - leg_r * 0.06).max(leg_r + 2.0);
    let r1 = (base_half - rib_t * 1.2).max(r0 + 10.0);
    cmd(
        "sketch.line",
        json!({
            "points": [[r0, 0.0], [r1, 0.0], [r0, rib_h]],
            "closed": true,
        }),
    )?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": rib_t,
        "direction": "positive",
        "operation": operation,
        "start_offset": -rib_t * 0.5,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: VerticalSupportInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let stype = input.support_type.trim().to_ascii_lowercase();
    if !matches!(
        stype.as_str(),
        "ear_lug" | "skirt" | "leg" | "bracket" | "rigid_ring"
    ) {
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
            return Err(invalid(
                "parent_id",
                "立式支座当前只支持挂在筒节（shell）上",
            ));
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

            // 精细化单组种子耳座（底板 + 贴壁垫板 + 左右双筋板 + 盖板 + 地脚螺栓孔）+ solid.pattern.circular 环形阵列（56~112次→~16次）
            let ang = start_ang.rem_euclid(360.0);
            let hw = dims.base_width_mm / 2.0;
            let pad_hw = dims.pad_width_mm / 2.0;
            // 1) 底板（b1 × l1 × δ1）
            radial_box_yz(
                &format!("Sk_EarBase_{comp_id}_0"),
                r_out + dims.pad_thk_mm - 2.0,
                r_out + dims.pad_thk_mm + dims.base_depth_mm,
                -hw,
                hw,
                ang,
                x_abs - dims.base_thk_mm / 2.0,
                dims.base_thk_mm,
                "new",
                &bname,
            )?;
            if !preview {
                // 2) 贴壁垫板（b3 × l3 × δ3）
                radial_box_yz(
                    &format!("Sk_EarPad_{comp_id}_0"),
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
                        &format!("Sk_EarWeb_{comp_id}_0_{side_idx}"),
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
                        &format!("Sk_EarCover_{comp_id}_0"),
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
                let r_hole =
                    r_out + dims.pad_thk_mm + dims.base_depth_mm - dims.bolt_radial_offset_mm;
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
                // 6) 环形阵列其余 (count - 1) 组耳座并合并为单实体
                if count > 1 {
                    let rep = cmd(
                        "solid.pattern.circular",
                        json!({
                            "bodies": [bname],
                            "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                            "count": count,
                            "angle": "360 deg",
                            "reversed": true,
                            "body_name_template": format!("{bname}_ear{{i}}"),
                            "body_name_start": 1,
                        }),
                    )?;
                    let mut tools: Vec<String> = Vec::new();
                    if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(n) = v.as_str() {
                                tools.push(n.to_string());
                            }
                        }
                    }
                    if !tools.is_empty() {
                        let _ = cmd(
                            "solid.combine",
                            json!({
                                "target": bname,
                                "tools": tools,
                                "operation": "join",
                                "keep_tools": false,
                            }),
                        );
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
                return Err(invalid(
                    "skirt_length_mm",
                    "裙座高度需在 300 ~ 10000 mm 之间",
                ));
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
                // 地脚螺栓孔：1 次环形切除 + 1 次圆周阵列，替代逐孔切除
                let bolt_hole_r = chair.map(|c| c.bolt_hole_d2_mm * 0.5).unwrap_or(20.0);
                cut_bolt_circle_pattern(
                    &bname,
                    &format!("SkirtBolt_{comp_id}"),
                    [rib_x0 - 20.0, 0.0, 0.0],
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    r_bolt,
                    bolt_hole_r,
                    0.0,
                    chair_h + 40.0,
                    n_bolts as u32,
                    true,
                )?;

                // 螺栓座左右双竖筋（±l3/2，对称夹持每个地脚螺栓孔，NB/T 47041-2014）：
                // 先建 1 组左右双筋，再绕筒体轴线圆周阵列成 n_bolts 组（仅 7 次调用）
                let ang0 = 180.0 / n_bolts as f64;
                let half_span = chair.map(|c| c.rib_clear_span_l3_mm * 0.5).unwrap_or(35.0);
                let rib_t = chair.map(|c| c.rib_thickness_mm).unwrap_or(12.0);
                let rib_l = radial_box_yz_feature(
                    &format!("Sk_SkirtRibL_{comp_id}_0"),
                    r_out - 2.0,
                    r_br_out - 2.0,
                    -(half_span + rib_t),
                    -half_span,
                    ang0,
                    rib_x0,
                    chair_h - br_t,
                    "join",
                    &bname,
                )?;
                let rib_r = radial_box_yz_feature(
                    &format!("Sk_SkirtRibR_{comp_id}_0"),
                    r_out - 2.0,
                    r_br_out - 2.0,
                    half_span,
                    half_span + rib_t,
                    ang0,
                    rib_x0,
                    chair_h - br_t,
                    "join",
                    &bname,
                )?;
                if n_bolts > 1 {
                    cmd(
                        "solid.pattern.circular",
                        json!({
                            "features": [rib_l, rib_r],
                            "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                            "count": n_bolts,
                            "angle": "360 deg",
                        }),
                    )?;
                }

                // 3) 检查孔 SM（DN500 + 焊制加强套管，NB/T 47041-2014）与顶部 2×Ø80 排气孔 SV
                if with_hole && sk_len >= 900.0 {
                    let hole_x = x0 + sk_len * 0.5;
                    let sm_r_in = 250.0;
                    let sm_wall = sk_thk.max(12.0);
                    let sm_len = 160.0;
                    let sm_collar = format!("{bname}_sm");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": sm_r_in + sm_wall,
                            "height": sm_len,
                            "base": [hole_x, r_out - sm_len * 0.5, 0.0],
                            "axis": [0.0, 1.0, 0.0],
                            "operation": "new",
                            "body_name": sm_collar,
                        }),
                    )?;
                    cmd(
                        "solid.combine",
                        json!({
                            "target": bname,
                            "tools": [sm_collar],
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": sm_r_in,
                            "height": r_out * 1.6,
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
            params.insert("standard".into(), json!("NB/T 47041-2014"));
            (
                cname,
                bname,
                format!("裙座 H={sk_len:.0}×δ{sk_thk:.0} ({n_bolts}螺栓)"),
            )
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
            // A/B/C 为带垫板型，AN/BN/CN 为不带垫板型（NB/T 47065.2 表 1）
            let with_pad = matches!(leg_type.as_str(), "A" | "B" | "C");
            let x_bottom = if dir == "+X" { x0 + leg_len } else { x0 };
            let x_top = if dir == "+X" { x0 } else { x0 + leg_len };
            let x_foot = if dir == "+X" {
                x_bottom - std_leg.base_thk_mm
            } else {
                x_bottom
            };
            let axial_sign = if dir == "+X" { -1.0 } else { 1.0 };
            control::progress(
                0.2,
                &format!("创建支腿 {id}：{count}×{leg_type} Ø{leg_od:.0}×L{leg_len:.0}"),
            );
            let (comp_id, cname, bname) = create_component(&format!("LEG_{leg_type}_x{count}"))?;

            // 精细化单根种子支腿（含角钢/H型钢/钢管截面 + 底板 + 顶盖 + 弧形垫板 + 4 块三角筋板 + 地脚孔）+ solid.pattern.circular 环形阵列（186次→~26次）
            let ang = start_ang.rem_euclid(360.0);
            let d = radial_dir(ang);
            let r_leg = r_out + leg_od * 0.5 + 2.0;
            if leg_type.starts_with('A') {
                let w = leg_od;
                let tw = std_leg.pipe_wall_mm.max(5.0);
                radial_box_yz(
                    &format!("Sk_LegA1_{comp_id}_0"),
                    r_leg - w * 0.5,
                    r_leg + w * 0.5,
                    -w * 0.5,
                    -w * 0.5 + tw,
                    ang,
                    x_bottom,
                    leg_len,
                    "new",
                    &bname,
                )?;
                radial_box_yz(
                    &format!("Sk_LegA2_{comp_id}_0"),
                    r_leg - w * 0.5,
                    r_leg - w * 0.5 + tw,
                    -w * 0.5,
                    w * 0.5,
                    ang,
                    x_bottom,
                    leg_len,
                    "join",
                    &bname,
                )?;
            } else if leg_type.starts_with('C') {
                let w = leg_od;
                let tf = std_leg.pipe_wall_mm.max(8.0);
                let tw = (tf * 0.62).max(7.0);
                radial_box_yz(
                    &format!("Sk_LegCF1_{comp_id}_0"),
                    r_leg - w * 0.5,
                    r_leg - w * 0.5 + tf,
                    -w * 0.5,
                    w * 0.5,
                    ang,
                    x_bottom,
                    leg_len,
                    "new",
                    &bname,
                )?;
                radial_box_yz(
                    &format!("Sk_LegCF2_{comp_id}_0"),
                    r_leg + w * 0.5 - tf,
                    r_leg + w * 0.5,
                    -w * 0.5,
                    w * 0.5,
                    ang,
                    x_bottom,
                    leg_len,
                    "join",
                    &bname,
                )?;
                radial_box_yz(
                    &format!("Sk_LegCW_{comp_id}_0"),
                    r_leg - w * 0.5 + tf - 1.0,
                    r_leg + w * 0.5 - tf + 1.0,
                    -tw * 0.5,
                    tw * 0.5,
                    ang,
                    x_bottom,
                    leg_len,
                    "join",
                    &bname,
                )?;
            } else {
                let base_pt = [x_bottom, d[1] * r_leg, d[2] * r_leg];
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
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (leg_od / 2.0 - std_leg.pipe_wall_mm).max(1.0),
                        "height": leg_len + 2.0,
                        "base": [x_bottom - 1.0, d[1] * r_leg, d[2] * r_leg],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }
            if !preview {
                radial_box_yz(
                    &format!("Sk_LegFoot_{comp_id}_0"),
                    r_leg - std_leg.base_width_mm / 2.0,
                    r_leg + std_leg.base_width_mm / 2.0,
                    -std_leg.base_width_mm / 2.0,
                    std_leg.base_width_mm / 2.0,
                    ang,
                    x_foot,
                    std_leg.base_thk_mm,
                    "join",
                    &bname,
                )?;
                let cap_t = (std_leg.pipe_wall_mm * 1.4).max(8.0);
                let cap_x = if dir == "+X" { x_top } else { x_top - cap_t };
                radial_box_yz(
                    &format!("Sk_LegCap_{comp_id}_0"),
                    r_leg - std_leg.cap_width_mm / 2.0,
                    r_leg + std_leg.cap_width_mm / 2.0,
                    -std_leg.cap_depth_mm / 2.0,
                    std_leg.cap_depth_mm / 2.0,
                    ang,
                    cap_x,
                    cap_t,
                    "join",
                    &bname,
                )?;
                if with_pad {
                    let half_ang = (std_leg.wear_w_mm / (2.0 * (r_out + 0.5)))
                        .to_degrees()
                        .clamp(6.0, 40.0);
                    let pad_x = x_top - std_leg.wear_h_mm * 0.5;
                    extrude_arc_pad(
                        &format!("Sk_LegPad_{comp_id}_0"),
                        r_out - 1.0,
                        r_out + t_shell,
                        ang,
                        half_ang,
                        pad_x,
                        std_leg.wear_h_mm,
                        "join",
                        &bname,
                    )?;
                }
                let rib_h = (leg_od * 0.85).min(leg_len * 0.30).max(40.0);
                let rib_t = (std_leg.base_thk_mm * 0.55).max(6.0);
                let rib_base = if dir == "+X" {
                    x_bottom - std_leg.base_thk_mm
                } else {
                    x_bottom + std_leg.base_thk_mm
                };
                for k in 0..4 {
                    let rib_ang = ang + 45.0 + 90.0 * (k as f64);
                    extrude_radial_rib(
                        &format!("Sk_LegRib_{comp_id}_0_{k}"),
                        rib_ang,
                        rib_base,
                        axial_sign,
                        r_leg,
                        leg_od * 0.5,
                        std_leg.base_width_mm * 0.5,
                        rib_h,
                        rib_t,
                        "join",
                        &bname,
                    )?;
                }
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": std_leg.bolt_hole_mm / 2.0,
                        "height": std_leg.base_thk_mm + 20.0,
                        "base": [x_foot - 10.0, d[1] * r_leg, d[2] * r_leg],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }
            if count > 1 {
                let rep = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [bname],
                        "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                        "count": count,
                        "angle": "360 deg",
                        "reversed": true,
                        "body_name_template": format!("{bname}_leg{{i}}"),
                        "body_name_start": 1,
                    }),
                )?;
                let mut leg_tools: Vec<String> = Vec::new();
                if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                    for v in arr {
                        if let Some(n) = v.as_str() {
                            leg_tools.push(n.to_string());
                        }
                    }
                }
                if !leg_tools.is_empty() {
                    let _ = cmd(
                        "solid.combine",
                        json!({
                            "target": bname,
                            "tools": leg_tools,
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    );
                }
            }
            params.insert("leg_type".into(), json!(leg_type));
            params.insert("with_pad".into(), json!(with_pad));
            params.insert("count".into(), json!(count));
            params.insert("leg_od_mm".into(), json!(leg_od));
            params.insert("leg_wall_mm".into(), json!(std_leg.pipe_wall_mm));
            params.insert("leg_length_mm".into(), json!(leg_len));
            params.insert("base_width_mm".into(), json!(std_leg.base_width_mm));
            params.insert("base_thk_mm".into(), json!(std_leg.base_thk_mm));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("standard".into(), json!("NB/T 47065.2-2018"));
            (
                cname,
                bname,
                format!(
                    "{count}×{leg_type} Ø{leg_od:.0}×{:.1} L={leg_len:.0}",
                    std_leg.pipe_wall_mm
                ),
            )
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
            let x_col0 = if dir == "+X" {
                slot.end_mm()
            } else {
                x_foot + dims.base_thk_mm
            };
            let col_h = (dims.height_mm - dims.base_thk_mm).max(80.0);
            let x_pad = if dir == "+X" {
                slot.end_mm() - dims.pad_thk_mm
            } else {
                slot.start_mm
            };
            control::progress(0.2, &format!("创建支承式支座 {id}：{count}×{model}"));
            let (comp_id, cname, bname) = create_component(&format!("BRACKET_{model}_x{count}"))?;

            // 精细化单组种子支承式支座 + solid.pattern.circular 环形阵列（~80次→~18次）
            let ang = start_ang.rem_euclid(360.0);
            let d = radial_dir(ang);
            let hb = dims.base_b_mm * 0.5;
            let hl = dims.base_l_mm * 0.5;
            let r_center = r_out + hl - 2.0;
            radial_box_yz(
                &format!("Sk_BrkBase_{comp_id}_0"),
                r_center - hl,
                r_center + hl,
                -hb,
                hb,
                ang,
                x_foot,
                dims.base_thk_mm,
                "new",
                &bname,
            )?;
            if !preview {
                let half_ang = (dims.pad_w_mm / (2.0 * (r_out + 0.5)))
                    .to_degrees()
                    .clamp(6.0, 45.0);
                extrude_arc_pad(
                    &format!("Sk_BrkPad_{comp_id}_0"),
                    r_out - 1.0,
                    r_out + dims.pad_thk_mm,
                    ang,
                    half_ang,
                    x_pad,
                    dims.pad_h_mm,
                    "join",
                    &bname,
                )?;
                let cap_t = (dims.base_thk_mm * 0.8).max(10.0);
                let cap_x = if dir == "+X" {
                    slot.end_mm()
                } else {
                    slot.start_mm - cap_t
                };
                if dims.is_pipe {
                    let col_name = format!("{bname}_col_0");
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
                        "solid.cylinder",
                        json!({
                            "radius": (dims.col_od_mm * 0.5 - dims.web_thk_mm).max(1.0),
                            "height": col_h + 4.0,
                            "base": [x_col0 - 2.0, d[1] * r_center, d[2] * r_center],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "cut",
                            "targets": [col_name],
                        }),
                    )?;
                    radial_box_yz(
                        &format!("Sk_BrkCap_{comp_id}_0"),
                        r_center - dims.col_od_mm * 0.5 - 25.0,
                        r_center + dims.col_od_mm * 0.5 + 25.0,
                        -dims.col_od_mm * 0.5 - 25.0,
                        dims.col_od_mm * 0.5 + 25.0,
                        ang,
                        cap_x,
                        cap_t,
                        "join",
                        &col_name,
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
                    radial_box_yz(
                        &format!("Sk_BrkWeb_{comp_id}_0"),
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
                            &format!("Sk_BrkRib_{comp_id}_0_{s_idx}"),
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
                    radial_box_yz(
                        &format!("Sk_BrkCap_{comp_id}_0"),
                        r_center - hl * 0.78,
                        r_center + hl * 0.78,
                        -hb * 0.78,
                        hb * 0.78,
                        ang,
                        cap_x,
                        cap_t,
                        "join",
                        &bname,
                    )?;
                }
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
            if count > 1 {
                let rep = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [bname],
                        "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                        "count": count,
                        "angle": "360 deg",
                        "reversed": true,
                        "body_name_template": format!("{bname}_brk{{i}}"),
                        "body_name_start": 1,
                    }),
                )?;
                let mut brk_tools: Vec<String> = Vec::new();
                if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                    for v in arr {
                        if let Some(n) = v.as_str() {
                            brk_tools.push(n.to_string());
                        }
                    }
                }
                if !brk_tools.is_empty() {
                    let _ = cmd(
                        "solid.combine",
                        json!({
                            "target": bname,
                            "tools": brk_tools,
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    );
                }
            }
            params.insert("bracket_model".into(), json!(model));
            params.insert("count".into(), json!(count));
            params.insert("height_mm".into(), json!(dims.height_mm));
            params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
            params.insert("start_angle_deg".into(), json!(start_ang));
            params.insert("standard".into(), json!("NB/T 47065.4-2018"));
            (
                cname,
                bname,
                format!("{count}×{model} H={:.0}", dims.height_mm),
            )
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
            control::progress(
                0.2,
                &format!("创建刚性环支座 {id}：{}-DN{:.0}", dims.series, dims.di_mm),
            );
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
                // 环向均布支耳：环形筋 + 竖向支耳板 + 支耳底板 + 地脚螺栓孔
                let ear_len = (dims.ring_width_mm * 0.95).max(130.0);
                let ear_w = (dims.bolt_dia_mm as f64 * 4.6).max(160.0);
                let ear_t = (dims.ring_thk_mm * 0.9).max(20.0);
                let ear_bp_t = (dims.ring_thk_mm * 0.8).max(18.0);
                let x_ear = x_bot - ear_bp_t;
                // 精细化单组刚性环支耳种子 + solid.pattern.circular 环形阵列（~75次→~20次）
                if dims.ear_count > 0 {
                    let ang = start_ang.rem_euclid(360.0);
                    let d = radial_dir(ang);
                    let ear_seed = format!("{bname}_ear0");
                    radial_box_yz(
                        &format!("Sk_RREarBase_{comp_id}_0"),
                        r_ring_out - 30.0,
                        r_ring_out + ear_len,
                        -ear_w * 0.5,
                        ear_w * 0.5,
                        ang,
                        x_ear,
                        ear_bp_t,
                        "new",
                        &ear_seed,
                    )?;
                    for (side_idx, s_off) in [-70.0_f64, 70.0_f64].iter().enumerate() {
                        radial_box_yz(
                            &format!("Sk_RRRib_{comp_id}_0_{side_idx}"),
                            r_out - 2.0,
                            r_ring_out - 2.0,
                            s_off - dims.ring_thk_mm * 0.5,
                            s_off + dims.ring_thk_mm * 0.5,
                            ang,
                            x_bot + dims.ring_thk_mm - 1.0,
                            dims.height_h_mm - 2.0 * dims.ring_thk_mm + 2.0,
                            "join",
                            &ear_seed,
                        )?;
                    }
                    radial_box_yz(
                        &format!("Sk_RREarWeb_{comp_id}_0"),
                        r_ring_out - 10.0,
                        r_ring_out + ear_len * 0.72,
                        -ear_t * 0.5,
                        ear_t * 0.5,
                        ang,
                        x_bot,
                        dims.height_h_mm * 0.55,
                        "join",
                        &ear_seed,
                    )?;
                    for (side_idx, s_off) in [-1.0_f64, 1.0].iter().enumerate() {
                        radial_box_yz(
                            &format!("Sk_RREarGusset_{comp_id}_0_{side_idx}"),
                            r_ring_out + 10.0,
                            r_ring_out + ear_len * 0.55,
                            s_off * (ear_t * 0.5 + 6.0),
                            s_off * (ear_t * 0.5 + 18.0),
                            ang,
                            x_bot,
                            dims.height_h_mm * 0.32,
                            "join",
                            &ear_seed,
                        )?;
                    }
                    for &s_off in &[-ear_w * 0.28_f64, ear_w * 0.28] {
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": dims.bolt_dia_mm as f64 * 0.5 + 1.5,
                                "height": ear_bp_t + 20.0,
                                "base": [
                                    x_ear - 10.0,
                                    d[1] * (r_ring_out + ear_len * 0.66) - d[2] * s_off,
                                    d[2] * (r_ring_out + ear_len * 0.66) + d[1] * s_off,
                                ],
                                "axis": [1.0, 0.0, 0.0],
                                "operation": "cut",
                                "targets": [ear_seed],
                            }),
                        )?;
                    }
                    let mut rr_tools = vec![ear_seed.clone()];
                    if dims.ear_count > 1 {
                        if let Ok(rep) = cmd(
                            "solid.pattern.circular",
                            json!({
                                "bodies": [ear_seed],
                                "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                                "count": dims.ear_count,
                                "angle": "360 deg",
                                "reversed": true,
                                "body_name_template": format!("{bname}_ear{{i}}"),
                                "body_name_start": 1,
                            }),
                        ) {
                            if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                                for v in arr {
                                    if let Some(n) = v.as_str() {
                                        rr_tools.push(n.to_string());
                                    }
                                }
                            }
                        }
                    }
                    let _ = cmd(
                        "solid.combine",
                        json!({
                            "target": bname,
                            "tools": rr_tools,
                            "operation": "join",
                            "touching": "one_body",
                            "keep_tools": false,
                        }),
                    );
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
                format!(
                    "刚性环 {}{:.0} ({}支耳 M{})",
                    dims.series, dims.di_mm, dims.ear_count, dims.bolt_dia_mm
                ),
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
