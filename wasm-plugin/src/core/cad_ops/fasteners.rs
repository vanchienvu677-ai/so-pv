//! 标准紧固件（双头螺柱/倒角六角螺母/垫圈）与螺栓孔圈建模原语。

use super::*;

/// 用 1 次 `solid.cylinder(cut)` + 1 次 `solid.pattern.circular` 在法兰上批量切除均布螺栓孔，
/// 将原先每孔 1 次宿主调用（4~48 次）压缩为固定 2 次，满足 SolidCraft 256 host_calls 硬上限。
#[allow(clippy::too_many_arguments)]
pub(crate) fn cut_bolt_circle_pattern(
    target_body: &str,
    feat_prefix: &str,
    axis_origin: [f64; 3],
    axis_dir: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    hole_r: f64,
    cut_start_along_axis: f64,
    cut_height: f64,
    bolt_count: u32,
    straddle_half_pitch: bool,
) -> Result<(), PluginError> {
    if bolt_count == 0 {
        return Ok(());
    }
    let th0 = if straddle_half_pitch {
        std::f64::consts::PI / (bolt_count as f64)
    } else {
        0.0
    };
    let radial = [
        th0.cos() * u_vec[0] + th0.sin() * v_vec[0],
        th0.cos() * u_vec[1] + th0.sin() * v_vec[1],
        th0.cos() * u_vec[2] + th0.sin() * v_vec[2],
    ];
    let hole_base = [
        axis_origin[0] + axis_dir[0] * cut_start_along_axis + bolt_circle_r * radial[0],
        axis_origin[1] + axis_dir[1] * cut_start_along_axis + bolt_circle_r * radial[1],
        axis_origin[2] + axis_dir[2] * cut_start_along_axis + bolt_circle_r * radial[2],
    ];
    let seed_name = format!("{}_螺栓孔0", cn_feature_prefix(feat_prefix));
    let res = cmd(
        "solid.cylinder",
        json!({
            "name": seed_name,
            "radius": hole_r,
            "height": cut_height,
            "base": hole_base,
            "axis": axis_dir,
            "operation": "cut",
            "targets": [target_body],
        }),
    )?;
    if bolt_count > 1 {
        let feat_ref = extract_feature_ref(&res, &seed_name);
        cmd(
            "solid.pattern.circular",
            json!({
                "features": [feat_ref],
                "axis": { "origin": axis_origin, "dir": axis_dir },
                "count": bolt_count,
                "angle": "360 deg",
            }),
        )?;
    }
    Ok(())
}


/// 根据螺纹公称直径（mm）查 GB/T 6170 / NB/T 47027-2012 标准六角螺母（对边宽度 s, 螺母高度 m）。
pub(crate) fn hex_nut_dims_mm(bolt_dia_mm: f64) -> (f64, f64) {
    let dia = bolt_dia_mm.round() as u32;
    match dia {
        0..=10 => (16.0, 8.4),
        11..=12 => (18.0, 10.8),
        13..=14 => (21.0, 12.8),
        15..=16 => (24.0, 14.8),
        17..=20 => (30.0, 18.0),
        21..=22 => (34.0, 19.4),
        23..=24 => (36.0, 21.5),
        25..=27 => (41.0, 23.8),
        28..=30 => (46.0, 25.6),
        31..=33 => (50.0, 28.7),
        34..=36 => (55.0, 31.0),
        37..=39 => (60.0, 33.4),
        40..=42 => (65.0, 34.0),
        43..=45 => (70.0, 36.0),
        46..=48 => (75.0, 38.0),
        49..=52 => (80.0, 42.0),
        53..=56 => (85.0, 45.0),
        57..=60 => (90.0, 48.0),
        61..=64 => (95.0, 51.0),
        // 注：GB/T 6170-2015 最大规格仅至 M64；M68 系参照 DIN 934 / JIS B 1181 / NB/T 47027 外推，仅作三维建模与干涉校核用
        65..=68 => (100.0, 54.0),
        _ => (bolt_dia_mm * 1.5, (bolt_dia_mm * 0.85).clamp(10.0, 72.0)),
    }
}


