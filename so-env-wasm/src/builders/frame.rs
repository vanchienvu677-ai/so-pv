//! 支承结构（高架钢构底座 / 矮支腿框架）与外壁加劲肋阵（竖肋、腰梁、顶部圈梁）。

use crate::cad::{
    box_center, box_corner, channel_beam, cylinder, hollow_tube, ibeam_span, oriented_strut,
    paint_opaque, Palette,
};
use crate::craft::plugin::types::PluginError;
use env_schema::{BasinSpec, DetailLevel, SupportSpec};
use pv_standards::find_structural_steel;

/// 构造支承结构（高架底座含管柱/柱脚板/可选锚栓/`I20a`底梁/交叉剪刀斜撑）。
pub fn build_support(b: &BasinSpec, detail: DetailLevel) -> Result<(), PluginError> {
    let [ox, oy, oz] = b.origin_mm;
    let (l, w) = (b.length_mm, b.width_mm);

    match &b.support {
        SupportSpec::GroundFlat | SupportSpec::BuriedReinforced { .. } => Ok(()),
        SupportSpec::LegFrame {
            height_mm,
            leg_steel,
            leg_xs_mm,
            base_plate_mm,
        } => {
            let spec = find_structural_steel(leg_steel);
            let h_s = spec.map(|s| s.height_h_mm).unwrap_or(100.0);
            let b_s = spec.map(|s| s.width_b_mm).unwrap_or(48.0);
            let tw = spec.map(|s| s.web_thk_d_mm).unwrap_or(5.3);
            let tf = spec.map(|s| s.flange_thk_t_mm).unwrap_or(8.5);
            let z_floor = oz - height_mm;
            for (i, &lx) in leg_xs_mm.iter().enumerate() {
                for (side, ly) in [("前", 80.0), ("后", w - 80.0)] {
                    let p = format!("{}_支腿_{}_{}", b.tag, side, i + 1);
                    channel_beam(
                        &p,
                        [ox + lx - tw * 0.5, oy + ly - h_s * 0.5, z_floor],
                        *height_mm,
                        "Z",
                        h_s,
                        b_s,
                        tw,
                        tf,
                        Palette::STEEL_DARK,
                    )?;
                    let bp = format!("{p}_脚板");
                    box_center(
                        &bp,
                        [ox + lx, oy + ly, z_floor + base_plate_mm[2] * 0.5],
                        base_plate_mm[0],
                        base_plate_mm[1],
                        base_plate_mm[2],
                    )?;
                    paint_opaque(&[&bp], Palette::STEEL_DARK, 0.72, 0.45);
                }
            }
            Ok(())
        }
        SupportSpec::ElevatedSkid(sk) => {
            let beam = find_structural_steel(&sk.beam_steel);
            let bh = beam.map(|s| s.height_h_mm).unwrap_or(200.0);
            let bb = beam.map(|s| s.width_b_mm).unwrap_or(100.0);
            let btw = beam.map(|s| s.web_thk_d_mm).unwrap_or(7.0);
            let btf = beam.map(|s| s.flange_thk_t_mm).unwrap_or(11.4);

            let brace = find_structural_steel(&sk.brace_steel);
            let br_w = brace.map(|s| s.height_h_mm).unwrap_or(63.0);
            let br_t = brace.map(|s| s.web_thk_d_mm).unwrap_or(6.0);

            let z_floor = oz - sk.height_mm;
            let z_col_top = oz - bh;
            let col_h = (z_col_top - z_floor).max(100.0);
            let col_id = (sk.column_od_mm - 2.0 * sk.column_thk_mm).max(40.0);
            let col_ys = [120.0, w - 120.0];

            // 1. 管柱 + 柱脚板 + 可选 M20 锚栓
            let mut idx = 0usize;
            for &cx in &sk.column_xs_mm {
                for &cy in &col_ys {
                    idx += 1;
                    let cn = format!("{}_柱{}_管柱", b.tag, idx);
                    hollow_tube(
                        &cn,
                        [ox + cx, oy + cy, z_floor + sk.base_plate_mm[2]],
                        "Z",
                        sk.column_od_mm,
                        col_id,
                        (col_h - sk.base_plate_mm[2]).max(50.0),
                    )?;
                    let bp = format!("{}_柱{}_脚板", b.tag, idx);
                    box_center(
                        &bp,
                        [ox + cx, oy + cy, z_floor + sk.base_plate_mm[2] * 0.5],
                        sk.base_plate_mm[0],
                        sk.base_plate_mm[1],
                        sk.base_plate_mm[2],
                    )?;
                    paint_opaque(&[&cn, &bp], Palette::STEEL_DARK, 0.72, 0.44);

                    if detail == DetailLevel::Detailed {
                        let off_x = sk.base_plate_mm[0] * 0.34;
                        let off_y = sk.base_plate_mm[1] * 0.34;
                        let mut a_idx = 0usize;
                        for sx in [-1.0, 1.0] {
                            for sy in [-1.0, 1.0] {
                                a_idx += 1;
                                let an = format!("{}_柱{}_锚栓{}", b.tag, idx, a_idx);
                                cylinder(
                                    &an,
                                    [ox + cx + sx * off_x, oy + cy + sy * off_y, z_floor + sk.base_plate_mm[2]],
                                    "Z",
                                    20.0,
                                    32.0,
                                )?;
                                paint_opaque(&[&an], Palette::SS304, 0.85, 0.3);
                            }
                        }
                    }
                }
            }

            // 2. 纵梁（3 条）与横梁（每柱排 1 条）
            for (i, &ly) in [120.0, w * 0.5, w - 120.0].iter().enumerate() {
                ibeam_span(
                    &format!("{}_纵梁{}", b.tag, i + 1),
                    [ox + l * 0.5, oy + ly, z_col_top],
                    l,
                    "X",
                    bh,
                    bb,
                    btw,
                    btf,
                    Palette::STEEL_DARK,
                )?;
            }
            for (i, &cx) in sk.column_xs_mm.iter().enumerate() {
                ibeam_span(
                    &format!("{}_横梁{}", b.tag, i + 1),
                    [ox + cx, oy + w * 0.5, z_col_top],
                    w,
                    "Y",
                    bh,
                    bb,
                    btw,
                    btf,
                    Palette::STEEL_DARK,
                )?;
            }

            // 3. 前后跨与两端面交叉剪刀斜撑（严格右手定则，零悬空）
            let z_lo = z_floor + 80.0;
            let z_hi = z_col_top - 40.0;
            for (bi, pair) in sk.column_xs_mm.windows(2).enumerate() {
                let (x1, x2) = (ox + pair[0], ox + pair[1]);
                for (sname, cy) in [("前", oy + 120.0), ("后", oy + w - 120.0)] {
                    let s1 = format!("{}_{}撑{}_A", b.tag, sname, bi + 1);
                    let s2 = format!("{}_{}撑{}_B", b.tag, sname, bi + 1);
                    oriented_strut(&s1, [x1, cy, z_lo], [x2, cy, z_hi], br_t, br_w)?;
                    oriented_strut(&s2, [x1, cy, z_hi], [x2, cy, z_lo], br_t, br_w)?;
                    paint_opaque(&[&s1, &s2], Palette::STEEL_DARK, 0.72, 0.45);
                }
            }
            if let (Some(&fx), Some(&lx)) = (sk.column_xs_mm.first(), sk.column_xs_mm.last()) {
                for (ename, cx) in [("左端", ox + fx), ("右端", ox + lx)] {
                    let s1 = format!("{}_{}撑_A", b.tag, ename);
                    let s2 = format!("{}_{}撑_B", b.tag, ename);
                    oriented_strut(&s1, [cx, oy + col_ys[0], z_lo], [cx, oy + col_ys[1], z_hi], br_t, br_w)?;
                    oriented_strut(&s2, [cx, oy + col_ys[0], z_hi], [cx, oy + col_ys[1], z_lo], br_t, br_w)?;
                    paint_opaque(&[&s1, &s2], Palette::STEEL_DARK, 0.72, 0.45);
                }
            }
            Ok(())
        }
    }
}

