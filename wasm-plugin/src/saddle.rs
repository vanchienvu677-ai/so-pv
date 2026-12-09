//! 卧式容器鞍式支座（NB/T 47065.1-2018 A/BI/BII 查表建模）。
//!
//! 几何路线：在 YZ 平面（垂直于筒体轴、x=+Y / y=+Z）画封闭截面，
//! 再沿 +X 法向拉伸；包含底板、双腹板（150° 大包角自动插入切线过渡肩点防自交）、
//! 弧板、纵向筋板、地脚螺栓孔及可选耐磨板。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::create_component;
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
    let is_bent = saddle_type == "BV";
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

    // BII / BIV 为 150° 包角；A / BI / BIII / BV 为 120°。
    let default_wrap = if matches!(saddle_type.as_str(), "BII" | "BIV") {
        150.0
    } else {
        120.0
    };
    let wrap = input.wrap_angle_deg.unwrap_or(default_wrap);
    if (wrap - 120.0).abs() > 1e-9 && (wrap - 150.0).abs() > 1e-9 {
        return Err(invalid("wrap_angle_deg", "包角只能是 120° 或 150°"));
    }
    // BIII / BIV / BV 为标准无垫板型式；A / BI / BII 默认带垫板。
    let with_wear = input
        .with_wear_plate
        .unwrap_or(!matches!(saddle_type.as_str(), "BIII" | "BIV" | "BV"));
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
    // BV 为弯制支座，不设横向筋板；元数据不能继续沿用查表筋板数。
    let rib_count = if is_bent { 0 } else { std_dims.rib_count };
    let center_h = input.center_height_mm.unwrap_or(if use_std {
        std_dims.center_height_mm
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
    let wear_t = input.wear_plate_thickness_mm.unwrap_or(if use_std {
        std_dims.wear_thk_mm
    } else {
        shell_t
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
                "支座宽度需至少容纳两块腹板（≥ 3 × 腹板厚 = {:.1} mm）",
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
    // 无垫板的 BⅢ 型才用腹板厚度做本体弧板。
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
    let bottom_half = (0.62 * r_arc_in).min(base_w / 2.0 - 20.0);
    if bottom_half < 60.0 {
        return Err(invalid(
            "base_width_mm",
            "底板宽度过小，无法容纳腹板落点（需 ≥ 2 × 80 mm + 40 mm）",
        ));
    }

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

    for (idx, (cur_ref, cur_end)) in specs.iter().enumerate() {
        let x_center = resolve_axial_x(&slot, cur_ref, input.a_mm, "父筒节")?;
        let id = doc.next_id("saddle");
        control::progress(
            (0.15 + 0.35 * (idx as f64)) as f32,
            &format!(
                "创建鞍座 {id}：{} {} A={:.0}",
                saddle_type, cur_end, input.a_mm
            ),
        );

        let (comp_id, comp_name, body) = create_component(&format!("SADDLE_{saddle_type}"))?;

        // 1) 底板
        let sk_base = format!("Sk_SaddleBase_{comp_id}");
        sketch_polygon(&sk_base, &base_profile(center_h, base_t, base_w))?;
        extrude(&sk_base, width, 0.0, "new", &body)?;

        // 2) 两块腹板：薄板贴支座两端，弧顶按有无垫板分别搭接到垫板内侧/弧板外侧
        let web_radius = if with_wear {
            r_arc_in - 1.0
        } else {
            r_arc_out + 1.0
        };
        let web_pts = web_profile(web_radius, half, bottom_half, bottom_y - 2.0);
        let sk_web_l = format!("Sk_SaddleWebL_{comp_id}");
        sketch_polygon(&sk_web_l, &web_pts)?;
        extrude(&sk_web_l, web_t, 0.0, "join", &body)?;
        let sk_web_r = format!("Sk_SaddleWebR_{comp_id}");
        sketch_polygon(&sk_web_r, &web_pts)?;
        extrude(&sk_web_r, web_t, width - web_t, "join", &body)?;

        // 3) 本体弧板：无垫板时按腹板厚度建；有垫板时由垫板兼作弧板，避免双层叠料。
        if arc_t > 0.5 {
            let sk_arc = format!("Sk_SaddleArc_{comp_id}");
            revolve_band(&body, &sk_arc, 0.0, width, r_arc_in, r_arc_out, half)?;
        }

        // 4) 筋板（NB/T 47065.1-2018：纵向梯形板，沿底板宽度方向均布；
        //    每块筋板在 XZ 平面内，顶部按所在位置的弧板外表面切平，不能做成横向小隔板）
        if !preview && !is_bent {
            let rib_n = std_dims.rib_count.max(2) as usize;
            let rib_t = if use_std {
                std_dims.rib_thk_mm
            } else {
                web_t.max(6.0)
            };
            let rib_bot = if use_std {
                std_dims.rib_bottom_width_mm.max(width + 2.0 * rib_t)
            } else {
                (width + 40.0).max(120.0)
            };
            let rib_top = if use_std {
                std_dims.rib_width_mm.max(rib_t).min(rib_bot - 2.0)
            } else {
                (rib_bot * 0.75).max(rib_t)
            };
            let r_contact = if with_wear {
                r_od + wear_t
            } else {
                r_od + arc_t
            };
            let z_bot = bottom_y - 1.0;
            let x_bot0 = (width - rib_bot) / 2.0;
            let x_bot1 = x_bot0 + rib_bot;
            let x_top0 = (width - rib_top) / 2.0;
            let x_top1 = x_top0 + rib_top;
            // 两端各留一个筋板厚度再加 40 mm，避免筋板悬出底板边缘。
            let y_edge = (base_w / 2.0 - rib_t - 40.0).max(0.0);
            for i in 0..rib_n {
                let y = if rib_n <= 1 {
                    0.0
                } else {
                    -y_edge + 2.0 * y_edge * (i as f64) / ((rib_n - 1) as f64)
                };
                let under = r_contact * r_contact - y * y;
                if under <= 1.0 {
                    continue;
                }
                let z_top = -under.sqrt() + 2.0;
                if z_top <= z_bot + 20.0 {
                    continue;
                }
                let sk_rib = format!("Sk_SaddleRib_{comp_id}_{i}");
                cmd(
                    "sketch.create",
                    json!({ "plane": "XZ", "name": sk_rib }),
                )?;
                // XZ 草图的局部 y 轴朝世界 -Z，故 z 取负写入。
                cmd(
                    "sketch.line",
                    json!({
                        "points": [
                            [x_bot0, -z_bot],
                            [x_bot1, -z_bot],
                            [x_top1, -z_top],
                            [x_top0, -z_top],
                        ],
                        "closed": true,
                    }),
                )?;
                extrude(&sk_rib, rib_t, y - rib_t / 2.0, "join", &body)?;
            }
            // 5) 底板地脚螺栓孔（2孔或4孔，滑动端长圆孔）：单张 XY DXF 一次拉伸切除（12次→3次宿主调用）
            let bolt_r = std_dims.bolt_hole_mm / 2.0;
            let z_off = (std_dims.bolt_pitch_mm / 2.0).min(base_w / 2.0 - 25.0);
            let x_offsets: Vec<f64> = if std_dims.bolt_x_pitch_mm > 1.0 {
                let xo = (std_dims.bolt_x_pitch_mm / 2.0).min(width / 2.0 - 25.0);
                vec![width / 2.0 - xo, width / 2.0 + xo]
            } else {
                vec![width / 2.0]
            };
            let slot_len = std_dims.bolt_slot_len_mm.max(2.0 * bolt_r);
            let is_slot = *cur_end == "sliding" && slot_len > 2.0 * bolt_r + 0.5;
            let sk_bolt = format!("Sk_SaddleBolt_{comp_id}");
            cmd("sketch.create", json!({ "plane": "XY", "name": sk_bolt }))?;
            for &bx in &x_offsets {
                for &by in &[-z_off, z_off] {
                    if is_slot {
                        // 长圆孔：两段半圆 + 直边，24 段折线闭合，避免依赖 file 权限的 DXF 导入。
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
            }
            extrude(&sk_bolt, base_t + 20.0, -center_h - 10.0, "cut", &body)?;
        }

        // 6) 耐磨板：同轴带，内径 = 筒体外径，宽 b4、包角 +12°
        if with_wear {
            let wear_w = if use_std {
                std_dims.wear_width_mm.max(width + 20.0)
            } else {
                width + 20.0
            };
            let wear_off = (width - wear_w) / 2.0;
            let sk_wear = format!("Sk_SaddleWear_{comp_id}");
            revolve_band(
                &body,
                &sk_wear,
                wear_off,
                wear_off + wear_w,
                r_od,
                r_od + wear_t,
                half + 2.0,
            )?;
        }

        let dx = x_center - width / 2.0;
        cmd(
            "solid.move",
            json!({ "bodies": [body], "translate": [dx, 0.0, 0.0] }),
        )?;
        if !preview {
            cmd(
                "material.assign",
                json!({ "bodies": [body], "material": host_material }),
            )?;
        }
        // 用宿主实测体积/质量作为 BOM 单重，避免解析公式漏算筋板、垫板与焊缝坡口。
        let measured = cmd("inspect.measure", json!({ "bodies": [body] }))?;
        let measured_mass_kg = measured["bodies"][0]["mass_g"]
            .as_f64()
            .map(|g| g / 1000.0)
            .unwrap_or(0.0);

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
        params.insert("shell_od_mm".into(), json!(2.0 * r_od));
        params.insert("material".into(), json!(grade));
        params.insert("body".into(), json!(body));
        params.insert("component_name".into(), json!(comp_name));
        params.insert("abs_x_mm".into(), json!(x_center));
        params.insert("rib_count".into(), json!(rib_count));
        params.insert("rib_len_mm".into(), json!(std_dims.rib_len_mm));
        params.insert("rib_width_mm".into(), json!(std_dims.rib_width_mm));
        params.insert(
            "rib_bottom_width_mm".into(),
            json!(std_dims.rib_bottom_width_mm),
        );
        params.insert("bolt_hole_mm".into(), json!(std_dims.bolt_hole_mm));
        params.insert("bolt_slot_len_mm".into(), json!(std_dims.bolt_slot_len_mm));
        params.insert("representation".into(), json!(rep));
        params.insert("standard".into(), json!("NB/T 47065.1-2018"));
        params.insert("standard_ref".into(), json!("NB/T 47065.1-2018"));
        params.insert("geometry_mass_kg".into(), json!(measured_mass_kg));
        if let Some(vl) = crate::vcad_saddle_data::lookup_saddle_load(&saddle_type, di) {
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
        }
        created_ids.push(id);
    }

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "saddle",
        "saddle_type": saddle_type,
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
