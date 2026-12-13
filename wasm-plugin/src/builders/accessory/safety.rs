//! 安全附件与管件建造器：弹簧安全阀（GB/T 12243-2021）、爆破片安全装置（GB/T 567.1-2012）、
//! 呼吸阀（SY/T 0511.1-2010）、阻火器（GB/T 13347-2010）、钢制 90° 对焊弯头（GB/T 12459-2025）。

use super::helpers::{add_flange_fasteners_and_gasket, cut_bolt_ring};
use super::AccessoryCtx;
use crate::catalog;
use crate::core::cad_ops::{annular_ring_op, append_sub_bodies, create_component};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store::cmd;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

pub(super) fn build_safety_valve(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let d = ctx.d;
    let u = ctx.u;
    let v = ctx.v;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(50.0).round() as u32;
    let pn = input.pn_bar.unwrap_or(16);
    let sv = crate::standards::data::fittings_safety_data::find_safety_valve(dn, pn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12243-2021 未找到 DN{dn} PN{pn} 弹簧安全阀"),
        )
    })?;
    control::progress(
        0.2,
        &format!(
            "创建弹簧安全阀 {id}：{} DN{}×DN{}",
            sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm
        ),
    );
    let (_cid, cname, bname) = create_component(&format!("SAFETY_VALVE_DN{}", sv.inlet_dn_mm))?;
    let in_dn = sv.inlet_dn_mm as f64;
    let out_dn = sv.outlet_dn_mm as f64;
    let pn_str = format!("PN{}", sv.pn_bar);
    let in_pipe_od = catalog::pipe_od(in_dn, "A").unwrap_or((in_dn + 8.0).max(20.0));
    let out_pipe_od = catalog::pipe_od(out_dn, "A").unwrap_or((out_dn + 8.0).max(25.0));
    let flg_in_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", &pn_str, in_dn, in_pipe_od);
    let flg_out_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", "PN16", out_dn, out_pipe_od);
    let in_r = in_pipe_od * 0.5;
    let out_r = out_pipe_od * 0.5;
    let in_bore_r = (in_r - 4.0).max(in_dn * 0.42).max(6.0);
    let out_bore_r = (out_r - 4.0).max(out_dn * 0.42).max(8.0);
    // 入口颈（主轴段）
    cmd(
        "solid.cylinder",
        json!({
            "radius": in_r,
            "height": sv.inlet_to_center_mm,
            "base": mount_base,
            "axis": d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    if !preview {
        let pt = |dist: f64| {
            [
                mount_base[0] + d[0] * dist,
                mount_base[1] + d[1] * dist,
                mount_base[2] + d[2] * dist,
            ]
        };
        let flg_in = format!("{bname}_fin");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg_in_std.od_mm * 0.5,
                "height": flg_in_std.thickness_mm,
                "base": mount_base,
                "axis": d,
                "operation": "new",
                "body_name": flg_in,
            }),
        )?;
        // 入口法兰背对贴合面 RF 突面（朝向容器接管侧 -d）
        annular_ring_op(
            &flg_in,
            "rf_in",
            pt(0.2),
            [-d[0], -d[1], -d[2]],
            in_bore_r,
            flg_in_std.rf_od_mm * 0.5,
            flg_in_std.rf_height_mm + 0.2,
            "join",
        )?;
        // 入口法兰锥颈过渡
        if flg_in_std.hub_od_mm > in_pipe_od + 0.5 {
            cmd(
                "solid.cone",
                json!({
                    "radius": flg_in_std.hub_od_mm * 0.5,
                    "top_radius": in_r,
                    "height": flg_in_std.hub_height_mm.min(sv.inlet_to_center_mm * 0.65),
                    "base": pt(flg_in_std.thickness_mm - 0.5),
                    "axis": d,
                    "operation": "join",
                    "targets": [flg_in],
                }),
            )?;
        }
        // 上阀盖弹簧筒 + 顶部六角调节防护罩帽
        let bonnet = format!("{bname}_bonnet");
        let bonnet_h = (sv.inlet_to_center_mm * 1.45).max(160.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": in_r * 1.25,
                "height": bonnet_h,
                "base": pt(sv.inlet_to_center_mm - 10.0),
                "axis": d,
                "operation": "new",
                "body_name": bonnet,
            }),
        )?;
        let cap_b = format!("{bname}_cap");
        cmd(
            "solid.cylinder",
            json!({
                "radius": in_r * 0.72,
                "height": (in_r * 0.95).clamp(24.0, 48.0),
                "base": pt(sv.inlet_to_center_mm - 10.0 + bonnet_h - 1.0),
                "axis": d,
                "operation": "new",
                "body_name": cap_b,
            }),
        )?;
        // 阀盖内腔（弹簧室），保留顶部 20 mm 壁厚，底部下延 2 mm 与阀腔底面贯通防止形成封闭空腔
        cmd(
            "solid.cylinder",
            json!({
                "radius": in_r * 1.02,
                "height": bonnet_h - 17.0,
                "base": pt(sv.inlet_to_center_mm - 12.0),
                "axis": d,
                "operation": "cut",
                "targets": [bonnet],
            }),
        )?;
        // 阀座、阀瓣、阀杆、弹簧、提升扳手杠杆
        let seat = format!("{bname}_seat");
        cmd(
            "solid.cylinder",
            json!({ "radius": in_r * 0.92, "height": 12.0, "base": pt(sv.inlet_to_center_mm - 10.0), "axis": d, "operation": "new", "body_name": seat }),
        )?;
        let disc = format!("{bname}_disc");
        cmd(
            "solid.cylinder",
            json!({ "radius": in_r * 0.80, "height": 8.0, "base": pt(sv.inlet_to_center_mm + 2.0), "axis": d, "operation": "new", "body_name": disc }),
        )?;
        let stem = format!("{bname}_stem");
        cmd(
            "solid.cylinder",
            json!({ "radius": 6.0, "height": bonnet_h * 0.72, "base": pt(sv.inlet_to_center_mm + 10.0), "axis": d, "operation": "new", "body_name": stem }),
        )?;
        let spring = format!("{bname}_spring");
        cmd(
            "solid.coil",
            json!({
                "diameter": in_r * 1.45,
                "height": bonnet_h * 0.58,
                "revolutions": 6.0,
                "section_size": (in_r * 0.18).max(5.0),
                "base": pt(sv.inlet_to_center_mm + 22.0),
                "axis": d,
                "start_angle": 0.0,
                "operation": "new",
                "body_name": spring,
            }),
        )?;
        let lever = format!("{bname}_lever");
        cmd(
            "solid.cylinder",
            json!({
                "radius": 8.0,
                "height": in_r * 3.0,
                "base": [
                    mount_base[0] + d[0] * (sv.inlet_to_center_mm + bonnet_h * 0.98) - u[0] * in_r * 1.5,
                    mount_base[1] + d[1] * (sv.inlet_to_center_mm + bonnet_h * 0.98) - u[1] * in_r * 1.5,
                    mount_base[2] + d[2] * (sv.inlet_to_center_mm + bonnet_h * 0.98) - u[2] * in_r * 1.5,
                ],
                "axis": u,
                "operation": "new",
                "body_name": lever,
            }),
        )?;
        // 侧出口管 + 国标出口法兰（沿 u 方向）
        let c_pt = pt(sv.inlet_to_center_mm);
        let out_pipe = format!("{bname}_out");
        cmd(
            "solid.cylinder",
            json!({ "radius": out_r, "height": sv.outlet_to_center_mm, "base": c_pt, "axis": u, "operation": "new", "body_name": out_pipe }),
        )?;
        let out_end = [
            c_pt[0] + u[0] * (sv.outlet_to_center_mm - flg_out_std.thickness_mm),
            c_pt[1] + u[1] * (sv.outlet_to_center_mm - flg_out_std.thickness_mm),
            c_pt[2] + u[2] * (sv.outlet_to_center_mm - flg_out_std.thickness_mm),
        ];
        let flg_out = format!("{bname}_fout");
        cmd(
            "solid.cylinder",
            json!({ "radius": flg_out_std.od_mm * 0.5, "height": flg_out_std.thickness_mm, "base": out_end, "axis": u, "operation": "new", "body_name": flg_out }),
        )?;
        // 出口法兰 RF 突面
        let out_face_pt = [
            c_pt[0] + u[0] * (sv.outlet_to_center_mm - 0.2),
            c_pt[1] + u[1] * (sv.outlet_to_center_mm - 0.2),
            c_pt[2] + u[2] * (sv.outlet_to_center_mm - 0.2),
        ];
        annular_ring_op(
            &flg_out,
            "rf_out",
            out_face_pt,
            u,
            out_bore_r,
            flg_out_std.rf_od_mm * 0.5,
            flg_out_std.rf_height_mm + 0.2,
            "join",
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [flg_in, bonnet, cap_b, out_pipe, flg_out, seat, disc, stem, spring, lever],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 入口通道与出口通道
        cmd(
            "solid.cylinder",
            json!({
                "radius": in_bore_r,
                "height": sv.inlet_to_center_mm + 16.0,
                "base": [
                    mount_base[0] - d[0] * 2.0,
                    mount_base[1] - d[1] * 2.0,
                    mount_base[2] - d[2] * 2.0,
                ],
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": out_bore_r,
                "height": sv.outlet_to_center_mm + 8.0,
                "base": [
                    c_pt[0] - u[0] * 2.0,
                    c_pt[1] - u[1] * 2.0,
                    c_pt[2] - u[2] * 2.0,
                ],
                "axis": u,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        let gsk_in = catalog::pn_gasket_dims(&pn_str, in_dn);
        let gsk_out = catalog::pn_gasket_dims("PN16", out_dn);
        cut_bolt_ring(
            &bname,
            "svin",
            mount_base,
            d,
            u,
            v,
            flg_in_std.bolt_circle_mm * 0.5,
            flg_in_std.bolt_hole_mm * 0.5,
            flg_in_std.bolt_count.max(4) as usize,
            flg_in_std.thickness_mm,
        )?;
        let f_in = add_flange_fasteners_and_gasket(
            &bname,
            "svin",
            mount_base,
            d,
            u,
            v,
            gsk_in.map(|g| g.d4_mm * 0.5).unwrap_or(flg_in_std.rf_od_mm * 0.5),
            gsk_in.map(|g| g.d1_mm * 0.5).unwrap_or(in_bore_r),
            flg_in_std.bolt_circle_mm * 0.5,
            flg_in_std.bolt_hole_mm * 0.5,
            flg_in_std.bolt_count.max(4) as usize,
            flg_in_std.thickness_mm,
        )?;
        append_sub_bodies(params, f_in);
        cut_bolt_ring(
            &bname,
            "svout",
            out_end,
            u,
            d,
            v,
            flg_out_std.bolt_circle_mm * 0.5,
            flg_out_std.bolt_hole_mm * 0.5,
            flg_out_std.bolt_count.max(4) as usize,
            flg_out_std.thickness_mm,
        )?;
        let f_out = add_flange_fasteners_and_gasket(
            &bname,
            "svout",
            out_end,
            u,
            d,
            v,
            gsk_out.map(|g| g.d4_mm * 0.5).unwrap_or(flg_out_std.rf_od_mm * 0.5),
            gsk_out.map(|g| g.d1_mm * 0.5).unwrap_or(out_bore_r),
            flg_out_std.bolt_circle_mm * 0.5,
            flg_out_std.bolt_hole_mm * 0.5,
            flg_out_std.bolt_count.max(4) as usize,
            flg_out_std.thickness_mm,
        )?;
        append_sub_bodies(params, f_out);
    }
    params.insert("standard".into(), json!(sv.standard));
    params.insert("dn".into(), json!(sv.inlet_dn_mm));
    params.insert("outlet_dn_mm".into(), json!(sv.outlet_dn_mm));
    params.insert("pn_bar".into(), json!(sv.pn_bar));
    params.insert("mass_kg".into(), json!(sv.unit_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} DN{}×{} PN{}",
            sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm, sv.pn_bar
        ),
    ))
}

