//! 容器设备大法兰（NB/T 47021~47023-2012）—— `insert-vessel-flange`。
//!
//! 支持：
//! - `NB/T 47021-2012` 甲型平焊容器法兰（PN0.25 / 0.6 / 1.0 / 1.6，DN300~2000）
//! - `NB/T 47022-2012` 乙型平焊容器法兰（PN0.6 / 1.0 / 1.6 / 2.5，DN300~3000，含短筒节总高）
//! - `NB/T 47023-2012` 长颈对焊容器法兰（PN0.6 / 1.0 / 1.6 / 2.5 / 4.0 / 6.4，DN300~3000）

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
    facing: Option<String>,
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
    if !(0.25..=6.4).contains(&pn_mpa) {
        return Err(invalid("pressure_mpa", "设备法兰公称压力需在 0.25 ~ 6.4 MPa 之间"));
    }
    let facing = input.facing.as_deref().unwrap_or("RF").to_ascii_uppercase();
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("+X")
        .to_ascii_uppercase();
    let sign = if dir == "-X" { -1.0 } else { 1.0 };

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell"],
        "容器设备法兰当前只支持挂在筒节（shell）上",
    )?;
    let di = parent.di_mm;
    let parent_grade = parent.material;

    let dn = input.dn.unwrap_or(di);
    let dims = catalog::vessel_flange_dims(&std_name, pn_mpa, dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("{std_name} 在 PN{pn_mpa:.1} MPa 下未覆盖 DN{dn:.0}，请核对标准型号或压力等级"),
        )
    })?;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("right_tl").to_string();
    let axial_pos = input.axial_pos_mm.unwrap_or(0.0);
    let x_abs = resolve_axial_x(&parent.slot, &axial_ref, axial_pos, "父筒节")?;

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
        // 长颈/乙型平焊法兰颈部过渡段（-X 时法兰环位于 [x_abs - thk, x_abs]，颈部紧贴 x_abs 往 +X 延伸）
        let neck_h = (dims.total_height_mm - dims.thickness_mm).max(0.0);
        if neck_h > 1.0 {
            let neck_body = format!("{body}_neck");
            let x_neck = if sign < 0.0 {
                x_abs - 1.0
            } else {
                x_abs - neck_h
            };
            let max_neck_r = (dims.bolt_circle_mm / 2.0 - dims.bolt_hole_mm / 2.0 - 4.0)
                .max(dn / 2.0 + 6.0);
            let neck_r = (dn / 2.0 + 36.0).min(max_neck_r);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": neck_r,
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

        // 容器法兰密封面台阶（RF 突面 2 mm / MFM 凹凸面 4 mm / TG 榫槽面 4 mm；FF 全平面无台阶）
        if facing != "FF" {
            let face_h = if facing == "RF" { 2.0 } else { 4.0 };
            let gsk_od = crate::flange_ext_data::nbt47024_gasket(pn_mpa, dn)
                .map(|g| g.outer_d_mm + 6.0)
                .unwrap_or((dims.bolt_circle_mm - dims.bolt_hole_mm - 10.0).max(dn + 40.0));
            let face_r = (gsk_od * 0.5).min(dims.bolt_circle_mm * 0.5 - dims.bolt_hole_mm * 0.5 - 2.0);
            if face_r > dn * 0.5 + 8.0 {
                let face_body = format!("{body}_face");
                let x_face = if sign < 0.0 {
                    x_ring - face_h
                } else {
                    x_ring + dims.thickness_mm - 0.5
                };
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": face_r,
                        "height": face_h + 0.5,
                        "base": [x_face, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": face_body,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dn / 2.0,
                        "height": face_h + 12.0,
                        "base": [x_face - 6.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [face_body],
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": body,
                        "tools": [face_body],
                        "operation": "join",
                        "keep_tools": false,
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
    params.insert("facing".into(), json!(facing));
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
