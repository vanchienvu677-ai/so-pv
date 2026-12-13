//! 刚性环支座建造器（NB/T 47065.5-2018 A/B 型）。

use super::helpers::{arc_chord_r, extrude_radial_trapezoid_web, radial_box_yz};
use super::VerticalSupportCtx;
use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::core::cad_ops::create_component;
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::{json, Map, Value};

pub(super) fn build_rigid_ring(
    ctx: &VerticalSupportCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, Vec<String>, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let di = ctx.di;
    let r_out = ctx.r_out;
    let x_abs = ctx.x_abs;
    let preview = ctx.preview;

    let series = input
        .ring_series
        .as_deref()
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    crate::standards::spec::validate_rigid_ring_di(di)?;
    let dims = catalog::ring_support_dims(&series, di);
    let start_ang = input.start_angle_deg.unwrap_or(45.0);
    control::progress(
        0.2,
        &format!("创建刚性环支座 {id}：{}-DN{:.0}", dims.series, dims.di_mm),
    );
    let (comp_id, cname, bname) =
        create_component(&format!("RIGID_RING_{}_DN{:.0}", dims.series, dims.di_mm))?;

    let r_ring_out = r_out + dims.ring_width_mm;
    let x_bot = x_abs - dims.height_h_mm * 0.5;
    let x_top = x_abs + dims.height_h_mm * 0.5 - dims.ring_thk_mm;

    // 底环
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_ring_out,
            "height": dims.ring_thk_mm,
            "base": [x_bot, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": r_out - 2.0,
            "height": dims.ring_thk_mm + 20.0,
            "base": [x_bot - 10.0, 0.0, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "cut",
            "targets": [bname],
        }),
    )?;

    if !preview {
        // 顶环
        let top_b = format!("{bname}_top");
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_ring_out,
                "height": dims.ring_thk_mm,
                "base": [x_top, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": top_b,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_out - 2.0,
                "height": dims.ring_thk_mm + 20.0,
                "base": [x_top - 10.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [top_b],
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [top_b],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 环向均布支耳：环形筋 + 竖向支耳板 + 支耳底板 + 地脚螺栓孔
        let ear_len = (dims.ring_width_mm * 0.95).max(130.0);
        let ear_w = (dims.bolt_dia_mm as f64 * 4.6).max(160.0);
        let ear_t = (dims.ring_thk_mm * 0.9).max(20.0);
        let ear_bp_t = (dims.ring_thk_mm * 0.8).max(18.0);
        let x_ear = x_bot - ear_bp_t;
        // 精细化单组刚性环支耳种子 + solid.pattern.circular 环形阵列（~75次→~20次）
        if dims.ear_count > 0 {
            let ang = start_ang.rem_euclid(360.0);
            let d = radial_dir(ang);
            let ear_seed = format!("{bname}_ear0");
            let r_ear_base_in = (arc_chord_r(r_ring_out, ear_w * 0.5) - 10.0)
                .min(r_ring_out - 30.0)
                .max(r_out);
            radial_box_yz(
                &format!("Sk_RREarBase_{comp_id}_0"),
                r_ear_base_in,
                r_ring_out + ear_len,
                -ear_w * 0.5,
                ear_w * 0.5,
                ang,
                x_ear,
                ear_bp_t,
                "new",
                &ear_seed,
            )?;
            // 环向筋间距随支耳宽 ear_w 参数化缩放（取代旧硬编码 ±70），内缘按外侧面弦高贴合筒体
            let ring_rib_off = (ear_w * 0.40).clamp(45.0, 110.0);
            let r_ring_rib_in = arc_chord_r(r_out, ring_rib_off + dims.ring_thk_mm * 0.5) - 3.0;
            for (side_idx, s_off) in [-ring_rib_off, ring_rib_off].iter().enumerate() {
                radial_box_yz(
                    &format!("Sk_RRRib_{comp_id}_0_{side_idx}"),
                    r_ring_rib_in,
                    r_ring_out - 2.0,
                    s_off - dims.ring_thk_mm * 0.5,
                    s_off + dims.ring_thk_mm * 0.5,
                    ang,
                    x_bot + dims.ring_thk_mm - 1.0,
                    dims.height_h_mm - 2.0 * dims.ring_thk_mm + 2.0,
                    "join",
                    &ear_seed,
                )?;
            }
            // 主支耳竖板与两侧加强斜肋采用斜切直角梯形，斜肋紧贴主竖板并按弦高嵌入环壁外圆
            let r_ear_web_in = arc_chord_r(r_ring_out, ear_t * 0.5) - 10.0;
            extrude_radial_trapezoid_web(
                &format!("Sk_RREarWeb_{comp_id}_0"),
                ang,
                0.0,
                r_ear_web_in,
                r_ring_out + ear_len * 0.85,
                r_ring_out + ear_len * 0.42,
                x_bot,
                x_bot + dims.height_h_mm * 0.68,
                ear_t,
                "join",
                &ear_seed,
            )?;
            let gusset_t = 12.0;
            let gusset_abs_s = ear_t * 0.5 + gusset_t * 0.5 - 1.0;
            let r_gusset_in = arc_chord_r(r_ring_out, gusset_abs_s + gusset_t * 0.5) - 6.0;
            for (side_idx, s_off) in [-1.0_f64, 1.0].iter().enumerate() {
                let s_c = s_off * gusset_abs_s;
                extrude_radial_trapezoid_web(
                    &format!("Sk_RREarGusset_{comp_id}_0_{side_idx}"),
                    ang,
                    s_c,
                    r_gusset_in,
                    r_ring_out + ear_len * 0.58,
                    r_ring_out + ear_len * 0.25,
                    x_bot,
                    x_bot + dims.height_h_mm * 0.40,
                    gusset_t,
                    "join",
                    &ear_seed,
                )?;
            }
            for &s_off in &[-ear_w * 0.28_f64, ear_w * 0.28] {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dims.bolt_dia_mm as f64 * 0.5 + 1.5,
                        "height": ear_bp_t + 20.0,
                        "base": [
                            x_ear - 10.0,
                            d[1] * (r_ring_out + ear_len * 0.66) - d[2] * s_off,
                            d[2] * (r_ring_out + ear_len * 0.66) + d[1] * s_off,
                        ],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [ear_seed],
                    }),
                )?;
            }
            let mut rr_tools = vec![ear_seed.clone()];
            if dims.ear_count > 1 {
                if let Ok(rep) = cmd(
                    "solid.pattern.circular",
                    json!({
                        "bodies": [ear_seed],
                        "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                        "count": dims.ear_count,
                        "angle": "360 deg",
                        "reversed": true,
                        "body_name_template": format!("{bname}_ear{{i}}"),
                        "body_name_start": 1,
                    }),
                ) {
                    if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(n) = v.as_str() {
                                rr_tools.push(n.to_string());
                            }
                        }
                    }
                }
            }
            let _ = cmd(
                "solid.combine",
                json!({
                    "target": bname,
                    "tools": rr_tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            );
        }
    }

    params.insert("ring_series".into(), json!(dims.series));
    params.insert("ear_count".into(), json!(dims.ear_count));
    params.insert("height_mm".into(), json!(dims.height_h_mm));
    params.insert("ring_width_mm".into(), json!(dims.ring_width_mm));
    params.insert("bolt_dia_mm".into(), json!(dims.bolt_dia_mm));
    params.insert("mass_kg".into(), json!(dims.mass_kg));
    params.insert("standard".into(), json!("NB/T 47065.5-2018"));
    Ok((
        cname,
        bname,
        Vec::new(),
        format!(
            "刚性环 {}{:.0} ({}支耳 M{})",
            dims.series, dims.di_mm, dims.ear_count, dims.bolt_dia_mm
        ),
    ))
}