pub(super) fn build_breather_or_arrestor(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let d = ctx.d;
    let u = ctx.u;
    let v = ctx.v;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let is_br = ctx.atype == "breather_valve";
    let dkind = if is_br { "BREATHER" } else { "ARRESTOR" };
    let dn = input.dn.unwrap_or(100.0).round() as u32;
    let rec = crate::standards::data::fittings_safety_data::find_breather_arrestor(dkind, dn)
        .ok_or_else(|| invalid("dn", format!("未找到 DN{dn} 规格")))?;
    let label = if is_br { "呼吸阀" } else { "阻火器" };
    control::progress(
        0.2,
        &format!("创建{label} {id}：{} DN{}", rec.standard, rec.dn_mm),
    );
    let (_cid, cname, bname) = create_component(&format!("{dkind}_DN{}", rec.dn_mm))?;
    let rec_dn = rec.dn_mm as f64;
    let pipe_od = catalog::pipe_od(rec_dn, "A").unwrap_or((rec_dn + 8.0).max(20.0));
    let flg_std = catalog::flange_dims_by_type("HG/T 20592-2009", "PL", "PN10", rec_dn, pipe_od);
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let bore_r = (pipe_od * 0.5 - 4.0).max(rec_dn * 0.42).max(8.0);
    let pt = |dist: f64| {
        [
            mount_base[0] + d[0] * dist,
            mount_base[1] + d[1] * dist,
            mount_base[2] + d[2] * dist,
        ]
    };
    // 底部国标管法兰（HG/T 20592 PN10 PL）
    cmd(
        "solid.cylinder",
        json!({ "radius": flg_r, "height": flg_t, "base": mount_base, "axis": d, "operation": "new", "body_name": bname }),
    )?;
    if !preview {
        let mut tools = Vec::new();
        // 底部法兰朝容器接管侧 -d 贴合 RF 突面
        annular_ring_op(
            &bname,
            "rf_bot",
            pt(0.2),
            [-d[0], -d[1], -d[2]],
            bore_r,
            flg_std.rf_od_mm * 0.5,
            flg_std.rf_height_mm + 0.2,
            "join",
        )?;
        if is_br {
            // 呼吸阀：中心接管筒体 + 顶部锥面防雨伞罩（solid.cone）
            let cone_h = (rec.outer_dia_mm * 0.16).clamp(36.0, 75.0);
            let body_h = (rec.total_height_mm - flg_t - cone_h).max(90.0);
            let vb = format!("{bname}_vb");
            cmd(
                "solid.cylinder",
                json!({ "radius": (rec.outer_dia_mm * 0.36).max(pipe_od * 0.6), "height": body_h + 2.0, "base": pt(flg_t - 2.0), "axis": d, "operation": "new", "body_name": vb }),
            )?;
            tools.push(vb);
            let cap = format!("{bname}_cap");
            cmd(
                "solid.cone",
                json!({
                    "radius": rec.outer_dia_mm * 0.5,
                    "top_radius": rec.outer_dia_mm * 0.12,
                    "height": cone_h,
                    "base": pt(rec.total_height_mm - cone_h),
                    "axis": d,
                    "operation": "new",
                    "body_name": cap,
                }),
            )?;
            tools.push(cap);
        } else {
            // 阻火器：接管短颈 + 扩大波纹阻火芯盒（含上下装配凸缘环）+ 顶部配对标准法兰
            let core_h = (rec.total_height_mm - 2.0 * flg_t).max(80.0);
            let core = format!("{bname}_core");
            cmd(
                "solid.cylinder",
                json!({ "radius": rec.outer_dia_mm * 0.5, "height": core_h + 4.0, "base": pt(flg_t - 2.0), "axis": d, "operation": "new", "body_name": core }),
            )?;
            // 阻火芯壳中部双法兰夹紧加强凸缘环
            let mid_ring = format!("{bname}_mring");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": rec.outer_dia_mm * 0.5 + 14.0,
                    "height": 18.0,
                    "base": pt(flg_t + core_h * 0.5 - 9.0),
                    "axis": d,
                    "operation": "new",
                    "body_name": mid_ring,
                }),
            )?;
            tools.push(mid_ring);
            tools.push(core);
            let top_f = format!("{bname}_topf");
            cmd(
                "solid.cylinder",
                json!({ "radius": flg_r, "height": flg_t, "base": pt(rec.total_height_mm - flg_t), "axis": d, "operation": "new", "body_name": top_f }),
            )?;
            tools.push(top_f);
        }
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": tools,
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 贯通气体流道（呼吸阀保留顶部罩壳不穿顶，阻火器全通）
        let bore_cut_h = if is_br {
            rec.total_height_mm * 0.65
        } else {
            rec.total_height_mm + 16.0
        };
        cmd(
            "solid.cylinder",
            json!({
                "radius": bore_r,
                "height": bore_cut_h,
                "base": pt(-6.0),
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        let gsk = catalog::pn_gasket_dims("PN10", rec_dn);
        let n_b = flg_std.bolt_count.max(4) as usize;
        let hr_b = flg_std.bolt_hole_mm * 0.5;
        let bc_r = flg_std.bolt_circle_mm * 0.5;
        let g_out = gsk.map(|g| g.d4_mm * 0.5).unwrap_or(flg_std.rf_od_mm * 0.5);
        let g_in = gsk.map(|g| g.d1_mm * 0.5).unwrap_or(bore_r);
        cut_bolt_ring(&bname, "bot", mount_base, d, u, v, bc_r, hr_b, n_b, flg_t)?;
        let f_bot = add_flange_fasteners_and_gasket(
            &bname,
            "bot",
            mount_base,
            d,
            u,
            v,
            g_out,
            g_in,
            bc_r,
            hr_b,
            n_b,
            flg_t,
        )?;
        append_sub_bodies(params, f_bot);
        if !is_br {
            let top_p = pt(rec.total_height_mm - flg_t);
            cut_bolt_ring(&bname, "top", top_p, d, u, v, bc_r, hr_b, n_b, flg_t)?;
            let f_top = add_flange_fasteners_and_gasket(
                &bname,
                "top",
                top_p,
                d,
                u,
                v,
                g_out,
                g_in,
                bc_r,
                hr_b,
                n_b,
                flg_t,
            )?;
            append_sub_bodies(params, f_top);
        }
    }
    params.insert("standard".into(), json!(rec.standard));
    params.insert("dn".into(), json!(rec.dn_mm));
    params.insert("outer_dia_mm".into(), json!(rec.outer_dia_mm));
    params.insert("total_height_mm".into(), json!(rec.total_height_mm));
    params.insert("mass_kg".into(), json!(rec.unit_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} DN{} Ø{:.0}×H{:.0}",
            rec.standard, rec.dn_mm, rec.outer_dia_mm, rec.total_height_mm
        ),
    ))
}

