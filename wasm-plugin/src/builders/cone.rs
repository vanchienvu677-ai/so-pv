//! 锥形封头 / 变径锥段（GB/T 25198-2023 CHA/CHB）—— `insert-cone`。
//!
//! 几何路线：在 XY 平面画闭合中空梯形截面（大端直边 → 锥段外壁 → 小端直边 →
//! 小端内壁 → 锥段内壁 → 大端内壁闭合），绕 X 轴回转 360°，支持 `+X` 与 `-X` 朝向。
//! `kind = "cone"`，已与 `topology::axial_length_mm` 及 `pv-sync` 无缝串联。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::{create_component, main_insertion_point};
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct ConeInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    large_diameter_mm: f64,
    small_diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    half_apex_angle_deg: Option<f64>,
    #[serde(default)]
    length_mm: Option<f64>,
    #[serde(default)]
    straight_flange_large_mm: Option<f64>,
    #[serde(default)]
    straight_flange_small_mm: Option<f64>,
    /// 大端折边转角内半径 rL（mm，GB/T 25198-2023 CHA/CHB 折边锥形封头，0 或省略为无折边）
    #[serde(default)]
    knuckle_radius_large_mm: Option<f64>,
    /// 小端折边转角内半径 rS（mm，GB/T 25198-2023 折边锥段，0 或省略为无折边）
    #[serde(default)]
    knuckle_radius_small_mm: Option<f64>,
    #[serde(default)]
    cone_type: Option<String>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 根据大小端内径与半顶角计算锥段高度（不含直边）。
pub fn cone_body_height(di_large: f64, di_small: f64, half_apex_deg: f64) -> f64 {
    let dr = (di_large - di_small) / 2.0;
    dr / half_apex_deg.to_radians().tan()
}

