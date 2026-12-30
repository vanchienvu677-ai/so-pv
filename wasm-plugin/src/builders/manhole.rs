//! 标准人孔与手孔（HG/T 21515~21527-2014 / HG/T 21528~21535-2014 / NB/T 47021-2012）—— `insert-manhole`。
//!
//! 严格按各标准图 2.0.1 与表 2.0.3 1:1 建模：
//! - 统一修正 H1 基准：H1 为壳体外表面（筒节底端）至法兰密封面的高度（`flange_bottom_z = H1 - b`）。
//! - 带颈对焊（WN）与带颈平焊（SO）人孔均在法兰背面生成标准锥颈（轮毂）。
//! - HG/T 21515：常压双把手（各长 150 mm，间距 B），无铰链、无 RF 突面。
//! - HG/T 21516/21517/21518：4 耳板回转铰链（跨距 L、销径 d）+ 盖面 U 形把手。
//! - HG/T 21519/21520/21521：垂直吊盖（支承板 + 200 mm 无缝钢管套筒 + 环 + 折弯转臂 + 吊钩/吊环 + 盖面双把手，无回转铰链）。
//! - HG/T 21522/21523/21524：水平吊盖（支承板 + 130 mm 无缝钢管套筒 + 环 + 折弯转臂 + 中央吊环，无回转铰链、无把手）。
//! - HG/T 21525：常压旋柄快开（两侧立柱 ±A/2 + 横梁 L + 中央 Tr50×8 丝杠 + 顶部旋柄 L1，无侧铰链）。
//! - HG/T 21526：椭圆形 450×350 短节与平盖（FS 平面，8×M24×120 活节螺栓 + 侧铰链 A=255 + 侧置 U 形把手 160×60）。
//! - HG/T 21527：回转拱盖快开（FS 平面，精确球冠半径 R=DN 拱盖 + 侧铰链 + 侧置水平 U 形把手 160×60）。

