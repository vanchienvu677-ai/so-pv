//! 标准人孔（HG/T 21518~21524-2014 / NB/T 47021-2012）—— `insert-manhole`。
//!
//! 按标准查表生成：人孔短节 + 专用法兰盘（带标准螺栓孔）+ 人孔盖板 +
//! 可选回转吊柱与铰链横臂 + 可选壳体真实布尔开孔（`cut_opening: true`）。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, cut_bolt_circle_pattern, radial_dir};
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
use crate::schema::{Attachment, Weld};
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct ManholeInput {
    parent_id: String,
    #[serde(default)]
    standard: Option<String>,
    #[serde(default)]
    dn: Option<f64>,
    #[serde(default)]
    pressure_rating: Option<String>,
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
    projection_mm: Option<f64>,
    #[serde(default)]
    neck_thickness_mm: Option<f64>,
    #[serde(default)]
    with_davit: Option<bool>,
    #[serde(default)]
    with_bolt_holes: Option<bool>,
    #[serde(default)]
    cut_opening: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 生成垂直于 axis 的正交基 (u, v)。
fn ortho_basis(axis: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let ref_v = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = [
        axis[1] * ref_v[2] - axis[2] * ref_v[1],
        axis[2] * ref_v[0] - axis[0] * ref_v[2],
        axis[0] * ref_v[1] - axis[1] * ref_v[0],
    ];
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt().max(1e-9);
    let u = [u[0] / ul, u[1] / ul, u[2] / ul];
    let v = [
        axis[1] * u[2] - axis[2] * u[1],
        axis[2] * u[0] - axis[0] * u[2],
        axis[0] * u[1] - axis[1] * u[0],
    ];
    (u, v)
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: ManholeInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let dn = input.dn.unwrap_or(500.0);
    if !(150.0..=800.0).contains(&dn) {
        return Err(invalid(
            "dn",
            "人孔/手孔公称直径 DN 需在 150 ~ 800 mm 之间（手孔 150/200/250，人孔 450/500/600）",
        ));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let std_name = input
        .standard
        .as_deref()
        .unwrap_or("HG/T 21518-2014")
        .to_string();
    let rating = input
        .pressure_rating
        .as_deref()
        .unwrap_or("PN16")
        .to_string();
    // 标准表覆盖范围校验：避免把 PN10 的 21518 或 DN250 的 21518 静默按别的表建模。
    let std_u = std_name.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");
    let (dn_ok, rating_ok) = if std_u.contains("21515") {
        // HG/T 21515-2014 常压人孔：DN400/450/500/600，无压力等级（FF）。
        (matches!(dn.round() as i64, 400 | 450 | 500 | 600), true)
    } else if std_u.contains("21519") || std_u.contains("21522") {
        // 板式平焊吊盖人孔：DN400~600，PN6。
        (
            matches!(dn.round() as i64, 400 | 450 | 500 | 600),
            rat_u == "PN6",
        )
    } else if std_u.contains("21517") || std_u.contains("21520") {
        // 带颈平焊（回转/垂直吊盖）：DN450~600，PN10/16。
        (
            matches!(dn.round() as i64, 450 | 500 | 600),
            matches!(rat_u.as_str(), "PN10" | "PN16"),
        )
    } else if std_u.contains("21524") {
        // 水平吊盖带颈对焊：DN450~600，PN16/25/40。
        (
            matches!(dn.round() as i64, 450 | 500 | 600),
            matches!(rat_u.as_str(), "PN16" | "PN25" | "PN40"),
        )
    } else if std_u.contains("21518") {
        let combo_ok = matches!(
            (dn.round() as i64, rat_u.as_str()),
            (450, "PN16")
                | (500, "PN16")
                | (600, "PN16")
                | (450, "PN25")
                | (500, "PN25")
                | (500, "PN40")
                | (600, "PN40")
        );
        (matches!(dn.round() as i64, 450 | 500 | 600), combo_ok)
    } else if std_u.contains("21521") {
        (
            matches!(dn.round() as i64, 450 | 500 | 600),
            matches!(rat_u.as_str(), "PN16" | "PN25" | "PN40"),
        )
    } else if std_u.contains("21516") {
        (
            matches!(dn.round() as i64, 400 | 450 | 500 | 600),
            rat_u == "PN6",
        )
    } else if std_u.contains("21523") {
        (
            matches!(dn.round() as i64, 450 | 500 | 600),
            matches!(rat_u.as_str(), "PN10" | "PN16"),
        )
    } else if std_u.contains("21529") || std_u.contains("21530") || std_u.contains("21531") {
        (
            crate::parts_ext_data::handhole_combo_ok(&std_name, dn, &rating),
            true,
        )
    } else {
        (true, true)
    };
    if !dn_ok {
        return Err(invalid(
            "dn",
            format!("{std_name} 标准表不覆盖 DN{dn:.0}；请核对标准与公称直径"),
        ));
    }
    if !rating_ok {
        return Err(invalid(
            "pressure_rating",
            format!("{std_name} 标准表不覆盖 {rating}；请核对压力等级"),
        ));
    }
    let mut mdims = catalog::manhole_dims(&std_name, dn, &rating);
    if std_u.contains("21515") {
        mdims.is_davit_hang = false;
    } else if std_u.contains("21519") || std_u.contains("21522") {
        // 板式平焊吊盖：法兰按 21516，吊柱/铰链按吊盖人孔配置。
        mdims.is_davit_hang = true;
        mdims.hinge_span_l_mm = 130.0;
        mdims.hinge_pin_d_mm = 36.0;
        mdims.davit_h3_mm = 210.0;
    } else if std_u.contains("21517") {
        // 回转盖带颈平焊：无吊柱，仅铰链。
        mdims.is_davit_hang = false;
    }
    let od = mdims.pipe_od_mm;
    let std_neck = catalog::manhole_std_neck(&std_name, dn, &rating);
    let wall = input
        .neck_thickness_mm
        .filter(|v| *v > 0.0)
        .unwrap_or_else(|| std_neck.map(|(s, _, _)| s).unwrap_or(10.0));
    if !(4.0..=40.0).contains(&wall) {
        return Err(invalid(
            "neck_thickness_mm",
            "人孔筒节壁厚需在 4 ~ 40 mm 之间",
        ));
    }
    let is_handhole = dn <= 260.0
        || std_name.contains("21529")
        || std_name.contains("21530")
        || std_name.contains("21531");
    let default_h1 = std_neck.map(|(_, h1, _)| h1).unwrap_or_else(|| {
        if is_handhole {
            (mdims.flange_thk_mm + mdims.cover_thk_mm + 120.0).max(180.0)
        } else {
            (mdims.flange_thk_mm + mdims.cover_thk_mm + 160.0).max(250.0)
        }
    });
    let projection = input
        .projection_mm
        .filter(|v| *v > 0.0)
        .unwrap_or(default_h1);
    if !(120.0..=1200.0).contains(&projection) {
        return Err(invalid(
            "projection_mm",
            "人孔高度 H1 需在 120 ~ 1200 mm 之间",
        ));
    }
    let rf_dims = catalog::manhole_rf_dims(&std_name, dn, &rating);
    let hub_dims = catalog::manhole_hub_dims(&std_name, dn, &rating, od);
    let with_davit = !is_handhole
        && if std_u.contains("21515") {
            input.with_davit.unwrap_or(false)
        } else {
            input.with_davit.unwrap_or(true)
        };
    let flange_type = if std_name.contains("21515")
        || std_name.contains("21516")
        || std_name.contains("21519")
        || std_name.contains("21522")
        || std_name.contains("21529")
        || std_name.contains("47021")
    {
        "PL"
    } else if std_name.contains("21517")
        || std_name.contains("21520")
        || std_name.contains("21523")
        || std_name.contains("21530")
    {
        "SO"
    } else {
        "WN"
    };
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let cut_opening = input.cut_opening.unwrap_or(false);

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
        ],
        "人孔支持挂在筒节（shell）或封头（elliptical/spherical/dished/flat）上",
    )?;
    let parent_body = parent.body.clone();
    let di = parent.di_mm;
    let t_parent = parent.thickness_mm;

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| parent.material.clone());
    let host_material = catalog::host_material(&grade)?;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let (base_pt, axis, x_abs, axial_pos_stored) = if parent.kind == "shell" {
        let pos = input.axial_pos_mm.unwrap_or(parent.slot.length_mm / 2.0);
        let x = resolve_axial_x(&parent.slot, &axial_ref, pos, "父筒节")?;
        let d = radial_dir(input.angle_deg);
        let r_out = di / 2.0 + t_parent;
        ([x, d[1] * r_out, d[2] * r_out], d, x, pos)
    } else {
        let offset = input.radial_offset_mm.unwrap_or(0.0);
        let r_max = (di / 2.0 - od / 2.0 - 20.0).max(0.0);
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
        (
            [x_surf, d_rad[1] * offset, d_rad[2] * offset],
            [sign, 0.0, 0.0],
            x_surf,
            0.0,
        )
    };

    let id = doc.next_id("manhole");
    let tag = input.tag.clone().unwrap_or_else(|| {
        let n = doc
            .assembly()
            .map(|a| {
                a.attachments
                    .iter()
                    .filter(|t| t.params.get("is_manhole").and_then(|v| v.as_bool()) == Some(true))
                    .count()
                    + 1
            })
            .unwrap_or(1);
        if is_handhole {
            format!("H{n}")
        } else {
            format!("M{n}")
        }
    });
    control::progress(0.2, &format!("创建人孔 {tag}：{std_name} DN{dn:.0}"));

    let (_comp_id, comp_name, body) = create_component(&format!("MANHOLE_{tag}_DN{dn:.0}"))?;
    let preview = store::is_preview();

    // `projection_mm` 按标准 H1 解释：壳体外表面至法兰密封面的筒节高度。
    let neck_h = projection;
    let pt_along = |dist: f64| {
        [
            base_pt[0] + axis[0] * dist,
            base_pt[1] + axis[1] * dist,
            base_pt[2] + axis[2] * dist,
        ]
    };

    // 1) 人孔短节
    cmd(
        "solid.cylinder",
        json!({
            "radius": od / 2.0,
            "height": neck_h + 2.0,
            "base": base_pt,
            "axis": axis,
            "operation": "new",
            "body_name": body,
        }),
    )?;

    if !preview {
        // 1a) 带颈对焊人孔的标准锥颈（轮毂）：颈根 OD → 法兰背 hub_od
        if let Some((hub_od, hub_len)) = hub_dims {
            if hub_len > 2.0 && hub_od > od + 0.5 {
                cmd(
                    "solid.cone",
                    json!({
                        "radius": od / 2.0,
                        "top_radius": hub_od / 2.0,
                        "height": hub_len,
                        "base": pt_along((neck_h - hub_len + 1.0).max(0.0)),
                        "axis": axis,
                        "operation": "join",
                        "targets": [body],
                    }),
                )?;
            }
        }

        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0 - wall,
                "height": neck_h + 30.0,
                "base": pt_along(-10.0),
                "axis": axis,
                "operation": "cut",
                "targets": [body],
            }),
        )?;

        // 2) 人孔专用法兰盘（含 RF 突面）
        let flg_body = format!("{body}_flg");
        let rf_od = rf_dims.map(|(d, _)| d).unwrap_or(0.0);
        let rf_h = rf_dims.map(|(_, h)| h).unwrap_or(0.0);
        let flange_base_thk = (mdims.flange_thk_mm - rf_h).max(4.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": mdims.flange_od_mm / 2.0,
                "height": flange_base_thk,
                "base": pt_along(neck_h),
                "axis": axis,
                "operation": "new",
                "body_name": flg_body,
            }),
        )?;
        if rf_od > od + 4.0 && rf_h > 0.0 {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": rf_od / 2.0,
                    "height": rf_h + 0.5,
                    "base": pt_along(neck_h + flange_base_thk - 0.5),
                    "axis": axis,
                    "operation": "join",
                    "targets": [flg_body],
                }),
            )?;
        }
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0 - wall,
                "height": mdims.flange_thk_mm + 20.0,
                "base": pt_along(neck_h - 10.0),
                "axis": axis,
                "operation": "cut",
                "targets": [flg_body],
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": [flg_body],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 3) 垫片（件 5，间隙 3.5 mm）+ 人孔盖板（件 6）
        let gasket_h = 3.5;
        let gasket_od = rf_dims
            .map(|(d, _)| (d - 2.0).max(od + 20.0))
            .unwrap_or_else(|| (mdims.bolt_circle_mm - mdims.bolt_hole_mm - 4.0).max(od + 20.0));
        let gasket_body = format!("{body}_gasket");
        cmd(
            "solid.cylinder",
            json!({
                "radius": gasket_od / 2.0,
                "height": gasket_h,
                "base": pt_along(neck_h + mdims.flange_thk_mm),
                "axis": axis,
                "operation": "new",
                "body_name": gasket_body,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0 - wall,
                "height": gasket_h + 10.0,
                "base": pt_along(neck_h + mdims.flange_thk_mm - 5.0),
                "axis": axis,
                "operation": "cut",
                "targets": [gasket_body],
            }),
        )?;

        let cover_z = neck_h + mdims.flange_thk_mm + gasket_h;
        let cover_body = format!("{body}_cover");
        cmd(
            "solid.cylinder",
            json!({
                "radius": mdims.flange_od_mm / 2.0,
                "height": mdims.cover_thk_mm,
                "base": pt_along(cover_z),
                "axis": axis,
                "operation": "new",
                "body_name": cover_body,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": [gasket_body, cover_body],
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;

        // 4) 标准均布螺栓孔 + 全螺纹螺柱/螺母（改用 solid.pattern.circular，单个人孔由 ~81 次宿主调用降至 6 次）
        let (u, v) = ortho_basis(axis);
        if with_bolt_holes && mdims.bolt_count > 0 {
            let r_bc = mdims.bolt_circle_mm / 2.0;
            let hole_h = mdims.flange_thk_mm + gasket_h + mdims.cover_thk_mm + 20.0;
            cut_bolt_circle_pattern(
                &body,
                &body,
                base_pt,
                axis,
                u,
                v,
                r_bc,
                mdims.bolt_hole_mm / 2.0,
                neck_h - 10.0,
                hole_h,
                mdims.bolt_count,
                false,
            )?;

            // 首颗种子紧固件（下螺母 + 上螺母 + 螺柱直接 join 到 body，再一次圆形阵列）
            let stack_h = mdims.flange_thk_mm + gasket_h + mdims.cover_thk_mm;
            let stud_len = mdims.bolt_len_mm.max(stack_h + mdims.bolt_dia_mm * 1.8);
            let stud_start = neck_h - (stud_len - stack_h) * 0.5;
            let nut_h = (mdims.bolt_dia_mm * 0.8).clamp(16.0, 36.0);
            let nut_r = mdims.bolt_dia_mm * 0.85;
            let pt_seed = |dist: f64| {
                [
                    base_pt[0] + axis[0] * dist + r_bc * u[0],
                    base_pt[1] + axis[1] * dist + r_bc * u[1],
                    base_pt[2] + axis[2] * dist + r_bc * u[2],
                ]
            };
            let bn_seed = format!("{body}_bnut0");
            let r_bn = cmd(
                "solid.cylinder",
                json!({
                    "name": bn_seed,
                    "radius": nut_r,
                    "height": nut_h + 0.5,
                    "base": pt_seed(neck_h - nut_h),
                    "axis": axis,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            let tn_seed = format!("{body}_tnut0");
            let r_tn = cmd(
                "solid.cylinder",
                json!({
                    "name": tn_seed,
                    "radius": nut_r,
                    "height": nut_h + 0.5,
                    "base": pt_seed(cover_z + mdims.cover_thk_mm - 0.5),
                    "axis": axis,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            let st_seed = format!("{body}_stud0");
            let r_st = cmd(
                "solid.cylinder",
                json!({
                    "name": st_seed,
                    "radius": mdims.bolt_dia_mm / 2.0,
                    "height": stud_len,
                    "base": pt_seed(stud_start),
                    "axis": axis,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
            if mdims.bolt_count > 1 {
                let pick = |r: &Value, fb: &str| {
                    r.get("feature")
                        .or_else(|| r.get("name"))
                        .and_then(|x| x.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(fb)
                        .to_string()
                };
                cmd(
                    "solid.pattern.circular",
                    json!({
                        "features": [
                            pick(&r_bn, &bn_seed),
                            pick(&r_tn, &tn_seed),
                            pick(&r_st, &st_seed),
                        ],
                        "axis": { "origin": base_pt, "dir": axis },
                        "count": mdims.bolt_count,
                        "angle": "360 deg",
                    }),
                )?;
            }
        }

        // 5) 附属件：吊盖人孔（HG/T 21521/21523 吊柱+套筒+悬臂+吊环）或回转盖人孔（HG/T 21516/21518 把手+轴耳+轴销）
        if with_davit {
            let cover_top = cover_z + mdims.cover_thk_mm;
            let mut anc_tools: Vec<String> = Vec::new();

            if mdims.is_davit_hang {
                // 侧套筒（长度 hinge_span_l_mm = 200/130，位于 +u * hinge_a_mm）
                let sleeve_h = mdims.hinge_span_l_mm.max(120.0);
                let sleeve_z0 = (neck_h + mdims.flange_thk_mm - sleeve_h * 0.5).max(0.0);
                let sleeve_b = [
                    base_pt[0] + axis[0] * sleeve_z0 + u[0] * mdims.hinge_a_mm,
                    base_pt[1] + axis[1] * sleeve_z0 + u[1] * mdims.hinge_a_mm,
                    base_pt[2] + axis[2] * sleeve_z0 + u[2] * mdims.hinge_a_mm,
                ];
                let sleeve_name = format!("{body}_sleeve");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": mdims.hinge_pin_d_mm * 0.72,
                        "height": sleeve_h,
                        "base": sleeve_b,
                        "axis": axis,
                        "operation": "new",
                        "body_name": sleeve_name,
                    }),
                )?;
                anc_tools.push(sleeve_name);

                // 吊柱立杆（直径 d0，顶高 cover_top + davit_h3_mm * 0.35）
                let post_top = cover_top + (mdims.davit_h3_mm * 0.35).clamp(110.0, 260.0);
                let post_h = (post_top - sleeve_z0).max(160.0);
                let post_name = format!("{body}_davit_post");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": mdims.hinge_pin_d_mm * 0.5,
                        "height": post_h,
                        "base": sleeve_b,
                        "axis": axis,
                        "operation": "new",
                        "body_name": post_name,
                    }),
                )?;
                anc_tools.push(post_name);

                // 悬臂横杆（沿 -u 从吊柱顶伸至盖板中心）
                let arm_b = [
                    base_pt[0] + axis[0] * post_top + u[0] * mdims.hinge_a_mm,
                    base_pt[1] + axis[1] * post_top + u[1] * mdims.hinge_a_mm,
                    base_pt[2] + axis[2] * post_top + u[2] * mdims.hinge_a_mm,
                ];
                let arm_name = format!("{body}_davit_arm");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": mdims.hinge_pin_d_mm * 0.45,
                        "height": mdims.hinge_a_mm,
                        "base": arm_b,
                        "axis": [-u[0], -u[1], -u[2]],
                        "operation": "new",
                        "body_name": arm_name,
                    }),
                )?;
                anc_tools.push(arm_name);

                // 盖板中心吊环拉杆（连接盖板中心与悬臂端）
                let eye_h = (post_top - cover_top + 10.0).max(60.0);
                let eye_b = [
                    base_pt[0] + axis[0] * (cover_top - 2.0),
                    base_pt[1] + axis[1] * (cover_top - 2.0),
                    base_pt[2] + axis[2] * (cover_top - 2.0),
                ];
                let eye_name = format!("{body}_lift_eye");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 16.0,
                        "height": eye_h,
                        "base": eye_b,
                        "axis": axis,
                        "operation": "new",
                        "body_name": eye_name,
                    }),
                )?;
                anc_tools.push(eye_name);

                // HG/T 21521 垂直吊盖双操作把手（handle_b_mm = 300/400）
                if mdims.handle_b_mm > 1.0 {
                    let half_b = mdims.handle_b_mm * 0.5;
                    for (h_idx, sgn_v) in [-half_b, half_b].iter().enumerate() {
                        for (l_idx, off_u) in [-75.0_f64, 75.0_f64].iter().enumerate() {
                            let leg_b = [
                                base_pt[0]
                                    + axis[0] * (cover_top - 1.0)
                                    + u[0] * *off_u
                                    + v[0] * *sgn_v,
                                base_pt[1]
                                    + axis[1] * (cover_top - 1.0)
                                    + u[1] * *off_u
                                    + v[1] * *sgn_v,
                                base_pt[2]
                                    + axis[2] * (cover_top - 1.0)
                                    + u[2] * *off_u
                                    + v[2] * *sgn_v,
                            ];
                            let lname = format!("{body}_vhl_{h_idx}_{l_idx}");
                            cmd(
                                "solid.cylinder",
                                json!({
                                    "radius": 9.0,
                                    "height": 56.0,
                                    "base": leg_b,
                                    "axis": axis,
                                    "operation": "new",
                                    "body_name": lname,
                                }),
                            )?;
                            anc_tools.push(lname);
                        }
                        let bar_b = [
                            base_pt[0] + axis[0] * (cover_top + 55.0) - u[0] * 75.0 + v[0] * *sgn_v,
                            base_pt[1] + axis[1] * (cover_top + 55.0) - u[1] * 75.0 + v[1] * *sgn_v,
                            base_pt[2] + axis[2] * (cover_top + 55.0) - u[2] * 75.0 + v[2] * *sgn_v,
                        ];
                        let bname = format!("{body}_vhb_{h_idx}");
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": 9.0,
                                "height": 150.0,
                                "base": bar_b,
                                "axis": u,
                                "operation": "new",
                                "body_name": bname,
                            }),
                        )?;
                        anc_tools.push(bname);
                    }
                }
            } else {
                let handle_h = 55.0;
                let handle_r = 9.0;

                // 把手（两根竖杆 + 横杆，位于 -u * handle_b_mm）
                for (idx, sgn_v) in [-75.0_f64, 75.0_f64].iter().enumerate() {
                    let leg_b = [
                        base_pt[0] + axis[0] * (cover_top - 1.0) - u[0] * mdims.handle_b_mm
                            + v[0] * *sgn_v,
                        base_pt[1] + axis[1] * (cover_top - 1.0) - u[1] * mdims.handle_b_mm
                            + v[1] * *sgn_v,
                        base_pt[2] + axis[2] * (cover_top - 1.0) - u[2] * mdims.handle_b_mm
                            + v[2] * *sgn_v,
                    ];
                    let leg_name = format!("{body}_hleg_{idx}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": handle_r,
                            "height": handle_h + 1.0,
                            "base": leg_b,
                            "axis": axis,
                            "operation": "new",
                            "body_name": leg_name,
                        }),
                    )?;
                    anc_tools.push(leg_name);
                }
                let bar_b = [
                    base_pt[0] + axis[0] * (cover_top + handle_h)
                        - u[0] * mdims.handle_b_mm
                        - v[0] * 75.0,
                    base_pt[1] + axis[1] * (cover_top + handle_h)
                        - u[1] * mdims.handle_b_mm
                        - v[1] * 75.0,
                    base_pt[2] + axis[2] * (cover_top + handle_h)
                        - u[2] * mdims.handle_b_mm
                        - v[2] * 75.0,
                ];
                let bar_name = format!("{body}_hbar");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": handle_r,
                        "height": 150.0,
                        "base": bar_b,
                        "axis": v,
                        "operation": "new",
                        "body_name": bar_name,
                    }),
                )?;
                anc_tools.push(bar_name);

                // 轴销（位于 +u * hinge_a_mm，中心高与垫片平齐，沿 v 向贯穿 L）
                let pin_z = neck_h + mdims.flange_thk_mm + gasket_h * 0.5;
                let pin_len = mdims.hinge_span_l_mm + 90.0;
                let pin_b = [
                    base_pt[0] + axis[0] * pin_z + u[0] * mdims.hinge_a_mm - v[0] * (pin_len * 0.5),
                    base_pt[1] + axis[1] * pin_z + u[1] * mdims.hinge_a_mm - v[1] * (pin_len * 0.5),
                    base_pt[2] + axis[2] * pin_z + u[2] * mdims.hinge_a_mm - v[2] * (pin_len * 0.5),
                ];
                let pin_name = format!("{body}_pin");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": mdims.hinge_pin_d_mm * 0.5,
                        "height": pin_len,
                        "base": pin_b,
                        "axis": v,
                        "operation": "new",
                        "body_name": pin_name,
                    }),
                )?;
                anc_tools.push(pin_name);

                // 法兰轴耳 ×2（±v * L/2）与盖轴耳 ×2（±v * (L/2 + 24)）
                let lug_r_start = (mdims.flange_od_mm * 0.5 - 25.0).max(0.0);
                let lug_len = (mdims.hinge_a_mm - lug_r_start + 12.0).max(40.0);
                for (idx, (v_off, z_off)) in [
                    (
                        -mdims.hinge_span_l_mm * 0.5,
                        neck_h + mdims.flange_thk_mm * 0.5,
                    ),
                    (
                        mdims.hinge_span_l_mm * 0.5,
                        neck_h + mdims.flange_thk_mm * 0.5,
                    ),
                    (
                        -(mdims.hinge_span_l_mm * 0.5 + 24.0),
                        cover_z + mdims.cover_thk_mm * 0.5,
                    ),
                    (
                        mdims.hinge_span_l_mm * 0.5 + 24.0,
                        cover_z + mdims.cover_thk_mm * 0.5,
                    ),
                ]
                .iter()
                .enumerate()
                {
                    let ear_b = [
                        base_pt[0] + axis[0] * *z_off + u[0] * lug_r_start + v[0] * *v_off,
                        base_pt[1] + axis[1] * *z_off + u[1] * lug_r_start + v[1] * *v_off,
                        base_pt[2] + axis[2] * *z_off + u[2] * lug_r_start + v[2] * *v_off,
                    ];
                    let ear_name = format!("{body}_ear_{idx}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": mdims.hinge_pin_d_mm * 0.85,
                            "height": lug_len,
                            "base": ear_b,
                            "axis": u,
                            "operation": "new",
                            "body_name": ear_name,
                        }),
                    )?;
                    anc_tools.push(ear_name);
                }
            }

            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": anc_tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;
        }

        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let opening_state = if cut_opening && !preview && parent_body.is_some() {
        "cut"
    } else {
        "not_cut"
    };

    let mut params = Map::new();
    params.insert("is_manhole".into(), json!(true));
    params.insert("tag".into(), json!(tag));
    params.insert("standard".into(), json!(std_name));
    params.insert("dn".into(), json!(dn));
    params.insert("pipe_od_mm".into(), json!(od));
    params.insert("pipe_thickness_mm".into(), json!(wall));
    params.insert("flange_od_mm".into(), json!(mdims.flange_od_mm));
    params.insert("flange_thickness_mm".into(), json!(mdims.flange_thk_mm));
    params.insert("cover_thickness_mm".into(), json!(mdims.cover_thk_mm));
    params.insert("bolt_circle_mm".into(), json!(mdims.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(mdims.bolt_count));
    params.insert("bolt_dia_mm".into(), json!(mdims.bolt_dia_mm));
    params.insert("bolt_len_mm".into(), json!(mdims.bolt_len_mm));
    params.insert("pressure_rating".into(), json!(rating));
    params.insert("flange_type".into(), json!(flange_type));
    params.insert("with_davit".into(), json!(with_davit));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos_stored));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_mm".into(), json!(projection));
    params.insert("h1_mm".into(), json!(neck_h));
    params.insert("neck_s_mm".into(), json!(wall));
    params.insert(
        "rf_od_mm".into(),
        json!(rf_dims.map(|(d, _)| d).unwrap_or(0.0)),
    );
    if let Some((hub_od, hub_len)) = hub_dims {
        params.insert("hub_od_mm".into(), json!(hub_od));
        params.insert("hub_len_mm".into(), json!(hub_len));
    }
    params.insert("inner_protrusion_mm".into(), json!(0.0));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("opening".into(), json!(opening_state));

    {
        let assembly = doc.assembly_mut();
        assembly.attachments.push(Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_manhole");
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

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    // 6) 提交成功后再对父壳体执行真实布尔开孔，避免 revision 冲突时不可逆破坏父壳体
    if cut_opening && !preview {
        if let Some(ref pbody) = parent_body {
            crate::reconcile::cut_parent_opening(json!({
                "radius": od / 2.0 - wall,
                "height": t_parent * 4.0 + 120.0,
                "base": pt_along(-(t_parent * 2.0 + 60.0)),
                "axis": axis,
                "operation": "cut",
                "targets": [pbody],
            }))?;
        }
    }
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "manhole",
        "id": id,
        "tag": tag,
        "standard": std_name,
        "dn": dn,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_abs,
        "flange_od_mm": mdims.flange_od_mm,
        "h1_mm": neck_h,
        "neck_s_mm": wall,
        "rf_od_mm": rf_dims.map(|(d, _)| d).unwrap_or(0.0),
        "hub_od_mm": hub_dims.map(|(d, _)| d).unwrap_or(0.0),
        "hub_len_mm": hub_dims.map(|(_, l)| l).unwrap_or(0.0),
        "bolt_count": mdims.bolt_count,
        "opening": opening_state,
        "data_revision": revision,
    }))
}
