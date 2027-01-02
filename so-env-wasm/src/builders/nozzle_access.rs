//! 6 面工艺接管（自动布尔 `ID` 真通孔 + PN10 PL FF 衬胶翻边法兰）、
//! 走道板、工作桥/门洞自动避让护栏踢脚板，以及带贴壁撑脚的护笼直梯。

use crate::cad::{
    box_center, box_corner, cut_cylinder, cylinder, hollow_tube, paint_opaque, Palette,
};
use crate::craft::plugin::types::PluginError;
use env_schema::{BasinSpec, BlockedInterval, DetailLevel};
use pv_standards::{find_pipe_spec, find_pn10_flange};
use std::f64::consts::TAU;

/// 构造全部工艺/排泥/排气接管，默认执行池壁/底板/底衬真通孔切割。
pub fn build_nozzles(b: &BasinSpec, detail: DetailLevel) -> Result<(), PluginError> {
    let [ox, oy, oz] = b.origin_mm;
    let bot_n = format!("{}_底板", b.tag);
    let lin_n = format!("{}_底部内衬", b.tag);
    let has_lin = b.lining.as_ref().is_some_and(|l| l.kind != env_schema::LiningKind::None);

    for nz in &b.nozzles {
        let p_spec = find_pipe_spec(nz.dn);
        let od = p_spec.map(|p| p.od_mm).unwrap_or((nz.dn as f64) + 18.0);
        let wt = p_spec.map(|p| p.wall_mm).unwrap_or(6.0);
        let id = (od - 2.0 * wt).max(20.0);

        let f_spec = find_pn10_flange(nz.dn);
        let fod = f_spec.map(|f| f.od_mm).unwrap_or(od + 115.0);
        let pcd = f_spec.map(|f| f.pcd_mm).unwrap_or(od + 75.0);
        let fthk = f_spec.map(|f| f.thickness_mm).unwrap_or(22.0);
        let rf_od = f_spec.map(|f| f.rf_od_mm).unwrap_or(od + 48.0);
        let n_bolts = f_spec.map(|f| f.bolt_count).unwrap_or(8) as usize;
        let bolt_d = f_spec.map(|f| f.bolt_size_mm).unwrap_or(20.0);

        let c = [ox + nz.center_mm[0], oy + nz.center_mm[1], oz + nz.center_mm[2]];
        let proj = nz.projection_mm.max(120.0);

        #[allow(clippy::type_complexity)]
        let (axis, dir, pipe_base, flg_base, ff_base, gsk_base, cut_base, targets): (&str, f64, [f64; 3], [f64; 3], [f64; 3], [f64; 3], [f64; 3], Vec<String>) = match nz.face.as_str() {
            "-X" => ("X", -1.0, [c[0] - proj, c[1], c[2]], [c[0] - proj, c[1], c[2]], [c[0] - proj - 4.0, c[1], c[2]], [c[0] - proj - 7.0, c[1], c[2]], [c[0] - 18.0, c[1], c[2]], vec![format!("{}_左端", b.tag)]),
            "+X" => ("X", 1.0, c, [c[0] + proj - fthk, c[1], c[2]], [c[0] + proj, c[1], c[2]], [c[0] + proj + 4.0, c[1], c[2]], [c[0] - 20.0, c[1], c[2]], vec![format!("{}_右端", b.tag)]),
            "-Y" => ("Y", -1.0, [c[0], c[1] - proj, c[2]], [c[0], c[1] - proj, c[2]], [c[0], c[1] - proj - 4.0, c[2]], [c[0], c[1] - proj - 7.0, c[2]], [c[0], c[1] - 18.0, c[2]], vec![format!("{}_前壁", b.tag)]),
            "+Y" => ("Y", 1.0, c, [c[0], c[1] + proj - fthk, c[2]], [c[0], c[1] + proj, c[2]], [c[0], c[1] + proj + 4.0, c[2]], [c[0], c[1] - 20.0, c[2]], vec![format!("{}_后壁", b.tag)]),
            "+Z" => ("Z", 1.0, c, [c[0], c[1], c[2] + proj - fthk], [c[0], c[1], c[2] + proj], [c[0], c[1], c[2] + proj + 4.0], [c[0], c[1], c[2] - 20.0], vec![format!("{}_可拆密闭顶盖", b.tag)]),
            _ => ("Z", -1.0, [c[0], c[1], c[2] - proj], [c[0], c[1], c[2] - proj], [c[0], c[1], c[2] - proj - 4.0], [c[0], c[1], c[2] - proj - 7.0], [c[0], c[1], c[2] - 18.0], if has_lin { vec![bot_n.clone(), lin_n.clone()] } else { vec![bot_n.clone()] }),
        };

        let pfx = format!("{}_{}_DN{}", b.tag, nz.id, nz.dn);
        let pn = format!("{pfx}_接管");
        let fn_n = format!("{pfx}_PL法兰");
        hollow_tube(&pn, pipe_base, axis, od, id, proj)?;
        hollow_tube(&fn_n, flg_base, axis, fod, od - 1.0, fthk)?;
        paint_opaque(&[&pn], Palette::SHELL_CS, 0.60, 0.45);
        paint_opaque(&[&fn_n], Palette::SS304, 0.85, 0.30);

        if nz.lined_flange {
            let ff_n = format!("{pfx}_翻边FF");
            let gk_n = format!("{pfx}_FF垫片");
            hollow_tube(&ff_n, ff_base, axis, rf_od, id, 4.0)?;
            hollow_tube(&gk_n, gsk_base, axis, rf_od, id, 3.0)?;
            paint_opaque(&[&ff_n], Palette::SS304, 0.80, 0.32);
            paint_opaque(&[&gk_n], Palette::GASKET_BLACK, 0.05, 0.90);
        }

        // detailed 模式下完整建出螺柱与双螺母
        if detail == DetailLevel::Detailed {
            for bi in 0..n_bolts {
                let ang = (bi as f64) * TAU / (n_bolts as f64);
                let u = (pcd * 0.5) * ang.cos();
                let v = (pcd * 0.5) * ang.sin();
                let bn = format!("{pfx}_螺栓{}", bi + 1);
                let b_base = match axis {
                    "X" => [flg_base[0] + if dir < 0.0 { -18.0 } else { -12.0 }, flg_base[1] + u, flg_base[2] + v],
                    "Y" => [flg_base[0] + u, flg_base[1] + if dir < 0.0 { -18.0 } else { -12.0 }, flg_base[2] + v],
                    _ => [flg_base[0] + u, flg_base[1] + v, flg_base[2] + if dir < 0.0 { -18.0 } else { -12.0 }],
                };
                cylinder(&bn, b_base, axis, bolt_d, fthk + 30.0)?;
                paint_opaque(&[&bn], Palette::SS304, 0.88, 0.28);
            }
        }

        // 对非泥斗底的宿主壁/顶盖执行真通孔布尔切割（仅当有可拆密闭顶盖时才切 +Z 面）
        let is_hopper_nozzle = nz.face == "-Z" && !b.hoppers().is_empty();
        let has_top_cover = matches!(b.top_style, env_schema::TopStyle::RemovableFlatCover { .. });
        let should_cut = nz.cut_opening && !is_hopper_nozzle && (nz.face != "+Z" || has_top_cover);
        if should_cut {
            let cut_depth = (b.wall_thk_mm + b.bottom_thk_mm + 40.0).max(60.0);
            let refs: Vec<&str> = targets.iter().map(String::as_str).collect();
            cut_cylinder(cut_base, axis, id, cut_depth, &refs)?;
        }
    }
    Ok(())
}

