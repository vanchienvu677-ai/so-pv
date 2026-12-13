//! 立式支座共享几何辅助原语（径向矩形拉伸、弧形贴壁垫板、径向三角筋板）。

use crate::core::cad_ops::extract_feature_ref;
use crate::core::pipeline::radial_dir;
use crate::craft::plugin::types::PluginError;
use crate::store::cmd;
use serde_json::json;

/// 计算外半径 `radius_mm` 的圆柱面在切向偏心 `s_max_mm` 处的真实弦向半径（mm）。
/// 偏心筋板、支腿翼缘、螺栓座竖筋等内端必须小于该值并留埋入余量，防止外侧边缘在圆弧曲面上悬空脱焊。
pub(super) fn arc_chord_r(radius_mm: f64, s_max_mm: f64) -> f64 {
    let r = radius_mm.max(0.0);
    let s = s_max_mm.abs().min((r - 1.0).max(0.0));
    (r * r - s * s).max(0.0).sqrt()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn radial_box_yz(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    s_min: f64,
    s_max: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    radial_box_yz_feature(
        sk_name, r_in, r_out, s_min, s_max, angle_deg, x_start, x_len, operation, body,
    )
    .map(|_| ())
}

/// 同 `radial_box_yz`，但返回 extrude 特征名，便于用 `solid.pattern.circular` 复制成一圈筋板。
#[allow(clippy::too_many_arguments)]
pub(super) fn radial_box_yz_feature(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    s_min: f64,
    s_max: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<String, PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_in, s_min),
        pt(r_out, s_min),
        pt(r_out, s_max),
        pt(r_in, s_max),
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
    let reply = cmd("solid.extrude", args)?;
    Ok(extract_feature_ref(&reply, sk_name))
}

/// 弧形贴壁垫板：在 YZ 平面画“外弧 + 径向边 + 内弧 + 径向边”的环扇区，沿 +X 拉伸。
/// 用于支腿/支承式支座与圆筒贴合的真实弧面垫板，而不是平板。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_arc_pad(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    angle_deg: f64,
    half_angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let a0 = (angle_deg - half_angle_deg).to_radians();
    let a1 = (angle_deg + half_angle_deg).to_radians();
    // 与 radial_dir(angle_deg) = [0, cos(a), -sin(a)] 保持一致：YZ 平面 Z 取 -r·sin(a)，
    // 角度递增方向为顺时针，故外弧 a0→a1 取 clockwise=true，内弧 a1→a0 取 clockwise=false。
    let p = |r: f64, a: f64| [r * a.cos(), -r * a.sin()];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [0.0, 0.0],
            "start": p(r_out, a0),
            "end": p(r_out, a1),
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [p(r_out, a1), p(r_in, a1)] }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [0.0, 0.0],
            "start": p(r_in, a1),
            "end": p(r_in, a0),
            "clockwise": false,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [p(r_in, a0), p(r_out, a0)] }),
    )?;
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

/// 径向-轴向平面内的三角形筋板：平面原点位于支腿轴心，x 轴指向筋板径向、y 轴指向支腿轴向。
/// 通过自定义草图平面 + 拉伸厚度生成真实三角筋，而不是矩形板。
#[allow(dead_code, clippy::too_many_arguments)]
pub(super) fn extrude_radial_rib(
    sk_name: &str,
    leg_angle_deg: f64,
    rib_angle_deg: f64,
    x_base: f64,
    axial_sign: f64,
    r_leg: f64,
    leg_r: f64,
    base_half: f64,
    rib_h: f64,
    rib_t: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d_leg = radial_dir(leg_angle_deg);
    let d_rib = radial_dir(rib_angle_deg);
    let plane = json!({
        "origin": [x_base, d_leg[1] * r_leg, d_leg[2] * r_leg],
        "x_dir": [0.0, d_rib[1], d_rib[2]],
        "y_dir": [axial_sign, 0.0, 0.0],
    });
    cmd("sketch.create", json!({ "plane": plane, "name": sk_name }))?;
    let r0 = (leg_r - 2.0).max(2.0);
    let r1 = (base_half - 4.0).max(r0 + 12.0);
    cmd(
        "sketch.line",
        json!({
            "points": [[r0, 0.0], [r1, 0.0], [r0, rib_h]],
            "closed": true,
        }),
    )?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": rib_t,
        "direction": "positive",
        "operation": operation,
        "start_offset": -rib_t * 0.5,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

/// 沿径向平面（径向 r × 轴向 x）拉伸斜切直角梯形筋板，支持切向偏心 `s_center`（用于耳座、支承支座与刚性环斜边加强筋）。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_radial_trapezoid_web(
    sk_name: &str,
    angle_deg: f64,
    s_center: f64,
    r_in: f64,
    r_out_bot: f64,
    r_out_top: f64,
    x_bot: f64,
    x_top: f64,
    thickness: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let plane = json!({
        "origin": [0.0, t[1] * s_center, t[2] * s_center],
        "x_dir": [0.0, d[1], d[2]],
        "y_dir": [1.0, 0.0, 0.0],
    });
    cmd("sketch.create", json!({ "plane": plane, "name": sk_name }))?;
    cmd(
        "sketch.line",
        json!({
            "points": [
                [r_in, x_bot],
                [r_out_bot, x_bot],
                [r_out_top, x_top],
                [r_in, x_top],
            ],
            "closed": true,
        }),
    )?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": thickness,
        "start_offset": -thickness * 0.5,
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

/// 在支座弧形垫板下部沿径向贯通切除标准 Ø8 通气/检漏孔（NB/T 47065 图注要求）。
pub(super) fn cut_pad_vent_hole(
    body: &str,
    angle_deg: f64,
    x_vent: f64,
    r_shell_out: f64,
    pad_thk: f64,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    cmd(
        "solid.cylinder",
        json!({
            "radius": 4.0,
            "height": pad_thk + 12.0,
            "base": [
                x_vent,
                d[1] * (r_shell_out - 4.0),
                d[2] * (r_shell_out - 4.0),
            ],
            "axis": d,
            "operation": "cut",
            "targets": [body],
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::arc_chord_r;

    #[test]
    fn arc_chord_r_matches_circle_and_clamps() {
        assert!((arc_chord_r(1000.0, 0.0) - 1000.0).abs() < 1e-9);
        assert!((arc_chord_r(500.0, 300.0) - 400.0).abs() < 1e-9);
        assert!((arc_chord_r(500.0, -300.0) - 400.0).abs() < 1e-9);
        assert!(arc_chord_r(200.0, 260.0) > 0.0);
    }
}
