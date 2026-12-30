//! 铭牌支架、视镜、液位计、接地耳建造器。
//!
//! - `nameplate`：TSG 21-2016 / NB/T 47015-2023 铭牌及支架
//! - `sight_glass`：NB/T 47017-2011 带颈视镜
//! - `level_gauge`：HG/T 21588~21590-1995 / HG/T 21584-1995 液位计
//! - `earthing_lug`：HG/T 20675-1990 接地板

use super::helpers::{arc_chord_r, cut_bolt_ring, extrude_radial_plate};
use super::AccessoryCtx;
use crate::catalog;
use crate::core::cad_ops::{
    add_stud_hex_nuts_ring, append_sub_bodies, create_component, hex_nut_dims_mm, washer_dims_mm,
};
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store::cmd;
use serde_json::{json, Map, Value};

pub(super) fn build_nameplate(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let x_abs = ctx.x_abs;
    let r_out = ctx.r_out;
    let d = ctx.d;
    let preview = ctx.preview;

    let standoff = input.standoff_mm.unwrap_or(100.0);
    if !(20.0..=300.0).contains(&standoff) {
        return Err(invalid(
            "standoff_mm",
            "铭牌支架伸出高度需在 20 ~ 300 mm 之间",
        ));
    }
    control::progress(0.2, &format!("创建铭牌及支架 {id}"));
    let (comp_id, cname, bname) = create_component("NAMEPLATE")?;
    // TSG 21-2016 / NB/T 47015-2023：空心 U 形折弯槽钢式铭牌支架（4 mm 钢板托板 + 双支腿），而非实心铁墩
    let r_np_in = if ctx.is_head {
        r_out - 2.0
    } else {
        arc_chord_r(r_out, 40.0) - 2.5
    };
    let plate_t = 4.0;
    // 1) 铭牌托板 + 铭牌面板主体（140×100×8，前 4 mm 为不锈钢铭牌、后 4 mm 为支架托板）
    extrude_radial_plate(
        &format!("Sk_NpFace_{comp_id}"),
        r_out + standoff - plate_t,
        r_out + standoff + 4.0,
        50.0,
        input.angle_deg,
        x_abs - 70.0,
        140.0,
        "new",
        &bname,
    )?;
    if !preview {
        // 2) U 形双侧折弯空心支腿（宽 80 mm × 厚 4 mm，左右跨距 100 mm，中间镂空）
        for (idx, x_leg) in [x_abs - 50.0, x_abs + 50.0 - plate_t].iter().enumerate() {
            extrude_radial_plate(
                &format!("Sk_NpLeg_{comp_id}_{idx}"),
                r_np_in,
                r_out + standoff - plate_t + 1.0,
                40.0,
                input.angle_deg,
                *x_leg,
                plate_t,
                "join",
                &bname,
            )?;
        }
        // 3) 凸起边框 + 四角铆钉（TSG 21-2016 / NB/T 47015-2023，单张 DXF 一次挤出，3 次调用）
        let tang = [0.0, d[2], -d[1]];
        let mut np_dxf = String::new();
        // 4 条边框条（宽 5 mm）
        for &(x0, y0, x1, y1) in &[
            (-68.0_f64, -48.0_f64, 68.0_f64, -43.0_f64),
            (-68.0, 43.0, 68.0, 48.0),
            (-68.0, -43.0, -63.0, 43.0),
            (63.0, -43.0, 68.0, 43.0),
        ] {
            np_dxf.push_str(&format!(
                "0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y0:.4}\n\
                 0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y1:.4}\n\
                 0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y1:.4}\n\
                 0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y0:.4}\n"
            ));
        }
        // 四角 Ø4 铆钉
        for &(rx, ry) in &[
            (-58.0_f64, -38.0_f64),
            (58.0, -38.0),
            (58.0, 38.0),
            (-58.0, 38.0),
        ] {
            np_dxf.push_str(&format!(
                "0\nCIRCLE\n8\n0\n10\n{rx:.4}\n20\n{ry:.4}\n40\n2.2000\n"
            ));
        }
        let sk_np = format!("Sk_NpDetail_{comp_id}");
        let dxf = format!("0\nSECTION\n2\nENTITIES\n{np_dxf}0\nENDSEC\n0\nEOF\n");
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": [x_abs, d[1] * (r_out + standoff + 3.5), d[2] * (r_out + standoff + 3.5)],
                    "x_dir": [1.0, 0.0, 0.0],
                    "y_dir": tang,
                },
                "name": sk_np,
            }),
        )?;
        cmd(
            "sketch.insert_dxf",
            json!({ "sketch": sk_np, "text": dxf, "units": "mm", "fixed": true }),
        )?;
        cmd(
            "solid.extrude",
            json!({
                "sketch": sk_np,
                "distance": 2.0,
                "direction": "positive",
                "operation": "join",
                "targets": [bname],
            }),
        )?;
    }
    let mass_kg = ((140.0 * 100.0 * 8.0 + 2.0 * 80.0 * standoff * 4.0) * 1e-9 * 7930.0 * 100.0)
        .round()
        / 100.0;
    params.insert("standard".into(), json!("TSG 21-2016 / NB/T 47015-2023"));
    params.insert("standoff_mm".into(), json!(standoff));
    params.insert("mass_kg".into(), json!(mass_kg));
    Ok((
        cname,
        bname,
        format!("TSG 21-2016 U形铭牌支架 H={standoff:.0} (含边框/铆钉)"),
    ))
}

