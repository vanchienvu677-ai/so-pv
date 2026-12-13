//! 通用附件共享几何辅助原语（螺栓孔圈、法兰垫片与紧固件、径向耳板/垫板/加强筋/弧形垫板）。

use crate::craft::plugin::types::PluginError;
use crate::core::cad_ops::{
    add_stud_hex_nuts_ring, annular_ring_op, cut_bolt_circle_pattern, hex_nut_dims_mm,
    washer_dims_mm,
};
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::json;

/// 计算外半径 `radius_mm` 的圆柱面在切向偏心 `s_max_mm` 处的真实弦向半径（mm）。
pub(super) fn arc_chord_r(radius_mm: f64, s_max_mm: f64) -> f64 {
    let r = radius_mm.max(0.0);
    let s = s_max_mm.abs().min((r - 1.0).max(0.0));
    (r * r - s * s).max(0.0).sqrt()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cut_bolt_ring(
    body: &str,
    tag: &str,
    center: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    hole_r: f64,
    count: usize,
    cut_height: f64,
) -> Result<(), PluginError> {
    cut_bolt_circle_pattern(
        body,
        &format!("{body}_{tag}"),
        center,
        axis,
        u_vec,
        v_vec,
        bolt_circle_r,
        hole_r,
        -4.0,
        cut_height + 8.0,
        count.max(4) as u32,
        true,
    )
}

/// 在法兰密封面侧叠加金属缠绕垫片环（HG/T 20610-2009）+ 均布全螺纹螺柱、平垫圈与正六角双螺母阵列（HG/T 20613-2009 / GB/T 6170）。
#[allow(clippy::too_many_arguments)]
pub(super) fn add_flange_fasteners_and_gasket(
    body: &str,
    tag: &str,
    flange_base: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    gasket_r_out: f64,
    gasket_r_in: f64,
    bolt_circle_r: f64,
    hole_r: f64,
    count: usize,
    flange_thk: f64,
) -> Result<Vec<String>, PluginError> {
    let n = count.max(4) as u32;
    let gsk_thk = 4.5;
    let gsk_base = [
        flange_base[0] - axis[0] * gsk_thk,
        flange_base[1] - axis[1] * gsk_thk,
        flange_base[2] - axis[2] * gsk_thk,
    ];
    annular_ring_op(
        body,
        &format!("{tag}_gsk"),
        gsk_base,
        axis,
        gasket_r_in.max(4.0),
        gasket_r_out,
        gsk_thk,
        "join",
    )?;
    let bolt_dia = ((hole_r * 2.0 - 2.0).round()).clamp(10.0, 48.0);
    let (_, nut_h) = hex_nut_dims_mm(bolt_dia);
    let (_, washer_t) = washer_dims_mm(bolt_dia);
    let tail_expose = 6.0;
    let stud_len = flange_thk + gsk_thk + 2.0 * (washer_t + nut_h + tail_expose);
    add_stud_hex_nuts_ring(
        body,
        tag,
        flange_base,
        axis,
        u_vec,
        v_vec,
        bolt_circle_r,
        bolt_dia,
        -(gsk_thk + washer_t + nut_h + tail_expose),
        stud_len,
        &[-(gsk_thk + washer_t + nut_h), flange_thk + washer_t],
        &[-(gsk_thk + washer_t), flange_thk],
        n,
        true,
    )
}

/// 按 SP 板式吊耳标准轮廓拉伸：底部窄、孔心处宽、顶部以孔心为圆心做半圆。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_radial_lug_profile(
    sk_name: &str,
    r_base: f64,
    r_hole: f64,
    top_half: f64,
    bottom_half: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let bl = pt(r_base, -bottom_half);
    let tl = pt(r_hole, -top_half);
    let tr = pt(r_hole, top_half);
    let br = pt(r_base, bottom_half);
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": [bl, tl] }))?;
    // d × t = -1（t 位于 d 顺时针 90°），tl(-s) → 外凸顶点(+d) → tr(+s) 为顺时针半圆。
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": pt(r_hole, 0.0),
            "start": tl,
            "end": tr,
            "clockwise": true,
        }),
    )?;
    cmd("sketch.line", json!({ "points": [tr, br] }))?;
    cmd("sketch.line", json!({ "points": [br, bl] }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "direction": "positive",
        "operation": "new",
        "body_name": body,
    });
    if x_start.abs() > 1e-9 {
        args["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_radial_plate(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    half_tangential: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_in, -half_tangential),
        pt(r_out, -half_tangential),
        pt(r_out, half_tangential),
        pt(r_in, half_tangential),
    ];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    if x_start.abs() > 1e-9 {
        args["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

/// 吊耳/平台牛腿三角加强筋：底部宽、顶部窄，沿 X 向拉伸成板。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_radial_gusset(
    sk_name: &str,
    r_base: f64,
    r_top: f64,
    half_base: f64,
    half_top: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_base, -half_base),
        pt(r_top, -half_top),
        pt(r_top, half_top),
        pt(r_base, half_base),
    ];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "start_offset": x_start,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

/// 弧形贴壁垫板：内外两条同心圆弧加两条径向边，沿 X 向拉伸成随筒体曲率的垫板。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_curved_pad(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    half_tangential: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    body: &str,
) -> Result<(), PluginError> {
    let half_ang = (half_tangential / r_out.max(1e-6))
        .asin()
        .clamp(0.001, 1.45);
    let a0 = angle_deg.to_radians() - half_ang;
    let a1 = angle_deg.to_radians() + half_ang;
    // 与 radial_dir(angle_deg) = [0, cos(a), -sin(a)] 保持一致，避免垫板落到对称象限。
    let pt = |r: f64, a: f64| [r * a.cos(), -r * a.sin()];
    let i0 = pt(r_in, a0);
    let o0 = pt(r_out, a0);
    let o1 = pt(r_out, a1);
    let i1 = pt(r_in, a1);
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": [i0, o0] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({ "center": [0.0, 0.0], "start": o0, "end": o1, "clockwise": true }),
    )?;
    cmd("sketch.line", json!({ "points": [o1, i1] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({ "center": [0.0, 0.0], "start": i1, "end": i0, "clockwise": false }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_name,
            "distance": x_len,
            "start_offset": x_start,
            "direction": "positive",
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}
