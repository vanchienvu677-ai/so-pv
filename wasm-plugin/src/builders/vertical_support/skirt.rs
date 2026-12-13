//! 裙式支座建造器（NB/T 47041-2014，含基础环板、地脚螺栓座盖板与双竖筋、检查孔 SM、排气孔 SV）。

use super::helpers::{arc_chord_r, radial_box_yz_feature};
use super::VerticalSupportCtx;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::{create_component, cut_bolt_circle_pattern};
use crate::store::cmd;
use serde_json::{json, Map, Value};

pub(super) fn build_skirt(
    ctx: &VerticalSupportCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, Vec<String>, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let slot = ctx.slot;
    let di = ctx.di;
    let t_shell = ctx.t_shell;
    let r_out = ctx.r_out;
    let preview = ctx.preview;

    let sk_len = input.skirt_length_mm.unwrap_or(2000.0);
    let sk_thk = input.skirt_thickness_mm.unwrap_or(t_shell.max(12.0));
    let default_bolt_spec = if di <= 1200.0 {
        "M24"
    } else if di <= 1800.0 {
        "M30"
    } else if di <= 2400.0 {
        "M36"
    } else if di <= 3200.0 {
        "M42"
    } else {
        "M48"
    };
    let chair = crate::standards::data::process_rules_data::find_skirt_chair_dim(default_bolt_spec);
    let br_w = input
        .base_ring_width_mm
        .unwrap_or_else(|| chair.map(|c| c.cap_width_d_mm).unwrap_or(180.0));
    let br_t = input
        .base_ring_thickness_mm
        .unwrap_or_else(|| chair.map(|c| c.base_ring_ref_thk_mm).unwrap_or(28.0));
    let n_bolts = input.anchor_bolt_count.unwrap_or(12).clamp(4, 36);
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("-X")
        .to_ascii_uppercase();
    let with_hole = input.with_access_hole.unwrap_or(true);
    if !(300.0..=10000.0).contains(&sk_len) {
        return Err(invalid(
            "skirt_length_mm",
            "裙座高度需在 300 ~ 10000 mm 之间",
        ));
    }
    let x0 = if dir == "+X" {
        slot.end_mm()
    } else {
        slot.start_mm - sk_len
    };
    control::progress(0.2, &format!("创建裙座 {id}：DN{di:.0} × H{sk_len:.0}"));
    let (comp_id, cname, bname) = create_component(&format!("SKIRT_DN{di:.0}"))?;

    // 1) 裙座筒体
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_out,
            "height": sk_len,
            "base": [x0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": (r_out - sk_thk).max(50.0),
            "height": sk_len + 20.0,
            "base": [x0 - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [bname],
        }),
    )?;

    if !preview {
        // 2) 基础环板 + 盖环板（地脚螺栓座）
        let br_x = if dir == "+X" { x0 + sk_len - br_t } else { x0 };
        let r_br_out = r_out + br_w * 0.7;
        let r_br_in = (r_out - sk_thk - br_w * 0.3).max(50.0);
        let br_body = format!("{bname}_base");
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_br_out,
                "height": br_t,
                "base": [br_x, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": br_body,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_br_in,
                "height": br_t + 20.0,
                "base": [br_x - 10.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [br_body],
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [br_body],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 地脚螺栓座盖板与竖筋（按 NB/T 47041-2014 查表高度 A，避免与参数表不一致）
        let chair_h = chair
            .map(|c| c.height_a_mm)
            .unwrap_or(220.0)
            .max(br_t + 60.0);
        let cap_x = if dir == "+X" {
            x0 + sk_len - chair_h
        } else {
            x0 + chair_h - 18.0
        };
        let cap_body = format!("{bname}_cap");
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_br_out,
                "height": 18.0,
                "base": [cap_x, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": cap_body,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_out - 2.0,
                "height": 38.0,
                "base": [cap_x - 10.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [cap_body],
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [cap_body],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 环向均布地脚螺栓孔 + 筋板
        let r_bolt = r_out + br_w * 0.38;
        let rib_x0 = if dir == "+X" {
            x0 + sk_len - chair_h
        } else {
            x0 + br_t - 1.0
        };
        // 地脚螺栓孔：1 次环形切除 + 1 次圆周阵列，替代逐孔切除
        let bolt_hole_r = chair.map(|c| c.bolt_hole_d2_mm * 0.5).unwrap_or(20.0);
        cut_bolt_circle_pattern(
            &bname,
            &format!("SkirtBolt_{comp_id}"),
            [rib_x0 - 20.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            r_bolt,
            bolt_hole_r,
            0.0,
            chair_h + 40.0,
            n_bolts,
            true,
        )?;

        // 螺栓座左右双竖筋（±l3/2，对称夹持每个地脚螺栓孔，NB/T 47041-2014）：
        // 先建 1 组左右双筋，再绕筒体轴线圆周阵列成 n_bolts 组（仅 7 次调用）
        let ang0 = 180.0 / n_bolts as f64;
        let half_span = chair.map(|c| c.rib_clear_span_l3_mm * 0.5).unwrap_or(35.0);
        let rib_t = chair.map(|c| c.rib_thickness_mm).unwrap_or(12.0);
        let r_rib_in = (arc_chord_r(r_out, half_span + rib_t) - 3.0).max(r_out - sk_thk + 1.0);
        let rib_l = radial_box_yz_feature(
            &format!("Sk_SkirtRibL_{comp_id}_0"),
            r_rib_in,
            r_br_out - 2.0,
            -(half_span + rib_t),
            -half_span,
            ang0,
            rib_x0,
            chair_h - br_t,
            "join",
            &bname,
        )?;
        let rib_r = radial_box_yz_feature(
            &format!("Sk_SkirtRibR_{comp_id}_0"),
            r_rib_in,
            r_br_out - 2.0,
            half_span,
            half_span + rib_t,
            ang0,
            rib_x0,
            chair_h - br_t,
            "join",
            &bname,
        )?;
        if n_bolts > 1 {
            cmd(
                "solid.pattern.circular",
                json!({
                    "features": [rib_l, rib_r],
                    "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                    "count": n_bolts,
                    "angle": "360 deg",
                }),
            )?;
        }

        // 3) 检查孔 SM（DN500 + 焊制加强套管，NB/T 47041-2014）与顶部 2×Ø80 排气孔 SV
        if with_hole && sk_len >= 900.0 {
            let hole_x = x0 + sk_len * 0.5;
            let sm_r_in = 250.0;
            let sm_wall = sk_thk.max(12.0);
            let sm_len: f64 = 160.0;
            let sm_r_out = (sm_r_in + sm_wall).min(r_out * 0.98);
            let sm_sag = r_out - (r_out * r_out - sm_r_out * sm_r_out).max(0.0).sqrt();
            let sm_in = (sm_len * 0.5).max(sm_sag + sk_thk + 10.0);
            let sm_collar = format!("{bname}_sm");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": sm_r_in + sm_wall,
                    "height": sm_in + sm_len * 0.5,
                    "base": [hole_x, r_out - sm_in, 0.0],
                    "axis": [0.0, 1.0, 0.0],
                    "operation": "new",
                    "body_name": sm_collar,
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": bname,
                    "tools": [sm_collar],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": sm_r_in,
                    "height": r_out * 1.6,
                    "base": [hole_x, 0.0, 0.0],
                    "axis": [0.0, 1.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            // 排气孔 SV（距顶部切线 200 mm，0°/180° 穿透）
            let sv_x = if dir == "+X" {
                x0 + 200.0
            } else {
                x0 + sk_len - 200.0
            };
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 40.0,
                    "height": r_out * 2.4,
                    "base": [sv_x, -r_out * 1.2, 0.0],
                    "axis": [0.0, 1.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }
    }
    params.insert("skirt_length_mm".into(), json!(sk_len));
    params.insert("skirt_thickness_mm".into(), json!(sk_thk));
    params.insert("base_ring_width_mm".into(), json!(br_w));
    params.insert("base_ring_thickness_mm".into(), json!(br_t));
    params.insert("anchor_bolt_count".into(), json!(n_bolts));
    if let Some(ch) = chair {
        params.insert("anchor_bolt_spec".into(), json!(ch.bolt_spec));
        params.insert("chair_height_mm".into(), json!(ch.height_a_mm));
    }
    params.insert("direction".into(), json!(dir));
    params.insert("with_access_hole".into(), json!(with_hole));
    params.insert("standard".into(), json!("NB/T 47041-2014"));
    Ok((
        cname,
        bname,
        Vec::new(),
        format!("裙座 H={sk_len:.0}×δ{sk_thk:.0} ({n_bolts}螺栓)"),
    ))
}