pub(super) fn build_sight_glass(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let d = ctx.d;
    let u = ctx.u;
    let v = ctx.v;
    let mount_base = ctx.mount_base;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(80.0);
    crate::standards::spec::validate_sight_glass_dn(dn)?;
    let sdims = catalog::sight_glass_dims(dn).ok_or_else(|| {
        crate::error::invalid("dn", format!("NB/T 47017-2011 表 4 无 DN{dn:.0} 视镜规格"))
    })?;
    control::progress(0.2, &format!("创建带颈视镜 {id}：NB/T 47017-2011 DN{dn:.0}"));
    let (_cid, cname, bname) = create_component(&format!("SIGHT_GLASS_DN{dn:.0}"))?;
    let base_pt = mount_base;
    let flg_h = (sdims.total_height_mm - sdims.neck_height_mm).max(18.0);
    cmd(
        "solid.cylinder",
        json!({
            "radius": sdims.pipe_od_mm / 2.0,
            "height": sdims.neck_height_mm + 2.0,
            "base": base_pt,
            "axis": d,
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    if !preview {
        let flg_b = format!("{bname}_flg");
        cmd(
            "solid.cylinder",
            json!({
                "radius": sdims.od_mm / 2.0,
                "height": flg_h,
                "base": [
                    base_pt[0] + d[0] * sdims.neck_height_mm,
                    base_pt[1] + d[1] * sdims.neck_height_mm,
                    base_pt[2] + d[2] * sdims.neck_height_mm,
                ],
                "axis": d,
                "operation": "new",
                "body_name": flg_b,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [flg_b],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 视镜通孔视窗
        cmd(
            "solid.cylinder",
            json!({
                "radius": (dn * 0.44).max(16.0),
                "height": sdims.total_height_mm + 24.0,
                "base": [
                    base_pt[0] - d[0] * 10.0,
                    base_pt[1] - d[1] * 10.0,
                    base_pt[2] - d[2] * 10.0,
                ],
                "axis": d,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        let pt_at = |dist: f64| {
            [
                base_pt[0] + d[0] * dist,
                base_pt[1] + d[1] * dist,
                base_pt[2] + d[2] * dist,
            ]
        };
        let glass_r = (dn * 0.44).max(16.0);
        let face = sdims.neck_height_mm + flg_h;
        // 垫片环（玻璃与法兰之间，按 NB/T 47017 密封面止口宽度定位）
        let (bolt_dia, bolt_hole) = if dn <= 80.0 {
            (12.0, 14.0)
        } else if dn <= 125.0 {
            (16.0, 18.0)
        } else {
            (20.0, 22.0)
        };
        let gsk_r_out = ((sdims.bolt_circle_mm - bolt_hole - 4.0) * 0.5).max(glass_r + 12.0);
        let gasket = format!("{bname}_gasket");
        cmd(
            "solid.cylinder",
            json!({
                "radius": gsk_r_out,
                "height": 3.0,
                "base": pt_at(face),
                "axis": d,
                "operation": "new",
                "body_name": gasket,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": glass_r,
                "height": 8.0,
                "base": pt_at(face - 2.0),
                "axis": d,
                "operation": "cut",
                "targets": [gasket],
            }),
        )?;
        // 视镜玻璃（真实圆盘，嵌在密封面内）
        let glass = format!("{bname}_glass");
        cmd(
            "solid.cylinder",
            json!({
                "radius": glass_r,
                "height": 8.0,
                "base": pt_at(face + 1.0),
                "axis": d,
                "operation": "new",
                "body_name": glass,
            }),
        )?;
        // 压盖法兰（环形，带中心视窗与标准螺栓孔）
        let cover = format!("{bname}_cover");
        let cover_thk = (flg_h * 0.72).clamp(12.0, 22.0);
        let cover_base = pt_at(face + 9.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": sdims.od_mm / 2.0,
                "height": cover_thk,
                "base": cover_base,
                "axis": d,
                "operation": "new",
                "body_name": cover,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": (glass_r * 0.82).max(10.0),
                "height": cover_thk + 16.0,
                "base": [
                    cover_base[0] - d[0] * 8.0,
                    cover_base[1] - d[1] * 8.0,
                    cover_base[2] - d[2] * 8.0,
                ],
                "axis": d,
                "operation": "cut",
                "targets": [cover],
            }),
        )?;
        let n_bolts = sdims.bolt_count.max(4);
        let r_bc = sdims.bolt_circle_mm * 0.5;
        cut_bolt_ring(
            &cover,
            "sgcover",
            cover_base,
            d,
            u,
            v,
            r_bc,
            bolt_hole * 0.5,
            n_bolts as usize,
            cover_thk + 8.0,
        )?;
        cut_bolt_ring(
            &bname,
            "sgbase",
            pt_at(sdims.neck_height_mm),
            d,
            u,
            v,
            r_bc,
            bolt_hole * 0.5,
            n_bolts as usize,
            flg_h + 6.0,
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [gasket, glass, cover],
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
        // 标准双头螺柱 + GB/T 97.1 平垫圈 + GB/T 6170 正六角双螺母阵列（贯穿法兰与压盖）
        let (_, nut_h) = hex_nut_dims_mm(bolt_dia);
        let (_, washer_t) = washer_dims_mm(bolt_dia);
        let stack_h = flg_h + 9.0 + cover_thk;
        let stud_len = stack_h + 2.0 * (washer_t + nut_h) + 10.0;
        let neck_pt = pt_at(sdims.neck_height_mm);
        let fasteners = add_stud_hex_nuts_ring(
            &bname,
            "sgst",
            neck_pt,
            d,
            u,
            v,
            r_bc,
            bolt_dia,
            -(washer_t + nut_h + 5.0),
            stud_len,
            &[-(washer_t + nut_h), stack_h + washer_t],
            &[-washer_t, stack_h],
            n_bolts,
            true,
        )?;
        append_sub_bodies(params, fasteners);
    }
    let r_p_o = sdims.pipe_od_mm * 0.5;
    let r_p_i = (r_p_o - 5.0).max(dn * 0.44);
    let r_f_o = sdims.od_mm * 0.5;
    let r_view = (dn * 0.45).max(12.0);
    let cover_thk = (flg_h * 0.72).clamp(14.0, 26.0);
    let vol_mm3 = std::f64::consts::PI
        * ((r_p_o * r_p_o - r_p_i * r_p_i).max(0.0) * sdims.neck_height_mm
            + (r_f_o * r_f_o - r_p_i * r_p_i).max(0.0) * flg_h
            + (r_f_o * r_f_o - r_view * r_view).max(0.0) * cover_thk);
    let mass_kg = (vol_mm3 * 1e-9 * 7850.0 * 1.15 * 10.0).round() / 10.0;
    params.insert("dn".into(), json!(dn));
    params.insert("od_mm".into(), json!(sdims.od_mm));
    params.insert("bolt_circle_mm".into(), json!(sdims.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(sdims.bolt_count));
    params.insert("mass_kg".into(), json!(mass_kg));
    params.insert("standard".into(), json!("NB/T 47017-2011"));
    Ok((cname, bname, format!("视镜 DN{dn:.0}")))
}

pub(super) fn build_level_gauge(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let x_abs = ctx.x_abs;
    let r_out = ctx.r_out;
    let d = ctx.d;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(20.0);
    let raw_cdist = input
        .center_distance_mm
        .unwrap_or(800.0)
        .clamp(150.0, 6000.0);
    // HG/T 21588~21590 / HG/T 21584 连通器安装铁律：
    // - 立式容器：沿容器竖直轴向 (+X) 布置上下接管，朝方位角 d 水平外伸；
    // - 卧式容器：沿重力竖直方向 (+Z) 布置上下接管（同一 x_abs 截面、z = ±cdist/2），
    //   两根接管平行水平伸出（前侧 +Y 或后侧 -Y）至同一竖直法兰面，表体严格铅垂竖装！
    let (center_axis, out_dir, up_dir, side_dir, cdist, r_lg_in) = if ctx.is_vertical || ctx.is_head {
        let side = [0.0, d[2], -d[1]];
        let r_in = if ctx.is_head {
            r_out - 2.0
        } else {
            arc_chord_r(r_out, 20.0) - 3.0
        };
        ([x_abs, 0.0, 0.0], d, [1.0, 0.0, 0.0], side, raw_cdist, r_in)
    } else {
        // 卧式容器：竖直高差需落在筒体侧面安全弦高内（≤ 0.78 * 2*r_out）
        let eff_cdist = raw_cdist.min((r_out * 1.56).max(200.0));
        let y_sign = if d[1] >= -1e-6 { 1.0 } else { -1.0 };
        let out_v = [0.0, y_sign, 0.0];
        let up_v = [0.0, 0.0, 1.0];
        // 右手正交侧向操作方向（手轮朝一侧、标尺在另一侧，不遮挡正面视窗）
        let side_v = [y_sign, 0.0, 0.0];
        let h_half = eff_cdist * 0.5;
        let y_wall = (r_out * r_out - h_half * h_half).max(100.0).sqrt();
        ([x_abs, 0.0, 0.0], out_v, up_v, side_v, eff_cdist, y_wall - 6.0)
    };

    let pipe_od = catalog::pipe_od(dn, "A").unwrap_or(26.9);
    let flg_std = catalog::flange_dims_by_type("HG/T 20592-2009", "WN", "PN16", dn, pipe_od);
    let gsk_std = catalog::pn_gasket_dims("PN16", dn);
    let flg_t = flg_std.thickness_mm.max(12.0);
    let bore_r = (pipe_od * 0.5 - 3.5).max(dn * 0.38).max(5.0);
    control::progress(0.2, &format!("创建液位计 {id}：L={cdist:.0} DN{dn:.0}"));
    let (_cid, cname, bname) = create_component(&format!("LEVEL_GAUGE_L{cdist:.0}"))?;

    let p_loc = |o: f64, u_z: f64, s: f64| -> [f64; 3] {
        [
            center_axis[0] + out_dir[0] * o + up_dir[0] * u_z + side_dir[0] * s,
            center_axis[1] + out_dir[1] * o + up_dir[1] * u_z + side_dir[1] * s,
            center_axis[2] + out_dir[2] * o + up_dir[2] * u_z + side_dir[2] * s,
        ]
    };
    let extrude_local_box = |sk_name: &str,
                             o0: f64,
                             o1: f64,
                             u0: f64,
                             u1: f64,
                             s0: f64,
                             s1: f64,
                             op: &str,
                             target: &str|
     -> Result<(), PluginError> {
        cmd(
            "sketch.create",
            json!({
                "plane": {
                    "origin": p_loc(o0, 0.0, 0.0),
                    "x_dir": up_dir,
                    "y_dir": side_dir,
                },
                "name": sk_name,
            }),
        )?;
        cmd(
            "sketch.line",
            json!({
                "points": [[u0, s0], [u1, s0], [u1, s1], [u0, s1]],
                "closed": true,
            }),
        )?;
        let mut ex = json!({
            "sketch": sk_name,
            "distance": (o1 - o0).max(0.5),
            "direction": "positive",
            "operation": op,
        });
        if op == "new" {
            ex["body_name"] = json!(target);
        } else {
            ex["targets"] = json!([target]);
        }
        cmd("solid.extrude", ex)?;
        Ok(())
    };

    let u_bot = -cdist * 0.5;
    let u_top = cdist * 0.5;
    let r_flg = r_out + 100.0;
    let lg_nozzle_h = (r_flg + 2.0) - r_lg_in;

    // 下接管（水平平行伸出至配对法兰）
    cmd(
        "solid.cylinder",
        json!({
            "radius": pipe_od * 0.5,
            "height": lg_nozzle_h,
            "base": p_loc(r_lg_in, u_bot, 0.0),
            "axis": out_dir,
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    if !preview {
        // 上接管
        let top_b = format!("{bname}_top");
        cmd(
            "solid.cylinder",
            json!({
                "radius": pipe_od * 0.5,
                "height": lg_nozzle_h,
                "base": p_loc(r_lg_in, u_top, 0.0),
                "axis": out_dir,
                "operation": "new",
                "body_name": top_b,
            }),
        )?;
        // 容器侧标准管法兰 + 金属缠绕垫片 + 液位计阀体侧配对法兰
        let gsk_thk = gsk_std.map(|g| g.wind_thk_mm).unwrap_or(4.5);
        let r_pair_flg = r_flg + flg_t + gsk_thk;
        let r_valve_face = r_pair_flg + flg_t;
        let r_col = r_valve_face + 38.0;
        let g_out = gsk_std
            .map(|g| g.d4_mm * 0.5)
            .unwrap_or(flg_std.rf_od_mm * 0.5)
            .max(bore_r + 6.0);
        let g_in = gsk_std.map(|g| g.d1_mm * 0.5).unwrap_or(bore_r).max(bore_r);

        let mut flg_tools = Vec::new();
        for (fi, &uz) in [u_bot, u_top].iter().enumerate() {
            let f1 = format!("{bname}_f1_{fi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": flg_std.od_mm * 0.5,
                    "height": flg_t,
                    "base": p_loc(r_flg, uz, 0.0),
                    "axis": out_dir,
                    "operation": "new",
                    "body_name": f1,
                }),
            )?;
            let gsk_b = format!("{bname}_gsk_{fi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": g_out,
                    "height": gsk_thk + 1.0,
                    "base": p_loc(r_flg + flg_t - 0.5, uz, 0.0),
                    "axis": out_dir,
                    "operation": "new",
                    "body_name": gsk_b,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": g_in,
                    "height": gsk_thk + 4.0,
                    "base": p_loc(r_flg + flg_t - 2.0, uz, 0.0),
                    "axis": out_dir,
                    "operation": "cut",
                    "targets": [gsk_b],
                }),
            )?;
            let f2 = format!("{bname}_f2_{fi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": flg_std.od_mm * 0.5,
                    "height": flg_t,
                    "base": p_loc(r_pair_flg, uz, 0.0),
                    "axis": out_dir,
                    "operation": "new",
                    "body_name": f2,
                }),
            )?;
            flg_tools.push(f1);
            flg_tools.push(gsk_b);
            flg_tools.push(f2);
        }

        // HG/T 21588 上、下针形截止阀（阀体与表体竖直共轴、手轮朝 +side_dir 侧向操作不挡视窗、上放空丝堵/下排污阀）
        let mut valve_bodies = Vec::new();
        for (vi, &uz) in [u_bot, u_top].iter().enumerate() {
            // 横向法兰颈桥接配对法兰到阀体中心
            let vb = format!("{bname}_valve{vi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 18.0,
                    "height": (r_col - r_valve_face) + 4.0,
                    "base": p_loc(r_valve_face - 2.0, uz, 0.0),
                    "axis": out_dir,
                    "operation": "new",
                    "body_name": vb,
                }),
            )?;
            // 竖直共轴阀体主腔（高 52 mm，与表体顺畅衔接）
            let vcore = format!("{bname}_vcore{vi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 20.0,
                    "height": 52.0,
                    "base": p_loc(r_col, uz - 26.0, 0.0),
                    "axis": up_dir,
                    "operation": "new",
                    "body_name": vcore,
                }),
            )?;
            // 侧向阀杆（沿 +side_dir 水平向右伸出，彻底避开正面玻璃板视窗）
            let stem = format!("{bname}_stem{vi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 6.5,
                    "height": 44.0,
                    "base": p_loc(r_col, uz, 14.0),
                    "axis": side_dir,
                    "operation": "new",
                    "body_name": stem,
                }),
            )?;
            // 空心环圈手轮（外径 Ø74、内孔 Ø56、厚 8 mm，面朝 +side_dir）+ 十字轮辐
            let hw = format!("{bname}_hw{vi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 37.0,
                    "height": 8.0,
                    "base": p_loc(r_col, uz, 52.0),
                    "axis": side_dir,
                    "operation": "new",
                    "body_name": hw,
                }),
            )?;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 28.0,
                    "height": 14.0,
                    "base": p_loc(r_col, uz, 49.0),
                    "axis": side_dir,
                    "operation": "cut",
                    "targets": [hw],
                }),
            )?;
            let sp1 = format!("{bname}_sp1_{vi}");
            extrude_local_box(
                &format!("Sk_LgSp1_{bname}_{vi}"),
                r_col - 33.0,
                r_col + 33.0,
                uz - 3.5,
                uz + 3.5,
                52.5,
                59.5,
                "new",
                &sp1,
            )?;
            let sp2 = format!("{bname}_sp2_{vi}");
            extrude_local_box(
                &format!("Sk_LgSp2_{bname}_{vi}"),
                r_col - 3.5,
                r_col + 3.5,
                uz - 33.0,
                uz + 33.0,
                52.5,
                59.5,
                "new",
                &sp2,
            )?;
            let mut v_tools = vec![vcore, stem, hw, sp1, sp2];
            if vi == 1 {
                // 上阀顶部（+up_dir）：放空接管 + 放空丝堵
                let vent_b = format!("{bname}_vt_top");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 9.0,
                        "height": 22.0,
                        "base": p_loc(r_col, uz + 24.0, 0.0),
                        "axis": up_dir,
                        "operation": "new",
                        "body_name": vent_b,
                    }),
                )?;
                let plug_b = format!("{bname}_pg_top");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 13.0,
                        "height": 10.0,
                        "base": p_loc(r_col, uz + 44.0, 0.0),
                        "axis": up_dir,
                        "operation": "new",
                        "body_name": plug_b,
                    }),
                )?;
                v_tools.push(vent_b);
                v_tools.push(plug_b);
            } else {
                // 下阀底部（-up_dir）：排污接管 + 排污小球阀体 + 侧向排污手柄
                let neg_up = [-up_dir[0], -up_dir[1], -up_dir[2]];
                let drain_p = format!("{bname}_dr_p");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 9.5,
                        "height": 34.0,
                        "base": p_loc(r_col, uz - 24.0, 0.0),
                        "axis": neg_up,
                        "operation": "new",
                        "body_name": drain_p,
                    }),
                )?;
                let drain_v = format!("{bname}_dr_v");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 14.0,
                        "height": 24.0,
                        "base": p_loc(r_col, uz - 44.0, 0.0),
                        "axis": neg_up,
                        "operation": "new",
                        "body_name": drain_v,
                    }),
                )?;
                let drain_h = format!("{bname}_dr_h");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 4.5,
                        "height": 42.0,
                        "base": p_loc(r_col, uz - 56.0, 8.0),
                        "axis": side_dir,
                        "operation": "new",
                        "body_name": drain_h,
                    }),
                )?;
                v_tools.push(drain_p);
                v_tools.push(drain_v);
                v_tools.push(drain_h);
            }
            cmd(
                "solid.combine",
                json!({
                    "target": vb,
                    "tools": v_tools,
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
            valve_bodies.push(vb);
        }

        // HG/T 21588 槽型玻璃板液位计表体（沿 up_dir 严格铅垂竖置 + 正面视窗槽 + U形压紧压板 + 单侧刻度标尺）
        let col_b = format!("{bname}_col");
        extrude_local_box(
            &format!("Sk_LGFrame_{bname}"),
            r_col - 15.0,
            r_col + 17.0,
            u_bot + 16.0,
            u_top - 16.0,
            -22.0,
            22.0,
            "new",
            &col_b,
        )?;
        // 正面观察视窗槽（宽 18 mm、深 6 mm，位于 +out_dir 面）
        let win_half = ((cdist - 84.0) * 0.5).max(24.0);
        extrude_local_box(
            &format!("Sk_LGWin_{bname}"),
            r_col + 11.0,
            r_col + 21.0,
            -win_half,
            win_half,
            -9.0,
            9.0,
            "cut",
            &col_b,
        )?;
        // 沿高度等距 U 形螺栓压紧盖板压条（每 ~150 mm 一组）
        let n_clamps = (((win_half * 2.0) / 150.0).round() as usize).clamp(2, 7);
        for ci in 0..n_clamps {
            let uc = if n_clamps == 1 {
                0.0
            } else {
                -win_half * 0.88 + (win_half * 1.76) * (ci as f64) / ((n_clamps - 1) as f64)
            };
            extrude_local_box(
                &format!("Sk_LGClp_{bname}_{ci}"),
                r_col - 17.0,
                r_col + 19.0,
                uc - 7.0,
                uc + 7.0,
                -26.0,
                26.0,
                "join",
                &col_b,
            )?;
        }
        // 单侧刻度标尺板（仅装在 -side_dir 左侧，避开右侧手轮，绝不形成双侧对称翅片）
        let scale_b = format!("{bname}_scale");
        let scale_half = (win_half + 10.0).min(cdist * 0.5 - 26.0).max(20.0);
        extrude_local_box(
            &format!("Sk_LGScale_{bname}"),
            r_col + 10.0,
            r_col + 15.0,
            -scale_half,
            scale_half,
            -35.0,
            -19.0,
            "new",
            &scale_b,
        )?;

        // 按物理接触链依次合体（下接管→下法兰→下阀→表体→标尺→上阀→上法兰→上接管），保证全程单连通零警告
        let lg_tools = vec![
            flg_tools[0].clone(),
            flg_tools[1].clone(),
            flg_tools[2].clone(),
            valve_bodies[0].clone(),
            col_b,
            scale_b,
            valve_bodies[1].clone(),
            flg_tools[5].clone(),
            flg_tools[4].clone(),
            flg_tools[3].clone(),
            top_b,
        ];
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": lg_tools,
                "operation": "join",
                "touching": "one_body",
                "keep_tools": false,
            }),
        )?;
        // 切通上下水平接管与配对双法兰流道孔，并在双法兰外侧切螺栓孔与安装正六角双螺母阵列
        let pair_total_thk = flg_t * 2.0 + gsk_thk;
        let n_b = flg_std.bolt_count.max(4) as usize;
        let hr_b = flg_std.bolt_hole_mm * 0.5;
        let bc_r = flg_std.bolt_circle_mm * 0.5;
        let bolt_dia = ((hr_b * 2.0 - 2.0).round()).clamp(10.0, 48.0);
        let (_, nut_h) = hex_nut_dims_mm(bolt_dia);
        let (_, washer_t) = washer_dims_mm(bolt_dia);
        let tail_expose = 6.0;
        let stud_len = pair_total_thk + 2.0 * (washer_t + nut_h + tail_expose);
        for (idx, &uz) in [u_bot, u_top].iter().enumerate() {
            let r_cut_start = r_lg_in - 2.0;
            cmd(
                "solid.cylinder",
                json!({
                    "radius": bore_r,
                    "height": (r_valve_face + 12.0) - r_cut_start,
                    "base": p_loc(r_cut_start, uz, 0.0),
                    "axis": out_dir,
                    "operation": "cut",
                    "targets": [bname],
                }),
            )?;
            let tag = format!("lg{}", idx + 1);
            let f_base = p_loc(r_flg, uz, 0.0);
            cut_bolt_ring(&bname, &tag, f_base, out_dir, up_dir, side_dir, bc_r, hr_b, n_b, pair_total_thk)?;
            let fasteners = add_stud_hex_nuts_ring(
                &bname,
                &tag,
                f_base,
                out_dir,
                up_dir,
                side_dir,
                bc_r,
                bolt_dia,
                -(washer_t + nut_h + tail_expose),
                stud_len,
                &[-(washer_t + nut_h), pair_total_thk + washer_t],
                &[-washer_t, pair_total_thk],
                n_b as u32,
                true,
            )?;
            append_sub_bodies(params, fasteners);
        }
    }
    let mass_kg = ((8.5 + (cdist * 1e-3) * 14.0) * 10.0).round() / 10.0;
    params.insert("dn".into(), json!(dn));
    params.insert("center_distance_mm".into(), json!(cdist));
    params.insert("mass_kg".into(), json!(mass_kg));
    params.insert(
        "standard".into(),
        json!("HG/T 21588-1995 / HG/T 21589-1995 / HG/T 21590-1995 / HG/T 21584-1995"),
    );
    Ok((cname, bname, format!("液位计 L={cdist:.0} DN{dn:.0}")))
}

