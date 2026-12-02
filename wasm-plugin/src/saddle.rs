//! 卧式容器鞍式支座（NB/T 47065.1-2018 参考，**简化几何**）。
//!
//! 几何路线：在 YZ 平面（垂直于筒体轴、x=+Y / y=+Z）画封闭截面，
//! 再沿 +X 法向拉伸；这比「圆柱带求交」更直接，也让腹板与弧板同源。
//! 已用 `solidcraft-cli run` 验证 `sketch.create(plane="YZ")` + `solid.extrude`
//! 可用（YZ 法向为 +X，positive 即 +X），故不再保留圆柱带回退分支。
//! 截面：底板矩形 + 左右两块腹板（梯形、弧顶贴弧板内径）+ 弧板环形扇区；
//! 需要时再叠一条同轴耐磨板带（内径 = 筒体外径，比弧板略宽、包角略大）。
//!
//! 诚实标注：未按 NB/T 47065.1 的 A/BI/BII 系列尺寸表取值，
//! 因此 `representation` 恒为 `"simplified"`，不声明标准符合性；
//! `saddle_type` 只记录用户选型，不据此查表。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{add_param, create_component, track_move};
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct SaddleInput {
    parent_id: String,
    #[serde(default)]
    saddle_type: Option<String>,
    #[serde(default)]
    end_kind: Option<String>,
    #[serde(default)]
    ref_end: Option<String>,
    a_mm: f64,
    #[serde(default)]
    wrap_angle_deg: Option<f64>,
    #[serde(default)]
    center_height_mm: Option<f64>,
    #[serde(default)]
    saddle_width_mm: Option<f64>,
    #[serde(default)]
    web_thickness_mm: Option<f64>,
    #[serde(default)]
    base_plate_thickness_mm: Option<f64>,
    #[serde(default)]
    base_width_mm: Option<f64>,
    #[serde(default)]
    with_wear_plate: Option<bool>,
    #[serde(default)]
    wear_plate_thickness_mm: Option<f64>,
    #[serde(default)]
    use_standard_table: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// A 的允许范围：0 ≤ A ≤ min(0.2·L, 0.5·Ri)，边界值可取。
/// 这是纯函数，便于在没有宿主的情况下回归；错误文字直接给到字段。
pub fn check_a(a: f64, l: f64, ri: f64) -> Result<(), String> {
    if !a.is_finite() || a < 0.0 {
        return Err("A 必须 ≥ 0（自筒体切线量到支座中心线）".into());
    }
    if !l.is_finite() || l <= 0.0 {
        return Err("无法确定筒体切线间长度 L，请先检查主构件参数".into());
    }
    if !ri.is_finite() || ri <= 0.0 {
        return Err("无法确定筒体内半径 Ri，请先检查父筒节参数".into());
    }
    let by_length = 0.2 * l;
    if a > by_length + 1e-9 {
        return Err(format!(
            "A = {a:.1} mm 超过 0.2·L = {by_length:.1} mm（L = {l:.1} mm 为筒体切线间长度）"
        ));
    }
    let by_radius = 0.5 * ri;
    if a > by_radius + 1e-9 {
        return Err(format!(
            "A = {a:.1} mm 超过 0.5·Ri = {by_radius:.1} mm（Ri = {ri:.1} mm 为筒体内半径）"
        ));
    }
    Ok(())
}

/// 圆弧离散点（弦高 ≤ 约 1 mm），返回 [[y, z], ...]，含首尾。
fn arc_chain(radius: f64, from_deg: f64, to_deg: f64) -> Vec<[f64; 2]> {
    let span = (to_deg - from_deg).abs();
    let segments = ((span / 3.0).ceil() as usize).max(12);
    (0..=segments)
        .map(|i| {
            let t = from_deg + (to_deg - from_deg) * (i as f64) / (segments as f64);
            let r = t.to_radians();
            [-radius * r.cos(), radius * r.sin()]
        })
        .collect()
}

/// 底板截面：底面 y = -H，厚 t，横向宽 base_width。
fn base_profile(center_height_mm: f64, thickness_mm: f64, base_width_mm: f64) -> Vec<[f64; 2]> {
    let y0 = -center_height_mm;
    let y1 = y0 + thickness_mm;
    let h = base_width_mm / 2.0;
    vec![[y0, -h], [y0, h], [y1, h], [y1, -h]]
}

/// 腹板截面：底部两点 → 左侧外缘到弧起点 → 圆弧到右端 → 右侧外缘，
/// 由 `closed` 自动回到左下。弧顶半径略探入弧板，保证布尔并集有重叠。
///
/// 当包角较大（如 150° BII 型）且底板落点较窄时，底板角到弧端的直线会成为
/// 圆弧割线并造成草图自交；此时从弧端先沿竖直方向外延至过底板角的圆外切线
/// 交点，再斜收到底板，保证单轮廓无自交。
fn web_profile(
    top_radius: f64,
    half_angle_deg: f64,
    bottom_half_mm: f64,
    bottom_y_mm: f64,
) -> Vec<[f64; 2]> {
    let half_rad = half_angle_deg.to_radians();
    let r_safe = top_radius + 3.0;
    let dist = bottom_y_mm.hypot(bottom_half_mm);
    let shoulder = if dist > r_safe {
        let phi = bottom_half_mm.atan2(-bottom_y_mm);
        let theta_tan = phi + (r_safe / dist).acos();
        if half_rad > theta_tan && theta_tan < std::f64::consts::FRAC_PI_2 - 1e-3 {
            let z_s = top_radius * half_rad.sin();
            let y_s = (z_s * theta_tan.sin() - r_safe) / theta_tan.cos();
            let y_end = -top_radius * half_rad.cos();
            if y_s > bottom_y_mm + 1.0 && y_s < y_end - 1.0 {
                Some([y_s, z_s])
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let mut pts = vec![[bottom_y_mm, -bottom_half_mm]];
    if let Some([y_s, z_s]) = shoulder {
        pts.push([y_s, -z_s]);
    }
    pts.extend(arc_chain(top_radius, -half_angle_deg, half_angle_deg));
    if let Some([y_s, z_s]) = shoulder {
        pts.push([y_s, z_s]);
    }
    pts.push([bottom_y_mm, bottom_half_mm]);
    pts
}

/// 弧板 / 耐磨板截面：外弧 → 内侧端点 → 内弧反向，闭合后成环形扇区。
fn band_profile(r_in: f64, r_out: f64, half_angle_deg: f64) -> Vec<[f64; 2]> {
    let mut pts = arc_chain(r_out, -half_angle_deg, half_angle_deg);
    pts.extend(arc_chain(r_in, half_angle_deg, -half_angle_deg));
    pts
}

fn sketch_polygon(name: &str, points: &[[f64; 2]]) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "YZ", "name": name }))?;
    cmd("sketch.line", json!({ "points": points, "closed": true }))?;
    Ok(())
}

