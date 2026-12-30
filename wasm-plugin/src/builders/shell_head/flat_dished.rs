//! 平盖封头（`insert-flat-head`）与碟形封头（`insert-dished-head`）建造器。

use super::sgn;
use crate::catalog;
use crate::core::cad_ops::{
    annular_ring_op, clear_radius_inside_bolt_circle, create_component_named,
    cut_bolt_circle_pattern, main_insertion_point,
};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct FlatHeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    thickness_mm: f64,
    #[serde(default)]
    shell_thickness_mm: Option<f64>,
    #[serde(default)]
    flat_head_type: Option<String>,
    #[serde(default)]
    facing: Option<String>,
    #[serde(default)]
    flange_od_mm: Option<f64>,
    #[serde(default)]
    bolt_circle_mm: Option<f64>,
    #[serde(default)]
    bolt_hole_mm: Option<f64>,
    #[serde(default)]
    bolt_count: Option<u32>,
    #[serde(default)]
    flange_standard: Option<String>,
    #[serde(default)]
    pressure_mpa: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个平盖封头主构件（GB/T 150.3-2024 第 7 章：welded 焊接平盖 K=0.40 / flanged 翻边对接平盖 K=0.33 / bolted_blind 螺栓紧固法兰平盖 K=0.30）。
