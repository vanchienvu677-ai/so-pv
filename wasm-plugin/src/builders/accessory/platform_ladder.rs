//! 操作平台与钢直梯建造器（GB 4053.3-2025 / GB 4053.1-2025 / SEI D-CV510901C-2024）。

use super::helpers::arc_chord_r;
use super::AccessoryCtx;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::{collect_created_bodies, create_component};
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::{json, Map, Value};

/// 在 `YZ` 平面用内外双解析真圆弧 + 两条径向边拉伸出光滑圆弧扇形板/环（彻底消除多段直折线棱角）。
/// 与 `radial_dir(angle_deg) = [0, cos(a), -sin(a)]` 严格对齐。
#[allow(clippy::too_many_arguments)]
fn extrude_annular_sector(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    a_start_deg: f64,
    arc_deg: f64,
    x_start: f64,
    height: f64,
    body_name: &str,
) -> Result<(), PluginError> {
    let pt = |r: f64, a_deg: f64| {
        let a = a_deg.to_radians();
        [r * a.cos(), -r * a.sin()]
    };
    let a0 = a_start_deg;
    let a1 = a_start_deg + arc_deg;
    let i0 = pt(r_in, a0);
    let o0 = pt(r_out, a0);
    let o1 = pt(r_out, a1);
    let i1 = pt(r_in, a1);
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": [i0, o0] }))?;
    // 当包角 > 180° 时拆成两段圆弧避免 center_point 走劣弧
    if arc_deg > 179.5 {
        let am = a0 + arc_deg * 0.5;
        let om = pt(r_out, am);
        let im = pt(r_in, am);
        cmd(
            "sketch.arc.center_point",
            json!({ "center": [0.0, 0.0], "start": o0, "end": om, "clockwise": true }),
        )?;
        cmd(
            "sketch.arc.center_point",
            json!({ "center": [0.0, 0.0], "start": om, "end": o1, "clockwise": true }),
        )?;
        cmd("sketch.line", json!({ "points": [o1, i1] }))?;
        cmd(
            "sketch.arc.center_point",
            json!({ "center": [0.0, 0.0], "start": i1, "end": im, "clockwise": false }),
        )?;
        cmd(
            "sketch.arc.center_point",
            json!({ "center": [0.0, 0.0], "start": im, "end": i0, "clockwise": false }),
        )?;
    } else {
        cmd(
            "sketch.arc.center_point",
            json!({ "center": [0.0, 0.0], "start": o0, "end": o1, "clockwise": true }),
        )?;
        cmd("sketch.line", json!({ "points": [o1, i1] }))?;
        cmd(
            "sketch.arc.center_point",
            json!({ "center": [0.0, 0.0], "start": i1, "end": i0, "clockwise": false }),
        )?;
    }
    let mut ex = json!({
        "sketch": sk_name,
        "distance": height,
        "direction": "positive",
        "operation": "new",
        "body_name": body_name,
    });
    if x_start.abs() > 1e-9 {
        ex["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", ex)?;
    Ok(())
}

/// 绕筒体轴线 `[1, 0, 0]` 回转圆形截面，生成 100% 连续光滑的圆弧扶手/横杆圆管。
#[allow(clippy::too_many_arguments)]
fn revolve_arc_rail(
    sk_name: &str,
    x_center: f64,
    radius_mm: f64,
    tube_r_mm: f64,
    a_start_deg: f64,
    arc_deg: f64,
    body_name: &str,
) -> Result<(), PluginError> {
    let dr0 = radial_dir(a_start_deg);
    // 截面画在过 a_start 的子午平面 (x_dir = +X, y_dir = dr0)；
    // SolidCraft 的 solid.revolve 会忽略自定义 axis.dir 的负号，故固定绕世界 X 轴并取负角 -arc_deg，
    // 严格与 radial_dir(a) 增大方向 (+Y -> -Z) 一致。
    cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": [x_center, 0.0, 0.0],
                "x_dir": [1.0, 0.0, 0.0],
                "y_dir": dr0,
            },
            "name": sk_name,
        }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [0.0, radius_mm],
            "start": [-tube_r_mm, radius_mm],
            "end": [tube_r_mm, radius_mm],
            "clockwise": true,
        }),
    )?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": [0.0, radius_mm],
            "start": [tube_r_mm, radius_mm],
            "end": [-tube_r_mm, radius_mm],
            "clockwise": true,
        }),
    )?;
    cmd(
        "solid.revolve",
        json!({
            "sketch": sk_name,
            "axis": { "type": "world", "axis": "X" },
            "angle": format!("-{arc_deg:.6} deg"),
            "profiles": "all",
            "operation": "new",
            "body_name": body_name,
        }),
    )?;
    Ok(())
}

