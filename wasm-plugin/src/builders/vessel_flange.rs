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
use crate::core::cad_ops::{create_component, cut_bolt_circle_pattern};
use crate::parent_resolve::{resolve_axial_x, resolve_parent};
use crate::schema::Attachment;
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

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
    crate::standards::spec::validate_vessel_flange_pn(&std_name, pn_mpa)?;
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
        // 颈部：NB/T 47023 按 δ1/δ2 锥颈 + 直段建实体；47022 短颈保持圆柱过渡。
        let neck_total = (dims.total_height_mm - dims.thickness_mm).max(0.0);
        if neck_total > 1.0 {
            let neck_body = format!("{body}_neck");
            if dims.neck_height_mm > 1.0 {
                // 长颈对焊：锥颈大端 δ2 贴法兰环，小端 δ1 对接筒体，锥颈高 h。
                let cone_h = dims.neck_height_mm.min(neck_total);
                let straight_h = (neck_total - cone_h).max(0.0);
                let tip_r = dn / 2.0 + dims.neck_tip_thk_mm;
                let root_r = dn / 2.0 + dims.neck_root_thk_mm;
                let cone_base_x = if sign < 0.0 { x_abs } else { x_abs - cone_h };
                let (cone_r, cone_top_r) = if sign < 0.0 {
                    (root_r, tip_r)
                } else {
                    (tip_r, root_r)
                };
                cmd(
                    "solid.cone",
                    json!({
                        "radius": cone_r,
                        "top_radius": cone_top_r,
                        "height": cone_h,
                        "base": [cone_base_x, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": neck_body,
                    }),
                )?;
                if straight_h > 1.0 {
                    let tip_body = format!("{body}_neck_tip");
                    let tip_base_x = if sign < 0.0 {
                        x_abs + cone_h
                    } else {
                        x_abs - neck_total
                    };
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": tip_r,
                            "height": straight_h,
                            "base": [tip_base_x, 0.0, 0.0],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": tip_body,
                        }),
                    )?;
                    cmd(
                        "solid.combine",
                        json!({
                            "target": neck_body,
                            "tools": [tip_body],
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    )?;
                }
                let bore_x = if sign < 0.0 {
                    x_abs - 10.0
                } else {
                    x_abs - neck_total - 10.0
                };
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dn / 2.0,
                        "height": neck_total + 20.0,
                        "base": [bore_x, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [neck_body],
                    }),
                )?;
            } else {
                // 47022 短颈：标准总高 H 减去法兰环厚 δ 即为短节长度。
                let max_neck_r =
                    (dims.bolt_circle_mm / 2.0 - dims.bolt_hole_mm / 2.0 - 4.0).max(dn / 2.0 + 6.0);
                let neck_r = (dn / 2.0 + 36.0).min(max_neck_r);
                let x_neck = if sign < 0.0 {
                    x_abs - 1.0
                } else {
                    x_abs - neck_total
                };
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": neck_r,
                        "height": neck_total + 1.0,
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
                        "height": neck_total + 20.0,
                        "base": [x_neck - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [neck_body],
                    }),
                )?;
            }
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

        // 标准均布螺栓孔（圆形阵列：固定 2 次宿主调用）+ NB/T 47027-2012 双头螺柱与螺母（1 颗种子 + 圆形阵列，4 次调用）
        if with_bolt_holes && dims.bolt_count > 0 {
            cut_bolt_circle_pattern(
                &body,
                &body,
                [x_ring, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                dims.bolt_circle_mm / 2.0,
                dims.bolt_hole_mm / 2.0,
                -12.0,
                dims.thickness_mm + 24.0,
                dims.bolt_count,
                true,
            )?;
            let std_stud = catalog::nbt47027_stud(pn_mpa, dn);
            let r_bc = dims.bolt_circle_mm * 0.5;
            let bolt_r = std_stud
                .map(|s| s.bolt_dia_mm * 0.5)
                .unwrap_or(((dims.bolt_hole_mm - 2.0).max(10.0)) * 0.5);
            let nut_r = bolt_r * 1.65;
            let nut_h = (bolt_r * 1.6).clamp(12.0, 36.0);
            let min_stud_len = dims.thickness_mm + 2.0 * nut_h + 14.0;
            let stud_len = std_stud
                .map(|s| s.length_mm.max(min_stud_len))
                .unwrap_or(min_stud_len);
            let stud_overhang = (stud_len - dims.thickness_mm) * 0.5;
            let th0 = std::f64::consts::PI / (dims.bolt_count as f64);
            let (by, bz) = (r_bc * th0.cos(), r_bc * th0.sin());
            let st_seed = format!("{body}_vfst0");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": bolt_r,
                    "height": stud_len,
                    "base": [x_ring - stud_overhang, by, bz],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": st_seed,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": nut_r,
                    "height": nut_h,
                    "base": [x_ring - nut_h, by, bz],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "join",
                    "targets": [st_seed],
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": nut_r,
                    "height": nut_h,
                    "base": [x_ring + dims.thickness_mm, by, bz],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "join",
                    "targets": [st_seed],
                }),
            )?;
            let mut st_tools = vec![st_seed.clone()];
            if dims.bolt_count > 1 {
                if let Ok(pat) = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [st_seed],
                        "axis": { "origin": [x_ring, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                        "count": dims.bolt_count,
                        "angle": "360 deg",
                        "body_name_template": format!("{body}_vfst{{i}}"),
                        "body_name_start": 1,
                    }),
                ) {
                    if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(s) = v.as_str() {
                                st_tools.push(s.to_string());
                            }
                        }
                    }
                }
            }
            let _ = cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": st_tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            );
        }

        // 密封面：RF 突面 D2、MFM 榫面 D4、TG 槽面 D2/D3，FF 全平面。
        let outer_face_x = if sign < 0.0 {
            x_ring
        } else {
            x_ring + dims.thickness_mm
        };
        if facing == "RF" || facing == "MFM" {
            let (face_h, face_r) = if facing == "RF" {
                (2.0, dims.seal_od_mm / 2.0)
            } else {
                (4.0, dims.tongue_od_mm / 2.0)
            };
            let face_body = format!("{body}_face");
            let face_base_x = if sign < 0.0 {
                outer_face_x - face_h
            } else {
                outer_face_x - 0.5
            };
            if face_r > dn / 2.0 + 1.0 {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": face_r,
                        "height": face_h + 0.5,
                        "base": [face_base_x, 0.0, 0.0],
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
                        "base": [face_base_x - 6.0, 0.0, 0.0],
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
        } else if facing == "TG" {
            let groove_body = format!("{body}_groove");
            let groove_base_x = if sign < 0.0 {
                outer_face_x - 0.5
            } else {
                outer_face_x - 4.0
            };
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dims.seal_od_mm / 2.0,
                    "height": 4.5,
                    "base": [groove_base_x, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": groove_body,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dims.seal_id_mm / 2.0,
                    "height": 14.0,
                    "base": [groove_base_x - 5.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [groove_body],
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [groove_body],
                    "operation": "cut",
                    "keep_tools": false,
                }),
            )?;
        }

        // NB/T 47024-2012 非金属软垫片实体（3 次宿主调用：外圆新建 + 内孔裁切 + 并入法兰）
        if let Some(gsk) = catalog::nbt47024_gasket(pn_mpa, dn) {
            let gsk_x = if facing == "RF" || facing == "MFM" {
                let face_h = if facing == "RF" { 2.0 } else { 4.0 };
                if sign > 0.0 {
                    outer_face_x + face_h - 0.5
                } else {
                    outer_face_x - face_h - gsk.thickness_mm
                }
            } else if sign > 0.0 {
                outer_face_x - 0.5
            } else {
                outer_face_x - gsk.thickness_mm
            };
            let gsk_b = format!("{body}_gsk");
            if cmd(
                "solid.cylinder",
                json!({
                    "radius": gsk.outer_d_mm * 0.5,
                    "height": gsk.thickness_mm + 0.5,
                    "base": [gsk_x, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": gsk_b,
                }),
            )
            .is_ok()
            {
                let _ = cmd(
                    "solid.cylinder",
                    json!({
                        "radius": gsk.inner_d_mm * 0.5,
                        "height": gsk.thickness_mm + 4.0,
                        "base": [gsk_x - 1.5, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [gsk_b],
                    }),
                );
                let _ = cmd(
                    "solid.combine",
                    json!({
                        "target": body,
                        "tools": [gsk_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                );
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
    if !dims.bolt_spec.is_empty() {
        params.insert("bolt_spec".into(), json!(dims.bolt_spec));
    }
    if let Some(st) = catalog::nbt47027_stud(pn_mpa, dn) {
        params.insert("stud_standard".into(), json!(st.standard));
        params.insert("stud_spec".into(), json!(st.bolt_spec));
        params.insert("stud_length_mm".into(), json!(st.length_mm));
    }
    if let Some(gsk) = catalog::nbt47024_gasket(pn_mpa, dn) {
        params.insert("gasket_standard".into(), json!(gsk.standard));
        params.insert("gasket_od_mm".into(), json!(gsk.outer_d_mm));
        params.insert("gasket_id_mm".into(), json!(gsk.inner_d_mm));
        params.insert("gasket_thk_mm".into(), json!(gsk.thickness_mm));
    }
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