/// 根据螺栓公称直径（mm）返回 GB/T 6170 六角螺母外接圆半径（`e/2 = (s/2) / cos(30°)`）。
pub(crate) fn hex_nut_outer_radius_mm(bolt_dia_mm: f64) -> f64 {
    let (nut_s, _) = hex_nut_dims_mm(bolt_dia_mm);
    (nut_s * 0.5) / 0.866_025_4
}


/// 螺栓圆内侧扣除六角螺母外接圆与扳手操作净距 `wrench_clear_mm` 后的最大安全可用半径。
pub(crate) fn clear_radius_inside_bolt_circle(
    bolt_circle_mm: f64,
    bolt_dia_mm: f64,
    wrench_clear_mm: f64,
) -> f64 {
    (bolt_circle_mm * 0.5 - hex_nut_outer_radius_mm(bolt_dia_mm) - wrench_clear_mm).max(0.0)
}


/// 计算盖面 U 形把手在不侵入螺栓圆螺母与扳手操作空间前提下的安全中心偏心距（mm）。
/// 保证两根支腿外缘斜距 `sqrt(r^2 + (bar_len/2)^2) + leg_r <= bcd/2 - nut_outer_r - wrench_clear`。
pub(crate) fn safe_u_handle_center_offset(
    desired_offset_mm: f64,
    bar_len_mm: f64,
    leg_r_mm: f64,
    bolt_circle_mm: f64,
    bolt_dia_mm: f64,
    wrench_clear_mm: f64,
) -> f64 {
    if bolt_circle_mm <= 1.0 {
        return desired_offset_mm.max(0.0);
    }
    let r_clear =
        (clear_radius_inside_bolt_circle(bolt_circle_mm, bolt_dia_mm, wrench_clear_mm) - leg_r_mm)
            .max(0.0);
    let half_bar = bar_len_mm * 0.5;
    let max_offset = (r_clear * r_clear - half_bar * half_bar).max(0.0).sqrt();
    desired_offset_mm.max(0.0).min(max_offset)
}


/// 根据螺栓公称直径（mm）查 GB/T 97.1-2002 平垫圈标准尺寸（外径 d2, 厚度 h）。
pub(crate) fn washer_dims_mm(bolt_dia_mm: f64) -> (f64, f64) {
    let dia = bolt_dia_mm.round() as u32;
    match dia {
        0..=10 => (20.0, 2.0),
        11..=12 => (24.0, 2.5),
        13..=14 => (28.0, 2.5),
        15..=16 => (30.0, 3.0),
        17..=20 => (37.0, 3.0),
        21..=22 => (39.0, 3.0),
        23..=24 => (44.0, 4.0),
        25..=27 => (50.0, 4.0),
        28..=30 => (56.0, 4.0),
        31..=33 => (60.0, 5.0),
        34..=36 => (66.0, 5.0),
        37..=39 => (72.0, 6.0),
        40..=42 => (78.0, 8.0),
        43..=45 => (85.0, 8.0),
        46..=48 => (92.0, 8.0),
        49..=52 => (98.0, 8.0),
        _ => (bolt_dia_mm * 1.9, (bolt_dia_mm * 0.16).clamp(3.0, 10.0)),
    }
}