pub(super) fn build_platform(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let x_abs = ctx.x_abs;
    let r_out = ctx.r_out;
    let preview = ctx.preview;

    if ctx.is_head {
        return Err(invalid("parent_id", "操作平台仅支持安装在筒节（shell）上"));
    }
    let sei_p = crate::standards::data::vcad_platform_data::SEI_PLATFORM;
    let width = input.platform_width_mm.unwrap_or(sei_p.tread_depth_mm);
    if !(600.0..=1500.0).contains(&width) {
        return Err(invalid(
            "platform_width_mm",
            "GB 4053.3-2025 / SEI D-CV510901C 平台宽度需在 600 ~ 1500 mm 之间",
        ));
    }
    let arc_deg = input.platform_arc_deg.unwrap_or(180.0);
    if !(45.0..=360.0).contains(&arc_deg) {
        return Err(invalid("platform_arc_deg", "平台包角需在 45° ~ 360° 之间"));
    }
    let gap = input
        .standoff_mm
        .unwrap_or(sei_p.opening_clearance_mm)
        .clamp(20.0, 200.0);
    let r_in = r_out + gap;
    let r_ext = r_in + width;
    let deck_t = sei_p.edge_angle_thick_mm;
    let rail_h = crate::standards::data::vcad_platform_data::gb4053_rail_height_mm(x_abs);
    let toeboard_h = sei_p.toeboard_height_mm;
    let arc_rad = arc_deg.to_radians();
    let full_ring = arc_deg >= 355.0;
    control::progress(
        0.2,
        &format!("创建操作平台 {id}：GB 4053.3-2025 W={width:.0} {arc_deg:.0}°"),
    );
    let (comp_id, cname, bname) =
        create_component(&format!("PLATFORM_W{width:.0}_{arc_deg:.0}D"))?;

    let a_start = input.angle_deg - arc_deg * 0.5;
    let pt3_at = |x: f64, ang: f64, r: f64| {
        let dr = radial_dir(ang);
        [x, dr[1] * r, dr[2] * r]
    };

    // 1. 平台走道板（非整圈采用内外双真圆弧拉伸，彻底消除 15° 折线多边形棱角）
    if full_ring {
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_ext,
                "height": deck_t,
                "base": [x_abs, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_in,
                "height": deck_t + 20.0,
                "base": [x_abs - 10.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    } else {
        extrude_annular_sector(
            &format!("草图_平台走道板_{comp_id}"),
            r_in,
            r_ext,
            a_start,
            arc_deg,
            x_abs,
            deck_t,
            &bname,
        )?;
    }

    let arc_len_out = r_ext * arc_rad;
    let n_spans = (arc_len_out / sei_p.post_spacing_mm)
        .ceil()
        .clamp(2.0, 16.0) as usize;
    let n_brackets = (arc_len_out / 1200.0).ceil().clamp(2.0, 8.0) as usize;

    if !preview {
        let mut tools: Vec<String> = Vec::new();
        let post_r = r_ext - 20.0;
        let post_count = if full_ring { n_spans } else { n_spans + 1 };
        let post_arc_deg = if full_ring { 360.0 } else { arc_deg };
        let mut post_angles = Vec::with_capacity(post_count);
        for i in 0..post_count {
            post_angles.push(a_start + post_arc_deg * (i as f64) / (n_spans as f64));
        }
        // 立杆：1 根种子 + 环形阵列（绕筒体轴线，正向），管径取 SEI D-CV510901C φ38×2.5
        let p0b = format!("{bname}_栏杆立柱0");
        cmd(
            "solid.cylinder",
            json!({
                "radius": sei_p.rail_tube_diameter_mm * 0.5,
                "height": rail_h,
                "base": pt3_at(x_abs + deck_t - 1.0, post_angles[0], post_r),
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": p0b,
            }),
        )?;
        tools.push(p0b.clone());
        if post_count > 1 {
            let rep = cmd(
                "solid.pattern.circular",
                json!({
                    "bodies": [p0b],
                    "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                    "count": post_count,
                    "angle": format!("{:.6} deg", post_arc_deg),
                    "reversed": true,
                    "body_name_template": format!("{bname}_栏杆立柱{{i}}"),
                    "body_name_start": 1,
                }),
            )?;
            if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(n) = v.as_str() {
                        tools.push(n.to_string());
                    }
                }
            }
        }

        // 2. 顶部扶手（标高 <20 m 为 1050 mm，≥20 m 为 1200 mm）与中间横杆（rail_h/2）：解析真圆弧连续弯管
        let rail_arc = if full_ring { 360.0 } else { arc_deg };
        for &(h_off, rad, tag) in &[(rail_h, 16.0, "顶部扶手"), (rail_h * 0.5, 12.5, "中间横杆")] {
            let rb = format!("{bname}_{tag}");
            revolve_arc_rail(
                &format!("草图_{tag}_{comp_id}"),
                x_abs + deck_t + h_off,
                post_r,
                rad,
                a_start,
                rail_arc,
                &rb,
            )?;
            tools.push(rb);
        }

        // 3. 踢脚板（H=toeboard_h=100 mm，沿外缘）+ 非整圈两端护栏与踢脚板
        let kick_b = format!("{bname}_踢脚板");
        if full_ring {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_ext,
                    "height": toeboard_h,
                    "base": [x_abs + deck_t - 1.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": kick_b,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": r_ext - 6.0,
                    "height": toeboard_h + 20.0,
                    "base": [x_abs + deck_t - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [kick_b],
                }),
            )?;
        } else {
            extrude_annular_sector(
                &format!("草图_平台踢脚板_{comp_id}"),
                r_ext - 6.0,
                r_ext,
                a_start,
                arc_deg,
                x_abs + deck_t - 1.0,
                toeboard_h,
                &kick_b,
            )?;
        }
        tools.push(kick_b);

        // 非 360° 扇形平台两端护栏与踢脚板（支持 open_end 按 GB 4053.3-2025 留 ≥500 mm 敞开出入口 + 过渡舌板）
        if !full_ring {
            let open_end = input
                .open_end
                .as_deref()
                .unwrap_or("none")
                .trim()
                .to_ascii_lowercase();
            let bridge_len = input.entry_bridge_mm.unwrap_or(0.0).clamp(0.0, 450.0);
            let r_end_in = r_in + 25.0;
            let end_rail_len = (post_r - r_end_in).max(50.0);
            let r_open_out = (r_out + 560.0).min(r_ext - 120.0).max(r_in + 500.0);
            for (ei, &end_ang) in [a_start, a_start + arc_deg].iter().enumerate() {
                let dr = radial_dir(end_ang);
                let is_open = (ei == 0 && matches!(open_end.as_str(), "start" | "both"))
                    || (ei == 1 && matches!(open_end.as_str(), "end" | "both"));
                if is_open {
                    // 出入口门柱（位于 r_open_out），门柱至外角立柱 post_r 段保留短护栏与短踢脚板，门洞 r_in..r_open_out 敞开通行
                    let gate_post = format!("{bname}_门柱{ei}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": sei_p.rail_tube_diameter_mm * 0.5,
                            "height": rail_h,
                            "base": pt3_at(x_abs + deck_t - 1.0, end_ang, r_open_out),
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": gate_post,
                        }),
                    )?;
                    tools.push(gate_post);
                    let short_len = (post_r - r_open_out).max(20.0);
                    for &(h_off, rad, tag) in &[
                        (rail_h, 16.0, "端头短扶手"),
                        (rail_h * 0.5, 12.5, "端头短横杆"),
                    ] {
                        let er = format!("{bname}_{tag}{ei}");
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": rad,
                                "height": short_len,
                                "base": pt3_at(x_abs + deck_t + h_off, end_ang, r_open_out),
                                "axis": dr,
                                "operation": "new",
                                "body_name": er,
                            }),
                        )?;
                        tools.push(er);
                    }
                    let ek = format!("{bname}_端头短踢脚板{ei}");
                    let sk_ek = format!("草图_端头短踢脚板_{comp_id}_{ei}");
                    cmd(
                        "sketch.create",
                        json!({
                            "plane": {
                                "origin": pt3_at(x_abs + deck_t - 1.0, end_ang, r_open_out),
                                "x_dir": dr,
                                "y_dir": [1.0, 0.0, 0.0],
                            },
                            "name": sk_ek,
                        }),
                    )?;
                    let short_w = (r_ext - r_open_out).max(20.0);
                    cmd(
                        "sketch.line",
                        json!({
                            "points": [
                                [0.0, 0.0],
                                [short_w, 0.0],
                                [short_w, toeboard_h],
                                [0.0, toeboard_h],
                            ],
                            "closed": true,
                        }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_ek,
                            "distance": 6.0,
                            "start_offset": -3.0,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": ek,
                        }),
                    )?;
                    tools.push(ek);

                    // 沿切向朝直梯边梁延伸过渡舌板（与走道板顶面齐平，覆盖 r_in..r_open_out）
                    if bridge_len >= 10.0 {
                        let tang_end = [0.0, dr[2], -dr[1]];
                        let neg_tang_end = [-tang_end[0], -tang_end[1], -tang_end[2]];
                        let br_b = format!("{bname}_过渡踏板{ei}");
                        let sk_br = format!("草图_过渡踏板_{comp_id}_{ei}");
                        let x_ax = [1.0, 0.0, 0.0];
                        // 右手系验证：neg_tang_end × X = +dr（严格从 r_in 朝塔外挤出至 r_open_out）；
                        // 当 ei==1 时直梯在 +tang_end 侧，故取 s ∈ [-bridge_len, 4.0] 沿 -neg_tang_end = +tang_end 伸向直梯
                        let (s0, s1) = if ei == 1 {
                            (-bridge_len, 4.0)
                        } else {
                            (-4.0, bridge_len)
                        };
                        cmd(
                            "sketch.create",
                            json!({
                                "plane": {
                                    "origin": pt3_at(x_abs, end_ang, r_in),
                                    "x_dir": neg_tang_end,
                                    "y_dir": x_ax,
                                },
                                "name": sk_br,
                            }),
                        )?;
                        cmd(
                            "sketch.line",
                            json!({
                                "points": [
                                    [s0, 0.0],
                                    [s1, 0.0],
                                    [s1, deck_t],
                                    [s0, deck_t],
                                ],
                                "closed": true,
                            }),
                        )?;
                        cmd(
                            "solid.extrude",
                            json!({
                                "sketch": sk_br,
                                "distance": (r_open_out - r_in).max(50.0),
                                "direction": "positive",
                                "operation": "new",
                                "body_name": br_b,
                            }),
                        )?;
                        tools.push(br_b);
                    }
                    continue;
                }
                // 内侧端头立柱
                let ep = format!("{bname}_端头立柱{ei}");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": sei_p.rail_tube_diameter_mm * 0.5,
                        "height": rail_h,
                        "base": pt3_at(x_abs + deck_t - 1.0, end_ang, r_end_in),
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": ep,
                    }),
                )?;
                tools.push(ep);
                // 端头顶部扶手与中间横杆（沿径向从 r_end_in 连通至外缘立柱 post_r）
                for &(h_off, rad, tag) in &[
                    (rail_h, 16.0, "端头扶手"),
                    (rail_h * 0.5, 12.5, "端头横杆"),
                ] {
                    let er = format!("{bname}_{tag}{ei}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": rad,
                            "height": end_rail_len,
                            "base": pt3_at(x_abs + deck_t + h_off, end_ang, r_end_in),
                            "axis": dr,
                            "operation": "new",
                            "body_name": er,
                        }),
                    )?;
                    tools.push(er);
                }
                // 端头踢脚板（厚 6 mm × 高 toeboard_h × 径向 r_in..r_ext）
                let ek = format!("{bname}_端头踢脚板{ei}");
                let sk_ek = format!("草图_端头踢脚板_{comp_id}_{ei}");
                cmd(
                    "sketch.create",
                    json!({
                        "plane": {
                            "origin": pt3_at(x_abs + deck_t - 1.0, end_ang, r_in),
                            "x_dir": dr,
                            "y_dir": [1.0, 0.0, 0.0],
                        },
                        "name": sk_ek,
                    }),
                )?;
                let radial_w = (r_ext - r_in).max(50.0);
                cmd(
                    "sketch.line",
                    json!({
                        "points": [
                            [0.0, 0.0],
                            [radial_w, 0.0],
                            [radial_w, toeboard_h],
                            [0.0, toeboard_h],
                        ],
                        "closed": true,
                    }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_ek,
                        "distance": 6.0,
                        "start_offset": -3.0,
                        "direction": "positive",
                        "operation": "new",
                        "body_name": ek,
                    }),
                )?;
                tools.push(ek);
            }
        }

        // 3b. 走道板内外缘包边裙边/角钢（沿走道板下方延伸 65 mm，提升视觉与结构刚度）
        for &(r_edge_in, r_edge_out, tag) in &[
            (r_ext - 8.0, r_ext, "外包边框"),
            (r_in, r_in + 8.0, "内包边框"),
        ] {
            let rim_b = format!("{bname}_{tag}");
            if full_ring {
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_edge_out,
                        "height": 65.0,
                        "base": [x_abs - 64.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": rim_b,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_edge_in,
                        "height": 85.0,
                        "base": [x_abs - 74.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [rim_b],
                    }),
                )?;
            } else {
                extrude_annular_sector(
                    &format!("草图_{tag}_{comp_id}"),
                    r_edge_in,
                    r_edge_out,
                    a_start,
                    arc_deg,
                    x_abs - 64.0,
                    65.0,
                    &rim_b,
                )?;
            }
            tools.push(rim_b);
        }

        // 4. 平台下部加强型牛腿托架（16 mm 三角腹板 + 顶缘支撑翼板 + 壳体贴壁立垫板）+ 环形阵列
        let brk0_ang = if n_brackets == 1 {
            input.angle_deg
        } else {
            a_start
        }
        .rem_euclid(360.0);
        let bb0 = format!("{bname}_支撑托架0");
        let d_brk = radial_dir(brk0_ang);
        let brk_r0 = r_out - 2.0;
        let brk_reach = ((r_ext - 40.0) - brk_r0).max(80.0);
        let sk_brk = format!("草图_平台托架_{comp_id}_0");
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": [x_abs, d_brk[1] * brk_r0, d_brk[2] * brk_r0],
                    "x_dir": [0.0, d_brk[1], d_brk[2]],
                    "y_dir": [1.0, 0.0, 0.0],
                },
                "name": sk_brk,
            }),
        )?;
        cmd(
            "sketch.line",
            json!({
                "points": [
                    [0.0, 2.0],
                    [brk_reach, 2.0],
                    [0.0, -320.0],
                ],
                "closed": true,
            }),
        )?;
        cmd(
            "solid.extrude",
            json!({
                "sketch": sk_brk,
                "distance": 16.0,
                "start_offset": -8.0,
                "direction": "positive",
                "operation": "new",
                "body_name": bb0,
            }),
        )?;
        // 顶缘水平支撑翼板（径向 brk_r0..brk_r0+brk_reach，切向宽 64 mm，厚 10 mm，紧贴走道板底面）
        let flg_top = format!("{bname}_托架翼板0");
        let sk_ft = format!("草图_托架翼板_{comp_id}_0");
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": [x_abs - 10.0, d_brk[1] * brk_r0, d_brk[2] * brk_r0],
                    "x_dir": [0.0, d_brk[1], d_brk[2]],
                    "y_dir": [1.0, 0.0, 0.0],
                },
                "name": sk_ft,
            }),
        )?;
        cmd(
            "sketch.line",
            json!({
                "points": [
                    [0.0, 0.0],
                    [brk_reach, 0.0],
                    [brk_reach, 11.0],
                    [0.0, 11.0],
                ],
                "closed": true,
            }),
        )?;
        cmd(
            "solid.extrude",
            json!({
                "sketch": sk_ft,
                "distance": 64.0,
                "start_offset": -32.0,
                "direction": "positive",
                "operation": "new",
                "body_name": flg_top,
            }),
        )?;
        // 壳体贴壁立垫板（径向 brk_r0-2..brk_r0+10，轴向 x_abs-350..x_abs+2，切向宽 100 mm）
        let wall_pad = format!("{bname}_托架垫板0");
        let sk_wp = format!("草图_托架垫板_{comp_id}_0");
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": [x_abs, d_brk[1] * brk_r0, d_brk[2] * brk_r0],
                    "x_dir": [0.0, d_brk[1], d_brk[2]],
                    "y_dir": [1.0, 0.0, 0.0],
                },
                "name": sk_wp,
            }),
        )?;
        cmd(
            "sketch.line",
            json!({
                "points": [
                    [-2.0, -350.0],
                    [10.0, -350.0],
                    [10.0, 2.0],
                    [-2.0, 2.0],
                ],
                "closed": true,
            }),
        )?;
        cmd(
            "solid.extrude",
            json!({
                "sketch": sk_wp,
                "distance": 100.0,
                "start_offset": -50.0,
                "direction": "positive",
                "operation": "new",
                "body_name": wall_pad,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bb0,
                "tools": [flg_top, wall_pad],
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
        tools.push(bb0.clone());
        if n_brackets > 1 {
            let brk_span = if full_ring { 360.0 } else { arc_deg };
            let rep_b = cmd(
                "solid.pattern.circular",
                json!({
                    "bodies": [bb0],
                    "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                    "count": n_brackets,
                    "angle": format!("{:.6} deg", brk_span),
                    "reversed": true,
                    "body_name_template": format!("{bname}_支撑托架{{i}}"),
                    "body_name_start": 1,
                }),
            )?;
            if let Some(arr) = rep_b.get("created_bodies").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(n) = v.as_str() {
                        tools.push(n.to_string());
                    }
                }
            }
        }

        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": tools,
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
    }

    let area_m2 = 0.5 * (r_ext * r_ext - r_in * r_in) * arc_rad * 1e-6;
    let mass_kg = area_m2 * 58.0 + (arc_len_out * 1e-3) * 18.0 + (n_brackets as f64) * 12.0;
    params.insert(
        "standard".into(),
        json!("GB 4053.3-2025 / SEI D-CV510901C-2024"),
    );
    params.insert("platform_width_mm".into(), json!(width));
    params.insert("platform_arc_deg".into(), json!(arc_deg));
    params.insert(
        "platform_area_m2".into(),
        json!((area_m2 * 100.0).round() / 100.0),
    );
    params.insert("rail_height_mm".into(), json!(rail_h));
    params.insert("toeboard_height_mm".into(), json!(toeboard_h));
    params.insert("bracket_count".into(), json!(n_brackets));
    params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
    Ok((
        cname,
        bname,
        format!(
            "GB 4053.3-2025 / {} W={width:.0} {arc_deg:.0}° ({area_m2:.2}m²)",
            crate::standards::data::vcad_platform_data::PLATFORM_STD_CODE
        ),
    ))
}