pub(super) fn build_earthing_lug(
    ctx: &AccessoryCtx<'_>,
    params: &mut Map<String, Value>,
) -> Result<(String, String, String), PluginError> {
    let input = ctx.input;
    let id = ctx.id;
    let x_abs = ctx.x_abs;
    let r_out = ctx.r_out;
    let d = ctx.d;
    let preview = ctx.preview;

    control::progress(0.2, &format!("创建接地板 {id}"));
    let (comp_id, cname, bname) = create_component("EARTHING_LUG")?;
    // HG/T 20675-1990 静电接地连接板：50×50×6，外端带 R25 半圆头，中心开 Ø12 孔并配 M10 不锈钢紧固件
    let plate_half_t = 3.0;
    let r_hole = r_out + 25.0;
    extrude_radial_plate(
        &format!("Sk_Earth_{comp_id}"),
        r_out - 2.0,
        r_hole,
        plate_half_t,
        input.angle_deg,
        x_abs - 25.0,
        50.0,
        "new",
        &bname,
    )?;
    if !preview {
        let tang = [0.0, d[2], -d[1]];
        // 外端 R25 半圆头（与矩形段合并形成标准圆头接地板，总伸出 50 mm）
        let round_tip = format!("{bname}_tip");
        cmd(
            "solid.cylinder",
            json!({
                "radius": 25.0,
                "height": plate_half_t * 2.0,
                "base": [
                    x_abs,
                    d[1] * r_hole - tang[1] * plate_half_t,
                    d[2] * r_hole - tang[2] * plate_half_t,
                ],
                "axis": tang,
                "operation": "new",
                "body_name": round_tip,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": bname,
                "tools": [round_tip],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        // 切 Ø12 接地螺栓孔
        cmd(
            "solid.cylinder",
            json!({
                "radius": 6.0,
                "height": 26.0,
                "base": [
                    x_abs,
                    d[1] * r_hole - tang[1] * 13.0,
                    d[2] * r_hole - tang[2] * 13.0,
                ],
                "axis": tang,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
        // 装配 HG/T 20675 标准 M10×32 不锈钢接地螺栓 + 两侧平垫圈 + 双六角螺母
        let bolt_dia = 10.0;
        let (_, nut_h) = hex_nut_dims_mm(bolt_dia);
        let (_, washer_t) = washer_dims_mm(bolt_dia);
        let tail = 5.0;
        let stud_start = -(plate_half_t + washer_t + nut_h + tail);
        let stud_len = 2.0 * (plate_half_t + washer_t + nut_h + tail);
        let hole_center = [x_abs, d[1] * r_hole, d[2] * r_hole];
        let fasteners = add_stud_hex_nuts_ring(
            &bname,
            "m10",
            hole_center,
            tang,
            [1.0, 0.0, 0.0],
            d,
            0.0,
            bolt_dia,
            stud_start,
            stud_len,
            &[-(plate_half_t + washer_t + nut_h), plate_half_t + washer_t],
            &[-(plate_half_t + washer_t), plate_half_t],
            1,
            false,
        )?;
        append_sub_bodies(params, fasteners);
    }
    params.insert("standard".into(), json!("HG/T 20675-1990"));
    params.insert("mass_kg".into(), json!(0.25));
    Ok((
        cname,
        bname,
        "HG/T 20675-1990 圆头接地板 50×50×6 (Ø12孔 + M10螺栓组件)".to_string(),
    ))
}