pub fn insert_flat_head(raw: &Value) -> Result<Value, PluginError> {
    let input: FlatHeadInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;
    let basis = input
        .diameter_basis
        .as_deref()
        .unwrap_or("ID")
        .to_ascii_uppercase();
    if basis != "ID" && basis != "OD" {
        return Err(invalid("diameter_basis", "直径基准只能是 ID 或 OD"));
    }
    let thk = input.thickness_mm;
    if !(4.0..=300.0).contains(&thk) {
        return Err(invalid("thickness_mm", "平盖厚度需在 4 ~ 300 mm 之间"));
    }
    let fh_type = input
        .flat_head_type
        .as_deref()
        .unwrap_or("welded")
        .trim()
        .to_ascii_lowercase();
    let k_factor: f64 = match fh_type.as_str() {
        "welded" => 0.40,
        "flanged" => 0.33,
        "bolted_blind" => 0.30,
        _ => {
            return Err(invalid(
                "flat_head_type",
                "平盖型式只能是 welded（焊接平盖 K=0.40）/ flanged（翻边对接平盖 K=0.33）/ bolted_blind（螺栓紧固平盖 K=0.30）",
            ));
        }
    };
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let inherited_shell_t = previous
        .and_then(|c| c.params.get("nominal_thickness_mm").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && prev_id.is_some() {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }
    let shell_t = input
        .shell_thickness_mm
        .unwrap_or(inherited_shell_t)
        .max(0.0);
    let (di, shell_outer_r) = if basis == "OD" {
        if shell_t <= 0.0 {
            return Err(invalid(
                "shell_thickness_mm",
                "使用 OD 外径基准且前序非筒节时，请填写 shell_thickness_mm",
            ));
        }
        (input.diameter_mm - 2.0 * shell_t, input.diameter_mm / 2.0)
    } else {
        (input.diameter_mm, input.diameter_mm / 2.0 + shell_t)
    };
    if !(150.0..=5000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 150 ~ 5000 mm 范围"),
        ));
    }

    let flange_step_h = if fh_type == "flanged" {
        (3.0 * shell_t.max(10.0)).clamp(25.0, 60.0)
    } else {
        0.0
    };
    let total_len = thk + flange_step_h;
    let start_mm = if dir == "-X" { cursor - total_len } else { cursor };
    let end_mm = if dir == "-X" { cursor } else { cursor + total_len };
    let base = if dir == "-X" { end_mm } else { start_mm };

    // bolted_blind 优先精确配对 NB/T 47021~47023-2012 容器设备法兰尺寸（保留用户显式传入值优先）
    let std_vf_name = input
        .flange_standard
        .as_deref()
        .unwrap_or("NB/T 47023-2012");
    let std_vf_pn = input.pressure_mpa.unwrap_or(1.0);
    let std_vf = if fh_type == "bolted_blind" {
        catalog::vessel_flange_dims(std_vf_name, std_vf_pn, di)
            .or_else(|| catalog::vessel_flange_dims("NB/T 47022-2012", std_vf_pn, di))
            .or_else(|| catalog::vessel_flange_dims("NB/T 47021-2012", std_vf_pn, di))
            .or_else(|| catalog::vessel_flange_dims("NB/T 47021-2012", 0.6, di))
    } else {
        None
    };

    let outer_r = if fh_type == "bolted_blind" {
        input
            .flange_od_mm
            .map(|d| d * 0.5)
            .or_else(|| std_vf.map(|vf| vf.od_mm * 0.5))
            .unwrap_or_else(|| shell_outer_r + (di * 0.06).clamp(55.0, 120.0))
    } else {
        shell_outer_r
    };
    let bolt_circle_mm = input
        .bolt_circle_mm
        .or_else(|| std_vf.map(|vf| vf.bolt_circle_mm))
        .unwrap_or(2.0 * (shell_outer_r + (outer_r - shell_outer_r) * 0.55));
    let bolt_hole_mm = input
        .bolt_hole_mm
        .or_else(|| std_vf.map(|vf| vf.bolt_hole_mm))
        .unwrap_or(if di <= 600.0 {
            22.0
        } else if di <= 1200.0 {
            26.0
        } else {
            33.0
        });
    if fh_type == "bolted_blind" && bolt_circle_mm + bolt_hole_mm.max(4.0) >= 2.0 * outer_r {
        return Err(invalid(
            "bolt_circle_mm",
            format!(
                "螺栓中心圆 {bolt_circle_mm:.0} mm 相对外径 {:.0} mm 过大（孔缘破边），请检查 flange_od_mm / bolt_circle_mm",
                2.0 * outer_r
            ),
        ));
    }
    let bolt_count = input
        .bolt_count
        .or_else(|| std_vf.map(|vf| vf.bolt_count))
        .unwrap_or_else(|| {
            if fh_type == "bolted_blind" {
                ((std::f64::consts::PI * bolt_circle_mm / 130.0).round() as u32)
                    .clamp(8, 64)
                    / 4
                    * 4
            } else {
                0
            }
        });
    let facing = input
        .facing
        .as_deref()
        .unwrap_or("RF")
        .trim()
        .to_ascii_uppercase();

    let id = doc.next_id("head");
    control::progress(
        0.15,
        &format!("创建平盖封头 {id}：{fh_type} DN{di:.0} × δ{thk:.0} (K={k_factor:.2})"),
    );
    let is_vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let side_cn = if is_vertical {
        if dir == "-X" { "下" } else { "上" }
    } else if dir == "-X" {
        "左"
    } else {
        "右"
    };
    let (comp_id, comp_name, body) = create_component_named(
        &format!("HEAD_FLAT_DN{di:.0}"),
        &format!("{side_cn}平盖封头_DN{di:.0}"),
    )?;
    let preview = store::is_preview();
    if fh_type == "flanged" {
        // 翻边对接平盖：直边短节 + 外平盖板
        cmd(
            "solid.cylinder",
            json!({
                "radius": shell_outer_r,
                "height": total_len,
                "base": [base, 0.0, 0.0],
                "axis": [sign, 0.0, 0.0],
                "operation": "new",
                "body_name": body,
            }),
        )?;
        if !preview && flange_step_h > 1.0 {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": di * 0.5,
                    "height": flange_step_h + 2.0,
                    "base": [base - sign * 2.0, 0.0, 0.0],
                    "axis": [sign, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }
    } else {
        cmd(
            "solid.cylinder",
            json!({
                "radius": outer_r,
                "height": thk,
                "base": [base, 0.0, 0.0],
                "axis": [sign, 0.0, 0.0],
                "operation": "new",
                "body_name": body,
            }),
        )?;
        if !preview && fh_type == "bolted_blind" {
            // 密封面（按 NB/T 47021~47023 D2/D3/D4 精建 RF 突面、M 凸面、FM 凹面、T 榫环、TG/G 槽环）
            let seal_axis = [-sign, 0.0, 0.0];
            let d2_r = std_vf
                .map(|vf| vf.seal_od_mm * 0.5)
                .unwrap_or_else(|| {
                    let est_bolt_dia = (bolt_hole_mm - 2.0).max(10.0);
                    (shell_outer_r + (bolt_circle_mm * 0.5 - shell_outer_r) * 0.45)
                        .min(clear_radius_inside_bolt_circle(
                            bolt_circle_mm,
                            est_bolt_dia,
                            4.0,
                        ))
                        .max(di * 0.5 + 15.0)
                });
            let d3_r = std_vf
                .map(|vf| vf.seal_id_mm * 0.5)
                .unwrap_or((d2_r - 16.0).max(di * 0.5 + 4.0));
            let d4_r = std_vf
                .map(|vf| vf.tongue_od_mm * 0.5)
                .unwrap_or((d2_r - 3.0).max(d3_r + 8.0));
            match facing.as_str() {
                "FF" => {}
                "M" | "MFM" => {
                    annular_ring_op(
                        &body,
                        "平盖凸面",
                        [base + sign * 0.5, 0.0, 0.0],
                        seal_axis,
                        0.0,
                        d4_r,
                        5.0,
                        "join",
                    )?;
                }
                "FM" => {
                    // 凹面：保留外挡环 (D4+0.5 ~ D2) 高 4.5 mm 形成标准内凹密封窝
                    if d2_r > d4_r + 1.5 {
                        annular_ring_op(
                            &body,
                            "平盖凹面",
                            [base + sign * 0.5, 0.0, 0.0],
                            seal_axis,
                            d4_r + 0.5,
                            d2_r,
                            5.0,
                            "join",
                        )?;
                    }
                }
                "T" => {
                    // 榫面：环形凸榫 (D3+1 ~ D4, 高 5.0 mm)
                    annular_ring_op(
                        &body,
                        "平盖榫面",
                        [base + sign * 0.5, 0.0, 0.0],
                        seal_axis,
                        d3_r + 1.0,
                        d4_r,
                        5.5,
                        "join",
                    )?;
                }
                "TG" | "G" => {
                    // 槽面：在端面内侧车出环形密封槽 (D3 ~ D2, 深 4.5 mm)
                    annular_ring_op(
                        &body,
                        "平盖榫槽",
                        [base + sign * 4.5, 0.0, 0.0],
                        seal_axis,
                        d3_r,
                        d2_r,
                        5.0,
                        "cut",
                    )?;
                }
                _ => {
                    annular_ring_op(
                        &body,
                        "平盖突面",
                        [base - sign * 0.5, 0.0, 0.0],
                        seal_axis,
                        0.0,
                        d2_r,
                        3.0,
                        "join",
                    )?;
                }
            }
            // 螺栓孔圆周阵列（2 次调用）
            if bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &body,
                    &format!("平盖螺栓孔_{comp_id}"),
                    [base, 0.0, 0.0],
                    [sign, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    bolt_circle_mm * 0.5,
                    bolt_hole_mm * 0.5,
                    -10.0,
                    thk + 20.0,
                    bolt_count,
                    true,
                )?;
            }
        }
    }
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 150.3-2024"));
    params.insert("head_type".into(), json!("FLAT"));
    params.insert("flat_head_type".into(), json!(fh_type));
    params.insert("k_factor".into(), json!(k_factor));
    if fh_type == "bolted_blind" {
        params.insert("facing".into(), json!(facing));
        params.insert("flange_od_mm".into(), json!(outer_r * 2.0));
        params.insert("bolt_circle_mm".into(), json!(bolt_circle_mm));
        params.insert("bolt_hole_mm".into(), json!(bolt_hole_mm));
        params.insert("bolt_count".into(), json!(bolt_count));
    }
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("thickness_mm".into(), json!(thk));
    params.insert("total_depth_mm".into(), json!(total_len));
    params.insert("direction".into(), json!(dir));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));

    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "flat_head".into(),
            component: comp_name.clone(),
            params,
            extra: Map::new(),
        });
        if let Some(prev) = prev_id {
            let weld_id = doc.next_id("w_girth");
            doc.assembly_mut().welds.push(Weld {
                id: weld_id,
                kind: "girth".into(),
                joint: Some(vec![prev, id.clone()]),
                component_id: None,
                attachment_id: None,
                angle_deg: None,
                detection_ratio_pct: None,
                grade: None,
                extra: Map::new(),
            });
        }
    }

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "flat_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "data_revision": revision,
    }))
}