/// 根据螺纹公称直径（mm）查 GB/T 196-2003 普通螺纹标准粗牙螺距 P（mm）。
pub(crate) fn metric_thread_pitch_mm(bolt_dia_mm: f64) -> f64 {
    let dia = bolt_dia_mm.round() as u32;
    match dia {
        0..=8 => 1.25,
        9..=10 => 1.5,
        11..=12 => 1.75,
        13..=14 => 2.0,
        15..=16 => 2.0,
        17..=18 => 2.5,
        19..=20 => 2.5,
        21..=22 => 2.5,
        23..=24 => 3.0,
        25..=27 => 3.0,
        28..=30 => 3.5,
        31..=33 => 3.5,
        34..=36 => 4.0,
        37..=39 => 4.0,
        40..=42 => 4.5,
        43..=45 => 4.5,
        46..=48 => 5.0,
        49..=52 => 5.0,
        53..=56 => 5.5,
        57..=60 => 5.5,
        61..=64 => 6.0,
        65..=68 => 6.0,
        _ => (bolt_dia_mm * 0.1).clamp(1.25, 6.0),
    }
}


/// 计算将本地 `+X` 轴旋转对齐到目标轴向 `axis` 的右手轴角 `(rot_axis, angle_deg)`。
pub(crate) fn align_x_rotation(axis: [f64; 3]) -> Option<([f64; 3], f64)> {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if len <= 1e-12 {
        return None;
    }
    let a = [axis[0] / len, axis[1] / len, axis[2] / len];
    let dot = a[0].clamp(-1.0, 1.0);
    if dot > 1.0 - 1e-9 {
        return None;
    }
    if dot < -1.0 + 1e-9 {
        return Some(([0.0, 0.0, 1.0], 180.0));
    }
    let cross = [0.0, -a[2], a[1]];
    let c_len = (cross[1] * cross[1] + cross[2] * cross[2]).sqrt().max(1e-12);
    Some((
        [0.0, cross[1] / c_len, cross[2] / c_len],
        dot.acos().to_degrees(),
    ))
}


/// 生成沿本地 `+X` 轴（`[0, stud_len]`）的真实标准外螺纹螺柱 `XY` 平面回转母线轮廓：
/// - 两端严格按 GB/T 901 / NB/T 47027 做 45° 端部倒角；
/// - 外露螺纹段按 GB/T 192-2003 / GB/T 196-2003 标准 60° 牙型（牙顶平宽 `P/8`、牙底平宽 `P/4`、牙高 `0.54127·P`）逐牙建模；
/// - 被双法兰与螺母完全夹紧的内部光杆段保留公称大径圆柱，螺纹自然旋入两侧螺母端面 1.5 牙，兼顾真实外观与 B-Rep 面数性能。
#[cfg(test)]
pub(crate) fn stud_meridian_profile_xy(
    bolt_dia_mm: f64,
    stud_len: f64,
    nut_rel_offsets: &[f64],
    nut_h: f64,
) -> Vec<[f64; 2]> {
    stud_meridian_profile_xy_with_limit(bolt_dia_mm, stud_len, nut_rel_offsets, nut_h, 16)
}