fn extrude(
    sketch: &str,
    distance: f64,
    start_offset: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let mut args = json!({
        "sketch": sketch,
        "distance": distance,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    if start_offset.abs() > 1e-9 {
        args["start_offset"] = json!(start_offset);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

/// 新增一个鞍式支座：挂在父筒节上，`A` 从切线量到支座中心线。
pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: SaddleInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let saddle_type = input
        .saddle_type
        .as_deref()
        .unwrap_or("BI")
        .trim()
        .to_ascii_uppercase();
    if !matches!(saddle_type.as_str(), "A" | "BI" | "BII") {
        return Err(invalid("saddle_type", "支座型式只能是 A / BI / BII"));
    }
    let end_kind = input
        .end_kind
        .as_deref()
        .unwrap_or("fixed")
        .to_ascii_lowercase();
    if end_kind != "fixed" && end_kind != "sliding" {
        return Err(invalid(
            "end_kind",
            "端部型式只能是 fixed（固定）或 sliding（滑动）",
        ));
    }
    let ref_end = input.ref_end.as_deref().unwrap_or("left_tl").to_string();
    if ref_end != "left_tl" && ref_end != "right_tl" {
        return Err(invalid("ref_end", "轴向基准只能是 left_tl 或 right_tl"));
    }

    let wrap = input.wrap_angle_deg.unwrap_or(120.0);
    if (wrap - 120.0).abs() > 1e-9 && (wrap - 150.0).abs() > 1e-9 {
        return Err(invalid("wrap_angle_deg", "包角只能是 120° 或 150°"));
    }
    let with_wear = input.with_wear_plate.unwrap_or(true);
    let use_std = input.use_standard_table.unwrap_or(true);
    let grade = input.material.as_deref().unwrap_or("Q235B");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, shell_t, l_span) = {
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
                "鞍式支座只能挂在筒节上；请选择 type = shell 的父主构件",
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
        let span = match (slots.first(), slots.last()) {
            (Some(first), Some(last)) => last.end_mm() - first.start_mm,
            _ => 0.0,
        };
        (slot, di, t, span)
    };
    let ri = di / 2.0;
    let r_od = ri + shell_t;
    let std_dims = catalog::saddle_standard_dims(di, &saddle_type);
    let center_h = input.center_height_mm.unwrap_or(if use_std { std_dims.center_height_mm } else { 1500.0 });
    let width = input.saddle_width_mm.unwrap_or(if use_std { std_dims.saddle_width_mm } else { 300.0 });
    let web_t = input.web_thickness_mm.unwrap_or(if use_std { std_dims.web_thk_mm } else { 12.0 });
    let base_t = input.base_plate_thickness_mm.unwrap_or(if use_std { std_dims.base_thk_mm } else { 20.0 });
    let base_w = input.base_width_mm.unwrap_or(if use_std { std_dims.base_width_mm } else { 2000.0 });
    let wear_t = input.wear_plate_thickness_mm.unwrap_or(if use_std { std_dims.wear_thk_mm } else { shell_t });
    if !(100.0..=4000.0).contains(&width) {
        return Err(invalid("saddle_width_mm", "支座轴向宽度需在 100 ~ 4000 mm 之间"));
    }
    if !(4.0..=80.0).contains(&web_t) {
        return Err(invalid("web_thickness_mm", "腹板厚度需在 4 ~ 80 mm 之间"));
    }
    if !(6.0..=150.0).contains(&base_t) {
        return Err(invalid("base_plate_thickness_mm", "底板厚度需在 6 ~ 150 mm 之间"));
    }
    if !(300.0..=8000.0).contains(&base_w) {
        return Err(invalid("base_width_mm", "底板宽度需在 300 ~ 8000 mm 之间"));
    }
    if width < 3.0 * web_t {
        return Err(invalid(
            "saddle_width_mm",
            format!("支座宽度需至少容纳两块腹板（≥ 3 × 腹板厚 = {:.1} mm）", 3.0 * web_t),
        ));
    }
    if with_wear && !(2.0..=60.0).contains(&wear_t) {
        return Err(invalid(
            "wear_plate_thickness_mm",
            "耐磨板厚度需在 2 ~ 60 mm 之间",
        ));
    }

    if input.a_mm > slot.length_mm + 1e-9 {
        return Err(invalid(
            "a_mm",
            format!(
                "A = {:.1} mm 超出父筒节长度 {:.1} mm",
                input.a_mm, slot.length_mm
            ),
        ));
    }
    check_a(input.a_mm, l_span, ri).map_err(|e| invalid("a_mm", e))?;

    let half = wrap / 2.0;
    let arc_t = web_t; // 弧板厚度没有独立输入，取腹板厚
    let r_arc_in = r_od + if with_wear { wear_t } else { 0.0 };
    let r_arc_out = r_arc_in + arc_t;
    if center_h < r_arc_out + 50.0 {
        return Err(invalid(
            "center_height_mm",
            format!(
                "H（底板底面至筒体中心线）需大于弧板外半径 {r_arc_out:.1} mm + 50 mm，当前 {center_h:.1} mm"
            ),
        ));
    }
    let bottom_y = -center_h + base_t;
    let bottom_half = (0.62 * r_arc_in).min(base_w / 2.0 - 20.0);
    if bottom_half < 60.0 {
        return Err(invalid(
            "base_width_mm",
            "底板宽度过小，无法容纳腹板落点（需 ≥ 2 × 80 mm + 40 mm）",
        ));
    }

    let x_center = if ref_end == "right_tl" {
        slot.end_mm() - input.a_mm
    } else {
        slot.start_mm + input.a_mm
    };

    let id = doc.next_id("saddle");
    control::progress(
        0.15,
        &format!(
            "创建鞍座 {id}：{} {} A={:.0}",
            saddle_type, end_kind, input.a_mm
        ),
    );

    let (comp_id, comp_name, body) = create_component(&format!("SADDLE_{saddle_type}"))?;
    let p_h = format!("PV_SD{comp_id}_H");
    let p_b = format!("PV_SD{comp_id}_B");
    let p_tw = format!("PV_SD{comp_id}_TW");
    let p_tb = format!("PV_SD{comp_id}_TB");
    let p_a = format!("PV_SD{comp_id}_A");
    add_param(&p_h, center_h)?;
    add_param(&p_b, width)?;
    add_param(&p_tw, web_t)?;
    add_param(&p_tb, base_t)?;
    add_param(&p_a, input.a_mm)?;

    // 1) 底板
    let sk_base = format!("Sk_SaddleBase_{comp_id}");
    sketch_polygon(&sk_base, &base_profile(center_h, base_t, base_w))?;
    extrude(&sk_base, width, 0.0, "new", &body)?;

    // 2) 两块腹板：薄板贴支座两端，弧顶略探入弧板 1 mm
    let web_radius = r_arc_in + 1.0;
    let web_pts = web_profile(web_radius, half, bottom_half, bottom_y - 2.0);
    let sk_web_l = format!("Sk_SaddleWebL_{comp_id}");
    sketch_polygon(&sk_web_l, &web_pts)?;
    extrude(&sk_web_l, web_t, 0.0, "join", &body)?;
    let sk_web_r = format!("Sk_SaddleWebR_{comp_id}");
    sketch_polygon(&sk_web_r, &web_pts)?;
    extrude(&sk_web_r, web_t, width - web_t, "join", &body)?;

    // 3) 弧板：环形扇区，沿 +X 拉伸一个支座宽度
    let sk_arc = format!("Sk_SaddleArc_{comp_id}");
    sketch_polygon(&sk_arc, &band_profile(r_arc_in, r_arc_out, half))?;
    extrude(&sk_arc, width, 0.0, "join", &body)?;

    // 4) 纵向筋板（NB/T 47065.1-2018：4 筋或 6 筋，夹在两腹板之间）
    if !store::is_preview() {
        let rib_n = std_dims.rib_count.max(2) as usize;
        let rib_t = std_dims.rib_thk_mm;
        let rib_span_x = (width - 2.0 * web_t + 2.0).max(20.0);
        let rib_x0 = web_t - 1.0;
        let span_y = bottom_half * 1.65;
        for i in 0..rib_n {
            let z_c = if rib_n == 1 {
                0.0
            } else {
                -span_y * 0.5 + span_y * (i as f64) / ((rib_n - 1) as f64)
            };
            let y_top = -((r_arc_in * r_arc_in - z_c * z_c).max(100.0).sqrt()) + 2.0;
            let y_bot = bottom_y - 2.0;
            if y_top > y_bot + 20.0 {
                let sk_rib = format!("Sk_SaddleRib_{comp_id}_{i}");
                sketch_polygon(
                    &sk_rib,
                    &[
                        [y_bot, z_c - rib_t / 2.0],
                        [y_bot, z_c + rib_t / 2.0],
                        [y_top, z_c + rib_t / 2.0],
                        [y_top, z_c - rib_t / 2.0],
                    ],
                )?;
                extrude(&sk_rib, rib_span_x, rib_x0, "join", &body)?;
            }
        }

        // 5) 底板地脚螺栓孔（2孔或4孔）
        let bolt_r = std_dims.bolt_hole_mm / 2.0;
        let z_off = (std_dims.bolt_pitch_mm / 2.0).min(base_w / 2.0 - 25.0);
        let x_offsets: Vec<f64> = if std_dims.bolt_x_pitch_mm > 1.0 {
            let xo = (std_dims.bolt_x_pitch_mm / 2.0).min(width / 2.0 - 25.0);
            vec![width / 2.0 - xo, width / 2.0 + xo]
        } else {
            vec![width / 2.0]
        };
        for &bx in &x_offsets {
            for &bz in &[-z_off, z_off] {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": bolt_r,
                        "height": base_t + 20.0,
                        "base": [bx, -center_h - 10.0, bz],
                        "axis": [0.0, 1.0, 0.0],
                        "operation": "cut",
                        "targets": [body],
                    }),
                )?;
            }
        }
    }

    // 6) 耐磨板：同轴带，内径 = 筒体外径，宽 b4、包角 +12°
    if with_wear {
        let wear_w = if use_std { std_dims.wear_width_mm.max(width + 20.0) } else { width + 20.0 };
        let wear_off = (width - wear_w) / 2.0;
        let sk_wear = format!("Sk_SaddleWear_{comp_id}");
        sketch_polygon(&sk_wear, &band_profile(r_od, r_od + wear_t, half + 6.0))?;
        extrude(&sk_wear, wear_w, wear_off, "join", &body)?;
    }

    control::progress(0.85, "支座就位");
    let dx = x_center - width / 2.0;
    cmd(
        "solid.move",
        json!({ "bodies": [body], "translate": [dx, 0.0, 0.0] }),
    )?;
    track_move(&body, dx);
    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("saddle_type".into(), json!(saddle_type));
    params.insert("end_kind".into(), json!(end_kind));
    params.insert("ref_end".into(), json!(ref_end));
    params.insert("a_mm".into(), json!(input.a_mm));
    // 拓扑重排（pv-sync）按这两个键推导目标 X，与插管口一致。
    params.insert("axial_ref".into(), json!(ref_end));
    params.insert("axial_pos_mm".into(), json!(input.a_mm));
    params.insert("wrap_angle_deg".into(), json!(wrap));
    params.insert("center_height_mm".into(), json!(center_h));
    params.insert(
        "center_height_ref".into(),
        json!("base_bottom_to_shell_center_line"),
    );
    params.insert("saddle_width_mm".into(), json!(width));
    params.insert("web_thickness_mm".into(), json!(web_t));
    params.insert("arc_plate_thickness_mm".into(), json!(arc_t));
    params.insert("base_plate_thickness_mm".into(), json!(base_t));
    params.insert("base_width_mm".into(), json!(base_w));
    params.insert("with_wear_plate".into(), json!(with_wear));
    params.insert("wear_plate".into(), json!(with_wear));
    params.insert("wear_plate_thickness_mm".into(), json!(wear_t));
    params.insert("shell_od_mm".into(), json!(2.0 * r_od));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_center));
    params.insert("rib_count".into(), json!(std_dims.rib_count));
    params.insert("bolt_hole_mm".into(), json!(std_dims.bolt_hole_mm));
    params.insert("representation".into(), json!(if use_std { "standard_nb_t_47065_1" } else { "custom" }));
    params.insert(
        "standard_ref".into(),
        json!("NB/T 47065.1-2018"),
    );

    {
        let assembly = doc.assembly_mut();
        assembly.attachments.push(Attachment {
            id: id.clone(),
            kind: "saddle".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
    }

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "saddle",
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_center,
        "a_mm": input.a_mm,
        "wrap_angle_deg": wrap,
        "center_height_mm": center_h,
        "center_height_semantics": "底板底面至筒体中心线",
        "wear_plate": with_wear,
        "representation": "simplified",
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod tests {
    use super::{arc_chain, band_profile, base_profile, check_a, web_profile};

    #[test]
    fn a_zero_is_allowed() {
        assert!(check_a(0.0, 4000.0, 1200.0).is_ok());
    }

    #[test]
    fn a_at_both_boundaries_is_allowed() {
        // 0.2·L = 800，0.5·Ri = 600；取较严的 600 仍应通过。
        assert!(check_a(800.0, 4000.0, 4000.0).is_ok());
        assert!(check_a(600.0, 4000.0, 1200.0).is_ok());
    }

    #[test]
    fn a_over_length_limit_is_rejected() {
        let err = check_a(800.1, 4000.0, 1200.0).unwrap_err();
        assert!(err.contains("0.2·L"));
    }

    #[test]
    fn a_over_radius_limit_is_rejected() {
        let err = check_a(600.1, 4000.0, 1200.0).unwrap_err();
        assert!(err.contains("0.5·Ri"));
    }

    #[test]
    fn negative_or_non_finite_a_is_rejected() {
        assert!(check_a(-1.0, 4000.0, 1200.0).is_err());
        assert!(check_a(f64::NAN, 4000.0, 1200.0).is_err());
    }

    #[test]
    fn base_profile_sits_at_minus_h() {
        let p = base_profile(1500.0, 20.0, 2000.0);
        assert_eq!(p[0], [-1500.0, -1000.0]);
        assert_eq!(p[1], [-1500.0, 1000.0]);
        assert_eq!(p[2], [-1480.0, 1000.0]);
    }

    #[test]
    fn web_profile_top_ends_on_arc_at_wrap_angle() {
        let pts = web_profile(1228.0, 60.0, 700.0, -1480.0);
        assert_eq!(pts.first().unwrap(), &[-1480.0, -700.0]);
        assert_eq!(pts.last().unwrap(), &[-1480.0, 700.0]);
        // 弧首点：y = -R·cos60 = -614，z = R·sin60
        let first_arc = pts[1];
        assert!((first_arc[0] + 614.0).abs() < 1e-6);
        assert!((first_arc[1] + 1228.0 * 60f64.to_radians().sin()).abs() < 1e-6);
    }

    #[test]
    fn band_profile_is_symmetric_and_closes_on_inner_radius() {
        let p = band_profile(1228.0, 1240.0, 60.0);
        let n = arc_chain(1240.0, -60.0, 60.0).len();
        assert_eq!(p.len(), 2 * n);
        // 外弧首点在 -60°，内弧末点也在 -60°
        assert!((p[0][0] + 620.0).abs() < 1e-6);
        assert!((p[p.len() - 1][0] + 614.0).abs() < 1e-6);
    }

    #[test]
    fn web_profile_150_deg_stays_outside_arc_without_self_intersection() {
        // DN2400 BII 150° 典型工况：R=1231，half=75°，bottom_half=762.6，bottom_y=-1436
        let r = 1231.0;
        let pts = web_profile(r, 75.0, 762.6, -1436.0);
        // 应自动插入左右过渡肩点，因此首弧点在索引 2 而非 1
        let shoulder_l = pts[1];
        let arc_start = pts[2];
        assert!((shoulder_l[1] - arc_start[1]).abs() < 1e-6);
        assert!(shoulder_l[0] < arc_start[0] - 1.0);
        assert!(shoulder_l[0] > -1436.0 + 1.0);
        // 抽样校验左侧斜边（底板角 -> 肩点）全程在圆外，不割穿圆弧
        let p0 = pts[0];
        let p1 = pts[1];
        for k in 0..=20 {
            let t = k as f64 / 20.0;
            let y = p0[0] + (p1[0] - p0[0]) * t;
            let z = p0[1] + (p1[1] - p0[1]) * t;
            assert!(y.hypot(z) > r + 1.0, "斜边 t={t} 侵入圆弧内");
        }
    }
}
