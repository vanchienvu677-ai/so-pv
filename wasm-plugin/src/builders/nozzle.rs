//! 管口与标准管法兰建造器（`insert-nozzle`）。
//!
//! 支持 DN15~800、筒节径向或封头轴向/偏心、HG/T 20592-2009 与 HG/T 20615-2009 法兰、
//! RF/FF/M/FM/T/TG/RJ 密封面（含 HG/T 20612-2009 环槽）、盲板、紧固件与可选壳体布尔开孔。

use crate::catalog;
use crate::core::cad_ops::{
    add_radial_gusset_ring, add_stud_hex_nuts_ring, annular_ring_op, append_sub_bodies,
    apply_pipe_flange_facing, clear_radius_inside_bolt_circle, create_component,
    cut_bolt_circle_pattern, hex_nut_dims_mm, washer_dims_mm,
};
use crate::core::pipeline::radial_dir;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
use crate::schema::Weld;
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct NozzleInput {
    parent_id: String,
    dn: f64,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    angle_deg: f64,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    radial_offset_mm: Option<f64>,
    #[serde(default)]
    pipe_series: Option<String>,
    #[serde(default)]
    pipe_od_mm: Option<f64>,
    #[serde(default)]
    pipe_thickness_mm: Option<f64>,
    #[serde(default)]
    projection_from: Option<String>,
    #[serde(default)]
    projection_mm: Option<f64>,
    #[serde(default)]
    inner_protrusion_mm: Option<f64>,
    #[serde(default)]
    flange_standard: Option<String>,
    #[serde(default)]
    pressure_rating: Option<String>,
    #[serde(default)]
    flange_type: Option<String>,
    #[serde(default)]
    facing: Option<String>,
    #[serde(default)]
    with_flange: Option<bool>,
    #[serde(default)]
    with_blind: Option<bool>,
    #[serde(default)]
    with_gusset: Option<bool>,
    #[serde(default)]
    with_bolt_holes: Option<bool>,
    #[serde(default)]
    forged_neck: Option<bool>,
    #[serde(default)]
    cut_opening: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 管口贴合标记的几何位置：父件外表面点、接管起点、总长。
/// 返回 (surface, start, length)；`start` 已含内伸段，`length` = 外伸 + 内伸。
pub fn nozzle_geometry(
    x_abs: f64,
    di: f64,
    t: f64,
    angle_deg: f64,
    inner: f64,
    projection: f64,
) -> ([f64; 3], [f64; 3], f64) {
    let r_out = di / 2.0 + t;
    let d = radial_dir(angle_deg);
    let surface = [x_abs, d[1] * r_out, d[2] * r_out];
    let start = [
        surface[0] - d[0] * inner,
        surface[1] - d[1] * inner,
        surface[2] - d[2] * inner,
    ];
    (surface, start, projection + inner)
}

/// 新增一个管口（支持 DN15~800、筒节径向或封头轴向/偏心、欧标 HG/T 20592-2009 与美标 HG/T 20615 法兰、盲板与小管口筋板）。
pub fn insert_nozzle(raw: &Value) -> Result<Value, PluginError> {
    let input: NozzleInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    if !(15.0..=800.0).contains(&input.dn) {
        return Err(invalid("dn", "管口 DN 支持 15 ~ 800"));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .to_ascii_uppercase();
    if series != "A" && series != "B" {
        return Err(invalid(
            "pipe_series",
            "接管系列只能是 A（英制）或 B（公制）",
        ));
    }
    let od = match input.pipe_od_mm {
        Some(v) => v,
        None => catalog::pipe_od(input.dn, &series).ok_or_else(|| {
            invalid(
                "pipe_od_mm",
                format!(
                    "DN{} 不在 {series} 系列标准表中，请显式填写接管外径",
                    input.dn
                ),
            )
        })?,
    };
    let wall = input.pipe_thickness_mm.unwrap_or(6.0);
    if !(1.0..od / 2.0).contains(&wall) {
        return Err(invalid(
            "pipe_thickness_mm",
            "接管壁厚需大于 1 mm 且小于外半径",
        ));
    }
    let projection = input.projection_mm.unwrap_or(200.0);
    if !(50.0..=2000.0).contains(&projection) {
        return Err(invalid("projection_mm", "外伸长度需在 50 ~ 2000 mm 之间"));
    }
    let inner = input.inner_protrusion_mm.unwrap_or(0.0);
    if !(0.0..=500.0).contains(&inner) {
        return Err(invalid(
            "inner_protrusion_mm",
            "内伸长度需在 0 ~ 500 mm 之间",
        ));
    }
    let projection_from = input
        .projection_from
        .as_deref()
        .unwrap_or("shell_od")
        .to_ascii_lowercase();
    if projection_from != "shell_od" && projection_from != "flange_face" {
        return Err(invalid(
            "projection_from",
            "外伸基准只能是 shell_od 或 flange_face",
        ));
    }
    let grade = input.material.as_deref().unwrap_or("S30408");
    let host_material = catalog::host_material(grade)?;

    let flg_std = input
        .flange_standard
        .clone()
        .unwrap_or_else(|| "HG/T 20592-2009".into());
    let rating = input
        .pressure_rating
        .clone()
        .unwrap_or_else(|| "PN16".into());
    let flg_type = input.flange_type.clone().unwrap_or_else(|| "WN".into());
    let facing = input.facing.clone().unwrap_or_else(|| "RF".into());
    let with_flange = input.with_flange.unwrap_or(true);
    let with_blind = input.with_blind.unwrap_or(false) || flg_type.eq_ignore_ascii_case("BL");
    let with_gusset = input.with_gusset.unwrap_or(false);
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let flg_type_u = flg_type.trim().to_ascii_uppercase();
    let is_forged_neck = input.forged_neck.unwrap_or(false)
        || flg_type_u == "FORGED_NECK"
        || flg_type_u == "04-1484"
        || flg_type_u == "LWN";
    let flg_lookup_type = if flg_type_u == "FORGED_NECK" || flg_type_u == "04-1484" {
        "WN"
    } else {
        flg_type.as_str()
    };
    let cut_opening = input.cut_opening.unwrap_or(false);
    if with_flange {
        catalog::validate_pipe_flange_combo(&flg_std, flg_lookup_type, &rating, input.dn)
            .map_err(|msg| invalid("flange_type", msg))?;
    }
    let flg = catalog::flange_dims_by_type(&flg_std, flg_lookup_type, &rating, input.dn, od);

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &[
            "shell",
            "elliptical_head",
            "spherical_head",
            "dished_head",
            "flat_head",
            "cone",
        ],
        "管口支持挂在筒节（shell）、封头（elliptical/spherical/dished/flat）或锥段（cone）上",
    )?;
    let parent_component = parent.component.clone();
    let parent_body = parent.body.clone();
    let di = parent.di_mm;
    let t = parent.thickness_mm;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();

    let (surface, start, length, d, x_abs, axial_pos_stored) =
        if parent.kind == "shell" || parent.kind == "cone" {
            let pos = input.axial_pos_mm.ok_or_else(|| {
                invalid("axial_pos_mm", "筒节/锥段管口必须填写轴向位置 axial_pos_mm")
            })?;
            let x_abs = resolve_axial_x(&parent.slot, &axial_ref, pos, "父件")?;
            let local_di = if parent.kind == "cone" {
                let frac = if parent.direction.eq_ignore_ascii_case("-X") {
                    (parent.slot.end_mm() - x_abs) / parent.slot.length_mm.max(1.0)
                } else {
                    (x_abs - parent.slot.start_mm) / parent.slot.length_mm.max(1.0)
                }
                .clamp(0.0, 1.0);
                parent.cone_large_di_mm + (parent.cone_small_di_mm - parent.cone_large_di_mm) * frac
            } else {
                di
            };
            let (surface, start, length) =
                nozzle_geometry(x_abs, local_di, t, input.angle_deg, inner, projection);
            (
                surface,
                start,
                length,
                radial_dir(input.angle_deg),
                x_abs,
                pos,
            )
        } else {
            if axial_ref != "left_tl" && axial_ref != "right_tl" {
                return Err(invalid("axial_ref", "轴向基准只能是 left_tl 或 right_tl"));
            }
            let offset = input.radial_offset_mm.unwrap_or(0.0);
            let r_max = (di / 2.0 - od / 2.0 - 15.0).max(0.0);
            if offset < 0.0 || offset > r_max {
                return Err(invalid(
                    "radial_offset_mm",
                    format!("封头偏心距需在 0 ~ {r_max:.1} mm 之间"),
                ));
            }
            let sign = if parent.direction.eq_ignore_ascii_case("-X") {
                -1.0
            } else {
                1.0
            };
            let d_rad = radial_dir(input.angle_deg);
            let x_surf = head_outer_surface_x(&parent, offset);
            let surface = [x_surf, d_rad[1] * offset, d_rad[2] * offset];
            let axis = [sign, 0.0, 0.0];
            let start = [surface[0] - axis[0] * inner, surface[1], surface[2]];
            (surface, start, projection + inner, axis, x_surf, 0.0)
        };

    // 提前确定密封面凸台伸出高度，使 projection_from == "flange_face" 精确计入密封面总长
    let face_u = facing.to_ascii_uppercase();
    let face_protrusion =
        if !with_flange || with_blind || face_u == "FF" || face_u == "FM" || face_u == "TG" {
            0.0
        } else if face_u == "RF" {
            flg.rf_height_mm
        } else if face_u == "RJ" {
            catalog::rj_facing_dims(&rating, input.dn)
                .map(|(_, h)| h)
                .unwrap_or(6.35)
        } else if face_u == "M" || face_u == "T" {
            catalog::facing_dims(&rating, input.dn)
                .map(|(_, f2, _)| f2)
                .unwrap_or(0.0)
        } else {
            0.0
        };

    let id = doc.next_id("nozzle");
    let tag = input.tag.clone().unwrap_or_else(|| {
        format!(
            "N{}",
            doc.assembly().map(|a| a.attachments.len() + 1).unwrap_or(1)
        )
    });
    control::progress(
        0.2,
        &format!("创建管口 {tag}：DN{} ∠{:.0}°", input.dn, input.angle_deg),
    );

    let preview = store::is_preview();
    let (_comp_id, comp_name, body) = create_component(&format!("NOZZLE_{tag}_DN{:.0}", input.dn))?;
    let neck_len = if with_flange {
        let deduct = if projection_from == "flange_face" {
            flg.thickness_mm + face_protrusion
        } else {
            flg.thickness_mm
        };
        (length - deduct).max(30.0)
    } else {
        length
    };
    let pt_from_start = |dist: f64| {
        [
            start[0] + d[0] * dist,
            start[1] + d[1] * dist,
            start[2] + d[2] * dist,
        ]
    };

    // 挂在筒节/锥段/封头上时，按曲率矢高自动延入壳体内侧，避免大口径或偏心管口根部悬空脱焊
    let shell_embed = if parent.kind == "flat_head" {
        0.0
    } else {
        let r_out = di / 2.0 + t;
        let r_pipe = od / 2.0;
        let sagitta = if r_out > r_pipe {
            r_out - (r_out * r_out - r_pipe * r_pipe).sqrt()
        } else {
            0.0
        };
        let extra = if parent.kind == "shell" || parent.kind == "cone" {
            sagitta + t
        } else {
            // 封头偏心斜坡处额外预留曲率余量（不超过内径 15% 避免穿透对侧）
            (sagitta + t * 2.0).min(di * 0.15)
        };
        (extra - inner).max(0.0)
    };

    let forged_spec = if is_forged_neck {
        Some(crate::standards::data::vcad_forging_data::lookup_or_derive(input.dn, od, wall, neck_len))
    } else {
        None
    };
    if let Some(fs) = forged_spec {
        // ASME B16.5 LWN / HG/T 20615-2009 (锻件材料 NB/T 47008-2017) 整体补强锻件接管：大端补强圆柱 + 45° 锥过渡段 + 小端对接段
        let r_big = fs.large_end_od_mm * 0.5;
        let r_sml = fs.small_end_od_mm * 0.5;
        let h_sml = fs.small_end_height_mm.min(neck_len * 0.3);
        let taper_rad = fs.taper_angle_deg.clamp(15.0, 75.0).to_radians();
        let h_cone = ((r_big - r_sml).max(4.0) / taper_rad.tan()).min((neck_len - h_sml) * 0.45);
        let h_big = (neck_len - h_sml - h_cone).max(20.0);
        let big_h = if preview {
            neck_len + shell_embed + if with_flange { 1.0 } else { 0.0 }
        } else {
            h_big + shell_embed + 1.0
        };
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_big,
                "height": big_h,
                "base": pt_from_start(-shell_embed),
                "axis": d,
                "operation": "new",
                "body_name": body,
            }),
        )?;
        if !preview {
            cmd(
                "solid.cone",
                json!({
                    "radius": r_big,
                    "top_radius": r_sml,
                    "height": h_cone + 1.0,
                    "base": pt_from_start(h_big),
                    "axis": d,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_sml,
                    "height": h_sml + if with_flange { 1.0 } else { 0.0 },
                    "base": pt_from_start(h_big + h_cone),
                    "axis": d,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": (fs.inner_diameter_mm * 0.5).max(6.0),
                    "height": neck_len + shell_embed + 20.0,
                    "base": pt_from_start(-shell_embed - 10.0),
                    "axis": d,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }
    } else {
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0,
                "height": neck_len + shell_embed + if with_flange { 1.0 } else { 0.0 },
                "base": pt_from_start(-shell_embed),
                "axis": d,
                "operation": "new",
                "body_name": body,
            }),
        )?;
    }
    let mut fastener_bodies: Vec<String> = Vec::new();
    if preview && with_flange {
        // 实时预览轻量包络：补 1 步法兰盘外径圆盘，300 ms 内直观核对管口方位、外伸与法兰干涉包络
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg.od_mm / 2.0,
                "height": flg.thickness_mm,
                "base": pt_from_start(neck_len),
                "axis": d,
                "operation": "join",
                "targets": [body],
            }),
        )?;
    }
    if !preview {
        if forged_spec.is_none() {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": od / 2.0 - wall,
                    "height": neck_len + shell_embed + 20.0,
                    "base": pt_from_start(-shell_embed - 10.0),
                    "axis": d,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }

        let ref_v = if d[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_raw = [
            d[1] * ref_v[2] - d[2] * ref_v[1],
            d[2] * ref_v[0] - d[0] * ref_v[2],
            d[0] * ref_v[1] - d[1] * ref_v[0],
        ];
        let u_len = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2])
            .sqrt()
            .max(1e-9);
        let u = [u_raw[0] / u_len, u_raw[1] / u_len, u_raw[2] / u_len];
        let v = [
            d[1] * u[2] - d[2] * u[1],
            d[2] * u[0] - d[0] * u[2],
            d[0] * u[1] - d[1] * u[0],
        ];

        if with_flange {
            // 按法兰型式精确区分颈部几何：WN/LWN 锥颈；SO/SW 直/阶梯颈；PL 无颈
            if flg.hub_height_mm > 1.0
                && !flg_lookup_type.eq_ignore_ascii_case("PL")
                && neck_len > flg.hub_height_mm + 10.0
            {
                let ft_u = flg_lookup_type.to_ascii_uppercase();
                let hub_r = (flg.hub_od_mm * 0.5).max(od * 0.5 + 4.0);
                if ft_u == "SO" || ft_u == "SW" {
                    // 带颈平焊 SO / 承插焊 SW：短直筒/微锥台阶颈
                    let step_h = if ft_u == "SW" {
                        (flg.hub_height_mm * 0.85).max(10.0)
                    } else {
                        flg.hub_height_mm
                    };
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": hub_r,
                            "height": step_h + 1.0,
                            "base": pt_from_start(neck_len - step_h),
                            "axis": d,
                            "operation": "join",
                            "targets": [body],
                        }),
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": od / 2.0 - wall,
                            "height": step_h + 20.0,
                            "base": pt_from_start(neck_len - step_h - 10.0),
                            "axis": d,
                            "operation": "cut",
                            "targets": [body],
                        }),
                    )?;
                } else {
                    // HG/T 20592-2009 / HG/T 20615-2009 WN/LWN/IF 锥颈：接管外径 → 法兰背 hub_od
                    cmd(
                        "solid.cone",
                        json!({
                            "radius": od / 2.0,
                            "top_radius": hub_r,
                            "height": flg.hub_height_mm,
                            "base": pt_from_start(neck_len - flg.hub_height_mm),
                            "axis": d,
                            "operation": "join",
                            "targets": [body],
                        }),
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": od / 2.0 - wall,
                            "height": flg.hub_height_mm + 20.0,
                            "base": pt_from_start(neck_len - flg.hub_height_mm - 10.0),
                            "axis": d,
                            "operation": "cut",
                            "targets": [body],
                        }),
                    )?;
                }
            }

            let flg_body = format!("{body}_法兰");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": flg.od_mm / 2.0,
                    "height": flg.thickness_mm,
                    "base": pt_from_start(neck_len),
                    "axis": d,
                    "operation": "new",
                    "body_name": flg_body,
                }),
            )?;
            // 密封面几何（HG/T 20592-2009 表 3.2.5-1 / HG/T 20612-2009）：统一调用标准端面原语
            let bore_id = (od - 2.0 * wall).max(6.0);
            if !with_blind && face_u != "FF" {
                apply_pipe_flange_facing(
                    &flg_body,
                    &format!("{tag}_法兰"),
                    pt_from_start(neck_len + flg.thickness_mm),
                    d,
                    &facing,
                    &rating,
                    input.dn,
                    flg.rf_od_mm,
                    flg.rf_height_mm,
                    bore_id,
                )?;
            }
            if !flg_type_u.eq_ignore_ascii_case("BL") {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": bore_id * 0.5,
                        "height": flg.thickness_mm + face_protrusion + 20.0,
                        "base": pt_from_start(neck_len - 10.0),
                        "axis": d,
                        "operation": "cut",
                        "targets": [flg_body],
                    }),
                )?;
            }
            if with_bolt_holes && flg.bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &flg_body,
                    &flg_body,
                    start,
                    d,
                    u,
                    v,
                    flg.bolt_circle_mm / 2.0,
                    flg.bolt_hole_mm / 2.0,
                    neck_len - 10.0,
                    flg.thickness_mm + 25.0,
                    flg.bolt_count,
                    true,
                )?;
            }
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [flg_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
        }

        if with_blind {
            // 查 HG/T 20592 / 20615 标准盲板法兰盖（BL）厚度与密封面
            let bl_dims = catalog::flange_dims_by_type(&flg_std, "BL", &rating, input.dn, od);
            let bl_thk = bl_dims.thickness_mm.max(12.0);
            let is_class_rating = flg_std.to_ascii_uppercase().contains("20615")
                || flg_std.to_ascii_uppercase().contains("9124.2")
                || flg_std.to_ascii_uppercase().contains("B16")
                || flg_std.to_ascii_uppercase().contains("ASME")
                || rating.to_ascii_uppercase().contains("CLASS")
                || rating.to_ascii_uppercase().contains("CL");
            // 1) 标准金属缠绕垫片（HG/T 20631-2009 / HG/T 20610-2009）
            let (gsk_r_in, gsk_r_out, gsk_thk) = if is_class_rating {
                catalog::class_gasket_dims(&rating, input.dn)
                    .map(|g| (g.d1_mm * 0.5, g.d4_mm * 0.5, g.wind_thk_mm))
                    .unwrap_or(((od - 2.0 * wall).max(6.0) * 0.5, flg.rf_od_mm * 0.5, 4.5))
            } else {
                catalog::pn_gasket_dims(&rating, input.dn)
                    .map(|g| (g.d1_mm * 0.5, g.d4_mm * 0.5, g.wind_thk_mm))
                    .unwrap_or(((od - 2.0 * wall).max(6.0) * 0.5, flg.rf_od_mm * 0.5, 4.5))
            };
            let bl_rf_h = if face_u == "FF" {
                0.0
            } else {
                bl_dims.rf_height_mm.max(2.0)
            };
            let gsk_z0 = neck_len + flg.thickness_mm;
            let bl_z0 = gsk_z0 + gsk_thk + bl_rf_h;
            annular_ring_op(
                &body,
                "垫片",
                pt_from_start(gsk_z0 - 0.2),
                d,
                gsk_r_in,
                gsk_r_out.max(gsk_r_in + 4.0),
                gsk_thk + 0.4,
                "join",
            )?;
            // 2) 盲板法兰盖（含贴合密封突面 + 标准盲板本体）
            let bl_body = format!("{body}_盲板");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": bl_dims.od_mm * 0.5,
                    "height": bl_thk,
                    "base": pt_from_start(bl_z0),
                    "axis": d,
                    "operation": "new",
                    "body_name": bl_body,
                }),
            )?;
            if bl_rf_h > 0.5 {
                let d_neg = [-d[0], -d[1], -d[2]];
                annular_ring_op(
                    &bl_body,
                    "盲板突面",
                    pt_from_start(bl_z0 + 0.2),
                    d_neg,
                    0.0,
                    bl_dims.rf_od_mm * 0.5,
                    bl_rf_h + 0.2,
                    "join",
                )?;
            }
            if with_bolt_holes && flg.bolt_count > 0 {
                cut_bolt_circle_pattern(
                    &bl_body,
                    &bl_body,
                    start,
                    d,
                    u,
                    v,
                    flg.bolt_circle_mm / 2.0,
                    flg.bolt_hole_mm / 2.0,
                    bl_z0 - 10.0,
                    bl_thk + 20.0,
                    flg.bolt_count,
                    true,
                )?;
            }
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [bl_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
            // 3) HG/T 20613-2009 / HG/T 20634-2009 标准全螺纹螺柱 + 平垫圈 + 正六角双螺母阵列
            if with_bolt_holes && flg.bolt_count > 0 {
                let r_bc = flg.bolt_circle_mm * 0.5;
                let std_bolt_dia = if is_class_rating {
                    catalog::class_stud_dims(&rating, input.dn).map(|s| {
                        let sl = if face_u == "RJ" { s.rj_len_mm } else { s.rf_len_mm };
                        (s.bolt_dia_mm, sl)
                    })
                } else {
                    catalog::pn_stud_dims(&rating, input.dn)
                        .map(|s| (s.bolt_dia_mm, s.stud_len_mm))
                };
                let bolt_dia = std_bolt_dia
                    .map(|(bd, _)| bd)
                    .unwrap_or(((flg.bolt_hole_mm - 2.0).max(8.0)).round());
                let (_, nut_h) = hex_nut_dims_mm(bolt_dia);
                let (_, washer_t) = washer_dims_mm(bolt_dia);
                let min_stud_len =
                    (bl_z0 + bl_thk - neck_len) + 2.0 * (washer_t + nut_h) + 12.0;
                let stud_len = std_bolt_dia
                    .map(|(_, l)| l.max(min_stud_len))
                    .unwrap_or(min_stud_len);
                let stud_z0 = neck_len - (stud_len - (bl_z0 + bl_thk - neck_len)) * 0.5;
                fastener_bodies = add_stud_hex_nuts_ring(
                    &body,
                    "盲板",
                    start,
                    d,
                    u,
                    v,
                    r_bc,
                    bolt_dia,
                    stud_z0,
                    stud_len,
                    &[neck_len - washer_t - nut_h, bl_z0 + bl_thk + washer_t],
                    &[neck_len - washer_t, bl_z0 + bl_thk],
                    flg.bolt_count,
                    true,
                )?;
            }
        }

        if with_gusset {
            // 4 块径向均布直角三角形焊接加强筋板（扣除六角螺母外接圆与 12 mm 扳手操作净距，绝不碰螺母）
            let gus_h = (projection * 0.45).clamp(45.0, 120.0);
            let max_r_span = if with_flange {
                let est_bolt_dia = (flg.bolt_hole_mm - 2.0).max(10.0);
                (clear_radius_inside_bolt_circle(flg.bolt_circle_mm, est_bolt_dia, 12.0) - od * 0.5)
                    .max(16.0)
            } else {
                projection * 0.28
            };
            let gus_r_span = max_r_span.clamp(16.0, 75.0);
            let gus_t = wall.clamp(6.0, 14.0);
            add_radial_gusset_ring(
                &body,
                "筋板",
                surface,
                d,
                u,
                v,
                od * 0.5,
                gus_r_span,
                gus_h,
                gus_t,
                4,
            )?;
        }

        let mut all_bodies = vec![body.clone()];
        all_bodies.extend(fastener_bodies.iter().cloned());
        cmd(
            "material.assign",
            json!({ "bodies": all_bodies, "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("tag".into(), json!(tag));
    params.insert("dn".into(), json!(input.dn));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(od));
    params.insert("pipe_thickness_mm".into(), json!(wall));
    if let Some(fs) = forged_spec {
        params.insert(
            "standard".into(),
            json!(crate::standards::data::vcad_forging_data::FORGING_STD_CODE),
        );
        params.insert("forged_neck".into(), json!(true));
        params.insert("forged_large_od_mm".into(), json!(fs.large_end_od_mm));
        params.insert("forged_small_od_mm".into(), json!(fs.small_end_od_mm));
    } else {
        params.insert("standard".into(), json!(flg_std));
        params.insert("forged_neck".into(), json!(false));
    }
    params.insert("flange_standard".into(), json!(flg_std));
    params.insert("pressure_rating".into(), json!(rating));
    params.insert("flange_type".into(), json!(flg_type));
    params.insert("facing".into(), json!(facing));
    // 密封面加工尺寸（表 3.2.5-1）：M/FM/T/TG 有标准 d 与深度；RF/FF 只记录既有推导值
    if matches!(face_u.as_str(), "M" | "FM" | "T" | "TG") {
        if let Some((d_std, _, _)) = catalog::facing_dims(&rating, input.dn) {
            params.insert("facing_d_mm".into(), json!(d_std));
        }
    }
    params.insert("flange_od_mm".into(), json!(flg.od_mm));
    params.insert("flange_thickness_mm".into(), json!(flg.thickness_mm));
    params.insert("flange_rf_od_mm".into(), json!(flg.rf_od_mm));
    params.insert("with_flange".into(), json!(with_flange));
    params.insert("with_blind".into(), json!(with_blind));
    params.insert("with_gusset".into(), json!(with_gusset));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos_stored));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_from".into(), json!(projection_from));
    params.insert("projection_mm".into(), json!(projection));
    params.insert("inner_protrusion_mm".into(), json!(inner));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    append_sub_bodies(&mut params, fastener_bodies);
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    let opening_state = if cut_opening && !preview && parent_body.is_some() {
        "cut"
    } else {
        "not_cut"
    };
    params.insert("bolt_circle_mm".into(), json!(flg.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(flg.bolt_count));
    params.insert("opening".into(), json!(opening_state));
    // Class 系列管口自动附带 HG/T 20634-2009 螺柱规格与 HG/T 20631-2009 缠绕垫片尺寸
    let is_class_flg = flg_std.to_ascii_uppercase().contains("20615")
        || flg_std.to_ascii_uppercase().contains("9124.2")
        || flg_std.to_ascii_uppercase().contains("B16")
        || flg_std.to_ascii_uppercase().contains("ASME")
        || rating.to_ascii_uppercase().contains("CLASS")
        || rating.to_ascii_uppercase().contains("CL");
    if is_class_flg {
        if let Some(stud) = catalog::class_stud_dims(&rating, input.dn) {
            let slen = if facing.eq_ignore_ascii_case("RJ") {
                stud.rj_len_mm
            } else {
                stud.rf_len_mm
            };
            params.insert("stud_standard".into(), json!("HG/T 20634-2009"));
            params.insert(
                "stud_spec".into(),
                json!(format!("M{:.0}×{:.0}", stud.bolt_dia_mm, slen)),
            );
            params.insert("stud_dia_mm".into(), json!(stud.bolt_dia_mm));
            params.insert("stud_len_mm".into(), json!(slen));
        }
        if let Some(gsk) = catalog::class_gasket_dims(&rating, input.dn) {
            params.insert("gasket_standard".into(), json!("HG/T 20631-2009"));
            params.insert("gasket_d1_mm".into(), json!(gsk.d1_mm));
            params.insert("gasket_d3_mm".into(), json!(gsk.d3_mm));
            params.insert("gasket_d4_mm".into(), json!(gsk.d4_mm));
            params.insert("gasket_thk_mm".into(), json!(gsk.wind_thk_mm));
        }
    } else {
        if let Some(stud) = catalog::pn_stud_dims(&rating, input.dn) {
            params.insert("stud_standard".into(), json!("HG/T 20613-2009"));
            params.insert(
                "stud_spec".into(),
                json!(format!("M{:.0}×{:.0}", stud.bolt_dia_mm, stud.stud_len_mm)),
            );
            params.insert("stud_dia_mm".into(), json!(stud.bolt_dia_mm));
            params.insert("stud_len_mm".into(), json!(stud.stud_len_mm));
        }
        if let Some(gsk) = catalog::pn_gasket_dims(&rating, input.dn) {
            params.insert("gasket_standard".into(), json!("HG/T 20610-2009"));
            params.insert("gasket_d1_mm".into(), json!(gsk.d1_mm));
            params.insert("gasket_d3_mm".into(), json!(gsk.d3_mm));
            params.insert("gasket_d4_mm".into(), json!(gsk.d4_mm));
            params.insert("gasket_thk_mm".into(), json!(gsk.wind_thk_mm));
        }
    }

    {
        let assembly = doc.assembly_mut();
        assembly.attachments.push(crate::schema::Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_nozzle");
        doc.assembly_mut().welds.push(Weld {
            id: weld_id,
            kind: "nozzle".into(),
            joint: None,
            component_id: None,
            attachment_id: Some(id.clone()),
            angle_deg: None,
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
    }

    let (mut revision, _) = store::commit_or_preview(&mut doc)?;
    // 壳体布尔开孔放在落盘提交之后，并切回父壳体组件按插入式接管外径开孔，
    // 避免跨组件空切或在乐观锁冲突回滚时留下永久空洞
    if cut_opening && !preview {
        if let Some(ref pbody) = parent_body {
            let cut_r = forged_spec
                .as_ref()
                .map(|fs| fs.large_end_od_mm * 0.5)
                .unwrap_or(od / 2.0);
            let cut_embed = if parent.kind == "flat_head" {
                t
            } else {
                let r_out = di / 2.0 + t;
                let sagitta = if r_out > cut_r {
                    r_out - (r_out * r_out - cut_r * cut_r).sqrt()
                } else {
                    0.0
                };
                if parent.kind == "shell" || parent.kind == "cone" {
                    sagitta + t
                } else {
                    (sagitta + t * 2.0).min(di * 0.2)
                }
            };
            let inward = (cut_embed + 40.0).min(di * 0.45);
            let outward = 60.0;
            let cut_feature = crate::reconcile::cut_parent_opening(
                &parent_component,
                Some(&comp_name),
                json!({
                    "radius": cut_r,
                    "height": inward + outward,
                    "base": [
                        surface[0] - d[0] * inward,
                        surface[1] - d[1] * inward,
                        surface[2] - d[2] * inward,
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [pbody],
                }),
            )?;
            // 记录开孔特征 id，原位编辑时才能准确删除旧孔而不是叠加新孔。
            if let Some(feature) = cut_feature {
                if let Some(att) = doc
                    .assembly_mut()
                    .attachments
                    .iter_mut()
                    .find(|att| att.id == id)
                {
                    att.params.insert("opening_feature".into(), json!(feature));
                    revision = store::save(&mut doc)?;
                }
            }
        }
    }
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "nozzle",
        "id": id,
        "tag": tag,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "angle_deg": input.angle_deg,
        "x_mm": x_abs,
        "flange_od_mm": flg.od_mm,
        "bolt_count": flg.bolt_count,
        "opening": opening_state,
        "note": if opening_state == "cut" { "管口已按标准法兰建模并完成壳体开孔" } else { "管口已按标准法兰建模（未切除壳体开孔）" },
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod nozzle_tests {
    use super::{nozzle_geometry, radial_dir};

    #[test]
    fn top_nozzle_starts_at_shell_od() {
        let (surface, start, len) = nozzle_geometry(1200.0, 2400.0, 14.0, 0.0, 0.0, 200.0);
        assert_eq!(surface, [1200.0, 1214.0, 0.0]);
        assert_eq!(start, surface);
        assert_eq!(len, 200.0);
    }

    #[test]
    fn ninety_degree_nozzle_sits_on_minus_z() {
        let (surface, _, _) = nozzle_geometry(1200.0, 2400.0, 14.0, 90.0, 0.0, 200.0);
        assert!((surface[1]).abs() < 1e-9);
        assert!((surface[2] + 1214.0).abs() < 1e-9);
    }

    #[test]
    fn inner_protrusion_moves_start_inward() {
        let (surface, start, len) = nozzle_geometry(0.0, 2400.0, 14.0, 0.0, 50.0, 200.0);
        assert_eq!(start[1], surface[1] - 50.0);
        assert_eq!(len, 250.0);
    }

    #[test]
    fn zero_degrees_points_up() {
        assert_eq!(radial_dir(0.0), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn ninety_degrees_points_to_minus_z() {
        let d = radial_dir(90.0);
        assert!((d[1]).abs() < 1e-12);
        assert!((d[2] + 1.0).abs() < 1e-12);
    }

    #[test]
    fn one_eighty_points_down() {
        let d = radial_dir(180.0);
        assert!((d[1] + 1.0).abs() < 1e-12);
    }
}
