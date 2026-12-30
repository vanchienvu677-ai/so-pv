//! 人孔/手孔铰链耳板、阶梯耳板、4耳/3耳铰链与销轴组件。

use super::*;

/// 在 (u, axis) 平面内加一块带外端圆弧头的耳板/支承板，厚度沿 v 方向。
#[allow(clippy::too_many_arguments)]
pub(super) fn add_hinge_lug(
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


/// 计算圆盘外缘在偏离中心线 `v_max` 处的真实弦边 X 坐标（mm）。
/// 铰链耳板或侧置把手位于 `v = ±v_max` 时，圆弧外缘向内回缩至 `sqrt(R^2 - v_max^2)`，
/// 根部坐标必须小于该值并留足埋入深度，防止耳板/支腿在圆弧边缘悬空脱焊。
pub(super) fn circular_rim_chord_x(radius_mm: f64, v_max_mm: f64) -> f64 {
    let r = radius_mm.max(0.0);
    let v = v_max_mm.abs().min((r - 1.0).max(0.0));
    (r * r - v * v).max(0.0).sqrt()
}


/// 生成 L 形法兰侧铰链耳板：根部仅焊于法兰本体厚度区间（不侵入盖板与螺栓孔），
/// 越过法兰外缘后过渡至销轴中心 `(pin_x, pin_y)` 并以半径 `r_head` 的半圆耳头包住销轴。
#[allow(clippy::too_many_arguments)]
pub(super) fn add_stepped_flange_lug(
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
pub(super) fn add_four_lug_hinge(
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
pub(super) fn add_three_lug_hinge(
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

