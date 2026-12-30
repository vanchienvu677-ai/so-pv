//! 椭圆封头（`insert-head`）与半球形封头（`insert-spherical-head`）建造器。

use super::{sgn, KAPPA};
use crate::catalog;
use crate::core::cad_ops::{create_component_named, main_insertion_point};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct HeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    min_formed_thickness_mm: Option<f64>,
    #[serde(default)]
    straight_flange_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个 EHA 2:1 椭圆封头主构件（GB/T 25198-2023）。
///
/// 截面画在 XY 平面：X = 轴向，Y = 半径；绕 X 轴回转 360°。
/// `direction: "-X"` 表示封头朝左（左封头），只能作为第一个主构件插入，
/// 允许其占据负 X（切线与装配点 0 对齐），避免与筒节重叠。
pub fn insert_head(raw: &Value) -> Result<Value, PluginError> {
    let input: HeadInput = serde_json::from_value(raw.clone())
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
    if let Some(min_t) = input.min_formed_thickness_mm {
        if !min_t.is_finite() || min_t < 2.0 {
            return Err(invalid(
                "min_formed_thickness_mm",
                "最小成形厚度须为不小于 2 mm 的有限值",
            ));
        }
        if min_t > t {
            return Err(invalid(
                "min_formed_thickness_mm",
                "最小成形厚度不能大于名义厚度（成形只会减薄）",
            ));
        }
    }
    let h2 = input.straight_flange_mm.unwrap_or(40.0);
    if !(15.0..=150.0).contains(&h2) {
        return Err(invalid(
            "straight_flange_mm",
            "直边高度 h2 需在 15 ~ 150 mm 之间",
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
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }

    // EHA 2:1：椭圆深度 = Di/4，总深度 H = Di/4 + 直边 h2。
    let depth = di / 4.0;
    let h_total = depth + h2;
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
    let tangent_x = if dir == "-X" { end_mm } else { start_mm };

    let id = doc.next_id("head");
    control::progress(0.15, &format!("创建封头 {id}：EHA DN{di:.0} × δ{t:.0}"));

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
        &format!("HEAD_EHA_DN{di:.0}"),
        &format!("{side_cn}椭圆封头_DN{di:.0}"),
    )?;
    let a = di / 2.0;
    let b = depth;
    let ao = a + t;
    let bo = b + t;
    let sk = format!("草图_封头_{comp_id}");

    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    // 端面（切线处环形）→ 外壁直边 → 外椭圆 → 顶点 → 内椭圆 → 内壁直边 → 闭合
    let px = |x: f64| sgn(x, sign);
    cmd(
        "sketch.line",
        json!({ "points": [[px(0.0), a], [px(0.0), ao], [px(h2), ao]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2), ao],
            [px(h2 + KAPPA * bo), ao],
            [px(h2 + bo), KAPPA * ao],
            [px(h2 + bo), 0.0]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2 + bo), 0.0], [px(h2 + b), 0.0]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2 + b), 0.0],
            [px(h2 + b), KAPPA * a],
            [px(h2 + KAPPA * b), a],
            [px(h2), a]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2), a], [px(0.0), a]] }),
    )?;

    control::progress(0.70, "绕 X 轴回转");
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
    params.insert("head_type".into(), json!("EHA"));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert(
        "min_formed_thickness_mm".into(),
        json!(input.min_formed_thickness_mm.unwrap_or(t)),
    );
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
            kind: "elliptical_head".into(),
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
        "kind": "elliptical_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "total_depth_mm": h_total,
        "data_revision": revision,
    }))
}

#[derive(Debug, Deserialize)]
struct SphereHeadInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    straight_flange_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 新增一个半球形封头主构件（GB/T 25198-2023 EHS）。
/// 总深度 = Di/2（半球）+ 直边 h2；截面画在 XY 平面绕 X 轴回转。
pub fn insert_spherical_head(raw: &Value) -> Result<Value, PluginError> {
    let input: SphereHeadInput = serde_json::from_value(raw.clone())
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
    let h2 = input.straight_flange_mm.unwrap_or(25.0);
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
            "朝左(-X)的封头只能作为第一个主构件插入；请在空装配点上先插左封头，再插筒节",
        ));
    }

    // 半球：内表面深度 = R_in；总深按内表面口径（与 EHA 的 di/4+h2 同口径），总深 = Di/2 + h2。
    let a = di / 2.0;
    let ao = a + t;
    let h_total = a + h2;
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
    control::progress(0.15, &format!("创建球形封头 {id}：EHS DN{di:.0} × δ{t:.0}"));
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
        &format!("HEAD_EHS_DN{di:.0}"),
        &format!("{side_cn}半球形封头_DN{di:.0}"),
    )?;
    let sk = format!("草图_封头_{_comp_id}");

    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    // 端面环 → 外直边 → 外半球弧 → 球顶 → 内半球弧 → 内直边 → 闭合
    if h2 > 1e-6 {
        cmd(
            "sketch.line",
            json!({ "points": [[px(0.0), a], [px(0.0), ao], [px(h2), ao]] }),
        )?;
    } else {
        cmd(
            "sketch.line",
            json!({ "points": [[px(0.0), a], [px(0.0), ao]] }),
        )?;
    }
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2), ao],
            [px(h2 + KAPPA * ao), ao],
            [px(h2 + ao), KAPPA * ao],
            [px(h2 + ao), 0.0]
        ]}),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2 + ao), 0.0], [px(h2 + a), 0.0]] }),
    )?;
    cmd(
        "sketch.spline.control_point",
        json!({ "points": [
            [px(h2 + a), 0.0],
            [px(h2 + a), KAPPA * a],
            [px(h2 + KAPPA * a), a],
            [px(h2), a]
        ]}),
    )?;
    if h2 > 1e-6 {
        cmd(
            "sketch.line",
            json!({ "points": [[px(h2), a], [px(0.0), a]] }),
        )?;
    }
    cmd(
        "solid.revolve",
        json!({ "axis": "X", "angle": "360 deg", "profiles": "all", "body_name": body }),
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
    params.insert("head_type".into(), json!("EHS"));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(input.diameter_mm));
    params.insert("nominal_thickness_mm".into(), json!(t));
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
            kind: "spherical_head".into(),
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
        "kind": "spherical_head",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "total_depth_mm": h_total,
        "data_revision": revision,
    }))
}

