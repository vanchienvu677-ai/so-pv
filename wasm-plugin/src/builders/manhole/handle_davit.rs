//! 人孔 U 形冷弯把手、折弯吊臂、椭圆拉伸与正交基变换。

use super::*;

/// 生成垂直于 axis 的右手正交基 (u, v)，满足 u × v = axis。
/// 立式容器筒壁侧面安装时，取 v = +X（旋 -90° 后为竖直向上 +Z），u 为水平切向（铰链在 3/9 点钟水平侧开）。
pub(super) fn ortho_basis_for(axis: [f64; 3], is_vertical: bool) -> ([f64; 3], [f64; 3]) {
    if is_vertical && axis[0].abs() < 0.9 {
        let v = [1.0, 0.0, 0.0];
        let u = normalize3([0.0, -axis[2], axis[1]]);
        return (u, v);
    }
    let horiz = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let dot = axis[0] * horiz[0] + axis[1] * horiz[1] + axis[2] * horiz[2];
    let mut u = [
        horiz[0] - axis[0] * dot,
        horiz[1] - axis[1] * dot,
        horiz[2] - axis[2] * dot,
    ];
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt().max(1e-9);
    u = [u[0] / ul, u[1] / ul, u[2] / ul];
    let v = [
        axis[1] * u[2] - axis[2] * u[1],
        axis[2] * u[0] - axis[0] * u[2],
        axis[0] * u[1] - axis[1] * u[0],
    ];
    (u, v)
}


#[inline]
pub(super) fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    crate::core::geom::dot3(a, b)
}


/// 在 (u, v) 平面上以 32 边形近似椭圆拉伸生成实体（新建/并集/差集）。
#[allow(clippy::too_many_arguments)]
pub(super) fn extrude_ellipse(
    sketch_name: &str,
    origin: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    rx: f64,
    ry: f64,
    height: f64,
    operation: &str,
    target_or_body: &str,
) -> Result<(), PluginError> {
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": origin,
                "x_dir": u,
                "y_dir": v,
            },
            "name": sketch_name,
        }),
    )?;
    let n = 32_usize;
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let th = (i as f64) * std::f64::consts::TAU / (n as f64);
        pts.push([rx * th.cos(), ry * th.sin()]);
    }
    cmd(
        "sketch.line",
        json!({
            "points": pts,
            "closed": true,
        }),
    )?;
    let mut params = json!({
        "sketch": sketch_name,
        "distance": height,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        params["body_name"] = json!(target_or_body);
    } else {
        params["targets"] = json!([target_or_body]);
    }
    cmd("solid.extrude", params)?;
    Ok(())
}


pub(super) fn normalize3(v: [f64; 3]) -> [f64; 3] {
    crate::core::geom::normalize3(v)
}


