//! 铭牌支架、视镜、液位计、接地耳建造器。
//!
//! - `nameplate`：TSG 21-2016 / NB/T 47015-2023 铭牌及支架
//! - `sight_glass`：NB/T 47017-2011 带颈视镜
//! - `level_gauge`：HG/T 21588~21590-1995 / HG/T 21584-1995 液位计
//! - `earthing_lug`：HG/T 20675-1990 接地板

use super::helpers::{add_flange_fasteners_and_gasket, cut_bolt_ring, extrude_radial_plate};
use super::AccessoryCtx;
use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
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
    // 支架腿
    extrude_radial_plate(
        &format!("Sk_NpLeg_{comp_id}"),
        r_out - 2.0,
        r_out + standoff,
        40.0,
        input.angle_deg,
        x_abs - 50.0,
        100.0,
        "new",
        &bname,
    )?;
    if !preview {
        // 铭牌面板（140×100×4）
        extrude_radial_plate(
            &format!("Sk_NpFace_{comp_id}"),
            r_out + standoff - 1.0,
            r_out + standoff + 4.0,
            50.0,
            input.angle_deg,
            x_abs - 70.0,
            140.0,
            "join",
            &bname,
        )?;
        // 凸起边框 + 四角铆钉（TSG 21-2016 / NB/T 47015-2023，单张 DXF 一次挤出，3 次调用）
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
    params.insert("standard".into(), json!("TSG 21-2016 / NB/T 47015-2023"));
    params.insert("standoff_mm".into(), json!(standoff));
    Ok((
        cname,
        bname,
        format!("TSG 21-2016 铭牌支架 H={standoff:.0} (含边框/铆钉)"),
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
    let sdims = catalog::sight_glass_dims(dn);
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
        // 垫片环（玻璃与法兰之间）
        let gasket = format!("{bname}_gasket");
        cmd(
            "solid.cylinder",
            json!({
                "radius": glass_r + 18.0,
                "height": 2.0,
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
                "base": pt_at(face),
                "axis": d,
                "operation": "new",
                "body_name": glass,
            }),
        )?;
        // 压盖法兰（环形，带中心视窗与螺栓孔）
        let cover = format!("{bname}_cover");
        let cover_base = pt_at(face + 8.0);
        cmd(
            "solid.cylinder",
            json!({
                "radius": sdims.od_mm / 2.0,
                "height": 14.0,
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
                "height": 30.0,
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
        cut_bolt_ring(
            &cover,
            "sgcover",
            cover_base,
            d,
            u,
            v,
            sdims.bolt_circle_mm * 0.5,
            9.0,
            sdims.bolt_count.max(4) as usize,
            24.0,
        )?;
        // 压盖螺栓实体（贯穿法兰与压盖）：1 颗种子 + solid.pattern.circular 环形阵列（与跨中心线螺栓孔同相位）
        let bolt_r = 8.0;
        let bolt_len = flg_h + 26.0;
        let n_bolts = sdims.bolt_count.max(4);
        let r_bc = sdims.bolt_circle_mm * 0.5;
        let th0 = std::f64::consts::PI / (n_bolts as f64);
        let (cy, cz) = (th0.cos(), th0.sin());
        let bc0 = [
            cover_base[0] + u[0] * r_bc * cy + v[0] * r_bc * cz,
            cover_base[1] + u[1] * r_bc * cy + v[1] * r_bc * cz,
            cover_base[2] + u[2] * r_bc * cy + v[2] * r_bc * cz,
        ];
        let bolt_seed = format!("{bname}_sgb0");
        let r_bolt = cmd(
            "solid.cylinder",
            json!({
                "name": bolt_seed,
                "radius": bolt_r,
                "height": bolt_len,
                "base": [
                    bc0[0] - d[0] * (flg_h + 4.0),
                    bc0[1] - d[1] * (flg_h + 4.0),
                    bc0[2] - d[2] * (flg_h + 4.0),
                ],
                "axis": d,
                "operation": "join",
                "targets": [cover],
            }),
        )?;
        if n_bolts > 1 {
            let feat_name = r_bolt
                .get("feature")
                .or_else(|| r_bolt.get("name"))
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&bolt_seed);
            cmd(
                "solid.pattern.circular",
                json!({
                    "features": [feat_name],
                    "axis": { "origin": cover_base, "dir": d },
                    "count": n_bolts,
                    "angle": "360 deg",
                }),
            )?;
        }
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
    }
    params.insert("dn".into(), json!(dn));
    params.insert("od_mm".into(), json!(sdims.od_mm));
    params.insert("bolt_circle_mm".into(), json!(sdims.bolt_circle_mm));
    params.insert("bolt_count".into(), json!(sdims.bolt_count));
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
    let u = ctx.u;
    let v = ctx.v;
    let preview = ctx.preview;

    let dn = input.dn.unwrap_or(20.0);
    let cdist = input
        .center_distance_mm
        .unwrap_or(800.0)
        .clamp(150.0, 6000.0);
    let pipe_od = catalog::pipe_od(dn, "A").unwrap_or(26.9);
    control::progress(0.2, &format!("创建液位计 {id}：L={cdist:.0} DN{dn:.0}"));
    let (_cid, cname, bname) = create_component(&format!("LEVEL_GAUGE_L{cdist:.0}"))?;
    let x1 = x_abs - cdist / 2.0;
    let x2 = x_abs + cdist / 2.0;
    // 下接管（从壳体外壁伸至配对法兰 r_out + 100）
    cmd(
        "solid.cylinder",
        json!({
            "radius": pipe_od / 2.0,
            "height": 102.0,
            "base": [x1, d[1] * (r_out - 2.0), d[2] * (r_out - 2.0)],
            "axis": d,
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
                "radius": pipe_od / 2.0,
                "height": 102.0,
                "base": [x2, d[1] * (r_out - 2.0), d[2] * (r_out - 2.0)],
                "axis": d,
                "operation": "new",
                "body_name": top_b,
            }),
        )?;
        // 配对法兰（位于 r_out + 100..114，与阀体径向错开，避免螺栓/法兰被阀体吞没）
        let r_flg = r_out + 100.0;
        let flg1_b = format!("{bname}_flg1");
        cmd(
            "solid.cylinder",
            json!({
                "radius": 47.5,
                "height": 14.0,
                "base": [x1, d[1] * r_flg, d[2] * r_flg],
                "axis": d,
                "operation": "new",
                "body_name": flg1_b,
            }),
        )?;
        let flg2_b = format!("{bname}_flg2");
        cmd(
            "solid.cylinder",
            json!({
                "radius": 47.5,
                "height": 14.0,
                "base": [x2, d[1] * r_flg, d[2] * r_flg],
                "axis": d,
                "operation": "new",
                "body_name": flg2_b,
            }),
        )?;
        // 上下针形/球阀体（位于法兰外侧 r_out + 114..180）+ 手轮（r_out + 180..188）
        let r_valve = r_flg + 14.0;
        let mut valve_bodies = Vec::new();
        for (vi, xv) in [x1, x2].iter().enumerate() {
            let vb = format!("{bname}_valve{vi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 26.0,
                    "height": 66.0,
                    "base": [*xv, d[1] * r_valve, d[2] * r_valve],
                    "axis": d,
                    "operation": "new",
                    "body_name": vb,
                }),
            )?;
            let hw = format!("{bname}_hw{vi}");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 48.0,
                    "height": 8.0,
                    "base": [*xv, d[1] * (r_valve + 66.0), d[2] * (r_valve + 66.0)],
                    "axis": d,
                    "operation": "new",
                    "body_name": hw,
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": vb,
                    "tools": [hw],
                    "operation": "join",
                    "keep_tools": false,
                }),
            )?;
            valve_bodies.push(vb);
        }
        // 液位计玻璃管（居中接入上下阀体 r_col = r_out + 148，外径 32 / 内径 20）
        let col_b = format!("{bname}_col");
        let r_col = r_valve + 34.0;
        cmd(
            "solid.cylinder",
            json!({
                "radius": 16.0,
                "height": cdist,
                "base": [x1, d[1] * r_col, d[2] * r_col],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": col_b,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": 10.0,
                "height": cdist + 2.0,
                "base": [x1 - 1.0, d[1] * r_col, d[2] * r_col],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [col_b],
            }),
        )?;
        // 刻度板（紧贴玻璃管外侧 r_col + 15..18，两端让开阀体，消除悬空）
        let scale_b = format!("{bname}_scale");
        let scale_len = (cdist - 52.0).max(40.0);
        extrude_radial_plate(
            &format!("Sk_LGScale_{bname}"),
            r_col + 15.0,
            r_col + 18.0,
            25.0,
            input.angle_deg,
            x_abs - scale_len * 0.5,
            scale_len,
            "new",
            &scale_b,
        )?;
        let mut lg_tools = vec![top_b, col_b, flg1_b, flg2_b, scale_b];
        lg_tools.extend(valve_bodies);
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
        // 液位计上下配对法兰均布 4×Ø14 螺栓孔 + 缠绕垫片 + 螺柱双螺母阵列（K=65）
        let lg_f1 = [x1, d[1] * r_flg, d[2] * r_flg];
        let lg_f2 = [x2, d[1] * r_flg, d[2] * r_flg];
        cut_bolt_ring(&bname, "lg1", lg_f1, d, u, v, 32.5, 7.0, 4, 14.0)?;
        cut_bolt_ring(&bname, "lg2", lg_f2, d, u, v, 32.5, 7.0, 4, 14.0)?;
        add_flange_fasteners_and_gasket(
            &bname,
            "lg1",
            lg_f1,
            d,
            u,
            v,
            29.0,
            pipe_od * 0.42,
            32.5,
            7.0,
            4,
            14.0,
        )?;
        add_flange_fasteners_and_gasket(
            &bname,
            "lg2",
            lg_f2,
            d,
            u,
            v,
            29.0,
            pipe_od * 0.42,
            32.5,
            7.0,
            4,
            14.0,
        )?;
    }
    params.insert("dn".into(), json!(dn));
    params.insert("center_distance_mm".into(), json!(cdist));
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
    extrude_radial_plate(
        &format!("Sk_Earth_{comp_id}"),
        r_out - 2.0,
        r_out + 55.0,
        4.0,
        input.angle_deg,
        x_abs - 25.0,
        50.0,
        "new",
        &bname,
    )?;
    if !preview {
        let tang = [0.0, d[2], -d[1]];
        let r_h = r_out + 32.0;
        cmd(
            "solid.cylinder",
            json!({
                "radius": 6.0,
                "height": 30.0,
                "base": [
                    x_abs,
                    d[1] * r_h - tang[1] * 15.0,
                    d[2] * r_h - tang[2] * 15.0,
                ],
                "axis": tang,
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }
    params.insert("standard".into(), json!("HG/T 20675-1990"));
    Ok((
        cname,
        bname,
        "HG/T 20675-1990 接地板 50×50×8 (Ø12孔)".to_string(),
    ))
}
