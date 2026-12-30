//! 卧式容器鞍式支座（NB/T 47065.1-2018 A/BI/BII/BIII/BIV/BV 查表建模）。
//!
//! 几何路线（严格按 NB/T 47065.1-2018 图 1~图 12）：
//! - 底板：YZ 平面矩形沿 +X 拉伸宽度 b1，横向长度 l1；
//! - 单腹板偏置：距底板一侧边缘 10 mm（DN≥4100 为 15 mm），厚 δ2；
//!   DN≥1000 时底端距底板左右边各内缩 10/15 mm，斜向上至包角下方 50 mm（120°）/ 80 mm（150°）处；
//! - 筋板全部焊在单腹板同一侧：底部轴宽 b2（贴底板）、顶部轴宽 b3（向上外扩贴垫板）；
//!   DN1000~2000 为 4 块（外 2 斜 + 内 2 竖），DN2100~6000 为 6 块（外 2 斜 + 内 4 竖，同侧净距 l3，中心线无竖筋）；
//!   小径 DN168~950 为 1 块或 2 块竖直筋板（BIV/BV 弯制支座同样按表 1 设筋板）；
//! - 垫板（耐磨板）：绕 X 轴旋转生成解析圆柱弧板，轴向以 e = (b4 - δ2 - b3)/2 居中包覆腹板+筋板顶宽，
//!   包角取 wrap + 12°（120° 对应 132°、150° 对应 162°，符合 NB/T 47065.1-2018 表 8~12 垫板弧长）；
//! - 左右成对安装（left_tl / right_tl）时自动按图 12 镜像朝向，两支座螺栓孔中线（b1/2）对齐 A 定位。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component_named;
use crate::parent_resolve::{resolve_axial_x, resolve_parent};
use crate::schema::Attachment;
use crate::store::{self, cmd};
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
    #[serde(default)]
    pair_symmetric: Option<bool>,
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

/// 圆弧离散点（弦高 ≤ 约 0.1 mm），返回 [[竖直 z, 横向 y], ...]，含首尾。
fn arc_chain(radius: f64, from_deg: f64, to_deg: f64) -> Vec<[f64; 2]> {
    let span = (to_deg - from_deg).abs();
    let segments = ((span / 1.0).ceil() as usize).max(24);
    (0..=segments)
        .map(|i| {
            let t = from_deg + (to_deg - from_deg) * (i as f64) / (segments as f64);
            let r = t.to_radians();
            [-radius * r.cos(), radius * r.sin()]
        })
        .collect()
}

/// 底板截面：底面 z = -H，厚 t，横向宽 base_width。
fn base_profile(center_height_mm: f64, thickness_mm: f64, base_width_mm: f64) -> Vec<[f64; 2]> {
    let y0 = -center_height_mm;
    let y1 = y0 + thickness_mm;
    let h = base_width_mm / 2.0;
    vec![[y0, -h], [y0, h], [y1, h], [y1, -h]]
}

/// NB/T 47065.1-2018 腹板顶部切角后的有效半包角（度）：
/// 120° 包角在弧端下移 50 mm，150° 包角下移 80 mm（图 1~3、图 6~11）。
fn web_effective_half_angle_deg(top_radius: f64, half_angle_deg: f64, cut_h_mm: f64) -> f64 {
    if cut_h_mm <= 0.0 || top_radius <= 1.0 {
        return half_angle_deg;
    }
    let z_horn = -top_radius * half_angle_deg.to_radians().cos();
    let z_cut = (z_horn - cut_h_mm).max(-top_radius + 1.0);
    let cos_eff = (-z_cut / top_radius).clamp(-1.0, 1.0);
    cos_eff.acos().to_degrees().min(half_angle_deg)
}

/// 腹板截面（YZ 平面，返回 `[z, y]`）：
/// 底部两点 `[bottom_y_mm, ±bottom_half_mm]` → 左右斜边至有效弧端 → 顶部圆弧。
/// 若自定义底板过窄导致底板角到弧端的直线割穿圆弧，则自动插入切线过渡肩点防自交。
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
#[cfg(test)]
fn band_profile(r_in: f64, r_out: f64, half_angle_deg: f64) -> Vec<[f64; 2]> {
    let mut pts = arc_chain(r_out, -half_angle_deg, half_angle_deg);
    pts.extend(arc_chain(r_in, half_angle_deg, -half_angle_deg));
    pts
}

/// 沿与腹板斜边平行的方向（倾角 `tilt_rad`，+Y 侧向外倾），求解外侧斜筋板从底板顶面
/// `(y_bot, z_bot)` 到接触圆 `y^2 + z^2 = r_target^2` 的斜向长度。
fn sloped_rib_length(y_bot: f64, z_bot: f64, tilt_rad: f64, r_target: f64) -> Option<f64> {
    let uy = tilt_rad.sin();
    let uz = tilt_rad.cos();
    let b = 2.0 * (y_bot * uy + z_bot * uz);
    let c = y_bot * y_bot + z_bot * z_bot - r_target * r_target;
    let disc = b * b - 4.0 * c;
    if disc < 0.0 {
        return None;
    }
    let l = (-b - disc.sqrt()) * 0.5;
    if l > 20.0 {
        Some(l)
    } else {
        None
    }
}

