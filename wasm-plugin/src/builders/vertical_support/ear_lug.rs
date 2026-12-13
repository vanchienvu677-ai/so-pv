//! 耳式支座建造器（NB/T 47065.3-2018 A1~A8 / B1~B8 / C1~C8）。

use super::helpers::{
    arc_chord_r, cut_pad_vent_hole, extrude_arc_pad, extrude_radial_trapezoid_web, radial_box_yz,
};
use super::VerticalSupportCtx;
use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::{json, Map, Value};

pub(super) fn build_ear_lug(
    ctx: &VerticalSupportCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, Vec<String>, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let r_out = ctx.r_out;
    let x_abs = ctx.x_abs;
    let preview = ctx.preview;

    let model = input
        .ear_model
        .as_deref()
        .unwrap_or("B6")
        .trim()
        .to_ascii_uppercase();
    crate::standards::spec::validate_ear_lug_model(&model)?;
    let count = input.count.unwrap_or(4);
    if !(2..=8).contains(&count) {
        return Err(invalid("count", "耳式支座数量需在 2 ~ 8 个之间"));
    }
    let start_ang = input.start_angle_deg.unwrap_or(45.0);
    let dims = catalog::ear_lug_dims(&model);
    control::progress(0.2, &format!("创建耳式支座 {id}：{count}×{model}"));
    let (comp_id, cname, bname) = create_component(&format!("EAR_{model}_x{count}"))?;

    // 精细化单组种子耳座（加长保温悬臂底板 + 弧形垫板与Ø8通气孔 + 斜切梯形双筋板 + 盖板 + 地脚孔）+ solid.pattern.circular 环形阵列
    let ang = start_ang.rem_euclid(360.0);
    let hw = dims.base_width_mm / 2.0;
    let r_pad_out = r_out + dims.pad_thk_mm;
    // l2（web_depth_mm）为垫板外表面起算总外伸长；底板（b1=base_depth_mm）靠外端布置，自动保留 B/C 型保温隔热悬臂间隙 (l2 - b1)。
    let r_tip = r_pad_out + dims.web_depth_mm.max(dims.base_depth_mm);
    let r_base_chord_in = arc_chord_r(r_pad_out, hw) - 3.0;
    let r_base_in = if dims.web_depth_mm <= dims.base_depth_mm + 1e-6 {
        r_base_chord_in
    } else {
        (r_tip - dims.base_depth_mm).max(r_base_chord_in)
    };
    // 1) 底板（l1 × b1 × δ1）
    radial_box_yz(
        &format!("Sk_EarBase_{comp_id}_0"),
        r_base_in,
        r_tip,
        -hw,
        hw,
        ang,
        x_abs - dims.base_thk_mm / 2.0,
        dims.base_thk_mm,
        "new",
        &bname,
    )?;
    let mut extra_bodies: Vec<String> = Vec::new();
    if !preview {
        // 2) 先建左右双斜切梯形筋板（NB/T 47065.3-2018 图 1~图 3）：
        // 外侧斜边自底板外端 r_tip 斜收至顶部宽度 b4（紧贴垫板外侧），彻底敞开地脚螺栓孔上方扳手空间。
        let web_offset = (dims.web_spacing_mm * 0.5).clamp(20.0, hw - dims.web_thk_mm * 0.5);
        let web_x_bot = x_abs + dims.base_thk_mm / 2.0 - 1.0;
        let web_x_top = x_abs + dims.height_mm - dims.base_thk_mm / 2.0;
        let r_hole = r_tip - dims.bolt_radial_offset_mm;
        let b4_w = if dims.cover_width_mm > 1.0 {
            dims.cover_width_mm
        } else {
            (dims.web_depth_mm * 0.42).max(55.0)
        };
        let r_web_top_max = (r_hole - dims.bolt_hole_mm * 0.65 - 12.0).max(r_pad_out + 40.0);
        let r_web_top = (r_pad_out + b4_w)
            .min(r_web_top_max)
            .min(r_tip - 20.0)
            .max(r_pad_out + 35.0);
        let r_web_in = arc_chord_r(r_pad_out, web_offset + dims.web_thk_mm * 0.5) - 3.0;
        for (side_idx, s_center) in [-web_offset, web_offset].iter().enumerate() {
            extrude_radial_trapezoid_web(
                &format!("Sk_EarWeb_{comp_id}_0_{side_idx}"),
                ang,
                *s_center,
                r_web_in,
                r_tip,
                r_web_top,
                web_x_bot,
                web_x_top,
                dims.web_thk_mm,
                "join",
                &bname,
            )?;
        }
        // 3) 盖板（6~8 号或 C 型，l1 × b4 × δ4，紧贴垫板外侧叠焊于筋板顶缘，不遮挡地脚螺栓孔）
        if dims.cover_thk_mm > 0.0 {
            let r_cov_in = arc_chord_r(r_pad_out, hw) - 2.0;
            radial_box_yz(
                &format!("Sk_EarCover_{comp_id}_0"),
                r_cov_in,
                r_web_top,
                -hw,
                hw,
                ang,
                web_x_top - dims.cover_thk_mm,
                dims.cover_thk_mm,
                "join",
                &bname,
            )?;
        }
        // 4) 弧形贴壁垫板（b3 × l3 × δ3）：按标准图令垫板顶部高出筋板顶面 e，底部自动覆盖底板下沿 + Ø8 通气孔
        let pad_half_ang = (dims.pad_width_mm / (2.0 * (r_out + 0.5)))
            .to_degrees()
            .clamp(5.0, 45.0);
        let top_e = dims.cover_e_mm.max(30.0);
        let pad_top_x = web_x_top + top_e;
        let x_pad_start = (pad_top_x - dims.pad_height_mm).min(x_abs - dims.base_thk_mm * 0.5 - 15.0);
        let pad_total_h = (pad_top_x - x_pad_start).max(dims.pad_height_mm);
        extrude_arc_pad(
            &format!("Sk_EarPad_{comp_id}_0"),
            r_out - 2.0,
            r_pad_out,
            ang,
            pad_half_ang,
            x_pad_start,
            pad_total_h,
            "join",
            &bname,
        )?;
        cut_pad_vent_hole(
            &bname,
            ang,
            pad_top_x - 14.0,
            r_out,
            dims.pad_thk_mm,
        )?;
        // 5) 底板地脚螺栓孔（距底板外端 s1；双孔时 ±c/2）
        let d = radial_dir(ang);
        let t_dir = [0.0, d[2], -d[1]];
        let offsets: Vec<f64> = if dims.bolt_pitch_mm > 1.0 {
            vec![-dims.bolt_pitch_mm / 2.0, dims.bolt_pitch_mm / 2.0]
        } else {
            vec![0.0]
        };
        for s_off in offsets {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dims.bolt_hole_mm / 2.0,
                    "height": dims.base_thk_mm + 30.0,
                    "base": [
                        x_abs - dims.base_thk_mm / 2.0 - 15.0,
                        d[1] * r_hole + t_dir[1] * s_off,
                        d[2] * r_hole + t_dir[2] * s_off,
                    ],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
        }
        // 6) 环形阵列其余 (count - 1) 组独立耳座（保持各支座单连通，不强行合成不相连多壳体）
        if count > 1 {
            let rep = cmd(
                "solid.pattern.circular",
                json!({
                    "bodies": [bname],
                    "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                    "count": count,
                    "angle": "360 deg",
                    "reversed": true,
                    "body_name_template": format!("{bname}_ear{{i}}"),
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
    }
    params.insert("ear_model".into(), json!(model));
    params.insert("count".into(), json!(count));
    params.insert("start_angle_deg".into(), json!(start_ang));
    params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
    params.insert("standard".into(), json!("NB/T 47065.3-2018"));
    Ok((cname, bname, extra_bodies, format!("{count}×{model}")))
}
