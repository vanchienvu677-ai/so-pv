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
use crate::core::cad_ops::{
    add_stud_hex_nuts_ring, annular_ring_op, append_sub_bodies, create_component,
    cut_bolt_circle_pattern, hex_nut_dims_mm, washer_dims_mm,
};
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

    let mut fastener_bodies: Vec<String> = Vec::new();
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
            let std_gsk = catalog::nbt47024_gasket_for_std(&std_name, pn_mpa, dn);
            let std_stud = catalog::nbt47027_stud_for_flange(
                pn_mpa,
                dn,
                dims.bolt_spec,
                dims.bolt_count,
                dims.thickness_mm,
                std_gsk.map(|g| g.thickness_mm).unwrap_or(3.0),
            );
            let r_bc = dims.bolt_circle_mm * 0.5;
            let bolt_dia = std_stud
                .map(|s| s.bolt_dia_mm)
                .unwrap_or(((dims.bolt_hole_mm - 2.0).max(10.0)).round());
            let (_, nut_h) = hex_nut_dims_mm(bolt_dia);
            let (_, washer_t) = washer_dims_mm(bolt_dia);
            let min_stud_len = dims.thickness_mm + 2.0 * (washer_t + nut_h) + 14.0;
            let stud_len = std_stud
                .map(|s| s.length_mm.max(min_stud_len))
                .unwrap_or(min_stud_len);
            let stud_overhang = (stud_len - dims.thickness_mm) * 0.5;
            fastener_bodies = add_stud_hex_nuts_ring(
                &body,
                "vfst",
                [x_ring, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                r_bc,
                bolt_dia,
                -stud_overhang,
                stud_len,
                &[-washer_t - nut_h, dims.thickness_mm + washer_t],
                &[-washer_t, dims.thickness_mm],
                dims.bolt_count,
                true,
            )?;
        }

        // 密封面：RF 突面 D2、M 凸面 D4、FM 凹面 D2/D4、T 环形榫(D3+2~D4)、G/TG 环形槽(D3~D2)、FF 全平面。
        let face_axis = [sign, 0.0, 0.0];
        let outer_face_x = if sign < 0.0 {
            x_ring
        } else {
            x_ring + dims.thickness_mm
        };
        let face_pt = |off: f64| [outer_face_x + sign * off, 0.0, 0.0];
        let r_bore = dn * 0.5;
        let gsk_offset = match facing.as_str() {
            "RF" => {
                if dims.seal_od_mm * 0.5 > r_bore + 1.0 {
                    annular_ring_op(
                        &body,
                        "vf_rf",
                        face_pt(-0.5),
                        face_axis,
                        r_bore,
                        dims.seal_od_mm * 0.5,
                        2.5,
                        "join",
                    )?;
                }
                2.0
            }
            "M" | "MFM" => {
                if dims.tongue_od_mm * 0.5 > r_bore + 1.0 {
                    annular_ring_op(
                        &body,
                        "vf_m",
                        face_pt(-0.5),
                        face_axis,
                        r_bore,
                        dims.tongue_od_mm * 0.5,
                        4.5,
                        "join",
                    )?;
                }
                4.0
            }
            "FM" => {
                // 凹面：外挡环 (D4+1 ~ D2) 高 4.0 mm 形成标准凹腔配合
                let fm_in = ((dims.tongue_od_mm + 1.0) * 0.5).max(r_bore + 4.0);
                let fm_out = dims.seal_od_mm * 0.5;
                if fm_out > fm_in + 1.0 {
                    annular_ring_op(
                        &body,
                        "vf_fm",
                        face_pt(-0.5),
                        face_axis,
                        fm_in,
                        fm_out,
                        4.5,
                        "join",
                    )?;
                }
                0.0
            }
            "T" => {
                // 榫面：环形凸榫（内径 D3 + 2，外径 D4，高 4.5 mm）
                let t_in = ((dims.seal_id_mm + 2.0) * 0.5).max(r_bore + 2.0);
                let t_out = dims.tongue_od_mm * 0.5;
                if t_out > t_in + 1.0 {
                    annular_ring_op(
                        &body,
                        "vf_t",
                        face_pt(-0.5),
                        face_axis,
                        t_in,
                        t_out,
                        5.0,
                        "join",
                    )?;
                }
                4.5
            }
            "TG" | "G" => {
                // 槽面：在端面切出环形凹槽（内径 D3，外径 D2，深 4.0 mm）
                annular_ring_op(
                    &body,
                    "vf_tg",
                    face_pt(-4.0),
                    face_axis,
                    dims.seal_id_mm * 0.5,
                    dims.seal_od_mm * 0.5,
                    4.5,
                    "cut",
                )?;
                -4.0
            }
            _ => 0.0,
        };

        // NB/T 47024-2012 / 47025-2012 垫片实体（按对应法兰标准取精确内外径）
        if let Some(gsk) = catalog::nbt47024_gasket_for_std(&std_name, pn_mpa, dn) {
            let gsk_base = face_pt(gsk_offset - 0.5);
            let _ = annular_ring_op(
                &body,
                "vfgsk",
                gsk_base,
                face_axis,
                gsk.inner_d_mm * 0.5,
                gsk.outer_d_mm * 0.5,
                gsk.thickness_mm + 0.5,
                "join",
            );
        }

        let mut all_bodies = vec![body.clone()];
        all_bodies.extend(fastener_bodies.iter().cloned());
        cmd(
            "material.assign",
            json!({ "bodies": all_bodies, "material": host_material }),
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
    let bolt_count_note = if std_name.to_ascii_uppercase().contains("47023")
        && (pn_mpa - 2.5).abs() < 0.06
        && (dn - 2200.0).abs() < 0.5
    {
        Some(catalog::BOLT_COUNT_NOTE_47023_PN25_DN2200)
    } else {
        None
    };
    if let Some(note) = bolt_count_note {
        params.insert("bolt_count_note".into(), json!(note));
    }
    if !dims.bolt_spec.is_empty() {
        params.insert("bolt_spec".into(), json!(dims.bolt_spec));
    }
    let gsk_opt = catalog::nbt47024_gasket_for_std(&std_name, pn_mpa, dn);
    if let Some(st) = catalog::nbt47027_stud_for_flange(
        pn_mpa,
        dn,
        dims.bolt_spec,
        dims.bolt_count,
        dims.thickness_mm,
        gsk_opt.map(|g| g.thickness_mm).unwrap_or(3.0),
    ) {
        params.insert("stud_standard".into(), json!(st.standard));
        params.insert("stud_spec".into(), json!(st.bolt_spec));
        params.insert("stud_length_mm".into(), json!(st.length_mm));
    }
    if let Some(gsk) = gsk_opt {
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
    append_sub_bodies(&mut params, fastener_bodies);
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
    let mut out = json!({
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
    });
    if let Some(note) = bolt_count_note {
        out["bolt_count_note"] = json!(note);
    }
    Ok(out)
}