/// 按 NB/T 47065.1-2018 图 1~图 11 计算内侧竖直筋板的横向中心坐标（+Y / -Y 对称）。
/// - `rib_count >= 4`（DN1000~2000 为 4 块、DN2100~6000 为 6 块）：最外侧 2 块为斜筋，
///   其余 `rib_count - 2` 块按净距 `l3` 向内对称排布，中心线 `y = 0` 不设竖筋；
/// - `rib_count == 2`（图 4/图 5）：2 块竖直筋板按中心距 `l3 + δ3` 对称排布；
///   表 5/6 小直径鞍座无 l3 列（`l3 = 0`）时，2 块筋板贴底板两端对称布置；
/// - `rib_count == 1`（图 4）：居中 1 块竖直筋板（`y = 0`）。
fn vertical_rib_y_centers(
    rib_count: usize,
    bottom_half: f64,
    rib_t: f64,
    l3_mm: f64,
    outer_edge_inset: f64,
) -> Vec<f64> {
    match rib_count {
        0 => Vec::new(),
        1 => vec![0.0],
        2 => {
            let y_c = if l3_mm <= 0.0 {
                bottom_half - rib_t * 0.5
            } else {
                (l3_mm * 0.5 + rib_t * 0.5).min(bottom_half - rib_t)
            };
            if y_c > rib_t {
                vec![-y_c, y_c]
            } else {
                vec![0.0]
            }
        }
        n => {
            let inner_per_side = n.saturating_sub(2) / 2;
            let outer_inner_face = bottom_half - outer_edge_inset - rib_t;
            let mut ys = Vec::with_capacity(inner_per_side * 2);
            for j in 1..=inner_per_side {
                let y_c = outer_inner_face
                    - (j as f64) * l3_mm
                    - ((j - 1) as f64 + 0.5) * rib_t;
                if y_c > rib_t * 0.75 {
                    ys.push(-y_c);
                    ys.push(y_c);
                }
            }
            ys.sort_by(|a, b| a.total_cmp(b));
            ys
        }
    }
}

