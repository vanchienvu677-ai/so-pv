//! 腿式支座建造器（NB/T 47065.2-2018 AN/A 角钢、BN/B 钢管、CN/C H型钢）。

use super::helpers::{arc_chord_r, extrude_arc_pad, radial_box_yz};
use super::VerticalSupportCtx;
use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::{json, Map, Value};

pub(super) fn build_leg(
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

    let leg_type = input
        .leg_type
        .as_deref()
        .unwrap_or("BN")
        .trim()
        .to_ascii_uppercase();
    crate::standards::spec::validate_leg_support_spec(&leg_type, di)?;
    let std_leg = catalog::leg_support_dims_for(&leg_type, di);
    let count = input.count.unwrap_or(std_leg.count);
    if !(3..=6).contains(&count) {
        return Err(invalid("count", "支腿数量需在 3 ~ 6 根之间"));
    }
    let leg_od = input.leg_od_mm.unwrap_or(std_leg.pipe_od_mm);
    let leg_len = input.leg_length_mm.unwrap_or(std_leg.max_len_mm);
    let start_ang = input.start_angle_deg.unwrap_or(45.0);
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("-X")
        .to_ascii_uppercase();
    let x0 = if dir == "+X" {
        slot.end_mm() - 250.0
    } else {
        slot.start_mm - leg_len + 250.0
    };
    // A/B/C 为带垫板型，AN/BN/CN 为不带垫板型（NB/T 47065.2 表 1）
    let with_pad = matches!(leg_type.as_str(), "A" | "B" | "C");
    let x_bottom = if dir == "+X" { x0 + leg_len } else { x0 };
    let x_top = if dir == "+X" { x0 } else { x0 + leg_len };
    let x_foot = if dir == "+X" {
        x_bottom - std_leg.base_thk_mm
    } else {
        x_bottom
    };
    control::progress(
        0.2,
        &format!("创建支腿 {id}：{count}×{leg_type} Ø{leg_od:.0}×L{leg_len:.0}"),
    );
    let (comp_id, cname, bname) = create_component(&format!("LEG_{leg_type}_x{count}"))?;

    // 精细化单根种子支腿（NB/T 47065.2-2018：A/AN 45°对称V形角钢、B/BN 空心钢管+圆顶封板、C/CN H型钢 + 底板 + 垫板 + 地脚孔）+ 环形阵列
    let ang = start_ang.rem_euclid(360.0);
    let d = radial_dir(ang);
    let t_dir = [0.0, d[2], -d[1]];
    // 接触圆半径：带弧形垫板型（A/B/C）落在垫板外圆，无垫板型（AN/BN/CN）落在筒体外圆；
    let r_contact = if with_pad { r_out + t_shell } else { r_out };
    let r_leg = if leg_type.starts_with('A') {
        // NB/T 47065.2-2018 图 2/3 A-A 剖面：等边角钢呈 45° 对称 V 形棱背朝外、两翼缘自由端对称贴焊筒壁/垫板
        let half_span = leg_od * std::f64::consts::FRAC_1_SQRT_2;
        arc_chord_r(r_contact, half_span) - 2.0 + half_span * 0.5
    } else if leg_type.starts_with('C') {
        arc_chord_r(r_contact, leg_od * 0.5) - 2.0 + leg_od * 0.5
    } else {
        r_contact + leg_od * 0.5 - 2.0
    };
    if leg_type.starts_with('A') {
        // 45° 对称 V 形等边角钢截面（YZ 平面 6 点闭合多边形，棱背指向 +d，开口朝向 -d 紧贴筒体/垫板）
        let w = leg_od;
        let tw = std_leg.pipe_wall_mm.max(5.0);
        let c45 = std::f64::consts::FRAC_1_SQRT_2;
        let half_span = w * c45;
        let r_tips = arc_chord_r(r_contact, half_span) - 2.0;
        let r_apex = r_tips + half_span;
        let dr_t = tw * c45;
        let pt_rs = |r: f64, s: f64| [d[1] * r + t_dir[1] * s, d[2] * r + t_dir[2] * s];
        let sk_a = format!("Sk_LegA_{comp_id}_0");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk_a }))?;
        cmd(
            "sketch.line",
            json!({
                "points": [
                    pt_rs(r_apex, 0.0),
                    pt_rs(r_tips, -half_span),
                    pt_rs(r_tips - dr_t, -half_span + dr_t),
                    pt_rs(r_apex - 2.0 * dr_t, 0.0),
                    pt_rs(r_tips - dr_t, half_span - dr_t),
                    pt_rs(r_tips, half_span),
                ],
                "closed": true,
            }),
        )?;
        let mut args = json!({
            "sketch": sk_a,
            "distance": leg_len,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        });
        if x0.abs() > 1e-9 {
            args["start_offset"] = json!(x0);
        }
        cmd("solid.extrude", args)?;
    } else if leg_type.starts_with('C') {
        // NB/T 47065.2-2018 表 4：H 型钢 W×W×t1/t2，t1=8 为腹板厚、t2=10/12/14 为翼板厚。
        let w = leg_od;
        let tf = std_leg.flange_thk_mm.max(8.0);
        let tw = std_leg.web_thk_mm.max(6.0);
        radial_box_yz(
            &format!("Sk_LegCF1_{comp_id}_0"),
            r_leg - w * 0.5,
            r_leg + w * 0.5,
            -w * 0.5,
            -w * 0.5 + tf,
            ang,
            x0,
            leg_len,
            "new",
            &bname,
        )?;
        radial_box_yz(
            &format!("Sk_LegCF2_{comp_id}_0"),
            r_leg - w * 0.5,
            r_leg + w * 0.5,
            w * 0.5 - tf,
            w * 0.5,
            ang,
            x0,
            leg_len,
            "join",
            &bname,
        )?;
        radial_box_yz(
            &format!("Sk_LegCW_{comp_id}_0"),
            r_leg - tw * 0.5,
            r_leg + tw * 0.5,
            -w * 0.5 + tf - 1.0,
            w * 0.5 - tf + 1.0,
            ang,
            x0,
            leg_len,
            "join",
            &bname,
        )?;
    } else {
        let base_pt = [x0, d[1] * r_leg, d[2] * r_leg];
        cmd(
            "solid.cylinder",
            json!({
                "radius": leg_od / 2.0,
                "height": leg_len,
                "base": base_pt,
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": (leg_od / 2.0 - std_leg.pipe_wall_mm).max(1.0),
                "height": leg_len + 2.0,
                "base": [x0 - 1.0, d[1] * r_leg, d[2] * r_leg],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }
    if !preview {
        radial_box_yz(
            &format!("Sk_LegFoot_{comp_id}_0"),
            r_leg - std_leg.base_width_mm / 2.0,
            r_leg + std_leg.base_width_mm / 2.0,
            -std_leg.base_width_mm / 2.0,
            std_leg.base_width_mm / 2.0,
            ang,
            x_foot,
            std_leg.base_thk_mm,
            "join",
            &bname,
        )?;
        // NB/T 47065.2-2018 表 2/表 4 与图 4/5/6/7：
        // - A/AN：方形盖板 l×l×3（表 2 边长 l）；
        // - C/CN：矩形盖板 l1×l2×6（表 4）；
        // - B/BN：圆形盖板 周边等宽 40、厚 6（图 4/5）。
        // 所有类型支腿直接满焊于方形底板，不额外加非标 4 块 45° 底板放射三角筋（避免与地脚螺栓孔干涉）。
        let cap_t = std_leg.cover_thk_mm.max(3.0);
        let cap_x = if dir == "+X" { x_top } else { x_top - cap_t };
        if leg_type.starts_with('B') {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": std_leg.cap_width_mm * 0.5,
                    "height": cap_t,
                    "base": [cap_x, d[1] * r_leg, d[2] * r_leg],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "join",
                    "targets": [bname],
                }),
            )?;
        } else if leg_type.starts_with('A') {
            let half = std_leg.cap_width_mm * 0.5;
            radial_box_yz(
                &format!("Sk_LegCap_{comp_id}_0"),
                r_leg - half,
                r_leg + half,
                -half,
                half,
                ang,
                cap_x,
                cap_t,
                "join",
                &bname,
            )?;
        } else {
            radial_box_yz(
                &format!("Sk_LegCap_{comp_id}_0"),
                r_leg - std_leg.cap_width_mm * 0.5,
                r_leg + std_leg.cap_width_mm * 0.5,
                -std_leg.cap_depth_mm * 0.5,
                std_leg.cap_depth_mm * 0.5,
                ang,
                cap_x,
                cap_t,
                "join",
                &bname,
            )?;
        }
        if with_pad {
            let half_ang = (std_leg.wear_w_mm / (2.0 * (r_out + 0.5)))
                .to_degrees()
                .clamp(6.0, 40.0);
            let pad_x = x_top - std_leg.wear_h_mm * 0.5;
            extrude_arc_pad(
                &format!("Sk_LegPad_{comp_id}_0"),
                r_out - 1.0,
                r_out + t_shell,
                ang,
                half_ang,
                pad_x,
                std_leg.wear_h_mm,
                "join",
                &bname,
            )?;
        }
        // NB/T 47065.2-2018 地脚螺栓孔偏置：
        // - CN/C（图 6/7）：2 孔位于腹板内外两侧 r_leg ± L0；
        // - AN/A & BN/B（图 2~5）：1 孔向容器中心线内侧偏置 L0（钳位在底板净宽内，避开支柱）。
        let hole_r = std_leg.bolt_hole_mm / 2.0;
        let max_off = (std_leg.base_width_mm * 0.5 - hole_r - 6.0).max(10.0);
        let l0 = std_leg.bolt_offset_l0_mm.min(max_off);
        let bolt_radii: Vec<f64> = if leg_type.starts_with('C') {
            vec![r_leg - l0, r_leg + l0]
        } else {
            vec![r_leg - l0]
        };
        for r_hole in bolt_radii {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": hole_r,
                    "height": std_leg.base_thk_mm + 20.0,
                    "base": [x_foot - 10.0, d[1] * r_hole, d[2] * r_hole],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }
    }
    let mut extra_bodies: Vec<String> = Vec::new();
    if count > 1 {
        let rep = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [bname],
                "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                "count": count,
                "angle": "360 deg",
                "reversed": true,
                "body_name_template": format!("{bname}_leg{{i}}"),
                "body_name_start": 1,
            }),
        )?;
        if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(n) = v.as_str() {
                    extra_bodies.push(n.to_string());
                }
            }
        }
    }
    params.insert("leg_type".into(), json!(leg_type));
    params.insert("with_pad".into(), json!(with_pad));
    params.insert("count".into(), json!(count));
    params.insert("leg_od_mm".into(), json!(leg_od));
    params.insert("leg_wall_mm".into(), json!(std_leg.pipe_wall_mm));
    if leg_type.starts_with('C') {
        params.insert("section_web_thk_mm".into(), json!(std_leg.web_thk_mm));
        params.insert("section_flange_thk_mm".into(), json!(std_leg.flange_thk_mm));
    }
    params.insert("cover_thk_mm".into(), json!(std_leg.cover_thk_mm));
    params.insert("leg_length_mm".into(), json!(leg_len));
    params.insert("base_width_mm".into(), json!(std_leg.base_width_mm));
    params.insert("base_thk_mm".into(), json!(std_leg.base_thk_mm));
    params.insert("start_angle_deg".into(), json!(start_ang));
    params.insert("standard".into(), json!("NB/T 47065.2-2018"));
    Ok((
        cname,
        bname,
        extra_bodies,
        format!(
            "{count}×{leg_type} Ø{leg_od:.0}×{:.1} L={leg_len:.0}",
            std_leg.pipe_wall_mm
        ),
    ))
}