/// 生成一段圆弧的 4 点三次 Bézier 控制点（用于大端/小端折边回转截面）。
fn cubic_arc_pts(
    cx: f64,
    cy: f64,
    r: f64,
    a0: f64,
    a1: f64,
    sign: f64,
    concave: bool,
) -> Vec<[f64; 2]> {
    let way = if a1 >= a0 { 1.0 } else { -1.0 };
    let handle = (4.0 / 3.0) * r * ((a1 - a0).abs() / 4.0).tan();
    type CurveFnPair = (fn(f64, f64, f64, f64) -> [f64; 2], fn(f64) -> [f64; 2]);
    let (point, tangent): CurveFnPair = if concave {
        (
            |cx, cy, r, a| [cx - r * a.sin(), cy - r * a.cos()],
            |a| [-a.cos(), a.sin()],
        )
    } else {
        (
            |cx, cy, r, a| [cx + r * a.sin(), cy + r * a.cos()],
            |a| [a.cos(), -a.sin()],
        )
    };
    let p0 = point(cx, cy, r, a0);
    let p3 = point(cx, cy, r, a1);
    let t0 = tangent(a0);
    let t1 = tangent(a1);
    [
        p0,
        [p0[0] + way * handle * t0[0], p0[1] + way * handle * t0[1]],
        [p3[0] - way * handle * t1[0], p3[1] - way * handle * t1[1]],
        p3,
    ]
    .into_iter()
    .map(|p| [sign * p[0], p[1]])
    .collect()
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: ConeInput = serde_json::from_value(raw.clone())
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
    if !(2.0..=200.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 200 mm 之间"));
    }
    let di_l = if basis == "OD" {
        input.large_diameter_mm - 2.0 * t
    } else {
        input.large_diameter_mm
    };
    let di_s = if basis == "OD" {
        input.small_diameter_mm - 2.0 * t
    } else {
        input.small_diameter_mm
    };
    if !(200.0..=6000.0).contains(&di_l) {
        return Err(invalid(
            "large_diameter_mm",
            format!("大端折算内径 {di_l:.1} mm 超出 200 ~ 6000 mm"),
        ));
    }
    if !(50.0..di_l).contains(&di_s) {
        return Err(invalid(
            "small_diameter_mm",
            format!("小端折算内径 {di_s:.1} mm 需在 50 mm 与大端内径 {di_l:.1} mm 之间"),
        ));
    }

    let h_large = input.straight_flange_large_mm.unwrap_or(40.0);
    let h_small = input.straight_flange_small_mm.unwrap_or(25.0);
    if !(0.0..=200.0).contains(&h_large) || !(0.0..=200.0).contains(&h_small) {
        return Err(invalid(
            "straight_flange_large_mm",
            "大小端直边高度需在 0 ~ 200 mm 之间",
        ));
    }

    let r_k_l = input.knuckle_radius_large_mm.unwrap_or(0.0).max(0.0);
    let r_k_s = input.knuckle_radius_small_mm.unwrap_or(0.0).max(0.0);
    if r_k_l > di_l * 0.35 {
        return Err(invalid(
            "knuckle_radius_large_mm",
            "大端折边转角半径 rL 不能超过 0.35·Di_L",
        ));
    }
    if r_k_s > 0.0 && r_k_s <= t + 2.0 {
        return Err(invalid(
            "knuckle_radius_small_mm",
            format!("小端折边转角内半径 rS 须大于壁厚 + 2 mm（当前壁厚 {t:.1} mm）"),
        ));
    }
    if r_k_s > di_l * 0.35 {
        return Err(invalid(
            "knuckle_radius_small_mm",
            "小端折边转角半径 rS 不能超过 0.35·Di_L",
        ));
    }

    let (cone_h, half_angle) = match (input.length_mm, input.half_apex_angle_deg) {
        (Some(total_l), _) => {
            let body_h = total_l - h_large - h_small;
            if body_h < 10.0 {
                return Err(invalid(
                    "length_mm",
                    format!("锥段总长 {total_l:.1} mm 须大于两端直边之和 + 10 mm"),
                ));
            }
            let ang = (((di_l - di_s) / 2.0) / body_h).atan().to_degrees();
            (body_h, ang)
        }
        (None, Some(ang)) => {
            if !(5.0..=60.0).contains(&ang) {
                return Err(invalid(
                    "half_apex_angle_deg",
                    "锥体半顶角 α 需在 5° ~ 60° 之间",
                ));
            }
            (cone_body_height(di_l, di_s, ang), ang)
        }
        (None, None) => {
            let ang = 30.0;
            (cone_body_height(di_l, di_s, ang), ang)
        }
    };
    let alpha = half_angle.to_radians();
    let is_knuckled = r_k_l > 1e-3 || r_k_s > 1e-3;
    // 折边锥壳在给定半顶角 α 与 rL/rS 下，过渡段总轴向长度 = (R_Li - R_Si)/tan(α) + (rL + rS)·tan(α/2)
    let r_li = di_l / 2.0;
    let r_lo = r_li + t;
    let r_si = di_s / 2.0;
    let r_so = r_si + t;
    let y1_in = r_li - r_k_l * (1.0 - alpha.cos());
    let y2_in = r_si + r_k_s * (1.0 - alpha.cos());
    let eff_cone_h = if is_knuckled {
        if y1_in <= y2_in + 1.0 {
            return Err(invalid(
                "knuckle_radius_large_mm",
                "大/小端折边半径之和过大，直锥段高度不足 1 mm，请减小折边半径或增大大小端直径差",
            ));
        }
        r_k_l * alpha.sin() + (y1_in - y2_in) / alpha.tan() + r_k_s * alpha.sin()
    } else {
        cone_h
    };
    let total_length = h_large + eff_cone_h + h_small;

    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    if dir != "+X" && dir != "-X" {
        return Err(invalid(
            "direction",
            "朝向只能是 +X（大端在左、小端向右）或 -X（大端在右、小端向左）",
        ));
    }
    let sign = if dir == "-X" { -1.0 } else { 1.0 };

    let cone_type = input
        .cone_type
        .as_deref()
        .unwrap_or(if is_knuckled { "CHB" } else { "CHA" })
        .to_ascii_uppercase();
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());
    if dir == "-X" && cursor.abs() > 1e-9 {
        return Err(invalid(
            "direction",
            "朝左(-X)的锥段只能作为第一个主构件插入；若需大端在右的变径，请按正向串联",
        ));
    }

    let start_mm = if dir == "-X" {
        cursor - total_length
    } else {
        cursor
    };
    let end_mm = if dir == "-X" {
        cursor
    } else {
        cursor + total_length
    };
    let tangent_x = if dir == "-X" { end_mm } else { start_mm };

    let id = doc.next_id("cone");
    control::progress(
        0.15,
        &format!("创建锥段 {id}：DN{di_l:.0}→DN{di_s:.0} α={half_angle:.1}°"),
    );

    let (comp_id, comp_name, body) = create_component(&format!("CONE_DN{di_l:.0}_{di_s:.0}"))?;
    let px = |x: f64| sign * x;
    let sk = format!("Sk_Cone_{comp_id}");
    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;

    if !is_knuckled {
        // 无折边锥壳：中空梯形封闭截面
        let mut pts: Vec<[f64; 2]> = Vec::with_capacity(8);
        pts.push([px(0.0), r_li]);
        pts.push([px(0.0), r_lo]);
        if h_large > 1e-6 {
            pts.push([px(h_large), r_lo]);
        }
        pts.push([px(h_large + eff_cone_h), r_so]);
        if h_small > 1e-6 {
            pts.push([px(total_length), r_so]);
            pts.push([px(total_length), r_si]);
        } else {
            pts.push([px(h_large + eff_cone_h), r_si]);
        }
        pts.push([px(h_large + eff_cone_h), r_si]);
        if h_large > 1e-6 {
            pts.push([px(h_large), r_li]);
        }
        pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
        cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    } else {
        // 折边锥壳（GB/T 25198-2023）：大端/小端采用三次 Bézier 精确过渡圆弧
        let xc_l = h_large;
        let yc_l = r_li - r_k_l;
        let xc_s = h_large + eff_cone_h;
        let yc_s = r_si + r_k_s;
        let x1_out = xc_l + (r_k_l + t) * alpha.sin();
        let y1_out = yc_l + (r_k_l + t) * alpha.cos();
        let x2_out = xc_s - (r_k_s - t) * alpha.sin();
        let y2_out = yc_s - (r_k_s - t) * alpha.cos();
        let x1_in = xc_l + r_k_l * alpha.sin();
        let x2_in = xc_s - r_k_s * alpha.sin();

        // 1) 大端端面 + 大端外直边
        if h_large > 1e-6 {
            cmd(
                "sketch.line",
                json!({ "points": [[px(0.0), r_li], [px(0.0), r_lo], [px(h_large), r_lo]] }),
            )?;
        } else {
            cmd(
                "sketch.line",
                json!({ "points": [[px(0.0), r_li], [px(0.0), r_lo]] }),
            )?;
        }
        // 2) 大端外折边圆弧（0 → α）
        if r_k_l > 1e-3 {
            cmd(
                "sketch.spline.control_point",
                json!({ "points": cubic_arc_pts(xc_l, yc_l, r_k_l + t, 0.0, alpha, sign, false) }),
            )?;
        }
        // 3) 外直锥段
        let out_cone_start = if r_k_l > 1e-3 {
            [px(x1_out), y1_out]
        } else {
            [px(h_large), r_lo]
        };
        let out_cone_end = if r_k_s > 1e-3 {
            [px(x2_out), y2_out]
        } else {
            [px(xc_s), r_so]
        };
        cmd(
            "sketch.line",
            json!({ "points": [out_cone_start, out_cone_end] }),
        )?;
        // 4) 小端外折边圆弧（α → 0）
        if r_k_s > 1e-3 {
            cmd(
                "sketch.spline.control_point",
                json!({ "points": cubic_arc_pts(xc_s, yc_s, r_k_s - t, alpha, 0.0, sign, true) }),
            )?;
        }
        // 5) 小端外直边 + 小端端面 + 小端内直边
        if h_small > 1e-6 {
            cmd(
                "sketch.line",
                json!({ "points": [
                    [px(xc_s), r_so],
                    [px(total_length), r_so],
                    [px(total_length), r_si],
                    [px(xc_s), r_si]
                ]}),
            )?;
        } else {
            cmd(
                "sketch.line",
                json!({ "points": [[px(xc_s), r_so], [px(xc_s), r_si]] }),
            )?;
        }
        // 6) 小端内折边圆弧（0 → α）
        if r_k_s > 1e-3 {
            cmd(
                "sketch.spline.control_point",
                json!({ "points": cubic_arc_pts(xc_s, yc_s, r_k_s, 0.0, alpha, sign, true) }),
            )?;
        }
        // 7) 内直锥段
        let in_cone_start = if r_k_s > 1e-3 {
            [px(x2_in), y2_in]
        } else {
            [px(xc_s), r_si]
        };
        let in_cone_end = if r_k_l > 1e-3 {
            [px(x1_in), y1_in]
        } else {
            [px(h_large), r_li]
        };
        cmd(
            "sketch.line",
            json!({ "points": [in_cone_start, in_cone_end] }),
        )?;
        // 8) 大端内折边圆弧（α → 0）
        if r_k_l > 1e-3 {
            cmd(
                "sketch.spline.control_point",
                json!({ "points": cubic_arc_pts(xc_l, yc_l, r_k_l, alpha, 0.0, sign, false) }),
            )?;
        }
        // 9) 大端内直边闭合
        if h_large > 1e-6 {
            cmd(
                "sketch.line",
                json!({ "points": [[px(h_large), r_li], [px(0.0), r_li]] }),
            )?;
        }
    }

    control::progress(0.7, "绕 X 轴回转生成锥段");
    cmd(
        "solid.revolve",
        json!({ "axis": "X", "angle": "360 deg", "profiles": "all", "body_name": body }),
    )?;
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
    params.insert("cone_type".into(), json!(cone_type));
    params.insert("is_knuckled".into(), json!(is_knuckled));
    params.insert("knuckle_radius_large_mm".into(), json!(r_k_l));
    params.insert("knuckle_radius_small_mm".into(), json!(r_k_s));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.large_diameter_mm));
    params.insert("large_diameter_mm".into(), json!(input.large_diameter_mm));
    params.insert("small_diameter_mm".into(), json!(input.small_diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert(
        "half_apex_angle_deg".into(),
        json!((half_angle * 100.0).round() / 100.0),
    );
    params.insert("straight_flange_large_mm".into(), json!(h_large));
    params.insert("straight_flange_small_mm".into(), json!(h_small));
    params.insert(
        "length_mm".into(),
        json!((total_length * 100.0).round() / 100.0),
    );
    params.insert("direction".into(), json!(dir));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));

    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "cone".into(),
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
        "kind": "cone",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "length_mm": (total_length * 100.0).round() / 100.0,
        "half_apex_angle_deg": (half_angle * 100.0).round() / 100.0,
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod tests {
    use super::cone_body_height;

    #[test]
    fn thirty_degree_cone_height_is_exact() {
        // (2500 - 1500)/2 / tan(30°) = 500 * sqrt(3) ≈ 866.025
        let h = cone_body_height(2500.0, 1500.0, 30.0);
        assert!((h - 866.0254).abs() < 1e-3);
    }
}