fn sketch_polygon(name: &str, points: &[[f64; 2]]) -> Result<(), PluginError> {
    // 截面点按 (竖直 z, 横向 y) 生成；YZ 草图的局部 x 对应世界 +Y、局部 y 对应世界 +Z，
    // 必须在这里换轴，否则整只鞍座会绕筒体轴旋转 90°（底板立起来、弧板朝侧面）。
    let pts: Vec<[f64; 2]> = points.iter().map(|p| [p[1], p[0]]).collect();
    cmd("sketch.create", json!({ "plane": "YZ", "name": name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    Ok(())
}

/// 用旋转实体生成鞍座垫板/弧板的环形扇区：内、外圆柱面是解析曲面，
/// 不会像多段折线拉伸那样出现密集棱面。
fn revolve_band(
    body: &str,
    name: &str,
    x0: f64,
    x1: f64,
    r_in: f64,
    r_out: f64,
    half_angle_deg: f64,
) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XZ", "name": name }))?;
    // XZ 草图的局部 y 轴朝世界 -Z，z 取正写入才会落在筒体下方。
    cmd(
        "sketch.line",
        json!({
            "points": [
                [x0, r_out],
                [x1, r_out],
                [x1, r_in],
                [x0, r_in],
            ],
            "closed": true,
        }),
    )?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": name,
            "axis": { "type": "world", "axis": "X" },
            "angle": 2.0 * half_angle_deg,
            "symmetric": true,
            "operation": "join",
            "targets": [body],
            "join_profile_arcs": true,
        }),
    )?;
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
    if !matches!(
        saddle_type.as_str(),
        "A" | "BI" | "BII" | "BIII" | "BIV" | "BV"
    ) {
        return Err(invalid(
            "saddle_type",
            "支座型式只能是 A / BI / BII / BIII / BIV / BV",
        ));
    }
    let is_bent = matches!(saddle_type.as_str(), "BIV" | "BV");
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

    // 仅 BII 为 150° 包角；A / BI / BIII / BIV / BV 均为 120°（NB/T 47065.1-2018 表 1）。
    let default_wrap = if saddle_type == "BII" { 150.0 } else { 120.0 };
    let wrap = input.wrap_angle_deg.unwrap_or(default_wrap);
    if (wrap - 120.0).abs() > 1e-9 && (wrap - 150.0).abs() > 1e-9 {
        return Err(invalid("wrap_angle_deg", "包角只能是 120° 或 150°"));
    }
    // BIII / BV 无垫板；A / BI / BII / BIV 带垫板（NB/T 47065.1-2018 表 1 单一真源）。
    let with_wear = input
        .with_wear_plate
        .unwrap_or_else(|| crate::standards::saddle::default_saddle_with_wear(&saddle_type));
    let use_std = input.use_standard_table.unwrap_or(true);
    let grade = input.material.as_deref().unwrap_or("Q235B");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (parent, slots) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell"],
        "鞍式支座只能挂在筒节上；请选择 type = shell 的父主构件",
    )?;
    let slot = parent.slot;
    let di = parent.di_mm;
    if matches!(saddle_type.as_str(), "A" | "BII") && di < 999.5 {
        return Err(invalid(
            "saddle_type",
            format!("{saddle_type} 型鞍座适用于 DN1000~6000，DN{di:.0} 请选用 BI/BIII/BIV/BV"),
        ));
    }
    if matches!(saddle_type.as_str(), "BIII" | "BIV" | "BV") && di > 950.5 {
        return Err(invalid(
            "saddle_type",
            format!("{saddle_type} 型鞍座适用于 DN168~950，DN{di:.0} 请选用 A/BI/BII"),
        ));
    }
    let shell_t = parent.thickness_mm;
    // NB/T 47065.1：L 为筒体切线间长度（仅统计筒节，不含封头曲面深度）
    let l_span = doc
        .assembly()
        .map(|a| {
            a.main_components
                .iter()
                .zip(slots.iter())
                .filter(|(c, _)| c.kind == "shell")
                .map(|(_, s)| s.length_mm)
                .sum::<f64>()
        })
        .filter(|&v| v > 0.0)
        .unwrap_or(slot.length_mm);
    let ri = di / 2.0;
    let r_od = ri + shell_t;
    let std_dims = catalog::saddle_standard_dims(di, &saddle_type);
    // 表 1：小直径（1/2 筋）与大口径（4/6 筋）均设筋板，弯制 BIV/BV 同样按表 5~7 设筋。
    let rib_count = std_dims.rib_count;
    let wear_t = input.wear_plate_thickness_mm.unwrap_or(if use_std {
        std_dims.wear_thk_mm
    } else {
        shell_t
    });
    let center_h = input.center_height_mm.unwrap_or(if use_std {
        // NB/T 47065.1-2018 图 1~11：h 为垫板底面（无垫板时为壳体外底面）至底板底面的净高，
        // 故中心高 H = Ri + δn + (δ4) + h。
        r_od + (if with_wear { wear_t } else { 0.0 }) + std_dims.clearance_h_mm
    } else {
        1500.0
    });
    let width = input.saddle_width_mm.unwrap_or(if use_std {
        std_dims.saddle_width_mm
    } else {
        300.0
    });
    let web_t = input
        .web_thickness_mm
        .unwrap_or(if use_std { std_dims.web_thk_mm } else { 12.0 });
    let base_t =
        input
            .base_plate_thickness_mm
            .unwrap_or(if use_std { std_dims.base_thk_mm } else { 20.0 });
    let base_w = input.base_width_mm.unwrap_or(if use_std {
        std_dims.base_width_mm
    } else {
        2000.0
    });
    if !(100.0..=4000.0).contains(&width) {
        return Err(invalid(
            "saddle_width_mm",
            "支座轴向宽度需在 100 ~ 4000 mm 之间",
        ));
    }
    if !(4.0..=80.0).contains(&web_t) {
        return Err(invalid("web_thickness_mm", "腹板厚度需在 4 ~ 80 mm 之间"));
    }
    if !(6.0..=150.0).contains(&base_t) {
        return Err(invalid(
            "base_plate_thickness_mm",
            "底板厚度需在 6 ~ 150 mm 之间",
        ));
    }
    if !(300.0..=8000.0).contains(&base_w) {
        return Err(invalid("base_width_mm", "底板宽度需在 300 ~ 8000 mm 之间"));
    }
    if width < 3.0 * web_t {
        return Err(invalid(
            "saddle_width_mm",
            format!(
                "支座宽度需至少容纳腹板与安装余量（≥ 3 × 腹板厚 = {:.1} mm）",
                3.0 * web_t
            ),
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
    // 标准鞍座的弧形托板就是垫板（δ4），不再另叠一层同厚弧板；
    // 无垫板的 BⅢ/BⅣ/BⅤ 型才用腹板厚度做本体弧板。
    let arc_t = if with_wear { 0.0 } else { web_t };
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
    // NB/T 47065.1-2018 图 1~11：
    // - DN1000~4000：腹板底端距底板左右边各内缩 10 mm，距底板背边 10 mm；
    // - DN≥4100：内缩 15 mm；DN<1000（图 4/5）：l1 - 10（每侧内缩 5 mm）。
    let web_side_inset = if di >= 4100.0 {
        15.0
    } else if di >= 975.0 {
        10.0
    } else {
        5.0
    };
    let web_back_margin = if di >= 4100.0 { 15.0 } else { 10.0 };
    let bottom_half = (base_w / 2.0 - web_side_inset).max(0.0);
    if bottom_half < 60.0 {
        return Err(invalid(
            "base_width_mm",
            "底板宽度过小，无法容纳腹板落点（需 ≥ 2 × 80 mm + 40 mm）",
        ));
    }
    let web_cut_h = if di < 975.0 {
        0.0
    } else if wrap >= 145.0 {
        80.0
    } else {
        50.0
    };

    // API 省略时保持单座默认（兼容既有单座端到端测试）；对话框默认勾选成对双鞍座并显式传参。
    let pair_mode = input.pair_symmetric.unwrap_or(false);
    let specs: Vec<(&str, &str)> = if pair_mode {
        vec![("left_tl", "fixed"), ("right_tl", "sliding")]
    } else {
        vec![(ref_end.as_str(), end_kind.as_str())]
    };

    let preview = store::is_preview();
    let rep = if use_std {
        "standard_nb_t_47065_1"
    } else {
        "custom"
    };
    let mut created_ids = Vec::with_capacity(specs.len());
    let mut first_id = String::new();
    let mut first_comp = String::new();
    let mut first_body = String::new();
    let mut first_x = 0.0_f64;
    let mut first_standard_mark = String::new();

    for (idx, (cur_ref, cur_end)) in specs.iter().enumerate() {
        let cur_standard_mark = format!(
            "{}{}-{}",
            saddle_type,
            di.round() as i64,
            if *cur_end == "fixed" { "F" } else { "S" }
        );
        let x_center = resolve_axial_x(&slot, cur_ref, input.a_mm, "父筒节")?;
        let id = doc.next_id("saddle");
        control::progress(
            (0.15 + 0.35 * (idx as f64)) as f32,
            &format!(
                "创建鞍座 {id}：{} {} A={:.0}",
                saddle_type, cur_end, input.a_mm
            ),
        );

        let end_cn = if *cur_end == "sliding" { "滑动" } else { "固定" };
        let (comp_id, comp_name, body) = create_component_named(
            &format!("SADDLE_{saddle_type}"),
            &format!("鞍式支座_{saddle_type}_{end_cn}"),
        )?;

        // NB/T 47065.1-2018 图 12：左端支座腹板靠外侧（-X）、筋板朝内（+X）；
        // 右端支座镜像，腹板靠外侧（+X）、筋板朝内（-X）。
        let mirror_x = *cur_ref == "right_tl";
        let web_x0 = if mirror_x {
            width - web_back_margin - web_t
        } else {
            web_back_margin
        };
        let rib_t = if use_std {
            std_dims.rib_thk_mm
        } else {
            web_t.max(6.0)
        };
        let rib_bot = if use_std {
            std_dims
                .rib_width_mm
                .min((width - web_back_margin - web_t).max(rib_t))
                .max(rib_t)
        } else {
            (width - web_back_margin - web_t - 6.0).max(rib_t)
        };
        let rib_top = if use_std {
            std_dims.rib_bottom_width_mm.max(rib_bot)
        } else {
            (rib_bot * 1.35).max(rib_bot)
        };

        // 1) 底板
        let sk_base = format!("草图_鞍座底板_{comp_id}");
        sketch_polygon(&sk_base, &base_profile(center_h, base_t, base_w))?;
        extrude(&sk_base, width, 0.0, "new", &body)?;

        // 2) 单腹板偏置：NB/T 47065.1-2018 图 1~11（仅 1 块腹板，距底板背边 10/15 mm，
        //    顶部留 50/80 mm 切角并探入垫板 1.5 mm 以保证布尔并集水密）
        let web_radius = if with_wear {
            r_arc_in - 1.5
        } else {
            r_arc_out + 1.0
        };
        let eff_half = web_effective_half_angle_deg(web_radius, half, web_cut_h);
        let web_pts = web_profile(web_radius, eff_half, bottom_half, bottom_y - 2.0);
        let sk_web = format!("草图_鞍座腹板_{comp_id}");
        sketch_polygon(&sk_web, &web_pts)?;
        extrude(&sk_web, web_t, web_x0, "join", &body)?;

        // 4) 筋板（NB/T 47065.1-2018 图 1~11：全部焊在单腹板同一侧，底部轴宽 b2、顶部轴宽 b3；
        //    DN≥1000 时最外侧 2 块为平行腹板斜边的斜筋板，内侧 2 或 4 块为按净距 l3 排布的竖直筋板）
        if !preview && rib_count > 0 {
            let r_trim = r_od + 0.2;
            let mut needs_rib_trim = false;
            let r_contact = if with_wear {
                r_od + wear_t
            } else {
                r_od + arc_t
            };
            let z_bot = bottom_y - 1.5;
            // 筋板与腹板搭接 2 mm，保证布尔并集无零厚边。
            let (x_web_join, x_bot_front, x_top_front) = if mirror_x {
                (web_x0 + 2.0, web_x0 - rib_bot, web_x0 - rib_top)
            } else {
                let wf = web_x0 + web_t;
                (wf - 2.0, wf + rib_bot, wf + rib_top)
            };
            let (xb0, xb1) = if x_web_join <= x_bot_front {
                (x_web_join, x_bot_front)
            } else {
                (x_bot_front, x_web_join)
            };
            let (xt0, xt1) = if x_web_join <= x_top_front {
                (x_web_join, x_top_front)
            } else {
                (x_top_front, x_web_join)
            };

            let outer_edge_inset = 15.0;
            // 4a) 内侧竖直筋板（XZ 平面梯形，顶边为 y 处圆柱母线的水平直线 z = -sqrt(R^2 - y^2) + 2）
            let v_ys = vertical_rib_y_centers(
                rib_count as usize,
                bottom_half,
                rib_t,
                std_dims.rib_len_mm,
                outer_edge_inset,
            );
            for (i, &y_c) in v_ys.iter().enumerate() {
                let y_outer = y_c.abs() + rib_t * 0.5;
                if y_outer >= r_contact - 5.0 {
                    continue;
                }
                // 按竖筋外侧面 y_outer 计算顶高，消除厚筋板外缘相对垫板弧面的脱空缝
                let z_top = -(r_contact * r_contact - y_outer * y_outer).max(0.0).sqrt() + 2.0;
                if z_top <= z_bot + 15.0 {
                    continue;
                }
                let y_inner = (y_c.abs() - rib_t * 0.5).max(0.0);
                if y_inner.hypot(z_top) < r_trim + 0.5 {
                    needs_rib_trim = true;
                }
                let sk_rib = format!("草图_鞍座竖筋_{comp_id}_{i}");
                cmd("sketch.create", json!({ "plane": "XZ", "name": sk_rib }))?;
                // XZ 草图局部 y 轴朝世界 -Z，故写入 -z；顶边沿轴向 x 为水平直线。
                cmd(
                    "sketch.line",
                    json!({
                        "points": [
                            [xb0, -z_bot],
                            [xb1, -z_bot],
                            [xt1, -z_top],
                            [xt0, -z_top],
                        ],
                        "closed": true,
                    }),
                )?;
                extrude(&sk_rib, rib_t, y_c - rib_t / 2.0, "join", &body)?;
            }

            // 4b) 最外侧 2 块斜筋板（DN≥1000、rib_count ≥ 4：平行腹板左右斜边，底端外缘距腹板边 15 mm）
            if rib_count >= 4 {
                let y_top_web = web_radius * eff_half.to_radians().sin();
                let z_top_web = -web_radius * eff_half.to_radians().cos();
                let tilt_rad = (y_top_web - bottom_half)
                    .atan2((z_top_web - bottom_y).max(1.0))
                    .clamp(0.0, 0.65);
                let tilt_deg = tilt_rad.to_degrees();
                let y_bot_c = bottom_half - outer_edge_inset - rib_t * 0.5;
                // 按斜筋外侧面起算接触长度，消除外尖角脱空缝
                let y_bot_o = y_bot_c + (rib_t * 0.5) * tilt_rad.cos();
                let z_bot_o = bottom_y - (rib_t * 0.5) * tilt_rad.sin();
                if let Some(rib_len) =
                    sloped_rib_length(y_bot_o, z_bot_o, tilt_rad, r_contact - 2.0)
                {
                    let y_top_i =
                        y_bot_c + rib_len * tilt_rad.sin() - (rib_t * 0.5) * tilt_rad.cos();
                    let z_top_i =
                        bottom_y + rib_len * tilt_rad.cos() + (rib_t * 0.5) * tilt_rad.sin();
                    if y_top_i.hypot(z_top_i) < r_trim + 0.5 {
                        needs_rib_trim = true;
                    }
                    let z_top_local = bottom_y + rib_len;
                    let mut sloped_tools: Vec<String> = Vec::with_capacity(2);
                    for (side_idx, sign) in [(-1.0_f64), 1.0_f64].into_iter().enumerate() {
                        let y_pivot = sign * y_bot_c;
                        let sk_srib = format!("草图_鞍座斜筋_{comp_id}_{side_idx}");
                        let rib_body = format!("{body}_斜筋_{side_idx}");
                        cmd("sketch.create", json!({ "plane": "XZ", "name": sk_srib }))?;
                        cmd(
                            "sketch.line",
                            json!({
                                "points": [
                                    [xb0, -(bottom_y - 2.0)],
                                    [xb1, -(bottom_y - 2.0)],
                                    [xt1, -z_top_local],
                                    [xt0, -z_top_local],
                                ],
                                "closed": true,
                            }),
                        )?;
                        extrude(&sk_srib, rib_t, y_pivot - rib_t / 2.0, "new", &rib_body)?;
                        // 绕 +X 轴旋转：+Y 侧取 -tilt_deg 使顶部向 +Y 倾斜；-Y 侧取 +tilt_deg 使顶部向 -Y 倾斜。
                        if tilt_deg > 0.1 {
                            cmd(
                                "solid.move",
                                json!({
                                    "bodies": [rib_body],
                                    "origin": [0.0, y_pivot, bottom_y],
                                    "axis": [1.0, 0.0, 0.0],
                                    "angle": -sign * tilt_deg,
                                }),
                            )?;
                        }
                        sloped_tools.push(rib_body);
                    }
                    cmd(
                        "solid.combine",
                        json!({
                            "target": body,
                            "tools": sloped_tools,
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    )?;
                }
            }

            // 若筋板按外缘埋入后内尖角越过 r_od + 0.2，先用同轴圆柱修齐内缘再装弧板/垫板，防止与筒体干涉
            if needs_rib_trim && r_contact > r_trim + 1.0 {
                let x_trim0 = xb0.min(xt0) - 2.0;
                let x_trim_len = (xb1.max(xt1) + 2.0 - x_trim0).max(10.0);
                let _ = cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_trim,
                        "height": x_trim_len,
                        "base": [x_trim0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [body],
                    }),
                );
            }

            // 5) 底板地脚螺栓孔（2 孔或 4 孔，滑动端长圆孔）：
            //    NB/T 47065.1-2018 图 7：2 孔在 y = ±l2/2；4 孔每侧两孔分别在 l2/2 与 l2/2 - l4，均位于 x = b1/2。
            let bolt_r = std_dims.bolt_hole_mm / 2.0;
            let y_outer = (std_dims.bolt_pitch_mm / 2.0).min(base_w / 2.0 - 25.0);
            let mut bolt_ys: Vec<f64> = vec![-y_outer, y_outer];
            if std_dims.bolt_x_pitch_mm > 1.0 && y_outer - std_dims.bolt_x_pitch_mm > 25.0 {
                let y_inner = y_outer - std_dims.bolt_x_pitch_mm;
                bolt_ys.push(-y_inner);
                bolt_ys.push(y_inner);
            }
            let bx = width / 2.0;
            let slot_len = std_dims.bolt_slot_len_mm.max(2.0 * bolt_r);
            let is_slot = *cur_end == "sliding" && slot_len > 2.0 * bolt_r + 0.5;
            let sk_bolt = format!("草图_鞍座螺栓孔_{comp_id}");
            cmd("sketch.create", json!({ "plane": "XY", "name": sk_bolt }))?;
            for &by in &bolt_ys {
                if is_slot {
                    // 长圆孔：两段半圆 + 直边，24 段折线闭合，沿容器轴向 X 伸长（图 12）。
                    let hm = (slot_len - 2.0 * bolt_r) / 2.0;
                    let segs = 12usize;
                    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(segs * 2 + 2);
                    for k in 0..=segs {
                        let a = -std::f64::consts::FRAC_PI_2
                            + std::f64::consts::PI * (k as f64) / (segs as f64);
                        pts.push([bx + hm + bolt_r * a.cos(), by + bolt_r * a.sin()]);
                    }
                    for k in 0..=segs {
                        let a = std::f64::consts::FRAC_PI_2
                            + std::f64::consts::PI * (k as f64) / (segs as f64);
                        pts.push([bx - hm + bolt_r * a.cos(), by + bolt_r * a.sin()]);
                    }
                    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
                } else {
                    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(24);
                    for k in 0..24 {
                        let a = std::f64::consts::TAU * (k as f64) / 24.0;
                        pts.push([bx + bolt_r * a.cos(), by + bolt_r * a.sin()]);
                    }
                    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
                }
            }
            extrude(&sk_bolt, base_t + 20.0, -center_h - 10.0, "cut", &body)?;
        }

        // 3) 本体弧板：无垫板时按腹板厚度建（置于筋板内缘修齐之后，避免误切弧板内壁）；有垫板时由垫板兼作弧板。
        if arc_t > 0.5 {
            let sk_arc = format!("草图_鞍座弧板_{comp_id}");
            revolve_band(&body, &sk_arc, 0.0, width, r_arc_in, r_arc_out, half)?;
        }

        // 6) 垫板（耐磨板）：同轴旋转解析弧板，内径 = 筒体外径，宽 b4、包角 wrap + 12°（132°/162°）；
        //    轴向以 e = (b4 - δ2 - b3)/2 居中包覆腹板与筋板顶宽（与表 8~12 的 e 完全一致）。
        let wear_w_actual = if with_wear {
            if use_std {
                std_dims.wear_width_mm.max(web_t + rib_top + 20.0)
            } else {
                (web_t + rib_top + 60.0).max(width + 20.0)
            }
        } else {
            0.0
        };
        if with_wear {
            let wear_w = wear_w_actual;
            let e_margin = ((wear_w - (web_t + rib_top)) * 0.5).max(10.0);
            let wear_x0 = if mirror_x {
                web_x0 + web_t + e_margin - wear_w
            } else {
                web_x0 - e_margin
            };
            let sk_wear = format!("草图_鞍座垫板_{comp_id}");
            revolve_band(
                &body,
                &sk_wear,
                wear_x0,
                wear_x0 + wear_w,
                r_od,
                r_od + wear_t,
                half + 6.0,
            )?;
        }

        let dx = x_center - width / 2.0;
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [dx, 0.0, 0.0] }),
        )?;
        let measured_mass_kg = if preview {
            0.0
        } else {
            cmd(
                "material.assign",
                json!({ "bodies": [body], "material": host_material }),
            )?;
            // 用宿主实测体积/质量作为 BOM 单重，避免解析公式漏算筋板、垫板与焊缝坡口。
            let measured = cmd("inspect.measure", json!({ "bodies": [body] }))?;
            measured["bodies"][0]["mass_g"]
                .as_f64()
                .map(|g| g / 1000.0)
                .unwrap_or(0.0)
        };

        let mut params = Map::new();
        params.insert("saddle_type".into(), json!(saddle_type));
        params.insert("end_kind".into(), json!(cur_end));
        params.insert("ref_end".into(), json!(cur_ref));
        params.insert("a_mm".into(), json!(input.a_mm));
        params.insert("axial_ref".into(), json!(cur_ref));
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
        params.insert("wear_width_mm".into(), json!(wear_w_actual));
        params.insert(
            "wear_plate_angle_deg".into(),
            json!(if with_wear { wrap + 12.0 } else { wrap }),
        );
        params.insert("shell_od_mm".into(), json!(2.0 * r_od));
        params.insert("material".into(), json!(grade));
        params.insert("body".into(), json!(body));
        params.insert("component_name".into(), json!(comp_name));
        params.insert("abs_x_mm".into(), json!(x_center));
        params.insert("rib_count".into(), json!(rib_count));
        params.insert("rib_thickness_mm".into(), json!(rib_t));
        params.insert("rib_len_mm".into(), json!(std_dims.rib_len_mm));
        params.insert("rib_width_mm".into(), json!(std_dims.rib_width_mm));
        params.insert(
            "rib_bottom_width_mm".into(),
            json!(std_dims.rib_bottom_width_mm),
        );
        params.insert("bolt_hole_mm".into(), json!(std_dims.bolt_hole_mm));
        params.insert("bolt_slot_len_mm".into(), json!(std_dims.bolt_slot_len_mm));
        params.insert("representation".into(), json!(rep));
        params.insert("standard_mark".into(), json!(&cur_standard_mark));
        params.insert("bent".into(), json!(is_bent));
        params.insert("standard".into(), json!("NB/T 47065.1-2018"));
        params.insert("standard_ref".into(), json!("NB/T 47065.1-2018"));
        params.insert("geometry_mass_kg".into(), json!(measured_mass_kg));
        if let Some(vl) = crate::standards::data::vcad_saddle_data::lookup_saddle_load(&saddle_type, di) {
            params.insert("model_key".into(), json!(vl.model_key));
            params.insert("bolt_spec".into(), json!(vl.bolt_spec));
            params.insert("allowable_load_kn".into(), json!(vl.allowable_load_kn));
            params.insert("handbook_weight_kg".into(), json!(vl.handbook_weight_kg));
        }

        doc.assembly_mut().attachments.push(Attachment {
            id: id.clone(),
            kind: "saddle".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
        if idx == 0 {
            first_id = id.clone();
            first_comp = comp_name;
            first_body = body;
            first_x = x_center;
            first_standard_mark = cur_standard_mark;
        }
        created_ids.push(id);
    }

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "saddle",
        "saddle_type": saddle_type,
        "standard_mark": first_standard_mark,
        "bent": is_bent,
        "id": first_id,
        "ids": created_ids,
        "paired": pair_mode,
        "parent_id": input.parent_id,
        "component": first_comp,
        "body": first_body,
        "x_mm": first_x,
        "a_mm": input.a_mm,
        "wrap_angle_deg": wrap,
        "center_height_mm": center_h,
        "center_height_semantics": "底板底面至筒体中心线",
        "wear_plate": with_wear,
        "rib_count": rib_count,
        "representation": rep,
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        arc_chain, band_profile, base_profile, check_a, sloped_rib_length, vertical_rib_y_centers,
        web_effective_half_angle_deg, web_profile,
    };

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
        let pts = web_profile(1228.0, 60.0, 850.0, -1434.0);
        assert_eq!(pts.first().unwrap(), &[-1434.0, -850.0]);
        assert_eq!(pts.last().unwrap(), &[-1434.0, 850.0]);
        // 弧首点：z = -R·cos60 = -614，y = -R·sin60
        let first_arc = pts[1];
        assert!((first_arc[0] + 614.0).abs() < 1e-6);
        assert!((first_arc[1] + 1228.0 * 60f64.to_radians().sin()).abs() < 1e-6);
    }

    #[test]
    fn band_profile_is_symmetric_and_closes_on_inner_radius() {
        let p = band_profile(1228.0, 1240.0, 60.0);
        let n = arc_chain(1240.0, -60.0, 60.0).len();
        assert_eq!(p.len(), 2 * n);
        assert!((p[0][0] + 620.0).abs() < 1e-6);
        assert!((p[p.len() - 1][0] + 614.0).abs() < 1e-6);
    }

    #[test]
    fn web_profile_150_deg_stays_outside_arc_without_self_intersection() {
        // DN2400 BII 150° 典型工况（窄底板回归）：R=1231，half=75°，bottom_half=762.6，bottom_y=-1436
        let r = 1231.0;
        let pts = web_profile(r, 75.0, 762.6, -1436.0);
        let shoulder_l = pts[1];
        let arc_start = pts[2];
        assert!((shoulder_l[1] - arc_start[1]).abs() < 1e-6);
        assert!(shoulder_l[0] < arc_start[0] - 1.0);
        assert!(shoulder_l[0] > -1436.0 + 1.0);
        let p0 = pts[0];
        let p1 = pts[1];
        for k in 0..=20 {
            let t = k as f64 / 20.0;
            let y = p0[0] + (p1[0] - p0[0]) * t;
            let z = p0[1] + (p1[1] - p0[1]) * t;
            assert!(y.hypot(z) > r + 1.0, "斜边 t={t} 侵入圆弧内");
        }
    }

    #[test]
    fn dn2400_bi_rib_layout_matches_nbt47065_fig7() {
        // DN2400 BI-120：l1=1720 -> bottom_half=850，δ3=16，l3=266，外筋底外缘内缩 15 mm
        // 按 NB/T 47065.1-2018 表 1/图 7 共 6 块筋板（外 2 斜 + 内 4 竖），中心应落在 ±545、±263 mm
        let ys = vertical_rib_y_centers(6, 850.0, 16.0, 266.0, 15.0);
        assert_eq!(ys.len(), 4);
        assert!((ys[0] + 545.0).abs() < 1e-6);
        assert!((ys[1] + 263.0).abs() < 1e-6);
        assert!((ys[2] - 263.0).abs() < 1e-6);
        assert!((ys[3] - 545.0).abs() < 1e-6);
    }

    #[test]
    fn small_saddle_without_l3_keeps_two_edge_ribs() {
        // 表 5/6 无 l3 列（l3=0）：DN168 底板宽 180、每侧内缩 5 → bottom_half=85，δ3=8
        // 2 块筋板应贴底板两端对称布置，而不是退化成居中 1 块
        let ys = vertical_rib_y_centers(2, 85.0, 8.0, 0.0, 15.0);
        assert_eq!(ys.len(), 2);
        assert!((ys[0] + 81.0).abs() < 1e-6);
        assert!((ys[1] - 81.0).abs() < 1e-6);
        // 表 7 DN500：l3=250、δ3=8 → 中心距 258，中心 ±129
        let ys500 = vertical_rib_y_centers(2, 225.0, 8.0, 250.0, 15.0);
        assert_eq!(ys500.len(), 2);
        assert!((ys500[0] + 129.0).abs() < 1e-6);
        assert!((ys500[1] - 129.0).abs() < 1e-6);
    }

    #[test]
    fn dn2400_bi_outer_sloped_rib_meets_wear_plate_arc() {
        // R_web = 1228.5, 50 mm 顶角切除后有效半包角 ≈ 57.3°，外侧斜筋板应稳稳交于垫板外圆
        let r_web = 1228.5;
        let eff = web_effective_half_angle_deg(r_web, 60.0, 50.0);
        assert!(eff > 55.0 && eff < 59.0);
        let y_top = r_web * eff.to_radians().sin();
        let z_top = -r_web * eff.to_radians().cos();
        let tilt = (y_top - 850.0).atan2(z_top - (-1434.0));
        let len = sloped_rib_length(827.0, -1434.0, tilt, 1228.0).expect("斜筋应与垫板相交");
        assert!(len > 700.0 && len < 820.0, "意外的斜筋长度: {len}");
        // 验证斜筋顶端精确落在圆周上
        let y_end = 827.0 + len * tilt.sin();
        let z_end = -1434.0 + len * tilt.cos();
        assert!((y_end.hypot(z_end) - 1228.0).abs() < 1e-4);
    }
}
