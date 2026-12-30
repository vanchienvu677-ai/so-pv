//! 通用附件共享几何辅助原语（螺栓孔圈、法兰垫片与紧固件、径向耳板/垫板/加强筋/弧形垫板）。

use crate::craft::plugin::types::PluginError;
use crate::core::cad_ops::{
    add_stud_hex_nuts_ring, annular_ring_op, cn_feature_prefix, cut_bolt_circle_pattern,
    hex_nut_dims_mm, washer_dims_mm,
};
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::json;

/// 计算外半径 `radius_mm` 的圆柱面在切向偏心 `s_max_mm` 处的真实弦向半径（mm）。
pub(super) fn arc_chord_r(radius_mm: f64, s_max_mm: f64) -> f64 {
    let r = radius_mm.max(0.0);
    let s = s_max_mm.abs().min((r - 1.0).max(0.0));
    crate::core::geom::arc_chord_r(r, s)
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
        &format!("{body}_{}", cn_feature_prefix(tag)),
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
        &format!("{}_垫片", cn_feature_prefix(tag)),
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

/// 按 HG/T 21574-2018 图 7.0.1 / 8.0.1（HP / TPB）板式吊耳标准轮廓沿轴向-径向平面（XY）拉伸：
/// 顶部圆弧半径 `top_half`，两侧斜边按 `taper_angle_deg`（标准 20°）与顶圆相切向外展开至 `y_base`，
/// 沿切向 Z 对称加厚。返回实际底边总宽（mm），供垫板自动保底包覆。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_axial_lug_profile(
    sk_name: &str,
    x_center: f64,
    y_base: f64,
    y_hole: f64,
    top_half: f64,
    taper_angle_deg: f64,
    thickness_mm: f64,
    body: &str,
) -> Result<f64, PluginError> {
    let beta = taper_angle_deg.clamp(0.0, 35.0).to_radians();
    let r_top = top_half;
    let dx_t = r_top * beta.cos();
    let dy_t = r_top * beta.sin();
    let tr = [x_center + dx_t, y_hole + dy_t];
    let tl = [x_center - dx_t, y_hole + dy_t];
    let dy = ((y_hole + dy_t) - y_base).max(1.0);
    let half_bot = dx_t + dy * beta.tan();
    let bl = [x_center - half_bot, y_base];
    let br = [x_center + half_bot, y_base];
    cmd("sketch.create", json!({ "plane": "XY", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": [bl, br] }))?;
    cmd("sketch.line", json!({ "points": [br, tr] }))?;
    // XY 平面逆时针圆弧：tr -> (x_center, y_hole + r_top) -> tl，与两侧 β 斜边严格 G1 相切
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [x_center, y_hole],
            "start": tr,
            "end": tl,
            "clockwise": false,
        }),
    )?;
    cmd("sketch.line", json!({ "points": [tl, bl] }))?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_name,
            "distance": thickness_mm,
            "start_offset": -thickness_mm / 2.0,
            "direction": "positive",
            "operation": "new",
            "body_name": body,
        }),
    )?;
    Ok(half_bot * 2.0)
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
        .clamp(-1.0, 1.0)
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
