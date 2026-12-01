//! 锥形封头 / 变径锥段（GB/T 25198-2023 CHA/CHB）—— `insert-cone`。
//!
//! 几何路线：在 XY 平面画闭合中空梯形截面（大端直边 → 锥段外壁 → 小端直边 →
//! 小端内壁 → 锥段内壁 → 大端内壁闭合），绕 X 轴回转 360°，支持 `+X` 与 `-X` 朝向。
//! `kind = "cone"`，已与 `topology::axial_length_mm` 及 `pv-sync` 无缝串联。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, track_move};
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use crate::topology;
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
    let total_length = h_large + cone_h + h_small;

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
        .unwrap_or("CHB")
        .to_ascii_uppercase();
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (cursor, prev_id) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        (
            slots.last().map(|s| s.end_mm()).unwrap_or(0.0),
            assembly.main_components.last().map(|c| c.id.clone()),
        )
    };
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
    let r_li = di_l / 2.0;
    let r_lo = r_li + t;
    let r_si = di_s / 2.0;
    let r_so = r_si + t;

    // 沿 X 从大端（0）向小端（total_length）画中空梯形封闭截面
    let px = |x: f64| sign * x;
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(8);
    pts.push([px(0.0), r_li]);
    pts.push([px(0.0), r_lo]);
    if h_large > 1e-6 {
        pts.push([px(h_large), r_lo]);
    }
    pts.push([px(h_large + cone_h), r_so]);
    if h_small > 1e-6 {
        pts.push([px(total_length), r_so]);
        pts.push([px(total_length), r_si]);
    } else {
        pts.push([px(h_large + cone_h), r_si]);
    }
    pts.push([px(h_large + cone_h), r_si]);
    if h_large > 1e-6 {
        pts.push([px(h_large), r_li]);
    }

    // 去重相邻重合点
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);

    let sk = format!("Sk_Cone_{comp_id}");
    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;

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
        track_move(&body, tangent_x);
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
