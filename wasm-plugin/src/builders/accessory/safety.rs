//! 安全附件建造器：弹簧安全阀（GB/T 12243-2021）、呼吸阀（SY/T 0511.1-2010）、阻火器（GB/T 13347-2010）。

use super::helpers::{add_flange_fasteners_and_gasket, cut_bolt_ring};
use super::AccessoryCtx;
use crate::catalog;
use crate::core::cad_ops::{annular_ring_op, create_component};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store::cmd;
use serde_json::{json, Map, Value};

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
        // 阀盖内腔（弹簧室），保留顶部 20 mm 壁厚
        cmd(
            "solid.cylinder",
            json!({
                "radius": in_r * 1.02,
                "height": bonnet_h - 20.0,
                "base": pt(sv.inlet_to_center_mm - 9.0),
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
        add_flange_fasteners_and_gasket(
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
        add_flange_fasteners_and_gasket(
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
        add_flange_fasteners_and_gasket(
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
        if !is_br {
            let top_p = pt(rec.total_height_mm - flg_t);
            cut_bolt_ring(&bname, "top", top_p, d, u, v, bc_r, hr_b, n_b, flg_t)?;
            add_flange_fasteners_and_gasket(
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
