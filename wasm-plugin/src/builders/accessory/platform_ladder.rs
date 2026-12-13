//! 操作平台与钢直梯建造器（GB 4053.3-2025 / GB 4053.1-2025 / SEI D-CV510901C-2024）。

use super::helpers::arc_chord_r;
use super::AccessoryCtx;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
use crate::core::pipeline::radial_dir;
use crate::store::cmd;
use serde_json::{json, Map, Value};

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
    let yz_at = |ang: f64, r: f64| {
        let dr = radial_dir(ang);
        [dr[1] * r, dr[2] * r]
    };
    let pt3_at = |x: f64, ang: f64, r: f64| {
        let dr = radial_dir(ang);
        [x, dr[1] * r, dr[2] * r]
    };

    // 1. 平台花纹钢板/格栅踏板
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
        let segs = ((arc_deg / 15.0).ceil() as usize).clamp(4, 24);
        let mut pts = Vec::with_capacity((segs + 1) * 2);
        for i in 0..=segs {
            let ang = a_start + arc_deg * (i as f64) / (segs as f64);
            pts.push(yz_at(ang, r_ext));
        }
        for i in (0..=segs).rev() {
            let ang = a_start + arc_deg * (i as f64) / (segs as f64);
            pts.push(yz_at(ang, r_in));
        }
        let sk = format!("Sk_PlatDeck_{comp_id}");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk }))?;
        cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
        let mut ex = json!({
            "sketch": sk,
            "distance": deck_t,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        });
        if x_abs.abs() > 1e-9 {
            ex["start_offset"] = json!(x_abs);
        }
        cmd("solid.extrude", ex)?;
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
        let mut post_angles = Vec::with_capacity(post_count);
        for i in 0..post_count {
            post_angles.push(a_start + arc_deg * (i as f64) / (n_spans as f64));
        }
        // 立杆：1 根种子 + 环形阵列（绕筒体轴线，正向），管径取 SEI D-CV510901C φ38×2.5
        let p0b = format!("{bname}_p0");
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
                    "angle": format!("{:.6} deg", arc_deg),
                    "reversed": true,
                    "body_name_template": format!("{bname}_p{{i}}"),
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

        // 2. 顶部扶手（标高 <20 m 为 1050 mm，≥20 m 为 1200 mm）与中间横杆（rail_h/2）：1 段种子 + 环形阵列
        let a0 = post_angles[0];
        let a1 = if full_ring {
            post_angles[1 % post_count]
        } else {
            post_angles[1]
        };
        for &(h_off, rad, tag) in &[(rail_h, 16.0, "tr"), (rail_h * 0.5, 12.5, "mr")] {
            let p0 = pt3_at(x_abs + deck_t + h_off, a0, post_r);
            let p1 = pt3_at(x_abs + deck_t + h_off, a1, post_r);
            let dv = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let seg_l = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
            if seg_l > 1.0 {
                let rb = format!("{bname}_{tag}0");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": rad,
                        "height": seg_l,
                        "base": p0,
                        "axis": [dv[0] / seg_l, dv[1] / seg_l, dv[2] / seg_l],
                        "operation": "new",
                        "body_name": rb,
                    }),
                )?;
                tools.push(rb.clone());
                if n_spans > 1 {
                    // 每段张角 = arc/n，n 份首尾相接：总跨角 arc*(n-1)/n
                    let span = arc_deg * (n_spans as f64 - 1.0) / (n_spans as f64);
                    let rep = cmd(
                        "solid.pattern.circular",
                        json!({
                            "bodies": [rb],
                            "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                            "count": n_spans,
                            "angle": format!("{:.6} deg", span),
                            "reversed": true,
                            "body_name_template": format!("{bname}_{tag}{{i}}"),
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
            }
        }

        // 3. 踢脚板（H=toeboard_h=100 mm，沿外缘）
        let kick_b = format!("{bname}_kick");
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
            let segs = ((arc_deg / 15.0).ceil() as usize).clamp(4, 24);
            let mut kpts = Vec::with_capacity((segs + 1) * 2);
            for i in 0..=segs {
                let ang = a_start + arc_deg * (i as f64) / (segs as f64);
                kpts.push(yz_at(ang, r_ext));
            }
            for i in (0..=segs).rev() {
                let ang = a_start + arc_deg * (i as f64) / (segs as f64);
                kpts.push(yz_at(ang, r_ext - 6.0));
            }
            let sk_k = format!("Sk_PlatKick_{comp_id}");
            cmd("sketch.create", json!({ "plane": "YZ", "name": sk_k }))?;
            cmd("sketch.line", json!({ "points": kpts, "closed": true }))?;
            let mut ex_k = json!({
                "sketch": sk_k,
                "distance": toeboard_h,
                "direction": "positive",
                "operation": "new",
                "body_name": kick_b,
            });
            if (x_abs + deck_t - 1.0).abs() > 1e-9 {
                ex_k["start_offset"] = json!(x_abs + deck_t - 1.0);
            }
            cmd("solid.extrude", ex_k)?;
        }
        tools.push(kick_b);

        // 4. 平台下部真实三角斜撑牛腿（径向-轴向平面内画直角三角形，沿切向拉伸 16 mm 厚）+ 环形阵列
        let brk0_ang = if n_brackets == 1 {
            input.angle_deg
        } else {
            a_start
        }
        .rem_euclid(360.0);
        let bb0 = format!("{bname}_brk0");
        let d_brk = radial_dir(brk0_ang);
        let brk_r0 = r_out - 2.0;
        let brk_reach = ((r_ext - 40.0) - brk_r0).max(80.0);
        let sk_brk = format!("Sk_PlatBrk_{comp_id}_0");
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
                    "body_name_template": format!("{bname}_brk{{i}}"),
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
    // Preview 模式无 file 命令组权限，禁止调用 sketch.insert_dxf（拒绝会毒化整次事务），
    // 故 preview 下改用原生 sketch.line，正式提交走高速 DXF 单次挤出。
    if preview {
        let sk_r = format!("Sk_LadRail_{cid}");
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
        cmd(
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
        let sk_r = format!("Sk_LadRail_{cid}");
        cmd("sketch.create", json!({ "plane": "YZ", "name": sk_r }))?;
        cmd(
            "sketch.insert_dxf",
            json!({ "sketch": sk_r, "text": dxf_wrap(&rail_dxf), "units": "mm", "fixed": true }),
        )?;
        cmd(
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
    }

    if !preview {
        let mut tools: Vec<String> = Vec::new();

        // 2. 全数量 Ø20 踏棍（GB 4053.1-2025 / SEI D-CV510901C-2024，300 mm 步距）：单张 DXF 一次挤出（50次→3次）
        {
            let mut rung_dxf = String::new();
            let rr = sei_l.rung_diameter_mm * 0.5;
            for i in 0..rung_count {
                let xr = (i as f64 + 0.5) * len / (rung_count as f64);
                rung_dxf.push_str(&dxf_circle(xr, 0.0, rr));
            }
            let sk_rg = format!("Sk_LadRungs_{cid}");
            let rb = format!("{bname}_rungs");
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
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_rg,
                    "distance": half_w * 2.0,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": rb,
                }),
            )?;
            tools.push(rb);
        }

        // 3. 撑脚拉杆（每 1500 mm 一对，首尾必设）：单张 DXF 一次挤出（20次→3次）
        {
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
            let sk_t = format!("Sk_LadTies_{cid}");
            let tb = format!("{bname}_ties");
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
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_t,
                    "distance": tie_dist,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": tb,
                }),
            )?;
            tools.push(tb);
        }

        // 4. GB 4053.1-2025 / SEI D-CV510901C-2024 Ø700 安全护笼：
        // 顶圈上沿严格平齐平台栏杆顶高（x_abs + len + top_handrail_h），立杆不超伸；
        // 全部水平圈均通过左右连接扁钢焊固到梯框/出口上延扶手上，平台进出侧完全敞开。
        if with_cage && len > sei_c.start_height_mm {
            let x_c0 = x_abs + sei_c.start_height_mm;
            let x_c1 = x_abs + len + top_handrail_h;
            let cage_h = (x_c1 - x_c0).max(600.0);
            let r_cage = sei_c.depth_mm * 0.5;
            let r_center = r_lad;
            let hoop_angles: [f64; 7] = [-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0];

            // 4a) 7 根护笼立杆：严格止于顶圈上沿 x_c1（不戳出平台栏杆上方）
            let mut cv_dxf = String::new();
            for &deg in &hoop_angles {
                let rad = deg.to_radians();
                let p = pt_rt(0.0, r_center + r_cage * rad.cos(), r_cage * rad.sin());
                cv_dxf.push_str(&dxf_circle(p[1], p[2], 10.0));
            }
            let sk_cv = format!("Sk_LadCageV_{cid}");
            let cv_b = format!("{bname}_cv");
            cmd("sketch.create", json!({ "plane": "YZ", "name": sk_cv }))?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_cv, "text": dxf_wrap(&cv_dxf), "units": "mm", "fixed": true }),
            )?;
            cmd(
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
            tools.push(cv_b);

            // 4b) 全部水平护笼圈（50×6 扁钢，间距 900 mm，首圈底平 x_c0、顶圈顶平 x_c1）：单张 XY 草图一次回转 190°
            let n_hoops = ((cage_h / sei_c.hoop_spacing_mm).ceil() as usize + 1).clamp(2, 24);
            let hoop_x0 = x_c0 + 25.0;
            let hoop_x1 = (x_c1 - 25.0).max(hoop_x0 + 10.0);
            let mut ch_dxf = String::new();
            for h in 0..n_hoops {
                let xh = hoop_x0 + (hoop_x1 - hoop_x0) * (h as f64) / ((n_hoops - 1) as f64);
                ch_dxf.push_str(&dxf_rect(xh - 25.0, r_cage - 3.0, xh + 25.0, r_cage + 3.0));
            }
            let sk_ch = format!("Sk_LadCageH_{cid}");
            let ch_b = format!("{bname}_ch");
            cmd("sketch.create", json!({ "plane": "XY", "name": sk_ch }))?;
            cmd(
                "sketch.insert_dxf",
                json!({ "sketch": sk_ch, "text": dxf_wrap(&ch_dxf), "units": "mm", "fixed": true }),
            )?;
            cmd(
                "solid.revolve",
                json!({
                    "sketch": sk_ch,
                    "axis": { "type": "world", "axis": "X" },
                    "angle": 190.0,
                    "symmetric": true,
                    "profiles": "all",
                    "operation": "new",
                    "body_name": ch_b,
                }),
            )?;
            if input.angle_deg.abs() > 1e-6 {
                cmd(
                    "solid.move",
                    json!({
                        "bodies": [ch_b],
                        "origin": [0.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "angle": -input.angle_deg,
                    }),
                )?;
            }
            cmd(
                "solid.move",
                json!({
                    "bodies": [ch_b],
                    "translate": [0.0, d[1] * r_center, d[2] * r_center],
                }),
            )?;
            tools.push(ch_b);

            // 4c) 护笼水平圈与梯框/出口扶手左右连接扁钢（50×6，自梯框边柱延伸至 Ø700 护笼环，每圈均稳固收口）
            let mut conn_dxf = String::new();
            for h in 0..n_hoops {
                let xh = hoop_x0 + (hoop_x1 - hoop_x0) * (h as f64) / ((n_hoops - 1) as f64);
                conn_dxf.push_str(&dxf_rect(
                    xh - 25.0,
                    -(r_cage + 3.0),
                    xh + 25.0,
                    -(half_w - 5.0),
                ));
                conn_dxf.push_str(&dxf_rect(
                    xh - 25.0,
                    half_w - 5.0,
                    xh + 25.0,
                    r_cage + 3.0,
                ));
            }
            let sk_cc = format!("Sk_LadCageConn_{cid}");
            let cc_b = format!("{bname}_ch_conn");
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
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk_cc,
                    "distance": 6.0,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": cc_b,
                }),
            )?;
            tools.push(cc_b);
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