/// 爆破片安全装置（GB/T 567.1-2012）：配对上下 HG/T 20592 法兰 + 夹持器（螺栓圆内对中）+ 爆破片膜片 + 铭牌耳片 + 贯通双头螺柱/垫片。
pub(super) fn build_rupture_disc(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let d = ctx.d;
    let u = ctx.u;
    let v = ctx.v;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(80.0).round() as u32;
    let pn = input.pn_bar.unwrap_or(16);
    let rd = crate::standards::data::fittings_safety_data::find_rupture_disc(dn, pn).ok_or_else(
        || {
            invalid(
                "dn",
                format!("GB/T 567.1-2012 未找到 DN{dn} PN{pn} 爆破片安全装置（覆盖 DN25~DN200 PN16，DN50/DN100 PN40）"),
            )
        },
    )?;
    control::progress(
        0.2,
        &format!(
            "创建爆破片安全装置 {id}：{} DN{} PN{}",
            rd.standard, rd.dn_mm, rd.pn_bar
        ),
    );
    let (_cid, cname, bname) =
        create_component(&format!("RUPTURE_DISC_DN{}_PN{}", rd.dn_mm, rd.pn_bar))?;
    let dn_f = rd.dn_mm as f64;
    let pn_str = format!("PN{}", rd.pn_bar);
    let pipe_od = catalog::pipe_od(dn_f, "A").unwrap_or((dn_f + 8.0).max(20.0));
    let flg_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", &pn_str, dn_f, pipe_od);
    let flg_r = flg_std.od_mm * 0.5;
    let flg_t = flg_std.thickness_mm.max(14.0);
    let bore_r = (pipe_od * 0.5 - 4.0).max(dn_f * 0.42).max(6.0);
    let holder_h = rd.holder_height_mm;
    let total_h = 2.0 * flg_t + holder_h;
    // 夹持器外径落在配对法兰螺栓圆内侧，按标准定心夹紧
    let holder_r = (flg_std.bolt_circle_mm * 0.5 - flg_std.bolt_hole_mm * 0.5 - 2.0)
        .max(flg_std.rf_od_mm * 0.5 + 4.0)
        .min(flg_r - 4.0);
    let pt = |dist: f64| {
        [
            mount_base[0] + d[0] * dist,
            mount_base[1] + d[1] * dist,
            mount_base[2] + d[2] * dist,
        ]
    };

    // 下配对标准法兰
    cmd(
        "solid.cylinder",
        json!({
            "radius": flg_r,
            "height": flg_t,
            "base": mount_base,
            "axis": d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    if !preview {
        // 下法兰朝容器接管侧 -d 的 RF 突面
        annular_ring_op(
            &bname,
            "rf_bot",
            pt(0.2),
            [-d[0], -d[1], -d[2]],
            bore_r,
            flg_std.rf_od_mm * 0.5,
            flg_std.rf_height_mm + 0.2,
            "join",
        )?;

        // 上下夹持器主体（高 holder_h）
        let holder = format!("{bname}_holder");
        cmd(
            "solid.cylinder",
            json!({
                "radius": holder_r,
                "height": holder_h + 0.4,
                "base": pt(flg_t - 0.2),
                "axis": d,
                "operation": "new",
                "body_name": holder,
            }),
        )?;

        // 夹持器流向与爆破压力标牌耳杆（沿 u 向伸出法兰外缘便于巡检读数）
        let tag_stem = format!("{bname}_tag");
        let mid_pt = pt(flg_t + holder_h * 0.5);
        let tag_start = [
            mid_pt[0] + u[0] * (holder_r - 2.0),
            mid_pt[1] + u[1] * (holder_r - 2.0),
            mid_pt[2] + u[2] * (holder_r - 2.0),
        ];
        let tag_len = (flg_r - holder_r + 22.0).max(20.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": 5.0,
                "height": tag_len,
                "base": tag_start,
                "axis": u,
                "operation": "new",
                "body_name": tag_stem,
            }),
        )?;

        // 上配对标准法兰 + 顶面 RF 突面
        let top_flg = format!("{bname}_topf");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg_r,
                "height": flg_t,
                "base": pt(flg_t + holder_h),
                "axis": d,
                "operation": "new",
                "body_name": top_flg,
            }),
        )?;
        annular_ring_op(
            &top_flg,
            "rf_top",
            pt(total_h - 0.2),
            d,
            bore_r,
            flg_std.rf_od_mm * 0.5,
            flg_std.rf_height_mm + 0.2,
            "join",
        )?;

        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [holder, tag_stem, top_flg],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 双向切出泄放流道，在夹持器中部保留 2 mm 厚爆破片膜片
        let mem_mid = flg_t + holder_h * 0.5;
        let mem_half = 1.0;
        cmd(
            "solid.cylinder",
            json!({
                "radius": bore_r,
                "height": (mem_mid - mem_half) + 4.0,
                "base": pt(-4.0),
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": bore_r,
                "height": (total_h - (mem_mid + mem_half)) + 6.0,
                "base": pt(mem_mid + mem_half),
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;

        // 上下配对法兰螺栓孔 + 贯通全螺纹双头螺柱/双螺母/垫片
        let gsk = catalog::pn_gasket_dims(&pn_str, dn_f);
        let n_b = flg_std.bolt_count.max(4) as usize;
        let hr_b = flg_std.bolt_hole_mm * 0.5;
        let bc_r = flg_std.bolt_circle_mm * 0.5;
        let g_out = gsk.map(|g| g.d4_mm * 0.5).unwrap_or(flg_std.rf_od_mm * 0.5);
        let g_in = gsk.map(|g| g.d1_mm * 0.5).unwrap_or(bore_r);
        cut_bolt_ring(&bname, "rdbot", mount_base, d, u, v, bc_r, hr_b, n_b, flg_t)?;
        cut_bolt_ring(
            &bname,
            "rdtop",
            pt(flg_t + holder_h),
            d,
            u,
            v,
            bc_r,
            hr_b,
            n_b,
            flg_t,
        )?;
        let f_rd = add_flange_fasteners_and_gasket(
            &bname,
            "rd",
            mount_base,
            d,
            u,
            v,
            g_out,
            g_in,
            bc_r,
            hr_b,
            n_b,
            total_h,
        )?;
        append_sub_bodies(params, f_rd);
    }

    params.insert("standard".into(), json!(rd.standard));
    params.insert("dn".into(), json!(rd.dn_mm));
    params.insert("pn_bar".into(), json!(rd.pn_bar));
    params.insert("holder_height_mm".into(), json!(rd.holder_height_mm));
    params.insert("total_height_mm".into(), json!(total_h));
    params.insert("mass_kg".into(), json!(rd.assembly_weight_kg));
    Ok((
        cname,
        bname,
        format!(
            "{} DN{} PN{} (H夹持={:.0})",
            rd.standard, rd.dn_mm, rd.pn_bar, rd.holder_height_mm
        ),
    ))
}

/// 按 GB/T 12459-2025 / GB/T 17395 估算标准对焊弯头默认壁厚（Sch40 量级）。
pub(crate) fn default_elbow_wall_mm(dn_mm: u32) -> f64 {
    match dn_mm {
        0..=20 => 3.0,
        21..=32 => 3.5,
        33..=50 => 4.0,
        51..=80 => 5.0,
        81..=100 => 6.0,
        101..=150 => 7.0,
        151..=200 => 8.0,
        201..=300 => 10.0,
        301..=450 => 12.0,
        451..=600 => 14.0,
        601..=900 => 16.0,
        _ => 18.0,
    }
}

/// 90° 钢制对焊弯头物理理论净重（kg）：`π·(Ro² - Ri²)·(π/2·R)·ρ`。
pub(crate) fn elbow_mass_kg(pipe_od_mm: f64, wall_mm: f64, bend_r_mm: f64, rho_kg_m3: f64) -> f64 {
    let r_o = pipe_od_mm * 0.5;
    let r_i = (r_o - wall_mm).max(0.0);
    let arc_len = 0.5 * PI * bend_r_mm;
    let vol_mm3 = PI * (r_o * r_o - r_i * r_i).max(0.0) * arc_len;
    (vol_mm3 * 1e-9 * rho_kg_m3 * 100.0).round() / 100.0
}

fn sketch_closed_circle_xz(sk_name: &str, cx: f64, r: f64) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XZ", "name": sk_name }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx - r, 0.0],
            "end": [cx + r, 0.0],
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx + r, 0.0],
            "end": [cx - r, 0.0],
            "clockwise": true,
        }),
    )?;
    Ok(())
}