/// 生成沿本地 `+X` 轴（`[0, stud_len]`）的真实标准外螺纹螺柱 `XY` 平面回转母线轮廓，
/// 允许按单法兰螺栓总数限制每端外露最大牙数 `max_teeth_per_side`，兼顾真实 60° 牙型与大法兰 B-Rep 性能。
pub(crate) fn stud_meridian_profile_xy_with_limit(
    bolt_dia_mm: f64,
    stud_len: f64,
    nut_rel_offsets: &[f64],
    nut_h: f64,
    max_teeth_per_side: usize,
) -> Vec<[f64; 2]> {
    let r_max = (bolt_dia_mm * 0.5).max(3.0);
    let p = metric_thread_pitch_mm(bolt_dia_mm);
    // GB/T 192-2003 60° 基本牙型：H = √3/2·P，削平牙顶 H/8、牙底 H/4，牙高 = 5/8·H = 0.5412659·P
    let thread_depth = 0.541_265_877 * p;
    let r_min = (r_max - thread_depth).max(r_max * 0.55);
    let r_end = (r_min - 0.15 * p).max(1.0);
    let chamfer = (r_max - r_end).min(0.85 * p).min(stud_len * 0.15).max(0.2);

    let x_lo = chamfer + 0.15 * p;
    let x_hi = stud_len - chamfer - 0.15 * p;

    // 计算需要刻牙的轴向区间（最多两段，按 max_teeth_per_side 控制单端牙数防止大法兰面数爆炸）
    let max_span = (max_teeth_per_side.max(2) as f64) * p;
    let mut intervals: Vec<(f64, f64)> = Vec::new();
    if x_hi - x_lo >= p {
        if nut_rel_offsets.len() >= 2 {
            let n_min = nut_rel_offsets
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let n_max = nut_rel_offsets
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let clamp_lo = (n_min + 1.5 * p).clamp(x_lo, x_hi);
            let clamp_hi = (n_max + nut_h - 1.5 * p).clamp(x_lo, x_hi);
            if clamp_hi - clamp_lo > p {
                let left_end = clamp_lo.min(x_lo + max_span);
                if left_end - x_lo >= p {
                    intervals.push((x_lo, left_end));
                }
                let right_start = clamp_hi.max(x_hi - max_span);
                if x_hi - right_start >= p {
                    intervals.push((right_start, x_hi));
                }
            } else {
                let len = x_hi - x_lo;
                if len <= 2.0 * max_span {
                    intervals.push((x_lo, x_hi));
                } else {
                    intervals.push((x_lo, x_lo + max_span));
                    intervals.push((x_hi - max_span, x_hi));
                }
            }
        } else {
            let len = x_hi - x_lo;
            if len <= 2.0 * max_span {
                intervals.push((x_lo, x_hi));
            } else {
                intervals.push((x_lo, x_lo + max_span));
                intervals.push((x_hi - max_span, x_hi));
            }
        }
    }

    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(64);
    let push_pt = |pts: &mut Vec<[f64; 2]>, x: f64, y: f64| {
        if let Some(last) = pts.last() {
            if (last[0] - x).abs() + (last[1] - y).abs() < 1e-6 {
                return;
            }
        }
        pts.push([x, y]);
    };

    // 左端 45° 倒角
    push_pt(&mut pts, 0.0, 0.0);
    push_pt(&mut pts, 0.0, r_end);
    push_pt(&mut pts, chamfer, r_max);

    // 逐段刻出标准 ISO 60° 梯形牙型（每个螺距：P/8 牙底 + 5/16·P 上升 60° 牙侧 + P/8 牙顶 + 5/16·P 下降 60° 牙侧 + P/8 牙底）
    for (iv_idx, &(a, b)) in intervals.iter().enumerate() {
        let n_teeth = ((b - a) / p).floor() as usize;
        if n_teeth == 0 {
            continue;
        }
        let start_x = if iv_idx == 1 || (intervals.len() == 1 && a > x_lo + 1e-3) {
            b - (n_teeth as f64) * p
        } else {
            a
        };
        push_pt(&mut pts, start_x, r_max);
        for k in 0..n_teeth {
            let x0 = start_x + (k as f64) * p;
            let x_r1 = x0 + 0.125 * p;
            let x_c0 = x_r1 + 0.3125 * p;
            let x_c1 = x_c0 + 0.125 * p;
            let x_r2 = x_c1 + 0.3125 * p;
            let x_end = x0 + p;
            push_pt(&mut pts, x0, r_min);
            push_pt(&mut pts, x_r1, r_min);
            push_pt(&mut pts, x_c0, r_max);
            push_pt(&mut pts, x_c1, r_max);
            push_pt(&mut pts, x_r2, r_min);
            push_pt(&mut pts, x_end, r_min);
        }
        let end_x = start_x + (n_teeth as f64) * p;
        push_pt(&mut pts, (end_x + 0.1 * p).min(stud_len - chamfer), r_max);
    }

    // 右端 45° 倒角与回转轴闭合
    push_pt(&mut pts, stud_len - chamfer, r_max);
    push_pt(&mut pts, stud_len, r_end);
    push_pt(&mut pts, stud_len, 0.0);
    pts
}