/// 构造外壁竖向加劲肋阵、水平腰梁与顶部圈梁。
pub fn build_stiffener_grid(b: &BasinSpec) -> Result<(), PluginError> {
    let Some(sg) = &b.stiffener_grid else {
        return Ok(());
    };
    let [ox, oy, oz] = b.origin_mm;
    let (l, w, h) = (b.length_mm, b.width_mm, b.height_mm);

    let v_spec = find_structural_steel(&sg.vertical_steel);
    let vh = v_spec.map(|s| s.height_h_mm).unwrap_or(140.0);
    let vb = v_spec.map(|s| s.width_b_mm).unwrap_or(58.0);
    let h_spec = find_structural_steel(&sg.horizontal_steel);
    let hb = h_spec.map(|s| s.height_h_mm).unwrap_or(75.0);
    let ht = h_spec.map(|s| s.web_thk_d_mm).unwrap_or(6.0);
    let r_spec = find_structural_steel(&sg.rim_steel);
    let rh = r_spec.map(|s| s.height_h_mm).unwrap_or(160.0);
    let rb = r_spec.map(|s| s.width_b_mm).unwrap_or(63.0);

    let rib_factor = match b.support {
        SupportSpec::BuriedReinforced { extra_rib_factor } => extra_rib_factor.max(1.0),
        _ => 1.0,
    };
    let sp = (sg.vertical_spacing_mm / rib_factor).max(350.0);
    let nx = ((l / sp).round() as usize).max(2);
    let ny = ((w / sp).round() as usize).max(2);

    let mut names = Vec::new();

    // 长边竖肋（前/后）
    for i in 0..=nx {
        let x = ox + (l * i as f64) / nx as f64;
        let x_clamped = (x - vb * 0.5).clamp(ox, ox + l - vb);
        let nf = format!("{}_前竖肋{}", b.tag, i + 1);
        let nb = format!("{}_后竖肋{}", b.tag, i + 1);
        box_corner(&nf, [x_clamped, oy - vh * 0.5, oz], vb, vh * 0.5, h)?;
        box_corner(&nb, [x_clamped, oy + w, oz], vb, vh * 0.5, h)?;
        names.push(nf);
        names.push(nb);
    }
    // 短边竖肋（左/右）
    for j in 1..ny {
        let y = oy + (w * j as f64) / ny as f64 - vb * 0.5;
        let nl = format!("{}_左竖肋{}", b.tag, j);
        let nr = format!("{}_右竖肋{}", b.tag, j);
        box_corner(&nl, [ox - vh * 0.5, y, oz], vh * 0.5, vb, h)?;
        box_corner(&nr, [ox + l, y, oz], vh * 0.5, vb, h)?;
        names.push(nl);
        names.push(nr);
    }

    // 水平腰梁（避开竖肋中心轻微外扩）
    for (ei, &eh) in sg.horizontal_elevations_mm.iter().enumerate() {
        let z = oz + eh;
        let hf = format!("{}_前腰梁{}", b.tag, ei + 1);
        let hb_n = format!("{}_后腰梁{}", b.tag, ei + 1);
        let hl = format!("{}_左腰梁{}", b.tag, ei + 1);
        let hr = format!("{}_右腰梁{}", b.tag, ei + 1);
        box_corner(&hf, [ox - vh * 0.5, oy - vh * 0.5 - ht, z], l + vh, hb, ht * 1.6)?;
        box_corner(&hb_n, [ox - vh * 0.5, oy + w + vh * 0.5 - hb + ht, z], l + vh, hb, ht * 1.6)?;
        box_corner(&hl, [ox - vh * 0.5 - ht, oy - vh * 0.5, z], hb, w + vh, ht * 1.6)?;
        box_corner(&hr, [ox + l + vh * 0.5 - hb + ht, oy - vh * 0.5, z], hb, w + vh, ht * 1.6)?;
        names.extend([hf, hb_n, hl, hr]);
    }

    // 顶部圈梁
    let rz = oz + h - rh;
    let rf = format!("{}_前圈梁", b.tag);
    let rb_n = format!("{}_后圈梁", b.tag);
    let rl = format!("{}_左圈梁", b.tag);
    let rr = format!("{}_右圈梁", b.tag);
    box_corner(&rf, [ox, oy - rb, rz], l, rb, rh)?;
    box_corner(&rb_n, [ox, oy + w, rz], l, rb, rh)?;
    box_corner(&rl, [ox - rb, oy, rz], rb, w, rh)?;
    box_corner(&rr, [ox + l, oy, rz], rb, w, rh)?;
    names.extend([rf, rb_n, rl, rr]);

    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    paint_opaque(&refs, Palette::STEEL_DARK, 0.72, 0.44);
    Ok(())
}
