//! 筒节建造器（`insert-shell`）。

use crate::catalog;
use crate::core::cad_ops::{add_param, create_component, main_insertion_point};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::{MainComponent, Weld};
use crate::store::{self, cmd};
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
