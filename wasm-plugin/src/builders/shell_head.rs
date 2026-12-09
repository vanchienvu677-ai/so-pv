//! 主壳体建造器：筒节（`insert-shell`）、四类封头（椭圆/球形/平盖/碟形）与串联重排（`pv-sync`）。

use crate::catalog;
use crate::core::cad_ops::{
    add_param, create_component, cut_bolt_circle_pattern, main_insertion_point,
};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct ShellInput {
    #[serde(default)]
    diameter_basis: Option<String>,
    diameter_mm: f64,
    nominal_thickness_mm: f64,
    #[serde(default)]
    negative_tolerance_mm: Option<f64>,
    #[serde(default)]
    corrosion_allowance_mm: Option<f64>,
    length_mm: f64,
    #[serde(default)]
    longitudinal_seam_angle_deg: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}


/// 新增一个筒节，接在现有主构件末尾。
pub fn insert_shell(raw: &Value) -> Result<Value, PluginError> {
    let input: ShellInput = serde_json::from_value(raw.clone())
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
    let d = input.diameter_mm;
    let di = if basis == "OD" { d - 2.0 * t } else { d };
    if !(100.0..=10000.0).contains(&di) {
        return Err(invalid(
            "diameter_mm",
            format!("折算内径 {di:.1} mm 超出 100 ~ 10000 mm"),
        ));
    }
    if !(2.0..=300.0).contains(&t) {
        return Err(invalid("nominal_thickness_mm", "壁厚需在 2 ~ 300 mm 之间"));
    }
    if !(10.0..=50000.0).contains(&input.length_mm) {
        return Err(invalid("length_mm", "筒节长度需在 10 ~ 50000 mm 之间"));
    }
    let seam = input.longitudinal_seam_angle_deg.unwrap_or(0.0);
    if !(0.0..360.0).contains(&seam) {
        return Err(invalid(
            "longitudinal_seam_angle_deg",
            "纵焊缝方位角需在 0° ~ 360° 之间",
        ));
    }
    let grade = input.material.as_deref().unwrap_or("Q345R");
    let host_material = catalog::host_material(grade)?;

    let mut doc = store::open(input.if_revision)?;
    let (start_mm, previous) = main_insertion_point(&doc)?;
    let prev_id = previous.map(|component| component.id.clone());

    let id = doc.next_id("shell");
    control::progress(
        0.15,
        &format!("创建筒节 {id}：DN{di:.0} × {t:.0} × {}", input.length_mm),
    );

    let (comp_id, comp_name, body) = create_component(&format!("SHELL_DN{di:.0}"))?;
    let p_id = format!("PV_S{comp_id}_ID");
    let p_t = format!("PV_S{comp_id}_T");
    let p_l = format!("PV_S{comp_id}_L");
    add_param(&p_id, di)?;
    add_param(&p_t, t)?;
    add_param(&p_l, input.length_mm)?;

    control::progress(0.55, "外筒生成");
    cmd(
        "solid.cylinder",
        json!({
            "radius": format!("{p_id}/2 + {p_t}"),
            "height": p_l,
            "base": [start_mm, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": body,
        }),
    )?;

    control::progress(0.80, "内腔切除");
    cmd(
        "solid.cylinder",
        json!({
            "radius": format!("{p_id}/2"),
            "height": format!("{p_l} + 20 mm"),
            "base": [start_mm - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [body],
        }),
    )?;

    let preview = store::is_preview();
    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!("GB/T 150.3-2024"));
    params.insert("diameter_basis".into(), json!(basis));
    params.insert("diameter_mm".into(), json!(d));
    params.insert("nominal_thickness_mm".into(), json!(t));
    params.insert(
        "negative_tolerance_mm".into(),
        json!(input.negative_tolerance_mm.unwrap_or(0.3)),
    );
    params.insert(
        "corrosion_allowance_mm".into(),
        json!(input.corrosion_allowance_mm.unwrap_or(2.0)),
    );
    params.insert("length_mm".into(), json!(input.length_mm));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("start_x_mm".into(), json!(start_mm));
    params.insert("param_id".into(), json!(p_id));
    params.insert("param_t".into(), json!(p_t));
    params.insert("param_l".into(), json!(p_l));

    let end_mm = start_mm + input.length_mm;
    {
        let assembly = doc.assembly_mut();
        assembly.main_components.push(MainComponent {
            id: id.clone(),
            kind: "shell".into(),
            component: comp_name.clone(),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_long");
        doc.assembly_mut().welds.push(Weld {
            id: weld_id,
            kind: "longitudinal".into(),
            joint: None,
            component_id: Some(id.clone()),
            attachment_id: None,
            angle_deg: Some(seam),
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
        if let Some(prev) = prev_id {
            let girth_id = doc.next_id("w_girth");
            doc.assembly_mut().welds.push(Weld {
                id: girth_id,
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
        "kind": "shell",
        "id": id,
        "component": comp_name,
        "body": body,
        "start_mm": start_mm,
        "end_mm": end_mm,
        "data_revision": revision,
    }))
}

/// 按串联拓扑重排主构件：只做刚体平移，位移量 = 目标起点 − 已记起点，天然幂等。
#[derive(Deserialize, Default)]
struct RevisionInput {
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn sync_layout(raw: &Value) -> Result<Value, PluginError> {
    let input: RevisionInput = if raw.is_null() {
        RevisionInput::default()
    } else {
        serde_json::from_value(raw.clone())
            .map_err(|e| invalid("if_revision", format!("数据修订号格式错误：{e}")))?
    };
    let mut doc = store::open(input.if_revision)?;
    let assembly = doc.assembly().cloned().unwrap_or_default();
    let vertical = assembly.orientation.eq_ignore_ascii_case("vertical");
    let slots = topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
    let origin = assembly.origin_mm;

    // 位移轴向：卧式 X，立式 Z。
    let mut moved: Vec<Value> = Vec::new();
    let move_by =
        |component: &str, body: &str, delta: f64, axis: usize| -> Result<(), PluginError> {
            // 位移特征归目标组件，之后编辑其他构件时不能连带删掉这次位移。
            cmd("component.activate", json!({ "component": component }))?;
            let mut translate = [0.0_f64; 3];
            translate[axis] = delta;
            cmd(
                "solid.move",
                json!({ "bodies": [body], "translate": translate }),
            )?;
            Ok(())
        };

    let total_steps = (slots.len() + assembly.attachments.len()).max(1) as f32;
    for (idx, slot) in slots.iter().enumerate() {
        crate::core::pipeline::check_cancelled()?;
        control::progress((idx as f32) / total_steps, &format!("重排主构件 {}", slot.id));
        let (body, stored) = {
            let c = &assembly.main_components[idx];
            let stored_val = if vertical {
                c.params
                    .get("start_z_mm")
                    .or_else(|| c.params.get("start_x_mm"))
            } else {
                c.params.get("start_x_mm")
            };
            (
                c.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                stored_val.and_then(|v| v.as_f64()).unwrap_or(slot.start_mm),
            )
        };
        let delta = slot.start_mm - stored;
        if delta.abs() < 1e-6 {
            continue;
        }
        let Some(body) = body else {
            return Err(invalid(
                "assembly",
                format!("主构件 {} 没有记录 body，无法重排（请重新插入）", slot.id),
            ));
        };
        let axis = if vertical { 2usize } else { 0usize };
        let component = &assembly.main_components[idx].component;
        move_by(component, &body, delta, axis)?;
        let stored_key = if vertical { "start_z_mm" } else { "start_x_mm" };
        doc.assembly_mut().main_components[idx]
            .params
            .insert(stored_key.into(), json!(slot.start_mm));
        if vertical {
            doc.assembly_mut().main_components[idx]
                .params
                .insert("start_x_mm".into(), json!(slot.start_mm));
        }
        let axis_name = if vertical { "z_mm" } else { "x_mm" };
        moved.push(json!({ "id": slot.id, "d_mm": delta, axis_name: slot.start_mm }));
    }

    // 附属件跟随父件：目标位置由拓扑重新推导，位移 = 目标 − 已记（幂等）。
    // 卧式：axial_ref + axial_pos_mm → abs_x_mm；立式：elevation_datum + elevation_mm（或 axial_ref 兜底）→ abs_z_mm。
    for (idx, att) in assembly.attachments.iter().enumerate() {
        crate::core::pipeline::check_cancelled()?;
        control::progress(
            ((slots.len() + idx) as f32) / total_steps,
            &format!("重排附属件 {}", att.id),
        );
        let Some(target) = topology::attachment_target(&assembly.orientation, att, &slots, &origin)
        else {
            continue;
        };
        let (body, stored) = if vertical {
            (
                att.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                att.params
                    .get("abs_z_mm")
                    .or_else(|| att.params.get("abs_x_mm"))
                    .and_then(|v| v.as_f64()),
            )
        } else {
            (
                att.params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                att.params.get("abs_x_mm").and_then(|v| v.as_f64()),
            )
        };
        let (Some(body), Some(stored)) = (body, stored) else {
            continue;
        };
        let delta = target - stored;
        if delta.abs() < 1e-6 {
            continue;
        }
        let axis = if vertical { 2usize } else { 0usize };
        let component = att.component.as_deref().ok_or_else(|| {
            invalid(
                "assembly",
                format!("附属件 {} 没有记录组件，无法重排", att.id),
            )
        })?;
        move_by(component, &body, delta, axis)?;
        let stored_key = if vertical { "abs_z_mm" } else { "abs_x_mm" };
        doc.assembly_mut().attachments[idx]
            .params
            .insert(stored_key.into(), json!(target));
        if vertical {
            doc.assembly_mut().attachments[idx]
                .params
                .insert("abs_x_mm".into(), json!(target));
        }
        let axis_name = if vertical { "z_mm" } else { "x_mm" };
        moved.push(json!({ "id": att.id, "d_mm": delta, axis_name: target }));
    }

    let revision = if moved.is_empty() {
        doc.data_revision
    } else {
        store::save(&mut doc)?
    };
    // 重排后扫描未纳管构件与受管串联包络的轴向重叠（卧式 X / 立式 Z）：只报告，绝不移动/修改它们。
    let conflicts = crate::adopt::scan_conflicts(&slots, vertical)?;
    Ok(json!({
        "ok": true,
        "moved": moved,
        "conflicts": conflicts,
        "data_revision": revision,
    }))
}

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

/// 三次贝塞尔逼近四分之一圆的控制系数。
const KAPPA: f64 = 0.552_284_749_830_793_4;

fn sgn(v: f64, sign: f64) -> f64 {
    sign * v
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

    let (comp_id, comp_name, body) = create_component(&format!("HEAD_EHA_DN{di:.0}"))?;
    let a = di / 2.0;
    let b = depth;
    let ao = a + t;
    let bo = b + t;
    let sk = format!("Sk_Head_{comp_id}");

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
    let (_comp_id, comp_name, body) = create_component(&format!("HEAD_EHS_DN{di:.0}"))?;
    let sk = format!("Sk_Head_{_comp_id}");

    cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
    // 端面环 → 外直边 → 外半球弧 → 球顶 → 内半球弧 → 内直边 → 闭合
    cmd(
        "sketch.line",
        json!({ "points": [[px(0.0), a], [px(0.0), ao], [px(h2), ao]] }),
    )?;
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
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2), a], [px(0.0), a]] }),
    )?;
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

    let outer_r = if fh_type == "bolted_blind" {
        input
            .flange_od_mm
            .map(|d| d * 0.5)
            .unwrap_or_else(|| shell_outer_r + (di * 0.06).clamp(55.0, 120.0))
    } else {
        shell_outer_r
    };
    let bolt_circle_mm = input
        .bolt_circle_mm
        .unwrap_or_else(|| 2.0 * (shell_outer_r + (outer_r - shell_outer_r) * 0.55));
    let bolt_hole_mm = input
        .bolt_hole_mm
        .unwrap_or_else(|| if di <= 600.0 { 22.0 } else if di <= 1200.0 { 26.0 } else { 33.0 });
    let bolt_count = input.bolt_count.unwrap_or_else(|| {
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
    let (comp_id, comp_name, body) = create_component(&format!("HEAD_FLAT_DN{di:.0}"))?;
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
            // 内侧密封面台阶（RF / MFM / TG）
            let face_h = match facing.as_str() {
                "MFM" | "M" | "FM" => 5.0,
                "TG" | "T" => 6.0,
                "FF" => 0.0,
                _ => 3.0,
            };
            if face_h > 0.5 {
                let face_r = (shell_outer_r + (bolt_circle_mm * 0.5 - shell_outer_r) * 0.45)
                    .min(bolt_circle_mm * 0.5 - bolt_hole_mm);
                let rf_b = format!("{body}_rf");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": face_r.max(di * 0.5 + 15.0),
                        "height": face_h + 1.0,
                        "base": [base + sign * 1.0, 0.0, 0.0],
                        "axis": [-sign, 0.0, 0.0],
                        "operation": "new",
                        "body_name": rf_b,
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": body,
                        "tools": [rf_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
            }
            // 螺栓孔圆周阵列（2 次调用）
            if bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &body,
                    &format!("FH_{comp_id}"),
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
    let (_comp_id, comp_name, body) = create_component(&format!("HEAD_THA_DN{di:.0}"))?;
    let sk = format!("Sk_Dished_{_comp_id}");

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
    cmd(
        "sketch.line",
        json!({ "points": [[px(0.0), di / 2.0], [px(0.0), di / 2.0 + t], [px(h2), di / 2.0 + t]] }),
    )?;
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
    cmd(
        "sketch.line",
        json!({ "points": [[px(h2), di / 2.0], [px(0.0), di / 2.0]] }),
    )?;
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