use crate::catalog;
use crate::core::cad_ops::{
    add_stud_hex_nuts_ring, annular_ring_op, append_sub_bodies, create_component_named,
    cut_bolt_circle_pattern, hex_nut_dims_mm, safe_u_handle_center_offset, washer_dims_mm,
};
use crate::standards::manhole::{
    manhole_attachment_specs, manhole_facing_delta_mm, manhole_supports_mfm_tg, ManholeHandleSpec,
    ManholeMechanismSpec,
};
use crate::core::pipeline::radial_dir;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
use crate::schema::{Attachment, Weld};
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct ManholeInput {
    parent_id: String,
    #[serde(default)]
    standard: Option<String>,
    #[serde(default)]
    dn: Option<f64>,
    #[serde(default)]
    pressure_rating: Option<String>,
    #[serde(default)]
    facing: Option<String>,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    angle_deg: f64,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    radial_offset_mm: Option<f64>,
    #[serde(default)]
    projection_mm: Option<f64>,
    #[serde(default)]
    neck_thickness_mm: Option<f64>,
    #[serde(default)]
    with_davit: Option<bool>,
    #[serde(default)]
    with_bolt_holes: Option<bool>,
    #[serde(default)]
    cut_opening: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

/// 生成垂直于 axis 的右手正交基 (u, v)，满足 u × v = axis。
/// 立式容器筒壁侧面安装时，取 v = +X（旋 -90° 后为竖直向上 +Z），u 为水平切向（铰链在 3/9 点钟水平侧开）。
fn ortho_basis_for(axis: [f64; 3], is_vertical: bool) -> ([f64; 3], [f64; 3]) {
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
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 在 (u, axis) 平面内加一块带外端圆弧头的耳板/支承板，厚度沿 v 方向。
#[allow(clippy::too_many_arguments)]
fn add_hinge_lug(
    body: &str,
    name: &str,
    base: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    axis: [f64; 3],
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    v_center: f64,
    thickness: f64,
) -> Result<(), PluginError> {
    let origin = [
        base[0] + v[0] * v_center,
        base[1] + v[1] * v_center,
        base[2] + v[2] * v_center,
    ];
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": origin,
                "x_dir": u,
                "y_dir": axis,
            },
            "name": name,
        }),
    )?;
    let yc = (y0 + y1) * 0.5;
    let r_head = ((y1 - y0) * 0.5).max(8.0);
    let xc = (x1 - r_head).max(x0 + 4.0);
    // 使用原生解析圆弧绘制光滑外圆弧耳头（消除多段折线棱角）
    cmd("sketch.line", json!({ "points": [[x0, y0], [xc, y0]] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [xc, yc],
            "start": [xc, y0],
            "end": [xc, y1],
            "clockwise": false,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({ "points": [[xc, y1], [x0, y1], [x0, y0]] }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": name,
            "distance": thickness,
            "start_offset": -thickness / 2.0,
            "direction": "positive",
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}

/// 在 (u, v) 平面上以 32 边形近似椭圆拉伸生成实体（新建/并集/差集）。
#[allow(clippy::too_many_arguments)]
fn extrude_ellipse(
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

/// 计算圆盘外缘在偏离中心线 `v_max` 处的真实弦边 X 坐标（mm）。
/// 铰链耳板或侧置把手位于 `v = ±v_max` 时，圆弧外缘向内回缩至 `sqrt(R^2 - v_max^2)`，
/// 根部坐标必须小于该值并留足埋入深度，防止耳板/支腿在圆弧边缘悬空脱焊。
fn circular_rim_chord_x(radius_mm: f64, v_max_mm: f64) -> f64 {
    let r = radius_mm.max(0.0);
    let v = v_max_mm.abs().min((r - 1.0).max(0.0));
    (r * r - v * v).max(0.0).sqrt()
}

fn normalize3(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 {
        [v[0] / n, v[1] / n, v[2] / n]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// 将本地右手正交基 `(X, Y, Z)` 旋转到目标基 `(bx, by, bx×by)` 所需的单次轴角变换 `(axis, angle_deg)`。
fn frame_rotation_axis_angle(bx: [f64; 3], by: [f64; 3]) -> Option<([f64; 3], f64)> {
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

fn sketch_circle_xz(sk_name: &str, cx: f64, r: f64) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XZ", "name": sk_name }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx - r, 0.0],
            "end": [cx + r, 0.0],
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [cx, 0.0],
            "start": [cx + r, 0.0],
            "end": [cx - r, 0.0],
            "clockwise": true,
        }),
    )?;
    Ok(())
}

/// 生成带 90° 冷弯圆弧过渡的圆钢 U 形把手（HG/T 21515~21527 标准结构）：
/// 两根支腿沿 `leg_dir` 伸出 `leg_h`，横杆沿 `bar_dir` 跨距 `bar_len`，两处拐角以解析 90° 圆环回转平滑衔接。
#[allow(clippy::too_many_arguments)]
fn add_u_handle(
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
fn compute_davit_bend_geometry(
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
fn add_bent_davit_arm(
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

/// 生成 L 形法兰侧铰链耳板：根部仅焊于法兰本体厚度区间（不侵入盖板与螺栓孔），
/// 越过法兰外缘后过渡至销轴中心 `(pin_x, pin_y)` 并以半径 `r_head` 的半圆耳头包住销轴。
#[allow(clippy::too_many_arguments)]
fn add_stepped_flange_lug(
    body: &str,
    name: &str,
    base: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    axis: [f64; 3],
    x_root: f64,
    x_edge: f64,
    y_flange_lo: f64,
    y_flange_hi: f64,
    pin_x: f64,
    pin_y: f64,
    r_head: f64,
    v_center: f64,
    thickness: f64,
) -> Result<(), PluginError> {
    let origin = [
        base[0] + v[0] * v_center,
        base[1] + v[1] * v_center,
        base[2] + v[2] * v_center,
    ];
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": origin,
                "x_dir": u,
                "y_dir": axis,
            },
            "name": name,
        }),
    )?;
    let x_step = (x_edge + 3.0).min(pin_x - r_head * 0.2);
    let y_bot = y_flange_lo.min(pin_y - r_head);
    // 使用原生解析圆弧绘制光滑半圆耳头
    cmd(
        "sketch.line",
        json!({ "points": [[x_root, y_bot], [pin_x, pin_y - r_head]] }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [pin_x, pin_y],
            "start": [pin_x, pin_y - r_head],
            "end": [pin_x, pin_y + r_head],
            "clockwise": false,
        }),
    )?;
    cmd(
        "sketch.line",
        json!({
            "points": [
                [pin_x, pin_y + r_head],
                [x_step, pin_y + r_head],
                [x_step, y_flange_hi],
                [x_root, y_flange_hi],
                [x_root, y_bot],
            ],
        }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": name,
            "distance": thickness,
            "start_offset": -thickness / 2.0,
            "direction": "positive",
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}

/// 生成 4 耳板回转铰链（HG/T 21516/21517/21518/NB/T 47021 1:1 标准结构）：
/// - 2 块外侧盖板耳板：根部焊于人孔盖外圆，轴向居中对齐销轴 `(hinge_u, cover_mid)`；
/// - 2 块内侧法兰耳板：L 形过渡，根部仅焊于法兰本体外圆（不跨越密封面、不侵占螺栓孔），外端半圆居中套在销轴上；
/// - 贯通销轴 `d` + 两端垫圈。
#[allow(clippy::too_many_arguments)]
fn add_four_lug_hinge(
    body: &str,
    base_pt: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    axis: [f64; 3],
    flange_od: f64,
    flange_bottom_z: f64,
    flange_thk: f64,
    cover_mid: f64,
    cover_thk: f64,
    hinge_u: f64,
    span_l: f64,
    pin_r: f64,
) -> Result<(), PluginError> {
    let lug_t = (pin_r * 1.1).clamp(12.0, 16.0);
    let cover_lug_t = (pin_r * 1.15).clamp(12.0, 16.0);
    let r_head = (pin_r + 12.0).max(cover_thk * 0.45).min(30.0);
    let lug_out = hinge_u + r_head;
    let x_edge = flange_od * 0.5;
    let v_gap = 2.0;
    let half_l = (span_l * 0.5).max(cover_lug_t + lug_t + v_gap + 10.0);
    let v_cover = half_l - cover_lug_t * 0.5;
    let v_flange = (half_l - cover_lug_t - v_gap - lug_t * 0.5).max(lug_t * 0.6);
    // 按各耳板外侧面所在弦位置计算真实圆弧边界并向内埋入 8 mm，防止大跨距下耳板悬空脱焊
    let x_cover_root = (circular_rim_chord_x(x_edge, v_cover + cover_lug_t * 0.5) - 8.0).max(0.0);
    let x_flange_root = (circular_rim_chord_x(x_edge, v_flange + lug_t * 0.5) - 8.0).max(0.0);
    let x_flange_step_edge = circular_rim_chord_x(x_edge, (v_flange - lug_t * 0.5).max(0.0));

    let y_flange_lo = flange_bottom_z + 2.0;
    let y_flange_hi = flange_bottom_z + flange_thk - 2.0;
    let cover_lug_half_h = r_head.min(cover_thk * 0.5).max(pin_r + 8.0);

    for (idx, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
        add_stepped_flange_lug(
            body,
            &format!("{body}_法兰铰耳{idx}"),
            base_pt,
            u,
            v,
            axis,
            x_flange_root,
            x_flange_step_edge,
            y_flange_lo,
            y_flange_hi,
            hinge_u,
            cover_mid,
            r_head,
            sgn * v_flange,
            lug_t,
        )?;
        add_hinge_lug(
            body,
            &format!("{body}_盖铰耳{idx}"),
            base_pt,
            u,
            v,
            axis,
            x_cover_root,
            lug_out,
            cover_mid - cover_lug_half_h,
            cover_mid + cover_lug_half_h,
            sgn * v_cover,
            cover_lug_t,
        )?;
    }

    // 销轴 + +v 端扁圆销头 + -v 端紧贴垫圈与底部开口销（零悬空）
    let washer_r = (pin_r * 1.85).min(r_head - 1.0);
    let washer_t = 3.0;
    let head_r = (pin_r * 1.45).min(r_head - 1.0);
    let head_t = (pin_r * 0.55).clamp(5.0, 9.0);
    let cotter_r = (pin_r * 0.22).clamp(2.0, 3.5);
    let cotter_len = pin_r * 3.0;
    let pin_bot_off = -(half_l + washer_t + cotter_r * 3.0 + 3.0);
    let pin_len = (half_l + head_t * 0.5) - pin_bot_off;
    let pin_pt = [
        base_pt[0] + u[0] * hinge_u + axis[0] * cover_mid,
        base_pt[1] + u[1] * hinge_u + axis[1] * cover_mid,
        base_pt[2] + u[2] * hinge_u + axis[2] * cover_mid,
    ];
    cmd(
        "solid.cylinder",
        json!({
            "radius": pin_r,
            "height": pin_len,
            "base": [
                pin_pt[0] + v[0] * pin_bot_off,
                pin_pt[1] + v[1] * pin_bot_off,
                pin_pt[2] + v[2] * pin_bot_off,
            ],
            "axis": v,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    // +v 端扁圆销头（紧贴上耳板外表面 +half_l）
    cmd(
        "solid.cylinder",
        json!({
            "radius": head_r,
            "height": head_t,
            "base": [
                pin_pt[0] + v[0] * half_l,
                pin_pt[1] + v[1] * half_l,
                pin_pt[2] + v[2] * half_l,
            ],
            "axis": v,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    // -v 端标准平垫圈（紧贴下耳板外表面 -half_l，消除 0.5 mm 悬空）
    let w_start = -(half_l + washer_t);
    cmd(
        "solid.cylinder",
        json!({
            "radius": washer_r,
            "height": washer_t,
            "base": [
                pin_pt[0] + v[0] * w_start,
                pin_pt[1] + v[1] * w_start,
                pin_pt[2] + v[2] * w_start,
            ],
            "axis": v,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    // -v 端开口销（紧贴垫圈下表面）
    let cotter_v = -(half_l + washer_t + cotter_r);
    cmd(
        "solid.cylinder",
        json!({
            "radius": cotter_r,
            "height": cotter_len,
            "base": [
                pin_pt[0] + v[0] * cotter_v - u[0] * (cotter_len * 0.5),
                pin_pt[1] + v[1] * cotter_v - u[1] * (cotter_len * 0.5),
                pin_pt[2] + v[2] * cotter_v - u[2] * (cotter_len * 0.5),
            ],
            "axis": u,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}

/// 生成紧凑 3 耳板单侧铰链（HG/T 21526/21527 与带铰链手孔）。
#[allow(clippy::too_many_arguments)]
fn add_three_lug_hinge(
    body: &str,
    base_pt: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    axis: [f64; 3],
    edge_r: f64,
    flange_bottom_z: f64,
    flange_thk: f64,
    cover_mid: f64,
    cover_thk: f64,
    hinge_u: f64,
    pin_r: f64,
) -> Result<(), PluginError> {
    let lug_t = (pin_r * 1.1).clamp(10.0, 16.0);
    let cover_lug_t = (pin_r * 1.2).clamp(12.0, 18.0);
    let r_head = (pin_r + 10.0).max(cover_thk * 0.45).min(26.0);
    let lug_out = hinge_u + r_head;
    let v_off = cover_lug_t * 0.5 + lug_t * 0.5 + 1.5;
    let x_flange_root = (circular_rim_chord_x(edge_r, v_off + lug_t * 0.5) - 8.0).max(0.0);
    let x_flange_step_edge = circular_rim_chord_x(edge_r, (v_off - lug_t * 0.5).max(0.0));
    let x_cover_root = (circular_rim_chord_x(edge_r, cover_lug_t * 0.5) - 8.0).max(0.0);
    let y_flange_lo = flange_bottom_z + 2.0;
    let y_flange_hi = flange_bottom_z + flange_thk - 2.0;
    let cover_lug_half_h = r_head.min(cover_thk * 0.5).max(pin_r + 6.0);

    for (idx, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
        add_stepped_flange_lug(
            body,
            &format!("{body}_法兰铰耳{idx}"),
            base_pt,
            u,
            v,
            axis,
            x_flange_root,
            x_flange_step_edge,
            y_flange_lo,
            y_flange_hi,
            hinge_u,
            cover_mid,
            r_head,
            sgn * v_off,
            lug_t,
        )?;
    }
    add_hinge_lug(
        body,
        &format!("{body}_盖铰耳"),
        base_pt,
        u,
        v,
        axis,
        x_cover_root,
        lug_out,
        cover_mid - cover_lug_half_h,
        cover_mid + cover_lug_half_h,
        0.0,
        cover_lug_t,
    )?;

    // 销轴 + +v 端扁圆销头 + -v 端紧贴垫圈与底部开口销（零悬空）
    let outer_half = v_off + lug_t * 0.5;
    let washer_r = (pin_r * 1.8).min(r_head - 1.0);
    let washer_t = 2.5;
    let head_r = (pin_r * 1.45).min(r_head - 1.0);
    let head_t = (pin_r * 0.55).clamp(5.0, 9.0);
    let cotter_r = (pin_r * 0.22).clamp(2.0, 3.5);
    let cotter_len = pin_r * 3.0;
    let pin_bot_off = -(outer_half + washer_t + cotter_r * 3.0 + 3.0);
    let pin_len = (outer_half + head_t * 0.5) - pin_bot_off;
    let pin_pt = [
        base_pt[0] + u[0] * hinge_u + axis[0] * cover_mid,
        base_pt[1] + u[1] * hinge_u + axis[1] * cover_mid,
        base_pt[2] + u[2] * hinge_u + axis[2] * cover_mid,
    ];
    cmd(
        "solid.cylinder",
        json!({
            "radius": pin_r,
            "height": pin_len,
            "base": [
                pin_pt[0] + v[0] * pin_bot_off,
                pin_pt[1] + v[1] * pin_bot_off,
                pin_pt[2] + v[2] * pin_bot_off,
            ],
            "axis": v,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": head_r,
            "height": head_t,
            "base": [
                pin_pt[0] + v[0] * outer_half,
                pin_pt[1] + v[1] * outer_half,
                pin_pt[2] + v[2] * outer_half,
            ],
            "axis": v,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    let w_start = -(outer_half + washer_t);
    cmd(
        "solid.cylinder",
        json!({
            "radius": washer_r,
            "height": washer_t,
            "base": [
                pin_pt[0] + v[0] * w_start,
                pin_pt[1] + v[1] * w_start,
                pin_pt[2] + v[2] * w_start,
            ],
            "axis": v,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    let cotter_v = -(outer_half + washer_t + cotter_r);
    cmd(
        "solid.cylinder",
        json!({
            "radius": cotter_r,
            "height": cotter_len,
            "base": [
                pin_pt[0] + v[0] * cotter_v - u[0] * (cotter_len * 0.5),
                pin_pt[1] + v[1] * cotter_v - u[1] * (cotter_len * 0.5),
                pin_pt[2] + v[2] * cotter_v - u[2] * (cotter_len * 0.5),
            ],
            "axis": u,
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: ManholeInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let dn = input.dn.unwrap_or(500.0);
    if !(150.0..=800.0).contains(&dn) {
        return Err(invalid(
            "dn",
            "人孔/手孔公称直径 DN 需在 150 ~ 800 mm 之间（手孔 150/200/250，人孔 400/450/500/600）",
        ));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let std_name = input
        .standard
        .as_deref()
        .unwrap_or("HG/T 21518-2014")
        .to_string();
    let rating = input
        .pressure_rating
        .as_deref()
        .unwrap_or("PN16")
        .to_string();
    let std_u = std_name.to_ascii_uppercase();
    crate::standards::spec::validate_manhole_spec(&std_name, dn, &rating)?;

    let supports_mfm_tg = manhole_supports_mfm_tg(&std_name);
    let facing = if supports_mfm_tg {
        let raw_f = input.facing.as_deref().unwrap_or("RF").trim().to_ascii_uppercase();
        if raw_f.contains("MFM") || raw_f.contains("凹凸") {
            "MFM".to_string()
        } else if raw_f.contains("TG") || raw_f.contains("榫槽") {
            "TG".to_string()
        } else {
            "RF".to_string()
        }
    } else {
        crate::standards::manhole::default_manhole_facing(&std_name, &rating).to_string()
    };
    let (cover_delta, h2_delta) = if supports_mfm_tg {
        manhole_facing_delta_mm(&facing)
    } else {
        (0.0, 0.0)
    };
    let mut mdims = catalog::manhole_dims(&std_name, dn, &rating);
    if cover_delta.abs() > 0.01 {
        mdims.cover_thk_mm = (mdims.cover_thk_mm + cover_delta).max(10.0);
    }
    if h2_delta.abs() > 0.01
        && (std_u.contains("21522") || std_u.contains("21523") || std_u.contains("21524"))
    {
        mdims.davit_h3_mm = (mdims.davit_h3_mm + h2_delta).max(120.0);
    }
    let od = mdims.pipe_od_mm;
    let std_neck = catalog::manhole_std_neck(&std_name, dn, &rating);
    let wall = input
        .neck_thickness_mm
        .filter(|v| *v > 0.0)
        .unwrap_or_else(|| std_neck.map(|(s, _, _)| s).unwrap_or(10.0));
    if !(4.0..=40.0).contains(&wall) {
        return Err(invalid(
            "neck_thickness_mm",
            "人孔筒节壁厚需在 4 ~ 40 mm 之间",
        ));
    }

    let is_handhole = dn <= 260.0
        || std_u.contains("21528")
        || std_u.contains("21529")
        || std_u.contains("21530")
        || std_u.contains("21531")
        || std_u.contains("21532")
        || std_u.contains("21533")
        || std_u.contains("21534")
        || std_u.contains("21535");
    let is_atm_21515 = std_u.contains("21515");
    let is_elliptical_21526 = std_u.contains("21526");
    let is_arch_cover = std_u.contains("21527");
    let is_hinged_handhole = std_u.contains("21532")
        || std_u.contains("21533")
        || std_u.contains("21534")
        || std_u.contains("21535");
    let (mech_spec, handle_spec) = manhole_attachment_specs(&std_name, dn, &mdims);

    let default_h1 = std_neck.map(|(_, h1, _)| h1).unwrap_or_else(|| {
        if is_handhole {
            (mdims.flange_thk_mm + mdims.cover_thk_mm + 120.0).max(180.0)
        } else {
            (mdims.flange_thk_mm + mdims.cover_thk_mm + 160.0).max(250.0)
        }
    });
    let projection = input
        .projection_mm
        .filter(|v| *v > 0.0)
        .unwrap_or(default_h1);
    if !(80.0..=1200.0).contains(&projection) {
        return Err(invalid(
            "projection_mm",
            "人孔/手孔高度 H1 需在 80 ~ 1200 mm 之间",
        ));
    }

    let rf_dims = catalog::manhole_rf_dims(&std_name, dn, &rating);
    let hub_dims = catalog::manhole_hub_dims(&std_name, dn, &rating, od);
    let with_davit = if is_handhole {
        is_hinged_handhole && input.with_davit.unwrap_or(true)
    } else if is_atm_21515 {
        false
    } else {
        input.with_davit.unwrap_or(true)
    };
    let flange_type = if std_u.contains("21515")
        || std_u.contains("21516")
        || std_u.contains("21519")
        || std_u.contains("21522")
        || std_u.contains("21525")
        || std_u.contains("21526")
        || std_u.contains("21527")
        || std_u.contains("21528")
        || std_u.contains("21529")
        || std_u.contains("21533")
        || std_u.contains("21534")
        || std_u.contains("21535")
        || std_u.contains("47021")
    {
        "PL"
    } else if std_u.contains("21517")
        || std_u.contains("21520")
        || std_u.contains("21523")
        || std_u.contains("21530")
    {
        "SO"
    } else {
        "WN"
    };
    let with_bolt_holes = input.with_bolt_holes.unwrap_or(true);
    let cut_opening = input.cut_opening.unwrap_or(false);

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &[
            "shell",
            "elliptical_head",
            "spherical_head",
            "dished_head",
            "flat_head",
        ],
        "人孔支持挂在筒节（shell）或封头（elliptical/spherical/dished/flat）上",
    )?;
    let parent_component = parent.component.clone();
    let parent_body = parent.body.clone();
    let di = parent.di_mm;
    let t_parent = parent.thickness_mm;

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| parent.material.clone());
    let host_material = catalog::host_material(&grade)?;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let (base_pt, axis, x_abs, axial_pos_stored) = if parent.kind == "shell" {
        let pos = input.axial_pos_mm.unwrap_or(parent.slot.length_mm / 2.0);
        let x = resolve_axial_x(&parent.slot, &axial_ref, pos, "父筒节")?;
        let d = radial_dir(input.angle_deg);
        let r_out = di / 2.0 + t_parent;
        ([x, d[1] * r_out, d[2] * r_out], d, x, pos)
    } else {
        let offset = input.radial_offset_mm.unwrap_or(0.0);
        let r_max = (di / 2.0 - od / 2.0 - 20.0).max(0.0);
        if offset < 0.0 || offset > r_max {
            return Err(invalid(
                "radial_offset_mm",
                format!("封头偏心距需在 0 ~ {r_max:.1} mm 之间"),
            ));
        }
        let sign = if parent.direction.eq_ignore_ascii_case("-X") {
            -1.0
        } else {
            1.0
        };
        let d_rad = radial_dir(input.angle_deg);
        let x_surf = head_outer_surface_x(&parent, offset);
        (
            [x_surf, d_rad[1] * offset, d_rad[2] * offset],
            [sign, 0.0, 0.0],
            x_surf,
            0.0,
        )
    };

    let id = doc.next_id("manhole");
    let tag = input.tag.clone().unwrap_or_else(|| {
        let n = doc
            .assembly()
            .map(|a| {
                a.attachments
                    .iter()
                    .filter(|t| t.params.get("is_manhole").and_then(|v| v.as_bool()) == Some(true))
                    .count()
                    + 1
            })
            .unwrap_or(1);
        if is_handhole {
            format!("H{n}")
        } else {
            format!("M{n}")
        }
    });
    control::progress(0.2, &format!("创建人孔 {tag}：{std_name} DN{dn:.0}"));

    let kind_cn = if is_handhole { "手孔" } else { "人孔" };
    let (_comp_id, comp_name, body) = create_component_named(
        &format!("MANHOLE_{tag}_DN{dn:.0}"),
        &format!("{kind_cn}_{tag}_DN{dn:.0}"),
    )?;
    let preview = store::is_preview();

    // 标准 H1 基准：壳体外表面（z=0）至法兰密封面（z=neck_h）。
    // 法兰盘底面位于 flange_bottom_z = H1 - b，RF 突面顶面恰好与 H1 齐平。
    let neck_h = projection;
    let rf_od = rf_dims.map(|(d, _)| d).unwrap_or(0.0);
    let rf_h = rf_dims.map(|(_, h)| h).unwrap_or(0.0);
    let flange_bottom_z = (neck_h - mdims.flange_thk_mm).max(0.0);
    let flange_base_thk = (mdims.flange_thk_mm - rf_h).max(4.0);
    let pt_along = |dist: f64| {
        [
            base_pt[0] + axis[0] * dist,
            base_pt[1] + axis[1] * dist,
            base_pt[2] + axis[2] * dist,
        ]
    };

    // 壳体内侧嵌入余量：消除大口径圆筒短节或封头偏心斜坡处的月牙形悬空缝。
    let neck_embed = if parent.kind == "flat_head" {
        t_parent
    } else {
        let r_out = di / 2.0 + t_parent;
        let r_pipe = od / 2.0;
        let sagitta = if r_out > r_pipe {
            r_out - (r_out * r_out - r_pipe * r_pipe).sqrt()
        } else {
            0.0
        };
        if parent.kind == "shell" {
            sagitta + t_parent
        } else {
            (sagitta + t_parent * 2.0).min(di * 0.18)
        }
    };

    let is_vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let (u, v) = ortho_basis_for(axis, is_vertical);

    let mut fastener_bodies: Vec<String> = Vec::new();
    if is_elliptical_21526 {
        // ====================================================================
        // HG/T 21526-2014 椭圆形回转盖快开人孔（450×350，PN6，FS 平面）
        // 短轴沿 u（铰链在 +u，A=255 mm > 短轴法兰半宽 230 mm；侧置把手在 -u），长轴沿 v。
        // 长轴外径/法兰/螺栓圆取自 mdims，短轴外径/法兰/螺栓圆取自 mdims.ellipse_short_mm。
        // ====================================================================
        let (od_short, flg_short, bc_short) = mdims
            .ellipse_short_mm
            .unwrap_or((382.0, 460.0, 420.0));
        let rx_out = od_short * 0.5;          // 191.0 (382/2)
        let ry_out = mdims.pipe_od_mm * 0.5;  // 241.0 (482/2)
        let rx_in = (rx_out - wall).max(120.0); // 175.0 (350/2)
        let ry_in = (ry_out - wall).max(150.0); // 225.0 (450/2)
        let rx_flg = flg_short * 0.5;         // 230.0 (460/2)
        let ry_flg = mdims.flange_od_mm * 0.5; // 280.0 (560/2)

        extrude_ellipse(
            &format!("{body}_椭圆短节外"),
            pt_along(-neck_embed),
            u,
            v,
            rx_out,
            ry_out,
            neck_h + neck_embed,
            "new",
            &body,
        )?;
        if preview {
            extrude_ellipse(
                &format!("{body}_椭圆法兰衬"),
                pt_along(flange_bottom_z),
                u,
                v,
                rx_flg,
                ry_flg,
                mdims.flange_thk_mm + mdims.cover_thk_mm + 4.0,
                "join",
                &body,
            )?;
        }
        if !preview {
            extrude_ellipse(
                &format!("{body}_椭圆短节内"),
                pt_along(-neck_embed - 10.0),
                u,
                v,
                rx_in,
                ry_in,
                neck_h + neck_embed + 20.0,
                "cut",
                &body,
            )?;

            // 椭圆形法兰环
            let flg_body = format!("{body}_椭圆法兰");
            extrude_ellipse(
                &format!("{body}_椭圆法兰外"),
                pt_along(flange_bottom_z),
                u,
                v,
                rx_flg,
                ry_flg,
                mdims.flange_thk_mm,
                "new",
                &flg_body,
            )?;
            extrude_ellipse(
                &format!("{body}_椭圆法兰内"),
                pt_along(flange_bottom_z - 10.0),
                u,
                v,
                rx_in,
                ry_in,
                mdims.flange_thk_mm + 20.0,
                "cut",
                &flg_body,
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [flg_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;

            // FS 平面垫片（3 mm）
            let gasket_h = 3.0_f64;
            let gsk_body = format!("{body}_椭圆垫片");
            extrude_ellipse(
                &format!("{body}_椭圆垫片外"),
                pt_along(neck_h - 0.2),
                u,
                v,
                rx_out + 18.0,
                ry_out + 18.0,
                gasket_h + 0.4,
                "new",
                &gsk_body,
            )?;
            extrude_ellipse(
                &format!("{body}_椭圆垫片内"),
                pt_along(neck_h - 5.0),
                u,
                v,
                rx_in,
                ry_in,
                gasket_h + 10.0,
                "cut",
                &gsk_body,
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [gsk_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;

            // 椭圆形平盖（25 mm，无 RF 突面）
            let cover_z = neck_h + gasket_h;
            let cover_body = format!("{body}_椭圆盖");
            extrude_ellipse(
                &format!("{body}_椭圆盖外"),
                pt_along(cover_z),
                u,
                v,
                rx_flg,
                ry_flg,
                mdims.cover_thk_mm,
                "new",
                &cover_body,
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [cover_body],
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;

            // 8×M24×120 活节螺栓沿椭圆周边均布（避开 +u 铰链与 -u 把手）
            if with_bolt_holes && mdims.bolt_count > 0 {
                let rx_bc = bc_short * 0.5;
                let ry_bc = mdims.bolt_circle_mm * 0.5;
                let cover_face = cover_z + mdims.cover_thk_mm;
                let stack_h = cover_face - flange_bottom_z;
                let (_, nut_h) = hex_nut_dims_mm(mdims.bolt_dia_mm);
                let (_, washer_t) = washer_dims_mm(mdims.bolt_dia_mm);
                let stud_len = mdims
                    .bolt_len_mm
                    .max(stack_h + 2.0 * (washer_t + nut_h) + 12.0);
                let stud_start = flange_bottom_z - (stud_len - stack_h) * 0.5;
                let mut bolt_tools = Vec::new();
                for i in 0..mdims.bolt_count {
                    let th = (i as f64 + 0.5) * std::f64::consts::TAU / (mdims.bolt_count as f64);
                    let px = rx_bc * th.cos();
                    let py = ry_bc * th.sin();
                    let p_stud = [
                        base_pt[0] + u[0] * px + v[0] * py + axis[0] * stud_start,
                        base_pt[1] + u[1] * px + v[1] * py + axis[1] * stud_start,
                        base_pt[2] + u[2] * px + v[2] * py + axis[2] * stud_start,
                    ];
                    let bnm = format!("{body}_椭圆螺栓{i}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": mdims.bolt_dia_mm * 0.5,
                            "height": stud_len,
                            "base": p_stud,
                            "axis": axis,
                            "operation": "new",
                            "body_name": bnm,
                        }),
                    )?;
                    bolt_tools.push(bnm);
                    // 顶部螺母压紧环
                    let nnm = format!("{body}_椭圆螺母{i}");
                    let p_nut = [
                        base_pt[0] + u[0] * px + v[0] * py + axis[0] * (cover_face + washer_t),
                        base_pt[1] + u[1] * px + v[1] * py + axis[1] * (cover_face + washer_t),
                        base_pt[2] + u[2] * px + v[2] * py + axis[2] * (cover_face + washer_t),
                    ];
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": mdims.bolt_dia_mm * 0.85,
                            "height": nut_h,
                            "base": p_nut,
                            "axis": axis,
                            "operation": "new",
                            "body_name": nnm,
                        }),
                    )?;
                    bolt_tools.push(nnm);
                }
                cmd(
                    "solid.combine",
                    json!({
                        "target": body,
                        "tools": bolt_tools,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
            }

            // 单侧铰链（+u，A=255 mm）+ 侧置水平 U 形把手（-u，160×60）
            if with_davit {
                let cover_mid = cover_z + mdims.cover_thk_mm * 0.5;
                if let ManholeMechanismSpec::ThreeLugCompactHinge {
                    pin_center_a_mm,
                    pin_d_mm,
                } = mech_spec
                {
                    let pin_r = (pin_d_mm * 0.5).max(8.0);
                    let hinge_u = pin_center_a_mm.max(rx_flg + 20.0);
                    add_three_lug_hinge(
                        &body,
                        base_pt,
                        u,
                        v,
                        axis,
                        rx_flg,
                        flange_bottom_z,
                        mdims.flange_thk_mm,
                        cover_mid,
                        mdims.cover_thk_mm,
                        hinge_u,
                        pin_r,
                    )?;
                }
                if let ManholeHandleSpec::SideEdge {
                    bar_len_mm,
                    height_mm,
                    leg_r_mm,
                } = handle_spec
                {
                    let neg_u = [-u[0], -u[1], -u[2]];
                    let v_ratio = ((bar_len_mm * 0.5 + leg_r_mm) / ry_flg.max(1.0)).min(0.95);
                    let x_chord = rx_flg * (1.0 - v_ratio * v_ratio).max(0.0).sqrt();
                    let x_root = (x_chord - 6.0).max(0.0);
                    let extra_len = (rx_flg - x_root).max(0.0);
                    let grip_center = [
                        base_pt[0] - u[0] * x_root + axis[0] * cover_mid,
                        base_pt[1] - u[1] * x_root + axis[1] * cover_mid,
                        base_pt[2] - u[2] * x_root + axis[2] * cover_mid,
                    ];
                    add_u_handle(
                        &body,
                        "椭圆侧拉手",
                        grip_center,
                        neg_u,
                        v,
                        bar_len_mm,
                        height_mm + extra_len,
                        leg_r_mm,
                    )?;
                }
            }

            cmd(
                "material.assign",
                json!({ "bodies": [body], "material": host_material }),
            )?;
        }
    } else {
        // ====================================================================
        // 标准圆形人孔与手孔（HG/T 21515~21525、21527、21528~21535、NB/T 47021）
        // ====================================================================
        // 1) 人孔短节：底端 -neck_embed 至法兰底面内侧（neck_h - rf_h）
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0,
                "height": (neck_h - rf_h) + neck_embed,
                "base": pt_along(-neck_embed),
                "axis": axis,
                "operation": "new",
                "body_name": body,
            }),
        )?;

        if preview {
            // 实时预览轻量包络：补 1 步法兰+盖板外径包络盘，300 ms 内核对人孔方位与高度 H1
            cmd(
                "solid.cylinder",
                json!({
                    "radius": mdims.flange_od_mm / 2.0,
                    "height": mdims.flange_thk_mm + mdims.cover_thk_mm + 4.0,
                    "base": pt_along(flange_bottom_z),
                    "axis": axis,
                    "operation": "join",
                    "targets": [body],
                }),
            )?;
        }

        if !preview {
            // 1a) 带颈对焊（WN）与带颈平焊（SO）的标准锥颈（轮毂），紧贴法兰背面（flange_bottom_z）向下延伸
            if let Some((hub_od, hub_len)) = hub_dims {
                if hub_len > 2.0 && hub_od > od + 0.5 {
                    let hub_base_z = (flange_bottom_z - hub_len).max(-neck_embed * 0.5);
                    let actual_hub_h = (flange_bottom_z - hub_base_z + 1.5).max(3.0);
                    cmd(
                        "solid.cone",
                        json!({
                            "radius": od / 2.0,
                            "top_radius": hub_od / 2.0,
                            "height": actual_hub_h,
                            "base": pt_along(hub_base_z),
                            "axis": axis,
                            "operation": "join",
                            "targets": [body],
                        }),
                    )?;
                }
            }

            cmd(
                "solid.cylinder",
                json!({
                    "radius": od / 2.0 - wall,
                    "height": neck_h + neck_embed + 30.0,
                    "base": pt_along(-neck_embed - 10.0),
                    "axis": axis,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;

            // 2) 人孔专用法兰盘（底面 flange_bottom_z，密封面精确位于 neck_h = H1）
            let flg_body = format!("{body}_法兰");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": mdims.flange_od_mm / 2.0,
                    "height": flange_base_thk,
                    "base": pt_along(flange_bottom_z),
                    "axis": axis,
                    "operation": "new",
                    "body_name": flg_body,
                }),
            )?;
            if rf_od > od + 4.0 && rf_h > 0.0 {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": rf_od / 2.0,
                        "height": rf_h + 0.5,
                        "base": pt_along(neck_h - rf_h - 0.5),
                        "axis": axis,
                        "operation": "join",
                        "targets": [flg_body],
                    }),
                )?;
                if facing == "MFM" {
                    let fm_od = (rf_od - 16.0).max(od + 8.0);
                    if fm_od > od + 4.0 && fm_od < rf_od - 2.0 {
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": fm_od * 0.5,
                                "height": 4.2,
                                "base": pt_along(neck_h - 4.0),
                                "axis": axis,
                                "operation": "cut",
                                "targets": [flg_body],
                            }),
                        )?;
                    }
                } else if facing == "TG" {
                    let g_id = (od + 12.0).max(rf_od - 36.0);
                    let g_od = (rf_od - 10.0).max(g_id + 6.0);
                    if g_od > g_id + 2.0 && g_od < rf_od - 2.0 {
                        annular_ring_op(
                            &flg_body,
                            "法兰榫槽",
                            pt_along(neck_h - 4.0),
                            axis,
                            g_id * 0.5,
                            g_od * 0.5,
                            4.2,
                            "cut",
                        )?;
                    }
                }
            }
            cmd(
                "solid.cylinder",
                json!({
                    "radius": od / 2.0 - wall,
                    "height": mdims.flange_thk_mm + 20.0,
                    "base": pt_along(flange_bottom_z - 10.0),
                    "axis": axis,
                    "operation": "cut",
                    "targets": [flg_body],
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [flg_body],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;

            // 3) 垫片（起于密封面 neck_h）+ 人孔盖板（背面同步带 RF 配合台肩）
            let pn_gsk = catalog::pn_gasket_dims(&rating, dn);
            let gasket_h = if rf_dims.is_some() {
                pn_gsk.map(|g| g.wind_thk_mm).unwrap_or(4.5)
            } else {
                3.0
            };
            let gasket_od = pn_gsk
                .map(|g| g.d4_mm)
                .or_else(|| rf_dims.map(|(d, _)| (d - 2.0).max(od + 20.0)))
                .unwrap_or_else(|| {
                    if mdims.bolt_circle_mm > od + 20.0 {
                        (mdims.bolt_circle_mm - mdims.bolt_hole_mm - 4.0).max(od + 20.0)
                    } else {
                        (mdims.flange_od_mm - 12.0).max(od + 16.0)
                    }
                });
            let gasket_id = pn_gsk
                .map(|g| g.d1_mm)
                .unwrap_or_else(|| (od - 2.0 * wall).max(dn));
            annular_ring_op(
                &body,
                "垫片",
                pt_along(neck_h - 0.2),
                axis,
                gasket_id * 0.5,
                gasket_od * 0.5,
                gasket_h + 0.4,
                "join",
            )?;

            let cover_z = neck_h + gasket_h + rf_h;
            let cover_face = cover_z + mdims.cover_thk_mm;
            let cover_mid = cover_z + mdims.cover_thk_mm * 0.5;
            let cover_body = format!("{body}_盖板");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": mdims.flange_od_mm / 2.0,
                    "height": mdims.cover_thk_mm,
                    "base": pt_along(cover_z),
                    "axis": axis,
                    "operation": "new",
                    "body_name": cover_body,
                }),
            )?;
            if rf_od > od + 4.0 && rf_h > 0.0 {
                let neg_axis = [-axis[0], -axis[1], -axis[2]];
                if facing == "MFM" {
                    let fm_od = (rf_od - 16.0).max(od + 8.0);
                    let m_od = (fm_od - 1.0).max(od + 4.0);
                    annular_ring_op(
                        &cover_body,
                        "盖凹凸面",
                        pt_along(cover_z + 0.3),
                        neg_axis,
                        0.0,
                        m_od * 0.5,
                        rf_h + 2.8,
                        "join",
                    )?;
                } else if facing == "TG" {
                    let g_id = (od + 12.0).max(rf_od - 36.0);
                    let g_od = (rf_od - 10.0).max(g_id + 6.0);
                    if g_od > g_id + 2.0 && g_od < rf_od - 2.0 {
                        annular_ring_op(
                            &cover_body,
                            "盖凸榫",
                            pt_along(cover_z + 0.3),
                            neg_axis,
                            (g_id + 0.5) * 0.5,
                            (g_od - 0.5) * 0.5,
                            rf_h + 2.8,
                            "join",
                        )?;
                    } else {
                        annular_ring_op(
                            &cover_body,
                            "盖突面",
                            pt_along(cover_z + 0.3),
                            neg_axis,
                            0.0,
                            rf_od * 0.5,
                            rf_h + 0.3,
                            "join",
                        )?;
                    }
                } else {
                    annular_ring_op(
                        &cover_body,
                        "盖突面",
                        pt_along(cover_z + 0.3),
                        neg_axis,
                        0.0,
                        rf_od * 0.5,
                        rf_h + 0.3,
                        "join",
                    )?;
                }
            }

            // HG/T 21527-2014 回转拱盖快开人孔：按标准球冠半径 R = DN 精确分 6 段生成平滑球冠拱盖。
            if is_arch_cover {
                let sphere_r = dn.max(od * 0.52);
                let dome_r0 = (od * 0.5).min(sphere_r * 0.96);
                let dome_h = (sphere_r - (sphere_r * sphere_r - dome_r0 * dome_r0).sqrt()).max(45.0);
                let arch_base_z = cover_face;
                let n_tiers = 6_usize;
                for i in 0..n_tiers {
                    let f0 = (i as f64) / (n_tiers as f64);
                    let f1 = ((i + 1) as f64) / (n_tiers as f64);
                    let z0 = dome_h * f0;
                    let z1 = dome_h * f1;
                    let dy0 = sphere_r - dome_h + z0;
                    let dy1 = sphere_r - dome_h + z1;
                    let r0 = (sphere_r * sphere_r - dy0 * dy0).max(0.0).sqrt().max(2.0);
                    let r1 = (sphere_r * sphere_r - dy1 * dy1).max(0.0).sqrt().max(2.0);
                    cmd(
                        "solid.cone",
                        json!({
                            "radius": r0,
                            "top_radius": r1,
                            "height": (z1 - z0) + 0.5,
                            "base": pt_along(arch_base_z + z0 - 0.25),
                            "axis": axis,
                            "operation": "join",
                            "targets": [cover_body],
                        }),
                    )?;
                }
            }
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [cover_body],
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;

            // 4) 标准均布螺栓孔 + 全螺纹螺柱 + GB/T 97.1 平垫圈 + GB/T 6170 正六角双螺母阵列
            if with_bolt_holes && mdims.bolt_count > 0 {
                let r_bc = mdims.bolt_circle_mm / 2.0;
                let stack_h = cover_face - flange_bottom_z;
                let hole_h = stack_h + 20.0;
                cut_bolt_circle_pattern(
                    &body,
                    &body,
                    base_pt,
                    axis,
                    u,
                    v,
                    r_bc,
                    mdims.bolt_hole_mm / 2.0,
                    flange_bottom_z - 10.0,
                    hole_h,
                    mdims.bolt_count,
                    true,
                )?;

                let (_, nut_h) = hex_nut_dims_mm(mdims.bolt_dia_mm);
                let (_, washer_t) = washer_dims_mm(mdims.bolt_dia_mm);
                let min_stud = stack_h + 2.0 * (washer_t + nut_h) + 12.0;
                let stud_len = mdims.bolt_len_mm.max(min_stud);
                let stud_start = flange_bottom_z - (stud_len - stack_h) * 0.5;
                fastener_bodies = add_stud_hex_nuts_ring(
                    &body,
                    "人孔",
                    base_pt,
                    axis,
                    u,
                    v,
                    r_bc,
                    mdims.bolt_dia_mm,
                    stud_start,
                    stud_len,
                    &[flange_bottom_z - washer_t - nut_h, cover_face + washer_t],
                    &[flange_bottom_z - washer_t, cover_face],
                    mdims.bolt_count,
                    true,
                )?;
            }

            // 5) 附属件（基于强类型 ManholeMechanismSpec / ManholeHandleSpec 契约分流）
            let flange_od = mdims.flange_od_mm;
            let flange_thk = mdims.flange_thk_mm;
            let cover_thk = mdims.cover_thk_mm;

            if with_davit {
                match mech_spec {
                    ManholeMechanismSpec::RotaryQuickYoke {
                        half_post_a_mm,
                        yoke_len_mm,
                        crank_len_mm,
                        total_h2_mm,
                    } => {
                        // HG/T 21525-2014（常压旋柄快开人孔）与 HG/T 21534-2014（手孔）：
                        // 两侧立柱置于 ±A/2（盖板外侧），配底部支耳连接法兰，
                        // 顶部跨接横梁 L + 中央 Tr50×8 丝杠（r=25 mm）+ 顶部旋柄横杆 L1。
                        let post_span_r = if is_handhole {
                            (flange_od * 0.5 + 16.0).max(od * 0.5 + 24.0)
                        } else {
                            half_post_a_mm.max(flange_od * 0.5 + 25.0)
                        };
                        let post_r = if is_handhole { 8.0 } else { 14.0 };
                        let yoke_clear = if is_handhole { 32.0 } else { 58.0 };
                        let yoke_z = cover_face + yoke_clear;
                        let post_start = flange_bottom_z + flange_thk * 0.5;
                        let post_h = (yoke_z - post_start).max(50.0);
                        let yoke_len = if is_handhole {
                            2.0 * post_span_r + 30.0
                        } else {
                            yoke_len_mm.max(2.0 * post_span_r + 40.0)
                        };
                        let mut yoke_tools = Vec::new();
                        for (j, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
                            // 法兰侧伸支承耳板，把外置立柱可靠焊在法兰盘上
                            let lug_dir = [u[0] * sgn, u[1] * sgn, u[2] * sgn];
                            let yoke_lug_root = (circular_rim_chord_x(flange_od * 0.5, post_r * 1.1) - 12.0).max(0.0);
                            add_hinge_lug(
                                &body,
                                &format!("{body}_立柱座{j}"),
                                base_pt,
                                lug_dir,
                                v,
                                axis,
                                yoke_lug_root,
                                post_span_r + post_r + 10.0,
                                flange_bottom_z,
                                flange_bottom_z + flange_thk,
                                0.0,
                                post_r * 2.2,
                            )?;
                            let nm = format!("{body}_立柱{j}");
                            let p = [
                                base_pt[0] + u[0] * (sgn * post_span_r) + axis[0] * post_start,
                                base_pt[1] + u[1] * (sgn * post_span_r) + axis[1] * post_start,
                                base_pt[2] + u[2] * (sgn * post_span_r) + axis[2] * post_start,
                            ];
                            cmd(
                                "solid.cylinder",
                                json!({
                                    "radius": post_r,
                                    "height": post_h + post_r * 0.8,
                                    "base": p,
                                    "axis": axis,
                                    "operation": "new",
                                    "body_name": nm,
                                }),
                            )?;
                            yoke_tools.push(nm);
                        }
                        // 压紧横梁（全长 L，沿 u 跨接两侧立柱）
                        let bar_nm = format!("{body}_横梁");
                        let bar_p = [
                            base_pt[0] - u[0] * (yoke_len * 0.5) + axis[0] * yoke_z,
                            base_pt[1] - u[1] * (yoke_len * 0.5) + axis[1] * yoke_z,
                            base_pt[2] - u[2] * (yoke_len * 0.5) + axis[2] * yoke_z,
                        ];
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": post_r * 1.15,
                                "height": yoke_len,
                                "base": bar_p,
                                "axis": u,
                                "operation": "new",
                                "body_name": bar_nm,
                            }),
                        )?;
                        yoke_tools.push(bar_nm);
                        // 中央 Tr50×8 压紧丝杠（r=25 mm）
                        let screw_r = if is_handhole { 10.0 } else { 25.0 };
                        let screw_h = if is_handhole {
                            yoke_clear + 48.0
                        } else {
                            (total_h2_mm - neck_h).clamp(yoke_clear + 80.0, 220.0)
                        };
                        let screw_nm = format!("{body}_丝杠");
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": screw_r,
                                "height": screw_h,
                                "base": pt_along(cover_face - 2.0),
                                "axis": axis,
                                "operation": "new",
                                "body_name": screw_nm,
                            }),
                        )?;
                        yoke_tools.push(screw_nm);
                        // 顶部旋柄横杆（长度 L1 = crank_len_mm）
                        let spin_len = if is_handhole {
                            160.0
                        } else {
                            crank_len_mm.max(400.0)
                        };
                        let spin_r = if is_handhole { 7.0 } else { 12.0 };
                        let spin_z = cover_face - 2.0 + screw_h - spin_r;
                        let spin_nm = format!("{body}_旋柄");
                        let spin_p = [
                            base_pt[0] - v[0] * (spin_len * 0.5) + axis[0] * spin_z,
                            base_pt[1] - v[1] * (spin_len * 0.5) + axis[1] * spin_z,
                            base_pt[2] - v[2] * (spin_len * 0.5) + axis[2] * spin_z,
                        ];
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": spin_r,
                                "height": spin_len,
                                "base": spin_p,
                                "axis": v,
                                "operation": "new",
                                "body_name": spin_nm,
                            }),
                        )?;
                        yoke_tools.push(spin_nm);
                        cmd(
                            "solid.combine",
                            json!({
                                "target": body,
                                "tools": yoke_tools,
                                "operation": "join",
                                "touching": "one_body",
                                "keep_tools": false,
                            }),
                        )?;
                    }
                    ManholeMechanismSpec::VerticalDavit {
                        center_a_mm,
                        sleeve_h_mm,
                        arm_d_mm,
                        total_h3_mm,
                    } => {
                        // HG/T 21519/21520/21521-2014 垂直吊盖人孔（图 2.0.1）：
                        // 支承板 + 200 mm 无缝钢管套筒 + 环 + 折弯转臂（d=36/48）+ 吊钩/吊环。
                        let hinge_u = center_a_mm.max(flange_od * 0.5 + 40.0);
                        let arm_r = (arm_d_mm * 0.5).max(16.0);
                        let sleeve_r = arm_r + 8.0;
                        let collar_r = sleeve_r + 6.0;
                        let sleeve_h = sleeve_h_mm.max(180.0);
                        let anchor_z = flange_bottom_z + flange_thk * 0.5;

                        let vdav_root = (circular_rim_chord_x(flange_od * 0.5, sleeve_r * 1.1) - 14.0).max(0.0);
                        add_hinge_lug(
                            &body,
                            &format!("{body}_垂直吊柱座"),
                            base_pt,
                            u,
                            v,
                            axis,
                            vdav_root,
                            hinge_u + sleeve_r + 10.0,
                            flange_bottom_z,
                            flange_bottom_z + flange_thk.min(24.0),
                            0.0,
                            sleeve_r * 2.2,
                        )?;

                        let anchor_pt = [
                            base_pt[0] + u[0] * hinge_u + axis[0] * anchor_z,
                            base_pt[1] + u[1] * hinge_u + axis[1] * anchor_z,
                            base_pt[2] + u[2] * hinge_u + axis[2] * anchor_z,
                        ];
                        let world_up = if is_vertical {
                            [1.0, 0.0, 0.0]
                        } else {
                            [0.0, 0.0, 1.0]
                        };
                        let side_mounted = dot3(axis, world_up).abs() < 0.85;
                        let up_dir = if side_mounted { world_up } else { axis };

                        let sleeve_base = [
                            anchor_pt[0] - up_dir[0] * (sleeve_h * 0.5),
                            anchor_pt[1] - up_dir[1] * (sleeve_h * 0.5),
                            anchor_pt[2] - up_dir[2] * (sleeve_h * 0.5),
                        ];
                        let collar_base = [
                            anchor_pt[0] + up_dir[0] * (sleeve_h * 0.5),
                            anchor_pt[1] + up_dir[1] * (sleeve_h * 0.5),
                            anchor_pt[2] + up_dir[2] * (sleeve_h * 0.5),
                        ];
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": sleeve_r,
                                "height": sleeve_h,
                                "base": sleeve_base,
                                "axis": up_dir,
                                "operation": "join",
                                "targets": [body],
                            }),
                        )?;
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": collar_r,
                                "height": 20.0,
                                "base": collar_base,
                                "axis": up_dir,
                                "operation": "join",
                                "targets": [body],
                            }),
                        )?;
                        // 套筒下端对称止推环，消除直桶平底生硬感
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": collar_r,
                                "height": 14.0,
                                "base": [
                                    sleeve_base[0] - up_dir[0] * 14.0,
                                    sleeve_base[1] - up_dir[1] * 14.0,
                                    sleeve_base[2] - up_dir[2] * 14.0,
                                ],
                                "axis": up_dir,
                                "operation": "join",
                                "targets": [body],
                            }),
                        )?;

                        let davit_h3 = if total_h3_mm > 50.0 {
                            total_h3_mm
                        } else {
                            500.0
                        };
                        if side_mounted {
                            let cover_pt = pt_along(cover_mid);
                            let cover_h = dot3(cover_pt, up_dir);
                            let sleeve_h_proj = dot3(sleeve_base, up_dir);
                            let post_top_h = cover_h + davit_h3;
                            let post_total_h = (post_top_h - sleeve_h_proj).max(sleeve_h + 120.0);
                            let target_top_h = sleeve_h_proj + post_total_h;
                            let anchor_h = dot3(anchor_pt, up_dir);
                            let arm_start = [
                                anchor_pt[0] + up_dir[0] * (target_top_h - anchor_h),
                                anchor_pt[1] + up_dir[1] * (target_top_h - anchor_h),
                                anchor_pt[2] + up_dir[2] * (target_top_h - anchor_h),
                            ];
                            let arm_end = [
                                cover_pt[0] + up_dir[0] * (target_top_h - cover_h),
                                cover_pt[1] + up_dir[1] * (target_top_h - cover_h),
                                cover_pt[2] + up_dir[2] * (target_top_h - cover_h),
                            ];
                            let dx = arm_end[0] - arm_start[0];
                            let dy = arm_end[1] - arm_start[1];
                            let dz = arm_end[2] - arm_start[2];
                            let arm_len = (dx * dx + dy * dy + dz * dz).sqrt().max(10.0);
                            let arm_dir = [dx / arm_len, dy / arm_len, dz / arm_len];
                            let post_clear = (post_total_h - sleeve_h - 20.0).max(arm_r * 1.4);
                            add_bent_davit_arm(
                                &body,
                                "垂直吊臂",
                                sleeve_base,
                                up_dir,
                                arm_dir,
                                post_total_h,
                                post_clear,
                                arm_len,
                                arm_r * 1.35,
                                arm_r,
                            )?;
                            let eye_bottom_h = cover_h + flange_od * 0.5 - 15.0;
                            let eye_h = (target_top_h - eye_bottom_h).max(40.0);
                            let eye_r = (arm_r * 0.58).max(9.0);
                            let eye_base = [
                                arm_end[0] - up_dir[0] * eye_h,
                                arm_end[1] - up_dir[1] * eye_h,
                                arm_end[2] - up_dir[2] * eye_h,
                            ];
                            // 横臂吊点套箍（消除细吊杆直角硬捅横臂底面）
                            let clamp_w = (arm_r * 2.1).max(36.0);
                            cmd(
                                "solid.cylinder",
                                json!({
                                    "radius": arm_r + 6.5,
                                    "height": clamp_w,
                                    "base": [
                                        arm_end[0] - arm_dir[0] * (clamp_w * 0.5),
                                        arm_end[1] - arm_dir[1] * (clamp_w * 0.5),
                                        arm_end[2] - arm_dir[2] * (clamp_w * 0.5),
                                    ],
                                    "axis": arm_dir,
                                    "operation": "join",
                                    "targets": [body],
                                }),
                            )?;
                            // 吊杆主体 + 顶部锁紧锥肩（顶面直达横臂中心线且完全收束于套箍内，消除月牙缝隙）
                            cmd(
                                "solid.cylinder",
                                json!({
                                    "radius": eye_r,
                                    "height": eye_h,
                                    "base": eye_base,
                                    "axis": up_dir,
                                    "operation": "join",
                                    "targets": [body],
                                }),
                            )?;
                            let collar_cone_h = arm_r + 18.0;
                            let collar_cone_top_r =
                                (eye_r * 1.55).min(arm_r + 2.0).min(clamp_w * 0.46);
                            cmd(
                                "solid.cone",
                                json!({
                                    "radius": eye_r * 1.25,
                                    "top_radius": collar_cone_top_r,
                                    "height": collar_cone_h,
                                    "base": [
                                        arm_end[0] - up_dir[0] * collar_cone_h,
                                        arm_end[1] - up_dir[1] * collar_cone_h,
                                        arm_end[2] - up_dir[2] * collar_cone_h,
                                    ],
                                    "axis": up_dir,
                                    "operation": "join",
                                    "targets": [body],
                                }),
                            )?;
                            // 盖顶同轴圆台焊接座（沿 up_dir 埋入盖板圆弧并钳位在盖板厚度内，避免扁方片印记与侧向悬出）
                            let boss_bot_r = (cover_thk * 0.44)
                                .min(eye_r * 1.85)
                                .max(eye_r * 1.25);
                            let boss_top_r = (eye_r * 1.22).min(boss_bot_r);
                            cmd(
                                "solid.cone",
                                json!({
                                    "radius": boss_bot_r,
                                    "top_radius": boss_top_r,
                                    "height": 34.0,
                                    "base": [
                                        eye_base[0] - up_dir[0] * 6.0,
                                        eye_base[1] - up_dir[1] * 6.0,
                                        eye_base[2] - up_dir[2] * 6.0,
                                    ],
                                    "axis": up_dir,
                                    "operation": "join",
                                    "targets": [body],
                                }),
                            )?;
                        } else {
                            let post_top_dist = cover_face + (davit_h3 * 0.45).clamp(180.0, 300.0);
                            let post_total_h =
                                (post_top_dist - (anchor_z - sleeve_h * 0.5)).max(220.0);
                            let post_clear = (post_total_h - sleeve_h - 20.0).max(arm_r * 1.4);
                            add_bent_davit_arm(
                                &body,
                                "垂直吊臂",
                                sleeve_base,
                                axis,
                                [-u[0], -u[1], -u[2]],
                                post_total_h,
                                post_clear,
                                hinge_u,
                                arm_r,
                                arm_r,
                            )?;
                            let eye_h = (post_top_dist - cover_face + 6.0).max(40.0);
                            cmd(
                                "solid.cylinder",
                                json!({
                                    "radius": (arm_r * 0.55).max(8.0),
                                    "height": eye_h,
                                    "base": pt_along(cover_face - 6.0),
                                    "axis": axis,
                                    "operation": "join",
                                    "targets": [body],
                                }),
                            )?;
                        }
                    }
                    ManholeMechanismSpec::HorizontalDavit {
                        center_a_mm,
                        sleeve_h_mm,
                        arm_d_mm,
                        top_h2_mm,
                    } => {
                        // HG/T 21522/21523/21524-2014 水平吊盖人孔（图 2.0.1）：
                        // 支承板焊于颈管/法兰侧 + 130 mm 无缝钢管套筒 + 环 + 折弯转臂（顶高 H2）+ 中央吊钩与吊环。
                        let hinge_u = center_a_mm.max(flange_od * 0.5 + 35.0);
                        let arm_r = (arm_d_mm * 0.5).max(16.0);
                        let sleeve_r = arm_r + 8.0;
                        let collar_r = sleeve_r + 6.0;
                        let sleeve_h = sleeve_h_mm.max(120.0);
                        let sleeve_top_z = (flange_bottom_z + flange_thk * 0.5).min(neck_h - 8.0);
                        let sleeve_bot_z = (sleeve_top_z - sleeve_h).max(10.0);
                        let sup_z = (sleeve_bot_z + sleeve_top_z) * 0.5;

                        let hdav_root = (circular_rim_chord_x(od * 0.5, sleeve_r * 1.1) - 8.0).max(0.0);
                        add_hinge_lug(
                            &body,
                            &format!("{body}_水平吊臂座"),
                            base_pt,
                            u,
                            v,
                            axis,
                            hdav_root,
                            hinge_u + sleeve_r + 10.0,
                            sup_z - 10.0,
                            sup_z + 10.0,
                            0.0,
                            sleeve_r * 2.2,
                        )?;

                        let sleeve_base = [
                            base_pt[0] + u[0] * hinge_u + axis[0] * sleeve_bot_z,
                            base_pt[1] + u[1] * hinge_u + axis[1] * sleeve_bot_z,
                            base_pt[2] + u[2] * hinge_u + axis[2] * sleeve_bot_z,
                        ];
                        let collar_base = [
                            base_pt[0] + u[0] * hinge_u + axis[0] * sleeve_top_z,
                            base_pt[1] + u[1] * hinge_u + axis[1] * sleeve_top_z,
                            base_pt[2] + u[2] * hinge_u + axis[2] * sleeve_top_z,
                        ];
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": sleeve_r,
                                "height": sleeve_top_z - sleeve_bot_z,
                                "base": sleeve_base,
                                "axis": axis,
                                "operation": "join",
                                "targets": [body],
                            }),
                        )?;
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": collar_r,
                                "height": 20.0,
                                "base": collar_base,
                                "axis": axis,
                                "operation": "join",
                                "targets": [body],
                            }),
                        )?;

                        let arm_top_z = (neck_h + top_h2_mm).max(cover_face + 110.0);
                        let post_clear = (arm_top_z - (sleeve_top_z + 20.0)).max(arm_r * 1.4);
                        add_bent_davit_arm(
                            &body,
                            "水平吊臂",
                            sleeve_base,
                            axis,
                            [-u[0], -u[1], -u[2]],
                            arm_top_z - sleeve_bot_z,
                            post_clear,
                            hinge_u,
                            arm_r,
                            arm_r,
                        )?;
                        let eye_h = (arm_top_z - cover_face + 6.0).max(40.0);
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": (arm_r * 0.55).max(8.0),
                                "height": eye_h,
                                "base": pt_along(cover_face - 6.0),
                                "axis": axis,
                                "operation": "join",
                                "targets": [body],
                            }),
                        )?;
                    }
                    ManholeMechanismSpec::FourLugSwingHinge {
                        pin_center_a_mm,
                        span_l_mm,
                        pin_d_mm,
                    } => {
                        // HG/T 21516/21517/21518、NB/T 47021：4 耳板跨距 L 回转铰链
                        let pin_r = (pin_d_mm * 0.5).max(6.0);
                        let hinge_u = pin_center_a_mm.max(flange_od * 0.5 + 30.0);
                        add_four_lug_hinge(
                            &body,
                            base_pt,
                            u,
                            v,
                            axis,
                            flange_od,
                            flange_bottom_z,
                            flange_thk,
                            cover_mid,
                            cover_thk,
                            hinge_u,
                            span_l_mm,
                            pin_r,
                        )?;
                    }
                    ManholeMechanismSpec::ThreeLugCompactHinge {
                        pin_center_a_mm,
                        pin_d_mm,
                    } => {
                        // HG/T 21527 拱盖快开与带铰链手孔：3 耳板紧凑铰链
                        let pin_r = (pin_d_mm * 0.5).max(6.0);
                        let hinge_u = pin_center_a_mm.max(flange_od * 0.5 + 30.0);
                        add_three_lug_hinge(
                            &body,
                            base_pt,
                            u,
                            v,
                            axis,
                            flange_od * 0.5,
                            flange_bottom_z,
                            flange_thk,
                            cover_mid,
                            cover_thk,
                            hinge_u,
                            pin_r,
                        )?;
                    }
                    ManholeMechanismSpec::None => {}
                }
            }

            if is_atm_21515 || with_davit || is_handhole {
                match handle_spec {
                    ManholeHandleSpec::DualFaceSymmetric {
                        spacing_b_mm,
                        bar_len_mm,
                        height_mm,
                        leg_r_mm,
                    } => {
                        let half_b = safe_u_handle_center_offset(
                            spacing_b_mm * 0.5,
                            bar_len_mm,
                            leg_r_mm,
                            mdims.bolt_circle_mm,
                            mdims.bolt_dia_mm,
                            22.0,
                        );
                        for (j, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
                            let c = [
                                base_pt[0] + u[0] * (sgn * half_b) + axis[0] * (cover_face - 2.0),
                                base_pt[1] + u[1] * (sgn * half_b) + axis[1] * (cover_face - 2.0),
                                base_pt[2] + u[2] * (sgn * half_b) + axis[2] * (cover_face - 2.0),
                            ];
                            add_u_handle(
                                &body,
                                &format!("双拉手{j}"),
                                c,
                                axis,
                                v,
                                bar_len_mm,
                                height_mm.max(57.0),
                                leg_r_mm,
                            )?;
                        }
                    }
                    ManholeHandleSpec::SideEdge {
                        bar_len_mm,
                        height_mm,
                        leg_r_mm,
                    } => {
                        let neg_u = [-u[0], -u[1], -u[2]];
                        let r_rim = flange_od * 0.5;
                        let x_chord = circular_rim_chord_x(r_rim, bar_len_mm * 0.5 + leg_r_mm);
                        let embed = 6.0;
                        let x_root = (x_chord - embed).max(0.0);
                        let extra_len = (r_rim - x_root).max(0.0);
                        let grip_center = [
                            base_pt[0] - u[0] * x_root + axis[0] * cover_mid,
                            base_pt[1] - u[1] * x_root + axis[1] * cover_mid,
                            base_pt[2] - u[2] * x_root + axis[2] * cover_mid,
                        ];
                        add_u_handle(
                            &body,
                            "侧拉手",
                            grip_center,
                            neg_u,
                            v,
                            bar_len_mm,
                            height_mm.max(55.0) + extra_len,
                            leg_r_mm,
                        )?;
                    }
                    ManholeHandleSpec::SingleFaceOffset {
                        offset_b_mm,
                        bar_len_mm,
                        height_mm,
                        leg_r_mm,
                    } => {
                        let handle_r = if offset_b_mm <= 1.0 {
                            0.0
                        } else {
                            safe_u_handle_center_offset(
                                offset_b_mm,
                                bar_len_mm,
                                leg_r_mm,
                                mdims.bolt_circle_mm,
                                mdims.bolt_dia_mm,
                                22.0,
                            )
                        };
                        let grip_center = [
                            base_pt[0] - u[0] * handle_r + axis[0] * (cover_face - 2.0),
                            base_pt[1] - u[1] * handle_r + axis[1] * (cover_face - 2.0),
                            base_pt[2] - u[2] * handle_r + axis[2] * (cover_face - 2.0),
                        ];
                        add_u_handle(
                            &body,
                            "拉手",
                            grip_center,
                            axis,
                            v,
                            bar_len_mm,
                            height_mm.max(57.0),
                            leg_r_mm,
                        )?;
                    }
                    ManholeHandleSpec::None => {}
                }
            }

            let mut all_bodies = vec![body.clone()];
            all_bodies.extend(fastener_bodies.iter().cloned());
            cmd(
                "material.assign",
                json!({ "bodies": all_bodies, "material": host_material }),
            )?;
        }
    }

    let opening_state = if cut_opening && !preview && parent_body.is_some() {
        "cut"
    } else {
        "not_cut"
    };

    let mut params = Map::new();
    params.insert("is_manhole".into(), json!(true));
    params.insert("tag".into(), json!(tag));
    params.insert("standard".into(), json!(std_name));
    params.insert("dn".into(), json!(dn));
    params.insert("pipe_od_mm".into(), json!(od));
    params.insert("pipe_thickness_mm".into(), json!(wall));
    params.insert("flange_od_mm".into(), json!(mdims.flange_od_mm));
    params.insert("flange_thickness_mm".into(), json!(mdims.flange_thk_mm));
    params.insert("cover_thickness_mm".into(), json!(mdims.cover_thk_mm));
    params.insert("bolt_circle_mm".into(), json!(mdims.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(mdims.bolt_count));
    params.insert("bolt_dia_mm".into(), json!(mdims.bolt_dia_mm));
    params.insert("bolt_len_mm".into(), json!(mdims.bolt_len_mm));
    params.insert("pressure_rating".into(), json!(rating));
    params.insert("facing".into(), json!(facing));
    params.insert("flange_type".into(), json!(flange_type));
    params.insert("with_davit".into(), json!(with_davit));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos_stored));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_mm".into(), json!(projection));
    params.insert("h1_mm".into(), json!(neck_h));
    params.insert("neck_s_mm".into(), json!(wall));
    params.insert(
        "rf_od_mm".into(),
        json!(rf_dims.map(|(d, _)| d).unwrap_or(0.0)),
    );
    if let Some((hub_od, hub_len)) = hub_dims {
        params.insert("hub_od_mm".into(), json!(hub_od));
        params.insert("hub_len_mm".into(), json!(hub_len));
    }
    params.insert("inner_protrusion_mm".into(), json!(0.0));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    append_sub_bodies(&mut params, fastener_bodies);
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("opening".into(), json!(opening_state));

    {
        let assembly = doc.assembly_mut();
        assembly.attachments.push(Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_manhole");
        doc.assembly_mut().welds.push(Weld {
            id: weld_id,
            kind: "nozzle".into(),
            joint: None,
            component_id: None,
            attachment_id: Some(id.clone()),
            angle_deg: None,
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
    }

    let (mut revision, _) = store::commit_or_preview(&mut doc)?;
    // 6) 提交成功后再切回父壳体组件执行真实布尔开孔
    if cut_opening && !preview {
        if let Some(ref pbody) = parent_body {
            let inward = (neck_embed + 40.0).min(di * 0.45);
            let outward = 60.0;
            let cut_feature = crate::reconcile::cut_parent_opening(
                &parent_component,
                Some(&comp_name),
                json!({
                    "radius": od / 2.0,
                    "height": inward + outward,
                    "base": pt_along(-inward),
                    "axis": axis,
                    "operation": "cut",
                    "targets": [pbody],
                }),
            )?;
            if let Some(feature) = cut_feature {
                if let Some(att) = doc
                    .assembly_mut()
                    .attachments
                    .iter_mut()
                    .find(|att| att.id == id)
                {
                    att.params.insert("opening_feature".into(), json!(feature));
                    revision = store::save(&mut doc)?;
                }
            }
        }
    }
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "manhole",
        "id": id,
        "tag": tag,
        "standard": std_name,
        "facing": facing,
        "dn": dn,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_abs,
        "flange_od_mm": mdims.flange_od_mm,
        "h1_mm": neck_h,
        "neck_s_mm": wall,
        "rf_od_mm": rf_dims.map(|(d, _)| d).unwrap_or(0.0),
        "hub_od_mm": hub_dims.map(|(d, _)| d).unwrap_or(0.0),
        "hub_len_mm": hub_dims.map(|(_, l)| l).unwrap_or(0.0),
        "bolt_count": mdims.bolt_count,
        "opening": opening_state,
        "data_revision": revision,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rotate_vec(v: [f64; 3], axis: [f64; 3], angle_deg: f64) -> [f64; 3] {
        let th = angle_deg.to_radians();
        let (s, c) = th.sin_cos();
        let k = normalize3(axis);
        let dot = k[0] * v[0] + k[1] * v[1] + k[2] * v[2];
        let cross = [
            k[1] * v[2] - k[2] * v[1],
            k[2] * v[0] - k[0] * v[2],
            k[0] * v[1] - k[1] * v[0],
        ];
        [
            v[0] * c + cross[0] * s + k[0] * dot * (1.0 - c),
            v[1] * c + cross[1] * s + k[1] * dot * (1.0 - c),
            v[2] * c + cross[2] * s + k[2] * dot * (1.0 - c),
        ]
    }

    #[test]
    fn circular_rim_chord_prevents_hinge_lug_detachment() {
        // DN500 HG/T 21518 PN16: 法兰外径 670 (R=335)，铰链半跨 125 mm 时圆弧边缘回缩至 ~310.8 mm
        let chord = circular_rim_chord_x(335.0, 125.0);
        assert!((chord - 310.8054).abs() < 0.01, "chord={chord}");
        let root = chord - 8.0;
        assert!(root < chord - 5.0, "耳板根部必须稳固埋入圆弧外缘内侧");
    }

    #[test]
    fn frame_rotation_maps_local_xy_to_target_directions() {
        let cases = [
            ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ([0.6, 0.8, 0.0], [0.0, 0.0, 1.0]),
        ];
        for (bx, by) in cases {
            let bx_n = normalize3(bx);
            let by_n = normalize3(by);
            let (rx, ry) = if let Some((axis, ang)) = frame_rotation_axis_angle(bx_n, by_n) {
                (
                    rotate_vec([1.0, 0.0, 0.0], axis, ang),
                    rotate_vec([0.0, 1.0, 0.0], axis, ang),
                )
            } else {
                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
            };
            for i in 0..3 {
                assert!((rx[i] - bx_n[i]).abs() < 1e-6, "bx mismatch: {rx:?} vs {bx_n:?}");
                assert!((ry[i] - by_n[i]).abs() < 1e-6, "by mismatch: {ry:?} vs {by_n:?}");
            }
        }
    }

    #[test]
    fn davit_bend_geometry_clears_collar_and_maps_endpoints() {
        for (arm_r, expected_r) in [(18.0_f64, 72.0_f64), (24.0_f64, 96.0_f64)] {
            let post_len = 400.0;
            let post_clear = 140.0;
            let arm_span = 380.0;
            let (bend_r, post_straight, arm_straight) =
                compute_davit_bend_geometry(post_len, post_clear, arm_span, arm_r, arm_r);
            assert!((bend_r - expected_r).abs() < 1e-6, "bend_r={bend_r}");
            assert!((post_straight + bend_r - post_len).abs() < 1e-6);
            assert!(post_straight > post_len - post_clear, "弯头起点不得侵入止推环");
            assert!((arm_straight - (arm_span - bend_r + arm_r)).abs() < 1e-6);
        }

        // 验证紧缩净高与跨距时的安全钳位
        let (tight_r, tight_post, tight_arm) =
            compute_davit_bend_geometry(220.0, 40.0, 100.0, 18.0, 18.0);
        assert!((tight_r - 34.0).abs() < 1e-6, "tight_r={tight_r}");
        assert!((tight_post + tight_r - 220.0).abs() < 1e-6);
        assert!((tight_arm - (100.0 - 34.0 + 18.0)).abs() < 1e-6);

        // 验证本地端点经 frame_rotation_axis_angle 映射后与世界坐标精确重合
        let post_base = [1200.0, 400.0, -150.0];
        let post_dir = [0.0, 0.0, 1.0];
        let arm_dir = normalize3([-380.0, 95.0, 0.0]);
        let (bend_r, post_straight, _) =
            compute_davit_bend_geometry(520.0, 260.0, 391.7, 18.0, 18.0);
        let local_end = [-391.7, post_straight + bend_r, 0.0];
        let neg_arm = [-arm_dir[0], -arm_dir[1], -arm_dir[2]];
        let rotated = if let Some((axis, ang)) = frame_rotation_axis_angle(neg_arm, post_dir) {
            rotate_vec(local_end, axis, ang)
        } else {
            local_end
        };
        for i in 0..3 {
            let got = post_base[i] + rotated[i];
            let want = post_base[i] + post_dir[i] * 520.0 + arm_dir[i] * 391.7;
            assert!((got - want).abs() < 1e-6, "axis {i}: got={got} want={want}");
        }
    }

    #[test]
    fn ortho_basis_for_vertical_side_keeps_pin_axis_upward() {
        for axis in [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.6, -0.8]] {
            let (u, v) = ortho_basis_for(axis, true);
            // 立式旋 -90° 前，v 必须严格沿 +X（旋后世界竖直向上 +Z）
            assert_eq!(v, [1.0, 0.0, 0.0]);
            // 验证右手正交：u × v == axis
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            for i in 0..3 {
                assert!((cross[i] - axis[i]).abs() < 1e-6);
            }
            assert!(dot3(u, axis).abs() < 1e-6);
        }
    }
}