/// 生成 GB/T 6170 / NB/T 47027 六角螺母双端 30° 倒角回转包络轮廓（`XY` 平面，绕世界 `X` 轴回转 360° 后与六角棱柱求交）。
pub(crate) fn nut_chamfer_envelope_xy(x0: f64, across_flats_s: f64, nut_h: f64) -> Vec<[f64; 2]> {
    let r_circ = across_flats_s / 3.0_f64.sqrt();
    // 支承圆半径 r_w = 0.49·s（略小于内切圆 0.50·s），30° 倒角与六角各棱面自然相交形成标准双曲面倒角冠
    let r_w = (0.49 * across_flats_s).max(1.0);
    let r_out = r_circ + 1.0;
    let tan30 = 1.0 / 3.0_f64.sqrt();
    let h_out = ((r_out - r_w) * tan30).min(nut_h * 0.42).max(0.2);
    vec![
        [x0, 0.0],
        [x0, r_w],
        [x0 + h_out, r_out],
        [x0 + nut_h - h_out, r_out],
        [x0 + nut_h, r_w],
        [x0 + nut_h, 0.0],
    ]
}


/// 在本地 `+X` 轴 `[x0, x0 + nut_h]` 处创建一颗带双端 30° 倒角的标准 GB/T 6170 正六角螺母实体 `body_name`。
pub(super) fn build_chamfered_hex_nut_along_x(
    body_name: &str,
    sk_prefix: &str,
    x0: f64,
    across_flats_s: f64,
    nut_h: f64,
) -> Result<(), PluginError> {
    let r_circ = across_flats_s / 3.0_f64.sqrt();
    let mut hex_pts = Vec::with_capacity(6);
    for i in 0..6 {
        let th = (i as f64) * std::f64::consts::FRAC_PI_3;
        hex_pts.push([r_circ * th.cos(), r_circ * th.sin()]);
    }
    let sk_hex = format!("{sk_prefix}_六角");
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_hex }))?;
    cmd("sketch.line", json!({ "points": hex_pts, "closed": true }))?;
    let mut ex = json!({
        "sketch": sk_hex,
        "distance": nut_h,
        "direction": "positive",
        "operation": "new",
        "body_name": body_name,
    });
    if x0.abs() > 1e-9 {
        ex["start_offset"] = json!(x0);
    }
    cmd("solid.extrude", ex)?;

    let sk_env = format!("{sk_prefix}_倒角包络");
    let env_body = format!("{body_name}_倒角包络");
    let env_pts = nut_chamfer_envelope_xy(x0, across_flats_s, nut_h);
    cmd("sketch.create", json!({ "plane": "XY", "name": sk_env }))?;
    cmd("sketch.line", json!({ "points": env_pts, "closed": true }))?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_env,
            "axis": { "type": "world", "axis": "X" },
            "angle": 360.0,
            "profiles": "all",
            "operation": "new",
            "body_name": env_body,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": body_name,
            "tools": [env_body],
            "operation": "intersect",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}


/// 将在本地原点沿 `+X` 轴建好的实体旋转并平移至目标 `(origin, axis)`。
pub(crate) fn orient_body_from_x(
    body_name: &str,
    origin: [f64; 3],
    axis: [f64; 3],
) -> Result<(), PluginError> {
    if let Some((rot_axis, angle_deg)) = align_x_rotation(axis) {
        cmd(
            "solid.move",
            json!({
                "bodies": [body_name],
                "origin": [0.0, 0.0, 0.0],
                "axis": rot_axis,
                "angle": angle_deg,
            }),
        )?;
    }
    if origin[0].abs() > 1e-9 || origin[1].abs() > 1e-9 || origin[2].abs() > 1e-9 {
        cmd(
            "solid.move",
            json!({
                "bodies": [body_name],
                "translate": origin,
            }),
        )?;
    }
    Ok(())
}


