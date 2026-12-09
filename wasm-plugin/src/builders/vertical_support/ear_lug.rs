//! 耳式支座建造器（NB/T 47065.3-2018 A1~A8 / B1~B8 / C1~C8）。

use super::helpers::{extrude_arc_pad, radial_box_yz};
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
) -> Result<(String, String, String), PluginError> {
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

    // 精细化单组种子耳座（底板 + 贴壁垫板 + 左右双筋板 + 盖板 + 地脚螺栓孔）+ solid.pattern.circular 环形阵列（56~112次→~16次）
    let ang = start_ang.rem_euclid(360.0);
    let hw = dims.base_width_mm / 2.0;
    // 1) 底板（b1 × l1 × δ1）
    radial_box_yz(
        &format!("Sk_EarBase_{comp_id}_0"),
        r_out + dims.pad_thk_mm - 2.0,
        r_out + dims.pad_thk_mm + dims.base_depth_mm,
        -hw,
        hw,
        ang,
        x_abs - dims.base_thk_mm / 2.0,
        dims.base_thk_mm,
        "new",
        &bname,
    )?;
    if !preview {
        // 2) 弧形贴壁垫板（b3 × l3 × δ3，贴合筒体外圆避免两侧月牙缝）
        let pad_half_ang = (dims.pad_width_mm / (2.0 * (r_out + 0.5)))
            .to_degrees()
            .clamp(5.0, 45.0);
        extrude_arc_pad(
            &format!("Sk_EarPad_{comp_id}_0"),
            r_out - 2.0,
            r_out + dims.pad_thk_mm,
            ang,
            pad_half_ang,
            x_abs - dims.base_thk_mm / 2.0 - 30.0,
            dims.pad_height_mm,
            "join",
            &bname,
        )?;
        // 3) 左右双筋板（l2 × δ2 × H）
        let web_offset = hw * 0.62;
        for (side_idx, s_center) in [-web_offset, web_offset].iter().enumerate() {
            radial_box_yz(
                &format!("Sk_EarWeb_{comp_id}_0_{side_idx}"),
                r_out + dims.pad_thk_mm - 2.0,
                r_out + dims.pad_thk_mm + dims.web_depth_mm.min(dims.base_depth_mm),
                s_center - dims.web_thk_mm / 2.0,
                s_center + dims.web_thk_mm / 2.0,
                ang,
                x_abs + dims.base_thk_mm / 2.0 - 1.0,
                dims.height_mm - dims.base_thk_mm,
                "join",
                &bname,
            )?;
        }
        // 4) 盖板（6~8 号或 C 型，b4 × δ4）
        if dims.cover_thk_mm > 0.0 {
            radial_box_yz(
                &format!("Sk_EarCover_{comp_id}_0"),
                r_out + dims.pad_thk_mm + dims.base_depth_mm - dims.cover_width_mm,
                r_out + dims.pad_thk_mm + dims.base_depth_mm,
                -hw,
                hw,
                ang,
                x_abs + dims.height_mm - dims.base_thk_mm / 2.0 - dims.cover_thk_mm,
                dims.cover_thk_mm,
                "join",
                &bname,
            )?;
        }
        // 5) 底板地脚螺栓孔（s1；双孔时 ±c/2）
        let d = radial_dir(ang);
        let t_dir = [0.0, d[2], -d[1]];
        let r_hole = r_out + dims.pad_thk_mm + dims.base_depth_mm - dims.bolt_radial_offset_mm;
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
        // 6) 环形阵列其余 (count - 1) 组耳座并合并为单实体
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
            let mut tools: Vec<String> = Vec::new();
            if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(n) = v.as_str() {
                        tools.push(n.to_string());
                    }
                }
            }
            if !tools.is_empty() {
                let _ = cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": tools,
                        "operation": "join",
                        "keep_tools": false,
                    }),
                );
            }
        }
    }
    params.insert("ear_model".into(), json!(model));
    params.insert("count".into(), json!(count));
    params.insert("start_angle_deg".into(), json!(start_ang));
    params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
    params.insert("standard".into(), json!("NB/T 47065.3-2018"));
    Ok((cname, bname, format!("{count}×{model}")))
}