/// 根据走道板实际矩形动态计算端面护栏的 Y 向起止范围（消除硬编码 1800）。
fn walkway_y_span(acc: &env_schema::BasinAccessSpec, w: f64) -> (f64, f64) {
    if let Some([_, _, wy0, wy1]) = acc.walkway_rect_mm {
        let a = wy0.clamp(0.0, w);
        let b = wy1.clamp(0.0, w);
        if b - a >= 100.0 {
            return (a, b);
        }
    }
    (0.0, w)
}

/// 将区间 `[0, total]` 减去所有 `blocked`（左右各留 `5 mm` 间隙），得到安全踢脚板分段列表。
fn subtract_intervals(total: f64, blocked: &[BlockedInterval]) -> Vec<[f64; 2]> {
    let mut cuts: Vec<[f64; 2]> = blocked
        .iter()
        .filter(|bi| bi.break_toeboard)
        .map(|bi| [(bi.start_mm - 5.0).max(0.0), (bi.end_mm + 5.0).min(total)])
        .collect();
    cuts.sort_by(|a, b| a[0].total_cmp(&b[0]));

    let mut segs = Vec::new();
    let mut cur = 0.0;
    for [s, e] in cuts {
        if s > cur + 20.0 {
            segs.push([cur, s]);
        }
        cur = cur.max(e);
    }
    if total > cur + 20.0 {
        segs.push([cur, total]);
    }
    segs
}