/// 沿着指定端面法线 `axis` 创建一颗带双端 30° 倒角的标准 GB/T 6170 正六角螺母并合并到目标实体 `target_body`。
/// `origin` 为螺母贴合平面中心点，`nut_h` 为沿 `axis` 正向的螺母厚度。
#[allow(clippy::too_many_arguments)]
pub(crate) fn join_hex_nut(
    sk_name: &str,
    origin: [f64; 3],
    axis: [f64; 3],
    _u_vec: [f64; 3],
    _v_vec: [f64; 3],
    across_flats_s: f64,
    nut_h: f64,
    target_body: &str,
) -> Result<(), PluginError> {
    let nut_body = format!("{target_body}_{sk_name}_螺母");
    build_chamfered_hex_nut_along_x(&nut_body, sk_name, 0.0, across_flats_s, nut_h)?;
    orient_body_from_x(&nut_body, origin, axis)?;
    cmd(
        "solid.combine",
        json!({
            "target": target_body,
            "tools": [nut_body],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;
    Ok(())
}


/// 在法兰螺栓孔中心圆上生成非简化标准“60°外螺纹等长螺柱 + 倒角平垫圈 + 30°双倒角正六角双螺母”环形阵列
/// （以 1 套完整标准紧固件种子 + `solid.pattern.circular` 一次阵列完成，全过程约 15 次宿主调用）。
/// 为避免大量紧固件与主体法兰强行布尔合并导致 B-Rep 耗时爆炸，阵列后的每套紧固件保留为当前组件内独立实体并返回其名称列表。
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_stud_hex_nuts_ring(
    target_body: &str,
    tag_prefix: &str,
    axis_origin: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    bolt_dia_mm: f64,
    stud_start_off: f64,
    stud_len: f64,
    nut_offsets: &[f64],
    washer_offsets: &[f64],
    count: u32,
    straddle_half_pitch: bool,
) -> Result<Vec<String>, PluginError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let th0 = if straddle_half_pitch {
        std::f64::consts::PI / (count as f64)
    } else {
        0.0
    };
    let radial = [
        th0.cos() * u_vec[0] + th0.sin() * v_vec[0],
        th0.cos() * u_vec[1] + th0.sin() * v_vec[1],
        th0.cos() * u_vec[2] + th0.sin() * v_vec[2],
    ];
    let stud_base = [
        axis_origin[0] + axis[0] * stud_start_off + bolt_circle_r * radial[0],
        axis_origin[1] + axis[1] * stud_start_off + bolt_circle_r * radial[1],
        axis_origin[2] + axis[2] * stud_start_off + bolt_circle_r * radial[2],
    ];
    let (nut_s, nut_h) = hex_nut_dims_mm(bolt_dia_mm);
    let (washer_od, washer_t) = washer_dims_mm(bolt_dia_mm);
    let nut_rel: Vec<f64> = nut_offsets.iter().map(|&n| n - stud_start_off).collect();
    let tag_cn = cn_feature_prefix(tag_prefix);
    let seed = format!("{target_body}_{tag_cn}_紧固件0");
    let max_teeth = if count >= 24 {
        4
    } else if count >= 12 {
        6
    } else {
        10
    };

    // 1. 本地 +X 轴回转生成带 45° 端倒角与 ISO 60° 外螺纹的真实螺柱种子（3 次调用）
    let sk_stud = format!("草图_螺柱_{target_body}_{tag_cn}");
    let stud_pts =
        stud_meridian_profile_xy_with_limit(bolt_dia_mm, stud_len, &nut_rel, nut_h, max_teeth);
    cmd("sketch.create", json!({ "plane": "XY", "name": sk_stud }))?;
    cmd("sketch.line", json!({ "points": stud_pts, "closed": true }))?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_stud,
            "axis": { "type": "world", "axis": "X" },
            "angle": 360.0,
            "profiles": "all",
            "operation": "new",
            "body_name": seed,
        }),
    )?;

    let mut seed_tools: Vec<String> = Vec::new();

    // 2. 带外缘 45° 倒角的 GB/T 97.1 平垫圈（单张 XY 草图一次回转全部垫圈）
    if !washer_offsets.is_empty() {
        let sk_w = format!("草图_垫圈_{target_body}_{tag_cn}");
        let w_body = format!("{seed}_垫圈");
        let r_in = ((bolt_dia_mm * 0.5) - 1.5).max(1.0);
        let r_out = washer_od * 0.5;
        let wc = (washer_t * 0.22).clamp(0.3, 1.0);
        cmd("sketch.create", json!({ "plane": "XY", "name": sk_w }))?;
        for &w_off in washer_offsets {
            let wx = w_off - stud_start_off;
            let w_pts = vec![
                [wx, r_in],
                [wx, (r_out - wc).max(r_in + 0.5)],
                [wx + wc, r_out],
                [wx + washer_t - wc, r_out],
                [wx + washer_t, (r_out - wc).max(r_in + 0.5)],
                [wx + washer_t, r_in],
            ];
            cmd("sketch.line", json!({ "points": w_pts, "closed": true }))?;
        }
        let rep_w = cmd(
            "solid.revolve",
            json!({
                "sketch": sk_w,
                "axis": { "type": "world", "axis": "X" },
                "angle": 360.0,
                "profiles": "all",
                "operation": "new",
                "body_name": w_body,
            }),
        )?;
        let mut pushed_w = false;
        if let Some(arr) = rep_w.get("created_bodies").and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(s) = v.as_str() {
                    seed_tools.push(s.to_string());
                    pushed_w = true;
                }
            }
        }
        if !pushed_w {
            seed_tools.push(w_body);
        }
    }

    // 3. 标准 GB/T 6170 双端 30° 倒角六角螺母：首颗精确建模（7 次调用），其余沿 X 平移复制（每颗仅 1 次调用）
    if let Some(&n0_rel) = nut_rel.first() {
        let nut0 = format!("{seed}_螺母0");
        build_chamfered_hex_nut_along_x(
            &nut0,
            &format!("草图_螺母_{target_body}_{tag_cn}"),
            n0_rel,
            nut_s,
            nut_h,
        )?;
        seed_tools.push(nut0.clone());
        for (idx, &ni_rel) in nut_rel.iter().enumerate().skip(1) {
            let nut_i = format!("{seed}_螺母{idx}");
            cmd(
                "solid.move",
                json!({
                    "bodies": [nut0],
                    "copy": true,
                    "translate": [ni_rel - n0_rel, 0.0, 0.0],
                    "body_name": nut_i,
                }),
            )?;
            seed_tools.push(nut_i);
        }
    }

    // 4. 合并螺柱 + 倒角垫圈 + 30°倒角双螺母为 1 套完整标准紧固件种子，再刚体就位
    if !seed_tools.is_empty() {
        cmd(
            "solid.combine",
            json!({
                "target": seed,
                "tools": seed_tools,
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
    }
    orient_body_from_x(&seed, stud_base, axis)?;

    // 5. 环形阵列全部螺栓副；保留为同组件独立实体（避免几十颗细螺纹强行布尔合入大法兰导致 80s+ 卡顿）
    let mut tools = vec![seed.clone()];
    if count > 1 {
        let pat = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [seed],
                "axis": { "origin": axis_origin, "dir": axis },
                "count": count,
                "angle": "360 deg",
                "body_name_template": format!("{target_body}_{tag_cn}_紧固件{{i}}"),
                "body_name_start": 1,
            }),
        )?;
        if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(s) = v.as_str() {
                    tools.push(s.to_string());
                }
            }
        }
    }
    Ok(tools)
}