#[derive(Debug, Deserialize)]
struct DishedHeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    crown_radius_mm: Option<f64>,
    #[serde(default)]
    knuckle_radius_mm: Option<f64>,
    #[serde(default)]
    straight_flange_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个碟形封头主构件（GB/T 25198-2023 THA/THB）：Ri = Di（默认），r = 0.10·Di（默认）。
pub fn insert_dished_head(raw: &Value) -> Result<Value, PluginError> {
    let input: DishedHeadInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;
    let basis = input
        .diameter_basis
        .as_deref()
        .unwrap_or("ID")
        .to_ascii_uppercase();
    if basis != "ID" && basis != "OD" {
        return Err(invalid("diameter_basis", "直径基准只能是 ID 或 OD"));
    }
    let t = input.nominal_thickness_mm;
    let di = if basis == "OD" {
        input.diameter_mm - 2.0 * t
    } else {
        input.diameter_mm
    };
    if !(200.0..=5000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 200 ~ 5000 mm 范围"),
        ));
    }
    if !(2.0..=200.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 200 mm 之间"));
    }
    let ri = input.crown_radius_mm.unwrap_or(di);
    let r_k = input.knuckle_radius_mm.unwrap_or(0.10 * di);
    if ri < di * 0.7 || ri > di * 1.2 {
        return Err(invalid(
            "crown_radius_mm",
            "球面半径 Ri 需在 0.7·Di ~ 1.2·Di 之间",
        ));
    }
    if r_k < 0.06 * di || r_k > 0.25 * di {
        return Err(invalid(
            "knuckle_radius_mm",
            "过渡转角半径 r 需在 0.06·Di ~ 0.25·Di 之间",
        ));
    }
    let default_h2 = if di < 200.0 {
        15.0
    } else if di <= 2000.0 {
        25.0
    } else {
        40.0
    };
    let h2 = input.straight_flange_mm.unwrap_or(default_h2);
    if !(0.0..=150.0).contains(&h2) {
        return Err(invalid(
            "straight_flange_mm",
            "直边高度 h2 需在 0 ~ 150 mm 之间",
        ));
    }
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid("direction", "朝向只能是 +X 或 -X"));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && prev_id.is_some() {
        return Err(invalid(
            "direction",
            "朝左(-X)的封头只能作为第一个主构件插入",
        ));
    }

    let cos_t = ((di / 2.0 - r_k) / (ri - r_k)).clamp(-1.0, 1.0);
    let theta = cos_t.acos();
    let hi = ri - (ri - r_k) * theta.sin();
    let h_total = hi + h2;
    let start_mm = if dir == "-X" {
        cursor - h_total
    } else {
        cursor
    };
    let end_mm = if dir == "-X" {
        cursor
    } else {
        cursor + h_total
    };
    let px = |x: f64| sgn(x, sign);

    let id = doc.next_id("head");
    control::progress(0.15, &format!("创建碟形封头 {id}：THA DN{di:.0} × δ{t:.0}"));
    let is_vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let side_cn = if is_vertical {
        if dir == "-X" { "下" } else { "上" }
    } else if dir == "-X" {
        "左"
    } else {
        "右"
    };
    let (_comp_id, comp_name, body) = create_component_named(
        &format!("HEAD_THA_DN{di:.0}"),
        &format!("{side_cn}碟形封头_DN{di:.0}"),
    )?;
    let sk = format!("草图_碟形封头_{_comp_id}");

    // 过渡圆弧与球冠圆弧各用三次贝塞尔近似（与 EHA/EHS 同样的控制点写法），
    // 保证两段都是精确的圆弧近似；回转后表面连续，不会有多段线的同心环面。
    let yc_k = di / 2.0 - r_k;
    let xc_k = h2;
    let xc_s = h2 + hi - ri;

    // 圆弧参数：x = cx + r·sin(a)，y = cy + r·cos(a)；a1 < a0 时反向走。
    // 三次贝塞尔的切线长取 (4/3)·r·tan(Δ/4)，这是圆的常用近似。
    let arc = |cx: f64, cy: f64, r: f64, a0: f64, a1: f64| -> Vec<[f64; 2]> {
        let way = if a1 >= a0 { 1.0 } else { -1.0 };
        let handle = (4.0 / 3.0) * r * ((a1 - a0).abs() / 4.0).tan();
        let point = |a: f64| [cx + r * a.sin(), cy + r * a.cos()];
        let tangent = |a: f64| [a.cos(), -a.sin()];
        let p0 = point(a0);
        let p3 = point(a1);
        let t0 = tangent(a0);
        let t1 = tangent(a1);
        [
            p0,
            [p0[0] + way * handle * t0[0], p0[1] + way * handle * t0[1]],
            [p3[0] - way * handle * t1[0], p3[1] - way * handle * t1[1]],
            p3,
        ]
        .into_iter()
        .map(|p| [px(p[0]), p[1]])
        .collect()
    };

    let half = std::f64::consts::FRAC_PI_2;
    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    if h2 > 1e-6 {
        cmd(
            "sketch.line",
            json!({ "points": [[px(0.0), di / 2.0], [px(0.0), di / 2.0 + t], [px(h2), di / 2.0 + t]] }),
        )?;
    } else {
        cmd(
            "sketch.line",
            json!({ "points": [[px(0.0), di / 2.0], [px(0.0), di / 2.0 + t]] }),
        )?;
    }
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_k, yc_k, r_k + t, 0.0, theta) }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_s, 0.0, ri + t, theta, half) }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2 + hi + t), 0.0], [px(h2 + hi), 0.0]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_s, 0.0, ri, half, theta) }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": arc(xc_k, yc_k, r_k, theta, 0.0) }),
    )?;
    if h2 > 1e-6 {
        cmd(
            "sketch.line",
            json!({ "points": [[px(h2), di / 2.0], [px(0.0), di / 2.0]] }),
        )?;
    }
    cmd(
        "solid.revolve",
        json!({ "axis": "X", "angle": "360 deg", "profiles": "all", "body_name": body }),
    )?;
    // 回转体绕自身轴转 90° 不改变形状，只把 seam 移到背面，默认视角就看不到那条径向线。
    cmd(
        "solid.move",
        json!({ "bodies": [body], "axis": [1.0, 0.0, 0.0], "angle": "90 deg", "origin": [0.0, 0.0, 0.0] }),
    )?;

    let tangent_x = if dir == "-X" { end_mm } else { start_mm };
    if tangent_x.abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [tangent_x, 0.0, 0.0] }),
        )?;
    }
    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 25198-2023"));
    params.insert(
        "head_type".into(),
        json!(if basis == "OD" { "THB" } else { "THA" }),
    );
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert("crown_radius_mm".into(), json!(ri));
    params.insert("knuckle_radius_mm".into(), json!(r_k));
    params.insert("straight_flange_mm".into(), json!(h2));
    params.insert("total_depth_mm".into(), json!(h_total));
    params.insert("direction".into(), json!(dir));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));

    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "dished_head".into(),
            component: comp_name.clone(),
            params,
            extra: Map::new(),
        });
        if let Some(prev) = prev_id {
            let weld_id = doc.next_id("w_girth");
            doc.assembly_mut().welds.push(Weld {
                id: weld_id,
                kind: "girth".into(),
                joint: Some(vec![prev, id.clone()]),
                component_id: None,
                attachment_id: None,
                angle_deg: None,
                detection_ratio_pct: None,
                grade: None,
                extra: Map::new(),
            });
        }
    }

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "dished_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "total_depth_mm": (h_total * 100.0).round() / 100.0,
        "data_revision": revision,
    }))
}

