//! 安全附件建造器：弹簧安全阀（GB/T 12243-2021）、呼吸阀（SY/T 0511.1-2010）、阻火器（GB/T 13347-2010）。

use super::helpers::{add_flange_fasteners_and_gasket, cut_bolt_ring};
use super::AccessoryCtx;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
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
    let in_r = (sv.inlet_dn_mm as f64 * 0.55).max(18.0);
    let out_r = (sv.outlet_dn_mm as f64 * 0.55).max(24.0);
    let flg_in_r = (sv.inlet_dn_mm as f64 * 1.1 + 35.0).min(170.0);
    let flg_out_r = (sv.outlet_dn_mm as f64 * 1.05 + 35.0).min(195.0);
    // 入口法兰 + 入口颈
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
            json!({ "radius": flg_in_r, "height": 20.0, "base": mount_base, "axis": d, "operation": "new", "body_name": flg_in }),
        )?;
        // 上阀盖弹簧筒
        let bonnet = format!("{bname}_bonnet");
        let bonnet_h = (sv.inlet_to_center_mm * 1.45).max(160.0);
        cmd(
            "solid.cylinder",
            json!({ "radius": in_r * 1.25, "height": bonnet_h, "base": pt(sv.inlet_to_center_mm - 10.0), "axis": d, "operation": "new", "body_name": bonnet }),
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
        // 阀座、阀瓣、阀杆、弹簧、杠杆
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
        // 侧出口管 + 出口法兰（沿 u 方向）
        let c_pt = pt(sv.inlet_to_center_mm);
        let out_pipe = format!("{bname}_out");
        cmd(
            "solid.cylinder",
            json!({ "radius": out_r, "height": sv.outlet_to_center_mm, "base": c_pt, "axis": u, "operation": "new", "body_name": out_pipe }),
        )?;
        let out_end = [
            c_pt[0] + u[0] * (sv.outlet_to_center_mm - 20.0),
            c_pt[1] + u[1] * (sv.outlet_to_center_mm - 20.0),
            c_pt[2] + u[2] * (sv.outlet_to_center_mm - 20.0),
        ];
        let flg_out = format!("{bname}_fout");
        cmd(
            "solid.cylinder",
            json!({ "radius": flg_out_r, "height": 20.0, "base": out_end, "axis": u, "operation": "new", "body_name": flg_out }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [flg_in, bonnet, out_pipe, flg_out, seat, disc, stem, spring, lever],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 入口通道与出口通道
        cmd(
            "solid.cylinder",
            json!({
                "radius": in_r * 0.72,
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
                "radius": out_r * 0.72,
                "height": sv.outlet_to_center_mm + 4.0,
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
        let n_in = if sv.inlet_dn_mm >= 100 { 8 } else { 4 };
        let hr_in = if sv.inlet_dn_mm >= 50 { 9.0 } else { 7.0 };
        cut_bolt_ring(
            &bname,
            "svin",
            mount_base,
            d,
            u,
            v,
            flg_in_r * 0.76,
            hr_in,
            n_in,
            20.0,
        )?;
        add_flange_fasteners_and_gasket(
            &bname,
            "svin",
            mount_base,
            d,
            u,
            v,
            flg_in_r * 0.62,
            in_r * 0.72,
            flg_in_r * 0.76,
            hr_in,
            n_in,
            20.0,
        )?;
        let n_out = if sv.outlet_dn_mm >= 100 { 8 } else { 4 };
        let hr_out = if sv.outlet_dn_mm >= 50 { 9.0 } else { 7.0 };
        cut_bolt_ring(
            &bname,
            "svout",
            out_end,
            u,
            d,
            v,
            flg_out_r * 0.76,
            hr_out,
            n_out,
            20.0,
        )?;
        add_flange_fasteners_and_gasket(
            &bname,
            "svout",
            out_end,
            u,
            d,
            v,
            flg_out_r * 0.62,
            out_r * 0.72,
            flg_out_r * 0.76,
            hr_out,
            n_out,
            20.0,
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
    let flg_r = (rec.dn_mm as f64 * 0.95 + 40.0).min(rec.outer_dia_mm * 0.5);
    let pt = |dist: f64| {
        [
            mount_base[0] + d[0] * dist,
            mount_base[1] + d[1] * dist,
            mount_base[2] + d[2] * dist,
        ]
    };
    // 底部法兰
    cmd(
        "solid.cylinder",
        json!({ "radius": flg_r, "height": 22.0, "base": mount_base, "axis": d, "operation": "new", "body_name": bname }),
    )?;
    if !preview {
        let mut tools = Vec::new();
        if is_br {
            // 阀体 + 顶部防雨帽
            let body_h = (rec.total_height_mm - 52.0).max(120.0);
            let vb = format!("{bname}_vb");
            cmd(
                "solid.cylinder",
                json!({ "radius": rec.outer_dia_mm * 0.36, "height": body_h, "base": pt(20.0), "axis": d, "operation": "new", "body_name": vb }),
            )?;
            tools.push(vb);
            let cap = format!("{bname}_cap");
            cmd(
                "solid.cylinder",
                json!({ "radius": rec.outer_dia_mm * 0.5, "height": 34.0, "base": pt(rec.total_height_mm - 34.0), "axis": d, "operation": "new", "body_name": cap }),
            )?;
            tools.push(cap);
        } else {
            // 阻火芯壳体 + 顶部法兰
            let core_h = (rec.total_height_mm - 44.0).max(80.0);
            let core = format!("{bname}_core");
            cmd(
                "solid.cylinder",
                json!({ "radius": rec.outer_dia_mm * 0.5, "height": core_h, "base": pt(20.0), "axis": d, "operation": "new", "body_name": core }),
            )?;
            tools.push(core);
            let top_f = format!("{bname}_topf");
            cmd(
                "solid.cylinder",
                json!({ "radius": flg_r, "height": 22.0, "base": pt(rec.total_height_mm - 22.0), "axis": d, "operation": "new", "body_name": top_f }),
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
        let n_b = if rec.dn_mm >= 100 { 8 } else { 4 };
        let hr_b = if rec.dn_mm >= 50 { 9.0 } else { 7.0 };
        let bore_r = (rec.dn_mm as f64 * 0.45).max(16.0);
        cut_bolt_ring(
            &bname,
            "bot",
            mount_base,
            d,
            u,
            v,
            flg_r * 0.78,
            hr_b,
            n_b,
            22.0,
        )?;
        add_flange_fasteners_and_gasket(
            &bname,
            "bot",
            mount_base,
            d,
            u,
            v,
            flg_r * 0.64,
            bore_r,
            flg_r * 0.78,
            hr_b,
            n_b,
            22.0,
        )?;
        if !is_br {
            let top_p = pt(rec.total_height_mm - 22.0);
            cut_bolt_ring(
                &bname,
                "top",
                top_p,
                d,
                u,
                v,
                flg_r * 0.78,
                hr_b,
                n_b,
                22.0,
            )?;
            add_flange_fasteners_and_gasket(
                &bname,
                "top",
                top_p,
                d,
                u,
                v,
                flg_r * 0.64,
                bore_r,
                flg_r * 0.78,
                hr_b,
                n_b,
                22.0,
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
