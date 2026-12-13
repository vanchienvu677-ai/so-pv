//! 支承式支座建造器（NB/T 47065.4-2018 A1~A6 钢板焊制 / B1~B8 钢管焊制）。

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

pub(super) fn build_bracket(
    ctx: &VerticalSupportCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, Vec<String>, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let slot = ctx.slot;
    let di = ctx.di;
    let r_out = ctx.r_out;
    let preview = ctx.preview;

    let model = input
        .bracket_model
        .as_deref()
        .or(input.ear_model.as_deref())
        .unwrap_or("A")
        .trim()
        .to_ascii_uppercase();
    crate::standards::spec::validate_bracket_model(&model)?;
    let count = input.count.unwrap_or(4);
    if !(2..=8).contains(&count) {
        return Err(invalid("count", "支承式支座数量需在 2 ~ 8 个之间"));
    }
    let start_ang = input.start_angle_deg.unwrap_or(45.0);
    let dir = input
        .direction
        .as_deref()
        .unwrap_or("-X")
        .to_ascii_uppercase();
    let dims = catalog::bracket_support_dims(&model, di);
    let x_foot = if dir == "+X" {
        slot.end_mm() + dims.height_mm - dims.base_thk_mm
    } else {
        slot.start_mm - dims.height_mm
    };
    let x_col0 = if dir == "+X" {
        slot.end_mm()
    } else {
        x_foot + dims.base_thk_mm
    };
    let col_h = (dims.height_mm - dims.base_thk_mm).max(80.0);
    let x_pad = if dir == "+X" {
        slot.end_mm() - dims.pad_h_mm
    } else {
        slot.start_mm
    };
    control::progress(0.2, &format!("创建支承式支座 {id}：{count}×{model}"));
    let (comp_id, cname, bname) = create_component(&format!("BRACKET_{model}_x{count}"))?;

    // 精细化单组种子支承式支座 + solid.pattern.circular 环形阵列（~80次→~18次）
    let ang = start_ang.rem_euclid(360.0);
    let d = radial_dir(ang);
    let t_dir = [0.0, d[2], -d[1]];
    let hb = dims.base_b_mm * 0.5;
    let hl = dims.base_l_mm * 0.5;
    let r_center = r_out + hl - 2.0;
    if dims.is_pipe {
        // NB/T 47065.4-2018 图 3：B 型钢管支座底板为旋转 45° 的正方形 b×b（对角线沿径向/切向，容纳 2-φd5）。
        let diag = dims.base_b_mm * std::f64::consts::FRAC_1_SQRT_2;
        let pt = |r: f64, s: f64| [d[1] * r + t_dir[1] * s, d[2] * r + t_dir[2] * s];
        let sk_base = format!("Sk_BrkBase_{comp_id}_0");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk_base }))?;
        cmd(
            "sketch.line",
            json!({
                "points": [
                    pt(r_center - diag, 0.0),
                    pt(r_center, -diag),
                    pt(r_center + diag, 0.0),
                    pt(r_center, diag),
                ],
                "closed": true,
            }),
        )?;
        let mut args = json!({
            "sketch": sk_base,
            "distance": dims.base_thk_mm,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        });
        if x_foot.abs() > 1e-9 {
            args["start_offset"] = json!(x_foot);
        }
        cmd("solid.extrude", args)?;
    } else {
        radial_box_yz(
            &format!("Sk_BrkBase_{comp_id}_0"),
            r_center - hl,
            r_center + hl,
            -hb,
            hb,
            ang,
            x_foot,
            dims.base_thk_mm,
            "new",
            &bname,
        )?;
    }
    if !preview {
        let cap_t = (dims.base_thk_mm * 0.8).max(10.0);
        let cap_x = if dir == "+X" {
            slot.end_mm() - 2.0
        } else {
            slot.start_mm - cap_t + 2.0
        };
        let r_pad_out = r_out + dims.pad_thk_mm;
        if dims.is_pipe {
            let col_name = format!("{bname}_col_0");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dims.col_od_mm * 0.5,
                    "height": col_h + 6.0,
                    "base": [x_col0 - 3.0, d[1] * r_center, d[2] * r_center],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": col_name,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": (dims.col_od_mm * 0.5 - dims.web_thk_mm).max(1.0),
                    "height": col_h + 8.0,
                    "base": [x_col0 - 4.0, d[1] * r_center, d[2] * r_center],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [col_name],
                }),
            )?;
            // NB/T 47065.4-2018 图 3：B 型钢管顶部圆形承压垫板 Ød3 × δ3（非方形大托盘）
            let cap_r = (dims.pad_w_mm * 0.5).max(dims.col_od_mm * 0.5 + 14.0);
            let cap_plate = format!("{bname}_cap_0");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": cap_r,
                    "height": dims.pad_thk_mm.max(10.0),
                    "base": [cap_x, d[1] * r_center, d[2] * r_center],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": cap_plate,
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": bname,
                    "tools": [col_name, cap_plate],
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;
        } else {
            // NB/T 47065.4-2018 图 1/图 2：A 型钢板焊制支承式支座
            // 1) 靠壁竖向刚性背板 + 左右双斜切梯形筋板向上搭焊入筒体弧形垫板区（消除底口悬空方框）
            let side_s = if dims.web_spacing_mm > 10.0 {
                dims.web_spacing_mm * 0.5
            } else {
                hb * 0.72
            }
            .min(hb - dims.web_thk_mm * 0.5 - 2.0)
            .min(dims.pad_w_mm * 0.45)
            .max(18.0);
            let pad_lap = (dims.pad_h_mm * 0.45).clamp(45.0, 120.0);
            let rib_x_bot = if dir == "+X" {
                slot.end_mm() - pad_lap
            } else {
                x_col0 - 2.0
            };
            let rib_x_top = if dir == "+X" {
                x_col0 + col_h + 2.0
            } else {
                slot.start_mm + pad_lap
            };
            let r_rib_in = arc_chord_r(r_pad_out, side_s + dims.web_thk_mm * 0.5) - 3.0;
            let r_rib_bot = r_center + hl * 0.92;
            let r_rib_top = (r_pad_out + dims.base_l_mm * 0.36)
                .min(r_center + hl - dims.bolt_offset_mm - dims.bolt_hole_mm * 0.65 - 10.0)
                .max(r_pad_out + 24.0);
            for (s_idx, s_pos) in [-side_s, side_s].iter().enumerate() {
                extrude_radial_trapezoid_web(
                    &format!("Sk_BrkRib_{comp_id}_0_{s_idx}"),
                    ang,
                    *s_pos,
                    r_rib_in,
                    if dir == "+X" { r_rib_top } else { r_rib_bot },
                    if dir == "+X" { r_rib_bot } else { r_rib_top },
                    rib_x_bot,
                    rib_x_top,
                    dims.web_thk_mm,
                    "join",
                    &bname,
                )?;
            }
            // 靠壁竖向背板（封闭双筋板内侧空腔，传递支承反力至弧形垫板与底板）
            let back_x0 = rib_x_bot;
            let back_h = (rib_x_top - rib_x_bot).max(20.0);
            radial_box_yz(
                &format!("Sk_BrkBack_{comp_id}_0"),
                r_rib_in,
                r_pad_out + dims.web_thk_mm,
                -(side_s + dims.web_thk_mm * 0.5),
                side_s + dims.web_thk_mm * 0.5,
                ang,
                back_x0,
                back_h,
                "join",
                &bname,
            )?;
            let cap_half_s = (side_s + dims.web_thk_mm * 0.5).max(hb * 0.78);
            let cap_r_in = (arc_chord_r(r_pad_out, cap_half_s) - 2.0).max(r_out + 1.0);
            let cap_r_out = (r_rib_top + 4.0).min(r_center + hl);
            let a_cap_x = if dir == "+X" {
                rib_x_bot
            } else {
                rib_x_top - cap_t
            };
            radial_box_yz(
                &format!("Sk_BrkCap_{comp_id}_0"),
                cap_r_in,
                cap_r_out,
                -cap_half_s,
                cap_half_s,
                ang,
                a_cap_x,
                cap_t,
                "join",
                &bname,
            )?;
        }
        // 弧形贴壁垫板放在立柱/筋板与托盘之后加入，确保物理相交无分离警告
        let half_ang = (dims.pad_w_mm / (2.0 * (r_out + 0.5)))
            .to_degrees()
            .clamp(6.0, 45.0);
        extrude_arc_pad(
            &format!("Sk_BrkPad_{comp_id}_0"),
            r_out - 1.0,
            r_out + dims.pad_thk_mm,
            ang,
            half_ang,
            x_pad,
            dims.pad_h_mm,
            "join",
            &bname,
        )?;
        cut_pad_vent_hole(
            &bname,
            ang,
            x_pad + 16.0,
            r_out,
            dims.pad_thk_mm,
        )?;
        // NB/T 47065.4-2018 地脚螺栓孔：
        // - B 型（图 3）：沿切向对称 2-φd5，中心距 d4（±bolt_offset_mm）；
        // - A 型（图 1/2）：双筋板居中 1-φd，距底板外缘 s1（bolt_offset_mm）。
        if dims.is_pipe {
            let s_off = dims.bolt_offset_mm;
            for &s in &[-s_off, s_off] {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dims.bolt_hole_mm * 0.5,
                        "height": dims.base_thk_mm + 20.0,
                        "base": [
                            x_foot - 10.0,
                            d[1] * r_center + t_dir[1] * s,
                            d[2] * r_center + t_dir[2] * s,
                        ],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }
        } else {
            let r_bolt = (r_center + hl - dims.bolt_offset_mm)
                .clamp(r_center - hl + dims.bolt_hole_mm * 0.5 + 4.0, r_center + hl - dims.bolt_hole_mm * 0.5 - 4.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": dims.bolt_hole_mm * 0.5,
                    "height": dims.base_thk_mm + 20.0,
                    "base": [x_foot - 10.0, d[1] * r_bolt, d[2] * r_bolt],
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
                "body_name_template": format!("{bname}_brk{{i}}"),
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
    params.insert("bracket_model".into(), json!(model));
    params.insert("count".into(), json!(count));
    params.insert("height_mm".into(), json!(dims.height_mm));
    params.insert("bolt_hole_mm".into(), json!(dims.bolt_hole_mm));
    params.insert("start_angle_deg".into(), json!(start_ang));
    params.insert("standard".into(), json!("NB/T 47065.4-2018"));
    Ok((
        cname,
        bname,
        extra_bodies,
        format!("{count}×{model} H={:.0}", dims.height_mm),
    ))
}
