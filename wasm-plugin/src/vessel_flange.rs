//! 容器设备大法兰（NB/T 47021~47023-2012）—— `insert-vessel-flange`。
//!
//! 支持：
//! - `NB/T 47021-2012` 甲型平焊容器法兰（PN0.6 / 1.0 / 1.6，DN300~1200）
//! - `NB/T 47022-2012` 乙型平焊容器法兰（PN0.6 / 1.0 / 1.6 / 2.5，DN300~2000）
//! - `NB/T 47023-2012` 长颈对焊容器法兰（PN0.6 / 1.0 / 1.6，DN300~2000）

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
use std::f64::consts::PI;

#[derive(Debug, Deserialize)]
struct VesselFlangeInput {
    parent_id: String,
    #[serde(default)]
    standard: Option<String>,
    #[serde(default)]
    pressure_mpa: Option<f64>,
    #[serde(default)]
    dn: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    with_bolt_holes: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: VesselFlangeInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let std_name = input
        .standard
        .as_deref()
        .unwrap_or("NB/T 47023-2012")
        .to_string();
    let pn_mpa = input.pressure_mpa.unwrap_or(1.6);
    if !(0.25..=4.0).contains(&pn_mpa) {
        return Err(invalid("pressure_mpa", "设备法兰公称压力需在 0.25 ~ 4.0 MPa 之间"));
    }
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    let sign = if dir == "-X" { -1.0 } else { 1.0 };

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, parent_grade) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid("parent_id", "容器设备法兰当前只支持挂在筒节（shell）上"));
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
        let pg = comp
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R")
            .to_string();
        (slot, di, pg)
    };

    let dn = input.dn.unwrap_or(di);
    let dims = catalog::vessel_flange_dims(&std_name, pn_mpa, dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("{std_name} 在 PN{pn_mpa:.1} MPa 下未覆盖 DN{dn:.0}，请核对标准型号或压力等级"),
        )
    })?;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("right_tl").to_string();
    let axial_pos = input.axial_pos_mm.unwrap_or(0.0);
    if axial_pos < 0.0 || axial_pos > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
        ));
    }
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos
    } else {
        slot.start_mm + axial_pos
    };

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(parent_grade);
    let host_material = catalog::host_material(&grade)?;
    let preview = store::is_preview();

    let id = doc.next_id("vflange");
    control::progress(
        0.2,
        &format!("创建容器设备法兰 {id}：{std_name} DN{dn:.0} PN{pn_mpa:.1}"),
    );
    let (_cid, comp_name, body) = create_component(&format!("VFLANGE_DN{dn:.0}"))?;

    // 法兰盘主环（密封面朝外或按 direction）
    let x_ring = if sign < 0.0 {
        x_abs - dims.thickness_mm
    } else {
        x_abs
    };
    cmd(
        "solid.cylinder",
        json!({
            "radius": dims.od_mm / 2.0,
            "height": dims.thickness_mm,
            "base": [x_ring, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": body,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": dn / 2.0,
            "height": dims.thickness_mm + 20.0,
            "base": [x_ring - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [body],
        }),
    )?;

    if !preview {
        // 长颈/乙型平焊法兰颈部过渡段
        let neck_h = (dims.total_height_mm - dims.thickness_mm).max(0.0);
        if neck_h > 1.0 {
            let neck_body = format!("{body}_neck");
            let x_neck = if sign < 0.0 {
                x_abs + dims.thickness_mm - 1.0
            } else {
                x_abs - neck_h
            };
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dn / 2.0 + 36.0,
                    "height": neck_h + 1.0,
                    "base": [x_neck, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": neck_body,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dn / 2.0,
                    "height": neck_h + 20.0,
                    "base": [x_neck - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [neck_body],
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [neck_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
        }

        // 标准均布螺栓孔
        if with_bolt_holes && dims.bolt_count > 0 {
            let r_bc = dims.bolt_circle_mm / 2.0;
            for i in 0..dims.bolt_count {
                let th = 2.0 * PI * (i as f64) / (dims.bolt_count as f64);
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dims.bolt_hole_mm / 2.0,
                        "height": dims.thickness_mm + 24.0,
                        "base": [x_ring - 12.0, r_bc * th.cos(), r_bc * th.sin()],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [body],
                    }),
                )?;
            }
        }

        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("standard".into(), json!(std_name));
    params.insert("pressure_mpa".into(), json!(pn_mpa));
    params.insert("dn".into(), json!(dn));
    params.insert("od_mm".into(), json!(dims.od_mm));
    params.insert("bolt_circle_mm".into(), json!(dims.bolt_circle_mm));
    params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
    params.insert("bolt_count".into(), json!(dims.bolt_count));
    params.insert("thickness_mm".into(), json!(dims.thickness_mm));
    params.insert("total_height_mm".into(), json!(dims.total_height_mm));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "vessel_flange".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "vessel_flange",
        "id": id,
        "standard": std_name,
        "dn": dn,
        "od_mm": dims.od_mm,
        "bolt_count": dims.bolt_count,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_abs,
        "data_revision": revision,
    }))
}