pub(super) fn build_ladder(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let x_abs = ctx.x_abs;
    let r_out = ctx.r_out;
    let d = ctx.d;
    let preview = ctx.preview;

    if ctx.is_head {
        return Err(invalid("parent_id", "钢直梯仅支持安装在筒节（shell）上"));
    }
    let sei_l = crate::standards::data::vcad_platform_data::SEI_LADDER;
    let sei_c = crate::standards::data::vcad_platform_data::SEI_CAGE;
    let len = input.ladder_length_mm.unwrap_or(3600.0);
    if !(600.0..=15000.0).contains(&len) {
        return Err(invalid(
            "ladder_length_mm",
            "GB 4053.1-2025 / SEI D-CV510901C-2024 钢直梯高度需在 600 ~ 15000 mm 之间",
        ));
    }
    let standoff = input.standoff_mm.unwrap_or(200.0).clamp(150.0, 400.0);
    let with_cage = input.with_cage.unwrap_or(len > 3000.0);
    let half_w = sei_l.width_mm * 0.5; // SEI D-CV510901C-2024 梯宽 500 mm（250|250）
    let rung_pitch = sei_l.rung_spacing_mm;
    let rung_count = (len / rung_pitch).floor().max(2.0) as usize;
    let r_lad = r_out + standoff;
    let tang = [0.0, d[2], -d[1]];
    let pt_rt = |x: f64, r: f64, s: f64| [x, d[1] * r + tang[1] * s, d[2] * r + tang[2] * s];
    let dxf_wrap = |body: &str| format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n");
    let dxf_circle = |cx: f64, cy: f64, r: f64| {
        format!("0\nCIRCLE\n8\n0\n10\n{cx:.4}\n20\n{cy:.4}\n40\n{r:.4}\n")
    };
    let dxf_rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        format!(
            "0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y0:.4}\n\
             0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y1:.4}\n\
             0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y1:.4}\n\
             0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y0:.4}\n"
        )
    };
    control::progress(0.2, &format!("创建钢直梯 {id}：GB 4053.1-2025 L={len:.0}"));
    let (cid, cname, bname) = create_component(&format!("LADDER_L{len:.0}"))?;

    let top_handrail_h =
        crate::standards::data::vcad_platform_data::gb4053_rail_height_mm(x_abs + len);
    // GB 4053.1-2025：带护笼直梯在出口处左右梯梁上延 top_handrail_h 作为平台出入口双扶手（此段无踏棍，供迈步进平台）
    let rail_total_len = if with_cage && len > sei_c.start_height_mm {
        len + top_handrail_h
    } else {
        len
    };

    // 1. 左、右双梯梁（SEI 60×10 扁钢截面，单张 YZ 草图一次挤出，仅 3 次调用）
    let mut extra_rails: Vec<String> = Vec::new();
    let main_rail = if preview {
        let sk_r = format!("草图_爬梯边梁_{cid}");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk_r }))?;
        for &side in &[-half_w, half_w] {
            let corners = [
                pt_rt(0.0, r_lad - 30.0, side - 5.0),
                pt_rt(0.0, r_lad + 30.0, side - 5.0),
                pt_rt(0.0, r_lad + 30.0, side + 5.0),
                pt_rt(0.0, r_lad - 30.0, side + 5.0),
            ];
            let pts: Vec<[f64; 2]> = corners.iter().map(|c| [c[1], c[2]]).collect();
            cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
        }
        let rep_rail = cmd(
            "solid.extrude",
            json!({
                "sketch": sk_r,
                "distance": rail_total_len,
                "start_offset": x_abs,
                "direction": "positive",
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        let rail_bodies = collect_created_bodies(&rep_rail, &bname);
        let head = rail_bodies.first().cloned().unwrap_or_else(|| bname.clone());
        if rail_bodies.len() > 1 {
            extra_rails.extend(rail_bodies.into_iter().skip(1));
        }
        head
    } else {
        let mut rail_dxf = String::new();
        for &side in &[-half_w, half_w] {
            let corners = [
                pt_rt(0.0, r_lad - 30.0, side - 5.0),
                pt_rt(0.0, r_lad + 30.0, side - 5.0),
                pt_rt(0.0, r_lad + 30.0, side + 5.0),
                pt_rt(0.0, r_lad - 30.0, side + 5.0),
            ];
            for k in 0..4 {
                let a = corners[k];
                let b = corners[(k + 1) % 4];
                rail_dxf.push_str(&format!(
                    "0\nLINE\n8\n0\n10\n{:.4}\n20\n{:.4}\n11\n{:.4}\n21\n{:.4}\n",
                    a[1], a[2], b[1], b[2]
                ));
            }
        }
        let sk_r = format!("草图_爬梯边梁_{cid}");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk_r }))?;
        cmd(
            "sketch.insert_dxf",
            json!({ "sketch": sk_r, "text": dxf_wrap(&rail_dxf), "units": "mm", "fixed": true }),
        )?;
        let rep_rail = cmd(
            "solid.extrude",
            json!({
                "sketch": sk_r,
                "distance": rail_total_len,
                "start_offset": x_abs,
                "direction": "positive",
                "operation": "new",
                "body_name": bname,
            }),
        )?;
        let rail_bodies = collect_created_bodies(&rep_rail, &bname);
        let head = rail_bodies.first().cloned().unwrap_or_else(|| bname.clone());
        if rail_bodies.len() > 1 {
            extra_rails.extend(rail_bodies.into_iter().skip(1));
        }
        head
    };
    let bname = main_rail;

    if !preview {
        let mut conn_bodies: Vec<String> = Vec::new();
        let mut hoop_bodies: Vec<String> = Vec::new();
        let mut cv_bodies: Vec<String> = Vec::new();

        // 2. 全数量 Ø20 踏棍（GB 4053.1-2025 / SEI D-CV510901C-2024，300 mm 步距）：单张 DXF 一次挤出
        let rung_bodies = {
            let mut rung_dxf = String::new();
            let rr = sei_l.rung_diameter_mm * 0.5;
            for i in 0..rung_count {
                let xr = (i as f64 + 0.5) * len / (rung_count as f64);
                rung_dxf.push_str(&dxf_circle(xr, 0.0, rr));
            }
            let sk_rg = format!("草图_爬梯踏棍_{cid}");
            let rb = format!("{bname}_踏棍");
            cmd(
                "sketch.create",
                json!({
                    "plane": {
                        "origin": pt_rt(x_abs, r_lad, half_w),
                        "x_dir": [1.0, 0.0, 0.0],
                        "y_dir": d,
                    },
                    "name": sk_rg,
                }),
            )?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_rg, "text": dxf_wrap(&rung_dxf), "units": "mm", "fixed": true }),
            )?;
            let rep_rung = cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_rg,
                    "distance": half_w * 2.0,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": rb,
                }),
            )?;
            collect_created_bodies(&rep_rung, &rb)
        };

        // 3. 撑脚拉杆（每 1500 mm 一对，首尾必设）：单张 DXF 一次挤出
        let tie_bodies = {
            let n_ties = ((len / 1500.0).ceil() as usize + 1).clamp(2, 10);
            let mut tie_dxf = String::new();
            for i in 0..n_ties {
                let xt = len * (i as f64) / ((n_ties - 1) as f64);
                for &side in &[-half_w, half_w] {
                    tie_dxf.push_str(&dxf_rect(xt - 20.0, side - 6.0, xt + 20.0, side + 6.0));
                }
            }
            let r_tie_start = arc_chord_r(r_out, half_w + 6.0) - 4.0;
            let tie_dist = (r_lad - r_tie_start) + 2.0;
            let sk_t = format!("草图_爬梯撑脚_{cid}");
            let tb = format!("{bname}_撑脚");
            cmd(
                "sketch.create",
                json!({
                    "plane": {
                        "origin": pt_rt(x_abs, r_tie_start, 0.0),
                        "x_dir": [1.0, 0.0, 0.0],
                        "y_dir": tang,
                    },
                    "name": sk_t,
                }),
            )?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_t, "text": dxf_wrap(&tie_dxf), "units": "mm", "fixed": true }),
            )?;
            let rep_tie = cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_t,
                    "distance": tie_dist,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": tb,
                }),
            )?;
            collect_created_bodies(&rep_tie, &tb)
        };

        // 4. GB 4053.1-2025 / SEI D-CV510901C-2024 Ø700 安全护笼：
        // 顶圈上沿严格平齐平台栏杆顶高（x_abs + len + top_handrail_h），立杆不超伸；
        // 全部水平圈均通过左右连接扁钢焊固到梯框/出口上延扶手上，平台进出侧完全敞开。
        if with_cage && len > sei_c.start_height_mm {
            let exit_side = input
                .exit_side
                .as_deref()
                .unwrap_or("front")
                .trim()
                .to_ascii_lowercase();
            let x_c0 = x_abs + sei_c.start_height_mm;
            let x_c1 = x_abs + len + top_handrail_h;
            let x_plat = x_abs + len;
            let cage_h = (x_c1 - x_c0).max(600.0);
            let cage_h_below_plat = (x_plat - x_c0).max(300.0);
            let r_cage = sei_c.depth_mm * 0.5;
            let r_center = r_lad;
            let hoop_angles: [f64; 7] = [-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0];

            // 4a) 7 根护笼立杆：GB 4053.1-2025 侧进出时，朝平台侧的边缘竖筋截断在平台踏面标高 x_plat，留出贯通迈步门洞
            let mut cv_dxf = String::new();
            let mut side_cut_deg: Option<f64> = None;
            for &deg in &hoop_angles {
                if (exit_side == "left" && (deg + 90.0).abs() < 1e-3)
                    || (exit_side == "right" && (deg - 90.0).abs() < 1e-3)
                {
                    side_cut_deg = Some(deg);
                    continue;
                }
                let rad = deg.to_radians();
                let p = pt_rt(0.0, r_center + r_cage * rad.cos(), r_cage * rad.sin());
                cv_dxf.push_str(&dxf_circle(p[1], p[2], 10.0));
            }
            let sk_cv = format!("草图_护笼竖筋_{cid}");
            let cv_b = format!("{bname}_护笼竖筋");
            cmd("sketch.create", json!({ "plane": "YZ", "name": sk_cv }))?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_cv, "text": dxf_wrap(&cv_dxf), "units": "mm", "fixed": true }),
            )?;
            let rep_cv = cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_cv,
                    "distance": cage_h,
                    "start_offset": x_c0,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": cv_b,
                }),
            )?;
            cv_bodies = collect_created_bodies(&rep_cv, &cv_b);
            if let Some(deg) = side_cut_deg {
                let rad = deg.to_radians();
                let p = pt_rt(x_c0, r_center + r_cage * rad.cos(), r_cage * rad.sin());
                let side_bar = format!("{bname}_护笼门侧竖筋");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 10.0,
                        "height": cage_h_below_plat,
                        "base": p,
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": side_bar,
                    }),
                )?;
                cv_bodies.push(side_bar);
            }

            // 4b) 全部水平护笼圈（50×6 扁钢，间距 900 mm，首圈底平 x_c0、顶圈顶平 x_c1）
            let n_hoops = ((cage_h / sei_c.hoop_spacing_mm).ceil() as usize + 1).clamp(2, 24);
            let hoop_x0 = x_c0 + 25.0;
            let hoop_x1 = (x_c1 - 25.0).max(hoop_x0 + 10.0);
            let mut ch_dxf = String::new();
            for h in 0..n_hoops {
                let xh = hoop_x0 + (hoop_x1 - hoop_x0) * (h as f64) / ((n_hoops - 1) as f64);
                ch_dxf.push_str(&dxf_rect(xh - 25.0, r_cage - 3.0, xh + 25.0, r_cage + 3.0));
            }
            let sk_ch = format!("草图_护笼水平环_{cid}");
            let ch_b = format!("{bname}_护笼水平环");
            cmd("sketch.create", json!({ "plane": "XY", "name": sk_ch }))?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_ch, "text": dxf_wrap(&ch_dxf), "units": "mm", "fixed": true }),
            )?;
            let rep_ch = cmd(
                "solid.revolve",
                json!({
                    "sketch": sk_ch,
                    "axis": { "type": "world", "axis": "X" },
                    "angle": 184.0,
                    "symmetric": true,
                    "profiles": "all",
                    "operation": "new",
                    "body_name": ch_b,
                }),
            )?;
            hoop_bodies = collect_created_bodies(&rep_ch, &ch_b);
            // 同步旋转并平移全部多轮廓水平护笼圈，避免第 2~N 道环滞留在原点
            if input.angle_deg.abs() > 1e-6 {
                cmd(
                    "solid.move",
                    json!({
                        "bodies": hoop_bodies,
                        "origin": [0.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "angle": -input.angle_deg,
                    }),
                )?;
            }
            cmd(
                "solid.move",
                json!({
                    "bodies": hoop_bodies,
                    "translate": [0.0, d[1] * r_center, d[2] * r_center],
                }),
            )?;

            // 4c) 护笼水平圈与梯框/出口扶手左右连接扁钢（平台出入口标高以上不在 exit_side 侧横跨门洞）
            let mut conn_dxf = String::new();
            for h in 0..n_hoops {
                let xh = hoop_x0 + (hoop_x1 - hoop_x0) * (h as f64) / ((n_hoops - 1) as f64);
                let in_exit_gate = xh > x_plat + 20.0;
                if !(in_exit_gate && exit_side == "left") {
                    conn_dxf.push_str(&dxf_rect(
                        xh - 24.0,
                        -r_cage,
                        xh + 24.0,
                        -(half_w - 6.0),
                    ));
                }
                if !(in_exit_gate && exit_side == "right") {
                    conn_dxf.push_str(&dxf_rect(
                        xh - 24.0,
                        half_w - 6.0,
                        xh + 24.0,
                        r_cage,
                    ));
                }
            }
            let sk_cc = format!("草图_护笼连接_{cid}");
            let cc_b = format!("{bname}_护笼连接件");
            cmd(
                "sketch.create",
                json!({
                    "plane": {
                        "origin": pt_rt(0.0, r_center - 3.0, 0.0),
                        "x_dir": [1.0, 0.0, 0.0],
                        "y_dir": tang,
                    },
                    "name": sk_cc,
                }),
            )?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_cc, "text": dxf_wrap(&conn_dxf), "units": "mm", "fixed": true }),
            )?;
            let rep_cc = cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_cc,
                    "distance": 6.0,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": cc_b,
                }),
            )?;
            conn_bodies = collect_created_bodies(&rep_cc, &cc_b);
        }

        // 分步按物理连通顺序稳健合并，避免 70+ 实体一次性 union_all 触发 SMLib 拓扑冲突
        // 第一步：梯子本体（左梯梁 + 踏棍 + 右梯梁 + 撑脚）
        let mut frame_tools: Vec<String> = Vec::new();
        frame_tools.extend(rung_bodies);
        frame_tools.extend(extra_rails);
        frame_tools.extend(tie_bodies);
        frame_tools.retain(|name| name != &bname);
        if !frame_tools.is_empty() {
            cmd(
                "solid.combine",
                json!({
                    "target": bname,
                    "tools": frame_tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;
        }
        // 第二步：护笼组件依次合入（连接扁钢 → 水平护笼环 → 护笼竖筋）
        for mut group in [conn_bodies, hoop_bodies, cv_bodies] {
            group.retain(|name| name != &bname);
            if !group.is_empty() {
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": group,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
            }
        }
    }

    let top_handrail_h = crate::standards::data::vcad_platform_data::gb4053_rail_height_mm(x_abs + len);
    let cage_len_m = if with_cage && len > sei_c.start_height_mm {
        (len + top_handrail_h - sei_c.start_height_mm).max(0.0) * 1e-3
    } else {
        0.0
    };
    let mass_kg = (len * 1e-3) * 16.0 + cage_len_m * 22.0;
    params.insert(
        "standard".into(),
        json!("GB 4053.1-2025 / SEI D-CV510901C-2024"),
    );
    params.insert("ladder_length_mm".into(), json!(len));
    params.insert("ladder_width_mm".into(), json!(sei_l.width_mm));
    params.insert("standoff_mm".into(), json!(standoff));
    params.insert("rung_count".into(), json!(rung_count));
    params.insert("with_cage".into(), json!(with_cage));
    params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
    let cage_tag = if with_cage { " (含Ø700护笼)" } else { "" };
    Ok((
        cname,
        bname,
        format!("GB 4053.1-2025 / SEI D-CV510901C-2024 L={len:.0}mm{cage_tag}"),
    ))
}
