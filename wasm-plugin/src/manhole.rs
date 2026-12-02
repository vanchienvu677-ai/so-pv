//! 标准人孔（HG/T 21518~21524-2014 / NB/T 47021-2012）—— `insert-manhole`。
//!
//! 按标准查表生成：人孔短节 + 专用法兰盘（带标准螺栓孔）+ 人孔盖板 +
//! 可选回转吊柱与铰链横臂 + 可选壳体真实布尔开孔（`cut_opening: true`）。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, radial_dir};
use crate::schema::{Attachment, Weld};
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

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
    if !(350.0..=800.0).contains(&dn) {
        return Err(invalid("dn", "人孔公称直径 DN 需在 350 ~ 800 mm 之间（常用 450/500/600）"));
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
    let mdims = catalog::manhole_dims(&std_name, dn, &rating);
    let od = mdims.pipe_od_mm;
    let wall = input.neck_thickness_mm.unwrap_or(10.0);
    if !(4.0..=40.0).contains(&wall) {
        return Err(invalid("neck_thickness_mm", "人孔筒节壁厚需在 4 ~ 40 mm 之间"));
    }
    let default_proj = (mdims.flange_thk_mm + mdims.cover_thk_mm + 160.0).max(250.0);
    let projection = input.projection_mm.unwrap_or(default_proj);
    if !(120.0..=1200.0).contains(&projection) {
        return Err(invalid("projection_mm", "人孔外伸高度需在 120 ~ 1200 mm 之间"));
    }
    let with_davit = input.with_davit.unwrap_or(true);
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let cut_opening = input.cut_opening.unwrap_or(false);

    let mut doc = store::open(input.if_revision)?;
    let (parent_kind, parent_body, slot, di, t_parent, head_dir, parent_grade) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if !matches!(comp.kind.as_str(), "shell" | "elliptical_head" | "spherical_head" | "dished_head" | "flat_head") {
            return Err(invalid(
                "parent_id",
                "人孔支持挂在筒节（shell）或封头（elliptical/spherical/flat）上",
            ));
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
            .or_else(|| comp.params.get("thickness_mm"))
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
        let dir = comp
            .params
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("+X")
            .to_string();
        let pg = comp
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R")
            .to_string();
        let pbody = comp
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        (comp.kind.clone(), pbody, slot, di, t, dir, pg)
    };

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(parent_grade);
    let host_material = catalog::host_material(&grade)?;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let (base_pt, axis, x_abs, axial_pos_stored) = if parent_kind == "shell" {
        let pos = input.axial_pos_mm.unwrap_or(slot.length_mm / 2.0);
        if pos < 0.0 || pos > slot.length_mm {
            return Err(invalid(
                "axial_pos_mm",
                format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
            ));
        }
        let x = if axial_ref == "right_tl" {
            slot.end_mm() - pos
        } else {
            slot.start_mm + pos
        };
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
        let sign = if head_dir.eq_ignore_ascii_case("-X") {
            -1.0
        } else {
            1.0
        };
        let d_rad = radial_dir(input.angle_deg);
        let tangent_x = if sign < 0.0 { slot.end_mm() } else { slot.start_mm };
        let x_surf = if parent_kind == "flat_head" {
            if sign < 0.0 { slot.start_mm } else { slot.end_mm() }
        } else if parent_kind == "spherical_head" {
            let r_s = di / 2.0 + t_parent;
            let h2 = (slot.length_mm - di / 2.0).max(0.0);
            let sph_x = (r_s * r_s - offset * offset).max(0.0).sqrt();
            tangent_x + sign * (h2 + sph_x)
        } else {
            let a = di / 2.0 + t_parent;
            let b = di / 4.0 + t_parent;
            let h2 = (slot.length_mm - di / 4.0).max(0.0);
            let ell_x = b * (1.0 - (offset / a).powi(2)).max(0.0).sqrt();
            tangent_x + sign * (h2 + ell_x)
        };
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
        format!("M{n}")
    });
    control::progress(0.2, &format!("创建人孔 {tag}：{std_name} DN{dn:.0}"));

    let (_comp_id, comp_name, body) = create_component(&format!("MANHOLE_{tag}_DN{dn:.0}"))?;
    let preview = store::is_preview();

    let neck_h = (projection - mdims.flange_thk_mm - mdims.cover_thk_mm).max(60.0);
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

        // 2) 人孔专用法兰盘
        let flg_body = format!("{body}_flg");
        cmd(
            "solid.cylinder",
            json!({
                "radius": mdims.flange_od_mm / 2.0,
                "height": mdims.flange_thk_mm,
                "base": pt_along(neck_h),
                "axis": axis,
                "operation": "new",
                "body_name": flg_body,
            }),
        )?;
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
        let gasket_od = (mdims.bolt_circle_mm - mdims.bolt_hole_mm - 4.0).max(od + 20.0);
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

        // 4) 标准均布螺栓孔 + 全螺纹螺柱/螺母（件 2~3）
        let (u, v) = ortho_basis(axis);
        if with_bolt_holes && mdims.bolt_count > 0 {
            let r_bc = mdims.bolt_circle_mm / 2.0;
            let hole_h = mdims.flange_thk_mm + gasket_h + mdims.cover_thk_mm + 20.0;
            let z0 = pt_along(neck_h - 10.0);
            let stack_h = mdims.flange_thk_mm + gasket_h + mdims.cover_thk_mm;
            let stud_len = mdims.bolt_len_mm.max(stack_h + mdims.bolt_dia_mm * 1.8);
            let stud_start = neck_h - (stud_len - stack_h) * 0.5;
            let nut_h = (mdims.bolt_dia_mm * 0.8).clamp(16.0, 36.0);
            let nut_r = mdims.bolt_dia_mm * 0.85;
            let mut fastener_tools: Vec<String> = Vec::with_capacity((mdims.bolt_count as usize) * 3);

            for i in 0..mdims.bolt_count {
                let th = 2.0 * PI * (i as f64) / (mdims.bolt_count as f64);
                let dx = th.cos() * u[0] + th.sin() * v[0];
                let dy = th.cos() * u[1] + th.sin() * v[1];
                let dz = th.cos() * u[2] + th.sin() * v[2];
                let hb = [z0[0] + r_bc * dx, z0[1] + r_bc * dy, z0[2] + r_bc * dz];
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": mdims.bolt_hole_mm / 2.0,
                        "height": hole_h,
                        "base": hb,
                        "axis": axis,
                        "operation": "cut",
                        "targets": [body],
                    }),
                )?;

                // 螺柱 + 上下螺母
                let sb = [
                    base_pt[0] + axis[0] * stud_start + r_bc * dx,
                    base_pt[1] + axis[1] * stud_start + r_bc * dy,
                    base_pt[2] + axis[2] * stud_start + r_bc * dz,
                ];
                let stud_name = format!("{body}_stud_{i}");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": mdims.bolt_dia_mm / 2.0,
                        "height": stud_len,
                        "base": sb,
                        "axis": axis,
                        "operation": "new",
                        "body_name": stud_name,
                    }),
                )?;
                fastener_tools.push(stud_name);

                let bot_nut = [
                    base_pt[0] + axis[0] * (neck_h - nut_h) + r_bc * dx,
                    base_pt[1] + axis[1] * (neck_h - nut_h) + r_bc * dy,
                    base_pt[2] + axis[2] * (neck_h - nut_h) + r_bc * dz,
                ];
                let bn_name = format!("{body}_bnut_{i}");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": nut_r,
                        "height": nut_h,
                        "base": bot_nut,
                        "axis": axis,
                        "operation": "new",
                        "body_name": bn_name,
                    }),
                )?;
                fastener_tools.push(bn_name);

                let top_nut = [
                    base_pt[0] + axis[0] * (cover_z + mdims.cover_thk_mm) + r_bc * dx,
                    base_pt[1] + axis[1] * (cover_z + mdims.cover_thk_mm) + r_bc * dy,
                    base_pt[2] + axis[2] * (cover_z + mdims.cover_thk_mm) + r_bc * dz,
                ];
                let tn_name = format!("{body}_tnut_{i}");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": nut_r,
                        "height": nut_h,
                        "base": top_nut,
                        "axis": axis,
                        "operation": "new",
                        "body_name": tn_name,
                    }),
                )?;
                fastener_tools.push(tn_name);
            }
            if !fastener_tools.is_empty() {
                cmd(
                    "solid.combine",
                    json!({
                        "target": body,
                        "tools": fastener_tools,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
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
                                base_pt[0] + axis[0] * (cover_top - 1.0) + u[0] * *off_u + v[0] * *sgn_v,
                                base_pt[1] + axis[1] * (cover_top - 1.0) + u[1] * *off_u + v[1] * *sgn_v,
                                base_pt[2] + axis[2] * (cover_top - 1.0) + u[2] * *off_u + v[2] * *sgn_v,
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
                        base_pt[0] + axis[0] * (cover_top - 1.0) - u[0] * mdims.handle_b_mm + v[0] * *sgn_v,
                        base_pt[1] + axis[1] * (cover_top - 1.0) - u[1] * mdims.handle_b_mm + v[1] * *sgn_v,
                        base_pt[2] + axis[2] * (cover_top - 1.0) - u[2] * mdims.handle_b_mm + v[2] * *sgn_v,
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
                    base_pt[0] + axis[0] * (cover_top + handle_h) - u[0] * mdims.handle_b_mm - v[0] * 75.0,
                    base_pt[1] + axis[1] * (cover_top + handle_h) - u[1] * mdims.handle_b_mm - v[1] * 75.0,
                    base_pt[2] + axis[2] * (cover_top + handle_h) - u[2] * mdims.handle_b_mm - v[2] * 75.0,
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
                    (-mdims.hinge_span_l_mm * 0.5, neck_h + mdims.flange_thk_mm * 0.5),
                    (mdims.hinge_span_l_mm * 0.5, neck_h + mdims.flange_thk_mm * 0.5),
                    (-(mdims.hinge_span_l_mm * 0.5 + 24.0), cover_z + mdims.cover_thk_mm * 0.5),
                    (mdims.hinge_span_l_mm * 0.5 + 24.0, cover_z + mdims.cover_thk_mm * 0.5),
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

        // 6) 可选壳体真实布尔开孔
        if cut_opening {
            if let Some(ref pbody) = parent_body {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": od / 2.0 - wall,
                        "height": t_parent * 4.0 + 120.0,
                        "base": pt_along(-(t_parent * 2.0 + 60.0)),
                        "axis": axis,
                        "operation": "cut",
                        "targets": [pbody],
                    }),
                )?;
            }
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
    params.insert("pressure_rating".into(), json!(rating));
    params.insert("with_davit".into(), json!(with_davit));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos_stored));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_mm".into(), json!(projection));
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
        "bolt_count": mdims.bolt_count,
        "opening": opening_state,
        "data_revision": revision,
    }))
}