/// 钢制 90° 对焊弯头（GB/T 12459-2025 表 2 长半径 1.5D / 表 5 短半径 1.0D）：
/// 解析圆环回转实体，入口端面贴合 `mount_base` 并沿 `d` 外伸，平滑转弯 90° 朝向容器轴向 `+X`（封头顶点安装时朝径向）。
pub(super) fn build_elbow(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(100.0).round() as u32;
    let spec = crate::standards::data::fittings_safety_data::find_elbow(dn).ok_or_else(|| {
        invalid(
            "dn",
            format!("GB/T 12459-2025 未找到 DN{dn} 对焊弯头（标准覆盖 DN15~DN1500）"),
        )
    })?;

    let radius_kind = input
        .elbow_radius_kind
        .as_deref()
        .unwrap_or("LR")
        .trim()
        .to_ascii_uppercase();
    if radius_kind != "LR" && radius_kind != "SR" {
        return Err(invalid(
            "elbow_radius_kind",
            "弯头曲率半径型式仅支持 LR（长半径 1.5D）或 SR（短半径 1.0D）",
        ));
    }
    let bend_r = if radius_kind == "SR" {
        if spec.short_radius_a_mm <= 0.0 {
            return Err(invalid(
                "elbow_radius_kind",
                format!(
                    "GB/T 12459-2025 表 5 中 DN{} 无短半径（1.0D）规格，请改用长半径 LR",
                    spec.dn_mm
                ),
            ));
        }
        spec.short_radius_a_mm
    } else {
        spec.long_radius_a_mm
    };

    let series = input
        .pipe_series
        .as_deref()
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    if series != "A" && series != "B" {
        return Err(invalid("pipe_series", "钢管外径系列仅支持 A（I 系列）或 B（II 系列）"));
    }
    let pipe_od = if series == "B" {
        if spec.od_series_ii_mm <= 0.0 {
            return Err(invalid(
                "pipe_series",
                format!(
                    "GB/T 12459-2025 中 DN{} 无 B（II）系列外径，请改用 A（I）系列",
                    spec.dn_mm
                ),
            ));
        }
        spec.od_series_ii_mm
    } else {
        spec.od_series_i_mm
    };

    let wall_t = input
        .wall_thickness_mm
        .unwrap_or_else(|| default_elbow_wall_mm(spec.dn_mm));
    if !wall_t.is_finite() || wall_t < 1.5 || wall_t >= pipe_od * 0.4 {
        return Err(invalid(
            "wall_thickness_mm",
            format!(
                "弯头壁厚须在 1.5 ~ {:.1} mm 之间",
                (pipe_od * 0.4).max(2.0)
            ),
        ));
    }

    let r_pipe_out = pipe_od * 0.5;
    let r_pipe_in = (r_pipe_out - wall_t).max(2.0);
    control::progress(
        0.2,
        &format!(
            "创建 90° 对焊弯头 {id}：GB/T 12459-2025 DN{} {radius_kind} R={bend_r:.0}",
            spec.dn_mm
        ),
    );
    let (cid, cname, bname) =
        create_component(&format!("ELBOW_90_{}_DN{}", radius_kind, spec.dn_mm))?;

    // 1) 在 XZ 平面画外圆，绕世界 Z 轴回转 +90°：
    //    θ=0° 时端面中心在 (bend_r, 0, 0)、切向 +Y；θ=90° 时端面中心在 (0, bend_r, 0)、切向 -X。
    let sk_out = format!("Sk_ElbowOut_{cid}");
    sketch_closed_circle_xz(&sk_out, bend_r, r_pipe_out)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_out,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 90.0,
            "profiles": "all",
            "operation": "new",
            "body_name": bname,
        }),
    )?;

    // 2) 非预览模式下，用略超出两端 1° 的解析圆环回转内孔布尔切除，避免端面共面残膜
    if !preview {
        let sk_in = format!("Sk_ElbowIn_{cid}");
        let bore_body = format!("{bname}_bore");
        sketch_closed_circle_xz(&sk_in, bend_r, r_pipe_in)?;
        cmd(
            "solid.revolve",
            json!({
                "sketch": sk_in,
                "axis": { "type": "world", "axis": "Z" },
                "angle": 92.0,
                "profiles": "all",
                "operation": "new",
                "body_name": bore_body,
            }),
        )?;
        cmd(
            "solid.move",
            json!({
                "bodies": [bore_body],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 0.0, 1.0],
                "angle": -1.0,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [bore_body],
                "operation": "cut",
                "keep_tools": false,
            }),
        )?;
    }

    // 3) 刚体变换就位：
    //    先平移 (-bend_r, 0, 0) 使入口中心落于原点、入口切向 +Y、出口切向 -X；
    //    再绕 Y 轴转 180° 使出口切向翻至 +X（入口中心仍在原点、入口切向仍为 +Y）。
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "translate": [-bend_r, 0.0, 0.0],
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "origin": [0.0, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "angle": 180.0,
        }),
    )?;

    if ctx.is_head {
        // 封头顶点：d = [±1, 0, 0]，绕 Z 轴转 ∓90° 使入口切向 +Y 对齐 ±X，再绕 X 轴按方位角定出口方向
        let z_ang = if ctx.d[0] >= 0.0 { -90.0 } else { 90.0 };
        cmd(
            "solid.move",
            json!({
                "bodies": [bname],
                "origin": [0.0, 0.0, 0.0],
                "axis": [0.0, 0.0, 1.0],
                "angle": z_ang,
            }),
        )?;
    }
    if input.angle_deg.abs() > 1e-6 {
        cmd(
            "solid.move",
            json!({
                "bodies": [bname],
                "origin": [0.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "angle": -input.angle_deg,
            }),
        )?;
    }
    cmd(
        "solid.move",
        json!({
            "bodies": [bname],
            "translate": mount_base,
        }),
    )?;

    let grade = params
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("Q345R");
    let rho = catalog::density_kg_m3(grade);
    let mass_kg = elbow_mass_kg(pipe_od, wall_t, bend_r, rho);

    params.insert("standard".into(), json!("GB/T 12459-2025"));
    params.insert("dn".into(), json!(spec.dn_mm));
    params.insert("elbow_radius_kind".into(), json!(radius_kind));
    params.insert("pipe_series".into(), json!(series));
    params.insert("pipe_od_mm".into(), json!(pipe_od));
    params.insert("wall_thickness_mm".into(), json!(wall_t));
    params.insert("bend_radius_mm".into(), json!(bend_r));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!(
            "GB/T 12459-2025 90°E({radius_kind}) DN{} Φ{pipe_od:.1}×{wall_t:.1} R={bend_r:.0}",
            spec.dn_mm
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::{default_elbow_wall_mm, elbow_mass_kg};

    #[test]
    fn elbow_mass_matches_dn100_lr_physical_weight() {
        // DN100 LR: Φ114.3×6.0, R=152.0, 碳钢 ρ=7850 kg/m³ -> 理论净重约 3.83 kg
        let w = elbow_mass_kg(114.3, default_elbow_wall_mm(100), 152.0, 7850.0);
        assert!((w - 3.83).abs() < 0.05, "unexpected DN100 LR elbow mass: {w}");
    }
}