/// 构造走道板、自动避让工作桥的 `GB 4053.3` 安全黄护栏及 `GB 4053.1` 护笼直梯。
pub fn build_access(b: &BasinSpec) -> Result<(), PluginError> {
    let Some(acc) = &b.access else {
        return Ok(());
    };
    let [ox, oy, oz] = b.origin_mm;
    let (l, w, h) = (b.length_mm, b.width_mm, b.height_mm);
    let z_rim = oz + h;
    let gh = acc.guardrail_height_mm;

    // 1. 池顶花纹走道板
    if let Some([x0, x1, y0, y1]) = acc.walkway_rect_mm {
        let wn = format!("{}_顶部走道板", b.tag);
        box_corner(&wn, [ox + x0, oy + y0, z_rim], (x1 - x0).max(100.0), (y1 - y0).max(100.0), 10.0)?;
        paint_opaque(&[&wn], Palette::STEEL_GRAY, 0.55, 0.55);
    }

    // 2. 自动汇总所有工作桥障碍区间（用于护栏立柱抬齐与踢脚板留 5 mm 分段断开）
    let mut blocked_x = acc.extra_blocked_y_minus.clone();
    for sc in &b.scrapers {
        let half = sc.bridge_width_mm * 0.5;
        blocked_x.push(BlockedInterval {
            start_mm: sc.center_xy_mm[0] - half,
            end_mm: sc.center_xy_mm[0] + half,
            bridge_top_z_offset_mm: Some(h + 170.0),
            break_toeboard: true,
        });
    }

    let mut rail_parts = Vec::new();
    let tube_d = 48.0;

    for edge in &acc.guardrail_edges {
        match edge.as_str() {
            "-Y" | "+Y" => {
                let y = if edge == "-Y" { oy + 24.0 } else { oy + w - 24.0 };
                let sname = if edge == "-Y" { "前" } else { "后" };
                let n_posts = ((l / 1000.0).round() as usize).max(3);
                for i in 0..=n_posts {
                    let rx = (l * i as f64) / (n_posts as f64);
                    let mut z_start = z_rim;
                    for bi in &blocked_x {
                        if rx >= bi.start_mm - 5.0 && rx <= bi.end_mm + 5.0 {
                            if let Some(btz) = bi.bridge_top_z_offset_mm {
                                z_start = z_start.max(oz + btz);
                            }
                        }
                    }
                    let pn = format!("{}_{}栏柱{}", b.tag, sname, i + 1);
                    cylinder(&pn, [ox + rx, y, z_start], "Z", tube_d, (z_rim + gh - z_start).max(300.0))?;
                    rail_parts.push(pn);
                }
                let t_n = format!("{}_{}顶横杆", b.tag, sname);
                let m_n = format!("{}_{}中横杆", b.tag, sname);
                cylinder(&t_n, [ox, y, z_rim + gh], "X", tube_d, l)?;
                cylinder(&m_n, [ox, y, z_rim + gh * 0.52], "X", tube_d, l)?;
                rail_parts.extend([t_n, m_n]);

                // 踢脚板直接按避让区间分段生成，彻底杜绝穿模与拆分改名
                for (si, [s, e]) in subtract_intervals(l, &blocked_x).iter().enumerate() {
                    let kn = format!("{}_{}踢脚板{}", b.tag, sname, si + 1);
                    box_corner(&kn, [ox + s, y - 3.0, z_rim], e - s, 6.0, 100.0)?;
                    rail_parts.push(kn);
                }
            }
            "-X" => {
                let x = ox + 24.0;
                let (wy0, wy1) = walkway_y_span(acc, w);
                let (y0, y1) = (oy + wy0, oy + wy1);
                let ln = (y1 - y0).max(400.0);
                let n_posts = ((ln / 1000.0).round() as usize).max(2);
                for i in 0..=n_posts {
                    let py = y0 + (ln * i as f64) / (n_posts as f64);
                    let pn = format!("{}_左栏柱{}", b.tag, i + 1);
                    cylinder(&pn, [x, py, z_rim], "Z", tube_d, gh)?;
                    rail_parts.push(pn);
                }
                let t_n = format!("{}_左顶横杆", b.tag);
                let m_n = format!("{}_左中横杆", b.tag);
                let k_n = format!("{}_左踢脚板", b.tag);
                cylinder(&t_n, [x, y0, z_rim + gh], "Y", tube_d, ln)?;
                cylinder(&m_n, [x, y0, z_rim + gh * 0.52], "Y", tube_d, ln)?;
                box_corner(&k_n, [x - 3.0, y0, z_rim], 6.0, ln, 100.0)?;
                rail_parts.extend([t_n, m_n, k_n]);
            }
            "+X" => {
                // 若有直梯则自动在梯口处留敞口门洞，并在每段两端补立柱与踢脚板
                let x = ox + l - 24.0;
                let (wy0, wy1) = walkway_y_span(acc, w);
                let door_blocks = if acc.ladder_edge.as_deref() == Some("+X") {
                    vec![BlockedInterval {
                        start_mm: acc.ladder_offset_mm - 300.0,
                        end_mm: acc.ladder_offset_mm + 300.0,
                        bridge_top_z_offset_mm: None,
                        break_toeboard: true,
                    }]
                } else {
                    Vec::new()
                };
                for (si, [s, e]) in subtract_intervals(wy1 - wy0, &door_blocks.iter().map(|bi| BlockedInterval {
                    start_mm: bi.start_mm - wy0,
                    end_mm: bi.end_mm - wy0,
                    bridge_top_z_offset_mm: None,
                    break_toeboard: true,
                }).collect::<Vec<_>>()).iter().enumerate() {
                    let y_s = oy + wy0 + s;
                    let sl = e - s;
                    let n_posts = ((sl / 1000.0).ceil() as usize).max(1);
                    for i in 0..=n_posts {
                        let py = y_s + (sl * i as f64) / (n_posts as f64);
                        let pn = format!("{}_右栏柱{}_{}", b.tag, si + 1, i + 1);
                        cylinder(&pn, [x, py, z_rim], "Z", tube_d, gh)?;
                        rail_parts.push(pn);
                    }
                    let t_n = format!("{}_右顶横杆{}", b.tag, si + 1);
                    let m_n = format!("{}_右中横杆{}", b.tag, si + 1);
                    let k_n = format!("{}_右踢脚板{}", b.tag, si + 1);
                    cylinder(&t_n, [x, y_s, z_rim + gh], "Y", tube_d, sl)?;
                    cylinder(&m_n, [x, y_s, z_rim + gh * 0.52], "Y", tube_d, sl)?;
                    box_corner(&k_n, [x - 3.0, y_s, z_rim], 6.0, sl, 100.0)?;
                    rail_parts.extend([t_n, m_n, k_n]);
                }
            }
            _ => {}
        }
    }
    let refs: Vec<&str> = rail_parts.iter().map(String::as_str).collect();
    paint_opaque(&refs, Palette::SAFETY_YELLOW, 0.25, 0.42);

    // 3. GB 4053.1 护笼钢直梯（含 4 对贴壁固定撑脚，精确贴合端壁无悬空）
    if acc.ladder_edge.as_deref() == Some("+X") {
        let lx = ox + l + 220.0;
        let ly_c = oy + acc.ladder_offset_mm;
        let rail_half = 225.0;
        let z_floor = 0.0;
        let lad_top = z_rim + gh;

        let mut lad_yellow = Vec::new();
        let mut lad_steel = Vec::new();

        for (sname, dy) in [("A", -rail_half), ("B", rail_half)] {
            let rn = format!("{}_梯梁{}", b.tag, sname);
            box_corner(&rn, [lx, ly_c + dy - 30.0, z_floor], 12.0, 60.0, lad_top - z_floor)?;
            lad_yellow.push(rn);
            let fn_n = format!("{}_梯底脚{}", b.tag, sname);
            box_corner(&fn_n, [lx - 34.0, ly_c + dy - 50.0, z_floor], 80.0, 100.0, 10.0)?;
            lad_steel.push(fn_n);
        }

        // 踏棍（300 mm 步距）
        let mut rz = 300.0;
        while rz < z_rim - 100.0 {
            let rn = format!("{}_踏棍_{:.0}", b.tag, rz);
            cylinder(&rn, [lx + 6.0, ly_c - rail_half, rz], "Y", 22.0, rail_half * 2.0)?;
            lad_yellow.push(rn);
            rz += 300.0;
        }

        // 4 对池壁固定撑脚（精确跨接 X = ox+l 与 X = lx）
        let frac_levels = [0.22, 0.45, 0.68, 0.90];
        for (fi, &fr) in frac_levels.iter().enumerate() {
            let sz = oz + h * fr;
            for (sname, dy) in [("A", -rail_half), ("B", rail_half)] {
                let sn = format!("{}_梯撑{}_{}", b.tag, fi + 1, sname);
                box_corner(&sn, [ox + l, ly_c + dy - 30.0, sz], 220.0, 60.0, 12.0)?;
                lad_steel.push(sn);
            }
        }

        // 安全护笼（GB 4053.1：2.1 m 起）
        if acc.with_cage && z_rim > 2400.0 {
            let cage_cx = lx + 350.0;
            let mut cz = 2100.0;
            while cz <= lad_top {
                let cn = format!("{}_护笼圈_{:.0}", b.tag, cz);
                hollow_tube(&cn, [cage_cx, ly_c, cz], "Z", 700.0, 676.0, 36.0)?;
                lad_yellow.push(cn);
                cz += 730.0;
            }
            for bi in 0..5 {
                let ang = (-75.0 + (bi as f64) * 37.5_f64).to_radians();
                let bx = cage_cx + 344.0 * ang.cos();
                let by = ly_c + 344.0 * ang.sin();
                let bn = format!("{}_护笼条_{}", b.tag, bi + 1);
                box_center(&bn, [bx, by, (2100.0 + lad_top) * 0.5], 24.0, 12.0, lad_top - 2100.0)?;
                lad_yellow.push(bn);
            }
        }

        let yr: Vec<&str> = lad_yellow.iter().map(String::as_str).collect();
        let sr: Vec<&str> = lad_steel.iter().map(String::as_str).collect();
        paint_opaque(&yr, Palette::SAFETY_YELLOW, 0.25, 0.42);
        paint_opaque(&sr, Palette::STEEL_DARK, 0.72, 0.44);
    }
    Ok(())
}