/// 将本地右手正交基 `(X, Y, Z)` 旋转到目标基 `(bx, by, bx×by)` 所需的单次轴角变换 `(axis, angle_deg)`。
pub(super) fn frame_rotation_axis_angle(bx: [f64; 3], by: [f64; 3]) -> Option<([f64; 3], f64)> {
    let x = normalize3(bx);
    let dot_xy = x[0] * by[0] + x[1] * by[1] + x[2] * by[2];
    let y = normalize3([
        by[0] - dot_xy * x[0],
        by[1] - dot_xy * x[1],
        by[2] - dot_xy * x[2],
    ]);
    let z = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    // 旋转矩阵 R = [x, y, z]（列向量）
    let r00 = x[0];
    let r01 = y[0];
    let r02 = z[0];
    let r10 = x[1];
    let r11 = y[1];
    let r12 = z[1];
    let r20 = x[2];
    let r21 = y[2];
    let r22 = z[2];
    let cos_t = ((r00 + r11 + r22 - 1.0) * 0.5).clamp(-1.0, 1.0);
    let theta = cos_t.acos();
    if theta < 1e-7 {
        return None;
    }
    if std::f64::consts::PI - theta < 1e-4 {
        // 180° 旋转：取 R + I 中范数最大的列归一化为旋转轴
        let cols = [
            [r00 + 1.0, r10, r20],
            [r01, r11 + 1.0, r21],
            [r02, r12, r22 + 1.0],
        ];
        let best = cols
            .into_iter()
            .max_by(|a, b| {
                let na = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
                let nb = b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
                na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or([0.0, 0.0, 1.0]);
        return Some((normalize3(best), 180.0));
    }
    let axis = normalize3([r21 - r12, r02 - r20, r10 - r01]);
    Some((axis, theta.to_degrees()))
}


pub(super) fn sketch_circle_xz(sk_name: &str, cx: f64, r: f64) -> Result<(), PluginError> {
    crate::core::geom::sketch_circle_xz(sk_name, cx, r)
}


/// 生成带 90° 冷弯圆弧过渡的圆钢 U 形把手（HG/T 21515~21527 标准结构）：
/// 两根支腿沿 `leg_dir` 伸出 `leg_h`，横杆沿 `bar_dir` 跨距 `bar_len`，两处拐角以解析 90° 圆环回转平滑衔接。
#[allow(clippy::too_many_arguments)]
pub(super) fn add_u_handle(
    body: &str,
    prefix: &str,
    center: [f64; 3],
    leg_dir: [f64; 3],
    bar_dir: [f64; 3],
    bar_len: f64,
    leg_h: f64,
    leg_r: f64,
) -> Result<(), PluginError> {
    let half_span = (bar_len * 0.5).max(leg_r * 2.5);
    let bend_r = (leg_r * 2.2)
        .min(half_span * 0.65)
        .min(leg_h * 0.65)
        .max(leg_r * 1.15);
    let leg_straight = (leg_h - bend_r).max(1.0);
    let bar_straight = (2.0 * (half_span - bend_r)).max(1.0);

    // 在本地原点 (X = bar_dir, Y = leg_dir, Z = bar_dir × leg_dir) 先拼装完整 U 形把手
    let handle_body = format!("{body}_{prefix}_拉手");
    cmd(
        "solid.cylinder",
        json!({
            "radius": leg_r,
            "height": leg_straight,
            "base": [-half_span, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "operation": "new",
            "body_name": handle_body,
        }),
    )?;
    let leg_r_nm = format!("{body}_{prefix}_立杆1");
    cmd(
        "solid.cylinder",
        json!({
            "radius": leg_r,
            "height": leg_straight,
            "base": [half_span, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "operation": "new",
            "body_name": leg_r_nm,
        }),
    )?;
    let bar_nm = format!("{body}_{prefix}_拉杆");
    cmd(
        "solid.cylinder",
        json!({
            "radius": leg_r,
            "height": bar_straight,
            "base": [-(half_span - bend_r), leg_straight + bend_r, 0.0],
            "axis": [1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": bar_nm,
        }),
    )?;

    // 右侧 90° 解析圆弧弯头：(bend_r, 0, 0) 切向 +Y → (0, bend_r, 0) 切向 -X
    let sk_bend = format!("草图_弯臂_{body}_{prefix}");
    let bend_r_nm = format!("{body}_{prefix}_弯头1");
    let bend_l_nm = format!("{body}_{prefix}_弯头0");
    sketch_circle_xz(&sk_bend, bend_r, leg_r)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_bend,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 90.0,
            "profiles": "all",
            "operation": "new",
            "body_name": bend_r_nm,
        }),
    )?;
    // 复制并绕 Z 旋转 +90° 得到左侧 90° 弯头：(0, bend_r, 0) → (-bend_r, 0, 0)
    cmd(
        "solid.move",
        json!({
            "bodies": [bend_r_nm],
            "copy": true,
            "origin": [0.0, 0.0, 0.0],
            "axis": [0.0, 0.0, 1.0],
            "angle": 90.0,
            "body_name": bend_l_nm,
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bend_r_nm],
            "translate": [half_span - bend_r, leg_straight, 0.0],
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bend_l_nm],
            "translate": [-(half_span - bend_r), leg_straight, 0.0],
        }),
    )?;

    // 合并 5 段为一体 U 形把手，再按目标坐标系旋转平移并焊合到人孔本体
    cmd(
        "solid.combine",
        json!({
            "target": handle_body,
            "tools": [leg_r_nm, bar_nm, bend_r_nm, bend_l_nm],
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    )?;
    if let Some((rot_axis, angle_deg)) = frame_rotation_axis_angle(bar_dir, leg_dir) {
        cmd(
            "solid.move",
            json!({
                "bodies": [handle_body],
                "origin": [0.0, 0.0, 0.0],
                "axis": rot_axis,
                "angle": angle_deg,
            }),
        )?;
    }
    if center[0].abs() > 1e-9 || center[1].abs() > 1e-9 || center[2].abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({
                "bodies": [handle_body],
                "translate": center,
            }),
        )?;
    }
    cmd(
        "solid.combine",
        json!({
            "target": body,
            "tools": [handle_body],
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}


/// 计算吊盖人孔 90° 折弯转臂的弯曲半径及立柱/横臂直段长度 `(bend_r, post_straight, arm_straight)`。
/// 默认取 `R = 4.0 * arm_r`（Ø36→R72 mm，Ø48→R96 mm）使弯头更加舒展顺滑，同时按套筒止推环上方净高 `post_clear` 与悬臂跨距 `arm_span` 钳位，
/// 确保止推环上方保留直段且弯头在中央吊环之前完成过渡。
pub(super) fn compute_davit_bend_geometry(
    post_len: f64,
    post_clear: f64,
    arm_span: f64,
    tail_ext: f64,
    arm_r: f64,
) -> (f64, f64, f64) {
    let r_min = arm_r * 1.15;
    let max_r_post = (post_clear * 0.85).min(post_len - 1.0).max(r_min);
    let max_r_arm = (arm_span * 0.55).min(arm_span - 1.0).max(r_min);
    let bend_r = (arm_r * 4.0).min(max_r_post).min(max_r_arm).max(r_min);
    let post_straight = (post_len - bend_r).max(1.0);
    let arm_straight = (arm_span - bend_r).max(1.0) + tail_ext.max(0.0);
    (bend_r, post_straight, arm_straight)
}


/// 生成带解析 90° 圆环回转弯头的吊盖人孔折弯转臂（HG/T 21519~21524）：
/// 立柱自 `post_base` 沿 `post_dir` 伸展 `post_len`，经 90° 光滑圆弧弯头转向正交的 `arm_dir`，
/// 横臂跨过 `arm_span`（中心线经过 `post_base + post_dir * post_len + arm_dir * arm_span`）并额外伸出 `tail_ext`。
#[allow(clippy::too_many_arguments)]
pub(super) fn add_bent_davit_arm(
    body: &str,
    prefix: &str,
    post_base: [f64; 3],
    post_dir: [f64; 3],
    arm_dir: [f64; 3],
    post_len: f64,
    post_clear: f64,
    arm_span: f64,
    tail_ext: f64,
    arm_r: f64,
) -> Result<(), PluginError> {
    let post_u = normalize3(post_dir);
    let arm_u = normalize3(arm_dir);
    let (bend_r, post_straight, arm_straight) =
        compute_davit_bend_geometry(post_len, post_clear, arm_span, tail_ext, arm_r);

    // 在本地坐标系（-X = arm_u, +Y = post_u）构建立柱 + 90° 解析圆弧弯头 + 横臂
    let arm_body = format!("{body}_{prefix}_立柱");
    cmd(
        "solid.cylinder",
        json!({
            "radius": arm_r,
            "height": post_straight,
            "base": [0.0, 0.0, 0.0],
            "axis": [0.0, 1.0, 0.0],
            "operation": "new",
            "body_name": arm_body,
        }),
    )?;
    let sk_bend = format!("草图_弯臂_{body}_{prefix}");
    let bend_nm = format!("{body}_{prefix}_弯头");
    sketch_circle_xz(&sk_bend, bend_r, arm_r)?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_bend,
            "axis": { "type": "world", "axis": "Z" },
            "angle": 90.0,
            "profiles": "all",
            "operation": "new",
            "body_name": bend_nm,
        }),
    )?;
    cmd(
        "solid.move",
        json!({
            "bodies": [bend_nm],
            "translate": [-bend_r, post_straight, 0.0],
        }),
    )?;
    let horiz_nm = format!("{body}_{prefix}_横臂");
    cmd(
        "solid.cylinder",
        json!({
            "radius": arm_r,
            "height": arm_straight,
            "base": [-bend_r, post_straight + bend_r, 0.0],
            "axis": [-1.0, 0.0, 0.0],
            "operation": "new",
            "body_name": horiz_nm,
        }),
    )?;
    // 横臂自由端解析半球封帽（消除生硬平切端面）
    let cap_nm = format!("{body}_{prefix}_端帽");
    let sk_cap = format!("草图_转臂端帽_{body}_{prefix}");
    let tip_x = -(bend_r + arm_straight);
    let tip_y = post_straight + bend_r;
    cmd(
        "sketch.create",
        json!({ "plane": "XY", "name": sk_cap }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [tip_x, tip_y],
            "start": [tip_x, tip_y + arm_r],
            "end": [tip_x - arm_r, tip_y],
            "clockwise": false,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[tip_x - arm_r, tip_y], [tip_x, tip_y], [tip_x, tip_y + arm_r]] }),
    )?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_cap,
            "axis": { "origin": [0.0, tip_y, 0.0], "dir": [1.0, 0.0, 0.0] },
            "angle": "360 deg",
            "profiles": "all",
            "operation": "new",
            "body_name": cap_nm,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": arm_body,
            "tools": [bend_nm, horiz_nm, cap_nm],
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    )?;

    let neg_arm = [-arm_u[0], -arm_u[1], -arm_u[2]];
    if let Some((rot_axis, angle_deg)) = frame_rotation_axis_angle(neg_arm, post_u) {
        cmd(
            "solid.move",
            json!({
                "bodies": [arm_body],
                "origin": [0.0, 0.0, 0.0],
                "axis": rot_axis,
                "angle": angle_deg,
            }),
        )?;
    }
    if post_base[0].abs() > 1e-9 || post_base[1].abs() > 1e-9 || post_base[2].abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({
                "bodies": [arm_body],
                "translate": post_base,
            }),
        )?;
    }
    cmd(
        "solid.combine",
        json!({
            "target": body,
            "tools": [arm_body],
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}

