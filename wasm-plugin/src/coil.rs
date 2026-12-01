//! 加热/伴热盘管 —— `insert-coil`（调用宿主 `solid.coil` 生成螺旋内盘管或外盘管）。
//!
//! 覆盖赛鼎容器包 4 中带蒸汽伴热内盘管/外半管盘管的粗酚槽、氨水罐、沉降槽等设备。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::create_component;
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct CoilInput {
    parent_id: String,
    #[serde(default)]
    placement: Option<String>,
    #[serde(default)]
    coil_diameter_mm: Option<f64>,
    #[serde(default)]
    tube_od_mm: Option<f64>,
    #[serde(default)]
    turns: Option<f64>,
    #[serde(default)]
    pitch_mm: Option<f64>,
    #[serde(default)]
    axial_start_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: CoilInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let placement = input
        .placement
        .as_deref()
        .unwrap_or("internal")
        .to_ascii_lowercase();
    if placement != "internal" && placement != "external" {
        return Err(invalid(
            "placement",
            "盘管位置只能是 internal（内盘管）或 external（外伴热盘管）",
        ));
    }
    let tube_od = input.tube_od_mm.unwrap_or(57.0);
    if !(14.0..=168.3).contains(&tube_od) {
        return Err(invalid("tube_od_mm", "盘管管径需在 14 ~ 168.3 mm 之间"));
    }
    let turns = input.turns.unwrap_or(8.0);
    if !(1.0..=100.0).contains(&turns) {
        return Err(invalid("turns", "盘管圈数需在 1 ~ 100 圈之间"));
    }
    let pitch = input.pitch_mm.unwrap_or((tube_od * 2.5).max(120.0));
    if pitch <= tube_od + 5.0 {
        return Err(invalid("pitch_mm", "盘管螺距必须大于管外径 + 5 mm"));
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
            return Err(invalid("parent_id", "盘管当前只支持挂在筒节（shell）上"));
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

    let coil_dia = input.coil_diameter_mm.unwrap_or_else(|| {
        if placement == "external" {
            di + 2.0 * t_shell + tube_od
        } else {
            (di - 240.0).max(di * 0.72)
        }
    });
    if !(150.0..=6000.0).contains(&coil_dia) {
        return Err(invalid("coil_diameter_mm", "盘管中心圆直径需在 150 ~ 6000 mm 之间"));
    }
    let coil_len = turns * pitch;
    let x_offset = input
        .axial_start_mm
        .unwrap_or_else(|| ((slot.length_mm - coil_len) * 0.5).max(100.0));
    let x_abs = slot.start_mm + x_offset;

    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;

    let id = doc.next_id("coil");
    control::progress(
        0.25,
        &format!("创建{}盘管 {id}：Ø{coil_dia:.0} × {turns:.0}圈", if placement == "external" { "外" } else { "内" }),
    );
    let (_comp_id, comp_name, body) = create_component(&format!("COIL_{placement}_DN{coil_dia:.0}"))?;
    let preview = store::is_preview();

    cmd(
        "solid.coil",
        json!({
            "base": [x_abs, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "diameter": coil_dia,
            "revolutions": turns,
            "pitch": pitch,
            "section": "circular",
            "section_size": tube_od,
            "operation": "new",
            "body_name": body,
        }),
    )?;

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("placement".into(), json!(placement));
    params.insert("coil_diameter_mm".into(), json!(coil_dia));
    params.insert("tube_od_mm".into(), json!(tube_od));
    params.insert("turns".into(), json!(turns));
    params.insert("pitch_mm".into(), json!(pitch));
    params.insert("axial_pos_mm".into(), json!(x_offset));
    params.insert("axial_ref".into(), json!("left_tl"));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "heating_coil".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "heating_coil",
        "placement": placement,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "coil_diameter_mm": coil_dia,
        "turns": turns,
        "x_mm": x_abs,
        "data_revision": revision,
    }))
}
